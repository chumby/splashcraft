//! Reading published SWFs with Ruffle's `swf` crate for the checking commands, and turning
//! its shapes into `ide_render::rec` records (the reverse of `ide-publish`'s conversion), so
//! SWF shapes and the renderer's own print and compare the same way.

use ide_render::rec;
use std::path::Path;

/// A SWF file's decompressed tag stream.
pub fn read(path: &Path) -> Result<swf::SwfBuf, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    swf::decompress_swf(&bytes[..]).map_err(|e| format!("{}: {e}", path.display()))
}

/// The top-level tags of `buf`. A tag that fails to parse is skipped rather than failing the
/// whole file (a sprite with a bad tag inside is skipped whole); a truncated tag ends the list.
pub fn tags(buf: &swf::SwfBuf) -> Vec<swf::Tag<'_>> {
    let mut reader = swf::read::Reader::new(&buf.data[..], buf.header.version());
    let mut out = Vec::new();
    loop {
        let rest = reader.get_ref();
        // The tag header: code and short length, then a long length when it is 0x3f.
        if rest.len() < 2 {
            break;
        }
        let short = usize::from(u16::from_le_bytes([rest[0], rest[1]]) & 0x3f);
        let (head, len) = if short == 0x3f {
            match rest.get(2..6) {
                Some(l) => (6, u32::from_le_bytes([l[0], l[1], l[2], l[3]]) as usize),
                None => break,
            }
        } else {
            (2, short)
        };
        if rest.len() - head < len {
            break;
        }
        match reader.read_tag() {
            Ok(swf::Tag::End) => break,
            Ok(t) => out.push(t),
            Err(_) => {}
        }
    }
    out
}

pub fn twips(t: swf::Twips) -> rec::Twips {
    rec::Twips(t.get())
}

pub fn rect(r: &swf::Rectangle<swf::Twips>) -> rec::Rect {
    rec::Rect {
        x_min: twips(r.x_min),
        x_max: twips(r.x_max),
        y_min: twips(r.y_min),
        y_max: twips(r.y_max),
    }
}

pub fn color(c: &swf::Color) -> rec::Rgba {
    rec::Rgba::new(c.r, c.g, c.b, c.a)
}

pub fn matrix(m: &swf::Matrix) -> rec::Matrix {
    rec::Matrix {
        a: m.a.get(),
        b: m.b.get(),
        c: m.c.get(),
        d: m.d.get(),
        tx: twips(m.tx),
        ty: twips(m.ty),
    }
}

fn gradient(g: &swf::Gradient) -> rec::Gradient {
    rec::Gradient {
        matrix: matrix(&g.matrix),
        spread: match g.spread {
            swf::GradientSpread::Pad => rec::SpreadMode::Pad,
            swf::GradientSpread::Reflect => rec::SpreadMode::Reflect,
            swf::GradientSpread::Repeat => rec::SpreadMode::Repeat,
        },
        interpolation: match g.interpolation {
            swf::GradientInterpolation::Rgb => rec::InterpolationMode::Rgb,
            swf::GradientInterpolation::LinearRgb => rec::InterpolationMode::LinearRgb,
        },
        records: g
            .records
            .iter()
            .map(|r| rec::GradientRecord {
                ratio: r.ratio,
                color: color(&r.color),
            })
            .collect(),
    }
}

pub fn fill(f: &swf::FillStyle) -> rec::FillStyle {
    match f {
        swf::FillStyle::Color(c) => rec::FillStyle::Solid(color(c)),
        swf::FillStyle::LinearGradient(g) => rec::FillStyle::LinearGradient(gradient(g)),
        swf::FillStyle::RadialGradient(g) => rec::FillStyle::RadialGradient(gradient(g)),
        swf::FillStyle::FocalGradient {
            gradient: g,
            focal_point,
        } => rec::FillStyle::FocalGradient {
            gradient: gradient(g),
            focal_point: focal_point.get(),
        },
        swf::FillStyle::Bitmap {
            id,
            matrix: m,
            is_smoothed,
            is_repeating,
        } => rec::FillStyle::Bitmap {
            id: *id,
            matrix: matrix(m),
            repeating: *is_repeating,
            smoothed: *is_smoothed,
        },
    }
}

fn cap(c: swf::LineCapStyle) -> rec::CapStyle {
    match c {
        swf::LineCapStyle::Round => rec::CapStyle::Round,
        swf::LineCapStyle::None => rec::CapStyle::None,
        swf::LineCapStyle::Square => rec::CapStyle::Square,
    }
}

pub fn line(l: &swf::LineStyle) -> rec::LineStyle {
    rec::LineStyle {
        width: twips(l.width()),
        fill: fill(l.fill_style()),
        start_cap: cap(l.start_cap()),
        end_cap: cap(l.end_cap()),
        join: match l.join_style() {
            swf::LineJoinStyle::Round => rec::JoinStyle::Round,
            swf::LineJoinStyle::Bevel => rec::JoinStyle::Bevel,
            swf::LineJoinStyle::Miter(m) => rec::JoinStyle::Miter(m.get()),
        },
        allow_scale_x: l.allow_scale_x(),
        allow_scale_y: l.allow_scale_y(),
        pixel_hinting: l.is_pixel_hinted(),
        close_path: l.allow_close(),
    }
}

fn styles(s: &swf::ShapeStyles) -> rec::ShapeStyles {
    rec::ShapeStyles {
        fill_styles: s.fill_styles.iter().map(fill).collect(),
        line_styles: s.line_styles.iter().map(line).collect(),
    }
}

pub fn record(r: &swf::ShapeRecord) -> rec::ShapeRecord {
    match r {
        swf::ShapeRecord::StyleChange(c) => {
            rec::ShapeRecord::StyleChange(Box::new(rec::StyleChange {
                move_to: c.move_to.map(|p| (twips(p.x), twips(p.y))),
                fill_style0: c.fill_style_0,
                fill_style1: c.fill_style_1,
                line_style: c.line_style,
                new_styles: c.new_styles.as_ref().map(styles),
            }))
        }
        swf::ShapeRecord::StraightEdge { delta } => rec::ShapeRecord::StraightEdge {
            dx: twips(delta.dx),
            dy: twips(delta.dy),
        },
        swf::ShapeRecord::CurvedEdge {
            control_delta,
            anchor_delta,
        } => rec::ShapeRecord::CurvedEdge {
            control_dx: twips(control_delta.dx),
            control_dy: twips(control_delta.dy),
            anchor_dx: twips(anchor_delta.dx),
            anchor_dy: twips(anchor_delta.dy),
        },
    }
}

pub fn records(r: &[swf::ShapeRecord]) -> Vec<rec::ShapeRecord> {
    r.iter().map(record).collect()
}

/// A SWF `DefineShape` as the renderer's record.
pub fn shape(s: &swf::Shape) -> rec::DefineShape {
    rec::DefineShape {
        version: s.version,
        id: s.id,
        shape_bounds: rect(&s.shape_bounds),
        edge_bounds: (s.version >= 4).then(|| rect(&s.edge_bounds)),
        flags: rec::ShapeFlags {
            uses_fill_winding_rule: s.flags.contains(swf::ShapeFlag::NON_ZERO_WINDING_RULE),
            uses_non_scaling_strokes: s.flags.contains(swf::ShapeFlag::HAS_NON_SCALING_STROKES),
            uses_scaling_strokes: s.flags.contains(swf::ShapeFlag::HAS_SCALING_STROKES),
        },
        styles: styles(&s.styles),
        records: records(&s.shape),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A SWF of one empty-bodied unknown tag, one truncated-in-content DefineShape (code 2,
    /// which fails to parse) and a ShowFrame: the bad tag is skipped, the rest kept.
    #[test]
    fn tolerant_tags() {
        let mut body = vec![
            0x00, // rect: 0 bits
            0x18, 0x01, // frame rate 1.0
            0x01, 0x00, // 1 frame
        ];
        // DefineShape (code 2) with a 1-byte body: too short to parse.
        body.extend_from_slice(&((2u16 << 6) | 1).to_le_bytes());
        body.push(0xff);
        body.extend_from_slice(&(1u16 << 6).to_le_bytes()); // ShowFrame
        body.extend_from_slice(&[0, 0]); // End
        let mut file = b"FWS\x08".to_vec();
        file.extend_from_slice(&(8 + body.len() as u32).to_le_bytes());
        file.extend_from_slice(&body);
        let buf = swf::decompress_swf(&file[..]).unwrap();
        assert!(swf::parse_swf(&buf).is_err());
        let t = tags(&buf);
        assert_eq!(t.len(), 1);
        assert!(matches!(t[0], swf::Tag::ShowFrame));
    }
}
