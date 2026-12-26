# ActionScript 3.0 Language Reference

ActionScript 3.0 is the scripting language of SWF movies from version 9 on. It is a class-based
language with declared types, checked by the compiler and again by the player, on top of
ECMAScript, the standard behind JavaScript. It runs in a part of the player of its own, separate
from the one for ActionScript 1.0 and 2.0, and shares no objects with it.

This manual describes the language: its syntax, its values and how they convert, its operators
and statements, functions, classes, packages, namespaces and XML. The classes and functions the
player supplies (`Sprite`, `Array`, `Timer` and the rest) are in
[ActionScript 3.0 Classes and Functions](../as3-classes/index.md); they
appear here where the language leans on them, and in examples.

## Chapters

1. [Scripts and movies](scripts.md): where code goes, when it runs, the document class
2. [Lexical structure](lexical.md): names, literals, comments, semicolons
3. [Values and types](types.md): the data types, type checking, conversion
4. [Variables and scope](variables.md): `var`, `const`, where a name is known
5. [Operators](operators.md): every operator, with precedence
6. [Statements](statements.md): conditions, loops, labels
7. [Functions](functions.md): parameters, methods as values, closures
8. [Classes](classes.md): members, access, constructors, inheritance
9. [Interfaces](interfaces.md): declaring and implementing them
10. [Packages and files](packages.md): what goes in which file, `import`
11. [Namespaces](namespaces.md): access rules of your own
12. [Objects and arrays](objects.md): dynamic properties, `Vector`, `Dictionary`, prototypes
13. [Errors](errors.md): exceptions, run-time errors
14. [Events](events.md): listeners in place of handlers
15. [XML](xml.md): XML in the language
16. [Directives](directives.md): `include`, `CONFIG`, metadata
17. [Coming from ActionScript 2.0](from-as2.md): what is different
18. [Compiler messages](messages.md): what they mean and what to do
19. [Grammar](grammar.md): the syntax in one place

## Conventions

Examples are frame scripts unless a file name says otherwise, compiled in strict mode for player
10.2 (SWF 11). What a script writes with `trace()` is shown below it:

```as3
trace("Hello");
```

```text?output
Hello
```

An example that doesn't compile is followed by the compiler's message with its number. "The
player" is what plays the movie: SplashCraft's own Test Movie, a browser's plug-in, or a
stand-alone player.
