# Vector

A list whose elements all have one type, from player 10. The type stands in angle brackets with a
dot: `Vector.<int>`. No import is needed.

```as3
var v:Vector.<Number> = new Vector.<Number>();
v.push(1, 2.5);
trace(v, v.length);

var words:Vector.<String> = new <String>["a", "b"];
trace(words.join("-"));

var fromArray:Vector.<int> = Vector.<int>([1, 2, 3]);
trace(fromArray);
```

```text?output
1,2.5 2
a-b
1,2,3
```

| Form | Makes |
|---|---|
| `new Vector.<T>(length:uint = 0, fixed:Boolean = false)` | One of this length, filled with 0, `null` or `false` |
| `new <T>[a, b, c]` | One of these values |
| `Vector.<T>(list)` | One from an array or another vector |

## Differences from Array

- Elements are converted to the type as they are stored, and checked by the compiler.
- There are no gaps. You can set the element just after the last, but none beyond: that is error
  1125, and so is *reading* outside the list.
- With `fixed` the length can't change; trying is error 1126.
- `sort()` needs a compare function or options, and there is no `sortOn()`.
- It is faster, most of all for `int`, `uint` and `Number`.
- `Vector.<Sprite>` isn't a `Vector.<DisplayObject>`, though a sprite is a display object.

```as3
var v:Vector.<int> = new Vector.<int>(3, true);
trace(v);
try {
  v.push(1);
} catch (e:RangeError) {
  trace(e.errorID);
}
try {
  trace(v[3]);
} catch (e:RangeError) {
  trace(e.errorID);
}
```

```text?output
0,0,0
1126
1125
```

## Members

`T` is the type of the elements.

| Member | Is |
|---|---|
| `length:uint` | The number of elements |
| `fixed:Boolean` | Whether the length is fixed; can be set at any time |
| `push(...values):uint`, `pop():T` | Adds, removes at the end |
| `unshift(...values):uint`, `shift():T` | Adds, removes at the start |
| `splice(start:int, count:uint = 4294967295, ...values):Vector.<T>` | Takes elements out and puts others in |
| `slice(start:int = 0, end:int = 16777215):Vector.<T>` | A copy of a part |
| `concat(...vectors):Vector.<T>` | A new one with others of the same type added |
| `reverse():Vector.<T>` | Turns the order round |
| `sort(compare:*):Vector.<T>` | Sorts, by a function `(a:T, b:T):Number` |
| `join(separator:String = ","):String`, `toString():String`, `toLocaleString():String` | As text |
| `indexOf(value:T, from:int = 0):int`, `lastIndexOf(value:T, from:int = 0x7fffffff):int` | Where a value is, or -1 |
| `forEach(callback:Function, thisObject:Object = null):void`, `map(callback:Function, thisObject:Object = null):Vector.<T>`, `filter(callback:Function, thisObject:Object = null):Vector.<T>`, `some(callback:Function, thisObject:Object = null):Boolean`, `every(callback:Function, thisObject:Object = null):Boolean` | As for [Array](array.md#a-function-for-each-element) |

```as3
var v:Vector.<Number> = new <Number>[3, 1, 2];
v.sort(function(a:Number, b:Number):Number {
  return b - a;
});
trace(v);
```

```text?output
3,2,1
```
