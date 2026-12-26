# Directives

A directive starts with `#`, takes the rest of its line and has no semicolon at the end.

## #include

```as?part
#include "path/file.as"
```

Puts the text of the file there when the movie is compiled, as though it had been typed. The movie
doesn't need the file afterwards.

```as?include&file=tools.as
function twice(n) {
  return n * 2;
}
```

```as
#include "tools.as"
trace(twice(21));
```

```text?output
42
```

The path is relative to the document's folder (in a class file, to the class file's), with `/`
between folders. If the file isn't there, the settings folder's `Include` is searched.
Included files can include others.

The name has to be in double quotes with nothing after them, a semicolon included:

```as?error
#include "tools.as";
```

```text?output
Malformed #include directive
```

## #initclip

```as?part
#initclip order
statements
#endinitclip
```

In a frame script of a movie clip symbol, the statements between run once, before the first
instance of the symbol appears, and before the frame scripts of that frame. `order` is optional: of
several such blocks due in the same frame, those with lower numbers run first.

It was the way to define a component's constructor before there were classes, usually ending in
`Object.registerClass("linkageName", Constructor)`. A class linked to the symbol replaces it.
