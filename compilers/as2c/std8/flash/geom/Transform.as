// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.geom.Transform
{
	var colorTransform:flash.geom.ColorTransform;
	var concatenatedColorTransform:flash.geom.ColorTransform;
	var concatenatedMatrix:flash.geom.Matrix;
	var matrix:flash.geom.Matrix;
	var pixelBounds:flash.geom.Rectangle;

	function Transform(mc:MovieClip);
}
