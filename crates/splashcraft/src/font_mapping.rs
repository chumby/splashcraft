//! Edit ▸ Font Mapping…: the document's fonts this computer lacks, each drawn and published with a
//! substitute (legacy 5.5's default `_sans`). The table is the program's, kept in the settings
//! folder's `font-mapping.json` (in the browser, by the browser), and applies to every document
//! ([`ide_render::fonts::set_font_mapping`]).
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use ide_model::{Document, List, PageElement};
use ide_render::fonts::FontDb;

/// A missing font's substitute: family and style (`None`: the text's own style).
pub type Mapping = BTreeMap<String, (String, Option<String>)>;

/// The substitute a missing font gets when nothing maps it (legacy 5.5's).
pub const DEFAULT: &str = "_sans";

/// What Mapped To says for a font nothing maps (legacy 5.5's).
pub const SYSTEM_DEFAULT: &str = "System Default Font";

/// The device fonts the Substitute font menu offers first.
const DEVICE: [&str; 3] = ["_sans", "_serif", "_typewriter"];

fn path() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("font-mapping.json"))
}

pub fn load() -> Mapping {
    #[cfg(target_arch = "wasm32")]
    let bytes = crate::web::stored("font-mapping").map(String::into_bytes);
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = path().and_then(|p| std::fs::read(p).ok());
    bytes
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// In the browser: kept there, for this page's address, as the preferences are.
#[cfg(target_arch = "wasm32")]
pub fn save(m: &Mapping) -> Result<(), String> {
    let json = serde_json::to_string(m).map_err(|e| e.to_string())?;
    crate::web::store("font-mapping", &json)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save(m: &Mapping) -> Result<(), String> {
    let p = path().ok_or("no settings folder")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
    crate::write_file(p, json).map_err(|e| e.to_string())
}

/// The font names the document's text (every scene and symbol, groups' members too) and font
/// symbols use.
pub fn faces_used(doc: &Document) -> BTreeSet<String> {
    fn walk(list: &List<PageElement>, out: &mut BTreeSet<String>) {
        for e in list.iter() {
            match e {
                PageElement::Text(t) => {
                    for r in t.text_runs.iter().flat_map(List::iter) {
                        let a = r.text_attrs.as_ref().and_then(|w| w.get());
                        let face = a.and_then(|a| a.face.clone());
                        out.insert(face.unwrap_or_else(|| "Times New Roman".into()));
                    }
                }
                PageElement::Group(g) => {
                    if let Some(m) = &g.members {
                        walk(m, out);
                    }
                }
                _ => {}
            }
        }
    }
    // Font symbols' too.
    let mut out: BTreeSet<String> = (doc.dom.fonts.iter().flat_map(List::iter))
        .filter_map(|f| f.font.clone())
        .collect();
    let timelines = doc
        .scenes()
        .chain(doc.symbols.values().filter_map(|s| s.item.timeline()));
    for tl in timelines {
        for l in tl.layers.iter().flat_map(List::iter) {
            for f in l.frames.iter().flat_map(List::iter) {
                if let Some(els) = &f.elements {
                    walk(els, &mut out);
                }
            }
        }
    }
    out
}

/// The document's fonts this computer doesn't have.
pub fn missing(doc: &Document, db: &FontDb) -> Vec<String> {
    faces_used(doc)
        .into_iter()
        .filter(|n| {
            [(false, false), (true, false), (false, true), (true, true)]
                .iter()
                .all(|&(b, i)| db.find(n, b, i).is_none())
        })
        .collect()
}

/// The dialog.
#[derive(Debug)]
pub struct Dialog {
    doc_name: String,
    missing: Vec<String>,
    pub mapping: Mapping,
    selected: Option<usize>,
    families: Vec<String>,
}

/// What the dialog did this frame.
pub enum Outcome {
    Open,
    Cancel,
    /// OK: the table to use.
    Apply(Mapping),
}

impl Dialog {
    pub fn new(doc_name: &str, doc: &Document, db: Option<&FontDb>, mapping: Mapping) -> Self {
        let missing = db.map(|db| missing(doc, db)).unwrap_or_default();
        let mut families: Vec<String> = DEVICE.iter().map(|s| (*s).to_owned()).collect();
        families.extend(db.map(FontDb::families).unwrap_or_default());
        Self {
            doc_name: doc_name.to_owned(),
            // Nothing picked at first: the substitute menus are greyed (legacy 5.5).
            selected: None,
            missing,
            mapping,
            families,
        }
    }

    /// Row `i`'s substitute (family, style).
    fn mapped(&self, i: usize) -> (String, Option<String>) {
        self.mapping
            .get(&self.missing[i])
            .cloned()
            .unwrap_or_else(|| (DEFAULT.to_owned(), None))
    }

    pub fn show(&mut self, ctx: &egui::Context, db: Option<&FontDb>) -> Outcome {
        let mut out = Outcome::Open;
        let mut open = true;
        egui::Window::new("Font Mapping")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                if self.missing.is_empty() {
                    ui.label(format!(
                        "The document \"{}\" uses no fonts missing on this computer.",
                        self.doc_name
                    ));
                } else {
                    ui.label(format!(
                        "The document \"{}\" contains one or more fonts currently not available \
                         on your system. The text will display and publish with the font \
                         mapping below:",
                        self.doc_name
                    ));
                }
                ui.add_space(4.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_height(120.0);
                    ui.set_min_width(ui.available_width());
                    egui::Grid::new("font mapping rows")
                        .num_columns(3)
                        .striped(true)
                        .min_col_width(150.0)
                        .show(ui, |ui| {
                            ui.strong("Missing Fonts");
                            ui.strong("Mapped To");
                            ui.strong("Style");
                            ui.end_row();
                            for i in 0..self.missing.len() {
                                let fam = self
                                    .mapping
                                    .get(&self.missing[i])
                                    .map_or(SYSTEM_DEFAULT, |m| m.0.as_str())
                                    .to_owned();
                                let style = self.mapped(i).1;
                                let on = self.selected == Some(i);
                                if ui.selectable_label(on, &self.missing[i]).clicked() {
                                    self.selected = Some(i);
                                }
                                ui.label(fam);
                                ui.label(style.unwrap_or_default());
                                ui.end_row();
                            }
                        });
                });
                ui.horizontal(|ui| {
                    let sel = self.selected;
                    if ui
                        .add_enabled(sel.is_some(), egui::Button::new("System Default"))
                        .clicked()
                        && let Some(i) = sel
                    {
                        self.mapping.remove(&self.missing[i]);
                    }
                    ui.label("Substitute font:");
                    let (mut fam, mut style) =
                        sel.map_or((DEFAULT.to_owned(), None), |i| self.mapped(i));
                    let before = (fam.clone(), style.clone());
                    ui.add_enabled_ui(sel.is_some(), |ui| {
                        // An editable combo box, as legacy 5.5's: a name typed applies when the
                        // field is left (Tab, Enter, a click elsewhere); the button lists the
                        // installed families.
                        let edit_id = ui.id().with(("substitute typed", sel));
                        let mut typed = ui
                            .data(|d| d.get_temp::<String>(edit_id))
                            .unwrap_or_else(|| fam.clone());
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let r = ui.add(egui::TextEdit::singleline(&mut typed).desired_width(160.0));
                        if r.lost_focus() {
                            ui.data_mut(|d| d.remove::<String>(edit_id));
                            let t = typed.trim();
                            if !t.is_empty() && t != fam {
                                fam = t.to_owned();
                                style = None;
                            }
                        } else if r.has_focus() {
                            ui.data_mut(|d| d.insert_temp(edit_id, typed));
                        }
                        egui::ComboBox::from_id_salt("substitute font")
                            .width(0.0)
                            .selected_text("")
                            .show_ui(ui, |ui| {
                                ui.set_min_width(180.0);
                                for f in &self.families {
                                    if ui.selectable_label(*f == fam, f).clicked() {
                                        fam = f.clone();
                                        style = None;
                                    }
                                }
                            });
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let styles: Vec<String> = db
                            .map(|db| db.styles(&fam).iter().map(|f| f.style.clone()).collect())
                            .unwrap_or_default();
                        egui::ComboBox::from_id_salt("substitute style")
                            .width(120.0)
                            .selected_text(style.clone().unwrap_or_default())
                            .show_ui(ui, |ui| {
                                for st in &styles {
                                    if ui
                                        .selectable_label(style.as_ref() == Some(st), st)
                                        .clicked()
                                    {
                                        style = Some(st.clone());
                                    }
                                }
                            });
                    });
                    if let Some(i) = sel
                        && (fam.clone(), style.clone()) != before
                    {
                        // A pick is kept as picked; System Default clears it.
                        self.mapping.insert(self.missing[i].clone(), (fam, style));
                    }
                });
                ui.separator();
                // OK then Cancel on the right; OK greyed with nothing listed (legacy 5.5).
                let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(
                    row,
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if ui.button("Cancel").cancel_clicked() {
                            out = Outcome::Cancel;
                        }
                        if ui
                            .add_enabled(!self.missing.is_empty(), egui::Button::new("OK"))
                            .ok_clicked()
                        {
                            out = Outcome::Apply(self.mapping.clone());
                        }
                    },
                );
            });
        if !open {
            out = Outcome::Cancel;
        }
        out
    }
}
