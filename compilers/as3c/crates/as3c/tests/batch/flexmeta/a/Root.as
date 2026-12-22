package a {
	import flash.display.Sprite;
	[Event(name="ping", type="b.PingEvent")]
	[Style(name="tint", type="b.StyleType", inherit="yes")]
	[Style(name="tint", inherit="no")]
	[HostComponent("b.Host")]
	public class Root extends Sprite {
		[ArrayElementType("b.Item")]
		public var items:Array;
		[InstanceType("b.Inst")]
		public var inst:Object;
		private var _v:int;
		[Bindable]
		public function get v():int { return _v; }
		[Bindable]
		public function set v(x:int):void { _v = x; }
		public function Root() {}
	}
}
