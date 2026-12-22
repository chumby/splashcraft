//! The Pen tool's paths: anchor points with optional Bézier handles, as legacy 5.5's Pen makes them
//! (a click is a corner point, a drag pulls out a smooth point's handles).
//!
//! Between two anchors the path is a straight line if neither has a handle on that side,
//! otherwise a cubic Bézier, which is approximated by quadratic curves (FLA shapes have
//! only quadratics). Points are in twips; results are snapped to whole twips.

use crate::map::{Edge, Map};
use crate::seg::{Pt, Seg};

type P = (f64, f64);

/// A straight line or cubic (start, control points, end).
type Piece = (P, Option<(P, P)>, P);

/// One anchor of a pen path. Handles are absolute points (twips); `None` means the
/// handle sits on the anchor (a corner on that side).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Anchor {
    pub p: P,
    /// The handle controlling the segment arriving at this anchor.
    pub cin: Option<P>,
    /// The handle controlling the segment leaving this anchor.
    pub cout: Option<P>,
}

impl Anchor {
    pub fn corner(p: P) -> Self {
        Self {
            p,
            cin: None,
            cout: None,
        }
    }

    /// A smooth anchor whose outgoing handle is at `h` (the incoming one mirrors it).
    pub fn smooth(p: P, h: P) -> Self {
        Self {
            p,
            cin: Some((2.0 * p.0 - h.0, 2.0 * p.1 - h.1)),
            cout: Some(h),
        }
    }
}

/// A cubic from `a` to `b` (`None`: a straight line).
fn piece(a: &Anchor, b: &Anchor) -> Piece {
    match (a.cout, b.cin) {
        (None, None) => (a.p, None, b.p),
        (c1, c2) => (a.p, Some((c1.unwrap_or(a.p), c2.unwrap_or(b.p))), b.p),
    }
}

/// The path's pieces: straight lines and cubics, closing back to the start if `closed`.
fn pieces(anchors: &[Anchor], closed: bool) -> Vec<Piece> {
    let mut out: Vec<_> = anchors.windows(2).map(|w| piece(&w[0], &w[1])).collect();
    if closed && anchors.len() > 1 {
        out.push(piece(&anchors[anchors.len() - 1], &anchors[0]));
    }
    out
}

fn cubic_at(p0: P, c1: P, c2: P, p3: P, t: f64) -> P {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * p0.0 + b * c1.0 + c * c2.0 + d * p3.0,
        a * p0.1 + b * c1.1 + c * c2.1 + d * p3.1,
    )
}

/// Splits a cubic at `t`.
fn split(p0: P, c1: P, c2: P, p3: P, t: f64) -> ([P; 4], [P; 4]) {
    let l = |a: P, b: P| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let (ab, bc, cd) = (l(p0, c1), l(c1, c2), l(c2, p3));
    let (abc, bcd) = (l(ab, bc), l(bc, cd));
    let m = l(abc, bcd);
    ([p0, ab, abc, m], [m, bcd, cd, p3])
}

/// A cubic as quadratics within `tol` twips of it: each quadratic's control point is
/// `(3(c1 + c2) − (p0 + p3)) / 4`, whose error is at most √3/36 · |p3 − 3c2 + 3c1 − p0|.
fn cubic_to_quads(c: [P; 4], tol: f64, depth: u32, out: &mut Vec<(P, P, P)>) {
    let [p0, c1, c2, p3] = c;
    let d = (
        p3.0 - 3.0 * c2.0 + 3.0 * c1.0 - p0.0,
        p3.1 - 3.0 * c2.1 + 3.0 * c1.1 - p0.1,
    );
    let err = 3f64.sqrt() / 36.0 * d.0.hypot(d.1);
    // Also split curves that turn a long way: one quadratic can't follow an S or a loop.
    let turn = {
        let t0 = (c1.0 - p0.0, c1.1 - p0.1);
        let t1 = (p3.0 - c2.0, p3.1 - c2.1);
        let cross = t0.0 * t1.1 - t0.1 * t1.0;
        let dot = t0.0 * t1.0 + t0.1 * t1.1;
        cross.atan2(dot).abs()
    };
    let inflected = {
        // Control points on both sides of the chord: an S curve.
        let ch = (p3.0 - p0.0, p3.1 - p0.1);
        let side = |q: P| ch.0 * (q.1 - p0.1) - ch.1 * (q.0 - p0.0);
        side(c1) * side(c2) < 0.0
    };
    if depth < 12 && (err > tol || turn > std::f64::consts::FRAC_PI_2 || inflected) {
        let (a, b) = split(p0, c1, c2, p3, 0.5);
        cubic_to_quads(a, tol, depth + 1, out);
        cubic_to_quads(b, tol, depth + 1, out);
        return;
    }
    let q = (
        (3.0 * (c1.0 + c2.0) - p0.0 - p3.0) / 4.0,
        (3.0 * (c1.1 + c2.1) - p0.1 - p3.1) / 4.0,
    );
    out.push((p0, q, p3));
}

fn tw(p: P) -> Pt {
    Pt::twips(p.0.round() as i64, p.1.round() as i64)
}

/// The path as segments within `tol` twips of the curves, snapped to whole twips.
pub fn segments(anchors: &[Anchor], closed: bool, tol: f64) -> Vec<Seg> {
    traced(anchors, closed, tol)
        .into_iter()
        .flat_map(|(_, segs)| segs)
        .collect()
}

/// A cubic (twips) as quadratics within `tol` twips, snapped to whole twips; pieces whose
/// control point falls on the chord become lines.
pub fn cubic_segs(c: [P; 4], tol: f64) -> Vec<Seg> {
    let mut qs = Vec::new();
    cubic_to_quads(c, tol.max(0.5), 0, &mut qs);
    let mut segs = Vec::new();
    for (p0, q, p1) in qs {
        let (f, t, c) = (tw(p0), tw(p1), tw(q));
        // A control point on the chord is a straight line.
        let (d1, d2) = ((c.x - f.x, c.y - f.y), (t.x - f.x, t.y - f.y));
        let straight = (d1.0 as i128 * d2.1 as i128 - d1.1 as i128 * d2.0 as i128) == 0;
        segs.push(if straight || c == f || c == t {
            Seg::line(f, t)
        } else {
            Seg::quad(f, c, t)
        });
    }
    segs.retain(|s| !s.is_degenerate());
    segs
}

/// A cubic (twips) as legacy 5.5's Subselection tool approximates it after an edit: the halves at t
/// = ½, each one quadratic whose control point is where its end tangents cross. A half whose
/// tangents don't cross ahead of it (an S bend) is halved again; a straight one is a line. Snapped
/// to whole twips.
pub fn legacy_cubic_segs(c: [P; 4]) -> Vec<Seg> {
    fn half(c: [P; 4], a: f64, b: f64) -> [P; 4] {
        // The cubic over [a, b] by blossoming.
        let bl = |t: [f64; 3]| {
            let mut q = c.to_vec();
            for &u in &t {
                q = q
                    .windows(2)
                    .map(|w| {
                        (
                            w[0].0 + (w[1].0 - w[0].0) * u,
                            w[0].1 + (w[1].1 - w[0].1) * u,
                        )
                    })
                    .collect();
            }
            q[0]
        };
        [bl([a, a, a]), bl([a, a, b]), bl([a, b, b]), bl([b, b, b])]
    }
    fn quad(c: [P; 4], depth: u32, out: &mut Vec<(P, Option<P>, P)>) {
        let [p0, c1, c2, p3] = c;
        let dir = |a: P, b: P| (b.0 - a.0, b.1 - a.1);
        let small = |d: P| d.0.hypot(d.1) < 1e-6;
        let d0 = if small(dir(p0, c1)) {
            dir(p0, c2)
        } else {
            dir(p0, c1)
        };
        let d1 = if small(dir(c2, p3)) {
            dir(c1, p3)
        } else {
            dir(c2, p3)
        };
        let cross = d0.0 * d1.1 - d0.1 * d1.0;
        let chord = dir(p0, p3);
        // Straight: the control points on the chord.
        let off = |q: P| (dir(p0, q).0 * chord.1 - dir(p0, q).1 * chord.0).abs();
        if off(c1) < 1e-6 * (1.0 + chord.0.hypot(chord.1)).powi(2)
            && off(c2) < 1e-6 * (1.0 + chord.0.hypot(chord.1)).powi(2)
        {
            out.push((p0, None, p3));
            return;
        }
        let t = if cross.abs() > 1e-9 {
            (chord.0 * d1.1 - chord.1 * d1.0) / cross
        } else {
            -1.0
        };
        // A crossing far off (nearly parallel tangents) is no use as a control point.
        let len = chord.0.hypot(chord.1);
        let t = if t.is_finite() && (d0.0 * t).hypot(d0.1 * t) <= 2.0 * len.max(1.0) {
            t
        } else {
            -1.0
        };
        if t <= 0.0 && depth < 4 {
            quad(half(c, 0.0, 0.5), depth + 1, out);
            quad(half(c, 0.5, 1.0), depth + 1, out);
            return;
        }
        let q = if t > 0.0 {
            (p0.0 + d0.0 * t, p0.1 + d0.1 * t)
        } else {
            ((c1.0 + c2.0) / 2.0, (c1.1 + c2.1) / 2.0)
        };
        out.push((p0, Some(q), p3));
    }
    let mut qs = Vec::new();
    quad(half(c, 0.0, 0.5), 1, &mut qs);
    quad(half(c, 0.5, 1.0), 1, &mut qs);
    let mut segs = Vec::new();
    for (a, q, b) in qs {
        let (f, t) = (tw(a), tw(b));
        match q.map(tw) {
            Some(c) if c != f && c != t => {
                let (d1, d2) = ((c.x - f.x, c.y - f.y), (t.x - f.x, t.y - f.y));
                if (d1.0 as i128 * d2.1 as i128 - d1.1 as i128 * d2.0 as i128) == 0 {
                    segs.push(Seg::line(f, t));
                } else {
                    segs.push(Seg::quad(f, c, t));
                }
            }
            _ => segs.push(Seg::line(f, t)),
        }
    }
    segs.retain(|s| !s.is_degenerate());
    // A straight cubic: one line, as legacy 5.5 writes one.
    if segs.iter().all(|s| s.ctrl.is_none()) && !segs.is_empty() {
        let (a, b) = (segs[0].from, segs[segs.len() - 1].to);
        let all_on = segs.iter().all(|s| {
            let (d1, d2) = ((s.to.x - a.x, s.to.y - a.y), (b.x - a.x, b.y - a.y));
            d1.0 as i128 * d2.1 as i128 == d1.1 as i128 * d2.0 as i128
        });
        if all_on {
            return vec![Seg::line(a, b)];
        }
    }
    segs
}

/// Legacy 5.5's cubic source record for the cubic `c` (twips; rounded to whole twips) standing
/// behind `segs` (see `ide_xfl::cubics`).
pub fn record(c: [P; 4], segs: &[Seg]) -> ide_xfl::cubics::Record {
    use ide_xfl::cubics::{Piece, Record};
    use ide_xfl::edges::Coord;
    let pc = |p: Pt| (Coord(p.x as i32), Coord(p.y as i32));
    let ct = |p: P| pc(tw(p));
    let mut pieces = vec![Piece {
        kind: 'q',
        points: vec![segs.first().map_or(ct(c[0]), |s| pc(s.from))],
    }];
    for s in segs {
        if let Some(q) = s.ctrl {
            pieces.push(Piece {
                kind: 'Q',
                points: vec![pc(q)],
            });
            pieces.push(Piece {
                kind: 'q',
                points: vec![pc(s.to)],
            });
        } else {
            // Lines: further points on the same `q`.
            let last = pieces.last_mut().unwrap();
            if last.kind == 'q' {
                last.points.push(pc(s.to));
            } else {
                pieces.push(Piece {
                    kind: 'q',
                    points: vec![pc(s.to)],
                });
            }
        }
    }
    Record {
        start: ct(c[0]),
        start_mark: None,
        cubic: vec![ct(c[1]), ct(c[2]), ct(c[3])],
        pieces,
        end_mark: None,
    }
}

/// Each piece of the path (corner to corner a line, else a cubic) with the segments standing
/// in for it.
fn traced(anchors: &[Anchor], closed: bool, tol: f64) -> Vec<(Piece, Vec<Seg>)> {
    let tol = tol.max(0.5);
    let mut out = Vec::new();
    for (a, c, b) in pieces(anchors, closed) {
        let segs = match c {
            None => {
                let mut v = vec![Seg::line(tw(a), tw(b))];
                v.retain(|s| !s.is_degenerate());
                v
            }
            Some((c1, c2)) => cubic_segs([a, c1, c2, b], tol),
        };
        if !segs.is_empty() {
            out.push(((a, c, b), segs));
        }
    }
    out
}

/// The path's cubic source as legacy 5.5 keeps it (`<Edge cubics>` records, see `ide_xfl::cubics`):
/// per piece, the cubic in whole twips (a line as a cubic with its control points on its ends, as
/// legacy 5.5 writes one) and the segments of [`segments`] standing in for it. Legacy 5.5's
/// Subselection tool then shows and edits the pen's handles.
pub fn cubic_records(anchors: &[Anchor], closed: bool, tol: f64) -> Vec<ide_xfl::cubics::Record> {
    let closed = closed && anchors.len() > 2;
    traced(anchors, closed, tol)
        .into_iter()
        .map(|((a, h, b), segs)| {
            let (c1, c2) = h.unwrap_or((a, b));
            record([a, c1, c2, b], &segs)
        })
        .collect()
}

/// The path flattened (unsnapped), for deciding which areas a closed path encloses.
fn flatten(anchors: &[Anchor], closed: bool) -> Vec<P> {
    let mut out = Vec::new();
    for (a, c, b) in pieces(anchors, closed) {
        if out.is_empty() {
            out.push(a);
        }
        match c {
            None => out.push(b),
            Some((c1, c2)) => {
                for i in 1..=32 {
                    out.push(cubic_at(a, c1, c2, b, i as f64 / 32.0));
                }
            }
        }
    }
    out
}

/// Nonzero winding of a closed polygon around `p`.
fn winding(poly: &[P], p: P) -> i32 {
    let mut w = 0;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let cross = (b.0 - a.0) * (p.1 - a.1) - (p.0 - a.0) * (b.1 - a.1);
        if a.1 <= p.1 {
            if b.1 > p.1 && cross > 0.0 {
                w += 1;
            }
        } else if b.1 <= p.1 && cross < 0.0 {
            w -= 1;
        }
    }
    w
}

/// The shape a pen path makes: its segments with stroke `stroke`, and, if `closed` and
/// `fill` is not 0, the area it encloses (nonzero winding) filled with `fill`. Fill 1 /
/// stroke 1 conventionally stand for the toolbar's (see `ide_command::draw_on_frame`).
pub fn shape(anchors: &[Anchor], closed: bool, tol: f64, fill: u32, stroke: u32) -> Map {
    let closed = closed && anchors.len() > 2;
    let segs = segments(anchors, closed, tol);
    if segs.is_empty() {
        return Map::default();
    }
    let edges: Vec<Edge> = segs
        .into_iter()
        .map(|seg| Edge {
            seg,
            fill0: 0,
            fill1: 0,
            stroke,
        })
        .collect();
    if !closed || fill == 0 {
        if stroke == 0 {
            return Map::default();
        }
        return Map { edges };
    }
    // In edge units, as the vote's points are.
    let k = crate::seg::PER_TWIP as f64;
    let poly: Vec<P> = flatten(anchors, true)
        .into_iter()
        .map(|p| (p.0 * k, p.1 * k))
        .collect();
    crate::ops::fill_arrangement(&edges, |p| winding(&poly, p) != 0, fill)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::fill_at;

    #[test]
    fn corners_make_straight_lines() {
        let a = [
            Anchor::corner((0.0, 0.0)),
            Anchor::corner((2000.0, 0.0)),
            Anchor::corner((2000.0, 1000.0)),
        ];
        let segs = segments(&a, false, 20.0);
        assert_eq!(segs.len(), 2);
        assert!(segs.iter().all(|s| s.ctrl.is_none()));
        assert_eq!(segments(&a, true, 20.0).len(), 3);
    }

    #[test]
    fn a_smooth_curve_stays_close_to_the_cubic() {
        let a = [
            Anchor {
                cout: Some((0.0, -3000.0)),
                ..Anchor::corner((0.0, 0.0))
            },
            Anchor {
                cin: Some((4000.0, 3000.0)),
                ..Anchor::corner((4000.0, 0.0))
            },
        ];
        let tol = 10.0;
        let segs = segments(&a, false, tol);
        assert!(segs.len() > 1, "an S curve needs several quadratics");
        // Every point of the quadratics is near the cubic.
        let cub: Vec<P> = (0..=400)
            .map(|i| {
                cubic_at(
                    (0.0, 0.0),
                    (0.0, -3000.0),
                    (4000.0, 3000.0),
                    (4000.0, 0.0),
                    i as f64 / 400.0,
                )
            })
            .collect();
        let k = crate::seg::PER_TWIP as f64;
        for s in &segs {
            for i in 0..=20 {
                let (x, y) = s.eval(i as f64 / 20.0);
                let d = cub
                    .iter()
                    .map(|c| (c.0 - x / k).hypot(c.1 - y / k))
                    .fold(f64::MAX, f64::min);
                assert!(d < tol + 2.0, "{d}");
            }
        }
        // Joined end to end.
        for w in segs.windows(2) {
            assert_eq!(w[0].to, w[1].from);
        }
    }

    #[test]
    fn a_closed_path_is_filled_inside() {
        let a = [
            Anchor::corner((0.0, 0.0)),
            Anchor::smooth((2000.0, 0.0), (2600.0, 600.0)),
            Anchor::corner((2000.0, 2000.0)),
            Anchor::corner((0.0, 2000.0)),
        ];
        let m = shape(&a, true, 10.0, 1, 1);
        assert!(m.check().is_empty(), "{:?}", m.check());
        let f = m.faces();
        let k = crate::seg::PER_TWIP as f64;
        assert_eq!(fill_at(&m, &f, (1000.0 * k, 1000.0 * k)), 1);
        assert_eq!(fill_at(&m, &f, (-500.0 * k, 1000.0 * k)), 0);
        assert!(m.edges.iter().all(|e| e.stroke == 1));
        // Open, it is only a stroke.
        let open = shape(&a, false, 10.0, 1, 1);
        assert!(open.edges.iter().all(|e| e.fill0 == 0 && e.fill1 == 0));
    }

    #[test]
    fn a_figure_eight_fills_both_loops() {
        // A bow tie: the sides cross in the middle.
        let a = [
            Anchor::corner((0.0, 0.0)),
            Anchor::corner((2000.0, 2000.0)),
            Anchor::corner((2000.0, 0.0)),
            Anchor::corner((0.0, 2000.0)),
        ];
        let m = shape(&a, true, 10.0, 1, 0);
        assert!(m.check().is_empty(), "{:?}", m.check());
        let f = m.faces();
        let k = crate::seg::PER_TWIP as f64;
        assert_eq!(fill_at(&m, &f, (300.0 * k, 1000.0 * k)), 1);
        assert_eq!(fill_at(&m, &f, (1700.0 * k, 1000.0 * k)), 1);
        assert_eq!(fill_at(&m, &f, (1000.0 * k, 300.0 * k)), 0);
    }
}
