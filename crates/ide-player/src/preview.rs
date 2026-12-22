//! Playing a library sound: Sound Properties' Test, the Library preview's play button, Edit
//! Envelope's play. Interleaved 16-bit samples at any rate, on the default output device.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A sound playing; it stops when dropped.
pub struct SoundPreview {
    _stream: cpal::Stream,
    /// Frames of the sound played so far.
    pos: Arc<AtomicUsize>,
    frames: usize,
    rate: u32,
}

impl std::fmt::Debug for SoundPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundPreview")
            .field("frames", &self.frames)
            .field("rate", &self.rate)
            .finish_non_exhaustive()
    }
}

impl SoundPreview {
    /// Starts `samples` (`channels` interleaved, at `rate`) on the default output device.
    pub fn play(rate: u32, channels: u16, samples: Arc<Vec<i16>>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("no audio output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let format = config.sample_format();
        let config = cpal::StreamConfig::from(config);
        let out_ch = usize::from(config.channels.max(1));
        let in_ch = usize::from(channels.max(1));
        let frames = samples.len() / in_ch;
        // Source frames per output frame.
        let step = f64::from(rate) / f64::from(config.sample_rate.0.max(1));
        let pos = Arc::new(AtomicUsize::new(0));
        let shared = Arc::clone(&pos);
        let mut t = 0.0f64;
        // The next output frame's samples (one per output channel), silence past the end.
        let mut next = move |out: &mut [f32]| {
            let i = t as usize;
            for (c, o) in out.iter_mut().enumerate() {
                *o = if i < frames {
                    f32::from(samples[i * in_ch + c.min(in_ch - 1)]) / 32768.0
                } else {
                    0.0
                };
            }
            t += step;
            shared.store((t as usize).min(frames), Ordering::Relaxed);
        };
        let on_error = |e| log::warn!(target: "sound", "sound: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config,
                move |buf: &mut [f32], _| {
                    for frame in buf.chunks_mut(out_ch) {
                        next(frame);
                    }
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                &config,
                move |buf: &mut [i16], _| {
                    let mut f = vec![0.0f32; out_ch];
                    for frame in buf.chunks_mut(out_ch) {
                        next(&mut f);
                        for (o, v) in frame.iter_mut().zip(&f) {
                            *o = (v * 32767.0) as i16;
                        }
                    }
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_output_stream(
                &config,
                move |buf: &mut [u16], _| {
                    let mut f = vec![0.0f32; out_ch];
                    for frame in buf.chunks_mut(out_ch) {
                        next(&mut f);
                        for (o, v) in frame.iter_mut().zip(&f) {
                            *o = ((v * 32767.0) as i16 as u16).wrapping_add(32768);
                        }
                    }
                },
                on_error,
                None,
            ),
            f => return Err(format!("unsupported sample format {f}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(SoundPreview {
            _stream: stream,
            pos,
            frames,
            rate,
        })
    }

    /// Whether the whole sound has played.
    pub fn finished(&self) -> bool {
        self.pos.load(Ordering::Relaxed) >= self.frames
    }

    /// How far it has played, in seconds.
    pub fn position(&self) -> f64 {
        self.pos.load(Ordering::Relaxed) as f64 / f64::from(self.rate.max(1))
    }
}
