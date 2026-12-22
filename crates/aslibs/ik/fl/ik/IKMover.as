package fl.ik
{
	import flash.events.EventDispatcher;
	import flash.geom.Point;
	import flash.utils.getTimer;

	/** Moves a joint of an armature toward a point from code, the bones following. */
	public class IKMover extends EventDispatcher
	{
		private var _joint:IKJoint;
		private var _local:Point = new Point();
		private var _armature:IKArmature = null;

		private var _limitByTime:Boolean = false;
		private var _timeLimit:int = 0;
		private var _limitByIteration:Boolean = true;
		private var _iterationLimit:int = 10;
		private var _limitByDistance:Boolean = false;
		private var _distanceLimit:Number = 0;
		private var _stepCount:int = 0;

		/**
		 * `endJoint` the joint to move; `targetIn` the point of it that moves (container
		 * coordinates; its joint when null).
		 */
		public function IKMover(endJoint:IKJoint, targetIn:Point)
		{
			_joint = endJoint;
			for (var i:int = 0; i < IKManager.numArmatures; i++)
			{
				var a:IKArmature = IKManager.getArmatureAt(i);
				if (a.joints.indexOf(endJoint) >= 0)
				{
					_armature = a;
					break;
				}
			}
			if (_armature && targetIn)
				_local = _armature.toJoint(endJoint, targetIn);
		}

		public function get limitByTime():Boolean { return _limitByTime; }
		public function set limitByTime(v:Boolean):void { _limitByTime = v; }
		public function get timeLimit():int { return _timeLimit; }
		public function set timeLimit(v:int):void { _timeLimit = v; }
		public function get limitByIteration():Boolean { return _limitByIteration; }
		public function set limitByIteration(v:Boolean):void { _limitByIteration = v; }
		public function get iterationLimit():int { return _iterationLimit; }
		public function set iterationLimit(v:int):void { _iterationLimit = v; }
		public function get limitByDistance():Boolean { return _limitByDistance; }
		public function set limitByDistance(v:Boolean):void { _limitByDistance = v; }
		public function get distanceLimit():Number { return _distanceLimit; }
		public function set distanceLimit(v:Number):void { _distanceLimit = v; }
		/** Passes the last move took. */
		public function get stepCount():int { return _stepCount; }

		/** Moves the joint's point toward `target` (container coordinates). */
		public function moveTo(target:Point):void
		{
			if (!_armature)
				return;
			var start:int = getTimer();
			var limit:int = _limitByIteration ? Math.max(1, _iterationLimit) : 1000;
			var d:Number = Number.MAX_VALUE;
			var why:String = IKEvent.ITERATION_LIMIT;
			_stepCount = 0;
			while (_stepCount < limit)
			{
				d = _armature.solve(_joint, _local, target, 1);
				_stepCount++;
				var step:IKEvent = new IKEvent(IKEvent.SINGLE_STEP);
				fill(step, d, start);
				dispatchEvent(step);
				if (_limitByDistance && d <= _distanceLimit)
				{
					why = IKEvent.DISTANCE_LIMIT;
					break;
				}
				if (_limitByTime && getTimer() - start >= _timeLimit)
				{
					why = IKEvent.TIME_LIMIT;
					break;
				}
				if (d < 0.05)
				{
					why = IKEvent.DISTANCE_LIMIT;
					break;
				}
			}
			_armature.apply();
			var e:IKEvent = new IKEvent(why);
			fill(e, d, start);
			dispatchEvent(e);
		}

		private function fill(e:IKEvent, d:Number, start:int):void
		{
			e._iterationCount = _stepCount;
			e._distance = d;
			e._time = getTimer() - start;
			e._joint = _joint;
		}
	}
}
