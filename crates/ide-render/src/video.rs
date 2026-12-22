//! Embedded video's frames for the authoring stage (legacy 5.5 shows the frame a video instance is
//! at): decoded from the data file (`ide_xfl::video`) with the decoders Ruffle uses — h263-rs for
//! Sorenson H.263 and NihAV's VP6, both pure Rust (MIT / Apache-2.0); Screen Video, tiles of zlib
//! data, is read here. As Ruffle's software backend does it (`ruffle_video_software::decoder`).

use h263_rs::parser::H263Reader;
use h263_rs::{DecoderOption, H263State, PictureOption};
use h263_rs_deblock::deblock::{QUANT_TO_STRENGTH, deblock};
use nihav_codec_support::codecs::{NABufferRef, NABufferType, NAVideoBuffer, NAVideoInfo};
use nihav_core::codecs::NADecoderSupport;
use nihav_duck::codecs::vp6::{VP6BR, VP56Decoder, VP56Parser};
use nihav_duck::codecs::vpcommon::{BoolCoder, VP_YUVA420_FORMAT};

/// A decoder for one stream, and the frame it decoded last.
pub struct Decoder {
    codec: Codec,
    /// The index of the frame last decoded.
    at: Option<usize>,
}

impl std::fmt::Debug for Decoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Decoder")
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

enum Codec {
    H263(Box<H263State>),
    Vp6 {
        decoder: Box<VP56Decoder>,
        support: NADecoderSupport,
        reader: VP6BR,
        ready: bool,
        last: Option<NABufferRef<NAVideoBuffer<u8>>>,
        alpha: bool,
    },
    Screen(Screen),
}

/// Screen Video's picture so far.
#[derive(Default)]
struct Screen {
    w: usize,
    h: usize,
    /// Rows top to bottom, opaque.
    px: Vec<u32>,
}

/// A decoded frame: width, height, premultiplied `A R G B` words (opaque but for VP6 with alpha).
pub type Picture = (u32, u32, Vec<u32>);

impl Decoder {
    /// A decoder for SWF codec `codec` (2 H.263, 3 Screen Video, 4 VP6, 5 VP6 with alpha);
    /// `None` for others.
    pub fn new(codec: u8) -> Option<Self> {
        let codec = match codec {
            2 => Codec::H263(Box::new(H263State::new(
                DecoderOption::SORENSON_SPARK_BITSTREAM,
            ))),
            3 => Codec::Screen(Screen::default()),
            4 | 5 => Codec::Vp6 {
                decoder: Box::new(VP56Decoder::new(6, codec == 5, true)),
                support: NADecoderSupport::new(),
                reader: VP6BR::new(),
                ready: false,
                last: None,
                alpha: codec == 5,
            },
            _ => return None,
        };
        Some(Self { codec, at: None })
    }

    /// Frame `n` of `frames` ((kind, data) as the data file has them: kind 5 a keyframe)
    /// at `size`: decoded from the frame after the last one decoded when that's on the way,
    /// else from the keyframe at or before `n`. Empty frames repeat the frame before.
    /// Frames before the first keyframe show the first keyframe.
    pub fn frame(
        &mut self,
        frames: &[(u32, &[u8])],
        n: usize,
        size: (u32, u32),
    ) -> Option<Picture> {
        let n = n.min(frames.len().checked_sub(1)?);
        // Empty frames before the first keyframe show it (legacy 5.5 draws the corpus kitten's
        // picture on frame 1, whose data comes at frame 2).
        let n = match (0..=n).find(|&i| frames[i].0 == 5) {
            None => (0..frames.len()).find(|&i| frames[i].0 == 5).unwrap_or(n),
            Some(_) => n,
        };
        let key = (0..=n).rev().find(|&i| frames[i].0 == 5).unwrap_or(0);
        let from = match self.at {
            Some(a) if a <= n && a >= key => a + 1,
            _ => key,
        };
        let mut pic = None;
        for (i, (_, data)) in frames.iter().enumerate().take(n + 1).skip(from) {
            if !data.is_empty() {
                pic = self.decode(data, size);
                pic.as_ref()?;
            }
            self.at = Some(i);
        }
        // Nothing new decoded (the same frame again, or empty frames after it): the last
        // picture once more.
        pic.or_else(|| self.last(size))
    }

    fn decode(&mut self, data: &[u8], size: (u32, u32)) -> Option<Picture> {
        match &mut self.codec {
            Codec::H263(state) => {
                let mut r = H263Reader::from_source(data);
                state.decode_next_picture(&mut r).ok()?;
                h263_picture(state, size)
            }
            Codec::Vp6 {
                decoder,
                support,
                reader,
                ready,
                last,
                alpha,
            } => {
                // The FLV packet's adjustment byte comes first.
                let data = data.get(1..)?;
                if !*ready {
                    // With alpha, the length of the colours' part comes first.
                    let colours = data.get(if *alpha { 3 } else { 0 }..)?;
                    let mut bc = BoolCoder::new(colours).ok()?;
                    let h = reader.parse_header(&mut bc).ok()?;
                    let info = NAVideoInfo::new(
                        usize::from(h.mb_w) * 16,
                        usize::from(h.mb_h) * 16,
                        true,
                        if *alpha {
                            VP_YUVA420_FORMAT
                        } else {
                            nihav_codec_support::codecs::YUV420_FORMAT
                        },
                    );
                    decoder.init(support, info).ok()?;
                    *ready = true;
                }
                let (buf, _) = decoder.decode_frame(support, data, reader).ok()?;
                let NABufferType::Video(b) = buf else {
                    return None;
                };
                let p = vp6_picture(&b, size);
                *last = Some(b);
                p
            }
            Codec::Screen(s) => {
                s.decode(data)?;
                s.picture(size)
            }
        }
    }

    fn last(&self, size: (u32, u32)) -> Option<Picture> {
        match &self.codec {
            Codec::H263(state) => h263_picture(state, size),
            Codec::Vp6 { last, .. } => vp6_picture(last.as_ref()?, size),
            Codec::Screen(s) => s.picture(size),
        }
    }
}

impl Screen {
    /// A frame: its first byte FLV's frame type and codec, the sizes of a block and of the
    /// picture, then each block from the bottom left, row by row, its zlib data (blue, green,
    /// red; the bottom line first) after its length, 0 for a block that stays as it was.
    fn decode(&mut self, data: &[u8]) -> Option<()> {
        let u16_at = |i: usize| {
            Some(usize::from(u16::from_be_bytes([
                *data.get(i)?,
                *data.get(i + 1)?,
            ])))
        };
        let (a, b) = (u16_at(1)?, u16_at(3)?);
        let (bw, bh) = ((a >> 12) * 16 + 16, (b >> 12) * 16 + 16);
        let (w, h) = (a & 0xFFF, b & 0xFFF);
        if w == 0 || h == 0 {
            return None;
        }
        if (self.w, self.h) != (w, h) {
            *self = Screen {
                w,
                h,
                px: vec![0xFF00_0000; w * h],
            };
        }
        let mut p = 5;
        for y in (0..h).step_by(bh) {
            for x in (0..w).step_by(bw) {
                let (cw, ch) = (bw.min(w - x), bh.min(h - y));
                let n = u16_at(p)?;
                let z = data.get(p + 2..p + 2 + n)?;
                p += 2 + n;
                if n == 0 {
                    continue;
                }
                let bgr = inflate(z, cw * ch * 3)?;
                for (k, c) in bgr.as_chunks::<3>().0.iter().enumerate() {
                    let at = (h - 1 - y - k / cw) * w + x + k % cw;
                    self.px[at] = u32::from_be_bytes([255, c[2], c[1], c[0]]);
                }
            }
        }
        Some(())
    }

    fn picture(&self, (w, h): (u32, u32)) -> Option<Picture> {
        let (w, h) = (self.w.min(w as usize), self.h.min(h as usize));
        if w == 0 || h == 0 {
            return None;
        }
        let px = self.px.chunks(self.w).take(h);
        let px = px.flat_map(|r| r[..w].iter().copied()).collect();
        Some((w as u32, h as u32, px))
    }
}

/// A block's zlib data, at most `len` bytes of it.
fn inflate(z: &[u8], len: usize) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(z, len).ok()
}

/// The H.263 decoder's last picture (deblocked when the picture asks for it, as Ruffle).
fn h263_picture(state: &H263State, size: (u32, u32)) -> Option<Picture> {
    let p = state.get_last_picture()?;
    let (w, h) = p.format().into_width_and_height()?;
    let (w, h) = (usize::from(w), usize::from(h));
    let (y, u, v) = p.as_yuv();
    let hdr = p.as_header();
    let rgba = if hdr.options.contains(PictureOption::USE_DEBLOCKER) {
        let s = QUANT_TO_STRENGTH[hdr.quantizer as usize];
        let cw = p.chroma_samples_per_row();
        h263_rs_yuv::bt601::yuv420_to_rgba(
            &deblock(y, w, s),
            &deblock(u, cw, s),
            &deblock(v, cw, s),
            w,
        )
    } else {
        h263_rs_yuv::bt601::yuv420_to_rgba(y, u, v, w)
    };
    Some(crop(&rgba, w, h, size))
}

/// A VP6 picture, its planes cropped to the stream's size (VP6 codes whole macroblocks).
fn vp6_picture(b: &NAVideoBuffer<u8>, size: (u32, u32)) -> Option<Picture> {
    let data = b.get_data();
    let plane = |i: usize, w: usize, h: usize| -> Option<Vec<u8>> {
        let (off, stride) = (b.get_offset(i), b.get_stride(i));
        let mut out = Vec::with_capacity(w * h);
        for row in 0..h {
            out.extend_from_slice(data.get(off + row * stride..off + row * stride + w)?);
        }
        Some(out)
    };
    let (w, h) = b.get_dimensions(0);
    let (cw, ch) = b.get_dimensions(1);
    let rgba = h263_rs_yuv::bt601::yuv420_to_rgba(
        &plane(0, w, h)?,
        &plane(1, cw, ch)?,
        &plane(2, cw, ch)?,
        w,
    );
    let mut pic = crop(&rgba, w, h, size);
    // The alpha's plane, when there is one. Legacy 5.5 takes the colours as already multiplied by
    // it.
    if b.get_info().get_format().alpha {
        let (aw, ah) = b.get_dimensions(3);
        let a = plane(3, aw, ah)?;
        let pw = (pic.0 as usize).max(1);
        for (i, p) in pic.2.iter_mut().enumerate() {
            let (x, y) = (i % pw, i / pw);
            let a = if x < aw { a.get(y * aw + x) } else { None };
            let a = u32::from(a.copied().unwrap_or(255));
            let c = |s: u32| (*p >> s & 255).min(a);
            *p = a << 24 | c(16) << 16 | c(8) << 8 | c(0);
        }
    }
    Some(pic)
}

/// RGBA bytes `w` × `h` as opaque `A R G B` words, cut to `size` (when it's smaller).
fn crop(rgba: &[u8], w: usize, h: usize, (sw, sh): (u32, u32)) -> Picture {
    let (ow, oh) = (w.min(sw as usize).max(1), h.min(sh as usize).max(1));
    let mut out = Vec::with_capacity(ow * oh);
    for y in 0..oh {
        for x in 0..ow {
            let i = (y * w + x) * 4;
            let px = rgba.get(i..i + 3).unwrap_or(&[0, 0, 0]);
            out.push(
                0xFF00_0000 | u32::from(px[0]) << 16 | u32::from(px[1]) << 8 | u32::from(px[2]),
            );
        }
    }
    (ow as u32, oh as u32, out)
}

/// A video's picture size from its first frame `data` (as the data file keeps it: VP6 with its
/// adjustment byte, whose nibbles are cut from the macroblocks' width and height).
pub fn frame_size(codec: u8, data: &[u8]) -> Option<(u32, u32)> {
    let mut d = Decoder::new(codec)?;
    let (w, h, _) = d.decode(data, (u32::MAX, u32::MAX))?;
    if matches!(codec, 4 | 5) {
        let a = data.first().copied().unwrap_or(0);
        return Some((
            w.saturating_sub(u32::from(a >> 4)),
            h.saturating_sub(u32::from(a & 15)),
        ));
    }
    Some((w, h))
}
