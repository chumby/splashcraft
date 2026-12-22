package fl.ik
{
	import flash.display.DisplayObject;
	import flash.geom.Matrix;
	import flash.geom.Point;

	/**
	 * A joint of an armature: where a bone turns. Its instance (if any) turns with it about
	 * the joint. Angles are radians; a joint's angle is relative to its parent's.
	 */
	public class IKJoint
	{
		public static const DOF_STATIONARY:int = 0;
		public static const DOF_ROTATION:int = 1;
		public static const DOF_XTRANS:int = 2;
		public static const DOF_YTRANS:int = 4;
		public static const DOF_ALL:int = 7;

		private var _name:String = "";
		private var _parent:IKJoint = null;
		private var _children:Array = [];
		internal var _bone:IKBone = null;
		private var _speed:Number = 1;

		private var _enabled:int = DOF_ROTATION;
		private var _constrained:int = 0;
		private var _min:Array = [0, 0, 0];
		private var _max:Array = [0, 0, 0];

		private var _springStrength:Number = 0;
		private var _springDamping:Number = 0;

		/** Offset from the parent's joint in the parent's frame (the root's: its place). */
		internal var _offset:Point = new Point();
		/** Angle relative to the parent. */
		internal var _angle:Number = 0;
		/**
		 * The bone ending here turned on its own about the parent joint, its siblings staying
		 * (a drag across a branch), from where it was loaded.
		 */
		internal var _swing:Number = 0;
		/** The angle it was loaded with (limits are about it). */
		internal var _restAngle:Number = 0;
		/** Translation along the parent's axes from the loaded offset. */
		internal var _xTrans:Number = 0;
		internal var _yTrans:Number = 0;

		/** World (container) place and angle, worked out by IKArmature. */
		internal var _world:Point = new Point();
		internal var _worldAngle:Number = 0;

		internal var _instance:DisplayObject = null;
		internal var _instanceName:String = "";
		internal var _transformationPoint:Point = new Point();
		/** The instance's matrix and its joint when loaded. */
		internal var _baseMatrix:Matrix = null;
		internal var _baseWorld:Point = null;
		internal var _baseAngle:Number = 0;

		public function IKJoint()
		{
		}

		public function get name():String { return _name; }
		public function set name(value:String):void { _name = value; }
		public function get speed():Number { return _speed; }
		public function set speed(value:Number):void { _speed = Math.max(0, Math.min(1, value)); }
		public function get parent():IKJoint { return _parent; }
		public function set parent(value:IKJoint):void { _parent = value; }
		public function get bone():IKBone { return _bone; }

		internal function addChild(j:IKJoint):void
		{
			_children.push(j);
			j._parent = this;
		}

		public function getChildAt(index:int):IKJoint
		{
			return (index >= 0 && index < _children.length) ? IKJoint(_children[index]) : null;
		}

		public function getChildIndex(child:IKJoint):int { return _children.indexOf(child); }
		public function get numChildren():int { return _children.length; }

		private static function slot(dof:int):int
		{
			return dof == DOF_XTRANS ? 1 : (dof == DOF_YTRANS ? 2 : 0);
		}

		public function isEnabled(dof:int):Boolean { return (_enabled & dof) != 0; }
		public function setEnabled(dof:int, on:Boolean):void
		{
			_enabled = on ? (_enabled | dof) : (_enabled & ~dof);
		}
		public function get rotationEnabled():Boolean { return isEnabled(DOF_ROTATION); }
		public function set rotationEnabled(v:Boolean):void { setEnabled(DOF_ROTATION, v); }
		public function get xTranslationEnabled():Boolean { return isEnabled(DOF_XTRANS); }
		public function set xTranslationEnabled(v:Boolean):void { setEnabled(DOF_XTRANS, v); }
		public function get yTranslationEnabled():Boolean { return isEnabled(DOF_YTRANS); }
		public function set yTranslationEnabled(v:Boolean):void { setEnabled(DOF_YTRANS, v); }

		public function isConstrained(dof:int):Boolean { return (_constrained & dof) != 0; }
		public function setConstrained(dof:int, on:Boolean):void
		{
			_constrained = on ? (_constrained | dof) : (_constrained & ~dof);
		}
		public function get rotationConstrained():Boolean { return isConstrained(DOF_ROTATION); }
		public function set rotationConstrained(v:Boolean):void { setConstrained(DOF_ROTATION, v); }
		public function get xTranslationConstrained():Boolean { return isConstrained(DOF_XTRANS); }
		public function set xTranslationConstrained(v:Boolean):void { setConstrained(DOF_XTRANS, v); }
		public function get yTranslationConstrained():Boolean { return isConstrained(DOF_YTRANS); }
		public function set yTranslationConstrained(v:Boolean):void { setConstrained(DOF_YTRANS, v); }

		public function getRelativeJointMinValue(dof:int):Number { return _min[slot(dof)]; }
		public function getRelativeJointMaxValue(dof:int):Number { return _max[slot(dof)]; }
		internal function setLimits(dof:int, min:Number, max:Number):void
		{
			_min[slot(dof)] = min;
			_max[slot(dof)] = max;
		}
		public function get rotationMin():Number { return _min[0]; }
		public function set rotationMin(v:Number):void { _min[0] = v; }
		public function get rotationMax():Number { return _max[0]; }
		public function set rotationMax(v:Number):void { _max[0] = v; }
		public function get xTranslationMin():Number { return _min[1]; }
		public function set xTranslationMin(v:Number):void { _min[1] = v; }
		public function get xTranslationMax():Number { return _max[1]; }
		public function set xTranslationMax(v:Number):void { _max[1] = v; }
		public function get yTranslationMin():Number { return _min[2]; }
		public function set yTranslationMin(v:Number):void { _min[2] = v; }
		public function get yTranslationMax():Number { return _max[2]; }
		public function set yTranslationMax(v:Number):void { _max[2] = v; }

		/** The joint's current values: its turn from where it was loaded, its translations. */
		public function get rotation():Number { return _angle - _restAngle; }
		public function get xTranslation():Number { return _xTrans; }
		public function get yTranslation():Number { return _yTrans; }
		public function getJointValue(dof:int):Number
		{
			return dof == DOF_XTRANS ? _xTrans : (dof == DOF_YTRANS ? _yTrans : rotation);
		}

		public function get springStrength():Number { return _springStrength; }
		public function set springStrength(v:Number):void { _springStrength = Math.max(0, Math.min(100, v)); }
		public function get springDamping():Number { return _springDamping; }
		public function set springDamping(v:Number):void { _springDamping = Math.max(0, Math.min(100, v)); }

		/** Where the joint is, in its armature's container. */
		public function get position():Point { return _world.clone(); }

		/** The joint's place in its instance (the instance's transformation point). */
		public function getTransformationPoint():Point { return _transformationPoint.clone(); }

		/** The display object turning with the joint, or null. */
		public function getInstance():DisplayObject { return _instance; }

		/**
		 * A rotation turned to lie within the joint's limits, about the angle it was loaded
		 * with; the limits are angles in [0, 2π) (a minimum above π is a negative angle).
		 */
		/** A translation (from where it was loaded) within the joint's limits for it. */
		internal function limitTranslation(dof:int, v:Number):Number
		{
			if (!isConstrained(dof))
				return v;
			var lo:Number = Math.min(_min[slot(dof)], _max[slot(dof)]);
			var hi:Number = Math.max(_min[slot(dof)], _max[slot(dof)]);
			return Math.max(lo, Math.min(hi, v));
		}

		/** A turn of a bone starting here (from where it was loaded) within the joint's limits. */
		internal function limitSwing(s:Number):Number
		{
			return limitAngle(_restAngle + s) - _restAngle;
		}

		internal function limitAngle(a:Number):Number
		{
			if (!rotationConstrained)
				return a;
			var min:Number = _min[0];
			var max:Number = _max[0];
			if (min > Math.PI) min -= 2 * Math.PI;
			if (max > Math.PI) max -= 2 * Math.PI;
			if (min > max) { var t:Number = min; min = max; max = t; }
			var r:Number = a - _restAngle;
			while (r > Math.PI) r -= 2 * Math.PI;
			while (r < -Math.PI) r += 2 * Math.PI;
			if (r < min) r = min;
			if (r > max) r = max;
			return _restAngle + r;
		}
	}
}
