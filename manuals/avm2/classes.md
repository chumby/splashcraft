# Classes and Scripts

## A class

`.class` says what a class has; code makes it when the movie runs.

| Written | Is |
|---|---|
| `name=`, `super=` | Its name and that of the class it extends |
| `flags=` | `sealed` (not dynamic), `final`, `interface`, `protectedNs` (`protectedns=` follows), `nonNullable` |
| `interfaces=(...)` | What it implements |
| `iinit=m1` | The constructor |
| `cinit=m0` | What runs once, when the class is made: static variables, and code that stands in the class |
| `trait ...` | A member of its objects |
| `static trait ...` | A member of the class |

A trait has a name, then `id=` and `type=` and `value=` for variables, or `disp=` and a method. `id=0` and `disp=0`
leave the number to the player. `final` and `override` come last.

A constructor has to call `constructsuper`, with the number of arguments: `object, arguments →`. Values that
variables have in the source and that aren't constants are set before that.

## Making the class

`newclass c0` takes the class it extends and leaves the new one: `superclass → class`. Its static part runs at once.
The methods keep the scope stack of this moment, so before it the compiler puts all the classes above it there, one
by one; that is how inherited static members are found without the name of their class.

```avm2
.abc minor=16 major=46 flags=0
.method m0 returns=* flags=0
.method m1 params=(QName(PackageNamespace(""), "String")) returns=* flags=0
.method m2 returns=QName(PackageNamespace(""), "String") flags=0
.method m3 returns=* flags=0
.class c0 name=QName(PackageNamespace(""), "Dog") super=QName(PackageNamespace(""), "Object") flags=sealed iinit=m1 cinit=m0
  trait slot QName(PrivateNamespace("Dog"), "name") id=0 type=QName(PackageNamespace(""), "String")
  trait method QName(PackageNamespace(""), "speak") disp=0 m2
  static trait const QName(PackageNamespace(""), "LEGS") id=0 type=QName(PackageNamespace(""), "int") value=Integer(4)
.end
.script s0 init=m3
  trait class QName(PackageNamespace(""), "Dog") id=1 c0
.end
; the static part
.body m0 maxstack=1 locals=1 initscope=2 maxscope=3
  returnvoid
.end
; the constructor
.body m1 maxstack=2 locals=2 initscope=3 maxscope=4
  getlocal0
  pushscope
  getlocal0
  constructsuper 0
  getlocal0
  getlocal1
  initproperty QName(PrivateNamespace("Dog"), "name")
  returnvoid
.end
; speak()
.body m2 maxstack=2 locals=1 initscope=3 maxscope=4
  getlocal0
  getproperty QName(PrivateNamespace("Dog"), "name")
  pushstring " barks"
  add
  returnvalue
.end
; the script
.body m3 maxstack=4 locals=1 initscope=0 maxscope=2
  getlocal0
  pushscope
  getscopeobject 0
  getlex QName(PackageNamespace(""), "Object")
  pushscope
  getlex QName(PackageNamespace(""), "Object")
  newclass c0
  popscope
  initproperty QName(PackageNamespace(""), "Dog")

  findpropstrict QName(PackageNamespace(""), "trace")
  findpropstrict QName(PackageNamespace(""), "Dog")
  pushstring "Rex"
  constructprop QName(PackageNamespace(""), "Dog"), 1
  callproperty QName(PackageNamespace(""), "speak"), 0
  getlex QName(PackageNamespace(""), "Dog")
  getproperty QName(PackageNamespace(""), "LEGS")
  callpropvoid QName(PackageNamespace(""), "trace"), 2
  returnvoid
.end
.endabc
```

```text?output
Rex barks 4
```

An interface is a class with the flag `interface`, methods without bodies, and `*` as `super`; `pushnull` stands before its
`newclass`.

## Scripts

A script is what one source file defines. Its traits are its classes, functions and variables; they are members
of the script's *global object*, which is `this` in its function. That function makes the classes.

It runs when one of the script's names is needed for the first time, not when the movie starts. Only the last script of
a block that isn't marked to wait runs at once. This is why a class that nobody uses never runs its static part.

## The document class

`SymbolClass` gives library items their classes. When a clip is put on the stage, the player makes an object of
its class; number 0 is the movie itself. Scripts on frames are methods of these classes named `frame1`,
`frame2` and so on. The constructor hands them over by `addFrameScript`, which counts frames from 0.
