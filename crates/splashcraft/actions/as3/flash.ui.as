// flash.ui.as — keyboard, mouse, context menus and multitouch.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.ui {
// Key codes and keyboard state.
class Keyboard {
	static const A:uint;
	static const B:uint;
	static const C:uint;
	static const D:uint;
	static const E:uint;
	static const F:uint;
	static const G:uint;
	static const H:uint;
	static const I:uint;
	static const J:uint;
	static const K:uint;
	static const L:uint;
	static const M:uint;
	static const N:uint;
	static const O:uint;
	static const P:uint;
	static const Q:uint;
	static const R:uint;
	static const S:uint;
	static const T:uint;
	static const U:uint;
	static const V:uint;
	static const W:uint;
	static const X:uint;
	static const Y:uint;
	static const Z:uint;
	static const NUMBER_0:uint;
	static const NUMBER_1:uint;
	static const NUMBER_2:uint;
	static const NUMBER_3:uint;
	static const NUMBER_4:uint;
	static const NUMBER_5:uint;
	static const NUMBER_6:uint;
	static const NUMBER_7:uint;
	static const NUMBER_8:uint;
	static const NUMBER_9:uint;
	static const NUMPAD_0:uint;
	static const NUMPAD_1:uint;
	static const NUMPAD_2:uint;
	static const NUMPAD_3:uint;
	static const NUMPAD_4:uint;
	static const NUMPAD_5:uint;
	static const NUMPAD_6:uint;
	static const NUMPAD_7:uint;
	static const NUMPAD_8:uint;
	static const NUMPAD_9:uint;
	static const NUMPAD_ADD:uint;
	static const NUMPAD_DECIMAL:uint;
	static const NUMPAD_DIVIDE:uint;
	static const NUMPAD_ENTER:uint;
	static const NUMPAD_MULTIPLY:uint;
	static const NUMPAD_SUBTRACT:uint;
	static const F1:uint;
	static const F2:uint;
	static const F3:uint;
	static const F4:uint;
	static const F5:uint;
	static const F6:uint;
	static const F7:uint;
	static const F8:uint;
	static const F9:uint;
	static const F10:uint;
	static const F11:uint;
	static const F12:uint;
	static const F13:uint;
	static const F14:uint;
	static const F15:uint;
	static const ALTERNATE:uint;
	static const BACKQUOTE:uint;
	static const BACKSLASH:uint;
	static const BACKSPACE:uint;
	static const CAPS_LOCK:uint;
	static const COMMA:uint;
	static const COMMAND:uint;
	static const CONTROL:uint;
	static const DELETE:uint;
	// The down arrow key.
	static const DOWN:uint;
	static const END:uint;
	static const ENTER:uint;
	static const EQUAL:uint;
	static const ESCAPE:uint;
	static const HOME:uint;
	static const INSERT:uint;
	// The left arrow key.
	static const LEFT:uint;
	static const LEFTBRACKET:uint;
	static const MINUS:uint;
	static const NUMPAD:uint;
	static const PAGE_DOWN:uint;
	static const PAGE_UP:uint;
	static const PERIOD:uint;
	static const QUOTE:uint;
	// The right arrow key.
	static const RIGHT:uint;
	static const RIGHTBRACKET:uint;
	static const SEMICOLON:uint;
	static const SHIFT:uint;
	static const SLASH:uint;
	static const SPACE:uint;
	static const TAB:uint;
	// The up arrow key.
	static const UP:uint;
	static var capsLock:Boolean;
	static var hasVirtualKeyboard:Boolean;
	static var numLock:Boolean;
	static var physicalKeyboardType:String;
	static function isAccessible():Boolean;
}
// Control of the mouse cursor.
class Mouse {
	// The cursor shown, such as "auto", "arrow" or "button".
	static var cursor:String;
	static var supportsCursor:Boolean;
	// Hides the mouse cursor.
	static function hide():void;
	// Shows the mouse cursor.
	static function show():void;
}
// Values for Mouse.cursor.
class MouseCursor {
	static const ARROW:String;
	static const AUTO:String;
	static const BUTTON:String;
	static const HAND:String;
	static const IBEAM:String;
}
// The menu shown when the user right-clicks (Control-clicks) the movie.
class ContextMenu extends EventDispatcher {
	// The visibility of the player's built-in items.
	var builtInItems:ContextMenuBuiltInItems;
	var clipboardItems:ContextMenuClipboardItems;
	var clipboardMenu:Boolean;
	// The custom ContextMenuItem objects shown in the menu.
	var customItems:Array;
	static var isSupported:Boolean;
	var link:URLRequest;
	function ContextMenu();
	function clone():ContextMenu;
	// Hides the built-in items except Settings.
	function hideBuiltInItems():void;
	event menuSelect:ContextMenuEvent;
}
// A custom item in a context menu.
class ContextMenuItem extends EventDispatcher {
	// The text of the item.
	var caption:String;
	var enabled:Boolean;
	var separatorBefore:Boolean;
	var visible:Boolean;
	function ContextMenuItem(caption:String, separatorBefore:Boolean = false, enabled:Boolean = true, visible:Boolean = true);
	function clone():ContextMenuItem;
	event menuItemSelect:ContextMenuEvent;
}
// The player's built-in context menu items, each shown or hidden.
class ContextMenuBuiltInItems {
	var forwardAndBack:Boolean;
	var loop:Boolean;
	var play:Boolean;
	var print:Boolean;
	var quality:Boolean;
	var rewind:Boolean;
	var save:Boolean;
	var zoom:Boolean;
	function ContextMenuBuiltInItems();
	function clone():ContextMenuBuiltInItems;
}
// The clipboard items of a context menu, each enabled or disabled.
class ContextMenuClipboardItems {
	var clear:Boolean;
	var copy:Boolean;
	var cut:Boolean;
	var paste:Boolean;
	var selectAll:Boolean;
	function ContextMenuClipboardItems();
	function clone():ContextMenuClipboardItems;
}
// Information about and control of multitouch input.
class Multitouch {
	// Whether touches arrive as touch events, gesture events or plain mouse events.
	static var inputMode:String;
	static var maxTouchPoints:int;
	static var supportedGestures:Vector;
	static var supportsGestureEvents:Boolean;
	static var supportsTouchEvents:Boolean;
}
// Values for Multitouch.inputMode.
class MultitouchInputMode {
	static const GESTURE:String;
	static const NONE:String;
	static const TOUCH_POINT:String;
}
// Values for Keyboard.physicalKeyboardType.
class KeyboardType {
	static const ALPHANUMERIC:String;
	static const KEYPAD:String;
	static const NONE:String;
}
// Where a key is on the keyboard, for KeyboardEvent.keyLocation.
class KeyLocation {
	static const LEFT:uint;
	static const NUM_PAD:uint;
	static const RIGHT:uint;
	static const STANDARD:uint;
}
}
