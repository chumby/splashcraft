// flash.geom.as — points, rectangles, matrices and transforms.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.geom {
// A point in two-dimensional space.
class Point {
	// The distance from (0, 0) to the point.
	var length:Number;
	var x:Number;
	var y:Number;
	function Point(x:Number = 0, y:Number = 0);
	// Returns the sum of this point and another.
	function add(v:Point):Point;
	function clone():Point;
	// Returns the distance between two points.
	static function distance(pt1:Point, pt2:Point):Number;
	function equals(toCompare:Point):Boolean;
	// Returns a point between two points; f = 1 gives pt1, f = 0 gives pt2.
	static function interpolate(pt1:Point, pt2:Point, f:Number):Point;
	function normalize(thickness:Number):void;
	function offset(dx:Number, dy:Number):void;
	// Returns a point from an angle in radians and a distance.
	static function polar(len:Number, angle:Number):Point;
	function subtract(v:Point):Point;
	function toString():String;
}
// An axis-aligned rectangle given by its top-left corner, width and height.
class Rectangle {
	var bottom:Number;
	var bottomRight:Point;
	var height:Number;
	var left:Number;
	var right:Number;
	var size:Point;
	var top:Number;
	var topLeft:Point;
	var width:Number;
	var x:Number;
	var y:Number;
	function Rectangle(x:Number = 0, y:Number = 0, width:Number = 0, height:Number = 0);
	function clone():Rectangle;
	// Tells whether a point is inside the rectangle.
	function contains(x:Number, y:Number):Boolean;
	function containsPoint(point:Point):Boolean;
	function containsRect(rect:Rectangle):Boolean;
	function equals(toCompare:Rectangle):Boolean;
	function inflate(dx:Number, dy:Number):void;
	function inflatePoint(point:Point):void;
	// Returns the overlapping area of two rectangles.
	function intersection(toIntersect:Rectangle):Rectangle;
	function intersects(toIntersect:Rectangle):Boolean;
	function isEmpty():Boolean;
	function offset(dx:Number, dy:Number):void;
	function offsetPoint(point:Point):void;
	function setEmpty():void;
	function toString():String;
	// Returns the smallest rectangle containing both rectangles.
	function union(toUnion:Rectangle):Rectangle;
}
// A 2D affine transformation matrix (a, b, c, d, tx, ty).
class Matrix {
	var a:Number;
	var b:Number;
	var c:Number;
	var d:Number;
	var tx:Number;
	var ty:Number;
	function Matrix(a:Number = 1, b:Number = 0, c:Number = 0, d:Number = 1, tx:Number = 0, ty:Number = 0);
	function clone():Matrix;
	// Appends another matrix to this one.
	function concat(m:Matrix):void;
	// Sets the matrix from a scale, a rotation in radians and a translation.
	function createBox(scaleX:Number, scaleY:Number, rotation:Number = 0, tx:Number = 0, ty:Number = 0):void;
	// Sets the matrix for a gradient fill of the given size and angle.
	function createGradientBox(width:Number, height:Number, rotation:Number = 0, tx:Number = 0, ty:Number = 0):void;
	function deltaTransformPoint(point:Point):Point;
	// Resets the matrix to the identity.
	function identity():void;
	function invert():void;
	// Rotates by an angle in radians.
	function rotate(angle:Number):void;
	function scale(sx:Number, sy:Number):void;
	function toString():String;
	// Applies the matrix to a point.
	function transformPoint(point:Point):Point;
	function translate(dx:Number, dy:Number):void;
}
// A 4x4 matrix for 3D transformations.
class Matrix3D {
	var determinant:Number;
	var position:Vector3D;
	var rawData:Vector;
	function Matrix3D(v:Vector = null);
	function append(lhs:Matrix3D):void;
	function appendRotation(degrees:Number, axis:Vector3D, pivotPoint:Vector3D = null):void;
	function appendScale(xScale:Number, yScale:Number, zScale:Number):void;
	function appendTranslation(x:Number, y:Number, z:Number):void;
	function clone():Matrix3D;
	function decompose(orientationStyle:String = "eulerAngles"):Vector;
	function deltaTransformVector(v:Vector3D):Vector3D;
	function identity():void;
	static function interpolate(thisMat:Matrix3D, toMat:Matrix3D, percent:Number):Matrix3D;
	function interpolateTo(toMat:Matrix3D, percent:Number):void;
	function invert():Boolean;
	function pointAt(pos:Vector3D, at:Vector3D = null, up:Vector3D = null):void;
	function prepend(rhs:Matrix3D):void;
	function prependRotation(degrees:Number, axis:Vector3D, pivotPoint:Vector3D = null):void;
	function prependScale(xScale:Number, yScale:Number, zScale:Number):void;
	function prependTranslation(x:Number, y:Number, z:Number):void;
	function recompose(components:Vector, orientationStyle:String = "eulerAngles"):Boolean;
	function transformVector(v:Vector3D):Vector3D;
	function transformVectors(vin:Vector, vout:Vector):void;
	function transpose():void;
}
// A point or direction in three-dimensional space.
class Vector3D {
	static const X_AXIS:Vector3D;
	static const Y_AXIS:Vector3D;
	static const Z_AXIS:Vector3D;
	var length:Number;
	var lengthSquared:Number;
	var w:Number;
	var x:Number;
	var y:Number;
	var z:Number;
	function Vector3D(x:Number = 0, y:Number = 0, z:Number = 0, w:Number = 0);
	function add(a:Vector3D):Vector3D;
	static function angleBetween(a:Vector3D, b:Vector3D):Number;
	function clone():Vector3D;
	function crossProduct(a:Vector3D):Vector3D;
	function decrementBy(a:Vector3D):void;
	static function distance(pt1:Vector3D, pt2:Vector3D):Number;
	function dotProduct(a:Vector3D):Number;
	function equals(toCompare:Vector3D, allFour:Boolean = false):Boolean;
	function incrementBy(a:Vector3D):void;
	function nearEquals(toCompare:Vector3D, tolerance:Number, allFour:Boolean = false):Boolean;
	function negate():void;
	function normalize():Number;
	function project():void;
	function scaleBy(s:Number):void;
	function subtract(a:Vector3D):Vector3D;
	function toString():String;
}
// Multipliers and offsets applied to each colour channel and alpha.
class ColorTransform {
	var alphaMultiplier:Number;
	var alphaOffset:Number;
	var blueMultiplier:Number;
	var blueOffset:Number;
	// Sets a solid tint colour as 0xRRGGBB; reading gives the offsets as a colour.
	var color:uint;
	var greenMultiplier:Number;
	var greenOffset:Number;
	var redMultiplier:Number;
	var redOffset:Number;
	function ColorTransform(redMultiplier:Number = 1.0, greenMultiplier:Number = 1.0, blueMultiplier:Number = 1.0, alphaMultiplier:Number = 1.0, redOffset:Number = 0, greenOffset:Number = 0, blueOffset:Number = 0, alphaOffset:Number = 0);
	function concat(second:ColorTransform):void;
	function toString():String;
}
// The matrix, colour transform and 3D settings of a display object.
class Transform {
	// The colour transform of the object.
	var colorTransform:ColorTransform;
	var concatenatedColorTransform:ColorTransform;
	var concatenatedMatrix:Matrix;
	// The 2D matrix of the object.
	var matrix:Matrix;
	var matrix3D:Matrix3D;
	var perspectiveProjection:PerspectiveProjection;
	var pixelBounds:Rectangle;
	function Transform(displayObject:DisplayObject);
	function getRelativeMatrix3D(relativeTo:DisplayObject):Matrix3D;
}
// The perspective settings for 3D display objects.
class PerspectiveProjection {
	var fieldOfView:Number;
	var focalLength:Number;
	var projectionCenter:Point;
	function PerspectiveProjection();
	function toMatrix3D():Matrix3D;
}
// Helper functions for 3D projection.
class Utils3D {
	static function pointTowards(percent:Number, mat:Matrix3D, pos:Vector3D, at:Vector3D = null, up:Vector3D = null):Matrix3D;
	static function projectVector(m:Matrix3D, v:Vector3D):Vector3D;
	static function projectVectors(m:Matrix3D, verts:Vector, projectedVerts:Vector, uvts:Vector):void;
}
// Values for the orientationStyle of Matrix3D.decompose().
class Orientation3D {
	static const AXIS_ANGLE:String;
	static const EULER_ANGLES:String;
	static const QUATERNION:String;
}
}
