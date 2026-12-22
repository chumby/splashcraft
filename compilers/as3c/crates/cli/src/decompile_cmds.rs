//! `as3c decompile` and `as3c decompile-check`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use as3c_abc::model::{AbcFile, Multiname, TraitData};
use as3c_abc::op::{self, Args};

/// The SWF version of a movie (none for `.abc` and `.swc`).
fn swf_version(path: &Path) -> Option<u8> {
    let mut b = [0u8; 4];
    use std::io::Read as _;
    std::fs::File::open(path).ok()?.read_exact(&mut b).ok()?;
    matches!(&b[..3], b"FWS" | b"CWS" | b"ZWS").then_some(b[3])
}

/// The publish target for a SWF version.
fn target_for(v: Option<u8>) -> as3c::Target {
    use as3c::Target::*;
    match v {
        Some(9) => Fp9,
        Some(10) => Fp10,
        Some(12) => Fp10_3,
        Some(13) => Fp11_0,
        Some(14) => Fp11_1,
        Some(15) => Fp11_2,
        Some(16) => Fp11_3,
        Some(17) => Fp11_4,
        Some(18) => Fp11_5,
        Some(19) => Fp11_6,
        Some(20) => Fp11_7,
        Some(21) => Fp11_8,
        Some(22..) => Fp11_9,
        _ => Fp10_2,
    }
}

/// The ABC blocks of a `.abc`, `.swf` or `.swc` file.
fn abc_blocks(path: &Path) -> Result<Vec<Vec<u8>>, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "abc" => Ok(vec![data]),
        "swc" => {
            let swc = as3c::swc::read_swc(&data).map_err(|e| e.0)?;
            Ok(swc.libraries.into_iter().flat_map(|l| l.abc.into_iter().map(|a| a.abc)).collect())
        }
        _ => {
            let swf = as3c::swf::parse(&data).map_err(|e| e.0)?;
            Ok(swf.abc_blocks().into_iter().map(|a| a.abc).collect())
        }
    }
}

fn files_of(args: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn walk(p: &Path, out: &mut Vec<PathBuf>) {
        if p.is_dir() {
            let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
            v.sort();
            for q in v {
                walk(&q, out);
            }
        } else if let Some(e) = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase())
            && matches!(e.as_str(), "swf" | "swc" | "abc")
            && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("._"))
        {
            out.push(p.to_path_buf());
        }
    }
    for a in args {
        walk(Path::new(a), &mut out);
    }
    out
}

/// `as3c decompile FILE [-o DIR]`: the source files of its ABC, written under DIR (else listed).
pub fn decompile(args: &[String]) {
    let mut out_dir = None;
    let mut inputs = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out_dir = it.next().cloned(),
            _ => inputs.push(a.clone()),
        }
    }
    for f in files_of(&inputs) {
        let blocks = match abc_blocks(&f) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{e}");
                continue;
            }
        };
        for b in blocks {
            let files = match as3c::decompile::decompile(&b) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}: {e}", f.display());
                    continue;
                }
            };
            for d in files {
                for fl in &d.failures {
                    eprintln!("{}: {}: {fl}", f.display(), d.name);
                }
                match &out_dir {
                    Some(dir) => {
                        let p = Path::new(dir).join(&d.path);
                        if let Some(parent) = p.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if let Err(e) = std::fs::write(&p, &d.text) {
                            eprintln!("{}: {e}", p.display());
                        }
                    }
                    None => print!("// ---- {}\n{}", d.path, d.text),
                }
            }
        }
    }
}

/// A method's code with names written out and branches as instruction counts, for comparing
/// two compiles. With `offs`, for reading: byte offsets and the exception table too.
fn method_text(abc: &AbcFile, m: u32, depth: usize, offs: bool) -> String {
    let Some(b) = abc.bodies.iter().find(|b| b.method == m) else { return "(no body)".into() };
    let Ok(ins) = op::decode(&b.code) else { return "(bad code)".into() };
    let at: HashMap<u32, usize> = ins.iter().enumerate().map(|(k, x)| (x.offset, k)).collect();
    let mut o = String::new();
    let _ = writeln!(o, "locals={} maxstack={} scope={}", b.local_count, b.max_stack, b.max_scope_depth - b.init_scope_depth);
    let mut k = 0;
    for (n, x) in ins.iter().enumerate() {
        if matches!(x.op, 0xef..=0xf1) {
            continue;
        }
        let name = op::info(x.op).map_or("?", |i| i.name);
        let end = ins.get(n + 1).map_or(b.code.len() as u32, |y| y.offset);
        let arg = match &x.args {
            Args::None => String::new(),
            Args::Branch(d) => {
                let t = (end as i64 + *d as i64) as u32;
                format!(" ->{}", at.get(&t).map_or(-1, |&t| t as i64 - n as i64))
            }
            Args::LookupSwitch { default, cases } => {
                let r = |d: i32| at.get(&((x.offset as i64 + d as i64) as u32)).map_or(-1, |&t| t as i64 - n as i64);
                format!(" {} {:?}", r(*default), cases.iter().map(|c| r(*c)).collect::<Vec<_>>())
            }
            Args::U30(v) | Args::U30U30(v, _) => {
                let v = *v;
                let s = match x.op {
                    0x2c | 0x06 => format!("{:?}", String::from_utf8_lossy(abc.cpool.string(v).unwrap_or_default())),
                    0x2d => format!("{}", abc.cpool.ints.get(v as usize - 1).copied().unwrap_or(0)),
                    0x2e => format!("{}", abc.cpool.uints.get(v as usize - 1).copied().unwrap_or(0)),
                    0x2f => format!("{}", abc.cpool.doubles.get(v as usize - 1).copied().unwrap_or(0.0)),
                    0x40 if depth < 4 => format!("{{\n{}}}", method_text(abc, v, depth + 1, offs)),
                    0x40 => "fn".into(),
                    0x58 => "class".into(),
                    0x5a => format!("{}", v),
                    0x04 | 0x05 | 0x45 | 0x46 | 0x4a | 0x4c | 0x4e | 0x4f | 0x59 | 0x5d | 0x5e | 0x60 | 0x61 | 0x66 | 0x68 | 0x6a | 0x80 | 0x86
                    | 0xb2 => mn_text(abc, v),
                    _ => v.to_string(),
                };
                match x.args {
                    Args::U30U30(_, c) => format!(" {s} {c}"),
                    _ => format!(" {s}"),
                }
            }
            Args::U8(v) => format!(" {v}"),
            Args::Debug { .. } | Args::BkptLine(_) => String::new(),
        };
        if offs {
            let arg = match &x.args {
                Args::Branch(d) => format!(" @{}", end as i64 + *d as i64),
                Args::LookupSwitch { default, cases } => {
                    let at = |d: i32| x.offset as i64 + d as i64;
                    format!(" @{} {:?}", at(*default), cases.iter().map(|&c| at(c)).collect::<Vec<_>>())
                }
                _ => arg,
            };
            let _ = writeln!(o, "{}: {name}{arg}", x.offset);
        } else {
            let _ = writeln!(o, "{k}: {name}{arg}");
        }
        k += 1;
    }
    if offs {
        for e in &b.exceptions {
            let _ = writeln!(o, "try {}..{} catch @{} {} {}", e.from, e.to, e.target, mn_text(abc, e.exc_type), mn_text(abc, e.var_name));
        }
    }
    o
}

fn mn_text(abc: &AbcFile, i: u32) -> String {
    let s = |i: u32| String::from_utf8_lossy(abc.cpool.string(i).unwrap_or_default()).into_owned();
    let ns = |i: u32| abc.cpool.namespace(i).map(|n| format!("{}:{}", n.kind, s(n.name))).unwrap_or_default();
    match abc.cpool.multiname(i) {
        Some(Multiname::QName { attr, ns: n, name }) => format!("Q{}({},{})", if *attr { "A" } else { "" }, ns(*n), s(*name)),
        Some(Multiname::Multiname { attr, name, .. }) => format!("M{}({})", if *attr { "A" } else { "" }, s(*name)),
        Some(Multiname::MultinameL { .. }) => "L".into(),
        Some(Multiname::RTQName { name, .. }) => format!("RT({})", s(*name)),
        Some(Multiname::RTQNameL { .. }) => "RTL".into(),
        Some(Multiname::TypeName { base, params }) => {
            format!("{}<{}>", mn_text(abc, *base), params.iter().map(|p| mn_text(abc, *p)).collect::<Vec<_>>().join(","))
        }
        None => "*".into(),
    }
}

/// Every class method of the ABC, keyed by class and member.
fn methods(abc: &AbcFile, offs: bool) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (ci, inst) in abc.instances.iter().enumerate() {
        let cname = mn_text(abc, inst.name);
        out.insert(format!("{cname} constructor"), method_text(abc, inst.iinit, 0, offs));
        out.insert(format!("{cname} static init"), method_text(abc, abc.classes[ci].cinit, 0, offs));
        for (traits, st) in [(&inst.traits, ""), (&abc.classes[ci].traits, "static ")] {
            for t in traits {
                if let TraitData::Method { method, .. } = t.data {
                    let k = match t.tag() {
                        2 => "get ",
                        3 => "set ",
                        _ => "",
                    };
                    out.insert(format!("{cname} {st}{k}{}", mn_text(abc, t.name)), method_text(abc, method, 0, offs));
                }
            }
        }
    }
    for s in &abc.scripts {
        for t in &s.traits {
            if let TraitData::Method { method, .. } | TraitData::Function { method, .. } = t.data {
                out.insert(format!("function {}", mn_text(abc, t.name)), method_text(abc, method, 0, offs));
            }
        }
    }
    out
}

/// `as3c dump-method FILE CLASS MEMBER`: the bytecode of the methods whose class and member
/// names contain these texts, with byte offsets.
pub fn dump_method(args: &[String]) {
    let [file, class, member] = args else {
        eprintln!("usage: as3c dump-method FILE CLASS MEMBER");
        return;
    };
    for b in abc_blocks(Path::new(file)).unwrap_or_default() {
        let Ok(abc) = as3c_abc::read::read(&b) else { continue };
        for (k, v) in methods(&abc, true) {
            if k.split_once(' ').is_some_and(|(c, m)| c.contains(class.as_str()) && m.contains(member.as_str())) {
                println!("== {k}\n{v}");
            }
        }
    }
}

/// Precompiled component classes (the legacy program's component library, compiled in a mode
/// whose member references source can't reproduce): counted on their own.
fn is_component(key: &str) -> bool {
    ["fl.controls", "fl.core", "fl.containers", "fl.managers", "fl.data", "fl.events", "fl.livepreview"]
        .iter()
        .any(|p| key.starts_with(&format!("Q(22:{p}")))
}

#[derive(Default)]
struct Tally {
    comp_methods: usize,
    comp_same: usize,
    files: usize,
    blocks: usize,
    compiled: usize,
    methods: usize,
    same: usize,
    not_decompiled: usize,
    /// Why methods weren't decompiled, and the first differences, with their counts.
    why: BTreeMap<String, usize>,
    diffs: BTreeMap<String, usize>,
}

impl Tally {
    fn add(&mut self, o: Tally) {
        self.comp_methods += o.comp_methods;
        self.comp_same += o.comp_same;
        self.files += o.files;
        self.blocks += o.blocks;
        self.compiled += o.compiled;
        self.methods += o.methods;
        self.same += o.same;
        self.not_decompiled += o.not_decompiled;
        for (k, n) in o.why {
            *self.why.entry(k).or_default() += n;
        }
        for (k, n) in o.diffs {
            *self.diffs.entry(k).or_default() += n;
        }
    }
}

/// `decompile-check`'s options.
struct CheckOptions {
    show: usize,
    failures: bool,
    global: String,
    libs: Vec<String>,
    keep: Option<String>,
}

/// One file's result: its counts, its differing methods (up to `show`) and its report line.
#[derive(Default)]
struct Checked {
    tally: Tally,
    differing: Vec<String>,
    report: String,
}

/// `as3c decompile-check [--show N] [--global-swc SWC] [--lib SWC] FILES|DIRS…`: decompile each
/// movie's ABC, compile the source again, compare each method's code. `--failures` lists the
/// methods that aren't decompiled; `--jobs N` files are checked at a time (default 8).
pub fn decompile_check(args: &[String]) {
    let mut o = CheckOptions {
        show: 0,
        failures: false,
        global: String::from("crates/playerglobal/swc/FP11.9/playerglobal.swc"),
        libs: Vec::new(),
        keep: None,
    };
    let mut jobs = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let mut inputs = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--show" => o.show = it.next().and_then(|v| v.parse().ok()).unwrap_or(5),
            "--failures" => o.failures = true,
            "--jobs" => jobs = it.next().and_then(|v| v.parse().ok()).unwrap_or(jobs).max(1),
            "--global-swc" => o.global = it.next().cloned().unwrap_or_default(),
            "--lib" => o.libs.extend(it.next().cloned()),
            "--keep" => o.keep = it.next().cloned(),
            _ => inputs.push(a.clone()),
        }
    }
    let files = files_of(&inputs);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut t = Tally::default();
    std::thread::scope(|sc| {
        for _ in 0..jobs {
            let (tx, next, files, o) = (tx.clone(), &next, &files, &o);
            // The compiler recurses deeply: as much stack as the main thread has.
            let worker = move || {
                while let Some((k, f)) = {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    files.get(k).map(|f| (k, f))
                } {
                    let _ = tx.send((k, check_file(f, o)));
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(sc, worker).expect("a thread");
        }
        drop(tx);
        // Reported in the files' order.
        let mut waiting = BTreeMap::new();
        let (mut at, mut shown) = (0, 0);
        for (k, c) in rx {
            waiting.insert(k, c);
            while let Some(c) = waiting.remove(&at) {
                at += 1;
                for d in c.differing.iter().take(o.show - shown) {
                    print!("{d}");
                }
                shown = o.show.min(shown + c.differing.len());
                print!("{}", c.report);
                t.add(c.tally);
            }
        }
    });
    println!(
        "files {} blocks {} compiled {} | methods {} same {} ({:.1}%) | not decompiled {}",
        t.files,
        t.blocks,
        t.compiled,
        t.methods,
        t.same,
        100.0 * t.same as f64 / t.methods.max(1) as f64,
        t.not_decompiled
    );
    let own = t.methods - t.comp_methods;
    println!(
        "  without the component library: methods {own} same {} ({:.1}%); components {} same {}",
        t.same - t.comp_same,
        100.0 * (t.same - t.comp_same) as f64 / own.max(1) as f64,
        t.comp_methods,
        t.comp_same
    );
    let mut v: Vec<_> = t.why.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (k, n) in v.iter().take(15) {
        println!("  {n:5}  {k}");
    }
    let mut d: Vec<_> = t.diffs.into_iter().collect();
    d.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("first differences (original / ours):");
    for (k, n) in d.iter().take(25) {
        println!("  {n:5}  {k}");
    }
}

/// One file of `decompile-check`.
fn check_file(f: &Path, o: &CheckOptions) -> Checked {
    let mut c = Checked::default();
    let Ok(blocks) = abc_blocks(f) else { return c };
    if blocks.is_empty() {
        return c;
    }
    let t = &mut c.tally;
    t.files += 1;
    let mut units = Vec::new();
    let mut originals = Vec::new();
    let mut ok = true;
    for b in &blocks {
        let Ok(abc) = as3c_abc::read::read(b) else {
            ok = false;
            break;
        };
        t.blocks += 1;
        for d in as3c::decompile::decompile_abc(&abc) {
            t.not_decompiled += d.failures.len();
            for fl in &d.failures {
                if o.failures {
                    let _ = writeln!(c.report, "{}: {}: {fl}", f.display(), d.name);
                }
                let key: String =
                    fl.split_once("at ").map_or(fl.as_str(), |x| x.1).split_once(": ").map_or(fl.as_str(), |x| x.1).chars().take(50).collect();
                *t.why.entry(key).or_default() += 1;
            }
            units.push(d);
        }
        originals.push(abc);
    }
    if !ok {
        return c;
    }
    if let Some(dir) = &o.keep {
        let base = Path::new(dir).join(f.file_stem().unwrap_or_default());
        for u in &units {
            let p = base.join(&u.path);
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(&base));
            let _ = std::fs::write(&p, &u.text);
        }
    }
    let mut req = as3c::Request { global_swc: o.global.clone(), warnings: false, ..Default::default() };
    req.target = target_for(swf_version(f));
    req.library_paths = o.libs.clone();
    // The files on a source path of their own (as a project's classes are found).
    let mut mem = as3c::MemoryFs::new();
    for u in &units {
        if u.name.starts_with("script") && !u.name.contains('.') && u.text.contains("// The script's own code") {
            continue;
        }
        // Namespace definitions come in through their imports (one as a root of its own
        // gives errors from the global SWC).
        let only_ns = u.text.contains(" namespace ") && !u.text.contains("class ") && !u.text.contains("interface ") && !u.text.contains("function ");
        if !u.internal && !only_ns {
            req.roots.push(u.name.clone());
        }
        mem.insert(&format!("/decompiled/{}", u.path), u.text.clone().into_bytes());
    }
    req.source_paths.push("/decompiled".into());
    let fs = as3c::Layered::new(vec![Arc::new(mem), Arc::new(as3c::DiskFs)]);
    let reply = as3c::compile(&req, Arc::new(fs));
    let errors: Vec<_> = reply.diagnostics.iter().filter(|d| d.severity == as3c::Severity::Error).collect();
    let mut theirs = BTreeMap::new();
    for a in &originals {
        theirs.extend(methods(a, false));
    }
    t.methods += theirs.len();
    if !errors.is_empty() {
        let _ = writeln!(
            c.report,
            "{}: {} compile errors, first: {}({}): {}",
            f.display(),
            errors.len(),
            errors[0].unit_id,
            errors[0].line,
            errors[0].message
        );
        if o.show > 0 {
            for e in errors.iter().take(o.show) {
                let _ = writeln!(c.report, "    {}({}): {}", e.unit_id, e.line, e.message);
            }
        }
        return c;
    }
    t.compiled += 1;
    let mut ours = BTreeMap::new();
    for b in &reply.abc_blocks {
        if let Ok(a) = as3c_abc::read::read(&b.bytes) {
            ours.extend(methods(&a, false));
        }
    }
    let mut same = 0;
    for (k, v) in &theirs {
        let comp = is_component(k);
        if comp {
            t.comp_methods += 1;
        }
        match ours.get(k) {
            Some(w) if w == v => {
                same += 1;
                if comp {
                    t.comp_same += 1;
                }
            }
            _ if comp => {}
            w => {
                let w2 = w.map(String::as_str).unwrap_or("(missing)");
                let (la, lb): (Vec<&str>, Vec<&str>) = (v.lines().collect(), w2.lines().collect());
                let fi = la.iter().zip(&lb).position(|(x, y)| x != y).unwrap_or(la.len().min(lb.len()));
                let strip = |l: Option<&&str>| {
                    l.map(|l| l.split_once(": ").map_or(*l, |x| x.1).split(' ').next().unwrap_or("").to_string()).unwrap_or_else(|| "end".into())
                };
                *t.diffs.entry(format!("{} / {}", strip(la.get(fi)), strip(lb.get(fi)))).or_default() += 1;
                if c.differing.len() < o.show {
                    c.differing.push(format!("--- {} : {k}\n{}", f.display(), diff_text(v, w.map(String::as_str).unwrap_or("(missing)\n"))));
                }
            }
        }
    }
    t.same += same;
    let _ = writeln!(c.report, "{}: {same}/{} methods the same", f.display(), theirs.len());
    c
}

fn diff_text(a: &str, b: &str) -> String {
    let mut o = String::new();
    let a: Vec<&str> = a.lines().collect();
    let b: Vec<&str> = b.lines().collect();
    let first = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    let from = first.saturating_sub(3);
    for (k, l) in a.iter().enumerate().skip(from).take(12) {
        let _ = writeln!(o, "  orig {}{l}", if k >= first { "*" } else { " " });
    }
    for (k, l) in b.iter().enumerate().skip(from).take(12) {
        let _ = writeln!(o, "  ours {}{l}", if k >= first { "*" } else { " " });
    }
    o
}
