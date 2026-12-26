# Lexical structure

## Characters and case

Source text is Unicode. Class files and included files should be saved as UTF-8 with a byte-order
mark; without the mark they are read in the encoding the Preferences name.

Names and keywords are case-sensitive: `score` and `Score` are two variables. (Movies for SWF 6
and earlier find variables whatever their case; see [versions](versions.md#names-and-case).) The
built-in functions are the exception: the compiler knows `gotoAndPlay` however it is written.

Spaces, tabs and line breaks separate words and otherwise mean nothing, with one exception
described under [Semicolons](#semicolons).

## Comments

```as
// To the end of the line.

/* Over any number of lines.
   Can't contain another comment of this kind. */

trace(1 /* or in the middle */ + 1);
```

```text?output
2
```

## Names

A name starts with a letter, `_` or `$`, and goes on with letters, digits, `_` and `$`. Letters
of any script are allowed.

```as
var _count = 1;
var $price = 2;
var été = 3;
trace(_count + $price + été);
```

```text?output
6
```

Built-in properties of movie clips start with an underscore (`_x`, `_alpha`), so names of your
own are better without one.

In the authoring tool, the end of a name can tell the editor what a variable holds, so that it
offers the right code hints: `_mc` for a movie clip, `_btn` for a button, `_txt` for a text
field, `_array`, `_str`, `_date` and so on. The language gives these endings no meaning.

## Reserved words

These can't name a variable, a function, a parameter or a property written after a dot:

| Kind | Words |
|---|---|
| Statements | `break` `case` `catch` `continue` `default` `do` `else` `finally` `for` `function` `if` `in` `return` `switch` `throw` `try` `var` `while` `with` |
| Operators | `delete` `instanceof` `new` `typeof` `void` |
| Values | `this` |
| Classes (2.0 only) | `class` `dynamic` `extends` `implements` `import` `interface` `intrinsic` `private` `public` `static` |
| Handlers and older syntax | `and` `eq` `ge` `gt` `ifFrameLoaded` `le` `lt` `ne` `not` `on` `onClipEvent` `or` `tellTarget` |

`add` is reserved as well up to SWF 7. `get` and `set` have a meaning only in a class, before a
function's name.

```as?error
var class = 4;
```

```text?output
Identifier expected
```

The compiler lets `true`, `false`, `null`, `undefined` and `super` be declared. Don't.

As a property name, a reserved word can be used in brackets: `o["class"]`.

## Numbers

| Form | Example | Value |
|---|---|---|
| Decimal | `42`, `3.14`, `.5`, `1e3` | 42, 3.14, 0.5, 1000 |
| Hexadecimal | `0xFF` | 255 |
| Octal | `017` | 15 |

A whole number that starts with `0` and has only the digits 0 to 7 is octal, which is easy to
write by accident:

```as
trace(10);
trace(010);
trace(0x10);
```

```text?output
10
8
16
```

Hexadecimal literals hold 32 bits, so `0xFFFFFFFF` is the largest. They are the usual way to
write colours, as `0xRRGGBB`. A minus sign isn't part of a literal; it is the
[negation operator](operators.md#arithmetic).

## Strings

A string stands between double or single quotes; there is no difference between the two, and
one kind can hold the other. A string can't go over the end of a line.

```as
trace("It's fine");
trace('He said "no"');
```

```text?output
It's fine
He said "no"
```

A backslash starts an escape sequence:

| Escape | Character |
|---|---|
| `\"` `\'` `\\` | The quote, the backslash |
| `\n` | Line feed |
| `\r` | Carriage return |
| `\t` | Tab |
| `\b` `\f` `\v` | Backspace, form feed, vertical tab |
| `\x41` | The character with that code, two hexadecimal digits |
| `\u20AC` | The character with that code, four hexadecimal digits |
| `\101` | The character with that code, up to three octal digits |

Before any other character the backslash is dropped.

```as
trace("caf\u00e9 \x41\102");
```

```text?output
café AB
```

The constant `newline` is a line break too. Text fields take `\n` and `\r` alike.

## Other literals

| Literal | Value |
|---|---|
| `true`, `false` | The two Boolean values |
| `null` | No object |
| `undefined` | No value at all |
| `[1, 2, 3]` | A new array |
| `{x: 1, y: 2}` | A new object with those properties |
| `function(a) { ... }` | A new function; see [Functions](functions.md) |

Elements and property values can be any expression. A property's name is a plain name, or a
string when it isn't one:

```as
var point = {x: 10, y: 5 * 4, "z order": 3};
var list = ["a", point, [1, 2]];
trace(point.y);
trace(point["z order"]);
trace(list.length);
```

```text?output
20
3
3
```

An array literal can't leave elements out (`[1,,2]`), and there are no regular expression
literals.

## Semicolons

A semicolon ends a statement. It can be left out where a line ends or before `}`:

```as
var a = 3
var b = 4
trace(a + b)
```

```text?output
7
```

Two expression statements on one line need one between them. Writing them always avoids
surprises: a line that starts with `(` or `[` continues the line before it if that has no
semicolon.

```as
var a = 5
(a) + 1
trace(a);
```

```text?output
NaN
```

The first two lines are read as `var a = 5(a) + 1`, a call of the number 5.

Unlike in JavaScript, a value on the line after `return` belongs to it:

```as
function f() {
  return
    5;
}
trace(f());
```

```text?output
5
```
