// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.geom.Point
{
	var length:Number;
	var x:Number;
	var y:Number;

	function Point(x:Number, y:Number);

	static function distance(pt1:flash.geom.Point, pt2:flash.geom.Point):Number;
	static function interpolate(pt1:flash.geom.Point, pt2:flash.geom.Point, f:Number):flash.geom.Point;
	static function polar(len:Number, angle:Number):flash.geom.Point;

	function add(v:flash.geom.Point):flash.geom.Point;
	function clone():flash.geom.Point;
	function equals(toCompare:Object):Boolean;
	function normalize(length:Number):Void;
	function offset(dx:Number, dy:Number):Void;
	function subtract(v:flash.geom.Point):flash.geom.Point;
	function toString():String;
}
