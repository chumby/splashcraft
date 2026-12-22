// flash.filters.as — bitmap filter effects for display objects and BitmapData.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.filters {
// The base class of all filters; assign filters through DisplayObject.filters.
class BitmapFilter {
	// Returns a copy of the filter.
	function clone():BitmapFilter;
}
// Quality settings for blur-based filters.
class BitmapFilterQuality {
	static const HIGH:int;
	static const LOW:int;
	static const MEDIUM:int;
}
// Where a bevel or glow is placed relative to the object.
class BitmapFilterType {
	static const FULL:String;
	static const INNER:String;
	static const OUTER:String;
}
// Blurs the object.
class BlurFilter extends BitmapFilter {
	// The horizontal blur amount in pixels.
	var blurX:Number;
	// The vertical blur amount in pixels.
	var blurY:Number;
	// How many times the blur is applied (1 to 15).
	var quality:int;
	function BlurFilter(blurX:Number = 4.0, blurY:Number = 4.0, quality:int = 1);
}
// Adds a drop shadow.
class DropShadowFilter extends BitmapFilter {
	var alpha:Number;
	// The direction of the shadow in degrees.
	var angle:Number;
	var blurX:Number;
	var blurY:Number;
	var color:uint;
	// The offset of the shadow in pixels.
	var distance:Number;
	var hideObject:Boolean;
	var inner:Boolean;
	var knockout:Boolean;
	var quality:int;
	var strength:Number;
	function DropShadowFilter(distance:Number = 4.0, angle:Number = 45, color:uint = 0, alpha:Number = 1.0, blurX:Number = 4.0, blurY:Number = 4.0, strength:Number = 1.0, quality:int = 1, inner:Boolean = false, knockout:Boolean = false, hideObject:Boolean = false);
}
// Adds a glow around or inside the object.
class GlowFilter extends BitmapFilter {
	var alpha:Number;
	var blurX:Number;
	var blurY:Number;
	// The glow colour.
	var color:uint;
	var inner:Boolean;
	var knockout:Boolean;
	var quality:int;
	var strength:Number;
	function GlowFilter(color:uint = 0xFF0000, alpha:Number = 1.0, blurX:Number = 6.0, blurY:Number = 6.0, strength:Number = 2, quality:int = 1, inner:Boolean = false, knockout:Boolean = false);
}
// Adds a raised bevel with highlight and shadow colours.
class BevelFilter extends BitmapFilter {
	var angle:Number;
	var blurX:Number;
	var blurY:Number;
	var distance:Number;
	var highlightAlpha:Number;
	var highlightColor:uint;
	var knockout:Boolean;
	var quality:int;
	var shadowAlpha:Number;
	var shadowColor:uint;
	var strength:Number;
	var type:String;
	function BevelFilter(distance:Number = 4.0, angle:Number = 45, highlightColor:uint = 0xFFFFFF, highlightAlpha:Number = 1.0, shadowColor:uint = 0x000000, shadowAlpha:Number = 1.0, blurX:Number = 4.0, blurY:Number = 4.0, strength:Number = 1, quality:int = 1, type:String = "inner", knockout:Boolean = false);
}
// Adds a glow coloured by a gradient.
class GradientGlowFilter extends BitmapFilter {
	var alphas:Array;
	var angle:Number;
	var blurX:Number;
	var blurY:Number;
	var colors:Array;
	var distance:Number;
	var knockout:Boolean;
	var quality:int;
	var ratios:Array;
	var strength:Number;
	var type:String;
	function GradientGlowFilter(distance:Number = 4.0, angle:Number = 45, colors:Array = null, alphas:Array = null, ratios:Array = null, blurX:Number = 4.0, blurY:Number = 4.0, strength:Number = 1, quality:int = 1, type:String = "inner", knockout:Boolean = false);
}
// Adds a bevel coloured by a gradient.
class GradientBevelFilter extends BitmapFilter {
	var alphas:Array;
	var angle:Number;
	var blurX:Number;
	var blurY:Number;
	var colors:Array;
	var distance:Number;
	var knockout:Boolean;
	var quality:int;
	var ratios:Array;
	var strength:Number;
	var type:String;
	function GradientBevelFilter(distance:Number = 4.0, angle:Number = 45, colors:Array = null, alphas:Array = null, ratios:Array = null, blurX:Number = 4.0, blurY:Number = 4.0, strength:Number = 1, quality:int = 1, type:String = "inner", knockout:Boolean = false);
}
// Transforms colours with a 4x5 matrix (20 numbers).
class ColorMatrixFilter extends BitmapFilter {
	// The 20 matrix values, row by row.
	var matrix:Array;
	function ColorMatrixFilter(matrix:Array = null);
}
// Applies a convolution kernel, for effects like sharpen, emboss and edge detection.
class ConvolutionFilter extends BitmapFilter {
	var alpha:Number;
	var bias:Number;
	var clamp:Boolean;
	var color:uint;
	var divisor:Number;
	var matrix:Array;
	var matrixX:Number;
	var matrixY:Number;
	var preserveAlpha:Boolean;
	function ConvolutionFilter(matrixX:Number = 0, matrixY:Number = 0, matrix:Array = null, divisor:Number = 1.0, bias:Number = 0.0, preserveAlpha:Boolean = true, clamp:Boolean = true, color:uint = 0, alpha:Number = 0.0);
}
// Displaces pixels by the colour values of a map bitmap.
class DisplacementMapFilter extends BitmapFilter {
	var alpha:Number;
	var color:uint;
	var componentX:uint;
	var componentY:uint;
	var mapBitmap:BitmapData;
	var mapPoint:Point;
	var mode:String;
	var scaleX:Number;
	var scaleY:Number;
	function DisplacementMapFilter(mapBitmap:BitmapData = null, mapPoint:Point = null, componentX:uint = 0, componentY:uint = 0, scaleX:Number = 0.0, scaleY:Number = 0.0, mode:String = "wrap", color:uint = 0, alpha:Number = 0.0);
}
// How DisplacementMapFilter treats pixels displaced from outside the image.
class DisplacementMapFilterMode {
	static const CLAMP:String;
	static const COLOR:String;
	static const IGNORE:String;
	static const WRAP:String;
}
// Applies a Pixel Bender shader as a filter.
class ShaderFilter extends BitmapFilter {
	var bottomExtension:int;
	var leftExtension:int;
	var rightExtension:int;
	var shader:Shader;
	var topExtension:int;
	function ShaderFilter(shader:Shader = null);
}
}
