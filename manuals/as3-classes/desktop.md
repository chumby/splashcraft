# Clipboard, Printing and Accessibility

What connects a movie with the computer around it.

## Clipboard

`flash.desktop.Clipboard` (10) holds what was copied. There is one, `Clipboard.generalClipboard`;
`new Clipboard()` is an `IllegalOperationError` (2178).

| Member | Does |
|---|---|
| `setData(format:String, data:Object, serializable:Boolean = true):Boolean` | Puts something there, and says whether it worked |
| `setDataHandler(format:String, handler:Function, serializable:Boolean = true):Boolean` | The same, but calls the function only when someone wants the data |
| `getData(format:String, transferMode:String = "originalPreferred"):Object` | What is there, or `null` |
| `hasFormat(format:String):Boolean`, `formats:Array` | Which kinds are there (read only) |
| `clearData(format:String):void`, `clear():void` | Takes one kind or all away |

One thing can be there in several formats, so that every program finds one it knows. They are in
`ClipboardFormats`: `TEXT_FORMAT` (`"air:text"`), `HTML_FORMAT`, `RICH_TEXT_FORMAT` (a `ByteArray`);
in AIR also `BITMAP_FORMAT`, `FILE_LIST_FORMAT`, `FILE_PROMISE_LIST_FORMAT` and `URL_FORMAT`. Any
other name keeps an object for movies only. For such an object, `transferMode` says whether you
get itself or a copy: `ClipboardTransferMode.ORIGINAL_ONLY`, `ORIGINAL_PREFERRED`, `CLONE_ONLY`,
`CLONE_PREFERRED`.

In a web page a movie may write only in the handler of a click or key, and may read only in the
handler of `Event.PASTE`: anywhere else `getData()` is `SecurityError` 2179. So a movie can't look
at what the user copied somewhere else. SplashCraft's own player doesn't send that event and
doesn't let movies read.

```as3
import flash.desktop.*;

function copy(e:MouseEvent):void {
    Clipboard.generalClipboard.setData(ClipboardFormats.TEXT_FORMAT, "Highscore: 100");
}
stage.addEventListener(MouseEvent.CLICK, copy);
```

For plain text `System.setClipboard()` is enough, see [System](system.md).

## Printing

`flash.printing.PrintJob` prints sprites, one a page.

```as3
import flash.printing.*;

function print(page:Sprite):void {
    var job:PrintJob = new PrintJob();
    if (job.start()) {
        page.width = job.pageWidth;
        page.scaleY = page.scaleX;
        job.addPage(page);
        job.send();
    }
}
```

| Member | Is |
|---|---|
| `start():Boolean` | Shows the system's print window; `false` if the user cancels |
| `addPage(sprite:Sprite, printArea:Rectangle = null, options:PrintJobOptions = null, frameNum:int = 0):void` | Adds a page: the sprite, or a part of it, in its own coordinates. `frameNum` prints another frame of a clip. Error 2057 before `start()` |
| `send():void` | Sends the pages to the printer |
| `pageWidth:int`, `pageHeight:int` | The printable area in points, 72 an inch; 0 before `start()` (read only) |
| `paperWidth:int`, `paperHeight:int` | The whole paper (read only) |
| `orientation:String` | `PrintJobOrientation.PORTRAIT` or `LANDSCAPE` (read only) |
| `PrintJob.isSupported:Boolean` | Whether the computer can print (10.1, static, read only) |

A pixel is printed as a point. Text and shapes come out sharp, but transparency and filters only with
`new PrintJobOptions(true)`, whose `printAsBitmap:Boolean` prints the page as a picture.

The script has to be done within 15 seconds from `start()` to `send()`. SplashCraft's own player
doesn't print: `isSupported` is `false`, and `start()` gives `false`.

## Accessibility

Blind users have a program that reads out what is on the screen. It gets the movie's text fields,
buttons and clips by itself; `flash.accessibility` says more about them.

Every display object has `accessibilityProperties`, `null` at first:

| Property of `AccessibilityProperties` | Is |
|---|---|
| `name:String` | What is read out, for a button without text above all |
| `description:String` | Something longer |
| `shortcut:String` | The key for it, `"Ctrl+A"`: only a text, you have to make it work |
| `silent:Boolean` | Whether it is left out, as for decoration |
| `forceSimple:Boolean` | Whether what is inside is left out |
| `noAutoLabeling:Boolean` | Whether the player must not take texts nearby as names |

```as3
import flash.accessibility.*;
import flash.system.Capabilities;

var play_btn:Sprite = new Sprite();
play_btn.accessibilityProperties = new AccessibilityProperties();
play_btn.accessibilityProperties.name = "Play";
if (Capabilities.hasAccessibility) {
    Accessibility.updateProperties();
}
```

| Member of `Accessibility` | Does |
|---|---|
| `Accessibility.active:Boolean` | Whether such a program is running. For the first seconds it can be `false` though it is (static, read only) |
| `Accessibility.updateProperties():void` | Has to be called after changes. Where there is no accessibility it is an `IllegalOperationError` (2014) (static) |
| `Accessibility.sendEvent(source:DisplayObject, childID:uint, eventType:uint, nonHTML:Boolean = false):void` | Tells that something happened, for components (static) |

`AccessibilityImplementation` is the base for components of your own; an object of a class based on
it goes into the component's `accessibilityImplementation`. Its methods are asked by the
reading program, with 0 for the component and other numbers for its parts:

| Member | Gives |
|---|---|
| `get_accRole(childID:uint):uint`, `get_accState(childID:uint):uint` | What it is and how, as numbers of Microsoft's MSAA. Both have to be overridden: errors 2143 and 2144 |
| `get_accName(childID:uint):String`, `get_accValue(childID:uint):String` | The name and the value |
| `getChildIDArray():Array` | The numbers of the parts |
| `accLocation(childID:uint):*` | Where it is: a `Rectangle` or display object |
| `get_accFocus():uint`, `get_accSelection():Array` | Which part has the focus, which are selected |
| `accSelect(operation:uint, childID:uint):void` | Selects |
| `get_accDefaultAction(childID:uint):String`, `accDoDefaultAction(childID:uint):void` | What a click does, by name; does it |
| `isLabeledBy(labelBounds:Rectangle):Boolean` | Whether a text at this place is its name |
| `stub:Boolean`, `errno:uint` | `true` if the component isn't ready for this; 0 |

An object that shows text can implement `ISearchableText`, with `searchText:String`, so that a web
search finds it, and `ISimpleTextSelection`, with `selectionAnchorIndex:int` and
`selectionActiveIndex:int`.

## Input methods for text of your own

An object that takes typing without a `TextField` implements `flash.text.ime.IIMEClient` (10.1), and
gives itself in `ImeEvent.IME_START_COMPOSITION`. It has `compositionStartIndex:int`,
`compositionEndIndex:int`, `selectionAnchorIndex:int`, `selectionActiveIndex:int`,
`verticalTextLayout:Boolean`, `getTextInRange(startIndex:int, endIndex:int):String`,
`getTextBounds(startIndex:int, endIndex:int):Rectangle`,
`selectRange(anchorIndex:int, activeIndex:int):void`, `confirmComposition(text:String = null,
preserveSelection:Boolean = false):void` and `updateComposition(text:String,
attributes:Vector.<CompositionAttributeRange>, compositionStartIndex:int, compositionEndIndex:int):void`.
A `new CompositionAttributeRange(relativeStart:int, relativeEnd:int, selected:Boolean,
converted:Boolean)` is a part of the text that isn't settled yet.

## Sensors

`flash.sensors` is for telephones and tablets (10.1). Both classes have the static `isSupported:Boolean`,
`muted:Boolean` (the user doesn't allow it, read only) and
`setRequestedUpdateInterval(interval:Number):void`, in milliseconds.

| Class | Sends |
|---|---|
| `Accelerometer` | `AccelerometerEvent.UPDATE`: how the device is moved and held |
| `Geolocation` | `GeolocationEvent.UPDATE`: where it is |

On a computer `Accelerometer.isSupported` is `false`, and the desktop's player has no
`Geolocation` at all.
