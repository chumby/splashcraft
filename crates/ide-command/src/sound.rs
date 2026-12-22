//! Sounds as legacy 5.5 imports and sets them.
//!
//! - File ▸ Import of WAV, AIFF and MP3 ([`import_sound`]):
//!   - WAV and AIFF are stored as 16-bit little-endian or 8-bit unsigned PCM. 24-bit
//!     becomes `s >> 8` and float (32 or 64-bit) `trunc(v · 32767)`. μ-law, A-law and IMA or
//!     Microsoft ADPCM (WAV), IMA4 (AIFF-C) become 16-bit, ADPCM's every block whole; GSM is
//!     refused, as legacy 5.5 refuses it, and MACE too (legacy 5.5 reads it).
//!   - Rates other than 5.5, 11, 22 and 44 kHz are resampled to the highest of those below
//!     them, `ceil(n · dst / src) − 10` samples long, by linear interpolation (legacy 5.5's own
//!     filter is close to it but not equal).
//!   - An MP3 at 11, 22 or 44 kHz whose first frame is 160 kbps or less is kept as MP3: the
//!     file after any ID3v2 tag, then a waveform cache.
//!   - Other MP3s are decoded to PCM, losing their last frame unless they are resampled.
//! - Sound Properties' compression ([`Compression`], [`set_compression`]).
//! - A keyframe's sound ([`FrameSound`]: name, effect and its envelope, sync, repeat or loop).

use crate::{Command, Document, ImportError};
use ide_model::LibItem;
use ide_model::timeline::Frame;
use ide_xfl::xml::{Element, Node};

/// The sample rates a library sound can have, and their names in `format`.
const RATES: [(u32, &str); 4] = [(5512, "5"), (11025, "11"), (22050, "22"), (44100, "44")];

/// MP3 bit rates by compression code (6 = 8 kbps … 17 = 160 kbps).
pub const MP3_KBPS: [u32; 12] = [8, 16, 20, 24, 32, 48, 56, 64, 80, 112, 128, 160];

/// Audio as a library sound stores it: interleaved samples at one of [`RATES`].
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    /// 16-bit samples (8-bit data scaled up).
    pub samples: Vec<i16>,
    /// The 8-bit unsigned data as stored, for 8-bit sounds.
    pub raw8: Option<Vec<u8>>,
}

impl Pcm {
    /// Samples per channel.
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }

    /// The `.dat` bytes: 16-bit little-endian, or the 8-bit data.
    fn bytes(&self) -> Vec<u8> {
        match &self.raw8 {
            Some(b) => b.clone(),
            None => self.samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
        }
    }

    /// `"22kHz 16bit Mono"` and the like.
    fn format(&self) -> String {
        format_name(self.rate, self.raw8.is_none(), self.channels == 2)
    }
}

fn format_name(rate: u32, sixteen: bool, stereo: bool) -> String {
    let khz = RATES
        .iter()
        .find(|r| r.0 == rate)
        .map_or_else(|| (rate / 1000).to_string(), |r| r.1.to_owned());
    format!(
        "{khz}kHz {}bit {}",
        if sixteen { 16 } else { 8 },
        if stereo { "Stereo" } else { "Mono" }
    )
}

/// `"22kHz 16bit Mono"` → (rate, 16-bit, stereo).
pub fn parse_format(s: &str) -> Option<(u32, bool, bool)> {
    let mut parts = s.split_whitespace();
    let khz = parts.next()?.strip_suffix("kHz")?;
    let bits: u32 = parts.next()?.strip_suffix("bit")?.parse().ok()?;
    let stereo = parts.next()? == "Stereo";
    let rate = RATES
        .iter()
        .find(|r| r.1 == khz)
        .map_or_else(|| khz.parse::<u32>().ok().map(|k| k * 1000), |r| Some(r.0))?;
    Some((rate, bits == 16, stereo))
}

// ---------------------------------------------------------------------------------------
// Reading sound files

/// Decoded audio at its own rate: 16-bit samples, or 8-bit unsigned bytes kept as they are.
struct Decoded {
    rate: u32,
    channels: u16,
    samples: Vec<i16>,
    raw8: Option<Vec<u8>>,
}

fn wav(b: &[u8]) -> Result<Decoded, ImportError> {
    let bad = || ImportError::SoundDecode("not a WAV file this can read".into());
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(bad());
    }
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let size = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap_or_default()) as usize;
        let body = &b[i + 8..(i + 8 + size).min(b.len())];
        match &b[i..i + 4] {
            b"fmt " => fmt = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
        i += 8 + size + (size & 1);
    }
    let (fmt, data) = (fmt.ok_or_else(bad)?, data.ok_or_else(bad)?);
    if fmt.len() < 16 {
        return Err(bad());
    }
    let u16_at = |o: usize| u16::from_le_bytes([fmt[o], fmt[o + 1]]);
    let mut tag = u16_at(0);
    if tag == 0xFFFE && fmt.len() >= 26 {
        // WAVE_FORMAT_EXTENSIBLE: the subformat GUID starts with the format tag.
        tag = u16::from_le_bytes([fmt[24], fmt[25]]);
    }
    let channels = u16_at(2);
    let rate = u32::from_le_bytes(fmt[4..8].try_into().unwrap_or_default());
    let bits = u16_at(14);
    let align = usize::from(u16_at(12));
    // Compressed WAVs as legacy 5.5 reads them: μ-law, A-law, IMA and Microsoft ADPCM become
    // 16-bit, every block whole (the `fact` length is not used); others (GSM 6.10 and the like) are
    // refused.
    match tag {
        1 | 3 => pcm_samples(data, channels, rate, bits, tag == 3, false, false),
        6 | 7 => g711(data, channels, rate, tag == 7),
        0x11 => {
            let mut d = pcm_samples(&[], channels, rate, 16, false, false, false)?;
            d.samples = ima_wav(data, usize::from(channels), align);
            Ok(d)
        }
        2 => {
            let mut d = pcm_samples(&[], channels, rate, 16, false, false, false)?;
            d.samples = ms_adpcm(data, usize::from(channels), align, fmt);
            Ok(d)
        }
        _ => Err(ImportError::SoundDecode(format!(
            "WAV format {tag:#06x} can't be imported"
        ))),
    }
}

/// μ-law or A-law samples, 8 bits each, as 16-bit.
fn g711(data: &[u8], channels: u16, rate: u32, mu: bool) -> Result<Decoded, ImportError> {
    let mut d = pcm_samples(&[], channels, rate, 16, false, false, false)?;
    d.samples = data
        .iter()
        .map(|&v| if mu { ulaw(v) } else { alaw(v) })
        .collect();
    let whole = d.samples.len() / usize::from(channels) * usize::from(channels);
    d.samples.truncate(whole);
    Ok(d)
}

/// IMA ADPCM's step sizes.
pub(crate) const IMA_STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// One IMA ADPCM channel's state: the last sample and the step index.
#[derive(Clone, Copy)]
struct Ima {
    sample: i32,
    index: i32,
}

impl Ima {
    fn next(&mut self, nibble: u8) -> i16 {
        let step = IMA_STEPS[self.index as usize];
        let mut diff = step >> 3;
        if nibble & 1 != 0 {
            diff += step >> 2;
        }
        if nibble & 2 != 0 {
            diff += step >> 1;
        }
        if nibble & 4 != 0 {
            diff += step;
        }
        if nibble & 8 != 0 {
            diff = -diff;
        }
        self.sample = (self.sample + diff).clamp(-32768, 32767);
        const ADAPT: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
        self.index = (self.index + ADAPT[usize::from(nibble & 7)]).clamp(0, 88);
        self.sample as i16
    }
}

/// IMA ADPCM in a WAV (format 0x11): blocks of `align` bytes, each channel's header (first
/// sample, step index) then words of 8 samples a channel in turn, low nibble first.
fn ima_wav(data: &[u8], channels: usize, align: usize) -> Vec<i16> {
    let mut out = Vec::new();
    if align < 4 * channels {
        return out;
    }
    for block in data.chunks(align) {
        if block.len() < 4 * channels {
            break;
        }
        let mut st: Vec<Ima> = (0..channels)
            .map(|c| Ima {
                sample: i32::from(i16::from_le_bytes([block[4 * c], block[4 * c + 1]])),
                index: i32::from(block[4 * c + 2]).min(88),
            })
            .collect();
        let start = out.len();
        out.extend(st.iter().map(|s| s.sample as i16));
        let body = &block[4 * channels..];
        let groups = body.len() / (4 * channels);
        out.resize(start + channels * (1 + 8 * groups), 0);
        for g in 0..groups {
            for (c, s) in st.iter_mut().enumerate() {
                let word = &body[(g * channels + c) * 4..][..4];
                for (k, &b) in word.iter().enumerate() {
                    for (h, nib) in [b & 0x0F, b >> 4].into_iter().enumerate() {
                        let frame = 1 + g * 8 + k * 2 + h;
                        out[start + frame * channels + c] = s.next(nib);
                    }
                }
            }
        }
    }
    out
}

/// Microsoft ADPCM (format 2): blocks of `align` bytes, each channel's predictor, delta and
/// two first samples (the older first), then nibbles high first, channels in turn.
fn ms_adpcm(data: &[u8], channels: usize, align: usize, fmt: &[u8]) -> Vec<i16> {
    const ADAPT: [i32; 16] = [
        230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
    ];
    let mut coefs: Vec<(i32, i32)> = vec![
        (256, 0),
        (512, -256),
        (0, 0),
        (192, 64),
        (240, 0),
        (460, -208),
        (392, -232),
    ];
    // The file's own coefficients, after the samples per block.
    if fmt.len() >= 22 {
        let n = usize::from(u16::from_le_bytes([fmt[20], fmt[21]]));
        let table: Vec<(i32, i32)> = fmt[22..]
            .as_chunks::<4>()
            .0
            .iter()
            .take(n)
            .map(|c| {
                (
                    i32::from(i16::from_le_bytes([c[0], c[1]])),
                    i32::from(i16::from_le_bytes([c[2], c[3]])),
                )
            })
            .collect();
        if !table.is_empty() {
            coefs = table;
        }
    }
    let head = 7 * channels;
    let mut out = Vec::new();
    for block in data.chunks(align.max(1)) {
        if block.len() < head {
            break;
        }
        let word = |o: usize| i32::from(i16::from_le_bytes([block[o], block[o + 1]]));
        // (coefficients, delta, sample 1, sample 2) a channel.
        let mut st: Vec<((i32, i32), i32, i32, i32)> = (0..channels)
            .map(|c| {
                let p = usize::from(block[c]).min(coefs.len() - 1);
                (
                    coefs[p],
                    word(channels + 2 * c),
                    word(3 * channels + 2 * c),
                    word(5 * channels + 2 * c),
                )
            })
            .collect();
        out.extend(st.iter().map(|s| s.3 as i16));
        out.extend(st.iter().map(|s| s.2 as i16));
        let mut c = 0;
        for &b in &block[head..] {
            for nib in [b >> 4, b & 0x0F] {
                let ((c1, c2), delta, s1, s2) = &mut st[c];
                let signed = i32::from(nib as i8) << 28 >> 28;
                let pred = (*s1 * *c1 + *s2 * *c2) / 256 + signed * *delta;
                let v = pred.clamp(-32768, 32767);
                *s2 = *s1;
                *s1 = v;
                *delta = (ADAPT[usize::from(nib)] * *delta / 256).max(16);
                out.push(v as i16);
                c = (c + 1) % channels;
            }
        }
    }
    let whole = out.len() / channels * channels;
    out.truncate(whole);
    out
}

/// Apple's IMA4 (AIFF-C `ima4`): packets of 34 bytes a channel in turn, a 2-byte header (the
/// sample's top 9 bits, the step index) then 64 samples, low nibble first.
fn ima4(data: &[u8], channels: usize) -> Vec<i16> {
    let mut st = vec![
        Ima {
            sample: 0,
            index: 0
        };
        channels
    ];
    let mut out = Vec::new();
    for packet in data.chunks_exact(34 * channels) {
        let start = out.len();
        out.resize(start + 64 * channels, 0);
        for (c, s) in st.iter_mut().enumerate() {
            let p = &packet[34 * c..34 * c + 34];
            let head = u16::from_be_bytes([p[0], p[1]]);
            let predictor = i32::from((head & 0xFF80) as i16);
            let index = i32::from(head & 0x7F).min(88);
            // A packet continues the last one's sample when its header is within 127 of it
            // at the same step index.
            if s.index != index || (s.sample - predictor).abs() > 0x7F {
                *s = Ima {
                    sample: predictor,
                    index,
                };
            }
            for (k, &b) in p[2..].iter().enumerate() {
                out[start + (2 * k) * channels + c] = s.next(b & 0x0F);
                out[start + (2 * k + 1) * channels + c] = s.next(b >> 4);
            }
        }
    }
    out
}

fn aiff(b: &[u8]) -> Result<Decoded, ImportError> {
    let bad = || ImportError::SoundDecode("not an AIFF file this can read".into());
    if b.len() < 12 || &b[..4] != b"FORM" || !(&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
        return Err(bad());
    }
    let (mut comm, mut ssnd) = (None, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let size = u32::from_be_bytes(b[i + 4..i + 8].try_into().unwrap_or_default()) as usize;
        let body = &b[i + 8..(i + 8 + size).min(b.len())];
        match &b[i..i + 4] {
            b"COMM" => comm = Some(body),
            b"SSND" => ssnd = Some(body),
            _ => {}
        }
        i += 8 + size + (size & 1);
    }
    let (comm, ssnd) = (comm.ok_or_else(bad)?, ssnd.ok_or_else(bad)?);
    if comm.len() < 18 || ssnd.len() < 8 {
        return Err(bad());
    }
    let channels = u16::from_be_bytes([comm[0], comm[1]]);
    let bits = u16::from_be_bytes([comm[6], comm[7]]);
    let rate = extended(&comm[8..18]).round() as u32;
    // AIFC: 'NONE' is big-endian, 'sowt' little-endian, 'fl32'/'fl64' float; μ-law, A-law and IMA4
    // become 16-bit.
    let kind = comm.get(18..22).unwrap_or(b"NONE");
    let offset = u32::from_be_bytes(ssnd[0..4].try_into().unwrap_or_default()) as usize;
    let data = ssnd.get(8 + offset..).unwrap_or_default();
    match &kind.to_ascii_lowercase()[..] {
        b"none" | b"twos" | b"sowt" | b"raw " => pcm_samples(
            data,
            channels,
            rate,
            bits,
            false,
            kind != b"sowt",
            kind != b"raw ",
        ),
        b"fl32" => pcm_samples(data, channels, rate, 32, true, true, false),
        b"fl64" => pcm_samples(data, channels, rate, 64, true, true, false),
        b"ulaw" | b"alaw" => g711(data, channels, rate, kind.eq_ignore_ascii_case(b"ulaw")),
        b"ima4" => {
            let mut d = pcm_samples(&[], channels, rate, 16, false, true, false)?;
            d.samples = ima4(data, usize::from(channels));
            Ok(d)
        }
        _ => Err(ImportError::SoundDecode(format!(
            "AIFF-C compression '{}' can't be imported",
            String::from_utf8_lossy(kind)
        ))),
    }
}

/// A Sun/NeXT AU (`.au`, `.snd`) file: linear PCM of 8 to 32 bits, float, μ-law or A-law (legacy
/// 5.5 imports them as it does AIFF; μ-law and A-law become 16-bit).
fn au(b: &[u8]) -> Result<Decoded, ImportError> {
    let bad = || ImportError::SoundDecode("not an AU file this can read".into());
    if b.len() < 24 || &b[..4] != b".snd" {
        return Err(bad());
    }
    let word = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap_or_default());
    let offset = (word(4) as usize).max(24).min(b.len());
    let size = word(8);
    let encoding = word(12);
    let rate = word(16);
    let channels = u16::try_from(word(20)).map_err(|_| bad())?;
    let end = if size == u32::MAX {
        b.len()
    } else {
        (offset + size as usize).min(b.len())
    };
    let data = &b[offset..end];
    match encoding {
        // μ-law and A-law, 8 bits a sample.
        1 | 27 => {
            let mut d = pcm_samples(&[], channels, rate, 16, false, true, false)?;
            d.samples = data
                .iter()
                .map(|&v| if encoding == 1 { ulaw(v) } else { alaw(v) })
                .collect();
            Ok(d)
        }
        2..=5 => pcm_samples(
            data,
            channels,
            rate,
            8 * (encoding as u16 - 1),
            false,
            true,
            true,
        ),
        6 => pcm_samples(data, channels, rate, 32, true, true, false),
        _ => Err(ImportError::SoundDecode(format!(
            "AU encoding {encoding} can't be imported"
        ))),
    }
}

/// G.711 μ-law to 16-bit linear.
pub(crate) fn ulaw(v: u8) -> i16 {
    let u = !v;
    let t = ((i32::from(u & 0x0F) << 3) + 0x84) << ((u & 0x70) >> 4);
    (if u & 0x80 != 0 { 0x84 - t } else { t - 0x84 }) as i16
}

/// G.711 A-law to 16-bit linear.
pub(crate) fn alaw(v: u8) -> i16 {
    let a = v ^ 0x55;
    let mut t = i32::from(a & 0x0F) << 4;
    let seg = (a & 0x70) >> 4;
    match seg {
        0 => t += 8,
        1 => t += 0x108,
        _ => t = (t + 0x108) << (seg - 1),
    }
    (if a & 0x80 != 0 { t } else { -t }) as i16
}

/// An 80-bit IEEE extended float (AIFF's sample rate).
fn extended(b: &[u8]) -> f64 {
    let exp = i32::from(u16::from_be_bytes([b[0], b[1]]) & 0x7FFF);
    let mant = u64::from_be_bytes(b[2..10].try_into().unwrap_or_default());
    if mant == 0 {
        return 0.0;
    }
    mant as f64 * 2f64.powi(exp - 16383 - 63)
}

/// PCM data of `bits` per sample as legacy 5.5 keeps it: 8-bit unsigned as it is (AIFF's signed
/// 8-bit moved by 128), 16-bit as it is, 24/32-bit shifted down, float × 32767 truncated.
fn pcm_samples(
    data: &[u8],
    channels: u16,
    rate: u32,
    bits: u16,
    float: bool,
    big_endian: bool,
    signed8: bool,
) -> Result<Decoded, ImportError> {
    if channels == 0 || channels > 2 || rate == 0 {
        return Err(ImportError::SoundDecode(format!(
            "{channels} channels at {rate} Hz can't be imported"
        )));
    }
    let width = usize::from(bits.div_ceil(8));
    let word = |c: &[u8]| -> i32 {
        let mut v = 0i64;
        for k in 0..c.len() {
            let byte = if big_endian { c[k] } else { c[c.len() - 1 - k] };
            v = (v << 8) | i64::from(byte);
        }
        // Sign-extend from the sample's width.
        let shift = 64 - 8 * c.len() as u32;
        ((v << shift) >> shift) as i32
    };
    let mut d = Decoded {
        rate,
        channels,
        samples: Vec::new(),
        raw8: None,
    };
    match (width, float) {
        (1, _) => {
            let raw: Vec<u8> = if signed8 {
                data.iter().map(|&b| b.wrapping_add(128)).collect()
            } else {
                data.to_vec()
            };
            d.samples = raw.iter().map(|&b| (i16::from(b) - 128) << 8).collect();
            d.raw8 = Some(raw);
        }
        (2, false) => {
            d.samples = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| word(c.as_slice()) as i16)
                .collect()
        }
        (3, false) => {
            d.samples = data
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| (word(c.as_slice()) >> 8) as i16)
                .collect()
        }
        (4, false) => {
            d.samples = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| (word(c.as_slice()) >> 16) as i16)
                .collect()
        }
        (4, true) => {
            d.samples = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| {
                    let v = f32::from_bits(word(c.as_slice()) as u32);
                    (f64::from(v) * 32767.0).clamp(-32768.0, 32767.0) as i16
                })
                .collect();
        }
        (8, true) => {
            d.samples = data
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| {
                    let v = if big_endian {
                        f64::from_be_bytes(*c)
                    } else {
                        f64::from_le_bytes(*c)
                    };
                    (v * 32767.0).clamp(-32768.0, 32767.0) as i16
                })
                .collect();
        }
        _ => {
            return Err(ImportError::SoundDecode(format!(
                "{bits}-bit samples can't be imported"
            )));
        }
    }
    let whole = d.samples.len() / usize::from(channels) * usize::from(channels);
    d.samples.truncate(whole);
    if let Some(r) = &mut d.raw8 {
        r.truncate(whole);
    }
    Ok(d)
}

/// An MP3's frames: where they start (after an ID3v2 tag), their offsets and sizes, and
/// the first frame's header facts.
#[derive(Debug)]
struct Mp3 {
    start: usize,
    frames: Vec<(usize, usize)>,
    rate: u32,
    stereo: bool,
    first_kbps: u32,
    /// Samples per frame (1152, or 576 below 32 kHz).
    spf: u32,
}

/// An MPEG audio Layer III header at `b[0..4]`: (rate, stereo, kbps, frame size, samples).
fn mp3_header(b: &[u8]) -> Option<(u32, bool, u32, usize, u32)> {
    if b.len() < 4 || b[0] != 0xFF || b[1] & 0xE0 != 0xE0 || (b[1] >> 1) & 3 != 1 {
        return None;
    }
    let version = (b[1] >> 3) & 3; // 3: MPEG-1, 2: MPEG-2, 0: MPEG-2.5
    let rate_base = [44100, 48000, 32000, 0][usize::from((b[2] >> 2) & 3)];
    let (rate, table) = match version {
        3 => (rate_base, 0),
        2 => (rate_base / 2, 1),
        0 => (rate_base / 4, 1),
        _ => return None,
    };
    const KBPS: [[u32; 15]; 2] = [
        [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ];
    let index = usize::from(b[2] >> 4);
    if rate == 0 || index == 0 || index == 15 {
        return None;
    }
    let kbps = KBPS[table][index];
    let pad = usize::from((b[2] >> 1) & 1);
    let (coef, spf) = if version == 3 { (144, 1152) } else { (72, 576) };
    let size = coef * kbps as usize * 1000 / rate as usize + pad;
    Some((rate, b[3] >> 6 != 3, kbps, size, spf))
}

fn mp3(b: &[u8]) -> Option<Mp3> {
    let mut i = 0;
    if b.len() >= 10 && &b[..3] == b"ID3" {
        let s = |k: usize| usize::from(b[k] & 0x7F);
        i = 10 + ((s(6) << 21) | (s(7) << 14) | (s(8) << 7) | s(9));
        if b[5] & 0x10 != 0 {
            i += 10; // footer
        }
    }
    let start = i;
    // The first header with another where its size says.
    while i + 4 <= b.len() {
        if let Some((_, _, _, size, _)) = mp3_header(&b[i..])
            && (i + size + 4 > b.len() || mp3_header(&b[i + size..]).is_some())
        {
            break;
        }
        i += 1;
    }
    let (rate, stereo, first_kbps, _, spf) = mp3_header(b.get(i..)?)?;
    let mut frames = Vec::new();
    // A last frame cut short still counts (hz400s's runs into its ID3v1 tag; legacy 5.5 counts it,
    // and its cache is silent there).
    while let Some((_, _, _, size, _)) = b.get(i..).and_then(mp3_header) {
        frames.push((i, size));
        i += size;
    }
    Some(Mp3 {
        start,
        frames,
        rate,
        stereo,
        first_kbps,
        spf,
    })
}

/// MP3 data decoded: (rate, channels, interleaved samples, frames decoded).
pub fn decode_mp3(data: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    let mut dec = rusty_mp3::Mp3Decoder::new();
    dec.push(data);
    dec.flush();
    let (mut rate, mut channels) = (0, 1);
    let mut out = Vec::new();
    while let Ok(f) = dec.next_frame() {
        rate = f.sample_rate;
        channels = f.channels.max(1);
        out.extend(
            f.samples
                .iter()
                .map(|&s| (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16),
        );
    }
    (rate > 0).then_some((rate, channels, out))
}

/// The library rate a sound at `rate` is kept at: itself, or the highest below it.
fn swf_rate(rate: u32) -> u32 {
    RATES
        .iter()
        .rev()
        .map(|r| r.0)
        .find(|&r| r <= rate || r == 5512)
        .unwrap_or(5512)
}

/// Resampled by linear interpolation to `dst`, `ceil(n · dst / src) − 10` long as legacy 5.5's are.
fn resample(d: &Decoded, dst: u32) -> Decoded {
    let ch = usize::from(d.channels);
    let n = d.samples.len() / ch;
    // The length counts 5 kHz as 5512 Hz, the steps as 5512.5 (11025 / 2).
    let len = ((n as f64 * f64::from(dst) / f64::from(d.rate)).ceil() as usize).saturating_sub(10);
    let step_rate = if dst == 5512 { 5512.5 } else { f64::from(dst) };
    let ratio = f64::from(d.rate) / step_rate;
    let mut out = Vec::with_capacity(len * ch);
    for i in 0..len {
        let t = i as f64 * ratio;
        let j = (t as usize).min(n.saturating_sub(1));
        let f = t - j as f64;
        for c in 0..ch {
            let a = f64::from(d.samples[j * ch + c]);
            let b = f64::from(d.samples[(j + 1).min(n - 1) * ch + c]);
            out.push((a + (b - a) * f).round() as i16);
        }
    }
    let raw8 = d
        .raw8
        .as_ref()
        .map(|_| out.iter().map(|&s| ((s >> 8) + 128) as u8).collect());
    Decoded {
        rate: dst,
        channels: d.channels,
        samples: out,
        raw8,
    }
}

/// The waveform cache legacy 5.5 keeps after an MP3's data: a byte (1), then one unsigned 8-bit
/// sample per channel every `rate / 5512` frames, `128 + (s >> 8)`: the frames' average for stereo,
/// the first frame for mono. Returns (cache, cached samples).
fn waveform_cache(samples: &[i16], channels: u16, rate: u32, frames: usize) -> (Vec<u8>, u64) {
    let ch = usize::from(channels.max(1));
    let step = (rate / 5512).max(1) as usize;
    let count = frames / step;
    let at = |f: usize, c: usize| i32::from(samples.get(f * ch + c).copied().unwrap_or(0));
    let mut out = Vec::with_capacity(1 + count * ch);
    out.push(1);
    for i in 0..count {
        for c in 0..ch {
            let v = if ch == 2 {
                (0..step)
                    .map(|t| at(i * step + t, c))
                    .sum::<i32>()
                    .div_euclid(step as i32)
            } else {
                at(i * step, c)
            };
            out.push((128 + (v >> 8)) as u8);
        }
    }
    (out, count as u64)
}

/// What an imported sound file becomes: its `.dat` and the item's sound attributes.
struct Imported {
    dat: Vec<u8>,
    format: String,
    sample_count: u64,
    /// Kept as MP3: (data length, cache format, cached samples).
    mp3: Option<(u64, Option<String>, u64)>,
}

fn convert(bytes: &[u8]) -> Result<Imported, ImportError> {
    let decoded = if bytes.starts_with(b"RIFF") {
        wav(bytes)?
    } else if bytes.starts_with(b"FORM") {
        aiff(bytes)?
    } else if bytes.starts_with(b".snd") {
        au(bytes)?
    } else {
        let m = mp3(bytes).ok_or(ImportError::SoundFormat)?;
        let keep = RATES[1..].iter().any(|r| r.0 == m.rate) && m.first_kbps <= 160;
        if keep {
            let data = &bytes[m.start..];
            let sample_count = m.frames.len() as u64 * u64::from(m.spf);
            let (rate, channels, samples) = decode_mp3(data).unwrap_or((m.rate, 1, Vec::new()));
            let (cache, cached) = waveform_cache(&samples, channels, rate, sample_count as usize);
            let mut dat = data.to_vec();
            dat.extend(cache);
            return Ok(Imported {
                dat,
                format: format_name(m.rate, true, m.stereo),
                sample_count,
                mp3: Some((
                    data.len() as u64,
                    m.stereo.then(|| "5kHz 8bit Stereo".to_owned()),
                    cached,
                )),
            });
        }
        let (rate, channels, mut samples) =
            decode_mp3(&bytes[m.start..]).ok_or(ImportError::SoundFormat)?;
        // At a library rate legacy 5.5's decoding stops a frame short.
        if swf_rate(rate) == rate {
            let keep = samples
                .len()
                .saturating_sub(m.spf as usize * usize::from(channels));
            samples.truncate(keep);
        }
        Decoded {
            rate,
            channels,
            samples,
            raw8: None,
        }
    };
    let dst = swf_rate(decoded.rate);
    // 5 kHz files are resampled even at 5512 Hz, losing their 10 samples (w5m.wav).
    let d = if dst == decoded.rate && dst != 5512 {
        decoded
    } else {
        resample(&decoded, dst)
    };
    let pcm = Pcm {
        rate: d.rate,
        channels: d.channels,
        samples: d.samples,
        raw8: d.raw8,
    };
    Ok(Imported {
        dat: pcm.bytes(),
        format: pcm.format(),
        sample_count: pcm.frames() as u64,
        mp3: None,
    })
}

/// Whether `name` is a sound file Import takes (by its extension).
pub fn is_sound_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".wav", ".aif", ".aiff", ".aifc", ".mp3", ".au", ".snd"]
        .iter()
        .any(|e| lower.ends_with(e))
}

/// File ▸ Import of a WAV, AIFF or MP3 `bytes` (from `source`, a file path or name; `now`:
/// Unix seconds): a `DOMSoundItem` and its `bin/*.dat` in the library, as legacy 5.5 writes them.
/// Sounds go into the library whether imported to the stage or not, as in legacy 5.5.
/// Returns the command and the item's name.
pub fn import_sound(
    doc: &Document,
    source: &str,
    bytes: &[u8],
    now: u64,
) -> Result<(Command, String), ImportError> {
    let file = source
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source)
        .to_owned();
    let im = convert(bytes)?;
    let mut media = doc
        .dom
        .media
        .clone()
        .unwrap_or_else(|| ide_model::List::new("media"));
    let name = crate::free_media_name(&media, &file);
    let href = crate::next_data_href(&media, now);
    let mut item = LibItem {
        kind: "DOMSoundItem".into(),
        name: Some(name.clone()),
        item_id: Some(format!("{now:08x}-{:08x}", media.iter().count() + 1)),
        source_external_filepath: Some(source.to_owned()),
        source_last_imported: Some(now),
        external_file_crc32: Some(u64::from(ide_xfl::zip::crc32(bytes))),
        external_file_size: Some(bytes.len() as u64),
        href: Some(name.clone()),
        sound_data_href: Some(href.clone()),
        format: Some(im.format),
        sample_count: Some(im.sample_count),
        ..Default::default()
    };
    if let Some((len, cache_format, cached)) = im.mp3 {
        item.export_format = Some(1);
        item.export_bits = Some(7);
        item.data_length = Some(len);
        item.export_native = Some(true);
        item.cache_format = cache_format;
        item.cached_sample_count = Some(cached);
    }
    media.push(item);
    Ok((
        Command::SetLibrary {
            media: Some(media),
            files: vec![(format!("bin/{href}"), Some(im.dat.into()))],
        },
        name,
    ))
}

/// Sound Properties ▸ Import… or Update: library sound `name`'s data read from `bytes`
/// (file `source`), the item keeping its name, linkage and compression unless the new data
/// can't use it (imported MP3 quality on a sound that isn't MP3 any more).
pub fn replace(
    doc: &Document,
    name: &str,
    source: &str,
    bytes: &[u8],
    now: u64,
) -> Result<Command, ImportError> {
    let im = convert(bytes)?;
    let mut media = doc.dom.media.clone().ok_or(crate::Error::NoElement)?;
    let href = crate::next_data_href(&media, now);
    let it = media
        .iter_mut()
        .find(|m| m.kind == "DOMSoundItem" && m.name.as_deref() == Some(name))
        .ok_or(crate::Error::NoElement)?;
    let old = it.sound_data_href.replace(href.clone());
    it.source_external_filepath = Some(source.to_owned());
    it.source_last_imported = Some(now);
    it.external_file_crc32 = Some(u64::from(ide_xfl::zip::crc32(bytes)));
    it.external_file_size = Some(bytes.len() as u64);
    it.format = Some(im.format);
    it.sample_count = Some(im.sample_count);
    match im.mp3 {
        Some((len, cache_format, cached)) => {
            it.data_length = Some(len);
            it.cache_format = cache_format;
            it.cached_sample_count = Some(cached);
        }
        None => {
            it.data_length = None;
            it.cache_format = None;
            it.cached_sample_count = None;
            if it.export_native == Some(true) {
                it.export_native = None;
                it.export_format = None;
                it.export_bits = None;
            }
        }
    }
    let mut files = vec![(format!("bin/{href}"), Some(im.dat.into()))];
    if let Some(o) = old {
        files.push((format!("bin/{o}"), None));
    }
    Ok(Command::SetLibrary {
        media: Some(media),
        files,
    })
}

/// A library sound's audio, decoded (an MP3 kept as MP3 decoded at its own rate).
pub fn samples(doc: &Document, it: &LibItem) -> Option<Pcm> {
    let bytes = doc
        .other
        .get(&format!("bin/{}", it.sound_data_href.as_deref()?))?;
    if let Some(n) = it.data_length {
        let data = bytes.get(..(n as usize).min(bytes.len()))?;
        let (rate, channels, samples) = decode_mp3(data)?;
        return Some(Pcm {
            rate,
            channels,
            samples,
            raw8: None,
        });
    }
    let (rate, sixteen, stereo) = parse_format(it.format.as_deref()?)?;
    let channels = if stereo { 2 } else { 1 };
    Some(if sixteen {
        Pcm {
            rate,
            channels,
            samples: bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect(),
            raw8: None,
        }
    } else {
        Pcm {
            rate,
            channels,
            samples: bytes.iter().map(|&b| (i16::from(b) - 128) << 8).collect(),
            raw8: Some(bytes.to_vec()),
        }
    })
}

/// A library sound's facts: (rate, 16-bit, stereo, length in seconds, stored bytes).
pub fn info(doc: &Document, it: &LibItem) -> Option<(u32, bool, bool, f64, usize)> {
    let (rate, sixteen, stereo) = parse_format(it.format.as_deref()?)?;
    let secs = it.sample_count.unwrap_or(0) as f64 / f64::from(rate);
    let bytes = match it.data_length {
        Some(n) => n as usize,
        None => doc
            .other
            .get(&format!("bin/{}", it.sound_data_href.as_deref()?))
            .map_or(0, |b| b.len()),
    };
    Some((rate, sixteen, stereo, secs, bytes))
}

/// `44 kHz Stereo 16 Bit 2.5 s 39.3 kB`: the info line of Sound Properties and of a
/// frame's Properties panel.
pub fn info_line(doc: &Document, it: &LibItem) -> String {
    let Some((rate, sixteen, stereo, secs, bytes)) = info(doc, it) else {
        return String::new();
    };
    format!(
        "{} kHz {} {} Bit {:.1} s {:.1} kB",
        rate_khz(rate),
        if stereo { "Stereo" } else { "Mono" },
        if sixteen { 16 } else { 8 },
        secs,
        bytes as f64 / 1000.0
    )
}

/// "5", "11", "22" or "44".
pub fn rate_khz(rate: u32) -> String {
    RATES
        .iter()
        .find(|r| r.0 == rate)
        .map_or_else(|| (rate / 1000).to_string(), |r| r.1.to_owned())
}

// ---------------------------------------------------------------------------------------
// Sound Properties

/// MP3 encoding quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mp3Quality {
    Fast,
    Medium,
    Best,
}

impl Mp3Quality {
    pub const ALL: [Mp3Quality; 3] = [Mp3Quality::Fast, Mp3Quality::Medium, Mp3Quality::Best];

    pub fn label(self) -> &'static str {
        match self {
            Mp3Quality::Fast => "Fast",
            Mp3Quality::Medium => "Medium",
            Mp3Quality::Best => "Best",
        }
    }

    fn code(self) -> u32 {
        match self {
            Mp3Quality::Fast => 0,
            Mp3Quality::Medium => 2,
            Mp3Quality::Best => 4,
        }
    }

    fn from_code(c: u32) -> Self {
        match c & 6 {
            0 => Mp3Quality::Fast,
            2 => Mp3Quality::Medium,
            _ => Mp3Quality::Best,
        }
    }
}

/// A sound's compression, as Sound Properties (and Publish Settings' Sound Settings) set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    /// Publish Settings' event setting (Sound Properties only).
    Default,
    /// Publish Settings' Sound Settings only: the sounds are left out.
    Disable,
    /// An imported MP3 as it is ("Use imported MP3 quality").
    ImportedMp3,
    Adpcm {
        bits: u8,
        rate: u32,
        mono: bool,
    },
    Mp3 {
        kbps: u32,
        quality: Mp3Quality,
        mono: bool,
    },
    Raw {
        rate: u32,
        mono: bool,
    },
    Speech {
        rate: u32,
    },
}

fn rate_index(rate: u32) -> u32 {
    RATES.iter().position(|r| r.0 == rate).unwrap_or(1) as u32
}

impl Compression {
    /// The menu's name: Default, Disable, ADPCM, MP3, Raw or Speech.
    pub fn kind(self) -> &'static str {
        match self {
            Compression::Default => "Default",
            Compression::Disable => "Disable",
            Compression::ImportedMp3 | Compression::Mp3 { .. } => "MP3",
            Compression::Adpcm { .. } => "ADPCM",
            Compression::Raw { .. } => "Raw",
            Compression::Speech { .. } => "Speech",
        }
    }

    /// The settings a choice of the menu starts with (legacy 5.5's: ADPCM 4 bit 22 kHz, MP3 16 kbps
    /// Fast, Raw and Speech 22 kHz and 11 kHz), converting stereo to mono.
    pub fn of_kind(kind: &str) -> Compression {
        match kind {
            "ADPCM" => Compression::Adpcm {
                bits: 4,
                rate: 22050,
                mono: true,
            },
            "MP3" => Compression::Mp3 {
                kbps: 16,
                quality: Mp3Quality::Fast,
                mono: true,
            },
            "Raw" => Compression::Raw {
                rate: 22050,
                mono: true,
            },
            "Speech" => Compression::Speech { rate: 11025 },
            "Disable" => Compression::Disable,
            _ => Compression::Default,
        }
    }

    /// A library sound's setting, from `exportFormat` / `exportBits` / `exportNative`.
    pub fn of_item(it: &LibItem) -> Compression {
        if it.export_native == Some(true) {
            return Compression::ImportedMp3;
        }
        let (Some(f), Some(b)) = (it.export_format, it.export_bits) else {
            return Compression::Default;
        };
        let rate = RATES[(f >> 2) as usize & 3].0;
        match b {
            0 => Compression::Raw {
                rate,
                mono: f & 1 == 0,
            },
            2..=5 => Compression::Adpcm {
                bits: b as u8,
                rate,
                mono: f & 1 == 0,
            },
            6..=17 => Compression::Mp3 {
                kbps: MP3_KBPS[(b - 6) as usize],
                quality: Mp3Quality::from_code(f),
                mono: f & 1 == 1,
            },
            18 => Compression::Speech { rate },
            _ => Compression::Default,
        }
    }

    /// The item's (exportFormat, exportBits, exportNative), `None` for Default.
    fn item_codes(self) -> Option<(u32, u32, bool)> {
        let pcm = |rate: u32, stereo: bool| (rate_index(rate) << 2) | 2 | u32::from(stereo);
        Some(match self {
            Compression::Default | Compression::Disable => return None,
            Compression::ImportedMp3 => (1, 7, true),
            Compression::Adpcm { bits, rate, mono } => (pcm(rate, !mono), u32::from(bits), false),
            Compression::Mp3 {
                kbps,
                quality,
                mono,
            } => (quality.code() | u32::from(mono), mp3_code(kbps), false),
            Compression::Raw { rate, mono } => (pcm(rate, !mono), 0, false),
            Compression::Speech { rate } => (pcm(rate, false), 18, false),
        })
    }

    /// Publish Settings' (…Format, …Compress) for this setting: rate × 2 + stereo for Raw, ADPCM
    /// and Speech, (quality | mono) - 1 for MP3 (so -1 for Fast stereo), (-1, 0) for Disable.
    pub fn publish_codes(self) -> (i32, u32) {
        let pcm = |rate: u32, stereo: bool| (rate_index(rate) * 2 + u32::from(stereo)) as i32;
        match self {
            Compression::Disable => (-1, 0),
            Compression::Default | Compression::ImportedMp3 => (0, 7),
            Compression::Adpcm { bits, rate, mono } => (pcm(rate, !mono), u32::from(bits)),
            Compression::Mp3 {
                kbps,
                quality,
                mono,
            } => (
                (quality.code() | u32::from(mono)) as i32 - 1,
                mp3_code(kbps),
            ),
            Compression::Raw { rate, mono } => (pcm(rate, !mono), 0),
            Compression::Speech { rate } => (pcm(rate, false), 18),
        }
    }

    /// A Publish Settings sound setting from its (…Format, …Compress).
    pub fn of_publish(format: i32, compress: u32) -> Compression {
        if (6..=17).contains(&compress) {
            return Compression::Mp3 {
                kbps: MP3_KBPS[(compress - 6) as usize],
                quality: Mp3Quality::from_code((format + 1).max(0) as u32),
                mono: format & 1 == 0,
            };
        }
        if format < 0 {
            return Compression::Disable;
        }
        let f = format as u32;
        let rate = RATES[((f >> 1) & 3) as usize].0;
        match compress {
            0 => Compression::Raw {
                rate,
                mono: f & 1 == 0,
            },
            2..=5 => Compression::Adpcm {
                bits: compress as u8,
                rate,
                mono: f & 1 == 0,
            },
            18 => Compression::Speech { rate },
            _ => Compression::Mp3 {
                kbps: 16,
                quality: Mp3Quality::Fast,
                mono: true,
            },
        }
    }

    /// Publish Settings' text for it: `MP3, 16 kbps, Mono`, `ADPCM, 11 kHz, 4 bit, Mono`,
    /// `Raw, 22 kHz, Stereo`, `Speech, 44 kHz, Mono`, `Disable`.
    pub fn publish_text(self) -> String {
        let ch = |mono: bool| if mono { "Mono" } else { "Stereo" };
        match self {
            Compression::Disable => "Disable".into(),
            Compression::Default | Compression::ImportedMp3 => "MP3, 16 kbps, Mono".into(),
            Compression::Adpcm { bits, rate, mono } => {
                format!("ADPCM, {} kHz, {bits} bit, {}", rate_khz(rate), ch(mono))
            }
            Compression::Mp3 { kbps, mono, .. } => {
                format!("MP3, {kbps} kbps, {}", ch(mono || kbps < 20))
            }
            Compression::Raw { rate, mono } => format!("Raw, {} kHz, {}", rate_khz(rate), ch(mono)),
            Compression::Speech { rate } => format!("Speech, {} kHz, Mono", rate_khz(rate)),
        }
    }

    /// The exported size of `secs` of a sound (`stereo` source) and its bit rate: the estimate line
    /// of Sound Properties (`88 kbps Mono 27.1 kB, 68.9% of original`), with `stored` the sound's
    /// stored bytes. `None` for Default (imported MP3 quality shows MP3 16 kbps's, as legacy 5.5
    /// does).
    pub fn estimate(self, secs: f64, stereo: bool, stored: usize) -> Option<String> {
        let (kbps, out_stereo) = match self {
            Compression::Default | Compression::Disable => return None,
            // Legacy 5.5 shows MP3's first setting here (props-mp3-imported.png).
            Compression::ImportedMp3 => (16.0, false),
            Compression::Adpcm { bits, rate, mono } => {
                let st = stereo && !mono;
                (
                    f64::from(rate) * f64::from(bits) * if st { 2.0 } else { 1.0 } / 1000.0,
                    st,
                )
            }
            Compression::Mp3 { kbps, mono, .. } => (f64::from(kbps), stereo && !mono && kbps >= 20),
            Compression::Raw { rate, mono } => {
                let st = stereo && !mono;
                (
                    f64::from(rate) * 16.0 * if st { 2.0 } else { 1.0 } / 1000.0,
                    st,
                )
            }
            Compression::Speech { rate } => (f64::from(rate) * 4.0 / 1000.0, false),
        };
        let bytes = kbps * 1000.0 * secs / 8.0;
        let pct = if stored > 0 {
            bytes / stored as f64 * 100.0
        } else {
            0.0
        };
        Some(format!(
            "{} kbps {} {:.1} kB, {:.1}% of original",
            kbps as u32,
            if out_stereo { "Stereo" } else { "Mono" },
            bytes / 1000.0,
            pct
        ))
    }
}

fn mp3_code(kbps: u32) -> u32 {
    MP3_KBPS.iter().position(|&k| k == kbps).unwrap_or(1) as u32 + 6
}

/// A sound's linkage (Sound Properties ▸ ActionScript): exported for ActionScript (in
/// frame 1 or not) under an identifier (ActionScript 2.0) or a class (3.0), and shared at
/// runtime (exported, or imported from `url`).
/// The base class ActionScript 3.0 gives a sound (Sound Properties fills it in; legacy 5.5 doesn't
/// write it).
pub const SOUND_BASE_CLASS: &str = "flash.media.Sound";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SoundLinkage {
    pub export_for_as: bool,
    pub export_in_first_frame: bool,
    pub identifier: String,
    pub class_name: String,
    pub base_class: String,
    pub export_for_rs: bool,
    pub import_for_rs: bool,
    pub url: String,
}

impl SoundLinkage {
    pub fn of(it: &LibItem) -> SoundLinkage {
        SoundLinkage {
            export_for_as: it.linkage_export_for_as == Some(true),
            export_in_first_frame: it.linkage_export_in_first_frame != Some(false),
            identifier: it.linkage_identifier.clone().unwrap_or_default(),
            class_name: it.linkage_class_name.clone().unwrap_or_default(),
            base_class: it.linkage_base_class.clone().unwrap_or_default(),
            export_for_rs: it.linkage_export_for_rs == Some(true),
            import_for_rs: it.linkage_import_for_rs == Some(true),
            url: it.linkage_url.clone().unwrap_or_default(),
        }
    }

    /// Writes it as legacy 5.5 does: nothing unless exported (or imported); "in frame 1" only when
    /// off; an import is never in frame 1.
    fn apply(&self, it: &mut LibItem) {
        let on = self.export_for_as;
        let import = self.import_for_rs && !on;
        let named = on || import;
        let text = |s: &str| (named && !s.trim().is_empty()).then(|| s.trim().to_owned());
        it.linkage_export_for_as = on.then_some(true);
        it.linkage_export_for_rs = (on && self.export_for_rs).then_some(true);
        it.linkage_import_for_rs = import.then_some(true);
        it.linkage_export_in_first_frame =
            ((on && !self.export_in_first_frame) || import).then_some(false);
        it.linkage_identifier = text(&self.identifier);
        it.linkage_class_name = text(&self.class_name);
        it.linkage_base_class = text(&self.base_class).filter(|b| on && b != SOUND_BASE_CLASS);
        it.linkage_url = text(&self.url).filter(|_| import || (on && self.export_for_rs));
    }
}

/// Sound Properties ▸ OK: library sound `name` set to `c` (Default removes the item's own
/// setting), with `linkage` if given. `None` if there is no such sound or nothing changes.
pub fn set_properties(
    doc: &Document,
    name: &str,
    c: Compression,
    linkage: Option<&SoundLinkage>,
    device: Option<&str>,
) -> Option<Command> {
    let mut media = doc.dom.media.clone()?;
    let it = media
        .iter_mut()
        .find(|m| m.kind == "DOMSoundItem" && m.name.as_deref() == Some(name))?;
    let before = it.clone();
    if let Some(l) = linkage {
        l.apply(it);
    }
    // The Device sound path, kept as typed (`deviceSoundHRef`); none when cleared.
    if let Some(d) = device {
        let d = d.trim();
        it.device_sound_href = (!d.is_empty()).then(|| d.to_owned());
    }
    match c.item_codes() {
        Some((f, b, native)) => {
            it.export_format = Some(f);
            it.export_bits = Some(b);
            it.export_native = native.then_some(true);
        }
        None => {
            it.export_format = None;
            it.export_bits = None;
            it.export_native = None;
        }
    }
    (*it != before).then_some(Command::SetLibrary {
        media: Some(media),
        files: Vec::new(),
    })
}

// ---------------------------------------------------------------------------------------
// A keyframe's sound

/// A sound's effect (Properties panel ▸ Effect), as `soundEffect` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Effect {
    #[default]
    None,
    LeftChannel,
    RightChannel,
    FadeLeftToRight,
    FadeRightToLeft,
    FadeIn,
    FadeOut,
    Custom,
}

impl Effect {
    pub const ALL: [Effect; 8] = [
        Effect::None,
        Effect::LeftChannel,
        Effect::RightChannel,
        Effect::FadeLeftToRight,
        Effect::FadeRightToLeft,
        Effect::FadeIn,
        Effect::FadeOut,
        Effect::Custom,
    ];

    /// The menu's name.
    pub fn label(self) -> &'static str {
        match self {
            Effect::None => "None",
            Effect::LeftChannel => "Left channel",
            Effect::RightChannel => "Right channel",
            Effect::FadeLeftToRight => "Fade to right",
            Effect::FadeRightToLeft => "Fade to left",
            Effect::FadeIn => "Fade in",
            Effect::FadeOut => "Fade out",
            Effect::Custom => "Custom",
        }
    }

    /// The `soundEffect` value (`None` is left out).
    pub fn attr(self) -> Option<&'static str> {
        Some(match self {
            Effect::None => return None,
            Effect::LeftChannel => "left channel",
            Effect::RightChannel => "right channel",
            Effect::FadeLeftToRight => "fade left to right",
            Effect::FadeRightToLeft => "fade right to left",
            Effect::FadeIn => "fade in",
            Effect::FadeOut => "fade out",
            Effect::Custom => "custom",
        })
    }

    pub fn of_attr(s: Option<&str>) -> Effect {
        Effect::ALL
            .into_iter()
            .find(|e| e.attr() == s)
            .unwrap_or(Effect::None)
    }

    /// The envelope legacy 5.5 gives the effect on a sound `len44` samples long at 44 kHz: one full
    /// point (none), one point on a channel, a point at each end (fades between channels), or full
    /// from / to a quarter in (fade in / out).
    pub fn envelope(self, len44: u32) -> Vec<EnvPoint> {
        const F: u16 = 32768;
        let p = |mark44, l, r| EnvPoint {
            mark44,
            left: l,
            right: r,
        };
        match self {
            Effect::None | Effect::Custom => vec![p(0, F, F)],
            Effect::LeftChannel => vec![p(0, F, 0)],
            Effect::RightChannel => vec![p(0, 0, F)],
            Effect::FadeLeftToRight => vec![p(0, F, 0), p(len44, 0, F)],
            Effect::FadeRightToLeft => vec![p(0, 0, F), p(len44, F, 0)],
            Effect::FadeIn => vec![p(0, 0, 0), p(len44 / 4, F, F)],
            Effect::FadeOut => vec![p(len44 / 4 * 3, F, F), p(len44, 0, 0)],
        }
    }
}

/// A sound's sync (Properties panel ▸ Sync), as `soundSync` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sync {
    #[default]
    Event,
    Start,
    Stop,
    Stream,
}

impl Sync {
    pub const ALL: [Sync; 4] = [Sync::Event, Sync::Start, Sync::Stop, Sync::Stream];

    pub fn label(self) -> &'static str {
        match self {
            Sync::Event => "Event",
            Sync::Start => "Start",
            Sync::Stop => "Stop",
            Sync::Stream => "Stream",
        }
    }

    /// The `soundSync` value (`Event` is left out).
    pub fn attr(self) -> Option<&'static str> {
        Some(match self {
            Sync::Event => return None,
            Sync::Start => "start",
            Sync::Stop => "stop",
            Sync::Stream => "stream",
        })
    }

    pub fn of_attr(s: Option<&str>) -> Sync {
        Sync::ALL
            .into_iter()
            .find(|e| e.attr() == s)
            .unwrap_or(Sync::Event)
    }
}

/// One envelope point: where (in samples at 44 kHz) and the left and right levels (32768
/// is full).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvPoint {
    pub mark44: u32,
    pub left: u16,
    pub right: u16,
}

/// A keyframe's sound settings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameSound {
    pub name: String,
    pub effect: Effect,
    pub sync: Sync,
    /// Loop instead of repeating `repeat` times.
    pub looping: bool,
    pub repeat: u32,
    pub envelope: Vec<EnvPoint>,
    /// Edit Envelope's in and out points, in samples at 44 kHz.
    pub in_point: Option<u32>,
    pub out_point: Option<u32>,
}

impl FrameSound {
    /// A frame's sound, if it has one.
    pub fn of(f: &Frame) -> Option<FrameSound> {
        let name = f.sound_name.clone()?;
        let attr = |k: &str| {
            f.extra
                .attrs
                .iter()
                .find(|(a, _)| a == k)
                .and_then(|(_, v)| v.parse::<u32>().ok())
        };
        let envelope = f
            .sound_envelope
            .as_ref()
            .map(|e| {
                e.children_named("SoundEnvelopePoint")
                    .map(|p| {
                        let n =
                            |k: &str| p.attr(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                        EnvPoint {
                            mark44: n("mark44"),
                            left: n("level0").min(32768) as u16,
                            right: n("level1").min(32768) as u16,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(FrameSound {
            name,
            effect: Effect::of_attr(f.sound_effect.as_deref()),
            sync: Sync::of_attr(f.sound_sync.as_deref()),
            looping: f.sound_loop_mode.as_deref() == Some("loop"),
            repeat: f.sound_loop.unwrap_or(1),
            envelope,
            in_point: attr("inPoint44"),
            out_point: attr("outPoint44"),
        })
    }

    /// The settings a sound first gets on a frame: event, repeat once, no effect.
    pub fn new(name: &str) -> FrameSound {
        FrameSound {
            name: name.to_owned(),
            repeat: 1,
            envelope: Effect::None.envelope(0),
            ..Default::default()
        }
    }

    /// Writes these settings onto a frame (`None` clears its sound), as legacy 5.5 does:
    /// `soundEffect`, `soundName`, `soundSync`, `soundLoopMode`, `soundLoop`, and the envelope's
    /// points with zero levels and marks left out.
    pub fn apply(s: Option<&FrameSound>, f: &mut Frame) {
        f.extra
            .attrs
            .retain(|(k, _)| k != "inPoint44" && k != "outPoint44");
        let Some(s) = s else {
            f.sound_name = None;
            f.sound_effect = None;
            f.sound_sync = None;
            f.sound_loop_mode = None;
            f.sound_loop = None;
            f.sound_envelope = None;
            return;
        };
        f.sound_name = Some(s.name.clone());
        f.sound_effect = s.effect.attr().map(str::to_owned);
        f.sound_sync = s.sync.attr().map(str::to_owned);
        f.sound_loop_mode = s.looping.then(|| "loop".to_owned());
        f.sound_loop = if s.looping {
            Some(32767)
        } else {
            (s.repeat != 1).then_some(s.repeat)
        };
        for (k, v) in [("inPoint44", s.in_point), ("outPoint44", s.out_point)] {
            if let Some(v) = v {
                f.extra.attrs.push((k.to_owned(), v.to_string()));
            }
        }
        let mut env = Element::new("SoundEnvelope");
        for p in &s.envelope {
            let mut e = Element::new("SoundEnvelopePoint");
            if p.mark44 != 0 {
                e.set_attr("mark44", p.mark44.to_string());
            }
            if p.left != 0 {
                e.set_attr("level0", p.left.to_string());
            }
            if p.right != 0 {
                e.set_attr("level1", p.right.to_string());
            }
            env.children.push(Node::Element(e));
        }
        f.sound_envelope = Some(env);
    }
}

/// A library sound's length in samples at 44 kHz (envelope positions are in these).
pub fn length44(it: &LibItem) -> u32 {
    let rate = it
        .format
        .as_deref()
        .and_then(parse_format)
        .map_or(44100, |f| f.0);
    (it.sample_count.unwrap_or(0) * 44100 / u64::from(rate.max(1))) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sound Properties ▸ ActionScript, Export for ActionScript with what the dialog fills in, as
    /// legacy 5.5 saved it: `linkageExportForAS`, `linkageClassName`, no base class (the default)
    /// and no first-frame attribute.
    #[test]
    fn exported_sound_linkage_as_legacy() {
        let mut it = LibItem::default();
        SoundLinkage {
            export_for_as: true,
            export_in_first_frame: true,
            class_name: "tone22m.wav".into(),
            base_class: SOUND_BASE_CLASS.into(),
            ..Default::default()
        }
        .apply(&mut it);
        assert_eq!(it.linkage_export_for_as, Some(true));
        assert_eq!(it.linkage_class_name.as_deref(), Some("tone22m.wav"));
        assert_eq!(it.linkage_base_class, None);
        assert_eq!(it.linkage_export_in_first_frame, None);
        assert_eq!(it.linkage_export_for_rs, None);
        // Another base class is kept.
        SoundLinkage {
            export_for_as: true,
            export_in_first_frame: true,
            class_name: "Tone".into(),
            base_class: "my.Sound".into(),
            ..Default::default()
        }
        .apply(&mut it);
        assert_eq!(it.linkage_base_class.as_deref(), Some("my.Sound"));
    }

    /// G.711's standard values.
    #[test]
    fn g711_tables() {
        assert_eq!(ulaw(0xFF), 0);
        assert_eq!(ulaw(0x00), -32124);
        assert_eq!(ulaw(0x80), 32124);
        assert_eq!(alaw(0xD5), 8);
        assert_eq!(alaw(0x55), -8);
        assert_eq!(alaw(0xAA), 32256);
    }

    #[test]
    fn rates_and_formats() {
        assert_eq!(swf_rate(48000), 44100);
        assert_eq!(swf_rate(32000), 22050);
        assert_eq!(swf_rate(24000), 22050);
        assert_eq!(swf_rate(8000), 5512);
        assert_eq!(swf_rate(22050), 22050);
        assert_eq!(format_name(5512, true, false), "5kHz 16bit Mono");
        assert_eq!(
            parse_format("11kHz 8bit Stereo"),
            Some((11025, false, true))
        );
    }

    #[test]
    fn compression_codes_as_legacy_saves_them() {
        // As legacy 5.5 saved them in a document's sound items.
        let cases = [
            (
                Compression::Mp3 {
                    kbps: 32,
                    quality: Mp3Quality::Best,
                    mono: false,
                },
                (4, 10),
            ),
            (
                Compression::Mp3 {
                    kbps: 112,
                    quality: Mp3Quality::Medium,
                    mono: true,
                },
                (3, 15),
            ),
            (
                Compression::Mp3 {
                    kbps: 8,
                    quality: Mp3Quality::Fast,
                    mono: true,
                },
                (1, 6),
            ),
            (
                Compression::Adpcm {
                    bits: 3,
                    rate: 11025,
                    mono: false,
                },
                (7, 3),
            ),
            (
                Compression::Adpcm {
                    bits: 5,
                    rate: 44100,
                    mono: true,
                },
                (14, 5),
            ),
            (
                Compression::Raw {
                    rate: 5512,
                    mono: true,
                },
                (2, 0),
            ),
            (
                Compression::Raw {
                    rate: 22050,
                    mono: false,
                },
                (11, 0),
            ),
            (Compression::Speech { rate: 11025 }, (6, 18)),
            (Compression::Speech { rate: 44100 }, (14, 18)),
        ];
        for (c, (f, b)) in cases {
            assert_eq!(c.item_codes(), Some((f, b, false)), "{c:?}");
            let it = LibItem {
                export_format: Some(f),
                export_bits: Some(b),
                ..Default::default()
            };
            assert_eq!(Compression::of_item(&it), c);
        }
    }

    #[test]
    fn publish_settings_codes_and_text() {
        // As legacy 5.5's Publish Settings show them.
        for (f, c, text) in [
            (1, 4, "ADPCM, 5 kHz, 4 bit, Stereo"),
            (2, 4, "ADPCM, 11 kHz, 4 bit, Mono"),
            (7, 4, "ADPCM, 44 kHz, 4 bit, Stereo"),
            (0, 13, "MP3, 64 kbps, Mono"),
            (1, 13, "MP3, 64 kbps, Stereo"),
            (3, 13, "MP3, 64 kbps, Stereo"),
            (4, 13, "MP3, 64 kbps, Mono"),
            (6, 18, "Speech, 44 kHz, Mono"),
            (5, 0, "Raw, 22 kHz, Stereo"),
            (0, 7, "MP3, 16 kbps, Mono"),
            (-1, 0, "Disable"),
            (-1, 13, "MP3, 64 kbps, Stereo"),
        ] {
            let s = Compression::of_publish(f, c);
            assert_eq!(s.publish_text(), text, "{f} {c}");
            assert_eq!(s.publish_codes(), (f, c), "{text}");
        }
        // The qualities as chosen in the dialog.
        for (f, quality, mono) in [
            (-1, Mp3Quality::Fast, false),
            (0, Mp3Quality::Fast, true),
            (1, Mp3Quality::Medium, false),
            (2, Mp3Quality::Medium, true),
            (3, Mp3Quality::Best, false),
            (4, Mp3Quality::Best, true),
        ] {
            let kbps = 64;
            let c = Compression::Mp3 {
                kbps,
                quality,
                mono,
            };
            assert_eq!(c.publish_codes(), (f, 13));
            assert_eq!(Compression::of_publish(f, 13), c);
        }
    }

    #[test]
    fn estimates_as_sound_properties_shows_them() {
        // props-adpcm.png, props-mp3.png: hz400s.mp3, 108288 samples at 44.1 kHz, 39288 bytes.
        let secs = 108288.0 / 44100.0;
        let adpcm = Compression::Adpcm {
            bits: 4,
            rate: 22050,
            mono: true,
        };
        assert_eq!(
            adpcm.estimate(secs, true, 39288).unwrap(),
            "88 kbps Mono 27.1 kB, 68.9% of original"
        );
        let mp3 = Compression::Mp3 {
            kbps: 16,
            quality: Mp3Quality::Fast,
            mono: true,
        };
        assert_eq!(
            mp3.estimate(secs, true, 39288).unwrap(),
            "16 kbps Mono 4.9 kB, 12.5% of original"
        );
    }

    #[test]
    fn effect_envelopes() {
        // s23: fade in on 11025 samples at 22 kHz; m23: fade out on 85248 at 22 kHz.
        assert_eq!(
            Effect::FadeIn.envelope(22050)[1],
            EnvPoint {
                mark44: 5512,
                left: 32768,
                right: 32768
            }
        );
        let out = Effect::FadeOut.envelope(170496);
        assert_eq!((out[0].mark44, out[1].mark44), (127872, 170496));
    }
}
