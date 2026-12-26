# Listings

SplashCraft writes bytecode as text and turns the text back into bytecode. Such a file ends in `.avm2`.
*Compile to Assembly* and the other commands are the same as for
[AVM1](../avm1/notation.md); which machine it is for is seen from the code.

```avm2
.swf version=11 frames=1 rate=12 width=200 height=100
.abc minor=16 major=46 flags=0
.method m0 returns=* flags=0
.script s0 init=m0
.end
.body m0 maxstack=2 locals=1 initscope=0 maxscope=1
  getlocal0
  pushscope
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "hello"
  callpropvoid QName(PackageNamespace(""), "trace"), 1
  returnvoid
.end
.endabc
```

```text?output
hello
```

`flags=0` has the block run as soon as it is loaded, without a class.

Examples in this manual that have no `.abc` stand between `pushscope` and `returnvoid` in a block like this one,
with room for 10 values, registers and scopes.

## The parts

| Written | Is |
|---|---|
| `.swf`, `.movie` | A new movie, or the one the code is put into |
| `.abc minor=16 major=46 name="" flags=1` ... `.endabc` | A block |
| `.pool` ... `.endpool` | The constant pool, if it has to stay in its order |
| `.method m1 params=(...) returns=... flags=...` | A method; `optional=(...)` has default values, `names=(...)` the names of the parameters |
| `.metadata md0 "Embed" ("source"="a.png")` | Metadata |
| `.class c0 name=... super=... flags=... iinit=m1 cinit=m0` ... `.end` | A class with its traits, see [Classes](classes.md) |
| `.script s0 init=m2` ... `.end` | A script with its traits |
| `.body m1 maxstack=2 locals=1 initscope=0 maxscope=1` ... `.end` | The code of a method |
| `.symbol id=0 class="Main"` | An entry of `SymbolClass` |
| `L1:` | A label for jumps |
| `exception from=L1 to=L2 target=L3 type=... name=...` | In a body: [what catches an error](flow.md#errors) |
| `code hex(...)` | Code that can't be read, as bytes |

## Values

Constants are written where they are used; the assembler makes the pool. `*` is "any" or "nothing".

| Written | Is |
|---|---|
| `"text"` | A text |
| `null` | In a namespace: no text |
| `QName(PackageNamespace("flash.display"), "Sprite")` | A [name](names.md) |
| `Integer(2)`, `UInteger(2)`, `Double(1.5)`, `Utf8("a")`, `True`, `False`, `Null` | The value of a variable or of a parameter |
| `PrivateNamespace("a")#2` | The second of two entries that look alike but aren't the same |

The names of instructions can be in any case.
