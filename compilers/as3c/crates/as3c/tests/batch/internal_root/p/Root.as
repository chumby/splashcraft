package p {
	import flash.display.Sprite;
	internal class Root extends Sprite {
		private var h:Helper;
		public function Root() {
			h = new Helper();
			h.n = 2;
			trace(h.make());
		}
	}
}
