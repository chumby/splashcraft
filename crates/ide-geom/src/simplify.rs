//! Modify ▸ Shape ▸ Straighten and Smooth on selected edges, approximating legacy 5.5 (its
//! algorithms are its own; these follow the rules its results showed):
//!
//! - Both work along chains: edges joined end to end where exactly two edges meet and the
//!   fills and stroke carry on. A joint where the path turns by 30° or more is a corner
//!   and stays (29° is smoothed, 30° kept, whatever the lengths).
//! - Straighten: a curve turning less than 30° in all becomes a line (legacy 5.5 straightens an
//!   arc with its control point 24 px off a 200 px chord, not one 32 px off); a bulgier
//!   one is split in three flatter curves (legacy 5.5 splits it in three, and a few more passes
//!   make lines). Short lines (under 12 px) meeting at a gentle turn (under 30°, the joint
//!   within 1.5 px of the line past it) become one; longer ones stay (two 50 px lines at 20°
//!   stay, and a second Straighten leaves legacy 5.5's first result as it is). A closed
//!   chain without corners (an oval) is left alone, as legacy 5.5 leaves it.
//! - Smooth: each run between corners becomes a quadratic B-spline over its points (as
//!   legacy 5.5 rounds a bend: control points at the middles of the sides, curves meeting
//!   halfway between them); a run that is already smooth curves (an oval) stays, a lone
//!   line stays, and a lone curve within 2 px of its chord becomes a line.
//! - Straighten also makes a curve within 6 px of its chord a line, and joints next to
//!   curves go on the 30° rule alone (legacy 5.5 straightened 15 px wobbly curves into long
//!   lines).
//!
//! Legacy 5.5's exact output (where it puts new points, how it fits) is not matched.

use crate::map::{Edge, Map};
use crate::seg::{PER_TWIP, Pt, Seg};

/// Turns of 30° or more are corners (a little under, for rounding: legacy 5.5 keeps a 30° bend
/// drawn at whole-pixel ends and smooths a 29° one).
const CORNER: f64 = 29.5;
const K: f64 = PER_TWIP as f64;

/// An edge taken forwards or backwards along a chain.
type Step = (usize, bool);

fn seg_of(m: &Map, (i, fwd): Step) -> Seg {
    if fwd {
        m.edges[i].seg
    } else {
        m.edges[i].seg.reversed()
    }
}

/// Left fill, right fill, stroke of an edge as walked.
fn style_of(m: &Map, (i, fwd): Step) -> (u32, u32, u32) {
    let e = &m.edges[i];
    if fwd {
        (e.fill0, e.fill1, e.stroke)
    } else {
        (e.fill1, e.fill0, e.stroke)
    }
}

fn angle(a: (f64, f64), b: (f64, f64)) -> f64 {
    let c = a.0 * b.1 - a.1 * b.0;
    let d = a.0 * b.0 + a.1 * b.1;
    c.atan2(d).abs().to_degrees()
}

/// The direction of travel arriving at `s.to`.
fn end_dir(s: &Seg) -> (f64, f64) {
    let d = s.reversed().start_dir();
    (-d.0, -d.1)
}

/// How far the path turns going from `a` into `b`.
fn turn(a: &Seg, b: &Seg) -> f64 {
    angle(end_dir(a), b.start_dir())
}

/// The selected edges as chains (each with whether it closes on itself).
fn chains(m: &Map, selected: &[usize]) -> Vec<(Vec<Step>, bool)> {
    use std::collections::{HashMap, HashSet};
    let sel: HashSet<usize> = selected.iter().copied().collect();
    let mut at: HashMap<Pt, Vec<usize>> = HashMap::new();
    for (i, e) in m.edges.iter().enumerate() {
        at.entry(e.seg.from).or_default().push(i);
        at.entry(e.seg.to).or_default().push(i);
    }
    // The step continuing a chain past `p` after `s`, if `p` is a joint.
    let next = |s: Step, p: Pt| -> Option<Step> {
        let here = at.get(&p)?;
        if here.len() != 2 {
            return None;
        }
        let j = *here.iter().find(|&&j| j != s.0)?;
        if !sel.contains(&j) {
            return None;
        }
        let n = (j, m.edges[j].seg.from == p);
        (style_of(m, n) == style_of(m, s)).then_some(n)
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &i in selected {
        if i >= m.edges.len() || !seen.insert(i) {
            continue;
        }
        let mut chain = vec![(i, true)];
        let mut closed = false;
        // Forwards.
        loop {
            let s = *chain.last().unwrap();
            let Some(n) = next(s, seg_of(m, s).to) else {
                break;
            };
            if n.0 == i {
                closed = true;
                break;
            }
            if !seen.insert(n.0) {
                break;
            }
            chain.push(n);
        }
        // Backwards.
        if !closed {
            loop {
                let s = chain[0];
                let back = (s.0, !s.1);
                let Some(n) = next(back, seg_of(m, back).to) else {
                    break;
                };
                if !seen.insert(n.0) {
                    break;
                }
                chain.insert(0, (n.0, !n.1));
            }
        }
        out.push((chain, closed));
    }
    out
}

/// The sub-curve of `s` between `t0` and `t1`.
fn part(s: &Seg, t0: f64, t1: f64) -> Seg {
    let p = |t: f64| {
        let q = s.eval(t);
        Pt::new(q.0.round() as i64, q.1.round() as i64)
    };
    match s.ctrl {
        None => Seg::line(p(t0), p(t1)),
        Some(c) => {
            let (a, b, c) = (s.from.f(), s.to.f(), c.f());
            let w = (1.0 - t0) * (1.0 - t1);
            let mid = t0 * (1.0 - t1) + t1 * (1.0 - t0);
            let z = t0 * t1;
            let ctrl = Pt::new(
                (w * a.0 + mid * c.0 + z * b.0).round() as i64,
                (w * a.1 + mid * c.1 + z * b.1).round() as i64,
            );
            Seg::quad(p(t0), ctrl, p(t1))
        }
    }
}

/// The distance from `p` to the line through `a` and `b`.
fn off_line(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx.hypot(dy);
    if l == 0.0 {
        return (p.0 - a.0).hypot(p.1 - a.1);
    }
    ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / l
}

fn length(s: &Seg) -> f64 {
    let (p, q) = (s.from.f(), s.to.f());
    (q.0 - p.0).hypot(q.1 - p.1)
}

/// Whether Straighten makes `s` a line: a line, a curve turning under 30° in all, or one within 6
/// px of its chord (legacy 5.5 straightened curves 3.7 px off, not an arc 16 px off).
fn goes_straight(s: &Seg) -> bool {
    match s.ctrl {
        None => true,
        Some(c) => {
            angle(s.start_dir(), end_dir(s)) < CORNER
                || off_line(c.f(), s.from.f(), s.to.f()) / 2.0 <= 6.0 * 20.0 * K
        }
    }
}

/// A bulgy curve as three flatter ones (each control point halfway to its chord).
fn flatter(s: &Seg) -> Vec<Seg> {
    (0..3)
        .map(|k| {
            let mut p = part(s, f64::from(k) / 3.0, f64::from(k + 1) / 3.0);
            if k == 0 {
                p.from = s.from;
            }
            if k == 2 {
                p.to = s.to;
            }
            if let Some(c) = p.ctrl {
                let (a, b) = (p.from.f(), p.to.f());
                let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                let c = c.f();
                p.ctrl = Some(Pt::new(
                    ((c.0 + mid.0) / 2.0).round() as i64,
                    ((c.1 + mid.1) / 2.0).round() as i64,
                ));
            }
            p
        })
        .collect()
}

fn straighten_chain(segs: &[Seg], closed: bool) -> Vec<Seg> {
    let n = segs.len();
    let joint = |k: usize| turn(&segs[k], &segs[(k + 1) % n]);
    if closed && (0..n).all(|k| joint(k) < CORNER) {
        return segs.to_vec();
    }
    let straight: Vec<bool> = segs.iter().map(goes_straight).collect();
    // The joint after segs[k] goes when both sides become lines and the path turns under
    // 30° there, judged on the path as it was; between two lines, only if both are short.
    let short = |s: &Seg| length(s) < 12.0 * 20.0 * K;
    let gone: Vec<bool> = (0..n)
        .map(|k| {
            if k + 1 == n && !closed {
                return false;
            }
            let (a, b) = (&segs[k], &segs[(k + 1) % n]);
            straight[k]
                && straight[(k + 1) % n]
                && joint(k) < CORNER
                && (a.ctrl.is_some() || b.ctrl.is_some() || (short(a) && short(b)))
        })
        .collect();
    if gone.iter().all(|&g| g) {
        return segs.to_vec();
    }
    // Start after a joint that stays, so runs don't wrap.
    let first = if closed {
        (0..n).find(|&k| !gone[k]).map_or(0, |k| (k + 1) % n)
    } else {
        0
    };
    let mut out = Vec::new();
    let mut start = segs[first].from;
    for j in 0..n {
        let k = (first + j) % n;
        let s = segs[k];
        if !straight[k] {
            out.extend(flatter(&s));
            start = s.to;
            continue;
        }
        if !gone[k] || j + 1 == n {
            out.push(Seg::line(start, s.to));
            start = s.to;
        }
    }
    out
}

/// `pts` with the points within `tol` of the path through the rest left out
/// (Douglas–Peucker); the ends stay.
fn simplified(pts: &[(f64, f64)], tol: f64) -> Vec<(f64, f64)> {
    fn keep(pts: &[(f64, f64)], tol: f64, out: &mut Vec<bool>, lo: usize, hi: usize) {
        if hi <= lo + 1 {
            return;
        }
        let (k, d) = (lo + 1..hi)
            .map(|k| (k, off_line(pts[k], pts[lo], pts[hi])))
            .fold((lo, -1.0), |b, c| if c.1 > b.1 { c } else { b });
        if d > tol {
            out[k] = true;
            keep(pts, tol, out, lo, k);
            keep(pts, tol, out, k, hi);
        }
    }
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut out = vec![false; n];
    out[0] = true;
    out[n - 1] = true;
    keep(pts, tol, &mut out, 0, n - 1);
    pts.iter()
        .zip(&out)
        .filter(|(_, k)| **k)
        .map(|(p, _)| *p)
        .collect()
}

/// A run between corners smoothed: a lone line stays, a lone curve within 2 px of its chord becomes
/// a line, curves already joined smoothly stay; otherwise a quadratic B-spline over the run's
/// points (its curves' control points among them), ends fixed, as legacy 5.5 rounds a bend: control
/// points at the middles of the run's sides, curves meeting halfway between them.
fn smooth_run(run: &[Seg]) -> Vec<Seg> {
    if run.len() == 1 {
        let s = run[0];
        return match s.ctrl {
            Some(c) if off_line(c.f(), s.from.f(), s.to.f()) / 2.0 <= 2.0 * 20.0 * K => {
                vec![Seg::line(s.from, s.to)]
            }
            _ => vec![s],
        };
    }
    let smooth_already =
        run.iter().all(|s| s.ctrl.is_some()) && run.windows(2).all(|w| turn(&w[0], &w[1]) < 3.0);
    if smooth_already {
        return run.to_vec();
    }
    let mut v: Vec<(f64, f64)> = vec![run[0].from.f()];
    for s in run {
        if let Some(c) = s.ctrl {
            v.push(c.f());
        }
        v.push(s.to.f());
    }
    // Points within 1.5 px of the path through the others go first (as legacy 5.5 drops the points
    // Straighten drops).
    let v = simplified(&v, 1.5 * 20.0 * K);
    if v.len() == 2 {
        return vec![Seg::line(run[0].from, run[run.len() - 1].to)];
    }
    let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let p = |q: (f64, f64)| Pt::new(q.0.round() as i64, q.1.round() as i64);
    let ctrls: Vec<(f64, f64)> = v.windows(2).map(|w| mid(w[0], w[1])).collect();
    let n = ctrls.len();
    let mut anchors = vec![run[0].from];
    for k in 1..n {
        anchors.push(p(mid(ctrls[k - 1], ctrls[k])));
    }
    anchors.push(run[run.len() - 1].to);
    (0..n)
        .map(|k| Seg::quad(anchors[k], p(ctrls[k]), anchors[k + 1]))
        .collect()
}

fn smooth_chain(segs: &[Seg], closed: bool) -> Vec<Seg> {
    let n = segs.len();
    let corner = |k: usize| turn(&segs[k], &segs[(k + 1) % n]) >= CORNER;
    if closed {
        // Start the runs after a corner; with none, the loop as one run (left alone if
        // already smooth, as an oval is).
        let Some(c) = (0..n).find(|&k| corner(k)) else {
            let s = smooth_run(segs);
            return if s.len() > 1 { s } else { segs.to_vec() };
        };
        let rotated: Vec<Seg> = (0..n).map(|j| segs[(c + 1 + j) % n]).collect();
        return smooth_chain_open(&rotated);
    }
    smooth_chain_open(segs)
}

fn smooth_chain_open(segs: &[Seg]) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut run = Vec::new();
    for (k, s) in segs.iter().enumerate() {
        run.push(*s);
        let corner = k + 1 < segs.len() && turn(s, &segs[k + 1]) >= CORNER;
        if corner || k + 1 == segs.len() {
            out.extend(smooth_run(&run));
            run.clear();
        }
    }
    out
}

/// `f` applied along each chain of the selected edges, the map put right afterwards.
fn rework(m: &Map, selected: &[usize], f: impl Fn(&[Seg], bool) -> Vec<Seg>) -> Map {
    rework_with(m, selected, |s, c| (f(s, c), Vec::new())).0
}

/// As [`rework`], `f` also giving cubic source records for what it made.
fn rework_with(
    m: &Map,
    selected: &[usize],
    f: impl Fn(&[Seg], bool) -> (Vec<Seg>, Vec<ide_xfl::cubics::Record>),
) -> (Map, Vec<ide_xfl::cubics::Record>) {
    let mut changed = Vec::new();
    let mut added = Vec::new();
    let mut records = Vec::new();
    for (chain, closed) in chains(m, selected) {
        let segs: Vec<Seg> = chain.iter().map(|&s| seg_of(m, s)).collect();
        let (new, recs) = f(&segs, closed);
        if new == segs || new.is_empty() {
            continue;
        }
        records.extend(recs);
        let (left, right, stroke) = style_of(m, chain[0]);
        for (k, &(i, fwd)) in chain.iter().enumerate() {
            let s = match new.get(k) {
                Some(s) if fwd => *s,
                Some(s) => s.reversed(),
                None => {
                    let p = m.edges[i].seg.from;
                    Seg::line(p, p)
                }
            };
            changed.push((i, s));
        }
        for s in new.iter().skip(chain.len()) {
            added.push(Edge {
                seg: *s,
                fill0: left,
                fill1: right,
                stroke,
            });
        }
    }
    if changed.is_empty() {
        return (m.clone(), Vec::new());
    }
    // The same new edge twice (from crumbs a twip long) is one.
    let mut seen = std::collections::HashSet::new();
    added.retain(|e| {
        let k = if (e.seg.from, e.seg.to) <= (e.seg.to, e.seg.from) {
            e.seg
        } else {
            e.seg.reversed()
        };
        seen.insert((k.from, k.ctrl, k.to))
    });
    (crate::ops::reshape_with(m, &changed, &added), records)
}

/// Modify ▸ Shape ▸ Straighten on the edges `selected` (see the module notes).
pub fn straighten(m: &Map, selected: &[usize]) -> Map {
    rework(m, selected, straighten_chain)
}

/// Modify ▸ Shape ▸ Smooth on the edges `selected` (see the module notes).
pub fn smooth(m: &Map, selected: &[usize]) -> Map {
    rework(m, selected, smooth_chain)
}

/// Modify ▸ Shape ▸ Advanced Smooth… on the edges `selected`: a joint between two lines whose
/// interior angle is under `below` or over `above` (either left out when its box is unticked) is
/// rounded at `strength` (0–100; 0 changes nothing). Each leg is cut at a fraction of its length
/// (0.150 at 50, 0.482 at 100, as legacy 5.5 cuts them), and two quadratics join the cuts through a
/// point on the corner's bisector, tangent along the legs there and square to the bisector between.
/// Where that point lies is fitted to the probe's five corners (within a few pixels); legacy 5.5's
/// own curve is not known.
pub fn advanced_smooth(
    m: &Map,
    selected: &[usize],
    below: Option<f64>,
    above: Option<f64>,
    strength: f64,
) -> Map {
    if strength <= 0.0 || (below.is_none() && above.is_none()) {
        return m.clone();
    }
    let f = (0.482 * (strength.min(100.0) / 100.0).powf(1.69)).min(0.49);
    rework(m, selected, |segs, closed| {
        advanced_smooth_chain(segs, closed, below, above, f)
    })
}

type F2 = (f64, f64);

fn fpt(p: Pt) -> F2 {
    (p.x as f64, p.y as f64)
}

fn ipt(p: F2) -> Pt {
    Pt::new(p.0.round() as i64, p.1.round() as i64)
}

fn advanced_smooth_chain(
    segs: &[Seg],
    closed: bool,
    below: Option<f64>,
    above: Option<f64>,
    f: f64,
) -> Vec<Seg> {
    let n = segs.len();
    if n < 2 {
        return segs.to_vec();
    }
    let lerp = |a: F2, b: F2, t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let unit = |v: F2| {
        let l = v.0.hypot(v.1);
        if l < 1e-9 {
            None
        } else {
            Some((v.0 / l, v.1 / l))
        }
    };
    let dot = |a: F2, b: F2| a.0 * b.0 + a.1 * b.1;
    // The rounding after segs[k] (between it and the next): A, C1, M, C2, B.
    let corner = |k: usize| -> Option<[F2; 5]> {
        let (a, b) = (&segs[k], &segs[(k + 1) % n]);
        if a.ctrl.is_some() || b.ctrl.is_some() || a.to != b.from {
            return None;
        }
        let p = fpt(a.to);
        let (prev, next) = (fpt(a.from), fpt(b.to));
        let u = unit((prev.0 - p.0, prev.1 - p.1))?;
        let v = unit((next.0 - p.0, next.1 - p.1))?;
        let interior = dot(u, v).clamp(-1.0, 1.0).acos().to_degrees();
        let smooth = below.is_some_and(|x| interior < x) || above.is_some_and(|x| interior > x);
        if !smooth || interior > 179.5 {
            return None;
        }
        let pa = lerp(p, prev, f);
        let pb = lerp(p, next, f);
        let w = unit((u.0 + v.0, u.1 + v.1))?;
        let q = (
            0.25 * pa.0 + 0.5 * p.0 + 0.25 * pb.0,
            0.25 * pa.1 + 0.5 * p.1 + 0.25 * pb.1,
        );
        let mq = (q.0 - p.0).hypot(q.1 - p.1) * (1.0 + 0.55 * interior.to_radians().cos());
        let mid = (p.0 + w.0 * mq, p.1 + w.1 * mq);
        // Along each leg from its cut to the line through `mid` square to the bisector.
        let ctrl = |from: F2, dir: F2| -> Option<F2> {
            let d = dot(dir, w);
            if d.abs() < 1e-9 {
                return None;
            }
            let t = dot((mid.0 - from.0, mid.1 - from.1), w) / d;
            Some((from.0 + dir.0 * t, from.1 + dir.1 * t))
        };
        let c1 = ctrl(pa, (-u.0, -u.1))?;
        let c2 = ctrl(pb, (-v.0, -v.1))?;
        Some([pa, c1, mid, c2, pb])
    };
    let joints = if closed { n } else { n - 1 };
    let corners: Vec<Option<[F2; 5]>> = (0..n)
        .map(|k| if k < joints { corner(k) } else { None })
        .collect();
    if corners.iter().all(Option::is_none) {
        return segs.to_vec();
    }
    let mut out = Vec::new();
    for k in 0..n {
        let s = segs[k];
        let before = corners[(k + n - 1) % n].filter(|_| k > 0 || closed);
        let start = before.map_or(s.from, |c| ipt(c[4]));
        let end = corners[k].map_or(s.to, |c| ipt(c[0]));
        match s.ctrl {
            None => {
                if start != end {
                    out.push(Seg::line(start, end));
                }
            }
            Some(_) => out.push(s),
        }
        if let Some(c) = corners[k] {
            let (a, c1, mid, c2, b) = (ipt(c[0]), ipt(c[1]), ipt(c[2]), ipt(c[3]), ipt(c[4]));
            out.push(Seg::quad(a, c1, mid));
            out.push(Seg::quad(mid, c2, b));
        }
    }
    out
}

/// Modify ▸ Shape ▸ Advanced Straighten… at `strength` (0–100) on the edges `selected`: only curves
/// change (legacy 5.5 kept every point of a polyline at any strength, and merged no lines): a curve
/// whose control point lies within a tolerance of its chord, 12 px at 100, becomes a line. 0
/// changes nothing.
pub fn advanced_straighten(m: &Map, selected: &[usize], strength: f64) -> Map {
    if strength <= 0.0 {
        return m.clone();
    }
    let tol = strength.min(100.0) / 100.0 * 12.0 * 20.0 * K;
    rework(m, selected, |segs, _| {
        segs.iter()
            .map(|s| match s.ctrl {
                Some(c) => {
                    let (a, b, c) = (fpt(s.from), fpt(s.to), fpt(c));
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let l = dx.hypot(dy);
                    let off = if l < 1e-9 {
                        (c.0 - a.0).hypot(c.1 - a.1)
                    } else {
                        ((c.0 - a.0) * dy - (c.1 - a.1) * dx).abs() / l
                    };
                    // The curve itself bulges half as far as its control point.
                    if off / 2.0 <= tol {
                        Seg::line(s.from, s.to)
                    } else {
                        *s
                    }
                }
                None => *s,
            })
            .collect()
    })
}

/// Modify ▸ Shape ▸ Optimize at `strength` (0–100) on the edges `selected`, as legacy 5.5's. The
/// runs between corners (30°, up to 50° at full strength) become cubics, written with legacy 5.5's
/// cubic source records so the Subselection tool edits them as cubics:
/// - a smooth closed loop of curves (an oval) is left as it is;
/// - a run of curves gets one cubic per piece between its crossings and its x/y extremes, the
///   same at every strength (an oval's quarter: the exact quarter-ellipse cubic);
/// - in a run with lines, lines over 30 px stay; between them, cubics through the original
///   points, cut at the extremes and again where more than a tolerance off (a third of a pixel,
///   up to 1.5 px at 100).
///
/// Handles on pieces from a crossing differ from legacy 5.5's (no rule found), and on noisy lines
/// it keeps fewer pieces (16 and 12 against legacy 5.5's 22 and 16).
pub fn optimize(m: &Map, selected: &[usize], strength: f64) -> (Map, Vec<ide_xfl::cubics::Record>) {
    if strength <= 0.0 {
        return (m.clone(), Vec::new());
    }
    // A third of a pixel up to 50, growing to 1.5 px at 100: a wave line cut
    // into legacy 5.5's 11, 7, 6 and 6 cubics at 25, 50, 75 and 100, a noisy freehand line into
    // fewer pieces when stronger.
    let s = strength.min(100.0);
    let tol = if s <= 50.0 {
        4.8 + 0.028 * s
    } else {
        6.2 + (s - 50.0) * 0.476
    } * K;
    // Stronger settings also smooth through gentler corners (30° up to 50° at 100).
    let corner = CORNER + (strength.min(100.0) - 50.0).max(0.0) * 0.4;
    rework_with(m, selected, |segs, closed| {
        optimize_chain(segs, closed, tol, corner)
    })
}

/// A point along a run of curves and the direction of travel there.
#[derive(Clone, Copy)]
struct Sample {
    p: (f64, f64),
    d: (f64, f64),
    /// Where along the run: the curve's index plus its parameter.
    s: f64,
}

/// The derivative of a quadratic `s` at `t`.
fn quad_dir(s: &Seg, t: f64) -> (f64, f64) {
    let (a, b) = (s.from.f(), s.to.f());
    let c = s.ctrl.map_or(a, Pt::f);
    let u = 1.0 - t;
    (
        2.0 * (u * (c.0 - a.0) + t * (b.0 - c.0)),
        2.0 * (u * (c.1 - a.1) + t * (b.1 - c.1)),
    )
}

/// A run of quadratic curves as cubics (twips): split where the run is furthest left, right,
/// up or down (inside a curve or at a joint), one cubic per piece with the run's own
/// tangents at its ends and its handles fitted by least squares, a piece more than half a
/// pixel off split again.
fn fit_curves(run: &[Seg]) -> Vec<[(f64, f64); 4]> {
    const STEPS: usize = 16;
    // Samples, and which of them start a new piece.
    let mut samples: Vec<Sample> = Vec::new();
    let mut cuts: Vec<usize> = vec![0];
    for (k, s) in run.iter().enumerate() {
        let (a, b) = (s.from.f(), s.to.f());
        let c = s.ctrl.map_or(a, Pt::f);
        // Extremes inside the curve.
        let mut ts: Vec<f64> = [(a.0, c.0, b.0), (a.1, c.1, b.1)]
            .iter()
            .filter_map(|&(p, q, r)| {
                let den = p - 2.0 * q + r;
                (den.abs() > 1e-9).then(|| (p - q) / den)
            })
            .filter(|t| *t > 1e-4 && *t < 1.0 - 1e-4)
            .collect();
        ts.sort_by(f64::total_cmp);
        let mut grid: Vec<(f64, bool)> = (0..=STEPS)
            .map(|i| (i as f64 / STEPS as f64, false))
            .collect();
        grid.extend(ts.iter().map(|&t| (t, true)));
        grid.sort_by(|x, y| x.0.total_cmp(&y.0));
        grid.dedup_by(|x, y| {
            (x.0 - y.0).abs() < 1e-9 && {
                y.1 |= x.1;
                true
            }
        });
        for (t, cut) in grid {
            if k > 0 && t == 0.0 {
                // The joint: a cut where the run turns back in x or y there.
                let prev = quad_dir(&run[k - 1], 1.0);
                let next = quad_dir(s, 0.0);
                let tiny = |v: f64, d: (f64, f64)| v.abs() <= 1e-3 * d.0.hypot(d.1);
                // Moving across x (or y) there, or turning back.
                let flips = |i: usize| {
                    let (p, q) = if i == 0 {
                        (prev.0, next.0)
                    } else {
                        (prev.1, next.1)
                    };
                    tiny(p, prev) || tiny(q, next) || p * q < 0.0
                };
                if (flips(0) || flips(1)) && cuts.last() != Some(&(samples.len() - 1)) {
                    cuts.push(samples.len() - 1);
                }
                continue;
            }
            samples.push(Sample {
                p: s.eval(t),
                d: quad_dir(s, t),
                s: k as f64 + t,
            });
            if cut {
                cuts.push(samples.len() - 1);
            }
        }
    }
    let end = samples.len() - 1;
    if cuts.last() != Some(&end) {
        cuts.push(end);
    }
    // A direction too short to go by: toward the next (or from the previous) sample.
    for i in 0..samples.len() {
        let d = samples[i].d;
        if d.0.hypot(d.1) < 1e-6 * K {
            let (a, b) = if i + 1 < samples.len() {
                (samples[i].p, samples[i + 1].p)
            } else {
                (samples[i.saturating_sub(1)].p, samples[i].p)
            };
            samples[i].d = (b.0 - a.0, b.1 - a.1);
        }
    }
    // Extremes within 3 pixels of a piece's end are not cut at (legacy 5.5 keeps the arc from a
    // crossing just past an oval's side whole).
    let mut along = vec![0.0; samples.len()];
    for i in 1..samples.len() {
        let (a, b) = (samples[i - 1].p, samples[i].p);
        along[i] = along[i - 1] + (b.0 - a.0).hypot(b.1 - a.1);
    }
    let near = 60.0 * K;
    let mut kept = vec![0];
    for &c in &cuts[1..cuts.len() - 1] {
        if along[c] - along[*kept.last().unwrap()] >= near && along[end] - along[c] >= near {
            kept.push(c);
        }
    }
    kept.push(end);
    let cuts = kept;
    let mut out = Vec::new();
    for w in cuts.windows(2) {
        if w[1] > w[0] {
            // Half a pixel.
            fit_piece(run, &samples[w[0]..=w[1]], 10.0 * K, 0, &mut out);
        }
    }
    let tw = |p: (f64, f64)| ((p.0 / K).round(), (p.1 / K).round());
    out.into_iter()
        .map(|c: [(f64, f64); 4]| c.map(tw))
        .collect()
}

/// One cubic (internal units) for the run between samples `pts`, tangent to the run at both ends
/// and through its middle (by curve parameter: an oval's quarter gives the exact quarter-ellipse
/// cubic legacy 5.5 writes), least squares when that leaves a handle backwards; split in two at its
/// middle when more than half a pixel off.
fn fit_piece(run: &[Seg], pts: &[Sample], tol: f64, depth: usize, out: &mut Vec<[(f64, f64); 4]>) {
    let n = pts.len();
    let (p0, p3) = (pts[0].p, pts[n - 1].p);
    let unit = |d: (f64, f64)| {
        let l = d.0.hypot(d.1);
        if l < 1e-12 {
            (0.0, 0.0)
        } else {
            (d.0 / l, d.1 / l)
        }
    };
    let (t0, t1) = (unit(pts[0].d), unit(pts[n - 1].d));
    let chord = (p3.0 - p0.0).hypot(p3.1 - p0.1);
    let at = |s: f64| {
        let k = (s.floor() as usize).min(run.len() - 1);
        run[k].eval(s - k as f64)
    };
    // The middle: where the run is furthest from its chord (its tangent along the chord;
    // an oval's quarter there is halved, however the merge split its curves).
    let off = |p: (f64, f64)| {
        if chord > 0.0 {
            ((p.0 - p0.0) * (p3.1 - p0.1) - (p.1 - p0.1) * (p3.0 - p0.0)).abs() / chord
        } else {
            (p.0 - p0.0).hypot(p.1 - p0.1)
        }
    };
    let best = (0..n)
        .max_by(|&x, &y| off(pts[x].p).total_cmp(&off(pts[y].p)))
        .unwrap_or(n / 2);
    let (mut lo, mut hi) = (pts[best.saturating_sub(1)].s, pts[(best + 1).min(n - 1)].s);
    for _ in 0..40 {
        let (x, y) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if off(at(x)) < off(at(y)) {
            lo = x;
        } else {
            hi = y;
        }
    }
    let mid_s = (lo + hi) / 2.0;
    let m = at(mid_s);
    // a·t0 − b·t1 = 8/3 (M − (P0 + P3)/2): the cubic's middle on the run's.
    let r = (
        8.0 / 3.0 * (m.0 - (p0.0 + p3.0) / 2.0),
        8.0 / 3.0 * (m.1 - (p0.1 + p3.1) / 2.0),
    );
    let det = t0.0 * -t1.1 + t1.0 * t0.1;
    let (mut a, mut b) = if det.abs() > 1e-9 {
        (
            (r.0 * -t1.1 + t1.0 * r.1) / det,
            (t0.0 * r.1 - r.0 * t0.1) / det,
        )
    } else {
        (-1.0, -1.0)
    };
    if !(a > 0.0 && b > 0.0 && a < 2.0 * chord && b < 2.0 * chord) {
        (a, b) = least_squares(pts, (p0, p3), (t0, t1));
    }
    // Handles backwards, or longer than the chord (the cubic would loop): a third of it.
    if !(a > 0.0 && b > 0.0 && a < chord && b < chord) {
        (a, b) = (chord / 3.0, chord / 3.0);
    }
    let c = [
        p0,
        (p0.0 + a * t0.0, p0.1 + a * t0.1),
        (p3.0 - b * t1.0, p3.1 - b * t1.1),
        p3,
    ];
    // How far the run strays from the cubic (drawn as a fine polyline).
    let line: Vec<(f64, f64)> = (0..=64).map(|i| bezier(&c, i as f64 / 64.0)).collect();
    let err = pts
        .iter()
        .map(|s| {
            line.windows(2)
                .map(|w| seg_dist(s.p, w[0], w[1]))
                .fold(f64::MAX, f64::min)
        })
        .fold(0.0, f64::max);
    if err > tol && depth < 8 && n > 2 {
        let k = (0..n)
            .min_by(|&x, &y| {
                (pts[x].s - mid_s)
                    .abs()
                    .total_cmp(&(pts[y].s - mid_s).abs())
            })
            .unwrap_or(n / 2)
            .clamp(1, n - 2);
        fit_piece(run, &pts[..=k], tol, depth + 1, out);
        fit_piece(run, &pts[k..], tol, depth + 1, out);
        return;
    }
    out.push(c);
}

/// The point at `t` on cubic `c`.
fn bezier(c: &[(f64, f64); 4], t: f64) -> (f64, f64) {
    let m = 1.0 - t;
    let w = [m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t];
    (
        w.iter().zip(c).map(|(w, p)| w * p.0).sum(),
        w.iter().zip(c).map(|(w, p)| w * p.1).sum(),
    )
}

/// The distance from `p` to the segment `a`–`b`.
fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let d = (b.0 - a.0, b.1 - a.1);
    let l2 = d.0 * d.0 + d.1 * d.1;
    let t = if l2 > 0.0 {
        (((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - a.0 - t * d.0).hypot(p.1 - a.1 - t * d.1)
}

/// The handle lengths (along `t0` from the start, back along `t1` from the end) fitting
/// `pts` best by least squares, with chord-length parameters.
fn least_squares(
    pts: &[Sample],
    (p0, p3): ((f64, f64), (f64, f64)),
    (t0, t1): ((f64, f64), (f64, f64)),
) -> (f64, f64) {
    let n = pts.len();
    let mut u = vec![0.0; n];
    for i in 1..n {
        u[i] = u[i - 1] + (pts[i].p.0 - pts[i - 1].p.0).hypot(pts[i].p.1 - pts[i - 1].p.1);
    }
    let total = u[n - 1];
    if total <= 0.0 {
        return (-1.0, -1.0);
    }
    let (mut c11, mut c12, mut c22, mut x1, mut x2) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (s, &t) in pts.iter().zip(&u) {
        let t = t / total;
        let m = 1.0 - t;
        let (b0, b1, b2, b3) = (m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t);
        let a1 = (t0.0 * b1, t0.1 * b1);
        let a2 = (-t1.0 * b2, -t1.1 * b2);
        let r = (
            s.p.0 - (b0 + b1) * p0.0 - (b2 + b3) * p3.0,
            s.p.1 - (b0 + b1) * p0.1 - (b2 + b3) * p3.1,
        );
        c11 += a1.0 * a1.0 + a1.1 * a1.1;
        c12 += a1.0 * a2.0 + a1.1 * a2.1;
        c22 += a2.0 * a2.0 + a2.1 * a2.1;
        x1 += r.0 * a1.0 + r.1 * a1.1;
        x2 += r.0 * a2.0 + r.1 * a2.1;
    }
    let det = c11 * c22 - c12 * c12;
    if det.abs() <= 1e-12 {
        return (-1.0, -1.0);
    }
    ((x1 * c22 - x2 * c12) / det, (c11 * x2 - c12 * x1) / det)
}

/// A stretch of short lines (and curves) as cubics (twips) through its joints: cut at the
/// joints furthest left, right, up or down (their tangent along the axis), each piece one
/// cubic, cut again at a joint while more than `tol` off.
fn fit_lines(run: &[Seg], tol: f64) -> Vec<[(f64, f64); 4]> {
    let unit = |d: (f64, f64)| {
        let l = d.0.hypot(d.1);
        if l < 1e-12 {
            (0.0, 0.0)
        } else {
            (d.0 / l, d.1 / l)
        }
    };
    // The direction at `t` (a line's, or a degenerate curve's, along its chord).
    let dir = |s: &Seg, t: f64| {
        let d = unit(if s.ctrl.is_some() {
            quad_dir(s, t)
        } else {
            (0.0, 0.0)
        });
        if d == (0.0, 0.0) {
            let (a, b) = (s.from.f(), s.to.f());
            unit((b.0 - a.0, b.1 - a.1))
        } else {
            d
        }
    };
    let dir_in = |s: &Seg| dir(s, 1.0);
    let dir_out = |s: &Seg| dir(s, 0.0);
    let n = run.len();
    let mut samples = Vec::new();
    let mut cuts = vec![0];
    for k in 0..=n {
        let (p, d) = if k == 0 {
            (run[0].from.f(), dir_out(&run[0]))
        } else if k == n {
            (run[n - 1].to.f(), dir_in(&run[n - 1]))
        } else {
            let (a, b) = (dir_in(&run[k - 1]), dir_out(&run[k]));
            let mut d = unit((a.0 + b.0, a.1 + b.1));
            // An extreme: the tangent along the axis, and a cut.
            if a.1 * b.1 < 0.0 {
                d = (d.0.signum(), 0.0);
                cuts.push(k);
            } else if a.0 * b.0 < 0.0 {
                d = (0.0, d.1.signum());
                cuts.push(k);
            }
            (run[k].from.f(), d)
        };
        samples.push(Sample { p, d, s: k as f64 });
        // A curve's middle too.
        if k < n && run[k].ctrl.is_some() {
            samples.push(Sample {
                p: run[k].eval(0.5),
                d: quad_dir(&run[k], 0.5),
                s: k as f64 + 0.5,
            });
        }
    }
    // Wiggles are not extremes: one counts when it lies 3 tolerances beyond the run's ends
    // and the extremes either side of it on its axis.
    let at = |k: usize| {
        if k == n {
            run[n - 1].to.f()
        } else {
            run[k].from.f()
        }
    };
    let axis = |k: usize| {
        let (a, b) = (dir_in(&run[k - 1]), dir_out(&run[k]));
        if a.1 * b.1 < 0.0 { 1 } else { 0 }
    };
    let coord = |k: usize, ax: usize| if ax == 1 { at(k).1 } else { at(k).0 };
    let all = cuts[1..].to_vec();
    cuts.truncate(1);
    for (i, &k) in all.iter().enumerate() {
        let ax = axis(k);
        let prev = all[..i]
            .iter()
            .rev()
            .find(|&&j| axis(j) == ax)
            .copied()
            .unwrap_or(0);
        let next = all[i + 1..]
            .iter()
            .find(|&&j| axis(j) == ax)
            .copied()
            .unwrap_or(n);
        let v = coord(k, ax);
        if (v - coord(prev, ax)).abs().min((v - coord(next, ax)).abs()) >= 3.0 * tol {
            cuts.push(k);
        }
    }
    let end = samples.len() - 1;
    let mut idx: Vec<usize> = cuts
        .iter()
        .map(|&k| samples.iter().position(|s| s.s == k as f64).unwrap_or(0))
        .collect();
    idx.push(end);
    idx.dedup();
    let mut out = Vec::new();
    for w in idx.windows(2) {
        if w[1] > w[0] {
            fit_piece(run, &samples[w[0]..=w[1]], tol, 0, &mut out);
        }
    }
    let tw = |p: (f64, f64)| ((p.0 / K).round(), (p.1 / K).round());
    out.into_iter()
        .map(|c: [(f64, f64); 4]| c.map(tw))
        .collect()
}

fn optimize_chain(
    segs: &[Seg],
    closed: bool,
    tol: f64,
    corner_at: f64,
) -> (Vec<Seg>, Vec<ide_xfl::cubics::Record>) {
    let n = segs.len();
    // Runs between corners (a closed chain without corners: one run round).
    let corner = |k: usize| turn(&segs[k], &segs[(k + 1) % n]) >= corner_at;
    // A smooth closed loop of curves (an oval, a circle) is left as it is at any strength.
    if closed && segs.iter().all(|s| s.ctrl.is_some()) && !(0..n).any(corner) {
        return (segs.to_vec(), Vec::new());
    }
    let start = if closed {
        match (0..n).find(|&k| corner(k)) {
            Some(c) => (c + 1) % n,
            None => 0,
        }
    } else {
        0
    };
    let order: Vec<Seg> = (0..n).map(|j| segs[(start + j) % n]).collect();
    let mut runs: Vec<Vec<Seg>> = vec![Vec::new()];
    for (j, s) in order.iter().enumerate() {
        runs.last_mut().unwrap().push(*s);
        if j + 1 < n && turn(s, &order[j + 1]) >= corner_at {
            runs.push(Vec::new());
        }
    }
    let mut out = Vec::new();
    let mut records = Vec::new();
    for run in runs {
        // A run of curves: one cubic per piece between its x and y extremes, as legacy 5.5 (the
        // same at every strength).
        if run.iter().all(|s| s.ctrl.is_some()) {
            let first = run[0].from;
            let last = run[run.len() - 1].to;
            let cubics = fit_curves(&run);
            let k = cubics.len();
            for (i, c) in cubics.into_iter().enumerate() {
                let mut g = crate::pen::legacy_cubic_segs(c);
                if g.is_empty() {
                    continue;
                }
                if i == 0 {
                    g[0].from = first;
                } else if let Some(prev) = out.last() {
                    let p: &Seg = prev;
                    g[0].from = p.to;
                }
                if i + 1 == k {
                    let gl = g.len();
                    g[gl - 1].to = last;
                }
                records.push(crate::pen::record(c, &g));
                out.extend(g);
            }
            continue;
        }
        // Runs a few twips across (crumbs) are left as they are.
        let pts: Vec<(f64, f64)> = std::iter::once(run[0].from.f())
            .chain(run.iter().map(|s| s.to.f()))
            .collect();
        let (lo, hi) = pts.iter().fold(
            ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)),
            |(lo, hi), p| {
                (
                    (lo.0.min(p.0), lo.1.min(p.1)),
                    (hi.0.max(p.0), hi.1.max(p.1)),
                )
            },
        );
        if (hi.0 - lo.0).max(hi.1 - lo.1) < 3.0 * K {
            out.extend(run);
            continue;
        }
        // Lines over 30 px stay lines; the stretches between them are fitted, a stretch of one
        // segment left as it is.
        let long = |s: &Seg| s.ctrl.is_none() && length(s) > 600.0 * K;
        let mut k = 0;
        while k < run.len() {
            if long(&run[k]) {
                out.push(run[k]);
                k += 1;
                continue;
            }
            let e = (k..run.len()).find(|&e| long(&run[e])).unwrap_or(run.len());
            let part = &run[k..e];
            k = e;
            if part.len() == 1 {
                out.push(part[0]);
                continue;
            }
            let first = part[0].from;
            let last = part[part.len() - 1].to;
            let cubics = fit_lines(part, tol);
            let kc = cubics.len();
            for (i, c) in cubics.into_iter().enumerate() {
                let mut g = crate::pen::legacy_cubic_segs(c);
                if g.is_empty() {
                    continue;
                }
                if i == 0 {
                    g[0].from = first;
                } else if let Some(prev) = out.last() {
                    let p: &Seg = prev;
                    g[0].from = p.to;
                }
                if i + 1 == kc {
                    let gl = g.len();
                    g[gl - 1].to = last;
                }
                records.push(crate::pen::record(c, &g));
                out.extend(g);
            }
        }
    }
    (out, records)
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    /// A quarter of an oval (two of its eighth quadratics) fits the standard quarter-ellipse cubic,
    /// handles 0.552 of the radii, as legacy 5.5's Optimize writes it.
    #[test]
    fn quarter_oval_cubic() {
        let m = crate::ops::oval(2000, 2000, 5000, 4400, 1, 1);
        // The two eighths from the top (3500,2000) to the left (2000,3200), in order.
        let segs: Vec<Seg> = m.edges.iter().map(|e| e.seg).collect();
        let top = Pt::twips(3500, 2000);
        let left = Pt::twips(2000, 3200);
        let mut run = Vec::new();
        let mut at = top;
        while at != left {
            let s = segs
                .iter()
                .find_map(|s| {
                    if s.from == at {
                        Some(*s)
                    } else if s.to == at {
                        Some(s.reversed())
                    } else {
                        None
                    }
                })
                .filter(|s| run.last().is_none_or(|p: &Seg| p.from != s.to))
                .unwrap();
            // Go the way round toward the left.
            let s = if s.to.x > at.x { s.reversed() } else { s };
            at = s.to;
            run.push(s);
            assert!(run.len() < 4, "{run:?}");
        }
        let c = fit_curves(&run);
        assert_eq!(c.len(), 1, "{c:?}");
        let c = c[0];
        assert!((c[1].0 - 2671.0).abs() <= 3.0 && c[1].1 == 2000.0, "{c:?}");
        assert!((c[2].1 - 2537.0).abs() <= 3.0 && c[2].0 == 2000.0, "{c:?}");
    }
}
