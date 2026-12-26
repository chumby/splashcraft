# Display objects

[MovieClip](movieclip.md), [Button](button.md), [TextField](textfield.md) and
[Video](video.md#video) have these properties in common. `Video` lacks a few: the ones about the
mouse, the Tab key and quality.

## Place and size

| Property | Is |
|---|---|
| `_x:Number`, `_y:Number` | The place of its registration point in the clip that contains it; `_y` grows downwards |
| `_width:Number`, `_height:Number` | The size as it appears, in pixels of the containing clip. Setting it scales |
| `_xscale:Number`, `_yscale:Number` | The scale in percent; a negative one mirrors |
| `_rotation:Number` | Degrees clockwise, from -180 to 180 |
| `_xmouse:Number`, `_ymouse:Number` | The mouse's place, in the object's own coordinates; read only |

```as
var box:MovieClip = createEmptyMovieClip("box", 1);
box.beginFill(0xFF0000);
box.lineTo(100, 0);
box.lineTo(100, 50);
box.lineTo(0, 50);
box.endFill();

box._xscale = 200;
trace(box._width + " " + box._height);
box._width = 50;
trace(box._xscale);
box._rotation = 270;
trace(box._rotation);
```

```text?output
200 50
50
-90
```

- An empty clip has the size 0, and setting its `_width` does nothing useful.
- `_width` of a turned object is that of the upright box round it.
- Coordinates are kept in twentieths of a pixel, so what you read can differ a little from what
  you set.

## Look

| Property | Is |
|---|---|
| `_alpha:Number` | How opaque it is, 0 to 100 |
| `_visible:Boolean` | Whether it is shown. A hidden one also ignores the mouse |
| `blendMode:Object` | How its colours mix with those behind (player 8); see below |
| `filters:Array` | Its [filters](filters.md) (player 8) |
| `cacheAsBitmap:Boolean` | Keep a picture of it instead of drawing it each time (player 8) |
| `scale9Grid:Rectangle` | The middle part that alone stretches when it is scaled (player 8); see [Rectangle](geometry.md#rectangle) |

At `_alpha` 0 a clip still reacts to clicks and still costs time to draw; `_visible = false` avoids
both.

`cacheAsBitmap` speeds up something complicated that moves without turning, scaling or changing.
For anything that does change it makes things slower. An object with filters is always cached.

### Blend modes

A name or its number:

| | | | |
|---|---|---|---|
| 1 `"normal"` | 2 `"layer"` | 3 `"multiply"` | 4 `"screen"` |
| 5 `"lighten"` | 6 `"darken"` | 7 `"difference"` | 8 `"add"` |
| 9 `"subtract"` | 10 `"invert"` | 11 `"alpha"` | 12 `"erase"` |
| 13 `"overlay"` | 14 `"hardlight"` | | |

`"alpha"` and `"erase"` work only inside a clip that has `"layer"`. Reading gives the name.

```as
var c:MovieClip = createEmptyMovieClip("c", 1);
c.blendMode = 3;
trace(c.blendMode);
```

```text?output
multiply
```

## Names

| Property | Is |
|---|---|
| `_name:String` | The instance name |
| `_parent:MovieClip` | The clip that contains it |
| `_target:String` | Its path with slashes, `"/car/wheel"` |
| `_url:String` | The address its movie or picture was loaded from |

## Mouse and keyboard

| Property | Is |
|---|---|
| `enabled:Boolean` | Whether it reacts to the mouse as a button (not for text fields) |
| `useHandCursor:Boolean` | Whether the hand shows over it (not for text fields) |
| `trackAsMenu:Boolean` | Whether it gets the release of a press that began on another button, as in menus (not for text fields) |
| `tabEnabled:Boolean` | Whether the Tab key reaches it |
| `tabIndex:Number` | Its place in the order of the Tab key. Once one object has a number, only those with one are reached |
| `_focusrect:Boolean` | Whether it shows the yellow box when the Tab key reaches it |
| `menu:ContextMenu` | Its own [context menu](contextmenu.md) |

`getDepth():Number` gives an object's depth: which one lies in front of which. See
[Depths](movieclip.md#depths).

`_quality`, `_highquality` and `_soundbuftime` can be read and set through any object as well, but
hold for the whole movie; see [Global properties](functions.md#global-properties).
