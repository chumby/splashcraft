# Compiler messages

The commonest messages, what they mean and what to do. The compiler stops at the first syntax
error in a script; type errors are all listed.

## Syntax

| Message | Usual cause |
|---|---|
| `Syntax error.` | Something can't stand where it is: two expressions on a line without `;`, a label before a loop |
| `')' or ',' expected` | A bracket not closed, a comma missing between arguments, or an operator that doesn't exist (`in`, `add` from SWF 8) |
| `Statement block must be terminated by '}'` | A `{` without its `}`; the line is that of the block's start |
| `Unexpected '}' encountered` | One `}` too many |
| `String literal was not properly terminated` | A closing quote is missing, or the string goes over the end of the line |
| `Identifier expected` | A reserved word used as a name, or no name at all |
| `Expected a field name after '.' operator.` | Nothing, or a reserved word, after a dot |
| `Function name expected`, `Parameter name expected` | The same in a function's head |
| `Unterminated comment` | `/*` without `*/` |
| `'case' statements can only be used inside of a 'switch' statement` | Also said of `default` |
| `This exception clause is placed improperly.` | `catch` or `finally` without a `try` before it |

## Handlers and directives

| Message | Usual cause |
|---|---|
| `Statement must appear within on handler` | Loose code on a button |
| `Statement must appear within on/onClipEvent handler` | Loose code on a movie clip |
| `Mouse events are permitted only for button instances` | `on (...)` in a frame script |
| `Clip events are permitted only for movie clip instances` | `onClipEvent (...)` in a frame script or on a button |
| `Invalid mouse event specified.`, `Invalid clip event specified.` | A misspelt event |
| `Invalid key code.` | A key name `keyPress` doesn't know |
| `Malformed #include directive` | No double quotes round the name, or a semicolon after it |
| `Error opening include file ...: File not found.` | The path isn't relative to the document |

## Types

| Message | Usual cause |
|---|---|
| `Type mismatch in assignment statement: found ... where ... is required.` | A value of another type than declared; convert it or correct the type |
| `Type mismatch.` | The same in an argument |
| `The expression returned must match the function's return type.` | |
| `A return statement is required in this function.` | A result type but no `return`; declare `Void` if there is no result |
| `There is no method with the name '...'.` | Misspelt, or not in the declared class. For a method added to a prototype, leave out the type |
| `There is no property with the name '...'.` | The same for a property; the class isn't dynamic |
| `The member is private and cannot be accessed.` | Used from outside the class |
| `The class or interface '...' could not be loaded.` | No file of that name on the class path: a misspelt type, a missing `import`, or a missing class path in Publish Settings |
| `A variable may not be of type Void.` | |
| `The only type allowed for a for-in loop iterator is String.` | |

## Classes

| Message | Usual cause |
|---|---|
| `Classes may only be defined in external ActionScript 2.0 class scripts.` | `class` in a frame script; move it to its own file |
| `The class '...' needs to be defined in a file whose relative path is '....as'.` | The file's name or folder doesn't match the class's, capitals included |
| `Only one class or interface can be defined per ActionScript 2.0 .as file.` | |
| `This statement is not permitted in a class definition.` | Loose code in the class body, or an attribute that doesn't exist (`protected`) |
| `A class's instance variables may only be initialized to compile-time constant expressions.` | Move the assignment to the constructor |
| `The same member name may not be repeated more than once.` | A method defined twice, or a property and a `get` function of one name |
| `A constructor may not specify a return type.` | |
| `A class must have only one constructor.` | |
| `'this' is not accessible from this scope.` | `this` in a static method |
| `The class must implement method '...' from interface '...'.` | |
| `The implementation of the interface method doesn't match its definition.` | Other parameters or another result than in the interface |

## Warnings

Warnings don't stop the movie from being made. One worth heeding says that a block is longer than
32 KB, or a function longer than 64 KB. The bytecode can't jump further than that, and such a
script goes wrong when it plays: split it into functions or class files.

## Mistakes no message finds

- `=` for `==` in a condition.
- A name misspelt in a frame script, or on a value without a type.
- `private` members and type errors reached through brackets or untyped variables.
- Too many or too few arguments.
- A class used by its short name in a frame script without an `import`.
- A handler written `onpress` for `onPress`.
