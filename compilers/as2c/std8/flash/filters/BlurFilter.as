// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.BlurFilter extends flash.filters.BitmapFilter
{
	var blurX:Number;
	var blurY:Number;
	var quality:Number;

	function BlurFilter(blurX:Number, blurY:Number, quality:Number);

	function clone():flash.filters.BlurFilter;
}
