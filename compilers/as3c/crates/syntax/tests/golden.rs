//! Golden tests: syntax errors and tree dumps must equal ASC's, as recorded from a Java harness
//! around ASC (not in this repository).

use std::path::{Path, PathBuf};

use as3c_syntax::{IncludeResolver, ParseOptions, SharedState, dump};

struct DiskIncludes;

impl IncludeResolver for DiskIncludes {
    fn resolve(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        let parent = Path::new(from).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let joined = parent.join(filespec);
        let mut out = PathBuf::new();
        for c in joined.components() {
            match c {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    out.pop();
                }
                other => out.push(other.as_os_str()),
            }
        }
        let fixed = out.to_string_lossy().into_owned();
        std::fs::read(&fixed).map(|b| (fixed.clone(), b)).map_err(|_| fixed)
    }
}

fn actual(path: &Path, dir: &str) -> String {
    let bytes = std::fs::read(path).unwrap();
    let origin = path.to_string_lossy().into_owned();
    let defines = std::fs::read_to_string(path.with_extension("defines")).unwrap_or_default();
    let vars: Vec<(String, String, String)> = defines
        .trim()
        .split(';')
        .filter_map(|d| {
            let (ns, rest) = d.split_once("::")?;
            let (name, value) = rest.split_once('=')?;
            Some((ns.to_string(), name.to_string(), value.to_string()))
        })
        .collect();
    let opts = ParseOptions {
        as3_dialect: true,
        vectors: true,
        save_comments: true,
        include_resolver: Some(&DiskIncludes),
        config_code: as3c_syntax::config_code(&vars),
        ..Default::default()
    };
    let mut shared = SharedState::default();
    let parsed = as3c_syntax::parse(&bytes, &origin, &opts, &mut shared);
    let mut out = String::new();
    for e in &parsed.errors {
        if e.code == as3c_syntax::errors::kError_InternalError && parsed.program.is_none() {
            continue;
        }
        out.push_str(&format!("E\t{}\t{}\t{}\t{}\n", e.line, e.column, e.code, e.message.replace('\n', " ")));
    }
    match parsed.program {
        Some(p) => out.push_str(&format!("T\t{}\n", dump::dump(&parsed.ast, p))),
        None => out.push_str("X\n"),
    }
    out.replace(dir, "<dir>")
}

#[test]
fn golden_files_match_asc() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let dir = std::fs::canonicalize(&dir).unwrap();
    let dir_s = dir.to_string_lossy().into_owned();
    let mut failures = Vec::new();
    let mut n = 0;
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.extension().and_then(|e| e.to_str()) != Some("as") {
            continue;
        }
        n += 1;
        let expected = std::fs::read_to_string(path.with_extension("expected")).unwrap();
        let got = actual(&path, &dir_s);
        if got != expected {
            failures.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    assert!(n > 50, "golden files missing");
    assert!(failures.is_empty(), "{} of {n} golden files differ: {failures:?}", failures.len());
}
