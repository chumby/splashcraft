// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.display.BitmapData
{
	var height:Number;
	var rectangle:flash.geom.Rectangle;
	var transparent:Boolean;
	var width:Number;

	function BitmapData(width:Number, height:Number, transparent:Boolean, fillColor:Number);

	static function loadBitmap(id:String):flash.display.BitmapData;

	function applyFilter(sourceBitmap:flash.display.BitmapData, sourceRect:flash.geom.Rectangle, destPoint:flash.geom.Point, filter:flash.filters.BitmapFilter):Number;
	function clone():flash.display.BitmapData;
	function colorTransform(rect:flash.geom.Rectangle, colorTransform:flash.geom.ColorTransform):Void;
	function copyChannel(sourceBitmap:flash.display.BitmapData, sourceRect:flash.geom.Rectangle, destPoint:flash.geom.Point, sourceChannel:Number, destChannel:Number):Void;
	function copyPixels(sourceBitmap:flash.display.BitmapData, sourceRect:flash.geom.Rectangle, destPoint:flash.geom.Point, alphaBitmap:flash.display.BitmapData, alphaPoint:flash.geom.Point, mergeAlpha:Boolean):Void;
	function dispose():Void;
	function draw(source:Object, matrix:flash.geom.Matrix, colorTransform:flash.geom.ColorTransform, blendMode:Object, clipRect:flash.geom.Rectangle, smooth:Boolean):Void;
	function fillRect(rect:flash.geom.Rectangle, color:Number):Void;
	function floodFill(x:Number, y:Number, color:Number):Void;
	function generateFilterRect(sourceRect:flash.geom.Rectangle, filter:flash.filters.BitmapFilter):flash.geom.Rectangle;
	function getColorBoundsRect(mask:Number, color:Number, findColor:Boolean):flash.geom.Rectangle;
	function getPixel(x:Number, y:Number):Number;
	function getPixel32(x:Number, y:Number):Number;
	function hitTest(firstPoint:flash.geom.Point, firstAlphaThreshold:Number, secondObject:Object, secondBitmapPoint:flash.geom.Point, secondAlphaThreshold:Number):Boolean;
	function merge(sourceBitmap:flash.display.BitmapData, sourceRect:flash.geom.Rectangle, destPoint:flash.geom.Point, redMult:Number, greenMult:Number, blueMult:Number, alphaMult:Number):Void;
	function noise(randomSeed:Number, low:Number, high:Number, channelOptions:Number, grayScale:Boolean):Void;
	function paletteMap(sourceBitmap:flash.display.BitmapData, sourceRect:flash.geom.Rectangle, destPoint:flash.geom.Point, redArray:Array, greenArray:Array, blueArray:Array, alphaArray:Array):Void;
	function perlinNoise(baseX:Number, baseY:Number, numOctaves:Number, randomSeed:Number, stitch:Boolean, fractalNoise:Boolean, channelOptions:Number, grayScale:Boolean, offsets:Object):Void;
	function pixelDissolve(sourceBitmap:flash.display.BitmapData, sourceRect:flash.geom.Rectangle, destPoint:flash.geom.Point, randomSeed:Number, numPixels:Number, fillColor:Number):Number;
	function scroll(x:Number, y:Number):Void;
	function setPixel(x:Number, y:Number, color:Number):Void;
	function setPixel32(x:Number, y:Number, color:Number):Void;
	function threshold(sourceBitmap:flash.display.BitmapData, sourceRect:flash.geom.Rectangle, destPoint:flash.geom.Point, operation:String, threshold:Number, color:Number, mask:Number, copySource:Boolean):Number;

	// SWF Player 9 additions.
	function compare(otherBitmapData:flash.display.BitmapData):Object;
}
