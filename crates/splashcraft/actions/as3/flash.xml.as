// flash.xml.as — the legacy (ActionScript 2.0 style) XML DOM.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.xml {
// A node of a legacy XML tree; use the top-level XML class for new code.
class XMLNode {
	var attributes:Object;
	var childNodes:Array;
	var firstChild:XMLNode;
	var lastChild:XMLNode;
	var localName:String;
	var namespaceURI:String;
	var nextSibling:XMLNode;
	var nodeName:String;
	var nodeType:uint;
	var nodeValue:String;
	var parentNode:XMLNode;
	var prefix:String;
	var previousSibling:XMLNode;
	function XMLNode(type:uint, value:String);
	function appendChild(node:XMLNode):void;
	function cloneNode(deep:Boolean):XMLNode;
	function getNamespaceForPrefix(prefix:String):String;
	function getPrefixForNamespace(ns:String):String;
	function hasChildNodes():Boolean;
	function insertBefore(node:XMLNode, before:XMLNode):void;
	function removeNode():void;
	function toString():String;
}
// A legacy XML document, kept for porting ActionScript 2.0 code.
class XMLDocument extends XMLNode {
	var docTypeDecl:Object;
	var idMap:Object;
	var ignoreWhite:Boolean;
	var xmlDecl:Object;
	function XMLDocument(source:String = null);
	function createElement(name:String):XMLNode;
	function createTextNode(text:String):XMLNode;
	// Parses XML text into the document.
	function parseXML(source:String):void;
	function toString():String;
}
// Values for XMLNode.nodeType.
class XMLNodeType {
	static const ELEMENT_NODE:uint;
	static const TEXT_NODE:uint;
}
}
