# Objects and arrays

## Dynamic and sealed

Objects of most classes are *sealed*: they have the members their class declares and no others.
Objects of a *dynamic* class can be given further properties at any time. Of the built-in classes
`Object`, `Array`, `Dictionary`, `MovieClip`, `Error`, `Date`, `RegExp` and functions are dynamic.

```as3
var o:Object = {name: "Ann"};
o.age = 30;
o["shoe size"] = 38;
trace(o.name, o.age, o["shoe size"], o.nothing);
```

```text?output
Ann 30 38 undefined
```

Reading a property that isn't there gives `undefined` for a dynamic object. For a sealed one it is
an error, found by the compiler if it knows the class, else by the player:

```as3
var any:* = new Sprite();
try {
  any.nmae = "typo";
} catch (e:ReferenceError) {
  trace(e.errorID);
}
```

```text?output
1056
```

A class of your own is dynamic if it says so. Only what isn't declared is stored in the dynamic
part. A class that extends a dynamic one isn't dynamic unless it says so too.

```as3?file=Bag.as
package {
  public dynamic class Bag {
    public var owner:String = "Ann";
  }
}
```

```as3
var bag:Bag = new Bag();
bag.apples = 3;
for (var key:String in bag) trace(key);
trace("owner" in bag, bag.hasOwnProperty("apples"));
```

```text?output
apples
true true
```

`for in` shows only the dynamic properties. `delete` removes them, and can't remove declared ones.

## Object as a list of names

An `Object` serves as a table from names to values. Its keys are texts; anything else used as a
key is turned into one:

```as3
var stock:Object = {};
stock["tea"] = 5;
stock["cake"] = 2;
stock["tea"]--;
trace(stock["tea"], "milk" in stock);
stock[{}] = "one";
trace(stock["[object Object]"]);
```

```text?output
4 false
one
```

Test with `in`, not with the value, which may be there and be `0` or `null`. A few names such as
`constructor` and `toString` are always there, as every object inherits them.

## Dictionary

A `Dictionary` (in `flash.utils`) has objects themselves as keys:

```as3
var notes:Dictionary = new Dictionary();
var a:Sprite = new Sprite(), b:Sprite = new Sprite();
notes[a] = "the first";
trace(notes[a], notes[b], a in notes);
delete notes[a];
trace(a in notes);
```

```text?output
the first undefined true
false
```

It keeps its keys alive. With `new Dictionary(true)` it doesn't: once nothing else refers to a
key, the entry can go.

## Array

An `Array` is a list whose elements can be anything, numbered from 0. It grows as needed:

```as3
var list:Array = ["a", "b"];
list.push("c");
list[4] = "e";
trace(list.length, list[3], list);
list.length = 2;
trace(list);
```

```text?output
5 undefined a,b,c,,e
a,b
```

- Reading beyond the end gives `undefined`, not an error.
- `delete list[1]` empties an element and leaves the rest where it is. `splice()` takes one out.
- `sort()` compares as text unless told otherwise:

```as3
trace([3, 1, 10].sort());
trace([3, 1, 10].sort(Array.NUMERIC));
```

```text?output
1,10,3
1,3,10
```

## Vector

A `Vector` is a list whose elements are all of one type, checked by the compiler. It came with
player 10, is faster than an `Array` for numbers, and stricter:

```as3
var v:Vector.<int> = new <int>[3, 1, 2];
var w:Vector.<String> = new Vector.<String>(2);
v.push(4);
trace(v, v.length);
trace(w);
```

```text?output
3,1,2,4 4
null,null
```

The type stands between `.<` and `>`. `new Vector.<T>(length, fixed)` makes one filled with the
type's default; if `fixed` is `true` its length can't change. `new <T>[...]` makes one from
elements.

| | `Array` | `Vector` |
|---|---|---|
| Elements | Anything | One type |
| Reading beyond the end | `undefined` | Error 1125 |
| Writing beyond the end | Grows, leaving gaps | Only the place right after the last |
| Other properties | Can be added | Can't |

```as3
var v:Vector.<int> = new <int>[1, 2];
v[2] = 3;
try {
  v[9] = 10;
} catch (e:RangeError) {
  trace(e.message);
}
```

```text?output
Error #1125: The index 9 is out of range 3.
```

A `Vector.<Sprite>` isn't a `Vector.<DisplayObject>`, although a `Sprite` is a `DisplayObject`.
`Vector.<T>(list)` makes a new one of another type from a `Vector` or `Array`:

```as3
var words:Vector.<String> = Vector.<String>(["a", "b"]);
trace(words.join("+"));
```

```text?output
a+b
```

## Text and value of an object

Where an object is needed as text the player calls its `toString()`, as a number its `valueOf()`.
Give your classes a `toString()`; it makes `trace()` useful:

```as3?file=Money.as
package {
  public class Money {
    private var cents:int;

    public function Money(cents:int) {
      this.cents = cents;
    }

    public function toString():String {
      return "$" + (cents / 100).toFixed(2);
    }
  }
}
```

```as3
trace(new Money(1250));
trace("Total: " + new Money(5));
```

```text?output
$12.50
Total: $0.05
```

No `override` is needed: `Object` doesn't declare the method in the usual way.

## Properties made up on the spot

A class that extends `flash.utils.Proxy` answers for its properties by code. The methods to
override are in the namespace `flash_proxy`:

```as3?file=Echo.as
package {
  import flash.utils.Proxy;
  import flash.utils.flash_proxy;

  public dynamic class Echo extends Proxy {
    override flash_proxy function getProperty(name:*):* {
      return "you asked for " + name;
    }
  }
}
```

```as3
var echo:Echo = new Echo();
trace(echo.anything);
```

```text?output
you asked for anything
```

`setProperty`, `callProperty`, `hasProperty`, `deleteProperty` and three methods for loops
(`nextNameIndex`, `nextName`, `nextValue`) complete it.

## Prototypes

Beneath the classes there is still the mechanism ActionScript 1.0 had. Every class has a
`prototype` object, whose properties all its objects see:

```as3
Array.prototype.last = function():* {
  return this[this.length - 1];
};
Array.prototype.setPropertyIsEnumerable("last", false);

var list:* = [1, 2, 3];
trace(list.last());
for (var i:String in list) trace(i);
```

```text?output
3
0
1
2
```

Without the second statement, `for in` would show `last` in every array of the movie.

A function kept in a variable can be used with `new`, as constructors once were written:

```as3
var Point3:Function = function(x:Number, y:Number):void {
  this.x = x;
  this.y = y;
};
Point3.prototype.sum = function():Number {
  return this.x + this.y;
};
var p:Object = new Point3(3, 4);
trace(p.sum());
```

```text?output
7
```

Nothing of this is checked, and it is slower than a class. A class's own methods aren't in its
prototype and can't be replaced through it. Use it to add to built-in classes, if at all.
