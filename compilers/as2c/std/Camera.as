// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Camera
{
	static var names:Array;

	var activityLevel:Number;
	var bandwidth:Number;
	var currentFps:Number;
	var fps:Number;
	var height:Number;
	var index:Number;
	var motionLevel:Number;
	var motionTimeOut:Number;
	var muted:Boolean;
	var name:String;
	var quality:Number;
	var width:Number;

	static function get(index:Number):Camera;

	function setMode(width:Number, height:Number, fps:Number, favorArea:Boolean):Void;
	function setMotionLevel(motionLevel:Number, timeOut:Number):Void;
	function setQuality(bandwidth:Number, quality:Number):Void;

	function onActivity(active:Boolean):Void;
	function onStatus(infoObject:Object):Void;

	var keyFrameInterval:Number;
	var loopback:Boolean;
	var nativeModes:Array;
	function setKeyFrameInterval(interval:Number):Void;
	function setLoopback(compress:Boolean):Void;
}
