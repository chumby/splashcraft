# Jumps and Blocks

## Conditions

| Action | Does |
|---|---|
| `Jump label` | Goes on there |
| `If label` | `condition →` Goes there if the condition is true, else on to the next action |
| `End` | Ends the script or the function |

A compiler asks for the opposite, so that it can jump over what isn't to be done. This is
`if (a > 3) trace("big"); else trace("small");`:

```avm1
  Push "a", 5
  SetVariable
  Push "a"
  GetVariable
  Push 3
  Greater
  Not
  If Else
  Push "big"
  Trace
  Jump Done
Else:
  Push "small"
  Trace
Done:
```

```text?output
big
```

In bytes a jump is a distance. Listings count it for you.

### and, or

`a && b` keeps the first value if it is false, and else takes the second. So the first is there twice:
once for `If`, once as the result.

```avm1
  Push 0
  PushDuplicate
  Not
  If Done        ; the first is false: it is the result
  Pop
  Push "second"
Done:
  Trace
```

```text?output
0
```

For `a || b` it is the same without `Not`.

## Loops

A `for` or `while` asks at its beginning and jumps back at its end; `break` is a jump behind it. This
is `for (var i = 0; i < 3; i++) trace(i);`:

```avm1
  Push "i", 0
  DefineLocal
Loop:
  Push "i"
  GetVariable
  Push 3
  Less2
  Not
  If Done
  Push "i"
  GetVariable
  Trace
  Push "i", "i"
  GetVariable
  Increment
  SetVariable
  Jump Loop
Done:
```

```text?output
0
1
2
```

A `switch` puts its value into register 0 and compares it with each case by `StrictEquals`; then come
the parts, one after the other. `for..in` is in
[Variables and Objects](variables.md#all-members-of-an-object).

A script that runs for more than 15 seconds is stopped by the player, after asking the user.

## With

`With` takes an object. In its block names are looked for in that object first:

```avm1
  Push "x", 7, 1
  InitObject
  With {
    Push "x"
    GetVariable
    Trace
  }
```

```text?output
7
```

## Errors

`Throw` takes a value and ends all that runs, up to a `Try` around it. Its block is followed by
one for `catch`, one for `finally`, or both:

```avm1
  Try catch="e" {
    Push "broken"
    Throw
    Push "never"
    Trace
  } catch {
    Push "caught ", "e"
    GetVariable
    Add2
    Trace
  } finally {
    Push "done"
    Trace
  }
```

```text?output
caught broken
done
```

What is caught gets into a variable, `catch="e"`, or into a register, `catch=r1`. An error that nobody
catches ends the script; the movie goes on.

AVM1 itself throws nothing: calling a function that isn't there, or a member of `undefined`, just gives
`undefined`.
