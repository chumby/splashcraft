# Grammar

The syntax in short form. `[ ]` marks what can be left out, `{ }` what can be repeated any
number of times, `|` a choice; characters in quotes stand for themselves. Names, literals and
semicolons are as in [Lexical structure](lexical.md).

## Files and scripts

```text
class-file     = { package } { directive }
package        = "package" [ dotted ] "{" { directive } "}"
frame-script   = { directive }

directive      = import | include | use | xml-default | conditional | metadata
               | definition | statement
import         = "import" dotted [ "." "*" ] ";"
include        = "include" string ";"
use            = "use" "namespace" name { "," name } ";"
xml-default    = "default" "xml" "namespace" "=" expression ";"
conditional    = name "::" name ( block | definition )
metadata       = "[" name [ "(" [ entry { "," entry } ] ")" ] "]"
entry          = [ name "=" ] literal
dotted         = name { "." name }
```

## Definitions

```text
definition     = { attribute } ( class | interface | function | variables ";" | namespace ";" )
attribute      = "public" | "private" | "protected" | "internal" | "static" | "final"
               | "override" | "dynamic" | "native" | name

class          = "class" name [ "extends" type ] [ "implements" type { "," type } ]
                 "{" { directive } "}"
interface      = "interface" name [ "extends" type { "," type } ] "{" { signature ";" } "}"
signature      = "function" [ "get" | "set" ] name parameters [ ":" result ]
namespace      = "namespace" name [ "=" ( string | name ) ]

function       = "function" [ "get" | "set" ] name parameters [ ":" result ] block
parameters     = "(" [ parameter { "," parameter } [ "," rest ] | rest ] ")"
parameter      = name [ ":" type ] [ "=" expression ]
rest           = "..." name
variables      = ( "var" | "const" ) variable { "," variable }
variable       = name [ ":" type ] [ "=" expression ]

type           = "*" | dotted [ ".<" type ">" ]
result         = "void" | type
```

## Statements

```text
statement      = block | ";"
               | expressions ";"
               | "super" arguments ";"
               | name ":" statement
               | "if" "(" expressions ")" statement [ "else" statement ]
               | "switch" "(" expressions ")" "{" { case } "}"
               | "while" "(" expressions ")" statement
               | "do" statement "while" "(" expressions ")" ";"
               | "for" "(" [ variables | expressions ] ";" [ expressions ] ";"
                 [ expressions ] ")" statement
               | "for" [ "each" ] "(" ( "var" name [ ":" type ] | reference )
                 "in" expressions ")" statement
               | "break" [ name ] ";" | "continue" [ name ] ";"
               | "return" [ expressions ] ";"
               | "throw" expressions ";"
               | "try" block { "catch" "(" parameter ")" block } [ "finally" block ]
               | "with" "(" expressions ")" statement
block          = "{" { directive } "}"
case           = ( "case" expressions | "default" ) ":" { directive }
```

## Expressions

```text
expressions    = expression { "," expression }
expression     = conditional-expression | reference assign expression
assign         = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | ">>>="
               | "&=" | "^=" | "|=" | "&&=" | "||="
conditional-expression
               = binary [ "?" expression ":" expression ]
binary         = unary { operator unary }
unary          = { "-" | "+" | "!" | "~" | "++" | "--" | "typeof" | "void" | "delete" } postfix
postfix        = primary { access } [ "++" | "--" ]
access         = "." property | "[" expressions "]" | arguments
               | ".." property | "." "(" expressions ")" | ".<" type ">"
property       = [ "@" ] [ ( name | "*" ) "::" ] ( name | "*" | "[" expressions "]" )
arguments      = "(" [ expressions ] ")"
reference      = name | postfix access

primary        = name [ "::" name ] | literal | "this" | "super" | "(" expressions ")"
               | "new" primary [ arguments ]
               | "new" "<" type ">" "[" [ expressions ] "]"
               | "function" [ name ] parameters [ ":" result ] block
literal        = number | string | regexp | xml | "true" | "false" | "null"
               | "[" [ [ expression ] { "," [ expression ] } ] "]"
               | "{" [ field { "," field } ] "}"
field          = ( name | string | number ) ":" expression
```

The operators in `binary` bind as the table under [Operators](operators.md#precedence) says.
