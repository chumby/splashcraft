//! Test Movie's sound: Ruffle's mixer played through cpal (ALSA, CoreAudio or WASAPI on the
//! desktop, Web Audio in the browser).
//!
//! Adapted from `ruffle_frontend_utils::backends::audio` (MIT/Apache-2.0), which we can't
//! depend on: that crate pulls in reqwest and a C TLS library.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ruffle_core::backend::audio::{
    AudioBackend, AudioMixer, DecodeError, RegisterError, SoundHandle, SoundInstanceHandle,
    SoundStreamInfo, SoundTransform, swf,
};
use ruffle_core::impl_audio_mixer_backend;

/// Ruffle's mixer, playing on the default output device.
pub(crate) struct CpalAudio {
    stream: cpal::Stream,
    mixer: AudioMixer,
}

impl CpalAudio {
    /// Sound on the default output device, or why there is none.
    pub(crate) fn new() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("no audio output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let format = config.sample_format();
        let mut config = cpal::StreamConfig::from(config);
        if cfg!(target_arch = "wasm32") {
            // SWF sound tops out at 44.1 kHz; the browser resamples (as Ruffle's web player
            // asks for).
            config.sample_rate = cpal::SampleRate(44_100);
        }
        let channels = u8::try_from(config.channels).map_err(|e| e.to_string())?;
        let mixer = AudioMixer::new(channels, config.sample_rate.0);
        let proxy = mixer.proxy();
        let on_error = |e| log::warn!(target: "test_movie", "sound: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config,
                move |buf: &mut [f32], _| proxy.mix::<f32>(buf),
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                &config,
                move |buf: &mut [i16], _| proxy.mix::<i16>(buf),
                on_error,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_output_stream(
                &config,
                move |buf: &mut [u16], _| {
                    // Mixed as i16, then moved so that 32768 is silence.
                    let mut tmp = vec![0i16; buf.len()];
                    proxy.mix::<i16>(&mut tmp);
                    for (o, s) in buf.iter_mut().zip(tmp) {
                        *o = (s as u16).wrapping_add(32768);
                    }
                },
                on_error,
                None,
            ),
            f => return Err(format!("unsupported sample format {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { stream, mixer })
    }
}

impl AudioBackend for CpalAudio {
    impl_audio_mixer_backend!(mixer);

    fn play(&mut self) {
        if let Err(e) = self.stream.play() {
            log::warn!(target: "test_movie", "sound: {e}");
        }
    }

    fn pause(&mut self) {
        if let Err(e) = self.stream.pause() {
            log::warn!(target: "test_movie", "sound: {e}");
        }
    }
}
