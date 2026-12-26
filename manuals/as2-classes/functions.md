# Functions and global properties

These can be called from any script. Those that act on a timeline act on the one the script
belongs to.

## Timeline

| Function | Does |
|---|---|
| `play()`, `stop()` | Starts, stops the playhead |
| `gotoAndPlay([scene:String], frame:Object)` | Goes to a frame, by number or label, and plays |
| `gotoAndStop([scene:String], frame:Object)` | Goes to a frame and stops |
| `nextFrame()`, `prevFrame()` | One frame on, back; and stops |
| `nextScene()`, `prevScene()` | To the first frame of the next, previous scene |
| `call(frame:Object)` | Runs another frame's script without going there; use a function instead |
| `stopAllSounds()` | Silences all sounds playing now |

`gotoAndPlay()` doesn't end the script; what follows it still runs. The scene can only be named
on the main timeline.

## Movie clips

Most of these are older forms of [MovieClip](movieclip.md) methods. `target` is a clip or its path
as text.

| Function | Does |
|---|---|
| `duplicateMovieClip(target:Object, newName:String, depth:Number)` | Copies a clip |
| `removeMovieClip(target:Object)` | Removes a clip made by a script |
| `startDrag(target:Object, [lockCenter:Boolean], [left:Number, top:Number, right:Number, bottom:Number])` | Makes a clip follow the mouse |
| `stopDrag()` | Ends that |
| `getProperty(target:Object, property:Object):Object` | Reads a property such as `_x` |
| `setProperty(target:Object, property:Object, value:Object)` | Sets one |
| `targetPath(target:Object):String` | A clip's path with dots, `"_level0.car"` |
| `updateAfterEvent()` | In a mouse, key or interval handler: draws at once, not at the next frame |

```as
setProperty(this, _alpha, 50);
trace(getProperty(this, _alpha));
trace(targetPath(this));
```

```text?output
50
_level0
```

## Loading and the browser

| Function | Does |
|---|---|
| `getURL(url:String, [window:String], [method:String])` | Opens a page in the browser |
| `loadMovie(url:String, target:Object, [method:String])` | Loads a movie or picture into a clip, replacing what is in it |
| `loadMovieNum(url:String, level:Number, [method:String])` | Loads one into a level |
| `unloadMovie(target:Object)`, `unloadMovieNum(level:Number)` | Takes it out again |
| `loadVariables(url:String, target:Object, [method:String])` | Loads `name=value` pairs into a clip's variables |
| `loadVariablesNum(url:String, level:Number, [method:String])` | The same into a level |
| `fscommand(command:String, parameters:Object)` | Tells the program the player is in |

`window` is a frame's or window's name, or `"_self"`, `"_blank"`, `"_parent"`, `"_top"`. `method`
is `"GET"` or `"POST"`, which sends the timeline's variables along; without it nothing is sent.

Loading takes time: the function returns at once, before anything has arrived. To know when it is
done use [MovieClipLoader or LoadVars](loading.md).

In a stand-alone player `fscommand()` knows `"quit"`, `"fullscreen"`, `"allowscale"`, `"showmenu"`,
`"trapallkeys"` and `"exec"`. In a browser it calls a script function in the page. A link of the
form `asfunction:name,value` in a text field calls a function of the movie.

## Time

| Function | Does |
|---|---|
| `getTimer():Number` | Milliseconds since the movie started |
| `setInterval(function:Function, milliseconds:Number, [arguments...]):Number` | Calls a function again and again; gives a number to stop it by |
| `setInterval(object:Object, method:String, milliseconds:Number, [arguments...]):Number` | The same for a method, with the right `this` |
| `clearInterval(id:Number)` | Stops it |
| `setTimeout(function:Function, milliseconds:Number, [arguments...]):Number` | Calls a function once, later (player 8) |
| `clearTimeout(id:Number)` | Cancels that |

```as
var count = 0;
var id = setInterval(tick, 50, "tick");
function tick(word) {
  trace(word);
  if (++count == 2) clearInterval(id);
}

var clock = {
  name: "clock",
  ring: function() {
    trace(this.name + " rings");
    clearInterval(this.id);
  }
};
clock.id = setInterval(clock, "ring", 200);
```

```text?output
tick
tick
clock rings
```

Keep the number and clear it. An interval goes on after its clip is gone, and setting a second one
in the same variable leaves the first running with no way to stop it. The function is called at
the nearest chance, not to the millisecond.

## Numbers and text

| Function | Gives |
|---|---|
| `Number(x)`, `String(x)`, `Boolean(x)` | `x` converted to that type |
| `parseInt(text:String, [radix:Number]):Number` | The whole number at the start of a text, or `NaN` |
| `parseFloat(text:String):Number` | The number at the start of a text, or `NaN` |
| `isNaN(x:Object):Boolean` | Whether `x` isn't a number |
| `isFinite(x:Object):Boolean` | Whether `x` is a number and not infinite |
| `escape(text:String):String` | The text with all but letters and digits as `%` codes, for addresses |
| `unescape(text:String):String` | The reverse; a `+` becomes a space |

```as
trace(parseInt("12px") + " " + parseInt("0x1F") + " " + parseInt("ff", 16));
trace(parseInt("010") + " " + parseInt("010", 10));
trace(parseFloat("3.5em"));
trace(escape("a b&c=1"));
trace(unescape("a%20b+c"));
```

```text?output
12 31 255
8 10
3.5
a%20b%26c%3D1
a b c
```

A leading zero means base 8. Give the radix 10 for numbers that people typed.

`String(x)` isn't quite `x.toString()`: it works for `undefined` and `null` too.

## Other functions

| Function | Does |
|---|---|
| `trace(value:Object)` | Writes to the Output panel in Test Movie |
| `eval(name:Object):Object` | The variable or clip with that name or path |
| `getVersion():String` | The player's version, `"WIN 11,5,502,146"` |

`eval()` can only look something up; it doesn't run code. `this["ball" + i]` does the same for the
names on a timeline.

`trace()` calls can be left out of the published movie with a check box in Publish Settings.

## Global properties

| Property | Is |
|---|---|
| `_root` | The main timeline (of the loaded movie, if [`_lockroot`](movieclip.md#properties) is set) |
| `_level0`, `_level1`... | The main timeline in each level |
| `_parent` | The clip that contains this one |
| `_global` | An object whose properties are visible from everywhere |
| `newline` | A line break, `"\n"` |
| `NaN`, `Infinity` | Not a number; more than any number |
| `$version` | The same as `getVersion()` |
| `_accProps` | What screen readers are told; see [Accessibility](system.md#accessibility) |
| `_quality` | `"LOW"`, `"MEDIUM"`, `"HIGH"` or `"BEST"`: how edges are smoothed, in the whole movie |
| `_highquality` | The same as a number: 0 low, 1 high, 2 best |
| `_focusrect` | Whether a yellow box shows which object the Tab key has reached; `true` at first |
| `_soundbuftime` | Seconds of streaming sound to load before playing; 5 at first |

## Older functions

From players before version 5. They still work; the right-hand column has the present way.

| Function | Instead |
|---|---|
| `int(x:Object):Number` | `Math.floor()`, `Math.round()`; this one cuts off the fraction |
| `random(n:Number):Number` | `Math.floor(Math.random() * n)`: 0 to `n - 1` |
| `chr(code:Number):String` | `String.fromCharCode()` |
| `ord(text:String):Number` | `text.charCodeAt(0)` |
| `length(text:Object):Number` | `text.length` |
| `substring(text:String, index:Number, count:Number):String` | `text.substr()`; here the first character is 1 |
| `mbchr(code:Number)`, `mbord(text:String)`, `mblength(text:String)`, `mbsubstring(text:String, index:Number, count:Number)` | The same four for texts with multi-byte characters |
| `toggleHighQuality()` | `_quality` |
| `print(target:Object, boundingBox:String)`, `printNum(level:Number, boundingBox:String)` | [`PrintJob`](files.md#printjob) |
| `printAsBitmap(target:Object, boundingBox:String)`, `printAsBitmapNum(level:Number, boundingBox:String)` | `PrintJob` with `printAsBitmap` |

```as
trace(int(-3.9) + " " + Math.floor(-3.9));
trace(substring("hello", 2, 3) + " " + "hello".substr(1, 3));
trace(chr(65) + ord("A"));
```

```text?output
-3 -4
ell ell
A65
```
