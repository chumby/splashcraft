package tour.pkg {
    import flash.display.*;
    import flash.events.Event;
    use namespace mx_internal;

    [Event(name="change", type="flash.events.Event")]
    [Bindable]
    public dynamic class Tour extends Sprite implements IEventDispatcher, IFoo {
        public static const VERSION:String = "1.0";
        protected var _items:Vector.<Vector.<int>> = new Vector.<Vector.<int>>();
        mx_internal var secret:* = undefined;
        private namespace ns = "http://example.com/ns";

        public function Tour(a:int = 1, b:String = 'x', ...rest) {
            super();
            var f:Function = function(x:Number):Number { return x * x; };
            var g = function named(y) { return arguments.length; };
            label: for (var i:int = 0, j:uint = 10; i < j; i++, --j) {
                if (i % 2) continue label; else if (i > 5) break label;
            }
            do { a <<= 1; } while (a < 100)
            while (false) ;
            switch (b) { case 'x': case "y": a = 2; break; default: a = 3; }
            try { throw new Error("e"); } catch (e:ArgumentError) { } catch (e:*) { trace(e); } finally { a++; }
            with (this) { x = 1; }
            delete this._items[0];
            var t:Boolean = a is int && !(b as String) || typeof a == "number" ? true : false;
            var o:Object = { a: 1, 'b': [1, , 3], 3: null, (b): void 0 };
            var r:RegExp = /^a\/b[c-d]+$/gimsx;
            var bits:int = ~a ^ a & 0xFF | a >>> 2 >> 1 << 3;
            a += 1; a -= 1; a *= 2; a /= 2; a %= 3; a &= 1; a |= 2; a ^= 3; a >>= 1; a >>>= 1;
            var c:Boolean = a === 1 || a !== 2 || a != 3 || a <= 4 || a >= 5 || a in o || a instanceof Object;
            super.foo(1);
            ns::secret = 2;
            this.ns::["dyn"] = 3;
            default xml namespace = "http://example.com";
        }

        override public function get name():String { return "tour"; }
        public function set value(v:Number):void { }
        public native function nat():void;
        final internal function fin():void { }
        CONFIG::debug {
            public function dbg():void { trace("debug"); }
        }
        CONFIG::release public function rel():void { }

        public function xml():XMLList {
            var x:XML = <root a="1" b={this.name}><child id="2">text {1 + 2}</child><!-- comment --><![CDATA[raw <data>]]><empty/></root>;
            var l:XMLList = <><a/><b/></>;
            var q:* = x.child.(@id == "2")..text()[0];
            var at:* = x.@a + x.@*;
            var w:* = x.*;
            for each (var c:XML in x.children()) { trace(c); }
            for (var k:String in o) { }
            var v:Vector.<String> = new <String>["a", "b"];
            return l;
        }
    }
}

interface IFoo extends IBar, IBaz { function foo(a:int):void; }

include "missing_file_for_test.as"

function helper(... args):* { return args; }
var top:int = 1, other = top + 1;
const K = -0.5e-3, H = 0x7fffffff, D = .5;
