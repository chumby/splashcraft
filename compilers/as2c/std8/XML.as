// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class XML extends XMLNode
{
	var contentType:String;
	var docTypeDecl:String;
	var ignoreWhite:Boolean;
	var loaded:Boolean;
	var status:Number;
	var xmlDecl:String;

	function XML(text:String);

	function addRequestHeader(header:Object, headerValue:String):Void;
	function createElement(name:String):XMLNode;
	function createTextNode(value:String):XMLNode;
	function getBytesLoaded():Number;
	function getBytesTotal():Number;
	function load(url:String):Boolean;
	function parseXML(value:String):Void;
	function send(url:String, target:String, method:String):Boolean;
	function sendAndLoad(url:String, resultXML:XML):Void;

	function onData(src:String):Void;
	function onLoad(success:Boolean):Void;

	// SWF Player 8 additions.
	var idMap:Object;

	function onHTTPStatus(httpStatus:Number):Void;

	function getRequestHeader(name:String):Object;
	function getRequestHeaders():Object;
	function getResponseBody():Object;
	function getResponseHeader(name:String):Object;
	function getResponseHeaders():Object;
}
