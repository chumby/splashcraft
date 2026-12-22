//! Sounds as legacy 5.5 publishes them.
//!
//! - A library sound's data (`bin/<soundDataHRef>`) is 16-bit little-endian or 8-bit
//!   unsigned PCM, interleaved, as its `format` says; an imported MP3 kept as MP3
//!   (`dataLength` present) is its MP3 frames first (`dataLength` bytes), then a waveform
//!   cache.
//! - How a sound is exported: the item's own setting (`exportFormat`/`exportBits`, or
//!   `exportNative` for the imported MP3's quality), else Publish Settings' event setting
//!   (`EventFormat`/`EventCompress`, also used for every sound with Override sound settings).
//!   The compression codes: 0 Raw, 2–5 ADPCM bits, 7–17 MP3 bit rates (8…160 kbps), 18
//!   Speech.
//! - Rates are lowered as legacy 5.5 does: each channel halved by averaging pairs (truncating),
//!   then stereo mixed to mono the same way, the last 4 source frames dropped; the header's
//!   sample count stays the full one. ADPCM is legacy 5.5's bit for bit.
//! - MP3 is encoded by `rusty_mp3` (legacy 5.5's own encoder can't be matched): the same rates,
//!   bit rates and sizes, not the same bytes. Speech (Nellymoser) has no encoder here: it
//!   is published as MP3.
//! - Stream sounds always take Publish Settings' stream setting (legacy 5.5 ignores the item's),
//!   mono, at most 22 kHz; a timeline's stream layers are mixed into one stream.

use ide_model::Document;
use ide_model::library::LibItem;
use ide_model::timeline::Frame;

/// `rusty_mp3`'s encoder delay plus the decoder's (samples a player skips).
pub(crate) const MP3_DELAY: u32 = 528 + 529;

/// MP3 bit rates by compression code (7 = 16 kbps).
pub(crate) const KBPS: [u32; 12] = [8, 16, 20, 24, 32, 48, 56, 64, 80, 112, 128, 160];

/// Audio at a rate: 16-bit interleaved samples, and the 8-bit source bytes when they can be
/// written as they are.
#[derive(Debug, Clone)]
pub(crate) struct Pcm {
    pub rate: u32,
    pub channels: usize,
    pub data: Vec<i16>,
    pub raw8: Option<Vec<u8>>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels.max(1)
    }
}

/// A library sound's data.
#[derive(Debug, Clone)]
pub(crate) enum Source {
    Pcm(Pcm),
    /// MP3 frames as imported.
    Mp3 {
        data: Vec<u8>,
        rate: u32,
        stereo: bool,
    },
}

/// How a sound is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Codec {
    /// The imported MP3, as it is.
    Native,
    Raw,
    Adpcm(u8),
    Mp3(u32),
    Speech,
}

/// A sound's export: its codec, rate and channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Export {
    pub codec: Codec,
    pub rate: u32,
    pub stereo: bool,
}

/// Publish Settings' audio: (format, compression) for event and stream sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Audio {
    pub event: (u32, u32),
    pub stream: (u32, u32),
    pub override_sounds: bool,
    /// Compression "Disable" (format -1): the sounds these settings apply to are left out.
    pub event_disabled: bool,
    pub stream_disabled: bool,
}

impl Default for Audio {
    fn default() -> Self {
        Audio {
            event: (0, 7),
            stream: (0, 7),
            override_sounds: false,
            event_disabled: false,
            stream_disabled: false,
        }
    }
}

/// An extra (untyped) attribute of a frame.
pub(crate) fn frame_attr<'a>(f: &'a Frame, name: &str) -> Option<&'a str> {
    f.extra
        .attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// `"22kHz 16bit Mono"` → (rate, 16-bit, stereo).
pub(crate) fn parse_format(s: &str) -> Option<(u32, bool, bool)> {
    let mut parts = s.split_whitespace();
    let khz: u32 = parts.next()?.strip_suffix("kHz")?.parse().ok()?;
    let bits: u32 = parts.next()?.strip_suffix("bit")?.parse().ok()?;
    let stereo = parts.next()? == "Stereo";
    let rate = match khz {
        5 => 5512,
        11 => 11025,
        22 => 22050,
        44 => 44100,
        k => k * 1000,
    };
    Some((rate, bits == 16, stereo))
}

/// The rate code of a SWF sound format (5.5, 11, 22, 44 kHz).
fn rate_code(rate: u32) -> u8 {
    match rate {
        0..=8000 => 0,
        8001..=16000 => 1,
        16001..=32000 => 2,
        _ => 3,
    }
}

fn code_rate(code: u32) -> u32 {
    [5512, 11025, 22050, 44100][(code & 3) as usize]
}

/// The (rate, stereo) of an MPEG audio frame header at the start of `data`.
fn mp3_header(data: &[u8]) -> Option<(u32, bool)> {
    let i = data
        .windows(2)
        .position(|w| w[0] == 0xff && w[1] & 0xe0 == 0xe0)?;
    let h = data.get(i..i + 4)?;
    let version = (h[1] >> 3) & 3; // 0: 2.5, 2: 2, 3: 1
    let base = [44100, 48000, 32000, 0][((h[2] >> 2) & 3) as usize];
    let rate = match version {
        3 => base,
        2 => base / 2,
        0 => base / 4,
        _ => return None,
    };
    Some((rate, h[3] >> 6 != 3))
}

/// A library sound's data, from the document's `bin/` files.
pub(crate) fn source(doc: &Document, it: &LibItem) -> Option<Source> {
    let href = it.sound_data_href.as_deref()?;
    let bytes = doc.other.get(&format!("bin/{href}"))?;
    if let Some(n) = it.data_length.map(|n| n as usize) {
        let data = bytes.get(..n.min(bytes.len()))?.to_vec();
        let (rate, stereo) = mp3_header(&data).or_else(|| {
            let (r, _, s) = parse_format(it.format.as_deref()?)?;
            Some((r, s))
        })?;
        return Some(Source::Mp3 { data, rate, stereo });
    }
    let (rate, sixteen, stereo) = parse_format(it.format.as_deref()?)?;
    let channels = if stereo { 2 } else { 1 };
    Some(Source::Pcm(if sixteen {
        Pcm {
            rate,
            channels,
            data: bytes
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
            data: bytes.iter().map(|&b| (i16::from(b) - 128) << 8).collect(),
            raw8: Some(bytes.to_vec()),
        }
    }))
}

/// A source's audio as PCM (an MP3 decoded).
pub(crate) fn decode(src: &Source) -> Option<Pcm> {
    match src {
        Source::Pcm(p) => Some(p.clone()),
        Source::Mp3 { data, .. } => {
            let mut dec = rusty_mp3::Mp3Decoder::new();
            dec.push(data);
            dec.flush();
            let mut out = Vec::new();
            let (mut rate, mut channels) = (0, 1);
            while let Ok(f) = dec.next_frame() {
                rate = f.sample_rate;
                channels = usize::from(f.channels.max(1));
                out.extend(
                    f.samples
                        .iter()
                        .map(|&s| (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16),
                );
            }
            (rate > 0).then_some(Pcm {
                rate,
                channels,
                data: out,
                raw8: None,
            })
        }
    }
}

/// The source's rate and channels.
fn source_shape(src: &Source) -> (u32, bool) {
    match src {
        Source::Pcm(p) => (p.rate, p.channels == 2),
        Source::Mp3 { rate, stereo, .. } => (*rate, *stereo),
    }
}

/// The rate and channels a Publish Settings format code gives: rate × 2 + stereo for Raw, ADPCM and
/// Speech; bit 0 is stereo for MP3 as well (its dialog shows these). Codes past 7, which its
/// dialog doesn't make, as legacy 5.5 published them.
fn publish_rate(format: u32) -> (u32, bool) {
    match format {
        0..=7 => (code_rate(format >> 1), format & 1 == 1),
        10 => (11025, false),
        14 => (44100, false),
        f => (code_rate(f >> 2), f & 1 == 1),
    }
}

fn compress_codec(bits: u32) -> Codec {
    match bits {
        0 => Codec::Raw,
        2..=5 => Codec::Adpcm(bits as u8),
        6..=17 => Codec::Mp3(KBPS[(bits - 6) as usize]),
        18 => Codec::Speech,
        _ => Codec::Mp3(16),
    }
}

/// How legacy 5.5 encodes an MP3 setting: (sample rate, stereo, bit rate written), measured on a
/// 44 kHz stereo source at every bit rate:
/// - mono: up to 20 kbps at 11 kHz, 24–56 at 22 kHz (48 and 56 written as 40), 64 and up
///   at 44 kHz (160 written as 128);
/// - stereo: 20 and 24 kbps at 11 kHz, 48–64 at 22 kHz, 80 and up at 44 kHz; below 20
///   and at 32 kbps it is published mono.
///
/// Legacy 5.5 writes 20 kbps as alternating 24 and 16 kbps frames; ours is the encoder's choice.
fn mp3_shape(kbps: u32, stereo: bool) -> (u32, bool, u32) {
    match (kbps, stereo) {
        (20..=24, true) => (11025, true, kbps),
        (48..=64, true) => (22050, true, kbps),
        (80.., true) => (44100, true, kbps),
        _ if kbps <= 20 => (11025, false, kbps),
        _ if kbps <= 56 => (22050, false, kbps.min(40)),
        _ => (44100, false, kbps.min(128)),
    }
}

/// An MP3 bit rate's sample rate, mono.
fn mp3_rate(kbps: u32) -> u32 {
    mp3_shape(kbps, false).0
}

/// How an event sound (or a linked one) is exported.
pub(crate) fn event_export(it: &LibItem, src: &Source, audio: &Audio) -> Export {
    let (src_rate, src_stereo) = source_shape(src);
    let own = it.export_format.is_some() || it.export_bits.is_some();
    let (codec, rate, stereo) = if audio.override_sounds || !own {
        let (rate, stereo) = publish_rate(audio.event.0);
        (compress_codec(audio.event.1), rate, stereo)
    } else if it.export_native == Some(true) {
        (Codec::Native, src_rate, src_stereo)
    } else {
        // Sound Properties' codes: MP3 takes quality | mono, the others rate << 2 | 2 | stereo.
        let f = it.export_format.unwrap_or(0);
        match compress_codec(it.export_bits.unwrap_or(0)) {
            c @ Codec::Mp3(_) => (c, 0, f & 1 == 0),
            c => (c, code_rate(f >> 2), f & 1 == 1),
        }
    };
    finish_export(
        codec,
        rate,
        stereo,
        src_rate,
        src_stereo,
        matches!(src, Source::Mp3 { .. }),
    )
}

/// How a timeline's stream is exported (Publish Settings' stream setting: mono, at most
/// 22 kHz).
pub(crate) fn stream_export(audio: &Audio) -> Export {
    let (rate, _) = publish_rate(audio.stream.0);
    let codec = match compress_codec(audio.stream.1) {
        Codec::Speech => Codec::Mp3(16),
        c => c,
    };
    let rate = match codec {
        Codec::Mp3(k) => mp3_rate(k).min(22050),
        _ => rate.min(22050),
    };
    Export {
        codec,
        rate,
        stereo: false,
    }
}

fn finish_export(
    codec: Codec,
    rate: u32,
    stereo: bool,
    src_rate: u32,
    src_stereo: bool,
    src_mp3: bool,
) -> Export {
    match codec {
        // The imported MP3 setting on a sound that wasn't imported as MP3: the default.
        Codec::Native if !src_mp3 => {
            finish_export(Codec::Mp3(16), 0, false, src_rate, src_stereo, false)
        }
        Codec::Native => Export {
            codec,
            rate: src_rate,
            stereo: src_stereo,
        },
        Codec::Mp3(k) => {
            let (rate, stereo, k) = mp3_shape(k, stereo && src_stereo);
            Export {
                codec: Codec::Mp3(k),
                rate,
                stereo,
            }
        }
        Codec::Speech => Export {
            codec: Codec::Mp3(if rate >= 22050 { 32 } else { 16 }),
            rate: mp3_rate(if rate >= 22050 { 32 } else { 16 }),
            stereo: false,
        },
        _ => Export {
            codec,
            rate: rate.min(src_rate),
            stereo: stereo && src_stereo,
        },
    }
}

/// `pcm` at `rate` with `channels` channels, as legacy 5.5 converts (rates halved by pair averages
/// per channel, then stereo averaged to mono, truncating; the last 4 source frames dropped). An
/// 8-bit source kept unchanged keeps its bytes.
pub(crate) fn convert(pcm: &Pcm, rate: u32, channels: usize) -> Pcm {
    if pcm.rate == rate && pcm.channels == channels {
        return pcm.clone();
    }
    let n = pcm.frames().saturating_sub(4);
    let mut chans: Vec<Vec<i32>> = (0..pcm.channels)
        .map(|c| {
            (0..n)
                .map(|i| i32::from(pcm.data[i * pcm.channels + c]))
                .collect()
        })
        .collect();
    let mut r = pcm.rate;
    while r > rate {
        if r / 2 >= rate || r.abs_diff(rate * 2) * 50 < rate {
            for ch in &mut chans {
                *ch = ch
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| (p[0] + p[1]) / 2)
                    .collect();
            }
            r /= 2;
        } else {
            // Not a power of two: linear interpolation.
            for ch in &mut chans {
                let len = (ch.len() as u64 * u64::from(rate) / u64::from(r)) as usize;
                *ch = (0..len)
                    .map(|i| {
                        let x = i as f64 * f64::from(r) / f64::from(rate);
                        let j = x as usize;
                        let t = x - j as f64;
                        let a = ch[j.min(ch.len() - 1)];
                        let b = ch[(j + 1).min(ch.len() - 1)];
                        (f64::from(a) + (f64::from(b - a)) * t) as i32
                    })
                    .collect();
            }
            r = rate;
        }
    }
    let frames = chans.first().map_or(0, Vec::len);
    let data: Vec<i16> = match (chans.len(), channels) {
        (2, 1) => (0..frames)
            .map(|i| ((chans[0][i] + chans[1][i]) / 2) as i16)
            .collect(),
        (1, 2) => (0..frames)
            .flat_map(|i| [chans[0][i] as i16, chans[0][i] as i16])
            .collect(),
        (c, _) => (0..frames)
            .flat_map(|i| (0..c).map(move |k| (i, k)))
            .map(|(i, k)| chans[k][i] as i16)
            .collect(),
    };
    Pcm {
        rate: r,
        channels,
        data,
        raw8: None,
    }
}

// ---------------------------------------------------------------------------------------
// ADPCM

const ADPCM_INDEX: [&[i32]; 4] = [
    &[-1, 2],
    &[-1, -1, 2, 4],
    &[-1, -1, -1, -1, 2, 4, 6, 8],
    &[-1, -1, -1, -1, -1, -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16],
];

const ADPCM_STEP: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

struct Bits {
    out: Vec<u8>,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, bits: u32) {
        for k in (0..bits).rev() {
            if self.n.is_multiple_of(8) {
                self.out.push(0);
            }
            if (v >> k) & 1 != 0 {
                let last = self.out.len() - 1;
                self.out[last] |= 0x80 >> (self.n % 8);
            }
            self.n += 1;
        }
    }
}

/// SWF ADPCM of interleaved `samples`, as legacy 5.5 encodes it: packets of 4096 frames, each
/// starting with the sample itself and the smallest step index covering the difference to the next
/// sample; codes chosen by successive approximation.
pub(crate) fn adpcm(samples: &[i16], channels: usize, bits: u8) -> Vec<u8> {
    let bits = u32::from(bits.clamp(2, 5));
    let ch = channels.max(1);
    let n = samples.len() / ch;
    let at = |i: usize, c: usize| i32::from(samples[i * ch + c]);
    let mut w = Bits {
        out: Vec::new(),
        n: 0,
    };
    w.put(bits - 2, 2);
    let index = ADPCM_INDEX[(bits - 2) as usize];
    let mut state = vec![(0i32, 0usize); ch];
    let mut i = 0;
    while i < n {
        for (c, st) in state.iter_mut().enumerate() {
            let s = at(i, c);
            let d = if i + 1 < n {
                (at(i + 1, c) - s).abs()
            } else {
                0
            };
            let idx = ADPCM_STEP.iter().position(|&v| v >= d).unwrap_or(88);
            w.put(s as u16 as u32, 16);
            w.put(idx as u32, 6);
            *st = (s, idx);
        }
        i += 1;
        for _ in 0..4095 {
            if i >= n {
                break;
            }
            for (c, st) in state.iter_mut().enumerate() {
                let (s, idx) = *st;
                let step = ADPCM_STEP[idx];
                let mut diff = at(i, c) - s;
                let sign = diff < 0;
                diff = diff.abs();
                let mut mag = 0u32;
                let mut dq = step >> (bits - 1);
                let mut bit = 1u32 << (bits - 2);
                let mut st_ = step;
                while bit != 0 {
                    if diff >= st_ {
                        mag |= bit;
                        diff -= st_;
                        dq += st_;
                    }
                    st_ >>= 1;
                    bit >>= 1;
                }
                let s = if sign {
                    (s - dq).max(-32768)
                } else {
                    (s + dq).min(32767)
                };
                w.put(mag | (u32::from(sign) << (bits - 1)), bits);
                let idx = (idx as i32 + index[mag as usize]).clamp(0, 88) as usize;
                *st = (s, idx);
            }
            i += 1;
        }
    }
    w.out
}

// ---------------------------------------------------------------------------------------
// MP3

/// `pcm` as MP3 frames at `kbps` (the encoder's tag frame left out). The delay a player
/// skips is [`MP3_DELAY`].
pub(crate) fn mp3(pcm: &Pcm, kbps: u32) -> Vec<Vec<u8>> {
    let ch = pcm.channels.max(1);
    let mut data = pcm.data.clone();
    // A short input would get extra priming (and a longer delay): pad it to a frame.
    let spf = if pcm.rate >= 32000 { 1152 } else { 576 };
    if data.len() / ch < spf {
        data.resize(spf * ch, 0);
    }
    let mut e = rusty_mp3::Mp3Encoder::new(rusty_mp3::Mp3EncoderConfig {
        bitrate_kbps: kbps,
        vbr_quality: None,
    });
    if e.push_pcm_s16(&data, ch as u16, pcm.rate).is_err() {
        return Vec::new();
    }
    e.finish();
    let tag = e.lame_tag_frame().map(<[u8]>::to_vec);
    let mut frames = Vec::new();
    while let Ok(p) = e.next_packet() {
        if p.is_empty() {
            break;
        }
        if frames.is_empty() && tag.as_deref() == Some(&p[..]) {
            continue;
        }
        frames.push(p);
    }
    frames
}

// ---------------------------------------------------------------------------------------
// Tags

/// A SWF sound format byte.
pub(crate) fn format_byte(codec: u8, rate: u32, sixteen: bool, stereo: bool) -> u8 {
    (codec << 4) | (rate_code(rate) << 2) | (u8::from(sixteen) << 1) | u8::from(stereo)
}

/// What a defined event sound adds to the movie's playback format.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Playback {
    pub native: bool,
    pub rate: u32,
    pub sixteen: bool,
    pub stereo: bool,
    pub any: bool,
    /// The rate of the stream sounds, if there are any.
    pub stream: Option<u32>,
}

impl Playback {
    /// `mp3_source`: the sound was imported as MP3. Published as MP3 (kept or encoded again), it
    /// makes the byte's codec MP3; an encoded one adds its rate and channels as well (`2b`; its WAV
    /// twin q64: `0b`).
    pub fn add(&mut self, e: &Export, sixteen: bool, mp3_source: bool) {
        if e.codec == Codec::Native {
            self.native = true;
            return;
        }
        if mp3_source && matches!(e.codec, Codec::Mp3(_)) {
            self.native = true;
        }
        self.any = true;
        self.rate = self.rate.max(e.rate);
        self.sixteen |= sixteen;
        self.stereo |= e.stereo;
    }

    /// The SoundStreamHead's playback byte: the event sounds' format, or without any the streams'.
    pub fn byte(&self) -> u8 {
        let (rate, sixteen) = if self.any {
            (self.rate, self.sixteen)
        } else {
            (self.stream.unwrap_or(11025), true)
        };
        format_byte(if self.native { 2 } else { 0 }, rate, sixteen, self.stereo)
    }
}

/// A DefineSound body (and whether its samples are 16-bit), or `None` when the sound can't
/// be read.
pub(crate) fn define_sound(
    id: u16,
    it: &LibItem,
    src: &Source,
    e: &Export,
) -> Option<(Vec<u8>, bool)> {
    let (src_rate, _) = source_shape(src);
    let full = it.sample_count.unwrap_or(0);
    let count = |rate: u32| (full * u64::from(rate) / u64::from(src_rate.max(1))) as u32;
    let mut body = id.to_le_bytes().to_vec();
    let mut sixteen = true;
    match (e.codec, src) {
        (Codec::Native, Source::Mp3 { data, .. }) => {
            body.push(format_byte(2, e.rate, true, e.stereo));
            body.extend((full.min(u64::from(u32::MAX)) as u32).to_le_bytes());
            body.extend(0i16.to_le_bytes());
            body.extend(data);
        }
        (Codec::Raw, _) => {
            let pcm = convert(&decode(src)?, e.rate, if e.stereo { 2 } else { 1 });
            match &pcm.raw8 {
                Some(raw) => {
                    sixteen = false;
                    body.push(format_byte(0, pcm.rate, false, e.stereo));
                    body.extend(count(pcm.rate).to_le_bytes());
                    body.extend(raw);
                }
                None => {
                    body.push(format_byte(3, pcm.rate, true, e.stereo));
                    body.extend(count(pcm.rate).to_le_bytes());
                    body.extend(pcm.data.iter().flat_map(|s| s.to_le_bytes()));
                }
            }
        }
        (Codec::Adpcm(bits), _) => {
            let pcm = convert(&decode(src)?, e.rate, if e.stereo { 2 } else { 1 });
            body.push(format_byte(1, pcm.rate, true, e.stereo));
            body.extend(count(pcm.rate).to_le_bytes());
            body.extend(adpcm(&pcm.data, pcm.channels, bits));
        }
        (Codec::Mp3(_), _) | (Codec::Speech, _) => {
            let kbps = if let Codec::Mp3(k) = e.codec { k } else { 16 };
            let pcm = convert(&decode(src)?, e.rate, if e.stereo { 2 } else { 1 });
            let frames = mp3(&pcm, kbps);
            body.push(format_byte(2, pcm.rate, true, e.stereo));
            body.extend(count(pcm.rate).to_le_bytes());
            body.extend((MP3_DELAY as i16).to_le_bytes());
            for f in frames {
                body.extend(f);
            }
        }
        (Codec::Native, Source::Pcm(_)) => return None,
    }
    Some((body, sixteen))
}

/// A frame's StartSound SoundInfo.
pub(crate) fn sound_info(f: &Frame) -> Vec<u8> {
    let sync = f.sound_sync.as_deref().unwrap_or("event");
    let mut flags = 0u8;
    let mut rest = Vec::new();
    if sync == "stop" {
        return vec![0x20];
    }
    if sync == "start" {
        flags |= 0x10;
    }
    if let Some(v) = frame_attr(f, "inPoint44").and_then(|v| v.parse::<u32>().ok()) {
        flags |= 0x01;
        rest.extend(v.to_le_bytes());
    }
    if let Some(v) = frame_attr(f, "outPoint44").and_then(|v| v.parse::<u32>().ok()) {
        flags |= 0x02;
        rest.extend(v.to_le_bytes());
    }
    let loops = f.sound_loop.unwrap_or(1);
    if loops > 1 {
        flags |= 0x04;
        rest.extend((loops.min(32767) as u16).to_le_bytes());
    }
    let env = envelope(f);
    if !(env.is_empty() || env == [(0, 32768, 32768)]) {
        flags |= 0x08;
        rest.push(env.len().min(255) as u8);
        for (m, l0, l1) in env.iter().take(255) {
            rest.extend(m.to_le_bytes());
            rest.extend(l0.to_le_bytes());
            rest.extend(l1.to_le_bytes());
        }
    }
    let mut out = vec![flags];
    out.extend(rest);
    out
}

/// A frame's sound envelope points: (position at 44 kHz, left level, right level).
pub(crate) fn envelope(f: &Frame) -> Vec<(u32, u16, u16)> {
    let Some(e) = &f.sound_envelope else {
        return Vec::new();
    };
    e.children_named("SoundEnvelopePoint")
        .map(|p| {
            let num = |k: &str| p.attr(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            (
                num("mark44"),
                num("level0").min(65535) as u16,
                num("level1").min(65535) as u16,
            )
        })
        .collect()
}

/// Whether a frame's envelope pans (needs a stereo mix).
pub(crate) fn pans(f: &Frame) -> bool {
    envelope(f).iter().any(|p| p.1 != p.2)
}

/// A timeline's stream: the SoundStreamHead and each frame's SoundStreamBlock.
pub(crate) struct Stream {
    pub export: Export,
    /// Samples per frame.
    pub spf: u32,
    /// From this frame of the timeline.
    pub start: u32,
    pub blocks: Vec<Vec<u8>>,
}

impl Stream {
    /// The SoundStreamHead (or SoundStreamHead2 for PCM) tag code and body.
    pub fn head(&self, playback: u8) -> (u16, Vec<u8>) {
        let (codec, code) = match self.export.codec {
            Codec::Adpcm(_) => (1, 18),
            Codec::Raw => (3, 45),
            _ => (2, 18),
        };
        let mut b = vec![playback, format_byte(codec, self.export.rate, true, false)];
        b.extend((self.spf as u16).to_le_bytes());
        if codec == 2 {
            b.extend((MP3_DELAY as i16).to_le_bytes());
        }
        (code, b)
    }
}

/// A stream sound's samples at `rate`, as legacy 5.5 makes them: every nth sample taken (no
/// averaging), stereo averaged to mono, and the sign inverted (probe batch `p*`).
fn stream_samples(pcm: &Pcm, rate: u32) -> Vec<i32> {
    let ch = pcm.channels.max(1);
    let mono: Vec<i32> = (0..pcm.frames())
        .map(|i| {
            let a = i32::from(pcm.data[i * ch]);
            if ch == 2 {
                (a + i32::from(pcm.data[i * ch + 1])) / 2
            } else {
                a
            }
        })
        .collect();
    let ratio = f64::from(pcm.rate) / f64::from(rate.max(1));
    let step = ratio.round();
    let picked: Vec<i32> = if step >= 1.0 && (ratio - step).abs() < 0.01 {
        mono.iter().step_by(step as usize).copied().collect()
    } else {
        let len = (mono.len() as f64 / ratio) as usize;
        (0..len)
            .map(|i| mono[((i as f64 * ratio) as usize).min(mono.len() - 1)])
            .collect()
    };
    picked
        .into_iter()
        .map(|v| (-v).clamp(-32768, 32767))
        .collect()
}

/// A stream sound on a timeline: its frames (the end exclusive), its audio, and the part of
/// it played, how often and how loud.
#[derive(Debug, Clone)]
pub(crate) struct Span {
    pub start: u32,
    pub end: u32,
    pub pcm: Pcm,
    /// In and out points, in samples at 44 kHz.
    pub cut: (Option<u32>, Option<u32>),
    /// Plays (`u32::MAX`: to the end of its frames).
    pub times: u32,
    /// Envelope points, counted from the in point and over all plays.
    pub envelope: Vec<(u32, u16, u16)>,
}

impl Span {
    /// A whole sound, once, as it is.
    pub fn whole(start: u32, end: u32, pcm: Pcm) -> Span {
        Span {
            start,
            end,
            pcm,
            cut: (None, None),
            times: 1,
            envelope: Vec::new(),
        }
    }

    /// Keyframe `f`'s stream sound.
    pub fn of(f: &Frame, pcm: Pcm) -> Span {
        let mark = |k: &str| frame_attr(f, k).and_then(|v| v.parse::<u32>().ok());
        let start = f.index.unwrap_or(0);
        Span {
            start,
            end: start + f.duration().max(1),
            pcm,
            cut: (mark("inPoint44"), mark("outPoint44")),
            times: if f.sound_loop_mode.as_deref() == Some("loop") {
                u32::MAX
            } else {
                f.sound_loop.unwrap_or(1).max(1)
            },
            envelope: envelope(f),
        }
    }

    /// At most `max` samples of it at `rate`, as legacy 5.5 makes them: cut to its points, its
    /// plays joined without a gap, then the mean of the left and right levels applied to the mono
    /// sound.
    ///
    /// Legacy 5.5's full level (32768) wraps to -32768, so a sound at full level is inverted and
    /// one below it isn't; and after each envelope point it starts again from the level the block
    /// began with. Where the level never changes between the two, ours are its samples. A sound
    /// that reaches full level is inverted all through here: legacy 5.5's jumps in the middle of a
    /// fade are heard as clicks.
    fn samples(&self, rate: u32, max: usize) -> Vec<i32> {
        let all = stream_samples(&self.pcm, rate);
        let at = |m: u32| (u64::from(m) * u64::from(rate) / 44100) as usize;
        let to = self.cut.1.map_or(all.len(), at).min(all.len());
        let from = self.cut.0.map_or(0, at).min(to);
        let one = &all[from..to];
        let total = one.len().saturating_mul(self.times as usize).min(max);
        let level = |p: &(u32, u16, u16)| f64::from(u32::from(p.1) + u32::from(p.2)) / 2.0;
        let env = &self.envelope;
        let full = env.is_empty() || env.iter().any(|p| level(p) >= 32768.0);
        let sign = if full { 1.0 } else { -1.0 };
        // The first point past the sample.
        let mut next = 0;
        one.iter()
            .cycle()
            .take(total)
            .enumerate()
            .map(|(k, &v)| {
                let m = k as f64 * 44100.0 / f64::from(rate);
                while env.get(next).is_some_and(|p| f64::from(p.0) <= m) {
                    next += 1;
                }
                let g = match (next.checked_sub(1).and_then(|i| env.get(i)), env.get(next)) {
                    (None, None) => 32768.0,
                    (None, Some(p)) | (Some(p), None) => level(p),
                    (Some(a), Some(b)) => {
                        let t = (m - f64::from(a.0)) / f64::from((b.0 - a.0).max(1));
                        level(a) + (level(b) - level(a)) * t
                    }
                };
                (f64::from(v) * sign * g / 32768.0).floor() as i32
            })
            .collect()
    }
}

/// Mixes stream sounds into one stream from the first one's start, cut into a block per
/// frame.
pub(crate) fn stream(spans: &[Span], e: Export, fps: f64) -> Option<Stream> {
    let start = spans.iter().map(|s| s.start).min()?;
    let last = spans.iter().map(|s| s.end).max()? - start;
    let fps = fps.max(1.0);
    // The head's samples a frame are the rate's; the blocks hold 11 kHz's count scaled to the rate
    // (legacy 5.5 at 12 fps: head 1837, blocks 1836 at 22 kHz).
    let spf = (f64::from(e.rate) / fps).floor().max(1.0) as u32;
    let bspf = ((11025.0 / fps).floor() * f64::from(e.rate) / 11025.0)
        .round()
        .max(1.0) as u32;
    let mut mix: Vec<i32> = Vec::new();
    for s in spans {
        let data = s.samples(e.rate, ((s.end - s.start) * bspf) as usize);
        let at = ((s.start - start) * bspf) as usize;
        let len = data.len();
        if mix.len() < at + len {
            mix.resize(at + len, 0);
        }
        for (k, v) in data.iter().enumerate() {
            mix[at + k] += v;
        }
    }
    let data: Vec<i16> = mix.iter().map(|&v| v.clamp(-32768, 32767) as i16).collect();
    let frames = (data.len().div_ceil(bspf as usize) as u32).min(last);
    let spf_blocks = bspf;
    let mut blocks = Vec::new();
    match e.codec {
        Codec::Mp3(kbps) => {
            let pcm = Pcm {
                rate: e.rate,
                channels: 1,
                data: data.clone(),
                raw8: None,
            };
            let mp3 = mp3(&pcm, kbps);
            let fs = if e.rate >= 32000 { 1152 } else { 576 };
            let mut next = 0usize;
            let mut emitted = 0u32;
            // A frame shorter than an MP3 frame: each block covers k frames, the frames between
            // have empty blocks (legacy 5.5 at 11 kHz and 24 fps: blocks every other frame, 918
            // samples apart).
            let k = if spf_blocks < fs {
                fs.div_ceil(spf_blocks)
            } else {
                1
            };
            let group = spf_blocks * k;
            // Block g holds the MP3 frames needed until the samples written reach the end of its
            // frames less one MP3 frame; its seek is where they start in its samples (legacy 5.5's
            // blocks: 4, 2, 1, 2, 1… frames at 11 kHz and 12 fps).
            //
            // It goes at the frame its samples start in at the true rate a frame (11025 / 24 =
            // 459.375, where the blocks count 459), floor(g × group / true + 0.375): so it drifts a
            // frame early once the counted frames fall behind (legacy 5.5's kitten_cs55: group 230
            // at frame 459, then every other frame again; fitted to that one stream, every block of
            // it).
            let exact = f64::from(e.rate) / fps;
            let at = |g: u32| (f64::from(g * group) / exact + 0.375).floor() as u32;
            let mut g = 0;
            while at(g) < last && (g * k < frames || next < mp3.len()) {
                let seek = (MP3_DELAY + g * group).saturating_sub(emitted);
                let target = (MP3_DELAY + (g + 1) * group).saturating_sub(fs);
                let mut b: Vec<u8> = Vec::new();
                let mut count = 0u32;
                while next < mp3.len() && emitted + count < target {
                    b.extend(&mp3[next]);
                    next += 1;
                    count += fs;
                }
                let mut body = (count as u16).to_le_bytes().to_vec();
                body.extend((seek as i16).to_le_bytes());
                body.extend(b);
                emitted += count;
                // Frames before it with no block of their own: empty ones.
                let f = (at(g) as usize).max(blocks.len());
                blocks.resize(f, vec![0; 4]);
                blocks.push(body);
                g += 1;
            }
            // A block for every frame the audio covers.
            if blocks.len() < frames as usize {
                blocks.resize(frames as usize, vec![0; 4]);
            }
        }
        Codec::Adpcm(bits) => {
            for chunk in data.chunks(bspf as usize) {
                let mut c = chunk.to_vec();
                c.resize(bspf as usize, 0);
                blocks.push(adpcm(&c, 1, bits));
            }
        }
        _ => {
            for chunk in data.chunks(bspf as usize) {
                let mut c = chunk.to_vec();
                c.resize(bspf as usize, 0);
                blocks.push(c.iter().flat_map(|s| s.to_le_bytes()).collect());
            }
        }
    }
    Some(Stream {
        export: e,
        spf,
        start,
        blocks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(parse_format("22kHz 16bit Mono"), Some((22050, true, false)));
        assert_eq!(
            parse_format("44kHz 16bit Stereo"),
            Some((44100, true, true))
        );
        assert_eq!(parse_format("11kHz 8bit Mono"), Some((11025, false, false)));
        assert_eq!(format_byte(2, 11025, true, false), 0x26);
        assert_eq!(format_byte(0, 22050, true, true), 0x0b);
    }

    #[test]
    fn mp3_stream_blocks_follow_legacy() {
        // Legacy 5.5's blocks at 11025 Hz, 12 fps (918 samples a frame) emit 4, 2, 1, 2, 1 MP3
        // frames with its own latency 1633; ours follow the same rule with ours.
        let pcm = Pcm {
            rate: 11025,
            channels: 1,
            data: (0..11025)
                .map(|i| ((i as f64 * 0.05).sin() * 8000.0) as i16)
                .collect(),
            raw8: None,
        };
        let s = stream(
            &[Span::whole(0, 12, pcm)],
            Export {
                codec: Codec::Mp3(16),
                rate: 11025,
                stereo: false,
            },
            12.0,
        )
        .unwrap();
        assert_eq!(s.spf, 918);
        let counts: Vec<u16> = s
            .blocks
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let seeks: Vec<i16> = s
            .blocks
            .iter()
            .map(|b| i16::from_le_bytes([b[2], b[3]]))
            .collect();
        // Every frame's audio is covered: emitted samples reach the frame's end minus one
        // MP3 frame, and each seek is where the frame starts within its block.
        let mut emitted = 0u32;
        for (f, (&c, &k)) in counts.iter().zip(&seeks).enumerate() {
            let f = f as u32;
            assert_eq!(i32::from(k), (MP3_DELAY + f * 918) as i32 - emitted as i32);
            emitted += u32::from(c);
            assert!(emitted + 576 >= MP3_DELAY + (f + 1) * 918, "frame {f}");
        }
    }
}
