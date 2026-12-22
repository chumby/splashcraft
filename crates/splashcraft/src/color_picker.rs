//! The Color panel's colour picker, as legacy 5.5's: a colour field and a slider, six radio rows (H
//! °, S %, B %, R, G, B) whose pick is the slider's channel, the hex field under the colour field,
//! and Alpha. The radio pick is kept.

use egui::{Color32, Id, Rect, Sense, TextureHandle, TextureOptions, Vec2, pos2, vec2};

/// The radio rows: the channel the slider sets (the field shows the other two).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Hue,
    Saturation,
    Brightness,
    Red,
    Green,
    Blue,
}

const CHANNELS: [Channel; 6] = [
    Channel::Hue,
    Channel::Saturation,
    Channel::Brightness,
    Channel::Red,
    Channel::Green,
    Channel::Blue,
];

/// Hue (degrees, 0–360), saturation and brightness (0–1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsb {
    pub h: f64,
    pub s: f64,
    pub b: f64,
}

pub fn hsb_of(c: [u8; 3]) -> Hsb {
    let [r, g, b] = c.map(|v| f64::from(v) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    Hsb {
        h,
        s: if max == 0.0 { 0.0 } else { d / max },
        b: max,
    }
}

pub fn rgb_of(c: Hsb) -> [u8; 3] {
    let h = c.h.rem_euclid(360.0) / 60.0;
    let v = c.b.clamp(0.0, 1.0);
    let s = c.s.clamp(0.0, 1.0);
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i as u32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r, g, b].map(|x| (x * 255.0).round() as u8)
}

fn rgb(hex: &str) -> [u8; 3] {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// The colour being edited, in both models: HSB is kept across colours where it is lost (no hue in
/// a grey, no saturation in black), as legacy 5.5's fields keep theirs.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Value {
    rgb: [u8; 3],
    hsb: Hsb,
}

impl Value {
    /// `c` as the value, keeping `old`'s hue (and saturation) where `c` has none.
    fn of(c: [u8; 3], old: Option<Value>) -> Value {
        let mut hsb = hsb_of(c);
        if let Some(o) = old {
            if o.rgb == c {
                return o;
            }
            if hsb.s == 0.0 || hsb.b == 0.0 {
                hsb.h = o.hsb.h;
            }
            if hsb.b == 0.0 {
                hsb.s = o.hsb.s;
            }
        }
        Value { rgb: c, hsb }
    }

    fn from_hsb(hsb: Hsb) -> Value {
        Value {
            rgb: rgb_of(hsb),
            hsb,
        }
    }

    fn with_rgb(self, c: [u8; 3]) -> Value {
        Value::of(c, Some(self))
    }

    /// The slider's channel, 0–1 (top = 1).
    fn channel(self, ch: Channel) -> f64 {
        let k = |i: usize| f64::from(self.rgb[i]) / 255.0;
        match ch {
            Channel::Hue => self.hsb.h / 360.0,
            Channel::Saturation => self.hsb.s,
            Channel::Brightness => self.hsb.b,
            Channel::Red => k(0),
            Channel::Green => k(1),
            Channel::Blue => k(2),
        }
    }

    /// The value with the slider's channel at `v` (0–1).
    fn with_channel(self, ch: Channel, v: f64) -> Value {
        let v = v.clamp(0.0, 1.0);
        let byte = (v * 255.0).round() as u8;
        let mut c = self.rgb;
        match ch {
            Channel::Hue => Value::from_hsb(Hsb {
                h: v * 360.0,
                ..self.hsb
            }),
            Channel::Saturation => Value::from_hsb(Hsb { s: v, ..self.hsb }),
            Channel::Brightness => Value::from_hsb(Hsb { b: v, ..self.hsb }),
            Channel::Red => {
                c[0] = byte;
                self.with_rgb(c)
            }
            Channel::Green => {
                c[1] = byte;
                self.with_rgb(c)
            }
            Channel::Blue => {
                c[2] = byte;
                self.with_rgb(c)
            }
        }
    }

    /// The field's two channels, x and y (0–1, y up), for slider channel `ch`.
    fn field(self, ch: Channel) -> (f64, f64) {
        let k = |i: usize| f64::from(self.rgb[i]) / 255.0;
        match ch {
            Channel::Hue => (self.hsb.s, self.hsb.b),
            Channel::Saturation => (self.hsb.h / 360.0, self.hsb.b),
            Channel::Brightness => (self.hsb.h / 360.0, self.hsb.s),
            Channel::Red => (k(2), k(1)),
            Channel::Green => (k(2), k(0)),
            Channel::Blue => (k(0), k(1)),
        }
    }

    /// The value with the field's channels at `x`, `y` (0–1, y up).
    fn with_field(self, ch: Channel, x: f64, y: f64) -> Value {
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        let byte = |v: f64| (v * 255.0).round() as u8;
        let mut c = self.rgb;
        match ch {
            Channel::Hue => Value::from_hsb(Hsb {
                s: x,
                b: y,
                ..self.hsb
            }),
            Channel::Saturation => Value::from_hsb(Hsb {
                h: x * 360.0,
                b: y,
                ..self.hsb
            }),
            Channel::Brightness => Value::from_hsb(Hsb {
                h: x * 360.0,
                s: y,
                ..self.hsb
            }),
            Channel::Red => {
                (c[2], c[1]) = (byte(x), byte(y));
                self.with_rgb(c)
            }
            Channel::Green => {
                (c[2], c[0]) = (byte(x), byte(y));
                self.with_rgb(c)
            }
            Channel::Blue => {
                (c[0], c[1]) = (byte(x), byte(y));
                self.with_rgb(c)
            }
        }
    }

    /// The slider's colour at `v` (0–1): the hue slider shows pure hues.
    fn slider_color(self, ch: Channel, v: f64) -> [u8; 3] {
        match ch {
            Channel::Hue => rgb_of(Hsb {
                h: v * 360.0,
                s: 1.0,
                b: 1.0,
            }),
            _ => self.with_channel(ch, v).rgb,
        }
    }
}

const FIELD: f32 = 112.0;
const SLIDER: f32 = 12.0;
const SIZE: usize = 64;

#[derive(Clone, Default)]
struct State {
    value: Option<Value>,
    hex: Option<String>,
    field: Option<(u64, TextureHandle)>,
    slider: Option<(u64, TextureHandle)>,
}

fn key(ch: Channel, parts: &[f64]) -> u64 {
    parts.iter().fold(ch as u64, |k, &p| {
        k.wrapping_mul(1_000_003)
            .wrapping_add((p * 4096.0).round() as u64)
    })
}

fn texture(
    ctx: &egui::Context,
    name: &str,
    w: usize,
    h: usize,
    f: impl Fn(f64, f64) -> [u8; 3],
) -> TextureHandle {
    let mut px = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let x = i as f64 / (w.max(2) - 1) as f64;
            let y = 1.0 - j as f64 / (h.max(2) - 1) as f64;
            let [r, g, b] = f(x, y);
            px.push(Color32::from_rgb(r, g, b));
        }
    }
    ctx.load_texture(
        name,
        egui::ColorImage::new([w, h], px),
        TextureOptions::LINEAR,
    )
}

/// The picker for `color` (`#RRGGBB`) and `alpha` (0–1). Returns whether either changed.
pub fn picker(ui: &mut egui::Ui, id: Id, color: &mut String, alpha: &mut f64) -> bool {
    let ctx = ui.ctx().clone();
    let ch_id = Id::new("color picker channel");
    let mut ch_i: usize = ctx
        .data_mut(|d| *d.get_persisted_mut_or(ch_id, 3usize))
        .min(5);
    let mut st: State = ctx.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let mut v = Value::of(rgb(color), st.value);
    let before = (v.rgb, *alpha);
    ui.horizontal_top(|ui| {
        let ch = CHANNELS[ch_i];
        ui.vertical(|ui| {
            // The field.
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(FIELD), Sense::click_and_drag());
            let fixed = v.channel(ch);
            let k = key(ch, &[fixed]);
            if st.field.as_ref().is_none_or(|(old, _)| *old != k) {
                let t = texture(&ctx, "color field", SIZE, SIZE, |x, y| {
                    v.with_channel(ch, fixed).with_field(ch, x, y).rgb
                });
                st.field = Some((k, t));
            }
            if let Some((_, t)) = &st.field {
                ui.painter().image(
                    t.id(),
                    r,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            ui.painter().rect_stroke(
                r,
                0.0,
                egui::Stroke::new(1.0, Color32::from_gray(110)),
                egui::StrokeKind::Outside,
            );
            if (resp.dragged() || resp.clicked())
                && let Some(p) = resp.interact_pointer_pos()
            {
                let x = f64::from((p.x - r.left()) / r.width());
                let y = f64::from(1.0 - (p.y - r.top()) / r.height());
                v = v.with_field(ch, x, y);
            }
            let (fx, fy) = v.field(ch);
            let c = pos2(
                r.left() + fx as f32 * r.width(),
                r.top() + (1.0 - fy as f32) * r.height(),
            );
            let ring = if v.hsb.b > 0.6 && v.hsb.s < 0.4 {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            ui.painter()
                .with_clip_rect(r)
                .circle_stroke(c, 4.5, egui::Stroke::new(1.2, ring));
            // # hex.
            ui.horizontal(|ui| {
                ui.add_space(FIELD - 76.0);
                ui.label("#");
                let mut text = st
                    .hex
                    .clone()
                    .unwrap_or_else(|| hex(v.rgb).trim_start_matches('#').to_owned());
                let r = ui
                    .add(
                        egui::TextEdit::singleline(&mut text)
                            .desired_width(54.0)
                            .char_limit(6),
                    )
                    .on_hover_text("Hex");
                if r.has_focus() {
                    st.hex = Some(text);
                } else if r.lost_focus() || st.hex.is_some() {
                    let t = text.trim().trim_start_matches('#');
                    if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) {
                        v = v.with_rgb(rgb(t));
                    }
                    st.hex = None;
                }
            });
        });
        // The slider, with its arrows.
        let (outer, resp) =
            ui.allocate_exact_size(vec2(SLIDER + 12.0, FIELD), Sense::click_and_drag());
        let r = Rect::from_center_size(outer.center(), vec2(SLIDER, FIELD));
        let others = match ch {
            Channel::Hue => vec![],
            Channel::Saturation | Channel::Brightness => vec![v.hsb.h, v.hsb.s, v.hsb.b],
            _ => v.rgb.iter().map(|&b| f64::from(b)).collect(),
        };
        let k = key(ch, &others);
        if st.slider.as_ref().is_none_or(|(old, _)| *old != k) {
            let t = texture(&ctx, "color slider", 1, SIZE * 2, |_, y| {
                v.slider_color(ch, y)
            });
            st.slider = Some((k, t));
        }
        if let Some((_, t)) = &st.slider {
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        ui.painter().rect_stroke(
            r,
            0.0,
            egui::Stroke::new(1.0, Color32::from_gray(110)),
            egui::StrokeKind::Outside,
        );
        if (resp.dragged() || resp.clicked())
            && let Some(p) = resp.interact_pointer_pos()
        {
            v = v.with_channel(ch, f64::from(1.0 - (p.y - r.top()) / r.height()));
        }
        let y = r.top() + (1.0 - v.channel(ch) as f32) * r.height();
        let ink = Color32::from_gray(120);
        for (x, d) in [(r.left() - 1.0, -1.0f32), (r.right() + 1.0, 1.0)] {
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    pos2(x, y),
                    pos2(x + 5.0 * d, y - 4.0),
                    pos2(x + 5.0 * d, y + 4.0),
                ],
                ink,
                egui::Stroke::NONE,
            ));
        }
        // The radio rows and Alpha.
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, c) in CHANNELS.iter().enumerate() {
                if i == 3 {
                    ui.add_space(8.0);
                }
                ui.horizontal(|ui| {
                    let label = match c {
                        Channel::Hue => "H:",
                        Channel::Saturation => "S:",
                        Channel::Brightness | Channel::Blue => "B:",
                        Channel::Red => "R:",
                        Channel::Green => "G:",
                    };
                    if ui.radio(ch_i == i, label).clicked() {
                        ch_i = i;
                    }
                    match c {
                        Channel::Hue | Channel::Saturation | Channel::Brightness => {
                            let (max, suffix) = if *c == Channel::Hue {
                                (360.0, "°")
                            } else {
                                (100.0, "%")
                            };
                            let mut n = (v.channel(*c) * max).round();
                            if ui
                                .add(egui::DragValue::new(&mut n).range(0.0..=max).suffix(suffix))
                                .changed()
                            {
                                v = v.with_channel(*c, n / max);
                            }
                        }
                        _ => {
                            let i = *c as usize - 3;
                            let mut n = v.rgb[i];
                            if ui.add(egui::DragValue::new(&mut n)).changed() {
                                let mut rgb = v.rgb;
                                rgb[i] = n;
                                v = v.with_rgb(rgb);
                            }
                        }
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("A:");
                let mut pct = (*alpha * 100.0).round();
                if ui
                    .add(
                        egui::DragValue::new(&mut pct)
                            .range(0.0..=100.0)
                            .suffix("%"),
                    )
                    .on_hover_text("Alpha")
                    .changed()
                {
                    *alpha = pct / 100.0;
                }
            });
        });
    });
    st.value = Some(v);
    ctx.data_mut(|d| {
        d.insert_temp(id, st);
        d.insert_persisted(ch_id, ch_i);
    });
    if v.rgb != before.0 {
        *color = hex(v.rgb);
    }
    (v.rgb, *alpha) != before
}

/// A colour shown as the panel shows it: over a light grid where it isn't opaque.
pub fn swatch(ui: &mut egui::Ui, r: Rect, color: &str, alpha: f64) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, Color32::WHITE);
    if alpha < 1.0 {
        let grid = egui::Stroke::new(1.0, Color32::from_gray(205));
        let mut x = r.left() + 6.0;
        while x < r.right() {
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], grid);
            x += 6.0;
        }
        let mut y = r.top() + 6.0;
        while y < r.bottom() {
            p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], grid);
            y += 6.0;
        }
    }
    let [cr, cg, cb] = rgb(color);
    p.rect_filled(
        r,
        0.0,
        Color32::from_rgba_unmultiplied(cr, cg, cb, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8),
    );
    p.rect_stroke(
        r,
        0.0,
        egui::Stroke::new(1.0, Color32::from_gray(110)),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsb_round_trips() {
        for c in [
            [255, 0, 0],
            [0, 255, 0],
            [12, 200, 99],
            [128, 128, 128],
            [0, 0, 0],
            [129, 0, 0],
        ] {
            assert_eq!(rgb_of(hsb_of(c)), c, "{c:?}");
        }
        let g = hsb_of([0, 255, 0]);
        assert_eq!((g.h, g.s, g.b), (120.0, 1.0, 1.0));
    }

    /// The field's axes for each radio, as legacy 5.5's.
    #[test]
    fn field_axes_as_legacy() {
        let v = Value::of([255, 0, 0], None);
        // R: x = blue, y = green; top-left is yellow, bottom-right magenta.
        assert_eq!(v.with_field(Channel::Red, 0.0, 1.0).rgb, [255, 255, 0]);
        assert_eq!(v.with_field(Channel::Red, 1.0, 0.0).rgb, [255, 0, 255]);
        // G: x = blue, y = red; B: x = red, y = green.
        let g = Value::of([0, 0, 0], None);
        assert_eq!(g.with_field(Channel::Green, 1.0, 1.0).rgb, [255, 0, 255]);
        assert_eq!(g.with_field(Channel::Blue, 1.0, 1.0).rgb, [255, 255, 0]);
        // H: x = saturation, y = brightness; top-left white.
        assert_eq!(v.with_field(Channel::Hue, 0.0, 1.0).rgb, [255, 255, 255]);
        // S and B: x = hue.
        assert_eq!(
            v.with_field(Channel::Saturation, 1.0 / 3.0, 1.0).rgb,
            [0, 255, 0]
        );
        assert_eq!(
            v.with_field(Channel::Brightness, 2.0 / 3.0, 1.0).rgb,
            [0, 0, 255]
        );
    }

    /// Black keeps the hue it was given: brightness back up brings it back.
    #[test]
    fn hue_kept_through_black() {
        let red = Value::of([255, 0, 0], None);
        let black = red.with_channel(Channel::Brightness, 0.0);
        assert_eq!(black.rgb, [0, 0, 0]);
        let back = Value::of(black.rgb, Some(black)).with_channel(Channel::Brightness, 1.0);
        assert_eq!(back.rgb, [255, 0, 0]);
    }
}
