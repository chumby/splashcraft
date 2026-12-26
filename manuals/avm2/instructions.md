# All Instructions

By code. "With" is what follows the instruction in a listing. The stack is written as in
[The Machine](stack.md): what is taken, an arrow, what is left. `...` are arguments, and `[ns, name]` what a
[name](names.md#kinds-of-names) needs from the stack.

| Code | Instruction | With | Stack | Does |
|---|---|---|---|---|
| 0x01 | `bkpt` |  |  | For a debugger |
| 0x02 | `nop` |  |  | Nothing |
| 0x03 | `throw` |  | `value →` | `throw` |
| 0x04 | `getsuper` | name | `object, [ns, name] → value` | `super.name` |
| 0x05 | `setsuper` | name | `object, [ns, name], value →` | `super.name = value` |
| 0x06 | `dxns` | text |  | `default xml namespace` |
| 0x07 | `dxnslate` |  | `namespace →` | The same with a value |
| 0x08 | `kill` | register |  | Empties a register |
| 0x09 | `label` |  |  | Where a jump back goes to |
| 0x0C | `ifnlt` | place | `a, b →` | Jumps if not `a < b` |
| 0x0D | `ifnle` | place | `a, b →` | Jumps if not `a <= b` |
| 0x0E | `ifngt` | place | `a, b →` | Jumps if not `a > b` |
| 0x0F | `ifnge` | place | `a, b →` | Jumps if not `a >= b` |
| 0x10 | `jump` | place |  | Jumps |
| 0x11 | `iftrue` | place | `a →` | Jumps if `a` |
| 0x12 | `iffalse` | place | `a →` | Jumps if `!a` |
| 0x13 | `ifeq` | place | `a, b →` | Jumps if `a == b` |
| 0x14 | `ifne` | place | `a, b →` | Jumps if `a != b` |
| 0x15 | `iflt` | place | `a, b →` | Jumps if `a < b` |
| 0x16 | `ifle` | place | `a, b →` | Jumps if `a <= b` |
| 0x17 | `ifgt` | place | `a, b →` | Jumps if `a > b` |
| 0x18 | `ifge` | place | `a, b →` | Jumps if `a >= b` |
| 0x19 | `ifstricteq` | place | `a, b →` | Jumps if `a === b` |
| 0x1A | `ifstrictne` | place | `a, b →` | Jumps if `a !== b` |
| 0x1B | `lookupswitch` | place, places | `index →` | Jumps to one of many places |
| 0x1C | `pushwith` |  | `object →` | `with` |
| 0x1D | `popscope` |  |  | Takes a scope off |
| 0x1E | `nextname` |  | `object, position → name` | `for..in` |
| 0x1F | `hasnext` |  | `object, position → position` | `for..in`, older |
| 0x20 | `pushnull` |  | `→ null` |  |
| 0x21 | `pushundefined` |  | `→ undefined` |  |
| 0x22 | `pushuninitialized` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x23 | `nextvalue` |  | `object, position → value` | `for each..in` |
| 0x24 | `pushbyte` | number | `→ int` | From -128 to 127 |
| 0x25 | `pushshort` | number | `→ int` | 16 bits |
| 0x26 | `pushtrue` |  | `→ true` |  |
| 0x27 | `pushfalse` |  | `→ false` |  |
| 0x28 | `pushnan` |  | `→ NaN` |  |
| 0x29 | `pop` |  | `a →` |  |
| 0x2A | `dup` |  | `a → a, a` |  |
| 0x2B | `swap` |  | `a, b → b, a` |  |
| 0x2C | `pushstring` | text | `→ text` |  |
| 0x2D | `pushint` | number | `→ int` |  |
| 0x2E | `pushuint` | number | `→ uint` |  |
| 0x2F | `pushdouble` | number | `→ Number` |  |
| 0x30 | `pushscope` |  | `object →` | Adds a scope |
| 0x31 | `pushnamespace` | namespace | `→ namespace` |  |
| 0x32 | `hasnext2` | register, register | `→ boolean` | `for..in` |
| 0x33 | `pushdecimal` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x34 | `pushdnan` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x35 | `li8` |  | `address → int` | Memory, 1 byte |
| 0x36 | `li16` |  | `address → int` | Memory, 2 bytes |
| 0x37 | `li32` |  | `address → int` | Memory, 4 bytes |
| 0x38 | `lf32` |  | `address → Number` | Memory, 4 bytes |
| 0x39 | `lf64` |  | `address → Number` | Memory, 8 bytes |
| 0x3A | `si8` |  | `value, address →` | Memory, 1 byte |
| 0x3B | `si16` |  | `value, address →` | Memory, 2 bytes |
| 0x3C | `si32` |  | `value, address →` | Memory, 4 bytes |
| 0x3D | `sf32` |  | `value, address →` | Memory, 4 bytes |
| 0x3E | `sf64` |  | `value, address →` | Memory, 8 bytes |
| 0x40 | `newfunction` | method | `→ function` | `function() { }` |
| 0x41 | `call` | count | `function, this, ... → value` | Calls a value |
| 0x42 | `construct` | count | `class, ... → object` | `new` with a value |
| 0x43 | `callmethod` | number, count | `object, ... → value` | Refused with error 1051 |
| 0x44 | `callstatic` | method, count | `this, ... → value` | Calls a method by number |
| 0x45 | `callsuper` | name, count | `object, [ns, name], ... → value` | `super.name()` |
| 0x46 | `callproperty` | name, count | `object, [ns, name], ... → value` | `object.name()` |
| 0x47 | `returnvoid` |  |  | `return` |
| 0x48 | `returnvalue` |  | `value →` | `return value` |
| 0x49 | `constructsuper` | count | `object, ... →` | `super()` |
| 0x4A | `constructprop` | name, count | `object, [ns, name], ... → object` | `new Name()` |
| 0x4C | `callproplex` | name, count | `object, [ns, name], ... → value` | `name()` without `this` |
| 0x4E | `callsupervoid` | name, count | `object, [ns, name], ... →` | `super.name()` |
| 0x4F | `callpropvoid` | name, count | `object, [ns, name], ... →` | `object.name()` |
| 0x50 | `sxi1` |  | `int → int` | Sign from bit 0 |
| 0x51 | `sxi8` |  | `int → int` | Sign from bit 7 |
| 0x52 | `sxi16` |  | `int → int` | Sign from bit 15 |
| 0x53 | `applytype` | count | `class, ... → class` | `Vector.<int>` |
| 0x55 | `newobject` | pairs | `name, value, ... → object` | `{...}` |
| 0x56 | `newarray` | count | `... → array` | `[...]` |
| 0x57 | `newactivation` |  | `→ object` | Object for variables |
| 0x58 | `newclass` | class | `superclass → class` | Makes a class |
| 0x59 | `getdescendants` | name | `object, [ns, name] → list` | `xml..name` |
| 0x5A | `newcatch` | number | `→ object` | Object for `catch` |
| 0x5B | `deldescendants` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x5D | `findpropstrict` | name | `[ns, name] → object` | Who has the name, or an error |
| 0x5E | `findproperty` | name | `[ns, name] → object` | Who has the name, or the global object |
| 0x5F | `finddef` | name | `→ object` | Which script has the name |
| 0x60 | `getlex` | name | `→ value` | The value of a name |
| 0x61 | `setproperty` | name | `object, [ns, name], value →` | `object.name = value` |
| 0x62 | `getlocal` | register | `→ value` | Reads a register |
| 0x63 | `setlocal` | register | `value →` | Sets a register |
| 0x64 | `getglobalscope` |  | `→ object` | The global object |
| 0x65 | `getscopeobject` | number | `→ object` | A scope of this function |
| 0x66 | `getproperty` | name | `object, [ns, name] → value` | `object.name` |
| 0x68 | `initproperty` | name | `object, [ns, name], value →` | Also sets a `const` |
| 0x6A | `deleteproperty` | name | `object, [ns, name] → boolean` | `delete` |
| 0x6C | `getslot` | slot | `object → value` | Reads a slot |
| 0x6D | `setslot` | slot | `object, value →` | Sets a slot |
| 0x6E | `getglobalslot` | slot | `→ value` | Reads a slot of the global object |
| 0x6F | `setglobalslot` | slot | `value →` | Sets one |
| 0x70 | `convert_s` |  | `a → String` | `String(a)` |
| 0x71 | `esc_xelem` |  | `a → text` | For the inside of an element |
| 0x72 | `esc_xattr` |  | `a → text` | For an attribute |
| 0x73 | `convert_i` |  | `a → int` | `int(a)` |
| 0x74 | `convert_u` |  | `a → uint` | `uint(a)` |
| 0x75 | `convert_d` |  | `a → Number` | `Number(a)` |
| 0x76 | `convert_b` |  | `a → Boolean` | `Boolean(a)` |
| 0x77 | `convert_o` |  | `a → a` | Error for `null` and `undefined` |
| 0x78 | `checkfilter` |  | `a → a` | Error if it isn't XML |
| 0x79 | `convert_m` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x7A | `convert_m_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x80 | `coerce` | name | `a → a` | To a class, or an error |
| 0x81 | `coerce_b` |  | `a → Boolean` |  |
| 0x82 | `coerce_a` |  | `a → a` | To `*` |
| 0x83 | `coerce_i` |  | `a → int` |  |
| 0x84 | `coerce_d` |  | `a → Number` |  |
| 0x85 | `coerce_s` |  | `a → String` | Leaves `null` |
| 0x86 | `astype` | name | `a → a or null` | `as` |
| 0x87 | `astypelate` |  | `a, class → a or null` | `as` |
| 0x88 | `coerce_u` |  | `a → uint` |  |
| 0x89 | `coerce_o` |  | `a → a` | `undefined` becomes `null` |
| 0x8F | `negate_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x90 | `negate` |  | `a → Number` | `-a` |
| 0x91 | `increment` |  | `a → Number` | `a + 1` |
| 0x92 | `inclocal` | register |  | Register + 1 |
| 0x93 | `decrement` |  | `a → Number` | `a - 1` |
| 0x94 | `declocal` | register |  | Register - 1 |
| 0x95 | `typeof` |  | `a → text` | `typeof` |
| 0x96 | `not` |  | `a → boolean` | `!a` |
| 0x97 | `bitnot` |  | `a → int` | `~a` |
| 0x9C | `increment_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x9D | `inclocal_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x9E | `decrement_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0x9F | `declocal_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0xA0 | `add` |  | `a, b → a + b` | Numbers, texts, XML |
| 0xA1 | `subtract` |  | `a, b → Number` | `-` |
| 0xA2 | `multiply` |  | `a, b → Number` | `*` |
| 0xA3 | `divide` |  | `a, b → Number` | `/` |
| 0xA4 | `modulo` |  | `a, b → Number` | `%` |
| 0xA5 | `lshift` |  | `a, b → int` | `<<` |
| 0xA6 | `rshift` |  | `a, b → int` | `>>` |
| 0xA7 | `urshift` |  | `a, b → uint` | `>>>` |
| 0xA8 | `bitand` |  | `a, b → int` | `&` |
| 0xA9 | `bitor` |  | `a, b → int` | or, bit by bit |
| 0xAA | `bitxor` |  | `a, b → int` | `^` |
| 0xAB | `equals` |  | `a, b → boolean` | `==` |
| 0xAC | `strictequals` |  | `a, b → boolean` | `===` |
| 0xAD | `lessthan` |  | `a, b → boolean` | `<` |
| 0xAE | `lessequals` |  | `a, b → boolean` | `<=` |
| 0xAF | `greaterthan` |  | `a, b → boolean` | `>` |
| 0xB0 | `greaterequals` |  | `a, b → boolean` | `>=` |
| 0xB1 | `instanceof` |  | `a, class → boolean` | `instanceof` |
| 0xB2 | `istype` | name | `a → boolean` | `is` |
| 0xB3 | `istypelate` |  | `a, class → boolean` | `is` |
| 0xB4 | `in` |  | `name, object → boolean` | `in` |
| 0xB5 | `add_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0xB6 | `subtract_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0xB7 | `multiply_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0xB8 | `divide_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0xB9 | `modulo_p` |  |  | [Refused](stack.md#instructions-that-dont-run) |
| 0xC0 | `increment_i` |  | `a → int` | `a + 1` |
| 0xC1 | `decrement_i` |  | `a → int` | `a - 1` |
| 0xC2 | `inclocal_i` | register |  | Register + 1 |
| 0xC3 | `declocal_i` | register |  | Register - 1 |
| 0xC4 | `negate_i` |  | `a → int` | `-a` |
| 0xC5 | `add_i` |  | `a, b → int` | `+` |
| 0xC6 | `subtract_i` |  | `a, b → int` | `-` |
| 0xC7 | `multiply_i` |  | `a, b → int` | `*` |
| 0xD0 | `getlocal0` |  | `→ value` | `this` |
| 0xD1 | `getlocal1` |  | `→ value` |  |
| 0xD2 | `getlocal2` |  | `→ value` |  |
| 0xD3 | `getlocal3` |  | `→ value` |  |
| 0xD4 | `setlocal0` |  | `value →` |  |
| 0xD5 | `setlocal1` |  | `value →` |  |
| 0xD6 | `setlocal2` |  | `value →` |  |
| 0xD7 | `setlocal3` |  | `value →` |  |
| 0xEF | `debug` | kind=, name=, reg=, extra= |  | The name of a register |
| 0xF0 | `debugline` | line |  | Which line this is |
| 0xF1 | `debugfile` | text |  | Which file this is |
| 0xF2 | `bkptline` | line |  | For a debugger |
| 0xF3 | `timestamp` |  |  | Nothing |

Codes that are missing here are refused by the player with error 1011.
