//! Window ▸ Other Panels ▸ Strings (Ctrl+F11): legacy 5.5's Strings panel (its `IDS_STRINGS_*`
//! wording): Stage language, Settings…, Import XML…, the selected dynamic or input text field's ID
//! and string (Apply), and the table of IDs with a column a language. The settings live in the
//! document; the strings in XLIFF files beside it (`ide_command::strings`), written when it is
//! saved.

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_command::ElementPath;
use ide_command::strings::{self as st, Replace, Settings};
use ide_model::PageElement;

use crate::session::Session;

/// The Settings dialog while it is open.
struct SettingsDialog {
    s: Settings,
    /// The selected entries of the two lists.
    pick: Option<String>,
    active: Option<String>,
    custom: String,
}

/// The panel's state.
#[derive(Default)]
pub struct StringsPanel {
    settings: Option<SettingsDialog>,
    /// The ID and String fields, for the field they were filled from.
    id: String,
    text: String,
    shown_for: Option<ElementPath>,
    /// Apply has added a string without a field: the keyboard goes back to ID.
    focus_id: bool,
    /// A table cell being edited: row, language (empty: its ID).
    editing: Option<(usize, String, String)>,
    /// Import XML's "Language of file:" dialog while it is open: the language picked.
    import_dialog: Option<String>,
    /// The language the file being picked goes into.
    import_lang: Option<String>,
}

/// What the panel asks the app to do.
pub enum StringsAct {
    /// Import XML…: pick a file.
    ImportXml,
}

/// The one dynamic or input text field selected; `None` with nothing selected, when a string
/// can be added without a field (`Err`: the panel's message).
fn selected_field(s: &Session) -> Result<Option<(ElementPath, ide_model::Text)>, &'static str> {
    match &s.selection[..] {
        [] if s.parts.is_empty() => Ok(None),
        [er] => {
            let p = s.path(*er);
            match ide_command::element(&s.doc, &p) {
                Some(PageElement::Text(t)) if t.kind == "DOMStaticText" => {
                    Err("Static text cannot have an ID associated with it.")
                }
                Some(PageElement::Text(t)) => Ok(Some((p, t.clone()))),
                _ => Err("Current selection cannot have an ID associated with it."),
            }
        }
        _ => Err("Current selection cannot have an ID associated with it."),
    }
}

fn field_text(t: &ide_model::Text) -> String {
    ide_command::text::chars(t).iter().map(|c| c.0).collect()
}

impl StringsPanel {
    pub fn show(&mut self, ui: &mut egui::Ui, s: &mut Session) -> Option<StringsAct> {
        let mut act = None;
        let set = Settings::of(&s.doc);
        let codes = set.codes();
        let any = !codes.is_empty();
        // Stage language.
        ui.horizontal(|ui| {
            ui.label("Stage language:");
            let cur = set.stage.clone().unwrap_or_default();
            let mut pick = cur.clone();
            ui.add_enabled_ui(any, |ui| {
                egui::ComboBox::from_id_salt("strings stage language")
                    .selected_text(
                        set.languages
                            .iter()
                            .find(|l| st::code(l) == cur)
                            .cloned()
                            .unwrap_or_default(),
                    )
                    .show_ui(ui, |ui| {
                        for l in &set.languages {
                            ui.selectable_value(&mut pick, st::code(l).to_owned(), l);
                        }
                    })
                    .response
                    .on_hover_text("Select language for Stage/Test Movie");
            });
            if pick != cur {
                let c = st::set_stage_language(&s.doc, &s.strings, &pick);
                if let Err(e) = s.edit("Stage Language", c) {
                    log::warn!("Strings: {e}");
                }
                self.shown_for = None;
            }
        });
        ui.horizontal(|ui| {
            if ui
                .button("Settings...")
                .on_hover_text("Edit settings")
                .clicked()
            {
                self.settings = Some(SettingsDialog {
                    s: set.clone(),
                    pick: None,
                    active: None,
                    custom: String::new(),
                });
            }
            if ui
                .add_enabled(any, egui::Button::new("Import XML..."))
                .on_hover_text("Import XML file")
                .clicked()
            {
                // Legacy 5.5 asks for the language first, then for the file.
                self.import_dialog = codes.first().cloned();
            }
        });
        ui.separator();
        ui.label("Stage text selection");
        match selected_field(s) {
            Err(why) => {
                ui.weak(why);
            }
            Ok(field) => {
                match &field {
                    Some((path, t)) if self.shown_for.as_ref() != Some(path) => {
                        self.id = t.localization_string_id.clone().unwrap_or_default();
                        self.text = field_text(t);
                        self.shown_for = Some(path.clone());
                    }
                    // The field is no longer selected: what it showed goes with it.
                    None if self.shown_for.take().is_some() => {
                        self.id.clear();
                        self.text.clear();
                    }
                    _ => {}
                }
                let mut apply = false;
                egui::Grid::new("strings selection")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("ID:");
                        let id = ui
                            .add(egui::TextEdit::singleline(&mut self.id).desired_width(200.0))
                            .on_hover_text("String identifier");
                        if std::mem::take(&mut self.focus_id) {
                            id.request_focus();
                        }
                        // Enter applies (in String it starts a new line).
                        apply =
                            any && id.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.end_row();
                        ui.label("String:");
                        ui.add(
                            egui::TextEdit::multiline(&mut self.text)
                                .desired_rows(3)
                                .desired_width(200.0),
                        )
                        .on_hover_text("String");
                        ui.end_row();
                    });
                apply |= ui
                    .add_enabled(any, egui::Button::new("Apply"))
                    .on_hover_text("Apply")
                    .clicked();
                if apply {
                    self.apply(s, field.as_ref().map(|(p, t)| (p, t)));
                }
            }
        }
        ui.separator();
        self.table(ui, s, &codes);
        if let Some(d) = &mut self.settings {
            let mut close = None;
            egui::Window::new("Settings")
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show_modal(ui.ctx(), |ui| close = settings_ui(ui, d));
            match close {
                Some(true) => {
                    let d = self.settings.take().expect("open");
                    if !d.s.languages.is_empty()
                        && d.s.replace != Replace::Stage
                        && d.s.default.is_none()
                    {
                        s.notice = Some("Please select the default runtime language.".into());
                        self.settings = Some(d);
                    } else if let Err(e) = s.edit("Strings Settings", st::set_settings(&d.s)) {
                        log::warn!("Strings: {e}");
                    }
                }
                Some(false) => self.settings = None,
                None => {}
            }
        }
        if let Some(a) = self.import_dialog(ui.ctx(), s) {
            act = Some(a);
        }
        act
    }

    /// Apply, as legacy 5.5 does it. With a field: it gets the ID, and the string goes in the table
    /// for the stage language and into every other field with that ID; an ID the table has gives
    /// the field its string instead, unless another one was typed. Without a field: the string is
    /// added, or replaces the one the ID has.
    fn apply(&mut self, s: &mut Session, field: Option<(&ElementPath, &ide_model::Text)>) {
        let id = self.id.trim().to_owned();
        self.shown_for = None;
        if id.is_empty() {
            let has_id = field.is_some_and(|(_, t)| {
                (t.localization_string_id.as_ref()).is_some_and(|i| !i.is_empty())
            });
            // A field keeps the ID it has; with nothing typed at all there is nothing to do.
            if !has_id && !self.text.is_empty() {
                s.notice = Some("Please enter an ID.".into());
                self.shown_for = field.map(|(p, _)| p.clone());
            }
            return;
        }
        let set = Settings::of(&s.doc);
        let stage = set.stage.clone().unwrap_or_else(|| "en".into());
        let had = s.strings.get(&id, &stage).unwrap_or_default().to_owned();
        let typed = field.map_or(!self.text.is_empty(), |(_, t)| field_text(t) != self.text);
        let text = if typed || had.is_empty() {
            self.text.clone()
        } else {
            had
        };
        if let Some(c) = st::set_fields(&s.doc, &id, None, Some(&text), field.map(|f| f.0))
            && let Err(e) = s.edit("Strings", c)
        {
            log::warn!("Strings: {e}");
            return;
        }
        s.strings.set(&id, &stage, &text);
        for code in set.codes() {
            if s.strings.get(&id, &code).is_none() {
                s.strings.set(&id, &code, "");
            }
        }
        s.dirty = true;
        if field.is_none() {
            self.id.clear();
            self.text.clear();
            self.focus_id = true;
        }
    }

    /// A table cell's edit done: a string, or (`lang` empty) the ID, which its fields take
    /// too; one another row has is refused.
    fn cell_done(&mut self, s: &mut Session, row: usize, lang: &str, text: &str) {
        let Some(id) = s.strings.rows.get(row).map(|x| x.0.clone()) else {
            return;
        };
        let stage = Settings::of(&s.doc).stage;
        let cmd = if lang.is_empty() {
            let to = text.trim();
            if to == id || to.is_empty() {
                return;
            }
            if !s.strings.rename(&id, to) {
                s.notice = Some(
                    "The ID you have entered is already in use.  Please enter an unique ID.".into(),
                );
                return;
            }
            st::set_fields(&s.doc, &id, Some(to), None, None)
        } else {
            if s.strings.get(&id, lang) == Some(text) {
                return;
            }
            s.strings.set(&id, lang, text);
            // The stage language's string shows in its fields.
            (stage.as_deref() == Some(lang))
                .then(|| st::set_fields(&s.doc, &id, None, Some(text), None))
                .flatten()
        };
        self.strings_changed(s, cmd);
    }

    /// Delete or Backspace on a row: its strings go, and its fields, which keep the ID, are emptied
    /// (legacy 5.5).
    fn delete_row(&mut self, s: &mut Session, row: usize) {
        let Some(id) = s.strings.rows.get(row).map(|x| x.0.clone()) else {
            return;
        };
        s.strings.remove(&id);
        let cmd = st::set_fields(&s.doc, &id, None, Some(""), None);
        self.strings_changed(s, cmd);
    }

    fn strings_changed(&mut self, s: &mut Session, fields: Option<ide_command::Command>) {
        s.dirty = true;
        self.shown_for = None;
        if let Some(c) = fields
            && let Err(e) = s.edit("Strings", c)
        {
            log::warn!("Strings: {e}");
        }
    }

    /// The table: ID, then a column a language; a click selects a cell (Delete takes its row out),
    /// another one edits it.
    fn table(&mut self, ui: &mut egui::Ui, s: &mut Session, codes: &[String]) {
        let mut done: Option<(usize, String, String)> = None;
        let mut delete = None;
        // ID, then a column a language: the header's column edges can be dragged; a cell too
        // narrow for its text ends in "…", the full text as a tooltip.
        let mut cols =
            crate::table::Columns::load(ui.ctx(), "strings table", &vec![90.0; codes.len() + 1]);
        let row_h = ui.spacing().interact_size.y;
        let mut labels = vec!["ID"];
        labels.extend(codes.iter().map(String::as_str));
        egui::ScrollArea::both()
            .id_salt("strings table")
            .max_height(200.0)
            .show(ui, |ui| {
                ui.set_min_width(cols.total());
                let w = cols.total().max(ui.available_width());
                let (head, _) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::hover());
                cols.header(ui, head, head.left(), &labels, None);
                let text_color = ui.visuals().text_color();
                for (r, (id, m)) in s.strings.rows.iter().enumerate() {
                    let editing_row = self.editing.as_ref().is_some_and(|e| e.0 == r);
                    let h = if editing_row { row_h * 2.0 } else { row_h };
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
                    if r % 2 == 1 {
                        ui.painter()
                            .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                    }
                    // The ID (its language is empty), then the strings.
                    for (k, c) in std::iter::once("")
                        .chain(codes.iter().map(String::as_str))
                        .enumerate()
                    {
                        let cell = cols.cell(rect, rect.left(), k, false);
                        match &mut self.editing {
                            Some((er, ec, text)) if *er == r && ec == c => {
                                let edit = if c.is_empty() {
                                    egui::TextEdit::singleline(text)
                                } else {
                                    egui::TextEdit::multiline(text).desired_rows(2)
                                };
                                let resp = ui.put(cell.expand2(egui::vec2(3.0, 0.0)), edit);
                                if resp.lost_focus() {
                                    done = Some((r, c.to_owned(), text.clone()));
                                } else {
                                    resp.request_focus();
                                }
                            }
                            _ => {
                                let v = if c.is_empty() {
                                    id.clone()
                                } else {
                                    m.get(c).cloned().unwrap_or_default()
                                };
                                let at = egui::Id::new(("strings-edit", r, k));
                                let picked = ui.memory(|m| m.has_focus(at));
                                let resp = ui.interact(cell, at, egui::Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        cell.expand(2.0),
                                        2.0,
                                        ui.visuals().widgets.hovered.weak_bg_fill,
                                    );
                                }
                                crate::table::text_cell(
                                    ui,
                                    ui.painter(),
                                    cell,
                                    &v,
                                    text_color,
                                    egui::Id::new(("strings-cell", r, k)),
                                );
                                if picked {
                                    ui.painter().rect_stroke(
                                        cell.expand(2.0),
                                        0.0,
                                        egui::Stroke::new(1.5, text_color),
                                        egui::StrokeKind::Inside,
                                    );
                                    if ui.input(|i| {
                                        i.key_pressed(egui::Key::Delete)
                                            || i.key_pressed(egui::Key::Backspace)
                                    }) {
                                        delete = Some(r);
                                    }
                                }
                                if resp.clicked() && picked {
                                    self.editing = Some((r, c.to_owned(), v));
                                } else if resp.clicked() {
                                    resp.request_focus();
                                }
                            }
                        }
                    }
                }
            });
        if let Some((r, c, text)) = done {
            self.editing = None;
            self.cell_done(s, r, &c, &text);
        }
        if let Some(r) = delete {
            self.delete_row(s, r);
        }
    }

    /// Import XML's dialog ("Language of file:", the active languages; OK, Cancel), as legacy
    /// 5.5's; OK asks for the file.
    fn import_dialog(&mut self, ctx: &egui::Context, s: &Session) -> Option<StringsAct> {
        let pick = self.import_dialog.as_mut()?;
        let set = Settings::of(&s.doc);
        let mut done = None;
        crate::modal::alert(ctx, "strings import xml", |ui| {
            ui.vertical_centered(|ui| ui.strong("Import XML"));
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label("Language of file:");
                    egui::ComboBox::from_id_salt("strings import language")
                        .width(180.0)
                        .selected_text(
                            set.languages
                                .iter()
                                .find(|l| st::code(l) == pick.as_str())
                                .cloned()
                                .unwrap_or_default(),
                        )
                        .show_ui(ui, |ui| {
                            for l in &set.languages {
                                ui.selectable_value(pick, st::code(l).to_owned(), l);
                            }
                        });
                });
                ui.vertical(|ui| {
                    if ui.button("OK").ok_clicked() {
                        done = Some(true);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        done = Some(false);
                    }
                });
            });
        });
        let ok = done?;
        let lang = self.import_dialog.take();
        if ok {
            self.import_lang = lang;
            return Some(StringsAct::ImportXml);
        }
        None
    }

    /// Import XML…: the file's strings into the language picked in its dialog, whatever the file
    /// says it is, replacing strings without asking and adding new IDs; the stage language's fields
    /// show them. Legacy 5.5 doesn't undo it.
    pub fn import(&mut self, s: &mut Session, bytes: &[u8]) -> Result<String, String> {
        let lang = self.import_lang.take().ok_or("No language picked.")?;
        let (_, rows) = st::parse_xliff(bytes).ok_or("Not an XLIFF file.")?;
        let n = rows.len();
        for (id, text) in rows {
            s.strings.set(&id, &lang, &text);
        }
        s.dirty = true;
        if Settings::of(&s.doc).stage.as_deref() == Some(lang.as_str()) {
            let cmd = st::set_stage_language(&s.doc, &s.strings, &lang);
            s.change_quietly(cmd);
        }
        self.shown_for = None;
        Ok(format!("Imported {n} strings for {lang}"))
    }
}

/// The Settings dialog's body; `Some(true)` OK, `Some(false)` Cancel.
fn settings_ui(ui: &mut egui::Ui, d: &mut SettingsDialog) -> Option<bool> {
    let mut out = None;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.label("Languages:");
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("strings languages")
                    .max_height(120.0)
                    .show(ui, |ui| {
                        ui.set_width(160.0);
                        for l in st::LANGUAGES {
                            if ui
                                .selectable_label(d.pick.as_deref() == Some(*l), *l)
                                .clicked()
                            {
                                d.pick = Some((*l).to_owned());
                            }
                        }
                    });
            });
            ui.label("Custom language:");
            ui.add(egui::TextEdit::singleline(&mut d.custom).desired_width(160.0));
        });
        ui.vertical(|ui| {
            ui.add_space(30.0);
            if ui.button("Add >>").clicked() {
                let l = if d.custom.trim().is_empty() {
                    d.pick.clone()
                } else {
                    Some(d.custom.trim().to_owned())
                };
                if let Some(l) = l
                    && !d.s.languages.contains(&l)
                {
                    d.s.languages.push(l);
                    d.s.languages.sort();
                }
                d.custom.clear();
            }
            if ui.button("<< Remove").clicked()
                && let Some(a) = d.active.take()
            {
                d.s.languages.retain(|l| *l != a);
                if d.s.default.as_ref() == Some(&a) {
                    d.s.default = None;
                }
            }
        });
        ui.vertical(|ui| {
            ui.label("Active languages:");
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_min_size(egui::vec2(160.0, 120.0));
                for l in &d.s.languages {
                    if ui
                        .selectable_label(d.active.as_ref() == Some(l), l)
                        .clicked()
                    {
                        d.active = Some(l.clone());
                    }
                }
            });
        });
        ui.vertical(|ui| {
            ui.set_min_width(80.0);
            let w = egui::vec2(76.0, 0.0);
            if ui.add(egui::Button::new("OK").min_size(w)).ok_clicked() {
                out = Some(true);
            }
            if ui
                .add(egui::Button::new("Cancel").min_size(w))
                .cancel_clicked()
            {
                out = Some(false);
            }
        });
    });
    ui.horizontal(|ui| {
        ui.label("Replace strings:");
        ui.vertical(|ui| {
            ui.radio_value(&mut d.s.replace, Replace::Auto, "automatically at runtime");
            ui.radio_value(
                &mut d.s.replace,
                Replace::Stage,
                "manually using stage language",
            );
            ui.radio_value(
                &mut d.s.replace,
                Replace::Custom,
                "via ActionScript at runtime",
            );
        });
    });
    let runtime = d.s.replace != Replace::Stage;
    ui.add_enabled_ui(runtime, |ui| {
        ui.horizontal(|ui| {
            ui.label("Default runtime language:");
            egui::ComboBox::from_id_salt("strings default language")
                .selected_text(
                    d.s.default
                        .clone()
                        .unwrap_or_else(|| "‹Select a language›".into()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.s.default, None, "‹Select a language›");
                    for l in d.s.languages.clone() {
                        ui.selectable_value(&mut d.s.default, Some(l.clone()), l);
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("URL:");
            ui.add(egui::TextEdit::singleline(&mut d.s.url).desired_width(260.0))
                .on_hover_text("Set runtime XML location");
        });
    });
    out
}
