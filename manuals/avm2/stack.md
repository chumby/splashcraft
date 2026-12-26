# The Machine

A function that runs has three places for values:

| Place | Has |
|---|---|
| The *stack* | What instructions take and leave |
| The *registers* | `this` in register 0, then the parameters, then other local variables |
| The *scope stack* | The objects in which names are looked for |

In this manual, `a, b → c` means: takes `b` from the top and `a` below it, and leaves `c`. So what is pushed first is
on the left.

```avm2
  findpropstrict QName(PackageNamespace(""), "trace")
  pushbyte 7
  pushbyte 5
  subtract                 ; 7, 5 → 2
  callpropvoid QName(PackageNamespace(""), "trace"), 1
```

```text?output
2
```

Arguments are in the order of the source, not turned around as in AVM1.

## Constants

| Instruction | Pushes |
|---|---|
| `pushbyte 5` | A whole number from -128 to 127 |
| `pushshort 1000` | A whole number of 16 bits, with sign |
| `pushint 70000` | An `int` |
| `pushuint 4000000000` | A `uint` |
| `pushdouble 1.5` | A `Number` |
| `pushstring "a"` | A text |
| `pushtrue`, `pushfalse` | `true`, `false` |
| `pushnull`, `pushundefined`, `pushnan` | `null`, `undefined`, `NaN` |
| `pushnamespace Namespace("http://a")` | A `Namespace` |

`pushbyte` and `pushshort` need no entry in the pool.

## Moving values

| Instruction | Stack |
|---|---|
| `pop` | `a →` |
| `dup` | `a → a, a` |
| `swap` | `a, b → b, a` |

## Registers

| Instruction | Does |
|---|---|
| `getlocal0`, `getlocal1`, `getlocal2`, `getlocal3` | `→ value` In one byte |
| `getlocal 4` | `→ value` |
| `setlocal0`, `setlocal1`, `setlocal2`, `setlocal3`, `setlocal 4` | `value →` |
| `kill 4` | Sets the register to `undefined` |
| `inclocal_i 4`, `declocal_i 4` | Adds or subtracts 1, as `int` |
| `inclocal 4`, `declocal 4` | The same as `Number` |

Setting a register takes the value from the stack; `dup` before it keeps one.

Registers have no names. In a movie that can be debugged, `debug` gives them:

| Instruction | Says |
|---|---|
| `debugfile "a.as"` | Which file the code is from |
| `debugline 12` | The line |
| `debug kind=1 name="count" reg=2 extra=12` | That register 3 is `count`: registers are counted from 0 here, without `this`. `extra=` is the line |
| `bkpt`, `bkptline 12` | A place to stop in a debugger |
| `timestamp` | Nothing |
| `nop` | Nothing |

## What is checked before

Before a function runs for the first time, the player checks its code. If something is wrong, a `VerifyError` is
thrown and none of it runs:

| Error | Because |
|---|---|
| 1011 | There is an instruction the player doesn't know |
| 1020 | The code goes on past its end |
| 1021 | A jump goes into the middle of an instruction, or back to a place without `label` |
| 1024 | More is taken from the stack than is there |
| 1025 | There is no such register: `locals` is too small |
| 1030 | Two ways to the same place come with different numbers of values on the stack |

```avm2
  pushtrue
  iffalse L1
  pushbyte 1        ; only on one of the two ways
L1:
  returnvoid
```

```text?output
VerifyError: Error #1030: Stack depth is unbalanced. 1 != 0.
```

```avm2
  pop
```

```text?output
VerifyError: Error #1024: Stack underflow occurred.
```

## Instructions that don't run

The player refuses some instructions that programs for bytecode know, with error 1011. They are from an attempt to
have decimal numbers in the language, or were given up: `pushdecimal`, `pushdnan`, `pushuninitialized`,
`convert_m`, `convert_m_p`, `add_p`, `subtract_p`, `multiply_p`, `divide_p`, `modulo_p`, `negate_p`, `increment_p`,
`decrement_p`, `inclocal_p`, `declocal_p`, `deldescendants`.
