//! TrueType (or OpenType) to OpenType CFF: the font data of a DefineFont4 tag, which the SWF
//! Player's text engine (`flash.text.engine`, TLF) needs as an "OTTO" font with CFF outlines.
//!
//! [`subset`] keeps `.notdef`, the space and the requested characters and writes them as a
//! CID-keyed CFF (Adobe-Identity-0, one Font DICT, Type 2 charstrings), as Flex's font
//! transcoder does, with the
//! OpenType tables around it: head, hhea, hmtx, maxp 0.5, OS/2, cmap, name, post 3.0 and empty
//! GDEF, GSUB and GPOS. TrueType's quadratic curves become exact cubics (integer font units);
//! a CFF source's cubics are kept. No hints and no subroutines.
//!
//! Pure Rust, wasm-safe.

use std::collections::BTreeMap;

/// One glyph of the subset.
struct Glyph {
    advance: u16,
    /// Contours of cubic segments in font units, y up: start point, then (c1, c2, end).
    contours: Vec<((i32, i32), Vec<Seg>)>,
    bbox: Option<[i32; 4]>,
}

#[derive(Clone, Copy)]
enum Seg {
    Line((i32, i32)),
    Cubic((i32, i32), (i32, i32), (i32, i32)),
}

struct Pen {
    contours: Vec<((i32, i32), Vec<Seg>)>,
    at: (f32, f32),
    start: (f32, f32),
}

fn r(x: f32, y: f32) -> (i32, i32) {
    (x.round() as i32, y.round() as i32)
}

impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push((r(x, y), Vec::new()));
        self.at = (x, y);
        self.start = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        if let Some(c) = self.contours.last_mut() {
            c.1.push(Seg::Line(r(x, y)));
        }
        self.at = (x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        // The exact cubic: control points two thirds of the way to the quadratic's.
        let (x0, y0) = self.at;
        let c1 = r(x0 + (x1 - x0) * 2.0 / 3.0, y0 + (y1 - y0) * 2.0 / 3.0);
        let c2 = r(x + (x1 - x) * 2.0 / 3.0, y + (y1 - y) * 2.0 / 3.0);
        if let Some(c) = self.contours.last_mut() {
            c.1.push(Seg::Cubic(c1, c2, r(x, y)));
        }
        self.at = (x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        if let Some(c) = self.contours.last_mut() {
            c.1.push(Seg::Cubic(r(x1, y1), r(x2, y2), r(x, y)));
        }
        self.at = (x, y);
    }

    fn close(&mut self) {
        // CFF closes contours itself; a closing line back to the start is dropped.
        if let Some(c) = self.contours.last_mut()
            && let Some(Seg::Line(p)) = c.1.last()
            && *p == c.0
        {
            c.1.pop();
        }
        self.at = self.start;
    }
}

fn bbox(contours: &[((i32, i32), Vec<Seg>)]) -> Option<[i32; 4]> {
    let mut b: Option<[i32; 4]> = None;
    let mut add = |p: (i32, i32)| {
        let v = b.get_or_insert([p.0, p.1, p.0, p.1]);
        v[0] = v[0].min(p.0);
        v[1] = v[1].min(p.1);
        v[2] = v[2].max(p.0);
        v[3] = v[3].max(p.1);
    };
    for (s, segs) in contours {
        add(*s);
        for g in segs {
            match *g {
                Seg::Line(p) => add(p),
                // Control points bound the curve (a little loosely).
                Seg::Cubic(a, c, e) => {
                    add(a);
                    add(c);
                    add(e);
                }
            }
        }
    }
    b
}

/// The OpenType CFF font of `codes` (and the space) from `font` (TrueType or OpenType), and
/// the code points kept (those the font has), sorted.
pub fn subset(font: &[u8], codes: &[u32]) -> Result<(Vec<u8>, Vec<u32>), String> {
    let face = ttf_parser::Face::parse(font, 0).map_err(|e| format!("font: {e}"))?;
    let upem = face.units_per_em();
    let mut kept: Vec<u32> = codes
        .iter()
        .copied()
        .chain([32])
        .filter(|&c| {
            char::from_u32(c)
                .and_then(|ch| face.glyph_index(ch))
                .is_some()
        })
        .collect();
    kept.sort_unstable();
    kept.dedup();
    let outline = |gid: ttf_parser::GlyphId| {
        let mut pen = Pen {
            contours: Vec::new(),
            at: (0.0, 0.0),
            start: (0.0, 0.0),
        };
        face.outline_glyph(gid, &mut pen);
        let b = bbox(&pen.contours);
        (pen.contours, b)
    };
    // .notdef: the font's own glyph 0, or a box.
    let mut glyphs = Vec::new();
    let (c0, b0) = outline(ttf_parser::GlyphId(0));
    let adv0 = face
        .glyph_hor_advance(ttf_parser::GlyphId(0))
        .unwrap_or(upem / 2);
    if c0.is_empty() {
        let (w, h, t) = (
            i32::from(adv0),
            i32::from(face.ascender()),
            (i32::from(upem) / 16).max(1),
        );
        let outer = (
            (t, 0),
            vec![
                Seg::Line((w - t, 0)),
                Seg::Line((w - t, h)),
                Seg::Line((t, h)),
            ],
        );
        let inner = (
            (2 * t, t),
            vec![
                Seg::Line((2 * t, h - t)),
                Seg::Line((w - 2 * t, h - t)),
                Seg::Line((w - 2 * t, t)),
            ],
        );
        let contours = vec![outer, inner];
        let b = bbox(&contours);
        glyphs.push(Glyph {
            advance: adv0,
            contours,
            bbox: b,
        });
    } else {
        glyphs.push(Glyph {
            advance: adv0,
            contours: c0,
            bbox: b0,
        });
    }
    let mut cmap: BTreeMap<u32, u16> = BTreeMap::new();
    for &c in &kept {
        let gid = face.glyph_index(char::from_u32(c).unwrap()).unwrap();
        let (contours, b) = outline(gid);
        cmap.insert(c, glyphs.len() as u16);
        glyphs.push(Glyph {
            advance: face.glyph_hor_advance(gid).unwrap_or(0),
            contours,
            bbox: b,
        });
    }
    let names = Names::of(&face);
    let cff = cff_table(&face, &glyphs, &names);
    Ok((otf(&face, font, &glyphs, &cmap, &names, cff), kept))
}

/// The font's names, for the CFF and the name table.
struct Names {
    family: String,
    subfamily: String,
    full: String,
    postscript: String,
    copyright: String,
    notice: String,
}

impl Names {
    fn of(face: &ttf_parser::Face) -> Names {
        let get = |id: u16| {
            face.names()
                .into_iter()
                .filter(|n| n.name_id == id && n.is_unicode())
                .find_map(|n| n.to_string())
        };
        let family = get(ttf_parser::name_id::FAMILY).unwrap_or_else(|| "Font".into());
        let subfamily = get(ttf_parser::name_id::SUBFAMILY).unwrap_or_else(|| "Regular".into());
        let full = get(ttf_parser::name_id::FULL_NAME).unwrap_or_else(|| family.clone());
        let ps: String = get(ttf_parser::name_id::POST_SCRIPT_NAME)
            .unwrap_or_else(|| family.clone())
            .chars()
            .filter(|c| c.is_ascii_graphic() && !"[](){}<>/%".contains(*c))
            .take(63)
            .collect();
        Names {
            family,
            subfamily,
            full,
            postscript: if ps.is_empty() { "Font".into() } else { ps },
            copyright: get(ttf_parser::name_id::COPYRIGHT_NOTICE).unwrap_or_default(),
            notice: get(ttf_parser::name_id::TRADEMARK).unwrap_or_default(),
        }
    }
}

// ------------------------------------------------------------------------------- CFF

/// A CFF INDEX of `items`.
fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return out;
    }
    let total: usize = items.iter().map(Vec::len).sum::<usize>() + 1;
    let off_size = match total {
        0..=0xFF => 1,
        0x100..=0xFFFF => 2,
        0x1_0000..=0xFF_FFFF => 3,
        _ => 4,
    };
    out.push(off_size as u8);
    let mut o = 1usize;
    let put = |out: &mut Vec<u8>, v: usize| out.extend(&(v as u32).to_be_bytes()[4 - off_size..]);
    put(&mut out, o);
    for i in items {
        o += i.len();
        put(&mut out, o);
    }
    for i in items {
        out.extend(i);
    }
    out
}

/// A DICT integer operand.
fn dict_int(out: &mut Vec<u8>, v: i32) {
    match v {
        -107..=107 => out.push((v + 139) as u8),
        108..=1131 => {
            let w = v - 108;
            out.extend([(w / 256 + 247) as u8, (w % 256) as u8]);
        }
        -1131..=-108 => {
            let w = -v - 108;
            out.extend([(w / 256 + 251) as u8, (w % 256) as u8]);
        }
        -32768..=32767 => {
            out.push(28);
            out.extend((v as i16).to_be_bytes());
        }
        _ => {
            out.push(29);
            out.extend(v.to_be_bytes());
        }
    }
}

/// A 5-byte DICT integer (offsets, so sizes do not change between passes).
fn dict_int5(out: &mut Vec<u8>, v: i32) {
    out.push(29);
    out.extend(v.to_be_bytes());
}

/// A DICT real operand (nibbles).
fn dict_real(out: &mut Vec<u8>, v: f64) {
    let s = format!("{v:e}");
    let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let mut nib = Vec::new();
    for ch in mant.chars() {
        nib.push(match ch {
            '0'..='9' => ch as u8 - b'0',
            '.' => 0xA,
            '-' => 0xE,
            _ => continue,
        });
    }
    if exp != 0 {
        nib.push(if exp > 0 { 0xB } else { 0xC });
        for ch in exp.abs().to_string().chars() {
            nib.push(ch as u8 - b'0');
        }
    }
    nib.push(0xF);
    if nib.len() % 2 == 1 {
        nib.push(0xF);
    }
    out.push(30);
    for p in nib.chunks(2) {
        out.push((p[0] << 4) | p[1]);
    }
}

fn op(out: &mut Vec<u8>, code: u16) {
    if code >= 1200 {
        out.extend([12, (code - 1200) as u8]);
    } else {
        out.push(code as u8);
    }
}

/// A Type 2 charstring number.
fn cs_num(out: &mut Vec<u8>, v: i32) {
    match v {
        -107..=107 => out.push((v + 139) as u8),
        108..=1131 => {
            let w = v - 108;
            out.extend([(w / 256 + 247) as u8, (w % 256) as u8]);
        }
        -1131..=-108 => {
            let w = -v - 108;
            out.extend([(w / 256 + 251) as u8, (w % 256) as u8]);
        }
        _ => {
            out.push(28);
            out.extend((v.clamp(-32768, 32767) as i16).to_be_bytes());
        }
    }
}

/// A glyph's charstring: its advance (all widths are given: defaultWidthX and nominalWidthX
/// are 0), the contours as rmoveto / rlineto / rrcurveto, endchar.
fn charstring(g: &Glyph) -> Vec<u8> {
    let mut out = Vec::new();
    let mut width = Some(i32::from(g.advance));
    let mut at = (0, 0);
    for (start, segs) in &g.contours {
        if let Some(w) = width.take() {
            cs_num(&mut out, w);
        }
        cs_num(&mut out, start.0 - at.0);
        cs_num(&mut out, start.1 - at.1);
        out.push(21); // rmoveto
        at = *start;
        // Runs of lines and of curves share an operator (at most 48 operands each).
        let mut i = 0;
        while i < segs.len() {
            let line = matches!(segs[i], Seg::Line(_));
            let mut n = 0;
            while i < segs.len()
                && matches!(segs[i], Seg::Line(_)) == line
                && n < if line { 24 } else { 8 }
            {
                match segs[i] {
                    Seg::Line(p) => {
                        cs_num(&mut out, p.0 - at.0);
                        cs_num(&mut out, p.1 - at.1);
                        at = p;
                    }
                    Seg::Cubic(a, b, e) => {
                        for p in [a, b, e] {
                            cs_num(&mut out, p.0 - at.0);
                            cs_num(&mut out, p.1 - at.1);
                            at = p;
                        }
                    }
                }
                i += 1;
                n += 1;
            }
            out.push(if line { 5 } else { 8 }); // rlineto / rrcurveto
        }
    }
    if let Some(w) = width {
        cs_num(&mut out, w);
    }
    out.push(14); // endchar
    out
}

/// The CFF table: CID-keyed (Adobe-Identity-0), glyph i is CID i, one Font DICT.
fn cff_table(face: &ttf_parser::Face, glyphs: &[Glyph], names: &Names) -> Vec<u8> {
    let upem = f64::from(face.units_per_em());
    // Strings (SIDs from 391).
    let strings: Vec<Vec<u8>> = [
        "Adobe",
        "Identity",
        &names.full,
        &names.family,
        &names.notice,
        &names.copyright,
        &format!("{}-FD", names.postscript),
    ]
    .iter()
    .map(|s| {
        s.chars()
            .filter(|c| c.is_ascii() && !c.is_ascii_control())
            .collect::<String>()
            .into_bytes()
    })
    .collect();
    let sid = |i: i32| 391 + i;
    let fb = glyphs
        .iter()
        .filter_map(|g| g.bbox)
        .fold([0, 0, 0, 0], |a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
    let charstrings = index(&glyphs.iter().map(charstring).collect::<Vec<_>>());
    let n = glyphs.len() as i32;
    // charset format 2: CIDs 1..n-1 for glyphs 1..n-1.
    let mut charset = vec![2];
    if n > 1 {
        charset.extend(1u16.to_be_bytes());
        charset.extend(((n - 2) as u16).to_be_bytes());
    }
    // FDSelect format 3: every glyph in Font DICT 0.
    let mut fdselect = vec![3];
    fdselect.extend(1u16.to_be_bytes());
    fdselect.extend(0u16.to_be_bytes());
    fdselect.push(0);
    fdselect.extend((n as u16).to_be_bytes());
    let mut private = Vec::new();
    dict_int(&mut private, 0);
    op(&mut private, 20); // defaultWidthX
    dict_int(&mut private, 0);
    op(&mut private, 21); // nominalWidthX
    let top = |offsets: [i32; 5]| {
        let [charset_at, fdselect_at, charstrings_at, fdarray_at, _] = offsets;
        let mut d = Vec::new();
        dict_int(&mut d, sid(0));
        dict_int(&mut d, sid(1));
        dict_int(&mut d, 0);
        op(&mut d, 1230); // ROS
        dict_int(&mut d, sid(4));
        op(&mut d, 1); // Notice
        dict_int(&mut d, sid(5));
        op(&mut d, 1200); // Copyright
        dict_int(&mut d, sid(2));
        op(&mut d, 2); // FullName
        dict_int(&mut d, sid(3));
        op(&mut d, 3); // FamilyName
        for v in fb {
            dict_int(&mut d, v);
        }
        op(&mut d, 5); // FontBBox
        dict_int(&mut d, n);
        op(&mut d, 1234); // CIDCount
        dict_int5(&mut d, charset_at);
        op(&mut d, 15); // charset
        dict_int5(&mut d, fdselect_at);
        op(&mut d, 1237); // FDSelect
        dict_int5(&mut d, charstrings_at);
        op(&mut d, 17); // CharStrings
        dict_int5(&mut d, fdarray_at);
        op(&mut d, 1236); // FDArray
        d
    };
    let font_dict = |private_at: i32| {
        let mut d = Vec::new();
        dict_int(&mut d, sid(6));
        op(&mut d, 1238); // FontName
        for v in [1.0 / upem, 0.0, 0.0, 1.0 / upem, 0.0, 0.0] {
            if v == 0.0 {
                dict_int(&mut d, 0)
            } else {
                dict_real(&mut d, v)
            }
        }
        op(&mut d, 1207); // FontMatrix
        dict_int5(&mut d, private.len() as i32);
        dict_int5(&mut d, private_at);
        op(&mut d, 18); // Private
        d
    };
    let header = [1u8, 0, 4, 4];
    let name_index = index(&[names.postscript.clone().into_bytes()]);
    let string_index = index(&strings);
    let gsubrs = index(&[]);
    // Two passes: the offsets are 5-byte operands, so the sizes are known before them.
    let top_len = index(&[top([0; 5])]).len();
    let fd_len = index(&[font_dict(0)]).len();
    let base = header.len() + name_index.len() + top_len + string_index.len() + gsubrs.len();
    let charset_at = base;
    let fdselect_at = charset_at + charset.len();
    let charstrings_at = fdselect_at + fdselect.len();
    let fdarray_at = charstrings_at + charstrings.len();
    let private_at = fdarray_at + fd_len;
    let mut out = header.to_vec();
    out.extend(name_index);
    out.extend(index(&[top([
        charset_at as i32,
        fdselect_at as i32,
        charstrings_at as i32,
        fdarray_at as i32,
        0,
    ])]));
    out.extend(string_index);
    out.extend(gsubrs);
    out.extend(charset);
    out.extend(fdselect);
    out.extend(charstrings);
    out.extend(index(&[font_dict(private_at as i32)]));
    out.extend(&private);
    out
}

// --------------------------------------------------------------------------- OpenType

fn be16(out: &mut Vec<u8>, v: u16) {
    out.extend(v.to_be_bytes());
}

fn raw_table<'a>(font: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let n = u16::from_be_bytes(font.get(4..6)?.try_into().ok()?) as usize;
    for i in 0..n {
        let r = font.get(12 + 16 * i..28 + 16 * i)?;
        if &r[..4] == tag {
            let off = u32::from_be_bytes(r[8..12].try_into().ok()?) as usize;
            let len = u32::from_be_bytes(r[12..16].try_into().ok()?) as usize;
            return font.get(off..off + len);
        }
    }
    None
}

fn checksum(t: &[u8]) -> u32 {
    let mut s = 0u32;
    for c in t.chunks(4) {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        s = s.wrapping_add(u32::from_be_bytes(w));
    }
    s
}

/// The OpenType font around the CFF table.
fn otf(
    face: &ttf_parser::Face,
    font: &[u8],
    glyphs: &[Glyph],
    cmap: &BTreeMap<u32, u16>,
    names: &Names,
    cff: Vec<u8>,
) -> Vec<u8> {
    let n = glyphs.len() as u16;
    let fb = glyphs
        .iter()
        .filter_map(|g| g.bbox)
        .fold([0, 0, 0, 0], |a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
    let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    tables.push((*b"CFF ", cff));

    // head: the source's, with the subset's bounding box and no glyf.
    let mut head = raw_table(font, b"head")
        .map(<[u8]>::to_vec)
        .unwrap_or_else(|| vec![0; 54]);
    head.resize(54, 0);
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[8..12].copy_from_slice(&[0; 4]);
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&face.units_per_em().to_be_bytes());
    for (i, v) in fb.iter().enumerate() {
        head[36 + 2 * i..38 + 2 * i].copy_from_slice(&(*v as i16).to_be_bytes());
    }
    head[50..52].copy_from_slice(&0i16.to_be_bytes());
    head[52..54].copy_from_slice(&0i16.to_be_bytes());
    tables.push((*b"head", head));

    // hhea: the source's metrics, the subset's extremes and number of metrics.
    let mut hhea = raw_table(font, b"hhea")
        .map(<[u8]>::to_vec)
        .unwrap_or_else(|| vec![0; 36]);
    hhea.resize(36, 0);
    let max_adv = glyphs.iter().map(|g| g.advance).max().unwrap_or(0);
    let lsbs: Vec<i32> = glyphs.iter().map(|g| g.bbox.map_or(0, |b| b[0])).collect();
    let min_lsb = glyphs
        .iter()
        .filter_map(|g| g.bbox.map(|b| b[0]))
        .min()
        .unwrap_or(0);
    let min_rsb = glyphs
        .iter()
        .filter_map(|g| g.bbox.map(|b| i32::from(g.advance) - b[2]))
        .min()
        .unwrap_or(0);
    let max_ext = glyphs
        .iter()
        .filter_map(|g| g.bbox.map(|b| b[2]))
        .max()
        .unwrap_or(0);
    hhea[10..12].copy_from_slice(&max_adv.to_be_bytes());
    hhea[12..14].copy_from_slice(&(min_lsb as i16).to_be_bytes());
    hhea[14..16].copy_from_slice(&(min_rsb as i16).to_be_bytes());
    hhea[16..18].copy_from_slice(&(max_ext as i16).to_be_bytes());
    hhea[34..36].copy_from_slice(&n.to_be_bytes());
    tables.push((*b"hhea", hhea));

    let mut hmtx = Vec::new();
    for (g, lsb) in glyphs.iter().zip(&lsbs) {
        be16(&mut hmtx, g.advance);
        hmtx.extend((*lsb as i16).to_be_bytes());
    }
    tables.push((*b"hmtx", hmtx));

    let mut maxp = 0x0000_5000u32.to_be_bytes().to_vec();
    be16(&mut maxp, n);
    tables.push((*b"maxp", maxp));

    // OS/2: the source's, with the subset's first and last characters.
    if let Some(os2) = raw_table(font, b"OS/2") {
        let mut os2 = os2.to_vec();
        if os2.len() >= 68 {
            let first = cmap.keys().next().copied().unwrap_or(32).min(0xFFFF) as u16;
            let last = cmap.keys().last().copied().unwrap_or(32).min(0xFFFF) as u16;
            os2[64..66].copy_from_slice(&first.to_be_bytes());
            os2[66..68].copy_from_slice(&last.to_be_bytes());
        }
        tables.push((*b"OS/2", os2));
    }

    tables.push((*b"cmap", cmap_table(cmap)));
    tables.push((*b"name", name_table(names)));

    // post 3.0: the source's italic angle and underline, no glyph names.
    let mut post = 0x0003_0000u32.to_be_bytes().to_vec();
    match raw_table(font, b"post") {
        Some(p) if p.len() >= 16 => post.extend(&p[4..16]),
        _ => post.extend([0; 12]),
    }
    post.extend([0; 16]);
    tables.push((*b"post", post));

    // Empty layout tables, as Flex writes them (a latn script with no features or lookups).
    let mut gdef = 0x0001_0000u32.to_be_bytes().to_vec();
    gdef.extend([0; 8]);
    tables.push((*b"GDEF", gdef));
    let layout = || {
        let mut t = 0x0001_0000u32.to_be_bytes().to_vec();
        be16(&mut t, 10); // ScriptList
        be16(&mut t, 28); // FeatureList
        be16(&mut t, 30); // LookupList
        // ScriptList: one script, latn, at 8 from the list.
        be16(&mut t, 1);
        t.extend(b"latn");
        be16(&mut t, 8);
        // Script: DefaultLangSys at 4, no LangSys records.
        be16(&mut t, 4);
        be16(&mut t, 0);
        // LangSys: no required feature, no features.
        be16(&mut t, 0);
        be16(&mut t, 0xFFFF);
        be16(&mut t, 0);
        // FeatureList, LookupList: empty.
        be16(&mut t, 0);
        be16(&mut t, 0);
        t
    };
    tables.push((*b"GPOS", layout()));
    tables.push((*b"GSUB", layout()));

    tables.sort_by_key(|t| t.0);
    let count = tables.len() as u16;
    let mut sr = 1u16;
    let mut es = 0u16;
    while sr * 2 <= count {
        sr *= 2;
        es += 1;
    }
    let mut out = b"OTTO".to_vec();
    be16(&mut out, count);
    be16(&mut out, sr * 16);
    be16(&mut out, es);
    be16(&mut out, count * 16 - sr * 16);
    let mut offset = 12 + 16 * tables.len();
    let mut body = Vec::new();
    let mut head_at = 0;
    for (tag, t) in &tables {
        out.extend(tag);
        out.extend(checksum(t).to_be_bytes());
        out.extend((offset as u32).to_be_bytes());
        out.extend((t.len() as u32).to_be_bytes());
        if tag == b"head" {
            head_at = offset;
        }
        body.extend(t);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + 16 * tables.len() + body.len();
    }
    out.extend(body);
    let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
    out
}

/// cmap: one format 4 subtable (Windows, Unicode BMP) of the subset.
fn cmap_table(map: &BTreeMap<u32, u16>) -> Vec<u8> {
    // Segments of consecutive codes with consecutive glyphs.
    let mut segs: Vec<(u16, u16, u16)> = Vec::new(); // (start, end, first glyph)
    for (&c, &g) in map.iter().filter(|(c, _)| **c < 0xFFFF) {
        let c = c as u16;
        match segs.last_mut() {
            Some((s, e, g0)) if *e + 1 == c && *g0 + (c - *s) == g => *e = c,
            _ => segs.push((c, c, g)),
        }
    }
    segs.push((0xFFFF, 0xFFFF, 0));
    let n = segs.len() as u16;
    let mut sr = 1u16;
    let mut es = 0u16;
    while sr * 2 <= n {
        sr *= 2;
        es += 1;
    }
    let mut sub = Vec::new();
    be16(&mut sub, 4);
    be16(&mut sub, 16 + 8 * n);
    be16(&mut sub, 0);
    be16(&mut sub, n * 2);
    be16(&mut sub, sr * 2);
    be16(&mut sub, es);
    be16(&mut sub, n * 2 - sr * 2);
    for s in &segs {
        be16(&mut sub, s.1);
    }
    be16(&mut sub, 0);
    for s in &segs {
        be16(&mut sub, s.0);
    }
    for s in &segs {
        // idDelta: glyph - code (mod 65536); the last segment maps to glyph 0 (delta 1).
        let d = if s.0 == 0xFFFF {
            1
        } else {
            s.2.wrapping_sub(s.0)
        };
        be16(&mut sub, d);
    }
    for _ in &segs {
        be16(&mut sub, 0);
    }
    let mut out = Vec::new();
    be16(&mut out, 0);
    be16(&mut out, 1);
    be16(&mut out, 3);
    be16(&mut out, 1);
    out.extend(12u32.to_be_bytes());
    out.extend(sub);
    out
}

/// name: copyright, family, subfamily, full and PostScript names (Windows, Unicode BMP).
fn name_table(n: &Names) -> Vec<u8> {
    let recs: Vec<(u16, &str)> = [
        (0, n.copyright.as_str()),
        (1, &n.family),
        (2, &n.subfamily),
        (4, &n.full),
        (6, &n.postscript),
    ]
    .into_iter()
    .filter(|(_, s)| !s.is_empty())
    .collect();
    let mut strings = Vec::new();
    let mut out = Vec::new();
    be16(&mut out, 0);
    be16(&mut out, recs.len() as u16);
    be16(&mut out, 6 + 12 * recs.len() as u16);
    for (id, s) in &recs {
        let b: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, 0x409, *id, b.len() as u16, strings.len() as u16] {
            be16(&mut out, v);
        }
        strings.extend(b);
    }
    out.extend(strings);
    out
}
