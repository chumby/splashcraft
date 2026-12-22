// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class AsBroadcaster
{
	var _listeners:Array;

	function addListener(listener:Object):Boolean;
	function removeListener(listener:Object):Boolean;
	function broadcastMessage(eventName:String):Void;

	static function initialize(target:Object):Void;
}
