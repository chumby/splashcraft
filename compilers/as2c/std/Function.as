// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class Function
{
	var prototype:Object;

	function apply(thisObject:Object, argArray:Array);
	function call(thisObject:Object);

	function toString():String;
}
