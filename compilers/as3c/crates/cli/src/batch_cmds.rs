//! `as3c batch`: legacy 5.5's batch compiler on the disk, printing what its Java harness prints
//! (diagnostics, then one base64 ABC per output plug).

use std::io::Write;

use as3c::batch::{BatchOptions, ClassPath, SourceFile, SwcGroupKind, SwcGroups};

struct DiskClassPath {
    roots: Vec<String>,
}

impl ClassPath for DiskClassPath {
    fn find(&self, dotted: &str) -> Option<SourceFile> {
        if dotted.contains('$') {
            return None;
        }
        let rel = format!("{}.as", dotted.replace('.', "/"));
        for r in &self.roots {
            let p = std::path::Path::new(r).join(&rel);
            if p.is_file() {
                let text = std::fs::read(&p).ok()?;
                return Some(SourceFile { path: p.to_string_lossy().into_owned(), root: r.clone(), text });
            }
        }
        None
    }

    fn has_package(&self, pkg: &str) -> bool {
        let rel = pkg.replace('.', "/");
        self.roots.iter().any(|r| std::path::Path::new(r).join(&rel).is_dir())
    }

    fn include(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        use as3c_syntax::IncludeResolver;
        crate::DiskIncludes.resolve(from, filespec)
    }

    fn asset(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }
}

fn load(groups: &mut SwcGroups, kind: SwcGroupKind, path: &str) {
    let fs = as3c::DiskFs;
    match as3c::swc::load_swc(&fs, path) {
        Ok(swc) => groups.add_swc(kind, path, &swc),
        Err(e) => eprintln!("as3c: {path}: {}", e.0),
    }
}

/// `as3c batch -Dsp=DIR[;DIR] [-Dpg=playerglobal.swc] [-Dlib=a.swc;b.swc] [-Dflags=strict,as3,...] ROOT...`
pub fn batch(args: &[String]) {
    // Legacy 5.5 runs on a current JVM, so its HashMaps iterate as Java 8's do.
    let mut opts = BatchOptions { java_maps: as3c::batch::java_map::JavaMaps::Java8, ..BatchOptions::default() };
    let mut timelines: Vec<as3c::batch::movieclip::TimelinePlug> = Vec::new();
    let mut sp = Vec::new();
    let mut pg = String::new();
    let mut libs = Vec::new();
    let mut roots = Vec::new();
    let mut jobs = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-Dsp=") {
            sp.extend(
                v.split(';').filter(|s| !s.is_empty()).map(|s| std::path::absolute(s).map(|p| p.to_string_lossy().into_owned()).unwrap_or(s.into())),
            );
        } else if let Some(v) = a.strip_prefix("-Dpg=") {
            pg = v.to_string();
        } else if let Some(v) = a.strip_prefix("-Dlib=") {
            libs.extend(v.split(';').filter(|s| !s.is_empty()).map(String::from));
        } else if let Some(v) = a.strip_prefix("-Dflags=") {
            opts.strict = false;
            opts.as3 = false;
            for f in v.split(',') {
                match f.trim() {
                    "strict" => opts.strict = true,
                    "as3" => opts.as3 = true,
                    "warnings" | "coach" => opts.warnings = true,
                    "debug" => opts.debug = true,
                    "omittrace" => opts.omit_trace = true,
                    "metadata" => opts.emit_metadata = true,
                    "optimize" => opts.optimize = true,
                    "" => {}
                    // Numeric flags (e.g. 4096 ASCFLAG_AUTO_DECLARE, which the compiler never reads).
                    n if n.chars().all(|c| c.is_ascii_digit()) => {}
                    other => {
                        eprintln!("as3c: unknown flag {other}");
                        std::process::exit(2);
                    }
                }
            }
        } else if let Some(v) = a.strip_prefix("-Dexpected=") {
            opts.expected_bases = v.split(',').filter_map(|e| e.split_once('=')).map(|(c, b)| (c.into(), b.into())).collect();
        } else if let Some(v) = a.strip_prefix("-Djobs=") {
            jobs = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-Dtimelines=") {
            match read_timeline_spec(v, &mut opts) {
                Ok(t) => timelines = t,
                Err(e) => {
                    eprintln!("as3c: {v}: {e}");
                    std::process::exit(2);
                }
            }
        } else if let Some(v) = a.strip_prefix("-Djava=") {
            opts.java_maps = if v == "5" { as3c::batch::java_map::JavaMaps::Java5 } else { as3c::batch::java_map::JavaMaps::Java8 };
        } else if let Some(v) = a.strip_prefix("-DswfVersion=") {
            opts.swf_version = v.parse().unwrap_or(11);
        } else if a.starts_with("-D") {
            eprintln!("as3c: unknown option {a}");
            std::process::exit(2);
        } else {
            roots.push(a.clone());
        }
    }
    if pg.is_empty() {
        pg = std::env::var("PLAYERGLOBAL").unwrap_or_else(|_| format!("{GLOBALS}/FP10.2/playerglobal.swc"));
    }
    let mut groups = SwcGroups::default();
    load(&mut groups, SwcGroupKind::PlayerGlobal, &pg);
    for l in &libs {
        load(&mut groups, SwcGroupKind::Library, l);
    }
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    match jobs {
        // One compile per line: SRC_DIR<TAB>ROOT ROOT ...; each job's output follows "JOB <n>".
        Some(file) => {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            for (n, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
                let (src, rs) = line.split_once('\t').unwrap_or((line, ""));
                let src = std::path::absolute(src).map(|p| p.to_string_lossy().into_owned()).unwrap_or(src.into());
                let roots: Vec<String> = rs.split_whitespace().map(String::from).collect();
                let _ = writeln!(out, "JOB {n}");
                run(&mut out, &opts, &DiskClassPath { roots: vec![src] }, &groups, &[], &roots);
            }
        }
        None => run(&mut out, &opts, &DiskClassPath { roots: sp }, &groups, &timelines, &roots),
    }
}

/// The harness's timeline spec (`as3c::batch::movieclip::parse_spec`); paths are relative
/// to the spec file.
fn read_timeline_spec(spec: &str, opts: &mut BatchOptions) -> Result<Vec<as3c::batch::movieclip::TimelinePlug>, String> {
    let text = std::fs::read_to_string(spec).map_err(|e| e.to_string())?;
    let base = std::path::Path::new(spec).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let root = std::path::absolute(&base).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let read = |name: &str| {
        let p = std::path::Path::new(name);
        std::fs::read(if p.is_absolute() { p.to_path_buf() } else { base.join(name) }).ok()
    };
    let (plugs, implicit) = as3c::batch::movieclip::parse_spec(&text, &root, &read)?;
    if implicit.is_some() {
        opts.implicit_imports = implicit;
    }
    Ok(plugs)
}

fn run(
    out: &mut impl Write,
    opts: &BatchOptions,
    cp: &DiskClassPath,
    groups: &SwcGroups,
    timelines: &[as3c::batch::movieclip::TimelinePlug],
    roots: &[String],
) {
    // A panic is a bug; report it like legacy 5.5 reports a Java exception and go on.
    let r = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| as3c::batch::compile_with_timelines(opts, cp, groups, timelines, roots))) {
        Ok(r) => r,
        Err(_) => {
            let _ = writeln!(out, "X panic");
            return;
        }
    };
    for d in &r.diags {
        let code = if d.code > 0 { format!("[{}] ", d.code) } else { String::new() };
        let _ = writeln!(out, "{} {}:{}:{}: {}{}", if d.warning { "W" } else { "E" }, d.origin, d.line, d.col, code, d.message);
    }
    if r.aborted {
        let _ = writeln!(out, "X aborted");
    }
    for (i, u) in r.units.iter().enumerate() {
        // Legacy 5.5 labels a block with its plug's handler key: the class name for source plugs
        // (as the harness creates them), `swc(script)` for SWC plugs.
        let label = if u.is_swc || u.generated || u.timeline { &u.key } else { &u.classname };
        let abc = if r.merged && i > 0 { "-".to_string() } else { base64(&u.abc) };
        let _ = writeln!(out, "ABC {label} [] false false {abc}");
    }
    let _ = writeln!(out, "DONE false");
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// SplashCraft's own playerglobal and airglobal SWCs, one folder per target (in the source tree).
const GLOBALS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../crates/playerglobal/swc");

const COMPILE_HELP: &str = "usage: as3c compile [options] ROOT_CLASS...
  --source-path DIR            (repeatable) where pkg/Name.as files are found
  --global-swc FILE            playerglobal.swc / airglobal.swc (default: SplashCraft's own, crates/playerglobal/swc/<target>/)
  --library-path SWC|DIR       (repeatable) SWCs whose used classes are linked
  --external-library-path SWC|DIR  (repeatable) SWCs used for compiling only
  --target fp9|fp10|fp10.2|fl4|air2.5|air2.6
  --no-strict  --no-warnings  --es  --debug  --omit-trace
  --all-warnings               report the warnings legacy 5.5 turns off (1104, 1114, ...)
  --no-authoring-defines       drop the default CONFIG::FLASH_AUTHORING=true
  --no-merge                   one ABC block per unit (as for a SWC export) instead of one merged block
  --define NS::NAME=VALUE      (repeatable) CONFIG constant, value as AS3 source (added to the defaults)
  --timelines FILE             timeline classes (Request::timeline_classes), one directive per line:
                                 folder DIR/            Request::timeline_folder
                                 noauto                 declare_stage_instances = false
                                 timeline CLASS BASE [provided]   starts a TimelineClass (unit id timeline:CLASS)
                                 instance NAME TYPE     a stage instance
                                 script FRAME UNIT FILE a frame script (FRAME 0-based; FILE relative to FILE's folder)
  -o DIR                       write one .abc per output block (link order) to DIR";

/// `--timelines FILE` (see [`COMPILE_HELP`]).
fn read_timelines(path: &str, req: &mut as3c::Request) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let dir = std::path::Path::new(path).parent().unwrap_or(std::path::Path::new("."));
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let bad = || format!("{path}: bad line: {line}");
        match f.as_slice() {
            [] => {}
            [c, ..] if c.starts_with('#') => {}
            ["folder", d] => req.timeline_folder = d.to_string(),
            ["noauto"] => req.declare_stage_instances = false,
            ["timeline", class, base, rest @ ..] => req.timeline_classes.push(as3c::TimelineClass {
                qualified_name: class.to_string(),
                base_class: base.to_string(),
                class_provided: rest == ["provided"],
                unit_id: format!("timeline:{class}"),
                stage_instances: Vec::new(),
                frame_scripts: Vec::new(),
                ik_setups: Vec::new(),
                component_setups: Vec::new(),
                string_setups: Vec::new(),
                locale_setup: String::new(),
                constructor_setup: String::new(),
                rsl_setup: String::new(),
                accessibility: Default::default(),
            }),
            ["instance", name, ty] => req
                .timeline_classes
                .last_mut()
                .ok_or_else(bad)?
                .stage_instances
                .push(as3c::StageInstance { name: name.to_string(), type_qname: ty.to_string() }),
            ["script", frame, unit, file] => {
                let source = std::fs::read_to_string(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
                let frame_index = frame.parse().map_err(|_| bad())?;
                req.timeline_classes.last_mut().ok_or_else(bad)?.frame_scripts.push(as3c::FrameScript {
                    frame_index,
                    unit_id: unit.to_string(),
                    source,
                });
            }
            _ => return Err(bad()),
        }
    }
    Ok(())
}

/// `as3c compile`: the public `as3c::compile` API on the disk.
pub fn compile(args: &[String]) {
    let mut req = as3c::Request::default();
    let mut out_dir = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || {
            it.next().cloned().unwrap_or_else(|| {
                eprintln!("as3c: {a} needs a value");
                std::process::exit(2)
            })
        };
        match a.as_str() {
            "--help" | "-h" => {
                println!("{COMPILE_HELP}");
                return;
            }
            "--source-path" | "-sp" => req.source_paths.push(val()),
            "--global-swc" => req.global_swc = val(),
            "--library-path" => req.library_paths.push(val()),
            "--external-library-path" => req.external_library_paths.push(val()),
            "--target" => {
                req.target = match val().to_ascii_lowercase().as_str() {
                    "fp9" => as3c::Target::Fp9,
                    "fp10" => as3c::Target::Fp10,
                    "fp10.2" => as3c::Target::Fp10_2,
                    "fl4" | "fl40" => as3c::Target::SwfLite4,
                    "air2.5" => as3c::Target::Air2_5,
                    "air2.6" => as3c::Target::Air2_6,
                    t => {
                        eprintln!("as3c: unknown target {t}");
                        std::process::exit(2)
                    }
                }
            }
            "--no-strict" => req.strict = false,
            "--no-warnings" => req.warnings = false,
            "--es" => req.dialect = as3c::Dialect::Ecmascript,
            "--debug" => req.debug = true,
            "--omit-trace" => req.omit_trace = true,
            "--no-merge" => req.merge_abc = false,
            "--all-warnings" => req.disabled_warnings.clear(),
            "--no-authoring-defines" => req.config.clear(),
            "--define" => {
                let d = val();
                let parsed = d.split_once("::").and_then(|(ns, rest)| rest.split_once('=').map(|(n, v)| (ns, n, v)));
                match parsed {
                    Some((ns, name, value)) => req.config.push(as3c::ConfigConstant { namespace: ns.into(), name: name.into(), value: value.into() }),
                    None => {
                        eprintln!("as3c: bad --define {d}");
                        std::process::exit(2)
                    }
                }
            }
            "-o" => out_dir = Some(val()),
            "--timelines" => {
                if let Err(e) = read_timelines(&val(), &mut req) {
                    eprintln!("as3c: {e}");
                    std::process::exit(2)
                }
            }
            s if s.starts_with('-') => {
                eprintln!("as3c: unknown option {s}\n{COMPILE_HELP}");
                std::process::exit(2)
            }
            root => req.roots.push(root.to_string()),
        }
    }
    if req.global_swc.is_empty() {
        req.global_swc = format!("{GLOBALS}/{}/{}", req.target.folder(), req.target.global_swc_name());
    }
    let reply = as3c::compile(&req, std::sync::Arc::new(as3c::DiskFs));
    for d in &reply.diagnostics {
        let sev = if d.severity == as3c::Severity::Error { "error" } else { "warning" };
        let code = if d.code > 0 { format!(" {}", d.code) } else { String::new() };
        eprintln!("{}:{}:{}: {sev}{code}: {}", d.unit_id, d.line, d.column, d.message);
    }
    for (i, b) in reply.abc_blocks.iter().enumerate() {
        let name = if b.name.is_empty() { "\"\"" } else { &b.name };
        println!("{i:3} {name} {} ({} bytes{})", b.unit_id, b.bytes.len(), if b.from_swc { ", from SWC" } else { "" });
        if let Some(dir) = &out_dir {
            let _ = std::fs::create_dir_all(dir);
            let stem = if b.name.is_empty() { "merged".to_string() } else { b.name.replace('/', ".") };
            let path = std::path::Path::new(dir).join(format!("{i:03}_{stem}.abc"));
            if let Err(e) = std::fs::write(&path, &b.bytes) {
                eprintln!("as3c: {}: {e}", path.display());
            }
        }
    }
    std::process::exit(if reply.has_errors() { 1 } else { 0 });
}
