# All Actions

By code. `SWF` is the version that brought the action. The stack is written as in
[The Stack](stack.md): what is taken, an arrow, what is left; `...` are arguments, the first on top.

| Code | Action | SWF | Stack | Does |
|---|---|---|---|---|
| 0x00 | `End` | 3 |  | Ends the script or function |
| 0x04 | `NextFrame` | 3 |  | `nextFrame()` |
| 0x05 | `PrevFrame` | 3 |  | `prevFrame()` |
| 0x06 | `Play` | 3 |  | `play()` |
| 0x07 | `Stop` | 3 |  | `stop()` |
| 0x08 | `ToggleQuality` | 3 |  | `toggleHighQuality()` |
| 0x09 | `StopSounds` | 3 |  | `stopAllSounds()` |
| 0x0A | `Add` | 4 | `a, b → a + b` | Of numbers |
| 0x0B | `Subtract` | 4 | `a, b → a - b` |  |
| 0x0C | `Multiply` | 4 | `a, b → a * b` |  |
| 0x0D | `Divide` | 4 | `a, b → a / b` |  |
| 0x0E | `Equals` | 4 | `a, b → boolean` | `==` of numbers |
| 0x0F | `Less` | 4 | `a, b → boolean` | `<` of numbers |
| 0x10 | `And` | 4 | `a, b → boolean` | `and` |
| 0x11 | `Or` | 4 | `a, b → boolean` | `or` |
| 0x12 | `Not` | 4 | `a → boolean` | `!a` |
| 0x13 | `StringEquals` | 4 | `a, b → boolean` | `eq` |
| 0x14 | `StringLength` | 4 | `text → number` | `length()` |
| 0x15 | `StringExtract` | 4 | `text, start, count → text` | `substring()` |
| 0x17 | `Pop` | 4 | `a →` |  |
| 0x18 | `ToInteger` | 4 | `a → number` | `int()` |
| 0x1C | `GetVariable` | 4 | `name → value` |  |
| 0x1D | `SetVariable` | 4 | `name, value →` |  |
| 0x20 | `SetTarget2` | 4 | `clip →` | `tellTarget` with an expression |
| 0x21 | `StringAdd` | 4 | `a, b → text` | `add` |
| 0x22 | `GetProperty` | 4 | `clip, number → value` | `getProperty()` |
| 0x23 | `SetProperty` | 4 | `clip, number, value →` | `setProperty()` |
| 0x24 | `CloneSprite` | 4 | `clip, name, depth →` | `duplicateMovieClip()` |
| 0x25 | `RemoveSprite` | 4 | `clip →` | `removeMovieClip()` |
| 0x26 | `Trace` | 4 | `value →` | `trace()` |
| 0x27 | `StartDrag` | 4 | `..., clip →` | `startDrag()` |
| 0x28 | `EndDrag` | 4 |  | `stopDrag()` |
| 0x29 | `StringLess` | 4 | `a, b → boolean` | `lt` |
| 0x2A | `Throw` | 7 | `value →` | `throw` |
| 0x2B | `CastOp` | 7 | `class, object → object` | `Class(object)` |
| 0x2C | `ImplementsOp` | 7 | `interface, ..., count, class →` | `implements` |
| 0x2D | `FSCommand2` |  | `..., count → value` | Only on phones |
| 0x30 | `RandomNumber` | 4 | `n → number` | `random()` |
| 0x31 | `MBStringLength` | 4 | `text → number` | `mblength()` |
| 0x32 | `CharToAscii` | 4 | `text → number` | `ord()` |
| 0x33 | `AsciiToChar` | 4 | `number → text` | `chr()` |
| 0x34 | `GetTime` | 4 | `→ number` | `getTimer()` |
| 0x35 | `MBStringExtract` | 4 | `text, start, count → text` | `mbsubstring()` |
| 0x36 | `MBCharToAscii` | 4 | `text → number` | `mbord()` |
| 0x37 | `MBAsciiToChar` | 4 | `number → text` | `mbchr()` |
| 0x3A | `Delete` | 5 | `object, name → boolean` | `delete object.name` |
| 0x3B | `Delete2` | 5 | `name → boolean` | `delete name` |
| 0x3C | `DefineLocal` | 5 | `name, value →` | `var name = value` |
| 0x3D | `CallFunction` | 5 | `..., count, name → value` |  |
| 0x3E | `Return` | 5 | `value →` | `return` |
| 0x3F | `Modulo` | 5 | `a, b → a % b` |  |
| 0x40 | `NewObject` | 5 | `..., count, name → object` | `new` |
| 0x41 | `DefineLocal2` | 5 | `name →` | `var name` |
| 0x42 | `InitArray` | 5 | `..., count → array` | `[...]` |
| 0x43 | `InitObject` | 5 | `..., count → object` | `{...}` |
| 0x44 | `TypeOf` | 5 | `a → text` | `typeof` |
| 0x45 | `TargetPath` | 5 | `clip → text` | `targetPath()` |
| 0x46 | `Enumerate` | 5 | `name → undefined, names` | `for..in` |
| 0x47 | `Add2` | 5 | `a, b → a + b` | Of numbers or texts |
| 0x48 | `Less2` | 5 | `a, b → boolean` | `<` |
| 0x49 | `Equals2` | 5 | `a, b → boolean` | `==` |
| 0x4A | `ToNumber` | 5 | `a → number` | `Number()` |
| 0x4B | `ToString` | 5 | `a → text` | `String()` |
| 0x4C | `PushDuplicate` | 5 | `a → a, a` |  |
| 0x4D | `StackSwap` | 5 | `a, b → b, a` |  |
| 0x4E | `GetMember` | 5 | `object, name → value` | `object.name` |
| 0x4F | `SetMember` | 5 | `object, name, value →` |  |
| 0x50 | `Increment` | 5 | `a → a + 1` |  |
| 0x51 | `Decrement` | 5 | `a → a - 1` |  |
| 0x52 | `CallMethod` | 5 | `..., count, object, name → value` |  |
| 0x53 | `NewMethod` | 5 | `..., count, object, name → object` | `new object.name()` |
| 0x54 | `InstanceOf` | 6 | `object, class → boolean` | `instanceof` |
| 0x55 | `Enumerate2` | 6 | `object → undefined, names` | `for..in` |
| 0x60 | `BitAnd` | 5 | `a, b → number` | `&` |
| 0x61 | `BitOr` | 5 | `a, b → number` |  |
| 0x62 | `BitXor` | 5 | `a, b → number` | `^` |
| 0x63 | `BitLShift` | 5 | `a, b → number` | `<<` |
| 0x64 | `BitRShift` | 5 | `a, b → number` | `>>` |
| 0x65 | `BitURShift` | 5 | `a, b → number` | `>>>` |
| 0x66 | `StrictEquals` | 6 | `a, b → boolean` | `===` |
| 0x67 | `Greater` | 6 | `a, b → boolean` | `>` |
| 0x68 | `StringGreater` | 6 | `a, b → boolean` | `gt` |
| 0x69 | `Extends` | 7 | `class, superclass →` | `extends` |
| 0x81 | `GotoFrame` | 3 |  | `gotoAndStop()` with a number |
| 0x83 | `GetURL` | 3 |  | `getURL()` with fixed texts |
| 0x87 | `StoreRegister` | 5 | `a → a` |  |
| 0x88 | `ConstantPool` | 5 |  |  |
| 0x89 | `StrictMode` | 5 |  | Not used |
| 0x8A | `WaitForFrame` | 3 |  | `ifFrameLoaded` |
| 0x8B | `SetTarget` | 3 |  | `tellTarget` |
| 0x8C | `GotoLabel` | 3 |  | `gotoAndStop()` with a label |
| 0x8D | `WaitForFrame2` | 4 | `frame →` | `ifFrameLoaded` with an expression |
| 0x8E | `DefineFunction2` | 7 | `→ function, or →` |  |
| 0x8F | `Try` | 7 |  |  |
| 0x94 | `With` | 5 | `object →` |  |
| 0x96 | `Push` | 4 | `→ values` |  |
| 0x99 | `Jump` | 4 |  |  |
| 0x9A | `GetURL2` | 4 | `address, window →` | `getURL()`, `loadMovie()`, `loadVariables()` |
| 0x9B | `DefineFunction` | 5 | `→ function, or →` |  |
| 0x9D | `If` | 4 | `condition →` |  |
| 0x9E | `Call` | 4 | `frame →` | `call()` |
| 0x9F | `GotoFrame2` | 4 | `frame →` | `gotoAndPlay()` with an expression |

Actions of a version also run in movies of a lower one, as long as the player knows them. Compilers use only
those the version has, with one exception: `DefineFunction2` can also be had for SWF 6.

Codes that are missing here do nothing.
