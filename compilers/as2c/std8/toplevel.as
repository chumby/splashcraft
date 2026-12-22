// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

// Global constants and properties.
intrinsic var NaN:Number;
intrinsic var Infinity:Number;
intrinsic var newline:String;
intrinsic var _root:MovieClip;
intrinsic var _global:Object;
intrinsic var _level0:MovieClip;
intrinsic var _parent:MovieClip;
intrinsic var _focusrect:Boolean;
intrinsic var _quality:String;
intrinsic var _highquality:Number;
intrinsic var _soundbuftime:Number;
intrinsic var _accProps:Object;
intrinsic var $version:String;

// Output and conversion.
intrinsic function trace(value:Object):Void;
intrinsic function escape(value:String):String;
intrinsic function unescape(value:String):String;
intrinsic function parseInt(expression:String, radix:Number):Number;
intrinsic function parseFloat(value:String):Number;
intrinsic function isNaN(expression:Object):Boolean;
intrinsic function isFinite(expression:Object):Boolean;
intrinsic function int(value:Object):Number;
intrinsic function random(value:Number):Number;
intrinsic function eval(expression:Object):Object;

// Legacy string functions (SWF 4 style).
intrinsic function chr(code:Number):String;
intrinsic function ord(character:String):Number;
intrinsic function length(expression:Object):Number;
intrinsic function substring(value:String, index:Number, count:Number):String;
intrinsic function mbchr(code:Number):String;
intrinsic function mbord(character:String):Number;
intrinsic function mblength(value:String):Number;
intrinsic function mbsubstring(value:String, index:Number, count:Number):String;

// Timing.
intrinsic function getTimer():Number;
intrinsic function getVersion():String;
intrinsic function setInterval():Number;
intrinsic function clearInterval(intervalID:Number):Void;
intrinsic function updateAfterEvent():Void;

// Timeline control.
intrinsic function play():Void;
intrinsic function stop():Void;
intrinsic function gotoAndPlay(frame:Object):Void;
intrinsic function gotoAndStop(frame:Object):Void;
intrinsic function nextFrame():Void;
intrinsic function prevFrame():Void;
intrinsic function nextScene():Void;
intrinsic function prevScene():Void;
intrinsic function call(frame:Object):Void;
intrinsic function stopAllSounds():Void;
intrinsic function toggleHighQuality():Void;

// Movie clips and loading.
intrinsic function duplicateMovieClip(target:Object, newName:String, depth:Number):Void;
intrinsic function removeMovieClip(target:Object):Void;
intrinsic function startDrag(target:Object, lockCenter:Boolean, left:Number, top:Number, right:Number, bottom:Number):Void;
intrinsic function stopDrag():Void;
intrinsic function targetPath(target:Object):String;
intrinsic function getProperty(target:Object, property:Object):Object;
intrinsic function setProperty(target:Object, property:Object, value:Object):Void;
intrinsic function getURL(url:String, window:String, method:String):Void;
intrinsic function loadMovie(url:String, target:Object, method:String):Void;
intrinsic function loadMovieNum(url:String, level:Number, method:String):Void;
intrinsic function loadVariables(url:String, target:Object, method:String):Void;
intrinsic function loadVariablesNum(url:String, level:Number, method:String):Void;
intrinsic function unloadMovie(target:Object):Void;
intrinsic function unloadMovieNum(level:Number):Void;
intrinsic function fscommand(command:String, parameters:Object):Void;

// Printing.
intrinsic function print(target:Object, boundingBox:String):Void;
intrinsic function printAsBitmap(target:Object, boundingBox:String):Void;
intrinsic function printNum(level:Number, boundingBox:String):Void;
intrinsic function printAsBitmapNum(level:Number, boundingBox:String):Void;

// Undocumented player internals.
intrinsic function ASSetPropFlags(target:Object, properties:Object, setFlags:Number, clearFlags:Number):Void;
intrinsic function ASnative(category:Number, index:Number):Function;

// Added in SWF Player 8.
intrinsic function setTimeout():Number;
intrinsic function clearTimeout(timeoutID:Number):Void;
intrinsic function showRedrawRegions(enable:Boolean, color:Number):Void;
