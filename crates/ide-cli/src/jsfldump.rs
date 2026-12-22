//! `splashcraft-cli jsfl-dump`: run a `dump.jsfl` script with SplashCraft's JSFL, the way legacy
//! 5.5 runs it, so the two JSON dumps can be compared
//! (`splashcraft-cli json-diff`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn run(inputs: &[PathBuf], out: &Path) -> Result<(), String> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kit = here.join("oracle");
    let work = out.canonicalize().or_else(|_| {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
        out.canonicalize().map_err(|e| e.to_string())
    })?;
    std::fs::create_dir_all(work.join("in")).map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    for f in inputs {
        let n = f
            .file_name()
            .ok_or("bad input")?
            .to_string_lossy()
            .into_owned();
        std::fs::copy(f, work.join("in").join(&n)).map_err(|e| format!("{}: {e}", f.display()))?;
        names.push(n);
    }
    let _ = std::fs::remove_file(work.join("progress.txt"));
    let mut script = format!(
        "var JOB = {{\n  dir: \"file://{}/\",\n  inputs: [\n",
        work.display()
    );
    for n in &names {
        script.push_str(&format!("    \"{}\",\n", n.replace('"', "\\\"")));
    }
    script.push_str("  ],\n  trace: false\n};\n");
    for part in ["common.jsfl", "dump.jsfl"] {
        script.push_str(&std::fs::read_to_string(kit.join(part)).map_err(|e| e.to_string())?);
    }
    let fonts = std::sync::Arc::new(crate::render::load_fonts(
        &crate::render::default_font_dirs(),
    ));
    let r = ide_jsfl::run_with_fonts(&script, Box::new(ide_jsfl::LocalFiles), Some(fonts));
    if let Some(e) = r.error {
        return Err(e);
    }
    print!(
        "{}",
        std::fs::read_to_string(work.join("done.txt")).unwrap_or_default()
    );
    println!();
    Ok(())
}

/// Keys left out of the comparison: who ran it (`flash`), legacy 5.5's per-open document id, shape
/// geometry (not modelled until M4), and element `depth`, which legacy 5.5 reports inconsistently
/// (2 for most single elements, reversed indices on some frames).
const IGNORED: &[&str] = &[
    "flash",
    "id",
    "depth",
    "vertexCount",
    "edgeCount",
    "contourCount",
    "edges",
    "contours",
];

fn walk(path: &str, a: &Value, b: &Value, diffs: &mut BTreeMap<String, (usize, String)>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, va) in x {
                if IGNORED.contains(&k.as_str()) {
                    continue;
                }
                match y.get(k) {
                    Some(vb) => walk(&format!("{path}.{k}"), va, vb, diffs),
                    None => note(diffs, &format!("{path}.{k}"), "only in ours".into()),
                }
            }
            for k in y.keys() {
                if !IGNORED.contains(&k.as_str()) && !x.contains_key(k) {
                    note(diffs, &format!("{path}.{k}"), "only in legacy 5.5".into());
                }
            }
        }
        // Library items are matched by name (their order is reported once).
        (Value::Array(x), Value::Array(y)) if path == ".library" => {
            let names = |v: &Vec<Value>| -> Vec<String> {
                v.iter()
                    .map(|i| i["name"].as_str().unwrap_or("").to_owned())
                    .collect()
            };
            if names(x) != names(y) {
                note(
                    diffs,
                    ".library (order)",
                    "items in a different order".into(),
                );
            }
            for va in x {
                let n = va["name"].as_str().unwrap_or("");
                match y.iter().find(|vb| vb["name"].as_str() == Some(n)) {
                    Some(vb) => walk(".library[]", va, vb, diffs),
                    None => note(diffs, ".library[]", format!("{n} only in ours")),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                note(
                    diffs,
                    &format!("{path}[]"),
                    format!("length {} vs {}", x.len(), y.len()),
                );
            }
            for (va, vb) in x.iter().zip(y) {
                walk(&format!("{path}[]"), va, vb, diffs);
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            if (x - y).abs() > 1e-9 {
                note(diffs, path, format!("{x} vs {y}"));
            }
        }
        _ if a != b => note(diffs, path, format!("{a} vs {b}")),
        _ => {}
    }
}

fn note(diffs: &mut BTreeMap<String, (usize, String)>, path: &str, example: String) {
    // Group by the property path without array positions.
    let e = diffs.entry(path.to_owned()).or_insert((0, example));
    e.0 += 1;
}

/// Compares our dump with legacy 5.5's: differing properties, with a count and an example each.
pub fn diff(ours: &Path, theirs: &Path) -> Result<usize, String> {
    let read = |p: &Path| -> Result<Value, String> {
        serde_json::from_str(
            &std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        )
        .map_err(|e| format!("{}: {e}", p.display()))
    };
    let (a, b) = (read(ours)?, read(theirs)?);
    let mut diffs = BTreeMap::new();
    walk("", &a, &b, &mut diffs);
    for (path, (n, ex)) in &diffs {
        println!("{n:>6}  {path}: {ex}");
    }
    Ok(diffs.len())
}
