package flash.net {
    import __ruffle__.stub_constructor;

    import flash.errors.EOFError;
    import flash.errors.IOError;
    import flash.events.Event;
    import flash.events.EventDispatcher;
    import flash.utils.Endian;
    import flash.utils.IDataInput;
    import flash.utils.ByteArray;
    import flash.events.Event;
    import flash.events.HTTPStatusEvent;
    import flash.events.IOErrorEvent;
    import flash.events.ProgressEvent;
    import flash.events.SecurityErrorEvent;

    public class URLStream extends EventDispatcher implements IDataInput {
        private var _endian:String = Endian.BIG_ENDIAN;
        private var _connected:Boolean = false;
        private var _objectEncoding:uint = ObjectEncoding.DEFAULT;

        // FIXME - we currently implement `URLStream` using a `URLLoader`,
        // which means that content can't actually be "streamed" (it becomes
        // available all at once when the entire download finishes).
        // We should write an actual "streaming" implementation that exposes
        // content as it comes in over the network, but this will require changes
        // to `NavigatorBackend`. See https://github.com/ruffle-rs/ruffle/pull/11046
        private var _loader:URLLoader = new URLLoader();

        public function URLStream() {
            stub_constructor("flash.net.URLStream", "streaming support");

            this._loader.dataFormat = URLLoaderDataFormat.BINARY;
            var self = this;

            this._loader.addEventListener(Event.OPEN, function(e:*):void {
                self.dispatchEvent(new Event(Event.OPEN));
            });
            this._loader.addEventListener(Event.COMPLETE, function(e:*):void {
                self._loader.data.endian = self._endian;
                self.dispatchEvent(new Event(Event.COMPLETE));
            });
            this._loader.addEventListener(IOErrorEvent.IO_ERROR, function(e:*):void {
                self.dispatchEvent(new IOErrorEvent(IOErrorEvent.IO_ERROR));
            });
            this._loader.addEventListener(SecurityErrorEvent.SECURITY_ERROR, function(e:*):void {
                self.dispatchEvent(new SecurityErrorEvent(SecurityErrorEvent.SECURITY_ERROR));
            });
            this._loader.addEventListener(ProgressEvent.PROGRESS, function(e:*):void {
                self._loader.data.endian = self._endian;
                self.dispatchEvent(new ProgressEvent(ProgressEvent.PROGRESS, false, false, e.bytesLoaded, e.bytesTotal));
            });
            this._loader.addEventListener(HTTPStatusEvent.HTTP_STATUS, function(e:*):void {
                self.dispatchEvent(new HTTPStatusEvent(HTTPStatusEvent.HTTP_STATUS, false, false, e.status, e.redirected));
            });
        }

        public function get bytesAvailable():uint {
            if (!this._connected) {
                return this.input.bytesAvailable;
            }
            return this._loader.data ? this._loader.data.bytesAvailable : 0;
        }

        // SplashCraft: what has arrived; an error if nothing was loaded, as in the legacy player.
        private function get input():ByteArray {
            if (!this._connected) {
                throw new IOError("Error #2029: This URLStream object does not have a stream opened.", 2029);
            }
            if (!this._loader.data) {
                throw new flash.errors.EOFError("Error #2030: End of file was encountered.", 2030);
            }
            this._loader.data.objectEncoding = this._objectEncoding;
            return this._loader.data;
        }

        public function get connected():Boolean {
            return _connected;
        }

        public function get endian():String {
            return _endian;
        }

        public function set endian(value:String):void {
            if (value === Endian.BIG_ENDIAN || value === Endian.LITTLE_ENDIAN) {
                this._endian = value;
                if (this._loader.data) {
                    this._loader.data.endian = value;
                }
            } else {
                throw new ArgumentError("Error #2008: Parameter endian must be one of the accepted values.", 2008);
            }
        }

        public function load(request:URLRequest):void {
            this._loader.data = undefined;
            this._loader.load(request);
            this._connected = true;
        }

        public function close():void {
            this._loader.close();
            this._connected = false;
        }

        public function get objectEncoding():uint {
            return this._objectEncoding;
        }
        public function set objectEncoding(value:uint):void {
            // SplashCraft: kept, and used for reading objects.
            if (value != ObjectEncoding.AMF0 && value != ObjectEncoding.AMF3) {
                throw new ArgumentError("Error #2008: Parameter objectEncoding must be one of the accepted values.", 2008);
            }
            this._objectEncoding = value;
        }

        public function readBoolean():Boolean {
            return this.input.readBoolean();
        }

        public function readByte():int {
            return this.input.readByte();
        }

        public function readBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void {
            this.input.readBytes(bytes, offset, length);
        }

        public function readDouble():Number {
            return this.input.readDouble();
        }

        public function readFloat():Number {
            return this.input.readFloat();
        }

        public function readInt():int {
            return this.input.readInt();
        }

        public function readMultiByte(length:uint, charSet:String):String {
            return this.input.readMultiByte(length, charSet);
        }

        public function readObject():* {
            return this.input.readObject();
        }

        public function readShort():int {
            return this.input.readShort();
        }

        public function readUnsignedByte():uint {
            return this.input.readUnsignedByte();
        }

        public function readUnsignedInt():uint {
            return this.input.readUnsignedInt();
        }

        public function readUnsignedShort():uint {
            return this.input.readUnsignedShort();
        }

        public function readUTF():String {
            return this.input.readUTF();
        }

        public function readUTFBytes(length:uint):String {
            return this.input.readUTFBytes(length);
        }
    }
}
