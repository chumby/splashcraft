//! Text as legacy 5.5 publishes it: static text as DefineText over a DefineFont3 holding the
//! glyphs the movie
//! uses from that face, with DefineFontName and, for anti-aliased text, CSMTextSettings.
//!
//! The glyph outlines come from the font files; legacy 5.5 takes them from the system's font
//! services, whose outlines differ slightly, so fonts are not byte-identical to legacy 5.5's.

use std::collections::BTreeSet;

use ide_model::element::TextAttrs;
use ide_render::fonts::{FaceInfo, Faux, FontDb};

use crate::convert::Bits;

/// A font as the published movie has it: a face, and for bitmap text its size.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FontKey {
    pub postscript: String,
    /// Bitmap text: the size in pixels (the font's name gets `_<size>pt_st`).
    pub small: Option<u32>,
    /// Vertical text's font: the name gets `_v`, or `_vr` for rotated characters (`true`).
    pub vertical: Option<bool>,
    /// The styles drawn from a face that lacks them: a font of their own.
    pub faux: Faux,
    /// The device face asked for (`_sans`): the font's name.
    /// None for vertical text.
    pub device: Option<String>,
}

impl FontKey {
    /// The key of a run in `face`; `small` for bitmap text.
    pub fn of(face: &FaceInfo, a: &TextAttrs, small: bool, vertical: Option<bool>) -> Self {
        Self {
            postscript: face.postscript.clone(),
            small: small.then(|| a.size.unwrap_or(12.0).round() as u32),
            vertical,
            faux: face.faux(a.bold == Some(true), a.italic == Some(true)),
            device: a
                .face
                .clone()
                .filter(|f| vertical.is_none() && FontDb::is_device_face(f)),
        }
    }

    /// The font's name in the movie, without bitmap or vertical text's ending.
    fn name(&self, f: &FaceInfo) -> String {
        match &self.device {
            Some(d) => d.clone(),
            None => font_name(f, self.faux, None),
        }
    }
}

/// The font name characters with settings `a` are published under, as ActionScript's
/// `TextFormat.font` gives and takes it. For a font that isn't there it is the document's own name,
/// as in legacy 5.5, though the movie has the substitute's.
pub fn script_font(fonts: Option<&FontDb>, a: &TextAttrs) -> String {
    let name = a.face.as_deref().unwrap_or("Times New Roman");
    let (bold, italic) = (a.bold == Some(true), a.italic == Some(true));
    fonts.and_then(|f| f.find(name, bold, italic)).map_or_else(
        || name.to_owned(),
        |f| FontKey::of(f, a, false, None).name(f),
    )
}

/// A text's runs as they are published: a dynamic or input field without Render text as HTML
/// is all in its first run's style.
pub fn runs(t: &ide_model::element::Text) -> Vec<(String, TextAttrs)> {
    let mut runs: Vec<(String, TextAttrs)> = t
        .text_runs
        .iter()
        .flat_map(|l| l.iter())
        .map(|r| {
            let chars = r.characters.as_ref().map(|c| c.text.clone());
            let attrs = r.text_attrs.as_ref().and_then(|w| w.get()).cloned();
            (chars.unwrap_or_default(), attrs.unwrap_or_default())
        })
        .collect();
    if t.kind != "DOMStaticText" && t.render_as_html != Some(true) && runs.len() > 1 {
        let all: String = runs.iter().map(|r| r.0.as_str()).collect();
        runs.truncate(1);
        runs[0].0 = all;
    }
    runs
}

fn device_run(r: &(String, TextAttrs)) -> bool {
    r.1.face.as_deref().is_some_and(FontDb::is_device_face)
}

/// Whether a text is drawn with device fonts only, so its fonts get no glyphs from it: Use device
/// fonts, or every run in a device face. Vertical text keeps its outlines (not probed).
pub fn device_text(t: &ide_model::element::Text) -> bool {
    let runs = runs(t);
    t.font_rendering_mode.as_deref() == Some("device")
        || (!runs.is_empty()
            && runs.iter().all(device_run)
            && ide_render::text::vertical_of(t).is_none())
}

/// Whether a field draws with its font's glyphs: not with Use device fonts or a device face
/// first, unless its characters are embedded.
pub fn uses_outlines(t: &ide_model::element::Text) -> bool {
    t.include_outlines == Some(true)
        || !(t.font_rendering_mode.as_deref() == Some("device")
            || runs(t).first().is_some_and(device_run))
}

/// Static text legacy 5.5 publishes as a read-only text field: one with a link, with a run in a
/// device face or drawn with device fonts.
pub fn static_as_field(t: &ide_model::element::Text) -> bool {
    t.kind == "DOMStaticText"
        && (t.font_rendering_mode.as_deref() == Some("device")
            || runs(t).iter().any(|r| {
                r.1.url.as_deref().is_some_and(|u| !u.is_empty())
                    || (device_run(r) && ide_render::text::vertical_of(t).is_none())
            }))
}

/// A font's use across the movie.
#[derive(Debug, Clone)]
pub struct FontUse {
    pub face: FaceInfo,
    pub chars: BTreeSet<char>,
    /// Dynamic or input text uses it (the font gets its layout table).
    pub layout: bool,
    pub id: Option<u16>,
    /// Only static text drawn with device fonts uses it: no glyphs, no layout and no
    /// DefineFontName.
    pub device_only: bool,
    /// A font symbol's own (no text uses it): its DefineFontName has the full name, and, when true
    /// (bitmap text, or no characters chosen), the font the family's.
    pub item: Option<bool>,
}

/// The EM square of DefineFont3 glyphs.
const EM: f64 = 20480.0;

/// Whether a face is bold and italic: its flags, else its style or PostScript name (Times
/// in `Times.dfont` doesn't flag Times-BoldItalic as bold).
pub fn bold_italic(f: &FaceInfo) -> (bool, bool) {
    f.bold_italic()
}

/// The name legacy 5.5 gives a face: the Mac full name for a plain face (`Times Roman`), the family
/// for a styled one (`Arial` for Arial Bold Italic), its styles real or faked.
pub fn font_name(f: &FaceInfo, faux: Faux, small: Option<u32>) -> String {
    let (bold, italic) = bold_italic(f);
    let base = if bold || italic || faux != Faux::default() {
        f.legacy_family.clone()
    } else {
        f.mac_full.clone()
    };
    match small {
        Some(px) => format!("{base}_{px}pt_st"),
        None => base,
    }
}

fn tag(code: u16, body: &[u8]) -> Vec<u8> {
    let mut v = ((code << 6) | 0x3f).to_le_bytes().to_vec();
    v.extend_from_slice(&(body.len() as u32).to_le_bytes());
    v.extend_from_slice(body);
    v
}

/// A glyph outline as a font SHAPE (one fill bit, no lines): each contour a move, fill 0 set on the
/// first. As legacy 5.5 writes it (byte for byte): points in whole font units, halves towards the
/// right and the bottom, and each contour walked backwards from its last point.
fn glyph_shape(
    face: &ttf_parser::Face<'_>,
    faux: Faux,
    ch: char,
    em: f64,
) -> (Vec<u8>, Option<[i32; 4]>) {
    type P = (f64, f64);
    /// A contour: where it starts, then its segments (a curve's control point, the end).
    type Contour = (P, Vec<(Option<P>, P)>);
    /// The contours.
    #[derive(Default)]
    struct Out(Vec<Contour>);
    impl Out {
        fn seg(&mut self, c: Option<P>, p: P) {
            if let Some(k) = self.0.last_mut() {
                k.1.push((c, p));
            }
        }
    }
    impl ttf_parser::OutlineBuilder for Out {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.push(((f64::from(x), -f64::from(y)), Vec::new()));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.seg(None, (f64::from(x), -f64::from(y)));
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            let c = (f64::from(x1), -f64::from(y1));
            self.seg(Some(c), (f64::from(x), -f64::from(y)));
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            // Cubic (CFF) outlines: one quadratic through the midpoint of the controls.
            self.quad_to((x1 + x2) / 2.0, (y1 + y2) / 2.0, x, y);
        }
        fn close(&mut self) {}
    }
    let mut o = Out::default();
    if let Some(g) = face.glyph_index(ch) {
        faux.outline(face, g, &mut o);
    }
    let k = em / f64::from(face.units_per_em());
    let whole = |p: P| ((p.0 + 0.5).floor(), (p.1 + 0.5).floor());
    let mid = |a: P, b: P| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let same = |a: P, b: P| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
    let mut b = Bits::default();
    b.put(4, 1);
    b.put(4, 0);
    let mut min: Option<[i32; 4]> = None;
    let mut scaled = |p: P| {
        let p = ((p.0 * k).round() as i32, (p.1 * k).round() as i32);
        let m = min.get_or_insert([p.0, p.0, p.1, p.1]);
        m[0] = m[0].min(p.0);
        m[1] = m[1].max(p.0);
        m[2] = m[2].min(p.1);
        m[3] = m[3].max(p.1);
        p
    };
    // A curve that hardly bends is a line: its control point beside the chord and within 60/20480
    // of the em from it (measured; a few of legacy 5.5's fall the other way).
    let flat = |from: (i32, i32), c: (i32, i32), to: (i32, i32)| {
        let v = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
        let c = (f64::from(c.0 - from.0), f64::from(c.1 - from.1));
        let len = v.0.hypot(v.1);
        let along = c.0 * v.0 + c.1 * v.1;
        (0.0..=len * len).contains(&along)
            && (c.0 * v.1 - c.1 * v.0).abs() <= len * em * (60.5 / EM)
    };
    let mut first = true;
    for (start, mut segs) in o.0 {
        if segs.last().is_some_and(|s| !same(s.1, start)) {
            segs.push((None, start));
        }
        let n = segs.len();
        if n == 0 {
            continue;
        }
        // Each segment's end in whole units. A point TrueType leaves out, between two
        // control points, is halfway between them as rounded.
        let ends: Vec<P> = (0..n)
            .map(|i| match (segs[i].0, segs[(i + 1) % n].0) {
                (Some(a), Some(c)) if same(mid(a, c), segs[i].1) => whole(mid(whole(a), whole(c))),
                _ => whole(segs[i].1),
            })
            .collect();
        let mut pen = scaled(ends[(2 * n - 2) % n]);
        b.put(1, 0);
        // Flags: fill 0 (first contour), move.
        b.put(5, if first { 0b00011 } else { 0b00001 });
        let w = crate::convert::sbits_legacy(pen.0).max(crate::convert::sbits_legacy(pen.1));
        b.put(5, w);
        b.signed(w, pen.0);
        b.signed(w, pen.1);
        if first {
            b.put(1, 1);
            first = false;
        }
        // Backwards: the last segment but one first, the last one closing.
        for i in (0..n - 1).rev().chain([n - 1]) {
            let to = scaled(ends[(i + n - 1) % n]);
            match segs[i]
                .0
                .map(|c| scaled(whole(c)))
                .filter(|&c| !flat(pen, c, to))
            {
                None => crate::convert::straight(&mut b, to.0 - pen.0, to.1 - pen.1),
                Some(c) => {
                    crate::convert::curved(
                        &mut b,
                        [c.0 - pen.0, c.1 - pen.1, to.0 - c.0, to.1 - c.1],
                    );
                }
            }
            pen = to;
        }
    }
    b.put(6, 0);
    (b.out, min)
}

/// DefineFont3 (with DefineFontName after it) for `u` as character `id`; before SWF 8, which has no
/// DefineFont3, DefineFont2 with its 1024-unit square (corpus `reversi_2p`, SWF 7, as legacy 5.5
/// publishes it).
pub fn define_font(id: u16, key: &FontKey, u: &FontUse, version: u8) -> Vec<u8> {
    let (code, em) = if version >= 8 {
        (75, EM)
    } else {
        (48, EM / 20.0)
    };
    let Some(face) = u.face.face() else {
        return Vec::new();
    };
    let k = em / f64::from(face.units_per_em());
    let chars: Vec<char> = u.chars.iter().copied().filter(|c| *c != '\n').collect();
    let mut shapes = Vec::new();
    let mut bounds = Vec::new();
    for &c in &chars {
        let (s, b) = glyph_shape(&face, key.faux, c, em);
        shapes.push(s);
        bounds.push(b);
    }
    let n = chars.len();
    let table: usize = shapes.iter().map(Vec::len).sum();
    let wide = (n + 1) * 2 + table > 0xffff;
    let w = if wide { 4 } else { 2 };
    let mut flags = 0x04u8;
    if u.layout {
        flags |= 0x80;
    }
    if key.small.is_some() {
        flags |= 0x20;
    }
    if wide {
        flags |= 0x08;
    }
    let (bold, italic) = bold_italic(&u.face);
    let (bold, italic) = (bold || key.faux.bold, italic || key.faux.italic);
    if italic {
        flags |= 0x02;
    }
    if bold {
        flags |= 0x01;
    }
    let base = match u.item {
        Some(true) => u.face.legacy_family.clone(),
        _ => key.name(&u.face),
    };
    let full = match u.item {
        Some(_) => u.face.mac_full.clone(),
        None => key.name(&u.face),
    };
    let name = base
        + &key
            .small
            .map_or_else(String::new, |px| format!("_{px}pt_st"))
        + match key.vertical {
            Some(true) => "_vr",
            Some(false) => "_v",
            None => "",
        };
    let mut body = id.to_le_bytes().to_vec();
    body.push(flags);
    body.push(1);
    body.push(name.len() as u8 + 1);
    body.extend_from_slice(name.as_bytes());
    body.push(0);
    body.extend_from_slice(&(n as u16).to_le_bytes());
    // No glyphs: nothing more (text publish batch, `tx_empty`).
    if n == 0 {
        let mut out = tag(code, &body);
        if !u.device_only {
            out.extend(font_name_tag(id, &key.name(&u.face), &face));
        }
        return out;
    }
    let mut off = (n + 1) * w;
    let mut offsets = Vec::new();
    for s in &shapes {
        offsets.push(off);
        off += s.len();
    }
    offsets.push(off);
    for o in offsets {
        if wide {
            body.extend_from_slice(&(o as u32).to_le_bytes());
        } else {
            body.extend_from_slice(&(o as u16).to_le_bytes());
        }
    }
    for s in shapes {
        body.extend(s);
    }
    for &c in &chars {
        body.extend_from_slice(&(c as u32 as u16).to_le_bytes());
    }
    if u.layout {
        let (asc, desc) =
            ide_render::text::ascent_descent(&face, ide_render::text::Platform::Windows);
        let lead = f64::from(face.line_gap());
        for v in [asc, desc, lead] {
            body.extend_from_slice(&((v * k).round() as i16).to_le_bytes());
        }
        for &c in &chars {
            let a = face
                .glyph_index(c)
                .and_then(|g| face.glyph_hor_advance(g))
                .unwrap_or(0);
            body.extend_from_slice(&((f64::from(a) * k).round() as i16).to_le_bytes());
        }
        for b in &bounds {
            let [x0, x1, y0, y1] = b.unwrap_or([0, 0, 0, 0]);
            body.extend(crate::convert::rect_record(x0, x1, y0, y1));
        }
        // No kerning pairs.
        body.extend_from_slice(&0u16.to_le_bytes());
    }
    let mut out = tag(code, &body);
    out.extend(font_name_tag(id, &full, &face));
    out
}

/// The characters of a font symbol none were chosen for: those up to U+00FF the face has.
pub fn all_characters(f: &FaceInfo) -> Vec<char> {
    let Some(face) = f.face() else {
        return Vec::new();
    };
    ('\0'..='\u{ff}')
        .filter(|&c| face.glyph_index(c).is_some())
        .collect()
}

/// DefineFont4 for `chars` of `face` as character `id`: without characters, the name alone.
pub fn define_font4(id: u16, face: &FaceInfo, chars: &[char]) -> Result<Vec<u8>, String> {
    let (bold, italic) = bold_italic(face);
    let mut b = id.to_le_bytes().to_vec();
    b.push(u8::from(bold) | if italic { 2 } else { 0 } | if chars.is_empty() { 0 } else { 4 });
    b.extend(face.legacy_family.as_bytes());
    b.push(0);
    if !chars.is_empty() {
        if face.index != 0 {
            return Err("it is in a font collection".into());
        }
        let codes: Vec<u32> = chars.iter().map(|&c| c.into()).collect();
        let data = face.data().ok_or("it can't be read")?;
        b.extend(ide_cff::subset(data, &codes)?.0);
    }
    Ok(tag(91, &b))
}

/// A character of a Mac Roman name: ASCII and the signs copyright notices have.
fn mac_char(b: u8) -> char {
    match b {
        0..=0x7f => b as char,
        0xa8 => '®',
        0xa9 => '©',
        0xaa => '™',
        0xca => '\u{a0}',
        0xd0 => '–',
        _ => '?',
    }
}

/// DefineFontName: the font's name and copyright notice.
fn font_name_tag(id: u16, name: &str, face: &ttf_parser::Face<'_>) -> Vec<u8> {
    let copyright = face
        .names()
        .into_iter()
        .filter(|r| r.name_id == ttf_parser::name_id::COPYRIGHT_NOTICE)
        .collect::<Vec<_>>();
    // A Unicode record, else the Mac's English one (Helvetica has no other).
    let copyright = copyright
        .iter()
        .find_map(|r| r.to_string())
        .or_else(|| {
            let mac = copyright.iter().find(|r| {
                r.platform_id == ttf_parser::PlatformId::Macintosh && r.language_id == 0
            })?;
            Some(mac.name.iter().map(|&b| mac_char(b)).collect())
        })
        .unwrap_or_default();
    let mut fname = id.to_le_bytes().to_vec();
    fname.extend_from_slice(name.as_bytes());
    fname.push(0);
    fname.extend_from_slice(copyright.as_bytes());
    fname.push(0);
    tag(88, &fname)
}

/// One glyph placed by a DefineText: its font's glyph index, advance, position.
#[derive(Debug, Clone, Copy)]
pub struct Placed {
    pub font: u16,
    pub index: u32,
    pub x: i32,
    pub y: i32,
    pub advance: i32,
    pub size: i32,
    pub color: [u8; 4],
    /// The glyph's ink box (twips, element space), if it has ink.
    pub ink: Option<[i32; 4]>,
    /// In vertical text: its place in its column.
    pub vertical: Option<ide_render::text::Vertical>,
}

/// The glyphs' ink box `[x0, x1, y0, y1]` (twips).
pub fn ink_bounds(glyphs: &[Placed]) -> Option<[i32; 4]> {
    let mut b: Option<[i32; 4]> = None;
    for g in glyphs {
        if let Some(i) = g.ink {
            let m = b.get_or_insert(i);
            m[0] = m[0].min(i[0]);
            m[1] = m[1].max(i[1]);
            m[2] = m[2].min(i[2]);
            m[3] = m[3].max(i[3]);
        }
    }
    b
}

/// The glyph-index and advance bit counts records need for `glyphs`.
pub fn record_bits(glyphs: &[Placed]) -> (u32, u32) {
    let gbits = glyphs
        .iter()
        .map(|g| 32 - g.index.leading_zeros())
        .max()
        .unwrap_or(0);
    let abits = glyphs
        .iter()
        .map(|g| crate::convert::sbits_legacy(g.advance))
        .max()
        .unwrap_or(0);
    (gbits, abits)
}

/// DefineText (DefineText2 with translucent colours) as character `id`: the text drawn from
/// x = `origin` (twips), glyph records per line and style.
pub fn define_text(id: u16, origin: i32, glyphs: &[Placed]) -> Vec<u8> {
    let bounds = ink_bounds(glyphs).unwrap_or([origin, origin, 0, 0]);
    define_text_with(
        id,
        &swf::Matrix::translate(swf::Twips::new(origin), swf::Twips::ZERO),
        (origin, 0),
        record_bits(glyphs),
        bounds,
        glyphs,
    )
}

/// [`define_text`] with its matrix, the point records are measured from (`origin`, twips),
/// the records' bit counts and the bounds given.
pub fn define_text_with(
    id: u16,
    matrix: &swf::Matrix,
    origin: (i32, i32),
    (gbits, abits): (u32, u32),
    [x0, x1, y0, y1]: [i32; 4],
    glyphs: &[Placed],
) -> Vec<u8> {
    let alpha = glyphs.iter().any(|g| g.color[3] != 255);
    let mut body = id.to_le_bytes().to_vec();
    body.extend(crate::convert::rect_record(x0, x1, y0, y1));
    body.extend(crate::convert::matrix_record(matrix));
    body.push(gbits as u8);
    body.push(abits as u8);
    let (mut px, mut py) = (0, 0);
    let mut style: Option<(u16, [u8; 4], i32)> = None;
    let mut k = 0;
    while k < glyphs.len() {
        // A record: glyphs on one line, in one style, each where the one before ends.
        let g0 = &glyphs[k];
        let mut e = k + 1;
        while e < glyphs.len() {
            let (p, g) = (&glyphs[e - 1], &glyphs[e]);
            if g.y != p.y
                || g.font != p.font
                || g.color != p.color
                || g.size != p.size
                || g.x != p.x + p.advance
            {
                break;
            }
            e += 1;
        }
        let x = g0.x - origin.0;
        let y = g0.y - origin.1;
        let st = (g0.font, g0.color, g0.size);
        let new_style = style != Some(st);
        let mut flags = 0x80u8;
        if new_style {
            if style.map(|s| (s.0, s.2)) != Some((st.0, st.2)) {
                flags |= 0x08;
            }
            if style.map(|s| s.1) != Some(st.1) {
                flags |= 0x04;
            }
        }
        if x != px {
            flags |= 0x01;
        }
        if y != py {
            flags |= 0x02;
        }
        body.push(flags);
        if flags & 0x08 != 0 {
            body.extend_from_slice(&st.0.to_le_bytes());
        }
        if flags & 0x04 != 0 {
            body.extend_from_slice(&st.1[..if alpha { 4 } else { 3 }]);
        }
        if flags & 0x01 != 0 {
            body.extend_from_slice(&(x as i16).to_le_bytes());
        }
        if flags & 0x02 != 0 {
            body.extend_from_slice(&(y as i16).to_le_bytes());
        }
        if flags & 0x08 != 0 {
            body.extend_from_slice(&(st.2 as u16).to_le_bytes());
        }
        body.push((e - k) as u8);
        let mut bits = Bits::default();
        for g in &glyphs[k..e] {
            bits.put(gbits, g.index);
            bits.signed(abits, g.advance);
        }
        body.extend(bits.out);
        style = Some(st);
        px = glyphs[e - 1].x - origin.0 + glyphs[e - 1].advance;
        py = y;
        k = e;
    }
    body.push(0);
    tag(if alpha { 33 } else { 11 }, &body)
}

/// The sprite legacy 5.5 publishes vertical text as: no frames and no ShowFrame, placing its font
/// at depth 0 and its upright and rotated DefineTexts at depths 1 and 2.
pub fn vertical_sprite(id: u16, font: u16, upright: u16, rotated: u16) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    body.extend_from_slice(&0u16.to_le_bytes());
    for (depth, ch) in [(0u16, font), (1, upright), (2, rotated)] {
        // PlaceObject2: character and an empty matrix.
        let mut p = vec![0x06];
        p.extend_from_slice(&depth.to_le_bytes());
        p.extend_from_slice(&ch.to_le_bytes());
        p.push(0);
        body.extend_from_slice(&((26u16 << 6) | p.len() as u16).to_le_bytes());
        body.extend(p);
    }
    body.extend_from_slice(&[0, 0]);
    tag(39, &body)
}

/// CSMTextSettings for text `id`, anti-aliased for readability: grid fit to whole pixels for a
/// left-aligned text field (`pixel`), else to subpixels (as legacy 5.5; static text is always
/// subpixel).
pub fn csm_fit(id: u16, pixel: bool, aa: (f32, f32)) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    body.push(if pixel { 0x48 } else { 0x50 });
    // Custom anti-alias's thickness and sharpness as they are (12.5 and 33.3 published as those
    // floats), else zeros.
    body.extend_from_slice(&aa.0.to_le_bytes());
    body.extend_from_slice(&aa.1.to_le_bytes());
    body.push(0);
    let mut v = ((74u16 << 6) | body.len() as u16).to_le_bytes().to_vec();
    v.extend(body);
    v
}

/// [`csm_fit`] to subpixels (static text).
pub fn csm(id: u16, aa: (f32, f32)) -> Vec<u8> {
    csm_fit(id, false, aa)
}

/// A field's CSMTextSettings thickness and sharpness: its Custom anti-alias numbers, zeros
/// in any other mode (they're kept in the field then, not published).
pub fn custom_aa(t: &ide_model::Text) -> (f32, f32) {
    if t.font_rendering_mode.as_deref() == Some("customThicknessSharpness") {
        (
            t.anti_alias_thickness.unwrap_or(0.0) as f32,
            t.anti_alias_sharpness.unwrap_or(0.0) as f32,
        )
    } else {
        (0.0, 0.0)
    }
}

/// A dynamic or input text field as DefineEditText.
pub struct EditField {
    pub bounds: [i32; 4],
    pub word_wrap: bool,
    pub multiline: bool,
    pub password: bool,
    pub read_only: bool,
    pub no_select: bool,
    pub border: bool,
    pub max_length: Option<u16>,
    pub font: u16,
    pub height: u16,
    pub color: [u8; 4],
    /// Alignment (0 left, 1 right, 2 center, 3 justify), left and right margins, indent,
    /// leading, in twips.
    pub layout: (u8, u16, u16, u16, i16),
    pub variable: String,
    pub html: String,
    /// `html` is HTML (else plain text: before SWF 8 without Render as HTML).
    pub is_html: bool,
    /// Static text published as a field (a link or device fonts).
    pub was_static: bool,
    /// Drawn with the embedded outlines (not with device fonts).
    pub outlines: bool,
}

/// DefineEditText as character `id`, as legacy 5.5 writes it: the text as HTML (from SWF 8, or with
/// Render as HTML), the font's outlines used (probe: text publish batch, `m5-text3`).
pub fn define_edit_text(id: u16, f: &EditField) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    let [x0, x1, y0, y1] = f.bounds;
    body.extend(crate::convert::rect_record(x0, x1, y0, y1));
    let mut a = 0x80 | 0x04 | 0x01; // HasText, HasTextColor, HasFont
    if f.word_wrap {
        a |= 0x40;
    }
    if f.multiline {
        a |= 0x20;
    }
    if f.password {
        a |= 0x10;
    }
    if f.read_only {
        a |= 0x08;
    }
    if f.max_length.is_some() {
        a |= 0x02;
    }
    let mut b = 0x20; // HasLayout
    if f.is_html {
        b |= 0x02;
    }
    if f.outlines {
        b |= 0x01; // UseOutlines
    }
    if f.was_static {
        b |= 0x04;
    }
    if f.no_select {
        b |= 0x10;
    }
    if f.border {
        b |= 0x08;
    }
    body.push(a);
    body.push(b);
    body.extend_from_slice(&f.font.to_le_bytes());
    body.extend_from_slice(&f.height.to_le_bytes());
    body.extend_from_slice(&f.color);
    if let Some(m) = f.max_length {
        body.extend_from_slice(&m.to_le_bytes());
    }
    let (al, l, r, i, lead) = f.layout;
    body.push(al);
    body.extend_from_slice(&l.to_le_bytes());
    body.extend_from_slice(&r.to_le_bytes());
    body.extend_from_slice(&i.to_le_bytes());
    body.extend_from_slice(&lead.to_le_bytes());
    body.extend_from_slice(f.variable.as_bytes());
    body.push(0);
    body.extend_from_slice(f.html.as_bytes());
    body.push(0);
    let mut v = ((37u16 << 6) | 0x3f).to_le_bytes().to_vec();
    v.extend_from_slice(&(body.len() as u32).to_le_bytes());
    v.extend(body);
    v
}

/// A text field's contents as the HTML legacy 5.5 gives its SWF and its page's `$MT`. Each
/// paragraph is a `<p>` whose first run opens a full `<font>`; a run in another style opens a
/// `<font>` inside it with only what differs, and one in the style of an enclosing `<font>` goes
/// back to that. Without Render text as HTML the field is all in its first run's style (a static
/// text with a link is always HTML). A space after a space is `&nbsp;`, a size is cut to whole
/// points and a link's address isn't escaped. A plain face has its full name in the SWF (`Times
/// Roman`), its family's in the `page` (`Times`).
pub fn field_html(fonts: Option<&FontDb>, t: &ide_model::element::Text, page: bool) -> String {
    let runs = runs(t);
    let bitmap = t.font_rendering_mode.as_deref() == Some("bitmap");
    // The run's `<font>` attributes: (name, value, whether two runs share it), and its bold
    // and italic.
    let style = |a: &TextAttrs| {
        let name = a.face.as_deref().unwrap_or("Times New Roman");
        let (want_bold, want_italic) = (a.bold == Some(true), a.italic == Some(true));
        let face = fonts.and_then(|f| {
            f.find(name, want_bold, want_italic)
                .or_else(|| f.substitute(name, want_bold, want_italic))
        });
        let size = a.size.unwrap_or(12.0);
        let (shown, bold, italic) = match face {
            Some(f) => {
                let faux = f.faux(want_bold, want_italic);
                let (b, i) = bold_italic(f);
                let key = FontKey::of(f, a, bitmap, None);
                let small = key
                    .small
                    .map_or_else(String::new, |px| format!("_{px}pt_st"));
                let name = if page && key.device.is_none() {
                    f.legacy_family.clone()
                } else {
                    key.name(f)
                };
                (name + &small, b || faux.bold, i || faux.italic)
            }
            None => (name.to_owned(), want_bold, want_italic),
        };
        let color = a.fill_color.as_deref().unwrap_or("#000000");
        let color = color.to_ascii_lowercase();
        let alpha = a.alpha.unwrap_or(1.0).to_string();
        let spacing = format!("{:.6}", a.letter_spacing.unwrap_or(0.0));
        let kerning = u8::from(a.auto_kern != Some(false)).to_string();
        // What is compared is the document's value (two faces of a family differ, and so do
        // two opacities of a colour).
        let attrs = [
            ("face", escape(&shown), name.to_owned()),
            ("size", format!("{}", size.trunc()), size.to_string()),
            ("color", color.clone(), format!("{color} {alpha}")),
            ("letterSpacing", spacing.clone(), spacing),
            ("kerning", kerning.clone(), kerning),
        ];
        (attrs, bold, italic)
    };
    let mut html = String::new();
    // The enclosing `<font>`s of the paragraph: the run that opened each, its attributes.
    type OpenFont<'s> = (TextAttrs, [(&'s str, String, String); 5]);
    let mut open: Vec<OpenFont<'_>> = Vec::new();
    let mut started = false;
    let mut after_space = false;
    let begin = |html: &mut String, a: &TextAttrs| {
        let align = a.alignment.as_deref().unwrap_or("left");
        html.push_str(&format!("<p align=\"{align}\">"));
    };
    let same = |a: &TextAttrs, b: &TextAttrs| {
        style(a).0 == style(b).0
            && (a.bold == Some(true), a.italic == Some(true))
                == (b.bold == Some(true), b.italic == Some(true))
            && a.url.as_deref().unwrap_or("") == b.url.as_deref().unwrap_or("")
            && a.target.as_deref().unwrap_or("") == b.target.as_deref().unwrap_or("")
            && (a.rotation == Some(true)) == (b.rotation == Some(true))
            && a.character_position == b.character_position
    };
    for (chars, a) in &runs {
        for (k, piece) in chars.split(['\r', '\n']).enumerate() {
            if k > 0 {
                if !started {
                    begin(&mut html, a);
                }
                html.push_str(&"</font>".repeat(open.len()));
                html.push_str("</p>");
                open.clear();
                started = false;
            }
            if piece.is_empty() {
                continue;
            }
            if !started {
                begin(&mut html, a);
                started = true;
            }
            let (attrs, bold, italic) = style(a);
            if let Some(level) = open.iter().rposition(|(o, _)| same(o, a)) {
                html.push_str(&"</font>".repeat(open.len() - level - 1));
                open.truncate(level + 1);
            } else {
                let differs: String = attrs
                    .iter()
                    .enumerate()
                    .filter(|(i, v)| open.last().is_none_or(|(_, o)| o[*i].2 != v.2))
                    .map(|(_, (n, v, _))| format!(" {n}=\"{v}\""))
                    .collect();
                if !differs.is_empty() {
                    html.push_str(&format!("<font{differs}>"));
                    open.push((a.clone(), attrs));
                }
            }
            // A link, as legacy 5.5 writes it (spaces around the target's `=`).
            let url = a.url.as_deref().filter(|u| !u.is_empty());
            if let Some(u) = url {
                html.push_str(&format!("<a href=\"{u}\""));
                if let Some(w) = a.target.as_deref().filter(|w| !w.is_empty()) {
                    html.push_str(&format!(" target = \"{}\"", escape(w)));
                }
                html.push('>');
            }
            html.push_str(if bold { "<b>" } else { "" });
            html.push_str(if italic { "<i>" } else { "" });
            for c in piece.chars() {
                match c {
                    ' ' if after_space => html.push_str("&nbsp;"),
                    '\'' => html.push_str("&apos;"),
                    c => html.push_str(&escape(c.encode_utf8(&mut [0; 4]))),
                }
                after_space = c == ' ';
            }
            html.push_str(if italic { "</i>" } else { "" });
            html.push_str(if bold { "</b>" } else { "" });
            html.push_str(if url.is_some() { "</a>" } else { "" });
        }
    }
    if !started {
        begin(
            &mut html,
            &runs.last().map(|r| r.1.clone()).unwrap_or_default(),
        );
    }
    html.push_str(&"</font>".repeat(open.len()));
    html.push_str("</p>");
    html
}

/// Characters for HTML text.
pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}
