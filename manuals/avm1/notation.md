# Listings

SplashCraft writes bytecode as text and turns the text back into bytecode: a *listing*, a file whose
name ends in `.avm1`.

| How | |
|---|---|
| *Compile to Assembly* | In the Actions panel and the Scripts panel: the bytecode of the script there |
| *Open* in the Scripts panel | On a `.swf`: all its scripts |
| *Test Assembly* | Plays the listing in front |
| *Save SWF...* | Makes a movie of it |
| `splashcraft-cli disasm`, `splashcraft-cli asm` | The same on the command line |
| `fl.disassembleSWF()`, `fl.assemble()` | From [JSFL](../jsfl/additions.md#movies-and-their-code) |

```avm1
.swf version=8 frames=2 rate=12 width=200 height=100
.doaction frame=1
  Push "one"        ; a comment
  Trace
.end
.doaction frame=2
  Push "two"
  Trace
  Stop
.end
```

```text?output
one
two
```

Examples in this manual that have no `.doaction` are the script of the first frame.

## The parts

One action is on a line, with its name in any case. A comment begins with `;`.

| Written | Is |
|---|---|
| `.swf version=8 frames=2 rate=12 width=200 height=100` | A new movie for the code. `background=` can be there too |
| `.movie swf="a.swf"`, `.movie document` | The movie the code is put into: a file, or the open document |
| `.doaction`, `.initaction`, `.button`, `.clipevent` ... `.end` | A script and [where it is](format.md#where-it-is) |
| `L1:` | A label, for `Jump L1` and `If L1` |
| `{` ... `}` | The block of a function, of `With` or `Try` |

## Values

| Written | Is |
|---|---|
| `"text"` | A text, with `\"`, `\\` and `\n` as in ActionScript |
| `12` | A whole number |
| `1.5`, `NaN`, `Infinity` | A number with double precision |
| `float(1.5)` | One with single precision |
| `true`, `false`, `null`, `undefined` | These |
| `r:2` | Register 2 |
| `c:3` | Entry 3 of the constant pool, often with its text behind it: `c:3 "name"` |
| `c:"name"` | The entry with that text, which is added if it isn't there |

## Bytes as they are

What has no better form is written as bytes, so that a listing always gives back the same movie:

```avm1
  Action 0x96 hex(00 48 69 00)
  Action 0x26
```

```text?output
Hi
```

Listings can also have macros, conditions and included files; the user guide has them under
*Compile to Assembly*.
