//! `splashcraft-cli morph-check`: compare the morph shapes `ide-render` builds for shape tweens
//! with the DefineMorphShapes legacy 5.5 published in each sibling SWF (paths compared relative to
//! their first point, since publishing may translate shapes).

use crate::corpus::{self, Doc};
use crate::swfrec;
use ide_model::{Document, PageElement, Timeline};
use ide_render::rec::ShapeRecord;
use std::path::{Path, PathBuf};

pub fn run(roots: &[PathBuf], show: usize) -> Result<(), String> {
    let (mut tweens, mut same_start, mut both, mut counts) = (0, 0, 0, 0);
    let mut samples = Vec::new();
    for doc in corpus::find_docs(roots) {
        let Some(swf) = corpus::sibling_swf(&doc) else {
            continue;
        };
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(model) = x.and_then(|x| Document::load(&x).ok()) else {
            continue;
        };
        let ours = our_morphs(&model);
        if ours.is_empty() {
            continue;
        }
        let theirs = swf_morphs(&swf);
        for (label, a, b) in ours {
            tweens += 1;
            // Several tweens can share a start shape: prefer a morph matching both ends.
            let hit = theirs
                .iter()
                .find(|(ta, tb)| *ta == a && *tb == b)
                .or_else(|| theirs.iter().find(|(ta, _)| *ta == a));
            if let Some((_, tb)) = hit {
                same_start += 1;
                if *tb == b {
                    both += 1;
                } else {
                    if tb.len() == b.len() {
                        counts += 1;
                    }
                    if samples.len() < show {
                        samples.push(format!(
                            "{} {label}\n      ours end {}\n      swf  end {}",
                            doc.path().display(),
                            fmt(&b),
                            fmt(tb)
                        ));
                    }
                }
            } else if samples.len() < show {
                samples.push(format!(
                    "{} {label}: start not found\n      ours start {}",
                    doc.path().display(),
                    fmt(&a)
                ));
            }
        }
    }
    println!(
        "{tweens} shape tweens; start shape found in the SWF for {same_start}; \
         end shape identical for {both} (same edge count for {counts} more)"
    );
    for s in samples {
        println!("  {s}");
    }
    Ok(())
}

/// An edge path relative to its first point: one entry per record (M/L/Q with points).
type Path2 = Vec<(char, i32, i32, i32, i32)>;

fn fmt(p: &Path2) -> String {
    p.iter()
        .take(12)
        .map(|(k, a, b, c, d)| match k {
            'Q' => format!("Q{a},{b},{c},{d}"),
            _ => format!("{k}{a},{b}"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn rel(records: &[ShapeRecord]) -> Path2 {
    let mut out = Vec::new();
    let (mut x, mut y) = (0, 0);
    let mut origin: Option<(i32, i32)> = None;
    for r in records {
        match r {
            ShapeRecord::StyleChange(c) => {
                if let Some((mx, my)) = c.move_to {
                    (x, y) = (mx.0, my.0);
                    let o = *origin.get_or_insert((x, y));
                    out.push(('M', x - o.0, y - o.1, 0, 0));
                }
            }
            ShapeRecord::StraightEdge { dx, dy } => {
                x += dx.0;
                y += dy.0;
                let o = *origin.get_or_insert((0, 0));
                out.push(('L', x - o.0, y - o.1, 0, 0));
            }
            ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let (cx, cy) = (x + control_dx.0, y + control_dy.0);
                x = cx + anchor_dx.0;
                y = cy + anchor_dy.0;
                let o = *origin.get_or_insert((0, 0));
                out.push(('Q', cx - o.0, cy - o.1, x - o.0, y - o.1));
            }
        }
    }
    out
}

fn our_morphs(doc: &Document) -> Vec<(String, Path2, Path2)> {
    let mut out = Vec::new();
    let mut visit = |tl: &Timeline, label: &str| {
        for layer in tl.layers.iter().flat_map(|l| l.iter()) {
            let frames: Vec<_> = layer.frames.iter().flat_map(|l| l.iter()).collect();
            for (i, f) in frames.iter().enumerate() {
                if f.tween_type.as_deref() != Some("shape") {
                    continue;
                }
                let Some(next) = frames.get(i + 1) else {
                    continue;
                };
                let one = |fr: &ide_model::Frame| {
                    let mut it = fr.elements.iter().flat_map(|l| l.iter());
                    match (it.next(), it.next()) {
                        (Some(PageElement::Shape(s)), None) => Some(s.clone()),
                        _ => None,
                    }
                };
                let (Some(a), Some(b)) = (one(f), one(next)) else {
                    continue;
                };
                let da = ide_render::shape::define_shape(&a, &mut |_| None);
                let db = ide_render::shape::define_shape(&b, &mut |_| None);
                let m = ide_render::morph::morph(&da, &db);
                out.push((
                    format!(
                        "{label} layer {:?} frame {}",
                        layer.name.as_deref().unwrap_or(""),
                        f.index.unwrap_or(0) + 1
                    ),
                    rel(&m.start_records),
                    rel(&m.end_records),
                ));
            }
        }
    };
    for s in doc.scenes() {
        visit(s, s.name.as_deref().unwrap_or("scene"));
    }
    for s in doc.symbols.values() {
        if let Some(tl) = s.item.timeline() {
            visit(tl, s.item.name.as_deref().unwrap_or("symbol"));
        }
    }
    out
}

fn swf_morphs(path: &Path) -> Vec<(Path2, Path2)> {
    let Ok(buf) = swfrec::read(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    fn walk(tags: &[swf::Tag<'_>], out: &mut Vec<(Path2, Path2)>) {
        for tag in tags {
            match tag {
                swf::Tag::DefineSprite(s) => walk(&s.tags, out),
                swf::Tag::DefineMorphShape(m) => out.push((
                    rel(&swfrec::records(&m.start.shape)),
                    rel(&swfrec::records(&m.end.shape)),
                )),
                _ => {}
            }
        }
    }
    walk(&swfrec::tags(&buf), &mut out);
    out
}
