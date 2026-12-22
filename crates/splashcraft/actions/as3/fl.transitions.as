// fl.transitions.as — scripted tweens (the fl.transitions component classes).
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package fl.transitions {
// Animates one numeric property of an object from a start value to an end value.
class Tween extends EventDispatcher {
	// The starting value.
	var begin:Number;
	var change:Number;
	// The length of the tween, in frames or seconds.
	var duration:Number;
	// The easing function, such as Regular.easeOut.
	var func:Function;
	// The end value.
	var finish:Number;
	var FPS:Number;
	var isPlaying:Boolean;
	// Whether the tween repeats forever.
	var looping:Boolean;
	var obj:Object;
	var position:Number;
	var prevPos:Number;
	var prevTime:Number;
	// The name of the property being tweened.
	var prop:String;
	var time:Number;
	// Whether duration is in seconds instead of frames.
	var useSeconds:Boolean;
	function Tween(obj:Object, prop:String, func:Function, begin:Number, finish:Number, duration:Number, useSeconds:Boolean = false);
	// Changes the end value and duration, and plays from the current value.
	function continueTo(finish:Number, duration:Number):void;
	function fforward():void;
	function nextFrame():void;
	function prevFrame():void;
	function resume():void;
	function rewind(t:Number = 0):void;
	// Starts the tween from the beginning.
	function start():void;
	// Stops the tween where it is.
	function stop():void;
	// Plays the tween backwards from the current position.
	function yoyo():void;
	event motionChange:TweenEvent;
	event motionFinish:TweenEvent;
	event motionLoop:TweenEvent;
	event motionResume:TweenEvent;
	event motionStart:TweenEvent;
	event motionStop:TweenEvent;
}
// An event from a Tween.
class TweenEvent extends Event {
	static const MOTION_CHANGE:String;
	static const MOTION_FINISH:String;
	static const MOTION_LOOP:String;
	static const MOTION_RESUME:String;
	static const MOTION_START:String;
	static const MOTION_STOP:String;
	// The tween's elapsed time or frame.
	var time:Number;
	// The tweened property's value.
	var position:Number;
	function TweenEvent(type:String, time:Number, position:Number, bubbles:Boolean = false, cancelable:Boolean = false);
}
}
