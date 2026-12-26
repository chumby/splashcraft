# Operators

## Numbers

| Action | Does |
|---|---|
| `Add` | `a, b → a + b`, always of numbers |
| `Subtract` | `a, b → a - b` |
| `Multiply` | `a, b → a * b` |
| `Divide` | `a, b → a / b`. In SWF 4 a division by 0 gives the text `#ERROR#` |
| `Modulo` | `a, b → a % b` |
| `Increment`, `Decrement` | `a → a + 1`, `a → a - 1` |
| `Add2` | `a, b → a + b`: joins texts if one of them is a text |

There is no action to change the sign: for `-a` the compiler subtracts from 0.

```avm1
  Push "1", 2
  Add
  Trace
  Push "1", 2
  Add2
  Trace
```

```text?output
3
12
```

Several actions are there twice. The first of each pair is from SWF 4, which had only texts and numbers; the
second, with a `2` in its name, came with SWF 5 and follows the rules of ActionScript today.

## Comparing

| Action | Gives |
|---|---|
| `Equals2` | `a, b → a == b` |
| `StrictEquals` | `a, b → a === b` |
| `Less2` | `a, b → a < b` |
| `Greater` | `a, b → a > b` |
| `Equals`, `Less` | `a == b`, `a < b` as numbers |
| `StringEquals`, `StringLess`, `StringGreater` | The same as texts: `eq`, `lt`, `gt` |

There are none for the rest: `a != b` is `Equals2` and `Not`, and `a <= b` is `Greater` and `Not`. In movies for
SWF 5, which don't have `Greater`, `a > b` is `Less2` with the two in the other order.

```avm1
  Push "10", "9"
  Less2
  Trace
  Push "10", "9"
  Less
  Trace
```

```text?output
true
false
```

## Logic

| Action | Gives |
|---|---|
| `Not` | `a → !a` |
| `And`, `Or` | `a, b → a and b`, `a, b → a or b`: always `true` or `false` |

`&&` and `||` are not `And` and `Or`: these need both values, while `&&` must leave out the second when the
first decides. The compiler makes [jumps](flow.md#conditions) of them.

## Bits

They work on whole numbers of 32 bits:

| Action | Gives |
|---|---|
| `BitAnd`, `BitOr`, `BitXor` | `a & b`, a or b, `a ^ b` |
| `BitLShift`, `BitRShift` | `a << b`, `a >> b` |
| `BitURShift` | `a >>> b`. In SWF 8 and 9 the result has a sign all the same |

`~a` is `BitXor` with 4294967295, which has all bits set.

```avm1
  Push 12, 10
  BitAnd
  Trace
  Push -1, 0
  BitURShift
  Trace
```

```text?output
8
-1
```

## Texts

These are the text functions of SWF 4. Later scripts use the class `String`.

| Action | Does |
|---|---|
| `StringAdd` | `a, b → a + b` as texts: `add` |
| `StringLength` | `text → how long`: `length()` |
| `StringExtract` | `text, start, count → part`: `substring()`. The first letter is 1 |
| `CharToAscii` | `text → code` of its first letter: `ord()` |
| `AsciiToChar` | `code → text`: `chr()` |
| `MBStringLength`, `MBStringExtract`, `MBCharToAscii`, `MBAsciiToChar` | The same for letters of several bytes, which only makes a difference before SWF 6 |

```avm1
  Push "bytecode", 5, 4
  StringExtract
  Trace
  Push "A"
  CharToAscii
  Trace
```

```text?output
code
65
```

## Others

| Action | Does |
|---|---|
| `RandomNumber` | `n → whole number` from 0 to n - 1 |
| `GetTime` | `→ milliseconds` since the movie began |
| `Trace` | `value →` Writes it to the Output panel |
