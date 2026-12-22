package app {
	import flash.display.Sprite;
	public class Main extends Sprite {
		[Embed(source="dot.png")]
		public static const Dot:Class;
		[Embed(source="dot.png", scaleGridTop="1", scaleGridBottom="2", scaleGridLeft="1", scaleGridRight="3")]
		private var Grid:Class;
		[Embed(source="blob.dat", mimeType="application/octet-stream")]
		public static const Blob:Class;
		[Embed(source="conf.xml")]
		public static const Conf:Class;
		[Embed(source="missing.png")]
		public static const Gone:Class;
		public function Main() {
			super();
			trace(Dot, Grid, Blob, Conf, Gone);
		}
	}
}
