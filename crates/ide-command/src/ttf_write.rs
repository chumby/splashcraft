//! A TrueType font file from outlines: a SWF's embedded fonts (DefineFont, DefineFont2/3),
//! whose glyphs are quadratic curves as TrueType's are, written out by the SWF Contents panel
//! and `splashcraft-cli extract`. No hinting. Contours are turned so that outer ones run clockwise
//! and holes the other way, as TrueType's non-zero filling needs (a SWF glyph's direction
//! doesn't matter to the player, which fills even-odd).

/// One glyph: its character, advance and contours (font units, y up), each point with
/// whether it is on the curve.
#[derive(Clone, Debug, Default)]
pub struct Glyph {
    pub unicode: Option<u32>,
    pub advance: u16,
    pub contours: Vec<Vec<(i32, i32, bool)>>,
}

#[derive(Clone, Debug)]
pub struct Font {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub units_per_em: u16,
    /// Above and below the baseline (both positive), and the gap between lines.
    pub ascent: i16,
    pub descent: i16,
    pub line_gap: i16,
    pub glyphs: Vec<Glyph>,
    /// Kerning between two glyphs (their indices in `glyphs`), in font units.
    pub kerning: Vec<(usize, usize, i16)>,
}

/// Twice the signed area (positive: anticlockwise, y up).
fn area(c: &[(i32, i32, bool)]) -> i64 {
    let n = c.len();
    (0..n)
        .map(|i| {
            let (a, b) = (c[i], c[(i + 1) % n]);
            i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1)
        })
        .sum()
}

/// Whether (x, y) is inside the polygon of `c`'s points (even-odd).
fn inside(c: &[(i32, i32, bool)], x: f64, y: f64) -> bool {
    let n = c.len();
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (c[i], c[(i + 1) % n]);
        let (ax, ay, bx, by) = (
            f64::from(a.0),
            f64::from(a.1),
            f64::from(b.0),
            f64::from(b.1),
        );
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
            odd = !odd;
        }
    }
    odd
}

/// Turns each contour: clockwise at an even depth of nesting, anticlockwise at an odd one.
pub fn orient(contours: &mut [Vec<(i32, i32, bool)>]) {
    let depth: Vec<usize> = (0..contours.len())
        .map(|i| {
            let c = &contours[i];
            // A point just off the first on-curve point, inside its own contour's edge.
            let Some(p) = c.iter().find(|p| p.2).or(c.first()) else {
                return 0;
            };
            let (x, y) = (f64::from(p.0) + 0.25, f64::from(p.1) + 0.125);
            (contours.iter().enumerate())
                .filter(|&(j, o)| j != i && o.len() > 2 && inside(o, x, y))
                .count()
        })
        .collect();
    for (c, d) in contours.iter_mut().zip(depth) {
        let a = area(c);
        if (d % 2 == 0 && a > 0) || (d % 2 == 1 && a < 0) {
            c.reverse();
        }
    }
}

struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend(v.to_be_bytes());
    }
    fn i16(&mut self, v: i16) {
        self.0.extend(v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_be_bytes());
    }
}

fn checksum(b: &[u8]) -> u32 {
    let mut sum = 0u32;
    for c in b.chunks(4) {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        sum = sum.wrapping_add(u32::from_be_bytes(w));
    }
    sum
}

fn clamp16(v: i32) -> i16 {
    v.clamp(-32768, 32767) as i16
}

/// The search fields of a binary-searched table: (searchRange, entrySelector, rangeShift)
/// for `n` entries of `size` bytes.
fn search(n: usize, size: usize) -> (u16, u16, u16) {
    let mut p = 1;
    let mut log = 0;
    while p * 2 <= n.max(1) {
        p *= 2;
        log += 1;
    }
    (
        (p * size) as u16,
        log as u16,
        (n.saturating_sub(p) * size) as u16,
    )
}

/// The font file.
pub fn write(font: &Font) -> Vec<u8> {
    let em = i32::from(font.units_per_em);
    // Glyph 0 is .notdef, empty.
    let mut glyphs = vec![Glyph {
        unicode: None,
        advance: (em / 2) as u16,
        contours: Vec::new(),
    }];
    glyphs.extend(font.glyphs.iter().cloned());
    for g in &mut glyphs {
        g.contours.retain(|c| c.len() >= 2);
        orient(&mut g.contours);
    }
    let n = glyphs.len();

    // glyf and loca.
    let mut glyf = Out(Vec::new());
    let mut loca = Vec::with_capacity(n + 1);
    let mut bounds = Vec::with_capacity(n);
    let (mut max_points, mut max_contours) = (0usize, 0usize);
    let mut all = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for g in &glyphs {
        loca.push(glyf.0.len() as u32);
        let pts: Vec<_> = g.contours.iter().flatten().collect();
        if pts.is_empty() {
            bounds.push(None);
            continue;
        }
        let b = pts
            .iter()
            .fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, p| {
                (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
            });
        all = (
            all.0.min(b.0),
            all.1.min(b.1),
            all.2.max(b.2),
            all.3.max(b.3),
        );
        bounds.push(Some(b));
        max_points = max_points.max(pts.len());
        max_contours = max_contours.max(g.contours.len());
        glyf.i16(g.contours.len() as i16);
        for v in [b.0, b.1, b.2, b.3] {
            glyf.i16(clamp16(v));
        }
        let mut end = 0usize;
        for c in &g.contours {
            end += c.len();
            glyf.u16((end - 1) as u16);
        }
        glyf.u16(0); // no instructions
        for p in &pts {
            glyf.u8(u8::from(p.2));
        }
        // Coordinates as 16-bit deltas (flags' short and same bits clear).
        let mut last = 0;
        for p in &pts {
            glyf.i16(clamp16(p.0 - last));
            last = p.0;
        }
        last = 0;
        for p in &pts {
            glyf.i16(clamp16(p.1 - last));
            last = p.1;
        }
        while !glyf.0.len().is_multiple_of(4) {
            glyf.u8(0);
        }
    }
    loca.push(glyf.0.len() as u32);
    if all.0 > all.2 {
        all = (0, 0, 0, 0);
    }
    let mut loca_t = Out(Vec::new());
    for o in &loca {
        loca_t.u32(*o);
    }

    // hmtx and the metrics hhea keeps.
    let mut hmtx = Out(Vec::new());
    let (mut adv_max, mut min_lsb, mut min_rsb, mut max_extent) =
        (0u16, i32::MAX, i32::MAX, i32::MIN);
    for (g, b) in glyphs.iter().zip(&bounds) {
        let lsb = b.map_or(0, |b| b.0);
        hmtx.u16(g.advance);
        hmtx.i16(clamp16(lsb));
        adv_max = adv_max.max(g.advance);
        if let Some(b) = b {
            min_lsb = min_lsb.min(b.0);
            min_rsb = min_rsb.min(i32::from(g.advance) - b.2);
            max_extent = max_extent.max(b.2);
        }
    }
    if min_lsb == i32::MAX {
        (min_lsb, min_rsb, max_extent) = (0, 0, 0);
    }

    let mut head = Out(Vec::new());
    head.u32(0x0001_0000);
    head.u32(0x0001_0000);
    head.u32(0); // checkSumAdjustment, set last
    head.u32(0x5F0F_3CF5);
    head.u16(0x0009); // baseline at y = 0, integer scaling
    head.u16(font.units_per_em);
    head.0.extend([0u8; 16]); // created, modified
    for v in [all.0, all.1, all.2, all.3] {
        head.i16(clamp16(v));
    }
    head.u16(u16::from(font.bold) | u16::from(font.italic) << 1);
    head.u16(8);
    head.i16(2);
    head.i16(1); // long loca
    head.i16(0);

    let mut hhea = Out(Vec::new());
    hhea.u32(0x0001_0000);
    hhea.i16(font.ascent);
    hhea.i16(-font.descent);
    hhea.i16(font.line_gap);
    hhea.u16(adv_max);
    hhea.i16(clamp16(min_lsb));
    hhea.i16(clamp16(min_rsb));
    hhea.i16(clamp16(max_extent));
    hhea.i16(1);
    hhea.i16(0);
    hhea.i16(0);
    hhea.0.extend([0u8; 8]);
    hhea.i16(0);
    hhea.u16(n as u16);

    let mut maxp = Out(Vec::new());
    maxp.u32(0x0001_0000);
    maxp.u16(n as u16);
    maxp.u16(max_points as u16);
    maxp.u16(max_contours as u16);
    maxp.u16(0);
    maxp.u16(0);
    maxp.u16(2);
    for _ in 0..8 {
        maxp.u16(0);
    }

    // cmap: format 4, the Basic Multilingual Plane.
    let mut map: Vec<(u16, u16)> = Vec::new();
    for (i, g) in glyphs.iter().enumerate() {
        if let Some(c) = g.unicode.and_then(|c| u16::try_from(c).ok())
            && c != 0xFFFF
            && !map.iter().any(|m| m.0 == c)
        {
            map.push((c, i as u16));
        }
    }
    map.sort();
    let mut segs: Vec<(u16, u16, u16)> = Vec::new(); // start, end, first glyph
    for &(c, g) in &map {
        match segs.last_mut() {
            Some(s) if s.1 + 1 == c && s.2 + (c - s.0) == g => s.1 = c,
            _ => segs.push((c, c, g)),
        }
    }
    segs.push((0xFFFF, 0xFFFF, 0));
    let sc = segs.len();
    let mut f4 = Out(Vec::new());
    f4.u16(4);
    f4.u16((16 + sc * 8) as u16);
    f4.u16(0);
    f4.u16((sc * 2) as u16);
    let (sr, es, rs) = search(sc, 2);
    f4.u16(sr);
    f4.u16(es);
    f4.u16(rs);
    for s in &segs {
        f4.u16(s.1);
    }
    f4.u16(0);
    for s in &segs {
        f4.u16(s.0);
    }
    for s in &segs {
        f4.u16(if s.0 == 0xFFFF {
            1
        } else {
            s.2.wrapping_sub(s.0)
        });
    }
    for _ in &segs {
        f4.u16(0);
    }
    let mut cmap = Out(Vec::new());
    cmap.u16(0);
    cmap.u16(2);
    for (platform, encoding) in [(0, 3), (3, 1)] {
        cmap.u16(platform);
        cmap.u16(encoding);
        cmap.u32(4 + 2 * 8);
    }
    cmap.0.extend(f4.0);

    // name: the family, style and full name in Windows' UTF-16.
    let style = match (font.bold, font.italic) {
        (false, false) => "Regular",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (true, true) => "Bold Italic",
    };
    let family = if font.family.trim().is_empty() {
        "Untitled".to_string()
    } else {
        font.family.trim().to_string()
    };
    let full = if style == "Regular" {
        family.clone()
    } else {
        format!("{family} {style}")
    };
    let ps: String = full
        .chars()
        .filter(|c| c.is_ascii_graphic() && !"[](){}<>/%".contains(*c))
        .take(63)
        .collect();
    let names = [
        (1u16, family.clone()),
        (2, style.to_string()),
        (3, format!("{full}; extracted")),
        (4, full.clone()),
        (6, if ps.is_empty() { "Untitled".into() } else { ps }),
    ];
    let mut strings = Vec::new();
    let mut name = Out(Vec::new());
    name.u16(0);
    name.u16(names.len() as u16);
    name.u16((6 + names.len() * 12) as u16);
    for (id, s) in &names {
        let b: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        name.u16(3);
        name.u16(1);
        name.u16(0x409);
        name.u16(*id);
        name.u16(b.len() as u16);
        name.u16(strings.len() as u16);
        strings.extend(b);
    }
    name.0.extend(strings);

    let mut post = Out(Vec::new());
    post.u32(0x0003_0000);
    post.u32(if font.italic {
        (-12i32 << 16) as u32
    } else {
        0
    });
    post.i16(clamp16(-em / 10));
    post.i16(clamp16(em / 20));
    post.0.extend([0u8; 20]);

    let mut os2 = Out(Vec::new());
    let widths: Vec<i32> = glyphs[1..].iter().map(|g| i32::from(g.advance)).collect();
    let avg = if widths.is_empty() {
        em / 2
    } else {
        widths.iter().sum::<i32>() / widths.len() as i32
    };
    os2.u16(4);
    os2.i16(clamp16(avg));
    os2.u16(if font.bold { 700 } else { 400 });
    os2.u16(5);
    os2.u16(0); // installable
    for v in [em * 65 / 100, em * 60 / 100, 0, em * 7 / 100] {
        os2.i16(clamp16(v)); // subscript
    }
    for v in [em * 65 / 100, em * 60 / 100, 0, em * 35 / 100] {
        os2.i16(clamp16(v)); // superscript
    }
    os2.i16(clamp16(em / 20));
    os2.i16(clamp16(em * 26 / 100));
    os2.i16(0);
    os2.0.extend([0u8; 10]); // PANOSE
    os2.0.extend([0u8; 16]); // Unicode ranges
    os2.0.extend(*b"    ");
    let sel = if font.bold || font.italic {
        u16::from(font.italic) | u16::from(font.bold) << 5
    } else {
        0x40
    };
    os2.u16(sel);
    os2.u16(map.first().map_or(0x20, |m| m.0));
    os2.u16(map.last().map_or(0x20, |m| m.0));
    os2.i16(font.ascent);
    os2.i16(-font.descent);
    os2.i16(font.line_gap);
    os2.u16(font.ascent.max(0) as u16);
    os2.u16(font.descent.max(0) as u16);
    os2.u32(1); // Latin 1
    os2.u32(0);
    os2.i16(clamp16(em / 2));
    os2.i16(clamp16(em * 7 / 10));
    os2.u16(0);
    os2.u16(0x20);
    os2.u16(2);

    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"OS/2", os2.0),
        (*b"cmap", cmap.0),
        (*b"glyf", glyf.0),
        (*b"head", head.0),
        (*b"hhea", hhea.0),
        (*b"hmtx", hmtx.0),
        (*b"loca", loca_t.0),
        (*b"maxp", maxp.0),
        (*b"name", name.0),
        (*b"post", post.0),
    ];
    let mut pairs: Vec<(u16, u16, i16)> = (font.kerning.iter())
        .filter(|k| k.0 < font.glyphs.len() && k.1 < font.glyphs.len() && k.2 != 0)
        .map(|k| (k.0 as u16 + 1, k.1 as u16 + 1, k.2))
        .collect();
    pairs.sort();
    pairs.dedup_by_key(|p| (p.0, p.1));
    if !pairs.is_empty() && pairs.len() < 10000 {
        let mut kern = Out(Vec::new());
        kern.u16(0);
        kern.u16(1);
        kern.u16(0);
        kern.u16((14 + pairs.len() * 6) as u16);
        kern.u16(1);
        kern.u16(pairs.len() as u16);
        let (sr, es, rs) = search(pairs.len(), 6);
        kern.u16(sr);
        kern.u16(es);
        kern.u16(rs);
        for p in &pairs {
            kern.u16(p.0);
            kern.u16(p.1);
            kern.i16(p.2);
        }
        tables.push((*b"kern", kern.0));
    }
    tables.sort_by_key(|t| t.0);

    let nt = tables.len();
    let mut out = Out(Vec::new());
    out.u32(0x0001_0000);
    out.u16(nt as u16);
    let (sr, es, rs) = search(nt, 16);
    out.u16(sr);
    out.u16(es);
    out.u16(rs);
    let mut offset = 12 + 16 * nt;
    let mut head_at = 0;
    for (tag, data) in &tables {
        out.0.extend(tag);
        out.u32(checksum(data));
        out.u32(offset as u32);
        out.u32(data.len() as u32);
        if tag == b"head" {
            head_at = offset;
        }
        offset += data.len().div_ceil(4) * 4;
    }
    for (_, data) in &tables {
        out.0.extend(data);
        while !out.0.len().is_multiple_of(4) {
            out.u8(0);
        }
    }
    let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out.0));
    out.0[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
    out.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_reads_back() {
        // A square with a square hole, both written anticlockwise.
        let sq = |a: i32, b: i32| vec![(a, a, true), (b, a, true), (b, b, true), (a, b, true)];
        let font = Font {
            family: "Boxes".into(),
            bold: true,
            italic: false,
            units_per_em: 1024,
            ascent: 900,
            descent: 200,
            line_gap: 0,
            glyphs: vec![
                Glyph {
                    unicode: Some('A' as u32),
                    advance: 700,
                    contours: vec![sq(0, 600), sq(100, 500)],
                },
                Glyph {
                    unicode: Some('B' as u32),
                    advance: 650,
                    contours: vec![vec![(0, 0, true), (300, 600, false), (600, 0, true)]],
                },
                Glyph {
                    unicode: Some(' ' as u32),
                    advance: 300,
                    contours: vec![],
                },
            ],
            kerning: vec![(0, 1, -40)],
        };
        let bytes = write(&font);
        let f = ttf_parser::Face::parse(&bytes, 0).unwrap();
        assert_eq!(f.number_of_glyphs(), 4);
        assert_eq!(f.units_per_em(), 1024);
        let a = f.glyph_index('A').unwrap();
        assert_eq!(a.0, 1);
        assert_eq!(f.glyph_hor_advance(a), Some(700));
        assert_eq!(f.glyph_index(' ').unwrap().0, 3);
        assert!(f.is_bold());
        let names: Vec<String> = (f.names().into_iter())
            .filter(|n| n.name_id == 1)
            .filter_map(|n| n.to_string())
            .collect();
        assert_eq!(names, ["Boxes"]);
        struct Count(usize, Vec<(f32, f32)>);
        impl ttf_parser::OutlineBuilder for Count {
            fn move_to(&mut self, x: f32, y: f32) {
                self.0 += 1;
                self.1.push((x, y));
            }
            fn line_to(&mut self, x: f32, y: f32) {
                self.1.push((x, y));
            }
            fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) {
                self.1.push((x, y));
            }
            fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
            fn close(&mut self) {}
        }
        let mut c = Count(0, Vec::new());
        let r = f.outline_glyph(a, &mut c).unwrap();
        assert_eq!(c.0, 2);
        assert_eq!((r.x_min, r.y_min, r.x_max, r.y_max), (0, 0, 600, 600));
        // The outer square clockwise, the hole anticlockwise.
        let mut contours = vec![sq(0, 600), sq(100, 500)];
        orient(&mut contours);
        assert!(area(&contours[0]) < 0 && area(&contours[1]) > 0);
        let b = f.glyph_index('B').unwrap();
        let mut c = Count(0, Vec::new());
        f.outline_glyph(b, &mut c).unwrap();
        assert_eq!(c.0, 1);
    }
}
