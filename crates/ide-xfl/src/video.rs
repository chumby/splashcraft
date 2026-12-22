//! Video data files (`bin/*.dat`, named by a `DOMVideoItem`'s `videoDataHRef`). Binary FLAs (FLA v8
//! to v10) keep the same bytes as the item's stream, and legacy 5.5 saves them unchanged.
//!
//! Layout, little-endian:
//!
//! - **Header**, 0x4c bytes: `u8 3`, `u8` codec (SWF's: 0 none, a video object for
//!   ActionScript; 2 Sorenson H.263; 3 Screen Video; 4 On2 VP6; 5 VP6 with alpha), 3 zero bytes, `f64` frame rate, `f64` audio
//!   sample rate, `u32` audio bits, `u32` audio channels, `u32` width, `u32` height, `f64`
//!   length in seconds, `u8` at 0x2d (1: XFL's `isSpecial`), then bytes the corpus has the
//!   same in every file.
//! - **Video** (when the codec isn't 0): 17-byte frame records, `u32` offset, `u32` size,
//!   `u32` 1, `u32` kind (5 a keyframe, 4 a difference frame, 0 an empty frame of size 0),
//!   `u8` 1 while more records follow (0 on the last); then `u32` the length of the frame
//!   data and the data, each frame at its offset. Record `n` is the video's frame `n`. A
//!   VP6 frame starts with the FLV packet's adjustment byte (the width and height cut from
//!   whole macroblocks, 4 bits each); the VP6 data follows it (with alpha, after the 3-byte
//!   length of the colours' part). A Screen Video frame starts
//!   with the FLV packet's first byte (frame type and codec).
//! - **Audio**: `u32` 1, `u8` 1, then the same 17-byte records and `u32` length as the video,
//!   mostly one for all of it, that many bytes of PCM (signed, `bits` and `channels` as the
//!   header says), and a 12-byte end. Without audio the `u8` is 0, and no record follows.
//!
//! A video object for ActionScript is the header alone (101 bytes in all).

/// A decoded video data file.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoData<'a> {
    /// SWF's codec number (`DefineVideoStream`): 0 none, 2 H.263, 4 VP6.
    pub codec: u8,
    pub fps: f64,
    /// The audio's sample rate (0 without audio).
    pub rate: f64,
    pub bits: u32,
    pub channels: u32,
    pub width: u32,
    pub height: u32,
    /// Seconds.
    pub length: f64,
    /// XFL's `isSpecial` (a video object for ActionScript, or embedded from an FLV).
    pub special: bool,
    /// The frames in order, as (kind, data); an empty frame has kind 0 and no data.
    pub frames: Vec<(u32, &'a [u8])>,
    /// The frame data block and each frame's offset in it.
    block: &'a [u8],
    offsets: Vec<usize>,
    /// The audio's PCM bytes (empty without audio).
    pub audio: &'a [u8],
}

const HEADER: usize = 0x4c;

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

fn f64_at(d: &[u8], o: usize) -> Option<f64> {
    Some(f64::from_le_bytes(d.get(o..o + 8)?.try_into().ok()?))
}

/// Reads a video data file; `None` when it isn't one.
pub fn decode(d: &[u8]) -> Option<VideoData<'_>> {
    if d.first() != Some(&3) || d.len() < HEADER {
        return None;
    }
    let mut v = VideoData {
        codec: d[1],
        fps: f64_at(d, 0x05)?,
        rate: f64_at(d, 0x0d)?,
        bits: u32_at(d, 0x15)?,
        channels: u32_at(d, 0x19)?,
        width: u32_at(d, 0x1d)?,
        height: u32_at(d, 0x21)?,
        length: f64_at(d, 0x25)?,
        special: d[0x2d] == 1,
        frames: Vec::new(),
        block: &[],
        offsets: Vec::new(),
        audio: &[],
    };
    if v.codec == 0 {
        return Some(v);
    }
    let mut p = HEADER;
    let mut records = Vec::new();
    loop {
        let off = u32_at(d, p)? as usize;
        let size = u32_at(d, p + 4)? as usize;
        let kind = u32_at(d, p + 12)?;
        let more = *d.get(p + 16)?;
        p += 17;
        records.push((off, size, kind));
        if more == 0 {
            break;
        }
    }
    let n = u32_at(d, p)? as usize;
    p += 4;
    let data = d.get(p..p + n)?;
    p += n;
    for (off, size, kind) in records {
        v.frames.push((kind, data.get(off..off + size)?));
        v.offsets.push(off);
    }
    v.block = data;
    // The audio: its records one after the other make up the block.
    if d.get(p + 4) == Some(&1) {
        p += 5;
        while d.get(p + 16) == Some(&1) {
            p += 17;
        }
        p += 17;
        if let Some(len) = u32_at(d, p)
            && let Some(a) = d.get(p + 4..p + 4 + len as usize)
        {
            v.audio = a;
        }
    }
    Some(v)
}

impl VideoData<'_> {
    /// Frame `n`'s bytes as legacy 5.5 publishes them (`VideoFrame`). VP6: as many bytes as the
    /// frame has, read from one byte past its start (so without its adjustment byte, with the next
    /// frame's at the end; zeros past the data).
    pub fn published(&self, n: usize) -> Option<Vec<u8>> {
        let (_, data) = self.frames.get(n)?;
        if !matches!(self.codec, 4 | 5) {
            return Some(data.to_vec());
        }
        let from = (self.offsets[n] + 1).min(self.block.len());
        let to = (from + data.len()).min(self.block.len());
        let mut out = self.block[from..to].to_vec();
        out.resize(data.len(), 0);
        Some(out)
    }

    /// Frame `n`'s data for a decoder: VP6's without its adjustment byte.
    pub fn coded(&self, n: usize) -> Option<&[u8]> {
        let (_, data) = self.frames.get(n)?;
        Some(if matches!(self.codec, 4 | 5) {
            data.get(1..).unwrap_or(&[])
        } else {
            data
        })
    }
}

/// XFL's `videoType` for a codec ("h263 media", "vp6 media").
pub fn media_type(codec: u8) -> Option<&'static str> {
    match codec {
        2 => Some("h263 media"),
        3 => Some("screen share media"),
        4 => Some("vp6 media"),
        5 => Some("vp6 alpha media"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of two frames (the first empty) and four bytes of audio.
    #[test]
    fn frames_and_audio() {
        let mut d = vec![0u8; HEADER];
        d[0] = 3;
        d[1] = 2;
        d[0x05..0x0d].copy_from_slice(&24f64.to_le_bytes());
        d[0x0d..0x15].copy_from_slice(&22050f64.to_le_bytes());
        d[0x15..0x19].copy_from_slice(&16u32.to_le_bytes());
        d[0x19..0x1d].copy_from_slice(&1u32.to_le_bytes());
        d[0x1d..0x21].copy_from_slice(&320u32.to_le_bytes());
        d[0x21..0x25].copy_from_slice(&240u32.to_le_bytes());
        d[0x2d] = 1;
        let rec = |off: u32, size: u32, kind: u32, more: u8| {
            let mut r = Vec::new();
            for x in [off, size, 1, kind] {
                r.extend(x.to_le_bytes());
            }
            r.push(more);
            r
        };
        d.extend(rec(0, 0, 0, 1));
        d.extend(rec(0, 3, 5, 0));
        d.extend(3u32.to_le_bytes());
        d.extend([7, 8, 9]);
        for first in [1u32, 0] {
            d.extend(1u32.to_le_bytes());
            d.extend(first.to_le_bytes());
            d.push(0);
            d.extend(4u32.to_le_bytes());
        }
        d.extend([1, 0, 2, 0]);
        d.extend([0, 0, 0, 0, 0xff, 0xfe, 0xff, 0, 0, 0, 0, 0]);
        let v = decode(&d).unwrap();
        assert_eq!((v.codec, v.width, v.height, v.special), (2, 320, 240, true));
        assert_eq!(v.frames, vec![(0, &[][..]), (5, &[7, 8, 9][..])]);
        assert_eq!(v.audio, &[1, 0, 2, 0]);
    }

    /// What `encode` writes reads back the same.
    #[test]
    fn encode_reads_back() {
        let s = Settings {
            codec: 2,
            fps: 24.0,
            rate: 11025.0,
            bits: 16,
            channels: 1,
            width: 320,
            height: 240,
            special: false,
        };
        let frames = vec![(5, vec![1, 2, 3]), (0, vec![]), (4, vec![4])];
        let d = encode(&s, &frames, Some(&[9, 9]));
        let v = decode(&d).unwrap();
        assert_eq!(
            v.frames,
            vec![(5, &[1, 2, 3][..]), (0, &[][..]), (4, &[4][..])]
        );
        assert_eq!((v.width, v.rate, v.length), (320, 11025.0, 3.0 / 24.0));
        assert_eq!(v.audio, &[9, 9]);
        let none = encode(&s, &frames, None);
        assert!(decode(&none).unwrap().audio.is_empty());
    }
}

/// The 30 bytes after `isSpecial` in every header legacy 5.5 writes.
const HEADER_TAIL: [u8; 30] = [
    0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x59, 0x40, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
];

/// A video data file's settings, for writing one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub codec: u8,
    pub fps: f64,
    pub rate: f64,
    pub bits: u32,
    pub channels: u32,
    pub width: u32,
    pub height: u32,
    pub special: bool,
}

/// Writes a video data file as legacy 5.5 does: `frames` as (kind, data) (kind 5 a keyframe, 4 a
/// difference frame, 0 an empty frame), `audio` the PCM bytes (none: the file has no audio entry).
/// The length is the frame count over the frame rate.
pub fn encode(s: &Settings, frames: &[(u32, Vec<u8>)], audio: Option<&[u8]>) -> Vec<u8> {
    let mut d = vec![3, s.codec, 0, 0, 0];
    d.extend(s.fps.to_le_bytes());
    d.extend(s.rate.to_le_bytes());
    d.extend(s.bits.to_le_bytes());
    d.extend(s.channels.to_le_bytes());
    d.extend(s.width.to_le_bytes());
    d.extend(s.height.to_le_bytes());
    let length = if s.fps > 0.0 {
        frames.len() as f64 / s.fps
    } else {
        0.0
    };
    d.extend(length.to_le_bytes());
    d.push(u8::from(s.special));
    d.extend(HEADER_TAIL);
    let mut off = 0u32;
    for (i, (kind, data)) in frames.iter().enumerate() {
        let size = data.len() as u32;
        for x in [off, size, 1, *kind] {
            d.extend(x.to_le_bytes());
        }
        d.push(u8::from(i + 1 < frames.len()));
        off += size;
    }
    d.extend(off.to_le_bytes());
    for (_, data) in frames {
        d.extend(data);
    }
    match audio {
        Some(a) => {
            let len = (a.len() as u32).to_le_bytes();
            for first in [1u32, 0] {
                d.extend(1u32.to_le_bytes());
                d.extend(first.to_le_bytes());
                d.push(0);
                d.extend(len);
            }
            d.extend(a);
            d.extend([0, 0, 0, 0]);
        }
        None => {
            d.extend(1u32.to_le_bytes());
            d.extend(0u32.to_le_bytes());
            d.push(0);
            d.extend(0u32.to_le_bytes());
        }
    }
    d.extend([0xff, 0xfe, 0xff, 0, 0, 0, 0, 0]);
    d
}

/// An FLV tag: (type: 8 audio, 9 video, 18 script; timestamp in ms; body).
pub type FlvTag<'a> = (u8, u32, &'a [u8]);

/// The most frames a video data file is given: over nine hours at 30 a second.
pub const MAX_FRAMES: usize = 1_000_000;

/// A frame to write: (kind, data).
pub type Frame = (u32, Vec<u8>);

/// An FLV file's tags.
pub fn flv_tags(d: &[u8]) -> Option<Vec<FlvTag<'_>>> {
    if d.get(..3)? != b"FLV" {
        return None;
    }
    let start = u32::from_be_bytes(d.get(5..9)?.try_into().ok()?) as usize;
    let mut p = start + 4;
    let mut out = Vec::new();
    while p + 11 <= d.len() {
        let size = u32::from_be_bytes([0, d[p + 1], d[p + 2], d[p + 3]]) as usize;
        let ts = u32::from_be_bytes([d[p + 7], d[p + 4], d[p + 5], d[p + 6]]);
        let Some(body) = d.get(p + 11..p + 11 + size) else {
            break;
        };
        out.push((d[p], ts, body));
        p += 15 + size;
    }
    Some(out)
}

/// An FLV video tag's body as a data file keeps it: without its first byte (frame type and codec),
/// except Screen Video's, which keeps it.
pub fn flv_data(body: &[u8]) -> &[u8] {
    match body.first() {
        Some(b) if b & 15 != 3 => &body[1..],
        _ => body,
    }
}

/// An FLV's video tags as the frames of a video data file at `fps`, as legacy 5.5's Import Video
/// places them: a tag at `t` ms goes to frame `max(floor(t × fps / 1000), previous + 1)`, frames
/// between stay empty; the data is the tag's body as [`flv_data`] has it, kind 5 for a keyframe,
/// else 4.
/// Returns the codec and the frames; `None` too for a tag past frame [`MAX_FRAMES`] (a damaged
/// timestamp).
pub fn flv_frames(tags: &[FlvTag<'_>], fps: f64) -> Option<(u8, Vec<Frame>)> {
    let mut codec = None;
    let mut frames: Vec<(u32, Vec<u8>)> = Vec::new();
    for (ty, ts, body) in tags {
        if *ty != 9 || body.len() < 2 {
            continue;
        }
        // Not frames: VP6/H.264 sequence headers and video info/command packets.
        let kind = body[0] >> 4;
        if kind == 5 {
            continue;
        }
        codec.get_or_insert(body[0] & 15);
        let at = ((f64::from(*ts) * fps / 1000.0 + 1e-9).floor() as usize).max(frames.len());
        if at >= MAX_FRAMES {
            return None;
        }
        frames.resize(at, (0, Vec::new()));
        frames.push((if kind == 1 { 5 } else { 4 }, flv_data(body).to_vec()));
    }
    Some((codec?, frames))
}
