//! An FLV's sound as 16-bit samples, for embedding its video. Legacy 5.5 takes raw, ADPCM, MP3 and
//! Nellymoser sound, and of ADPCM only the first 512 samples of each tag, where SplashCraft keeps
//! them all. G.711 and AAC, which it refuses, are read too; Speex isn't.

use crate::sound::{IMA_STEPS, alaw, decode_mp3, ulaw};
use ide_xfl::video::FlvTag;

/// Decoded sound: rate, channels, interleaved samples.
pub type Sound = (u32, u16, Vec<i16>);

/// The sound of an FLV's tags; `None` without any, an error for a format not read.
pub fn decode(tags: &[FlvTag<'_>]) -> Result<Option<Sound>, &'static str> {
    let tags: Vec<&[u8]> = tags
        .iter()
        .filter(|t| t.0 == 8 && t.2.len() > 1)
        .map(|t| t.2)
        .collect();
    let Some(flags) = tags.first().map(|t| t[0]) else {
        return Ok(None);
    };
    let rate = [5512, 11025, 22050, 44100][usize::from(flags >> 2 & 3)];
    let channels = 1 + u16::from(flags & 1);
    // The tags' data, one after the other.
    let all = || -> Vec<u8> { tags.iter().flat_map(|t| t[1..].iter().copied()).collect() };
    let each = |f: fn(u8) -> i16| all().into_iter().map(f).collect::<Vec<i16>>();
    let sound = match flags >> 4 {
        // Raw, in the machine's order (0) or low byte first (3).
        0 | 3 if flags & 2 != 0 => {
            let all = all();
            let pcm = all.as_chunks::<2>().0.iter();
            (
                rate,
                channels,
                pcm.map(|b| i16::from_le_bytes(*b)).collect(),
            )
        }
        0 | 3 => (rate, channels, each(|b| (i16::from(b) - 128) << 8)),
        1 => {
            let packets = tags.iter().flat_map(|t| adpcm(&t[1..], channels.into()));
            (rate, channels, packets.collect())
        }
        2 | 14 => match decode_mp3(&all()) {
            Some(s) => s,
            None => return Ok(None),
        },
        f @ 4..=6 => {
            let rate = match f {
                4 => 16000,
                5 => 8000,
                _ => rate,
            };
            // The decoder starts with a block of silence of its own.
            let pcm = nellymoser_rs::Decoder::new(std::io::Cursor::new(all()), rate)
                .skip(256)
                .map(|s| s.round().clamp(-32768.0, 32767.0) as i16);
            (rate, 1, pcm.collect())
        }
        7 => (8000, channels, each(alaw)),
        8 => (8000, channels, each(ulaw)),
        10 => aac(&tags).ok_or("AAC")?,
        11 => return Err("Speex"),
        _ => return Err("unknown"),
    };
    Ok(Some(sound).filter(|s| !s.2.is_empty()))
}

/// SWF's ADPCM: two bits for the size of a code (2 to 5 bits), then packets of 4096 samples a
/// channel, each starting with the channels' first samples and step indices.
pub(crate) fn adpcm(data: &[u8], channels: usize) -> Vec<i16> {
    const INDEX: [&[i32]; 4] = [
        &[-1, 2],
        &[-1, -1, 2, 4],
        &[-1, -1, -1, -1, 2, 4, 6, 8],
        &[-1, -1, -1, -1, -1, -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16],
    ];
    let mut at = 0usize;
    let mut bits = |n: usize| -> Option<i32> {
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | i32::from(data.get(at / 8)? >> (7 - at % 8) & 1);
            at += 1;
        }
        Some(v)
    };
    let mut out = Vec::new();
    let mut read = || -> Option<()> {
        let size = bits(2)? as usize + 2;
        let sign = 1 << (size - 1);
        loop {
            let mut state = [(0i32, 0i32); 2];
            for s in &mut state[..channels] {
                *s = (bits(16)? as i16 as i32, bits(6)?.min(88));
            }
            out.extend(state[..channels].iter().map(|s| s.0 as i16));
            for _ in 1..4096 {
                let start = out.len();
                for s in &mut state[..channels] {
                    let Some(code) = bits(size) else {
                        out.truncate(start);
                        return None;
                    };
                    let step = IMA_STEPS[s.1 as usize];
                    let mut d = step >> (size - 1);
                    for k in 0..size - 1 {
                        if code >> k & 1 != 0 {
                            d += step >> (size - 2 - k);
                        }
                    }
                    s.0 += if code & sign != 0 { -d } else { d };
                    s.0 = s.0.clamp(-32768, 32767);
                    s.1 = (s.1 + INDEX[size - 2][(code & (sign - 1)) as usize]).clamp(0, 88);
                    out.push(s.0 as i16);
                }
            }
        }
    };
    let _ = read();
    out
}

/// AAC: the first packet is the decoder's configuration, the others a frame each.
fn aac(tags: &[&[u8]]) -> Option<Sound> {
    use symphonia_core::audio::SampleBuffer;
    use symphonia_core::codecs::{CODEC_TYPE_AAC, CodecParameters, Decoder, DecoderOptions};
    use symphonia_core::formats::Packet;
    let config = tags.iter().find(|t| t.get(1) == Some(&0))?.get(2..)?;
    let mut params = CodecParameters::new();
    params
        .for_codec(CODEC_TYPE_AAC)
        .with_extra_data(config.to_vec().into_boxed_slice());
    let mut dec =
        symphonia_codec_aac::AacDecoder::try_new(&params, &DecoderOptions::default()).ok()?;
    let mut sound: Option<Sound> = None;
    for t in tags.iter().filter(|t| t.get(1) == Some(&1)) {
        // A frame that doesn't decode is left out.
        let Ok(buf) = dec.decode(&Packet::new_from_slice(0, 0, 0, &t[2..])) else {
            continue;
        };
        let spec = *buf.spec();
        let mut pcm = SampleBuffer::<i16>::new(buf.capacity() as u64, spec);
        pcm.copy_interleaved_ref(buf);
        sound
            .get_or_insert((spec.rate, spec.channels.count() as u16, Vec::new()))
            .2
            .extend_from_slice(pcm.samples());
    }
    // The data file has one or two channels.
    let (rate, ch, pcm) = sound?;
    if ch <= 2 {
        return Some((rate, ch, pcm));
    }
    let front = pcm.chunks(ch.into()).flat_map(|f| [f[0], f[1]]);
    Some((rate, 2, front.collect()))
}
