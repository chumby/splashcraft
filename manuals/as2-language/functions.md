# Functions

## Defining one

A function declaration names a function:

```as
function area(width:Number, height:Number):Number {
  return width * height;
}
trace(area(3, 4));
```

```text?output
12
```

A function can also be written as an expression, and be kept in a variable, a property or an
array, or passed on:

```as
var double = function(n) {
  return n * 2;
};

function apply2(f, value) {
  return f(f(value));
}
trace(apply2(double, 5));
```

```text?output
20
```

Declarations take effect before the rest of the script (or function) they stand in runs, so a
function can be called above its declaration. A function kept in a variable is there only once
the assignment has run.

```as
trace(early());
function early() {
  return "found";
}
```

```text?output
found
```

A frame script's functions belong to that timeline and exist once the playhead has reached the
frame. Later frames can call them; other timelines call them by path, as `_root.area(3, 4)`.

## Parameters

A function can be called with any number of arguments. Parameters without an argument are
`undefined`; there are no default values to declare, so test for it:

```as
function greet(name:String, greeting:String) {
  if (greeting == undefined) greeting = "Hello";
  trace(greeting + ", " + name);
}
greet("Ann");
greet("Bob", "Welcome");
```

```text?output
Hello, Ann
Welcome, Bob
```

Primitive values are copied into the parameter. For an object the parameter leads to the same
object, so changes to its properties are seen outside, while assigning to the parameter isn't:

```as
function change(list, n) {
  list.push(9);
  n = 0;
  list = [];
}
var a = [1], b = 5;
change(a, b);
trace(a);
trace(b);
```

```text?output
1,9
5
```

### arguments

Inside a function, `arguments` holds everything it was called with, in order, like an array. It
is how to write a function that takes any number of values:

```as
function sum() {
  var total = 0;
  for (var i = 0; i < arguments.length; i++) total += arguments[i];
  return total;
}
trace(sum(1, 2, 3, 4));
```

```text?output
10
```

| Property | Is |
|---|---|
| `arguments.length` | The number of arguments given |
| `arguments.callee` | The function itself |
| `arguments.caller` | The function that called it, or `null` |

A function can't be asked how many parameters it declares.

## The result

`return` gives the result and ends the function. Without a `return`, or with an empty one, the
result is `undefined`.

If a result type is declared, the compiler wants a `return` with a value of that type. `Void`
declares that there is none:

```as?error
function name():String {
  trace("no result");
}
```

```text?output
A return statement is required in this function.
```

## this

`this` in a function isn't settled by where the function is written but by how it is called:

| Called as | `this` is |
|---|---|
| `o.f()`, `o["f"]()` | `o` |
| `f()` in a frame script | The timeline |
| `f()` inside another function | `undefined` |
| `new F()` | The new object |
| `f.call(o, a, b)`, `f.apply(o, [a, b])` | `o` |
| By the player, as a handler (`clip.onPress`) | The object that has the handler |

Taken off its object, a method therefore loses it:

```as
var dog = {name: "Rex"};
dog.speak = function() {
  trace("I am " + this.name);
};
dog.speak();

var f = dog.speak;
f();
f.call(dog);
```

```text?output
I am Rex
I am undefined
I am Rex
```

This is the usual trouble with timers, listeners and loading: a method handed over as a bare
function is called without its object. Two cures are the closure in the next section and
`mx.utils.Delegate.create(object, method)`, a class of the legacy tool's.

## Closures

A function written inside another keeps the use of that function's variables, even after it has
returned:

```as
function counter() {
  var n = 0;
  return function() {
    n++;
    return n;
  };
}
var next = counter();
var other = counter();
next();
next();
trace(next());
trace(other());
```

```text?output
3
1
```

`this` isn't kept, as each function has its own. Put it in a variable first:

```as
var box = {width: 10};
box.later = function() {
  var me = this;
  return function() {
    return me.width;
  };
};
var f = box.later();
trace(f());
```

```text?output
10
```

The variables are shared, not copied. Functions made in a loop all see the loop variable's last
value; make each in a function call of its own to give it its own variable:

```as
var wrong = [], right = [];
function make(n) {
  return function() {
    return n;
  };
}
for (var i = 0; i < 3; i++) {
  wrong[i] = function() {
    return i;
  };
  right[i] = make(i);
}
trace(wrong[0]() + " " + wrong[1]() + " " + wrong[2]());
trace(right[0]() + " " + right[1]() + " " + right[2]());
```

```text?output
3 3 3
0 1 2
```

## Functions that call themselves

A declared function can use its own name. A function expression has none to use, even if one is
written; it calls `arguments.callee`:

```as
function factorial(n) {
  return n < 2 ? 1 : n * factorial(n - 1);
}
trace(factorial(5));

var f = function(n) {
  return n < 2 ? 1 : n * arguments.callee(n - 1);
};
trace(f(5));
```

```text?output
120
120
```

Calls can nest about 255 deep (a movie can say otherwise). Beyond that the player gives up on the
movie's scripts altogether.

## Functions are objects

A function can have properties, and has the methods `call` and `apply`, which call it with a
given `this`:

```as
function show(a, b) {
  trace(this.id + ": " + a + ", " + b);
}
var o = {id: "o"};
show.call(o, 1, 2);
show.apply(o, [3, 4]);
```

```text?output
o: 1, 2
o: 3, 4
```

Every function also has a `prototype`, for use as a constructor; see
[Objects and prototypes](objects.md).
