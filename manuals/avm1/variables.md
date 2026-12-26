# Variables and Objects

## Variables

A variable is found by its name, a text on the stack:

| Action | Does |
|---|---|
| `GetVariable` | `name → value` |
| `SetVariable` | `name, value →` |
| `DefineLocal` | `name, value →` `var name = value` |
| `DefineLocal2` | `name →` `var name`; one that is there keeps its value |
| `Delete2` | `name → done` Deletes it and says whether that was possible |

`GetVariable` looks in the innermost scope first: the objects of `With`, the function's own variables, those
of the functions around it, the clip, `_global`. `SetVariable` changes the variable where it is found; if
there is none, it makes one in the clip. In a function `DefineLocal` makes a variable that is gone when
the function ends, on a frame it makes one in the clip.

```avm1
  Push "count", 1
  DefineLocal
  Push "count", "count"
  GetVariable
  Increment
  SetVariable
  Push "count"
  GetVariable
  Trace
```

```text?output
2
```

The name can be a path. `"ball.speed"`, `"_root.ball:speed"` and `"/ball:speed"` are all found, so one
action can do what ActionScript spells out in several. The names `this`, `_root`, `_parent`, `_global` and
`_level0` are found the same way.

## Members

| Action | Does |
|---|---|
| `GetMember` | `object, name → value` |
| `SetMember` | `object, name, value →` |
| `Delete` | `object, name → done` |

An entry of an array is a member whose name is a number. `a.b.c` is a variable and two members:

```avm1
  Push "a", "b", "c", 5, 1     ; a = {b: {c: 5}}
  InitObject
  Push 1
  InitObject
  SetVariable
  Push "a"
  GetVariable
  Push "b"
  GetMember
  Push "c"
  GetMember
  Trace
```

```text?output
5
```

A member of `undefined` or `null` gives `undefined`, and setting one does nothing.

## Making objects and arrays

| Action | Does |
|---|---|
| `InitArray` | `last, ..., first, count → array` |
| `InitObject` | `name, value, ..., count → object` |
| `NewObject` | `last, ..., first, count, class → object` `new class(first, ...)`, the class by its name |
| `NewMethod` | `last, ..., first, count, object, name → object` `new object.name(first, ...)`. With `""` or `undefined` for the name it is `new object(...)` |

Beware of the order. The entries of an array and the arguments of a call are pushed *from the last to the
first*, but the pairs of an object in the order they are written.

```avm1
  Push "c", "b", "a", 3
  InitArray
  Trace
  Push 5, 1, "Array"
  NewObject
  Push "length"
  GetMember
  Trace
```

```text?output
a,b,c
5
```

## All members of an object

| Action | Does |
|---|---|
| `Enumerate2` | `object → undefined, name, ..., name` |
| `Enumerate` | `name → undefined, name, ..., name` The same for a variable |

They put all names on the stack at once, on top of an `undefined` that says where they end. `for (var k in o)`
is therefore a loop that takes one name after the other until it meets that:

```avm1
  Push "x", 1, "y", 2, 2
  InitObject
  Enumerate2
Next:
  StoreRegister 0
  Push null
  Equals2
  If Done
  Push r:0
  Trace
  Jump Next
Done:
```

```text?output
x
y
```

A loop that is left early has to take the rest from the stack.
