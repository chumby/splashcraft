# Color and geometry

`Point`, `Rectangle`, `Matrix`, `ColorTransform` and `Transform` are in the package `flash.geom`
and need player 8. `import flash.geom.*;` brings them all.

They are plain values: changing one changes nothing on the stage until it is assigned again.

## Color

The older way to colour a clip, for player 7 and before.

```as
var box:MovieClip = createEmptyMovieClip("box", 1);
var c:Color = new Color(box);
c.setRGB(0xFF8800);
trace(c.getRGB().toString(16));
```

```text?output
ff8800
```

| Member | Does |
|---|---|
| `new Color(target:Object)` | Makes one for a clip |
| `setRGB(rgb:Number)` | Gives the whole clip one colour |
| `getRGB():Number` | The colour last set |
| `setTransform(t:Object)` | Changes the colours; `t` has `ra`, `ga`, `ba`, `aa` (percent of red, green, blue, alpha) and `rb`, `gb`, `bb`, `ab` (added, -255 to 255) |
| `getTransform():Object` | Such an object |

To undo all: `setTransform({ra: 100, ga: 100, ba: 100, aa: 100, rb: 0, gb: 0, bb: 0, ab: 0})`.

## Point

```as
import flash.geom.Point;

var p:Point = new Point(3, 4);
trace(p.length);
trace(p.add(new Point(1, 1)));
trace(Point.interpolate(new Point(0, 0), new Point(10, 10), 0.25));
```

```text?output
5
(x=4, y=5)
(x=7.5, y=7.5)
```

| Member | Is |
|---|---|
| `new Point([x:Number], [y:Number])` | |
| `x:Number`, `y:Number` | |
| `length:Number` | The distance from (0, 0) (read only) |
| `add(p:Point):Point`, `subtract(p:Point):Point` | The sum, the difference, as a new point |
| `offset(dx:Number, dy:Number)` | Moves this point |
| `normalize(length:Number)` | Gives it this length, in the same direction |
| `equals(p:Object):Boolean` | Whether both are at the same place; `==` asks for the same object |
| `clone():Point` | A copy |
| `toString():String` | `"(x=3, y=4)"` |
| `Point.distance(a:Point, b:Point):Number` | How far apart they are (static, as those below) |
| `Point.interpolate(a:Point, b:Point, f:Number):Point` | A point between: with `f` 1 it is `a`, with 0 it is `b` |
| `Point.polar(length:Number, angle:Number):Point` | From a length and an angle in radians |

## Rectangle

```as
import flash.geom.Rectangle;

var r:Rectangle = new Rectangle(10, 20, 100, 50);
trace(r.right + " " + r.bottom);
trace(r.contains(10, 20) + " " + r.contains(110, 20));
trace(r.intersection(new Rectangle(50, 0, 500, 40)));
r.left = 0;
trace(r);
```

```text?output
110 70
true false
(x=50, y=20, w=60, h=20)
(x=0, y=20, w=110, h=50)
```

| Member | Is |
|---|---|
| `new Rectangle(x:Number, y:Number, width:Number, height:Number)` | |
| `x:Number`, `y:Number`, `width:Number`, `height:Number` | Setting `x` or `y` moves it |
| `left:Number`, `top:Number`, `right:Number`, `bottom:Number` | The sides; setting one moves only this side |
| `topLeft:Point`, `bottomRight:Point`, `size:Point` | The same as points |
| `contains(x:Number, y:Number):Boolean`, `containsPoint(p:Point):Boolean` | Whether a point is inside; the right and bottom sides don't belong to it |
| `containsRectangle(r:Rectangle):Boolean` | Whether another lies wholly inside |
| `intersects(r:Rectangle):Boolean` | Whether they overlap |
| `intersection(r:Rectangle):Rectangle` | The part they share; empty if none |
| `union(r:Rectangle):Rectangle` | The smallest that holds both |
| `inflate(dx:Number, dy:Number)`, `inflatePoint(p:Point)` | Makes it larger by this much on *each* side |
| `offset(dx:Number, dy:Number)`, `offsetPoint(p:Point)` | Moves it |
| `isEmpty():Boolean`, `setEmpty()` | Whether it has no area; makes it so |
| `equals(r:Object):Boolean`, `clone():Rectangle`, `toString():String` | As for points |

A clip's `scale9Grid` is a rectangle in the clip's own coordinates. Scaling then stretches the
middle, stretches the sides one way, and keeps the corners, so a frame with round corners can have
any size. The rectangle must lie inside the clip.

## Matrix

Scaling, turning, skewing and moving in six numbers. A point (`x`, `y`) goes to
(`a * x + c * y + tx`, `b * x + d * y + ty`).

```as
import flash.geom.*;

var m:Matrix = new Matrix();
m.scale(2, 3);
m.translate(5, 6);
trace(m);
trace(m.transformPoint(new Point(1, 1)));
```

```text?output
(a=2, b=0, c=0, d=3, tx=5, ty=6)
(x=7, y=9)
```

| Member | Does |
|---|---|
| `new Matrix([a:Number], [b:Number], [c:Number], [d:Number], [tx:Number], [ty:Number])` | Without arguments, one that changes nothing |
| `a:Number`, `d:Number` | The scale across and down |
| `b:Number`, `c:Number` | Turning and skewing |
| `tx:Number`, `ty:Number` | The movement |
| `scale(sx:Number, sy:Number)`, `rotate(angle:Number)`, `translate(tx:Number, ty:Number)` | Adds this as a further step; the angle is in radians |
| `concat(m:Matrix)` | Adds the steps of another matrix |
| `invert()` | Turns it into the one that undoes it |
| `identity()` | Back to one that changes nothing |
| `createBox(sx:Number, sy:Number, [rotation:Number], [tx:Number], [ty:Number])` | Sets scale, angle and movement at once |
| `createGradientBox(width:Number, height:Number, [rotation:Number], [tx:Number], [ty:Number])` | Sets it for a [gradient](movieclip.md#gradients) of this size |
| `transformPoint(p:Point):Point` | Where a point goes |
| `deltaTransformPoint(p:Point):Point` | The same without the movement |
| `clone():Matrix`, `toString():String` | |

The order counts: moving and then scaling also scales the movement. To turn something round a
point, move the point to (0, 0), rotate, and move back.

## ColorTransform

Each of red, green, blue and alpha is multiplied by a number and something is added.

| Member | Is |
|---|---|
| `new ColorTransform([redMultiplier], [greenMultiplier], [blueMultiplier], [alphaMultiplier], [redOffset], [greenOffset], [blueOffset], [alphaOffset])` | Without arguments, one that changes nothing |
| `redMultiplier:Number`, `greenMultiplier:Number`, `blueMultiplier:Number`, `alphaMultiplier:Number` | 1 leaves it, 0 takes it away |
| `redOffset:Number`, `greenOffset:Number`, `blueOffset:Number`, `alphaOffset:Number` | -255 to 255 |
| `rgb:Number` | Setting it gives everything this one colour |
| `concat(second:ColorTransform)` | Combines it with another |
| `toString():String` | |

## Transform

A clip's `transform` property. Assign the parts back to change the clip:

```as
import flash.geom.*;

var box:MovieClip = createEmptyMovieClip("box", 1);
box.transform.matrix.tx = 50;
trace(box._x);

var m:Matrix = box.transform.matrix;
m.tx = 50;
box.transform.matrix = m;
trace(box._x);

var c:ColorTransform = new ColorTransform();
c.rgb = 0x3366CC;
box.transform.colorTransform = c;
```

```text?output
0
50
```

| Member | Is |
|---|---|
| `new Transform(clip:MovieClip)` | The same as `clip.transform` |
| `matrix:Matrix` | Place, scale, angle and skew |
| `colorTransform:ColorTransform` | The colours |
| `concatenatedMatrix:Matrix`, `concatenatedColorTransform:ColorTransform` | The same with those of all clips it is in (read only) |
| `pixelBounds:Rectangle` | The box round it on the stage (read only) |
