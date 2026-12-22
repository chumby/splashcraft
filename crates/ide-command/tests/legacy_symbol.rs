//! Convert to Symbol and Swap Symbol against legacy 5.5. Each scenario in `data/symbols.txt` was
//! drawn by legacy 5.5 through JSFL, saved just
//! before the conversion (`pre`) and after it (`post`). We convert the `pre` document and compare
//! our files with legacy 5.5's, leaving aside selection flags and the item IDs and times.

use ide_command::symbol::{Kind, Registration, Selection};
use ide_command::{ElementPath, FramePath};
use ide_model::{Document, TimelineRef};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

fn cases() -> BTreeMap<String, (Files, Files)> {
    let data = include_str!("data/symbols.txt");
    let mut out: BTreeMap<String, (Files, Files)> = BTreeMap::new();
    for chunk in data.split("@@ ").skip(1) {
        let (head, body) = chunk.split_once('\n').unwrap();
        let mut w = head.splitn(3, ' ');
        let (name, tag, path) = (w.next().unwrap(), w.next().unwrap(), w.next().unwrap());
        let body = body.strip_suffix('\n').unwrap_or(body);
        let e = out.entry(name.to_owned()).or_default();
        let files = if tag == "pre" { &mut e.0 } else { &mut e.1 };
        files.insert(path.to_owned(), body.to_owned());
    }
    out
}

fn load(files: &Files) -> Document {
    let x = ide_xfl::XflFiles::from_files(
        files
            .iter()
            .map(|(k, v)| (k.clone(), v.as_bytes().to_vec())),
    );
    Document::load(&x).unwrap()
}

/// The parts of a file we compare: `DOMDocument.xml`'s `<symbols>` … `</timelines>`, or a
/// whole symbol file, without selection flags, item IDs and modification times.
fn norm(path: &str, text: &str) -> String {
    let t = if path == "DOMDocument.xml" {
        let a = text
            .find("<symbols>")
            .or_else(|| text.find("<timelines>"))
            .unwrap();
        let b = text.find("</timelines>").unwrap();
        &text[a..b]
    } else {
        text
    };
    let mut s = String::new();
    let mut edges: Vec<String> = Vec::new();
    for line in t.lines() {
        // Edges as a sorted set of segments, each one way round (fills swapped to match),
        // so the encoding (moves, directions, grouping) doesn't matter.
        if line.trim_start().starts_with("<Edge ") {
            edges.extend(edge_keys(line));
            continue;
        }
        if line.trim_start().starts_with("</edges>") {
            edges.sort();
            for e in edges.drain(..) {
                s.push_str(&e);
                s.push('\n');
            }
        }
        let mut l = line.to_owned();
        if l.trim_start().starts_with("<DOMLayer ") {
            l = l
                .replace(" current=\"true\"", "")
                .replace(" isSelected=\"true\"", "");
        }
        for attr in [" itemID=\"", " lastModified=\""] {
            while let Some(i) = l.find(attr) {
                let j = l[i + attr.len()..].find('"').unwrap() + i + attr.len() + 1;
                l.replace_range(i..j, "");
            }
        }
        l = l.replace(" selected=\"true\"", "");
        // Edge selection flags (`S1` … `S7`).
        let mut m = String::new();
        let mut it = l.chars().peekable();
        while let Some(c) = it.next() {
            if c == 'S' && it.peek().is_some_and(char::is_ascii_digit) {
                it.next();
                continue;
            }
            m.push(c);
        }
        s.push_str(&m);
        s.push('\n');
    }
    s
}

fn attr<'a>(line: &'a str, name: &str) -> &'a str {
    let key = format!(" {name}=\"");
    line.find(&key).map_or("0", |i| {
        let rest = &line[i + key.len()..];
        &rest[..rest.find('"').unwrap()]
    })
}

fn edge_keys(line: &str) -> Vec<String> {
    let (f0, f1, st) = (
        attr(line, "fillStyle0"),
        attr(line, "fillStyle1"),
        attr(line, "strokeStyle"),
    );
    let Ok(cmds) = ide_xfl::edges::parse(attr(line, "edges")) else {
        return vec![line.trim().to_owned()];
    };
    ide_xfl::edges::segments(&cmds)
        .map(|g| {
            let p = |q: ide_xfl::edges::Point| (q.x.0, q.y.0);
            let (a, c, b) = (p(g.from), g.ctrl.map(p), p(g.to));
            let (a, b, l, r) = if b < a {
                (b, a, f1, f0)
            } else {
                (a, b, f0, f1)
            };
            format!("edge {l} {r} {st}: {a:?} {c:?} {b:?}")
        })
        .collect()
}

fn frame(layer: usize) -> FramePath {
    FramePath {
        timeline: TimelineRef::Scene(0),
        layer,
        keyframe: 0,
        group: Vec::new(),
    }
}

/// Everything on every layer's first keyframe (Select All).
fn all(doc: &Document) -> Selection {
    let tl = doc.timeline(&TimelineRef::Scene(0)).unwrap();
    let mut sel = Selection::default();
    for (i, l) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
        let n = l
            .frames
            .iter()
            .flat_map(|f| f.iter())
            .next()
            .and_then(|f| f.elements.as_ref())
            .map_or(0, |e| e.items.len());
        if n > 0 {
            sel.elements.push((frame(i), (0..n).collect()));
        }
    }
    sel
}

#[test]
fn convert_to_symbol_as_legacy() {
    let cases = cases();
    assert_eq!(cases.len(), 22);
    let mut bad = Vec::new();
    for (name, (pre, post)) in &cases {
        let doc = load(pre);
        let mut ours = doc.clone();
        let cmd = if name == "sym_swap" {
            let p = ElementPath {
                timeline: TimelineRef::Scene(0),
                layer: 0,
                keyframe: 0,
                element: vec![0],
            };
            ide_command::symbol::swap(&doc, &[p], "B").unwrap()
        } else {
            let (sym, kind, reg) = match name.as_str() {
                "sym_rect_c" | "sym_mixed" | "sym_rotated" | "sym2_frac" => {
                    ("Symbol 1", Kind::MovieClip, "center")
                }
                "sym_rect_br" | "sym2_quad" => ("Symbol 1", Kind::MovieClip, "bottom right"),
                "sym_graphic" => ("Gfx", Kind::Graphic, "center"),
                "sym_button" => ("Btn", Kind::Button, "center"),
                "sym_nested" => ("Outer", Kind::Graphic, "center"),
                "sym_two" => ("Symbol 2", Kind::MovieClip, "center"),
                _ => ("Symbol 1", Kind::MovieClip, "top left"),
            };
            let sel = match name.as_str() {
                "sym_order" | "sym_two" => Selection {
                    elements: vec![(frame(0), vec![1])],
                    parts: Vec::new(),
                },
                "sym_part" => {
                    let map = ide_command::merge_map(&doc, &frame(0)).unwrap();
                    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
                    let part = ide_geom::select::pick(&map, (60.0 * k, 30.0 * k), k).unwrap();
                    Selection {
                        elements: vec![],
                        parts: vec![(frame(0), part)],
                    }
                }
                _ => all(&doc),
            };
            let reg = Registration::parse(reg).unwrap();
            ide_command::symbol::convert(&doc, &sel, sym, kind, reg, 1_794_250_000)
                .unwrap()
                .0
        };
        ide_command::apply(&mut ours, &cmd).unwrap();
        let saved = ours.save();
        let mut diffs = Vec::new();
        for (path, want) in post {
            let got = saved
                .get(path)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            let (g, w) = (norm(path, &got), norm(path, want));
            if g != w {
                let first = g
                    .lines()
                    .zip(w.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or(g.lines().count().min(w.lines().count()));
                let at = |s: &str| {
                    s.lines()
                        .skip(first.saturating_sub(1))
                        .take(4)
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                diffs.push(format!(
                    "  {path} line {first}:\n   ours:\n{}\n   legacy:
{}",
                    at(&g),
                    at(&w)
                ));
            }
        }
        for path in saved.files.keys().filter(|p| p.starts_with("LIBRARY/")) {
            if !post.contains_key(path) {
                diffs.push(format!("  extra {path}"));
            }
        }
        if !diffs.is_empty() {
            bad.push(format!("{name}:\n{}", diffs.join("\n")));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} differ:\n{}",
        bad.len(),
        cases.len(),
        bad.join("\n")
    );
}
