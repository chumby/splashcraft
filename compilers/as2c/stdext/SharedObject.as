// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class SharedObject
{
	var data:Object;

	static function getLocal(name:String, localPath:String, secure:Boolean):SharedObject;
	static function getRemote(name:String, remotePath:String, persistence:Object, secure:Boolean):SharedObject;

	function clear():Void;
	function close():Void;
	function connect(connection:NetConnection):Boolean;
	function flush(minDiskSpace:Number):Object;
	function getSize():Number;
	function send(handlerName:String):Void;
	function setFps(updatesPerSecond:Number):Boolean;

	function onStatus(infoObject:Object):Void;
	function onSync(objArray:Array):Void;

	// SWF Lite 2.x additions.
	static function addListener():Void;
	static function removeListener(objectName:String):Void;
	static function deleteAll(url:String);
	static function getDiskUsage(url:String);
	static function getMaxSize():Number;
}
