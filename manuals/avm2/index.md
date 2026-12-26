# AVM2 Bytecode

What ActionScript 3.0 becomes in a movie: the instructions of the player's second machine, for movies from SWF 9
on. You need this to read what is in a movie without its source, to see what a line of code
really costs, or to write bytecode by hand.

## Chapters

1. [Code in a Movie](format.md): tags, blocks, bytes
2. [Listings](notation.md): bytecode as text
3. [The Machine](stack.md): stack, registers, constants, what is checked
4. [Names](names.md): namespaces, and how a name is found
5. [Objects and Members](objects.md): members, slots, arrays, loops over members, XML
6. [Operators and Types](operators.md): numbers, comparing, types, fast memory
7. [Jumps and Errors](flow.md): conditions, loops, `switch`, `try`
8. [Functions](functions.md): calls, parameters, functions as values
9. [Classes and Scripts](classes.md)
10. [All Instructions](instructions.md): the table

What the values and objects can do is in the manuals of
[the language](../as3-language/index.md) and of [its classes](../as3-classes/index.md). ActionScript 1.0 and 2.0 have
another machine, [AVM1](../avm1/index.md).
