# Statements

Braces `{ }` make one statement of several. After `if`, `else` and in loops they can be left out
for a single one; after `try`, `catch`, `finally`, in `switch` and round a function they can't.

## if

```as3
var score:int = 72;
if (score >= 90) {
  trace("excellent");
} else if (score >= 60) {
  trace("passed");
} else {
  trace("failed");
}
```

```text?output
passed
```

The condition can be any value; see [Logic](operators.md#logic) for what counts as true. An `else`
belongs to the nearest `if` without one.

Two mistakes compile, and the compiler warns of them: `=` where `==` was meant, and a semicolon
right after the condition:

```as3?warning
var n:int = 1;
if (n = 2) trace("two");
```

```text?output
1100: Assignment within conditional.  Did you mean == instead of =?
```

## switch

Compares a value with each `case` in turn, by `===`, and goes on from the first that is equal,
or from `default`. It runs into the following cases until a `break`:

```as3
var key:String = "b";
switch (key) {
  case "a":
    trace("only a");
    break;
  case "b":
    trace("b");
  case "c":
    trace("b or c");
    break;
  default:
    trace("something else");
}
```

```text?output
b
b or c
```

Several cases can share code by standing one after another. A `case` can be any expression, not
only a constant. As the comparison is by `===`, an untyped `"3"` doesn't match `case 3`.

## while and do

`while` tests before each round, `do ... while` after it, so its body runs at least once:

```as3
var n:int = 3;
while (n > 0) {
  trace(n);
  n--;
}
do {
  trace("once");
} while (false);
```

```text?output
3
2
1
once
```

## for

`for (start; condition; step)` runs `start`, then, as long as `condition` is true, the body and
`step`. Each part can be left out; without a condition only `break` ends the loop.

```as3
var list:Array = ["a", "b", "c"];
for (var i:int = 0; i < list.length; i++) {
  trace(i, list[i]);
}
```

```text?output
0 a
1 b
2 c
```

The loop's variable isn't limited to the loop; see
[Blocks have no scope](variables.md#blocks-have-no-scope).

## for each

`for each (variable in object)` goes through the *values* of an array, a `Vector`, a dynamic
object, a `Dictionary` or an `XMLList`:

```as3
for each (var word:String in ["red", "green"]) {
  trace(word);
}

var total:int = 0;
for each (var price:int in {tea: 2, cake: 5}) total += price;
trace(total);
```

```text?output
red
green
7
```

## for in

`for (variable in object)` goes through the *names*: an array's indexes, an object's property
names, a `Dictionary`'s keys.

```as3
var ages:Object = {Ann: 30, Bob: 25};
var lines:Array = [];
for (var who:String in ages) {
  lines.push(who + " is " + ages[who]);
}
lines.sort();
trace(lines.join(", "));
```

```text?output
Ann is 30, Bob is 25
```

Both forms:

- go through objects in no order to rely on, hence the sorting above. For an array use an ordinary
  `for` if the order matters;
- see only dynamic properties, not the variables and methods a class declares;
- give the value converted to the variable's type. For an element that isn't of a declared class
  type the player throws an error.

Don't add or remove properties while going through an object. Collect the names first.

## break and continue

`break` leaves the innermost loop or `switch`; `continue` goes on with the loop's next round. To
do so for a loop further out, give that loop a label:

```as3
search:
for (var row:int = 0; row < 3; row++) {
  for (var col:int = 0; col < 3; col++) {
    if (col == 1) continue search;
    if (row == 2) break search;
    trace(row, col);
  }
}
```

```text?output
0 0
1 0
```

A label can also stand before a block, which `break` with that label then leaves:

```as3
check: {
  trace("one");
  if (true) break check;
  trace("two");
}
trace("after");
```

```text?output
one
after
```

## return

Ends the function, with a value if one is given. See [Functions](functions.md#the-result). Outside
a function it ends the frame script.

## throw and try

`throw` raises an error, `try` catches it. They have [a page of their own](errors.md).

## with

`with (object)` looks bare names up in the object first:

```as3
var o:Object = {a: 1, b: 2};
with (o) {
  a = 5;
  trace(a + b);
}
trace(o.a);
```

```text?output
7
5
```

Reading it, nobody can tell which names are the object's, and neither can the compiler, so nothing
in it is checked. A short variable does the same job better.

## The empty statement

A semicolon alone does nothing. It is of use as the body of a loop that does all in its head:

```as3
var n:int = 100;
while ((n /= 2) > 10);
trace(n);
```

```text?output
6
```
