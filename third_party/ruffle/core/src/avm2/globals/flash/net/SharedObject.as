package flash.net {
    import __ruffle__.stub_method;

    import flash.errors.IllegalOperationError;
    import flash.events.EventDispatcher;

    [Ruffle(Abstract)]
    public class SharedObject extends EventDispatcher {
        // NOTE: We currently always use AMF3 serialization; `objectEncoding` is only kept.
        private static var _defaultObjectEncoding:uint = ObjectEncoding.AMF3;
        // The player makes these objects without running initializers.
        private var _objectEncoding:uint;
        private var _encodingSet:Boolean;
        private var _client:Object;

        // SplashCraft: the rest of the class. There are no shared objects on a media server.
        public static function get defaultObjectEncoding():uint {
            return _defaultObjectEncoding;
        }

        public static function set defaultObjectEncoding(version:uint):void {
            checkEncoding(version);
            _defaultObjectEncoding = version;
        }

        private static function checkEncoding(version:uint):void {
            if (version != ObjectEncoding.AMF0 && version != ObjectEncoding.AMF3) {
                throw new ArgumentError("Error #2008: Parameter objectEncoding must be one of the accepted values.", 2008);
            }
        }

        public static function deleteAll(url:String):int {
            throw new IllegalOperationError("Error #2014: Feature is not available at this time.", 2014);
        }

        public static function getDiskUsage(url:String):int {
            throw new IllegalOperationError("Error #2014: Feature is not available at this time.", 2014);
        }

        public static function getRemote(
            name:String,
            remotePath:String = null,
            persistence:Object = false,
            secure:Boolean = false
        ):SharedObject {
            stub_method("flash.net.SharedObject", "getRemote");
            return null;
        }

        public static native function getLocal(
            name:String,
            localPath:String = null,
            secure:Boolean = false
        ):SharedObject;

        public native function get size():uint;
        public function get objectEncoding():uint {
            return this._encodingSet ? this._objectEncoding : _defaultObjectEncoding;
        }

        public function set objectEncoding(value:uint):void {
            checkEncoding(value);
            this._objectEncoding = value;
            this._encodingSet = true;
        }

        public function get client():Object {
            return this._client || this;
        }

        public function set client(object:Object):void {
            if (object == null) {
                throw new TypeError("Error #2004: One of the parameters is invalid.", 2004);
            }
            this._client = object;
        }

        public function set fps(updatesPerSecond:Number):void {}

        public function connect(myConnection:NetConnection, params:String = null):void {
            stub_method("flash.net.SharedObject", "connect");
        }

        public function send(...arguments):void {}

        public function setDirty(propertyName:String):void {}

        public native function flush(minDiskSpace:int = 0):String;
        public function close():void {}
        public native function clear():void;

        public function setProperty(propertyName:String, value:Object = null):void {
            this.data[propertyName] = value;
        }

        public native function get data():Object;
    }
}
