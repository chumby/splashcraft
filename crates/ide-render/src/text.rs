//! Classic text (`DOMStaticText`, and the initial contents of dynamic and input text) laid out as
//! legacy 5.5 does it, then drawn as glyph-outline shapes.
//!
//! Layout rules, measured against the `DefineText` records legacy 5.5 publishes (see
//! `splashcraft-cli text-check`):
//!
//! - The element's matrix places the glyph origin; the text box's 2 px gutter is outside it.
//!   Lines start at `left` (plus margins and the first line's indent).
//! - Advances are the font's advance scaled to the size, plus `letterSpacing`, rounded to
//!   whole twips; with `autoKern` the font's kerning pairs are added before rounding.
//! - The first baseline is the line's largest ascent rounded to whole pixels; each later line
//!   adds the previous line's descent, `lineSpacing` and its own ascent.
//! - Fixed-width text (not `autoExpand`) wraps at spaces to `width` less the margins.
//!   Alignment is within that width.
//!
//! Vertical static text (`orientation`) lays each line out as a column going down, the first column
//! rightmost (`vertical right to left`) or leftmost (`vertical left to right`):
//!
//! - Upright characters each take one em (plus `letterSpacing`) down the column, centred
//!   across it (the origin `round(centre - advance / 2)`); the first baseline is the
//!   column's largest ascent, rounded, below `top`.
//! - With `rotation`, a column is a horizontal line turned 90° clockwise: characters advance
//!   down by their widths, the baseline `ascent` (rounded) in from the column's outer edge.
//! - Columns are as wide as their largest size, `lineSpacing` apart, inside `left` ..
//!   `left + width`. Fixed-size text (not `autoExpand`) wraps at `height`, a space at a
//!   column's end allowed to hang over; alignment is along the column, within `height`.

use crate::rec::{
    DefineShape, FillStyle, LineStyle, Rect, Rgba, ShapeFlags, ShapeRecord, ShapeStyles,
    StyleChange, Twips,
};
use ide_model::Text;
use ide_model::element::TextAttrs;

use crate::fonts::{FaceInfo, Faux, FontDb};
use crate::shape::color;

/// Glyph outlines are built at this many units per twip, and the drawing matrix scales them
/// back, so zoomed-in text stays smooth.
pub const SUBTWIPS: i32 = 16;

/// One laid-out glyph.
#[derive(Debug, Clone)]
pub struct Glyph {
    pub ch: char,
    /// Origin of the glyph, in twips from the element's origin.
    pub x: i32,
    /// Baseline, in twips.
    pub y: i32,
    pub advance: i32,
    /// Size in twips (em height).
    pub size: i32,
    pub color: Rgba,
    /// Its face, an index into [`Layout::faces`].
    pub face: Option<usize>,
    /// In vertical text: where it is in its column.
    pub vertical: Option<Vertical>,
}

/// A glyph's place in vertical text. Its [`Glyph::x`] and [`Glyph::y`] are the outline's
/// origin: an upright glyph's left end of its baseline; a rotated glyph's start of its
/// baseline, which runs down (the glyph turned 90° clockwise).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertical {
    /// Drawn turned 90° clockwise (`rotation`).
    pub rotated: bool,
    /// Its cell down the column: start and step (twips, element space; step includes the
    /// letter spacing).
    pub along: i32,
    pub step: i32,
    /// Its column (line) index, and the column's left and right edges (twips).
    pub column: usize,
    pub across: (i32, i32),
    /// An upright glyph's advance as legacy 5.5 publishes it: to where the next character of the
    /// text would stand in this column (wrapped or not), the column's centre before a paragraph
    /// break or at the end.
    pub chain: i32,
}

/// Whether a text element is vertical (`orientation` other than horizontal), and whether
/// its columns go right to left.
pub fn vertical_of(text: &Text) -> Option<bool> {
    match text.orientation.as_deref() {
        Some("vertical right to left") => Some(true),
        Some("vertical left to right") => Some(false),
        _ => None,
    }
}

/// A text element laid out: its glyphs, and the faces they use.
#[derive(Debug, Default)]
pub struct Layout<'f> {
    pub glyphs: Vec<Glyph>,
    pub faces: Vec<&'f FaceInfo>,
    /// The styles each of `faces` fakes.
    pub faux: Vec<Faux>,
    /// Face names that were not found (drawn with the fallback face).
    pub missing: Vec<String>,
    /// Each line: baseline, ascent, descent and line spacing after it, in pixels.
    pub lines: Vec<LineMetrics>,
}

/// One laid-out line's vertical metrics (pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMetrics {
    pub baseline: f64,
    pub ascent: f64,
    pub descent: f64,
    pub spacing: f64,
}

struct Style<'f> {
    face: Option<&'f FaceInfo>,
    face_index: Option<usize>,
    size_px: f64,
    color: Rgba,
    letter_spacing: f64,
    line_spacing: f64,
    auto_kern: bool,
    /// Vertical text: characters turned 90° clockwise.
    rotation: bool,
    alignment: String,
    /// Superscript (1) or subscript (-1).
    position: i8,
    indent: f64,
    left_margin: f64,
    right_margin: f64,
}

/// Whose font metrics to lay text out with: legacy 5.5 on Windows and on the Mac read a font's
/// vertical metrics differently. Which one a published SWF used depends on the machine (and font
/// version) that published it, which the FLA does not record: `DOMDocument platform` does not
/// predict it (`splashcraft-cli text-check`). Windows metrics match more of the corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Platform {
    /// OS/2 `usWinAscent`/`usWinDescent`.
    #[default]
    Windows,
    /// `hhea` ascender plus line gap, and descender.
    Mac,
}

/// Ascent and descent in font units, as legacy 5.5 on `platform` reads them.
pub fn ascent_descent(face: &ttf_parser::Face<'_>, platform: Platform) -> (f64, f64) {
    let hhea = || {
        (
            f64::from(face.ascender()) + f64::from(face.line_gap()),
            f64::from(face.descender()).abs(),
        )
    };
    match platform {
        Platform::Mac => hhea(),
        Platform::Windows => face
            .tables()
            .os2
            .map(|o| {
                (
                    f64::from(o.windows_ascender()),
                    f64::from(o.windows_descender()),
                )
            })
            .filter(|&(a, d)| a > 0.0 || d != 0.0)
            .map(|(a, d)| (a, d.abs()))
            .unwrap_or_else(hhea),
    }
}

fn kern(face: &ttf_parser::Face<'_>, a: ttf_parser::GlyphId, b: ttf_parser::GlyphId) -> i16 {
    face.tables()
        .kern
        .iter()
        .flat_map(|k| k.subtables)
        .filter(|s| s.horizontal && !s.has_cross_stream)
        .find_map(|s| s.glyphs_kerning(a, b))
        .unwrap_or(0)
}

/// Lays out a text element.
pub fn layout<'f>(text: &Text, fonts: &'f FontDb, platform: Platform) -> Layout<'f> {
    layout_with(text, fonts, platform, true)
}

/// [`layout`], with lines starting on whole pixels (as drawn) or where they fall (`snap` false: as
/// legacy 5.5 publishes static text).
pub fn layout_with<'f>(
    text: &Text,
    fonts: &'f FontDb,
    platform: Platform,
    snap: bool,
) -> Layout<'f> {
    layout_mode(text, fonts, platform, snap, !snap)
}

/// [`layout`] with lines aligned where they fall, not on whole pixels (Break Apart puts each
/// character's text there).
pub fn layout_exact<'f>(text: &Text, fonts: &'f FontDb, platform: Platform) -> Layout<'f> {
    layout_mode(text, fonts, platform, false, false)
}

/// The layouts: lines starting on whole pixels (`snap`), and auto-sized text starting at its
/// left edge whatever its alignment (`fit`, as published).
fn layout_mode<'f>(
    text: &Text,
    fonts: &'f FontDb,
    platform: Platform,
    snap: bool,
    fit: bool,
) -> Layout<'f> {
    let mut out = Layout::default();
    // Characters with their style, paragraph breaks as '\n'.
    let mut chars: Vec<(char, usize)> = Vec::new();
    let mut styles: Vec<Style<'f>> = Vec::new();
    for run in text.text_runs.iter().flat_map(|l| l.iter()) {
        let a = run
            .text_attrs
            .as_ref()
            .and_then(|w| w.get())
            .cloned()
            .unwrap_or_default();
        let st = style(&a, fonts, &mut out);
        styles.push(st);
        let s = run.characters.as_ref().map_or("", |c| c.text.as_str());
        for ch in s.chars() {
            let ch = if ch == '\r' { '\n' } else { ch };
            chars.push((ch, styles.len() - 1));
        }
    }
    if chars.is_empty() {
        return out;
    }
    if let Some(rtl) = vertical_of(text) {
        layout_vertical(text, &chars, &styles, platform, rtl, &mut out);
        return out;
    }
    let left = text.left.unwrap_or(0.0);
    let width = text.width.unwrap_or(0.0);
    let wrap = !text.auto_expand.unwrap_or(false)
        && text.line_type.as_deref() != Some("single line")
        && width > 0.0;

    // Advances in twips (fractional until placed), per character.
    let advances: Vec<f64> = chars
        .iter()
        .enumerate()
        .map(|(i, &(ch, si))| {
            let st = &styles[si];
            let Some(face) = st.face.and_then(FaceInfo::face) else {
                return 0.0;
            };
            if ch == '\n' {
                return 0.0;
            }
            let upem = f64::from(face.units_per_em());
            let scale = st.advance_px() * 20.0 / upem;
            let g = face.glyph_index(ch).unwrap_or_default();
            let mut adv = f64::from(face.glyph_hor_advance(g).unwrap_or(0));
            if st.auto_kern
                && let Some(&(next, nsi)) = chars.get(i + 1)
                && nsi == si
                && let Some(ng) = face.glyph_index(next)
            {
                adv += f64::from(kern(&face, g, ng));
            }
            (adv * scale + st.letter_spacing * 20.0).round()
        })
        .collect();

    // Break into lines: (start, end) ranges into `chars`, end exclusive of the break.
    let mut lines: Vec<(usize, usize, bool)> = Vec::new(); // (start, end, first of paragraph)
    let mut start = 0;
    let mut para_start = true;
    let mut i = 0;
    while i <= chars.len() {
        if i == chars.len() || chars[i].0 == '\n' {
            lines.push((start, i, para_start));
            start = i + 1;
            para_start = true;
            i += 1;
            continue;
        }
        if wrap {
            let st = &styles[chars[start.min(chars.len() - 1)].1];
            let indent = if para_start { st.indent } else { 0.0 };
            let avail = (width - st.left_margin - st.right_margin - indent) * 20.0;
            let used: f64 = advances[start..=i].iter().sum();
            if used > avail && i > start {
                // Break after the last space before i, else before i.
                let brk = (start..i).rev().find(|&k| chars[k].0 == ' ');
                let end = brk.map_or(i, |k| k + 1);
                lines.push((start, end, para_start));
                start = end;
                para_start = false;
                i = end;
                continue;
            }
        }
        i += 1;
    }

    let mut baseline = 0.0f64;
    let mut prev_descent: Option<(f64, f64)> = None; // (descent, line spacing) of the last line
    for (start, end, first) in lines {
        let range = &chars[start..end];
        let si = range.first().map_or_else(
            || chars.get(start.saturating_sub(1)).map_or(0, |c| c.1),
            |c| c.1,
        );
        // Line metrics: the largest ascent and descent of the styles on the line.
        let (mut asc, mut desc) = (0.0f64, 0.0f64);
        let line_styles: Vec<usize> = if range.is_empty() {
            vec![si]
        } else {
            range.iter().map(|c| c.1).collect()
        };
        for &s in &line_styles {
            let st = &styles[s];
            if let Some(face) = st.face.and_then(FaceInfo::face) {
                let (a, d) = ascent_descent(&face, platform);
                let k = st.glyph_twips() / 20.0 / f64::from(face.units_per_em());
                asc = asc.max(a * k);
                desc = desc.max(d * k);
            }
        }
        baseline = match prev_descent {
            None => asc.round(),
            Some((d, spacing)) => baseline + (d + asc).round() + spacing,
        };
        prev_descent = Some((desc, styles[si].line_spacing));
        out.lines.push(LineMetrics {
            baseline,
            ascent: asc,
            descent: desc,
            spacing: styles[si].line_spacing,
        });

        // Trailing spaces do not count for alignment.
        let mut vis_end = end;
        while vis_end > start && chars[vis_end - 1].0 == ' ' {
            vis_end -= 1;
        }
        let line_w: f64 = advances[start..vis_end].iter().sum();
        let st = &styles[si];
        let indent = if first { st.indent } else { 0.0 };
        let x0 = (left + st.left_margin + indent) * 20.0;
        let avail = (width - st.left_margin - st.right_margin - indent) * 20.0;
        // Published, text that sizes itself to its contents starts where it is (its box is the
        // line, whatever widths legacy 5.5 measured it with).
        let fits = fit && text.auto_expand == Some(true);
        let x = x0
            + match st.alignment.as_str() {
                _ if fits => 0.0,
                "center" => (avail - line_w) / 2.0,
                "right" => avail - line_w,
                _ => 0.0,
            };
        // Justified, a line that wrapped spreads its spaces to fill the width: each the same whole
        // number of twips wider, its trailing space reaching 2 px past the width (the paragraph's
        // last line stays as it is).
        let wrapped = end < chars.len() && chars[end].0 != '\n';
        let spaces = (start..vis_end).filter(|&k| chars[k].0 == ' ').count();
        let extra = if st.alignment == "justify" && wrapped && spaces > 0 && !fits {
            ((avail - line_w) / spaces as f64).floor().max(0.0)
        } else {
            0.0
        };
        // Lines start on whole pixels.
        let mut x = if snap { (x / 20.0).round() * 20.0 } else { x };
        let x_start = x;
        for k in start..end {
            let (ch, s) = chars[k];
            let st = &styles[s];
            let mut advance = advances[k];
            if extra > 0.0 {
                if k < vis_end && ch == ' ' {
                    advance += extra;
                } else if k + 1 == end && k >= vis_end {
                    advance = avail + 40.0 - (x - x_start);
                }
            }
            out.glyphs.push(Glyph {
                ch,
                x: x as i32,
                y: (baseline * 20.0).round() as i32 - st.rise(),
                advance: advance as i32,
                size: st.glyph_twips().round() as i32,
                color: st.color,
                face: st.face_index,
                vertical: None,
            });
            x += advance;
        }
    }
    out
}

/// Vertical text's layout (see the module notes): columns of `chars`.
fn layout_vertical<'f>(
    text: &Text,
    chars: &[(char, usize)],
    styles: &[Style<'f>],
    platform: Platform,
    rtl: bool,
    out: &mut Layout<'f>,
) {
    let left = text.left.unwrap_or(0.0) * 20.0;
    let top = text.top.unwrap_or(0.0) * 20.0;
    let width = text.width.unwrap_or(0.0) * 20.0;
    let height = text.height.unwrap_or(0.0) * 20.0;
    let auto = text.auto_expand == Some(true);
    let wrap = !auto && height > 0.0;
    // Per character: its horizontal advance (no letter spacing) and its step down.
    let hadv: Vec<f64> = chars
        .iter()
        .map(|&(ch, si)| {
            let st = &styles[si];
            match st.face.and_then(FaceInfo::face) {
                Some(face) if ch != '\n' => {
                    let g = face.glyph_index(ch).unwrap_or_default();
                    let k = st.size_px * 20.0 / f64::from(face.units_per_em());
                    (f64::from(face.glyph_hor_advance(g).unwrap_or(0)) * k).round()
                }
                _ => 0.0,
            }
        })
        .collect();
    let steps: Vec<f64> = chars
        .iter()
        .enumerate()
        .map(|(i, &(ch, si))| {
            let st = &styles[si];
            if ch == '\n' {
                return 0.0;
            }
            if st.rotation {
                // A turned line: the horizontal advance, kerning and spacing, rounded as
                // horizontal text's are.
                let Some(face) = st.face.and_then(FaceInfo::face) else {
                    return 0.0;
                };
                let k = st.size_px * 20.0 / f64::from(face.units_per_em());
                let g = face.glyph_index(ch).unwrap_or_default();
                let mut adv = f64::from(face.glyph_hor_advance(g).unwrap_or(0));
                if st.auto_kern
                    && let Some(&(next, nsi)) = chars.get(i + 1)
                    && nsi == si
                    && let Some(ng) = face.glyph_index(next)
                {
                    adv += f64::from(kern(&face, g, ng));
                }
                (adv * k + st.letter_spacing * 20.0).round()
            } else {
                (st.size_px * 20.0 + st.letter_spacing * 20.0).round()
            }
        })
        .collect();
    // Columns: (start, end) into `chars`, end exclusive of the break.
    let mut cols: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i <= chars.len() {
        if i == chars.len() || chars[i].0 == '\n' {
            cols.push((start, i));
            start = i + 1;
            i += 1;
            continue;
        }
        // A space may hang past the column's end.
        if wrap && chars[i].0 != ' ' {
            let used: f64 = steps[start..=i].iter().sum();
            if used > height && i > start {
                let brk = (start..i).rev().find(|&k| chars[k].0 == ' ');
                let end = brk.map_or(i, |k| k + 1);
                cols.push((start, end));
                start = end;
                i = end;
                continue;
            }
        }
        i += 1;
    }
    // Each column's style (its first character's, else the one before), size, ascent and
    // descent.
    let col_style = |s: usize, e: usize| -> Vec<usize> {
        if s == e {
            vec![chars.get(s.saturating_sub(1)).map_or(0, |c| c.1)]
        } else {
            chars[s..e].iter().map(|c| c.1).collect()
        }
    };
    let metrics: Vec<(f64, f64, f64, f64)> = cols
        .iter()
        .map(|&(s, e)| {
            let (mut size, mut asc, mut desc) = (0.0f64, 0.0f64, 0.0f64);
            for si in col_style(s, e) {
                let st = &styles[si];
                size = size.max(st.size_px);
                if let Some(face) = st.face.and_then(FaceInfo::face) {
                    let (a, d) = ascent_descent(&face, platform);
                    let k = st.size_px / f64::from(face.units_per_em());
                    asc = asc.max(a * k);
                    desc = desc.max(d * k);
                }
            }
            let si = col_style(s, e)[0];
            (size, asc, desc, styles[si].line_spacing)
        })
        .collect();
    // The longest column (trailing spaces aside), for alignment in auto-sized text.
    let col_len = |s: usize, e: usize| {
        let mut ve = e;
        while ve > s && chars[ve - 1].0 == ' ' {
            ve -= 1;
        }
        steps[s..ve].iter().sum::<f64>()
    };
    let avail = if auto {
        cols.iter().map(|&(s, e)| col_len(s, e)).fold(0.0, f64::max)
    } else {
        height
    };
    // Across: from the box's right edge (right to left) or left edge.
    let mut edge = if rtl { left + width } else { left };
    for (ci, &(s, e)) in cols.iter().enumerate() {
        let (size, asc, desc, spacing) = metrics[ci];
        let w = size * 20.0;
        let (x0, x1) = if rtl {
            (edge - w, edge)
        } else {
            (edge, edge + w)
        };
        edge = if rtl {
            x0 - spacing * 20.0
        } else {
            x1 + spacing * 20.0
        };
        let centre = (x0 + x1) / 2.0;
        out.lines.push(LineMetrics {
            baseline: centre / 20.0,
            ascent: size / 2.0,
            descent: size / 2.0,
            spacing,
        });
        let st0 = &styles[col_style(s, e)[0]];
        let offset = match st0.alignment.as_str() {
            "center" => (avail - col_len(s, e)) / 2.0,
            "right" => avail - col_len(s, e),
            _ => 0.0,
        }
        .max(0.0);
        let mut along = top + offset;
        let first_baseline = (asc.round() * 20.0).round();
        let rot_baseline = x1 - (asc.round() * 20.0);
        let _ = desc;
        for k in s..e {
            let (ch, si) = chars[k];
            let st = &styles[si];
            // Half-way values round up (the probe's 586.5 → 587).
            let upright_x = |a: f64| (centre - a / 2.0 + 0.5).floor();
            let (x, y) = if st.rotation {
                (rot_baseline, along)
            } else {
                (upright_x(hadv[k]), along + first_baseline)
            };
            let next = chars
                .get(k + 1)
                .filter(|c| c.0 != '\n')
                .map_or(0.0, |_| hadv[k + 1]);
            let chain = (upright_x(next) - x) as i32;
            out.glyphs.push(Glyph {
                ch,
                x: x.round() as i32,
                y: y.round() as i32,
                advance: if st.rotation {
                    ((along + steps[k]).round() - along.round()) as i32
                } else {
                    hadv[k] as i32
                },
                size: (st.size_px * 20.0).round() as i32,
                color: st.color,
                face: st.face_index,
                vertical: Some(Vertical {
                    rotated: st.rotation,
                    along: along.round() as i32,
                    step: ((along + steps[k]).round() - along.round()) as i32,
                    column: ci,
                    across: (x0.round() as i32, x1.round() as i32),
                    chain,
                }),
            });
            along += steps[k];
        }
    }
}

fn style<'f>(a: &TextAttrs, fonts: &'f FontDb, out: &mut Layout<'f>) -> Style<'f> {
    let name = a.face.as_deref().unwrap_or("Times New Roman");
    let bold = a.bold.unwrap_or(false);
    let italic = a.italic.unwrap_or(false);
    let face = fonts.find(name, bold, italic).or_else(|| {
        if !out.missing.iter().any(|m| m == name) {
            out.missing.push(name.to_owned());
        }
        fonts.substitute(name, bold, italic)
    });
    let face_index = face.map(|f| {
        let faux = f.faux(bold, italic);
        (out.faces.iter().zip(&out.faux))
            .position(|(g, x)| std::ptr::eq(*g, f) && *x == faux)
            .unwrap_or_else(|| {
                out.faces.push(f);
                out.faux.push(faux);
                out.faces.len() - 1
            })
    });
    Style {
        face,
        face_index,
        size_px: a.size.unwrap_or(12.0),
        color: color(Some(a.fill_color.as_deref().unwrap_or("#000000")), a.alpha),
        letter_spacing: a.letter_spacing.unwrap_or(0.0),
        line_spacing: a.line_spacing.unwrap_or(2.0),
        auto_kern: a.auto_kern.unwrap_or(true),
        rotation: a.rotation.unwrap_or(false),
        alignment: a.alignment.clone().unwrap_or_else(|| "left".into()),
        position: match a.character_position.as_deref() {
            Some("superscript") => 1,
            Some("subscript") => -1,
            _ => 0,
        },
        indent: a.indent.unwrap_or(0.0),
        left_margin: a.left_margin.unwrap_or(0.0),
        right_margin: a.right_margin.unwrap_or(0.0),
    }
}

impl Style<'_> {
    /// The glyphs' em height in twips: superscript and subscript at 0.65 of the size.
    fn glyph_twips(&self) -> f64 {
        if self.position == 0 {
            self.size_px * 20.0
        } else {
            self.size_px * 20.0 * 0.65
        }
    }

    /// The size advances are measured at: superscript and subscript at 0.65 of the size, truncated
    /// to whole points, as legacy 5.5 measures them (a '2' at 24 pt advances as at 15 pt).
    fn advance_px(&self) -> f64 {
        if self.position == 0 {
            self.size_px
        } else {
            (self.size_px * 0.65 + 1e-9).floor()
        }
    }

    /// How far the baseline rises (twips; a subscript's is negative). Fitted to legacy 5.5's Times
    /// at 12 to 100 pt (exact at 24 and 100 pt, within 4 twips between): its own values come from
    /// the Mac's font metrics.
    fn rise(&self) -> i32 {
        let h = self.size_px * 20.0;
        match self.position {
            1 => (0.175 * h - 7.0).round() as i32,
            -1 => -((0.056 * h).round() as i32),
            _ => 0,
        }
    }
}

/// Builds glyph outlines into shape records at [`SUBTWIPS`] units per twip.
struct Outline {
    records: Vec<ShapeRecord>,
    pen: (i32, i32),
    start: (i32, i32),
    ox: f64,
    oy: f64,
    k: f64,
    fill: u32,
    first: bool,
    /// Turned 90° clockwise (vertical text's rotated characters).
    rotated: bool,
}

impl Outline {
    fn pt(&self, x: f32, y: f32) -> (i32, i32) {
        let (dx, dy) = if self.rotated {
            (f64::from(y), f64::from(x))
        } else {
            (f64::from(x), -f64::from(y))
        };
        (
            ((self.ox + dx * self.k) * f64::from(SUBTWIPS)).round() as i32,
            ((self.oy + dy * self.k) * f64::from(SUBTWIPS)).round() as i32,
        )
    }
    fn line(&mut self, p: (i32, i32)) {
        if p != self.pen {
            self.records.push(ShapeRecord::StraightEdge {
                dx: Twips(p.0 - self.pen.0),
                dy: Twips(p.1 - self.pen.1),
            });
            self.pen = p;
        }
    }
    fn quad(&mut self, c: (i32, i32), p: (i32, i32)) {
        self.records.push(ShapeRecord::CurvedEdge {
            control_dx: Twips(c.0 - self.pen.0),
            control_dy: Twips(c.1 - self.pen.1),
            anchor_dx: Twips(p.0 - c.0),
            anchor_dy: Twips(p.1 - c.1),
        });
        self.pen = p;
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        let fill = self.first.then_some(self.fill);
        self.first = false;
        self.records
            .push(ShapeRecord::StyleChange(Box::new(StyleChange {
                move_to: Some((Twips(p.0), Twips(p.1))),
                fill_style0: fill.map(|_| 0),
                fill_style1: fill,
                line_style: fill.map(|_| 0),
                new_styles: None,
            })));
        self.pen = p;
        self.start = p;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.line(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.pt(x1, y1), self.pt(x, y));
        self.quad(c, p);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        // A cubic as two quadratics (split at t = 1/2).
        let p0 = (self.pen.0 as f64, self.pen.1 as f64);
        let f = |a: (i32, i32)| (a.0 as f64, a.1 as f64);
        let (c1, c2, p3) = (f(self.pt(x1, y1)), f(self.pt(x2, y2)), f(self.pt(x, y)));
        let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let (a, b, c) = (mid(p0, c1), mid(c1, c2), mid(c2, p3));
        let (d, e) = (mid(a, b), mid(b, c));
        let m = mid(d, e);
        let r = |p: (f64, f64)| (p.0.round() as i32, p.1.round() as i32);
        // Each half's quadratic control: (3(c1 + c2) − (p0 + p3)) / 4 of that half.
        let q = |p0: (f64, f64), c1: (f64, f64), c2: (f64, f64), p3: (f64, f64)| {
            (
                (3.0 * (c1.0 + c2.0) - (p0.0 + p3.0)) / 4.0,
                (3.0 * (c1.1 + c2.1) - (p0.1 + p3.1)) / 4.0,
            )
        };
        self.quad(r(q(p0, a, d, m)), r(m));
        self.quad(r(q(m, e, c, p3)), r(p3));
    }
    fn close(&mut self) {
        let s = self.start;
        self.line(s);
    }
}

/// The glyph outlines of a laid-out text element as one shape, in [`SUBTWIPS`] units, one
/// solid fill per colour.
pub fn text_shape(lay: &Layout<'_>) -> DefineShape {
    let mut fills: Vec<Rgba> = Vec::new();
    let mut records = Vec::new();
    for g in &lay.glyphs {
        if g.ch.is_whitespace() {
            continue;
        }
        let Some(face) = g.face.and_then(|i| lay.faces.get(i)).and_then(|f| f.face()) else {
            continue;
        };
        let Some(gid) = face.glyph_index(g.ch) else {
            continue;
        };
        let fill = match fills.iter().position(|&c| c == g.color) {
            Some(i) => i,
            None => {
                fills.push(g.color);
                fills.len() - 1
            }
        } as u32
            + 1;
        let mut o = Outline {
            records: Vec::new(),
            pen: (0, 0),
            start: (0, 0),
            ox: f64::from(g.x),
            oy: f64::from(g.y),
            k: f64::from(g.size) / f64::from(face.units_per_em()),
            fill,
            first: true,
            rotated: g.vertical.is_some_and(|v| v.rotated),
        };
        let faux = g.face.and_then(|i| lay.faux.get(i)).copied();
        faux.unwrap_or_default().outline(&face, gid, &mut o);
        records.extend(o.records);
    }
    let bounds = Rect::default();
    DefineShape {
        version: 4,
        id: 0,
        shape_bounds: bounds,
        edge_bounds: Some(bounds),
        // Glyph outlines fill by the non-zero rule (TrueType and CFF both).
        flags: ShapeFlags {
            uses_fill_winding_rule: true,
            ..Default::default()
        },
        styles: ShapeStyles {
            fill_styles: fills.into_iter().map(FillStyle::Solid).collect(),
            line_styles: Vec::new(),
        },
        records,
    }
}

/// The border and background legacy 5.5 draws for dynamic and input text with `border`: white, with
/// a black 1 px border, around the text area and its 2 px gutter.
pub fn border_shape(text: &Text) -> Option<DefineShape> {
    if !text.border.unwrap_or(false) || text.kind == "DOMStaticText" {
        return None;
    }
    let x0 = ((text.left.unwrap_or(0.0) - 2.0) * 20.0).round() as i32;
    let y0 = -40;
    let w = ((text.width.unwrap_or(0.0) + 4.0) * 20.0).round() as i32;
    let h = ((text.height.unwrap_or(0.0) + 4.0) * 20.0).round() as i32;
    let edge = |dx, dy| ShapeRecord::StraightEdge {
        dx: Twips(dx),
        dy: Twips(dy),
    };
    let bounds = Rect {
        x_min: Twips(x0),
        x_max: Twips(x0 + w),
        y_min: Twips(y0),
        y_max: Twips(y0 + h),
    };
    Some(DefineShape {
        version: 4,
        id: 0,
        shape_bounds: bounds,
        edge_bounds: Some(bounds),
        flags: ShapeFlags::default(),
        styles: ShapeStyles {
            fill_styles: vec![FillStyle::Solid(Rgba::new(255, 255, 255, 255))],
            line_styles: vec![LineStyle::simple(Twips(20), Rgba::new(0, 0, 0, 255))],
        },
        records: vec![
            ShapeRecord::StyleChange(Box::new(StyleChange {
                move_to: Some((Twips(x0), Twips(y0))),
                fill_style0: Some(0),
                fill_style1: Some(1),
                line_style: Some(1),
                new_styles: None,
            })),
            edge(w, 0),
            edge(0, h),
            edge(-w, 0),
            edge(0, -h),
        ],
    })
}

/// A field's natural size in pixels, as legacy 5.5 sizes it: the widest line (from the first
/// glyph's origin to the last one's advance, trailing spaces aside, letter spacing included), and
/// the lines' sizes plus the line spacing between them.
pub fn measure(text: &Text, fonts: &FontDb, platform: Platform) -> (f64, f64) {
    if vertical_of(text).is_some() {
        return measure_vertical(text, fonts, platform);
    }
    let mut t = text.clone();
    // Laid out unwrapped and left-aligned for the width.
    if t.auto_expand == Some(true) {
        t.width = Some(0.0);
        t.left = Some(0.0);
        for r in t.text_runs.iter_mut().flat_map(|l| l.iter_mut()) {
            if let Some(a) = r.text_attrs.as_mut().and_then(|w| w.get_mut()) {
                a.alignment = None;
                a.indent = None;
                a.right_margin = None;
                a.left_margin = None;
            }
        }
    }
    let lay = layout(&t, fonts, platform);
    let left = t.left.unwrap_or(0.0) * 20.0;
    // Per line (by baseline): the extent of its glyphs.
    let mut lines: Vec<(i32, i32, i32)> = Vec::new(); // (baseline, min x, max x)
    for g in &lay.glyphs {
        let end = g.x + if g.ch == ' ' { 0 } else { g.advance };
        match lines.iter_mut().find(|l| l.0 == g.y) {
            Some(l) => {
                l.2 = l.2.max(end);
            }
            None => lines.push((g.y, g.x, end)),
        }
    }
    let width = lines
        .iter()
        .map(|&(_, _, b)| f64::from(b) - left)
        .fold(0.0f64, f64::max)
        / 20.0;
    // Height: each line's largest size, and the line spacing between lines.
    let first = text
        .text_runs
        .iter()
        .flat_map(|l| l.iter())
        .find_map(|r| r.text_attrs.as_ref().and_then(|w| w.get()).cloned())
        .unwrap_or_default();
    let spacing = first.line_spacing.unwrap_or(2.0);
    let n = lay.lines.len().max(1);
    let height: f64 = (0..n)
        .map(|i| {
            let base = lay.lines.get(i).map(|l| (l.baseline * 20.0).round() as i32);
            lay.glyphs
                .iter()
                .filter(|g| Some(g.y) == base)
                .map(|g| f64::from(g.size) / 20.0)
                .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
                .unwrap_or(first.size.unwrap_or(12.0))
        })
        .sum::<f64>()
        + (n as f64 - 1.0) * spacing;
    (width, height)
}

/// Vertical text's natural size (pixels): its columns' sizes and the line spacing between them
/// across, and its longest column down (trailing spaces aside) plus 0.2, as legacy 5.5 sizes it
/// (48.2 for two 24 px characters).
fn measure_vertical(text: &Text, fonts: &FontDb, platform: Platform) -> (f64, f64) {
    let lay = layout(text, fonts, platform);
    let first = text
        .text_runs
        .iter()
        .flat_map(|l| l.iter())
        .find_map(|r| r.text_attrs.as_ref().and_then(|w| w.get()).cloned())
        .unwrap_or_default();
    if lay.lines.is_empty() {
        return (first.size.unwrap_or(12.0), 0.2);
    }
    let width: f64 = lay
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let gap = if i + 1 < lay.lines.len() {
                l.spacing
            } else {
                0.0
            };
            l.ascent + l.descent + gap
        })
        .sum();
    // Column lengths: from each column's first cell to its last non-space cell's end.
    let mut len: Vec<(i32, i32)> = vec![(i32::MAX, i32::MIN); lay.lines.len()];
    for g in &lay.glyphs {
        let Some(v) = g.vertical else { continue };
        let l = &mut len[v.column];
        l.0 = l.0.min(v.along);
        if g.ch != ' ' {
            l.1 = l.1.max(v.along + v.step);
        }
    }
    let height = len
        .iter()
        .filter(|l| l.1 > l.0)
        .map(|l| f64::from(l.1 - l.0) / 20.0)
        .fold(0.0, f64::max);
    (width, height + 0.2)
}

/// Where a caret before character `i` stands, for every `i` from 0 to the character count
/// (pixels, in the field's own coordinates before its matrix): x, baseline, ascent and
/// descent of its line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    pub x: f64,
    pub baseline: f64,
    pub ascent: f64,
    pub descent: f64,
    /// Vertical text: the axes swapped. `x` is the position down the column (field `y`),
    /// `baseline` the column's centre across (field `x`), and `baseline - ascent` ..
    /// `baseline + descent` the column's left and right edges.
    pub vertical: bool,
}

/// The caret stops of a field (see [`Stop`]); paragraph breaks are characters too.
pub fn caret_stops(text: &Text, fonts: &FontDb, platform: Platform) -> Vec<Stop> {
    let lay = layout(text, fonts, platform);
    if vertical_of(text).is_some() {
        return caret_stops_vertical(text, &lay);
    }
    let chars: Vec<char> = text
        .text_runs
        .iter()
        .flat_map(|l| l.iter())
        .flat_map(|r| {
            r.characters
                .as_ref()
                .map_or("", |c| c.text.as_str())
                .chars()
        })
        .collect::<Vec<_>>();
    let left = text.left.unwrap_or(0.0);
    let line = |i: usize| {
        lay.lines.get(i).copied().unwrap_or(LineMetrics {
            baseline: lay.lines.last().map_or(12.0, |l| l.baseline),
            ascent: 9.0,
            descent: 3.0,
            spacing: 2.0,
        })
    };
    let line_of = |y: i32| {
        lay.lines
            .iter()
            .position(|l| (l.baseline * 20.0).round() as i32 == y)
            .unwrap_or(0)
    };
    let stop = |x: f64, li: usize| {
        let l = line(li);
        Stop {
            x,
            baseline: l.baseline,
            ascent: l.ascent.max(1.0),
            descent: l.descent,
            vertical: false,
        }
    };
    let mut out = Vec::with_capacity(chars.len() + 1);
    let mut glyphs = lay.glyphs.iter().peekable();
    let (mut li, mut x) = (0usize, left);
    for &ch in &chars {
        if ch == '\r' || ch == '\n' {
            out.push(stop(x, li));
            li += 1;
            x = left;
            continue;
        }
        match glyphs.next() {
            Some(g) => {
                li = line_of(g.y);
                out.push(stop(f64::from(g.x) / 20.0, li));
                x = f64::from(g.x + g.advance) / 20.0;
            }
            None => out.push(stop(x, li)),
        }
    }
    out.push(stop(x, li));
    out
}

/// [`caret_stops`] for vertical text: before each character's cell down its column.
fn caret_stops_vertical(text: &Text, lay: &Layout<'_>) -> Vec<Stop> {
    let n = text
        .text_runs
        .iter()
        .flat_map(|l| l.iter())
        .map(|r| r.characters.as_ref().map_or(0, |c| c.text.chars().count()))
        .sum::<usize>();
    let top = text.top.unwrap_or(0.0);
    let col = |ci: usize| {
        lay.lines.get(ci).copied().unwrap_or(LineMetrics {
            baseline: text.left.unwrap_or(0.0) + 6.0,
            ascent: 6.0,
            descent: 6.0,
            spacing: 2.0,
        })
    };
    let stop = |along: f64, ci: usize| {
        let l = col(ci);
        Stop {
            x: along,
            baseline: l.baseline,
            ascent: l.ascent.max(1.0),
            descent: l.descent.max(1.0),
            vertical: true,
        }
    };
    let chars: Vec<char> = text
        .text_runs
        .iter()
        .flat_map(|l| l.iter())
        .flat_map(|r| {
            r.characters
                .as_ref()
                .map_or("", |c| c.text.as_str())
                .chars()
        })
        .collect();
    let mut out = Vec::with_capacity(n + 1);
    let mut glyphs = lay.glyphs.iter().peekable();
    let (mut ci, mut along) = (0usize, top);
    for &ch in &chars {
        if ch == '\r' || ch == '\n' {
            out.push(stop(along, ci));
            ci += 1;
            // The next column starts where its first glyph is (alignment), else at the top.
            along = glyphs
                .peek()
                .and_then(|g| g.vertical)
                .filter(|v| v.column == ci)
                .map_or(top, |v| f64::from(v.along) / 20.0);
            continue;
        }
        match glyphs.next() {
            Some(g) => {
                if let Some(v) = g.vertical {
                    ci = v.column;
                    out.push(stop(f64::from(v.along) / 20.0, ci));
                    along = f64::from(v.along + v.step) / 20.0;
                }
            }
            None => out.push(stop(along, ci)),
        }
    }
    out.push(stop(along, ci));
    out
}
