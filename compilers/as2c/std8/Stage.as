// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Stage
{
	static var align:String;
	static var height:Number;
	static var scaleMode:String;
	static var showMenu:Boolean;
	static var width:Number;

	static var _listeners:Array;

	static function addListener(listener:Object):Void;
	static function removeListener(listener:Object):Boolean;
}
