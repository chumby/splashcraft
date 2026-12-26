# 3D

From player 10 on, flat objects can be moved and turned in space. The depth `z` grows away from the
viewer, `y` downwards as always. For this, set `z`, `rotationX`, `rotationY`, `rotationZ` or `scaleZ`
of a [display object](display.md); the classes here, in `flash.geom`, are for more than that.

```as3
import flash.display.Sprite;

var card:Sprite = new Sprite();
card.graphics.beginFill(0x336699);
card.graphics.drawRect(-50, -70, 100, 140);
card.x = 275;
card.y = 200;
addChild(card);
trace(card.transform.matrix == null, card.transform.matrix3D == null);
card.rotationY = 45;
trace(card.transform.matrix == null, card.transform.matrix3D == null);
```

```text?output
false true
true false
```

- Bounds, `width`, `height` and `localToGlobal()` are of what is seen, in whole pixels.
- `scrollRect` doesn't cut an object in space.
- An object is drawn in the order of the display list, whatever its `z`. To put near ones in
  front, sort them and use `setChildIndex()`.
- There is no back side: an object turned away shows its picture mirrored.
- An object in space is drawn as a picture first, so it is less sharp. To make it flat again set
  `transform.matrix3D = null`, then its `x` and `y`.

## Vector3D

A point or direction in space.

| Member | Is |
|---|---|
| `new Vector3D(x:Number = 0, y:Number = 0, z:Number = 0, w:Number = 0)` | |
| `x:Number`, `y:Number`, `z:Number`, `w:Number` | `w` holds an angle, or the depth for `project()` |
| `length:Number`, `lengthSquared:Number` | Of the first three; the square is quicker, for comparing (read only) |
| `add(a:Vector3D):Vector3D`, `subtract(a:Vector3D):Vector3D` | A new one |
| `incrementBy(a:Vector3D):void`, `decrementBy(a:Vector3D):void` | The same, changing this one |
| `scaleBy(s:Number):void`, `negate():void` | Times a number; the other direction |
| `normalize():Number` | Makes it 1 long; gives the length it had |
| `dotProduct(a:Vector3D):Number` | 0 when they are at right angles |
| `crossProduct(a:Vector3D):Vector3D` | One at right angles to both |
| `project():void` | Divides `x`, `y` and `z` by `w` |
| `equals(toCompare:Vector3D, allFour:Boolean = false):Boolean`, `nearEquals(toCompare:Vector3D, tolerance:Number, allFour:Boolean = false):Boolean` | The same, or nearly; `w` too with `allFour` |
| `clone():Vector3D`, `toString():String` | |
| `Vector3D.angleBetween(a:Vector3D, b:Vector3D):Number` | In radians |
| `Vector3D.distance(pt1:Vector3D, pt2:Vector3D):Number` | |
| `Vector3D.X_AXIS`, `Vector3D.Y_AXIS`, `Vector3D.Z_AXIS` | The three directions; don't change them |

```as3
import flash.geom.Vector3D;

var v:Vector3D = new Vector3D(2, 3, 6);
trace(v.length, v.dotProduct(new Vector3D(1, 0, 0)));
trace(Vector3D.X_AXIS.crossProduct(Vector3D.Y_AXIS));
trace(v.normalize(), v.length.toFixed(3));
```

```text?output
7 2
Vector3D(0, 0, 1)
7 1.000
```

## Matrix3D

Sixteen numbers that say how points are moved, turned and scaled in space.

| Member | Is |
|---|---|
| `new Matrix3D(v:Vector.<Number> = null)` | From 16 numbers, or one that changes nothing |
| `rawData:Vector.<Number>` | The 16 numbers, column by column; the place is in 12, 13 and 14 |
| `position:Vector3D` | The place |
| `determinant:Number` | 0 if it can't be inverted (read only) |
| `appendTranslation(x:Number, y:Number, z:Number):void`, `appendRotation(degrees:Number, axis:Vector3D, pivotPoint:Vector3D = null):void`, `appendScale(xScale:Number, yScale:Number, zScale:Number):void` | Does this *after* what it does already. Angles are in degrees |
| `prependTranslation(x:Number, y:Number, z:Number):void`, `prependRotation(degrees:Number, axis:Vector3D, pivotPoint:Vector3D = null):void`, `prependScale(xScale:Number, yScale:Number, zScale:Number):void` | Does this *before*: for an object, along its own directions |
| `append(lhs:Matrix3D):void`, `prepend(rhs:Matrix3D):void` | Joins another matrix after or before |
| `identity():void`, `invert():Boolean`, `transpose():void` | Changes nothing again; turns it round, `false` if that can't be; rows become columns |
| `transformVector(v:Vector3D):Vector3D`, `deltaTransformVector(v:Vector3D):Vector3D` | Where a point comes to be; the same without the moving |
| `transformVectors(vin:Vector.<Number>, vout:Vector.<Number>):void` | Many points at once: three numbers each |
| `decompose(orientationStyle:String = "eulerAngles"):Vector.<Vector3D>` | Takes it apart: place, turn, scale |
| `recompose(components:Vector.<Vector3D>, orientationStyle:String = "eulerAngles"):Boolean` | Puts it together from those |
| `interpolateTo(toMat:Matrix3D, percent:Number):void`, `Matrix3D.interpolate(thisMat:Matrix3D, toMat:Matrix3D, percent:Number):Matrix3D` | On the way to another; 0 to 1 |
| `pointAt(pos:Vector3D, at:Vector3D = null, up:Vector3D = null):void` | Turns towards a place; `at` is the object's front, `up` its top |
| `clone():Matrix3D` | |

`Orientation3D` says how the turn is given: `EULER_ANGLES`, around the three axes in radians;
`AXIS_ANGLE`, an axis and in `w` the angle; `QUATERNION`.

```as3
import flash.geom.*;

var m:Matrix3D = new Matrix3D();
m.appendRotation(90, Vector3D.Z_AXIS);
m.appendTranslation(10, 0, 0);
var p:Vector3D = m.transformVector(new Vector3D(5, 0, 0));
trace(Math.round(p.x), Math.round(p.y), Math.round(p.z));
var parts:Vector.<Vector3D> = m.decompose();
trace(parts[0], (parts[1].z * 180 / Math.PI).toFixed(0));
```

```text?output
10 5 0
Vector3D(10, 0, 0) 90
```

## PerspectiveProjection

How strongly far things get smaller. An object's `transform.perspectiveProjection` is for what is in
it; that of `root` is for the whole movie. It is `null` for objects that have none of their own.

| Member | Is |
|---|---|
| `new PerspectiveProjection()` | |
| `fieldOfView:Number` | The angle seen, in degrees between 0 and 180. A large one makes it stronger |
| `focalLength:Number` | The same as a distance from the eye, in pixels; the two go together |
| `projectionCenter:Point` | Where things in the distance vanish; at first the middle of the stage |
| `toMatrix3D():Matrix3D` | As a matrix |

```as3
import flash.geom.*;

var view:PerspectiveProjection = root.transform.perspectiveProjection;
view.projectionCenter = new Point(0, 0);
view.fieldOfView = 80;
trace(view.fieldOfView, view.projectionCenter);
```

```text?output
80 (x=0, y=0)
```

`transform.getRelativeMatrix3D(relativeTo:DisplayObject)` gives how an object lies as seen from
another.

## Utils3D

For drawing bodies of your own with `graphics.drawTriangles()`.

| Method | Does |
|---|---|
| `Utils3D.projectVector(m:Matrix3D, v:Vector3D):Vector3D` | Where a point is seen on the screen |
| `Utils3D.projectVectors(m:Matrix3D, verts:Vector.<Number>, projectedVerts:Vector.<Number>, uvts:Vector.<Number>):void` | The same for many: `verts` has three numbers a point, `projectedVerts` gets two; in `uvts` the third of each is filled in |
| `Utils3D.pointTowards(percent:Number, mat:Matrix3D, pos:Vector3D, at:Vector3D = null, up:Vector3D = null):Matrix3D` | A matrix turned part of the way towards a place |
