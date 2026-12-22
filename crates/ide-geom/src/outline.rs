//! Convert Lines to Fills (Modify > Shape): a stroke's outline as a fill, as legacy 5.5 makes it.
//!
//! What legacy 5.5 does, read from its output:
//! - Each stroked edge becomes a band: a line, a rectangle `width` across; a quadratic, one
//!   offset quadratic on each side (ends moved along the normals, control point where the
//!   offset tangents meet), however tightly it bends.
//! - Where strokes meet, the outside of each turn is closed by the join: round, an arc in
//!   steps of at most 45° starting at the first edge's normal; miter, a point (bevel past the
//!   miter limit); bevel, nothing at all (the bands' union leaves a notch).
//! - Free ends get the cap: round, a half circle as four 45° arcs starting at the normal;
//!   square, the band carried on half the width; none, nothing.
//! - The union is one fill in the stroke's colour, merged into the shape like a drawn fill
//!   (it covers what is under it and joins fills of its colour). Ends of edges are at half
//!   twips, control points at 1/256 twip.
//!
//! A round cap is the round join of a single edge (the outside of a 360° turn), so both come
//! from one rule: around each vertex, wherever neighbouring edge directions are more than
//! 180° apart, the gap between their bands is closed.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use crate::map::{Edge, Map};
use crate::seg::{PER_TWIP, Pt, Seg};

type P = (f64, f64);

/// Line ends.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Cap {
    #[default]
    Round,
    Square,
    None,
}

/// Corners.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Join {
    #[default]
    Round,
    /// With the miter limit (miter length over stroke width).
    Miter(f64),
    Bevel,
}

/// How a stroke is outlined: width in twips, caps and joins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
}

impl Style {
    /// From XFL `SolidStroke` attributes: weight in pixels, `caps`, `joints`, `miterLimit`.
    pub fn from_xfl(
        weight: f64,
        caps: Option<&str>,
        joints: Option<&str>,
        miter: Option<f64>,
    ) -> Self {
        Self {
            width: weight * 20.0,
            cap: match caps {
                Some("none") => Cap::None,
                Some("square") => Cap::Square,
                _ => Cap::Round,
            },
            join: match joints {
                Some("miter") => Join::Miter(miter.unwrap_or(3.0)),
                Some("bevel") => Join::Bevel,
                _ => Join::Round,
            },
        }
    }
}

fn u(a: f64) -> P {
    (a.cos(), a.sin())
}

fn add(p: P, q: P, k: f64) -> P {
    (p.0 + q.0 * k, p.1 + q.1 * k)
}

/// End points to the half twip, as legacy 5.5 writes them.
fn end(p: P) -> Pt {
    let h = (PER_TWIP / 2) as f64;
    Pt::new(
        ((p.0 / h).round() * h) as i64,
        ((p.1 / h).round() * h) as i64,
    )
}

/// Control points to the 1/256 twip below (legacy 5.5 truncates toward −∞).
fn ctrl(p: P) -> Pt {
    Pt::new(p.0.floor() as i64, p.1.floor() as i64)
}

/// A closed piece of the outline: its segments and, for the union's vote, its polygon.
struct Piece {
    segs: Vec<Seg>,
    poly: Vec<P>,
}

impl Piece {
    fn new() -> Self {
        Self {
            segs: Vec::new(),
            poly: Vec::new(),
        }
    }

    fn line(&mut self, a: P, b: P) {
        if self.poly.is_empty() {
            self.poly.push(a);
        }
        self.poly.push(b);
        self.segs.push(Seg::line(end(a), end(b)));
    }
    fn quad(&mut self, a: P, c: P, b: P) {
        if self.poly.is_empty() {
            self.poly.push(a);
        }
        for i in 1..=16 {
            let t = i as f64 / 16.0;
            let s = 1.0 - t;
            self.poly.push((
                s * s * a.0 + 2.0 * s * t * c.0 + t * t * b.0,
                s * s * a.1 + 2.0 * s * t * c.1 + t * t * b.1,
            ));
        }
        // Legacy 5.5 moves the control point by the mean of how far rounding moved the ends.
        let (fa, fb) = (end(a), end(b));
        let d = (
            (fa.x as f64 - a.0 + fb.x as f64 - b.0) / 2.0,
            (fa.y as f64 - a.1 + fb.y as f64 - b.1) / 2.0,
        );
        let fc = ctrl(add(c, d, 1.0));
        self.segs.push(Seg::quad(fa, fc, fb));
    }
    /// An arc about `c` of radius `r` from angle `a0` sweeping `sweep` (either sign), in
    /// equal steps of at most 45°.
    fn arc(&mut self, c: P, r: f64, a0: f64, sweep: f64) {
        let n = ((sweep.abs() / FRAC_PI_4) - 1e-6).ceil().max(1.0) as usize;
        let step = sweep / n as f64;
        for k in 0..n {
            let (s, e) = (a0 + step * k as f64, a0 + step * (k + 1) as f64);
            let mid = add(c, u((s + e) / 2.0), r / (step / 2.0).cos());
            self.quad(add(c, u(s), r), mid, add(c, u(e), r));
        }
    }
}

/// Where the lines through `p` along `dp` and through `q` along `dq` meet.
fn meet(p: P, dp: P, q: P, dq: P) -> Option<P> {
    let den = dp.0 * dq.1 - dp.1 * dq.0;
    if den.abs() < 1e-9 * (dp.0.hypot(dp.1) * dq.0.hypot(dq.1)).max(1e-300) {
        return None;
    }
    let t = ((q.0 - p.0) * dq.1 - (q.1 - p.1) * dq.0) / den;
    Some(add(p, dp, t))
}

/// The band round one segment (`r`: half the width), in edge units. `tight`: a piece of a
/// curve bending tighter than the stroke (from [`gentle`]); its inside is a straight line
/// (the folded offset curves of such pieces overlap at shallow angles, which arranging
/// handles badly, and the line stays within the stroke).
fn band(s: &Seg, r: f64, tight: bool) -> Piece {
    let (a, b) = (s.from.f(), s.to.f());
    let mut pc = Piece::new();
    match s.ctrl {
        None => {
            let d = (b.1 - a.1).atan2(b.0 - a.0);
            let n = u(d + FRAC_PI_2);
            pc.line(add(a, n, r), add(b, n, r));
            pc.line(add(b, n, r), add(b, n, -r));
            pc.line(add(b, n, -r), add(a, n, -r));
            pc.line(add(a, n, -r), add(a, n, r));
        }
        Some(c) => {
            let c = c.f();
            let d0 = (c.0 - a.0, c.1 - a.1);
            let d1 = (b.0 - c.0, b.1 - c.1);
            let n0 = u(d0.1.atan2(d0.0) + FRAC_PI_2);
            let n1 = u(d1.1.atan2(d1.0) + FRAC_PI_2);
            let side = |k: f64| {
                let (pa, pb) = (add(a, n0, k), add(b, n1, k));
                let q = meet(pa, d0, pb, d1).unwrap_or(add(c, n0, k));
                (pa, q, pb)
            };
            let (pa, q, pb) = side(r);
            let (ma, mq, mb) = side(-r);
            // The inside of the bend: the side of the start tangent the far end is on (n0
            // points to the +r side).
            let plus_inside = n0.0 * (b.0 - a.0) + n0.1 * (b.1 - a.1) > 0.0;
            if tight && plus_inside {
                pc.line(pa, pb);
            } else {
                pc.quad(pa, q, pb);
            }
            pc.line(pb, mb);
            if tight && !plus_inside {
                pc.line(mb, ma);
            } else {
                pc.quad(mb, mq, ma);
            }
            pc.line(ma, pa);
        }
    }
    pc
}

/// `s`, split where it bends too tightly for one offset quadratic a side: where its radius of
/// curvature gets below twice `r`, into pieces turning at most 15° (their bands' inner sides fold
/// over, but stay within the stroke). Legacy 5.5's own cases never need this.
fn gentle(s: &Seg, r: f64) -> Vec<Seg> {
    let Some(c) = s.ctrl else { return vec![*s] };
    let (a, c, b) = (s.from.f(), c.f(), s.to.f());
    // B'(t) = 2((c − a) + t(a − 2c + b)); B'' = 2(a − 2c + b). |B' × B''| is constant, so
    // the tightest bend is where |B'| is least.
    let d0 = (c.0 - a.0, c.1 - a.1);
    let dd = (a.0 - 2.0 * c.0 + b.0, a.1 - 2.0 * c.1 + b.1);
    let l2 = dd.0 * dd.0 + dd.1 * dd.1;
    let t = if l2 > 0.0 {
        (-(d0.0 * dd.0 + d0.1 * dd.1) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let v = (2.0 * (d0.0 + t * dd.0), 2.0 * (d0.1 + t * dd.1));
    let cross = (4.0 * (d0.0 * dd.1 - d0.1 * dd.0)).abs();
    let speed = v.0.hypot(v.1);
    if cross == 0.0 || speed.powi(3) / cross >= 2.0 * r {
        return vec![*s];
    }
    let turn = {
        let d1 = (b.0 - c.0, b.1 - c.1);
        (d0.0 * d1.1 - d0.1 * d1.0)
            .atan2(d0.0 * d1.0 + d0.1 * d1.1)
            .abs()
    };
    let n = ((turn / (PI / 12.0)).ceil() as usize).clamp(2, 24);
    let at = |t: f64| {
        let u = 1.0 - t;
        (
            u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
            u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
        )
    };
    let pts: Vec<Pt> = (0..=n)
        .map(|k| match k {
            0 => s.from,
            k if k == n => s.to,
            k => {
                let p = at(k as f64 / n as f64);
                Pt::new(p.0.round() as i64, p.1.round() as i64)
            }
        })
        .collect();
    (0..n)
        .map(|k| {
            let (t0, t1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
            // Blossom: the control point of the piece from t0 to t1.
            let q = (
                (1.0 - t0) * (1.0 - t1) * a.0
                    + (t0 * (1.0 - t1) + t1 * (1.0 - t0)) * c.0
                    + t0 * t1 * b.0,
                (1.0 - t0) * (1.0 - t1) * a.1
                    + (t0 * (1.0 - t1) + t1 * (1.0 - t0)) * c.1
                    + t0 * t1 * b.1,
            );
            Seg::quad(
                pts[k],
                Pt::new(q.0.round() as i64, q.1.round() as i64),
                pts[k + 1],
            )
        })
        .filter(|s| !s.is_degenerate())
        .collect()
}

/// The direction (angle) in which segment `s` leaves its end `at_start ? from : to`.
fn leaving(s: &Seg, at_start: bool) -> f64 {
    let (p, q) = match (at_start, s.ctrl) {
        (true, Some(c)) => (s.from, c),
        (true, None) => (s.from, s.to),
        (false, Some(c)) => (s.to, c),
        (false, None) => (s.to, s.from),
    };
    let (p, q) = (p.f(), q.f());
    (q.1 - p.1).atan2(q.0 - p.0)
}

/// The fill outlining `segs` (strokes of one style), filled with `fill`.
pub fn outline(segs: &[Seg], style: Style, fill: u32) -> Map {
    union(&[(outline_pieces(segs, style), fill)])
}

/// Several styles' outlines as one map (`(segments, style, fill)` each); where they
/// overlap, the later one's fill.
pub fn outlines(groups: &[(Vec<Seg>, Style, u32)]) -> Map {
    let gs: Vec<(&[Seg], Style)> = groups
        .iter()
        .map(|(s, st, _)| (s.as_slice(), *st))
        .collect();
    let o: Vec<(Vec<Piece>, u32)> = pieces_of(&gs)
        .into_iter()
        .zip(groups)
        .map(|(ps, (_, _, fill))| (ps, *fill))
        .collect();
    union(&o)
}

/// Outlines as one map: one arrangement of all their pieces' edges, each face taking the
/// fill of the last outline covering it.
fn union(outlines: &[(Vec<Piece>, u32)]) -> Map {
    let segs: Vec<Seg> = outlines
        .iter()
        .flat_map(|(ps, _)| ps.iter())
        .flat_map(|p| p.segs.iter().copied())
        .collect();
    let edges: Vec<Edge> = cluster(&segs)
        .into_iter()
        .map(|seg| Edge {
            seg,
            fill0: 0,
            fill1: 0,
            stroke: 0,
        })
        .collect();
    join_collinear(crate::ops::fill_arrangement_by(&edges, |p| {
        outlines
            .iter()
            .rev()
            .find(|(ps, _)| ps.iter().any(|pc| winding(&pc.poly, p) != 0))
            .map_or(0, |(_, f)| *f)
    }))
}

/// End points closer than arranging merges meeting points (3 twips) as one point (the
/// first of them), dropping what collapses. Outlines make such points at joins turning a
/// little (a wedge a twip or two long) and where pieces nearly meet; arranging would merge
/// meeting points onto either of them and could lose the edges between.
fn cluster(segs: &[Seg]) -> Vec<Seg> {
    const NEAR: i64 = 3 * PER_TWIP;
    let cell = |p: Pt| (p.x.div_euclid(NEAR), p.y.div_euclid(NEAR));
    let mut grid: std::collections::HashMap<(i64, i64), Vec<Pt>> = Default::default();
    let mut rep = |p: Pt| -> Pt {
        let (cx, cy) = cell(p);
        let mut best: Option<(i64, Pt)> = None;
        for gx in cx - 1..=cx + 1 {
            for gy in cy - 1..=cy + 1 {
                for &q in grid.get(&(gx, gy)).map_or(&[][..], Vec::as_slice) {
                    let d = (q.x - p.x).pow(2) + (q.y - p.y).pow(2);
                    if d <= NEAR * NEAR && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, q));
                    }
                }
            }
        }
        match best {
            Some((_, q)) => q,
            None => {
                grid.entry((cx, cy)).or_default().push(p);
                p
            }
        }
    };
    segs.iter()
        .map(|s| Seg {
            from: rep(s.from),
            to: rep(s.to),
            ..*s
        })
        .filter(|s| s.from != s.to && !s.is_degenerate())
        .collect()
}

/// The closed pieces (bands, joins, caps) whose union is the outline of `segs`.
fn outline_pieces(segs: &[Seg], style: Style) -> Vec<Piece> {
    pieces_of(&[(segs, style)]).pop().unwrap_or_default()
}

/// The pieces of several styles' outlines (one list per style). Joins and caps are worked
/// out on all the strokes together: where strokes of two styles meet, the gaps between
/// them are closed once (by the wider style, or the later of two as wide), and a stroke
/// ending on another gets no cap there. (Closing each style's gaps on its own would put
/// caps and joins of one radius about one point, arcs touching the other style's offset
/// curves along a tangent, which arranging can't order.)
fn pieces_of(groups: &[(&[Seg], Style)]) -> Vec<Vec<Piece>> {
    let radius = |g: usize| groups[g].1.width / 2.0 * PER_TWIP as f64;
    let mut out: Vec<Vec<Piece>> = groups.iter().map(|_| Vec::new()).collect();
    // Directions leaving each vertex, with their style.
    let mut at: std::collections::BTreeMap<Pt, Vec<(f64, usize)>> = Default::default();
    for (g, (segs, _)) in groups.iter().enumerate() {
        let r = radius(g);
        if r <= 0.0 {
            continue;
        }
        for s in segs.iter().filter(|s| !s.is_degenerate()) {
            let parts = gentle(s, r);
            let tight = parts.len() > 1;
            for p in parts {
                out[g].push(band(&p, r, tight));
                at.entry(p.from).or_default().push((leaving(&p, true), g));
                at.entry(p.to).or_default().push((leaving(&p, false), g));
            }
        }
    }
    for (v, mut dirs) in at {
        let c = v.f();
        dirs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let n = dirs.len();
        for i in 0..n {
            let (a, ga) = dirs[i];
            let gb = dirs[(i + 1) % n].1;
            let gap = if n == 1 {
                TAU
            } else {
                (dirs[(i + 1) % n].0 - a).rem_euclid(TAU)
            };
            let sweep = gap - PI;
            // (Pieces of one curve meet at 180°, give or take rounding.)
            if sweep <= 1e-4 {
                continue;
            }
            let g = if radius(ga) > radius(gb) || (radius(ga) == radius(gb) && ga > gb) {
                ga
            } else {
                gb
            };
            let (style, r) = (groups[g].1, radius(g));
            let start = a + FRAC_PI_2;
            let mut pc = Piece::new();
            if n == 1 {
                match style.cap {
                    Cap::None => continue,
                    Cap::Square => {
                        let back = u(a + PI);
                        let p1 = add(c, u(start), r);
                        let p2 = add(c, u(start + PI), r);
                        pc.line(c, p1);
                        pc.line(p1, add(p1, back, r));
                        pc.line(add(p1, back, r), add(p2, back, r));
                        pc.line(add(p2, back, r), p2);
                        pc.line(p2, c);
                        out[g].push(pc);
                        continue;
                    }
                    Cap::Round => {}
                }
            }
            let p1 = add(c, u(start), r);
            let p2 = add(c, u(start + sweep), r);
            match style.join {
                _ if n == 1 => {
                    pc.line(c, p1);
                    pc.arc(c, r, start, sweep);
                    pc.line(p2, c);
                }
                Join::Round => {
                    pc.line(c, p1);
                    pc.arc(c, r, start, sweep);
                    pc.line(p2, c);
                }
                Join::Miter(limit) => {
                    let k = 1.0 / (sweep / 2.0).cos();
                    if k > limit {
                        continue;
                    }
                    let m = add(c, u(start + sweep / 2.0), r * k);
                    pc.line(c, p1);
                    pc.line(p1, m);
                    pc.line(m, p2);
                    pc.line(p2, c);
                }
                Join::Bevel => continue,
            }
            out[g].push(pc);
        }
    }
    out
}

/// Straight edges continuing each other through a vertex nothing else meets, with the same
/// fills and stroke, as one edge (where pieces of the union met in a straight side).
fn join_collinear(mut m: Map) -> Map {
    loop {
        let mut ends: std::collections::BTreeMap<Pt, Vec<usize>> = Default::default();
        for (i, e) in m.edges.iter().enumerate() {
            ends.entry(e.seg.from).or_default().push(i);
            ends.entry(e.seg.to).or_default().push(i);
        }
        let mut merged = None;
        for (v, es) in &ends {
            let &[i, j] = es.as_slice() else { continue };
            if i == j {
                continue;
            }
            // Oriented a → v → b.
            let orient = |e: Edge, into: bool| {
                let at_end = if into {
                    e.seg.to == *v
                } else {
                    e.seg.from == *v
                };
                if at_end {
                    e
                } else {
                    Edge {
                        seg: e.seg.reversed(),
                        fill0: e.fill1,
                        fill1: e.fill0,
                        ..e
                    }
                }
            };
            let (e1, e2) = (orient(m.edges[i], true), orient(m.edges[j], false));
            if e1.seg.ctrl.is_some()
                || e2.seg.ctrl.is_some()
                || (e1.fill0, e1.fill1, e1.stroke) != (e2.fill0, e2.fill1, e2.stroke)
            {
                continue;
            }
            let (a, b) = (e1.seg.from, e2.seg.to);
            let (d1, d2) = ((v.x - a.x, v.y - a.y), (b.x - v.x, b.y - v.y));
            let cross = d1.0 as i128 * d2.1 as i128 - d1.1 as i128 * d2.0 as i128;
            let dot = d1.0 as i128 * d2.0 as i128 + d1.1 as i128 * d2.1 as i128;
            if cross == 0 && dot > 0 && a != b {
                merged = Some((
                    i,
                    j,
                    Edge {
                        seg: Seg::line(a, b),
                        ..e1
                    },
                ));
                break;
            }
        }
        let Some((i, j, e)) = merged else { return m };
        m.edges[i] = e;
        m.edges.remove(j);
    }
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

/// Convert Lines to Fills on a merge shape: the strokes of `edges` (indices into `m`)
/// become fills. `style_of(stroke)` gives a stroke style's outline style and the fill style
/// to use for it (`None`: leave that stroke alone). The strokes are removed and each style's
/// outline is drawn onto what is left, as a fill of that colour.
pub fn convert(m: &Map, edges: &[usize], style_of: impl Fn(u32) -> Option<(Style, u32)>) -> Map {
    let mut groups: Vec<(u32, Vec<Seg>)> = Vec::new();
    let mut base = m.clone();
    for &i in edges {
        let Some(e) = m.edges.get(i) else { continue };
        if e.stroke == 0 || style_of(e.stroke).is_none() {
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == e.stroke) {
            Some(g) => g.1.push(e.seg),
            None => groups.push((e.stroke, vec![e.seg])),
        }
        base.edges[i].stroke = 0;
    }
    if groups.is_empty() {
        return m.clone();
    }
    base.edges.retain(|e| e.fill0 != e.fill1 || e.stroke != 0);
    // All styles' outlines in one arrangement (drawing them one over another meets their
    // nearly coincident edges as old against new, which merge drawing handles badly), then
    // drawn onto the shape once. Where outlines overlap, the later style's fill wins.
    let groups: Vec<(Vec<Seg>, Style, u32)> = groups
        .into_iter()
        .filter_map(|(stroke, segs)| {
            let (style, fill) = style_of(stroke)?;
            Some((segs, style, fill))
        })
        .collect();
    crate::ops::draw(&base, &outlines(&groups))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::fill_at;

    const K: f64 = PER_TWIP as f64;

    fn tw(x: f64, y: f64) -> Pt {
        Pt::new((x * K) as i64, (y * K) as i64)
    }

    fn round() -> Style {
        Style {
            width: 200.0,
            cap: Cap::Round,
            join: Join::Round,
        }
    }

    #[test]
    fn a_line_with_round_caps_is_a_capsule_of_four_arcs_a_side() {
        // As legacy 5.5's c_line: 10 px from (10, 10) to (110, 60).
        let m = outline(
            &[Seg::line(tw(200.0, 200.0), tw(2200.0, 1200.0))],
            round(),
            1,
        );
        assert!(m.check().is_empty(), "{:?}", m.check());
        assert_eq!(m.edges.iter().filter(|e| e.seg.ctrl.is_some()).count(), 8);
        assert_eq!(m.edges.len(), 10);
        // Legacy 5.5's first cap point.
        assert!(
            m.edges
                .iter()
                .any(|e| e.seg.from == tw(244.5, 110.5) || e.seg.to == tw(244.5, 110.5))
        );
        let f = m.faces();
        assert_eq!(fill_at(&m, &f, (1200.0 * K, 700.0 * K)), 1);
        assert_eq!(fill_at(&m, &f, (140.0 * K, 140.0 * K)), 1);
        assert_eq!(fill_at(&m, &f, (1200.0 * K, 900.0 * K)), 0);
    }

    #[test]
    fn corners_join_by_style() {
        let segs = [
            Seg::line(tw(0.0, 0.0), tw(2000.0, 0.0)),
            Seg::line(tw(2000.0, 0.0), tw(2000.0, 1600.0)),
        ];
        let st = |cap, join| Style {
            width: 160.0,
            cap,
            join,
        };
        let corner = (2070.0 * K, -70.0 * K);
        let notch = (2040.0 * K, -40.0 * K);
        for (cap, join, want_corner, want_notch, n_edges) in [
            (Cap::Round, Join::Round, 0, 1, 14),
            (Cap::Square, Join::Miter(3.0), 1, 1, 6),
            (Cap::None, Join::Bevel, 0, 0, 8),
        ] {
            let m = outline(&segs, st(cap, join), 1);
            assert!(m.check().is_empty(), "{join:?} {:?}", m.check());
            let f = m.faces();
            assert_eq!(fill_at(&m, &f, corner), want_corner, "{join:?}");
            assert_eq!(fill_at(&m, &f, notch), want_notch, "{join:?}");
            // As many edges as legacy 5.5's (c_corner, c_square_miter, c_none_bevel).
            assert_eq!(m.edges.len(), n_edges, "{join:?}");
        }
    }

    #[test]
    fn converting_a_stroked_rectangle_gives_a_ring() {
        let m = crate::ops::rect(0, 0, 2000, 2000, 1, 1);
        let all: Vec<usize> = (0..m.edges.len()).collect();
        let st = Style {
            width: 80.0,
            ..round()
        };
        let out = convert(&m, &all, |_| Some((st, 2)));
        assert!(out.check().is_empty(), "{:?}", out.check());
        assert!(out.edges.iter().all(|e| e.stroke == 0));
        let f = out.faces();
        assert_eq!(fill_at(&out, &f, (1000.0 * K, 1000.0 * K)), 1);
        assert_eq!(fill_at(&out, &f, (1000.0 * K, 20.0 * K)), 2);
        assert_eq!(fill_at(&out, &f, (1000.0 * K, -20.0 * K)), 2);
        assert_eq!(fill_at(&out, &f, (1000.0 * K, -60.0 * K)), 0);
        // In legacy 5.5: 12 outer edges (4 sides, 4 × 2 corner arcs), 4 inner.
        assert_eq!(out.edges.len(), 16);
    }
}
