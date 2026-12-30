//! Window ▸ Files: the file system, a folder at a time. A path field (Enter goes there),
//! Back, Up and Home; a name filter (`*` and `?` wildcards, else any part of the name) and
//! a type menu (FLA documents, SWF movies, images, sounds, video, scripts, text); folders
//! first, then files, by name. Double-clicking a folder opens it; a file goes to the app as
//! an [`Act::Open`], which opens it by its [`FileKind`] (documents in SplashCraft, scripts in
//! the script editor, images, sounds and video in the programs the preferences name). New
//! Folder, New File, Rename and Delete are in the buttons and the context menu.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::{Path, PathBuf};
use std::time::Duration;
use web_time::Instant;

use serde::{Deserialize, Serialize};

use crate::icons::{self, Icon};

/// What a file is, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Document,
    Movie,
    Image,
    Sound,
    Video,
    Script,
    Text,
    Other,
}

const DOCUMENT: &[&str] = &["fla", "xfl"];
const MOVIE: &[&str] = &["swf"];
const IMAGE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "svg", "webp", "psd", "ai", "eps", "pdf",
];
const SOUND: &[&str] = &[
    "wav", "mp3", "aif", "aiff", "au", "snd", "ogg", "flac", "m4a",
];
const VIDEO: &[&str] = &[
    "flv", "f4v", "mp4", "m4v", "mov", "avi", "mkv", "webm", "3gp",
];
const SCRIPT: &[&str] = &["as", "asc", "jsfl", "js", "avm1", "avm2"];
const TEXT: &[&str] = &[
    "txt", "md", "markdown", "xml", "json", "html", "htm", "css", "csv", "log", "mxml",
];

impl FileKind {
    pub fn of(path: &Path) -> FileKind {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let e = ext.as_str();
        for (list, kind) in [
            (DOCUMENT, FileKind::Document),
            (MOVIE, FileKind::Movie),
            (IMAGE, FileKind::Image),
            (SOUND, FileKind::Sound),
            (VIDEO, FileKind::Video),
            (SCRIPT, FileKind::Script),
            (TEXT, FileKind::Text),
        ] {
            if list.contains(&e) {
                return kind;
            }
        }
        FileKind::Other
    }

    fn icon(self) -> Icon {
        match self {
            FileKind::Document => Icon::ProjFla,
            FileKind::Movie => Icon::LibMovieClip,
            FileKind::Image => Icon::LibBitmap,
            FileKind::Sound => Icon::LibSound,
            FileKind::Video => Icon::LibVideo,
            _ => Icon::Document,
        }
    }
}

/// The type menu: label and the kinds it shows (empty: all files).
const TYPES: &[(&str, &[FileKind])] = &[
    ("All Files", &[]),
    ("FLA Documents", &[FileKind::Document]),
    ("SWF Movies", &[FileKind::Movie]),
    ("Images", &[FileKind::Image]),
    ("Sounds", &[FileKind::Sound]),
    ("Video", &[FileKind::Video]),
    ("Scripts", &[FileKind::Script]),
    ("Text and Markdown", &[FileKind::Text]),
    (
        "All Media",
        &[FileKind::Image, FileKind::Sound, FileKind::Video],
    ),
];

/// What the panel asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Open a file (double-click, Open).
    Open(PathBuf),
    /// Open a file in the system's program for it.
    OpenWithSystem(PathBuf),
    /// Show a folder in the system's file manager.
    Reveal(PathBuf),
    /// File ▸ Import this file: onto the stage (`true`) or into the library.
    Import(PathBuf, bool),
    /// File ▸ Import ▸ Open External Library: this FLA's library.
    OpenExternalLibrary(PathBuf),
    /// Window ▸ SWF Contents with this movie.
    SwfContents(PathBuf),
}

/// The drag-and-drop payload of a file dragged out of the panel (to the stage).
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedFile(pub PathBuf);

/// How a file can be imported into the open document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Importable {
    /// A picture: to the stage or the library.
    Image,
    /// A sound: into the library.
    Sound,
    /// FLV video: through the Video Import choices.
    Video,
    /// An FLA: its library opened as an external library.
    Library,
    /// A WebAssembly module: a class in a SWC.
    Module,
}

impl Importable {
    pub fn of(path: &Path) -> Option<Importable> {
        use crate::file_dialog::{IMPORT_IMAGES, IMPORT_SOUNDS, IMPORT_VIDEO};
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        let e = ext.as_str();
        if IMPORT_IMAGES.contains(&e) {
            Some(Importable::Image)
        } else if IMPORT_SOUNDS.contains(&e) {
            Some(Importable::Sound)
        } else if IMPORT_VIDEO.contains(&e) {
            Some(Importable::Video)
        } else if e == "fla" {
            Some(Importable::Library)
        } else if e == "wasm" {
            Some(Importable::Module)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
struct Entry {
    name: String,
    path: PathBuf,
    dir: bool,
    size: u64,
    modified: Option<std::time::SystemTime>,
}

#[derive(Debug, Clone, PartialEq)]
enum Dialog {
    NewFolder {
        name: String,
        error: Option<String>,
    },
    NewFile {
        name: String,
        error: Option<String>,
    },
    Rename {
        from: PathBuf,
        name: String,
        error: Option<String>,
    },
    Delete(PathBuf),
    /// Something failed.
    Message(String),
}

/// What is kept between runs (the settings folder's `files-panel.json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    dir: Option<PathBuf>,
    filter: String,
    kind: usize,
    hidden: bool,
}

#[derive(Debug)]
pub struct FilesPanel {
    dir: PathBuf,
    path_text: String,
    path_error: Option<String>,
    filter: String,
    kind: usize,
    hidden: bool,
    back: Vec<PathBuf>,
    listing: Result<Vec<Entry>, String>,
    read_at: Option<Instant>,
    selected: Option<PathBuf>,
    dialog: Option<Dialog>,
    acts: Vec<Act>,
    saved: Saved,
    /// Not saved (tests).
    pub no_save: bool,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn saved_file() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("files-panel.json"))
}

/// Whether `name` matches `filter`: wildcards (`*`, `?`) for the whole name, else a part of
/// it; case ignored.
pub fn matches(name: &str, filter: &str) -> bool {
    let f = filter.trim().to_lowercase();
    if f.is_empty() {
        return true;
    }
    let n = name.to_lowercase();
    if !f.contains(['*', '?']) {
        return n.contains(&f);
    }
    // Several patterns, separated by spaces, commas or semicolons (`*.png;*.jpg`).
    f.split([' ', ',', ';'])
        .filter(|p| !p.is_empty())
        .any(|p| glob(p.as_bytes(), n.as_bytes()))
}

fn glob(p: &[u8], n: &[u8]) -> bool {
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some((pi, ni));
            pi += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == b'*')
}

fn read_dir(dir: &Path) -> Result<Vec<Entry>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut v: Vec<Entry> = rd
        .flatten()
        .map(|e| {
            let path = e.path();
            // Follow links: a link to a folder is opened as one.
            let meta = std::fs::metadata(&path).ok();
            Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                size: meta.as_ref().map_or(0, |m| m.len()),
                modified: meta.and_then(|m| m.modified().ok()),
                path,
            }
        })
        .collect();
    v.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(v)
}

fn size_text(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{:.0} KB", n as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", n as f64 / 1_073_741_824.0),
    }
}

/// A file or folder name the system will take (no separators, not `.` or `..`).
fn check_name(name: &str) -> Result<&str, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("Type a name.".into());
    }
    if n == "." || n == ".." || n.contains(['/', '\\']) || n.contains('\0') {
        return Err("A name can't contain / or \\.".into());
    }
    Ok(n)
}

impl FilesPanel {
    pub fn new(load: bool) -> Self {
        let saved: Saved = if load {
            saved_file()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default()
        } else {
            Saved::default()
        };
        let dir = saved
            .dir
            .clone()
            .filter(|d| d.is_dir())
            .unwrap_or_else(home);
        Self {
            path_text: dir.display().to_string(),
            dir,
            path_error: None,
            filter: saved.filter.clone(),
            kind: saved.kind.min(TYPES.len() - 1),
            hidden: saved.hidden,
            back: Vec::new(),
            listing: Ok(Vec::new()),
            read_at: None,
            selected: None,
            dialog: None,
            acts: Vec::new(),
            saved,
            no_save: !load,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Shows folder `dir` (remembering the one before for Back).
    pub fn go(&mut self, dir: PathBuf) {
        if dir != self.dir {
            self.back.push(std::mem::replace(&mut self.dir, dir));
        }
        self.path_text = self.dir.display().to_string();
        self.path_error = None;
        self.selected = None;
        self.read_at = None;
    }

    fn refresh(&mut self) {
        self.read_at = None;
    }

    fn save_state(&mut self) {
        let now = Saved {
            dir: Some(self.dir.clone()),
            filter: self.filter.clone(),
            kind: self.kind,
            hidden: self.hidden,
        };
        if now == self.saved || self.no_save {
            return;
        }
        self.saved = now;
        if let Some(p) = saved_file()
            && let Ok(t) = serde_json::to_string_pretty(&self.saved)
        {
            let _ = crate::write_file(p, t);
        }
    }

    /// The entries the filters show.
    fn shown(&self) -> Vec<&Entry> {
        let kinds = TYPES[self.kind].1;
        match &self.listing {
            Ok(v) => v
                .iter()
                .filter(|e| self.hidden || !e.name.starts_with('.'))
                .filter(|e| {
                    // Folders are always listed, so one can go into them.
                    e.dir
                        || ((kinds.is_empty() || kinds.contains(&FileKind::of(&e.path)))
                            && matches(&e.name, &self.filter))
                })
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Draws the panel (`has_doc`: a document is open to import into); what it asks for
    /// this frame.
    pub fn show(&mut self, ui: &mut egui::Ui, has_doc: bool) -> Vec<Act> {
        // Re-read the folder now and then, for changes made elsewhere.
        if self
            .read_at
            .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.listing = read_dir(&self.dir);
            self.read_at = Some(Instant::now());
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));

        // Path row.
        ui.horizontal(|ui| {
            let back = !self.back.is_empty();
            if ui
                .add_enabled(back, egui::Button::new("◀").small())
                .on_hover_text("Back")
                .clicked()
                && let Some(d) = self.back.pop()
            {
                self.dir = d;
                self.path_text = self.dir.display().to_string();
                self.selected = None;
                self.refresh();
            }
            let up = self.dir.parent().map(Path::to_path_buf);
            if ui
                .add_enabled(up.is_some(), egui::Button::new("▲").small())
                .on_hover_text("Up to the enclosing folder")
                .clicked()
                && let Some(u) = up
            {
                self.go(u);
            }
            if ui
                .small_button("Home")
                .on_hover_text("Home folder")
                .clicked()
            {
                self.go(home());
            }
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.path_text)
                    .desired_width(f32::INFINITY)
                    .hint_text("Folder path"),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let t = self.path_text.trim();
                let t = match t.strip_prefix('~') {
                    Some(rest) => format!("{}{rest}", home().display()),
                    None => t.to_owned(),
                };
                let p = PathBuf::from(t);
                if p.is_dir() {
                    self.go(p);
                } else if p.is_file() {
                    if let Some(d) = p.parent() {
                        self.go(d.to_path_buf());
                    }
                    self.selected = Some(p);
                } else {
                    self.path_error = Some("No such folder.".into());
                }
            }
        });
        if let Some(e) = &self.path_error {
            ui.colored_label(crate::theme::Palette::current().error, e);
        }
        // Filter row.
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("files type")
                .selected_text(TYPES[self.kind].0)
                .width(130.0)
                .show_ui(ui, |ui| {
                    for (i, (label, _)) in TYPES.iter().enumerate() {
                        ui.selectable_value(&mut self.kind, i, *label);
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter names (*.png)")
                    .desired_width(f32::INFINITY),
            );
        });
        // Buttons.
        ui.horizontal(|ui| {
            if icons::small_button(ui, Icon::NewFolder, false, true)
                .on_hover_text("New Folder")
                .clicked()
            {
                self.dialog = Some(Dialog::NewFolder {
                    name: "untitled folder".into(),
                    error: None,
                });
            }
            if icons::small_button(ui, Icon::ProjNewFile, false, true)
                .on_hover_text("New File")
                .clicked()
            {
                self.dialog = Some(Dialog::NewFile {
                    name: "untitled.as".into(),
                    error: None,
                });
            }
            let sel = self.selected.clone();
            if icons::small_button(ui, Icon::Trash, false, sel.is_some())
                .on_hover_text("Delete")
                .clicked()
                && let Some(p) = sel
            {
                self.dialog = Some(Dialog::Delete(p));
            }
            ui.checkbox(&mut self.hidden, "Hidden")
                .on_hover_text("Show hidden files (names starting with a dot)");
            if ui.small_button("⟳").on_hover_text("Refresh").clicked() {
                self.refresh();
            }
        });
        ui.separator();

        let mut go_to = None;
        let mut menu_dialog = None;
        let shown: Vec<Entry> = self.shown().into_iter().cloned().collect();
        if let Err(e) = &self.listing {
            ui.colored_label(crate::theme::Palette::current().error, e);
        }
        let row_h = 18.0;
        egui::ScrollArea::vertical()
            .id_salt("files list")
            .auto_shrink([false, false])
            .show_rows(ui, row_h, shown.len(), |ui, range| {
                for e in &shown[range] {
                    let selected = self.selected.as_ref() == Some(&e.path);
                    // Files that can go on the stage can be dragged there.
                    let draggable = !e.dir && Importable::of(&e.path).is_some();
                    let sense = if draggable {
                        egui::Sense::click_and_drag()
                    } else {
                        egui::Sense::click()
                    };
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), sense);
                    if draggable {
                        resp.dnd_set_drag_payload(DraggedFile(e.path.clone()));
                    }
                    let p = ui.painter();
                    if selected {
                        p.rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
                    }
                    let icon = if e.dir {
                        Icon::LibFolder
                    } else {
                        FileKind::of(&e.path).icon()
                    };
                    let ir = egui::Rect::from_min_size(
                        rect.min + egui::vec2(2.0, 1.0),
                        egui::vec2(16.0, 16.0),
                    );
                    icons::paint(p, ir, icon, true);
                    let color = if selected {
                        ui.visuals().selection.stroke.color
                    } else {
                        ui.visuals().text_color()
                    };
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let size = if e.dir {
                        String::new()
                    } else {
                        size_text(e.size)
                    };
                    let size_w = 64.0;
                    let name_clip = egui::Rect::from_min_max(
                        rect.min + egui::vec2(22.0, 0.0),
                        egui::pos2(rect.right() - size_w, rect.bottom()),
                    );
                    p.with_clip_rect(name_clip).text(
                        egui::pos2(name_clip.left(), rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        &e.name,
                        font.clone(),
                        color,
                    );
                    p.text(
                        egui::pos2(rect.right() - 4.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        size,
                        font,
                        ui.visuals().weak_text_color(),
                    );
                    if resp.clicked() || resp.secondary_clicked() {
                        self.selected = Some(e.path.clone());
                    }
                    if resp.double_clicked() {
                        if e.dir {
                            go_to = Some(e.path.clone());
                        } else {
                            self.acts.push(Act::Open(e.path.clone()));
                        }
                    }
                    let resp = resp.on_hover_text(format!(
                        "{}{}",
                        e.path.display(),
                        e.modified
                            .map(|m| {
                                let t: chrono::DateTime<chrono::Local> = m.into();
                                format!("\nModified {}", t.format("%Y-%m-%d %H:%M"))
                            })
                            .unwrap_or_default()
                    ));
                    resp.context_menu(|ui| {
                        if ui.button("Open").clicked() {
                            if e.dir {
                                go_to = Some(e.path.clone());
                            } else {
                                self.acts.push(Act::Open(e.path.clone()));
                            }
                            ui.close();
                        }
                        if !e.dir && ui.button("Open with System Application").clicked() {
                            self.acts.push(Act::OpenWithSystem(e.path.clone()));
                            ui.close();
                        }
                        if !e.dir
                            && FileKind::of(&e.path) == FileKind::Movie
                            && ui.button("Show SWF Contents").clicked()
                        {
                            self.acts.push(Act::SwfContents(e.path.clone()));
                            ui.close();
                        }
                        if !e.dir
                            && let Some(kind) = Importable::of(&e.path)
                        {
                            ui.separator();
                            import_items(ui, kind, &e.path, has_doc, &mut self.acts);
                            ui.separator();
                        }
                        if ui.button("Show in File Manager").clicked() {
                            let d = if e.dir {
                                e.path.clone()
                            } else {
                                self.dir.clone()
                            };
                            self.acts.push(Act::Reveal(d));
                            ui.close();
                        }
                        if ui.button("Copy Path").clicked() {
                            ui.ctx().copy_text(e.path.display().to_string());
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Rename…").clicked() {
                            menu_dialog = Some(Dialog::Rename {
                                from: e.path.clone(),
                                name: e.name.clone(),
                                error: None,
                            });
                            ui.close();
                        }
                        if ui.button("Delete…").clicked() {
                            menu_dialog = Some(Dialog::Delete(e.path.clone()));
                            ui.close();
                        }
                    });
                }
                // The empty space below: the folder's own menu.
                let rest = ui.available_rect_before_wrap();
                if rest.height() > 4.0 {
                    let r = ui.allocate_rect(rest, egui::Sense::click());
                    if r.clicked() {
                        self.selected = None;
                    }
                    r.context_menu(|ui| self.folder_menu(ui, &mut menu_dialog));
                }
            });
        // The file being dragged, beside the pointer.
        if let Some(f) = egui::DragAndDrop::payload::<DraggedFile>(ui.ctx())
            && let Some(p) = ui.ctx().pointer_latest_pos()
        {
            let name =
                f.0.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::new("files drag"),
            ));
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley = painter.layout_no_wrap(name, font, ui.visuals().text_color());
            let r =
                egui::Rect::from_min_size(p + egui::vec2(14.0, 10.0), galley.size()).expand(4.0);
            painter.rect_filled(r, 3.0, ui.visuals().window_fill);
            painter.rect_stroke(r, 3.0, ui.visuals().window_stroke, egui::StrokeKind::Inside);
            painter.galley(
                r.min + egui::vec2(4.0, 4.0),
                galley,
                ui.visuals().text_color(),
            );
        }
        if shown.is_empty() && self.listing.is_ok() {
            ui.weak("Nothing here matches.");
        }
        if let Some(d) = go_to {
            self.go(d);
        }
        if menu_dialog.is_some() {
            self.dialog = menu_dialog;
        }
        // Delete key on the selection.
        if !ui.ctx().egui_wants_keyboard_input()
            && ui.ui_contains_pointer()
            && ui.input(|i| i.key_pressed(egui::Key::Delete))
            && let Some(p) = &self.selected
        {
            self.dialog = Some(Dialog::Delete(p.clone()));
        }
        self.save_state();
        std::mem::take(&mut self.acts)
    }

    fn folder_menu(&mut self, ui: &mut egui::Ui, dialog: &mut Option<Dialog>) {
        if ui.button("New Folder…").clicked() {
            *dialog = Some(Dialog::NewFolder {
                name: "untitled folder".into(),
                error: None,
            });
            ui.close();
        }
        if ui.button("New File…").clicked() {
            *dialog = Some(Dialog::NewFile {
                name: "untitled.as".into(),
                error: None,
            });
            ui.close();
        }
        if ui.button("Show in File Manager").clicked() {
            self.acts.push(Act::Reveal(self.dir.clone()));
            ui.close();
        }
        if ui.button("Refresh").clicked() {
            self.refresh();
            ui.close();
        }
    }

    /// The panel's dialogs (drawn every frame, so they stay up when the tab is hidden).
    pub fn dialogs(&mut self, ctx: &egui::Context) -> Vec<Act> {
        let Some(mut d) = self.dialog.take() else {
            return std::mem::take(&mut self.acts);
        };
        let title = match &d {
            Dialog::NewFolder { .. } => "New Folder",
            Dialog::NewFile { .. } => "New File",
            Dialog::Rename { .. } => "Rename",
            Dialog::Delete(_) => "Delete",
            Dialog::Message(_) => "Files",
        };
        let mut open = true;
        let mut done = false;
        let id = egui::Id::new("files-panel-dialog");
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
        egui::Window::new(title)
            .id(id)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show_modal(ctx, |ui| done = self.dialog_body(ui, &mut d));
        if open && !done {
            self.dialog = Some(d);
        }
        std::mem::take(&mut self.acts)
    }

    /// `true` when the dialog is finished.
    fn dialog_body(&mut self, ui: &mut egui::Ui, d: &mut Dialog) -> bool {
        let dir = self.dir.clone();
        match d {
            Dialog::Delete(p) => {
                let name = p
                    .file_name()
                    .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into());
                if p.is_dir() {
                    ui.label(format!(
                        "Delete the folder \"{name}\" and everything in it?"
                    ));
                } else {
                    ui.label(format!("Delete \"{name}\"?"));
                }
                ui.weak("This can't be undone.");
                let (ok, cancel) = buttons(ui, "Delete", true);
                if ok {
                    let r = if p.is_dir() {
                        std::fs::remove_dir_all(&*p)
                    } else {
                        std::fs::remove_file(&*p)
                    };
                    if let Err(e) = r {
                        *d = Dialog::Message(format!("Could not delete {name}: {e}"));
                        self.refresh();
                        return false;
                    }
                    self.selected = None;
                    self.refresh();
                }
                ok || cancel
            }
            Dialog::Message(text) => {
                ui.label(text.as_str());
                buttons(ui, "OK", false).0
            }
            Dialog::NewFolder { name, error }
            | Dialog::NewFile { name, error }
            | Dialog::Rename { name, error, .. } => {
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(280.0));
                if !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if let Some(e) = error {
                    ui.colored_label(crate::theme::Palette::current().error, e.as_str());
                }
                let (ok, cancel) = buttons(ui, "OK", true);
                if cancel {
                    return true;
                }
                if !ok {
                    return false;
                }
                let n = match check_name(name) {
                    Ok(n) => n.to_owned(),
                    Err(e) => {
                        *error = Some(e);
                        return false;
                    }
                };
                let target = match &*d {
                    Dialog::Rename { from, .. } => from.parent().unwrap_or(&dir).join(&n),
                    _ => dir.join(&n),
                };
                if target.exists() {
                    let msg = format!("\"{n}\" already exists.");
                    match d {
                        Dialog::NewFolder { error, .. }
                        | Dialog::NewFile { error, .. }
                        | Dialog::Rename { error, .. } => *error = Some(msg),
                        Dialog::Delete(_) | Dialog::Message(_) => {}
                    }
                    return false;
                }
                let r = match &*d {
                    Dialog::NewFolder { .. } => std::fs::create_dir(&target),
                    Dialog::NewFile { .. } => std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target)
                        .map(drop),
                    Dialog::Rename { from, .. } => std::fs::rename(from, &target),
                    Dialog::Delete(_) | Dialog::Message(_) => Ok(()),
                };
                if let Err(e) = r {
                    let msg = e.to_string();
                    match d {
                        Dialog::NewFolder { error, .. }
                        | Dialog::NewFile { error, .. }
                        | Dialog::Rename { error, .. } => *error = Some(msg),
                        Dialog::Delete(_) | Dialog::Message(_) => {}
                    }
                    return false;
                }
                if matches!(d, Dialog::NewFile { .. })
                    && matches!(FileKind::of(&target), FileKind::Script | FileKind::Text)
                {
                    self.acts.push(Act::Open(target.clone()));
                }
                self.selected = Some(target);
                self.refresh();
                true
            }
        }
    }
}

/// A file's Import items (enabled with a document open, except Open External Library).
fn import_items(
    ui: &mut egui::Ui,
    kind: Importable,
    path: &Path,
    has_doc: bool,
    acts: &mut Vec<Act>,
) {
    let tip = "Open or create a document to import into";
    let mut item = |ui: &mut egui::Ui, label: &str, enabled: bool, act: Act| {
        let r = ui.add_enabled(enabled, egui::Button::new(label));
        let r = if enabled {
            r
        } else {
            r.on_disabled_hover_text(tip)
        };
        if r.clicked() {
            acts.push(act);
            ui.close();
        }
    };
    let p = path.to_path_buf();
    match kind {
        Importable::Image => {
            item(ui, "Import to Stage", has_doc, Act::Import(p.clone(), true));
            item(ui, "Import to Library", has_doc, Act::Import(p, false));
        }
        Importable::Sound => item(ui, "Import to Library", has_doc, Act::Import(p, false)),
        Importable::Video => item(ui, "Import Video…", has_doc, Act::Import(p, true)),
        Importable::Module => item(ui, "Import WebAssembly…", has_doc, Act::Import(p, false)),
        Importable::Library => item(
            ui,
            "Open as External Library",
            true,
            Act::OpenExternalLibrary(p),
        ),
    }
}

/// OK (named `ok`) and, with `cancel`, Cancel, at the right; which were pressed.
fn buttons(ui: &mut egui::Ui, ok: &str, cancel: bool) -> (bool, bool) {
    let (mut o, mut c) = (false, false);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if cancel && ui.button("Cancel").cancel_clicked() {
                c = true;
            }
            let r = ui.button(ok);
            if r.ok_clicked() || (!cancel && r.cancel_clicked()) {
                o = true;
            }
        });
    });
    (o, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_filters() {
        assert!(matches("Movie.FLA", "movie"));
        assert!(matches("a.png", "*.PNG"));
        assert!(matches("a.jpg", "*.png;*.jpg"));
        assert!(!matches("a.png.bak", "*.png"));
        assert!(matches("ab1.as", "ab?.as"));
        assert!(matches("x", ""));
        assert!(!matches("abc", "*d*"));
    }

    #[test]
    fn importable() {
        assert_eq!(Importable::of(Path::new("a.PNG")), Some(Importable::Image));
        assert_eq!(Importable::of(Path::new("a.svgz")), Some(Importable::Image));
        assert_eq!(Importable::of(Path::new("a.aiff")), Some(Importable::Sound));
        assert_eq!(Importable::of(Path::new("a.flv")), Some(Importable::Video));
        assert_eq!(Importable::of(Path::new("a.MP4")), Some(Importable::Video));
        assert_eq!(Importable::of(Path::new("a.f4v")), Some(Importable::Video));
        assert_eq!(
            Importable::of(Path::new("a.fla")),
            Some(Importable::Library)
        );
        assert_eq!(Importable::of(Path::new("a.gif")), Some(Importable::Image));
        assert_eq!(Importable::of(Path::new("a.tif")), Some(Importable::Image));
        assert_eq!(
            Importable::of(Path::new("a.wasm")),
            Some(Importable::Module)
        );
        assert_eq!(Importable::of(Path::new("a.psd")), None);
        assert_eq!(Importable::of(Path::new("a.as")), None);
    }

    #[test]
    fn kinds() {
        assert_eq!(FileKind::of(Path::new("a/B.FLA")), FileKind::Document);
        assert_eq!(FileKind::of(Path::new("s.mp3")), FileKind::Sound);
        assert_eq!(FileKind::of(Path::new("c.as")), FileKind::Script);
        assert_eq!(FileKind::of(Path::new("r.md")), FileKind::Text);
        assert_eq!(FileKind::of(Path::new("noext")), FileKind::Other);
    }

    #[test]
    fn lists_filters_and_makes_files() {
        let dir = std::env::temp_dir().join(format!("sc-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for f in ["b.png", "a.fla", ".hidden", "c.mp3"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let mut p = FilesPanel::new(false);
        p.go(dir.clone());
        p.listing = read_dir(&dir);
        let names = |p: &FilesPanel| p.shown().iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&p), ["sub", "a.fla", "b.png", "c.mp3"]);
        p.kind = 3; // Images
        assert_eq!(names(&p), ["sub", "b.png"]);
        p.kind = 0;
        p.filter = "*.mp3".into();
        assert_eq!(names(&p), ["sub", "c.mp3"]);
        p.filter.clear();
        p.hidden = true;
        assert_eq!(names(&p).len(), 5);
        assert!(check_name("a/b").is_err() && check_name(" x ").unwrap() == "x");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
