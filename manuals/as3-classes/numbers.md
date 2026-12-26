# Numbers and Math

`Number` holds any number, with about 15 digits. `int` holds whole numbers from -2147483648 to
2147483647, `uint` from 0 to 4294967295. How they convert is in the language reference under
[Values and types](../as3-language/types.md).

## Number, int and uint

All three have the same methods.

| Method | Gives |
|---|---|
| `toString(radix:* = 10):String` | The number as text, in base 2 to 36 |
| `toFixed(digits:* = 0):String` | With this many decimals, 0 to 20; a half goes away from 0, so 2.5 gives 3 |
| `toPrecision(digits:* = 0):String` | Rounded to this many digits in all, 1 to 21; with an exponent if the whole part has more |
| `toExponential(digits:* = 0):String` | As `1.23e+3`, with this many decimals, 0 to 20; the rest is cut off, not rounded |
| `valueOf()` | The number itself |

```as3
trace((255).toString(16), (3.14159).toFixed(2), (1234.5).toExponential(2));
trace(int(3.9), int(-3.9), int("12px"), uint(-1));
trace(Number("12px"), Number(""), Number(null), Number(undefined));
```

```text?output
ff 3.14 1.23e+3
3 -3 0 4294967295
NaN 0 0 NaN
```

| Constant | Is |
|---|---|
| `int.MAX_VALUE`, `int.MIN_VALUE` | The largest and smallest `int` |
| `uint.MAX_VALUE`, `uint.MIN_VALUE` | The same for `uint`; the smallest is 0 |
| `Number.MAX_VALUE` | The largest number, about 1.8e+308 |
| `Number.MIN_VALUE` | The smallest number above 0, *not* the most negative one |
| `Number.NaN`, `Number.POSITIVE_INFINITY`, `Number.NEGATIVE_INFINITY` | Not a number; beyond the largest either way |

## Boolean

`true` or `false`, with `toString():String` and `valueOf():Boolean`. `Boolean(x)` converts: 0,
`NaN`, `null`, `undefined` and `""` are `false`, everything else is `true`, the text `"false"`
too.

## Math

Everything in it is static.

| Method | Gives |
|---|---|
| `Math.round(x:Number):Number` | The nearest whole number; a half goes up, so -2.5 gives -2 |
| `Math.floor(x:Number):Number`, `Math.ceil(x:Number):Number` | The next whole number down, up |
| `Math.abs(x:Number):Number` | `x` without its sign |
| `Math.min(...numbers):Number`, `Math.max(...numbers):Number` | The smallest, largest of any number of them |
| `Math.random():Number` | A random number from 0 up to, not including, 1 |
| `Math.sqrt(x:Number):Number`, `Math.pow(x:Number, y:Number):Number` | The square root; `x` to the power `y` |
| `Math.exp(x:Number):Number`, `Math.log(x:Number):Number` | e to the power `x`; the natural logarithm |
| `Math.sin(a:Number):Number`, `Math.cos(a:Number):Number`, `Math.tan(a:Number):Number` | Sine, cosine, tangent of an angle in radians |
| `Math.asin(x:Number):Number`, `Math.acos(x:Number):Number`, `Math.atan(x:Number):Number` | The angle that has this sine, cosine, tangent |
| `Math.atan2(y:Number, x:Number):Number` | The direction of a point from (0, 0); note the order |

Constants: `Math.PI`, `Math.E`, `Math.SQRT2`, `Math.SQRT1_2`, `Math.LN2`, `Math.LN10`,
`Math.LOG2E`, `Math.LOG10E`.

```as3
trace(Math.max(1, 5, 3), Math.round(-2.5), Math.pow(2, 10));

// A whole number from 1 to 6
var dice:int = int(Math.random() * 6) + 1;
trace(dice >= 1 && dice <= 6);

// Degrees and radians
var radians:Number = 90 * Math.PI / 180;
trace(Math.sin(radians));
trace(Math.round(Math.atan2(10, 10) * 180 / Math.PI));
```

```text?output
5 -2 1024
true
1
45
```
