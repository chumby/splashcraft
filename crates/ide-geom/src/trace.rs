//! Modify ▸ Bitmap ▸ Trace Bitmap: a bitmap's pixels as a shape of solid-colour areas, as legacy
//! 5.5 traces them:
//!
//! 1. **Regions.** Pixels are taken in rows, top to bottom; each one not yet in a region
//!    starts one and the region grows over its four neighbours whose colour is nearer the
//!    starting pixel's than Color Threshold (RGB distance, strictly; identical colours join
//!    at threshold 0 too). This matches legacy 5.5 exactly on flat-coloured images and on all but
//!    13 of 1,024 pixels of an antialiased circle, whose deciding rule isn't visible from
//!    outside.
//! 2. **Minimum Area.** Regions smaller than it, smallest first, join the neighbouring
//!    region whose average colour is nearest (exact on the probe's images).
//! 3. **Colours.** Each region is the average of its pixels, truncated; regions of the same
//!    colour share one fill.
//! 4. **Outlines.** The boundaries between regions are followed from junction to junction
//!    (a boundary is shared by the two regions, so neighbours meet exactly). Curve Fit
//!    "Pixels" keeps them as the pixels' edges (straight runs joined, as legacy 5.5 writes them);
//!    the other settings simplify them within a tolerance (Very Tight 0.5 px to Very Smooth
//!    2 px) and draw quadratic curves through the turns, keeping corners sharper than Corner
//!    Threshold allows (Many Corners 40°, Normal 60°, Few Corners 85°: right angles stay
//!    sharp, as in legacy 5.5's traces). These curves are SplashCraft's own: legacy 5.5's curve
//!    fitting isn't reproduced point for point.
//!
//! Fully transparent pixels are left out (no fill). Coordinates are the bitmap's pixels in
//! twips (a pixel is 20 twips), for the caller to place.

use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::map::{Edge, Map};
use crate::seg::{Pt, Seg};

/// Curve Fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CurveFit {
    Pixels,
    VeryTight,
    Tight,
    #[default]
    Normal,
    Smooth,
    VerySmooth,
}

impl CurveFit {
    pub const ALL: [CurveFit; 6] = [
        Self::Pixels,
        Self::VeryTight,
        Self::Tight,
        Self::Normal,
        Self::Smooth,
        Self::VerySmooth,
    ];

    /// JSFL's and the dialog's name ("pixels", "very tight", …).
    pub fn name(self) -> &'static str {
        match self {
            Self::Pixels => "pixels",
            Self::VeryTight => "very tight",
            Self::Tight => "tight",
            Self::Normal => "normal",
            Self::Smooth => "smooth",
            Self::VerySmooth => "very smooth",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.name().eq_ignore_ascii_case(s.trim()))
    }

    /// Simplification tolerance (pixels); `None` keeps the pixels' edges.
    fn tolerance(self) -> Option<f64> {
        match self {
            Self::Pixels => None,
            Self::VeryTight => Some(0.5),
            Self::Tight => Some(0.75),
            Self::Normal => Some(1.0),
            Self::Smooth => Some(1.5),
            Self::VerySmooth => Some(2.0),
        }
    }
}

/// Corner Threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Corners {
    Many,
    #[default]
    Normal,
    Few,
}

impl Corners {
    pub const ALL: [Corners; 3] = [Self::Many, Self::Normal, Self::Few];

    /// JSFL's and the dialog's name ("many corners", "normal", "few corners").
    pub fn name(self) -> &'static str {
        match self {
            Self::Many => "many corners",
            Self::Normal => "normal",
            Self::Few => "few corners",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.name().eq_ignore_ascii_case(s.trim()))
    }

    /// The smallest turn (degrees) kept as a corner.
    fn angle(self) -> f64 {
        match self {
            Self::Many => 40.0,
            Self::Normal => 60.0,
            Self::Few => 85.0,
        }
    }
}

/// The Trace Bitmap dialog's settings (its defaults: 100, 8, Normal, Normal).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Color Threshold, 0–500.
    pub threshold: u32,
    /// Minimum Area in pixels, 1–1000.
    pub min_area: u32,
    pub curve_fit: CurveFit,
    pub corners: Corners,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            threshold: 100,
            min_area: 8,
            curve_fit: CurveFit::Normal,
            corners: Corners::Normal,
        }
    }
}

/// A trace: the fills' colours (fill `k` is `colors[k - 1]`) and the outlines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Traced {
    pub colors: Vec<[u8; 3]>,
    pub map: Map,
}

const NONE: u32 = u32::MAX;

/// Traces `width × height` straight-alpha RGBA pixels (rows top to bottom).
pub fn trace(width: u32, height: u32, rgba: &[u8], s: &Settings) -> Traced {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Traced::default();
    }
    let px = |i: usize| [rgba[i * 4], rgba[i * 4 + 1], rgba[i * 4 + 2]];
    let clear = |i: usize| rgba[i * 4 + 3] == 0;
    let lab = regions(w, h, &px, &clear, s.threshold);
    let (lab, colors_of) = merge_small(w, h, lab, &px, s.min_area.max(1));
    // Fills by colour, in the order regions first appear.
    let mut colors: Vec<[u8; 3]> = Vec::new();
    let mut by_colour: HashMap<[u8; 3], u32> = HashMap::new();
    let mut fill_of: HashMap<u32, u32> = HashMap::new();
    for &r in &lab {
        if r == NONE || fill_of.contains_key(&r) {
            continue;
        }
        let c = colors_of[&r];
        let f = *by_colour.entry(c).or_insert_with(|| {
            colors.push(c);
            colors.len() as u32
        });
        fill_of.insert(r, f);
    }
    let fill = |x: isize, y: isize| -> u32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            return 0;
        }
        let r = lab[y as usize * w + x as usize];
        if r == NONE { 0 } else { fill_of[&r] }
    };
    let chains = boundaries(w, h, &fill);
    let mut map = Map::default();
    for c in chains {
        let segs = match s.curve_fit.tolerance() {
            None => straight(&c.points),
            Some(tol) => smooth(&c.points, c.closed, tol, s.corners.angle()),
        };
        for seg in segs {
            map.edges.push(Edge {
                seg,
                fill0: c.fill0,
                fill1: c.fill1,
                stroke: 0,
            });
        }
    }
    Traced { colors, map }
}

/// Step 1: a region per pixel (`NONE` for transparent ones).
fn regions(
    w: usize,
    h: usize,
    px: &dyn Fn(usize) -> [u8; 3],
    clear: &dyn Fn(usize) -> bool,
    threshold: u32,
) -> Vec<u32> {
    let lim = i64::from(threshold) * i64::from(threshold);
    let d2 = |a: [u8; 3], b: [u8; 3]| -> i64 {
        (0..3)
            .map(|k| {
                let d = i64::from(a[k]) - i64::from(b[k]);
                d * d
            })
            .sum()
    };
    let mut lab = vec![NONE; w * h];
    let mut next = 0u32;
    let mut queue = std::collections::VecDeque::new();
    for start in 0..w * h {
        if lab[start] != NONE || clear(start) {
            continue;
        }
        let seed = px(start);
        lab[start] = next;
        queue.push_back(start);
        while let Some(i) = queue.pop_front() {
            let (x, y) = (i % w, i / w);
            let mut visit = |j: usize| {
                if lab[j] == NONE && !clear(j) {
                    let d = d2(px(j), seed);
                    if d < lim || d == 0 {
                        lab[j] = next;
                        queue.push_back(j);
                    }
                }
            };
            if x + 1 < w {
                visit(i + 1);
            }
            if x > 0 {
                visit(i - 1);
            }
            if y + 1 < h {
                visit(i + w);
            }
            if y > 0 {
                visit(i - w);
            }
        }
        next += 1;
    }
    lab
}

/// Step 2 and 3: small regions merged; each remaining region's colour.
fn merge_small(
    w: usize,
    h: usize,
    mut lab: Vec<u32>,
    px: &dyn Fn(usize) -> [u8; 3],
    min_area: u32,
) -> (Vec<u32>, HashMap<u32, [u8; 3]>) {
    let n = lab
        .iter()
        .filter(|&&r| r != NONE)
        .max()
        .map_or(0, |&m| m as usize + 1);
    let mut sum = vec![[0u64; 3]; n];
    let mut count = vec![0u64; n];
    let mut adj: Vec<HashSet<u32>> = vec![HashSet::new(); n];
    for i in 0..w * h {
        let r = lab[i];
        if r == NONE {
            continue;
        }
        let c = px(i);
        for k in 0..3 {
            sum[r as usize][k] += u64::from(c[k]);
        }
        count[r as usize] += 1;
        let (x, y) = (i % w, i / w);
        for j in [(x + 1 < w).then(|| i + 1), (y + 1 < h).then(|| i + w)]
            .into_iter()
            .flatten()
        {
            let q = lab[j];
            if q != NONE && q != r {
                adj[r as usize].insert(q);
                adj[q as usize].insert(r);
            }
        }
    }
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(p: &mut [u32], mut k: u32) -> u32 {
        while p[k as usize] != k {
            let g = p[p[k as usize] as usize];
            p[k as usize] = g;
            k = g;
        }
        k
    }
    let avg =
        |s: &[u64; 3], c: u64| -> [f64; 3] { [0, 1, 2].map(|k| s[k] as f64 / c.max(1) as f64) };
    let mut heap: BinaryHeap<std::cmp::Reverse<(u64, u32)>> = (0..n as u32)
        .filter(|&r| count[r as usize] < u64::from(min_area))
        .map(|r| std::cmp::Reverse((count[r as usize], r)))
        .collect();
    while let Some(std::cmp::Reverse((c, r))) = heap.pop() {
        if parent[r as usize] != r || count[r as usize] != c || c >= u64::from(min_area) {
            continue;
        }
        let me = avg(&sum[r as usize], c);
        let mut best: Option<(f64, u32)> = None;
        let nbs: Vec<u32> = adj[r as usize].iter().copied().collect();
        for q in nbs {
            let q = find(&mut parent, q);
            if q == r {
                continue;
            }
            let o = avg(&sum[q as usize], count[q as usize]);
            let d: f64 = (0..3).map(|k| (o[k] - me[k]).powi(2)).sum();
            if best.is_none_or(|(bd, bq)| d < bd || (d == bd && q < bq)) {
                best = Some((d, q));
            }
        }
        let Some((_, t)) = best else { continue };
        parent[r as usize] = t;
        let add = sum[r as usize];
        for (v, a) in sum[t as usize].iter_mut().zip(add) {
            *v += a;
        }
        count[t as usize] += c;
        let moved: Vec<u32> = adj[r as usize].drain().collect();
        for q in moved {
            let q = find(&mut parent, q);
            if q != t {
                adj[t as usize].insert(q);
                adj[q as usize].insert(t);
            }
        }
        adj[t as usize].remove(&r);
        if count[t as usize] < u64::from(min_area) {
            heap.push(std::cmp::Reverse((count[t as usize], t)));
        }
    }
    let mut colors = HashMap::new();
    for v in lab.iter_mut() {
        if *v == NONE {
            continue;
        }
        let r = find(&mut parent, *v);
        *v = r;
        colors.entry(r).or_insert_with(|| {
            let c = count[r as usize].max(1);
            [0, 1, 2].map(|k| (sum[r as usize][k] / c) as u8)
        });
    }
    (lab, colors)
}

/// A boundary between two fills, through pixel corners (in pixels).
pub(crate) struct Chain {
    pub(crate) points: Vec<(i64, i64)>,
    pub(crate) closed: bool,
    /// The fill on its left and on its right.
    pub(crate) fill0: u32,
    pub(crate) fill1: u32,
}

/// Step 4a: the boundaries, junction to junction (closed loops on their own).
pub(crate) fn boundaries(w: usize, h: usize, fill: &dyn Fn(isize, isize) -> u32) -> Vec<Chain> {
    // Unit edges: (from corner, to corner, fill0 left, fill1 right), the direction rightward
    // or downward.
    struct U {
        a: (i64, i64),
        b: (i64, i64),
        f0: u32,
        f1: u32,
    }
    let mut units: Vec<U> = Vec::new();
    for y in 0..=h as isize {
        for x in 0..w as isize {
            let (up, down) = (fill(x, y - 1), fill(x, y));
            if up != down {
                // Rightward: left is up.
                units.push(U {
                    a: (x as i64, y as i64),
                    b: (x as i64 + 1, y as i64),
                    f0: up,
                    f1: down,
                });
            }
        }
    }
    for x in 0..=w as isize {
        for y in 0..h as isize {
            let (left, right) = (fill(x - 1, y), fill(x, y));
            if left != right {
                // Downward: left is +x.
                units.push(U {
                    a: (x as i64, y as i64),
                    b: (x as i64, y as i64 + 1),
                    f0: right,
                    f1: left,
                });
            }
        }
    }
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, u) in units.iter().enumerate() {
        at.entry(u.a).or_default().push(k);
        at.entry(u.b).or_default().push(k);
    }
    let junction = |p: (i64, i64)| at.get(&p).is_none_or(|v| v.len() != 2);
    let mut used = vec![false; units.len()];
    let mut out = Vec::new();
    // Walks from corner `p` along unit `k` until a junction (or back to `stop`).
    let walk = |p: (i64, i64), k: usize, used: &mut Vec<bool>, stop: Option<(i64, i64)>| {
        let u = &units[k];
        let fwd = u.a == p;
        let (f0, f1) = if fwd { (u.f0, u.f1) } else { (u.f1, u.f0) };
        let mut pts = vec![p];
        let (mut cur, mut k) = (p, k);
        loop {
            used[k] = true;
            let u = &units[k];
            let nxt = if u.a == cur { u.b } else { u.a };
            pts.push(nxt);
            cur = nxt;
            if junction(cur) || Some(cur) == stop {
                break;
            }
            let Some(&n) = at[&cur].iter().find(|&&j| !used[j]) else {
                break;
            };
            k = n;
        }
        (pts, f0, f1)
    };
    // From junctions, in corner order.
    let mut corners: Vec<(i64, i64)> = at.keys().copied().filter(|&p| junction(p)).collect();
    corners.sort_by_key(|&(x, y)| (y, x));
    for p in corners {
        for k in at[&p].clone() {
            if used[k] {
                continue;
            }
            let (points, fill0, fill1) = walk(p, k, &mut used, None);
            out.push(Chain {
                points,
                closed: false,
                fill0,
                fill1,
            });
        }
    }
    // Loops without junctions, each from its top-left corner.
    for k in 0..units.len() {
        if used[k] {
            continue;
        }
        let p = units[k].a;
        let (points, fill0, fill1) = walk(p, k, &mut used, Some(p));
        out.push(Chain {
            points,
            closed: true,
            fill0,
            fill1,
        });
    }
    out
}

fn twips(p: (f64, f64)) -> Pt {
    Pt::twips((p.0 * 20.0).round() as i64, (p.1 * 20.0).round() as i64)
}

/// The points with straight runs joined.
fn corners_only(points: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::with_capacity(points.len());
    for &p in points {
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let cross = (b.0 - a.0) * (p.1 - b.1) - (b.1 - a.1) * (p.0 - b.0);
            if cross == 0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// "Pixels": the pixels' edges, straight runs joined.
pub(crate) fn straight(points: &[(i64, i64)]) -> Vec<Seg> {
    let pts = corners_only(points);
    pts.windows(2)
        .map(|w| {
            Seg::line(
                twips((w[0].0 as f64, w[0].1 as f64)),
                twips((w[1].0 as f64, w[1].1 as f64)),
            )
        })
        .collect()
}

/// Douglas–Peucker: the points of `pts[a..=b]` kept within `tol` of the line.
fn simplify(pts: &[(f64, f64)], a: usize, b: usize, tol: f64, keep: &mut Vec<bool>) {
    if b <= a + 1 {
        return;
    }
    let (p, q) = (pts[a], pts[b]);
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let len = dx.hypot(dy);
    let mut best = (0.0, a);
    for (i, r) in pts.iter().enumerate().take(b).skip(a + 1) {
        let d = if len == 0.0 {
            (r.0 - p.0).hypot(r.1 - p.1)
        } else {
            ((r.0 - p.0) * dy - (r.1 - p.1) * dx).abs() / len
        };
        if d > best.0 {
            best = (d, i);
        }
    }
    if best.0 > tol {
        keep[best.1] = true;
        simplify(pts, a, best.1, tol, keep);
        simplify(pts, best.1, b, tol, keep);
    }
}

/// The other Curve Fit settings: simplified, then curved through the turns that aren't
/// corners (quadratic curves from midpoint to midpoint, the turn as control point).
pub(crate) fn smooth(points: &[(i64, i64)], closed: bool, tol: f64, corner: f64) -> Vec<Seg> {
    let raw: Vec<(f64, f64)> = corners_only(points)
        .into_iter()
        .map(|(x, y)| (x as f64, y as f64))
        .collect();
    if raw.len() < 2 {
        return Vec::new();
    }
    // Simplify (a loop: from its first point to the farthest one and back).
    let mut keep = vec![false; raw.len()];
    let last = raw.len() - 1;
    keep[0] = true;
    keep[last] = true;
    if closed && raw.len() > 3 {
        let far = (1..last)
            .max_by(|&i, &j| {
                let d = |k: usize| (raw[k].0 - raw[0].0).hypot(raw[k].1 - raw[0].1);
                d(i).total_cmp(&d(j))
            })
            .unwrap_or(1);
        keep[far] = true;
        simplify(&raw, 0, far, tol, &mut keep);
        simplify(&raw, far, last, tol, &mut keep);
    } else {
        simplify(&raw, 0, last, tol, &mut keep);
    }
    let mut pts: Vec<(f64, f64)> = raw
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(p, _)| *p)
        .collect();
    if closed {
        // The loop's last point is its first again.
        pts.pop();
        if pts.len() < 3 {
            return straight_f(&raw);
        }
    } else if pts.len() == 2 {
        return vec![Seg::line(twips(pts[0]), twips(pts[1]))];
    }
    let n = pts.len();
    let turn = |i: usize| -> f64 {
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
        let dot = u.0 * v.0 + u.1 * v.1;
        let cr = u.0 * v.1 - u.1 * v.0;
        cr.atan2(dot).abs().to_degrees()
    };
    let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let sharp: Vec<bool> = (0..n)
        .map(|i| (!closed && (i == 0 || i == n - 1)) || turn(i) >= corner)
        .collect();
    let mut segs: Vec<Seg> = Vec::new();
    let line = |segs: &mut Vec<Seg>, a: (f64, f64), b: (f64, f64)| {
        let (a, b) = (twips(a), twips(b));
        if a == b {
            return;
        }
        // Joined with the line before when straight on.
        if let Some(prev) = segs.last_mut()
            && prev.ctrl.is_none()
            && prev.to == a
        {
            let (u, v) = (
                (a.x - prev.from.x, a.y - prev.from.y),
                (b.x - a.x, b.y - a.y),
            );
            if i128::from(u.0) * i128::from(v.1) == i128::from(u.1) * i128::from(v.0)
                && u.0 * v.0 + u.1 * v.1 > 0
            {
                prev.to = b;
                return;
            }
        }
        segs.push(Seg::line(a, b));
    };
    if closed {
        // Start at a corner if there is one, else at a midpoint.
        let s0 = (0..n).find(|&i| sharp[i]);
        let order: Vec<usize> = match s0 {
            Some(s) => (0..n).map(|k| (s + k) % n).collect(),
            None => (0..n).collect(),
        };
        let start = match s0 {
            Some(s) => pts[s],
            None => mid(pts[n - 1], pts[0]),
        };
        let mut cur = start;
        for (k, &i) in order.iter().enumerate() {
            if k == 0 && s0.is_some() {
                continue;
            }
            let prev = pts[order[(k + n - 1) % n]];
            let next = pts[order[(k + 1) % n]];
            let (m0, m1) = (mid(prev, pts[i]), mid(pts[i], next));
            if sharp[i] {
                line(&mut segs, cur, pts[i]);
                cur = pts[i];
            } else {
                line(&mut segs, cur, m0);
                let (a, c, b) = (twips(m0), twips(pts[i]), twips(m1));
                if a != b {
                    segs.push(Seg::quad(a, c, b));
                }
                cur = m1;
            }
        }
        line(&mut segs, cur, start);
    } else {
        let mut cur = pts[0];
        for i in 1..n - 1 {
            let (m0, m1) = (mid(pts[i - 1], pts[i]), mid(pts[i], pts[i + 1]));
            if sharp[i] {
                line(&mut segs, cur, pts[i]);
                cur = pts[i];
            } else {
                line(&mut segs, cur, m0);
                let (a, c, b) = (twips(m0), twips(pts[i]), twips(m1));
                if a != b {
                    segs.push(Seg::quad(a, c, b));
                }
                cur = m1;
            }
        }
        line(&mut segs, cur, pts[n - 1]);
    }
    segs
}

fn straight_f(points: &[(f64, f64)]) -> Vec<Seg> {
    points
        .windows(2)
        .map(|w| Seg::line(twips(w[0]), twips(w[1])))
        .filter(|s| s.from != s.to)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let c = f(x, y);
                v.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        v
    }

    /// t1: legacy 5.5 traces a red 4×4 square on 8×8 white as two fills and two loops.
    #[test]
    fn square_in_pixels_mode() {
        let p = img(8, 8, |x, y| {
            if (2..6).contains(&x) && (2..6).contains(&y) {
                [255, 0, 0]
            } else {
                [255, 255, 255]
            }
        });
        let s = Settings {
            threshold: 10,
            min_area: 1,
            curve_fit: CurveFit::Pixels,
            corners: Corners::Many,
        };
        let t = trace(8, 8, &p, &s);
        assert_eq!(t.colors, vec![[255, 255, 255], [255, 0, 0]]);
        assert_eq!(t.map.edges.len(), 8);
        // The outer loop has white on its inside (right) and nothing outside.
        assert!(
            t.map
                .edges
                .iter()
                .filter(|e| e.fill0 == 0 && e.fill1 == 1)
                .count()
                == 4
        );
        assert!(
            t.map
                .edges
                .iter()
                .filter(|e| e.fill0 == 1 && e.fill1 == 2)
                .count()
                == 4
        );
    }

    #[test]
    fn names() {
        assert_eq!(
            CurveFit::from_name("Very Smooth"),
            Some(CurveFit::VerySmooth)
        );
        assert_eq!(Corners::from_name("few corners"), Some(Corners::Few));
        assert_eq!(CurveFit::from_name("x"), None);
    }
}
