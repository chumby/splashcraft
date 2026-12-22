//! Free Transform on part of a raw shape against legacy 5.5: a rectangle 100.200 × 150.210 (fill 1,
//! stroke 1), its fill alone selected and scaled by the bottom-right handle to 100.240 × 150.230.
//! The fill is cut out and merged again, covering the right and bottom strokes (`scale.fla`).

use ide_geom::ops::{canonical, rect};
use ide_geom::select::{bounds, pick, transform_part};
use ide_geom::{Edge, Map, Pt, Seg};
use ide_xfl::edges;

fn legacy(records: &[(u32, u32, u32, &str)]) -> Map {
    let mut out = Vec::new();
    for &(f0, f1, st, s) in records {
        for g in edges::segments(&edges::parse(s).unwrap()) {
            let p = |q: edges::Point| Pt::new(i64::from(q.x.0), i64::from(q.y.0));
            out.push(Edge {
                seg: Seg {
                    from: p(g.from),
                    ctrl: g.ctrl.map(p),
                    to: p(g.to),
                },
                fill0: f0,
                fill1: f1,
                stroke: st,
            });
        }
    }
    Map { edges: out }
}

#[test]
fn a_scaled_fill_covers_the_strokes_under_it() {
    let m = rect(2000, 3000, 4000, 4200, 1, 1);
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let part = pick(&m, (150.0 * k, 180.0 * k), k).expect("the fill");
    assert!(part.strokes.is_empty());
    // The box Free Transform shows: the fill's bounds.
    let fill_only = ide_geom::select::piece(&m, &part);
    assert_eq!(bounds(&fill_only), Some((100.0, 150.0, 200.0, 210.0)));
    // Bottom-right handle by (+40, +20): scale 1.4 × 4/3 about the top-left corner.
    let (sx, sy) = (1.4, 80.0 / 60.0);
    let out = transform_part(
        &m,
        &part,
        [sx, 0.0, 0.0, sy, 100.0 - sx * 100.0, 150.0 - sy * 150.0],
    );
    let want = legacy(&[
        (
            0,
            1,
            0,
            "!4000 3000|4800 3000!4800 3000|4800 4600!4800 4600|2000 4600!2000 4600|2000 4200",
        ),
        (0, 1, 1, "!2000 4200|2000 3000!2000 3000|4000 3000"),
    ]);
    assert_eq!(canonical(&out), canonical(&want), "\nours: {:?}", out.edges);
}
