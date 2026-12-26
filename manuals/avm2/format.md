# Code in a Movie

## Where it is

| Tag | Has | In a listing |
|---|---|---|
| `DoABC` (82) | A block of bytecode with a name | `.abc` ... `.endabc` |
| `SymbolClass` (76) | Which class belongs to which item of the library. Number 0 is the document class | `.symbol id=0 class="Main"` |
| `FileAttributes` (69) | A flag that says the movie is for AVM2 | `.swf attributes=0x08` |

AVM2 is there from SWF 9 on. A movie can have several blocks, for example one for each class. A flag of the
tag, 1, says that a block isn't run when it is loaded, but when one of its classes is first needed. Compilers set
it.

## A block

Everything is numbered, and refers to other parts by their numbers. The parts are in this order:

| Part | Has |
|---|---|
| Version | Two numbers of 2 bytes: 16 and 46 |
| Constant pool | All numbers, texts and names that are used |
| Methods | For each function its parameters, its result, and flags. Not its code |
| Metadata | What stood in `[...]` before a declaration, if the compiler keeps it |
| Classes | First what their objects have, for all of them, then the static part of each |
| Scripts | What a source file defines, and the function that sets it up |
| Bodies | The code of the methods |

The last script is the one that runs first.

## Numbers

| Name | Bytes | Is |
|---|---|---|
| u8 | 1 | A byte |
| u16 | 2 | Only in the version. The lowest byte comes first |
| s24 | 3 | A distance to jump, with sign. The lowest byte comes first |
| u30 | 1 to 5 | Nearly everything else |
| d64 | 8 | A `Number`. The lowest byte comes first |

A u30 has 7 bits in each byte, the lowest first. Bit 0x80 says that another byte follows:

```text
05            5
7F            127
80 01         128
F0 A2 04      70000
```

## The constant pool

These lists, one after the other: `int`, `uint`, `Number`, texts, namespaces, sets of namespaces, names. Before each
is a u30, its length plus 1, or 0 if it is empty: number 0 isn't stored and stands for "nothing", or for
"any" with names. So the first entry is number 1.

| Entry | Bytes |
|---|---|
| Text | The length (u30), then UTF-8 |
| Namespace | The kind (u8), its text (u30) |
| Set of namespaces | How many (u30), their numbers |
| Name | The kind (u8), and then as in the table below |

| Kind of namespace | Code |
|---|---|
| `PrivateNamespace` | 0x05 |
| `Namespace` | 0x08 |
| `PackageNamespace` | 0x16 |
| `PackageInternalNs` | 0x17 |
| `ProtectedNamespace` | 0x18 |
| `ExplicitNamespace` | 0x19 |
| `StaticProtectedNs` | 0x1A |

| Kind of name | Code | With `@` | Then |
|---|---|---|---|
| `QName` | 0x07 | 0x0D | Namespace, text |
| `RTQName` | 0x0F | 0x10 | Text |
| `RTQNameL` | 0x11 | 0x12 | Nothing |
| `Multiname` | 0x09 | 0x0E | Text, set of namespaces |
| `MultinameL` | 0x1B | 0x1C | Set of namespaces |
| `TypeName` | 0x1D | | Name, how many types, their names |

What they mean is in [Names](names.md).

## Methods and bodies

A method has: how many parameters, the type of the result, the types of the parameters, a name (often none), and
flags (u8). With `hasOptional` the default values follow.

| Flag | Bit | Says |
|---|---|---|
| `needArguments` | 0x01 | The function uses `arguments` |
| `needActivation` | 0x02 | It needs an [object for its variables](functions.md#activation) |
| `needRest` | 0x04 | It has a `...rest` parameter |
| `hasOptional` | 0x08 | Some parameters have default values |
| `ignoreRest` | 0x10 | Not used |
| `native` | 0x20 | Its code is in the player |
| `setDxns` | 0x40 | It has `dxns` or `dxnslate` |
| `hasParamNames` | 0x80 | The names of the parameters are there |

A body has: the number of its method, four sizes, the length of the code and the code, exceptions, traits.

| Size | Is |
|---|---|
| `maxstack` | The most values on the stack at one time |
| `locals` | How many registers it uses, with `this` and the parameters |
| `initscope` | How deep the scope stack is around it |
| `maxscope` | The deepest it gets, counted in the same way |

## Traits

A *trait* is a member that is known beforehand: of a class, of a script, or of an object for variables.

| Trait | Code | Has |
|---|---|---|
| `slot` | 0 | A variable: a slot number, a type, a value |
| `method` | 1 | A method |
| `getter` | 2 | A method |
| `setter` | 3 | A method |
| `class` | 4 | A slot number and a class |
| `function` | 5 | A slot number and a method |
| `const` | 6 | As `slot` |

Bits above the code say `final` (0x10), `override` (0x20), and that metadata follows (0x40).

## Instructions

An instruction is one byte for the code, and then what belongs to it, mostly one u30 or two. Nothing says how
long an instruction is, so a program has to know all of them to read on.

```text
D0            getlocal0
30            pushscope
5D 04         findpropstrict, name 4
2C 07         pushstring, text 7
4F 04 01      callpropvoid, name 4, 1 argument
47            returnvoid
```

| What follows | Instructions |
|---|---|
| One byte | `pushbyte` (with sign), `getscopeobject` |
| s24, from the end of the instruction | `jump` and all that begin with `if` |
| s24, how many cases less 1 (u30), an s24 for each case; from its start | `lookupswitch` |
| u8, u30, u8, u30 | `debug` |
