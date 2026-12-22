// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class ContextMenuItem
{
	var caption:String;
	var enabled:Boolean;
	var separatorBefore:Boolean;
	var visible:Boolean;

	function ContextMenuItem(caption:String, callbackFunction:Function, separatorBefore:Boolean, enabled:Boolean, visible:Boolean);

	function copy():ContextMenuItem;

	function onSelect(item:Object, menuItem:ContextMenuItem):Void;
}
