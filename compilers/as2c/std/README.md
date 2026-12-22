# Built-in class declarations

Original intrinsic declarations of the SWF Player ActionScript 2.0 API, written for
as2c from the public API (MIT OR Apache-2.0). They carry types only, no code.

- `std/` is the SWF Player 7 API, which is also used for SWF Player 6 targets.
  It has one file per class, with nested names as folders (`System/capabilities.as`,
  `TextField/StyleSheet.as`). It also has `toplevel.as`, which declares the global functions
  and properties.
- `std8/` holds only what is new or changed in SWF Player 8. Changed classes are full
  copies: MovieClip, Button, TextField, TextFormat, Key, Stage, XML, XMLNode, LoadVars,
  MovieClipLoader, Sound, NetStream, System.capabilities, System.security and toplevel. The new
  packages are `flash.display`, `flash.geom`, `flash.filters`, `flash.external`, `flash.net`
  and `flash.text`.
- `std9/` and `std10/` hold what SWF Players 9 and 10 add for ActionScript 2.0, again as
  full copies: Stage, MovieClip, BitmapData, FileReference and TextRenderer; Microphone,
  NetConnection, NetStream and XMLSocket.
- `stdext/` holds what the legacy authoring tool and SWF Lite declare beyond
  the plain player API. For now that is `SharedObject` with the SWF Lite static
  `addListener` / `removeListener` / `getMaxSize`.

Lookup order: `stdext/` first, then `std10/`, `std9/` and `std8/` when the target is SWF 10, 9
or 8 or later, then `std/`.
The first file found wins. Files are never merged.

## Conventions

- Event handlers are declared as methods with their documented arguments everywhere, for
  example `function onPress():Void;`, `function onLoad(success:Boolean):Void;` and
  `function onEnterFrame():Void;`. The type checker accepts assigning a function to a method
  slot, so `mc.onPress = function () {...}` and subclass overrides both check. Handlers
  that live only on listener objects, such as `Key` or `Stage.onResize`, are not declared.
- Built-in properties are plain `var`s; there are no getters or setters.
- Optional and variable arguments are declared as ordinary parameters. A function that only
  takes variable arguments, such as `setInterval` or `String.fromCharCode`, has no parameters.
  Parameters that accept several types are typed `Object`.
- Classes that are dynamic in the player are `intrinsic dynamic class`: Object, Array,
  Function, MovieClip, Button, TextField, XML, XMLNode, XMLSocket, LoadVars, LocalConnection,
  NetConnection, NetStream, SharedObject, ContextMenu and ContextMenuItem.
