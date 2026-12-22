package fl.ik
{
	/** A bone: from its head joint to its tail joint. */
	public class IKBone
	{
		private var _head:IKJoint;
		private var _tail:IKJoint;
		private var _name:String = "";

		public function IKBone(head:IKJoint, tail:IKJoint)
		{
			_head = head;
			_tail = tail;
		}

		public function get headJoint():IKJoint { return _head; }
		public function get tailJoint():IKJoint { return _tail; }
		public function get name():String { return _name; }
		public function set name(value:String):void { _name = value; }
	}
}
