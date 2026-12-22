// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class LoadVars
{
	var contentType:String;
	var loaded:Boolean;

	function LoadVars();

	function addRequestHeader(header:Object, headerValue:String):Void;
	function decode(queryString:String):Void;
	function getBytesLoaded():Number;
	function getBytesTotal():Number;
	function load(url:String):Boolean;
	function send(url:String, target:String, method:String):Boolean;
	function sendAndLoad(url:String, target:Object, method:String):Boolean;
	function toString():String;

	function onData(src:String):Void;
	function onLoad(success:Boolean):Void;

	// SWF Player 8 additions.
	function onHTTPStatus(httpStatus:Number):Void;
}
