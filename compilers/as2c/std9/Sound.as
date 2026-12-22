// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Sound
{
	var duration:Number;
	var id3:Object;
	var position:Number;

	function Sound(target:Object);

	function attachSound(id:String):Void;
	function getBytesLoaded():Number;
	function getBytesTotal():Number;
	function getPan():Number;
	function getTransform():Object;
	function getVolume():Number;
	function loadSound(url:String, isStreaming:Boolean):Void;
	function setPan(value:Number):Void;
	function setTransform(transformObject:Object):Void;
	function setVolume(value:Number):Void;
	function start(secondOffset:Number, loops:Number):Void;
	function stop(linkageID:String):Void;

	function onID3():Void;
	function onLoad(success:Boolean):Void;
	function onSoundComplete():Void;

	// SWF Player 8 and 9 additions.
	var checkPolicyFile:Boolean;

	var ID3:Object;
	function getDuration():Number;
	function getPosition():Number;
	function setDuration(milliseconds:Number):Void;
	function setPosition(milliseconds:Number):Void;
}
