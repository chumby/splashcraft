// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.geom.Rectangle
{
	var bottom:Number;
	var bottomRight:flash.geom.Point;
	var height:Number;
	var left:Number;
	var right:Number;
	var size:flash.geom.Point;
	var top:Number;
	var topLeft:flash.geom.Point;
	var width:Number;
	var x:Number;
	var y:Number;

	function Rectangle(x:Number, y:Number, width:Number, height:Number);

	function clone():flash.geom.Rectangle;
	function contains(x:Number, y:Number):Boolean;
	function containsPoint(pt:flash.geom.Point):Boolean;
	function containsRectangle(rect:flash.geom.Rectangle):Boolean;
	function equals(toCompare:Object):Boolean;
	function inflate(dx:Number, dy:Number):Void;
	function inflatePoint(pt:flash.geom.Point):Void;
	function intersection(toIntersect:flash.geom.Rectangle):flash.geom.Rectangle;
	function intersects(toIntersect:flash.geom.Rectangle):Boolean;
	function isEmpty():Boolean;
	function offset(dx:Number, dy:Number):Void;
	function offsetPoint(pt:flash.geom.Point):Void;
	function setEmpty():Void;
	function toString():String;
	function union(toUnion:flash.geom.Rectangle):flash.geom.Rectangle;
}
