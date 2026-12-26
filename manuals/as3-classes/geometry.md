# Geometry

The classes of `flash.geom` for the plane; those for space are in [3D](geom3d.md).

## Point

| Member | Is |
|---|---|
| `new Point(x:Number = 0, y:Number = 0)` | |
| `x:Number`, `y:Number` | |
| `length:Number` | Its distance from 0, 0 (read only) |
| `add(v:Point):Point`, `subtract(v:Point):Point` | A new point |
| `offset(dx:Number, dy:Number):void` | Moves this one |
| `normalize(thickness:Number):void` | Gives it this length in the same direction |
| `equals(toCompare:Point):Boolean` | Whether both numbers are the same; `==` compares the objects |
| `clone():Point`, `toString():String` | |
| `Point.distance(pt1:Point, pt2:Point):Number` | Between two points |
| `Point.interpolate(pt1:Point, pt2:Point, f:Number):Point` | Between them: 1 is the *first*, 0 the second |
| `Point.polar(len:Number, angle:Number):Point` | At a distance and an angle in radians |

```as3
import flash.geom.Point;

var corner:Point = new Point(3, 4);
trace(corner.length, corner.add(new Point(1, 1)));
trace(Point.interpolate(new Point(0, 0), new Point(100, 50), 0.75));
corner.normalize(10);
trace(corner, corner == corner.clone(), corner.equals(corner.clone()));
```

```text?output
5 (x=4, y=5)
(x=25, y=12.5)
(x=6, y=8) false true
```

## Rectangle

| Member | Is |
|---|---|
| `new Rectangle(x:Number = 0, y:Number = 0, width:Number = 0, height:Number = 0)` | |
| `x`, `y`, `width`, `height` | Setting `x` or `y` moves it |
| `left`, `top`, `right`, `bottom` | Its edges. Setting one leaves the others where they are |
| `topLeft:Point`, `bottomRight:Point`, `size:Point` | Two at once |
| `contains(x:Number, y:Number):Boolean`, `containsPoint(point:Point):Boolean` | Whether a point is in it. The left and top edges count, the right and bottom ones don't |
| `containsRect(rect:Rectangle):Boolean` | Whether another is wholly in it |
| `intersects(toIntersect:Rectangle):Boolean` | Whether the two have a part in common |
| `intersection(toIntersect:Rectangle):Rectangle` | That part; an empty rectangle if there is none |
| `union(toUnion:Rectangle):Rectangle` | The smallest that holds both |
| `inflate(dx:Number, dy:Number):void`, `inflatePoint(point:Point):void` | Makes it larger by that much on *each* side |
| `offset(dx:Number, dy:Number):void`, `offsetPoint(point:Point):void` | Moves it |
| `isEmpty():Boolean`, `setEmpty():void` | Whether it has no area; makes all four numbers 0 |
| `equals(toCompare:Rectangle):Boolean`, `clone():Rectangle`, `toString():String` | |

```as3
import flash.geom.Rectangle;

var room:Rectangle = new Rectangle(0, 0, 100, 50);
trace(room.contains(0, 0), room.contains(100, 50));
trace(room.intersection(new Rectangle(80, 20, 100, 100)));
trace(room.union(new Rectangle(80, 20, 100, 100)));
room.left = 10;
trace(room);
room.inflate(5, 5);
trace(room);
```

```text?output
true false
(x=80, y=20, w=20, h=30)
(x=0, y=0, w=180, h=120)
(x=10, y=0, w=90, h=50)
(x=5, y=-5, w=100, h=60)
```

## Matrix

A `Matrix` says how the points of an object are moved, scaled, turned and slanted:
`x' = a*x + c*y + tx`, `y' = b*x + d*y + ty`.

| Member | Is |
|---|---|
| `new Matrix(a:Number = 1, b:Number = 0, c:Number = 0, d:Number = 1, tx:Number = 0, ty:Number = 0)` | Without arguments, one that changes nothing |
| `a`, `b`, `c`, `d`, `tx`, `ty` | The six numbers |
| `translate(dx:Number, dy:Number):void` | Then moves |
| `scale(sx:Number, sy:Number):void` | Then scales, around 0, 0 |
| `rotate(angle:Number):void` | Then turns around 0, 0, by an angle in *radians*, clockwise |
| `concat(m:Matrix):void` | Then does what `m` does |
| `identity():void` | Makes it change nothing again |
| `invert():void` | Turns it round: it then undoes what it did |
| `createBox(scaleX:Number, scaleY:Number, rotation:Number = 0, tx:Number = 0, ty:Number = 0):void` | Sets all in one |
| `createGradientBox(width:Number, height:Number, rotation:Number = 0, tx:Number = 0, ty:Number = 0):void` | For a [gradient](graphics.md#fills) of this size |
| `transformPoint(point:Point):Point` | Where a point comes to be |
| `deltaTransformPoint(point:Point):Point` | The same without the moving, for distances |
| `clone():Matrix`, `toString():String` | |

The order counts: each method is done *after* what the matrix did already. To turn an object around
a point other than its origin, move that point to 0, 0, turn, and move back:

```as3
import flash.geom.*;

var turn:Matrix = new Matrix();
turn.translate(-50, -50);
turn.rotate(Math.PI / 2);
turn.translate(50, 50);
var p:Point = turn.transformPoint(new Point(50, 0));
trace(Math.round(p.x), Math.round(p.y));
turn.invert();
p = turn.transformPoint(p);
trace(Math.round(p.x), Math.round(p.y));
```

```text?output
100 50
50 0
```

A slant has no method: set `c` to the tangent of the angle, or `b` for the other direction.

## Transform

What `transform` of a display object gives. The objects in it are *copies*: change one, then set it
again.

| Member | Is |
|---|---|
| `matrix:Matrix` | How the object lies in its container; `null` if it has a `matrix3D` |
| `concatenatedMatrix:Matrix` | How it lies on the stage, with all it is in (read only) |
| `colorTransform:ColorTransform` | How its colours are changed |
| `concatenatedColorTransform:ColorTransform` | The same with all it is in (read only) |
| `pixelBounds:Rectangle` | The rectangle around it on the stage, in whole pixels (read only) |
| `matrix3D:Matrix3D`, `perspectiveProjection:PerspectiveProjection`, `getRelativeMatrix3D(relativeTo:DisplayObject):Matrix3D` | See [3D](geom3d.md) (10) |

```as3
import flash.display.Sprite;
import flash.geom.Matrix;

var sign:Sprite = new Sprite();
var m:Matrix = sign.transform.matrix;
m.scale(2, 2);
m.translate(30, 0);
trace(sign.scaleX);
sign.transform.matrix = m;
trace(sign.scaleX, sign.x);
```

```text?output
1
2 30
```

## ColorTransform

Each part of a colour, 0 to 255, is multiplied by one number and another is added.

| Member | Is |
|---|---|
| `new ColorTransform(redMultiplier:Number = 1, greenMultiplier:Number = 1, blueMultiplier:Number = 1, alphaMultiplier:Number = 1, redOffset:Number = 0, greenOffset:Number = 0, blueOffset:Number = 0, alphaOffset:Number = 0)` | |
| `redMultiplier`, `greenMultiplier`, `blueMultiplier`, `alphaMultiplier` | |
| `redOffset`, `greenOffset`, `blueOffset`, `alphaOffset` | -255 to 255 |
| `color:uint` | The offsets as one colour. Setting it makes the multipliers of the three colours 0: the object is all in that colour |
| `concat(second:ColorTransform):void` | Joins another to it |
| `toString():String` | |

```as3
import flash.geom.ColorTransform;

var tint:ColorTransform = new ColorTransform();
tint.color = 0xFF8000;
trace(tint.redMultiplier, tint.redOffset, tint.greenOffset, tint.color.toString(16));
transform.colorTransform = tint;
transform.colorTransform = new ColorTransform();
```

```text?output
0 255 128 ff8000
```
