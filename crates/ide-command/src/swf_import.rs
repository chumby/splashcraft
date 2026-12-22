//! File ▸ Import of a SWF, as legacy 5.5 imports one (`src.swf`, published from `src.fla`, imported
//! to the stage and to the library):
//!
//! - The main timeline becomes keyframes on one layer, a keyframe for every SWF frame, the
//!   elements in depth order. To the library, they go into a new movie clip named after the
//!   file, and nothing is placed.
//! - A character placed on more than one frame (counting every timeline) becomes a graphic
//!   symbol "Symbol N", placed as an instance with the placement's matrix and colour
//!   transform; so does every sprite and button. A shape or text placed on one frame only,
//!   and every frame of a shape tween (a morph at its ratio), is put in place as a group (a
//!   text as static text) with the placement's matrix applied.
//! - A sprite's symbol holds its first frame only; a button's its Up state. A symbol whose
//!   frame holds one shape holds it as a plain shape.
//! - Bitmaps become "Bitmap N" items (Photo compression, the data lossless), used by the
//!   shapes' bitmap fills; bitmap fills of missing bitmaps (id 65535) are left out.
//! - Static text keeps its characters (by the font's code table), font name, size and colour.
//!   Dynamic and input text, sounds, video, scripts, frame labels, filters and blend modes
//!   are dropped.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::{Command, Error, FramePath, ImportError, PageElement, symbol};
use ide_model::{Document, LibItem};

/// What a character id stands for.
enum Char<'a> {
    Shape(&'a swf::Shape),
    Morph(&'a swf::DefineMorphShape),
    Sprite(&'a swf::Sprite<'a>),
    Button(&'a swf::Button<'a>),
    Text(&'a swf::Text),
    /// A font: its name and each glyph's character code (DefineFont2/3, or DefineFont with
    /// its DefineFontInfo).
    Font(String, Vec<u16>),
    /// A bitmap's `bin` data, size and whether it is a JPEG.
    Bitmap(Vec<u8>, u32, u32, bool),
}

/// A display-list entry.
#[derive(Clone)]
pub(crate) struct Placed {
    pub(crate) id: u16,
    pub(crate) matrix: [f64; 6],
    pub(crate) cxform: Option<swf::ColorTransform>,
    pub(crate) ratio: u16,
    pub(crate) depth: u16,
    /// A mask: the depths it clips, up to this one.
    pub(crate) clip: Option<u16>,
}

pub(crate) const IDENT: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(crate) fn mat(m: &swf::Matrix) -> [f64; 6] {
    [
        m.a.to_f64(),
        m.b.to_f64(),
        m.c.to_f64(),
        m.d.to_f64(),
        f64::from(m.tx.get()) / 20.0,
        f64::from(m.ty.get()) / 20.0,
    ]
}

/// `o` after `i` (translations in pixels).
pub(crate) fn compose(o: [f64; 6], i: [f64; 6]) -> [f64; 6] {
    [
        o[0] * i[0] + o[2] * i[1],
        o[1] * i[0] + o[3] * i[1],
        o[0] * i[2] + o[2] * i[3],
        o[1] * i[2] + o[3] * i[3],
        o[0] * i[4] + o[2] * i[5] + o[4],
        o[1] * i[4] + o[3] * i[5] + o[5],
    ]
}

/// A point in twips through `m`.
fn apply(m: [f64; 6], x: f64, y: f64) -> (f64, f64) {
    (
        m[0] * x + m[2] * y + m[4] * 20.0,
        m[1] * x + m[3] * y + m[5] * 20.0,
    )
}

fn num(v: f64) -> String {
    let r = (v * 1e6).round() / 1e6;
    let r = if r == 0.0 { 0.0 } else { r };
    format!("{r}")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `<matrix><Matrix …/></matrix>`, empty for the identity.
fn matrix_xml(m: [f64; 6]) -> String {
    let mut a = String::new();
    for (k, (name, def)) in [
        ("a", 1.0),
        ("b", 0.0),
        ("c", 0.0),
        ("d", 1.0),
        ("tx", 0.0),
        ("ty", 0.0),
    ]
    .into_iter()
    .enumerate()
    {
        if (m[k] - def).abs() > 1e-9 {
            a.push_str(&format!(" {name}=\"{}\"", num(m[k])));
        }
    }
    if a.is_empty() {
        String::new()
    } else {
        format!("<matrix><Matrix{a}/></matrix>")
    }
}

fn color_attrs(c: &swf::Color, color: &str, alpha: &str) -> String {
    let mut s = String::new();
    if (c.r, c.g, c.b) != (0, 0, 0) {
        s.push_str(&format!(" {color}=\"#{:02X}{:02X}{:02X}\"", c.r, c.g, c.b));
    }
    if c.a != 255 {
        s.push_str(&format!(" {alpha}=\"{}\"", num(f64::from(c.a) / 255.0)));
    }
    s
}

fn cxform_xml(c: &swf::ColorTransform) -> String {
    let mut a = String::new();
    for (name, v, def) in [
        ("alphaMultiplier", c.a_multiply.to_f64(), 1.0),
        ("redMultiplier", c.r_multiply.to_f64(), 1.0),
        ("greenMultiplier", c.g_multiply.to_f64(), 1.0),
        ("blueMultiplier", c.b_multiply.to_f64(), 1.0),
        ("alphaOffset", f64::from(c.a_add), 0.0),
        ("redOffset", f64::from(c.r_add), 0.0),
        ("greenOffset", f64::from(c.g_add), 0.0),
        ("blueOffset", f64::from(c.b_add), 0.0),
    ] {
        if (v - def).abs() > 1e-9 {
            a.push_str(&format!(" {name}=\"{}\"", num(v)));
        }
    }
    if a.is_empty() {
        String::new()
    } else {
        format!("<color><Color{a}/></color>")
    }
}

// ---------------------------------------------------------------------------------------
// Shapes.

/// One drawing command, absolute twips.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64),
}

/// A shape's records as styles changes and segments.
pub(crate) enum Rec {
    /// New fill0, fill1, line (local indices, 0 none), and the style lists' new base.
    Styles(
        Option<u32>,
        Option<u32>,
        Option<u32>,
        Option<(Vec<swf::FillStyle>, Vec<swf::LineStyle>)>,
    ),
    Seg(Seg),
}

pub(crate) fn recs(records: &[swf::ShapeRecord]) -> Vec<Rec> {
    let (mut x, mut y) = (0.0, 0.0);
    let mut out = Vec::new();
    for r in records {
        match r {
            swf::ShapeRecord::StyleChange(c) => {
                let new = c
                    .new_styles
                    .as_ref()
                    .map(|s| (s.fill_styles.clone(), s.line_styles.clone()));
                if c.fill_style_0.is_some()
                    || c.fill_style_1.is_some()
                    || c.line_style.is_some()
                    || new.is_some()
                {
                    out.push(Rec::Styles(
                        c.fill_style_0,
                        c.fill_style_1,
                        c.line_style,
                        new,
                    ));
                }
                if let Some(p) = c.move_to {
                    x = f64::from(p.x.get());
                    y = f64::from(p.y.get());
                    out.push(Rec::Seg(Seg::Move(x, y)));
                }
            }
            swf::ShapeRecord::StraightEdge { delta } => {
                x += f64::from(delta.dx.get());
                y += f64::from(delta.dy.get());
                out.push(Rec::Seg(Seg::Line(x, y)));
            }
            swf::ShapeRecord::CurvedEdge {
                control_delta,
                anchor_delta,
            } => {
                let cx = x + f64::from(control_delta.dx.get());
                let cy = y + f64::from(control_delta.dy.get());
                x = cx + f64::from(anchor_delta.dx.get());
                y = cy + f64::from(anchor_delta.dy.get());
                out.push(Rec::Seg(Seg::Curve(cx, cy, x, y)));
            }
        }
    }
    out
}

/// What a shape's XML is made from.
pub(crate) struct ShapeSrc {
    pub(crate) fills: Vec<swf::FillStyle>,
    pub(crate) lines: Vec<swf::LineStyle>,
    pub(crate) recs: Vec<Rec>,
    /// A morph: legacy 5.5 publishes every fill as fill 0 whatever its side, so each edge's fill
    /// goes on the side it really lies on.
    pub(crate) fix_sides: bool,
}

fn gradient_xml(kind: &str, g: &swf::Gradient, m: [f64; 6], focal: Option<f64>) -> String {
    let mut attrs = String::new();
    match g.spread {
        swf::GradientSpread::Reflect => attrs.push_str(" spreadMethod=\"reflect\""),
        swf::GradientSpread::Repeat => attrs.push_str(" spreadMethod=\"repeat\""),
        swf::GradientSpread::Pad => {}
    }
    if g.interpolation == swf::GradientInterpolation::LinearRgb {
        attrs.push_str(" interpolationMethod=\"linearRGB\"");
    }
    if let Some(f) = focal.filter(|f| *f != 0.0) {
        attrs.push_str(&format!(" focalPointRatio=\"{}\"", num(f)));
    }
    let entries: String = g
        .records
        .iter()
        .map(|r| {
            format!(
                "<GradientEntry{} ratio=\"{}\"/>",
                color_attrs(&r.color, "color", "alpha"),
                num(f64::from(r.ratio) / 255.0)
            )
        })
        .collect();
    format!(
        "<{kind}{attrs}>{}{entries}</{kind}>",
        matrix_xml(compose(m, mat(&g.matrix)))
    )
}

/// A fill's XML, its gradient or bitmap matrix composed with `m`; `None` for a bitmap fill
/// of a bitmap that isn't there.
fn fill_xml(
    f: &swf::FillStyle,
    m: [f64; 6],
    bitmap: &mut dyn FnMut(u16) -> Option<String>,
) -> Option<String> {
    Some(match f {
        swf::FillStyle::Color(c) => format!("<SolidColor{}/>", color_attrs(c, "color", "alpha")),
        swf::FillStyle::LinearGradient(g) => gradient_xml("LinearGradient", g, m, None),
        swf::FillStyle::RadialGradient(g) => gradient_xml("RadialGradient", g, m, None),
        swf::FillStyle::FocalGradient {
            gradient,
            focal_point,
        } => gradient_xml("RadialGradient", gradient, m, Some(focal_point.to_f64())),
        swf::FillStyle::Bitmap {
            id,
            matrix,
            is_repeating,
            ..
        } => {
            let name = bitmap(*id)?;
            format!(
                "<BitmapFill bitmapPath=\"{}\"{}>{}</BitmapFill>",
                esc(&name),
                if *is_repeating {
                    ""
                } else {
                    " bitmapIsClipped=\"true\""
                },
                matrix_xml(compose(m, mat(matrix)))
            )
        }
    })
}

fn line_xml(
    l: &swf::LineStyle,
    m: [f64; 6],
    bitmap: &mut dyn FnMut(u16) -> Option<String>,
) -> String {
    let w = f64::from(l.width().get()) / 20.0;
    let mut a = String::new();
    // Scale None is no `scaleMode`.
    let scale = match (l.allow_scale_x(), l.allow_scale_y()) {
        (true, true) => Some("normal"),
        (false, false) => None,
        (true, false) => Some("horizontal"),
        (false, true) => Some("vertical"),
    };
    if let Some(scale) = scale {
        a.push_str(&format!(" scaleMode=\"{scale}\""));
    }
    if w == 0.0 {
        a.push_str(" solidStyle=\"hairline\"");
    } else if (w - 1.0).abs() > 1e-9 {
        a.push_str(&format!(" weight=\"{}\"", num(w)));
    }
    match l.start_cap() {
        swf::LineCapStyle::None => a.push_str(" caps=\"none\""),
        swf::LineCapStyle::Square => a.push_str(" caps=\"square\""),
        swf::LineCapStyle::Round => {}
    }
    match l.join_style() {
        swf::LineJoinStyle::Bevel => a.push_str(" joints=\"bevel\""),
        swf::LineJoinStyle::Miter(k) => {
            a.push_str(&format!(
                " joints=\"miter\" miterLimit=\"{}\"",
                num(k.to_f64())
            ));
        }
        swf::LineJoinStyle::Round => {}
    }
    if l.is_pixel_hinted() {
        a.push_str(" pixelHinting=\"true\"");
    }
    let fill = fill_xml(l.fill_style(), m, bitmap).unwrap_or_else(|| "<SolidColor/>".into());
    format!("<SolidStroke{a}><fill>{fill}</fill></SolidStroke>")
}

/// A `<DOMShape>` from SWF shape records, its points through `m` (pixels).
fn shape_xml(src: &ShapeSrc, m: [f64; 6], bitmap: &mut dyn FnMut(u16) -> Option<String>) -> String {
    let mut fills_xml = String::new();
    let mut strokes_xml = String::new();
    // Local style index → global (0: none), per style list.
    let (mut fill_map, mut line_map): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
    let (mut nf, mut nl) = (0u32, 0u32);
    let mut add_styles = |fills: &[swf::FillStyle],
                          lines: &[swf::LineStyle],
                          fill_map: &mut Vec<u32>,
                          line_map: &mut Vec<u32>| {
        fill_map.clear();
        line_map.clear();
        for f in fills {
            match fill_xml(f, m, bitmap) {
                Some(x) => {
                    nf += 1;
                    fills_xml.push_str(&format!("<FillStyle index=\"{nf}\">{x}</FillStyle>"));
                    fill_map.push(nf);
                }
                None => fill_map.push(0),
            }
        }
        for l in lines {
            nl += 1;
            strokes_xml.push_str(&format!(
                "<StrokeStyle index=\"{nl}\">{}</StrokeStyle>",
                line_xml(l, m, bitmap)
            ));
            line_map.push(nl);
        }
    };
    add_styles(&src.fills, &src.lines, &mut fill_map, &mut line_map);
    let pt = |x: f64, y: f64| {
        let (x, y) = apply(m, x, y);
        (x.round() as i64, y.round() as i64)
    };
    // Segments with their styles, in twips through `m`.
    type P = Pt;
    let mut segs: Vec<SegStyled> = Vec::new();
    let (mut f0, mut f1, mut ln) = (0u32, 0u32, 0u32);
    let mut pos = (0.0, 0.0);
    for r in &src.recs {
        match r {
            Rec::Styles(a, b, c, new) => {
                if let Some((fl, ll)) = new {
                    add_styles(fl, ll, &mut fill_map, &mut line_map);
                    f0 = 0;
                    f1 = 0;
                    ln = 0;
                }
                let g = |map: &[u32], i: u32| {
                    if i == 0 {
                        0
                    } else {
                        map.get(i as usize - 1).copied().unwrap_or(0)
                    }
                };
                if let Some(a) = a {
                    f0 = g(&fill_map, *a);
                }
                if let Some(b) = b {
                    f1 = g(&fill_map, *b);
                }
                if let Some(c) = c {
                    ln = g(&line_map, *c);
                }
            }
            Rec::Seg(Seg::Move(x, y)) => pos = (*x, *y),
            Rec::Seg(Seg::Line(x, y)) => {
                segs.push((f0, f1, ln, pt(pos.0, pos.1), None, pt(*x, *y)));
                pos = (*x, *y);
            }
            Rec::Seg(Seg::Curve(cx, cy, x, y)) => {
                segs.push((f0, f1, ln, pt(pos.0, pos.1), Some(pt(*cx, *cy)), pt(*x, *y)));
                pos = (*x, *y);
            }
        }
    }
    // The same edge drawn twice (a morph draws strokes and fills apart): one edge with both, as
    // legacy 5.5 imports it; reversed, its fill sides swap.
    let mut merged: Vec<SegStyled> = Vec::new();
    let mut at: HashMap<(P, Option<P>, P), usize> = HashMap::new();
    for (a, b, c, from, ctrl, to) in segs {
        if from == to && ctrl.is_none() {
            continue;
        }
        let (k, rev) = if (from, ctrl, to) <= (to, ctrl, from) {
            ((from, ctrl, to), false)
        } else {
            ((to, ctrl, from), true)
        };
        match at.get(&k) {
            Some(&i) => {
                let e = &mut merged[i];
                let same = e.3 == from;
                let (a, b) = if same { (a, b) } else { (b, a) };
                if e.0 == 0 {
                    e.0 = a;
                }
                if e.1 == 0 {
                    e.1 = b;
                }
                if e.2 == 0 {
                    e.2 = c;
                }
            }
            None => {
                let _ = rev;
                at.insert(k, merged.len());
                merged.push((a, b, c, from, ctrl, to));
            }
        }
    }
    if src.fix_sides {
        fix_sides(&mut merged);
    }
    let mut edges_xml = String::new();
    let mut run: Option<(u32, u32, u32)> = None;
    let mut cmds = String::new();
    let mut cur: Option<P> = None;
    let flush = |cmds: &mut String, run: Option<(u32, u32, u32)>, out: &mut String| {
        if let Some((f0, f1, ln)) = run
            && !cmds.is_empty()
            && (f0 | f1 | ln) != 0
        {
            let mut a = String::new();
            if f0 != 0 {
                a.push_str(&format!(" fillStyle0=\"{f0}\""));
            }
            if f1 != 0 {
                a.push_str(&format!(" fillStyle1=\"{f1}\""));
            }
            if ln != 0 {
                a.push_str(&format!(" strokeStyle=\"{ln}\""));
            }
            out.push_str(&format!("<Edge{a} edges=\"{cmds}\"/>"));
        }
        cmds.clear();
    };
    for (a, b, c, from, ctrl, to) in merged {
        if run != Some((a, b, c)) {
            flush(&mut cmds, run, &mut edges_xml);
            run = Some((a, b, c));
            cur = None;
        }
        if cur != Some(from) {
            cmds.push_str(&format!("!{} {}", from.0, from.1));
        }
        match ctrl {
            None => cmds.push_str(&format!("|{} {}", to.0, to.1)),
            Some(q) => cmds.push_str(&format!("[{} {} {} {}", q.0, q.1, to.0, to.1)),
        }
        cur = Some(to);
    }
    flush(&mut cmds, run, &mut edges_xml);
    let mut out = String::from("<DOMShape>");
    if !fills_xml.is_empty() {
        out.push_str(&format!("<fills>{fills_xml}</fills>"));
    }
    if !strokes_xml.is_empty() {
        out.push_str(&format!("<strokes>{strokes_xml}</strokes>"));
    }
    if !edges_xml.is_empty() {
        out.push_str(&format!("<edges>{edges_xml}</edges>"));
    }
    out.push_str("</DOMShape>");
    out
}

type Pt = (i64, i64);
/// An edge with its fill 0, fill 1 and stroke: start, control, end.
type SegStyled = (u32, u32, u32, Pt, Option<Pt>, Pt);
/// A straight piece of a flattened edge.
type Piece = ((f64, f64), (f64, f64));

/// Puts each edge's fill on the side where that fill's region (even-odd over the edges
/// carrying it) is.
fn fix_sides(segs: &mut [SegStyled]) {
    // Each fill's edges, flattened.
    let flat = |from: Pt, ctrl: Option<Pt>, to: Pt| -> Vec<Piece> {
        let f = |p: Pt| (p.0 as f64, p.1 as f64);
        match ctrl {
            None => vec![(f(from), f(to))],
            Some(c) => {
                let (a, b, q) = (f(from), f(c), f(to));
                let pt = |t: f64| {
                    let u = 1.0 - t;
                    (
                        u * u * a.0 + 2.0 * u * t * b.0 + t * t * q.0,
                        u * u * a.1 + 2.0 * u * t * b.1 + t * t * q.1,
                    )
                };
                (0..8)
                    .map(|k| (pt(k as f64 / 8.0), pt((k + 1) as f64 / 8.0)))
                    .collect()
            }
        }
    };
    let mut regions: HashMap<u32, Vec<Piece>> = HashMap::new();
    for s in segs.iter() {
        for f in [s.0, s.1] {
            if f != 0 {
                regions.entry(f).or_default().extend(flat(s.3, s.4, s.5));
            }
        }
    }
    let inside = |lines: &[Piece], p: (f64, f64)| {
        let mut n = false;
        for &((x0, y0), (x1, y1)) in lines {
            if (y0 > p.1) != (y1 > p.1) && p.0 < x0 + (p.1 - y0) * (x1 - x0) / (y1 - y0) {
                n = !n;
            }
        }
        n
    };
    for s in segs.iter_mut() {
        let f = match (s.0, s.1) {
            (0, 0) => continue,
            (f, 0) | (0, f) => f,
            _ => continue,
        };
        // A point just left of the edge's middle (y down: left of rightwards is up).
        let mid = match s.4 {
            None => (
                ((s.3).0 + (s.5).0) as f64 / 2.0,
                ((s.3).1 + (s.5).1) as f64 / 2.0,
            ),
            Some(c) => (
                ((s.3).0 + 2 * c.0 + (s.5).0) as f64 / 4.0,
                ((s.3).1 + 2 * c.1 + (s.5).1) as f64 / 4.0,
            ),
        };
        let (dx, dy) = match s.4 {
            None => (((s.5).0 - (s.3).0) as f64, ((s.5).1 - (s.3).1) as f64),
            Some(_) => (((s.5).0 - (s.3).0) as f64, ((s.5).1 - (s.3).1) as f64),
        };
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            continue;
        }
        let left = (mid.0 + dy / len * 2.0, mid.1 - dx / len * 2.0);
        if inside(&regions[&f], left) {
            (s.0, s.1) = (f, 0);
        } else {
            (s.0, s.1) = (0, f);
        }
    }
}

pub(crate) fn shape_src(s: &swf::Shape) -> ShapeSrc {
    ShapeSrc {
        fills: s.styles.fill_styles.clone(),
        lines: s.styles.line_styles.clone(),
        recs: recs(&s.shape),
        fix_sides: false,
    }
}

// Morphs.

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn lerp_color(a: &swf::Color, b: &swf::Color, t: f64) -> swf::Color {
    let l = |x: u8, y: u8| lerp(f64::from(x), f64::from(y), t).round() as u8;
    swf::Color {
        r: l(a.r, b.r),
        g: l(a.g, b.g),
        b: l(a.b, b.b),
        a: l(a.a, b.a),
    }
}

fn lerp_matrix(a: &swf::Matrix, b: &swf::Matrix, t: f64) -> swf::Matrix {
    let f =
        |x: swf::Fixed16, y: swf::Fixed16| swf::Fixed16::from_f64(lerp(x.to_f64(), y.to_f64(), t));
    let tw = |x: swf::Twips, y: swf::Twips| {
        swf::Twips::new(lerp(f64::from(x.get()), f64::from(y.get()), t).round() as i32)
    };
    swf::Matrix {
        a: f(a.a, b.a),
        b: f(a.b, b.b),
        c: f(a.c, b.c),
        d: f(a.d, b.d),
        tx: tw(a.tx, b.tx),
        ty: tw(a.ty, b.ty),
    }
}

fn lerp_gradient(a: &swf::Gradient, b: &swf::Gradient, t: f64) -> swf::Gradient {
    let mut g = a.clone();
    g.matrix = lerp_matrix(&a.matrix, &b.matrix, t);
    for (r, e) in g.records.iter_mut().zip(&b.records) {
        r.ratio = lerp(f64::from(r.ratio), f64::from(e.ratio), t).round() as u8;
        r.color = lerp_color(&r.color, &e.color, t);
    }
    g
}

fn lerp_fill(a: &swf::FillStyle, b: &swf::FillStyle, t: f64) -> swf::FillStyle {
    use swf::FillStyle as F;
    match (a, b) {
        (F::Color(x), F::Color(y)) => F::Color(lerp_color(x, y, t)),
        (F::LinearGradient(x), F::LinearGradient(y)) => F::LinearGradient(lerp_gradient(x, y, t)),
        (F::RadialGradient(x), F::RadialGradient(y)) => F::RadialGradient(lerp_gradient(x, y, t)),
        (
            F::FocalGradient {
                gradient: x,
                focal_point: p,
            },
            F::FocalGradient {
                gradient: y,
                focal_point: q,
            },
        ) => F::FocalGradient {
            gradient: lerp_gradient(x, y, t),
            focal_point: swf::Fixed8::from_f64(lerp(p.to_f64(), q.to_f64(), t)),
        },
        (
            F::Bitmap {
                id,
                matrix,
                is_smoothed,
                is_repeating,
            },
            F::Bitmap { matrix: m2, .. },
        ) => F::Bitmap {
            id: *id,
            matrix: lerp_matrix(matrix, m2, t),
            is_smoothed: *is_smoothed,
            is_repeating: *is_repeating,
        },
        _ => a.clone(),
    }
}

/// A morph shape at `ratio` (0–65535).
pub(crate) fn morph_src(m: &swf::DefineMorphShape, ratio: u16) -> ShapeSrc {
    let t = f64::from(ratio) / 65535.0;
    let fills = m
        .start
        .fill_styles
        .iter()
        .zip(&m.end.fill_styles)
        .map(|(a, b)| lerp_fill(a, b, t))
        .collect();
    let lines = m
        .start
        .line_styles
        .iter()
        .zip(&m.end.line_styles)
        .map(|(a, b)| {
            let w = lerp(f64::from(a.width().get()), f64::from(b.width().get()), t).round();
            a.clone()
                .with_width(swf::Twips::new(w as i32))
                .with_fill_style(lerp_fill(a.fill_style(), b.fill_style(), t))
        })
        .collect();
    let start = recs(&m.start.shape);
    let end: Vec<Seg> = recs(&m.end.shape)
        .into_iter()
        .filter_map(|r| match r {
            Rec::Seg(s) => Some(s),
            Rec::Styles(..) => None,
        })
        .collect();
    let mut e = end.into_iter().peekable();
    let mut out = Vec::new();
    let mut end_pos = (0.0, 0.0);
    let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let mut start_pos = (0.0, 0.0);
    for r in start {
        match r {
            Rec::Styles(..) => out.push(r),
            Rec::Seg(Seg::Move(x, y)) => {
                start_pos = (x, y);
                if let Some(Seg::Move(ex, ey)) = e.peek().copied() {
                    e.next();
                    end_pos = (ex, ey);
                }
                out.push(Rec::Seg(Seg::Move(
                    lerp(x, end_pos.0, t),
                    lerp(y, end_pos.1, t),
                )));
            }
            Rec::Seg(s) => {
                // The end's matching edge (skipping its moves).
                while let Some(Seg::Move(ex, ey)) = e.peek().copied() {
                    e.next();
                    end_pos = (ex, ey);
                }
                let (sc, sa) = match s {
                    Seg::Line(x, y) => (mid(start_pos, (x, y)), (x, y)),
                    Seg::Curve(cx, cy, x, y) => ((cx, cy), (x, y)),
                    Seg::Move(..) => unreachable!(),
                };
                let es = e.next().unwrap_or(Seg::Line(end_pos.0, end_pos.1));
                let (ec, ea) = match es {
                    Seg::Line(x, y) => (mid(end_pos, (x, y)), (x, y)),
                    Seg::Curve(cx, cy, x, y) => ((cx, cy), (x, y)),
                    Seg::Move(x, y) => ((x, y), (x, y)),
                };
                let both_lines = matches!(s, Seg::Line(..)) && matches!(es, Seg::Line(..));
                let a = (lerp(sa.0, ea.0, t), lerp(sa.1, ea.1, t));
                out.push(Rec::Seg(if both_lines {
                    Seg::Line(a.0, a.1)
                } else {
                    Seg::Curve(lerp(sc.0, ec.0, t), lerp(sc.1, ec.1, t), a.0, a.1)
                }));
                start_pos = sa;
                end_pos = ea;
            }
        }
    }
    ShapeSrc {
        fills,
        lines,
        recs: out,
        fix_sides: true,
    }
}

// ---------------------------------------------------------------------------------------
// Timelines.

/// A timeline's frames: what is on the display list at each, by depth.
pub(crate) fn frames(tags: &[swf::Tag<'_>]) -> Vec<Vec<Placed>> {
    let mut list: BTreeMap<u16, Placed> = BTreeMap::new();
    let mut out = Vec::new();
    for t in tags {
        match t {
            swf::Tag::PlaceObject(p) => {
                let new_id = match p.action {
                    swf::PlaceObjectAction::Place(id) | swf::PlaceObjectAction::Replace(id) => {
                        Some(id)
                    }
                    _ => None,
                };
                let fresh = matches!(p.action, swf::PlaceObjectAction::Place(_));
                let e = match (list.get(&p.depth), new_id) {
                    (Some(old), Some(id)) if !fresh => Placed { id, ..old.clone() },
                    (Some(old), None) => old.clone(),
                    (_, Some(id)) => Placed {
                        id,
                        matrix: IDENT,
                        cxform: None,
                        ratio: 0,
                        depth: p.depth,
                        clip: None,
                    },
                    (None, None) => continue,
                };
                let mut e = e;
                if let Some(m) = &p.matrix {
                    e.matrix = mat(m);
                }
                if let Some(c) = &p.color_transform {
                    e.cxform = Some(*c);
                }
                if let Some(r) = p.ratio {
                    e.ratio = r;
                }
                if let Some(c) = p.clip_depth {
                    e.clip = Some(c);
                }
                list.insert(p.depth, e);
            }
            swf::Tag::RemoveObject(r) => {
                list.remove(&r.depth);
            }
            swf::Tag::ShowFrame => out.push(list.values().cloned().collect()),
            _ => {}
        }
    }
    out
}

/// Builds the import: symbols, bitmaps and the main timeline's frames.
struct Ctx<'a> {
    chars: HashMap<u16, Char<'a>>,
    uses: HashMap<u16, usize>,
    /// The document as the import changes it (for names and item IDs).
    doc: Document,
    cmds: Vec<Command>,
    symbols: HashMap<u16, String>,
    bitmaps: HashMap<u16, String>,
    media: ide_model::List<LibItem>,
    files: Vec<(String, Option<ide_model::Shared<Vec<u8>>>)>,
    /// Names given out (a library import's movie clip's).
    reserved: HashSet<String>,
    now: u64,
}

impl Ctx<'_> {
    fn taken(&self, n: &str) -> bool {
        self.reserved.contains(n)
            || symbol::name_taken(&self.doc, n)
            || self.media.iter().any(|m| m.name.as_deref() == Some(n))
    }

    fn next_symbol_name(&self) -> String {
        (1..)
            .map(|n| format!("Symbol {n}"))
            .find(|n| !self.taken(n))
            .unwrap_or_default()
    }

    /// Bitmap `id`'s library name (made on first use).
    fn bitmap(&mut self, id: u16) -> Option<String> {
        if let Some(n) = self.bitmaps.get(&id) {
            return Some(n.clone());
        }
        let Some(Char::Bitmap(dat, w, h, jpeg)) = self.chars.get(&id) else {
            return None;
        };
        let (dat, w, h, jpeg) = (dat.clone(), *w, *h, *jpeg);
        let name = (1..)
            .map(|n| format!("Bitmap {n}"))
            .find(|n| !self.taken(n))
            .unwrap_or_default();
        let href = crate::next_data_href(&self.media, self.now);
        let id_str = format!("{:08x}-{:08x}", self.now, self.media.iter().count() + 1);
        // As legacy 5.5 writes them (Photo compression, its odd href kept).
        self.media.push(LibItem {
            kind: "DOMBitmapItem".into(),
            name: Some(name.clone()),
            item_id: Some(id_str),
            source_external_filepath: Some(format!("./LIBRARY/{name}")),
            source_last_imported: Some(self.now),
            original_compression_type: (!jpeg).then(|| "lossless".into()),
            quality: Some(50),
            href: Some(format!("{name}./LIBRARY/{name}")),
            bitmap_data_href: Some(href.clone()),
            frame_right: Some(f64::from(w) * 20.0),
            frame_bottom: Some(f64::from(h) * 20.0),
            ..Default::default()
        });
        self.files.push((format!("bin/{href}"), Some(dat.into())));
        self.bitmaps.insert(id, name.clone());
        Some(name)
    }

    fn shape(&mut self, src: &ShapeSrc, m: [f64; 6]) -> String {
        let mut names: HashMap<u16, Option<String>> = HashMap::new();
        // Bitmap names first (the closure can't borrow self).
        for r in src
            .fills
            .iter()
            .chain(src.lines.iter().map(swf::LineStyle::fill_style))
            .chain(src.recs.iter().flat_map(|r| {
                match r {
                    Rec::Styles(_, _, _, Some((f, l))) => f
                        .iter()
                        .chain(l.iter().map(swf::LineStyle::fill_style))
                        .collect::<Vec<_>>(),
                    _ => Vec::new(),
                }
            }))
        {
            if let swf::FillStyle::Bitmap { id, .. } = r {
                let n = self.bitmap(*id);
                names.insert(*id, n);
            }
        }
        shape_xml(src, m, &mut |id| names.get(&id).cloned().flatten())
    }

    /// Static text from a DefineText, placed by `m`.
    fn text(&self, t: &swf::Text, m: [f64; 6]) -> String {
        let mut runs = String::new();
        let (mut width, mut line_w) = (0.0f64, 0.0f64);
        let mut lines = 0usize;
        let mut last_y = None;
        let (mut font, mut color, mut height) = (None, swf::Color::BLACK, 240i32);
        let mut size_px = 12.0;
        for r in &t.records {
            if let Some(f) = r.font_id {
                font = Some(f);
            }
            if let Some(c) = r.color {
                color = c;
            }
            if let Some(h) = r.height {
                height = h.get();
            }
            size_px = f64::from(height) / 20.0;
            let mut chars = String::new();
            if let Some(y) = r.y_offset {
                if last_y.is_some_and(|l| l != y.get()) {
                    chars.push('\r');
                    width = width.max(line_w);
                    line_w = 0.0;
                }
                if last_y != Some(y.get()) {
                    lines += 1;
                }
                last_y = Some(y.get());
            }
            let f = font.and_then(|f| match self.chars.get(&f) {
                Some(Char::Font(name, codes)) => Some((name, codes)),
                _ => None,
            });
            for g in &r.glyphs {
                let ch = f
                    .and_then(|f| f.1.get(g.index as usize))
                    .and_then(|&c| char::from_u32(u32::from(c)))
                    .unwrap_or('?');
                chars.push(ch);
                line_w += f64::from(g.advance) / 20.0;
            }
            if chars.is_empty() {
                continue;
            }
            let face = f
                .map(|f| f.0.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "_sans".into());
            let size = if (size_px - 12.0).abs() > 1e-9 {
                format!(" size=\"{}\"", num(size_px))
            } else {
                String::new()
            };
            runs.push_str(&format!(
                "<DOMTextRun><characters>{}</characters><textAttrs><DOMTextAttrs aliasText=\"false\"{size} face=\"{}\"{}/></textAttrs></DOMTextRun>",
                esc(&chars),
                esc(&face),
                color_attrs(&color, "fillColor", "alpha").replace(" fillColor=\"#000000\"", "")
            ));
        }
        width = width.max(line_w);
        let h = size_px * lines.max(1) as f64;
        format!(
            "<DOMStaticText width=\"{}\" height=\"{}\" autoExpand=\"true\" isSelectable=\"false\">{}<textRuns>{runs}</textRuns></DOMStaticText>",
            num((width * 20.0).round() / 20.0),
            num(h),
            matrix_xml(m)
        )
    }

    /// Character `id`'s symbol name (made on first use).
    fn symbol(&mut self, id: u16) -> Option<String> {
        if let Some(n) = self.symbols.get(&id) {
            return Some(n.clone());
        }
        let name = self.next_symbol_name();
        self.reserved.insert(name.clone());
        let elements: Vec<String> = match self.chars.get(&id)? {
            Char::Shape(s) => {
                let src = shape_src(s);
                vec![self.shape(&src, IDENT)]
            }
            Char::Text(t) => {
                let t = *t;
                vec![self.text(t, IDENT)]
            }
            Char::Sprite(sp) => {
                let first = frames(&sp.tags).into_iter().next().unwrap_or_default();
                self.contents(&first)
            }
            Char::Button(b) => {
                let mut up: Vec<&swf::ButtonRecord> = b
                    .records
                    .iter()
                    .filter(|r| r.states.contains(swf::ButtonState::UP))
                    .collect();
                up.sort_by_key(|r| r.depth);
                let placed: Vec<Placed> = up
                    .into_iter()
                    .map(|r| Placed {
                        id: r.id,
                        matrix: mat(&r.matrix),
                        cxform: Some(r.color_transform),
                        ratio: 0,
                        depth: r.depth,
                        clip: None,
                    })
                    .collect();
                self.contents(&placed)
            }
            _ => return None,
        };
        let mut list = ide_model::List::new("elements");
        for x in elements {
            if let Some(e) = parse_element(&x) {
                list.items.push(ide_model::Item::Typed(e));
            }
        }
        let item_id = symbol::item_id(&self.doc, self.now);
        let file = symbol::symbol_file(&name, symbol::Kind::Graphic, &item_id, self.now, list);
        let c = symbol::add_symbol(
            &self.doc,
            &name,
            symbol::Kind::Graphic,
            item_id,
            self.now,
            file,
        );
        crate::apply(&mut self.doc, &c).ok()?;
        self.cmds.push(c);
        self.symbols.insert(id, name.clone());
        Some(name)
    }

    /// A symbol's frame: its elements, one plain shape as itself (not grouped).
    fn contents(&mut self, placed: &[Placed]) -> Vec<String> {
        if let [p] = placed
            && self.uses.get(&p.id).copied().unwrap_or(0) <= 1
        {
            match self.chars.get(&p.id) {
                Some(Char::Shape(s)) => {
                    let src = shape_src(s);
                    return vec![self.shape(&src, p.matrix)];
                }
                Some(Char::Morph(m)) => {
                    let src = morph_src(m, p.ratio);
                    return vec![self.shape(&src, p.matrix)];
                }
                _ => {}
            }
        }
        placed.iter().filter_map(|p| self.element(p)).collect()
    }

    /// One display-list entry as an element.
    fn element(&mut self, p: &Placed) -> Option<String> {
        let once = self.uses.get(&p.id).copied().unwrap_or(0) <= 1;
        let inline = match self.chars.get(&p.id)? {
            Char::Morph(m) => {
                let src = morph_src(m, p.ratio);
                Some(format!(
                    "<DOMGroup><members>{}</members></DOMGroup>",
                    self.shape(&src, p.matrix)
                ))
            }
            Char::Shape(s) if once => {
                let src = shape_src(s);
                Some(format!(
                    "<DOMGroup><members>{}</members></DOMGroup>",
                    self.shape(&src, p.matrix)
                ))
            }
            Char::Text(t) if once => {
                let t = *t;
                Some(self.text(t, compose(p.matrix, mat(&t.matrix))))
            }
            Char::Shape(_) | Char::Text(_) | Char::Sprite(_) | Char::Button(_) => None,
            _ => return None,
        };
        if inline.is_some() {
            return inline;
        }
        let m = match self.chars.get(&p.id) {
            Some(Char::Text(t)) => compose(p.matrix, mat(&t.matrix)),
            _ => p.matrix,
        };
        let name = self.symbol(p.id)?;
        Some(format!(
            "<DOMSymbolInstance libraryItemName=\"{}\" symbolType=\"graphic\" loop=\"loop\">{}{}</DOMSymbolInstance>",
            esc(&name),
            matrix_xml(m),
            p.cxform.as_ref().map(cxform_xml).unwrap_or_default()
        ))
    }
}

fn parse_element(xml: &str) -> Option<PageElement> {
    use ide_model::node::XmlNode;
    let e = ide_xfl::xml::parse(xml.as_bytes()).ok()?;
    Some(PageElement::from_xml(&e))
}

/// A DefineBitsLossless's pixels as straight RGBA.
pub(crate) fn lossless(b: &swf::DefineBitsLossless<'_>) -> Option<Vec<u8>> {
    let data = miniz_oxide::inflate::decompress_to_vec_zlib(&b.data).ok()?;
    let (w, h) = (usize::from(b.width), usize::from(b.height));
    let alpha = b.version == 2;
    let mut out = Vec::with_capacity(w * h * 4);
    match b.format {
        swf::BitmapFormat::ColorMap8 { num_colors } => {
            let n = usize::from(num_colors) + 1;
            let k = if alpha { 4 } else { 3 };
            let pal = data.get(..n * k)?;
            let row = w.div_ceil(4) * 4;
            for y in 0..h {
                for x in 0..w {
                    let i = usize::from(*data.get(n * k + y * row + x)?);
                    let p = pal.get(i * k..i * k + k).unwrap_or(&[0, 0, 0, 0]);
                    let a = if alpha { p[3] } else { 255 };
                    out.extend(unpremultiply(p[0], p[1], p[2], a, alpha));
                }
            }
        }
        swf::BitmapFormat::Rgb15 => {
            let row = (w * 2).div_ceil(4) * 4;
            for y in 0..h {
                for x in 0..w {
                    let o = y * row + x * 2;
                    let v = u16::from_be_bytes([*data.get(o)?, *data.get(o + 1)?]);
                    let c = |s: u16| (((v >> s) & 31) * 255 / 31) as u8;
                    out.extend([c(10), c(5), c(0), 255]);
                }
            }
        }
        swf::BitmapFormat::Rgb32 => {
            for p in data.as_chunks::<4>().0.iter().take(w * h) {
                let a = if alpha { p[0] } else { 255 };
                out.extend(unpremultiply(p[1], p[2], p[3], a, alpha));
            }
        }
    }
    (out.len() == w * h * 4).then_some(out)
}

fn unpremultiply(r: u8, g: u8, b: u8, a: u8, pre: bool) -> [u8; 4] {
    if !pre || a == 255 {
        return [r, g, b, a];
    }
    if a == 0 {
        return [0, 0, 0, 0];
    }
    let u = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
    [u(r), u(g), u(b), a]
}

/// A DefineBitsJpeg3's JPEG with its zlib alpha channel as legacy 5.5 imports it: a lossless 32-bit
/// bitmap, each colour taken as premultiplied and so held at most its alpha (`min(c, a)`, as
/// legacy 5.5 has every pixel). `None` without an alpha channel.
fn jpeg_alpha<'a>(data: &[u8], alpha: &[u8]) -> Option<Char<'a>> {
    if alpha.is_empty() {
        return None;
    }
    let data = data
        .strip_prefix(&[0xFF, 0xD9, 0xFF, 0xD8][..])
        .unwrap_or(data);
    let (w, h, rgb) = ide_render::bitmaps::jpeg_rgb(data)?;
    let a = miniz_oxide::inflate::decompress_to_vec_zlib(alpha).ok()?;
    let (w16, h16) = (u16::try_from(w).ok()?, u16::try_from(h).ok()?);
    let mut argb = Vec::with_capacity(w * h * 4);
    for (i, p) in rgb.as_chunks::<3>().0.iter().take(w * h).enumerate() {
        let a = a.get(i).copied().unwrap_or(255);
        argb.extend([a, p[0].min(a), p[1].min(a), p[2].min(a)]);
    }
    let dat = ide_xfl::bitmap::encode_lossless_argb(w16, h16, &argb);
    Some(Char::Bitmap(dat, w as u32, h as u32, false))
}

/// A JPEG / PNG / GIF from a DefineBitsJpeg tag as a bitmap item's data.
fn jpeg_like(data: &[u8]) -> Option<(Vec<u8>, u32, u32, bool)> {
    // Old SWFs start some JPEGs with an extra EOI, SOI.
    let data = data
        .strip_prefix(&[0xFF, 0xD9, 0xFF, 0xD8][..])
        .unwrap_or(data);
    let (dat, w, h, kind) = crate::decode_bitmap(data).ok()?;
    Some((dat, w, h, kind == crate::Stored::Jpeg))
}

/// A SWF's Protect from import: `None` without one, else the password's MD5-crypt hash
/// (`$1$<salt>$<hash>`; `None` inside for no password).
pub fn swf_protection(bytes: &[u8]) -> Option<Option<String>> {
    let buf = swf::decompress_swf(bytes).ok()?;
    let movie = swf::parse_swf(&buf).ok()?;
    movie.tags.iter().find_map(|t| match t {
        swf::Tag::Protect(p) => Some(
            p.filter(|p| !p.as_bytes().is_empty())
                .map(|p| p.to_str_lossy(swf::UTF_8).into_owned()),
        ),
        _ => None,
    })
}

/// The SWF `bytes` (file `file`) imported: to keyframe `to_stage`'s layer, else into a new
/// movie clip named after the file. One step. Returns the command and the first new item's
/// name.
///
/// A SWF published with Protect from import is refused as legacy 5.5 refuses it: without a password
/// [`ImportError::Protected`]; with one, `password` must match it
/// ([`ImportError::PasswordRequired`] when not given, [`ImportError::WrongPassword`] when wrong).
pub fn import_swf(
    doc: &Document,
    file: &str,
    bytes: &[u8],
    now: u64,
    to_stage: Option<&FramePath>,
    password: Option<&str>,
) -> Result<(Command, String), ImportError> {
    match swf_protection(bytes) {
        None => {}
        Some(None) => return Err(ImportError::Protected),
        Some(Some(hash)) => {
            let Some(pw) = password else {
                return Err(ImportError::PasswordRequired);
            };
            // `$1$<salt>$...`: the salt between the second and third `$`.
            let salt = hash.split('$').nth(2).unwrap_or_default();
            if crate::md5crypt::md5_crypt(pw, salt) != hash {
                return Err(ImportError::WrongPassword);
            }
        }
    }
    let mut buf = swf::decompress_swf(bytes).map_err(|e| ImportError::Decode(e.to_string()))?;
    // Sounds aren't imported; a device sound (format 15, Export device sounds) isn't one the parser
    // knows, so its definition is left out first.
    buf.data = without_device_sounds(&buf.data);
    let movie = swf::parse_swf(&buf).map_err(|e| ImportError::Decode(e.to_string()))?;
    let mut chars: HashMap<u16, Char<'_>> = HashMap::new();
    let mut jpeg_tables: Option<&[u8]> = None;
    fn collect<'a>(
        tags: &'a [swf::Tag<'a>],
        chars: &mut HashMap<u16, Char<'a>>,
        tables: &mut Option<&'a [u8]>,
    ) {
        for t in tags {
            match t {
                swf::Tag::DefineShape(s) => {
                    chars.insert(s.id, Char::Shape(s));
                }
                swf::Tag::DefineMorphShape(m) => {
                    chars.insert(m.id, Char::Morph(m));
                }
                swf::Tag::DefineSprite(s) => {
                    chars.insert(s.id, Char::Sprite(s));
                    collect(&s.tags, chars, tables);
                }
                swf::Tag::DefineButton(b) | swf::Tag::DefineButton2(b) => {
                    chars.insert(b.id, Char::Button(b));
                }
                swf::Tag::DefineText(t) | swf::Tag::DefineText2(t) => {
                    chars.insert(t.id, Char::Text(t));
                }
                swf::Tag::DefineFont2(f) => {
                    let codes = f.glyphs.iter().map(|g| g.code).collect();
                    chars.insert(f.id, Char::Font(f.name.to_string_lossy(swf::UTF_8), codes));
                }
                // A DefineFont (v1) is named and coded by its DefineFontInfo: an SWF 5 file's
                // imports as with a DefineFont3. Wide codes are read as the format has them (legacy
                // 5.5 reads them big-endian, garbling the text).
                swf::Tag::DefineFont(f) => {
                    chars.insert(f.id, Char::Font(String::new(), Vec::new()));
                }
                swf::Tag::DefineFontInfo(i) => {
                    let name = i.name.to_string_lossy(if i.version >= 2 {
                        swf::UTF_8
                    } else {
                        swf::WINDOWS_1252
                    });
                    chars.insert(i.id, Char::Font(name, i.code_table.clone()));
                }
                swf::Tag::JpegTables(j) => *tables = Some(j),
                swf::Tag::DefineBitsLossless(b) => {
                    if let Some(rgba) = lossless(b) {
                        let dat = ide_xfl::bitmap::encode_lossless(b.width, b.height, &rgba);
                        chars.insert(
                            b.id,
                            Char::Bitmap(dat, u32::from(b.width), u32::from(b.height), false),
                        );
                    }
                }
                swf::Tag::DefineBitsJpeg2 { id, jpeg_data } => {
                    if let Some((d, w, h, j)) = jpeg_like(jpeg_data) {
                        chars.insert(*id, Char::Bitmap(d, w, h, j));
                    }
                }
                // With an alpha channel, a lossless bitmap.
                swf::Tag::DefineBitsJpeg3(b) => {
                    if let Some(dat) = jpeg_alpha(b.data, b.alpha_data) {
                        chars.insert(b.id, dat);
                    } else if let Some((d, w, h, j)) = jpeg_like(b.data) {
                        chars.insert(b.id, Char::Bitmap(d, w, h, j));
                    }
                }
                swf::Tag::DefineBits { id, jpeg_data } => {
                    if let Some(t) = *tables {
                        let head = t.strip_suffix(&[0xFF, 0xD9][..]).unwrap_or(t);
                        let body = jpeg_data
                            .strip_prefix(&[0xFF, 0xD8][..])
                            .unwrap_or(jpeg_data);
                        let joined = [head, body].concat();
                        if let Some((d, w, h, j)) = jpeg_like(&joined) {
                            chars.insert(*id, Char::Bitmap(d, w, h, j));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    collect(&movie.tags, &mut chars, &mut jpeg_tables);
    // How many frames each character is on, every timeline counted (a sprite's first frame,
    // a button's Up state).
    let main = frames(&movie.tags);
    let mut uses: HashMap<u16, usize> = HashMap::new();
    for f in &main {
        for p in f {
            *uses.entry(p.id).or_default() += 1;
        }
    }
    for c in chars.values() {
        match c {
            Char::Sprite(s) => {
                for p in frames(&s.tags).into_iter().next().unwrap_or_default() {
                    *uses.entry(p.id).or_default() += 1;
                }
            }
            Char::Button(b) => {
                for r in b
                    .records
                    .iter()
                    .filter(|r| r.states.contains(swf::ButtonState::UP))
                {
                    *uses.entry(r.id).or_default() += 1;
                }
            }
            _ => {}
        }
    }
    let mut cx = Ctx {
        chars,
        uses,
        doc: doc.clone(),
        cmds: Vec::new(),
        symbols: HashMap::new(),
        bitmaps: HashMap::new(),
        media: doc
            .dom
            .media
            .clone()
            .unwrap_or_else(|| ide_model::List::new("media")),
        files: Vec::new(),
        reserved: HashSet::new(),
        now,
    };
    // To the library: the movie clip's name is taken first (legacy 5.5 numbers the others after
    // it).
    let leaf = file.rsplit(['/', '\\']).next().unwrap_or(file).to_owned();
    let clip = to_stage.is_none().then(|| {
        let n = if cx.taken(&leaf) {
            cx.next_symbol_name()
        } else {
            leaf.clone()
        };
        cx.reserved.insert(cx.next_symbol_name());
        n
    });
    // Each frame's elements.
    let mut frame_lists = Vec::new();
    for f in &main {
        let mut list = ide_model::List::new("elements");
        for p in f {
            if let Some(x) = cx.element(p)
                && let Some(e) = parse_element(&x)
            {
                list.items.push(ide_model::Item::Typed(e));
            }
        }
        frame_lists.push(list);
    }
    if frame_lists.is_empty() {
        frame_lists.push(ide_model::List::new("elements"));
    }
    let keyframes = |start: u32| -> (Vec<ide_model::Frame>, u32) {
        let out = frame_lists
            .iter()
            .enumerate()
            .map(|(k, l)| ide_model::Frame {
                index: Some(start + k as u32),
                key_mode: Some(9728),
                elements: Some(l.clone()),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let n = out.len() as u32;
        (out, n)
    };
    let mut cmds = vec![Command::SetLibrary {
        media: Some(cx.media.clone()),
        files: cx.files.clone(),
    }];
    cmds.append(&mut cx.cmds);
    let first = match (to_stage, clip) {
        (Some(fp), _) => {
            cmds.push(crate::insert_keyframes(doc, fp, keyframes)?);
            cx.symbols
                .values()
                .min()
                .cloned()
                .or_else(|| cx.bitmaps.values().min().cloned())
                .unwrap_or_default()
        }
        (None, Some(name)) => {
            let id = symbol::item_id(&cx.doc, now);
            let mut f = symbol::symbol_file(
                &name,
                symbol::Kind::MovieClip,
                &id,
                now,
                ide_model::List::new("elements"),
            );
            if let Some(layer) = f
                .item
                .timeline
                .as_mut()
                .and_then(|l| l.iter_mut().next())
                .and_then(|t| t.layers.as_mut())
                .and_then(|l| l.iter_mut().next())
            {
                let mut list = ide_model::List::new("frames");
                list.items
                    .extend(keyframes(0).0.into_iter().map(ide_model::Item::Typed));
                layer.frames = Some(list);
            }
            cmds.push(symbol::add_symbol(
                &cx.doc,
                &name,
                symbol::Kind::MovieClip,
                id,
                now,
                f,
            ));
            name
        }
        (None, None) => return Err(Error::NoTimeline.into()),
    };
    Ok((Command::Batch(cmds), first))
}

/// A SWF tag stream without its device sounds' DefineSound tags (sound format 15).
pub(crate) fn without_device_sounds(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i + 2 <= data.len() {
        let cl = u16::from_le_bytes([data[i], data[i + 1]]);
        let (code, mut len, mut h) = (cl >> 6, usize::from(cl & 63), 2);
        if len == 63 {
            let Some(b) = data.get(i + 2..i + 6) else {
                break;
            };
            len = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
            h = 6;
        }
        let end = (i + h + len).min(data.len());
        let device = code == 14 && data.get(i + h + 2).is_some_and(|f| f >> 4 == 15);
        if !device {
            out.extend_from_slice(&data[i..end]);
        }
        i = end;
    }
    out.extend_from_slice(&data[i.min(data.len())..]);
    out
}
