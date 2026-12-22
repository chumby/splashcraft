//! File ▸ Export ▸ Export Image and Export Movie's image formats, as legacy 5.5 writes them.
//!
//! - **Export Image** draws the current frame. Include: Minimum Image Area (the frame's
//!   content bounds, strokes included: a 20,20–80,60 box… `180 × 130` for the probe) or Full
//!   Document Size; Width × Height scale it.
//! - **PNG**: "24 bit with alpha channel" is Publish's PNG of that area (the same pixels and
//!   encoding: the probe's export is the published PNG cropped); "24 bit" is RGB on the
//!   background, the same filters and zlib; "8 bit" is the Mac system palette (the colour
//!   cube from white down, then red, green, blue and grey ramps, then black), rows unfiltered,
//!   zlib level 6 default strategy, dithered as Publish's GIF is but through the Mac
//!   palette's own inverse table.
//! - **JPEG**: Publish's JPEG encoder at the dialog's quality.
//! - **GIF**: Publish's static GIF (Web 216, dithered) of the area.
//! - **Export Movie**: a sequence writes `name0001.ext`, `name0002.ext`, … one per frame,
//!   each as Export Image would (the probe's `seq0001.png` is byte-identical to the published
//!   PNG); Animated GIF is the Web 216 palette, every frame diffused, transparent index 216,
//!   whose table entry is the background colour, `GIF87a`, the repetitions as the loop count
//!   (0: forever).

use std::sync::Arc;

use ide_model::{Document, TimelineRef};
use ide_render::{Image, View};

pub use crate::images::{PngFilter, PngWrite, Solids};
use crate::images::{
    dither, inverse_table, lzw, nearest, png_file, png_rows, renderer, screen_flags, web_color,
    web_index,
};

type Fonts<'a> = Option<&'a Arc<ide_render::fonts::FontDb>>;

/// Include: the content's bounds or the whole stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Include {
    MinimumImageArea,
    FullDocumentSize,
}

/// Export PNG's Colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PngColors {
    Bits8,
    Bits24,
    Bits24Alpha,
}

/// Export Movie's frames: every scene's, in order, as one sequence (a 3-frame and a 2-frame scene
/// gave name0001…name0005, and an Animated GIF of both).
pub fn movie_frames(doc: &Document) -> Vec<(TimelineRef, u32)> {
    doc.scenes()
        .enumerate()
        .flat_map(|(i, t)| (0..t.frame_count().max(1)).map(move |f| (TimelineRef::Scene(i), f)))
        .collect()
}

/// What to draw: a timeline's frame, the area and the output size.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    pub timeline: TimelineRef,
    pub frame: u32,
    /// Stage pixels: x0, y0, x1, y1.
    pub rect: [f64; 4],
    pub width: u32,
    pub height: u32,
}

/// The rectangle Include picks for frame `frame` of `timeline`, in stage pixels: the content's
/// exact bounds, strokes included, or the stage. Legacy 5.5 rounds only the image's size and
/// stretches the area to fill it (180.5 × 130.75 is 181 × 131 at 72 dpi and 361 × 262 at 144).
pub fn include_rect(
    doc: &Arc<Document>,
    fonts: Fonts,
    timeline: &TimelineRef,
    frame: u32,
    include: Include,
) -> [f64; 4] {
    let full = [0.0, 0.0, doc.dom.width(), doc.dom.height()];
    if include == Include::FullDocumentSize {
        return full;
    }
    match renderer(doc, fonts).timeline_bounds(timeline, frame, true) {
        Some(b) if b[2] > b[0] && b[3] > b[1] => {
            [b[0] / 20.0, b[1] / 20.0, b[2] / 20.0, b[3] / 20.0]
        }
        _ => full,
    }
}

impl Area {
    /// The area at its own size (1 stage pixel a pixel).
    pub fn of(timeline: TimelineRef, frame: u32, rect: [f64; 4]) -> Area {
        Area {
            timeline,
            frame,
            rect,
            width: (rect[2] - rect[0]).round().max(1.0) as u32,
            height: (rect[3] - rect[1]).round().max(1.0) as u32,
        }
    }

    fn view(&self, doc: &Document, transparent: bool) -> View {
        let mut v = View::stage(doc);
        v.width = self.width.max(1);
        v.height = self.height.max(1);
        v.zoom = f64::from(v.width) / (self.rect[2] - self.rect[0]).max(1.0);
        v.origin = (self.rect[0], self.rect[1]);
        // An output of another shape stretches the area to fill it, as legacy 5.5's publish and
        // exportPNG sizes do: y scaled apart from x.
        let zy = f64::from(v.height) / (self.rect[3] - self.rect[1]).max(1.0);
        let r = zy / v.zoom;
        if (r - 1.0).abs() > 1e-9 {
            let m = &mut v.matrix;
            (m[1], m[3], m[5]) = (m[1] * r, m[3] * r, m[5] * r);
            v.origin.1 *= r;
        }
        if transparent {
            v.background.a = 0;
        }
        v
    }

    fn render(&self, doc: &Arc<Document>, fonts: Fonts, transparent: bool) -> Image {
        renderer(doc, fonts).render(&self.timeline, self.frame, &self.view(doc, transparent))
    }

    /// The view, with the Export dialogs' Smooth off: not antialiased, each pixel sampled towards
    /// its top left corner (the swatches exact, the circle within a pixel of legacy 5.5's along its
    /// outline, 76 of 1500 pixels: its aliased edge rule isn't ours).
    fn view_smooth(&self, doc: &Document, transparent: bool, smooth: bool) -> View {
        let mut v = self.view(doc, transparent);
        if !smooth {
            // Under half a pixel, so an edge on a pixel boundary takes the pixel after it, as
            // legacy 5.5's does (the swatches' first row and column).
            v.aa_n = 1;
            v.origin.0 -= 0.4 / v.zoom;
            v.origin.1 -= 0.4 / v.zoom;
        }
        v
    }

    /// The area's pixels (on the background, or transparent).
    pub fn image(&self, doc: &Arc<Document>, fonts: Fonts, transparent: bool) -> Image {
        self.render(doc, fonts, transparent)
    }
}

/// The first scene's first frame, the whole stage fitted into `max_w` × `max_h` (New
/// Document's template preview, Save as Template's).
pub fn stage_preview(doc: &Arc<Document>, fonts: Fonts, max_w: u32, max_h: u32) -> Image {
    let (w, h) = (doc.dom.width().max(1.0), doc.dom.height().max(1.0));
    let k = (f64::from(max_w) / w).min(f64::from(max_h) / h);
    let area = Area {
        timeline: TimelineRef::Scene(0),
        frame: 0,
        rect: [0.0, 0.0, w, h],
        width: (w * k).round().max(1.0) as u32,
        height: (h * k).round().max(1.0) as u32,
    };
    area.render(doc, fonts, false)
}

/// The Mac system palette legacy 5.5's 8-bit PNG uses: the 6 × 6 × 6 cube from white down (blue
/// fastest) without black, ramps of red, green, blue and grey (`EE` down to `11`), black.
pub fn mac_palette() -> Vec<[u8; 3]> {
    let mut p = Vec::with_capacity(256);
    for r in (0..6u8).rev() {
        for g in (0..6u8).rev() {
            for b in (0..6u8).rev() {
                if r + g + b > 0 {
                    p.push([r * 51, g * 51, b * 51]);
                }
            }
        }
    }
    let ramp = [0xEE, 0xDD, 0xBB, 0xAA, 0x88, 0x77, 0x55, 0x44, 0x22, 0x11];
    for c in 0..4 {
        for v in ramp {
            p.push(match c {
                0 => [v, 0, 0],
                1 => [0, v, 0],
                2 => [0, 0, v],
                _ => [v, v, v],
            });
        }
    }
    p.push([0, 0, 0]);
    p
}

/// Export PNG's settings: Colors, Filter, Interlaced and Smooth (Dither solid colors only
/// for 8 bit, which always dithers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PngOptions {
    pub colors: PngColors,
    pub write: PngWrite,
    pub smooth: bool,
}

impl Default for PngOptions {
    fn default() -> Self {
        Self {
            colors: PngColors::Bits24Alpha,
            write: PngWrite::default(),
            smooth: true,
        }
    }
}

impl Solids {
    /// Export GIF's: Dither solid colors (`dither`) in a document of ActionScript 3.0 or not.
    pub fn of(dither: bool, as3: bool) -> Self {
        match (as3, dither) {
            (true, _) => Self::Diffused,
            (false, true) => Self::Ordered,
            (false, false) => Self::Snapped,
        }
    }
}

impl From<PngColors> for PngOptions {
    fn from(colors: PngColors) -> Self {
        Self {
            colors,
            ..Default::default()
        }
    }
}

/// Export PNG.
pub fn png(doc: &Arc<Document>, fonts: Fonts, area: &Area, o: &PngOptions) -> Vec<u8> {
    let alpha = o.colors == PngColors::Bits24Alpha;
    let img = renderer(doc, fonts).render(
        &area.timeline,
        area.frame,
        &area.view_smooth(doc, alpha, o.smooth),
    );
    let (w, h) = (img.width as usize, img.height as usize);
    match o.colors {
        PngColors::Bits24Alpha => crate::images::png_encode_with(&img, o.write),
        PngColors::Bits24 => {
            let raw = png_rows(&img.rgb(), w, h, 3, false, o.write);
            png_file(
                w,
                h,
                2,
                None,
                o.write.interlaced,
                &ide_deflate::zlib_compress_filtered(&raw, 6),
            )
        }
        PngColors::Bits8 => {
            let px: Vec<[u8; 3]> = img
                .argb
                .iter()
                .map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                .collect();
            let pal = mac_palette();
            let idx = dither(&px, w, h, &pal, &inverse_table(&pal));
            let raw = png_rows(&idx, w, h, 1, true, o.write);
            let plte: Vec<u8> = pal.iter().flatten().copied().collect();
            // Unfiltered rows compress with zlib's default strategy; filtered ones as libpng does.
            let z = if o.write.filter == PngFilter::Default {
                ide_deflate::zlib_compress(&raw, 6)
            } else {
                ide_deflate::zlib_compress_filtered(&raw, 6)
            };
            png_file(w, h, 3, Some(&plte), o.write.interlaced, &z)
        }
    }
}

/// Export JPEG.
pub fn jpeg(
    doc: &Arc<Document>,
    fonts: Fonts,
    area: &Area,
    quality: u8,
    progressive: bool,
) -> Vec<u8> {
    let img = area.render(doc, fonts, false);
    crate::jpeg::encode_published(
        &img.rgb(),
        img.width as usize,
        img.height as usize,
        quality,
        progressive,
    )
}

fn background(doc: &Document) -> [u8; 3] {
    let c = doc.dom.background_color().trim_start_matches('#');
    let n = u32::from_str_radix(c, 16).unwrap_or(0xFF_FFFF);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

fn web216_table(out: &mut Vec<u8>) {
    for i in 0..256u16 {
        if i < 216 {
            out.extend(web_color(i as u8));
        } else {
            out.extend([0, 0, 0]);
        }
    }
}

/// Export GIF: the area in Web 216, dithered; opaque solid fills as `solids` says (snapped, or with
/// Dither solid colors in an ordered pattern in an ActionScript 2.0 document, diffused in an
/// ActionScript 3.0 one). `smooth`:
/// Smooth (off: aliased, as [`png`]).
pub fn gif(
    doc: &Arc<Document>,
    fonts: Fonts,
    area: &Area,
    solids: Solids,
    opts: &crate::images::GifOptions,
    smooth: bool,
) -> Vec<u8> {
    let v = area.view_smooth(doc, false, smooth);
    let (w, h) = (v.width as usize, v.height as usize);
    let mut r = renderer(doc, fonts);
    let idx = crate::images::web_dithered(&mut r, &area.timeline, area.frame, &v, solids);
    let bg = background(doc);
    // Colors, Transparent or Interlace set: as legacy 5.5 writes those.
    if *opts != crate::images::GifOptions::default() {
        let clear = opts
            .transparent
            .then(|| crate::images::stage_pixels(&mut r, &area.timeline, area.frame, &v));
        return crate::images::still_gif(&idx, clear.as_deref(), (w, h), bg, opts);
    }
    let mut out = b"GIF89a".to_vec();
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    out.push(screen_flags(256));
    out.push(web_index(
        nearest(bg[0].into()),
        nearest(bg[1].into()),
        nearest(bg[2].into()),
    ));
    out.push(0);
    web216_table(&mut out);
    out.extend([0x2C, 0, 0, 0, 0]);
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    out.push(0);
    out.extend(lzw(8, &idx));
    out.push(0x3B);
    out
}

/// Export Movie ▸ Animated GIF's settings: the Export GIF dialog's, without Include, plus
/// Animation repetitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimOptions {
    /// Colors, Transparent, Interlace.
    pub gif: crate::images::GifOptions,
    /// Dither solid colors, by the document's ActionScript version ([`Solids::of`]).
    pub solids: Solids,
    pub smooth: bool,
    /// 0: forever.
    pub repetitions: u16,
}

impl Default for AnimOptions {
    fn default() -> Self {
        Self {
            gif: Default::default(),
            solids: Solids::Snapped,
            smooth: true,
            repetitions: 0,
        }
    }
}

/// Export Movie ▸ Animated GIF: every frame of `timeline` over `rect` in Web 216 (solids as
/// [`gif`]), `GIF87a`, transparent index after the colours (216 at Standard colors) holding the
/// background's colour, the NETSCAPE loop count; identical frames merged into one longer delay.
/// Later frames hold only the changed box, unchanged pixels transparent; with Transparent each
/// frame is drawn afresh (disposal 2) over the box of everything but the stage, the stage
/// transparent. Colors: a table of the colours used, the most used first (legacy 5.5's own order
/// not found), sized to them and the transparent entry, at most the number chosen. Interlace: every
/// frame's rows interlaced.
pub fn animated_gif(
    doc: &Arc<Document>,
    fonts: Fonts,
    area: &Area,
    frames: &[(TimelineRef, u32)],
    o: &AnimOptions,
) -> Vec<u8> {
    let mut r = renderer(doc, fonts);
    let v = area.view_smooth(doc, false, o.smooth);
    let (w, h) = (v.width as usize, v.height as usize);
    let one = [(area.timeline.clone(), area.frame)];
    let frames = if frames.is_empty() { &one[..] } else { frames };
    let clear_bg = o.gif.transparent;
    let mut shots: Vec<(Vec<u8>, Option<Vec<bool>>)> = frames
        .iter()
        .map(|(t, f)| {
            let idx = crate::images::web_dithered(&mut r, t, *f, &v, o.solids);
            let stage = clear_bg.then(|| crate::images::stage_pixels(&mut r, t, *f, &v));
            (idx, stage)
        })
        .collect();
    let bg = background(doc);
    // The screen's background: the stage's colour as solids are snapped.
    let bg_web = crate::images::snap_index(bg);
    // The table: Web 216 and the transparent entry, or the colours used.
    let (mut table, trans): (Vec<[u8; 3]>, u8) = match o.gif.colors {
        None => {
            let mut t: Vec<[u8; 3]> = (0..216).map(web_color).collect();
            t.push(bg);
            (t, 216)
        }
        Some(n) => {
            let n = usize::from(n).clamp(4, 256);
            let mut count = [0usize; 216];
            for (idx, stage) in &shots {
                for (i, &p) in idx.iter().enumerate() {
                    if !stage.as_ref().is_some_and(|s| s[i]) {
                        count[usize::from(p.min(215))] += 1;
                    }
                }
            }
            let mut used: Vec<u8> = (0..216u8).filter(|&i| count[usize::from(i)] > 0).collect();
            used.sort_by_key(|&i| std::cmp::Reverse(count[usize::from(i)]));
            used.truncate(n - 1);
            if used.is_empty() {
                used.push(bg_web);
            }
            let colours: Vec<[u8; 3]> = used.iter().map(|&i| web_color(i)).collect();
            let mut map = [0u8; 216];
            for (i, m) in map.iter_mut().enumerate() {
                let c = web_color(i as u8);
                *m = colours
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, p)| {
                        (0..3)
                            .map(|k| (i32::from(p[k]) - i32::from(c[k])).pow(2))
                            .sum::<i32>()
                    })
                    .map_or(0, |(k, _)| k as u8);
            }
            for (idx, _) in &mut shots {
                for p in idx.iter_mut() {
                    *p = map[usize::from((*p).min(215))];
                }
            }
            let t = colours.len() as u8;
            let mut table = colours;
            table.push(bg);
            (table, t)
        }
    };
    let size = table.len().next_power_of_two().max(4);
    let screen_bg = if clear_bg {
        trans
    } else {
        match o.gif.colors {
            None => bg_web,
            Some(_) => table[..usize::from(trans)]
                .iter()
                .position(|c| *c == web_color(bg_web))
                .unwrap_or(0) as u8,
        }
    };
    table.resize(size, [0, 0, 0]);
    let mut out = b"GIF87a".to_vec();
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    out.push(screen_flags(size));
    out.push(screen_bg);
    out.push(0);
    for c in &table {
        out.extend(c);
    }
    out.extend([0x21, 0xFF, 11]);
    out.extend(b"NETSCAPE2.0");
    out.extend([3, 1]);
    out.extend(o.repetitions.to_le_bytes());
    out.push(0);
    let tick = (100.0 / doc.dom.frame_rate().max(0.01)).round() as u16;
    let mut shown: Vec<(usize, u16)> = Vec::new();
    for (f, px) in shots.iter().enumerate() {
        match shown.last_mut() {
            Some((k, d)) if shots[*k] == *px => *d += tick,
            _ => shown.push((f, tick)),
        }
    }
    let min_code = (size.trailing_zeros() as u8).max(2);
    let mut before: Option<&Vec<u8>> = None;
    for (f, delay) in shown {
        let (px, stage) = &shots[f];
        let bounds = |keep: &dyn Fn(usize) -> bool| {
            let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
            for y in 0..h {
                for x in 0..w {
                    if keep(y * w + x) {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x + 1);
                        y1 = y1.max(y + 1);
                    }
                }
            }
            if x0 >= x1 {
                (0, 0, 1, 1)
            } else {
                (x0, y0, x1, y1)
            }
        };
        let (x0, y0, x1, y1) = match (before, stage) {
            (None, _) => (0, 0, w, h),
            (Some(_), Some(s)) => bounds(&|i| !s[i]),
            (Some(b), None) => bounds(&|i| b[i] != px[i]),
        };
        // Disposal 1 (keep) or, with Transparent, 2 (restore to background); transparent.
        let flags = if clear_bg { (2 << 2) | 1 } else { (1 << 2) | 1 };
        out.extend([0x21, 0xF9, 4, flags]);
        out.extend(delay.to_le_bytes());
        out.extend([trans, 0]);
        out.push(0x2C);
        for v in [x0, y0, x1 - x0, y1 - y0] {
            out.extend((v as u16).to_le_bytes());
        }
        let bw = x1 - x0;
        let mut idx = Vec::with_capacity(bw * (y1 - y0));
        for y in y0..y1 {
            let row_same = before.is_some_and(|b| (x0..x1).all(|x| b[y * w + x] == px[y * w + x]));
            for x in x0..x1 {
                let i = y * w + x;
                idx.push(match (stage, before) {
                    (Some(s), _) if s[i] => trans,
                    (Some(_), _) => px[i],
                    (None, Some(b)) if b[i] == px[i] && (row_same || px[i] != bg_web) => trans,
                    _ => px[i],
                });
            }
        }
        if o.gif.interlace {
            out.push(0x40);
            let bh = y1 - y0;
            let mut rows = Vec::with_capacity(idx.len());
            for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
                for y in (start..bh).step_by(step) {
                    rows.extend_from_slice(&idx[y * bw..(y + 1) * bw]);
                }
            }
            idx = rows;
        } else {
            out.push(0);
        }
        out.extend(lzw(min_code, &idx));
        before = Some(px);
    }
    out.push(0x3B);
    out
}

/// A sequence's file name for frame `n` (0-based): `seq.png` → `seq0001.png`.
pub fn sequence_name(name: &str, n: u32) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) => (&name[..i], &name[i..]),
        None => (name, ""),
    };
    format!("{stem}{:04}{ext}", n + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_palette_layout() {
        let p = mac_palette();
        assert_eq!(p.len(), 256);
        assert_eq!(p[0], [255, 255, 255]);
        assert_eq!(p[1], [255, 255, 204]);
        assert_eq!(p[6], [255, 204, 255]);
        assert_eq!(p[253], [0x22, 0x22, 0x22]);
        assert_eq!(p[255], [0, 0, 0]);
        assert_eq!(sequence_name("seq.png", 0), "seq0001.png");
        assert_eq!(sequence_name("a.b.gif", 11), "a.b0012.gif");
    }
}
