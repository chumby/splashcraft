//! Shape geometry for JSFL (J3, PLAN §12a): a shape's planar map as `Vertex`, `Edge`,
//! `HalfEdge` and `Contour` objects, in pixels in the shape's own coordinates, and the
//! edits `beginEdit`/`endEdit` bracket (`edge.setControl`, `edge.splitEdge`,
//! `vertex.setLocation`, `shape.deleteEdge`) on the map.
//!
//! Layout as legacy 5.5 reports it for a filled rectangle: one vertex per corner, an edge per side
//! (a straight edge's middle control point at its midpoint, `isLine` 1), and two contours: the
//! outside (`interior` false, `orientation` 1) and the filled face (`interior` true, `orientation`
//! -1, its fill).
//!
//! Half-edges as legacy 5.5 links them: an edge's half 0 runs along it and half 1 against; a half's
//! vertex is where it ends (its head); a vertex's half leaves it; `getNext` follows the walk, a
//! face on the walk's left (so each contour is a traced cycle of ours, which has its face on the
//! right, reversed). Ids are `2 × edge + index` (legacy 5.5's are addresses). Edge, vertex and
//! contour order are ours: legacy 5.5 lists them in an order of its own.
//!
//! Edits as legacy 5.5 makes them: `setControl(0 | 2)` moves the vertex (every edge at it follows;
//! lines stay lines); `setControl(1)` bends a curve and leaves a line alone; `splitEdge` makes two
//! curves (a line's halves with their midpoints as controls); `deleteEdge` collapses the edge to
//! the midpoint of its ends, the faces kept.

use std::collections::HashMap;

use ide_geom::map::{Half, Map};
use ide_geom::seg::{Pt, Seg};
use ide_model::style::{Fill, Stroke};
use serde_json::{Value, json};

/// Map units (1/256 twip) as pixels.
fn px(v: i64) -> f64 {
    v as f64 / (20 * ide_geom::seg::PER_TWIP) as f64
}

fn color(c: Option<&str>, alpha: Option<f64>) -> String {
    let mut s = c.unwrap_or("#000000").to_ascii_lowercase();
    if let Some(a) = alpha.filter(|a| *a < 1.0) {
        s.push_str(&format!(
            "{:02x}",
            (a * 255.0).round().clamp(0.0, 255.0) as u8
        ));
    }
    s
}

/// A `Fill` object as legacy 5.5 reports it.
pub fn fill_json(f: Option<&Fill>) -> Value {
    let zero = json!({"a": 0, "b": 0, "c": 0, "d": 0, "tx": 0, "ty": 0});
    let matrix = |m: Option<&ide_model::geom::Matrix>| {
        m.map_or(zero.clone(), |m| {
            let [a, b, c, d, tx, ty] = m.held();
            let (tx, ty) = (
                crate::snapshot::legacy_tx(tx),
                crate::snapshot::legacy_tx(ty),
            );
            json!({"a": a, "b": b, "c": c, "d": d, "tx": tx, "ty": ty})
        })
    };
    match f {
        None => json!({"style": "noFill"}),
        Some(Fill::Solid(s)) => json!({
            "style": "solid",
            "color": color(s.color.as_deref(), s.alpha),
            "matrix": zero,
        }),
        Some(Fill::Gradient(g)) => {
            let radial = g.kind == "RadialGradient";
            let entries: Vec<_> = g.entries.iter().collect();
            json!({
                "style": if radial { "radialGradient" } else { "linearGradient" },
                "color": "#00000000",
                "overflow": match g.spread_method.as_deref() {
                    Some("reflect") => "Reflect",
                    Some("repeat") => "Repeat",
                    _ => "Extend",
                },
                "focalPoint": (g.focal_point_ratio.unwrap_or(0.0) * 255.0).round(),
                "linearRGB": g.interpolation_method.as_deref() == Some("linearRGB"),
                "colorArray": entries.iter().map(|e| color(e.color.as_deref(), e.alpha)).collect::<Vec<_>>(),
                "posArray": entries.iter().map(|e| (e.ratio.unwrap_or(0.0) * 255.0).round()).collect::<Vec<_>>(),
                "matrix": matrix(g.matrix.as_ref().and_then(|w| w.get())),
            })
        }
        Some(Fill::Bitmap(b)) => json!({
            "style": "bitmap",
            "bitmapIsClipped": b.bitmap_is_clipped.unwrap_or(false),
            "bitmapPath": b.bitmap_path.clone().unwrap_or_default(),
            "matrix": matrix(b.matrix.as_ref().and_then(|w| w.get())),
        }),
    }
}

/// A `Stroke` object as legacy 5.5 reports it.
pub fn stroke_json(s: Option<&Stroke>) -> Value {
    let Some(s) = s else {
        return json!({"style": "noStroke"});
    };
    let fill = s.fill.as_ref().and_then(|w| w.get());
    let c = match fill {
        Some(Fill::Solid(c)) => color(c.color.as_deref(), c.alpha),
        _ => "#000000".into(),
    };
    let mut out = json!({
        "style": "solid",
        // A hairline reports one twip.
        "thickness": if s.solid_style.as_deref() == Some("hairline") { 0.05 } else { s.weight.unwrap_or(1.0) },
        "color": c,
        "breakAtCorners": s.extra.attrs.iter().any(|(k, v)| k == "sharpCorners" && v == "true"),
        "capType": s.caps.clone().unwrap_or_else(|| "round".into()),
        "joinType": s.joints.clone().unwrap_or_else(|| "round".into()),
        "miterLimit": s.miter_limit.unwrap_or(3.0),
        "scaleType": s.scale_mode.clone().unwrap_or_else(|| "none".into()),
        "strokeHinting": s.pixel_hinting.unwrap_or(false),
        "shapeFill": fill_json(fill),
    });
    if let Some(st) = ide_geom::xfl::PenStyle::of(s) {
        style_json(&mut out, &st);
    }
    out
}

/// A styled stroke's `style` and settings on a JSFL stroke object (numbers for `dash1`,
/// `dash2` and `dotSpace`).
pub fn style_json(out: &mut Value, st: &ide_geom::xfl::PenStyle) {
    let (name, vals) = st.jsfl();
    out["style"] = json!(name);
    for (k, v) in vals {
        out[k] = match v.parse::<f64>() {
            Ok(n) if matches!(k, "dash1" | "dash2" | "dotSpace") => json!(n),
            _ => json!(v),
        };
    }
    out["breakAtCorners"] = json!(st.sharp_corners);
}

/// The control points of a segment (a straight one's middle at its midpoint), in pixels.
/// `shape.getCubicSegmentPoints`: the edge as a cubic, legacy 5.5's way: a line's ends each twice,
/// a curve raised to a cubic (controls two thirds of the way to its control point), to the twip.
fn cubic(s: &Seg) -> Value {
    let t = ide_geom::seg::PER_TWIP as f64;
    let tw = |v: f64| px(((v / t).round() * t) as i64);
    let pt = |x: f64, y: f64| json!({"x": tw(x), "y": tw(y)});
    let (a, b) = (s.from, s.to);
    let (ax, ay, bx, by) = (a.x as f64, a.y as f64, b.x as f64, b.y as f64);
    match s.ctrl {
        None => json!([pt(ax, ay), pt(ax, ay), pt(bx, by), pt(bx, by)]),
        Some(c) => {
            let (cx, cy) = (c.x as f64, c.y as f64);
            json!([
                pt(ax, ay),
                pt(ax + 2.0 * (cx - ax) / 3.0, ay + 2.0 * (cy - ay) / 3.0),
                pt(bx + 2.0 * (cx - bx) / 3.0, by + 2.0 * (cy - by) / 3.0),
                pt(bx, by),
            ])
        }
    }
}

fn controls(s: &Seg) -> [(f64, f64); 3] {
    let c = s.ctrl.unwrap_or(Pt {
        x: (s.from.x + s.to.x) / 2,
        y: (s.from.y + s.to.y) / 2,
    });
    [
        (px(s.from.x), px(s.from.y)),
        (px(c.x), px(c.y)),
        (px(s.to.x), px(s.to.y)),
    ]
}

/// The half's id: edge `e`'s halves are `2e` (along it) and `2e + 1` (against).
fn hid(h: Half) -> usize {
    h.edge * 2 + usize::from(!h.fwd)
}

/// Shapes' geometry as JSFL data: `vertices`, `edges`, `halfEdges` and `contours`, linked
/// by index (the prelude makes objects of them). Several shapes (a group's) are one map,
/// their style indices kept apart.
pub fn of_shapes<S: std::borrow::Borrow<ide_model::Shape>>(shapes: &[S]) -> Value {
    let mut map = Map { edges: Vec::new() };
    let mut fills: HashMap<u32, &Fill> = HashMap::new();
    let mut strokes: HashMap<u32, &Stroke> = HashMap::new();
    let mut base = 0u32;
    for shape in shapes {
        let shape = shape.borrow();
        let mut top = 0;
        for f in shape.fills.iter().flat_map(|l| l.iter()) {
            if let (Some(i), Some(fill)) = (f.index, f.fill.as_ref()) {
                fills.insert(base + i, fill);
                top = top.max(i);
            }
        }
        for s in shape.strokes.iter().flat_map(|l| l.iter()) {
            if let (Some(i), Some(st)) = (s.index, s.stroke.as_ref()) {
                strokes.insert(base + i, st);
                top = top.max(i);
            }
        }
        let shift = |i: u32| if i == 0 { 0 } else { base + i };
        for mut e in ide_geom::xfl::from_shape(shape).edges {
            e.fill0 = shift(e.fill0);
            e.fill1 = shift(e.fill1);
            e.stroke = shift(e.stroke);
            map.edges.push(e);
        }
        base += top;
    }
    of_map(&map, &|i| fills.get(&i).copied(), &|i| {
        strokes.get(&i).copied()
    })
}

fn of_map<'a>(
    map: &Map,
    fill: &dyn Fn(u32) -> Option<&'a Fill>,
    stroke: &dyn Fn(u32) -> Option<&'a Stroke>,
) -> Value {
    // Vertices in order of first appearance.
    let mut vertex_of: HashMap<Pt, usize> = HashMap::new();
    let mut vertices: Vec<(Pt, usize)> = Vec::new();
    for (i, e) in map.edges.iter().enumerate() {
        for (p, h) in [(e.seg.from, 2 * i), (e.seg.to, 2 * i + 1)] {
            vertex_of.entry(p).or_insert_with(|| {
                vertices.push((p, h));
                vertices.len() - 1
            });
        }
    }
    // Next and previous halves around each contour: a traced cycle walked backwards.
    let mut faces = map.faces();
    // Each component's outside first, then its faces (as legacy 5.5 lists contours).
    let mut first: HashMap<usize, usize> = HashMap::new();
    for (i, c) in faces.cycles.iter().enumerate() {
        first.entry(c.component).or_insert(i);
    }
    faces
        .cycles
        .sort_by_key(|c| (first[&c.component], c.area2 >= 0.0));
    let n = map.edges.len() * 2;
    let (mut next, mut prev, mut contour_of) = (
        vec![usize::MAX; n],
        vec![usize::MAX; n],
        vec![usize::MAX; n],
    );
    let walks: Vec<Vec<Half>> = faces
        .cycles
        .iter()
        .map(|c| c.halves.iter().rev().map(|h| h.twin()).collect())
        .collect();
    for (ci, w) in walks.iter().enumerate() {
        let k = w.len();
        for (j, h) in w.iter().enumerate() {
            let a = hid(*h);
            next[a] = hid(w[(j + 1) % k]);
            prev[a] = hid(w[(j + k - 1) % k]);
            contour_of[a] = ci;
        }
    }
    let opt = |v: usize| {
        if v == usize::MAX {
            Value::Null
        } else {
            json!(v)
        }
    };
    let edges: Vec<Value> = map
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let p = controls(&e.seg);
            json!({
                "id": i,
                "isLine": u8::from(e.seg.ctrl.is_none()),
                "__p": p.iter().map(|q| json!([q.0, q.1])).collect::<Vec<_>>(),
                "__halfEdges": [2 * i, 2 * i + 1],
                "stroke": stroke_json(stroke(e.stroke)),
                // Each edge is a cubic segment (legacy 5.5 numbers them in edge order).
                "cubicSegmentIndex": i,
            })
        })
        .collect();
    let half_edges: Vec<Value> = (0..n)
        .map(|h| {
            let e = &map.edges[h / 2];
            // A half's vertex is where it ends.
            let at = if h % 2 == 0 { e.seg.to } else { e.seg.from };
            json!({
                "id": h,
                "index": h % 2,
                "__edge": h / 2,
                "__vertex": vertex_of[&at],
                "__next": opt(next[h]),
                "__prev": opt(prev[h]),
                "__opposite": h ^ 1,
                "__contour": opt(contour_of[h]),
            })
        })
        .collect();
    let contours: Vec<Value> = faces
        .cycles
        .iter()
        .zip(&walks)
        .map(|(c, w)| {
            // Orientation: -1 round a face (interior), 1 round the outside, 0 for a walk that
            // encloses nothing (open lines, each edge walked both ways).
            let f = c.halves.first().map_or(0, |h| map.right_fill(*h));
            let open = c
                .halves
                .iter()
                .all(|h| c.halves.contains(&Half { fwd: !h.fwd, ..*h }));
            let interior = !open && c.area2 > 0.0;
            json!({
                "interior": interior,
                "orientation": if open { 0 } else if interior { -1 } else { 1 },
                // The area round it, for the outside of a hole's outline too ("hollow").
                "fill": if interior || (!open && f != 0) {
                    fill_json(fill(f))
                } else {
                    json!({"style": "noFill"})
                },
                "__halfEdge": opt(w.first().map_or(usize::MAX, |h| hid(*h))),
            })
        })
        .collect();
    json!({
        "vertices": vertices.iter().map(|(p, h)| json!({"x": px(p.x), "y": px(p.y), "__halfEdge": h})).collect::<Vec<_>>(),
        "edges": edges,
        "__cubics": map.edges.iter().map(|e| cubic(&e.seg)).collect::<Vec<_>>(),
        "__halfEdges": half_edges,
        "contours": contours,
    })
}

/// The element a snapshot's `__shape` locator names: `[{scene: i} | {symbol: name}, layer,
/// keyframe, element item, group member items…]` (item indices count every stored item, as
/// `ElementPath`s do).
pub fn path_of(loc: &[Value]) -> Option<ide_command::ElementPath> {
    let (key, rest) = loc.split_first()?;
    let timeline = if let Some(i) = key.get("scene").and_then(Value::as_u64) {
        ide_model::TimelineRef::Scene(i as usize)
    } else {
        ide_model::TimelineRef::Symbol(key.get("symbol")?.as_str()?.to_owned())
    };
    let ix: Vec<usize> = rest
        .iter()
        .map(|v| v.as_u64().map(|i| i as usize))
        .collect::<Option<_>>()?;
    let [layer, keyframe, element @ ..] = ix.as_slice() else {
        return None;
    };
    (!element.is_empty()).then(|| ide_command::ElementPath {
        timeline,
        layer: *layer,
        keyframe: *keyframe,
        element: element.to_vec(),
    })
}

/// The shapes whose geometry a locator names. A shape is itself; a group is its raw-shape members,
/// as legacy 5.5 reports a group's geometry; a primitive is what Break Apart makes of it, in its
/// own space.
pub fn locate<'a>(
    doc: &'a ide_model::Document,
    loc: &[Value],
) -> Option<Vec<std::borrow::Cow<'a, ide_model::Shape>>> {
    use ide_model::PageElement;
    use std::borrow::Cow;
    match ide_command::element(doc, &path_of(loc)?)? {
        PageElement::Shape(s) => Some(vec![Cow::Borrowed(s)]),
        PageElement::Primitive(p) => Some(vec![Cow::Owned(ide_geom::primitive::shape(p))]),
        PageElement::Group(g) => Some(
            g.members
                .iter()
                .flat_map(|l| l.iter())
                .filter_map(|m| match m {
                    PageElement::Shape(s) if s.is_drawing_object != Some(true) => {
                        Some(Cow::Borrowed(s))
                    }
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    }
}

/// Pixels as map units, on the twip grid.
fn pt(x: f64, y: f64) -> Pt {
    let u = (20 * ide_geom::seg::PER_TWIP) as f64;
    Pt::snapped(x * u, y * u)
}

fn mid(a: Pt, b: Pt) -> Pt {
    Pt::new((a.x + b.x).div_euclid(2), (a.y + b.y).div_euclid(2))
}

/// `seg` split at `t` (de Casteljau), the split point on the twip grid. A line's halves are curves,
/// their midpoints their controls, as legacy 5.5 splits one.
fn split(seg: Seg, t: f64) -> (Seg, Seg) {
    let (x, y) = seg.eval(t);
    let m = Pt::snapped(x, y);
    match seg.ctrl {
        None => (
            Seg::quad(seg.from, mid(seg.from, m), m),
            Seg::quad(m, mid(m, seg.to), seg.to),
        ),
        Some(c) => {
            let lerp = |a: Pt, b: Pt| {
                let (ax, ay) = a.f();
                let (bx, by) = b.f();
                Pt::new(
                    (ax + (bx - ax) * t).round() as i64,
                    (ay + (by - ay) * t).round() as i64,
                )
            };
            (
                Seg::quad(seg.from, lerp(seg.from, c), m),
                Seg::quad(m, lerp(c, seg.to), seg.to),
            )
        }
    }
}

/// The shape at `loc` with the edits a `beginEdit`…`endEdit` session made, as a command;
/// `None` when nothing changes. Each edit is `[op, …]`, edges by the ids the session read:
/// `["setControl", edge, i, x, y]`, `["splitEdge", edge, t]`, `["setLocation", x0, y0, x,
/// y]` (a vertex, by where it was) and `["deleteEdge", edge]`. A group's single raw shape is
/// edited in its place.
pub fn edit(
    doc: &ide_model::Document,
    loc: &[Value],
    edits: &[Value],
) -> Result<Option<ide_command::Command>, String> {
    use ide_model::PageElement;
    let mut path = path_of(loc).ok_or("no such shape")?;
    let mut shape = match ide_command::element(doc, &path).ok_or("no such shape")? {
        PageElement::Shape(s) => s.clone(),
        PageElement::Group(g) => {
            let raw: Vec<(usize, &ide_model::Shape)> = g
                .members
                .iter()
                .flat_map(|l| l.items.iter().enumerate())
                .filter_map(|(k, it)| match it {
                    ide_model::Item::Typed(PageElement::Shape(s))
                        if s.is_drawing_object != Some(true) =>
                    {
                        Some((k, s))
                    }
                    _ => None,
                })
                .collect();
            let [(k, s)] = raw.as_slice() else {
                return Err("a group's shapes can be edited one at a time".into());
            };
            path.element.push(*k);
            (*s).clone()
        }
        _ => return Err("not a shape".into()),
    };
    let map = ide_geom::xfl::from_shape(&shape);
    let mut segs: Vec<Seg> = map.edges.iter().map(|e| e.seg).collect();
    let mut added: Vec<ide_geom::map::Edge> = Vec::new();
    // Moves the vertex at `from` (each edge ending there follows).
    fn move_vertex<'s>(all: impl Iterator<Item = &'s mut Seg>, from: Pt, to: Pt) {
        for s in all {
            if s.from == from {
                s.from = to;
            }
            if s.to == from {
                s.to = to;
            }
        }
    }
    for e in edits {
        let a = e.as_array().map(Vec::as_slice).unwrap_or_default();
        let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        let edge = |i: usize| {
            a.get(i)
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .filter(|&v| v < segs.len())
        };
        match a.first().and_then(Value::as_str).unwrap_or("") {
            "setControl" => {
                let Some(k) = edge(1) else { continue };
                let p = pt(n(3), n(4));
                let s = segs[k];
                match n(2) as i64 {
                    i @ (0 | 2) => {
                        let at = if i == 0 { s.from } else { s.to };
                        move_vertex(
                            segs.iter_mut().chain(added.iter_mut().map(|e| &mut e.seg)),
                            at,
                            p,
                        );
                    }
                    // A line keeps its middle point.
                    _ => {
                        if s.ctrl.is_some() {
                            segs[k].ctrl = Some(p);
                        }
                    }
                }
            }
            "splitEdge" => {
                let Some(k) = edge(1) else { continue };
                let t = n(2).clamp(0.0, 1.0);
                if t <= 0.0 || t >= 1.0 {
                    continue;
                }
                let (first, second) = split(segs[k], t);
                segs[k] = first;
                added.push(ide_geom::map::Edge {
                    seg: second,
                    ..map.edges[k]
                });
            }
            "setLocation" => {
                let (from, to) = (pt(n(1), n(2)), pt(n(3), n(4)));
                move_vertex(
                    segs.iter_mut().chain(added.iter_mut().map(|e| &mut e.seg)),
                    from,
                    to,
                );
            }
            // The edge's ends meet at their midpoint; the edge goes.
            "deleteEdge" => {
                let Some(k) = edge(1) else { continue };
                let s = segs[k];
                let m = mid(s.from, s.to);
                for end in [s.from, s.to] {
                    move_vertex(
                        segs.iter_mut().chain(added.iter_mut().map(|e| &mut e.seg)),
                        end,
                        m,
                    );
                }
                segs[k] = Seg::line(m, m);
            }
            _ => {}
        }
    }
    let changed: Vec<(usize, Seg)> = segs
        .iter()
        .enumerate()
        .filter(|(i, s)| map.edges[*i].seg != **s)
        .map(|(i, s)| (i, *s))
        .collect();
    if changed.is_empty() && added.is_empty() {
        return Ok(None);
    }
    let new = ide_geom::ops::reshape_with(&map, &changed, &added);
    ide_geom::xfl::store(&mut shape, &new);
    Ok(Some(ide_command::Command::Replace {
        path,
        element: Box::new(PageElement::Shape(shape)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A filled 168 × 30 rectangle as legacy 5.5 reports it (CBSCollegeFootballHeadlines): four
    /// vertices and sides, the outside and the filled face.
    #[test]
    fn a_rectangle_as_legacy() {
        let map = ide_geom::ops::rect(0, 0, 3360, 600, 1, 0);
        let solid = Fill::Solid(ide_model::style::SolidColor {
            color: Some("#999999".into()),
            ..Default::default()
        });
        let g = of_map(&map, &|i| (i == 1).then_some(&solid), &|_| None);
        assert_eq!(g["vertices"].as_array().unwrap().len(), 4);
        let edges = g["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 4);
        for e in edges {
            assert_eq!(e["isLine"], 1);
            let p = e["__p"].as_array().unwrap();
            let mid = |k: usize| (p[0][k].as_f64().unwrap() + p[2][k].as_f64().unwrap()) / 2.0;
            assert_eq!(
                (p[1][0].as_f64().unwrap(), p[1][1].as_f64().unwrap()),
                (mid(0), mid(1))
            );
            assert_eq!(e["stroke"]["style"], "noStroke");
        }
        let contours = g["contours"].as_array().unwrap();
        assert_eq!(contours.len(), 2);
        let inside = contours.iter().find(|c| c["interior"] == true).unwrap();
        assert_eq!(inside["orientation"], -1);
        assert_eq!(inside["fill"]["color"], "#999999");
        let outside = contours.iter().find(|c| c["interior"] == false).unwrap();
        assert_eq!(outside["orientation"], 1);
        // Half-edges link round a contour and to their twins.
        let halves = g["__halfEdges"].as_array().unwrap();
        assert_eq!(halves.len(), 8);
        let mut h = inside["__halfEdge"].as_u64().unwrap() as usize;
        for _ in 0..4 {
            h = halves[h]["__next"].as_u64().unwrap() as usize;
        }
        assert_eq!(
            h,
            inside["__halfEdge"].as_u64().unwrap() as usize,
            "round the face in 4"
        );
        assert_eq!(halves[3]["__opposite"], 2);
    }
}
