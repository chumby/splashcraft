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

	// Full-screen support (SWF Player 9.0.28 and later, available to AS2 content).
	static var displayState:String;

	// SWF Player 9 additions.
	static var fullScreenHeight:Number;
	static var fullScreenSourceRect:flash.geom.Rectangle;
	static var fullScreenWidth:Number;
	
	function onFullScreen(bFull:Boolean):Void;
}
