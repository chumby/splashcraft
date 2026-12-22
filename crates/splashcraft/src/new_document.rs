//! File ▸ New (Ctrl+N): legacy 5.5's New Document dialog.
//!
//! - **General** lists legacy 5.5's types (twelve: its device-emulator entry is left out). The FLA types (ActionScript 3.0 and 2.0, AIR,
//!   AIR for Android, AIR for iOS, SWF Lite 4) show Width, Height, Ruler units, Frame
//!   rate, Background color, Auto-Save and Make Default, starting from the type's defaults
//!   each time (legacy 5.5 doesn't remember what was typed); each makes the document legacy 5.5 makes
//!   (`ide_model::Document::new_document`). The script types ask for nothing but a class or
//!   interface name; they open in the Scripts panel.
//! - **Templates** (the dialog is then titled "New from Template") lists the categories, the
//!   category's templates and the chosen one's preview and description. Templates are FLA
//!   files in the settings folder's `Templates/<Category>/`, where legacy 5.5's own (its
//!   `Configuration/Templates`) can be copied and Save as Template puts new ones, and
//!   SplashCraft's own starters ([`crate::starter_templates`]: Banners, Screens, Animation,
//!   Presentations), merged into the folder's categories. A document made from a template
//!   is the template's content, untitled, with `templateFilename` naming the template.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ide_model::document::{DocKind, NewDocument, RULER_UNITS};

/// One entry of General's Type list.
pub struct Type {
    pub name: &'static str,
    /// The FLA it makes; `None` for the script types and the other programs.
    pub kind: Option<DocKind>,
    /// What the name field asks for (AS 3.0 Class and Interface).
    pub ask: Option<(&'static str, &'static str)>,
    pub description: &'static str,
}

/// General's types, as legacy 5.5 lists them, with its descriptions.
pub const TYPES: [Type; 12] = [
    Type {
        name: "ActionScript 3.0",
        kind: Some(DocKind::ActionScript3),
        ask: None,
        description: "Create a new FLA file (*.fla) in the document window. The Publish \
            Settings will be set for ActionScript 3.0. Use FLA files to set up the media and \
            structure for SWF files published for SWF Player.",
    },
    Type {
        name: "ActionScript 2.0",
        kind: Some(DocKind::ActionScript2),
        ask: None,
        description: "Create a new FLA file (*.fla) in the document window. The Publish \
            Settings will be set for ActionScript 2.0. Use FLA files to set up the media and \
            structure for SWF files published for SWF Player.",
    },
    Type {
        name: "AIR",
        kind: Some(DocKind::Air),
        ask: None,
        description: "Create a new FLA document (*.fla) in the document window. The \
            publish settings will be set for AIR. Use an AIR document to develop \
            applications that are deployed on the AIR cross-platform desktop runtime.",
    },
    Type {
        name: "AIR for Android",
        kind: Some(DocKind::AirAndroid),
        ask: None,
        description: "Create a new FLA document (*.fla) in the document window. The \
            publish settings will be set for AIR for Android. Use the AIR for Android \
            document to create applications for Android devices.",
    },
    Type {
        name: "AIR for iOS",
        kind: Some(DocKind::AirIos),
        ask: None,
        description: "Create a new FLA document (*.fla) in the document window. The \
            publish settings will be set for AIR for iOS. Use the AIR for iOS document to \
            create applications for Apple iOS devices.",
    },
    Type {
        name: "SWF Lite 4",
        kind: Some(DocKind::SwfLite4),
        ask: None,
        description: "Create a new FLA file (*.fla) for SWF Lite 4 development. The \
            publish settings will be set for SWF Lite 4.",
    },
    Type {
        name: "ActionScript 3.0 Class",
        kind: None,
        ask: Some(("Class name:", "Please enter a class name.")),
        description: "Create a new AS file (*.as) to define an ActionScript 3.0 class.",
    },
    Type {
        name: "ActionScript 3.0 Interface",
        kind: None,
        ask: Some(("Interface name:", "Please enter an interface name.")),
        description: "Create a new AS file (*.as) to define an ActionScript 3.0 interface.",
    },
    Type {
        name: "ActionScript File",
        kind: None,
        ask: None,
        description: "Create a new external ActionScript file (*.as) and edit it in the \
            Scripts panel. ActionScript is the SWF scripting language and is used to \
            control actions, operators, objects, classes, and other elements in movies and \
            applications. You can use code hinting and other script editing tools to help \
            create scripts. You can reuse external scripts in multiple applications.",
    },
    Type {
        name: "ActionScript Communication File",
        kind: None,
        ask: None,
        description: "Create a new external ActionScript Communication file (*.asc) and edit \
            it in the Scripts panel. Server-Side ActionScript is used to develop efficient \
            and flexible client-server media server applications. You can use \
            code hinting and other script editing tools to help create scripts. You can \
            reuse external scripts in multiple applications.",
    },
    Type {
        name: "JSFL File",
        kind: None,
        ask: None,
        description: "Create a new external JavaScript file (*.jsfl) and edit it in the \
            Scripts panel. The JSFL application programming interface (API) is the set of \
            custom JavaScript functions built into the authoring tool. The JSFL API is used \
            through the History panel and the Commands menu. You can use code \
            hinting and other script editing tools to help create scripts. You can reuse \
            external scripts in multiple applications.",
    },
    Type {
        name: "Project",
        kind: None,
        ask: None,
        description: "Open the Project panel to create and manage projects.",
    },
];

/// Stage pixels per ruler unit (`RULER_UNITS` order) and the unit's suffix.
pub const UNIT_SCALE: [(f64, &str); 6] = [
    (72.0, "\""),
    (72.0, "\""),
    (1.0, " pt"),
    // Legacy 5.5's own measure: 550 px are 19.30 cm, 192.98 mm.
    (28.5, " cm"),
    (2.85, " mm"),
    (1.0, " px"),
];

/// The units' short names as the Properties panel writes them after a size (`7.64 x 5.56 in`;
/// legacy 5.5).
pub const UNIT_ABBR: [&str; 6] = ["in", "in", "pt", "cm", "mm", "px"];

/// The stage's size in ruler units `units`: two decimals, in points and pixels only what they need
/// (legacy 5.5 shows 550 px as "7.64" inches, "19.30" centimetres, "550" points).
pub fn in_units(px: f64, units: usize) -> String {
    let (scale, _) = UNIT_SCALE[units.min(UNIT_SCALE.len() - 1)];
    let s = format!("{:.2}", px / scale);
    if scale != 1.0 {
        return s;
    }
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// How large a pixel is at 100%: with any ruler unit but pixels legacy 5.5 draws the stage at 96 to
/// the inch, 550 px on 733 of the screen's.
pub fn unit_zoom(units: usize) -> f64 {
    if units + 1 >= RULER_UNITS.len() {
        1.0
    } else {
        96.0 / 72.0
    }
}

/// The number a typed length starts with; a unit after it is ignored, as legacy 5.5 does ("1in" in
/// a centimetre document is 1 cm).
fn typed_number(t: &str) -> Option<f64> {
    let t = t.trim().replace('\u{2212}', "-");
    (1..=t.len())
        .rev()
        .filter(|&k| t.is_char_boundary(k))
        .map(|k| t[..k].trim_end())
        .filter(|p| p.ends_with(|c: char| c.is_ascii_digit() || c == '.'))
        .find_map(|p| p.parse().ok())
}

/// A position or size field in ruler units `units`, with two decimals as legacy 5.5 shows them;
/// `px` is in stage pixels. What is typed applies on Enter or leaving the field, and left as it is
/// shown it stays exact; a range only limits what is entered.
pub fn unit_field(units: usize, px: &mut f64) -> egui::DragValue<'_> {
    let (scale, _) = UNIT_SCALE[units.min(UNIT_SCALE.len() - 1)];
    let now = *px;
    let shown = move |v: f64| {
        let s = format!("{:.2}", v / scale);
        if s == "-0.00" { "0.00".to_owned() } else { s }
    };
    egui::DragValue::new(px)
        .speed(0.5)
        .max_decimals(2)
        .clamp_existing_to_range(false)
        .custom_formatter(move |v, _| shown(v))
        .custom_parser(move |t| {
            let n = typed_number(t)?;
            Some(if shown(now).parse() == Ok(n) {
                now
            } else {
                n * scale
            })
        })
        .update_while_editing(false)
}

/// Ruler units and Auto-Save, the rows New Document and Document Settings share.
pub fn units_and_auto_save_rows(
    ui: &mut egui::Ui,
    ruler_units: &mut usize,
    auto_save: &mut bool,
    minutes: &mut u32,
    salt: &str,
) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label("Ruler units:")
    });
    egui::ComboBox::from_id_salt((salt, "ruler units"))
        .selected_text(RULER_UNITS[(*ruler_units).min(RULER_UNITS.len() - 1)].0)
        .show_ui(ui, |ui| {
            for (i, u) in RULER_UNITS.iter().enumerate() {
                ui.selectable_value(ruler_units, i, u.0);
            }
        });
    ui.end_row();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label("Auto-Save:")
    });
    ui.horizontal(|ui| {
        ui.checkbox(auto_save, "");
        ui.add_enabled(
            *auto_save,
            egui::DragValue::new(minutes)
                .range(1..=999)
                .suffix(" minutes"),
        );
    });
    ui.end_row();
}

/// A stage size field in ruler units (`px` kept exact until edited).
pub fn size_field(ui: &mut egui::Ui, px: &mut f64, units: usize, clamp: bool) {
    let (scale, suffix) = UNIT_SCALE[units.min(UNIT_SCALE.len() - 1)];
    let mut u = *px / scale;
    let (lo, hi) = if clamp {
        (1.0 / scale, 2880.0 / scale)
    } else {
        (-1e7, 1e7)
    };
    let r = ui.add(
        egui::DragValue::new(&mut u)
            .range(lo..=hi)
            .max_decimals(2)
            .suffix(suffix),
    );
    if r.changed() {
        *px = if clamp {
            (u * scale).clamp(1.0, 2880.0)
        } else {
            u * scale
        };
    }
}

/// Legacy 5.5's alert for a stage size out of 1 to 2880 px, in the ruler units (Document Settings'
/// OK: "Please enter a number between 1.00 and 2880.00 px.").
pub fn size_alert(px: f64, units: usize) -> Option<String> {
    let units = units.min(UNIT_SCALE.len() - 1);
    let (scale, _) = UNIT_SCALE[units];
    if (1.0 - 1e-9..=2880.0 + 1e-9).contains(&px) {
        return None;
    }
    Some(format!(
        "Please enter a number between {:.2} and {:.2} {}.",
        1.0 / scale,
        2880.0 / scale,
        UNIT_ABBR[units]
    ))
}

/// A template category: its name and its templates (name, file), sorted as legacy 5.5 sorts them
/// (ignoring case).
#[derive(Debug, Clone, PartialEq)]
pub struct Category {
    pub name: String,
    pub templates: Vec<(String, PathBuf)>,
}

/// The settings folder's `Templates`.
pub fn templates_dir() -> Option<PathBuf> {
    crate::extlib::settings_dir("Templates")
}

/// The categories under `root` (each a folder of `.fla` files), sorted ignoring case.
pub fn scan(root: &Path) -> Vec<Category> {
    let mut out: Vec<Category> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| {
                    let mut templates = crate::extlib::flas(&e.path());
                    templates.sort_by_key(|t| t.0.to_lowercase());
                    Category {
                        name: e.file_name().to_string_lossy().into_owned(),
                        templates,
                    }
                })
                .filter(|c| !c.templates.is_empty())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|c| c.name.to_lowercase());
    out
}

/// The folder's categories with SplashCraft's starter templates added: into a category of
/// the same name, or as new categories; a starter whose name the folder already has is left
/// out. Sorted as [`scan`] sorts.
pub fn with_starters(mut cats: Vec<Category>) -> Vec<Category> {
    for s in crate::starter_templates::all() {
        let i = match cats.iter().position(|c| c.name == s.category) {
            Some(i) => i,
            None => {
                cats.push(Category {
                    name: s.category.to_owned(),
                    templates: Vec::new(),
                });
                cats.len() - 1
            }
        };
        let c = &mut cats[i];
        if !c.templates.iter().any(|t| t.0 == s.name) {
            c.templates.push((s.name.clone(), PathBuf::from(s.path())));
        }
    }
    for c in &mut cats {
        c.templates.sort_by_key(|t| t.0.to_lowercase());
    }
    cats.sort_by_key(|c| c.name.to_lowercase());
    cats
}

/// A template as a document: a starter (`builtin:…`) or an FLA file.
pub fn load_template(path: &Path) -> Result<ide_model::Document, String> {
    let p = path.to_string_lossy();
    if p.starts_with(crate::starter_templates::PREFIX) {
        return crate::starter_templates::build(&p).ok_or_else(|| format!("{p}: no such template"));
    }
    std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(crate::session::load)
}

/// What the dialog was closed with.
pub enum Outcome {
    Cancel,
    /// Make a new FLA.
    Create(NewDocument),
    /// A new untitled document from the template at this path.
    FromTemplate(PathBuf),
    /// A script type (its name) for the Scripts panel, with the class or interface name
    /// typed (empty for the others).
    Script(&'static str, String),
    /// A type that isn't a file (Project): its name.
    Unsupported(&'static str),
}

/// Make Default's settings, by type (the settings folder's `new-document.json`).
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
struct Defaults(std::collections::BTreeMap<String, Saved>);

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Saved {
    width: f64,
    height: f64,
    ruler_units: usize,
    frame_rate: f64,
    background_color: String,
    auto_save: bool,
    #[serde(default = "ten")]
    auto_save_minutes: u32,
}

fn ten() -> u32 {
    10
}

fn defaults_path() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("new-document.json"))
}

fn load_defaults() -> Defaults {
    defaults_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// The New Document type a document is (its publish settings' player and ActionScript
/// version), for Modify ▸ Document's Make Default and Match ▸ Default.
pub fn type_of(doc: &ide_model::Document) -> &'static Type {
    let mut player = String::new();
    if let Some(x) = &doc.publish_settings {
        x.root.walk(&mut |e| {
            if e.name == "ExternalPlayer" {
                player = e.text().trim().to_owned();
            }
        });
    }
    let name = match player.as_str() {
        p if p.starts_with("android") => "AIR for Android",
        p if p.starts_with("PFI") => "AIR for iOS",
        p if p.starts_with("AdobeAIR") => "AIR",
        p if p.starts_with("FlashLite") => "SWF Lite 4",
        _ if crate::extlib::as_version(doc) == 2 => "ActionScript 2.0",
        _ => "ActionScript 3.0",
    };
    TYPES.iter().find(|t| t.name == name).unwrap_or(&TYPES[0])
}

/// Match ▸ Default: the size, units, rate, colour and Auto-Save new documents of the document's
/// type get (Make Default's, else legacy 5.5's).
pub fn defaults_for(doc: &ide_model::Document) -> ide_command::DocumentSettings {
    let n = settings_for(type_of(doc));
    ide_command::DocumentSettings {
        width: n.width,
        height: n.height,
        frame_rate: n.frame_rate,
        background_color: n.background_color,
        ruler_units: n.ruler_units,
        auto_save: n.auto_save,
        auto_save_minutes: n.auto_save_minutes,
    }
}

/// Modify ▸ Document's Make Default: `d` becomes the New Document defaults of the document's
/// type.
pub fn make_default_from(doc: &ide_model::Document, d: &ide_command::DocumentSettings) {
    save_default(
        type_of(doc).name,
        Saved {
            width: d.width,
            height: d.height,
            ruler_units: d.ruler_units,
            frame_rate: d.frame_rate,
            background_color: d.background_color.clone(),
            auto_save: d.auto_save,
            auto_save_minutes: d.auto_save_minutes,
        },
    );
}

fn save_default(name: &str, saved: Saved) {
    let Some(p) = defaults_path() else { return };
    let mut d = load_defaults();
    d.0.insert(name.to_owned(), saved);
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string_pretty(&d) {
        let _ = crate::write_file(p, json);
    }
}

/// The dialog's settings for type `t`: Make Default's if there are some, else legacy 5.5's.
pub fn settings_for(t: &Type) -> NewDocument {
    let kind = t.kind.unwrap_or_default();
    let mut n = NewDocument::of(kind);
    // Tests see legacy 5.5's defaults, whatever Make Default saved.
    if cfg!(test) {
        return n;
    }
    if let Some(s) = load_defaults().0.get(t.name) {
        n.width = s.width;
        n.height = s.height;
        n.ruler_units = s.ruler_units.min(RULER_UNITS.len() - 1);
        n.frame_rate = s.frame_rate;
        n.background_color = s.background_color.clone();
        n.auto_save = s.auto_save;
        n.auto_save_minutes = s.auto_save_minutes.max(1);
    }
    n
}

/// A template's description (`templateDescription`) and preview.
struct Chosen {
    path: PathBuf,
    description: String,
    preview: Option<egui::TextureHandle>,
}

/// The dialog while open.
pub struct NewDocDialog {
    templates_tab: bool,
    ty: usize,
    settings: NewDocument,
    name: String,
    categories: Vec<Category>,
    category: usize,
    template: usize,
    chosen: Option<Chosen>,
    /// Templates come from here (the settings folder's `Templates`; tests point it
    /// elsewhere).
    root: Option<PathBuf>,
}

impl NewDocDialog {
    /// The dialog on General with ActionScript 3.0 chosen, as legacy 5.5 opens it.
    pub fn new() -> Self {
        Self::with_root(templates_dir())
    }

    pub fn with_root(root: Option<PathBuf>) -> Self {
        Self {
            templates_tab: false,
            ty: 0,
            settings: settings_for(&TYPES[0]),
            name: String::new(),
            categories: Vec::new(),
            category: 0,
            template: 0,
            chosen: None,
            root,
        }
    }

    /// The dialog on General with type `t` (a [`TYPES`] index) chosen.
    pub fn with_type(t: usize) -> Self {
        let mut d = Self::new();
        d.ty = t.min(TYPES.len() - 1);
        d.settings = settings_for(&TYPES[d.ty]);
        d
    }

    /// Chooses template `t` of category `c` (screenshots).
    pub fn pick_template(&mut self, c: usize, t: usize) {
        self.category = c;
        self.template = t;
    }

    pub fn show_templates(&mut self) {
        self.templates_tab = true;
        if self.categories.is_empty() {
            self.categories = with_starters(self.root.as_deref().map(scan).unwrap_or_default());
        }
    }

    fn template_path(&self) -> Option<&Path> {
        self.categories
            .get(self.category)?
            .templates
            .get(self.template)
            .map(|t| t.1.as_path())
    }

    /// The chosen template's description and preview, loaded when it changes.
    fn choose(&mut self, ctx: &egui::Context, fonts: Option<&Arc<ide_render::fonts::FontDb>>) {
        let Some(path) = self.template_path().map(Path::to_path_buf) else {
            self.chosen = None;
            return;
        };
        if self.chosen.as_ref().is_some_and(|c| c.path == path) {
            return;
        }
        let (description, preview) = match load_template(&path) {
            Ok(doc) => {
                let description = doc.dom.template_description.clone().unwrap_or_default();
                let doc = Arc::new(doc);
                let img = ide_publish::export::stage_preview(&doc, fonts, PREVIEW.0, PREVIEW.1);
                let rgba: Vec<u8> = img
                    .argb
                    .iter()
                    .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255])
                    .collect();
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width as usize, img.height as usize],
                    &rgba,
                );
                let tex = ctx.load_texture("template preview", image, Default::default());
                (description, Some(tex))
            }
            Err(e) => (e, None),
        };
        self.chosen = Some(Chosen {
            path,
            description,
            preview,
        });
    }

    fn set_type(&mut self, i: usize) {
        if i != self.ty {
            self.ty = i;
            self.settings = settings_for(&TYPES[i]);
            self.name.clear();
        }
    }

    /// The result OK gives, if it is enabled.
    fn ok(&self) -> Option<Outcome> {
        if self.templates_tab {
            return self
                .template_path()
                .map(|p| Outcome::FromTemplate(p.to_path_buf()));
        }
        let t = &TYPES[self.ty];
        match t.kind {
            Some(kind) => Some(Outcome::Create(NewDocument {
                kind,
                ..self.settings.clone()
            })),
            None if t.ask.is_some() && self.name.trim().is_empty() => None,
            None if t.name == "Project" => Some(Outcome::Unsupported(t.name)),
            None => Some(Outcome::Script(t.name, self.name.trim().to_owned())),
        }
    }

    fn make_default(&self) {
        let n = &self.settings;
        save_default(
            TYPES[self.ty].name,
            Saved {
                width: n.width,
                height: n.height,
                ruler_units: n.ruler_units,
                frame_rate: n.frame_rate,
                background_color: n.background_color.clone(),
                auto_save: n.auto_save,
                auto_save_minutes: n.auto_save_minutes,
            },
        );
    }

    /// Shows the dialog; `Some` once it is closed.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        fonts: Option<&Arc<ide_render::fonts::FontDb>>,
    ) -> Option<Outcome> {
        if self.templates_tab {
            self.choose(ctx, fonts);
        }
        let mut out = None;
        let mut open = true;
        let title = if self.templates_tab {
            "New from Template"
        } else {
            "New Document"
        };
        egui::Window::new(title)
            .id(egui::Id::new("new document"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(!self.templates_tab, "General")
                        .clicked()
                    {
                        self.templates_tab = false;
                    }
                    if ui
                        .selectable_label(self.templates_tab, "Templates")
                        .clicked()
                    {
                        self.show_templates();
                    }
                });
                ui.separator();
                if self.templates_tab {
                    self.templates_ui(ui);
                } else {
                    self.general_ui(ui);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ok = self.ok();
                        if ui
                            .add_enabled(ok.is_some(), egui::Button::new("OK"))
                            .ok_clicked()
                        {
                            out = ok;
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            out = Some(Outcome::Cancel);
                        }
                    });
                });
            });
        if !open {
            out = Some(Outcome::Cancel);
        }
        out
    }

    fn general_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Type:");
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(300.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(290.0, 330.0));
                    for (i, t) in TYPES.iter().enumerate() {
                        if ui.selectable_label(self.ty == i, t.name).clicked() {
                            self.set_type(i);
                        }
                    }
                });
            });
            ui.vertical(|ui| {
                ui.set_width(340.0);
                let t = &TYPES[self.ty];
                ui.set_min_height(200.0);
                if t.kind.is_some() {
                    self.settings_ui(ui);
                } else if let Some((label, hint)) = t.ask {
                    ui.add_space(110.0);
                    ui.horizontal(|ui| {
                        ui.label(label);
                        ui.text_edit_singleline(&mut self.name);
                    });
                    ui.vertical_centered(|ui| ui.label(hint));
                } else {
                    ui.add_space(150.0);
                }
                ui.separator();
                ui.label("Description:");
                description_box(ui, t.description);
            });
        });
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let n = &mut self.settings;
        let mut make_default = false;
        egui::Grid::new("new document settings")
            .num_columns(2)
            .spacing([8.0, 10.0])
            .show(ui, |ui| {
                let units = n.ruler_units;
                for (label, v) in [("Width:", &mut n.width), ("Height:", &mut n.height)] {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(label)
                    });
                    size_field(ui, v, units, true);
                    ui.end_row();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Ruler units:")
                });
                egui::ComboBox::from_id_salt("ruler units")
                    .selected_text(RULER_UNITS[n.ruler_units].0)
                    .show_ui(ui, |ui| {
                        for (i, u) in RULER_UNITS.iter().enumerate() {
                            ui.selectable_value(&mut n.ruler_units, i, u.0);
                        }
                    });
                ui.end_row();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Frame rate:")
                });
                ui.add(
                    egui::DragValue::new(&mut n.frame_rate)
                        .range(0.01..=120.0)
                        .speed(0.1)
                        .fixed_decimals(2)
                        .suffix(" fps"),
                );
                ui.end_row();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Background color:")
                });
                let c = ide_render::shape::color(Some(&n.background_color), None);
                let mut rgb = [c.r, c.g, c.b];
                if crate::swatch_popup::rgb_button(ui, &mut rgb, crate::swatch_popup::PLAIN, None)
                    .changed()
                {
                    n.background_color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                }
                ui.end_row();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Auto-Save:")
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut n.auto_save, "");
                    ui.add_enabled(
                        n.auto_save,
                        egui::DragValue::new(&mut n.auto_save_minutes)
                            .range(1..=999)
                            .suffix(" minutes"),
                    );
                });
                ui.end_row();
                ui.label("");
                make_default = ui.button("Make Default").clicked();
                ui.end_row();
            });
        if make_default {
            self.make_default();
        }
    }

    fn templates_ui(&mut self, ui: &mut egui::Ui) {
        let mut category = self.category;
        let mut template = self.template;
        ui.horizontal_top(|ui| {
            column(ui, "Category:", 190.0, |ui| {
                for (i, c) in self.categories.iter().enumerate() {
                    if ui.selectable_label(category == i, &c.name).clicked() {
                        category = i;
                    }
                }
                if self.categories.is_empty() {
                    ui.weak("No templates in the settings folder's Templates.");
                }
            });
            column(ui, "Templates:", 240.0, |ui| {
                if let Some(c) = self.categories.get(self.category) {
                    for (i, t) in c.templates.iter().enumerate() {
                        let r = ui.selectable_label(template == i, &t.0);
                        if r.clicked() {
                            template = i;
                        }
                    }
                }
            });
            ui.vertical(|ui| {
                ui.set_width(PREVIEW.0 as f32 + 10.0);
                ui.label("Preview:");
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let size = egui::vec2(PREVIEW.0 as f32, PREVIEW.1 as f32);
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    if let Some(tex) = self.chosen.as_ref().and_then(|c| c.preview.as_ref()) {
                        let s = tex.size_vec2();
                        let r = egui::Rect::from_center_size(rect.center(), s);
                        ui.painter().image(
                            tex.id(),
                            r,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                });
                ui.add_space(8.0);
                ui.label("Description:");
                let d = self.chosen.as_ref().map_or("", |c| c.description.as_str());
                description_box(ui, d);
            });
        });
        if category != self.category {
            self.category = category;
            self.template = 0;
        } else {
            self.template = template;
        }
    }
}

impl Default for NewDocDialog {
    fn default() -> Self {
        Self::new()
    }
}

/// The preview's box (legacy 5.5's is about 200 × 155).
const PREVIEW: (u32, u32) = (200, 150);

fn column(ui: &mut egui::Ui, title: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.label(title);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_size(egui::vec2(width - 12.0, 310.0));
            egui::ScrollArea::vertical()
                .id_salt(title)
                .max_height(310.0)
                .show(ui, add);
        });
    });
}

fn description_box(ui: &mut egui::Ui, text: &str) {
    egui::Frame::group(ui.style())
        .fill(ui.visuals().extreme_bg_color)
        .show(ui, |ui| {
            ui.set_min_size(egui::vec2(ui.available_width(), 80.0));
            ui.label(text);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sizes in ruler units as legacy 5.5 shows 550 px (Document Settings, Properties).
    #[test]
    fn sizes_in_units() {
        assert_eq!(in_units(550.0, 0), "7.64");
        assert_eq!(in_units(400.0, 0), "5.56");
        assert_eq!(in_units(550.0, 2), "550");
        assert_eq!(in_units(550.0, 3), "19.30");
        assert_eq!(in_units(550.0, 4), "192.98");
        assert_eq!(in_units(400.0, 4), "140.35");
        assert_eq!(in_units(550.0, 5), "550");
        assert_eq!(UNIT_ABBR[0], "in");
        assert_eq!(typed_number("1in"), Some(1.0));
        assert_eq!(typed_number(" -2.5 cm"), Some(-2.5));
        assert_eq!(typed_number("12e"), Some(12.0));
        assert_eq!(typed_number("wide"), None);
    }

    #[test]
    fn types_as_legacy_lists_them() {
        let names: Vec<_> = TYPES.iter().map(|t| t.name).collect();
        assert_eq!(names[0], "ActionScript 3.0");
        assert_eq!(names[11], "Project");
        assert_eq!(TYPES.iter().filter(|t| t.kind.is_some()).count(), 6);
    }

    #[test]
    fn categories_and_templates_sort_ignoring_case() {
        let dir = std::env::temp_dir().join(format!("sc-templates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (c, t) in [
            ("Advertising", "88 x 31 Microbar"),
            ("Advertising", "120 x 600 Skyscraper"),
            ("Advertising", "120 x 240 Vertical"),
            ("AIR for Android", "Accelerometer"),
            ("Empty", ""),
        ] {
            std::fs::create_dir_all(dir.join(c)).unwrap();
            if !t.is_empty() {
                std::fs::write(dir.join(c).join(format!("{t}.fla")), b"").unwrap();
            }
        }
        let cats = scan(&dir);
        let names: Vec<_> = cats.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Advertising", "AIR for Android"]);
        let t: Vec<_> = cats[0].templates.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(
            t,
            [
                "120 x 240 Vertical",
                "120 x 600 Skyscraper",
                "88 x 31 Microbar"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ok_needs_a_class_name() {
        let mut d = NewDocDialog::with_root(None);
        assert!(matches!(d.ok(), Some(Outcome::Create(_))));
        d.set_type(6);
        assert!(d.ok().is_none());
        d.name = "Foo".into();
        assert!(matches!(
            d.ok(),
            Some(Outcome::Script("ActionScript 3.0 Class", n)) if n == "Foo"
        ));
        d.set_type(3);
        match d.ok() {
            Some(Outcome::Create(n)) => {
                assert_eq!(n.kind, DocKind::AirAndroid);
                assert_eq!((n.width, n.height), (480.0, 800.0));
            }
            _ => panic!(),
        }
    }
}
