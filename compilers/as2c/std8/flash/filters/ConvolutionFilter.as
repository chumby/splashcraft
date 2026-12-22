// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.filters.ConvolutionFilter extends flash.filters.BitmapFilter
{
	var alpha:Number;
	var bias:Number;
	var clamp:Boolean;
	var color:Number;
	var divisor:Number;
	var matrix:Array;
	var matrixX:Number;
	var matrixY:Number;
	var preserveAlpha:Boolean;

	function ConvolutionFilter(matrixX:Number, matrixY:Number, matrix:Array, divisor:Number, bias:Number, preserveAlpha:Boolean, clamp:Boolean, color:Number, alpha:Number);

	function clone():flash.filters.ConvolutionFilter;
}
