// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.BevelFilter extends flash.filters.BitmapFilter
{
	var angle:Number;
	var blurX:Number;
	var blurY:Number;
	var distance:Number;
	var highlightAlpha:Number;
	var highlightColor:Number;
	var knockout:Boolean;
	var quality:Number;
	var shadowAlpha:Number;
	var shadowColor:Number;
	var strength:Number;
	var type:String;

	function BevelFilter(distance:Number, angle:Number, highlightColor:Number, highlightAlpha:Number, shadowColor:Number, shadowAlpha:Number, blurX:Number, blurY:Number, strength:Number, quality:Number, type:String, knockout:Boolean);

	function clone():flash.filters.BevelFilter;
}
