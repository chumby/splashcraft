# Classes

## A class file

```as3?file=shapes/Circle.as
package shapes {
  public class Circle {
    public static const UNIT:String = "px";

    private var radius:Number;

    public function Circle(radius:Number) {
      this.radius = radius;
    }

    public function get area():Number {
      return Math.PI * radius * radius;
    }

    public function describe():String {
      return "circle of " + radius + UNIT;
    }
  }
}
```

```as3
import shapes.Circle;

var c:Circle = new Circle(2);
trace(c.describe());
trace(c.area.toFixed(2));
```

```text?output
circle of 2px
12.57
```

The file is `Circle.as` in a folder `shapes`; both names have to match the code, capitals
included. [Packages and files](packages.md) says where the folder has to be.

A class can't be declared in a frame script, nor inside another class or function.

## The parts of a class

| Part | Is |
|---|---|
| `var` | A variable. Each object has its own |
| `const` | The same, with a value that never changes |
| `function` | A method |
| `function get`, `function set` | A property worked by code |
| `static` before one of these | A member of the class itself; there is one |
| `function` with the class's name | The constructor |
| `namespace` | See [Namespaces](namespaces.md) |
| Other statements | Run once, when the class is first used |

### Attributes of a class

| Attribute | Means |
|---|---|
| `public` | Can be used from other packages |
| `internal`, or none | Only within the package |
| `dynamic` | Objects can be given further [properties](objects.md) while running |
| `final` | No class can extend it |

## Access

An attribute before a member says from where it can be used:

| Attribute | In the class | In classes that extend it | In the package | Elsewhere |
|---|---|---|---|---|
| `private` | Yes | | | |
| `protected` | Yes | Yes | | |
| `internal`, or none | Yes | If in the package | Yes | |
| `public` | Yes | Yes | Yes | Yes |

```as3?error
import shapes.Circle;

trace(new Circle(2).radius);
```

```text?output
1178: Attempted access of inaccessible property radius through a reference with static type shapes:Circle.
```

The player enforces this as well: brackets and untyped variables don't get round it.

`private` is about the class, not the object. A method can use the private members of another
object of the same class. `protected` is narrower than it looks: a class that extends `Base` can
use the member through `this`, but not through a variable of type `Base`.

## The constructor

A function with the class's name. It runs for each `new`, with its arguments, can only be
`public`, and has no result type. Without one, `new` takes no arguments.

A new object is made in this order:

1. all its variables get their types' default values;
2. the initial values in the variables' declarations are worked out, from top to bottom;
3. the constructor's body runs, and at its `super()` those of the class it extends.

```as3?file=Order.as
package {
  public class Order {
    private var a:int = say("a");
    private var b:int = say("b");

    public function Order() {
      trace("constructor");
    }

    private function say(what:String):int {
      trace(what);
      return 1;
    }
  }
}
```

```as3
new Order();
```

```text?output
a
b
constructor
```

There is one constructor per class and one method per name. Where other languages declare several
with different parameters, use [default values](functions.md#default-values).

## Properties worked by code

A *getter* and a *setter* look like a variable from outside:

```as3?file=Volume.as
package {
  public class Volume {
    private var _level:int = 5;

    public function get level():int {
      return _level;
    }

    public function set level(value:int):void {
      _level = Math.max(0, Math.min(10, value));
    }

    public function get percent():int {
      return _level * 10;
    }
  }
}
```

```as3
var v:Volume = new Volume();
v.level = 99;
trace(v.level, v.percent);
v.level--;
trace(v.level);
```

```text?output
10 100
9
```

- They are used without parentheses. `v.level()` is an error.
- The setter has one parameter, of the type the getter returns, and the result `void`.
- With a getter alone the property can only be read:

```as3?error
var v:Volume = new Volume();
v.percent = 50;
```

```text?output
1059: Property is read-only.
```

A `var` can become a getter and setter later without a change to the code that uses it.

## Static members

A `static` member belongs to the class. It is used through the class's name, inside the class
also by its bare name:

```as3?file=Ticket.as
package {
  public class Ticket {
    public static const PRICE:int = 12;
    private static var sold:int = 0;

    public var number:int;

    public function Ticket() {
      number = ++sold;
    }

    public static function takings():int {
      return sold * PRICE;
    }
  }
}
```

```as3
new Ticket();
var t:Ticket = new Ticket();
trace(t.number, Ticket.takings());
```

```text?output
2 24
```

- Through an object it doesn't exist: `t.takings()` is an error.
- A class that extends this one can use it by its bare name, but it isn't a member of that class.
- In a static method there is no `this`.

Static variables get their values when the class is first used, from top to bottom, together with
any loose statements in the class body.

## Inheritance

`extends` makes a class a special kind of another. It has all the other's members and can add to
them:

```as3?file=pets/Animal.as
package pets {
  public class Animal {
    protected var name:String;

    public function Animal(name:String) {
      this.name = name;
    }

    public function describe():String {
      return name + " says " + sound();
    }

    protected function sound():String {
      return "nothing";
    }
  }
}
```

```as3?file=pets/Cat.as
package pets {
  public class Cat extends Animal {
    public function Cat(name:String) {
      super(name);
    }

    override protected function sound():String {
      return "meow";
    }

    override public function describe():String {
      return super.describe() + ", then sleeps";
    }
  }
}
```

```as3
import pets.*;

var a:Animal = new Cat("Tom");
trace(a.describe());
trace(a is Cat, a is Animal);
```

```text?output
Tom says meow, then sleeps
true true
```

A class extends one other; without `extends` it extends `Object`. Methods, getters and setters are
found by what the object is, not by the variable's type, as `describe()` shows.

### override

A method that replaces an inherited one has to say `override`, and must have the same parameters,
result type and access. A misspelt name is thus found:

```as3?file=pets/Dog.as&error
package pets {
  public class Dog extends Animal {
    public function Dog() {
      super("Rex");
    }

    override protected function sounds():String {
      return "woof";
    }
  }
}
```

```text?output
1020: Method marked override must override another method.
```

- `super.method()` calls the replaced one, `super.property` reads or sets a replaced property.
- Variables can't be overridden, nor can static members and constructors.
- A private member of the other class isn't in the way: the name is free.
- `final` before a method forbids overriding it.

### super()

A constructor calls the one of the class it extends with `super(...)`. Left out, it is called
without arguments at the start, which is an error if it needs some:

```as3?file=pets/Fish.as&error
package pets {
  public class Fish extends Animal {
  }
}
```

```text?output
1203: No default constructor found in base class pets:Animal.
```

Statements before `super()` are allowed. By then this class's own variables have their initial
values. If the other class's constructor calls a method this class overrides, the overriding one
runs, before the rest of this constructor has.

### Which class to extend

"Is a" is the test: a cat is an animal. A class that merely uses another has it in a variable. To
promise only that certain methods are there, use an [interface](interfaces.md).

## Abstract classes

The language has none: any class can be made with `new`, unless its constructor refuses. The usual
way out is a method that throws an error, for others to override:

```as3?file=Job.as
package {
  public class Job {
    public function run():void {
      throw new Error("run() has to be overridden");
    }
  }
}
```

## Single objects

A constructor can't be private either. A class that is to have only one object offers it through a
static property:

```as3?file=Settings.as
package {
  public class Settings {
    private static var _instance:Settings;

    public var volume:int = 5;

    public static function get instance():Settings {
      if (!_instance) _instance = new Settings();
      return _instance;
    }
  }
}
```

```as3
Settings.instance.volume = 7;
trace(Settings.instance.volume);
```

```text?output
7
```
