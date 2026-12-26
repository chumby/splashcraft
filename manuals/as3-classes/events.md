# Events

Nearly everything that happens in a movie is told to scripts as an event: a click, a key, a new
frame, a file that has arrived. An object sends the event; functions that were added to it as
*listeners* are called with an object of the class `Event`, or of a class made from it.

```as3
import flash.display.Sprite;
import flash.events.Event;

var box:Sprite = new Sprite();
box.addEventListener(Event.ADDED_TO_STAGE, onAdded);
addChild(box);

function onAdded(event:Event):void {
  trace(event.type, event.target == box);
}
```

```text?output
addedToStage true
```

The events themselves are listed in [Kinds of Event](event-types.md).

## EventDispatcher

`flash.events.EventDispatcher` is the class of everything that sends events: all display objects,
loaders, sounds, timers, connections.

| Member | Is |
|---|---|
| `new EventDispatcher(target:IEventDispatcher = null)` | `target` is what the events name as their target, if not this object |
| `addEventListener(type:String, listener:Function, useCapture:Boolean = false, priority:int = 0, useWeakReference:Boolean = false):void` | Has `listener` called for each event of this type |
| `removeEventListener(type:String, listener:Function, useCapture:Boolean = false):void` | Ends that. The function and `useCapture` must be those it was added with |
| `dispatchEvent(event:Event):Boolean` | Sends an event; `false` if a listener called `preventDefault()` |
| `hasEventListener(type:String):Boolean` | Whether this object has a listener for the type |
| `willTrigger(type:String):Boolean` | The same, counting the objects this one is in |

- The listener takes one argument, the event, and gives nothing back. It is called with `this` as
  it was where the function was written, so a method can be used as it is.
- Adding the same listener twice does nothing.
- Listeners with a higher `priority` are called first, the rest in the order they were added.
- An object with a listener is kept in memory by the object that sends the events, unless
  `useWeakReference` is `true`. Don't use that with a function that has no other holder, such as one
  written inside the call: it may be gone at any time.
- A function written inside the call can't be removed later, but inside it `arguments.callee` is
  the function itself.
- An error in one listener doesn't keep the others from being called.

```as3
import flash.events.EventDispatcher;
import flash.events.Event;

var sender:EventDispatcher = new EventDispatcher();
sender.addEventListener("saved", function(e:Event):void { trace("later"); });
sender.addEventListener("saved", function(e:Event):void { trace("first"); }, false, 10);
sender.addEventListener("saved", once);

function once(e:Event):void {
  trace("once");
  sender.removeEventListener("saved", once);
}

sender.dispatchEvent(new Event("saved"));
sender.dispatchEvent(new Event("saved"));
trace(sender.hasEventListener("saved"), sender.hasEventListener("lost"));
```

```text?output
first
later
once
first
later
true false
```

## IEventDispatcher

The interface with these five methods. A class that already extends another one can implement it by
holding an `EventDispatcher` and passing the calls on.

```as3?file=Store.as
package {
  import flash.events.*;

  public class Store implements IEventDispatcher {
    private var sender:EventDispatcher;

    public function Store() {
      sender = new EventDispatcher(this);
    }
    public function save():void {
      dispatchEvent(new Event(Event.COMPLETE));
    }
    public function addEventListener(type:String, listener:Function, useCapture:Boolean = false,
        priority:int = 0, useWeakReference:Boolean = false):void {
      sender.addEventListener(type, listener, useCapture, priority, useWeakReference);
    }
    public function removeEventListener(type:String, listener:Function,
        useCapture:Boolean = false):void {
      sender.removeEventListener(type, listener, useCapture);
    }
    public function dispatchEvent(event:Event):Boolean {
      return sender.dispatchEvent(event);
    }
    public function hasEventListener(type:String):Boolean {
      return sender.hasEventListener(type);
    }
    public function willTrigger(type:String):Boolean {
      return sender.willTrigger(type);
    }
  }
}
```

```as3
import flash.events.Event;

var store:Store = new Store();
store.addEventListener(Event.COMPLETE, function(e:Event):void { trace(e.target is Store); });
store.save();
```

```text?output
true
```

Most of the time extending `EventDispatcher` is enough.

## Event

| Member | Is |
|---|---|
| `new Event(type:String, bubbles:Boolean = false, cancelable:Boolean = false)` | An event to send with `dispatchEvent()` |
| `type:String` | Its name, such as `"click"` (read only) |
| `target:Object` | The object it happened to (read only) |
| `currentTarget:Object` | The object whose listener is being called (read only) |
| `bubbles:Boolean` | Whether it goes on to the objects around the target (read only) |
| `eventPhase:uint` | Where it is on its way: a constant of `EventPhase` (read only) |
| `cancelable:Boolean` | Whether `preventDefault()` does anything (read only) |
| `preventDefault():void` | Keeps the player from doing what it does by itself, such as typing the letter of a `TextEvent.TEXT_INPUT` |
| `isDefaultPrevented():Boolean` | Whether that was called |
| `stopPropagation():void` | Lets no further object have the event; the other listeners of this object still do |
| `stopImmediatePropagation():void` | Not even those |
| `clone():Event` | A copy. An event that is sent again is copied with it |
| `toString():String` | Its class and properties |
| `formatToString(className:String, ...arguments):String` | Makes such a text, from the names of properties |

The names of the player's events are constants: `Event.COMPLETE` is `"complete"`. Use the constants;
the compiler finds a misspelt constant, but not a misspelt text.

## EventPhase

An event sent to a display object travels in three steps, if the object is on the stage or in a
container:

| `eventPhase` | | |
|---|---|---|
| `EventPhase.CAPTURING_PHASE` | 1 | From the stage down to the container of the target. Only listeners added with `useCapture` set to `true` are called |
| `EventPhase.AT_TARGET` | 2 | At the target |
| `EventPhase.BUBBLING_PHASE` | 3 | Back up to the stage, if the event *bubbles* |

So one listener on a container can answer for everything in it: `event.target` is the object
clicked, `event.currentTarget` the container.

```as3
import flash.display.Sprite;
import flash.events.*;

var outer:Sprite = new Sprite();
var inner:Sprite = new Sprite();
outer.name = "outer";
inner.name = "inner";
outer.addChild(inner);

function show(e:Event):void {
  trace(e.eventPhase, e.target.name, e.currentTarget.name);
}
outer.addEventListener("ping", show, true);
outer.addEventListener("ping", show);
inner.addEventListener("ping", show);

inner.dispatchEvent(new Event("ping", true));
trace("--");
inner.dispatchEvent(new Event("ping"));
```

```text?output
1 inner outer
2 inner inner
3 inner outer
--
1 inner outer
2 inner inner
```

Mouse, key, focus and touch events bubble; `ENTER_FRAME` and those of loaders, sounds and timers
don't.

## An event class of your own

To send values along, extend `Event`. Override `clone()`, or an event that is sent on loses them.

```as3?file=ScoreEvent.as
package {
  import flash.events.Event;

  public class ScoreEvent extends Event {
    public static const SCORE:String = "score";
    public var points:int;

    public function ScoreEvent(type:String, points:int, bubbles:Boolean = false,
        cancelable:Boolean = false) {
      super(type, bubbles, cancelable);
      this.points = points;
    }
    override public function clone():Event {
      return new ScoreEvent(type, points, bubbles, cancelable);
    }
    override public function toString():String {
      return formatToString("ScoreEvent", "type", "points");
    }
  }
}
```

```as3
var game:EventDispatcher = new EventDispatcher();
game.addEventListener(ScoreEvent.SCORE, function(e:ScoreEvent):void {
  trace(e.points);
  trace(e);
});
game.dispatchEvent(new ScoreEvent(ScoreEvent.SCORE, 50));
```

```text?output
50
[ScoreEvent type="score" points=50]
```

## Cancelling

`dispatchEvent()` tells the sender whether a listener objected.

```as3
import flash.events.*;

var door:EventDispatcher = new EventDispatcher();
door.addEventListener("closing", function(e:Event):void { e.preventDefault(); });
trace(door.dispatchEvent(new Event("closing", false, true)));
trace(door.dispatchEvent(new Event("closing", false, false)));
```

```text?output
false
true
```

## UncaughtErrorEvents

Player 10.1 and later. `loaderInfo.uncaughtErrorEvents`, and that of a `Loader`, send an
`UncaughtErrorEvent` when a script has an error that no `catch` takes. In the event, `error` is the
object thrown, which need not be an `Error`. `preventDefault()` keeps the message from being shown.
The event goes to the `LoaderInfo` of the movie with the error first, then to the `Loader` that
loaded it, then to the `LoaderInfo` of the movie that `Loader` is in. An `ErrorEvent` that nothing
listens to is sent this way too; it is the `error` then. An error in the listener itself is lost.

```as3
import flash.events.UncaughtErrorEvent;

loaderInfo.uncaughtErrorEvents.addEventListener(UncaughtErrorEvent.UNCAUGHT_ERROR, onError);

function onError(event:UncaughtErrorEvent):void {
  event.preventDefault();
  if (event.error is Error) trace(event.error.message);
}
```
