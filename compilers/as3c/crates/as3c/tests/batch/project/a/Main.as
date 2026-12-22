package a {
    import flash.display.Sprite;
    import flash.events.Event;
    import a.b.*;
    
    [SWF(width="400", height="300")]
    public class Main extends Sprite implements IThing {
        [Embedx(source="x.png")] public static var K:String = "k";
        public var items:Vector.<Item> = new Vector.<Item>();
        private var _n:int;
        public function Main() {
            addEventListener(Event.ENTER_FRAME, onFrame);
            items.push(new Item(3));
            trace(Item.count);
        }
        private function onFrame(e:Event):void { _n++; }
        public function get n():int { return _n; }
        public function thing(x:Number):String { return String(x); }
        a_ns function hidden():void {}
    }
}
