package foo {
    import flash.display.Sprite;
    public class Bar extends Sprite {
        public var b:Baz;
        public function Bar() { trace(new Baz().x + 1); }
    }
}
