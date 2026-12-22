// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class TextField
{
	var _alpha:Number;
	var autoSize:Object;
	var background:Boolean;
	var backgroundColor:Number;
	var border:Boolean;
	var borderColor:Number;
	var bottomScroll:Number;
	var condenseWhite:Boolean;
	var embedFonts:Boolean;
	var _height:Number;
	var _highquality:Number;
	var hscroll:Number;
	var html:Boolean;
	var htmlText:String;
	var length:Number;
	var maxChars:Number;
	var maxhscroll:Number;
	var maxscroll:Number;
	var menu:ContextMenu;
	var mouseWheelEnabled:Boolean;
	var multiline:Boolean;
	var _name:String;
	var _parent:MovieClip;
	var password:Boolean;
	var _quality:String;
	var restrict:String;
	var _rotation:Number;
	var scroll:Number;
	var selectable:Boolean;
	var _soundbuftime:Number;
	var styleSheet:TextField.StyleSheet;
	var tabEnabled:Boolean;
	var tabIndex:Number;
	var _target:String;
	var text:String;
	var textColor:Number;
	var textHeight:Number;
	var textWidth:Number;
	var type:String;
	var _url:String;
	var variable:String;
	var _visible:Boolean;
	var _width:Number;
	var wordWrap:Boolean;
	var _x:Number;
	var _xmouse:Number;
	var _xscale:Number;
	var _y:Number;
	var _ymouse:Number;
	var _yscale:Number;

	static function getFontList():Array;

	function addListener(listener:Object):Boolean;
	function getDepth():Number;
	function getNewTextFormat():TextFormat;
	function getTextFormat(beginIndex:Number, endIndex:Number):TextFormat;
	function removeListener(listener:Object):Boolean;
	function removeTextField():Void;
	function replaceSel(newText:String):Void;
	function replaceText(beginIndex:Number, endIndex:Number, newText:String):Void;
	function setNewTextFormat(textFormat:TextFormat):Void;
	function setTextFormat(beginIndex:Object, endIndex:Object, textFormat:Object):Void;

	function onChanged(changedField:TextField):Void;
	function onKillFocus(newFocus:Object):Void;
	function onScroller(scrolledField:TextField):Void;
	function onSetFocus(oldFocus:Object):Void;

	// SWF Player 8 additions.
	var antiAliasType:String;
	var filters:Array;
	var gridFitType:String;
	var sharpness:Number;
	var thickness:Number;
}
