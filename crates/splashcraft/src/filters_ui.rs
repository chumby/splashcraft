//! The Properties panel's Display (Visible, Blending, Render), a button's Tracking, and Filters
//! sections for movie clips, buttons and text, as legacy 5.5 lays them out: the filters listed with
//! their properties (a filter's name row toggles it on and off), and below them Add Filter (a menu
//! of the filter kinds, then Remove All, Enable All, Disable All), Reset Filter, Enable or Disable
//! Filter and Delete Filter for the selected one. Each change is one History step: a value being
//! dragged or typed is committed when the pointer lets go or the field loses focus.

use egui::Color32;
use ide_command::filters::{self as F, Op, Value};
use ide_model::PageElement;
use ide_model::style::Filter;

use crate::session::Session;

/// Legacy 5.5's names for the blend modes, in its menu's order.
const BLEND_LABELS: [(&str, &str); 14] = [
    ("normal", "Normal"),
    ("layer", "Layer"),
    ("darken", "Darken"),
    ("multiply", "Multiply"),
    ("lighten", "Lighten"),
    ("screen", "Screen"),
    ("overlay", "Overlay"),
    ("hardlight", "Hard Light"),
    ("add", "Add"),
    ("subtract", "Subtract"),
    ("difference", "Difference"),
    ("invert", "Invert"),
    ("alpha", "Alpha"),
    ("erase", "Erase"),
];

/// The Add Filter menu's names, in its order.
const FILTER_LABELS: [(&str, &str); 7] = [
    ("DropShadowFilter", "Drop Shadow"),
    ("BlurFilter", "Blur"),
    ("GlowFilter", "Glow"),
    ("BevelFilter", "Bevel"),
    ("GradientGlowFilter", "Gradient Glow"),
    ("GradientBevelFilter", "Gradient Bevel"),
    ("AdjustColorFilter", "Adjust Color"),
];

/// The Display and Filters sections for the selected element, when it takes them.
pub fn show(ui: &mut egui::Ui, s: &mut Session, el: &PageElement) {
    if !F::takes_filters(el) {
        return;
    }
    if let PageElement::SymbolInstance(i) = el {
        if crate::properties::section(ui, "DISPLAY") {
            crate::properties::instance_visible(ui, s, i);
            let cur = i.blend_mode.clone().unwrap_or_else(|| "normal".into());
            let label = BLEND_LABELS
                .iter()
                .find(|(m, _)| *m == cur)
                .map_or(cur.as_str(), |(_, l)| l);
            let mut pick = None;
            let blend_on = crate::properties::feature_enabled(
                s,
                ide_command::publish_settings::Feature::Blending,
            );
            ui.horizontal(|ui| {
                ui.add_sized(
                    [90.0, 16.0],
                    egui::Label::new(egui::RichText::new("Blending").weak()),
                );
                ui.add_enabled_ui(blend_on, |ui| {
                    egui::ComboBox::from_id_salt("blend mode")
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for (k, (m, l)) in BLEND_LABELS.iter().enumerate() {
                                // Legacy 5.5 separates its menu into groups.
                                if matches!(k, 2 | 5 | 8 | 10 | 12) {
                                    ui.separator();
                                }
                                if ui.selectable_label(cur == *m, *l).clicked() {
                                    pick = Some(*m);
                                }
                            }
                        })
                        .response
                        .on_hover_text("Blend mode")
                });
            });
            if let Some(m) = pick.filter(|m| *m != cur)
                && let Err(e) = s.set_blend_mode(m)
            {
                eprintln!("blend mode: {e}");
            }
            crate::properties::instance_render(ui, s, i);
        }
        crate::properties::instance_tracking(ui, s, i);
        // A component's instance has no Filters.
        if i.is_component() {
            return;
        }
    }
    // A player without filters: no FILTERS section.
    if !crate::properties::supports(s, ide_command::publish_settings::Feature::Filters) {
        return;
    }
    if !crate::properties::section(ui, "FILTERS") {
        return;
    }
    let fs = F::get(el);
    let sel_id = egui::Id::new("filters-selected");
    let mut sel: Option<usize> = ui
        .ctx()
        .data(|d| d.get_temp(sel_id))
        .filter(|&i: &usize| i < fs.len());
    let mut op: Option<Op> = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if fs.is_empty() {
            ui.weak("No filters.");
        }
        for (i, f) in fs.iter().enumerate() {
            let name = FILTER_LABELS
                .iter()
                .find(|(k, _)| *k == f.kind)
                .map_or(f.kind.as_str(), |(_, l)| l);
            let on = f.is_enabled != Some(false);
            ui.horizontal(|ui| {
                let mut e = on;
                if ui
                    .checkbox(&mut e, "")
                    .on_hover_text(if on {
                        "Disable filter"
                    } else {
                        "Enable filter"
                    })
                    .changed()
                {
                    op = Some(Op::Enable(i, e));
                }
                let mut text = egui::RichText::new(name).strong();
                if !on {
                    text = text.weak();
                }
                if ui.selectable_label(sel == Some(i), text).clicked() {
                    sel = Some(i);
                }
            });
            ui.indent(("filter", i), |ui| {
                if let Some(o) = properties(ui, i, f) {
                    op = Some(o);
                }
                if matches!(
                    f.kind.as_str(),
                    "GradientGlowFilter" | "GradientBevelFilter"
                ) && let Some(nf) = gradient_editor(ui, i, f)
                {
                    let v = Value::Gradient(F::gradient_entries(&nf));
                    op = Some(Op::Property(i, "gradient".into(), v));
                }
            });
        }
    });
    ui.horizontal(|ui| {
        use crate::icons::{Icon, small_button};
        let add = small_button(ui, Icon::NewLayer, false, true).on_hover_text("Add filter");
        // Legacy 5.5's add menu: the All items first, enabled even with no filters, then the
        // filters; Presets is the button beside it.
        egui::Popup::menu(&add).show(|ui| {
            for (l, o) in [
                ("Remove All", Op::RemoveAll),
                ("Enable All", Op::EnableAll(true)),
                ("Disable All", Op::EnableAll(false)),
            ] {
                if ui.button(l).clicked() {
                    if !fs.is_empty() {
                        op = Some(o);
                    }
                    ui.close();
                }
            }
            ui.separator();
            for (k, l) in FILTER_LABELS {
                if ui.button(l).clicked() {
                    op = Some(Op::Add(k.to_owned()));
                    sel = Some(fs.len());
                    ui.close();
                }
            }
        });
        let one = sel.and_then(|i| fs.get(i).map(|f| (i, f)));
        // Presets (legacy 5.5's Filters ▸ Presets): saved in the settings folder's Filters as
        // legacy 5.5 saves them; applying one replaces the filters.
        let presets = preset_list();
        let naming_id = egui::Id::new("filter-preset-naming");
        let presets_button =
            small_button(ui, Icon::FilterPresets, false, true).on_hover_text("Filter presets");
        egui::Popup::menu(&presets_button).show(|ui| {
            if ui
                .add_enabled(!fs.is_empty(), egui::Button::new("Save as…"))
                .clicked()
            {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(naming_id, (String::new(), String::new())));
                ui.close();
            }
            ui.add_enabled_ui(!presets.is_empty(), |ui| {
                ui.menu_button("Rename…", |ui| {
                    for (n, _) in &presets {
                        if ui.button(n).clicked() {
                            ui.ctx()
                                .data_mut(|d| d.insert_temp(naming_id, (n.clone(), n.clone())));
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Delete…", |ui| {
                    for (n, p) in &presets {
                        if ui.button(n).clicked() {
                            let _ = std::fs::remove_file(p);
                            ui.close();
                        }
                    }
                });
            });
            if !presets.is_empty() {
                ui.separator();
            }
            for (n, p) in &presets {
                if ui.button(n).clicked() {
                    if let Ok(t) = std::fs::read_to_string(p)
                        && let Ok(list) = F::preset_filters(&t)
                    {
                        op = Some(Op::Set(list));
                    }
                    ui.close();
                }
            }
        });
        // The clipboard (as legacy 5.5's panel menu): copy the selected filter or all of them,
        // paste after the filters there are.
        let clip_id = egui::Id::new("filters-clipboard");
        let clip: Option<Vec<Filter>> = ui.ctx().data(|d| d.get_temp(clip_id));
        let clip_button =
            small_button(ui, Icon::Clipboard, false, true).on_hover_text("Copy and paste filters");
        egui::Popup::menu(&clip_button).show(|ui| {
            if ui
                .add_enabled(one.is_some(), egui::Button::new("Copy Selected"))
                .clicked()
                && let Some((_, f)) = one
            {
                let v = vec![f.clone()];
                ui.ctx().data_mut(|d| d.insert_temp(clip_id, v));
                ui.close();
            }
            if ui
                .add_enabled(!fs.is_empty(), egui::Button::new("Copy All"))
                .clicked()
            {
                let v = fs.clone();
                ui.ctx().data_mut(|d| d.insert_temp(clip_id, v));
                ui.close();
            }
            if ui
                .add_enabled(clip.is_some(), egui::Button::new("Paste"))
                .clicked()
                && let Some(c) = &clip
            {
                op = Some(Op::Append(c.clone()));
                ui.close();
            }
        });
        if small_button(ui, Icon::ResetScale, false, one.is_some())
            .on_hover_text("Reset Filter")
            .clicked()
            && let Some((i, _)) = one
        {
            op = Some(Op::Reset(i));
        }
        if small_button(ui, Icon::Eye, false, one.is_some())
            .on_hover_text("Enable or Disable Filter")
            .clicked()
            && let Some((i, f)) = one
        {
            op = Some(Op::Enable(i, f.is_enabled == Some(false)));
        }
        if small_button(ui, Icon::Trash, false, one.is_some())
            .on_hover_text("Delete Filter")
            .clicked()
            && let Some((i, _)) = one
        {
            op = Some(Op::Remove(i));
            sel = None;
        }
    });
    // A preset being named (Save as: old name empty) or renamed.
    let naming_id = egui::Id::new("filter-preset-naming");
    if let Some((old, mut name)) = ui.ctx().data(|d| d.get_temp::<(String, String)>(naming_id)) {
        let mut done = None;
        // Another preset's name: said, and Enter alone doesn't replace it.
        let typed = name.trim().to_lowercase();
        let other = typed != old.to_lowercase()
            && preset_list().iter().any(|(n, _)| n.to_lowercase() == typed);
        if other {
            ui.label("A preset with this name already exists.");
        }
        ui.horizontal(|ui| {
            ui.label(if old.is_empty() {
                "Preset name"
            } else {
                "Rename to"
            });
            let r = ui.text_edit_singleline(&mut name);
            if ui.button(if other { "Replace" } else { "OK" }).clicked()
                || (!other && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                done = Some(true);
            }
            if ui.button("Cancel").clicked() {
                done = Some(false);
            }
        });
        match done {
            Some(true) => {
                ui.ctx()
                    .data_mut(|d| d.remove::<(String, String)>(naming_id));
                if let Err(e) = save_preset(&old, name.trim(), &fs) {
                    eprintln!("filter preset: {e}");
                }
            }
            Some(false) => ui
                .ctx()
                .data_mut(|d| d.remove::<(String, String)>(naming_id)),
            None => {
                ui.ctx().data_mut(|d| d.insert_temp(naming_id, (old, name)));
            }
        }
    }
    ui.ctx().data_mut(|d| match sel {
        Some(i) => {
            d.insert_temp(sel_id, i);
        }
        None => d.remove::<usize>(sel_id),
    });
    if let Some(o) = op
        && let Err(e) = s.filters_op(o)
    {
        eprintln!("filters: {e}");
    }
}

/// A value being edited, committed when the pointer is up and the field has lost focus.
pub(crate) fn pending<T: Clone + Send + Sync + 'static>(
    ui: &mut egui::Ui,
    id: egui::Id,
    shown: T,
    edit: impl FnOnce(&mut egui::Ui, &mut T) -> egui::Response,
) -> Option<T> {
    let mut v: T = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(shown);
    let r = edit(ui, &mut v);
    let busy = r.has_focus() || r.dragged() || ui.input(|i| i.pointer.any_down());
    if r.changed() || ui.ctx().data(|d| d.get_temp::<T>(id).is_some()) {
        if busy {
            ui.ctx().data_mut(|d| d.insert_temp(id, v));
            None
        } else {
            ui.ctx().data_mut(|d| d.remove::<T>(id));
            Some(v)
        }
    } else {
        None
    }
}

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [80.0, 16.0],
            egui::Label::new(egui::RichText::new(label).weak()),
        );
        add(ui);
    });
}

fn num_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    v: f64,
    (lo, hi): (f64, f64),
    unit: &str,
) -> Option<f64> {
    let mut out = None;
    row(ui, label, |ui| {
        out = pending(ui, id, v, |ui, x| {
            ui.add(
                egui::DragValue::new(x)
                    .range(lo..=hi)
                    .speed(0.5)
                    .max_decimals(2)
                    .suffix(unit),
            )
        })
        .filter(|n| *n != v);
    });
    out
}

/// A colour chip; returns `#RRGGBBAA` when changed.
fn color_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    c: Option<&str>,
    a: Option<f64>,
) -> Option<String> {
    let mut out = None;
    row(ui, label, |ui| {
        // Legacy 5.5's swatch and pop-up, with Alpha.
        let _ = id;
        let rgb = ide_render::shape::color(c, None);
        let mut hex = crate::swatch_popup::hex([rgb.r, rgb.g, rgb.b]);
        let mut alpha = a.unwrap_or(1.0);
        if crate::swatch_popup::hex_button(ui, &mut hex, &mut alpha, None).changed() {
            let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            out = Some(format!("{hex}{a:02X}"));
        }
    });
    out
}

fn choice(
    ui: &mut egui::Ui,
    id: (usize, &str),
    label: &str,
    cur: &str,
    items: &[(&str, &str)],
) -> Option<String> {
    let mut pick = None;
    row(ui, label, |ui| {
        let shown = items
            .iter()
            .find(|(v, _)| *v == cur)
            .map_or(cur, |(_, l)| l);
        egui::ComboBox::from_id_salt(id)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (v, l) in items {
                    if ui.selectable_label(cur == *v, *l).clicked() && cur != *v {
                        pick = Some((*v).to_owned());
                    }
                }
            });
    });
    pick
}

/// A filter's properties as legacy 5.5's Filters section lists them; returns a change.
fn properties(ui: &mut egui::Ui, i: usize, f: &Filter) -> Option<Op> {
    let mut out: Option<(&str, Value)> = None;
    let id = |p: &str| egui::Id::new(("filter prop", i, p.to_owned()));
    let k = f.kind.as_str();
    let num = |ui: &mut egui::Ui,
               out: &mut Option<(&'static str, Value)>,
               label: &str,
               p: &'static str,
               v: f64,
               r: (f64, f64),
               unit: &str| {
        if let Some(n) = num_row(ui, id(p), label, v, r, unit) {
            *out = Some((p, Value::Num(n)));
        }
    };
    if k == "AdjustColorFilter" {
        let lim = (-100.0, 100.0);
        num(
            ui,
            &mut out,
            "Brightness",
            "brightness",
            f.brightness.unwrap_or(0.0),
            lim,
            "",
        );
        num(
            ui,
            &mut out,
            "Contrast",
            "contrast",
            f.contrast.unwrap_or(0.0),
            lim,
            "",
        );
        num(
            ui,
            &mut out,
            "Saturation",
            "saturation",
            f.saturation.unwrap_or(0.0),
            lim,
            "",
        );
        num(
            ui,
            &mut out,
            "Hue",
            "hue",
            f.hue.unwrap_or(0.0),
            (-180.0, 180.0),
            "",
        );
        return out.map(|(p, v)| Op::Property(i, p.to_owned(), v));
    }
    let blur = (0.0, 255.0);
    num(
        ui,
        &mut out,
        "Blur X",
        "blurX",
        f.blur_x.unwrap_or(5.0),
        blur,
        " px",
    );
    num(
        ui,
        &mut out,
        "Blur Y",
        "blurY",
        f.blur_y.unwrap_or(5.0),
        blur,
        " px",
    );
    if k != "BlurFilter" {
        let strength = (f.strength.unwrap_or(1.0) * 100.0).round();
        num(
            ui,
            &mut out,
            "Strength",
            "strength",
            strength,
            (0.0, 25500.0),
            "%",
        );
    }
    let q = match f.quality.unwrap_or(1) {
        3 => "high",
        2 => "medium",
        _ => "low",
    };
    let qs = [("low", "Low"), ("medium", "Medium"), ("high", "High")];
    if let Some(v) = choice(ui, (i, "quality"), "Quality", q, &qs) {
        out = Some(("quality", Value::Str(v)));
    }
    if matches!(
        k,
        "DropShadowFilter" | "BevelFilter" | "GradientGlowFilter" | "GradientBevelFilter"
    ) {
        num(
            ui,
            &mut out,
            "Angle",
            "angle",
            f.angle.unwrap_or(45.0),
            (-360.0, 360.0),
            "°",
        );
        let d = f.distance.unwrap_or(5.0);
        num(
            ui,
            &mut out,
            "Distance",
            "distance",
            d,
            (-255.0, 255.0),
            " px",
        );
    }
    let colors: Vec<(&str, &'static str, Option<&str>, Option<f64>)> = match k {
        "DropShadowFilter" => vec![(
            "Color",
            "color",
            Some(f.color.as_deref().unwrap_or("#000000")),
            f.alpha,
        )],
        "GlowFilter" => vec![(
            "Color",
            "color",
            Some(f.color.as_deref().unwrap_or("#FF0000")),
            f.alpha,
        )],
        "BevelFilter" => vec![
            (
                "Shadow",
                "shadowColor",
                Some(f.shadow_color.as_deref().unwrap_or("#000000")),
                f.shadow_alpha,
            ),
            (
                "Highlight",
                "highlightColor",
                Some(f.highlight_color.as_deref().unwrap_or("#FFFFFF")),
                f.highlight_alpha,
            ),
        ],
        _ => Vec::new(),
    };
    for (label, p, c, a) in colors {
        if let Some(v) = color_row(ui, id(p), label, c, a) {
            out = Some((p, Value::Str(v)));
        }
    }
    let mut flags: Vec<(&str, &'static str, bool)> = Vec::new();
    if k != "BlurFilter" {
        flags.push(("Knockout", "knockout", f.knockout.unwrap_or(false)));
    }
    if matches!(k, "DropShadowFilter" | "GlowFilter") {
        flags.push(("Inner shadow", "inner", f.inner.unwrap_or(false)));
    }
    if k == "DropShadowFilter" {
        flags.push(("Hide object", "hideObject", f.hide_object.unwrap_or(false)));
    }
    ui.horizontal_wrapped(|ui| {
        for (label, p, v) in flags {
            let mut x = v;
            if ui.checkbox(&mut x, label).changed() {
                out = Some((p, Value::Bool(x)));
            }
        }
    });
    if matches!(
        k,
        "BevelFilter" | "GradientGlowFilter" | "GradientBevelFilter"
    ) {
        let cur = f.filter_type.clone().unwrap_or_else(|| "inner".into());
        let ts = [("inner", "Inner"), ("outer", "Outer"), ("full", "Full")];
        if let Some(v) = choice(ui, (i, "type"), "Type", &cur, &ts) {
            out = Some(("type", Value::Str(v)));
        }
    }
    out.map(|(p, v)| Op::Property(i, p.to_owned(), v))
}

fn entries(f: &Filter) -> Vec<(u32, f64, f64)> {
    F::gradient_entries(f)
}

fn with_entries(f: &Filter, es: Vec<(u32, f64, f64)>) -> Filter {
    let mut f = f.clone();
    F::set_gradient_entries(&mut f, es);
    f
}

/// Legacy 5.5's gradient bar: the colours as stops under a strip; drag a stop to move it, drag it
/// off the bar to remove it (two stay), click the bar to add one, double-click a stop for its
/// colour. The changed filter when a change is let go.
fn gradient_editor(ui: &mut egui::Ui, i: usize, f: &Filter) -> Option<Filter> {
    let es = entries(f);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().min(220.0), 30.0),
        egui::Sense::click_and_drag(),
    );
    let bar = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.min.y + 14.0));
    let painter = ui.painter_at(rect.expand(4.0));
    let col = |c: u32, a: f64| {
        Color32::from_rgba_unmultiplied(
            (c >> 16) as u8,
            (c >> 8) as u8,
            c as u8,
            (a * 255.0).round() as u8,
        )
    };
    // The strip, checked under to show alpha.
    for k in 0..(bar.width() as usize / 6 + 1) {
        let x = bar.left() + k as f32 * 6.0;
        let shade = if k % 2 == 0 { 200 } else { 255 };
        painter.rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, bar.top()), egui::vec2(6.0, bar.height()))
                .intersect(bar),
            0.0,
            Color32::from_gray(shade),
        );
    }
    let at = |r: f64| bar.left() + r as f32 * bar.width();
    let n = bar.width() as usize;
    for px in 0..n {
        let r = px as f64 / n.max(1) as f64;
        let (mut lo, mut hi) = (es.first().copied(), es.last().copied());
        for w in es.windows(2) {
            if w[0].2 <= r && r <= w[1].2 {
                (lo, hi) = (Some(w[0]), Some(w[1]));
            }
        }
        let (Some(a), Some(b)) = (lo, hi) else { break };
        let t = if b.2 > a.2 {
            ((r - a.2) / (b.2 - a.2)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mix = |x: u32, y: u32, sh: u32| {
            let (x, y) = (f64::from((x >> sh) & 0xFF), f64::from((y >> sh) & 0xFF));
            (x + (y - x) * t).round() as u32
        };
        let c = (mix(a.0, b.0, 16) << 16) | (mix(a.0, b.0, 8) << 8) | mix(a.0, b.0, 0);
        let al = a.1 + (b.1 - a.1) * t;
        painter.line_segment(
            [
                egui::pos2(bar.left() + px as f32 + 0.5, bar.top()),
                egui::pos2(bar.left() + px as f32 + 0.5, bar.bottom()),
            ],
            egui::Stroke::new(1.0, col(c, al)),
        );
    }
    painter.rect_stroke(
        bar,
        0.0,
        egui::Stroke::new(1.0, Color32::GRAY),
        egui::StrokeKind::Middle,
    );
    // The stops.
    let drag_id = ui.id().with(("grad-drag", i));
    let pick_id = ui.id().with(("grad-pick", i));
    let mut moving: Option<(usize, f64, bool)> = ui.data(|d| d.get_temp(drag_id));
    for (k, e) in es.iter().enumerate() {
        let r = match moving {
            Some((m, r, _)) if m == k => r,
            _ => e.2,
        };
        let gone = matches!(moving, Some((m, _, true)) if m == k);
        let x = at(r);
        let tri = vec![
            egui::pos2(x, bar.bottom() + 1.0),
            egui::pos2(x - 5.0, rect.bottom()),
            egui::pos2(x + 5.0, rect.bottom()),
        ];
        painter.add(egui::Shape::convex_polygon(
            tri,
            if gone {
                Color32::TRANSPARENT
            } else {
                col(e.0, 1.0)
            },
            egui::Stroke::new(1.0, Color32::DARK_GRAY),
        ));
    }
    let near = |p: egui::Pos2| {
        es.iter()
            .enumerate()
            .map(|(k, e)| (k, (at(e.2) - p.x).abs()))
            .filter(|(_, d)| *d < 7.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    };
    let mut out = None;
    if resp.drag_started()
        && let Some(p) = resp.interact_pointer_pos()
        && let Some(k) = near(p)
    {
        moving = Some((k, es[k].2, false));
    }
    if resp.dragged()
        && let (Some((k, _, _)), Some(p)) = (moving, resp.interact_pointer_pos())
    {
        let r = f64::from((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
        let off = (p.y - rect.center().y).abs() > 30.0 && es.len() > 2;
        moving = Some((k, r, off));
    }
    if resp.drag_stopped()
        && let Some((k, r, off)) = moving.take()
    {
        let mut v = es.clone();
        if off {
            v.remove(k);
        } else {
            v[k].2 = r;
        }
        out = Some(with_entries(f, v));
    }
    ui.data_mut(|d| match moving {
        Some(m) => {
            d.insert_temp(drag_id, m);
        }
        None => d.remove::<(usize, f64, bool)>(drag_id),
    });
    // A click on the bar adds a stop of the colour there; a click on a stop picks it.
    if resp.clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        if let Some(k) = near(p) {
            ui.data_mut(|d| d.insert_temp(pick_id, k));
        } else if es.len() < 15 {
            let r = f64::from((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
            let base = es
                .iter()
                .min_by(|a, b| (a.2 - r).abs().total_cmp(&(b.2 - r).abs()))
                .copied()
                .unwrap_or((0, 1.0, r));
            let mut v = es.clone();
            v.push((base.0, base.1, r));
            out = Some(with_entries(f, v));
        }
    }
    // The picked stop's colour.
    let picked: Option<usize> = ui.data(|d| d.get_temp(pick_id)).filter(|&k| k < es.len());
    if let Some(k) = picked {
        let e = es[k];
        let c = format!("#{:06X}", e.0);
        if let Some(v) = color_row(
            ui,
            ui.id().with(("grad-color", i, k)),
            "Stop colour",
            Some(&c),
            Some(e.1),
        ) {
            let rgb = u32::from_str_radix(&v[1..7], 16).unwrap_or(0);
            let a = u32::from_str_radix(&v[7..9], 16).unwrap_or(255);
            let mut v2 = es.clone();
            v2[k] = (rgb, f64::from(a) / 255.0, e.2);
            out = Some(with_entries(f, v2));
        }
    }
    out
}

/// The user's filter presets (settings folder's `Filters/*.xml`): name, file.
fn preset_list() -> Vec<(String, std::path::PathBuf)> {
    let Some(d) = crate::extlib::settings_dir("Filters") else {
        return Vec::new();
    };
    let mut v: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
        .collect();
    v.sort_by_key(|(n, _)| n.to_lowercase());
    v
}

/// Saves the filters as preset `name` (Save as), or renames preset `old` to `name`.
fn save_preset(old: &str, name: &str, fs: &[Filter]) -> Result<(), String> {
    if name.is_empty() || name.contains(['/', '\\', ':']) {
        return Err("A preset needs a name without slashes.".into());
    }
    let d = crate::extlib::settings_dir("Filters").ok_or("No settings folder.")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let to = d.join(format!("{name}.xml"));
    if old.is_empty() {
        crate::write_file(&to, F::preset_xml(fs)).map_err(|e| e.to_string())
    } else {
        std::fs::rename(d.join(format!("{old}.xml")), &to).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ide_model::XmlNode;

    /// Colours read and written back come out as legacy 5.5 writes a new filter's.
    #[test]
    fn gradient_entries_round_trip() {
        for kind in ["GradientGlowFilter", "GradientBevelFilter"] {
            let f = F::new_filter(kind);
            let again = with_entries(&f, entries(&f));
            let xml = |f: &Filter| {
                String::from_utf8(ide_xfl::xml::XmlDoc::new(f.to_xml()).to_bytes()).unwrap()
            };
            assert_eq!(xml(&again), xml(&f));
        }
        let f = F::new_filter("GradientBevelFilter");
        let mut e = entries(&f);
        e[1].0 = 0x00FF00;
        let g = with_entries(&f, e);
        assert_eq!(entries(&g)[1].0, 0x00FF00);
    }
}
