# Moving by Script

`fl.transitions` moves things with a few lines of script. These classes don't belong to the player:
they are compiled into the movie. So they need an `import` everywhere, in frame scripts too.

SplashCraft doesn't come with them. If you have the legacy program, add the folder of its
ActionScript 3.0 classes to the source path in the ActionScript settings of the document.

## Tween

Changes one number of an object over time.

```as3?loose&transitions
import fl.transitions.*;
import fl.transitions.easing.*;

var move:Tween = new Tween(ball_mc, "x", Strong.easeOut, 0, 300, 2, true);
move.addEventListener(TweenEvent.MOTION_FINISH, back);

function back(e:TweenEvent):void {
    move.yoyo();
}
```

`new Tween(obj:Object, prop:String, func:Function, begin:Number, finish:Number, duration:Number,
useSeconds:Boolean = false)` starts at once. `duration` is in frames, or in seconds with
`useSeconds`. `func` is one of the easing functions below; `null` moves evenly.

**Keep the tween in a variable that stays**, one of the timeline or the class. One that is only in a
function's `var` can be cleared away by the player before it is finished, and stops halfway.

| Member | Does |
|---|---|
| `start():void` | Plays from the beginning |
| `stop():void`, `resume():void` | Stops; goes on from there |
| `rewind(t:Number = 0):void`, `fforward():void` | Goes to the beginning, or to the time `t`; to the end |
| `nextFrame():void`, `prevFrame():void` | One step on or back |
| `yoyo():void` | Plays back to the beginning |
| `continueTo(finish:Number, duration:Number):void` | Goes on from here to another value |
| `isPlaying:Boolean`, `looping:Boolean` | Whether it runs; whether it begins again at the end |
| `obj:Object`, `prop:String`, `func:Function` | As given |
| `begin:Number`, `finish:Number`, `change:Number` | The values; `change` is their difference |
| `duration:Number`, `useSeconds:Boolean`, `FPS:Number` | The length; `FPS` other than `NaN` makes steps of its own |
| `time:Number`, `position:Number` | Where it is, in time and as value. Setting `time` moves the object |
| `getPosition(t:Number = NaN):Number`, `setPosition(p:Number):void` | The value at a time; sets the object |
| `prevTime:Number`, `prevPos:Number` | Those of the step before |

```as3?transitions
import fl.transitions.*;
import fl.transitions.easing.*;

var box:Sprite = new Sprite();
var slide:Tween = new Tween(box, "x", None.easeNone, 0, 10, 5);
slide.stop();
slide.time = 2;
trace(box.x, slide.getPosition(5));
slide.fforward();
trace(box.x, slide.time);
```

```text?output
4 10
10 5
```

A `TweenEvent` has `time:Number` and `position:Number`:

| Constant | When |
|---|---|
| `TweenEvent.MOTION_START`, `MOTION_STOP`, `MOTION_RESUME` | It starts, stops, goes on |
| `TweenEvent.MOTION_CHANGE` | Each step |
| `TweenEvent.MOTION_FINISH` | The end, after a `MOTION_STOP` |
| `TweenEvent.MOTION_LOOP` | It begins again |

## Easing

The classes of `fl.transitions.easing` have static functions `(t, b, c, d)`: the time, the first
value, the change and the length. They give the value at `t`.

| Class | Moves |
|---|---|
| `None` | Evenly; it also has `easeNone` |
| `Regular` | Gently faster or slower |
| `Strong` | The same, much more so |
| `Back` | A little beyond the end and back; a fifth argument, 1.70158, says how far |
| `Bounce` | As a ball that hits the ground |
| `Elastic` | As on a spring; the fifth and sixth arguments are its height and period |

Each has `easeIn` (slow at the beginning), `easeOut` (slow at the end) and `easeInOut`.

```as3?transitions
import fl.transitions.easing.*;

trace(Regular.easeIn(1, 0, 10, 4), Regular.easeOut(1, 0, 10, 4), Regular.easeInOut(1, 0, 10, 4));
```

```text?output
0.625 4.375 1.25
```

A function of your own does as well.

## Transitions

A transition lets a whole clip appear or go away.

```as3?loose&transitions
import fl.transitions.*;
import fl.transitions.easing.*;

TransitionManager.start(picture_mc, {type: Iris, direction: Transition.IN, duration: 2,
    easing: Strong.easeOut, startPoint: 5, shape: Iris.CIRCLE});
```

`TransitionManager.start(content:MovieClip, transParams:Object):Transition` takes these for all kinds:
`type`, the class; `direction`, `Transition.IN` (0) or `Transition.OUT` (1); `duration` in seconds; `easing`.

| Class | Does | Takes besides |
|---|---|---|
| `Blinds` | Strips open | `numStrips`; `dimension`: 0 upright, 1 lying |
| `Fade` | Transparent to solid | |
| `Fly` | Comes in from a side | `startPoint` |
| `Iris` | A hole opens | `startPoint`; `shape`: `Iris.SQUARE` or `Iris.CIRCLE` |
| `Photo` | A flash of light | |
| `PixelDissolve` | Small squares appear | `xSections`, `ySections` |
| `Rotate` | Turns | `degrees`; `ccw`: `true` for the other way round |
| `Squeeze` | Grows in one direction | `dimension`: 0 across, 1 up |
| `Wipe` | Is uncovered from a side | `startPoint` |
| `Zoom` | Grows | |

`startPoint` is one of nine places: 1 to 3 at the top from left to right, 4 to 6 in the middle, 7 to 9
at the bottom.

The clip's `TransitionManager`, a transition's `manager`, has `startTransition(transParams:Object):Transition`,
`removeAllTransitions():void`, `content:MovieClip` and `numTransitions:Number`, and sends events with the names
`"allTransitionsInDone"` and `"allTransitionsOutDone"`. A `Transition` has `progress:Number`, from 0 to 1,
`start()`, `stop()`, `duration`, `direction` and `easing`, and sends `"transitionInDone"`,
`"transitionOutDone"` and `"transitionProgress"`.
