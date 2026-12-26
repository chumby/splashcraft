package flash.text.engine {
    import flash.events.EventDispatcher;

    [API("662")]
    public final class GroupElement extends ContentElement {
        public function GroupElement(
            elements:Vector.<ContentElement> = null,
            elementFormat:ElementFormat = null,
            eventMirror:EventDispatcher = null,
            textRotation:String = "rotate0"
        ) {
            super(elementFormat, eventMirror, textRotation);

            this.init();
            this.setElements(elements);
        }

        private native function init():void;

        public native function get elementCount():int;

        public native function getElementAt(index:int):ContentElement;

        public function getElementIndex(testElement:ContentElement):int {
            for (var i:int = 0; i < this.elementCount; i ++) {
                var element:ContentElement = this.getElementAt(i);
                if (testElement == element) {
                    return i;
                }
            }

            return -1;
        }

        public native function setElements(elements:Vector.<ContentElement>):void;

        public native function replaceElements(
            beginIndex:int,
            endIndex:int,
            newElements:Vector.<ContentElement>
        ):Vector.<ContentElement>;

        // TODO: This method should probably be implemented in native code
        public function splitTextElement(elementIndex:int, splitIndex:int):TextElement {
            var element:ContentElement = this.getElementAt(elementIndex);
            if (!(element instanceof TextElement)) {
                throw new ArgumentError("Error #2004: One of the parameters is invalid.", 2004);
            }

            var text:String = element.text;
            if (splitIndex < 0 || splitIndex >= text.length) {
                throw new RangeError("Error #2006: The supplied index is out of bounds.", 2006);
            }
            element.text = text.slice(0, splitIndex);

            var newTextElement:TextElement = new TextElement(
                text.slice(splitIndex), element.elementFormat, element.eventMirror, element.textRotation
            );
            this.replaceElements(
                elementIndex + 1,
                elementIndex + 1,
                Vector.<ContentElement>([newTextElement])
            );
            return newTextElement;
        }

        // SplashCraft: the rest of the class.
        public function getElementAtCharIndex(charIndex:int):ContentElement {
            var start:int = 0;
            for (var i:int = 0; i < this.elementCount && charIndex >= 0; i++) {
                var element:ContentElement = this.getElementAt(i);
                start += element.rawText == null ? 0 : element.rawText.length;
                if (charIndex < start) {
                    return element;
                }
            }
            Error.throwError(RangeError, 2006);
        }

        public function mergeTextElements(beginIndex:int, endIndex:int):TextElement {
            checkRange(beginIndex, endIndex);
            var text:String = "";
            for (var i:int = beginIndex; i < endIndex; i++) {
                var element:TextElement = this.getElementAt(i) as TextElement;
                if (!element) {
                    Error.throwError(ArgumentError, 2004);
                }
                text += element.text == null ? "" : element.text;
            }
            var first:ContentElement = this.getElementAt(beginIndex);
            var merged:TextElement = new TextElement(
                text, first.elementFormat, first.eventMirror, first.textRotation
            );
            this.replaceElements(beginIndex, endIndex, Vector.<ContentElement>([merged]));
            return merged;
        }

        public function groupElements(beginIndex:int, endIndex:int):GroupElement {
            checkRange(beginIndex, endIndex);
            var group:GroupElement = new GroupElement();
            group.setElements(this.replaceElements(beginIndex, endIndex, Vector.<ContentElement>([group])));
            return group;
        }

        public function ungroupElements(groupIndex:int):void {
            var group:GroupElement = this.getElementAt(groupIndex) as GroupElement;
            if (!group) {
                Error.throwError(ArgumentError, 2004);
            }
            var inside:Vector.<ContentElement> = group.replaceElements(0, group.elementCount, null);
            this.replaceElements(groupIndex, groupIndex + 1, inside);
        }

        private function checkRange(beginIndex:int, endIndex:int):void {
            if (beginIndex < 0 || endIndex > this.elementCount || beginIndex >= endIndex) {
                Error.throwError(RangeError, 2006);
            }
        }
    }
}
