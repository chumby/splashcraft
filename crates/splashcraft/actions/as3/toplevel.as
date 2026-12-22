// toplevel.as — top-level classes, functions and constants.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package {
// The root of every class; a dynamic bag of named properties.
class Object {
	// The class object this instance was created from.
	var constructor:Object;
	var prototype:Object;
	function Object();
	// Tells whether the object has a property of the given name of its own.
	function hasOwnProperty(name:String):Boolean;
	function isPrototypeOf(theClass:Object):Boolean;
	function propertyIsEnumerable(name:String):Boolean;
	function setPropertyIsEnumerable(name:String, isEnum:Boolean = true):void;
	function toLocaleString():String;
	// Returns a text form of the object.
	function toString():String;
	function valueOf():Object;
}
// An ordered, growable list of values indexed from zero.
class Array {
	// The number of elements; setting it truncates or extends the array.
	var length:uint;
	static const CASEINSENSITIVE:uint;
	static const DESCENDING:uint;
	static const UNIQUESORT:uint;
	static const RETURNINDEXEDARRAY:uint;
	static const NUMERIC:uint;
	function Array(...values);
	// Returns a new array with the given items appended.
	function concat(...args):Array;
	function every(callback:Function, thisObject:* = null):Boolean;
	function filter(callback:Function, thisObject:* = null):Array;
	function forEach(callback:Function, thisObject:* = null):void;
	// Returns the first index of an element, or -1.
	function indexOf(searchElement:*, fromIndex:int = 0):int;
	// Joins the elements into a string with a separator.
	function join(sep:* = null):String;
	function lastIndexOf(searchElement:*, fromIndex:int = 0x7fffffff):int;
	function map(callback:Function, thisObject:* = null):Array;
	// Removes and returns the last element.
	function pop():*;
	// Adds elements to the end and returns the new length.
	function push(...args):uint;
	function reverse():Array;
	// Removes and returns the first element.
	function shift():*;
	// Returns a copy of part of the array.
	function slice(startIndex:int = 0, endIndex:int = 16777215):Array;
	function some(callback:Function, thisObject:* = null):Boolean;
	// Sorts the array in place.
	function sort(...args):Array;
	function sortOn(fieldName:Object, options:Object = null):Array;
	// Removes and/or inserts elements at a position.
	function splice(startIndex:int, deleteCount:uint, ...values):Array;
	function toLocaleString():String;
	function toString():String;
	// Adds elements to the start and returns the new length.
	function unshift(...args):uint;
}
// A typed array whose elements all share one base type.
class Vector {
	var fixed:Boolean;
	var length:uint;
	function Vector(length:uint = 0, fixed:Boolean = false);
	function concat(...args):Vector;
	function every(callback:Function, thisObject:Object = null):Boolean;
	function filter(callback:Function, thisObject:Object = null):Vector;
	function forEach(callback:Function, thisObject:Object = null):void;
	function indexOf(searchElement:*, fromIndex:int = 0):int;
	function join(sep:String = ","):String;
	function lastIndexOf(searchElement:*, fromIndex:int = 0x7fffffff):int;
	function map(callback:Function, thisObject:Object = null):Vector;
	function pop():*;
	function push(...args):uint;
	function reverse():Vector;
	function shift():*;
	function slice(startIndex:int = 0, endIndex:int = 16777215):Vector;
	function some(callback:Function, thisObject:Object = null):Boolean;
	function sort(compareFunction:Function):Vector;
	function splice(startIndex:int, deleteCount:uint, ...items):Vector;
	function toLocaleString():String;
	function toString():String;
	function unshift(...args):uint;
}
// A true or false value.
class Boolean {
	function Boolean(expression:Object = false);
	function toString():String;
	function valueOf():Boolean;
}
// The type of class objects created by class definitions.
class Class {
}
// A calendar date and time, in local time or UTC.
class Date {
	var date:Number;
	var dateUTC:Number;
	var day:Number;
	var dayUTC:Number;
	var fullYear:Number;
	var fullYearUTC:Number;
	var hours:Number;
	var hoursUTC:Number;
	var milliseconds:Number;
	var millisecondsUTC:Number;
	var minutes:Number;
	var minutesUTC:Number;
	var month:Number;
	var monthUTC:Number;
	var seconds:Number;
	var secondsUTC:Number;
	var time:Number;
	var timezoneOffset:Number;
	function Date(yearOrTimevalue:Object = null, month:Number = 0, date:Number = 1, hour:Number = 0, minute:Number = 0, second:Number = 0, millisecond:Number = 0);
	// Returns the day of the month (1-31) in local time.
	function getDate():Number;
	// Returns the day of the week (0 = Sunday) in local time.
	function getDay():Number;
	// Returns the four-digit year in local time.
	function getFullYear():Number;
	function getHours():Number;
	function getMilliseconds():Number;
	function getMinutes():Number;
	// Returns the month (0 = January) in local time.
	function getMonth():Number;
	function getSeconds():Number;
	// Returns milliseconds since midnight 1 January 1970 UTC.
	function getTime():Number;
	function getTimezoneOffset():Number;
	function getUTCDate():Number;
	function getUTCDay():Number;
	function getUTCFullYear():Number;
	function getUTCHours():Number;
	function getUTCMilliseconds():Number;
	function getUTCMinutes():Number;
	function getUTCMonth():Number;
	function getUTCSeconds():Number;
	static function parse(date:String):Number;
	function setDate(day:Number):Number;
	function setFullYear(year:Number, month:Number = NaN, day:Number = NaN):Number;
	function setHours(hour:Number, minute:Number = NaN, second:Number = NaN, millisecond:Number = NaN):Number;
	function setMilliseconds(millisecond:Number):Number;
	function setMinutes(minute:Number, second:Number = NaN, millisecond:Number = NaN):Number;
	function setMonth(month:Number, day:Number = NaN):Number;
	function setSeconds(second:Number, millisecond:Number = NaN):Number;
	function setTime(millisecond:Number):Number;
	function setUTCDate(day:Number):Number;
	function setUTCFullYear(year:Number, month:Number = NaN, day:Number = NaN):Number;
	function setUTCHours(hour:Number, minute:Number = NaN, second:Number = NaN, millisecond:Number = NaN):Number;
	function setUTCMilliseconds(millisecond:Number):Number;
	function setUTCMinutes(minute:Number, second:Number = NaN, millisecond:Number = NaN):Number;
	function setUTCMonth(month:Number, day:Number = NaN):Number;
	function setUTCSeconds(second:Number, millisecond:Number = NaN):Number;
	function toDateString():String;
	function toLocaleDateString():String;
	function toLocaleString():String;
	function toLocaleTimeString():String;
	function toString():String;
	function toTimeString():String;
	function toUTCString():String;
	static function UTC(year:Number, month:Number, date:Number = 1, hour:Number = 0, minute:Number = 0, second:Number = 0, millisecond:Number = 0):Number;
	function valueOf():Number;
}
// The base class of run-time errors; throw it or a subclass to signal failure.
class Error {
	// The numeric code of the error.
	var errorID:int;
	// The text describing the error.
	var message:String;
	var name:String;
	function Error(message:String = "", id:int = 0);
	// Returns the call stack at the point the error was made (debugger player only).
	function getStackTrace():String;
	function toString():String;
}
// Raised when an argument does not match what a function expects.
class ArgumentError extends Error {
	function ArgumentError(message:String = "");
}
// Raised when the global eval() function is misused.
class EvalError extends Error {
	function EvalError(message:String = "");
}
// Raised when a numeric value is outside its allowed range.
class RangeError extends Error {
	function RangeError(message:String = "");
}
// Raised when an undefined property of a sealed object is referenced.
class ReferenceError extends Error {
	function ReferenceError(message:String = "");
}
// Raised when a security sandbox rule is broken.
class SecurityError extends Error {
	function SecurityError(message:String = "");
}
// Raised when code or a regular expression cannot be parsed.
class SyntaxError extends Error {
	function SyntaxError(message:String = "");
}
// Raised when a value is not of the type an operation needs.
class TypeError extends Error {
	function TypeError(message:String = "");
}
// Raised when a global URI function is given a malformed URI.
class URIError extends Error {
	function URIError(message:String = "");
}
// Raised when a SWF file fails bytecode verification.
class VerifyError extends Error {
	function VerifyError(message:String = "");
}
// A callable function object.
class Function {
	// The number of declared parameters.
	var length:int;
	// Calls the function with a given this and an array of arguments.
	function apply(thisArg:* = null, argArray:* = null):*;
	// Calls the function with a given this and a list of arguments.
	function call(thisArg:* = null, ...args):*;
}
// A 32-bit signed integer.
class int {
	static const MAX_VALUE:int;
	static const MIN_VALUE:int;
	function int(num:Object);
	function toExponential(fractionDigits:uint):String;
	function toFixed(fractionDigits:uint):String;
	function toPrecision(precision:uint):String;
	function toString(radix:uint = 10):String;
	function valueOf():int;
}
// A 32-bit unsigned integer.
class uint {
	static const MAX_VALUE:uint;
	static const MIN_VALUE:uint;
	function uint(num:Object);
	function toExponential(fractionDigits:uint):String;
	function toFixed(fractionDigits:uint):String;
	function toPrecision(precision:uint):String;
	function toString(radix:uint = 10):String;
	function valueOf():uint;
}
// A double-precision floating-point number.
class Number {
	static const MAX_VALUE:Number;
	static const MIN_VALUE:Number;
	static const NaN:Number;
	static const NEGATIVE_INFINITY:Number;
	static const POSITIVE_INFINITY:Number;
	function Number(num:Object);
	function toExponential(fractionDigits:uint):String;
	// Returns the number as a string with a fixed count of decimals.
	function toFixed(fractionDigits:uint):String;
	function toPrecision(precision:uint):String;
	function toString(radix:Number = 10):String;
	function valueOf():Number;
}
// Mathematical constants and functions; all members are static.
class Math {
	static const E:Number;
	static const LN10:Number;
	static const LN2:Number;
	static const LOG10E:Number;
	static const LOG2E:Number;
	// The ratio of a circle's circumference to its diameter.
	static const PI:Number;
	static const SQRT1_2:Number;
	static const SQRT2:Number;
	// Returns the absolute value of a number.
	static function abs(val:Number):Number;
	static function acos(val:Number):Number;
	static function asin(val:Number):Number;
	static function atan(val:Number):Number;
	// Returns the angle in radians of the point (x, y) from the x axis.
	static function atan2(y:Number, x:Number):Number;
	// Rounds up to the nearest integer.
	static function ceil(val:Number):Number;
	static function cos(angleRadians:Number):Number;
	static function exp(val:Number):Number;
	// Rounds down to the nearest integer.
	static function floor(val:Number):Number;
	static function log(val:Number):Number;
	// Returns the largest of its arguments.
	static function max(val1:Number, val2:Number, ...rest):Number;
	// Returns the smallest of its arguments.
	static function min(val1:Number, val2:Number, ...rest):Number;
	static function pow(base:Number, pow:Number):Number;
	// Returns a pseudo-random number from 0 up to but not including 1.
	static function random():Number;
	// Rounds to the nearest integer.
	static function round(val:Number):Number;
	static function sin(angleRadians:Number):Number;
	static function sqrt(val:Number):Number;
	static function tan(angleRadians:Number):Number;
}
// An XML namespace, a prefix paired with a URI.
class Namespace {
	var prefix:String;
	var uri:String;
	function Namespace(prefixValue:* = null, uriValue:* = null);
	function toString():String;
	function valueOf():String;
}
// A qualified name for XML elements and attributes: a namespace URI and a local name.
class QName {
	var localName:String;
	var uri:String;
	function QName(uri:* = null, localName:* = null);
	function toString():String;
	function valueOf():QName;
}
// A regular expression for matching and replacing text.
class RegExp {
	var dotall:Boolean;
	var extended:Boolean;
	var global:Boolean;
	var ignoreCase:Boolean;
	var lastIndex:Number;
	var multiline:Boolean;
	var source:String;
	function RegExp(re:String, flags:String);
	// Searches a string and returns the match details, or null.
	function exec(str:String):Object;
	// Tells whether the pattern matches the string.
	function test(str:String):Boolean;
}
// A sequence of characters.
class String {
	// The number of characters.
	var length:int;
	function String(val:String);
	// Returns the character at a position.
	function charAt(index:Number = 0):String;
	// Returns the character code at a position.
	function charCodeAt(index:Number = 0):Number;
	function concat(...args):String;
	// Makes a string from character codes.
	static function fromCharCode(...charCodes):String;
	// Returns the position of the first occurrence of a substring, or -1.
	function indexOf(val:String, startIndex:Number = 0):int;
	function lastIndexOf(val:String, startIndex:Number = 0x7FFFFFFF):int;
	function localeCompare(other:String, ...values):int;
	function match(pattern:*):Array;
	// Returns a copy with matches of a pattern replaced.
	function replace(pattern:*, repl:Object):String;
	function search(pattern:*):int;
	function slice(startIndex:Number = 0, endIndex:Number = 0x7fffffff):String;
	// Splits the string into an array at each delimiter.
	function split(delimiter:*, limit:Number = 0x7fffffff):Array;
	function substr(startIndex:Number = 0, len:Number = 0x7fffffff):String;
	// Returns the characters between two positions.
	function substring(startIndex:Number = 0, endIndex:Number = 0x7fffffff):String;
	function toLocaleLowerCase():String;
	function toLocaleUpperCase():String;
	// Returns a lower-case copy.
	function toLowerCase():String;
	// Returns an upper-case copy.
	function toUpperCase():String;
	function valueOf():String;
}
// An XML value: an element, attribute, text, comment or processing instruction (E4X).
class XML {
	static var ignoreComments:Boolean;
	static var ignoreProcessingInstructions:Boolean;
	static var ignoreWhitespace:Boolean;
	static var prettyIndent:int;
	static var prettyPrinting:Boolean;
	function XML(value:Object);
	function addNamespace(ns:Object):XML;
	function appendChild(child:Object):XML;
	// Returns the value of the named attribute as an XMLList.
	function attribute(attributeName:*):XMLList;
	function attributes():XMLList;
	// Returns the children with the given name.
	function child(propertyName:Object):XMLList;
	function childIndex():int;
	// Returns all children.
	function children():XMLList;
	function comments():XMLList;
	function contains(value:XML):Boolean;
	function copy():XML;
	static function defaultSettings():Object;
	function descendants(name:Object = "*"):XMLList;
	function elements(name:Object = "*"):XMLList;
	function hasComplexContent():Boolean;
	function hasOwnProperty(p:String):Boolean;
	function hasSimpleContent():Boolean;
	function inScopeNamespaces():Array;
	function insertChildAfter(child1:Object, child2:Object):*;
	function insertChildBefore(child1:Object, child2:Object):*;
	function length():int;
	function localName():Object;
	function name():Object;
	function namespace(prefix:String = null):*;
	function namespaceDeclarations():Array;
	function nodeKind():String;
	function normalize():XML;
	function parent():*;
	function prependChild(value:Object):XML;
	function processingInstructions(name:String = "*"):XMLList;
	function propertyIsEnumerable(p:String):Boolean;
	function removeNamespace(ns:Namespace):XML;
	function replace(propertyName:Object, value:XML):XML;
	function setChildren(value:Object):XML;
	function setLocalName(name:String):void;
	function setName(name:String):void;
	function setNamespace(ns:Namespace):void;
	static function setSettings(...rest):void;
	static function settings():Object;
	function text():XMLList;
	function toString():String;
	// Returns the XML as markup text.
	function toXMLString():String;
	function valueOf():XML;
}
// An ordered list of XML values (E4X).
class XMLList {
	function XMLList(value:Object);
	function attribute(attributeName:*):XMLList;
	function attributes():XMLList;
	function child(propertyName:Object):XMLList;
	function children():XMLList;
	function comments():XMLList;
	function contains(value:XML):Boolean;
	function copy():XMLList;
	function descendants(name:Object = "*"):XMLList;
	function elements(name:Object = "*"):XMLList;
	function hasComplexContent():Boolean;
	function hasOwnProperty(p:String):Boolean;
	function hasSimpleContent():Boolean;
	// Returns the number of items in the list.
	function length():int;
	function normalize():XMLList;
	function parent():Object;
	function processingInstructions(name:String = "*"):XMLList;
	function propertyIsEnumerable(p:String):Boolean;
	function text():XMLList;
	function toString():String;
	function toXMLString():String;
	function valueOf():XMLList;
}
// Writes values to the Output panel while testing.
function trace(...arguments):void;
// Converts a string to an integer in the given base.
function parseInt(str:String = "NaN", radix:uint = 0):Number;
// Converts a string to a floating-point number.
function parseFloat(str:String = "NaN"):Number;
// Tells whether a value is NaN (not a number).
function isNaN(num:Number = NaN):Boolean;
// Tells whether a number is neither infinite nor NaN.
function isFinite(num:Number = NaN):Boolean;
function escape(str:String):String;
function unescape(str:String):String;
function encodeURI(uri:String = "undefined"):String;
function encodeURIComponent(uri:String = "undefined"):String;
function decodeURI(uri:String = "undefined"):String;
function decodeURIComponent(uri:String = "undefined"):String;
function isXMLName(str:String):Boolean;
// The special Number value meaning "not a number".
const NaN:Number;
// The special Number value for positive infinity.
const Infinity:Number;
// The value of an uninitialised untyped variable.
const undefined:*;
}
