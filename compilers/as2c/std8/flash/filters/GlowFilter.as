// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.GlowFilter extends flash.filters.BitmapFilter
{
	var alpha:Number;
	var blurX:Number;
	var blurY:Number;
	var color:Number;
	var inner:Boolean;
	var knockout:Boolean;
	var quality:Number;
	var strength:Number;

	function GlowFilter(color:Number, alpha:Number, blurX:Number, blurY:Number, strength:Number, quality:Number, inner:Boolean, knockout:Boolean);

	function clone():flash.filters.GlowFilter;
}
