# Functions

## Without a package

These need no import.

| Function | Does |
|---|---|
| `trace(...values):void` | Writes the values, with spaces between, to the Output panel |
| `parseInt(text:String, radix:int = 0):Number` | The whole number at the start of a text, or `NaN` |
| `parseFloat(text:String):Number` | The number at the start of a text, or `NaN` |
| `isNaN(value:Number):Boolean` | Whether it is `NaN` |
| `isFinite(value:Number):Boolean` | Whether it is neither `NaN` nor infinite |
| `encodeURIComponent(text:String):String` | The text with special characters as `%` codes, for a value in an address |
| `encodeURI(text:String):String` | The same for a whole address: leaves `/ ? & = : #` and the like alone |
| `decodeURIComponent(text:String):String`, `decodeURI(text:String):String` | The reverse |
| `escape(text:String):String`, `unescape(text:String):String` | An older form that doesn't use UTF-8; use the ones above |
| `isXMLName(name:*):Boolean` | Whether a text can be the name of an XML element |

`Array()`, `Boolean()`, `int()`, `Number()`, `Object()`, `String()`, `uint()`, `XML()` and
`XMLList()` convert a value to that type.

```as3
trace(parseInt("12px"), parseInt("ff", 16), parseInt("0x1F"), parseInt("010"));
trace(encodeURI("a b/é?x=1"));
trace(encodeURIComponent("a b/é"));
trace(isXMLName("a-b"), isXMLName("1a"));
```

```text?output
12 255 31 10
a%20b/%C3%A9?x=1
a%20b%2F%C3%A9
true false
```

There is no `eval()`, and `NaN`, `Infinity` and `undefined` are constants.

## flash.utils

| Function | Does |
|---|---|
| `getTimer():int` | Milliseconds since the player started |
| `setTimeout(closure:Function, delay:Number, ...arguments):uint` | Calls a function once, later; gives a number to cancel it by |
| `clearTimeout(id:uint):void` | Cancels that |
| `setInterval(closure:Function, delay:Number, ...arguments):uint` | Calls a function again and again |
| `clearInterval(id:uint):void` | Ends that |
| `getQualifiedClassName(value:*):String` | The class of a value, as `"flash.utils::Timer"` |
| `getQualifiedSuperclassName(value:*):String` | The class that one extends |
| `getDefinitionByName(name:String):Object` | The class with a name; an error if the movie has none |
| `describeType(value:*):XML` | The members of a value's class, as XML |
| `escapeMultiByte(text:String):String`, `unescapeMultiByte(text:String):String` | As `escape()`, in the computer's own encoding |

```as3
import flash.utils.*;

trace(getQualifiedClassName([]), getQualifiedClassName(5), getQualifiedClassName(5.5));

var TimerClass:Class = getDefinitionByName("flash.utils.Timer") as Class;
var t:Object = new TimerClass(500);
trace(getQualifiedClassName(t), t.delay);

setTimeout(function(word:String):void {
  trace(word);
}, 50, "later");
trace("first");
```

```text?output
Array int Number
flash.utils::Timer 500
first
later
```

`getDefinitionByName()` finds only what is in the movie, and the compiler puts in only what the
code mentions. For a class used by name alone, mention it once, for example in a variable's type.

A [`Timer`](timer.md) does what `setInterval()` does, and is easier to stop.
