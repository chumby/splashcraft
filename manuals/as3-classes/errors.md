# Errors

The player throws one of these when something goes wrong, and your code can throw them as well.
How to catch them is in the language reference under
[Errors](../as3-language/errors.md).

```as3
var list:Array = null;
try {
  trace(list.length);
} catch (e:TypeError) {
  trace(e.name, e.errorID);
}
try {
  throw new Error("Out of tea", 7);
} catch (e:Error) {
  trace(e.message, e.errorID);
}
```

```text?output
TypeError 1009
Out of tea 7
```

## Error

| Member | Is |
|---|---|
| `new Error(message:String = "", id:int = 0)` | |
| `message:String` | The text |
| `name:String` | The kind |
| `errorID:int` | The number (read only) |
| `getStackTrace():String` | Which functions were running. In players before 11.5 only the debug player knows; others give `null` |
| `toString():String` | Name and message |
| `Error.getErrorMessage(id:int):String`, `Error.throwError(type:Class, id:uint, ...arguments):*` | Used by the player itself (static) |

## Kinds

All extend `Error` and are made in the same way.

| Class | Means |
|---|---|
| `ArgumentError` | A function got the wrong number or kind of arguments |
| `RangeError` | A number is outside what is allowed |
| `ReferenceError` | A property doesn't exist, or can't be set |
| `TypeError` | A value has the wrong type; also anything done with `null` |
| `SecurityError` | The security rules don't allow it |
| `SyntaxError` | A pattern or an XML text is wrong |
| `URIError` | A text can't be decoded |
| `VerifyError` | The movie's code is damaged |
| `DefinitionError`, `EvalError`, `UninitializedError` | Hardly ever seen |

In the package `flash.errors`:

| Class | Means |
|---|---|
| `flash.errors.IllegalOperationError` | That isn't possible, or not now |
| `flash.errors.IOError` | Reading or writing failed |
| `flash.errors.EOFError` | Reading beyond the end; extends `IOError` |
| `flash.errors.InvalidSWFError` | A movie file is damaged |
| `flash.errors.MemoryError` | There isn't enough memory |
| `flash.errors.ScriptTimeoutError` | A script ran for more than 15 seconds |
| `flash.errors.StackOverflowError` | Functions called each other too deeply |
| `flash.errors.DRMManagerError` | A protected video can't be unlocked; `subErrorID:int` has a second number (player 10.1) |

What goes wrong *later*, such as loading a missing file, doesn't come as a thrown error but as an
event. `try` can't catch it; add a listener.

## Common numbers

| Number | |
|---|---|
| 1006 | Calling something that isn't a function |
| 1009 | Using `null`, often a clip that isn't on this frame |
| 1010 | Using `undefined` |
| 1034 | Converting to a type it isn't |
| 1063 | Wrong number of arguments; also a listener without its parameter |
| 1069 | A property that doesn't exist |
| 1125 | An index outside a vector |
| 2007 | A parameter must not be `null` |
| 2025 | Removing a display object that isn't in there |
| 2030 | Reading beyond the end of data |
| 2044 | An error event nobody listens to |
