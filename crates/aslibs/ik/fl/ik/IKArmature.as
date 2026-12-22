package fl.ik
{
	import flash.display.DisplayObject;
	import flash.display.DisplayObjectContainer;
	import flash.geom.Matrix;
	import flash.geom.Point;

	/** An armature: a tree of joints and bones, its instances in a container. */
	public class IKArmature
	{
		private var _name:String;
		private var _root:IKJoint = null;
		private var _joints:Array = [];
		private var _bones:Array = [];
		private var _container:DisplayObjectContainer = null;
		private var _springsEnabled:Boolean = true;
		/** A shape armature's outline (null for an armature of instances). */
		private var _shape:IKShape = null;

		public function IKArmature(name:String)
		{
			_name = name;
		}

		public function get name():String { return _name; }
		public function get rootJoint():IKJoint { return _root; }
		public function get container():DisplayObjectContainer { return _container; }
		public function get springsEnabled():Boolean { return _springsEnabled; }
		public function set springsEnabled(value:Boolean):void { _springsEnabled = value; }

		internal function setRoot(j:IKJoint):void { _root = j; }
		internal function setShape(s:IKShape):void { _shape = s; }

		internal function addJoint(j:IKJoint):void { _joints.push(j); }
		internal function addBone(b:IKBone):void { _bones.push(b); }
		internal function get joints():Array { return _joints; }

		public function getBoneByName(name:String):IKBone
		{
			for each (var b:IKBone in _bones)
				if (b.name == name)
					return b;
			return null;
		}

		/**
		 * Binds the joints to the container's children named like their instances (now, or
		 * as soon as they are there: a timeline's children may come after its constructor).
		 */
		public function registerElements(container:DisplayObjectContainer):void
		{
			_container = container;
			bind();
		}

		/** Each joint's place and angle as loaded (what its instance is placed for). */
		internal function rest():void
		{
			update();
			for each (var j:IKJoint in _joints)
			{
				j._baseWorld = j._world.clone();
				j._baseAngle = j._worldAngle;
			}
		}

		/** Finds the instances not found yet; true when every joint with one has it. */
		internal function bind():Boolean
		{
			var all:Boolean = !_shape || _shape.bind(_container);
			for each (var j:IKJoint in _joints)
			{
				if (j._instance || !j._instanceName)
					continue;
				j._instance = _container ? _container.getChildByName(j._instanceName) : null;
				if (j._instance)
					j._baseMatrix = j._instance.transform.matrix.clone();
				else
					all = false;
			}
			return all;
		}

		/**
		 * The joint whose instance is `instance` (or holds it), or null. In a shape armature,
		 * a press on the shape (at `at`, container coordinates) takes the nearest bone's head joint.
		 */
		public function findJointForInstance(instance:Object, at:Point = null):IKJoint
		{
			bind();
			var d:DisplayObject = instance as DisplayObject;
			while (d)
			{
				if (_shape && d == _shape.instance)
					return _shape.grab(_joints, at ? at : new Point(d.x, d.y));
				for each (var j:IKJoint in _joints)
					if (j._instance == d)
						return j;
				if (d == _container)
					break;
				d = d.parent;
			}
			return null;
		}

		/** Works the joints' places and angles out down the tree. */
		internal function update():void
		{
			if (_root)
				place(_root, null);
		}

		private function place(j:IKJoint, p:IKJoint):void
		{
			var ox:Number = j._offset.x + j._xTrans;
			var oy:Number = j._offset.y + j._yTrans;
			if (p)
			{
				// A swung bone's offset turns with it (its own turn about the parent joint).
				var at:Number = p._worldAngle + j._swing;
				var c:Number = Math.cos(at);
				var s:Number = Math.sin(at);
				j._world.x = p._world.x + c * ox - s * oy;
				j._world.y = p._world.y + s * ox + c * oy;
				j._worldAngle = at + j._angle;
			}
			else
			{
				j._world.x = ox;
				j._world.y = oy;
				j._worldAngle = j._angle;
			}
			for (var i:int = 0; i < j.numChildren; i++)
				place(j.getChildAt(i), j);
		}

		/** Each instance turned and moved with its joint from where it was loaded (a shape bent). */
		internal function apply():void
		{
			bind();
			if (_shape && _shape.instance)
				_shape.bend(_joints);
			for each (var j:IKJoint in _joints)
			{
				if (!j._instance || !j._baseMatrix)
					continue;
				var m:Matrix = j._baseMatrix.clone();
				m.translate(-j._baseWorld.x, -j._baseWorld.y);
				m.rotate(j._worldAngle - j._baseAngle);
				m.translate(j._world.x, j._world.y);
				j._instance.transform.matrix = m;
			}
		}

		/**
		 * Cyclic coordinate descent: turns the joints from `joint` up to the root so that
		 * `local` (a point in `joint`'s frame) comes to `target` (container coordinates).
		 * Returns the distance left.
		 */
		internal function solve(joint:IKJoint, local:Point, target:Point, passes:int):Number
		{
			var e:Point = new Point();
			for (var n:int = 0; n < passes; n++)
			{
				// An instance's own joint turns first (a shape's grabbed joint is the bone's
				// tail: nothing of its own turns).
				if (!_shape)
					turn(joint, joint, local, target, e);
				// Then each bone up: its head joint turns while it starts no other bone; at a
				// branch the bone alone swings about it and nothing above moves (as legacy 5.5
				// drags it).
				for (var c:IKJoint = joint; c.parent; c = c.parent)
				{
					var h:IKJoint = c.parent;
					if (h.numChildren > 1)
					{
						if (h.rotationEnabled && h.speed > 0)
						{
							var d:Number = aim(h, joint, local, target, e);
							c._swing = h.limitSwing(c._swing + d * h.speed);
							place(c, h);
						}
						break;
					}
					turn(h, joint, local, target, e);
				}
				effector(joint, local, e);
				if (Point.distance(e, target) < 0.05)
					break;
			}
			effector(joint, local, e);
			return Point.distance(e, target);
		}

		/** The turn about `pivot` taking the effector toward `target`. */
		private function aim(pivot:IKJoint, joint:IKJoint, local:Point, target:Point, e:Point):Number
		{
			effector(joint, local, e);
			// The point on the pivot itself: no turn brings it anywhere.
			if (Math.abs(e.x - pivot._world.x) < 1e-6 && Math.abs(e.y - pivot._world.y) < 1e-6)
				return 0;
			var a1:Number = Math.atan2(e.y - pivot._world.y, e.x - pivot._world.x);
			var a2:Number = Math.atan2(target.y - pivot._world.y, target.x - pivot._world.x);
			var d:Number = a2 - a1;
			while (d > Math.PI) d -= 2 * Math.PI;
			while (d < -Math.PI) d += 2 * Math.PI;
			return d;
		}

		/**
		 * Joint `j` turned (with every bone starting there) toward the target, then slid along
		 * its parent's axes by its translations (within their limits), as SplashCraft's
		 * authoring drags do. Legacy 5.5's runtime slides inconsistently (the wrong way, past
		 * its limit); not copied.
		 */
		private function turn(j:IKJoint, joint:IKJoint, local:Point, target:Point, e:Point):void
		{
			if (j.rotationEnabled && j.speed > 0)
			{
				j._angle = j.limitAngle(j._angle + aim(j, joint, local, target, e) * j.speed);
				place(j, j.parent);
			}
			if (!j.xTranslationEnabled && !j.yTranslationEnabled)
				return;
			effector(joint, local, e);
			var axes:Number = j.parent ? j.parent._worldAngle + j._swing : 0;
			var c:Number = Math.cos(axes), s:Number = Math.sin(axes);
			var dx:Number = target.x - e.x, dy:Number = target.y - e.y;
			if (j.xTranslationEnabled)
				j._xTrans = j.limitTranslation(IKJoint.DOF_XTRANS, j._xTrans + c * dx + s * dy);
			if (j.yTranslationEnabled)
				j._yTrans = j.limitTranslation(IKJoint.DOF_YTRANS, j._yTrans - s * dx + c * dy);
			place(j, j.parent);
		}


		/** `local` in `joint`'s frame, in container coordinates. */
		internal function effector(joint:IKJoint, local:Point, out:Point):void
		{
			var c:Number = Math.cos(joint._worldAngle);
			var s:Number = Math.sin(joint._worldAngle);
			out.x = joint._world.x + c * local.x - s * local.y;
			out.y = joint._world.y + s * local.x + c * local.y;
		}

		/** A container point in `joint`'s frame. */
		internal function toJoint(joint:IKJoint, p:Point):Point
		{
			var c:Number = Math.cos(joint._worldAngle);
			var s:Number = Math.sin(joint._worldAngle);
			var dx:Number = p.x - joint._world.x;
			var dy:Number = p.y - joint._world.y;
			return new Point(c * dx + s * dy, -s * dx + c * dy);
		}
	}
}
