//! Distribute to Layers against legacy 5.5. Each scenario in `data/layers.txt` was drawn by legacy
//! 5.5 through JSFL, saved just before the operation (`pre`) and after it (`post`). We
//! distribute `pre` and compare the
//! timeline's XML, elements' selection flags and edge encoding aside.

use ide_command::FramePath;
use ide_model::{Document, TimelineRef};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

fn cases() -> BTreeMap<String, (Files, Files)> {
    let data = include_str!("data/layers.txt");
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

#[test]
fn distribute_to_layers_as_legacy() {
    let cases = cases();
    assert_eq!(cases.len(), 7);
    let mut bad = Vec::new();
    for (name, (pre, post)) in &cases {
        let doc = load(pre);
        let tl = doc.timeline(&TimelineRef::Scene(0)).unwrap();
        let sel: Vec<(FramePath, Vec<usize>)> = if name == "dl_some" {
            vec![(frame(0), vec![0, 2])]
        } else {
            tl.layers
                .iter()
                .flat_map(|l| l.iter())
                .enumerate()
                .map(|(i, l)| {
                    let n = l
                        .frames
                        .iter()
                        .flat_map(|f| f.iter())
                        .next()
                        .and_then(|f| f.elements.as_ref())
                        .map_or(0, |e| e.items.len());
                    (frame(i), (0..n).collect())
                })
                .collect()
        };
        let (cmd, _, _) = ide_command::layers::distribute(&doc, &sel).unwrap();
        let mut ours = doc.clone();
        ide_command::apply(&mut ours, &cmd).unwrap();
        let saved = ours.save();
        let got = String::from_utf8_lossy(saved.get("DOMDocument.xml").unwrap()).into_owned();
        let (g, w) = (
            norm("DOMDocument.xml", &got),
            norm("DOMDocument.xml", &post["DOMDocument.xml"]),
        );
        if g != w {
            let first = g
                .lines()
                .zip(w.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(0);
            let at = |s: &str| {
                s.lines()
                    .skip(first.saturating_sub(1))
                    .take(4)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            bad.push(format!(
                "{name} line {first}:\n ours:\n{}\n legacy:
{}",
                at(&g),
                at(&w)
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of 7 differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
