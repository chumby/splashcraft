// flash.text.as — Classic text fields and fonts.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.text {
// A display object that shows and edits text (Classic Text).
class TextField extends InteractiveObject {
	var alwaysShowSelection:Boolean;
	// The anti-aliasing mode for embedded fonts.
	var antiAliasType:String;
	// How the field resizes to fit its text.
	var autoSize:String;
	// Whether the field has a background fill.
	var background:Boolean;
	var backgroundColor:uint;
	// Whether the field has a border.
	var border:Boolean;
	var borderColor:uint;
	var bottomScrollV:int;
	var caretIndex:int;
	var condenseWhite:Boolean;
	// The format given to newly typed or assigned text.
	var defaultTextFormat:TextFormat;
	var displayAsPassword:Boolean;
	// Whether the field renders with embedded font outlines.
	var embedFonts:Boolean;
	var gridFitType:String;
	// The contents as HTML.
	var htmlText:String;
	// The number of characters.
	var length:int;
	var maxChars:int;
	var maxScrollH:int;
	var maxScrollV:int;
	var mouseWheelEnabled:Boolean;
	// Whether the field holds more than one line.
	var multiline:Boolean;
	var numLines:int;
	// The characters the user may type; null allows all.
	var restrict:String;
	var scrollH:int;
	// The line shown at the top of the field.
	var scrollV:int;
	// Whether the text can be selected.
	var selectable:Boolean;
	var selectedText:String;
	var selectionBeginIndex:int;
	var selectionEndIndex:int;
	var sharpness:Number;
	var styleSheet:StyleSheet;
	// The contents as plain text.
	var text:String;
	// The colour of the text.
	var textColor:uint;
	var textHeight:Number;
	var textWidth:Number;
	var thickness:Number;
	// Whether the field is dynamic or input text.
	var type:String;
	var useRichTextClipboard:Boolean;
	// Whether long lines wrap.
	var wordWrap:Boolean;
	function TextField();
	// Adds text to the end of the field.
	function appendText(newText:String):void;
	function getCharBoundaries(charIndex:int):Rectangle;
	function getCharIndexAtPoint(x:Number, y:Number):int;
	function getFirstCharInParagraph(charIndex:int):int;
	function getImageReference(id:String):DisplayObject;
	function getLineIndexAtPoint(x:Number, y:Number):int;
	function getLineIndexOfChar(charIndex:int):int;
	function getLineLength(lineIndex:int):int;
	function getLineMetrics(lineIndex:int):TextLineMetrics;
	function getLineOffset(lineIndex:int):int;
	function getLineText(lineIndex:int):String;
	function getParagraphLength(charIndex:int):int;
	// Returns the format of a range of characters.
	function getTextFormat(beginIndex:int = -1, endIndex:int = -1):TextFormat;
	static function isFontCompatible(fontName:String, fontStyle:String):Boolean;
	function replaceSelectedText(value:String):void;
	function replaceText(beginIndex:int, endIndex:int, newText:String):void;
	// Selects a range of characters.
	function setSelection(beginIndex:int, endIndex:int):void;
	// Applies a format to a range of characters.
	function setTextFormat(format:TextFormat, beginIndex:int = -1, endIndex:int = -1):void;
	event change:Event;
	event link:TextEvent;
	event scroll:Event;
	event textInput:TextEvent;
}
// Character and paragraph formatting for a TextField.
class TextFormat {
	// The paragraph alignment.
	var align:String;
	var blockIndent:Object;
	// Whether the text is bold.
	var bold:Object;
	var bullet:Object;
	// The text colour as 0xRRGGBB.
	var color:Object;
	// The font name.
	var font:String;
	var indent:Object;
	// Whether the text is italic.
	var italic:Object;
	var kerning:Object;
	var leading:Object;
	var leftMargin:Object;
	var letterSpacing:Object;
	var rightMargin:Object;
	// The point size.
	var size:Object;
	var tabStops:Array;
	var target:String;
	var underline:Object;
	var url:String;
	function TextFormat(font:String = null, size:Object = null, color:Object = null, bold:Object = null, italic:Object = null, underline:Object = null, url:String = null, target:String = null, align:String = null, leftMargin:Object = null, rightMargin:Object = null, indent:Object = null, leading:Object = null);
}
// Values for TextField.type.
class TextFieldType {
	static const DYNAMIC:String;
	static const INPUT:String;
}
// Values for TextField.autoSize.
class TextFieldAutoSize {
	static const CENTER:String;
	static const LEFT:String;
	static const NONE:String;
	static const RIGHT:String;
}
// Values for TextFormat.align.
class TextFormatAlign {
	static const CENTER:String;
	static const END:String;
	static const JUSTIFY:String;
	static const LEFT:String;
	static const RIGHT:String;
	static const START:String;
}
// Values for TextField.antiAliasType.
class AntiAliasType {
	static const ADVANCED:String;
	static const NORMAL:String;
}
// Values for TextField.gridFitType.
class GridFitType {
	static const NONE:String;
	static const PIXEL:String;
	static const SUBPIXEL:String;
}
// A font, embedded in the SWF or on the device.
class Font {
	var fontName:String;
	var fontStyle:String;
	var fontType:String;
	function Font();
	// Lists the embedded fonts, and device fonts too if asked.
	static function enumerateFonts(enumerateDeviceFonts:Boolean = false):Array;
	function hasGlyphs(str:String):Boolean;
	// Makes an embedded font class available to text fields.
	static function registerFont(font:Class):void;
}
// Values for Font.fontStyle.
class FontStyle {
	static const BOLD:String;
	static const BOLD_ITALIC:String;
	static const ITALIC:String;
	static const REGULAR:String;
}
// Values for Font.fontType.
class FontType {
	static const DEVICE:String;
	static const EMBEDDED:String;
	static const EMBEDDED_CFF:String;
}
// CSS styles applied to HTML text in a TextField.
class StyleSheet extends EventDispatcher {
	var styleNames:Array;
	function StyleSheet();
	function clear():void;
	function getStyle(styleName:String):Object;
	// Reads styles from CSS text.
	function parseCSS(CSSText:String):void;
	function setStyle(styleName:String, styleObject:Object):void;
	function transform(formatObject:Object):TextFormat;
}
// Measurements of one line of a TextField.
class TextLineMetrics {
	var ascent:Number;
	var descent:Number;
	var height:Number;
	var leading:Number;
	var width:Number;
	var x:Number;
	function TextLineMetrics(x:Number, width:Number, height:Number, ascent:Number, descent:Number, leading:Number);
}
// The static text of a container, for searching and selecting.
class TextSnapshot {
	var charCount:int;
	function findText(beginIndex:int, textToFind:String, caseSensitive:Boolean):int;
	function getSelected(beginIndex:int, endIndex:int):Boolean;
	function getSelectedText(includeLineEndings:Boolean = false):String;
	function getText(beginIndex:int, endIndex:int, includeLineEndings:Boolean = false):String;
	function getTextRunInfo(beginIndex:int, endIndex:int):Array;
	function hitTestTextNearPos(x:Number, y:Number, maxDistance:Number = 0):Number;
	function setSelectColor(hexColor:uint = 0xFFFF00):void;
	function setSelected(beginIndex:int, endIndex:int, newSelected:Boolean):void;
}
// A static text object on the display list (created only by the authoring tool).
class StaticText extends DisplayObject {
	var text:String;
}
// Settings for advanced anti-aliasing of a font.
class TextRenderer {
	static var antiAliasType:String;
	static var displayMode:String;
	static var maxLevel:int;
	static function setAdvancedAntiAliasingTable(fontName:String, fontStyle:String, colorType:String, advancedAntiAliasingTable:Array):void;
}
// Text colour types for TextRenderer.setAdvancedAntiAliasingTable().
class TextColorType {
	static const DARK_COLOR:String;
	static const LIGHT_COLOR:String;
}
// Values for TextRenderer.displayMode.
class TextDisplayMode {
	static const CRT:String;
	static const DEFAULT:String;
	static const LCD:String;
}
}
