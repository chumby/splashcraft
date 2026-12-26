# Object, Function and Error

## Object

The class all others extend. A plain object is a set of names with values:

```as
var stock = {tea: 5, cake: 2};
stock["milk"] = 1;
delete stock.cake;
for (var name in stock) trace(name + " " + stock[name]);
```

```text?output
milk 1
tea 5
```

`new Object()` and `{}` make an empty one. How objects, constructors and prototypes work is in the
language reference under [Objects and prototypes](../as2-language/objects.md).

| Member | Is |
|---|---|
| `hasOwnProperty(name:String):Boolean` | Whether the object itself, not its prototype, has the property |
| `isPropertyEnumerable(name:String):Boolean` | Whether `for..in` would show it |
| `isPrototypeOf(object:Object):Boolean` | Whether this is among the prototypes of `object` |
| `toString():String` | The object as text, `"[object Object]"` |
| `toLocaleString():String` | The same as `toString()` |
| `valueOf():Object` | The object itself, or the simple value it stands for |
| `constructor:Object` | The function that made it |
| `__proto__:Object` | Its prototype |
| `addProperty(name:String, get:Function, set:Function):Boolean` | Adds a property worked by functions |
| `watch(name:String, callback:Function, [data:Object]):Boolean` | Calls a function when a property is about to change |
| `unwatch(name:String):Boolean` | Ends that |
| `__resolve(name:String):Object` | A function you assign; called for properties that don't exist |
| `Object.registerClass(id:String, class:Function):Boolean` | Links a library symbol to a class (static) |

`prototype`, on a constructor, is the object whose properties all its objects see.

### addProperty

```as
var box = {width: 3, height: 4};
box.addProperty("area", function() {
  return this.width * this.height;
}, null);
trace(box.area);
box.area = 99;
trace(box.area);
```

```text?output
12
12
```

With `null` for the second function the property can't be set, and trying is ignored. In a class
use `get` and `set` functions instead.

### watch

The callback gets the name, the old value, the new one and your data. What it returns is the value
that is stored, so it can correct it. Forgetting the `return` stores `undefined`.

```as
var car = {speed: 0};
car.watch("speed", function(name, old, now, max) {
  return Math.min(now, max);
}, 100);
car.speed = 250;
trace(car.speed);
```

```text?output
100
```

It doesn't work for properties that are themselves worked by functions, which includes `_x` and the
like.

### __resolve

```as
var o = new Object();
o.__resolve = function(name) {
  return "no " + name;
};
o.tea = "tea";
trace(o.tea + ", " + o.milk);
```

```text?output
tea, no milk
```

### registerClass

Each instance of the symbol with this linkage identifier is made by the given constructor. Entering
an ActionScript 2.0 class in the symbol's Linkage does the same without code. The class has to
extend `MovieClip`. `null` ends the link.

```as?part
Object.registerClass("ShipSymbol", Ship);
attachMovie("ShipSymbol", "ship", 1);
```

## Function

| Member | Is |
|---|---|
| `call(this:Object, [argument...]):Object` | Calls the function with this `this` |
| `apply(this:Object, [arguments:Array]):Object` | The same, with the arguments in an array |
| `prototype:Object` | The prototype for objects made with `new` |
| `toString():String` | `"[type Function]"` |

```as
function show(a, b) {
  return this.name + a + b;
}
trace(show.call({name: "x"}, 1, 2));
trace(show.apply({name: "y"}, [3, 4]));
```

```text?output
x12
y34
```

Inside a function, `arguments` holds what it was called with; see
[Functions](../as2-language/functions.md#arguments).

## Error

For use with `throw` and `try`; the player itself throws none.

| Member | Is |
|---|---|
| `new Error([message:String])` | Makes one |
| `message:String` | The text |
| `name:String` | The kind, `"Error"` |
| `toString():String` | The message |

```as
try {
  throw new Error("Out of tea");
} catch (e:Error) {
  trace(e.name + ": " + e.message);
}
```

```text?output
Error: Out of tea
```
