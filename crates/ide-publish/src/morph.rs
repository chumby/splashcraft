//! Shape tweens as legacy 5.5 publishes them:
//!
//! - The tween's keyframe stores a `<MorphShape>`: per outline a `MorphSegment` of
//!   `MorphCurves`, each a curve's control and anchor point in the start (A) and end (B)
//!   shape. Legacy 5.5 publishes exactly those curves as one DefineMorphShape: one style change per
//!   segment (a move to its start point; its fill as `fill_style0` and its line, each written
//!   when it changes; no move, and no record at all, where the pen already is), one edge per
//!   curve, straight where the control point lies on the segment between its ends.
//! - There is a fill style for each pair of fills (start, end) the segments have, and a line
//!   style for each pair of strokes (`ide_render::morph::stored`). No stroke is a style
//!   too (width 0, transparent black), so a tween without strokes has one; with strokes it is
//!   a DefineMorphShape2.
//! - All of a layer's raw shapes, drawing objects and primitives are in the one morph; its other
//!   elements aren't in the SWF during the tween, not even on its first frame. Between keyframes
//!   of which one has no such shape the morph is empty.
//! - Every frame of the tween after the keyframe changes only the ratio:
//!   `round(e(t) · 65536)`, `t` = offset / duration rounded to 16.16 fixed point, `e` the
//!   classic ease `t + ease/100 · t (1 − t)` (105 of 106 published ratios; `tp_shape_ease`
//!   frame 4 is 1 lower than this). The next keyframe's shape replaces the morph.

use crate::convert::{Bits, curved, matrix_record, rect_record, straight};
use ide_render::rec as fl;

/// The ratio of the frame `offset` frames into a shape tween of `duration` frames with
/// `ease` (-100..100, the frame's tweenEasing).
pub(crate) fn ratio(offset: u32, duration: u32, ease: f64) -> u16 {
    if duration == 0 {
        return 0;
    }
    let t = (f64::from(offset) / f64::from(duration) * 65536.0).round() / 65536.0;
    let a = ease / 100.0;
    ((t + a * t * (1.0 - t)) * 65536.0)
        .round()
        .clamp(0.0, 65535.0) as u16
}

fn rgba(b: &mut Vec<u8>, c: ide_render::rec::Rgba) {
    b.extend([c.r, c.g, c.b, c.a]);
}

fn solid_of(f: &fl::FillStyle) -> ide_render::rec::Rgba {
    match f {
        fl::FillStyle::Solid(c) => *c,
        fl::FillStyle::LinearGradient(g) | fl::FillStyle::RadialGradient(g) => {
            g.records.first().map_or(
                ide_render::rec::Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 255,
                },
                |r| r.color,
            )
        }
        fl::FillStyle::FocalGradient { gradient, .. } => gradient.records.first().map_or(
            ide_render::rec::Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            |r| r.color,
        ),
        _ => ide_render::rec::Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
    }
}

/// A MORPHFILLSTYLE pairing `a` (start) with `b` (end). Two gradients take the start's kind
/// (st_gradient: linear to radial is linear); a bitmap with a bitmap is a bitmap fill, its id
/// through `bitmap`; other pairs are solid colours.
fn morph_fill(
    out: &mut Vec<u8>,
    a: &fl::FillStyle,
    b: &fl::FillStyle,
    bitmap: &dyn Fn(u16) -> u16,
) {
    use fl::FillStyle as F;
    let gm = |m: &ide_render::rec::Matrix| matrix_record(&crate::convert::gradient_matrix(m));
    let grad = |out: &mut Vec<u8>, kind: u8, ga: &fl::Gradient, gb: &fl::Gradient| {
        out.push(kind);
        out.extend(gm(&ga.matrix));
        out.extend(gm(&gb.matrix));
        let n = ga.records.len().max(gb.records.len());
        out.push(n as u8);
        for i in 0..n {
            let ra = &ga.records[i.min(ga.records.len() - 1)];
            let rb = &gb.records[i.min(gb.records.len() - 1)];
            out.push(ra.ratio);
            rgba(out, ra.color);
            out.push(rb.ratio);
            rgba(out, rb.color);
        }
    };
    match (a, b) {
        (
            F::Bitmap {
                id,
                matrix: ma,
                repeating,
                smoothed,
            },
            F::Bitmap { matrix: mb, .. },
        ) => {
            out.push(0x40 | u8::from(!*repeating) | (u8::from(!*smoothed) << 1));
            out.extend(bitmap(*id).to_le_bytes());
            out.extend(matrix_record(&crate::convert::matrix(ma)));
            out.extend(matrix_record(&crate::convert::matrix(mb)));
        }
        (F::LinearGradient(ga), F::LinearGradient(gb) | F::RadialGradient(gb))
            if !ga.records.is_empty() && !gb.records.is_empty() =>
        {
            grad(out, 0x10, ga, gb)
        }
        (F::RadialGradient(ga), F::LinearGradient(gb) | F::RadialGradient(gb))
            if !ga.records.is_empty() && !gb.records.is_empty() =>
        {
            grad(out, 0x12, ga, gb)
        }
        _ => {
            out.push(0);
            rgba(out, solid_of(a));
            rgba(out, solid_of(b));
        }
    }
}

fn count(out: &mut Vec<u8>, n: usize) {
    if n < 0xFF {
        out.push(n as u8);
    } else {
        out.push(0xFF);
        out.extend((n as u16).to_le_bytes());
    }
}

fn ubits(v: u32) -> u32 {
    32 - v.leading_zeros()
}

/// A SHAPE (index sizes, records, end record) for `records`.
fn shape_bytes(records: &[fl::ShapeRecord], nf: u32, nl: u32) -> Vec<u8> {
    let mut b = Bits::default();
    b.put(4, nf);
    b.put(4, nl);
    for r in records {
        match r {
            fl::ShapeRecord::StyleChange(c) => {
                b.put(1, 0);
                b.put(1, 0);
                b.put(1, u32::from(c.line_style.is_some()));
                b.put(1, u32::from(c.fill_style1.is_some()));
                b.put(1, u32::from(c.fill_style0.is_some()));
                b.put(1, u32::from(c.move_to.is_some()));
                if let Some((x, y)) = c.move_to {
                    let n = crate::convert::sbits_legacy(x.0)
                        .max(crate::convert::sbits_legacy(y.0))
                        .max(1);
                    b.put(5, n);
                    b.signed(n, x.0);
                    b.signed(n, y.0);
                }
                if let Some(f) = c.fill_style0 {
                    b.put(nf, f);
                }
                if let Some(f) = c.fill_style1 {
                    b.put(nf, f);
                }
                if let Some(l) = c.line_style {
                    b.put(nl, l);
                }
            }
            fl::ShapeRecord::StraightEdge { dx, dy } => straight(&mut b, dx.0, dy.0),
            fl::ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => curved(
                &mut b,
                [control_dx.0, control_dy.0, anchor_dx.0, anchor_dy.0],
            ),
        }
    }
    b.put(6, 0);
    b.out
}

fn rect_bytes(r: &ide_render::rec::Rect) -> Vec<u8> {
    rect_record(r.x_min.0, r.x_max.0, r.y_min.0, r.y_max.0)
}

/// The DefineMorphShape (or DefineMorphShape2) tag, header included, for a tween's stored
/// morph.
pub(crate) fn define_morph(
    id: u16,
    morph: &ide_render::morph::Stored,
    bitmap: &dyn Fn(u16) -> u16,
) -> Vec<u8> {
    let (fills, lines) = (&morph.fills, &morph.lines);
    let v2 = morph.stroked;
    let [(eb_a, sb_a), (eb_b, sb_b)] = morph.bounds;

    let mut body = Vec::new();
    body.extend(id.to_le_bytes());
    body.extend(rect_bytes(&sb_a));
    body.extend(rect_bytes(&sb_b));
    if v2 {
        body.extend(rect_bytes(&eb_a));
        body.extend(rect_bytes(&eb_b));
        let scaling = lines
            .iter()
            .any(|(l, _)| l.allow_scale_x || l.allow_scale_y);
        let non = lines
            .iter()
            .any(|(l, _)| !l.allow_scale_x || !l.allow_scale_y);
        body.push((u8::from(non) << 1) | u8::from(scaling));
    }
    let mut styles = Vec::new();
    count(&mut styles, fills.len());
    for (a, b) in fills {
        morph_fill(&mut styles, a, b, bitmap);
    }
    count(&mut styles, lines.len());
    for (a, b) in lines {
        styles.extend((a.width.0.clamp(0, 0xFFFF) as u16).to_le_bytes());
        styles.extend((b.width.0.clamp(0, 0xFFFF) as u16).to_le_bytes());
        if v2 {
            let cap = |c: fl::CapStyle| match c {
                fl::CapStyle::Round => 0u8,
                fl::CapStyle::None => 1,
                fl::CapStyle::Square => 2,
            };
            let (join, miter) = match a.join {
                fl::JoinStyle::Round => (0u8, None),
                fl::JoinStyle::Bevel => (1, None),
                fl::JoinStyle::Miter(m) => (2, Some(m)),
            };
            styles.push(
                (cap(a.start_cap) << 6)
                    | (join << 4)
                    | (u8::from(!a.allow_scale_x) << 2)
                    | (u8::from(!a.allow_scale_y) << 1)
                    | u8::from(a.pixel_hinting),
            );
            styles.push((u8::from(!a.close_path) << 2) | cap(a.end_cap));
            if let Some(m) = miter {
                styles.extend(m.to_le_bytes());
            }
        }
        rgba(&mut styles, solid_of(&a.fill));
        rgba(&mut styles, solid_of(&b.fill));
    }
    let start_shape = shape_bytes(
        &morph.start,
        ubits(fills.len() as u32),
        ubits(lines.len() as u32),
    );
    let end_shape = shape_bytes(&morph.end, 0, 0);
    // The offset to the end edges, from just after itself.
    let offset = (styles.len() + start_shape.len()) as u32;
    body.extend(offset.to_le_bytes());
    body.extend(styles);
    body.extend(start_shape);
    body.extend(end_shape);
    let code: u16 = if v2 { 84 } else { 46 };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Ratios legacy 5.5 published (m8-st-pub): st_rect_oval, st_ease_in, st_ease_out, st_hold.
    #[test]
    fn ratios_as_legacy() {
        assert_eq!(ratio(1, 19, 0.0), 3449);
        assert_eq!(ratio(2, 19, 0.0), 6899);
        assert_eq!(ratio(18, 19, 0.0), 62087);
        assert_eq!(ratio(1, 19, -100.0), 182);
        assert_eq!(ratio(5, 19, -100.0), 4538);
        assert_eq!(ratio(1, 19, 100.0), 6716);
        assert_eq!(ratio(2, 19, 100.0), 13072);
        assert_eq!(ratio(3, 9, 0.0), 21845);
        assert_eq!(ratio(2, 9, 30.0), 17962);
    }
}
