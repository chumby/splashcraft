# Coming from ActionScript 2.0

The syntax is close enough that old code looks right, and different enough that hardly any of it
runs unchanged. A movie is one or the other: there is no way to mix them in one file, and a movie
loaded into another of the other kind shares nothing with it.

## The language

| ActionScript 2.0 | ActionScript 3.0 |
|---|---|
| `Void` | `void` |
| `intrinsic class` | Not needed |
| `class com.example.Dice { }` | `package com.example { public class Dice { } }` |
| No attribute means public | No attribute means `internal` |
| `private` includes classes that extend | `protected`; `private` is the class alone |
| Overriding just happens | `override` is required |
| Missing arguments are `undefined` | An error, unless the parameter has a default value |
| Too many arguments are ignored | An error, unless the function has `...rest` |
| `this` depends on the call | A method always keeps its object; `Delegate` isn't needed |
| Unset variables are `undefined` | They have their type's default: `null`, `0`, `NaN`, `false` |
| One number type | `int`, `uint` and `Number` |
| `_global` | A static member of a class |
| `eval("name" + i)`, `set()` | `this["name" + i]` |
| `#include "a.as"` | `include "a.as"` |
| `#initclip` | Not needed: a symbol has a class |
| `for (x in object)` gives names as text | An array's are numbers |
| Failures are silent | Failures throw errors |

A constructor returns nothing in either; types are checked by the player, not only by the
compiler; and the older syntax (`tellTarget`, slash paths, `eq`, `add`) is gone.

## Movie clips

| ActionScript 2.0 | ActionScript 3.0 |
|---|---|
| `_x`, `_y`, `_width`, `_height`, `_alpha`, `_visible`, `_rotation`, `_name` | The same without `_` |
| `_xscale`, `_yscale` | `scaleX`, `scaleY` |
| `_alpha = 50`, `_xscale = 200` | `alpha = 0.5`, `scaleX = 2`: 1 is the whole |
| `_xmouse`, `_ymouse` | `mouseX`, `mouseY` |
| `_currentframe`, `_totalframes` | `currentFrame`, `totalFrames` |
| `_parent` | `parent`; its type is the container's, so cast it: `MovieClip(parent)` |
| `_root` | `root`, likewise `MovieClip(root)` |
| `_level5` | Not there; add a `Loader` where you like |
| `attachMovie("Ship", "ship1", 5)` | `var ship1:Ship = new Ship(); addChild(ship1);` |
| `createEmptyMovieClip()` | `new Sprite()` or `new MovieClip()`, then `addChild()` |
| `duplicateMovieClip()` | `new` once more |
| `removeMovieClip()` | `parent.removeChild(clip)` |
| `getNextHighestDepth()`, `swapDepths()` | `addChild()` puts on top; `setChildIndex()`, `swapChildren()` |
| `clip.beginFill()`, `lineTo()` | `clip.graphics.beginFill()`, `clip.graphics.lineTo()` |
| `loadMovie()`, `MovieClipLoader` | `Loader` |
| `hitTest()` | `hitTestObject()`, `hitTestPoint()` |

Depths have no gaps any more: the children of a container are numbered from 0 without holes.

## Things that happen

| ActionScript 2.0 | ActionScript 3.0 |
|---|---|
| `on (release) { }` on the instance | A listener for `MouseEvent.CLICK` in a frame script |
| `button.onPress = function() { }` | `button.addEventListener(MouseEvent.MOUSE_DOWN, pressed)` |
| `onEnterFrame` | `Event.ENTER_FRAME` |
| `onRollOver`, `onRollOut` | `MouseEvent.ROLL_OVER`, `ROLL_OUT` |
| `onReleaseOutside` | `MouseEvent.MOUSE_UP` on `stage` |
| `Key.addListener()`, `Key.isDown()` | `KeyboardEvent` on `stage`; keep track of the keys yourself |
| `Stage.addListener()` | `stage.addEventListener(Event.RESIZE, ...)` |
| `setInterval(object, "method", 100)` | `Timer`, or `setInterval(object.method, 100)` |

A function named like an old handler compiles, with a warning, and is never called:

```as3?warning
function onEnterFrame():void {
  trace("never");
}
```

The warning has the number 1090 and names the event to listen for.

## Functions and loading

| ActionScript 2.0 | ActionScript 3.0 |
|---|---|
| `getURL("page.html", "_blank")` | `navigateToURL(new URLRequest("page.html"), "_blank")` |
| `LoadVars`, `loadVariables()` | `URLLoader`, `URLVariables` |
| `XML.load()`, `firstChild`, `childNodes` | `URLLoader`, then [`XML`](xml.md) and its paths |
| `new Sound(); sound.attachSound("Beep")` | `new Beep().play()` |
| `fscommand()` | The same, in `flash.system` |
| `chr()`, `ord()`, `substring()`, `int()` | Methods of `String`; `int()` converts |
| `random(10)` | `int(Math.random() * 10)` |
| `getTimer()` | The same |
| `trace(a)` | The same, and takes several values |

## How to go about it

1. Change `Void`, add the packages and `public`, `override` and the missing types.
2. Compile in strict mode and work through the messages from the top. The first often causes
   those after it.
3. Replace handlers by listeners.
4. Play it with Test Movie's Output panel in view, and look up the
   [run-time errors](errors.md#run-time-errors).
