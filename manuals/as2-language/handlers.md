# Event handlers

The player tells scripts about clicks, keys, frames and loading by calling handlers. There are
three ways to have one: a handler method, a listener, or a script on an instance.

## Handler methods

A function assigned to a certain name on an object is called when the event happens:

```as
this.createEmptyMovieClip("ball_mc", 1);
ball_mc.onEnterFrame = function() {
  this._x += 10;
  if (this._x >= 30) {
    trace("arrived at " + this._x);
    delete this.onEnterFrame;
  }
};
```

```text?output
arrived at 30
```

In the function, `this` is the object that has the handler. Bare names are looked for on the
timeline where the function was written, not on the clip.

To remove a handler, delete it. Give it the function, not its result: `clip.onPress = start;`
and not `start()`.

| Object | Handlers |
|---|---|
| Buttons and movie clips | `onPress` `onRelease` `onReleaseOutside` `onRollOver` `onRollOut` `onDragOver` `onDragOut` |
| Movie clips | `onEnterFrame` `onLoad` `onUnload` `onMouseDown` `onMouseMove` `onMouseUp` `onKeyDown` `onKeyUp` `onData` |
| Buttons, clips and text fields | `onSetFocus` `onKillFocus` |
| Text fields | `onChanged` `onScroller` |
| Loading objects (`LoadVars`, `XML`, `Sound`) | `onLoad`, and others of their own |

A movie clip that has one of the button handlers acts as a button: it shows the hand cursor, and
clips inside it no longer get clicks of their own.

The mouse handlers of the second row are called for a click *anywhere*, not just on the clip.

A class that extends `MovieClip` defines handlers as methods with these names.

## Listeners

Some objects tell any number of listeners. A listener is an object with a method named after the
event:

```as
var watcher:Object = new Object();
watcher.onKeyDown = function() {
  trace("key " + Key.getCode());
};
Key.addListener(watcher);
```

`Key`, `Mouse`, `Stage`, `Selection`, text fields and `MovieClipLoader` work this way.
`AsBroadcaster.initialize(object)` gives an object of your own the same methods:

```as
var bell:Object = new Object();
AsBroadcaster.initialize(bell);

var ear:Object = new Object();
ear.onRing = function(times:Number) {
  trace("rang " + times);
};
bell.addListener(ear);
bell.broadcastMessage("onRing", 2);
```

```text?output
rang 2
```

## Scripts on instances

### on

```as?part
on (event, ...) { statements }
```

On a button, or a movie clip from SWF 6. Several events can be listed.

```as?button
on (press) {
  this._alpha = 50;
}
on (release, releaseOutside) {
  this._alpha = 100;
}
on (keyPress "<Enter>") {
  gotoAndPlay(2);
}
```

| Event | When |
|---|---|
| `press` | The mouse button goes down over it |
| `release` | It goes up over it, after going down there |
| `releaseOutside` | It goes up elsewhere, after going down over it |
| `rollOver`, `rollOut` | The pointer comes over it, or leaves |
| `dragOut`, `dragOver` | The same with the button held down since it was over it |
| `keyPress "key"` | The key is pressed, wherever the pointer is |

A key is a single character, `"a"`, or one of these names: `"<Left>"` `"<Right>"` `"<Up>"`
`"<Down>"` `"<Home>"` `"<End>"` `"<PageUp>"` `"<PageDown>"` `"<Insert>"` `"<Delete>"`
`"<Backspace>"` `"<Enter>"` `"<Tab>"` `"<Escape>"` `"<Space>"`.

In a button's handler, bare names and `this` mean the timeline that holds the button. In a movie
clip's, they mean the clip itself.

### onClipEvent

```as?part
onClipEvent (event) { statements }
```

On a movie clip.

```as?clip
onClipEvent (load) {
  var speed = 3;
}
onClipEvent (enterFrame) {
  this._x += speed;
}
```

| Event | When |
|---|---|
| `load` | The clip first appears |
| `unload` | It has gone, in the first frame without it |
| `enterFrame` | At each frame, whether or not the clip plays |
| `mouseDown`, `mouseUp`, `mouseMove` | The mouse does that, anywhere |
| `keyDown`, `keyUp` | A key does; `Key.getCode()` tells which |
| `data` | Something loaded into the clip with `loadVariables()` or `loadMovie()` has arrived |

Variables declared here are the clip's.

All code on an instance has to be inside a handler:

```as?error&button
trace("loose");
```

```text?output
Statement must appear within on handler
```
