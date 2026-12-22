//! The Tools panel and the options of each tool.

use crate::*;

pub(crate) struct ToolEntry {
    pub(crate) icon: icons::Icon,
    pub(crate) tool: session::Tool,
    pub(crate) tip: &'static str,
}

pub(crate) const fn te(icon: icons::Icon, tool: session::Tool, tip: &'static str) -> ToolEntry {
    ToolEntry { icon, tool, tip }
}

/// The Tools panel as legacy 5.5 lays it out: sections (divided by lines) of tool groups; a group's
/// members share one button and its flyout.
/// A row of tool buttons' height (a 24-point button and 1 between rows).
pub(crate) const TOOL_ROW: f32 = 25.0;

/// The docked Tools panel's width for `cols` columns of buttons: legacy 5.5's narrow column for
/// one, else room for each 28-point column and the margins: the width inside that
/// [`App::tool_buttons`] needs for them (20 + 28 per column) and the pane's own frame (about 14: a
/// pane pinned to 76 had 62.4 inside, one column, so a panel short of room flipped between one and
/// two columns).
pub(crate) fn tools_width(cols: usize) -> f32 {
    if cols <= 1 {
        36.0
    } else {
        20.0 + 28.0 * cols as f32 + 14.0
    }
}

pub(crate) const TOOL_SECTIONS: &[&[&[ToolEntry]]] = {
    use icons::Icon as I;
    use session::Tool as T;
    &[
        &[
            &[te(I::Selection, T::Selection, "Selection Tool (V)")],
            &[te(
                I::Subselection,
                T::Subselection,
                "Subselection Tool (A)",
            )],
            &[
                te(
                    I::FreeTransform,
                    T::FreeTransform,
                    "Free Transform Tool (Q)",
                ),
                te(
                    I::GradientTransform,
                    T::GradientTransform,
                    "Gradient Transform Tool (F)",
                ),
            ],
            &[
                te(I::Rotation3D, T::Rotation3D, "3D Rotation Tool (W)"),
                te(
                    I::Translation3D,
                    T::Translation3D,
                    "3D Translation Tool (G)",
                ),
            ],
            &[te(I::Lasso, T::Lasso, "Lasso Tool (L)")],
        ],
        &[
            &[
                te(I::Pen, T::Pen, "Pen Tool (P)"),
                te(I::AddAnchor, T::AddAnchor, "Add Anchor Point Tool (=)"),
                te(
                    I::DeleteAnchor,
                    T::DeleteAnchor,
                    "Delete Anchor Point Tool (-)",
                ),
                te(
                    I::ConvertAnchor,
                    T::ConvertAnchor,
                    "Convert Anchor Point Tool (C)",
                ),
            ],
            &[te(I::Text, T::Text, "Text Tool (T)")],
            &[te(I::Line, T::Line, "Line Tool (N)")],
            &[
                te(I::Rectangle, T::Rectangle, "Rectangle Tool (R)"),
                te(I::Oval, T::Oval, "Oval Tool (O)"),
                te(
                    I::RectanglePrimitive,
                    T::RectanglePrimitive,
                    "Rectangle Primitive Tool (R)",
                ),
                te(
                    I::OvalPrimitive,
                    T::OvalPrimitive,
                    "Oval Primitive Tool (O)",
                ),
                te(I::PolyStar, T::PolyStar, "PolyStar Tool"),
            ],
            &[te(I::Pencil, T::Pencil, "Pencil Tool (Y)")],
            &[
                te(I::Brush, T::Brush, "Brush Tool (B)"),
                te(I::SprayBrush, T::SprayBrush, "Spray Brush Tool (B)"),
            ],
            &[te(I::Deco, T::Deco, "Deco Tool (U)")],
        ],
        &[
            &[
                te(I::Bone, T::Bone, "Bone Tool (M)"),
                te(I::Bind, T::Bind, "Bind Tool (M)"),
            ],
            &[
                te(I::PaintBucket, T::PaintBucket, "Paint Bucket Tool (K)"),
                te(I::InkBottle, T::InkBottle, "Ink Bottle Tool (S)"),
            ],
            &[te(I::Eyedropper, T::Eyedropper, "Eyedropper Tool (I)")],
            &[te(I::Eraser, T::Eraser, "Eraser Tool (E)")],
        ],
        &[
            &[te(I::Hand, T::Hand, "Hand Tool (H)")],
            &[te(I::Zoom, T::Zoom, "Zoom Tool (Z)")],
        ],
    ]
};

/// An extensible tool's TOOL SETTINGS ▸ Options... in the Properties panel and its Tool Settings
/// dialog, from its options file's properties; a change goes to the tool (`notifySettingsChanged`).
pub(crate) fn ext_tool_options(ui: &mut egui::Ui, t: &mut ext_tools::ExtTool) {
    use ide_jsfl::tool::{OptionKind, OptionValue};
    use tool_settings::{Field, Value};
    let id = egui::Id::new(("ext tool settings", t.config.name.clone()));
    if !t.options.is_empty() && tool_settings::section(ui) {
        let rows = t
            .options
            .iter()
            .map(|(o, v)| {
                let f = match (&o.kind, v) {
                    (OptionKind::Strings(list), OptionValue::Text(cur)) => Field::Choice(
                        list.clone(),
                        list.iter().position(|x| x == cur).unwrap_or(0),
                    ),
                    (OptionKind::Number { min, max, whole }, OptionValue::Number(n)) => {
                        Field::number(*n, *min, *max, *whole)
                    }
                    (_, OptionValue::Bool(b)) => Field::Check(*b),
                    (_, OptionValue::Number(n)) => Field::Text(n.to_string()),
                    (_, OptionValue::Text(x)) => Field::Text(x.clone()),
                };
                (o.label.clone(), f)
            })
            .collect();
        tool_settings::open(ui.ctx(), id, rows);
    }
    if let Some(values) = tool_settings::show(ui.ctx(), id) {
        for (i, v) in values.into_iter().enumerate() {
            let Some((o, old)) = t.options.get(i) else {
                continue;
            };
            let new = match (v, &o.kind) {
                (Value::Choice(j), OptionKind::Strings(list)) => {
                    OptionValue::Text(list.get(j).cloned().unwrap_or_default())
                }
                (Value::Number(n), _) => OptionValue::Number(n),
                (Value::Check(b), _) => OptionValue::Bool(b),
                (Value::Text(x), _) => OptionValue::Text(x),
                _ => continue,
            };
            if new != *old {
                t.set_option(i, new);
            }
        }
    }
    if let Some(e) = &t.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
}

/// The toolbar's stroke and fill colours: a swatch each, whose pop-up picks a colour, a
/// gradient or none; then Black and White and Swap Colors. Returns whether to open the Color
/// panel (never now: gradients are picked in the pop-up).
pub(crate) fn swatches(ui: &mut egui::Ui, s: &mut session::Session) -> bool {
    use swatch_popup::{FILL, button, face_of, fill_of, stroke_of};
    let marker = |ui: &mut egui::Ui, icon: icons::Icon, tip: &str| {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::hover());
        icons::paint(ui.painter(), r, icon, true);
        resp.on_hover_text(tip);
    };
    // As legacy 5.5's single column: the marker, then the swatch (about a tool button wide) whose
    // pop-up picks a colour, a gradient or No Color.
    let size = egui::vec2(26.0, 14.0);
    marker(ui, icons::Icon::StrokeColor, "Stroke color");
    let (r, pick) = button(
        ui,
        face_of(s.stroke.as_ref().map(|p| &p.paint)),
        FILL,
        Some(&s.doc),
        size,
    );
    r.on_hover_text("Stroke Color");
    if let Some(p) = pick {
        s.set_stroke(stroke_of(&p, s.stroke_like()));
    }
    marker(ui, icons::Icon::FillColor, "Fill color");
    let (r, pick) = button(ui, face_of(s.fill.as_ref()), FILL, Some(&s.doc), size);
    r.on_hover_text("Fill Color");
    if let Some(p) = pick {
        s.fill = fill_of(&p);
    }
    // Black and White; Swap Colors (as the Color panel's).
    ui.horizontal_wrapped(|ui| {
        if icons::button(ui, icons::Icon::BlackWhite, false, true, false)
            .on_hover_text("Black and white")
            .clicked()
        {
            color::black_and_white(s);
        }
        if icons::button(ui, icons::Icon::SwapColors, false, true, false)
            .on_hover_text("Swap colors")
            .clicked()
        {
            color::swap_colors(s);
        }
    });
    false
}

/// What a change of the toolbar's stroke from `before` to `after` does to a selected element's own
/// stroke `own`. A new colour only (a swatch, Swap Colors, Black and White) recolours it, its
/// weight and style kept, as legacy 5.5's Tools panel does; anything else gives it the toolbar's.
pub(crate) fn stroke_change(
    before: &Option<ide_geom::xfl::Pen>,
    after: &Option<ide_geom::xfl::Pen>,
    own: Option<ide_geom::xfl::Pen>,
) -> ide_command::restyle::Change<ide_geom::xfl::Pen> {
    use ide_command::restyle::Change;
    match (before, after, own) {
        (b, a, _) if b == a => Change::Keep,
        (Some(b), Some(a), Some(mut own))
            if ide_geom::xfl::Pen {
                paint: a.paint.clone(),
                ..b.clone()
            } == *a =>
        {
            own.paint = a.paint.clone();
            Change::Set(own)
        }
        (_, Some(a), _) => Change::Set(a.clone()),
        (_, None, _) => Change::Clear,
    }
}

/// A Tools panel mode popup: the current mode's initials, a menu of the modes.
pub(crate) fn mode_menu<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    tip: &str,
    mode: &mut T,
    modes: &[(T, &str)],
) {
    let current = modes
        .iter()
        .find(|(m, _)| m == mode)
        .map_or("?", |(_, n)| n);
    let short: String = current
        .split_whitespace()
        .last()
        .unwrap_or("")
        .chars()
        .take(3)
        .collect();
    ui.menu_button(short, |ui| {
        for &(m, name) in modes {
            if ui.selectable_label(*mode == m, name).clicked() {
                *mode = m;
                ui.close();
            }
        }
    })
    .response
    .on_hover_text(format!("{tip}: {current}"));
}

/// The options area of the Tools panel for the current tool (as in legacy 5.5): the Pencil's mode,
/// the Brush's and Eraser's sizes.
/// The Paint Bucket's Gap Size modifier: a button showing the current size that opens the list of
/// sizes (as legacy 5.5's pop-up).
pub(crate) fn gap_size_button(ui: &mut egui::Ui, s: &mut session::Session) {
    use ide_command::GapSize;
    const SIZES: [(GapSize, icons::Icon, &str); 4] = [
        (GapSize::None, icons::Icon::GapNone, "Don't Close Gaps"),
        (GapSize::Small, icons::Icon::GapSmall, "Close Small Gaps"),
        (GapSize::Medium, icons::Icon::GapMedium, "Close Medium Gaps"),
        (GapSize::Large, icons::Icon::GapLarge, "Close Large Gaps"),
    ];
    let (icon, name) = SIZES
        .iter()
        .find(|(g, _, _)| *g == s.gap_size)
        .map_or((icons::Icon::GapNone, ""), |(_, i, n)| (*i, *n));
    let button =
        icons::button(ui, icon, false, true, true).on_hover_text(format!("Gap Size: {name}"));
    egui::Popup::menu(&button).show(|ui| {
        for (g, icon, name) in SIZES {
            ui.horizontal(|ui| {
                icons::glyph(ui, icon, name);
                if ui.selectable_label(s.gap_size == g, name).clicked() {
                    s.gap_size = g;
                    ui.close();
                }
            });
        }
    });
}

/// Lock Fill (the Paint Bucket's and Brush's modifier).
pub(crate) fn lock_fill_button(ui: &mut egui::Ui, s: &mut session::Session) {
    if icons::button(ui, icons::Icon::LockFill, s.lock_fill, true, false)
        .on_hover_text("Lock Fill: a gradient or bitmap keeps its place across the areas painted")
        .clicked()
    {
        s.lock_fill = !s.lock_fill;
    }
}

pub(crate) fn tool_options(ui: &mut egui::Ui, s: &mut session::Session) {
    use session::{PencilMode, Tool};
    match s.tool {
        Tool::Rotation3D | Tool::Translation3D => {
            if icons::button(ui, icons::Icon::Rotation3D, s.three_d_global, true, false)
                .on_hover_text("Global Transform (D)")
                .clicked()
            {
                s.three_d_global = !s.three_d_global;
            }
        }
        Tool::FreeTransform => {
            // Legacy 5.5's order: Rotate and Skew, Scale, Distort, Envelope (one at a time).
            if icons::button(ui, icons::Icon::RotateSkew, s.ft_rotate, true, false)
                .on_hover_text("Rotate and Skew (corners rotate, sides skew)")
                .clicked()
            {
                s.ft_rotate = !s.ft_rotate;
                (s.ft_scale, s.distort, s.envelope) = (false, false, false);
            }
            if icons::button(ui, icons::Icon::ScaleOnly, s.ft_scale, true, false)
                .on_hover_text("Scale (every handle scales)")
                .clicked()
            {
                s.ft_scale = !s.ft_scale;
                (s.ft_rotate, s.distort, s.envelope) = (false, false, false);
            }
            if icons::button(ui, icons::Icon::Distort, s.distort, true, false)
                .on_hover_text("Distort (shapes: drag a corner or side)")
                .clicked()
            {
                s.distort = !s.distort;
                (s.envelope, s.ft_scale, s.ft_rotate) = (false, false, false);
            }
            if icons::button(ui, icons::Icon::Envelope, s.envelope, true, false)
                .on_hover_text("Envelope (shapes: drag the outline's points and handles)")
                .clicked()
            {
                s.envelope = !s.envelope;
                (s.distort, s.ft_scale, s.ft_rotate) = (false, false, false);
            }
        }
        Tool::Pencil => {
            for (m, icon, tip) in [
                (
                    PencilMode::Straighten,
                    icons::Icon::Straighten,
                    "Straighten",
                ),
                (PencilMode::Smooth, icons::Icon::Smooth, "Smooth"),
                (PencilMode::Ink, icons::Icon::Ink, "Ink"),
            ] {
                if icons::button(ui, icon, s.pencil_mode == m, true, false)
                    .on_hover_text(tip)
                    .clicked()
                {
                    s.pencil_mode = m;
                }
            }
        }
        Tool::Lasso => {
            // Legacy 5.5's order: Magic Wand, Magic Wand Settings, Polygon Mode.
            if icons::button(ui, icons::Icon::MagicWand, s.magic_wand, true, false)
                .on_hover_text("Magic Wand: click a broken-apart bitmap to select by colour")
                .clicked()
            {
                s.magic_wand = !s.magic_wand;
            }
            if icons::button(ui, icons::Icon::MagicWandSettings, false, true, false)
                .on_hover_text("Magic Wand Settings")
                .clicked()
            {
                s.wand_dialog = Some(s.wand);
            }
            if icons::button(ui, icons::Icon::LassoPolygon, s.lasso_polygon, true, false)
                .on_hover_text("Polygon Mode: click corners, double-click to close")
                .clicked()
            {
                s.lasso_polygon = !s.lasso_polygon;
            }
        }
        Tool::Zoom => {
            // Legacy 5.5's options: Enlarge, Reduce (Alt swaps them while held).
            for (reduce, icon, tip) in [
                (false, icons::Icon::ZoomEnlarge, "Enlarge"),
                (true, icons::Icon::ZoomReduce, "Reduce"),
            ] {
                if icons::button(ui, icon, s.zoom_reduce == reduce, true, false)
                    .on_hover_text(tip)
                    .clicked()
                {
                    s.zoom_reduce = reduce;
                }
            }
        }
        Tool::PaintBucket => {
            gap_size_button(ui, s);
            lock_fill_button(ui, s);
        }
        Tool::Brush | Tool::Eraser => {
            use ide_geom::ops::{BrushMode, EraseMode};
            if s.tool == Tool::Brush {
                let modes = [
                    (BrushMode::Normal, "Paint Normal"),
                    (BrushMode::Fills, "Paint Fills"),
                    (BrushMode::Behind, "Paint Behind"),
                    (BrushMode::Selection, "Paint Selection"),
                    (BrushMode::Inside, "Paint Inside"),
                ];
                mode_menu(ui, "Brush Mode", &mut s.brush_mode, &modes);
                lock_fill_button(ui, s);
                brush_tip_buttons(ui, s);
            } else {
                let modes = [
                    (EraseMode::Normal, "Erase Normal"),
                    (EraseMode::Fills, "Erase Fills"),
                    (EraseMode::Lines, "Erase Lines"),
                    (EraseMode::SelectedFills, "Erase Selected Fills"),
                    (EraseMode::Inside, "Erase Inside"),
                ];
                mode_menu(ui, "Eraser Mode", &mut s.eraser_mode, &modes);
                if icons::button(ui, icons::Icon::Faucet, s.faucet, true, false)
                    .on_hover_text("Faucet: click to delete a whole fill or line")
                    .clicked()
                {
                    s.faucet = !s.faucet;
                }
                eraser_tip_button(ui, s);
            }
        }
        _ => {}
    }
}

/// A tip (`shape`, `size` screen pixels) painted at `center`, at most `max` pixels across.
pub(crate) fn paint_tip(
    p: &egui::Painter,
    center: egui::Pos2,
    shape: ide_geom::ops::BrushShape,
    size: f64,
    max: f64,
    color: egui::Color32,
) {
    let k = (max / size).min(1.0);
    let pts: Vec<egui::Pos2> = shape
        .outline(size * k)
        .into_iter()
        .map(|(x, y)| center + egui::vec2(x as f32, y as f32))
        .collect();
    p.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
}

/// A Tools options button showing a tip, opening `items` (shape, size, name) as a column of painted
/// tips (legacy 5.5's Brush Size, Brush Shape and Eraser Shape pop-ups).
pub(crate) fn tip_button(
    ui: &mut egui::Ui,
    name: &str,
    current: (ide_geom::ops::BrushShape, f64),
    items: &[(ide_geom::ops::BrushShape, f64, String)],
) -> Option<(ide_geom::ops::BrushShape, f64)> {
    let (rect, button) = ui.allocate_exact_size(egui::vec2(26.0, 24.0), egui::Sense::click());
    let p = ui.painter();
    if button.hovered() {
        p.rect(
            rect.shrink(1.0),
            2.0,
            theme::Palette::current().hover,
            egui::Stroke::new(1.0, theme::Palette::current().hover_line),
            egui::StrokeKind::Inside,
        );
    }
    let ink = ui.visuals().text_color();
    paint_tip(p, rect.center(), current.0, current.1, 18.0, ink);
    let current_name = items
        .iter()
        .find(|i| (i.0, i.1) == current)
        .map_or(String::new(), |i| i.2.clone());
    let button = button.on_hover_text(format!("{name}: {current_name}"));
    let mut picked = None;
    egui::Popup::menu(&button).show(|ui| {
        for (shape, size, label) in items {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(56.0, 22.0), egui::Sense::click());
            let p = ui.painter();
            if resp.hovered() || (*shape, *size) == current {
                p.rect_filled(r, 2.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            paint_tip(p, r.center(), *shape, *size, 20.0, ink);
            if resp.on_hover_text(label).clicked() {
                picked = Some((*shape, *size));
                ui.close();
            }
        }
    });
    picked
}

/// The Brush's Brush Size and Brush Shape pop-ups.
pub(crate) fn brush_tip_buttons(ui: &mut egui::Ui, s: &mut session::Session) {
    use ide_geom::ops::BrushShape as B;
    let round = |px: &f64| (B::Round, *px, format!("{px} px"));
    let sizes: Vec<_> = session::BRUSH_SIZES.iter().map(round).collect();
    if let Some((_, px)) = tip_button(ui, "Brush Size", (B::Round, s.brush_size), &sizes) {
        s.brush_size = px;
    }
    let names = [
        "Round",
        "Tall Oval",
        "Wide Oval",
        "Square",
        "Tall Rectangle",
        "Wide Rectangle",
        "Steep Slant",
        "Slant",
        "Shallow Slant",
    ];
    let shapes: Vec<_> = B::ALL
        .iter()
        .zip(names)
        .map(|(b, n)| (*b, 16.0, n.to_owned()))
        .collect();
    if let Some((b, _)) = tip_button(ui, "Brush Shape", (s.brush_shape, 16.0), &shapes) {
        s.brush_shape = b;
    }
}

/// The Eraser's Eraser Shape pop-up: round and square, five sizes each.
pub(crate) fn eraser_tip_button(ui: &mut egui::Ui, s: &mut session::Session) {
    use ide_geom::ops::BrushShape as B;
    let items: Vec<_> = [(B::Round, "Round"), (B::Square, "Square")]
        .iter()
        .flat_map(|&(b, n)| {
            session::ERASER_SIZES
                .iter()
                .map(move |px| (b, *px, format!("{n}, {px} px")))
        })
        .collect();
    let current = (s.eraser_shape, s.eraser_size);
    if let Some((b, px)) = tip_button(ui, "Eraser Shape", current, &items) {
        s.eraser_shape = b;
        s.eraser_size = px;
    }
}

impl App {
    /// The Tools panel's contents: tools (in columns when the panel is wide), the extensible
    /// tools, the stroke and fill colours, Object Drawing and the tool's options. Returns
    /// whether a colour swatch asked for the Color panel.
    pub(crate) fn tools_pane(&mut self, ui: &mut egui::Ui) -> bool {
        // Wide (Developer's 47 px frame above the stage): one row, as legacy 5.5 lays it out;
        // otherwise columns. Decided by shape alone: stacked rows would grow the frame.
        let row = ui.available_width() > ui.available_height() * 3.0;
        let room = ui.available_height();
        let r = ui.scope(|ui| {
            if row {
                ui.horizontal(|ui| self.tools_body(ui, true)).inner
            } else {
                self.tools_body(ui, false)
            }
        });
        // The content's height with the margins around it, for [`dock::pin_widths`].
        let h = r.response.rect.height();
        self.tools_height = h.ceil() + 12.0;
        // Columns: the fewest whose rows fit the height there is (Animator's short frame
        // above the stage takes several), worked out from this frame's layout so the
        // choice doesn't flip back and forth.
        if !row {
            let rows = |c: usize| -> f32 {
                TOOL_SECTIONS
                    .iter()
                    .map(|sec| sec.len().div_ceil(c))
                    .sum::<usize>() as f32
            };
            let most = TOOL_SECTIONS.iter().map(|sec| sec.len()).max().unwrap_or(1);
            let colors = |c: usize| self.tools_color_h[usize::from(c >= 3)];
            let shown = self.tools_cols_shown;
            // All but the tool buttons, as measured at each column count tried (wrapped
            // options and colours take more rows when narrow); a count not tried yet is
            // estimated from this frame's, with its colour layout.
            let now = h - rows(shown) * TOOL_ROW;
            let tool = self.session.as_ref().map(|s| s.tool);
            if self.tools_rest_h.0 != tool {
                self.tools_rest_h = (tool, std::collections::BTreeMap::new());
            }
            self.tools_rest_h.1.insert(shown, now);
            let rest = |c: usize| {
                self.tools_rest_h
                    .1
                    .get(&c)
                    .copied()
                    .unwrap_or(now - colors(shown) + colors(c))
            };
            self.tools_cols = (1..=most)
                .find(|&c| rest(c) + rows(c) * TOOL_ROW <= room)
                .unwrap_or(most);
        }
        r.inner
    }

    /// The Tools panel's contents: tools, extensible tools, colours, options (in one row
    /// with `row`).
    pub(crate) fn tools_body(&mut self, ui: &mut egui::Ui, row: bool) -> bool {
        let mut open_color = false;
        self.tool_buttons(ui, row);
        if !self.stage.ext_tools.is_empty() {
            ui.separator();
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            use session::Tool;
            // Extensible tools (the Tools folder's scripts).
            for (k, et) in self.stage.ext_tools.iter_mut().enumerate().take(255) {
                let tool = Tool::Extensible(k as u8);
                let active = self.session.as_ref().map(|s| s.chosen_tool()) == Some(tool);
                // Its icon (setIcon), else two letters of its name.
                let button = match et.texture(ui.ctx()) {
                    Some(t) => {
                        let img = egui::Image::new(t).fit_to_exact_size(t.size_vec2());
                        ui.add(egui::Button::image(img).selected(active))
                    }
                    None => ui.selectable_label(active, et.label()),
                };
                if button.on_hover_text(et.title()).clicked()
                    && let Some(s) = &mut self.session
                {
                    s.tool = tool;
                }
            }
        });
        let Some(s) = &mut self.session else {
            return open_color;
        };
        ui.separator();
        // Three or more columns wide: stroke, fill and their buttons side by side (a short frame,
        // as Animator's); else stacked as legacy 5.5's column. Its height in each layout is kept
        // for working out the columns (see `tools_pane`).
        let across = !row && self.tools_cols_shown >= 3;
        let r = ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            ui.spacing_mut().interact_size = egui::vec2(20.0, 14.0);
            let open = if across {
                ui.horizontal(|ui| swatches(ui, s)).inner
            } else {
                swatches(ui, s)
            };
            if open {
                open_color = true;
            }
        });
        if !row {
            self.tools_color_h[usize::from(across)] = r.response.rect.height();
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            {
                use session::Tool as T;
                // Legacy 5.5's options area: Object Drawing for the drawing tools, Snap to Objects
                // for the Selection, Line, Pen and shape tools, Smooth and Straighten for the
                // Selection tool (with a selection).
                if matches!(
                    s.tool,
                    T::Line | T::Pencil | T::Pen | T::Brush | T::Rectangle | T::Oval | T::PolyStar
                ) && icons::button(
                    ui,
                    icons::Icon::ObjectDrawing,
                    s.object_drawing,
                    true,
                    false,
                )
                .on_hover_text("Object Drawing (J): shapes don't merge")
                .clicked()
                {
                    s.object_drawing = !s.object_drawing;
                }
                if matches!(
                    s.tool,
                    T::Selection | T::Line | T::Pen | T::Rectangle | T::Oval | T::PolyStar
                ) {
                    let on = ide_command::ViewSettings::of(&s.doc).objects_snap;
                    if icons::button(ui, icons::Icon::Snap, on, true, false)
                        .on_hover_text("Snap to Objects")
                        .clicked()
                    {
                        self.tool_cmds
                            .push(Command::ToggleView(ViewToggle::SnapToObjects));
                    }
                }
                if s.tool == T::Selection {
                    let some = !s.parts.is_empty() || !s.selection.is_empty();
                    for (icon, tip, op) in [
                        (icons::Icon::Smooth, "Smooth", ide_command::ShapeOp::Smooth),
                        (
                            icons::Icon::Straighten,
                            "Straighten",
                            ide_command::ShapeOp::Straighten,
                        ),
                    ] {
                        if icons::button(ui, icon, false, some, false)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.tool_cmds.push(Command::Shape(op));
                        }
                    }
                }
                tool_options(ui, s);
            }
        });
        open_color
    }

    /// The Tools panel's tool buttons, in legacy 5.5's order and sections, as many columns as fit.
    /// (A row of buttons is [`TOOL_ROW`] high; a column 28 wide.)
    /// A group shows its last pick, with a corner triangle; press and hold (or right-click)
    /// opens its flyout to pick another member.
    pub(crate) fn tool_buttons(&mut self, ui: &mut egui::Ui, one_row: bool) {
        // The slots as Customize Tools Panel… set them.
        let layout = tools_custom::resolve(&self.tool_layout);
        let groups: usize = layout.iter().map(Vec::len).sum();
        self.tool_picks.resize(groups, 0);
        // The tool chosen, not the one Command stands in with.
        let current = self.session.as_ref().map(|s| s.chosen_tool());
        let cols = if one_row {
            usize::MAX
        } else {
            // A floating window can't be narrower than egui's 96 px (70 px inside), so one
            // column is what that width holds; two from about 76 px.
            ((ui.available_width() - 20.0) / 28.0).floor().max(1.0) as usize
        };
        if !one_row {
            self.tools_cols_shown = cols;
        }
        let mut g = 0;
        let mut open = None;
        let mut pick = None;
        let mut zoom_hand_double: Option<session::Tool> = None;
        for (k, section) in layout.iter().enumerate() {
            if k > 0 {
                ui.separator();
            }
            for row in section.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(2.0, 1.0);
                    for group in row {
                        // A slot left empty: not drawn.
                        if group.is_empty() {
                            g += 1;
                            continue;
                        }
                        let shown = group
                            .iter()
                            .position(|e| Some(e.tool) == current)
                            .unwrap_or(self.tool_picks[g].min(group.len() - 1));
                        let e = group[shown];
                        let active = Some(e.tool) == current;
                        let r = icons::button(ui, e.icon, active, true, group.len() > 1)
                            .on_hover_text(e.tip);
                        if group.len() > 1 {
                            let held = r.is_pointer_button_down_on()
                                && ui.input(|i| {
                                    i.pointer
                                        .press_start_time()
                                        .is_some_and(|t| i.time - t > 0.4)
                                });
                            if r.is_pointer_button_down_on() {
                                ui.ctx().request_repaint();
                            }
                            if held || r.secondary_clicked() {
                                open = Some((g, r.rect.right_top()));
                            }
                        }
                        if r.clicked() && open.is_none() && self.tool_flyout.is_none() {
                            pick = Some((g, shown, e.tool));
                        }
                        if r.double_clicked()
                            && matches!(
                                e.tool,
                                session::Tool::Zoom | session::Tool::Hand | session::Tool::Eraser
                            )
                        {
                            zoom_hand_double = Some(e.tool);
                        }
                        g += 1;
                    }
                });
            }
        }
        if open.is_some() {
            self.tool_flyout = open;
        }
        if let Some((g, shown, tool)) = pick {
            self.tool_picks[g] = shown;
            if let Some(s) = &mut self.session {
                s.tool = tool;
            }
        }
        // The Zoom tool's icon double-clicked: 100%; the Hand tool's: the stage fitted in the
        // window (legacy 5.5).
        if let Some(t) = zoom_hand_double
            && let Some(s) = &mut self.session
        {
            if t == session::Tool::Zoom {
                s.zoom_to = Some(s.zoom_per);
            } else if t == session::Tool::Eraser {
                // Everything on the current frame's unlocked layers.
                if let Err(e) = s.erase_all() {
                    self.status = e;
                }
            } else {
                s.magnify = Some(s.frame_rect());
                s.fit_window = false;
            }
        }
        // The flyout: the group's tools with their names and keys.
        if let Some((fg, at)) = self.tool_flyout {
            let group = layout.iter().flat_map(|s| s.iter()).nth(fg);
            let mut chosen = None;
            let area = egui::Area::new(egui::Id::new("tool-flyout"))
                .order(egui::Order::Foreground)
                .fixed_pos(at + egui::vec2(2.0, 0.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        for (i, e) in group.cloned().unwrap_or_default().into_iter().enumerate() {
                            let r = ui
                                .horizontal(|ui| {
                                    let on = Some(e.tool) == current;
                                    let r = icons::button(ui, e.icon, on, true, false);
                                    let l =
                                        ui.add(egui::Label::new(e.tip).sense(egui::Sense::click()));
                                    r.clicked() || l.clicked()
                                })
                                .inner;
                            if r {
                                chosen = Some((i, e.tool));
                            }
                        }
                    });
                });
            if let Some((i, tool)) = chosen {
                self.tool_picks[fg] = i;
                if let Some(s) = &mut self.session {
                    s.tool = tool;
                }
                self.tool_flyout = None;
            } else if open.is_none()
                // (The right-click that opens it is elsewhere too.)
                && area.response.clicked_elsewhere()
                && !ui.input(|i| i.pointer.any_down())
            {
                self.tool_flyout = None;
            }
        }
    }
}
