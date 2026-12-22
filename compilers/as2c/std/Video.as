// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Video
{
	var _alpha:Number;
	var deblocking:Number;
	var _height:Number;
	var height:Number;
	var _name:String;
	var _parent:MovieClip;
	var _rotation:Number;
	var smoothing:Boolean;
	var _target:String;
	var _url:String;
	var _visible:Boolean;
	var _width:Number;
	var width:Number;
	var _x:Number;
	var _xmouse:Number;
	var _xscale:Number;
	var _y:Number;
	var _ymouse:Number;
	var _yscale:Number;

	function attachVideo(source:Object):Void;
	function clear():Void;

	function close():Void;
	function pause():Void;
	function play():Boolean;
	function resume():Void;
	function stop():Void;
}
