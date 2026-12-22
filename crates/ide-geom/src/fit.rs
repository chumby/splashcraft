//! Freehand input to edges, for the Pencil and Brush.
//!
//! - [`straighten`]: the path simplified to straight lines (Douglas–Peucker).
//! - [`smooth`]: quadratic curves whose control points lie where the path's tangents at
//!   their ends meet (so they join smoothly), split at corners and wherever the error
//!   exceeds the tolerance.
//!
//! Points and tolerances are in twips; results are snapped to whole twips.

use crate::seg::{PER_TWIP, Pt, Seg};

type P = (f64, f64);

fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

fn len(a: P) -> f64 {
    a.0.hypot(a.1)
}

fn tw(p: P) -> Pt {
    Pt::twips(p.0.round() as i64, p.1.round() as i64)
}

/// Points without consecutive duplicates (closer than `min`).
fn dedup(points: &[P], min: f64) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_none_or(|&q| len(sub(p, q)) >= min) {
            out.push(p);
        }
    }
    if let (Some(&last), Some(&end)) = (out.last(), points.last())
        && last != end
    {
        out.push(end);
    }
    out
}

/// Distance from `p` to the segment a–b.
fn seg_dist(p: P, a: P, b: P) -> f64 {
    let d = sub(b, a);
    let l2 = d.0 * d.0 + d.1 * d.1;
    if l2 == 0.0 {
        return len(sub(p, a));
    }
    let t = (((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / l2).clamp(0.0, 1.0);
    len(sub(p, (a.0 + d.0 * t, a.1 + d.1 * t)))
}

/// Douglas–Peucker: the indices of the points kept.
fn simplify(points: &[P], tol: f64) -> Vec<usize> {
    fn rec(pts: &[P], i: usize, j: usize, tol: f64, out: &mut Vec<usize>) {
        let (mut best, mut at) = (0.0, 0);
        for k in i + 1..j {
            let d = seg_dist(pts[k], pts[i], pts[j]);
            if d > best {
                best = d;
                at = k;
            }
        }
        if best > tol {
            rec(pts, i, at, tol, out);
            out.push(at);
            rec(pts, at, j, tol, out);
        }
    }
    if points.len() < 2 {
        return (0..points.len()).collect();
    }
    let mut out = vec![0];
    rec(points, 0, points.len() - 1, tol, &mut out);
    out.push(points.len() - 1);
    out
}

/// The path as straight lines within `tol` of it.
pub fn straighten(points: &[P], tol: f64) -> Vec<Seg> {
    let pts = dedup(points, 1.0);
    let keep = simplify(&pts, tol);
    keep.windows(2)
        .map(|w| Seg::line(tw(pts[w[0]]), tw(pts[w[1]])))
        .filter(|s| !s.is_degenerate())
        .collect()
}

/// Where the path turns by more than `angle` (radians) over a short stretch: indices.
fn corners(pts: &[P], angle: f64) -> Vec<usize> {
    let mut out = vec![0];
    for k in 1..pts.len().saturating_sub(1) {
        let (a, b) = (sub(pts[k], pts[k - 1]), sub(pts[k + 1], pts[k]));
        let (la, lb) = (len(a), len(b));
        if la == 0.0 || lb == 0.0 {
            continue;
        }
        let cos = (a.0 * b.0 + a.1 * b.1) / (la * lb);
        if cos < angle.cos() {
            out.push(k);
        }
    }
    out.push(pts.len() - 1);
    out.dedup();
    out
}

fn eval(a: P, c: P, b: P, t: f64) -> P {
    let u = 1.0 - t;
    (
        u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
        u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
    )
}

/// The unit direction of the path at index `k` of `pts`, from its neighbours (one-sided at
/// the ends of `lo..=hi`).
fn tangent(pts: &[P], k: usize, lo: usize, hi: usize) -> P {
    let w = 2;
    let a = pts[k.saturating_sub(w).max(lo)];
    let b = pts[(k + w).min(hi)];
    let d = sub(b, a);
    let l = len(d).max(1e-9);
    (d.0 / l, d.1 / l)
}

/// Fits runs of a path with quadratics joined smoothly.
struct Fitter<'a> {
    pts: &'a [P],
    /// The run being fitted (no corners inside): tangents are estimated within it.
    run: (usize, usize),
    tol: f64,
}

impl Fitter<'_> {
    /// Fits `pts[i..=j]` with quadratics that leave `pts[i]` along `ta` and arrive at
    /// `pts[j]` along `tb`: the control point is where those tangent lines meet, so
    /// neighbouring curves join smoothly. Splits where the error exceeds the tolerance (or
    /// the lines don't meet in front of the ends).
    fn fit(&self, (i, j): (usize, usize), (ta, tb): (P, P), depth: u32, out: &mut Vec<(P, P, P)>) {
        let (a, b) = (self.pts[i], self.pts[j]);
        let chord = len(sub(b, a));
        let line = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        if j <= i + 1 || chord < 1e-9 {
            out.push((a, line, b));
            return;
        }
        // a + s·ta = b − u·tb; parallel tangents: straight if the run is.
        let den = ta.0 * tb.1 - ta.1 * tb.0;
        let ctrl = if den.abs() < 1e-9 {
            None
        } else {
            let w = sub(b, a);
            let s = (w.0 * tb.1 - w.1 * tb.0) / den;
            let u = (ta.0 * w.1 - ta.1 * w.0) / den;
            (s > 0.0 && u > 0.0 && s < 2.0 * chord && u < 2.0 * chord)
                .then_some((a.0 + s * ta.0, a.1 + s * ta.1))
        };
        let c = ctrl.unwrap_or(line);
        // The error: each point's distance from the curve (as 32 chords).
        let samples: Vec<P> = (0..=32).map(|k| eval(a, c, b, k as f64 / 32.0)).collect();
        let err = |p: P| {
            samples
                .windows(2)
                .map(|w| seg_dist(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min)
        };
        let (mut worst, mut at) = (0.0, (i + j) / 2);
        for (k, &p) in self.pts.iter().enumerate().take(j).skip(i + 1) {
            let e = err(p);
            if e > worst {
                worst = e;
                at = k;
            }
        }
        let tol = self.tol;
        if (worst <= tol && (ctrl.is_some() || worst <= tol / 4.0)) || depth > 24 {
            out.push((a, c, b));
            return;
        }
        let tm = tangent(self.pts, at, self.run.0, self.run.1);
        self.fit((i, at), (ta, tm), depth + 1, out);
        self.fit((at, j), (tm, tb), depth + 1, out);
    }
}

/// The path as quadratic curves within `tol`, split where it turns sharply.
pub fn smooth(points: &[P], tol: f64) -> Vec<Seg> {
    smooth_corners(points, tol, tol)
}

/// As [`smooth`], corners found on the path simplified within `corner_tol` (smaller finds
/// only real turns on small shapes, where the path simplified within `tol` turns sharply
/// at every vertex).
pub fn smooth_corners(points: &[P], tol: f64, corner_tol: f64) -> Vec<Seg> {
    let pts = dedup(points, 1.0);
    if pts.len() < 2 {
        return Vec::new();
    }
    // Thin the input first: smoothing follows the shape, not the mouse's jitter.
    let keep = simplify(&pts, tol / 4.0);
    let thin: Vec<P> = keep.iter().map(|&i| pts[i]).collect();
    // Corners from a coarser outline, so jitter doesn't make them.
    let coarse = simplify(&thin, corner_tol);
    let at: Vec<P> = coarse.iter().map(|&i| thin[i]).collect();
    let cuts: Vec<usize> = corners(&at, 70f64.to_radians())
        .into_iter()
        .map(|k| coarse[k])
        .collect();
    let mut curves = Vec::new();
    for w in cuts.windows(2) {
        let (i, j) = (w[0], w[1]);
        let (ta, tb) = (tangent(&thin, i, i, j), tangent(&thin, j, i, j));
        let f = Fitter {
            pts: &thin,
            run: (i, j),
            tol,
        };
        f.fit((i, j), (ta, tb), 0, &mut curves);
    }
    curves
        .into_iter()
        .map(|(a, c, b)| {
            let (a, c, b) = (tw(a), tw(c), tw(b));
            // A control point on the chord is a straight line.
            let cross =
                (c.x - a.x) as f64 * (b.y - a.y) as f64 - (c.y - a.y) as f64 * (b.x - a.x) as f64;
            let l = ((b.x - a.x) as f64).hypot((b.y - a.y) as f64).max(1.0);
            if (cross / l).abs() < PER_TWIP as f64 / 2.0 {
                Seg::line(a, b)
            } else {
                Seg::quad(a, c, b)
            }
        })
        .filter(|s| !s.is_degenerate())
        .collect()
}

/// The Pencil's Straighten mode on a stroke no shape was recognized in: the stroke smoothed within
/// `smooth_tol`, and each curve that stays within `line_tol` of its chord made a line (legacy 5.5
/// keeps curves where the stroke curves and straightens the rest). `line_tol` 0 (Recognize lines
/// off) keeps the curves.
pub fn straighten_curves(points: &[P], line_tol: f64, smooth_tol: f64) -> Vec<Seg> {
    let segs: Vec<Seg> = smooth(points, smooth_tol)
        .into_iter()
        .map(|s| match s.ctrl {
            // A quadratic strays from its chord by half its control point's distance.
            Some(c) if line_tol > 0.0 => {
                let (a, b) = (s.from, s.to);
                let cross = (c.x - a.x) as f64 * (b.y - a.y) as f64
                    - (c.y - a.y) as f64 * (b.x - a.x) as f64;
                let l = ((b.x - a.x) as f64).hypot((b.y - a.y) as f64).max(1.0);
                let off = (cross / l).abs() / 2.0 / PER_TWIP as f64;
                if off <= line_tol { Seg::line(a, b) } else { s }
            }
            _ => s,
        })
        .collect();
    if line_tol <= 0.0 {
        return as_curves(segs);
    }
    // Lines in a row that stay within `line_tol` of one line become it.
    let mut out: Vec<Seg> = Vec::with_capacity(segs.len());
    for s in segs {
        if s.ctrl.is_none()
            && let Some(prev) = out.last_mut()
            && prev.ctrl.is_none()
            && prev.to == s.from
        {
            let f = |p: crate::seg::Pt| (p.x as f64, p.y as f64);
            let d = seg_dist(f(prev.to), f(prev.from), f(s.to)) / PER_TWIP as f64;
            if d <= line_tol {
                prev.to = s.to;
                continue;
            }
        }
        out.push(s);
    }
    out
}

/// Straight pieces as curves (the control point at their middle), as legacy 5.5's Pencil writes a
/// stroke it doesn't straighten: Straighten with Recognize lines off and Smooth mode gave
/// quadratics only.
pub fn as_curves(segs: Vec<Seg>) -> Vec<Seg> {
    segs.into_iter()
        .map(|s| match s.ctrl {
            None => Seg::quad(
                s.from,
                crate::seg::Pt {
                    x: (s.from.x + s.to.x).div_euclid(2),
                    y: (s.from.y + s.to.y).div_euclid(2),
                },
                s.to,
            ),
            Some(_) => s,
        })
        .collect()
}

/// Preferences ▸ Recognize shapes on a Pencil stroke in Straighten mode (`level` 1 strict, 2
/// normal, 3 tolerant; 0 off): a closed stroke (its ends close together for its size) with three or
/// four clear corners becomes a triangle or quadrilateral, any other closed stroke near enough to
/// an ellipse becomes one, in the box of its points. As legacy 5.5: an axis-aligned rectangle's
/// sides go to the mean of the stroke's sides, a side within a few degrees of level or upright is
/// made so (a triangle's apex near the middle of a level base goes to the middle), a tilted shape
/// keeps its corners; at Normal a ±10 % wobble and a pentagon are still ellipses, Strict refuses a
/// ±6 % one. Points in twips; `None` when nothing is recognized.
pub fn recognize(points: &[P], level: u8) -> Option<Vec<Seg>> {
    if level == 0 {
        return None;
    }
    let pts = dedup(points, 1.0);
    if pts.len() < 8 {
        return None;
    }
    let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &pts {
        (l, t, r, b) = (l.min(p.0), t.min(p.1), r.max(p.0), b.max(p.1));
    }
    let size = (r - l).max(b - t);
    // Too small to be a shape (ten screen pixels at 100 %).
    if size < 200.0 || (r - l).min(b - t) < size * 0.15 {
        return None;
    }
    let lv = usize::from(level.min(3)) - 1;
    // Closed: legacy 5.5 closed a gap of 15 % of the size at Normal, not one of 28 % even at
    // Tolerant.
    let (first, last) = (pts[0], pts[pts.len() - 1]);
    if len(sub(first, last)) > size * [0.12, 0.18, 0.22][lv] {
        return None;
    }
    let mut ring = pts.clone();
    ring.push(first);
    if let Some(p) = polygon(&ring, size) {
        return Some(p);
    }
    // An ellipse in the box: the stroke's mean distance from it, as a fraction of its radius
    // (legacy 5.5 at Normal: 9 % for a ±10 % wobble and for a pentagon; Strict refused 5 %).
    let (cx, cy, rx, ry) = ((l + r) / 2.0, (t + b) / 2.0, (r - l) / 2.0, (b - t) / 2.0);
    let dev = ring
        .iter()
        .map(|p| (((p.0 - cx) / rx).powi(2) + ((p.1 - cy) / ry).powi(2)).sqrt() - 1.0)
        .map(f64::abs)
        .sum::<f64>()
        / ring.len() as f64;
    if dev > [0.035, 0.12, 0.18][lv] {
        return None;
    }
    let tw = |v: f64| v.round() as i64;
    let m = crate::ops::oval(tw(l), tw(t), tw(r), tw(b), 0, 1);
    Some(m.edges.into_iter().map(|e| e.seg).collect())
}

/// A closed stroke's three or four corners as a triangle or quadrilateral (see
/// [`recognize`]), when every point lies near it.
fn polygon(ring: &[P], size: f64) -> Option<Vec<Seg>> {
    let tol = size * 0.08;
    let keep = simplify(ring, tol);
    // The corners: the kept points (the ring's start counted once) where it turns.
    let n = keep.len() - 1;
    let turn = |k: usize| {
        let (p, c, q) = (
            ring[keep[(k + n - 1) % n]],
            ring[keep[k % n]],
            ring[keep[(k + 1) % n]],
        );
        let (a, b) = (sub(c, p), sub(q, c));
        let cos = (a.0 * b.0 + a.1 * b.1) / (len(a) * len(b)).max(1e-9);
        cos.acos()
    };
    let corners: Vec<usize> = (0..n).filter(|&k| turn(k) > 25f64.to_radians()).collect();
    if !(3..=4).contains(&corners.len()) {
        return None;
    }
    let idx: Vec<usize> = corners.iter().map(|&k| keep[k]).collect();
    let mut c: Vec<P> = idx.iter().map(|&i| ring[i]).collect();
    // Each side's points: from its corner to the next, along the ring.
    let m = ring.len() - 1;
    let side = |k: usize| -> Vec<P> {
        let (i, j) = (idx[k], idx[(k + 1) % idx.len()]);
        let mut out = Vec::new();
        let mut a = i;
        loop {
            out.push(ring[a]);
            if a == j {
                break;
            }
            a = (a + 1) % m;
        }
        out
    };
    let near = |d: P, axis: usize| {
        let (along, across) = if axis == 0 { (d.0, d.1) } else { (d.1, d.0) };
        // Legacy 5.5 levelled a side sloping 0.5° and left one sloping 4.9°.
        across.abs() <= along.abs() * 3f64.to_radians().tan()
    };
    let k = c.len();
    if k == 4 {
        // An axis-aligned rectangle: each side at the mean of its points.
        let d: Vec<P> = (0..4).map(|i| sub(c[(i + 1) % 4], c[i])).collect();
        let aligned = (0..4).all(|i| near(d[i], i % 2)) || (0..4).all(|i| near(d[i], (i + 1) % 2));
        if aligned {
            let mean = |pts: &[P], axis: usize| {
                let v: Vec<f64> = pts
                    .iter()
                    .map(|p| if axis == 0 { p.0 } else { p.1 })
                    .collect();
                v.iter().sum::<f64>() / v.len() as f64
            };
            // Side i runs along x when it's near horizontal: its mean y places it.
            let pos: Vec<(usize, f64)> = (0..4)
                .map(|i| {
                    let across = if near(d[i], 0) { 1 } else { 0 };
                    (across, mean(&side(i), across))
                })
                .collect();
            for i in 0..4 {
                // Corner i+1 ends side i and starts side i+1.
                let (s0, s1) = (pos[i], pos[(i + 1) % 4]);
                let j = (i + 1) % 4;
                if s0.0 == 1 {
                    c[j] = (s1.1, s0.1);
                } else {
                    c[j] = (s0.1, s1.1);
                }
            }
        }
    } else {
        // A triangle: a near-level (or upright) side made so, from its first corner, and an
        // apex near the middle of it put there.
        for i in 0..3 {
            let (a, b2) = (c[i], c[(i + 1) % 3]);
            let d = sub(b2, a);
            let apex = (i + 2) % 3;
            for axis in 0..2 {
                if near(d, axis) {
                    let j = (i + 1) % 3;
                    if axis == 0 {
                        c[j].1 = c[i].1;
                    } else {
                        c[j].0 = c[i].0;
                    }
                    let (mid, at) = if axis == 0 {
                        ((c[i].0 + c[j].0) / 2.0, c[apex].0)
                    } else {
                        ((c[i].1 + c[j].1) / 2.0, c[apex].1)
                    };
                    if (mid - at).abs() <= size * 0.03 {
                        if axis == 0 {
                            c[apex].0 = mid;
                        } else {
                            c[apex].1 = mid;
                        }
                    }
                }
            }
        }
    }
    // Every point near the shape.
    let dist = |p: P| {
        (0..k)
            .map(|i| seg_dist(p, c[i], c[(i + 1) % k]))
            .fold(f64::MAX, f64::min)
    };
    if ring.iter().any(|&p| dist(p) > tol * 1.5) {
        return None;
    }
    Some(
        (0..k)
            .map(|i| Seg::line(tw(c[i]), tw(c[(i + 1) % k])))
            .filter(|s| !s.is_degenerate())
            .collect(),
    )
}

#[cfg(test)]
mod straighten_tests {
    use super::*;

    /// A wobbly straight stroke is one line; an arc keeps its curves.
    #[test]
    fn lines_and_curves() {
        let wobbly: Vec<P> = (0..=40)
            .map(|i| (i as f64 * 100.0, if i % 2 == 0 { 0.0 } else { 15.0 }))
            .collect();
        let s = straighten_curves(&wobbly, 60.0, 60.0);
        assert_eq!(s.len(), 1, "{s:?}");
        assert!(s[0].ctrl.is_none());
        let arc: Vec<P> = (0..=40)
            .map(|i| {
                let a = std::f64::consts::PI * i as f64 / 40.0;
                (2000.0 * a.cos(), 2000.0 * a.sin())
            })
            .collect();
        let s = straighten_curves(&arc, 60.0, 60.0);
        assert!(s.iter().any(|s| s.ctrl.is_some()), "{s:?}");
        // Recognize lines off: the smoothed pieces as they are, all curves.
        assert_eq!(
            straighten_curves(&arc, 0.0, 60.0),
            as_curves(smooth(&arc, 60.0))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wobbly_line_straightens() {
        let pts: Vec<P> = (0..=100)
            .map(|i| (i as f64 * 20.0, if i % 2 == 0 { 0.0 } else { 3.0 }))
            .collect();
        let s = straighten(&pts, 10.0);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn an_arc_fits_with_few_curves_close_to_it() {
        // A semicircle of radius 1000 twips, sampled densely.
        let pts: Vec<P> = (0..=180)
            .map(|d| {
                let a = (d as f64).to_radians();
                (1000.0 * a.cos(), -1000.0 * a.sin())
            })
            .collect();
        let s = smooth(&pts, 10.0);
        assert!((1..=8).contains(&s.len()), "{}", s.len());
        for p in &pts {
            let near = s.iter().any(|seg| {
                (0..=64).any(|i| {
                    let q = seg.eval(i as f64 / 64.0);
                    ((q.0 / 256.0 - p.0).powi(2) + (q.1 / 256.0 - p.1).powi(2)).sqrt() < 20.0
                })
            });
            assert!(near, "{p:?}");
        }
    }

    #[test]
    fn a_corner_is_kept() {
        let mut pts: Vec<P> = (0..=50).map(|i| (i as f64 * 20.0, 0.0)).collect();
        pts.extend((1..=50).map(|i| (1000.0, i as f64 * 20.0)));
        let s = smooth(&pts, 10.0);
        assert!(
            s.iter()
                .any(|g| g.to == Pt::twips(1000, 0) || g.from == Pt::twips(1000, 0))
        );
    }
}
