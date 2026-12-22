//! The planar map: legacy 5.5's shape representation, a set of edges each with a fill on its left
//! (`fill0`), a fill on its right (`fill1`) and a stroke. Style 0 is "none".
//!
//! Faces are not stored; [`Map::faces`] traces them. Sides are as seen on screen (y down):
//! walking an edge from its start, `fill1` is on the right.

use std::collections::HashMap;

use crate::seg::{Pt, Seg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Edge {
    pub seg: Seg,
    /// Fill on the left (0: none).
    pub fill0: u32,
    /// Fill on the right (0: none).
    pub fill1: u32,
    /// Stroke (0: none).
    pub stroke: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map {
    pub edges: Vec<Edge>,
}

/// One direction of an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Half {
    pub edge: usize,
    /// Along the edge (from → to) rather than against it.
    pub fwd: bool,
}

impl Half {
    pub fn twin(self) -> Self {
        Self {
            edge: self.edge,
            fwd: !self.fwd,
        }
    }
}

/// A closed walk around a face, the face on its right.
#[derive(Debug, Clone)]
pub struct Cycle {
    pub halves: Vec<Half>,
    /// Twice the signed area: positive for a face's outer boundary (clockwise on screen),
    /// negative for the outline of a connected component seen from outside it.
    pub area2: f64,
    /// The connected component (of edges) the cycle belongs to.
    pub component: usize,
}

/// The traced faces of a map.
#[derive(Debug, Clone, Default)]
pub struct Faces {
    pub cycles: Vec<Cycle>,
}

/// A way the map breaks the planar-map rules.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// Edges around one face disagree about its fill.
    FaceFills { cycle: usize, fills: Vec<u32> },
    /// A component sits in a face whose fill differs from what its outline says.
    HoleFill {
        cycle: usize,
        outline: u32,
        around: u32,
    },
    /// Two edges cross, overlap, or one ends in the middle of the other: the map is not
    /// planar there.
    Crossing { a: usize, b: usize },
}

impl Map {
    /// The half's segment in its direction of travel.
    pub fn seg(&self, h: Half) -> Seg {
        let s = self.edges[h.edge].seg;
        if h.fwd { s } else { s.reversed() }
    }

    /// The fill on the half's right.
    pub fn right_fill(&self, h: Half) -> u32 {
        let e = &self.edges[h.edge];
        if h.fwd { e.fill1 } else { e.fill0 }
    }

    /// Traces every face boundary.
    pub fn faces(&self) -> Faces {
        // Outgoing halves at each vertex, in order of the direction they leave in.
        let mut out: HashMap<Pt, Vec<Half>> = HashMap::new();
        for (i, e) in self.edges.iter().enumerate() {
            if e.seg.is_degenerate() {
                continue;
            }
            for fwd in [true, false] {
                let h = Half { edge: i, fwd };
                out.entry(self.seg(h).from).or_default().push(h);
            }
        }
        // Order by direction of departure, clockwise on screen (y down) from −π inclusive.
        // A line's direction is exact. A curve's is the direction to its point a short way
        // along (8 twips, or a quarter of its chord): curves touching along a tangent (an
        // offset curve meeting a join's arc) have rounded ends and control points that can
        // tip their start directions by a degree either way, crossing a twip or so out
        // (inside the distance arranging merges meeting points into the vertex), and the
        // faces need the order beyond that.
        // Same direction: by curvature there.
        let key = |h: Half, d: f64| -> (f64, f64) {
            let s = self.seg(h);
            let o = s.from.f();
            let v = match s.ctrl {
                None => {
                    let t = s.to.f();
                    (t.0 - o.0, t.1 - o.1)
                }
                Some(_) => {
                    let (mut lo, mut hi) = (0.0, 1.0);
                    for _ in 0..50 {
                        let t = (lo + hi) / 2.0;
                        let q = s.eval(t);
                        if (q.0 - o.0).hypot(q.1 - o.1) < d {
                            lo = t;
                        } else {
                            hi = t;
                        }
                    }
                    let q = s.eval(hi);
                    (q.0 - o.0, q.1 - o.1)
                }
            };
            let mut a = v.1.atan2(v.0);
            if a >= std::f64::consts::PI {
                a = -std::f64::consts::PI;
            }
            (a, s.start_curvature())
        };
        for hs in out.values_mut() {
            let mut keyed: Vec<((f64, f64), Half)> = hs
                .iter()
                .map(|&h| {
                    let s = self.seg(h);
                    let chord = (s.to.f().0 - s.from.f().0).hypot(s.to.f().1 - s.from.f().1);
                    (
                        key(h, (chord / 4.0).min(8.0 * crate::seg::PER_TWIP as f64)),
                        h,
                    )
                })
                .collect();
            keyed.sort_by(|a, b| a.0.0.total_cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)));
            *hs = keyed.into_iter().map(|(_, h)| h).collect();
        }
        // Where each half sits: its vertex's list and its place there (indexed by half:
        // edge × 2, then 0 forward, 1 backward).
        let hid = |h: Half| h.edge * 2 + usize::from(!h.fwd);
        let lists: Vec<Vec<Half>> = out.into_values().collect();
        let n2 = self.edges.len() * 2;
        let mut vid = vec![usize::MAX; n2];
        let mut slot = vec![0usize; n2];
        for (li, hs) in lists.iter().enumerate() {
            for (i, &h) in hs.iter().enumerate() {
                vid[hid(h)] = li;
                slot[hid(h)] = i;
            }
        }
        // next(h): at h's end, the outgoing half just before h's twin in angle order (on
        // screen, the sharpest right turn), so the face stays on the right.
        let next = |h: Half| {
            let t = h.twin();
            let hs = &lists[vid[hid(t)]];
            hs[(slot[hid(t)] + hs.len() - 1) % hs.len()]
        };
        let comp = self.components();
        let mut seen = vec![false; n2];
        let mut cycles = Vec::new();
        let total = vid.iter().filter(|&&v| v != usize::MAX).count();
        let halves =
            (0..self.edges.len()).flat_map(|edge| [true, false].map(|fwd| Half { edge, fwd }));
        for start in halves {
            if vid[hid(start)] == usize::MAX || seen[hid(start)] {
                continue;
            }
            let mut c = Vec::new();
            let mut h = start;
            let mut area2 = 0.0;
            // A malformed map could loop without returning; a cycle can't be longer than
            // the number of halves.
            for _ in 0..=total {
                seen[hid(h)] = true;
                c.push(h);
                area2 += self.seg(h).area2();
                h = next(h);
                if h == start {
                    break;
                }
            }
            cycles.push(Cycle {
                component: comp[start.edge],
                halves: c,
                area2,
            });
        }
        Faces { cycles }
    }

    /// For each cycle, the face it bounds: the cycle itself if it is a face's outer boundary
    /// (positive), else the smallest positive cycle of another component that contains it
    /// (a hole's outline), else `None` (outside everything).
    pub fn face_of(&self, faces: &Faces) -> Vec<Option<usize>> {
        use crate::grid::Grid;
        // The positive cycles' boxes, in a grid: an outline's point is looked up among the
        // cycles whose boxes hold it, not all of them.
        let boxes: Vec<crate::grid::BBox> = faces
            .cycles
            .iter()
            .map(|c| {
                if c.area2 <= 0.0 {
                    return (1, 1, 0, 0); // never meets anything
                }
                c.halves
                    .iter()
                    .fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |b, &h| {
                        let q = self.seg(h).hull_box();
                        (b.0.min(q.0), b.1.min(q.1), b.2.max(q.2), b.3.max(q.3))
                    })
            })
            .collect();
        let positive: Vec<usize> = (0..boxes.len())
            .filter(|&i| faces.cycles[i].area2 > 0.0)
            .collect();
        let pboxes: Vec<crate::grid::BBox> = positive.iter().map(|&i| boxes[i]).collect();
        let mut grid = Grid::new(&pboxes);
        let mut near = Vec::new();
        faces
            .cycles
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if c.area2 > 0.0 {
                    return Some(i);
                }
                let p = self.seg(c.halves[0]).from;
                grid.query((p.x, p.y, p.x, p.y), &mut near);
                near.iter()
                    .map(|&k| positive[k])
                    .filter(|&j| {
                        let (b, d) = (boxes[j], &faces.cycles[j]);
                        p.x >= b.0
                            && p.x <= b.2
                            && p.y >= b.1
                            && p.y <= b.3
                            && d.component != c.component
                            && self.encloses(d, p.f())
                    })
                    .min_by(|&a, &b| {
                        faces.cycles[a]
                            .area2
                            .partial_cmp(&faces.cycles[b].area2)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then(a.cmp(&b))
                    })
            })
            .collect()
    }

    /// The face (outer cycle index) containing `p`, if any.
    pub fn face_at(&self, faces: &Faces, p: (f64, f64)) -> Option<usize> {
        faces
            .cycles
            .iter()
            .enumerate()
            .filter(|(_, c)| c.area2 > 0.0 && self.encloses(c, p))
            .min_by(|a, b| {
                a.1.area2
                    .partial_cmp(&b.1.area2)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
    }

    /// The connected component of each edge (edges sharing an end point connect).
    pub fn components(&self) -> Vec<usize> {
        let n = self.edges.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        let mut at: HashMap<Pt, usize> = HashMap::new();
        for (i, e) in self.edges.iter().enumerate() {
            for v in [e.seg.from, e.seg.to] {
                if let Some(&j) = at.get(&v) {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    parent[a] = b;
                } else {
                    at.insert(v, i);
                }
            }
        }
        (0..n).map(|i| find(&mut parent, i)).collect()
    }

    /// Whether `p` is inside the cycle (even-odd, curves exact): a ray to +x crosses it an
    /// odd number of times.
    pub fn encloses(&self, c: &Cycle, p: (f64, f64)) -> bool {
        odd(c.halves.iter().map(|&h| self.seg(h)), p)
    }

    /// The cycle's outline as a polygon (curves flattened).
    pub fn polygon(&self, c: &Cycle) -> Vec<(f64, f64)> {
        let mut pts = Vec::with_capacity(c.halves.len() * 2);
        for &h in &c.halves {
            self.seg(h).flatten(8, &mut pts);
        }
        pts
    }

    /// Checks the planar-map rules: the edges around each face agree on its fill, and each
    /// component's outline agrees with the face it sits in.
    pub fn check(&self) -> Vec<Problem> {
        let mut problems: Vec<Problem> = self
            .crossings()
            .into_iter()
            .map(|(a, b)| Problem::Crossing { a, b })
            .collect();
        if !problems.is_empty() {
            // Faces of a non-planar map mean nothing.
            return problems;
        }
        let faces = self.faces();
        for (i, c) in faces.cycles.iter().enumerate() {
            let mut fills: Vec<u32> = c.halves.iter().map(|&h| self.right_fill(h)).collect();
            fills.sort_unstable();
            fills.dedup();
            if fills.len() > 1 {
                problems.push(Problem::FaceFills { cycle: i, fills });
            }
        }
        // Each outline (negative cycle) lies in the smallest face of another component that
        // contains it, or outside everything (no fill).
        for (i, c) in faces.cycles.iter().enumerate() {
            if c.area2 >= 0.0 {
                continue;
            }
            let p = self.seg(c.halves[0]).from.f();
            let around = faces
                .cycles
                .iter()
                .filter(|d| d.area2 > 0.0 && d.component != c.component && self.encloses(d, p))
                .min_by(|a, b| {
                    a.area2
                        .partial_cmp(&b.area2)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map_or(0, |d| self.right_fill(d.halves[0]));
            let outline = self.right_fill(c.halves[0]);
            if outline != around {
                problems.push(Problem::HoleFill {
                    cycle: i,
                    outline,
                    around,
                });
            }
        }
        problems
    }
}

impl Map {
    /// Pairs of edges that meet anywhere but at (or within three twips of) shared end points.
    /// Legacy 5.5's own shapes have sub-twip overshoots where curves meet at cusps.
    pub fn crossings(&self) -> Vec<(usize, usize)> {
        let boxes: Vec<(i64, i64, i64, i64)> =
            self.edges.iter().map(|e| e.seg.hull_box()).collect();
        let mut order: Vec<usize> = (0..self.edges.len())
            .filter(|&i| !self.edges[i].seg.is_degenerate())
            .collect();
        order.sort_by_key(|&i| boxes[i].0);
        let mut out = Vec::new();
        // Sweep in x: compare each edge with the ones whose boxes start before it ends.
        for (k, &i) in order.iter().enumerate() {
            for &j in &order[k + 1..] {
                if boxes[j].0 > boxes[i].2 {
                    break;
                }
                if boxes[j].1 > boxes[i].3 || boxes[i].1 > boxes[j].3 {
                    continue;
                }
                if crosses(&self.edges[i].seg, &self.edges[j].seg) {
                    out.push((i.min(j), i.max(j)));
                }
            }
        }
        out
    }
}

/// Whether a ray from `p` to +x crosses `segs` an odd number of times (curves exact): for a
/// closed outline, whether `p` is inside it (even-odd).
pub fn odd(segs: impl Iterator<Item = Seg>, p: (f64, f64)) -> bool {
    let mut odd = false;
    for s in segs {
        let (a, b) = (s.from.f(), s.to.f());
        // All of it above the ray or below: it doesn't meet it.
        let above = a.1 > p.1;
        if above == (b.1 > p.1) && s.ctrl.is_none_or(|c| above == (c.f().1 > p.1)) {
            continue;
        }
        // Monotone pieces in y: a curve splits at its y extreme.
        let mut cuts = vec![0.0, 1.0];
        if let Some(cp) = s.ctrl {
            let den = a.1 - 2.0 * cp.f().1 + b.1;
            if den != 0.0 {
                let t = (a.1 - cp.f().1) / den;
                if t > 0.0 && t < 1.0 {
                    cuts.insert(1, t);
                }
            }
        }
        for w in cuts.windows(2) {
            let (t0, t1) = (w[0], w[1]);
            let (y0, y1) = (s.eval(t0).1, s.eval(t1).1);
            if (y0 > p.1) == (y1 > p.1) {
                continue;
            }
            // Bisect for the crossing on the monotone piece.
            let (mut lo, mut hi) = (t0, t1);
            for _ in 0..60 {
                let m = (lo + hi) / 2.0;
                if (s.eval(m).1 > p.1) == (y0 > p.1) {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            if s.eval((lo + hi) / 2.0).0 > p.0 {
                odd = !odd;
            }
        }
    }
    odd
}

/// Whether two segments cross other than at a shared end (meetings within three twips of
/// an end of both count as that end: drawing merges points closer than that).
pub(crate) fn crosses(a: &Seg, b: &Seg) -> bool {
    const NEAR: f64 = 3.0 * crate::seg::PER_TWIP as f64;
    let near_end = |s: &Seg, p: (f64, f64)| {
        let d = |q: (f64, f64)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt();
        d(s.from.f()) <= NEAR || d(s.to.f()) <= NEAR
    };
    crate::isect::intersect(a, b).iter().any(|h| {
        let p = a.eval(h.ta);
        !(near_end(a, p) && near_end(b, p))
    })
}

/// Even-odd point-in-polygon.
pub fn inside(poly: &[(f64, f64)], p: (f64, f64)) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1);
            if p.0 < x {
                c = !c;
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: i64, y: i64, s: i64, fill: u32) -> Vec<Edge> {
        let p = [
            Pt::new(x, y),
            Pt::new(x + s, y),
            Pt::new(x + s, y + s),
            Pt::new(x, y + s),
        ];
        (0..4)
            .map(|i| Edge {
                seg: Seg::line(p[i], p[(i + 1) % 4]),
                fill0: 0,
                fill1: fill,
                stroke: 0,
            })
            .collect()
    }

    #[test]
    fn a_filled_square_has_one_face_and_one_outline() {
        let m = Map {
            edges: square(0, 0, 100, 1),
        };
        let f = m.faces();
        assert_eq!(f.cycles.len(), 2);
        let pos: Vec<_> = f.cycles.iter().filter(|c| c.area2 > 0.0).collect();
        assert_eq!(pos.len(), 1);
        assert_eq!(m.right_fill(pos[0].halves[0]), 1);
        assert!(m.check().is_empty());
    }

    #[test]
    fn a_hole_must_match_the_face_around_it() {
        // A square of fill 1 with a square hole of fill 2 inside: the inner square's outer
        // side must be fill 1.
        let mut edges = square(0, 0, 100, 1);
        let mut inner = square(25, 25, 50, 2);
        for e in &mut inner {
            e.fill0 = 1;
        }
        edges.extend(inner.iter().copied());
        let m = Map { edges };
        assert!(m.check().is_empty(), "{:?}", m.check());
        // With the inner square's outside left empty, the map is wrong.
        let mut edges = square(0, 0, 100, 1);
        edges.extend(square(25, 25, 50, 2));
        let m = Map { edges };
        assert!(matches!(m.check()[..], [Problem::HoleFill { .. }]));
    }

    #[test]
    fn a_face_with_disagreeing_edges_is_reported() {
        let mut edges = square(0, 0, 100, 1);
        edges[2].fill1 = 3;
        let m = Map { edges };
        assert!(matches!(m.check()[..], [Problem::FaceFills { .. }]));
    }
}
