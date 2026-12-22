//! A shape tween's `<MorphShape>`: the two keyframes' shapes paired curve by curve, as legacy 5.5
//! writes it when a shape tween is made. Of the corpus's 75 stored morphs
//! (`examples/morph_check.rs`), 71 come out the same from their keyframes apart from `fillIndex2`,
//! which legacy 5 (xflVersion 2.0) mostly wrote as 0 and legacy 5.5 (2.1) writes as the fill; one
//! was stale, three pair several outlines differently.
//!
//! - Each shape is a list of outlines, clockwise, each from its left-most, then top-most
//!   vertex: for every face, left to right (st_two_shapes), the outline around it and then
//!   those of its holes, with the face's fill; what is inside a hole is a face again, of no
//!   fill if empty. Strokes with no fill on either side follow (closed ones stand among the
//!   faces), open ones each from its left-most end (holes; st_line).
//! - The two lists pair in order; the shorter one's last outline stands in for the missing ones.
//!   A pair gives one `MorphSegment` with its fills, none when neither side has one (but for a
//!   closed stroke by itself: corpus traffic). One without a fill leaves its attribute out
//!   (pub_shape). A stroked outline's stroke comes first, as a segment of the same curves
//!   without fills (st_stroke); for a hole it comes with what is inside it (ring_stroke). An
//!   open stroke paired with a closed outline gets a line back to its start in the segment
//!   with the fill (line_rect).
//! - `fillIndex1`/`fillIndex2` are the outline's fills in the start and the end shape, as places
//!   (from 0) in one table of the fills met, segment by segment, start before end;
//!   `strokeIndex1`/`strokeIndex2` the same for strokes. Equal
//!   ones count once, as in all the corpus; legacy 5.5 counts those of a keyframe whose styles
//!   were set by themselves twice (tf_shape_tween), which the file doesn't show and its SWF
//!   doesn't change.
//! - Raw shapes, drawing objects and primitives take part, drawn onto each other as if raw
//!   (over_dobj: the lower one loses what is covered); groups, text, bitmaps and instances
//!   don't. A keyframe with nothing that takes
//!   part gives a morph without segments.
//! - Each `MorphCurves` holds a curve's control point and end in both shapes; a line's
//!   control point is its midpoint, with `isLine="true"`.
//! - Points are whole twips, written as 1/256 of their value the way edge coordinates are
//!   (`#F.A` for 4000 twips) or as a decimal when that is no longer (`12.5`, `-0.421875`),
//!   and left out at the origin.
//! - Outlines pair in order. Two with as many curves pair curve for curve (the corpus: 265 of
//!   270 stored morphs within 2 twips); otherwise, or with shape hints, they are matched by
//!   length (`morph_hints`: st_rect_oval's 4 sides and 8 curves become 11 curves, legacy 5.5's
//!   within 6 twips but for a 2-twip curve it adds where two splits nearly meet).
//! - `refresh` pairs a tween again when an edit changes its keyframes' shapes.

use ide_geom::Seg;
use ide_geom::map::{Half, Map};
use ide_model::Frame;
use ide_render::morph::{Styles, frame_map, intern, twips};
use ide_xfl::xml::{Element, Node};

type P = (i64, i64);

#[derive(Debug, Clone)]
struct Curve {
    ctrl: P,
    to: P,
    line: bool,
}

#[derive(Debug, Clone)]
struct Outline {
    start: P,
    curves: Vec<Curve>,
    /// The fill of its face (its place in [`Styles`] + 1; 0: none).
    fill: u32,
    /// The stroke along it (the same).
    stroke: u32,
    kind: Kind,
}

/// What an outline goes around.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A face, or a closed stroke by itself.
    Face,
    /// A hole in a face of its fill.
    Hole,
    /// What is inside such a hole.
    Inside,
    /// Nothing: an open stroke.
    Open,
}

/// The vertices of a frame's filled outlines (twips), where shape hints snap.
pub(crate) fn outline_vertices(f: &Frame) -> Vec<(i64, i64)> {
    outlines(&frame_map(f, &mut Styles::default()))
        .iter()
        .flat_map(|o| std::iter::once(o.start).chain(o.curves.iter().map(|c| c.to)))
        .collect()
}

/// How far `p` (twips) is from the nearest outline of a frame's filled shapes.
pub(crate) fn outline_distance(f: &Frame, p: (i64, i64)) -> Option<f64> {
    outlines(&frame_map(f, &mut Styles::default()))
        .iter()
        .map(|o| {
            crate::morph_hints::distance(
                &(
                    o.start,
                    o.curves.iter().map(|c| (c.ctrl, c.to, c.line)).collect(),
                ),
                p,
            )
        })
        .min_by(f64::total_cmp)
}

/// The bounds of a frame's raw shapes (twips: x min, y min, x max, y max).
pub(crate) fn frame_bounds(f: &Frame) -> Option<(i64, i64, i64, i64)> {
    let map = frame_map(f, &mut Styles::default());
    let mut b: Option<(i64, i64, i64, i64)> = None;
    for e in &map.edges {
        let s = e.seg;
        for p in [s.from, s.to] {
            let (x, y) = twips(p);
            b = Some(match b {
                None => (x, y, x, y),
                Some(o) => (o.0.min(x), o.1.min(y), o.2.max(x), o.3.max(y)),
            });
        }
    }
    b
}

/// The outlines of a map's faces and closed strokes.
fn outlines(map: &Map) -> Vec<Outline> {
    let faces = map.faces();
    let around = map.face_of(&faces);
    let right = |c: &ide_geom::map::Cycle| c.halves.first().map_or(0, |&h| map.right_fill(h));
    let outline = |halves: &[Half], fill: u32, kind: Kind| -> Outline {
        let segs: Vec<Seg> = halves.iter().map(|h| map.seg(*h)).collect();
        // From the left-most, then top-most vertex (all the corpus's morphs).
        let k = (0..segs.len())
            .min_by_key(|&i| twips(segs[i].from))
            .unwrap_or(0);
        let curves = segs[k..]
            .iter()
            .chain(&segs[..k])
            .map(|s| {
                let (a, b) = (twips(s.from), twips(s.to));
                Curve {
                    ctrl: s
                        .ctrl
                        .map_or((half_up(a.0 + b.0), half_up(a.1 + b.1)), twips),
                    to: b,
                    line: s.ctrl.is_none(),
                }
            })
            .collect();
        let first = map.edges[halves[0].edge].stroke;
        Outline {
            start: twips(segs[k].from),
            curves,
            fill,
            // The stroke all its edges have: one stroked in part has none (half_stroke).
            stroke: if halves.iter().all(|h| map.edges[h.edge].stroke == first) {
                first
            } else {
                0
            },
            kind,
        }
    };
    // The components that are holes in a filled face.
    let holes: Vec<usize> = faces
        .cycles
        .iter()
        .zip(&around)
        .filter(|(c, f)| c.area2 < 0.0 && f.is_some_and(|f| right(&faces.cycles[f]) != 0))
        .map(|(c, _)| c.component)
        .collect();
    let mut out: Vec<Vec<Outline>> = Vec::new();
    for (i, c) in faces.cycles.iter().enumerate() {
        let fill = right(c);
        // Empty ones count where they are holes of filled ones; strokes by themselves are
        // `stroke_paths`.
        let drawn = fill != 0 || c.halves.iter().any(|h| map.right_fill(h.twin()) != 0);
        if c.area2 <= 0.0 || !drawn {
            continue;
        }
        let kind = if holes.contains(&c.component) {
            Kind::Inside
        } else {
            Kind::Face
        };
        let mut inner: Vec<Outline> = Vec::new();
        for (h, f) in faces.cycles.iter().zip(&around) {
            if fill != 0 && h.area2 < 0.0 && *f == Some(i) {
                let back: Vec<Half> = h.halves.iter().rev().map(|h| h.twin()).collect();
                inner.push(outline(&back, fill, Kind::Hole));
            }
        }
        inner.sort_by_key(|o| o.start);
        inner.insert(0, outline(&c.halves, fill, kind));
        out.push(inner);
    }
    out.extend(
        stroke_paths(map)
            .into_iter()
            .filter(|o| o.kind == Kind::Face)
            .map(|o| vec![o]),
    );
    // Left to right, then top to bottom, by their starts (st_two_shapes).
    out.sort_by_key(|o| o[0].start);
    out.into_iter().flatten().collect()
}

/// A frame's strokes with no fill on either side, as paths (st_line): edges chained end to end,
/// each path from its left-most, then top-most end (a closed one from that vertex).
fn stroke_paths(map: &Map) -> Vec<Outline> {
    let mut left: Vec<usize> = (0..map.edges.len())
        .filter(|&i| {
            let e = &map.edges[i];
            e.stroke != 0 && e.fill0 == 0 && e.fill1 == 0
        })
        .collect();
    let ends = |i: usize| (twips(map.edges[i].seg.from), twips(map.edges[i].seg.to));
    let mut out = Vec::new();
    while !left.is_empty() {
        // The edges of the first one's stroke that hang together with it.
        let stroke = map.edges[left[0]].stroke;
        let mut points = vec![ends(left[0]).0, ends(left[0]).1];
        let mut net = vec![left[0]];
        let mut k = 0;
        while k < points.len() {
            for &i in &left {
                let (a, b) = ends(i);
                if map.edges[i].stroke == stroke
                    && (a == points[k] || b == points[k])
                    && !net.contains(&i)
                {
                    net.push(i);
                    points.extend(
                        [a, b]
                            .iter()
                            .filter(|p| !points.contains(p))
                            .copied()
                            .collect::<Vec<_>>(),
                    );
                }
            }
            k += 1;
        }
        // Where to start: an end only one edge meets (an open path), the left-most, top-most.
        let degree = |p: P, left: &[usize]| {
            left.iter()
                .filter(|&&i| {
                    let (a, b) = ends(i);
                    a == p || b == p
                })
                .count()
        };
        let mut cands = points;
        cands.sort();
        let start = cands
            .iter()
            .copied()
            .find(|&p| degree(p, &net) == 1)
            .unwrap_or(cands[0]);
        let mut at = start;
        let mut curves = Vec::new();
        while let Some(k) = left.iter().position(|&i| {
            let (a, b) = ends(i);
            (a == at || b == at) && map.edges[i].stroke == stroke
        }) {
            let i = left.remove(k);
            let s = map.edges[i].seg;
            let s = if twips(s.from) == at { s } else { s.reversed() };
            let (a, b) = (twips(s.from), twips(s.to));
            curves.push(Curve {
                ctrl: s
                    .ctrl
                    .map_or((half_up(a.0 + b.0), half_up(a.1 + b.1)), twips),
                to: b,
                line: s.ctrl.is_none(),
            });
            at = b;
            if at == start {
                break;
            }
        }
        if curves.is_empty() {
            break;
        }
        // A closed one runs clockwise on the stage (corpus traffic's shines).
        if at == start {
            let mut from = start;
            let mut area = 0i64;
            for c in &curves {
                area += from.0 * c.to.1 - c.to.0 * from.1;
                from = c.to;
            }
            if area < 0 {
                let mut rev = Vec::with_capacity(curves.len());
                let mut ends: Vec<P> = vec![start];
                ends.extend(curves.iter().map(|c| c.to));
                for (i, c) in curves.iter().enumerate().rev() {
                    rev.push(Curve {
                        ctrl: c.ctrl,
                        to: ends[i],
                        line: c.line,
                    });
                }
                curves = rev;
            }
        }
        out.push(Outline {
            start,
            curves,
            fill: 0,
            stroke,
            kind: if at == start { Kind::Face } else { Kind::Open },
        });
    }
    // Left to right; at the same place as they are in the shape (line_two).
    out.sort_by_key(|o: &Outline| o.start.0);
    out
}

/// Half of `v`, halves rounded up.
fn half_up(v: i64) -> i64 {
    (v + 1).div_euclid(2)
}

/// Halves the longest curves of `o` until it has `n`.
fn grow(o: &mut Outline, n: usize) {
    while o.curves.len() < n && !o.curves.is_empty() {
        let mut from = o.start;
        let mut best = (0, -1i64);
        for (i, c) in o.curves.iter().enumerate() {
            let d = (c.to.0 - from.0).pow(2) + (c.to.1 - from.1).pow(2);
            if d > best.1 {
                best = (i, d);
            }
            from = c.to;
        }
        let i = best.0;
        let from = if i == 0 { o.start } else { o.curves[i - 1].to };
        let c = o.curves[i].clone();
        let mid = |a: P, b: P| ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
        let (first, second) = if c.line {
            let m = mid(from, c.to);
            (
                Curve {
                    ctrl: mid(from, m),
                    to: m,
                    line: true,
                },
                Curve {
                    ctrl: mid(m, c.to),
                    to: c.to,
                    line: true,
                },
            )
        } else {
            let (c0, c1) = (mid(from, c.ctrl), mid(c.ctrl, c.to));
            let m = mid(c0, c1);
            (
                Curve {
                    ctrl: c0,
                    to: m,
                    line: false,
                },
                Curve {
                    ctrl: c1,
                    to: c.to,
                    line: false,
                },
            )
        };
        o.curves[i] = first;
        o.curves.insert(i + 1, second);
    }
}

use ide_xfl::edges::morph_number as number;

/// A point attribute, left out at the origin.
fn point(e: &mut Element, name: &str, p: P) {
    if p != (0, 0) {
        e.set_attr(name, format!("{}, {}", number(p.0), number(p.1)));
    }
}

/// The `<MorphShape>` from keyframe `a`'s shapes to keyframe `b`'s; `angular` for an
/// angular blend. Without segments when one of them has no shapes.
pub fn morph_shape(a: &Frame, b: &Frame, angular: bool) -> Element {
    let mut styles = Styles::default();
    let (ma, mb) = (frame_map(a, &mut styles), frame_map(b, &mut styles));
    let list = |m: &Map| {
        let mut all = outlines(m);
        all.extend(stroke_paths(m).into_iter().filter(|o| o.kind == Kind::Open));
        all
    };
    let (mut oa, mut ob) = (list(&ma), list(&mb));
    if oa.is_empty() || ob.is_empty() {
        oa.clear();
        ob.clear();
    }
    let n = oa.len().max(ob.len());
    for v in [&mut oa, &mut ob] {
        while v.len() < n
            && let Some(last) = v.last().cloned()
        {
            v.push(last);
        }
    }
    // Shape hints: each to the start outline nearest its start point (`morph_hints`).
    let hints = a.shape_hints();
    let as_curves = |o: &Outline| -> crate::morph_hints::Curves {
        (
            o.start,
            o.curves.iter().map(|c| (c.ctrl, c.to, c.line)).collect(),
        )
    };
    let mut by_outline: Vec<Vec<crate::morph_hints::HintPair>> = vec![Vec::new(); oa.len()];
    for h in &hints {
        let near = oa
            .iter()
            .min_by(|x, y| {
                let d = |o| crate::morph_hints::distance(&as_curves(o), h.start);
                d(x).total_cmp(&d(y))
            })
            .map(as_curves);
        // (The inside of a hole has the hole's outline.)
        for (o, to) in oa.iter().zip(&mut by_outline) {
            if Some(as_curves(o)) == near {
                to.push((h.start, h.end));
            }
        }
    }
    let mut segments = Element::new("morphSegments");
    let pair = |x: &mut Outline, y: &mut Outline, hints: &[crate::morph_hints::HintPair]| {
        // Hints, or outlines with different numbers of curves: matched by length
        // (`morph_hints`); the same number pair one to one.
        let paired = if hints.is_empty() && x.curves.len() == y.curves.len() {
            None
        } else {
            crate::morph_hints::hinted(&as_curves(x), &as_curves(y), hints)
        };
        if let Some((cx, cy)) = paired {
            let back = |o: &mut Outline, c: crate::morph_hints::Curves| {
                o.start = c.0;
                o.curves =
                    c.1.into_iter()
                        .map(|(ctrl, to, line)| Curve { ctrl, to, line })
                        .collect();
            };
            back(x, cx);
            back(y, cy);
        } else {
            let n = x.curves.len().max(y.curves.len());
            grow(x, n);
            grow(y, n);
        }
    };
    // One segment: the pair's curves, with fills (a filled outline) or without (a stroke).
    let (mut fills_met, mut strokes_met) = (Vec::new(), Vec::new());
    let mut segment = |x: &Outline, y: &Outline, fills: bool| {
        // No stroke is a style of its own too (stroke_none, none_stroke: 0 and 1;
        // rect_and_line).
        let strokes = (
            intern(&mut strokes_met, &x.stroke) - 1,
            intern(&mut strokes_met, &y.stroke) - 1,
        );
        let mut seg = Element::new("MorphSegment");
        point(&mut seg, "startPointA", x.start);
        point(&mut seg, "startPointB", y.start);
        seg.set_attr("strokeIndex1", strokes.0.to_string());
        seg.set_attr("strokeIndex2", strokes.1.to_string());
        if fills {
            for (k, f) in [("fillIndex1", x.fill), ("fillIndex2", y.fill)] {
                if f != 0 {
                    let i = intern(&mut fills_met, &f) - 1;
                    seg.set_attr(k, i.to_string());
                }
            }
        }
        for (ca, cb) in x.curves.iter().zip(&y.curves) {
            let mut c = Element::new("MorphCurves");
            point(&mut c, "controlPointA", ca.ctrl);
            point(&mut c, "anchorPointA", ca.to);
            point(&mut c, "controlPointB", cb.ctrl);
            point(&mut c, "anchorPointB", cb.to);
            if ca.line && cb.line {
                c.set_attr("isLine", "true");
            }
            seg.children.push(Node::Element(c));
        }
        Node::Element(seg)
    };
    for (k, (mut x, mut y)) in oa.into_iter().zip(ob).enumerate() {
        pair(&mut x, &mut y, &by_outline[k]);
        if (x.stroke != 0 || y.stroke != 0) && (x.kind, y.kind) != (Kind::Hole, Kind::Hole) {
            segments.children.push(segment(&x, &y, false));
        }
        let alone = (x.kind, y.kind) == (Kind::Face, Kind::Face);
        if x.fill == 0 && y.fill == 0 && !alone {
            continue;
        }
        if x.kind == Kind::Open || y.kind == Kind::Open {
            for o in [&mut x, &mut y] {
                let end = o.curves.last().map_or(o.start, |c| c.to);
                o.curves.push(Curve {
                    ctrl: end,
                    to: o.start,
                    line: true,
                });
            }
        }
        segments.children.push(segment(&x, &y, true));
    }
    let mut m = Element::new("MorphShape");
    if angular {
        m.set_attr("mappingType", "angular vertex");
    }
    m.children.push(Node::Element(segments));
    m.children
        .push(Node::Element(Element::new("morphHintsList")));
    m
}

/// Sets `mappingType` on a keyframe's morph for its blend.
pub fn set_blend(f: &mut Frame) {
    let angular = f.shape_tween_blend.as_deref() == Some("angular");
    if let Some(m) = &mut f.morph_shape {
        m.attrs.retain(|(k, _)| k != "mappingType");
        if angular {
            m.attrs
                .insert(0, ("mappingType".into(), "angular vertex".into()));
        }
    }
}

/// The shape tweens an edit changed (a keyframe's or its next keyframe's elements are not
/// what they were), paired again: one `SetLayers` per timeline that needs it. The others keep
/// their stored morph.
pub fn refresh(old: &ide_model::Document, new: &ide_model::Document) -> Vec<crate::Command> {
    use ide_model::TimelineRef;
    let mut refs: Vec<TimelineRef> = (0..new.scenes().count()).map(TimelineRef::Scene).collect();
    refs.extend(
        (new.symbols.iter())
            // One the edit didn't touch is the same as before.
            .filter(|(k, f)| !(old.symbols.get(*k)).is_some_and(|o| ide_model::Shared::same(o, f)))
            .filter_map(|(_, f)| f.item.name.clone())
            .map(TimelineRef::Symbol),
    );
    let mut out = Vec::new();
    for r in refs {
        let Some(layers) = new.timeline(&r).and_then(|t| t.layers.as_ref()) else {
            continue;
        };
        let before = old.timeline(&r).and_then(|t| t.layers.as_ref());
        // (layer, keyframe, new morph) for each tween to change; references only until then.
        let mut redo: Vec<(usize, usize, Option<Element>)> = Vec::new();
        for (li, l) in layers.iter().enumerate() {
            let Some(frames) = l.frames.as_ref() else {
                continue;
            };
            if !frames
                .iter()
                .any(|f| f.tween_type.as_deref() == Some("shape"))
            {
                continue;
            }
            let list: Vec<&Frame> = frames.iter().collect();
            let old_list: Vec<&Frame> = before
                .and_then(|ls| ls.iter().nth(li))
                .and_then(|l| l.frames.as_ref())
                .map(|f| f.iter().collect())
                .unwrap_or_default();
            let same = |k: usize| {
                old_list
                    .get(k)
                    .zip(list.get(k))
                    .is_some_and(|(a, b)| a.index == b.index && a.elements == b.elements)
            };
            for (k, f) in list.iter().enumerate() {
                if f.tween_type.as_deref() != Some("shape") || k + 1 >= list.len() {
                    continue;
                }
                if same(k) && same(k + 1) {
                    continue;
                }
                let angular = f.shape_tween_blend.as_deref() == Some("angular");
                let m = Some(morph_shape(f, list[k + 1], angular));
                if m != f.morph_shape {
                    redo.push((li, k, m));
                }
            }
        }
        if redo.is_empty() {
            continue;
        }
        let mut next = layers.clone();
        for (li, k, m) in redo {
            if let Some(f) = next
                .iter_mut()
                .nth(li)
                .and_then(|l| l.frames.as_mut())
                .and_then(|fr| fr.iter_mut().nth(k))
            {
                f.morph_shape = m;
            }
        }
        out.push(crate::Command::SetLayers {
            timeline: r,
            layers: Some(next),
        });
    }
    out
}
