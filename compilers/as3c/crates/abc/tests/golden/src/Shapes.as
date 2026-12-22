package shapes {
    import flash.display.Sprite;
    import flash.events.Event;

    [Event(name="change", type="flash.events.Event")]
    public class Shapes extends Sprite implements IThing {
        public static const NAMES:Array = ["a", "b"];
        private static var count:uint = 4294967295;
        protected var ratio:Number = 0.1;
        internal var v:Vector.<String> = new Vector.<String>();
        public const NEG:int = -42;
        public var big:Number = 1e21;
        public var s:String = "xé😀";

        public function Shapes(n:int = 3, name:String = null, ok:Boolean = true, ...rest) {
            super();
            try {
                draw(n);
            } catch (e:RangeError) {
                trace(e.message);
            } catch (e:Error) {
                throw e;
            } finally {
                count++;
            }
            addEventListener(Event.ENTER_FRAME, function (ev:Event):void { ratio *= 2; });
        }

        public function draw(n:int):String {
            switch (n) {
                case 0: return "zero";
                case 1: return "one";
                case 5: return "five";
                default:
                    for (var i:int = 0; i < n; i++) {
                        if (i % 2 == 0) continue;
                        graphics.lineTo(i, i * ratio);
                    }
            }
            for each (var x:* in NAMES) trace(x);
            for (var k:String in this) trace(k);
            var xml:XML = <root a="1"><child>{n}</child></root>;
            trace(xml.child.(@id == "2"), xml..child, xml.@a);
            with (graphics) { clear(); }
            return n is int ? String(n) : null;
        }

        public function get thing():int { return 1; }
        public function set thing(value:int):void { ratio = value; }
        override public function toString():String { return "Shapes"; }
    }
}
