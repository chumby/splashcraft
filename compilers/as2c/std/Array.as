// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class Array
{
	static var CASEINSENSITIVE:Number;
	static var DESCENDING:Number;
	static var UNIQUESORT:Number;
	static var RETURNINDEXEDARRAY:Number;
	static var NUMERIC:Number;

	var length:Number;

	function Array(value:Object);

	function concat(value:Object):Array;
	function join(delimiter:String):String;
	function pop():Object;
	function push(value:Object):Number;
	function reverse():Void;
	function shift():Object;
	function slice(startIndex:Number, endIndex:Number):Array;
	function sort(compareFunction:Object, options:Number):Array;
	function sortOn(fieldName:Object, options:Object):Array;
	function splice(startIndex:Number, deleteCount:Number, value:Object):Array;
	function toString():String;
	function unshift(value:Object):Number;
}
