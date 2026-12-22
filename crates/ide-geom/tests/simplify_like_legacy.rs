//! Modify ▸ Shape ▸ Straighten and Smooth against what legacy 5.5 did to the same paths: which
//! points stay, what becomes a line, and clean shapes left alone. Coordinates in pixels.

use ide_geom::ops::{oval, polygon};
use ide_geom::seg::{PER_TWIP, Pt, Seg};
use ide_geom::simplify::{smooth, straighten};
use ide_geom::{Edge, Map};

const K: f64 = 20.0 * PER_TWIP as f64;

fn pt(p: (f64, f64)) -> Pt {
    Pt::new((p.0 * K).round() as i64, (p.1 * K).round() as i64)
}

/// An open stroked path through `pts`.
fn poly(pts: &[(f64, f64)]) -> Map {
    Map {
        edges: pts
            .windows(2)
            .map(|w| Edge {
                seg: Seg::line(pt(w[0]), pt(w[1])),
                fill0: 0,
                fill1: 0,
                stroke: 1,
            })
            .collect(),
    }
}

/// An open stroked path of quadratic curves (from, ctrl, to).
fn quads(qs: &[[f64; 6]]) -> Map {
    Map {
        edges: qs
            .iter()
            .map(|q| Edge {
                seg: Seg::quad(pt((q[0], q[1])), pt((q[2], q[3])), pt((q[4], q[5]))),
                fill0: 0,
                fill1: 0,
                stroke: 1,
            })
            .collect(),
    }
}

fn all(m: &Map) -> Vec<usize> {
    (0..m.edges.len()).collect()
}

/// The path's points (x in whole pixels), sorted, and whether all its edges are lines.
fn xs(m: &Map) -> (Vec<i64>, bool) {
    let mut v: Vec<i64> = m
        .edges
        .iter()
        .flat_map(|e| [e.seg.from.x, e.seg.to.x])
        .map(|x| (x as f64 / K).round() as i64)
        .collect();
    v.sort_unstable();
    v.dedup();
    (v, m.edges.iter().all(|e| e.seg.ctrl.is_none()))
}

fn valid(m: &Map) {
    assert!(m.check().is_empty(), "{:?}", m.check());
}

const NOISY: [(f64, f64); 40] = [
    (20.0, 148.9),
    (25.0, 151.2),
    (30.0, 157.4),
    (35.0, 157.0),
    (40.0, 162.6),
    (45.0, 164.0),
    (50.0, 164.2),
    (55.0, 168.4),
    (60.0, 166.7),
    (65.0, 169.6),
    (70.0, 167.3),
    (75.0, 166.9),
    (85.0, 168.5),
    (90.0, 162.2),
    (95.0, 160.3),
    (100.0, 159.9),
    (105.0, 158.8),
    (110.0, 153.3),
    (115.0, 148.9),
    (120.0, 149.0),
    (125.0, 140.3),
    (130.0, 142.1),
    (135.0, 136.0),
    (140.0, 132.7),
    (145.0, 130.6),
    (150.0, 130.3),
    (155.0, 132.3),
    (160.0, 128.1),
    (165.0, 130.6),
    (170.0, 131.7),
    (175.0, 131.3),
    (180.0, 134.0),
    (185.0, 133.3),
    (190.0, 135.8),
    (195.0, 139.5),
    (200.0, 145.5),
    (205.0, 147.2),
    (210.0, 149.9),
    (215.0, 154.8),
    (220.0, 157.2),
];

#[test]
fn straighten_like_legacy() {
    // fh_poly_st: legacy 5.5 keeps exactly the points where the path turns 30° or more.
    let m = poly(&NOISY);
    let out = straighten(&m, &all(&m));
    valid(&out);
    assert_eq!(
        xs(&out),
        (
            vec![
                20, 30, 35, 40, 50, 55, 60, 65, 85, 90, 105, 115, 120, 125, 130, 155, 160, 175,
                180, 185, 200, 220
            ],
            true
        )
    );
    // Again: nothing more (fh_poly_st3).
    assert_eq!(xs(&straighten(&out, &all(&out))), xs(&out));

    // fh_quads_st: wobbly curves become lines between the corners.
    let q = quads(&[
        [20.0, 250.0, 29.3, 256.0, 35.0, 255.6],
        [35.0, 255.6, 42.9, 258.5, 50.0, 260.6],
        [50.0, 260.6, 58.9, 260.9, 65.0, 268.0],
        [65.0, 268.0, 70.2, 266.4, 80.0, 267.5],
        [80.0, 267.5, 85.4, 264.1, 95.0, 261.0],
        [95.0, 261.0, 103.5, 259.0, 110.0, 248.4],
        [110.0, 248.4, 119.8, 243.9, 125.0, 245.3],
        [125.0, 245.3, 133.1, 244.0, 140.0, 240.2],
        [140.0, 240.2, 149.5, 244.7, 155.0, 235.0],
        [155.0, 235.0, 163.5, 228.2, 170.0, 235.4],
        [170.0, 235.4, 178.4, 246.1, 185.0, 241.0],
        [185.0, 241.0, 191.2, 242.9, 200.0, 248.4],
    ]);
    let out = straighten(&q, &all(&q));
    valid(&out);
    assert_eq!(xs(&out), (vec![20, 65, 80, 110, 140, 185, 200], true));

    // fh_arcs_st: an arc 200 px across becomes a line up to a 24 px control offset; at 32 px
    // it is split in three curves.
    for (h, line) in [
        (1.0, true),
        (12.0, true),
        (24.0, true),
        (32.0, false),
        (48.0, false),
    ] {
        let a = quads(&[[20.0, 60.0, 120.0, 60.0 - h, 220.0, 60.0]]);
        let out = straighten(&a, &all(&a));
        valid(&out);
        assert_eq!(
            out.edges.len() == 1 && out.edges[0].seg.ctrl.is_none(),
            line,
            "h {h}"
        );
        if !line {
            assert_eq!(out.edges.len(), 3, "h {h}");
        }
    }

    // fh_angles_st: two 50 px lines at 20°–34° stay as they are.
    for a in [20.0f64, 26.0, 29.0, 34.0] {
        let r = a.to_radians();
        let m = poly(&[
            (20.0, 60.0),
            (70.0, 60.0),
            (70.0 + 50.0 * r.cos(), 60.0 - 50.0 * r.sin()),
        ]);
        assert_eq!(straighten(&m, &all(&m)), m, "{a}°");
    }

    // ms_straighten_oval: an oval stays.
    let o = oval(0, 0, 2000, 1200, 1, 1);
    let st: Vec<usize> = (0..o.edges.len()).collect();
    assert_eq!(straighten(&o, &st), o);
    // A filled polygon with gentle short (5 px) sides loses them, and stays filled.
    let p = polygon(
        &[
            (0, 0),
            (100, 0),
            (200, 20),
            (300, 0),
            (300, 2000),
            (0, 2000),
        ],
        1,
        1,
    );
    let out = straighten(&p, &all(&p));
    valid(&out);
    assert_eq!(out.edges.len(), 4);
    assert!(out.edges.iter().all(|e| e.fill0 + e.fill1 == 1));
}

#[test]
fn smooth_like_legacy() {
    // fh_angles_sm: bends under 30° are rounded off, 30° and over stay corners.
    for (a, corner) in [
        (20.0f64, false),
        (26.0, false),
        (29.0, false),
        (30.0, true),
        (34.0, true),
    ] {
        let r = a.to_radians();
        let end = (70.0 + 50.0 * r.cos(), 60.0 - 50.0 * r.sin());
        let m = poly(&[(20.0, 60.0), (70.0, 60.0), end]);
        let out = smooth(&m, &all(&m));
        valid(&out);
        let keeps_corner = out
            .edges
            .iter()
            .any(|e| e.seg.to == pt((70.0, 60.0)) || e.seg.from == pt((70.0, 60.0)));
        assert_eq!(keeps_corner, corner, "{a}°");
        if !corner {
            assert!(out.edges.iter().any(|e| e.seg.ctrl.is_some()), "{a}°");
        }
    }
    // fh_arcs_sm: a nearly flat arc (2 px off its chord at most) becomes a line.
    let a = quads(&[[20.0, 120.0, 120.0, 118.0, 220.0, 120.0]]);
    let out = smooth(&a, &all(&a));
    assert!(out.edges.len() == 1 && out.edges[0].seg.ctrl.is_none());
    // The noisy line comes out as fewer edges, with curves, its corners kept.
    let m = poly(&NOISY);
    let out = smooth(&m, &all(&m));
    valid(&out);
    assert!(out.edges.len() < m.edges.len());
    assert!(out.edges.iter().any(|e| e.seg.ctrl.is_some()));
    // An oval stays.
    let o = oval(0, 0, 2000, 1200, 1, 1);
    let st: Vec<usize> = (0..o.edges.len()).collect();
    assert_eq!(smooth(&o, &st), o);
}

/// Random scribbles over random filled shapes, straightened and smoothed (all edges, a few
/// times over): the maps stay valid. IDE_GEOM_CASES sets the count.
#[test]
fn simplify_keeps_maps_valid() {
    use ide_geom::ops::{draw, rect};
    let cases: u64 = std::env::var("IDE_GEOM_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut rnd = move |n: i64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as i64
    };
    for case in 0..cases {
        let mut m = Map::default();
        let mut what = Vec::new();
        for _ in 0..3 {
            let (l, t) = (rnd(3000), rnd(3000));
            let (w, h) = (200 + rnd(2000), 200 + rnd(2000));
            let s = if rnd(2) == 0 {
                rect(l, t, l + w, t + h, 1 + rnd(2) as u32, rnd(2) as u32)
            } else {
                oval(l, t, l + w, t + h, 1 + rnd(2) as u32, rnd(2) as u32)
            };
            what.push(format!("shape {l} {t} {w} {h}"));
            m = draw(&m, &s);
        }
        let n = 3 + rnd(30) as usize;
        let mut p = (rnd(200) as f64, rnd(200) as f64);
        let mut pts = vec![p];
        for _ in 0..n {
            p = (
                p.0 + (rnd(400) - 120) as f64 / 10.0,
                p.1 + (rnd(400) - 200) as f64 / 10.0,
            );
            pts.push(p);
        }
        what.push(format!("poly {pts:?}"));
        m = draw(&m, &poly(&pts));
        for step in 0..6 {
            let sel = all(&m);
            m = match step % 3 {
                0 => straighten(&m, &sel),
                1 => smooth(&m, &sel),
                _ => ide_geom::simplify::optimize(&m, &sel, 100.0).0,
            };
            assert!(
                m.check().is_empty(),
                "case {case} step {step}: {:?}\n{}",
                m.check(),
                what.join("\n")
            );
        }
    }
}

#[test]
fn optimize_like_legacy_roughly() {
    use ide_geom::simplify::optimize;
    let m = poly(&NOISY);
    // Strength 0 changes nothing (fh_poly_op0).
    assert_eq!(optimize(&m, &all(&m), 0.0).0, m);
    let mut last = usize::MAX;
    for (strength, legacy) in [(50.0, 22), (100.0, 16)] {
        let (out, recs) = optimize(&m, &all(&m), strength);
        valid(&out);
        // Every record's pieces are edges of the result (legacy 5.5's Subselection edits them).
        let segs = ide_geom::cubic::match_records(&out, &recs);
        assert_eq!(segs.len(), recs.len());
        let anchors = ide_geom::cubic::anchors(&out, &segs).len();
        eprintln!(
            "strength {strength}: {} cubics, {anchors} anchors (legacy 5.5: {legacy} cubics)",
            recs.len()
        );
        assert!(recs.len() < m.edges.len() && recs.len() <= last);
        last = recs.len();
    }
}

/// Advanced Smooth against legacy 5.5's: which corners round for each setting, where the legs are
/// cut (exactly, 0.150 of a leg at 50), and the curve's middle near legacy 5.5's.
#[test]
fn advanced_smooth_like_legacy() {
    use ide_geom::simplify::advanced_smooth;
    let zig = [
        (60.0, 300.0),
        (110.0, 200.0),
        (160.0, 300.0),
        (220.0, 250.0),
        (290.0, 262.0),
        (360.0, 200.0),
        (400.0, 300.0),
    ];
    let m = poly(&zig);
    let px = |p: Pt| (p.x as f64 / K, p.y as f64 / K);
    let near = |a: (f64, f64), b: (f64, f64), tol: f64| (a.0 - b.0).hypot(a.1 - b.1) <= tol;
    // Strength 0 and both boxes unticked change nothing.
    assert_eq!(advanced_smooth(&m, &all(&m), Some(90.0), None, 0.0), m);
    assert_eq!(advanced_smooth(&m, &all(&m), None, None, 50.0), m);
    let has_point = |out: &Map, p: (f64, f64)| {
        out.edges
            .iter()
            .any(|e| near(px(e.seg.from), p, 0.05) || near(px(e.seg.to), p, 0.05))
    };
    // Below 90 at 50: the 53°, 77° and 70° corners round; the 130° ones stay.
    let a50 = advanced_smooth(&m, &all(&m), Some(90.0), None, 50.0);
    for (k, kept) in [(1, false), (2, false), (3, true), (4, true), (5, false)] {
        assert_eq!(has_point(&a50, zig[k]), kept, "corner {k}");
    }
    // Corner 1's cuts and middle (legacy 5.5: (102.5, 214.95), (117.5, 214.95), (110, 209.95)).
    assert!(has_point(&a50, (102.52, 214.96)));
    assert!(has_point(&a50, (117.48, 214.96)));
    let mid = a50
        .edges
        .iter()
        .find(|e| e.seg.ctrl.is_some() && near(px(e.seg.to), (110.0, 210.0), 2.0));
    assert!(mid.is_some(), "a middle near (110, 210)");
    // Above 110 at 50: only the 130° and 129° corners round.
    let b50 = advanced_smooth(&m, &all(&m), None, Some(110.0), 50.0);
    for (k, kept) in [(1, true), (2, true), (3, false), (4, false), (5, true)] {
        assert_eq!(has_point(&b50, zig[k]), kept, "corner {k}");
    }
    // At 100 the legs are cut at 0.482 (corner 1: (85.9, 248.2)).
    let a100 = advanced_smooth(&m, &all(&m), Some(90.0), None, 100.0);
    assert!(
        has_point(&a100, (85.9, 248.2))
            || a100
                .edges
                .iter()
                .any(|e| near(px(e.seg.from), (85.9, 248.2), 0.15))
    );
}

/// Advanced Straighten leaves a polyline as it is at any strength, as legacy 5.5 did.
#[test]
fn advanced_straighten_keeps_lines() {
    use ide_geom::simplify::advanced_straighten;
    let pts: Vec<(f64, f64)> = (0..=32)
        .map(|k| {
            let x = 60.0 + k as f64 * 10.0;
            (
                x,
                (250.0 + 40.0 * (k as f64 * std::f64::consts::PI / 8.0).sin()).round(),
            )
        })
        .collect();
    let m = poly(&pts);
    for s in [0.0, 50.0, 100.0] {
        assert_eq!(advanced_straighten(&m, &all(&m), s), m);
    }
    // A gentle curve becomes a line at 50; at 0 it stays.
    let q = quads(&[[0.0, 0.0, 50.0, 4.0, 100.0, 0.0]]);
    assert_eq!(advanced_straighten(&q, &all(&q), 0.0), q);
    assert!(
        advanced_straighten(&q, &all(&q), 50.0)
            .edges
            .iter()
            .all(|e| e.seg.ctrl.is_none())
    );
}
