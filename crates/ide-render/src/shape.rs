//! XFL shapes to SWF `DefineShape` records, as legacy 5.5's publish does it.
//!
//! The stage draws these records ([`crate::paint`]), and publish writes them, so a shape
//! on the stage has the geometry of the published SWF.
//!
//! - Each `<Edge>` becomes a style change (its `fillStyle0`, `fillStyle1` and `strokeStyle`)
//!   followed by its segments. A move is written only when the pen is not already there.
//! - Edge coordinates (1/256 twip) are rounded to whole twips; deltas are taken between
//!   rounded points so the path cannot drift.
//! - Style indices are remapped in list order, so gaps or reordering in the XFL `index`
//!   attributes are harmless.

use std::collections::HashMap;

use crate::rec::{
    CapStyle, DefineShape, FillStyle as SwfFill, Gradient as SwfGradient, GradientRecord,
    InterpolationMode, JoinStyle, LineStyle, Matrix as SwfMatrix, Rect, Rgba, ShapeFlags,
    ShapeRecord, ShapeStyles, SpreadMode, StyleChange, Twips,
};
use ide_model::Shape;
use ide_model::geom::Matrix;
use ide_model::style::{Fill, Gradient, Stroke};
use ide_xfl::edges::{self, Cmd, Point};

/// Parses `#RRGGBB` with an `alpha` (0–1) into a colour. Bad input is black.
pub fn color(hex: Option<&str>, alpha: Option<f64>) -> Rgba {
    let v = hex
        .and_then(|h| h.strip_prefix('#'))
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .unwrap_or(0);
    Rgba::new(
        (v >> 16) as u8,
        (v >> 8) as u8,
        v as u8,
        unit_to_byte(alpha.unwrap_or(1.0)),
    )
}

fn unit_to_byte(v: f64) -> u8 {
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

fn fixed16(v: f64) -> i32 {
    (v * 65536.0).round() as i32
}

/// An XFL matrix (translation in pixels) as a SWF matrix (translation in twips).
pub fn swf_matrix(m: &Matrix) -> SwfMatrix {
    let [a, b, c, d, tx, ty] = m.values();
    SwfMatrix {
        a: fixed16(a),
        b: fixed16(b),
        c: fixed16(c),
        d: fixed16(d),
        tx: Twips((tx * 20.0).round() as i32),
        ty: Twips((ty * 20.0).round() as i32),
    }
}

fn opt_matrix(m: Option<&ide_model::node::Wrapped<Matrix>>) -> SwfMatrix {
    m.and_then(|w| w.get())
        .map_or(SwfMatrix::IDENTITY, swf_matrix)
}

/// Looks up a bitmap by library item name: its character id and whether it allows smoothing.
pub type BitmapIds<'a> = dyn FnMut(&str) -> Option<(u16, bool)> + 'a;

fn gradient(g: &Gradient) -> SwfGradient {
    SwfGradient {
        matrix: opt_matrix(g.matrix.as_ref()),
        spread: match g.spread_method.as_deref() {
            Some("reflect") => SpreadMode::Reflect,
            Some("repeat") => SpreadMode::Repeat,
            _ => SpreadMode::Pad,
        },
        interpolation: match g.interpolation_method.as_deref() {
            Some("linearRGB") => InterpolationMode::LinearRgb,
            _ => InterpolationMode::Rgb,
        },
        records: g
            .entries
            .iter()
            .take(15)
            .map(|e| GradientRecord {
                ratio: unit_to_byte(e.ratio.unwrap_or(0.0)),
                color: color(e.color.as_deref(), e.alpha),
            })
            .collect(),
    }
}

fn fill(f: Option<&Fill>, bitmaps: &mut BitmapIds<'_>) -> SwfFill {
    match f {
        None => SwfFill::Solid(Rgba::new(0, 0, 0, 255)),
        Some(Fill::Solid(s)) => SwfFill::Solid(color(s.color.as_deref(), s.alpha)),
        Some(Fill::Gradient(g)) => {
            let focal = g.focal_point_ratio.unwrap_or(0.0);
            if g.kind == "LinearGradient" {
                SwfFill::LinearGradient(gradient(g))
            } else if focal != 0.0 {
                SwfFill::FocalGradient {
                    gradient: gradient(g),
                    focal_point: (focal * 256.0).round().clamp(-256.0, 256.0) as i16,
                }
            } else {
                SwfFill::RadialGradient(gradient(g))
            }
        }
        Some(Fill::Bitmap(b)) => {
            let (id, smoothed) = b
                .bitmap_path
                .as_deref()
                .and_then(&mut *bitmaps)
                .unwrap_or((0, false));
            SwfFill::Bitmap {
                id,
                matrix: opt_matrix(b.matrix.as_ref()),
                repeating: !b.bitmap_is_clipped.unwrap_or(false),
                smoothed,
            }
        }
    }
}

fn line(s: &Stroke, bitmaps: &mut BitmapIds<'_>) -> LineStyle {
    let hairline = s.solid_style.as_deref() == Some("hairline");
    let width = if hairline {
        0
    } else {
        (s.weight.unwrap_or(1.0) * 20.0).round() as i32
    };
    let cap = match s.caps.as_deref() {
        Some("none") => CapStyle::None,
        Some("square") => CapStyle::Square,
        _ => CapStyle::Round,
    };
    // Scale None is saved as no `scaleMode`.
    let (sx, sy) = match s.scale_mode.as_deref() {
        None | Some("none") => (false, false),
        Some("horizontal") => (true, false),
        Some("vertical") => (false, true),
        _ => (!hairline, !hairline),
    };
    LineStyle {
        width: Twips(width),
        fill: fill(s.fill.as_ref().and_then(|w| w.get()), bitmaps),
        start_cap: cap,
        end_cap: cap,
        join: match s.joints.as_deref() {
            Some("bevel") => JoinStyle::Bevel,
            Some("miter") => {
                JoinStyle::Miter((s.miter_limit.unwrap_or(3.0) * 256.0).round() as i16)
            }
            _ => JoinStyle::Round,
        },
        allow_scale_x: sx,
        allow_scale_y: sy,
        pixel_hinting: s.pixel_hinting.unwrap_or(false),
        close_path: true,
    }
}

fn twips(p: Point) -> (i32, i32) {
    let r = |c: edges::Coord| (c.0 + 128) >> 8;
    (r(p.x), r(p.y))
}

#[derive(Default)]
struct Bounds {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    any: bool,
}

impl Bounds {
    fn add(&mut self, (x, y): (i32, i32)) {
        if !self.any {
            *self = Self {
                x0: x,
                y0: y,
                x1: x,
                y1: y,
                any: true,
            };
        } else {
            self.x0 = self.x0.min(x);
            self.y0 = self.y0.min(y);
            self.x1 = self.x1.max(x);
            self.y1 = self.y1.max(y);
        }
    }

    fn rect(&self, pad: i32) -> Rect {
        Rect {
            x_min: Twips(self.x0 - pad),
            x_max: Twips(self.x1 + pad),
            y_min: Twips(self.y0 - pad),
            y_max: Twips(self.y1 + pad),
        }
    }
}

/// How a dashed or dotted stroke is drawn (twips).
#[derive(Debug, Clone, Copy)]
enum Pattern {
    Dashed(f64, f64),
    Dotted {
        step: f64,
        radius: f64,
        fill: u32,
    },
    /// Weight (twips), settings, and the line style of a triple pattern's dots.
    Ragged(f64, crate::styled::Ragged, u32),
    /// Weight, settings and the dots' fill.
    Stipple(f64, crate::styled::Stipple, u32),
    /// Weight, settings and the hatches' line style.
    Hatched(f64, crate::styled::Hatched, u32),
}

/// The SWF fill of an XFL one.
pub(crate) fn fill_style(f: Option<&Fill>, bitmaps: &mut BitmapIds<'_>) -> SwfFill {
    fill(f, bitmaps)
}

/// The SWF line style of an XFL stroke (a dashed or dotted one's without its pattern).
pub(crate) fn line_style(
    s: Option<&ide_model::style::Stroke>,
    bitmaps: &mut BitmapIds<'_>,
) -> LineStyle {
    match s {
        Some(st) => line(st, bitmaps),
        None => LineStyle::simple(Twips(20), Rgba::new(0, 0, 0, 255)),
    }
}

/// Converts a shape to a `DefineShape4` (character id 0). Edge strings that fail to parse
/// are skipped.
pub fn define_shape(shape: &Shape, bitmaps: &mut BitmapIds<'_>) -> DefineShape {
    let mut fill_map = HashMap::new();
    let mut fills = Vec::new();
    for (i, f) in shape.fills.iter().flat_map(|l| l.iter()).enumerate() {
        fill_map.insert(f.index.unwrap_or(i as u32 + 1), i as u32 + 1);
        fills.push(fill(f.fill.as_ref(), bitmaps));
    }
    let mut line_map = HashMap::new();
    let mut lines = Vec::new();
    // Dashed and dotted strokes (crate::styled), by their SWF line style: drawn after the
    // other edges as dashes in that style, or dots in a fill of the stroke's colour.
    let mut patterns: HashMap<u32, Pattern> = HashMap::new();
    for (i, s) in shape.strokes.iter().flat_map(|l| l.iter()).enumerate() {
        let swf = i as u32 + 1;
        line_map.insert(s.index.unwrap_or(swf), swf);
        lines.push(line_style(s.stroke.as_ref(), bitmaps));
        if let Some(st) = &s.stroke {
            let attr = |k: &str, d: f64| {
                st.extra
                    .attrs
                    .iter()
                    .find(|(n, _)| n == k)
                    .and_then(|(_, v)| v.parse::<f64>().ok())
                    .unwrap_or(d)
            };
            let weight = st.weight.unwrap_or(1.0);
            let text = |k: &str| {
                st.extra
                    .attrs
                    .iter()
                    .find(|(n, _)| n == k)
                    .map(|(_, v)| v.clone())
            };
            // The stroke's line style at another width (a triple pattern's dots, hatches).
            let mut another = |width: f64| {
                let mut l = lines[(swf - 1) as usize].clone();
                l.width = Twips(width.round() as i32);
                lines.push(l);
                lines.len() as u32
            };
            match st.kind.as_str() {
                "RaggedStroke" => {
                    let r = crate::styled::Ragged::of(text);
                    // Only the triple patterns' dots need the thinner style.
                    let thin = if r.pattern >= 5 {
                        another(weight * 20.0 * 0.875)
                    } else {
                        swf
                    };
                    patterns.insert(swf, Pattern::Ragged(weight * 20.0, r, thin));
                }
                "StippleStroke" => {
                    fills.push(fill(st.fill.as_ref().and_then(|w| w.get()), bitmaps));
                    patterns.insert(
                        swf,
                        Pattern::Stipple(
                            weight * 20.0,
                            crate::styled::Stipple::of(text),
                            fills.len() as u32,
                        ),
                    );
                }
                "HatchedStroke" => {
                    let h = crate::styled::Hatched::of(text);
                    let ls = another(h.thickness);
                    patterns.insert(swf, Pattern::Hatched(weight * 20.0, h, ls));
                }
                "DashedStroke" => {
                    patterns.insert(
                        swf,
                        Pattern::Dashed(attr("dash1", 6.0) * 20.0, attr("dash2", 6.0) * 20.0),
                    );
                }
                "DottedStroke" => {
                    fills.push(fill(st.fill.as_ref().and_then(|w| w.get()), bitmaps));
                    patterns.insert(
                        swf,
                        Pattern::Dotted {
                            step: (weight + attr("dotSpace", 2.0)) * 20.0,
                            radius: weight * 10.0,
                            fill: fills.len() as u32,
                        },
                    );
                }
                _ => {}
            }
        }
    }
    let mut styled: Vec<(u32, Vec<crate::styled::Seg>)> = Vec::new();
    // Half the width of line style `i` (1-based; 0: none).
    let half = |i: u32| {
        (i as usize)
            .checked_sub(1)
            .and_then(|k| lines.get(k))
            .map_or(0, |l| l.width.0 / 2)
    };

    let mut records = Vec::new();
    let mut bounds = Bounds::default();
    // The edges' points, a stroked edge's padded by half its stroke's width: the shape bounds
    // (legacy 5.5 pads only where strokes are: kitten_cs55's mute button, a filled shape stroked
    // along part of its outline).
    let mut padded = Bounds::default();
    let pad = |b: &mut Bounds, (x, y): (i32, i32), w: i32| {
        b.add((x - w, y - w));
        b.add((x + w, y + w));
    };
    let mut pen = (0, 0);
    for e in shape.edges.iter().flat_map(|l| l.iter()) {
        let Some(Ok(cmds)) = e.edges.as_deref().map(edges::parse) else {
            continue;
        };
        let style = |m: &HashMap<u32, u32>, i: Option<u32>| {
            i.filter(|&i| i != 0)
                .and_then(|i| m.get(&i).copied())
                .unwrap_or(0)
        };
        let mut line_style = style(&line_map, e.stroke_style);
        if patterns.contains_key(&line_style) {
            // The pattern is drawn below; the edge keeps its fills alone.
            for p in crate::styled::paths(&cmds) {
                styled.push((line_style, p));
            }
            line_style = 0;
            if style(&fill_map, e.fill_style0) == 0 && style(&fill_map, e.fill_style1) == 0 {
                continue;
            }
        }
        let mut change = Some(StyleChange {
            move_to: None,
            fill_style0: Some(style(&fill_map, e.fill_style0)),
            fill_style1: Some(style(&fill_map, e.fill_style1)),
            line_style: Some(line_style),
            new_styles: None,
        });
        let mut target = pen;
        for c in &cmds {
            let to = match *c {
                Cmd::Move(p) => {
                    target = twips(p);
                    continue;
                }
                Cmd::Select(_) => continue,
                Cmd::Line(p) | Cmd::Curve(_, p) => twips(p),
            };
            if target != pen || change.is_some() {
                let mut ch = change.take().unwrap_or_default();
                if target != pen || records.is_empty() {
                    ch.move_to = Some((Twips(target.0), Twips(target.1)));
                    bounds.add(target);
                    pad(&mut padded, target, half(line_style));
                    pen = target;
                }
                records.push(ShapeRecord::StyleChange(Box::new(ch)));
            }
            match *c {
                Cmd::Curve(ctrl, _) => {
                    let ctrl = twips(ctrl);
                    bounds.add(ctrl);
                    pad(&mut padded, ctrl, half(line_style));
                    records.push(ShapeRecord::CurvedEdge {
                        control_dx: Twips(ctrl.0 - pen.0),
                        control_dy: Twips(ctrl.1 - pen.1),
                        anchor_dx: Twips(to.0 - ctrl.0),
                        anchor_dy: Twips(to.1 - ctrl.1),
                    });
                }
                _ => records.push(ShapeRecord::StraightEdge {
                    dx: Twips(to.0 - pen.0),
                    dy: Twips(to.1 - pen.1),
                }),
            }
            bounds.add(to);
            pad(&mut padded, to, half(line_style));
            pen = to;
            target = to;
        }
    }

    // The styled strokes' dashes and dots.
    let tw = |p: crate::styled::P| (p.0.round() as i32, p.1.round() as i32);
    let draw = |records: &mut Vec<ShapeRecord>,
                bounds: &mut Bounds,
                padded: &mut Bounds,
                pen: &mut (i32, i32),
                segs: &[crate::styled::Seg],
                styles: (u32, u32)| {
        let Some(first) = segs.first() else { return };
        let start = tw(match *first {
            crate::styled::Seg::Line(a, _) | crate::styled::Seg::Curve(a, _, _) => a,
        });
        records.push(ShapeRecord::StyleChange(Box::new(StyleChange {
            move_to: Some((Twips(start.0), Twips(start.1))),
            fill_style0: Some(0),
            fill_style1: Some(styles.0),
            line_style: Some(styles.1),
            new_styles: None,
        })));
        let w = half(styles.1);
        bounds.add(start);
        pad(padded, start, w);
        *pen = start;
        for s in segs {
            match *s {
                crate::styled::Seg::Line(_, b) => {
                    let to = tw(b);
                    records.push(ShapeRecord::StraightEdge {
                        dx: Twips(to.0 - pen.0),
                        dy: Twips(to.1 - pen.1),
                    });
                    bounds.add(to);
                    pad(padded, to, w);
                    *pen = to;
                }
                crate::styled::Seg::Curve(_, c, b) => {
                    let (c, to) = (tw(c), tw(b));
                    records.push(ShapeRecord::CurvedEdge {
                        control_dx: Twips(c.0 - pen.0),
                        control_dy: Twips(c.1 - pen.1),
                        anchor_dx: Twips(to.0 - c.0),
                        anchor_dy: Twips(to.1 - c.1),
                    });
                    bounds.add(c);
                    bounds.add(to);
                    pad(padded, c, w);
                    pad(padded, to, w);
                    *pen = to;
                }
            }
        }
    };
    for (ls, path) in &styled {
        match patterns[ls] {
            Pattern::Dashed(dash, gap) => {
                for d in crate::styled::dashes(path, dash, gap) {
                    draw(
                        &mut records,
                        &mut bounds,
                        &mut padded,
                        &mut pen,
                        &d,
                        (0, *ls),
                    );
                }
            }
            Pattern::Ragged(w, r, thin) => {
                for (piece, dot) in crate::styled::ragged(path, w, &r) {
                    let ls = if dot { thin } else { *ls };
                    draw(
                        &mut records,
                        &mut bounds,
                        &mut padded,
                        &mut pen,
                        &piece,
                        (0, ls),
                    );
                }
            }
            Pattern::Hatched(w, h, hl) => {
                for hatch in crate::styled::hatched(path, w, &h) {
                    draw(
                        &mut records,
                        &mut bounds,
                        &mut padded,
                        &mut pen,
                        &[hatch],
                        (0, hl),
                    );
                }
            }
            Pattern::Stipple(w, st, fill) => {
                // Overlapping dots make one area (as legacy 5.5 publishes them).
                for outline in crate::styled::union_of_dots(&crate::styled::stipple(path, w, &st)) {
                    draw(
                        &mut records,
                        &mut bounds,
                        &mut padded,
                        &mut pen,
                        &outline,
                        (fill, 0),
                    );
                }
            }
            Pattern::Dotted { step, radius, fill } => {
                for c in crate::styled::dots(path, step) {
                    let circle = crate::styled::circle(c, radius);
                    draw(
                        &mut records,
                        &mut bounds,
                        &mut padded,
                        &mut pen,
                        &circle,
                        (fill, 0),
                    );
                }
            }
        }
    }

    DefineShape {
        version: 4,
        id: 0,
        shape_bounds: padded.rect(0),
        edge_bounds: Some(bounds.rect(0)),
        flags: ShapeFlags::default(),
        styles: ShapeStyles {
            fill_styles: fills,
            line_styles: lines,
        },
        records,
    }
}

/// The shape legacy 5.5 publishes for a bitmap instance: the bitmap's rectangle (1 px = 20 twips)
/// filled with the clipped bitmap.
pub fn bitmap_shape(id: u16, (w, h): (i32, i32), smoothed: bool) -> DefineShape {
    let (w, h) = (w * 20, h * 20);
    let rect = Rect {
        x_min: Twips(0),
        x_max: Twips(w),
        y_min: Twips(0),
        y_max: Twips(h),
    };
    let edge = |dx, dy| ShapeRecord::StraightEdge {
        dx: Twips(dx),
        dy: Twips(dy),
    };
    DefineShape {
        version: 4,
        id: 0,
        shape_bounds: rect,
        edge_bounds: Some(rect),
        flags: ShapeFlags::default(),
        styles: ShapeStyles {
            fill_styles: vec![SwfFill::Bitmap {
                id,
                matrix: SwfMatrix {
                    a: 20 << 16,
                    d: 20 << 16,
                    ..SwfMatrix::IDENTITY
                },
                repeating: false,
                smoothed,
            }],
            line_styles: Vec::new(),
        },
        records: vec![
            // Clockwise on screen, the fill on the edges' right (inside): fill 1, as legacy 5.5
            // writes it. With fill 0 (outside) the real SWF Player draws nothing, though Ruffle
            // fills it.
            ShapeRecord::StyleChange(Box::new(StyleChange {
                move_to: Some((Twips(0), Twips(0))),
                fill_style0: Some(0),
                fill_style1: Some(1),
                line_style: Some(0),
                new_styles: None,
            })),
            edge(w, 0),
            edge(0, h),
            edge(-w, 0),
            edge(0, -h),
        ],
    }
}

/// How the authoring stage shows a video instance: its box (`frame`, left, top, right, bottom in
/// twips) and both diagonals, as hairlines (black here; drawn in the layer's outline colour).
pub fn video_shape((l, t, r, b): (i32, i32, i32, i32)) -> DefineShape {
    let rect = Rect {
        x_min: Twips(l),
        x_max: Twips(r),
        y_min: Twips(t),
        y_max: Twips(b),
    };
    let (w, h) = (r - l, b - t);
    let edge = |dx, dy| ShapeRecord::StraightEdge {
        dx: Twips(dx),
        dy: Twips(dy),
    };
    let move_to = |x, y| {
        ShapeRecord::StyleChange(Box::new(StyleChange {
            move_to: Some((Twips(x), Twips(y))),
            line_style: Some(1),
            ..Default::default()
        }))
    };
    let outline = DefineShape {
        version: 4,
        id: 0,
        shape_bounds: rect,
        edge_bounds: Some(rect),
        flags: ShapeFlags::default(),
        styles: ShapeStyles::default(),
        records: vec![
            move_to(l, t),
            edge(w, 0),
            edge(0, h),
            edge(-w, 0),
            edge(0, -h),
            edge(w, h),
            move_to(r, t),
            edge(-w, h),
        ],
    };
    outline_def(&outline, 0)
}

/// The shape of a rectangle or oval primitive (`DOMRectangleObject`, `DOMOvalObject`), in the
/// primitive's own space (its `x`, `y` included; its matrix is applied by the caller): the outline
/// legacy 5.5 gives it (`ide_geom::primitive`).
pub fn primitive_shape(p: &ide_model::Primitive, bitmaps: &mut BitmapIds<'_>) -> DefineShape {
    define_shape(&ide_geom::primitive::shape(p), bitmaps)
}

/// A converted shape drawn as outlines (a layer's outline view, Onion Skin Outlines): no
/// fills, every edge a one-pixel hairline in `color` (0xRRGGBB). Works on any converted
/// shape: drawn shapes, text, bitmaps (their rectangle) and primitives.
pub fn outline_def(def: &DefineShape, color: u32) -> DefineShape {
    let styles = || ShapeStyles {
        fill_styles: Vec::new(),
        line_styles: vec![LineStyle {
            width: Twips(0),
            fill: SwfFill::Solid(Rgba::new(
                (color >> 16) as u8,
                (color >> 8) as u8,
                color as u8,
                255,
            )),
            start_cap: CapStyle::Round,
            end_cap: CapStyle::Round,
            join: JoinStyle::Round,
            allow_scale_x: false,
            allow_scale_y: false,
            pixel_hinting: false,
            close_path: true,
        }],
    };
    let mut out = def.clone();
    out.styles = styles();
    let mut records = Vec::with_capacity(def.records.len() + 1);
    if !matches!(def.records.first(), Some(ShapeRecord::StyleChange(_))) {
        records.push(ShapeRecord::StyleChange(Box::new(StyleChange {
            line_style: Some(1),
            ..Default::default()
        })));
    }
    for r in &def.records {
        records.push(match r {
            ShapeRecord::StyleChange(c) => {
                let mut c = (**c).clone();
                c.fill_style0 = c.fill_style0.map(|_| 0);
                c.fill_style1 = c.fill_style1.map(|_| 0);
                c.line_style = Some(1);
                if c.new_styles.is_some() {
                    c.new_styles = Some(styles());
                }
                ShapeRecord::StyleChange(Box::new(c))
            }
            other => other.clone(),
        });
    }
    out.records = records;
    out
}

/// The records' extent, curves by their true extremes rounded to the nearest twip (as legacy 5.5
/// gives them: all 147 curved DefineShape4s of the shape publish batch).
pub fn bounds(records: &[crate::rec::ShapeRecord]) -> Option<crate::rec::Rect> {
    let (mut x, mut y) = (0i32, 0i32);
    let mut r: Option<(f64, f64, f64, f64)> = None;
    let mut add = |px: f64, py: f64| {
        r = Some(match r {
            None => (px, px, py, py),
            Some((a, b, c, d)) => (a.min(px), b.max(px), c.min(py), d.max(py)),
        });
    };
    for rec in records {
        match rec {
            crate::rec::ShapeRecord::StyleChange(c) => {
                if let Some((mx, my)) = c.move_to {
                    (x, y) = (mx.0, my.0);
                }
            }
            crate::rec::ShapeRecord::StraightEdge { dx, dy } => {
                add(f64::from(x), f64::from(y));
                (x, y) = (x + dx.0, y + dy.0);
                add(f64::from(x), f64::from(y));
            }
            crate::rec::ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let p0 = (f64::from(x), f64::from(y));
                let c = (
                    p0.0 + f64::from(control_dx.0),
                    p0.1 + f64::from(control_dy.0),
                );
                let p1 = (c.0 + f64::from(anchor_dx.0), c.1 + f64::from(anchor_dy.0));
                add(p0.0, p0.1);
                add(p1.0, p1.1);
                // Where the curve turns, per axis.
                let at = |a: f64, b: f64, e: f64| {
                    let den = a - 2.0 * b + e;
                    (den != 0.0)
                        .then(|| (a - b) / den)
                        .filter(|t| *t > 0.0 && *t < 1.0)
                };
                let q = |t: f64, a: f64, b: f64, e: f64| {
                    (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * b + t * t * e
                };
                if let Some(t) = at(p0.0, c.0, p1.0) {
                    add(q(t, p0.0, c.0, p1.0), q(t, p0.1, c.1, p1.1));
                }
                if let Some(t) = at(p0.1, c.1, p1.1) {
                    add(q(t, p0.0, c.0, p1.0), q(t, p0.1, c.1, p1.1));
                }
                (x, y) = (p1.0 as i32, p1.1 as i32);
            }
        }
    }
    let (a, b, c, d) = r?;
    Some(crate::rec::Rect {
        x_min: Twips(a.round() as i32),
        x_max: Twips(b.round() as i32),
        y_min: Twips(c.round() as i32),
        y_max: Twips(d.round() as i32),
    })
}

/// `d` mapped by the matrix `m` ([a, b, c, d] in 16.16, then tx, ty in twips): points rounded
/// to twips, fills' matrices composed, bounds made again (strokes keep their widths).
pub fn transformed(d: &crate::rec::DefineShape, m: [i32; 6]) -> crate::rec::DefineShape {
    if m == [1 << 16, 0, 0, 1 << 16, 0, 0] {
        return d.clone();
    }
    let k = |v: i32| f64::from(v) / 65536.0;
    let (a, b, c, e) = (k(m[0]), k(m[1]), k(m[2]), k(m[3]));
    let map = |x: f64, y: f64| {
        (
            (a * x + c * y + f64::from(m[4])).round() as i32,
            (b * x + e * y + f64::from(m[5])).round() as i32,
        )
    };
    let compose = |f: &mut crate::rec::Matrix| {
        let (fa, fb, fc, fd) = (k(f.a), k(f.b), k(f.c), k(f.d));
        let (tx, ty) = (f64::from(f.tx.0), f64::from(f.ty.0));
        let q = |v: f64| (v * 65536.0).round() as i32;
        f.a = q(a * fa + c * fb);
        f.b = q(b * fa + e * fb);
        f.c = q(a * fc + c * fd);
        f.d = q(b * fc + e * fd);
        f.tx = Twips((a * tx + c * ty + f64::from(m[4])).round() as i32);
        f.ty = Twips((b * tx + e * ty + f64::from(m[5])).round() as i32);
    };
    let fix = |s: &mut crate::rec::ShapeStyles| {
        for f in s
            .fill_styles
            .iter_mut()
            .chain(s.line_styles.iter_mut().map(|l| &mut l.fill))
        {
            match f {
                crate::rec::FillStyle::Solid(_) => {}
                crate::rec::FillStyle::LinearGradient(g)
                | crate::rec::FillStyle::RadialGradient(g)
                | crate::rec::FillStyle::FocalGradient { gradient: g, .. } => {
                    compose(&mut g.matrix)
                }
                crate::rec::FillStyle::Bitmap { matrix, .. } => compose(matrix),
            }
        }
    };
    let mut out = d.clone();
    fix(&mut out.styles);
    // The pen starts at 0,0, which moves: say where.
    match out.records.first_mut() {
        Some(crate::rec::ShapeRecord::StyleChange(c)) if c.move_to.is_none() => {
            c.move_to = Some((Twips(0), Twips(0)));
        }
        Some(crate::rec::ShapeRecord::StyleChange(_)) | None => {}
        Some(_) => out.records.insert(
            0,
            crate::rec::ShapeRecord::StyleChange(Box::new(crate::rec::StyleChange {
                move_to: Some((Twips(0), Twips(0))),
                ..Default::default()
            })),
        ),
    }
    let (mut x, mut y) = (0i32, 0i32);
    let mut at = map(0.0, 0.0);
    for r in &mut out.records {
        match r {
            crate::rec::ShapeRecord::StyleChange(s) => {
                if let Some(n) = &mut s.new_styles {
                    fix(n);
                }
                if let Some((mx, my)) = &mut s.move_to {
                    (x, y) = (mx.0, my.0);
                    at = map(f64::from(x), f64::from(y));
                    (*mx, *my) = (Twips(at.0), Twips(at.1));
                }
            }
            crate::rec::ShapeRecord::StraightEdge { dx, dy } => {
                (x, y) = (x + dx.0, y + dy.0);
                let p = map(f64::from(x), f64::from(y));
                (*dx, *dy) = (Twips(p.0 - at.0), Twips(p.1 - at.1));
                at = p;
            }
            crate::rec::ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let (cx, cy) = (x + control_dx.0, y + control_dy.0);
                (x, y) = (cx + anchor_dx.0, cy + anchor_dy.0);
                let pc = map(f64::from(cx), f64::from(cy));
                let p = map(f64::from(x), f64::from(y));
                (*control_dx, *control_dy) = (Twips(pc.0 - at.0), Twips(pc.1 - at.1));
                (*anchor_dx, *anchor_dy) = (Twips(p.0 - pc.0), Twips(p.1 - pc.1));
                at = p;
            }
        }
    }
    if let Some(r) = bounds(&out.records) {
        let old = *d.edge_bounds.as_ref().unwrap_or(&d.shape_bounds);
        let pad = old.x_min.0 - d.shape_bounds.x_min.0;
        out.shape_bounds = crate::rec::Rect {
            x_min: Twips(r.x_min.0 - pad),
            x_max: Twips(r.x_max.0 + pad),
            y_min: Twips(r.y_min.0 - pad),
            y_max: Twips(r.y_max.0 + pad),
        };
        if out.edge_bounds.is_some() {
            out.edge_bounds = Some(r);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ide_model::XmlNode;

    fn shape(xml: &str) -> Shape {
        Shape::from_xml(&ide_xfl::xml::parse(xml.as_bytes()).unwrap())
    }

    #[test]
    fn square_with_fill_and_stroke() {
        let s = shape(
            r##"<DOMShape><fills><FillStyle index="1"><SolidColor color="#FF0000" alpha="0.5"/></FillStyle></fills>
            <strokes><StrokeStyle index="1"><SolidStroke weight="2" caps="none"><fill><SolidColor/></fill></SolidStroke></StrokeStyle></strokes>
            <edges><Edge fillStyle1="1" strokeStyle="1" edges="!0 0|200 0!200 0|200 200!200 200[0 200 0 0"/></edges></DOMShape>"##,
        );
        let d = define_shape(&s, &mut |_| None);
        assert_eq!(
            d.styles.fill_styles,
            vec![SwfFill::Solid(Rgba::new(255, 0, 0, 128))]
        );
        assert_eq!(d.styles.line_styles[0].width, Twips(40));
        assert_eq!(d.styles.line_styles[0].start_cap, CapStyle::None);
        // One style change (with the move), then three segments without redundant moves.
        assert_eq!(d.records.len(), 4);
        let ShapeRecord::StyleChange(ch) = &d.records[0] else {
            panic!()
        };
        assert_eq!(ch.move_to, Some((Twips(0), Twips(0))));
        assert_eq!(
            (ch.fill_style0, ch.fill_style1, ch.line_style),
            (Some(0), Some(1), Some(1))
        );
        assert_eq!(
            d.records[3],
            ShapeRecord::CurvedEdge {
                control_dx: Twips(-200),
                control_dy: Twips(0),
                anchor_dx: Twips(0),
                anchor_dy: Twips(-200),
            }
        );
        assert_eq!(d.shape_bounds.x_max, Twips(220));
    }

    #[test]
    fn primitives() {
        let rect = ide_model::Primitive::from_xml(
            &ide_xfl::xml::parse(
                br##"<DOMRectangleObject objectWidth="100" objectHeight="50" x="10" y="20" lockFlag="true" topLeftRadius="10"><fill><SolidColor color="#FFFFFF"/></fill></DOMRectangleObject>"##,
            )
            .unwrap(),
        );
        let d = define_shape_bounds(&primitive_shape(&rect, &mut |_| None));
        assert_eq!(d, (200, 400, 2200, 1400));
        let oval = ide_model::Primitive::from_xml(
            &ide_xfl::xml::parse(br##"<DOMOvalObject objectWidth="40" objectHeight="20" x="0" y="0"><fill><SolidColor/></fill></DOMOvalObject>"##)
                .unwrap(),
        );
        let s = primitive_shape(&oval, &mut |_| None);
        // A full ellipse: one move and eight 45-degree quadratics.
        assert_eq!(s.records.len(), 9);
        assert_eq!(define_shape_bounds(&s).2, 800);
    }

    fn define_shape_bounds(d: &DefineShape) -> (i32, i32, i32, i32) {
        let b = d.edge_bounds.unwrap();
        (b.x_min.0, b.y_min.0, b.x_max.0, b.y_max.0)
    }

    #[test]
    fn colors() {
        assert_eq!(color(Some("#0080FF"), None), Rgba::new(0, 128, 255, 255));
        assert_eq!(color(None, Some(0.0)), Rgba::new(0, 0, 0, 0));
    }
}
