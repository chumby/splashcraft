// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Key
{
	static var ALT:Number;
	static var BACKSPACE:Number;
	static var CAPSLOCK:Number;
	static var CONTROL:Number;
	static var DELETEKEY:Number;
	static var DOWN:Number;
	static var END:Number;
	static var ENTER:Number;
	static var ESCAPE:Number;
	static var HOME:Number;
	static var INSERT:Number;
	static var LEFT:Number;
	static var PGDN:Number;
	static var PGUP:Number;
	static var RIGHT:Number;
	static var SHIFT:Number;
	static var SPACE:Number;
	static var TAB:Number;
	static var UP:Number;

	static var _listeners:Array;

	static function addListener(listener:Object):Void;
	static function removeListener(listener:Object):Boolean;
	static function getAscii():Number;
	static function getCode():Number;
	static function isDown(code:Number):Boolean;
	static function isToggled(code:Number):Boolean;

	// SWF Player 8 additions.
	static function isAccessible():Boolean;
}
