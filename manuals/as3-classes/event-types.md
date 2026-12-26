# Kinds of Event

The events the player sends, by class. All the classes are in `flash.events` and have what
[Event](events.md) has. Only what they add is listed; their properties are read only unless it
says otherwise. How a constructor is called matters only if you send such an event yourself: after
`type`, `bubbles` and `cancelable` come the properties. Each class has its own `clone()` and
`toString()`.

## Event itself

| Constant | Sent |
|---|---|
| `Event.ENTER_FRAME` | To every display object with a listener, on the stage or not, at the start of each frame |
| `Event.FRAME_CONSTRUCTED` | After the objects of the frame were made, before its scripts (10) |
| `Event.EXIT_FRAME` | After the frame's scripts (10) |
| `Event.RENDER` | Just before drawing, if `stage.invalidate()` was called |
| `Event.ADDED`, `Event.REMOVED` | When a display object is put in a container, or is about to be taken out. They bubble |
| `Event.ADDED_TO_STAGE`, `Event.REMOVED_FROM_STAGE` | When it comes on the stage or is about to leave it, by itself or with its container |
| `Event.ACTIVATE`, `Event.DEACTIVATE` | To all display objects, when the player's window becomes the active one or stops being it |
| `Event.RESIZE` | To the stage, when its size changes and `scaleMode` is `"noScale"` |
| `Event.FULLSCREEN` | To the stage, on entering and leaving full screen |
| `Event.MOUSE_LEAVE` | To the stage, when the mouse leaves the movie |
| `Event.CHANGE` | To a text field, after the user changed the text; also by components |
| `Event.SCROLL` | To a text field that scrolled |
| `Event.SELECT`, `Event.CANCEL` | To a file object, when the user chose a file or none |
| `Event.OPEN` | When a load begins |
| `Event.INIT` | To a `LoaderInfo`, when the loaded movie's first frame is there |
| `Event.COMPLETE` | When a load has ended |
| `Event.UNLOAD` | To a `LoaderInfo`, when the content is taken away |
| `Event.CONNECT`, `Event.CLOSE` | When a socket connects or the server ends the connection |
| `Event.ID3` | To a `Sound`, when its title and other data are there |
| `Event.SOUND_COMPLETE` | To a `SoundChannel`, at the end of the sound |
| `Event.TAB_ENABLED_CHANGE`, `Event.TAB_INDEX_CHANGE`, `Event.TAB_CHILDREN_CHANGE` | When these properties change |
| `Event.COPY`, `Event.CUT`, `Event.PASTE`, `Event.CLEAR`, `Event.SELECT_ALL` | To the object with the focus, for the edit commands of the keyboard or context menu (10) |
| `Event.TEXT_INTERACTION_MODE_CHANGE` | To a text field, on devices, when it goes between scrolling and selecting (11) |

## MouseEvent

They go to the topmost interactive object under the mouse, and bubble.

| Constant | Sent |
|---|---|
| `MouseEvent.CLICK` | Pressed and released on the same object |
| `MouseEvent.DOUBLE_CLICK` | Twice in short order, if the object's `doubleClickEnabled` is `true`; it comes in place of the second `CLICK` |
| `MouseEvent.MOUSE_DOWN`, `MouseEvent.MOUSE_UP` | The button went down or up |
| `MouseEvent.MOUSE_MOVE` | The mouse moved over the object |
| `MouseEvent.MOUSE_OVER`, `MouseEvent.MOUSE_OUT` | It came onto or left the object, or one in it; both bubble, so a container has them for each object in it |
| `MouseEvent.ROLL_OVER`, `MouseEvent.ROLL_OUT` | It came onto or left the object with all that is in it; they don't bubble. For buttons, use these |
| `MouseEvent.MOUSE_WHEEL` | The wheel was turned |

| Property | Is |
|---|---|
| `localX:Number`, `localY:Number` | Where, in the target's coordinates; can be set |
| `stageX:Number`, `stageY:Number` | Where on the stage |
| `relatedObject:InteractiveObject` | For over and out: the object the mouse came from or went to; can be set |
| `ctrlKey:Boolean`, `altKey:Boolean`, `shiftKey:Boolean` | Whether the key was held; on a Mac `ctrlKey` is the Command key; can be set |
| `buttonDown:Boolean` | Whether the button was held; can be set |
| `delta:int` | For the wheel: lines, above 0 when turned away from you; can be set |
| `isRelatedObjectInaccessible:Boolean` | `relatedObject` is `null` for reasons of security (10) |
| `updateAfterEvent():void` | Draws when the listeners are done, without waiting for the next frame |

A `MOUSE_UP` outside the object goes elsewhere. When dragging, listen for it on the stage:

```as3
import flash.display.Sprite;
import flash.events.MouseEvent;

var card:Sprite = new Sprite();
card.graphics.beginFill(0x3366CC);
card.graphics.drawRect(0, 0, 60, 90);
addChild(card);

card.addEventListener(MouseEvent.MOUSE_DOWN, function(e:MouseEvent):void {
  card.startDrag();
  stage.addEventListener(MouseEvent.MOUSE_UP, onUp);
});

function onUp(e:MouseEvent):void {
  card.stopDrag();
  stage.removeEventListener(MouseEvent.MOUSE_UP, onUp);
}
```

## KeyboardEvent

To the object with the focus, or to the stage if there is none; they bubble. A listener on the
stage therefore has them all.

| Member | Is |
|---|---|
| `KeyboardEvent.KEY_DOWN` | A key went down, or repeats while held |
| `KeyboardEvent.KEY_UP` | It went up |
| `charCode:uint` | The character's code, 0 for keys without; can be set |
| `keyCode:uint` | The key's number: a constant of `Keyboard`; can be set |
| `keyLocation:uint` | For keys that are there twice: a constant of `KeyLocation`; can be set |
| `ctrlKey:Boolean`, `altKey:Boolean`, `shiftKey:Boolean` | Whether the key was held; can be set |
| `updateAfterEvent():void` | Draws at once |

```as3
import flash.events.KeyboardEvent;
import flash.ui.Keyboard;

stage.addEventListener(KeyboardEvent.KEY_DOWN, function(e:KeyboardEvent):void {
  if (e.keyCode == Keyboard.LEFT) trace("left");
  else trace(String.fromCharCode(e.charCode), e.shiftKey);
});
stage.dispatchEvent(new KeyboardEvent(KeyboardEvent.KEY_DOWN, true, false, 0, Keyboard.LEFT));
stage.dispatchEvent(new KeyboardEvent(KeyboardEvent.KEY_DOWN, true, false, 65, 65, 0, false, false, true));
```

```text?output
left
A true
```

## FocusEvent

| Member | Is |
|---|---|
| `FocusEvent.FOCUS_IN`, `FocusEvent.FOCUS_OUT` | The object has or lost the focus |
| `FocusEvent.KEY_FOCUS_CHANGE`, `FocusEvent.MOUSE_FOCUS_CHANGE` | The user is about to move the focus with a key or the mouse; `preventDefault()` keeps it |
| `relatedObject:InteractiveObject` | The other object: the one that had it, or gets it; can be set |
| `shiftKey:Boolean`, `keyCode:uint` | The keys, for `KEY_FOCUS_CHANGE`; can be set |
| `isRelatedObjectInaccessible:Boolean` | `relatedObject` is `null` for reasons of security (10) |

## TextEvent

| Member | Is |
|---|---|
| `TextEvent.TEXT_INPUT` | To a text field, *before* the typed text is put in; `preventDefault()` keeps it out |
| `TextEvent.LINK` | A link in HTML text that begins with `event:` was clicked |
| `text:String` | What was typed, or what comes after `event:`; can be set |

## TimerEvent

`TimerEvent.TIMER` and `TimerEvent.TIMER_COMPLETE`, sent by [Timer](timer.md);
`updateAfterEvent():void` draws at once.

## Loading

| Member | Is |
|---|---|
| `ProgressEvent.PROGRESS` | More data has arrived |
| `ProgressEvent.SOCKET_DATA` | A `Socket` has data to read |
| `bytesLoaded:Number`, `bytesTotal:Number` | So far, and in all; the total is 0 if not known. Can be set |
| `HTTPStatusEvent.HTTP_STATUS` | The server's answer, before `COMPLETE` or an error |
| `HTTPStatusEvent.HTTP_RESPONSE_STATUS` | The same, only in desktop applications |
| `status:int` | The code, such as 200 or 404; 0 if the browser doesn't tell |
| `responseURL:String`, `responseHeaders:Array` | Where the answer came from and its headers; can be set. Desktop applications only |
| `DataEvent.DATA` | An `XMLSocket` has received a message |
| `DataEvent.UPLOAD_COMPLETE_DATA` | The server's answer to a file sent with `FileReference.upload()` |
| `data:String` | The message or answer; can be set |

## When something fails

`ErrorEvent` is the class of the others, and extends `TextEvent`: `text` is the message. **An event
of these classes without a listener is an error the user sees**, in the player for developers; so
always listen for them when loading.

| Member | Is |
|---|---|
| `ErrorEvent.ERROR` | An error in general |
| `errorID:int` | The number at the start of the message (10) |
| `IOErrorEvent.IO_ERROR` | A file isn't there, or a transfer failed |
| `IOErrorEvent.DISK_ERROR`, `IOErrorEvent.NETWORK_ERROR`, `IOErrorEvent.VERIFY_ERROR` | Constants the player doesn't use |
| `SecurityErrorEvent.SECURITY_ERROR` | It is not allowed |
| `AsyncErrorEvent.ASYNC_ERROR` | An error in code the player called itself, such as a missing callback method of a stream; `error:Error` is what was thrown |
| `UncaughtErrorEvent.UNCAUGHT_ERROR` | See [Events](events.md#uncaughterrorevents); `error:*` is what was thrown (10.1) |

```as3
import flash.net.*;
import flash.events.*;

var loader:URLLoader = new URLLoader();
loader.addEventListener(Event.COMPLETE, function(e:Event):void { trace(loader.data); });
loader.addEventListener(ProgressEvent.PROGRESS, function(e:ProgressEvent):void {
  if (e.bytesTotal > 0) trace(Math.round(100 * e.bytesLoaded / e.bytesTotal) + "%");
});
loader.addEventListener(IOErrorEvent.IO_ERROR, failed);
loader.addEventListener(SecurityErrorEvent.SECURITY_ERROR, failed);
loader.load(new URLRequest("scores.txt"));

function failed(e:ErrorEvent):void {
  trace(e.text);
}
```

## Status

| Member | Is |
|---|---|
| `NetStatusEvent.NET_STATUS` | From connections, streams and shared objects |
| `info:Object` | Its `code` says what happened (`"NetStream.Play.Start"`), its `level` is `"status"` or `"error"`; can be set |
| `StatusEvent.STATUS` | From a camera, microphone or `LocalConnection` |
| `code:String`, `level:String` | What happened, and `"status"`, `"warning"` or `"error"`; can be set |
| `ActivityEvent.ACTIVITY` | A camera or microphone begins or ends to notice something |
| `activating:Boolean` | Which of the two; can be set |
| `SyncEvent.SYNC` | A remote shared object changed |
| `changeList:Array` | What changed: objects with `code`, `name` and `oldValue`; can be set |

## The full screen

`FullScreenEvent.FULL_SCREEN` is sent by the stage, the same event as `Event.FULLSCREEN`;
`fullScreen:Boolean` says whether the movie now fills the screen. The class extends
`ActivityEvent`.

## ContextMenuEvent

| Member | Is |
|---|---|
| `ContextMenuEvent.MENU_SELECT` | To the `ContextMenu`, before it opens |
| `ContextMenuEvent.MENU_ITEM_SELECT` | To the `ContextMenuItem` chosen |
| `contextMenuOwner:InteractiveObject` | The object whose menu it is; can be set |
| `mouseTarget:InteractiveObject` | The object under the mouse; can be set |
| `isMouseTargetInaccessible:Boolean` | `mouseTarget` is `null` for reasons of security; can be set (10) |

## Sound and pictures

| Member | Is |
|---|---|
| `SampleDataEvent.SAMPLE_DATA` | A `Sound` without a file wants samples, or a microphone has some (10) |
| `data:ByteArray`, `position:Number` | The samples and where in the sound they are; can be set |
| `ShaderEvent.COMPLETE` | A `ShaderJob` has ended (10) |
| `bitmapData:BitmapData`, `byteArray:ByteArray`, `vector:Vector.<Number>` | The result, whichever was asked for; can be set |
| `StageVideoAvailabilityEvent.STAGE_VIDEO_AVAILABILITY` | To the stage: `availability:String` says whether `StageVideo` can be used (10.2) |
| `StageVideoEvent.RENDER_STATE`, `VideoEvent.RENDER_STATE` | How a `StageVideo` or `Video` is being shown (10.2) |
| `status:String` | One of the class's `RENDER_STATUS_ACCELERATED`, `RENDER_STATUS_SOFTWARE` and `RENDER_STATUS_UNAVAILABLE` |
| `colorSpace:String` | The colours of a `StageVideo` |

## Touch

Player 10.1 and later, on screens that have it. Set `Multitouch.inputMode` first: for touch events
to `"touchPoint"`, for gestures to `"gesture"`. Without that a finger works as a mouse.

| Member | Is |
|---|---|
| `TouchEvent.TOUCH_BEGIN`, `TouchEvent.TOUCH_MOVE`, `TouchEvent.TOUCH_END` | A finger came down, moved, went up |
| `TouchEvent.TOUCH_TAP` | Down and up on the same object |
| `TouchEvent.TOUCH_OVER`, `TouchEvent.TOUCH_OUT`, `TouchEvent.TOUCH_ROLL_OVER`, `TouchEvent.TOUCH_ROLL_OUT` | As the mouse's |
| `touchPointID:int` | Which finger: the same number from down to up |
| `isPrimaryTouchPoint:Boolean` | Whether it is the one that also works as the mouse |
| `sizeX:Number`, `sizeY:Number`, `pressure:Number` | Of the touch, if the device tells; the pressure is from 0 to 1 |
| `localX:Number`, `localY:Number`, `stageX:Number`, `stageY:Number`, `relatedObject:InteractiveObject`, `isRelatedObjectInaccessible:Boolean`, `ctrlKey:Boolean`, `altKey:Boolean`, `shiftKey:Boolean`, `updateAfterEvent():void` | As the mouse's |

All but `stageX` and `stageY` can be set.

## Gestures

`GestureEvent`, and the classes made from it. They have the properties of place and keys too.

| Member | Is |
|---|---|
| `GestureEvent.GESTURE_TWO_FINGER_TAP` | Two fingers tapped |
| `phase:String` | `GesturePhase.BEGIN`, `GesturePhase.UPDATE` or `GesturePhase.END`; `GesturePhase.ALL` for gestures that have no steps. Can be set |
| `localX`, `localY`, `stageX`, `stageY` | The middle of the gesture |
| `TransformGestureEvent.GESTURE_PAN`, `TransformGestureEvent.GESTURE_ROTATE`, `TransformGestureEvent.GESTURE_SWIPE`, `TransformGestureEvent.GESTURE_ZOOM` | Two fingers move, turn, flick or spread |
| `offsetX:Number`, `offsetY:Number` | How far they moved since the last event; for a swipe -1, 0 or 1. Can be set |
| `rotation:Number` | How far they turned, in degrees; can be set |
| `scaleX:Number`, `scaleY:Number` | How much they spread: 1 is not at all; can be set |
| `PressAndTapGestureEvent.GESTURE_PRESS_AND_TAP` | One finger held, another tapped |
| `tapLocalX:Number`, `tapLocalY:Number`, `tapStageX:Number`, `tapStageY:Number` | Where the tap was |

## Devices

| Member | Is |
|---|---|
| `AccelerometerEvent.UPDATE` | From an `Accelerometer` (10.1) |
| `accelerationX:Number`, `accelerationY:Number`, `accelerationZ:Number` | In g, 9.8 metres a second squared; can be set |
| `timestamp:Number` | Milliseconds since the movie began; can be set |
| `GeolocationEvent.UPDATE` | From a `Geolocation` (10.1) |
| `latitude:Number`, `longitude:Number`, `altitude:Number` | In degrees, and metres above the sea; can be set |
| `horizontalAccuracy:Number`, `verticalAccuracy:Number` | In metres; can be set |
| `heading:Number`, `speed:Number` | Direction in degrees from north, metres a second; can be set |
| `SoftKeyboardEvent.SOFT_KEYBOARD_ACTIVATING`, `SoftKeyboardEvent.SOFT_KEYBOARD_ACTIVATE`, `SoftKeyboardEvent.SOFT_KEYBOARD_DEACTIVATE` | The keyboard on the screen is about to open, is open, closed. The first can be prevented (10.2) |
| `triggerType:String` | `SoftKeyboardTrigger.CONTENT_TRIGGERED` or `SoftKeyboardTrigger.USER_TRIGGERED`: by a script or by the user |
| `relatedObject:InteractiveObject` | As for the focus; can be set |

## IMEEvent

For writing systems typed with several keys for a character. `IMEEvent.IME_COMPOSITION`: the user
has made a text, which is in `text`. `IMEEvent.IME_START_COMPOSITION`: is about to (10.1).
`imeClient:IIMEClient` is the object that takes the text; can be set.

## Protected video

Only for films under a licence, played in a `NetStream`. The services behind them are gone.

| Member | Is |
|---|---|
| `DRMStatusEvent.DRM_STATUS` | There is a voucher: `contentData`, `voucher`, `isLocal`, `offlineLeasePeriod` |
| `DRMErrorEvent.DRM_ERROR` | There is none: `subErrorID`, `contentData`, `drmUpdateNeeded`, `systemUpdateNeeded` |
| `DRMAuthenticateEvent.DRM_AUTHENTICATE` | A user name is wanted: `header`, `usernamePrompt`, `passwordPrompt`, `urlPrompt`, `authenticationType`, `netstream`. The type is `DRMAuthenticateEvent.AUTHENTICATION_TYPE_DRM` or `DRMAuthenticateEvent.AUTHENTICATION_TYPE_PROXY` |
| `DRMAuthenticationCompleteEvent.AUTHENTICATION_COMPLETE` | It was accepted: `serverURL`, `domain`, `token` |
| `DRMAuthenticationErrorEvent.AUTHENTICATION_ERROR` | It was not: `serverURL`, `domain`, `subErrorID` |

`NetFilterEvent`, with `header:ByteArray` and `data:ByteArray`, is never sent by the player.
