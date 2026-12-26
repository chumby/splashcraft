package flash.desktop {
    import flash.errors.IllegalOperationError;
    import flash.system.System;

    // SplashCraft: keeps what the movie puts there; text also goes to the computer's clipboard.
    // Reading needs an Event.PASTE, which the player doesn't send, so it is refused.
    public class Clipboard {
        private static var _made:Boolean = false;
        private static var _generalClipboard:Clipboard = new Clipboard();

        private var _formats:Array = [];

        public static function get generalClipboard():Clipboard {
            return Clipboard._generalClipboard;
        }

        public function Clipboard() {
            if (_made) {
                Error.throwError(IllegalOperationError, 2178);
            }
            _made = true;
        }

        public function get formats():Array {
            return _formats.concat();
        }

        public function clear():void {
            _formats = [];
        }

        public function clearData(format:String):void {
            check(format, "format");
            var index:int = _formats.indexOf(format);
            if (index >= 0) {
                _formats.splice(index, 1);
            }
        }

        public function getData(
            format:String,
            transferMode:String = ClipboardTransferMode.ORIGINAL_PREFERRED
        ):Object {
            check(format, "format");
            Error.throwError(SecurityError, 2179);
        }

        public function hasFormat(format:String):Boolean {
            check(format, "format");
            return _formats.indexOf(format) >= 0;
        }

        public function setData(format:String, data:Object, serializable:Boolean = true):Boolean {
            check(format, "format");
            check(data, "data");
            if (format == ClipboardFormats.TEXT_FORMAT) {
                System.setClipboard(String(data));
            }
            add(format);
            return true;
        }

        public function setDataHandler(format:String, handler:Function, serializable:Boolean = true):Boolean {
            check(format, "format");
            check(handler, "handler");
            // Nothing asks later on: the text has to be there at once.
            if (format == ClipboardFormats.TEXT_FORMAT) {
                System.setClipboard(String(handler()));
            }
            add(format);
            return true;
        }

        private function add(format:String):void {
            if (_formats.indexOf(format) < 0) {
                _formats.push(format);
            }
        }

        private static function check(value:Object, name:String):void {
            if (value == null) {
                Error.throwError(TypeError, 2007, name);
            }
        }
    }
}
