# Names

A name in AVM2 isn't just a text. It has a *namespace*, which says who may use it: two members `count` in different
namespaces are two members.

## Namespaces

| Kind | For |
|---|---|
| `PackageNamespace("flash.display")` | `public` in this package. `PackageNamespace("")` is where `trace` and `Array` are, and all public members of classes |
| `PackageInternalNs("shapes")` | `internal` |
| `PrivateNamespace(...)` | `private`. Every entry in the pool is a namespace of its own, whatever its text is |
| `ProtectedNamespace("Main")` | `protected` |
| `StaticProtectedNs("Main")` | `protected static` |
| `Namespace("http://...")` | A namespace the program declares |
| `ExplicitNamespace("a")` | The same, hardly ever used |

## Kinds of names

| Name | Has | Is for |
|---|---|---|
| `QName(ns, "a")` | One namespace and a text | A member the compiler knows |
| `Multiname("a", [ns, ns])` | A text and several namespaces | `object.a`, when the type of `object` isn't known: all namespaces that are open there |
| `MultinameL([ns, ns])` | Only namespaces. The text comes from the stack | `object[a]` |
| `RTQName("a")` | Only a text. The namespace comes from the stack | `object.ns::a` |
| `RTQNameL()` | Nothing. Both come from the stack | `object.ns::[a]` |
| `TypeName(name<name>)` | A name with a type | `Vector.<int>` |

An `A` after the first part means an attribute in XML, `@a`: `QNameA`, `MultinameA`, `MultinameAL`.

What comes from the stack is above the object, the namespace before the text. In this manual `[ns, name]` in the stack
of an instruction means these, if the name needs them:

```avm2
  pushstring "color"
  pushstring "red"
  newobject 1
  setlocal1
  findpropstrict QName(PackageNamespace(""), "trace")
  getlocal1
  getproperty QName(PackageNamespace(""), "color")
  getlocal1
  pushstring "color"
  getproperty MultinameL([PackageNamespace("")])
  getlocal1
  pushnamespace PackageNamespace("")
  getproperty RTQName("color")
  callpropvoid QName(PackageNamespace(""), "trace"), 3
```

```text?output
red red red
```

If a class has the name in more than one of the namespaces of a `Multiname`, that is an error. Compilers therefore
report it.

## Finding a name

| Instruction | Stack | Does |
|---|---|---|
| `findpropstrict name` | `[ns, name] → object` | Looks for the object that has the name: through the scope stack from the top down, then the scopes around the function, then everything that is loaded. If there is none, error 1065 |
| `findproperty name` | `[ns, name] → object` | The same, but if there is none, gives the global object: to make a new variable |
| `finddef name` | `→ object` | Looks only in what is loaded |
| `getlex name` | `→ value` | `findpropstrict` and `getproperty` in one. The name must not need the stack |

A call by name needs the object first, and then the arguments, which is why `findpropstrict` stands far
before the `callpropvoid` it is for.

```avm2
  findpropstrict QName(PackageNamespace(""), "nothere")
  pop
```

```text?output
ReferenceError: Error #1065: Variable nothere is not defined.
	at global$init()
```

## The scope stack

| Instruction | Does |
|---|---|
| `pushscope` | `object →` Puts an object on the scope stack |
| `pushwith` | `object →` The same for `with`: also finds members that aren't declared |
| `popscope` | Takes the top one off |
| `getscopeobject 0` | `→ object` One of the scopes of this function, counted from its first |
| `getglobalscope` | `→ object` The outermost: the script's object |

A function starts with none of its own. The first two instructions of a method put `this` there, so that
members are found without `this.`:

```avm2?part
  getlocal0
  pushscope
```

The first scope of all counts as the global object: names aren't looked for in it, but in what is loaded. A function
that is a member of a script therefore needs these two instructions as well, before it puts anything else there.
