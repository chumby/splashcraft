//! The Info, Transform and Scene panels (Window ▸ Info, Window ▸ Transform, Window ▸ Other Panels ▸
//! Scene), laid out as legacy 5.5's.

use crate::icons::{self, Icon};
use crate::modal::DialogButton;
use crate::session::{SceneAction, Session};
use ide_command::transform::{Parts, Prop};

/// What a panel asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Transform panel fields set on the selection.
    Transform(Vec<(Prop, f64)>),
    /// Duplicate Selection and Transform, with the panel's fields.
    DuplicateTransform(Vec<(Prop, f64)>),
    /// Remove Transform.
    RemoveTransform,
    /// Move the selection by this much (Info X and Y).
    Nudge(f64, f64),
    /// Scale the selection by these factors keeping its top-left corner (`false`) or
    /// centre (`true`) where it is (Info W and H).
    Resize(f64, f64, bool),
    Scene(SceneAction),
    /// An Accessibility panel field, on the selected instances or (nothing selected) the
    /// document.
    Access(ide_command::accessibility::Field),
    /// A component parameter set on the selected component instances (name, value).
    ComponentParam(String, String),
    /// Something asked for in the Movie Explorer.
    Explore(crate::movie_explorer::ExplorerAct),
    /// Show scene `i` (a click in the Scene panel).
    GoToScene(usize),
    /// The Component Inspector's Schema tab: the selected instance's schema (History name).
    BindingSchema(ide_command::databinding::Component, &'static str),
    /// The Component Inspector's Bindings tab: the current scene's bindings (History name).
    Bindings(Vec<ide_command::databinding::Binding>, &'static str),
    /// The Component Inspector's Import XML Schema on the selected instance's top-level field
    /// `i`: choose the sample XML file.
    ImportXmlSchema(usize),
    /// The Component Inspector's Help on Component.
    ComponentHelp,
}

/// The panels' own state between frames.
#[derive(Debug, Default)]
pub struct Panels {
    /// Info: X and Y of the selection's centre (on) or top-left corner (off).
    pub info_center: bool,
    /// Transform: W and H locked together.
    pub constrain: bool,
    /// Transform: Skew chosen instead of Rotate.
    pub skew: bool,
    /// A Transform or Info field being edited: its id and the value typed or dragged so
    /// far (applied when the edit ends, as one History step).
    editing: Option<(&'static str, f64)>,
    /// Scene panel: the scene being renamed and the name so far.
    renaming: Option<(usize, String)>,
    /// Scene panel: the scene being dragged.
    dragging: Option<usize>,
    /// Accessibility: a text field being edited (its id and text), applied when it ends.
    /// Scene panel: Delete asked, waiting for the answer.
    confirm_delete: bool,
    /// The Component Inspector's tabs and dialogs.
    pub(crate) inspector: crate::component_inspector::State,
}

/// The selection's bounds (the edited timeline's pixels), if anything is selected.
pub(crate) fn selection_bounds(s: &mut Session) -> Option<(f64, f64, f64, f64)> {
    let view = ide_render::View {
        width: 1,
        height: 1,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 4,
        background: ide_render::Rgba::new(0, 0, 0, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let timeline = s.current().timeline.clone();
    let frame = s.edit_at();
    let parts = s.parts_bounds();
    s.selection
        .clone()
        .into_iter()
        .filter_map(|er| s.renderer.element_rect(&timeline, frame, er, &view))
        .chain(parts)
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

fn label(ui: &mut egui::Ui, text: &str, width: f32) {
    ui.add_sized(
        [width, 16.0],
        egui::Label::new(egui::RichText::new(text).weak()),
    );
}

/// Draws `add`, or a blank of its size when not `shown`.
fn blank_unless(ui: &mut egui::Ui, shown: bool, add: impl FnOnce(&mut egui::Ui)) {
    ui.scope(|ui| {
        if !shown {
            ui.set_invisible();
        }
        add(ui);
    });
}

/// A text field of the document's, applied when its edit ends (Enter, or leaving the field).
fn applied_text(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &str,
    multiline: bool,
    enabled: bool,
) -> Option<String> {
    crate::kept::text_of(ui, id, value, |ui, text| {
        let edit = if multiline {
            egui::TextEdit::multiline(text).desired_rows(3)
        } else {
            egui::TextEdit::singleline(text)
        };
        ui.add_enabled(enabled, edit.desired_width(f32::INFINITY))
    })
}

impl Panels {
    /// A number field that applies once its edit ends (Enter, focus leaving, the drag let
    /// go). Returns the value then.
    fn field(
        &mut self,
        ui: &mut egui::Ui,
        id: &'static str,
        value: f64,
        suffix: &str,
        enabled: bool,
    ) -> Option<f64> {
        self.field_as(ui, id, value, enabled, |v| {
            egui::DragValue::new(v)
                .speed(0.5)
                .max_decimals(1)
                .suffix(suffix)
        })
    }

    /// [`Self::field`] for a length in pixels, shown in the document's ruler units.
    fn length(
        &mut self,
        ui: &mut egui::Ui,
        id: &'static str,
        value: f64,
        units: usize,
        enabled: bool,
    ) -> Option<f64> {
        self.field_as(ui, id, value, enabled, |v| {
            crate::new_document::unit_field(units, v)
        })
    }

    fn field_as(
        &mut self,
        ui: &mut egui::Ui,
        id: &'static str,
        value: f64,
        enabled: bool,
        widget: impl for<'v> FnOnce(&'v mut f64) -> egui::DragValue<'v>,
    ) -> Option<f64> {
        let mut v = match self.editing {
            Some((i, v)) if i == id => v,
            _ => value,
        };
        let mut r = ui.add_enabled(enabled, widget(&mut v));
        if let Some(tip) = field_tip(id) {
            r = r.on_hover_text(tip).on_disabled_hover_text(tip);
        }
        if r.changed() || r.has_focus() || r.dragged() {
            self.editing = Some((id, v));
        }
        let done = r.drag_stopped() || r.lost_focus();
        if done && self.editing.is_some_and(|(i, _)| i == id) {
            self.editing = None;
            if (v - value).abs() > 1e-9 {
                return Some(v);
            }
        }
        None
    }

    /// Window ▸ Info: the selection's size and position, and the colour and position under
    /// the pointer.
    pub fn info(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut Session,
        pointer: Option<((f64, f64), Option<ide_render::Rgba>)>,
    ) -> Option<Act> {
        let mut out = None;
        let units = s.doc.dom.ruler_units();
        let b = selection_bounds(s);
        let on = b.is_some();
        let (x0, y0, x1, y1) = b.unwrap_or_default();
        let (w, h) = (x1 - x0, y1 - y0);
        // The grid's centre cell: the transformation point.
        let (x, y) = if self.info_center {
            s.selection_pivot()
                .unwrap_or(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
        } else {
            (x0, y0)
        };
        egui::Grid::new("info-size")
            .num_columns(4)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                label(ui, "W:", 18.0);
                if let Some(v) = self.length(ui, "info-w", w, units, on && w > 1e-9)
                    && v > 0.0
                {
                    out = Some(Act::Resize(v / w, 1.0, self.info_center));
                }
                ui.label("");
                label(ui, "X:", 18.0);
                if let Some(v) = self.length(ui, "info-x", x, units, on) {
                    out = Some(Act::Nudge(v - x, 0.0));
                }
                ui.end_row();
                label(ui, "H:", 18.0);
                if let Some(v) = self.length(ui, "info-h", h, units, on && h > 1e-9)
                    && v > 0.0
                {
                    out = Some(Act::Resize(1.0, v / h, self.info_center));
                }
                // Legacy 5.5's registration grid: click its top-left cell or its centre.
                if let Some(c) = registration(ui, self.info_center) {
                    self.info_center = c;
                }
                label(ui, "Y:", 18.0);
                if let Some(v) = self.length(ui, "info-y", y, units, on) {
                    out = Some(Act::Nudge(0.0, v - y));
                }
                ui.end_row();
            });
        ui.separator();
        let ((px, py), c) = pointer.unwrap_or(((0.0, 0.0), None));
        let shown = pointer.is_some();
        let length = |v: f64| match crate::new_document::UNIT_SCALE[units].0 {
            _ if units + 1 >= crate::new_document::UNIT_SCALE.len() => format!("{v:.1}"),
            scale => format!("{:.2}", v / scale),
        };
        let text = |v: String| if shown { v } else { "-".to_string() };
        // Over nothing the colour reads "-" (legacy 5.5).
        let rgba = |k: usize| {
            c.map_or("-".to_string(), |c| match k {
                0 => c.r.to_string(),
                1 => c.g.to_string(),
                2 => c.b.to_string(),
                _ => format!("{}%", (f64::from(c.a) * 100.0 / 255.0).round()),
            })
        };
        egui::Grid::new("info-pointer")
            .num_columns(4)
            .spacing([6.0, 2.0])
            .show(ui, |ui| {
                for (k, name) in ["R:", "G:", "B:", "A:"].into_iter().enumerate() {
                    label(ui, name, 18.0);
                    ui.label(rgba(k)).on_hover_text("Color at cursor location");
                    match k {
                        0 => {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                icons::glyph(ui, Icon::Crosshair, "Cursor location");
                                label(ui, "X:", 14.0);
                            });
                            ui.label(text(length(px)));
                        }
                        1 => {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                ui.add_space(18.0);
                                label(ui, "Y:", 14.0);
                            });
                            ui.label(text(length(py)));
                        }
                        _ => {}
                    }
                    ui.end_row();
                }
            });
        out
    }

    /// Window ▸ Transform: scale, rotate or skew the selection by value, Duplicate Selection
    /// and Transform, Remove Transform. The fields show the first selected element.
    pub fn transform(&mut self, ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
        let mut out = None;
        // With raw shapes: what they have had while selected (elements with them: nothing yet, as
        // legacy 5.5 starts over).
        let raw = !s.parts.is_empty();
        let first = s.selection.first().copied().filter(|_| !raw);
        let on = first.is_some() || raw;
        let parts = first
            .and_then(|er| {
                let p = s.path(er);
                // In a motion tween, as it is at the playhead.
                ide_command::motion::posed(&s.doc, &p, s.edit_at())
                    .map(|e| ide_command::transform::panel_matrix(&e))
            })
            .or_else(|| (raw && s.selection.is_empty()).then(|| s.parts_matrix()))
            .map_or(
                Parts {
                    scale_x: 1.0,
                    scale_y: 1.0,
                    skew_x: 0.0,
                    skew_y: 0.0,
                },
                Parts::of,
            );
        // Angles as legacy 5.5 shows them, in (−180, 180].
        let deg = |v: f64| {
            let r = v.rem_euclid(360.0);
            // `+ 0.0` turns −0 into 0, so no "-0.0°".
            (if r > 180.0 { r - 360.0 } else { r }) + 0.0
        };
        ui.horizontal(|ui| {
            icons::glyph(ui, Icon::ScaleWidth, "Scale Width");
            if let Some(v) = self.field(ui, "tr-w", parts.scale_x * 100.0, " %", on) {
                let mut f = vec![(Prop::ScaleX, v / 100.0)];
                if self.constrain {
                    f.push((Prop::ScaleY, parts.scale_y * v / (parts.scale_x * 100.0)));
                }
                out = Some(Act::Transform(f));
            }
            icons::glyph(ui, Icon::ScaleHeight, "Scale Height");
            if let Some(v) = self.field(ui, "tr-h", parts.scale_y * 100.0, " %", on) {
                let mut f = vec![(Prop::ScaleY, v / 100.0)];
                if self.constrain {
                    f.insert(
                        0,
                        (Prop::ScaleX, parts.scale_x * v / (parts.scale_y * 100.0)),
                    );
                }
                out = Some(Act::Transform(f));
            }
            let (icon, tip) = if self.constrain {
                (Icon::ConstrainOn, "Constrain")
            } else {
                (Icon::ConstrainOff, "Constrain")
            };
            if icons::small_button(ui, icon, false, true)
                .on_hover_text(tip)
                .clicked()
            {
                self.constrain = !self.constrain;
            }
            if icons::small_button(ui, Icon::ResetScale, false, on)
                .on_hover_text("Reset")
                .clicked()
            {
                out = Some(Act::Transform(vec![
                    (Prop::ScaleX, 1.0),
                    (Prop::ScaleY, 1.0),
                ]));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.radio(!self.skew, "Rotate").clicked() {
                self.skew = false;
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            let rot = parts.skew_y;
            icons::glyph(ui, Icon::Rotate, "Rotate");
            if let Some(v) = self.field(ui, "tr-rot", deg(rot), "°", on && !self.skew) {
                out = Some(Act::Transform(vec![(Prop::Rotation, v)]));
            }
        });
        ui.horizontal(|ui| {
            if ui.radio(self.skew, "Skew").clicked() {
                self.skew = true;
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            icons::glyph(ui, Icon::SkewH, "Skew Horizontal");
            if let Some(v) = self.field(ui, "tr-kx", deg(parts.skew_x), "°", on && self.skew) {
                out = Some(Act::Transform(vec![(Prop::SkewX, v)]));
            }
            icons::glyph(ui, Icon::SkewV, "Skew Vertical");
            if let Some(v) = self.field(ui, "tr-ky", deg(parts.skew_y), "°", on && self.skew) {
                out = Some(Act::Transform(vec![(Prop::SkewY, v)]));
            }
        });
        // 3D Rotation and 3D Center point (movie clips in ActionScript 3.0 documents).
        let targets = if crate::extlib::as_version(&s.doc) >= 3 {
            s.three_d_targets()
        } else {
            Vec::new()
        };
        let st = targets
            .first()
            .and_then(|p| ide_command::three_d::state_at(&s.doc, p, s.edit_at()));
        let on3 = st.is_some();
        let st = st.unwrap_or(ide_command::three_d::State {
            matrix: ide_model::three_d::Matrix3D::IDENTITY,
            angles: [0.0; 3],
            centre: [0.0; 3],
        });
        ui.add_space(4.0);
        ui.label("3D Rotation");
        let mut angles = [None; 3];
        ui.horizontal(|ui| {
            for (k, (n, id)) in [("X:", "tr-3rx"), ("Y:", "tr-3ry"), ("Z:", "tr-3rz")]
                .into_iter()
                .enumerate()
            {
                ui.label(n);
                angles[k] = self.field(ui, id, deg(st.angles[k]), "°", on3);
            }
        });
        ui.label("3D Center point");
        let mut centre = [None; 3];
        ui.horizontal(|ui| {
            for (k, (n, id)) in [("X:", "tr-3cx"), ("Y:", "tr-3cy"), ("Z:", "tr-3cz")]
                .into_iter()
                .enumerate()
            {
                ui.label(n);
                centre[k] = self.field(ui, id, st.centre[k], "", on3);
            }
        });
        if angles.iter().any(Option::is_some) {
            match ide_command::three_d::set_angles(&s.doc, &targets, s.edit_at(), angles) {
                Ok(c) => {
                    if let Err(e) = s.edit("3D Rotation", c) {
                        eprintln!("3D rotation: {e}");
                    }
                }
                Err(e) => eprintln!("3D rotation: {e}"),
            }
        }
        if centre.iter().any(Option::is_some) {
            match ide_command::three_d::set_centre(&s.doc, &targets, s.edit_at(), centre) {
                Ok(c) => {
                    if let Err(e) = s.edit("3D Center Point", c) {
                        eprintln!("3D center point: {e}");
                    }
                }
                Err(e) => eprintln!("3D center point: {e}"),
            }
        }
        ui.add_space(6.0);
        ui.separator();
        // As legacy 5.5: two icon buttons at the panel's bottom right.
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 22.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if icons::small_button(ui, Icon::RemoveTransform, false, on)
                    .on_hover_text("Remove Transform")
                    .clicked()
                {
                    out = Some(Act::RemoveTransform);
                }
                if icons::small_button(ui, Icon::DuplicateTransform, false, on)
                    .on_hover_text("Duplicate Selection and Transform")
                    .clicked()
                {
                    // The copies take the panel's fields as they are.
                    let mut f = vec![(Prop::ScaleX, parts.scale_x), (Prop::ScaleY, parts.scale_y)];
                    if self.skew {
                        f.extend([(Prop::SkewX, parts.skew_x), (Prop::SkewY, parts.skew_y)]);
                    } else {
                        f.push((Prop::Rotation, parts.skew_y));
                    }
                    out = Some(Act::DuplicateTransform(f));
                }
            },
        );
        out
    }

    /// Window ▸ Component Inspector (Shift+F7): the selected component instance, in legacy 5.5's
    /// tabs Parameters, Bindings and Schema (`component_inspector`). An ActionScript 2.0 (v2)
    /// component's parameters are edited in the Properties panel, as legacy 5.5 says; another
    /// component's show here (Booleans as check boxes, Lists as menus, the rest as text).
    pub fn component_inspector(&mut self, ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
        use crate::component_inspector::{Change, Tab};
        let mut out = None;
        // Several selected: as none (legacy 5.5).
        let first = match s.selection[..] {
            [er] => Some(s.path(er)),
            _ => None,
        };
        let params = first
            .as_ref()
            .and_then(|p| ide_command::component::params(&s.doc, p));
        let target = s.binding_target();
        let change = |c: Change| match c {
            Change::Schema(c, l) => Act::BindingSchema(c, l),
            Change::Bindings(b, l) => Act::Bindings(b, l),
            Change::ImportSchema(i) => Act::ImportXmlSchema(i),
            Change::Help => Act::ComponentHelp,
        };
        let selected = params.is_some() || target.is_some();
        ui.horizontal(|ui| {
            if selected
                && let Some(ide_model::PageElement::SymbolInstance(i)) =
                    first.as_ref().and_then(|p| ide_command::element(&s.doc, p))
            {
                ui.strong(format!(
                    "{}, <{}>",
                    i.library_item_name.as_deref().unwrap_or(""),
                    i.name.as_deref().unwrap_or("")
                ));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let t = target.as_ref().map(|(_, c, id)| (c, id.as_str()));
                if let Some(c) = self.inspector.menu(ui, s, t, selected) {
                    out = Some(change(c));
                }
            });
        });
        ui.add_enabled_ui(selected, |ui| {
            ui.horizontal(|ui| {
                for (t, label) in [
                    (Tab::Parameters, "Parameters"),
                    (Tab::Bindings, "Bindings"),
                    (Tab::Schema, "Schema"),
                ] {
                    if ui
                        .selectable_label(self.inspector.tab == t, label)
                        .clicked()
                    {
                        self.inspector.tab = t;
                    }
                }
            });
        });
        ui.separator();
        if !selected {
            ui.weak(
                "Select a Component instance to edit its parameters, bindings or schema in this \
                 panel.",
            );
            return out;
        }
        match self.inspector.tab {
            Tab::Parameters => match &params {
                Some(_) if target.is_some() => {
                    ui.label("Edit a component instance's parameters in the Property inspector.");
                }
                Some(params) => {
                    if let Some(a) = self.component_params(ui, crate::kept::owner(s), params) {
                        out = Some(a);
                    }
                }
                None => {}
            },
            Tab::Bindings | Tab::Schema => match &target {
                Some((_, c, id)) => {
                    let inspector = &mut self.inspector;
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if let Some(c) = inspector.show(ui, s, c, id) {
                                out = Some(change(c));
                            }
                        });
                }
                None => {
                    ui.weak("This component has no bindings or schema.");
                }
            },
        }
        out
    }

    /// A component's parameters as the Component Inspector's grid shows them.
    fn component_params(
        &mut self,
        ui: &mut egui::Ui,
        owner: egui::Id,
        params: &[ide_command::component::Param],
    ) -> Option<Act> {
        let mut out = None;
        egui::Grid::new("component-params")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Property").weak());
                ui.label(egui::RichText::new("Value").weak());
                ui.end_row();
                for p in params {
                    ui.label(&p.name);
                    match p.kind.as_str() {
                        "Boolean" => {
                            let mut b = p.value == "true";
                            if ui.checkbox(&mut b, "").changed() {
                                out = Some(Act::ComponentParam(p.name.clone(), b.to_string()));
                            }
                        }
                        "List" if !p.choices.is_empty() => {
                            egui::ComboBox::from_id_salt(("component-param", &p.name))
                                .selected_text(&p.value)
                                .show_ui(ui, |ui| {
                                    for c in &p.choices {
                                        if ui.selectable_label(*c == p.value, c).clicked()
                                            && *c != p.value
                                        {
                                            out = Some(Act::ComponentParam(
                                                p.name.clone(),
                                                c.clone(),
                                            ));
                                        }
                                    }
                                });
                        }
                        _ => {
                            let id = egui::Id::new(("component param", &p.name, &owner));
                            if let Some(t) = applied_text(ui, id, &p.value, false, true) {
                                out = Some(Act::ComponentParam(p.name.clone(), t));
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        out
    }

    /// Window ▸ Other Panels ▸ Accessibility: the selected movie clip, button or input or dynamic
    /// text field's accessibility, or the document's when nothing is selected. Input text has no
    /// child objects box, dynamic text only Description and Tab index.
    pub fn accessibility(&mut self, ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
        use ide_command::accessibility::{self as acc, Field};
        use ide_model::PageElement as P;
        let mut out = None;
        let id = crate::kept::owner(s);
        let first = s.selection.first().map(|er| s.path(*er));
        let el = first.as_ref().and_then(|p| ide_command::element(&s.doc, p));
        let (set, document) = match &first {
            None => (Some(acc::of_document(&s.doc)), true),
            Some(p) => (acc::of_element(&s.doc, p), false),
        };
        let button = matches!(el, Some(P::SymbolInstance(i))
            if i.symbol_type.as_deref() == Some("button"));
        let text = matches!(el, Some(P::Text(_)));
        let dynamic = matches!(el, Some(P::Text(t)) if t.kind == "DOMDynamicText");
        let Some(a) = set else {
            ui.weak("Current selection cannot have accessibility applied to it.");
            return None;
        };
        let mut b = a.accessible;
        let label = if document {
            "Make movie accessible"
        } else {
            "Make object accessible"
        };
        if ui.checkbox(&mut b, label).changed() {
            out = Some(Act::Access(Field::Accessible(b)));
        }
        let on = a.accessible;
        // A field the selection lacks leaves its row blank, so the others keep their places.
        blank_unless(ui, !button && !text, |ui| {
            let mut c = a.children;
            if ui
                .add_enabled(
                    on,
                    egui::Checkbox::new(&mut c, "Make child objects accessible"),
                )
                .changed()
            {
                out = Some(Act::Access(Field::Children(c)));
            }
        });
        if document {
            let mut l = a.auto_label;
            if ui
                .add_enabled(on, egui::Checkbox::new(&mut l, "Auto label"))
                .changed()
            {
                out = Some(Act::Access(Field::AutoLabel(l)));
            }
        }
        ui.add_space(4.0);
        blank_unless(ui, !dynamic, |ui| {
            ui.label("Name:");
            if let Some(t) = applied_text(ui, id.with("acc-name"), &a.name, false, on) {
                out = Some(Act::Access(Field::Name(t)));
            }
        });
        ui.label("Description:");
        if let Some(t) = applied_text(ui, id.with("acc-desc"), &a.description, true, on) {
            out = Some(Act::Access(Field::Description(t)));
        }
        if !document {
            blank_unless(ui, !dynamic, |ui| {
                ui.label("Shortcut:");
                if let Some(t) = applied_text(ui, id.with("acc-short"), &a.shortcut, false, on) {
                    out = Some(Act::Access(Field::Shortcut(t)));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Tab index:");
                let shown = if a.tab_index == 0 {
                    String::new()
                } else {
                    a.tab_index.to_string()
                };
                if let Some(t) = applied_text(ui, id.with("acc-tab"), &shown, false, on) {
                    out = Some(Act::Access(Field::TabIndex(t.trim().parse().unwrap_or(0))));
                }
            });
        }
        out
    }

    /// Window ▸ Other Panels ▸ Scene: the scenes in order; a click shows one, a double-click
    /// renames it, a drag reorders; Duplicate, Add and Delete at the bottom.
    pub fn scene(&mut self, ui: &mut egui::Ui, s: &mut Session) -> Option<Act> {
        let mut out = None;
        let names = ide_command::scene::names(&s.doc);
        let current = s.current_scene();
        let mut rows = Vec::new();
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 36.0)
            .show(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    if let Some((k, text)) = &mut self.renaming
                        && *k == i
                    {
                        let mut rect = egui::Rect::NOTHING;
                        let end = crate::theme::rename_field(ui, |ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(text)
                                    .id(egui::Id::new(("scene-rename", i))),
                            );
                            rect = r.rect;
                            r
                        });
                        if let Some(end) = end {
                            if end == crate::theme::RenameEnd::Commit
                                && !text.trim().is_empty()
                                && text != name
                            {
                                out = Some(Act::Scene(SceneAction::Rename(
                                    i,
                                    text.trim().to_owned(),
                                )));
                            }
                            self.renaming = None;
                        }
                        rows.push(rect);
                        continue;
                    }
                    let r = ui.add(
                        egui::Button::selectable(i == current, name.as_str())
                            .sense(egui::Sense::click_and_drag()),
                    );
                    if r.double_clicked() {
                        self.renaming = Some((i, name.clone()));
                    } else if r.clicked() && i != current {
                        out = Some(Act::GoToScene(i));
                    }
                    if r.drag_started() {
                        self.dragging = Some(i);
                    }
                    rows.push(r.rect);
                }
            });
        // A drag drops the scene before the row under the pointer (legacy 5.5 can't drop after the
        // last scene: JSFL reorderScene refuses the end).
        if let Some(from) = self.dragging {
            let p = ui.input(|i| i.pointer.interact_pos());
            let over = p.and_then(|p| rows.iter().position(|r| p.y < r.center().y));
            if let (Some(p), Some(k)) = (p, over) {
                let y = rows[k].top();
                let x = rows[k].x_range();
                let _ = p;
                ui.painter().hline(
                    x,
                    y,
                    egui::Stroke::new(2.0, ui.visuals().selection.stroke.color),
                );
            }
            if ui.input(|i| i.pointer.any_released()) {
                self.dragging = None;
                if let Some(k) = over
                    && k != from
                    && k != from + 1
                {
                    out = Some(Act::Scene(SceneAction::Reorder(from, k)));
                }
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .button("Duplicate")
                .on_hover_text("Duplicate Scene")
                .clicked()
            {
                out = Some(Act::Scene(SceneAction::Duplicate));
            }
            if ui.button("Add").on_hover_text("Add Scene").clicked() {
                out = Some(Act::Scene(SceneAction::Add));
            }
            if ui
                .add_enabled(names.len() > 1, egui::Button::new("Delete"))
                .on_hover_text("Delete Scene")
                .clicked()
            {
                self.confirm_delete = true;
            }
        });
        // As legacy 5.5 asks before deleting a scene.
        if self.confirm_delete {
            let (mut ok, mut cancel) = (false, false);
            crate::modal::alert(ui.ctx(), "delete scene", |ui| {
                ui.set_max_width(380.0);
                ui.label("Delete the selected scene?");
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ok = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
            if ok {
                out = Some(Act::Scene(SceneAction::Delete));
            }
            self.confirm_delete = !(ok || cancel);
        }
        out
    }
}

/// The tooltip of a number field of the Info and Transform panels, as legacy 5.5's
/// (`infopanel.xml`, `transformpanel.xml`).
fn field_tip(id: &str) -> Option<&'static str> {
    Some(match id {
        "info-w" => "Selection width",
        "info-h" => "Selection height",
        "info-x" => "Selection X position",
        "info-y" => "Selection Y Position",
        "tr-w" => "Scale Width",
        "tr-h" => "Scale Height",
        "tr-rot" => "Rotate",
        "tr-kx" => "Skew Horizontal",
        "tr-ky" => "Skew Vertical",
        "tr-3rx" => "X Rotate",
        "tr-3ry" => "Y Rotate",
        "tr-3rz" => "Z Rotate",
        "tr-3cx" => "X Center Point",
        "tr-3cy" => "Y Center Point",
        "tr-3cz" => "Z Center Point",
        _ => return None,
    })
}

/// Info's registration grid (18 px): returns the new choice when clicked, the centre cell choosing
/// the centre and any other cell the top-left corner, as legacy 5.5.
fn registration(ui: &mut egui::Ui, center: bool) -> Option<bool> {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    let icon = if center {
        Icon::RegistrationCenter
    } else {
        Icon::RegistrationCorner
    };
    icons::paint(ui.painter(), rect, icon, true);
    let resp = resp.on_hover_text("Registration/Transformation point");
    if resp.clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        let c = rect.center();
        let third = rect.width() / 3.0;
        return Some((p.x - c.x).abs() < third / 2.0 && (p.y - c.y).abs() < third / 2.0);
    }
    None
}
