//! Drawing on a merge-drawing shape, as legacy 5.5 does it (checked against legacy 5.5):
//!
//! - New edges and the existing edges they cross are split where they meet (at points
//!   snapped to whole twips).
//! - A new shape with a fill covers what is under it: existing edges inside its fill go.
//! - Each side of a new edge without a fill of its own takes the fill of the existing face
//!   it lies in (a line across a red fill is red on both sides).
//! - Edges with the same fill on both sides and no stroke go, so same-colour fills merge.

use crate::isect::intersect;
use crate::map::{Edge, Faces, Map};
use crate::seg::{PER_TWIP, Pt, Seg};

/// The fill at `p`: that of the smallest face containing it (0 outside every face).
pub fn fill_at(map: &Map, faces: &Faces, p: (f64, f64)) -> u32 {
    faces
        .cycles
        .iter()
        .filter(|c| c.area2 > 0.0 && map.encloses(c, p))
        .min_by(|a, b| {
            a.area2
                .partial_cmp(&b.area2)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map_or(0, |c| map.right_fill(c.halves[0]))
}

/// [`fill_at`] at many places: the faces found through a grid over their boxes.
struct FaceIndex<'a> {
    map: &'a Map,
    faces: &'a Faces,
    /// The positive cycles, and their boxes.
    positive: Vec<usize>,
    boxes: Vec<crate::grid::BBox>,
    grid: crate::grid::Grid,
    near: Vec<usize>,
}

impl<'a> FaceIndex<'a> {
    fn new(map: &'a Map, faces: &'a Faces) -> Self {
        let positive: Vec<usize> = (0..faces.cycles.len())
            .filter(|&i| faces.cycles[i].area2 > 0.0)
            .collect();
        let boxes: Vec<crate::grid::BBox> = (positive.iter())
            .map(|&i| {
                (faces.cycles[i].halves.iter()).fold(
                    (i64::MAX, i64::MAX, i64::MIN, i64::MIN),
                    |b, &h| {
                        let q = map.edges[h.edge].seg.hull_box();
                        (b.0.min(q.0), b.1.min(q.1), b.2.max(q.2), b.3.max(q.3))
                    },
                )
            })
            .collect();
        let grid = crate::grid::Grid::new(&boxes);
        Self {
            map,
            faces,
            positive,
            boxes,
            grid,
            near: Vec::new(),
        }
    }

    fn fill_at(&mut self, p: (f64, f64)) -> u32 {
        let b = (
            p.0.floor() as i64,
            p.1.floor() as i64,
            p.0.ceil() as i64,
            p.1.ceil() as i64,
        );
        self.grid.query(b, &mut self.near);
        // In the faces' order: of two as small, the first.
        self.near.sort_unstable();
        (self.near.iter())
            .filter(|&&k| crate::grid::meets(self.boxes[k], b))
            .map(|&k| &self.faces.cycles[self.positive[k]])
            .filter(|c| self.map.encloses(c, p))
            .min_by(|a, b| a.area2.total_cmp(&b.area2))
            .map_or(0, |c| self.map.right_fill(c.halves[0]))
    }
}

/// The outline of the smallest face containing `p` (its outer boundary; holes aside), as
/// the area a Paint Bucket click there fills.
pub fn face_outline(map: &Map, faces: &Faces, p: (f64, f64)) -> Vec<Seg> {
    faces
        .cycles
        .iter()
        .filter(|c| c.area2 > 0.0 && map.encloses(c, p))
        .min_by(|a, b| {
            a.area2
                .partial_cmp(&b.area2)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map_or_else(Vec::new, |c| {
            c.halves.iter().map(|&h| map.edges[h.edge].seg).collect()
        })
}

/// The sub-segment of `s` between parameters `t0` and `t1`, from `p0` to `p1` (already
/// snapped), its control point snapped too.
fn sub(s: &Seg, t0: f64, t1: f64, p0: Pt, p1: Pt) -> Seg {
    // Not cut: as it was (control points off the twip grid stay where they are).
    if t0 == 0.0 && t1 == 1.0 && p0 == s.from && p1 == s.to {
        return *s;
    }
    match s.ctrl {
        None => Seg::line(p0, p1),
        Some(c) => {
            let (a, b, c) = (s.from.f(), s.to.f(), c.f());
            // Blossom of the quadratic at (t0, t1).
            let w = (1.0 - t0) * (1.0 - t1);
            let m = t0 * (1.0 - t1) + t1 * (1.0 - t0);
            let z = t0 * t1;
            let ctrl = Pt::snapped(w * a.0 + m * c.0 + z * b.0, w * a.1 + m * c.1 + z * b.1);
            Seg::quad(p0, ctrl, p1)
        }
    }
}

/// Splits every edge where it meets another (at snapped points). `cuts[i]` lists
/// (parameter, point) pairs for edge `i`.
fn split(edges: &[Edge], cuts: &mut [Vec<(f64, Pt)>]) -> Vec<(usize, Edge)> {
    let mut out = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        let c = &mut cuts[i];
        c.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut pts = vec![(0.0, e.seg.from)];
        for &(t, p) in c.iter() {
            if pts.last().is_some_and(|l| l.1 == p) || p == e.seg.to {
                continue;
            }
            pts.push((t, p));
        }
        pts.push((1.0, e.seg.to));
        for w in pts.windows(2) {
            let s = sub(&e.seg, w[0].0, w[1].0, w[0].1, w[1].1);
            // A curve piece that starts and ends at one point is a sliver of the tangent.
            if !s.is_degenerate() && s.from != s.to {
                out.push((i, Edge { seg: s, ..*e }));
            }
        }
    }
    out
}

/// Gives each face of `m` one fill and sets it on every side around it, so the result obeys
/// the planar-map rules whatever snapping did. New edges are those from index `n_kept`;
/// `own` says which of their sides (left, right) the new shape fills itself. A face's fill
/// is decided by a vote along its boundary (see below), else the old map's at a point
/// beside its longest edge; the face outside everything is empty.
fn assign_fills(m: &mut Map, own: &[(bool, bool)], n_kept: usize, old: &Map) {
    let faces = m.faces();
    let n = faces.cycles.len();
    // Faces: a positive cycle with the outlines (negative cycles) of the components that
    // sit directly inside it. Outlines in no positive cycle belong to the outside face.
    let face_of = m.face_of(&faces);
    // The old map's faces, only if a face has no vote and needs the old fill.
    let old_faces: std::cell::OnceCell<Faces> = std::cell::OnceCell::new();
    let side_own = |h: crate::map::Half| {
        if h.edge < n_kept {
            return None;
        }
        let (o0, o1) = own[h.edge];
        let e = &m.edges[h.edge];
        match (h.fwd, o1, o0) {
            (true, true, _) => Some(e.fill1),
            (false, _, true) => Some(e.fill0),
            _ => None,
        }
    };
    // Each face's fill by a vote along its boundary, weighted by length: the new shape's
    // own sides strongly, old edges' sides normally (new edges without a fill of their own
    // don't vote). Slivers that snapping leaves have short boundaries and lose.
    let len = |h: crate::map::Half| {
        let s = m.seg(h);
        (s.to.f().0 - s.from.f().0).hypot(s.to.f().1 - s.from.f().1) + 1.0
    };
    let mut votes: Vec<std::collections::BTreeMap<u32, f64>> = vec![Default::default(); n];
    for (i, c) in faces.cycles.iter().enumerate() {
        let Some(f) = face_of[i] else { continue };
        for &h in &c.halves {
            let (v, w) = if let Some(v) = side_own(h) {
                (v, 1000.0)
            } else if h.edge < n_kept {
                (m.right_fill(h), 1.0)
            } else {
                continue;
            };
            *votes[f].entry(v).or_default() += w * len(h);
        }
    }
    let mut fill: Vec<Option<u32>> = votes
        .iter()
        .map(|v| {
            v.iter()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(&f, _)| f)
        })
        .collect();
    for (i, c) in faces.cycles.iter().enumerate() {
        let Some(f) = face_of[i] else { continue };
        if fill[f].is_none() && c.area2 > 0.0 {
            let longest = c
                .halves
                .iter()
                .copied()
                .max_by(|a, b| {
                    len(*a)
                        .partial_cmp(&len(*b))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .expect("a cycle has halves");
            let of = old_faces.get_or_init(|| old.faces());
            fill[f] = Some(fill_at(old, of, beside(&m.seg(longest), 1.0)));
        }
    }
    // Every side takes its face's fill.
    let mut set: Vec<(crate::map::Half, u32)> = Vec::new();
    for (i, c) in faces.cycles.iter().enumerate() {
        let v = face_of[i].and_then(|f| fill[f]).unwrap_or(0);
        for &h in &c.halves {
            set.push((h, v));
        }
    }
    for (h, v) in set {
        let e = &mut m.edges[h.edge];
        if h.fwd {
            e.fill1 = v;
        } else {
            e.fill0 = v;
        }
    }
}

/// Snap rounding's "hot pixel" rule: a piece passing within two twips of another piece's end
/// point (but not ending there) is split at that point, so later snapping can't carry it
/// across. Repeats until nothing changes.
fn route_through_vertices(
    pieces: &mut Vec<(usize, Edge)>,
    touched: &impl Fn(usize, &Edge) -> bool,
) {
    use crate::grid::{Grid, grow};
    let r = 2 * PER_TWIP;
    for _ in 0..8 {
        // Vertices, each with whether a touched piece ends there.
        let mut vmap: std::collections::HashMap<Pt, bool> = std::collections::HashMap::new();
        for (src, e) in pieces.iter() {
            let t = touched(*src, e);
            for v in [e.seg.from, e.seg.to] {
                *vmap.entry(v).or_insert(false) |= t;
            }
        }
        // In a fixed order (the map's isn't), so the same shape always cuts the same way.
        let mut verts: Vec<(Pt, bool)> = vmap.into_iter().collect();
        verts.sort_unstable_by_key(|(v, _)| *v);
        let boxes: Vec<crate::grid::BBox> =
            verts.iter().map(|(v, _)| (v.x, v.y, v.x, v.y)).collect();
        let mut grid = Grid::new(&boxes);
        let mut near = Vec::new();
        let mut changed = false;
        let mut out = Vec::with_capacity(pieces.len());
        for &(src, e) in pieces.iter() {
            // Old pieces against old vertices were settled before this edit.
            let t = touched(src, &e);
            // Pieces within the snapping radius of their own ends can't pass a vertex in
            // any way that matters; cutting them again (in a knot of crumbs) multiplies
            // pieces round after round.
            let (x0, y0, x1, y1) = e.seg.hull_box();
            if (x1 - x0).max(y1 - y0) <= 2 * r {
                out.push((src, e));
                continue;
            }
            grid.query(grow(e.seg.hull_box(), r), &mut near);
            near.sort_unstable();
            let mut cuts: Vec<(f64, Pt)> = Vec::new();
            for &k in &near {
                let (v, vt) = verts[k];
                if !(t || vt) || v == e.seg.from || v == e.seg.to {
                    continue;
                }
                let (x0, y0, x1, y1) = e.seg.hull_box();
                if v.x < x0 - r || v.x > x1 + r || v.y < y0 - r || v.y > y1 + r {
                    continue;
                }
                if let Some(tt) = closest(&e.seg, v)
                    && tt > 0.0
                    && tt < 1.0
                {
                    let q = e.seg.eval(tt);
                    if (q.0 - v.f().0).hypot(q.1 - v.f().1) <= r as f64 {
                        cuts.push((tt, v));
                    }
                }
            }
            if cuts.is_empty() {
                out.push((src, e));
                continue;
            }
            changed = true;
            let mut c = vec![cuts];
            for (_, piece) in split(&[e], &mut c) {
                out.push((src, piece));
            }
        }
        *pieces = out;
        if !changed {
            break;
        }
    }
}

/// Pairs of pieces that cross, at least one of them touched by this edit (old geometry
/// against old geometry was settled before it), found through a grid.
fn touched_crossings(
    pieces: &[(usize, Edge)],
    touched: &impl Fn(usize, &Edge) -> bool,
) -> Vec<(usize, usize)> {
    use crate::grid::Grid;
    let boxes: Vec<crate::grid::BBox> = pieces.iter().map(|(_, e)| e.seg.hull_box()).collect();
    let t: Vec<bool> = pieces.iter().map(|(s, e)| touched(*s, e)).collect();
    let mut grid = Grid::new(&boxes);
    let mut near = Vec::new();
    let mut out = Vec::new();
    for i in (0..pieces.len()).filter(|&i| t[i]) {
        if pieces[i].1.seg.is_degenerate() {
            continue;
        }
        grid.query(boxes[i], &mut near);
        for &j in &near {
            // Each touched pair once (from its lower index).
            if j == i || (t[j] && j < i) || pieces[j].1.seg.is_degenerate() {
                continue;
            }
            if !crate::grid::meets(boxes[i], boxes[j]) {
                continue;
            }
            if crate::map::crosses(&pieces[i].1.seg, &pieces[j].1.seg) {
                out.push((i.min(j), i.max(j)));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The parameter of the point on `s` nearest `v`.
pub(crate) fn closest(s: &Seg, v: Pt) -> Option<f64> {
    let p = v.f();
    match s.ctrl {
        None => {
            let (a, b) = (s.from.f(), s.to.f());
            let d = (b.0 - a.0, b.1 - a.1);
            let len2 = d.0 * d.0 + d.1 * d.1;
            (len2 > 0.0).then(|| ((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / len2)
        }
        Some(_) => {
            // Coarse samples, then refine around the best.
            let dist = |t: f64| {
                let q = s.eval(t);
                (q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)
            };
            let mut best = (0..=32).map(|i| i as f64 / 32.0).min_by(|a, b| {
                dist(*a)
                    .partial_cmp(&dist(*b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })?;
            let mut step = 1.0 / 64.0;
            for _ in 0..30 {
                for c in [best - step, best + step] {
                    if (0.0..=1.0).contains(&c) && dist(c) < dist(best) {
                        best = c;
                    }
                }
                step /= 2.0;
            }
            Some(best)
        }
    }
}

/// Within this distance (1/256 twip) a meeting point is an existing point: three twips.
const MERGE: f64 = 3.0 * PER_TWIP as f64;

/// Points, found by position: the nearest within [`MERGE`] of a point, as a scan of them
/// all in order would find it (the first of equally near ones), through cells at least
/// [`MERGE`] across (a shape can have tens of thousands of vertices).
struct Points {
    list: Vec<Pt>,
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
}

impl Points {
    const CELL: f64 = 4.0 * PER_TWIP as f64;

    fn new(pts: impl IntoIterator<Item = Pt>) -> Self {
        let mut p = Self {
            list: Vec::new(),
            cells: std::collections::HashMap::new(),
        };
        for q in pts {
            p.push(q);
        }
        p
    }

    fn cell(x: f64, y: f64) -> (i64, i64) {
        (
            (x / Self::CELL).floor() as i64,
            (y / Self::CELL).floor() as i64,
        )
    }

    fn push(&mut self, q: Pt) {
        let k = Self::cell(q.f().0, q.f().1);
        self.cells.entry(k).or_default().push(self.list.len());
        self.list.push(q);
    }

    fn nearby(&self, q: (f64, f64)) -> Option<Pt> {
        let (cx, cy) = Self::cell(q.0, q.1);
        let mut best: Option<(f64, usize)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(ids) = self.cells.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &i in ids {
                    let p = self.list[i].f();
                    let d = (p.0 - q.0).hypot(p.1 - q.1);
                    if d <= MERGE && best.is_none_or(|(bd, bi)| d < bd || (d == bd && i < bi)) {
                        best = Some((d, i));
                    }
                }
            }
        }
        best.map(|(_, i)| self.list[i])
    }
}

/// For each face (positive cycle), the outlines sitting in it.
fn holes_of(faces: &Faces, owner: &[Option<usize>]) -> Vec<Vec<usize>> {
    let mut holes: Vec<Vec<usize>> = vec![Vec::new(); faces.cycles.len()];
    for (j, c) in faces.cycles.iter().enumerate() {
        if c.area2 <= 0.0
            && let Some(f) = owner[j]
        {
            holes[f].push(j);
        }
    }
    holes
}

/// Face `i`'s fill by `fill_of` at points well inside it (snapping moves edges by a twip or
/// two, so not right beside them): the first offset from each of its three longest edges
/// that lands in the face. The most common fill, if more points have it than have none
/// (with one fill: a majority); ties between fills go to the first.
fn face_vote(
    m: &Map,
    faces: &Faces,
    holes: &[Vec<usize>],
    i: usize,
    fill_of: &impl Fn((f64, f64)) -> u32,
) -> u32 {
    let c = &faces.cycles[i];
    let length = |h: crate::map::Half| {
        let s = m.seg(h);
        (s.to.f().0 - s.from.f().0).hypot(s.to.f().1 - s.from.f().1)
    };
    let mut hs = c.halves.clone();
    hs.sort_by(|a, b| {
        length(*b)
            .partial_cmp(&length(*a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let votes: Vec<u32> = hs
        .iter()
        .take(3)
        .filter_map(|&h| {
            [16.0, 64.0, 256.0, 4.0]
                .iter()
                .map(|&k| beside(&m.seg(h), k))
                .find(|&p| {
                    m.encloses(c, p) && !holes[i].iter().any(|&j| m.encloses(&faces.cycles[j], p))
                })
        })
        .map(fill_of)
        .collect();
    let count = |v: u32| votes.iter().filter(|&&w| w == v).count();
    votes
        .iter()
        .copied()
        .filter(|&v| v != 0)
        .rev()
        .max_by_key(|&v| count(v))
        .filter(|&v| count(v) > count(0))
        .unwrap_or(0)
}

/// Edges of `m` replaced (`changed`: index, new segment; fills and strokes kept), the map put
/// right, as the Subselection tool's edits need: the arrangement checks only what the change
/// touched, and each face beside a touched piece takes the fill whose edges (the edges with that
/// fill on one side) enclose it an odd number of times. That keeps the fills where nothing crosses
/// (even when a moved curve sweeps over a separate part, which changes the face it sits in without
/// crossing anything), and fills both lobes of an outline pulled across itself, as legacy 5.5 shows
/// it.
pub fn reshape(m: &Map, changed: &[(usize, Seg)]) -> Map {
    reshape_with(m, changed, &[])
}

/// As [`reshape`], with `added` edges (fills and strokes their own) put in too. A changed
/// edge given a zero-length segment is removed.
pub fn reshape_with(m: &Map, changed: &[(usize, Seg)], added: &[Edge]) -> Map {
    // (In the edges' order: what is saved is the same each time.)
    let moved: std::collections::BTreeMap<usize, Seg> = changed.iter().copied().collect();
    let rest: Vec<Edge> = m
        .edges
        .iter()
        .enumerate()
        .filter(|(i, _)| !moved.contains_key(i))
        .map(|(_, e)| *e)
        .collect();
    let n_old = rest.len();
    let mut all = rest;
    for (&i, &seg) in &moved {
        if let Some(e) = m.edges.get(i)
            && !seg.is_degenerate()
            && seg.from != seg.to
        {
            all.push(Edge { seg, ..*e });
        }
    }
    all.extend(
        added
            .iter()
            .filter(|e| !e.seg.is_degenerate() && e.seg.from != e.seg.to),
    );
    let pieces = arrange(&all, n_old);
    let touched = |src: usize, e: &Edge| src >= n_old || e.seg != all[src].seg;
    let mut out = Map {
        edges: pieces.iter().map(|(_, e)| *e).collect(),
    };
    {
        // Fills by parity: per fill, the edges bordering it.
        let mut fills: Vec<u32> = all
            .iter()
            .flat_map(|e| [e.fill0, e.fill1])
            .filter(|&f| f != 0)
            .collect();
        fills.sort_unstable();
        fills.dedup();
        let fill_of = |p: (f64, f64)| {
            fills
                .iter()
                .copied()
                .find(|&f| {
                    crate::map::odd(
                        all.iter()
                            .filter(|e| (e.fill0 == f) != (e.fill1 == f))
                            .map(|e| e.seg),
                        p,
                    )
                })
                .unwrap_or(0)
        };
        let faces = out.faces();
        let owner = out.face_of(&faces);
        let holes = holes_of(&faces, &owner);
        let is_touched: Vec<bool> = pieces.iter().map(|(s, e)| touched(*s, e)).collect();
        // Faces the change reshaped: those with a touched piece, and those through a touched
        // piece's end (a face a moved curve left now runs past where it was attached).
        let ends: std::collections::HashSet<Pt> = pieces
            .iter()
            .zip(&is_touched)
            .filter(|(_, t)| **t)
            .flat_map(|((_, e), _)| [e.seg.from, e.seg.to])
            .collect();
        let mut fill: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
        for (i, c) in faces.cycles.iter().enumerate() {
            let Some(f) = owner[i] else { continue };
            let reshaped = c
                .halves
                .iter()
                .any(|&h| is_touched[h.edge] || ends.contains(&out.seg(h).from));
            if fill.contains_key(&f) || !reshaped {
                continue;
            }
            fill.insert(f, face_vote(&out, &faces, &holes, f, &fill_of));
        }
        // Every outline takes its face's fill: the new one for faces beside the change,
        // the one it has for the rest (a part the change swept past now sits in a face it
        // didn't touch), nothing outside.
        let mut set = Vec::new();
        for (i, c) in faces.cycles.iter().enumerate() {
            let v = match owner[i] {
                Some(f) => match fill.get(&f) {
                    Some(&v) => v,
                    None if c.area2 > 0.0 => continue,
                    None => out.right_fill(faces.cycles[f].halves[0]),
                },
                None => 0,
            };
            for &h in &c.halves {
                set.push((h, v));
            }
        }
        for (h, v) in set {
            let e = &mut out.edges[h.edge];
            if h.fwd {
                e.fill1 = v;
            } else {
                e.fill0 = v;
            }
        }
    }
    out.edges.retain(|e| e.fill0 != e.fill1 || e.stroke != 0);
    // Where snapping leaves something the local repair can't place (a sliver a fraction of
    // a twip across hung off a vertex), redo the whole shape as unions are done: all of it
    // arranged afresh, each face filled by the same parity. (Checking costs seconds on
    // shapes of 100,000 edges, so only below 20,000.)
    if out.edges.len() < 20_000 && !out.check().is_empty() {
        let mut fills: Vec<u32> = all
            .iter()
            .flat_map(|e| [e.fill0, e.fill1])
            .filter(|&f| f != 0)
            .collect();
        fills.sort_unstable();
        fills.dedup();
        let bare: Vec<Edge> = all
            .iter()
            .map(|e| Edge {
                fill0: 0,
                fill1: 0,
                ..*e
            })
            .collect();
        return fill_arrangement_by(&bare, |p| {
            fills
                .iter()
                .copied()
                .find(|&f| {
                    crate::map::odd(
                        all.iter()
                            .filter(|e| (e.fill0 == f) != (e.fill1 == f))
                            .map(|e| e.seg),
                        p,
                    )
                })
                .unwrap_or(0)
        });
    }
    out
}

/// A point a little to the right (`side` > 0) or left of the segment's middle.
fn beside(s: &Seg, side: f64) -> (f64, f64) {
    let m = s.eval(0.5);
    let (a, b) = (s.eval(0.49), s.eval(0.51));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(1e-9);
    // Right of travel on screen (y down) is (−dy, dx).
    let off = side * PER_TWIP as f64 / 4.0;
    (m.0 - dy / len * off, m.1 + dx / len * off)
}

/// The arrangement of `all` (edges from index `n_old` on are new; earlier ones are taken
/// not to cross each other): every edge split where it meets another, snapped to the twip
/// grid, with coincident pieces merged. Each piece keeps the index of the edge it came from.
fn arrange(all: &[Edge], n_old: usize) -> Vec<(usize, Edge)> {
    let mut cuts: Vec<Vec<(f64, Pt)>> = vec![Vec::new(); all.len()];
    // New edges against everything else (old edges don't cross each other). A meeting point
    // near an end point of either edge is that end point; one near an earlier meeting point
    // (curves touching along a tangent give a spread of them) is that point.
    let mut points = Points::new(all.iter().flat_map(|e| [e.seg.from, e.seg.to]));
    // Only pairs whose hulls' boxes meet can cross (`intersect` returns nothing otherwise):
    // found through a grid, then taken in the order of trying every pair (earlier edges
    // first), so the meeting points snap as they always have. Artwork imported from SVG
    // can have tens of thousands of edges.
    let boxes: Vec<crate::grid::BBox> = all.iter().map(|e| e.seg.hull_box()).collect();
    let mut grid = crate::grid::Grid::new(&boxes);
    let mut near = Vec::new();
    for j in n_old..all.len() {
        grid.query(boxes[j], &mut near);
        near.retain(|&i| i < j && crate::grid::meets(boxes[i], boxes[j]));
        near.sort_unstable();
        for &i in &near {
            for h in intersect(&all[i].seg, &all[j].seg) {
                let q = all[i].seg.eval(h.ta);
                let p = points.nearby(q).unwrap_or_else(|| {
                    let p = Pt::snapped(q.0, q.1);
                    points.push(p);
                    p
                });
                cuts[i].push((h.ta, p));
                cuts[j].push((h.tb, p));
            }
        }
    }
    // Pieces this edit touched: from a new edge, or cut from an old one.
    let touched = |src: usize, e: &Edge| src >= n_old || e.seg != all[src].seg;
    let mut pieces = split(all, &mut cuts);
    route_through_vertices(&mut pieces, &touched);
    // Snapping moves pieces a little, which can make new crossings (a line pulled onto a
    // vertex next to a curve it runs along): split those too, until there are none.
    for _ in 0..6 {
        let pairs = touched_crossings(&pieces, &touched);
        if pairs.is_empty() {
            break;
        }
        let mut cuts: Vec<Vec<(f64, Pt)>> = vec![Vec::new(); pieces.len()];
        let mut points = Points::new(pieces.iter().flat_map(|(_, e)| [e.seg.from, e.seg.to]));
        for (i, j) in pairs {
            for h in intersect(&pieces[i].1.seg, &pieces[j].1.seg) {
                let q = pieces[i].1.seg.eval(h.ta);
                let p = points.nearby(q).unwrap_or_else(|| {
                    let p = Pt::snapped(q.0, q.1);
                    points.push(p);
                    p
                });
                cuts[i].push((h.ta, p));
                cuts[j].push((h.tb, p));
            }
        }
        let edges: Vec<Edge> = pieces.iter().map(|(_, e)| *e).collect();
        let src: Vec<usize> = pieces.iter().map(|(i, _)| *i).collect();
        pieces = split(&edges, &mut cuts)
            .into_iter()
            .map(|(k, e)| (src[k], e))
            .collect();
        route_through_vertices(&mut pieces, &touched);
    }
    // Pieces with the same ends that stay within two twips of each other (curves touching
    // along a tangent) are one edge. From the same drawing (both old or both new), the
    // sliver between them goes: the merged edge keeps the outer fills of the two. Old
    // against new, the new one's geometry wins and the old piece gives way below.
    let mut gone = vec![false; pieces.len()];
    // Only pieces with the same two ends can merge: group them by their ends.
    let ends = |e: &Edge| {
        let (a, b) = (e.seg.from, e.seg.to);
        if a <= b { (a, b) } else { (b, a) }
    };
    let mut groups: std::collections::HashMap<(Pt, Pt), Vec<usize>> =
        std::collections::HashMap::new();
    for (i, (_, e)) in pieces.iter().enumerate() {
        groups.entry(ends(e)).or_default().push(i);
    }
    for i in 0..pieces.len() {
        let group = groups[&ends(&pieces[i].1)].clone();
        if group.len() < 2 {
            continue;
        }
        for j in group {
            if i == j || gone[i] || gone[j] {
                continue;
            }
            // Old geometry this edit didn't touch stays as it is (slivers included).
            if !touched(pieces[i].0, &pieces[i].1) && !touched(pieces[j].0, &pieces[j].1) {
                continue;
            }
            let (a, b) = (pieces[i].1.seg, pieces[j].1.seg);
            let flipped = a.from == b.to && a.to == b.from;
            if !flipped && (a.from != b.from || a.to != b.to) {
                continue;
            }
            let bb = if flipped { b.reversed() } else { b };
            let close = (1..8).all(|k| {
                let (p, q) = (a.eval(k as f64 / 8.0), bb.eval(k as f64 / 8.0));
                (p.0 - q.0).hypot(p.1 - q.1) < 2.0 * PER_TWIP as f64
            });
            if !close {
                continue;
            }
            let same_drawing = (pieces[i].0 >= n_old) == (pieces[j].0 >= n_old);
            if same_drawing {
                if i > j {
                    continue;
                }
                // Both in a's direction: (left, right) fills of each.
                let ea = pieces[i].1;
                let eb = pieces[j].1;
                let (b0, b1) = if flipped {
                    (eb.fill1, eb.fill0)
                } else {
                    (eb.fill0, eb.fill1)
                };
                // Which lies to the right of the other (y down: right of d is (−dy, dx)).
                let (m, n) = (a.eval(0.5), bb.eval(0.5));
                let d = a.start_dir();
                let b_right = (n.0 - m.0) * -d.1 + (n.1 - m.1) * d.0 > 0.0;
                let (f0, f1) = if b_right || (ea.fill1 == b0 && ea.fill0 != b1) {
                    (ea.fill0, b1)
                } else {
                    (b0, ea.fill1)
                };
                let e = &mut pieces[i].1;
                e.fill0 = f0;
                e.fill1 = f1;
                e.stroke = e.stroke.max(eb.stroke);
                gone[j] = true;
            } else if a != b && a != b.reversed() && pieces[i].0 >= n_old {
                // The old piece takes the new one's geometry, in its own direction.
                pieces[j].1.seg = if flipped { a.reversed() } else { a };
            }
        }
    }
    let mut k = 0;
    pieces.retain(|_| {
        k += 1;
        !gone[k - 1]
    });
    // Same edge twice (a split along a tangent can make one): keep the first. Old
    // geometry this edit didn't touch stays as it is.
    let mut seen = std::collections::HashSet::new();
    pieces.retain(|(i, e)| {
        if !touched(*i, e) {
            return true;
        }
        let k = if (e.seg.from, e.seg.to) <= (e.seg.to, e.seg.from) {
            e.seg
        } else {
            e.seg.reversed()
        };
        seen.insert((*i >= n_old, k))
    });
    pieces
}

/// Draws `new` (edges with their own fills and stroke) onto `old`.
pub fn draw(old: &Map, new: &Map) -> Map {
    let n_old = old.edges.len();
    let all: Vec<Edge> = old.edges.iter().chain(&new.edges).copied().collect();
    let pieces = arrange(&all, n_old);
    let new_map = Map {
        edges: pieces
            .iter()
            .filter(|(i, _)| *i >= n_old)
            .map(|(_, e)| *e)
            .collect(),
    };
    let drawn_faces = new.faces();
    // The new shape's box: old pieces outside it can't be covered.
    let nb = new
        .edges
        .iter()
        .fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |b, e| {
            let q = e.seg.hull_box();
            (b.0.min(q.0), b.1.min(q.1), b.2.max(q.2), b.3.max(q.3))
        });
    let new_has_fill = new.edges.iter().any(|e| e.fill0 != 0 || e.fill1 != 0);
    let mut out: Vec<Edge> = Vec::new();
    // Old pieces the new shape's fill doesn't cover stay as they were; pieces lying along a
    // new edge give way to it (keeping their stroke if it has none).
    // (Looked up by the segment in one direction: a traced picture has 100,000 edges and more.)
    let key = |s: &Seg| {
        if (s.from, s.to) <= (s.to, s.from) {
            *s
        } else {
            s.reversed()
        }
    };
    let new_segs: std::collections::HashSet<Seg> =
        new_map.edges.iter().map(|e| key(&e.seg)).collect();
    let mut old_strokes: std::collections::HashMap<Seg, u32> = std::collections::HashMap::new();
    for (_, o) in pieces.iter().filter(|(i, _)| *i < n_old) {
        old_strokes.entry(key(&o.seg)).or_insert(o.stroke);
    }
    let mut drawn = FaceIndex::new(new, &drawn_faces);
    for (i, e) in &pieces {
        if *i >= n_old {
            continue;
        }
        if new_segs.contains(&key(&e.seg)) {
            continue;
        }
        // Judged by the new shape as drawn: its pieces after snapping can leave slivers
        // where it nearly meets old geometry, which would misplace their faces.
        let mid = e.seg.eval(0.5);
        let inside_box = mid.0 >= nb.0 as f64
            && mid.0 <= nb.2 as f64
            && mid.1 >= nb.1 as f64
            && mid.1 <= nb.3 as f64;
        let covered = new_has_fill && inside_box && drawn.fill_at(mid) != 0;
        if !covered {
            out.push(*e);
        }
    }
    // New edges: the sides the new shape fills keep its fill; the others take their face's.
    let n_kept = out.len();
    let mut own: Vec<(bool, bool)> = vec![(true, true); n_kept];
    for e in &new_map.edges {
        let mut e = *e;
        if e.stroke == 0
            && let Some(&o) = old_strokes.get(&key(&e.seg))
        {
            e.stroke = o;
        }
        own.push((e.fill0 != 0, e.fill1 != 0));
        out.push(e);
    }
    let mut result = Map { edges: out };
    assign_fills(&mut result, &own, n_kept, old);
    let mut out = result.edges;
    // Same fill both sides, no stroke: nothing to draw.
    out.retain(|e| !(e.fill0 == e.fill1 && e.stroke == 0));
    Map { edges: out }
}

/// A rectangle as legacy 5.5 draws one: clockwise from the top-right corner, the fill on the right.
/// Coordinates in twips.
pub fn rect(l: i64, t: i64, r: i64, b: i64, fill: u32, stroke: u32) -> Map {
    let p = [
        Pt::twips(r, t),
        Pt::twips(r, b),
        Pt::twips(l, b),
        Pt::twips(l, t),
    ];
    Map {
        edges: (0..4)
            .map(|i| Edge {
                seg: Seg::line(p[i], p[(i + 1) % 4]),
                fill0: 0,
                fill1: fill,
                stroke,
            })
            .collect(),
    }
}

/// An oval as legacy 5.5 draws one: eight quadratic arcs clockwise from the rightmost point. The
/// control points sit where the arcs' end tangents meet, rounded to twips; the points between them
/// on the diagonals are the midpoints of their neighbouring control points, halves rounded down
/// (legacy 5.5: a 2000 × 1200 oval's top-right point is (1707, 175)).
pub fn oval(l: i64, t: i64, r: i64, b: i64, fill: u32, stroke: u32) -> Map {
    let (cx, cy) = ((l + r) as f64 / 2.0, (t + b) as f64 / 2.0);
    let (rx, ry) = ((r - l) as f64 / 2.0, (b - t) as f64 / 2.0);
    let tw = |x: f64, y: f64| Pt::snapped(x * PER_TWIP as f64, y * PER_TWIP as f64);
    let k = 1.0 / (std::f64::consts::PI / 8.0).cos();
    let ctrl = |i: usize| {
        let a = (22.5 + 45.0 * i as f64).to_radians();
        tw(cx + rx * k * a.cos(), cy + ry * k * a.sin())
    };
    let ctrls: Vec<Pt> = (0..8).map(ctrl).collect();
    // On-curve points: the axis ends exactly, the diagonals between the controls.
    let point = |i: usize| match i % 8 {
        0 => tw(r as f64, cy),
        2 => tw(cx, b as f64),
        4 => tw(l as f64, cy),
        6 => tw(cx, t as f64),
        j => {
            let (a, c) = (ctrls[j - 1], ctrls[j]);
            let half = |u: i64, v: i64| (u + v).div_euclid(2 * PER_TWIP) * PER_TWIP;
            Pt::new(half(a.x, c.x), half(a.y, c.y))
        }
    };
    let edges = (0..8)
        .map(|i| Edge {
            seg: Seg::quad(point(i), ctrls[i], point(i + 1)),
            fill0: 0,
            fill1: fill,
            stroke,
        })
        .collect();
    Map { edges }
}

/// The PolyStar tool's shape: a regular polygon (or, with `star` = point size 0–1, a star)
/// about (`cx`, `cy`) whose first point is at (`px`, `py`) (where the drag ends), twips.
/// As legacy 5.5 draws them: the points evenly round from the first, each rounded down to whole
/// twips; a star's inner points halfway between, at the point size times the radius.
pub fn polystar(
    (cx, cy): (f64, f64),
    (px, py): (f64, f64),
    sides: u32,
    star: Option<f64>,
    fill: u32,
    stroke: u32,
) -> Map {
    let n = sides.clamp(3, 32) as usize;
    let r = (px - cx).hypot(py - cy);
    if r < 1.0 {
        return Map::default();
    }
    let a0 = (py - cy).atan2(px - cx);
    let step = std::f64::consts::TAU / n as f64;
    let at = |a: f64, rr: f64| {
        (
            (cx + rr * a.cos()).floor() as i64,
            (cy + rr * a.sin()).floor() as i64,
        )
    };
    let mut pts = Vec::new();
    for k in 0..n {
        let a = a0 + step * k as f64;
        pts.push(at(a, r));
        if let Some(depth) = star {
            pts.push(at(a + step / 2.0, r * depth.clamp(0.0, 1.0)));
        }
    }
    polygon(&pts, fill, stroke)
}

/// A straight line (twips).
pub fn line(x0: i64, y0: i64, x1: i64, y1: i64, stroke: u32) -> Map {
    Map {
        edges: vec![Edge {
            seg: Seg::line(Pt::twips(x0, y0), Pt::twips(x1, y1)),
            fill0: 0,
            fill1: 0,
            stroke,
        }],
    }
}

/// The map's edges as a set that ignores order and direction (a reversed edge swaps its
/// fills), for comparing maps.
pub fn canonical(m: &Map) -> Vec<(Seg, u32, u32, u32)> {
    let mut v: Vec<(Seg, u32, u32, u32)> = m
        .edges
        .iter()
        .map(|e| {
            let r = e.seg.reversed();
            if (r.from, r.to) < (e.seg.from, e.seg.to) {
                (r, e.fill1, e.fill0, e.stroke)
            } else {
                (e.seg, e.fill0, e.fill1, e.stroke)
            }
        })
        .collect();
    v.sort_by_key(|(s, f0, f1, st)| (s.from, s.to, s.ctrl, *f0, *f1, *st));
    v
}

/// The Paint Bucket: gives the face at `p` the fill `fill`. `None` when `p` is in no face (legacy
/// 5.5's bucket does nothing outside a closed area).
pub fn paint(m: &Map, p: (f64, f64), fill: u32) -> Option<Map> {
    let faces = m.faces();
    let (target, _) = faces
        .cycles
        .iter()
        .enumerate()
        .filter(|(_, c)| c.area2 > 0.0 && m.encloses(c, p))
        .min_by(|a, b| {
            a.1.area2
                .partial_cmp(&b.1.area2)
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
    // The face is that cycle plus the outlines of components sitting directly in it.
    let in_face = |i: usize| {
        if i == target {
            return true;
        }
        let c = &faces.cycles[i];
        if c.area2 > 0.0 {
            return false;
        }
        let q = m.seg(c.halves[0]).from.f();
        faces
            .cycles
            .iter()
            .enumerate()
            .filter(|(_, d)| d.area2 > 0.0 && d.component != c.component && m.encloses(d, q))
            .min_by(|a, b| {
                a.1.area2
                    .partial_cmp(&b.1.area2)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .is_some_and(|(j, _)| j == target)
    };
    let mut out = m.clone();
    for (i, c) in faces.cycles.iter().enumerate() {
        if !in_face(i) {
            continue;
        }
        for &h in &c.halves {
            let e = &mut out.edges[h.edge];
            if h.fwd {
                e.fill1 = fill;
            } else {
                e.fill0 = fill;
            }
        }
    }
    out.edges.retain(|e| !(e.fill0 == e.fill1 && e.stroke == 0));
    Some(out)
}

/// The Paint Bucket's Gap Size (legacy 5.5): `m` with the gaps that close the area a click at `p`
/// fills, each a straight edge with no stroke from a line's loose end to the nearest point of
/// another line (split there) when that is nearer than `gap` (map units; 0 closes nothing).
/// Closures that don't border the clicked area are left out, so they leave no trace; the result is
/// `m` itself when none is needed.
pub fn close_gaps(m: &Map, p: (f64, f64), gap: f64) -> Map {
    if gap <= 0.0 {
        return m.clone();
    }
    let all = gap_closures(m, gap);
    if all.is_empty() {
        return m.clone();
    }
    // Which closures border the face clicked, with all of them in place.
    const MARK: u32 = u32::MAX;
    let trial = with_closures(m, &all, |_| 0);
    let Some(painted) = paint(&trial, p, MARK) else {
        return m.clone();
    };
    let same = |a: &Seg, b: &Seg| a == b || *a == b.reversed();
    let used: Vec<Closure> = all
        .into_iter()
        .filter(|c| {
            let seg = Seg::line(c.from, c.to);
            painted.edges.iter().any(|e| {
                e.stroke == 0
                    && (e.fill0 == MARK) != (e.fill1 == MARK)
                    && (same(&e.seg, &seg) || on_segment(&seg, &e.seg))
            })
        })
        .collect();
    if used.is_empty() {
        return m.clone();
    }
    let faces = m.faces();
    with_closures(m, &used, |mid| fill_at(m, &faces, mid))
}

/// A gap closure: from a loose end to a point on edge `edge` at parameter `t` (or to that
/// edge's end).
#[derive(Debug, Clone, Copy)]
struct Closure {
    from: Pt,
    to: Pt,
    edge: usize,
    t: f64,
}

/// Whether `piece` lies along `whole` (a straight line), as a piece of it cut by the
/// arrangement.
fn on_segment(whole: &Seg, piece: &Seg) -> bool {
    if piece.ctrl.is_some() {
        return false;
    }
    let (a, b) = (whole.from.f(), whole.to.f());
    let d = (b.0 - a.0, b.1 - a.1);
    let len2 = d.0 * d.0 + d.1 * d.1;
    if len2 == 0.0 {
        return false;
    }
    [piece.from.f(), piece.to.f()].iter().all(|q| {
        let v = (q.0 - a.0, q.1 - a.1);
        let t = (v.0 * d.0 + v.1 * d.1) / len2;
        let off = (v.0 * d.1 - v.1 * d.0).abs() / len2.sqrt();
        (-1e-6..=1.0 + 1e-6).contains(&t) && off <= PER_TWIP as f64
    })
}

/// Every closure shorter than `gap`: from each loose end (a point only one edge reaches) to
/// the nearest point of an edge not along its own line within twice `gap` of it.
fn gap_closures(m: &Map, gap: f64) -> Vec<Closure> {
    let mut ends: std::collections::HashMap<Pt, Vec<usize>> = std::collections::HashMap::new();
    for (i, e) in m.edges.iter().enumerate() {
        ends.entry(e.seg.from).or_default().push(i);
        ends.entry(e.seg.to).or_default().push(i);
    }
    let mut loose: Vec<(Pt, usize)> = ends
        .iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(p, v)| (*p, v[0]))
        .collect();
    loose.sort_unstable_by_key(|(p, _)| (p.x, p.y));
    let mut out: Vec<Closure> = Vec::new();
    for (end, first) in loose {
        // The line the end is on, followed through plain joints for twice the gap: too
        // near along itself to count.
        let mut own = vec![first];
        let (mut at, mut edge, mut along) = (end, first, 0.0);
        loop {
            along += seg_length(&m.edges[edge].seg);
            let s = m.edges[edge].seg;
            at = if s.from == at { s.to } else { s.from };
            let next = &ends[&at];
            if along >= 2.0 * gap || next.len() != 2 {
                break;
            }
            edge = if next[0] == edge { next[1] } else { next[0] };
            if own.contains(&edge) {
                break;
            }
            own.push(edge);
        }
        let q = end.f();
        let best = m
            .edges
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                if own.contains(i) {
                    return false;
                }
                let (x0, y0, x1, y1) = e.seg.hull_box();
                let g = gap.ceil() as i64;
                q.0 >= (x0 - g) as f64
                    && q.0 <= (x1 + g) as f64
                    && q.1 >= (y0 - g) as f64
                    && q.1 <= (y1 + g) as f64
            })
            .map(|(i, e)| {
                let (t, d) = nearest_on(&e.seg, q);
                (i, t, d)
            })
            .filter(|&(_, _, d)| d < gap)
            .min_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
        let Some((i, t, _)) = best else {
            continue;
        };
        let s = &m.edges[i].seg;
        let to = if t <= 0.0 {
            s.from
        } else if t >= 1.0 {
            s.to
        } else {
            let (x, y) = s.eval(t);
            Pt::snapped(x, y)
        };
        if to == end
            || out
                .iter()
                .any(|c| (c.from == to && c.to == end) || (c.from == end && c.to == to))
        {
            continue;
        }
        out.push(Closure {
            from: end,
            to,
            edge: i,
            t,
        });
    }
    out
}

/// The length of `s`, flattened.
fn seg_length(s: &Seg) -> f64 {
    if s.ctrl.is_none() {
        let (a, b) = (s.from.f(), s.to.f());
        return (b.0 - a.0).hypot(b.1 - a.1);
    }
    let mut pts = vec![s.from.f()];
    s.flatten(16, &mut pts);
    pts.windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum()
}

/// The parameter of the point of `s` nearest `q`, and its distance.
fn nearest_on(s: &Seg, q: (f64, f64)) -> (f64, f64) {
    let dist = |t: f64| {
        let p = s.eval(t);
        (p.0 - q.0).hypot(p.1 - q.1)
    };
    if s.ctrl.is_none() {
        let (a, b) = (s.from.f(), s.to.f());
        let d = (b.0 - a.0, b.1 - a.1);
        let len2 = d.0 * d.0 + d.1 * d.1;
        let t = if len2 == 0.0 {
            0.0
        } else {
            (((q.0 - a.0) * d.0 + (q.1 - a.1) * d.1) / len2).clamp(0.0, 1.0)
        };
        return (t, dist(t));
    }
    // A quadratic: the best of 32 samples, then narrowed around it.
    const N: usize = 32;
    let mut best = (0..=N)
        .map(|i| i as f64 / N as f64)
        .min_by(|a, b| {
            dist(*a)
                .partial_cmp(&dist(*b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0.0);
    let mut step = 1.0 / N as f64;
    for _ in 0..30 {
        let (l, r) = ((best - step).max(0.0), (best + step).min(1.0));
        for c in [l, r] {
            if dist(c) < dist(best) {
                best = c;
            }
        }
        step /= 2.0;
    }
    (best, dist(best))
}

/// `m` with `closures` put in: the edges they end on split there, each closure an edge with
/// no stroke and the fill `fill_of` its middle on both sides, everything split where it
/// crosses.
fn with_closures(m: &Map, closures: &[Closure], fill_of: impl Fn((f64, f64)) -> u32) -> Map {
    let mut cuts: Vec<Vec<(f64, Pt)>> = vec![Vec::new(); m.edges.len()];
    for c in closures {
        let s = &m.edges[c.edge].seg;
        if c.to != s.from && c.to != s.to {
            cuts[c.edge].push((c.t, c.to));
        }
    }
    let mut all: Vec<Edge> = Vec::with_capacity(m.edges.len() + closures.len());
    for (e, cut) in m.edges.iter().zip(&mut cuts) {
        if cut.is_empty() {
            all.push(*e);
            continue;
        }
        cut.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        cut.dedup_by(|a, b| a.1 == b.1);
        let (mut t0, mut p0) = (0.0, e.seg.from);
        for &(t, p) in cut.iter().chain(std::iter::once(&(1.0, e.seg.to))) {
            if p != p0 {
                all.push(Edge {
                    seg: sub(&e.seg, t0, t, p0, p),
                    ..*e
                });
            }
            (t0, p0) = (t, p);
        }
    }
    let n_old = all.len();
    for c in closures {
        let (a, b) = (c.from.f(), c.to.f());
        let f = fill_of(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
        all.push(Edge {
            seg: Seg::line(c.from, c.to),
            fill0: f,
            fill1: f,
            stroke: 0,
        });
    }
    Map {
        edges: arrange(&all, n_old).into_iter().map(|(_, e)| e).collect(),
    }
}

/// The map with every point (and control point) put through `m` (`a b c d tx ty`, the
/// translation in twips), snapped to 1/256 twip. Mirrored, the fills change sides.
pub fn transform(map: &Map, m: [f64; 6]) -> Map {
    let [a, b, c, d, tx, ty] = m;
    let k = PER_TWIP as f64;
    let f = |p: Pt| {
        let (x, y) = p.f();
        Pt::new(
            (a * x + c * y + tx * k).round() as i64,
            (b * x + d * y + ty * k).round() as i64,
        )
    };
    let mirrored = a * d - b * c < 0.0;
    let sides = |e: &Edge| match mirrored {
        true => (e.fill1, e.fill0),
        false => (e.fill0, e.fill1),
    };
    Map {
        edges: map
            .edges
            .iter()
            .map(|e| Edge {
                seg: Seg {
                    from: f(e.seg.from),
                    ctrl: e.seg.ctrl.map(f),
                    to: f(e.seg.to),
                },
                fill0: sides(e).0,
                fill1: sides(e).1,
                ..*e
            })
            .collect(),
    }
}

/// The projective map taking the box `src` (x0, y0, x1, y1) to the corners `dst` (top left,
/// top right, bottom right, bottom left), all in the same units: 3 × 3, row-major.
pub fn homography(src: (f64, f64, f64, f64), dst: [(f64, f64); 4]) -> Option<[f64; 9]> {
    let (x0, y0, x1, y1) = src;
    let s = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    // Solve the 8 × 8 system for h11 … h32 (h33 = 1) by Gaussian elimination.
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let ((x, y), (u, v)) = (s[i], dst[i]);
        a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for c in 0..8 {
        let p = (c..8).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        let pivot = a[c];
        for (r, row) in a.iter_mut().enumerate() {
            if r != c {
                let f = row[c] / pivot[c];
                for (x, p) in row.iter_mut().zip(pivot).skip(c) {
                    *x -= f * p;
                }
            }
        }
    }
    let h: Vec<f64> = (0..8).map(|i| a[i][8] / a[i][i]).collect();
    Some([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0])
}

/// Modify ▸ Transform ▸ Distort: `map` taken by the projective map from its box `src` to the
/// corners `dst` (pixels; top left, top right, bottom right, bottom left), as legacy 5.5 distorts a
/// shape (within 0.35 px). Straight edges stay straight; a curve's control point is mapped too,
/// which keeps its end tangents (a projective map takes tangent lines to tangent lines).
pub fn distort(map: &Map, src: (f64, f64, f64, f64), dst: [(f64, f64); 4]) -> Option<Map> {
    let k = 20.0 * PER_TWIP as f64;
    let h = homography(src, dst)?;
    let f = |p: Pt| {
        let (x, y) = (p.f().0 / k, p.f().1 / k);
        let w = h[6] * x + h[7] * y + h[8];
        let u = (h[0] * x + h[1] * y + h[2]) / w;
        let v = (h[3] * x + h[4] * y + h[5]) / w;
        Pt::new((u * k).round() as i64, (v * k).round() as i64)
    };
    Some(Map {
        edges: map
            .edges
            .iter()
            .map(|e| Edge {
                seg: Seg {
                    from: f(e.seg.from),
                    ctrl: e.seg.ctrl.map(f),
                    to: f(e.seg.to),
                },
                ..*e
            })
            .collect(),
    })
}

/// An envelope (Free Transform ▸ Envelope): the outline of a box as 8 cubic Béziers in
/// pixels, clockwise from the top-left corner: top left → top middle → top right → right
/// middle → bottom right → bottom middle → bottom left → left middle → top left. Each is
/// `[start, start's tangent handle, end's tangent handle, end]`.
pub type Envelope = [[(f64, f64); 4]; 8];

/// The envelope of box `b` (x0, y0, x1, y1) as it starts: its sides, the handles at thirds.
pub fn envelope_of(b: (f64, f64, f64, f64)) -> Envelope {
    let (x0, y0, x1, y1) = b;
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let anchors = [
        (x0, y0),
        (mx, y0),
        (x1, y0),
        (x1, my),
        (x1, y1),
        (mx, y1),
        (x0, y1),
        (x0, my),
    ];
    std::array::from_fn(|i| {
        let (a, b) = (anchors[i], anchors[(i + 1) % 8]);
        let at = |t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        [a, at(1.0 / 3.0), at(2.0 / 3.0), b]
    })
}

/// An envelope's 24 handles: the 8 anchors (corners and side middles, clockwise from the
/// top left), then each segment's two tangent handles in order (`8 + 2 i` leaves anchor `i`,
/// `9 + 2 i` comes into anchor `i + 1`).
pub fn envelope_handles(env: &Envelope) -> [(f64, f64); 24] {
    std::array::from_fn(|h| {
        if h < 8 {
            env[h][0]
        } else {
            env[(h - 8) / 2][1 + (h - 8) % 2]
        }
    })
}

/// `env` with handle `h` (see [`envelope_handles`]) moved by `d`: an anchor takes its two tangent
/// handles along (as legacy 5.5's do), a tangent handle moves alone.
pub fn envelope_move(env: &Envelope, h: usize, d: (f64, f64)) -> Envelope {
    let mut out = *env;
    let mv = |p: &mut (f64, f64)| *p = (p.0 + d.0, p.1 + d.1);
    if h < 8 {
        let j = (h + 7) % 8;
        mv(&mut out[h][0]);
        mv(&mut out[h][1]);
        mv(&mut out[j][3]);
        mv(&mut out[j][2]);
    } else if h < 24 {
        mv(&mut out[(h - 8) / 2][1 + (h - 8) % 2]);
    }
    out
}

/// A cubic Bézier at `t`.
pub fn cubic_at(c: &[(f64, f64); 4], t: f64) -> (f64, f64) {
    let s = 1.0 - t;
    let (b0, b1, b2, b3) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
    (
        b0 * c[0].0 + b1 * c[1].0 + b2 * c[2].0 + b3 * c[3].0,
        b0 * c[0].1 + b1 * c[1].1 + b2 * c[2].1 + b3 * c[3].1,
    )
}

/// Where the envelope `env` puts the point at `(u, v)` of its box (0.1 across and down): the Coons
/// patch of its four sides (grid lines move in proportion to their place across the whole box, and
/// a corner's move pulls the centre a quarter of the way back).
pub fn envelope_at(env: &Envelope, u: f64, v: f64) -> (f64, f64) {
    let half = |a: usize, b: usize, t: f64, rev: bool| {
        // Side made of segments a (first half) and b; `rev`: they run against the side.
        if rev {
            if t <= 0.5 {
                cubic_at(&env[a], 1.0 - 2.0 * t)
            } else {
                cubic_at(&env[b], 2.0 - 2.0 * t)
            }
        } else if t <= 0.5 {
            cubic_at(&env[a], 2.0 * t)
        } else {
            cubic_at(&env[b], 2.0 * t - 1.0)
        }
    };
    let top = half(0, 1, u, false);
    let right = half(2, 3, v, false);
    let bottom = half(5, 4, u, true);
    let left = half(7, 6, v, true);
    let (tl, tr, br, bl) = (env[0][0], env[2][0], env[4][0], env[6][0]);
    let f = |t: f64, r: f64, b: f64, l: f64, tl: f64, tr: f64, br: f64, bl: f64| {
        (1.0 - v) * t + v * b + (1.0 - u) * l + u * r
            - ((1.0 - u) * (1.0 - v) * tl + u * (1.0 - v) * tr + (1.0 - u) * v * bl + u * v * br)
    };
    (
        f(top.0, right.0, bottom.0, left.0, tl.0, tr.0, br.0, bl.0),
        f(top.1, right.1, bottom.1, left.1, tl.1, tr.1, br.1, bl.1),
    )
}

/// Whether segment `i` of `env` has a tangent handle pulled away from where its anchor took
/// it (its offset from the anchor not the one envelope `orig` started with).
fn envelope_pulled(env: &Envelope, orig: &Envelope, i: usize) -> bool {
    let off = |e: &Envelope, h: usize, a: usize| (e[i][h].0 - e[i][a].0, e[i][h].1 - e[i][a].1);
    [(1, 0), (2, 3)].iter().any(|&(h, a)| {
        let (x, y) = (off(env, h, a), off(orig, h, a));
        (x.0 - y.0).abs() > 1e-6 || (x.1 - y.1).abs() > 1e-6
    })
}

/// The envelope segment whose range a line from `a` to `c` (box coordinates, 0..1) spans
/// exactly, running along one of the box's directions: the segment of the side on its half of
/// the box (the side itself when the line lies on it), and whether it lies on that side.
/// `None` for other lines and those on the middle lines.
fn envelope_span(a: (f64, f64), c: (f64, f64)) -> Option<(usize, bool)> {
    let eq = |x: f64, y: f64| (x - y).abs() < 1e-4;
    // Which half a range spans: 0 for 0..½, 1 for ½..1.
    let half = |p: f64, q: f64| {
        let (lo, hi) = (p.min(q), p.max(q));
        if eq(lo, 0.0) && eq(hi, 0.5) {
            Some(0)
        } else if eq(lo, 0.5) && eq(hi, 1.0) {
            Some(1)
        } else {
            None
        }
    };
    if eq(a.0, c.0) {
        // Along v: the left side (segments 7 above, 6 below) or the right (2, 3).
        let (u, k) = (a.0, half(a.1, c.1)?);
        if eq(u, 0.5) {
            return None;
        }
        let seg = if u > 0.5 { [2, 3][k] } else { [7, 6][k] };
        Some((seg, eq(u, 0.0) || eq(u, 1.0)))
    } else if eq(a.1, c.1) {
        // Along u: the top (0 left, 1 right) or the bottom (5, 4).
        let (v, k) = (a.1, half(a.0, c.0)?);
        if eq(v, 0.5) {
            return None;
        }
        let seg = if v > 0.5 { [5, 4][k] } else { [0, 1][k] };
        Some((seg, eq(v, 0.0) || eq(v, 1.0)))
    } else {
        None
    }
}

/// The map warped by envelope `env` of box `b` (pixels): points go where [`envelope_at`] puts them.
/// As legacy 5.5 does, a line stays a line between its moved ends, except one covering a whole
/// segment of the envelope's outline, which follows it, and one inside the box spanning a segment's
/// range alongside a side whose tangent handle was pulled (on that side's half of the box), which
/// follows the patch. Those and curves are put through the patch in halves until a quadratic
/// follows it to within a quarter pixel (a straight result stays a line).
pub fn envelope(map: &Map, b: (f64, f64, f64, f64), env: &Envelope) -> Map {
    let k = 20.0 * PER_TWIP as f64;
    let (w, h) = (b.2 - b.0, b.3 - b.1);
    if w <= 0.0 || h <= 0.0 {
        return map.clone();
    }
    let uv = |p: (f64, f64)| ((p.0 / k - b.0) / w, (p.1 / k - b.1) / h);
    let warp = |p: (f64, f64)| {
        let (u, v) = uv(p);
        let q = envelope_at(env, u, v);
        (q.0 * k, q.1 * k)
    };
    let snap = |p: (f64, f64)| Pt::snapped(p.0, p.1);
    let orig = envelope_of(b);
    let tol = 0.25 * k;
    let mut edges = Vec::new();
    for e in &map.edges {
        // A line across the whole box (a side from corner to corner) is taken in two at the middle
        // anchor, each half on its own (a plain rectangle's side bends in the half whose tangent
        // was pulled).
        let mut pieces = vec![e.seg];
        if e.seg.ctrl.is_none() {
            let (a, c) = (uv(e.seg.from.f()), uv(e.seg.to.f()));
            let eq = |x: f64, y: f64| (x - y).abs() < 1e-4;
            let full = |p: f64, q: f64| eq(p.min(q), 0.0) && eq(p.max(q), 1.0);
            if (eq(a.0, c.0) && full(a.1, c.1)) || (eq(a.1, c.1) && full(a.0, c.0)) {
                let m = e.seg.eval(0.5);
                let m = Pt::snapped(m.0, m.1);
                pieces = vec![Seg::line(e.seg.from, m), Seg::line(m, e.seg.to)];
            }
        }
        let mut out: Vec<Seg> = Vec::new();
        for s in pieces {
            let straight = s.ctrl.is_none()
                && match envelope_span(uv(s.from.f()), uv(s.to.f())) {
                    Some((_, true)) => false,
                    Some((seg, false)) => !envelope_pulled(env, &orig, seg),
                    None => true,
                };
            if straight {
                out.push(Seg::line(snap(warp(s.from.f())), snap(warp(s.to.f()))));
            } else {
                // (t0, t1, depth) pieces still to place, in order.
                let mut todo = vec![(0.0_f64, 1.0_f64, 0_u32)];
                while let Some((t0, t1, depth)) = todo.pop() {
                    let (a, c) = (warp(s.eval(t0)), warp(s.eval(t1)));
                    let tm = (t0 + t1) / 2.0;
                    let m = warp(s.eval(tm));
                    // The quadratic through a, m (at its middle) and c.
                    let ctrl = (2.0 * m.0 - (a.0 + c.0) / 2.0, 2.0 * m.1 - (a.1 + c.1) / 2.0);
                    let quad = |t: f64| {
                        let r = 1.0 - t;
                        (
                            r * r * a.0 + 2.0 * r * t * ctrl.0 + t * t * c.0,
                            r * r * a.1 + 2.0 * r * t * ctrl.1 + t * t * c.1,
                        )
                    };
                    let err = [0.25, 0.75]
                        .iter()
                        .map(|&f| {
                            let q = warp(s.eval(t0 + (t1 - t0) * f));
                            let p = quad(f);
                            (q.0 - p.0).hypot(q.1 - p.1)
                        })
                        .fold(0.0, f64::max);
                    if err > tol && depth < 8 {
                        // Second half after the first: pushed first.
                        todo.push((tm, t1, depth + 1));
                        todo.push((t0, tm, depth + 1));
                        continue;
                    }
                    let (pa, pc) = (snap(a), snap(c));
                    let bend = (m.0 - (a.0 + c.0) / 2.0).hypot(m.1 - (a.1 + c.1) / 2.0);
                    out.push(if bend <= PER_TWIP as f64 {
                        Seg::line(pa, pc)
                    } else {
                        Seg::quad(pa, snap(ctrl), pc)
                    });
                }
            }
        }
        // Halves both straight and in line are one line again (an unchanged side stays whole).
        if let [p, q] = out[..]
            && p.ctrl.is_none()
            && q.ctrl.is_none()
            && {
                let (a, m, c) = (p.from.f(), p.to.f(), q.to.f());
                let l = (c.0 - a.0).hypot(c.1 - a.1);
                l > 0.0
                    && ((m.0 - a.0) * (c.1 - a.1) - (m.1 - a.1) * (c.0 - a.0)).abs() / l
                        <= PER_TWIP as f64
            }
        {
            out = vec![Seg::line(p.from, q.to)];
        }
        // The pieces join end to end (each end is warped from the same point).
        for seg in out {
            if seg.from != seg.to {
                edges.push(Edge { seg, ..*e });
            }
        }
    }
    Map { edges }
}

/// A closed polygon (twip points, in any order of winding) filled with `fill` inside.
pub fn polygon(pts: &[(i64, i64)], fill: u32, stroke: u32) -> Map {
    let mut p: Vec<Pt> = pts.iter().map(|&(x, y)| Pt::twips(x, y)).collect();
    p.dedup();
    if p.len() > 1 && p.first() == p.last() {
        p.pop();
    }
    if p.len() < 3 {
        return Map::default();
    }
    // Clockwise on screen keeps the fill on the right.
    let area: f64 = (0..p.len())
        .map(|i| Seg::line(p[i], p[(i + 1) % p.len()]).area2())
        .sum();
    if area < 0.0 {
        p.reverse();
    }
    Map {
        edges: (0..p.len())
            .map(|i| Edge {
                seg: Seg::line(p[i], p[(i + 1) % p.len()]),
                fill0: 0,
                fill1: fill,
                stroke,
            })
            .collect(),
    }
}

/// The area a Lasso outline (twip points, closed back to the first) encloses, filled with
/// `fill`: where it crosses itself, the parts inside an odd number of times, as one valid
/// map (self-crossings split).
pub fn lasso_region(pts: &[(f64, f64)], fill: u32) -> Map {
    let pts: Vec<(i64, i64)> = pts
        .iter()
        .map(|p| (p.0.round() as i64, p.1.round() as i64))
        .collect();
    let outline = polygon(&pts, 1, 0);
    if outline.edges.is_empty() {
        return outline;
    }
    let segs: Vec<Seg> = outline.edges.iter().map(|e| e.seg).collect();
    let edges: Vec<Edge> = outline
        .edges
        .iter()
        .map(|e| Edge {
            fill0: 0,
            fill1: 0,
            ..*e
        })
        .collect();
    fill_arrangement(&edges, |p| crate::map::odd(segs.iter().copied(), p), fill)
}

/// `map` cut by the filled area of `region` (Modify ▸ Combine Objects, learned from legacy
/// 5.5): with `keep_inside`, only what lies inside it (Crop), otherwise only what
/// lies outside it (Punch). Fills and strokes keep their styles; the cuts along the region's
/// outline get no stroke, and strokes lying along that outline stay.
pub fn clip(map: &Map, region: &Map, keep_inside: bool) -> Map {
    overlay(
        map,
        region,
        |_, old, inside| if inside == keep_inside { old } else { 0 },
        |_, inside| inside != keep_inside,
    )
}

/// `map` with the outline of `region`'s filled area laid over it, each face's fill decided
/// again by `fill_of(point, its fill in map, inside region)` and each stroke dropped where
/// `stroke_gone(point, inside region)` holds on both sides of it (so a stroke along the
/// region's outline is judged by both). The region's outline itself gets no stroke. The
/// Brush's and Eraser's modes and Combine Objects are rules over this.
pub fn overlay(
    map: &Map,
    region: &Map,
    fill_of: impl Fn((f64, f64), u32, bool) -> u32,
    stroke_gone: impl Fn((f64, f64), bool) -> bool,
) -> Map {
    let region_faces = region.faces();
    let map_faces = map.faces();
    let in_region = |p: (f64, f64)| fill_at(region, &region_faces, p) != 0;
    let mut edges: Vec<Edge> = map
        .edges
        .iter()
        .map(|e| Edge {
            fill0: 0,
            fill1: 0,
            ..*e
        })
        .collect();
    edges.extend(
        region
            .edges
            .iter()
            .filter(|e| (e.fill0 != 0) != (e.fill1 != 0))
            .map(|e| Edge {
                fill0: 0,
                fill1: 0,
                stroke: 0,
                ..*e
            }),
    );
    if edges.is_empty() {
        return Map::default();
    }
    let mut m = fill_arrangement_by(&edges, |p| {
        fill_of(p, fill_at(map, &map_faces, p), in_region(p))
    });
    let off = 0.5 * PER_TWIP as f64;
    let gone = |p: (f64, f64)| stroke_gone(p, in_region(p));
    for e in &mut m.edges {
        if e.stroke == 0 {
            continue;
        }
        let a = e.seg.eval(0.45);
        let b = e.seg.eval(0.55);
        let mid = e.seg.eval(0.5);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        let dropped = if len > 0.0 {
            let (nx, ny) = (-dy / len * off, dx / len * off);
            gone((mid.0 + nx, mid.1 + ny)) && gone((mid.0 - nx, mid.1 - ny))
        } else {
            gone(mid)
        };
        if dropped {
            e.stroke = 0;
        }
    }
    m.edges.retain(|e| e.fill0 != e.fill1 || e.stroke != 0);
    m
}

/// The Brush's modes (legacy 5.5's Tools panel options).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrushMode {
    /// Paints over fills and lines.
    #[default]
    Normal,
    /// Paints fills and empty areas, leaving lines alone.
    Fills,
    /// Paints only empty areas.
    Behind,
    /// Paints only inside the selected fills.
    Selection,
    /// Paints only the area (filled or empty) the stroke starts in, leaving lines alone.
    Inside,
}

/// The Eraser's modes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EraseMode {
    /// Erases fills and lines.
    #[default]
    Normal,
    /// Erases fills only.
    Fills,
    /// Erases lines only.
    Lines,
    /// Erases only the selected fills.
    SelectedFills,
    /// Erases only the fill the stroke starts in.
    Inside,
}

/// The smallest face of `map` (index into `faces.cycles`) around `p`: None outside them all.
fn face_around(map: &Map, faces: &Faces, p: (f64, f64)) -> Option<usize> {
    faces
        .cycles
        .iter()
        .enumerate()
        .filter(|(_, c)| c.area2 > 0.0 && map.encloses(c, p))
        .min_by(|a, b| {
            a.1.area2
                .partial_cmp(&b.1.area2)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
}

/// A Brush stroke (`area`, from [`brush`]) painted onto `map` with `fill` in `mode`.
/// `start` is where the stroke began (Paint Inside; in map units, unlike `brush`'s points), `selected` the selected part of `map`
/// (Paint Selection; without one nothing is painted).
pub fn paint_brush(
    map: &Map,
    area: &Map,
    fill: u32,
    mode: BrushMode,
    start: (f64, f64),
    selected: Option<&Map>,
) -> Map {
    match mode {
        BrushMode::Normal => {
            let area = Map {
                edges: area
                    .edges
                    .iter()
                    .map(|e| Edge {
                        fill0: if e.fill0 != 0 { fill } else { 0 },
                        fill1: if e.fill1 != 0 { fill } else { 0 },
                        ..*e
                    })
                    .collect(),
            };
            draw(map, &area)
        }
        BrushMode::Fills => overlay(
            map,
            area,
            |_, old, i| if i { fill } else { old },
            |_, _| false,
        ),
        BrushMode::Behind => overlay(
            map,
            area,
            |_, old, i| if i && old == 0 { fill } else { old },
            |_, _| false,
        ),
        BrushMode::Selection => {
            let Some(sel) = selected else {
                return map.clone();
            };
            let sf = sel.faces();
            overlay(
                map,
                area,
                |p, old, i| {
                    if i && old != 0 && fill_at(sel, &sf, p) != 0 {
                        fill
                    } else {
                        old
                    }
                },
                |_, _| false,
            )
        }
        BrushMode::Inside => {
            let faces = map.faces();
            let at = face_around(map, &faces, start);
            overlay(
                map,
                area,
                |p, old, i| {
                    if i && face_around(map, &faces, p) == at {
                        fill
                    } else {
                        old
                    }
                },
                |_, _| false,
            )
        }
    }
}

/// An Eraser stroke along `points` (twips), a `shape` tip `size` across, in `mode` (see [`paint_brush`]
/// for `start`, in map units, and `selected`).
pub fn erase_mode(
    map: &Map,
    points: &[(f64, f64)],
    size: f64,
    shape: BrushShape,
    mode: EraseMode,
    start: (f64, f64),
    selected: Option<&Map>,
) -> Map {
    if mode == EraseMode::Normal {
        return erase_tip(map, points, size, shape);
    }
    let area = brush_tip(points, size, shape, 1);
    match mode {
        EraseMode::Normal => unreachable!(),
        EraseMode::Fills => overlay(
            map,
            &area,
            |_, old, i| if i { 0 } else { old },
            |_, _| false,
        ),
        EraseMode::Lines => overlay(map, &area, |_, old, _| old, |_, i| i),
        EraseMode::SelectedFills => {
            let Some(sel) = selected else {
                return map.clone();
            };
            let sf = sel.faces();
            overlay(
                map,
                &area,
                |p, old, i| {
                    if i && fill_at(sel, &sf, p) != 0 {
                        0
                    } else {
                        old
                    }
                },
                |_, _| false,
            )
        }
        EraseMode::Inside => {
            let faces = map.faces();
            if fill_at(map, &faces, start) == 0 {
                return map.clone();
            }
            let at = face_around(map, &faces, start);
            overlay(
                map,
                &area,
                |p, old, i| {
                    if i && face_around(map, &faces, p) == at {
                        0
                    } else {
                        old
                    }
                },
                |_, _| false,
            )
        }
    }
}

/// The filled area of `area` grown (`by` > 0) or shrunk (`by` < 0) by `by` twips, with
/// round outer corners (the outline swept by a round brush 2·|by| across), filled with
/// `fill`.
pub fn offset_fill(area: &Map, by: f64, fill: u32) -> Map {
    let bounds: Vec<Edge> = area
        .edges
        .iter()
        .filter(|e| (e.fill0 != 0) != (e.fill1 != 0))
        .map(|e| Edge {
            fill0: 0,
            fill1: 0,
            stroke: 0,
            ..*e
        })
        .collect();
    let area_faces = area.faces();
    let in_area = |p: (f64, f64)| fill_at(area, &area_faces, p) != 0;
    if by.abs() < 1.0 {
        return fill_arrangement(&bounds, in_area, fill);
    }
    let segs: Vec<Seg> = bounds.iter().map(|e| e.seg).collect();
    let style = crate::outline::Style {
        width: 2.0 * by.abs(),
        cap: crate::outline::Cap::Round,
        join: crate::outline::Join::Round,
    };
    let band = crate::outline::outline(&segs, style, 1);
    let band_faces = band.faces();
    let in_band = |p: (f64, f64)| fill_at(&band, &band_faces, p) != 0;
    let mut edges = bounds;
    edges.extend(band.edges.iter().map(|e| Edge {
        fill0: 0,
        fill1: 0,
        stroke: 0,
        ..*e
    }));
    if by > 0.0 {
        fill_arrangement(&edges, |p| in_area(p) || in_band(p), fill)
    } else {
        fill_arrangement(&edges, |p| in_area(p) && !in_band(p), fill)
    }
}

/// The selected fills `sel` (a piece of a shape, see [`crate::select::piece`]) as each of
/// their fills' areas alone.
fn fills_of(sel: &Map) -> Vec<(u32, Map)> {
    let mut fills: Vec<u32> = sel
        .edges
        .iter()
        .flat_map(|e| [e.fill0, e.fill1])
        .filter(|&f| f != 0)
        .collect();
    fills.sort_unstable();
    fills.dedup();
    fills
        .into_iter()
        .map(|f| {
            let only = |v: u32| if v == f { 1 } else { 0 };
            let m = Map {
                edges: sel
                    .edges
                    .iter()
                    .map(|e| Edge {
                        fill0: only(e.fill0),
                        fill1: only(e.fill1),
                        stroke: 0,
                        ..*e
                    })
                    .filter(|e| e.fill0 != e.fill1)
                    .collect(),
            };
            (f, m)
        })
        .collect()
}

/// Modify ▸ Shape ▸ Expand Fill, as legacy 5.5 does it (its GUI, job m4-gui-shape): each of the
/// selected fills (`sel`) grown, or with `inset` shrunk, by half of `distance` twips (legacy 5.5
/// moves the outline by half the distance asked for), with round outer corners, then drawn onto
/// `base` (the shape with the selected fills taken out), covering what it overlaps.
pub fn expand_fill(base: &Map, sel: &Map, distance: f64, inset: bool) -> Map {
    let by = if inset {
        -distance / 2.0
    } else {
        distance / 2.0
    };
    let mut out = base.clone();
    for (f, area) in fills_of(sel) {
        let grown = offset_fill(&area, by, f);
        if !grown.edges.is_empty() {
            out = draw(&out, &grown);
        }
    }
    out
}

/// Modify ▸ Shape ▸ Soften Fill Edges (legacy 5.5's GUI, job m4-gui-shape): each selected fill as
/// `steps` nested outlines, half of `distance` apart in all, from the fill at full alpha inside to
/// its lightest band outside (alpha 1 − i/steps for band i). Expanding, the outlines lie 1.=steps
/// steps outside the fill; insetting, 0.steps steps inside it. `alpha_fill(fill, alpha)` gives the
/// style for a fill at an alpha (alpha 1: itself).
pub fn soften_fill(
    base: &Map,
    sel: &Map,
    distance: f64,
    steps: u32,
    inset: bool,
    mut alpha_fill: impl FnMut(u32, f64) -> u32,
) -> Map {
    let steps = steps.max(1);
    let step = distance / 2.0 / f64::from(steps);
    let mut out = base.clone();
    for (f, area) in fills_of(sel) {
        for i in (0..steps).rev() {
            let k = if inset {
                f64::from(i + 1) - f64::from(steps)
            } else {
                f64::from(i + 1)
            };
            let alpha = 1.0 - f64::from(i) / f64::from(steps);
            let fill = if i == 0 { f } else { alpha_fill(f, alpha) };
            let ring = offset_fill(&area, k * step, fill);
            if !ring.edges.is_empty() {
                out = draw(&out, &ring);
            }
        }
    }
    out
}

/// The union of closed outlines (`shapes`, each with its fill on the inside) as one area
/// filled with `fill`. All edges go into one arrangement; each face of it is in the union
/// if a point inside it is inside one of the original (unsnapped) outlines, so snapping can
/// at worst misjudge slivers narrower than a twip.
pub fn union(shapes: &[Map], fill: u32) -> Map {
    let all: Vec<Edge> = shapes
        .iter()
        .flat_map(|m| m.edges.iter().copied())
        .collect();
    if all.is_empty() {
        return Map::default();
    }
    let shape_faces: Vec<Faces> = shapes.iter().map(Map::faces).collect();
    let inside = |p: (f64, f64)| {
        shapes
            .iter()
            .zip(&shape_faces)
            .any(|(m, f)| fill_at(m, f, p) != 0)
    };
    let all: Vec<Edge> = all.into_iter().map(|e| Edge { stroke: 0, ..e }).collect();
    fill_arrangement(&all, inside, fill)
}

/// `edges` (which may cross each other) as one arrangement whose faces are filled with
/// `fill` where `inside` says a point in them is inside; the edges keep their strokes.
/// Each face is decided by a majority of points well inside it, so snapping can at worst
/// misjudge slivers narrower than a twip.
pub fn fill_arrangement(edges: &[Edge], inside: impl Fn((f64, f64)) -> bool, fill: u32) -> Map {
    fill_arrangement_by(edges, |p| if inside(p) { fill } else { 0 })
}

/// As [`fill_arrangement`], each face taking the fill `fill_of` gives points in it (0:
/// none), by a majority of the points tried.
pub fn fill_arrangement_by(edges: &[Edge], fill_of: impl Fn((f64, f64)) -> u32) -> Map {
    if edges.is_empty() {
        return Map::default();
    }
    let pieces = arrange(edges, 0);
    let mut m = Map {
        edges: pieces
            .iter()
            .map(|(_, e)| Edge {
                fill0: 0,
                fill1: 0,
                ..*e
            })
            .collect(),
    };
    let faces = m.faces();
    let owner = m.face_of(&faces);
    let holes = holes_of(&faces, &owner);
    // In or out, by a majority of points inside each face near its longest edges.
    let mut filled = vec![0u32; faces.cycles.len()];
    for (i, c) in faces.cycles.iter().enumerate() {
        if c.area2 > 0.0 {
            filled[i] = face_vote(&m, &faces, &holes, i, &fill_of);
        }
    }
    let mut set = Vec::new();
    for (i, c) in faces.cycles.iter().enumerate() {
        let v = owner[i].map_or(0, |f| filled[f]);
        for &h in &c.halves {
            set.push((h, v));
        }
    }
    for (h, v) in set {
        let e = &mut m.edges[h.edge];
        if h.fwd {
            e.fill1 = v;
        } else {
            e.fill0 = v;
        }
    }
    m.edges.retain(|e| e.fill0 != e.fill1 || e.stroke != 0);
    m
}

/// The Brush: the area a round brush `size` twips across sweeps along `points` (twips), filled with
/// `fill`, as legacy 5.5's brush makes it: the path smoothed into curves (its strokes follow curves
/// through sparse mouse samples), then outlined at the brush's width with round ends and joins,
/// which gives curved outlines of few edges ([`crate::outline::outline`]). A click is a round dot.
pub fn brush(points: &[(f64, f64)], size: f64, fill: u32) -> Map {
    let r = (size / 2.0).max(1.0);
    // Mouse samples joined by straight runs would give straight pieces meeting curves at
    // an angle: round the sample path off first (Chaikin's corner cutting, ends kept).
    let mut path: Vec<(f64, f64)> = points.to_vec();
    path.dedup();
    for _ in 0..3 {
        if path.len() < 3 {
            break;
        }
        let mut next = vec![path[0]];
        for w in path.windows(2) {
            let (a, b) = (w[0], w[1]);
            next.push((0.75 * a.0 + 0.25 * b.0, 0.75 * a.1 + 0.25 * b.1));
            next.push((0.25 * a.0 + 0.75 * b.0, 0.25 * a.1 + 0.75 * b.1));
        }
        next.push(path[path.len() - 1]);
        path = next;
    }
    let tol = (r * 0.6).max(30.0);
    let segs = crate::fit::smooth_corners(&path, tol, tol / 4.0);
    if segs.is_empty() {
        let Some(&(x, y)) = points.first() else {
            return Map::default();
        };
        let ri = r.round() as i64;
        let (cx, cy) = (x.round() as i64, y.round() as i64);
        return oval(cx - ri, cy - ri, cx + ri, cy + ri, fill, 0);
    }
    let style = crate::outline::Style {
        width: 2.0 * r,
        cap: crate::outline::Cap::Round,
        join: crate::outline::Join::Round,
    };
    let m = crate::outline::outline(&segs, style, fill);
    if !m.edges.is_empty() && m.check().is_empty() {
        return m;
    }
    brush_polygons(points, size, fill)
}

/// The Brush's and Eraser's tip shapes, in the order of legacy 5.5's Brush Shape popup (the Eraser
/// offers round and square). Sizes are screen pixels; the narrow side of an oval or rectangle is
/// 3/8 of the size; a slanted line is a bar about 1/8 of the size thick spanning the size
/// vertically and 0.6, 0.9 or 1.2 of it across (8 and 16 pixels).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrushShape {
    #[default]
    Round,
    TallOval,
    WideOval,
    Square,
    TallRect,
    WideRect,
    /// Lines rising to the right, steepest first.
    Slant1,
    Slant2,
    Slant3,
}

impl BrushShape {
    pub const ALL: [BrushShape; 9] = [
        BrushShape::Round,
        BrushShape::TallOval,
        BrushShape::WideOval,
        BrushShape::Square,
        BrushShape::TallRect,
        BrushShape::WideRect,
        BrushShape::Slant1,
        BrushShape::Slant2,
        BrushShape::Slant3,
    ];

    /// The tip `size` across as a convex outline round the origin, clockwise on screen (y
    /// down); ovals as 32-gons.
    pub fn outline(self, size: f64) -> Vec<(f64, f64)> {
        let h = size / 2.0;
        let n = size * 3.0 / 16.0;
        let ellipse = |rx: f64, ry: f64| {
            (0..32)
                .map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / 32.0;
                    (rx * a.cos(), ry * a.sin())
                })
                .collect()
        };
        let slant = |k: f64| {
            let (w, t) = (k * size / 2.0, size / 16.0);
            vec![(-w - t, h), (w - t, -h), (w + t, -h), (-w + t, h)]
        };
        match self {
            BrushShape::Round => ellipse(h, h),
            BrushShape::TallOval => ellipse(n, h),
            BrushShape::WideOval => ellipse(h, n),
            BrushShape::Square => vec![(-h, -h), (h, -h), (h, h), (-h, h)],
            BrushShape::TallRect => vec![(-n, -h), (n, -h), (n, h), (-n, h)],
            BrushShape::WideRect => vec![(-h, -n), (h, -n), (h, n), (-h, n)],
            BrushShape::Slant1 => slant(0.6),
            BrushShape::Slant2 => slant(0.9),
            BrushShape::Slant3 => slant(1.2),
        }
    }
}

/// The area a brush of `shape`, `size` twips across, sweeps along `points` (twips), filled
/// with `fill`. Round is [`brush`]; the other tips are swept as the convex hulls of the tip
/// at each pair of neighbouring points of the path straightened, unioned. A click is the
/// tip itself (an oval as [`oval`] draws one).
pub fn brush_tip(points: &[(f64, f64)], size: f64, shape: BrushShape, fill: u32) -> Map {
    if shape == BrushShape::Round {
        return brush(points, size, fill);
    }
    let tip = shape.outline(size.max(2.0));
    let path: Vec<(f64, f64)> = {
        let segs = crate::fit::straighten(points, (size / 24.0).max(2.0));
        let k = PER_TWIP as f64;
        let mut v: Vec<(f64, f64)> = Vec::new();
        for s in &segs {
            if v.is_empty() {
                v.push((s.from.x as f64 / k, s.from.y as f64 / k));
            }
            v.push((s.to.x as f64 / k, s.to.y as f64 / k));
        }
        v.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 1.0);
        v
    };
    let at = |p: (f64, f64)| -> Vec<(i64, i64)> {
        tip.iter()
            .map(|q| ((p.0 + q.0).round() as i64, (p.1 + q.1).round() as i64))
            .collect()
    };
    if path.len() < 2 {
        let Some(&p) = path.first().or(points.first()) else {
            return Map::default();
        };
        if matches!(shape, BrushShape::TallOval | BrushShape::WideOval) {
            let b = at(p);
            let (l, r) = (b.iter().map(|q| q.0).min(), b.iter().map(|q| q.0).max());
            let (t, bt) = (b.iter().map(|q| q.1).min(), b.iter().map(|q| q.1).max());
            return oval(l.unwrap(), t.unwrap(), r.unwrap(), bt.unwrap(), fill, 0);
        }
        return polygon(&at(p), fill, 0);
    }
    let parts: Vec<Map> = path
        .windows(2)
        .map(|w| {
            let mut pts = at(w[0]);
            pts.extend(at(w[1]));
            polygon(&convex_hull(pts), fill, 0)
        })
        .collect();
    union(&parts, fill)
}

/// The convex hull of `pts`, counter-clockwise in y-up terms, without collinear points.
fn convex_hull(mut pts: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    pts.sort_unstable();
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: (i64, i64), a: (i64, i64), b: (i64, i64)| {
        (a.0 - o.0) as i128 * (b.1 - o.1) as i128 - (a.1 - o.1) as i128 * (b.0 - o.0) as i128
    };
    let mut h: Vec<(i64, i64)> = Vec::with_capacity(pts.len() * 2);
    for pass in 0..2 {
        let start = h.len();
        let it: Box<dyn Iterator<Item = &(i64, i64)>> = if pass == 0 {
            Box::new(pts.iter())
        } else {
            Box::new(pts.iter().rev())
        };
        for &p in it {
            while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], p) <= 0 {
                h.pop();
            }
            h.push(p);
        }
        h.pop();
    }
    h
}

/// The Brush as polygons: capsules along the path straightened, unioned. The fallback
/// where the curved outline doesn't come out valid.
fn brush_polygons(points: &[(f64, f64)], size: f64, fill: u32) -> Map {
    let r = (size / 2.0).max(1.0);
    // Follow the path's shape, not every mouse sample.
    let path: Vec<(f64, f64)> = {
        let segs = crate::fit::straighten(points, (r / 12.0).max(2.0));
        let mut v: Vec<(f64, f64)> = Vec::new();
        for s in &segs {
            let k = PER_TWIP as f64;
            if v.is_empty() {
                v.push((s.from.x as f64 / k, s.from.y as f64 / k));
            }
            v.push((s.to.x as f64 / k, s.to.y as f64 / k));
        }
        if v.is_empty() {
            points.first().copied().into_iter().collect()
        } else {
            v
        }
    };
    // The round ends a little wider than the body: a body's sides tangent to its ends'
    // circles would be the hardest case for merging, crossing them at an angle is not.
    // The margin clears the snapping distances (a few twips) on small brushes too.
    let ri = (r + (r * 0.03).max(4.0)).round() as i64;
    // Round ends as polygons: with straight lines only, the arrangement's intersections and
    // vertex order are exact (curves meeting at shallow angles are the fragile case).
    let sides = ((ri as f64 / 4.0).clamp(8.0, 48.0)) as usize;
    let dot = |p: (f64, f64)| {
        let pts: Vec<(i64, i64)> = (0..sides)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / sides as f64;
                (
                    (p.0 + ri as f64 * a.cos()).round() as i64,
                    (p.1 + ri as f64 * a.sin()).round() as i64,
                )
            })
            .collect();
        polygon(&pts, fill, 0)
    };
    let Some(&first) = path.first() else {
        return Map::default();
    };
    let mut parts = vec![dot(first)];
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = (b.0 - a.0, b.1 - a.1);
        let l = d.0.hypot(d.1);
        if l < 1.0 {
            continue;
        }
        let n = (-d.1 / l * r, d.0 / l * r);
        let q = |p: (f64, f64)| (p.0.round() as i64, p.1.round() as i64);
        parts.push(polygon(
            &[
                q((a.0 + n.0, a.1 + n.1)),
                q((b.0 + n.0, b.1 + n.1)),
                q((b.0 - n.0, b.1 - n.1)),
                q((a.0 - n.0, a.1 - n.1)),
            ],
            fill,
            0,
        ));
        parts.push(dot(b));
    }
    union(&parts, fill)
}

/// The Eraser (normal mode): clears fills and strokes in the area a round eraser `size`
/// twips across sweeps along `points` (twips).
pub fn erase(map: &Map, points: &[(f64, f64)], size: f64) -> Map {
    erase_tip(map, points, size, BrushShape::Round)
}

/// The Eraser (normal mode) with a tip of `shape`.
pub fn erase_tip(map: &Map, points: &[(f64, f64)], size: f64, shape: BrushShape) -> Map {
    // Draw the swept area with a fill no shape uses, which covers what is under it, then
    // clear that fill.
    const GONE: u32 = u32::MAX;
    let mut m = draw(map, &brush_tip(points, size, shape, GONE));
    for e in &mut m.edges {
        if e.fill0 == GONE {
            e.fill0 = 0;
        }
        if e.fill1 == GONE {
            e.fill1 = 0;
        }
    }
    m.edges.retain(|e| !(e.fill0 == e.fill1 && e.stroke == 0));
    m
}

#[cfg(test)]
mod distort_tests {
    use super::*;

    /// A 200 × 100 rectangle crossed by two lines, its top-right corner dragged from (300, 120) to
    /// (339.85, 149.875); legacy 5.5's points within 0.35 px.
    #[test]
    fn as_legacy() {
        let k = 20.0 * PER_TWIP as f64;
        let src = (100.0, 120.0, 300.0, 220.0);
        let dst = [
            (100.0, 120.0),
            (339.85, 149.875),
            (300.0, 220.0),
            (100.0, 220.0),
        ];
        let line = |a: (f64, f64), b: (f64, f64)| Edge {
            seg: Seg {
                from: Pt::new((a.0 * k) as i64, (a.1 * k) as i64),
                ctrl: None,
                to: Pt::new((b.0 * k) as i64, (b.1 * k) as i64),
            },
            fill0: 0,
            fill1: 0,
            stroke: 1,
        };
        let m = Map {
            edges: vec![
                line((200.0, 120.0), (200.0, 170.0)),
                line((100.0, 170.0), (300.0, 170.0)),
            ],
        };
        let d = distort(&m, src, dst).unwrap();
        let px = |p: Pt| (p.f().0 / k, p.f().1 / k);
        let near = |p: Pt, q: (f64, f64)| {
            let p = px(p);
            (p.0 - q.0).abs() <= 0.35 && (p.1 - q.1).abs() <= 0.35
        };
        assert!(near(d.edges[0].seg.from, (240.85, 137.625)));
        assert!(near(d.edges[0].seg.to, (226.2, 183.175)));
        assert!(near(d.edges[1].seg.from, (100.25, 176.3)));
        assert!(near(d.edges[1].seg.to, (318.3, 188.2)));
    }
}
