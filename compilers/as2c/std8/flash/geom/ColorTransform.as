// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.geom.ColorTransform
{
	var alphaMultiplier:Number;
	var alphaOffset:Number;
	var blueMultiplier:Number;
	var blueOffset:Number;
	var greenMultiplier:Number;
	var greenOffset:Number;
	var redMultiplier:Number;
	var redOffset:Number;
	var rgb:Number;

	function ColorTransform(redMultiplier:Number, greenMultiplier:Number, blueMultiplier:Number, alphaMultiplier:Number, redOffset:Number, greenOffset:Number, blueOffset:Number, alphaOffset:Number);

	function concat(second:flash.geom.ColorTransform):Void;
	function toString():String;
}
