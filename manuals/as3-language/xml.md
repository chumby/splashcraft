# XML

XML is part of the language: it has literals for it, a type, and operators to reach into it. The
standard for this is called E4X (ECMAScript for XML).

## Literals

```as3
var order:XML =
  <order id="7">
    <item price="3">tea</item>
    <item price="5">cake</item>
  </order>;

trace(order.item[1]);
trace(order.@id);
```

```text?output
cake
7
```

A literal can span lines and needs no quotes. Every tag has to be closed; the compiler checks.
Braces put a value in, as a text, an attribute's value or a name:

```as3
var tag:String = "note", n:int = 3;
var x1:XML = <{tag} count={n * 2}>{"a < b"}</{tag}>;
trace(x1.toXMLString());
```

```text?output
<note count="6">a &lt; b</note>
```

`<><a/><b/></>` makes a list without a common parent. To read XML from a text, such as a loaded
file, use `new XML(text)` in a `try`: it throws error 1085, 1088 or another if the text isn't
well-formed.

## The two types

- `XML` is one node: an element with all in it, an attribute, a text, a comment.
- `XMLList` is any number of them, in order.

Every way of looking for something gives an `XMLList`, even if it finds one thing or none. A list
of one can be used as though it were the thing itself, so the difference hardly shows. A path that
finds nothing gives an empty list, never an error:

```as3
var a:XML = <a><b>1</b></a>;
trace(a.b.length(), a.c.length(), a.c.d.e.length());
trace(a.b + 1, int(a.b) + 1);
```

```text?output
1 0 0
11 2
```

What is in an element is text. Convert it before adding, as the last line shows. A declared type
does it too: `var n:int = a.b;`.

`length()`, `name()` and all else that isn't an element's name are methods, with parentheses.
`a.length` would look for elements named `length`.

## Finding things

| Expression | Finds |
|---|---|
| `x.item` | The elements `item` directly in `x` |
| `x.item[0]` | The first of them |
| `x["item"]` | The same as `x.item`, with the name as a text |
| `x.*` | All nodes directly in `x`, texts too |
| `x..item` | The elements `item` at any depth |
| `x.@id` | The attribute `id` |
| `x.@*` | All attributes |
| `x.@["data-id"]` | An attribute whose name isn't a plain one |
| `x.item.(@price > 4)` | Those `item`s for which the condition is true |

```as3
var order:XML =
  <order>
    <item price="3">tea</item>
    <item price="5">cake</item>
    <box><item price="9">gift</item></box>
  </order>;

trace(order.item.length(), order..item.length());
trace(order.item.(@price > 4));
trace(order..item.(text() == "gift").@price);

var total:Number = 0;
for each (var item:XML in order.item) total += Number(item.@price);
trace(total);
```

```text?output
2 3
cake
9
8
```

In the condition, names mean the element's own attributes, children and methods. If one of the
elements lacks the attribute, `@price` in it is an error (1065). `attribute("price")` isn't:

```as3
var list:XML = <list><item>tea</item><item price="5">cake</item></list>;
trace(list.item.(attribute("price") == 5));
```

```text?output
cake
```

## Looping

`for each` goes through the nodes. `for in` gives only their numbers.

```as3
var menu:XML = <menu><open key="o"/><save key="s"/></menu>;
for each (var entry:XML in menu.*) {
  trace(entry.name(), entry.@key);
}
```

```text?output
open o
save s
```

## Changing

Assigning to a path changes the document, and makes what isn't there:

```as3
var doc:XML = <doc><title>Old</title></doc>;
doc.title = "New";
doc.title.@lang = "en";
doc.author.name = "Ann";
doc.appendChild(<page/>);
doc.page[0].@number = 1;
delete doc.title.@lang;
trace(doc.toXMLString());
```

```text?output
<doc>
  <title>New</title>
  <author>
    <name>Ann</name>
  </author>
  <page number="1"/>
</doc>
```

`+=` adds after what is there, `delete` removes elements or attributes. Methods for the rest:

| Method | Does |
|---|---|
| `appendChild(c)`, `prependChild(c)` | Adds at the end, at the start |
| `insertChildBefore(at, c)`, `insertChildAfter(at, c)` | Adds beside a child |
| `replace(name, c)` | Puts `c` in the place of the children with that name |
| `setChildren(c)` | Replaces all that is in the element |
| `setName(n)`, `setLocalName(n)` | Renames the element |
| `copy()` | A copy of its own, with all in it |

`XML` values are objects: a second variable refers to the same node, and changes show in both.

## Text or tags

As text, an element that holds only text gives that text; one that holds elements gives its tags.
`toXMLString()` always gives the tags:

```as3
var a:XML = <a>text</a>;
trace(a, a.toXMLString());
trace(<a><b/></a>);
```

```text?output
text <a>text</a>
<a>
  <b/>
</a>
```

A list that finds nothing is the empty text, so compare with `""` or use `length()`. It equals
`undefined`, but not `null`.

## Comparing

`==` between two `XML` values compares what is in them. An element with only text in it equals that
text. `===` is true only for the same node.

```as3
trace(<a><b/></a> == <a><b/></a>, <a x="1"/> == <a/>);
trace(<a>tea</a> == "tea");
```

```text?output
true false
true
```

## Namespaces in documents

Many documents have a namespace: `xmlns="..."` on the first tag. Then plain names find nothing,
which is the commonest surprise with XML. Declare it and write it before the name:

```as3
namespace svg = "http://www.w3.org/2000/svg";

var picture:XML =
  <svg xmlns="http://www.w3.org/2000/svg">
    <circle r="5"/>
  </svg>;

trace(picture.circle.length());
trace(picture.svg::circle.length());
trace(picture.svg::circle.@r);
trace(picture.*::circle.length());
```

```text?output
0
1
5
1
```

`*::name` finds the name in any namespace. A `Namespace` object in a variable serves as well as a
declared one, so the address can come from the document: `var ns:Namespace = doc.namespace();`.

If all of a method's work is in one namespace, set it for plain names:

```as3?file=Pictures.as
package {
  public class Pictures {
    public static function circles(picture:XML):int {
      default xml namespace = "http://www.w3.org/2000/svg";
      return picture.circle.length();
    }
  }
}
```

```as3
trace(Pictures.circles(<svg xmlns="http://www.w3.org/2000/svg"><circle/><circle/></svg>));
```

```text?output
2
```

## Settings

These static properties of `XML` hold for the whole movie:

| Property | Default | Means |
|---|---|---|
| `ignoreWhitespace` | `true` | Spaces and line breaks between tags aren't kept |
| `ignoreComments` | `true` | Comments aren't kept |
| `ignoreProcessingInstructions` | `true` | `<?...?>` isn't kept |
| `prettyPrinting` | `true` | `toXMLString()` breaks lines and indents |
| `prettyIndent` | `2` | By so many spaces a level |

## Long texts

A literal with a `CDATA` section holds a text of several lines, quotes and all:

```as3
var help:String = <text><![CDATA[Press "Go".
Then wait.]]></text>;
trace(help);
```

```text?output
Press "Go".
Then wait.
```

## The older XML class

ActionScript 2.0's `XML` class is there under the name `flash.xml.XMLDocument`, with `XMLNode`. It
is of use only to keep old code going.
