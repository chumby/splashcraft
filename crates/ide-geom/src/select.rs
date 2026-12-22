//! Selecting parts of a merge-drawing shape with the Selection tool, and what can be done with
//! them, as legacy 5.5 does it:
//!
//! - A click on a fill selects that fill (one face, holes included); on a stroke, the run of
//!   stroke from corner to corner (through smooth joins of one stroke style).
//! - A double click selects the fill and the strokes around it, or the whole connected
//!   stroke of one style.
//! - Delete clears the selected fills and strokes; edges left with nothing on either side go.
//! - Moving cuts the selection out (its old place becomes empty) and drops it where it
//!   lands, where it merges like newly drawn shapes.

use crate::map::{Edge, Half, Map};
use crate::ops::{closest, draw, transform};
use crate::seg::{PER_TWIP, Pt, Seg};

/// A selected part of a shape: sides (half-edges whose right side is a selected fill),
/// edges whose stroke is selected, and an area (the Lasso's) whose contents are selected,
/// fills and strokes cut along its outline.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub sides: Vec<Half>,
    pub strokes: Vec<usize>,
    pub region: Option<Map>,
}

impl Part {
    pub fn is_empty(&self) -> bool {
        self.sides.is_empty() && self.strokes.is_empty() && self.region.is_none()
    }

    /// Everything inside `region` (a filled area, see [`crate::ops::lasso_region`]), if
    /// that is anything.
    pub fn within(m: &Map, region: Map) -> Option<Part> {
        let inside = crate::ops::clip(m, &region, true);
        (!inside.edges.is_empty()).then_some(Part {
            region: Some(region),
            ..Default::default()
        })
    }

    /// Both parts together.
    pub fn union(mut self, other: &Part) -> Part {
        if let Some(r) = &other.region {
            self.region = Some(match self.region.take() {
                Some(a) => draw(&a, r),
                None => r.clone(),
            });
        }
        for h in &other.sides {
            if !self.sides.contains(h) {
                self.sides.push(*h);
            }
        }
        for e in &other.strokes {
            if !self.strokes.contains(e) {
                self.strokes.push(*e);
            }
        }
        self
    }
}

/// The distance from `p` to edge `i`.
fn distance(m: &Map, i: usize, p: (f64, f64)) -> f64 {
    let s = &m.edges[i].seg;
    let v = Pt::new(p.0.round() as i64, p.1.round() as i64);
    let t = closest(s, v).unwrap_or(0.0).clamp(0.0, 1.0);
    let q = s.eval(t);
    (q.0 - p.0).hypot(q.1 - p.1)
}

/// The stroked edge nearest `p` within `reach` (1/256 twip).
fn stroke_at(m: &Map, p: (f64, f64), reach: f64) -> Option<usize> {
    (0..m.edges.len())
        .filter(|&i| m.edges[i].stroke != 0)
        .map(|i| (i, distance(m, i, p)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
}

/// The sides around the face `f` (its outer cycle and the outlines of what sits in it).
fn face_sides(m: &Map, faces: &crate::map::Faces, owner: &[Option<usize>], f: usize) -> Vec<Half> {
    faces
        .cycles
        .iter()
        .enumerate()
        .filter(|(i, _)| owner[*i] == Some(f))
        .flat_map(|(_, c)| c.halves.iter().copied())
        .filter(|&h| m.right_fill(h) != 0)
        .collect()
}

/// The run of stroke through edge `start`: on along edges with the same stroke style
/// through vertices where exactly two such edges meet; with `smooth`, only where they
/// continue without a corner.
fn stroke_run(m: &Map, start: usize, smooth: bool) -> Vec<usize> {
    use std::collections::HashMap;
    let style = m.edges[start].stroke;
    let mut at: HashMap<Pt, Vec<usize>> = HashMap::new();
    for (i, e) in m.edges.iter().enumerate() {
        if e.stroke == style && !e.seg.is_degenerate() {
            at.entry(e.seg.from).or_default().push(i);
            at.entry(e.seg.to).or_default().push(i);
        }
    }
    // The direction leaving vertex `v` along edge `i`.
    let leaving = |i: usize, v: Pt| {
        let s = m.edges[i].seg;
        let s = if s.from == v { s } else { s.reversed() };
        let d = s.start_vec();
        let n = (d.0 as f64).hypot(d.1 as f64).max(1.0);
        (d.0 as f64 / n, d.1 as f64 / n)
    };
    let mut run = vec![start];
    let mut stack = vec![start];
    while let Some(i) = stack.pop() {
        let e = m.edges[i].seg;
        for v in [e.from, e.to] {
            let Some(here) = at.get(&v) else { continue };
            if here.len() != 2 && smooth {
                continue;
            }
            for &j in here {
                if run.contains(&j) {
                    continue;
                }
                if smooth {
                    // A corner: the two directions leaving v are not opposite.
                    let (a, b) = (leaving(i, v), leaving(j, v));
                    if a.0 * b.0 + a.1 * b.1 > -0.99 {
                        continue;
                    }
                }
                run.push(j);
                stack.push(j);
            }
        }
    }
    run
}

/// A click of the Selection tool at `p` (1/256 twip): a stroke run within `reach`, else
/// the filled face there.
pub fn pick(m: &Map, p: (f64, f64), reach: f64) -> Option<Part> {
    if let Some(i) = stroke_at(m, p, reach) {
        return Some(Part {
            sides: Vec::new(),
            strokes: stroke_run(m, i, true),
            region: None,
        });
    }
    let faces = m.faces();
    let owner = m.face_of(&faces);
    let f = m.face_at(&faces, p)?;
    let sides = face_sides(m, &faces, &owner, f);
    (!sides.is_empty()).then_some(Part {
        sides,
        strokes: Vec::new(),
        region: None,
    })
}

/// A double click at `p`: a fill with the strokes around it, or a whole connected stroke.
pub fn pick_all(m: &Map, p: (f64, f64), reach: f64) -> Option<Part> {
    if let Some(i) = stroke_at(m, p, reach) {
        return Some(Part {
            sides: Vec::new(),
            strokes: stroke_run(m, i, false),
            region: None,
        });
    }
    let mut part = pick(m, p, reach)?;
    for h in &part.sides {
        if m.edges[h.edge].stroke != 0 && !part.strokes.contains(&h.edge) {
            part.strokes.push(h.edge);
        }
    }
    let more: Vec<usize> = part
        .strokes
        .clone()
        .into_iter()
        .flat_map(|i| stroke_run(m, i, false))
        .collect();
    part = part.union(&Part {
        sides: Vec::new(),
        strokes: more,
        region: None,
    });
    Some(part)
}

/// Removes edges that draw nothing (same fill both sides, no stroke).
fn tidy(mut m: Map) -> Map {
    m.edges.retain(|e| !(e.fill0 == e.fill1 && e.stroke == 0));
    m
}

/// Deletes the selected fills and strokes.
pub fn delete(m: &Map, part: &Part) -> Map {
    let out = delete_picked(m, part);
    match &part.region {
        Some(r) => crate::ops::clip(&out, r, false),
        None => out,
    }
}

fn delete_picked(m: &Map, part: &Part) -> Map {
    let mut out = m.clone();
    for h in &part.sides {
        let e = &mut out.edges[h.edge];
        if h.fwd {
            e.fill1 = 0;
        } else {
            e.fill0 = 0;
        }
    }
    for &i in &part.strokes {
        out.edges[i].stroke = 0;
    }
    tidy(out)
}

/// The map cut into the pieces that hang together: edges that meet, and whatever lies in a fill
/// with the fill around it. From the left, as legacy 5.5 puts them on layers (nearly: a shape with
/// another in it came last).
pub fn pieces(m: &Map) -> Vec<Map> {
    let mut out: Vec<(usize, Map)> = Vec::new();
    for (e, r) in m.edges.iter().zip(hang_together(m)) {
        match out.iter_mut().find(|(k, _)| *k == r) {
            Some((_, p)) => p.edges.push(*e),
            None => out.push((r, Map { edges: vec![*e] })),
        }
    }
    let left = |m: &Map| m.edges.iter().map(|e| e.seg.hull_box().0).min();
    out.sort_by_key(|(_, p)| left(p));
    out.into_iter().map(|(_, p)| p).collect()
}

/// For each edge, which of the [`pieces`] it is in (a number of no meaning of its own).
pub fn hang_together(m: &Map) -> Vec<usize> {
    let comp = m.components();
    let mut to: std::collections::HashMap<usize, usize> = Default::default();
    let root = |to: &std::collections::HashMap<usize, usize>, mut c: usize| {
        while let Some(&d) = to.get(&c) {
            c = d;
        }
        c
    };
    let faces = m.faces();
    let owner = m.face_of(&faces);
    for (i, c) in faces.cycles.iter().enumerate() {
        let (Some(h), Some(f)) = (c.halves.first(), owner[i]) else {
            continue;
        };
        if f == i || m.right_fill(*h) == 0 {
            continue;
        }
        let Some(g) = faces.cycles[f].halves.first() else {
            continue;
        };
        let (a, b) = (root(&to, comp[h.edge]), root(&to, comp[g.edge]));
        if a != b {
            to.insert(a, b);
        }
    }
    comp.iter().map(|&c| root(&to, c)).collect()
}

/// The edge nearest `p` within `reach` (edge units).
pub fn edge_at(m: &Map, p: (f64, f64), reach: f64) -> Option<usize> {
    (0..m.edges.len())
        .map(|i| (i, distance(m, i, p)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The selection as a shape of its own: selected fills inside their outlines (nothing
/// outside), selected strokes.
pub fn piece(m: &Map, part: &Part) -> Map {
    let picked = piece_picked(m, part);
    match &part.region {
        Some(r) => {
            let inside = crate::ops::clip(m, r, true);
            if picked.edges.is_empty() {
                inside
            } else {
                draw(&inside, &picked)
            }
        }
        None => picked,
    }
}

fn piece_picked(m: &Map, part: &Part) -> Map {
    let mut edges: Vec<crate::map::Edge> = Vec::new();
    let mut idx: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut get = |i: usize, edges: &mut Vec<crate::map::Edge>| {
        *idx.entry(i).or_insert_with(|| {
            edges.push(crate::map::Edge {
                fill0: 0,
                fill1: 0,
                stroke: 0,
                ..m.edges[i]
            });
            edges.len() - 1
        })
    };
    for h in &part.sides {
        let k = get(h.edge, &mut edges);
        let e = &m.edges[h.edge];
        if h.fwd {
            edges[k].fill1 = e.fill1;
        } else {
            edges[k].fill0 = e.fill0;
        }
    }
    for &i in &part.strokes {
        let k = get(i, &mut edges);
        edges[k].stroke = m.edges[i].stroke;
    }
    tidy(Map { edges })
}

/// Moves the selection by (`dx`, `dy`) pixels: cut out, then dropped and merged.
pub fn move_part(m: &Map, part: &Part, dx: f64, dy: f64) -> Map {
    transform_part(m, part, [1.0, 0.0, 0.0, 1.0, dx, dy])
}

/// Transforms the selection by `by` (`a b c d tx ty`, the translation in pixels): cut out,
/// transformed, then dropped and merged like new drawing, so a fill covers the strokes it now lies
/// over (Free Transform on part of a shape).
pub fn transform_part(m: &Map, part: &Part, by: [f64; 6]) -> Map {
    let [a, b, c, d, tx, ty] = by;
    warp_part(m, part, |p| {
        transform(p, [a, b, c, d, tx * 20.0, ty * 20.0])
    })
}

/// The selection cut out, changed by `warp` (Distort, Envelope, or any transform), then dropped and
/// merged like new drawing.
pub fn warp_part(m: &Map, part: &Part, warp: impl FnOnce(&Map) -> Map) -> Map {
    let base = delete(m, part);
    draw(&base, &warp(&piece(m, part)))
}

/// The edges of `m` that stay where they are when `parts` are dragged away: what those snap
/// to in their own shape.
pub fn staying(m: &Map, parts: &[&Part]) -> Vec<crate::Seg> {
    let key = |s: &crate::Seg| {
        let (a, b) = ((s.from.x, s.from.y), (s.to.x, s.to.y));
        (a.min(b), a.max(b), s.ctrl.map(|c| (c.x, c.y)))
    };
    let mut gone = std::collections::HashSet::new();
    // Cut pieces (a marquee's) hold parts of edges: those go by their middles.
    let mut middles = Vec::new();
    for part in parts {
        for e in &piece(m, part).edges {
            gone.insert(key(&e.seg));
            if part.region.is_some() {
                middles.push(e.seg.eval(0.5));
            }
        }
    }
    (0..m.edges.len())
        .filter(|&i| {
            !gone.contains(&key(&m.edges[i].seg))
                && !middles.iter().any(|&p| distance(m, i, p) < PER_TWIP as f64)
        })
        .map(|i| m.edges[i].seg)
        .collect()
}

/// The bounds of a map's edges (pixels: x0, y0, x1, y1; stroke widths left out), curves
/// measured along themselves rather than by their control points. `None` for no edges.
pub fn bounds(m: &Map) -> Option<(f64, f64, f64, f64)> {
    let k = 20.0 * PER_TWIP as f64;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for e in &m.edges {
        pts.push(e.seg.from.f());
        if e.seg.ctrl.is_some() {
            e.seg.flatten(16, &mut pts);
        }
        pts.push(e.seg.to.f());
    }
    let first = *pts.first()?;
    let b = pts
        .iter()
        .fold((first.0, first.1, first.0, first.1), |b, p| {
            (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
        });
    Some((b.0 / k, b.1 / k, b.2 / k, b.3 / k))
}

/// After [`move_part`]: the part of the new map `m` that is the dropped `piece` (the old piece
/// moved), so it stays selected as legacy 5.5 keeps a dragged selection. Fill sides whose fill lies
/// in the piece's fill, and strokes lying along the piece's strokes. `None` for nothing, or for
/// maps too big to check this way.
pub fn reselect(m: &Map, piece: &Map) -> Option<Part> {
    if m.edges.len() > 4000 || piece.edges.is_empty() {
        return None;
    }
    let (faces, piece_faces) = (m.faces(), piece.faces());
    // A small step off an edge's middle: an eighth of a twip.
    let eps = PER_TWIP as f64 / 8.0;
    let mut part = Part::default();
    for (i, e) in m.edges.iter().enumerate() {
        if e.seg.is_degenerate() {
            continue;
        }
        let p = e.seg.eval(0.5);
        if e.fill0 != 0 || e.fill1 != 0 {
            let (a, b) = (e.seg.eval(0.49), e.seg.eval(0.51));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx.hypot(dy);
            if len > 0.0 {
                let n = (-dy / len * eps, dx / len * eps);
                let plus = (p.0 + n.0, p.1 + n.1);
                let minus = (p.0 - n.0, p.1 - n.1);
                let (fill_plus, fill_minus) = (
                    crate::ops::fill_at(m, &faces, plus),
                    crate::ops::fill_at(m, &faces, minus),
                );
                for fwd in [true, false] {
                    let h = Half { edge: i, fwd };
                    let right = m.right_fill(h);
                    if right == 0 {
                        continue;
                    }
                    // This half's right side: the sample with the map's own right fill
                    // there; where both or neither have it, the normal's side.
                    let at = match (fill_plus == right, fill_minus == right) {
                        (true, false) => plus,
                        (false, true) => minus,
                        _ if fwd => plus,
                        _ => minus,
                    };
                    if crate::ops::fill_at(piece, &piece_faces, at) != 0 {
                        part.sides.push(h);
                    }
                }
            }
        }
        if e.stroke != 0
            && (0..piece.edges.len())
                .any(|j| piece.edges[j].stroke != 0 && distance(piece, j, p) <= eps * 4.0)
        {
            part.strokes.push(i);
        }
    }
    (!part.is_empty()).then_some(part)
}

/// A click distance for the Selection tool: `px` screen pixels at `zoom`, in 1/256 twip.
pub fn reach(px: f64, zoom: f64) -> f64 {
    px / zoom.max(1e-6) * 20.0 * PER_TWIP as f64
}

/// The map's vertices (edge ends), each once: the Subselection tool's anchor points.
pub fn vertices(m: &Map) -> Vec<Pt> {
    let mut v: Vec<Pt> = m
        .edges
        .iter()
        .flat_map(|e| [e.seg.from, e.seg.to])
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The vertex nearest `p` within `reach` (edge units).
pub fn vertex_at(m: &Map, p: (f64, f64), reach: f64) -> Option<Pt> {
    vertices(m)
        .into_iter()
        .map(|v| (v, (v.f().0 - p.0).hypot(v.f().1 - p.1)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(v, _)| v)
}

/// Subselection: vertex `v` moved to `to`. The edges ending there follow (their control points
/// stay, as legacy 5.5 moves them); the map is put right where the move
/// makes edges cross ([`crate::ops::reshape`]).
pub fn move_vertex(m: &Map, v: Pt, to: Pt) -> Map {
    let changed: Vec<(usize, crate::Seg)> = m
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.seg.from == v || e.seg.to == v)
        .map(|(i, e)| {
            let mv = |p: Pt| if p == v { to } else { p };
            (
                i,
                crate::Seg {
                    from: mv(e.seg.from),
                    to: mv(e.seg.to),
                    ctrl: e.seg.ctrl,
                },
            )
        })
        .collect();
    crate::ops::reshape(m, &changed)
}

/// The control points of the curves ending at `v`: (edge index, control point).
pub fn controls_at(m: &Map, v: Pt) -> Vec<(usize, Pt)> {
    m.edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.seg.from == v || e.seg.to == v)
        .filter_map(|(i, e)| e.seg.ctrl.map(|c| (i, c)))
        .collect()
}

/// Subselection: the control point of curve `edge` moved to `to`.
pub fn move_control(m: &Map, edge: usize, to: Pt) -> Map {
    let Some(e) = m.edges.get(edge) else {
        return m.clone();
    };
    let seg = crate::Seg {
        ctrl: Some(to),
        ..e.seg
    };
    crate::ops::reshape(m, &[(edge, seg)])
}

/// What the Selection tool's pointer is over on a shape: a fill or anything of a filled area (its
/// strokes too) shows the move cursor; a line with no fill beside it the reshape arc, or the corner
/// mark at a point where lines meet or end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hover {
    Fill,
    Line,
    Corner,
}

/// What `p` (1/256 twip) is over on map `m`, `reach` the tolerance (1/256 twip), for the Selection
/// tool's cursor: legacy 5.5 shows the move cross over a fill and a filled shape's outline, the arc
/// over a lone line and the corner at its ends. A drag reshapes outlines either way ([`grab`]).
pub fn hover(m: &Map, p: (f64, f64), reach: f64) -> Option<Hover> {
    let faces = m.faces();
    if crate::ops::fill_at(m, &faces, p) != 0 {
        return Some(Hover::Fill);
    }
    let i = (0..m.edges.len())
        .map(|i| (i, distance(m, i, p)))
        .filter(|(i, d)| {
            *d <= reach
                && (m.edges[*i].stroke != 0 || m.edges[*i].fill0 != 0 || m.edges[*i].fill1 != 0)
        })
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))?
        .0;
    let e = &m.edges[i];
    if e.fill0 != 0 || e.fill1 != 0 {
        return Some(Hover::Fill);
    }
    Some(match grab(m, p, reach) {
        Some(Grab::Corner(_)) => Hover::Corner,
        _ => Hover::Line,
    })
}

/// What a Selection-tool drag at `p` reshapes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grab {
    /// An end of the lines and outlines meeting there.
    Corner(Pt),
    /// Edge `.0`, at the parameter `.1` of its point nearest the press.
    Edge(usize, f64),
}

/// The edge (stroked or filled) nearest `p` within `reach` and what a drag there grabs: its
/// end when `p` is within 1.5 × `reach` of one, else its point nearest `p`.
pub fn grab(m: &Map, p: (f64, f64), reach: f64) -> Option<Grab> {
    let i = (0..m.edges.len())
        .filter(|&i| {
            let e = &m.edges[i];
            e.stroke != 0 || e.fill0 != 0 || e.fill1 != 0
        })
        .map(|i| (i, distance(m, i, p)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))?
        .0;
    let s = &m.edges[i].seg;
    let near = |q: (f64, f64)| (q.0 - p.0).hypot(q.1 - p.1) <= reach * 1.5;
    if near(s.from.f()) {
        return Some(Grab::Corner(s.from));
    }
    if near(s.to.f()) {
        return Some(Grab::Corner(s.to));
    }
    let v = Pt::new(p.0.round() as i64, p.1.round() as i64);
    let t = closest(s, v).unwrap_or(0.5).clamp(0.0, 1.0);
    Some(Grab::Edge(i, t))
}

/// The Pen (or Add Anchor Point tool) on a line or curve that isn't a cubic: the edge nearest `p`
/// within `reach` cut where it passes nearest. `None` off every edge or at an end.
pub fn add_point(m: &Map, p: (f64, f64), reach: f64) -> Option<Map> {
    match grab(m, p, reach)? {
        Grab::Edge(i, t) if t > 0.001 && t < 0.999 => {
            Some(drag(m, Grab::Edge(i, t), (0.0, 0.0), true))
        }
        _ => None,
    }
}

/// The Pen (or Delete Anchor Point tool) on point `v` where exactly two straight lines of the same
/// fills and stroke meet: one line in their place. `None` otherwise.
pub fn remove_point(m: &Map, v: Pt) -> Option<Map> {
    let at: Vec<usize> = (0..m.edges.len())
        .filter(|&i| m.edges[i].seg.from == v || m.edges[i].seg.to == v)
        .collect();
    let [i, j] = at[..] else { return None };
    let (a, b) = (m.edges[i], m.edges[j]);
    if a.seg.ctrl.is_some() || b.seg.ctrl.is_some() || a.stroke != b.stroke {
        return None;
    }
    // Both the same way round: a arrives at v, b leaves it.
    let b = if b.seg.from == v {
        b
    } else {
        Edge {
            seg: b.seg.reversed(),
            fill0: b.fill1,
            fill1: b.fill0,
            ..b
        }
    };
    let a = if a.seg.to == v {
        a
    } else {
        Edge {
            seg: a.seg.reversed(),
            fill0: a.fill1,
            fill1: a.fill0,
            ..a
        }
    };
    if a.fill0 != b.fill0 || a.fill1 != b.fill1 || a.seg.from == b.seg.to {
        return None;
    }
    let mut out = m.clone();
    out.edges[i] = Edge {
        seg: Seg::line(a.seg.from, b.seg.to),
        ..a
    };
    out.edges.remove(j);
    Some(out)
}

/// A Selection-tool drag by `d` (1/256 twip) of what `g` grabbed, as legacy 5.5 reshapes:
/// - A corner moves; the edges meeting there follow, keeping their control points (lines
///   stay straight).
/// - An edge bends: its control point (a line's midpoint) moves by `d` × (2 − |1 − 2t|),
///   so twice the drag at the middle, 1.5 times at a quarter.
/// - With `new_corner` (Option-drag) the edge is cut at the grabbed point into its two
///   halves (control points as de Casteljau's) and the new corner moves by `d`.
pub fn drag(m: &Map, g: Grab, d: (f64, f64), new_corner: bool) -> Map {
    let r = |p: (f64, f64)| Pt::new(p.0.round() as i64, p.1.round() as i64);
    match g {
        Grab::Corner(v) => {
            let to = r((v.f().0 + d.0, v.f().1 + d.1));
            move_vertex(m, v, to)
        }
        Grab::Edge(i, t) => {
            let Some(e) = m.edges.get(i) else {
                return m.clone();
            };
            let s = e.seg;
            let (a, b) = (s.from.f(), s.to.f());
            let c = s
                .ctrl
                .map_or(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), |c| c.f());
            if new_corner {
                let lerp =
                    |p: (f64, f64), q: (f64, f64)| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                let at = s.eval(t);
                let mid = r((at.0 + d.0, at.1 + d.1));
                let (c1, c2) = match s.ctrl {
                    Some(_) => (Some(r(lerp(a, c))), Some(r(lerp(c, b)))),
                    None => (None, None),
                };
                let first = Seg {
                    from: s.from,
                    ctrl: c1,
                    to: mid,
                };
                let second = Edge {
                    seg: Seg {
                        from: mid,
                        ctrl: c2,
                        to: s.to,
                    },
                    ..*e
                };
                crate::ops::reshape_with(m, &[(i, first)], &[second])
            } else {
                let k = 2.0 - (1.0 - 2.0 * t).abs();
                let seg = Seg {
                    from: s.from,
                    ctrl: Some(r((c.0 + d.0 * k, c.1 + d.1 * k))),
                    to: s.to,
                };
                crate::ops::reshape(m, &[(i, seg)])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::rect;

    const PX: i64 = 20 * PER_TWIP;

    fn line(x0: i64, y0: i64, x1: i64, y1: i64) -> Map {
        Map {
            edges: vec![Edge {
                seg: Seg::line(Pt::new(x0 * PX, y0 * PX), Pt::new(x1 * PX, y1 * PX)),
                fill0: 0,
                fill1: 0,
                stroke: 1,
            }],
        }
    }

    fn px(p: Pt) -> (f64, f64) {
        (p.x as f64 / PX as f64, p.y as f64 / PX as f64)
    }

    /// A line (100,150)–(300,150) dragged down 40 at x = 120, 150, 200 gives controls 197.6, 209.6,
    /// 229.6 in legacy 5.5 (its drags come out 0.5% short).
    #[test]
    fn bend_moves_the_control_by_the_drag_times_two_minus_off_centre() {
        let m = line(100, 150, 300, 150);
        let reach = 4.0 * PX as f64;
        for (x, want) in [
            (120.0, 198.0),
            (150.0, 210.0),
            (200.0, 230.0),
            (250.0, 210.0),
        ] {
            let g = grab(&m, (x * PX as f64, 150.0 * PX as f64), reach).unwrap();
            assert!(matches!(g, Grab::Edge(0, _)), "{g:?}");
            let out = drag(&m, g, (0.0, 40.0 * PX as f64), false);
            let c = px(out.edges[0].seg.ctrl.unwrap());
            assert!(
                (c.0 - 200.0).abs() < 0.01 && (c.1 - want).abs() < 0.01,
                "{x}: {c:?}"
            );
        }
        // Sideways too: (+30, +40) at the middle → (260, 230) (legacy 5.5: 259.7, 229.6).
        let g = grab(&m, (200.0 * PX as f64, 150.0 * PX as f64), reach).unwrap();
        let out = drag(&m, g, (30.0 * PX as f64, 40.0 * PX as f64), false);
        assert_eq!(px(out.edges[0].seg.ctrl.unwrap()), (260.0, 230.0));
    }

    /// The Pen on a line drawn with another tool: a click on the line splits it there, a click on
    /// that point joins the two lines again.
    #[test]
    fn pen_adds_and_removes_points_on_lines() {
        let m = line(100, 150, 300, 150);
        let reach = 4.0 * PX as f64;
        let split = add_point(&m, (249.25 * PX as f64, 150.0 * PX as f64), reach).unwrap();
        assert_eq!(split.edges.len(), 2);
        let v = split
            .edges
            .iter()
            .map(|e| e.seg.to)
            .find(|p| px(*p).0 > 240.0 && px(*p).0 < 260.0);
        let v = v
            .or_else(|| {
                split
                    .edges
                    .iter()
                    .map(|e| e.seg.from)
                    .find(|p| px(*p).0 > 240.0 && px(*p).0 < 260.0)
            })
            .unwrap();
        let joined = remove_point(&split, v).unwrap();
        assert_eq!(joined.edges.len(), 1);
        let s = joined.edges[0].seg;
        let mut ends = [px(s.from), px(s.to)];
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(ends, [(100.0, 150.0), (300.0, 150.0)]);
        // An end can't be removed, nor a point off the line added.
        assert!(remove_point(&m, Pt::new(100 * PX, 150 * PX)).is_none());
        assert!(add_point(&m, (100.0 * PX as f64, 150.0 * PX as f64), reach).is_none());
    }

    /// Ends move with their control points kept; Option-drag cuts a curve into its halves.
    #[test]
    fn corner_and_new_corner() {
        let m = line(100, 150, 300, 150);
        let reach = 4.0 * PX as f64;
        let g = grab(&m, (101.0 * PX as f64, 150.0 * PX as f64), reach).unwrap();
        assert_eq!(g, Grab::Corner(Pt::new(100 * PX, 150 * PX)));
        let out = drag(&m, g, (-10.0 * PX as f64, 20.0 * PX as f64), false);
        assert_eq!(px(out.edges[0].seg.from), (90.0, 170.0));
        assert_eq!(out.edges[0].seg.ctrl, None);
        // A curve (100,250) (150,220) (200,250) Option-dragged at its middle down 30: halves
        // (100,250) (125,235) (150,265) and (150,265) (175,235) (200,250), as legacy 5.5.
        let mut c = line(100, 250, 200, 250);
        c.edges[0].seg.ctrl = Some(Pt::new(150 * PX, 220 * PX));
        let g = grab(&c, (150.0 * PX as f64, 235.0 * PX as f64), reach).unwrap();
        let out = drag(&c, g, (0.0, 30.0 * PX as f64), true);
        let mut segs: Vec<_> = out
            .edges
            .iter()
            .map(|e| (px(e.seg.from), e.seg.ctrl.map(px), px(e.seg.to)))
            .map(|(a, c, b)| if a.0 > b.0 { (b, c, a) } else { (a, c, b) })
            .collect();
        segs.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
        assert_eq!(
            segs,
            [
                ((100.0, 250.0), Some((125.0, 235.0)), (150.0, 265.0)),
                ((150.0, 265.0), Some((175.0, 235.0)), (200.0, 250.0)),
            ]
        );
    }

    /// The bounds of a map's edge ends, in twips.
    fn bounds(m: &Map) -> (i64, i64, i64, i64) {
        let k = PER_TWIP;
        m.edges.iter().flat_map(|e| [e.seg.from, e.seg.to]).fold(
            (i64::MAX, i64::MAX, i64::MIN, i64::MIN),
            |b, p| {
                (
                    b.0.min(p.x / k),
                    b.1.min(p.y / k),
                    b.2.max(p.x / k),
                    b.3.max(p.y / k),
                )
            },
        )
    }

    /// A fill dragged partly over another fill: after the move, what is selected is the
    /// dropped piece (where it landed), not the other fill around it.
    #[test]
    fn a_moved_part_is_selected_where_it_lands() {
        let a = rect(0, 0, 400, 400, 1, 0);
        let b = rect(600, 0, 1400, 400, 2, 0);
        let m = draw(&a, &b);
        let p = (200.0 * PER_TWIP as f64, 200.0 * PER_TWIP as f64);
        let part = pick(&m, p, 1.0).expect("A's fill");
        // 20 px (400 twips) right: half over B.
        let moved = move_part(&m, &part, 20.0, 0.0);
        let dropped = transform(&piece(&m, &part), [1.0, 0.0, 0.0, 1.0, 400.0, 0.0]);
        let again = reselect(&moved, &dropped).expect("selected");
        assert!(again.strokes.is_empty());
        assert_eq!(bounds(&piece(&moved, &again)), (400, 0, 800, 400));
        // B's fill (what is left of it) isn't.
        let rest = delete(&moved, &again);
        assert_eq!(bounds(&rest), (800, 0, 1400, 400));
    }

    /// The Selection tool's cursor targets: inside a filled rectangle (its stroke too) the
    /// fill; on a stroke-only rectangle's side a line, at its corner a corner.
    #[test]
    fn hover_tells_fills_lines_and_corners() {
        let k = PER_TWIP as f64;
        let at = |x: f64, y: f64| (x * 20.0 * k, y * 20.0 * k);
        let reach = 4.0 * 20.0 * k;
        let filled = rect(0, 0, 2000, 1000, 1, 1);
        assert_eq!(hover(&filled, at(50.0, 25.0), reach), Some(Hover::Fill));
        assert_eq!(hover(&filled, at(50.0, 0.0), reach), Some(Hover::Fill));
        assert_eq!(hover(&filled, at(50.0, -2.0), reach), Some(Hover::Fill));
        let lines = rect(0, 0, 2000, 1000, 0, 1);
        assert_eq!(hover(&lines, at(50.0, 1.0), reach), Some(Hover::Line));
        assert_eq!(hover(&lines, at(1.0, 1.0), reach), Some(Hover::Corner));
        assert_eq!(hover(&lines, at(50.0, 25.0), reach), None);
        assert_eq!(hover(&lines, at(300.0, 300.0), reach), None);
    }
}
