//! Dialogs of the Edit, View, Modify and Timeline menus, and Document Settings.

use crate::*;

/// Edit Grid's spacing ("between 1.00 and 288.00 px").
pub(crate) const GRID_SPACING: range_field::Range = range_field::Range {
    min: 1.0,
    max: 288.0,
    decimals: 2,
    unit: "px",
};

/// The Layer Properties dialog's layer and values (legacy 5.5's: name, show, lock, type, outline
/// colour, view as outlines, height).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayerProps {
    pub(crate) layer: usize,
    pub(crate) name: String,
    pub(crate) visible: bool,
    pub(crate) locked: bool,
    pub(crate) kind: String,
    pub(crate) color: egui::Color32,
    pub(crate) outline: bool,
    pub(crate) height: u32,
}

impl LayerProps {
    pub(crate) fn of(l: &ide_model::Layer, layer: usize, layers: &[ide_model::Layer]) -> Self {
        let parent = l
            .parent_layer_index
            .and_then(|p| layers.get(p as usize))
            .and_then(|p| p.layer_type.clone());
        let kind = match (l.layer_type.as_deref(), parent.as_deref()) {
            (Some(t), _) => t.to_owned(),
            (None, Some("mask")) => "masked".into(),
            (None, Some("guide")) => "guided".into(),
            _ => "normal".into(),
        };
        let rgb = l
            .color
            .as_deref()
            .and_then(|c| c.strip_prefix('#'))
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .unwrap_or(0);
        let height = l
            .extra
            .attrs
            .iter()
            .find(|(k, _)| k == "heightMultiplier")
            .and_then(|(_, v)| v.parse::<u32>().ok())
            .unwrap_or(1)
            * 100;
        Self {
            layer,
            name: l.name.clone().unwrap_or_default(),
            visible: l.visible != Some(false),
            locked: l.locked == Some(true),
            kind,
            color: egui::Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
            outline: l.outline == Some(true),
            height,
        }
    }

    /// The properties that differ from `old`.
    pub(crate) fn changes(&self, old: &Self) -> Vec<ide_command::layers::Prop> {
        use ide_command::layers::Prop;
        let mut out = Vec::new();
        if self.name != old.name {
            out.push(Prop::Name(self.name.clone()));
        }
        if self.visible != old.visible {
            out.push(Prop::Visible(self.visible));
        }
        if self.locked != old.locked {
            out.push(Prop::Locked(self.locked));
        }
        if self.kind != old.kind {
            out.push(Prop::Type(self.kind.clone()));
        }
        if self.color != old.color {
            let c = self.color;
            out.push(Prop::Color(format!(
                "#{:02X}{:02X}{:02X}",
                c.r(),
                c.g(),
                c.b()
            )));
        }
        if self.outline != old.outline {
            out.push(Prop::Outline(self.outline));
        }
        if self.height != old.height {
            out.push(Prop::Height(self.height));
        }
        out
    }
}

impl App {
    /// Paste Properties Special… (a motion span's menu), as legacy 5.5's: the groups to paste, all
    /// ticked at first.
    pub(crate) fn paste_special_dialog(&mut self, ctx: &egui::Context) {
        if let Some(s) = &mut self.session
            && std::mem::take(&mut s.open_paste_special)
        {
            self.paste_special = Some([true; 6]);
        }
        let Some(ticks) = &mut self.paste_special else {
            return;
        };
        use ide_command::motion_span::Kind;
        const BOXES: [(&str, Kind); 6] = [
            ("Position", Kind::Position),
            ("Rotation", Kind::Rotation),
            ("Scale", Kind::Scale),
            ("Skew", Kind::Skew),
            ("Color Effects", Kind::Color),
            ("Filters", Kind::Filter),
        ];
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Paste Properties Special")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    egui::Grid::new("paste props special")
                        .num_columns(2)
                        .show(ui, |ui| {
                            for row in 0..3 {
                                ui.checkbox(&mut ticks[row], BOXES[row].0);
                                ui.checkbox(&mut ticks[row + 3], BOXES[row + 3].0);
                                ui.end_row();
                            }
                        });
                    ui.vertical(|ui| {
                        ok = ui.button("OK").ok_clicked();
                        cancel = ui.button("Cancel").cancel_clicked();
                    });
                });
            });
        if ok {
            let kinds: Vec<Kind> = BOXES
                .iter()
                .zip(ticks.iter())
                .filter(|(_, t)| **t)
                .map(|((_, k), _)| *k)
                .collect();
            if let Some(s) = &mut self.session
                && let Err(e) = s.paste_properties_of(&kinds)
            {
                self.status = e;
            }
        }
        if ok || cancel || !open {
            self.paste_special = None;
        }
    }

    /// Paste Motion Special… (after Copy Motion of a classic tween), as legacy 5.5's: the eight
    /// properties ticked, the two overrides not.
    pub(crate) fn paste_motion_special_dialog(&mut self, ctx: &egui::Context) {
        if let Some(s) = &mut self.session
            && std::mem::take(&mut s.open_paste_motion_special)
        {
            self.paste_motion_special = Some(Default::default());
        }
        let Some(f) = &mut self.paste_motion_special else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Paste Motion Special")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.label("Paste these properties:");
                ui.add_space(4.0);
                ui.checkbox(&mut f.x, "X position");
                ui.checkbox(&mut f.y, "Y position");
                ui.checkbox(&mut f.scale_x, "Horizontal scale");
                ui.checkbox(&mut f.scale_y, "Vertical scale");
                ui.checkbox(&mut f.rotation, "Rotation and skew");
                ui.checkbox(&mut f.color, "Color");
                ui.checkbox(&mut f.filters, "Filters");
                ui.checkbox(&mut f.blend, "Blend mode");
                ui.separator();
                ui.checkbox(&mut f.override_scale, "Override target scale properties");
                ui.checkbox(
                    &mut f.override_rotation,
                    "Override target rotation and skew properties",
                );
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ok = ui
                        .add_sized([80.0, 22.0], egui::Button::new("OK"))
                        .ok_clicked();
                    cancel = ui
                        .add_sized([80.0, 22.0], egui::Button::new("Cancel"))
                        .cancel_clicked();
                });
            });
        if ok {
            let flags = *f;
            if let Some(s) = &mut self.session
                && let Err(e) = if s.xml_motion.is_some() {
                    s.paste_xml_motion(flags)
                } else {
                    s.paste_classic_motion(flags, true)
                }
            {
                self.status = e;
            }
            self.stage.invalidate();
        }
        if ok || cancel || !open {
            self.paste_motion_special = None;
            if let Some(s) = &mut self.session {
                s.xml_motion = None;
            }
        }
    }

    /// Save Preset As (a motion span's Save as Motion Preset…), as legacy 5.5's: the preset's name,
    /// saved among the custom presets.
    pub(crate) fn save_preset_dialog(&mut self, ctx: &egui::Context) {
        let Some((name, _)) = &mut self.save_preset else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Save Preset As")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Preset name:");
                    let r = ui.text_edit_singleline(name);
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    ui.vertical(|ui| {
                        ok = ui.button("OK").ok_clicked();
                        cancel = ui.button("Cancel").cancel_clicked();
                    });
                });
            });
        if ok && let Some((name, m)) = self.save_preset.take() {
            match motion_presets::save(name.trim(), &m) {
                Ok(_) => self.presets.reload(),
                Err(e) => self.status = e,
            }
            return;
        }
        if cancel || !open {
            self.save_preset = None;
        }
    }

    /// Layer Properties (the Timeline's layer menu), as legacy 5.5's: OK sets what changed, one
    /// step.
    pub(crate) fn layer_props_dialog(&mut self, ctx: &egui::Context) {
        if let Some(s) = &mut self.session
            && let Some(i) = s.open_layer_props.take()
            && let Some(t) = s.timeline()
        {
            let layers: Vec<ide_model::Layer> =
                t.layers.iter().flat_map(|l| l.iter()).cloned().collect();
            if let Some(l) = layers.get(i) {
                let p = LayerProps::of(l, i, &layers);
                self.layer_props = Some(p);
            }
        }
        let Some(d) = &mut self.layer_props else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Layer Properties")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                egui::Grid::new("layer props")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Name:");
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut d.name);
                            ui.checkbox(&mut d.visible, "Show");
                            ui.checkbox(&mut d.locked, "Lock");
                        });
                        ui.end_row();
                        ui.label("Type:");
                        ui.vertical(|ui| {
                            for (v, l) in [
                                ("normal", "Normal"),
                                ("mask", "Mask"),
                                ("masked", "Masked"),
                                ("folder", "Folder"),
                                ("guide", "Guide"),
                                ("guided", "Guided"),
                            ] {
                                ui.radio_value(&mut d.kind, v.to_owned(), l);
                            }
                        });
                        ui.end_row();
                        ui.label("Outline color:");
                        let mut c = [d.color.r(), d.color.g(), d.color.b()];
                        if crate::swatch_popup::rgb_button(
                            ui,
                            &mut c,
                            crate::swatch_popup::PLAIN,
                            None,
                        )
                        .changed()
                        {
                            d.color = egui::Color32::from_rgb(c[0], c[1], c[2]);
                        }
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut d.outline, "View layer as outlines");
                        ui.end_row();
                        ui.label("Layer height:");
                        egui::ComboBox::from_id_salt("layer height")
                            .selected_text(format!("{}%", d.height))
                            .show_ui(ui, |ui| {
                                for h in [100, 200, 300] {
                                    ui.selectable_value(&mut d.height, h, format!("{h}%"));
                                }
                            });
                        ui.end_row();
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ok = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        if ok {
            let d = self.layer_props.take().expect("open");
            if let Some(s) = &mut self.session
                && let Some(t) = s.timeline()
            {
                let layers: Vec<ide_model::Layer> =
                    t.layers.iter().flat_map(|l| l.iter()).cloned().collect();
                if let Some(l) = layers.get(d.layer) {
                    let changes = d.changes(&LayerProps::of(l, d.layer, &layers));
                    if !changes.is_empty()
                        && let Err(e) =
                            s.layer_action(session::LayerAction::Props(d.layer, changes))
                    {
                        self.status = e;
                    }
                }
            }
        } else if cancel || !open {
            self.layer_props = None;
        }
    }

    /// View ▸ Grid ▸ Edit Grid: colour, show, snap, spacing.
    pub(crate) fn grid_dialog(&mut self, ctx: &egui::Context) {
        let Some(v) = &mut self.grid_dialog else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel, mut save_default) = (false, false, false);
        egui::Window::new("Grid")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                egui::Grid::new("grid").num_columns(2).show(ui, |ui| {
                    ui.label("Color:");
                    let c = ide_render::shape::color(Some(&v.grid_color), None);
                    let mut rgb = [c.r, c.g, c.b];
                    if crate::swatch_popup::rgb_button(
                        ui,
                        &mut rgb,
                        crate::swatch_popup::PLAIN,
                        None,
                    )
                    .changed()
                    {
                        v.grid_color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                    }
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut v.grid_visible, "Show grid");
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut self.grid_over, "Show over objects");
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut v.grid_snap, "Snap to grid");
                    ui.end_row();
                    // Typed freely, checked at OK.
                    ui.label("↔");
                    range_field::field(ui, "grid w", v.grid_spacing.0, &GRID_SPACING, 60.0);
                    ui.end_row();
                    ui.label("↕");
                    range_field::field(ui, "grid h", v.grid_spacing.1, &GRID_SPACING, 60.0);
                    ui.end_row();
                    // Shown "Always Snap", saved "Always snap".
                    ui.label("Snap accuracy:");
                    let shown = |a: &str| {
                        if a == "Always snap" {
                            "Always Snap".to_owned()
                        } else {
                            a.to_owned()
                        }
                    };
                    egui::ComboBox::from_id_salt("grid accuracy")
                        .selected_text(shown(&v.grid_accuracy))
                        .show_ui(ui, |ui| {
                            for a in ["Must be close", "Normal", "Can be distant", "Always snap"] {
                                ui.selectable_value(&mut v.grid_accuracy, a.to_owned(), shown(a));
                            }
                        });
                    ui.end_row();
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ok = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                    save_default = ui.button("Save Default").clicked();
                });
            });
        if save_default {
            self.prefs.view_defaults.save_grid(v);
            if self.persist
                && let Err(e) = self.prefs.save()
            {
                self.status = format!("Preferences not saved: {e}");
            }
        }
        // Spacing outside 1 to 288 px, or not a number: legacy 5.5's alert, the dialog left open
        // with what was typed.
        if ok {
            let w = range_field::take(ctx, "grid w", v.grid_spacing.0, &GRID_SPACING);
            let h = range_field::take(ctx, "grid h", v.grid_spacing.1, &GRID_SPACING);
            match (w, h) {
                (Ok(w), Ok(h)) => v.grid_spacing = (w, h),
                (Err(m), _) | (_, Err(m)) => {
                    self.class_alert = Some((m, false));
                    ok = false;
                }
            }
        }
        if ok || cancel || !open {
            range_field::forget(ctx, "grid w");
            range_field::forget(ctx, "grid h");
        }
        if ok {
            let v = v.clone();
            self.grid_dialog = None;
            if self.grid_over != self.prefs.behavior.grid_over {
                self.prefs.behavior.grid_over = self.grid_over;
                prefs::set_behavior(self.prefs.behavior);
                if self.persist
                    && let Err(e) = self.prefs.save()
                {
                    self.status = format!("Preferences not saved: {e}");
                }
            }
            if let Some(s) = &mut self.session {
                s.set_view(v);
            }
            self.stage.invalidate();
        } else if cancel || !open {
            self.grid_dialog = None;
        }
    }

    /// Modify ▸ Transform ▸ Scale and Rotate: scale (%) and rotation (degrees clockwise).
    pub(crate) fn scale_rotate_dialog(&mut self, ctx: &egui::Context) {
        let Some((scale, angle)) = &mut self.scale_rotate else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Scale and Rotate")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                egui::Grid::new("scale rotate")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Scale:");
                        ui.add(
                            egui::DragValue::new(scale)
                                .range(1.0..=10000.0)
                                .suffix(" %"),
                        );
                        ui.end_row();
                        ui.label("Rotate:");
                        ui.add(
                            egui::DragValue::new(angle)
                                .range(-360.0..=360.0)
                                .suffix(" °"),
                        );
                        ui.end_row();
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ok = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        if ok {
            let op = ide_command::transform::Op::ScaleRotate(*scale / 100.0, *angle);
            self.scale_rotate = None;
            if let Some(s) = &mut self.session
                && let Err(e) = s.transform_selection(op)
            {
                self.status = e;
            }
        } else if cancel || !open {
            self.scale_rotate = None;
        }
    }

    /// View ▸ Guides ▸ Edit Guides… and View ▸ Snapping ▸ Edit Snapping…, as legacy 5.5's: Guides'
    /// colour, show, snap, lock, snap accuracy, Clear All;
    /// Edit Snapping's five snaps and, under Advanced, Snap Align's stage border, object spacing
    /// and centre alignment. Save Default keeps the fields for new documents.
    pub(crate) fn view_dialog(&mut self, ctx: &egui::Context) {
        let Some((guides, v)) = &mut self.view_dialog else {
            return;
        };
        let guides = *guides;
        let mut open = true;
        let (mut ok, mut cancel, mut clear, mut save_default) = (false, false, false, false);
        egui::Window::new(if guides { "Guides" } else { "Edit Snapping" })
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        if guides {
                            ui.horizontal(|ui| {
                                ui.label("Color:");
                                let c = ide_render::shape::color(Some(&v.guides_color), None);
                                let mut rgb = [c.r, c.g, c.b];
                                if crate::swatch_popup::rgb_button(
                                    ui,
                                    &mut rgb,
                                    crate::swatch_popup::PLAIN,
                                    None,
                                )
                                .changed()
                                {
                                    v.guides_color =
                                        format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                                }
                            });
                            ui.checkbox(&mut v.guides_visible, "Show guides");
                            ui.checkbox(&mut v.guides_snap, "Snap to guides");
                            ui.checkbox(&mut v.guides_locked, "Lock guides");
                            ui.horizontal(|ui| {
                                ui.label("Snap accuracy:");
                                egui::ComboBox::from_id_salt("guides accuracy")
                                    .selected_text(v.guides_accuracy.clone())
                                    .show_ui(ui, |ui| {
                                        for a in ["Must be close", "Normal", "Can be distant"] {
                                            ui.selectable_value(
                                                &mut v.guides_accuracy,
                                                a.to_owned(),
                                                a,
                                            );
                                        }
                                    });
                            });
                        } else {
                            ui.checkbox(&mut v.snap_align, "Snap Align");
                            ui.checkbox(&mut v.grid_snap, "Snap to Grid");
                            ui.checkbox(&mut v.guides_snap, "Snap to Guides");
                            ui.checkbox(&mut v.pixel_snap, "Snap to Pixels");
                            ui.checkbox(&mut v.objects_snap, "Snap to Objects");
                            ui.collapsing("Advanced", |ui| {
                                ui.label("Snap align settings");
                                let px = |ui: &mut egui::Ui, label: &str, x: &mut f64| {
                                    ui.horizontal(|ui| {
                                        ui.label(label);
                                        ui.add(
                                            egui::DragValue::new(x)
                                                .range(0.0..=1000.0)
                                                .suffix(" px"),
                                        );
                                    });
                                };
                                px(ui, "Stage border:", &mut v.snap_align_border);
                                ui.label("Object spacing:");
                                px(ui, "Horizontal:", &mut v.snap_align_spacing.0);
                                px(ui, "Vertical:", &mut v.snap_align_spacing.1);
                                ui.label("Center alignment:");
                                ui.checkbox(
                                    &mut v.snap_align_center.0,
                                    "Horizontal center alignment",
                                );
                                ui.checkbox(
                                    &mut v.snap_align_center.1,
                                    "Vertical center alignment",
                                );
                            });
                        }
                    });
                    ui.vertical(|ui| {
                        ok = ui
                            .add_sized([90.0, 22.0], egui::Button::new("OK"))
                            .ok_clicked();
                        cancel = ui
                            .add_sized([90.0, 22.0], egui::Button::new("Cancel"))
                            .cancel_clicked();
                        if guides {
                            clear = ui
                                .add_sized([90.0, 22.0], egui::Button::new("Clear All"))
                                .clicked();
                        }
                        save_default = ui
                            .add_sized([90.0, 22.0], egui::Button::new("Save Default"))
                            .clicked();
                    });
                });
            });
        if save_default {
            if guides {
                self.prefs.view_defaults.save_guides(v);
            } else {
                self.prefs.view_defaults.save_snapping(v);
            }
            if self.persist
                && let Err(e) = self.prefs.save()
            {
                self.status = format!("Preferences not saved: {e}");
            }
        }
        if clear && let Some(s) = &mut self.session {
            s.set_guides(Vec::new());
            self.stage.invalidate();
        }
        if ok {
            let v = v.clone();
            self.view_dialog = None;
            if let Some(s) = &mut self.session {
                s.set_view(v);
                self.stage.invalidate();
            }
        } else if cancel || !open {
            self.view_dialog = None;
        }
    }

    /// Modify ▸ Document: stage size, frame rate and background colour, applied as one step.
    /// Edit ▸ Keyboard Shortcuts…, Customize Tools Panel… and Font Mapping…, while open.
    pub(crate) fn settings_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.shortcuts_dialog {
            match d.show(ctx) {
                shortcuts::Outcome::Open => {}
                shortcuts::Outcome::Close => self.shortcuts_dialog = None,
                shortcuts::Outcome::Export(name, page) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        self.save_text = Some(page);
                        self.open = Some(OpenDialog {
                            save: Some(name),
                            text: true,
                            ..OpenDialog::at(self.dialog_dir())
                        });
                    }
                    #[cfg(target_arch = "wasm32")]
                    let _ = (name, page);
                }
            }
        }
        if let Some(d) = &mut self.tools_dialog {
            match d.show(ctx) {
                tools_custom::Outcome::Open => {}
                tools_custom::Outcome::Cancel => self.tools_dialog = None,
                tools_custom::Outcome::Apply(l) => {
                    self.tools_dialog = None;
                    if self.persist
                        && let Err(e) = tools_custom::save(&l)
                    {
                        self.status = format!("Tools panel not saved: {e}");
                    }
                    self.tool_layout = l;
                    self.tool_picks.clear();
                    self.tool_flyout = None;
                }
            }
        }
        let fonts = self.fonts.clone();
        if let Some(d) = &mut self.font_mapping_dialog {
            match d.show(ctx, fonts.as_deref()) {
                font_mapping::Outcome::Open => {}
                font_mapping::Outcome::Cancel => self.font_mapping_dialog = None,
                font_mapping::Outcome::Apply(m) => {
                    self.font_mapping_dialog = None;
                    if self.persist
                        && let Err(e) = font_mapping::save(&m)
                    {
                        self.status = format!("Font mapping not saved: {e}");
                    }
                    ide_render::fonts::set_font_mapping(m.clone());
                    self.font_mapping = m;
                    // Text laid out again with the substitutes.
                    if let (Some(s), Some(db)) = (&mut self.session, &fonts) {
                        s.set_fonts(Arc::clone(db));
                    }
                    self.stage.invalidate();
                    self.library.invalidate();
                }
            }
        }
    }

    pub(crate) fn document_settings_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.doc_settings else {
            return;
        };
        let x = &mut self.doc_extra;
        // Match's sizes: the type's defaults, the content's bounds.
        let (defaults, contents) = (x.defaults, x.contents);
        let mut make_default = false;
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new("Document Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                egui::Grid::new("doc settings")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Dimensions");
                        let units = d.ruler_units;
                        ui.horizontal(|ui| {
                            new_document::size_field(ui, &mut d.width, units, false);
                            ui.label("×");
                            new_document::size_field(ui, &mut d.height, units, false);
                        });
                        ui.end_row();
                        // Legacy 5.5's: both greyed until the size changes.
                        let resized = (d.width, d.height) != x.size;
                        ui.label("");
                        ui.add_enabled(
                            resized,
                            egui::Checkbox::new(
                                &mut x.adjust_3d,
                                "Adjust 3D Perspective Angle to preserve current stage projection",
                            ),
                        );
                        ui.end_row();
                        ui.label("");
                        ui.add_enabled(
                            resized,
                            egui::Checkbox::new(&mut x.scale, "Scale content with stage"),
                        );
                        ui.end_row();
                        new_document::units_and_auto_save_rows(
                            ui,
                            &mut d.ruler_units,
                            &mut d.auto_save,
                            &mut d.auto_save_minutes,
                            "document settings",
                        );
                        ui.label("Match");
                        ui.horizontal(|ui| {
                            if ui.radio(x.matched == 0, "Default").clicked() {
                                x.matched = 0;
                                (d.width, d.height) = defaults;
                            }
                            if ui
                                .add_enabled(
                                    contents.is_some(),
                                    egui::RadioButton::new(x.matched == 1, "Contents"),
                                )
                                .clicked()
                                && let Some((x0, y0, x1, y1)) = contents
                            {
                                x.matched = 1;
                                (d.width, d.height) = (x1 - x0, y1 - y0);
                            }
                            // Printer: with File ▸ Print, in a later release.
                            ui.add_enabled(false, egui::RadioButton::new(false, "Printer"));
                        });
                        ui.end_row();
                        ui.label("Background color");
                        let c = ide_render::shape::color(Some(&d.background_color), None);
                        let mut rgb = [c.r, c.g, c.b];
                        if crate::swatch_popup::rgb_button(
                            ui,
                            &mut rgb,
                            crate::swatch_popup::PLAIN,
                            None,
                        )
                        .changed()
                        {
                            d.background_color =
                                format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                        }
                        ui.end_row();
                        ui.label("Frame rate");
                        ui.add(
                            egui::DragValue::new(&mut d.frame_rate)
                                .range(0.01..=120.0)
                                .speed(0.1)
                                .max_decimals(2),
                        );
                        ui.end_row();
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    make_default = ui.button("Make Default").clicked();
                    apply = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        if make_default && let Some(s) = &self.session {
            new_document::make_default_from(&s.doc, d);
        }
        // A size out of range: legacy 5.5's alert, the dialog left open as it is.
        if apply
            && let Some(text) = new_document::size_alert(d.width, d.ruler_units)
                .or_else(|| new_document::size_alert(d.height, d.ruler_units))
        {
            self.class_alert = Some((text, false));
            return;
        }
        if apply {
            if let (Some(s), Some(values)) = (&mut self.session, self.doc_settings.take()) {
                let x = self.doc_extra;
                let resized = (values.width, values.height) != x.size;
                match s.document_settings(
                    values,
                    x.matched == 1,
                    (resized && x.scale).then(|| {
                        let b = prefs::behavior();
                        (b.scale_top_left, b.scale_all_layers)
                    }),
                    !resized || x.adjust_3d,
                ) {
                    Ok(()) => {
                        s.recentre = true;
                        self.stage.invalidate();
                    }
                    Err(e) => self.status = e,
                }
            }
        } else if cancel || !open {
            self.doc_settings = None;
        }
    }
}
