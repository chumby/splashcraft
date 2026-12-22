// fl.transitions.easing.as — easing functions for Tween.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package fl.transitions.easing {
// Easing that overshoots slightly past its ends.
class Back {
	// Starts slowly and speeds up.
	static function easeIn(t:Number, b:Number, c:Number, d:Number, s:Number = 0):Number;
	// Slows down toward the end.
	static function easeOut(t:Number, b:Number, c:Number, d:Number, s:Number = 0):Number;
	static function easeInOut(t:Number, b:Number, c:Number, d:Number, s:Number = 0):Number;
}
// Easing that bounces at its end like a dropped ball.
class Bounce {
	// Starts slowly and speeds up.
	static function easeIn(t:Number, b:Number, c:Number, d:Number):Number;
	// Slows down toward the end.
	static function easeOut(t:Number, b:Number, c:Number, d:Number):Number;
	static function easeInOut(t:Number, b:Number, c:Number, d:Number):Number;
}
// Easing that springs past its end and oscillates.
class Elastic {
	// Starts slowly and speeds up.
	static function easeIn(t:Number, b:Number, c:Number, d:Number, a:Number = 0, p:Number = 0):Number;
	// Slows down toward the end.
	static function easeOut(t:Number, b:Number, c:Number, d:Number, a:Number = 0, p:Number = 0):Number;
	static function easeInOut(t:Number, b:Number, c:Number, d:Number, a:Number = 0, p:Number = 0):Number;
}
// Linear motion with no easing.
class None {
	// Starts slowly and speeds up.
	static function easeIn(t:Number, b:Number, c:Number, d:Number):Number;
	// Slows down toward the end.
	static function easeOut(t:Number, b:Number, c:Number, d:Number):Number;
	static function easeInOut(t:Number, b:Number, c:Number, d:Number):Number;
	// Constant speed from start to end.
	static function easeNone(t:Number, b:Number, c:Number, d:Number):Number;
}
// Easing with steady acceleration or deceleration.
class Regular {
	// Starts slowly and speeds up.
	static function easeIn(t:Number, b:Number, c:Number, d:Number):Number;
	// Slows down toward the end.
	static function easeOut(t:Number, b:Number, c:Number, d:Number):Number;
	static function easeInOut(t:Number, b:Number, c:Number, d:Number):Number;
}
// Easing with strong acceleration or deceleration.
class Strong {
	// Starts slowly and speeds up.
	static function easeIn(t:Number, b:Number, c:Number, d:Number):Number;
	// Slows down toward the end.
	static function easeOut(t:Number, b:Number, c:Number, d:Number):Number;
	static function easeInOut(t:Number, b:Number, c:Number, d:Number):Number;
}
}
