# Grammar

The syntax in short form. `[ ]` marks what can be left out, `{ }` what can be repeated any
number of times, `|` a choice; characters in quotes stand for themselves. Names, literals and
semicolons are as in [Lexical structure](lexical.md).

## Scripts

```text
frame-script   = { statement | import | include | initclip }
button-script  = { on-handler }
clip-script    = { on-handler | clip-handler }
class-file     = { import | include } ( class | interface ) { import | include }

include        = "#include" string end-of-line
initclip       = "#initclip" [ number ] end-of-line { statement } "#endinitclip"
import         = "import" name { "." name } [ "." "*" ] ";"

on-handler     = "on" "(" on-event { "," on-event } ")" block
on-event       = "press" | "release" | "releaseOutside" | "rollOver" | "rollOut"
               | "dragOver" | "dragOut" | "keyPress" string
clip-handler   = "onClipEvent" "(" clip-event { "," clip-event } ")" block
clip-event     = "load" | "unload" | "enterFrame" | "mouseDown" | "mouseUp" | "mouseMove"
               | "keyDown" | "keyUp" | "data"
```

## Classes

```text
class          = [ "intrinsic" ] [ "dynamic" ] "class" type
                 [ "extends" type ] [ "implements" type { "," type } ]
                 "{" { member } "}"
interface      = "interface" type [ "extends" type { "," type } ] "{" { signature ";" } "}"
member         = { attribute } ( variables ";" | method )
attribute      = "public" | "private" | "static"
method         = "function" [ "get" | "set" ] name parameters [ ":" type ] block
signature      = "function" [ "get" | "set" ] name parameters [ ":" type ]
type           = name { "." name }
```

## Statements

```text
statement      = block | ";"
               | variables ";"
               | function
               | expression ";"
               | "if" "(" expression ")" statement [ "else" statement ]
               | "switch" "(" expression ")" "{" { case } "}"
               | "while" "(" expression ")" statement
               | "do" statement "while" "(" expression ")" ";"
               | "for" "(" [ variables | list ] ";" [ list ] ";" [ list ] ")" statement
               | "for" "(" ( "var" name [ ":" type ] | reference ) "in" expression ")" statement
               | "break" ";" | "continue" ";"
               | "return" [ expression ] ";"
               | "throw" expression ";"
               | "try" block { "catch" "(" name [ ":" type ] ")" block } [ "finally" block ]
               | "with" "(" expression ")" statement
               | "tellTarget" "(" expression ")" statement
               | "ifFrameLoaded" "(" [ expression "," ] expression ")" statement
block          = "{" { statement } "}"
case           = ( "case" expression | "default" ) ":" { statement }
variables      = "var" variable { "," variable }
variable       = name [ ":" type ] [ "=" expression ]
function       = "function" name parameters [ ":" type ] block
parameters     = "(" [ parameter { "," parameter } ] ")"
parameter      = name [ ":" type ]
```

## Expressions

```text
list           = expression { "," expression }
expression     = conditional | reference assign expression
assign         = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | ">>>="
               | "&=" | "^=" | "|="
conditional    = binary [ "?" expression ":" expression ]
binary         = unary { operator unary }
unary          = { "-" | "+" | "!" | "~" | "++" | "--" | "typeof" | "void" | "delete" } postfix
postfix        = primary { "." name | "[" expression "]" | arguments } [ "++" | "--" ]
primary        = name | "this" | "super" | number | string
               | "true" | "false" | "null" | "undefined"
               | "[" [ expression { "," expression } ] "]"
               | "{" [ field { "," field } ] "}"
               | "function" parameters [ ":" type ] block
               | "new" reference [ arguments ]
               | "(" list ")"
field          = ( name | string ) ":" expression
arguments      = "(" [ expression { "," expression } ] ")"
reference      = name | postfix "." name | postfix "[" expression "]"
```

The binary operators, with how tightly they bind, are in the table under
[Precedence](operators.md#precedence).
