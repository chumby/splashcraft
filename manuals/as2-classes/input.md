# Key, Mouse and Selection

All members of these are static.

## Key

The keyboard. It is asked during `onEnterFrame`, for keys that are held down, or listened to:

```as
var ship:MovieClip = createEmptyMovieClip("ship", 1);
ship.onEnterFrame = function() {
  if (Key.isDown(Key.LEFT)) this._x -= 5;
  if (Key.isDown(Key.RIGHT)) this._x += 5;
};

var keys = new Object();
keys.onKeyDown = function() {
  if (Key.getCode() == Key.SPACE) trace("fire");
};
Key.addListener(keys);
```

| Member | Is |
|---|---|
| `Key.isDown(code:Number):Boolean` | Whether a key is held down |
| `Key.isToggled(code:Number):Boolean` | Whether Caps Lock (20) or Num Lock (144) is on |
| `Key.getCode():Number` | The code of the last key pressed |
| `Key.getAscii():Number` | The code of the character it typed, 0 if none |
| `Key.isAccessible():Boolean` | Whether the security rules allow this movie to know |
| `Key.addListener(listener:Object)`, `Key.removeListener(listener:Object):Boolean` | [Listeners](listeners.md) with `onKeyDown` and `onKeyUp` |

A *key* and a *character* are two things: `a` and `A` are the same key, 65. The codes of letters
are those of their capitals; digits are 48 to 57, on the number pad 96 to 105; F1 to F12 are 112 to
123.

| Constant | Code | Constant | Code |
|---|---|---|---|
| `Key.BACKSPACE` | 8 | `Key.PGDN` | 34 |
| `Key.TAB` | 9 | `Key.END` | 35 |
| `Key.ENTER` | 13 | `Key.HOME` | 36 |
| `Key.SHIFT` | 16 | `Key.LEFT` | 37 |
| `Key.CONTROL` | 17 | `Key.UP` | 38 |
| `Key.ALT` | 18 | `Key.RIGHT` | 39 |
| `Key.CAPSLOCK` | 20 | `Key.DOWN` | 40 |
| `Key.ESCAPE` | 27 | `Key.INSERT` | 45 |
| `Key.SPACE` | 32 | `Key.DELETEKEY` | 46 |
| `Key.PGUP` | 33 | | |

In a browser the movie gets no keys until it has been clicked. In Test Movie some keys belong to
the authoring tool's shortcuts; Control > Disable Keyboard Shortcuts gives them to the movie.

## Mouse

| Member | Is |
|---|---|
| `Mouse.hide():Number`, `Mouse.show():Number` | Hides, shows the pointer; gives 1 if it was showing, else 0 |
| `Mouse.addListener(listener:Object)`, `Mouse.removeListener(listener:Object):Boolean` | [Listeners](listeners.md) with `onMouseDown`, `onMouseUp`, `onMouseMove` and `onMouseWheel` |

The place of the pointer is in any clip's `_xmouse` and `_ymouse`. A pointer of your own:

```as
var arrow:MovieClip = createEmptyMovieClip("arrow", 1000);
Mouse.hide();
arrow.onMouseMove = function() {
  this._x = _root._xmouse;
  this._y = _root._ymouse;
  updateAfterEvent();
};
```

`onMouseWheel(delta:Number, target:Object)` gets the number of lines to scroll, positive for up,
and the clip under the pointer.

## Selection

The keyboard focus, and the selection in the text field that has it.

| Member | Is |
|---|---|
| `Selection.getFocus():String` | The path of what has the focus, or `null` |
| `Selection.setFocus(target:Object):Boolean` | Gives it the focus; `null` takes it from all |
| `Selection.setSelection(begin:Number, end:Number)` | Selects from `begin` up to `end` |
| `Selection.getBeginIndex():Number`, `Selection.getEndIndex():Number` | Where the selection begins and ends; -1 without one |
| `Selection.getCaretIndex():Number` | Where the cursor blinks, or -1 |
| `Selection.addListener(listener:Object)`, `Selection.removeListener(listener:Object):Boolean` | [Listeners](listeners.md) with `onSetFocus(old, new)` |

```as
var t:TextField = createTextField("t", 1, 0, 0, 100, 20);
t.type = "input";
t.text = "abcdef";
Selection.setFocus(t);
trace(Selection.getFocus());
Selection.setSelection(1, 3);
t.replaceSel("X");
trace(t.text);
```

```text?output
_level0.t
aXdef
```

`setFocus()` needs a text field, a button, or a clip that has button handlers or `focusEnabled`.
A click on a button takes the focus from the text field, and its selection with it, so remember the
selection beforehand if a button is to use it.
