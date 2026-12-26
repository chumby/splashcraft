# Values and types

Every value has a type, which is a class. Every variable, parameter and result can be declared
with a type, and then holds only values of it: the compiler checks what it can, and the player
converts or refuses the rest.

## The types

| Type | Values | Default |
|---|---|---|
| `Boolean` | `true` and `false` | `false` |
| `int` | Whole numbers from -2147483648 to 2147483647 | `0` |
| `uint` | Whole numbers from 0 to 4294967295 | `0` |
| `Number` | All numbers, whole and fractional | `NaN` |
| `String` | Text | `null` |
| `Object` | Any object | `null` |
| Any other class or interface | Its objects, and those of classes that extend or implement it | `null` |
| `*` | Anything | `undefined` |
| `void` | Nothing; only as a function's result | |

The default is what a variable holds until it gets a value:

```as3
var b:Boolean, i:int, n:Number, s:String, o:Object, any:*;
trace(b, i, n, s, o, any);
```

```text?output
false 0 NaN null null undefined
```

A variable without a declared type is of type `*`.

`Boolean`, `int`, `uint`, `Number` and `String` are the *primitive* types. Their values can't be
changed, only replaced, so it never matters whether two variables share one. All other values are
objects, which variables refer to:

```as3
var a:Array = [1, 2];
var b:Array = a;
b.push(3);
trace(a);
```

```text?output
1,2,3
```

## Numbers

`Number` is a 64-bit floating-point number. It holds whole numbers exactly up to 9007199254740992,
and fractions as nearly as binary allows:

```as3
trace(0.1 + 0.2);
trace(1 / 3);
trace(1 / 0, -1 / 0, 0 / 0);
```

```text?output
0.30000000000000004
0.3333333333333333
Infinity -Infinity NaN
```

`NaN` ("not a number") is the result of a calculation that has none. It isn't equal to anything,
not even itself; test with `isNaN()`.

`int` and `uint` are for counting, indexes, colours and bits. Arithmetic on them can give a
`Number`: a division keeps its fraction, and a sum that is too large isn't cut off. Only putting
the result in an `int` variable does that:

```as3
var i:int = 7;
trace(i / 2);
var half:int = i / 2;
trace(half);

var big:int = int.MAX_VALUE;
trace(big + 1);
big++;
trace(big);
```

```text?output
3.5
3
2147483648
-2147483648
```

A `uint` that goes below zero comes back at the top, which makes a countdown to below zero
endless:

```as3
var u:uint = 0;
u--;
trace(u);
```

```text?output
4294967295
```

Use `uint` for colours and bit patterns and `int` for everything that counts.

## Strings

A `String` is a sequence of 16-bit characters. Its methods never change it; they give a new one.
A character is had by `charAt()`; brackets don't work on a string.

```as3
var s:String = "splash";
trace(s.length, s.charAt(0), s.toUpperCase(), s);
```

```text?output
6 s SPLASH splash
```

## null and undefined

`null` is the absence of an object. A variable of a class type or `String` holds it until it is
given an object, and it can be assigned to let go of one.

`undefined` is the absence of any value. Only a variable of type `*` can hold it. It is also what
reading a property that isn't there gives, for an object that can have any property (see
[dynamic objects](objects.md)). Stored in a typed variable it becomes the type's default:

```as3
var o:Object = {};
trace(o.size);
var n:int = o.size;
var s:String = o.size;
trace(n, s);
trace(null == undefined, null === undefined);
```

```text?output
undefined
0 null
true false
```

## The compiler's check

In strict mode the compiler refuses a value whose declared type can't fit:

```as3?error
var n:int = "12";
```

```text?output
1067: Implicit coercion of a value of type String to an unrelated type int.
```

| From | To | |
|---|---|---|
| `int`, `uint`, `Number` | Each other | Allowed; converted |
| Anything | `Boolean` | Allowed; converted, some with a warning |
| Anything | `*` or `Object` | Allowed |
| `*` | Anything | Allowed; converted or refused by the player |
| A class | The class it extends, an interface it implements | Allowed |
| A class | A class that extends it, or `Object` to any class | Error 1118: say so with a [cast](#converting-and-casting) |
| Anything else | | Error 1067 |

A variable of type `Object` counts as "might be anything" only when you read a property from it.
Its properties are of type `*`:

```as3
var o:Object = {size: 5};
var n:int = o.size;
trace(n);
```

```text?output
5
```

## The player's check

A value whose type the compiler can't know is checked when it is stored or passed:

- into a primitive type, it is converted, silently, by the table below;
- into any other class, it has to be an object of that class, `null` or `undefined`; anything else
  throws error 1034.

```as3
var any:* = "12 apples";
var n:int = any;
trace(n);
try {
  var list:Array = any;
} catch (e:TypeError) {
  trace(e.errorID);
}
```

```text?output
0
1034
```

## Converting and casting

A type's name used as a function converts to it, or checks that a value has it:

```as3
trace(int("42") + 1);
trace(int(3.9), int(-3.9));
trace(Number("3.5"), Number("3.5em"));
trace(String(42) + 1);
trace(Boolean("no"), Boolean(""));
```

```text?output
43
3 -3
3.5 NaN
421
true false
```

What the primitive types make of a value:

| Value | `Number(v)` | `int(v)` | `String(v)` | `Boolean(v)` |
|---|---|---|---|---|
| `undefined` | `NaN` | `0` | `"undefined"` | `false` |
| `null` | `0` | `0` | `"null"` | `false` |
| `true`, `false` | `1`, `0` | `1`, `0` | `"true"`, `"false"` | itself |
| `NaN` | `NaN` | `0` | `"NaN"` | `false` |
| `0` | `0` | `0` | `"0"` | `false` |
| Another number | itself | Without its fraction | Its digits | `true` |
| `""` | `0` | `0` | itself | `false` |
| `"12"`, `" 12 "`, `"0xC"` | `12` | `12` | itself | `true` |
| `"12px"`, `"x"` | `NaN` | `0` | itself | `true` |
| An object | From its `valueOf()` | The same | From its `toString()` | `true` |

`int()` of a number too large for it keeps the lowest 32 bits; it doesn't stop at the limit.
`parseInt()` and `parseFloat()` read a number from the start of a text and ignore what follows:

```as3
trace(parseInt("12px"), parseInt("ff", 16), parseFloat("3.5em"));
```

```text?output
12 255 3.5
```

`String(null)` and storing `null` in a `String` variable are two things: the first makes the
four-letter text, the second leaves `null`.

For other classes there are two ways to say what a value is:

| | If it is of that class | If it isn't |
|---|---|---|
| `Sprite(v)` | The object | Throws error 1034 |
| `v as Sprite` | The object | Gives `null` |

```as3
var any:Object = new Sprite();
trace((any as Sprite) != null);
trace(any as Array);
try {
  trace(Array(any).length);
  trace(TextField(any));
} catch (e:Error) {
  trace(e.errorID);
}
```

```text?output
true
null
1
1034
```

`Array` and `Date` are exceptions, as this shows: `Array(v)` makes a new array of its arguments,
and `Date()` gives the time as text. Use `as` with these.

A cast suits where another type would be a mistake, as it says at once what is wrong. `as` suits
where it may be one of several; test the result for `null`.

## Asking for the type

`is` tells whether a value belongs to a class or interface, `typeof` gives a word for its kind:

```as3
var v:* = 5;
trace(v is int, v is uint, v is Number, v is String);
v = -5.5;
trace(v is int, v is uint, v is Number);
trace(new Sprite() is DisplayObject);
trace(null is Object);
```

```text?output
true true true false
false false true
true
false
```

For numbers `is` looks at the value: 5 is an `int`, a `uint` and a `Number` at once, wherever it
came from.

| Value | `typeof` |
|---|---|
| `undefined` | `"undefined"` |
| A `Boolean` | `"boolean"` |
| Any number | `"number"` |
| A `String` | `"string"` |
| A function | `"function"` |
| `XML`, `XMLList` | `"xml"` |
| Any other object, `null`, a class | `"object"` |

`getQualifiedClassName()` in `flash.utils` gives the name of the class itself.

## Classes as values

A class is an object too, of the type `Class`. It can be kept in a variable and used with `new`:

```as3
var kind:Class = Array;
var list:Object = new kind(1, 2, 3);
trace(list.length, kind);
```

```text?output
3 [class Array]
```

`getDefinitionByName()` in `flash.utils` finds a class by its name as text, provided the movie
contains it. The compiler puts in only classes that some code mentions.
