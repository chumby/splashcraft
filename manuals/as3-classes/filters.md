# Filters

Shadows, glows and other effects for display objects. The classes are in `flash.filters`.

```as3
import flash.display.Sprite;
import flash.filters.*;

var box:Sprite = new Sprite();
box.graphics.beginFill(0x3366CC);
box.graphics.drawRect(0, 0, 100, 50);
box.filters = [new DropShadowFilter(4, 45, 0x000000, 0.5, 6, 6)];
addChild(box);
trace(box.filters.length, box.width);
```

```text?output
1 100
```

`filters` is an array, applied in order. Reading it gives *copies*, so to change something, assign
it again:

```as3
import flash.display.Sprite;
import flash.filters.*;

var box:Sprite = new Sprite();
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

- `filters = []` or `null` removes them. Anything else in the array is an `ArgumentError` (2005).
- The effect isn't part of the object's size and doesn't react to the mouse.
- An object with filters is kept as a bitmap: `cacheAsBitmap` is then `true`. If it is too large
  for one (see [BitmapData](bitmaps.md#bitmapdata)), it is shown without them.
- Filters cost time whenever the object changes, more for a larger area and a higher quality.
- `BitmapData.applyFilter()` uses a filter on [a picture's pixels](bitmaps.md).

## Properties in common

| Property | Is |
|---|---|
| `blurX:Number`, `blurY:Number` | How soft it is, in pixels, 0 to 255; powers of two are fastest |
| `quality:int` | `BitmapFilterQuality.LOW` (1), `MEDIUM` (2) or `HIGH` (3); up to 15. With 0 there is no effect |
| `strength:Number` | How strong, 0 to 255 |
| `distance:Number`, `angle:Number` | How far away, in which direction in degrees |
| `color:uint`, `alpha:Number` | The colour, and how opaque from 0 to 1 |
| `inner:Boolean` | Whether it is drawn inside the shape |
| `knockout:Boolean` | Whether the object itself is left out, with only the effect showing |
| `clone():BitmapFilter` | A copy (all filters have it) |

Values beyond the limits are set to the limit, without an error:

```as3
import flash.filters.BlurFilter;

var blur:BlurFilter = new BlurFilter(900, -5, 99);
trace(blur.blurX, blur.blurY, blur.quality);
```

```text?output
255 0 15
```

An `alpha` is kept in 255 steps and so comes back slightly changed: 0.3 as 0.298...

`type` says where the effect lies: `BitmapFilterType.INNER`, `OUTER`, or `FULL` for both. Any other
word is taken as `"full"`.

## BitmapFilter

The class all filters extend. It can't be used itself (`ArgumentError` 2012), but serves as a type:
a variable declared as `BitmapFilter` can hold any filter.

## BlurFilter

`new BlurFilter(blurX:Number = 4, blurY:Number = 4, quality:int = 1)`

Properties: `blurX`, `blurY`, `quality`. With the quality 3 it is close to a Gaussian blur.

## DropShadowFilter

`new DropShadowFilter(distance:Number = 4, angle:Number = 45, color:uint = 0, alpha:Number = 1,
blurX:Number = 4, blurY:Number = 4, strength:Number = 1, quality:int = 1, inner:Boolean = false,
knockout:Boolean = false, hideObject:Boolean = false)`

Properties: `distance`, `angle`, `color`, `alpha`, `blurX`, `blurY`, `strength`, `quality`,
`inner`, `knockout`, and `hideObject:Boolean`, which leaves only the shadow.

## GlowFilter

`new GlowFilter(color:uint = 0xFF0000, alpha:Number = 1, blurX:Number = 6, blurY:Number = 6,
strength:Number = 2, quality:int = 1, inner:Boolean = false, knockout:Boolean = false)`

Properties: `color`, `alpha`, `blurX`, `blurY`, `strength`, `quality`, `inner`, `knockout`. With a
high strength and little blur it makes an outline.

## BevelFilter

`new BevelFilter(distance:Number = 4, angle:Number = 45, highlightColor:uint = 0xFFFFFF,
highlightAlpha:Number = 1, shadowColor:uint = 0, shadowAlpha:Number = 1, blurX:Number = 4,
blurY:Number = 4, strength:Number = 1, quality:int = 1, type:String = "inner",
knockout:Boolean = false)`

| Property | Is |
|---|---|
| `highlightColor:uint`, `highlightAlpha:Number` | The lit side |
| `shadowColor:uint`, `shadowAlpha:Number` | The dark side |
| `type:String` | One of `BitmapFilterType` |

And `distance`, `angle`, `blurX`, `blurY`, `strength`, `quality`, `knockout`.

## GradientGlowFilter and GradientBevelFilter

`new GradientGlowFilter(distance:Number = 4, angle:Number = 45, colors:Array = null,
alphas:Array = null, ratios:Array = null, blurX:Number = 4, blurY:Number = 4, strength:Number = 1,
quality:int = 1, type:String = "inner", knockout:Boolean = false)`, and the same for
`GradientBevelFilter`.

| Property | Is |
|---|---|
| `colors:Array` | The colours, up to 16 |
| `alphas:Array` | An opacity for each, 0 to 1 |
| `ratios:Array` | A place for each, 0 to 255 |
| `type:String` | One of `BitmapFilterType` |

And `distance`, `angle`, `blurX`, `blurY`, `strength`, `quality`, `knockout`.

Set `colors` first: their number decides how many of the others count. A missing opacity is 1;
fewer places than colours cut the colours off.

For a glow the first colour lies at the far edge and usually has the opacity 0. For a bevel the
middle, 128, is the object's own surface and has the opacity 0; the lit side lies below it, the
dark one above.

```as3
import flash.display.Sprite;
import flash.filters.*;

var gold:GradientGlowFilter = new GradientGlowFilter(0, 45, [0xFFFFFF, 0xFFCC00, 0xFF0000],
  [0, 1, 1], [0, 100, 255], 20, 20, 2, 2, BitmapFilterType.OUTER);
var box:Sprite = new Sprite();
box.filters = [gold];
```

## ColorMatrixFilter

`new ColorMatrixFilter(matrix:Array = null)` calculates each pixel's colour from its old one.

`matrix:Array` holds 20 numbers in four rows, for the new red, green, blue and alpha. In each row
the first four are multiplied by the old red, green, blue and alpha, and the fifth is added.
Missing numbers are 0. Without an array it changes nothing.

```as3
import flash.filters.ColorMatrixFilter;

// Shades of grey
var r:Number = 0.31, g:Number = 0.61, b:Number = 0.08;
var gray:ColorMatrixFilter = new ColorMatrixFilter([
  r, g, b, 0, 0,
  r, g, b, 0, 0,
  r, g, b, 0, 0,
  0, 0, 0, 1, 0
]);
this.filters = [gray];
```

## ConvolutionFilter

`new ConvolutionFilter(matrixX:Number = 0, matrixY:Number = 0, matrix:Array = null,
divisor:Number = 1, bias:Number = 0, preserveAlpha:Boolean = true, clamp:Boolean = true,
color:uint = 0, alpha:Number = 0)` makes each pixel from itself and those around it: for
sharpening, finding edges, embossing.

| Property | Is |
|---|---|
| `matrixX:Number`, `matrixY:Number` | The size of the grid, up to 15. Set it before `matrix` |
| `matrix:Array` | The grid's numbers, row by row: how much each neighbour counts |
| `divisor:Number` | The sum is divided by this; usually the total of the numbers |
| `bias:Number` | And this is added |
| `preserveAlpha:Boolean` | Whether alpha is left alone |
| `clamp:Boolean` | Whether pixels beyond the edge count as those at the edge; if not, `color` and `alpha` are used |
| `color:uint`, `alpha:Number` | See `clamp` |

Unlike in ActionScript 2.0, the divisor isn't worked out for you; it is 1 if you don't give it.

```as3
import flash.filters.ConvolutionFilter;

var soften:ConvolutionFilter = new ConvolutionFilter(3, 3, [
  1, 1, 1,
  1, 1, 1,
  1, 1, 1
], 9);
trace(soften.divisor, soften.matrix.length);
```

```text?output
9 9
```

## DisplacementMapFilter

`new DisplacementMapFilter(mapBitmap:BitmapData = null, mapPoint:Point = null, componentX:uint = 0,
componentY:uint = 0, scaleX:Number = 0, scaleY:Number = 0, mode:String = "wrap", color:uint = 0,
alpha:Number = 0)` shifts pixels as told by the colours of a bitmap: for lenses, water, heat.

| Property | Is |
|---|---|
| `mapBitmap:BitmapData` | The map. A channel's value of 128 doesn't move the pixel; 0 and 255 move it most, in opposite directions |
| `mapPoint:Point` | Where the map's corner lies on the object, in whole pixels |
| `componentX:uint`, `componentY:uint` | Which channel tells the shift across, and down: one of [`BitmapDataChannel`](bitmaps.md) |
| `scaleX:Number`, `scaleY:Number` | How strong, -65535 to 65535 |
| `mode:String` | What comes in from beyond the edge |
| `color:uint`, `alpha:Number` | For the mode `"color"` |

The modes are in `DisplacementMapFilterMode`: `WRAP` the other side, `CLAMP` the edge, `IGNORE` the
pixel unmoved, `COLOR` the colour given. Another word is an `ArgumentError` (2008).

Reading `mapBitmap` gives a copy of the picture. After changing the map, assign it and `filters`
again.

## ShaderFilter

Player 10. `new ShaderFilter(shader:Shader = null)` uses a [shader](shader.md) as a filter. The
object is the shader's first picture; it needs no `input` set for it.

| Property | Is |
|---|---|
| `shader:Shader` | The shader. Using the filter without one is an `ArgumentError` (2171) |
| `leftExtension:int`, `rightExtension:int`, `topExtension:int`, `bottomExtension:int` | How many pixels more it needs on each side, for effects that go beyond the object; 0 at first |

`clone()` gives `null` for this one.
