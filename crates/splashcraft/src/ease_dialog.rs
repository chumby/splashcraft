//! Edit Easing: legacy 5.5's "Custom Ease In / Ease Out" dialog for a classic tween, opened by the
//! pencil beside Properties ▸ Ease (screenshots there).
//!
//! - Property (Position, Rotation, Scale, Color, Filters; greyed and blank while "Use one
//!   setting for all properties" is ticked) picks the curve shown. A frame without a custom
//!   ease opens with the box ticked and "all" its quadratic ease as a curve.
//! - The plot: Tween 0–100% up, the span's frames across (frame 1 at the left). A click
//!   selects a point and shows its handles; dragging a point moves its handles with it
//!   (the end points stay), dragging a handle turns the other one to stay in line, keeping
//!   its length on screen; Cmd/Ctrl-click on the curve adds a point there; Delete or
//!   Backspace removes the selected one. The readout shows the selected point's frame and
//!   value.
//! - The arrow keys move the selected point (and its handles) a plot pixel, ten with Shift;
//!   Cmd/Ctrl+C copies the curve shown and Cmd/Ctrl+V pastes the copy over it, kept until
//!   SplashCraft quits (legacy 5.5 doesn't snap points to the grid).
//! - Play steps the playhead through the tween, Stop stops it. Reset puts the curve shown
//!   back to a straight line. Escape cancels.
//! - OK writes every curve shown or changed (to four decimals) and the checkbox; an edit
//!   turns the frame's custom ease on (`custom_ease::commit_dialog`).

use crate::modal::{DialogButton as _, ShowModal as _};
use crate::session::Session;
use egui::{Pos2, Rect, Stroke, pos2, vec2};
use ide_command::custom_ease::{self, TARGETS};

/// The plot's size, as legacy 5.5's.
const PLOT_W: f32 = 492.0;
const PLOT_H: f32 = 292.0;
/// How near (pixels) a click must be to a point, a handle or the curve.
const NEAR: f32 = 6.0;

/// The copied curve (Cmd/Ctrl+C), for every Edit Easing until SplashCraft quits.
static COPIED: std::sync::Mutex<Option<Vec<(f64, f64)>>> = std::sync::Mutex::new(None);

/// What the keys do to the curve shown: arrows move anchor `selected` a plot pixel (ten with
/// Shift), copy keeps the curve, paste puts the copy back.
/// The new curve, if it changed.
fn keys(
    c: &[(f64, f64)],
    selected: Option<usize>,
    events: &[egui::Event],
) -> Option<Vec<(f64, f64)>> {
    let mut out: Option<Vec<(f64, f64)>> = None;
    for e in events {
        let now = out.clone().unwrap_or_else(|| c.to_vec());
        match e {
            egui::Event::Copy => {
                if let Ok(mut k) = COPIED.lock() {
                    *k = Some(now);
                }
            }
            egui::Event::Paste(_) => {
                if let Some(k) = COPIED.lock().ok().and_then(|k| k.clone()) {
                    out = Some(k);
                }
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } => {
                let (dx, dy) = match key {
                    egui::Key::ArrowLeft => (-1.0, 0.0),
                    egui::Key::ArrowRight => (1.0, 0.0),
                    egui::Key::ArrowUp => (0.0, 1.0),
                    egui::Key::ArrowDown => (0.0, -1.0),
                    _ => continue,
                };
                let Some(a) = selected.filter(|&a| a < now.len()) else {
                    continue;
                };
                let k = if m.shift { 10.0 } else { 1.0 };
                let to = (
                    now[a].0 + k * dx / f64::from(PLOT_W),
                    now[a].1 + k * dy / f64::from(PLOT_H),
                );
                out = Some(custom_ease::move_anchor(&now, a, to));
            }
            _ => {}
        }
    }
    out.filter(|n| n != c)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Anchor(usize),
    Handle(usize),
}

#[derive(Debug)]
pub struct EaseDialog {
    pub layer: usize,
    pub start: u32,
    /// The tween's length in frames (frames 1 … duration + 1 across the plot).
    duration: u32,
    /// The curve per target (`TARGETS` order); `None`: not shown yet.
    curves: [Option<Vec<(f64, f64)>>; 6],
    /// Curves to write on OK (shown or changed).
    touched: [bool; 6],
    /// Curves made or changed here: written to four decimals (one only carried over keeps its
    /// values, as legacy 5.5's "all" from an ease: 0.3333333333333333).
    changed: [bool; 6],
    edited: bool,
    single: bool,
    /// The property picked (1 … 5 in `TARGETS`).
    prop: usize,
    selected: Option<usize>,
    drag: Option<Drag>,
    /// Playing: seconds into the preview.
    playing: Option<f64>,
}

/// Edit Easing's answer: `Some` closes the dialog.
#[derive(Debug)]
pub enum EaseAnswer {
    Ok {
        curves: Vec<(String, Vec<(f64, f64)>)>,
        single: bool,
        edited: bool,
    },
    Cancel,
}

impl EaseDialog {
    /// The dialog for the classic tween on keyframe `start` of layer `layer`.
    pub fn new(s: &Session, layer: usize, start: u32) -> Option<EaseDialog> {
        let tl = s.timeline()?;
        let l = tl.layers.as_ref()?.iter().nth(layer)?;
        let fr = l
            .frames
            .as_ref()?
            .iter()
            .find(|f| f.index.unwrap_or(0) == start)?;
        if fr.tween_type.as_deref() != Some("motion") {
            return None;
        }
        let has = fr.has_custom_ease == Some(true);
        let mut curves: [Option<Vec<(f64, f64)>>; 6] = Default::default();
        let mut touched = [false; 6];
        for (k, t) in TARGETS.iter().enumerate() {
            let c = custom_ease::get(fr, t);
            curves[k] = (!c.is_empty()).then_some(c);
        }
        if !has {
            // Opened without a custom ease: "all" is the tween's own ease.
            curves[0] = Some(custom_ease::from_acceleration(fr.acceleration.unwrap_or(0)));
            touched[0] = true;
        }
        Some(EaseDialog {
            layer,
            start,
            duration: fr.duration().max(1),
            curves,
            touched,
            changed: [false; 6],
            edited: false,
            single: !has || fr.use_single_ease_curve.unwrap_or(true),
            prop: 1,
            selected: None,
            drag: None,
            playing: None,
        })
    }

    /// For the self-screenshot: a point added mid-curve and selected.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn demo_point(&mut self) {
        let c = self.curve().clone();
        if let Some((n, i)) = custom_ease::insert(&c, 0.5) {
            self.set_curve(n);
            self.selected = Some(i);
        }
    }

    /// The target shown.
    fn target(&self) -> usize {
        if self.single { 0 } else { self.prop }
    }

    /// The curve shown, made a straight line (and to be written) when it had none.
    fn curve(&mut self) -> &mut Vec<(f64, f64)> {
        let k = self.target();
        self.touched[k] = true;
        if self.curves[k].is_none() {
            self.changed[k] = true;
        }
        self.curves[k].get_or_insert_with(|| custom_ease::LINEAR.to_vec())
    }

    fn set_curve(&mut self, c: Vec<(f64, f64)>) {
        *self.curve() = c;
        self.changed[self.target()] = true;
        self.edited = true;
    }

    fn answer(&self) -> EaseAnswer {
        let curves = TARGETS
            .iter()
            .enumerate()
            .filter(|(k, _)| self.touched[*k])
            .filter_map(|(k, t)| {
                let c = self.curves[k].as_ref()?;
                let c = if self.changed[k] {
                    custom_ease::rounded(c)
                } else {
                    c.clone()
                };
                Some(((*t).to_owned(), c))
            })
            .collect();
        EaseAnswer::Ok {
            curves,
            single: self.single,
            edited: self.edited,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, s: &mut Session) -> Option<EaseAnswer> {
        let mut answer = None;
        let mut open = true;
        egui::Window::new("Custom Ease In / Ease Out")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                self.controls(ui);
                self.plot(ui);
                ui.horizontal(|ui| {
                    if ui.button("■").on_hover_text("Stop").clicked() {
                        self.playing = None;
                    }
                    if ui.button("▶").on_hover_text("Play").clicked() {
                        self.playing = Some(0.0);
                    }
                    ui.add_space(120.0);
                    ui.label("Frames");
                    ui.add_space(60.0);
                    ui.label(self.readout());
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(220.0);
                    if ui.button("Reset").clicked() {
                        self.set_curve(custom_ease::LINEAR.to_vec());
                        self.selected = None;
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        answer = Some(EaseAnswer::Cancel);
                    }
                    if ui.button("    OK    ").ok_clicked() {
                        answer = Some(self.answer());
                    }
                });
            });
        if !open {
            answer = Some(EaseAnswer::Cancel);
        }
        // The preview: the playhead through the tween at the document's rate.
        if let Some(t) = self.playing.as_mut() {
            let fps = s.doc.dom.frame_rate().max(1.0);
            *t += f64::from(ctx.input(|i| i.stable_dt)).min(0.1);
            let k = (*t * fps) as u32;
            s.set_frame(self.start + k.min(self.duration));
            if k >= self.duration {
                self.playing = None;
            }
            ctx.request_repaint();
        }
        answer
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Property:");
            ui.add_enabled_ui(!self.single, |ui| {
                let names = ["", "Position", "Rotation", "Scale", "Color", "Filters"];
                egui::ComboBox::from_id_salt("ease property")
                    .selected_text(if self.single { "" } else { names[self.prop] })
                    .width(80.0)
                    .show_ui(ui, |ui| {
                        for (k, n) in names.iter().enumerate().skip(1) {
                            if ui.selectable_value(&mut self.prop, k, *n).changed() {
                                self.selected = None;
                            }
                        }
                    });
            });
            if ui
                .checkbox(&mut self.single, "Use one setting for all properties")
                .changed()
            {
                self.selected = None;
            }
        });
    }

    /// "Frame: 10.5, 72.3%" for the selected point; "--, --%" without one.
    fn readout(&self) -> String {
        let c = self.curves[self.target()].as_deref();
        match (self.selected, c) {
            (Some(i), Some(c)) if i < c.len() => {
                let (x, y) = c[i];
                format!(
                    "Frame:  {},   {}%",
                    sig3(1.0 + x * f64::from(self.duration)),
                    sig3(y * 100.0)
                )
            }
            _ => "Frame:  --,   --%".into(),
        }
    }

    fn plot(&mut self, ui: &mut egui::Ui) {
        let (outer, resp) = ui.allocate_exact_size(
            vec2(PLOT_W + 24.0, PLOT_H + 8.0),
            egui::Sense::click_and_drag(),
        );
        let rect = Rect::from_min_size(outer.min + vec2(20.0, 4.0), vec2(PLOT_W, PLOT_H));
        let painter = ui.painter_at(outer);
        let fg = ui.visuals().text_color();
        // "Tween", turned up the left side.
        let galley = painter.layout_no_wrap("Tween".into(), egui::FontId::proportional(11.0), fg);
        let at = pos2(outer.left() + 2.0, rect.center().y + galley.size().x / 2.0);
        painter.add(
            egui::epaint::TextShape::new(at, galley, fg).with_angle(-std::f32::consts::FRAC_PI_2),
        );
        painter.rect_filled(rect, 0.0, crate::theme::gray(0xff));
        let grid = Stroke::new(1.0, crate::theme::gray(0xEB));
        let label = crate::theme::gray(0x99);
        let font = egui::FontId::proportional(10.0);
        let d = self.duration as f32;
        let x_of = |x: f64| rect.left() + x as f32 * PLOT_W;
        let y_of = |y: f64| rect.bottom() - y as f32 * PLOT_H;
        // A line per frame, a label every few.
        let step = [1u32, 2, 5, 10, 20, 50, 100]
            .into_iter()
            // Legacy 5.5 labels every second frame of 20 (52 px apart).
            .find(|k| *k as f32 * PLOT_W / d >= 40.0)
            .unwrap_or(200);
        for f in 1..=self.duration + 1 {
            let x = rect.left() + (f - 1) as f32 / d * PLOT_W;
            if PLOT_W / d >= 4.0 || f % step == 0 {
                painter.vline(x, rect.y_range(), grid);
            }
            if f % step == 0 {
                painter.text(
                    pos2(x, rect.bottom() - 2.0),
                    egui::Align2::CENTER_BOTTOM,
                    f.to_string(),
                    font.clone(),
                    label,
                );
            }
        }
        for k in 1..=10 {
            let y = rect.bottom() - k as f32 / 10.0 * PLOT_H;
            painter.hline(rect.x_range(), y, grid);
            painter.text(
                pos2(rect.left() + 3.0, y + 1.0),
                egui::Align2::LEFT_TOP,
                format!("{}%", k * 10),
                font.clone(),
                label,
            );
        }
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, crate::theme::gray(0xB0)),
            egui::StrokeKind::Inside,
        );
        let to_px = |p: (f64, f64)| pos2(x_of(p.0), y_of(p.1));
        let from_px = |p: Pos2| {
            (
                f64::from((p.x - rect.left()) / PLOT_W),
                f64::from((rect.bottom() - p.y) / PLOT_H),
            )
        };
        // Input.
        let c = self.curve().clone();
        let cmd = ui.input(|i| i.modifiers.command);
        if resp.drag_started() || (resp.clicked() && cmd) {
            if let Some(p) = resp.interact_pointer_pos() {
                let near = |q: (f64, f64)| to_px(q).distance(p) <= NEAR;
                let handle = self.selected.and_then(|a| {
                    [a.wrapping_sub(1), a + 1]
                        .into_iter()
                        .find(|&h| h < c.len() && near(c[h]))
                });
                let anchor = (0..c.len()).step_by(3).find(|&i| near(c[i]));
                if let Some(h) = handle {
                    self.drag = Some(Drag::Handle(h));
                } else if let Some(a) = anchor {
                    self.selected = Some(a);
                    self.drag = Some(Drag::Anchor(a));
                } else if cmd {
                    let (x, _) = from_px(p);
                    let y = custom_ease::value_at(&c, x);
                    if (y_of(y) - p.y).abs() <= NEAR
                        && let Some((n, i)) = custom_ease::insert(&c, x)
                    {
                        self.set_curve(n);
                        self.selected = Some(i);
                    }
                } else {
                    self.selected = None;
                }
            }
        } else if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.selected = (0..c.len())
                .step_by(3)
                .find(|&i| to_px(c[i]).distance(p) <= NEAR);
        }
        if resp.dragged()
            && let (Some(d), Some(p)) = (self.drag, resp.interact_pointer_pos())
        {
            let to = from_px(p);
            let n = match d {
                Drag::Anchor(i) => custom_ease::move_anchor(&c, i, to),
                Drag::Handle(h) => {
                    custom_ease::move_handle(&c, h, to, (f64::from(PLOT_W), f64::from(PLOT_H)))
                }
            };
            if n != c {
                self.set_curve(n);
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        if let Some(a) = self.selected
            // (Not the forward Delete key, as in legacy 5.5.)
            && ui.input(|i| i.key_pressed(egui::Key::Backspace))
        {
            let n = custom_ease::remove(&c, a);
            if n.len() != c.len() {
                self.set_curve(n);
                self.selected = None;
            }
        }
        let pasted = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        let now = self.curve().clone();
        if let Some(n) = ui.input(|i| keys(&now, self.selected, &i.events)) {
            if pasted {
                self.selected = None;
            }
            self.set_curve(n);
        }
        // The curve.
        let c = self.curve().clone();
        let pts: Vec<Pos2> = (0..=240)
            .map(|k| {
                let x = f64::from(k) / 240.0;
                to_px((x, custom_ease::value_at(&c, x)))
            })
            .collect();
        let line = Stroke::new(1.0, crate::theme::gray(0));
        painter.add(egui::Shape::line(pts, line));
        if let Some(a) = self.selected.filter(|&a| a < c.len()) {
            for h in [a.wrapping_sub(1), a + 1] {
                if h < c.len() {
                    let q = to_px(c[h]);
                    painter.line_segment([to_px(c[a]), q], line);
                    painter.circle(
                        q,
                        3.0,
                        crate::theme::gray(0xff),
                        Stroke::new(1.0, crate::theme::gray(0x60)),
                    );
                }
            }
        }
        for i in (0..c.len()).step_by(3) {
            painter.rect_filled(
                Rect::from_center_size(to_px(c[i]), vec2(6.0, 6.0)),
                0.0,
                crate::theme::gray(0),
            );
        }
    }
}

/// A number to three significant digits, trailing zeros dropped (10.5, 5.75, 72.3, 25).
fn sig3(v: f64) -> String {
    if v.abs() < 1e-9 {
        return "0".into();
    }
    let digits = (2 - v.abs().log10().floor() as i32).max(0) as usize;
    let s = format!("{v:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OK without an edit and after one, as legacy 5.5 did on a tween eased −50: first only "all"
    /// (the ease as a cubic) and the checkbox are written, custom ease still off; an added point
    /// turns it on and saves the curve.
    #[test]
    fn ok_writes_as_legacy() {
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        s.run_jsfl(
            r#"var d = fl.getDocumentDOM();
            d.addNewRectangle({left: 100, top: 100, right: 200, bottom: 160}, 0);
            d.selectAll(); d.convertToSymbol("movie clip", "Box", "center");
            var tl = d.getTimeline();
            tl.insertFrames(19, true, 0); tl.insertKeyframe(19);
            tl.currentFrame = 19; d.selectAll(); d.moveSelectionBy({x: 200, y: 100});
            tl.createMotionTween(0, 19);
            tl.setFrameProperty("tweenEasing", -50, 0, 1);"#,
        )
        .unwrap();
        let commit = |s: &mut Session, a: EaseAnswer| {
            let EaseAnswer::Ok {
                curves,
                single,
                edited,
            } = a
            else {
                panic!()
            };
            let fp = s.timeline_ref_keyframe(0, 0).unwrap();
            let c = custom_ease::commit_dialog(&s.doc, &fp, &curves, single, edited).unwrap();
            s.edit("Custom Ease", c).unwrap();
            s.doc
                .timeline(&fp.timeline)
                .unwrap()
                .layers
                .as_ref()
                .unwrap()
                .iter()
                .next()
                .unwrap()
                .frames
                .as_ref()
                .unwrap()
                .iter()
                .next()
                .unwrap()
                .clone()
        };
        let d = EaseDialog::new(&s, 0, 0).unwrap();
        let f = commit(&mut s, d.answer());
        assert_eq!(f.has_custom_ease, None);
        assert_eq!(
            custom_ease::get(&f, "all"),
            [
                (0.0, 0.0),
                (1.0 / 3.0, 1.0 / 6.0),
                (2.0 / 3.0, 0.5),
                (1.0, 1.0)
            ]
        );
        assert!(f.tweens.is_none());
        let mut d = EaseDialog::new(&s, 0, 0).unwrap();
        let c = d.curve().clone();
        let (n, i) = custom_ease::insert(&c, 0.5).unwrap();
        d.set_curve(n);
        d.selected = Some(i);
        assert_eq!(d.readout(), "Frame:  10.5,   37.5%");
        let f = commit(&mut s, d.answer());
        assert_eq!(f.has_custom_ease, Some(true));
        assert_eq!(custom_ease::get(&f, "all").len(), 7);
        assert!(f.tweens.is_some());
        // Unticked, Position shown: a straight line written for it.
        let mut d = EaseDialog::new(&s, 0, 0).unwrap();
        d.single = false;
        let _ = d.curve();
        let f = commit(&mut s, d.answer());
        assert_eq!(f.use_single_ease_curve, Some(false));
        assert_eq!(
            custom_ease::get(&f, "position"),
            [(0.0, 0.0), (0.3333, 0.3333), (0.6667, 0.6667), (1.0, 1.0)]
        );
    }

    /// The point at (0.5009, 0.5009) moved five pixels right, ten with Shift and one up, its
    /// handles with it; the copy pastes over another curve exactly.
    #[test]
    fn keys_as_legacy() {
        let key = |key, shift| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ..Default::default()
            },
        };
        let start = vec![
            (0.0, 0.0),
            (0.1669, 0.1669),
            (0.3339, 0.3339),
            (0.5009, 0.5009),
            (0.6673, 0.6673),
            (0.8336, 0.8336),
            (1.0, 1.0),
        ];
        let mut ev = vec![key(egui::Key::ArrowRight, false); 5];
        ev.push(key(egui::Key::ArrowRight, true));
        ev.push(key(egui::Key::ArrowUp, false));
        let got = keys(&start, Some(3), &ev).unwrap();
        assert_eq!(
            custom_ease::rounded(&got),
            [
                (0.0, 0.0),
                (0.1669, 0.1669),
                (0.3644, 0.3373),
                (0.5314, 0.5043),
                (0.6978, 0.6707),
                (0.8336, 0.8336),
                (1.0, 1.0)
            ]
        );
        // Nothing selected: the arrows do nothing.
        assert_eq!(keys(&start, None, &ev), None);
        // Copy, then paste over a straight line.
        assert_eq!(keys(&got, None, &[egui::Event::Copy]), None);
        let pasted = keys(
            &custom_ease::LINEAR,
            None,
            &[egui::Event::Paste(String::new())],
        );
        assert_eq!(pasted, Some(got));
    }

    #[test]
    fn readout_numbers_as_legacy() {
        // probe: "10.5, 50%", "5.75, 25%", "16.1, 25%", "10.5, 72.3%", "1, 0%".
        assert_eq!(sig3(10.5), "10.5");
        assert_eq!(sig3(1.0 + 0.25 * 19.0), "5.75");
        assert_eq!(sig3(1.0 + 0.7944 * 19.0), "16.1");
        assert_eq!(sig3(72.26), "72.3");
        assert_eq!(sig3(25.0), "25");
        assert_eq!(sig3(0.0), "0");
        assert_eq!(sig3(1.0), "1");
    }
}
