# RegExp

A *regular expression*: a pattern for searching in texts. It is written between slashes, with
flags after them, or made from a text.

```as3
var r:RegExp = /(\d+)-(?P<name>\w+)/g;
var text:String = "12-ab 34-cd";
var m:Object = r.exec(text);
while (m != null) {
  trace(m[0], m[1], m.name, m.index);
  m = r.exec(text);
}
trace(/^\d+$/.test("123"), new RegExp("a+", "i").test("xAA"));
```

```text?output
12-ab 12 ab 0
34-cd 34 cd 6
true true
```

In a text a backslash has to be doubled: `new RegExp("\\d+")`.

## Members

| Member | Is |
|---|---|
| `new RegExp(pattern:String, flags:String)` | |
| `test(text:String):Boolean` | Whether it matches anywhere |
| `exec(text:String):Object` | The next match, or `null`. An array: element 0 is the match, the others are the groups; with `index` and `input`, and the named groups as properties |
| `lastIndex:int` | With `g`: where the next search starts |
| `source:String` | The pattern (read only, as all below) |
| `global:Boolean`, `ignoreCase:Boolean`, `multiline:Boolean`, `dotall:Boolean`, `extended:Boolean` | The flags |

The methods `match()`, `search()`, `replace()` and `split()` of [String](string.md) take patterns
too.

With `g` the object remembers where it was. Using it for another text without setting `lastIndex`
to 0 is a common mistake; it affects `test()` as well.

## Flags

| Flag | |
|---|---|
| `g` | *global*: all matches, one after another |
| `i` | *ignoreCase*: capitals and small letters are the same |
| `m` | *multiline*: `^` and `$` also match at line breaks |
| `s` | *dotall*: `.` also matches a line break |
| `x` | *extended*: spaces in the pattern don't count |

## Patterns

| Sign | Matches |
|---|---|
| `.` | Any character but a line break |
| `\d`, `\w`, `\s` | A digit; a letter, digit or `_`; a space, tab or line break |
| `\D`, `\W`, `\S` | Any other character |
| `[abc]`, `[a-z]` | One of these |
| `[^abc]` | One that isn't among these |
| `^`, `$` | The start, the end of the text |
| `\b`, `\B` | The edge of a word; not the edge |
| `a*`, `a+`, `a?` | None or more; one or more; none or one |
| `a{3}`, `a{2,5}`, `a{2,}` | So many |
| `a*?`, `a+?` | The same, but as few as possible |
| `a\|b` | One or the other |
| `(ab)` | A group: kept, and taken together |
| `(?:ab)` | A group that isn't kept |
| `(?P<name>ab)` | A group with a name |
| `(?=ab)`, `(?!ab)` | If this follows; if it doesn't |
| `(?<=ab)`, `(?<!ab)` | If this comes before; if it doesn't |
| `\1` | The same text as group 1 |
| `\n`, `\t`, `\u00e9`, `\xe9` | A line break, a tab, characters by code |
| `\.` | The sign itself, here a dot; needed for `^$\.*+?()[]{}\|/` |

```as3
var html:String = "<b>one</b> <b>two</b>";
trace(html.match(/<b>.*<\/b>/g).length, html.match(/<b>.*?<\/b>/g).length);
```

```text?output
1 2
```
