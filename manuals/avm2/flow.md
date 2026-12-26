# Jumps and Errors

## Jumps

| Instruction | Stack | Jumps |
|---|---|---|
| `jump L1` | | Always |
| `iftrue L1`, `iffalse L1` | `a →` | If `a` is true, or false |
| `ifeq L1`, `ifne L1` | `a, b →` | If `a == b`, if not |
| `ifstricteq L1`, `ifstrictne L1` | `a, b →` | If `a === b`, if not |
| `iflt L1`, `ifle L1` | `a, b →` | If `a < b`, if `a <= b` |
| `ifgt L1`, `ifge L1` | `a, b →` | If `a > b`, if `a >= b` |
| `ifnlt L1`, `ifnle L1` | `a, b →` | If *not* `a < b`, if *not* `a <= b` |
| `ifngt L1`, `ifnge L1` | `a, b →` | If *not* `a > b`, if *not* `a >= b` |
| `label` | | Does nothing. Has to stand where a jump goes *back* to |

`ifnlt` is not the same as `ifge`: with `NaN` no comparison is true, so `ifge` doesn't jump and `ifnlt` does.

```avm2
  pushnan
  pushbyte 1
  ifge L1
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "not greater or equal"
  callpropvoid QName(PackageNamespace(""), "trace"), 1
L1:
  pushnan
  pushbyte 1
  ifnlt L2
  returnvoid
L2:
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "not less"
  callpropvoid QName(PackageNamespace(""), "trace"), 1
```

```text?output
not greater or equal
not less
```

## Conditions

`if` jumps over what isn't to be done. For `a && b` the first value is there twice, once to jump and once as the
result:

```avm2?part
  getlocal1
  dup
  iffalse L1
  pop
  getlocal2
L1:
```

For `a || b` it is `iftrue`.

## Loops

The compiler puts the test at the end and first jumps there, so each time round has only one jump. This is
`for (var i:int = 0; i < 3; i++) trace(i);`:

```avm2
  pushbyte 0
  setlocal1
  jump L2
L1:
  label
  findpropstrict QName(PackageNamespace(""), "trace")
  getlocal1
  callpropvoid QName(PackageNamespace(""), "trace"), 1
  inclocal_i 1
L2:
  getlocal1
  pushbyte 3
  iflt L1
```

```text?output
0
1
2
```

`for..in` is in [Objects and Members](objects.md#all-members).

## Choosing one of many

`lookupswitch other, [L0, L1, L2]` takes an `int` and goes to the place with that number, counted from 0, or
to the first one named if there is none:

```avm2
  pushbyte 1
  lookupswitch L9, [L0, L1]
L0:
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "zero"
  callpropvoid QName(PackageNamespace(""), "trace"), 1
  jump L9
L1:
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "one"
  callpropvoid QName(PackageNamespace(""), "trace"), 1
L9:
```

```text?output
one
```

For a `switch` the compiler first compares with each case by `ifstrictne`, which gives its number, and
uses `lookupswitch` with that. A `switch` is therefore no faster than a row of `if`.

## Errors

`throw` takes a value and ends all that runs, up to a place that catches it. Such places aren't
instructions, but a list after the code of a body:

| In a listing | Is |
|---|---|
| `from=L1 to=L2` | The part that is watched |
| `target=L3` | Where it goes on |
| `type=` | The class of the errors that are caught, or `*` for all |
| `name=` | The name of the variable in `catch`, or `*` |

At the target the stack has only the error, and the scope stack is empty. So the code there first puts back the
scopes, and then makes an object for the variable by `newcatch`, with the number of the entry in the list, from 0.
The error goes into its slot 1.

```avm2
L1:
  pushstring "broken"
  throw
L2:
  returnvoid
L3:
  getlocal0
  pushscope
  newcatch 0
  dup
  pushscope
  swap
  setslot 1
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "caught "
  getlex QName(PackageNamespace(""), "e")
  add
  callpropvoid QName(PackageNamespace(""), "trace"), 1
  popscope
  exception from=L1 to=L2 target=L3 type=* name=QName(PackageNamespace(""), "e")
```

```text?output
caught broken
```

The first entry that fits is used. There is nothing for `finally`: the compiler adds an entry for all errors that
throws the error again after the block, and uses `lookupswitch` to go back to where each way came from.
