// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Mouse
{
	static var _listeners:Array;

	static function addListener(listener:Object):Void;
	static function removeListener(listener:Object):Boolean;
	static function hide():Number;
	static function show():Number;
}
