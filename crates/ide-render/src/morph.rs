//! Shape tweens: the two keyframes' shapes as one `DefineMorphShape`, drawn as the shape
//! [`at`] the tween's ratio.
//!
//! Legacy 5.5's own correspondence between the two shapes is not documented. In the corpus, the
//! shapes legacy 5.5 publishes as morphs keep the keyframes' edge structure (a rectangle stays four
//! lines, a circle eight curves), so edges are paired in order:
//!
//! - Each style change starts a contour; contours are paired in order. A contour without a
//!   partner collapses to (or grows from) its partner side's first point.
//! - Where two paired contours have different edge counts, the longest edges of the shorter
//!   one are split in half until the counts match.
//! - Fill and line styles are paired by index; when the two kinds differ, both become solid.

use crate::rec::{
    CapStyle, DefineMorphShape, DefineShape, FillStyle, Gradient, GradientRecord,
    InterpolationMode, JoinStyle, LineStyle, Matrix, MorphFillStyle, MorphGradientRecord,
    MorphLineStyle, Rect, Rgba, ShapeFlags, ShapeRecord, ShapeStyles, SpreadMode, StyleChange,
    Twips,
};

type Pt = (i32, i32);

#[derive(Debug, Clone, Copy)]
struct Edge {
    ctrl: Option<Pt>,
    to: Pt,
}

#[derive(Debug, Clone)]
struct Contour {
    style: Option<(Option<u32>, Option<u32>, Option<u32>)>,
    start: Pt,
    edges: Vec<Edge>,
}

/// Splits shape records into contours (absolute twips).
fn contours(records: &[ShapeRecord]) -> Vec<Contour> {
    let mut out: Vec<Contour> = Vec::new();
    let mut pen = (0, 0);
    let mut cur = (Some(0), Some(0), Some(0));
    for r in records {
        match r {
            ShapeRecord::StyleChange(c) => {
                if let Some((x, y)) = c.move_to {
                    pen = (x.0, y.0);
                }
                // Every contour carries its full style, so contours can be reordered or
                // reversed independently.
                cur = (
                    c.fill_style0.or(cur.0),
                    c.fill_style1.or(cur.1),
                    c.line_style.or(cur.2),
                );
                out.push(Contour {
                    style: Some(cur),
                    start: pen,
                    edges: Vec::new(),
                });
            }
            ShapeRecord::StraightEdge { dx, dy } => {
                pen = (pen.0 + dx.0, pen.1 + dy.0);
                if out.is_empty() {
                    out.push(Contour {
                        style: None,
                        start: (0, 0),
                        edges: Vec::new(),
                    });
                }
                if let Some(c) = out.last_mut() {
                    c.edges.push(Edge {
                        ctrl: None,
                        to: pen,
                    });
                }
            }
            ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let c = (pen.0 + control_dx.0, pen.1 + control_dy.0);
                pen = (c.0 + anchor_dx.0, c.1 + anchor_dy.0);
                if out.is_empty() {
                    out.push(Contour {
                        style: None,
                        start: (0, 0),
                        edges: Vec::new(),
                    });
                }
                if let Some(k) = out.last_mut() {
                    k.edges.push(Edge {
                        ctrl: Some(c),
                        to: pen,
                    });
                }
            }
        }
    }
    out.retain(|c| !c.edges.is_empty());
    for c in &mut out {
        canonical(c);
    }
    out
}

/// Puts a closed contour in legacy 5.5's published order: starting at its leftmost (then topmost)
/// vertex and running clockwise on screen; reversing swaps its left and right fills.
fn canonical(c: &mut Contour) {
    let last = c.edges.last().map_or(c.start, |e| e.to);
    if last != c.start || c.edges.len() < 2 {
        return;
    }
    // Vertices v[i] = start of edge i.
    let mut v: Vec<Pt> = Vec::with_capacity(c.edges.len());
    let mut p = c.start;
    for e in &c.edges {
        v.push(p);
        p = e.to;
    }
    // Clockwise on screen (y down) is a positive shoelace sum.
    let area: i64 = c
        .edges
        .iter()
        .zip(&v)
        .map(|(e, a)| {
            let k = e.ctrl.unwrap_or(e.to);
            i64::from(a.0) * i64::from(k.1) - i64::from(k.0) * i64::from(a.1)
                + i64::from(k.0) * i64::from(e.to.1)
                - i64::from(e.to.0) * i64::from(k.1)
        })
        .sum();
    if area < 0 {
        // Reverse: edge i from v[i] to v[i+1] becomes from v[i+1] to v[i].
        let n = c.edges.len();
        let mut rev = Vec::with_capacity(n);
        for i in (0..n).rev() {
            rev.push(Edge {
                ctrl: c.edges[i].ctrl,
                to: v[i],
            });
        }
        c.edges = rev;
        c.start = last;
        v = std::iter::once(c.start)
            .chain(c.edges.iter().map(|e| e.to))
            .take(n)
            .collect();
        if let Some((f0, f1, ln)) = c.style {
            c.style = Some((f1, f0, ln));
        }
    }
    let first = (0..v.len()).min_by_key(|&i| (v[i].0, v[i].1)).unwrap_or(0);
    c.edges.rotate_left(first);
    c.start = v[first];
}

fn mid(a: Pt, b: Pt) -> Pt {
    ((a.0 + b.0) / 2, (a.1 + b.1) / 2)
}

/// Splits the longest edge of `c` in two.
fn split_longest(c: &mut Contour) {
    let mut from = c.start;
    let mut best = (0i64, 0usize, c.start);
    for (i, e) in c.edges.iter().enumerate() {
        let d = i64::from(e.to.0 - from.0).pow(2) + i64::from(e.to.1 - from.1).pow(2);
        if d >= best.0 {
            best = (d, i, from);
        }
        from = e.to;
    }
    let (_, i, a) = best;
    let e = c.edges[i];
    let (first, second) = match e.ctrl {
        None => {
            let m = mid(a, e.to);
            (Edge { ctrl: None, to: m }, e)
        }
        Some(k) => {
            // de Casteljau at t = 1/2.
            let (p, q) = (mid(a, k), mid(k, e.to));
            let m = mid(p, q);
            (
                Edge {
                    ctrl: Some(p),
                    to: m,
                },
                Edge {
                    ctrl: Some(q),
                    to: e.to,
                },
            )
        }
    };
    c.edges[i] = first;
    c.edges.insert(i + 1, second);
}

fn records(c: &Contour, with_style: bool) -> Vec<ShapeRecord> {
    let mut out = vec![ShapeRecord::StyleChange(Box::new(StyleChange {
        move_to: Some((Twips(c.start.0), Twips(c.start.1))),
        fill_style0: c.style.filter(|_| with_style).and_then(|s| s.0),
        fill_style1: c.style.filter(|_| with_style).and_then(|s| s.1),
        line_style: c.style.filter(|_| with_style).and_then(|s| s.2),
        new_styles: None,
    }))];
    let mut pen = c.start;
    for e in &c.edges {
        match e.ctrl {
            None => out.push(ShapeRecord::StraightEdge {
                dx: Twips(e.to.0 - pen.0),
                dy: Twips(e.to.1 - pen.1),
            }),
            Some(k) => out.push(ShapeRecord::CurvedEdge {
                control_dx: Twips(k.0 - pen.0),
                control_dy: Twips(k.1 - pen.1),
                anchor_dx: Twips(e.to.0 - k.0),
                anchor_dy: Twips(e.to.1 - k.1),
            }),
        }
        pen = e.to;
    }
    out
}

fn solid_of(f: &FillStyle) -> Rgba {
    match f {
        FillStyle::Solid(c) => *c,
        FillStyle::LinearGradient(g)
        | FillStyle::RadialGradient(g)
        | FillStyle::FocalGradient { gradient: g, .. } => g
            .records
            .first()
            .map_or(Rgba::new(0, 0, 0, 255), |r| r.color),
        FillStyle::Bitmap { .. } => Rgba::new(0x80, 0x80, 0x80, 255),
    }
}

fn morph_fill(a: &FillStyle, b: &FillStyle) -> MorphFillStyle {
    let grad = |kind: u8, ga: &Gradient, gb: &Gradient| {
        let n = ga.records.len().max(gb.records.len());
        let at = |g: &Gradient, i: usize| g.records[i.min(g.records.len() - 1)];
        MorphFillStyle::Gradient {
            kind,
            start_matrix: ga.matrix,
            end_matrix: gb.matrix,
            records: (0..n)
                .map(|i| MorphGradientRecord {
                    start_ratio: at(ga, i).ratio,
                    start_color: at(ga, i).color,
                    end_ratio: at(gb, i).ratio,
                    end_color: at(gb, i).color,
                })
                .collect(),
        }
    };
    match (a, b) {
        // Two kinds of gradient: the start's (st_gradient).
        (
            FillStyle::LinearGradient(ga),
            FillStyle::LinearGradient(gb) | FillStyle::RadialGradient(gb),
        ) if !ga.records.is_empty() && !gb.records.is_empty() => grad(0x10, ga, gb),
        (
            FillStyle::RadialGradient(ga),
            FillStyle::RadialGradient(gb) | FillStyle::LinearGradient(gb),
        ) if !ga.records.is_empty() && !gb.records.is_empty() => grad(0x12, ga, gb),
        (
            FillStyle::Bitmap {
                id,
                matrix: ma,
                repeating,
                smoothed,
            },
            FillStyle::Bitmap {
                id: idb,
                matrix: mb,
                ..
            },
        ) if id == idb => MorphFillStyle::Bitmap {
            kind: 0x40 | u8::from(!repeating) | (u8::from(!smoothed) << 1),
            id: *id,
            start_matrix: *ma,
            end_matrix: *mb,
        },
        _ => MorphFillStyle::Solid(solid_of(a), solid_of(b)),
    }
}

fn pair<T>(a: &[T], b: &[T], i: usize) -> Option<(usize, usize)> {
    (!a.is_empty() && !b.is_empty()).then(|| (i.min(a.len() - 1), i.min(b.len() - 1)))
}

/// The morph between two converted shapes (from [`crate::shape::define_shape`]).
pub fn morph(start: &DefineShape, end: &DefineShape) -> DefineMorphShape {
    let (fa, fb) = (&start.styles.fill_styles, &end.styles.fill_styles);
    let n = fa.len().max(fb.len());
    let fill_styles = (0..n)
        .filter_map(|i| pair(fa, fb, i).map(|(x, y)| morph_fill(&fa[x], &fb[y])))
        .collect();
    let (la, lb): (&Vec<LineStyle>, &Vec<LineStyle>) =
        (&start.styles.line_styles, &end.styles.line_styles);
    let n = la.len().max(lb.len());
    let line_styles = (0..n)
        .filter_map(|i| {
            pair(la, lb, i).map(|(x, y)| MorphLineStyle {
                start_width: la[x].width.0.clamp(0, 0xFFFF) as u16,
                end_width: lb[y].width.0.clamp(0, 0xFFFF) as u16,
                fill: MorphFillStyle::Solid(solid_of(&la[x].fill), solid_of(&lb[y].fill)),
            })
        })
        .collect();

    let (mut ca, mut cb) = (contours(&start.records), contours(&end.records));
    // Unpaired contours collapse to a point of their partner side.
    while ca.len() < cb.len() {
        let c = &cb[ca.len()];
        ca.push(Contour {
            style: c.style,
            start: c.start,
            edges: vec![Edge {
                ctrl: None,
                to: c.start,
            }],
        });
    }
    while cb.len() < ca.len() {
        let c = &ca[cb.len()];
        cb.push(Contour {
            style: None,
            start: c.start,
            edges: vec![Edge {
                ctrl: None,
                to: c.start,
            }],
        });
    }
    let (mut start_records, mut end_records) = (Vec::new(), Vec::new());
    for (a, b) in ca.iter_mut().zip(cb.iter_mut()) {
        if a.edges.is_empty() {
            a.edges.push(Edge {
                ctrl: None,
                to: a.start,
            });
        }
        if b.edges.is_empty() {
            b.edges.push(Edge {
                ctrl: None,
                to: b.start,
            });
        }
        while a.edges.len() < b.edges.len() {
            split_longest(a);
        }
        while b.edges.len() < a.edges.len() {
            split_longest(b);
        }
        start_records.extend(records(a, true));
        end_records.extend(records(b, false));
    }
    let bounds = |d: &DefineShape| -> Rect { d.shape_bounds };
    DefineMorphShape {
        id: 0,
        version: 1,
        start_bounds: bounds(start),
        end_bounds: bounds(end),
        fill_styles,
        line_styles,
        start_records,
        end_records,
    }
}

/// Linear interpolation at `t` (0–1).
fn mix(a: i32, b: i32, t: f64) -> i32 {
    (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as i32
}

fn mix_color(a: Rgba, b: Rgba, t: f64) -> Rgba {
    let c = |x: u8, y: u8| mix(i32::from(x), i32::from(y), t).clamp(0, 255) as u8;
    Rgba::new(c(a.r, b.r), c(a.g, b.g), c(a.b, b.b), c(a.a, b.a))
}

fn mix_matrix(a: &Matrix, b: &Matrix, t: f64) -> Matrix {
    Matrix {
        a: mix(a.a, b.a, t),
        b: mix(a.b, b.b, t),
        c: mix(a.c, b.c, t),
        d: mix(a.d, b.d, t),
        tx: Twips(mix(a.tx.0, b.tx.0, t)),
        ty: Twips(mix(a.ty.0, b.ty.0, t)),
    }
}

fn mix_fill(f: &MorphFillStyle, t: f64) -> FillStyle {
    match f {
        MorphFillStyle::Solid(a, b) => FillStyle::Solid(mix_color(*a, *b, t)),
        MorphFillStyle::Gradient {
            kind,
            start_matrix,
            end_matrix,
            records,
        } => {
            let g = Gradient {
                matrix: mix_matrix(start_matrix, end_matrix, t),
                spread: SpreadMode::Pad,
                interpolation: InterpolationMode::Rgb,
                records: records
                    .iter()
                    .map(|r| GradientRecord {
                        ratio: mix(i32::from(r.start_ratio), i32::from(r.end_ratio), t) as u8,
                        color: mix_color(r.start_color, r.end_color, t),
                    })
                    .collect(),
            };
            if *kind == 0x10 {
                FillStyle::LinearGradient(g)
            } else {
                FillStyle::RadialGradient(g)
            }
        }
        MorphFillStyle::Bitmap {
            kind,
            id,
            start_matrix,
            end_matrix,
        } => FillStyle::Bitmap {
            id: *id,
            matrix: mix_matrix(start_matrix, end_matrix, t),
            repeating: kind & 1 == 0,
            smoothed: kind & 2 == 0,
        },
    }
}

/// A side of a morph's records, absolute: style changes (with where they move to) and
/// edges (control point, end).
enum Step<'a> {
    Move(Option<(i32, i32)>, &'a StyleChange),
    Edge(Option<(i32, i32)>, (i32, i32)),
}

fn steps(records: &[ShapeRecord]) -> Vec<Step<'_>> {
    let mut pen = (0, 0);
    let mut out = Vec::new();
    for r in records {
        match r {
            ShapeRecord::StyleChange(c) => {
                if let Some((x, y)) = c.move_to {
                    pen = (x.0, y.0);
                }
                out.push(Step::Move(c.move_to.map(|_| pen), c));
            }
            ShapeRecord::StraightEdge { dx, dy } => {
                pen = (pen.0 + dx.0, pen.1 + dy.0);
                out.push(Step::Edge(None, pen));
            }
            ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let c = (pen.0 + control_dx.0, pen.1 + control_dy.0);
                pen = (c.0 + anchor_dx.0, c.1 + anchor_dy.0);
                out.push(Step::Edge(Some(c), pen));
            }
        }
    }
    out
}

/// The shape a morph shows at `ratio` (0 start … 65535 end). The start records give the
/// structure and styles; the end records' edges pair with them in order, and a straight
/// edge paired with a curve bends through its midpoint.
///
/// With `layers` (a stored morph), it is drawn as legacy 5.5's stage draws it: outlines of one fill
/// next to each other cut holes into each other, any other is painted over what came before, its
/// stroke with it (one_three, holes).
pub fn at(m: &DefineMorphShape, ratio: u16, layers: bool) -> DefineShape {
    let t = f64::from(ratio) / 65535.0;
    let styles = ShapeStyles {
        fill_styles: m.fill_styles.iter().map(|f| mix_fill(f, t)).collect(),
        line_styles: m
            .line_styles
            .iter()
            .map(|l| LineStyle {
                width: Twips(mix(i32::from(l.start_width), i32::from(l.end_width), t)),
                fill: match (&l.fill, mix_fill(&l.fill, t)) {
                    // A stroke that comes or goes: what shows through it does so twice
                    // over (stroke_none, none_stroke at three frames each).
                    (MorphFillStyle::Solid(a, b), FillStyle::Solid(c))
                        if layers && (l.start_width, a.a).min((l.end_width, b.a)) == (0, 0) =>
                    {
                        let through = 1.0 - f64::from(c.a) / 255.0;
                        let a = (255.0 * (1.0 - through * through)).round() as u8;
                        FillStyle::Solid(Rgba { a, ..c })
                    }
                    (_, f) => f,
                },
                start_cap: CapStyle::Round,
                end_cap: CapStyle::Round,
                join: JoinStyle::Round,
                allow_scale_x: true,
                allow_scale_y: true,
                pixel_hinting: false,
                close_path: true,
            })
            .collect(),
    };
    let (a, b) = (steps(&m.start_records), steps(&m.end_records));
    let mut bi = 0;
    let (mut pa, mut pb) = ((0, 0), (0, 0));
    let mut pen = (0, 0);
    let mut sel = (0, 0, 0);
    let mut records = Vec::with_capacity(a.len());
    let p = |x: (i32, i32), y: (i32, i32)| (mix(x.0, y.0, t), mix(x.1, y.1, t));
    let mid = |from: (i32, i32), to: (i32, i32)| ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
    for s in &a {
        match s {
            Step::Move(to, c) => {
                // The end side's move here, if it has one.
                if let Some(Step::Move(e, _)) = b.get(bi) {
                    if let Some(e) = e {
                        pb = *e;
                    }
                    bi += 1;
                }
                let mut c = (*c).clone();
                c.new_styles = None;
                if let Some(to) = to {
                    pa = *to;
                }
                pen = p(pa, pb);
                c.move_to = Some((Twips(pen.0), Twips(pen.1)));
                let now = (
                    c.fill_style0.unwrap_or(sel.0),
                    c.fill_style1.unwrap_or(sel.1),
                    c.line_style.unwrap_or(sel.2),
                );
                let same = (now.0, now.1) == (sel.0, sel.1) && (now.0, now.1) != (0, 0);
                if layers && !records.is_empty() && !same {
                    c.new_styles = Some(styles.clone());
                    c.fill_style0 = Some(now.0);
                    c.fill_style1 = Some(now.1);
                    c.line_style = Some(now.2);
                }
                sel = now;
                records.push(ShapeRecord::StyleChange(Box::new(c)));
            }
            Step::Edge(ca, ta) => {
                while let Some(Step::Move(e, _)) = b.get(bi) {
                    if let Some(e) = e {
                        pb = *e;
                        // The end's outline starts elsewhere, the start's where the pen is.
                        pen = p(pa, pb);
                        records.push(ShapeRecord::StyleChange(Box::new(StyleChange {
                            move_to: Some((Twips(pen.0), Twips(pen.1))),
                            ..Default::default()
                        })));
                    }
                    bi += 1;
                }
                let (cb, tb) = match b.get(bi) {
                    Some(Step::Edge(c, to)) => (*c, *to),
                    _ => (None, pb),
                };
                bi += 1;
                let to = p(*ta, tb);
                if ca.is_none() && cb.is_none() {
                    records.push(ShapeRecord::StraightEdge {
                        dx: Twips(to.0 - pen.0),
                        dy: Twips(to.1 - pen.1),
                    });
                } else {
                    let c = p(ca.unwrap_or(mid(pa, *ta)), cb.unwrap_or(mid(pb, tb)));
                    records.push(ShapeRecord::CurvedEdge {
                        control_dx: Twips(c.0 - pen.0),
                        control_dy: Twips(c.1 - pen.1),
                        anchor_dx: Twips(to.0 - c.0),
                        anchor_dy: Twips(to.1 - c.1),
                    });
                }
                (pa, pb, pen) = (*ta, tb, to);
            }
        }
    }
    let r = |x: &Rect, y: &Rect| Rect {
        x_min: Twips(mix(x.x_min.0, y.x_min.0, t)),
        x_max: Twips(mix(x.x_max.0, y.x_max.0, t)),
        y_min: Twips(mix(x.y_min.0, y.y_min.0, t)),
        y_max: Twips(mix(x.y_max.0, y.y_max.0, t)),
    };
    DefineShape {
        version: 4,
        id: 0,
        shape_bounds: r(&m.start_bounds, &m.end_bounds),
        edge_bounds: None,
        flags: ShapeFlags::default(),
        styles,
        records,
    }
}

// ---- A keyframe's stored `<MorphShape>` (legacy 5.5's pairing, shape hints included) ----

type SP = (i64, i64);
/// A stored edge: from, to, fill on the left, fill on the right, stroke.
type EdgeEnds = (SP, SP, u32, u32, u32);

struct StoredCurve {
    ctrl_a: SP,
    to_a: SP,
    ctrl_b: SP,
    to_b: SP,
}

struct StoredSegment {
    /// Whether the start and the end have a fill here (a stroke's segment has neither).
    filled: (bool, bool),
    /// Their indexes.
    index: [u32; 2],
    start_a: SP,
    start_b: SP,
    curves: Vec<StoredCurve>,
}

fn segments(m: &ide_xfl::xml::Element) -> Option<Vec<StoredSegment>> {
    // A point at (0, 0) is left out (gmorph); one that is there must read.
    let pt = |e: &ide_xfl::xml::Element, k: &str| match e.attr(k) {
        Some(v) => ide_xfl::edges::morph_point(v),
        None => ide_xfl::edges::morph_point("0, 0"),
    };
    let mut out = Vec::new();
    for seg in m.child("morphSegments")?.children.iter() {
        let ide_xfl::xml::Node::Element(seg) = seg else {
            continue;
        };
        let mut curves = Vec::new();
        for c in &seg.children {
            let ide_xfl::xml::Node::Element(c) = c else {
                continue;
            };
            curves.push(StoredCurve {
                ctrl_a: pt(c, "controlPointA")?,
                to_a: pt(c, "anchorPointA")?,
                ctrl_b: pt(c, "controlPointB")?,
                to_b: pt(c, "anchorPointB")?,
            });
        }
        out.push(StoredSegment {
            filled: (
                seg.attr("fillIndex1").is_some(),
                seg.attr("fillIndex2").is_some(),
            ),
            index: ["fillIndex1", "fillIndex2"]
                .map(|k| seg.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0)),
            start_a: pt(seg, "startPointA")?,
            start_b: pt(seg, "startPointB")?,
            curves,
        });
    }
    Some(out)
}

/// One side's edge records: a move per segment (on the start side with its fill and line,
/// `styles`), an edge per curve.
fn stored_side(segs: &[StoredSegment], end: bool, styles: &[(u32, u32)]) -> Vec<ShapeRecord> {
    let tw = |v: i64| Twips(v as i32);
    let mut out = Vec::new();
    let (mut f0, mut ln) = (0u32, 0u32);
    // The pen starts at the origin: a first segment starting there has no move (gmorph).
    let mut pen: Option<SP> = Some((0, 0));
    for (s, &(fill, line)) in segs.iter().zip(styles) {
        let start = if end { s.start_b } else { s.start_a };
        // No move where the pen already is (st_stroke: the fill path after the stroke's).
        let mut sc = StyleChange {
            move_to: (pen != Some(start)).then(|| (tw(start.0), tw(start.1))),
            fill_style0: None,
            fill_style1: None,
            line_style: None,
            new_styles: None,
        };
        if !end {
            if fill != f0 {
                sc.fill_style0 = Some(fill);
                f0 = fill;
            }
            if line != ln {
                sc.line_style = Some(line);
                ln = line;
            }
        }
        let changes = sc.move_to.is_some() || sc.fill_style0.is_some() || sc.line_style.is_some();
        if changes {
            out.push(ShapeRecord::StyleChange(Box::new(sc)));
        }
        let mut at = start;
        for c in &s.curves {
            let (ctrl, to) = if end {
                (c.ctrl_b, c.to_b)
            } else {
                (c.ctrl_a, c.to_a)
            };
            // A line: the control point on the segment between the ends (the midpoint, or an
            // end: st_two_shapes).
            // Within two twips of it counts (gmorph's ellipse-to-rectangle corner 1; morph's
            // prect_poval 1.2; no curve of legacy 5.5's morphs is nearer than 17).
            let cross = (ctrl.0 - at.0) * (to.1 - at.1) - (ctrl.1 - at.1) * (to.0 - at.0);
            let len = (((to.0 - at.0).pow(2) + (to.1 - at.1).pow(2)) as f64).sqrt();
            let within = |c: i64, a: i64, b: i64| a.min(b) - 1 <= c && c <= a.max(b) + 1;
            let line = (cross as f64).abs() <= 2.0 * len
                && within(ctrl.0, at.0, to.0)
                && within(ctrl.1, at.1, to.1);
            if line {
                out.push(ShapeRecord::StraightEdge {
                    dx: tw(to.0 - at.0),
                    dy: tw(to.1 - at.1),
                });
            } else {
                out.push(ShapeRecord::CurvedEdge {
                    control_dx: tw(ctrl.0 - at.0),
                    control_dy: tw(ctrl.1 - at.1),
                    anchor_dx: tw(to.0 - ctrl.0),
                    anchor_dy: tw(to.1 - ctrl.1),
                });
            }
            at = to;
        }
        pen = Some(at);
    }
    out
}

/// A fill or stroke on a keyframe, with the matrix of its element where that moves it (a
/// gradient's or a bitmap's).
#[derive(Debug, Clone, PartialEq)]
pub struct Style<T> {
    what: Option<T>,
    matrix: Option<ide_model::geom::Matrix>,
}

/// The different fills and strokes of a tween's two keyframes.
#[derive(Debug, Default)]
pub struct Styles {
    fills: Vec<Style<ide_model::style::Fill>>,
    strokes: Vec<Style<ide_model::style::Stroke>>,
}

/// The place of `x` in `list` + 1, added when new.
pub fn intern<T: PartialEq + Clone>(list: &mut Vec<T>, x: &T) -> u32 {
    let i = list.iter().position(|y| y == x).unwrap_or_else(|| {
        list.push(x.clone());
        list.len() - 1
    });
    i as u32 + 1
}

/// A point in whole twips. Halves round up, as legacy 5.5 stores them (an edge at y -0.5 is 0:
/// corpus MoonPhases).
pub fn twips(p: ide_geom::Pt) -> (i64, i64) {
    let t = |v: i64| (v as f64 / ide_geom::seg::PER_TWIP as f64 + 0.5).floor() as i64;
    (t(p.x), t(p.y))
}

/// The shapes on a frame that a shape tween changes as one map on the stage: raw shapes,
/// drawing objects and primitives, each drawn onto those below it. The edges' fills and
/// strokes are places in `styles` + 1.
pub fn frame_map(f: &ide_model::Frame, styles: &mut Styles) -> ide_geom::map::Map {
    use ide_model::PageElement;
    use std::borrow::Cow;
    use std::collections::HashMap;
    let mut out = ide_geom::map::Map { edges: Vec::new() };
    for e in f.elements.iter().flat_map(|l| l.iter()) {
        let (s, matrix) = match e {
            PageElement::Shape(s) => (Cow::Borrowed(s), s.matrix.as_ref()),
            PageElement::Primitive(p) => {
                (Cow::Owned(ide_geom::primitive::shape(p)), p.matrix.as_ref())
            }
            _ => continue,
        };
        let matrix = matrix.and_then(|w| w.get());
        let mut m = ide_geom::xfl::from_shape(&s);
        if let Some(mx) = matrix {
            let [a, b, c, d, tx, ty] = mx.values();
            m = ide_geom::ops::transform(&m, [a, b, c, d, tx * 20.0, ty * 20.0]);
        }
        let moved = |f: Option<&ide_model::style::Fill>| match f {
            None | Some(ide_model::style::Fill::Solid(_)) => None,
            _ => matrix.cloned(),
        };
        let fills: HashMap<u32, u32> = s
            .fills
            .iter()
            .flat_map(|l| l.iter())
            .enumerate()
            .map(|(i, x)| {
                let style = Style {
                    what: x.fill.clone(),
                    matrix: moved(x.fill.as_ref()),
                };
                (
                    x.index.unwrap_or(i as u32 + 1),
                    intern(&mut styles.fills, &style),
                )
            })
            .collect();
        let strokes: HashMap<u32, u32> = s
            .strokes
            .iter()
            .flat_map(|l| l.iter())
            .enumerate()
            .map(|(i, x)| {
                let paint = x.stroke.as_ref().and_then(|s| s.fill.as_ref()?.get());
                let style = Style {
                    what: x.stroke.clone(),
                    matrix: moved(paint),
                };
                (
                    x.index.unwrap_or(i as u32 + 1),
                    intern(&mut styles.strokes, &style),
                )
            })
            .collect();
        for e in &mut m.edges {
            e.fill0 = fills.get(&e.fill0).copied().unwrap_or(0);
            e.fill1 = fills.get(&e.fill1).copied().unwrap_or(0);
            e.stroke = strokes.get(&e.stroke).copied().unwrap_or(0);
        }
        out = if out.edges.is_empty() {
            m
        } else {
            ide_geom::ops::draw(&out, &m)
        };
    }
    out
}

/// A stored `<MorphShape>` with its styles: what legacy 5.5 publishes and shows on its stage for
/// the frames of a shape tween.
#[derive(Debug, Clone)]
pub struct Stored {
    /// The fills, start and end, in the order they are met.
    pub fills: Vec<(FillStyle, FillStyle)>,
    /// The same for strokes; outlines without one have a style too, 0 wide and transparent.
    pub lines: Vec<(LineStyle, LineStyle)>,
    /// Whether anything has a stroke.
    pub stroked: bool,
    /// What the start's and the end's edges take up, without and with the strokes along them
    /// (rect_and_line).
    pub bounds: [(Rect, Rect); 2],
    /// The edges.
    pub start: Vec<ShapeRecord>,
    pub end: Vec<ShapeRecord>,
    /// `start` as the stage draws it: an outline's stroke once, with its fill.
    once: Vec<ShapeRecord>,
}

/// The edges of one keyframe by their ends, to find which fill and stroke a stored segment has.
struct Edges {
    by_point: std::collections::HashMap<SP, Vec<usize>>,
    /// From, to, fill on the left, fill on the right, stroke.
    edges: Vec<EdgeEnds>,
}

impl Edges {
    fn of(map: &ide_geom::map::Map) -> Self {
        let mut by_point: std::collections::HashMap<SP, Vec<usize>> = Default::default();
        let mut edges = Vec::new();
        for e in &map.edges {
            let (a, b) = (twips(e.seg.from), twips(e.seg.to));
            by_point.entry(a).or_default().push(edges.len());
            if b != a {
                by_point.entry(b).or_default().push(edges.len());
            }
            edges.push((a, b, e.fill0, e.fill1, e.stroke));
        }
        Self { by_point, edges }
    }

    /// The fill inside the outline through `points` (it is on the right as they run) and the
    /// stroke along it: those most of its edges and corners have. Corners the pairing put
    /// in between aren't the keyframe's and say nothing. 0 where there is none; a stroke along
    /// part of it only counts as none (half_stroke). `None`: no corner is the keyframe's.
    /// Then all the fills next to it.
    fn styles(&self, points: &[SP]) -> (Option<u32>, Option<u32>, Vec<u32>) {
        let mut fills: std::collections::BTreeMap<u32, u32> = Default::default();
        let mut strokes = fills.clone();
        let add = |m: &mut std::collections::BTreeMap<u32, u32>, k: u32, n: u32| {
            *m.entry(k).or_default() += n;
        };
        let mut bare = false;
        let mut near_by = Vec::new();
        for (i, p) in points.iter().enumerate() {
            let next = points.get(i + 1);
            // The points are within a twip of the keyframe's.
            for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
                let near = self.by_point.get(&(p.0 + x, p.1 + y));
                for &k in near.into_iter().flatten() {
                    let (a, b, left, right, stroke) = self.edges[k];
                    near_by.extend([left, right]);
                    let is = |q: SP, r: SP| (q.0 - r.0).abs() <= 1 && (q.1 - r.1).abs() <= 1;
                    let along = next.is_some_and(|n| is(a, *p) && is(b, *n));
                    let back = next.is_some_and(|n| is(b, *p) && is(a, *n));
                    if along || back {
                        add(&mut fills, if along { right } else { left }, 8);
                        add(&mut strokes, stroke, 8);
                        bare |= stroke == 0;
                    } else {
                        for f in [left, right] {
                            add(&mut fills, f, u32::from(f != 0));
                        }
                        add(&mut strokes, stroke, 1);
                    }
                }
            }
        }
        let most = |m: &std::collections::BTreeMap<u32, u32>| {
            m.iter()
                .max_by_key(|(k, n)| (**n, std::cmp::Reverse(**k)))
                .map(|(k, _)| *k)
        };
        let stroke = if bare { Some(0) } else { most(&strokes) };
        (most(&fills), stroke, near_by)
    }
}

/// A gradient of one colour, like `g`.
fn as_gradient(f: &FillStyle, g: &FillStyle) -> Option<FillStyle> {
    let FillStyle::Solid(c) = f else {
        return None;
    };
    let mut g = g.clone();
    match &mut g {
        FillStyle::LinearGradient(g) | FillStyle::RadialGradient(g) => {
            for r in &mut g.records {
                r.color = *c;
            }
        }
        _ => return None,
    }
    Some(g)
}

/// The stored `<MorphShape>` `m` between the keyframes `start` and `end`. Without segments
/// (a keyframe with no shape that takes part) there is nothing to draw. `None` when it doesn't
/// read.
///
/// Which styles a segment has is looked up on the keyframes: the stored indexes only count the
/// fills and strokes as they are met (`ide_command::morph`). An index met before means that fill
/// again if it is next to the outline: a hole has its face's fill, not the one inside it (island).
/// Legacy 5.5's SWF has a morph fill for each pair of them, in the segments' order.
pub fn stored(
    m: &ide_xfl::xml::Element,
    start: &ide_model::Frame,
    end: &ide_model::Frame,
    bitmaps: &mut crate::shape::BitmapIds<'_>,
) -> Option<Stored> {
    let segs = segments(m)?;
    let mut styles = Styles::default();
    let maps = [frame_map(start, &mut styles), frame_map(end, &mut styles)];
    let sides = [Edges::of(&maps[0]), Edges::of(&maps[1])];
    // A side's styles in the order of its edges, for a segment whose corners say nothing (a
    // stale morph).
    let listed = |k: usize, of: &dyn Fn(&EdgeEnds) -> [u32; 2]| {
        let mut v = Vec::new();
        for s in sides[k].edges.iter().flat_map(of) {
            if s != 0 {
                intern(&mut v, &s);
            }
        }
        v
    };
    let own_fills = [0, 1].map(|k| listed(k, &|e| [e.2, e.3]));
    let own_strokes = [0, 1].map(|k| listed(k, &|e| [e.4, 0]));
    let mut fills: Vec<(u32, u32)> = Vec::new();
    // Each segment's fill, and its pair of strokes.
    let mut found: Vec<(u32, (u32, u32))> = Vec::with_capacity(segs.len());
    let (mut met, mut strokes_met) = (0, 0);
    let mut known: [std::collections::HashMap<u32, u32>; 2] = Default::default();
    for s in &segs {
        let points = |end: bool| -> Vec<SP> {
            let start = if end { s.start_b } else { s.start_a };
            let to = |c: &StoredCurve| if end { c.to_b } else { c.to_a };
            std::iter::once(start)
                .chain(s.curves.iter().map(to))
                .collect()
        };
        let (a, b) = (
            sides[0].styles(&points(false)),
            sides[1].styles(&points(true)),
        );
        let nth = |own: &[u32], i: usize| own.get(i).or(own.last()).copied().unwrap_or(0);
        if s.filled == (false, false) {
            // A stroke by itself, or an outline's.
            let pair = (
                a.1.unwrap_or_else(|| nth(&own_strokes[0], strokes_met)),
                b.1.unwrap_or_else(|| nth(&own_strokes[1], strokes_met)),
            );
            strokes_met += 1;
            found.push((0, pair));
            continue;
        }
        let fill = match s.filled {
            (true, true) => {
                let mut of = |k: usize, found: Option<u32>, near: &[u32]| {
                    if let Some(f) = known[k].get(&s.index[k])
                        && near.contains(f)
                    {
                        return *f;
                    }
                    let f = match found {
                        None | Some(0) => nth(&own_fills[k], met),
                        Some(f) => f,
                    };
                    known[k].entry(s.index[k]).or_insert(f);
                    f
                };
                let pair = (of(0, a.0, &a.2), of(1, b.0, &b.2));
                met += 1;
                match pair {
                    (0, _) | (_, 0) => 0,
                    p => intern(&mut fills, &p),
                }
            }
            // A fill on one side only isn't drawn (pub_shape).
            _ => 0,
        };
        found.push((fill, (0, 0)));
    }
    // A filled outline has the line of its stroke's segment, the one that starts where it does:
    // just before it, or after it for a hole's (ring_stroke).
    for i in 0..segs.len() {
        let of = |k: usize| {
            let (s, p) = (&segs[i], segs.get(k)?);
            (p.filled == (false, false) && (p.start_a, p.start_b) == (s.start_a, s.start_b))
                .then(|| found[k].1)
        };
        if segs[i].filled != (false, false) {
            found[i].1 = i
                .checked_sub(1)
                .and_then(of)
                .or_else(|| of(i + 1))
                .unwrap_or_default();
        }
    }
    let mut lines: Vec<(u32, u32)> = Vec::new();
    let selected: Vec<(u32, u32)> = found
        .iter()
        .map(|(f, pair)| (*f, intern(&mut lines, pair)))
        .collect();
    let stroked = lines.iter().any(|&p| p != (0, 0));
    // For the stage, the strokes of outlines whose own segment has them too.
    let mut once = selected.clone();
    for i in 0..segs.len() {
        let same = |k: usize| {
            segs.get(k).is_some_and(|p| {
                (p.start_a, p.start_b) == (segs[i].start_a, segs[i].start_b)
                    && selected[k].1 == selected[i].1
            })
        };
        let before = i
            .checked_sub(1)
            .is_some_and(|k| segs[k].filled != (false, false) && same(k));
        if segs[i].filled == (false, false) && (same(i + 1) || before) {
            once[i].1 = 0;
        }
    }
    let placed = |d: ShapeStyles, m: &Option<ide_model::geom::Matrix>| match m {
        Some(m) => {
            let m = crate::shape::swf_matrix(m);
            let d = DefineShape {
                version: 4,
                id: 0,
                shape_bounds: Rect::default(),
                edge_bounds: None,
                flags: ShapeFlags::default(),
                styles: d,
                records: Vec::new(),
            };
            crate::shape::transformed(&d, [m.a, m.b, m.c, m.d, m.tx.0, m.ty.0]).styles
        }
        None => d,
    };
    let mut fill = |k: u32| {
        let s = &styles.fills[k as usize - 1];
        let d = ShapeStyles {
            fill_styles: vec![crate::shape::fill_style(s.what.as_ref(), bitmaps)],
            line_styles: Vec::new(),
        };
        placed(d, &s.matrix).fill_styles.remove(0)
    };
    let fills = fills
        .into_iter()
        .map(|(a, b)| {
            let (a, b) = (fill(a), fill(b));
            // A colour into a gradient: that gradient in one colour (grad_solid, solid_grad).
            match (as_gradient(&a, &b), as_gradient(&b, &a)) {
                (Some(a), _) => (a, b),
                (_, Some(b)) => (a, b),
                _ => (a, b),
            }
        })
        .collect();
    let mut line = |k: u32| {
        let s = styles.strokes.get((k as usize).checked_sub(1)?)?;
        let d = ShapeStyles {
            fill_styles: Vec::new(),
            line_styles: vec![crate::shape::line_style(s.what.as_ref(), bitmaps)],
        };
        Some(placed(d, &s.matrix).line_styles.remove(0))
    };
    // No stroke: the other's, 0 wide and transparent black (stroke_none, none_stroke).
    let none = |other: &LineStyle| LineStyle {
        width: Twips(0),
        fill: FillStyle::Solid(Rgba::new(0, 0, 0, 0)),
        ..other.clone()
    };
    let lines: Vec<(LineStyle, LineStyle)> = lines
        .into_iter()
        .map(|(a, b)| match (line(a), line(b)) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => (a.clone(), none(&a)),
            (None, Some(b)) => (none(&b), b),
            (None, None) => {
                let l = none(&LineStyle::simple(Twips(0), Rgba::new(0, 0, 0, 0)));
                (l.clone(), l)
            }
        })
        .collect();
    let bounds = [false, true].map(|end| {
        let (mut edges, mut all): (Option<Rect>, Option<Rect>) = (None, None);
        for (s, &(_, l)) in segs.iter().zip(&selected) {
            let one = stored_side(std::slice::from_ref(s), end, &[(0, 0)]);
            let Some(b) = crate::shape::bounds(&one) else {
                continue;
            };
            let (from, to) = &lines[l as usize - 1];
            let half = if end { to } else { from }.width.0 / 2;
            let join = |r: Option<Rect>, by: i32| {
                let b = Rect {
                    x_min: Twips(b.x_min.0 - by),
                    x_max: Twips(b.x_max.0 + by),
                    y_min: Twips(b.y_min.0 - by),
                    y_max: Twips(b.y_max.0 + by),
                };
                Some(r.map_or(b, |r| Rect {
                    x_min: r.x_min.min(b.x_min),
                    x_max: r.x_max.max(b.x_max),
                    y_min: r.y_min.min(b.y_min),
                    y_max: r.y_max.max(b.y_max),
                }))
            };
            edges = join(edges, 0);
            all = join(all, half);
        }
        (edges.unwrap_or_default(), all.unwrap_or_default())
    });
    Some(Stored {
        fills,
        lines,
        stroked,
        bounds,
        once: stored_side(&segs, false, &once),
        start: stored_side(&segs, false, &selected),
        end: stored_side(&segs, true, &selected),
    })
}

impl Stored {
    /// The morph to draw on the stage.
    pub fn morph(self) -> DefineMorphShape {
        let width = |l: &LineStyle| l.width.0.clamp(0, 0xFFFF) as u16;
        DefineMorphShape {
            id: 0,
            version: 1,
            start_bounds: self.bounds[0].1,
            end_bounds: self.bounds[1].1,
            fill_styles: self.fills.iter().map(|(a, b)| morph_fill(a, b)).collect(),
            line_styles: self
                .lines
                .iter()
                .map(|(a, b)| MorphLineStyle {
                    start_width: width(a),
                    end_width: width(b),
                    fill: MorphFillStyle::Solid(solid_of(&a.fill), solid_of(&b.fill)),
                })
                .collect(),
            start_records: self.once,
            end_records: self.end,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ide_model::XmlNode;

    fn shape(edges: &str) -> DefineShape {
        let xml = format!(
            r##"<DOMShape><fills><FillStyle index="1"><SolidColor color="#FF0000"/></FillStyle></fills><edges><Edge fillStyle1="1" edges="{edges}"/></edges></DOMShape>"##
        );
        let s = ide_model::Shape::from_xml(&ide_xfl::xml::parse(xml.as_bytes()).unwrap());
        crate::shape::define_shape(&s, &mut |_| None)
    }

    #[test]
    fn same_structure_pairs_in_order() {
        let a = shape("!0 0|100 0|100 100|0 100|0 0");
        let b = shape("!0 0|300 0|300 300|0 300|0 0");
        let m = morph(&a, &b);
        assert_eq!(m.start_records.len(), m.end_records.len());
        assert_eq!(m.start_records.len(), 5);
    }

    #[test]
    fn different_counts_are_split_to_match() {
        let a = shape("!0 0|100 0|100 100|0 0");
        let b = shape("!0 0|300 0|300 300|0 300|0 0");
        let m = morph(&a, &b);
        let edges = |r: &[ShapeRecord]| {
            r.iter()
                .filter(|r| !matches!(r, ShapeRecord::StyleChange(_)))
                .count()
        };
        assert_eq!(edges(&m.start_records), edges(&m.end_records));
        assert_eq!(edges(&m.start_records), 4);
    }

    #[test]
    fn halfway() {
        let a = shape("!0 0|100 0|100 100|0 100|0 0");
        let b = shape("!0 0|300 0|300 300|0 300|0 0");
        let d = at(&morph(&a, &b), 32768, false);
        let edges: Vec<_> = d
            .records
            .iter()
            .filter_map(|r| match r {
                ShapeRecord::StraightEdge { dx, dy } => Some((dx.0, dy.0)),
                _ => None,
            })
            .collect();
        // 100 and 300 twips: 200 halfway.
        assert_eq!(edges.len(), 4);
        assert!(
            edges.iter().all(|&(x, y)| x.abs() + y.abs() == 200),
            "{edges:?}"
        );
    }
}
