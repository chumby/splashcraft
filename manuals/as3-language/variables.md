# Variables and scope

## var

`var` declares a variable, after a colon its type, and optionally its first value:

```as3
var count:int = 3;
var title:String;
var a:int = 1, b:int = 2;
trace(count, title, a + b);
```

```text?output
3 null 3
```

A variable has to be declared. An unknown name is an error:

```as3?error
total = 5;
```

```text?output
1120: Access of undefined property total.
```

With no type (or with `*`) a variable takes anything, and the compiler checks nothing about it.
Declare types: they find mistakes, and typed code usually runs faster.

## const

`const` declares a variable that gets its value once, in the declaration:

```as3?error
const LIMIT:int = 10;
LIMIT = 11;
```

```text?output
1049: Illegal assignment to a variable specified as constant.
```

This goes for constants of a class too: not even the constructor can set one later. Only the
variable is constant. An object it refers to can still change:

```as3
const LIST:Array = [1];
LIST.push(2);
trace(LIST);
```

```text?output
1,2
```

## Where a variable is known

| Declared | Known | Lives |
|---|---|---|
| In a function | In that function and those inside it | Until the call ends and nothing inside it is still in use |
| As a parameter | The same | The same |
| In a frame script, outside functions | In all scripts of that timeline; from outside as its property | As long as the timeline |
| In a class | Where its [access attribute](classes.md#access) allows | As long as the object, or the class if static |
| In a package, outside a class | Wherever it is imported | Always |

What the whole movie shares is best a static member of a class:

```as3?file=Game.as
package {
  public class Game {
    public static var score:int = 0;
  }
}
```

```as3
Game.score += 10;
trace(Game.score);
```

```text?output
10
```

## Blocks have no scope

A variable declared in a block, even in a loop's head, belongs to the whole function:

```as3
function test():void {
  for (var i:int = 0; i < 3; i++) {
    var last:int = i;
  }
  trace(i, last);
}
test();
```

```text?output
3 2
```

It also exists before its declaration is reached, with its type's default value. Only the
assignment happens in its place.

```as3
function test():void {
  trace(n);
  var n:int = 5;
  trace(n);
}
test();
```

```text?output
0
5
```

Hence declaring a variable twice in a function is one variable. The compiler accepts it if the
type is the same and refuses it otherwise. On a timeline and in a class it is always an error:

```as3?error
for (var i:int = 0; i < 2; i++) {}
for (var i:int = 0; i < 2; i++) {}
```

```text?output
1151: A conflict exists with definition i in namespace internal.
```

Declare the variable once before the loops, or put the code in functions.

## Finding a name

A bare name is looked for from the inside out:

1. the function's own variables and parameters;
2. those of the functions around it;
3. the members of the object (`this`), its class and the classes it extends, static ones included;
4. the file's own definitions, the package, what is imported, and the top level.

A local variable hides a member of the same name. `this.` reaches the member:

```as3?file=Box.as
package {
  public class Box {
    public var width:Number;

    public function Box(width:Number) {
      this.width = width;
    }
  }
}
```

```as3
trace(new Box(20).width);
```

```text?output
20
```

Without `this.`, that constructor would assign the parameter to itself, and no message would say
so.

## Letting go

An object is removed from memory some time after nothing refers to it any more. Setting a variable
to `null` lets go of its object; nothing destroys an object by force. What commonly keeps objects
alive by mistake:

- a listener they added to something that lives on, such as `stage`;
- a running `Timer`;
- an array, `Dictionary` or static variable that still has them.

`delete` removes a property from a dynamic object, never a variable:

```as3?error
var n:int = 5;
delete n;
```

```text?output
1189: Attempt to delete the fixed property n.  Only dynamically defined properties can be deleted.
```
