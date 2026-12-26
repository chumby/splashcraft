# Listeners

`Key`, `Mouse`, `Stage`, `Selection`, `System.IME`, every `TextField`, `MovieClipLoader` and
`FileReference` report what happens to any number of *listeners*. A listener is an ordinary object
with functions named after the events:

```as
var listener = new Object();
listener.onKeyDown = function() {
  trace("Key " + Key.getCode());
};
Key.addListener(listener);
trace(Key.removeListener(listener));
trace(Key.removeListener(listener));
```

```text?output
true
false
```

| Method | Does |
|---|---|
| `addListener(listener:Object)` | From now on, calls the listener's functions |
| `removeListener(listener:Object):Boolean` | Ends that; `false` if it wasn't one |

In such a function `this` is the listener. Adding the same one twice has no effect. A clip or a
class's object can be a listener too. Remove it when it is no longer needed: it stays on the list,
even after its clip has gone.

## AsBroadcaster

Gives an object of your own the same abilities (from player 6):

```as
var game = new Object();
AsBroadcaster.initialize(game);

var board = {
  onScore: function(points) {
    trace("Score: " + points);
  }
};
game.addListener(board);
game.broadcastMessage("onScore", 50);
```

```text?output
Score: 50
```

| Member | Is |
|---|---|
| `AsBroadcaster.initialize(object:Object)` | Adds the members below to an object (static) |
| `addListener(listener:Object):Boolean` | |
| `removeListener(listener:Object):Boolean` | |
| `broadcastMessage(event:String, [argument...])` | Calls the function of this name in each listener that has it |
| `_listeners:Array` | The listeners |
