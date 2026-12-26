# Array

A list of values, numbered from 0. It grows as needed.

```as
var a = ["x", "y"];
a.push("z");
a[4] = "far";
trace(a.length + ": " + a);
```

```text?output
5: x,y,z,undefined,far
```

## Making one

| Form | Makes |
|---|---|
| `[1, 2, 3]` | A list of these |
| `new Array()` | An empty one |
| `new Array(5)` | One of length 5, all `undefined` |
| `new Array(1, 2)` | A list of these |

`length:Number` is the number of elements: one more than the highest index. Setting it cuts the
list off, or makes it longer.

## Adding and removing

These change the array itself.

| Method | Does | Gives |
|---|---|---|
| `push(value:Object...):Number` | Adds at the end | The new length |
| `pop():Object` | Takes the last away | That element |
| `unshift(value:Object...):Number` | Adds at the start | The new length |
| `shift():Object` | Takes the first away | That element |
| `splice(start:Number, [count:Number], [value:Object...]):Array` | Takes `count` elements out at `start` (all the rest without `count`) and puts the values there | Those taken out |
| `reverse()` | Turns the order round | |

```as
var a = [1, 2, 3, 4, 5];
trace(a.splice(1, 2) + " / " + a);
a.splice(1, 0, "new");
trace(a);
trace(a.pop() + " " + a.shift() + " / " + a);
```

```text?output
2,3 / 1,4,5
1,new,4,5
5 1 / new,4
```

## Parts and text

These leave the array as it is.

| Method | Gives |
|---|---|
| `slice([start:Number], [end:Number]):Array` | The elements from `start` up to, not including, `end`; negative numbers count from the end |
| `concat(value:Object...):Array` | A new array with these added; the elements of arrays are added one by one |
| `join([separator:String]):String` | All as one text, with commas if nothing else is given |
| `toString():String` | The same with commas |

```as
var a = [1, 2, 3, 4];
trace(a.slice(1, 3) + " / " + a.slice(-2));
trace(a.concat([5, 6], 7).join("-"));
```

```text?output
2,3 / 3,4
1-2-3-4-5-6-7
```

`a.concat()` without arguments makes a copy. `b = a` doesn't: both are then the same array.

## Sorting

`sort([compare:Function], [options:Number]):Array` sorts the array itself and gives it. Without
options it compares as text, capitals first:

```as
var a = [3, 1, 10];
trace(a.sort());
trace(a.sort(Array.NUMERIC));
trace(a.sort(Array.NUMERIC | Array.DESCENDING));
```

```text?output
1,10,3
1,3,10
10,3,1
```

| Option | Value | |
|---|---|---|
| `Array.CASEINSENSITIVE` | 1 | Capitals and small letters are the same |
| `Array.DESCENDING` | 2 | Largest first |
| `Array.UNIQUESORT` | 4 | If two are equal, sorts nothing and gives 0 |
| `Array.RETURNINDEXEDARRAY` | 8 | Leaves the array alone and gives the order as a list of indexes |
| `Array.NUMERIC` | 16 | Compares as numbers |

Join several with `|`.

A compare function gets two elements and gives a negative number if the first belongs before the
second, a positive one if after, 0 if it doesn't matter:

```as
var words = ["pear", "fig", "banana"];
words.sort(function(a, b) {
  return a.length - b.length;
});
trace(words);
```

```text?output
fig,pear,banana
```

`sortOn(field:Object, [options:Object]):Array` sorts objects by one of their properties, or by
several in an array, each with its own options:

```as
var people = [{name: "Bob", age: 9}, {name: "Ann", age: 30}, {name: "Ann", age: 7}];
people.sortOn(["name", "age"], [0, Array.NUMERIC]);
for (var i = 0; i < people.length; i++) trace(people[i].name + " " + people[i].age);
```

```text?output
Ann 7
Ann 30
Bob 9
```

## Things to know

- There is no method to find a value. Go through the array with a loop.
- `delete a[1]` empties an element without closing the gap; use `splice()`.
- An array can have named properties as well, as every object can. They don't count in `length`.
  For a list by name use an [Object](object.md).
