// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class TextField.StyleSheet
{
	function StyleSheet();

	function clear():Void;
	function getStyle(name:String):Object;
	function getStyleNames():Array;
	function load(url:String):Boolean;
	function parseCSS(cssText:String):Boolean;
	function setStyle(name:String, style:Object):Void;
	function transform(style:Object):TextFormat;

	function onLoad(success:Boolean):Void;
}
