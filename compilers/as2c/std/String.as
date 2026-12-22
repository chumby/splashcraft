// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class String
{
	var length:Number;

	function String(value:String);

	function charAt(index:Number):String;
	function charCodeAt(index:Number):Number;
	function concat(value:Object):String;
	function indexOf(value:String, startIndex:Number):Number;
	function lastIndexOf(value:String, startIndex:Number):Number;
	function slice(startIndex:Number, endIndex:Number):String;
	function split(delimiter:String, limit:Number):Array;
	function substr(startIndex:Number, length:Number):String;
	function substring(startIndex:Number, endIndex:Number):String;
	function toLowerCase():String;
	function toUpperCase():String;
	function toString():String;
	function valueOf():String;

	static function fromCharCode():String;

	function endswith(value:String):Number;
	function replace(what:String, by:String):String;
}
