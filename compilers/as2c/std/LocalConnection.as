// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class LocalConnection
{
	function LocalConnection();

	function close():Void;
	function connect(connectionName:String):Boolean;
	function domain():String;
	function send(connectionName:String, methodName:String):Boolean;

	function allowDomain(sendingDomain:String):Boolean;
	function allowInsecureDomain(sendingDomain:String):Boolean;
	function onStatus(infoObject:Object):Void;
}
