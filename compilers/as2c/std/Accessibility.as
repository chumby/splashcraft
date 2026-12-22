// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Accessibility
{
	static function isActive():Boolean;
	static function updateProperties():Void;
	static function sendEvent(target:MovieClip, childID:Object, eventType:Object, nonHTML:Boolean):Void;
}
