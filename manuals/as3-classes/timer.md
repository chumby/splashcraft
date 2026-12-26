# Timer

`flash.utils.Timer` sends an event at regular times.

```as3
import flash.utils.Timer;
import flash.events.TimerEvent;

var clock:Timer = new Timer(50, 2);
clock.addEventListener(TimerEvent.TIMER, function(e:TimerEvent):void {
  trace("tick", clock.currentCount);
});
clock.addEventListener(TimerEvent.TIMER_COMPLETE, function(e:TimerEvent):void {
  trace("done", clock.running);
});
clock.start();
```

```text?output
tick 1
tick 2
done false
```

| Member | Is |
|---|---|
| `new Timer(delay:Number, repeatCount:int = 0)` | Milliseconds between events; how many of them, 0 for no end |
| `start():void` | Starts it; it doesn't run by itself |
| `stop():void` | Stops it; `start()` goes on with the count |
| `reset():void` | Stops it and sets the count to 0 |
| `running:Boolean` | Whether it runs (read only) |
| `currentCount:int` | How many events there have been (read only) |
| `delay:Number`, `repeatCount:int` | Can be changed while it runs |

| Event | |
|---|---|
| `TimerEvent.TIMER` | Each time |
| `TimerEvent.TIMER_COMPLETE` | After the last, if `repeatCount` isn't 0 |

- The times are not exact. The player can only act between frames and scripts, and doesn't catch
  up; to measure time use `getTimer()`.
- A delay under 20 milliseconds is of little use.
- For movement, `Event.ENTER_FRAME` fits better: once for each frame drawn.
- In the handler, `event.updateAfterEvent()` draws at once instead of at the next frame.
- A running timer goes on after the clip that made it is gone. Stop it in a handler for
  `Event.REMOVED_FROM_STAGE`.
