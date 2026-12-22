//! Modify ▸ Transform (rotate, flip, scale, Remove Transform) against legacy 5.5. Each scenario in
//! `data/transform.txt` was drawn by legacy 5.5 through JSFL, saved just before the operation
//! (`pre`) and after it (`post`). We apply the same
//! operation to `pre` and compare every element's bounds (twips, strokes aside) and matrix (`a b c
//! d`) with legacy 5.5's. Legacy 5.5 floats a transformed raw shape with a matrix where we map its
//! edges; both are measured by their bounds.

use ide_command::ElementPath;
use ide_command::transform::Op;
use ide_model::{Document, PageElement, TimelineRef};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

fn cases() -> BTreeMap<String, (Files, Files)> {
    let mut out: BTreeMap<String, (Files, Files)> = BTreeMap::new();
    for chunk in include_str!("data/transform.txt").split("@@ ").skip(1) {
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
fn transform_as_legacy() {
    let cases = cases();
    assert_eq!(cases.len(), 31);
    let (mut exact, mut near, mut bad) = (0, 0, Vec::new());
    for (name, (pre, post)) in &cases {
        let doc = load(pre);
        let mut parts = name.split('_').skip(1);
        let (what, which) = (parts.next().unwrap(), parts.next().unwrap());
        let op = match what {
            "rot90" => Op::Rotate(90.0),
            "rot90ccw" => Op::Rotate(-90.0),
            "rot33" => Op::Rotate(33.0),
            "fliph" => Op::Scale(-1.0, 1.0),
            "flipv" => Op::Scale(1.0, -1.0),
            "scale" => Op::Scale(1.5, 0.5),
            "reset" => Op::RemoveTransform,
            // tr_tp_inst: about the drawing object's moved transformation point.
            "tp" => Op::Rotate(90.0),
            _ => continue,
        };
        // As drawn (see draw.jsfl): 0 the raw shape, 1 the drawing object, 2 the group.
        let all = paths(&doc);
        let sel: Vec<ElementPath> = match which {
            "obj" => vec![all[0].clone()],
            "inst" => vec![all[1].clone()],
            "group" => vec![all[2].clone()],
            _ => all,
        };
        let mut ours = doc.clone();
        if let Some(c) = ide_command::transform::apply(&doc, &sel, op).unwrap() {
            ide_command::apply(&mut ours, &c).unwrap();
        }
        let (got, want) = (measure(&ours), measure(&load(post)));
        let same_kind = got.len() == want.len() && got.iter().zip(&want).all(|(g, w)| g.0 == w.0);
        let lin = got
            .iter()
            .zip(&want)
            .filter(|(g, _)| g.0 != "shape")
            .flat_map(|(g, w)| g.2.iter().zip(&w.2).map(|(a, b)| (a - b).abs()))
            .fold(0.0f64, f64::max);
        let worst = got
            .iter()
            .zip(&want)
            .flat_map(|(g, w)| g.1.iter().zip(&w.1).map(|(a, b)| (a - b).abs()))
            .fold(0.0f64, f64::max);
        if same_kind && lin < 1e-9 && worst < 0.5 {
            exact += 1;
        } else if same_kind && lin < 1e-4 && worst <= 1.5 {
            eprintln!("within a twip: {name}");
            near += 1;
        } else {
            bad.push(format!(
                "{name}: {op:?} lin {lin} worst {worst}\n  ours:  {got:?}\n  legacy: {want:?}"
            ));
        }
    }
    eprintln!("{exact} exact, {near} within a twip");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}
