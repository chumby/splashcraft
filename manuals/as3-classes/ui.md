# Keyboard, Mouse and Menus

The classes in `flash.ui`. Keys and clicks themselves are [events](event-types.md).

## Keyboard

The numbers of the keys, for `KeyboardEvent.keyCode`. All members are static.

```as3
import flash.display.Sprite;
import flash.events.*;
import flash.ui.Keyboard;

var ship:Sprite = new Sprite();
var held:Object = {};
stage.addEventListener(KeyboardEvent.KEY_DOWN, function(e:KeyboardEvent):void {
  held[e.keyCode] = true;
});
stage.addEventListener(KeyboardEvent.KEY_UP, function(e:KeyboardEvent):void {
  delete held[e.keyCode];
});
addEventListener(Event.ENTER_FRAME, function(e:Event):void {
  if (held[Keyboard.LEFT]) ship.x -= 5;
  if (held[Keyboard.RIGHT]) ship.x += 5;
});
```

There is no function that asks whether a key is held down; remember it, as here.

A *key* and a *character* are two things: `a` and `A` are the same key, 65.

| Constant | Code | Constant | Code |
|---|---|---|---|
| `BACKSPACE` | 8 | `END` | 35 |
| `TAB` | 9 | `HOME` | 36 |
| `ENTER` | 13 | `LEFT` | 37 |
| `COMMAND` (10) | 15 | `UP` | 38 |
| `SHIFT` | 16 | `RIGHT` | 39 |
| `CONTROL` | 17 | `DOWN` | 40 |
| `ALTERNATE` (10) | 18 | `INSERT` | 45 |
| `CAPS_LOCK` | 20 | `DELETE` | 46 |
| `NUMPAD` (10) | 21 | `NUMPAD_0` to `NUMPAD_9` | 96 to 105 |
| `ESCAPE` | 27 | `NUMPAD_MULTIPLY`, `NUMPAD_ADD` | 106, 107 |
| `SPACE` | 32 | `NUMPAD_ENTER`, `NUMPAD_SUBTRACT` | 108, 109 |
| `PAGE_UP` | 33 | `NUMPAD_DECIMAL`, `NUMPAD_DIVIDE` | 110, 111 |
| `PAGE_DOWN` | 34 | `F1` to `F15` | 112 to 126 |

Movies for player 10 and AIR can also use names for the other keys; for older ones write the number:
`A` to `Z` (65 to 90), `NUMBER_0` to `NUMBER_9` (48 to 57), `SEMICOLON` (186), `EQUAL` (187),
`COMMA` (188), `MINUS` (189), `PERIOD` (190), `SLASH` (191), `BACKQUOTE` (192), `LEFTBRACKET` (219),
`BACKSLASH` (220), `RIGHTBRACKET` (221) and `QUOTE` (222).

The buttons of television sets (10.2) have, one after the other from
`0x1000000`: `RED`, `GREEN`, `YELLOW`, `BLUE`, `CHANNEL_UP`, `CHANNEL_DOWN`, `RECORD`, `PLAY`,
`PAUSE`, `STOP`, `FAST_FORWARD`, `REWIND`, `SKIP_FORWARD`, `SKIP_BACKWARD`, `NEXT`, `PREVIOUS`,
`LIVE`, `LAST`, `MENU`, `INFO`, `GUIDE`, `EXIT`, `BACK`, `AUDIO`, `SUBTITLE`, `DVR`, `VOD`,
`INPUT`, `SETUP`, `HELP`, `MASTER_SHELL`, `SEARCH`.

Keys that a Mac's keyboard can have in menus are named `KEYNAME_` and the rest, with the word that
stands on the key, such as `Keyboard.KEYNAME_PAGEUP`, `"PgUp"`; `STRING_` and the same rest is the
character for it. `CharCodeStrings` is an array of these. The names are `F1` to `F35`, and
`BEGIN`, `BREAK`, `CLEARDISPLAY`, `CLEARLINE`, `DELETE`, `DELETECHAR`, `DELETELINE`, `DOWNARROW`,
`END`, `EXECUTE`, `FIND`, `HELP`, `HOME`, `INSERT`, `INSERTCHAR`, `INSERTLINE`, `LEFTARROW`,
`MENU`, `MODESWITCH`, `NEXT`, `PAGEDOWN`, `PAGEUP`, `PAUSE`, `PREV`, `PRINT`, `PRINTSCREEN`,
`REDO`, `RESET`, `RIGHTARROW`, `SCROLLLOCK`, `SELECT`, `STOP`, `SYSREQ`, `SYSTEM`, `UNDO`,
`UPARROW`, `USER`.

| Member | Is |
|---|---|
| `Keyboard.capsLock:Boolean`, `Keyboard.numLock:Boolean` | Whether Caps Lock, Num Lock is on (read only) |
| `Keyboard.isAccessible():Boolean` | Whether the security rules allow this movie to know |
| `Keyboard.hasVirtualKeyboard:Boolean` | Whether there is a keyboard on the screen (10.1, read only) |
| `Keyboard.physicalKeyboardType:String` | `KeyboardType.ALPHANUMERIC`, `KEYPAD` or `NONE` (10.1, read only) |

`KeyLocation` tells where a key is, for `KeyboardEvent.keyLocation`: `STANDARD` (0), `LEFT` (1),
`RIGHT` (2), `NUM_PAD` (3), `D_PAD` (4, from 10.2).

In a browser the movie gets no keys until it has been clicked. In Test Movie some keys belong to
the authoring tool's shortcuts; Control > Disable Keyboard Shortcuts gives them to the movie.

## Mouse

| Member | Is |
|---|---|
| `Mouse.hide():void`, `Mouse.show():void` | Hides, shows the pointer |
| `Mouse.cursor:String` | The pointer's shape: one of `MouseCursor`, or the name of your own (10) |
| `Mouse.supportsCursor:Boolean` | Whether there is a pointer that can change (10.1, read only) |
| `Mouse.supportsNativeCursor:Boolean` | Whether it can have a picture of your own (10.2, read only) |
| `Mouse.registerCursor(name:String, cursor:MouseCursorData):void` | Gives your own a name (10.2) |
| `Mouse.unregisterCursor(name:String):void` | Forgets it (10.2) |

`MouseCursor` has `AUTO` (as what is under it asks for), `ARROW`, `BUTTON`, `HAND` and `IBEAM`. Another
word is an `ArgumentError` (2008).

```as3
import flash.ui.*;

Mouse.cursor = MouseCursor.HAND;
trace(Mouse.cursor);
Mouse.cursor = MouseCursor.AUTO;
```

```text?output
hand
```

A `MouseCursorData` has `data:Vector.<BitmapData>`, one or more pictures of at most 32 × 32 pixels
(larger is an `ArgumentError` 2004), `hotSpot:Point`, the place in it that points, and
`frameRate:Number` for changing between several.

Without that, hide the pointer and move a sprite in its place; let it ignore the mouse:

```as3
import flash.display.Sprite;
import flash.events.MouseEvent;
import flash.ui.Mouse;

var pointer:Sprite = new Sprite();
pointer.graphics.beginFill(0xFF0000);
pointer.graphics.drawCircle(0, 0, 5);
pointer.mouseEnabled = false;
addChild(pointer);
Mouse.hide();

stage.addEventListener(MouseEvent.MOUSE_MOVE, function(event:MouseEvent):void {
  pointer.x = event.stageX;
  pointer.y = event.stageY;
  event.updateAfterEvent();
});
```

## ContextMenu

The menu on the right mouse button. It can get up to 15 items of your own, and lose most of the
player's.

```as3
import flash.events.ContextMenuEvent;
import flash.ui.*;

var menu:ContextMenu = new ContextMenu();
menu.hideBuiltInItems();

var again:ContextMenuItem = new ContextMenuItem("Start again");
again.addEventListener(ContextMenuEvent.MENU_ITEM_SELECT, function(event:ContextMenuEvent):void {
  gotoAndPlay(1);
});
menu.customItems.push(again);
this.contextMenu = menu;
trace(menu.customItems[0].caption);
```

```text?output
Start again
```

Assign it to the `contextMenu` of a sprite, clip, button or text field; that of the main timeline is
for the whole movie. The innermost one under the mouse is used.

| Member | Is |
|---|---|
| `new ContextMenu()` | |
| `customItems:Array` | Your items, in order |
| `builtInItems:ContextMenuBuiltInItems` | Which of the player's items show: `forwardAndBack`, `loop`, `play`, `print`, `quality`, `rewind`, `save`, `zoom`, each `true` or `false` |
| `hideBuiltInItems():void` | Sets all of these to `false`. Settings and About remain |
| `clipboardMenu:Boolean` | Whether the menu for copying and pasting is used; `false` at first (10) |
| `clipboardItems:ContextMenuClipboardItems` | Which of its items can be chosen: `cut`, `copy`, `paste`, `clear`, `selectAll` (10) |
| `link:URLRequest` | An address, for the menu of a link (10) |
| `clone():ContextMenu` | A copy, with copies of the items |
| `ContextMenu.isSupported:Boolean` | Whether the device has such menus (static, 10.1) |

`ContextMenuEvent.MENU_SELECT` comes when the menu is about to open: the place to change items.

## ContextMenuItem

| Member | Is |
|---|---|
| `new ContextMenuItem(caption:String, separatorBefore:Boolean = false, enabled:Boolean = true, visible:Boolean = true)` | |
| `caption:String` | The text, one line of up to 100 characters |
| `enabled:Boolean` | Whether it can be chosen |
| `visible:Boolean` | Whether it shows |
| `separatorBefore:Boolean` | Whether there is a line above it |
| `clone():ContextMenuItem` | A copy, without the listeners |

`ContextMenuEvent.MENU_ITEM_SELECT` comes when it is chosen; `mouseTarget` is what was clicked.

Captions such as "Copy", "Paste" or "Settings", that the player uses itself, aren't shown.

## Multitouch

Touch screens, from player 10.1. All members are static.

| Member | Is |
|---|---|
| `Multitouch.inputMode:String` | What touching sends: `MultitouchInputMode.TOUCH_POINT` a [`TouchEvent`](event-types.md) for every finger, `GESTURE` (at first) events for movements of the hand, `NONE` only the mouse's. Another word is an `ArgumentError` (2008) |
| `Multitouch.supportsTouchEvents:Boolean`, `Multitouch.supportsGestureEvents:Boolean` | What the screen can do (read only) |
| `Multitouch.maxTouchPoints:int` | How many fingers it can tell apart (read only) |
| `Multitouch.supportedGestures:Vector.<String>` | The events for the hand that it knows, or `null` (read only) |

SplashCraft's own player has no touch screen.
