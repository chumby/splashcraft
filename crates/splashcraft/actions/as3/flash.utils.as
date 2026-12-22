// flash.utils.as — binary data, timers, dictionaries and reflection.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.utils {
// Methods for reading binary data.
interface IDataInput {
	var bytesAvailable:uint;
	var endian:String;
	var objectEncoding:uint;
	function readBoolean():Boolean;
	function readByte():int;
	function readBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void;
	function readDouble():Number;
	function readFloat():Number;
	function readInt():int;
	function readMultiByte(length:uint, charSet:String):String;
	function readObject():*;
	function readShort():int;
	function readUnsignedByte():uint;
	function readUnsignedInt():uint;
	function readUnsignedShort():uint;
	function readUTF():String;
	function readUTFBytes(length:uint):String;
}
// Methods for writing binary data.
interface IDataOutput {
	var endian:String;
	var objectEncoding:uint;
	function writeBoolean(value:Boolean):void;
	function writeByte(value:int):void;
	function writeBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void;
	function writeDouble(value:Number):void;
	function writeFloat(value:Number):void;
	function writeInt(value:int):void;
	function writeMultiByte(value:String, charSet:String):void;
	function writeObject(object:*):void;
	function writeShort(value:int):void;
	function writeUnsignedInt(value:uint):void;
	function writeUTF(value:String):void;
	function writeUTFBytes(value:String):void;
}
// A growable array of bytes with methods for reading and writing binary data.
class ByteArray implements IDataInput, IDataOutput {
	// The number of bytes from position to the end.
	var bytesAvailable:uint;
	static var defaultObjectEncoding:uint;
	// The byte order of multi-byte numbers.
	var endian:String;
	// The size of the data in bytes.
	var length:uint;
	var objectEncoding:uint;
	// The read/write position in bytes.
	var position:uint;
	function ByteArray();
	// Empties the array and sets length and position to 0.
	function clear():void;
	// Compresses the whole array with zlib.
	function compress():void;
	function deflate():void;
	function inflate():void;
	function readBoolean():Boolean;
	function readByte():int;
	function readBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void;
	function readDouble():Number;
	function readFloat():Number;
	function readInt():int;
	function readMultiByte(length:uint, charSet:String):String;
	// Reads an AMF-encoded object.
	function readObject():*;
	function readShort():int;
	function readUnsignedByte():uint;
	function readUnsignedInt():uint;
	function readUnsignedShort():uint;
	function readUTF():String;
	function readUTFBytes(length:uint):String;
	function toString():String;
	// Decompresses the whole array with zlib.
	function uncompress():void;
	function writeBoolean(value:Boolean):void;
	function writeByte(value:int):void;
	function writeBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void;
	function writeDouble(value:Number):void;
	function writeFloat(value:Number):void;
	function writeInt(value:int):void;
	function writeMultiByte(value:String, charSet:String):void;
	// Writes an object in AMF.
	function writeObject(object:*):void;
	function writeShort(value:int):void;
	function writeUnsignedInt(value:uint):void;
	function writeUTF(value:String):void;
	function writeUTFBytes(value:String):void;
}
// A map whose keys are compared by identity, so objects can be keys.
class Dictionary {
	function Dictionary(weakKeys:Boolean = false);
}
// Runs code at a fixed interval in milliseconds.
class Timer extends EventDispatcher {
	// How many times the timer has fired since it started.
	var currentCount:int;
	// The interval in milliseconds.
	var delay:Number;
	// How many times the timer fires; 0 means forever.
	var repeatCount:int;
	// Whether the timer is running.
	var running:Boolean;
	function Timer(delay:Number, repeatCount:int = 0);
	// Stops the timer and sets currentCount to 0.
	function reset():void;
	// Starts the timer.
	function start():void;
	// Stops the timer.
	function stop():void;
	event timer:TimerEvent;
	event timerComplete:TimerEvent;
}
// Byte orders for the endian property of binary streams.
class Endian {
	static const BIG_ENDIAN:String;
	static const LITTLE_ENDIAN:String;
}
// A base class for objects that intercept property access and method calls.
class Proxy {
	function callProperty(name:*, ...rest):*;
	function deleteProperty(name:*):Boolean;
	function getDescendants(name:*):*;
	function getProperty(name:*):*;
	function hasProperty(name:*):Boolean;
	function isAttribute(name:*):Boolean;
	function nextName(index:int):String;
	function nextNameIndex(index:int):int;
	function nextValue(index:int):*;
	function setProperty(name:*, value:*):void;
}
// Returns the milliseconds since the player started.
function getTimer():int;
// Calls a function once after a delay in milliseconds.
function setTimeout(closure:Function, delay:Number, ...arguments):uint;
// Cancels a setTimeout() call.
function clearTimeout(id:uint):void;
// Calls a function repeatedly at an interval in milliseconds.
function setInterval(closure:Function, delay:Number, ...arguments):uint;
// Cancels a setInterval() call.
function clearInterval(id:uint):void;
// Returns the fully qualified class name of a value.
function getQualifiedClassName(value:*):String;
function getQualifiedSuperclassName(value:*):String;
// Returns the class, function or namespace of a fully qualified name.
function getDefinitionByName(name:String):Object;
// Returns an XML description of a value's type.
function describeType(value:*):XML;
function escapeMultiByte(value:String):String;
function unescapeMultiByte(value:String):String;
}
