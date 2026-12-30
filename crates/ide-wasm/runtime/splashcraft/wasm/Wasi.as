package splashcraft.wasm
{
	import flash.utils.ByteArray;
	import flash.utils.getDefinitionByName;
	import flash.utils.getTimer;

	/**
	 * The system a converted module's C library talks to (WASI, wasi_snapshot_preview1):
	 * arguments, environment, input and output, clocks, random numbers, and files, which are
	 * in memory only. There is no network, and there are no symbolic links.
	 *
	 * The functions named as WASI names them are for the converted code. They return WASI's
	 * error numbers; a 64-bit argument is two ints, the low half first.
	 */
	public class Wasi
	{
		private static const BADF:int = 8, EXIST:int = 20, FBIG:int = 22, INVAL:int = 28, ISDIR:int = 31, NOENT:int = 44,
			NOSYS:int = 52, NOTDIR:int = 54, NOTEMPTY:int = 55, NOTSOCK:int = 57, NOTSUP:int = 58, SPIPE:int = 70, NOTCAPABLE:int = 76;
		private static const READ:int = 2, SEEK:int = 4, TELL:int = 32, WRITE:int = 64, ALL:int = 0x3fffffff;
		private static const TWO32:Number = 4294967296;

		/** The program's arguments; the first is its own name. */
		public var args:Array = ["program"];
		/** The environment: a property for each variable. */
		public var env:Object = {};
		/** What the program reads as its standard input, from the array's position on. */
		public var stdin:ByteArray = new ByteArray();
		/**
		 * Gets the program's output: function(text:String, fd:int):void, fd 1 for the standard
		 * output and 2 for errors. Without it, each line is traced.
		 */
		public var onOutput:Function;

		private var module:WasmModule;
		private var root:WasiNode = new WasiNode(true);
		private var fds:Array;
		private var pending:Array;

		// What `find` found.
		private var parent:WasiNode;
		private var name:String;
		private var node:WasiNode;
		private var slash:Boolean;

		public function Wasi(module:WasmModule)
		{
			this.module = module;
			root.parent = root;
			pending = [null, new ByteArray(), new ByteArray()];
			var top:WasiFd = new WasiFd(root, ALL & ~(READ | WRITE | SEEK | TELL), 0);
			top.preopened = true;
			// Terminals, to the C library: it then hands over each line of output as it ends.
			fds = [new WasiFd(null, READ, 0), new WasiFd(null, WRITE, 0), new WasiFd(null, WRITE, 0), top];
		}

		/**
		 * Runs a program (a module with a main function) with these arguments; returns its exit
		 * code. A program can be run once: make a new object to run it again.
		 */
		public function run(...arguments):int
		{
			args = [args[0]].concat(arguments);
			try
			{
				module["_start"]();
			}
			catch (e:WasiExit)
			{
				return e.code;
			}
			finally
			{
				flush();
			}
			return 0;
		}

		/** Adds text to the standard input. */
		public function input(text:String):void
		{
			var at:uint = stdin.position;
			stdin.position = stdin.length;
			stdin.writeUTFBytes(text);
			stdin.position = at;
		}

		/** Hands over output that isn't a whole line yet. */
		public function flush():void
		{
			for (var fd:int = 1; fd <= 2; fd++) output(fd, true);
		}

		/** Writes a file, a String (as UTF-8) or a ByteArray, making the folders it is in. */
		public function writeFile(path:String, data:*):void
		{
			var at:WasiNode = root, parts:Array = split(path);
			if (parts.length == 0) throw new ArgumentError("Not a file name: " + path);
			for (var i:int = 0; i < parts.length; i++)
			{
				var key:String = "/" + parts[i], last:Boolean = i == parts.length - 1;
				var next:WasiNode = at.entries[key];
				if (!next)
				{
					next = new WasiNode(!last);
					if (!last) next.parent = at;
					at.entries[key] = next;
					at.touch();
				}
				if (next.entries == null ? !last : last) throw new ArgumentError("Not a file name: " + path);
				at = next;
			}
			at.data.length = 0;
			at.data.position = 0;
			if (data is ByteArray) { if (data.length > 0) at.data.writeBytes(data); }
			else at.data.writeUTFBytes(String(data));
			at.touch();
		}

		/** A copy of a file's bytes, or null when there is no such file. */
		public function readFile(path:String):ByteArray
		{
			var n:WasiNode = lookup(path);
			if (!n || n.entries) return null;
			var b:ByteArray = new ByteArray();
			if (n.data.length > 0) b.writeBytes(n.data);
			b.position = 0;
			return b;
		}

		/** A file's text, read as UTF-8, or null when there is no such file. */
		public function readText(path:String):String
		{
			var b:ByteArray = readFile(path);
			return b ? b.readUTFBytes(b.length) : null;
		}

		/** The names in a folder, sorted, those of folders with a "/" after; null without one. */
		public function list(path:String = "/"):Array
		{
			var n:WasiNode = lookup(path);
			if (!n || !n.entries) return null;
			return n.names().map(function(s:String, ...rest):String { return n.entries["/" + s].entries ? s + "/" : s; });
		}

		private function split(path:String):Array
		{
			return path.split("/").filter(function(s:String, ...rest):Boolean { return s != "" && s != "."; });
		}

		private function lookup(path:String):WasiNode
		{
			var n:WasiNode = root;
			for each (var s:String in split(path))
			{
				n = n && n.entries ? n.entries["/" + s] : null;
			}
			return n;
		}

		private function output(fd:int, all:Boolean):void
		{
			var b:ByteArray = pending[fd], n:int = b.length, i:int;
			if (n == 0) return;
			if (!all)
			{
				if (onOutput != null)
				{
					// Up to a character that isn't whole.
					for (i = n - 1; i > 0 && i > n - 4 && (b[i] & 0xc0) == 0x80; i--) {}
					var c:int = b[i], size:int = c >= 0xf0 ? 4 : c >= 0xe0 ? 3 : c >= 0xc0 ? 2 : 1;
					if (size > n - i) n = i;
				}
				else
				{
					while (n > 0 && b[n - 1] != 10) n--;
				}
				if (n == 0) return;
			}
			b.position = 0;
			var text:String = b.readUTFBytes(n);
			var rest:ByteArray = new ByteArray();
			if (n < b.length) rest.writeBytes(b, n);
			pending[fd] = rest;
			if (onOutput != null)
			{
				onOutput(text, fd);
				return;
			}
			if (text.charAt(text.length - 1) == "\n") text = text.substr(0, text.length - 1);
			for each (var line:String in text.split("\n")) trace(line);
		}

		// The module's memory.

		private function range(at:int, n:Number):void
		{
			if (uint(at) + n > uint(module.$s)) throw module.$trap("out of bounds memory access");
		}

		private function get32(at:int):int
		{
			range(at, 4);
			module.memory.position = at;
			return module.memory.readInt();
		}

		private function put32(at:int, v:int):void
		{
			range(at, 4);
			module.memory.position = at;
			module.memory.writeInt(v);
		}

		private function put64(at:int, v:Number):void
		{
			put32(at, int(v % TWO32));
			put32(at + 4, int(v / TWO32));
		}

		private function put16(at:int, v:int):void
		{
			range(at, 2);
			module.memory[at] = v & 255;
			module.memory[at + 1] = v >> 8;
		}

		/** Puts a time in milliseconds as nanoseconds, all 64 bits right. */
		private function putTime(at:int, ms:Number):void
		{
			ms = Math.floor(ms);
			var h:Number = Math.floor(ms / 65536) * 1000000, l:Number = (ms % 65536) * 1000000 + (h % 65536) * 65536;
			put32(at, int(l % TWO32));
			put32(at + 4, int(Math.floor(h / 65536) + Math.floor(l / TWO32)));
		}

		private function number(l:int, h:int):Number { return h * TWO32 + uint(l); }

		// Arguments and environment: a list of texts, each with a zero after.

		private function variables():Array
		{
			var a:Array = [];
			for (var k:String in env) a.push(k + "=" + env[k]);
			return a.sort();
		}

		private function sizes(list:Array, count:int, size:int):int
		{
			var b:ByteArray = new ByteArray();
			for each (var s:* in list) { b.writeUTFBytes(String(s)); b.writeByte(0); }
			put32(count, list.length);
			put32(size, b.length);
			return 0;
		}

		private function texts(list:Array, at:int, buffer:int):int
		{
			for each (var s:* in list)
			{
				put32(at, buffer);
				at += 4;
				buffer += module.writeString(buffer, String(s));
				range(buffer, 1);
				module.memory[buffer++] = 0;
			}
			return 0;
		}

		public function args_sizes_get(count:int, size:int):int { return sizes(args, count, size); }
		public function args_get(at:int, buffer:int):int { return texts(args, at, buffer); }
		public function environ_sizes_get(count:int, size:int):int { return sizes(variables(), count, size); }
		public function environ_get(at:int, buffer:int):int { return texts(variables(), at, buffer); }

		// Time and the process.

		private function clock(id:int):Number { return id == 0 ? new Date().time : getTimer(); }

		public function clock_res_get(id:int, out:int):int
		{
			if (id < 0 || id > 3) return INVAL;
			put64(out, 1000000);
			return 0;
		}

		public function clock_time_get(id:int, precisionLow:int, precisionHigh:int, out:int):int
		{
			if (id < 0 || id > 3) return INVAL;
			putTime(out, clock(id));
			return 0;
		}

		/** Sleeping is waiting: ActionScript can't do anything else meanwhile. */
		public function poll_oneoff(from:int, to:int, n:int, out:int):int
		{
			if (n <= 0) return INVAL;
			var start:int = getTimer(), wait:Array = [], least:Number = Infinity, i:int, at:int;
			range(from, n * 48);
			range(to, n * 32);
			for (i = 0; i < n; i++)
			{
				at = from + i * 48;
				var kind:int = module.memory[at + 8], ms:Number = 0;
				if (kind == 0)
				{
					var id:int = get32(at + 16);
					ms = (uint(get32(at + 28)) * TWO32 + uint(get32(at + 24))) / 1000000;
					if (id < 0 || id > 3) ms = 0;
					else if (module.memory[at + 40] & 1) ms = Math.max(0, ms - clock(id));
				}
				wait.push(ms);
				if (ms < least) least = ms;
			}
			while (getTimer() - start < least) {}
			var count:int = 0;
			for (i = 0; i < n; i++)
			{
				if (wait[i] > least) continue;
				at = from + i * 48;
				kind = module.memory[at + 8];
				var event:int = to + count++ * 32, error:int = 0;
				if (kind != 0 && !fds[get32(at + 16)]) error = BADF;
				if (kind == 0 && uint(get32(at + 16)) > 3) error = INVAL;
				var low:int = get32(at), high:int = get32(at + 4);
				put32(event, low);
				put32(event + 4, high);
				put32(event + 8, error | kind << 16);
				put32(event + 12, 0);
				put64(event + 16, kind == 1 && !error ? available(fds[get32(at + 16)]) : 0);
				put64(event + 24, 0);
			}
			put32(out, count);
			return 0;
		}

		private function available(f:WasiFd):Number
		{
			if (!f.node) return f.rights & READ ? stdin.bytesAvailable : 0;
			return f.node.entries ? 0 : Math.max(0, f.node.data.length - f.at);
		}

		public function sched_yield():int { return 0; }

		public function proc_exit(code:int):void
		{
			flush();
			throw new WasiExit(code);
		}

		public function proc_raise(signal:int):int { return NOSYS; }

		/** Random bytes from the player's secure source, where it has one (Flash Player 11). */
		public function random_get(at:int, n:int):int
		{
			range(at, uint(n));
			var secure:Function;
			try { secure = getDefinitionByName("flash.crypto.generateRandomBytes") as Function; } catch (e:Error) {}
			while (n > 0)
			{
				var k:int = Math.min(n, 1024), b:ByteArray = null;
				if (secure != null) try { b = secure(k); } catch (e:Error) { secure = null; }
				if (!b || b.length < k)
				{
					b = new ByteArray();
					for (var i:int = 0; i < k; i++) b[i] = int(Math.random() * 256);
				}
				module.memory.position = at;
				module.memory.writeBytes(b, 0, k);
				at += k;
				n -= k;
			}
			return 0;
		}

		// Open files.

		private function open(node:WasiNode, rights:int, flags:int):int
		{
			var i:int = 0;
			while (fds[i]) i++;
			fds[i] = new WasiFd(node, rights, flags);
			return i;
		}

		/** An open file (not a folder or the terminal), or null with its error in `error`. */
		private var error:int;
		private function file(fd:int):WasiFd
		{
			var f:WasiFd = fds[fd];
			error = !f ? BADF : !f.node ? SPIPE : f.node.entries ? ISDIR : 0;
			return error ? null : f;
		}

		public function fd_close(fd:int):int
		{
			if (!fds[fd]) return BADF;
			if (!fds[fd].node && fd > 0 && fd < 3) output(fd, true);
			fds[fd] = null;
			return 0;
		}

		public function fd_renumber(from:int, to:int):int
		{
			if (!fds[from] || !fds[to]) return BADF;
			if (from == to) return 0;
			fds[to] = fds[from];
			fds[from] = null;
			return 0;
		}

		public function fd_fdstat_get(fd:int, out:int):int
		{
			var f:WasiFd = fds[fd];
			if (!f) return BADF;
			put32(out, (f.node ? f.node.kind : 2) | f.flags << 16);
			put32(out + 4, 0);
			put64(out + 8, f.rights);
			put64(out + 16, f.node && f.node.entries ? ALL : 0);
			return 0;
		}

		public function fd_fdstat_set_flags(fd:int, flags:int):int
		{
			if (!fds[fd]) return BADF;
			fds[fd].flags = flags;
			return 0;
		}

		public function fd_fdstat_set_rights(fd:int, low:int, high:int, inheritLow:int, inheritHigh:int):int
		{
			var f:WasiFd = fds[fd];
			if (!f) return BADF;
			if (high != 0 || (low & ~f.rights) != 0) return NOTCAPABLE;
			f.rights = low;
			return 0;
		}

		public function fd_prestat_get(fd:int, out:int):int
		{
			if (!fds[fd] || !fds[fd].preopened) return BADF;
			put32(out, 0);
			put32(out + 4, 1);
			return 0;
		}

		public function fd_prestat_dir_name(fd:int, at:int, n:int):int
		{
			if (!fds[fd] || !fds[fd].preopened) return BADF;
			if (n < 1) return INVAL;
			module.writeString(at, "/");
			return 0;
		}

		public function fd_advise(fd:int, atLow:int, atHigh:int, low:int, high:int, advice:int):int { return file(fd) ? 0 : error; }
		public function fd_sync(fd:int):int { return fds[fd] ? 0 : BADF; }
		public function fd_datasync(fd:int):int { return fds[fd] ? 0 : BADF; }

		private function resize(f:WasiFd, size:Number):int
		{
			if (!(f.rights & WRITE)) return INVAL;
			if (size < 0) return INVAL;
			if (size > 0x40000000) return FBIG;
			f.node.data.length = size;
			f.node.touch();
			return 0;
		}

		public function fd_filestat_set_size(fd:int, low:int, high:int):int
		{
			var f:WasiFd = file(fd);
			return f ? resize(f, number(low, high)) : error;
		}

		public function fd_allocate(fd:int, atLow:int, atHigh:int, low:int, high:int):int
		{
			var f:WasiFd = file(fd);
			if (!f) return error;
			var size:Number = number(atLow, atHigh) + number(low, high);
			return size > f.node.data.length ? resize(f, size) : 0;
		}

		public function fd_seek(fd:int, low:int, high:int, whence:int, out:int):int
		{
			var f:WasiFd = file(fd);
			if (!f) return error;
			if (whence < 0 || whence > 2) return INVAL;
			var to:Number = number(low, high) + (whence == 0 ? 0 : whence == 1 ? f.at : f.node.data.length);
			if (to < 0) return INVAL;
			f.at = to;
			put64(out, to);
			return 0;
		}

		public function fd_tell(fd:int, out:int):int
		{
			var f:WasiFd = file(fd);
			if (!f) return error;
			put64(out, f.at);
			return 0;
		}

		/** Reads into the pieces of memory listed, from a file's `at` on; returns how much. */
		private function gather(data:ByteArray, at:Number, list:int, n:int):int
		{
			var total:int = 0;
			for (; n > 0; n--, list += 8)
			{
				var to:int = get32(list), size:Number = uint(get32(list + 4));
				range(to, size);
				size = Math.min(size, data.length - at);
				if (size <= 0) continue;
				module.memory.position = to;
				module.memory.writeBytes(data, at, size);
				at += size;
				total += size;
			}
			return total;
		}

		public function fd_read(fd:int, list:int, n:int, out:int):int
		{
			var f:WasiFd = fds[fd];
			if (!f) return BADF;
			if (f.node && f.node.entries) return ISDIR;
			if (!(f.rights & READ)) return BADF;
			var got:int;
			if (f.node)
			{
				got = gather(f.node.data, f.at, list, n);
				f.at += got;
			}
			else
			{
				got = gather(stdin, stdin.position, list, n);
				stdin.position += got;
			}
			put32(out, got);
			return 0;
		}

		public function fd_pread(fd:int, list:int, n:int, low:int, high:int, out:int):int
		{
			var f:WasiFd = file(fd);
			if (!f) return error;
			if (!(f.rights & READ)) return BADF;
			var at:Number = number(low, high);
			if (at < 0) return INVAL;
			put32(out, gather(f.node.data, at, list, n));
			return 0;
		}

		/** Writes the pieces of memory listed to a file; `written` is then how much. */
		private var written:int;
		private function scatter(node:WasiNode, at:Number, list:int, n:int):int
		{
			var data:ByteArray = node.data;
			written = 0;
			for (; n > 0; n--, list += 8)
			{
				var from:int = get32(list), size:Number = uint(get32(list + 4));
				range(from, size);
				if (size == 0) continue;
				if (at + size > 0x40000000) return FBIG;
				if (at > data.length) data.length = at;
				data.position = at;
				data.writeBytes(module.memory, from, size);
				at += size;
				written += size;
			}
			if (written > 0) node.touch();
			return 0;
		}

		public function fd_write(fd:int, list:int, n:int, out:int):int
		{
			var f:WasiFd = fds[fd], e:int = 0;
			if (!f || !(f.rights & WRITE)) return BADF;
			if (f.node)
			{
				if (f.flags & 1) f.at = f.node.data.length;
				e = scatter(f.node, f.at, list, n);
				if (e) return e;
				f.at += written;
				put32(out, written);
				return 0;
			}
			var to:int = fd == 2 ? 2 : 1, total:int = 0;
			var b:ByteArray = pending[to];
			b.position = b.length;
			for (; n > 0; n--, list += 8)
			{
				var from:int = get32(list), size:Number = uint(get32(list + 4));
				range(from, size);
				if (size > 0) b.writeBytes(module.memory, from, size);
				total += size;
			}
			put32(out, total);
			output(to, false);
			return 0;
		}

		public function fd_pwrite(fd:int, list:int, n:int, low:int, high:int, out:int):int
		{
			var f:WasiFd = file(fd);
			if (!f) return error;
			if (!(f.rights & WRITE)) return BADF;
			var at:Number = number(low, high);
			if (at < 0) return INVAL;
			var e:int = scatter(f.node, at, list, n);
			if (!e) put32(out, written);
			return e;
		}

		private function stat(n:WasiNode, out:int):int
		{
			range(out, 64);
			put64(out, 1);
			put64(out + 8, n ? n.id : 0);
			put64(out + 16, n ? n.kind : 2);
			put64(out + 24, n ? n.links : 1);
			put64(out + 32, n && !n.entries ? n.data.length : 0);
			for (var i:int = 0; i < 3; i++)
			{
				if (n && n.times[i] is Array) { put32(out + 40 + i * 8, n.times[i][0]); put32(out + 44 + i * 8, n.times[i][1]); }
				else putTime(out + 40 + i * 8, n ? n.times[i] : 0);
			}
			return 0;
		}

		private function setTimes(n:WasiNode, al:int, ah:int, ml:int, mh:int, flags:int):int
		{
			if ((flags & 3) == 3 || (flags & 12) == 12) return INVAL;
			var now:Number = new Date().time;
			if (flags & 1) n.times[0] = [al, ah];
			if (flags & 2) n.times[0] = now;
			if (flags & 4) n.times[1] = [ml, mh];
			if (flags & 8) n.times[1] = now;
			n.times[2] = now;
			return 0;
		}

		public function fd_filestat_get(fd:int, out:int):int { return fds[fd] ? stat(fds[fd].node, out) : BADF; }

		public function fd_filestat_set_times(fd:int, al:int, ah:int, ml:int, mh:int, flags:int):int
		{
			if (!fds[fd]) return BADF;
			return fds[fd].node ? setTimes(fds[fd].node, al, ah, ml, mh, flags) : INVAL;
		}

		public function fd_readdir(fd:int, at:int, size:int, low:int, high:int, out:int):int
		{
			var f:WasiFd = fds[fd];
			if (!f) return BADF;
			if (!f.node || !f.node.entries) return NOTDIR;
			range(at, uint(size));
			if ((low | high) == 0 || !f.listing)
			{
				// As the folder is now: the places counted stay right when it changes.
				f.listing = [[".", f.node], ["..", f.node === root || f.preopened ? f.node : f.node.parent]];
				for each (var s:String in f.node.names()) f.listing.push([s, f.node.entries["/" + s]]);
			}
			var b:ByteArray = new ByteArray();
			b.endian = "littleEndian";
			for (var i:int = high ? f.listing.length : uint(low); i < f.listing.length && b.length < size; i++)
			{
				var text:ByteArray = new ByteArray(), n:WasiNode = f.listing[i][1];
				text.writeUTFBytes(f.listing[i][0]);
				b.writeInt(i + 1);
				b.writeInt(0);
				b.writeInt(n.id);
				b.writeInt(0);
				b.writeInt(text.length);
				b.writeInt(n.kind);
				b.writeBytes(text);
			}
			var used:int = Math.min(b.length, size);
			module.memory.position = at;
			if (used > 0) module.memory.writeBytes(b, 0, used);
			put32(out, used);
			return 0;
		}

		// Paths, all from an open folder, and never above it.

		/**
		 * Looks a path up: `node` is what it names, or null; `parent` and `name` are where (no
		 * name for "." and ".."). Returns an error when a folder on the way isn't one.
		 */
		private function find(fd:int, at:int, n:int):int
		{
			var f:WasiFd = fds[fd];
			if (!f) return BADF;
			if (!f.node || !f.node.entries) return NOTDIR;
			range(at, uint(n));
			if (n == 0) return NOENT;
			var path:String = module.readString(at, n), depth:int = 0;
			if (path.charAt(0) == "/") return NOTCAPABLE;
			slash = path.charAt(path.length - 1) == "/";
			parent = null;
			name = null;
			node = f.node;
			for each (var s:String in path.split("/"))
			{
				if (s == "") continue;
				if (!node) return NOENT;
				if (!node.entries) return NOTDIR;
				if (s == ".") { name = null; continue; }
				if (s == "..")
				{
					if (depth-- == 0) return NOTCAPABLE;
					node = node.parent;
					name = null;
					continue;
				}
				depth++;
				parent = node;
				name = s;
				node = node.entries["/" + s];
			}
			return node && slash && !node.entries ? NOTDIR : 0;
		}

		public function path_open(fd:int, look:int, at:int, n:int, how:int, low:int, high:int, inheritLow:int, inheritHigh:int, flags:int, out:int):int
		{
			var e:int = find(fd, at, n);
			if (e) return e;
			if (!node)
			{
				if (!(how & 1)) return NOENT;
				if (how & 2) return INVAL;
				if (slash) return ISDIR;
				node = new WasiNode(false);
				parent.entries["/" + name] = node;
				parent.touch();
			}
			else
			{
				if ((how & 5) == 5) return EXIST;
				if ((how & 2) && !node.entries) return NOTDIR;
				if (node.entries && ((how & 9) || (low & WRITE))) return ISDIR;
				if ((how & 8) && !node.entries) { node.data.length = 0; node.touch(); }
			}
			put32(out, open(node, node.entries ? low & ~(READ | WRITE | SEEK | TELL) : low, flags));
			return 0;
		}

		public function path_create_directory(fd:int, at:int, n:int):int
		{
			var e:int = find(fd, at, n);
			if (e) return e == NOTDIR && node && !node.entries && slash ? EXIST : e;
			if (node) return EXIST;
			node = new WasiNode(true);
			node.parent = parent;
			parent.entries["/" + name] = node;
			parent.touch();
			return 0;
		}

		public function path_filestat_get(fd:int, look:int, at:int, n:int, out:int):int
		{
			var e:int = find(fd, at, n);
			return e ? e : node ? stat(node, out) : NOENT;
		}

		public function path_filestat_set_times(fd:int, look:int, at:int, n:int, al:int, ah:int, ml:int, mh:int, flags:int):int
		{
			var e:int = find(fd, at, n);
			return e ? e : node ? setTimes(node, al, ah, ml, mh, flags) : NOENT;
		}

		private function remove():int
		{
			delete parent.entries["/" + name];
			parent.touch();
			node.links--;
			return 0;
		}

		public function path_unlink_file(fd:int, at:int, n:int):int
		{
			var e:int = find(fd, at, n);
			return e ? e : !node ? NOENT : node.entries ? ISDIR : remove();
		}

		public function path_remove_directory(fd:int, at:int, n:int):int
		{
			var e:int = find(fd, at, n);
			if (e) return e;
			if (!node) return NOENT;
			if (!node.entries) return NOTDIR;
			if (!name) return INVAL;
			return node.names().length > 0 ? NOTEMPTY : remove();
		}

		public function path_rename(fd:int, at:int, n:int, toFd:int, to:int, toN:int):int
		{
			var e:int = find(fd, at, n);
			if (e) return e;
			if (!node) return NOENT;
			if (!name) return INVAL;
			var old:WasiNode = node, oldParent:WasiNode = parent, oldName:String = name;
			e = find(toFd, to, toN);
			if (e) return e;
			if (!node && slash && !old.entries) return NOTDIR;
			if (node === old) return 0;
			if (node)
			{
				if (!name) return INVAL;
				if (node.entries && !old.entries) return ISDIR;
				if (!node.entries && old.entries) return NOTDIR;
				if (node.entries && node.names().length > 0) return NOTEMPTY;
			}
			if (old.entries)
			{
				for (var up:WasiNode = parent; ; up = up.parent)
				{
					if (up === old) return INVAL;
					if (up === up.parent) break;
				}
				old.parent = parent;
			}
			if (node) node.links--;
			parent.entries["/" + name] = old;
			parent.touch();
			delete oldParent.entries["/" + oldName];
			oldParent.touch();
			return 0;
		}

		public function path_link(fd:int, look:int, at:int, n:int, toFd:int, to:int, toN:int):int
		{
			var e:int = find(fd, at, n);
			if (e) return e;
			if (!node) return NOENT;
			if (node.entries) return 63;
			var old:WasiNode = node;
			e = find(toFd, to, toN);
			if (e) return e;
			if (node) return EXIST;
			if (slash) return NOENT;
			parent.entries["/" + name] = old;
			parent.touch();
			old.links++;
			return 0;
		}

		public function path_readlink(fd:int, at:int, n:int, buffer:int, size:int, out:int):int
		{
			var e:int = find(fd, at, n);
			return e ? e : node ? INVAL : NOENT;
		}

		public function path_symlink(at:int, n:int, fd:int, to:int, toN:int):int { return NOTSUP; }

		public function sock_accept(fd:int, flags:int, out:int):int { return fds[fd] ? NOTSOCK : BADF; }
		public function sock_recv(fd:int, list:int, n:int, flags:int, out:int, outFlags:int):int { return fds[fd] ? NOTSOCK : BADF; }
		public function sock_send(fd:int, list:int, n:int, flags:int, out:int):int { return fds[fd] ? NOTSOCK : BADF; }
		public function sock_shutdown(fd:int, how:int):int { return fds[fd] ? NOTSOCK : BADF; }
	}
}

import flash.utils.ByteArray;

/** A file or a folder. */
class WasiNode
{
	private static var last:int = 0;
	public var id:int = ++last;
	/** A file's bytes. */
	public var data:ByteArray;
	/** A folder's contents, their names with a "/" before (no name is then one of Object's). */
	public var entries:Object;
	/** The folder a folder is in; the root's is itself. */
	public var parent:WasiNode;
	public var links:int = 1;
	/** Read, written, changed: milliseconds, or two halves of nanoseconds as the program gave them. */
	public var times:Array;

	public function WasiNode(folder:Boolean)
	{
		if (folder) entries = {};
		else data = new ByteArray();
		var now:Number = new Date().time;
		times = [now, now, now];
	}

	public function get kind():int { return entries ? 3 : 4; }

	public function touch():void { times[1] = times[2] = new Date().time; }

	public function names():Array
	{
		var a:Array = [];
		for (var k:String in entries) a.push(k.substr(1));
		return a.sort();
	}
}

/** An open file: its node, or null for the standard input and output. */
class WasiFd
{
	public var node:WasiNode;
	public var rights:int;
	/** 1: always write at the end. */
	public var flags:int;
	public var at:Number = 0;
	public var preopened:Boolean = false;
	public var listing:Array;

	public function WasiFd(node:WasiNode, rights:int, flags:int)
	{
		this.node = node;
		this.rights = rights;
		this.flags = flags;
	}
}
