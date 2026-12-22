//! `splashcraft-cli edges`: parse every `<Edge edges="…">` in the corpus with the edge-string codec
//! and check that writing it back gives legacy 5.5's spelling; likewise every `cubics="…"`,
//! checking too that each cubic record's quadratic pieces are among its shape's edges.

use crate::corpus::{self, Doc};
use ide_xfl::{cubics, edges};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn run(roots: &[PathBuf], show: usize) -> Result<(), String> {
    let mut docs = 0usize;
    let mut strings = 0usize;
    let mut segments = 0usize;
    let mut canonical = 0usize;
    let mut failed = 0usize;
    let mut other: BTreeMap<&'static str, (usize, Vec<String>)> = BTreeMap::new();
    let (mut cub_strings, mut cub_records, mut cub_same, mut cub_failed) = (0usize, 0, 0, 0);
    let (mut cub_found, mut cub_missing) = (0usize, 0usize);
    for doc in corpus::find_docs(roots) {
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(x) = x else { continue };
        docs += 1;
        for (path, bytes) in &x.files {
            if !path.ends_with(".xml") {
                continue;
            }
            let Ok(root) = ide_xfl::xml::parse(bytes) else {
                continue;
            };
            // Cubic records, per shape: spelling, and their pieces against the shape's edges.
            root.walk(&mut |shape| {
                if shape.name != "DOMShape" {
                    return;
                }
                let mut segs: Vec<edges::Segment> = Vec::new();
                let mut recs: Vec<(String, Vec<cubics::Record>)> = Vec::new();
                shape.walk(&mut |e| {
                    if e.name != "Edge" {
                        return;
                    }
                    if let Some(s) = e.attr("edges")
                        && let Ok(c) = edges::parse(s)
                    {
                        segs.extend(edges::segments(&c));
                    }
                    if let Some(s) = e.attr("cubics") {
                        cub_strings += 1;
                        let compact: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
                        match cubics::parse(s) {
                            Err(err) => {
                                cub_failed += 1;
                                let t = other.entry("cubics parse error").or_default();
                                t.0 += 1;
                                if t.1.len() < show {
                                    t.1.push(format!("{path}: {err:?}: {}", clip(s)));
                                }
                            }
                            Ok(r) => {
                                if cubics::write(&r) == compact {
                                    cub_same += 1;
                                } else {
                                    let t = other.entry("cubics spelled differently").or_default();
                                    t.0 += 1;
                                    if t.1.len() < show {
                                        t.1.push(format!(
                                            "{path}: {}",
                                            first_diff(&compact, &cubics::write(&r))
                                        ));
                                    }
                                }
                                recs.push((s.to_owned(), r));
                            }
                        }
                    }
                });
                let near = |a: edges::Point, b: (edges::Coord, edges::Coord)| {
                    (a.x.0 - b.0.0).abs() <= 256 && (a.y.0 - b.1.0).abs() <= 256
                };
                for (_, rs) in &recs {
                    for r in rs {
                        cub_records += 1;
                        let all = r.quads().iter().all(|&(a, c, b)| {
                            segs.iter().any(|g| {
                                let fwd = near(g.from, a) && near(g.to, b);
                                let back = near(g.from, b) && near(g.to, a);
                                let ctrl = match (g.ctrl, c) {
                                    (None, None) => true,
                                    (Some(p), Some(q)) => near(p, q),
                                    _ => false,
                                };
                                (fwd || back) && ctrl
                            })
                        });
                        if all {
                            cub_found += 1;
                        } else {
                            cub_missing += 1;
                        }
                    }
                }
            });
            root.walk(&mut |e| {
                if e.name != "Edge" {
                    return;
                }
                let Some(s) = e.attr("edges") else { return };
                strings += 1;
                let mut note = |kind: &'static str, msg: String| {
                    let t = other.entry(kind).or_default();
                    t.0 += 1;
                    if t.1.len() < show {
                        t.1.push(format!("{} {path}: {msg}", doc.path().display()));
                    }
                };
                match edges::parse(s) {
                    Err(err) => {
                        failed += 1;
                        note("parse error", format!("{err}: {}", clip(s)));
                    }
                    Ok(cmds) => {
                        segments += edges::segments(&cmds).count();
                        // Legacy 5.5 wraps long strings with newlines; compare without them.
                        let compact = &normalize(s);
                        let out = edges::write(&cmds);
                        if out == *compact {
                            canonical += 1;
                        } else {
                            note(classify(compact, &out), first_diff(compact, &out));
                        }
                    }
                }
            });
        }
    }
    println!(
        "{docs} documents, {strings} edge strings, {segments} segments; \
         {failed} failed to parse; {canonical} rewrite to the same spelling"
    );
    println!(
        "{cub_strings} cubics strings, {cub_records} records; {cub_failed} failed to parse; \
         {cub_same} rewrite to the same spelling; {cub_found} records' pieces all found among \
         their shape's edges, {cub_missing} not"
    );
    for (kind, (n, samples)) in &other {
        println!("  {n:>7} {kind}");
        for s in samples {
            println!("          {s}");
        }
    }
    if failed > 0 {
        return Err(format!("{failed} edge strings failed to parse"));
    }
    Ok(())
}

fn classify(src: &str, _out: &str) -> &'static str {
    if src.contains('/') || src.contains(']') {
        "uses / or ] (written as | and [)"
    } else {
        "different number spelling"
    }
}

/// Collapses whitespace runs to one space and drops spaces next to command letters.
fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.trim().chars() {
        if c.is_ascii_whitespace() {
            space = true;
            continue;
        }
        let cmd = matches!(c, '!' | '|' | '/' | '[' | ']' | 'S');
        let prev_cmd = out.ends_with(['!', '|', '/', '[', ']']);
        if space && !cmd && !prev_cmd && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    out
}

fn clip(s: &str) -> String {
    s.chars().take(120).collect()
}

fn first_diff(a: &str, b: &str) -> String {
    let i = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let lo = a[..i].rfind(['!', '|', '/', '[', ']']).unwrap_or(0);
    let piece = |s: &str| {
        s.get(lo..)
            .unwrap_or("")
            .chars()
            .take(40)
            .collect::<String>()
    };
    format!("source {} | ours {}", piece(a), piece(b))
}
