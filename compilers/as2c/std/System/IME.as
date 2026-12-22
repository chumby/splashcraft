// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class System.IME
{
	static var ALPHANUMERIC_FULL:String;
	static var ALPHANUMERIC_HALF:String;
	static var CHINESE:String;
	static var JAPANESE_HIRAGANA:String;
	static var JAPANESE_KATAKANA_FULL:String;
	static var JAPANESE_KATAKANA_HALF:String;
	static var KOREAN:String;
	static var UNKNOWN:String;

	static var _listeners:Array;

	static function addListener(listener:Object):Void;
	static function removeListener(listener:Object):Boolean;
	static function doConversion():Boolean;
	static function getConversionMode():String;
	static function getEnabled():Boolean;
	static function setCompositionString(composition:String):Boolean;
	static function setConversionMode(mode:String):Boolean;
	static function setEnabled(enabled:Boolean):Boolean;
}
