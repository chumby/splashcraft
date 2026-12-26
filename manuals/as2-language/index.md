# ActionScript 2.0 Language Reference

ActionScript 2.0 is the scripting language of SWF movies up to version 8, and of later movies
that don't use ActionScript 3.0. It is an object-oriented layer (classes, interfaces, packages
and type checking) over ActionScript 1.0, which itself follows ECMAScript, the standard behind
JavaScript, as it stood around the third edition.

This manual describes the language: its syntax, its values and how they convert, its operators
and statements, functions, objects and classes. The classes and functions the player supplies
(`MovieClip`, `Array`, `gotoAndPlay()` and the rest) are in
[ActionScript 2.0 Classes and Functions](../as2-classes/index.md); they appear here only in
examples.

## Chapters

1. [Scripts and movies](scripts.md): where code goes, when it runs, versions
2. [Lexical structure](lexical.md): names, literals, comments, semicolons
3. [Values and types](types.md): the data types, type checking, conversion
4. [Variables and scope](variables.md): declaring, finding and removing variables
5. [Operators](operators.md): every operator, with precedence
6. [Statements](statements.md): conditions, loops, exceptions
7. [Functions](functions.md): parameters, `this`, closures
8. [Objects and prototypes](objects.md): properties, constructors, inheritance underneath classes
9. [Classes and interfaces](classes.md): class files, members, inheritance, packages
10. [Event handlers](handlers.md): `on`, `onClipEvent` and handler methods
11. [Directives](directives.md): `#include`, `#initclip`
12. [Older syntax](older-syntax.md): slash paths, `tellTarget`, word operators
13. [Differences between versions](versions.md): what changes with the SWF version
14. [Compiler messages](messages.md): what they mean and what to do
15. [Grammar](grammar.md): the syntax in one place

## Conventions

Examples are frame scripts unless a file name says otherwise, compiled as ActionScript 2.0 for
SWF 8. What a script writes with `trace()` is shown below it:

```as
trace("Hello");
```

```text?output
Hello
```

Where the compiler accepts something the player then ignores, or the other way round, the text
says which of the two it is about. "The player" is what plays the movie: SplashCraft's own Test
Movie, a browser's plug-in, or a stand-alone player.
