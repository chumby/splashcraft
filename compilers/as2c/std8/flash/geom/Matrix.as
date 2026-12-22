// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.geom.Matrix
{
	var a:Number;
	var b:Number;
	var c:Number;
	var d:Number;
	var tx:Number;
	var ty:Number;

	function Matrix(a:Number, b:Number, c:Number, d:Number, tx:Number, ty:Number);

	function clone():flash.geom.Matrix;
	function concat(m:flash.geom.Matrix):Void;
	function createBox(scaleX:Number, scaleY:Number, rotation:Number, tx:Number, ty:Number):Void;
	function createGradientBox(width:Number, height:Number, rotation:Number, tx:Number, ty:Number):Void;
	function deltaTransformPoint(pt:flash.geom.Point):flash.geom.Point;
	function identity():Void;
	function invert():Void;
	function rotate(angle:Number):Void;
	function scale(sx:Number, sy:Number):Void;
	function toString():String;
	function transformPoint(pt:flash.geom.Point):flash.geom.Point;
	function translate(tx:Number, ty:Number):Void;
}
