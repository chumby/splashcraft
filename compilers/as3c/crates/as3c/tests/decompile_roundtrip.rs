//! The decompiler: classes compiled, decompiled and compiled again give the same ABC, method
//! for method. Uses the repository's own playerglobal (crates/playerglobal).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use as3c::{Layered, MemoryFs, Request, SourceProvider};

fn playerglobal() -> Option<(String, Vec<u8>)> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../crates/playerglobal/swc/FP10.2/playerglobal.swc");
    std::fs::read(&p).ok().map(|b| ("/swc/playerglobal.swc".to_string(), b))
}

/// The classes in `files` (path under the source folder, text) compiled into one ABC block.
fn compile(pg: &(String, Vec<u8>), files: &[(String, String)], roots: &[String]) -> Vec<u8> {
    let mut fs = MemoryFs::new().with(&pg.0, pg.1.clone());
    for (p, t) in files {
        fs = fs.with(&format!("/src/{p}"), t.as_str());
    }
    let fs: Arc<dyn SourceProvider> = Arc::new(Layered::new(vec![Arc::new(fs)]));
    let req = Request { global_swc: pg.0.clone(), source_paths: vec!["/src".into()], roots: roots.to_vec(), warnings: false, ..Default::default() };
    let reply = as3c::compile(&req, fs);
    let errors: Vec<String> = reply.diagnostics.iter().filter(|d| d.severity == as3c::Severity::Error).map(|d| format!("{d:?}")).collect();
    assert!(errors.is_empty(), "{errors:#?}\n{files:#?}");
    assert_eq!(reply.abc_blocks.len(), 1);
    reply.abc_blocks[0].bytes.clone()
}

/// Each method's code as text, by its class and name.
fn methods(abc: &[u8]) -> BTreeMap<String, String> {
    let f = as3c_abc::read::read(abc).unwrap();
    let mut out = BTreeMap::new();
    let name = |mn: u32| format!("{:?}", f.cpool.multiname(mn));
    let mut put = |key: String, m: u32| {
        let body = f.bodies.iter().find(|b| b.method == m).map(|b| format!("{:?} {:?}", b.code, b.exceptions)).unwrap_or_default();
        out.insert(key, body);
    };
    for (i, c) in f.instances.iter().enumerate() {
        let cn = name(c.name);
        put(format!("{cn} iinit"), c.iinit);
        put(format!("{cn} cinit"), f.classes[i].cinit);
        for t in c.traits.iter().chain(&f.classes[i].traits) {
            if let as3c_abc::model::TraitData::Method { method, .. } = &t.data {
                put(format!("{cn} {}", name(t.name)), *method);
            }
        }
    }
    out
}

fn round_trip(sources: &[(&str, &str)]) {
    let Some(pg) = playerglobal() else { return };
    let files: Vec<(String, String)> = sources.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
    let roots: Vec<String> = files.iter().map(|(p, _)| p.trim_end_matches(".as").replace('/', ".")).collect();
    let first = compile(&pg, &files, &roots);
    let decompiled = as3c::decompile::decompile(&first).unwrap();
    for f in &decompiled {
        assert!(f.failures.is_empty(), "{}: {:?}\n{}", f.path, f.failures, f.text);
    }
    let again: Vec<(String, String)> = decompiled.iter().map(|f| (f.path.clone(), f.text.clone())).collect();
    let second = compile(&pg, &again, &roots);
    let (a, b) = (methods(&first), methods(&second));
    let texts: Vec<&str> = decompiled.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>(), "{}", texts.join("\n"));
    for (k, v) in &a {
        assert_eq!(Some(v), b.get(k), "{k} differs:\n{}", texts.join("\n"));
    }
}

#[test]
fn statements() {
    round_trip(&[(
        "p/Loops.as",
        r#"package p {
    public class Loops {
        private var _lines:Array = [];
        private var _i:int;
        public static const LIMIT:Number = 0.0;
        public function sum(a:Array, n:int):Number {
            var t:Number = 0;
            for (var i:int = 0, j:int = 0; i < n; i++, j += 2) { if (i == 3) continue; t += a[i] * j; }
            var k:int = 0;
            do { k++; } while (k < 10);
            for (var s:String in a) { trace(s); }
            for each (var v:Object in a) { if (v == null) break; trace(v); }
            return t;
        }
        public function pick(n:int, k:int):Object {
            var o:Object = null;
            while (n > 0) {
                o = _lines[k];
                if (n < o.length) { o.d(); break; }
                n = n - o.length;
                k++;
                o = k < _lines.length ? _lines[k] : null;
            }
            return o;
        }
        public function name(c:uint):String {
            var r:String = "";
            switch (c) {
                case 0: r = "zero"; break;
                case 1: r = "one"; break;
                case 2: r = "two";
                default: r += "!";
            }
            return r;
        }
        public function step():int { _i++; return (_i > 2) ? 1 : 2; }
        public function guard(x:Object):Boolean {
            try { return x.f() && !x.g() || x.h(); }
            catch (e:Error) { trace(e.message); }
            finally { trace("done"); }
            return false;
        }
        public function xml(x:XML, ns:Namespace):String { default xml namespace = ns; return x.a.@b; }
    }
}"#,
    )]);
}

#[test]
fn namespaces_and_constructors() {
    round_trip(&[
        ("q/inner.as", "package q { public namespace inner = \"http://example.com/inner\"; }"),
        (
            "q/Base.as",
            r#"package q {
    use namespace inner;
    public class Base {
        inner var _loaded:Boolean;
        protected var label:String;
        public function Base(l:String = null) { label = l; }
        inner function get kind():String { return "base"; }
        public function reset():void { _loaded = false; }
    }
}"#,
        ),
        (
            "q/Child.as",
            r#"package q {
    use namespace inner;
    public final class Child extends Base {
        private var _element:Object;
        private var _count:int = 3;
        public function Child(e:Object, l:String) { _element = e; super(l); }
        override inner function get kind():String { return "child"; }
        public function loaded():Boolean { return _loaded && _count > 0; }
    }
}"#,
        ),
    ]);
}

/// Statements whose jumps look like another statement's.
#[test]
fn control_flow() {
    round_trip(&[(
        "p/Flow.as",
        r#"package p {
    public class Flow {
        private var _on:Boolean;
        private var _o:Object;
        public function tryInIf():void {
            if (_on) {
                _on = false;
                try { _o.close(); } catch (err:Error) { }
            } else {
                _o.close();
            }
        }
        public function nested(x:Object):Object {
            var r:Object = null;
            while (r == null) {
                if (x.a != null) { r = x.a; break; }
                try { x = x.up(); }
                catch (e:Error) {
                    try { x = x.other(); }
                    catch (e2:Error) { r = x.last; break; }
                }
            }
            return r;
        }
        public function skip(n:int):int {
            var t:int = 0;
            for (var i:int = 0; i < n; i++) {
                if (_o.f(i)) {
                    if (_o.g(i)) { t += 2; continue; }
                    if (_o.h(i)) continue;
                }
                t++;
            }
            return t;
        }
        public function nothing(x:int):int {
            var r:int = 0;
            if (x == 1) { r = 5; } else if (x == 2) { r = 6; } else { ; }
            return r;
        }
        public function again(n:int):int {
            var t:int = 0;
            do { n--; if (n == 7) { t += 2; if (_on) continue; t = 1; } t++; } while (n > 0);
            do { n++; if (n > 9) break; if (n < 4) { t--; } else { t++; } } while (true);
            return t;
        }
    }
}"#,
    )]);
}

/// Assignments used as values, a `for each` variable first used inside a call, E4X filters
/// and regular expressions without flags.
#[test]
fn nested_values() {
    round_trip(&[(
        "p/Values.as",
        r#"package p {
    public class Values {
        private var _o:Object;
        public function assigned(ok:Boolean):Object {
            var s:String;
            if (ok && (s = _o.next()) != null) { return s; }
            while ((s = _o.next()) != null) { trace(s); }
            return null;
        }
        public function each(a:Array):void {
            var v:Array;
            var w:Array;
            for each (v in a) { (w = v[0] as Array).push(v); }
        }
        public function named(x:XML, n:String):XML {
            var all:XMLList = x.item;
            var one:XML = all.(@name == n)[0];
            return one;
        }
        public function time(s:String):Object { var r:RegExp = /^(\d+):(\d+)$/; return r.exec(s); }
    }
}"#,
    )]);
}

/// A function whose code creates itself is reported, not followed without end.
#[test]
fn function_inside_itself() {
    let Some(pg) = playerglobal() else { return };
    let src = "package p { public class R { public function f():Function { return function():Function { return function():void { }; }; } } }";
    let abc = compile(&pg, &[("p/R.as".into(), src.into())], &["p.R".into()]);
    let mut f = as3c_abc::read::read(&abc).unwrap();
    // The function within the function: made the outer one.
    let mut changed = false;
    for b in &mut f.bodies {
        let at: Vec<usize> = as3c_abc::op::decode(&b.code).unwrap().iter().filter(|i| i.op == 0x40).map(|i| i.offset as usize + 1).collect();
        for at in at {
            if b.method < 0x80 && b.code[at] != b.method as u8 {
                b.code[at] = b.method as u8;
                changed = true;
            }
        }
    }
    assert!(changed);
    let files = as3c::decompile::decompile_abc(&f);
    assert!(files.iter().any(|d| d.failures.iter().any(|m| m.contains("a function inside itself"))));
}

/// Named function expressions, XML literals, and a name two packages have.
#[test]
fn values_and_names() {
    round_trip(&[
        (
            "p/Vals.as",
            r#"package p {
    import q.Shape;
    import flash.display.Shape;
    public class Vals {
        public var a:q.Shape;
        public var b:flash.display.Shape;
        public function xml(v:String, n:int):XML { return <a id={v}><b>{n}</b>text</a>; }
        public function list():XMLList { return <><i/><i k="1"/></>; }
        public function make():void { a = new q.Shape(); b = new flash.display.Shape(); }
    }
}"#,
        ),
        ("q/Shape.as", "package q { public class Shape { public var n:int; } }"),
    ]);
    round_trip(&[(
        "p/Fact.as",
        "package p { public class Fact { public function Fact() {} public function fact():Function { return function f(n:int):int { return n < 2 ? 1 : n * f(n - 1); }; } } }",
    )]);
}

/// Code as other compilers write it, put in place of `f`'s: the source it is read as.
fn read_as(code: &[u8]) -> Option<String> {
    let pg = playerglobal()?;
    let src = "package { public class T { public function f(a:int, b:int):* { return a; } } }";
    let abc = compile(&pg, &[("T.as".into(), src.into())], &["T".into()]);
    let mut f = as3c_abc::read::read(&abc).unwrap();
    let as3c_abc::model::TraitData::Method { method, .. } = f.instances[0].traits[0].data else { panic!("no method") };
    let body = f.bodies.iter_mut().find(|b| b.method == method).unwrap();
    body.code = code.to_vec();
    (body.local_count, body.max_stack) = (6, 6);
    let files = as3c::decompile::decompile(&as3c_abc::write::write(&f)).unwrap();
    assert!(files[0].failures.is_empty(), "{:?}\n{}", files[0].failures, files[0].text);
    let text: Vec<&str> = files[0].text.lines().skip_while(|l| !l.contains("function f(")).skip(2).map(str::trim).collect();
    Some(text.join(" ").split(" } public function").next().unwrap_or_default().to_string())
}

#[test]
fn other_compilers_code() {
    // Line numbers between the instructions.
    let Some(t) = read_as(&[0xd0, 0x30, 0xf0, 1, 0xd1, 0xf0, 2, 0xd2, 0xa0, 0xf0, 3, 0x48]) else { return };
    assert!(t.starts_with("return param1 + param2;"), "{t}");
    // Junk that is jumped over.
    let t = read_as(&[0xd0, 0x30, 0x10, 2, 0, 0, 0x29, 0x1d, 0xd1, 0x48]).unwrap();
    assert!(t.starts_with("return param1;"), "{t}");
    // A loop that jumps back to its test: `while (a < b) { a++; } return a;`
    let t = read_as(&[0xd0, 0x30, 0x09, 0xd1, 0xd2, 0x0c, 6, 0, 0, 0xc2, 1, 0x10, 0xf3, 0xff, 0xff, 0xd1, 0x48]).unwrap();
    assert!(t.contains("while (param1 < param2) { param1++; } return param1;"), "{t}");
    // `(false, a, iffalse, pop, b)`: `a && b`.
    let t = read_as(&[0xd0, 0x30, 0x27, 0xd1, 0x12, 2, 0, 0, 0x29, 0xd2, 0x48]).unwrap();
    assert!(t.starts_with("return param1 && param2;"), "{t}");
    // A lookupswitch straight after its value: cases 0 and 1.
    let t = read_as(&[0xd0, 0x30, 0xd1, 0x1b, 14, 0, 0, 1, 11, 0, 0, 14, 0, 0, 0x24, 7, 0x48, 0x24, 8, 0x48]).unwrap();
    assert!(t.contains("switch (param1) { case 0: return 7; default: return 8; }"), "{t}");
}
