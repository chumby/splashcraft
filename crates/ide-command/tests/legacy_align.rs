//! Align, Distribute, Space and Match Size against legacy 5.5. Each scenario in `data/align.txt`
//! was drawn by legacy 5.5 through JSFL, saved just before the operation on everything (`pre`)
//! and after it (`post`).
//! We apply the same operation to `pre` and compare every element's bounds (twips, strokes aside)
//! and matrix scale with legacy 5.5's. Legacy 5.5 floats a moved raw shape (with a matrix, on top)
//! where we move its edges; both are measured the same way.

use ide_command::ElementPath;
use ide_command::align::{Edge, Op};
use ide_model::{Document, PageElement, TimelineRef};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

fn cases() -> BTreeMap<String, (Files, Files)> {
    let mut out: BTreeMap<String, (Files, Files)> = BTreeMap::new();
    for chunk in include_str!("data/align.txt").split("@@ ").skip(1) {
        let (head, body) = chunk.split_once('\n').unwrap();
        let mut w = head.splitn(3, ' ');
        let (name, tag, path) = (w.next().unwrap(), w.next().unwrap(), w.next().unwrap());
        let e = out.entry(name.to_owned()).or_default();
        let files = if tag == "pre" { &mut e.0 } else { &mut e.1 };
        files.insert(path.to_owned(), body.trim_end().to_owned());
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

fn paths(doc: &Document) -> Vec<ElementPath> {
    let tl = doc.timeline(&TimelineRef::Scene(0)).unwrap();
    let f = tl.layers.as_ref().unwrap().iter().next().unwrap();
    let n = f.frames.as_ref().unwrap().iter().next().unwrap();
    let k = n.elements.as_ref().map_or(0, |e| e.items.len());
    (0..k)
        .map(|i| ElementPath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![i],
        })
        .collect()
}

/// Each element: kind, bounds in twips, and matrix scale terms; sorted by kind then
/// position so that a floated raw shape lines up with ours.
fn measure(doc: &Document) -> Vec<(String, [f64; 4], [f64; 4])> {
    let mut v: Vec<_> = paths(doc)
        .iter()
        .map(|p| {
            let e = ide_command::element(doc, p).unwrap();
            let kind = match e {
                PageElement::Shape(s) if s.is_drawing_object == Some(true) => "object",
                PageElement::Shape(_) => "shape",
                PageElement::Primitive(_) => "primitive",
                PageElement::Group(_) => "group",
                PageElement::SymbolInstance(_) => "instance",
                _ => "other",
            };
            let b = ide_command::align::bounds(doc, p).unwrap();
            let m = ide_command::element_matrix(e).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            (kind.to_owned(), b, [m[0], m[1], m[2], m[3]])
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1[0].total_cmp(&b.1[0])));
    v
}

#[test]
fn align_as_legacy() {
    let cases = cases();
    assert_eq!(cases.len(), 33);
    let (mut exact, mut near, mut bad) = (0, 0, Vec::new());
    for (name, (pre, post)) in &cases {
        let doc = load(pre);
        let stage = name.contains("stage");
        let op = match name.split('_').next().unwrap() {
            "al" | "almix" | "alfr" => {
                let m = name
                    .trim_start_matches("almix_")
                    .trim_start_matches("alfr_")
                    .trim_start_matches("al_")
                    .trim_end_matches("_stage");
                Op::Align(match m {
                    "hc" => Edge::HCenter,
                    m => Edge::parse(&m.replace('_', " ")).unwrap(),
                })
            }
            "dist" | "distmix" | "distfr" => {
                let m = name.split_once('_').unwrap().1.trim_end_matches("_stage");
                Op::Distribute(match m {
                    "hc" => Edge::HCenter,
                    "vc" => Edge::VCenter,
                    "left" => Edge::Left,
                    m => Edge::parse(&m.replace('_', " ")).unwrap(),
                })
            }
            "space" | "spacemix" | "spacefr" => Op::Space(name.contains("_v")),
            _ => {
                let m = name.split_once('_').unwrap().1;
                Op::Match(
                    m.contains('w') || m == "stage",
                    m.contains('h') || m == "stage",
                )
            }
        };
        let mut ours = doc.clone();
        if let Some(c) = ide_command::align::apply(&doc, &paths(&doc), op, stage).unwrap() {
            ide_command::apply(&mut ours, &c).unwrap();
        }
        let (got, want) = (measure(&ours), measure(&load(post)));
        let same_scale = got.len() == want.len()
            && got.iter().zip(&want).all(|(g, w)| {
                // A floated raw shape scales by its matrix, ours by its edges.
                g.0 == w.0
                    && (g.0 == "shape" || g.2.iter().zip(&w.2).all(|(a, b)| (a - b).abs() < 1e-9))
            });
        let worst = got
            .iter()
            .zip(&want)
            .flat_map(|(g, w)| g.1.iter().zip(&w.1).map(|(a, b)| (a - b).abs()))
            .fold(0.0f64, f64::max);
        if same_scale && worst < 0.5 {
            exact += 1;
        } else if same_scale && worst <= 1.5 {
            eprintln!("within a twip: {name}");
            near += 1;
        } else {
            bad.push(format!(
                "{name}: {op:?}\n  ours:  {got:?}\n  legacy: {want:?}"
            ));
        }
    }
    eprintln!("{exact} exact, {near} within a twip");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
