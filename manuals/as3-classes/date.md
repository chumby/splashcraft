# Date

A point in time, kept as milliseconds since the start of 1970 in universal time (UTC), and shown
in the time zone of the user's computer.

```as3
var d:Date = new Date(2011, 0, 31, 13, 5);
trace(d.fullYear, d.month, d.date, d.day);
trace(d.hours, d.minutes);
trace(d.toDateString());
```

```text?output
2011 0 31 1
13 5
Mon Jan 31 2011
```

Months are numbered from 0 (January) to 11, days of the week from 0 (Sunday) to 6. Days of the
month start at 1.

## Making one

| Form | Is |
|---|---|
| `new Date()` | Now |
| `Date()`, without `new` | Not a date but a text: now, as `toString()` gives it. What is in the parentheses doesn't count |
| `new Date(year, month, day, hour, minute, second, millisecond)` | That time; all from the day on can be left out. A year from 0 to 99 means 1900 to 1999 |
| `new Date(milliseconds)` | That long after the start of 1970, UTC |
| `new Date("2011/01/31")` | Read from a text; see below |
| `Date.UTC(year:*, month:*, day:* = 1, hour:* = 0, minute:* = 0, second:* = 0, millisecond:* = 0):Number` | The milliseconds for a time given in UTC (static) |
| `Date.parse(text:*):Number` | The milliseconds for a text, or `NaN` (static) |

The texts understood are those `toString()` gives, `"01/31/2011"`, `"2011/01/31"` and
`"Jan 31 2011"`, with a time such as `13:05:00` and a zone such as `GMT+0100` if you like. Dates
like `2011-01-31` are not. A text that can't be read gives a date whose `time` is `NaN`.

## Properties

| Property | Is | In UTC |
|---|---|---|
| `fullYear:Number` | The year | `fullYearUTC` |
| `month:Number` | 0 to 11 | `monthUTC` |
| `date:Number` | The day of the month, 1 to 31 | `dateUTC` |
| `day:Number` | The day of the week (read only) | `dayUTC` |
| `hours:Number` | 0 to 23 | `hoursUTC` |
| `minutes:Number`, `seconds:Number` | 0 to 59 | `minutesUTC`, `secondsUTC` |
| `milliseconds:Number` | 0 to 999 | `millisecondsUTC` |
| `time:Number` | All of it in milliseconds | |
| `timezoneOffset:Number` | Minutes from local time to UTC (read only) | |

All but the read-only ones can be set. A value that is too large runs over into the next unit:

```as3
var d:Date = new Date(2011, 0, 31);
d.date += 1;
trace(d.month, d.date);

// 31 January and one month: there is no 31 February
var e:Date = new Date(2011, 0, 31);
e.month++;
trace(e.month, e.date);

// The last day of February 2012
trace(new Date(2012, 2, 0).date);

var days:Number = (new Date(2011, 2, 1).time - new Date(2011, 0, 1).time) / 86400000;
trace(Math.round(days));
```

```text?output
1 1
2 3
29
59
```

## Methods

The older methods do the same as the properties:

- `getFullYear()`, `getMonth()`, `getDate()`, `getDay()`, `getHours()`, `getMinutes()`,
  `getSeconds()`, `getMilliseconds()`, `getTime()`, `getTimezoneOffset()`;
- `getUTCFullYear()`, `getUTCMonth()`, `getUTCDate()`, `getUTCDay()`, `getUTCHours()`,
  `getUTCMinutes()`, `getUTCSeconds()`, `getUTCMilliseconds()`;
- `setFullYear(year, month, day)`, `setMonth(month, day)`, `setDate(day)`,
  `setHours(hour, minute, second, millisecond)`, `setMinutes(minute, second, millisecond)`,
  `setSeconds(second, millisecond)`, `setMilliseconds(millisecond)`, `setTime(milliseconds)`,
  which set several at once and give the new time;
- `setUTCFullYear()`, `setUTCMonth()`, `setUTCDate()`, `setUTCHours()`, `setUTCMinutes()`,
  `setUTCSeconds()`, `setUTCMilliseconds()`.

As text:

| Method | Gives |
|---|---|
| `toString():String` | Date, time and zone |
| `toDateString():String`, `toTimeString():String` | Only the date, only the time |
| `toLocaleString():String`, `toLocaleDateString():String`, `toLocaleTimeString():String` | The same with the hours as AM and PM; not in the user's language |
| `toUTCString():String` | In universal time |
| `valueOf():Number` | The milliseconds, so dates can be subtracted and compared |

```as3
trace(new Date(2011, 0, 31, 13, 5).toLocaleString());
```

```text?output
Mon Jan 31 2011 01:05:00 PM
```
