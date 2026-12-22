// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.GradientBevelFilter extends flash.filters.BitmapFilter
{
	var alphas:Array;
	var angle:Number;
	var blurX:Number;
	var blurY:Number;
	var colors:Array;
	var distance:Number;
	var knockout:Boolean;
	var quality:Number;
	var ratios:Array;
	var strength:Number;
	var type:String;

	function GradientBevelFilter(distance:Number, angle:Number, colors:Array, alphas:Array, ratios:Array, blurX:Number, blurY:Number, strength:Number, quality:Number, type:String, knockout:Boolean);

	function clone():flash.filters.GradientBevelFilter;
}
