# Code in a Movie

## Where it is

A SWF movie is a list of *tags*. Bytecode is in these:

| Tag | Has | In a listing |
|---|---|---|
| `DoAction` (12) | The script of a frame, run when the frame is reached | `.doaction frame=1` |
| `DoInitAction` (59) | Code for a clip of the library, run once before the first frame that needs it: classes, and `#initclip` | `.initaction sprite=5` |
| `DefineButton2` (34), and the older `DefineButton` (7) | The scripts of a button, each with the events it is for | `.button id=3 condition=0x0008` |
| `PlaceObject2` (26), `PlaceObject3` (70) | The scripts of a clip on the stage, `onClipEvent` | `.clipevent` |

AVM1 is the older of the player's two machines. It runs all movies up to SWF 8, and later ones that
don't ask for ActionScript 3.0. One movie uses only one of the two.

## Actions

A script is a list of *actions*, one after the other, up to `End` (0). An action is one byte for the
code, and if that is 0x80 or more, two bytes for a length and then that many bytes:

```text
26                       Trace
96 04 00  00 48 69 00    Push "Hi"
          |  |     |
          |  |     the end of the text
          |  H i
          the type: text
```

So a program can skip actions it doesn't know. All numbers of more than one byte have the lowest
byte first, except as said below.

## What follows the code

| Action | Its bytes |
|---|---|
| `Push` | Values, one after the other, see below |
| `ConstantPool` | How many texts (2 bytes), then the texts |
| `Jump`, `If` | How far to jump (2 bytes, with sign), counted from the action after it |
| `StoreRegister` | The register (1) |
| `With` | The length of the block (2) |
| `DefineFunction` | The name, how many parameters (2), their names, the length of the function (2) |
| `DefineFunction2` | The name, how many parameters (2), how many registers (1), flags (2), for each parameter its register (1) and its name, the length of the function (2) |
| `Try` | Flags (1), the lengths of the three blocks (2 each), then the register (1) or the name of the variable |
| `GotoFrame` | The frame (2), counted from 0 |
| `GotoFrame2` | Flags (1): 1 plays, 2 says that two bytes follow, a number to add to the frame |
| `GotoLabel`, `SetTarget` | A text |
| `GetURL` | Two texts, the address and the window |
| `GetURL2` | Flags (1), see [The Movie](movie.md#loading) |
| `WaitForFrame` | The frame (2), and how many actions to skip (1) |
| `WaitForFrame2` | How many actions to skip (1) |
| `StrictMode` | 1 or 0 |

Texts end with a byte 0. They are UTF-8 from SWF 6 on, and before that in the letters of the
computer's own language.

The length of a function, of `With` and of `Try` is not part of the length after the code: the block
follows as actions of its own.

### The values of Push

| Type | Is | Bytes |
|---|---|---|
| 0 | A text | Up to a 0 |
| 1 | A number with single precision | 4 |
| 2 | `null` | none |
| 3 | `undefined` | none |
| 4 | A register | 1 |
| 5 | `true` or `false` | 1 |
| 6 | A number with double precision | 8: the upper four bytes first, each half with its lowest byte first |
| 7 | A whole number | 4 |
| 8 | An entry of the constant pool | 1 |
| 9 | The same, for entries from 256 | 2 |

Types 0 and 1 are there since SWF 4, the others since SWF 5.

## Limits

Lengths and jumps of two bytes mean that a function can't be longer than 65,535 bytes, and a jump
not farther than 32,767. A longer `if` or loop is an error in the compiler.
