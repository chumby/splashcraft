package {
    import flash.display.Sprite;
    import app.Cls;
    public class Top extends Sprite {
        [Embed(source="shader.pbj")]
        public static var Sh:Class;
        public function Top() { trace(Sh, Cls, Cls.Fx); }
    }
}
