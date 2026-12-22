//! The Color panel (as in legacy 5.5's): the toolbar's fill (none, solid, linear or radial gradient
//! with its colour stops) and stroke (colour, alpha, weight). Drawing tools, the Paint Bucket and
//! the Brush use the fill; gradients are fitted to each area they fill.

use crate::modal::{DialogButton as _, ShowModal as _};
use egui::{Color32, Sense, Vec2};
use ide_geom::xfl::{GradientPaint, Paint, Pattern, Pen};

use crate::session::Session;

fn rgb(hex: &str) -> [u8; 3] {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// A colour picker and an alpha percentage for `color`/`alpha`. Returns whether either
/// changed.
pub(crate) fn color_alpha(ui: &mut egui::Ui, color: &mut String, alpha: &mut f64) -> bool {
    let mut changed = crate::swatch_popup::hex_button(ui, color, alpha, None).changed();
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
        changed = true;
    }
    changed
}

/// The colour of gradient `g` at position `t` (0–1), for the preview.
fn sample(g: &GradientPaint, t: f64) -> Color32 {
    let stops = &g.stops;
    let mix = |a: &(f64, String, f64), b: &(f64, String, f64), u: f64| {
        let (ca, cb) = (rgb(&a.1), rgb(&b.1));
        // Linear RGB mixes the colours' linear-light values (sRGB curve undone and redone).
        let lin = |v: u8| {
            let c = f64::from(v) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let srgb = |c: f64| {
            let v = if c <= 0.003_130_8 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (v * 255.0).round().clamp(0.0, 255.0) as u8
        };
        let l = |x: u8, y: u8| {
            if g.linear_rgb {
                srgb(lin(x) + (lin(y) - lin(x)) * u)
            } else {
                (f64::from(x) + (f64::from(y) - f64::from(x)) * u).round() as u8
            }
        };
        let alpha = a.2 + (b.2 - a.2) * u;
        Color32::from_rgba_unmultiplied(
            l(ca[0], cb[0]),
            l(ca[1], cb[1]),
            l(ca[2], cb[2]),
            (alpha * 255.0).round() as u8,
        )
    };
    let Some(first) = stops.first() else {
        return Color32::TRANSPARENT;
    };
    if t <= first.0 {
        return mix(first, first, 0.0);
    }
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-9);
            return mix(&w[0], &w[1], (t - w[0].0) / span);
        }
    }
    let last = stops.last().unwrap_or(first);
    mix(last, last, 0.0)
}

/// The colour of gradient `g` at `t` (0–1), for swatches elsewhere.
pub(crate) fn sample_gradient(g: &GradientPaint, t: f64) -> Color32 {
    sample(g, t)
}

/// The gradient as a strip, over a checkerboard so alpha shows.
fn preview_in(ui: &mut egui::Ui, g: &GradientPaint, rect: egui::Rect) {
    let painter = ui.painter_at(rect);
    let n = rect.width().max(1.0) as usize;
    for i in 0..n {
        let x = rect.left() + i as f32;
        let cell = egui::Rect::from_min_max(
            egui::pos2(x, rect.top()),
            egui::pos2(x + 1.0, rect.bottom()),
        );
        let checker = if (i / 6) % 2 == 0 {
            Color32::from_gray(200)
        } else {
            Color32::from_gray(255)
        };
        painter.rect_filled(cell, 0.0, checker);
        painter.rect_filled(cell, 0.0, sample(g, i as f64 / (n - 1).max(1) as f64));
    }
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, Color32::from_gray(120)),
        egui::StrokeKind::Inside,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    None,
    Solid,
    Linear,
    Radial,
    Bitmap,
}

pub fn show(ui: &mut egui::Ui, s: &mut Session) {
    // The panel menu (legacy 5.5's MENU 50 / 49): the target's paint kept as a swatch.
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            crate::icons::menu_button(ui, crate::icons::Icon::PanelMenu, "Panel menu", |ui| {
                let paint = target_paint(s);
                let gradient = matches!(
                    paint,
                    Some(Paint {
                        pattern: Some(Pattern::Gradient(_)),
                        ..
                    })
                );
                let can = paint.as_ref().is_some_and(can_keep);
                let label = if gradient {
                    "Add Gradient"
                } else {
                    "Add Swatch"
                };
                if ui.add_enabled(can, egui::Button::new(label)).clicked()
                    && let Some(p) = &paint
                {
                    let c = keep(s, p);
                    if let Err(e) = s.edit("Add Swatch", c) {
                        log::warn!("Add Swatch: {e}");
                    }
                    ui.close();
                }
            });
        });
    });
    // The target's paint: its type, colour, gradient or bitmap (the targets with it).
    let to_stroke = s.swatch_to_stroke;
    let mut paint = target_paint(s);
    let before = paint.clone();
    paint_editor(ui, s, &mut paint, if to_stroke { "stroke" } else { "fill" });
    if paint != before {
        set_target_paint(s, to_stroke, paint);
    }
    // The stroke's weight and style.
    if let Some(pen) = &mut s.stroke {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Stroke").strong());
            weight_field(ui, pen, false);
        });
        stroke_style(ui, pen);
    }
}

/// The paint of the target chosen in the Color panel: the stroke's or the fill.
fn target_paint(s: &Session) -> Option<Paint> {
    if s.swatch_to_stroke {
        s.stroke.as_ref().map(|p| p.paint.clone())
    } else {
        s.fill.clone()
    }
}

/// Whether `p` can be kept as a swatch: not a bitmap.
fn can_keep(p: &Paint) -> bool {
    !matches!(p.pattern, Some(Pattern::Bitmap(_)))
}

/// `p` kept as a swatch of the document.
fn keep(s: &Session, p: &Paint) -> ide_command::Command {
    match &p.pattern {
        Some(Pattern::Gradient(g)) => ide_command::swatches::add_gradient(&s.doc, g),
        _ => ide_command::swatches::add_solid(&s.doc, &p.color, p.alpha),
    }
}

/// A click on a swatch of the Swatches panel: `paint` for the target, the stroke keeping its weight
/// and style; nothing while the target has no colour.
fn take_swatch(s: &mut Session, paint: Paint) {
    if target_paint(s).is_some() {
        set_target_paint(s, s.swatch_to_stroke, Some(paint));
    }
}

/// A new stroke's settings: solid black, 1 px.
fn default_pen() -> Pen {
    Pen {
        paint: Paint::solid("#000000"),
        weight: 1.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    }
}

/// The Color panel's Black and white: a black stroke (back on if it was off) and a white fill.
pub(crate) fn black_and_white(s: &mut Session) {
    set_target_paint(s, true, Some(Paint::solid("#000000")));
    s.fill = Some(Paint::solid("#FFFFFF"));
}

/// Swap colors: the stroke's paint and the fill's change places (a missing one with them).
pub(crate) fn swap_colors(s: &mut Session) {
    let stroke_paint = s.stroke.as_ref().map(|p| p.paint.clone());
    let fill = s.fill.take();
    s.fill = stroke_paint;
    set_target_paint(s, true, fill);
}

/// The Stroke and Fill targets with their colours, and the Black and white, No color and Swap
/// colors buttons (legacy 5.5's Color panel).
fn targets(ui: &mut egui::Ui, s: &mut Session) {
    use crate::icons::{self, Icon};
    // A chip opens the swatch pop-up; a pick from it makes its colour the target.
    let chip = |ui: &mut egui::Ui, s: &mut Session, to_stroke: bool| {
        use crate::swatch_popup::{FILL, button, face_of, fill_of};
        let p = if to_stroke {
            s.stroke.as_ref().map(|p| p.paint.clone())
        } else {
            s.fill.clone()
        };
        let size = Vec2::new(28.0, 16.0);
        let (r, pick) = button(ui, face_of(p.as_ref()), FILL, Some(&s.doc), size);
        if let Some(Pattern::Bitmap(b)) = p.as_ref().and_then(|p| p.pattern.as_ref())
            && let Some(t) = thumb_texture(ui, s, &b.path)
        {
            fit_image(&ui.painter_at(r.rect), &t, r.rect.shrink(1.0));
        }
        r.on_hover_text(if to_stroke {
            "Stroke color"
        } else {
            "Fill color"
        });
        if let Some(pick) = pick {
            s.swatch_to_stroke = to_stroke;
            set_target_paint(s, to_stroke, fill_of(&pick));
        }
    };
    ui.horizontal(|ui| {
        if icons::button(ui, Icon::Pencil, s.swatch_to_stroke, true, false)
            .on_hover_text("Stroke color")
            .clicked()
        {
            s.swatch_to_stroke = true;
        }
        chip(ui, s, true);
    });
    ui.horizontal(|ui| {
        if icons::button(ui, Icon::PaintBucket, !s.swatch_to_stroke, true, false)
            .on_hover_text("Fill color")
            .clicked()
        {
            s.swatch_to_stroke = false;
        }
        chip(ui, s, false);
    });
    ui.horizontal(|ui| {
        if icons::small_button(ui, Icon::BlackWhite, false, true)
            .on_hover_text("Black and white")
            .clicked()
        {
            black_and_white(s);
        }
        if icons::small_button(ui, Icon::NoColor, false, true)
            .on_hover_text("No color")
            .clicked()
        {
            set_target_paint(s, s.swatch_to_stroke, None);
        }
        if icons::small_button(ui, Icon::SwapColors, false, true)
            .on_hover_text("Swap colors")
            .clicked()
        {
            swap_colors(s);
        }
    });
}

/// What the panel remembers for each target: the last solid colour and the last gradient with its
/// selected stop, which Solid color and a gradient type give back.
#[derive(Clone, Default)]
struct Remembered {
    solid: Option<(String, f64)>,
    gradient: Option<GradientPaint>,
    stop: usize,
}

/// A new gradient: black to white, whatever the colour was.
fn new_gradient(radial: bool) -> GradientPaint {
    GradientPaint {
        radial,
        stops: vec![(0.0, "#000000".into(), 1.0), (1.0, "#FFFFFF".into(), 1.0)],
        ..Default::default()
    }
}

/// The target's paint set to `paint` (`None`: no colour): the fill, or the stroke's paint
/// (its weight and style kept, also from before it was switched off).
pub(crate) fn set_target_paint(s: &mut Session, to_stroke: bool, paint: Option<Paint>) {
    if to_stroke {
        let pen = paint.map(|paint| Pen {
            paint,
            ..s.stroke_like().cloned().unwrap_or_else(default_pen)
        });
        s.set_stroke(pen);
    } else {
        s.fill = paint;
    }
}

/// The type menu (None, Solid color, Linear or Radial gradient, Bitmap fill) and the editor for
/// `fill`, legacy 5.5's: the colour picker for a solid or the selected gradient stop, the gradient
/// bar, or Import… and the library's bitmaps.
fn paint_editor(ui: &mut egui::Ui, s: &mut Session, fill: &mut Option<Paint>, salt: &str) {
    let to_stroke = salt == "stroke";
    let mem_id = egui::Id::new(("color panel remembers", salt));
    let mut mem: Remembered = ui
        .ctx()
        .data_mut(|d| d.get_temp(mem_id))
        .unwrap_or_default();
    let kind = match &fill {
        None => Kind::None,
        Some(p) => match &p.pattern {
            None => Kind::Solid,
            Some(Pattern::Gradient(g)) if g.radial => Kind::Radial,
            Some(Pattern::Gradient(_)) => Kind::Linear,
            Some(Pattern::Bitmap(_)) => Kind::Bitmap,
        },
    };
    let mut want = kind;
    // The targets on the left; the type menu on the right, with Flow and Linear RGB for a
    // gradient or Import… for a bitmap under it.
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| targets(ui, s));
        ui.add_space(8.0);
        ui.vertical(|ui| {
            egui::ComboBox::from_id_salt((salt, "kind"))
                .width(130.0)
                .selected_text(match kind {
                    Kind::None => "None",
                    Kind::Solid => "Solid color",
                    Kind::Linear => "Linear gradient",
                    Kind::Radial => "Radial gradient",
                    Kind::Bitmap => "Bitmap fill",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut want, Kind::None, "None");
                    ui.selectable_value(&mut want, Kind::Solid, "Solid color");
                    ui.selectable_value(&mut want, Kind::Linear, "Linear gradient");
                    ui.selectable_value(&mut want, Kind::Radial, "Radial gradient");
                    ui.selectable_value(&mut want, Kind::Bitmap, "Bitmap fill");
                })
                .response
                .on_hover_text("Color type");
            match fill.as_mut().and_then(|p| p.pattern.as_mut()) {
                Some(Pattern::Gradient(g)) if want == kind => {
                    // Flow and Linear RGB (legacy 5.5's Color panel, colorpanel.xml).
                    ui.horizontal(|ui| {
                        use ide_geom::xfl::Flow;
                        ui.label("Flow:");
                        for (f, tip) in [
                            (Flow::Extend, "Extend color"),
                            (Flow::Reflect, "Reflect color"),
                            (Flow::Repeat, "Repeat color"),
                        ] {
                            if flow_button(ui, f, g.flow == f).on_hover_text(tip).clicked() {
                                g.flow = f;
                            }
                        }
                    });
                    ui.checkbox(&mut g.linear_rgb, "Linear RGB")
                        .on_hover_text("Create an SVG-Compliant gradient");
                }
                Some(Pattern::Bitmap(_))
                    if want == kind
                        && ui
                            .button("Import...")
                            .on_hover_text("Import bitmap")
                            .clicked() =>
                {
                    s.color_import = Some(to_stroke);
                }
                _ => {}
            }
        });
    });
    ui.add_space(4.0);
    let bitmaps = ide_command::bitmap_names(&s.doc);
    if want != kind {
        let base = fill.clone().unwrap_or_else(|| Paint::solid("#FFFFFF"));
        *fill = match want {
            Kind::None => None,
            // The last solid colour.
            Kind::Solid => {
                let (color, alpha) = mem
                    .solid
                    .clone()
                    .unwrap_or_else(|| (base.color.clone(), base.alpha));
                Some(Paint {
                    color,
                    alpha,
                    pattern: None,
                })
            }
            // The first bitmap; with none, Import to Library first (the fill stays).
            Kind::Bitmap => match bitmaps
                .first()
                .and_then(|n| ide_command::bitmap_paint(&s.doc, n))
            {
                Some(b) => Some(Paint {
                    pattern: Some(Pattern::Bitmap(b)),
                    ..base
                }),
                None => {
                    s.color_import = Some(to_stroke);
                    fill.clone()
                }
            },
            // The gradient kept (its type changed), else the last one, else black to white.
            Kind::Linear | Kind::Radial => {
                let radial = want == Kind::Radial;
                let g = match base.pattern {
                    Some(Pattern::Gradient(g)) => GradientPaint { radial, ..g },
                    _ => match mem.gradient.clone() {
                        Some(g) => GradientPaint { radial, ..g },
                        None => {
                            mem.stop = 0;
                            new_gradient(radial)
                        }
                    },
                };
                Some(Paint {
                    pattern: Some(Pattern::Gradient(g)),
                    ..base
                })
            }
        };
    }
    if let Some(p) = fill {
        let id = egui::Id::new(("color picker", salt));
        match &mut p.pattern {
            None => {
                crate::color_picker::picker(ui, id, &mut p.color, &mut p.alpha);
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().min(220.0), 30.0),
                    Sense::hover(),
                );
                crate::color_picker::swatch(ui, r, &p.color, p.alpha);
                mem.solid = Some((p.color.clone(), p.alpha));
            }
            Some(Pattern::Bitmap(b)) => {
                let mut chosen = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    for n in &bitmaps {
                        let r = bitmap_thumb(ui, s, n, *n == b.path);
                        if r.on_hover_text(n).clicked() {
                            chosen = Some(n.clone());
                        }
                    }
                });
                if let Some(n) = chosen
                    && n != b.path
                    && let Some(nb) = ide_command::bitmap_paint(&s.doc, &n)
                {
                    *b = nb;
                }
            }
            Some(Pattern::Gradient(g)) => {
                mem.stop = mem.stop.min(g.stops.len().saturating_sub(1));
                if let Some((_, color, alpha)) = g.stops.get_mut(mem.stop) {
                    crate::color_picker::picker(ui, id, color, alpha);
                }
                ui.add_space(4.0);
                gradient_bar(ui, g, &mut mem.stop, salt);
                // A stroke drawn with this fill as its one colour uses the first stop.
                if let Some((_, c, a)) = g.stops.first() {
                    p.color = c.clone();
                    p.alpha = *a;
                }
                mem.gradient = Some(g.clone());
            }
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(mem_id, mem));
}

/// One of Flow's buttons: a small picture of the flow (a ramp extended, reflected or
/// repeated), pressed when chosen.
fn flow_button(ui: &mut egui::Ui, f: ide_geom::xfl::Flow, on: bool) -> egui::Response {
    use ide_geom::xfl::Flow;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(24.0, 18.0), Sense::click());
    let v = ui.style().interact_selectable(&resp, on);
    let p = ui.painter();
    p.rect(r, 2.0, v.bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
    let inner = r.shrink(4.0);
    let n = inner.width() as usize;
    for i in 0..n {
        let t = i as f32 / (n - 1).max(1) as f32;
        let u = match f {
            Flow::Extend => ((t - 0.25) * 2.0).clamp(0.0, 1.0),
            Flow::Reflect => 1.0 - (2.0 * t - 1.0).abs(),
            Flow::Repeat => (t * 2.0).fract(),
        };
        let g = (40.0 + 215.0 * u) as u8;
        let x = inner.left() + i as f32;
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(x, inner.top()),
                egui::pos2(x + 1.0, inner.bottom()),
            ),
            0.0,
            Color32::from_gray(g),
        );
    }
    p.rect_stroke(
        inner,
        0.0,
        egui::Stroke::new(1.0, Color32::from_gray(100)),
        egui::StrokeKind::Outside,
    );
    resp
}

/// The gradient bar and its stops: clicking the bar adds a stop there with the colour at that point
/// and selects it (at most 15); clicking a stop selects it, dragging moves it, dragging it down off
/// the panel removes it (two stay).
fn gradient_bar(ui: &mut egui::Ui, g: &mut GradientPaint, sel: &mut usize, salt: &str) {
    let w = ui.available_width().min(220.0);
    let (bar, bar_resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    // The bar's ends are inset by half a stop so the end stops sit under them.
    let bar = bar.shrink2(Vec2::new(6.0, 0.0));
    preview_in(ui, g, bar);
    let (row, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
    let x_of = |t: f64| bar.left() + t as f32 * bar.width();
    let t_of = |x: f32| f64::from(((x - bar.left()) / bar.width()).clamp(0.0, 1.0));
    if bar_resp.clicked()
        && g.stops.len() < 15
        && let Some(p) = bar_resp.interact_pointer_pos()
    {
        let t = t_of(p.x);
        let c = sample(g, t);
        g.stops
            .push((t, hex([c.r(), c.g(), c.b()]), f64::from(c.a()) / 255.0));
        *sel = g.stops.len() - 1;
    }
    let drag_id = ui.id().with((salt, "stop drag"));
    let mut remove = None;
    for i in 0..g.stops.len() {
        let x = x_of(g.stops[i].0);
        let hit = egui::Rect::from_min_max(
            egui::pos2(x - 6.0, row.top()),
            egui::pos2(x + 6.0, row.bottom()),
        );
        let r = ui.interact(hit, drag_id.with(i), Sense::click_and_drag());
        if r.clicked() || r.drag_started() {
            *sel = i;
        }
        if r.dragged()
            && let Some(p) = r.interact_pointer_pos()
        {
            g.stops[i].0 = t_of(p.x);
        }
        if r.drag_stopped()
            && let Some(p) = r.interact_pointer_pos()
            && p.y > row.bottom() + 20.0
            && g.stops.len() > 2
        {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        g.stops.remove(i);
        *sel = 0;
    }
    // Stops stay in order of position, as legacy 5.5 keeps them; the selection follows.
    let mut order: Vec<usize> = (0..g.stops.len()).collect();
    order.sort_by(|&a, &b| g.stops[a].0.total_cmp(&g.stops[b].0));
    if order.windows(2).any(|w| w[0] > w[1]) {
        let stops = order.iter().map(|&i| g.stops[i].clone()).collect();
        g.stops = stops;
        *sel = order.iter().position(|&i| i == *sel).unwrap_or(0);
    }
    // The pointers: a house shape with the stop's colour; the selected one's head black.
    let p = ui.painter();
    for (i, (t, color, _)) in g.stops.iter().enumerate() {
        let x = x_of(*t);
        let top = row.top() + 1.0;
        let outline = egui::Stroke::new(1.0, Color32::from_gray(60));
        let body = vec![
            egui::pos2(x, top),
            egui::pos2(x + 5.0, top + 5.0),
            egui::pos2(x + 5.0, top + 15.0),
            egui::pos2(x - 5.0, top + 15.0),
            egui::pos2(x - 5.0, top + 5.0),
        ];
        p.add(egui::Shape::convex_polygon(body, Color32::WHITE, outline));
        if i == *sel {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(x, top),
                    egui::pos2(x + 5.0, top + 5.0),
                    egui::pos2(x - 5.0, top + 5.0),
                ],
                Color32::BLACK,
                egui::Stroke::NONE,
            ));
        }
        let c = rgb(color);
        p.rect_filled(
            egui::Rect::from_center_size(egui::pos2(x, top + 10.0), Vec2::splat(6.0)),
            0.0,
            Color32::from_rgb(c[0], c[1], c[2]),
        );
    }
}

/// A library bitmap's thumbnail, fitted into a small square (framed when it is the fill).
fn bitmap_thumb(ui: &mut egui::Ui, s: &mut Session, name: &str, on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let tex = thumb_texture(ui, s, name);
    let p = ui.painter();
    p.rect_filled(r, 0.0, Color32::WHITE);
    if let Some(t) = tex {
        fit_image(p, &t, r.shrink(1.0));
    }
    p.rect_stroke(
        r,
        0.0,
        if on {
            egui::Stroke::new(2.0, Color32::BLACK)
        } else {
            egui::Stroke::new(1.0, Color32::from_gray(150))
        },
        egui::StrokeKind::Inside,
    );
    resp
}

/// `t` fitted into `r`, centred.
fn fit_image(p: &egui::Painter, t: &egui::TextureHandle, r: egui::Rect) {
    let size = t.size_vec2();
    let k = (r.width() / size.x).min(r.height() / size.y);
    p.image(
        t.id(),
        egui::Rect::from_center_size(r.center(), size * k),
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// A small texture of library bitmap `name` (kept while its size stays the same).
fn thumb_texture(ui: &egui::Ui, s: &mut Session, name: &str) -> Option<egui::TextureHandle> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    type Thumbs = Arc<Mutex<HashMap<String, Option<egui::TextureHandle>>>>;
    let id = egui::Id::new("color panel bitmap thumbs");
    let thumbs: Thumbs = ui
        .ctx()
        .data_mut(|d| d.get_temp_mut_or_default::<Thumbs>(id).clone());
    let key = format!(
        "{name}\u{0}{}",
        ide_command::bitmap_paint(&s.doc, name).map_or(0.0, |b| b.width * 65536.0 + b.height)
    );
    {
        let mut m = thumbs.lock().unwrap_or_else(|e| e.into_inner());
        m.entry(key)
            .or_insert_with(|| {
                let (w, h, px) = s.renderer.bitmap_pixels(name)?;
                if w == 0 || h == 0 {
                    return None;
                }
                // At most 48 px across, sampled; premultiplied over white.
                let k = (48.0 / w.max(h) as f32).min(1.0);
                let (tw, th) = (
                    ((w as f32 * k) as usize).max(1),
                    ((h as f32 * k) as usize).max(1),
                );
                let mut out = Vec::with_capacity(tw * th);
                for j in 0..th {
                    for i in 0..tw {
                        let sx = (i * w as usize / tw).min(w as usize - 1);
                        let sy = (j * h as usize / th).min(h as usize - 1);
                        let v = px[sy * w as usize + sx];
                        let a = v >> 24;
                        let c = |sh: u32| (((v >> sh) & 0xFF) + (255 - a)).min(255) as u8;
                        out.push(Color32::from_rgb(c(16), c(8), c(0)));
                    }
                }
                Some(ui.ctx().load_texture(
                    format!("color thumb {name}"),
                    egui::ColorImage::new([tw, th], out),
                    egui::TextureOptions::LINEAR,
                ))
            })
            .clone()
    }
}

/// The settings each styled stroke offers (legacy 5.5's Stroke Style dialog and JSFL values).
const STYLE_CHOICES: &[(&str, &[&str])] = &[
    (
        "pattern",
        &[
            "solid",
            "simple",
            "random",
            "dotted",
            "random dotted",
            "triple dotted",
            "random triple dotted",
        ],
    ),
    ("waveHeight", &["flat", "wavy", "very wavy", "wild"]),
    ("waveLength", &["very short", "short", "medium", "long"]),
    ("dotSize", &["tiny", "small", "medium", "large"]),
    (
        "variation",
        &[
            "one size",
            "small variation",
            "varied sizes",
            "random sizes",
        ],
    ),
    ("density", &["very dense", "dense", "sparse", "very sparse"]),
    ("hatchThickness", &["hairline", "thin", "medium", "thick"]),
    ("space", &["very close", "close", "distant", "very distant"]),
    ("jiggle", &["none", "bounce", "loose", "wild"]),
    ("rotate", &["none", "slight", "medium", "free"]),
    (
        "curve",
        &["straight", "slight curve", "medium curve", "very curved"],
    ),
    (
        "length",
        &["equal", "slight variation", "medium variation", "random"],
    ),
];

/// The stroke's Style menu as legacy 5.5's Properties panel has it: Hairline, Solid, Dashed,
/// Dotted, Ragged, Stippled, Hatched, with the pencil (Edit stroke style) opening the Stroke Style
/// dialog. A new style takes its default settings.
pub(crate) fn stroke_style(ui: &mut egui::Ui, pen: &mut Pen) {
    use ide_geom::xfl::{PEN_STYLES, PenStyle};
    let current = if pen.style.is_none() && pen.more.hairline {
        "hairline"
    } else {
        pen.style.as_ref().map_or("solid", |st| st.jsfl().0)
    };
    let label = |n: &str| match n {
        "stipple" => "Stippled".to_owned(),
        n => cap(n),
    };
    let mut edit = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            [90.0, 16.0],
            egui::Label::new(egui::RichText::new("Style").weak()),
        );
        egui::ComboBox::from_id_salt("stroke-style")
            .width(76.0)
            .selected_text(label(current))
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(current == "hairline", "Hairline")
                    .clicked()
                    && current != "hairline"
                {
                    set_hairline(pen);
                }
                if ui.selectable_label(current == "solid", "Solid").clicked() && current != "solid"
                {
                    leave_hairline(pen);
                    pen.style = None;
                }
                for (name, _, _) in PEN_STYLES {
                    if ui.selectable_label(current == *name, label(name)).clicked()
                        && current != *name
                    {
                        leave_hairline(pen);
                        pen.style = PenStyle::from_jsfl(name, |_| None);
                    }
                }
            })
            .response
            .on_hover_text("Stroke style");
        edit = ui
            .small_button("✏")
            .on_hover_text("Edit stroke style")
            .clicked();
    });
    // The caller's own: the Color panel and Properties each have one.
    let id = ui.id().with("stroke style dialog");
    if edit {
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                id,
                StrokeDialog {
                    pen: pen.clone(),
                    zoom: false,
                    thickness: thickness_text(pen),
                },
            )
        });
    }
    if let Some(done) = stroke_style_dialog(ui.ctx(), id) {
        *pen = done;
    }
}

fn cap(n: &str) -> String {
    let mut c = n.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// Style ▸ Hairline: a solid stroke saved at 0.05 px.
fn set_hairline(pen: &mut Pen) {
    pen.style = None;
    pen.more.hairline = true;
    pen.weight = ide_geom::xfl::HAIRLINE_WEIGHT;
}

/// Another style or weight chosen on a hairline: 1 px.
fn leave_hairline(pen: &mut Pen) {
    if std::mem::take(&mut pen.more.hairline) {
        pen.weight = 1.0;
    }
}

/// A stroke weight field: a hairline shows 0.10 (as legacy 5.5's), and a weight typed or dragged
/// there makes it an ordinary stroke. Whether it changed.
pub(crate) fn weight_field(ui: &mut egui::Ui, pen: &mut Pen, slider: bool) -> bool {
    let mut w = if pen.more.hairline { 0.1 } else { pen.weight };
    let before = w;
    let mut changed = false;
    if slider {
        changed |= ui
            .add(
                egui::Slider::new(&mut w, 0.1..=200.0)
                    .logarithmic(true)
                    .show_value(false),
            )
            .on_hover_text("Stroke size")
            .changed();
    }
    changed |= ui
        .add_sized(
            [52.0, 18.0],
            egui::DragValue::new(&mut w)
                .range(0.1..=200.0)
                .speed(0.1)
                .max_decimals(2),
        )
        .on_hover_text(if slider { "Stroke height" } else { "Weight" })
        .changed();
    if changed && w != before {
        pen.more.hairline = false;
        pen.weight = w;
        return true;
    }
    false
}

/// The Stroke Style dialog's state while open.
#[derive(Clone)]
struct StrokeDialog {
    pen: Pen,
    zoom: bool,
    /// Thickness as typed ("Hairline" or points).
    thickness: String,
}

fn thickness_text(pen: &Pen) -> String {
    if pen.more.hairline && pen.style.is_none() {
        "Hairline".into()
    } else {
        let t = format!("{:.2}", pen.weight);
        t.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// Legacy 5.5's Stroke Style dialog: a preview (Zoom 4x), Type (Solid, Dashed, Dotted, Ragged,
/// Stipple, Hatched) with its settings, Thickness (Hairline, .5, 1, 2, 4, 8 or typed, in points),
/// Sharp corners; OK gives the stroke.
fn stroke_style_dialog(ctx: &egui::Context, id: egui::Id) -> Option<Pen> {
    use ide_geom::xfl::{PEN_STYLES, PenStyle};
    let mut d: StrokeDialog = ctx.data(|x| x.get_temp(id))?;
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Stroke Style")
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show_modal(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    stroke_preview(ui, &d.pen, d.zoom);
                    ui.checkbox(&mut d.zoom, "Zoom 4x");
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Thickness:");
                        let r = ui
                            .add(egui::TextEdit::singleline(&mut d.thickness).desired_width(60.0));
                        egui::ComboBox::from_id_salt("stroke thickness")
                            .width(16.0)
                            .selected_text("")
                            .show_ui(ui, |ui| {
                                for t in ["Hairline", ".5", "1", "2", "4", "8"] {
                                    if ui.selectable_label(d.thickness == t, t).clicked() {
                                        d.thickness = t.to_owned();
                                    }
                                }
                            });
                        ui.label("pts");
                        let _ = r;
                    });
                    match d.thickness.trim() {
                        "Hairline" => {
                            if d.pen.style.is_none() {
                                d.pen.more.hairline = true;
                                d.pen.weight = ide_geom::xfl::HAIRLINE_WEIGHT;
                            }
                        }
                        t => {
                            if let Ok(w) = t.parse::<f64>()
                                && w > 0.0
                            {
                                d.pen.more.hairline = false;
                                d.pen.weight = w.clamp(0.1, 200.0);
                            }
                        }
                    }
                    let sharp = match &mut d.pen.style {
                        Some(st) => &mut st.sharp_corners,
                        None => &mut d.pen.more.sharp,
                    };
                    ui.checkbox(sharp, "Sharp corners");
                });
                ui.vertical(|ui| {
                    let current = d.pen.style.as_ref().map_or("solid", |st| st.jsfl().0);
                    ui.horizontal(|ui| {
                        ui.label("Type:");
                        egui::ComboBox::from_id_salt("stroke type")
                            .selected_text(cap(current))
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(current == "solid", "Solid").clicked() {
                                    d.pen.style = None;
                                }
                                for (name, _, _) in PEN_STYLES {
                                    if ui.selectable_label(current == *name, cap(name)).clicked()
                                        && current != *name
                                    {
                                        let sharp = d.pen.more.sharp;
                                        d.pen.style = PenStyle::from_jsfl(name, |_| None);
                                        if let Some(st) = &mut d.pen.style {
                                            st.sharp_corners = sharp;
                                        }
                                        if d.pen.more.hairline {
                                            // Hatched has its own thickness; the others draw
                                            // the hairline 1 px.
                                            d.pen.more.hairline = false;
                                            d.pen.weight = 1.0;
                                            d.thickness = "1".into();
                                        }
                                    }
                                }
                            });
                    });
                    if let Some(st) = &mut d.pen.style {
                        style_settings(ui, st);
                    }
                });
            });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ok = ui.button("OK").ok_clicked();
                cancel = ui.button("Cancel").cancel_clicked();
            });
        });
    if ok || cancel {
        ctx.data_mut(|x| x.remove::<StrokeDialog>(id));
        return ok.then_some(d.pen);
    }
    ctx.data_mut(|x| x.insert_temp(id, d));
    None
}

/// The dialog's preview: a line with a step and a curve, as legacy 5.5's, drawn dashed or dotted as
/// the style is (the other styles solid).
fn stroke_preview(ui: &mut egui::Ui, pen: &Pen, zoom: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(185.0, 100.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
    let p = |x: f32, y: f32| rect.min + Vec2::new(x, y);
    let mut pts = vec![p(10.0, 50.0), p(65.0, 50.0), p(95.0, 18.0), p(95.0, 85.0)];
    for k in 1..=12 {
        let t = k as f32 / 12.0;
        pts.push(p(95.0 + 80.0 * t, 85.0 - 35.0 * (1.0 - (1.0 - t).powi(2))));
    }
    let scale = if zoom { 4.0 } else { 1.0 };
    let w = if pen.more.hairline {
        1.0
    } else {
        (pen.weight as f32 * scale).max(1.0)
    };
    let stroke = egui::Stroke::new(w, Color32::BLACK);
    let painter = ui.painter_at(rect);
    match pen.style.as_ref().map(|st| st.jsfl()) {
        Some(("dashed", vals)) => {
            let num = |k: &str| {
                vals.iter()
                    .find(|(n, _)| *n == k)
                    .and_then(|(_, v)| v.parse::<f32>().ok())
                    .unwrap_or(6.0)
            };
            painter.extend(egui::Shape::dashed_line(
                &pts,
                stroke,
                num("dash1") * scale,
                num("dash2") * scale,
            ));
        }
        Some(("dotted", _)) => {
            painter.extend(egui::Shape::dotted_line(
                &pts,
                Color32::BLACK,
                3.0 * scale,
                w / 2.0,
            ));
        }
        _ => {
            painter.add(egui::Shape::line(pts, stroke));
        }
    }
}

/// A style's settings: its menus, or numbers (pts) for dashed and dotted.
fn style_settings(ui: &mut egui::Ui, st: &mut ide_geom::xfl::PenStyle) {
    use ide_geom::xfl::PenStyle;
    let (_, vals) = st.jsfl();
    let mut set: Option<(&'static str, String)> = None;
    let shown = |k: &str| match k {
        "dash1" => "Dash".to_owned(),
        "dash2" => "Spacing".to_owned(),
        "dotSpace" => "Dot spacing".to_owned(),
        "waveHeight" => "Wave height".to_owned(),
        "waveLength" => "Wave length".to_owned(),
        "dotSize" => "Dot size".to_owned(),
        "variation" => "Dot variation".to_owned(),
        "hatchThickness" => "Thickness".to_owned(),
        k => cap(k),
    };
    egui::Grid::new("stroke style settings")
        .num_columns(2)
        .show(ui, |ui| {
            for (k, v) in &vals {
                ui.label(format!("{}:", shown(k)));
                if let Some((_, opts)) = STYLE_CHOICES.iter().find(|(n, _)| n == k) {
                    egui::ComboBox::from_id_salt(("stroke-style", *k))
                        .selected_text(title_case(v))
                        .show_ui(ui, |ui| {
                            for o in *opts {
                                if ui.selectable_label(v == o, title_case(o)).clicked() {
                                    set = Some((k, (*o).to_owned()));
                                }
                            }
                        });
                } else {
                    let mut n: f64 = v.parse().unwrap_or(0.0);
                    if ui
                        .add(
                            egui::DragValue::new(&mut n)
                                .range(0.0..=300.0)
                                .speed(0.25)
                                .suffix(" pts"),
                        )
                        .changed()
                    {
                        set = Some((k, format!("{n}")));
                    }
                }
                ui.end_row();
            }
        });
    if let Some((k, v)) = set {
        let (name, mut vals) = st.jsfl();
        for (n, x) in &mut vals {
            if *n == k {
                *x = v.clone();
            }
        }
        let sharp = st.sharp_corners;
        if let Some(mut next) = PenStyle::from_jsfl(name, |n| {
            vals.iter().find(|(m, _)| *m == n).map(|(_, x)| x.clone())
        }) {
            next.sharp_corners = sharp;
            *st = next;
        }
    }
}

/// "varied sizes" as legacy 5.5's menus show it: "Varied Sizes".
fn title_case(s: &str) -> String {
    s.split(' ').map(cap).collect::<Vec<_>>().join(" ")
}

/// The Swatches panel menu's file and palette commands, as legacy 5.5's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwatchMenu {
    /// Duplicate Swatch: a copy of the selected swatch at the end of its list.
    Duplicate,
    /// Delete Swatch: the selected swatch.
    Delete,
    /// Add Colors…: a swatch file's colours after the document's.
    Add,
    /// Replace Colors…: a swatch file's colours instead of the document's.
    Replace,
    /// Load Default Colors: the colours saved as the default, else legacy 5.5's.
    LoadDefault,
    /// Save Colors…: the document's colours to a swatch file.
    Save,
    /// Save as Default: the document's colours as the default.
    SaveDefault,
    /// Clear Colors: all but black and white.
    Clear,
    /// Web 216: legacy 5.5's default palette.
    Web216,
    /// Sort by Color: the solids by hue, then lightness.
    Sort,
}

/// The Swatches panel: the document's swatches (legacy 5.5's default palette unless it has its
/// own), 21 to a row as legacy 5.5 lays them out, then the gradients. A click sets the fill or the
/// stroke, whichever is chosen; right-click deletes; "Add" keeps its colour as a swatch (which, as
/// in legacy 5.5, writes the document's own lists).
pub fn swatches(ui: &mut egui::Ui, s: &mut Session) -> Option<SwatchMenu> {
    use ide_command::swatches;
    let mut menu = None;
    ui.horizontal(|ui| {
        ui.label("Set");
        ui.selectable_value(&mut s.swatch_to_stroke, false, "Fill");
        ui.selectable_value(&mut s.swatch_to_stroke, true, "Stroke");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            crate::icons::menu_button(
                ui,
                crate::icons::Icon::PanelMenu,
                "Swatches panel menu: load and save swatch files",
                |ui| {
                    let any = s.selected_swatch.is_some();
                    for (label, op) in [
                        ("Duplicate Swatch", SwatchMenu::Duplicate),
                        ("Delete Swatch", SwatchMenu::Delete),
                        ("Add Colors…", SwatchMenu::Add),
                        ("Replace Colors…", SwatchMenu::Replace),
                        ("Load Default Colors", SwatchMenu::LoadDefault),
                        ("Save Colors…", SwatchMenu::Save),
                        ("Save as Default", SwatchMenu::SaveDefault),
                        ("Clear Colors", SwatchMenu::Clear),
                        ("Web 216", SwatchMenu::Web216),
                        ("Sort by Color", SwatchMenu::Sort),
                    ] {
                        if matches!(
                            op,
                            SwatchMenu::Add
                                | SwatchMenu::Save
                                | SwatchMenu::Clear
                                | SwatchMenu::Web216
                                | SwatchMenu::Sort
                        ) {
                            ui.separator();
                        }
                        let on = any || !matches!(op, SwatchMenu::Duplicate | SwatchMenu::Delete);
                        if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                            menu = Some(op);
                            ui.close();
                        }
                    }
                },
            );
        });
    });
    let sw = swatches::of(&s.doc);
    let cell = 11.0;
    let mut edit: Option<(&str, ide_command::Command)> = None;
    ui.spacing_mut().item_spacing = Vec2::new(1.0, 1.0);
    for row in sw.solids.chunks(21).enumerate() {
        let (r, colors) = row;
        ui.horizontal(|ui| {
            for (k, (c, a)) in colors.iter().enumerate() {
                let i = r * 21 + k;
                let rgb_ = rgb(c);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(rgb_[0], rgb_[1], rgb_[2], (a * 255.0) as u8),
                );
                if s.selected_swatch == Some((false, i)) {
                    ui.painter().rect_stroke(
                        rect,
                        0.0,
                        egui::Stroke::new(1.5, Color32::WHITE),
                        egui::StrokeKind::Inside,
                    );
                }
                let resp = resp.on_hover_text(c.as_str());
                if resp.clicked() {
                    s.selected_swatch = Some((false, i));
                    take_swatch(
                        s,
                        Paint {
                            alpha: *a,
                            ..Paint::solid(c)
                        },
                    );
                }
                resp.context_menu(|ui| {
                    if ui.button("Delete swatch").clicked() {
                        if let Some(c) = swatches::remove(&s.doc, false, i) {
                            edit = Some(("Delete Swatch", c));
                            s.selected_swatch = None;
                        }
                        ui.close();
                    }
                });
            }
        });
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (i, g) in sw.gradients.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(22.0, cell * 2.0), Sense::click());
            let painter = ui.painter_at(rect);
            let n = rect.width() as usize;
            for x in 0..n {
                let t = if g.radial {
                    // A radial swatch shows centre to edge from the middle out.
                    ((x as f64 + 0.5) / n as f64 * 2.0 - 1.0).abs()
                } else {
                    (x as f64 + 0.5) / n as f64
                };
                let col = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + x as f32, rect.top()),
                    egui::pos2(rect.left() + x as f32 + 1.0, rect.bottom()),
                );
                painter.rect_filled(col, 0.0, sample(g, t));
            }
            if s.selected_swatch == Some((true, i)) {
                painter.rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(1.5, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            }
            let resp = resp.on_hover_text(if g.radial {
                "Radial gradient"
            } else {
                "Linear gradient"
            });
            if resp.clicked() {
                s.selected_swatch = Some((true, i));
                let pick = crate::swatch_popup::Pick::Gradient(g.clone());
                if let Some(p) = crate::swatch_popup::fill_of(&pick) {
                    take_swatch(s, p);
                }
            }
            resp.context_menu(|ui| {
                if ui.button("Delete swatch").clicked() {
                    if let Some(c) = swatches::remove(&s.doc, true, i) {
                        edit = Some(("Delete Swatch", c));
                    }
                    ui.close();
                }
            });
        }
    });
    ui.add_space(4.0);
    let paint = target_paint(s);
    let can_add = paint.as_ref().is_some_and(can_keep);
    let label = if s.swatch_to_stroke {
        "Add current stroke color"
    } else {
        "Add current fill"
    };
    if ui
        .add_enabled(can_add, egui::Button::new(label))
        .on_hover_text("Keep the color as a swatch in this document")
        .clicked()
        && let Some(p) = &paint
    {
        edit = Some(("Add Swatch", keep(s, p)));
    }
    if let Some((label, c)) = edit
        && let Err(e) = s.edit(label, c)
    {
        eprintln!("{label}: {e}");
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Color panel's buttons as legacy 5.5's: Swap colors, Black and white (the stroke back on
    /// after No color), weight kept.
    #[test]
    fn swap_and_black_and_white() {
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        s.stroke = Some(Pen {
            weight: 3.0,
            ..default_pen()
        });
        s.fill = Some(Paint::solid("#FF0000"));
        swap_colors(&mut s);
        assert_eq!(s.stroke.as_ref().unwrap().paint.color, "#FF0000");
        assert_eq!(s.stroke.as_ref().unwrap().weight, 3.0);
        assert_eq!(s.fill.as_ref().unwrap().color, "#000000");
        black_and_white(&mut s);
        assert_eq!(s.stroke.as_ref().unwrap().paint.color, "#000000");
        assert_eq!(s.fill.as_ref().unwrap().color, "#FFFFFF");
        // No color on the stroke, then Black and white: a black stroke again.
        s.stroke = None;
        black_and_white(&mut s);
        assert_eq!(s.stroke.as_ref().map(|p| p.weight), Some(1.0));
    }

    /// Swatches with Stroke chosen: solids and gradients keep the stroke's weight and style; off, a
    /// swatch does nothing and a colour brings them back.
    #[test]
    fn swatches_for_the_stroke() {
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        let dashes = ide_geom::xfl::PenStyle::from_jsfl("dashed", |k| {
            Some(if k == "dash1" { "8" } else { "5" }.into())
        });
        let dashed = Pen {
            weight: 4.0,
            caps: Some("square".into()),
            joints: Some("miter".into()),
            style: dashes,
            ..default_pen()
        };
        let like = |s: &Session, paint: &Paint| {
            assert_eq!(
                s.stroke,
                Some(Pen {
                    paint: paint.clone(),
                    ..dashed.clone()
                })
            );
        };
        s.stroke = Some(dashed.clone());
        s.fill = Some(Paint::solid("#FF0000"));
        s.swatch_to_stroke = true;
        let blue = Paint::solid("#0000FF");
        take_swatch(&mut s, blue.clone());
        like(&s, &blue);
        let g = crate::swatch_popup::fill_of(&crate::swatch_popup::Pick::Gradient(
            GradientPaint::two(true, "#FF0000", "#000000"),
        ))
        .unwrap();
        take_swatch(&mut s, g.clone());
        like(&s, &g);
        assert_eq!(s.fill, Some(Paint::solid("#FF0000")));
        set_target_paint(&mut s, true, None);
        take_swatch(&mut s, blue.clone());
        assert_eq!(s.stroke, None);
        set_target_paint(&mut s, true, Some(blue.clone()));
        like(&s, &blue);
    }

    #[test]
    fn samples_between_stops() {
        let g = GradientPaint::two(false, "#000000", "#FFFFFF");
        assert_eq!(sample(&g, 0.0), Color32::from_rgb(0, 0, 0));
        assert_eq!(sample(&g, 1.0), Color32::from_rgb(255, 255, 255));
        assert_eq!(sample(&g, 0.5), Color32::from_rgb(128, 128, 128));
        // Linear RGB: half way in linear light.
        let l = GradientPaint {
            linear_rgb: true,
            ..g
        };
        assert_eq!(sample(&l, 0.5), Color32::from_rgb(188, 188, 188));
    }
}
