//! The Library's Component Definition… and Runtime Shared Library URL… dialogs, Edit Class's class
//! template and Edit with…'s external editor, as legacy 5.5 has them.

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_command::component::{
    DefParam, Definition, Description, ICONS, MIN_PLAYERS, SwfKind, SwfSetting,
};

/// Which file Browse… is choosing for Component Definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompPick {
    /// The Custom UI (`true`) or Live Preview (`false`) SWF.
    Swf(bool),
    /// The icon menu's Custom…: a PNG.
    Icon,
}

impl CompPick {
    /// The Open dialog's file type ("SWF Movie", "Fireworks PNG File").
    pub fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            CompPick::Swf(_) => ("SWF Movie (*.swf)", &["swf"]),
            CompPick::Icon => ("PNG File (*.png)", &["png"]),
        }
    }
}

/// An open Custom UI or Live Preview dialog: which, and its settings being edited.
#[derive(Debug, Clone)]
struct SwfEdit {
    ui: bool,
    set: SwfSetting,
    /// The path Browse… chose (a typed one is refused, as legacy 5.5 does).
    browsed: Option<String>,
    /// The path the setting had when the dialog opened.
    start: String,
}

/// Component Definition…: the symbol and the settings being edited.
#[derive(Debug, Clone)]
pub struct ComponentDialog {
    pub symbol: String,
    pub def: Definition,
    /// The selected parameter row.
    sel: Option<usize>,
    /// The Help panel's tree comes from this ActionScript version's API.
    as3: bool,
    swf: Option<SwfEdit>,
    /// Component Description, open: its choice and the text of both kinds.
    desc: Option<(u8, String, String)>,
    /// An OK-only message over the dialogs.
    alert: Option<String>,
    /// Browse… or Custom… asked for a file: the app opens its Open dialog.
    pub browse: Option<CompPick>,
    /// An Array or Object row's Values dialog, open: the row and what it edits.
    values: Option<(usize, crate::properties::ValuesEdit)>,
    versions: (u32, u32),
}

impl ComponentDialog {
    /// `versions`: the document's player (SWF version) and ActionScript version.
    pub fn new(symbol: String, def: Definition, versions: (u32, u32)) -> Self {
        ComponentDialog {
            symbol,
            def,
            sel: None,
            as3: versions.1 >= 3,
            versions,
            swf: None,
            desc: None,
            alert: None,
            values: None,
            browse: None,
        }
    }

    /// The Open dialog's answer: the chosen file and its bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn picked(&mut self, pick: CompPick, path: &str, bytes: Result<Vec<u8>, String>) {
        let bytes = match bytes {
            Ok(b) => b,
            Err(e) => {
                self.alert = Some(format!("{path}: {e}"));
                return;
            }
        };
        match pick {
            CompPick::Swf(_) => {
                if let Some(e) = &mut self.swf {
                    e.set.path = path.to_owned();
                    e.set.data = Some(bytes);
                    e.browsed = Some(path.to_owned());
                }
            }
            CompPick::Icon => match png_icon(&bytes) {
                Some(c) => self.def.custom_icon = Some(c),
                None => self.alert = Some(format!("{path}: not a PNG image.")),
            },
        }
    }
}

/// A PNG as a custom icon: its pixels B G R A, top row first.
#[cfg(not(target_arch = "wasm32"))]
pub fn png_icon(bytes: &[u8]) -> Option<ide_command::component::CustomIcon> {
    let (width, height, mut bgra) = ide_command::png_rgba(bytes).ok()?;
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Some(ide_command::component::CustomIcon {
        width,
        height,
        bgra,
        href: None,
    })
}

/// What a dialog's buttons asked for.
pub enum Answer<T> {
    Open,
    Ok(T),
    Cancel,
}

/// Component Definition's Edit frame: from 1, no upper limit; 0 leaves the frame as it was, as in
/// legacy 5.5.
fn edit_frame(ui: &mut egui::Ui, frame: &mut u32) -> egui::Response {
    let mut v = *frame;
    let r = ui.add(egui::DragValue::new(&mut v).range(0..=i32::MAX as u32));
    if v > 0 {
        *frame = v;
    }
    r
}

/// Draws Component Definition (legacy 5.5's layout: the parameter table with + − and up/down,
/// Class, the Custom UI / Live preview / Description rows with Set…, the icon, Options).
///
/// `picking`: the app's Open dialog is choosing a file for it, so its own dialogs wait
/// (greyed, the sub-dialog hidden) until it answers.
pub fn component_dialog(
    ctx: &egui::Context,
    d: &mut ComponentDialog,
    picking: bool,
    fonts: Option<&ide_render::fonts::FontDb>,
) -> Answer<Definition> {
    let mut open = true;
    let mut answer = Answer::Open;
    let busy =
        picking || d.swf.is_some() || d.desc.is_some() || d.alert.is_some() || d.values.is_some();
    let mut values = None;
    let versions = d.versions;
    egui::Window::new("Component Definition")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show_modal(ctx, |ui| {
            if busy {
                ui.disable();
            }
            let def = &mut d.def;
            ui.horizontal(|ui| {
                ui.label("Parameters:");
                if ui
                    .small_button("+")
                    .on_hover_text("Add parameter")
                    .clicked()
                {
                    let at = d.sel.map_or(def.params.len(), |i| i + 1);
                    def.params.insert(at, DefParam::new_row());
                    d.sel = Some(at);
                }
                if ui
                    .add_enabled(d.sel.is_some(), egui::Button::new("−").small())
                    .on_hover_text("Remove parameter")
                    .clicked()
                    && let Some(i) = d.sel
                {
                    def.params.remove(i);
                    d.sel = (!def.params.is_empty()).then(|| i.min(def.params.len() - 1));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(i) = d.sel
                        && ui
                            .add_enabled(i > 0, egui::Button::new("▲").small())
                            .clicked()
                    {
                        def.params.swap(i, i - 1);
                        d.sel = Some(i - 1);
                    }
                    if let Some(i) = d.sel
                        && ui
                            .add_enabled(i + 1 < def.params.len(), egui::Button::new("▼").small())
                            .clicked()
                    {
                        def.params.swap(i, i + 1);
                        d.sel = Some(i + 1);
                    }
                });
            });
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_min_size(egui::vec2(440.0, 110.0));
                egui::Grid::new("component params")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in ["Name", "Variable", "Value", "Type"] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for (i, p) in def.params.iter_mut().enumerate() {
                            let mut picked = false;
                            for f in [&mut p.name, &mut p.variable] {
                                let r = ui.add_sized([95.0, 18.0], egui::TextEdit::singleline(f));
                                crate::modal::cell(&r, f);
                                picked |= r.gained_focus() || r.clicked();
                            }
                            // The value's editor follows the type: an Array's or Object's Values
                            // dialog, a Font Name's font menu.
                            match p.kind.as_str() {
                                "Array" | "Object" => {
                                    use ide_command::component as c;
                                    let text = if p.kind == "Object" {
                                        c::object_summary(&p.value)
                                    } else {
                                        c::array_summary(&p.value)
                                    };
                                    let r = ui.add_sized(
                                        [95.0, 18.0],
                                        egui::Button::new(text).truncate(),
                                    );
                                    if r.clicked() {
                                        picked = true;
                                        values = Some((
                                            i,
                                            crate::properties::ValuesEdit::new(
                                                &p.name, &p.kind, &p.value, false,
                                            ),
                                        ));
                                    }
                                }
                                "List" => {
                                    let r = ui.add_sized(
                                        [95.0, 18.0],
                                        egui::Button::new(p.value.as_str()).truncate(),
                                    );
                                    if r.clicked() {
                                        picked = true;
                                        values = Some((
                                            i,
                                            crate::properties::ValuesEdit::list(
                                                &p.name, &p.choices, &p.value,
                                            ),
                                        ));
                                    }
                                }
                                "Font Name" => {
                                    if let Some(v) = crate::properties::font_name_combo(
                                        ui,
                                        ("component def font", i),
                                        &p.value,
                                        fonts,
                                    ) {
                                        p.value = v;
                                        picked = true;
                                    }
                                }
                                _ => {
                                    let r = ui.add_sized(
                                        [95.0, 18.0],
                                        egui::TextEdit::singleline(&mut p.value),
                                    );
                                    crate::modal::cell(&r, &p.value);
                                    picked |= r.gained_focus() || r.clicked();
                                }
                            }
                            // Legacy 5.5's Type menu: a new type gives the value its default.
                            let before = p.kind.clone();
                            egui::ComboBox::from_id_salt(("component def type", i))
                                .width(95.0)
                                .selected_text(p.kind.clone())
                                .show_ui(ui, |ui| {
                                    for t in ide_command::component::PARAM_TYPES {
                                        ui.selectable_value(&mut p.kind, t.to_owned(), t);
                                    }
                                });
                            if p.kind != before {
                                p.value = ide_command::component::type_default(&p.kind).to_owned();
                                p.choices.clear();
                                picked = true;
                            }
                            if picked {
                                d.sel = Some(i);
                            }
                            ui.end_row();
                        }
                    });
            });
            egui::Grid::new("component class")
                .num_columns(3)
                .show(ui, |ui| {
                    ui.label("Class:");
                    ui.add_sized([300.0, 18.0], egui::TextEdit::singleline(&mut def.class));
                    ui.label("");
                    ui.end_row();
                    for (k, row) in ["Custom UI:", "Live preview:"].into_iter().enumerate() {
                        let set = if k == 0 {
                            &def.custom_ui
                        } else {
                            &def.live_preview
                        };
                        ui.label(row);
                        ui.label(set.summary());
                        if ui.button("Set…").clicked() {
                            d.swf = Some(SwfEdit {
                                ui: k == 0,
                                start: set.path.clone(),
                                set: set.clone(),
                                browsed: None,
                            });
                        }
                        ui.end_row();
                    }
                    ui.label("Description:");
                    // Two lines: the kind, then the item or the text.
                    match &def.description {
                        Description::None => ui.label("(none)"),
                        Description::Reference(t) => ui.label(format!("(Help Panel)\n{t}")),
                        Description::Text(t) => ui.label(format!("(Plain Text)\n{t}")),
                    };
                    if ui.button("Set…").clicked() {
                        let (k, r, t) = match &def.description {
                            Description::None => (0, String::new(), String::new()),
                            Description::Reference(r) => (1, r.clone(), String::new()),
                            Description::Text(t) => (2, String::new(), t.clone()),
                        };
                        d.desc = Some((k, r, t));
                    }
                    ui.end_row();
                });
            // The icon: a button with the icon's picture, its menu the named icons and
            // Custom….
            let (r, resp) = ui.allocate_exact_size(egui::vec2(26.0, 24.0), egui::Sense::click());
            let v = ui.style().interact(&resp);
            ui.painter()
                .rect(r, 2.0, v.bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
            let pic = egui::Rect::from_center_size(r.center(), egui::vec2(16.0, 16.0));
            paint_component_icon(
                ui.painter(),
                pic,
                if def.custom_icon.is_some() {
                    0
                } else {
                    def.icon
                },
            );
            egui::Popup::menu(&resp).show(|ui| {
                for (i, name) in ICONS.iter().enumerate() {
                    let on = def.custom_icon.is_none() && def.icon == i as u32;
                    if ui.selectable_label(on, *name).clicked() {
                        def.icon = i as u32;
                        def.custom_icon = None;
                    }
                }
                if ui
                    .selectable_label(def.custom_icon.is_some(), "Custom…")
                    .clicked()
                {
                    d.browse = Some(CompPick::Icon);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Options:");
                ui.vertical(|ui| {
                    ui.checkbox(&mut def.locked, "Parameters are locked in instances");
                    ui.checkbox(&mut def.display, "Display in Components panel");
                    ui.add_enabled_ui(def.display, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Tool tip text:");
                            ui.text_edit_singleline(&mut def.tooltip);
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label("Edit frame:");
                        edit_frame(ui, &mut def.edit_frame);
                    });
                    version_row(ui, def, versions);
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.button("OK").ok_clicked() {
                    answer = Answer::Ok(def.clone());
                }
                if ui.button("Cancel").cancel_clicked() {
                    answer = Answer::Cancel;
                }
            });
        });
    if picking {
        return Answer::Open;
    }
    if values.is_some() {
        d.values = values;
    }
    if let Some((row, st)) = &mut d.values {
        let id = egui::Id::new("component def values");
        if let Some(ok) = crate::properties::values_window(ctx, id, st) {
            if ok && let Some(p) = d.def.params.get_mut(*row) {
                if st.default.is_some() {
                    (p.choices, p.value) = st.choices();
                } else {
                    p.value = st.value();
                }
            }
            d.values = None;
        }
    }
    swf_dialog(ctx, d);
    description_dialog(ctx, d);
    if let Some(text) = &d.alert {
        let mut ok = false;
        crate::modal::alert(ctx, "component-alert", |ui| {
            ui.set_max_width(360.0);
            ui.label(text.as_str());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ok = ui.button("OK").only_clicked();
            });
        });
        if ok {
            d.alert = None;
        }
    }
    if !open {
        answer = Answer::Cancel;
    }
    answer
}

/// The two Require minimum … version rows: a checkbox and its menu, greyed until checked (Player 5
/// to 10.2, ActionScript 1.0 to 3.0), starting at the document's own `(player, script)`.
fn version_row(ui: &mut egui::Ui, def: &mut Definition, (player, script): (u32, u32)) {
    use ide_command::publish_settings::PLAYERS;
    let players: Vec<(&str, u32)> = PLAYERS[MIN_PLAYERS]
        .iter()
        .map(|p| (p.label, u32::from(p.version)))
        .collect();
    let newest = players.last().map_or(11, |p| p.1);
    let player = if players.iter().any(|p| p.1 == player) {
        player
    } else {
        newest
    };
    egui::Grid::new("component versions").show(ui, |ui| {
        let mut on = def.min_player.is_some();
        if ui
            .checkbox(&mut on, "Require minimum player version:")
            .changed()
        {
            def.min_player = on.then_some(player);
        }
        ui.add_enabled_ui(on, |ui| {
            let cur = def.min_player.unwrap_or(player);
            let text = players
                .iter()
                .find(|p| p.1 == cur)
                .map_or(String::new(), |p| p.0.to_owned());
            egui::ComboBox::from_id_salt("component min player")
                .width(160.0)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for (label, v) in &players {
                        if ui.selectable_label(cur == *v, *label).clicked() {
                            def.min_player = Some(*v);
                        }
                    }
                });
        });
        ui.end_row();
        let mut on = def.min_as.is_some();
        if ui
            .checkbox(&mut on, "Require minimum ActionScript version:")
            .changed()
        {
            def.min_as = on.then_some(script);
        }
        ui.add_enabled_ui(on, |ui| {
            let cur = def.min_as.unwrap_or(script);
            egui::ComboBox::from_id_salt("component min as")
                .width(160.0)
                .selected_text(format!("ActionScript {cur}.0"))
                .show_ui(ui, |ui| {
                    for v in 1..=3 {
                        if ui
                            .selectable_label(cur == v, format!("ActionScript {v}.0"))
                            .clicked()
                        {
                            def.min_as = Some(v);
                        }
                    }
                });
        });
        ui.end_row();
    });
}

/// Custom UI or Live Preview, legacy 5.5's: none, an external SWF or one embedded in the document;
/// the SWF chosen with Browse…; Update reads an embedded one again.
fn swf_dialog(ctx: &egui::Context, d: &mut ComponentDialog) {
    let Some(e) = &mut d.swf else { return };
    let (title, none, ext, emb, group) = if e.ui {
        (
            "Custom UI",
            "No custom UI",
            "Custom UI in external .swf file",
            "Custom UI with .swf embeded in .fla file",
            "Custom UI .swf file",
        )
    } else {
        (
            "Live Preview",
            "No live preview",
            "Live Preview in external .swf file",
            "Live Preview with .swf embeded in .fla file",
            "Live Preview with .swf file",
        )
    };
    let mut done: Option<bool> = None;
    let blocked = d.alert.is_some();
    crate::modal::alert(ctx, "component-swf", |ui| {
        if blocked {
            ui.disable();
        }
        ui.set_width(440.0);
        ui.vertical_centered(|ui| ui.strong(title));
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if e.ui {
                        ui.label("Type:");
                    }
                    ui.vertical(|ui| {
                        ui.radio_value(&mut e.set.kind, SwfKind::None, none);
                        ui.radio_value(&mut e.set.kind, SwfKind::External, ext);
                        ui.radio_value(&mut e.set.kind, SwfKind::Embedded, emb);
                    });
                });
            });
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                if ui
                    .add_sized([70.0, 20.0], egui::Button::new("OK"))
                    .ok_clicked()
                {
                    done = Some(true);
                }
                if ui
                    .add_sized([70.0, 20.0], egui::Button::new("Cancel"))
                    .cancel_clicked()
                {
                    done = Some(false);
                }
            });
        });
        let on = e.set.kind != SwfKind::None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(group);
            ui.add_enabled(
                on,
                egui::TextEdit::singleline(&mut e.set.path).desired_width(f32::INFINITY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Update: an embedded SWF stored already, read again from its file.
                let stored = e.set.kind == SwfKind::Embedded && e.set.href.is_some();
                if ui
                    .add_enabled(stored, egui::Button::new("Update"))
                    .clicked()
                {
                    match read_file(&e.set.path) {
                        Ok(b) => e.set.data = Some(b),
                        Err(err) => d.alert = Some(format!("{}: {err}", e.set.path)),
                    }
                }
                if ui.add_enabled(on, egui::Button::new("Browse…")).clicked() {
                    d.browse = Some(CompPick::Swf(e.ui));
                }
            });
        });
    });
    match done {
        Some(true) => {
            let chosen = e.set.path == e.start || e.browsed.as_deref() == Some(e.set.path.as_str());
            if e.set.kind != SwfKind::None && (e.set.path.trim().is_empty() || !chosen) {
                d.alert = Some("You must enter the name of a swf file.".into());
                return;
            }
            if e.set.kind == SwfKind::None {
                e.set = SwfSetting::default();
            } else if e.set.kind == SwfKind::External {
                e.set.data = None;
                e.set.href = None;
            } else if e.set.href.is_none() && e.set.data.is_none() {
                // Embedded, from the file it had as external.
                match read_file(&e.set.path) {
                    Ok(b) => e.set.data = Some(b),
                    Err(err) => {
                        d.alert = Some(format!("{}: {err}", e.set.path));
                        return;
                    }
                }
            }
            let set = e.set.clone();
            if e.ui {
                d.def.custom_ui = set;
            } else {
                d.def.live_preview = set;
            }
            d.swf = None;
        }
        Some(false) => d.swf = None,
        None => {}
    }
}

/// A file's bytes (no files in the browser).
fn read_file(path: &str) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read(path).map_err(|e| e.to_string())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        Err("files can't be read here".into())
    }
}

/// Component Description, legacy 5.5's: none, a Help panel item (chosen in the ActionScript
/// reference's tree) or plain text.
fn description_dialog(ctx: &egui::Context, d: &mut ComponentDialog) {
    let Some((kind, reference, text)) = &mut d.desc else {
        return;
    };
    let mut done: Option<bool> = None;
    crate::modal::alert(ctx, "component-description", |ui| {
        ui.set_width(320.0);
        ui.vertical_centered(|ui| ui.strong("Component Description"));
        ui.radio_value(kind, 0, "No description");
        ui.radio_value(kind, 1, "Description is a Help Panel item");
        ui.radio_value(kind, 2, "Description is plain text");
        match *kind {
            1 => {
                ui.label("Help Panel item:");
                ui.add(egui::TextEdit::singleline(reference).desired_width(f32::INFINITY));
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(140.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| help_tree(ui, d.as3, reference));
                });
            }
            2 => {
                ui.label("Description:");
                ui.add(
                    egui::TextEdit::multiline(text)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY),
                );
            }
            _ => {
                ui.add_enabled_ui(false, |ui| {
                    ui.label("Description:");
                    ui.add(
                        egui::TextEdit::multiline(&mut String::new())
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                });
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("OK").ok_clicked() {
                done = Some(true);
            }
            if ui.button("Cancel").cancel_clicked() {
                done = Some(false);
            }
        });
    });
    match done {
        Some(true) => {
            d.def.description = match *kind {
                1 if !reference.trim().is_empty() => Description::Reference(reference.clone()),
                2 if !text.is_empty() => Description::Text(text.clone()),
                _ => Description::None,
            };
            d.desc = None;
        }
        Some(false) => d.desc = None,
        None => {}
    }
}

/// The Help panel's reference tree: Top Level and the packages, their classes, each with
/// Methods and Properties; a click puts the item's path in `path` (`Top Level/Array`).
fn help_tree(ui: &mut egui::Ui, as3: bool, path: &mut String) {
    let api = crate::as_api::api(as3);
    let mut books: std::collections::BTreeMap<String, Vec<&str>> = Default::default();
    for c in &api.classes {
        let book = if c.package.is_empty() {
            "Top Level".to_owned()
        } else {
            c.package.clone()
        };
        books.entry(book).or_default().push(&c.name);
    }
    // Top Level first, then the packages in order.
    let mut order: Vec<&String> = books.keys().filter(|k| *k == "Top Level").collect();
    order.extend(books.keys().filter(|k| *k != "Top Level"));
    for book in order {
        let mut classes = books[book].clone();
        classes.sort_unstable();
        let id = ui.make_persistent_id(("help book", book.as_str()));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| {
                if ui.selectable_label(*path == *book, book.as_str()).clicked() {
                    *path = book.clone();
                }
            })
            .body(|ui| {
                for c in classes {
                    let p = format!("{book}/{c}");
                    let id = ui.make_persistent_id(("help class", p.as_str()));
                    egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        id,
                        false,
                    )
                    .show_header(ui, |ui| {
                        if ui.selectable_label(*path == p, c).clicked() {
                            *path = p.clone();
                        }
                    })
                    .body(|ui| {
                        for part in ["Methods", "Properties"] {
                            let q = format!("{p}/{part}");
                            if ui.selectable_label(*path == q, part).clicked() {
                                *path = q;
                            }
                        }
                    });
                }
            });
    }
}

/// One of the icon menu's icons (`ICONS`), drawn in `r` (16 × 16): SplashCraft's own
/// pictures of each kind of control; the default is the component blocks.
pub fn paint_component_icon(p: &egui::Painter, r: egui::Rect, id: u32) {
    use egui::{Color32, Stroke, pos2, vec2};
    let at = |x: f32, y: f32| r.min + vec2(x * r.width() / 16.0, y * r.height() / 16.0);
    let rect =
        |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_min_max(at(x0, y0), at(x1, y1));
    let ink = Color32::from_gray(60);
    let line = Stroke::new(1.0, ink);
    let face = Color32::from_gray(235);
    let blue = Color32::from_rgb(40, 110, 200);
    let frame = |x0, y0, x1, y1| {
        p.rect(
            rect(x0, y0, x1, y1),
            1.0,
            face,
            line,
            egui::StrokeKind::Inside,
        );
    };
    let tri = |pts: [(f32, f32); 3], c: Color32| {
        p.add(egui::Shape::convex_polygon(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    let speaker = || {
        p.add(egui::Shape::convex_polygon(
            vec![
                at(2.0, 6.0),
                at(5.0, 6.0),
                at(9.0, 3.0),
                at(9.0, 13.0),
                at(5.0, 10.0),
                at(2.0, 10.0),
            ],
            ink,
            Stroke::NONE,
        ));
    };
    let _ = pos2;
    match id {
        1 => {
            p.rect(
                rect(1.0, 4.0, 15.0, 12.0),
                3.0,
                face,
                line,
                egui::StrokeKind::Inside,
            );
            p.line_segment([at(5.0, 8.0), at(11.0, 8.0)], line);
        }
        2 => {
            frame(3.0, 3.0, 13.0, 13.0);
            p.line_segment([at(5.0, 8.0), at(7.0, 11.0)], Stroke::new(1.6, blue));
            p.line_segment([at(7.0, 11.0), at(11.5, 4.5)], Stroke::new(1.6, blue));
        }
        3 => {
            p.circle(at(8.0, 8.0), r.width() * 5.0 / 16.0, face, line);
            p.circle_filled(at(8.0, 8.0), r.width() * 2.0 / 16.0, blue);
        }
        4 => {
            frame(1.0, 4.0, 15.0, 12.0);
            p.line_segment([at(4.0, 6.0), at(4.0, 10.0)], Stroke::new(1.2, blue));
            p.line_segment([at(6.0, 8.0), at(12.0, 8.0)], line);
        }
        5 => {
            frame(5.0, 1.0, 11.0, 15.0);
            p.rect_filled(rect(6.0, 5.0, 10.0, 9.0), 1.0, blue);
        }
        6 | 7 => {
            frame(1.0, 2.0, 15.0, 14.0);
            p.line_segment([at(11.5, 2.0), at(11.5, 14.0)], line);
            p.rect_filled(rect(12.0, 4.0, 14.5, 8.0), 0.0, blue);
            if id == 6 {
                for y in [5.0, 8.0, 11.0] {
                    p.line_segment([at(3.0, y), at(10.0, y)], line);
                }
            } else {
                tri(
                    [(2.5, 12.5), (6.0, 6.0), (9.5, 12.5)],
                    Color32::from_rgb(70, 150, 70),
                );
            }
        }
        8 => {
            frame(2.0, 2.0, 14.0, 14.0);
            for y in [5.0, 8.0, 11.0] {
                p.line_segment([at(4.0, y), at(12.0, y)], line);
            }
        }
        9 => {
            frame(1.0, 4.0, 15.0, 12.0);
            p.line_segment([at(10.5, 4.0), at(10.5, 12.0)], line);
            tri([(11.5, 7.0), (14.0, 7.0), (12.75, 9.5)], ink);
        }
        10 | 11 => {
            frame(1.0, 2.0, 15.0, 14.0);
            for y in [6.0, 10.0] {
                p.line_segment([at(1.0, y), at(15.0, y)], line);
            }
            if id == 11 {
                for x in [6.0, 10.5] {
                    p.line_segment([at(x, 2.0), at(x, 14.0)], line);
                }
            } else {
                p.rect_filled(rect(1.5, 2.5, 14.5, 5.5), 0.0, blue);
            }
        }
        12 => {
            p.text(
                at(8.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "AS",
                egui::FontId::proportional(r.height() * 0.6),
                blue,
            );
        }
        13 => {
            frame(1.0, 2.0, 6.0, 8.0);
            frame(10.0, 8.0, 15.0, 14.0);
            p.line_segment([at(6.0, 5.0), at(12.5, 5.0)], line);
            p.line_segment([at(12.5, 5.0), at(12.5, 8.0)], line);
        }
        14 => {
            frame(1.0, 1.0, 7.0, 5.0);
            frame(9.0, 6.0, 15.0, 10.0);
            frame(9.0, 11.0, 15.0, 15.0);
            p.line_segment([at(4.0, 5.0), at(4.0, 13.0)], line);
            p.line_segment([at(4.0, 8.0), at(9.0, 8.0)], line);
            p.line_segment([at(4.0, 13.0), at(9.0, 13.0)], line);
        }
        15 => tri([(4.0, 2.0), (13.0, 8.0), (4.0, 14.0)], ink),
        16 => {
            p.rect_filled(rect(4.0, 3.0, 7.0, 13.0), 0.0, ink);
            p.rect_filled(rect(9.0, 3.0, 12.0, 13.0), 0.0, ink);
        }
        17 => {
            tri([(1.0, 3.0), (8.0, 8.0), (1.0, 13.0)], ink);
            p.rect_filled(rect(9.5, 3.0, 11.5, 13.0), 0.0, ink);
            p.rect_filled(rect(13.0, 3.0, 15.0, 13.0), 0.0, ink);
        }
        18 => {
            p.rect_filled(rect(3.5, 3.5, 12.5, 12.5), 0.0, ink);
        }
        19 => {
            tri([(8.0, 3.0), (1.0, 8.0), (8.0, 13.0)], ink);
            tri([(15.0, 3.0), (8.0, 8.0), (15.0, 13.0)], ink);
        }
        20 => {
            tri([(1.0, 3.0), (8.0, 8.0), (1.0, 13.0)], ink);
            tri([(8.0, 3.0), (15.0, 8.0), (8.0, 13.0)], ink);
        }
        21 => {
            speaker();
            p.line_segment(
                [at(11.0, 6.0), at(15.0, 10.0)],
                Stroke::new(1.3, Color32::from_rgb(200, 40, 40)),
            );
            p.line_segment(
                [at(15.0, 6.0), at(11.0, 10.0)],
                Stroke::new(1.3, Color32::from_rgb(200, 40, 40)),
            );
        }
        22 => {
            speaker();
            for k in [0.0, 2.5] {
                p.line_segment(
                    [at(11.0 + k, 5.5 - k * 0.6), at(11.0 + k, 10.5 + k * 0.6)],
                    line,
                );
            }
        }
        23 => {
            p.line_segment([at(1.0, 8.0), at(15.0, 8.0)], Stroke::new(2.0, ink));
            p.rect_filled(rect(8.0, 4.0, 11.0, 12.0), 1.0, blue);
        }
        24 => {
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let g = 60 + k * 22;
                p.circle_filled(
                    at(8.0 + 5.0 * a.cos(), 8.0 + 5.0 * a.sin()),
                    r.width() * 1.3 / 16.0,
                    Color32::from_gray(g as u8),
                );
            }
        }
        _ => {
            // The component blocks.
            for (x, y, c) in [
                (3.0, 9.0, Color32::from_rgb(220, 70, 60)),
                (9.0, 9.0, Color32::from_rgb(70, 160, 70)),
                (6.0, 3.0, blue),
            ] {
                p.rect(
                    rect(x, y, x + 5.5, y + 5.5),
                    1.0,
                    c,
                    line,
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
}

/// Draws Runtime Shared Library (RSL), legacy 5.5's: the path or URL of the runtime shared library
/// SWF.
pub fn rsl_dialog(ctx: &egui::Context, url: &mut String) -> Answer<String> {
    let mut open = true;
    let mut answer = Answer::Open;
    egui::Window::new("Runtime Shared Library (RSL)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show_modal(ctx, |ui| {
            ui.label("Enter the path or URL to your runtime shared library SWF:");
            let r = ui.add(egui::TextEdit::singleline(url).desired_width(330.0));
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.button("OK").ok_clicked() {
                    answer = Answer::Ok(url.trim().to_owned());
                }
                if ui.button("Cancel").cancel_clicked() {
                    answer = Answer::Cancel;
                }
            });
        });
    if !open {
        answer = Answer::Cancel;
    }
    answer
}

/// Bitmap Properties while open.
pub struct BitmapDialog {
    /// The bitmap (its library name).
    pub item: String,
    pub props: ide_command::library::BitmapProps,
    /// The source file, the import date and "550 x 400 pixels at 32 bits per pixel".
    pub source: String,
    pub date: String,
    pub size_line: String,
    /// The line under the settings: what Test last worked out.
    pub summary: String,
    /// The ActionScript tab is showing.
    actionscript: bool,
    /// The alert that the class isn't on the classpath, its "Don't show again.".
    pub warn_class: bool,
    pub warn_dont: bool,
    preview: Option<egui::TextureHandle>,
    /// The pixels (premultiplied `0xAARRGGBB`) and size, for the preview and Test.
    pub pixels: Option<(u32, u32, Vec<u32>)>,
}

/// What Bitmap Properties asked for.
pub enum BitmapAnswer {
    Open,
    Ok(ide_command::library::BitmapProps),
    Cancel,
    /// Update: the source file read again.
    Update,
    /// Import…: another file in its place.
    Import,
    /// A ✓ / ✎ button beside Class or Base Class.
    Class(crate::ClassButton),
}

impl BitmapDialog {
    pub fn new(
        doc: &ide_model::Document,
        item: &str,
        pixels: Option<(u32, u32, Vec<u32>)>,
    ) -> Option<Self> {
        let props = ide_command::library::BitmapProps::of(doc, item)?;
        let m = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(item))?;
        let (w, h) = (
            m.frame_right.unwrap_or(0.0) / 20.0,
            m.frame_bottom.unwrap_or(0.0) / 20.0,
        );
        // From the data file: a JPEG 24; lossless by its format, 8 for a palette, 16 for 16-bit, 32
        // (legacy 5.5).
        let data = (m.bitmap_data_href.as_ref()).and_then(|h| doc.other.get(&format!("bin/{h}")));
        let bits = match data.map(|b| (b.first().copied(), b.get(1).copied())) {
            Some((Some(0x03), Some(k))) => match k {
                0 => 1,
                1 => 2,
                2 => 4,
                3 => 8,
                4 => 16,
                _ => 32,
            },
            Some(_) => 24,
            None if m.is_jpeg == Some(true) => 24,
            None => 32,
        };
        let mut d = BitmapDialog {
            item: item.to_owned(),
            props,
            source: m.source_external_filepath.clone().unwrap_or_default(),
            date: m
                .source_last_imported
                .map(|t| crate::sound::import_date(crate::sound::local_time(t)))
                .unwrap_or_default(),
            size_line: format!("{w} x {h} pixels at {bits} bits per pixel"),
            summary: String::new(),
            actionscript: false,
            warn_class: false,
            warn_dont: false,
            preview: None,
            pixels,
        };
        d.test();
        Some(d)
    }

    /// Test: the compression's sizes, in legacy 5.5's words ("Lossless: original = 880.0 kb,
    /// compressed = 1.0 kb, 0% of original", "JPEG: quality = 50: original = …", "Will use JPEG
    /// setting from Export Movie").
    pub fn test(&mut self) {
        let p = &self.props;
        if !p.lossless && p.quality.is_none() {
            self.summary = "Will use JPEG setting from Export Movie".into();
            return;
        }
        let Some((w, h, px)) = &self.pixels else {
            self.summary.clear();
            return;
        };
        let original = f64::from(*w) * f64::from(*h) * 4.0 / 1000.0;
        let jpeg = (!p.lossless).then(|| p.quality.unwrap_or(50).min(100) as u8);
        let compressed = ide_publish::bitmap_size(px, *w as usize, *h as usize, jpeg, p.deblocking)
            as f64
            / 1000.0;
        let percent = if original > 0.0 {
            (compressed / original * 100.0).floor()
        } else {
            0.0
        };
        let sizes = format!(
            "original = {original:.1} kb, compressed = {compressed:.1} kb, {percent}% of original"
        );
        self.summary = match jpeg {
            None => format!("Lossless: {sizes}"),
            Some(q) => format!("JPEG: quality = {q}: {sizes}"),
        };
    }
}

/// Draws Bitmap Properties as legacy 5.5's: the preview; the Options tab (name, source, date, size,
/// Allow smoothing, Compression, Photo's Quality: Use publish setting or Custom, Enable deblocking,
/// the Test line) and the ActionScript tab (linkage, runtime sharing); Update, Import…, Test;
/// Cancel, OK.
pub fn bitmap_dialog(
    ctx: &egui::Context,
    d: &mut BitmapDialog,
    publish_quality: u32,
    as3: bool,
) -> BitmapAnswer {
    if d.preview.is_none()
        && let Some((w, h, px)) = &d.pixels
    {
        let rgba: Vec<u8> = px
            .iter()
            .flat_map(|p| {
                let a = (p >> 24) as u8;
                let un = |c: u32| -> u8 {
                    let c = (c & 0xFF) as u8;
                    if a == 0 {
                        0
                    } else {
                        ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                    }
                };
                [un(p >> 16), un(p >> 8), un(*p), a]
            })
            .collect();
        let img = egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], &rgba);
        d.preview = Some(ctx.load_texture(
            "bitmap properties preview",
            img,
            egui::TextureOptions::LINEAR,
        ));
    }
    let mut open = true;
    let mut answer = BitmapAnswer::Open;
    egui::Window::new("Bitmap Properties")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show_modal(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // The preview, fitted.
                let (r, _) = ui.allocate_exact_size(egui::vec2(220.0, 320.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 0.0, egui::Color32::WHITE);
                if let Some(t) = &d.preview {
                    let s = t.size_vec2();
                    let k = (r.width() / s.x).min(r.height() / s.y).min(1.0);
                    let rect =
                        egui::Rect::from_min_size(r.min + egui::vec2(8.0, 8.0), s * k * 0.95);
                    ui.painter().image(
                        t.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
                ui.vertical(|ui| {
                    ui.set_width(420.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut d.actionscript, false, "Options");
                        ui.selectable_value(&mut d.actionscript, true, "ActionScript");
                    });
                    ui.separator();
                    let p = &mut d.props;
                    if !d.actionscript {
                        ui.add_sized([360.0, 18.0], egui::TextEdit::singleline(&mut p.name));
                        ui.label(&d.source);
                        ui.label(&d.date);
                        ui.label(&d.size_line);
                        ui.checkbox(&mut p.smoothing, "Allow smoothing");
                        ui.horizontal(|ui| {
                            ui.label("Compression:");
                            egui::ComboBox::from_id_salt("bitmap compression")
                                .selected_text(if p.lossless {
                                    "Lossless (PNG/GIF)"
                                } else {
                                    "Photo (JPEG)"
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut p.lossless, false, "Photo (JPEG)");
                                    ui.selectable_value(
                                        &mut p.lossless,
                                        true,
                                        "Lossless (PNG/GIF)",
                                    );
                                });
                        });
                        if !p.lossless {
                            ui.horizontal(|ui| {
                                ui.label("Quality:");
                                ui.vertical(|ui| {
                                    let mut custom = p.quality.is_some();
                                    ui.radio_value(
                                        &mut custom,
                                        false,
                                        format!("Use publish setting: {publish_quality}"),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.radio_value(&mut custom, true, "Custom:");
                                        let mut q = p.quality.unwrap_or(50);
                                        ui.add_enabled(
                                            custom,
                                            egui::DragValue::new(&mut q).range(0..=100),
                                        );
                                        p.quality = custom.then_some(q);
                                    });
                                    ui.add_enabled(
                                        p.quality.is_some(),
                                        egui::Checkbox::new(&mut p.deblocking, "Enable deblocking"),
                                    );
                                });
                            });
                        }
                        ui.add_space(8.0);
                        ui.label(&d.summary);
                    } else {
                        let f = crate::LinkageFor::bitmap(&p.name);
                        if let Some(b) = crate::linkage_groups(ui, &mut p.linkage, &f, as3) {
                            answer = BitmapAnswer::Class(b);
                        }
                    }
                });
                ui.vertical(|ui| {
                    let b = |ui: &mut egui::Ui, t: &str| {
                        ui.add_sized([74.0, 20.0], egui::Button::new(t)).clicked()
                    };
                    if b(ui, "Update") {
                        answer = BitmapAnswer::Update;
                    }
                    if b(ui, "Import…") {
                        answer = BitmapAnswer::Import;
                    }
                    if b(ui, "Test") {
                        d.test();
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.button("OK").ok_clicked() {
                    answer = BitmapAnswer::Ok(d.props.clone());
                }
                if ui.button("Cancel").cancel_clicked() {
                    answer = BitmapAnswer::Cancel;
                }
            });
        });
    if !open {
        answer = BitmapAnswer::Cancel;
    }
    answer
}

/// The class file Edit Class makes for `class` (a bound class, extending `base`), as legacy 5.5's
/// `boundClass_as3.as` / `boundClass_as2.as` templates lay it out (probe: `MyClip` extending
/// `flash.display.MovieClip` gave `package  {` … `public class MyClip extends MovieClip {`).
pub fn class_template(class: &str, base: &str, as3: bool) -> String {
    let (pkg, name) = class.rsplit_once('.').unwrap_or(("", class));
    let base_name = base.rsplit('.').next().unwrap_or(base);
    if as3 {
        format!(
            "package {pkg} {{\n\t\n\timport {base};\n\t\n\t\n\tpublic class {name} extends {base_name} {{\n\t\t\n\t\t\n\t\tpublic function {name}() {{\n\t\t\t// constructor code\n\t\t}}\n\t}}\n\t\n}}\n"
        )
    } else {
        let full = if pkg.is_empty() {
            name.to_owned()
        } else {
            class.to_owned()
        };
        format!(
            "\nclass {full} extends MovieClip {{\n\t\n\t// Constants:\t\n\tpublic static var CLASS_REF = {full};\n\tpublic static var LINKAGE_ID:String = \"{name}\";\n\n\t// UI Elements:\n\t\n\n\t// Initialization:\n\tprivate function {name}() {{\n\t\t// constructor code\n\t}}\n\t\n\tprivate function onLoad():Void {{ \n\t}}\n\n}}\n"
        )
    }
}

/// The name of the application the system opens `file` with, for a media item's Edit, which legacy
/// 5.5 labels "Edit with <application>". Looked up once per file extension (freedesktop's default
/// for the file's type); `None` where it can't be found, and the item is plain Edit.
#[cfg(not(target_arch = "wasm32"))]
pub fn default_app_name(file: &std::path::Path) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let ext = file.extension()?.to_string_lossy().to_lowercase();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(n) = cache.lock().ok()?.get(&ext) {
        return n.clone();
    }
    let name = lookup_default_app(file);
    cache.lock().ok()?.insert(ext, name.clone());
    name
}

#[cfg(all(
    not(target_arch = "wasm32"),
    not(any(target_os = "macos", target_os = "windows"))
))]
fn lookup_default_app(file: &std::path::Path) -> Option<String> {
    use std::process::Command;
    let run = |args: &[&std::ffi::OsStr]| {
        let o = Command::new("xdg-mime").args(args).output().ok()?;
        let s = String::from_utf8(o.stdout).ok()?.trim().to_owned();
        (o.status.success() && !s.is_empty()).then_some(s)
    };
    let mime = run(&["query".as_ref(), "filetype".as_ref(), file.as_os_str()])?;
    let desktop = run(&["query".as_ref(), "default".as_ref(), mime.as_ref()])?;
    let desktop = desktop.split(';').next()?.to_owned();
    let home = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/share"))
        });
    let dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let all = home
        .into_iter()
        .chain(dirs.split(':').map(std::path::PathBuf::from))
        .chain([std::path::PathBuf::from("/var/lib/snapd/desktop")]);
    for d in all {
        let Ok(text) = std::fs::read_to_string(d.join("applications").join(&desktop)) else {
            continue;
        };
        return desktop_name(&text);
    }
    None
}

#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "windows")
))]
fn lookup_default_app(_file: &std::path::Path) -> Option<String> {
    None
}

/// A .desktop file's unlocalized `Name` in its `[Desktop Entry]` group.
#[cfg_attr(any(target_os = "macos", target_os = "windows"), allow(dead_code))]
pub fn desktop_name(text: &str) -> Option<String> {
    let mut entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            entry = line == "[Desktop Entry]";
        } else if entry && let Some(v) = line.strip_prefix("Name=") {
            return Some(v.trim().to_owned()).filter(|v| !v.is_empty());
        }
    }
    None
}

/// Opens `file` with `app` (Edit with…), or with the system's own application for it.
#[cfg(not(target_arch = "wasm32"))]
pub fn launch(app: Option<&std::path::Path>, file: &std::path::Path) -> std::io::Result<()> {
    use std::process::Command;
    let Some(a) = app else {
        return crate::open_with_system(file);
    };
    let mut c = if cfg!(target_os = "macos") && a.extension().is_some_and(|e| e == "app") {
        let mut c = Command::new("open");
        c.arg("-a").arg(a);
        c
    } else {
        Command::new(a)
    };
    c.arg(crate::system_path(file))
        .spawn()
        .map(drop)
        .map_err(crate::not_started)
}

/// Video Properties on a video in the library: its name, its type (embedded or a video object for
/// ActionScript) and, embedded, its source.
pub struct VideoDialog {
    /// The video (its library name).
    pub item: String,
    pub name: String,
    /// Type: Embedded (synchronized with Timeline), else Video (ActionScript-controlled).
    pub embedded: bool,
    /// The item is embedded video (has frames) now.
    pub has_data: bool,
    /// The source lines: path, import date, size, frames.
    pub source: String,
    pub date: String,
    pub size_line: String,
    pub frames_line: String,
}

/// What Video Properties asked for.
pub enum VideoAnswer {
    Open,
    /// OK: the name and type.
    Ok(String, bool),
    Cancel,
    /// Update: the source file read again.
    Update,
    /// Import…: another FLV in its place.
    Import,
    /// Export…: the video as an FLV.
    Export,
}

/// An embedded video's Properties line, as legacy 5.5 words it: "320 x 240 pixels, 20.66 seconds,
/// 407.7 Kb of video data" (the Video Properties dialog's numbers). `None` for a video with no
/// data.
pub fn video_description(doc: &ide_model::Document, item: &str) -> Option<String> {
    let m = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(item))?;
    let v = m
        .video_data_href
        .as_ref()
        .and_then(|h| doc.other.get(&format!("bin/{h}")))
        .and_then(ide_xfl::video::decode)
        .filter(|v| !v.frames.is_empty())?;
    let bytes: usize = v.frames.iter().map(|f| f.1.len()).sum();
    let secs = (m.length.unwrap_or(v.length) * 100.0).floor() / 100.0;
    let size = match (m.width, m.height) {
        (Some(w), Some(h)) => format!("{w} x {h} pixels, "),
        _ => String::new(),
    };
    Some(format!(
        "{size}{secs:.2} seconds, {:.1} Kb of video data",
        bytes as f64 / 1024.0
    ))
}

impl VideoDialog {
    pub fn new(doc: &ide_model::Document, item: &str) -> Option<Self> {
        let m = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(item))?;
        let has_data = m.is_special != Some(true) || m.width.is_some();
        // "497 frames (20.66 seconds at 24.00 fps), 407.7 Kb of video data": the data file's
        // frames, the length cut to hundredths, the frames' bytes in KiB.
        let data = m
            .video_data_href
            .as_ref()
            .and_then(|h| doc.other.get(&format!("bin/{h}")));
        let frames_line = data
            .and_then(ide_xfl::video::decode)
            .filter(|v| !v.frames.is_empty())
            .map(|v| {
                let bytes: usize = v.frames.iter().map(|f| f.1.len()).sum();
                let secs = (m.length.unwrap_or(v.length) * 100.0).floor() / 100.0;
                format!(
                    "{} frames ({secs:.2} seconds at {:.2} fps), {:.1} Kb of video data",
                    v.frames.len(),
                    m.fps.unwrap_or(v.fps),
                    bytes as f64 / 1024.0
                )
            })
            .unwrap_or_default();
        Some(Self {
            item: item.to_owned(),
            name: item.to_owned(),
            embedded: has_data,
            has_data,
            source: m.source_external_filepath.clone().unwrap_or_default(),
            date: m
                .source_last_imported
                .map(|t| crate::sound::import_date(crate::sound::local_time(t)))
                .unwrap_or_default(),
            size_line: match (m.width, m.height) {
                (Some(w), Some(h)) => format!("{w} x {h} pixels"),
                _ => String::new(),
            },
            frames_line,
        })
    }
}

/// Draws Video Properties as legacy 5.5's: Symbol, Type (Embedded, or Video with its greyed "Bundle
/// source in SWF for mobile and devices"), the source lines of embedded video; OK, Cancel, Import…,
/// Update, Export…. Embedded video without frames can't be OK'd until Import… brings some.
pub fn video_dialog(ctx: &egui::Context, d: &mut VideoDialog) -> VideoAnswer {
    let mut open = true;
    let mut answer = VideoAnswer::Open;
    egui::Window::new("Video Properties")
        .id(egui::Id::new("video properties (item)"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show_modal(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(420.0);
                    egui::Grid::new("video item props")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label("Symbol:");
                            ui.add_sized([340.0, 18.0], egui::TextEdit::singleline(&mut d.name));
                            ui.end_row();
                            ui.label("Type:");
                            ui.vertical(|ui| {
                                ui.radio_value(
                                    &mut d.embedded,
                                    true,
                                    "Embedded (synchronized with Timeline)",
                                );
                                ui.radio_value(
                                    &mut d.embedded,
                                    false,
                                    "Video (ActionScript-controlled)",
                                );
                                if !d.embedded {
                                    let mut no = false;
                                    ui.add_enabled(
                                        false,
                                        egui::Checkbox::new(
                                            &mut no,
                                            "Bundle source in SWF for mobile and devices",
                                        ),
                                    );
                                }
                            });
                            ui.end_row();
                            ui.label("Source:");
                            ui.vertical(|ui| {
                                if d.embedded && d.has_data {
                                    for l in [&d.source, &d.date, &d.size_line, &d.frames_line] {
                                        if !l.is_empty() {
                                            ui.label(l.as_str());
                                        }
                                    }
                                }
                            });
                            ui.end_row();
                        });
                });
                ui.vertical(|ui| {
                    let w = [90.0, 20.0];
                    let can_ok = !d.embedded || d.has_data;
                    if ui
                        .add_enabled(can_ok, egui::Button::new("OK").min_size(w.into()))
                        .ok_clicked()
                    {
                        answer = VideoAnswer::Ok(d.name.trim().to_owned(), d.embedded);
                    }
                    if ui
                        .add(egui::Button::new("Cancel").min_size(w.into()))
                        .cancel_clicked()
                    {
                        answer = VideoAnswer::Cancel;
                    }
                    ui.add_space(12.0);
                    if ui
                        .add_enabled(
                            d.embedded,
                            egui::Button::new("Import...").min_size(w.into()),
                        )
                        .clicked()
                    {
                        answer = VideoAnswer::Import;
                    }
                    let update = d.has_data || !d.embedded;
                    if ui
                        .add_enabled(update, egui::Button::new("Update").min_size(w.into()))
                        .clicked()
                    {
                        answer = VideoAnswer::Update;
                    }
                    let export = d.embedded && d.has_data;
                    if ui
                        .add_enabled(export, egui::Button::new("Export...").min_size(w.into()))
                        .clicked()
                    {
                        answer = VideoAnswer::Export;
                    }
                });
            });
        });
    if !open {
        answer = VideoAnswer::Cancel;
    }
    answer
}

/// A compiled clip's Properties while open: its linkage.
pub struct ClipDialog {
    pub item: String,
    pub linkage: ide_command::library::ClipLinkage,
    /// Shown but not editable.
    pub identifier: String,
    pub class: String,
    pub base: String,
}

impl ClipDialog {
    pub fn new(doc: &ide_model::Document, item: &str) -> Option<Self> {
        let linkage = ide_command::library::clip_linkage(doc, item)?;
        let m = doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(item))?;
        Some(Self {
            item: item.to_owned(),
            linkage,
            identifier: m.linkage_identifier.clone().unwrap_or_default(),
            class: m.linkage_class_name.clone().unwrap_or_default(),
            base: m.linkage_base_class.clone().unwrap_or_default(),
        })
    }
}

/// Draws a compiled clip's Properties as legacy 5.5's Symbol Properties for one: ActionScript
/// Linkage (Export for ActionScript, Export in frame 1; Identifier, Class and Base Class shown,
/// greyed) and Runtime Shared Library (export, import, URL); OK, Cancel.
pub fn clip_dialog(
    ctx: &egui::Context,
    d: &mut ClipDialog,
) -> Answer<ide_command::library::ClipLinkage> {
    let mut open = true;
    let mut answer = Answer::Open;
    egui::Window::new("Symbol Properties")
        .id(egui::Id::new("compiled clip properties"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show_modal(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(360.0);
                    let l = &mut d.linkage;
                    ui.group(|ui| {
                        ui.set_width(ui.available_width());
                        ui.label("ActionScript Linkage");
                        egui::Grid::new("clip linkage")
                            .num_columns(2)
                            .min_col_width(80.0)
                            .show(ui, |ui| {
                                ui.label("");
                                ui.add_enabled(
                                    !l.import_for_rs,
                                    egui::Checkbox::new(
                                        &mut l.export_for_as,
                                        "Export for ActionScript",
                                    ),
                                );
                                ui.end_row();
                                ui.label("");
                                ui.add_enabled(
                                    l.export_for_as,
                                    egui::Checkbox::new(
                                        &mut l.export_in_first_frame,
                                        "Export in frame 1",
                                    ),
                                );
                                ui.end_row();
                                for (label, v) in [
                                    ("Identifier:", &d.identifier),
                                    ("Class:", &d.class),
                                    ("Base Class:", &d.base),
                                ] {
                                    ui.add_enabled(false, egui::Label::new(label));
                                    let mut v = v.clone();
                                    ui.add_enabled(false, egui::TextEdit::singleline(&mut v));
                                    ui.end_row();
                                }
                            });
                    });
                    ui.group(|ui| {
                        ui.set_width(ui.available_width());
                        ui.label("Runtime Shared Library");
                        egui::Grid::new("clip rsl")
                            .num_columns(2)
                            .min_col_width(80.0)
                            .show(ui, |ui| {
                                ui.label("");
                                if ui
                                    .add_enabled(
                                        !l.import_for_rs,
                                        egui::Checkbox::new(
                                            &mut l.export_for_rs,
                                            "Export for runtime sharing",
                                        ),
                                    )
                                    .changed()
                                    && l.export_for_rs
                                {
                                    l.export_for_as = true;
                                }
                                ui.end_row();
                                ui.label("");
                                ui.add_enabled(
                                    !l.export_for_as,
                                    egui::Checkbox::new(
                                        &mut l.import_for_rs,
                                        "Import for runtime sharing",
                                    ),
                                );
                                ui.end_row();
                                // Editable whatever is ticked, as in legacy 5.5 (kept only with
                                // sharing).
                                ui.label("URL:");
                                ui.text_edit_singleline(&mut l.url);
                                ui.end_row();
                            });
                    });
                });
                ui.vertical(|ui| {
                    let w = [90.0, 20.0];
                    if ui
                        .add(egui::Button::new("OK").min_size(w.into()))
                        .ok_clicked()
                    {
                        answer = Answer::Ok(d.linkage.clone());
                    }
                    if ui
                        .add(egui::Button::new("Cancel").min_size(w.into()))
                        .cancel_clicked()
                    {
                        answer = Answer::Cancel;
                    }
                });
            });
        });
    if !open {
        answer = Answer::Cancel;
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe's Edit Class on MyClip (a movie clip) in an AS3 document, line by line.
    #[test]
    fn class_template_as_legacy() {
        let t = class_template("MyClip", "flash.display.MovieClip", true);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[0], "package  {");
        assert_eq!(lines[2], "\timport flash.display.MovieClip;");
        assert_eq!(lines[5], "\tpublic class MyClip extends MovieClip {");
        assert_eq!(lines[8], "\t\tpublic function MyClip() {");
        assert_eq!(lines[9], "\t\t\t// constructor code");
        assert_eq!(lines.len(), 14);
        let t = class_template("a.b.C", "flash.display.Sprite", true);
        assert!(t.starts_with("package a.b {") && t.contains("public class C extends Sprite {"));
    }

    /// Edit's "Edit with <application>" takes the .desktop file's own Name, not a
    /// localized one or another group's.
    #[test]
    fn desktop_entry_name() {
        let text = "[Desktop Entry]\nName[de]=Bildbetrachter\nName=Image Viewer\nExec=x %U\n\
                    [Desktop Action new]\nName=New Window\n";
        assert_eq!(desktop_name(text).as_deref(), Some("Image Viewer"));
        assert_eq!(desktop_name("[Desktop Action a]\nName=A\n"), None);
    }
}

#[cfg(test)]
mod edit_frame_tests {
    /// 0 typed keeps the frame there was.
    #[test]
    fn zero_is_ignored() {
        let typed = |t: &str| {
            let ctx = egui::Context::default();
            let mut frame = 7;
            let mut at = egui::Pos2::ZERO;
            let mut step = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    at = super::edit_frame(ui, &mut frame).rect.center();
                });
                out.textures_delta.clear();
                at
            };
            step(vec![]);
            let pos = step(vec![]);
            for pressed in [true, false] {
                step(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]);
            }
            step(vec![]);
            step(vec![egui::Event::Text(t.into())]);
            step(vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]);
            step(vec![]);
            frame
        };
        assert_eq!(typed("5"), 5);
        assert_eq!(typed("99999"), 99999);
        assert_eq!(typed("0"), 7);
    }
}
