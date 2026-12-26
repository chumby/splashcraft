# TextField

Text that a script can read and change: *dynamic* text, or *input* text that the user can type in.
It is made in the authoring tool, where it needs an instance name, or by a script:

```as
var title:TextField = createTextField("title_txt", 1, 10, 20, 200, 30);
title.text = "Hello";
trace(title_txt.text + " " + title_txt.length);
```

```text?output
Hello 5
```

Place, size, focus and the rest are among the [display properties](display.md). `_width` and
`_height` change the box, not the size of the letters.

(Before player 8 `createTextField()` gives nothing back; use the field by its name.)

## Text

| Member | Is |
|---|---|
| `text:String` | The plain text |
| `htmlText:String` | The text with tags; see [HTML](#html) |
| `html:Boolean` | Whether `htmlText` is taken as tags |
| `length:Number` | The number of characters (read only) |
| `replaceText(begin:Number, end:Number, text:String)` | Puts a text in the place of the characters from `begin` up to `end` |
| `replaceSel(text:String)` | Puts a text in the place of what is selected |
| `variable:String` | A timeline variable the field always shows; an older way, best left alone |
| `removeTextField()` | Removes a field made by a script |

Adding with `field.text += "more"` gets slow for long texts, as all is laid out again; `replaceText`
at the end doesn't have that problem.

## Look

| Property | At first | Is |
|---|---|---|
| `textColor:Number` | 0 | The colour of all the text |
| `background:Boolean`, `backgroundColor:Number` | `false`, white | A ground |
| `border:Boolean`, `borderColor:Number` | `false`, black | A frame |
| `autoSize:Object` | `"none"` | The box follows the text: `"left"` (or `true`), `"center"`, `"right"` say which side stays |
| `multiline:Boolean` | `false` | Whether the user can type line breaks |
| `wordWrap:Boolean` | `false` | Whether lines break at the box's edge |
| `embedFonts:Boolean` | `false` | Whether to use only fonts in the movie; see [Fonts](#fonts) |
| `password:Boolean` | `false` | Shows asterisks |
| `condenseWhite:Boolean` | `false` | HTML text: several spaces count as one |
| `textWidth:Number`, `textHeight:Number` | | The size of the text itself (read only); the box needs 4 more each way |

From player 8:

| Property | At first | Is |
|---|---|---|
| `antiAliasType:String` | `"normal"` | `"advanced"` makes small text clearer; for embedded fonts |
| `gridFitType:String` | `"pixel"` | With that: `"none"`, `"pixel"` or `"subpixel"` |
| `sharpness:Number` | 0 | With that: -400 to 400 |
| `thickness:Number` | 0 | With that: -200 to 200 |

## Formatting

Letters get their font, size and so on from [`TextFormat`](text.md#textformat) objects.

| Method | Does |
|---|---|
| `setTextFormat([begin:Number], [end:Number], format:TextFormat)` | Formats all the text, one character, or from `begin` up to `end` |
| `getTextFormat([begin:Number], [end:Number]):TextFormat` | The format there; `null` for what isn't the same throughout |
| `setNewTextFormat(format:TextFormat)` | The format for text put in from now on |
| `getNewTextFormat():TextFormat` | That format |
| `styleSheet:StyleSheet` | A [style sheet](text.md#stylesheet) for HTML text |
| `TextField.getFontList():Array` | The fonts on the user's computer (static) |

```as
var t:TextField = createTextField("t", 1, 0, 0, 200, 50);
var big:TextFormat = new TextFormat();
big.size = 20;

t.text = "one two";
t.setTextFormat(0, 3, big);
trace(t.getTextFormat(0, 3).size);

t.text = "new text";
trace(t.getTextFormat().size);
t.setNewTextFormat(big);
t.text = "newer text";
trace(t.getTextFormat().size);
```

```text?output
20
12
20
```

`setTextFormat()` formats what is there. Setting `text` afterwards brings the format for new text
back, so call `setNewTextFormat()` first, or `setTextFormat()` each time.

### Fonts

Without embedding, the field uses the user's fonts: one that isn't there is replaced, and the
field can't be turned or made transparent. With `embedFonts = true` a font must be in the movie,
either embedded by a field that uses it or as a font symbol in the library with a linkage
identifier, whose name then goes in `TextFormat.font`. If it isn't, the field shows nothing.

## HTML

```as
var t:TextField = createTextField("t", 1, 0, 0, 300, 100);
t.multiline = true;
t.html = true;
t.htmlText = "Plain, <b>bold</b> and a <a href=\"http://example.com/\">link</a>";
trace(t.text);
```

```text?output
Plain, bold and a link
```

| Tag | |
|---|---|
| `<b>`, `<i>`, `<u>` | Bold, italic, underlined |
| `<br>`, `<p align="left">` | Line break, paragraph (`center`, `right`, `justify`) |
| `<font face="..." size="..." color="#RRGGBB">` | |
| `<a href="..." target="...">` | A link. It isn't underlined by itself. `asfunction:name,value` calls a function |
| `<li>` | An item with a bullet |
| `<img src="..." width="..." height="..." align="..." hspace="..." vspace="..." id="...">` | A picture, movie or library symbol |
| `<span class="...">` | With a style sheet |
| `<textformat blockindent="..." indent="..." leading="..." leftmargin="..." rightmargin="..." tabstops="...">` | |

Other tags are ignored. Reading `htmlText` gives the player's own version of it, with every format
written out. `&lt;`, `&gt;`, `&amp;`, `&quot;`, `&apos;` and `&nbsp;` stand for the characters.

## Input

| Property | At first | Is |
|---|---|---|
| `type:String` | `"dynamic"` | `"input"` lets the user type |
| `selectable:Boolean` | `true` | Whether the user can select |
| `maxChars:Number` | `null` | How many characters the user can type |
| `restrict:String` | `null` | Which characters the user can type |

`restrict` lists the characters: `"0-9"`, `"A-Z a-z"`. What follows a `^` is excluded: `"^0-9"`
allows all but digits. `\\-`, `\\^` and `\\\\` in a script stand for these signs themselves.
Neither limit holds for scripts.

What the user types is always text. Convert it before calculating: `Number(age_txt.text)`.

## Scrolling

| Property | Is |
|---|---|
| `scroll:Number` | The line at the top, from 1. Set it to scroll |
| `maxscroll:Number` | The largest useful `scroll` (read only) |
| `bottomScroll:Number` | The last line that shows (read only) |
| `hscroll:Number`, `maxhscroll:Number` | The same sideways, in pixels from 0 |
| `mouseWheelEnabled:Boolean` | Whether the mouse wheel scrolls it; `true` at first |

To show the end of a growing text: `t.scroll = t.maxscroll`.

## Events

| Handler | Is called |
|---|---|
| `onChanged(field:TextField)` | The user has changed the text. Changes by a script don't count |
| `onScroller(field:TextField)` | It has scrolled |
| `onSetFocus(old:Object)`, `onKillFocus(new:Object)` | It gets, loses the keyboard focus |

`addListener(listener:Object):Boolean` and `removeListener(listener:Object):Boolean` let
[other objects](listeners.md) hear the first two.
