//! `as3c` command line. Status: early; options are added as milestones land.

#![allow(clippy::disallowed_macros, clippy::disallowed_methods)]

use std::io::{BufRead, Write};
use std::path::Path;

mod abc_cmds;
mod batch_cmds;
mod decompile_cmds;
mod sema_cmds;

use as3c_syntax::{IncludeResolver, ParseOptions, SharedState};

fn usage() -> ! {
    eprintln!("usage: as3c check <file.as>...");
    eprintln!("       as3c parse-legacy < file-list     (syntax errors, comparison-harness format)");
    eprintln!("       as3c dump-abc [--printer|--decoder] <file.abc|file.swf|file.swc>");
    eprintln!("       as3c abc-legacy < file-list       (ABC decode dump, comparison-harness format)");
    eprintln!("       as3c printer-legacy < file-list   (printer output per ABC block, comparison-harness format)");
    eprintln!("       as3c abc-roundtrip < file-list    (read+write every ABC block, report differences)");
    eprintln!("       as3c merge-legacy < merge-list    (legacy 5.5's OPTIMIZE merge, comparison-harness format)");
    eprintln!("       as3c compile [options] ROOT_CLASS...   (see `as3c compile --help`)");
    eprintln!("       as3c batch -Dsp=DIR [-Dpg=SWC] [-Dflags=...] ROOT_CLASS...   (comparison-harness output format)");
    std::process::exit(2);
}

/// Resolves includes on disk the way ASC does: relative to the including file's directory,
/// then canonicalized.
struct DiskIncludes;

impl IncludeResolver for DiskIncludes {
    fn resolve(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        let spec = Path::new(filespec);
        let joined = if spec.is_absolute() {
            spec.to_path_buf()
        } else {
            let parent = Path::new(from).parent().map(|p| p.to_path_buf()).unwrap_or_default();
            let parent = std::path::absolute(&parent).unwrap_or(parent);
            parent.join(spec)
        };
        // Java's getCanonicalPath folds `.` and `..` even when the file does not exist.
        let fixed = std::fs::canonicalize(&joined).unwrap_or_else(|_| lexical_normalize(&joined)).to_string_lossy().into_owned();
        match std::fs::read(&fixed) {
            Ok(b) => Ok((fixed, b)),
            Err(_) => Err(fixed),
        }
    }
}

fn lexical_normalize(p: &Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `AS3C_DEFINES="NS::name=value;..."`, the Java harnesses' `-Ddefines`.
fn env_config_code() -> Option<String> {
    let defs = std::env::var("AS3C_DEFINES").ok()?;
    let vars: Vec<(String, String, String)> = defs
        .split(';')
        .filter(|d| !d.is_empty())
        .filter_map(|d| {
            let (ns, rest) = d.split_once("::")?;
            let (name, value) = rest.split_once('=')?;
            Some((ns.to_string(), name.to_string(), value.to_string()))
        })
        .collect();
    as3c_syntax::config_code(&vars)
}

fn parse_legacy() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let resolver = DiskIncludes;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let f = line.trim();
        if f.is_empty() {
            continue;
        }
        if let Ok(bytes) = std::fs::read(f) {
            let opts = ParseOptions {
                as3_dialect: true,
                vectors: true,
                save_comments: true,
                include_resolver: Some(&resolver),
                config_code: env_config_code(),
                ..Default::default()
            };
            let mut shared = SharedState::default();
            let parsed = as3c_syntax::parse(&bytes, f, &opts, &mut shared);
            for e in &parsed.errors {
                if e.code == as3c_syntax::errors::kError_InternalError && parsed.program.is_none() {
                    continue;
                }
                let _ = writeln!(out, "E\t{}\t{}\t{}\t{}\t{}", f, e.line, e.column, e.code, e.message.replace('\n', " "));
            }
            if parsed.program.is_none() {
                let _ = writeln!(out, "X\t{f}\texception");
            }
        }
        let _ = writeln!(out, "D\t{f}");
    }
}

fn ast_legacy() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let resolver = DiskIncludes;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let f = line.trim();
        if f.is_empty() {
            continue;
        }
        let Ok(bytes) = std::fs::read(f) else { continue };
        let opts = ParseOptions {
            as3_dialect: true,
            vectors: true,
            save_comments: true,
            include_resolver: Some(&resolver),
            config_code: env_config_code(),
            ..Default::default()
        };
        let mut shared = SharedState::default();
        let parsed = as3c_syntax::parse(&bytes, f, &opts, &mut shared);
        match parsed.program {
            Some(p) => {
                let _ = writeln!(out, "T\t{}\t{}", f, as3c_syntax::dump::dump(&parsed.ast, p));
            }
            None => {
                let _ = writeln!(out, "X\t{f}");
            }
        }
    }
}

/// `as3c script [-builtin] [-strict] [-AS3] [-d] [-config NS::NAME=VALUE]... [-out FILE.abc] FILE.as...`: ASC's
/// ScriptCompiler (all files into one ABC).
fn script(args: &[String]) {
    let mut opts = as3c::script::ScriptOptions::default();
    let mut out = None;
    let mut files = Vec::new();
    let mut config = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-builtin" => opts.builtin = true,
            "-strict" => opts.strict = true,
            "-AS3" => opts.as3 = true,
            "-d" => opts.debug = true,
            "-out" => {
                i += 1;
                out = args.get(i).cloned();
            }
            "-config" => {
                i += 1;
                // NS::NAME=VALUE
                if let Some((ns, rest)) = args.get(i).and_then(|a| a.split_once("::"))
                    && let Some((name, value)) = rest.split_once('=')
                {
                    config.push((ns.to_string(), name.to_string(), value.to_string()));
                }
            }
            f => {
                let path = std::fs::canonicalize(f).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| f.to_string());
                match std::fs::read(&path) {
                    Ok(text) => files.push(as3c::script::ScriptSource { path, text }),
                    Err(_) => eprintln!("Warning, unable to open file {f}"),
                }
            }
        }
        i += 1;
    }
    opts.config_code = as3c_syntax::config_code(&config);
    let r = as3c::script::compile(&opts, &DiskIncludes, &files);
    for (file, line, mn) in &r.unresolved {
        eprintln!("{mn} on line {line} of file {file} not resolved");
    }
    for d in &r.diags {
        eprintln!("{}:{}:{}: {} {}: {}", d.origin, d.line, d.col, if d.warning { "warning" } else { "error" }, d.code, d.message);
    }
    if r.aborted {
        eprintln!("aborted");
    }
    match (r.abc, out) {
        (Some(abc), Some(out)) => {
            if let Err(e) = std::fs::write(&out, &abc) {
                eprintln!("{out}: {e}");
                std::process::exit(1);
            }
            eprintln!("{out}: {}", abc.len());
        }
        (Some(abc), None) => eprintln!("{} bytes (no -out)", abc.len()),
        (None, _) => std::process::exit(1),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { usage() };
    match cmd.as_str() {
        "check" => {
            let mut errors = 0;
            for path in &args[1..] {
                let Ok(text) = std::fs::read_to_string(path) else {
                    eprintln!("{path}: cannot read");
                    errors += 1;
                    continue;
                };
                for d in as3c::check_syntax(path, &text) {
                    eprintln!("{}({}): col: {} {:?} {}: {}", d.unit_id, d.line, d.column, d.severity, d.code, d.message);
                    errors += 1;
                }
            }
            std::process::exit(if errors > 0 { 1 } else { 0 });
        }
        "parse-legacy" => parse_legacy(),
        "abc-legacy" => abc_cmds::abc_legacy(),
        "printer-legacy" => abc_cmds::printer_legacy(),
        "abc-roundtrip" => abc_cmds::abc_roundtrip(),
        "merge-legacy" => abc_cmds::merge_legacy(),
        "java-fmt-legacy" => abc_cmds::java_fmt_legacy(),
        "dump-abc" => abc_cmds::dump_abc(&args[1..]),
        "ast-legacy" => ast_legacy(),
        "model-legacy" => sema_cmds::model_legacy(&args[1..]),
        "batch" => batch_cmds::batch(&args[1..]),
        "sema-legacy" => sema_cmds::sema_legacy(&DiskIncludes, env_config_code()),
        "compile" => batch_cmds::compile(&args[1..]),
        "script" => script(&args[1..]),
        "api-dump" => abc_cmds::api_dump(&args[1..]),
        "decompile" => decompile_cmds::decompile(&args[1..]),
        "dump-method" => decompile_cmds::dump_method(&args[1..]),
        "decompile-check" => decompile_cmds::decompile_check(&args[1..]),
        _ => usage(),
    }
}
