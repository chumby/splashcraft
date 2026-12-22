//! The stage's sounds while the document plays (Control ▸ Play): any number of sounds mixed
//! into one output stream on the default device, each started, stopped and looked at by its
//! id. The output opens with the first sound.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

/// A sound being mixed.
#[derive(Debug)]
pub struct Voice {
    pub id: u64,
    samples: Arc<Vec<i16>>,
    channels: usize,
    rate: u32,
    /// Where it is, in its own frames.
    t: f64,
    /// Plays left after this one (`u32::MAX`: for ever).
    repeats: u32,
    /// Its levels over all its plays, in its own frames, and how far in those it is.
    envelope: Vec<Level>,
    played: f64,
}

/// A sound's left and right levels (1: full) from a frame of it on, changing evenly to the
/// next one's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    pub at: f64,
    pub left: f32,
    pub right: f32,
}

/// The (left, right) levels `at` frames in; full without an envelope.
pub fn level_at(envelope: &[Level], at: f64) -> (f32, f32) {
    let next = envelope.partition_point(|p| p.at <= at);
    match (next.checked_sub(1).map(|i| envelope[i]), envelope.get(next)) {
        (None, None) => (1.0, 1.0),
        (None, Some(p)) => (p.left, p.right),
        (Some(p), None) => (p.left, p.right),
        (Some(a), Some(b)) => {
            let t = ((at - a.at) / (b.at - a.at)) as f32;
            (
                a.left + (b.left - a.left) * t,
                a.right + (b.right - a.right) * t,
            )
        }
    }
}

impl Voice {
    fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }
}

/// Mixes `voices` into `out` (`out_ch` interleaved channels at `out_rate`), dropping those
/// that have ended. A mono voice goes to every channel; a stereo one to the first two (the
/// second to any others).
pub fn mix(voices: &mut Vec<Voice>, out_rate: u32, out_ch: usize, out: &mut [f32]) {
    out.fill(0.0);
    let out_ch = out_ch.max(1);
    for v in voices.iter_mut() {
        let step = f64::from(v.rate) / f64::from(out_rate.max(1));
        let n = v.frames();
        if n == 0 {
            v.repeats = 0;
            v.t = 0.0;
            continue;
        }
        for frame in out.chunks_mut(out_ch) {
            let mut i = v.t as usize;
            if i >= n {
                if v.repeats == 0 {
                    break;
                }
                if v.repeats != u32::MAX {
                    v.repeats -= 1;
                }
                v.t -= n as f64;
                i = (v.t as usize).min(n - 1);
            }
            let (left, right) = level_at(&v.envelope, v.played);
            for (c, o) in frame.iter_mut().enumerate() {
                let level = if c == 0 { left } else { right };
                *o +=
                    f32::from(v.samples[i * v.channels + c.min(v.channels - 1)]) / 32768.0 * level;
            }
            v.t += step;
            v.played += step;
        }
    }
    voices.retain(|v| v.frames() > 0 && (v.repeats > 0 || (v.t as usize) < v.frames()));
    for o in out.iter_mut() {
        *o = o.clamp(-1.0, 1.0);
    }
}

/// The stage's mixer.
#[derive(Default)]
pub struct Mixer {
    voices: Arc<Mutex<Vec<Voice>>>,
    stream: Option<cpal::Stream>,
    next_id: u64,
    /// The output failed to open (no device): sounds are dropped.
    failed: bool,
}

impl std::fmt::Debug for Mixer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mixer")
            .field("open", &self.stream.is_some())
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

impl Mixer {
    /// Starts `samples` (`channels` interleaved, at `rate`) from frame `from`, played
    /// `times` times in all (`u32::MAX`: for ever), at `envelope`'s levels. Returns its id.
    pub fn play(
        &mut self,
        rate: u32,
        channels: u16,
        samples: Arc<Vec<i16>>,
        from: usize,
        times: u32,
        envelope: Vec<Level>,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        // Started past its first play: the plays already gone are counted off.
        let n = samples.len() / usize::from(channels.max(1));
        let played = from as f64;
        let (mut from, mut times) = (from, times.max(1));
        if n > 0 && from >= n {
            let gone = from / n;
            if times != u32::MAX {
                if gone >= times as usize {
                    return id;
                }
                times -= gone as u32;
            }
            from %= n;
        }
        if !self.failed && self.stream.is_none() {
            match self.open() {
                Ok(s) => self.stream = Some(s),
                Err(e) => {
                    log::warn!(target: "sound", "stage sound: {e}");
                    self.failed = true;
                }
            }
        }
        if let Ok(mut v) = self.voices.lock() {
            v.push(Voice {
                id,
                samples,
                channels: usize::from(channels.max(1)),
                rate,
                t: from as f64,
                repeats: if times == u32::MAX {
                    u32::MAX
                } else {
                    times.max(1) - 1
                },
                envelope,
                played,
            });
        }
        id
    }

    /// Stops sound `id`.
    pub fn stop(&mut self, id: u64) {
        if let Ok(mut v) = self.voices.lock() {
            v.retain(|x| x.id != id);
        }
    }

    /// Stops every sound.
    pub fn stop_all(&mut self) {
        if let Ok(mut v) = self.voices.lock() {
            v.clear();
        }
    }

    /// Whether sound `id` is still playing.
    pub fn playing(&self, id: u64) -> bool {
        self.voices
            .lock()
            .is_ok_and(|v| v.iter().any(|x| x.id == id))
    }

    fn open(&self) -> Result<cpal::Stream, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("no audio output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let format = config.sample_format();
        let config = cpal::StreamConfig::from(config);
        let out_ch = usize::from(config.channels.max(1));
        let out_rate = config.sample_rate.0;
        let voices = Arc::clone(&self.voices);
        let fill = move |buf: &mut [f32]| match voices.lock() {
            Ok(mut v) => mix(&mut v, out_rate, out_ch, buf),
            Err(_) => buf.fill(0.0),
        };
        let on_error = |e| log::warn!(target: "sound", "stage sound: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config,
                move |out: &mut [f32], _| fill(out),
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => {
                let mut buf = Vec::new();
                device.build_output_stream(
                    &config,
                    move |out: &mut [i16], _| {
                        buf.resize(out.len(), 0.0);
                        fill(&mut buf);
                        for (o, v) in out.iter_mut().zip(&buf) {
                            *o = (v * 32767.0) as i16;
                        }
                    },
                    on_error,
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let mut buf = Vec::new();
                device.build_output_stream(
                    &config,
                    move |out: &mut [u16], _| {
                        buf.resize(out.len(), 0.0);
                        fill(&mut buf);
                        for (o, v) in out.iter_mut().zip(&buf) {
                            *o = ((v * 32767.0) as i16 as u16).wrapping_add(32768);
                        }
                    },
                    on_error,
                    None,
                )
            }
            f => return Err(format!("unsupported sample format {f}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(id: u64, samples: Vec<i16>, channels: usize, repeats: u32) -> Voice {
        Voice {
            id,
            samples: Arc::new(samples),
            channels,
            rate: 100,
            t: 0.0,
            repeats,
            envelope: Vec::new(),
            played: 0.0,
        }
    }

    /// Two voices add; a mono one fills both channels; an ended one is dropped; a repeat
    /// starts it again.
    #[test]
    fn mixes_repeats_and_ends() {
        let h = 16384i16;
        let mut v = vec![
            voice(1, vec![h, h], 1, 0),
            voice(2, vec![h, 0, h, 0, h, 0], 2, 1),
        ];
        let mut out = vec![0.0f32; 2 * 4];
        mix(&mut v, 100, 2, &mut out);
        // Frame 0 and 1: both (1.0 left, 0.5 right); frame 2: voice 2 only; frame 3: voice
        // 2 again from its start (its repeat).
        assert_eq!(out, [1.0, 0.5, 1.0, 0.5, 0.5, 0.0, 0.5, 0.0]);
        assert_eq!(v.iter().map(|x| x.id).collect::<Vec<_>>(), [2]);
        let mut out = vec![0.0f32; 2 * 3];
        mix(&mut v, 100, 2, &mut out);
        assert_eq!(out, [0.5, 0.0, 0.5, 0.0, 0.0, 0.0]);
        assert!(v.is_empty());
    }

    /// For ever keeps going; a voice at another rate is stepped through.
    #[test]
    fn loops_for_ever_and_resamples() {
        let h = 16384i16;
        let mut v = vec![Voice {
            rate: 50,
            ..voice(1, vec![h, 0], 1, u32::MAX)
        }];
        let mut out = vec![0.0f32; 8];
        mix(&mut v, 100, 1, &mut out);
        assert_eq!(out, [0.5, 0.5, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0]);
        assert_eq!(v.len(), 1);
    }

    /// An envelope covers all the plays, not each, and pans a mono sound.
    #[test]
    fn envelope_over_the_repeats() {
        let h = 16384i16;
        let level = |at, left, right| Level { at, left, right };
        let mut v = vec![Voice {
            envelope: vec![level(0.0, 0.0, 1.0), level(4.0, 1.0, 1.0)],
            ..voice(1, vec![h, h], 1, 2)
        }];
        let mut out = vec![0.0f32; 12];
        mix(&mut v, 100, 2, &mut out);
        assert_eq!(
            out,
            [
                0.0, 0.5, 0.125, 0.5, 0.25, 0.5, 0.375, 0.5, 0.5, 0.5, 0.5, 0.5
            ]
        );
    }

    /// The real output: a quarter-second tone plays and ends (run by hand: needs a sound
    /// device).
    #[test]
    #[ignore]
    fn plays_on_the_device() {
        let rate = 44100u32;
        let tone: Vec<i16> = (0..rate / 4)
            .map(|i| {
                ((i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 8000.0) as i16
            })
            .collect();
        let mut m = Mixer::default();
        let id = m.play(rate, 1, Arc::new(tone), 0, 2, Vec::new());
        assert!(m.stream.is_some(), "no output opened");
        assert!(m.playing(id));
        std::thread::sleep(std::time::Duration::from_millis(900));
        assert!(!m.playing(id), "still playing after its two plays");
    }
}
