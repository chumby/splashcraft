# Bitmaps

A picture made of pixels has two parts: `flash.display.BitmapData` holds the pixels, and a
`flash.display.Bitmap` shows them. Several `Bitmap`s can show the same data.

```as3
import flash.display.*;

var dots:BitmapData = new BitmapData(40, 30, false, 0x003366);
dots.setPixel(5, 5, 0xFFFFFF);
trace(dots.getPixel(5, 5).toString(16), dots.getPixel(0, 0).toString(16));

var picture:Bitmap = new Bitmap(dots);
picture.x = 100;
addChild(picture);
trace(picture.width, picture.height);
```

```text?output
ffffff 3366
40 30
```

A picture in the library that has a class (Linkage) is a `BitmapData`:
`new Bitmap(new Photo(0, 0))`. A picture loaded with a [Loader](loader.md) is a `Bitmap`.

## Bitmap

| Member | Is |
|---|---|
| `new Bitmap(bitmapData:BitmapData = null, pixelSnapping:String = "auto", smoothing:Boolean = false)` | |
| `bitmapData:BitmapData` | What it shows. Setting it also sets `smoothing` to `false` |
| `smoothing:Boolean` | Whether it is smoothed when scaled or turned |
| `pixelSnapping:String` | Whether it is put on whole pixels: `PixelSnapping.AUTO` if it isn't scaled or turned, `PixelSnapping.ALWAYS`, `PixelSnapping.NEVER` |

A `Bitmap` has no mouse events; put it in a `Sprite` for those.

## BitmapData

Colours are numbers: `0xRRGGBB`, or with alpha `0xAARRGGBB`, where `0xFF` in front is solid. A
picture is *transparent* (it has alpha) or not; that can't be changed later.

| Member | Is |
|---|---|
| `new BitmapData(width:int, height:int, transparent:Boolean = true, fillColor:uint = 0xFFFFFFFF)` | A picture in one colour. For a clear one give 0; without it, it is white |
| `width:int`, `height:int`, `rect:Rectangle` | Its size (read only) |
| `transparent:Boolean` | Whether it has alpha (read only) |
| `clone():BitmapData` | A copy |
| `dispose():void` | Frees the memory at once. After that nearly everything is an `ArgumentError` (2015) |

Up to player 9 a side can have 2880 pixels; from 10 on 8191, with 16,777,215 in all. More is an
`ArgumentError` (2015); from player 11 on there is no such limit.

### Single pixels

| Member | Is |
|---|---|
| `getPixel(x:int, y:int):uint`, `setPixel(x:int, y:int, color:uint):void` | The colour without alpha |
| `getPixel32(x:int, y:int):uint`, `setPixel32(x:int, y:int, color:uint):void` | With alpha |
| `lock():void`, `unlock(changeRect:Rectangle = null):void` | Between the two, the `Bitmap`s that show it aren't drawn anew: quicker for many changes |

Outside the picture, reading gives 0 and setting does nothing. In a half clear picture a colour may
come back slightly changed, since the player keeps it multiplied by its alpha; with alpha 0 it is
lost.

### Many pixels

| Member | Is |
|---|---|
| `fillRect(rect:Rectangle, color:uint):void` | One colour, with alpha |
| `floodFill(x:int, y:int, color:uint):void` | The connected area of the colour at that place |
| `getPixels(rect:Rectangle):ByteArray`, `setPixels(rect:Rectangle, inputByteArray:ByteArray):void` | Four bytes a pixel: alpha, red, green, blue. Set `position` to 0 before `setPixels()` |
| `getVector(rect:Rectangle):Vector.<uint>`, `setVector(rect:Rectangle, inputVector:Vector.<uint>):void` | A number a pixel (10) |
| `copyPixels(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, alphaBitmapData:BitmapData = null, alphaPoint:Point = null, mergeAlpha:Boolean = false):void` | Copies a part of another picture. With `mergeAlpha` clear parts let through what was there; `alphaBitmapData` gives the alpha from a third picture |
| `copyChannel(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, sourceChannel:uint, destChannel:uint):void` | One of the four parts of each colour: constants of `BitmapDataChannel` |
| `scroll(x:int, y:int):void` | Moves the pixels; at the edge the old ones stay |
| `draw(source:IBitmapDrawable, matrix:Matrix = null, colorTransform:ColorTransform = null, blendMode:String = null, clipRect:Rectangle = null, smoothing:Boolean = false):void` | Draws a display object or another picture into it |

`BitmapDataChannel` has `RED` 1, `GREEN` 2, `BLUE` 4 and `ALPHA` 8; they can be joined with `|`.

`IBitmapDrawable` is the interface of what `draw()` takes: every `DisplayObject` and `BitmapData`.
`draw()` minds neither the place nor the scale the object has on the stage: its origin comes to
0, 0, and what lies left of or above it is cut off. Give a matrix to move it. Drawing something from
another domain is a `SecurityError` (2122) without leave.

```as3
import flash.display.*;
import flash.geom.*;

function snapshot(what:DisplayObject):BitmapData {
  var area:Rectangle = what.getBounds(what);
  var data:BitmapData = new BitmapData(Math.ceil(area.width), Math.ceil(area.height), true, 0);
  var move:Matrix = new Matrix();
  move.translate(-area.x, -area.y);
  data.draw(what, move);
  return data;
}
```

```as3
import flash.display.BitmapData;
import flash.geom.*;

var small:BitmapData = new BitmapData(4, 2, true, 0xFFFF0000);
small.fillRect(new Rectangle(0, 0, 2, 2), 0x8000FF00);
trace(small.getVector(small.rect).length, small.getPixel32(3, 0).toString(16));
trace(small.getPixels(new Rectangle(3, 0, 1, 1)).length);

var other:BitmapData = new BitmapData(4, 2, false, 0);
other.copyPixels(small, new Rectangle(2, 0, 2, 2), new Point(0, 0));
trace(other.getPixel(0, 0).toString(16), other.getPixel(2, 0));
```

```text?output
8 ffff0000
4
ff0000 0
```

### Comparing and finding

| Member | Is |
|---|---|
| `compare(otherBitmapData:BitmapData):Object` | 0 if they are the same; -3 or -4 if the width or height differs; else a `BitmapData` of the differences |
| `getColorBoundsRect(mask:uint, color:uint, findColor:Boolean = true):Rectangle` | The rectangle around all pixels of a colour, looking at the bits in `mask`; with `false`, around all others |
| `hitTest(firstPoint:Point, firstAlphaThreshold:uint, secondObject:Object, secondBitmapDataPoint:Point = null, secondAlphaThreshold:uint = 1):Boolean` | Whether its solid parts touch a point, a rectangle or another picture. A pixel counts from this alpha on, 0 to 255 |
| `histogram(hRect:Rectangle = null):Vector.<Vector.<Number>>` | How often each value comes: four lists of 256, for red, green, blue and alpha (10) |
| `threshold(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, operation:String, threshold:uint, color:uint = 0, mask:uint = 0xFFFFFFFF, copySource:Boolean = false):uint` | Gives `color` to the pixels for which the comparison holds (`"<"`, `">="`, `"=="`...); how many there were |

```as3
import flash.display.BitmapData;
import flash.geom.*;

var map:BitmapData = new BitmapData(100, 100, false, 0xFFFFFF);
map.fillRect(new Rectangle(20, 30, 10, 5), 0x000000);
trace(map.getColorBoundsRect(0xFFFFFF, 0x000000));
trace(map.compare(map.clone()), map.compare(new BitmapData(50, 100)));
trace(map.threshold(map, map.rect, new Point(), "==", 0xFF000000, 0xFFFF0000));
trace(map.getPixel(20, 30).toString(16));
```

```text?output
(x=20, y=30, w=10, h=5)
0 -3
50
ff0000
```

### Effects

| Member | Is |
|---|---|
| `applyFilter(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, filter:BitmapFilter):void` | A filter, for good |
| `generateFilterRect(sourceRect:Rectangle, filter:BitmapFilter):Rectangle` | How large the result of a filter will be |
| `colorTransform(rect:Rectangle, colorTransform:ColorTransform):void` | Changes the colours |
| `merge(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, redMultiplier:uint, greenMultiplier:uint, blueMultiplier:uint, alphaMultiplier:uint):void` | Mixes two pictures; 256 is all of the source, 0 none |
| `paletteMap(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, redArray:Array = null, greenArray:Array = null, blueArray:Array = null, alphaArray:Array = null):void` | New colours from four lists of 256; the numbers found are added |
| `noise(randomSeed:int, low:uint = 0, high:uint = 255, channelOptions:uint = 7, grayScale:Boolean = false):void` | Each pixel by chance. The same seed gives the same picture |
| `perlinNoise(baseX:Number, baseY:Number, numOctaves:uint, randomSeed:int, stitch:Boolean, fractalNoise:Boolean, channelOptions:uint = 7, grayScale:Boolean = false, offsets:Array = null):void` | Clouds, marble, water: `baseX` and `baseY` are the size of the spots, `numOctaves` the detail; `stitch` makes the edges fit; `offsets`, a `Point` for each octave, moves them |
| `pixelDissolve(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, randomSeed:int = 0, numPixels:int = 0, fillColor:uint = 0):int` | Copies some pixels, spread by chance. Give the number it returns as the next `randomSeed`, until all are done |
