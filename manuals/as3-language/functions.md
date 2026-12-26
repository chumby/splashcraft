# Functions

## Defining one

```as3
function area(width:Number, height:Number):Number {
  return width * height;
}
trace(area(3, 4));
```

```text?output
12
```

Each parameter has a type after its name, and the function's result has one after the parentheses.
Functions can be declared in a frame script, as methods of a [class](classes.md), inside another
function, or [in a file of their own](packages.md).

A function can also be written as an expression, without a name or with one. It is a value like
any other, of the type `Function`:

```as3
var double:Function = function(n:int):int {
  return n * 2;
};

function twice(f:Function, value:int):int {
  return f(f(value));
}
trace(twice(double, 5));
```

```text?output
20
```

A declared function exists before any code of its scope runs, so it can be called above its
declaration. One kept in a variable is there only after the assignment.

```as3
trace(early());
function early():String {
  return "found";
}
```

```text?output
found
```

Prefer declarations. The compiler checks calls to a declared function, while of a `Function`
variable it knows neither the parameters nor the result.

## Parameters

A call has to give a value for each parameter, of a type that fits:

```as3?error
function area(width:Number, height:Number):Number {
  return width * height;
}
area(3);
```

```text?output
1136: Incorrect number of arguments.  Expected 2.
```

When the compiler doesn't know the function, the player checks, and throws error 1063 for the
wrong number of arguments:

```as3
var f:Function = function(a:int):void {};
try {
  f();
} catch (e:ArgumentError) {
  trace(e.errorID);
}
```

```text?output
1063
```

### Default values

A parameter with a value after `=` can be left out. Those after it must have one too. The value
has to be a constant: a literal, or a constant of a class.

```as3
function greet(name1:String, greeting:String = "Hello", times:int = 1):void {
  for (var i:int = 0; i < times; i++) trace(greeting + ", " + name1);
}
greet("Ann");
greet("Bob", "Welcome", 2);
```

```text?output
Hello, Ann
Welcome, Bob
Welcome, Bob
```

`[]` or `new Date()` isn't constant. Use `null` and test for it:

```as3
function add(item:String, list:Array = null):Array {
  if (list == null) list = [];
  list.push(item);
  return list;
}
trace(add("a"), add("b", ["x"]));
```

```text?output
a x,b
```

### Any number of arguments

`...` and a name as the last parameter collects all further arguments in an array:

```as3
function sum(first:Number, ...others):Number {
  for each (var n:Number in others) first += n;
  return first;
}
trace(sum(1), sum(1, 2, 3));
```

```text?output
1 6
```

To pass an array on as separate arguments, call the function through `apply()`.

### arguments

In a function without a `...` parameter, `arguments` holds everything it was called with.
`arguments.callee` is the function itself.

```as3
function show(a:int = 0, b:int = 0):void {
  trace(arguments.length, a, b);
}
show(5);
```

```text?output
1 5 0
```

It doesn't let a function take more arguments than it declares; that needs `...`.

### What is passed

Primitive values are copied. For an object the parameter refers to the same object, so changes to
it are seen outside, while assigning to the parameter isn't:

```as3
function change(list:Array, n:int):void {
  list.push(9);
  n = 0;
  list = null;
}
var a:Array = [1], b:int = 5;
change(a, b);
trace(a, b);
```

```text?output
1,9 5
```

## The result

`return` gives the result and ends the function. The type `void` declares that there is none, and
a function without a declared type can return anything.

If a type is declared, every way through the function has to end in a `return` (or a `throw`):

```as3?error
function sign(n:int):String {
  if (n < 0) return "minus";
}
```

```text?output
1170: Function does not return a value.
```

The compiler isn't clever about this. A `return` inside `try` with a `finally`, or in a loop that
never ends, doesn't satisfy it; add one at the end.

## Methods keep their object

A method taken off its object still belongs to it. It can be passed on, as a listener or to a
timer, and `this` in it is right:

```as3?file=Dog.as
package {
  public class Dog {
    private var name:String;

    public function Dog(name:String) {
      this.name = name;
    }

    public function speak():void {
      trace("I am " + name);
    }
  }
}
```

```as3
var f:Function = new Dog("Rex").speak;
f();
f.call({name: "Tom"});
```

```text?output
I am Rex
I am Rex
```

This holds for a timeline's functions too, as they are methods of the timeline. Not even `call()`
gives a method another `this`.

## this in other functions

For a function inside a function, and for one written as an expression, `this` depends on the
call:

| Called as | `this` is |
|---|---|
| `o.f()` | `o` |
| `f()` | The global object |
| `f.call(o, a, b)`, `f.apply(o, [a, b])` | `o` |
| By the player, as a listener | The global object |

A function expression in a method can use the object's members by their bare names, though not
through `this`:

```as3?file=Counter.as
package {
  public class Counter {
    private var count:int = 0;

    public function adder():Function {
      return function(n:int):int {
        count += n;
        return count;
      };
    }
  }
}
```

```as3
var add:Function = new Counter().adder();
add(5);
trace(add(2));
```

```text?output
7
```

If `this` itself is needed, put it in a variable first: `var self:Counter = this;`.

## Closures

A function keeps the use of the variables around it, even after the function they belong to has
returned:

```as3
function counter():Function {
  var n:int = 0;
  return function():int {
    return ++n;
  };
}
var next:Function = counter();
var other:Function = counter();
next();
next();
trace(next(), other());
```

```text?output
3 1
```

The variables are shared, not copied. As a loop doesn't make new ones, functions made in it all
see the last value. Have another function make them:

```as3
function make(n:int):Function {
  return function():int {
    return n;
  };
}
function test():void {
  var wrong:Array = [], right:Array = [];
  for (var i:int = 0; i < 3; i++) {
    wrong.push(function():int { return i; });
    right.push(make(i));
  }
  trace(wrong[0](), wrong[1](), wrong[2]());
  trace(right[0](), right[1](), right[2]());
}
test();
```

```text?output
3 3 3
0 1 2
```

## Functions that call themselves

```as3
function factorial(n:int):Number {
  return n < 2 ? 1 : n * factorial(n - 1);
}
trace(factorial(5));

var fact:Function = function self(n:int):Number {
  return n < 2 ? 1 : n * self(n - 1);
};
trace(fact(5));
```

```text?output
120
120
```

The name after `function` in an expression is known only inside it. If calls nest too deep the
player throws error 1023; how deep that is depends on the functions, but thousands are normal.

## Functions are objects

A function has the property `length`, the number of parameters it declares, and the methods
`call()` and `apply()`:

```as3
var show:Function = function(a:int, b:int):void {
  trace(this.id, a, b);
};
var o:Object = {id: "o"};
trace(show.length);
show.call(o, 1, 2);
show.apply(o, [3, 4]);
```

```text?output
2
o 1 2
o 3 4
```
