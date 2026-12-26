# Button

An instance of a button symbol. Give it an instance name to use it in a script:

```as?part
start_btn.onRelease = function() {
  gotoAndPlay("game");
};
```

In a handler `this` is the button, but the script around it is the timeline: `gotoAndPlay()` above
moves the timeline, while `this._x` is the button's place.

Buttons can't be made by a script, hold no variables worth relying on, and have no timeline to
control. A [MovieClip](movieclip.md) with an `onRelease` does all a button does and more; it goes
to its frames labelled `_up`, `_over` and `_down` by itself.

## Members

All [display properties](display.md), and these handlers:

| Handler | Is called |
|---|---|
| `onPress()`, `onRelease()` | Pressed on it; and let go on it |
| `onReleaseOutside()` | Pressed on it, let go elsewhere |
| `onRollOver()`, `onRollOut()` | The mouse comes over it, leaves it |
| `onDragOver()`, `onDragOut()` | The same with the button held down |
| `onKeyDown()`, `onKeyUp()` | A key, while it has the focus |
| `onSetFocus(old:Object)`, `onKillFocus(new:Object)` | It gets, loses the keyboard focus |

`enabled = false` switches it off and leaves it in its Up state. The older way, an
[`on (release)`](../as2-language/handlers.md) script on the instance, works beside these; if there
are both, both run.
