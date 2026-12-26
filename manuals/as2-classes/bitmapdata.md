# BitmapData

`flash.display.BitmapData`, from player 8: a picture whose pixels a script can read and set. A
clip shows it with `attachBitmap()`.

```as
import flash.display.BitmapData;
import flash.geom.*;

var picture:BitmapData = new BitmapData(100, 50, false, 0xFFFFFF);
picture.setPixel(1, 1, 0xFF0000);
picture.fillRect(new Rectangle(50, 0, 50, 50), 0x0000FF);
trace(picture.getPixel(1, 1).toString(16));

createEmptyMovieClip("holder", 1).attachBitmap(picture, 1);
trace(holder._width);
```

```text?output
ff0000
100
```

## Making one

| Member | Is |
|---|---|
| `new BitmapData(width:Number, height:Number, [transparent:Boolean], [fill:Number])` | Without the last two it is transparent and filled with opaque white |
| `BitmapData.loadBitmap(id:String):BitmapData` | One from the library, by its linkage identifier (static) |
| `clone():BitmapData` | A copy |
| `dispose()` | Frees the memory; the bitmap can't be used any more |
| `width:Number`, `height:Number` | The size (read only); -1 after `dispose()` |
| `rectangle:Rectangle` | The size as a rectangle at (0, 0) (read only) |
| `transparent:Boolean` | Whether it keeps alpha (read only) |

Neither side may be over 2880 pixels, nor 0: there is no message then, but nothing in it works. A
pixel takes four bytes, so 1000 by 1000 is 4 MB. Call `dispose()` on what is no longer needed.

## Colours

A colour is `0xRRGGBB`, or with alpha `0xAARRGGBB`, where `00` is clear and `FF` opaque. A
transparent bitmap needs the second form: `0x000000FF` is a *clear* blue. Such numbers come back
negative when the alpha is 80 or more; take them apart like this:

```as
import flash.display.BitmapData;

var b:BitmapData = new BitmapData(2, 2, true, 0x80FF0000);
var c:Number = b.getPixel32(0, 0);
trace(c);
trace((c >>> 24) + " " + (c & 0xFFFFFF).toString(16));
```

```text?output
-2130771968
128 ff0000
```

In a transparent bitmap colours are kept multiplied by the alpha, so what you read back can differ
a little, and the colour of a clear pixel is lost.

## Pixels and areas

| Method | Does |
|---|---|
| `getPixel(x:Number, y:Number):Number` | The colour without alpha; 0 outside |
| `getPixel32(x:Number, y:Number):Number` | With alpha |
| `setPixel(x:Number, y:Number, color:Number)` | Sets one, keeping its alpha |
| `setPixel32(x:Number, y:Number, color:Number)` | Sets one with alpha |
| `fillRect(area:Rectangle, color:Number)` | Fills an area |
| `floodFill(x:Number, y:Number, color:Number)` | Fills from a pixel on, over all that have its colour and touch |
| `scroll(x:Number, y:Number)` | Moves the picture; what is uncovered stays as it was |

## Drawing and copying

| Method | Does |
|---|---|
| `draw(source:Object, [matrix:Matrix], [colors:ColorTransform], [blend:Object], [clip:Rectangle], [smooth:Boolean])` | Draws a clip, text field or bitmap into it |
| `copyPixels(source:BitmapData, area:Rectangle, to:Point, [alpha:BitmapData], [alphaPoint:Point], [mergeAlpha:Boolean])` | Copies part of a bitmap. The fastest way |
| `copyChannel(source:BitmapData, area:Rectangle, to:Point, from:Number, into:Number)` | Copies one channel into another: 1 red, 2 green, 4 blue, 8 alpha |
| `merge(source:BitmapData, area:Rectangle, to:Point, red:Number, green:Number, blue:Number, alpha:Number)` | Mixes two; 0 keeps this one, 256 takes the other |

`draw()` ignores the clip's own place, scale and angle: it draws what is inside, from the clip's
origin on. What lies left of or above that is cut off. Give a matrix to move it:

```as
import flash.display.BitmapData;
import flash.geom.*;

var dot:MovieClip = createEmptyMovieClip("dot", 1);
dot.beginFill(0x00FF00);
dot.moveTo(-5, -5);
dot.lineTo(5, -5);
dot.lineTo(5, 5);
dot.lineTo(-5, 5);
dot.endFill();

var b:BitmapData = new BitmapData(10, 10, false, 0);
var m:Matrix = new Matrix();
m.translate(5, 5);
b.draw(dot, m);
```

Things loaded from another domain can only be drawn if that domain allows it.

## Changing colours

| Method | Does |
|---|---|
| `colorTransform(area:Rectangle, colors:ColorTransform)` | Multiplies and adds; see [ColorTransform](geometry.md#colortransform) |
| `applyFilter(source:BitmapData, area:Rectangle, to:Point, filter:BitmapFilter):Number` | Puts a [filtered](filters.md) copy here; negative if it failed |
| `generateFilterRect(area:Rectangle, filter:BitmapFilter):Rectangle` | How large the result of a filter would be |
| `paletteMap(source:BitmapData, area:Rectangle, to:Point, [red:Array], [green:Array], [blue:Array], [alpha:Array])` | Looks up each channel in an array of 256 colours and adds the results |
| `threshold(source:BitmapData, area:Rectangle, to:Point, operation:String, limit:Number, [color:Number], [mask:Number], [copySource:Boolean]):Number` | Gives `color` to all pixels for which the comparison (`"<"`, `"<="`, `">"`, `">="`, `"=="`, `"!="`) with `limit` holds; returns how many |

## Making patterns

| Method | Does |
|---|---|
| `noise(seed:Number, [low:Number], [high:Number], [channels:Number], [gray:Boolean])` | Fills it with random pixels |
| `perlinNoise(baseX:Number, baseY:Number, octaves:Number, seed:Number, stitch:Boolean, fractal:Boolean, [channels:Number], [gray:Boolean], [offsets:Object])` | Fills it with clouds, about `baseX` by `baseY` pixels large. Each octave adds finer detail, and time |
| `pixelDissolve(source:BitmapData, area:Rectangle, to:Point, [seed:Number], [count:Number], [fill:Number]):Number` | Copies some pixels, scattered; give the number it returns as the next seed to go on |

`channels` is a sum of 1 red, 2 green, 4 blue, 8 alpha. The same seed gives the same picture.
`stitch` makes the edges fit together for tiling. `offsets` is an array with a point for each
octave; changing them makes the clouds drift.

## Examining

| Method | Gives |
|---|---|
| `getColorBoundsRect(mask:Number, color:Number, [find:Boolean]):Rectangle` | The box round all pixels of a colour, or with `false` round all others. Only the bits in `mask` are compared |
| `hitTest(first:Point, firstAlpha:Number, second:Object, [secondPoint:Point], [secondAlpha:Number]):Boolean` | Whether opaque pixels of this bitmap, placed at `first`, touch a point, a rectangle or another bitmap |
| `compare(other:BitmapData):Object` | 0 if both are the same; a bitmap of the differences; a negative number if the sizes differ (player 9) |

```as
import flash.display.BitmapData;
import flash.geom.*;

var b:BitmapData = new BitmapData(10, 10, false, 0xFF0000);
b.fillRect(new Rectangle(5, 5, 3, 2), 0x0000FF);
trace(b.getColorBoundsRect(0xFFFFFF, 0x0000FF, true));
```

```text?output
(x=5, y=5, w=3, h=2)
```
