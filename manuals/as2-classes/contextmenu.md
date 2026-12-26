# Context menus

The menu on the right mouse button (Control-click with a one-button mouse). It can get up to 15
items of your own, and lose most of the player's.

```as
var menu:ContextMenu = new ContextMenu();
menu.hideBuiltInItems();
menu.customItems.push(new ContextMenuItem("Start again", function(target, item) {
  gotoAndPlay(1);
}));
this.menu = menu;
trace(this.menu.customItems[0].caption);
```

```text?output
Start again
```

Assign it to the `menu` of a clip, button or text field; `_root.menu` is the one for the whole
movie. The innermost one under the mouse is used.

## ContextMenu

| Member | Is |
|---|---|
| `new ContextMenu([callback:Function])` | The function becomes `onSelect` |
| `customItems:Array` | Your items, in order |
| `builtInItems:Object` | Which of the player's items show: `forward_back`, `loop`, `play`, `print`, `quality`, `rewind`, `save`, `zoom`, each `true` or `false` |
| `hideBuiltInItems()` | Sets all of these to `false`. Settings and About remain |
| `copy():ContextMenu` | A copy |
| `onSelect(target:Object, menu:ContextMenu)` | Called when the menu is about to open: the place to change items |

## ContextMenuItem

| Member | Is |
|---|---|
| `new ContextMenuItem(caption:String, callback:Function, [separatorBefore:Boolean], [enabled:Boolean], [visible:Boolean])` | |
| `caption:String` | The text, one line of up to 100 characters |
| `enabled:Boolean` | Whether it can be chosen; `true` at first |
| `visible:Boolean` | Whether it shows; `true` at first |
| `separatorBefore:Boolean` | Whether there is a line above it; `false` at first |
| `copy():ContextMenuItem` | A copy |
| `onSelect(target:Object, item:ContextMenuItem)` | Called when it is chosen; `target` is what was clicked |

Some captions aren't shown, among them those equal to the player's own items and to common editing
commands such as Copy, Paste and Delete.
