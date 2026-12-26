# Drawing

`Shape`, `Sprite` and `MovieClip` have a `graphics` property, a `flash.display.Graphics`, to draw
lines and filled shapes in. You can't make one yourself.

```as3
import flash.display.*;

var art:Shape = new Shape();
var g:Graphics = art.graphics;
g.lineStyle(2, 0x000000);
g.beginFill(0xFFCC00);
g.moveTo(50, 0);
g.lineTo(100, 100);
g.lineTo(0, 100);
g.lineTo(50, 0);
g.endFill();
addChild(art);
trace(art.getRect(this));
```

```text?output
(x=0, y=0, w=100, h=100)
```

Drawings add up, each over the one before. Something that moves is drawn once and then moved; to
change its look, `clear()` it and draw it anew.

## Lines and shapes

| Method | Does |
|---|---|
| `moveTo(x:Number, y:Number):void` | Goes there without drawing |
| `lineTo(x:Number, y:Number):void` | Draws a straight line there |
| `curveTo(controlX:Number, controlY:Number, anchorX:Number, anchorY:Number):void` | Draws a curve to the second point, pulled towards the first |
| `drawRect(x:Number, y:Number, width:Number, height:Number):void` | A rectangle |
| `drawRoundRect(x:Number, y:Number, width:Number, height:Number, ellipseWidth:Number, ellipseHeight:Number = NaN):void` | With round corners; the numbers are the *whole* width and height of the ellipse, twice the radius |
| `drawRoundRectComplex(x:Number, y:Number, width:Number, height:Number, topLeftRadius:Number, topRightRadius:Number, bottomLeftRadius:Number, bottomRightRadius:Number):void` | A radius for each corner |
| `drawCircle(x:Number, y:Number, radius:Number):void` | Around `x`, `y` |
| `drawEllipse(x:Number, y:Number, width:Number, height:Number):void` | Here `x`, `y` is the top left corner |
| `clear():void` | Takes away everything, the line style too |
| `copyFrom(sourceGraphics:Graphics):void` | Takes over the drawing of another object (10) |

## Fills

| Method | Does |
|---|---|
| `beginFill(color:uint, alpha:Number = 1.0):void` | A colour, `0xRRGGBB` |
| `beginGradientFill(type:String, colors:Array, alphas:Array, ratios:Array, matrix:Matrix = null, spreadMethod:String = "pad", interpolationMethod:String = "rgb", focalPointRatio:Number = 0):void` | Colours that run into each other |
| `beginBitmapFill(bitmap:BitmapData, matrix:Matrix = null, repeat:Boolean = true, smooth:Boolean = false):void` | A picture: over and over, or with its edge drawn out |
| `beginShaderFill(shader:Shader, matrix:Matrix = null):void` | A picture made by a [shader](shader.md) (10) |
| `endFill():void` | Closes the shape and fills it |

Parts of a shape that lie over each other in one fill cancel out, so a hole is made by drawing a
second circle inside the first before `endFill()`.

For a gradient, `colors`, `alphas` (0 to 1) and `ratios` (0 to 255, the place along the gradient)
have the same length. The matrix gives it size and direction; `createGradientBox()` makes one:

```as3
import flash.display.*;
import flash.geom.Matrix;

var sky:Shape = new Shape();
var box:Matrix = new Matrix();
box.createGradientBox(300, 200, Math.PI / 2);
sky.graphics.beginGradientFill(GradientType.LINEAR, [0x3366CC, 0xFFFFFF], [1, 1], [0, 255], box);
sky.graphics.drawRect(0, 0, 300, 200);
sky.graphics.endFill();
addChild(sky);
```

| Class | Constants |
|---|---|
| `GradientType` | `LINEAR` along a line, `RADIAL` around a point |
| `SpreadMethod` | What comes beyond the gradient: `PAD` the last colour, `REFLECT` back and forth, `REPEAT` again |
| `InterpolationMethod` | How colours are mixed: `RGB`, or `LINEAR_RGB`, by the light they give |

`focalPointRatio`, -1 to 1, moves the centre of a radial gradient along its width.

## Line styles

| Method | Does |
|---|---|
| `lineStyle(thickness:Number = NaN, color:uint = 0, alpha:Number = 1.0, pixelHinting:Boolean = false, scaleMode:String = "normal", caps:String = null, joints:String = null, miterLimit:Number = 3):void` | The lines from now on; without arguments, no lines. A thickness of 0 is always one pixel, whatever the scale |
| `lineGradientStyle(type:String, colors:Array, alphas:Array, ratios:Array, matrix:Matrix = null, spreadMethod:String = "pad", interpolationMethod:String = "rgb", focalPointRatio:Number = 0):void` | A gradient for them, after `lineStyle()` |
| `lineBitmapStyle(bitmap:BitmapData, matrix:Matrix = null, repeat:Boolean = true, smooth:Boolean = false):void` | A picture (10) |
| `lineShaderStyle(shader:Shader, matrix:Matrix = null):void` | A shader (10) |

| Class | Constants |
|---|---|
| `LineScaleMode` | Whether the line grows with the object: `NORMAL` yes; `NONE` no; `HORIZONTAL`, `VERTICAL` not when it is only stretched that way |
| `CapsStyle` | The ends: `ROUND`, `SQUARE` half the thickness longer, `NONE` cut off |
| `JointStyle` | The corners: `ROUND`, `BEVEL` cut off, `MITER` pointed, up to `miterLimit` times the thickness |

`pixelHinting` puts lines on whole pixels, which makes thin ones sharper.

## Paths

Player 10 draws whole paths and triangles in one call.

| Method | Does |
|---|---|
| `drawPath(commands:Vector.<int>, data:Vector.<Number>, winding:String = "evenOdd"):void` | Draws by a list of commands and one of their numbers |
| `drawTriangles(vertices:Vector.<Number>, indices:Vector.<int> = null, uvtData:Vector.<Number> = null, culling:String = "none"):void` | Triangles; with a picture as the fill, they bend it |
| `drawGraphicsData(graphicsData:Vector.<IGraphicsData>):void` | Fills, lines and paths kept as objects |

| `GraphicsPathCommand` | | Takes |
|---|---|---|
| `NO_OP` | 0 | nothing |
| `MOVE_TO` | 1 | 2 numbers |
| `LINE_TO` | 2 | 2 |
| `CURVE_TO` | 3 | 4 |
| `WIDE_MOVE_TO`, `WIDE_LINE_TO` | 4, 5 | 4, of which the first two are ignored; so all commands can take as many |

`GraphicsPathWinding.EVEN_ODD` leaves holes where a path crosses itself;
`GraphicsPathWinding.NON_ZERO` fills them if both parts turn the same way.

```as3
import flash.display.*;

var star:Shape = new Shape();
var steps:Vector.<int> = new Vector.<int>();
var points:Vector.<Number> = new Vector.<Number>();
for (var i:int = 0; i <= 5; i++) {
  steps.push(i == 0 ? GraphicsPathCommand.MOVE_TO : GraphicsPathCommand.LINE_TO);
  points.push(50 + 50 * Math.sin(i * 4 * Math.PI / 5), 50 - 50 * Math.cos(i * 4 * Math.PI / 5));
}
star.graphics.beginFill(0xFF0000);
star.graphics.drawPath(steps, points, GraphicsPathWinding.NON_ZERO);
star.graphics.endFill();
addChild(star);
trace(steps, points.length);
```

```text?output
1,2,2,2,2,2 12
```

For `drawTriangles()`, `vertices` are pairs of coordinates and `indices` say which three make a
triangle, from 0; without them every three points do. `uvtData` gives each point its place in the
picture, `u` and `v` from 0 to 1, and with a third number, `t`, its distance, for things in space.
`TriangleCulling` leaves out triangles seen from behind: `NONE`, `POSITIVE`, `NEGATIVE`.

## Drawings as objects

These classes hold what the methods above take, to be kept, changed and drawn again with
`drawGraphicsData()` (10). Their properties are the arguments, with the same names, and can be
given to the constructor in this order.

| Class | Properties |
|---|---|
| `GraphicsSolidFill` | `color`, `alpha` |
| `GraphicsGradientFill` | `type`, `colors`, `alphas`, `ratios`, `matrix`, `spreadMethod`, `interpolationMethod`, `focalPointRatio` |
| `GraphicsBitmapFill` | `bitmapData`, `matrix`, `repeat`, `smooth` |
| `GraphicsShaderFill` | `shader`, `matrix` |
| `GraphicsEndFill` | none |
| `GraphicsStroke` | `thickness`, `pixelHinting`, `scaleMode`, `caps`, `joints`, `miterLimit`, `fill`; the last is one of the fills above |
| `GraphicsPath` | `commands`, `data`, `winding` |
| `GraphicsTrianglePath` | `vertices`, `indices`, `uvtData`, `culling` |

A `GraphicsPath` also has `moveTo()`, `lineTo()` and `curveTo()`, and `wideMoveTo()` and
`wideLineTo()`, which add to its lists.

They have interfaces without members, which say where each fits: all are `IGraphicsData`, the fills
`IGraphicsFill`, the stroke `IGraphicsStroke`, the paths `IGraphicsPath`.

```as3
import flash.display.*;

var path:GraphicsPath = new GraphicsPath();
path.moveTo(0, 0);
path.lineTo(80, 0);
path.curveTo(80, 60, 0, 60);
trace(path.commands, "|", path.data);

var all:Vector.<IGraphicsData> = new Vector.<IGraphicsData>();
all.push(new GraphicsSolidFill(0x00AA00), path, new GraphicsEndFill());
graphics.drawGraphicsData(all);
```

```text?output
1,2,3 | 0,0,80,0,80,60,0,60
```
