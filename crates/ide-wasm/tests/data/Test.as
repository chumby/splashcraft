package
{
	import flash.display.Sprite;
	import flash.utils.ByteArray;
	import libs.CLib;
	import libs.RLib;

	/** The calls of reference.mjs, on the converted modules. */
	public class Test extends Sprite
	{
		private static const LONGS:String = "@LONGS@";
		private var c:CLib;
		private var r:RLib;

		private function hex(n:int):String { return uint(n).toString(16); }
		private function long(l:int, h:int):String { return hex(h) + ":" + hex(l); }
		private function num(v:Number):String
		{
			var b:ByteArray = new ByteArray();
			b.writeDouble(v);
			b.position = 0;
			var h:int = b.readInt();
			return hex(h) + ":" + hex(b.readInt());
		}
		private function mix(h:int, v:int):int { return h * 31 + v; }

		public function Test()
		{
			c = new CLib({env: {
				report: function(i:int, s:Number):void { trace("report", i, num(s)); },
				scale: function(x:Number, i:int):Number { return x * i; }
			}});
			r = new RLib();
			clib();
			rlib();
		}

		private function clib():void
		{
			var i:int, n:int, o:int, x:Number, s:String;
			trace("greeting", c.readString(c.greeting()));
			var p:int = c.buffer();
			n = c.writeString(p, "The quick brown fox jumps over the lazy dog");
			trace("crc32", hex(c.crc32(p, n)), hex(c.crc32(p, 0)));
			i = c.fnv64(p, n);
			trace("fnv64", long(i, c.$hi));
			for (o = 0; o < 3; o++)
			{
				c.memory.position = p;
				for (i = 0, x = 7; i < 200; i++) { x = (x * 69069 + 1) % 65521; c.memory.writeInt(x - 30000); }
				c.sort(p, 200, o);
				c.memory.position = p;
				var a:Array = [];
				for (i = 0; i < 200; i++) a.push(c.memory.readInt());
				trace("sort", o, a.join());
			}
			trace("orbit", num(c.orbit(2000)));
			trace("floats", num(c.floats(1.7, 0.3, 500)));
			for each (s in ["", "abcde", "dddeeecabx", "zzfaa", "ccbbaaedc!"])
			{
				n = c.writeString(p, s);
				c.memory[p + n] = 0;
				trace("tokens", c.tokens(p));
			}
			trace("collatz", c.collatz(27, 0), c.collatz(63728127, 0), c.collatz(1, 0x200000));
			for each (var v:Array in [[0, 0], [7, 0], [0, 1], [0x7de98115, 0x112210f4], [-1, -1]])
			{
				n = c.digits(v[0], v[1], p);
				trace("digits", c.readString(p, n));
			}
			trace("callback", num(c.callback(4)));
			trace("count", c.count(4), c.count(-10), c.count(0));
			trace("divide", c.divide(-7, 2), c.divide(100, -7));
			try { c.divide(1, 0); trace("no trap"); } catch (e:Error) { trace("trap"); }
			trace("after", c.count(1));
			trace("grow", c.grow(2), c.grow(1));
		}

		private function rlib():void
		{
			var q:int = r.alloc(4096);
			var n:int = r.writeString(q, "the cat and the dog and THE bird: a Stra\u00dfe, ein Caf\u00e9, the end");
			trace("words", r.readString(q, r.words(q, n, 4096)));
			var lows:Vector.<int> = new Vector.<int>(), highs:Vector.<int> = new Vector.<int>();
			for each (var s:String in LONGS.split(" "))
			{
				var two:Array = s.split(":");
				highs.push(int(parseInt(two[0], 16)));
				lows.push(int(parseInt(two[1], 16)));
			}
			var op:int, i:int, j:int, h:int, v:int, line:Array;
			n = lows.length;
			for (op = 0; op <= 30; op++)
			{
				line = [];
				for (i = 0; i < n; i++)
				{
					h = 0;
					for (j = 0; j < n; j++) { v = r.ops64(op, lows[i], highs[i], lows[j], highs[j]); h = mix(mix(h, v), r.$hi); }
					line.push(hex(h));
				}
				trace("ops64", op, line.join(" "));
			}
			for (op = 0; op <= 18; op++)
			{
				line = [];
				for (i = 0; i < n; i++)
				{
					h = 0;
					for (j = 0; j < n; j++) h = mix(h, r.ops32(op, lows[i], lows[j]));
					line.push(hex(h));
				}
				trace("ops32", op, line.join(" "));
			}
			var F:Array = [0, -1 / Infinity, 1, -1, 0.5, -0.5, 1.5, 2.5, -2.5, 3.7, -3.7, 1e-10, 16777217, 2147483647.5, -2147483649, 4294967295.9, 4294967296, 9007199254740993,
				9.3e18, -9.3e18, 1.9e19, 1e300, -1e-300, 3.4e38, 1.1754943508222875e-38, Infinity, -Infinity, NaN, 0.1, 123456.789];
			for (op = 0; op <= 29; op++)
			{
				if (op > 16 && op < 20) continue;
				line = [];
				for (i = 0; i < F.length; i++)
				{
					h = 0;
					for (j = 0; j < F.length; j++) { v = r.opsf(op, F[i], F[j]); h = mix(mix(h, v), r.$hi); }
					line.push(hex(h));
				}
				trace("opsf", op, line.join(" "));
			}
		}
	}
}
