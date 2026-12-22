// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Color
{
	function Color(target:Object);

	function getRGB():Number;
	function getTransform():Object;
	function setRGB(offset:Number):Void;
	function setTransform(transformObject:Object):Void;
}
