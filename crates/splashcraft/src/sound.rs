//! Sounds in the app, as legacy 5.5 shows them:
//! - waveforms (the Library preview, the Timeline, the dialogs) from cached peaks;
//! - the Properties panel's Sound section for a keyframe;
//! - Edit Envelope, Sound Properties, and Publish Settings' Sound Settings.

use crate::modal::{DialogButton as _, ShowModal as _};
use crate::session::Session;
use egui::{Color32, Pos2, Rect, Stroke, pos2, vec2};
use ide_command::frames::Op;
use ide_command::sound::{
    self as snd, Compression, Effect, EnvPoint, FrameSound, MP3_KBPS, Mp3Quality, Pcm,
    SoundLinkage, Sync,
};
use ide_model::{Document, LibItem};
use ide_player::mixer::{Level, level_at};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The colour legacy 5.5 draws waveforms in.
pub const WAVE: Color32 = Color32::from_rgb(0x99, 0x99, 0xFF);

/// A sound's audio and its peaks: per channel, the (min, max) of each block of frames.
#[derive(Debug)]
pub struct Wave {
    pub pcm: Pcm,
    pub block: usize,
    pub peaks: Vec<Vec<(i16, i16)>>,
}

impl Wave {
    fn new(pcm: Pcm) -> Wave {
        let ch = usize::from(pcm.channels.max(1));
        let block = 64;
        let frames = pcm.frames();
        let peaks = (0..ch)
            .map(|c| {
                (0..frames.div_ceil(block))
                    .map(|b| {
                        let (mut lo, mut hi) = (i16::MAX, i16::MIN);
                        for f in b * block..((b + 1) * block).min(frames) {
                            let v = pcm.samples[f * ch + c];
                            lo = lo.min(v);
                            hi = hi.max(v);
                        }
                        (lo, hi)
                    })
                    .collect()
            })
            .collect();
        Wave { pcm, block, peaks }
    }

    pub fn channels(&self) -> usize {
        self.peaks.len()
    }

    /// Draws channel `c` from frame `from` to `to` across `rect`.
    pub fn draw(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        c: usize,
        from: f64,
        to: f64,
        color: Color32,
    ) {
        self.draw_plays(painter, rect, c, from, to, 0..self.pcm.frames(), 1.0, color);
    }

    /// The same for `plays` plays of the frames `part` one after the other, `from` and `to`
    /// counted from the first one's start.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_plays(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        c: usize,
        from: f64,
        to: f64,
        part: std::ops::Range<usize>,
        plays: f64,
        color: Color32,
    ) {
        if part.is_empty() {
            return;
        }
        let len = part.len() as f64;
        let Some(peaks) = self.peaks.get(c) else {
            return;
        };
        let mid = rect.center().y;
        let half = rect.height() / 2.0;
        let w = rect.width().max(1.0) as usize;
        let per_px = (to - from) / w as f64;
        let mut line = Vec::with_capacity(w * 2);
        for x in 0..w {
            let a = from + x as f64 * per_px;
            if a < 0.0 || a >= len * plays {
                continue;
            }
            let a = part.start as f64 + a % len;
            let b = (a + per_px.max(1.0)).min(part.end as f64);
            let (b0, b1) = (
                (a.max(0.0) as usize) / self.block,
                ((b.max(0.0) as usize) / self.block + 1).min(peaks.len()),
            );
            let (mut lo, mut hi) = (0i32, 0i32);
            for &(l, h) in peaks.get(b0..b1).unwrap_or_default() {
                lo = lo.min(i32::from(l));
                hi = hi.max(i32::from(h));
            }
            let px = rect.left() + x as f32;
            line.push(pos2(px, mid - hi as f32 / 32768.0 * half));
            line.push(pos2(px, mid - lo as f32 / 32768.0 * half + 0.5));
        }
        for p in line.chunks(2) {
            painter.line_segment([p[0], p[1]], Stroke::new(1.0, color));
        }
    }
}

/// A library sound by name.
pub fn item<'a>(doc: &'a Document, name: &str) -> Option<&'a LibItem> {
    doc.dom
        .media
        .as_ref()?
        .iter()
        .find(|m| m.kind == "DOMSoundItem" && m.name.as_deref() == Some(name))
}

/// A library sound's audio and peaks, decoded once per data file.
pub fn wave(doc: &Document, name: &str) -> Option<Arc<Wave>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Wave>>>> = OnceLock::new();
    let it = item(doc, name)?;
    let key = format!("{}|{:?}", it.sound_data_href.as_deref()?, it.data_length);
    let cache = CACHE.get_or_init(Default::default);
    if let Some(w) = cache.lock().ok()?.get(&key) {
        return Some(Arc::clone(w));
    }
    let w = Arc::new(Wave::new(snd::samples(doc, it)?));
    cache.lock().ok()?.insert(key, Arc::clone(&w));
    Some(w)
}

/// Starts playing a library sound (with a frame's envelope and in/out points applied).
pub fn play(
    doc: &Document,
    name: &str,
    frame: Option<&FrameSound>,
) -> Option<ide_player::preview::SoundPreview> {
    let w = wave(doc, name)?;
    let pcm = &w.pcm;
    let (ch, samples) = match frame {
        None => (pcm.channels.max(1), pcm.samples.clone()),
        // With its repeats, for at most a minute.
        Some(fs) => {
            let len = cut(pcm, fs).len();
            let total = (len as f64 * plays(fs)) as usize;
            enveloped(pcm, fs, 0..total.min(len.max(pcm.rate as usize * 60)))
        }
    };
    match ide_player::preview::SoundPreview::play(pcm.rate, ch, Arc::new(samples)) {
        Ok(p) => Some(p),
        Err(e) => {
            log::warn!("{name}: can't play: {e} ({ch} channels)");
            None
        }
    }
}

/// A keyframe's sound: its library sound between the frame's in and out points (rate,
/// channels, samples), and its levels over all its plays.
#[allow(clippy::type_complexity)]
pub fn frame_samples(
    doc: &Document,
    fs: &FrameSound,
) -> Option<(u32, u16, Arc<Vec<i16>>, Vec<Level>)> {
    let w = wave(doc, &fs.name)?;
    let ch = w.pcm.channels.max(1);
    let part = cut(&w.pcm, fs);
    let samples = &w.pcm.samples[part.start * usize::from(ch)..part.end * usize::from(ch)];
    Some((
        w.pcm.rate,
        ch,
        Arc::new(samples.to_vec()),
        levels(fs, w.pcm.rate),
    ))
}

/// Scrub Audio: the piece of each stream sound playing at `frame` of timeline `tl`, one
/// frame long (rate, channels, samples), with its envelope.
pub fn frame_slices(
    doc: &Document,
    tl: &ide_render::TimelineRef,
    frame: u32,
) -> Vec<(u32, u16, Vec<i16>)> {
    let Some(t) = doc.timeline(tl) else {
        return Vec::new();
    };
    let fps = doc.dom.frame_rate().max(1.0);
    let mut out = Vec::new();
    for layer in t.layers.iter().flat_map(ide_model::List::iter) {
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
        if fs.sync != ide_command::sound::Sync::Stream {
            continue;
        }
        let Some(w) = wave(doc, &fs.name) else {
            continue;
        };
        let per = (f64::from(w.pcm.rate) / fps) as usize;
        let at = (frame - fr.index.unwrap_or(0)) as usize * per;
        let (channels, samples) = enveloped(&w.pcm, &fs, at..at + per);
        if !samples.is_empty() {
            out.push((w.pcm.rate, channels, samples));
        }
    }
    out
}

/// How often a keyframe's sound plays (32767 times when it loops, as it is published).
pub fn plays(fs: &FrameSound) -> f64 {
    if fs.looping {
        32767.0
    } else {
        f64::from(fs.repeat.max(1))
    }
}

/// The frames of `pcm` between a frame's in and out points.
pub fn cut(pcm: &Pcm, fs: &FrameSound) -> std::ops::Range<usize> {
    let at = |p: u32| (u64::from(p) * u64::from(pcm.rate) / 44100) as usize;
    let to = fs.out_point.map_or(pcm.frames(), at).min(pcm.frames());
    fs.in_point.map_or(0, at).min(to)..to
}

/// A frame's envelope, in frames of a sound at `rate` from its in point.
fn levels(fs: &FrameSound, rate: u32) -> Vec<Level> {
    fs.envelope
        .iter()
        .map(|p| Level {
            at: f64::from(p.mark44) * f64::from(rate) / 44100.0,
            left: f32::from(p.left) / 32768.0,
            right: f32::from(p.right) / 32768.0,
        })
        .collect()
}

/// Frames `range` of a keyframe's sound as it plays, its repeats one after the other:
/// channels (2 when the sound is stereo or the envelope pans) and samples.
fn enveloped(pcm: &Pcm, fs: &FrameSound, range: std::ops::Range<usize>) -> (u16, Vec<i16>) {
    let ch = usize::from(pcm.channels.max(1));
    let part = cut(pcm, fs);
    let total = if fs.looping {
        usize::MAX
    } else {
        part.len().saturating_mul(fs.repeat.max(1) as usize)
    };
    let levels = levels(fs, pcm.rate);
    let stereo = ch == 2 || levels.iter().any(|p| p.left != p.right);
    let mut out = Vec::new();
    if !part.is_empty() {
        for f in range.start..range.end.min(total) {
            let i = (part.start + f % part.len()) * ch;
            let (l, r) = level_at(&levels, f as f64);
            out.push((f32::from(pcm.samples[i]) * l) as i16);
            if stereo {
                out.push((f32::from(pcm.samples[i + ch - 1]) * r) as i16);
            }
        }
    }
    (if stereo { 2 } else { 1 }, out)
}

fn label(ui: &mut egui::Ui, text: &str) {
    ui.add_sized(
        [90.0, 16.0],
        egui::Label::new(egui::RichText::new(text).weak()),
    );
}

/// The Properties panel's Sound section for keyframe `start` of layer `li` (legacy 5.5's
/// `frame-props.png`): Name, Effect with the edit button, Sync, Repeat or Loop and its count, and
/// the sound's info line. Returns an edit and whether to open Edit Envelope.
pub fn frame_section(
    ui: &mut egui::Ui,
    s: &Session,
    fr: &ide_model::timeline::Frame,
    li: usize,
    start: u32,
) -> (Option<(&'static str, Op)>, bool) {
    let cur = FrameSound::of(fr);
    let mut next = cur.clone();
    let mut edit = false;
    let sounds: Vec<String> = s
        .doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .filter(|m| m.kind == "DOMSoundItem")
        .filter_map(|m| m.name.clone())
        .collect();
    if !crate::properties::section(ui, "SOUND") {
        return (None, false);
    }
    ui.horizontal(|ui| {
        label(ui, "Name");
        let shown = cur.as_ref().map_or("None", |c| c.name.as_str()).to_owned();
        egui::ComboBox::from_id_salt(("sound-name", li, start))
            .selected_text(shown)
            .width(108.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(cur.is_none(), "None").clicked() {
                    next = None;
                }
                for n in &sounds {
                    let on = cur.as_ref().is_some_and(|c| &c.name == n);
                    if ui.selectable_label(on, n).clicked() && !on {
                        let mut f = cur.clone().unwrap_or_else(|| FrameSound::new(n));
                        f.name = n.clone();
                        if let Some(it) = item(&s.doc, n)
                            && f.effect != Effect::Custom
                        {
                            f.envelope = f.effect.envelope(snd::length44(it));
                        }
                        f.in_point = None;
                        f.out_point = None;
                        next = Some(f);
                    }
                }
            })
            .response
            .on_hover_text("Sound name");
    });
    if let Some(c) = &cur {
        let len44 = item(&s.doc, &c.name).map_or(0, snd::length44);
        ui.horizontal(|ui| {
            label(ui, "Effect");
            let mut e = c.effect;
            egui::ComboBox::from_id_salt(("sound-effect", li, start))
                .selected_text(e.label())
                .width(80.0)
                .show_ui(ui, |ui| {
                    for x in Effect::ALL {
                        ui.selectable_value(&mut e, x, x.label());
                    }
                })
                .response
                .on_hover_text("Sound effect");
            if e != c.effect {
                let mut f = c.clone();
                f.effect = e;
                if e == Effect::Custom {
                    edit = true;
                } else {
                    f.envelope = e.envelope(len44);
                }
                next = Some(f);
            }
            if ui
                .button("✏")
                .on_hover_text("Edit sound envelope")
                .clicked()
            {
                edit = true;
            }
        });
        ui.horizontal(|ui| {
            label(ui, "Sync");
            let mut y = c.sync;
            egui::ComboBox::from_id_salt(("sound-sync", li, start))
                .selected_text(y.label())
                .width(108.0)
                .show_ui(ui, |ui| {
                    for x in Sync::ALL {
                        ui.selectable_value(&mut y, x, x.label());
                    }
                })
                .response
                .on_hover_text("Sync sound");
            if y != c.sync {
                let mut f = c.clone();
                f.sync = y;
                next = Some(f);
            }
        });
        ui.horizontal(|ui| {
            label(ui, "");
            let mut looping = c.looping;
            egui::ComboBox::from_id_salt(("sound-loop", li, start))
                .selected_text(if looping { "Loop" } else { "Repeat" })
                .width(56.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut looping, false, "Repeat");
                    ui.selectable_value(&mut looping, true, "Loop");
                })
                .response
                .on_hover_text("Sound loop");
            if looping != c.looping {
                let mut f = c.clone();
                f.looping = looping;
                f.repeat = 1;
                next = Some(f);
            }
            if !c.looping {
                ui.label("×");
                let mut n = c.repeat.max(1);
                let r = ui
                    .add(egui::DragValue::new(&mut n).range(1..=65535))
                    .on_hover_text("Number of times to loop");
                if n != c.repeat.max(1) && (r.lost_focus() || r.drag_stopped() || !r.dragged()) {
                    let mut f = c.clone();
                    f.repeat = n;
                    next = Some(f);
                }
            }
        });
        if let Some(it) = item(&s.doc, &c.name) {
            ui.horizontal(|ui| {
                label(ui, "");
                ui.add(
                    egui::Label::new(egui::RichText::new(snd::info_line(&s.doc, it)).small())
                        .truncate(),
                );
            });
        }
    } else {
        // No sound: its settings greyed at their defaults, as legacy 5.5 shows them.
        ui.scope(|ui| {
            ui.disable();
            ui.horizontal(|ui| {
                label(ui, "Effect");
                egui::ComboBox::from_id_salt(("sound-effect-none", li, start))
                    .selected_text("None")
                    .width(80.0)
                    .show_ui(ui, |_| {});
                let _ = ui.button("✏");
            });
            ui.horizontal(|ui| {
                label(ui, "Sync");
                egui::ComboBox::from_id_salt(("sound-sync-none", li, start))
                    .selected_text(Sync::Event.label())
                    .width(108.0)
                    .show_ui(ui, |_| {});
            });
            ui.horizontal(|ui| {
                label(ui, "");
                egui::ComboBox::from_id_salt(("sound-loop-none", li, start))
                    .selected_text("Repeat")
                    .width(56.0)
                    .show_ui(ui, |_| {});
                ui.label("× 1");
            });
        });
        ui.horizontal(|ui| {
            label(ui, "");
            ui.label("No sound selected");
        });
    }
    let op = (next != cur).then_some(("Sound", Op::Sound(start, next)));
    (op, edit)
}

// ---------------------------------------------------------------------------------------
// Edit Envelope

/// What is being dragged in Edit Envelope.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// An envelope point, in the left (false) or right (true) channel's pane.
    Point(usize, bool),
    In,
    Out,
}

/// Edit Envelope (`edit-envelope.png`): the effect, each channel's waveform with its
/// envelope (up to eight points; click a line to add one, drag one out to remove it), the
/// in and out points on the ruler between them, zoom, seconds or frames, play and stop.
pub struct EnvelopeDialog {
    pub layer: usize,
    pub start: u32,
    pub sound: FrameSound,
    len44: u32,
    /// 44 kHz samples per pixel.
    scale: f64,
    /// The first sample shown (44 kHz).
    scroll: f64,
    frames_units: bool,
    drag: Option<Drag>,
    preview: Option<ide_player::preview::SoundPreview>,
}

impl std::fmt::Debug for EnvelopeDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnvelopeDialog")
            .field("sound", &self.sound)
            .finish_non_exhaustive()
    }
}

/// Edit Envelope's answer.
#[derive(Debug)]
pub enum EnvelopeAnswer {
    Ok(FrameSound),
    Cancel,
}

const PANE_W: f32 = 440.0;
const PANE_H: f32 = 140.0;
const MAX_POINTS: usize = 8;
/// The plays of a looping sound Edit Envelope can scroll over.
const MAX_PLAYS: f64 = 100.0;

impl EnvelopeDialog {
    /// The dialog for the sound on keyframe `start` of layer `layer`, if it has one.
    pub fn new(s: &Session, layer: usize, start: u32) -> Option<EnvelopeDialog> {
        let tl = s.timeline()?;
        let l = tl.layers.as_ref()?.iter().nth(layer)?;
        let fr = l
            .frames
            .as_ref()?
            .iter()
            .find(|f| f.index.unwrap_or(0) == start)?;
        let mut sound = FrameSound::of(fr)?;
        let len44 = item(&s.doc, &sound.name)
            .map_or(44100, snd::length44)
            .max(1);
        if sound.envelope.is_empty() {
            sound.envelope = sound.effect.envelope(len44);
        }
        Some(EnvelopeDialog {
            layer,
            start,
            sound,
            len44,
            scale: f64::from(len44) / f64::from(PANE_W),
            scroll: 0.0,
            frames_units: false,
            drag: None,
            preview: None,
        })
    }

    /// How often the sound plays.
    fn plays(&self) -> f64 {
        plays(&self.sound)
    }

    pub fn show(&mut self, ctx: &egui::Context, s: &Session) -> Option<EnvelopeAnswer> {
        let mut answer = None;
        let mut open = true;
        let wave = wave(&s.doc, &self.sound.name);
        let fps = s.doc.dom.frame_rate().max(1.0);
        egui::Window::new("Edit Envelope")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Effect:");
                    let mut e = self.sound.effect;
                    egui::ComboBox::from_id_salt("envelope effect")
                        .selected_text(e.label())
                        .show_ui(ui, |ui| {
                            for x in Effect::ALL {
                                ui.selectable_value(&mut e, x, x.label());
                            }
                        });
                    if e != self.sound.effect {
                        self.sound.effect = e;
                        if e != Effect::Custom {
                            self.sound.envelope = e.envelope(self.len44);
                        }
                    }
                });
                let (rect, resp) = ui.allocate_exact_size(
                    vec2(PANE_W, PANE_H * 2.0 + 20.0),
                    egui::Sense::click_and_drag(),
                );
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, crate::theme::gray(0xff));
                let left = Rect::from_min_size(rect.min, vec2(PANE_W, PANE_H));
                let ruler = Rect::from_min_size(left.left_bottom(), vec2(PANE_W, 20.0));
                let right = Rect::from_min_size(ruler.left_bottom(), vec2(PANE_W, PANE_H));
                let x_of = |m: f64| rect.left() + ((m - self.scroll) / self.scale) as f32;
                let m_of =
                    |x: f32| (f64::from(x - rect.left()) * self.scale + self.scroll).max(0.0);
                let len44 = f64::from(self.len44);
                let in_m = f64::from(self.sound.in_point.unwrap_or(0));
                let out_m = f64::from(self.sound.out_point.unwrap_or(self.len44));
                let play_len = (out_m - in_m).max(1.0);
                let plays = self.plays();
                // Waveforms.
                if let Some(w) = &wave {
                    let k = f64::from(w.pcm.rate) / 44100.0;
                    let (a, b) = (
                        self.scroll * k,
                        (self.scroll + self.scale * f64::from(PANE_W)) * k,
                    );
                    let part = cut(&w.pcm, &self.sound);
                    for (pane, c) in [(left, 0), (right, w.channels().saturating_sub(1).min(1))] {
                        let area = pane.shrink2(vec2(0.0, 8.0));
                        // The sound itself; its repeats, lighter, from the out point on.
                        let split = if plays > 1.0 {
                            x_of(out_m).clamp(area.left(), area.right())
                        } else {
                            area.right()
                        };
                        let clip = |x0: f32, x1: f32| {
                            painter.with_clip_rect(Rect::from_x_y_ranges(x0..=x1, area.y_range()))
                        };
                        w.draw(
                            &clip(area.left(), split),
                            area,
                            c,
                            a,
                            b,
                            crate::theme::gray(0x80),
                        );
                        let from = part.start as f64;
                        w.draw_plays(
                            &clip(split, area.right()),
                            area,
                            c,
                            a - from,
                            b - from,
                            part.clone(),
                            plays,
                            crate::theme::gray(0xC0),
                        );
                    }
                }
                // The ruler: ticks in seconds or frames, the in and out points.
                painter.rect_filled(ruler, 0.0, crate::theme::gray(0xF4));
                let unit = if self.frames_units {
                    44100.0 / fps
                } else {
                    44100.0
                };
                let px_per_unit = unit / self.scale;
                let step = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0]
                    .into_iter()
                    .find(|s| s * px_per_unit >= 60.0)
                    .unwrap_or(200.0);
                let mut t = (self.scroll / unit / step).floor() * step;
                while x_of(t * unit) < rect.right() {
                    let x = x_of(t * unit);
                    painter.line_segment(
                        [pos2(x, ruler.bottom() - 6.0), pos2(x, ruler.bottom())],
                        Stroke::new(1.0, crate::theme::gray(0)),
                    );
                    let text = if self.frames_units || step >= 1.0 {
                        format!("{}", t.round())
                    } else {
                        let places = if step >= 0.1 { 1 } else { 2 };
                        format!("{t:.places$}")
                    };
                    painter.text(
                        pos2(x + 2.0, ruler.center().y),
                        egui::Align2::LEFT_CENTER,
                        text,
                        egui::FontId::proportional(9.0),
                        crate::theme::gray(0),
                    );
                    t += step;
                }
                for (m, _) in [(in_m, Drag::In), (out_m, Drag::Out)] {
                    let x = x_of(m);
                    painter.rect_filled(
                        Rect::from_center_size(pos2(x, ruler.center().y), vec2(4.0, 16.0)),
                        0.0,
                        crate::theme::gray(0x60),
                    );
                }
                // Outside the in and out points: greyed.
                for pane in [left, right] {
                    painter.rect_filled(
                        Rect::from_min_max(
                            pane.min,
                            pos2(x_of(in_m).max(pane.left()), pane.bottom()),
                        ),
                        0.0,
                        Color32::from_black_alpha(30),
                    );
                    painter.rect_filled(
                        Rect::from_min_max(
                            pos2(x_of(out_m).min(pane.right()), pane.top()),
                            pane.max,
                        ),
                        0.0,
                        Color32::from_black_alpha(30),
                    );
                }
                // A line at the in point and at the end of each play.
                let shown = self.scale * f64::from(PANE_W);
                let first = ((self.scroll - in_m) / play_len).ceil().max(0.0);
                let last = ((self.scroll + shown - in_m) / play_len).floor().min(plays);
                // Plays too short to tell apart have none.
                if play_len / self.scale >= 4.0 {
                    let mut k = first;
                    while k <= last {
                        let x = x_of(in_m + k * play_len);
                        for pane in [left, right] {
                            painter.vline(
                                x,
                                pane.y_range(),
                                Stroke::new(1.0, crate::theme::gray(0xA0)),
                            );
                        }
                        k += 1.0;
                    }
                }
                // Envelopes: their points count from the in point, over all the plays.
                let x_of_mark = |mark: u32| x_of(in_m + f64::from(mark));
                let mark_of =
                    |x: f32| (m_of(x) - in_m).clamp(0.0, (play_len * plays).min(4e9)) as u32;
                let y_of = |pane: Rect, level: u16| {
                    pane.bottom() - f32::from(level) / 32768.0 * pane.height()
                };
                let level_of = |pane: Rect, y: f32| {
                    (((pane.bottom() - y) / pane.height()).clamp(0.0, 1.0) * 32768.0) as u16
                };
                let pts = self.sound.envelope.clone();
                for (pane, right_ch) in [(left, false), (right, true)] {
                    let lv = |p: &EnvPoint| if right_ch { p.right } else { p.left };
                    let mut line: Vec<Pos2> = Vec::new();
                    if let Some(p) = pts.first() {
                        line.push(pos2(pane.left(), y_of(pane, lv(p))));
                    }
                    for p in &pts {
                        line.push(pos2(x_of_mark(p.mark44), y_of(pane, lv(p))));
                    }
                    if let Some(p) = pts.last() {
                        line.push(pos2(pane.right(), y_of(pane, lv(p))));
                    }
                    painter.add(egui::Shape::line(
                        line,
                        Stroke::new(1.0, crate::theme::gray(0x40)),
                    ));
                    for p in &pts {
                        let c = pos2(x_of_mark(p.mark44), y_of(pane, lv(p)));
                        painter.rect_stroke(
                            Rect::from_center_size(c, vec2(7.0, 7.0)),
                            0.0,
                            Stroke::new(1.0, crate::theme::gray(0)),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0, crate::theme::gray(0x80)),
                    egui::StrokeKind::Inside,
                );
                // Interaction.
                let hit = |p: Pos2| -> Option<Drag> {
                    if ruler.contains(p) {
                        if (p.x - x_of(in_m)).abs() < 5.0 {
                            return Some(Drag::In);
                        }
                        if (p.x - x_of(out_m)).abs() < 5.0 {
                            return Some(Drag::Out);
                        }
                        return None;
                    }
                    let (pane, right_ch) = if left.contains(p) {
                        (left, false)
                    } else {
                        (right, true)
                    };
                    pts.iter()
                        .position(|q| {
                            let l = if right_ch { q.right } else { q.left };
                            (pos2(x_of_mark(q.mark44), y_of(pane, l)) - p).length() < 6.0
                        })
                        .map(|i| Drag::Point(i, right_ch))
                };
                if resp.drag_started()
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    self.drag = hit(p);
                }
                if resp.clicked()
                    && let Some(p) = resp.interact_pointer_pos()
                    && hit(p).is_none()
                    && !ruler.contains(p)
                    && pts.len() < MAX_POINTS
                {
                    // A new point on the line where it was clicked (both channels at their
                    // current levels).
                    let (pane, right_ch) = if left.contains(p) {
                        (left, false)
                    } else {
                        (right, true)
                    };
                    let m = mark_of(p.x);
                    let i = pts.iter().position(|q| q.mark44 > m).unwrap_or(pts.len());
                    let at = |right: bool| -> u16 {
                        let lv = |q: &EnvPoint| if right { q.right } else { q.left };
                        match (i.checked_sub(1).and_then(|j| pts.get(j)), pts.get(i)) {
                            (Some(a), Some(b)) => {
                                let t = f64::from(m - a.mark44)
                                    / f64::from((b.mark44 - a.mark44).max(1));
                                (f64::from(lv(a)) + (f64::from(lv(b)) - f64::from(lv(a))) * t)
                                    as u16
                            }
                            (Some(a), None) => lv(a),
                            (None, Some(b)) => lv(b),
                            (None, None) => 32768,
                        }
                    };
                    let mut q = EnvPoint {
                        mark44: m,
                        left: at(false),
                        right: at(true),
                    };
                    if right_ch {
                        q.right = level_of(pane, p.y);
                    } else {
                        q.left = level_of(pane, p.y);
                    }
                    self.sound.envelope.insert(i, q);
                    self.sound.effect = Effect::Custom;
                }
                if resp.dragged()
                    && let (Some(d), Some(p)) = (self.drag, resp.interact_pointer_pos())
                {
                    match d {
                        Drag::In => {
                            self.sound.in_point = Some((m_of(p.x) as u32).min(out_m as u32))
                        }
                        Drag::Out => {
                            self.sound.out_point =
                                Some((m_of(p.x).min(len44) as u32).max(in_m as u32))
                        }
                        Drag::Point(i, right_ch) => {
                            let pane = if right_ch { right } else { left };
                            let lo = i
                                .checked_sub(1)
                                .and_then(|j| pts.get(j))
                                .map_or(0, |q| q.mark44);
                            let hi = pts.get(i + 1).map_or(u32::MAX, |q| q.mark44);
                            if let Some(q) = self.sound.envelope.get_mut(i) {
                                // The first point stays at the start.
                                q.mark44 = if i == 0 {
                                    0
                                } else {
                                    mark_of(p.x).clamp(lo, hi.max(lo))
                                };
                                let l = level_of(pane, p.y);
                                if right_ch {
                                    q.right = l;
                                } else {
                                    q.left = l;
                                }
                            }
                            self.sound.effect = Effect::Custom;
                        }
                    }
                }
                if resp.drag_stopped() {
                    // A point dragged out of the window goes (one always stays).
                    if let (Some(Drag::Point(i, _)), Some(p)) =
                        (self.drag, resp.interact_pointer_pos())
                        && !rect.expand(4.0).contains(p)
                        && self.sound.envelope.len() > 1
                    {
                        self.sound.envelope.remove(i);
                        self.sound.effect = Effect::Custom;
                    }
                    self.drag = None;
                }
                // Scroll.
                let shown = self.scale * f64::from(PANE_W);
                let end = (in_m + play_len * plays.min(MAX_PLAYS)).max(len44);
                let max_scroll = (end - shown).max(0.0);
                self.scroll = self.scroll.min(max_scroll);
                if max_scroll > 0.0 {
                    let mut v = self.scroll;
                    ui.add(egui::Slider::new(&mut v, 0.0..=max_scroll).show_value(false));
                    self.scroll = v;
                }
                ui.horizontal(|ui| {
                    if ui.button("▶").on_hover_text("Play sound").clicked() {
                        self.preview = play(&s.doc, &self.sound.name, Some(&self.sound));
                    }
                    if ui.button("■").on_hover_text("Stop sound").clicked() {
                        self.preview = None;
                    }
                    ui.add_space(PANE_W - 230.0);
                    if ui.button("+").on_hover_text("Zoom in").clicked() {
                        self.scale = (self.scale / 2.0).max(1.0);
                    }
                    if ui.button("−").on_hover_text("Zoom out").clicked() {
                        self.scale =
                            (self.scale * 2.0).min(end.max(len44 * 4.0) / f64::from(PANE_W));
                    }
                    ui.selectable_value(&mut self.frames_units, false, "s")
                        .on_hover_text("Seconds");
                    ui.selectable_value(&mut self.frames_units, true, "F")
                        .on_hover_text("Frames");
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancel").cancel_clicked() {
                        answer = Some(EnvelopeAnswer::Cancel);
                    }
                    if ui.button("OK").ok_clicked() {
                        answer = Some(EnvelopeAnswer::Ok(self.sound.clone()));
                    }
                });
            });
        if self
            .preview
            .as_ref()
            .is_some_and(ide_player::preview::SoundPreview::finished)
        {
            self.preview = None;
        }
        if self.preview.is_some() {
            ctx.request_repaint();
        }
        if !open {
            answer = Some(EnvelopeAnswer::Cancel);
        }
        answer
    }
}

// ---------------------------------------------------------------------------------------
// Compression settings (Sound Properties and Sound Settings)

/// The compression menu and the selected kind's options. `publish`: Publish Settings'
/// Sound Settings (Disable in place of Default, no imported MP3 quality); `mp3_source`: the
/// sound was imported as MP3 (offers "Use imported MP3 quality").
fn compression_ui(ui: &mut egui::Ui, c: &mut Compression, publish: bool, mp3_source: bool) {
    let kinds: &[&str] = if publish {
        &["Disable", "ADPCM", "MP3", "Raw", "Speech"]
    } else {
        &["Default", "ADPCM", "MP3", "Raw", "Speech"]
    };
    egui::Grid::new(("compression", publish))
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Compression:");
            let mut k = c.kind();
            egui::ComboBox::from_id_salt(("compression kind", publish))
                .selected_text(k)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for x in kinds {
                        ui.selectable_value(&mut k, x, *x);
                    }
                });
            ui.end_row();
            if k != c.kind() {
                *c = if k == "MP3" && mp3_source && !publish {
                    Compression::ImportedMp3
                } else {
                    Compression::of_kind(k)
                };
            }
            if !publish && mp3_source && c.kind() == "MP3" {
                ui.label("");
                let mut imported = *c == Compression::ImportedMp3;
                if ui
                    .checkbox(&mut imported, "Use imported MP3 quality")
                    .changed()
                {
                    *c = if imported {
                        Compression::ImportedMp3
                    } else {
                        Compression::of_kind("MP3")
                    };
                }
                ui.end_row();
            }
            let rate_combo = |ui: &mut egui::Ui, rate: &mut u32, id: &str| {
                egui::ComboBox::from_id_salt((id, publish))
                    .selected_text(format!("{}kHz", snd::rate_khz(*rate)))
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for r in [5512, 11025, 22050, 44100] {
                            ui.selectable_value(rate, r, format!("{}kHz", snd::rate_khz(r)));
                        }
                    });
            };
            match c {
                Compression::Adpcm { bits, rate, mono } => {
                    ui.label("Preprocessing:");
                    ui.checkbox(mono, "Convert stereo to mono");
                    ui.end_row();
                    ui.label("Sample rate:");
                    rate_combo(ui, rate, "adpcm rate");
                    ui.end_row();
                    ui.label("ADPCM bits:");
                    egui::ComboBox::from_id_salt(("adpcm bits", publish))
                        .selected_text(format!("{bits} bit"))
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for b in 2..=5u8 {
                                ui.selectable_value(bits, b, format!("{b} bit"));
                            }
                        });
                    ui.end_row();
                }
                Compression::Mp3 {
                    kbps,
                    quality,
                    mono,
                } => {
                    ui.label("Preprocessing:");
                    // Stereo needs 20 kbps or more.
                    if *kbps < 20 {
                        let mut on = true;
                        ui.add_enabled(
                            false,
                            egui::Checkbox::new(&mut on, "Convert stereo to mono"),
                        );
                    } else {
                        ui.checkbox(mono, "Convert stereo to mono");
                    }
                    ui.end_row();
                    ui.label("Bit rate:");
                    egui::ComboBox::from_id_salt(("mp3 rate", publish))
                        .selected_text(format!("{kbps} kbps"))
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for k in MP3_KBPS {
                                ui.selectable_value(kbps, k, format!("{k} kbps"));
                            }
                        });
                    ui.end_row();
                    ui.label("Quality:");
                    egui::ComboBox::from_id_salt(("mp3 quality", publish))
                        .selected_text(quality.label())
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for q in Mp3Quality::ALL {
                                ui.selectable_value(quality, q, q.label());
                            }
                        });
                    ui.end_row();
                }
                Compression::Raw { rate, mono } => {
                    ui.label("Preprocessing:");
                    ui.checkbox(mono, "Convert stereo to mono");
                    ui.end_row();
                    ui.label("Sample rate:");
                    rate_combo(ui, rate, "raw rate");
                    ui.end_row();
                }
                Compression::Speech { rate } => {
                    ui.label("Sample rate:");
                    rate_combo(ui, rate, "speech rate");
                    ui.end_row();
                }
                _ => {}
            }
        });
}

// ---------------------------------------------------------------------------------------
// Sound Properties

/// Sound Properties (`props-*.png`): the waveform; on Options the name, source path,
/// import date, info line, compression and its estimate, device sound; on ActionScript the
/// linkage. Update, Import…, Test and Stop on the right.
pub struct SoundPropsDialog {
    pub name: String,
    short: String,
    compression: Compression,
    /// The ActionScript tab's settings, in the shape Symbol Properties edits.
    linkage: ide_command::library::ConvertLinkage,
    tab: usize,
    /// OK's question about a class with no definition (legacy 5.5's, Preferences ▸ Warnings), and
    /// its "Don't show again.".
    pub warn_class: bool,
    pub warn_dont: bool,
    /// The OK held while that question is asked.
    pub pending: Option<SoundPropsAnswer>,
    device: String,
    preview: Option<ide_player::preview::SoundPreview>,
}

impl std::fmt::Debug for SoundPropsDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundPropsDialog")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Sound Properties' answer.
#[derive(Debug)]
pub enum SoundPropsAnswer {
    Cancel,
    Ok {
        rename: Option<String>,
        compression: Compression,
        linkage: SoundLinkage,
        device: String,
    },
    /// Update: read the sound's source file again.
    Update,
    /// Import…: replace the sound with another file.
    Import,
    /// The ActionScript tab's ✓ or ✎ beside Class or Base Class, with the tab's settings.
    Class(crate::ClassButton, ide_command::library::ConvertLinkage),
}

/// The tab's settings as Symbol Properties edits them, and back.
fn to_convert(l: SoundLinkage) -> ide_command::library::ConvertLinkage {
    ide_command::library::ConvertLinkage {
        export_for_as: l.export_for_as,
        export_in_first_frame: l.export_in_first_frame,
        identifier: l.identifier,
        class_name: l.class_name,
        base_class: l.base_class,
        export_for_rs: l.export_for_rs,
        import_for_rs: l.import_for_rs,
        url: l.url,
    }
}

fn of_convert(l: ide_command::library::ConvertLinkage) -> SoundLinkage {
    SoundLinkage {
        export_for_as: l.export_for_as,
        export_in_first_frame: l.export_in_first_frame,
        identifier: l.identifier,
        class_name: l.class_name,
        base_class: l.base_class,
        export_for_rs: l.export_for_rs,
        import_for_rs: l.import_for_rs,
        url: l.url,
    }
}

impl SoundPropsDialog {
    /// OK's answer: the dialog's settings.
    pub fn ok_answer(&self) -> SoundPropsAnswer {
        let short = self.short.trim();
        let old = self.short_of_item();
        SoundPropsAnswer::Ok {
            rename: (!short.is_empty() && short != old).then(|| short.to_owned()),
            compression: self.compression,
            linkage: of_convert(self.linkage.clone()),
            device: self.device.clone(),
        }
    }

    /// The item's own name (without its folders): what Export for ActionScript fills in.
    fn short_of_item(&self) -> String {
        self.name
            .rsplit('/')
            .next()
            .unwrap_or(&self.name)
            .to_owned()
    }

    pub fn new(doc: &Document, name: &str) -> Option<SoundPropsDialog> {
        let it = item(doc, name)?;
        Some(SoundPropsDialog {
            name: name.to_owned(),
            short: name.rsplit('/').next().unwrap_or(name).to_owned(),
            compression: Compression::of_item(it),
            linkage: {
                // An exported sound shows its base class (legacy 5.5 doesn't save the default).
                let mut l = to_convert(SoundLinkage::of(it));
                if l.export_for_as && l.base_class.is_empty() {
                    l.base_class = snd::SOUND_BASE_CLASS.into();
                }
                l
            },
            tab: 0,
            warn_class: false,
            warn_dont: false,
            pending: None,
            device: it.device_sound_href.clone().unwrap_or_default(),
            preview: None,
        })
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        s: &Session,
        as3: bool,
    ) -> Option<SoundPropsAnswer> {
        let it = item(&s.doc, &self.name)?.clone();
        let mut answer = None;
        let mut open = true;
        let w = wave(&s.doc, &self.name);
        egui::Window::new("Sound Properties")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // The waveform, one lane per channel.
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(220.0, 180.0), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 0.0, crate::theme::gray(0xff));
                    if let Some(w) = &w {
                        let n = w.channels();
                        for c in 0..n {
                            let h = rect.height() / n as f32;
                            let lane = Rect::from_min_size(
                                pos2(rect.left(), rect.top() + h * c as f32),
                                vec2(rect.width(), h),
                            );
                            w.draw(
                                &painter,
                                lane.shrink(4.0),
                                c,
                                0.0,
                                w.pcm.frames() as f64,
                                WAVE,
                            );
                        }
                    }
                    ui.vertical(|ui| {
                        ui.set_width(380.0);
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.tab, 0, "Options");
                            ui.selectable_value(&mut self.tab, 1, "ActionScript");
                        });
                        ui.separator();
                        if self.tab == 0 {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.short).desired_width(360.0),
                            );
                            ui.label(
                                egui::RichText::new(
                                    it.source_external_filepath.clone().unwrap_or_default(),
                                )
                                .small(),
                            );
                            ui.add_space(6.0);
                            if let Some(t) = it.source_last_imported {
                                ui.label(import_date(local_time(t)));
                            }
                            ui.label(snd::info_line(&s.doc, &it));
                            ui.add_space(6.0);
                            compression_ui(
                                ui,
                                &mut self.compression,
                                false,
                                it.data_length.is_some(),
                            );
                            ui.add_space(6.0);
                            let text = match self.compression {
                                Compression::Default => {
                                    let (f, c) = publish_audio(s, false);
                                    format!(
                                        "Will use publish setting: {}",
                                        Compression::of_publish(f, c).publish_text()
                                    )
                                }
                                c => snd::info(&s.doc, &it)
                                    .and_then(|(_, _, stereo, secs, bytes)| {
                                        c.estimate(secs, stereo, bytes)
                                    })
                                    .unwrap_or_default(),
                            };
                            ui.label(text);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label("Device sound:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.device)
                                        .desired_width(240.0),
                                );
                            });
                        } else {
                            // ActionScript Linkage and Runtime Shared Library, as Symbol
                            // Properties'.
                            let f = crate::LinkageFor::sound(&self.short_of_item());
                            if let Some(b) = crate::linkage_groups(ui, &mut self.linkage, &f, as3) {
                                answer = Some(SoundPropsAnswer::Class(b, self.linkage.clone()));
                            }
                        }
                    });
                    ui.vertical(|ui| {
                        let b = |ui: &mut egui::Ui, t: &str| {
                            ui.add_sized([80.0, 22.0], egui::Button::new(t)).clicked()
                        };
                        if b(ui, "Update") {
                            answer = Some(SoundPropsAnswer::Update);
                        }
                        if b(ui, "Import…") {
                            answer = Some(SoundPropsAnswer::Import);
                        }
                        if b(ui, "Test") {
                            self.preview = play(&s.doc, &self.name, None);
                        }
                        if b(ui, "Stop") {
                            self.preview = None;
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancel").cancel_clicked() {
                        answer = Some(SoundPropsAnswer::Cancel);
                    }
                    if ui.button("OK").ok_clicked() {
                        answer = Some(self.ok_answer());
                    }
                });
            });
        if self
            .preview
            .as_ref()
            .is_some_and(ide_player::preview::SoundPreview::finished)
        {
            self.preview = None;
        }
        if self.preview.is_some() {
            ctx.request_repaint();
        }
        if !open {
            answer = Some(SoundPropsAnswer::Cancel);
        }
        answer
    }
}

/// Unix time `t` moved by the local time zone's offset then (daylight saving included),
/// so [`import_date`] reads local time, as Sound Properties shows it. Where the zone isn't
/// known (the browser), UTC.
pub(crate) fn local_time(t: u64) -> u64 {
    use chrono::TimeZone;
    let Ok(secs) = i64::try_from(t) else {
        return t;
    };
    let off = match chrono::Local.timestamp_opt(secs, 0) {
        chrono::LocalResult::Single(d) | chrono::LocalResult::Ambiguous(d, _) => {
            i64::from(d.offset().local_minus_utc())
        }
        chrono::LocalResult::None => 0,
    };
    u64::try_from(secs + off).unwrap_or(t)
}

/// "Saturday, November 14, 2026  7:49 PM" for an import time (Unix seconds; UTC unless
/// moved to local time by [`local_time`]).
pub(crate) fn import_date(t: u64) -> String {
    let days = (t / 86400) as i64;
    let secs = t % 86400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const DAYS: [&str; 7] = [
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
    ];
    let (h, min) = (secs / 3600, secs / 60 % 60);
    let (h12, ampm) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    format!(
        "{}, {} {d}, {y}  {h12}:{min:02} {ampm}",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(m - 1) as usize]
    )
}

/// Publish Settings' text for a sound default's codes ("MP3, 16 kbps, Mono").
pub fn compression_text(format: i32, compress: u32) -> String {
    Compression::of_publish(format, compress).publish_text()
}

/// Publish Settings' event (or stream) sound setting: (…Format, …Compress).
pub fn publish_audio(s: &Session, stream: bool) -> (i32, u32) {
    let which = if stream { "Stream" } else { "Event" };
    let get = |k: &str, d: &str| -> String {
        s.doc
            .publish_settings
            .as_ref()
            .and_then(|x| {
                let mut v = None;
                x.root.walk(&mut |e| {
                    if v.is_none() && e.name == k {
                        v = Some(e.text().trim().to_owned());
                    }
                });
                v
            })
            .unwrap_or_else(|| d.to_owned())
    };
    (
        get(&format!("{which}Format"), "0").parse().unwrap_or(0),
        get(&format!("{which}Compress"), "7").parse().unwrap_or(7),
    )
}

// ---------------------------------------------------------------------------------------
// Publish Settings ▸ Sound Settings

/// Publish Settings' Sound Settings (`sound-settings*.png`) for the stream or event
/// setting.
#[derive(Debug, Clone)]
pub struct SoundSettingsDialog {
    pub stream: bool,
    pub compression: Compression,
}

impl SoundSettingsDialog {
    pub fn new(stream: bool, format: i32, compress: u32) -> SoundSettingsDialog {
        SoundSettingsDialog {
            stream,
            compression: Compression::of_publish(format, compress),
        }
    }

    /// `Some(Some(setting))` on OK, `Some(None)` on Cancel.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Option<Compression>> {
        let mut answer = None;
        let mut open = true;
        egui::Window::new("Sound Settings")
            .id(egui::Id::new(("sound settings", self.stream)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        compression_ui(ui, &mut self.compression, true, false);
                    });
                    ui.vertical(|ui| {
                        if ui.button("OK").ok_clicked() {
                            answer = Some(Some(self.compression));
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            answer = Some(None);
                        }
                    });
                });
            });
        if !open {
            answer = Some(None);
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_dates_read_as_legacy_shows_them() {
        // hz400s's sourceLastImported in the publish probes (made 2026-11-13); Sound
        // Properties shows local time, this the UTC reading.
        assert_eq!(
            import_date(1_794_593_772),
            "Friday, November 13, 2026  6:16 PM"
        );
        assert_eq!(import_date(0), "Thursday, January 1, 1970  12:00 AM");
    }

    /// Local time is UTC moved by the zone's offset: with TZ set, the import time reads as
    /// a clock there would (EST in November, EDT in July).
    #[test]
    fn import_dates_in_local_time() {
        // Only checked where TZ names the zone (CI and this machine may differ).
        if std::env::var("TZ").as_deref() != Ok("America/New_York") {
            return;
        }
        assert_eq!(local_time(1_794_593_772), 1_794_593_772 - 5 * 3600);
        assert_eq!(local_time(1_783_000_000), 1_783_000_000 - 4 * 3600);
    }
}
