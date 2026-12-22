// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Number
{
	static var MAX_VALUE:Number;
	static var MIN_VALUE:Number;
	static var NaN:Number;
	static var NEGATIVE_INFINITY:Number;
	static var POSITIVE_INFINITY:Number;

	function Number(value:Object);

	function toString(radix:Number):String;
	function valueOf():Number;
}
