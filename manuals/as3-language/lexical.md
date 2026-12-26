# Lexical structure

## Characters and case

Source text is Unicode. Save class files as UTF-8; with a byte-order mark no program can mistake
the encoding.

Names and keywords are case-sensitive: `score` and `Score` are two names, everywhere.

Spaces, tabs and line breaks separate words and otherwise mean nothing, with one exception
described under [Semicolons](#semicolons).

## Comments

```as3
// To the end of the line.

/* Over any number of lines.
   Can't contain another comment of this kind. */

trace(1 /* or in the middle */ + 1);
```

```text?output
2
```

A comment that begins with `/**` before a class or member is documentation, which tools can
collect. To the compiler it is a comment like any other.

## Names

A name starts with a letter, `_` or `$`, and goes on with letters, digits, `_` and `$`. Letters of
any script are allowed.

```as3
var _count:int = 1;
var $price:int = 2;
var été:int = 3;
trace(_count + $price + été);
```

```text?output
6
```

By custom, classes and interfaces start with a capital (`GameBoard`), everything else with a small
letter (`lineCount`), constants are all capitals (`MAX_SIZE`), and packages are all small letters.

## Reserved words

These can't be used as names:

| Kind | Words |
|---|---|
| Statements | `break` `case` `catch` `continue` `default` `do` `else` `finally` `for` `if` `return` `switch` `throw` `try` `while` `with` |
| Definitions | `class` `const` `extends` `function` `implements` `import` `include` `interface` `package` `private` `protected` `public` `use` `var` |
| Operators | `as` `delete` `in` `instanceof` `is` `new` `typeof` `void` |
| Values | `false` `null` `super` `this` `true` |

```as3?error
var is:int = 1;
```

```text?output
1084: Syntax error: expecting identifier before is.
```

Other words have a meaning only in certain places and are names elsewhere: `dynamic`, `each`,
`final`, `get`, `internal`, `namespace`, `native`, `override`, `set`, `static`. Reading such code
is hard work, so avoid them.

```as3
var get:int = 1, set:int = 2, each:int = 3, override:int = 4;
trace(get, set, each, override);
```

```text?output
1 2 3 4
```

## Number literals

| Form | Example | Value |
|---|---|---|
| Decimal | `42` | 42 |
| With a fraction | `3.14`, `.5`, `5.` | |
| With an exponent | `1.5e3`, `2E-2` | 1500, 0.02 |
| Hexadecimal | `0xFF8800` | 16746496 |

There are no octal literals. A leading zero means nothing:

```as3
trace(010, 0x10, 1e3, .5);
```

```text?output
10 16 1000 0.5
```

A whole number that fits has the type `int` or `uint`; every other literal is a `Number`. A minus
sign in front is an operator, not part of the literal.

## Strings

A string stands between double or single quotes, which mean the same. The other kind can stand
inside freely.

```as3
trace("It's here");
trace('Say "yes"');
trace("Say \"yes\"");
```

```text?output
It's here
Say "yes"
Say "yes"
```

| Escape | Character |
|---|---|
| `\n` | Line feed, a new line |
| `\r` | Carriage return |
| `\t` | Tab |
| `\b`, `\f` | Backspace, form feed |
| `\"`, `\'`, `\\` | The quote or the backslash itself |
| `\x41` | The character of this two-digit hexadecimal code |
| `\u0041` | The character of this four-digit hexadecimal code |

A string can't go on over the end of a line. Join pieces with `+`. For a longer text, an
[XML literal](xml.md) can hold several lines.

```as3?error
var s:String = "one
two";
```

```text?output
1095: Syntax error: A string literal must be terminated before the line break.
```

## Other literals

| Literal | Makes |
|---|---|
| `true`, `false` | The two `Boolean` values |
| `null` | No object |
| `[1, "two", x]` | An `Array` |
| `{name: "Ann", age: 30}` | An `Object` with these properties |
| `new <int>[1, 2, 3]` | A `Vector`, from player 10 |
| `/ab+c/gi` | A `RegExp` |
| `<a b="1">text</a>` | An `XML` object |
| `<><a/><b/></>` | An `XMLList` |
| `function(n:int):int { return n; }` | A function |

`undefined`, `NaN` and `Infinity` are not literals but constants that are always there.

In an object literal a property's name is a name, a string or a number:

```as3
var o:Object = {"first name": "Ann", age: 30, 7: "seven"};
trace(o["first name"], o.age, o[7]);
```

```text?output
Ann 30 seven
```

An array literal can leave an element out, which is then `undefined`. A comma after the last
element adds nothing:

```as3
trace([1, , 3].length, [1, 2, ].length);
```

```text?output
3 2
```

## Regular expressions

A pattern between slashes, with flags after it. Backslashes needn't be doubled as they would in a
string.

```as3
var date:RegExp = /(\d+)-(\d+)/;
var found:Array = "on 12-05".match(date);
trace(found[0], found[1], found[2]);
trace("a.b.c".replace(/\./g, "/"));
```

```text?output
12-05 12 05
a/b/c
```

| Flag | Effect |
|---|---|
| `g` | All matches, not only the first |
| `i` | Capitals and small letters are the same |
| `m` | `^` and `$` match at each line |
| `s` | `.` matches a line break as well |
| `x` | Spaces in the pattern are ignored |

A group can have a name, by which the match then has it:

```as3
var year:RegExp = /(?P<year>\d{4})/;
trace(year.exec("made in 2011").year);
```

```text?output
2011
```

## Semicolons

A semicolon ends a statement. At the end of a line it can be left out: where the next word can't
continue the statement, the compiler ends it there.

```as3
var a:int = 1
var b:int = 2
trace(a
  + b)
```

```text?output
3
```

Two statements on one line do need it:

```as3?error
var a:int = 1 var b:int = 2;
```

```text?output
1086: Syntax error: expecting semicolon before var.
```

Two cases end at a line break although the next line could continue them:

- `return`, `break`, `continue` and `throw`: their value or label has to begin on the same line.
- `++` and `--`: at the start of a line they belong to what follows.

```as3
function five():* {
  return
    5;
}
trace(five());
```

```text?output
undefined
```

Conversely, a line that begins with `(` or `[` continues the one before. Writing every semicolon
avoids all this.
