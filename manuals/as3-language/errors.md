# Errors

## try, catch, finally

```as3
function load(name1:String):void {
  if (name1 == "") throw new ArgumentError("no name given");
  trace("loading " + name1);
}

try {
  load("a.swf");
  load("");
  trace("never reached");
} catch (e:ArgumentError) {
  trace("Wrong use: " + e.message);
} catch (e:Error) {
  trace("Something else: " + e.message);
} finally {
  trace("done");
}
```

```text?output
loading a.swf
Wrong use: no name given
done
```

- When an error is thrown, the rest of the `try` block is abandoned, and the first `catch` whose
  type fits runs. Put the special types before the general ones.
- If none fits, the error goes on to whoever called the function, and so on outwards.
- `finally` runs in every case: after the `try` block, after a `catch`, on `return`, and while an
  error passes through. A `try` needs at least one `catch` or a `finally`.
- The variable of a `catch` exists only there.
- Each `catch` needs a variable with a type; `catch (e:*)` takes everything.

## throw

`throw` takes any value, but an object of class `Error`, or of one that extends it, is the custom.
The value has to begin on the same line.

```as3
try {
  throw "just a text";
} catch (e:Error) {
  trace("an Error");
} catch (e:String) {
  trace("a String: " + e);
}
```

```text?output
a String: just a text
```

To deal with an error in part and pass it on, throw it again: `throw e;`.

## Error objects

| Property or method | Is |
|---|---|
| `message` | The text |
| `errorID` | The number; 0 if none was given |
| `name` | The kind, usually the class's name |
| `getStackTrace()` | Where it happened, as text; `null` in ordinary players before 11.5 |

The constructor takes the message and the number. The language's own kinds:

| Class | Thrown for |
|---|---|
| `ArgumentError` | A wrong number of arguments, or a value a method can't use |
| `RangeError` | A number outside what is allowed, such as a `Vector`'s index |
| `ReferenceError` | A property or variable that doesn't exist |
| `SecurityError` | Something the player's security rules forbid |
| `TypeError` | A value of the wrong type; also for `null` and `undefined` |
| `URIError` | Malformed text given to the functions that decode addresses |
| `VerifyError` | Bytecode the player rejects, such as a class or method it doesn't have |
| `IOError`, `EOFError`, `IllegalOperationError` (in `flash.errors`) | Failing reads and writes, and calls out of place |

Your own kind is a class that extends `Error`:

```as3?file=ParseError.as
package {
  public class ParseError extends Error {
    public var line:int;

    public function ParseError(message:String, line:int) {
      super(message);
      name = "ParseError";
      this.line = line;
    }
  }
}
```

```as3
try {
  throw new ParseError("missing bracket", 12);
} catch (e:ParseError) {
  trace(e, "in line", e.line);
}
```

```text?output
ParseError: missing bracket in line 12
```

## Run-time errors

The commonest the player throws:

| Number | Message | Usual cause |
|---|---|---|
| 1006 | `... is not a function.` | A misspelt method on an untyped value, or a `Function` variable not yet set |
| 1009 | `Cannot access a property or method of a null object reference.` | A variable never given an object; `stage` before the object is on the stage; an instance that isn't on this frame |
| 1010 | `A term is undefined and has no properties.` | A misspelt name in the middle of `a.b.c`; an index past the end of an array |
| 1023 | `Stack overflow occurred.` | A function that calls itself without end, or a setter that sets its own property |
| 1034 | `Type Coercion failed: cannot convert ... to ...` | A cast or assignment to a class the object isn't of |
| 1056 | `Cannot create property ... on ...` | Setting a property a sealed object doesn't have; an instance name without a variable for it |
| 1063 | `Argument count mismatch on ... Expected ..., got ...` | A listener without its event parameter; a wrong call through a `Function` variable |
| 1065 | `Variable ... is not defined.` | A name that doesn't exist; a class the movie doesn't contain |
| 1069 | `Property ... not found on ... and there is no default value.` | Reading or calling what a sealed object doesn't have |
| 1125 | `The index ... is out of range ...` | A `Vector`'s index |
| 1502 | `A script has executed for longer than the default timeout period of 15 seconds.` | A loop that doesn't end |
| 2007 | `Parameter ... must be non-null.` | `null` given to a method of the player |
| 2025 | `The supplied DisplayObject must be a child of the caller.` | `removeChild()` on the wrong parent |
| 2044 | `Unhandled ...` | An error event nobody listens to; see below |

An ordinary player's `message` has only the number (`Error #1009`), the debug player's the text as
well.

## Failures that come later

Loading, sockets and the like fail long after the call has returned, when no `try` is there any
more. They report by an [event](events.md) such as `IOErrorEvent.IO_ERROR`. If nobody listens to an
error event, the player throws error 2044.

```as3?part
var loader:URLLoader = new URLLoader();
loader.addEventListener(IOErrorEvent.IO_ERROR, function(e:IOErrorEvent):void {
  trace("Can't load: " + e.text);
});
try {
  loader.load(new URLRequest("data.xml"));
} catch (e:SecurityError) {
  trace("Not allowed");
}
```

The call itself can still throw at once, for a forbidden address for instance, so careful code
has both.

## Errors nobody catches

An uncaught error ends the script that was running: the listener, the frame script or the
constructor. The movie goes on, perhaps half set up. From player 10.1 on,
`loaderInfo.uncaughtErrorEvents` of the main object dispatches `UncaughtErrorEvent.UNCAUGHT_ERROR`
for each, which is a good place to report them. SplashCraft's Test Movie doesn't dispatch it yet;
it shows the error in the Output panel.

## When to catch

Catch what you can do something about, where you can do it. An empty `catch` hides mistakes:
at the least, `trace()` the error.
