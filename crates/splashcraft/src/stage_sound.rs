//! The stage's sounds while the document plays (Control ▸ Play), as a published movie plays
//! its keyframes' sounds: on entering a keyframe, an Event sound starts (again, over any
//! still playing), a Start sound starts unless that sound is already playing, a Stop sound
//! stops that sound; a Stream sound plays while its span does, from the playhead's place in
//! it, and stops when playback leaves the span, jumps or stops. Each plays its Repeat count
//! or loops. Only the edited timeline's sounds play (not those inside symbols), and not
//! those on guide layers (they aren't published). Control ▸ Mute Sounds silences them.

use crate::sound;
use ide_command::sound::{FrameSound, Sync};
use ide_model::Document;
use ide_render::TimelineRef;

/// A sound the stage started, still playing.
#[derive(Debug, Clone, PartialEq)]
pub struct Active {
    pub id: u64,
    pub name: String,
    /// A stream sound's span: its layer (index in the timeline's layer list) and keyframe.
    pub stream: Option<(usize, u32)>,
}

/// What entering a frame does.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Start a keyframe's sound, `from` seconds in, played `times` times (`u32::MAX`: for
    /// ever).
    Play {
        sound: FrameSound,
        from: f64,
        times: u32,
        stream: Option<(usize, u32)>,
    },
    /// Stop sound `id`.
    Stop(u64),
}

/// What playback entering `frame` of `tl` does, with `active` playing; `next` says it came
/// straight from the frame before.
pub fn actions(
    doc: &Document,
    tl: &TimelineRef,
    frame: u32,
    next: bool,
    active: &[Active],
) -> Vec<Action> {
    let mut out = Vec::new();
    let Some(t) = doc.timeline(tl) else {
        return active.iter().map(|a| Action::Stop(a.id)).collect();
    };
    let fps = doc.dom.frame_rate().max(0.01);
    // The streams that go on playing.
    let mut kept: Vec<(usize, u32)> = Vec::new();
    for (li, layer) in t.layers.iter().flat_map(ide_model::List::iter).enumerate() {
        if layer.layer_type.as_deref() == Some("guide") {
            continue;
        }
        let Some(fr) = layer
            .frames
            .iter()
            .flat_map(ide_model::List::iter)
            .find(|f| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration().max(1)
            })
        else {
            continue;
        };
        let Some(fs) = FrameSound::of(fr) else {
            continue;
        };
        let start = fr.index.unwrap_or(0);
        let times = if fs.looping {
            u32::MAX
        } else {
            fs.repeat.max(1)
        };
        let at_key = frame == start;
        match fs.sync {
            Sync::Stream => {
                let key = (li, start);
                let playing = active.iter().any(|a| a.stream == Some(key));
                if playing && next {
                    kept.push(key);
                } else {
                    // Started, or started again from the playhead after a jump.
                    kept.push(key);
                    out.extend(
                        active
                            .iter()
                            .filter(|a| a.stream == Some(key))
                            .map(|a| Action::Stop(a.id)),
                    );
                    out.push(Action::Play {
                        from: f64::from(frame - start) / fps,
                        sound: fs,
                        times,
                        stream: Some(key),
                    });
                }
            }
            _ if !at_key => {}
            Sync::Event => out.push(Action::Play {
                sound: fs,
                from: 0.0,
                times,
                stream: None,
            }),
            Sync::Start => {
                if !active
                    .iter()
                    .any(|a| a.stream.is_none() && a.name == fs.name)
                {
                    out.push(Action::Play {
                        sound: fs,
                        from: 0.0,
                        times,
                        stream: None,
                    });
                }
            }
            Sync::Stop => out.extend(
                active
                    .iter()
                    .filter(|a| a.stream.is_none() && a.name == fs.name)
                    .map(|a| Action::Stop(a.id)),
            ),
        }
    }
    // Streams whose span playback left.
    for a in active {
        if let Some(key) = a.stream
            && !kept.contains(&key)
            && !out.contains(&Action::Stop(a.id))
        {
            out.push(Action::Stop(a.id));
        }
    }
    out
}

/// The stage's sounds and the mixer playing them.
#[derive(Debug, Default)]
pub struct StageAudio {
    #[cfg(not(target_arch = "wasm32"))]
    mixer: ide_player::mixer::Mixer,
    active: Vec<Active>,
}

impl StageAudio {
    /// Playback entered `frame` of `tl` (`next`: straight from the frame before).
    pub fn enter(&mut self, doc: &Document, tl: &TimelineRef, frame: u32, next: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mixer = &self.mixer;
            self.active.retain(|a| mixer.playing(a.id));
        }
        for a in actions(doc, tl, frame, next, &self.active) {
            match a {
                Action::Stop(id) => {
                    self.active.retain(|x| x.id != id);
                    #[cfg(not(target_arch = "wasm32"))]
                    self.mixer.stop(id);
                }
                Action::Play {
                    sound: fs,
                    from,
                    times,
                    stream,
                } => {
                    let Some((rate, channels, samples, levels)) = sound::frame_samples(doc, &fs)
                    else {
                        continue;
                    };
                    let skip = (from * f64::from(rate)) as usize;
                    // A stream starting past its sound's end is silent.
                    if stream.is_some()
                        && times != u32::MAX
                        && skip * usize::from(channels) >= samples.len() * times as usize
                    {
                        continue;
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let id = self
                            .mixer
                            .play(rate, channels, samples, skip, times, levels);
                        self.active.push(Active {
                            id,
                            name: fs.name.clone(),
                            stream,
                        });
                    }
                    #[cfg(target_arch = "wasm32")]
                    let _ = (rate, channels, samples, skip, stream, levels);
                }
            }
        }
    }

    /// Playback stopped (or Mute Sounds): every sound stops.
    pub fn stop_all(&mut self) {
        self.active.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.mixer.stop_all();
    }

    /// Playback reached its end: the stream sounds stop.
    pub fn stop_streams(&mut self) {
        for a in self.active.iter().filter(|a| a.stream.is_some()) {
            #[cfg(not(target_arch = "wasm32"))]
            self.mixer.stop(a.id);
            #[cfg(target_arch = "wasm32")]
            let _ = a;
        }
        self.active.retain(|a| a.stream.is_none());
    }

    pub fn is_silent(&self) -> bool {
        self.active.is_empty()
    }
}
