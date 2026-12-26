# Directives

## include

Puts the text of another file where it stands:

```as3?include&file=tools.as
function twice(n:int):int {
  return n * 2;
}
```

```as3
include "tools.as"

trace(twice(4));
```

```text?output
8
```

- The path is relative to the file that has the directive; for a frame script, to the document.
- It works in a frame script and in a class body, not as part of another statement.
- The line has to end after it, or a semicolon has to follow.
- The file holds bare code, no `package`.

A file that isn't there is an error:

```as3?error
include "missing.as"
```

```text?output
1068: Unable to open included file: /src/missing.as.
```

With classes there is little need for it. Its remaining use is a set of methods that several
classes should have without sharing an ancestor.

## import, use, default xml namespace

These also instruct the compiler rather than do something, and have their places elsewhere:
[`import`](packages.md#import), [`use namespace`](namespaces.md#using-it),
[`default xml namespace`](xml.md#namespaces-in-documents).

## Conditional compilation

Publish Settings has a list of *config constants*, each with a namespace, a name and a value. One
is there from the start: `CONFIG::FLASH_AUTHORING`, which is `true`. A constant before a block
decides whether the block is compiled at all:

```as3
CONFIG::FLASH_AUTHORING {
  trace("made in the authoring tool");
}
trace(CONFIG::FLASH_AUTHORING);
```

```text?output
made in the authoring tool
true
```

It can stand before a class, a method or a variable too:

```as3?part
CONFIG::DEBUG
private function check():void {
  // Only in movies published with CONFIG::DEBUG set to true.
}
```

Code left out isn't in the movie, so nobody can find it there, and it may use classes that don't
exist for the player published for. An `if` on a constant, by contrast, compiles both branches.

The values are worked out by the compiler and must be constant: `true`, `false`, a number, a text
in quotes, or an expression with other config constants.

## Metadata

A name in square brackets before a class or member is a note for some tool. The language gives it
no meaning, and an unknown one is skipped.

| Tag | Before | For |
|---|---|---|
| `[Embed(source="...")]` | A variable of type `Class`, or a class | The compiler puts the file in the movie |
| `[Inspectable(...)]` | A variable or setter | A component's parameter, shown when it is selected |
| `[Event(name="...", type="...")]` | A class | An event the class dispatches |
| `[IconFile("...")]` | A class | A component's icon |

```as3?part
[Embed(source="images/star.png")]
private var Star:Class;

private function show():void {
  addChild(new Star());
}
```

`Embed`'s path is relative to the class file. It takes pictures, sounds, fonts, movies and, with
`mimeType="application/octet-stream"`, any file as a `ByteArray`. For what the library can hold,
exporting a symbol for ActionScript is simpler.
