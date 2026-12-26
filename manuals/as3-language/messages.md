# Compiler messages

The commonest messages by number, what they mean and what to do. Mend the first one first: a
missing bracket or import can cause dozens of others. `...` stands for a name or type.

## Names and types

| Number | Message | Usual cause |
|---|---|---|
| 1046 | `Type was not found or was not a compile-time constant: ...` | A missing `import`, a misspelt class, a class not in the source path; also a symbol of that name not exported for ActionScript |
| 1067 | `Implicit coercion of a value of type ... to an unrelated type ...` | A value of the wrong type; convert it |
| 1118 | `Implicit coercion of a value with static type ... to a possibly unrelated type ...` | The type is too general: cast it, as in `Ship(parent)` |
| 1119 | `Access of possibly undefined property ... through a reference with static type ...` | Misspelt, or not in the declared class. For your own members of a parent or a clip, cast it |
| 1061 | `Call to a possibly undefined method ... through a reference with static type ...` | The same for a method |
| 1120 | `Access of undefined property ...` | A name nothing declares: misspelt, `var` forgotten, or an instance without its name |
| 1180 | `Call to a possibly undefined method ...` | A function nothing declares; or a class without its `import` |
| 1178 | `Attempted access of inaccessible property ... through a reference with static type ...` | It is `private`, `protected` or `internal` |
| 1195 | `Attempted access of inaccessible method ... through a reference with static type ...` | The same for a method; or a getter called with parentheses |
| 1172 | `Definition ... could not be found.` | An `import` of something that isn't there |
| 1202 | `Access of undefined property ... in package ...` | A misspelt name after a package |
| 1176 | `Comparison between a value with static type ... and a possibly unrelated type ...` | The two can never be equal |
| 1136 | `Incorrect number of arguments.  Expected ...` | Too few |
| 1137 | `Incorrect number of arguments.  Expected no more than ...` | Too many |
| 1059 | `Property is read-only.` | There is a getter but no setter, as for `parent` or `mouseX` |
| 1049 | `Illegal assignment to a variable specified as constant.` | Use `var`, or don't assign |
| 1151 | `A conflict exists with definition ... in namespace ...` | Declared twice; on a timeline, perhaps on another frame, or as an instance's name |
| 1152 | `A conflict exists with inherited definition ... in namespace ...` | The name is taken in the class this one extends, such as `name` or `x` |
| 1000 | `Ambiguous reference to ...` | Two definitions of the name can be seen; write the full name |

## Syntax

| Number | Message | Usual cause |
|---|---|---|
| 1084 | `Syntax error: expecting ... before ...` | A bracket or word missing just before the place shown; `rightbrace before end of program` means an unclosed `{`. Also a reserved word used as a name |
| 1086 | `Syntax error: expecting semicolon before ...` | Two statements on a line, or a misspelt keyword |
| 1083 | `Syntax error: ... is unexpected.` | Something can't stand there |
| 1087 | `Syntax error: extra characters found after end of program.` | One `}` too many |
| 1093 | `Syntax error.` | A character the language doesn't use, such as `#` |
| 1095 | `Syntax error: A string literal must be terminated before the line break.` | A closing quote is missing |
| 1100 | `Syntax error: XML does not have matching begin and end tags.` | A tag isn't closed; or `<` where none was meant |
| 1073 | `Syntax error: expecting a catch or a finally clause.` | A `try` alone |
| 1196 | `Syntax error: expecting an expression after the throw.` | The value isn't on the same line |

## Functions

| Number | Message | Usual cause |
|---|---|---|
| 1021 | `Duplicate function definition.` | Two functions of one name; on a timeline, perhaps on another frame |
| 1047 | `Parameter initializer unknown or is not a compile-time constant.` | A default value has to be a constant; use `null` |
| 1138 | `Required parameters are not permitted after optional parameters.` | Put those with a default last |
| 1170 | `Function does not return a value.` | Some way through it has no `return`; or the result type should be `void` |
| 1042 | `The this keyword can not be used in static methods. ...` | |

## Classes

| Number | Message | Usual cause |
|---|---|---|
| 5001 | `The name of package '...' does not reflect the location of this file. ...` | The folder and the `package` line differ |
| 5006 | `An ActionScript file can not have more than one externally visible definition: ...` | Two definitions in the package block; put one in a file of its own, or outside the block |
| 5008 | `The name of definition '...' does not reflect the location of this file. ...` | The file's name and the class's differ |
| 1017 | `The definition of base class ... was not found.` | A missing `import`, or misspelt |
| 1020 | `Method marked override must override another method.` | Misspelt, or not in the other class |
| 1024 | `Overriding a function that is not marked for override.` | Write `override`, or choose another name |
| 1023 | `Incompatible override.` | Parameters, result or access differ from the other class's |
| 1025 | `Cannot redefine a final method.` | |
| 1044 | `Interface method ... in namespace ... not implemented by class ...` | Missing, or not `public` |
| 1144 | `Interface method ... in namespace ... is implemented with an incompatible signature in class ...` | |
| 1053 | `Accessor types must match.` | The getter's result and the setter's parameter differ in type |
| 1131 | `Classes must not be nested.` | A class in a frame script, or a missing `}` before it |
| 1037 | `Packages cannot be nested.` | A class file's text in a frame script or an included file |
| 1013, 1114 | `The private attribute may be used only on class property definitions.`, `The public attribute can only be used inside a package.` | An attribute in a frame script; or a missing or extra brace above |
| 1153 | `A constructor can only be declared public.` | |
| 1203 | `No default constructor found in base class ...` | Call `super(...)` with what it needs |

## Warnings

These don't stop the movie from being made.

| Number | Message | |
|---|---|---|
| 1090 | `Migration issue: The ... is not triggered automatically ...` | An old handler's name; add a listener |
| 1058 | `Migration issue: The property ... is no longer supported. ...` | An ActionScript 2.0 name, with the new one |
| 1092 | `Negative value used where a uint (non-negative) value is expected.` | |
| 1098 | `Illogical comparison with NaN.  This statement always evaluates to false.` | Use `isNaN()` |
| 1100 | `Assignment within conditional.  Did you mean == instead of =?` | |
| 1102 | `null used where a ... value was expected.` | Numbers and `Boolean` can't be `null` |
| 1106 | `Empty statement found where block of code expected. ...` | A `;` right after `if (...)` |
| 1110 | `The constant was not initialized.` | |
| 1112 | `Array(x) behaves the same as new Array(x). ...` | Use `x as Array` |
| 3590 | `... used where a Boolean value was expected. ...` | Write the comparison out, or `Boolean(...)` |

Warnings and errors are numbered separately, so 1100 is one thing as an error and another as a
warning.

## Mistakes no message finds

- A misspelt event type written as a text.
- A listener with the wrong parameters: it fails when the event comes.
- Names and types behind `Object`, `*`, `Function` and brackets.
- A class only named in a text for `getDefinitionByName()`, and therefore not in the movie.
- `this.x = x` with the `this.` left out.
- Listeners and timers that are never removed.
