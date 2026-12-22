//! Text ▸ Font Embedding: the library's font symbols, as legacy 5.5's dialog edits them
//! (`ide_command::fonts`). The list on the left groups them by family ("Style (Name)").
//! The + button adds "Font N" with the settings shown, − deletes the selected one; the Options tab
//! has the name, family, style, character ranges (with how many of each range's
//! characters the face has), extra characters and the face's copyright; the ActionScript
//! tab the linkage. OK makes the changes one History step.

use crate::modal::{DialogButton as _, ShowModal as _};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ide_command::fonts::{self, FontSymbol};
use ide_render::fonts::FontDb;

use crate::session::Session;

pub struct FontEmbedDialog {
    /// The fonts in the order they were added.
    fonts: Vec<FontSymbol>,
    /// The selected one; `None` shows `draft`, what + adds when nothing is selected.
    sel: Option<usize>,
    draft: FontSymbol,
    /// 0 Options, 1 ActionScript.
    tab: u8,
    error: Option<String>,
    /// Per face: how many characters of each range it has.
    coverage: HashMap<String, Vec<usize>>,
    /// The character ranges, and what is wrong with the user's own table of them.
    ranges: Arc<Vec<fonts::Range>>,
    ranges_note: Option<String>,
    /// The last estimate: face, ranges, characters, glyphs.
    estimate: Option<(String, Vec<u32>, String, usize)>,
    /// Help was clicked: the app opens SplashCraft Help at Font Embedding.
    pub help: bool,
}

impl std::fmt::Debug for FontEmbedDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontEmbedDialog")
            .field("fonts", &self.fonts)
            .finish_non_exhaustive()
    }
}

/// The face's PostScript name for `name` (a PostScript or family name).
fn face_of(db: Option<&FontDb>, name: &str) -> String {
    db.and_then(|db| db.find(name, false, false))
        .map_or_else(|| name.to_owned(), |f| f.postscript.clone())
}

impl FontEmbedDialog {
    /// The dialog on the document's fonts, `select` selected (a library name).
    pub fn new(s: &Session, select: Option<&str>) -> Self {
        let mut fonts: Vec<FontSymbol> = fonts::list(&s.doc)
            .into_iter()
            .map(FontSymbol::of)
            .collect();
        // `<fonts>` lists the newest first.
        fonts.reverse();
        let sel = match select {
            Some(n) => fonts.iter().position(|f| f.name == n),
            None => (!fonts.is_empty()).then_some(0),
        };
        let db = s.renderer.fonts();
        let face = s
            .text_tool
            .attrs
            .face
            .clone()
            .unwrap_or_else(|| "Times-Roman".into());
        let draft = FontSymbol {
            face: face_of(db.map(|d| &**d), &face),
            ..Default::default()
        };
        let (ranges, ranges_note) = load_ranges();
        Self {
            fonts,
            sel,
            draft,
            tab: 0,
            error: None,
            coverage: HashMap::new(),
            ranges,
            ranges_note,
            estimate: None,
            help: false,
        }
    }

    /// Draws the dialog; false once it is closed.
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Session) -> bool {
        let db = s.renderer.fonts().cloned();
        let mut open = true;
        let mut done: Option<bool> = None;
        egui::Window::new("Font Embedding")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(230.0);
                        self.font_list(ui, s, db.as_deref());
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(360.0);
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.tab, 0, "Options");
                            ui.selectable_value(&mut self.tab, 1, "ActionScript");
                        });
                        ui.separator();
                        if self.tab == 0 {
                            self.options(ui, db.as_deref());
                        } else {
                            self.actionscript(ui);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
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
                        // Legacy 5.5's Help (its online help).
                        if ui
                            .add_sized([70.0, 20.0], egui::Button::new("Help"))
                            .clicked()
                        {
                            self.help = true;
                        }
                    });
                });
                if let Some(e) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        match done {
            Some(true) => match fonts::set_fonts(&s.doc, &self.fonts, crate::session::now()) {
                Ok(cmd) => {
                    let unchanged =
                        matches!(&cmd, ide_command::Command::SetFonts(l) if *l == s.doc.dom.fonts);
                    if !unchanged && let Err(e) = s.edit("Font Embedding", cmd) {
                        self.error = Some(e);
                        return true;
                    }
                    false
                }
                Err(e) => {
                    self.error = Some(format!("Font {e}."));
                    true
                }
            },
            Some(false) => false,
            None => open,
        }
    }

    /// + : "Font N" with the settings shown, selected.
    pub fn add(&mut self, s: &Session) {
        let mut f = self.current().clone();
        let taken: Vec<&str> = self.fonts.iter().map(|f| f.name.as_str()).collect();
        f.name = fonts::next_name(&s.doc, &taken);
        f.original = None;
        if f.linkage.export_for_as {
            f.linkage.class_name.clear();
            f.export();
        }
        self.fonts.push(f);
        self.sel = Some(self.fonts.len() - 1);
    }

    fn current(&mut self) -> &mut FontSymbol {
        match self.sel {
            Some(i) if i < self.fonts.len() => &mut self.fonts[i],
            _ => &mut self.draft,
        }
    }

    /// The fonts grouped by family, and + / −.
    fn font_list(&mut self, ui: &mut egui::Ui, s: &Session, db: Option<&FontDb>) {
        ui.horizontal(|ui| {
            ui.label("Font:");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::icons::small_button(
                    ui,
                    crate::icons::Icon::Minus,
                    false,
                    self.sel.is_some(),
                )
                .on_hover_text("Delete")
                .clicked()
                    && let Some(i) = self.sel.take()
                {
                    if i < self.fonts.len() {
                        self.draft = self.fonts.remove(i);
                        self.draft.original = None;
                    }
                    self.sel = None;
                }
                if crate::icons::small_button(ui, crate::icons::Icon::Plus, false, true)
                    .on_hover_text("New Font...")
                    .clicked()
                {
                    self.add(s);
                }
            });
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_size(egui::vec2(220.0, 360.0));
            egui::ScrollArea::vertical().show(ui, |ui| {
                // Family, then each font as "Style (Name)", sorted.
                let mut rows: Vec<(String, String, usize)> = self
                    .fonts
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        let (fam, style) = family_style(db, &f.face);
                        (fam, format!("{style} ({})", f.name), i)
                    })
                    .collect();
                rows.sort();
                let mut last = None;
                for (fam, label, i) in rows {
                    if last.as_ref() != Some(&fam) {
                        ui.strong(&fam);
                        last = Some(fam);
                    }
                    ui.indent(i, |ui| {
                        if ui.selectable_label(self.sel == Some(i), label).clicked() {
                            self.sel = Some(i);
                        }
                    });
                }
            });
        });
    }

    fn options(&mut self, ui: &mut egui::Ui, db: Option<&FontDb>) {
        let none = self.sel.is_none() && !self.fonts.is_empty();
        let coverage = {
            let face = self.current().face.clone();
            if !self.coverage.contains_key(&face) {
                let v = coverage(db, &face, &self.ranges);
                self.coverage.insert(face.clone(), v);
            }
            self.coverage[&face].clone()
        };
        let estimate = {
            let f = self.current().clone();
            match &self.estimate {
                Some((a, b, c, n)) if *a == f.face && *b == f.ranges && *c == f.chars => *n,
                _ => {
                    let info = db.and_then(|d| d.find(&f.face, false, false)).cloned();
                    let parsed = info.as_ref().and_then(|i| i.face());
                    let has = |c: char| parsed.as_ref().is_none_or(|p| p.glyph_index(c).is_some());
                    let n = fonts::estimated_glyphs(&self.ranges, &f.ranges, &f.chars, &has);
                    self.estimate = Some((f.face, f.ranges, f.chars, n));
                    n
                }
            }
        };
        let ranges = self.ranges.clone();
        let note = self.ranges_note.clone();
        let f = self.current();
        ui.add_enabled_ui(!none, |ui| {
            ui.label("Name:");
            ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(f32::INFINITY));
            ui.separator();
            let face = db.and_then(|d| d.find(&f.face, false, false)).cloned();
            let (family, style) = family_style(db, &f.face);
            egui::Grid::new("font embed face").show(ui, |ui| {
                ui.label("Family:");
                egui::ComboBox::from_id_salt("font embed family")
                    .selected_text(&family)
                    .width(240.0)
                    .height(400.0)
                    .show_ui(ui, |ui| {
                        if let Some(db) = db {
                            for fam in db.families() {
                                if ui.selectable_label(fam == family, &fam).clicked() {
                                    let styles = db.styles(&fam);
                                    let pick =
                                        styles.iter().find(|x| x.style == style).or(styles.first());
                                    if let Some(x) = pick {
                                        f.face = x.postscript.clone();
                                    }
                                }
                            }
                        }
                    });
                ui.end_row();
                ui.label("Style:");
                egui::ComboBox::from_id_salt("font embed style")
                    .selected_text(&style)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        if let Some(db) = db {
                            for x in db.styles(&family) {
                                if ui.selectable_label(x.style == style, &x.style).clicked() {
                                    f.face = x.postscript.clone();
                                }
                            }
                        }
                    });
                ui.end_row();
            });
            ui.separator();
            ui.label("Character ranges:");
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("font embed ranges")
                    .max_height(90.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(n) = &note {
                            ui.weak(n);
                        }
                        for (k, r) in ranges.iter().enumerate() {
                            let mut on = f.ranges.contains(&r.id);
                            let have = coverage.get(k).copied().unwrap_or(r.len());
                            let label = format!("{}  ({have}/{} glyphs)", r.name, r.len());
                            if ui.checkbox(&mut on, label).changed() {
                                if on {
                                    f.ranges.push(r.id);
                                } else {
                                    f.ranges.retain(|&x| x != r.id);
                                }
                            }
                        }
                    });
            });
            ui.label("Also include these characters:");
            ui.add(
                egui::TextEdit::multiline(&mut f.chars)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            ui.label(format!("Estimated glyphs: {estimate}"));
            ui.separator();
            let info = face.as_ref().map(info).unwrap_or_default();
            egui::ScrollArea::vertical()
                .id_salt("font embed info")
                .max_height(80.0)
                .show(ui, |ui| ui.weak(info));
            // Legacy 5.5's More Font Info opens the vendor's font web page: a vendor service,
            // greyed here.
            ui.add_enabled(false, egui::Button::new("More Font Info"))
                .on_disabled_hover_text("The legacy tool opened its vendor's font web page.");
        });
    }

    fn actionscript(&mut self, ui: &mut egui::Ui) {
        let none = self.sel.is_none() && !self.fonts.is_empty();
        let f = self.current();
        ui.add_enabled_ui(!none, |ui| {
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.label("Outline format");
                let exp = f.linkage.export_for_as;
                ui.add_enabled_ui(exp, |ui| {
                    let _ = ui.radio(true, "Classic (DF3)");
                    ui.add_enabled(false, egui::RadioButton::new(false, "TLF (DF4)"))
                        .on_disabled_hover_text("TLF text isn't supported.");
                });
            });
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.label("Linkage");
                let mut exp = f.linkage.export_for_as;
                if ui.checkbox(&mut exp, "Export for ActionScript").changed() {
                    if exp {
                        f.export();
                    } else {
                        f.linkage.export_for_as = false;
                        f.linkage.export_for_rs = false;
                    }
                }
                let l = &mut f.linkage;
                ui.add_enabled_ui(exp, |ui| {
                    ui.checkbox(&mut l.export_in_first_frame, "Export in frame 1");
                    egui::Grid::new("font embed linkage").show(ui, |ui| {
                        ui.label("Class:");
                        ui.text_edit_singleline(&mut l.class_name);
                        ui.end_row();
                        ui.label("Base Class:");
                        ui.text_edit_singleline(&mut l.base_class);
                        ui.end_row();
                    });
                });
            });
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.label("Sharing");
                let l = &mut f.linkage;
                ui.add_enabled(
                    l.export_for_as && !l.import_for_rs,
                    egui::Checkbox::new(&mut l.export_for_rs, "Export for runtime sharing"),
                );
                ui.add_enabled(
                    !l.export_for_rs,
                    egui::Checkbox::new(&mut l.import_for_rs, "Import for runtime sharing"),
                );
                ui.horizontal(|ui| {
                    ui.label("URL:");
                    ui.add_enabled(
                        l.export_for_rs || l.import_for_rs,
                        egui::TextEdit::singleline(&mut l.url),
                    );
                });
            });
        });
    }
}

/// A face's family and style; for a face that isn't installed, guessed from its
/// PostScript name ("Times-Bold": Times, Bold).
fn family_style(db: Option<&FontDb>, face: &str) -> (String, String) {
    if let Some(x) = db.and_then(|d| d.find(face, false, false)) {
        return (x.family.clone(), x.style.clone());
    }
    match face.split_once('-') {
        Some((fam, st)) if !st.is_empty() && st != "Roman" && st != "Regular" => {
            (fam.to_owned(), st.to_owned())
        }
        Some((fam, _)) => (fam.to_owned(), "Regular".into()),
        None => (face.to_owned(), "Regular".into()),
    }
}

/// Where SplashCraft looks for legacy 5.5's character-range table: `SPLASHCRAFT_UNICODE_TABLE`,
/// else `FontEmbedding/UnicodeTable.xml` in its settings folder (as in legacy 5.5's Configuration
/// folder).
pub fn table_path() -> Option<PathBuf> {
    std::env::var_os("SPLASHCRAFT_UNICODE_TABLE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::spelling::config_dir().map(|d| d.join("FontEmbedding/UnicodeTable.xml")))
}

/// The character ranges for publishing, read once.
pub fn publish_ranges() -> Option<std::sync::Arc<Vec<fonts::Range>>> {
    static R: std::sync::OnceLock<std::sync::Arc<Vec<fonts::Range>>> = std::sync::OnceLock::new();
    Some(R.get_or_init(|| load_ranges().0).clone())
}

/// The character ranges: legacy 5.5's table where it is, else the built-in one. A table that can't
/// be read is told about.
fn load_ranges() -> (std::sync::Arc<Vec<fonts::Range>>, Option<String>) {
    let built_in = || ide_command::char_ranges::built_in().clone();
    let read = |p: PathBuf| std::fs::read(&p).ok().map(|b| (p, b));
    let Some((path, bytes)) = table_path().and_then(read) else {
        return (built_in(), None);
    };
    match fonts::parse_ranges(&bytes) {
        Ok(r) if !r.is_empty() => (std::sync::Arc::new(r), None),
        Ok(_) => (
            built_in(),
            Some(format!("{}: no ranges in it.", path.display())),
        ),
        Err(e) => (built_in(), Some(format!("{}: {e}", path.display()))),
    }
}

/// How many characters of each range the face has (all of them when it isn't found).
fn coverage(db: Option<&FontDb>, face: &str, ranges: &[fonts::Range]) -> Vec<usize> {
    let info = db.and_then(|d| d.find(face, false, false));
    let parsed = info.and_then(|f| f.face());
    ranges
        .iter()
        .map(|r| match &parsed {
            Some(p) => r.chars().filter(|&c| p.glyph_index(c).is_some()).count(),
            None => r.len(),
        })
        .collect()
}

/// The face's name, vendor and copyright, as the dialog shows them.
fn info(f: &ide_render::fonts::FaceInfo) -> String {
    let Some(face) = f.face() else {
        return format!("Font Name: {}", f.mac_full);
    };
    let name = |id: u16| {
        face.names()
            .into_iter()
            .filter(|n| n.name_id == id)
            .find_map(|n| n.to_string())
    };
    let vendor = face
        .raw_face()
        .table(ttf_parser::Tag::from_bytes(b"OS/2"))
        .and_then(|t| t.get(58..62))
        .map(|b| String::from_utf8_lossy(b).trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "unknown".into());
    let mut s = format!(
        "Font Name: {}\nVendor ID: {vendor}",
        name(ttf_parser::name_id::FULL_NAME).unwrap_or_else(|| f.mac_full.clone())
    );
    if let Some(c) = name(ttf_parser::name_id::COPYRIGHT_NOTICE) {
        s.push('\n');
        s.push_str(&c);
    }
    s
}
