# Operators

## Precedence

From what binds tightest to what binds loosest. Operators in one row are worked out from left to
right, except where noted.

| Level | Operators | |
|---|---|---|
| 1 | `x.y` `x[y]` `f(x)` `new C(x)` `( )` | Access, call, grouping |
| 2 | `x++` `x--` | |
| 3 | `++x` `--x` `-x` `+x` `!x` `~x` `typeof` `void` `delete` | Right to left |
| 4 | `*` `/` `%` | |
| 5 | `+` `-` | Also `add`, up to SWF 7 |
| 6 | `<<` `>>` `>>>` | |
| 7 | `<` `<=` `>` `>=` `instanceof` | |
| 8 | `==` `!=` `===` `!==` | Also `eq` `ne` `lt` `gt` `le` `ge` |
| 9 | `&` | |
| 10 | `^` | |
| 11 | `\|` | |
| 12 | `&&` | Also `and` |
| 13 | `\|\|` | Also `or` |
| 14 | `? :` | Right to left |
| 15 | `=` `+=` `-=` `*=` `/=` `%=` `<<=` `>>=` `>>>=` `&=` `^=` `\|=` | Right to left |
| 16 | `,` | Only in `for` and in parentheses |

The bitwise operators bind more loosely than comparisons, which is a common trap:

```as
trace(7 & 3 == 3);
trace((7 & 3) == 3);
```

```text?output
1
true
```

## Arithmetic

| Operator | Gives |
|---|---|
| `a + b` | The sum, or the two joined as text; see below |
| `a - b` | The difference |
| `a * b` | The product |
| `a / b` | The quotient, with its fraction: `5 / 2` is 2.5 |
| `a % b` | The remainder, with the sign of `a`; works on fractions too |
| `-a` | The negative |
| `+a` | `a` itself |

All but `+` convert their operands to numbers.

```as
trace("6" * "7");
trace(-5 % 3);
trace(5.5 % 2);
trace("5" - 2);
```

```text?output
42
-2
1.5
3
```

In ActionScript 2.0 the unary `+` is only a sign and *doesn't* convert a string to a number, as
it does in JavaScript. Use `Number()`:

```as
var s = "3";
trace(+s + 1);
trace(Number(s) + 1);
```

```text?output
31
4
```

### Addition and joining

If either operand of `+` is a string, both become text and are joined; otherwise they are added
as numbers. Going from left to right, one string turns everything after it into text:

```as
trace(3 + 4 + "5");
trace("5" + 3 + 4);
trace("Total: " + (3 + 4));
```

```text?output
75
534
Total: 7
```

An object is first asked for its primitive value (`valueOf()`; for a `Date`, its text).

## Increment and decrement

`++` and `--` add and take away 1. Before the variable they give the new value, after it the old
one:

```as
var i = 5;
trace(i++);
trace(++i);
trace(i);
```

```text?output
5
7
7
```

## Assignment

`a = b` gives `a` the value of `b`, and is itself an expression with that value, so
`a = b = 0` sets both. The left side has to be a variable or a property.

`a += b` is short for `a = a + b`, and so with the others: `-=` `*=` `/=` `%=` `<<=` `>>=` `>>>=`
`&=` `^=` `|=`.

The left side of these is worked out twice, once to read and once to write. It matters only when
it has a side effect:

```as
var i = 0;
var list = [5, 6, 7];
list[i++] += 10;
trace(list);
trace(i);
```

```text?output
16,6,7
2
```

Here the 6 of the second element would have been overwritten had `i++` stood on the right.

## Comparison

`==` and `!=` test for equal values, converting if the types differ:

- `null` and `undefined` equal each other and nothing else;
- a number and a string are compared as numbers;
- a Boolean is first made a number;
- an object and a primitive value are compared by the object's `valueOf()`;
- two objects are equal only if they are the same object.

`===` and `!==` don't convert: values of different types are never equal.

```as
trace("1" == 1);
trace("1" === 1);
trace(null == 0);
trace([1] == [1]);
```

```text?output
true
false
false
false
```

`<`, `<=`, `>` and `>=` compare two strings by their characters' codes and anything else as
numbers:

```as
trace("10" < "9");
trace("10" < 9);
trace("apple" < "banana");
trace("a" < "B");
```

```text?output
true
false
true
false
```

Capitals come before small letters, so compare `a.toLowerCase()` with `b.toLowerCase()` to
ignore case.

`NaN` needs care. `<` and `>` with it give `undefined`, which counts as false. `<=` and `>=` are
compiled as "not greater" and "not less", so they give `true`. And from version 7 the player
takes `NaN` to equal `NaN`, against the ECMAScript standard. Test with `isNaN()` first:

```as
var n = Number("no number");
trace(n < 1);
trace(n >= 1);
trace(n == n);
trace(isNaN(n));
```

```text?output
undefined
true
true
true
```

## Logic

`&&`, `||` and `!` treat their operands as conditions. `&&` and `||` don't evaluate the second
operand if the first settles the matter, and their result is the last operand evaluated, *not*
necessarily `true` or `false`:

```as
trace(1 && 2);
trace(0 || "default");
trace(null && neverCalled());
var text = "text";
trace(!text);
```

```text?output
2
default
null
false
```

That makes `||` a short way to give a default, where 0 and an empty string aren't valid values:
`title = title || "Untitled"`.

`condition ? a : b` gives `a` if the condition holds, else `b`. Only the one chosen is evaluated.

```as
var score = 7;
trace(score > 5 ? "high" : "low");
```

```text?output
high
```

## Bitwise

These turn their operands into 32-bit whole numbers, dropping any fraction, and work on the bits.

| Operator | Gives |
|---|---|
| `a & b` | Bits set in both |
| `a \| b` | Bits set in either |
| `a ^ b` | Bits set in exactly one |
| `~a` | Every bit turned over |
| `a << n` | The bits moved `n` places to the left |
| `a >> n` | Moved to the right, keeping the sign |
| `a >>> n` | Moved to the right, filled with zeros |

The result is a signed number, except that of `>>>`. The usual use is with colours:

```as
var color = 0xFF8040;
var red = color >> 16;
var green = (color >> 8) & 0xFF;
var blue = color & 0xFF;
trace(red + " " + green + " " + blue);
trace((red << 16 | green << 8 | blue) == color);
```

```text?output
255 128 64
true
```

```as
trace(5 & 3);
trace(5 | 3);
trace(5 ^ 3);
trace(~5);
trace(-1 >> 1);
trace(-1 >>> 0);
```

```text?output
1
7
6
-6
-1
4294967295
```

## Objects

| Operator | Does |
|---|---|
| `o.name` | The property with that name |
| `o[expr]` | The property whose name is the value of `expr`, as text; an array's element |
| `new C(args)` | Makes an object of the class or constructor function |
| `o instanceof C` | Whether `o` is an instance of the class, one that extends it, or implements it |
| `delete o.name` | Removes the property; `true` if there was one to remove |
| `typeof v` | The [type](types.md#the-data-types) of a value, as a string |
| `void v` | Evaluates `v` and gives `undefined` |

`delete` can't remove what an object inherits, or a class's members. There is no `in` operator
outside `for (... in ...)`; ask `o.hasOwnProperty("name")`, or compare with `undefined`.

```as
var o = {a: 1};
trace(delete o.a);
trace(o.a);
trace(o.hasOwnProperty("a"));
trace(new Array() instanceof Object);
```

```text?output
true
undefined
false
true
```

## Comma

A comma between expressions evaluates both and gives the last. It is accepted in the clauses of
a `for` statement and inside parentheses:

```as
for (var i = 0, j = 10; i < j; i++, j--) {}
trace(i + " " + j);
```

```text?output
5 5
```

## Word operators

`and`, `or`, `not`, `add`, `eq`, `ne`, `lt`, `gt`, `le` and `ge` come from SWF 4;
[Older syntax](older-syntax.md#word-operators) describes them. Don't use them in new code.
