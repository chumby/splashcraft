package fl.ik
{
	import flash.events.Event;

	/** Dispatched by an IKMover when a move stops at one of its limits, or after each step. */
	public class IKEvent extends Event
	{
		public static const TIME_LIMIT:String = "timeLimit";
		public static const DISTANCE_LIMIT:String = "distanceLimit";
		public static const ITERATION_LIMIT:String = "iterationLimit";
		public static const SINGLE_STEP:String = "singleStep";

		internal var _iterationCount:int = 0;
		internal var _distance:Number = 0;
		internal var _time:int = 0;
		internal var _joint:IKJoint = null;

		public function IKEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false)
		{
			super(type, bubbles, cancelable);
		}

		public function get iterationCount():int { return _iterationCount; }
		public function get distance():Number { return _distance; }
		public function get time():int { return _time; }
		public function get joint():IKJoint { return _joint; }

		override public function clone():Event
		{
			var e:IKEvent = new IKEvent(type, bubbles, cancelable);
			e._iterationCount = _iterationCount;
			e._distance = _distance;
			e._time = _time;
			e._joint = _joint;
			return e;
		}
	}
}
