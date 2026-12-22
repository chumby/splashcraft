//! `splashcraft-cli roundtrip`: load and save every XFL-format document and compare (PLAN §13, M1).

use crate::corpus::{self, Doc};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Default)]
struct Tally {
    files: usize,
    identical: usize,
    failed: usize,
    samples: Vec<String>,
}

pub fn run(
    roots: &[PathBuf],
    show: usize,
    filter: Option<&str>,
    level: &str,
) -> Result<(), String> {
    if level == "model" {
        return run_model(roots, show);
    }
    let docs = corpus::find_docs(roots);
    let mut by_kind: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_creator: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut ndocs = 0;
    for doc in &docs {
        let x = match doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(x) = x else { continue };
        ndocs += 1;
        let creator = x
            .document()
            .ok()
            .and_then(|d| crate::info::xfl_authoring(&d))
            .map_or_else(|| "?".into(), |(a, _)| a);
        let mut doc_ok = true;
        for (path, bytes) in &x.files {
            if !path.ends_with(".xml") {
                continue;
            }
            let kind = kind_of(path);
            if matches!(kind, "metadata" | "MobileSettings") {
                // Not modelled: carried as raw bytes.
                continue;
            }
            if filter.is_some_and(|f| f != kind) {
                continue;
            }
            let t = by_kind.entry(kind.to_owned()).or_default();
            t.files += 1;
            if bytes.is_empty() {
                // Kept as raw bytes (MobileSettings.xml is often empty).
                t.identical += 1;
                continue;
            }
            match ide_xfl::xml::parse_document(bytes) {
                Err(e) => {
                    t.failed += 1;
                    doc_ok = false;
                    if t.samples.len() < show {
                        t.samples
                            .push(format!("{} {path}: parse error {e}", doc.path().display()));
                    }
                }
                Ok(d) => {
                    let out = d.to_bytes();
                    if out == **bytes {
                        t.identical += 1;
                    } else {
                        doc_ok = false;
                        if t.samples.len() < show {
                            t.samples.push(format!(
                                "{} {path} [{}]: {}",
                                doc.path().display(),
                                creator,
                                first_diff(bytes, &out)
                            ));
                        }
                    }
                }
            }
        }
        let c = by_creator.entry(creator).or_default();
        c.0 += 1;
        c.1 += usize::from(doc_ok);
    }
    println!("XML byte round-trip over {ndocs} documents");
    println!(
        "{:<22} {:>7} {:>10} {:>7}",
        "file kind", "files", "identical", "failed"
    );
    for (k, t) in &by_kind {
        println!("{k:<22} {:>7} {:>10} {:>7}", t.files, t.identical, t.failed);
    }
    println!("\ndocuments with every XML file identical, by authoring version:");
    for (c, (n, ok)) in &by_creator {
        println!("  {c:<16} {ok:>5} / {n}");
    }
    for (k, t) in &by_kind {
        for s in &t.samples {
            println!("\n[{k}] {s}");
        }
    }
    Ok(())
}

fn kind_of(path: &str) -> &'static str {
    match path {
        "DOMDocument.xml" => "DOMDocument",
        "PublishSettings.xml" => "PublishSettings",
        "MobileSettings.xml" => "MobileSettings",
        "META-INF/metadata.xml" => "metadata",
        p if p.starts_with("LIBRARY/") => "LIBRARY",
        p if p.starts_with("bin/") => "bin",
        _ => "other",
    }
}

fn first_diff(a: &[u8], b: &[u8]) -> String {
    let i = a
        .iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    let ctx = |s: &[u8]| {
        let lo = i.saturating_sub(40);
        let hi = (i + 40).min(s.len());
        format!("{:?}", String::from_utf8_lossy(&s[lo..hi]))
    };
    format!(
        "at byte {i} (len {} vs {}):\n   orig {}\n   ours {}",
        a.len(),
        b.len(),
        ctx(a),
        ctx(b)
    )
}

/// Load every document into the typed model, save it, and compare each file.
fn run_model(roots: &[PathBuf], show: usize) -> Result<(), String> {
    let docs = corpus::find_docs(roots);
    let mut n = 0;
    let mut load_failed = Vec::new();
    let mut identical = 0;
    let mut semantic = 0;
    let mut kinds: BTreeMap<&'static str, (usize, usize, usize)> = BTreeMap::new();
    let mut samples: Vec<String> = Vec::new();
    let mut zip_ok = 0;
    let mut zip_bad: Vec<String> = Vec::new();
    ide_model::xmlmap::coverage::start();
    for doc in &docs {
        let x = match doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(x) = x else { continue };
        n += 1;
        let model = match ide_model::Document::load(&x) {
            Ok(m) => m,
            Err(e) => {
                load_failed.push(format!("{}: {e}", doc.path().display()));
                continue;
            }
        };
        let out = model.save();
        // The package too: zip, unzip, and expect the same files.
        let rezipped = ide_xfl::XflFiles::from_zip(&out.to_zip(ide_xfl::zip::DosTime::default()));
        match rezipped {
            Ok(z) if z.files == out.files => zip_ok += 1,
            Ok(_) => zip_bad.push(format!(
                "{}: files differ after zip/unzip",
                doc.path().display()
            )),
            Err(e) => zip_bad.push(format!("{}: {e}", doc.path().display())),
        }
        let mut doc_identical = true;
        let mut doc_semantic = true;
        for (path, orig) in &x.files {
            let kind = kind_of(path);
            let k = kinds.entry(kind).or_default();
            k.0 += 1;
            let ours = out.get(path);
            if ours == Some(orig.as_slice()) {
                k.1 += 1;
                k.2 += 1;
                continue;
            }
            doc_identical = false;
            let same_tree = match (ours, ide_xfl::xml::parse(orig)) {
                (Some(o), Ok(a)) => ide_xfl::xml::parse(o).is_ok_and(|b| a == b),
                _ => false,
            };
            if same_tree {
                k.2 += 1;
            } else {
                doc_semantic = false;
            }
            if samples.len() < show {
                let what = match ours {
                    None => "missing from the saved package".to_owned(),
                    Some(o) => first_diff(orig, o),
                };
                samples.push(format!(
                    "{} {path} ({}): {what}",
                    doc.path().display(),
                    if same_tree {
                        "same tree"
                    } else {
                        "TREE DIFFERS"
                    }
                ));
            }
        }
        if out.files.len() != x.files.len() {
            doc_identical = false;
            doc_semantic = false;
            if samples.len() < show {
                samples.push(format!(
                    "{}: {} files saved, {} in the source",
                    doc.path().display(),
                    out.files.len(),
                    x.files.len()
                ));
            }
        }
        identical += usize::from(doc_identical);
        semantic += usize::from(doc_semantic);
    }
    println!(
        "model round-trip over {n} documents: {identical} byte-identical, {semantic} semantically identical, {} failed to load",
        load_failed.len()
    );
    println!(
        "package: {zip_ok} saved as .fla and read back unchanged{}",
        if zip_bad.is_empty() {
            String::new()
        } else {
            format!(
                "; {} failed: {:?}",
                zip_bad.len(),
                &zip_bad[..zip_bad.len().min(3)]
            )
        }
    );
    println!(
        "{:<22} {:>7} {:>10} {:>9}",
        "file kind", "files", "identical", "semantic"
    );
    for (k, (f, i, s)) in &kinds {
        println!("{k:<22} {f:>7} {i:>10} {s:>9}");
    }
    let cov = ide_model::xmlmap::coverage::take();
    let (mut typed, mut untyped) = (0, 0);
    for (_, t, u) in cov.elements.values() {
        typed += t;
        untyped += u;
    }
    let reads: usize = cov.elements.values().map(|e| e.0).sum();
    let extra_children: usize = cov.extra_children.values().sum();
    println!(
        "\ntyped coverage: {reads} elements read as typed nodes; {extra_children} child elements kept as XML;"
    );
    println!("attributes on typed nodes: {typed} typed, {untyped} kept as extra");
    let mut ec: Vec<_> = cov.extra_children.iter().collect();
    ec.sort_by(|a, b| b.1.cmp(a.1));
    println!(
        "most common untyped children: {}",
        ec.iter()
            .take(25)
            .map(|(k, v)| format!("{k} {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut ea: Vec<_> = cov.extra_attrs.iter().collect();
    ea.sort_by(|a, b| b.1.cmp(a.1));
    println!(
        "most common untyped attributes: {}",
        ea.iter()
            .take(25)
            .map(|(k, v)| format!("{k} {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for l in load_failed.iter().take(show) {
        println!("\nload failed: {l}");
    }
    for s in &samples {
        println!("\n{s}");
    }
    Ok(())
}
