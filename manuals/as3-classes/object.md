# Object, Function and Class

## Object

The class all others extend. A plain object, `{}` or `new Object()`, is a set of names with
values.

```as3
var stock:Object = {tea: 5};
stock.cake = 2;
stock["milk"] = 1;
delete stock.cake;
trace("tea" in stock, stock.cake);

var total:int = 0;
for each (var n:int in stock) total += n;
trace(total);
```

```text?output
true undefined
6
```

`for..in` goes through the names, `for each..in` through the values, in no particular order.

| Member | Is |
|---|---|
| `hasOwnProperty(name:String):Boolean` | Whether the object has the property, a class's members included |
| `propertyIsEnumerable(name:String):Boolean` | Whether `for..in` shows it |
| `setPropertyIsEnumerable(name:String, isEnum:Boolean = true):void` | Hides it from `for..in`, or shows it again |
| `isPrototypeOf(object:Object):Boolean` | Whether this is among the prototypes of `object` |
| `toString():String`, `toLocaleString():String` | `"[object Object]"`; most classes give something better |
| `valueOf():Object` | The object itself, or the simple value it stands for |
| `constructor:Object` | The class that made it |
| `prototype:Object` | Of a class: an object whose properties all its objects see |

## Dictionary

`flash.utils.Dictionary`: like an object, but any object can be a key, not just a text.

```as3
import flash.utils.Dictionary;

var ages:Dictionary = new Dictionary();
var ann:Object = {name: "Ann"};
ages[ann] = 31;
trace(ages[ann], ages[{name: "Ann"}]);
for (var key:Object in ages) trace(key.name);
delete ages[ann];
```

```text?output
31 undefined
Ann
```

`new Dictionary(weakKeys:Boolean = false)` makes one. With `weakKeys` an object that is a key can
still be cleared from memory when nothing else refers to it. There is no property for the number
of entries; count them in a loop.

## Function

| Member | Is |
|---|---|
| `call(thisObject:* = null, ...arguments):*` | Calls the function with this `this` |
| `apply(thisObject:* = null, arguments:* = null):*` | The same, with the arguments in an array |
| `length:int` | How many parameters it declares (read only) |
| `prototype:Object` | For functions used with `new` |

```as3
function add(a:int, b:int):int {
  return a + b;
}
trace(add.apply(null, [3, 4]), add.length);
```

```text?output
7 2
```

A method keeps its own object: `call()` can't give it another `this`.

## Class

The type of classes themselves. `new C()` works with a variable `C` of this type, and `is` and
`as` take one.

```as3
import flash.display.*;

var kinds:Array = [Sprite, Shape];
for each (var Kind:Class in kinds) {
  var thing:DisplayObject = new Kind();
  trace(thing is Sprite, Object(thing).constructor == Kind);
}
```

```text?output
true true
false true
```

## Proxy

`flash.utils.Proxy`: a class to extend, whose objects decide for themselves what `o.name` means.
Override its methods, which are in the namespace `flash_proxy`.

```as3?file=Defaults.as
package {
  import flash.utils.Proxy;
  import flash.utils.flash_proxy;

  public dynamic class Defaults extends Proxy {
    private var values:Object = {};

    override flash_proxy function getProperty(name:*):* {
      return name in values ? values[name] : "none";
    }
    override flash_proxy function setProperty(name:*, value:*):void {
      values[name] = value;
    }
  }
}
```

```as3
var d:Defaults = new Defaults();
d.tea = 5;
trace(d.tea, d.cake);
```

```text?output
5 none
```

| Method | Is called for |
|---|---|
| `getProperty(name:*):*`, `setProperty(name:*, value:*):void` | `o.name`, `o.name = value` |
| `callProperty(name:*, ...arguments):*` | `o.name()` |
| `hasProperty(name:*):Boolean`, `deleteProperty(name:*):Boolean` | `name in o`, `delete o.name` |
| `getDescendants(name:*):*`, `isAttribute(name:*):Boolean` | `o..name`; whether a name was written with `@` |
| `nextNameIndex(index:int):int`, `nextName(index:int):String`, `nextValue(index:int):*` | Loops: the number after `index`, 0 to end; the name and the value of a number |
