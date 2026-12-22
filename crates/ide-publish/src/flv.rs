//! `videoItem.exportToFLV`: an embedded video as an FLV file, as legacy 5.5 writes it
//! (`kitten.flv`): the header (audio and video flags), no metadata tag, a video tag per frame that
//! has data (frame `f` at `floor(f × 1000 / fps)` ms; `0x12` a keyframe, `0x22` a difference frame,
//! the codec in the low bits) and an audio tag per MP3 frame (`floor(n × samples × 1000 / rate)`
//! ms), in timestamp order, video first at the same timestamp.
//! The audio is MP3 as Publish Settings' stream compression has it (16 kbps at 11 kHz mono there);
//! the MP3 is ours (`rusty_mp3`), the same format and frame count as legacy 5.5's.

use crate::sound::{self, Pcm};
use ide_model::{Document, LibItem};

/// Video item `item`'s FLV. A video object, or video not embedded from an FLV, is the empty FLV (no
/// audio, no video, no tags), as legacy 5.5 writes it.
pub fn export(doc: &Document, item: &LibItem) -> Vec<u8> {
    let data = item
        .video_data_href
        .as_deref()
        .and_then(|h| doc.other.get(&format!("bin/{h}")))
        .and_then(ide_xfl::video::decode)
        .filter(|_| item.is_embedded_flv());
    let Some(v) = data else {
        return header(false, false);
    };
    // Tags as (exact time in ns, tag type, timestamp in ms, body).
    let mut tags: Vec<(u128, u8, u32, Vec<u8>)> = Vec::new();
    let fps = v.fps.max(1.0);
    for (f, (kind, bytes)) in v.frames.iter().enumerate() {
        if bytes.is_empty() {
            continue;
        }
        let ms = (f as f64 * 1000.0 / fps).floor() as u32;
        let ty = if *kind == 5 { 0x10 } else { 0x20 };
        // Screen Video's frames have this byte already.
        let mut body = match v.codec {
            3 => Vec::new(),
            c => vec![ty | c],
        };
        body.extend_from_slice(bytes);
        let exact = (f as f64 * 1e9 / fps) as u128;
        tags.push((exact, 9, ms, body));
    }
    let audio = !v.audio.is_empty() && v.rate > 0.0;
    if audio {
        let channels = v.channels.clamp(1, 2) as usize;
        let samples: Vec<i16> = if v.bits == 8 {
            v.audio.iter().map(|&b| (i16::from(b) - 128) << 8).collect()
        } else {
            v.audio
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes(*c))
                .collect()
        };
        let pcm = Pcm {
            rate: v.rate as u32,
            channels,
            data: samples,
            raw8: None,
        };
        let e = sound::stream_export(&crate::Settings::of(doc).audio);
        let kbps = match e.codec {
            sound::Codec::Mp3(k) => k,
            _ => 16,
        };
        let pcm = sound::convert(&pcm, e.rate, 1);
        let fs: u32 = if e.rate >= 32000 { 1152 } else { 576 };
        let head = sound::format_byte(2, e.rate, true, false);
        // As many MP3 frames as the samples fill (legacy 5.5: 397 for 228,384 samples), whatever
        // the encoder's delay adds.
        let count = pcm.frames().div_ceil(fs as usize);
        for (n, frame) in sound::mp3(&pcm, kbps).into_iter().take(count).enumerate() {
            let t = n as u128 * u128::from(fs);
            let ms = (t * 1000 / u128::from(e.rate)) as u32;
            let exact = t * 1_000_000_000 / u128::from(e.rate);
            let mut body = vec![head];
            body.extend(frame);
            tags.push((exact, 8, ms, body));
        }
    }
    // By timestamp (whole ms), video first at the same one: legacy 5.5 at 3291 ms writes video
    // frame 79 (3291.67) before audio frame 63 (3291.43).
    tags.sort_by_key(|t| (t.2, std::cmp::Reverse(t.1), t.0));
    let mut out = header(audio, true);
    for (_, kind, ms, body) in tags {
        let len = body.len() as u32;
        out.push(kind);
        out.extend(&len.to_be_bytes()[1..]);
        out.extend(&(ms & 0xFF_FFFF).to_be_bytes()[1..]);
        out.push((ms >> 24) as u8);
        out.extend([0, 0, 0]);
        out.extend(body);
        out.extend((len + 11).to_be_bytes());
    }
    out
}

fn header(audio: bool, video: bool) -> Vec<u8> {
    let flags = u8::from(audio) << 2 | u8::from(video);
    let mut h = b"FLV\x01".to_vec();
    h.push(flags);
    h.extend([0, 0, 0, 9, 0, 0, 0, 0]);
    h
}
