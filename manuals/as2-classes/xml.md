# XML and XMLSocket

An `XML` object is a document: a tree of `XMLNode` objects. `XML` extends `XMLNode`, so all that is
said of nodes holds for it too.

```as
var doc:XML = new XML("<menu><item price='2'>Tea</item><item price='3'>Cake</item></menu>");
var item:XMLNode = doc.firstChild.firstChild;
while (item != null) {
  trace(item.firstChild.nodeValue + " " + item.attributes.price);
  item = item.nextSibling;
}
```

```text?output
Tea 2
Cake 3
```

The document itself isn't the first element: that is `doc.firstChild`. The text in an element is a
node of its own, inside it.

## XML

| Member | Is |
|---|---|
| `new XML([text:String])` | An empty document, or one read from a text |
| `parseXML(text:String)` | Reads a text, replacing what is there |
| `load(url:String):Boolean` | Loads a file |
| `sendAndLoad(url:String, target:XML)` | Sends this document and loads the answer into another |
| `send(url:String, [window:String], [method:String]):Boolean` | Sends it; the answer goes to a browser window |
| `onLoad(success:Boolean)` | Called when it has been loaded and read |
| `onData(text:String)` | Called before that with the raw text, or `undefined` |
| `onHTTPStatus(status:Number)` | Called with the HTTP code (player 8) |
| `loaded:Boolean` | Whether the last loading has ended well |
| `status:Number` | 0 if the text was in order; see below |
| `ignoreWhite:Boolean` | Whether text that is only spaces and line breaks is left out; `false` at first |
| `createElement(name:String):XMLNode` | Makes an element, not yet in the tree |
| `createTextNode(text:String):XMLNode` | Makes a text node |
| `xmlDecl:String` | The `<?xml ...?>` line |
| `docTypeDecl:String` | The `<!DOCTYPE ...>` |
| `idMap:Object` | The elements by their `id` attribute (player 8) |
| `contentType:String` | What is told to the server |
| `addRequestHeader(name:Object, value:String)` | Adds an HTTP header |
| `getBytesLoaded():Number`, `getBytesTotal():Number` | How much has arrived |

```as?part
var doc:XML = new XML();
doc.ignoreWhite = true;
doc.onLoad = function(success:Boolean) {
  if (success && this.status == 0) trace(this.firstChild.nodeName);
};
doc.load("menu.xml");
```

Set `ignoreWhite` before loading. Without it, every line break between two tags is a node:

```as
var text = "<a> <b/> </a>";
var first:XML = new XML(text);
trace(first.firstChild.childNodes.length);

var second:XML = new XML();
second.ignoreWhite = true;
second.parseXML(text);
trace(second.firstChild.childNodes.length);
```

```text?output
3
1
```

| `status` | |
|---|---|
| 0 | No error |
| -2, -3, -4, -5 | A CDATA section, declaration, DOCTYPE or comment isn't ended |
| -6 | An element is malformed |
| -7 | Out of memory |
| -8 | An attribute's value isn't ended |
| -9 | A tag isn't closed |
| -10 | A closing tag has no opening one |

`onLoad(true)` only says that the file has arrived; whether it was good XML is in `status`.

## XMLNode

| Member | Is |
|---|---|
| `nodeType:Number` | 1 for an element, 3 for text |
| `nodeName:String` | An element's name; `null` for text |
| `nodeValue:String` | A text node's text; `null` for elements |
| `attributes:Object` | The attributes by name; all are strings |
| `childNodes:Array` | The nodes inside. Don't change this array itself |
| `firstChild:XMLNode`, `lastChild:XMLNode` | The first, last of them, or `null` |
| `nextSibling:XMLNode`, `previousSibling:XMLNode` | Its neighbours, or `null` |
| `parentNode:XMLNode` | The node that contains it |
| `hasChildNodes():Boolean` | Whether there is anything inside |
| `appendChild(node:XMLNode)` | Puts a node at the end; one that is in a tree is *moved* |
| `insertBefore(node:XMLNode, before:XMLNode)` | Puts one before another |
| `removeNode()` | Takes this node out |
| `cloneNode(deep:Boolean):XMLNode` | A copy; `true` with all that is inside |
| `toString():String` | The XML text |
| `new XMLNode(type:Number, value:String)` | Makes one; the methods of `XML` are clearer |

From player 8, for names with a prefix such as `svg:rect`:

| Member | Is |
|---|---|
| `prefix:String`, `localName:String` | The parts before and after the colon |
| `namespaceURI:String` | The namespace the prefix stands for |
| `getNamespaceForPrefix(prefix:String):String` | The namespace of a prefix here |
| `getPrefixForNamespace(uri:String):String` | The reverse |

```as
var doc:XML = new XML("<list><old/></list>");
var list:XMLNode = doc.firstChild;
var item:XMLNode = doc.createElement("item");
item.attributes.size = "3 < 4";
item.appendChild(doc.createTextNode("tea & cake"));
list.appendChild(item);
list.firstChild.removeNode();
trace(doc);
```

```text?output
<list><item size="3 &lt; 4">tea &amp; cake</item></list>
```

Comments are lost when a text is read, and CDATA sections become ordinary text.

## XMLSocket

A lasting connection to a server program, both ways: for chats and games. Messages are texts that
end with a zero byte.

| Member | Is |
|---|---|
| `new XMLSocket()` | |
| `connect(host:String, port:Number):Boolean` | Connects; `null` is the movie's own server |
| `send(data:Object)` | Sends a text or `XML` |
| `close()` | Ends the connection |
| `onConnect(success:Boolean)` | Called when connected, or not |
| `onData(text:String)` | Called for each message |
| `onXML(doc:XML)` | Called with the message read as XML, unless you replace `onData` |
| `onClose()` | Called when the *server* has ended it |
| `timeout:Number` | Milliseconds to wait for a connection (player 10) |

```as?part
var socket:XMLSocket = new XMLSocket();
socket.onConnect = function(success:Boolean) {
  if (success) this.send("hello");
};
socket.onData = function(text:String) {
  trace(text);
};
socket.connect("chat.example.com", 2000);
```

The server has to allow the connection with a policy file, and ports below 1024 need its special
permission.
