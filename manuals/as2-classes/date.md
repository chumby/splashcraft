# Date

A point in time, kept as milliseconds since the start of 1970 in universal time (UTC). It is
shown in the time zone of the user's computer.

```as
var d = new Date(2011, 0, 31, 13, 5);
trace(d.getFullYear() + "-" + (d.getMonth() + 1) + "-" + d.getDate());
trace(d.getHours() + ":" + d.getMinutes());
```

```text?output
2011-1-31
13:5
```

Months are numbered from 0 (January) to 11. Days of the month start at 1.

## Making one

| Form | Is |
|---|---|
| `new Date()` | Now, by the user's clock |
| `new Date(year, month, [day], [hour], [minute], [second], [millisecond])` | That time; a year from 0 to 99 means 1900 to 1999 |
| `new Date(milliseconds)` | That long after the start of 1970, UTC |
| `Date.UTC(year, month, [day], [hour], [minute], [second], [millisecond]):Number` | The milliseconds for a time given in UTC (static) |

`Date()` without `new` gives the present time as text. A date can't be read from text; take the
text apart with `split()`.

## Reading

| Method | Gives | |
|---|---|---|
| `getFullYear()` | The year | 2011 |
| `getMonth()` | The month | 0 to 11 |
| `getDate()` | The day of the month | 1 to 31 |
| `getDay()` | The day of the week | 0 (Sunday) to 6 |
| `getHours()` | The hour | 0 to 23 |
| `getMinutes()`, `getSeconds()` | Minutes, seconds | 0 to 59 |
| `getMilliseconds()` | Milliseconds | 0 to 999 |
| `getTime()`, `valueOf()` | Milliseconds since 1970 | |
| `getTimezoneOffset()` | Minutes from local time to UTC; positive west of Greenwich | |
| `getYear()` | The year less 1900; use `getFullYear()` | 111 |
| `toString()` | All of it as text | |

The same in universal time: `getUTCFullYear()`, `getUTCMonth()`, `getUTCDate()`, `getUTCDay()`,
`getUTCHours()`, `getUTCMinutes()`, `getUTCSeconds()`, `getUTCMilliseconds()`, `getUTCYear()`.

## Setting

Each changes the date and gives the new time in milliseconds. The further parameters can be left
out.

| Method |
|---|
| `setFullYear(year, [month], [day])` |
| `setMonth(month, [day])` |
| `setDate(day)` |
| `setHours(hour, [minute], [second], [millisecond])` |
| `setMinutes(minute, [second], [millisecond])` |
| `setSeconds(second, [millisecond])` |
| `setMilliseconds(millisecond)` |
| `setTime(milliseconds)` |
| `setYear(year)` |

In universal time: `setUTCFullYear()`, `setUTCMonth()`, `setUTCDate()`, `setUTCHours()`,
`setUTCMinutes()`, `setUTCSeconds()`, `setUTCMilliseconds()`.

A value that is too large runs over into the next unit. That makes calculating simple, with one
trap:

```as
var d = new Date(2011, 0, 31);
d.setDate(d.getDate() + 1);
trace(d.getMonth() + " " + d.getDate());

// The last day of February
trace(new Date(2012, 2, 0).getDate());

// 31 January and one month: there is no 31 February
var e = new Date(2011, 0, 31);
e.setMonth(1);
trace(e.getMonth() + " " + e.getDate());
```

```text?output
1 1
29
2 3
```

## Differences

Subtracting two dates gives milliseconds. A day has 86,400,000 of them, except when the clocks
change, so round:

```as
var from = new Date(2011, 0, 1), to = new Date(2011, 2, 1);
trace(Math.round((to - from) / 86400000) + " days");
```

```text?output
59 days
```

For measuring how long something takes, [`getTimer()`](functions.md#time) is simpler.
