# The Stack

AVM1 has no places for the parts of a sum. All goes over the *stack*: actions take their values from
its top and put the result there.

```avm1
  Push 2, 3
  Add2
  Push 10
  Multiply
  Trace          ; (2 + 3) * 10
```

```text?output
50
```

In this manual a line such as `a, b → a + b` says what an action takes and leaves: `b` was on top and is
taken first.

An empty stack gives `undefined`; that is no error. All scripts of a movie share one stack, but
a compiler leaves it as it was at the end of each statement, so `Pop` follows a call whose result nobody
wants.

| Action | Does |
|---|---|
| `Push` | Puts one or more values on the stack |
| `Pop` | `a →` Takes one away |
| `PushDuplicate` | `a → a, a` |
| `StackSwap` | `a, b → b, a` |
| `StoreRegister n` | `a → a` Copies the top into a register, and leaves it |
| `ConstantPool` | Sets the texts that `Push` can name by number |

## Types

A value is `undefined`, `null`, a boolean, a number, a text or an object. The kinds of numbers that `Push`
has are all the same once they are on the stack: a number with double precision.

| Action | `a →` |
|---|---|
| `TypeOf` | `"undefined"`, `"null"`, `"boolean"`, `"number"`, `"string"`, `"object"`, `"function"` or `"movieclip"` |
| `ToNumber` | The number |
| `ToString` | The text |
| `ToInteger` | The number without its fraction, in 32 bits |

Most actions change values into the type they need by themselves, as in
[Types and Values](../as2-language/types.md). What becomes of `undefined` depends on the
version of the movie: as text it is `""` up to SWF 6 and `"undefined"` from 7.

```avm1?v=6
  Push undefined, "!"
  Add2
  Trace
```

```text?output
!
```

```avm1?v=7
  Push undefined, "!"
  Add2
  Trace
```

```text?output
undefined!
```

## The constant pool

A text that is used often would be in the movie again and again. `ConstantPool` lists texts once, at the
beginning of a script, and `Push` names them by number. The pool holds until the next `ConstantPool`.
A function keeps the one it was made with.

```avm1
  ConstantPool "count", "The count is "
  Push c:0, 3
  SetVariable
  Push c:1, c:0
  GetVariable
  Add2
  Trace
```

```text?output
The count is 3
```

## Registers

Registers are places for values that are faster than variables. A script on a frame has four, 0 to 3,
which all such scripts share. A function made with
[`DefineFunction2`](functions.md#definefunction2) has up to 255 of its own.

```avm1
  Push "kept"
  StoreRegister 1
  Pop
  Push r:1, r:1
  Add2
  Trace
```

```text?output
keptkept
```
