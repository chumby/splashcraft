//! Semantic-analysis dumps, compared with ASC's.

use as3c::sema::{Sema, SemaOptions};
use as3c_syntax::ast::Kind;

/// Same output as the Java harness's model dump: import every .abc in DIR (sorted) and
/// dump the object model.
pub fn model_legacy(args: &[String]) {
    let Some(dir) = args.first() else {
        eprintln!("usage: as3c model-legacy DIR");
        std::process::exit(2);
    };
    let strict = std::env::var("AS3C_STRICT").map(|v| v != "false").unwrap_or(true);
    let mut names: Vec<String> =
        std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    names.sort();
    let mut sema = Sema::default();
    let global = sema.start(&SemaOptions { strict, dialect: 10 }, "x");
    let mut programs = Vec::new();
    let mut out = String::new();
    for n in names.iter().filter(|n| n.ends_with(".abc")) {
        let path = format!("{dir}/{n}");
        let data = std::fs::read(&path).unwrap_or_default();
        let p = match as3c_abc::read(&data) {
            Ok(abc) => sema.import_abc(&abc, &path),
            Err(_) => None,
        };
        if p.is_none() {
            out.push_str(&format!("NULL {n}\n"));
        }
        programs.push(p);
    }
    sema.cx.dump_obj(&mut out, "global", Some(global));
    let gp = sema.cx.global_prototype;
    sema.cx.dump_obj(&mut out, "globalPrototype", gp);
    let mut pi = 0;
    for p in programs.into_iter().flatten() {
        let Kind::Program { statements, .. } = *sema.ast.kind(p) else {
            continue;
        };
        let bp = sema.ast.list_items(statements)[0];
        let pd = sema.nodes.program(bp).clone();
        sema.cx.dump_obj(&mut out, &format!("frame{pi}"), pd.frame);
        let Kind::BinaryProgram { statements: bs } = *sema.ast.kind(bp) else {
            continue;
        };
        out.push_str(&format!("STMTS {}\n", sema.ast.list_items(bs).len()));
        for c in pd.clsdefs {
            sema.cx.dump_class(&mut out, &sema.ast, &sema.nodes, c);
        }
        out.push_str(&format!("UNRESOLVED {}\n", pd.ce_unresolved.len()));
        pi += 1;
    }
    print!("{out}");
}

/// Same output as the Java harness's semantic dump (with `-Dstop=` as `AS3C_STOP`).
/// Imports are the .abc files in `AS3C_IMPORTS` (a directory), sorted.
pub fn sema_legacy(resolver: &dyn as3c_syntax::IncludeResolver, config_code: Option<String>) {
    use as3c::sema::compile::{Stop, UnitInput, compile_unit};
    use std::io::{BufRead, Write};
    let strict = std::env::var("AS3C_STRICT").map(|v| v != "false").unwrap_or(true);
    let stop = match std::env::var("AS3C_STOP").unwrap_or_default().as_str() {
        "config" => Stop::Config,
        "flow" => Stop::Flow,
        "const" => Stop::Const,
        _ => Stop::All,
    };
    let mut imports = Vec::new();
    if let Ok(dir) = std::env::var("AS3C_IMPORTS") {
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        for n in names.into_iter().filter(|n| n.ends_with(".abc")) {
            let path = format!("{dir}/{n}");
            let abc = std::fs::read(&path).ok().and_then(|d| as3c_abc::read(&d).ok());
            imports.push((path, abc));
        }
    }
    let opts = SemaOptions { strict, dialect: 10 };
    let warnings = std::env::var("AS3C_WARNINGS").map(|v| v == "true").unwrap_or(false);
    let want_abc = std::env::var("AS3C_ABC").map(|v| v == "true").unwrap_or(false);
    let debug = std::env::var("AS3C_DEBUG").map(|v| v == "true").unwrap_or(false);
    let omit_trace = std::env::var("AS3C_OMIT_TRACE").map(|v| v == "true").unwrap_or(false);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let f = line.trim();
        if f.is_empty() {
            continue;
        }
        let Ok(bytes) = std::fs::read(f) else {
            let _ = writeln!(out, "X\t{f}\tjava.io.FileNotFoundException");
            let _ = writeln!(out, "D\t{f}");
            continue;
        };
        let input = UnitInput {
            path: f,
            source: &bytes,
            imports: &imports,
            config_code: config_code.clone(),
            include_resolver: Some(resolver),
            stop,
            warnings,
            disabled_warnings: &[],
            debug,
            omit_trace,
        };
        let r = compile_unit(&input, &opts);
        for d in &r.diags {
            let k = if d.warning { "W" } else { "E" };
            let _ = writeln!(out, "{}\t{}\t{}\t{}\t{}\t{}", k, d.origin, d.line, d.col, d.code, d.message.replace('\n', " "));
        }
        if r.aborted {
            let _ = writeln!(out, "X\t{f}\texception");
        } else if want_abc && let Some(abc) = &r.abc {
            let _ = writeln!(out, "A\t{f}\t{}", base64(abc));
        }
        let _ = writeln!(out, "D\t{f}");
        let _ = out.flush();
    }
}

/// Standard base64 with padding (legacy 5.5 prints Java's `Base64.getEncoder()` output).
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let v = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(v >> 18) as usize & 63] as char);
        out.push(T[(v >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(v >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[v as usize & 63] as char } else { '=' });
    }
    out
}
