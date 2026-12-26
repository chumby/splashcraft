# Values and types

## The data types

Every value has one of these types. `typeof` names it:

| Type | `typeof` gives | Values |
|---|---|---|
| Number | `"number"` | 64-bit floating-point numbers, `NaN`, `Infinity`, `-Infinity` |
| String | `"string"` | Text |
| Boolean | `"boolean"` | `true`, `false` |
| Undefined | `"undefined"` | `undefined` |
| Null | `"null"` | `null` |
| Object | `"object"` | Collections of properties, arrays, dates, instances of classes |
| MovieClip | `"movieclip"` | Movie clips on the stage |
| Function | `"function"` | Functions and classes |

```as
trace(typeof 12);
trace(typeof "12");
trace(typeof [1, 2]);
trace(typeof null);
trace(typeof _root);
trace(typeof trace);
```

```text?output
number
string
object
null
movieclip
function
```

Numbers, strings and Booleans (with `null` and `undefined`) are *primitive*: assigning one or
passing it to a function copies the value. All others are held by *reference*: a copy of the
variable leads to the same object.

```as
var a = 5;
var b = a;
b++;
trace(a);

var list = [1];
var same = list;
same.push(2);
trace(list);
```

```text?output
5
1,2
```

## Numbers

There is one numeric type for whole numbers and fractions. Whole numbers are exact up to 2 to
the power 53 (about 9 * 10^15). Fractions are held in binary, so few decimal ones are exact:

```as
trace(0.1 + 0.2);
trace(0.1 + 0.2 == 0.3);
```

```text?output
0.3
false
```

The text of a number has at most 15 significant digits, which is why the first line looks right.
To compare computed fractions, check that they are close: `Math.abs(a - b) < 0.0001`.

Three values aren't ordinary numbers:

- `Infinity` and `-Infinity`, from dividing by zero or going over the largest number;
- `NaN` (not a number), from arithmetic that has no answer. Test for it with `isNaN()`;
  [comparing with it](operators.md#comparison) misleads.

```as
trace(1 / 0);
trace(0 / 0);
trace(isNaN(0 / 0));
```

```text?output
Infinity
NaN
true
```

The [bitwise operators](operators.md#bitwise) work on whole numbers of 32 bits.

## Strings

A string is a sequence of characters that can't change: every string method returns a new one.
Characters are counted from 0. There is no type for a single character, and brackets don't reach
one:

```as
var s = "abc";
trace(s.length);
trace(s.charAt(1));
trace(s[1]);
```

```text?output
3
b
undefined
```

## Booleans

Any value can stand where a condition is expected; it is [converted](#to-boolean).

## Undefined and null

`undefined` is what a variable, property or parameter has before it gets a value, and what
reading a name that doesn't exist gives. `null` is a value a script assigns to say "no object".
They are equal with `==` and different with `===`:

```as
var a;
trace(a);
trace(null == undefined);
trace(null === undefined);
```

```text?output
undefined
true
false
```

## Objects and wrappers

`Number`, `String` and `Boolean` are also classes, and `new Number(5)` makes an object that holds
a number. There is almost never a reason to: the methods work on primitive values as they are,
and an object is always true as a condition.

```as
var no = new Boolean(false);
if (no) trace("an object is true");
trace(typeof new Number(5));
trace("abc" instanceof String);
```

```text?output
an object is true
object
false
```

## Declaring types

A variable, a parameter and a function's result can be given a type after a colon:

```as
var total:Number = 0;
var names:Array = [];

function repeat(s:String, times:Number):String {
  var out:String = "";
  for (var i:Number = 0; i < times; i++) out += s;
  return out;
}

trace(repeat("ab", 3));
```

```text?output
ababab
```

A type is a class or interface, built in or your own. `Void` is for a function that returns
nothing. There is no name for "any type": leave the type out, and nothing is checked.
`Object` takes a value of any type too, and any property of it can be used.

Types are only for the compiler. They cost nothing when the movie plays, and nothing is checked
or converted then: a value that slips past the compiler stays what it is.

```as
var list = ["one"];
var n:Number = list[0];
trace(n);
```

```text?output
one
```

### What the compiler checks

With declared types, the compiler reports:

- a value of the wrong type assigned, passed or returned;
- a property or method the class doesn't have, unless the class is
  [dynamic](classes.md#dynamic-classes);
- a private member used from outside.

```as?error
var x:Number = 5;
x = "five";
```

```text?output
Type mismatch in assignment statement: found String where Number is required.
```

```as?error
var d:Date = new Date();
d.colour = 1;
```

```text?output
There is no property with the name 'colour'.
```

It doesn't check what it can't know: elements of an array, values of variables without a type,
results of functions without one, and whatever is reached through brackets. `null` and
`undefined` fit every type. Too many or too few arguments are accepted.

### Casts

`ClassName(value)` tells the compiler to treat a value as an instance of a class. It is also
checked when the movie plays (from SWF 7): a value that isn't one gives `null`.

```as
var o:Object = new Date(2000, 0, 1);
var clip:MovieClip = MovieClip(o);
trace(clip);
trace(MovieClip(_root));
```

```text?output
null
_level0
```

The names that are conversion functions do something else instead: `Number(x)`, `String(x)`,
`Boolean(x)` convert, `Array(x)` makes an array holding `x`, `Object(x)` makes an object of a
primitive value, and `Date(x)` gives the current date as text.

## Conversion

The player converts values without being asked wherever an operator or function needs another
type.

### To number

| From | Becomes |
|---|---|
| `undefined` | `NaN` (0 up to SWF 6) |
| `null` | `NaN` (0 up to SWF 6) |
| `true`, `false` | 1, 0 |
| String | The number it spells, else `NaN`; an empty string is `NaN` |
| Object | What its `valueOf()` method returns, else `NaN` |

A string has to be a number as a whole: spaces may stand before it but nothing after it.
Hexadecimal and octal forms count. `parseInt()` and `parseFloat()` are more forgiving: they read
as far as they can.

```as
trace("12" * 1);
trace("12px" * 1);
trace("0x10" * 1);
trace(parseInt("12px"));
trace(Number(""));
trace(Number(true));
```

```text?output
12
NaN
16
12
NaN
1
```

### To string

| From | Becomes |
|---|---|
| Number | Its digits, up to 15 significant ones; an exponent from 1e+15 and below 0.00001 |
| `true`, `false` | `"true"`, `"false"` |
| `null` | `"null"` |
| `undefined` | `"undefined"` (empty up to SWF 6) |
| Array | Its elements joined by commas |
| Movie clip | Its path, such as `_level0.ball_mc` |
| Function | `"[type Function]"` |
| Other object | What its `toString()` method returns, usually `"[object Object]"` |

```as
trace(100 + "");
trace([1, [2, 3]] + "");
trace({} + "");
trace("value: " + undefined);
```

```text?output
100
1,2,3
[object Object]
value: undefined
```

### To Boolean

| From | Becomes |
|---|---|
| Number | `false` for 0 and `NaN`, else `true` |
| String | `false` when empty, else `true` (up to SWF 6: as its number) |
| `null`, `undefined` | `false` |
| Object, movie clip, function | `true` |

```as
trace(Boolean("false"));
trace(Boolean(""));
trace(Boolean(NaN));
trace(Boolean([]));
```

```text?output
true
false
false
true
```

### Objects of your own

An operator that needs a primitive value calls the object's `valueOf()` method; where text is
needed, `String()` and `trace()` call `toString()`. Defining them gives a class sensible
behaviour:

```as?file=Money.as
class Money {
  private var cents:Number;

  function Money(cents:Number) {
    this.cents = cents;
  }

  function valueOf():Number {
    return cents;
  }

  function toString():String {
    return "$" + Math.floor(cents / 100) + "." + (cents % 100);
  }
}
```

```as
var a = new Money(150);
var b = new Money(275);
trace(a);
trace(a + b);
trace(b > a);
```

```text?output
$1.50
425
true
```
