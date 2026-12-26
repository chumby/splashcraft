# Numbers, Dates and Words of Other Languages

`flash.globalization` (10.1) writes and reads numbers, amounts of money and dates as people of a
country are used to, and sorts their words.

A *locale* is a language and a country: `"en-US"`, `"de-CH"`. `LocaleID.DEFAULT`, `"i-default"`, is
the user's own. What the classes know comes from the computer, so the same movie can write a little
differently elsewhere. SplashCraft's own player knows 26 locales on every computer, takes `en-US`
for the user's, and writes time zones as `GMT-08:00`.

Nothing here throws an error for a locale or a pattern it can't use. Each class says in
`lastOperationStatus` how the last call went, one of `LastOperationStatus`:

| Constant | |
|---|---|
| `NO_ERROR` | |
| `USING_FALLBACK_WARNING`, `USING_DEFAULT_WARNING` | The country isn't known, only the language; not even that |
| `PARSE_ERROR` | No number could be read |
| `PATTERN_SYNTAX_ERROR` | The pattern isn't one |
| `ILLEGAL_ARGUMENT_ERROR`, `INVALID_ATTR_VALUE` | A value that isn't allowed; the old one stays |
| `UNSUPPORTED_ERROR`, `PLATFORM_API_FAILED`, `ERROR_CODE_UNKNOWN` | The computer can't do it |
| `BUFFER_OVERFLOW_ERROR`, `INDEX_OUT_OF_BOUNDS_ERROR`, `MEMORY_ALLOCATION_ERROR`, `NUMBER_OVERFLOW_ERROR`, `INVALID_CHAR_FOUND`, `TRUNCATED_CHAR_FOUND`, `UNEXPECTED_TOKEN` | Rare |

All but `LocaleID` have `requestedLocaleIDName:String`, what you asked for,
`actualLocaleIDName:String`, what you got, and the static `getAvailableLocaleIDNames():Vector.<String>`.

## NumberFormatter

```as3
import flash.globalization.NumberFormatter;

var german:NumberFormatter = new NumberFormatter("de-DE");
trace(german.formatNumber(1234567.891));
trace(german.parseNumber("1.234,5"));
german.fractionalDigits = 2;
german.trailingZeros = true;
trace(german.formatInt(-20));
```

```text?output
1.234.567,891
1234.5
-20,00
```

| Member | Is |
|---|---|
| `new NumberFormatter(requestedLocaleIDName:String)` | |
| `formatNumber(value:Number):String`, `formatInt(value:int):String`, `formatUint(value:uint):String` | The number as text. A half goes to the even digit |
| `parseNumber(parseString:String):Number` | A text as number; `NaN` if there is anything else in it |
| `parse(parseString:String):NumberParseResult` | The first number in a text: `value:Number`, `startIndex:int`, `endIndex:int` |
| `decimalSeparator:String`, `groupingSeparator:String` | `"."` and `","` for `en-US` |
| `useGrouping:Boolean` | Whether thousands are separated |
| `groupingPattern:String` | How many digits go together, from the right: `"3;*"`, in India `"3;2;*"`. `*` repeats the last |
| `fractionalDigits:int`, `trailingZeros:Boolean` | At most this many places; whether always so many |
| `leadingZero:Boolean` | `0.5` or `.5` |
| `negativeNumberFormat:uint`, `negativeSymbol:String` | 0 to 4: `(1)`, `-1`, `- 1`, `1-`, `1 -` |
| `digitsType:uint` | One of `NationalDigitsType` |

`NationalDigitsType` has the character code of the digit 0 in each script: `EUROPEAN` (48),
`ARABIC_INDIC`, `EXTENDED_ARABIC_INDIC`, `BALINESE`, `BENGALI`, `CHAM`, `DEVANAGARI`, `FULL_WIDTH`,
`GUJARATI`, `GURMUKHI`, `KANNADA`, `KAYAH_LI`, `KHMER`, `LAO`, `LEPCHA`, `LIMBU`, `MALAYALAM`,
`MONGOLIAN`, `MYANMAR`, `MYANMAR_SHAN`, `NEW_TAI_LUE`, `NKO`, `OL_CHIKI`, `ORIYA`, `OSMANYA`,
`SAURASHTRA`, `SUNDANESE`, `TAMIL`, `TELUGU`, `THAI`, `TIBETAN` and `VAI`.

## CurrencyFormatter

Has all the properties of `NumberFormatter` except `negativeNumberFormat`, and these:

| Member | Is |
|---|---|
| `new CurrencyFormatter(requestedLocaleIDName:String)` | |
| `format(value:Number, withCurrencySymbol:Boolean = false):String` | The amount with the currency's code, or with its symbol |
| `setCurrency(currencyISOCode:String, currencySymbol:String):void` | Another currency. It isn't converted |
| `currencyISOCode:String`, `currencySymbol:String` | `"USD"`, `"$"` (read only) |
| `formattingWithCurrencySymbolIsSafe(requestedISOCode:String):Boolean` | Whether the symbol means this currency for the reader, as `$` means many |
| `parse(inputString:String):CurrencyParseResult` | `value:Number` and `currencyString:String`; the text has to be in the format set |
| `positiveCurrencyFormat:uint` | 0 to 3: `$1`, `1$`, `$ 1`, `1 $` |
| `negativeCurrencyFormat:uint` | 0 to 15: `($1)`, `-$1`, `$-1`, `$1-`, `(1$)`, `-1$`, `1-$`, `1$-`, `-1 $`, `-$ 1`, `1 $-`, `$ 1-`, `$ -1`, `1- $`, `($ 1)`, `(1 $)` |

```as3
import flash.globalization.CurrencyFormatter;

var dollars:CurrencyFormatter = new CurrencyFormatter("en-US");
trace(dollars.format(1234.5), dollars.format(-3, true));
dollars.setCurrency("EUR", "E");
trace(dollars.format(2, dollars.formattingWithCurrencySymbolIsSafe("EUR")));
```

```text?output
USD1,234.50 ($3.00)
EUR2.00
```

## DateTimeFormatter

```as3
import flash.globalization.*;

var day:Date = new Date(2010, 2, 4, 15, 7, 9);
var dates:DateTimeFormatter = new DateTimeFormatter("en-US", DateTimeStyle.LONG, DateTimeStyle.SHORT);
trace(dates.format(day));
dates.setDateTimeStyles(DateTimeStyle.SHORT, DateTimeStyle.NONE);
trace(dates.format(day));
dates.setDateTimePattern("EEEE, yyyy-MM-dd 'at' HH:mm");
trace(dates.format(day));
trace(new DateTimeFormatter("fr-FR", "long", "none").format(day));
```

```text?output
March 4, 2010 3:07 PM
3/4/10
Thursday, 2010-03-04 at 15:07
4 mars 2010
```

| Member | Is |
|---|---|
| `new DateTimeFormatter(requestedLocaleIDName:String, dateStyle:String = "long", timeStyle:String = "long")` | |
| `format(dateTime:Date):String`, `formatUTC(dateTime:Date):String` | As text, in the computer's time or in UTC |
| `setDateTimeStyles(dateStyle:String, timeStyle:String):void` | Each is `DateTimeStyle.LONG`, `MEDIUM`, `SHORT` or `NONE` |
| `getDateStyle():String`, `getTimeStyle():String` | The styles; `DateTimeStyle.CUSTOM` with a pattern of your own |
| `setDateTimePattern(pattern:String):void`, `getDateTimePattern():String` | The pattern, see below |
| `getMonthNames(nameStyle:String = "full", context:String = "standalone"):Vector.<String>`, `getWeekdayNames(nameStyle:String = "full", context:String = "standalone"):Vector.<String>` | The names, from January and from Sunday. Styles are `DateTimeNameStyle.FULL`, `LONG_ABBREVIATION`, `SHORT_ABBREVIATION`; `DateTimeNameContext.STANDALONE` gives the form for a heading, `FORMAT` the one within a date: in some languages they differ |
| `getFirstWeekday():int` | 0 for Sunday, 1 for Monday |

In a pattern letters stand for parts of the date; the number of letters says how. Other characters
stay, and so does text in `'`; `''` is a single one.

| Letters | Give | Letters | Give |
|---|---|---|---|
| `y`, `yy`, `yyyy` | 2010, 10, 2010 | `h`, `H` | The hour, 1 to 12 or 0 to 23 |
| `M`, `MM`, `MMM`, `MMMM`, `MMMMM` | 3, 03, Mar, March, M | `K`, `k` | The hour, 0 to 11 or 1 to 24 |
| `d`, `dd` | 4, 04 | `mm`, `ss` | Minutes, seconds |
| `E`, `EEEE`, `EEEEE` | Thu, Thursday, T | `a` | AM or PM |
| `D`, `F` | Day of the year; which Thursday of the month | `z`, `Z`, `v` | The time zone |
| `w`, `W` | Week of the year, of the month | `G` | AD or BC |
| `Q`, `QQQ`, `QQQQ` | 1, Q1, 1st quarter | `S` | Milliseconds; the legacy player always gives 0 |

## Collator

Compares words as a dictionary does.

```as3
import flash.globalization.Collator;

var words:Array = ["Zebra", "apple", "Birne"];
trace(words.sort());
trace(words.sort(new Collator("en-US").compare));
```

```text?output
Birne,Zebra,apple
apple,Birne,Zebra
```

| Member | Is |
|---|---|
| `new Collator(requestedLocaleIDName:String, initialMode:String = "sorting")` | `CollatorMode.SORTING` minds every difference; `CollatorMode.MATCHING`, for searching, ignores all that can be ignored |
| `compare(string1:String, string2:String):int` | -1, 0 or 1 |
| `equals(string1:String, string2:String):Boolean` | |
| `ignoreCase:Boolean`, `ignoreDiacritics:Boolean` | Capitals; accents and dots |
| `ignoreSymbols:Boolean`, `ignoreCharacterWidth:Boolean`, `ignoreKanaType:Boolean` | Spaces and signs; wide and narrow letters; the two Japanese alphabets |
| `numericComparison:Boolean` | Whether `"a9"` comes before `"a10"` |

## StringTools

`new StringTools(requestedLocaleIDName:String)` has `toUpperCase(s:String):String` and
`toLowerCase(s:String):String` with the rules of a language: in Turkish the capital of `i` has a dot,
and the capital of the German `ß` is `SS`.

## LocaleID

| Member | Is |
|---|---|
| `new LocaleID(name:String)` | |
| `name:String` | Put right: `"de_DE"` is `"de-DE"` (read only) |
| `getLanguage():String`, `getScript():String`, `getRegion():String`, `getVariant():String` | The parts, `""` if there is none |
| `isRightToLeft():Boolean` | Whether it is written from the right |
| `getKeysAndValues():Object` | What follows an `@`, as in `"de-DE@collation=phonebook"` |
| `LocaleID.determinePreferredLocales(want:Vector.<String>, have:Vector.<String>, keyword:String = "userinterface"):Vector.<String>` | Those of `have` that suit `want`, the best first (static) |

```as3
import flash.globalization.LocaleID;

var user:Vector.<String> = new <String>["fr-CA", "en-US"];
var movie:Vector.<String> = new <String>["de", "en-US", "fr"];
trace(LocaleID.determinePreferredLocales(user, movie));
```

```text?output
fr,en-US
```
