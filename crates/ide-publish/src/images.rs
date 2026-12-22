//! File ▸ Publish's GIF, JPEG and PNG images, as legacy 5.5 writes them.
//!
//! Legacy 5.5 on the Mac ignores the document's Colors options (PNG bit depth, interlace, filter
//! options, Smooth, and GIF's palette type, dither, transparency, interlace): the PNG's colour
//! depth is File ▸ Export PNG's, as last used, and the GIF is Export GIF's Standard colors.
//! What the document's settings decide is the size (Match movie, else Width × Height), GIF's
//! Playback (static or animated, loop count) and JPEG's quality and Progressive.
//!
//! Frames: the still images (PNG, JPEG, static GIF) show the document's current scene at its
//! playhead as saved ([`still_frame`]; a `#Static` label doesn't change them in legacy 5.5); an
//! animated GIF runs from the frame labelled `#First` to the one labelled `#Last` (else the first
//! and last) of the first scene.
//!
//! - **PNG**: the still frame; at "24 bit with alpha channel" the stage's background is
//!   transparent,
//!   straight RGBA; libpng's adaptive row filters (the smallest sum of absolute filtered bytes,
//!   ties to the lower filter) and zlib level 6 with `Z_FILTERED`; IHDR, one IDAT, IEND.
//!   Byte-identical.
//! - **JPEG**: the still frame on the background, libjpeg with IJG's tables at the quality,
//!   standard Huffman tables, JFIF at 72 dpi.
//! - **GIF**, static: the still frame on the background in the Web 216 palette (red fastest,
//!   then green, blue; padded to 256 with black), the background colour's index as the
//!   screen's; dithered as legacy 5.5 does it (Color QuickDraw's: a 4-bit inverse table, half
//!   the error right and half down, rows alternating; [`dither`]), LZW in 254-byte
//!   sub-blocks.
//! - **GIF**, animated: every frame of its range, each colour snapped to the nearest web colour (no
//!   dithering); a palette of the colours used in web-palette order plus a transparent entry
//!   (the background's colour), padded to a power of two with black; the first frame whole,
//!   then the box of pixels that changed (unchanged ones transparent: whole unchanged rows,
//!   and in other rows those not of the background's colour), disposal 1, a frame
//!   repeated adds its time to the one before; NETSCAPE2.0 loop count 0 (forever) or the
//!   repeat count less one.

use std::sync::Arc;

use ide_model::{Document, TimelineRef};
use ide_render::{Image, Renderer, View};

/// One image format's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    pub enabled: bool,
    /// The file name set (`None`: the document's name).
    pub file: Option<String>,
    /// Width × height when not matching the movie.
    pub size: Option<(u32, u32)>,
}

/// Publish Settings ▸ GIF, JPEG and PNG.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageSettings {
    pub gif: Format,
    pub jpeg: Format,
    pub png: Format,
    pub gif_animated: bool,
    /// Loop continuously, else repeat `gif_repeat` times.
    pub gif_loop: bool,
    pub gif_repeat: u32,
    pub jpeg_quality: u8,
    /// JPEG ▸ Progressive.
    pub jpeg_progressive: bool,
    /// An ActionScript 3.0 document: legacy 5.5 dithers its static GIF's solid fills too (in
    /// ActionScript 1.0 and 2.0 documents, only gradients, bitmaps and translucent fills).
    pub as3: bool,
    /// Export GIF's last Colors, Transparent and Interlace, which legacy 5.5's Publish follows;
    /// [`GifOptions::default`] when not given.
    pub gif_options: GifOptions,
}

/// Export GIF's Colors, Transparent and Interlace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GifOptions {
    /// 4, 8, … 256 colours (an adaptive table); `None`, Standard colors (Web 216).
    pub colors: Option<u16>,
    /// The stage's pixels transparent.
    pub transparent: bool,
    pub interlace: bool,
}

impl GifOptions {
    /// Export GIF's Colors menu position (0: 4 colors … 6: 256 colors, 7: Standard).
    pub fn colors_of(menu: usize) -> Option<u16> {
        (menu < 7).then(|| 4u16 << menu)
    }
}

/// A static GIF of the Web 216 indices `web` (`w` × `h`), with `opts`:
/// - Standard colors, nothing else: GIF89a, the Web 216 table padded with black to 256, the
///   screen's background the stage colour's index.
/// - Otherwise as legacy 5.5 writes them:
///   - Colors N: a table of N web colours (ours, the most used ones first; legacy 5.5 picks
///     its own and dithers again, not reproduced), the screen's background the stage
///     colour's.
///   - Transparent: `GIF87a` (as legacy 5.5 heads it) with a Graphic Control Extension, the
///     transparent index after the web colours (216; with N colours the last used + 1), its
///     entry the stage colour; the pixels where the stage shows (`clear`) take it, and so
///     does the screen's background.
///   - Interlace: flag 0x40 and the rows in the four passes' order.
pub(crate) fn still_gif(
    web: &[u8],
    clear: Option<&[bool]>,
    (w, h): (usize, usize),
    bg: [u8; 3],
    opts: &GifOptions,
) -> Vec<u8> {
    let bg_web = web_index(
        nearest(bg[0].into()),
        nearest(bg[1].into()),
        nearest(bg[2].into()),
    );
    let mut palette: Vec<[u8; 3]>;
    let mut idx: Vec<u8>;
    let mut transparent = None;
    match opts.colors {
        None => {
            palette = (0..216).map(web_color).collect();
            idx = web.to_vec();
            if opts.transparent {
                transparent = Some(216u8);
                palette.push(bg);
            }
            palette.resize(256, [0, 0, 0]);
        }
        Some(n) => {
            let n = usize::from(n).clamp(4, 256);
            let room = n - usize::from(opts.transparent);
            let mut count = [0usize; 216];
            for (i, &p) in web.iter().enumerate() {
                if !clear.is_some_and(|c| opts.transparent && c[i]) {
                    count[usize::from(p.min(215))] += 1;
                }
            }
            let mut used: Vec<u8> = (0..216u8).filter(|&i| count[usize::from(i)] > 0).collect();
            used.sort_by_key(|&i| std::cmp::Reverse(count[usize::from(i)]));
            used.truncate(room);
            palette = used.iter().map(|&i| web_color(i)).collect();
            if palette.is_empty() {
                palette.push(web_color(bg_web));
            }
            let mut map = [0u8; 216];
            for (i, m) in map.iter_mut().enumerate() {
                let c = web_color(i as u8);
                *m = palette
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, p)| {
                        (0..3)
                            .map(|k| (i32::from(p[k]) - i32::from(c[k])).pow(2))
                            .sum::<i32>()
                    })
                    .map_or(0, |(k, _)| k as u8);
            }
            idx = web.iter().map(|&p| map[usize::from(p.min(215))]).collect();
            if opts.transparent {
                transparent = Some(palette.len() as u8);
                palette.push(bg);
            }
            palette.resize(n.next_power_of_two(), [0, 0, 0]);
        }
    }
    if let (Some(t), Some(c)) = (transparent, clear) {
        for (p, &c) in idx.iter_mut().zip(c) {
            if c {
                *p = t;
            }
        }
    }
    let n = palette.len();
    let mut out = if transparent.is_some() {
        b"GIF87a".to_vec()
    } else {
        b"GIF89a".to_vec()
    };
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    out.push(screen_flags(n));
    let bg_index = transparent.unwrap_or_else(|| {
        let c = web_color(bg_web);
        palette.iter().position(|p| *p == c).unwrap_or(0) as u8
    });
    out.push(bg_index);
    out.push(0);
    for p in &palette {
        out.extend(p);
    }
    if let Some(t) = transparent {
        out.extend([0x21, 0xF9, 4, 0x05, 0, 0, t, 0]);
    }
    out.extend([0x2C, 0, 0, 0, 0]);
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    if opts.interlace {
        out.push(0x40);
        let mut rows = Vec::with_capacity(idx.len());
        for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
            for y in (start..h).step_by(step) {
                rows.extend_from_slice(&idx[y * w..(y + 1) * w]);
            }
        }
        idx = rows;
    } else {
        out.push(0);
    }
    let min = (n.trailing_zeros() as u8).max(2);
    out.extend(lzw(min, &idx));
    out.push(0x3B);
    out
}

/// Where the stage shows in frame `f` of `tl` (nothing drawn over it).
pub(crate) fn stage_pixels(r: &mut Renderer, tl: &TimelineRef, f: u32, v: &View) -> Vec<bool> {
    let mut tv = *v;
    tv.background.a = 0;
    r.render(tl, f, &tv)
        .argb
        .iter()
        .map(|p| p >> 24 == 0)
        .collect()
}

fn format(enabled: bool) -> Format {
    Format {
        enabled,
        file: None,
        size: None,
    }
}

impl ImageSettings {
    pub fn of(doc: &Document) -> ImageSettings {
        let mut s = ImageSettings {
            gif: format(false),
            jpeg: format(false),
            png: format(false),
            gif_animated: false,
            gif_loop: true,
            gif_repeat: 1,
            jpeg_quality: 80,
            jpeg_progressive: false,
            as3: true,
            gif_options: GifOptions::default(),
        };
        let Some(x) = &doc.publish_settings else {
            return s;
        };
        x.root.walk(&mut |e| {
            if e.name == "ActionScriptVersion" {
                s.as3 = e.text().trim() == "3";
            }
        });
        let mut default_names = true;
        let mut names: [(bool, String); 3] = Default::default();
        x.root.walk(&mut |e| {
            let section = match e.name.as_str() {
                "PublishGifProperties" => 0,
                "PublishJpegProperties" => 1,
                "PublishPNGProperties" => 2,
                "PublishFormatProperties" => {
                    for c in e.children.iter() {
                        let ide_xfl::xml::Node::Element(c) = c else {
                            continue;
                        };
                        let t = c.text();
                        let t = t.trim();
                        match c.name.as_str() {
                            "defaultNames" => default_names = t != "0",
                            "gif" => s.gif.enabled = t == "1",
                            "jpeg" => s.jpeg.enabled = t == "1",
                            "png" => s.png.enabled = t == "1",
                            "gifDefaultName" => names[0].0 = t != "0",
                            "jpegDefaultName" => names[1].0 = t != "0",
                            "pngDefaultName" => names[2].0 = t != "0",
                            "gifFileName" => names[0].1 = t.to_owned(),
                            "jpegFileName" => names[1].1 = t.to_owned(),
                            "pngFileName" => names[2].1 = t.to_owned(),
                            _ => {}
                        }
                    }
                    return;
                }
                _ => return,
            };
            let (mut matched, mut w, mut h) = (true, 0u32, 0u32);
            for c in e.children.iter() {
                let ide_xfl::xml::Node::Element(c) = c else {
                    continue;
                };
                let t = c.text();
                let t = t.trim();
                match c.name.as_str() {
                    "MatchMovieDim" => matched = t != "0",
                    "Width" => w = t.parse().unwrap_or(0),
                    "Height" => h = t.parse().unwrap_or(0),
                    "Animated" if section == 0 => s.gif_animated = t == "1",
                    "Loop" if section == 0 => s.gif_loop = t != "0",
                    "LoopCount" if section == 0 => s.gif_repeat = t.parse().unwrap_or(1),
                    "Progressive" if section == 1 => s.jpeg_progressive = t == "1",
                    "Quality" if section == 1 => {
                        s.jpeg_quality = t.parse::<u32>().unwrap_or(80).min(100) as u8
                    }
                    _ => {}
                }
            }
            let size = (!matched && w > 0 && h > 0).then_some((w, h));
            match section {
                0 => s.gif.size = size,
                1 => s.jpeg.size = size,
                _ => s.png.size = size,
            }
        });
        for (f, (default, name)) in [&mut s.gif, &mut s.jpeg, &mut s.png].into_iter().zip(names) {
            // A name never written (an old file) counts as the default.
            if !default_names && !default && !name.is_empty() {
                f.file = Some(name);
            }
        }
        s
    }
}

impl Format {
    /// Where the image goes for the document saved at `fla` (`ext` without the dot).
    pub fn path(&self, fla: &std::path::Path, ext: &str) -> Option<std::path::PathBuf> {
        if !self.enabled {
            return None;
        }
        let dir = fla.parent().unwrap_or(std::path::Path::new(""));
        Some(match &self.file {
            Some(n) => dir.join(n.replace('\\', "/")),
            None => {
                let stem = fla.file_stem().unwrap_or_default().to_string_lossy();
                dir.join(format!("{stem}.{ext}"))
            }
        })
    }
}

/// The view of the stage an image is drawn with: the document's size, or `size` with the stage
/// stretched to fill it, x and y each on its own.
fn view(doc: &Document, size: Option<(u32, u32)>, transparent: bool) -> View {
    let mut v = View::stage(doc);
    if let Some((w, h)) = size {
        v.zoom = f64::from(w) / doc.dom.width().max(1.0);
        v.width = w;
        v.height = h;
        let zy = f64::from(h) / doc.dom.height().max(1.0);
        let r = zy / v.zoom;
        if (r - 1.0).abs() > 1e-9 {
            let m = &mut v.matrix;
            (m[1], m[3], m[5]) = (m[1] * r, m[3] * r, m[5] * r);
        }
    }
    if transparent {
        v.background.a = 0;
    }
    v
}

pub(crate) fn renderer(
    doc: &Arc<Document>,
    fonts: Option<&Arc<ide_render::fonts::FontDb>>,
) -> Renderer {
    let mut r = Renderer::new(Arc::clone(doc));
    if let Some(f) = fonts {
        r = r.with_fonts(Arc::clone(f));
    }
    r
}

// ---------------------------------------------------------------------------------------
// PNG

/// Row filter `t` (0 None, 1 Sub, 2 Up, 3 Average, 4 Paeth) of one row (`bpp` bytes a pixel).
fn filtered(row: &[u8], prev: &[u8], bpp: usize, t: u8) -> Vec<u8> {
    let paeth = |a: i32, b: i32, c: i32| {
        let p = a + b - c;
        let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
        if pa <= pb && pa <= pc {
            a
        } else if pb <= pc {
            b
        } else {
            c
        }
    };
    (0..row.len())
        .map(|i| {
            let x = i32::from(row[i]);
            let a = if i >= bpp { i32::from(row[i - bpp]) } else { 0 };
            let b = i32::from(prev[i]);
            let c = if i >= bpp {
                i32::from(prev[i - bpp])
            } else {
                0
            };
            let pred = match t {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) >> 1,
                _ => paeth(a, b, c),
            };
            (x - pred) as u8
        })
        .collect()
}

/// libpng's filter choice for one row (`bpp` bytes a pixel): each filter's output and its
/// sum of absolute values (bytes as signed), the smallest winning, ties to the lower type.
pub(crate) fn filter_row(row: &[u8], prev: &[u8], bpp: usize, out: &mut Vec<u8>) {
    let mut best: Option<(u64, u8, Vec<u8>)> = None;
    for t in 0..5u8 {
        let f = filtered(row, prev, bpp, t);
        let sum: u64 = f
            .iter()
            .map(|&v| u64::from(if v < 128 { v } else { 0u8.wrapping_sub(v) }))
            .sum();
        if best.as_ref().is_none_or(|(s, _, _)| sum < *s) {
            best = Some((sum, t, f));
        }
    }
    let (_, t, f) = best.expect("five filters");
    out.push(t);
    out.extend(f);
}

/// Export PNG's Filter: libpng's default (`Default`, the dialog's "None": adaptive for RGB and
/// RGBA, none for a palette), one filter type for every row, or adaptive ("None" gave mixed
/// filters, Sub and Up every row 1 and 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PngFilter {
    #[default]
    Default,
    /// 1 Sub, 2 Up, 3 Average, 4 Paeth.
    Fixed(u8),
    Adaptive,
}

impl PngFilter {
    /// The Export PNG dialog's Filter menu, by position: None, Sub, Up, Average, Paeth,
    /// Adaptive.
    pub fn of_menu(i: usize) -> Self {
        match i {
            1..=4 => Self::Fixed(i as u8),
            5 => Self::Adaptive,
            _ => Self::Default,
        }
    }
}

/// How a PNG's rows are written: Export PNG's Filter and Interlaced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PngWrite {
    pub filter: PngFilter,
    /// Adam7.
    pub interlaced: bool,
}

/// The filtered image data of `px` (`w` × `h`, `bpp` bytes a pixel; `palette`: an indexed
/// image), each Adam7 pass in turn when interlaced.
pub(crate) fn png_rows(
    px: &[u8],
    w: usize,
    h: usize,
    bpp: usize,
    palette: bool,
    opts: PngWrite,
) -> Vec<u8> {
    const ADAM7: [(usize, usize, usize, usize); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    let passes: &[(usize, usize, usize, usize)] = if opts.interlaced {
        &ADAM7
    } else {
        &[(0, 0, 1, 1)]
    };
    let mut raw = Vec::with_capacity((w * bpp + 1) * h + 64);
    for &(x0, y0, dx, dy) in passes {
        let pw = (w + dx - 1).saturating_sub(x0) / dx;
        let ph = (h + dy - 1).saturating_sub(y0) / dy;
        if pw == 0 || ph == 0 {
            continue;
        }
        let mut prev = vec![0u8; pw * bpp];
        let mut row = vec![0u8; pw * bpp];
        for k in 0..ph {
            let y = y0 + k * dy;
            for j in 0..pw {
                let x = x0 + j * dx;
                let at = (y * w + x) * bpp;
                row[j * bpp..j * bpp + bpp].copy_from_slice(&px[at..at + bpp]);
            }
            match opts.filter {
                PngFilter::Fixed(t) => {
                    raw.push(t);
                    raw.extend(filtered(&row, &prev, bpp, t));
                }
                PngFilter::Default if palette => {
                    raw.push(0);
                    raw.extend_from_slice(&row);
                }
                _ => filter_row(&row, &prev, bpp, &mut raw),
            }
            std::mem::swap(&mut prev, &mut row);
        }
    }
    raw
}

/// The compressed image data as IDAT chunks of 8192 bytes, as libpng writes them (`big.png`, 8192 +
/// 8192 + 1651).
pub(crate) fn idat_chunks(out: &mut Vec<u8>, z: &[u8]) {
    if z.is_empty() {
        chunk(out, b"IDAT", z);
    }
    for part in z.chunks(8192) {
        chunk(out, b"IDAT", part);
    }
}

pub(crate) fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

fn crc32(b: &[u8]) -> u32 {
    let mut c = !0u32;
    for &x in b {
        c ^= u32::from(x);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// A PNG of a premultiplied ARGB image, as legacy 5.5 writes it: straight RGBA, libpng's filters,
/// zlib level 6 `Z_FILTERED`.
pub fn png_encode(img: &Image) -> Vec<u8> {
    png_encode_with(img, PngWrite::default())
}

/// The straight (unpremultiplied) RGBA bytes of a premultiplied ARGB image.
pub(crate) fn straight_rgba(img: &Image) -> Vec<u8> {
    let mut px = Vec::with_capacity(img.argb.len() * 4);
    for &p in &img.argb {
        let a = (p >> 24) as u8;
        let un = |c: u32| -> u8 {
            let c = c & 0xFF;
            if a == 0 {
                0
            } else {
                ((c * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
            }
        };
        px.extend([un(p >> 16), un(p >> 8), un(p), a]);
    }
    px
}

/// [`png_encode`] with Export PNG's Filter and Interlaced.
pub fn png_encode_with(img: &Image, opts: PngWrite) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let raw = png_rows(&straight_rgba(img), w, h, 4, false, opts);
    png_file(
        w,
        h,
        6,
        None,
        opts.interlaced,
        &ide_deflate::zlib_compress_filtered(&raw, 6),
    )
}

/// A PNG file: IHDR (8 bits a sample, `color_type`), PLTE, the IDAT chunks, IEND.
pub(crate) fn png_file(
    w: usize,
    h: usize,
    color_type: u8,
    plte: Option<&[u8]>,
    interlaced: bool,
    z: &[u8],
) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, color_type, 0, 0, u8::from(interlaced)]);
    chunk(&mut out, b"IHDR", &ihdr);
    if let Some(p) = plte {
        chunk(&mut out, b"PLTE", p);
    }
    idat_chunks(&mut out, z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The scene (index) and frame File ▸ Publish takes its still images from: the document's current
/// scene (`currentTimeline`) at its playhead (`currentFrame`), as saved (`#Static` is ignored).
pub fn still_frame(doc: &Document) -> (usize, u32) {
    let n = doc.scenes().count();
    let sc = (doc.dom.current_timeline.unwrap_or(1).max(1) as usize - 1).min(n.saturating_sub(1));
    let f = doc.scenes().nth(sc).map_or(0, |t| {
        t.current_frame
            .unwrap_or(0)
            .min(t.frame_count().saturating_sub(1))
    });
    (sc, f)
}

/// The first frame of `t` with the label `name` (on any layer).
pub fn labelled(t: &ide_model::Timeline, name: &str) -> Option<u32> {
    t.layers
        .iter()
        .flat_map(|l| l.iter())
        .flat_map(|l| l.frames.iter().flat_map(|f| f.iter()))
        .filter(|f| f.name.as_deref() == Some(name))
        .map(|f| f.index.unwrap_or(0))
        .min()
}

/// The PNG legacy 5.5 publishes: the still frame at the size set, in the colour depth of File ▸
/// Export's Export PNG dialog as last used (legacy 5.5 takes it from there, an application
/// preference, not from the document's PNG settings).
pub fn png(
    doc: &Arc<Document>,
    fonts: Option<&Arc<ide_render::fonts::FontDb>>,
    s: &ImageSettings,
    colors: crate::export::PngColors,
) -> Vec<u8> {
    let full = [0.0, 0.0, doc.dom.width(), doc.dom.height()];
    let (sc, f) = still_frame(doc);
    let mut area = crate::export::Area::of(TimelineRef::Scene(sc), f, full);
    if let Some((w, h)) = s.png.size {
        area.width = w;
        area.height = h;
    }
    // Publish follows Export PNG's Colors; its Filter, Interlaced and Smooth aren't known to carry
    // over.
    let o = crate::export::PngOptions {
        colors,
        ..Default::default()
    };
    crate::export::png(doc, fonts, &area, &o)
}

// ---------------------------------------------------------------------------------------
// JPEG

/// A baseline JPEG of RGB pixels at `quality` (0–100).
pub fn jpeg_rgb(rgb: &[u8], width: usize, height: usize, quality: u8) -> Vec<u8> {
    crate::jpeg::encode_published(rgb, width, height, quality, false)
}

/// The JPEG legacy 5.5 publishes: the still frame on the background.
pub fn jpeg(
    doc: &Arc<Document>,
    fonts: Option<&Arc<ide_render::fonts::FontDb>>,
    s: &ImageSettings,
) -> Vec<u8> {
    let (sc, f) = still_frame(doc);
    let img =
        renderer(doc, fonts).render(&TimelineRef::Scene(sc), f, &view(doc, s.jpeg.size, false));
    crate::jpeg::encode_published(
        &img.rgb(),
        img.width as usize,
        img.height as usize,
        s.jpeg_quality,
        s.jpeg_progressive,
    )
}

// ---------------------------------------------------------------------------------------
// GIF

/// The web palette index of a colour already on the web levels.
pub(crate) fn web_index(r: u8, g: u8, b: u8) -> u8 {
    r / 51 + 6 * (g / 51) + 36 * (b / 51)
}

/// The web level (0, 51, …, 255) legacy 5.5 snaps a colour to (animated GIF, Export GIF's solids):
/// looked up by its top four bits, not the nearest level, so the steps fall at 32, 80, 128, 192 and
/// 240 (`gn.gif`: 512 swatches; 186 → 153, 86 → 102, 254 → 255).
fn snap(v: i32) -> u8 {
    const LEVEL: [u8; 16] = [
        0, 0, 51, 51, 51, 102, 102, 102, 153, 153, 153, 153, 204, 204, 204, 255,
    ];
    LEVEL[(v.clamp(0, 255) >> 4) as usize]
}

/// The Web 216 index of colour `c` snapped as solids are ([`snap`]).
pub(crate) fn snap_index(c: [u8; 3]) -> u8 {
    web_index(snap(c[0].into()), snap(c[1].into()), snap(c[2].into()))
}

/// How many of a 4 × 4 cell's pixels (those whose Bayer value is under it) take the web level next
/// to `snap(v)`, on `v`'s side, in Export GIF's ordered dither of solids: read from legacy 5.5's
/// (`gd3.gif`: every value of red alone).
const ORDERED: [u8; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    5, 5, 5, 5, 6, 6, 6, 7, 7, 7, 8, 8, 8, 9, 9, 9, //
    5, 5, 5, 5, 4, 4, 4, 3, 3, 3, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 7, 8, 8, 8, //
    6, 6, 6, 5, 5, 5, 5, 4, 4, 4, 3, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 7, //
    7, 7, 7, 6, 6, 6, 5, 5, 5, 5, 4, 4, 4, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 6, //
    7, 7, 7, 8, 8, 8, 9, 9, 9, 10, 10, 10, 10, 11, 11, 11, //
    3, 3, 3, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 5, //
    6, 6, 6, 7, 7, 7, 8, 8, 8, 9, 9, 9, 10, 10, 10, 10, //
    4, 4, 4, 3, 3, 3, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, //
];

/// The 4 × 4 Bayer matrix, `[y % 4][x % 4]` in the image's pixels.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Channel value `v` of a solid at image pixel (`x`, `y`) in Export GIF's ordered dither
/// (an ActionScript 2.0 document with Dither solid colors): its [`snap`] level, or the
/// level next to it towards `v` where the pixel's Bayer value is under `ORDERED[v]`.
pub(crate) fn ordered_level(v: u8, x: usize, y: usize) -> u8 {
    let base = snap(v.into());
    if BAYER[y % 4][x % 4] >= ORDERED[usize::from(v)] {
        return base;
    }
    if v >= base {
        base.saturating_add(51)
    } else {
        base - 51
    }
}

/// How a still GIF's opaque solid fills become web colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solids {
    /// Each in its [`snap`] level (Dither solid colors off).
    Snapped,
    /// In the ordered pattern of [`ordered_level`] (ActionScript 2.0, Dither solid colors).
    Ordered,
    /// Diffused with everything else (ActionScript 3.0 documents).
    Diffused,
}

/// The nearest web level (the background's index).
pub(crate) fn nearest(v: i32) -> u8 {
    ((v.clamp(0, 255) * 2 + 51) / 102 * 51) as u8
}

/// GIF LZW (`min` bits), in legacy 5.5's 254-byte sub-blocks.
pub fn lzw(min: u8, idx: &[u8]) -> Vec<u8> {
    use std::collections::HashMap;
    let clear = 1u32 << min;
    let eoi = clear + 1;
    let mut size = u32::from(min) + 1;
    let mut next = eoi + 1;
    let mut dict: HashMap<(u32, u8), u32> = HashMap::new();
    let (mut acc, mut nb) = (0u64, 0u32);
    let mut bytes = Vec::new();
    let emit = |c: u32, size: u32, acc: &mut u64, nb: &mut u32, bytes: &mut Vec<u8>| {
        *acc |= u64::from(c) << *nb;
        *nb += size;
        while *nb >= 8 {
            bytes.push(*acc as u8);
            *acc >>= 8;
            *nb -= 8;
        }
    };
    emit(clear, size, &mut acc, &mut nb, &mut bytes);
    let mut w: Option<u32> = None;
    for &k in idx {
        let Some(cur) = w else {
            w = Some(u32::from(k));
            continue;
        };
        if let Some(&c) = dict.get(&(cur, k)) {
            w = Some(c);
            continue;
        }
        emit(cur, size, &mut acc, &mut nb, &mut bytes);
        if next < 4096 {
            dict.insert((cur, k), next);
            next += 1;
            if next > (1 << size) && size < 12 {
                size += 1;
            }
        } else {
            emit(clear, size, &mut acc, &mut nb, &mut bytes);
            size = u32::from(min) + 1;
            dict.clear();
            next = eoi + 1;
        }
        w = Some(u32::from(k));
    }
    if let Some(cur) = w {
        emit(cur, size, &mut acc, &mut nb, &mut bytes);
    }
    emit(eoi, size, &mut acc, &mut nb, &mut bytes);
    if nb > 0 {
        bytes.push(acc as u8);
    }
    let mut out = vec![min];
    for c in bytes.chunks(254) {
        out.push(c.len() as u8);
        out.extend(c);
    }
    out.push(0);
    out
}

/// The opaque RGB pixels of frame `f` of scene `sc`.
fn rgb_frame(r: &mut Renderer, v: &View, sc: usize, f: u32) -> Vec<[u8; 3]> {
    r.render(&TimelineRef::Scene(sc), f, v)
        .argb
        .iter()
        .map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect()
}

/// Legacy 5.5's inverse colour table for `pal` (Color QuickDraw's, at 4 bits a channel): for each
/// cell `(r >> 4, g >> 4, b >> 4)`, the palette entry nearest the cell's colour with each 4-bit
/// value widened to 8 (`v * 17`), by the sum of the channel differences, the first on a tie (every
/// cell measured, for Web 216 and for the Mac system palette).
pub(crate) fn inverse_table(pal: &[[u8; 3]]) -> Vec<u8> {
    let mut t = Vec::with_capacity(4096);
    for r in 0..16i32 {
        for g in 0..16i32 {
            for b in 0..16i32 {
                let cell = [r * 17, g * 17, b * 17];
                let best = (0..pal.len())
                    .min_by_key(|&j| {
                        (0..3)
                            .map(|c| (cell[c] - i32::from(pal[j][c])).abs())
                            .sum::<i32>()
                    })
                    .unwrap_or(0);
                t.push(best as u8);
            }
        }
    }
    t
}

/// Legacy 5.5's dither (Color QuickDraw's): pixel indices into `pal`. Rows alternate direction,
/// left to right first. Each channel's value (source plus carried error, clamped to 0–255) picks
/// the colour through `itab`; its error (clamped value less the colour's) goes half to the next
/// pixel in the row (`e >> 1`) and the rest to the pixel below.
/// Reproduces every pixel of legacy 5.5's static GIFs and 8-bit PNGs in the probes.
pub(crate) fn dither(px: &[[u8; 3]], w: usize, h: usize, pal: &[[u8; 3]], itab: &[u8]) -> Vec<u8> {
    dither_masked(px, None, None, w, h, pal, itab)
}

/// [`dither`], except the pixels `solid` marks: each takes the web colour nearest to it
/// channel by channel and neither takes nor passes on error (`pal` must be Web 216 then).
fn dither_masked(
    px: &[[u8; 3]],
    solid: Option<&[bool]>,
    ordered: Option<&[bool]>,
    w: usize,
    h: usize,
    pal: &[[u8; 3]],
    itab: &[u8],
) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    // Error carried along the row, and into the next row (by column).
    let mut below = vec![[0i32; 3]; w];
    for y in 0..h {
        let mut along = [0i32; 3];
        let rev = y % 2 == 1;
        for k in 0..w {
            let x = if rev { w - 1 - k } else { k };
            let i = y * w + x;
            if solid.is_some_and(|s| s[i]) {
                let [r, g, b] = if ordered.is_some_and(|o| o[i]) {
                    px[i].map(|c| ordered_level(c, x, y))
                } else {
                    px[i].map(|c| snap(c.into()))
                };
                out[i] = web_index(r, g, b);
                along = [0; 3];
                below[x] = [0; 3];
                continue;
            }
            let mut v = [0i32; 3];
            for c in 0..3 {
                v[c] = (i32::from(px[i][c]) + along[c] + below[x][c]).clamp(0, 255);
            }
            let p = itab
                [((v[0] as usize >> 4) << 8) | ((v[1] as usize >> 4) << 4) | (v[2] as usize >> 4)];
            out[i] = p;
            for c in 0..3 {
                let e = v[c] - i32::from(pal[usize::from(p)][c]);
                along[c] = e >> 1;
                below[x][c] = e - (e >> 1);
            }
        }
    }
    out
}

/// The Web 216 palette in web-index order (red fastest).
fn web_palette() -> &'static ([[u8; 3]; 216], Vec<u8>) {
    static WEB: std::sync::OnceLock<([[u8; 3]; 216], Vec<u8>)> = std::sync::OnceLock::new();
    WEB.get_or_init(|| {
        let pal: [[u8; 3]; 216] = std::array::from_fn(|i| web_color(i as u8));
        let t = inverse_table(&pal);
        (pal, t)
    })
}

/// Frame `f` of `tl` in Web 216 indices: dithered, opaque solid fills as `solids` says
/// (Publish ignores Export GIF's Dither solid colors).
pub(crate) fn web_dithered(
    r: &mut Renderer,
    tl: &TimelineRef,
    f: u32,
    v: &View,
    solids: Solids,
) -> Vec<u8> {
    let (w, h) = (v.width as usize, v.height as usize);
    let rgb = |r: &mut Renderer, v: &View| -> Vec<[u8; 3]> {
        r.render(tl, f, v)
            .argb
            .iter()
            .map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect()
    };
    let px = rgb(r, v);
    let (pal, t) = web_palette();
    if solids == Solids::Diffused {
        return dither(&px, w, h, pal, t);
    }
    r.fill_mask = true;
    let mut mv = *v;
    // The stage blue: solid fills black, the rest white. The stage counts as solid, but the ordered
    // dither leaves it snapped (a1.gif).
    mv.background = ide_render::Rgba::new(0, 0, 255, 255);
    let mask = rgb(r, &mv);
    r.fill_mask = false;
    let solid: Vec<bool> = mask.iter().map(|p| p[1] < 128).collect();
    let ordered: Option<Vec<bool>> = (solids == Solids::Ordered)
        .then(|| mask.iter().map(|p| p[1] < 128 && p[2] < 128).collect());
    dither_masked(&px, Some(&solid), ordered.as_deref(), w, h, pal, t)
}

pub(crate) fn web_color(i: u8) -> [u8; 3] {
    [(i % 6) * 51, (i / 6 % 6) * 51, (i / 36) * 51]
}

/// The logical screen descriptor's flags for a global table of `n` (a power of two) entries.
pub(crate) fn screen_flags(n: usize) -> u8 {
    let bits = n.trailing_zeros().max(1) as u8; // log2
    // 2 × (bits − 1) in the 3-bit field, wrapping: 4 → 2, 8 → 4, 16 → 6, 64 → 2, 256 → 6, as legacy
    // 5.5 writes it.
    let res = (2 * (bits - 1)) & 7;
    0x80 | (res << 4) | (bits - 1)
}

/// The GIF legacy 5.5 publishes: static (the still frame, Web 216, diffused) or animated.
pub fn gif(
    doc: &Arc<Document>,
    fonts: Option<&Arc<ide_render::fonts::FontDb>>,
    s: &ImageSettings,
) -> Vec<u8> {
    let v = view(doc, s.gif.size, false);
    let (w, h) = (v.width as usize, v.height as usize);
    let mut r = renderer(doc, fonts);
    let bg = {
        let c = doc.dom.background_color().trim_start_matches('#');
        let n = u32::from_str_radix(c, 16).unwrap_or(0xFFFFFF);
        [(n >> 16) as u8, (n >> 8) as u8, n as u8]
    };
    let mut out = b"GIF89a".to_vec();
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    // The animation's frames: `#First` to `#Last` of the first scene.
    let scene = doc.scenes().next();
    let count = scene.map_or(1, |t| t.frame_count().max(1));
    let first = scene
        .and_then(|t| labelled(t, "#First"))
        .unwrap_or(0)
        .min(count - 1);
    let last = scene
        .and_then(|t| labelled(t, "#Last"))
        .unwrap_or(count - 1)
        .clamp(first, count - 1);
    let frames = last - first + 1;
    if !s.gif_animated {
        let (sc, f) = still_frame(doc);
        // Solid fills in their nearest web colours, the rest (gradients, bitmaps) dithered:
        // Export GIF's Dither solid colors off.
        let solids = if s.as3 {
            Solids::Diffused
        } else {
            Solids::Snapped
        };
        let idx = web_dithered(&mut r, &TimelineRef::Scene(sc), f, &v, solids);
        if s.gif_options != GifOptions::default() {
            let clear = s
                .gif_options
                .transparent
                .then(|| stage_pixels(&mut r, &TimelineRef::Scene(sc), f, &v));
            return still_gif(&idx, clear.as_deref(), (w, h), bg, &s.gif_options);
        }
        out.push(screen_flags(256));
        out.push(web_index(
            nearest(bg[0].into()),
            nearest(bg[1].into()),
            nearest(bg[2].into()),
        ));
        out.push(0);
        for i in 0..256u16 {
            if i < 216 {
                out.extend(web_color(i as u8));
            } else {
                out.extend([0, 0, 0]);
            }
        }
        out.extend([0x2C, 0, 0, 0, 0]);
        out.extend((w as u16).to_le_bytes());
        out.extend((h as u16).to_le_bytes());
        out.push(0);
        out.extend(lzw(8, &idx));
        out.push(0x3B);
        return out;
    }
    // Animated: each frame snapped to the web colours. Legacy 5.5 calls a GIF with frames 87a.
    if frames > 1 {
        out[..6].copy_from_slice(b"GIF87a");
    }
    let snapped: Vec<Vec<u8>> = (first..=last)
        .map(|f| {
            rgb_frame(&mut r, &v, 0, f)
                .iter()
                .map(|p| web_index(snap(p[0].into()), snap(p[1].into()), snap(p[2].into())))
                .collect()
        })
        .collect();
    let mut used: Vec<u8> = snapped.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    let animated = frames > 1;
    let mut palette: Vec<[u8; 3]> = used.iter().map(|&i| web_color(i)).collect();
    let transparent = palette.len() as u8;
    if animated {
        palette.push(bg);
    }
    let n = palette.len().next_power_of_two().max(2);
    if !animated {
        // Legacy 5.5's single-frame table had its padding first (unverified beyond one probe).
        while palette.len() < n {
            palette.insert(0, [0, 0, 0]);
        }
    }
    palette.resize(n, [0, 0, 0]);
    let index_of = |web: u8| -> u8 {
        let c = web_color(web);
        palette.iter().position(|p| *p == c).unwrap_or(0) as u8
    };
    let min = (n.trailing_zeros() as u8).max(2);
    out.push(screen_flags(n));
    let bg_web = web_index(snap(bg[0].into()), snap(bg[1].into()), snap(bg[2].into()));
    out.push(index_of(bg_web));
    out.push(0);
    for p in &palette {
        out.extend(p);
    }
    if !animated {
        let idx: Vec<u8> = snapped[0].iter().map(|&i| index_of(i)).collect();
        out.extend([0x2C, 0, 0, 0, 0]);
        out.extend((w as u16).to_le_bytes());
        out.extend((h as u16).to_le_bytes());
        out.push(0);
        out.extend(lzw(min, &idx));
        out.push(0x3B);
        return out;
    }
    let count: u16 = if s.gif_loop {
        0
    } else {
        s.gif_repeat.saturating_sub(1).min(65535) as u16
    };
    out.extend([0x21, 0xFF, 11]);
    out.extend(b"NETSCAPE2.0");
    out.extend([3, 1]);
    out.extend(count.to_le_bytes());
    out.push(0);
    let fps = doc.dom.frame_rate().max(0.01);
    let tick = (100.0 / fps).round() as u16;
    // Frames, a repeated one adding its time to the one before.
    let mut shown: Vec<(usize, u16)> = Vec::new();
    for (f, px) in snapped.iter().enumerate() {
        match shown.last_mut() {
            Some((k, d)) if snapped[*k] == *px => *d += tick,
            _ => shown.push((f, tick)),
        }
    }
    let mut before: Option<&Vec<u8>> = None;
    for (f, delay) in shown {
        let px = &snapped[f];
        let (x0, y0, x1, y1) = match before {
            None => (0, 0, w, h),
            Some(b) => {
                let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
                for y in 0..h {
                    for x in 0..w {
                        if b[y * w + x] != px[y * w + x] {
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
            }
        };
        out.extend([0x21, 0xF9, 4, (1 << 2) | 1]);
        out.extend(delay.to_le_bytes());
        out.extend([transparent, 0]);
        out.push(0x2C);
        for v in [x0, y0, x1 - x0, y1 - y0] {
            out.extend((v as u16).to_le_bytes());
        }
        out.push(0);
        // Unchanged pixels are transparent, except those of the background's colour in a row where
        // some pixel became the background's colour (those take the colour's own index).
        let mut idx = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            let to_bg = before.is_some_and(|b| {
                (x0..x1).any(|x| b[y * w + x] != px[y * w + x] && px[y * w + x] == bg_web)
            });
            for x in x0..x1 {
                let i = y * w + x;
                idx.push(match before {
                    Some(b) if b[i] == px[i] && (!to_bg || px[i] != bg_web) => transparent,
                    _ => index_of(px[i]),
                });
            }
        }
        out.extend(lzw(min, &idx));
        before = Some(px);
    }
    out.push(0x3B);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_levels() {
        assert_eq!(snap(18), 0);
        assert_eq!(snap(52), 51);
        assert_eq!(snap(86), 102);
        assert_eq!(snap(76), 51);
        assert_eq!(snap(186), 153);
        assert_eq!(snap(254), 255);
        assert_eq!(snap(32), 51);
        assert_eq!(snap(31), 0);
        assert_eq!(snap(128), 153);
        assert_eq!(snap(191), 153);
        assert_eq!(snap(192), 204);
        assert_eq!(snap(240), 255);
        assert_eq!(web_index(255, 255, 255), 215);
        assert_eq!(web_index(51, 102, 153), 121);
        assert_eq!(screen_flags(256), 0xE7);
        assert_eq!(screen_flags(8), 0xC2);
        assert_eq!(screen_flags(4), 0xA1);
    }
}
