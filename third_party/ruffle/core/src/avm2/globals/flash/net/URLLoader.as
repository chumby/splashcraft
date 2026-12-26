package flash.net {
    import flash.errors.IOError;
    import flash.events.EventDispatcher;
    import flash.net.URLRequest;

    public class URLLoader extends EventDispatcher {
        [Ruffle(NativeAccessible)]
        public var data:*;

        [Ruffle(NativeAccessible)]
        public var dataFormat:String = "text";

        [Ruffle(NativeAccessible)]
        public var bytesLoaded:uint;

        [Ruffle(NativeAccessible)]
        public var bytesTotal:uint;

        // SplashCraft: which loading is under way; an answer to another one is dropped. 0 before the first.
        [Ruffle(NativeAccessible)]
        private var _loading:int;

        public function URLLoader(request:URLRequest = null) {
            if (request != null) {
                this.load(request);
            }
        }

        public native function load(request:URLRequest):void;

        public function close():void {
            if (this._loading == 0) {
                throw new IOError("Error #2029: This URLStream object does not have a stream opened.", 2029);
            }
            this._loading++;
        }
    }
}
