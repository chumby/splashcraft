// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class NetConnection
{
	var isConnected:Boolean;
	var uri:String;

	function NetConnection();

	function addHeader(name:String, mustUnderstand:Boolean, value:Object):Void;
	function call(remoteMethod:String, resultObject:Object):Void;
	function close():Void;
	function connect(targetURI:String):Boolean;

	function onResult(result:Object):Void;
	function onStatus(infoObject:Object):Void;

	// SWF Player 10 additions.
	var protocol:String;
}
