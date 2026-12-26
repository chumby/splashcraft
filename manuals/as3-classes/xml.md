# XML

XML is part of the language: it can be written directly in a script, and its parts are reached
with dots. An `XML` object is one node, an `XMLList` is several in a row.

```as3
var menu:XML =
  <menu>
    <item price="2">Tea</item>
    <item price="3">Cake</item>
  </menu>;

trace(menu.item[0], menu.item[1].@price);
trace(menu.item.length());
trace(menu.item.(@price > 2));
for each (var item:XML in menu.item) trace(item, item.@price);
```

```text?output
Tea 3
2
Cake
Tea 2
Cake 3
```

The variable stands for the outermost element itself: it is `menu.item`, not `menu.menu.item`.

## Reaching the parts

| Form | Gives |
|---|---|
| `x.item` | All child elements with this name |
| `x.item[0]` | The first of them |
| `x.*` | All children |
| `x..item` | All with this name at any depth |
| `x.@price` | An attribute |
| `x.@*` | All attributes |
| `x.item.(@price > 2)` | Those for which this is true |
| `x["item"]`, `x.@["price"]` | By a name that is worked out |

Each gives an `XMLList`, an empty one if there is nothing. So a wrong name isn't an error; ask
with `length()`:

```as3
var none:XMLList = <a><b>1</b></a>.nothing;
trace(none.length(), none == undefined);
```

```text?output
0 true
```

In a filter, an attribute that some elements don't have is an error when written `@price`; write
`attribute("price")` there.

## Changing

```as3
var doc:XML = <list><old/></list>;
doc.appendChild(<item size="3">tea</item>);
doc.item.@size = 5;
doc.item[0].* = "cake";
delete doc.old;

var tag:String = "extra";
doc.appendChild(<{tag} count={2 + 3}>{"a < b"}</{tag}>);
trace(doc.toXMLString());
```

```text?output
<list>
  <item size="5">cake</item>
  <extra count="5">a &lt; b</extra>
</list>
```

Expressions in braces are put in, as an element's name, an attribute or a text.

## From and to text

`new XML(text)` reads one; a text that isn't in order is an error, such as 1085 for an element
that isn't closed. A loaded file is a text at first. Give it its type:

```as3?part
loader.addEventListener(Event.COMPLETE, function(e:Event):void {
  var doc:XML = new XML(loader.data);
});
```

`toString()` of an element with only text in it gives just the text; of others, the XML.
`toXMLString()` always gives the XML.

## XML members

| Member | Is |
|---|---|
| `name():Object`, `localName():Object` | The element's name, with and without namespace |
| `setName(name:String):void`, `setLocalName(name:String):void` | Changes it |
| `nodeKind():String` | `"element"`, `"text"`, `"attribute"`, `"comment"` or `"processing-instruction"` |
| `children():XMLList` | All children |
| `child(name:Object):XMLList` | Those with a name; a number gives the child at that place |
| `elements(name:Object = "*"):XMLList` | Only child elements |
| `descendants(name:Object = "*"):XMLList` | At any depth |
| `attribute(name:*):XMLList`, `attributes():XMLList` | One attribute; all |
| `text():XMLList` | The text children |
| `comments():XMLList`, `processingInstructions(name:String = "*"):XMLList` | These, if they were kept |
| `parent():*` | The element around it |
| `childIndex():int` | Its place there, from 0 |
| `hasSimpleContent():Boolean`, `hasComplexContent():Boolean` | Whether it has only text; whether it has child elements |
| `hasOwnProperty(name:String):Boolean`, `propertyIsEnumerable(name:String):Boolean` | Whether it has a child, or with `"@name"` an attribute |
| `contains(value:XML):Boolean` | Whether both are equal; as `==` |
| `length():int` | 1 for an `XML` |
| `appendChild(child:Object):XML`, `prependChild(value:Object):XML` | Adds at the end, at the start |
| `insertChildAfter(child1:Object, child2:Object):*`, `insertChildBefore(child1:Object, child2:Object):*` | Puts `child2` after, before `child1` |
| `replace(name:Object, value:XML):XML`, `setChildren(value:Object):XML` | Puts something in the place of some, of all children |
| `copy():XML` | A copy with all that is inside |
| `normalize():XML` | Joins neighbouring texts and drops empty ones |
| `toString():String`, `toXMLString():String`, `valueOf():XML` | See above |

For namespaces: `namespace(prefix:String = null):*`, `namespaceDeclarations():Array`,
`inScopeNamespaces():Array`, `addNamespace(ns:Object):XML`, `removeNamespace(ns:Namespace):XML`,
`setNamespace(ns:Namespace):void`.

`setNotification(callback:Function):*` and `notification():Function` set and give a function that
the player calls when the XML changes. They are used by data components.

The settings are static and hold for all XML:

| Property | At first | Is |
|---|---|---|
| `XML.ignoreWhitespace:Boolean` | `true` | Whether text of only spaces and line breaks is dropped |
| `XML.ignoreComments:Boolean`, `XML.ignoreProcessingInstructions:Boolean` | `true` | Whether these are |
| `XML.prettyPrinting:Boolean`, `XML.prettyIndent:int` | `true`, 2 | Whether `toXMLString()` breaks lines, and how far it indents |

`XML.settings():Object` gives them all, `XML.setSettings(settings:Object = null):void` sets them,
and `XML.defaultSettings():Object` gives those the player starts with. The first three count when
a text is read.

## XMLList

Has the methods of `XML`. Those that ask for parts, such as `child()` and `attribute()`, ask every
node and join the results. Those that only make sense for one node, such as `parent()` or
`appendChild()`, work if the list has just one. `length():int` is a method, not a property.

`new XMLList("<a/><b/>")` reads several nodes; in a script it is written `<><a/><b/></>`.

## Namespace and QName

Names with a prefix belong to a namespace. They aren't found by the plain name; use `::` with a
`Namespace`.

```as3
var doc:XML = <a xmlns:p="http://example.com/p"><p:b>1</p:b></a>;
var p:Namespace = new Namespace("http://example.com/p");
trace(doc.b.length(), doc.p::b, doc.*::b);

var q:QName = new QName(p, "b");
trace(q.localName, q.uri);
```

```text?output
0 1 1
b http://example.com/p
```

`*::b` finds the name in any namespace. A file with `xmlns="..."` on its first element has all its
names in that one; `default xml namespace = p;` then saves writing `p::` each time.

| Member | Is |
|---|---|
| `new Namespace(uri:*)`, `new Namespace(prefix:*, uri:*)` | |
| `Namespace.uri:String`, `Namespace.prefix:String` | Its address, its prefix (read only) |
| `new QName(name:*)`, `new QName(uri:Namespace, localName:*)` | A name with its namespace |
| `QName.localName:String`, `QName.uri:String` | The two parts (read only) |
| `toString():String`, `valueOf()` | Both classes have them |
