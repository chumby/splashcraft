package flash.printing {
    import flash.display.Sprite;
    import flash.events.EventDispatcher;
    import flash.geom.Rectangle;

    // SplashCraft: the members, so that movies can ask; there is no printing, and start() says so.
    public class PrintJob extends EventDispatcher {
        public static function get isSupported():Boolean {
            return false;
        }

        public function get orientation():String {
            return "0";
        }

        public function get pageWidth():int {
            return 0;
        }

        public function get pageHeight():int {
            return 0;
        }

        public function get paperWidth():int {
            return 0;
        }

        public function get paperHeight():int {
            return 0;
        }

        public function start():Boolean {
            return false;
        }

        public function addPage(
            sprite:Sprite,
            printArea:Rectangle = null,
            options:PrintJobOptions = null,
            frameNum:int = 0
        ):void {
            Error.throwError(Error, 2057);
        }

        public function send():void {}
    }
}
