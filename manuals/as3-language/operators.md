# Operators

## Precedence

From what binds tightest to what binds loosest. Operators in one row are worked out from left to
right, except where noted.

| Level | Operators | |
|---|---|---|
| 1 | `x.y` `x[y]` `x..y` `x.@y` `x::y` `f(x)` `new C(x)` `( )` | Access, call, grouping |
| 2 | `x++` `x--` | |
| 3 | `++x` `--x` `-x` `+x` `!x` `~x` `typeof` `void` `delete` | Right to left |
| 4 | `*` `/` `%` | |
| 5 | `+` `-` | |
| 6 | `<<` `>>` `>>>` | |
| 7 | `<` `<=` `>` `>=` `as` `in` `instanceof` `is` | |
| 8 | `==` `!=` `===` `!==` | |
| 9 | `&` | |
| 10 | `^` | |
| 11 | `\|` | |
| 12 | `&&` | |
| 13 | `\|\|` | |
| 14 | `? :` | Right to left |
| 15 | `=` `+=` `-=` `*=` `/=` `%=` `<<=` `>>=` `>>>=` `&=` `^=` `\|=` `&&=` `\|\|=` | Right to left |
| 16 | `,` | |

The bitwise operators bind more loosely than comparisons, which is a common trap:

```as3
trace(7 & 3 == 3);
trace((7 & 3) == 3);
```

```text?output
1
true
```

## Arithmetic

`+`, `-`, `*`, `/` and `%` (the remainder) calculate with numbers. The result is a `Number`; a
division always keeps its fraction. The remainder has the sign of the left side and works for
fractions too:

```as3
trace(7 / 2, 7 % 2, -7 % 2, 10.5 % 3);
trace(5 / 0, 5 % 0);
```

```text?output
3.5 1 -1 1.5
Infinity NaN
```

In strict mode an operand declared as anything but a number is an error, except with `+`:

```as3?error
trace("5" * 2);
```

```text?output
1067: Implicit coercion of a value of type String to an unrelated type Number.
```

An operand without a type is converted as [`Number()`](types.md#converting-and-casting) does.

### Addition and joining

`+` adds two numbers. If either side is a `String` it joins the two as text:

```as3
trace(1 + 2);
trace("1" + 2);
trace(1 + 2 + "3");
trace("sum: " + 1 + 2, "sum: " + (1 + 2));
trace("value: " + null);
```

```text?output
3
12
33
sum: 12 sum: 3
value: null
```

Of other values, `Boolean`, `null` and `undefined` count as numbers, and objects are joined as
text (a `Date` too). Two `XML` objects are put together in an `XMLList`.

## Increment and decrement

`++` and `--` add or take away 1. Before the variable, the result is the new value; after it, the
old one:

```as3
var i:int = 5;
trace(i++, i);
trace(++i, i);
```

```text?output
5 6
7 7
```

## Assignment

`=` puts the value on the right in the variable or property on the left. The result is the value,
so assignments can be chained. The other operators calculate and assign: `a += b` is `a = a + b`,
and just as there, whatever it takes to find `a` is done twice (a function call in it, say).

`&&=` and `||=` work as `&&` and `||` do. `||=` is handy to give something a value only if it has
none:

```as3
var options:Object = {};
options.speed ||= 10;
options.speed ||= 20;
trace(options.speed);

var a:int, b:int;
a = b = 4;
a <<= 2;
trace(a, b);
```

```text?output
10
16 4
```

With `||=`, "none" includes `0`, `""` and `false`.

## Comparison

`==` tells whether two values are equal after converting them to a common type, `===` whether they
are equal without. For two numbers there is no difference.

```as3
var n:* = 1, s:* = "1", nothing:* = null, missing:* = undefined;
trace(n == s, n === s);
trace(nothing == missing, nothing === missing);
trace(NaN == NaN);
var i:int = 1, f:Number = 1;
trace(i === f);
```

```text?output
true false
true false
false
true
```

Objects are equal only if they are the same object, whatever is in them. Strings are compared by
their text. `XML` has [rules of its own](xml.md#comparing).

```as3
trace([1] == [1]);
var a:Array = [1], b:Array = a;
trace(a == b);
```

```text?output
false
true
```

In strict mode a comparison of types that have nothing in common doesn't compile:

```as3?error
var n:int = 5;
trace(n == "5");
```

```text?output
1176: Comparison between a value with static type int and a possibly unrelated type String.
```

`<`, `<=`, `>` and `>=` compare two strings by their characters' codes, so capitals come before
small letters; anything else is compared as numbers. A comparison with `NaN` is always `false`.

```as3
trace("apple" < "banana", "Zoo" < "apple");
trace("10" < "9", 10 < 9);
```

```text?output
true true
true false
```

## Logic

`!`, `&&` and `||` take any values. As a condition these are false: `false`, `0`, `NaN`, `""`,
`null` and `undefined`. All else is true.

`&&` and `||` stop as soon as the outcome is certain and give the deciding value itself, not a
`Boolean`:

```as3
var name1:String = "";
trace(name1 || "nobody");
var list:Array = null;
trace(list && list.length);
trace(!"", !list, !5);
```

```text?output
nobody
null
true true false
```

`c ? a : b` gives `a` if `c` is true, else `b`; only that one is worked out.

## Bitwise

These work on 32-bit whole numbers:

| Operator | Result |
|---|---|
| `a & b` | Bits set in both |
| `a \| b` | Bits set in either |
| `a ^ b` | Bits set in just one |
| `~a` | All bits turned over |
| `a << n` | Moved left by `n` places |
| `a >> n` | Moved right, keeping the sign |
| `a >>> n` | Moved right, filled with zeros; the result is a `uint` |

```as3
var colour:uint = 0x3366CC;
var red:uint = colour >> 16 & 0xFF;
var blue:uint = colour & 0xFF;
trace(red.toString(16), blue.toString(16));
trace(-8 >> 1, -8 >>> 28);
trace(~5, 3000000000 | 0);
```

```text?output
33 cc
-4 15
-6 -1294967296
```

Only the lowest five bits of `n` count: a move by 32 is none at all.

## Types

| Operator | Result |
|---|---|
| `v is T` | Whether `v` is a `T` |
| `v as T` | `v` if it is a `T`, otherwise `null` |
| `typeof v` | A word for the kind of value |
| `v instanceof T` | Whether `T`'s prototype is among `v`'s; the older form of `is`, and doesn't know interfaces |

The first three are described under [Values and types](types.md#asking-for-the-type).

## Objects

| Operator | Does |
|---|---|
| `o.name` | The property of that name |
| `o[x]` | The property whose name is the value of `x`, or an array's element |
| `new C(a, b)` | Makes an object of class `C` |
| `delete o.name` | Removes a dynamic property; the result says whether it is gone |
| `"name" in o` | Whether `o` has the property |
| `o.ns::name` | The property `name` in the [namespace](namespaces.md) `ns` |

```as3
var o:Object = {a: 1, b: 2};
var key:String = "b";
trace(o.a, o[key]);
trace("a" in o, delete o.a, "a" in o);
trace(0 in [5], 1 in [5]);
```

```text?output
1 2
true true false
true false
```

`new` without parentheses is allowed when there are no arguments: `new Sprite`. If what comes
after `new` isn't a plain name, put it in parentheses: `new (classes[i])(5)`.

Brackets get round the compiler's check of names, even on objects with a fixed set of
properties. The player still checks: a name that isn't there throws error 1069.

The operators for XML (`..`, `.@`, `.( )`) are on [its own page](xml.md).

## Comma and void

A comma works out both sides and gives the right one. Its use is in a `for` loop's head. `void x`
works out `x` and gives `undefined`.

```as3
for (var i:int = 0, j:int = 9; i < j; i += 3, j -= 3) trace(i, j);
```

```text?output
0 9
3 6
```
