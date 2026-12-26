# Array

A list of values of any type, numbered from 0. It grows as needed. For many values of one type a
[Vector](vector.md) is faster and safer.

| Form | Makes |
|---|---|
| `[1, 2, 3]` | A list of these |
| `new Array()` | An empty one |
| `new Array(5)` | One of length 5, all `undefined` |
| `new Array(1, 2)` | A list of these |

`length:uint` is the number of elements. Setting it cuts the list off, or makes it longer.

## Adding and removing

These change the array itself.

| Method | Does | Gives |
|---|---|---|
| `push(...values):uint` | Adds at the end | The new length |
| `pop():*` | Takes the last away | That element |
| `unshift(...values):uint` | Adds at the start | The new length |
| `shift():*` | Takes the first away | That element |
| `splice(start:int, count:uint, ...values):*` | Takes `count` elements out at `start` (all the rest without `count`) and puts the values there | Those taken out |
| `reverse():Array` | Turns the order round | The array |

```as3
var a:Array = [1, 2, 3, 4, 5];
trace(a.splice(1, 2), "/", a);
a.splice(1, 0, "new");
trace(a);
trace(a.pop(), a.shift(), "/", a);
```

```text?output
2,3 / 1,4,5
1,new,4,5
5 1 / new,4
```

## Parts and searching

These leave the array as it is.

| Method | Gives |
|---|---|
| `slice(start:int = 0, end:int = 16777215):Array` | The elements from `start` up to, not including, `end`; negative numbers count from the end |
| `concat(...values):Array` | A new array with these added; the elements of arrays are added one by one |
| `join(separator:* = ","):String` | All as one text |
| `toString():String`, `toLocaleString():String` | The same with commas |
| `indexOf(value:*, from:int = 0):int` | Where a value first occurs, or -1 |
| `lastIndexOf(value:*, from:int = 0x7fffffff):int` | Where it last occurs, or -1 |

The search uses `===`: `"5"` isn't `5`, and an object is found only if it is the same object.
`a.concat()` makes a copy.

## A function for each element

Each method takes a function `(value:*, index:int, list:Array)` and, if you like, an object to be
`this` in it.

| Method | Gives |
|---|---|
| `forEach(callback:Function, thisObject:* = null):void` | Nothing; just calls it |
| `map(callback:Function, thisObject:* = null):Array` | A new array of what the function returns |
| `filter(callback:Function, thisObject:* = null):Array` | A new array of the elements for which it returns `true` |
| `some(callback:Function, thisObject:* = null):Boolean` | Whether it returns `true` for any; stops there |
| `every(callback:Function, thisObject:* = null):Boolean` | Whether it returns `true` for all; stops at the first `false` |

```as3
var a:Array = [3, 1, 10];
trace(a.map(function(n:Number, i:int, list:Array):Number {
  return n * 2;
}));
trace(a.filter(function(n:Number, i:int, list:Array):Boolean {
  return n > 2;
}));
trace(a.indexOf(10), a.indexOf(7));
```

```text?output
6,2,20
3,10
2 -1
```

The function must take all three parameters, or the player reports a wrong number of arguments.

## Sorting

`sort(...arguments):*` sorts the array itself and gives it. It takes a compare function, options,
or both. Without them it compares as text, capitals first. `sortOn(names:*, options:* = 0):*`
sorts objects by a property, or by several in an array, each with its own options.

| Option | Value | |
|---|---|---|
| `Array.CASEINSENSITIVE` | 1 | Capitals and small letters are the same |
| `Array.DESCENDING` | 2 | Largest first |
| `Array.UNIQUESORT` | 4 | If two are equal, sorts nothing and gives 0 |
| `Array.RETURNINDEXEDARRAY` | 8 | Leaves the array alone and gives the order as a list of indexes |
| `Array.NUMERIC` | 16 | Compares as numbers |

```as3
var a:Array = [3, 1, 10];
trace(a.sort());
trace(a.sort(Array.NUMERIC | Array.DESCENDING));

var words:Array = ["pear", "fig", "banana"];
words.sort(function(a:String, b:String):Number {
  return a.length - b.length;
});
trace(words);

var people:Array = [{name: "Ann", age: 30}, {name: "Bob", age: 9}, {name: "Ann", age: 7}];
people.sortOn(["name", "age"], [0, Array.NUMERIC]);
for each (var p:Object in people) trace(p.name, p.age);
```

```text?output
1,10,3
10,3,1
fig,pear,banana
Ann 7
Ann 30
Bob 9
```
