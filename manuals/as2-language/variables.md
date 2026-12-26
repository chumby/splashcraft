# Variables and scope

## Declaring

`var` declares a variable, with or without a type and a first value. One `var` can declare
several:

```as
var count:Number = 0;
var name:String;
var x = 1, y = 2;
trace(count);
trace(name);
trace(x + y);
```

```text?output
0
undefined
3
```

Declaring the same variable again without a value leaves it as it is.

Assigning to a name nobody declared makes a variable on the current timeline, wherever the
assignment stands. A forgotten `var` in a function therefore leaks:

```as
function add(a, b) {
  sum = a + b;
  return sum;
}
add(2, 3);
trace(sum);
```

```text?output
5
```

## Where a variable lives

| Declared | Lives | Seen by |
|---|---|---|
| In a function | While the function runs | The function, and functions written inside it |
| In a frame script | As a property of the clip | Every script of that timeline; others by path |
| In a handler on an instance | On the clip (`onClipEvent`), or the timeline that holds the button | The same |
| In a class | In each instance, or in the class if `static` | See [Classes](classes.md) |
| As `_global.name = ...` | For the whole movie | Every script, by its bare name |

Blocks don't have variables of their own. A variable declared in an `if` or a loop belongs to
the whole function or timeline:

```as
for (var i = 0; i < 3; i++) {
  var last = i;
}
trace(i);
trace(last);
```

```text?output
3
2
```

A function's variables normally exist from the start of the call, `undefined` until the
assignment has run, even where the name is used above its `var`:

```as
var q = 1;
function f() {
  trace(q);
  var q = 3;
  trace(q);
}
f();
trace(q);
```

```text?output
undefined
3
1
```

In a function that contains other functions using the variable, the name still finds the outer one
up to that point. Declare variables before using them and neither case arises.

## How a name is found

A bare name is looked for in this order, and the first place that has it is used:

1. objects of the `with` statements around it, from the inside out;
2. the function's own variables and parameters, then those of the functions around it;
3. the timeline the script (or the function) was written on;
4. `_global`, where the built-in classes and functions are too.

Within a class, the compiler first tries the class's own members; see
[Members by their bare name](classes.md#members-by-their-bare-name).

Reading a name that isn't found gives `undefined`; assigning to one makes it on the timeline.

`this` isn't part of the search. In a function that belongs to an object, the object's
properties need `this.`:

```as
var o = {size: 5};
o.show = function() {
  trace(size);
  trace(this.size);
};
o.show();
```

```text?output
undefined
5
```

## Global variables

A property of `_global` can be read from any timeline by its bare name. A variable of the same
name nearer by hides it:

```as
_global.level = 4;
trace(level);
var level = 5;
trace(level);
trace(_global.level);
```

```text?output
4
5
4
```

To set a global variable, always write `_global.`; the bare name would make a variable on the
timeline. Static members of a class do the same job with less risk.

## Variables on other timelines

They are properties of the clip:

```as
var ball_mc:MovieClip = this.createEmptyMovieClip("ball_mc", 1);
ball_mc.speed = 4;
trace(ball_mc.speed);
trace(_root.ball_mc.speed);
```

```text?output
4
4
```

They go when the clip does. A variable that holds a clip holds its path, more or less: once the
clip is removed it leads nowhere, and if another clip takes the same name and place it leads to
that one.

## Names made while running

Brackets reach a property by a name that is worked out:

```as
var item1 = "a";
var item2 = "b";
for (var i = 1; i <= 2; i++) {
  trace(this["item" + i]);
}
this["item" + 3] = "c";
trace(item3);
```

```text?output
a
b
c
```

`eval("name")` reads a variable, a property or a clip by its path as text, and
`set("name", value)` assigns one. `eval` doesn't run code; it takes a path only. An array or an
object is usually a better home for numbered things.

## Removing a variable

`delete` removes a timeline's variable or an object's property. A function's own variables and
parameters can't be deleted.

```as
var temp = 5;
trace(delete temp);
trace(temp);
```

```text?output
true
undefined
```

Deleting a variable doesn't destroy the object it held. The player frees an object some time
after nothing refers to it any more.
