# Stage and System

All members of these are static, except the handlers.

## Stage

The area the movie is shown in.

```as?part
Stage.scaleMode = "noScale";
Stage.align = "TL";
var listener = new Object();
listener.onResize = function() {
  footer_mc._y = Stage.height - footer_mc._height;
};
Stage.addListener(listener);
listener.onResize();
```

| Member | Is |
|---|---|
| `Stage.scaleMode:String` | `"showAll"` (at first: all is visible), `"noBorder"` (fills the window, cutting off some), `"exactFit"` (stretches) or `"noScale"` |
| `Stage.align:String` | Where the movie sits: `"T"`, `"B"`, `"L"`, `"R"`, `"TL"`, `"TR"`, `"BL"`, `"BR"`, or `""` for the centre |
| `Stage.width:Number`, `Stage.height:Number` | With `"noScale"` the size of the window, else that of the movie (read only) |
| `Stage.showMenu:Boolean` | Whether the context menu has all its items |
| `Stage.addListener(listener:Object)`, `Stage.removeListener(listener:Object):Boolean` | [Listeners](listeners.md) with `onResize()`, called with `"noScale"` only, and `onFullScreen` |

From player 9:

| Member | Is |
|---|---|
| `Stage.displayState:String` | `"normal"` or `"fullScreen"` |
| `Stage.fullScreenSourceRect:Rectangle` | The part of the stage that fills the screen |
| `Stage.fullScreenWidth:Number`, `Stage.fullScreenHeight:Number` | The screen's size (read only) |
| `onFullScreen(full:Boolean)` | A listener's function, called on the change |

Full screen can only be started by a click or key, and the page has to allow it with the parameter
`allowFullScreen`. The Escape key always ends it, and the user can't type.

## System

| Member | Is |
|---|---|
| `System.setClipboard(text:String)` | Puts a text on the clipboard. There is no way to read it |
| `System.showSettings([tab:Number])` | Opens the player's settings: 0 privacy, 1 storage, 2 microphone, 3 camera |
| `System.useCodepage:Boolean` | Whether text files are in the computer's own encoding instead of Unicode; `false` at first |
| `System.exactSettings:Boolean` | Whether settings and stored data belong to the exact domain (`true` from version 7) or also to its subdomains |
| `System.onStatus(info:Object)` | A function you assign; gets the news of all objects without an `onStatus` of their own |

## System.capabilities

What the player and the computer can do. All are read only.

| Property | Is |
|---|---|
| `System.capabilities.version:String` | `"WIN 11,5,502,146"`: the system and the player's version |
| `System.capabilities.playerType:String` | `"PlugIn"`, `"ActiveX"`, `"StandAlone"` or `"External"` (Test Movie) |
| `System.capabilities.os:String` | The operating system |
| `System.capabilities.language:String` | The user's language, `"en"`, `"de"`... |
| `System.capabilities.manufacturer:String` | Who made the player |
| `System.capabilities.screenResolutionX:Number`, `screenResolutionY:Number` | The size of the screen |
| `System.capabilities.screenDPI:Number` | Its dots an inch, often just 72 |
| `System.capabilities.screenColor:String` | `"color"`, `"gray"` or `"bw"` |
| `System.capabilities.pixelAspectRatio:Number` | The shape of a pixel, nearly always 1 |
| `System.capabilities.isDebugger:Boolean` | Whether it is a debug player |
| `System.capabilities.hasAudio:Boolean`, `hasMP3:Boolean`, `hasAudioEncoder:Boolean` | Sound; MP3; recording |
| `System.capabilities.hasEmbeddedVideo:Boolean`, `hasVideoEncoder:Boolean` | Video; recording |
| `System.capabilities.hasStreamingAudio:Boolean`, `hasStreamingVideo:Boolean` | Streams |
| `System.capabilities.hasScreenBroadcast:Boolean`, `hasScreenPlayback:Boolean` | Sharing the screen by a media server |
| `System.capabilities.hasAccessibility:Boolean` | Whether it can talk to screen readers |
| `System.capabilities.hasIME:Boolean` | Whether there is an input method |
| `System.capabilities.hasPrinting:Boolean` | Whether it can print |
| `System.capabilities.avHardwareDisable:Boolean` | Whether cameras and microphones are switched off |
| `System.capabilities.localFileReadDisable:Boolean` | Whether reading local files is |
| `System.capabilities.windowlessDisable:Boolean` | Whether the modes without a window of their own are |
| `System.capabilities.serverString:String` | All of these in one text, for sending to a server |

```as
var version:Array = System.capabilities.version.split(" ")[1].split(",");
trace(Number(version[0]) >= 8 ? "new enough" : "too old");
```

```text?output
new enough
```

## System.security

| Member | Is |
|---|---|
| `System.security.allowDomain(domain:String, [domain...])` | Lets movies of these domains use this one's variables and functions; `"*"` means all |
| `System.security.allowInsecureDomain(domain:String)` | Also movies loaded by HTTP, when this one came by HTTPS |
| `System.security.loadPolicyFile(url:String)` | Reads a policy file that isn't at the usual place |
| `System.security.sandboxType:String` | Which rules hold (player 8): `"remote"`, `"localWithFile"`, `"localWithNetwork"` or `"localTrusted"` |

A *policy file* on a server says which domains may read its data. The player looks for
`/crossdomain.xml`:

```text
<cross-domain-policy>
  <allow-access-from domain="www.example.com"/>
</cross-domain-policy>
```

## System.IME

Works with the input method for Chinese, Japanese and Korean (player 8).

| Member | Is |
|---|---|
| `System.IME.getEnabled():Boolean`, `System.IME.setEnabled(on:Boolean):Boolean` | Whether it is on |
| `System.IME.getConversionMode():String`, `System.IME.setConversionMode(mode:String):Boolean` | What it makes: one of the constants below |
| `System.IME.setCompositionString(text:String):Boolean` | Sets the text being composed |
| `System.IME.doConversion():Boolean` | Offers the choices for it |
| `System.IME.addListener(listener:Object)`, `System.IME.removeListener(listener:Object):Boolean` | [Listeners](listeners.md) with `onIMEComposition(text)` |

`System.IME.ALPHANUMERIC_FULL`, `System.IME.ALPHANUMERIC_HALF`, `System.IME.CHINESE`,
`System.IME.JAPANESE_HIRAGANA`, `System.IME.JAPANESE_KATAKANA_FULL`,
`System.IME.JAPANESE_KATAKANA_HALF`, `System.IME.KOREAN`, `System.IME.UNKNOWN`: each is its own
name as text.

## Accessibility

For screen readers. Names and descriptions are set in the Accessibility panel, or by script in the
object `_accProps` of the movie, a clip, a button or a text field.

| Member | Is |
|---|---|
| `Accessibility.isActive():Boolean` | Whether a screen reader is running. Ask a second or two after the start |
| `Accessibility.updateProperties()` | Makes changes in `_accProps` known |

```as
var play_mc:MovieClip = createEmptyMovieClip("play_mc", 1);
play_mc._accProps = new Object();
play_mc._accProps.name = "Play the film";
if (Accessibility.isActive()) Accessibility.updateProperties();
```

`_accProps` can have `name`, `description`, `shortcut`, `silent`, `forceSimple` and
`noAutoLabeling`.
