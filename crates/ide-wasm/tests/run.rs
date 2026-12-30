//! Converted C and Rust libraries, called from ActionScript in the player, give the results
//! they give in V8 (`tests/data/build.sh`).

use ruffle_core::backend::log::LogBackend;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<String>>>);

impl LogBackend for Log {
    fn avm_trace(&self, message: &str) {
        self.0.borrow_mut().push(message.to_string());
    }
    fn avm_warning(&self, message: &str) {
        self.0.borrow_mut().push(format!("warning: {message}"));
    }
}

/// Compiles the class `Test` with these SWCs as a movie, merged as a publish does or not.
fn movie(source: &str, swcs: &[(&str, &[u8])], merge: bool) -> Vec<u8> {
    let mut fs = as3c::MemoryFs::new();
    let global = playerglobal::swc(playerglobal::Target::Fp10_2);
    fs.insert("/pg.swc", global.to_vec());
    fs.insert("/src/Test.as", source.as_bytes().to_vec());
    for (name, bytes) in swcs {
        fs.insert(name, bytes.to_vec());
    }
    let request = as3c::Request {
        target: as3c::Target::Fp10_2,
        global_swc: "/pg.swc".into(),
        source_paths: vec!["/src".into()],
        library_paths: swcs.iter().map(|s| s.0.to_string()).collect(),
        strict: true,
        roots: vec!["Test".into()],
        merge_abc: merge,
        ..Default::default()
    };
    let reply = as3c::compile(&request, Arc::new(fs));
    let errors: Vec<_> = (reply.diagnostics.iter())
        .filter(|d| d.severity == as3c::Severity::Error)
        .map(|d| format!("{}:{}: {}", d.unit_id, d.line, d.message))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut tags = vec![swf::Tag::FileAttributes(
        swf::FileAttributes::IS_ACTION_SCRIPT_3,
    )];
    for k in &reply.abc_blocks {
        tags.push(swf::Tag::DoAbc2(swf::DoAbc2 {
            flags: swf::DoAbc2Flag::LAZY_INITIALIZE,
            name: swf::SwfStr::from_utf8_str(&k.name),
            data: &k.bytes,
        }));
    }
    tags.push(swf::Tag::SymbolClass(vec![swf::SymbolClassLink {
        id: 0,
        class_name: swf::SwfStr::from_utf8_str("Test"),
    }]));
    tags.push(swf::Tag::ShowFrame);
    let mut header = swf::Header::default_with_swf_version(11);
    header.num_frames = 1;
    let mut out = Vec::new();
    swf::write_swf(&header, &tags, &mut out).unwrap();
    out
}

/// What the movie traces in its first frames.
fn play(swf: &[u8]) -> Vec<String> {
    let log = Log::default();
    let movie =
        ruffle_core::tag_utils::SwfMovieData::from_data(swf, "file:///t.swf".into(), None, None);
    let player = ruffle_core::PlayerBuilder::new()
        .with_log(log.clone())
        .with_movie(movie.unwrap())
        .with_autoplay(true)
        .build();
    for _ in 0..2 {
        player.lock().unwrap().run_frame();
    }
    drop(player);
    log.0.take()
}

const CLIB: &[u8] = include_bytes!("data/clib.wasm");
const RLIB: &[u8] = include_bytes!("data/rlib.wasm");

/// The library, or the one of that name in the folder WASM_TEST_LIBS: the same source built
/// another way has to give the same.
fn library(name: &str, bytes: &[u8]) -> Vec<u8> {
    match std::env::var_os("WASM_TEST_LIBS") {
        Some(dir) => std::fs::read(std::path::Path::new(&dir).join(name)).unwrap(),
        None => bytes.to_vec(),
    }
}

fn compare(merge: bool) {
    let expected = include_str!("data/expected.txt");
    let (longs, expected) = expected.split_once('\n').unwrap();
    let longs = longs.strip_prefix("longs ").unwrap();
    let source = include_str!("data/Test.as").replace("@LONGS@", longs);
    let c = ide_wasm::convert(&library("clib.wasm", CLIB), "libs.CLib").unwrap();
    let r = ide_wasm::convert(&library("rlib.wasm", RLIB), "libs.RLib").unwrap();
    let swf = movie(&source, &[("/c.swc", &c.swc), ("/r.swc", &r.swc)], merge);
    if let Some(p) = std::env::var_os("WASM_TEST_SWF") {
        std::fs::write(p, &swf).unwrap();
    }
    let got = play(&swf);
    let mut bad = Vec::new();
    for (i, e) in expected.lines().enumerate() {
        let g = got.get(i).map_or("(nothing)", String::as_str);
        if g != e {
            let words = |s: &str| s.split([' ', ',']).map(str::to_string).collect::<Vec<_>>();
            let at = (words(g).iter().zip(&words(e))).position(|(a, b)| a != b);
            let cut = |s: &str| s.chars().take(150).collect::<String>();
            bad.push(format!("word {at:?}\n  got  {}\n  want {}", cut(g), cut(e)));
        }
    }
    let rest: Vec<_> = got.iter().skip(expected.lines().count()).collect();
    assert!(
        bad.is_empty() && rest.is_empty(),
        "{} differ:\n{}\n{rest:#?}",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn as_in_v8() {
    compare(false);
}

/// The same through the merge a publish does.
#[test]
fn as_in_v8_merged() {
    compare(true);
}

#[test]
fn what_it_says() {
    let c = ide_wasm::convert(CLIB, "libs.CLib").unwrap();
    assert_eq!(c.imports, ["env.scale", "env.report"]);
    let has = |s: &str| assert!(c.api.iter().any(|a| a == s), "{s}: {:#?}", c.api);
    has("function crc32(a0:int, a1:int):int");
    has("function collatz(low0:int, high0:int):int");
    has("function floats(a0:Number, a1:Number, a2:int):Number");
    assert!(ide_wasm::convert(b"no", "A").is_err());
    assert!(ide_wasm::convert(CLIB, "1.b").is_err());
}

/// Control flow compilers don't write; the results are V8's.
#[test]
fn flow() {
    let wasm = wat::parse_str(include_str!("data/flow.wat")).unwrap();
    if let Some(p) = std::env::var_os("WASM_TEST_FLOW") {
        std::fs::write(p, &wasm).unwrap();
    }
    let swc = ide_wasm::convert(&wasm, "Flow").unwrap().swc;
    let source = "package { import flash.display.Sprite; public class Test extends Sprite {
        public function Test() {
            var f:Flow = new Flow(), i:int, a:Array = [], l:int;
            for (i = 0; i < 5; i++) a.push(f.leave(i & 1), f.carry(i), f.table(i), f.ifs(i * 2), f.selects(i - 1), f.order(i), f.early(i));
            for (i = 1; i < 100; i += 23) { l = f.fib(i); a.push(l, f.$hi); }
            l = f.before(-5, 20, 3); a.push(l, f.$hi);
            trace(a);
        } } }";
    let swf = movie(source, &[("/f.swc", &swc)], false);
    assert_eq!(play(&swf), [include_str!("data/flow.txt").trim()]);
}

/// Modules calling each other through their imports, and traps on the way: each keeps its
/// own memory. (The 16 bytes past the end are the class's own, and don't trap.)
#[test]
fn nested() {
    let wasm = wat::parse_str(
        r#"(module
          (import "env" "other" (func $other (param i32) (result i32)))
          (memory (export "memory") 1 2)
          (func (export "f") (param i32) (result i32)
            (i32.store (i32.const 0) (local.get 0))
            (i32.add (i32.mul (call $other (local.get 0)) (i32.const 1000)) (i32.load (i32.const 0))))
          (func (export "load") (param i32) (result i32) (i32.load (local.get 0)))
          (func (export "store") (param i32) (i32.store (local.get 0) (i32.const 1)))
          (func (export "grow") (param i32) (result i32) (memory.grow (local.get 0)))
          (func (export "stop") unreachable))"#,
    )
    .unwrap();
    if let Some(p) = std::env::var_os("WASM_TEST_PAIR") {
        std::fs::write(p, &wasm).unwrap();
    }
    let swc = ide_wasm::convert(&wasm, "Pair").unwrap().swc;
    let source = "package { import flash.display.Sprite; public class Test extends Sprite {
        private function bad(f:Function, ...a):String {
            try { return f.apply(null, a); } catch (e:Error) { return 'trap'; }
            return '';
        }
        public function Test() {
            var a:Pair, b:Pair;
            b = new Pair({env: {other: function(n:int):int {
                if (n == 3) throw new Error('three');
                return n > 0 ? a.f(n - 1) % 1000 : 7; }}});
            a = new Pair({env: {other: function(n:int):int { return n > 0 ? b.f(n - 1) % 1000 : 8; }}});
            trace(a.f(5), b.f(6), a.load(0), b.load(0));
            trace(bad(a.f, 4), a.load(0), b.load(0), a.f(1));
            trace(bad(a.load, 65532), bad(a.load, 65552), bad(a.load, -4), bad(a.store, 65552), bad(a.stop));
            trace(a.grow(2), a.grow(1), a.load(65536), bad(a.load, 131088), a.grow(1), b.load(0));
            trace(bad(function():void { new Pair().f(1); }));
        } } }";
    let got = play(&movie(source, &[("/p.swc", &swc)], false));
    let want = [
        // Each call further in stores over address 0: 1 in a, 0 in b.
        "1 1000 1 0",
        "trap 4 3 1",
        "0 trap trap trap trap",
        "-1 1 0 trap -1 0",
        "trap",
    ];
    assert_eq!(got, want);
}

/// A C program on the system interface prints what it does with node's.
#[test]
fn system() {
    let wasm = library("system.wasm", include_bytes!("data/system.wasm"));
    let c = ide_wasm::convert(&wasm, "Prog").unwrap();
    assert!(c.wasi && c.imports.is_empty(), "{:?}", c.imports);
    let source = "package { import flash.display.Sprite; public class Test extends Sprite {
        public function Test() {
            var p:Prog = new Prog();
            p.wasi.env.LANG = 'C';
            p.wasi.input('1 2\\nthree\\n-40 7\\n');
            p.wasi.writeFile('/in/given.txt', 'by the movie\\n');
            var code:int = p.wasi.run('one', 'two words', '\u{e9}');
            trace('exit ' + code + ', ' + p.wasi.readText('kept.txt') + ', ' + p.wasi.list().join().split('/').join(''));
        } } }";
    let got = play(&movie(source, &[("/p.swc", &c.swc)], false));
    let want: Vec<_> = include_str!("data/system.txt").lines().collect();
    for (i, w) in want.iter().enumerate() {
        assert_eq!(
            got.get(i).map_or("(nothing)", String::as_str),
            *w,
            "line {i}"
        );
    }
    assert_eq!(got.len(), want.len(), "{:#?}", &got[want.len()..]);
}

/// A library on the system interface: output given to a function, and functions of the
/// interface that the movie has its own of.
#[test]
fn library_output() {
    let c = ide_wasm::convert(include_bytes!("data/library.wasm"), "Lib").unwrap();
    let source = "package { import flash.display.Sprite; import splashcraft.wasm.WasiExit;
      public class Test extends Sprite {
        private var got:Array = [];
        public function Test() {
            var l:Lib = new Lib();
            l._initialize();
            var p:int = l.alloc(100);
            l.memory[p + l.writeString(p, 'J\u{fc}rgen')] = 0;
            trace(l.hello(p));
            l.prompt();
            l.wasi.flush();
            l.errors();
            l.wasi.onOutput = function(s:String, fd:int):void { got.push(fd + ':' + s); };
            l.hello(p); l.prompt(); l.halves(); l.errors();
            trace(got.join('|').split('\\n').join('/'));
            trace(Math.abs(l.now() - new Date().time / 1000) < 2, l.clocks(), l.terminal());
            l.wasi.writeFile('a/b.txt', 'x');
            l.memory[p + l.writeString(p, 'a/b.txt')] = 0;
            trace(l.times(p), l.wasi.list('a'), l.wasi.list('b'), l.wasi.readFile('a'));
            try { l.leave(3); } catch (e:WasiExit) { trace('left', e.code); }
            l.release(p);
            var own:Lib = new Lib({wasi_snapshot_preview1: {clock_time_get:
                function(id:int, l0:int, h0:int, out:int):int {
                    own.memory.position = out; own.memory.writeInt(0); own.memory.writeInt(1 << 20); return 0; }}});
            own._initialize();
            trace(own.now());
        } } }";
    let got = play(&movie(source, &[("/l.swc", &c.swc)], false));
    let want = [
        "Hello, J\u{fc}rgen!",
        "4116",
        "? ",
        "oh no",
        "1:Hello, J\u{fc}rgen!/|1:? |1:caf|1:\u{e9} |1:\u{65e5}.|2:oh no/",
        "true 1000000 7",
        "1 b.txt null null",
        "left 3",
        "4503599",
    ];
    assert_eq!(got, want);
}

/// Every function of the interface takes what WASI says (`i`: i32, `I`: i64), and gives
/// BADF for a file that isn't open.
#[test]
fn every_system_function() {
    const ALL: &str = "args_get:ii args_sizes_get:ii environ_get:ii environ_sizes_get:ii \
        clock_res_get:ii clock_time_get:iIi fd_advise:iIIi fd_allocate:iII fd_close:i \
        fd_datasync:i fd_fdstat_get:ii fd_fdstat_set_flags:ii fd_fdstat_set_rights:iII \
        fd_filestat_get:ii fd_filestat_set_size:iI fd_filestat_set_times:iIIi fd_pread:iiiIi \
        fd_prestat_get:ii fd_prestat_dir_name:iii fd_pwrite:iiiIi fd_read:iiii fd_readdir:iiiIi \
        fd_renumber:ii fd_seek:iIii fd_sync:i fd_tell:ii fd_write:iiii path_create_directory:iii \
        path_filestat_get:iiiii path_filestat_set_times:iiiiIIi path_link:iiiiiii \
        path_open:iiiiiIIii path_readlink:iiiiii path_remove_directory:iii path_rename:iiiiii \
        path_symlink:iiiii path_unlink_file:iii poll_oneoff:iiii proc_raise:i random_get:ii \
        sched_yield: sock_accept:iii sock_recv:iiiiii sock_send:iiiii sock_shutdown:ii";
    let (mut imports, mut calls, mut want) = (String::new(), String::new(), Vec::new());
    for f in ALL.split_whitespace() {
        let (name, params) = f.split_once(':').unwrap();
        let types: String = (params.chars())
            .map(|c| if c == 'I' { " i64" } else { " i32" })
            .collect();
        imports += &format!(
            "(import \"wasi_snapshot_preview1\" \"{name}\" (func ${name} (param{types}) (result i32)))\n"
        );
        let args: String = (params.chars())
            .map(|c| {
                if c == 'I' {
                    "(i64.const 99)"
                } else {
                    "(i32.const 99)"
                }
            })
            .collect();
        calls += &format!("(func (export \"{name}\") (result i32) (call ${name} {args}))\n");
        let code = match name {
            "clock_res_get" | "clock_time_get" => 28,
            "proc_raise" => 52,
            "path_symlink" => 58,
            _ if name.starts_with("fd_") || name.starts_with("path_") => 8,
            _ if name.starts_with("sock_") => 8,
            _ => 0,
        };
        want.push(format!("{name} {code}"));
    }
    let wasm = wat::parse_str(format!("(module {imports} (memory 1) {calls})")).unwrap();
    let c = ide_wasm::convert(&wasm, "All").unwrap();
    assert!(c.imports.is_empty(), "{:?}", c.imports);
    let names: Vec<_> = want.iter().map(|w| w.split_once(' ').unwrap().0).collect();
    let source = "package { import flash.display.Sprite; public class Test extends Sprite {
        public function Test() {
            var a:All = new All();
            for each (var s:String in '@'.split(' '))
                try { trace(s, a[s]()); } catch (e:Error) { trace(s, e); }
        } } }";
    let source = source.replace('@', &names.join(" "));
    assert_eq!(play(&movie(&source, &[("/a.swc", &c.swc)], true)), want);
}
