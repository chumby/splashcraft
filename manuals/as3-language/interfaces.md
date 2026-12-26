# Interfaces

An interface is a list of methods. A class that *implements* it promises to have them all, and its
objects can then be used wherever the interface is asked for, whatever class they extend.

```as3?file=shapes/IShape.as
package shapes {
  public interface IShape {
    function get area():Number;
    function scale(by:Number):void;
  }
}
```

```as3?file=shapes/Square.as
package shapes {
  public class Square implements IShape {
    private var side:Number;

    public function Square(side:Number) {
      this.side = side;
    }

    public function get area():Number {
      return side * side;
    }

    public function scale(by:Number):void {
      side *= by;
    }
  }
}
```

```as3
import shapes.*;

function double(shape:IShape):void {
  shape.scale(2);
  trace(shape.area);
}
var s:Square = new Square(3);
double(s);
trace(s is IShape);
```

```text?output
36
true
```

By custom an interface's name starts with `I`.

## What an interface can hold

Methods, getters and setters, without a body. There are no variables, no constants, no static
members, no constructor, and no access attributes, as everything in it is public:

```as3?file=shapes/IBad.as&error
package shapes {
  public interface IBad {
    var size:Number;
  }
}
```

```text?output
1139: Variable declarations are not permitted in interfaces.
```

An interface is `public` or `internal`, as a class is, in a file with its name.

## Implementing

The class's methods must be `public` and have the same parameters and result. The parameters'
names may differ. One that is missing is an error:

```as3?file=shapes/Blob.as&error
package shapes {
  public class Blob implements IShape {
    public function get area():Number {
      return 1;
    }
  }
}
```

```text?output
1044: Interface method scale in namespace shapes:IShape not implemented by class shapes:Blob.
```

A class can implement several interfaces, separated by commas, and extend a class as well;
`extends` comes first:

```as3?part
public class Player extends Sprite implements IMovable, IDrawable {
```

Classes that extend it implement them too.

## Extending an interface

An interface can extend others, one or several. A class that implements it needs the methods of
all:

```as3?file=shapes/ISolid.as
package shapes {
  public interface ISolid extends IShape {
    function get volume():Number;
  }
}
```

## Using one

An interface is a type like any other: for variables, parameters, `is`, `as` and casts. `new`
doesn't work, as there is nothing to make:

```as3?error
import shapes.*;

var s:IShape = new IShape();
```

```text?output
1156: Interfaces cannot be instantiated with the new operator.
```

Through a variable of the interface's type only the interface's methods can be used. Properties
set on the class need a cast.
