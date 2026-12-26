# Classes and interfaces

A class describes a kind of object: the properties each one has and the methods that work on
them. Classes are an ActionScript 2.0 feature; underneath they are
[constructors and prototypes](objects.md).

## Class files

Each class stands in a file of its own, with the same name as the class, capitals included, and
the ending `.as`. A class can't be defined in a frame script.

```as?file=Counter.as
class Counter {
  private var count:Number = 0;
  private var step:Number;

  function Counter(step:Number) {
    this.step = (step == undefined) ? 1 : step;
  }

  function next():Number {
    count += step;
    return count;
  }
}
```

A script uses it by name; the compiler finds the file and puts the class in the movie:

```as
var c:Counter = new Counter(5);
c.next();
trace(c.next());
```

```text?output
10
```

Class files are looked for in the folder of the document, then in the folders of the class path
(Publish Settings and Preferences), then among the built-in classes. Only classes that are
used are put in the movie. A class that is needed only while the movie runs, say by a name in a
string, has to be mentioned somewhere: `var keep:Array = [MyClass];`.

A file holds one class or interface. Only `import` and `#include` can stand outside it, and
only members inside it: no loose statements.

## Syntax

```as?part
[dynamic] class Name [extends Superclass] [implements Interface, ...] {
  members
}
```

`Name` includes the [package](#packages). Members are variables, functions, and `get` and `set`
functions, in any order, each with optional attributes before it:

| Attribute | The member |
|---|---|
| `public` | Can be used from anywhere; the same as writing nothing |
| `private` | Can be used by this class and classes that extend it |
| `static` | Belongs to the class, not to its instances |

There is no `protected`: `private` in ActionScript 2.0 is what other languages call protected.
Two members can't share a name, even if one is static.

## Variables

A member variable can have a first value, which must be a *constant expression*: a literal, or
arithmetic on literals. Anything that has to run goes in the constructor.

```as?error&file=Wrong.as
class Wrong {
  var made:Date = new Date();
}
```

```text?output
A class's instance variables may only be initialized to compile-time constant expressions.
```

The value is kept in the prototype, so an array or object given there is shared by all
instances. That is seldom meant; make it in the constructor:

```as?file=Team.as
class Team {
  var shared:Array = [];
  var own:Array;

  function Team() {
    own = [];
  }
}
```

```as
var a:Team = new Team();
var b:Team = new Team();
a.shared.push("x");
a.own.push("x");
trace(b.shared.length);
trace(b.own.length);
```

```text?output
1
0
```

## Constructor

The function with the class's own name runs for each `new`. It can't declare a result type or
return a value, and there can be only one. Without one, the class gets an empty one. A `private`
constructor keeps other classes from making instances.

## Methods

```as?part
[attributes] function name(parameters):ResultType { statements }
```

Methods are functions; [Functions](functions.md) applies, except that several methods can't share
a name with different parameters.

### Members by their bare name

In a method, a member can be used by its bare name or after `this.`; the compiler adds `this.`
for you. A parameter or local variable of the same name hides the member, so there the long form
is needed:

```as?part
function setStep(step:Number):Void {
  this.step = step;
}
```

The compiler adds nothing inside a function written within a method, and `this` is another
object there. Keep the instance in a variable:

```as?file=Lost.as
class Lost {
  private var n:Number = 7;

  function wrong():Function {
    return function() {
      return this.n;
    };
  }

  function right():Function {
    var me:Lost = this;
    return function() {
      return me.n;
    };
  }
}
```

```as
var l:Lost = new Lost();
var wrong:Function = l.wrong();
var right:Function = l.right();
trace(wrong());
trace(right());
```

```text?output
undefined
7
```

A bare name that is no member, variable or class is an error in a class, unlike in a frame
script.

## Static members

A static member exists once, with the class, and is used through the class's name:

```as?file=Ticket.as
class Ticket {
  static var PRICE:Number = 12;
  private static var sold:Number = 0;
  var number:Number;

  function Ticket() {
    sold++;
    number = sold;
  }

  static function total():Number {
    return sold * PRICE;
  }
}
```

```as
new Ticket();
var t:Ticket = new Ticket();
trace(t.number);
trace(Ticket.total());
```

```text?output
2
24
```

Inside the class the bare name is enough. A static method has no `this` and can't use the
instance's members. Unlike others, a static variable's first value can be any expression; it is
worked out when the class is defined.

A subclass can use the static members it inherits by their bare name or through its own name.
They remain the same variables.

## get and set

A pair of functions can stand behind what looks like a variable:

```as?file=Thermometer.as
class Thermometer {
  private var c:Number = 0;

  function get fahrenheit():Number {
    return c * 9 / 5 + 32;
  }

  function set fahrenheit(f:Number):Void {
    c = (f - 32) * 5 / 9;
  }

  function get celsius():Number {
    return c;
  }
}
```

```as
var t:Thermometer = new Thermometer();
t.fahrenheit = 212;
trace(t.celsius);
trace(t.fahrenheit);
```

```text?output
100
212
```

The `get` function takes no parameters, the `set` function exactly one. Leaving out `set` makes
the property read-only. The variable that holds the value needs another name than the property.

Getters can be called more often than the source shows (after each assignment, for one), so they
should do nothing but give the value.

## Inheritance

`extends` makes a class a more specific kind of another. It has all the other's members, private
ones included, and can add to them or replace methods. A class extends one other at most; without
`extends` it extends `Object`.

```as?file=Shape.as
class Shape {
  private var name:String;

  function Shape(name:String) {
    this.name = name;
  }

  function area():Number {
    return 0;
  }

  function describe():String {
    return name + ", area " + area();
  }
}
```

```as?file=Rect.as
class Rect extends Shape {
  private var w:Number;
  private var h:Number;

  function Rect(w:Number, h:Number) {
    super("rectangle");
    this.w = w;
    this.h = h;
  }

  function area():Number {
    return w * h;
  }

  function describe():String {
    return super.describe() + ", " + w + " by " + h;
  }
}
```

```as
var s:Shape = new Rect(3, 4);
trace(s.describe());
trace(s instanceof Shape);
```

```text?output
rectangle, area 12, 3 by 4
true
```

- Which method runs depends on the object, not on the declared type: `describe()` in `Shape`
  calls the `area()` of `Rect`. There is nothing to write for this.
- `super(...)` calls the superclass's constructor, `super.method(...)` its version of a method.
- A constructor that doesn't call `super()` has it called first, without arguments.
- A replacing method isn't checked against the one it replaces. Keep the parameters the same.

An instance of a subclass fits a variable of the superclass's type. The other way needs a
[cast](types.md#casts), which gives `null` if the object isn't one:

```as
var s:Shape = new Shape("plain");
var r:Rect = Rect(s);
trace(r);
```

```text?output
null
```

### Extending built-in classes

`MovieClip` is the one most often extended: a library symbol linked to the class (*Linkage* in
its properties) makes instances of it. Such instances come from the timeline or
`attachMovie()`; `new` gives an object that isn't on the stage. For them the constructor gets no
arguments, and clips inside the symbol are declared as variables with the instances' names.

Classes the player implements natively, such as `Array` or `Date`, can be extended too, if the
constructor calls `super()`.

## Dynamic classes

An instance of an ordinary class accepts only the members the class declares, as far as the
compiler can tell. `dynamic` before `class` lets any property be added:

```as?file=Bag.as
dynamic class Bag {
  var size:Number = 0;
}
```

```as
var b:Bag = new Bag();
b.colour = "blue";
trace(b.colour);
```

```text?output
blue
```

Among the built-in classes `Object`, `Array`, `Function` and `MovieClip` are dynamic. Subclasses of
a dynamic class are dynamic as well.

The restriction is the compiler's alone. Through a variable without a type, or with brackets,
properties can be added to any object, and private members reached:

```as
var c = new Counter();
c.next();
trace(c.count);
```

```text?output
1
```

## Interfaces

An interface lists methods without their bodies. A class that `implements` it promises to have
them, and can be used where the interface is the type:

```as?file=Drawable.as
interface Drawable {
  function draw(depth:Number):String;
}
```

```as?file=Star.as
class Star implements Drawable {
  function draw(depth:Number):String {
    return "star at " + depth;
  }
}
```

```as
var d:Drawable = new Star();
trace(d.draw(3));
trace(d instanceof Drawable);
```

```text?output
star at 3
true
```

The compiler checks that each method is there with the same parameters and result:

```as?error&file=Hollow.as
class Hollow implements Drawable {
}
```

```text?output
The class must implement method 'draw' from interface 'Drawable'.
```

An interface stands in its own file like a class. It has only methods, all public, no variables
and no attributes. It can extend other interfaces, and a class can implement several, separated
by commas after `implements`. `extends` comes before `implements`.

## Packages

A package is a folder of class files. The class's full name has the folders in it, separated by
dots, and the file's place has to match:

```as?file=shop/tax/Vat.as
class shop.tax.Vat {
  static function add(price:Number):Number {
    return price * 1.2;
  }
}
```

This is `shop/tax/Vat.as` in one of the class path's folders. Elsewhere the class is used by its
full name, or by its short one after an `import`:

```as
import shop.tax.Vat;

trace(Vat.add(10));
trace(shop.tax.Vat.add(100));
```

```text?output
12
120
```

`import shop.tax.*;` allows the short names of all classes in the folder, but not of folders
inside it. An import holds only for the script or class file it stands in, so each frame script
needs its own. Importing alone puts nothing in the movie.

Without the import the short name means nothing to the compiler. In a frame script that isn't an
error: `Vat` is then an undefined variable, and the call does nothing.

To avoid clashes, packages are named after a web address turned round: `com.example.game`.

## Intrinsic declarations

`intrinsic class` declares members without bodies, for a class that already exists in the player
or in another movie. The compiler checks its use and puts nothing in the movie. The built-in
classes are declared this way.

```as?file=Host.as
intrinsic class Host {
  static var version:String;
  static function notify(message:String):Void;
}
```
