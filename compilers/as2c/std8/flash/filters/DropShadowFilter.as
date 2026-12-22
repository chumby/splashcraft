// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.DropShadowFilter extends flash.filters.BitmapFilter
{
	var alpha:Number;
	var angle:Number;
	var blurX:Number;
	var blurY:Number;
	var color:Number;
	var distance:Number;
	var hideObject:Boolean;
	var inner:Boolean;
	var knockout:Boolean;
	var quality:Number;
	var strength:Number;

	function DropShadowFilter(distance:Number, angle:Number, color:Number, alpha:Number, blurX:Number, blurY:Number, strength:Number, quality:Number, inner:Boolean, knockout:Boolean, hideObject:Boolean);

	function clone():flash.filters.DropShadowFilter;
}
