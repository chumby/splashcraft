//! Shape armatures (bones drawn inside a shape): how legacy 5.5 bends the shape at each frame of
//! the armature's span.
//!
//! The shape lives in an `ik container` symbol (`lsd_<n>`) placed on the armature's layer;
//! the armature's `<IKTree>` holds:
//! - `<IKContour>`: the outline as cubics, `<dataPoints>` of `integerPoint`s (units of 256
//!   twips, through the contour's `<matrix>`): an anchor every third point, the cubic's
//!   control points between (anchor, control, control, anchor, …). Edges are split where
//!   they cross a joint between two bones.
//! - `connectionIndices`: the anchor count, then for each anchor its index and one block of
//!   five numbers per bone it follows (the bone's number, then slot numbers counting on in
//!   fours), closed by −1. Bone `b` is the one ending at the `b + 1`-th `ChildNode`.
//!   Each slot is four numbers of `connectionData`, the last the anchor's weight for the
//!   bone ([`connections`]).
//! - Each `ChildNode`'s `<worldMatrix>`: its joint's frame (position and angle) when the
//!   contour was saved.
//!
//! At a frame, each data point (an anchor and the controls either side of it) moves with
//! the bones its anchor follows: rigidly from the bone's frame at the first pose to its
//! frame there, the moves of several bones averaged by their weights; the saved outline (bent to the saved
//! frames, as the last edit left it) is first taken back to the first pose. Each cubic is then saved as one quadratic, its control
//! point where its end tangents cross (a zero-length handle: the other handle's line), a
//! line when those points fall in a line once rounded to twips. The `lsd` symbol gets one
//! keyframe per frame of the span holding that outline (checked against `ik4.fla`'s 20
//! frames).

use crate::{Command, Error};
use ide_model::{Document, Frame, Item, List, PageElement, TimelineRef};
use ide_xfl::xml::Element;

/// A shape armature's outline as saved: its data points (the timeline's pixels) and the
/// bones each anchor follows.
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub points: Vec<(f64, f64)>,
    pub bones: Vec<Vec<usize>>,
    /// Each anchor's weight for each of its bones.
    pub weights: Vec<Vec<f64>>,
}

/// One `integerPoint` / `location` coordinate: twips (24.8 fixed point, spelled as edge
/// coordinates are, in units of 256 twips).
pub fn coord(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let (int, frac) = h.split_once('.').unwrap_or((h, ""));
        let mut v = u32::from_str_radix(int, 16).ok()?;
        if int.len() == 6 && v & 0x80_0000 != 0 {
            v |= 0xFF00_0000;
        }
        let f2 = frac.get(..frac.len().min(2)).unwrap_or("");
        let mut f = if f2.is_empty() {
            0
        } else {
            u32::from_str_radix(f2, 16).ok()?
        };
        if f2.len() == 1 {
            f <<= 4;
        }
        Some(f64::from(((v << 8) | f) as i32))
    } else {
        s.parse::<f64>().ok().map(|v| (v * 256.0).round())
    }
}

fn matrix(e: Option<&Element>) -> [f64; 6] {
    e.map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| {
        let g = |k: &str, d: f64| m.attr(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        [
            g("a", 1.0),
            g("b", 0.0),
            g("c", 0.0),
            g("d", 1.0),
            g("tx", 0.0),
            g("ty", 0.0),
        ]
    })
}

/// The armature's saved outline, `None` for an armature of instances.
pub fn contour(tree: &Element) -> Option<Contour> {
    let c = tree.child("IKContour")?;
    let m = matrix(c.child("matrix").and_then(|m| m.child("Matrix")));
    let points = c
        .child("dataPoints")?
        .children_named("DataPoint")
        .filter_map(|p| {
            let (x, y) = p.attr("integerPoint")?.split_once(',')?;
            let (x, y) = (coord(x)? / 20.0, coord(y)? / 20.0);
            Some((m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]))
        })
        .collect::<Vec<_>>();
    let ci: Vec<i64> = tree
        .attr("connectionIndices")?
        .split(',')
        .filter_map(|v| v.trim().parse::<f64>().ok().map(|v| v as i64))
        .collect();
    let cd: Vec<f64> = tree
        .attr("connectionData")
        .unwrap_or("")
        .split(',')
        .filter_map(|v| v.trim().parse::<f64>().ok())
        .collect();
    let n = usize::try_from(*ci.first()?).ok()?;
    let mut bones = Vec::with_capacity(n);
    let mut weights = Vec::with_capacity(n);
    let mut k = 1;
    for _ in 0..n {
        k += 1; // the anchor's index
        let (mut b, mut w) = (Vec::new(), Vec::new());
        while *ci.get(k)? != -1 {
            b.push(usize::try_from(ci[k]).ok()?);
            let slot = usize::try_from(*ci.get(k + 1)?).ok()?;
            w.push(cd.get(slot + 3).copied().unwrap_or(1.0));
            k += 5;
        }
        k += 1;
        bones.push(b);
        weights.push(w);
    }
    Some(Contour {
        points,
        bones,
        weights,
    })
}

/// Each `ChildNode`'s saved joint frame (`<worldMatrix>`), in the tree's order.
fn saved_frames(tree: &Element) -> Vec<[f64; 6]> {
    let mut out = Vec::new();
    tree.walk(&mut |e| {
        if e.name == "ChildNode" {
            out.push(matrix(
                e.child("worldMatrix").and_then(|w| w.child("Matrix")),
            ));
        }
    });
    out
}

type Affine = [f64; 6];

/// A joint frame (twips, radians) as an affine map to the timeline's pixels.
fn affine(((jx, jy), a): ((f64, f64), f64)) -> Affine {
    let (s, c) = a.sin_cos();
    [c, s, -s, c, jx / 20.0, jy / 20.0]
}

fn compose(m: &Affine, n: &Affine) -> Affine {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

fn invert(m: &Affine) -> Option<Affine> {
    let det = m[0] * m[3] - m[1] * m[2];
    (det.abs() > 1e-12).then(|| {
        [
            m[3] / det,
            -m[1] / det,
            -m[2] / det,
            m[0] / det,
            (m[2] * m[5] - m[3] * m[4]) / det,
            (m[1] * m[4] - m[0] * m[5]) / det,
        ]
    })
}

fn apply(m: &Affine, p: (f64, f64)) -> (f64, f64) {
    (
        m[0] * p.0 + m[2] * p.1 + m[4],
        m[1] * p.0 + m[3] * p.1 + m[5],
    )
}

/// The outline bent to joint frames `at` (each `ChildNode`'s joint in twips and angle, in
/// the tree's order), `rest` being the frames it is unbent at (the first pose's): the data
/// points, the timeline's pixels. A point following several bones moves by the weighted average of
/// their moves from `rest`, an affine map; the saved outline (bent to the saved frames) is
/// first taken back to `rest` through the inverse of its own map. Checked against `ik4`
/// within a twip.
pub fn bend(
    tree: &Element,
    rest: &[((f64, f64), f64)],
    at: &[((f64, f64), f64)],
) -> Option<Vec<(f64, f64)>> {
    let c = contour(tree)?;
    let saved = saved_frames(tree);
    let n = c.bones.len();
    // Bone b ends at the (b + 1)-th `ChildNode` (index b); its head joint is that node's
    // parent. The bone's frame: at its head, along it (as its head joint's frame along a
    // chain; a branch's bone swings alone about the head).
    let heads: Vec<usize> = crate::ik::pose_nodes(tree)
        .iter()
        .skip(1)
        .map(|x| x.1.unwrap_or(0))
        .collect();
    let head = |b: usize| heads.get(b.checked_sub(1)?).copied();
    let along = |at: &[((f64, f64), f64)], b: usize| -> Option<((f64, f64), f64)> {
        let (h, t) = (at.get(head(b)?)?.0, at.get(b)?.0);
        Some((h, (t.1 - h.1).atan2(t.0 - h.0)))
    };
    let saved_along = |b: usize| -> Option<Affine> {
        let (h, t) = (saved.get(head(b)?)?, saved.get(b)?);
        let (sn, c) = (t[5] - h[5]).atan2(t[4] - h[4]).sin_cos();
        Some([c, sn, -sn, c, h[4], h[5]])
    };
    // The average of the bones' moves from `rest` to `to` (bone b's frame in `to(b)`).
    let blend = |bones: &[usize],
                 weights: &[f64],
                 to: &dyn Fn(usize) -> Option<Affine>|
     -> Option<Affine> {
        let mut sum = [0.0; 6];
        let mut total = 0.0;
        for (i, &b) in bones.iter().enumerate() {
            let w = weights.get(i).copied().unwrap_or(1.0);
            let r = invert(&affine(along(rest, b)?))?;
            let m = compose(&to(b)?, &r);
            for (s, v) in sum.iter_mut().zip(m) {
                *s += w * v;
            }
            total += w;
        }
        (total > 0.0).then(|| sum.map(|v| v / total))
    };
    c.points
        .iter()
        .enumerate()
        .map(|(j, &p)| {
            let anchor = ((j + 1) / 3).min(n.saturating_sub(1));
            let bones = c.bones.get(anchor)?;
            if bones.is_empty() {
                return Some(p);
            }
            let w = c.weights.get(anchor).map_or(&[][..], Vec::as_slice);
            let now = blend(bones, w, &saved_along)?;
            let to = blend(bones, w, &|b| along(at, b).map(affine))?;
            Some(apply(&to, apply(&invert(&now)?, p)))
        })
        .collect()
}

/// A shape armature's saved outline brought to its new first pose (`at`, the joint frames): the
/// outline of `from` (the tree as it was, its first pose `rest`) bent there, and each `ChildNode`'s
/// `<worldMatrix>` its new frame, as legacy 5.5 saves a pose drag. Without it the outline would be
/// unbent from frames it isn't bent to, and points following several bones would jump.
pub(crate) fn resave_outline(
    tree: &mut Element,
    from: &Element,
    rest: &[((f64, f64), f64)],
    at: &[((f64, f64), f64)],
) {
    let Some(points) = bend(from, rest, at) else {
        return;
    };
    let Some(c) = tree.child("IKContour") else {
        return;
    };
    let m = matrix(c.child("matrix").and_then(|m| m.child("Matrix")));
    let center = (m[4] * 20.0, m[5] * 20.0);
    let twips: Vec<P> = points.iter().map(|p| (p.0 * 20.0, p.1 * 20.0)).collect();
    let fresh = data_points(&twips, center);
    if let Some(c) = crate::ik::child_mut(tree, "IKContour")
        && let Some(d) = c.children.iter_mut().find_map(|n| match n {
            ide_xfl::xml::Node::Element(e) if e.name == "dataPoints" => Some(e),
            _ => None,
        })
    {
        *d = fresh;
    }
    let mut k = 0;
    fn walk(e: &mut Element, at: &[((f64, f64), f64)], k: &mut usize) {
        for n in e.children.iter_mut() {
            let ide_xfl::xml::Node::Element(c) = n else {
                continue;
            };
            if c.name == "ChildNode" {
                if let Some(&(p, a)) = at.get(*k)
                    && let Some(w) = c.children.iter_mut().find_map(|n| match n {
                        ide_xfl::xml::Node::Element(e) if e.name == "worldMatrix" => Some(e),
                        _ => None,
                    })
                {
                    *w = world_matrix(p, a);
                }
                *k += 1;
            }
            walk(c, at, k);
        }
    }
    walk(tree, at, &mut k);
}

/// The outline's data points (twips, in the symbol's space) as an `edges` path: each cubic one
/// quadratic (or a line), as legacy 5.5 saves a bent shape.
pub fn outline_edges(points: &[(f64, f64)]) -> String {
    let r = |p: (f64, f64)| (p.0.round() as i64, p.1.round() as i64);
    let mut out = String::new();
    let mut at: Option<(i64, i64)> = None;
    for c in points.windows(4).step_by(3) {
        quad_edges([c[0], c[1], c[2], c[3]], 2, &r, &mut at, &mut out);
    }
    out
}

/// One cubic as one quadratic (or a line) in `out`. When its end tangents cross far outside its own
/// control points (a nearly straight bent cubic: the crossing runs off), it is split in two
/// instead, up to `depth` times (legacy 5.5's outline has no such spike).
fn quad_edges(
    c: [(f64, f64); 4],
    depth: u32,
    r: &dyn Fn((f64, f64)) -> (i64, i64),
    at: &mut Option<(i64, i64)>,
    out: &mut String,
) {
    let [p0, p1, p2, p3] = c;
    let (f, t) = (r(p0), r(p3));
    if f == t {
        return;
    }
    // The end tangents, a zero-length handle taking the line to the other handle.
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) < 1e-6;
    let d0 = if near(p1, p0) {
        (p2.0 - p0.0, p2.1 - p0.1)
    } else {
        (p1.0 - p0.0, p1.1 - p0.1)
    };
    let d1 = if near(p3, p2) {
        (p3.0 - p1.0, p3.1 - p1.1)
    } else {
        (p3.0 - p2.0, p3.1 - p2.1)
    };
    let den = d0.0 * d1.1 - d0.1 * d1.0;
    let ctrl_f = (den.abs() > 1e-9).then(|| {
        let u = ((p3.0 - p0.0) * d1.1 - (p3.1 - p0.1) * d1.0) / den;
        (p0.0 + d0.0 * u, p0.1 + d0.1 * u)
    });
    // How far a point lies off the chord.
    let (cx, cy) = (p3.0 - p0.0, p3.1 - p0.1);
    let chord = cx.hypot(cy).max(1e-9);
    let off = |q: (f64, f64)| ((q.0 - p0.0) * cy - (q.1 - p0.1) * cx).abs() / chord;
    let runs_off = ctrl_f.is_some_and(|q| off(q) > 2.0 * off(p1).max(off(p2)) + 20.0);
    if runs_off && depth > 0 {
        let (a, b) = split_cubic(c, 0.5);
        quad_edges(a, depth - 1, r, at, out);
        quad_edges(b, depth - 1, r, at, out);
        return;
    }
    let ctrl = ctrl_f.filter(|_| !runs_off).map(r);
    if *at != Some(f) {
        out.push_str(&format!("!{} {}", f.0, f.1));
    }
    let straight = ctrl.is_none_or(|q| {
        let (a, b) = ((q.0 - f.0, q.1 - f.1), (t.0 - f.0, t.1 - f.1));
        i128::from(a.0) * i128::from(b.1) == i128::from(a.1) * i128::from(b.0) || q == f || q == t
    });
    match ctrl {
        Some(q) if !straight => out.push_str(&format!("[{} {} {} {}", q.0, q.1, t.0, t.1)),
        _ => out.push_str(&format!("|{} {}", t.0, t.1)),
    }
    *at = Some(t);
}

/// The `ik container` symbol's frames for armature frame `f` (a shape armature): one
/// keyframe per frame of its span, each holding the outline bent there with the fill and
/// stroke of the symbol's first frame. `None` for an armature of instances.
pub fn shape_frames(doc: &Document, f: &Frame) -> Option<(String, Vec<Frame>)> {
    let tree = crate::ik::tree(f)?;
    contour(tree)?;
    // The symbol and where its instance is.
    let (name, place) = f.elements.as_ref()?.iter().find_map(|e| match e {
        PageElement::SymbolInstance(s) => {
            let name = s.library_item_name.clone()?;
            let sym = doc
                .symbols
                .values()
                .find(|x| x.item.name.as_deref() == Some(&name))?;
            (sym.item.symbol_type.as_deref() == Some("ik container")).then(|| {
                let m = s.matrix.as_ref().and_then(|w| w.get()).map_or(
                    [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                    ide_model::geom::Matrix::values,
                );
                (name, m)
            })
        }
        _ => None,
    })?;
    let tl = doc.timeline(&TimelineRef::Symbol(name.clone()))?;
    let first = tl
        .layers
        .as_ref()?
        .iter()
        .next()?
        .frames
        .as_ref()?
        .iter()
        .next()?;
    let det = place[0] * place[3] - place[1] * place[2];
    if det.abs() < 1e-12 {
        return None;
    }
    // The timeline's pixels to the symbol's twips.
    let local = |p: (f64, f64)| {
        let (dx, dy) = (p.0 - place[4], p.1 - place[5]);
        (
            (place[3] * dx - place[2] * dy) / det * 20.0,
            (place[0] * dy - place[1] * dx) / det * 20.0,
        )
    };
    let rest = crate::ik::joint_frames(f, 0);
    let mut out = Vec::new();
    for k in 0..f.duration() {
        let at = crate::ik::joint_frames(f, k);
        let pts: Vec<(f64, f64)> = bend(tree, &rest, &at)?.into_iter().map(local).collect();
        let edges = outline_edges(&pts);
        let mut fr = first.clone();
        fr.index = Some(k);
        fr.duration = None;
        fr.key_mode = Some(9728);
        if let Some(els) = fr.elements.as_mut() {
            for it in els.items.iter_mut() {
                if let Item::Typed(PageElement::Shape(sh)) = it {
                    let fill = sh
                        .edges
                        .as_ref()
                        .and_then(|l| l.iter().find(|e| e.edges.is_some()))
                        .cloned()
                        .unwrap_or_default();
                    // The outline turns counter-clockwise: its fill on the left, as legacy 5.5
                    // writes the bent frames (`ik4`).
                    let mut e = fill;
                    e.fill_style0 = e.fill_style0.or(e.fill_style1);
                    e.fill_style1 = None;
                    e.edges = Some(edges.clone());
                    e.cubics = None;
                    let mut list = sh.edges.clone().unwrap_or_else(|| List::new("edges"));
                    list.items.retain(
                        |i| !matches!(i, Item::Typed(x) if x.edges.is_some() || x.cubics.is_some()),
                    );
                    list.items.insert(0, Item::Typed(e));
                    sh.edges = Some(list);
                }
            }
        }
        out.push(fr);
    }
    Some((name, out))
}

/// [`shape_frames`] as a command putting them in the symbol (`None` when `f` isn't a shape
/// armature).
pub fn shape_command(doc: &Document, f: &Frame) -> Option<Result<Command, Error>> {
    let (name, frames) = shape_frames(doc, f)?;
    let tl = TimelineRef::Symbol(name);
    let Some(mut layers) = doc.timeline(&tl).and_then(|t| t.layers.clone()) else {
        return Some(Err(Error::NoTimeline));
    };
    let Some(l) = layers.iter_mut().next() else {
        return Some(Err(Error::NoElement));
    };
    let mut list = l.frames.clone().unwrap_or_else(|| List::new("frames"));
    list.items = frames.into_iter().map(Item::Typed).collect();
    l.frames = Some(list);
    Some(Ok(Command::SetLayers {
        timeline: tl,
        layers: Some(layers),
    }))
}

// --------------------------------------------------------------------------------------- The Bone
// tool on a shape.

/// A point, twips unless said otherwise.
type P = (f64, f64);

/// How far a point at `p` is from the bone `h` → `t` (all pixels): its position along the
/// bone (0 at the head, 1 at the tail), its signed distance from the bone's line (positive
/// on the right of the bone's direction, the y-down way), and its distance from the bone
/// (from the nearer end when it lies beyond one), as `connectionData` holds them.
fn bone_reach(p: P, h: P, t: P) -> (f64, f64, f64) {
    let (vx, vy) = (t.0 - h.0, t.1 - h.1);
    let l2 = vx * vx + vy * vy;
    let (dx, dy) = (p.0 - h.0, p.1 - h.1);
    if l2 < 1e-12 {
        return (0.0, 0.0, dx.hypot(dy));
    }
    let l = l2.sqrt();
    let along = (dx * vx + dy * vy) / l2;
    let perp = (vx * dy - vy * dx) / l;
    let dist = if along < 0.0 {
        dx.hypot(dy)
    } else if along > 1.0 {
        (p.0 - t.0).hypot(p.1 - t.1)
    } else {
        perp.abs()
    };
    (along, perp, dist)
}

/// The tree's `connectionIndices` and `connectionData` for the outline `points` (data points,
/// twips; anchors every third, the last one the first again) and `bones` (head, tail, twips; bone
/// `b` is `bones[b - 1]`), as legacy 5.5 binds a shape when bones are drawn in it:
/// - A new anchor follows its nearest bone, and every other bone within 2.5% of that
///   distance, nearest first (the lower number first on a tie): legacy 5.5 took bones 2.2%
///   (`r1`) and 2.3% farther, left them 2.8% and 3.5% farther.
///   An anchor that was there before a bone is added goes by [`with_new_bone`].
/// - Its weight for a bone at distance `d`, `n` bones at distances summing to `S`:
///   `(S − d) / ((n − 1) S)` (1 for one bone).
/// - Per bone the anchor, its incoming control point and its outgoing one, each as
///   (position along the bone, signed distance from its line, distance from it, weight),
///   pixels.
/// - `connectionIndices`: the anchor count, then per anchor its index and per bone
///   `bone, slot, 1, slot + 4, slot + 8` (`slot` counting the numbers of
///   `connectionData` so far), closed by −1.
pub(crate) fn connections(points: &[P], bones: &[(P, P)]) -> (String, String) {
    encode(points, bones, &auto_bones(points, bones))
}

/// The anchor `k` of data points `points` (twips) and its incoming and outgoing control
/// points (the first and last anchors are the same point).
fn anchor_and_controls(points: &[P], k: usize) -> [P; 3] {
    let len = points.len();
    let a = 3 * k;
    let anchor = points[a.min(len - 1)];
    let before = if a == 0 || a + 1 >= len {
        points[len.saturating_sub(2)]
    } else {
        points[a - 1]
    };
    let after = if a + 1 >= len {
        points[1.min(len - 1)]
    } else {
        points[a + 1]
    };
    [anchor, before, after]
}

/// The bones each anchor of `points` follows when bound afresh (see [`connections`]).
pub(crate) fn auto_bones(points: &[P], bones: &[(P, P)]) -> Vec<Vec<usize>> {
    let px = |p: P| (p.0 / 20.0, p.1 / 20.0);
    let n = points.len().saturating_sub(1) / 3 + 1;
    (0..n)
        .map(|k| {
            let anchor = px(anchor_and_controls(points, k)[0]);
            let mut near: Vec<(f64, usize)> = bones
                .iter()
                .enumerate()
                .map(|(i, &(h, t))| (bone_reach(anchor, px(h), px(t)).2, i + 1))
                .collect();
            near.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            let min = near.first().map_or(0.0, |x| x.0);
            near.retain(|x| x.0 <= min * 1.025 + 1e-9);
            near.into_iter().map(|x| x.1).collect()
        })
        .collect()
}

/// `connectionIndices` and `connectionData` for anchors following `lists` (bone numbers, in order;
/// an empty list follows none, as legacy 5.5 writes an unbound point: `k,-1`), weighted by distance
/// (see [`connections`]).
pub(crate) fn encode(points: &[P], bones: &[(P, P)], lists: &[Vec<usize>]) -> (String, String) {
    let px = |p: P| (p.0 / 20.0, p.1 / 20.0);
    let n = points.len().saturating_sub(1) / 3 + 1;
    let mut ci: Vec<f64> = vec![n as f64];
    let mut cd: Vec<f64> = Vec::new();
    for k in 0..n {
        let pts = anchor_and_controls(points, k).map(px);
        let list: Vec<usize> = lists
            .get(k)
            .map(|l| {
                l.iter()
                    .copied()
                    .filter(|b| (1..=bones.len()).contains(b))
                    .collect()
            })
            .unwrap_or_default();
        let dist = |b: usize| {
            let (h, t) = bones[b - 1];
            bone_reach(pts[0], px(h), px(t)).2
        };
        let sum: f64 = list.iter().map(|&b| dist(b)).sum();
        ci.push(k as f64);
        for &b in &list {
            let w = if list.len() < 2 || sum <= 0.0 {
                1.0 / list.len() as f64
            } else {
                (sum - dist(b)) / ((list.len() - 1) as f64 * sum)
            };
            let (h, t) = bones[b - 1];
            let slot = cd.len() as f64;
            ci.extend([b as f64, slot, 1.0, slot + 4.0, slot + 8.0]);
            for p in pts {
                let (along, perp, dist) = bone_reach(p, px(h), px(t));
                cd.extend([along, perp, dist, w]);
            }
        }
        ci.push(-1.0);
    }
    let join = |v: &[f64]| {
        v.iter()
            .map(|x| format!("{x:.6}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    (join(&ci), join(&cd))
}

/// The outline `segs` (a closed run, in 1/256 twips) as data points in twips: each segment one
/// cubic (a line's control points on its ends, a quadratic's raised to a cubic), the control points
/// on whole twips, turning counter-clockwise on the screen (legacy 5.5's `orientation="counter
/// clockwise"`), the last point the first again.
fn cubic_points(segs: &[ide_geom::Seg]) -> Vec<P> {
    let k = ide_geom::seg::PER_TWIP as f64;
    let tw = |p: ide_geom::Pt| ((p.x as f64 / k).round(), (p.y as f64 / k).round());
    let mut cubics: Vec<[P; 4]> = segs
        .iter()
        .map(|s| {
            let (a, b) = (tw(s.from), tw(s.to));
            match s.ctrl {
                None => [a, a, b, b],
                Some(c) => {
                    let c = (c.x as f64 / k, c.y as f64 / k);
                    let r = |p: P| (p.0.round(), p.1.round());
                    [
                        a,
                        r((a.0 + 2.0 * (c.0 - a.0) / 3.0, a.1 + 2.0 * (c.1 - a.1) / 3.0)),
                        r((b.0 + 2.0 * (c.0 - b.0) / 3.0, b.1 + 2.0 * (c.1 - b.1) / 3.0)),
                        b,
                    ]
                }
            }
        })
        .collect();
    // Twice the signed area, y down: negative turns counter-clockwise on the screen.
    let area: f64 = cubics
        .iter()
        .map(|c| c[0].0 * c[3].1 - c[3].0 * c[0].1)
        .sum();
    if area > 0.0 {
        cubics.reverse();
        for c in &mut cubics {
            c.reverse();
        }
    }
    let mut out = Vec::with_capacity(cubics.len() * 3 + 1);
    for c in &cubics {
        out.extend_from_slice(&c[..3]);
    }
    if let Some(c) = cubics.first() {
        out.push(c[0]);
    }
    out
}

/// The cubic `c` split at `t` (de Casteljau), the new points on whole twips.
fn split_cubic(c: [P; 4], t: f64) -> ([P; 4], [P; 4]) {
    let l = |a: P, b: P| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let r = |p: P| (p.0.round(), p.1.round());
    let (p01, p12, p23) = (l(c[0], c[1]), l(c[1], c[2]), l(c[2], c[3]));
    let (p012, p123) = (l(p01, p12), l(p12, p23));
    let m = r(l(p012, p123));
    ([c[0], r(p01), r(p012), m], [m, r(p123), r(p23), c[3]])
}

/// The outline's data points with every cubic split where it crosses the line through `j` along
/// `dir` (twips), crossings at a cubic's start included (legacy 5.5 then repeats the anchor: a
/// later bone from the same joint splits on the same line again); and per anchor of the result, the
/// anchor it was before (`None` for one the split made).
fn split_at_line(points: &[P], j: P, dir: P) -> (Vec<P>, Vec<Option<usize>>) {
    let side = |p: P| dir.0 * (p.1 - j.1) - dir.1 * (p.0 - j.0);
    let eval = |c: &[P; 4], t: f64| {
        let u = 1.0 - t;
        let (a, b, cc, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        (
            a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0,
            a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1,
        )
    };
    let mut out: Vec<P> = Vec::with_capacity(points.len() + 12);
    let mut was: Vec<Option<usize>> = Vec::new();
    for (ci, w) in points.windows(4).step_by(3).enumerate() {
        let c = [w[0], w[1], w[2], w[3]];
        // Where the cubic crosses the line, in [0, 1).
        const N: usize = 64;
        let mut ts: Vec<f64> = Vec::new();
        let f = |t: f64| side(eval(&c, t));
        if f(0.0).abs() < 1e-6 {
            ts.push(0.0);
        }
        for i in 0..N {
            let (mut lo, mut hi) = (i as f64 / N as f64, (i + 1) as f64 / N as f64);
            let (flo, fhi) = (f(lo), f(hi));
            // On a sample point: a crossing there when the sides differ around it (a
            // straight edge cut at its middle by a level pair of bones).
            if fhi.abs() < 1e-6 {
                let next = f(((i + 2) as f64 / N as f64).min(1.0));
                if i + 1 < N
                    && flo.abs() >= 1e-6
                    && next.abs() >= 1e-6
                    && (flo > 0.0) != (next > 0.0)
                {
                    ts.push(hi);
                }
                continue;
            }
            if flo.abs() < 1e-6 || (flo > 0.0) == (fhi > 0.0) {
                continue;
            }
            for _ in 0..60 {
                let m = (lo + hi) / 2.0;
                if (f(m) > 0.0) == (flo > 0.0) {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            ts.push((lo + hi) / 2.0);
        }
        // Split at each crossing in turn (the rest re-parameterised).
        let mut rest = c;
        let mut done = 0.0;
        was.push(Some(ci));
        for t in ts {
            let local = if done >= 1.0 {
                0.0
            } else {
                (t - done) / (1.0 - done)
            };
            let (a, b) = split_cubic(rest, local);
            out.extend_from_slice(&a[..3]);
            was.push(None);
            rest = b;
            done = t;
        }
        out.extend_from_slice(&rest[..3]);
    }
    if let Some(&p) = points.last() {
        out.push(p);
        was.push(Some(points.len().saturating_sub(1) / 3));
    }
    (out, was)
}

/// A saved angle in (−π, π].
fn wrap(a: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    let r = a.rem_euclid(TAU);
    if r > PI { r - TAU } else { r }
}

/// A `<worldMatrix>` for a joint at `at` (twips) turned by `angle`: the rotation on the
/// 16.16 grid (cut toward zero), the position in pixels.
fn world_matrix(at: P, angle: f64) -> Element {
    use crate::ik::{el, g15, push};
    let q = |v: f64| (v * 65536.0).trunc() / 65536.0;
    let (s, c) = angle.sin_cos();
    let (a, b) = (q(c), q(s));
    let mut attrs: Vec<(&str, String)> = Vec::new();
    if a != 1.0 || b != 0.0 {
        attrs.extend([("a", g15(a)), ("b", g15(b)), ("c", g15(-b)), ("d", g15(a))]);
    }
    if at.0 != 0.0 {
        attrs.push(("tx", g15(at.0 / 20.0)));
    }
    if at.1 != 0.0 {
        attrs.push(("ty", g15(at.1 / 20.0)));
    }
    let mut w = Element::new("worldMatrix");
    push(&mut w, el("Matrix", &attrs));
    w
}

/// A joint's `location` (twips) as legacy 5.5 spells it.
fn location(p: P) -> String {
    format!(
        "{}, {}",
        ide_xfl::edges::morph_number(p.0 as i64),
        ide_xfl::edges::morph_number(p.1 as i64)
    )
}

/// The `<dataPoints>` of outline `points` (twips) about `center` (twips).
fn data_points(points: &[P], center: P) -> Element {
    use crate::ik::{el, push};
    let mut d = Element::new("dataPoints");
    for p in points {
        let s = format!(
            "{}, {}",
            ide_xfl::edges::morph_number((p.0 - center.0).round() as i64),
            ide_xfl::edges::morph_number((p.1 - center.1).round() as i64)
        );
        push(&mut d, el("DataPoint", &[("integerPoint", s)]));
    }
    d
}

/// Whether `p` (twips) is inside the outline of data points `points` (twips).
fn inside_outline(points: &[P], p: P) -> bool {
    let mut poly = Vec::new();
    for w in points.windows(4).step_by(3) {
        for i in 0..8 {
            let t = f64::from(i) / 8.0;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            poly.push((
                a * w[0].0 + b * w[1].0 + c * w[2].0 + d * w[3].0,
                a * w[0].1 + b * w[1].1 + c * w[2].1 + d * w[3].1,
            ));
        }
    }
    // On the outline counts too (within a pixel: legacy 5.5 snaps a bone's end to it).
    let near = poly.iter().zip(poly.iter().cycle().skip(1)).any(|(a, b)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx * dx + dy * dy;
        let t = if l < 1e-9 {
            0.0
        } else {
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0)
        };
        (a.0 + dx * t - p.0).hypot(a.1 + dy * t - p.1) <= 20.0
    });
    near || ide_geom::map::inside(&poly, p)
}

/// A new `ChildNode` of a shape armature (`lsd` nodes): joint `at` (twips), turned to
/// `world` (radians, its state's `angle` the turn from its parent's), its state's offset
/// `x`, `y` from its parent's joint (twips, in the parent's frame), and for the root joint
/// `rel`: its offset from the outline's centre (`xRel`, `yRel`).
fn lsd_node(k: (i64, i64), at: P, world: f64, state: Vec<(&str, String)>) -> Element {
    use crate::ik::{el, push};
    let mut n = el(
        "ChildNode",
        &[
            ("name", format!("ikNode_{}", k.0)),
            ("boneName", format!("ikBoneName{}", k.1)),
            ("location", location(at)),
            ("nodeType", "lsd".to_owned()),
            ("xArray", format!("{:.6}", at.0)),
            ("yArray", format!("{:.6}", at.1)),
            ("angleArray", format!("{world:.6}")),
            ("speed", "1".to_owned()),
        ],
    );
    let mut states = Element::new("states");
    let mut s = el("State", &[("duration", "1".to_owned())]);
    for (k, v) in state {
        s.set_attr(k, v);
    }
    push(&mut states, s);
    push(&mut n, states);
    push(&mut n, world_matrix(at, world));
    n
}

/// `x` and `y` state attributes (twips) as legacy 5.5 writes them: a zero left out.
fn offset_attrs(d: P) -> Vec<(&'static str, String)> {
    let mut v = Vec::new();
    let tidy = |x: f64| {
        if (x - x.round()).abs() < 1e-9 {
            x.round()
        } else {
            x
        }
    };
    let (x, y) = (tidy(d.0), tidy(d.1));
    if x != 0.0 {
        v.push(("x", crate::ik::g15(x)));
    }
    if y != 0.0 {
        v.push(("y", crate::ik::g15(y)));
    }
    v
}

/// The new tail joint's turn (radians) for a bone from a joint turned `head` along direction `dir`:
/// legacy 5.5 turns a new tail to `dir − head − π/2` (three bones deep), in (−π, π].
fn tail_turn(dir: f64, head: f64) -> f64 {
    wrap(dir - head - std::f64::consts::FRAC_PI_2)
}

/// The bones of a shape armature's `tree` (head, tail: twips), bone `b` ending at the
/// `b + 1`-th `ChildNode`, with joints `at` (each `ChildNode`'s, the tree's order).
fn tree_bones(tree: &Element, at: &[P]) -> Vec<(P, P)> {
    crate::ik::pose_nodes(tree)
        .iter()
        .enumerate()
        .filter_map(|(i, (_, parent, _))| Some((at[(*parent)?], at[i])))
        .collect()
}

/// The Bone tool in a shape: a bone from `from` to `to` (the timeline's pixels), both inside the
/// fill the drag starts on.
///
/// - On an ordinary layer's shape, the first bone: the shape goes into a new `ik container`
///   symbol `lsd_<n>` (its edges about the centre of its bounds, where the symbol's graphic
///   instance stands, `loop="play once"`) on a new armature layer, as the Bone tool's
///   armatures of instances go ([`crate::ik::bone`]). The tree has an `IKNode` at the head,
///   the root joint (`ikNode_2`, its state the joint in twips plus `xRel`/`yRel`, its offset
///   from the centre) and the tail (`ikNode_3`); every node is `nodeType="lsd"` with its
///   `<worldMatrix>`. The outline of the fill under the press becomes the `<IKContour>`
///   (cubics, counter-clockwise) and is bound to the bones ([`connections`]).
/// - On a shape armature (single pose), a bone from joint `joint` (the joint nearest
///   `from` when `None`): a new `ChildNode` under it. When the joint has a parent bone the
///   outline is first split where it crosses the line through the joint at 90° +
///   acos(s.x / |s|), `s` the sum of the parent bone and the joint's first bone (this one
///   when it is the first), as legacy 5.5 does; then the anchors are bound.
///
/// A shape with a matrix (a drawing object) has it baked into the symbol's edges; the symbol is an
/// ordinary shape there.
///
/// A new tail joint is turned to [`tail_turn`]. A stroke alone is refused by the caller, as legacy
/// 5.5 refuses it ("IK Bone cannot be applied to stroke.").
pub fn shape_bone(
    doc: &Document,
    at: &crate::ElementPath,
    from: P,
    to: P,
    joint: Option<&str>,
    now: u64,
) -> Result<Command, Error> {
    shape_bone_at(doc, at, 0, from, to, joint, now)
}

/// [`shape_bone`] `offset` frames into a shape armature's span. On a posed armature the new joint's
/// state (its offset and turn from its head) is taken where it is drawn and is the same in every
/// pose (`p1`, `p2`). The outline is split and bound in the pose it was saved at (the last edited
/// one), with the new joint placed there: as legacy 5.5 does when the bone is drawn at that pose
/// (`p2`). Drawn at another frame (`p1`), legacy 5.5 split its saved (bent) outline along the line
/// through the joint as drawn and rewrote the joints' frames to that pose, which leaves the outline
/// and the joints out of step; SplashCraft keeps them together. The `ik container` symbol's frames
/// stay as they are (legacy 5.5 leaves them).
pub fn shape_bone_at(
    doc: &Document,
    at: &crate::ElementPath,
    offset: u32,
    from: P,
    to: P,
    joint: Option<&str>,
    now: u64,
) -> Result<Command, Error> {
    let tl = doc.timeline(&at.timeline).ok_or(Error::NoTimeline)?;
    let layer = tl
        .layers
        .as_ref()
        .and_then(|l| l.iter().nth(at.layer))
        .ok_or(Error::NoElement)?;
    if crate::ik::is_armature(layer) {
        add_shape_bone(doc, at, offset, from, to, joint)
    } else {
        new_shape_armature(doc, at, from, to, now)
    }
}

/// `v` rounded to the nearest whole number, a half down (legacy 5.5 put an outline from 2453 to
/// 5548 twips about 4000).
fn half_down(v: f64) -> f64 {
    (v - 0.5).ceil()
}

fn twips(p: P) -> P {
    ((p.0 * 20.0).round(), (p.1 * 20.0).round())
}

fn new_shape_armature(
    doc: &Document,
    at: &crate::ElementPath,
    from: P,
    to: P,
    now: u64,
) -> Result<Command, Error> {
    use crate::ik::{el, push};
    use ide_model::{PageElement, SymbolInstance, node::Wrapped};
    let Some(PageElement::Shape(shape)) = crate::element(doc, at) else {
        return Err(Error::Unsupported);
    };
    if at.element.len() != 1 {
        return Err(Error::Unsupported);
    }
    // A shape with a matrix (a drawing object turned, scaled or moved): its edges taken through it,
    // as legacy 5.5 bakes it into the symbol.
    let mut map = ide_geom::xfl::from_shape(shape);
    if let Some(m) = shape
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map(ide_model::geom::Matrix::values)
    {
        map = ide_geom::ops::transform(&map, [m[0], m[1], m[2], m[3], m[4] * 20.0, m[5] * 20.0]);
        // Legacy 5.5 keeps the baked points in whole twips.
        let k = ide_geom::seg::PER_TWIP;
        let snap = |p: ide_geom::Pt| {
            let r = |v: i64| (v as f64 / k as f64).round() as i64 * k;
            ide_geom::Pt::new(r(p.x), r(p.y))
        };
        for e in &mut map.edges {
            e.seg.from = snap(e.seg.from);
            e.seg.ctrl = e.seg.ctrl.map(snap);
            e.seg.to = snap(e.seg.to);
        }
    }
    let k = ide_geom::seg::PER_TWIP as f64;
    let local = |p: P| {
        let t = twips(p);
        (t.0 * k, t.1 * k)
    };
    let faces = map.faces();
    let fill = ide_geom::ops::fill_at(&map, &faces, local(from));
    let segs = ide_geom::ops::face_outline(&map, &faces, local(from));
    if fill == 0 || segs.is_empty() || !ide_geom::map::odd(segs.iter().copied(), local(to)) {
        return Err(Error::Unsupported);
    }
    // The stroke along the outline: the one its edges mostly have.
    let mut strokes: Vec<(u32, usize)> = Vec::new();
    for e in &map.edges {
        if e.stroke != 0 && (e.fill0 == fill || e.fill1 == fill) {
            match strokes.iter_mut().find(|(s, _)| *s == e.stroke) {
                Some(x) => x.1 += 1,
                None => strokes.push((e.stroke, 1)),
            }
        }
    }
    let stroke = strokes.iter().max_by_key(|x| x.1).map(|x| x.0);
    // The centre of the shape's bounds (twips, the timeline's).
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut grow = |p: (f64, f64)| {
        b = (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1));
    };
    for e in &map.edges {
        let s = e.seg;
        grow(s.from.f());
        grow(s.to.f());
        if let Some(c) = s.ctrl {
            let (a, c, z) = (s.from.f(), c.f(), s.to.f());
            for i in 0..2 {
                let (p0, p1, p2) = if i == 0 {
                    (a.0, c.0, z.0)
                } else {
                    (a.1, c.1, z.1)
                };
                let den = p0 - 2.0 * p1 + p2;
                if den.abs() > 1e-12 {
                    let t = (p0 - p1) / den;
                    if t > 0.0 && t < 1.0 {
                        grow(s.eval(t));
                    }
                }
            }
        }
    }
    let center = (
        half_down((b.0 + b.2) / 2.0 / k),
        half_down((b.1 + b.3) / 2.0 / k),
    );
    let points = cubic_points(&segs);
    let (head, tail) = (twips(from), twips(to));
    let (ci, cd) = connections(&points, &[(head, tail)]);

    // The library symbol.
    let n_lsd = (1..)
        .find(|i| !crate::symbol::name_taken(doc, &format!("lsd_{i}")))
        .unwrap_or(1);
    let name = format!("lsd_{n_lsd}");
    let mut inner = shape.clone();
    inner.matrix = None;
    inner.selected = None;
    inner.is_drawing_object = None;
    let moved = ide_geom::ops::transform(&map, [1.0, 0.0, 0.0, 1.0, -center.0, -center.1]);
    ide_geom::xfl::store(&mut inner, &moved);
    // `cubics` records for a merge shape only: a drawing object's symbol has none.
    if shape.is_drawing_object != Some(true) {
        inner
            .edges
            .get_or_insert_with(|| List::new("edges"))
            .items
            .extend(cubics_records(&moved).into_iter().map(Item::Typed));
    }
    let mut content = List::new("elements");
    content.items.push(Item::Typed(PageElement::Shape(inner)));
    let id = crate::symbol::item_id(doc, now);
    let mut file =
        crate::symbol::symbol_file(&name, crate::symbol::Kind::MovieClip, &id, now, content);
    file.item.symbol_type = Some("ik container".to_owned());
    let mut includes = doc
        .dom
        .symbols
        .clone()
        .unwrap_or_else(|| List::new("symbols"));
    let href = crate::symbol::href(&name);
    let pos = includes
        .items
        .iter()
        .position(|it| match it {
            Item::Typed(i) => i
                .href
                .as_deref()
                .and_then(|h| h.strip_suffix(".xml"))
                .is_some_and(|n| {
                    crate::symbol::natural_cmp(n, &name) == std::cmp::Ordering::Greater
                }),
            _ => false,
        })
        .unwrap_or(includes.items.len());
    includes.items.insert(
        pos,
        Item::Typed(ide_model::Include {
            href: Some(href.clone()),
            item_icon: Some("3".to_owned()),
            item_id: Some(id),
            last_modified: Some(now),
            ..Default::default()
        }),
    );
    let symbols = Command::SetSymbols {
        includes: Some(includes),
        files: vec![(format!("LIBRARY/{href}"), Some(file.into()))],
    };

    // The tree.
    let mut layers = tl_layers(doc, at)?;
    let n_layers = layers.iter().count();
    let arm = format!("Armature_{}", n_layers + 1);
    // Names from the document's counters (`ikNode_1…3` in a document without armatures).
    let count = crate::ik::counters(doc);
    let dir = (tail.1 - head.1).atan2(tail.0 - head.0);
    let world = tail_turn(dir, 0.0);
    let (s, c) = (-0.0f64).sin_cos();
    let d = (tail.0 - head.0, tail.1 - head.1);
    let off = (c * d.0 + s * d.1, -s * d.0 + c * d.1);
    let mut tail_state = vec![("angle", crate::ik::g15(world))];
    tail_state.extend(offset_attrs(off));
    let tail_node = lsd_node((count.node + 3, count.bone + 3), tail, world, tail_state);
    let mut root_state = vec![("x", crate::ik::g15(head.0)), ("y", crate::ik::g15(head.1))];
    let rel = (head.0 - center.0, head.1 - center.1);
    if rel.0 != 0.0 {
        root_state.push(("xRel", crate::ik::g15(rel.0)));
    }
    if rel.1 != 0.0 {
        root_state.push(("yRel", crate::ik::g15(rel.1)));
    }
    let mut root_child = lsd_node((count.node + 2, count.bone + 2), head, 0.0, root_state);
    let mut cn = Element::new("childNodes");
    push(&mut cn, tail_node);
    push(&mut root_child, cn);
    let mut root = el(
        "IKNode",
        &[
            ("name", format!("ikNode_{}", count.node + 1)),
            ("boneName", format!("ikBoneName{}", count.bone + 1)),
            ("location", location(head)),
            ("nodeType", "lsd".to_owned()),
            ("speed", "1".to_owned()),
        ],
    );
    push(&mut root, world_matrix(head, 0.0));
    let mut cn = Element::new("childNodes");
    push(&mut cn, root_child);
    push(&mut root, cn);
    let mut tree = el(
        "IKTree",
        &[
            ("name", arm),
            ("treeName", format!("ikTreeName{}", count.tree)),
            ("connectionIndices", ci),
            ("connectionData", cd),
            ("physicsEnabled", "true".to_owned()),
        ],
    );
    push(&mut tree, root);
    let mut states = Element::new("states");
    push(&mut states, el("IKState", &[("duration", "1".to_owned())]));
    push(&mut tree, states);
    push(&mut tree, ik_contour(&points, center, shape, fill, stroke));

    // The instance, on the new armature layer above the shape's.
    let mut inst = SymbolInstance {
        library_item_name: Some(name.clone()),
        selected: Some(true),
        symbol_type: Some("graphic".to_owned()),
        loop_mode: Some("play once".to_owned()),
        transformation_point: Some(Wrapped::new(
            "transformationPoint",
            ide_model::geom::Point::default(),
        )),
        ..Default::default()
    };
    inst.meta.place_before(&["selected"], "symbolType");
    crate::set_matrix(
        &mut inst.matrix,
        [1.0, 0.0, 0.0, 1.0, center.0 / 20.0, center.1 / 20.0],
    );
    let mut elements = List::new("elements");
    elements
        .items
        .push(Item::Typed(PageElement::SymbolInstance(inst)));
    let start = layers
        .iter()
        .nth(at.layer)
        .and_then(|l| l.frames.as_ref()?.iter().nth(at.keyframe))
        .and_then(|f| f.index)
        .unwrap_or(0);
    let mut f = crate::ik::armature_frame(start, elements, 1, tree);
    crate::ik::bake(&mut f, doc.dom.frame_rate());
    let new = crate::ik::armature_layer(n_layers as u32 + 1, f);
    if let Some(l) = layers.iter_mut().nth(at.layer)
        && let Some(fr) = l
            .frames
            .as_mut()
            .and_then(|fs| fs.iter_mut().nth(at.keyframe))
        && let Some(list) = fr.elements.as_mut()
    {
        list.items.remove(at.element[0]);
    }
    for l in layers.iter_mut() {
        l.current = None;
        l.is_selected = None;
    }
    crate::layers::insert_above(&mut layers, at.layer, new);
    let next = crate::ik::Counters {
        tree: count.tree + 1,
        bone: count.bone + 3,
        node: count.node + 3,
    };
    Ok(Command::Batch(vec![
        symbols,
        Command::SetLayers {
            timeline: at.timeline.clone(),
            layers: Some(layers),
        },
        crate::ik::counters_command(doc, next),
    ]))
}

fn tl_layers(doc: &Document, at: &crate::ElementPath) -> Result<List<ide_model::Layer>, Error> {
    doc.timeline(&at.timeline)
        .ok_or(Error::NoTimeline)?
        .layers
        .clone()
        .ok_or(Error::NoElement)
}

/// The `<IKContour>` of outline `points` (twips) about `center`, with the fill and stroke
/// styles `fill`, `stroke` of `shape`.
fn ik_contour(
    points: &[P],
    center: P,
    shape: &ide_model::Shape,
    fill: u32,
    stroke: Option<u32>,
) -> Element {
    use crate::ik::{el, g15, push};
    use ide_model::XmlNode;
    let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in points {
        (l, t, r, b) = (l.min(p.0), t.min(p.1), r.max(p.0), b.max(p.1));
    }
    let mut c = el(
        "IKContour",
        &[
            ("interior", "true".to_owned()),
            ("orientation", "counter clockwise".to_owned()),
            ("rectLeft", g15(l)),
            ("rectTop", g15(t)),
            ("rectRight", g15(r)),
            ("rectBottom", g15(b)),
            ("fillSelected", "true".to_owned()),
            ("strokeHasSelection", "true".to_owned()),
            ("strokeFullySelected", "true".to_owned()),
        ],
    );
    push(&mut c, data_points(points, center));
    let mut mx = Element::new("matrix");
    let mut attrs = Vec::new();
    if center.0 != 0.0 {
        attrs.push(("tx", g15(center.0 / 20.0)));
    }
    if center.1 != 0.0 {
        attrs.push(("ty", g15(center.1 / 20.0)));
    }
    push(&mut mx, el("Matrix", &attrs));
    push(&mut c, mx);
    if let Some(sk) = stroke
        && let Some(st) = shape
            .strokes
            .iter()
            .flat_map(|l| l.iter())
            .find(|s| s.index == Some(sk))
        && let Some(e) = st.stroke.as_ref()
    {
        push(&mut c, e.to_xml());
    }
    if let Some(fs) = shape
        .fills
        .iter()
        .flat_map(|l| l.iter())
        .find(|s| s.index == Some(fill))
        && let Some(e) = fs.fill.as_ref()
    {
        push(&mut c, e.to_xml());
    }
    c
}

fn add_shape_bone(
    doc: &Document,
    at: &crate::ElementPath,
    offset: u32,
    from: P,
    to: P,
    joint: Option<&str>,
) -> Result<Command, Error> {
    use crate::ik::{child_mut, find_node, push};
    let mut layers = tl_layers(doc, at)?;
    let f = layers
        .iter_mut()
        .nth(at.layer)
        .and_then(|l| l.frames.as_mut()?.iter_mut().nth(at.keyframe))
        .ok_or(Error::NoElement)?;
    if !crate::ik::is_shape(f) {
        return Err(Error::Unsupported);
    }
    let offset = offset.min(f.duration().saturating_sub(1));
    let mut tree = crate::ik::tree(f).cloned().ok_or(Error::Unsupported)?;
    let nodes = crate::ik::pose_nodes(&tree);
    // The pose the outline was saved at (its `<worldMatrix>`es: the last edited pose) and
    // the frame the bone is drawn at.
    let saved_at = saved_pose(f, &tree);
    let frames = crate::ik::joint_frames(f, saved_at);
    let drawn = crate::ik::joint_frames(f, offset);
    let pos: Vec<P> = frames.iter().map(|x| x.0).collect();
    let h = match joint {
        Some(name) => nodes.iter().position(|n| n.0 == name),
        None => {
            let q = twips(from);
            (0..pos.len()).min_by(|&a, &b| {
                let d = |i: usize| (pos[i].0 - q.0).hypot(pos[i].1 - q.1);
                d(a).total_cmp(&d(b))
            })
        }
    }
    .ok_or(Error::Unsupported)?;
    let c = contour(&tree).ok_or(Error::Unsupported)?;
    let mut points: Vec<P> = c
        .points
        .iter()
        .map(|p| ((p.0 * 20.0).round(), (p.1 * 20.0).round()))
        .collect();
    // The new joint's state, from where it is drawn (the same in every pose): its offset
    // from its head in the head's frame there, and its turn.
    let to_tw = twips(to);
    let (ho, who) = (drawn.get(h).ok_or(Error::Unsupported)?.0, drawn[h].1);
    let world_o = tail_turn((to_tw.1 - ho.1).atan2(to_tw.0 - ho.0), who);
    let rel = wrap(world_o - who);
    let (so, co) = who.sin_cos();
    let d = (to_tw.0 - ho.0, to_tw.1 - ho.1);
    let off = (co * d.0 + so * d.1, -so * d.0 + co * d.1);
    // Where it is in the saved pose, where the outline is split and bound.
    let head = pos[h];
    let wh = frames[h].1;
    let (sh, ch) = wh.sin_cos();
    let tail = (
        (head.0 + ch * off.0 - sh * off.1).round(),
        (head.1 + sh * off.0 + ch * off.1).round(),
    );
    let world = wrap(wh + rel);
    if !inside_outline(&points, tail) {
        return Err(Error::Unsupported);
    }
    let mut was: Vec<Option<usize>> = (0..points.len().saturating_sub(1) / 3 + 1)
        .map(Some)
        .collect();
    // The outline split at the joint, when a bone ends there.
    if let Some(p) = nodes[h].1 {
        let vp = (head.0 - pos[p].0, head.1 - pos[p].1);
        let first = nodes
            .iter()
            .position(|n| n.1 == Some(h))
            .map_or(tail, |i| pos[i]);
        let vc = (first.0 - head.0, first.1 - head.1);
        let s = (vp.0 + vc.0, vp.1 + vc.1);
        // Legacy 5.5 turns the line from `s`'s angle as `acos` gives it (no sign): 90° + acos(s.x /
        // |s|), the perpendicular of `s` when it points down, its mirror when it points up (`q2`,
        // `q3`, `b2` up; `p2` down).
        (points, was) = split_at_line(&points, head, (-s.1.abs(), s.0));
    }
    // The new joint.
    let mut state = vec![("angle", crate::ik::g15(rel))];
    state.extend(offset_attrs(off));
    let mut cn = crate::ik::counters(doc);
    cn.node += 1;
    cn.bone += 1;
    let mut node = lsd_node((cn.node, cn.bone), tail, world, state);
    // The same state in every pose (the head's poses' lengths).
    if nodes[h].2.len() > 1
        && let Some(ss) = crate::ik::child_mut(&mut node, "states")
    {
        let one = ss.elements().next().cloned().ok_or(Error::Unsupported)?;
        ss.children.clear();
        for (dur, ..) in &nodes[h].2 {
            let mut x = one.clone();
            x.set_attr("duration", dur.to_string());
            push(ss, x);
        }
    }
    let parent = find_node(&mut tree, &nodes[h].0).ok_or(Error::Unsupported)?;
    match child_mut(parent, "childNodes") {
        Some(cn) => push(cn, node),
        None => {
            let mut cn = Element::new("childNodes");
            push(&mut cn, node);
            push(parent, cn);
        }
    }
    // Every anchor bound afresh.
    let new_nodes = crate::ik::pose_nodes(&tree);
    let at_of: Vec<P> = new_nodes
        .iter()
        .map(|n| {
            nodes
                .iter()
                .position(|m| m.0 == n.0)
                .map_or(tail, |i| pos[i])
        })
        .collect();
    let bones = tree_bones(&tree, &at_of);
    // An anchor keeps its bones (bound by hand, maybe) unless the new one is among its nearest; a
    // new anchor is bound afresh. Old bone numbers follow their tail nodes into the new order.
    let renumber = |b: usize| {
        let name = &nodes.get(b)?.0;
        new_nodes.iter().position(|n| &n.0 == name)
    };
    let new_bone = new_nodes
        .iter()
        .position(|n| n.0 == format!("ikNode_{}", cn.node))
        .unwrap_or(0);
    let auto = auto_bones(&points, &bones);
    let parse = |k: &str| -> Option<Vec<f64>> {
        Some(
            tree.attr(k)?
                .split(',')
                .filter_map(|v| v.trim().parse::<f64>().ok())
                .collect(),
        )
    };
    let blocks = parse("connectionIndices")
        .zip(parse("connectionData"))
        .and_then(|(ci, cd)| data_blocks(&ci, &cd));
    let lists: Vec<Vec<usize>> = auto
        .into_iter()
        .zip(&was)
        .enumerate()
        .map(
            |(k, (fresh, w))| match w.and_then(|i| Some((i, c.bones.get(i)?))) {
                Some((i, old)) => {
                    // Its bones' distances as stored (legacy 5.5 doesn't measure them again: `p2`),
                    // the new bone's measured.
                    let stored: Vec<(usize, f64)> = old
                        .iter()
                        .enumerate()
                        .filter_map(|(j, &b)| {
                            let d = blocks.as_ref()?.get(i)?.get(j)?.get(2).copied()?;
                            Some((renumber(b)?, d))
                        })
                        .collect();
                    let old: Vec<usize> = old.iter().filter_map(|&b| renumber(b)).collect();
                    let p = anchor_and_controls(&points, k)[0];
                    with_new_bone(p, &bones, &old, &stored, new_bone)
                }
                None => fresh,
            },
        )
        .collect();
    let (ci, cd) = encode(&points, &bones, &lists);
    tree.set_attr("connectionIndices", ci);
    tree.set_attr("connectionData", cd);
    let center = {
        let m = matrix(
            tree.child("IKContour")
                .and_then(|c| c.child("matrix"))
                .and_then(|m| m.child("Matrix")),
        );
        (m[4] * 20.0, m[5] * 20.0)
    };
    if let Some(ic) = child_mut(&mut tree, "IKContour")
        && let Some(dp) = ic.children.iter_mut().find_map(|n| match n {
            ide_xfl::xml::Node::Element(e) if e.name == "dataPoints" => Some(e),
            _ => None,
        })
    {
        *dp = data_points(&points, center);
    }
    crate::ik::set_extra(f, tree);
    crate::ik::bake(f, doc.dom.frame_rate());
    // The symbol's frames stay as they are (legacy 5.5 leaves them: `p1`, `p2`); the new bone bends
    // the shape from the next pose edit.
    let mut cmds = vec![Command::SetLayers {
        timeline: at.timeline.clone(),
        layers: Some(layers),
    }];
    cmds.push(crate::ik::counters_command(doc, cn));
    Ok(Command::Batch(cmds))
}

/// The pose frame shape armature frame `f`'s outline was saved at: the pose whose joints lie
/// nearest its `<worldMatrix>`es (legacy 5.5 saves the last edited one).
fn saved_pose(f: &Frame, tree: &Element) -> u32 {
    let saved = saved_frames(tree);
    crate::ik::poses(f)
        .into_iter()
        .min_by(|&a, &b| {
            let d = |o: u32| -> f64 {
                crate::ik::joint_frames(f, o)
                    .iter()
                    .zip(&saved)
                    .map(|(j, m)| (j.0.0 / 20.0 - m[4]).hypot(j.0.1 / 20.0 - m[5]))
                    .sum()
            };
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(0)
}

/// Shape armature `tree` moved by `d` (twips), as legacy 5.5 moves it with its instance (X 200 →
/// 220 in the Properties panel): every node's `location`, `<worldMatrix>` and `xArray`/`yArray`,
/// the root joint's states and the outline's matrix; the outline's points (about that matrix) and
/// the bones' own states stay.
pub(crate) fn shift_tree(tree: &mut Element, d: P) {
    use crate::ik::g15;
    fn shift_matrix(m: &mut Element, d: P) {
        for (k, v) in [("tx", d.0), ("ty", d.1)] {
            let now = m.attr(k).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
            let to = ((now + v / 20.0) * 20.0).round() / 20.0;
            if to == 0.0 {
                m.attrs.retain(|(n, _)| n != k);
            } else {
                m.set_attr(k, g15(to));
            }
        }
    }
    fn elements(e: &mut Element) -> impl Iterator<Item = &mut Element> {
        e.children.iter_mut().filter_map(|n| match n {
            ide_xfl::xml::Node::Element(c) => Some(c),
            _ => None,
        })
    }
    fn shift_matrices(e: &mut Element, d: P) {
        for m in elements(e) {
            shift_matrix(m, d);
        }
    }
    /// A node (`IKNode` or `ChildNode`); `root`: the root joint, whose states are where
    /// it is.
    fn node(e: &mut Element, d: P, root: bool) {
        if let Some((x, y)) = e.attr("location").and_then(ide_xfl::edges::morph_point) {
            e.set_attr("location", location((x as f64 + d.0, y as f64 + d.1)));
        }
        for (k, v) in [("xArray", d.0), ("yArray", d.1)] {
            if let Some(a) = e.attr(k) {
                let s = a
                    .split(',')
                    .map(|x| format!("{:.6}", x.trim().parse::<f64>().unwrap_or(0.0) + v))
                    .collect::<Vec<_>>()
                    .join(",");
                e.set_attr(k, s);
            }
        }
        let is_ik_node = e.name == "IKNode";
        for c in elements(e) {
            match c.name.as_str() {
                "worldMatrix" => shift_matrices(c, d),
                "states" if root => {
                    for s in elements(c) {
                        for (k, v) in [("x", d.0), ("y", d.1)] {
                            let now = s.attr(k).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
                            s.set_attr(k, g15(now + v));
                        }
                    }
                }
                "childNodes" => {
                    for n in elements(c) {
                        node(n, d, is_ik_node);
                    }
                }
                _ => {}
            }
        }
    }
    for c in elements(tree) {
        match c.name.as_str() {
            "IKNode" => node(c, d, false),
            "IKContour" => {
                for m in elements(c) {
                    if m.name == "matrix" {
                        shift_matrices(m, d);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Where a shape armature's outline was placed (`<IKContour>`'s matrix, twips).
pub(crate) fn contour_at(tree: &Element) -> Option<P> {
    let m = matrix(tree.child("IKContour")?.child("matrix")?.child("Matrix"));
    Some((m[4] * 20.0, m[5] * 20.0))
}

/// A shape armature's instance `path` as the Properties panel's IK Shape shows it, `offset` frames
/// into its span: X and Y where the instance is (its outline's centre, not its bounds' corner), W
/// and H the bent outline's size there without its stroke (`ik4` at frame 20: 184.35 × 111.55),
/// pixels.
pub fn shape_box(doc: &Document, path: &crate::ElementPath, offset: u32) -> Option<[f64; 4]> {
    let ide_model::PageElement::SymbolInstance(i) = crate::element(doc, path)? else {
        return None;
    };
    let m = i.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    // Played once: past its last frame it holds that one.
    let last = doc
        .timeline(&TimelineRef::Symbol(i.library_item_name.clone()?))?
        .layers
        .iter()
        .flat_map(List::iter)
        .flat_map(|l| l.frames.iter().flat_map(List::iter))
        .map(|f| f.index.unwrap_or(0) + f.duration())
        .max()?
        .saturating_sub(1);
    let mut at = i.clone();
    at.first_frame = Some((i.first_frame.unwrap_or(0) + offset).min(last));
    let e = ide_model::PageElement::SymbolInstance(at);
    let b = crate::symbol::element_bounds(doc, &e, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0)?;
    let t = |v: f64| (v * 20.0).round() / 20.0;
    Some([m[4], m[5], t(b.2 - b.0), t(b.3 - b.1)])
}

/// A Bind tool edit of a shape armature's bindings: anchors are the outline's (its first and last
/// are one point), bones numbered as `connectionIndices` numbers them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindEdit {
    /// Shift-click: the anchors follow the bone too (after their others: `e1`, `e3`;
    /// several picked with a marquee: `f1`).
    Add { anchors: Vec<usize>, bone: usize },
    /// Command-click: when every anchor follows the bone, none of them does any more
    /// (none left is allowed: `e2`, `f3`); otherwise those that don't follow it too
    /// (`f5`–`f9`).
    Toggle { anchors: Vec<usize>, bone: usize },
    /// A drag from an anchor (of those picked) to a bone: the anchors follow that bone
    /// only (`e4`, `f2`, `f4`).
    PointTo { anchors: Vec<usize>, bone: usize },
    /// A drag from a bone to an anchor: that anchor is the bone's only one (`e5`).
    BoneTo { bone: usize, anchor: usize },
}

/// Each anchor's bones of shape armature frame `f` (as saved).
pub fn anchor_bones(f: &Frame) -> Vec<Vec<usize>> {
    crate::ik::tree(f)
        .and_then(contour)
        .map(|c| c.bones)
        .unwrap_or_default()
}

/// The Bind tool's `edit` on shape armature keyframe `frame`: the bindings rewritten, the
/// weights worked out again from the anchors' distances (`(S − d) / ((n − 1) S)`; `e1`:
/// 0.674917 and 0.325083 for 53.85 and 111.8 px), `None` when nothing changes.
pub fn bind(
    doc: &Document,
    frame: &crate::FramePath,
    edit: BindEdit,
) -> Result<Option<Command>, Error> {
    let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
    let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
    let f = layers
        .iter_mut()
        .nth(frame.layer)
        .and_then(|l| l.frames.as_mut()?.iter_mut().nth(frame.keyframe))
        .ok_or(Error::NoElement)?;
    if !crate::ik::is_shape(f) {
        return Err(Error::Unsupported);
    }
    let mut tree = crate::ik::tree(f).cloned().ok_or(Error::Unsupported)?;
    let c = contour(&tree).ok_or(Error::Unsupported)?;
    let points: Vec<P> = c
        .points
        .iter()
        .map(|p| ((p.0 * 20.0).round(), (p.1 * 20.0).round()))
        .collect();
    // The bones where the outline was saved: the joints of its `<worldMatrix>`es (cut to
    // the 20th of a pixel), or for a single pose the pose itself.
    let at: Vec<P> = if crate::ik::poses(f).len() > 1 {
        saved_frames(&tree)
            .iter()
            .map(|m| ((m[4] * 20.0).round(), (m[5] * 20.0).round()))
            .collect()
    } else {
        crate::ik::joint_frames(f, 0).iter().map(|x| x.0).collect()
    };
    let bones = tree_bones(&tree, &at);
    let n = c.bones.len();
    let ok_anchor = |a: usize| a < n;
    let ok_bone = |b: usize| (1..=bones.len()).contains(&b);
    let mut lists = c.bones.clone();
    // The last anchor is the first again.
    let one = |a: usize| if a + 1 == n { 0 } else { a };
    let ok_all = |v: &[usize]| !v.is_empty() && v.iter().all(|&a| ok_anchor(a));
    // The picked anchors are all worked out again, changed or not (`f5`: point 4 already
    // followed bone 1); otherwise only those that change.
    let picked: Vec<usize> = match &edit {
        BindEdit::Add { anchors, .. }
        | BindEdit::Toggle { anchors, .. }
        | BindEdit::PointTo { anchors, .. } => anchors.iter().map(|&a| one(a)).collect(),
        BindEdit::BoneTo { .. } => Vec::new(),
    };
    match edit {
        BindEdit::Add { anchors, bone } if ok_all(&anchors) && ok_bone(bone) => {
            for a in anchors {
                let l = &mut lists[one(a)];
                if !l.contains(&bone) {
                    l.push(bone);
                }
            }
        }
        BindEdit::Toggle { anchors, bone } if ok_all(&anchors) && ok_bone(bone) => {
            let all = anchors.iter().all(|&a| lists[one(a)].contains(&bone));
            for a in anchors {
                let l = &mut lists[one(a)];
                if all {
                    l.retain(|&b| b != bone);
                } else if !l.contains(&bone) {
                    l.push(bone);
                }
            }
        }
        BindEdit::PointTo { anchors, bone } if ok_all(&anchors) && ok_bone(bone) => {
            for a in anchors {
                lists[one(a)] = vec![bone];
            }
        }
        BindEdit::BoneTo { bone, anchor } if ok_anchor(anchor) && ok_bone(bone) => {
            for l in lists.iter_mut() {
                l.retain(|&b| b != bone);
            }
            lists[one(anchor)].push(bone);
        }
        _ => return Err(Error::Unsupported),
    }
    if n > 1 {
        lists[n - 1] = lists[0].clone();
    }
    if lists == c.bones {
        return Ok(None);
    }
    // Only the anchors edited are worked out again; the others keep what they had (legacy 5.5
    // leaves their numbers as they were: `e1`).
    let (ci, cd) = encode(&points, &bones, &lists);
    let (ci, cd) = keep_unchanged(&tree, &c.bones, &lists, &picked, &ci, &cd).unwrap_or((ci, cd));
    tree.set_attr("connectionIndices", ci);
    tree.set_attr("connectionData", cd);
    crate::ik::set_extra(f, tree);
    let cmd = Command::SetLayers {
        timeline: frame.timeline.clone(),
        layers: Some(layers),
    };
    // A posed armature's frames bend afresh.
    let posed = layers_frame(&cmd, frame).is_some_and(|f| crate::ik::poses(f).len() > 1);
    Ok(Some(if posed {
        match layers_frame(&cmd, frame).and_then(|f| shape_command(doc, f)) {
            Some(Ok(c)) => Command::Batch(vec![cmd, c]),
            _ => cmd,
        }
    } else {
        cmd
    }))
}

fn layers_frame<'a>(cmd: &'a Command, frame: &crate::FramePath) -> Option<&'a Frame> {
    let Command::SetLayers {
        layers: Some(l), ..
    } = cmd
    else {
        return None;
    };
    l.iter()
        .nth(frame.layer)?
        .frames
        .as_ref()?
        .iter()
        .nth(frame.keyframe)
}

/// Each anchor's blocks of `connectionData` (twelve numbers per bone) in `ci`, `cd`.
fn data_blocks(ci: &[f64], cd: &[f64]) -> Option<Vec<Vec<Vec<f64>>>> {
    let n = usize::try_from(*ci.first()? as i64).ok()?;
    let mut out = Vec::with_capacity(n);
    let mut k = 1;
    for _ in 0..n {
        k += 1;
        let mut blocks = Vec::new();
        while *ci.get(k)? != -1.0 {
            let slots = [*ci.get(k + 1)?, *ci.get(k + 3)?, *ci.get(k + 4)?];
            let mut b = Vec::with_capacity(12);
            for s in slots {
                let s = s as usize;
                b.extend_from_slice(cd.get(s..s + 4)?);
            }
            blocks.push(b);
            k += 5;
        }
        k += 1;
        out.push(blocks);
    }
    Some(out)
}

/// `ci`, `cd` (just encoded for `lists`) with each anchor whose bones are as before
/// (`old`) given back its numbers from `tree`'s.
fn keep_unchanged(
    tree: &Element,
    old: &[Vec<usize>],
    lists: &[Vec<usize>],
    redo: &[usize],
    ci: &str,
    cd: &str,
) -> Option<(String, String)> {
    let parse = |s: &str| -> Vec<f64> {
        s.split(',')
            .filter_map(|v| v.trim().parse::<f64>().ok())
            .collect()
    };
    let was = data_blocks(
        &parse(tree.attr("connectionIndices")?),
        &parse(tree.attr("connectionData")?),
    )?;
    let now = data_blocks(&parse(ci), &parse(cd))?;
    let mut ci_out: Vec<f64> = vec![lists.len() as f64];
    let mut cd_out: Vec<f64> = Vec::new();
    for (k, list) in lists.iter().enumerate() {
        // The last anchor is the first again.
        let first = if k + 1 == lists.len() { 0 } else { k };
        let keep = old.get(k) == Some(list) && !redo.contains(&first);
        let blocks = if keep { was.get(k)? } else { now.get(k)? };
        ci_out.push(k as f64);
        for (b, block) in list.iter().zip(blocks) {
            let slot = cd_out.len() as f64;
            ci_out.extend([*b as f64, slot, 1.0, slot + 4.0, slot + 8.0]);
            let mut block = block.clone();
            // Worked out again, a bone it followed before keeps the anchor's own numbers (where
            // along the bone, how far off it, how far): legacy 5.5 kept 0.833278 for a split point
            // at 186.6622 now saved at 186.65 (`f6`); the controls' numbers and the weights are
            // new.
            if !keep
                && let Some(i) = old.get(k).and_then(|o| o.iter().position(|x| x == b))
                && let Some(w) = was.get(k).and_then(|w| w.get(i))
                && w.len() >= 3
                && block.len() >= 3
            {
                block[..3].copy_from_slice(&w[..3]);
            }
            cd_out.extend_from_slice(&block);
        }
        ci_out.push(-1.0);
    }
    let join = |v: &[f64]| {
        v.iter()
            .map(|x| format!("{x:.6}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    Some((join(&ci_out), join(&cd_out)))
}

/// A shape armature's outline anchors `offset` frames into its span (bent there, the
/// timeline's pixels), the last (the first again) left out: the points the Bind tool shows.
pub fn anchors_at(f: &Frame, offset: u32) -> Vec<(f64, f64)> {
    let Some(tree) = crate::ik::tree(f) else {
        return Vec::new();
    };
    let rest = crate::ik::joint_frames(f, 0);
    let at = crate::ik::joint_frames(f, offset);
    let Some(pts) = bend(tree, &rest, &at) else {
        return Vec::new();
    };
    let n = pts.len().saturating_sub(1) / 3;
    (0..n).map(|k| pts[3 * k]).collect()
}

/// What Remove Armature leaves of shape armature frame `f`: a raw shape on the stage (`selected`,
/// `isFloating`). Never posed (`a1`): the `ik container` symbol's shape moved back where its
/// instance stands, its `cubics` records too. Posed (`a2`): the outline at the first pose (unbent),
/// each cubic a quadratic or a line as the bent frames are, the fill on its left (`fillStyle0`),
/// with the symbol's styles. The symbol stays in the library.
pub(crate) fn unrigged_shape(doc: &Document, f: &Frame) -> Option<ide_model::Shape> {
    let tree = crate::ik::tree(f)?;
    let inst = f.elements.as_ref()?.iter().find_map(|e| match e {
        PageElement::SymbolInstance(s) => Some(s),
        _ => None,
    })?;
    let m = inst.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let tl = doc.timeline(&TimelineRef::Symbol(inst.library_item_name.clone()?))?;
    let frames: Vec<&Frame> = tl
        .layers
        .iter()
        .flat_map(List::iter)
        .flat_map(|l| l.frames.iter().flat_map(List::iter))
        .collect();
    let source = frames
        .first()?
        .elements
        .as_ref()?
        .iter()
        .find_map(|e| match e {
            PageElement::Shape(s) => Some(s.clone()),
            _ => None,
        })?;
    let mut shape = source;
    shape.matrix = None;
    shape.selected = Some(true);
    shape.is_floating = Some(true);
    if crate::ik::poses(f).len() <= 1 && frames.len() <= 1 {
        // As drawn: moved back, cubics records with it.
        let (dx, dy) = (m[4] * 20.0, m[5] * 20.0);
        let cubics: Vec<ide_model::Edge> = shape
            .edges
            .iter()
            .flat_map(List::iter)
            .filter_map(|e| {
                let recs = ide_xfl::cubics::parse(e.cubics.as_deref()?).ok()?;
                let d = |c: ide_xfl::edges::Coord, v: f64| {
                    ide_xfl::edges::Coord(c.0 + (v * 256.0).round() as i32)
                };
                let moved: Vec<_> = recs
                    .iter()
                    .map(|r| r.map(|p| (d(p.0, dx), d(p.1, dy))))
                    .collect();
                let mut x = e.clone();
                x.cubics = Some(ide_xfl::cubics::write(&moved));
                Some(x)
            })
            .collect();
        let map = ide_geom::xfl::from_shape(&shape);
        let map = ide_geom::ops::transform(&map, [1.0, 0.0, 0.0, 1.0, dx, dy]);
        ide_geom::xfl::store(&mut shape, &map);
        let list = shape.edges.get_or_insert_with(|| List::new("edges"));
        list.items
            .retain(|it| !matches!(it, Item::Typed(e) if e.cubics.is_some()));
        list.items.extend(cubics.into_iter().map(Item::Typed));
        return Some(shape);
    }
    // Posed: the outline unbent, in the timeline's twips.
    let rest = crate::ik::joint_frames(f, 0);
    let pts: Vec<P> = bend(tree, &rest, &rest)?
        .into_iter()
        .map(|p| (p.0 * 20.0, p.1 * 20.0))
        .collect();
    let edges = outline_edges(&pts);
    let first = shape
        .edges
        .iter()
        .flat_map(List::iter)
        .find(|e| e.edges.is_some())
        .cloned()
        .unwrap_or_default();
    let fill = first.fill_style0.or(first.fill_style1);
    let e = ide_model::Edge {
        fill_style0: fill,
        fill_style1: None,
        stroke_style: first.stroke_style,
        edges: Some(edges),
        ..Default::default()
    };
    let mut list = List::new("edges");
    list.items.push(Item::Typed(e));
    shape.edges = Some(list);
    Some(shape)
}

/// Shape armature frame `f`'s shape `offset` frames into its span, as Convert to Frame by Frame
/// Animation leaves it: never posed, the shape as drawn ([`unrigged_shape`], `f2`); posed, the `ik
/// container` symbol's frame there (its edges and `cubics` records as they are) under the
/// instance's matrix (`f1`: `<Matrix tx="200" ty="195"/>`), `selected` and `isFloating`.
pub(crate) fn shape_at(doc: &Document, f: &Frame, offset: u32) -> Option<ide_model::Shape> {
    let inst = f.elements.as_ref()?.iter().find_map(|e| match e {
        PageElement::SymbolInstance(s) => Some(s),
        _ => None,
    })?;
    let tl = doc.timeline(&TimelineRef::Symbol(inst.library_item_name.clone()?))?;
    let frames: Vec<&Frame> = tl
        .layers
        .iter()
        .flat_map(List::iter)
        .flat_map(|l| l.frames.iter().flat_map(List::iter))
        .collect();
    if crate::ik::poses(f).len() <= 1 && frames.len() <= 1 {
        return unrigged_shape(doc, f);
    }
    let at = frames
        .iter()
        .rev()
        .find(|x| x.index.unwrap_or(0) <= offset)
        .or(frames.first())?;
    let mut shape = at.elements.as_ref()?.iter().find_map(|e| match e {
        PageElement::Shape(s) => Some(s.clone()),
        _ => None,
    })?;
    shape.matrix = inst.matrix.clone();
    shape.selected = Some(true);
    shape.is_floating = Some(true);
    Some(shape)
}

/// The `cubics` records legacy 5.5 gives an `ik container` symbol's shape: one per edge, running as
/// it runs, the edge as a cubic (a line's control points on its ends, a quadratic raised) over its
/// one piece. Which records legacy 5.5 also marks at their start or end (`(x,y;`, `)x,y;`), and
/// their order, change from one run to the next for the same shape (`b1` and
/// `r2`): none are marked here, in edge order.
fn cubics_records(map: &ide_geom::map::Map) -> Vec<ide_model::Edge> {
    let k = ide_geom::seg::PER_TWIP as f64;
    let tw = |p: ide_geom::Pt| ((p.x as f64 / k).round(), (p.y as f64 / k).round());
    map.edges
        .iter()
        .filter(|e| !e.seg.is_degenerate())
        .map(|e| {
            let s = e.seg;
            let (a, b) = (tw(s.from), tw(s.to));
            let c = match s.ctrl {
                None => [a, a, b, b],
                Some(q) => {
                    let q = (q.x as f64 / k, q.y as f64 / k);
                    let r = |p: P| (p.0.round(), p.1.round());
                    [
                        a,
                        r((a.0 + 2.0 * (q.0 - a.0) / 3.0, a.1 + 2.0 * (q.1 - a.1) / 3.0)),
                        r((b.0 + 2.0 * (q.0 - b.0) / 3.0, b.1 + 2.0 * (q.1 - b.1) / 3.0)),
                        b,
                    ]
                }
            };
            ide_model::Edge {
                cubics: Some(ide_xfl::cubics::write(&[ide_geom::pen::record(c, &[s])])),
                ..Default::default()
            }
        })
        .collect()
}

/// The bones an anchor at `p` (twips) that followed `old` follows once bone `new` is added (`bones`
/// the armature's, bone `b` at `bones[b - 1]`; its old bones' distances as `connectionData` holds
/// them, `stored`): its bones and the new one, nearest first; as many as keep the farthest one's
/// weight at 0.99 of an even share or more (`(S − d) / ((k − 1) S) · k ≥ 0.99`); the anchor keeps
/// `old` unless the new bone is among them. Fits legacy 5.5's: kept at 0.9924 and 0.9928 (`r1`,
/// three bones), left at 0.9894 (where the old bone goes), 0.9863 (`r1`) and 0.9828 (`r2`); a hand
/// binding stays when the new bone is far.
fn with_new_bone(
    p: P,
    bones: &[(P, P)],
    old: &[usize],
    stored: &[(usize, f64)],
    new: usize,
) -> Vec<usize> {
    let px = |q: P| (q.0 / 20.0, q.1 / 20.0);
    let dist = |b: usize| {
        if b != new
            && let Some(&(_, d)) = stored.iter().find(|x| x.0 == b)
        {
            return d;
        }
        let (h, t) = bones[b - 1];
        bone_reach(px(p), px(h), px(t)).2
    };
    let mut cand: Vec<(f64, usize)> = old
        .iter()
        .copied()
        .chain(std::iter::once(new))
        .filter(|b| (1..=bones.len()).contains(b))
        .map(|b| (dist(b), b))
        .collect();
    cand.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    cand.dedup_by_key(|x| x.1);
    let k = (1..=cand.len())
        .rev()
        .find(|&k| {
            let sum: f64 = cand[..k].iter().map(|x| x.0).sum();
            k == 1
                || sum <= 0.0
                || (sum - cand[k - 1].0) / ((k - 1) as f64 * sum) * k as f64 >= 0.99
        })
        .unwrap_or(0);
    if cand[..k].iter().any(|x| x.1 == new) {
        cand[..k].iter().map(|x| x.1).collect()
    } else {
        old.to_vec()
    }
}
