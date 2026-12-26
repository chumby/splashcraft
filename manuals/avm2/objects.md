# Objects and Members

## Members

| Instruction | Stack | Does |
|---|---|---|
| `getproperty name` | `object, [ns, name] → value` | `object.name`, `object[name]` |
| `setproperty name` | `object, [ns, name], value →` | `object.name = value` |
| `initproperty name` | `object, [ns, name], value →` | The same, but may also set a `const`: only in the constructor or where the constant is made |
| `deleteproperty name` | `object, [ns, name] → boolean` | `delete object.name` |
| `getsuper name`, `setsuper name` | as `getproperty`, `setproperty` | `super.name` |
| `in` | `name, object → boolean` | `name in object` |

Reading a member that isn't there gives `undefined` with a dynamic object, and error 1069 with a sealed one.
With `null` it is error 1009, with `undefined` 1010.

```avm2
  pushnull
  getproperty QName(PackageNamespace(""), "x")
  pop
```

```text?output
TypeError: Error #1009: Cannot access a property or method of a null object reference.
	at global$init()
```

## Slots

Variables that are traits can have a number, their slot, and then need no name. Slots are counted from 1.

| Instruction | Stack |
|---|---|
| `getslot 1` | `object → value` |
| `setslot 1` | `object, value →` |
| `getglobalslot 1` | `→ value` A slot of the global object |
| `setglobalslot 1` | `value →` |

Compilers use them for the variables of a function that needs [an object for them](functions.md#activation), and
of `catch`. For members of a class they use names, as another version of the class could have other slots.

## Making objects and arrays

| Instruction | Stack | Does |
|---|---|---|
| `newobject 2` | `name, value, name, value → object` | `{a: 1, b: 2}`; the number says how many pairs |
| `newarray 3` | `a, b, c → array` | `[a, b, c]` |
| `construct 1` | `class, arguments → object` | `new` with a value |
| `constructprop name, 1` | `object, [ns, name], arguments → object` | `new Name()`: the object has the class as a member |
| `applytype 1` | `class, types → class` | `Vector.<int>` |

```avm2
  findpropstrict QName(PackageNamespace(""), "Array")
  pushbyte 1
  pushbyte 2
  constructprop QName(PackageNamespace(""), "Array"), 2
  setlocal1
  getlex QName(PackageNamespace("__AS3__.vec"), "Vector")
  getlex QName(PackageNamespace(""), "int")
  applytype 1
  pushbyte 3
  construct 1
  setlocal2
  findpropstrict QName(PackageNamespace(""), "trace")
  getlocal1
  getlocal2
  callpropvoid QName(PackageNamespace(""), "trace"), 2
```

```text?output
1,2 0,0,0
```

## All members

| Instruction | Stack | Does |
|---|---|---|
| `hasnext2 1, 2` | `→ boolean` | Register 1 has the object, register 2 a position, 0 at first. Goes on to the next member, changes both registers, and says whether there was one |
| `nextname` | `object, position → name` | `for..in` |
| `nextvalue` | `object, position → value` | `for each..in` |
| `hasnext` | `object, position → position` | The older way: the next position, or 0 |

```avm2
  pushbyte 10
  pushbyte 20
  newarray 2
  setlocal1
  pushbyte 0
  setlocal2
  jump L2
L1:
  label
  findpropstrict QName(PackageNamespace(""), "trace")
  getlocal1
  getlocal2
  nextname
  getlocal1
  getlocal2
  nextvalue
  callpropvoid QName(PackageNamespace(""), "trace"), 2
L2:
  hasnext2 1, 2
  iftrue L1
```

```text?output
0 10
1 20
```

`hasnext2` changes the object too, because it goes on with the prototype when the object itself has no more.

## XML

| Instruction | Stack | Does |
|---|---|---|
| `getdescendants name` | `object, [ns, name] → list` | `xml..name` |
| `checkfilter` | `object → object` | Before `xml.(...)`: error 1123 if it isn't XML |
| `esc_xelem` | `value → text` | Makes a value ready to stand in an element, as `{...}` in XML |
| `esc_xattr` | `value → text` | The same for an attribute |
| `dxns "http://..."` | | `default xml namespace = ...` |
| `dxnslate` | `namespace →` | The same with a value |

An XML literal has no instruction of its own: the compiler makes a text of it and calls `new XML()`.

```avm2
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "a < \"b\""
  esc_xelem
  pushstring "a < \"b\""
  esc_xattr
  callpropvoid QName(PackageNamespace(""), "trace"), 2
```

```text?output
a &lt; "b" a &lt; &quot;b&quot;
```
