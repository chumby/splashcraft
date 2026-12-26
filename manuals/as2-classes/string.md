# String

A text. Characters are numbered from 0. A string never changes: every method gives a new one.

```as
var s = "Hello World";
trace(s.length);
trace(s.toUpperCase());
trace(s);
```

```text?output
11
HELLO WORLD
Hello World
```

`length:Number` is the number of characters. `String(x)` converts anything to text. `new
String(text)` makes an object that wraps a string, which is hardly ever of use.

## Characters

| Method | Gives |
|---|---|
| `charAt(index:Number):String` | The character there, or `""` beyond the end |
| `charCodeAt(index:Number):Number` | Its code, or `NaN` |
| `String.fromCharCode(code:Number...):String` | The text of these codes (static) |

```as
trace("Hello".charAt(4) + " " + "Hello".charCodeAt(0));
trace(String.fromCharCode(72, 105));
```

```text?output
o 72
Hi
```

## Searching

| Method | Gives |
|---|---|
| `indexOf(text:String, [start:Number]):Number` | Where `text` first occurs from `start` on, or -1 |
| `lastIndexOf(text:String, [start:Number]):Number` | Where it last occurs, looking back from `start`, or -1 |

```as
var s = "Hello World";
trace(s.indexOf("o") + " " + s.indexOf("o", 5) + " " + s.lastIndexOf("o"));
trace(s.indexOf("z"));
```

```text?output
4 7 7
-1
```

Capitals matter. To ignore them, compare `s.toLowerCase()`. A result of 0 means "at the start", so
test with `== -1` or `!= -1`.

## Parts

Three methods that differ in what the numbers mean:

| Method | Takes |
|---|---|
| `substr(start:Number, [length:Number]):String` | `length` characters from `start`; a negative `start` counts from the end |
| `substring(start:Number, [end:Number]):String` | From `start` up to, not including, `end`; swaps them if they are the wrong way round |
| `slice(start:Number, [end:Number]):String` | The same; negative numbers count from the end |

```as
var s = "Hello World";
trace(s.substr(6, 3) + " " + s.substr(-3));
trace(s.substring(3, 5) + " " + s.substring(5, 3));
trace(s.slice(-5, -1));
```

```text?output
Wor rld
lo lo
Worl
```

## Taking apart and putting together

| Method | Gives |
|---|---|
| `split(separator:String, [limit:Number]):Array` | The pieces between the separators; `""` splits into characters |
| `concat(value:Object...):String` | The text with these added, as `+` does |
| `toLowerCase():String`, `toUpperCase():String` | The text in small letters, in capitals |
| `toString():String`, `valueOf():String` | The text itself |

```as
trace("a,b,c".split(",").length);
trace("abc".split(""));
```

```text?output
3
a,b,c
```

There is no method to replace text. Splitting and joining does it:

```as
trace("red red wine".split("red").join("white"));
```

```text?output
white white wine
```
