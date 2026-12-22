//! Sounds on timelines.

use crate::*;

/// The keyframes of a timeline's layers that start a sound (guide layers left out), top
/// layer first.
pub(crate) fn sound_frames(layers: &[&Layer]) -> Vec<ide_model::timeline::Frame> {
    layers
        .iter()
        .filter(|l| !matches!(l.layer_type.as_deref(), Some("guide" | "folder")))
        .flat_map(|l| l.frames.iter().flat_map(|l| l.iter()))
        .filter(|f| f.sound_name.as_deref().is_some_and(|n| !n.is_empty()))
        .cloned()
        .collect()
}

impl Publisher<'_> {
    /// The movie's sound playback format: from every event sound its timelines start (main
    /// timeline and movie clips) and every sound exported in the first frame.
    pub(crate) fn sound_prepass(&mut self) {
        let doc = self.doc.clone();
        let mut used: Vec<(String, bool)> = Vec::new();
        let (mut any, mut streams) = (false, false);
        let mut timelines: Vec<&Timeline> = doc.scenes().collect();
        for s in doc.symbols.values() {
            if s.item.symbol_type.as_deref() != Some("graphic")
                && let Some(t) = s.item.timeline()
            {
                timelines.push(t);
            }
        }
        for t in timelines {
            let layers: Vec<&Layer> = t.layers.iter().flat_map(|l| l.iter()).collect();
            // Embedded video's audio plays as a stream sound.
            streams |= !self.video_audio(&layers).is_empty();
            for f in sound_frames(&layers) {
                any = true;
                streams |= f.sound_sync.as_deref() == Some("stream");
                if !matches!(f.sound_sync.as_deref(), Some("stream" | "stop")) {
                    used.push((f.sound_name.clone().unwrap_or_default(), sound::pans(&f)));
                }
            }
        }
        for i in self.sounds.values() {
            if (i.linkage_export_for_as == Some(true)
                || (self.settings.as_version <= 2 && i.linkage_export_for_rs == Some(true)))
                && (i.linkage_export_in_first_frame != Some(false)
                    || in_names(&self.script_names, i.linkage_class_name.as_deref()))
                && let Some(n) = &i.name
            {
                any = true;
                used.push((n.clone(), false));
            }
        }
        if !(any || streams) {
            return;
        }
        // Sounds the event setting's Disable leaves out don't count.
        let a = self.settings.audio;
        used.retain(|(n, _)| {
            !a.event_disabled
                || self.sounds.get(n).is_some_and(|it| {
                    !a.override_sounds && (it.export_format.is_some() || it.export_bits.is_some())
                })
        });
        self.event_sounds = !used.is_empty();
        let mut pb = sound::Playback {
            stream: (streams && !a.stream_disabled).then(|| sound::stream_export(&a).rate),
            ..Default::default()
        };
        for (name, pans) in used {
            let Some(it) = self.sounds.get(&name) else {
                continue;
            };
            let Some(src) = sound::source(&doc, it) else {
                continue;
            };
            let e = sound::event_export(it, &src, &self.settings.audio);
            let eight = e.codec == sound::Codec::Raw
                && matches!(&src, sound::Source::Pcm(p)
                    if p.raw8.is_some() && p.rate <= e.rate && (p.channels == 2) == e.stereo);
            pb.add(&e, !eight, matches!(src, sound::Source::Mp3 { .. }));
            pb.stereo |= pans;
        }
        self.playback = Some(pb.byte());
    }

    /// The audio of the embedded videos on `layers`' keyframes, as stream sounds: a video plays its
    /// sound over its keyframe.
    pub(crate) fn video_audio(&self, layers: &[&Layer]) -> Vec<sound::Span> {
        let mut out = Vec::new();
        for f in layers
            .iter()
            .filter(|l| !matches!(l.layer_type.as_deref(), Some("guide" | "folder")))
            .flat_map(|l| l.frames.iter().flat_map(|l| l.iter()))
        {
            for e in f.elements.iter().flat_map(|l| l.iter()) {
                let PageElement::Video(v) = e else { continue };
                let Some(d) = v
                    .library_item_name
                    .as_deref()
                    .and_then(|n| self.video_data(n))
                    .and_then(ide_xfl::video::decode)
                else {
                    continue;
                };
                if d.audio.is_empty() || d.rate <= 0.0 {
                    continue;
                }
                let channels = d.channels.clamp(1, 2) as usize;
                let data: Vec<i16> = if d.bits == 8 {
                    d.audio.iter().map(|&b| (i16::from(b) - 128) << 8).collect()
                } else {
                    d.audio
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| i16::from_le_bytes(*c))
                        .collect()
                };
                let s = f.index.unwrap_or(0);
                out.push(sound::Span::whole(
                    s,
                    s + f.duration().max(1),
                    sound::Pcm {
                        rate: d.rate as u32,
                        channels,
                        data,
                        raw8: None,
                    },
                ));
            }
        }
        out
    }

    /// A timeline's stream sounds, mixed and cut into a block per frame (with `video`, the
    /// embedded videos' audio).
    pub(crate) fn timeline_stream(
        &mut self,
        frames: &[ide_model::timeline::Frame],
        video: Vec<sound::Span>,
    ) -> Option<sound::Stream> {
        let mut spans = video;
        for f in frames
            .iter()
            .filter(|f| f.sound_sync.as_deref() == Some("stream"))
        {
            let name = f.sound_name.clone().unwrap_or_default();
            let Some(it) = self.sounds.get(&name) else {
                continue;
            };
            let Some(pcm) = sound::source(&self.doc, it).and_then(|s| sound::decode(&s)) else {
                self.note(
                    false,
                    "",
                    format!("The sound \"{name}\" has no sound data: it is left out."),
                );
                continue;
            };
            spans.push(sound::Span::of(f, pcm));
        }
        if spans.is_empty() {
            return None;
        }
        if self.settings.audio.stream_disabled {
            return None;
        }
        let e = sound::stream_export(&self.settings.audio);
        sound::stream(&spans, e, self.doc.dom.frame_rate())
    }
}
