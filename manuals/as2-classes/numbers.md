# Number, Boolean and Math

## Number

All numbers are of one kind, 64-bit floating point. `Number(x)` converts to one.

```as
trace(Number("12") + 1);
trace(Number("0x1F") + " " + Number("12px") + " " + Number(""));
trace((255).toString(16) + " " + (5).toString(2));
```

```text?output
13
31 NaN NaN
ff 101
```

| Member | Is |
|---|---|
| `toString([radix:Number]):String` | The number as text, in base 2 to 36; 10 if not given |
| `valueOf():Number` | The number itself |
| `Number.MAX_VALUE` | The largest number, about 1.8e+308 (static, as all below) |
| `Number.MIN_VALUE` | The smallest above 0, about 4.9e-324 |
| `Number.NaN` | Not a number |
| `Number.POSITIVE_INFINITY`, `Number.NEGATIVE_INFINITY` | Beyond the largest either way |

A number written in a script needs parentheses, or a space, before the dot. There is no method for
a fixed count of decimals. For two of them:

```as
function money(n:Number):String {
  var cents = String(Math.round(n * 100));
  while (cents.length < 3) cents = "0" + cents;
  return cents.substr(0, cents.length - 2) + "." + cents.substr(-2);
}
trace(money(3.14159) + " " + money(5) + " " + money(0.5));
```

```text?output
3.14 5.00 0.50
```

(It is for amounts of 0 and up.)

## Boolean

`true` or `false`. `Boolean(x)` converts.

| Member | Is |
|---|---|
| `toString():String` | `"true"` or `"false"` |
| `valueOf():Boolean` | The value itself |

`new Boolean(false)` makes an object, and an object counts as true in a condition. Leave out
`new`.

```as
trace(Boolean(0) + " " + Boolean("text"));
trace(new Boolean(false) ? "counts as true" : "counts as false");
```

```text?output
false true
counts as true
```

## Math

Everything in it is static; there is no `new Math()`.

| Method | Gives |
|---|---|
| `Math.round(x:Number):Number` | The nearest whole number; a half goes up, so -2.5 gives -2 |
| `Math.floor(x:Number):Number` | The next whole number down |
| `Math.ceil(x:Number):Number` | The next whole number up |
| `Math.abs(x:Number):Number` | `x` without its sign |
| `Math.min(a:Number, b:Number):Number`, `Math.max(a:Number, b:Number):Number` | The smaller, larger of two (not more) |
| `Math.random():Number` | A random number from 0 up to, not including, 1 |
| `Math.sqrt(x:Number):Number` | The square root; `NaN` below 0 |
| `Math.pow(x:Number, y:Number):Number` | `x` to the power `y` |
| `Math.exp(x:Number):Number`, `Math.log(x:Number):Number` | e to the power `x`; the natural logarithm |
| `Math.sin(a:Number):Number`, `Math.cos(a:Number):Number`, `Math.tan(a:Number):Number` | Sine, cosine, tangent of an angle in radians |
| `Math.asin(x:Number):Number`, `Math.acos(x:Number):Number`, `Math.atan(x:Number):Number` | The angle, in radians, that has this sine, cosine, tangent |
| `Math.atan2(y:Number, x:Number):Number` | The direction of the point (`x`, `y`) from (0, 0); note the order |

| Constant | Value |
|---|---|
| `Math.PI` | 3.14159265358979 |
| `Math.E` | 2.71828182845905 |
| `Math.SQRT2`, `Math.SQRT1_2` | The square roots of 2 and of 1/2 |
| `Math.LN2`, `Math.LN10` | The natural logarithms of 2 and 10 |
| `Math.LOG2E`, `Math.LOG10E` | The logarithms of e in base 2 and 10 |

```as
trace(Math.floor(-2.5) + " " + Math.ceil(-2.5) + " " + Math.round(-2.5));
trace(Math.pow(2, 10) + " " + Math.sqrt(-1));

// A whole number from 1 to 6
var dice = Math.floor(Math.random() * 6) + 1;
trace(dice >= 1 && dice <= 6);
```

```text?output
-3 -2 -2
1024 NaN
true
```

Clips turn in degrees, these functions count in radians. To convert, multiply by `Math.PI / 180`,
or by `180 / Math.PI` for the way back:

```as
// The angle from (0, 0) to (10, 10), in degrees
trace(Math.atan2(10, 10) * 180 / Math.PI);
```

```text?output
45
```

On the stage `y` grows downwards, so angles grow clockwise, as `_rotation` does.
