package flash.net {
    import __ruffle__.stub_method;
    import __ruffle__.stub_getter;
    import __ruffle__.stub_setter;

    import flash.net.NetConnection;
    import flash.net.NetStreamPlayOptions;
    import flash.net.NetStreamInfo;
    import flash.events.EventDispatcher;
    import flash.utils.ByteArray;
    import flash.media.Microphone;
    import flash.media.Camera;
    import flash.media.VideoStreamSettings;

    [Ruffle(InstanceAllocator)]
    public class NetStream extends EventDispatcher {
        public static const CONNECT_TO_FMS:String = "connectToFMS";
        public static const DIRECT_CONNECTIONS:String = "directConnections";

        // SplashCraft: values that are kept, with the legacy player's first ones.
        private var _audioReliable:Boolean = true;
        private var _dataReliable:Boolean = true;
        private var _videoReliable:Boolean = true;
        private var _backBufferTime:Number = 30;
        private var _bufferTimeMax:Number = 0;
        private var _maxPauseBufferTime:Number = 600;
        private var _checkPolicyFile:Boolean = false;
        private var _inBufferSeek:Boolean = false;
        private var _objectEncoding:uint;

        public function NetStream(connection:NetConnection, peer:String = CONNECT_TO_FMS) {
            if (connection == null) {
                throw new TypeError("Error #2007: Parameter connection must be non-null.", 2007);
            }
            if (!connection.connected) {
                throw new ArgumentError("Error #2126: NetConnection object must be connected.", 2126);
            }
            this._objectEncoding = connection.objectEncoding;
        }

        public function onPeerConnect(subscriber:NetStream):Boolean {
            return true;
        }

        public function appendBytes(bytes:ByteArray) {
            stub_method("flash.net.NetStream", "appendBytes");
        }

        public function appendBytesAction(action:String) {
            stub_method("flash.net.NetStream", "appendBytesAction");
        }

        public function attach(connection:NetConnection) {
            stub_method("flash.net.NetStream", "attach");
        }

        public function attachAudio(mic:Microphone) {
            stub_method("flash.net.NetStream", "attachAudio");
        }

        public function attachCamera(cam:Camera, ms:int = -1) {
            stub_method("flash.net.NetStream", "attachCamera");
        }

        public native function close();

        [API("674")]
        public function dispose() {
            stub_method("flash.net.NetStream", "dispose");
        }

        public native function pause();

        public native function play(...args);

        public function play2(param:NetStreamPlayOptions) {
            stub_method("flash.net.NetStream", "play2");
        }

        [API("663")]
        public function preloadEmbeddedData(param:NetStreamPlayOptions) {
            stub_method("flash.net.NetStream", "preloadEmbeddedData");
        }

        public function publish(name:String=null, type:String=null) {
            stub_method("flash.net.NetStream", "publish");
        }

        public function receiveAudio(flag:Boolean) {
            stub_method("flash.net.NetStream", "receiveAudio");
        }

        public function receiveVideo(flag:Boolean) {
            stub_method("flash.net.NetStream", "receiveVideo");
        }

        public function receiveVideoFPS(fps:Number) {
            stub_method("flash.net.NetStream", "receiveVideoFPS");
        }

        [API("690")]
        public static function resetDRMVouchers() {
            stub_method("flash.net.NetStream", "resetDRMVouchers");
        }

        public native function resume();

        public native function seek(offset:Number);

        public function send(handlerName:String, ...args) {
            stub_method("flash.net.NetStream", "send");
        }

        [API("661")]
        public function setDRMAuthenticationCredentials(userName:String, password:String, type:String) {
            stub_method("flash.net.NetStream", "setDRMAuthenticationCredentials");
        }

        public function step(frames:int) {
            stub_method("flash.net.NetStream", "step");
        }

        public native function togglePause();

        public function get audioReliable():Boolean {
            return this._audioReliable;
        }

        public function set audioReliable(isReliable:Boolean) {
            this._audioReliable = isReliable;
        }

        public function get audioSampleAccess():Boolean {
            stub_getter("flash.net.NetStream", "audioSampleAccess");
            return false;
        }

        public function set audioSampleAccess(isAccessible:Boolean) {
            stub_setter("flash.net.NetStream", "audioSampleAccess");
        }

        public function get backBufferLength():Number {
            stub_getter("flash.net.NetStream", "backBufferLength");
            return 0.0;
        }

        public function get backBufferTime():Number {
            return this._backBufferTime;
        }

        public function set backBufferTime(time:Number) {
            this._backBufferTime = time;
        }

        public native function get bufferLength():Number;

        public native function get bufferTime():Number;
        public native function set bufferTime(time:Number);

        public native function get videoCodec():uint;

        public native function get audioCodec():uint;

        public native function get decodedFrames():uint;

        public function get bufferTimeMax():Number {
            return this._bufferTimeMax;
        }

        public function set bufferTimeMax(time:Number) {
            this._bufferTimeMax = time;
        }

        public native function get bytesLoaded():uint;

        public native function get bytesTotal():uint;

        public function get checkPolicyFile():Boolean {
            return this._checkPolicyFile;
        }

        public function set checkPolicyFile(doCheck:Boolean) {
            this._checkPolicyFile = doCheck;
        }

        public native function get client():Object;

        public native function set client(client:Object);

        public native function get currentFPS():Number;

        public function get dataReliable():Boolean {
            return this._dataReliable;
        }

        public function set dataReliable(isReliable:Boolean) {
            this._dataReliable = isReliable;
        }

        public function get farID():String {
            stub_getter("flash.net.NetStream", "farID");
            return "";
        }

        public function get farNonce():String {
            stub_getter("flash.net.NetStream", "farNonce");
            return "";
        }

        public function get inBufferSeek():Boolean {
            return this._inBufferSeek;
        }

        public function set inBufferSeek(isInBuffer:Boolean) {
            this._inBufferSeek = isInBuffer;
        }

        public function get info():NetStreamInfo {
            stub_getter("flash.net.NetStream", "info");
            return new NetStreamInfo();
        }

        public function get liveDelay():Number {
            stub_getter("flash.net.NetStream", "liveDelay");
            return 0;
        }

        public function get maxPauseBufferTime():Number {
            return this._maxPauseBufferTime;
        }

        public function set maxPauseBufferTime(time:Number) {
            this._maxPauseBufferTime = time;
        }

        public function get multicastAvailabilitySendToAll():Boolean {
            stub_getter("flash.net.NetStream", "multicastAvailabilitySendToAll");
            return false;
        }

        public function set multicastAvailabilitySendToAll(toAll:Boolean) {
            stub_setter("flash.net.NetStream", "multicastAvailabilitySendToAll");
        }

        public function get multicastAvailabilityUpdatePeriod():Number {
            stub_getter("flash.net.NetStream", "multicastAvailabilityUpdatePeriod");
            return 0;
        }

        public function set multicastAvailabilityUpdatePeriod(period:Number) {
            stub_setter("flash.net.NetStream", "multicastAvailabilityUpdatePeriod");
        }

        public function get multicastFetchPeriod():Number {
            stub_getter("flash.net.NetStream", "multicastFetchPeriod");
            return 0;
        }

        public function set multicastFetchPeriod(period:Number) {
            stub_setter("flash.net.NetStream", "multicastFetchPeriod");
        }

        public function get multicastInfo():NetStreamMulticastInfo {
            return null;
        }

        public function get multicastPushNeighborLimit():Number {
            stub_getter("flash.net.NetStream", "multicastPushNeighborLimit");
            return 0;
        }

        public function set multicastPushNeighborLimit(limit:Number) {
            stub_setter("flash.net.NetStream", "multicastPushNeighborLimit");
        }

        public function get multicastRelayMarginDuration():Number {
            stub_getter("flash.net.NetStream", "multicastRelayMarginDuration");
            return 0;
        }

        public function set multicastRelayMarginDuration(dur:Number) {
            stub_setter("flash.net.NetStream", "multicastRelayMarginDuration");
        }

        public function get multicastWindowDuration():Number {
            stub_getter("flash.net.NetStream", "multicastWindowDuration");
            return 0;
        }

        public function set multicastWindowDuration(dur:Number) {
            stub_setter("flash.net.NetStream", "multicastWindowDuration");
        }

        public function get nearNonce():String {
            stub_getter("flash.net.NetStream", "nearNonce");
            return "";
        }

        public function get objectEncoding():uint {
            return this._objectEncoding;
        }

        public function get peerStreams():Array {
            stub_getter("flash.net.NetStream", "peerStreams");
            return [];
        }

        public native function get soundTransform():flash.media.SoundTransform;
        public native function set soundTransform(tf:flash.media.SoundTransform);

        public native function get time():Number;

        public function get useHardwareDecoder():Boolean {
            stub_getter("flash.net.NetStream", "useHardwareDecoder");
            return true;
        }

        public function set useHardwareDecoder(dec:Boolean) {
            stub_setter("flash.net.NetStream", "useHardwareDecoder");
        }

        [API("680")]
        public function get useJitterBuffer():Boolean {
            stub_getter("flash.net.NetStream", "useJitterBuffer");
            return false;
        }

        [API("680")]
        public function set useJitterBuffer(jbuf:Boolean) {
            stub_setter("flash.net.NetStream", "useJitterBuffer");
        }

        public function get videoReliable():Boolean {
            return this._videoReliable;
        }

        public function set videoReliable(isReliable:Boolean) {
            this._videoReliable = isReliable;
        }

        public function get videoSampleAccess():Boolean {
            stub_getter("flash.net.NetStream", "videoSampleAccess");
            return false;
        }

        public function set videoSampleAccess(isReadable:Boolean) {
            stub_setter("flash.net.NetStream", "videoSampleAccess");
        }

        [API("674")]
        public function get videoStreamSettings():VideoStreamSettings {
            stub_getter("flash.net.NetStream", "videoStreamSettings");
            return null;
        }

        [API("674")]
        public function set videoStreamSettings(settings:VideoStreamSettings) {
            stub_setter("flash.net.NetStream", "videoStreamSettings");
        }
    }
}
