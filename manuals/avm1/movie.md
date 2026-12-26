# The Movie

Many actions are from the time before methods. The compiler still uses them for the functions of the same
kind, such as `play()`; `clip.play()` is a call of a method.

They work on the *target*: the clip the script is on, until `SetTarget` changes it.

## The timeline

| Action | Does |
|---|---|
| `Play`, `Stop` | `play()`, `stop()` |
| `NextFrame`, `PrevFrame` | One frame on, one back, and stops |
| `GotoFrame 4` | Goes to a frame and stops there. Frames are counted from 0: this is frame 5 |
| `GotoLabel "menu"` | Goes to a label and stops there |
| `GotoFrame2 play`, `GotoFrame2 stop` | `frame →` A number, here counted from 1, or a label. `bias=` is added to the number, for scenes |
| `Call` | `frame →` Runs the script of another frame: `call()` |

`gotoAndPlay(3)` is therefore `GotoFrame 2` and `Play`.

```avm1
.swf version=8 frames=3 rate=12 width=100 height=100
.doaction frame=1
  GotoFrame 2
.end
.doaction frame=2
  Push "left out"
  Trace
.end
.doaction frame=3
  Push "_currentframe"
  GetVariable
  Trace
.end
```

```text?output
3
```

| Action | Does |
|---|---|
| `WaitForFrame 9 skip=2` | If that frame isn't loaded yet, leaves out the next 2 *actions* |
| `WaitForFrame2 skip=2` | `frame →` The same |

## Another clip

| Action | Does |
|---|---|
| `SetTarget "clip"` | Makes another clip the target; `""` goes back |
| `SetTarget2` | `clip →` The same with a value |
| `TargetPath` | `clip → path` |

This is `tellTarget`:

```avm1?part
  SetTarget "ball"
  Play
  SetTarget ""
```

## Properties by number

| Action | Does |
|---|---|
| `GetProperty` | `clip, number → value` |
| `SetProperty` | `clip, number, value →` |

`clip` is a path, `""` for the target itself.

| Number | Property | Number | Property |
|---|---|---|---|
| 0 | `_x` | 11 | `_target` |
| 1 | `_y` | 12 | `_framesloaded` |
| 2 | `_xscale` | 13 | `_name` |
| 3 | `_yscale` | 14 | `_droptarget` |
| 4 | `_currentframe` | 15 | `_url` |
| 5 | `_totalframes` | 16 | `_highquality` |
| 6 | `_alpha` | 17 | `_focusrect` |
| 7 | `_visible` | 18 | `_soundbuftime` |
| 8 | `_width` | 19 | `_quality` |
| 9 | `_height` | 20 | `_xmouse` |
| 10 | `_rotation` | 21 | `_ymouse` |

```avm1
  Push "", 6, 40
  SetProperty
  Push "", 6
  GetProperty
  Trace
```

```text?output
39.84375
```

The result isn't exactly 40 because the player keeps `_alpha` in steps of 1/256.

## Clips

| Action | Does |
|---|---|
| `CloneSprite` | `clip, name, depth →` `duplicateMovieClip()`. The depth is 16384 more than in ActionScript, whose depth 0 is 16384 here |
| `RemoveSprite` | `clip →` `removeMovieClip()` |
| `StartDrag` | `left, top, right, bottom, 1, center, clip →`, or without limits `0, center, clip →`. `center` is 1 to hold the clip by its middle |
| `EndDrag` | `stopDrag()` |

## Loading

`GetURL "a.html", "_blank"` opens an address in a window. `GetURL2` takes both from the stack, `address,
window →`, and its number says what is meant:

| Bits | Mean |
|---|---|
| 1 or 2 | Sends the variables of the clip along, with GET or with POST |
| 64 | The second value is a clip to load into: `loadMovie()` |
| 128 | Loads variables; with 64 into that clip: `loadVariables()` |

So `loadVariables("a.txt", "clip", "GET")` is `GetURL2 193`. An address that begins with `FSCommand:` is a command
to the program the movie is in, with the window as its argument: that is `fscommand()`.

## The rest

| Action | Does |
|---|---|
| `StopSounds` | `stopAllSounds()` |
| `ToggleQuality` | Changes between high and low quality |
| `FSCommand2` | `..., count → result` Commands to a phone; only in players for these |
| `StrictMode` | Has no effect |

## Events

In a listing a button's script has a number for its events, `.button id=3 condition=0x0008`:

| Bit | Event |
|---|---|
| 0x0001 | `rollOver` |
| 0x0002 | `rollOut` |
| 0x0004 | `press` |
| 0x0008 | `release` |
| 0x0010 | `dragOut` |
| 0x0020 | `dragOver` |
| 0x0040 | `releaseOutside` |
| from 0x0200 | `keyPress`: the number of the key, times 512 |
