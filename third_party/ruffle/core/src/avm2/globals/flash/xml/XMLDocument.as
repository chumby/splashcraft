package flash.xml {
    import flash.xml.XMLNode;
    import flash.xml.XMLNodeType;

    public class XMLDocument extends XMLNode {
        public var docTypeDecl:Object = null;
        public var idMap:Object;
        public var ignoreWhite:Boolean = false;
        public var xmlDecl:Object = null;

        public function XMLDocument(input:String = null) {
            super(XMLNodeType.ELEMENT_NODE, "");

            this.idMap = {};
            this.nodeName = null;

            if (input != null) {
                parseXML(input);
            }
        }

        // SplashCraft: a parser of its own, as this class takes what isn't good XML
        // (names without a namespace, several roots, loose `&`) and keeps the declarations.
        public function parseXML(input:String):void {
            clear();
            xmlDecl = null;
            docTypeDecl = null;
            idMap = {};

            var parent:XMLNode = this;
            var at:int = 0;
            var length:int = input.length;
            while (at < length) {
                var end:int;
                if (input.charAt(at) != "<") {
                    end = input.indexOf("<", at);
                    if (end < 0) {
                        end = length;
                    }
                    _addText(parent, _unescape(input.substring(at, end)));
                    at = end;
                } else if (input.substr(at, 4) == "<!--") {
                    end = input.indexOf("-->", at + 4);
                    if (end < 0) {
                        Error.throwError(Error, 1094);
                    }
                    at = end + 3;
                } else if (input.substr(at, 9) == "<![CDATA[") {
                    end = input.indexOf("]]>", at + 9);
                    if (end < 0) {
                        Error.throwError(Error, 1091);
                    }
                    parent.appendChild(createTextNode(input.substring(at + 9, end)));
                    at = end + 3;
                } else if (input.substr(at, 2) == "<?") {
                    end = input.indexOf("?>", at + 2);
                    if (end < 0) {
                        Error.throwError(Error, 1092);
                    }
                    if (/^<\?xml\s/.test(input.substr(at, 6))) {
                        xmlDecl = (xmlDecl == null ? "" : xmlDecl) + input.substring(at, end + 2);
                    }
                    at = end + 2;
                } else if (input.substr(at, 2) == "<!") {
                    // Up to its own `>`: there may be declarations inside.
                    var depth:int = 0;
                    for (end = at; end < length; end++) {
                        var c:String = input.charAt(end);
                        if (c == "<") {
                            depth++;
                        } else if (c == ">" && --depth == 0) {
                            break;
                        }
                    }
                    if (end >= length) {
                        Error.throwError(Error, 1093);
                    }
                    docTypeDecl = input.substring(at, end + 1);
                    at = end + 1;
                } else if (input.charAt(at + 1) == "/") {
                    end = input.indexOf(">", at);
                    if (end < 0) {
                        Error.throwError(Error, 1090);
                    }
                    var closing:String = input.substring(at + 2, end).replace(/\s+$/, "");
                    if (parent === this || parent.nodeName != closing) {
                        Error.throwError(Error, 1096);
                    }
                    parent = parent.parentNode;
                    at = end + 1;
                } else {
                    var name:Array = /^[^\s\/>=]+/.exec(input.substr(at + 1, 1024));
                    if (name == null) {
                        Error.throwError(Error, 1090);
                    }
                    var node:XMLNode = createElement(name[0]);
                    at = _parseAttributes(input, at + 1 + name[0].length, node.attributes);
                    parent.appendChild(node);
                    if ("id" in node.attributes) {
                        idMap[node.attributes.id] = node;
                    }
                    if (input.charAt(at) == "/") {
                        at += 2;
                    } else {
                        at++;
                        parent = node;
                    }
                }
            }
            if (parent !== this) {
                Error.throwError(Error, 1096);
            }
        }

        private function _addText(parent:XMLNode, text:String):void {
            if (!ignoreWhite || /\S/.test(text)) {
                parent.appendChild(createTextNode(text));
            }
        }

        // Reads up to `>` or `/>` and gives its place.
        private static function _parseAttributes(input:String, at:int, into:Object):int {
            var length:int = input.length;
            while (true) {
                while (at < length && input.charCodeAt(at) <= 32) {
                    at++;
                }
                var c:String = input.charAt(at);
                if (c == ">" || (c == "/" && input.charAt(at + 1) == ">")) {
                    return at;
                }
                var start:int = at;
                while (at < length && input.charCodeAt(at) > 32 && "=/>".indexOf(input.charAt(at)) < 0) {
                    at++;
                }
                var name:String = input.substring(start, at);
                while (at < length && input.charCodeAt(at) <= 32) {
                    at++;
                }
                if (name == "" || input.charAt(at) != "=") {
                    Error.throwError(Error, 1090);
                }
                at++;
                while (at < length && input.charCodeAt(at) <= 32) {
                    at++;
                }
                var quote:String = input.charAt(at);
                if (quote != "\"" && quote != "'") {
                    Error.throwError(Error, 1090);
                }
                var end:int = input.indexOf(quote, at + 1);
                if (end < 0) {
                    Error.throwError(Error, 1095);
                }
                into[name] = _unescape(input.substring(at + 1, end));
                at = end + 1;
            }
            return at;
        }

        private static function _unescape(text:String):String {
            if (text.indexOf("&") < 0) {
                return text;
            }
            return text.replace(/&(#x[0-9a-fA-F]+|#[0-9]+|\w+);/g, function(all:String, name:String, ...rest):String {
                if (name.charAt(0) == "#") {
                    return name.charAt(1) == "x" ?
                        String.fromCharCode(parseInt(name.substr(2), 16)) :
                        String.fromCharCode(parseInt(name.substr(1), 10));
                }
                switch (name) {
                    case "amp": return "&";
                    case "lt": return "<";
                    case "gt": return ">";
                    case "quot": return "\"";
                    case "apos": return "'";
                    case "nbsp": return "\u00A0";
                }
                return all;
            });
        }

        public function createElement(name:String):XMLNode {
            return new XMLNode(XMLNodeType.ELEMENT_NODE, name);
        }

        public function createTextNode(text:String):XMLNode {
            return new XMLNode(XMLNodeType.TEXT_NODE, text);
        }

        override public function toString():String {
            return (xmlDecl == null ? "" : xmlDecl) + (docTypeDecl == null ? "" : docTypeDecl) + super.toString();
        }
    }
}
