//! GIF and BMP for File ▸ Import: a GIF as a lossless palette bitmap, each frame of an animated one
//! its own; a BMP as a lossless bitmap with Photo compression (palette and 16-bit ones as such
//! bitmaps).
//!
//! TIFF: a lossless bitmap like a PNG; RGB, CMYK, CIELab and grey-with-alpha files as 32-bit
//! bitmaps, palette and greyscale ones as palette bitmaps (the TIFF's colour map; grey levels: 2,
//! 4, 16 or 256 entries by bit depth). SplashCraft reads more than legacy 5.5 (Deflate, JPEG, float
//! and integer samples, CIELab). Legacy 5.5 imports TIFF from its Import dialogs only: JSFL
//! `document.importFile` silently skips it.

/// A decoded picture, as it is stored.
#[derive(Debug, Clone, PartialEq)]
pub enum Picture {
    /// Straight-alpha `R G B A` pixels.
    Rgba { w: u32, h: u32, rgba: Vec<u8> },
    /// Palette entries as premultiplied `A R G B` (transparent ones all zeros), indices.
    Palette {
        w: u32,
        h: u32,
        palette: Vec<[u8; 4]>,
        indices: Vec<u8>,
        /// Bits a pixel it is stored with: 1, 4 or 8.
        bits: u8,
        alpha: bool,
    },
    /// Opaque pixels, five bits each of red, green and blue.
    Rgb555 { w: u32, h: u32, px: Vec<u16> },
}

impl Picture {
    pub fn size(&self) -> (u32, u32) {
        match self {
            Picture::Rgba { w, h, .. }
            | Picture::Palette { w, h, .. }
            | Picture::Rgb555 { w, h, .. } => (*w, *h),
        }
    }

    /// Its `bin/*.dat` file.
    pub fn dat(&self) -> Vec<u8> {
        match self {
            Picture::Rgba { w, h, rgba } => {
                ide_xfl::bitmap::encode_lossless(*w as u16, *h as u16, rgba)
            }
            Picture::Palette {
                w,
                h,
                palette,
                indices,
                bits,
                alpha,
            } => ide_xfl::bitmap::encode_palette(
                *w as u16, *h as u16, *bits, palette, indices, *alpha,
            ),
            Picture::Rgb555 { w, h, px } => ide_xfl::bitmap::encode_555(*w as u16, *h as u16, px),
        }
    }
}

/// A GIF's frames, each with its delay in hundredths of a second, as legacy 5.5 makes pictures of
/// them, which isn't always what a browser shows:
///
/// - Frames with the file's palette are drawn over the picture before, whatever that frame's
///   disposal says; it is the frame's own disposal 2 that clears the picture, before the frame
///   is drawn. They all have the first frame's transparent index, or none.
/// - A frame with a palette of its own starts from an empty picture, its transparent index its
///   own, else the last one a frame had.
/// - Empty is the transparent index (the last one a frame had), else the background's.
pub fn gif(bytes: &[u8]) -> Result<Vec<(Picture, u16)>, String> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::Indexed);
    let mut d = opts
        .read_info(std::io::Cursor::new(bytes))
        .map_err(|e| e.to_string())?;
    let (w, h) = (u32::from(d.width()), u32::from(d.height()));
    let global = d.global_palette().map(<[u8]>::to_vec);
    let background = d.bg_color().map_or(0, |i| i as u8);
    let n = w as usize * h as usize;
    // The picture frames with the file's palette are drawn on.
    let mut shared: Option<Vec<u8>> = None;
    // The last transparent index a frame had, and the first frame's.
    let (mut last, mut first) = (None, None);
    let mut out = Vec::new();
    while let Some(f) = d.read_next_frame().map_err(|e| e.to_string())? {
        let trans = f.transparent;
        last = trans.or(last);
        if out.is_empty() {
            first = trans;
        }
        let local = f.palette.is_some();
        let empty = || vec![last.unwrap_or(background); n];
        let mut canvas = match shared.take() {
            Some(c) if !local && f.dispose != gif::DisposalMethod::Background => c,
            before => {
                if local {
                    shared = before;
                }
                empty()
            }
        };
        for (y, line) in f.buffer.chunks(usize::from(f.width).max(1)).enumerate() {
            for (x, &i) in line.iter().enumerate() {
                let (cx, cy) = (usize::from(f.left) + x, usize::from(f.top) + y);
                if cx < w as usize && cy < h as usize && Some(i) != trans {
                    canvas[cy * w as usize + cx] = i;
                }
            }
        }
        let clear = if local { last } else { first };
        let rgb = f.palette.as_ref().or(global.as_ref());
        let palette: Vec<[u8; 4]> = rgb
            .map_or(&[][..], Vec::as_slice)
            .chunks(3)
            .enumerate()
            .map(|(k, c)| {
                if Some(k as u8) == clear {
                    [0, 0, 0, 0]
                } else {
                    let at = |i: usize| c.get(i).copied().unwrap_or(0);
                    [255, at(0), at(1), at(2)]
                }
            })
            .collect();
        if !local || shared.is_none() {
            shared = Some(canvas.clone());
        }
        out.push((
            Picture::Palette {
                w,
                h,
                palette,
                indices: canvas,
                bits: 8,
                alpha: clear.is_some(),
            },
            f.delay,
        ));
    }
    if out.is_empty() {
        return Err("no frames".into());
    }
    Ok(out)
}

/// A BMP: 1, 4 or 8 bits with a palette, run-length encoded or not; 16 bits; 24 bits; 32 bits, the
/// fourth byte its alpha unless it is 0 all over (legacy 5.5 then takes the picture as opaque).
/// Headers from OS/2's to version 5. SplashCraft also reads rows stored top first, which legacy 5.5
/// doesn't, and colours at the places the file's masks say, where legacy 5.5 takes 16 bits as 5-5-5
/// and 32 bits as 8-8-8 whatever they are.
pub fn bmp(b: &[u8]) -> Result<Picture, String> {
    let u16le = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let u32le = |i: usize| {
        b.get(i..i + 4)
            .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
    let bad = || "not a BMP the importer reads".to_string();
    if !b.starts_with(b"BM") {
        return Err(bad());
    }
    let off = u32le(10).ok_or_else(bad)? as usize;
    let dib = u32le(14).ok_or_else(bad)? as usize;
    // OS/2's first header has sizes of 16 bits, and palette entries of three bytes.
    let os2 = dib == 12;
    let (w, hh, bpp, comp, used) = if os2 {
        let v = |i| u16le(i).ok_or_else(bad);
        (i32::from(v(18)?), i32::from(v(20)?), v(24)?, 0, 0)
    } else {
        let v = |i| u32le(i).ok_or_else(bad);
        (
            v(18)? as i32,
            v(22)? as i32,
            u16le(28).ok_or_else(bad)?,
            v(30)?,
            v(46)? as usize,
        )
    };
    if w <= 0 || hh == 0 || dib > b.len() {
        return Err(bad());
    }
    let (w, h) = (w as u32, hh.unsigned_abs());
    // No picture larger than this is taken in; nothing is allocated for one.
    if w > 0xFFFF || h > 0xFFFF {
        return Err(bad());
    }
    let top_down = hh < 0;
    let n = w as usize * h as usize;
    let row = (w as usize * usize::from(bpp)).div_ceil(32) * 4;
    let line = |y: usize| -> Option<&[u8]> {
        let r = if top_down { y } else { h as usize - 1 - y };
        b.get(off.checked_add(r * row)?..off + r * row + row)
    };
    match (bpp, comp) {
        (1 | 4 | 8, 0) | (8, 1) | (4, 2) => {
            let (pal, entry) = (14 + dib, if os2 { 3 } else { 4 });
            let count = match used {
                0 => 1usize << bpp,
                n => n.min(1 << bpp),
            };
            let palette: Vec<[u8; 4]> = (0..count)
                .map(|k| {
                    let at = pal + k * entry;
                    let e = b.get(at..at + 3).filter(|_| at + 3 <= off);
                    let e = e.unwrap_or(&[0, 0, 0]);
                    [255, e[2], e[1], e[0]]
                })
                .collect();
            let indices = if comp == 0 {
                let mut v = Vec::new();
                for y in 0..h as usize {
                    v.extend(unpack(line(y).ok_or_else(bad)?, w, 1, bpp as u8));
                }
                v
            } else {
                if top_down {
                    return Err(bad());
                }
                runs(b.get(off..).ok_or_else(bad)?, w as usize, h as usize, bpp)
            };
            Ok(Picture::Palette {
                w,
                h,
                palette,
                indices,
                bits: bpp as u8,
                alpha: false,
            })
        }
        (24, 0) => {
            let mut rgba = Vec::new();
            for y in 0..h as usize {
                let l = line(y).ok_or_else(bad)?;
                rgba.extend(
                    l.as_chunks::<3>()
                        .0
                        .iter()
                        .take(w as usize)
                        .flat_map(|p| [p[2], p[1], p[0], 255]),
                );
            }
            Ok(Picture::Rgba { w, h, rgba })
        }
        (16 | 32, 0 | 3 | 6) => {
            // The masks follow a 40-byte header, or are in a longer one.
            let mask = |k: usize| u32le(54 + 4 * k).ok_or_else(bad);
            let masks = match (bpp, comp) {
                (16, 0) => [0x7C00, 0x3E0, 0x1F, 0],
                (_, 0) => [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000],
                _ => {
                    let rgb = [mask(0)?, mask(1)?, mask(2)?];
                    let a = if comp == 6 || dib >= 56 {
                        mask(3)?
                    } else if bpp == 32 && rgb == [0xFF_0000, 0xFF00, 0xFF] {
                        0xFF00_0000
                    } else {
                        0
                    };
                    [rgb[0], rgb[1], rgb[2], a]
                }
            };
            let mut px = Vec::new();
            for y in 0..h as usize {
                let l = line(y).ok_or_else(bad)?;
                if bpp == 16 {
                    let l = l.as_chunks::<2>().0.iter().take(w as usize);
                    px.extend(l.map(|p| u32::from(u16::from_le_bytes(*p))));
                } else {
                    px.extend(l.as_chunks::<4>().0.iter().map(|p| u32::from_le_bytes(*p)));
                }
            }
            if masks == [0x7C00, 0x3E0, 0x1F, 0] {
                let px = px.iter().map(|&v| v as u16 & 0x7FFF).collect();
                return Ok(Picture::Rgb555 { w, h, px });
            }
            let alpha = masks[3] != 0 && px.iter().any(|v| v & masks[3] != 0);
            let mut rgba = Vec::with_capacity(n * 4);
            for &v in &px {
                rgba.extend([0, 1, 2].map(|k| masked(v, masks[k])));
                rgba.push(if alpha { masked(v, masks[3]) } else { 255 });
            }
            Ok(Picture::Rgba { w, h, rgba })
        }
        _ => Err(bad()),
    }
}

/// The bits of `v` at `mask` as a byte.
fn masked(v: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let top = u64::from(mask >> shift);
    (u64::from((v & mask) >> shift) * 255 / top) as u8
}

/// A BMP's run-length encoded indices, of 4 or 8 bits, one a byte, the top row first. Pixels
/// the file skips are index 0.
fn runs(d: &[u8], w: usize, h: usize, bpp: u16) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    let (mut x, mut y, mut p) = (0usize, 0usize, 0usize);
    let mut put = |x: &mut usize, y: usize, i: u8| {
        if *x < w && y < h {
            out[(h - 1 - y) * w + *x] = i;
        }
        *x += 1;
    };
    // Index `k` of a run or stretch: 4-bit ones come two a byte, the high bits first.
    let index = |b: u8, k: usize| match (bpp, k % 2) {
        (4, 0) => b >> 4,
        (4, _) => b & 15,
        _ => b,
    };
    while let Some(&[count, v]) = d.get(p..).and_then(|r| r.first_chunk::<2>()) {
        p += 2;
        match (count, v) {
            (0, 0) => (x, y) = (0, y + 1),
            (0, 1) => break,
            (0, 2) => {
                let Some(&[dx, dy]) = d.get(p..).and_then(|r| r.first_chunk::<2>()) else {
                    break;
                };
                p += 2;
                x += usize::from(dx);
                y += usize::from(dy);
            }
            (0, n) => {
                let n = usize::from(n);
                let bytes = if bpp == 4 { n.div_ceil(2) } else { n };
                let Some(s) = d.get(p..p + bytes) else { break };
                for k in 0..n {
                    put(&mut x, y, index(s[if bpp == 4 { k / 2 } else { k }], k));
                }
                p += bytes.next_multiple_of(2);
            }
            (n, v) => {
                for k in 0..usize::from(n) {
                    put(&mut x, y, index(v, k));
                }
            }
        }
    }
    out
}

/// A TIFF's first image. Reads what legacy 5.5 reads and more: bilevel to 16-bit grey, palette, RGB
/// and CMYK with or without alpha, CIELab, planar or chunky, float and integer samples,
/// uncompressed, PackBits, LZW, Deflate, JPEG, CCITT Group 3 and 4.
pub fn tiff(bytes: &[u8]) -> Result<Picture, String> {
    use tiff::ColorType as C;
    use tiff::decoder::{Decoder, DecodingResult};
    use tiff::tags::Tag;
    let mut d = Decoder::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let tag = |d: &mut Decoder<_>, t: Tag| d.find_tag_unsigned::<u16>(t).ok().flatten();
    let photometric = tag(&mut d, Tag::PhotometricInterpretation);
    // CCITT Group 3: the tiff crate reads Group 4 only.
    if tag(&mut d, Tag::Compression) == Some(3) {
        return fax3(&mut d, photometric == Some(0));
    }
    let planar = tag(&mut d, Tag::PlanarConfiguration) == Some(2);
    // ExtraSamples 1: associated (premultiplied) alpha.
    let extra = tag(&mut d, Tag::ExtraSamples);
    let associated = extra == Some(1);
    let spp = tag(&mut d, Tag::SamplesPerPixel).unwrap_or(1);
    // The tiff crate reads no palette or CIELab images: read their samples as grey or RGB.
    // An RGB image's unspecified fourth sample is alpha, as legacy 5.5 takes it; the tiff crate
    // would drop it.
    let mut map = None;
    let patch = match photometric {
        Some(3) => {
            map = Some(
                d.get_tag_u16_vec(Tag::ColorMap)
                    .map_err(|e| e.to_string())?,
            );
            Some((262, 1))
        }
        Some(8) => Some((262, 2)),
        Some(2) if spp == 4 && extra == Some(0) => Some((338, 2)),
        _ => None,
    };
    let patched;
    if let Some((t, v)) = patch {
        patched = with_short(bytes, t, v).ok_or("TIFF image the importer doesn't read")?;
        d = Decoder::new(std::io::Cursor::new(&patched[..])).map_err(|e| e.to_string())?;
    }
    let lab = matches!(photometric, Some(8 | 9));
    let (w, h) = d.dimensions().map_err(|e| e.to_string())?;
    let color = d.colortype().map_err(|e| e.to_string())?;
    let n = (w * h) as usize;
    let mut result = DecodingResult::U8(Vec::new());
    d.read_image_to_buffer(&mut result)
        .map_err(|e| e.to_string())?;
    // Samples as 8 bits: unsigned integers by their top bits, signed ones from 0 up, floats
    // from 0 to 1. CIELab's a* and b* are signed bytes.
    let mut px: Vec<u8> = match result {
        DecodingResult::U8(v) => v,
        DecodingResult::U16(v) => v.iter().map(|x| (x >> 8) as u8).collect(),
        DecodingResult::U32(v) => v.iter().map(|x| (x >> 24) as u8).collect(),
        DecodingResult::U64(v) => v.iter().map(|x| (x >> 56) as u8).collect(),
        DecodingResult::I8(v) => v.iter().map(|x| (x.max(&0) * 2) as u8).collect(),
        DecodingResult::I16(v) => v.iter().map(|x| (x.max(&0) >> 7) as u8).collect(),
        DecodingResult::I32(v) => v.iter().map(|x| (x.max(&0) >> 23) as u8).collect(),
        DecodingResult::I64(v) => v.iter().map(|x| (x.max(&0) >> 55) as u8).collect(),
        DecodingResult::F16(v) => v.iter().map(|x| unit(f64::from(x.to_f32()))).collect(),
        DecodingResult::F32(v) => v.iter().map(|x| unit(f64::from(*x))).collect(),
        DecodingResult::F64(v) => v.iter().map(|x| unit(*x)).collect(),
    };
    let channels = match color {
        C::Gray(_) | C::Palette(_) => 1,
        C::GrayA(_) => 2,
        C::RGB(_) | C::YCbCr(_) | C::Lab(_) => 3,
        C::RGBA(_) | C::CMYK(_) => 4,
        C::CMYKA(_) => 5,
        C::Multiband { num_samples, .. } => usize::from(num_samples),
        other => return Err(format!("TIFF colour type {other:?} isn't read")),
    };
    // Planar images come plane after plane: interleave them.
    if planar && channels > 1 && px.len() >= n * channels {
        px = (0..n * channels)
            .map(|i| px[(i % channels) * n + i / channels])
            .collect();
    }
    if px.len() < n * channels && !matches!(color, C::Gray(1 | 2 | 4) | C::Palette(_)) {
        return Err("TIFF image data shorter than its size".into());
    }
    // Each pixel as straight-alpha RGBA.
    let rgba = |f: &dyn Fn(&[u8]) -> [u8; 4]| -> Picture {
        let mut rgba: Vec<u8> = px.chunks(channels).take(n).flat_map(f).collect();
        if associated {
            for p in rgba.chunks_mut(4) {
                let a = u32::from(p[3]);
                if a > 0 && a < 255 {
                    for c in &mut p[..3] {
                        *c = (u32::from(*c) * 255 / a).min(255) as u8;
                    }
                }
            }
        }
        Picture::Rgba { w, h, rgba }
    };
    let grey = |bits: u8| -> Picture {
        if bits >= 8 {
            return grey_palette(w, h, 8, px[..n.min(px.len())].to_vec());
        }
        // 1, 2 or 4 bits a sample come packed: spread them to one a pixel.
        grey_palette(w, h, bits, unpack(&px, w, h, bits))
    };
    let cmyk = |p: &[u8]| -> [u8; 3] {
        let k = 255 - u32::from(p[3]);
        let c = |v: u8| ((255 - u32::from(v)) * k / 255) as u8;
        [c(p[0]), c(p[1]), c(p[2])]
    };
    Ok(match color {
        _ if lab => rgba(&|p| {
            // CIELab (8): a* and b* signed; ICCLab (9): offset by 128.
            let ab = |v: u8| {
                if photometric == Some(8) {
                    f64::from(v as i8)
                } else {
                    f64::from(v) - 128.0
                }
            };
            let [r, g, b] = lab_to_srgb(f64::from(p[0]) * 100.0 / 255.0, ab(p[1]), ab(p[2]));
            [r, g, b, p.get(3).copied().unwrap_or(255)]
        }),
        C::RGB(_) | C::YCbCr(_) => rgba(&|p| [p[0], p[1], p[2], 255]),
        // Extra samples past alpha (Multiband) are ignored.
        C::RGBA(_) => rgba(&|p| [p[0], p[1], p[2], p[3]]),
        C::Multiband { num_samples, .. } if num_samples > 4 && photometric == Some(2) => {
            rgba(&|p| [p[0], p[1], p[2], p[3]])
        }
        C::CMYK(_) => rgba(&|p| {
            let [r, g, b] = cmyk(p);
            [r, g, b, 255]
        }),
        C::CMYKA(_) => rgba(&|p| {
            let [r, g, b] = cmyk(p);
            [r, g, b, p[4]]
        }),
        C::GrayA(_) | C::Multiband { .. } if channels >= 2 => rgba(&|p| [p[0], p[0], p[0], p[1]]),
        C::Gray(b @ (1 | 2 | 4)) if map.is_none() => grey(b),
        // Deeper grey becomes 8-bit grey, as legacy 5.5 imports 16-bit grey.
        C::Gray(_) | C::Multiband { .. } if map.is_none() => grey(8),
        C::Gray(b) => {
            // The colour map: red, then green, then blue, 16 bits each.
            let map = map.unwrap_or_default();
            let k = map.len() / 3;
            let palette = (0..256usize)
                .map(|i| {
                    if i < k {
                        let c = |o: usize| (map[o * k + i] >> 8) as u8;
                        [255, c(0), c(1), c(2)]
                    } else {
                        [255, 0, 0, 0]
                    }
                })
                .collect();
            let indices = if b >= 8 {
                px[..n.min(px.len())].to_vec()
            } else {
                unpack(&px, w, h, b)
            };
            Picture::Palette {
                w,
                h,
                palette,
                indices,
                bits: 8,
                alpha: false,
            }
        }
        other => return Err(format!("TIFF colour type {other:?} isn't read")),
    })
}

/// A sample from 0 to 1 as a byte.
fn unit(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// CIE L*a*b* (D50, as TIFF has it) to sRGB (D65, Bradford-adapted).
fn lab_to_srgb(l: f64, a: f64, b: f64) -> [u8; 3] {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |t: f64| {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0)
        }
    };
    let (x, y, z) = (0.9642 * inv(fx), inv(fy), 0.8249 * inv(fz));
    // XYZ (D50) to linear sRGB, Bradford adaptation folded in.
    let r = 3.1338561 * x - 1.6168667 * y - 0.4906146 * z;
    let g = -0.9787684 * x + 1.9161415 * y + 0.0334540 * z;
    let bl = 0.0719453 * x - 0.2289914 * y + 1.4052427 * z;
    let gamma = |c: f64| {
        let c = c.clamp(0.0, 1.0);
        let v = if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    };
    [gamma(r), gamma(g), gamma(bl)]
}

/// A CCITT Group 3 (T.4, one-dimensional) bilevel image, through the `fax` crate.
fn fax3<R: std::io::Read + std::io::Seek>(
    d: &mut tiff::decoder::Decoder<R>,
    white_is_zero: bool,
) -> Result<Picture, String> {
    use tiff::tags::Tag;
    let (w, h) = d.dimensions().map_err(|e| e.to_string())?;
    let t4 = d
        .find_tag_unsigned::<u32>(Tag::Unknown(292))
        .ok()
        .flatten()
        .unwrap_or(0);
    if t4 & 1 != 0 {
        return Err("TIFF two-dimensional Group 3 data the importer doesn't read".into());
    }
    let offsets = d
        .get_tag_u64_vec(Tag::StripOffsets)
        .map_err(|e| e.to_string())?;
    let counts = d
        .get_tag_u64_vec(Tag::StripByteCounts)
        .map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    {
        let r = d.inner();
        for (&o, &c) in offsets.iter().zip(&counts) {
            let mut buf = vec![0; c as usize];
            r.seek(std::io::SeekFrom::Start(o))
                .map_err(|e| e.to_string())?;
            r.read_exact(&mut buf).map_err(|e| e.to_string())?;
            data.extend(buf);
        }
    }
    let width = u16::try_from(w).map_err(|_| "TIFF fax image too wide")?;
    let mut samples = Vec::with_capacity((w * h) as usize);
    fax::decoder::decode_g3(data.into_iter(), |line| {
        if samples.len() < (w * h) as usize {
            // Fax white is 0 in the file: white when WhiteIsZero, else black.
            samples.extend(fax::decoder::pels(line, width).map(|c| {
                let white = c == fax::Color::White;
                if white == white_is_zero { 255u8 } else { 0 }
            }));
        }
    });
    samples.resize((w * h) as usize, 255);
    Ok(grey_palette(
        w,
        h,
        1,
        samples.into_iter().map(|g| u8::from(g != 0)).collect(),
    ))
}

/// Grey levels of `bits` bits (0 black) as legacy 5.5 imports them: 1 bit, a palette of black and
/// white; 2 and 4 bits, 4 and 16 entries running from white; 8 bits (and deeper, cut to 8), 256
/// entries from white (entry i is 255 − i).
fn grey_palette(w: u32, h: u32, bits: u8, levels: Vec<u8>) -> Picture {
    let top = (1u32 << bits) - 1;
    let (palette, indices) = if bits == 1 {
        (vec![[255, 0, 0, 0], [255, 255, 255, 255]], levels)
    } else {
        let palette = (0..=top)
            .map(|i| {
                let g = ((top - i) * 255 / top) as u8;
                [255, g, g, g]
            })
            .collect();
        (
            palette,
            levels.iter().map(|&v| (top - u32::from(v)) as u8).collect(),
        )
    };
    Picture::Palette {
        w,
        h,
        palette,
        indices,
        bits: 8,
        alpha: false,
    }
}

/// The TIFF with a one-value short tag of its first image set to `value`: PhotometricInterpretation
/// (262) 1 grey, so a palette image's indices read as samples, or 2 RGB, so CIELab samples read;
/// ExtraSamples (338) 2, unassociated alpha. Classic TIFF only.
fn with_short(b: &[u8], tag: u16, value: u16) -> Option<Vec<u8>> {
    let le = b.starts_with(b"II");
    let u16_at = |i: usize| -> Option<u16> {
        let x = b.get(i..i + 2)?;
        Some(if le {
            u16::from_le_bytes([x[0], x[1]])
        } else {
            u16::from_be_bytes([x[0], x[1]])
        })
    };
    let u32_at = |i: usize| -> Option<u32> {
        let x = b.get(i..i + 4)?;
        let a = [x[0], x[1], x[2], x[3]];
        Some(if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = u32_at(4)? as usize;
    let n = usize::from(u16_at(ifd)?);
    let mut out = b.to_vec();
    for k in 0..n {
        let e = ifd + 2 + k * 12;
        if u16_at(e)? == tag {
            let v: [u8; 2] = if le {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            };
            out.get_mut(e + 8..e + 10)?.copy_from_slice(&v);
            return Some(out);
        }
    }
    None
}

/// Samples of `bits` bits packed in rows (each starting on a byte), one byte each.
fn unpack(px: &[u8], w: u32, h: u32, bits: u8) -> Vec<u8> {
    let row = (w as usize * usize::from(bits)).div_ceil(8);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let bit = x * usize::from(bits);
            let byte = px.get(y * row + bit / 8).copied().unwrap_or(0);
            let shift = 8 - usize::from(bits) - bit % 8;
            out.push((byte >> shift) & (0xFF >> (8 - bits)));
        }
    }
    out
}
