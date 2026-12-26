# Functions

## Calls

The number is how many arguments there are.

| Instruction | Stack | Does |
|---|---|---|
| `callproperty name, 2` | `object, [ns, name], a, b → result` | `object.name(a, b)` |
| `callpropvoid name, 2` | `object, [ns, name], a, b →` | The same without a result |
| `callproplex name, 2` | as `callproperty` | The same, but the function gets `null` for `this` |
| `callsuper name, 2` | `object, [ns, name], a, b → result` | `super.name(a, b)` |
| `callsupervoid name, 2` | `object, [ns, name], a, b →` | The same without a result |
| `call 2` | `function, this, a, b → result` | Calls a value |
| `callstatic m3, 2` | `this, a, b → result` | Calls a method by its number |
| `callmethod 3, 2` | `object, a, b → result` | Calls a method by its place in the class. The player refuses it with error 1051 |
| `returnvalue` | `value →` | `return value` |
| `returnvoid` | | Ends the function. The result is `undefined` |

Every function ends with one of the last two, or with `throw` or `jump`.

## Parameters

They are in the registers from 1 on, already in the types the method gives. After them come `...rest` or
`arguments`, if the flags say `needRest` or `needArguments`, and then the function's own variables.

```avm2
.abc minor=16 major=46 flags=0
.method m0 returns=* flags=0
.method m1 params=(QName(PackageNamespace(""), "int"), QName(PackageNamespace(""), "int")) returns=QName(PackageNamespace(""), "int") flags=hasOptional optional=(Integer(10))
.script s0 init=m0
  trait method QName(PackageNamespace(""), "area") disp=0 m1
.end
.body m0 maxstack=4 locals=1 initscope=0 maxscope=1
  getlocal0
  pushscope
  findpropstrict QName(PackageNamespace(""), "trace")
  findpropstrict QName(PackageNamespace(""), "area")
  pushbyte 4
  pushbyte 3
  callproperty QName(PackageNamespace(""), "area"), 2
  findpropstrict QName(PackageNamespace(""), "area")
  pushbyte 4
  callproperty QName(PackageNamespace(""), "area"), 1
  callpropvoid QName(PackageNamespace(""), "trace"), 2
  returnvoid
.end
.body m1 maxstack=2 locals=3 initscope=0 maxscope=1
  getlocal1
  getlocal2
  multiply_i
  returnvalue
.end
.endabc
```

```text?output
12 40
```

Too many or too few arguments are error 1063.

## Functions as values

`newfunction m1` makes a function: `→ function`. It keeps the scope stack as it is at that moment, and later finds
names there.

A method that is read as a member, `object.method`, gives a function that keeps its object.

## Activation

Registers end with the function. If another function inside uses the variables, they have to be in an object
instead: the method has the flag `needActivation`, its body has a trait for each variable, and `newactivation`
makes the object, `→ object`.

```avm2
.abc minor=16 major=46 flags=0
.method m0 returns=* flags=0
.method m1 returns=* flags=needActivation
.method m2 returns=* flags=0
.script s0 init=m0
  trait method QName(PackageNamespace(""), "counter") disp=0 m1
.end
.body m0 maxstack=3 locals=2 initscope=0 maxscope=1
  getlocal0
  pushscope
  findpropstrict QName(PackageNamespace(""), "counter")
  callproperty QName(PackageNamespace(""), "counter"), 0
  setlocal1
  getlocal1
  pushnull
  call 0
  pop
  findpropstrict QName(PackageNamespace(""), "trace")
  getlocal1
  pushnull
  call 0
  callpropvoid QName(PackageNamespace(""), "trace"), 1
  returnvoid
.end
; function counter() { var n:int = 0; return function() { return ++n; }; }
.body m1 maxstack=2 locals=1 initscope=0 maxscope=2
  getlocal0
  pushscope
  newactivation
  pushscope
  getscopeobject 1
  pushbyte 0
  setslot 1
  newfunction m2
  returnvalue
  trait slot QName(PackageNamespace(""), "n") id=1 type=QName(PackageNamespace(""), "int")
.end
.body m2 maxstack=3 locals=2 initscope=2 maxscope=2
  getlex QName(PackageNamespace(""), "n")
  increment_i
  setlocal1
  findpropstrict QName(PackageNamespace(""), "n")
  getlocal1
  setproperty QName(PackageNamespace(""), "n")
  getlocal1
  returnvalue
.end
.endabc
```

```text?output
2
```

So a function with another function in it is slower in all it does with its variables. In a loop that has to be
fast, better call a method.
