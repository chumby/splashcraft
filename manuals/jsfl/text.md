# Text

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 210, bottom: 40}, "Hello world");
var text = doc.selection[0];
text.setTextAttr("size", 30);
text.setTextAttr("bold", true, 0, 5);
for (var i = 0; i < text.textRuns.length; i++) {
    var run = text.textRuns[i];
    fl.trace(run.characters + ": " + run.textAttrs.size + " " + run.textAttrs.bold);
}
```

```text?output
Hello: 30 true
 world: 30 false
```

## The field

| Member | Is or does |
|---|---|
| `getTextString([start [, end]])` | The text, or a part of it |
| `setTextString(text [, start [, end]])` | Sets it, or puts text in place of a part |
| `length` | How many characters (read only) |
| `textType` | `"static"`, `"dynamic"` or `"input"` |
| `lineType` | `"single line"`, `"multiline"`, `"multiline no wrap"` or `"password"` |
| `autoExpand` | Whether the box grows with the text |
| `orientation` | `"horizontal"`, `"vertical left to right"` or `"vertical right to left"`; for static text |
| `selectable`, `border`, `scrollable`, `renderAsHTML` | Options of the field |
| `maxCharacters` | How much can be typed; 0 for any |
| `variableName` | The variable it shows, in ActionScript 2.0 |
| `fontRenderingMode` | `"device"`, `"bitmap"`, `"standard"`, `"advanced"` or `"customThicknessSharpness"` |
| `antiAliasSharpness`, `antiAliasThickness` | For the last of these |
| `useDeviceFonts` | Whether the fonts of the computer are used |
| `embeddedCharacters`, `embedRanges`, `embedVariantGlyphs` | Which letters go into the movie. Set these on a font of the library |
| `selectionStart`, `selectionEnd` | The part selected in it |
| `accName`, `description`, `shortcut`, `tabIndex`, `silent` | For screen readers |
| `localizationStringID` | Its entry in the Strings panel; only in SplashCraft |

All else is as for other [elements](elements.md#what-all-have). `end` is the place after the last
character, so that `0, 5` are the first five.

## The letters

`getTextAttr(name [, start [, end]])` reads and `setTextAttr(name, value [, start [, end]])` sets how letters
look. Over letters that differ, `getTextAttr()` gives `null` or `undefined`.

| Attribute | Is |
|---|---|
| `face`, `size` | The font's name and its size |
| `bold`, `italic` | Whether they are |
| `fillColor` | The color |
| `letterSpacing` | More or less room between letters. `characterSpacing` is its older name |
| `characterPosition` | `"normal"`, `"subscript"` or `"superscript"` |
| `autoKern` | Whether pairs of letters move together as the font has it |
| `aliasText` | Whether edges are left rough |
| `rotation` | For vertical text, whether letters are turned |
| `url`, `target` | A link and the window for it |
| `alignment` | `"left"`, `"center"`, `"right"` or `"justify"` |
| `indent`, `leftMargin`, `rightMargin`, `lineSpacing` | Of paragraphs |

`textRuns` is the text in pieces that look alike: each has `characters`, and `textAttrs` with the attributes
above.

## Through the document

These work on the selected text:

| Call of the document | Does |
|---|---|
| `getTextString([start [, end]])`, `setTextString(text [, start [, end]])` | As above |
| `getElementTextAttr(name [, start [, end]])`, `setElementTextAttr(name, value [, start [, end]])` | The letters |
| `setTextSelection(start, end)` | Selects a part of the text |
| `setTextRectangle(rectangle)` | The size of the box; the text flows anew |

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 110, bottom: 30}, "0");
doc.setElementProperty("textType", "dynamic");
doc.setElementTextAttr("alignment", "right");
doc.selection[0].name = "score_txt";
fl.trace(doc.selection[0].textType + " " + doc.getElementTextAttr("alignment"));
```

```text?output
dynamic right
```
