package p {
    import flash.display.Sprite;
    import fl.transitions.Tween;
    import fl.transitions.easing.Regular;
    import fl.motion.Color;
    public class M extends Sprite {
        public function M() {
            var t:Tween = new Tween(this, "x", Regular.easeOut, 0, 100, 1, true);
            var c:Color = new Color();
            transform.colorTransform = c;
        }
    }
}
