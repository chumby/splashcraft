# The Old XML Classes

`flash.xml` has the XML of ActionScript 2.0, for scripts that are carried over from it: a tree of
nodes that is walked by hand. For anything new take [XML](xml.md).

```as3
import flash.xml.*;

var document:XMLDocument = new XMLDocument();
document.ignoreWhite = true;
document.parseXML("<list> <item id='a'>one</item> <item id='b'>two</item> </list>");
for (var node:XMLNode = document.firstChild.firstChild; node; node = node.nextSibling) {
    trace(node.attributes.id, node.firstChild.nodeValue);
}
trace(document.idMap.b);
```

```text?output
a one
b two
<item id="b">two</item>
```

## XMLDocument

A document is itself a node, whose children are what the text has at its top.

| Member | Is |
|---|---|
| `new XMLDocument(source:String = null)` | With `ignoreWhite` still `false`: to set it, call `parseXML()` yourself |
| `parseXML(source:String):void` | Reads a text in place of what was there |
| `ignoreWhite:Boolean` | Whether texts of only spaces are left out |
| `idMap:Object` | The nodes with an attribute `id`, by its value |
| `xmlDecl:Object`, `docTypeDecl:Object` | The text of `<?xml ...?>` and `<!DOCTYPE ...>`, or `null` |
| `createElement(name:String):XMLNode`, `createTextNode(text:String):XMLNode` | New nodes, not yet in the document |
| `toString():String` | The declarations and all nodes |

There is no `load()`: a [URLLoader](loading.md) gets the file. Comments and other `<?...?>` are left
out, `<![CDATA[...]]>` becomes ordinary text. Unlike `XML`, it takes several nodes at the top, a loose
`&` and prefixes without a namespace. Text that can't be read throws an `Error`:

| Number | Because |
|---|---|
| 1090 | A tag is wrong, such as an attribute without quotation marks |
| 1091, 1093, 1094 | `<![CDATA[`, `<!DOCTYPE` or `<!--` doesn't end |
| 1095 | An attribute doesn't end |
| 1096 | An element isn't closed |

## XMLNode

| Member | Is |
|---|---|
| `new XMLNode(type:uint, value:String)` | An element with this name, or a text |
| `nodeType:uint` | `XMLNodeType.ELEMENT_NODE` (1) or `TEXT_NODE` (3) |
| `nodeName:String`, `nodeValue:String` | An element's name; a text's text. The other is `null` |
| `attributes:Object` | The attributes by name |
| `firstChild:XMLNode`, `lastChild:XMLNode`, `childNodes:Array` | The children. Change them only by the methods |
| `parentNode:XMLNode`, `previousSibling:XMLNode`, `nextSibling:XMLNode` | Where it is, or `null` |
| `hasChildNodes():Boolean` | |
| `appendChild(node:XMLNode):void` | Adds a child at the end; it leaves its old place |
| `insertBefore(node:XMLNode, before:XMLNode):void` | Adds one before another |
| `removeNode():void` | Takes this node out |
| `cloneNode(deep:Boolean):XMLNode` | A copy, with its children if `deep` |
| `prefix:String`, `localName:String` | The parts of a name `prefix:name` (read only) |
| `namespaceURI:String` | The namespace of the prefix (read only) |
| `getNamespaceForPrefix(prefix:String):String`, `getPrefixForNamespace(ns:String):String` | By the `xmlns` attributes here and above |
| `toString():String` | The node as XML |

`XMLNodeType` has more numbers that nodes made by the player never have: `CDATA_NODE` (4),
`PROCESSING_INSTRUCTION_NODE` (7), `COMMENT_NODE` (8), `DOCUMENT_TYPE_NODE` (10) and
`XML_DECLARATION` (13).
