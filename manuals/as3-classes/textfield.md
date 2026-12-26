# TextField

`flash.text.TextField` shows text that a script can read and change. It is *dynamic* text, or
*input* text that the user can type in. It comes from the authoring tool, with an instance name, or
from a script:

```as3
import flash.text.TextField;

var title:TextField = new TextField();
title.x = 10;
title.y = 20;
title.width = 200;
title.height = 30;
title.text = "Hello";
addChild(title);
trace(title.text, title.length);
```

```text?output
Hello 5
```

It is an [`InteractiveObject`](display.md), so it has mouse, key and focus events and can be moved
and turned like any other. `width` and `height` change the box, not the size of the letters; at
first both are 100.

## Text

| Member | Is |
|---|---|
| `text:String` | The plain text. `null` is a `TypeError` (2007) |
| `htmlText:String` | The text with tags; see [HTML](#html) |
| `length:int` | The number of characters (read only) |
| `appendText(newText:String):void` | Puts a text at the end; faster than `text += ...` |
| `replaceText(beginIndex:int, endIndex:int, newText:String):void` | Puts a text in the place of the characters from `beginIndex` up to `endIndex` |
| `replaceSelectedText(value:String):void` | Puts a text in the place of the selection; the cursor is then after it |

Characters are numbered from 0. A line break in a field is always `"\r"`, also where the text was
set with `"\n"`:

```as3
import flash.text.TextField;

var field:TextField = new TextField();
field.text = "one\ntwo";
trace(field.text == "one\ntwo", field.text == "one\rtwo");
trace(field.text.split("\r").length);
```

```text?output
false true
2
```

## Look

| Property | At first | Is |
|---|---|---|
| `textColor:uint` | 0 | The colour of all the text, and of text to come |
| `background:Boolean`, `backgroundColor:uint` | `false`, white | A ground |
| `border:Boolean`, `borderColor:uint` | `false`, black | A frame |
| `autoSize:String` | `TextFieldAutoSize.NONE` | The box follows the text: `LEFT`, `CENTER`, `RIGHT` say which side stays |
| `multiline:Boolean` | `false` | Whether the user can type line breaks, and whether HTML text may have several lines |
| `wordWrap:Boolean` | `false` | Whether lines break at the box's edge |
| `embedFonts:Boolean` | `false` | Whether to use only fonts in the movie; see [Fonts](text.md#font) |
| `displayAsPassword:Boolean` | `false` | Shows asterisks; `text` stays readable for scripts |
| `condenseWhite:Boolean` | `false` | HTML text: several spaces count as one |
| `textWidth:Number`, `textHeight:Number` | | The size of the text itself (read only); the box needs 4 more each way |

With `autoSize` on and `wordWrap` too, only the height follows.

For small text in an embedded font:

| Property | At first | Is |
|---|---|---|
| `antiAliasType:String` | `AntiAliasType.NORMAL` | `AntiAliasType.ADVANCED` makes it clearer |
| `gridFitType:String` | `GridFitType.PIXEL` | With that: `NONE`, `PIXEL` for text at the left, `SUBPIXEL` |
| `sharpness:Number` | 0 | With that: -400 to 400 |
| `thickness:Number` | 0 | With that: -200 to 200 |

A word that isn't one of the constants is an `ArgumentError` (2008) for `autoSize` and `type`; for
`antiAliasType` it does nothing.

## Formatting

Letters get their font, size and so on from [`TextFormat`](text.md#textformat) objects.

| Member | Does |
|---|---|
| `defaultTextFormat:TextFormat` | The format for text put in from now on |
| `setTextFormat(format:TextFormat, beginIndex:int = -1, endIndex:int = -1):void` | Formats all the text, one character, or from `beginIndex` up to `endIndex` |
| `getTextFormat(beginIndex:int = -1, endIndex:int = -1):TextFormat` | The format there; `null` for what isn't the same throughout |

```as3
import flash.text.TextField;
import flash.text.TextFormat;

var red:TextFormat = new TextFormat();
red.color = 0xFF0000;

var field:TextField = new TextField();
field.text = "one two";
field.setTextFormat(red, 0, 3);
trace(field.getTextFormat(0, 3).color, field.getTextFormat(4, 7).color, field.getTextFormat().color);

field.text = "new";
trace(field.getTextFormat().color);
field.defaultTextFormat = red;
field.text = "newer";
trace(field.getTextFormat().color);
```

```text?output
16711680 0 null
0
16711680
```

`setTextFormat()` formats what is there; setting `text` afterwards brings the default format back.
So set `defaultTextFormat` *before* the text, or call `setTextFormat()` each time after it. Places
beyond the text are a `RangeError` (2006).

## HTML

```as3
import flash.text.TextField;

var field:TextField = new TextField();
field.multiline = true;
field.htmlText = "Plain, <b>bold</b> and a <a href=\"http://example.com/\">link</a>";
trace(field.text);
```

```text?output
Plain, bold and a link
```

| Tag | |
|---|---|
| `<b>`, `<i>`, `<u>` | Bold, italic, underlined |
| `<br>`, `<p align="left">` | Line break, paragraph (`center`, `right`, `justify`); they need `multiline`. `</p>` puts a line break in the text |
| `<font face="..." size="..." color="#RRGGBB">` | |
| `<a href="..." target="...">` | A link. It isn't underlined by itself |
| `<li>` | An item with a bullet |
| `<img src="..." width="..." height="..." align="..." hspace="..." vspace="..." id="...">` | A picture, a movie, or a class in the library |
| `<span class="...">` | With a style sheet |
| `<textformat blockindent="..." indent="..." leading="..." leftmargin="..." rightmargin="..." tabstops="...">` | |

Other tags are ignored. `&lt;`, `&gt;`, `&amp;`, `&quot;`, `&apos;` and `&nbsp;` stand for the
characters. `getImageReference(id:String):DisplayObject` gives what an `<img>` with an `id` shows:
a `Loader`, or an object of the library's class.

Reading `htmlText` gives the player's own version, with every format written out. That is so for a
field whose `text` was set, too.

An address that begins with `event:` opens no page but sends a `TextEvent.LINK`, whose `text` is
what follows:

```as3
import flash.events.TextEvent;
import flash.text.TextField;

var menu:TextField = new TextField();
menu.htmlText = "<a href='event:start'>Start</a> <a href='event:help'>Help</a>";
menu.addEventListener(TextEvent.LINK, onLink);
addChild(menu);

function onLink(event:TextEvent):void {
  trace(event.text);
}
```

`styleSheet:StyleSheet` is a [style sheet](text.md#stylesheet) for the tags, or `null`. Set it
before `htmlText`. A field that has one can't be changed with `setTextFormat()`,
`defaultTextFormat`, `appendText()`, `replaceText()` or `replaceSelectedText()`: they are an
`Error` (2009). `htmlText` then gives back what it was set to.

## Input

| Property | At first | Is |
|---|---|---|
| `type:String` | `TextFieldType.DYNAMIC` | `TextFieldType.INPUT` lets the user type |
| `selectable:Boolean` | `true` | Whether the user can select and copy |
| `maxChars:int` | 0 | How many characters the user can type; 0 for any number |
| `restrict:String` | `null` | Which characters the user can type |
| `mouseWheelEnabled:Boolean` | `true` | Whether the mouse wheel scrolls it |
| `useRichTextClipboard:Boolean` | `false` | Whether formats are copied and pasted along |
| `textInteractionMode:String` | `TextInteractionMode.NORMAL` | On touch screens `TextInteractionMode.SELECTION` while the user selects (read only; 10.2) |

`restrict` lists the characters: `"0-9"`, `"A-Z a-z"`. What follows a `^` is excluded: `"^0-9"`
allows all but digits. `"\\-"`, `"\\^"` and `"\\\\"` in a script stand for these signs themselves.
Neither limit holds for scripts.

The field sends `Event.CHANGE` after the user has typed something, and `TextEvent.TEXT_INPUT`
before, which `preventDefault()` can stop. Changes by a script send nothing. What was typed is
always text: `Number(age.text)`.

To put the cursor into a field: `stage.focus = field`.

## Selection

| Member | Is |
|---|---|
| `setSelection(beginIndex:int, endIndex:int):void` | Selects from one place up to another; twice the same puts the cursor there |
| `selectionBeginIndex:int`, `selectionEndIndex:int` | Where the selection begins and ends (read only) |
| `caretIndex:int` | Where the cursor is (read only) |
| `selectedText:String` | The selected text (read only) |
| `alwaysShowSelection:Boolean` | Whether it is shown, in grey, while the field has no focus; `false` at first |

```as3
import flash.text.TextField;

var field:TextField = new TextField();
field.text = "abcdefgh";
field.setSelection(2, 5);
trace(field.selectedText);
field.replaceSelectedText("-");
trace(field.text, field.caretIndex);
```

```text?output
cde
ab-fgh 3
```

## Scrolling

| Property | Is |
|---|---|
| `scrollV:int` | The line at the top, from 1. Set it to scroll |
| `maxScrollV:int` | The largest useful `scrollV` (read only) |
| `bottomScrollV:int` | The last line that shows (read only) |
| `scrollH:int`, `maxScrollH:int` | The same sideways, in pixels from 0 |

To show the end of a growing text: `field.scrollV = field.maxScrollV`. Every scrolling, by the user
or a script, sends `Event.SCROLL`.

## Lines and places

Lines are counted from 0, as they show: a paragraph that is wrapped is several lines.

| Member | Is |
|---|---|
| `numLines:int` | How many lines there are, at least 1 (read only) |
| `getLineText(lineIndex:int):String` | The text of a line, with its line break |
| `getLineLength(lineIndex:int):int` | The number of characters, with the line break |
| `getLineOffset(lineIndex:int):int` | The first character's place in the text |
| `getLineMetrics(lineIndex:int):TextLineMetrics` | Its [measures](text.md#textlinemetrics) |
| `getLineIndexOfChar(charIndex:int):int` | The line of a character |
| `getFirstCharInParagraph(charIndex:int):int` | Where the paragraph of a character begins |
| `getParagraphLength(charIndex:int):int` | How long that is |
| `getCharBoundaries(charIndex:int):Rectangle` | Where a character stands in the box; `null` if there is none |
| `getCharIndexAtPoint(x:Number, y:Number):int` | The character at a place of the box |
| `getLineIndexAtPoint(x:Number, y:Number):int` | The line there |

A line that isn't there is a `RangeError` (2006); for a character or a place the answer is -1.

```as3
import flash.text.TextField;

var poem:TextField = new TextField();
poem.text = "one\ntwo\n\nfour";
trace(poem.numLines, poem.getLineText(1).length, poem.getLineOffset(3));
trace(poem.getLineIndexOfChar(5), poem.getLineIndexOfChar(99));
```

```text?output
4 4 9
1 -1
```

## Font check

`TextField.isFontCompatible(fontName:String, fontStyle:String):Boolean` (static, player 10) says
whether a font in the movie, with one of the [styles](text.md#font) of `FontStyle`, can be used by
a field. For a font that isn't there it is `false`.

## Not documented

The class also has `getRawText():String` (the text), `getTextRuns(beginIndex:int = 0, endIndex:int =
2147483647):Array` (a [`TextRun`](text.md#textrun) for each part with a format of its own),
`getXMLText(beginIndex:int = 0, endIndex:int = 2147483647):String` and `insertXMLText(beginIndex:int,
endIndex:int, richText:String, pasting:Boolean = false):void` (text with its formats as XML, as it
goes to the clipboard). The makers of the player never described them; don't rely on them. The last
two are missing in SplashCraft's own player.
