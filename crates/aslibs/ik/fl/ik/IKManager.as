package fl.ik
{
	import flash.display.DisplayObject;
	import flash.display.DisplayObjectContainer;
	import flash.display.Stage;
	import flash.events.Event;
	import flash.events.EventDispatcher;
	import flash.events.MouseEvent;
	import flash.geom.Point;
	import flash.utils.Dictionary;

	/**
	 * The movie's runtime armatures: made from the armature descriptions published movies
	 * hand over, found by index or name, and dragged with the mouse while tracked.
	 */
	public class IKManager extends EventDispatcher
	{
		private static var _armatures:Array = [];
		private static var _tracked:Dictionary = new Dictionary(true);
		private static var _trackedObjects:Dictionary = new Dictionary(true);
		private static var _trackAll:Boolean = false;
		private static var _stage:DisplayObjectContainer = null;
		private static var _listening:Stage = null;

		/** The armature being dragged, its joint and the point grabbed (in the joint's frame). */
		private static var _dragArmature:IKArmature = null;
		private static var _dragJoint:IKJoint = null;
		private static var _dragLocal:Point = null;

		public function IKManager()
		{
		}

		public static function get numArmatures():int { return _armatures.length; }

		public static function getArmatureAt(index:int):IKArmature
		{
			return (index >= 0 && index < _armatures.length) ? IKArmature(_armatures[index]) : null;
		}

		public static function getArmatureByName(name:String):IKArmature
		{
			for each (var a:IKArmature in _armatures)
				if (a.name == name)
					return a;
			return null;
		}

		/** Where mouse events are listened for (by default the armatures' stage). */
		public static function setStage(stage:DisplayObjectContainer):void
		{
			_stage = stage;
			listen(stage ? stage.stage : null);
		}

		/** Tracks every armature with the mouse (or stops). */
		public static function trackAllArmatures(enable:Boolean = true):void
		{
			_trackAll = enable;
			for each (var a:IKArmature in _armatures)
				trackIKArmature(a, enable);
		}

		/** Lets the mouse drag `armature`'s instances (or stops it). */
		public static function trackIKArmature(armature:IKArmature, enable:Boolean = true):void
		{
			if (!armature)
				return;
			if (enable)
				_tracked[armature] = true;
			else
				delete _tracked[armature];
			if (enable)
				watch(armature.container);
		}

		/** Lets the mouse drag one instance of an armature (or stops it). */
		public static function trackIKObject(object:DisplayObject, enable:Boolean = true):void
		{
			if (!object)
				return;
			if (enable)
				_trackedObjects[object] = true;
			else
				delete _trackedObjects[object];
			watch(object.parent);
		}

		/** The armature described by `xml` (a `<BridgeTree>`), its instances in `container`. */
		public static function loadXMLFromStringForArmature(xml:String, container:DisplayObjectContainer):IKArmature
		{
			return parseXMLForArmature(new XML(xml), container);
		}

		/** The armatures described by `xml`, their instances on `stage`. */
		public static function loadXMLFromString(xml:String, stage:Stage):void
		{
			parseXMLForArmature(new XML(xml), stage);
		}

		public static function parseXMLForArmature(xml:XML, container:DisplayObjectContainer):IKArmature
		{
			var armature:IKArmature = new IKArmature(String(xml.@name));
			var tree:XML = xml.BridgeNodes.BridgeNode.SymbolTree[0];
			var shape:XML = xml.BridgeNodes.BridgeNode.ShapeTree[0];
			if (shape)
			{
				// A shape armature: its joints have no instances, its outline bends.
				tree = shape;
				armature.setShape(new IKShape(shape));
			}
			if (!tree)
				return armature;
			armature.springsEnabled = String(tree.@springsEnabled) != "false";
			var root:XML = shape ? tree.shapeNode[0] : tree.symbolNode[0];
			if (root)
				armature.setRoot(joint(armature, root, null));
			armature.rest();
			armature.registerElements(container);
			_armatures.push(armature);
			if (_trackAll)
				trackIKArmature(armature, true);
			return armature;
		}

		private static function num(x:XMLList, otherwise:Number = 0):Number
		{
			var s:String = String(x);
			return s.length ? Number(s) : otherwise;
		}

		private static function joint(armature:IKArmature, node:XML, parent:IKJoint):IKJoint
		{
			var j:IKJoint = new IKJoint();
			var shape:Boolean = node.localName() == "shapeNode";
			j.name = String(shape ? node.@name : node.@ikNode);
			j._instanceName = shape ? "" : String(node.@instanceName);
			j._transformationPoint = new Point(num(node.@xformPtX), num(node.@xformPtY));
			j.speed = num(node.@speed, 1);
			j.springStrength = num(node.@springStrength);
			j.springDamping = num(node.@springDamping);
			j.rotationEnabled = String(node.@rotation) == "true";
			j.rotationConstrained = String(node.@rotationconstrained) == "true";
			j.setLimits(IKJoint.DOF_ROTATION, num(node.@rotminval), num(node.@rotmaxval));
			j.xTranslationEnabled = String(node.@xtrans) == "true";
			j.xTranslationConstrained = String(node.@xconstrained) == "true";
			j.setLimits(IKJoint.DOF_XTRANS, num(node.@xminval), num(node.@xmaxval));
			j.yTranslationEnabled = String(node.@ytrans) == "true";
			j.yTranslationConstrained = String(node.@yconstrained) == "true";
			j.setLimits(IKJoint.DOF_YTRANS, num(node.@yminval), num(node.@ymaxval));
			var st:XML = node.states.state[0];
			if (st)
			{
				j._offset = new Point(num(st.@x), num(st.@y));
				j._angle = num(st.@angle);
			}
			j._restAngle = j._angle;
			armature.addJoint(j);
			if (parent)
			{
				parent.addChild(j);
				var b:IKBone = new IKBone(parent, j);
				b.name = String(node.@ikBoneName);
				j._bone = b;
				armature.addBone(b);
			}
			for each (var c:XML in (shape ? node.shapeNode : node.symbolNode))
				joint(armature, c, j);
			return j;
		}

		/** Listens for presses on `c`'s stage once it has one. */
		private static function watch(c:DisplayObjectContainer):void
		{
			if (!c)
				return;
			if (c.stage)
				listen(c.stage);
			else
			{
				// A root timeline is on the stage without being added to it: look each frame.
				c.addEventListener(Event.ADDED_TO_STAGE, onAdded, false, 0, true);
				c.addEventListener(Event.ENTER_FRAME, onAdded, false, 0, true);
			}
		}

		private static function onAdded(e:Event):void
		{
			var c:DisplayObjectContainer = e.currentTarget as DisplayObjectContainer;
			if (c && c.stage)
			{
				c.removeEventListener(Event.ADDED_TO_STAGE, onAdded);
				c.removeEventListener(Event.ENTER_FRAME, onAdded);
				listen(c.stage);
			}
		}

		private static function listen(s:Stage):void
		{
			if (!s || s == _listening)
				return;
			if (_listening)
				_listening.removeEventListener(MouseEvent.MOUSE_DOWN, onMouseDown);
			_listening = s;
			s.addEventListener(MouseEvent.MOUSE_DOWN, onMouseDown, false, 0, true);
		}

		private static function onMouseDown(e:MouseEvent):void
		{
			var target:DisplayObject = e.target as DisplayObject;
			for each (var a:IKArmature in _armatures)
			{
				if (!a.container)
					continue;
				var at:Point = a.container.globalToLocal(new Point(e.stageX, e.stageY));
				var j:IKJoint = a.findJointForInstance(target, at);
				if (!j)
					continue;
				if (!_tracked[a] && !_trackedObjects[j.getInstance()])
					continue;
				_dragArmature = a;
				_dragJoint = j;
				_dragLocal = a.toJoint(j, at);
				_listening.addEventListener(MouseEvent.MOUSE_MOVE, onMouseMove, false, 0, true);
				_listening.addEventListener(MouseEvent.MOUSE_UP, onMouseUp, false, 0, true);
				return;
			}
		}

		private static function onMouseMove(e:MouseEvent):void
		{
			if (!_dragArmature)
				return;
			var t:Point = _dragArmature.container.globalToLocal(new Point(e.stageX, e.stageY));
			_dragArmature.solve(_dragJoint, _dragLocal, t, 10);
			_dragArmature.apply();
			e.updateAfterEvent();
		}

		private static function onMouseUp(e:MouseEvent):void
		{
			_dragArmature = null;
			_dragJoint = null;
			if (_listening)
			{
				_listening.removeEventListener(MouseEvent.MOUSE_MOVE, onMouseMove);
				_listening.removeEventListener(MouseEvent.MOUSE_UP, onMouseUp);
			}
		}
	}
}
