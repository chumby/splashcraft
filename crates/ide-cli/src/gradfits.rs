//! `splashcraft-cli gradient-fits`: how legacy 5.5 fits gradient fills to the areas they fill (M4).
//! For every gradient fill style in the corpus, the bounding box of the edges bordering that fill
//! against the gradient's matrix (gradient square ±819.2 px): unrotated matrices only, as
//! histograms of scale × 1638.4 over width and height and of the translation's offset from the box
//! centre.

use crate::corpus::{self, Doc};
use ide_model::XmlNode;
use ide_model::style::Fill;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn run(roots: &[PathBuf]) -> Result<(), String> {
    // Per kind: counts of rounded (a·1638.4/w, d·1638.4/h, tx−cx, ty−cy).
    let mut hist: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let (mut total, mut rotated) = (0usize, 0usize);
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
                let m = ide_geom::xfl::from_shape(&s);
                let Some(fills) = &s.fills else { return };
                for f in fills.iter() {
                    let Some(idx) = f.index else { continue };
                    let (kind, matrix) = match &f.fill {
                        Some(Fill::Gradient(g)) => (g.kind.clone(), &g.matrix),
                        Some(Fill::Bitmap(b)) => (
                            format!(
                                "BitmapFill{}",
                                if b.bitmap_is_clipped == Some(true) {
                                    " (clipped)"
                                } else {
                                    ""
                                }
                            ),
                            &b.matrix,
                        ),
                        _ => continue,
                    };
                    let mut bb = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                    for e in m.edges.iter().filter(|e| e.fill0 == idx || e.fill1 == idx) {
                        let (x0, y0, x1, y1) = e.seg.hull_box();
                        bb = (
                            bb.0.min(x0 as f64),
                            bb.1.min(y0 as f64),
                            bb.2.max(x1 as f64),
                            bb.3.max(y1 as f64),
                        );
                    }
                    if bb.0 > bb.2 {
                        continue;
                    }
                    total += 1;
                    let k = 256.0 * 20.0; // edge units per pixel
                    let (w, h) = ((bb.2 - bb.0) / k, (bb.3 - bb.1) / k);
                    let (cx, cy) = ((bb.0 + bb.2) / 2.0 / k, (bb.1 + bb.3) / 2.0 / k);
                    let v = matrix
                        .as_ref()
                        .and_then(|w| w.get())
                        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
                    if v[1].abs() > 1e-6 || v[2].abs() > 1e-6 {
                        rotated += 1;
                        continue;
                    }
                    let r = |x: f64| format!("{:.2}", (x * 100.0).round() / 100.0);
                    let key = if kind.starts_with("Bitmap") {
                        format!(
                            "a {} d {} tx-x0 {} ty-y0 {} tx-cx {} ty-cy {}",
                            r(v[0]),
                            r(v[3]),
                            r((v[4] - (cx - w / 2.0)).clamp(-999.0, 999.0)),
                            r((v[5] - (cy - h / 2.0)).clamp(-999.0, 999.0)),
                            r((v[4] - cx).clamp(-999.0, 999.0)),
                            r((v[5] - cy).clamp(-999.0, 999.0))
                        )
                    } else {
                        format!(
                            "a·1638.4/w {} d·1638.4/h {} dx {} dy {}",
                            r(v[0] * 1638.4 / w.max(1e-9)),
                            r(v[3] * 1638.4 / h.max(1e-9)),
                            r((v[4] - cx).clamp(-99.0, 99.0)),
                            r((v[5] - cy).clamp(-99.0, 99.0))
                        )
                    };
                    *hist.entry(kind).or_default().entry(key).or_default() += 1;
                }
            });
        }
    }
    println!("{total} gradient fills, {rotated} rotated or skewed");
    for (kind, h) in &hist {
        let mut v: Vec<_> = h.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!(
            "{kind}: {} unrotated; most common:",
            v.iter().map(|x| x.1).sum::<usize>()
        );
        for (k, n) in v.iter().take(15) {
            println!("  {n:6}  {k}");
        }
    }
    Ok(())
}
