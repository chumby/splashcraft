package flash.ui {
    [Ruffle(Abstract)]
    public final class Multitouch {
        private static var _inputMode:String = MultitouchInputMode.GESTURE;

        public static function get inputMode():String {
            return _inputMode;
        }

        public static function set inputMode(value:String):void {
            if (value != MultitouchInputMode.GESTURE && value != MultitouchInputMode.NONE
                && value != MultitouchInputMode.TOUCH_POINT) {
                throw new ArgumentError("Error #2008: Parameter inputMode must be one of the accepted values.", 2008);
            }
            _inputMode = value;
        }

        // SplashCraft: there is no touch screen.
        public static function get maxTouchPoints():int {
            return 0;
        }

        public static function get supportedGestures():Vector.<String> {
            return null;
        }

        public static function get supportsTouchEvents():Boolean {
            return false;
        }

        public static function get supportsGestureEvents():Boolean {
            return false;
        }
    }
}
