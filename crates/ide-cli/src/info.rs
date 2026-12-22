//! `splashcraft-cli info`: corpus inventory (PLAN M0).

use crate::corpus::{self, Doc};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Default)]
pub struct Record {
    pub path: String,
    pub root: String,
    pub bytes: u64,
    /// `zip`, `ole`, `xfl-folder`, `other`.
    pub container: &'static str,
    pub authoring: Option<String>,
    /// Where `authoring` came from: `creator-info`, `version-info`, `saved-by`, `config-path`.
    pub authoring_source: Option<&'static str>,
    pub swf_version: Option<u8>,
    pub as_version: Option<u8>,
    /// Script blocks in the document (XFL only: `<Actionscript>` elements).
    pub scripts: Option<usize>,
    pub sibling_swf: Option<String>,
    /// `FWS`/`CWS`/`ZWS` and version of the sibling SWF.
    pub sibling_swf_header: Option<(String, u8)>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

pub fn run(roots: &[PathBuf], jsonl: Option<&Path>, list: bool) -> Result<(), String> {
    let docs = corpus::find_docs(roots);
    eprintln!(
        "scanning {} documents under {} roots",
        docs.len(),
        roots.len()
    );
    let records = scan_all(&docs, roots);
    if let Some(p) = jsonl {
        let mut f = std::io::BufWriter::new(
            std::fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()))?,
        );
        for r in &records {
            serde_json::to_writer(&mut f, r).map_err(|e| e.to_string())?;
            writeln!(f).map_err(|e| e.to_string())?;
        }
    }
    if list {
        for r in &records {
            println!(
                "{:<10} {:<14} swf{:<3} as{:<2} {}{}",
                r.container,
                r.authoring.as_deref().unwrap_or("?"),
                r.swf_version.map_or("?".into(), |v| v.to_string()),
                r.as_version.map_or("?".into(), |v| v.to_string()),
                r.path,
                r.error
                    .as_ref()
                    .map_or(String::new(), |e| format!("  ERROR {e}"))
            );
        }
    }
    summary(&records);
    Ok(())
}

fn scan_all(docs: &[Doc], roots: &[PathBuf]) -> Vec<Record> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = docs.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = docs
            .chunks(chunk)
            .map(|c| s.spawn(move || c.iter().map(|d| scan(d, roots)).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    })
}

fn root_of(p: &Path, roots: &[PathBuf]) -> String {
    roots
        .iter()
        .find(|r| p.starts_with(r))
        .and_then(|r| r.file_name())
        .map_or_else(|| "?".into(), |n| n.to_string_lossy().into_owned())
}

pub fn scan(doc: &Doc, roots: &[PathBuf]) -> Record {
    let path = doc.path();
    let mut r = Record {
        path: path.display().to_string(),
        root: root_of(path, roots),
        ..Default::default()
    };
    if let Some(swf) = corpus::sibling_swf(doc) {
        r.sibling_swf_header = corpus::swf_header(&swf);
        r.sibling_swf = Some(swf.display().to_string());
    }
    match doc {
        Doc::Folder(dir) => {
            r.container = "xfl-folder";
            match corpus::read_xfl_folder(dir) {
                Ok(x) => {
                    r.bytes = x.files.values().map(|v| v.len() as u64).sum();
                    xfl_info(&x, &mut r);
                }
                Err(e) => r.error = Some(e.to_string()),
            }
        }
        Doc::File(p) => {
            let bytes = match std::fs::read(p) {
                Ok(b) => b,
                Err(e) => {
                    r.container = "other";
                    r.error = Some(e.to_string());
                    return r;
                }
            };
            r.bytes = bytes.len() as u64;
            if ide_xfl::is_zip(&bytes) {
                r.container = "zip";
                match ide_xfl::XflFiles::from_zip(&bytes) {
                    Ok(x) => {
                        r.warnings.extend(x.warnings.iter().cloned());
                        xfl_info(&x, &mut r);
                    }
                    Err(e) => r.error = Some(e.to_string()),
                }
            } else if ide_flabin::is_ole(&bytes) {
                r.container = "ole";
                match ide_flabin::inventory(&bytes) {
                    Ok(inv) => {
                        r.warnings.extend(inv.warnings.iter().cloned());
                        r.authoring = inv.authoring.clone();
                        r.authoring_source = inv.authoring_source;
                        r.swf_version = inv.swf_version();
                        r.as_version = inv.as_version();
                    }
                    Err(e) => r.error = Some(e.to_string()),
                }
            } else {
                r.container = "other";
                r.error = Some(format!(
                    "unknown signature {:02x?}",
                    &bytes[..bytes.len().min(4)]
                ));
            }
        }
    }
    r
}

/// Product name from `creatorInfo` (its version token, named `legacy 5.5` etc.) or, failing that,
/// from `versionInfo` (the "Saved by … 11.5 build 325" marker).
pub fn xfl_authoring(doc: &ide_xfl::Element) -> Option<(String, &'static str)> {
    if let Some(ci) = doc.attr("creatorInfo")
        && let Some(tok) = ci
            .split_whitespace()
            .find(|w| w.starts_with("CS") && w.len() > 2)
    {
        // Named by version, as the version-info names are.
        let name = match tok {
            "CS3" | "CS4" | "CS5" | "CS5.5" => format!("legacy {}", &tok[2..]),
            t => t.to_owned(),
        };
        return Some((name, "creator-info"));
    }
    let vi = doc.attr("versionInfo")?;
    let v = vi
        .split_whitespace()
        .find(|w| w.contains('.') && w.chars().all(|c| c.is_ascii_digit() || c == '.'))?;
    let name = match v {
        "11.5" => "legacy 5.5".to_owned(),
        v => ide_flabin::authoring_name(v)?,
    };
    // Later versions write a `creatorInfo` without a version.
    Some((name, "version-info"))
}

/// The current profile's SWF publish properties (`PublishFlashProperties`).
pub fn publish_swf_properties(x: &ide_xfl::XflFiles) -> Option<ide_xfl::Element> {
    let ps = x.xml("PublishSettings.xml").ok()?;
    let mut found = None;
    ps.walk(&mut |e| {
        if e.name == "flash_profile"
            && (found.is_none() || e.attr("current") == Some("true"))
            && let Some(f) = e.child("PublishFlashProperties")
        {
            found = Some(f.clone());
        }
    });
    found
}

fn xfl_info(x: &ide_xfl::XflFiles, r: &mut Record) {
    let doc = match x.document() {
        Ok(d) => d,
        Err(e) => {
            r.error = Some(e.to_string());
            return;
        }
    };
    if let Some((a, src)) = xfl_authoring(&doc) {
        r.authoring = Some(a);
        r.authoring_source = Some(src);
    }
    if let Some(fp) = publish_swf_properties(x) {
        r.swf_version = fp
            .child("Version")
            .and_then(|e| e.text().trim().parse().ok());
        r.as_version = fp
            .child("ActionScriptVersion")
            .and_then(|e| e.text().trim().parse().ok());
    }
    let mut n = 0;
    let mut count = |e: &ide_xfl::Element| n += usize::from(e.name == "Actionscript");
    doc.walk(&mut count);
    for p in x.library_paths().map(str::to_owned).collect::<Vec<_>>() {
        match x.xml(&p) {
            Ok(e) => e.walk(&mut count),
            Err(e) => r.warnings.push(e.to_string()),
        }
    }
    r.scripts = Some(n);
}

fn summary(records: &[Record]) {
    let mut by: BTreeMap<(String, &str, String), (usize, usize)> = BTreeMap::new();
    let mut as_hist: BTreeMap<(&str, String), usize> = BTreeMap::new();
    let mut swf_hist: BTreeMap<(&str, String), usize> = BTreeMap::new();
    let mut errors = 0;
    for r in records {
        let a = r.authoring.clone().unwrap_or_else(|| "?".into());
        let e = by.entry((r.root.clone(), r.container, a)).or_default();
        e.0 += 1;
        e.1 += usize::from(r.sibling_swf.is_some());
        *as_hist
            .entry((
                r.container,
                r.as_version.map_or("?".into(), |v| format!("AS{v}")),
            ))
            .or_default() += 1;
        *swf_hist
            .entry((
                r.container,
                r.swf_version.map_or("?".into(), |v| format!("SWF{v}")),
            ))
            .or_default() += 1;
        errors += usize::from(r.error.is_some());
    }
    println!(
        "{:<22} {:<10} {:<16} {:>6} {:>10}",
        "root", "container", "authoring", "files", "with SWF"
    );
    for ((root, c, a), (n, s)) in &by {
        println!("{root:<22} {c:<10} {a:<16} {n:>6} {s:>10}");
    }
    let total_swf = records.iter().filter(|r| r.sibling_swf.is_some()).count();
    println!("{:<50} {:>6} {:>10}", "total", records.len(), total_swf);
    println!();
    println!("ActionScript version by container:");
    for ((c, v), n) in &as_hist {
        println!("  {c:<10} {v:<4} {n:>6}");
    }
    println!("Target SWF version by container:");
    for ((c, v), n) in &swf_hist {
        println!("  {c:<10} {v:<6} {n:>6}");
    }
    println!("errors: {errors}");
}
