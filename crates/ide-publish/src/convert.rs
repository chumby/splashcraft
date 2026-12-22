//! ide-render builds shapes as its own SWF records (`ide_render::rec`); the SWF is written with
//! Ruffle's `swf` crate. These convert one to the other.

use ide_render::rec as fl;
use swf::{
    Color, Fixed8, Fixed16, Gradient, GradientInterpolation, GradientRecord, GradientSpread,
    LineCapStyle, LineJoinStyle, Point, PointDelta, Rectangle, Twips,
};

pub fn twips(t: ide_render::rec::Twips) -> Twips {
    Twips::new(t.0)
}

pub fn matrix(m: &ide_render::rec::Matrix) -> swf::Matrix {
    swf::Matrix {
        a: Fixed16::from_bits(m.a),
        b: Fixed16::from_bits(m.b),
        c: Fixed16::from_bits(m.c),
        d: Fixed16::from_bits(m.d),
        tx: twips(m.tx),
        ty: twips(m.ty),
    }
}

pub fn rect(r: &ide_render::rec::Rect) -> Rectangle<Twips> {
    Rectangle {
        x_min: twips(r.x_min),
        x_max: twips(r.x_max),
        y_min: twips(r.y_min),
        y_max: twips(r.y_max),
    }
}

pub fn color(c: ide_render::rec::Rgba) -> Color {
    Color {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

/// A gradient. One without a matrix in the document (drawn by JSFL, unfitted) converts to the
/// identity; legacy 5.5 publishes it as a zero scale (st_gradient: `84 00`).
pub(crate) fn gradient_matrix(m: &ide_render::rec::Matrix) -> swf::Matrix {
    let mut m = matrix(m);
    if m == swf::Matrix::IDENTITY {
        m.a = Fixed16::ZERO;
        m.d = Fixed16::ZERO;
    }
    m
}

fn gradient(g: &fl::Gradient) -> Gradient {
    Gradient {
        matrix: gradient_matrix(&g.matrix),
        spread: match g.spread {
            fl::SpreadMode::Pad => GradientSpread::Pad,
            fl::SpreadMode::Reflect => GradientSpread::Reflect,
            fl::SpreadMode::Repeat => GradientSpread::Repeat,
        },
        interpolation: match g.interpolation {
            fl::InterpolationMode::Rgb => GradientInterpolation::Rgb,
            fl::InterpolationMode::LinearRgb => GradientInterpolation::LinearRgb,
        },
        records: g
            .records
            .iter()
            .map(|r| GradientRecord {
                ratio: r.ratio,
                color: color(r.color),
            })
            .collect(),
    }
}

/// A fill; bitmap fills have their character IDs mapped by `ids`.
pub fn fill(f: &fl::FillStyle, ids: &dyn Fn(u16) -> u16) -> swf::FillStyle {
    match f {
        fl::FillStyle::Solid(c) => swf::FillStyle::Color(color(*c)),
        fl::FillStyle::LinearGradient(g) => swf::FillStyle::LinearGradient(gradient(g)),
        fl::FillStyle::RadialGradient(g) => swf::FillStyle::RadialGradient(gradient(g)),
        fl::FillStyle::FocalGradient {
            gradient: g,
            focal_point,
        } => swf::FillStyle::FocalGradient {
            gradient: gradient(g),
            focal_point: Fixed8::from_bits(*focal_point),
        },
        fl::FillStyle::Bitmap {
            id,
            matrix: m,
            repeating,
            smoothed,
        } => swf::FillStyle::Bitmap {
            id: ids(*id),
            matrix: matrix(m),
            is_smoothed: *smoothed,
            is_repeating: *repeating,
        },
    }
}

fn cap(c: fl::CapStyle) -> LineCapStyle {
    match c {
        fl::CapStyle::Round => LineCapStyle::Round,
        fl::CapStyle::None => LineCapStyle::None,
        fl::CapStyle::Square => LineCapStyle::Square,
    }
}

pub fn line(l: &fl::LineStyle, ids: &dyn Fn(u16) -> u16) -> swf::LineStyle {
    swf::LineStyle::new()
        .with_width(twips(l.width))
        .with_fill_style(fill(&l.fill, ids))
        .with_start_cap(cap(l.start_cap))
        .with_end_cap(cap(l.end_cap))
        .with_join_style(match l.join {
            fl::JoinStyle::Round => LineJoinStyle::Round,
            fl::JoinStyle::Bevel => LineJoinStyle::Bevel,
            fl::JoinStyle::Miter(m) => LineJoinStyle::Miter(Fixed8::from_bits(m)),
        })
        .with_allow_scale_x(l.allow_scale_x)
        .with_allow_scale_y(l.allow_scale_y)
        .with_is_pixel_hinted(l.pixel_hinting)
        .with_allow_close(l.close_path)
}

fn styles(s: &fl::ShapeStyles, ids: &dyn Fn(u16) -> u16) -> swf::ShapeStyles {
    swf::ShapeStyles {
        fill_styles: s.fill_styles.iter().map(|f| fill(f, ids)).collect(),
        line_styles: s.line_styles.iter().map(|l| line(l, ids)).collect(),
    }
}

fn record(r: &fl::ShapeRecord, ids: &dyn Fn(u16) -> u16) -> swf::ShapeRecord {
    match r {
        fl::ShapeRecord::StyleChange(c) => {
            swf::ShapeRecord::StyleChange(Box::new(swf::StyleChangeData {
                move_to: c.move_to.map(|(x, y)| Point::new(twips(x), twips(y))),
                fill_style_0: c.fill_style0,
                fill_style_1: c.fill_style1,
                line_style: c.line_style,
                new_styles: c.new_styles.as_ref().map(|s| styles(s, ids)),
            }))
        }
        fl::ShapeRecord::StraightEdge { dx, dy } => swf::ShapeRecord::StraightEdge {
            delta: PointDelta::new(twips(*dx), twips(*dy)),
        },
        fl::ShapeRecord::CurvedEdge {
            control_dx,
            control_dy,
            anchor_dx,
            anchor_dy,
        } => swf::ShapeRecord::CurvedEdge {
            control_delta: PointDelta::new(twips(*control_dx), twips(*control_dy)),
            anchor_delta: PointDelta::new(twips(*anchor_dx), twips(*anchor_dy)),
        },
    }
}

/// The DefineShape version legacy 5.5 writes a shape as: 4 with strokes, else 3 with translucent
/// colours, else 2 with more style arrays than the first (or more than 255 styles), else 1 (shape
/// publish batch of 394 legacy 5.5 documents). Before SWF 8 (no DefineShape4) strokes don't count
/// but their colours do (kitten_cs55.swf, SWF 7: a fill with a 1 px stroke is a DefineShape).
fn shape_version(d: &fl::DefineShape, swf_version: u8) -> u8 {
    let mut all = vec![&d.styles];
    let mut news = false;
    for r in &d.records {
        if let fl::ShapeRecord::StyleChange(c) = r
            && let Some(s) = &c.new_styles
        {
            all.push(s);
            news = true;
        }
    }
    let lines = all.iter().any(|s| !s.line_styles.is_empty());
    let opaque = |f: &fl::FillStyle| match f {
        fl::FillStyle::Solid(c) => c.a == 255,
        fl::FillStyle::LinearGradient(g)
        | fl::FillStyle::RadialGradient(g)
        | fl::FillStyle::FocalGradient { gradient: g, .. } => {
            g.records.iter().all(|r| r.color.a == 255)
        }
        fl::FillStyle::Bitmap { .. } => true,
    };
    let translucent = all.iter().any(|s| !s.fill_styles.iter().all(opaque));
    let many = all.iter().any(|s| s.fill_styles.len() > 255);
    let old = swf_version < 8;
    let translucent = translucent
        || (old
            && all
                .iter()
                .flat_map(|s| &s.line_styles)
                .any(|l| !opaque(&l.fill)));
    let many = many || (old && all.iter().any(|s| s.line_styles.len() > 255));
    if lines && !old {
        4
    } else if translucent {
        3
    } else if news || many {
        2
    } else {
        1
    }
}

/// A DefineShape as character `id` in a SWF of version `swf_version`.
pub fn shape(
    d: &fl::DefineShape,
    id: u16,
    ids: &dyn Fn(u16) -> u16,
    swf_version: u8,
) -> swf::Shape {
    // Legacy 5.5 sets the stroke flags from the strokes.
    let lines = d
        .styles
        .line_styles
        .iter()
        .chain(d.records.iter().flat_map(|r| {
            match r {
                fl::ShapeRecord::StyleChange(c) => c
                    .new_styles
                    .as_ref()
                    .map_or(&[][..], |s| &s.line_styles[..]),
                _ => &[][..],
            }
        }));
    let (mut scaling, mut fixed) = (false, false);
    for l in lines {
        if l.allow_scale_x || l.allow_scale_y {
            scaling = true;
        } else {
            fixed = true;
        }
    }
    let mut flags = swf::ShapeFlag::empty();
    flags.set(
        swf::ShapeFlag::HAS_SCALING_STROKES,
        d.flags.uses_scaling_strokes || scaling,
    );
    flags.set(
        swf::ShapeFlag::HAS_NON_SCALING_STROKES,
        d.flags.uses_non_scaling_strokes || fixed,
    );
    flags.set(
        swf::ShapeFlag::NON_ZERO_WINDING_RULE,
        d.flags.uses_fill_winding_rule,
    );
    swf::Shape {
        version: shape_version(d, swf_version),
        id,
        shape_bounds: rect(&d.shape_bounds),
        edge_bounds: rect(d.edge_bounds.as_ref().unwrap_or(&d.shape_bounds)),
        flags,
        styles: styles(&d.styles, ids),
        shape: d.records.iter().map(|r| record(r, ids)).collect(),
    }
}

/// Bits written most significant first.
#[derive(Default)]
pub(crate) struct Bits {
    pub(crate) out: Vec<u8>,
    n: u32,
}

impl Bits {
    pub(crate) fn put(&mut self, bits: u32, v: u32) {
        for k in (0..bits).rev() {
            if self.n.is_multiple_of(8) {
                self.out.push(0);
            }
            if (v >> k) & 1 == 1 {
                let last = self.out.len() - 1;
                self.out[last] |= 0x80 >> (self.n % 8);
            }
            self.n += 1;
        }
    }
    pub(crate) fn signed(&mut self, bits: u32, v: i32) {
        self.put(bits, (v as u32) & ((1u64 << bits) - 1) as u32);
    }
    fn align(&mut self) {
        self.n = self.n.div_ceil(8) * 8;
    }
}

/// The bits a signed field takes as legacy 5.5 counts them: the magnitude's bits and a sign bit
/// (-65536 takes 18, not the 17 it needs; 0 takes 1), probe: shape publish batch,
/// `tr_reset_group_pre`, `tr_rot90_group`.
fn sbits(v: i32) -> u32 {
    // A field holds 32 bits at most (i32::MIN would want 33).
    (ubits(v.unsigned_abs()) + 1).min(32)
}

fn ubits(v: u32) -> u32 {
    32 - v.leading_zeros()
}

/// A DefineShape tag (header included) as legacy 5.5 encodes it: the header and style arrays as the
/// swf crate writes them, the records with legacy 5.5's field sizes (a move to 0,0 takes 1 bit per
/// coordinate, not 0).
pub fn shape_tag(s: &swf::Shape, v: u8) -> Vec<u8> {
    shape_tag_with(s, v, None, None)
}

/// [`shape_tag`] with the first style arrays given as bytes (count, styles, line count) and the bit
/// sizes of the fill and line style indices, for encoders that differ from legacy 5.5's (Flex's
/// bitmap fills and its `minBits`).
pub fn shape_tag_with(
    s: &swf::Shape,
    v: u8,
    styles: Option<Vec<u8>>,
    index_bits: Option<(u32, u32)>,
) -> Vec<u8> {
    // The crate's encoding of a shape with these styles and no records: header, styles, the
    // style index sizes, the end record.
    let with = |styles: &swf::ShapeStyles| {
        let mut e = s.clone();
        e.styles = styles.clone();
        e.shape = Vec::new();
        let mut out = Vec::new();
        let _ = swf::write::write_tag(&swf::Tag::DefineShape(Box::new(e)), v, &mut out);
        // Without its tag header.
        let h = if out[0] & 0x3f == 0x3f { 6 } else { 2 };
        out.split_off(h)
    };
    let empty = with(&swf::ShapeStyles {
        fill_styles: Vec::new(),
        line_styles: Vec::new(),
    });
    // Header: all but the two empty counts, the size byte and the end record.
    let header = empty.len() - 4;
    let raw_styles = |st: &swf::ShapeStyles| {
        let b = with(st);
        b[header..b.len() - 2].to_vec()
    };
    // A gradient matrix of zero scale and nothing else: the crate writes it with 0-bit fields (`80
    // 00`), legacy 5.5 with 1-bit ones (`84 00`, st_gradient).
    let degenerate = |f: &swf::FillStyle| match f {
        swf::FillStyle::LinearGradient(g)
        | swf::FillStyle::RadialGradient(g)
        | swf::FillStyle::FocalGradient { gradient: g, .. } => {
            let m = &g.matrix;
            m.a.get() == 0
                && m.d.get() == 0
                && m.b.get() == 0
                && m.c.get() == 0
                && m.tx.get() == 0
                && m.ty.get() == 0
        }
        _ => false,
    };
    let styles_of = |st: &swf::ShapeStyles| {
        let mut b = raw_styles(st);
        if st.fill_styles.iter().any(degenerate) {
            let mut at = if st.fill_styles.len() < 0xFF { 1 } else { 3 };
            for f in &st.fill_styles {
                let one = raw_styles(&swf::ShapeStyles {
                    fill_styles: vec![f.clone()],
                    line_styles: Vec::new(),
                });
                if degenerate(f) && b.get(at + 1..at + 3) == Some(&[0x80, 0x00][..]) {
                    b[at + 1] = 0x84;
                }
                at += one.len() - 2;
            }
        }
        b
    };
    let sizes = |st: &swf::ShapeStyles| {
        (
            ubits(st.fill_styles.len() as u32),
            ubits(st.line_styles.len() as u32),
        )
    };
    let mut body = empty[..header].to_vec();
    body.extend(styles.unwrap_or_else(|| styles_of(&s.styles)));
    let (mut nf, mut nl) = index_bits.unwrap_or_else(|| sizes(&s.styles));
    let mut b = Bits::default();
    b.put(4, nf);
    b.put(4, nl);
    for r in &s.shape {
        match r {
            swf::ShapeRecord::StyleChange(c) => {
                b.put(1, 0);
                b.put(1, u32::from(c.new_styles.is_some()));
                b.put(1, u32::from(c.line_style.is_some()));
                b.put(1, u32::from(c.fill_style_1.is_some()));
                b.put(1, u32::from(c.fill_style_0.is_some()));
                b.put(1, u32::from(c.move_to.is_some()));
                if let Some(p) = &c.move_to {
                    let (x, y) = (p.x.get(), p.y.get());
                    let n = sbits(x).max(sbits(y)).max(1);
                    b.put(5, n);
                    b.signed(n, x);
                    b.signed(n, y);
                }
                if let Some(f) = c.fill_style_0 {
                    b.put(nf, f);
                }
                if let Some(f) = c.fill_style_1 {
                    b.put(nf, f);
                }
                if let Some(l) = c.line_style {
                    b.put(nl, l);
                }
                if let Some(st) = &c.new_styles {
                    b.align();
                    b.out.extend(styles_of(st));
                    b.n = b.out.len() as u32 * 8;
                    (nf, nl) = sizes(st);
                    b.put(4, nf);
                    b.put(4, nl);
                }
            }
            swf::ShapeRecord::StraightEdge { delta } => {
                let (dx, dy) = (delta.dx.get(), delta.dy.get());
                let n = sbits(dx).max(sbits(dy)).max(2);
                b.put(2, 0b11);
                b.put(4, n - 2);
                if dx != 0 && dy != 0 {
                    b.put(1, 1);
                    b.signed(n, dx);
                    b.signed(n, dy);
                } else {
                    b.put(1, 0);
                    b.put(1, u32::from(dx == 0));
                    b.signed(n, if dx == 0 { dy } else { dx });
                }
            }
            swf::ShapeRecord::CurvedEdge {
                control_delta,
                anchor_delta,
            } => {
                let v = [
                    control_delta.dx.get(),
                    control_delta.dy.get(),
                    anchor_delta.dx.get(),
                    anchor_delta.dy.get(),
                ];
                let n = v.iter().map(|&x| sbits(x)).max().unwrap_or(0).max(2);
                b.put(2, 0b10);
                b.put(4, n - 2);
                for x in v {
                    b.signed(n, x);
                }
            }
        }
    }
    b.put(6, 0);
    body.extend(b.out);
    let code: u16 = match s.version {
        1 => 2,
        2 => 22,
        3 => 32,
        _ => 83,
    };
    let mut t = Vec::new();
    if body.len() < 63 {
        t.extend_from_slice(&((code << 6) | body.len() as u16).to_le_bytes());
    } else {
        t.extend_from_slice(&((code << 6) | 0x3f).to_le_bytes());
        t.extend_from_slice(&(body.len() as u32).to_le_bytes());
    }
    t.extend(body);
    t
}

/// A MATRIX record as legacy 5.5 encodes it: field sizes by `sbits`, a translation of 0,0 in 0
/// bits.
pub fn matrix_record(m: &swf::Matrix) -> Vec<u8> {
    let mut b = Bits::default();
    let (a, bb, c, d) = (m.a.get(), m.b.get(), m.c.get(), m.d.get());
    let scale = a != 1 << 16 || d != 1 << 16;
    b.put(1, u32::from(scale));
    if scale {
        let n = sbits(a).max(sbits(d));
        b.put(5, n);
        b.signed(n, a);
        b.signed(n, d);
    }
    let rotate = bb != 0 || c != 0;
    b.put(1, u32::from(rotate));
    if rotate {
        let n = sbits(bb).max(sbits(c));
        b.put(5, n);
        b.signed(n, bb);
        b.signed(n, c);
    }
    let (tx, ty) = (m.tx.get(), m.ty.get());
    let n = if tx == 0 && ty == 0 {
        0
    } else {
        sbits(tx).max(sbits(ty))
    };
    b.put(5, n);
    b.signed(n, tx);
    b.signed(n, ty);
    b.out
}

/// A CXFORMWITHALPHA record as legacy 5.5 encodes it (no transform: `04`, one bit per field).
pub fn cxform_record(c: Option<&swf::ColorTransform>) -> Vec<u8> {
    let c = c.copied().unwrap_or(swf::ColorTransform::IDENTITY);
    let mult = [c.r_multiply, c.g_multiply, c.b_multiply, c.a_multiply].map(|v| i32::from(v.get()));
    let add = [c.r_add, c.g_add, c.b_add, c.a_add].map(i32::from);
    let has_mult = mult.iter().any(|&v| v != 256);
    let has_add = add.iter().any(|&v| v != 0);
    let mut n = 1;
    if has_mult {
        n = mult.iter().map(|&v| sbits(v)).fold(n, u32::max);
    }
    if has_add {
        n = add.iter().map(|&v| sbits(v)).fold(n, u32::max);
    }
    let mut b = Bits::default();
    b.put(1, u32::from(has_add));
    b.put(1, u32::from(has_mult));
    b.put(4, n);
    if has_mult {
        for v in mult {
            b.signed(n, v);
        }
    }
    if has_add {
        for v in add {
            b.signed(n, v);
        }
    }
    b.out
}

/// `sbits` for other modules.
pub(crate) fn sbits_legacy(v: i32) -> u32 {
    sbits(v)
}

/// A straight edge record.
pub(crate) fn straight(b: &mut Bits, dx: i32, dy: i32) {
    let n = sbits(dx).max(sbits(dy)).max(2);
    b.put(2, 0b11);
    b.put(4, n - 2);
    if dx != 0 && dy != 0 {
        b.put(1, 1);
        b.signed(n, dx);
        b.signed(n, dy);
    } else {
        b.put(1, 0);
        b.put(1, u32::from(dx == 0));
        b.signed(n, if dx == 0 { dy } else { dx });
    }
}

/// A curved edge record: control and anchor deltas.
pub(crate) fn curved(b: &mut Bits, v: [i32; 4]) {
    let n = v.iter().map(|&x| sbits(x)).max().unwrap_or(0).max(2);
    b.put(2, 0b10);
    b.put(4, n - 2);
    for x in v {
        b.signed(n, x);
    }
}

/// A RECT record with legacy 5.5's field size.
pub(crate) fn rect_record(x0: i32, x1: i32, y0: i32, y1: i32) -> Vec<u8> {
    let n = [x0, x1, y0, y1]
        .iter()
        .map(|&v| sbits(v))
        .max()
        .unwrap_or(1);
    let mut b = Bits::default();
    b.put(5, n);
    for v in [x0, x1, y0, y1] {
        b.signed(n, v);
    }
    b.out
}
