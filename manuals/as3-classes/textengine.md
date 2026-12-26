# The Text Engine

`flash.text.engine` (10) lays out single lines of text with everything that typesetting needs:
kerning, ligatures, writing from right to left and from top to bottom. It knows nothing of
paragraphs, scrolling or typing: for ordinary text a [TextField](textfield.md) is much less work.

It goes in four steps: a `FontDescription` says which font, an `ElementFormat` which size and color,
a `TextElement` which text, and a `TextBlock` breaks that into `TextLine` objects.

```as3?loose
var format:ElementFormat = new ElementFormat(new FontDescription("_serif"), 18, 0x333333);
var block:TextBlock = new TextBlock(new TextElement("A longer text for several lines.", format));
var y0:Number = 10;
var line:TextLine = block.createTextLine(null, 150);
while (line) {
    y0 += line.ascent;
    line.x = 10;
    line.y = y0;
    y0 += line.descent + 4;
    addChild(line);
    line = block.createTextLine(line, 150);
}
```

SplashCraft's own player breaks lines only where the text has a line break, counts every character
as an atom and measures none of them, and draws no graphics within lines.

## FontDescription

| Member | Is |
|---|---|
| `new FontDescription(fontName:String = "_serif", fontWeight:String = "normal", fontPosture:String = "normal", fontLookup:String = "device", renderingMode:String = "cff", cffHinting:String = "horizontalStem")` | |
| `fontName:String` | One font, or several with commas: the first that there is |
| `fontWeight:String` | `FontWeight.NORMAL` or `BOLD` |
| `fontPosture:String` | `FontPosture.NORMAL` or `ITALIC` |
| `fontLookup:String` | `FontLookup.DEVICE`: the computer's font, `EMBEDDED_CFF`: one in the movie, embedded for this engine |
| `renderingMode:String` | `RenderingMode.CFF` or `NORMAL` |
| `cffHinting:String` | `CFFHinting.HORIZONTAL_STEM` or `NONE` |
| `locked:Boolean` | See below |
| `clone():FontDescription` | A copy that isn't locked |
| `FontDescription.isFontCompatible(fontName:String, fontWeight:String, fontPosture:String):Boolean` | Whether such a font is embedded (static) |
| `FontDescription.isDeviceFontCompatible(fontName:String, fontWeight:String, fontPosture:String):Boolean` | Whether the computer has it (static) |

## ElementFormat

`new ElementFormat()` takes these in the order of the table; all may be left out.

| Property | Is |
|---|---|
| `fontDescription:FontDescription` | `null` gives a new one |
| `fontSize:Number` | In pixels; 12 |
| `color:uint`, `alpha:Number` | Black; 1 |
| `textRotation:String` | `TextRotation.ROTATE_0`, `ROTATE_90`, `ROTATE_180`, `ROTATE_270` or `AUTO` (the default), which turns only what isn't Chinese or Japanese in upright lines |
| `dominantBaseline:String`, `alignmentBaseline:String` | Which height of the letters lies on the line: `TextBaseline.ROMAN`, `ASCENT`, `DESCENT`, `IDEOGRAPHIC_TOP`, `IDEOGRAPHIC_CENTER`, `IDEOGRAPHIC_BOTTOM`, `USE_DOMINANT_BASELINE` |
| `baselineShift:Number` | Moves text up or down |
| `kerning:String` | `Kerning.ON`, `OFF` or `AUTO` |
| `trackingRight:Number`, `trackingLeft:Number` | More space after and before each letter |
| `locale:String` | The language, `"en"` |
| `breakOpportunity:String` | Where lines may break: `BreakOpportunity.AUTO`, `ANY` (between any letters), `ALL` (after each), `NONE` |
| `digitCase:String` | `DigitCase.DEFAULT`, `LINING` or `OLD_STYLE` |
| `digitWidth:String` | `DigitWidth.DEFAULT`, `PROPORTIONAL` or `TABULAR` |
| `ligatureLevel:String` | `LigatureLevel.NONE`, `MINIMUM`, `COMMON` (the default), `UNCOMMON` or `EXOTIC` |
| `typographicCase:String` | `TypographicCase.DEFAULT`, `TITLE`, `CAPS`, `SMALL_CAPS`, `UPPERCASE`, `LOWERCASE` or `CAPS_AND_SMALL_CAPS` |

It has besides:

| Member | Is |
|---|---|
| `locked:Boolean` | Once `true`, nothing in it can be changed any more, and it can't be set back |
| `clone():ElementFormat` | A copy that isn't locked |
| `getFontMetrics():FontMetrics` | Sizes of the font: `emBox`, `underlineOffset`, `underlineThickness`, `strikethroughOffset`, `strikethroughThickness`, `subscriptOffset`, `subscriptScale`, `superscriptOffset`, `superscriptScale` |

Giving a format to an element locks it, and its `FontDescription` too. After that a change is
`IllegalOperationError` 2184: change a `clone()` and give that to the element.

## What a block consists of

`ContentElement` is the base of the three kinds and can't be made itself (`ArgumentError` 2012).

| Member of `ContentElement` | Is |
|---|---|
| `elementFormat:ElementFormat` | Needed before lines can be made |
| `text:String` | The text; `null` for a graphic (read only here) |
| `rawText:String` | The same with character 65007, `ContentElement.GRAPHIC_ELEMENT`, for each graphic (read only) |
| `textRotation:String` | Turns the element |
| `groupElement:GroupElement`, `textBlock:TextBlock` | What it is in, or `null` (read only) |
| `textBlockBeginIndex:int` | Where in the block it begins (read only) |
| `eventMirror:EventDispatcher` | Gets the mouse events that happen on this element's part of a line |
| `userData:*` | Whatever you like |

**TextElement:** `new TextElement(text:String = null, elementFormat:ElementFormat = null,
eventMirror:EventDispatcher = null, textRotation:String = "rotate0")`. Its `text` can be set, and
`replaceText(beginIndex:int, endIndex:int, newText:String):void` changes a part.

**GraphicElement:** `new GraphicElement(graphic:DisplayObject = null, elementWidth:Number = 15.0,
elementHeight:Number = 15.0, elementFormat, eventMirror, textRotation)` puts a picture among the
letters. `graphic:DisplayObject`, `elementWidth:Number` and `elementHeight:Number` can be changed.

**GroupElement:** `new GroupElement(elements:Vector.<ContentElement> = null, elementFormat,
eventMirror, textRotation)` joins several into one:

| Member | Does |
|---|---|
| `elementCount:int` | How many (read only) |
| `getElementAt(index:int):ContentElement`, `getElementIndex(element:ContentElement):int` | By number; -1 if it isn't there |
| `getElementAtCharIndex(charIndex:int):ContentElement` | The one with this character |
| `setElements(value:Vector.<ContentElement>):void` | All new |
| `replaceElements(beginIndex:int, endIndex:int, newElements:Vector.<ContentElement>):Vector.<ContentElement>` | Puts others in their place and gives the old ones |
| `splitTextElement(elementIndex:int, splitIndex:int):TextElement` | Makes one into two and gives the second |
| `mergeTextElements(beginIndex:int, endIndex:int):TextElement` | Makes several into one |
| `groupElements(beginIndex:int, endIndex:int):GroupElement`, `ungroupElements(groupIndex:int):void` | Makes a group in the group; takes it apart |

```as3
import flash.text.engine.*;

var plain:ElementFormat = new ElementFormat(new FontDescription("_serif"), 14);
var group:GroupElement = new GroupElement(new <ContentElement>[
    new TextElement("one ", plain), new TextElement("two", plain)]);
trace(group.text, group.elementCount);
trace(group.getElementAtCharIndex(5).text);
group.splitTextElement(0, 1);
trace(group.elementCount, group.text);
```

```text?output
one two 2
two
3 one two
```

## TextBlock

| Member | Does |
|---|---|
| `new TextBlock(content:ContentElement = null, tabStops:Vector.<TabStop> = null, textJustifier:TextJustifier = null, lineRotation:String = "rotate0", baselineZero:String = "roman", bidiLevel:int = 0, applyNonLinearFontScaling:Boolean = true, baselineFontDescription:FontDescription = null, baselineFontSize:Number = 12.0)` | All of them are properties too |
| `createTextLine(previousLine:TextLine = null, width:Number = 1000000, lineOffset:Number = 0.0, fitSomething:Boolean = false):TextLine` | Makes the line after `previousLine`; `null` when there is no more text, or no room for a single word. `fitSomething` then breaks within the word |
| `textLineCreationResult:String` | Why: `TextLineCreationResult.SUCCESS`, `COMPLETE` (no more text), `INSUFFICIENT_WIDTH` or `EMERGENCY` (within a word) (read only) |
| `recreateTextLine(textLine:TextLine, previousLine:TextLine = null, width:Number = 1000000, lineOffset:Number = 0.0, fitSomething:Boolean = false):TextLine` | Makes a line anew in an object you already have (10.1) |
| `firstLine:TextLine`, `lastLine:TextLine`, `firstInvalidLine:TextLine` | (Read only) |
| `getTextLineAtCharIndex(charIndex:int):TextLine` | The line with this character |
| `releaseLines(firstLine:TextLine, lastLine:TextLine):void` | Lets lines go: they stay visible but no longer belong to the block |
| `releaseLineCreationData():void` | Saves memory when no more lines will be made (10.1) |
| `findNextAtomBoundary(afterCharIndex:int):int`, `findPreviousAtomBoundary(beforeCharIndex:int):int` | Where the next letter begins; error 2006 at the end |
| `findNextWordBoundary(afterCharIndex:int):int`, `findPreviousWordBoundary(beforeCharIndex:int):int` | Where the next word or space begins |
| `bidiLevel:int` | 0 for text from left to right, 1 from right to left |
| `lineRotation:String` | `TextRotation.ROTATE_90` for lines from top to bottom |
| `baselineZero:String`, `baselineFontDescription:FontDescription`, `baselineFontSize:Number` | What the lines' height is measured from |
| `applyNonLinearFontScaling:Boolean` | Whether letters are fitted to whole pixels |
| `userData:*`, `dump():String` | Whatever you like; its contents as XML, for looking for faults |

If an element has no format, `createTextLine()` gives `null` and reports error 2175.

`new TabStop(alignment:String = "start", position:Number = 0.0, decimalAlignmentToken:String = "")`
is for `tabStops`. `alignment` is `TabAlignment.START`, `CENTER`, `END` or `DECIMAL`; with the last,
`decimalAlignmentToken` is what is put at `position`, such as `"."`.

## Even margins

A block has a `textJustifier:TextJustifier`, at first a `SpaceJustifier` that does nothing.
`TextJustifier.getJustifierForLocale(locale:String):TextJustifier` makes the right kind for a
language. Both have `lineJustification:String` (`LineJustification.UNJUSTIFIED`, `ALL_BUT_LAST` or
`ALL_INCLUDING_LAST`), `locale:String` (read only) and `clone():TextJustifier`.

| Class | Has besides |
|---|---|
| `new SpaceJustifier(locale:String = "en", lineJustification:String = "unjustified", letterSpacing:Boolean = false)` | `letterSpacing:Boolean`: also between letters. `minimumSpacing:Number`, `optimumSpacing:Number` and `maximumSpacing:Number`: how wide spaces may be, 0.5, 1 and 1.5 of a normal one (10.1) |
| `new EastAsianJustifier(locale:String = "ja", lineJustification:String = "allButLast", justificationStyle:String = "pushInKinsoku")` | `justificationStyle:String`: `JustificationStyle.PUSH_IN_KINSOKU`, `PUSH_OUT_ONLY` or `PRIORITIZE_LEAST_ADJUSTMENT` |

## TextLine

A line is a `DisplayObjectContainer`, made only by a block (`new TextLine()` is error 2012). Its
`x` and `y` are the left end of the baseline, so the letters are above `y`. Setting `tabEnabled`,
`tabIndex`, `tabChildren`, `focusRect` or `contextMenu` is `IllegalOperationError` 2181.

| Member | Is |
|---|---|
| `ascent:Number`, `descent:Number` | How far it goes above and below the baseline (read only) |
| `totalAscent:Number`, `totalDescent:Number`, `totalHeight:Number` | With graphics that stand out (10.2, read only) |
| `textWidth:Number`, `textHeight:Number`, `unjustifiedTextWidth:Number`, `specifiedWidth:Number` | Sizes; `specifiedWidth` is what `createTextLine()` got (read only) |
| `textBlock:TextBlock`, `textBlockBeginIndex:int`, `rawTextLength:int` | Which part of what it shows (read only) |
| `previousLine:TextLine`, `nextLine:TextLine` | (Read only) |
| `validity:String` | `TextLineValidity.VALID`; `INVALID` after the text changed, so that it has to be made anew; `POSSIBLY_INVALID` for lines after such a one; `STATIC` can be set to leave it as it is |
| `hasGraphicElement:Boolean`, `hasTabs:Boolean` | (Read only) |
| `getBaselinePosition(baseline:String):Number` | Where one of `TextBaseline` is |
| `mirrorRegions:Vector.<TextLineMirrorRegion>`, `getMirrorRegion(mirror:EventDispatcher):TextLineMirrorRegion` | The parts with an `eventMirror`; each has `bounds`, `element`, `mirror`, `textLine`, `nextRegion` and `previousRegion` |
| `TextLine.MAX_LINE_WIDTH:int` | 1000000 (static) |
| `userData:*`, `dump():String` | As in a block |

A line's *atoms* are what can't be divided: letters, graphics and spaces.

| Member | Gives |
|---|---|
| `atomCount:int` | How many (read only) |
| `getAtomIndexAtPoint(stageX:Number, stageY:Number):int` | The one at a place *on the stage*, or -1 |
| `getAtomIndexAtCharIndex(charIndex:int):int` | The one with a character of the block |
| `getAtomBounds(atomIndex:int):Rectangle`, `getAtomCenter(atomIndex:int):Number` | Where it is |
| `getAtomTextBlockBeginIndex(atomIndex:int):int`, `getAtomTextBlockEndIndex(atomIndex:int):int` | Its characters in the block |
| `getAtomGraphic(atomIndex:int):DisplayObject` | Its picture, or `null` |
| `getAtomBidiLevel(atomIndex:int):int`, `getAtomTextRotation(atomIndex:int):String` | Even numbers are from left to right |
| `getAtomWordBoundaryOnLeft(atomIndex:int):Boolean` | Whether a word begins here |
| `flushAtomData():void` | Does nothing |
