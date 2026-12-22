//! Property test (PLAN §8): drawing random rectangles, ovals and lines one after another
//! never leaves a map that breaks the planar-map rules.

use ide_geom::Map;
use ide_geom::ops::{draw, line, oval, rect};

/// A small deterministic generator (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo) as u64) as i64
    }
}

/// How many cases: `IDE_GEOM_CASES` (for long runs), else `default`.
fn cases(default: usize) -> usize {
    std::env::var("IDE_GEOM_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn random_shape(r: &mut Rng) -> (Map, String) {
    let (x0, y0) = (r.range(0, 4000), r.range(0, 4000));
    let (w, h) = (r.range(100, 3000), r.range(100, 3000));
    let fill = r.range(0, 4) as u32;
    let stroke = r.range(0, 3) as u32;
    let (x1, y1) = (x0 + w, y0 + h);
    match r.range(0, 3) {
        0 => (
            rect(x0, y0, x1, y1, fill, stroke),
            format!("rect({x0}, {y0}, {x1}, {y1}, {fill}, {stroke})"),
        ),
        1 => (
            oval(x0, y0, x1, y1, fill.max(1), stroke),
            format!("oval({x0}, {y0}, {x1}, {y1}, {}, {stroke})", fill.max(1)),
        ),
        _ => (
            line(x0, y0, x1 - 1500, y1 - 1500, stroke.max(1)),
            format!(
                "line({x0}, {y0}, {}, {}, {})",
                x1 - 1500,
                y1 - 1500,
                stroke.max(1)
            ),
        ),
    }
}

#[test]
fn random_drawing_keeps_the_map_valid() {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    for case in 0..cases(300) {
        let mut m = Map::default();
        let n = r.range(2, 9);
        let mut drawn = Vec::new();
        for _ in 0..n {
            let (s, desc) = random_shape(&mut r);
            drawn.push(desc);
            m = draw(&m, &s);
            let problems = m.check();
            assert!(
                problems.is_empty(),
                "case {case}: {:?}\nshapes: {}",
                problems.first(),
                drawn.join("; ")
            );
        }
    }
}

/// On a coarse grid shapes share corners and lie along each other's edges, the hard cases.
#[test]
fn grid_aligned_drawing_keeps_the_map_valid() {
    let mut r = Rng(0xD1B5_4A32_D192_ED03);
    for case in 0..cases(1000) {
        let mut m = Map::default();
        let mut drawn = Vec::new();
        for _ in 0..r.range(2, 8) {
            let g = |r: &mut Rng| r.range(0, 9) * 500;
            let (x0, y0) = (g(&mut r), g(&mut r));
            let (x1, y1) = (g(&mut r), g(&mut r));
            let (l, t, rr, b) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
            let fill = r.range(0, 3) as u32;
            let stroke = r.range(0, 2) as u32;
            let (s, desc) = match r.range(0, 3) {
                0 if rr > l && b > t => (
                    rect(l, t, rr, b, fill, stroke),
                    format!("rect({l}, {t}, {rr}, {b}, {fill}, {stroke})"),
                ),
                1 if rr > l && b > t => (
                    oval(l, t, rr, b, fill.max(1), stroke),
                    format!("oval({l}, {t}, {rr}, {b}, {}, {stroke})", fill.max(1)),
                ),
                _ if (x0, y0) != (x1, y1) => (
                    line(x0, y0, x1, y1, 1),
                    format!("line({x0}, {y0}, {x1}, {y1}, 1)"),
                ),
                _ => continue,
            };
            drawn.push(desc);
            m = draw(&m, &s);
            let problems = m.check();
            assert!(
                problems.is_empty(),
                "case {case}: {:?}\nshapes: {}",
                problems.first(),
                drawn.join("; ")
            );
        }
    }
}

/// Brush strokes and erasing keep the map valid too.
#[test]
fn brush_and_eraser_keep_the_map_valid() {
    use ide_geom::ops::{brush, erase};
    let mut r = Rng(0x1234_5678_9ABC_DEF1);
    for case in 0..cases(60) {
        let mut m = Map::default();
        for k in 0..4 {
            let mut p = (r.range(0, 4000) as f64, r.range(0, 4000) as f64);
            let mut pts = vec![p];
            for _ in 0..r.range(2, 30) {
                p = (
                    p.0 + r.range(-300, 300) as f64,
                    p.1 + r.range(-300, 300) as f64,
                );
                pts.push(p);
            }
            let size = r.range(40, 600) as f64;
            m = if k == 3 {
                erase(&m, &pts, size)
            } else {
                let b = brush(&pts, size, k as u32 + 1);
                // The stroke's ends are inside the brush's area (between them the path is smoothed,
                // as legacy 5.5's brush smooths it, so jagged samples can fall outside).
                assert!(b.check().is_empty(), "case {case}: {:?}", b.check().first());
                let f = b.faces();
                for &p in [pts[0], pts[pts.len() - 1]].iter() {
                    let q = (p.0 * 256.0, p.1 * 256.0);
                    assert_eq!(
                        ide_geom::ops::fill_at(&b, &f, q),
                        k as u32 + 1,
                        "case {case}: brush misses its own path at {p:?}\nsize {size} points {pts:?}"
                    );
                }
                draw(&m, &b)
            };
            let problems = m.check();
            assert!(
                problems.is_empty(),
                "case {case}, step {k}: {:?}",
                problems.first()
            );
        }
    }
}

/// What drawing should give, checked by sampling: the fill at a point is the fill of the
/// last shape drawn whose filled area contains it (strokes aside), or none. Points within
/// a few twips of any edge are skipped.
fn check_fills(r: &mut Rng, case: usize, shapes: &[Map], drawn: &[String]) {
    use ide_geom::ops::fill_at;
    let m = shapes.iter().fold(Map::default(), |m, s| draw(&m, s));
    let mf = m.faces();
    let shape_faces: Vec<_> = shapes.iter().map(|s| s.faces()).collect();
    let near_edge = |p: (f64, f64)| {
        shapes.iter().chain(std::iter::once(&m)).any(|s| {
            s.edges.iter().any(|e| {
                (0..=32).any(|k| {
                    let q = e.seg.eval(k as f64 / 32.0);
                    (q.0 - p.0).hypot(q.1 - p.1) < 8.0 * 256.0
                })
            })
        })
    };
    for _ in 0..60 {
        let p = (
            r.range(-200, 7500) as f64 * 256.0,
            r.range(-200, 7500) as f64 * 256.0,
        );
        if near_edge(p) {
            continue;
        }
        let want = shapes
            .iter()
            .zip(&shape_faces)
            .rev()
            .map(|(s, f)| fill_at(s, f, p))
            .find(|&f| f != 0)
            .unwrap_or(0);
        let got = fill_at(&m, &mf, p);
        assert_eq!(
            got,
            want,
            "case {case} at {:?}: got fill {got}, want {want}\nshapes: {}",
            (p.0 / 256.0, p.1 / 256.0),
            drawn.join("; ")
        );
    }
}

#[test]
fn drawing_gives_the_right_fills() {
    let mut r = Rng(0x5DEE_CE66_D1CE_4E5B);
    for case in 0..cases(300) {
        let mut shapes = Vec::new();
        let mut drawn = Vec::new();
        for _ in 0..r.range(2, 6) {
            let (s, desc) = random_shape(&mut r);
            drawn.push(desc);
            shapes.push(s);
        }
        check_fills(&mut r, case, &shapes, &drawn);
    }
}

#[test]
fn grid_drawing_gives_the_right_fills() {
    let mut r = Rng(0xA076_1D64_78BD_642F);
    for case in 0..cases(300) {
        let mut shapes = Vec::new();
        let mut drawn = Vec::new();
        for _ in 0..r.range(2, 6) {
            let g = |r: &mut Rng| r.range(0, 9) * 500;
            let (x0, y0, x1, y1) = (g(&mut r), g(&mut r), g(&mut r), g(&mut r));
            let (l, t, rr, b) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
            if rr <= l || b <= t {
                continue;
            }
            let fill = r.range(1, 4) as u32;
            if r.range(0, 2) == 0 {
                shapes.push(rect(l, t, rr, b, fill, 0));
                drawn.push(format!("rect({l}, {t}, {rr}, {b}, {fill}, 0)"));
            } else {
                shapes.push(oval(l, t, rr, b, fill, 0));
                drawn.push(format!("oval({l}, {t}, {rr}, {b}, {fill}, 0)"));
            }
        }
        check_fills(&mut r, case, &shapes, &drawn);
    }
}

/// Random Pen paths (corners and smooth points, open and closed, self-crossing ones too)
/// give valid maps, are filled by nonzero winding when closed, and keep the map valid when
/// drawn over each other.
#[test]
fn pen_paths_keep_the_map_valid() {
    use ide_geom::pen::{Anchor, shape};
    let mut r = Rng(0x0BAD_C0FF_EE15_F00D);
    for case in 0..cases(150) {
        let mut m = Map::default();
        for k in 0..3 {
            let n = r.range(2, 7);
            let anchors: Vec<Anchor> = (0..n)
                .map(|_| {
                    let p = (r.range(0, 4000) as f64, r.range(0, 4000) as f64);
                    if r.range(0, 2) == 0 {
                        Anchor::corner(p)
                    } else {
                        let h = (
                            p.0 + r.range(-1500, 1500) as f64,
                            p.1 + r.range(-1500, 1500) as f64,
                        );
                        Anchor::smooth(p, h)
                    }
                })
                .collect();
            let closed = r.range(0, 2) == 0;
            let s = shape(&anchors, closed, 10.0, k + 1, r.range(0, 2) as u32);
            // Open paths are split where they cross themselves by draw(), as Pencil
            // strokes are; filled ones are arranged already.
            let problems = if closed && n > 2 {
                s.check()
            } else {
                Vec::new()
            };
            assert!(
                problems.is_empty(),
                "case {case}: pen shape {:?}\nanchors {anchors:?} closed {closed}",
                problems.first()
            );
            m = draw(&m, &s);
            let problems = m.check();
            assert!(
                problems.is_empty(),
                "case {case}, step {k}: {:?}\nanchors {anchors:?} closed {closed}",
                problems.first()
            );
        }
    }
}

/// Convert Lines to Fills on random drawings (all strokes, any caps and joins) leaves a
/// valid map with no strokes, and the converted strokes' paths are filled.
#[test]
fn converting_lines_to_fills_keeps_the_map_valid() {
    use ide_geom::outline::{Cap, Join, Style, convert};
    let mut r = Rng(0x7F4A_7C15_9E37_79B9);
    for case in 0..cases(150) {
        let mut m = Map::default();
        let mut drawn = Vec::new();
        for _ in 0..r.range(1, 5) {
            let (s, desc) = random_shape(&mut r);
            drawn.push(desc);
            m = draw(&m, &s);
        }
        let style = Style {
            width: r.range(10, 400) as f64,
            cap: [Cap::Round, Cap::Square, Cap::None][r.range(0, 3) as usize],
            join: [Join::Round, Join::Miter(3.0), Join::Bevel][r.range(0, 3) as usize],
        };
        let strokes: Vec<usize> = (0..m.edges.len())
            .filter(|&i| m.edges[i].stroke != 0)
            .collect();
        let out = convert(&m, &strokes, |s| Some((style, 10 + s)));
        let problems = out.check();
        assert!(
            problems.is_empty(),
            "case {case}: {:?}\nstyle {style:?}\nshapes: {}",
            problems.first(),
            drawn.join("; ")
        );
        assert!(out.edges.iter().all(|e| e.stroke == 0), "case {case}");
        // The middle of each converted stroke is filled with its colour (unless a later
        // stroke's fill covers it).
        let f = out.faces();
        for &i in &strokes {
            // Strokes shorter than arranging's point merging (3 twips) can vanish.
            let s = m.edges[i].seg;
            if ((s.to.x - s.from.x) as f64).hypot((s.to.y - s.from.y) as f64) < 6.0 * 256.0 {
                continue;
            }
            let p = m.edges[i].seg.eval(0.5);
            let got = ide_geom::ops::fill_at(&out, &f, p);
            assert!(
                got >= 10,
                "case {case}: stroke {i} at {p:?} not filled (got {got})\nstyle {style:?}\nshapes: {}",
                drawn.join("; ")
            );
        }
    }
}

/// Regressions: merge drawing (`ops::draw`) with near-coincident geometry, found by the
/// Convert Lines to Fills soak.
///
/// A rectangle with half-twip corners (a converted stroke's band, as legacy 5.5 makes them) drawn
/// over an oval: one corner lies within 2 twips of the oval's curve and an edge within half a twip
/// of the oval's vertex, and the whole drawing is lost.
#[test]
fn draw_keeps_a_band_drawn_over_an_oval_vertex() {
    use ide_geom::{Edge, Pt, Seg};
    // (from x, from y, to x, to y, fill on the left), in 1/256 twip.
    let band: &[(i64, i64, i64, i64, u32)] = &[
        (1011072, 786816, 1243008, 891264, 11),
        (1261184, 851072, 1029248, 746624, 11),
        (1011072, 786816, 991104, 777728, 0),
        (991104, 777728, 1009152, 737664, 0),
        (1009152, 737664, 1029248, 746624, 0),
        (1261184, 851072, 1281152, 860160, 0),
        (1281152, 860160, 1263104, 900224, 0),
        (1263104, 900224, 1243008, 891264, 0),
    ];
    let new = Map {
        edges: band
            .iter()
            .map(|&(x0, y0, x1, y1, f)| Edge {
                seg: Seg::line(Pt::new(x0, y0), Pt::new(x1, y1)),
                fill0: f,
                fill1: if f == 0 { 11 } else { 0 },
                stroke: 0,
            })
            .collect(),
    };
    let old = draw(&Map::default(), &oval(3849, 2512, 4918, 2977, 1, 0));
    let m = draw(&old, &new);
    assert!(m.check().is_empty());
    let f = m.faces();
    // In the band, and in the oval away from it.
    assert_eq!(ide_geom::ops::fill_at(&m, &f, (1136128.0, 818944.0)), 11);
    assert_eq!(
        ide_geom::ops::fill_at(&m, &f, (4384.0 * 256.0, 2600.0 * 256.0)),
        1
    );
}

/// Converting these drawings' strokes fills them (each once lost part of a stroke's fill).
#[test]
fn converting_these_lines_fills_them() {
    use ide_geom::outline::{Cap, Join, Style, convert};
    let cases = [
        (
            vec![
                oval(3849, 2512, 4918, 2977, 1, 0),
                line(712, 3156, 237, 1972, 1),
                oval(599, 3653, 2608, 5597, 1, 0),
                line(3985, 2995, 4891, 3403, 1),
            ],
            Style {
                width: 172.0,
                cap: Cap::Square,
                join: Join::Bevel,
            },
        ),
        (
            vec![
                oval(422, 3460, 973, 3935, 2, 2),
                rect(1201, 2758, 2665, 4486, 2, 0),
                oval(910, 2147, 1922, 2649, 3, 1),
            ],
            Style {
                width: 216.0,
                cap: Cap::Round,
                join: Join::Round,
            },
        ),
        (
            vec![
                line(140, 717, -540, -287, 2),
                line(3010, 2783, 3218, 3374, 2),
                line(167, 3375, -102, 4097, 1),
                oval(1505, 2956, 3420, 4227, 1, 2),
            ],
            Style {
                width: 394.0,
                cap: Cap::None,
                join: Join::Round,
            },
        ),
    ];
    for (shapes, style) in cases {
        let m = shapes.iter().fold(Map::default(), |m, s| draw(&m, s));
        let strokes: Vec<usize> = (0..m.edges.len())
            .filter(|&i| m.edges[i].stroke != 0)
            .collect();
        let out = convert(&m, &strokes, |s| Some((style, 10 + s)));
        let f = out.faces();
        for &i in &strokes {
            let p = m.edges[i].seg.eval(0.5);
            assert!(
                ide_geom::ops::fill_at(&out, &f, p) >= 10,
                "stroke {i} at {p:?}"
            );
        }
    }
}

/// Shapes off the twip grid (as files have them: half twips from legacy 5.5's own conversions, any
/// 1/256 twip after transforms) drawn over each other give the right fills.
#[test]
fn off_grid_drawing_gives_the_right_fills() {
    let mut r = Rng(0x2545_F491_4F6C_DD1D);
    for case in 0..cases(300) {
        let mut shapes = Vec::new();
        let mut drawn = Vec::new();
        for _ in 0..r.range(2, 6) {
            let (mut s, desc) = random_shape(&mut r);
            let (dx, dy) = if r.range(0, 2) == 0 {
                (128 * r.range(0, 2), 128 * r.range(0, 2))
            } else {
                (r.range(0, 256), r.range(0, 256))
            };
            for e in &mut s.edges {
                let mv = |p: ide_geom::Pt| ide_geom::Pt::new(p.x + dx, p.y + dy);
                e.seg.from = mv(e.seg.from);
                e.seg.to = mv(e.seg.to);
                e.seg.ctrl = e.seg.ctrl.map(mv);
            }
            drawn.push(format!("{desc} moved ({dx}, {dy})/256"));
            shapes.push(s);
        }
        let m = shapes.iter().fold(Map::default(), |m, s| draw(&m, s));
        let problems = m.check();
        assert!(
            problems.is_empty(),
            "case {case}: {:?}\nshapes: {}",
            problems.first(),
            drawn.join("; ")
        );
        check_fills(&mut r, case, &shapes, &drawn);
    }
}

/// Subselection: moving random vertices of random drawings (across other edges too) and
/// random curves' control points keeps the map valid.
#[test]
fn moving_vertices_keeps_the_map_valid() {
    use ide_geom::select::{move_control, move_vertex, vertices};
    let mut r = Rng(0x51A5_E1EC_7105_0001);
    for case in 0..cases(300) {
        let mut m = Map::default();
        let mut drawn = Vec::new();
        for _ in 0..r.range(1, 5) {
            let (s, desc) = random_shape(&mut r);
            drawn.push(desc);
            m = draw(&m, &s);
        }
        for step in 0..3 {
            let vs = vertices(&m);
            if vs.is_empty() {
                break;
            }
            let v = vs[r.range(0, vs.len() as i64) as usize];
            let to = ide_geom::Pt::twips(
                v.x / 256 + r.range(-1500, 1500),
                v.y / 256 + r.range(-1500, 1500),
            );
            let curves: Vec<usize> = (0..m.edges.len())
                .filter(|&i| m.edges[i].seg.ctrl.is_some())
                .collect();
            let (next, what) = if !curves.is_empty() && r.range(0, 3) == 0 {
                // A handle dragged from where it is (a control point flung far from its
                // curve makes needle-thin loops below the arrangement's 3-twip grain).
                let i = curves[r.range(0, curves.len() as i64) as usize];
                let c = m.edges[i].seg.ctrl.unwrap_or(v);
                let to = ide_geom::Pt::twips(
                    c.x / 256 + r.range(-800, 800),
                    c.y / 256 + r.range(-800, 800),
                );
                (
                    move_control(&m, i, to),
                    format!("control of edge {i} to {to:?}"),
                )
            } else {
                (move_vertex(&m, v, to), format!("vertex {v:?} to {to:?}"))
            };
            let problems = next.check();
            // DUMP_MOVE=DIR: the failing case's edges, as DIR/move_case.txt.
            if let Some(dir) = std::env::var_os("DUMP_MOVE").filter(|_| !problems.is_empty()) {
                let f = |p: ide_geom::Pt| format!("{} {}", p.x, p.y);
                let mut out = String::new();
                for e in &m.edges {
                    out += &format!(
                        "E {} {} {} {} {} {}\n",
                        f(e.seg.from),
                        e.seg.ctrl.map_or("-".into(), f),
                        f(e.seg.to),
                        e.fill0,
                        e.fill1,
                        e.stroke
                    );
                }
                out += &format!("W {what}\n");
                std::fs::write(std::path::Path::new(&dir).join("move_case.txt"), out).unwrap();
            }
            assert!(
                problems.is_empty(),
                "case {case}, step {step} ({what}): {:?}\nshapes: {}",
                problems.first(),
                drawn.join("; ")
            );
            m = next;
        }
    }
}
