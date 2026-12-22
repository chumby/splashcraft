// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic dynamic class MovieClip
{
	var _alpha:Number;
	var _currentframe:Number;
	var _droptarget:String;
	var enabled:Boolean;
	var focusEnabled:Boolean;
	var _focusrect:Boolean;
	var _framesloaded:Number;
	var _height:Number;
	var _highquality:Number;
	var hitArea:Object;
	var _lockroot:Boolean;
	var menu:ContextMenu;
	var _name:String;
	var _parent:MovieClip;
	var _quality:String;
	var _rotation:Number;
	var _soundbuftime:Number;
	var tabChildren:Boolean;
	var tabEnabled:Boolean;
	var tabIndex:Number;
	var _target:String;
	var _totalframes:Number;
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

	function attachAudio(source:Object):Void;
	function attachMovie(id:String, name:String, depth:Number, initObject:Object):MovieClip;
	function createEmptyMovieClip(name:String, depth:Number):MovieClip;
	function createTextField(instanceName:String, depth:Number, x:Number, y:Number, width:Number, height:Number):TextField;
	function duplicateMovieClip(name:String, depth:Number, initObject:Object):MovieClip;
	function getBounds(targetCoordinateSpace:Object):Object;
	function getBytesLoaded():Number;
	function getBytesTotal():Number;
	function getDepth():Number;
	function getInstanceAtDepth(depth:Number):MovieClip;
	function getNextHighestDepth():Number;
	function getSWFVersion():Number;
	function getTextSnapshot():TextSnapshot;
	function getURL(url:String, window:String, method:String):Void;
	function globalToLocal(pt:Object):Void;
	function gotoAndPlay(frame:Object):Void;
	function gotoAndStop(frame:Object):Void;
	function hitTest(x:Object, y:Number, shapeFlag:Boolean):Boolean;
	function loadMovie(url:String, method:String):Void;
	function loadVariables(url:String, method:String):Void;
	function localToGlobal(pt:Object):Void;
	function nextFrame():Void;
	function play():Void;
	function prevFrame():Void;
	function removeMovieClip():Void;
	function setMask(mc:Object):Void;
	function startDrag(lockCenter:Boolean, left:Number, top:Number, right:Number, bottom:Number):Void;
	function stop():Void;
	function stopDrag():Void;
	function swapDepths(target:Object):Void;
	function unloadMovie():Void;

	function beginFill(rgb:Number, alpha:Number):Void;
	function beginGradientFill(fillType:String, colors:Array, alphas:Array, ratios:Array, matrix:Object, spreadMethod:String, interpolationMethod:String, focalPointRatio:Number):Void;
	function clear():Void;
	function curveTo(controlX:Number, controlY:Number, anchorX:Number, anchorY:Number):Void;
	function endFill():Void;
	function lineStyle(thickness:Number, rgb:Number, alpha:Number, pixelHinting:Boolean, noScale:String, capsStyle:String, jointStyle:String, miterLimit:Number):Void;
	function lineTo(x:Number, y:Number):Void;
	function moveTo(x:Number, y:Number):Void;

	function onData():Void;
	function onDragOut():Void;
	function onDragOver():Void;
	function onEnterFrame():Void;
	function onKeyDown():Void;
	function onKeyUp():Void;
	function onKillFocus(newFocus:Object):Void;
	function onLoad():Void;
	function onMouseDown():Void;
	function onMouseMove():Void;
	function onMouseUp():Void;
	function onPress():Void;
	function onRelease():Void;
	function onReleaseOutside():Void;
	function onRollOut():Void;
	function onRollOver():Void;
	function onSetFocus(oldFocus:Object):Void;
	function onUnload():Void;

	// SWF Player 8 additions.
	var blendMode:Object;
	var cacheAsBitmap:Boolean;
	var filters:Array;
	var forceSmoothing:Boolean;
	var opaqueBackground:Number;
	var scale9Grid:flash.geom.Rectangle;
	var scrollRect:Object;
	var transform:flash.geom.Transform;

	function attachBitmap(bmp:flash.display.BitmapData, depth:Number, pixelSnapping:String, smoothing:Boolean):Void;
	function beginBitmapFill(bmp:flash.display.BitmapData, matrix:flash.geom.Matrix, repeat:Boolean, smoothing:Boolean):Void;
	function getRect(targetCoordinateSpace:Object):Object;
	function lineGradientStyle(fillType:String, colors:Array, alphas:Array, ratios:Array, matrix:Object, spreadMethod:String, interpolationMethod:String, focalPointRatio:Number):Void;

	var tooltipText:String;
	function valueOf():MovieClip;

	// SWF Player 9 additions.
	var forceSmoothing:Boolean;
}
