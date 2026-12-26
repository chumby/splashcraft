# ActionScript 2.0 Classes and Functions

What the player supplies to scripts in ActionScript 1.0 and 2.0: its functions, properties and
classes. The language itself is in the
[ActionScript 2.0 Language Reference](../as2-language/index.md).

## Chapters

1. [Functions and global properties](functions.md): `trace`, `gotoAndPlay`, `setInterval`...
2. [Array](array.md)
3. [String](string.md)
4. [Number, Boolean and Math](numbers.md)
5. [Date](date.md)
6. [Object, Function and Error](object.md)
7. [Listeners](listeners.md): `AsBroadcaster` and the objects that work like it
8. [Display objects](display.md): what clips, buttons, text fields and videos share
9. [MovieClip](movieclip.md)
10. [Button](button.md)
11. [TextField](textfield.md)
12. [Text formatting](text.md): `TextFormat`, `StyleSheet`, `TextSnapshot`, `TextRenderer`
13. [Key, Mouse and Selection](input.md)
14. [Color and geometry](geometry.md): `Color`, `Point`, `Rectangle`, `Matrix`, `ColorTransform`,
    `Transform`
15. [BitmapData](bitmapdata.md)
16. [Filters](filters.md)
17. [Loading](loading.md): `MovieClipLoader`, `LoadVars`
18. [XML and XMLSocket](xml.md): with `XMLNode`
19. [Sound](sound.md)
20. [Video, camera and microphone](video.md): `NetConnection`, `NetStream`, `Video`, `Camera`,
    `Microphone`
21. [Stored data and connections](shared.md): `SharedObject`, `LocalConnection`
22. [Stage and System](system.md): with `Accessibility`
23. [Context menus](contextmenu.md)
24. [Files, printing and the page](files.md): `FileReference`, `PrintJob`, `ExternalInterface`
25. [Rarely needed](rare.md): undocumented and device-only members

## How to read it

Members are listed as they are declared: `substr(start:Number, length:Number):String` takes two
numbers and gives a string. Parameters in brackets, `[length:Number]`, can be left out. *Static*
members belong to the class: `Math.round(2.5)`. The others belong to an object: `name.length`.

A name that begins with `on` is a *handler*: a function the player calls if you assign one.

A number in the text says from which player version something is there, if later than 7. A movie
has to be published for that version as well.

Classes in packages, such as `flash.geom.Point`, need an `import` or their full name.
