# Statements

Braces `{ }` group statements into one wherever a single statement is expected. They don't make
a [scope](variables.md#where-a-variable-lives) of their own. In this chapter, *statement* means
one statement or such a block. A lone `;` is a statement that does nothing.

## if

```as?part
if (condition) statement
if (condition) statement else statement
```

Runs the first statement if the condition holds, otherwise the one after `else`. An `else`
belongs to the nearest `if` without one.

```as
var n = 15;
if (n < 10) {
  trace("small");
} else if (n < 20) {
  trace("medium");
} else {
  trace("large");
}
```

```text?output
medium
```

Writing `=` for `==` is accepted, and assigns: `if (n = 0)` is always false and sets `n`.

## switch

```as?part
switch (expression) {
  case value:
    statements
    break;
  default:
    statements
}
```

Compares the expression with each `case` in turn and goes on from the first that matches; if none
does, from `default`. It runs on into the next case until it meets `break`, which allows several
cases to share their statements.

```as
switch (3) {
  case 1:
  case 3:
    trace("odd");
    break;
  case 2:
    trace("even");
    break;
  default:
    trace("something else");
}
```

```text?output
odd
```

The comparison is strict, as with `===`: `"3"` doesn't match `case 3`. A case can be any
expression.

## while

```as?part
while (condition) statement
```

Runs the statement as long as the condition holds, testing before each round.

## do..while

```as?part
do statement while (condition);
```

The same, testing after each round, so that the statement runs at least once.

```as
var i = 5;
do {
  trace(i);
  i++;
} while (i < 3);
```

```text?output
5
```

## for

```as?part
for (first; condition; next) statement
```

Evaluates `first` once; then, as long as the condition holds, runs the statement and evaluates
`next`. Each part can be left out; without a condition the loop goes on until `break`.

```as
var list = ["a", "b", "c"];
for (var i = 0; i < list.length; i++) {
  trace(i + ": " + list[i]);
}
```

```text?output
0: a
1: b
2: c
```

## for..in

```as?part
for (var name in object) statement
```

Runs the statement once for each property of the object, with `name` set to the property's name.
It is always a string, for an array too, and `String` is the only type that can be declared for
it.

```as
var ages = {ann: 31, bob: 27, cy: 45};
for (var name:String in ages) {
  trace(name + " " + ages[name]);
}
```

```text?output
ann 31
bob 27
cy 45
```

Properties assigned one by one come out latest first, and those of an object literal in the order
written; don't rely on either. An array's elements usually come from the end, so use a counting
loop when the order matters.

The loop includes what an object inherits from its prototype, if a script added it there. It
leaves out methods and members declared in a class, and the properties the player supplies: the
`_x` or `_alpha` of a clip, an array's `length`. For a movie clip it does include the clips and
other named instances inside it, which is the usual way to find them.

The properties are listed before the first round, so deleting some of them in the loop is safe.

In a movie published for version 5 the object must be one with a name, such as `ages` or
`this.ages["ann"]`. For the result of a call or a literal the loop does nothing; put it in a
variable first:

```as?v=5
function get() {
  return {a: 1};
}
for (var name in get()) trace("not in version 5: " + name);
var o = get();
for (var name in o) trace(name);
```

```text?output
a
```

## break and continue

`break` ends the loop or `switch` around it. `continue` goes on to the next round of the loop: to
the condition of a `while` or `do..while`, to `next` in a `for`.

```as
for (var i = 0; i < 10; i++) {
  if (i == 1) continue;
  if (i == 4) break;
  trace(i);
}
```

```text?output
0
2
3
```

There are no labels: to leave two loops at once, use a flag, or put them in a function and
`return`.

## return

```as?part
return;
return expression;
```

Ends the function and gives its result. See [Functions](functions.md#the-result).

## with

```as?part
with (object) statement
```

Within the statement, bare names are looked for in the object first.

```as
this.createEmptyMovieClip("box_mc", 1);
with (box_mc) {
  _x = 50;
  _alpha = 80;
  colour = "red";
}
trace(box_mc._x);
trace(box_mc.colour);
trace(colour);
```

```text?output
50
undefined
red
```

As the example shows, a name the object doesn't have is set outside it, without a word. A short
variable is safer: `var b:MovieClip = box_mc; b._x = 50;`.

## throw and try

```as?part
throw expression;

try {
  statements
} catch (name:Type) {
  statements
} finally {
  statements
}
```

`throw` ends what is running and looks for a `catch`, first in the function itself, then in the
one that called it, and so on. The value thrown can be anything; an `Error`, or a class that
extends it, is usual. SWF 7 or later is needed.

```as
function half(n) {
  if (n % 2 != 0) throw new Error(n + " is odd");
  return n / 2;
}

try {
  trace(half(4));
  trace(half(5));
  trace("not reached");
} catch (e:Error) {
  trace("Error: " + e.message);
} finally {
  trace("done");
}
```

```text?output
2
Error: 5 is odd
done
```

A `try` needs a `catch`, a `finally` or both.

- There can be several `catch` clauses with different types; the first whose type fits the value
  is used. If none does, the exception goes on outwards. A clause without a type takes anything
  and has to be the last.
- The types only tell classes apart: a thrown string isn't caught by `catch (e:String)`. Use a
  clause without a type.
- `finally` runs in any case: after the `try`, after the `catch`, and even if they leave with
  `return` or `throw`.

```as?file=NetworkError.as
class NetworkError extends Error {
  function NetworkError(message:String) {
    super(message);
  }
}
```

```as
try {
  throw new NetworkError("no answer");
} catch (e:NetworkError) {
  trace("network: " + e.message);
} catch (e:Error) {
  trace("other: " + e.message);
}
```

```text?output
network: no answer
```

An exception nobody catches ends the script. The player's own functions never throw: bad
arguments give `undefined`, `null` or `false`, or nothing happens.

The variable of a `catch` in a frame script stays on the timeline afterwards.

## var and function

`var` is described under [Variables](variables.md), `function` under [Functions](functions.md),
`class` and `import` under [Classes](classes.md).
