# Text formatting

## TextFormat

A set of formats for a [TextField](textfield.md#formatting). In a new one everything is `null`,
which means "leave as it is":

```as
var f:TextFormat = new TextFormat("Arial", 14, 0xFF0000);
f.align = "center";
trace(f.font + " " + f.size + " " + f.align + " " + f.bold);
```

```text?output
Arial 14 center null
```

`new TextFormat([font], [size], [color], [bold], [italic], [underline], [url], [target], [align],
[leftMargin], [rightMargin], [indent], [leading])`

| Property | Is |
|---|---|
| `font:String` | The font's name; `"_sans"`, `"_serif"` and `"_typewriter"` are there everywhere |
| `size:Number` | In points |
| `color:Number` | As `0xRRGGBB` |
| `bold:Boolean`, `italic:Boolean`, `underline:Boolean` | |
| `kerning:Boolean` | Whether pairs of letters move together; embedded fonts (player 8) |
| `letterSpacing:Number` | Extra pixels between letters (player 8) |
| `url:String`, `target:String` | The address of a link, and the window for it |
| `align:String` | `"left"`, `"center"`, `"right"`; `"justify"` from player 8 |
| `leftMargin:Number`, `rightMargin:Number` | In pixels |
| `indent:Number` | Of a paragraph's first line |
| `blockIndent:Number` | Of all lines |
| `leading:Number` | Extra pixels between lines |
| `bullet:Boolean` | A bullet before each paragraph |
| `tabStops:Array` | Places of the tab stops, in pixels |
| `getTextExtent(text:String, [width:Number]):Object` | How large a text would be |

The last gives an object with `width`, `height`, `ascent`, `descent`, `textFieldWidth` and
`textFieldHeight`; the last two are the size a field needs.

Changing the object changes no field until it is applied again.

## StyleSheet

Styles for HTML text by tag and class, as in web pages. The class's full name is
`TextField.StyleSheet`.

```as
var styles:TextField.StyleSheet = new TextField.StyleSheet();
styles.parseCSS("p { font-size: 12px; color: #333333; } .big { font-size: 24px; }");
styles.setStyle("a:hover", {textDecoration: "underline"});
trace(styles.getStyle(".big").fontSize);

var t:TextField = createTextField("t", 1, 0, 0, 200, 100);
t.html = true;
t.styleSheet = styles;
t.htmlText = "<p><span class='big'>Large</span> and small</p>";
trace(t.text);
```

```text?output
24px
Large and small
```

| Member | Does |
|---|---|
| `new TextField.StyleSheet()` | Makes an empty one (`StyleSheet()` is the constructor) |
| `parseCSS(css:String):Boolean` | Reads styles from a text; `false` if it can't |
| `load(url:String):Boolean` | Loads them from a file; then comes `onLoad` |
| `onLoad(success:Boolean)` | Called when that has ended |
| `setStyle(name:String, style:Object)` | Sets one style; `null` removes it |
| `getStyle(name:String):Object` | A style as an object |
| `getStyleNames():Array` | All names |
| `clear()` | Removes all |
| `transform(style:Object):TextFormat` | Turns a style into a `TextFormat`; a class can override it to know more properties |

Names are those of tags (`p`, `a`, `li`, your own), classes (`.big`), and `a:link`, `a:hover`,
`a:active`. These properties are known, in CSS and with capitals for hyphens in script:

`color` (only `#RRGGBB`), `display` (`inline`, `block`, `none`), `font-family`, `font-size`,
`font-style` (`normal`, `italic`), `font-weight` (`normal`, `bold`), `kerning`, `leading`,
`letter-spacing`, `margin-left`, `margin-right`, `text-align`, `text-decoration` (`none`,
`underline`), `text-indent`.

Assign the style sheet before the text. A field that has one can't be formatted with
`TextFormat` or typed in.

## TextSnapshot

Reads the *static* text in a clip, which has no other way to it. `clip.getTextSnapshot()` makes
one. Characters are numbered from 0 through all the clip's static text on its present frame.

| Method | Does |
|---|---|
| `getCount():Number` | The number of characters |
| `getText(start:Number, end:Number, [lineEndings:Boolean]):String` | The text from `start` up to `end` |
| `findText(start:Number, text:String, caseSensitive:Boolean):Number` | Where a text occurs, or -1 |
| `setSelected(start:Number, end:Number, select:Boolean)` | Marks characters as selected, or not |
| `getSelected(start:Number, [end:Number]):Boolean` | Whether any of them is |
| `getSelectedText([lineEndings:Boolean]):String` | The selected text |
| `setSelectColor(color:Number)` | The colour of the marking |
| `hitTestTextNearPos(x:Number, y:Number, [distance:Number]):Number` | The character at a place, or -1 |
| `getTextRunInfo(begin:Number, end:Number):Array` | For each character, an object with its place, font and colour |

## TextRenderer

`flash.text.TextRenderer`, from player 8: fine tuning of the advanced anti-aliasing. Both members
are static.

| Member | Is |
|---|---|
| `TextRenderer.maxLevel:Number` | The quality: 3, 4 or 7. 4 at first; 7 is for very uneven letters and costs memory |
| `TextRenderer.setAdvancedAntialiasingTable(font:String, style:String, colorType:String, table:Array)` | Sets the cutoffs for a font: `style` is `"none"`, `"bold"`, `"italic"` or `"bolditalic"`, `colorType` `"dark"` or `"light"`, and the table holds objects with `fontSize`, `insideCutoff` and `outsideCutoff` |
