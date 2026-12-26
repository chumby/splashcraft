# ActionScript 3.0 Classes and Functions

What the player supplies to scripts in ActionScript 3.0. The language itself is in the
[ActionScript 3.0 Language Reference](../as3-language/index.md).

It has every class of player 10.2, and `fl.transitions`, which is compiled into the movie.

## Chapters

**The language's own**

1. [Functions](functions.md): `trace`, `parseInt`, `getTimer`, `setTimeout`...
2. [Array](array.md)
3. [Vector](vector.md)
4. [String](string.md)
5. [RegExp](regexp.md): searching with patterns
6. [Numbers and Math](numbers.md): `Number`, `int`, `uint`, `Boolean`, `Math`
7. [Date](date.md)
8. [Object, Function and Class](object.md): with `Dictionary` and `Proxy`
9. [Errors](errors.md)
10. [XML](xml.md): `XML`, `XMLList`, `Namespace`, `QName`
11. [ByteArray](bytearray.md): binary data
12. [Timer](timer.md)

**What is on the screen**

13. [Events](events.md): listeners, `Event`, `EventDispatcher`
14. [Kinds of Event](event-types.md): mouse, keys, loading and all the others
15. [Display Objects](display.md): `DisplayObject`, `DisplayObjectContainer`, `Shape`
16. [Sprites, Clips and Buttons](movieclip.md): `Sprite`, `MovieClip`, `SimpleButton`
17. [The Stage](stage.md)
18. [Drawing](graphics.md): `Graphics`
19. [Bitmaps](bitmaps.md): `Bitmap`, `BitmapData`
20. [Geometry](geometry.md): `Point`, `Rectangle`, `Matrix`, `Transform`, `ColorTransform`
21. [3D](geom3d.md): `Matrix3D`, `Vector3D`, perspective
22. [Loading Movies and Pictures](loader.md): `Loader`, `LoaderInfo`
23. [Shaders](shader.md)
24. [TextField](textfield.md)
25. [Fonts and Formats](text.md): `TextFormat`, `StyleSheet`, `Font`
26. [Filters](filters.md)
27. [Loading Data](loading.md): `URLLoader`, `URLRequest`, `FileReference`
28. [Stored Data and Connections](connections.md): `SharedObject`, `LocalConnection`, `Socket`
29. [Sound](sound.md), and the microphone
30. [Video and Cameras](video.md)
31. [System and Security](system.md): `Capabilities`, `ApplicationDomain`, `ExternalInterface`
32. [Between Players](peers.md): `NetGroup`
33. [Keyboard, Mouse and Menus](ui.md)

**Less often needed**

34. [Moving by Script](transitions.md): `Tween`, `TransitionManager`
35. [Clipboard, Printing and Accessibility](desktop.md)
36. [Numbers, Dates and Words of Other Languages](globalization.md)
37. [The Text Engine](textengine.md): `flash.text.engine`
38. [The Old XML Classes](oldxml.md): `XMLDocument`, `XMLNode`
39. [Looking for Faults](testing.md): `flash.sampler`, `flash.automation`
40. [In the Authoring Program](authoring.md): `MMExecute`
41. [Protected Video](drm.md)

## How to read it

Members are listed as they are declared: `indexOf(value:*, from:int = 0):int` takes a value and,
if you like, a number, and gives a number. `...` stands for any number of further arguments.
*Static* members belong to the class: `Math.round(2.5)`. The others belong to an object:
`name.length`. A property that is *read only* can't be set.

The classes are those of player 10.2. A number in the text says from which player version
something is there, if later than 9.

Classes in packages, such as `flash.utils.ByteArray`, need an `import` in a class file. In a frame
script the player's classes can be used without one.
