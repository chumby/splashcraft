// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Object
{
	static var prototype:Object;

	var constructor:Object;
	var __proto__:Object;

	function Object(value:Object);

	function addProperty(name:String, getter:Function, setter:Function):Boolean;
	function hasOwnProperty(name:String):Boolean;
	function isPropertyEnumerable(name:String):Boolean;
	function isPrototypeOf(theClass:Object):Boolean;
	function toLocaleString():String;
	function toString():String;
	function valueOf():Object;
	function watch(name:String, callback:Function, userData:Object):Boolean;
	function unwatch(name:String):Boolean;

	function __resolve(name:String):Object;

	static function registerClass(name:String, theClass:Function):Boolean;
}
