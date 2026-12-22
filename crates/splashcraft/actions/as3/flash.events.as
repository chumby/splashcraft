// flash.events.as — the event model and event classes.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.events {
// The methods for adding, removing and dispatching event listeners.
interface IEventDispatcher {
	function addEventListener(type:String, listener:Function, useCapture:Boolean = false, priority:int = 0, useWeakReference:Boolean = false):void;
	function dispatchEvent(event:Event):Boolean;
	function hasEventListener(type:String):Boolean;
	function removeEventListener(type:String, listener:Function, useCapture:Boolean = false):void;
	function willTrigger(type:String):Boolean;
}
// The base class of objects that send events to registered listeners.
class EventDispatcher implements IEventDispatcher {
	function EventDispatcher(target:IEventDispatcher = null);
	// Registers a function to be called when an event of the given type happens.
	function addEventListener(type:String, listener:Function, useCapture:Boolean = false, priority:int = 0, useWeakReference:Boolean = false):void;
	// Sends an event to the listeners.
	function dispatchEvent(event:Event):Boolean;
	// Tells whether any listener is registered for an event type on this object.
	function hasEventListener(type:String):Boolean;
	// Unregisters a listener added with addEventListener().
	function removeEventListener(type:String, listener:Function, useCapture:Boolean = false):void;
	function willTrigger(type:String):Boolean;
	event activate:Event;
	event deactivate:Event;
}
// The base class of all events, passed to every event listener.
class Event {
	static const ACTIVATE:String;
	static const ADDED:String;
	static const ADDED_TO_STAGE:String;
	static const CANCEL:String;
	static const CHANGE:String;
	static const CLEAR:String;
	static const CLOSE:String;
	static const COMPLETE:String;
	static const CONNECT:String;
	static const COPY:String;
	static const CUT:String;
	static const DEACTIVATE:String;
	// Dispatched to every display object at the start of each frame.
	static const ENTER_FRAME:String;
	static const EXIT_FRAME:String;
	static const FRAME_CONSTRUCTED:String;
	static const FULLSCREEN:String;
	static const ID3:String;
	static const INIT:String;
	static const MOUSE_LEAVE:String;
	static const OPEN:String;
	static const PASTE:String;
	static const REMOVED:String;
	static const REMOVED_FROM_STAGE:String;
	static const RENDER:String;
	static const RESIZE:String;
	static const SCROLL:String;
	static const SELECT:String;
	static const SELECT_ALL:String;
	static const SOUND_COMPLETE:String;
	static const TAB_CHILDREN_CHANGE:String;
	static const TAB_ENABLED_CHANGE:String;
	static const TAB_INDEX_CHANGE:String;
	static const UNLOAD:String;
	// Whether the event moves up the display list after reaching its target.
	var bubbles:Boolean;
	var cancelable:Boolean;
	// The object whose listener is currently handling the event.
	var currentTarget:Object;
	var eventPhase:uint;
	// The object that dispatched the event.
	var target:Object;
	// The event type string, such as "click".
	var type:String;
	function Event(type:String, bubbles:Boolean = false, cancelable:Boolean = false);
	function clone():Event;
	function formatToString(className:String, ...arguments):String;
	function isDefaultPrevented():Boolean;
	// Cancels the default behaviour of a cancelable event.
	function preventDefault():void;
	function stopImmediatePropagation():void;
	// Stops the event reaching further objects in the event flow.
	function stopPropagation():void;
	function toString():String;
}
// The phases of event flow, for Event.eventPhase.
class EventPhase {
	static const AT_TARGET:uint;
	static const BUBBLING_PHASE:uint;
	static const CAPTURING_PHASE:uint;
}
// A mouse event such as a click, press, release, move or wheel turn.
class MouseEvent extends Event {
	static const CLICK:String;
	static const DOUBLE_CLICK:String;
	static const MOUSE_DOWN:String;
	static const MOUSE_MOVE:String;
	static const MOUSE_OUT:String;
	static const MOUSE_OVER:String;
	static const MOUSE_UP:String;
	static const MOUSE_WHEEL:String;
	static const ROLL_OUT:String;
	static const ROLL_OVER:String;
	// Whether the Alt (Option) key was down.
	var altKey:Boolean;
	var buttonDown:Boolean;
	// Whether the Control key (Command on Mac) was down.
	var ctrlKey:Boolean;
	var delta:int;
	// The mouse x position in the target's coordinates.
	var localX:Number;
	// The mouse y position in the target's coordinates.
	var localY:Number;
	var relatedObject:InteractiveObject;
	// Whether the Shift key was down.
	var shiftKey:Boolean;
	// The mouse x position in stage coordinates.
	var stageX:Number;
	// The mouse y position in stage coordinates.
	var stageY:Number;
	function MouseEvent(type:String, bubbles:Boolean = true, cancelable:Boolean = false, localX:Number = NaN, localY:Number = NaN, relatedObject:InteractiveObject = null, ctrlKey:Boolean = false, altKey:Boolean = false, shiftKey:Boolean = false, buttonDown:Boolean = false, delta:int = 0);
	// Redraws the screen right after the event instead of at the next frame.
	function updateAfterEvent():void;
}
// A key press or release.
class KeyboardEvent extends Event {
	static const KEY_DOWN:String;
	static const KEY_UP:String;
	var altKey:Boolean;
	// The character code of the key, for the current keyboard layout.
	var charCode:uint;
	var ctrlKey:Boolean;
	// The key code of the physical key; compare with Keyboard constants.
	var keyCode:uint;
	var keyLocation:uint;
	var shiftKey:Boolean;
	function KeyboardEvent(type:String, bubbles:Boolean = true, cancelable:Boolean = false, charCodeValue:uint = 0, keyCodeValue:uint = 0, keyLocationValue:uint = 0, ctrlKeyValue:Boolean = false, altKeyValue:Boolean = false, shiftKeyValue:Boolean = false);
	function updateAfterEvent():void;
}
// Keyboard focus moving between interactive objects.
class FocusEvent extends Event {
	static const FOCUS_IN:String;
	static const FOCUS_OUT:String;
	static const KEY_FOCUS_CHANGE:String;
	static const MOUSE_FOCUS_CHANGE:String;
	var isRelatedObjectInaccessible:Boolean;
	var keyCode:uint;
	var relatedObject:InteractiveObject;
	var shiftKey:Boolean;
	function FocusEvent(type:String, bubbles:Boolean = true, cancelable:Boolean = false, relatedObject:InteractiveObject = null, shiftKey:Boolean = false, keyCode:uint = 0);
}
// Text typed into a text field, or a click on an "event:" hyperlink.
class TextEvent extends Event {
	static const LINK:String;
	static const TEXT_INPUT:String;
	// The typed characters or the link's event text.
	var text:String;
	function TextEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, text:String = "");
}
// Sent by a Timer at each interval and when it finishes.
class TimerEvent extends Event {
	static const TIMER:String;
	static const TIMER_COMPLETE:String;
	function TimerEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false);
	function updateAfterEvent():void;
}
// Progress of a load or upload.
class ProgressEvent extends Event {
	static const PROGRESS:String;
	static const SOCKET_DATA:String;
	// The number of bytes received so far.
	var bytesLoaded:Number;
	// The total number of bytes expected, or 0 if unknown.
	var bytesTotal:Number;
	function ProgressEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, bytesLoaded:Number = 0, bytesTotal:Number = 0);
}
// The base class of error events.
class ErrorEvent extends TextEvent {
	static const ERROR:String;
	var errorID:int;
	function ErrorEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, text:String = "", id:int = 0);
}
// A failed input or output operation, such as a load that could not complete.
class IOErrorEvent extends ErrorEvent {
	static const IO_ERROR:String;
	function IOErrorEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, text:String = "", id:int = 0);
}
// An operation blocked by the security sandbox.
class SecurityErrorEvent extends ErrorEvent {
	static const SECURITY_ERROR:String;
	function SecurityErrorEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, text:String = "", id:int = 0);
}
// An error thrown from asynchronous native code, such as a LocalConnection call.
class AsyncErrorEvent extends ErrorEvent {
	static const ASYNC_ERROR:String;
	var error:Error;
	function AsyncErrorEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, text:String = "", error:Error = null);
}
// The HTTP status code of a network request.
class HTTPStatusEvent extends Event {
	static const HTTP_STATUS:String;
	var status:int;
	function HTTPStatusEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, status:int = 0);
}
// A status report from a NetConnection, NetStream or SharedObject.
class NetStatusEvent extends Event {
	static const NET_STATUS:String;
	// An object whose code and level properties describe the status.
	var info:Object;
	function NetStatusEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, info:Object = null);
}
// A status report from a device such as a camera, microphone or LocalConnection.
class StatusEvent extends Event {
	static const STATUS:String;
	var code:String;
	var level:String;
	function StatusEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, code:String = "", level:String = "");
}
// The stage entering or leaving full-screen mode.
class FullScreenEvent extends ActivityEvent {
	static const FULL_SCREEN:String;
	var fullScreen:Boolean;
	function FullScreenEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, fullScreen:Boolean = false);
}
// A context menu opening or one of its custom items being chosen.
class ContextMenuEvent extends Event {
	static const MENU_ITEM_SELECT:String;
	static const MENU_SELECT:String;
	var contextMenuOwner:InteractiveObject;
	var isMouseTargetInaccessible:Boolean;
	var mouseTarget:InteractiveObject;
	function ContextMenuEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, mouseTarget:InteractiveObject = null, contextMenuOwner:InteractiveObject = null);
}
// Raw data received by an XMLSocket or after a file upload.
class DataEvent extends TextEvent {
	static const DATA:String;
	static const UPLOAD_COMPLETE_DATA:String;
	var data:String;
	function DataEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, data:String = "");
}
// A camera or microphone starting or stopping activity.
class ActivityEvent extends Event {
	static const ACTIVITY:String;
	var activating:Boolean;
	function ActivityEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, activating:Boolean = false);
}
// A request from a dynamic Sound for more audio samples, or microphone data.
class SampleDataEvent extends Event {
	static const SAMPLE_DATA:String;
	// The buffer to write samples into, or the received samples.
	var data:ByteArray;
	var position:Number;
	function SampleDataEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, theposition:Number = 0, thedata:ByteArray = null);
}
// An error that no code caught, sent through UncaughtErrorEvents.
class UncaughtErrorEvent extends ErrorEvent {
	static const UNCAUGHT_ERROR:String;
	// The Error, ErrorEvent or other value that was thrown.
	var error:*;
	function UncaughtErrorEvent(type:String = "uncaughtError", bubbles:Boolean = true, cancelable:Boolean = true, error_in:* = null);
}
// The dispatcher of uncaught error events for a SWF (LoaderInfo.uncaughtErrorEvents).
class UncaughtErrorEvents extends EventDispatcher {
	function UncaughtErrorEvents();
	event uncaughtError:UncaughtErrorEvent;
}
// A multitouch contact touching, moving on or leaving the screen.
class TouchEvent extends Event {
	static const TOUCH_BEGIN:String;
	static const TOUCH_END:String;
	static const TOUCH_MOVE:String;
	static const TOUCH_OUT:String;
	static const TOUCH_OVER:String;
	static const TOUCH_ROLL_OUT:String;
	static const TOUCH_ROLL_OVER:String;
	static const TOUCH_TAP:String;
	var altKey:Boolean;
	var ctrlKey:Boolean;
	var isPrimaryTouchPoint:Boolean;
	var localX:Number;
	var localY:Number;
	var pressure:Number;
	var relatedObject:InteractiveObject;
	var shiftKey:Boolean;
	var sizeX:Number;
	var sizeY:Number;
	var stageX:Number;
	var stageY:Number;
	var touchPointID:int;
	function TouchEvent(type:String, bubbles:Boolean = true, cancelable:Boolean = false, touchPointID:int = 0, isPrimaryTouchPoint:Boolean = false, localX:Number = NaN, localY:Number = NaN, sizeX:Number = NaN, sizeY:Number = NaN, pressure:Number = NaN, relatedObject:InteractiveObject = null, ctrlKey:Boolean = false, altKey:Boolean = false, shiftKey:Boolean = false);
	function updateAfterEvent():void;
}
// A multitouch gesture such as a two-finger tap.
class GestureEvent extends Event {
	static const GESTURE_TWO_FINGER_TAP:String;
	var altKey:Boolean;
	var ctrlKey:Boolean;
	var localX:Number;
	var localY:Number;
	var phase:String;
	var shiftKey:Boolean;
	var stageX:Number;
	var stageY:Number;
	function GestureEvent(type:String, bubbles:Boolean = true, cancelable:Boolean = false, phase:String = null, localX:Number = 0, localY:Number = 0, ctrlKey:Boolean = false, altKey:Boolean = false, shiftKey:Boolean = false);
	function updateAfterEvent():void;
}
// A multitouch pan, rotate, swipe or zoom gesture.
class TransformGestureEvent extends GestureEvent {
	static const GESTURE_PAN:String;
	static const GESTURE_ROTATE:String;
	static const GESTURE_SWIPE:String;
	static const GESTURE_ZOOM:String;
	var offsetX:Number;
	var offsetY:Number;
	var rotation:Number;
	var scaleX:Number;
	var scaleY:Number;
	function TransformGestureEvent(type:String, bubbles:Boolean = true, cancelable:Boolean = false, phase:String = null, localX:Number = 0, localY:Number = 0, scaleX:Number = 1.0, scaleY:Number = 1.0, rotation:Number = 0, offsetX:Number = 0, offsetY:Number = 0, ctrlKey:Boolean = false, altKey:Boolean = false, shiftKey:Boolean = false);
}
// The phases of a gesture.
class GesturePhase {
	static const ALL:String;
	static const BEGIN:String;
	static const END:String;
	static const UPDATE:String;
}
// A change in whether StageVideo is available.
class StageVideoAvailabilityEvent extends Event {
	static const STAGE_VIDEO_AVAILABILITY:String;
	var availability:String;
	function StageVideoAvailabilityEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, availability:String = null);
}
// Text composition from the operating system's input method editor.
class IMEEvent extends TextEvent {
	static const IME_COMPOSITION:String;
	function IMEEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, text:String = "");
}
// A change in how a StageVideo is being rendered.
class StageVideoEvent extends Event {
	static const RENDER_STATE:String;
	var codecInfo:String;
	var colorSpace:String;
	var status:String;
	function StageVideoEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, status:String = null, colorSpace:String = null);
}
}
