// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class XMLSocket
{
	function XMLSocket();

	function close():Void;
	function connect(host:String, port:Number):Boolean;
	function send(data:Object):Void;

	function onClose():Void;
	function onConnect(success:Boolean):Void;
	function onData(src:String):Void;
	function onXML(src:XML):Void;

	// SWF Player 10 additions.
	var timeout:Number;
}
