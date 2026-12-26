# Differences between versions

What a script does depends on the SWF version the movie is published for, not on the player that
plays it. A newer player keeps the older behaviour for an older movie.

## What each version brought

| SWF | Language |
|---|---|
| 4 | Variables, conditions and loops; all values are text; slash paths and word operators |
| 5 | ActionScript 1.0: objects, functions, dot paths, `typeof`, `with`, prototypes |
| 6 | `===`, `instanceof`, `switch` compiled as such, handler methods, `on` for movie clips, Unicode text, `addProperty` |
| 7 | Case-sensitive names, `try` and `throw`, classes with `extends` and `implements` in the player itself, casts, standard conversions |
| 8 | No change to the language; many new classes |

ActionScript 2.0 can be published for version 6 too; the compiler builds classes from older
parts. Exceptions need 7:

```as?error&v=6
try {
  throw new Error("x");
} catch (e) {
}
```

```text?output
try/catch/finally is only supported when publishing to SWF version 7 or later.
```

## Names and case

Up to version 6, variables, properties, instance names and labels are found whatever their case.
From version 7 the case has to match.

```as?v=6
var Total = 1;
total = 2;
trace(Total);
```

```text?output
2
```

```as?v=7
var Total = 1;
total = 2;
trace(Total);
```

```text?output
1
```

This is the likeliest thing to break when an old document is published for a newer version.
Reserved words are case-sensitive in all of them.

## Undefined

| | Up to 6 | From 7 |
|---|---|---|
| `undefined` as a number | 0 | `NaN` |
| `null` as a number | 0 | `NaN` |
| `undefined` as text | An empty string | `"undefined"` |

```as?v=6
var n;
trace(n + 1);
trace("[" + n + "]");
```

```text?output
1
[]
```

```as?v=7
var n;
trace(n + 1);
trace("[" + n + "]");
```

```text?output
NaN
[undefined]
```

Old scripts often count with a variable they never set to 0: `n = n + 1` works up to version 6
and gives `NaN` after.

## Text as a condition

Up to version 6 a string used as a condition is converted to a number first, so ordinary text is
false. From version 7 any text but an empty one is true.

```as?v=6
var name = "Ann";
trace(name ? "true" : "false");
var digits = "1";
trace(digits ? "true" : "false");
```

```text?output
false
true
```

```as?v=7
var name = "Ann";
trace(name ? "true" : "false");
```

```text?output
true
```

## The add operator

`add` joins text up to version 7. From version 8 it isn't an operator, and can be used as a name.

## Movies that load each other

Each movie keeps to its own version, though they share objects. When a version 6 movie is
loaded into a version 7 one, scripts of the first still ignore case. `_global` isn't shared
between movies for version 5 or 6 and those for 7 or later.
