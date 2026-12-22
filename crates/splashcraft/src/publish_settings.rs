//! File ▸ Publish Settings (Ctrl+Shift+F12), laid out as legacy 5.5's dialog: Profile, Player and
//! Script at the top; the formats on the left (ticked ones are published), the selected one's
//! settings on the right; the wrench next to Script opens the ActionScript 2.0 or 3.0 settings. The
//! dialog edits a copy of the document's `PublishSettings.xml` (`ide_command::publish_settings`):
//! OK keeps it, Publish keeps it and publishes, Cancel drops it. As in legacy 5.5, the change is
//! not a History step.

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_command::publish_settings::{
    self as ps, FORMAT_GROUP, FORMATS, GIF, HTML, JPEG, PLAYERS, PNG, SWF,
};
use ide_xfl::xml::XmlDoc;

/// What the dialog asks the app to do.
#[derive(Debug)]
pub enum Outcome {
    /// OK: keep these settings.
    Ok(XmlDoc),
    /// Publish: keep these settings and publish (the dialog stays open).
    Publish(XmlDoc),
    Cancel,
    /// The profile menu's Import profile…: a profile file to choose (then `import_file`).
    ImportProfile,
    /// Export profile…: this file (named after the profile) to save.
    ExportProfile(String, Vec<u8>),
    /// A file or folder for the ActionScript settings (then `picked`).
    Pick(PathPick),
    /// Document class ✓: check that class (then `alert` with the answer).
    CheckClass(String),
    /// Document class pencil: edit (or create) that class.
    EditClass(String),
    /// Include XMP metadata's wrench: File ▸ File Info….
    FileInfo,
}

/// A file or folder the ActionScript settings ask the app to pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPick {
    /// Library path ▸ Browse to SWC file: the selected entry's path, else a new entry.
    Swc(Option<usize>),
    /// Library path ▸ Browse to SWC folder.
    LibFolder(Option<usize>),
    /// Source path (AS3) or Classpath (AS2) ▸ Browse to path.
    SourceFolder(Option<usize>),
    /// Runtime Shared Library Settings ▸ Preloader SWF's folder button.
    PreloaderSwf,
    /// The folder button beside Output file (format index into `FORMATS`): a save dialog with the
    /// output file's name.
    Destination(usize),
    /// GIF's (`false`) or PNG's (`true`) custom Palette file.
    Palette(bool),
}

impl PathPick {
    pub fn folder(self) -> bool {
        matches!(self, PathPick::LibFolder(_) | PathPick::SourceFolder(_))
    }

    pub fn title(self) -> &'static str {
        match self {
            PathPick::Swc(_) => "Browse to SWC file",
            PathPick::LibFolder(_) => "Browse to SWC folder",
            PathPick::SourceFolder(_) => "Browse to path",
            PathPick::PreloaderSwf => "Browse to preloader SWF",
            PathPick::Destination(_) => "Select Publish Destination",
            PathPick::Palette(_) => "Open",
        }
    }
}

/// Library Path Item Options, while open: the entry (index into `libs`) being edited.
#[derive(Debug)]
struct ItemOptions {
    at: usize,
    entry: ps::LibraryEntry,
    version: Option<ps::LibraryVersion>,
    sel: Option<usize>,
}

/// The profile menu's name prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProfileOp {
    Create,
    Duplicate,
    Rename,
}

/// The ActionScript settings dialog (its own copy, kept on OK).
#[derive(Debug)]
struct ScriptDialog {
    x: XmlDoc,
    /// AS3's tab: 0 Source path, 1 Library path, 2 Config constants.
    tab: u8,
    paths: Vec<String>,
    constants: Vec<(String, String)>,
    selected: Option<usize>,
    /// AS3's library path, the selected entry, which entries are expanded, and the one whose
    /// path is being typed (after +).
    libs: Vec<ps::LibraryEntry>,
    lib_sel: Option<usize>,
    lib_open: Vec<bool>,
    lib_edit: Option<usize>,
    item: Option<ItemOptions>,
    /// A file to pick or a class to check, for the app.
    request: Option<Outcome>,
}

#[derive(Debug)]
pub struct PublishSettingsDialog {
    x: XmlDoc,
    /// The document's name without `.fla` (default file names).
    stem: String,
    /// The stage size (images and HTML "Match movie").
    size: (f64, f64),
    /// The format whose settings show (index into `FORMATS`).
    pane: usize,
    advanced: bool,
    scale_open: bool,
    /// Info...'s HTML Template Info: title, description, file name.
    template_info: Option<(String, String, String)>,
    colors_open: bool,
    /// Output file fields, per format, while edited.
    names: Vec<String>,
    prompt: Option<(ProfileOp, String)>,
    script: Option<ScriptDialog>,
    /// Sound Settings for the stream or event setting, while open.
    sound: Option<crate::sound::SoundSettingsDialog>,
    /// Only the ActionScript settings (File ▸ ActionScript Settings…, the Properties
    /// panel's Script wrench): closing them closes the dialog.
    script_only: bool,
    /// Import profile… of a profile whose name is taken: the file, and that name, while
    /// asking whether to replace it.
    replace: Option<(Vec<u8>, String)>,
    /// Import profile… or Export profile… chosen (or a request from the ActionScript
    /// settings), for the app.
    request: Option<Outcome>,
    /// An OK-only message, while shown.
    alert: Option<String>,
}

const QUALITY: &[&str] = &["Low", "Auto Low", "Auto High", "Medium", "High", "Best"];
const WINDOW_MODE: &[&str] = &["Window", "Opaque Windowless", "Transparent Windowless"];
const HTML_SIZE: &[&str] = &["Match Movie", "Pixels", "Percent"];
const SCALE: &[&str] = &["Default (Show all)", "No border", "Exact fit", "No scale"];
const HTML_ALIGN: &[&str] = &["Default", "Left", "Right", "Top", "Bottom"];
const H_ALIGN: &[&str] = &["Left", "Center", "Right"];
const V_ALIGN: &[&str] = &["Top", "Center", "Bottom"];
const PLAYBACK_SECURITY: &[&str] = &["Access local files only", "Access network only"];
const HARDWARE: &[&str] = &["None", "Level 1 - Direct", "Level 2 - GPU"];
const BIT_DEPTH: &[&str] = &["8-bit", "24-bit", "24-bit with Alpha"];
/// GIF / PNG colour menus.
const TRANSPARENT: &[&str] = &["Opaque", "Transparent", "Alpha"];
const DITHER: &[&str] = &["None", "Ordered", "Diffusion"];
const PALETTE: &[&str] = &["Web 216", "Adaptive", "Web Snap Adaptive", "Custom"];
const FILTER: &[&str] = &["None", "Sub", "Up", "Average", "Paeth", "Adaptive"];

impl PublishSettingsDialog {
    /// The dialog on `doc`'s settings (legacy 5.5's new-document ones when it has none), `stem`
    /// naming the default files.
    pub fn new(doc: &ide_model::Document, stem: &str) -> Self {
        let x = doc
            .publish_settings
            .clone()
            .unwrap_or_else(|| ps::new_document(stem));
        let mut d = Self {
            x,
            stem: stem.to_owned(),
            size: (doc.dom.width(), doc.dom.height()),
            pane: 0,
            advanced: true,
            scale_open: false,
            template_info: None,
            colors_open: false,
            names: Vec::new(),
            prompt: None,
            script: None,
            sound: None,
            script_only: false,
            replace: None,
            request: None,
            alert: None,
        };
        d.reload_names();
        d
    }

    /// The ActionScript 2.0 or 3.0 settings alone (File ▸ ActionScript Settings…, the
    /// Properties panel's Script wrench); OK keeps them, as Publish Settings' OK does.
    pub fn script_settings(doc: &ide_model::Document, stem: &str) -> Self {
        let mut d = Self::new(doc, stem);
        d.script = Some(ScriptDialog::new(&d.x));
        d.script_only = true;
        d
    }

    fn reload_names(&mut self) {
        self.names = FORMATS
            .iter()
            .map(|f| ps::file_name(&self.x, &self.stem, f))
            .collect();
    }

    /// Draws the dialog; `Some` once a button is pressed.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Outcome> {
        if self.script_only {
            let r = self.script_dialog(ctx);
            self.alert_frame(ctx);
            return match r {
                Some(true) => Some(Outcome::Ok(self.x.clone())),
                Some(false) => Some(Outcome::Cancel),
                None => self.request.take(),
            };
        }
        let mut out = None;
        let mut open = true;
        self.template_info_frame(ctx);
        egui::Window::new("Publish Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(540.0)
            .show_modal(ctx, |ui| {
                ui.add_enabled_ui(
                    self.script.is_none() && self.prompt.is_none() && self.template_info.is_none(),
                    |ui| {
                        self.top(ui);
                        ui.separator();
                        // Fits a small window, OK and Cancel too: the settings scroll.
                        let h = (ui.ctx().content_rect().height() - 220.0).clamp(160.0, 520.0);
                        let size = egui::vec2(ui.available_width(), h);
                        let top = egui::Layout::left_to_right(egui::Align::Min);
                        ui.allocate_ui_with_layout(size, top, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(150.0);
                                self.format_list(ui);
                            });
                            ui.separator();
                            ui.vertical(|ui| {
                                ui.set_width(360.0);
                                ui.set_min_height(h);
                                egui::ScrollArea::vertical().max_height(h).show(ui, |ui| {
                                    self.format_pane(ui);
                                });
                            });
                        });
                        ui.separator();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_sized([70.0, 20.0], egui::Button::new("OK"))
                                .ok_clicked()
                            {
                                out = Some(Outcome::Ok(self.x.clone()));
                            }
                            if ui
                                .add_sized([70.0, 20.0], egui::Button::new("Cancel"))
                                .cancel_clicked()
                            {
                                out = Some(Outcome::Cancel);
                            }
                            if ui
                                .add_sized([70.0, 20.0], egui::Button::new("Publish"))
                                .clicked()
                            {
                                out = Some(Outcome::Publish(self.x.clone()));
                            }
                        });
                    },
                );
            });
        if !open {
            out = Some(Outcome::Cancel);
        }
        self.profile_prompt(ctx);
        self.replace_prompt(ctx);
        self.alert_frame(ctx);
        if let Some(r) = self.request.take() {
            out = Some(r);
        }
        let _ = self.script_dialog(ctx);
        if let Some(d) = &mut self.sound
            && let Some(a) = d.show(ctx)
        {
            if let Some(c) = a {
                let which = if d.stream { "Stream" } else { "Event" };
                let (f, k) = c.publish_codes();
                ps::set(&mut self.x, SWF, &format!("{which}Format"), &f.to_string());
                ps::set(
                    &mut self.x,
                    SWF,
                    &format!("{which}Compress"),
                    &k.to_string(),
                );
            }
            self.sound = None;
        }
        out
    }

    fn top(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Profile:");
            let names = ps::profiles(&self.x);
            let cur = ps::current(&self.x);
            let mut sel = cur;
            egui::ComboBox::from_id_salt("ps-profile")
                .width(130.0)
                .selected_text(names.get(cur).cloned().unwrap_or_default())
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut sel, i, n);
                    }
                });
            if sel != cur {
                ps::select_profile(&mut self.x, sel);
                self.reload_names();
            }
            // Legacy 5.5's items, in its words.
            crate::icons::menu_button(ui, crate::icons::Icon::Settings, "Profile options", |ui| {
                for (label, op) in [
                    ("Create profile…", ProfileOp::Create),
                    ("Duplicate profile…", ProfileOp::Duplicate),
                    ("Rename profile…", ProfileOp::Rename),
                ] {
                    if ui.button(label).clicked() {
                        let name = match op {
                            ProfileOp::Rename => names.get(cur).cloned().unwrap_or_default(),
                            ProfileOp::Duplicate => {
                                format!("{} copy", names.get(cur).cloned().unwrap_or_default())
                            }
                            ProfileOp::Create => format!("Profile {}", names.len() + 1),
                        };
                        self.prompt = Some((op, name));
                        ui.close();
                    }
                }
                if ui.button("Import profile…").clicked() {
                    self.request = Some(Outcome::ImportProfile);
                    ui.close();
                }
                if ui.button("Export profile…").clicked() {
                    let name = names.get(cur).cloned().unwrap_or_default();
                    if let Some(bytes) = ps::profile_file(&self.x, Some(&name)) {
                        self.request = Some(Outcome::ExportProfile(name, bytes));
                    }
                    ui.close();
                }
                if ui
                    .add_enabled(names.len() > 1, egui::Button::new("Delete profile"))
                    .clicked()
                {
                    ps::delete_profile(&mut self.x);
                    self.reload_names();
                    ui.close();
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                if player_and_script(ui, &mut self.x, "ps") {
                    self.script = Some(ScriptDialog::new(&self.x));
                }
            });
        });
    }

    fn format_list(&mut self, ui: &mut egui::Ui) {
        let as3 = ps::script(&self.x) == 3;
        for (i, f) in FORMATS.iter().enumerate() {
            if i == 0 {
                ui.label(egui::RichText::new("PUBLISH").small().strong());
            }
            if i == 2 {
                ui.label(egui::RichText::new("OTHER FORMATS").small().strong());
            }
            ui.horizontal(|ui| {
                // Projectors are deferred: their rows stay greyed (a ticked one in a
                // document keeps its tick, which Publish skips).
                let projector = f.key.starts_with("projector");
                let enabled = (f.key != "swc" || as3) && !projector;
                let mut on = ps::flag(&self.x, FORMAT_GROUP, f.key, false);
                if ui
                    .add_enabled(enabled, egui::Checkbox::without_text(&mut on))
                    .changed()
                {
                    ps::set_flag(&mut self.x, FORMAT_GROUP, f.key, on);
                }
                let label =
                    ui.add_enabled(enabled, egui::Button::selectable(self.pane == i, f.label));
                if label.clicked() {
                    self.pane = i;
                }
            });
        }
    }

    fn output_file(&mut self, ui: &mut egui::Ui) {
        let i = self.pane;
        ui.horizontal(|ui| {
            ui.label("Output file:");
            let r = ui.add(egui::TextEdit::singleline(&mut self.names[i]).desired_width(250.0));
            if r.lost_focus() {
                let f = &FORMATS[i];
                let default = format!("{}.{}", self.stem, f.ext);
                // Back to the document's own name: the default name again.
                let name = if self.names[i].trim() == default {
                    ""
                } else {
                    self.names[i].as_str()
                };
                ps::set_file_name(&mut self.x, f, name);
                self.names[i] = ps::file_name(&self.x, &self.stem, f);
            }
            if ui
                .button("📁")
                .on_hover_text("Select Publish Destination")
                .clicked()
            {
                self.request = Some(Outcome::Pick(PathPick::Destination(i)));
            }
        });
        ui.add_space(6.0);
    }

    fn format_pane(&mut self, ui: &mut egui::Ui) {
        self.output_file(ui);
        match FORMATS[self.pane].key {
            "flash" => self.swf_pane(ui),
            "html" => self.html_pane(ui),
            "gif" => self.gif_pane(ui),
            "jpeg" => self.jpeg_pane(ui),
            "png" => self.png_pane(ui),
            _ => {}
        }
    }

    fn check(
        &mut self,
        ui: &mut egui::Ui,
        group: &str,
        key: &str,
        label: &str,
        default: bool,
    ) -> bool {
        let mut on = ps::flag(&self.x, group, key, default);
        if ui.checkbox(&mut on, label).changed() {
            ps::set_flag(&mut self.x, group, key, on);
        }
        on
    }

    fn number(
        &mut self,
        ui: &mut egui::Ui,
        group: &str,
        key: &str,
        range: std::ops::RangeInclusive<i64>,
        default: i64,
    ) {
        let mut v: i64 = ps::get(&self.x, group, key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default);
        if ui.add(egui::DragValue::new(&mut v).range(range)).changed() {
            ps::set(&mut self.x, group, key, &v.to_string());
        }
    }

    /// A drop-down over `items`, the value stored being the index (`offset` added).
    fn choice(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        group: &str,
        key: &str,
        items: &[&str],
        default: usize,
    ) {
        let cur: usize = ps::get(&self.x, group, key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default);
        let mut sel = cur;
        egui::ComboBox::from_id_salt(id)
            .width(160.0)
            .selected_text(
                items
                    .get(cur)
                    .map_or_else(|| format!("({cur})"), |s| (*s).to_owned()),
            )
            .show_ui(ui, |ui| {
                for (i, it) in items.iter().enumerate() {
                    ui.selectable_value(&mut sel, i, *it);
                }
            });
        if sel != cur {
            ps::set(&mut self.x, group, key, &sel.to_string());
        }
    }

    fn swf_pane(&mut self, ui: &mut egui::Ui) {
        let air = ps::player(&self.x).is_some_and(|i| PLAYERS[i].label.starts_with("AIR"));
        egui::Grid::new("ps-swf").num_columns(2).show(ui, |ui| {
            ui.label("JPEG Quality:");
            self.number(ui, SWF, "Quality", 0..=100, 80);
            ui.end_row();
            ui.label("");
            self.check(ui, SWF, "DeblockingFilter", "Enable JPEG deblocking", false);
            ui.end_row();
            for (label, which) in [("Audio stream:", "Stream"), ("Audio event:", "Event")] {
                ui.label(label);
                let (f, k) = sound_codes(&self.x, which);
                let text = crate::sound::compression_text(f, k);
                if ui
                    .link(text)
                    .on_hover_text(format!("Set {}", which))
                    .clicked()
                {
                    self.sound = Some(crate::sound::SoundSettingsDialog::new(
                        which == "Stream",
                        f,
                        k,
                    ));
                }
                ui.end_row();
            }
            ui.label("");
            self.check(ui, SWF, "OverrideSounds", "Override sound settings", false);
            ui.end_row();
            ui.label("");
            self.check(ui, SWF, "DeviceSound", "Export device sounds", false);
            ui.end_row();
        });
        ui.add_space(6.0);
        let head = if self.advanced {
            "ADVANCED ▼"
        } else {
            "ADVANCED ▶"
        };
        if ui
            .add(egui::Label::new(head).sense(egui::Sense::click()))
            .clicked()
        {
            self.advanced = !self.advanced;
        }
        if !self.advanced {
            return;
        }
        ui.indent("ps-adv", |ui| {
            self.check(ui, SWF, "CompressMovie", "Compress movie", true);
            self.check(ui, SWF, "InvisibleLayer", "Include hidden layers", true);
            ui.horizontal(|ui| {
                let on = self.check(ui, SWF, "IncludeXMP", "Include XMP metadata", true);
                if ui
                    .add_enabled(on, egui::Button::new("🔧"))
                    .on_hover_text("File Info")
                    .clicked()
                {
                    self.request = Some(Outcome::FileInfo);
                }
            });
            ui.add_space(4.0);
            self.check(ui, SWF, "Report", "Generate size report", false);
            self.check(ui, SWF, "OmitTraceActions", "Omit trace statements", false);
            let debug = self.check(ui, SWF, "DebuggingPermitted", "Permit debugging", false);
            let protect = self.check(ui, SWF, "Protect", "Protect from import", false);
            ui.add_enabled_ui(debug || protect, |ui| {
                ui.label("Password:");
                let mut pw = ps::get_or(&self.x, SWF, "DebuggingPassword", "");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut pw)
                            .password(true)
                            .desired_width(150.0),
                    )
                    .changed()
                {
                    ps::set(&mut self.x, SWF, "DebuggingPassword", &pw);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Script time limit:");
                self.number(ui, SWF, "ScriptStuckDelay", 1..=65535, 15);
                ui.label("seconds");
            });
            ui.label("Local playback security:");
            ui.add_enabled_ui(!air, |ui| {
                self.choice(ui, "ps-net", SWF, "UseNetwork", PLAYBACK_SECURITY, 0);
            });
            ui.label("Hardware acceleration:");
            self.choice(ui, "ps-hw", SWF, "HardwareAcceleration", HARDWARE, 0);
        });
    }

    fn size_rows(&mut self, ui: &mut egui::Ui, group: &str, id: &str) {
        egui::Grid::new(id).num_columns(2).show(ui, |ui| {
            ui.label("Size:");
            let matched = self.check(ui, group, "MatchMovieDim", "Match movie", true);
            ui.end_row();
            self.dimension(ui, group, "Width", !matched, self.size.0);
            self.dimension(ui, group, "Height", !matched, self.size.1);
        });
    }

    fn dimension(&mut self, ui: &mut egui::Ui, group: &str, key: &str, enabled: bool, movie: f64) {
        ui.label(format!("{key}:"));
        if enabled {
            ui.horizontal(|ui| {
                self.number(ui, group, key, 1..=8192, movie.round() as i64);
                ui.label("px");
            });
        } else {
            ui.weak(format!("{} px", movie.round()));
        }
        ui.end_row();
    }

    fn html_pane(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("ps-html").num_columns(2).show(ui, |ui| {
            ui.label("Template:");
            // Legacy 5.5's templates in the settings folder, by title; the setting holds the chosen
            // one's full path (as legacy 5.5 saves it), empty for the default one.
            let t = ps::get_or(&self.x, HTML, "TemplateFileName", "");
            let file = t.rsplit(['/', '\\']).next().unwrap_or("").to_owned();
            let templates = html_templates();
            // None set: the default (Default.html) when the settings folder has it, else ours.
            let file = if file.is_empty() || !templates.iter().any(|x| x.0 == file) {
                if templates.iter().any(|x| x.0 == "Default.html") {
                    "Default.html".to_owned()
                } else {
                    ide_publish::html::RUFFLE.to_owned()
                }
            } else {
                file
            };
            let current = templates.iter().find(|x| x.0 == file);
            let mut chosen = None;
            egui::ComboBox::from_id_salt("ps-template")
                .width(220.0)
                .selected_text(current.map_or(file.clone(), |x| x.1.clone()))
                .show_ui(ui, |ui| {
                    for (f, title, _) in &templates {
                        if ui.selectable_label(*f == file, title).clicked() {
                            chosen = Some(f.clone());
                        }
                    }
                });
            // Info...: the template's title, description and file.
            if ui.button("Info...").on_hover_text("Information").clicked() {
                let text = template_text(&file).unwrap_or_default();
                let (title, _) = ide_publish::html::template_info(&text);
                self.template_info = Some((
                    title,
                    ide_publish::html::template_description(&text),
                    file.clone(),
                ));
            }
            if let Some(f) = chosen
                && f != file
            {
                // A settings-folder template by its path (as legacy 5.5 saves it); ours by name.
                let path = crate::spelling::config_dir()
                    .map(|d| d.join("HTML").join(&f))
                    .filter(|p| p.is_file())
                    .map_or(f, |p| p.to_string_lossy().into_owned());
                ps::set(&mut self.x, HTML, "TemplateFileName", &path);
            }
            ui.end_row();
            ui.label("");
            // Only a template with a detection form can detect the player's version.
            let can_detect = current.is_some_and(|x| x.2);
            let detect = ui
                .add_enabled_ui(can_detect, |ui| {
                    self.check(
                        ui,
                        HTML,
                        "VersionDetectionIfAvailable",
                        "Detect Player Version",
                        false,
                    )
                })
                .inner
                && can_detect;
            ui.end_row();
            ui.label("");
            // Version: the major as it is, minor and revision editable with detection on (an edit
            // goes in front of the default list; the page still takes the version from
            // PlayerVersions.xml, as legacy 5.5's does).
            ui.horizontal(|ui| {
                let v = ps::get_or(&self.x, HTML, "VersionInfo", "");
                let first = v.split(';').next().unwrap_or_default().to_owned();
                let n: Vec<u32> = first
                    .split(',')
                    .map(|p| p.trim().parse().unwrap_or(0))
                    .chain(std::iter::repeat(0))
                    .take(4)
                    .collect();
                ui.label(format!("Version: {} .", n[0]));
                let (mut minor, mut rev) = (n[1], n[2]);
                let a = ui
                    .add_enabled(detect, egui::DragValue::new(&mut minor).range(0..=999))
                    .changed();
                ui.label(".");
                let b = ui
                    .add_enabled(detect, egui::DragValue::new(&mut rev).range(0..=9999))
                    .changed();
                if a || b {
                    let entry = format!("{},{minor},{rev},{}", n[0], n[3]);
                    ps::set(
                        &mut self.x,
                        HTML,
                        "VersionInfo",
                        &edit_version_info(&v, &entry),
                    );
                }
            });
            ui.end_row();
            ui.label("Size:");
            self.choice(ui, "ps-units", HTML, "Units", HTML_SIZE, 0);
            ui.end_row();
            let units = ps::get_or(&self.x, HTML, "Units", "0");
            let matched = units.trim() == "0";
            let unit = if units.trim() == "2" { "%" } else { "px" };
            for (key, movie) in [("Width", self.size.0), ("Height", self.size.1)] {
                ui.label(format!("{key}:"));
                if matched {
                    ui.weak(format!("{} px", movie.round()));
                } else {
                    ui.horizontal(|ui| {
                        self.number(ui, HTML, key, 1..=8192, movie.round() as i64);
                        ui.label(unit);
                    });
                }
                ui.end_row();
            }
            ui.label("Playback:");
            ui.vertical(|ui| {
                self.check(ui, HTML, "StartPaused", "Paused at start", false);
                self.check(ui, HTML, "Loop", "Loop", true);
                self.check(ui, HTML, "DisplayMenu", "Display menu", true);
                self.check(ui, HTML, "DeviceFont", "Device font", false);
            });
            ui.end_row();
            ui.label("Quality:");
            self.choice(ui, "ps-q", HTML, "Quality", QUALITY, 4);
            ui.end_row();
            ui.label("Window Mode:");
            self.choice(ui, "ps-wm", HTML, "WindowMode", WINDOW_MODE, 0);
            ui.end_row();
            ui.label("");
            self.check(ui, HTML, "showTagWarnMsg", "Show warning message", true);
            ui.end_row();
        });
        ui.add_space(6.0);
        let head = if self.scale_open {
            "SCALE AND ALIGNMENT ▼"
        } else {
            "SCALE AND ALIGNMENT ▶"
        };
        if ui
            .add(egui::Label::new(head).sense(egui::Sense::click()))
            .clicked()
        {
            self.scale_open = !self.scale_open;
        }
        if self.scale_open {
            egui::Grid::new("ps-scale").num_columns(2).show(ui, |ui| {
                ui.label("Scale:");
                self.choice(ui, "ps-scale-c", HTML, "Scale", SCALE, 0);
                ui.end_row();
                ui.label("HTML alignment:");
                self.choice(ui, "ps-align", HTML, "Align", HTML_ALIGN, 0);
                ui.end_row();
                ui.label("SWF horizontal alignment:");
                self.choice(ui, "ps-ha", HTML, "HorizontalAlignment", H_ALIGN, 1);
                ui.end_row();
                ui.label("SWF vertical alignment:");
                self.choice(ui, "ps-va", HTML, "VerticalAlignment", V_ALIGN, 1);
                ui.end_row();
            });
        }
    }

    fn gif_pane(&mut self, ui: &mut egui::Ui) {
        self.size_rows(ui, GIF, "ps-gif-size");
        ui.horizontal(|ui| {
            ui.label("Playback:");
            let animated = ps::flag(&self.x, GIF, "Animated", false);
            let mut sel = animated;
            egui::ComboBox::from_id_salt("ps-gif-anim")
                .selected_text(if animated { "Animated" } else { "Static" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut sel, false, "Static");
                    ui.selectable_value(&mut sel, true, "Animated");
                });
            if sel != animated {
                ps::set_flag(&mut self.x, GIF, "Animated", sel);
            }
        });
        let animated = ps::flag(&self.x, GIF, "Animated", false);
        ui.add_enabled_ui(animated, |ui| {
            let mut forever = ps::flag(&self.x, GIF, "Loop", true);
            if ui
                .radio_value(&mut forever, true, "Loop continuously")
                .changed()
            {
                ps::set_flag(&mut self.x, GIF, "Loop", true);
            }
            ui.horizontal(|ui| {
                if ui
                    .radio_value(&mut forever, false, "Repeat times:")
                    .changed()
                {
                    ps::set_flag(&mut self.x, GIF, "Loop", false);
                }
                let mut n: i64 = ps::get_or(&self.x, GIF, "LoopCount", "1")
                    .trim()
                    .parse()
                    .unwrap_or(1);
                if ui
                    .add(egui::DragValue::new(&mut n).range(0..=65535))
                    .changed()
                {
                    ps::set(&mut self.x, GIF, "LoopCount", &n.to_string());
                }
            });
        });
        self.colors(ui, GIF, "COLORS");
    }

    fn jpeg_pane(&mut self, ui: &mut egui::Ui) {
        self.size_rows(ui, JPEG, "ps-jpeg-size");
        ui.horizontal(|ui| {
            ui.label("Quality:");
            self.number(ui, JPEG, "Quality", 0..=100, 80);
        });
        self.check(ui, JPEG, "Progressive", "Progressive", false);
    }

    fn png_pane(&mut self, ui: &mut egui::Ui) {
        self.size_rows(ui, PNG, "ps-png-size");
        self.colors(ui, PNG, "COLORS AND FILTER");
    }

    /// GIF's Colors and PNG's Colors and Filter (the options that are on/off).
    fn colors(&mut self, ui: &mut egui::Ui, group: &str, title: &str) {
        ui.add_space(6.0);
        let head = format!("{title} {}", if self.colors_open { "▼" } else { "▶" });
        if ui
            .add(egui::Label::new(head).sense(egui::Sense::click()))
            .clicked()
        {
            self.colors_open = !self.colors_open;
        }
        if !self.colors_open {
            return;
        }
        ui.indent("ps-colors", |ui| {
            if group == PNG {
                ui.horizontal(|ui| {
                    ui.label("Bit depth:");
                    let cur = ps::get_or(&self.x, PNG, "BitDepth", "24-bit with Alpha");
                    let mut sel = cur.clone();
                    egui::ComboBox::from_id_salt("ps-png-bits")
                        .selected_text(&cur)
                        .show_ui(ui, |ui| {
                            for b in BIT_DEPTH {
                                ui.selectable_value(&mut sel, (*b).to_owned(), *b);
                            }
                        });
                    if sel != cur {
                        ps::set(&mut self.x, PNG, "BitDepth", &sel);
                    }
                });
            }
            self.check(ui, group, "OptimizeColors", "Optimize colors", true);
            self.check(ui, group, "Interlace", "Interlace", false);
            self.check(ui, group, "Smooth", "Smooth", true);
            self.check(ui, group, "DitherSolids", "Dither solids", false);
            self.check(ui, group, "RemoveGradients", "Remove gradients", false);
            // Legacy 5.5's menus, saved as their labels, the first left empty. PNG's are for 8-bit
            // only.
            let png = group == PNG;
            let indexed =
                !png || ps::get_or(&self.x, PNG, "BitDepth", "24-bit with Alpha") == "8-bit";
            if !png {
                let t = self.option(
                    ui,
                    GIF,
                    "TransparentOption",
                    "Transparent:",
                    TRANSPARENT,
                    true,
                );
                ui.add_enabled_ui(t == "Alpha", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Threshold:");
                        self.number(ui, GIF, "TransparentAlpha", 0..=255, 128);
                    });
                });
            }
            self.option(ui, group, "DitherOption", "Dither:", DITHER, indexed);
            let palette = self.option(
                ui,
                group,
                "PaletteOption",
                "Palette Type:",
                PALETTE,
                indexed,
            );
            ui.add_enabled_ui(indexed && palette == "Adaptive", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Max colors:");
                    self.number(ui, group, "MaxColors", 2..=255, 255);
                });
            });
            ui.add_enabled_ui(indexed && palette == "Custom", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Palette:");
                    let mut name = ps::get_or(&self.x, group, "PaletteName", "");
                    if ui
                        .add(egui::TextEdit::singleline(&mut name).desired_width(200.0))
                        .changed()
                    {
                        ps::set(&mut self.x, group, "PaletteName", &name);
                    }
                    if ui.button("📁").clicked() {
                        self.request = Some(Outcome::Pick(PathPick::Palette(png)));
                    }
                });
            });
            if png {
                self.option(ui, PNG, "FilterOption", "Filter Options:", FILTER, true);
            }
        });
    }

    /// A menu of `items` stored as the chosen label (the first one as empty); returns the
    /// label shown.
    fn option(
        &mut self,
        ui: &mut egui::Ui,
        group: &str,
        key: &str,
        label: &str,
        items: &[&str],
        enabled: bool,
    ) -> String {
        let stored = ps::get_or(&self.x, group, key, "");
        let cur = if stored.is_empty() || !items.contains(&stored.as_str()) {
            items[0].to_owned()
        } else {
            stored
        };
        let mut sel = cur.clone();
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                ui.label(label);
                egui::ComboBox::from_id_salt(("ps-opt", group, key))
                    .selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for i in items {
                            ui.selectable_value(&mut sel, (*i).to_owned(), *i);
                        }
                    });
            });
        });
        if sel != cur {
            let v = if sel == items[0] { "" } else { sel.as_str() };
            ps::set(&mut self.x, group, key, v);
        }
        sel
    }

    /// Import profile…'s chosen file: added and made current, or, when a profile has its name,
    /// asked about first (legacy 5.5: "There is already a profile named 'Default'.
    /// Replace with imported profile?"). An error message if it isn't a profile.
    pub fn import_file(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        let name = ps::profile_name(&bytes).ok_or("The file is not a publish profile.")?;
        if ps::profiles(&self.x).contains(&name) {
            self.replace = Some((bytes, name));
        } else {
            ps::import_profile(&mut self.x, &bytes);
            self.reload_names();
        }
        Ok(())
    }

    fn replace_prompt(&mut self, ctx: &egui::Context) {
        let Some((_, name)) = &self.replace else {
            return;
        };
        let mut done = None;
        crate::modal::alert(ctx, "ps-replace-profile", |ui| {
            ui.label(format!(
                "There is already a profile named '{name}'. Replace with imported profile?"
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("OK").ok_clicked() {
                    done = Some(true);
                }
                if ui.button("Cancel").cancel_clicked() {
                    done = Some(false);
                }
            });
        });
        if let Some(ok) = done
            && let Some((bytes, _)) = self.replace.take()
            && ok
        {
            ps::import_profile(&mut self.x, &bytes);
            self.reload_names();
        }
    }

    fn profile_prompt(&mut self, ctx: &egui::Context) {
        let Some((op, name)) = &mut self.prompt else {
            return;
        };
        let title = match op {
            ProfileOp::Create => "Create New Profile",
            ProfileOp::Duplicate => "Duplicate Profile",
            ProfileOp::Rename => "Profile Properties",
        };
        let mut done = None;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Profile name:");
                    ui.text_edit_singleline(name);
                });
                ui.horizontal(|ui| {
                    let taken = ps::profiles(&self.x).iter().any(|n| n == name.trim())
                        && *op != ProfileOp::Rename;
                    if ui
                        .add_enabled(!name.trim().is_empty() && !taken, egui::Button::new("OK"))
                        .ok_clicked()
                    {
                        done = Some(true);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        done = Some(false);
                    }
                });
            });
        if let Some(ok) = done {
            let (op, name) = self.prompt.take().expect("the prompt is open");
            if ok {
                let name = name.trim();
                match op {
                    ProfileOp::Create => ps::add_profile(&mut self.x, name, false, &self.stem),
                    ProfileOp::Duplicate => ps::add_profile(&mut self.x, name, true, &self.stem),
                    ProfileOp::Rename => ps::rename_profile(&mut self.x, name),
                }
                self.reload_names();
            }
        }
    }

    /// The ActionScript settings window while open; `Some(ok)` when it closes.
    fn script_dialog(&mut self, ctx: &egui::Context) -> Option<bool> {
        let d = self.script.as_mut()?;
        let as3 = ps::script(&d.x) == 3;
        let mut done = None;
        let title = if as3 {
            "Advanced ActionScript 3.0 Settings"
        } else {
            "ActionScript 2.0 Settings"
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                if as3 {
                    d.as3(ui);
                } else {
                    d.as2(ui);
                }
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
        d.item_options(ctx);
        if let Some(r) = d.request.take() {
            self.request = Some(r);
        }
        if let Some(ok) = done {
            let mut d = self.script.take().expect("the dialog is open");
            if ok {
                d.store();
                self.x = d.x;
            }
        }
        done
    }

    /// The app's answer to [`Outcome::Pick`]: the chosen file or folder. A publish
    /// destination in the document's folder (`doc_dir`) is kept as its name, else its path.
    #[cfg(test)]
    pub fn picked(&mut self, pick: PathPick, path: &std::path::Path) {
        self.picked_in(pick, path, None);
    }

    /// [`Self::picked`], with the document's folder for a destination.
    pub fn picked_in(
        &mut self,
        pick: PathPick,
        path: &std::path::Path,
        doc_dir: Option<&std::path::Path>,
    ) {
        match pick {
            PathPick::Destination(i) if i < FORMATS.len() => {
                let name = match (doc_dir, path.parent(), path.file_name()) {
                    (Some(d), Some(p), Some(n)) if p == d => n.to_string_lossy().into_owned(),
                    _ => path.to_string_lossy().into_owned(),
                };
                ps::set_file_name(&mut self.x, &FORMATS[i], &name);
                self.names[i] = ps::file_name(&self.x, &self.stem, &FORMATS[i]);
            }
            PathPick::Palette(png) => {
                let group = if png { PNG } else { GIF };
                ps::set(&mut self.x, group, "PaletteName", &path.to_string_lossy());
            }
            _ => {
                if let Some(d) = &mut self.script {
                    d.picked(pick, &path.to_string_lossy());
                }
            }
        }
    }

    /// Format `i`'s output file name as shown (the folder button's save dialog name).
    pub fn output_name(&self, i: usize) -> String {
        self.names.get(i).cloned().unwrap_or_default()
    }

    /// An OK-only message over the dialog (the Document class ✓'s answer).
    pub fn alert(&mut self, text: String) {
        self.alert = Some(text);
    }

    fn alert_frame(&mut self, ctx: &egui::Context) {
        let Some(text) = &self.alert else { return };
        let mut ok = false;
        crate::modal::alert(ctx, "ps-alert", |ui| {
            ui.set_max_width(420.0);
            ui.label(text.as_str());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ok = ui.button("OK").only_clicked();
            });
        });
        if ok {
            self.alert = None;
        }
    }
}

/// The Player and Script drop-downs, Script's wrench after it (Publish Settings' top and
/// Properties ▸ Document ▸ PUBLISH). Changes go into `x`; whether the wrench was clicked.
pub fn player_and_script(ui: &mut egui::Ui, x: &mut XmlDoc, salt: &str) -> bool {
    // The Properties panel's have legacy 5.5's tooltips (piDocumentPlayer).
    let props = salt == "properties";
    let mut wrench = false;
    ui.horizontal(|ui| {
        ui.label("Player:");
        let cur = ps::player(x);
        let text = cur.map_or_else(
            || {
                format!(
                    "SWF {} {}",
                    ps::get_or(x, SWF, "Version", "?"),
                    ps::get_or(x, SWF, "ExternalPlayer", "")
                )
            },
            |i| PLAYERS[i].label.to_owned(),
        );
        let mut sel = cur;
        let r = egui::ComboBox::from_id_salt((salt, "player"))
            .width(170.0)
            .selected_text(text)
            .show_ui(ui, |ui| {
                for (i, p) in PLAYERS.iter().enumerate() {
                    ui.selectable_value(&mut sel, Some(i), p.label);
                }
            })
            .response;
        if props {
            r.on_hover_text("Player Version");
        }
        if sel != cur
            && let Some(i) = sel
        {
            ps::set_player(x, i);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Script:");
        let allowed = ps::player(x).map_or(&[1u8, 2, 3][..], |i| PLAYERS[i].scripts);
        let cur = ps::script(x);
        let mut sel = cur;
        let r = egui::ComboBox::from_id_salt((salt, "script"))
            .width(170.0)
            .selected_text(format!("ActionScript {cur}.0"))
            .show_ui(ui, |ui| {
                for v in 1..=3u8 {
                    ui.add_enabled_ui(allowed.contains(&v), |ui| {
                        ui.selectable_value(&mut sel, v, format!("ActionScript {v}.0"));
                    });
                }
            })
            .response;
        if props {
            r.on_hover_text("ActionScript Version");
        }
        if sel != cur {
            ps::set(x, SWF, "ActionScriptVersion", &sel.to_string());
        }
        wrench = crate::icons::small_button(ui, crate::icons::Icon::Wrench, false, cur >= 2)
            .on_hover_text(if props {
                "Edit ActionScript settings"
            } else {
                "ActionScript Settings"
            })
            .clicked();
    });
    wrench
}

/// A sound default's (…Format, …Compress) codes (`Stream` or `Event`; legacy 5.5's new-document
/// default is MP3, 16 kbps, Mono).
fn sound_codes(x: &XmlDoc, which: &str) -> (i32, u32) {
    let format = ps::get_or(x, SWF, &format!("{which}Format"), "0");
    let compress = ps::get_or(x, SWF, &format!("{which}Compress"), "7");
    (
        format.trim().parse().unwrap_or(0),
        compress.trim().parse().unwrap_or(7),
    )
}

impl ScriptDialog {
    fn new(x: &XmlDoc) -> Self {
        let as3 = ps::script(x) == 3;
        Self {
            x: x.clone(),
            tab: 0,
            paths: ps::paths(
                x,
                if as3 {
                    "AS3PackagePaths"
                } else {
                    "PackagePaths"
                },
            ),
            constants: ps::config_constants(x),
            selected: None,
            libs: ps::library_entries(x),
            lib_sel: None,
            lib_open: vec![false; ps::library_entries(x).len()],
            lib_edit: None,
            item: None,
            request: None,
        }
    }

    /// The app's answer to a [`PathPick`].
    fn picked(&mut self, pick: PathPick, path: &str) {
        match pick {
            PathPick::Swc(at) | PathPick::LibFolder(at) => {
                match at.filter(|&i| i < self.libs.len()) {
                    // The entry's path replaced: its linkage kept, its RSL URLs dropped.
                    Some(i) => {
                        let e = &mut self.libs[i];
                        e.path = path.to_owned();
                        e.urls.clear();
                        e.uses_default = false;
                        if !e.is_swc() && e.linkage == ps::Linkage::Rsl {
                            e.linkage = ps::Linkage::Merge;
                        }
                    }
                    None => {
                        self.libs.push(ps::LibraryEntry::new(path));
                        self.lib_open.push(false);
                        self.lib_sel = Some(self.libs.len() - 1);
                    }
                }
            }
            PathPick::SourceFolder(at) => match at.filter(|&i| i < self.paths.len()) {
                Some(i) => self.paths[i] = path.to_owned(),
                None => {
                    self.paths.push(path.to_owned());
                    self.selected = Some(self.paths.len() - 1);
                }
            },
            PathPick::PreloaderSwf => ps::set(&mut self.x, SWF, "RSLPreloaderSWF", path),
            PathPick::Destination(_) | PathPick::Palette(_) => {}
        }
    }

    /// Writes the list fields back into the copy.
    fn store(&mut self) {
        if ps::script(&self.x) == 3 {
            ps::set_paths(&mut self.x, "AS3PackagePaths", &self.paths);
            ps::set_config_constants(&mut self.x, &self.constants);
            let libs: Vec<ps::LibraryEntry> = self
                .libs
                .iter()
                .filter(|e| !e.path.trim().is_empty())
                .cloned()
                .collect();
            if libs != ps::library_entries(&self.x) {
                ps::set_library_entries(&mut self.x, &libs);
            }
        } else {
            ps::set_paths(&mut self.x, "PackagePaths", &self.paths);
        }
    }

    /// A frame number from 1; no upper limit is checked (the AS3 Settings' Export classes in frame
    /// kept 99999, and made 0 a 1).
    fn frame_field(&mut self, ui: &mut egui::Ui, key: &str) {
        let mut v: i64 = ps::get_or(&self.x, SWF, key, "1")
            .trim()
            .parse()
            .unwrap_or(1);
        if ui
            .add(egui::DragValue::new(&mut v).range(1..=i64::from(i32::MAX)))
            .changed()
        {
            ps::set(&mut self.x, SWF, key, &v.to_string());
        }
    }

    fn as2(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Export frame for classes:");
            self.frame_field(ui, "PackageExportFrame");
        });
        ui.label("Classpath:");
        self.path_list(ui, "Folders containing ActionScript class files.");
    }

    fn as3(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("as3-top").num_columns(2).show(ui, |ui| {
            ui.label("Document class:");
            let mut c = ps::get_or(&self.x, SWF, "DocumentClass", "");
            ui.horizontal(|ui| {
                if ui
                    .add(egui::TextEdit::singleline(&mut c).desired_width(220.0))
                    .changed()
                {
                    ps::set(&mut self.x, SWF, "DocumentClass", &c);
                }
                if crate::icons::small_button(ui, crate::icons::Icon::ActCheck, false, true)
                    .on_hover_text("Validate class definition")
                    .clicked()
                {
                    self.request = Some(Outcome::CheckClass(c.trim().to_owned()));
                }
                if crate::icons::small_button(ui, crate::icons::Icon::Pencil, false, true)
                    .on_hover_text("Edit class definition")
                    .clicked()
                {
                    self.request = Some(Outcome::EditClass(c.trim().to_owned()));
                }
            });
            ui.end_row();
            ui.label("Export classes in frame:");
            self.frame_field(ui, "AS3ExportFrame");
            ui.end_row();
            ui.label("Errors:");
            ui.vertical(|ui| {
                for (s, label) in [
                    (ps::AS3_STRICT, "Strict Mode"),
                    (ps::AS3_WARNINGS, "Warnings Mode"),
                ] {
                    let mut on = ps::as3_switch(&self.x, s);
                    if ui.checkbox(&mut on, label).changed() {
                        ps::set_as3_switch(&mut self.x, s, on);
                    }
                }
            });
            ui.end_row();
            ui.label("Stage:");
            let mut on = ps::as3_switch(&self.x, ps::AS3_AUTO_DECLARE);
            if ui
                .checkbox(&mut on, "Automatically declare stage instances")
                .changed()
            {
                ps::set_as3_switch(&mut self.x, ps::AS3_AUTO_DECLARE, on);
            }
            ui.end_row();
            ui.label("Dialect:");
            let cur = ps::get_or(&self.x, SWF, "AS3Dialect", "AS3");
            let mut sel = cur.clone();
            egui::ComboBox::from_id_salt("as3-dialect")
                .selected_text(if cur == "ES" {
                    "ECMAScript"
                } else {
                    "ActionScript 3.0 (Recommended)"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut sel,
                        "AS3".to_owned(),
                        "ActionScript 3.0 (Recommended)",
                    );
                    ui.selectable_value(&mut sel, "ES".to_owned(), "ECMAScript");
                });
            if sel != cur {
                ps::set(&mut self.x, SWF, "AS3Dialect", &sel);
            }
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, 0, "Source path");
            ui.selectable_value(&mut self.tab, 1, "Library path");
            ui.selectable_value(&mut self.tab, 2, "Config constants");
        });
        ui.separator();
        match self.tab {
            0 => self.path_list(ui, "Folders containing ActionScript class files."),
            1 => self.library_path(ui),
            _ => self.constants_table(ui),
        }
    }

    /// An editable list of folders with + − ↑ ↓ (the selected row).
    fn path_list(&mut self, ui: &mut egui::Ui, note: &str) {
        ui.horizontal(|ui| {
            if crate::icons::small_button(ui, crate::icons::Icon::Plus, false, true)
                .on_hover_text("Add new path")
                .clicked()
            {
                self.paths.push(String::new());
                self.selected = Some(self.paths.len() - 1);
            }
            let sel = self.selected.filter(|&i| i < self.paths.len());
            if crate::icons::small_button(ui, crate::icons::Icon::Minus, false, sel.is_some())
                .clicked()
                && let Some(i) = sel
            {
                self.paths.remove(i);
                self.selected = None;
            }
            if crate::icons::small_button(ui, crate::icons::Icon::LibFolder, false, true)
                .on_hover_text("Browse to path")
                .clicked()
            {
                self.request = Some(Outcome::Pick(PathPick::SourceFolder(sel)));
            }
            if crate::icons::small_button(
                ui,
                crate::icons::Icon::ArrowUp,
                false,
                sel.is_some_and(|i| i > 0),
            )
            .clicked()
                && let Some(i) = sel
            {
                self.paths.swap(i, i - 1);
                self.selected = Some(i - 1);
            }
            if crate::icons::small_button(
                ui,
                crate::icons::Icon::ArrowDown,
                false,
                sel.is_some_and(|i| i + 1 < self.paths.len()),
            )
            .clicked()
                && let Some(i) = sel
            {
                self.paths.swap(i, i + 1);
                self.selected = Some(i + 1);
            }
        });
        egui::Frame::new()
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .inner_margin(4.0)
            .show(ui, |ui| {
                ui.set_min_size(egui::vec2(360.0, 160.0));
                for (i, p) in self.paths.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if crate::icons::small_button(
                            ui,
                            crate::icons::Icon::LibFolder,
                            self.selected == Some(i),
                            true,
                        )
                        .clicked()
                        {
                            self.selected = Some(i);
                        }
                        let r = ui.add(egui::TextEdit::singleline(p).desired_width(320.0));
                        if r.gained_focus() {
                            self.selected = Some(i);
                        }
                    });
                }
            });
        ui.weak(note);
    }

    /// The Library path tab: the entries as a tree, their toolbar, and the Runtime Shared Library
    /// Settings.
    fn library_path(&mut self, ui: &mut egui::Ui) {
        use crate::icons::{Icon, small_button};
        self.lib_open.resize(self.libs.len(), false);
        let sel = self.lib_sel.filter(|&i| i < self.libs.len());
        ui.horizontal(|ui| {
            ui.label("SWC files or folders containing SWC files");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n = self.libs.len();
                if small_button(ui, Icon::ArrowDown, false, sel.is_some_and(|i| i + 1 < n))
                    .clicked()
                    && let Some(i) = sel
                {
                    self.libs.swap(i, i + 1);
                    self.lib_open.swap(i, i + 1);
                    self.lib_sel = Some(i + 1);
                }
                if small_button(ui, Icon::ArrowUp, false, sel.is_some_and(|i| i > 0)).clicked()
                    && let Some(i) = sel
                {
                    self.libs.swap(i, i - 1);
                    self.lib_open.swap(i, i - 1);
                    self.lib_sel = Some(i - 1);
                }
                if small_button(ui, Icon::LibFolder, false, true)
                    .on_hover_text("Browse to SWC folder")
                    .clicked()
                {
                    self.request = Some(Outcome::Pick(PathPick::LibFolder(sel)));
                }
                if small_button(ui, Icon::Swc, false, true)
                    .on_hover_text("Browse to SWC file")
                    .clicked()
                {
                    self.request = Some(Outcome::Pick(PathPick::Swc(sel)));
                }
                if small_button(ui, Icon::Minus, false, sel.is_some())
                    .on_hover_text("Remove selected path")
                    .clicked()
                    && let Some(i) = sel
                {
                    self.libs.remove(i);
                    self.lib_open.remove(i);
                    self.lib_sel = None;
                    self.lib_edit = None;
                }
                if small_button(ui, Icon::Plus, false, true)
                    .on_hover_text("Add new path")
                    .clicked()
                {
                    self.libs.push(ps::LibraryEntry::new(""));
                    self.lib_open.push(false);
                    self.lib_sel = Some(self.libs.len() - 1);
                    self.lib_edit = self.lib_sel;
                }
                if small_button(ui, Icon::PanelInfo, false, sel.is_some())
                    .on_hover_text("Library path item options")
                    .clicked()
                    && let Some(i) = sel
                {
                    self.open_item(i);
                }
            });
        });
        let default = ps::default_linkage(&self.x);
        let mut open_item = None;
        egui::Frame::new()
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .inner_margin(4.0)
            .show(ui, |ui| {
                ui.set_min_size(egui::vec2(380.0, 150.0));
                egui::ScrollArea::both()
                    .max_height(150.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for i in 0..self.libs.len() {
                            if let Some(at) = self.library_row(ui, i, default) {
                                open_item = Some(at);
                            }
                        }
                    });
            });
        if let Some(i) = open_item {
            self.open_item(i);
        }
        ui.add_space(4.0);
        ui.label("Runtime Shared Library Settings");
        egui::Grid::new("rsl-settings")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Default linkage:");
                let mut d = default;
                egui::ComboBox::from_id_salt("rsl-default")
                    .width(190.0)
                    .selected_text(d.menu_label())
                    .show_ui(ui, |ui| {
                        for l in [ps::Linkage::Rsl, ps::Linkage::Merge] {
                            ui.selectable_value(&mut d, l, l.menu_label());
                        }
                    });
                if d != default {
                    ps::set(&mut self.x, SWF, "DefaultLibraryLinkage", d.value());
                }
                ui.end_row();
                // How runtime shared libraries load: legacy 5.5's "wrap" (a preloader SWF) or
                // "event" (a custom preloader loop in the movie).
                ui.label("Preloader method:");
                let cur =
                    ps::get(&self.x, SWF, "RSLPreloaderMethod").unwrap_or_else(|| "wrap".into());
                let mut m = cur.clone();
                // Merged into code greys the preloader's settings, whatever an entry's own linkage
                // is.
                let rsl = d == ps::Linkage::Rsl;
                ui.add_enabled_ui(rsl, |ui| {
                    egui::ComboBox::from_id_salt("rsl-preloader")
                        .width(190.0)
                        .selected_text(if cur == "event" {
                            "Custom preloader loop"
                        } else {
                            "Preloader SWF"
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut m, "wrap".to_owned(), "Preloader SWF");
                            ui.selectable_value(
                                &mut m,
                                "event".to_owned(),
                                "Custom preloader loop",
                            );
                        });
                });
                if m != cur {
                    ps::set(&mut self.x, SWF, "RSLPreloaderMethod", &m);
                }
                ui.end_row();
                // With the custom loop, or no preloader, the field shows empty, the file keeping
                // its value.
                ui.label("Preloader SWF:");
                ui.horizontal(|ui| {
                    let off = !rsl || m == "event";
                    let mut swf = if off {
                        String::new()
                    } else {
                        ps::get_or(&self.x, SWF, "RSLPreloaderSWF", "")
                    };
                    if ui
                        .add_enabled(
                            !off,
                            egui::TextEdit::singleline(&mut swf).desired_width(170.0),
                        )
                        .changed()
                    {
                        ps::set(&mut self.x, SWF, "RSLPreloaderSWF", &swf);
                    }
                    if small_button(ui, Icon::LibFolder, false, !off).clicked() {
                        self.request = Some(Outcome::Pick(PathPick::PreloaderSwf));
                    }
                });
                ui.end_row();
            });
    }

    /// One library path entry and, expanded, its detail rows; `Some(i)` when double-clicked.
    fn library_row(&mut self, ui: &mut egui::Ui, i: usize, default: ps::Linkage) -> Option<usize> {
        use crate::icons::{Icon, small_button};
        let mut open_item = None;
        let selected = self.lib_sel == Some(i);
        let e = self.libs[i].clone();
        ui.horizontal(|ui| {
            let tri = if self.lib_open[i] { "⏷" } else { "⏵" };
            if ui
                .add(egui::Button::new(tri).frame(false).small())
                .clicked()
            {
                self.lib_open[i] = !self.lib_open[i];
            }
            let icon = if e.is_swc() {
                Icon::Swc
            } else {
                Icon::LibFolder
            };
            if small_button(ui, icon, selected, true).clicked() {
                self.lib_sel = Some(i);
            }
            if self.lib_edit == Some(i) {
                let r =
                    ui.add(egui::TextEdit::singleline(&mut self.libs[i].path).desired_width(300.0));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if r.lost_focus() {
                    crate::modal::take_keys(ui.ctx());
                    self.lib_edit = None;
                }
            } else {
                let r = ui.selectable_label(selected, library_label(&e.path));
                if r.clicked() {
                    self.lib_sel = Some(i);
                }
                if r.double_clicked() {
                    open_item = Some(i);
                }
            }
        });
        if !self.lib_open[i] {
            return open_item;
        }
        let version = ps::library_version(&self.x, &e.path);
        let linkage = if e.uses_default { default } else { e.linkage };
        let mut rows: Vec<String> = Vec::new();
        if let Some(f) = version.as_ref().and_then(|v| v.feature.as_deref()) {
            rows.push(format!("Feature: {}", ps::feature_label(f)));
        }
        rows.push(if e.uses_default {
            format!("Link Type: Uses default ({})", default.label())
        } else {
            format!("Link Type: {}", linkage.label())
        });
        if e.is_swc() {
            let rsl = linkage == ps::Linkage::Rsl && !e.urls.is_empty();
            let first = e.urls.first();
            rows.push(format!(
                "RSL URL: {}",
                if rsl {
                    first.map_or("", |u| u.0.as_str())
                } else {
                    "(n/a)"
                }
            ));
            if rsl {
                for (u, _) in e.urls.iter().skip(1) {
                    rows.push(format!("      {u}"));
                }
            }
            rows.push(format!(
                "Policy File URL: {}",
                if rsl {
                    first.map_or("", |u| u.1.as_str())
                } else {
                    "(n/a)"
                }
            ));
        }
        for row in rows {
            ui.horizontal(|ui| {
                ui.add_space(40.0);
                let r = ui.selectable_label(false, row);
                if r.clicked() {
                    self.lib_sel = Some(i);
                }
                if r.double_clicked() {
                    open_item = Some(i);
                }
            });
        }
        open_item
    }

    fn open_item(&mut self, i: usize) {
        let Some(e) = self.libs.get(i).cloned() else {
            return;
        };
        self.lib_sel = Some(i);
        self.item = Some(ItemOptions {
            at: i,
            version: ps::library_version(&self.x, &e.path),
            entry: e,
            sel: None,
        });
    }

    /// Library Path Item Options.
    fn item_options(&mut self, ctx: &egui::Context) {
        use crate::icons::{Icon, small_button};
        let default = ps::default_linkage(&self.x);
        let Some(it) = &mut self.item else { return };
        let mut done = None;
        egui::Window::new("Library Path Item Options")
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show_modal(ctx, |ui| {
                let e = &mut it.entry;
                let mut def = e.uses_default;
                if ui
                    .add_enabled(
                        it.version.is_some(),
                        egui::Checkbox::new(&mut def, "Use default shared library linkage"),
                    )
                    .changed()
                {
                    e.uses_default = def;
                    if def {
                        e.linkage = default;
                    }
                }
                let linkage = if e.uses_default { default } else { e.linkage };
                ui.add_enabled_ui(!e.uses_default, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Link Type:");
                        let mut l = linkage;
                        egui::ComboBox::from_id_salt("item-link-type")
                            .width(190.0)
                            .selected_text(l.menu_label())
                            .show_ui(ui, |ui| {
                                let mut kinds = vec![ps::Linkage::Merge, ps::Linkage::External];
                                if e.is_swc() {
                                    kinds.push(ps::Linkage::Rsl);
                                }
                                for k in kinds {
                                    ui.selectable_value(&mut l, k, k.menu_label());
                                }
                            });
                        if l != linkage {
                            e.linkage = l;
                        }
                    });
                });
                let rsl = linkage == ps::Linkage::Rsl;
                ui.add_enabled_ui(rsl, |ui| {
                    ui.label("RSL Deployment Paths:");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                it.version.as_ref().is_some_and(|v| v.urls != e.urls),
                                egui::Button::new("Reset to defaults"),
                            )
                            .clicked()
                            && let Some(v) = &it.version
                        {
                            e.urls = v.urls.clone();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let sel = it.sel.filter(|&k| k < e.urls.len());
                            let n = e.urls.len();
                            if small_button(
                                ui,
                                Icon::ArrowDown,
                                false,
                                sel.is_some_and(|k| k + 1 < n),
                            )
                            .clicked()
                                && let Some(k) = sel
                            {
                                e.urls.swap(k, k + 1);
                                it.sel = Some(k + 1);
                            }
                            if small_button(ui, Icon::ArrowUp, false, sel.is_some_and(|k| k > 0))
                                .clicked()
                                && let Some(k) = sel
                            {
                                e.urls.swap(k, k - 1);
                                it.sel = Some(k - 1);
                            }
                            if small_button(ui, Icon::Minus, false, sel.is_some()).clicked()
                                && let Some(k) = sel
                            {
                                // The next entry is selected, as legacy 5.5.
                                e.urls.remove(k);
                            }
                            if small_button(ui, Icon::Plus, false, true)
                                .on_hover_text("Add entry")
                                .clicked()
                            {
                                e.urls.push((String::new(), String::new()));
                                it.sel = Some(e.urls.len() - 1);
                            }
                        });
                    });
                    egui::Frame::new()
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(300.0, 140.0));
                            egui::Grid::new("item-urls")
                                .num_columns(2)
                                .min_col_width(150.0)
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.strong("Path/URL");
                                    ui.strong("Policy File");
                                    ui.end_row();
                                    for (k, (u, p)) in e.urls.iter_mut().enumerate() {
                                        if ui
                                            .add(egui::TextEdit::singleline(u).desired_width(150.0))
                                            .gained_focus()
                                        {
                                            it.sel = Some(k);
                                        }
                                        if ui
                                            .add(egui::TextEdit::singleline(p).desired_width(150.0))
                                            .gained_focus()
                                        {
                                            it.sel = Some(k);
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                });
                ui.label("RSLs must be deployed with your SWF to a valid URL or relative path.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
        if let Some(ok) = done {
            let it = self.item.take().expect("open");
            if ok && let Some(e) = self.libs.get_mut(it.at) {
                let mut entry = it.entry;
                entry.urls.retain(|(u, _)| !u.trim().is_empty());
                *e = entry;
            }
        }
    }

    fn constants_table(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if crate::icons::small_button(ui, crate::icons::Icon::Plus, false, true)
                .on_hover_text("Add")
                .clicked()
            {
                self.constants.push(("CONFIG::".into(), String::new()));
                self.selected = Some(self.constants.len() - 1);
            }
            let sel = self.selected.filter(|&i| i < self.constants.len());
            if crate::icons::small_button(ui, crate::icons::Icon::Minus, false, sel.is_some())
                .clicked()
                && let Some(i) = sel
            {
                self.constants.remove(i);
                self.selected = None;
            }
        });
        egui::Grid::new("as3-consts")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Value");
                ui.end_row();
                for (i, (n, v)) in self.constants.iter_mut().enumerate() {
                    if ui
                        .add(egui::TextEdit::singleline(n).desired_width(200.0))
                        .gained_focus()
                    {
                        self.selected = Some(i);
                    }
                    if ui
                        .add(egui::TextEdit::singleline(v).desired_width(140.0))
                        .gained_focus()
                    {
                        self.selected = Some(i);
                    }
                    ui.end_row();
                }
            });
        ui.weak("Constant values useful for conditional compilation.");
    }
}

/// A library path entry as the tree names it: a SWC as "name.swc - its folder", a folder as its
/// path.
fn library_label(path: &str) -> String {
    if path.to_ascii_lowercase().ends_with(".swc")
        && let Some((dir, name)) = path.rsplit_once(['/', '\\'])
    {
        return format!("{name} - {dir}");
    }
    path.to_owned()
}

/// The HTML templates: the settings folder's (legacy 5.5's) and SplashCraft's built-in Ruffle ones
/// where the folder has none of that name: file name, title, and whether it can detect the player's
/// version; by title, as legacy 5.5's list.
fn html_templates() -> Vec<(String, String, bool)> {
    let mut out = folder_templates();
    for (name, text) in ide_publish::html::BUILT_IN {
        if !out.iter().any(|x| x.0 == name) {
            let (title, detect) = ide_publish::html::template_info(text);
            out.push((name.to_owned(), title, detect));
        }
    }
    out.sort_by_key(|a| a.1.to_lowercase());
    out
}

impl PublishSettingsDialog {
    /// Info...'s HTML Template Info: Name, Description in a scrolling box, Filename, and OK.
    fn template_info_frame(&mut self, ctx: &egui::Context) {
        let Some((name, desc, file)) = self.template_info.clone() else {
            return;
        };
        let mut ok = false;
        egui::Window::new("HTML Template Info")
            .id(egui::Id::new("ps-template-info"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Grid::new("ps-ti-grid")
                        .num_columns(2)
                        .spacing([10.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Name:");
                            ui.label(&name);
                            ui.end_row();
                            ui.label("Description:");
                            let mut d = desc.as_str();
                            egui::ScrollArea::vertical()
                                .id_salt("ps-ti-desc")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut d)
                                            .desired_width(250.0)
                                            .desired_rows(6),
                                    );
                                });
                            ui.end_row();
                            ui.label("Filename:");
                            ui.label(&file);
                            ui.end_row();
                        });
                    ok = ui.button("     OK     ").only_clicked();
                });
            });
        if ok {
            self.template_info = None;
        }
    }
}

/// The text of HTML template `file`: the settings folder's, else ours of that name.
fn template_text(file: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(b) = crate::spelling::config_dir()
        .map(|d| d.join("HTML").join(file))
        .and_then(|p| std::fs::read(p).ok())
    {
        return Some(String::from_utf8_lossy(&b).into_owned());
    }
    ide_publish::html::built_in(file).map(str::to_owned)
}

/// The default `VersionInfo` (a new document's).
const DEFAULT_VERSION_INFO: &str = "10,2,153,0;10,1,52,0;9,0,124,0;8,0,24,0;7,0,14,0;6,0,79,0;\
                                    5,0,58,0;4,0,32,0;3,0,8,0;2,0,1,12;1,0,0,1;";

/// `VersionInfo` with the shown version edited to `entry` (`10,3,7,0`): put in front of the default
/// list, as legacy 5.5 saves it; an earlier edit replaced.
fn edit_version_info(v: &str, entry: &str) -> String {
    let rest = if v.is_empty() || v.starts_with(DEFAULT_VERSION_INFO) {
        // Unedited (or the defaults): the edit goes in front.
        if v.is_empty() {
            DEFAULT_VERSION_INFO
        } else {
            v
        }
    } else {
        // Edited: its first entry is the earlier edit.
        v.split_once(';').map_or("", |(_, r)| r)
    };
    let rest = if rest.is_empty() {
        DEFAULT_VERSION_INFO
    } else {
        rest
    };
    format!("{entry};{rest}")
}

/// The settings folder's HTML templates (file name, title, detection).
fn folder_templates() -> Vec<(String, String, bool)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(dir) = crate::spelling::config_dir().map(|d| d.join("HTML")) else {
            return Vec::new();
        };
        let out: Vec<(String, String, bool)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.to_ascii_lowercase().ends_with(".html") {
                    return None;
                }
                let text = std::fs::read(e.path()).ok()?;
                let (title, detect) =
                    ide_publish::html::template_info(&String::from_utf8_lossy(&text));
                Some((
                    name,
                    if title.is_empty() {
                        name_stem(&e.path())
                    } else {
                        title
                    },
                    detect,
                ))
            })
            .collect();
        out
    }
    #[cfg(target_arch = "wasm32")]
    Vec::new()
}

#[cfg(not(target_arch = "wasm32"))]
fn name_stem(p: &std::path::Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edited version goes in front of the default list; a second edit replaces it.
    #[test]
    fn version_info_edits() {
        let a = edit_version_info(DEFAULT_VERSION_INFO, "10,3,7,0");
        assert!(a.starts_with("10,3,7,0;10,2,153,0;10,1,52,0;"));
        assert_eq!(a, edit_version_info("", "10,3,7,0"));
        let b = edit_version_info(&a, "10,4,0,0");
        assert_eq!(b, format!("10,4,0,0;{DEFAULT_VERSION_INFO}"));
    }

    fn frame(ctx: &egui::Context, d: &mut PublishSettingsDialog) -> Option<Outcome> {
        frame_in(ctx, d, egui::vec2(1280.0, 800.0))
    }

    fn frame_in(
        ctx: &egui::Context,
        d: &mut PublishSettingsDialog,
        size: egui::Vec2,
    ) -> Option<Outcome> {
        let mut out = None;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut o = ctx.run_ui(input, |ui| out = d.show(ui.ctx()));
        o.textures_delta.clear();
        out
    }

    /// The whole dialog, its buttons too, on small screens: 1280x720 less the desktop's bars,
    /// and the smallest window.
    #[test]
    fn fits_small_windows() {
        for size in [egui::vec2(1280.0, 653.0), egui::vec2(800.0, 500.0)] {
            let ctx = egui::Context::default();
            let doc = ide_model::Document::new_blank("Untitled-1.fla");
            let mut d = PublishSettingsDialog::new(&doc, "Untitled-1");
            d.advanced = true;
            d.scale_open = true;
            d.colors_open = true;
            for pane in 0..FORMATS.len() {
                d.pane = pane;
                for _ in 0..3 {
                    frame_in(&ctx, &mut d, size);
                }
                let dialog = ctx.layer_id_at(egui::pos2(200.0, 100.0)).unwrap();
                let r = ctx.memory(|m| m.area_rect(dialog.id)).unwrap();
                assert!(
                    r.height() > 300.0 && r.bottom() <= size.y,
                    "{pane} {r} {size}"
                );
            }
        }
    }

    /// Every format's pane, both ActionScript dialogs and the profile prompt draw; values
    /// shown come from the document's settings.
    #[test]
    fn every_pane_draws() {
        let ctx = egui::Context::default();
        let doc = ide_model::Document::new_blank("Untitled-1.fla");
        let mut d = PublishSettingsDialog::new(&doc, "Untitled-1");
        assert_eq!(d.names[0], "Untitled-1.swf");
        assert_eq!(d.names[2], "Untitled-1.html");
        d.advanced = true;
        d.scale_open = true;
        d.colors_open = true;
        for pane in 0..FORMATS.len() {
            d.pane = pane;
            assert!(frame(&ctx, &mut d).is_none());
        }
        d.script = Some(ScriptDialog::new(&d.x));
        for tab in 0..3 {
            d.script.as_mut().unwrap().tab = tab;
            frame(&ctx, &mut d);
        }
        d.script = None;
        ps::set_player(&mut d.x, 3);
        assert_eq!(ps::script(&d.x), 2);
        d.script = Some(ScriptDialog::new(&d.x));
        frame(&ctx, &mut d);
        d.script = None;
        d.prompt = Some((ProfileOp::Duplicate, "Default copy".into()));
        frame(&ctx, &mut d);
    }

    /// The folder button's destination (a name in the document's folder, else a path), a custom
    /// palette file, and the colour menus' values as legacy 5.5 saves them (the label, the first
    /// one empty).
    #[test]
    fn destination_palette_and_colour_menus() {
        let ctx = egui::Context::default();
        let doc = ide_model::Document::new_blank("a.fla");
        let mut d = PublishSettingsDialog::new(&doc, "a");
        let gif = FORMATS.iter().position(|f| f.key == "gif").unwrap();
        let dir = std::path::Path::new("/work");
        d.picked_in(PathPick::Destination(gif), &dir.join("out.gif"), Some(dir));
        assert_eq!(d.output_name(gif), "out.gif");
        d.picked(
            PathPick::Destination(gif),
            std::path::Path::new("/else/b.gif"),
        );
        assert_eq!(d.output_name(gif), "/else/b.gif");
        d.picked(PathPick::Palette(true), std::path::Path::new("/p/web.act"));
        assert_eq!(ps::get_or(&d.x, PNG, "PaletteName", ""), "/p/web.act");
        // The menus draw at their defaults (stored empty) and at others.
        d.colors_open = true;
        d.pane = gif;
        frame(&ctx, &mut d);
        assert_eq!(ps::get_or(&d.x, GIF, "TransparentOption", ""), "");
        ps::set(&mut d.x, GIF, "TransparentOption", "Alpha");
        ps::set(&mut d.x, PNG, "BitDepth", "8-bit");
        ps::set(&mut d.x, PNG, "FilterOption", "Paeth");
        frame(&ctx, &mut d);
        d.pane = FORMATS.iter().position(|f| f.key == "png").unwrap();
        frame(&ctx, &mut d);
        assert_eq!(ps::get_or(&d.x, PNG, "FilterOption", ""), "Paeth");
    }

    /// The AS2 dialog's class path list and the AS3 dialog's constants are written on OK.
    #[test]
    fn script_settings_are_kept() {
        let doc = ide_model::Document::new_blank("a.fla");
        let mut d = PublishSettingsDialog::new(&doc, "a");
        ps::set_player(&mut d.x, 3);
        let mut s = ScriptDialog::new(&d.x);
        s.paths = vec!["classes".into(), " ".into(), "../shared".into()];
        s.store();
        assert_eq!(
            ps::get(&s.x, SWF, "PackagePaths").as_deref(),
            Some("classes;../shared")
        );
        let mut d3 = ScriptDialog::new(&ps::new_document("a"));
        d3.constants.push(("CONFIG::DEBUG".into(), "false".into()));
        d3.store();
        assert_eq!(
            ps::get(&d3.x, SWF, "AS3ConfigConst").as_deref(),
            Some("CONFIG::FLASH_AUTHORING=\"true\";CONFIG::DEBUG=\"false\";")
        );
    }

    /// Library path edits as legacy 5.5 makes them: Browse to SWC file replaces the
    /// selected entry's path (linkage kept, URLs dropped), the item options set RSL with one
    /// deployment path, + adds a folder; an untouched dialog leaves the file as it was.
    #[test]
    fn library_path_edits() {
        let x = ps::new_document("a");
        let mut d = ScriptDialog::new(&x);
        d.store();
        assert_eq!(d.x.to_bytes(), x.to_bytes());
        d.libs[1].uses_default = false;
        d.libs[1].linkage = ps::Linkage::External;
        d.picked(PathPick::Swc(Some(1)), "/libs/ik.swc");
        assert_eq!(d.libs[1].linkage, ps::Linkage::External);
        assert!(d.libs[1].urls.is_empty());
        d.open_item(1);
        let it = d.item.as_mut().unwrap();
        assert!(it.version.is_none());
        it.entry.linkage = ps::Linkage::Rsl;
        it.entry.urls = vec![
            ("ik.swf".into(), "crossdomain.xml".into()),
            (" ".into(), String::new()),
        ];
        let it = d.item.take().unwrap();
        d.libs[it.at] = ps::LibraryEntry {
            urls: vec![it.entry.urls[0].clone()],
            ..it.entry
        };
        d.picked(PathPick::LibFolder(None), "mylibs");
        d.picked(PathPick::SourceFolder(Some(0)), "/src");
        d.store();
        let libs = ps::library_entries(&d.x);
        assert_eq!(libs.len(), 3);
        assert_eq!(libs[1].linkage, ps::Linkage::Rsl);
        assert_eq!(
            libs[1].urls,
            [("ik.swf".to_owned(), "crossdomain.xml".to_owned())]
        );
        assert_eq!(libs[2], ps::LibraryEntry::new("mylibs"));
        assert_eq!(
            ps::get(&d.x, SWF, "AS3PackagePaths").as_deref(),
            Some("/src")
        );
        assert_eq!(library_label("/a/b/ik.swc"), "ik.swc - /a/b");
    }
}
