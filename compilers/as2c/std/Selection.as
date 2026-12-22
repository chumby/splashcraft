// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Selection
{
	static var _listeners:Array;

	static function addListener(listener:Object):Void;
	static function removeListener(listener:Object):Boolean;
	static function getBeginIndex():Number;
	static function getCaretIndex():Number;
	static function getEndIndex():Number;
	static function getFocus():String;
	static function setFocus(newFocus:Object):Boolean;
	static function setSelection(beginIndex:Number, endIndex:Number):Void;
}
