# Objects and prototypes

An object is a collection of named properties. This chapter is about how objects work
underneath; [classes](classes.md) are built on it, and most code needs only them.

## Making and using objects

```as
var ship = {x: 10, y: 20};
ship.name = "Argo";
ship["crew size"] = 50;
trace(ship.x);
trace(ship["crew size"]);
```

```text?output
10
50
```

`{}` and `new Object()` make an empty object. A property comes into being when it is assigned and
goes with `delete`. A property whose value is a function is a method.

Property names are text; `o[1]` and `o["1"]` are the same property. An array is an object whose
whole-number properties are its elements; `length` is kept one above the highest. Other
properties don't count as elements:

```as
var a = [];
a[3] = "d";
a.label = "letters";
trace(a.length);
trace(a[0]);
```

```text?output
4
undefined
```

## Constructor functions

Any function can make objects. `new F()` makes an empty object, runs `F` with it as `this`, and
gives the object. What the function returns is ignored.

```as
function Point(x, y) {
  this.x = x;
  this.y = y;
}
Point.prototype.sum = function() {
  return this.x + this.y;
};

var p = new Point(3, 4);
trace(p.sum());
trace(p instanceof Point);
trace(p.constructor == Point);
```

```text?output
7
true
true
```

## Prototypes

Each function has a property `prototype`, an object. An object made with `new F()` gets a hidden
link to it, `__proto__`. When a property is read that the object doesn't have, its prototype is
asked, then the prototype's own, and so on up to `Object.prototype`.

Writing always sets the object's own property, which then hides the inherited one:

```as
function Lamp() {}
Lamp.prototype.lit = false;

var a = new Lamp(), b = new Lamp();
a.lit = true;
trace(a.lit + " " + b.lit);
delete a.lit;
trace(a.lit);
trace(a.__proto__ == Lamp.prototype);
```

```text?output
true false
false
true
```

The prototype holds one copy for all, which suits methods. An array or object put there is shared
by every instance.

Adding to the prototype of a built-in class adds to all its objects, those that exist included:

```as
String.prototype.shout = function() {
  return this.toUpperCase() + "!";
};
var s = "hey";
trace(s.shout());
```

```text?output
HEY!
```

With a declared type the compiler objects to such a method, because the class doesn't declare
it. And one added to `Object.prototype` or `Array.prototype` turns up in every `for..in`.

## Inheritance

Before classes, a constructor inherited from another by taking one of its objects as prototype.
`super` calls the inherited constructor and methods:

```as
function Animal(name) {
  this.name = name;
}
Animal.prototype.speak = function() {
  return this.name + " makes a sound";
};

function Dog(name) {
  super(name);
}
Dog.prototype = new Animal();
Dog.prototype.speak = function() {
  return super.speak() + ": woof";
};

var d = new Dog("Rex");
trace(d.speak());
trace(d instanceof Animal);
```

```text?output
Rex makes a sound: woof
true
```

`class Dog extends Animal` does the same without running `Animal` to make the prototype.

## Properties with code behind them

`addProperty(name, getter, setter)` gives an object a property that calls functions when it is
read and set. Pass `null` for the setter to make it read-only. In a class, write `get` and `set`
functions instead.

```as
var circle = {r: 2};
circle.addProperty("diameter", function() {
  return this.r * 2;
}, function(d) {
  this.r = d / 2;
});
circle.diameter = 10;
trace(circle.r);
trace(circle.diameter);
```

```text?output
5
10
```

If an object has a method `__resolve`, it is called with the name whenever a property or method
isn't found, and what it returns is taken instead:

```as
var o = {};
o.__resolve = function(name) {
  return "no " + name;
};
trace(o.anything);
```

```text?output
no anything
```

`watch(name, function)` calls a function each time a property is about to change; it returns the
value to set.

## Asking about properties

| Expression | Tells |
|---|---|
| `o.hasOwnProperty("p")` | Whether the object itself has it, not what it inherits |
| `o.p == undefined` | Whether reading it gives nothing |
| `o.isPropertyEnumerable("p")` | Whether `for..in` lists it |
| `proto.isPrototypeOf(o)` | Whether `proto` is on the object's chain |

Every object has these methods, with `toString()`, `valueOf()`, `addProperty()`, `watch()` and
`unwatch()`.
