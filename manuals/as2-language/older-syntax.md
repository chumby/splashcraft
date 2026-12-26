# Older syntax

This syntax goes back to SWF 4 and 5. It still compiles and is worth recognising in old
documents. For each there is a better way.

## Slash paths

Before dots, a path to a timeline was written like a path to a file, with a colon before a
variable. ActionScript 1.0 still takes it:

| Slash | Dots |
|---|---|
| `/` | `_root` |
| `../` | `_parent` |
| `/ball/shadow` | `_root.ball.shadow` |
| `/ball:speed` | `_root.ball.speed` |
| `../:count` | `_parent.count` |

```as?as1
/:count = 5;
trace(/:count);
trace(_root.count);
```

```text?output
5
5
```

Functions that take a target as text accept both forms in every version: `eval("/ball:speed")`.

## tellTarget

```as?part
tellTarget (target) { statements }
```

Runs the statements as though they were on another timeline.

```as
tellTarget ("/ball") {
  gotoAndStop(2);
}
```

Now: `_root.ball.gotoAndStop(2);`

## ifFrameLoaded

```as?part
ifFrameLoaded (frame) { statements }
ifFrameLoaded (scene, frame) { statements }
```

Runs the statements if that frame has arrived, for a preloader. Now: compare `_framesloaded` with
`_totalframes`, or `getBytesLoaded()` with `getBytesTotal()`.

## call

`call("label")` runs the script of another frame without going there. Now: put the code in a
function.

## Word operators

SWF 4 had one kind of value, text, and separate operators to say what a comparison was about.

| Word | Is | Now |
|---|---|---|
| `a add b` | Joining as text; up to SWF 7 only | `a + b` |
| `a eq b`, `a ne b` | Equal, not equal, as text | `==`, `!=` |
| `a lt b`, `a le b`, `a gt b`, `a ge b` | Comparison as text | `<`, `<=`, `>`, `>=` |
| `a and b`, `a or b` | Logic; both sides are always evaluated | `&&`, `\|\|` |
| `not a` | Logic | `!a` |

```as?as1&v=5
trace("a" add 1);
trace("10" lt "9");
```

```text?output
a1
true
```

## Older functions

These have a method or class that does the same:

| Older | Now |
|---|---|
| `chr(n)`, `mbchr(n)` | `String.fromCharCode(n)` |
| `ord(s)`, `mbord(s)` | `s.charCodeAt(0)` |
| `length(s)`, `mblength(s)` | `s.length` |
| `substring(s, first, count)` | `s.substr(first - 1, count)`; the older one counts from 1 |
| `int(n)` | `Math.floor(n)`, or `Math.ceil(n)` when negative |
| `random(n)` | `Math.floor(Math.random() * n)` |
| `getProperty(target, _x)` | `target._x` |
| `setProperty(target, _x, n)` | `target._x = n` |
| `set(name, value)` | `this[name] = value` |
