//! `splashcraft-cli draw-bench`: how long editing operations take on the corpus's largest merge
//! shapes (valid ones), to see where drawing gets slow (M4 speed work).

use crate::corpus::{self, Doc};
use ide_model::XmlNode;
use std::path::PathBuf;
use std::time::Instant;

pub fn run(roots: &[PathBuf], top: usize, max_edges: usize) -> Result<(), String> {
    let mut shapes: Vec<(usize, String, ide_geom::Map)> = Vec::new();
    for doc in corpus::find_docs(roots) {
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(x) = x else { continue };
        for (path, bytes) in &x.files {
            if !path.ends_with(".xml") {
                continue;
            }
            let Ok(root) = ide_xfl::xml::parse(bytes) else {
                continue;
            };
            root.walk(&mut |e| {
                if e.name != "DOMShape" {
                    return;
                }
                let s = ide_model::Shape::from_xml(e);
                if s.is_drawing_object == Some(true) {
                    return;
                }
                let m = ide_geom::xfl::from_shape(&s);
                if m.edges.len() < 300 || m.edges.len() > max_edges {
                    return;
                }
                shapes.push((m.edges.len(), format!("{} {path}", doc.path().display()), m));
            });
        }
    }
    shapes.sort_by_key(|s| std::cmp::Reverse(s.0));
    println!(
        "{} merge shapes with 300 to {max_edges} edges",
        shapes.len()
    );
    println!(
        "{:>6} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>16}  shape",
        "edges", "faces ms", "check ms", "draw ms", "erase ms", "move ms", "over ms", "results"
    );
    for (n, name, m) in shapes.iter().take(top) {
        eprintln!("{n} edges: {name}");
        let t = Instant::now();
        let f = m.faces();
        let t_faces = t.elapsed();
        let t = Instant::now();
        let _ = m.check();
        let t_check = t.elapsed();
        // A small filled rectangle in the middle of the shape's bounds.
        let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
        for e in &m.edges {
            for p in [e.seg.from, e.seg.to] {
                x0 = x0.min(p.x);
                y0 = y0.min(p.y);
                x1 = x1.max(p.x);
                y1 = y1.max(p.y);
            }
        }
        let k = ide_geom::seg::PER_TWIP;
        let (cx, cy) = ((x0 + x1) / 2 / k, (y0 + y1) / 2 / k);
        let rect = ide_geom::ops::rect(cx - 200, cy - 150, cx + 200, cy + 150, 999, 0);
        let t = Instant::now();
        let d = ide_geom::ops::draw(m, &rect);
        let t_draw = t.elapsed();
        let pts: Vec<(f64, f64)> = (0..20)
            .map(|i| ((cx - 400 + i * 40) as f64, (cy + (i % 5) * 30) as f64))
            .collect();
        let t = Instant::now();
        let e = ide_geom::ops::erase(m, &pts, 80.0);
        let t_erase = t.elapsed();
        // The whole shape moved by a pixel, as the arrow keys do: with nothing left behind,
        // and over a copy of itself.
        let moved = ide_geom::ops::transform(m, [1.0, 0.0, 0.0, 1.0, 20.0, 0.0]);
        let t = Instant::now();
        let alone = ide_geom::ops::draw(&ide_geom::Map::default(), &moved);
        let t_move = t.elapsed();
        let t = Instant::now();
        let over = (*n < 20_000).then(|| ide_geom::ops::draw(m, &moved));
        let t_over = t.elapsed();
        // To compare the results of two versions of the program.
        let sum = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for r in [Some(&d), Some(&e), Some(&alone), over.as_ref()] {
                r.map(|r| &r.edges).hash(&mut h);
            }
            h.finish()
        };
        let ok = d.check().is_empty() && e.check().is_empty();
        println!(
            "{n:6} {:9.1} {:9.1} {:9.1} {:9.1} {:9.1} {:9.1} {sum:016x}  {}{}",
            t_faces.as_secs_f64() * 1e3,
            t_check.as_secs_f64() * 1e3,
            t_draw.as_secs_f64() * 1e3,
            t_erase.as_secs_f64() * 1e3,
            t_move.as_secs_f64() * 1e3,
            t_over.as_secs_f64() * 1e3,
            if ok { "" } else { "[INVALID RESULT] " },
            name
        );
        let _ = f;
    }
    Ok(())
}
