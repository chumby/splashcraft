// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.ColorMatrixFilter extends flash.filters.BitmapFilter
{
	var matrix:Array;

	function ColorMatrixFilter(matrix:Array);

	function clone():flash.filters.ColorMatrixFilter;
}
