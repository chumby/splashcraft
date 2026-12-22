package {
	import flash.display.Sprite;
	[IconFile("a.png")]
	[IconFile("b.png")]
	[SkinState("up")]
	[SkinState("up")]
	[HostComponent]
	[Style(name="x")]
	public class Root extends Sprite {
		[ArrayElementType]
		public var a:Array;
		[SkinPart]
		var b:Sprite;
		[ResourceBundle("r")]
		public var c:String;
		[Style(name="y")]
		public var d:int;
		public function Root() {}
		public function get Root():int { return 1; }
	}
}
