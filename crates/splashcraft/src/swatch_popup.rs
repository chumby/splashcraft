//! Legacy 5.5's colour swatch button and its pop-up, used for every colour button: the Tools
//! panel's stroke and fill, Properties, filters, Tint, Stage.
//!
//! The pop-up, below the button:
//! - a header: a chip and the hex of the colour under the pointer (the current colour until
//!   the pointer moves), Alpha:% (fill, stroke, text, filters, Tint), No Color (fill and
//!   stroke only) and the colour wheel (here: the Color panel's picker, with OK and Cancel);
//! - the document's swatches, 21 to a row as the Swatches panel has them, the current colour
//!   framed in white; then the gradients (fill and stroke only).
//!
//! As in legacy 5.5, the pointer samples the screen wherever it is: a click anywhere (a swatch, a
//! panel, the stage) or Escape picks the colour under it and closes the pop-up, and the click does
//! nothing else. The hex field and Alpha apply on Return; Alpha applies with the colour shown when
//! it was clicked.

use std::sync::Arc;

use egui::{Color32, Id, Rect, Response, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use ide_command::swatches::{self, Swatches};
use ide_geom::xfl::GradientPaint;

/// What a pop-up offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kind {
    pub alpha: bool,
    pub no_color: bool,
    pub gradients: bool,
}

/// Fill and stroke: everything.
pub(crate) const FILL: Kind = Kind {
    alpha: true,
    no_color: true,
    gradients: true,
};
/// Text colour, filter colours, Tint: Alpha, no No Color, no gradients.
pub(crate) const ALPHA: Kind = Kind {
    alpha: true,
    no_color: false,
    gradients: false,
};
/// Stage colour and the like: colours only.
pub(crate) const PLAIN: Kind = Kind {
    alpha: false,
    no_color: false,
    gradients: false,
};

/// What the button shows.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Face<'a> {
    None,
    Solid(&'a str, f64),
    Gradient(&'a GradientPaint),
    Bitmap,
}

/// What was picked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pick {
    None,
    /// `#RRGGBB` and alpha (0–1; 1 when the pop-up has no Alpha).
    Solid(String, f64),
    Gradient(GradientPaint),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Hex,
    Alpha,
}

/// The screenshot tag of a pop-up's sampling shot.
struct ShotTag(Id);

#[derive(Clone, Default)]
struct State {
    open: bool,
    /// The frame it opened in (its click is the one that opened it).
    opened: u64,
    /// The current colour when it opened.
    current: Option<([u8; 3], f64)>,
    /// Alpha:% as shown (0–100).
    alpha: f64,
    edit: Option<Edit>,
    /// The field just opened: its text is selected.
    fresh: bool,
    text: String,
    /// The colour shown when Alpha was clicked.
    frozen: Option<[u8; 3]>,
    shot: Option<Arc<egui::ColorImage>>,
    /// The colour wheel's picker and its colour.
    wheel: Option<(String, f64)>,
}

pub(crate) fn rgb(hex: &str) -> [u8; 3] {
    let v =
        u32::from_str_radix(hex.trim_start_matches('#').trim_start_matches("0x"), 16).unwrap_or(0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

pub(crate) fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// The hex field's text as a colour: six hex digits, `#` optional (`123456` as legacy 5.5 takes
/// it).
pub(crate) fn parse_hex(t: &str) -> Option<[u8; 3]> {
    let t = t.trim().trim_start_matches('#');
    (t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit())).then(|| rgb(t))
}

/// Alpha:%'s text as 0–100.
fn parse_alpha(t: &str) -> Option<f64> {
    let v: f64 = t.trim().trim_end_matches('%').trim().parse().ok()?;
    Some(v.round().clamp(0.0, 100.0))
}

fn checker(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 0.0, Color32::WHITE);
    let n = 4.0;
    let mut y = r.top();
    let mut row = 0;
    while y < r.bottom() {
        let mut x = r.left() + if row % 2 == 0 { 0.0 } else { n };
        while x < r.right() {
            let c = Rect::from_min_max(
                pos2(x, y),
                pos2((x + n).min(r.right()), (y + n).min(r.bottom())),
            );
            p.rect_filled(c, 0.0, Color32::from_gray(204));
            x += 2.0 * n;
        }
        y += n;
        row += 1;
    }
}

/// Paints `face` in `r`.
fn paint_face(ui: &egui::Ui, r: Rect, face: Face<'_>) {
    let p = ui.painter_at(r);
    let inner = r.shrink(1.0);
    match face {
        Face::None => {
            p.rect_filled(inner, 0.0, Color32::WHITE);
            p.line_segment(
                [inner.left_bottom(), inner.right_top()],
                Stroke::new(1.5, Color32::from_rgb(220, 0, 0)),
            );
        }
        Face::Solid(c, a) => {
            let c = rgb(c);
            if a < 1.0 {
                checker(&p, inner);
            }
            p.rect_filled(
                inner,
                0.0,
                Color32::from_rgba_unmultiplied(
                    c[0],
                    c[1],
                    c[2],
                    (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                ),
            );
        }
        Face::Gradient(g) => {
            let n = inner.width().max(1.0) as usize;
            for i in 0..n {
                let x = inner.left() + i as f32;
                let t = (i as f64 + 0.5) / n as f64;
                let t = if g.radial { (t * 2.0 - 1.0).abs() } else { t };
                p.rect_filled(
                    Rect::from_min_max(pos2(x, inner.top()), pos2(x + 1.0, inner.bottom())),
                    0.0,
                    crate::color::sample_gradient(g, t),
                );
            }
        }
        Face::Bitmap => {
            checker(&p, inner);
        }
    }
    p.rect_stroke(
        r,
        0.0,
        Stroke::new(1.0, Color32::from_gray(90)),
        StrokeKind::Inside,
    );
}

/// A focused field for the hex or Alpha text; `fresh`: select all of it (as legacy 5.5 opens them).
fn field(ui: &mut egui::Ui, text: &mut String, w: f32, fresh: &mut bool) -> Response {
    let mut out = egui::TextEdit::singleline(text).desired_width(w).show(ui);
    if std::mem::take(fresh) {
        out.response.response.request_focus();
        out.state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            )));
        out.state.store(ui.ctx(), out.response.response.id);
    }
    out.response.response
}

/// The colour of the screenshot's pixel under `pos` (points).
fn sample(ctx: &egui::Context, shot: &egui::ColorImage, pos: egui::Pos2) -> Option<[u8; 3]> {
    let ppp = ctx.pixels_per_point();
    let (x, y) = ((pos.x * ppp) as i64, (pos.y * ppp) as i64);
    let [w, h] = shot.size;
    if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
        return None;
    }
    let c = shot.pixels[y as usize * w + x as usize];
    Some([c.r(), c.g(), c.b()])
}

/// A swatch button of `size` showing `face`; a click opens the pop-up. `doc` gives the swatches
/// (legacy 5.5's default palette without one). Returns the button and what was picked.
pub(crate) fn button(
    ui: &mut egui::Ui,
    face: Face<'_>,
    kind: Kind,
    doc: Option<&ide_model::Document>,
    size: Vec2,
) -> (Response, Option<Pick>) {
    // A gradient has no Alpha of its own.
    let kind = Kind {
        alpha: kind.alpha && !matches!(face, Face::Gradient(_)),
        ..kind
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        paint_face(ui, rect, face);
        if resp.hovered() && ui.is_enabled() {
            ui.painter().rect_stroke(
                rect.expand(1.0),
                0.0,
                ui.visuals().widgets.hovered.bg_stroke,
                StrokeKind::Inside,
            );
        }
    }
    let id = resp.id.with("swatch-popup");
    let ctx = ui.ctx().clone();
    let mut st: State = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let frame = ctx.cumulative_frame_nr();
    if resp.clicked() && !st.open {
        let (cur, a) = match face {
            Face::Solid(c, a) => (Some(rgb(c)), a),
            _ => (None, 1.0),
        };
        st = State {
            open: true,
            opened: frame,
            current: cur.map(|c| (c, a)),
            alpha: (a * 100.0).round(),
            ..Default::default()
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
            ShotTag(id),
        )));
    }
    let mut pick = None;
    if st.open {
        let sw = doc.map_or_else(swatches::defaults, swatches::of);
        pick = popup(&ctx, id, &mut st, rect, kind, &sw, frame);
        if pick.is_some() {
            st.open = false;
        }
    }
    if st.open {
        ctx.data_mut(|d| d.insert_temp(id, st));
    } else {
        ctx.data_mut(|d| d.remove::<State>(id));
    }
    (resp, pick)
}

const CELL: f32 = 15.0;
const COLS: usize = 21;

fn popup(
    ctx: &egui::Context,
    id: Id,
    st: &mut State,
    anchor: Rect,
    kind: Kind,
    sw: &Swatches,
    frame: u64,
) -> Option<Pick> {
    // The sampling shot, when it arrives.
    if st.shot.is_none() {
        st.shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot {
                    user_data, image, ..
                } => user_data
                    .data
                    .as_ref()
                    .and_then(|d| d.downcast_ref::<ShotTag>())
                    .filter(|t| t.0 == id)
                    .map(|_| Arc::clone(image)),
                _ => None,
            })
        });
    }
    let busy = st.edit.is_some() || st.wheel.is_some();
    let alpha_of = |st: &State| if kind.alpha { st.alpha / 100.0 } else { 1.0 };
    let mut pick = None;
    // A blocker over everything: clicks outside the pop-up only pick a colour.
    let screen = ctx.content_rect();
    let blocker = egui::Area::new(id.with("blocker"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_response(screen.size(), Sense::click())
        })
        .inner;
    let pointer = ctx.pointer_hover_pos();
    // The colour under the pointer: a swatch exactly, elsewhere the shot's pixel.
    let mut hovered: Option<[u8; 3]> = None;
    let grid_w = CELL * COLS as f32 + 1.0;
    let area = egui::Area::new(id.with("popup"))
        .order(egui::Order::Tooltip)
        .fixed_pos(anchor.left_bottom() + vec2(0.0, 2.0))
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(grid_w);
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                // Swatches first (their hover sets the header).
                let (head, _) = ui.allocate_exact_size(vec2(grid_w, 22.0), Sense::hover());
                if let Some((c, a)) = &mut st.wheel {
                    let mut done = None;
                    crate::color_picker::picker(ui, id.with("wheel"), c, a);
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            done = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            done = Some(false);
                        }
                    });
                    match done {
                        Some(true) => {
                            let a = if kind.alpha { *a } else { 1.0 };
                            pick = Some(Pick::Solid(c.to_ascii_uppercase(), a));
                        }
                        Some(false) => st.wheel = None,
                        None => {}
                    }
                } else {
                    let cur = st.current.map(|(c, _)| c);
                    let (grid, gresp) = {
                        let rows = sw.solids.len().div_ceil(COLS);
                        let mut h = CELL * rows as f32 + 1.0;
                        let grads = if kind.gradients {
                            sw.gradients.len()
                        } else {
                            0
                        };
                        if grads > 0 {
                            h += CELL * (grads.div_ceil(COLS)) as f32 + 2.0;
                        }
                        ui.allocate_exact_size(vec2(grid_w, h), Sense::click())
                    };
                    let p = ui.painter_at(grid);
                    p.rect_filled(grid, 0.0, Color32::BLACK);
                    let cell_at = |i: usize, top: f32| {
                        let (r, c) = (i / COLS, i % COLS);
                        Rect::from_min_size(
                            pos2(
                                grid.left() + 1.0 + c as f32 * CELL,
                                top + 1.0 + r as f32 * CELL,
                            ),
                            Vec2::splat(CELL - 1.0),
                        )
                    };
                    let mut hit: Option<Pick> = None;
                    let mut frame_rect = None;
                    for (i, (c, a)) in sw.solids.iter().enumerate() {
                        let r = cell_at(i, grid.top());
                        let v = rgb(c);
                        p.rect_filled(r, 0.0, Color32::from_rgb(v[0], v[1], v[2]));
                        if cur == Some(v) && frame_rect.is_none() {
                            frame_rect = Some(r);
                        }
                        if pointer.is_some_and(|q| r.expand(0.5).contains(q)) {
                            hovered = Some(v);
                            let a = if kind.alpha && *a < 1.0 {
                                *a
                            } else {
                                alpha_of(st)
                            };
                            hit = Some(Pick::Solid(hex(v), a));
                        }
                    }
                    if kind.gradients {
                        let top = grid.top() + CELL * sw.solids.len().div_ceil(COLS) as f32 + 1.0;
                        for (i, g) in sw.gradients.iter().enumerate() {
                            let r = cell_at(i, top);
                            paint_face(ui, r.expand(0.5), Face::Gradient(g));
                            if pointer.is_some_and(|q| r.expand(0.5).contains(q)) {
                                hit = Some(Pick::Gradient(g.clone()));
                            }
                        }
                    }
                    if let Some(r) = frame_rect {
                        p.rect_stroke(
                            r,
                            0.0,
                            Stroke::new(1.0, Color32::WHITE),
                            StrokeKind::Outside,
                        );
                    }
                    if gresp.clicked()
                        && let Some(h) = hit
                    {
                        pick = Some(h);
                    }
                }
                // The header.
                let shown: Option<[u8; 3]> = match st.edit {
                    Some(Edit::Hex) => parse_hex(&st.text).or(st.current.map(|c| c.0)),
                    Some(Edit::Alpha) => st.frozen,
                    None => hovered
                        .or_else(|| {
                            pointer.and_then(|q| st.shot.as_ref().and_then(|s| sample(ctx, s, q)))
                        })
                        .or(st.current.map(|c| c.0)),
                };
                let mut hu = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(head)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                let (chip, _) = hu.allocate_exact_size(vec2(38.0, 18.0), Sense::hover());
                match shown {
                    Some(c) => paint_face(&hu, chip, Face::Solid(&hex(c), alpha_of(st))),
                    None => paint_face(&hu, chip, Face::None),
                }
                let link = |ui: &mut egui::Ui, t: &str| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(t)
                                .color(ui.visuals().hyperlink_color)
                                .underline(),
                        )
                        .sense(Sense::click()),
                    )
                };
                if st.edit == Some(Edit::Hex) {
                    let r = field(&mut hu, &mut st.text, 64.0, &mut st.fresh);
                    if r.lost_focus() {
                        if hu.input(|i| i.key_pressed(egui::Key::Enter))
                            && let Some(c) = parse_hex(&st.text)
                        {
                            pick = Some(Pick::Solid(hex(c), alpha_of(st)));
                        } else {
                            st.edit = None;
                        }
                    }
                } else if link(&mut hu, &shown.map_or(String::new(), hex)).clicked() {
                    st.edit = Some(Edit::Hex);
                    st.fresh = true;
                    st.text = st.current.map_or(String::new(), |c| hex(c.0));
                }
                hu.with_layout(egui::Layout::right_to_left(egui::Align::Center), |hu| {
                    if crate::icons::small_button(hu, crate::icons::Icon::ColorWheel, false, true)
                        .on_hover_text("Color picker")
                        .clicked()
                    {
                        let c = shown.or(st.current.map(|c| c.0)).unwrap_or([0, 0, 0]);
                        st.wheel = Some((hex(c), alpha_of(st)));
                    }
                    if kind.no_color
                        && crate::icons::small_button(hu, crate::icons::Icon::NoColor, false, true)
                            .on_hover_text("No Color")
                            .clicked()
                    {
                        pick = Some(Pick::None);
                    }
                    if kind.alpha {
                        if st.edit == Some(Edit::Alpha) {
                            let r = field(hu, &mut st.text, 30.0, &mut st.fresh);
                            if r.lost_focus() {
                                if hu.input(|i| i.key_pressed(egui::Key::Enter))
                                    && let Some(a) = parse_alpha(&st.text)
                                {
                                    st.alpha = a;
                                    if let Some(c) = st.frozen {
                                        pick = Some(Pick::Solid(hex(c), a / 100.0));
                                    }
                                }
                                st.edit = None;
                            }
                        } else if link(hu, &format!("{}", st.alpha)).clicked() {
                            st.edit = Some(Edit::Alpha);
                            st.fresh = true;
                            st.text = format!("{}", st.alpha);
                            st.frozen = shown;
                        }
                        hu.label("Alpha:%");
                    }
                });
            });
        });
    crate::modal::take_keys(ctx);
    if pick.is_some() || frame == st.opened {
        return pick;
    }
    // A click outside, or Escape, picks the colour under the pointer.
    let escape = !busy
        && st.edit.is_none()
        && st.wheel.is_none()
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if blocker.clicked() || blocker.secondary_clicked() || escape {
        // A click lands outside the pop-up; Escape takes a swatch under the pointer too.
        let q = pointer.filter(|q| escape || !area.response.rect.contains(*q));
        let c = if escape { hovered } else { None }
            .or_else(|| q.and_then(|q| st.shot.as_ref().and_then(|s| sample(ctx, s, q))));
        return Some(match c {
            Some(c) => Pick::Solid(hex(c), alpha_of(st)),
            // Off the window: nothing to sample, the colour stays.
            None => match st.current {
                Some((c, a)) => Pick::Solid(hex(c), if kind.alpha { a } else { 1.0 }),
                None => return close(st),
            },
        });
    }
    None
}

/// Closes without a pick.
fn close(st: &mut State) -> Option<Pick> {
    st.open = false;
    None
}

/// A swatch button for an RGB colour, sized as egui's colour buttons: `c` takes the colour
/// picked (the response is marked changed). `kind`'s Alpha is shown but not kept.
pub(crate) fn rgb_button(
    ui: &mut egui::Ui,
    c: &mut [u8; 3],
    kind: Kind,
    doc: Option<&ide_model::Document>,
) -> Response {
    let size = ui.spacing().interact_size;
    let (mut r, pick) = button(ui, Face::Solid(&hex(*c), 1.0), kind, doc, size);
    if let Some(Pick::Solid(h, _)) = pick {
        let n = rgb(&h);
        if n != *c {
            *c = n;
            r.mark_changed();
        }
    }
    r
}

/// A swatch button for `#RRGGBB` and its alpha (0–1): both take what is picked (the response
/// is marked changed).
pub(crate) fn hex_button(
    ui: &mut egui::Ui,
    color: &mut String,
    alpha: &mut f64,
    doc: Option<&ide_model::Document>,
) -> Response {
    let size = ui.spacing().interact_size;
    let (mut r, pick) = button(ui, Face::Solid(color, *alpha), ALPHA, doc, size);
    if let Some(Pick::Solid(h, a)) = pick
        && (!h.eq_ignore_ascii_case(color) || a != *alpha)
    {
        *color = h;
        *alpha = a;
        r.mark_changed();
    }
    r
}

/// The face of a fill (or a stroke's paint).
pub(crate) fn face_of(p: Option<&ide_geom::xfl::Paint>) -> Face<'_> {
    use ide_geom::xfl::Pattern;
    match p {
        None => Face::None,
        Some(p) => match &p.pattern {
            None => Face::Solid(&p.color, p.alpha),
            Some(Pattern::Gradient(g)) => Face::Gradient(g),
            Some(_) => Face::Bitmap,
        },
    }
}

/// A fill as `pick` makes it.
pub(crate) fn fill_of(pick: &Pick) -> Option<ide_geom::xfl::Paint> {
    use ide_geom::xfl::{Paint, Pattern};
    match pick {
        Pick::None => None,
        Pick::Solid(c, a) => Some(Paint {
            alpha: *a,
            ..Paint::solid(c)
        }),
        Pick::Gradient(g) => {
            let first = g
                .stops
                .first()
                .cloned()
                .unwrap_or((0.0, "#000000".into(), 1.0));
            Some(Paint {
                pattern: Some(Pattern::Gradient(g.clone())),
                alpha: first.2,
                ..Paint::solid(&first.1)
            })
        }
    }
}

/// A stroke as `pick` makes it from `old`: its weight and style kept, 1 px solid when there
/// was none.
pub(crate) fn stroke_of(
    pick: &Pick,
    old: Option<&ide_geom::xfl::Pen>,
) -> Option<ide_geom::xfl::Pen> {
    let paint = fill_of(pick)?;
    Some(match old {
        Some(p) => ide_geom::xfl::Pen { paint, ..p.clone() },
        None => ide_geom::xfl::Pen {
            paint,
            weight: 1.0,
            caps: None,
            joints: None,
            style: None,
            more: Default::default(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_field_as_legacy() {
        assert_eq!(parse_hex("123456"), Some([0x12, 0x34, 0x56]));
        assert_eq!(parse_hex("#ff0000"), Some([255, 0, 0]));
        assert_eq!(parse_hex("12345"), None);
        assert_eq!(parse_hex("zz0000"), None);
        assert_eq!(parse_alpha("50"), Some(50.0));
        assert_eq!(parse_alpha("150"), Some(100.0));
        assert_eq!(parse_alpha("x"), None);
    }

    #[test]
    fn picks_make_fills_and_strokes() {
        use ide_geom::xfl::{Paint, Pen};
        let red = Pick::Solid("#FF0000".into(), 0.5);
        let f = fill_of(&red).unwrap();
        assert_eq!(
            (f.color.as_str(), f.alpha, f.pattern.is_none()),
            ("#FF0000", 0.5, true)
        );
        assert_eq!(fill_of(&Pick::None), None);
        let old = Pen {
            paint: Paint::solid("#000000"),
            weight: 4.0,
            caps: Some("square".into()),
            joints: None,
            style: None,
            more: Default::default(),
        };
        let p = stroke_of(&red, Some(&old)).unwrap();
        assert_eq!((p.paint.color.as_str(), p.weight), ("#FF0000", 4.0));
        assert_eq!(p.caps.as_deref(), Some("square"));
        assert_eq!(stroke_of(&red, None).unwrap().weight, 1.0);
        assert_eq!(stroke_of(&Pick::None, Some(&old)), None);
    }
}
