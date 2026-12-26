# Filters

Shadows, glows and other effects for clips, buttons and text fields, from player 8. The classes
are in the package `flash.filters`.

```as
import flash.filters.*;

var box:MovieClip = createEmptyMovieClip("box", 1);
box.beginFill(0x3366CC);
box.lineTo(100, 0);
box.lineTo(100, 50);
box.lineTo(0, 50);
box.endFill();
box.filters = [new DropShadowFilter(4, 45, 0x000000, 0.5, 6, 6)];
trace(box.filters.length + " " + box._width);
```

```text?output
1 100
```

`filters` is an array, applied in order. Reading it gives *copies*, so to change something, assign
it again:

```as
import flash.filters.*;

var box:MovieClip = createEmptyMovieClip("box", 1);
box.filters = [new BlurFilter(4, 4)];
box.filters[0].blurX = 50;
trace(box.filters[0].blurX);

var list:Array = box.filters;
list[0].blurX = 50;
box.filters = list;
trace(box.filters[0].blurX);
```

```text?output
4
50
```

`filters = []` removes them. The effect isn't part of the clip's size and doesn't react to the
mouse. An object is limited to 2880 pixels a side with its effect, on the screen; beyond that the
filters are not shown.

Filters cost time whenever the object changes, more for a larger area and a higher quality.

## Properties in common

| Property | Is |
|---|---|
| `blurX:Number`, `blurY:Number` | How soft it is, in pixels, 0 to 255; powers of two are fastest |
| `quality:Number` | 1 low, 2 medium, 3 high; up to 15 |
| `strength:Number` | How strong, 0 to 255 |
| `distance:Number`, `angle:Number` | How far away, in which direction in degrees |
| `color:Number`, `alpha:Number` | The colour, and how opaque from 0 to **1** (not 100) |
| `inner:Boolean` | Whether it is drawn inside the shape |
| `knockout:Boolean` | Whether the object itself is left out, with only the effect showing |
| `clone()` | A copy (all filters have it) |

All arguments of the constructors can be left out.

## BitmapFilter

The class all filters extend. It can't be used itself, but serves as a type: a variable declared
as `BitmapFilter` can hold any filter. `clone():BitmapFilter` is its only method.

## BlurFilter

`new BlurFilter([blurX = 4], [blurY = 4], [quality = 1])`

Properties: `blurX`, `blurY`, `quality`. Also `clone():BlurFilter`.

## DropShadowFilter

`new DropShadowFilter([distance = 4], [angle = 45], [color = 0], [alpha = 1], [blurX = 4],
[blurY = 4], [strength = 1], [quality = 1], [inner = false], [knockout = false],
[hideObject = false])`

Properties: `distance`, `angle`, `color`, `alpha`, `blurX`, `blurY`, `strength`, `quality`,
`inner`, `knockout`, and `hideObject:Boolean`, which leaves only the shadow. Also `clone()`.

## GlowFilter

`new GlowFilter([color = 0xFF0000], [alpha = 1], [blurX = 6], [blurY = 6], [strength = 2],
[quality = 1], [inner = false], [knockout = false])`

Properties: `color`, `alpha`, `blurX`, `blurY`, `strength`, `quality`, `inner`, `knockout`. Also
`clone()`. With a high strength and little blur it makes an outline.

## BevelFilter

`new BevelFilter([distance = 4], [angle = 45], [highlightColor = 0xFFFFFF], [highlightAlpha = 1],
[shadowColor = 0], [shadowAlpha = 1], [blurX = 4], [blurY = 4], [strength = 1], [quality = 1],
[type = "inner"], [knockout = false])`

| Property | Is |
|---|---|
| `highlightColor:Number`, `highlightAlpha:Number` | The lit side |
| `shadowColor:Number`, `shadowAlpha:Number` | The dark side |
| `type:String` | `"inner"`, `"outer"` or `"full"` |

And `distance`, `angle`, `blurX`, `blurY`, `strength`, `quality`, `knockout`, `clone()`.

## GradientGlowFilter and GradientBevelFilter

`new GradientGlowFilter([distance = 4], [angle = 45], [colors], [alphas], [ratios], [blurX = 4],
[blurY = 4], [strength = 1], [quality = 1], [type = "inner"], [knockout = false])`, and the same
for `GradientBevelFilter`.

| Property | Is |
|---|---|
| `colors:Array` | The colours |
| `alphas:Array` | An opacity for each, 0 to 1 |
| `ratios:Array` | A place for each, 0 to 255 |
| `type:String` | `"inner"`, `"outer"` or `"full"` |

And `distance`, `angle`, `blurX`, `blurY`, `strength`, `quality`, `knockout`, `clone()`.

For a glow the first colour lies at the far edge and usually has the opacity 0. For a bevel the
middle, 128, is the object's own surface and has the opacity 0; the lit side lies below it, the
dark one above.

```as
import flash.filters.*;

var gold:GradientGlowFilter = new GradientGlowFilter(0, 45, [0xFFFFFF, 0xFFCC00, 0xFF0000],
  [0, 1, 1], [0, 100, 255], 20, 20, 2, 2, "outer");
var box:MovieClip = createEmptyMovieClip("box", 1);
box.filters = [gold];
```

## ColorMatrixFilter

`new ColorMatrixFilter(matrix)` calculates each pixel's colour from its old one.

`matrix:Array` holds 20 numbers in four rows, for the new red, green, blue and alpha. In each row
the first four are multiplied by the old red, green, blue and alpha, and the fifth is added. Also
`clone()`.

```as
import flash.filters.*;

// Shades of grey
var r = 0.31, g = 0.61, b = 0.08;
var gray:ColorMatrixFilter = new ColorMatrixFilter([
  r, g, b, 0, 0,
  r, g, b, 0, 0,
  r, g, b, 0, 0,
  0, 0, 0, 1, 0
]);
this.filters = [gray];
```

## ConvolutionFilter

`new ConvolutionFilter(matrixX, matrixY, matrix, [divisor], [bias = 0], [preserveAlpha = true],
[clamp = true], [color = 0], [alpha = 0])` makes each pixel from itself and those around it: for
sharpening, finding edges, embossing.

| Property | Is |
|---|---|
| `matrixX:Number`, `matrixY:Number` | The size of the grid, up to 15 |
| `matrix:Array` | The grid's numbers, row by row: how much each neighbour counts |
| `divisor:Number` | The sum is divided by this; the total of the numbers, if not given |
| `bias:Number` | And this is added |
| `preserveAlpha:Boolean` | Whether alpha is left alone |
| `clamp:Boolean` | Whether pixels beyond the edge count as those at the edge; if not, `color` and `alpha` are used |
| `color:Number`, `alpha:Number` | See `clamp` |

And `clone()`.

```as
import flash.filters.*;

var sharpen:ConvolutionFilter = new ConvolutionFilter(3, 3, [
   0, -1,  0,
  -1,  5, -1,
   0, -1,  0
]);
trace(sharpen.divisor);
```

```text?output
1
```

## DisplacementMapFilter

`new DisplacementMapFilter(mapBitmap, mapPoint, componentX, componentY, scaleX, scaleY,
[mode = "wrap"], [color = 0], [alpha = 0])` shifts pixels as told by the colours of a bitmap: for
lenses, water, heat.

| Property | Is |
|---|---|
| `mapBitmap:BitmapData` | The map. A channel's value of 128 doesn't move the pixel; 0 and 255 move it most, in opposite directions |
| `mapPoint:Point` | Where the map's corner lies on the object |
| `componentX:Number`, `componentY:Number` | Which channel tells the shift across, and down: 1 red, 2 green, 4 blue, 8 alpha |
| `scaleX:Number`, `scaleY:Number` | How strong |
| `mode:String` | What comes in from beyond the edge: `"wrap"` the other side, `"clamp"` the edge, `"ignore"` the pixel unmoved, `"color"` the colour below |
| `color:Number`, `alpha:Number` | For the mode `"color"` |

And `clone()`.
