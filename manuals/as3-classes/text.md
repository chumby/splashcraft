# Fonts and Formats

The classes in `flash.text` that go with a [TextField](textfield.md).

## TextFormat

A set of formats. In a new one everything is `null`, which means "leave as it is":

```as3
import flash.text.*;

var format:TextFormat = new TextFormat("Arial", 14, 0xFF0000);
format.align = TextFormatAlign.CENTER;
trace(format.font, format.size, format.align, format.bold);

var field:TextField = new TextField();
field.defaultTextFormat = format;
field.text = "Red";
trace(field.getTextFormat().size, field.getTextFormat().bold);
```

```text?output
Arial 14 center null
14 false
```

`new TextFormat(font:String = null, size:Object = null, color:Object = null, bold:Object = null,
italic:Object = null, underline:Object = null, url:String = null, target:String = null,
align:String = null, leftMargin:Object = null, rightMargin:Object = null, indent:Object = null,
leading:Object = null)`

Numbers and yes-or-no values have the type `Object`, so that they can be `null`.

| Property | Is |
|---|---|
| `font:String` | The font's name; `"_sans"`, `"_serif"` and `"_typewriter"` are there everywhere |
| `size:Object` | In pixels, a whole number; 12 in a new field |
| `color:Object` | As `0xRRGGBB` |
| `bold:Object`, `italic:Object`, `underline:Object` | |
| `kerning:Object` | Whether pairs of letters move together; embedded fonts |
| `letterSpacing:Object` | Extra pixels between letters, also in fractions |
| `url:String`, `target:String` | The address of a link, and the window for it |
| `align:String` | `TextFormatAlign.LEFT`, `CENTER`, `RIGHT` or `JUSTIFY`; other words are an `ArgumentError` (2008) |
| `leftMargin:Object`, `rightMargin:Object` | In pixels |
| `indent:Object` | Of a paragraph's first line |
| `blockIndent:Object` | Of all lines |
| `leading:Object` | Extra pixels between lines |
| `bullet:Object` | A bullet before each paragraph |
| `tabStops:Array` | Places of the tab stops, in pixels |
| `display:String` | `TextFormatDisplay.BLOCK` or `INLINE`; for style sheets |

Changing the object changes no field until it is applied again. A field gives you copies:
`field.defaultTextFormat.size = 20` does nothing.

## Font

Without embedding, a field uses the user's fonts. One that isn't there is replaced, and in players
before 10 such text can't be turned or made transparent. With `embedFonts = true` the field uses
fonts in the movie only; if the font isn't there, it shows nothing. A font gets into the movie when
a field with it is set to embed, or as a font symbol in the library with a class.

| Member | Is |
|---|---|
| `fontName:String` | The name to use in `TextFormat.font` (read only) |
| `fontStyle:String` | `FontStyle.REGULAR`, `BOLD`, `ITALIC` or `BOLD_ITALIC` (read only) |
| `fontType:String` | `FontType.EMBEDDED`, `FontType.DEVICE`, or `FontType.EMBEDDED_CFF` for the [text engine](textengine.md) (10) (read only) |
| `hasGlyphs(str:String):Boolean` | Whether it has all the characters of a text; `false` for the user's fonts |
| `Font.enumerateFonts(enumerateDeviceFonts:Boolean = false):Array` | The movie's fonts, as `Font` objects; with `true` the user's too (static) |
| `Font.registerFont(font:Class):void` | Makes a font class of a loaded movie usable everywhere (static). Another class is an `ArgumentError` (1508) |

With a font symbol whose class is `Heading`:

```as3?loose
import flash.text.*;

var font:Font = new Heading();
var field:TextField = new TextField();
field.embedFonts = true;
field.defaultTextFormat = new TextFormat(font.fontName, 24);
field.text = "Embedded";
```

## StyleSheet

Styles for HTML text by tag and class, as in web pages.

```as3
import flash.text.*;

var styles:StyleSheet = new StyleSheet();
styles.parseCSS("p { font-size: 12px; color: #333333; } .big { font-size: 24px; }");
styles.setStyle("a:hover", {textDecoration: "underline"});
trace(styles.getStyle(".big").fontSize);

var field:TextField = new TextField();
field.multiline = true;
field.styleSheet = styles;
field.htmlText = "<span class='big'>Large</span> and small";
trace(field.text, field.getTextFormat(0).size);
```

```text?output
24px
Large and small 24
```

| Member | Does |
|---|---|
| `parseCSS(CSSText:String):void` | Adds styles from a text |
| `setStyle(styleName:String, styleObject:Object):void` | Sets one style; `null` removes it |
| `getStyle(styleName:String):Object` | A copy of a style; an empty object if there is none |
| `styleNames:Array` | All names, in small letters (read only) |
| `clear():void` | Removes all |
| `transform(formatObject:Object):TextFormat` | Turns a style into a `TextFormat`; a class can override it to know more properties |

To read styles from a file, load it with a [`URLLoader`](loading.md) and pass its `data` to
`parseCSS()`.

Names are those of tags (`p`, `a`, `li`, your own), classes (`.big`), and `a:link`, `a:hover`,
`a:active`. These properties are known, in CSS and with capitals for hyphens in script:

`color` (only `#RRGGBB`), `display` (`inline`, `block`, `none`), `font-family`, `font-size`,
`font-style` (`normal`, `italic`), `font-weight` (`normal`, `bold`), `kerning`, `leading`,
`letter-spacing`, `margin-left`, `margin-right`, `text-align`, `text-decoration` (`none`,
`underline`), `text-indent`.

## TextLineMetrics

The measures of a line in pixels, from `field.getLineMetrics(0)`:

| Property | Is |
|---|---|
| `x:Number` | How far from the box's edge the first character is |
| `width:Number`, `height:Number` | The size of the line |
| `ascent:Number`, `descent:Number` | How far letters go above and below the line they stand on |
| `leading:Number` | The space to the next line |

`new TextLineMetrics(x:Number, width:Number, height:Number, ascent:Number, descent:Number,
leading:Number)` makes one, though that is of little use.

## StaticText and TextSnapshot

Static text from the authoring tool is a `flash.text.StaticText`. It can't be made by a script and
has no instance name, but `getChildAt()` finds it. Its `text:String` can be read, not set.

A `TextSnapshot` reads all the static text in a clip. `clip.textSnapshot` gives one. Characters are
numbered from 0 through all of the clip's static text on its present frame.

| Member | Is |
|---|---|
| `charCount:int` | The number of characters (read only) |
| `getText(beginIndex:int, endIndex:int, includeLineEndings:Boolean = false):String` | The text from one place up to another |
| `findText(beginIndex:int, textToFind:String, caseSensitive:Boolean):int` | Where a text occurs, or -1 |
| `setSelected(beginIndex:int, endIndex:int, select:Boolean):void` | Marks characters as selected, or not |
| `getSelected(beginIndex:int, endIndex:int):Boolean` | Whether any of them is |
| `getSelectedText(includeLineEndings:Boolean = false):String` | The selected text |
| `setSelectColor(hexColor:uint = 0xFFFF00):void` | The colour of the marking |
| `hitTestTextNearPos(x:Number, y:Number, maxDistance:Number = 0):Number` | The character at a place, or -1 |
| `getTextRunInfo(beginIndex:int, endIndex:int):Array` | For each character, an object with its place, font and colour |

## TextRenderer

Fine tuning of the advanced anti-aliasing; all members are static.

| Member | Is |
|---|---|
| `TextRenderer.maxLevel:int` | The quality: 3, 4 or 7. 4 at first; 7 is for very uneven letters and costs memory |
| `TextRenderer.displayMode:String` | `TextDisplayMode.DEFAULT`, `LCD` for flat screens, `CRT` for tubes |
| `TextRenderer.antiAliasType:String` | For all text: `"default"` leaves it to each field, `"on"`, `"off"` |
| `TextRenderer.setAdvancedAntiAliasingTable(fontName:String, fontStyle:String, colorType:String, advancedAntiAliasingTable:Array):void` | Sets the cutoffs for a font: `colorType` is `TextColorType.DARK_COLOR` or `LIGHT_COLOR`, and the table holds `CSMSettings` |

`new CSMSettings(fontSize:Number, insideCutoff:Number, outsideCutoff:Number)` has the cutoffs for
one size, in properties of the same names. What lies between two sizes is worked out.

## Words for the properties

Each of these classes has only static constants.

| Class | Constants |
|---|---|
| `AntiAliasType` | `NORMAL`, `ADVANCED` |
| `FontStyle` | `REGULAR`, `BOLD`, `ITALIC`, `BOLD_ITALIC` (`"boldItalic"`) |
| `FontType` | `DEVICE`, `EMBEDDED`, `EMBEDDED_CFF` (`"embeddedCFF"`, 10) |
| `GridFitType` | `NONE`, `PIXEL`, `SUBPIXEL` |
| `TextColorType` | `DARK_COLOR` (`"dark"`), `LIGHT_COLOR` (`"light"`) |
| `TextDisplayMode` | `DEFAULT`, `LCD`, `CRT` |
| `TextFieldAutoSize` | `NONE`, `LEFT`, `CENTER`, `RIGHT` |
| `TextFieldType` | `DYNAMIC`, `INPUT` |
| `TextFormatAlign` | `LEFT`, `CENTER`, `RIGHT`, `JUSTIFY` |
| `TextFormatDisplay` | `INLINE`, `BLOCK` |
| `TextInteractionMode` | `NORMAL`, `SELECTION` (10.2) |

Unless said otherwise the value is the name in small letters: `TextFieldType.INPUT` is `"input"`.

## TextRun

With the undocumented `getTextRuns()` of a field come `TextRun` objects: `beginIndex:int`,
`endIndex:int` and `textFormat:TextFormat`. `TextExtent`, with `width`, `height`, `ascent`,
`descent`, `textFieldWidth` and `textFieldHeight`, is a class nothing uses.
