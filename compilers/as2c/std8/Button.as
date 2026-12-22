// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Button
{
	var _alpha:Number;
	var enabled:Boolean;
	var _focusrect:Boolean;
	var _height:Number;
	var _highquality:Number;
	var menu:ContextMenu;
	var _name:String;
	var _parent:MovieClip;
	var _quality:String;
	var _rotation:Number;
	var _soundbuftime:Number;
	var tabEnabled:Boolean;
	var tabIndex:Number;
	var _target:String;
	var trackAsMenu:Boolean;
	var _url:String;
	var useHandCursor:Boolean;
	var _visible:Boolean;
	var _width:Number;
	var _x:Number;
	var _xmouse:Number;
	var _xscale:Number;
	var _y:Number;
	var _ymouse:Number;
	var _yscale:Number;

	function getDepth():Number;

	function onDragOut():Void;
	function onDragOver():Void;
	function onKeyDown():Void;
	function onKeyUp():Void;
	function onKillFocus(newFocus:Object):Void;
	function onPress():Void;
	function onRelease():Void;
	function onReleaseOutside():Void;
	function onRollOut():Void;
	function onRollOver():Void;
	function onSetFocus(oldFocus:Object):Void;

	// SWF Player 8 additions.
	var blendMode:Object;
	var cacheAsBitmap:Boolean;
	var filters:Array;
	var scale9Grid:flash.geom.Rectangle;
}
