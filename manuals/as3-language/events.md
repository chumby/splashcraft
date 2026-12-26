# Events

ActionScript 3.0 has no `on (...)`, no `onClipEvent (...)`, and no handler methods such as
`onPress`. Everything that happens is an *event*, for which any number of functions can listen.
Events aren't part of the grammar; they are classes in `flash.events`. But hardly a script does
without them.

## Listening

```as3
var button:Sprite = new Sprite();
addChild(button);

button.addEventListener(MouseEvent.CLICK, clicked);

function clicked(event:MouseEvent):void {
  trace("clicked", event.target == button);
}

button.dispatchEvent(new MouseEvent(MouseEvent.CLICK));
```

```text?output
clicked true
```

`addEventListener()` takes the event's type, which is a text, and the function to call. Use the
constants (`MouseEvent.CLICK`, not `"click"`): the compiler finds a misspelt constant, while
nothing finds a misspelt text.

The function gets one argument, an object that describes the event. It must take it, and its type
must fit:

```as3
function tick():void {}
addEventListener("test", tick);
dispatchEvent(new Event("test"));
```

```text?output
ArgumentError: Error #1063: Argument count mismatch on manual_fla::MainTimeline/tick(). Expected 0, got 1.
	at flash.events::EventDispatcher/dispatchEventFunction()
	at flash.events::EventDispatcher/dispatchEvent()
	at manual_fla::MainTimeline/frame1()
```

To call the same function yourself too, give the parameter a default: `event:Event = null`.

## Removing a listener

`removeEventListener()` with the same type and the same function. A function expression written on
the spot can't be removed, as there is no second way to name it, so use named functions for all
but the simplest cases.

```as3
var count:int = 0;
addEventListener(Event.ENTER_FRAME, step);

function step(e:Event):void {
  count++;
  trace("frame", count);
  if (count == 3) removeEventListener(Event.ENTER_FRAME, step);
}
```

```text?output
frame 1
frame 2
frame 3
```

An object taken off the stage goes on getting `ENTER_FRAME`, and its listeners go on running.
Remove them, or listen to `Event.REMOVED_FROM_STAGE` and do it there.

The method's further parameters:

| Parameter | Default | Means |
|---|---|---|
| `useCapture` | `false` | Listen on the way in; see below |
| `priority` | `0` | Listeners with a higher number are called first |
| `useWeakReference` | `false` | The listener doesn't keep its object alive |

Adding the same listener twice has no effect. Those of equal priority are called in the order they
were added.

## The way an event takes

An event for an object on the stage travels in three phases:

1. **Capture**: from the stage down through the containers. Only listeners added with
   `useCapture` hear it.
2. **Target**: at the object itself.
3. **Bubbling**: back up through the containers, for the kinds of events that bubble (mouse and
   keyboard events do).

```as3
var box:Sprite = new Sprite();
var dot:Sprite = new Sprite();
addChild(box);
box.addChild(dot);

function report(e:Event):void {
  trace(e.eventPhase, e.target == dot, e.currentTarget == box);
}
box.addEventListener("ping", report, true);
box.addEventListener("ping", report);
dot.addEventListener("ping", report);

dot.dispatchEvent(new Event("ping", true));
```

```text?output
1 true true
2 true false
3 true true
```

`event.target` is where it happened, `event.currentTarget` the object whose listener is running.
One listener on a container can thus serve everything inside it. `stopPropagation()` keeps the
event from the next object, `stopImmediatePropagation()` from this object's other listeners too.

## Which object dispatches what

| Event | From |
|---|---|
| `MouseEvent.CLICK`, `MOUSE_DOWN`, `MOUSE_OVER`, `ROLL_OVER`... | `Sprite`, `MovieClip`, `SimpleButton`, `TextField`, `stage` |
| `KeyboardEvent.KEY_DOWN`, `KEY_UP` | The object with the focus; `stage` hears them all |
| `Event.ENTER_FRAME` | Every display object, each frame |
| `Event.ADDED_TO_STAGE`, `REMOVED_FROM_STAGE` | Every display object |
| `Event.RESIZE`, `MouseEvent.MOUSE_LEAVE` | `stage` |
| `TimerEvent.TIMER`, `TIMER_COMPLETE` | `Timer` |
| `Event.COMPLETE`, `ProgressEvent.PROGRESS`, `IOErrorEvent.IO_ERROR` | `URLLoader`; `Loader`'s `contentLoaderInfo` |
| `Event.SOUND_COMPLETE` | `SoundChannel` |
| `Event.CHANGE`, `TextEvent.LINK` | `TextField` |

To drag something out of its own bounds, listen for the start on the object and for the movement
and the end on `stage`.

## Timers

```as3
var timer:Timer = new Timer(100, 2);
timer.addEventListener(TimerEvent.TIMER, tick);
timer.addEventListener(TimerEvent.TIMER_COMPLETE, finished);
timer.start();

function tick(e:TimerEvent):void {
  trace("tick", timer.currentCount);
}
function finished(e:TimerEvent):void {
  trace("finished");
}
```

```text?output
tick 1
tick 2
finished
```

## Events of your own

A class that extends `EventDispatcher` (all display objects do) can dispatch events. A type of
event is a class that extends `Event`:

```as3?file=ScoreEvent.as
package {
  import flash.events.Event;

  public class ScoreEvent extends Event {
    public static const CHANGED:String = "scoreChanged";

    public var score:int;

    public function ScoreEvent(type:String, score:int) {
      super(type);
      this.score = score;
    }

    override public function clone():Event {
      return new ScoreEvent(type, score);
    }
  }
}
```

```as3?file=Score.as
package {
  import flash.events.EventDispatcher;

  public class Score extends EventDispatcher {
    private var total:int = 0;

    public function add(points:int):void {
      total += points;
      dispatchEvent(new ScoreEvent(ScoreEvent.CHANGED, total));
    }
  }
}
```

```as3
var score:Score = new Score();
score.addEventListener(ScoreEvent.CHANGED, function(e:ScoreEvent):void {
  trace("now " + e.score);
});
score.add(10);
score.add(5);
```

```text?output
now 10
now 15
```

Override `clone()`: the player uses it when a listener dispatches the same event again.
