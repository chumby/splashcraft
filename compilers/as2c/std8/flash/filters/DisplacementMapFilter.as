// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.DisplacementMapFilter extends flash.filters.BitmapFilter
{
	var alpha:Number;
	var color:Number;
	var componentX:Number;
	var componentY:Number;
	var mapBitmap:flash.display.BitmapData;
	var mapPoint:flash.geom.Point;
	var mode:String;
	var scaleX:Number;
	var scaleY:Number;

	function DisplacementMapFilter(mapBitmap:flash.display.BitmapData, mapPoint:flash.geom.Point, componentX:Number, componentY:Number, scaleX:Number, scaleY:Number, mode:String, color:Number, alpha:Number);

	function clone():flash.filters.DisplacementMapFilter;
}
