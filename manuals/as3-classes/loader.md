# Loading Movies and Pictures

`flash.display.Loader` loads a movie (SWF) or a picture (JPEG, PNG, GIF) and holds it. It is a
display object: add it to the display list and what arrives is seen there.

```as3
import flash.display.*;
import flash.events.*;
import flash.net.URLRequest;

var loader:Loader = new Loader();
loader.contentLoaderInfo.addEventListener(Event.COMPLETE, onLoaded);
loader.contentLoaderInfo.addEventListener(IOErrorEvent.IO_ERROR, onError);
loader.load(new URLRequest("photo.jpg"));
addChild(loader);

function onLoaded(event:Event):void {
  if (loader.content is Bitmap) Bitmap(loader.content).smoothing = true;
  trace(loader.content.width, loader.content.height);
}
function onError(event:IOErrorEvent):void {
  trace(event.text);
}
```

**The events come from `contentLoaderInfo`, not from the loader.** Text and data are loaded with
`URLLoader` instead.

## Loader

| Member | Is |
|---|---|
| `new Loader()` | An empty one |
| `load(request:URLRequest, context:LoaderContext = null):void` | Begins to load. What was in it before is taken away |
| `loadBytes(bytes:ByteArray, context:LoaderContext = null):void` | The same from data that is there already. It too is ready only later, at `Event.COMPLETE` |
| `close():void` | Breaks off the load |
| `unload():void` | Takes the content away. It is freed only if nothing else holds it: a script, a listener, a running sound |
| `unloadAndStop(gc:Boolean = true):void` | The same, and first stops its timelines, sounds, timers and listeners on the stage (10) |
| `content:DisplayObject` | What was loaded: a `Bitmap`, the main class of a movie, or `null` (read only) |
| `contentLoaderInfo:LoaderInfo` | About the file (read only) |
| `uncaughtErrorEvents:UncaughtErrorEvents` | Errors in the loaded movie: see [Events](events.md#uncaughterrorevents) (10.1) |

A loader has just that one child. `addChild()`, `addChildAt()`, `removeChild()`, `removeChildAt()`
and `setChildIndex()` are errors (2069). To keep the content without the loader, add `content`
elsewhere.

The events, in this order: `Event.OPEN`, `ProgressEvent.PROGRESS` again and again,
`HTTPStatusEvent.HTTP_STATUS`, `Event.INIT` when the first frame is there, `Event.COMPLETE` when all
is; `Event.UNLOAD` on taking it away.

## LoaderInfo

Of a loader's `contentLoaderInfo`, or any display object's `loaderInfo`: about the file it came from.
All are read only. Only the player sends its events: `dispatchEvent()` is an error.

| Member | Is |
|---|---|
| `url:String` | Where the file is |
| `loaderURL:String` | The movie that loaded it |
| `parameters:Object` | The variables given to the movie, by the page (`FlashVars`) or after `?` in the address. All are texts |
| `bytesLoaded:uint`, `bytesTotal:uint` | How much has arrived |
| `content:DisplayObject`, `loader:Loader` | What was loaded and by which loader; `loader` is `null` for the main movie |
| `contentType:String` | `"application/x-shockwave-flash"`, `"image/jpeg"`, `"image/png"` or `"image/gif"` |
| `width:int`, `height:int` | The size the file says it has |
| `frameRate:Number`, `swfVersion:uint`, `actionScriptVersion:uint` | Of a movie. The last is a constant of `ActionScriptVersion`: `ACTIONSCRIPT2` for 1.0 and 2.0, or `ACTIONSCRIPT3` |
| `applicationDomain:ApplicationDomain` | Where its classes are |
| `bytes:ByteArray` | The file itself |
| `sameDomain:Boolean`, `childAllowsParent:Boolean`, `parentAllowsChild:Boolean` | Whether the two movies may use each other |
| `isURLInaccessible:Boolean` | Whether `url` isn't the whole truth, for reasons of security (10.1) |
| `sharedEvents:EventDispatcher` | Something both movies can send events through, though they may not use each other |
| `uncaughtErrorEvents:UncaughtErrorEvents` | Errors in this movie (10.1) |
| `LoaderInfo.getLoaderInfoByDefinition(object:Object):LoaderInfo` | Of the file an object's class is from |

```as3
var given:Object = root.loaderInfo.parameters;
var user:String = given.user || "nobody";
trace(user, root.loaderInfo.actionScriptVersion);
```

```text?output
nobody 3
```

`SWFVersion` has a constant for each file version up to 11: `FLASH1`, `FLASH2`, `FLASH3`, `FLASH4`,
`FLASH5`, `FLASH6`, `FLASH7`, `FLASH8`, `FLASH9`, `FLASH10`, `FLASH11`.

## Working with a loaded movie

Its functions and variables are reached through `content`, which has no known type:

```as3
import flash.display.Loader;
import flash.events.Event;

function onReady(event:Event):void {
  var game:Object = event.target.content;
  game.start();
}
```

Wait for `Event.COMPLETE` first. Two movies that have a class of the same name share the one that was
there first, unless the `LoaderContext` says otherwise.

## AVM1Movie

A loaded movie in ActionScript 1.0 or 2.0 is an `AVM1Movie`. It is shown and can be moved, but
scripts can't reach into it; `LocalConnection` can carry messages between the two. Its methods
`call(functionName:String, ...rest):*` and `addCallback(functionName:String, closure:Function):void`
are for such movies made with special components.

## NativeMenu and NativeMenuItem

`NativeMenu`, and `NativeMenuItem` with `enabled:Boolean`, are the classes `ContextMenu` and
`ContextMenuItem` are made from. By themselves they are for desktop applications.
