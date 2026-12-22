//! Edit ▸ Find and Replace (Ctrl+F) and Edit ▸ Find Next (F3): legacy 5.5's floating FIND AND
//! REPLACE panel: Search in, For (Text, Font, Color, Symbol, Sound, Video, Bitmap) with each one's
//! settings, Live edit, Find Next / Find All / Replace / Replace All, the results (Location,
//! Matched Items, Type) and a status line.
//! The searching is `ide_command::find`.

use ide_command::find::{
    self, ColorQuery, FontChange, FontQuery, FontStyle, Found, ItemKind, Query, Replacement, Scope,
    TextQuery,
};

use crate::movie_explorer::{ExplorerAct, Target as Go};
use crate::session::Session;

/// The For list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Text,
    Font,
    Color,
    Symbol,
    Sound,
    Video,
    Bitmap,
}

impl For {
    const ALL: [For; 7] = [
        For::Text,
        For::Font,
        For::Color,
        For::Symbol,
        For::Sound,
        For::Video,
        For::Bitmap,
    ];

    fn label(self) -> &'static str {
        match self {
            For::Text => "Text",
            For::Font => "Font",
            For::Color => "Color",
            For::Symbol => "Symbol",
            For::Sound => "Sound",
            For::Video => "Video",
            For::Bitmap => "Bitmap",
        }
    }

    fn item(self) -> Option<ItemKind> {
        match self {
            For::Symbol => Some(ItemKind::Symbol),
            For::Sound => Some(ItemKind::Sound),
            For::Video => Some(ItemKind::Video),
            For::Bitmap => Some(ItemKind::Bitmap),
            _ => None,
        }
    }
}

/// The panel's state, kept while it is closed.
pub struct FindReplace {
    pub open: bool,
    current_scene: bool,
    what: For,
    text: TextQuery,
    replace_text: String,
    // Font: what to look for (each part only when ticked) and what to put instead.
    font_on: bool,
    font: String,
    style_on: bool,
    style: FontStyle,
    size_on: bool,
    size_min: f64,
    size_max: f64,
    new_font_on: bool,
    new_font: String,
    new_style_on: bool,
    new_style: FontStyle,
    new_size_on: bool,
    new_size: f64,
    // Color.
    color: String,
    new_color: String,
    in_text: bool,
    in_fills: bool,
    in_strokes: bool,
    // Symbol, Sound, Video, Bitmap.
    item: String,
    new_item: String,
    live_edit: bool,
    results: Vec<Found>,
    /// The row Find Next stopped at (or the one clicked).
    at: Option<usize>,
    status: String,
}

impl Default for FindReplace {
    /// Legacy 5.5's panel as it first opens: Current Document, Text, the four places ticked;
    /// Font ticked (`_sans`); colours red; "Ready.".
    fn default() -> Self {
        Self {
            open: false,
            current_scene: false,
            what: For::Text,
            text: TextQuery::default(),
            replace_text: String::new(),
            font_on: true,
            font: "_sans".into(),
            style_on: false,
            style: FontStyle::Plain,
            size_on: false,
            size_min: 12.0,
            size_max: 12.0,
            new_font_on: true,
            new_font: "_sans".into(),
            new_style_on: false,
            new_style: FontStyle::Plain,
            new_size_on: false,
            new_size: 12.0,
            color: "#FF0000".into(),
            new_color: "#FF0000".into(),
            in_text: true,
            in_fills: true,
            in_strokes: true,
            item: String::new(),
            new_item: String::new(),
            live_edit: false,
            results: Vec::new(),
            at: None,
            status: "Ready.".into(),
        }
    }
}

/// Legacy 5.5's message when Find Next runs off the end.
const END_OF_DOC: &str =
    "The end of of the document was reached.\nThe search will continue from the start.";

impl FindReplace {
    fn scope(&self, s: &Session) -> Scope {
        if self.current_scene {
            Scope::Scene(s.current_scene())
        } else {
            Scope::Document
        }
    }

    /// Whether Find Next has something to look for.
    pub fn ready(&self) -> bool {
        match self.what {
            For::Text => !self.text.find.is_empty(),
            For::Font | For::Color => true,
            _ => !self.item.is_empty(),
        }
    }

    fn query(&self) -> Option<Query> {
        Some(match self.what {
            For::Text => Query::Text(self.text.clone()),
            For::Font => Query::Font(FontQuery {
                family: self.font_on.then(|| self.font.clone()),
                style: self.style_on.then_some(self.style),
                size: self.size_on.then(|| {
                    (
                        self.size_min.min(self.size_max),
                        self.size_max.max(self.size_min),
                    )
                }),
            }),
            For::Color => Query::Color(ColorQuery {
                color: self.color.clone(),
                text: self.in_text,
                fills: self.in_fills,
                strokes: self.in_strokes,
            }),
            w => {
                if self.item.is_empty() {
                    return None;
                }
                Query::Item(w.item()?, self.item.clone())
            }
        })
    }

    fn replacement(&self) -> Option<Replacement> {
        Some(match self.what {
            For::Text => Replacement::Text(self.replace_text.clone()),
            For::Font => Replacement::Font(FontChange {
                family: self.new_font_on.then(|| self.new_font.clone()),
                style: self.new_style_on.then_some(self.new_style),
                size: self.new_size_on.then_some(self.new_size),
            }),
            For::Color => Replacement::Color(self.new_color.clone()),
            _ => {
                if self.new_item.is_empty() {
                    return None;
                }
                Replacement::Item(self.new_item.clone())
            }
        })
    }

    fn search(&mut self, s: &Session) -> Option<Vec<Found>> {
        let q = self.query()?;
        match find::find(
            &s.doc,
            self.scope(s),
            &q,
            s.renderer.fonts().map(|f| f.as_ref()),
        ) {
            Ok(r) => Some(r),
            Err(e) => {
                self.status = e;
                None
            }
        }
    }

    /// Find All: every match listed.
    pub fn find_all(&mut self, s: &mut Session) {
        self.status = "Searching...".into();
        let Some(rows) = self.search(s) else { return };
        self.at = None;
        if rows.is_empty() {
            self.results.clear();
            self.status = "No items found.".into();
            s.notice = Some("No items found.".into());
            return;
        }
        self.status = find::found_status(rows.len());
        self.results = rows;
    }

    /// Find Next (also Edit ▸ Find Next): the match after the last one found, shown and selected;
    /// past the last one, legacy 5.5's notice and the first again.
    pub fn find_next(&mut self, s: &mut Session) {
        let Some(rows) = self.search(s) else { return };
        if rows.is_empty() {
            self.results.clear();
            self.at = None;
            self.status = "No items found.".into();
            s.notice = Some("No items found.".into());
            return;
        }
        let last = self
            .at
            .and_then(|i| self.results.get(i))
            .and_then(|f| rows.iter().position(|r| r.target == f.target));
        let next = match last {
            Some(i) if i + 1 < rows.len() => i + 1,
            Some(_) => {
                s.notice = Some(END_OF_DOC.into());
                0
            }
            None => 0,
        };
        self.status = find::found_status(rows.len());
        self.results = rows;
        self.at = Some(next);
        self.go(s, next);
    }

    /// Replace: the match found last replaced (one History step), then on to the next.
    fn replace(&mut self, s: &mut Session) {
        let (Some(q), Some(with)) = (self.query(), self.replacement()) else {
            return;
        };
        let Some(f) = self.at.and_then(|i| self.results.get(i)).cloned() else {
            self.find_next(s);
            return;
        };
        let Some(rows) = self.search(s) else { return };
        let Some(i) = rows.iter().position(|r| r.target == f.target) else {
            self.at = None;
            self.find_next(s);
            return;
        };
        if !find::replaceable(&s.doc, &rows[i].target) {
            // A component's Boolean, List…: only found; on to the next.
            self.results = rows;
            self.at = Some(i);
            self.find_next(s);
            return;
        }
        match find::replace(
            &s.doc,
            &rows[i],
            &q,
            &with,
            s.renderer.fonts().map(|f| f.as_ref()),
            crate::session::now(),
        ) {
            Ok(cmd) => {
                if let Err(e) = s.edit("Replace", cmd) {
                    self.status = e;
                    return;
                }
            }
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        }
        // On from the replaced one (which, as text, is now the next match's place).
        self.at = i.checked_sub(1);
        self.results = rows;
        if self.at.is_none() {
            self.results.clear();
        }
        self.find_next(s);
    }

    /// Replace All: every match replaced as one History step; the rows as they were.
    fn replace_all(&mut self, s: &mut Session) {
        let (Some(q), Some(with)) = (self.query(), self.replacement()) else {
            return;
        };
        self.status = "Searching...".into();
        let r = find::replace_all(
            &s.doc,
            self.scope(s),
            &q,
            &with,
            s.renderer.fonts().map(|f| f.as_ref()),
            crate::session::now(),
        );
        match r {
            Ok((_, rows)) if rows.is_empty() => {
                self.results.clear();
                self.status = "No items found.".into();
                s.notice = Some("No items found.".into());
            }
            Ok((cmd, rows)) => {
                if let Err(e) = s.edit("Replace All", cmd) {
                    self.status = e;
                    return;
                }
                self.status = find::replaced_status(rows.len());
                self.results = rows;
                self.at = None;
            }
            Err(e) => self.status = e,
        }
    }

    /// Shows row `i` on the stage: its timeline and frame, the element selected (with Live
    /// edit, a text match selected in its field).
    fn go(&mut self, s: &mut Session, i: usize) {
        let Some(f) = self.results.get(i).cloned() else {
            return;
        };
        let (timeline, layer, frame) = f.target.frame(&s.doc);
        match f.target.element() {
            Some(p) => {
                s.explore(ExplorerAct::Go(Go::Element {
                    timeline: p.timeline.clone(),
                    layer: p.layer,
                    keyframe: p.keyframe,
                    element: p.element[0],
                    frame,
                }));
                if self.live_edit
                    && let find::Target::TextField(p, (a, b)) = &f.target
                    && p.element.len() == 1
                {
                    s.text_begin(p.clone(), *b);
                    if let Some(e) = &mut s.text_edit {
                        e.anchor = *a;
                    }
                }
            }
            None => {
                s.explore(ExplorerAct::Go(Go::Frame {
                    timeline,
                    layer: None,
                    frame,
                }));
                let _ = layer;
            }
        }
    }

    /// The panel, while it is open.
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Session) {
        if !self.open {
            return;
        }
        let mut open = true;
        let mut act: Option<&'static str> = None;
        let mut clicked: Option<usize> = None;
        egui::Window::new("Find and Replace")
            .id(egui::Id::new("find and replace panel"))
            .open(&mut open)
            .default_width(560.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(400.0);
                        self.settings(ui, s);
                    });
                    ui.vertical(|ui| {
                        let w = egui::vec2(100.0, 0.0);
                        for label in ["Find Next", "Find All"] {
                            if ui.add(egui::Button::new(label).min_size(w)).clicked() {
                                act = Some(label);
                            }
                        }
                        ui.add_space(10.0);
                        for label in ["Replace", "Replace All"] {
                            if ui.add(egui::Button::new(label).min_size(w)).clicked() {
                                act = Some(label);
                            }
                        }
                    });
                });
                ui.checkbox(&mut self.live_edit, "Live edit");
                clicked = self.table(ui);
                ui.label(&self.status);
            });
        if !open {
            self.open = false;
        }
        match act {
            Some("Find Next") => self.find_next(s),
            Some("Find All") => self.find_all(s),
            Some("Replace") => self.replace(s),
            Some("Replace All") => self.replace_all(s),
            _ => {}
        }
        if let Some(i) = clicked {
            self.at = Some(i);
            self.go(s, i);
        }
    }

    /// Search in, For, and the For choice's settings.
    fn settings(&mut self, ui: &mut egui::Ui, s: &Session) {
        egui::Grid::new("find replace head")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Search in:");
                egui::ComboBox::from_id_salt("find search in")
                    .width(260.0)
                    .selected_text(if self.current_scene {
                        "Current Scene"
                    } else {
                        "Current Document"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.current_scene, false, "Current Document");
                        ui.selectable_value(&mut self.current_scene, true, "Current Scene");
                    });
                ui.end_row();
                ui.label("For:");
                let before = self.what;
                egui::ComboBox::from_id_salt("find for")
                    .width(260.0)
                    .selected_text(self.what.label())
                    .show_ui(ui, |ui| {
                        for w in For::ALL {
                            ui.selectable_value(&mut self.what, w, w.label());
                        }
                    });
                if self.what != before {
                    // A new kind of search: the list empties (the status stays).
                    self.results.clear();
                    self.at = None;
                    self.item.clear();
                    self.new_item.clear();
                }
                ui.end_row();
            });
        ui.add_space(4.0);
        match self.what {
            For::Text => self.text_settings(ui),
            For::Font => self.font_settings(ui, s),
            For::Color => self.color_settings(ui),
            w => {
                let names = w
                    .item()
                    .map(|k| find::item_names(&s.doc, k))
                    .unwrap_or_default();
                let pick = |ui: &mut egui::Ui, id: &str, v: &mut String| {
                    egui::ComboBox::from_id_salt(id)
                        .width(260.0)
                        .selected_text(v.as_str())
                        .show_ui(ui, |ui| {
                            for n in &names {
                                ui.selectable_value(v, n.clone(), n);
                            }
                        });
                };
                egui::Grid::new("find item").num_columns(2).show(ui, |ui| {
                    ui.label("Name:");
                    pick(ui, "find item name", &mut self.item);
                    ui.end_row();
                    ui.label("Replace with:");
                    ui.end_row();
                    ui.label("Name:");
                    pick(ui, "find item new", &mut self.new_item);
                    ui.end_row();
                });
            }
        }
    }

    fn text_settings(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("find text").num_columns(2).show(ui, |ui| {
            ui.label("Text:");
            ui.add(
                egui::TextEdit::multiline(&mut self.text.find)
                    .desired_rows(2)
                    .desired_width(300.0),
            );
            ui.end_row();
            ui.label("Replace with:");
            ui.end_row();
            ui.label("Text:");
            ui.add(
                egui::TextEdit::multiline(&mut self.replace_text)
                    .desired_rows(2)
                    .desired_width(300.0),
            );
            ui.end_row();
        });
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.checkbox(&mut self.text.whole_word, "Whole word");
                ui.checkbox(&mut self.text.match_case, "Match case");
                ui.checkbox(&mut self.text.regex, "Regular expressions");
            });
            ui.vertical(|ui| {
                ui.checkbox(&mut self.text.text_fields, "Text fields contents");
                ui.checkbox(&mut self.text.frames_layers, "Frames/Layers/Parameters");
                ui.checkbox(&mut self.text.as_strings, "Strings in ActionScript");
                ui.checkbox(&mut self.text.actionscript, "ActionScript");
            });
        });
    }

    fn font_settings(&mut self, ui: &mut egui::Ui, s: &Session) {
        let mut families: Vec<String> = ["_sans", "_serif", "_typewriter"]
            .iter()
            .map(|f| (*f).to_owned())
            .collect();
        if let Some(db) = s.renderer.fonts() {
            families.extend(db.families());
        }
        let family = |ui: &mut egui::Ui, id: &str, v: &mut String, on: bool| {
            ui.add_enabled_ui(on, |ui| {
                egui::ComboBox::from_id_salt(id)
                    .width(240.0)
                    .height(320.0)
                    .selected_text(v.as_str())
                    .show_ui(ui, |ui| {
                        for f in &families {
                            ui.selectable_value(v, f.clone(), f);
                        }
                    });
            });
        };
        let style = |ui: &mut egui::Ui, id: &str, v: &mut FontStyle, on: bool| {
            ui.add_enabled_ui(on, |ui| {
                egui::ComboBox::from_id_salt(id)
                    .width(240.0)
                    .selected_text(v.label())
                    .show_ui(ui, |ui| {
                        for st in FontStyle::ALL {
                            ui.selectable_value(v, st, st.label());
                        }
                    });
            });
        };
        egui::Grid::new("find font").num_columns(2).show(ui, |ui| {
            ui.checkbox(&mut self.font_on, "Font:");
            if self.font_on {
                family(ui, "find font family", &mut self.font, true);
            } else {
                ui.label("Any font");
            }
            ui.end_row();
            ui.checkbox(&mut self.style_on, "Style:");
            if self.style_on {
                style(ui, "find font style", &mut self.style, true);
            } else {
                ui.label("Any style");
            }
            ui.end_row();
            ui.checkbox(&mut self.size_on, "Size:");
            if self.size_on {
                ui.horizontal(|ui| {
                    ui.label("Min");
                    ui.add(egui::DragValue::new(&mut self.size_min).range(1.0..=2500.0));
                    ui.label("Max");
                    ui.add(egui::DragValue::new(&mut self.size_max).range(1.0..=2500.0));
                });
            } else {
                ui.label("Any size");
            }
            ui.end_row();
            ui.label("Replace with:");
            ui.end_row();
            ui.checkbox(&mut self.new_font_on, "Font:");
            if self.new_font_on {
                family(ui, "find new family", &mut self.new_font, true);
            } else {
                ui.label("Keep same");
            }
            ui.end_row();
            ui.checkbox(&mut self.new_style_on, "Style:");
            if self.new_style_on {
                style(ui, "find new style", &mut self.new_style, true);
            } else {
                ui.label("Keep same");
            }
            ui.end_row();
            ui.checkbox(&mut self.new_size_on, "Size:");
            if self.new_size_on {
                ui.add(egui::DragValue::new(&mut self.new_size).range(1.0..=2500.0));
            } else {
                ui.label("Keep same");
            }
            ui.end_row();
        });
    }

    fn color_settings(&mut self, ui: &mut egui::Ui) {
        let mut a = 1.0;
        egui::Grid::new("find color").num_columns(2).show(ui, |ui| {
            ui.label("Color:");
            ui.horizontal(|ui| {
                crate::color::color_alpha(ui, &mut self.color, &mut a);
            });
            ui.end_row();
            ui.label("Replace with:");
            ui.end_row();
            ui.label("Color:");
            ui.horizontal(|ui| {
                crate::color::color_alpha(ui, &mut self.new_color, &mut a);
            });
            ui.end_row();
        });
        ui.checkbox(&mut self.in_text, "Text");
        ui.checkbox(&mut self.in_fills, "Fills");
        ui.checkbox(&mut self.in_strokes, "Strokes");
    }

    /// The results: Location, Matched Items, Type; a click shows that one.
    fn table(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        let mut clicked = None;
        let row_h = 18.0;
        let text_color = ui.visuals().text_color();
        let mut cols = crate::table::Columns::load(ui.ctx(), "find results", &[180.0, 180.0, 90.0]);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            let w = ui.available_width();
            // The header: its column edges can be dragged.
            let (head, _) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::hover());
            cols.header(
                ui,
                head,
                head.left(),
                &["Location", "Matched Items", "Type"],
                None,
            );
            egui::ScrollArea::vertical()
                .id_salt("find results")
                .min_scrolled_height(row_h * 5.0)
                .max_height(row_h * 5.0)
                .auto_shrink([false, false])
                .show_rows(ui, row_h, self.results.len(), |ui, range| {
                    for i in range {
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
                        let sel = self.at == Some(i);
                        if sel {
                            ui.painter()
                                .rect_filled(r, 0.0, ui.visuals().selection.bg_fill);
                        }
                        let color = if sel {
                            ui.visuals().selection.stroke.color
                        } else {
                            text_color
                        };
                        let f = &self.results[i];
                        for (k, t) in [f.location.as_str(), f.matched.as_str(), f.kind]
                            .iter()
                            .enumerate()
                        {
                            // One line, cut short with "…" as legacy 5.5's list does; the full text
                            // as a tooltip.
                            let cell = cols.cell(r, r.left(), k, true);
                            crate::table::text_cell(
                                ui,
                                ui.painter(),
                                cell,
                                t,
                                color,
                                egui::Id::new(("find-cell", i, k)),
                            );
                        }
                        if resp.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
        });
        clicked
    }
}
