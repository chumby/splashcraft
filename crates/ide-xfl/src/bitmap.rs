//! Bitmap data files (`bin/*.dat`, named by a `DOMBitmapItem`'s `bitmapDataHRef`).
//!
//! Layouts, as found in the corpus:
//!
//! - **JPEG**: the JPEG stream (`FF D8 …`) as imported, followed by 16 bytes: the frame
//!   rectangle (left, right, top, bottom in twips, `u32` little-endian). Legacy 5.5 reads the
//!   bitmap's size from them; JPEG decoders stop at the stream's end.
//! - **Lossless 32-bit** (`03 05`): little-endian header
//!   `u16 0x0503, u16 row bytes, u16 width, u16 height, u32 frame left, right, top, bottom
//!   (twips), u8 has alpha, u8 compressed`, then the pixels, `A R G B` bytes per pixel,
//!   premultiplied. Compressed pixels are one zlib stream cut into chunks, each prefixed with
//!   its `u16` length, ending with a zero length.
//! - **Lossless 8-bit** (`03 03`): the same header up to `has alpha`, then `u16` palette size,
//!   the palette as `A R G B` entries, `u8 compressed`, then the chunked indices (row bytes
//!   per row).
//! - **Lossless 4-bit and 1-bit** (`03 02`, `03 00`; BMPs imported): as 8-bit, the indices
//!   packed, the leftmost pixel in the high
//!   bits. `03 01` isn't seen, and read as the 2-bit one between them.
//! - **Lossless 16-bit** (`03 04`, the same probe): the 32-bit header, then big-endian `u16`
//!   pixels, five bits each of red, green and blue.

use std::fmt;

/// A decoded bitmap data file.
#[derive(Clone, PartialEq, Eq)]
pub enum BitmapData {
    /// A JPEG stream, left for the caller's decoder.
    Jpeg(Vec<u8>),
    /// Premultiplied `0xAARRGGBB` pixels, `width * height`, rows top to bottom.
    Argb {
        width: u32,
        height: u32,
        pixels: Vec<u32>,
        has_alpha: bool,
    },
}

impl fmt::Debug for BitmapData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Jpeg(b) => write!(f, "Jpeg({} bytes)", b.len()),
            Self::Argb {
                width,
                height,
                has_alpha,
                ..
            } => write!(f, "Argb({width}x{height}, alpha {has_alpha})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BitmapError {
    #[error("unknown bitmap data format {0:02x} {1:02x}")]
    Unknown(u8, u8),
    #[error("bitmap data is truncated")]
    Truncated,
    #[error("bitmap data does not inflate")]
    Inflate,
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Result<&[u8], BitmapError> {
        let s = self
            .b
            .get(self.i..self.i + n)
            .ok_or(BitmapError::Truncated)?;
        self.i += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, BitmapError> {
        Ok(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, BitmapError> {
        let s = self.bytes(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Result<u32, BitmapError> {
        let s = self.bytes(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    /// The pixel data: chunked zlib if `compressed`, else `len` raw bytes.
    fn payload(&mut self, compressed: bool, len: usize) -> Result<Vec<u8>, BitmapError> {
        if !compressed {
            return Ok(self.bytes(len)?.to_vec());
        }
        let mut z = Vec::new();
        // Some files end without the zero-length chunk.
        while let Ok(n) = self.u16() {
            if n == 0 {
                break;
            }
            z.extend_from_slice(self.bytes(usize::from(n))?);
        }
        let mut out = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&z, len)
            .map_err(|_| BitmapError::Inflate)?;
        if out.len() < len {
            return Err(BitmapError::Truncated);
        }
        out.truncate(len);
        Ok(out)
    }
}

fn argb(p: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*p)
}

/// A `bin/*.dat` bitmap's size in pixels, read from its header (a JPEG's frame header)
/// without decoding the pixels.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let be = |i: usize| Some(u16::from_be_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]));
    let le = |i: usize| Some(u16::from_le_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]));
    match bytes {
        [0xFF, 0xD8, ..] => {
            // Walk the markers to the first start-of-frame (C0–CF but not C4, C8, CC).
            let mut i = 2;
            while i + 9 < bytes.len() {
                if bytes[i] != 0xFF {
                    return None;
                }
                let m = bytes[i + 1];
                if m == 0xFF {
                    i += 1;
                    continue;
                }
                if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                    return Some((u32::from(be(i + 7)?), u32::from(be(i + 5)?)));
                }
                if matches!(m, 0xD0..=0xD9 | 0x01) {
                    i += 2;
                } else {
                    i += 2 + usize::from(be(i + 2)?);
                }
            }
            None
        }
        [0x03, 0..=5, ..] => Some((u32::from(le(4)?), u32::from(le(6)?))),
        _ => None,
    }
}

/// Decodes a `bin/*.dat` bitmap file.
pub fn decode(bytes: &[u8]) -> Result<BitmapData, BitmapError> {
    match bytes {
        [0xFF, 0xD8, ..] => return Ok(BitmapData::Jpeg(bytes.to_vec())),
        [0x03, 0..=5, ..] => {}
        [a, b, ..] => return Err(BitmapError::Unknown(*a, *b)),
        _ => return Err(BitmapError::Truncated),
    }
    let mut r = Reader { b: bytes, i: 0 };
    let kind = r.u16()?;
    let row_bytes = usize::from(r.u16()?);
    let width = u32::from(r.u16()?);
    let height = u32::from(r.u16()?);
    for _ in 0..4 {
        r.u32()?; // frame rectangle, also in the DOMBitmapItem
    }
    let has_alpha = r.u8()? != 0;
    let (w, h) = (width as usize, height as usize);
    let len = row_bytes.checked_mul(h).ok_or(BitmapError::Truncated)?;
    let pixels = if kind == 0x0503 {
        if row_bytes < w * 4 {
            return Err(BitmapError::Truncated);
        }
        let compressed = r.u8()? != 0;
        let data = r.payload(compressed, len)?;
        (0..h)
            .flat_map(|y| {
                data[y * row_bytes..y * row_bytes + w * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
            })
            .map(argb)
            .collect()
    } else if kind == 0x0403 {
        if row_bytes < w * 2 {
            return Err(BitmapError::Truncated);
        }
        let compressed = r.u8()? != 0;
        let data = r.payload(compressed, len)?;
        (0..h)
            .flat_map(|y| {
                data[y * row_bytes..y * row_bytes + w * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
            })
            .map(|p| {
                let v = u32::from(u16::from_be_bytes(*p));
                let c = |s: u32| {
                    let c = (v >> s) & 31;
                    c << 3 | c >> 2
                };
                0xFF00_0000 | c(10) << 16 | c(5) << 8 | c(0)
            })
            .collect()
    } else {
        // 1, 2, 4 or 8 bits a pixel.
        let bits = 1usize << (kind >> 8);
        if row_bytes < (w * bits).div_ceil(8) {
            return Err(BitmapError::Truncated);
        }
        let n = usize::from(r.u16()?);
        let palette: Vec<u32> = r
            .bytes(n * 4)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(argb)
            .collect();
        let compressed = r.u8()? != 0;
        let data = r.payload(compressed, len)?;
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (y * row_bytes, x * bits)))
            .map(|(row, bit)| {
                let i = data[row + bit / 8] >> (8 - bits - bit % 8) & (0xFF >> (8 - bits));
                palette.get(usize::from(i)).copied().unwrap_or(0)
            })
            .collect()
    };
    Ok(BitmapData::Argb {
        width,
        height,
        pixels,
        has_alpha,
    })
}

/// Encodes straight-alpha RGBA pixels (`width * height * 4` bytes, rows top to bottom) as a
/// lossless 32-bit `bin/*.dat` file, as legacy 5.5 writes an imported PNG: premultiplied `A R G B`,
/// zlib-compressed (level 1), the stream cut into chunks (the two-byte zlib header, then 2,048
/// bytes at a time) each prefixed with its `u16` length, ending with a zero length.
pub fn encode_lossless(width: u16, height: u16, rgba: &[u8]) -> Vec<u8> {
    let (w, h) = (usize::from(width), usize::from(height));
    let mut px = Vec::with_capacity(w * h * 4);
    for p in rgba.as_chunks::<4>().0.iter().take(w * h) {
        let a = u16::from(p[3]);
        let pre = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
        px.extend_from_slice(&[p[3], pre(p[0]), pre(p[1]), pre(p[2])]);
    }
    encode_lossless_argb(width, height, &px)
}

/// [`encode_lossless`] of premultiplied `A R G B` bytes (`bitmapInstance.setBits`: stored as
/// given; missing pixels are transparent).
pub fn encode_lossless_argb(width: u16, height: u16, argb: &[u8]) -> Vec<u8> {
    let n = usize::from(width) * usize::from(height) * 4;
    let mut px = argb[..n.min(argb.len())].to_vec();
    px.resize(n, 0);
    let has_alpha = px.as_chunks::<4>().0.iter().any(|p| p[0] != 255);
    let mut out = header(0x0503, usize::from(width) * 4, width, height, has_alpha);
    pixels(&mut out, &px);
    out
}

/// A lossless file's header, up to has-alpha.
fn header(kind: u16, row: usize, width: u16, height: u16, has_alpha: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [kind, row as u16, width, height] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [0u32, u32::from(width) * 20, 0, u32::from(height) * 20] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.push(u8::from(has_alpha));
    out
}

/// The pixel data: compressed, in chunks.
fn pixels(out: &mut Vec<u8>, px: &[u8]) {
    out.push(1); // compressed
    // zlib level 1, as legacy 5.5 compresses them (`78 01`; ide-deflate is zlib's own).
    let z = ide_deflate::zlib_compress(px, 1);
    let (head, rest) = z.split_at(2.min(z.len()));
    for c in std::iter::once(head).chain(rest.chunks(2048)) {
        out.extend_from_slice(&(c.len() as u16).to_le_bytes());
        out.extend_from_slice(c);
    }
    out.extend_from_slice(&[0, 0]);
}

/// Encodes a palette bitmap as a lossless `bin/*.dat` file of `bits` a pixel (1, 4 or 8), as legacy
/// 5.5 writes an imported GIF or palette BMP: `palette` as premultiplied `A R G B` entries (a
/// transparent one all zeros), `indices` one a byte, row by row (`width * height`), rows padded to
/// four bytes, zlib-compressed in [`encode_lossless_argb`]'s chunks.
pub fn encode_palette(
    width: u16,
    height: u16,
    bits: u8,
    palette: &[[u8; 4]],
    indices: &[u8],
    has_alpha: bool,
) -> Vec<u8> {
    let w = usize::from(width);
    let (kind, bits) = match bits {
        1 => (0x0003, 1),
        4 => (0x0203, 4),
        _ => (0x0303, 8),
    };
    let row = (w * bits).div_ceil(32) * 4;
    let mut px = vec![0u8; row * usize::from(height)];
    for (line, out) in indices.chunks(w.max(1)).zip(px.chunks_mut(row.max(1))) {
        for (x, &i) in line.iter().enumerate() {
            let bit = x * bits;
            out[bit / 8] |= i << (8 - bits - bit % 8);
        }
    }
    let mut out = header(kind, row, width, height, has_alpha);
    out.extend_from_slice(&(palette.len() as u16).to_le_bytes());
    for p in palette {
        out.extend_from_slice(p);
    }
    pixels(&mut out, &px);
    out
}

/// Encodes 16-bit pixels (five bits each of red, green and blue) as a lossless `bin/*.dat` file, as
/// legacy 5.5 writes an imported 16-bit BMP.
pub fn encode_555(width: u16, height: u16, px: &[u16]) -> Vec<u8> {
    let w = usize::from(width);
    let row = (w * 16).div_ceil(32) * 4;
    let mut data = vec![0u8; row * usize::from(height)];
    for (line, out) in px.chunks(w.max(1)).zip(data.chunks_mut(row.max(1))) {
        for (p, o) in line.iter().zip(out.as_chunks_mut::<2>().0) {
            *o = p.to_be_bytes();
        }
    }
    let mut out = header(0x0403, row, width, height, false);
    pixels(&mut out, &data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lossless_round_trips() {
        // 70 × 40 pixels: enough to need several chunks; some translucent.
        let (w, h) = (70u16, 40u16);
        let rgba: Vec<u8> = (0..usize::from(w) * usize::from(h))
            .flat_map(|i| {
                let a = if i % 7 == 0 { 128 } else { 255 };
                [(i * 13) as u8, (i * 7) as u8, (i * 3) as u8, a]
            })
            .collect();
        let dat = encode_lossless(w, h, &rgba);
        assert_eq!(size(&dat), Some((70, 40)));
        let BitmapData::Argb {
            width,
            height,
            pixels,
            has_alpha,
        } = decode(&dat).unwrap()
        else {
            panic!("not lossless")
        };
        assert_eq!((width, height, has_alpha), (70, 40, true));
        for (i, &p) in pixels.iter().enumerate() {
            let src = &rgba[i * 4..i * 4 + 4];
            let a = u32::from(src[3]);
            assert_eq!(p >> 24, a, "alpha at {i}");
            let red = (u32::from(src[0]) * a + 127) / 255;
            assert_eq!((p >> 16) & 0xFF, red, "red at {i}");
        }
        // Legacy 5.5's chunk layout: the zlib header alone first.
        assert_eq!(&dat[26..28], &[2, 0]);
    }

    fn chunked(z: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for c in z.chunks(5) {
            out.extend_from_slice(&(c.len() as u16).to_le_bytes());
            out.extend_from_slice(c);
        }
        out.extend_from_slice(&[0, 0]);
        out
    }

    fn header(kind: u16, row: u16, w: u16, h: u16, alpha: u8) -> Vec<u8> {
        let mut b = Vec::new();
        for v in [kind, row, w, h] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in [0u32, u32::from(w) * 20, 0, u32::from(h) * 20] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(alpha);
        b
    }

    #[test]
    fn lossless_32() {
        let px = [0xFF, 1, 2, 3, 0x80, 0x40, 0, 0];
        let mut b = header(0x0503, 8, 2, 1, 1);
        b.push(1);
        b.extend(chunked(&miniz_oxide::deflate::compress_to_vec_zlib(&px, 6)));
        let d = decode(&b).unwrap();
        assert_eq!(
            d,
            BitmapData::Argb {
                width: 2,
                height: 1,
                pixels: vec![0xFF01_0203, 0x8040_0000],
                has_alpha: true
            }
        );
    }

    #[test]
    fn lossless_8_with_padding() {
        let mut b = header(0x0303, 4, 3, 2, 0);
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&[0xFF, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
        b.push(1);
        let idx = [0, 1, 0, 9, 1, 1, 0, 9];
        b.extend(chunked(&miniz_oxide::deflate::compress_to_vec_zlib(
            &idx, 6,
        )));
        let BitmapData::Argb { pixels, .. } = decode(&b).unwrap() else {
            panic!()
        };
        assert_eq!(
            pixels,
            vec![
                0xFF00_0000,
                0xFFFF_FFFF,
                0xFF00_0000,
                0xFFFF_FFFF,
                0xFFFF_FFFF,
                0xFF00_0000
            ]
        );
    }

    #[test]
    fn jpeg_and_unknown() {
        assert!(matches!(
            decode(&[0xFF, 0xD8, 0xFF]),
            Ok(BitmapData::Jpeg(_))
        ));
        assert_eq!(
            decode(&[0x65, 0x65, 0]),
            Err(BitmapError::Unknown(0x65, 0x65))
        );
    }
}
