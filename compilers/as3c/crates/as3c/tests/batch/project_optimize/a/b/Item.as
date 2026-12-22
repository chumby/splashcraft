package a.b {
    [Event(name="change", type="flash.events.Event")]
    public class Item extends Base {
        public static var count:int = 0;
        public function Item(v:int) { super(v); count++; }
        override public function toString():String { return "Item" + value; }
    }
}
