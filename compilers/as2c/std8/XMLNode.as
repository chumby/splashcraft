// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class XMLNode
{
	var attributes:Object;
	var childNodes:Array;
	var firstChild:XMLNode;
	var lastChild:XMLNode;
	var nextSibling:XMLNode;
	var nodeName:String;
	var nodeType:Number;
	var nodeValue:String;
	var parentNode:XMLNode;
	var previousSibling:XMLNode;

	function XMLNode(type:Number, value:String);

	function appendChild(newChild:XMLNode):Void;
	function cloneNode(deep:Boolean):XMLNode;
	function hasChildNodes():Boolean;
	function insertBefore(newChild:XMLNode, insertPoint:XMLNode):Void;
	function removeNode():Void;
	function toString():String;

	// SWF Player 8 additions (namespace support).
	var localName:String;
	var namespaceURI:String;
	var prefix:String;

	function getNamespaceForPrefix(prefix:String):String;
	function getPrefixForNamespace(nsURI:String):String;

	function indexOf(node:XMLNode):Number;
	function addMenuItem(item:Object):XMLNode;
	function addMenuItemAt(index:Number, item:Object):XMLNode;
	function getMenuItemAt(index:Number):XMLNode;
	function removeMenuItem():XMLNode;
	function removeMenuItemAt(index:Number):XMLNode;
	function addTreeNode(label:Object, data:Object):XMLNode;
	function addTreeNodeAt(index:Number, label:Object, data:Object):XMLNode;
	function getTreeNodeAt(index:Number):XMLNode;
	function removeTreeNode():XMLNode;
	function removeTreeNodeAt(index:Number):XMLNode;
}
