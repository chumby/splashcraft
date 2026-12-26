# System and Security

The classes in `flash.system`, and `flash.external`. Nearly all their members are static.

## Capabilities

What the player and the computer can do. All are static and read only.

| Property | Is |
|---|---|
| `Capabilities.version:String` | `"WIN 10,2,153,1"`: the system and the player's version |
| `Capabilities.playerType:String` | `"PlugIn"`, `"ActiveX"`, `"StandAlone"`, `"Desktop"` (AIR) or `"External"` (Test Movie) |
| `Capabilities.isDebugger:Boolean` | Whether it is a debug player |
| `Capabilities.manufacturer:String` | Who made the player |
| `Capabilities.os:String`, `Capabilities.language:String` | The operating system; the user's language, `"en"`, `"de"`... |
| `Capabilities.cpuArchitecture:String` | `"x86"`, `"ARM"`, `"PowerPC"`... (10.1) |
| `Capabilities.supports32BitProcesses:Boolean`, `Capabilities.supports64BitProcesses:Boolean` | (10.1) |
| `Capabilities.screenResolutionX:Number`, `Capabilities.screenResolutionY:Number` | The size of the main screen |
| `Capabilities.screenDPI:Number` | Its dots an inch, often just 72 |
| `Capabilities.screenColor:String` | `"color"`, `"gray"` or `"bw"` |
| `Capabilities.pixelAspectRatio:Number` | The shape of a pixel, nearly always 1 |
| `Capabilities.touchscreenType:String` | `TouchscreenType.FINGER`, `STYLUS` or `NONE` (10.1) |
| `Capabilities.hasAudio:Boolean`, `Capabilities.hasMP3:Boolean`, `Capabilities.hasAudioEncoder:Boolean` | Sound; MP3; recording |
| `Capabilities.hasEmbeddedVideo:Boolean`, `Capabilities.hasVideoEncoder:Boolean` | Video; recording |
| `Capabilities.hasStreamingAudio:Boolean`, `Capabilities.hasStreamingVideo:Boolean` | Streams |
| `Capabilities.maxLevelIDC:String` | The highest H.264 level the hardware can play (10) |
| `Capabilities.hasScreenBroadcast:Boolean`, `Capabilities.hasScreenPlayback:Boolean` | Sharing the screen by a media server |
| `Capabilities.hasTLS:Boolean` | Safe connections |
| `Capabilities.hasAccessibility:Boolean`, `Capabilities.hasIME:Boolean`, `Capabilities.hasPrinting:Boolean` | Screen readers; input methods; printing |
| `Capabilities.isEmbeddedInAcrobat:Boolean` | Whether the movie is in a PDF document (10) |
| `Capabilities.avHardwareDisable:Boolean` | Whether cameras and microphones are switched off |
| `Capabilities.localFileReadDisable:Boolean` | Whether reading local files is |
| `Capabilities.serverString:String` | All of these in one text, for sending to a server |

```as3
import flash.system.Capabilities;

var version:Array = Capabilities.version.split(" ")[1].split(",");
trace(int(version[0]) >= 10 ? "new enough" : "too old");
```

```text?output
new enough
```

## System

| Member | Is |
|---|---|
| `System.setClipboard(string:String):void` | Puts a text on the clipboard; from player 10 only in the handler of a click or key. See also [Clipboard](desktop.md#clipboard) |
| `System.totalMemory:uint` | How many bytes the scripts' objects take (read only) |
| `System.totalMemoryNumber:Number`, `System.freeMemory:Number`, `System.privateMemory:Number` | The same as a `Number`; how much of it is free; what the whole program takes (10.1, read only) |
| `System.gc():void` | Clears unused objects from memory; debug players only |
| `System.disposeXML(node:XML):void` | Takes an XML tree apart, so that its memory is free sooner (10.1) |
| `System.useCodePage:Boolean` | Whether text files are in the computer's own encoding instead of Unicode; `false` at first |
| `System.ime:IME` | The object that sends the events of [IME](#ime) (read only) |
| `System.vmVersion:String` | The version of the script engine, as `"1.4 cyclone"` (read only) |
| `System.exit(code:uint):void` | Ends the stand-alone player |
| `System.pause():void`, `System.resume():void` | Stop and go on; debug players only |

Two more members do nothing for a script: `System.nativeConstructionOnly(object:Object):void`, and
`IME.constructOK`, which can only be set.

## Security

| Member | Is |
|---|---|
| `Security.allowDomain(...domains):void` | Lets movies of these domains use this one's objects; `"*"` means all |
| `Security.allowInsecureDomain(...domains):void` | Also movies loaded by HTTP, when this one came by HTTPS |
| `Security.loadPolicyFile(url:String):void` | Reads a policy file that isn't at the usual place |
| `Security.sandboxType:String` | Which rules hold: one of the constants below (read only) |
| `Security.showSettings(panel:String = "default"):void` | Opens the player's settings, at one of `SecurityPanel` |
| `Security.exactSettings:Boolean` | Whether settings and stored data belong to the exact domain, or also to its subdomains; `true` at first |
| `Security.disableAVM1Loading:Boolean` | Whether loading movies of ActionScript 1.0 and 2.0 is an error; `false` at first |

| Constant | The movie |
|---|---|
| `Security.REMOTE` (`"remote"`) | is from a server |
| `Security.LOCAL_WITH_FILE` (`"localWithFile"`) | is on the disk and may read local files, not the network |
| `Security.LOCAL_WITH_NETWORK` (`"localWithNetwork"`) | is on the disk and may read the network, not local files |
| `Security.LOCAL_TRUSTED` (`"localTrusted"`) | is on the disk and trusted by the user; both |
| `Security.APPLICATION` (`"application"`) | is a desktop application (10) |

The choice between the two local ones is in Publish Settings.

A movie can load data from its own domain. From another only if that server has a *policy file* that
says so; without it, a `SecurityErrorEvent.SECURITY_ERROR` comes. Movies, pictures and sounds load
from anywhere, but scripts can't look into them. The player looks for `/crossdomain.xml`:

```text
<cross-domain-policy>
  <allow-access-from domain="www.example.com"/>
  <allow-http-request-headers-from domain="*" headers="X-*"/>
</cross-domain-policy>
```

The constants of `SecurityPanel`: `DEFAULT`, `PRIVACY`, `LOCAL_STORAGE` (`"localStorage"`),
`MICROPHONE`, `CAMERA`, `DISPLAY` and `SETTINGS_MANAGER` (`"settingsManager"`).

## LoaderContext

How [`Loader`](loader.md) loads a movie.

`new LoaderContext(checkPolicyFile:Boolean = false, applicationDomain:ApplicationDomain = null,
securityDomain:SecurityDomain = null)`

| Property | Is |
|---|---|
| `checkPolicyFile:Boolean` | Whether to get another domain's policy file first, needed to draw a picture into a `BitmapData` |
| `applicationDomain:ApplicationDomain` | Where its classes go; see below |
| `securityDomain:SecurityDomain` | `SecurityDomain.currentDomain` lets the loaded movie act as if from this one's domain. Only for movies from a server |
| `allowCodeImport:Boolean` | Whether `loadBytes()` may load something with scripts (10.1); `allowLoadBytesCodeExecution:Boolean` is its older name |
| `parameters:Object` | The variables that the loaded movie finds in its `loaderInfo.parameters` (10.2) |
| `requestedContentParent:DisplayObjectContainer` | Where the loaded movie is put instead of into the `Loader` (10.2) |

`JPEGLoaderContext` extends it with `deblockingFilter:Number`, 0 to 1: how much a strongly compressed
picture is smoothed. Its constructor takes that first (10).

## ApplicationDomain

A set of classes. Each loaded movie gets one of its own, below the one of the movie that loads it:
it sees the classes of that one, but not the other way round. When both have a class of the same
name, the parent's is used.

| Member | Is |
|---|---|
| `ApplicationDomain.currentDomain:ApplicationDomain` | The one this script is in (static, read only) |
| `new ApplicationDomain(parentDomain:ApplicationDomain = null)` | A new one; without a parent it shares no classes but the player's |
| `parentDomain:ApplicationDomain` | (read only) |
| `hasDefinition(name:String):Boolean` | Whether it, or a parent, has a class or function |
| `getDefinition(name:String):Object` | Gets it; a `ReferenceError` (1065) if there is none |
| `domainMemory:ByteArray` | Fast memory for special compilers' code (10) |
| `ApplicationDomain.MIN_DOMAIN_MEMORY_LENGTH:uint` | Its smallest size, 1024 (static, read only, 10) |

```as3
import flash.system.ApplicationDomain;

var here:ApplicationDomain = ApplicationDomain.currentDomain;
if (here.hasDefinition("flash.geom.Point")) {
  var kind:Class = here.getDefinition("flash.geom.Point") as Class;
  trace(new kind(3, 4).length);
}
```

```text?output
5
```

For a library movie load it with `new LoaderContext(false, ApplicationDomain.currentDomain)`: its
classes are then this movie's own. Otherwise get them from
`loader.contentLoaderInfo.applicationDomain`.

## IME

Works with the input method for Chinese, Japanese and Korean. Its members are static; the events
come to `System.ime`.

| Member | Is |
|---|---|
| `IME.enabled:Boolean` | Whether it is on |
| `IME.conversionMode:String` | What it makes: one of `IMEConversionMode` |
| `IME.setCompositionString(composition:String):void` | Sets the text being composed |
| `IME.doConversion():void` | Offers the choices for it |
| `IME.compositionAbandoned():void`, `IME.compositionSelectionChanged(start:int, end:int):void` | Tell it what happened to the text; for text fields made by a script (10.1) |
| `IME.isSupported:Boolean` | Whether it can be used (10.1, read only) |

`IMEConversionMode`: `ALPHANUMERIC_FULL`, `ALPHANUMERIC_HALF`, `CHINESE`, `JAPANESE_HIRAGANA`,
`JAPANESE_KATAKANA_FULL`, `JAPANESE_KATAKANA_HALF`, `KOREAN`, `UNKNOWN`: each is its own name as
text. The event `IMEEvent.IME_COMPOSITION` has the finished `text`.

## ExternalInterface

`flash.external.ExternalInterface` lets the movie and the web page's JavaScript call each other.

```as3
import flash.external.ExternalInterface;

if (ExternalInterface.available) {
  ExternalInterface.addCallback("setScore", setScore);
  var title:String = ExternalInterface.call("function() { return document.title; }");
}

function setScore(score:int):void {
  trace(score);
}
```

In the page: `document.getElementById("movie").setScore(5)`.

| Member | Is |
|---|---|
| `ExternalInterface.available:Boolean` | Whether the page can be reached (read only) |
| `ExternalInterface.call(functionName:String, ...arguments):*` | Calls a function of the page and gives its result; `null` if there is none |
| `ExternalInterface.addCallback(functionName:String, closure:Function):void` | Lets the page call a function of the movie by this name |
| `ExternalInterface.objectID:String` | The movie's `id` in the page, or `null` (read only) |
| `ExternalInterface.marshallExceptions:Boolean` | Whether errors go from one side to the other; `false` at first |

- The page has to allow it: `allowScriptAccess` is `"sameDomain"` if not given, `"always"` or
  `"never"`. If it doesn't, that is a `SecurityError`. Where there is no page it is an `Error` (2067).
- Numbers, texts, booleans, arrays and plain objects pass over, as copies.
- The page can call only after the movie has started: let the movie tell it.

## fscommand

`fscommand(command:String, args:String = ""):void` gives orders to the stand-alone player:

| Command | Argument |
|---|---|
| `"quit"` | |
| `"fullscreen"` | `"true"` or `"false"` |
| `"allowscale"` | `"false"`: always in the original size |
| `"showmenu"` | `"false"`: a short context menu |
| `"trapallkeys"` | `"true"`: the movie gets the player's own shortcuts too |
| `"exec"` | A program in the folder `fscommand` beside a projector |

In a browser it calls the page's function `ID_DoFSCommand(command, args)`, where `ID` is the
movie's `id`. Use `ExternalInterface` instead.

## SystemUpdater

From player 10.1: `new SystemUpdater()` with `update(type:String):void`, for `SystemUpdaterType.DRM`
or `SYSTEM`, and `cancel():void`: brings parts of the player up to date. SplashCraft's own player
hasn't it.
