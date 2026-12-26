# Functions and Classes

## Calling

| Action | Does |
|---|---|
| `CallFunction` | `last, ..., first, count, name → result` Calls a function by its name |
| `CallMethod` | `last, ..., first, count, object, name → result` Calls a method. With `""` or `undefined` for the name it calls the object itself |
| `Return` | `value →` Ends the function with a result |

The arguments are pushed from the last to the first, then how many there are.

```avm1
  Push 2, 3, 2, "Math"      ; Math.pow(3, 2)
  GetVariable
  Push "pow"
  CallMethod
  Trace
```

```text?output
9
```

A function without `Return` gives `undefined`. There is always a result on the stack, so a call for its own
sake is followed by `Pop`.

## DefineFunction

```avm1
  DefineFunction "add" ("a", "b") {
    Push "a"
    GetVariable
    Push "b"
    GetVariable
    Add2
    Return
  }
  Push 3, 2, 2, "add"
  CallFunction
  Trace
```

```text?output
5
```

With a name the function becomes a variable. With `""` it is left on the stack: a function in an
expression.

`DefineFunction` has the parameters as variables, and makes `this`, `arguments` and `super` for every call.
It has no registers of its own.

## DefineFunction2

This is the faster kind, from SWF 7. Its variables can be in registers: `regs=` says how many it needs. A
parameter written `r2:"b"` is in register 2 and not a variable; `r0:"b"` is a variable after all.

```avm1
  DefineFunction2 "area" (r1:"w", r2:"h") regs=3 flags=suppressThis|suppressArguments|suppressSuper {
    Push r:1, r:2
    Multiply
    Return
  }
  Push 4, 3, 2, "area"
  CallFunction
  Trace
```

```text?output
12
```

`flags` say which values the function gets besides, and in what way:

| Flag | Bit | Does |
|---|---|---|
| `preloadThis` | 0x0001 | `this` in a register |
| `suppressThis` | 0x0002 | Doesn't make the variable `this` |
| `preloadArguments` | 0x0004 | `arguments` in a register |
| `suppressArguments` | 0x0008 | Doesn't make the variable `arguments` |
| `preloadSuper` | 0x0010 | `super` in a register |
| `suppressSuper` | 0x0020 | Doesn't make the variable `super` |
| `preloadRoot` | 0x0040 | `_root` in a register |
| `preloadParent` | 0x0080 | `_parent` in a register |
| `preloadGlobal` | 0x0100 | `_global` in a register |

A name that isn't made is looked for outside the function: with `suppressThis`, `this` is that of the
script around it.

What is preloaded gets the registers from 1 on, in the order of the table. A function that uses `this` and
`_root` has them in 1 and 2, and its parameters after that:

```avm1
  Push "q", 5
  SetVariable
  DefineFunction2 "f" (r3:"p") regs=4 flags=preloadThis|suppressArguments|suppressSuper|preloadRoot {
    Push r:1, "q"
    GetMember
    Push r:2, "q"
    GetMember
    Add2
    Push r:3
    Add2
    Return
  }
  Push 1, 1, "f"
  CallFunction
  Trace
```

```text?output
11
```

## Classes

AVM1 knows no classes, only functions with a `prototype`. What `class` says in ActionScript 2.0 becomes code in
a `DoInitAction` that makes the function, fills its `prototype` and puts it into `_global`.

| Action | Does |
|---|---|
| `Extends` | `class, superclass →` Gives the class a `prototype` that comes from the other's |
| `ImplementsOp` | `interface, ..., count, class →` Notes the interfaces, for `InstanceOf` |
| `InstanceOf` | `object, class → true or false` |
| `CastOp` | `class, object → object`, or `null` if it isn't one of that class |

```avm1
  DefineFunction "Animal" () {
  }
  DefineFunction "Dog" () {
  }
  Push "Dog"
  GetVariable
  Push "Animal"
  GetVariable
  Extends

  Push "rex", 0, "Dog"
  NewObject
  SetVariable
  Push "rex"
  GetVariable
  Push "Animal"
  GetVariable
  InstanceOf
  Trace
```

```text?output
true
```

`NewObject` and `NewMethod` make objects, see [Variables and Objects](variables.md#making-objects-and-arrays).
