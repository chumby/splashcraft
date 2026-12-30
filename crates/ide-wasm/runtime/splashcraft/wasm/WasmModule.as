package splashcraft.wasm
{
	import flash.system.ApplicationDomain;
	import flash.utils.ByteArray;
	import flash.utils.Endian;

	/**
	 * What every converted WebAssembly module extends: its memory, and the operations AVM2 has
	 * no instructions for. Members whose names begin with $ are for the converted code.
	 *
	 * 64-bit integers are two ints: the low half is an argument or the return value, the high
	 * half the next argument or, for a return value, $hi.
	 */
	public class WasmModule
	{
		/** The module's memory; its last 16 bytes are the converted code's. */
		public var memory:ByteArray;
		/** The high half of the last 64-bit integer returned. */
		public var $hi:int;
		/** Address of 16 bytes past the module's memory, for reinterpreting numbers. */
		public var $s:int;
		public var $dom:ApplicationDomain;
		public var $imports:Object;
		private var pages:int;
		private var maxPages:int;
		private var ql:int, qh:int, rl:int, rh:int;

		public function WasmModule() {}

		/** The text of `length` UTF-8 bytes, or up to a zero byte. */
		public function readString(address:int, length:int = -1):String
		{
			if (length < 0)
			{
				length = 0;
				while (memory[address + length] != 0) length++;
			}
			memory.position = address;
			return memory.readUTFBytes(length);
		}

		/** Writes text as UTF-8 (no zero byte after it); returns how many bytes. */
		public function writeString(address:int, text:String):int
		{
			var b:ByteArray = new ByteArray();
			b.writeUTFBytes(text);
			if (address < 0 || address + b.length > $s) throw $trap("out of bounds memory access");
			memory.position = address;
			memory.writeBytes(b);
			return b.length;
		}

		public final function $init(min:int, max:int):void
		{
			memory = new ByteArray();
			memory.endian = Endian.LITTLE_ENDIAN;
			maxPages = max;
			resize(min);
		}

		private function resize(n:int):void
		{
			memory.length = n > 0 ? n * 65536 + 16 : 1024;
			pages = n;
			$s = n * 65536;
		}

		/** Makes this module's memory the one the memory instructions use; returns the last. */
		public final function $enter():ByteArray
		{
			var old:ByteArray = $dom.domainMemory;
			if (old !== memory) $dom.domainMemory = memory;
			return old;
		}

		public final function $leave(old:ByteArray):void
		{
			if (old !== memory) $dom.domainMemory = old;
		}

		public final function $trap(why:String):Error
		{
			return new Error("WebAssembly trap: " + why);
		}

		public function $import(module:String, name:String):*
		{
			var m:Object = $imports ? $imports[module] : null;
			if (m && m[name] !== undefined) return m[name];
			return function(...rest):* { throw new Error("WebAssembly import missing: " + module + "." + name); };
		}

		public final function $size():int { return pages; }

		public final function $grow(n:int):int
		{
			var old:int = pages;
			if (n < 0 || old + n > maxPages) return -1;
			if (n == 0) return old;
			for (var i:int = 0; i < 16; i++) memory[$s + i] = 0;
			resize(old + n);
			return old;
		}

		private function range(address:int, n:int):void
		{
			if (Number(uint(address)) + Number(uint(n)) > $s) throw $trap("out of bounds memory access");
		}

		public final function $copy(to:int, from:int, n:int):void
		{
			range(to, n);
			range(from, n);
			if (n == 0) return;
			// Through a copy: the two may overlap.
			var b:ByteArray = new ByteArray();
			b.writeBytes(memory, from, n);
			memory.position = to;
			memory.writeBytes(b, 0, n);
		}

		public final function $fill(to:int, value:int, n:int):void
		{
			range(to, n);
			if (n == 0) return;
			var b:ByteArray = new ByteArray();
			b.length = n;
			value &= 0xff;
			if (value != 0) for (var i:int = 0; i < n; i++) b[i] = value;
			memory.position = to;
			memory.writeBytes(b, 0, n);
		}

		/** Data that is UTF-8 as it stands. */
		public final function $text(address:int, s:String):void
		{
			memory.position = address;
			memory.writeUTFBytes(s);
		}

		/** Other data, a character a byte. */
		public final function $data(address:int, s:String):void
		{
			var n:int = s.length;
			memory.position = address;
			for (var i:int = 0; i < n; i++) memory.writeByte(s.charCodeAt(i));
		}

		public final function $clz(x:int):int
		{
			if (x == 0) return 32;
			var n:int = 0;
			if ((x & 0xffff0000) == 0) { n += 16; x <<= 16; }
			if ((x & 0xff000000) == 0) { n += 8; x <<= 8; }
			if ((x & 0xf0000000) == 0) { n += 4; x <<= 4; }
			if ((x & 0xc0000000) == 0) { n += 2; x <<= 2; }
			if ((x & 0x80000000) == 0) n++;
			return n;
		}

		public final function $ctz(x:int):int
		{
			return x == 0 ? 32 : 31 - $clz(x & -x);
		}

		public final function $popcnt(x:int):int
		{
			x -= (x >>> 1) & 0x55555555;
			x = (x & 0x33333333) + ((x >>> 2) & 0x33333333);
			x = (x + (x >>> 4)) & 0x0f0f0f0f;
			x += x >>> 8;
			return (x + (x >>> 16)) & 0x3f;
		}

		public final function $clz64(l:int, h:int):int { $hi = 0; return h != 0 ? $clz(h) : 32 + $clz(l); }
		public final function $ctz64(l:int, h:int):int { $hi = 0; return l != 0 ? $ctz(l) : 32 + $ctz(h); }
		public final function $popcnt64(l:int, h:int):int { $hi = 0; return $popcnt(l) + $popcnt(h); }

		public final function $shl(l:int, h:int, n:int):int
		{
			n &= 63;
			if (n == 0) { $hi = h; return l; }
			if (n >= 32) { $hi = l << (n - 32); return 0; }
			$hi = (h << n) | (l >>> (32 - n));
			return l << n;
		}

		public final function $shru(l:int, h:int, n:int):int
		{
			n &= 63;
			if (n == 0) { $hi = h; return l; }
			if (n >= 32) { $hi = 0; return h >>> (n - 32); }
			$hi = h >>> n;
			return (l >>> n) | (h << (32 - n));
		}

		public final function $shrs(l:int, h:int, n:int):int
		{
			n &= 63;
			if (n == 0) { $hi = h; return l; }
			if (n >= 32) { $hi = h >> 31; return h >> (n - 32); }
			$hi = h >> n;
			return (l >>> n) | (h << (32 - n));
		}

		public final function $rotl(l:int, h:int, n:int):int
		{
			n &= 63;
			if (n >= 32) { var t:int = l; l = h; h = t; n -= 32; }
			if (n == 0) { $hi = h; return l; }
			$hi = (h << n) | (l >>> (32 - n));
			return (l << n) | (h >>> (32 - n));
		}

		public final function $rotr(l:int, h:int, n:int):int { return $rotl(l, h, -n); }

		/** Unsigned quotient (ql, qh) and remainder (rl, rh). */
		private function divide(al:int, ah:int, bl:int, bh:int):void
		{
			if ((bl | bh) == 0) throw $trap("integer divide by zero");
			var n1:Number = uint(ah), n0:Number = uint(al), d1:Number = uint(bh), d0:Number = uint(bl);
			var n:Number = n1 * 4294967296 + n0, d:Number = d1 * 4294967296 + d0;
			var q:Number, r:Number, t:Number;
			if (n1 < 2097152)
			{
				// The dividend is exact as a Number, and the quotient's whole part with it.
				if (d > n) { ql = 0; qh = 0; rl = al; rh = ah; return; }
				q = Math.floor(n / d);
				r = n - q * d;
				ql = int(q);
				qh = int(q / 4294967296);
				rl = int(r);
				rh = int(r / 4294967296);
			}
			else if (d1 < 32)
			{
				// Long division by 16-bit digits: every step below 2^53.
				t = ah >>> 16;
				q = Math.floor(t / d); r = t - q * d; qh = int(q) << 16;
				t = r * 65536 + (ah & 0xffff);
				q = Math.floor(t / d); r = t - q * d; qh |= int(q);
				t = r * 65536 + (al >>> 16);
				q = Math.floor(t / d); r = t - q * d; ql = int(q) << 16;
				t = r * 65536 + (al & 0xffff);
				q = Math.floor(t / d); r = t - q * d; ql |= int(q);
				rl = int(r);
				rh = int(r / 4294967296);
			}
			else
			{
				// A quotient below 2^27, guessed at most two too small, then put right.
				q = Math.floor(n / d) - 1;
				if (q < 0) q = 0;
				var p1:Number = q * (bl >>> 16);
				var low:Number = q * (bl & 0xffff) + (p1 % 65536) * 65536;
				var pl:int = int(low);
				var ph:int = int(Math.floor(low / 4294967296) + Math.floor(p1 / 65536) + q * (bh & 0xffff)) + (int(q * (bh >>> 16)) << 16);
				rl = al - pl;
				rh = ah - ph - (uint(al) < uint(pl) ? 1 : 0);
				while (uint(rh) > uint(bh) || (rh == bh && uint(rl) >= uint(bl)))
				{
					t = uint(rl);
					rl = rl - bl;
					rh = rh - bh - (t < uint(bl) ? 1 : 0);
					q++;
				}
				ql = int(q);
				qh = 0;
			}
		}

		public final function $divu(al:int, ah:int, bl:int, bh:int):int { divide(al, ah, bl, bh); $hi = qh; return ql; }
		public final function $remu(al:int, ah:int, bl:int, bh:int):int { divide(al, ah, bl, bh); $hi = rh; return rl; }

		private function magnitudes(al:int, ah:int, bl:int, bh:int):void
		{
			if (ah < 0) { al = -al; ah = ~ah + (al == 0 ? 1 : 0); }
			if (bh < 0) { bl = -bl; bh = ~bh + (bl == 0 ? 1 : 0); }
			divide(al, ah, bl, bh);
		}

		private function signed(l:int, h:int, minus:Boolean):int
		{
			if (minus) { l = -l; h = ~h + (l == 0 ? 1 : 0); }
			$hi = h;
			return l;
		}

		public final function $divs(al:int, ah:int, bl:int, bh:int):int
		{
			if (al == 0 && ah == int.MIN_VALUE && (bl & bh) == -1) throw $trap("integer overflow");
			magnitudes(al, ah, bl, bh);
			return signed(ql, qh, (ah ^ bh) < 0);
		}

		public final function $rems(al:int, ah:int, bl:int, bh:int):int
		{
			magnitudes(al, ah, bl, bh);
			return signed(rl, rh, ah < 0);
		}

		public final function $trunc(x:Number):Number { return x < 0 ? Math.ceil(x) : Math.floor(x); }

		/** The nearest whole number, halves to the even one. */
		public final function $nearest(x:Number):Number
		{
			const T:Number = 4503599627370496;
			if (!(x > -T && x < T) || x == 0) return x;
			if (x > 0) return (x + T) - T;
			var r:Number = (x - T) + T;
			return r == 0 ? -1 / Number.POSITIVE_INFINITY : r;
		}

		public final function $copysign(x:Number, y:Number):Number
		{
			var a:Boolean = x < 0 || (x == 0 && 1 / x < 0);
			var b:Boolean = y < 0 || (y == 0 && 1 / y < 0);
			return a == b ? x : -x;
		}

		/** A checked conversion to a 32-bit integer; `u`: unsigned. */
		public final function $toInt(x:Number, u:Boolean):int
		{
			if (x != x) throw $trap("invalid conversion to integer");
			if (u ? !(x > -1 && x < 4294967296) : !(x > -2147483649 && x < 2147483648)) throw $trap("integer overflow");
			return int($trunc(x));
		}

		public final function $satInt(x:Number, u:Boolean):int
		{
			if (x != x) return 0;
			if (u) return x <= 0 ? 0 : x >= 4294967295 ? -1 : int(Math.floor(x));
			return x <= -2147483648 ? int.MIN_VALUE : x >= 2147483647 ? int.MAX_VALUE : int($trunc(x));
		}

		private function split(x:Number):int
		{
			x = $trunc(x);
			var h:Number = Math.floor(x / 4294967296);
			$hi = int(h);
			return int(x - h * 4294967296);
		}

		public final function $toInt64(x:Number, u:Boolean):int
		{
			if (x != x) throw $trap("invalid conversion to integer");
			if (u ? !(x > -1 && x < 18446744073709551616) : !(x >= -9223372036854775808 && x < 9223372036854775808)) throw $trap("integer overflow");
			return split(x);
		}

		public final function $satInt64(x:Number, u:Boolean):int
		{
			if (x != x || (u && x <= 0)) { $hi = 0; return 0; }
			if (u && x >= 18446744073709551616) { $hi = -1; return -1; }
			if (!u && x >= 9223372036854775808) { $hi = int.MAX_VALUE; return -1; }
			if (!u && x <= -9223372036854775808) { $hi = int.MIN_VALUE; return 0; }
			return split(x);
		}

		/** A 64-bit integer on its way to a 32-bit float, rounded once: the bits a Number would
		 * round away are kept as one "there was more" bit. */
		public final function $forFloat(l:int, h:int, u:Boolean):Number
		{
			var big:Boolean = u ? (h >>> 21) != 0 : (h >= 2097152 || h < -2097152);
			if (big && (l & 0x7ff) != 0) l = (l & ~0x7ff) | 0x800;
			return (u ? Number(uint(h)) : Number(h)) * 4294967296 + uint(l);
		}
	}
}
