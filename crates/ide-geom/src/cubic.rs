//! Editing shapes through legacy 5.5's cubic source records (`<Edge cubics>`, see
//! `ide_xfl::cubics`), as legacy 5.5's Subselection tool does for paths drawn with the Pen (and the
//! Brush, and Optimize): the anchors are the cubics' ends (the joints between the quadratics
//! standing in for a cubic are hidden), each anchor has the cubic handles of the segments meeting
//! there, and moving an anchor or a handle reshapes the cubic and replaces its quadratics.

use crate::map::{Edge, Map};
use crate::seg::{PER_TWIP, Pt, Seg};
use ide_xfl::cubics::Record;
use std::collections::HashMap;

/// A cubic segment of a shape: its four points (edge units) and the edges standing in for
/// it, in order from its start (`true`: the edge runs that way too).
#[derive(Debug, Clone, PartialEq)]
pub struct CubicSeg {
    pub pts: [(f64, f64); 4],
    pub edges: Vec<(usize, bool)>,
}

impl CubicSeg {
    fn oriented(&self, m: &Map, k: usize) -> Seg {
        let (i, fwd) = self.edges[k];
        if fwd {
            m.edges[i].seg
        } else {
            m.edges[i].seg.reversed()
        }
    }

    /// Where it starts and ends, as the map has those points.
    pub fn ends(&self, m: &Map) -> (Pt, Pt) {
        (
            self.oriented(m, 0).from,
            self.oriented(m, self.edges.len() - 1).to,
        )
    }
}

/// The records of `recs` whose quadratic pieces are all edges of `m` (within a twip), each
/// with its edges.
pub fn match_records(m: &Map, recs: &[Record]) -> Vec<CubicSeg> {
    let tw = |v: i64| (v as f64 / PER_TWIP as f64).round() as i64;
    let key = |p: Pt| (tw(p.x), tw(p.y));
    let kc = |p: ide_xfl::cubics::P| (tw(i64::from(p.0.0)), tw(i64::from(p.1.0)));
    let near = |a: Pt, b: ide_xfl::cubics::P| {
        (a.x - i64::from(b.0.0)).abs() <= PER_TWIP && (a.y - i64::from(b.1.0)).abs() <= PER_TWIP
    };
    type Ends = ((i64, i64), (i64, i64));
    let mut by_ends: HashMap<Ends, Vec<(usize, bool)>> = HashMap::new();
    for (i, e) in m.edges.iter().enumerate() {
        let (a, b) = (key(e.seg.from), key(e.seg.to));
        by_ends.entry((a, b)).or_default().push((i, true));
        by_ends.entry((b, a)).or_default().push((i, false));
    }
    let f = |p: ide_xfl::cubics::P| (f64::from(p.0.0), f64::from(p.1.0));
    let mut out = Vec::new();
    for r in recs {
        if r.cubic.len() != 3 {
            continue;
        }
        let quads = r.quads();
        let mut edges = Vec::new();
        let ok = !quads.is_empty()
            && quads.iter().all(|&(a, c, b)| {
                let hit = by_ends.get(&(kc(a), kc(b))).and_then(|v| {
                    v.iter().copied().find(|&(i, _)| {
                        !edges.iter().any(|&(j, _)| j == i)
                            && match (m.edges[i].seg.ctrl, c) {
                                (None, None) => true,
                                (Some(p), Some(q)) => near(p, q),
                                _ => false,
                            }
                    })
                });
                hit.map(|h| edges.push(h)).is_some()
            });
        if ok {
            out.push(CubicSeg {
                pts: [f(r.start), f(r.cubic[0]), f(r.cubic[1]), f(r.cubic[2])],
                edges,
            });
        }
    }
    out
}

/// The Subselection tool's anchors: the map's vertices, less the joints inside a cubic
/// segment (where only its own two edges meet).
pub fn anchors(m: &Map, segs: &[CubicSeg]) -> Vec<Pt> {
    let mut degree: HashMap<Pt, usize> = HashMap::new();
    for e in &m.edges {
        *degree.entry(e.seg.from).or_default() += 1;
        *degree.entry(e.seg.to).or_default() += 1;
    }
    let mut hidden = std::collections::HashSet::new();
    for s in segs {
        for k in 0..s.edges.len().saturating_sub(1) {
            let p = s.oriented(m, k).to;
            if degree.get(&p) == Some(&2) {
                hidden.insert(p);
            }
        }
    }
    let mut v: Vec<Pt> = degree.into_keys().filter(|p| !hidden.contains(p)).collect();
    v.sort_unstable();
    v
}

/// The cubic handles at anchor `v`: (segment, 1 for its first control point or 2 for its second,
/// where it is). Handles drawn back onto the anchor aren't shown, as in legacy 5.5.
pub fn handles_at(m: &Map, segs: &[CubicSeg], v: Pt) -> Vec<(usize, usize, (f64, f64))> {
    let mut out = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let (a, b) = s.ends(m);
        let at = |p: (f64, f64)| (p.0 - v.f().0).hypot(p.1 - v.f().1) < 1.0;
        if a == v && !at(s.pts[1]) {
            out.push((i, 1, s.pts[1]));
        }
        if b == v && !at(s.pts[2]) {
            out.push((i, 2, s.pts[2]));
        }
    }
    out
}

/// What a cubic-aware Subselection drag moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grab {
    /// An anchor: the edges ending there follow, cubics with their handles (as legacy 5.5 moves an
    /// anchor's handles with it).
    Anchor(Pt),
    /// Control point 1 or 2 of cubic segment `seg`; `alone` (Alt): the other handle at the
    /// point stays.
    Handle {
        seg: usize,
        which: usize,
        alone: bool,
    },
}

/// The segments' points after a drag of `grab` to `to` (edge units), and which changed.
pub fn moved(m: &Map, segs: &[CubicSeg], grab: Grab, to: Pt) -> Vec<(usize, [(f64, f64); 4])> {
    let mut out = Vec::new();
    match grab {
        Grab::Anchor(v) => {
            let d = (to.f().0 - v.f().0, to.f().1 - v.f().1);
            for (i, s) in segs.iter().enumerate() {
                let (a, b) = s.ends(m);
                if a != v && b != v {
                    continue;
                }
                let mut p = s.pts;
                if a == v {
                    p[0] = to.f();
                    p[1] = (p[1].0 + d.0, p[1].1 + d.1);
                }
                if b == v {
                    p[3] = to.f();
                    p[2] = (p[2].0 + d.0, p[2].1 + d.1);
                }
                out.push((i, p));
            }
        }
        Grab::Handle { seg, which, alone } => {
            let Some(s) = segs.get(seg) else {
                return out;
            };
            let which = which.clamp(1, 2);
            let mut p = s.pts;
            let h = p[which];
            p[which] = to.f();
            out.push((seg, p));
            // A smooth point (its two handles in line): the other handle turns with this one,
            // keeping its length; Alt (`alone`), or a corner, moves this one only.
            if alone {
                return out;
            }
            let (a, b) = s.ends(m);
            let v = if which == 1 { a } else { b };
            let vf = v.f();
            let (dh, dt) = ((h.0 - vf.0, h.1 - vf.1), (to.f().0 - vf.0, to.f().1 - vf.1));
            let (lh, lt) = (dh.0.hypot(dh.1), dt.0.hypot(dt.1));
            if lh < 1.0 || lt < 1.0 {
                return out;
            }
            let other = handles_at(m, segs, v)
                .into_iter()
                .filter(|&(i, w, _)| (i, w) != (seg, which))
                .find(|&(_, _, o)| {
                    let d = (o.0 - vf.0, o.1 - vf.1);
                    let l = d.0.hypot(d.1);
                    // Opposite within a degree.
                    l >= 1.0 && (d.0 * dh.0 + d.1 * dh.1) / (l * lh) < -(1f64.to_radians().cos())
                });
            if let Some((i, w, o)) = other {
                let l = (o.0 - vf.0).hypot(o.1 - vf.1);
                let q = (vf.0 - dt.0 / lt * l, vf.1 - dt.1 / lt * l);
                if let Some(e) = out.iter_mut().find(|(k, _)| *k == i) {
                    e.1[w] = q;
                } else {
                    let mut p = segs[i].pts;
                    p[w] = q;
                    out.push((i, p));
                }
            }
        }
    }
    out
}

/// A drag of `grab` to `to` (edge units) applied: the edited cubics' quadratics (as legacy 5.5
/// makes them, [`crate::pen::legacy_cubic_segs`]) replace their old edges, other edges ending at a
/// moved anchor follow it, and the map is put right ([`crate::ops::reshape_with`]). Also gives the
/// edited cubics' new records.
pub fn edit(m: &Map, segs: &[CubicSeg], grab: Grab, to: Pt) -> (Map, Vec<Record>) {
    let k = PER_TWIP as f64;
    let changes = moved(m, segs, grab, to);
    let mut changed: Vec<(usize, Seg)> = Vec::new();
    let mut added: Vec<Edge> = Vec::new();
    let mut records = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for (i, p) in &changes {
        let s = &segs[*i];
        let (a, b) = s.ends(m);
        let start = if matches!(grab, Grab::Anchor(v) if v == a) {
            to
        } else {
            a
        };
        let end = if matches!(grab, Grab::Anchor(v) if v == b) {
            to
        } else {
            b
        };
        let twp = |q: (f64, f64)| (q.0 / k, q.1 / k);
        let c = [twp(p[0]), twp(p[1]), twp(p[2]), twp(p[3])];
        let mut new = crate::pen::legacy_cubic_segs(c);
        if new.is_empty() {
            new.push(Seg::line(start, end));
        }
        new[0].from = start;
        let n = new.len();
        new[n - 1].to = end;
        records.push(crate::pen::record(c, &new));
        let (i0, fwd0) = s.edges[0];
        let e0 = m.edges[i0];
        let (left, right) = if fwd0 {
            (e0.fill0, e0.fill1)
        } else {
            (e0.fill1, e0.fill0)
        };
        for (j, &(ei, fwd)) in s.edges.iter().enumerate() {
            taken.insert(ei);
            let seg = match new.get(j) {
                Some(&g) if fwd => g,
                Some(&g) => g.reversed(),
                None => Seg::line(m.edges[ei].seg.from, m.edges[ei].seg.from),
            };
            changed.push((ei, seg));
        }
        for g in new.iter().skip(s.edges.len()) {
            added.push(Edge {
                seg: *g,
                fill0: left,
                fill1: right,
                stroke: e0.stroke,
            });
        }
    }
    if let Grab::Anchor(v) = grab {
        for (i, e) in m.edges.iter().enumerate() {
            if taken.contains(&i) || (e.seg.from != v && e.seg.to != v) {
                continue;
            }
            let mv = |p: Pt| if p == v { to } else { p };
            changed.push((
                i,
                Seg {
                    from: mv(e.seg.from),
                    to: mv(e.seg.to),
                    ..e.seg
                },
            ));
        }
    }
    if changed.is_empty() && added.is_empty() {
        return (m.clone(), Vec::new());
    }
    (crate::ops::reshape_with(m, &changed, &added), records)
}

/// A cubic's four points (edge units).
type Cubic = [(f64, f64); 4];

/// The point of cubic `p` at `t`.
fn at(p: &[(f64, f64); 4], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    (
        w[0] * p[0].0 + w[1] * p[1].0 + w[2] * p[2].0 + w[3] * p[3].0,
        w[0] * p[0].1 + w[1] * p[1].1 + w[2] * p[2].1 + w[3] * p[3].1,
    )
}

/// To whole twips, as legacy 5.5 keeps the points the anchor tools make.
fn snap(p: (f64, f64)) -> (f64, f64) {
    let k = PER_TWIP as f64;
    ((p.0 / k).round() * k, (p.1 / k).round() * k)
}

/// Where `segs[i]` is nearest `p` (edge units): parameter and distance.
fn nearest(seg: &CubicSeg, p: (f64, f64)) -> (f64, f64) {
    let d = |t: f64| {
        let q = at(&seg.pts, t);
        (q.0 - p.0).hypot(q.1 - p.1)
    };
    let mut best = (0.0, d(0.0));
    for i in 1..=200 {
        let t = f64::from(i) / 200.0;
        if d(t) < best.1 {
            best = (t, d(t));
        }
    }
    let (mut lo, mut hi) = ((best.0 - 0.005).max(0.0), (best.0 + 0.005).min(1.0));
    for _ in 0..40 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if d(a) < d(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    let t = (lo + hi) / 2.0;
    (t, d(t))
}

/// Cubic segments rewritten: each `(index, new points)` replaced by the cubics given (one, or two
/// when split), their quadratics as legacy 5.5 makes them; the map put right. The new records come
/// back with it.
fn rewrite(m: &Map, segs: &[CubicSeg], new: &[(usize, Vec<Cubic>)]) -> (Map, Vec<Record>) {
    let k = PER_TWIP as f64;
    let mut changed: Vec<(usize, Seg)> = Vec::new();
    let mut added: Vec<Edge> = Vec::new();
    let mut records = Vec::new();
    for (i, cubics) in new {
        let s = &segs[*i];
        let (a, b) = s.ends(m);
        let mut out: Vec<Seg> = Vec::new();
        for (j, c) in cubics.iter().enumerate() {
            let twp = |q: (f64, f64)| (q.0 / k, q.1 / k);
            let ct = [twp(c[0]), twp(c[1]), twp(c[2]), twp(c[3])];
            let mut g = crate::pen::legacy_cubic_segs(ct);
            if g.is_empty() {
                continue;
            }
            // Keep the path joined: the first and last ends exactly where they were.
            if j == 0 {
                g[0].from = a;
            }
            if j + 1 == cubics.len() {
                let n = g.len();
                g[n - 1].to = b;
            }
            if let Some(last) = out.last() {
                g[0].from = last.to;
            }
            records.push(crate::pen::record(ct, &g));
            out.extend(g);
        }
        let (i0, fwd0) = s.edges[0];
        let e0 = m.edges[i0];
        let (left, right) = if fwd0 {
            (e0.fill0, e0.fill1)
        } else {
            (e0.fill1, e0.fill0)
        };
        for (j, &(ei, fwd)) in s.edges.iter().enumerate() {
            let seg = match out.get(j) {
                Some(&g) if fwd => g,
                Some(&g) => g.reversed(),
                None => Seg::line(m.edges[ei].seg.from, m.edges[ei].seg.from),
            };
            changed.push((ei, seg));
        }
        for g in out.iter().skip(s.edges.len()) {
            added.push(Edge {
                seg: *g,
                fill0: left,
                fill1: right,
                stroke: e0.stroke,
            });
        }
    }
    (crate::ops::reshape_with(m, &changed, &added), records)
}

/// The Add Anchor Point tool at `p` (edge units): the cubic segment within `reach` of it split
/// where it passes nearest (de Casteljau; legacy 5.5's points then to whole twips). `None` when
/// no cubic is that near.
pub fn add_anchor(
    m: &Map,
    segs: &[CubicSeg],
    p: (f64, f64),
    reach: f64,
) -> Option<(Map, Vec<Record>)> {
    let (i, (t, _)) = segs
        .iter()
        .enumerate()
        .map(|(i, s)| (i, nearest(s, p)))
        .filter(|(_, (t, d))| *d <= reach && *t > 0.001 && *t < 0.999)
        .min_by(|a, b| a.1.1.total_cmp(&b.1.1))?;
    let [p0, c1, c2, p3] = segs[i].pts;
    let lerp = |a: (f64, f64), b: (f64, f64)| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let (q0, q1, q2) = (lerp(p0, c1), lerp(c1, c2), lerp(c2, p3));
    let (r0, r1) = (lerp(q0, q1), lerp(q1, q2));
    let mid = snap(lerp(r0, r1));
    let left = [p0, snap(q0), snap(r0), mid];
    let right = [mid, snap(r1), snap(q2), p3];
    Some(rewrite(m, segs, &[(i, vec![left, right])]))
}

/// The Delete Anchor Point tool on anchor `v`: the two cubic segments meeting there joined into one
/// that keeps their outer handles (legacy 5.5, job m4-gui-anchor). `None` unless exactly two cubics
/// meet at `v`, of the same fills and stroke, and nothing else does.
pub fn delete_anchor(m: &Map, segs: &[CubicSeg], v: Pt) -> Option<(Map, Vec<Record>)> {
    let at_v: Vec<usize> = (0..segs.len())
        .filter(|&i| {
            let (a, b) = segs[i].ends(m);
            a == v || b == v
        })
        .collect();
    let degree = m
        .edges
        .iter()
        .filter(|e| e.seg.from == v || e.seg.to == v)
        .count();
    let [i, j] = at_v[..] else { return None };
    if degree != 2 || i == j {
        return None;
    }
    // Oriented so the first ends at v and the second starts there.
    let toward = |k: usize| {
        let (a, _) = segs[k].ends(m);
        let mut p = segs[k].pts;
        if a == v {
            p.reverse();
        }
        p
    };
    let away = |k: usize| {
        let (_, b) = segs[k].ends(m);
        let mut p = segs[k].pts;
        if b == v {
            p.reverse();
        }
        p
    };
    let (a, b) = (toward(i), away(j));
    let joined = [a[0], a[1], b[2], b[3]];
    // The joined cubic takes the first one's edges and runs its way; the second's go.
    let first_fwd = segs[i].ends(m).1 == v;
    let joined = if first_fwd {
        joined
    } else {
        [joined[3], joined[2], joined[1], joined[0]]
    };
    let mut merged = segs[i].clone();
    let other: Vec<(usize, bool)> = segs[j].edges.clone();
    // Lay the second segment's edges after the first's in its direction of travel, so the
    // rewrite replaces them all.
    let second_fwd = segs[j].ends(m).0 == v;
    let mut tail = other;
    if second_fwd != first_fwd {
        tail.reverse();
        for e in &mut tail {
            e.1 = !e.1;
        }
    }
    if first_fwd {
        merged.edges.extend(tail);
    } else {
        tail.extend(merged.edges);
        merged.edges = tail;
    }
    merged.pts = joined;
    let mut all: Vec<CubicSeg> = segs.to_vec();
    all[i] = merged;
    Some(rewrite(m, &all, &[(i, vec![joined])]))
}

/// `segs` and, after them, the lines and curves at `v` that aren't part of one, as cubics: a line
/// with its handles on its ends, a quadratic raised a degree (as legacy 5.5 takes every edge the
/// Subselection tool changes).
fn with_plain(m: &Map, segs: &[CubicSeg], v: Pt) -> Vec<CubicSeg> {
    let mut out = segs.to_vec();
    for (i, e) in m.edges.iter().enumerate() {
        if (e.seg.from != v && e.seg.to != v)
            || segs.iter().any(|s| s.edges.iter().any(|&(k, _)| k == i))
        {
            continue;
        }
        let (a, b) = (e.seg.from.f(), e.seg.to.f());
        let (c, d) = match e.seg.ctrl {
            None => (a, b),
            Some(q) => {
                let up = |p: (f64, f64)| {
                    snap((
                        p.0 + (q.f().0 - p.0) * 2.0 / 3.0,
                        p.1 + (q.f().1 - p.1) * 2.0 / 3.0,
                    ))
                };
                (up(a), up(b))
            }
        };
        out.push(CubicSeg {
            pts: [a, c, d, b],
            edges: vec![(i, true)],
        });
    }
    out
}

/// The Convert Anchor Point tool on anchor `v`, or an Alt-drag of it with the Subselection tool: a
/// click (`drag` None) takes its handles back onto it (a corner); a drag to `d` pulls out smooth
/// handles, the first segment at `v` getting `d` and the other its mirror image (legacy 5.5, job
/// m4-gui-anchor). `None` where nothing changes.
pub fn convert_anchor(
    m: &Map,
    segs: &[CubicSeg],
    v: Pt,
    drag: Option<Pt>,
) -> Option<(Map, Vec<Record>)> {
    let vf = v.f();
    let all = with_plain(m, segs, v);
    let mut new = Vec::new();
    let mut first = true;
    let mut handle = || match drag {
        None => vf,
        Some(d) if std::mem::take(&mut first) => d.f(),
        Some(d) => snap((2.0 * vf.0 - d.f().0, 2.0 * vf.1 - d.f().1)),
    };
    let mut changed = false;
    for (i, s) in all.iter().enumerate() {
        let (a, b) = s.ends(m);
        if a != v && b != v {
            continue;
        }
        let mut p = s.pts;
        if a == v {
            p[1] = handle();
        }
        if b == v {
            p[2] = handle();
        }
        changed |= p != s.pts;
        new.push((i, vec![p]));
    }
    changed.then(|| rewrite(m, &all, &new))
}

/// The outline edge `edge` belongs to, with its fill and what lies in it, moved by `d` (edge units,
/// to whole twips): a drag of a line or curve with the Subselection tool, which bends nothing. It
/// merges where it lands. Also the records of the cubics moved.
pub fn move_outline(m: &Map, segs: &[CubicSeg], edge: usize, d: (f64, f64)) -> (Map, Vec<Record>) {
    let group = crate::select::hang_together(m);
    let Some(&g) = group.get(edge) else {
        return (m.clone(), Vec::new());
    };
    let d = snap(d);
    let mut part = crate::select::Part::default();
    for (i, e) in m.edges.iter().enumerate().filter(|(i, _)| group[*i] == g) {
        if e.fill1 != 0 {
            part.sides.push(crate::map::Half { edge: i, fwd: true });
        }
        if e.fill0 != 0 {
            part.sides.push(crate::map::Half {
                edge: i,
                fwd: false,
            });
        }
        if e.stroke != 0 {
            part.strokes.push(i);
        }
    }
    let k = PER_TWIP as f64;
    let records = segs
        .iter()
        .filter(|s| s.edges.iter().all(|&(i, _)| group.get(i) == Some(&g)))
        .map(|s| {
            let quads: Vec<Seg> = (0..s.edges.len())
                .map(|j| s.oriented(m, j).shifted(d))
                .collect();
            crate::pen::record(s.pts.map(|p| ((p.0 + d.0) / k, (p.1 + d.1) / k)), &quads)
        })
        .collect();
    let px = 20.0 * k;
    (
        crate::select::move_part(m, &part, d.0 / px, d.1 / px),
        records,
    )
}

/// `m` and `segs` with the outline of `edge` at `d` from its place, before it is dropped: what
/// a drag shows.
pub fn outline_at(m: &Map, segs: &[CubicSeg], edge: usize, d: (f64, f64)) -> (Map, Vec<CubicSeg>) {
    let group = crate::select::hang_together(m);
    let d = snap(d);
    let goes = |i: usize| group.get(i).is_some_and(|g| Some(g) == group.get(edge));
    let mut out = m.clone();
    for (i, e) in out.edges.iter_mut().enumerate() {
        if goes(i) {
            e.seg = e.seg.shifted(d);
        }
    }
    let segs = segs
        .iter()
        .map(|s| {
            let mut s = s.clone();
            if s.edges.iter().all(|&(i, _)| goes(i)) {
                s.pts = s.pts.map(|p| (p.0 + d.0, p.1 + d.1));
            }
            s
        })
        .collect();
    (out, segs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pen::{Anchor, cubic_records, shape};

    fn smooth(p: (f64, f64), h: (f64, f64)) -> Anchor {
        Anchor {
            p,
            cout: Some(h),
            cin: Some((2.0 * p.0 - h.0, 2.0 * p.1 - h.1)),
        }
    }

    #[test]
    fn pen_paths_edit_as_cubics() {
        // An open S of two cubics, stroked.
        let a = [
            smooth((1000.0, 2000.0), (1800.0, 800.0)),
            smooth((3000.0, 2000.0), (3800.0, 3200.0)),
            smooth((5000.0, 2000.0), (5800.0, 800.0)),
        ];
        let m = shape(&a, false, 10.0, 0, 1);
        let recs = cubic_records(&a, false, 10.0);
        let segs = match_records(&m, &recs);
        assert_eq!(segs.len(), 2);
        // Only the three pen anchors show.
        let tw = |x: i64, y: i64| Pt::twips(x, y);
        assert_eq!(
            anchors(&m, &segs),
            vec![tw(1000, 2000), tw(3000, 2000), tw(5000, 2000)]
        );
        // The middle anchor has both cubics' handles.
        let h = handles_at(&m, &segs, tw(3000, 2000));
        assert_eq!(h.len(), 2);
        // Moving it: both cubics follow, handles moved along, map valid, new records match.
        let (out, new_recs) = edit(&m, &segs, Grab::Anchor(tw(3000, 2000)), tw(3000, 2600));
        assert!(out.check().is_empty(), "{:?}", out.check());
        assert_eq!(new_recs.len(), 2);
        let segs2 = match_records(&out, &new_recs);
        assert_eq!(segs2.len(), 2);
        assert_eq!(
            anchors(&out, &segs2),
            vec![tw(1000, 2000), tw(3000, 2600), tw(5000, 2000)]
        );
        let k = PER_TWIP as f64;
        // Its handles moved with it: the first cubic's second handle (2200, 800) by 600 down.
        assert_eq!(segs2[0].pts[2], (2200.0 * k, 1400.0 * k));
        // Moving a handle reshapes only that cubic.
        let (out, new_recs) = edit(
            &m,
            &segs,
            Grab::Handle {
                seg: 0,
                which: 1,
                alone: false,
            },
            tw(1000, 400),
        );
        assert!(out.check().is_empty());
        assert_eq!(new_recs.len(), 1);
        assert_eq!(
            match_records(&out, &new_recs)[0].pts[1],
            (1000.0 * k, 400.0 * k)
        );
    }
}
