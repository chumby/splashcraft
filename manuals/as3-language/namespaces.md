# Namespaces

Every member's full name has two parts: a namespace and the name proper. `public`, `private`,
`protected` and `internal` are namespaces the language provides. A program can declare its own,
which makes access rules of its own. Most programs never need to.

## Declaring one

In a class or a package, `namespace` declares one, with an optional address (a text that is never
looked up) or another namespace as its value:

```as3?file=kit/tool_internal.as
package kit {
  public namespace tool_internal = "http://example.com/kit/internal";
}
```

Two namespaces with the same address are the same one. Without an address each is unique.

## Using it

The namespace stands before a member in the place of `public` or `private`:

```as3?file=kit/Engine.as
package kit {
  use namespace tool_internal;

  public class Engine {
    tool_internal var starts:int = 0;

    public function start():void {
      starts++;
    }
  }
}
```

The member exists for others only under its full name. There are two ways to use it:

- `object.ns::member` names the namespace on the spot;
- `use namespace ns;` *opens* it for the rest of the class, package or file, whose bare names
  then find its members.

```as3?file=test/Bench.as
package test {
  import kit.*;

  use namespace tool_internal;

  public class Bench {
    public function check(e:Engine):int {
      return e.starts;
    }
  }
}
```

```as3
import kit.*;
import test.Bench;

var e:Engine = new Engine();
e.start();
trace(new Bench().check(e));
trace(e.tool_internal::starts);
```

```text?output
1
1
```

Without either:

```as3?error
import kit.*;

trace(new Engine().starts);
```

```text?output
1178: Attempted access of inaccessible property starts through a reference with static type kit:Engine.
```

In a frame script `use namespace` has no effect on the script's own code; write `::` there.

This is what namespaces are good for: letting some classes of several packages work together
without making members public to everyone. It isn't protection, as anyone can open the namespace.
It only says that one does so on purpose.

## The same name twice

Members with the same name in different namespaces don't collide. A namespace can also be a value,
of the type `Namespace`, and choose between them while running:

```as3?file=Greeter.as
package {
  public class Greeter {
    public namespace english;
    public namespace french;

    english function hello():String {
      return "hello";
    }

    french function hello():String {
      return "bonjour";
    }

    public function greet(language:Namespace):String {
      return language::hello();
    }
  }
}
```

```as3
var g:Greeter = new Greeter();
trace(g.greet(Greeter.english), g.greet(Greeter.french));
```

```text?output
hello bonjour
```

## Rules

- A member has one namespace. `public tool_internal var x` is an error.
- A namespace attribute goes only before members of a class.
- `override` works for methods in a namespace, which has to be the same in both classes.
- If two opened namespaces both have the name, the compiler reports an ambiguous reference
  (error 1000).

## Those that come up elsewhere

- `AS3` is the namespace of the built-in classes' methods. It is opened by default and rarely
  written.
- `flash_proxy`, for [classes derived from `Proxy`](objects.md#properties-made-up-on-the-spot).
- XML documents have [namespaces](xml.md#namespaces-in-documents) as well, used with the same
  `::`.
