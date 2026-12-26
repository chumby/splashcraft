# MovieClip

A timeline on the stage: the main one, an instance of a movie clip symbol, or an empty one made by
a script. Its place, size and look are among the [display properties](display.md).

A clip can hold variables of your own, since `MovieClip` is a dynamic class. Your class can extend
it, and be linked to a symbol.

## Playing

| Member | Is |
|---|---|
| `play()`, `stop()` | Starts, stops this clip's playhead |
| `gotoAndPlay(frame:Object)`, `gotoAndStop(frame:Object)` | Goes to a frame by number or label |
| `nextFrame()`, `prevFrame()` | One frame on, back; and stops |
| `_currentframe:Number` | The frame it is on, from 1 (read only) |
| `_totalframes:Number` | How many it has (read only) |
| `_framesloaded:Number` | How many have arrived (read only) |

Clips inside this one aren't affected. To make a clip run backwards, call `prevFrame()` in its
`onEnterFrame`.

## Making and removing clips

| Method | Does |
|---|---|
| `attachMovie(id:String, name:String, depth:Number, [init:Object]):MovieClip` | Puts an instance of a library symbol in this clip |
| `createEmptyMovieClip(name:String, depth:Number):MovieClip` | Makes an empty clip in this one |
| `duplicateMovieClip(name:String, depth:Number, [init:Object]):MovieClip` | Makes a copy beside this clip |
| `createTextField(name:String, depth:Number, x:Number, y:Number, width:Number, height:Number):TextField` | Makes a [text field](textfield.md) in this clip |
| `attachBitmap(bitmap:BitmapData, depth:Number, [snapping:String], [smoothing:Boolean])` | Shows a [bitmap](bitmapdata.md) in this clip (player 8) |
| `removeMovieClip()` | Removes this clip |

For `attachMovie()` the symbol needs a linkage identifier: *Export for ActionScript* in its
properties. The properties of `init` are copied to the new clip before anything in it runs.

```as
for (var i = 0; i < 3; i++) {
  var dot:MovieClip = createEmptyMovieClip("dot" + i, getNextHighestDepth());
  dot._x = i * 20;
}
trace(this["dot" + 2]._x);
dot1.removeMovieClip();
trace(dot1);
```

```text?output
40
undefined
```

A copy has the original's shapes, also those drawn by script, but not its variables. It starts at
frame 1.

`removeMovieClip()` works only on clips at depth 0 and above. Clips placed in the authoring tool lie
below 0; move them up with `swapDepths()` first.

### Depths

In each clip every depth holds one object. A higher one lies in front.

| Method | Does |
|---|---|
| `getNextHighestDepth():Number` | A depth above all that are used, 0 or more |
| `getDepth():Number` | This clip's depth |
| `getInstanceAtDepth(depth:Number):MovieClip` | What is at a depth, or `undefined` |
| `swapDepths(target:Object)` | Changes places with another clip, or moves to a depth given as a number |

Making something at a depth in use *replaces* what is there, without a message. It is the usual
reason for only the last of several clips being visible.

```as
createEmptyMovieClip("first", 5);
createEmptyMovieClip("second", 5);
trace(first);
trace(second.getDepth() + " " + getNextHighestDepth());
```

```text?output
undefined
5 6
```

To bring a clip to the front: `clip.swapDepths(clip._parent.getNextHighestDepth())`.

## Loading

| Member | Does |
|---|---|
| `loadMovie(url:String, [method:String])` | Loads a movie or picture (JPEG; from player 8 GIF and PNG) in the place of this clip's contents |
| `unloadMovie()` | Takes it out |
| `loadVariables(url:String, [method:String])` | Loads `name=value` pairs as variables of the clip |
| `getBytesLoaded():Number`, `getBytesTotal():Number` | How much has arrived, of how much |
| `getURL(url:String, [window:String], [method:String])` | Opens a page in the browser |
| `getSWFVersion():Number` | The SWF version the clip's movie was published for |
| `_lockroot:Boolean` | Whether `_root` in a loaded movie means that movie's own main timeline |

Loading replaces the clip: its variables, handlers and drawings are gone. Load into an empty clip
inside, and put handlers on the outer one. [`MovieClipLoader`](loading.md#moviecliploader) tells
when it is done.

## Drawing

Lines and fills drawn by a script lie behind everything else in the clip.

| Method | Does |
|---|---|
| `lineStyle([thickness:Number], [rgb:Number], [alpha:Number], [pixelHinting:Boolean], [scale:String], [caps:String], [joints:String], [miter:Number])` | Sets the pen; without arguments, none |
| `moveTo(x:Number, y:Number)` | Moves the pen without drawing |
| `lineTo(x:Number, y:Number)` | Draws a line to there |
| `curveTo(controlX:Number, controlY:Number, x:Number, y:Number)` | Draws a curve to (`x`, `y`), bent towards the control point |
| `beginFill(rgb:Number, [alpha:Number])` | What is outlined next is filled |
| `beginGradientFill(type:String, colors:Array, alphas:Array, ratios:Array, matrix:Object, [spread:String], [interpolation:String], [focal:Number])` | The same with a gradient |
| `beginBitmapFill(bitmap:BitmapData, [matrix:Matrix], [repeat:Boolean], [smoothing:Boolean])` | The same with a bitmap (player 8) |
| `lineGradientStyle(type:String, colors:Array, alphas:Array, ratios:Array, matrix:Object, [spread:String], [interpolation:String], [focal:Number])` | Gives the pen a gradient (player 8) |
| `endFill()` | Closes the outline and fills it |
| `clear()` | Removes all that was drawn, and the pen's style |

- `thickness` is 0 to 255 points; 0 is a hairline, always one pixel wide.
- `alpha` is 0 to 100.
- `scale` is `"normal"`, `"none"` (a line that keeps its width), `"vertical"` or `"horizontal"`;
  `caps` is `"round"`, `"square"` or `"none"`; `joints` is `"round"`, `"bevel"` or `"miter"`.
  These need player 8.

A circle, from eight curves:

```as
function circle(clip:MovieClip, x:Number, y:Number, r:Number) {
  var step = Math.PI / 4;
  var far = r / Math.cos(step / 2);
  clip.moveTo(x + r, y);
  for (var a = step; a < 2 * Math.PI + 0.01; a += step) {
    clip.curveTo(x + far * Math.cos(a - step / 2), y + far * Math.sin(a - step / 2),
                 x + r * Math.cos(a), y + r * Math.sin(a));
  }
}
var c:MovieClip = createEmptyMovieClip("c", 1);
c.beginFill(0x3366CC);
circle(c, 0, 0, 50);
c.endFill();
trace(Math.round(c._width));
```

```text?output
100
```

### Gradients

`type` is `"linear"` or `"radial"`. The three arrays go together, an entry for each colour: the
colour, its opacity 0 to 100, and its place 0 to 255. The matrix says where the gradient lies;
[`Matrix.createGradientBox()`](geometry.md#matrix) makes one:

```as
import flash.geom.Matrix;

var sky:MovieClip = createEmptyMovieClip("sky", 1);
var m:Matrix = new Matrix();
m.createGradientBox(200, 100, Math.PI / 2, 0, 0);
sky.beginGradientFill("linear", [0x000066, 0x99CCFF], [100, 100], [0, 255], m);
sky.lineTo(200, 0);
sky.lineTo(200, 100);
sky.lineTo(0, 100);
sky.endFill();
```

For player 7 it is an object `{matrixType: "box", x: 0, y: 0, w: 200, h: 100, r: angle}`.

`spread` (`"pad"`, `"reflect"` or `"repeat"`) says what comes beyond the last colour,
`interpolation` (`"RGB"` or `"linearRGB"`) how colours mix, `focal` (-1 to 1) moves a radial
gradient's bright spot off its centre. They need player 8.

## Coordinates and hits

| Method | Does |
|---|---|
| `hitTest(target:Object):Boolean` | Whether the boxes round this clip and another overlap |
| `hitTest(x:Number, y:Number, [shape:Boolean]):Boolean` | Whether a point of the *stage* is in the clip's box, or with `true` on its shapes |
| `getBounds([space:Object]):Object` | The box round it, as `xMin`, `xMax`, `yMin`, `yMax`, in another clip's coordinates |
| `getRect([space:Object]):Object` | The same without the width of lines (player 8) |
| `localToGlobal(point:Object)` | Turns `point.x` and `point.y` from the clip's coordinates into the stage's |
| `globalToLocal(point:Object)` | The reverse |

```as
var c:MovieClip = createEmptyMovieClip("c", 1);
c.beginFill(0);
c.lineTo(100, 0);
c.lineTo(100, 50);
c.lineTo(0, 50);
c.endFill();
c._x = 10;

var b = c.getBounds(this);
trace(b.xMin + " to " + b.xMax);
trace(c.hitTest(15, 5, true));
var p = {x: 0, y: 0};
c.localToGlobal(p);
trace(p.x);
```

```text?output
10 to 110
true
10
```

## Dragging and masks

| Member | Does |
|---|---|
| `startDrag([lockCenter:Boolean], [left:Number, top:Number, right:Number, bottom:Number])` | The clip follows the mouse, within these limits. One clip can be dragged at a time |
| `stopDrag()` | Ends it |
| `_droptarget:String` | The path, with slashes, of the clip it was dropped on; `eval()` gives the clip |
| `setMask(mask:Object)` | Shows this clip only where `mask` has shapes; `null` ends it |
| `scrollRect:Object` | A [Rectangle](geometry.md#rectangle): only this part is shown, moved to the clip's origin (player 8) |

```as
var knob:MovieClip = createEmptyMovieClip("knob", 1);
knob.onPress = function() {
  this.startDrag(false, 0, this._y, 200, this._y);
};
knob.onRelease = knob.onReleaseOutside = function() {
  this.stopDrag();
};
```

## Properties

| Property | Is |
|---|---|
| `hitArea:Object` | Another clip whose shapes react to the mouse for this one |
| `tabChildren:Boolean` | Whether the Tab key reaches what is inside |
| `focusEnabled:Boolean` | Whether it can have the keyboard focus without being a button |
| `opaqueBackground:Number` | A colour to fill its box with (player 8) |
| `transform:Transform` | Its matrix and colours as [objects](geometry.md#transform) (player 8) |
| `forceSmoothing:Boolean` | Whether a loaded picture is smoothed when scaled (player 9) |

## Handlers

| Handler | Is called |
|---|---|
| `onEnterFrame()` | Once a frame, also while the clip is stopped |
| `onLoad()` | When the clip has appeared; see below |
| `onUnload()` | In the first frame after it has been removed |
| `onData()` | When data has arrived by `loadVariables()` or `loadMovie()` |
| `onPress()` | The mouse is pressed on it |
| `onRelease()` | And let go on it |
| `onReleaseOutside()` | Pressed on it, let go elsewhere |
| `onRollOver()`, `onRollOut()` | The mouse comes over it, leaves it |
| `onDragOver()`, `onDragOut()` | The same with the button held down |
| `onMouseDown()`, `onMouseUp()`, `onMouseMove()` | Anywhere on the stage |
| `onKeyDown()`, `onKeyUp()` | A key, while the clip has the focus |
| `onSetFocus(old:Object)`, `onKillFocus(new:Object)` | It gets, loses the keyboard focus |

```as
var c:MovieClip = createEmptyMovieClip("c", 1);
var n = 0;
c.onEnterFrame = function() {
  this._x += 5;
  if (++n == 3) {
    delete this.onEnterFrame;
    trace("arrived at " + this._x);
  }
};
```

```text?output
arrived at 15
```

- A clip with any of the handlers from `onPress` to `onDragOut` is a button: the hand shows, and
  clips and buttons *inside* it no longer get the mouse.
- `onLoad` can be given to a clip right after making it. For one that is on the stage already it
  comes too late: use a class linked to the symbol, or `onClipEvent (load)` on the instance.
- `getTextSnapshot():TextSnapshot` gives the clip's [static text](text.md#textsnapshot).
- `attachAudio(source:Object)` plays the sound of a [stream](video.md) through this clip.
