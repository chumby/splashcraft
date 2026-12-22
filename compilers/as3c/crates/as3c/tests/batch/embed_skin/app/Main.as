package app {
    import flash.display.Sprite;
    public class Main extends Sprite {
        [Embed(skinClass="app.Skin")]
        public static var S:Class;
        [Embed(mimeType="skin")]
        public static var A:Class;
        public function Main() { trace(S, A); }
    }
}
