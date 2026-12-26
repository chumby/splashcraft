# Rarely needed

The compiler knows some names that ordinary movies have no use for. They are here so that you can
tell what they are when you meet them. Don't build on them: many exist only in certain players.

## Undocumented functions

| Name | Is |
|---|---|
| `ASSetPropFlags(object:Object, names:Object, set:Number, clear:Number)` | Protects properties: 1 hides them from `for..in`, 2 keeps them from `delete`, 4 from being set; add these up. `names` is a list with commas, an array, or `null` for all |
| `ASnative(category:Number, index:Number):Function` | One of the player's built-in functions by number |
| `showRedrawRegions(on:Boolean, color:Number)` | In a debug player, frames what is drawn anew |

```as
var o = {a: 1, b: 2};
ASSetPropFlags(o, "a", 1);
for (var name in o) trace(name);
trace(o.a);
```

```text?output
b
1
```

## In the authoring tool only

`CustomActions` manages extra entries of the Actions panel. It works in movies used as panels,
nowhere else.

| Member | Is |
|---|---|
| `CustomActions.install(name:String, data:String):Boolean` | Adds a file of entries |
| `CustomActions.uninstall(name:String):Boolean` | Removes one |
| `CustomActions.list():Array`, `CustomActions.get(name:String):String` | The names; the contents of one |

## On devices only

Players for phones had more. On a computer these are `undefined`.

- `ExtendedKey`, the soft keys of a phone: `ExtendedKey.SOFT1`, `ExtendedKey.SOFT2`,
  `ExtendedKey.SOFT3`, `ExtendedKey.SOFT4`, `ExtendedKey.SOFT5`, `ExtendedKey.SOFT6`,
  `ExtendedKey.SOFT7`, `ExtendedKey.SOFT8`, `ExtendedKey.SOFT9`, `ExtendedKey.SOFT10`,
  `ExtendedKey.SOFT11`, `ExtendedKey.SOFT12`.
- In `System.capabilities`: `has4WayKeyAS`, `hasCMIDI`, `hasCompoundSound`, `hasDataLoading`,
  `hasEmail`, `hasMappableSoftKeys`, `hasMFI`, `hasMIDI`, `hasMMS`, `hasMouse`,
  `hasQWERTYKeyboard`, `hasSharedObjects`, `hasSMAF`, `hasSMS`, `hasStylus`, `hasXMLSocket`,
  `softKeyCount`, `screenOrientation`, `input`, and the lists `MIMETypes`, `audioMIMETypes`,
  `imageMIMETypes`, `videoMIMETypes`.
- `Date.getLocaleLongDate()`, `Date.getLocaleShortDate()`, `Date.getLocaleTime()`: the date and
  time in the user's own form.
- `Video.play()`, `Video.pause()`, `Video.resume()`, `Video.stop()`, `Video.close()`: videos
  played by the device.

## Declared, but not in every player

The compiler accepts these, though they may be missing when the movie runs.

| Name | Is |
|---|---|
| `String.replace(what:String, by:String)`, `String.endswith(text:String)` | Not in the usual players; use `split()` and `join()`, or `substr()` |
| `Sound.getDuration()`, `Sound.setDuration()`, `Sound.getPosition()`, `Sound.setPosition()` | The functions behind `duration` and `position` |
| `Sound.ID3` | An older spelling of `id3` |
| `XML.getRequestHeader()`, `XML.getRequestHeaders()`, `XML.getResponseHeader()`, `XML.getResponseHeaders()`, `XML.getResponseBody()` | HTTP details |
| `XMLNode.indexOf()` | A node's place among its siblings |
| `XMLNode.addTreeNode()`, `XMLNode.addTreeNodeAt()`, `XMLNode.getTreeNodeAt()`, `XMLNode.removeTreeNode()`, `XMLNode.removeTreeNodeAt()` | Added by the Tree component |
| `XMLNode.addMenuItem()`, `XMLNode.addMenuItemAt()`, `XMLNode.getMenuItemAt()`, `XMLNode.removeMenuItem()`, `XMLNode.removeMenuItemAt()` | Added by the Menu component |
| `SharedObject.deleteAll()`, `SharedObject.getDiskUsage()`, `SharedObject.getMaxSize()` | Stored data of a whole address |
| `SharedObject.addListener()`, `SharedObject.removeListener()` | On devices |
| `NetStream.onResult()` | A handler for answers |
| `Camera.nativeModes` | The sizes a camera has by itself |
| `Accessibility.sendEvent()` | Tells a screen reader about an event; used by components |
| `System.security.escapeDomain()` | A domain as text for an address |
| `MovieClip.tooltipText` | Nothing in the usual players |
| `MovieClip.valueOf()` | The clip itself |
| `TextRenderer.displayMode` | How letters are smoothed: `"default"`, `"lcd"` or `"crt"` (player 9) |
