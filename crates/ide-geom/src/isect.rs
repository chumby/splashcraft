//! Where two segments meet.
//!
//! Lines against lines are solved directly. Anything with a curve is found by subdividing
//! both segments until their pieces are smaller than [`TOL`], then meeting the pieces'
//! chords; nearby answers are merged. Collinear overlaps of lines give their overlap's ends.

use crate::seg::Seg;

/// Size (in [`crate::seg::Pt`] units, 1/256 twip) below which a curve piece counts as
/// straight: 1/16 twip.
pub const TOL: f64 = 16.0;

/// Segments closer than this (1/256 twip) between two meeting points are touching all the
/// way: half a twip.
const TANGENT: f64 = 128.0;

/// A meeting point: the parameter on each segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub ta: f64,
    pub tb: f64,
}

/// The parameters (on `a`, on `b`) where the segments meet, in order along `a`.
pub fn intersect(a: &Seg, b: &Seg) -> Vec<Hit> {
    // The same segment twice meets itself everywhere: no crossings (callers merge the two).
    // Subdividing it would find thousands of "crossings" down to the tolerance.
    if a == b || *a == b.reversed() {
        return Vec::new();
    }
    let (ba, bb) = (a.hull_box(), b.hull_box());
    if ba.2 < bb.0 || bb.2 < ba.0 || ba.3 < bb.1 || bb.3 < ba.1 {
        return Vec::new();
    }
    let mut hits = match (a.ctrl, b.ctrl) {
        (None, None) => line_line(a, b),
        _ => {
            let mut out = Vec::new();
            subdivide(a, (0.0, 1.0), b, (0.0, 1.0), 0, &mut out);
            out
        }
    };
    hits.sort_by(|x, y| x.ta.partial_cmp(&y.ta).unwrap_or(std::cmp::Ordering::Equal));
    // Merge answers closer than the tolerance along both segments. Along a run of answers
    // where the segments stay together (touching, or crossing twice within a sliver), keep
    // the run's first and last: splitting both segments there makes the pieces between
    // them coincide, and the caller merges those into one edge.
    let mut merged: Vec<Hit> = Vec::new();
    let mut in_run = false;
    for h in hits {
        if let Some(last) = merged.last().copied() {
            let close = dist(a.eval(last.ta), a.eval(h.ta)) < 4.0 * TOL
                && dist(b.eval(last.tb), b.eval(h.tb)) < 4.0 * TOL;
            if close {
                continue;
            }
            // (Lines against lines are exact: their overlaps keep both ends.)
            let curved = a.ctrl.is_some() || b.ctrl.is_some();
            let together = curved
                && (1..4).all(|k| {
                    let f = k as f64 / 4.0;
                    let (ta, tb) = (
                        last.ta + (h.ta - last.ta) * f,
                        last.tb + (h.tb - last.tb) * f,
                    );
                    dist(a.eval(ta), b.eval(tb)) < TANGENT
                });
            if together && in_run {
                // Extend the run: its last answer moves on.
                *merged.last_mut().expect("last") = h;
                continue;
            }
            in_run = together;
        }
        merged.push(h);
    }
    merged
}

fn dist(p: (f64, f64), q: (f64, f64)) -> f64 {
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

/// Two straight lines (exact orientation tests on the integer points).
fn line_line(a: &Seg, b: &Seg) -> Vec<Hit> {
    let o = |p: crate::Pt, q: crate::Pt, r: crate::Pt| {
        let v = i128::from(q.x - p.x) * i128::from(r.y - p.y)
            - i128::from(q.y - p.y) * i128::from(r.x - p.x);
        v.signum()
    };
    let (p, q, r, s) = (a.from, a.to, b.from, b.to);
    let (d1, d2) = (o(p, q, r), o(p, q, s));
    let (d3, d4) = (o(r, s, p), o(r, s, q));
    if d1 == 0 && d2 == 0 {
        // Collinear: the overlap's ends, if any.
        let (pa, qa) = (p.f(), q.f());
        let d = (qa.0 - pa.0, qa.1 - pa.1);
        let len2 = d.0 * d.0 + d.1 * d.1;
        let (rb, sb) = (r.f(), s.f());
        let db = (sb.0 - rb.0, sb.1 - rb.1);
        let lenb2 = db.0 * db.0 + db.1 * db.1;
        if len2 == 0.0 || lenb2 == 0.0 {
            return Vec::new();
        }
        let on_a = |x: (f64, f64)| ((x.0 - pa.0) * d.0 + (x.1 - pa.1) * d.1) / len2;
        let on_b = |x: (f64, f64)| ((x.0 - rb.0) * db.0 + (x.1 - rb.1) * db.1) / lenb2;
        let mut hits = Vec::new();
        for (x, ta) in [(rb, on_a(rb)), (sb, on_a(sb))] {
            if (0.0..=1.0).contains(&ta) {
                hits.push(Hit { ta, tb: on_b(x) });
            }
        }
        for (x, tb) in [(pa, on_b(pa)), (qa, on_b(qa))] {
            if (0.0..=1.0).contains(&tb) {
                hits.push(Hit { ta: on_a(x), tb });
            }
        }
        return hits;
    }
    if d1 * d2 > 0 || d3 * d4 > 0 {
        return Vec::new();
    }
    let (pa, qa, rb, sb) = (p.f(), q.f(), r.f(), s.f());
    let da = (qa.0 - pa.0, qa.1 - pa.1);
    let db = (sb.0 - rb.0, sb.1 - rb.1);
    let den = cross(da, db);
    if den == 0.0 {
        return Vec::new();
    }
    let w = (rb.0 - pa.0, rb.1 - pa.1);
    let ta = cross(w, db) / den;
    let tb = cross(w, da) / den;
    vec![Hit {
        ta: ta.clamp(0.0, 1.0),
        tb: tb.clamp(0.0, 1.0),
    }]
}

/// The piece of `s` between parameters `t0` and `t1`, as control points.
fn piece(s: &Seg, (t0, t1): (f64, f64)) -> [(f64, f64); 3] {
    let p0 = s.eval(t0);
    let p2 = s.eval(t1);
    let c = match s.ctrl {
        None => ((p0.0 + p2.0) / 2.0, (p0.1 + p2.1) / 2.0),
        Some(c) => {
            // The control point of a sub-curve of a quadratic: blossom at (t0, t1).
            let (a, b, c) = (s.from.f(), s.to.f(), c.f());
            let bl = |u: f64, v: f64| {
                let w = (1.0 - u) * (1.0 - v);
                let m = u * (1.0 - v) + v * (1.0 - u);
                let z = u * v;
                (w * a.0 + m * c.0 + z * b.0, w * a.1 + m * c.1 + z * b.1)
            };
            bl(t0, t1)
        }
    };
    [p0, c, p2]
}

fn bbox(p: &[(f64, f64); 3]) -> (f64, f64, f64, f64) {
    let xs = [p[0].0, p[1].0, p[2].0];
    let ys = [p[0].1, p[1].1, p[2].1];
    let mn = |v: [f64; 3]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let mx = |v: [f64; 3]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (mn(xs), mn(ys), mx(xs), mx(ys))
}

fn subdivide(a: &Seg, ra: (f64, f64), b: &Seg, rb: (f64, f64), depth: u32, out: &mut Vec<Hit>) {
    let (pa, pb) = (piece(a, ra), piece(b, rb));
    let (ba, bb) = (bbox(&pa), bbox(&pb));
    if ba.2 < bb.0 || bb.2 < ba.0 || ba.3 < bb.1 || bb.3 < ba.1 {
        return;
    }
    let size = |b: (f64, f64, f64, f64)| (b.2 - b.0).max(b.3 - b.1);
    let (sa, sb) = (size(ba), size(bb));
    if (sa <= TOL && sb <= TOL) || depth > 48 {
        // Meet the chords; pieces whose chords don't cross only came close.
        let da = (pa[2].0 - pa[0].0, pa[2].1 - pa[0].1);
        let db = (pb[2].0 - pb[0].0, pb[2].1 - pb[0].1);
        let den = cross(da, db);
        let w = (pb[0].0 - pa[0].0, pb[0].1 - pa[0].1);
        let (ua, ub) = if den.abs() < 1e-9 {
            // Parallel chords: a hit only if they lie on one line.
            if cross(w, da).abs() > TOL * (da.0.hypot(da.1)).max(1.0) {
                return;
            }
            (0.5, 0.5)
        } else {
            (cross(w, db) / den, cross(w, da) / den)
        };
        let slack = 1e-6;
        if !(-slack..=1.0 + slack).contains(&ua) || !(-slack..=1.0 + slack).contains(&ub) {
            return;
        }
        let (ua, ub) = (ua.clamp(0.0, 1.0), ub.clamp(0.0, 1.0));
        out.push(Hit {
            ta: ra.0 + (ra.1 - ra.0) * ua,
            tb: rb.0 + (rb.1 - rb.0) * ub,
        });
        return;
    }
    // Split the larger piece.
    if sa >= sb {
        let m = (ra.0 + ra.1) / 2.0;
        subdivide(a, (ra.0, m), b, rb, depth + 1, out);
        subdivide(a, (m, ra.1), b, rb, depth + 1, out);
    } else {
        let m = (rb.0 + rb.1) / 2.0;
        subdivide(a, ra, b, (rb.0, m), depth + 1, out);
        subdivide(a, ra, b, (m, rb.1), depth + 1, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pt;

    #[test]
    fn crossing_lines() {
        let a = Seg::line(Pt::new(0, 0), Pt::new(1000, 1000));
        let b = Seg::line(Pt::new(0, 1000), Pt::new(1000, 0));
        let h = intersect(&a, &b);
        assert_eq!(h.len(), 1);
        assert!((h[0].ta - 0.5).abs() < 1e-12 && (h[0].tb - 0.5).abs() < 1e-12);
        // Touching at an end.
        let c = Seg::line(Pt::new(1000, 1000), Pt::new(2000, 0));
        assert_eq!(intersect(&a, &c), vec![Hit { ta: 1.0, tb: 0.0 }]);
        // Apart.
        let d = Seg::line(Pt::new(0, 2000), Pt::new(1000, 3000));
        assert!(intersect(&a, &d).is_empty());
    }

    #[test]
    fn line_through_a_curve_meets_it_twice() {
        // A curve from (0,0) bulging down to y = 500 at x = 1000, ending at (2000, 0).
        let c = Seg::quad(Pt::new(0, 0), Pt::new(1000, 1000), Pt::new(2000, 0));
        let l = Seg::line(Pt::new(-100, 250), Pt::new(2100, 250));
        let h = intersect(&c, &l);
        assert_eq!(h.len(), 2, "{h:?}");
        for x in &h {
            let p = c.eval(x.ta);
            assert!((p.1 - 250.0).abs() < 2.0 * TOL, "{p:?}");
        }
    }

    #[test]
    fn two_curves() {
        let a = Seg::quad(Pt::new(0, 0), Pt::new(1000, 2000), Pt::new(2000, 0));
        let b = Seg::quad(Pt::new(0, 1000), Pt::new(1000, -1000), Pt::new(2000, 1000));
        let h = intersect(&a, &b);
        assert_eq!(h.len(), 2, "{h:?}");
        for x in &h {
            assert!(dist(a.eval(x.ta), b.eval(x.tb)) < 2.0 * TOL);
        }
    }
}
