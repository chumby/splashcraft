# Operators and Types

## Numbers

| Instruction | Stack | Operator |
|---|---|---|
| `add` | `a, b → a + b` | `+`: numbers, texts, or XML |
| `subtract` | `a, b → a - b` | `-` |
| `multiply` | `a, b → a * b` | `*` |
| `divide` | `a, b → a / b` | `/` |
| `modulo` | `a, b → a % b` | `%` |
| `negate` | `a → -a` | `-a` |
| `increment`, `decrement` | `a → a + 1`, `a → a - 1` | `++`, `--` |

These give a `Number`. For those that end in `_i` both values and the result are `int`, and what is too large
begins again at the other end:

| Instruction | Stack |
|---|---|
| `add_i`, `subtract_i`, `multiply_i` | `a, b → int` |
| `negate_i`, `increment_i`, `decrement_i` | `a → int` |

```avm2
  findpropstrict QName(PackageNamespace(""), "trace")
  pushint 2147483647
  pushbyte 1
  add
  pushint 2147483647
  pushbyte 1
  add_i
  callpropvoid QName(PackageNamespace(""), "trace"), 2
```

```text?output
2147483648 -2147483648
```

## Bits

| Instruction | Stack | Operator |
|---|---|---|
| `bitand`, `bitor`, `bitxor` | `a, b → int` | `&`, the vertical bar, `^` |
| `bitnot` | `a → int` | `~` |
| `lshift`, `rshift` | `a, count → int` | `<<`, `>>` |
| `urshift` | `a, count → uint` | `>>>` |

## Comparing

| Instruction | Stack | Operator |
|---|---|---|
| `equals` | `a, b → boolean` | `==` |
| `strictequals` | `a, b → boolean` | `===` |
| `lessthan`, `lessequals` | `a, b → boolean` | `<`, `<=` |
| `greaterthan`, `greaterequals` | `a, b → boolean` | `>`, `>=` |
| `not` | `a → boolean` | `!`. With one of the others it makes `!=` and `!==` |

When the result is only for a jump, one of the [jumps that compare](flow.md#jumps) does both.

## Asking for a type

| Instruction | Stack | Does |
|---|---|---|
| `istypelate` | `value, class → boolean` | `is` |
| `istype name` | `value → boolean` | The same with a class known beforehand |
| `astypelate` | `value, class → value or null` | `as` |
| `astype name` | `value → value or null` | The same with a class known beforehand |
| `instanceof` | `value, class → boolean` | `instanceof`: looks at prototypes, and doesn't know interfaces |
| `typeof` | `value → text` | `typeof` |

## Changing the type

A value that goes into a variable with a type is changed to that type. `convert` is what `int(a)` and `String(a)`
do; `coerce` is what an assignment does.

| Instruction | To | |
|---|---|---|
| `convert_i`, `coerce_i` | `int` | |
| `convert_u`, `coerce_u` | `uint` | |
| `convert_d`, `coerce_d` | `Number` | |
| `convert_b`, `coerce_b` | `Boolean` | |
| `convert_s` | `String` | `null` becomes the text `"null"` |
| `coerce_s` | `String` | `null` and `undefined` become `null` |
| `convert_o` | | Only checks: error for `null` and `undefined` |
| `coerce_o` | `Object` | `undefined` becomes `null` |
| `coerce_a` | `*` | Leaves the value as it is |
| `coerce name` | A class | Error 1034 if the value isn't one of it |

```avm2
  findpropstrict QName(PackageNamespace(""), "trace")
  pushnull
  convert_s
  typeof
  pushnull
  coerce_s
  typeof
  callpropvoid QName(PackageNamespace(""), "trace"), 2

  pushbyte 3
  coerce QName(PackageNamespace(""), "Array")
  pop
```

```text?output
string object
TypeError: Error #1034: Type Coercion failed: cannot convert 3 to Array.
	at global$init()
```

The player also needs these at places where two ways meet, so that a register has the same type on both.
That is why compilers write `coerce_a`, which does nothing by itself.

## Fast memory

These read and write the bytes of `ApplicationDomain.currentDomain.domainMemory`, a `ByteArray`, without a call. The
compiler of ActionScript doesn't make them; other compilers do.

| Instruction | Stack | Bytes |
|---|---|---|
| `li8`, `li16`, `li32` | `address → int` | 1, 2 or 4. The first two without sign |
| `lf32`, `lf64` | `address → Number` | 4 or 8 |
| `si8`, `si16`, `si32` | `value, address →` | 1, 2 or 4 |
| `sf32`, `sf64` | `value, address →` | 4 or 8 |
| `sxi1`, `sxi8`, `sxi16` | `int → int` | Gives a number of 1, 8 or 16 bits its sign |

The lowest byte is first. An address outside is error 1506. As long as no `ByteArray` was given there are 1,024
bytes to use.

```avm2
  pushbyte -2
  pushbyte 0
  si8
  findpropstrict QName(PackageNamespace(""), "trace")
  pushbyte 0
  li8
  pushbyte 0
  li8
  sxi8
  callpropvoid QName(PackageNamespace(""), "trace"), 2
```

```text?output
254 -2
```
