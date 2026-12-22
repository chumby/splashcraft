// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class NetStream
{
	var bufferLength:Number;
	var bufferTime:Number;
	var bytesLoaded:Number;
	var bytesTotal:Number;
	var currentFps:Number;
	var time:Number;

	function NetStream(connection:NetConnection);

	function attachAudio(source:Microphone):Void;
	function attachVideo(source:Camera, snapshotMilliseconds:Number):Void;
	function close():Void;
	function pause(flag:Boolean):Void;
	function play(name:Object, start:Number, len:Number, reset:Object):Void;
	function publish(name:Object, howToPublish:String):Void;
	function receiveAudio(flag:Boolean):Void;
	function receiveVideo(flag:Object):Void;
	function seek(offset:Number):Void;
	function send(handlerName:String):Void;
	function setBufferTime(bufferTime:Number):Void;

	function onCuePoint(infoObject:Object):Void;
	function onMetaData(infoObject:Object):Void;
	function onStatus(infoObject:Object):Void;

	// SWF Player 8 additions.
	var checkPolicyFile:Boolean;

	var liveDelay:Number;
	function onResult(streamID:Number);

	// SWF Player 10 additions.
	var maxPauseBufferTime:Number;
	function getInfo():Object;
	function play2(parameters:Object):Void;
}
