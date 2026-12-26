# String

A text. Characters are numbered from 0. A string never changes: every method gives a new one.
`length:int` is the number of characters.

## Characters

| Method | Gives |
|---|---|
| `charAt(index:Number = 0):String` | The character there, or `""` beyond the end |
| `charCodeAt(index:Number = 0):Number` | Its code, or `NaN` |
| `String.fromCharCode(...codes):String` | The text of these codes (static) |

## Searching

| Method | Gives |
|---|---|
| `indexOf(text:String, start:Number = 0):int` | Where `text` first occurs from `start` on, or -1 |
| `lastIndexOf(text:String, start:Number = 0x7fffffff):int` | Where it last occurs, or -1 |
| `search(pattern:*):int` | Where a [pattern](regexp.md) first matches, or -1 |
| `match(pattern:*):Array` | What it matches; with the flag `g` all matches |

## Parts

| Method | Takes |
|---|---|
| `substr(start:Number = 0, length:Number = 0x7fffffff):String` | `length` characters from `start`; a negative `start` counts from the end |
| `substring(start:Number = 0, end:Number = 0x7fffffff):String` | From `start` up to, not including, `end`; swaps them if they are the wrong way round |
| `slice(start:Number = 0, end:Number = 0x7fffffff):String` | The same; negative numbers count from the end |
| `split(separator:*, limit:Number = 0x7fffffff):Array` | The pieces between the separators, a text or a pattern; `""` splits into characters |

```as3
var s:String = "Hello World";
trace(s.substr(6, 3), s.substr(-3));
trace(s.substring(5, 0), s.slice(-5, -1));
trace("a, b;c".split(/[,;]\s*/));
```

```text?output
Wor rld
Hello Worl
a,b,c
```

## Replacing

`replace(pattern:*, replacement:Object):String` gives a text in which something is replaced. With
a *text* as the pattern only the first occurrence is. For all of them use a pattern with `g`, or
split and join:

```as3
var s:String = "Hello World";
trace(s.replace("o", "0"));
trace(s.replace(/o/g, "0"));
trace(s.split("o").join("0"));
```

```text?output
Hell0 World
Hell0 W0rld
Hell0 W0rld
```

When a pattern is used, `$1` to `$99` in the replacement are its groups, `$&` is the whole match
and `$$` a dollar sign. It can also be a function; it gets the match, the groups, the place and the whole
text:

```as3
trace("Hello World".replace(/(\w+) (\w+)/, "$2 $1"));
trace("tea 3, cake 12".replace(/\d+/g, function(match:String, at:int, all:String):String {
  return String(Number(match) * 2);
}));
```

```text?output
World Hello
tea 6, cake 24
```

## Other methods

| Method | Gives |
|---|---|
| `toLowerCase():String`, `toUpperCase():String` | The text in small letters, in capitals |
| `toLocaleLowerCase():String`, `toLocaleUpperCase():String` | The same |
| `concat(...values):String` | The text with these added, as `+` does |
| `localeCompare(other:String):int` | A negative number if it comes before the other, 0 if equal, a positive one if after |
| `toString():String`, `valueOf():String` | The text itself |

`String(x)` converts any value; `x.toString()` fails for `null` and `undefined`. Texts can be
compared with `<` and `>`, by character codes, so all capitals come before the small letters.
There is no `trim()`; `s.replace(/^\s+|\s+$/g, "")` does it.
