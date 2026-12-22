// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class ContextMenu
{
	var builtInItems:Object;
	var customItems:Array;

	function ContextMenu(callbackFunction:Function);

	function copy():ContextMenu;
	function hideBuiltInItems():Void;

	function onSelect(item:Object, menu:ContextMenu):Void;
}
