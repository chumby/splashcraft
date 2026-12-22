//! Window ▸ Project: legacy 5.5's Project panel (labels from its `ProjectStrings.xml`). A project
//! is a root folder; the panel lists the projects, shows the current one's files as a tree (Recent
//! Files first, then folders and files by name, filtered by type), marks the default document with
//! a star and the publish list with a checkbox on each FLA, and has Test Project, Pin Folder, New
//! Folder, New File, Create Class and Delete at the bottom. The files it keeps are in
//! [`crate::project`].
//!
//! What needs documents (opening, testing, publishing, making FLAs, binding a class to a
//! library symbol) goes back to the app as [`Act`]s; dialogs are drawn by [`ProjectPanel::dialogs`]
//! every frame, so they stay up when the panel's tab is hidden.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::icons::{self, Icon};
use crate::project::{self, Entry, NewClass, PanelPrefs, ProjectRef, Settings};

/// What the panel asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Open a file: an FLA as a document, anything else in the system's application for it.
    Open(PathBuf),
    TestMovie(PathBuf),
    PublishMovie(PathBuf),
    ExportSwf(PathBuf),
    /// Test Project: test the default document.
    TestProject(PathBuf),
    /// Publish Project: publish each FLA of the publish list.
    PublishProject(Vec<PathBuf>),
    /// Make the FLAs of a new project (the default document opened, the shared-assets one
    /// not), then add it with [`ProjectPanel::project_created`].
    CreateProject(NewProject),
    /// New File ▸ an FLA: make and save it (opened if `open`).
    CreateFla {
        path: PathBuf,
        as2: bool,
        open: bool,
        /// Over a file already there (the overwrite question answered Yes).
        overwrite: bool,
    },
    /// Create Class: the app binds the library symbol (if asked) and writes the class.
    CreateClass(ClassRequest),
    /// Quick Project: the app answers with [`ProjectPanel::quick_project`] for the current
    /// document's file.
    QuickProject,
    /// Show the file dialog; the choice goes to [`ProjectPanel::browsed`].
    Browse(BrowseFor, ide_jsfl::files::Browse, PathBuf),
    /// Open a folder in the file manager.
    Reveal(PathBuf),
    /// Help ▸ the Project panel section of the guide.
    Help,
}

/// Create New Project's choices.
#[derive(Debug, Clone, PartialEq)]
pub struct NewProject {
    pub name: String,
    pub root: PathBuf,
    /// The default document (file name in the root) and its Player (index into
    /// `publish_settings::PLAYERS`) and ActionScript version (1 to 3), if one is made.
    pub default_doc: Option<(String, usize, u8)>,
    /// The class template language: ActionScript 2.0 rather than 3.0.
    pub as2: bool,
}

/// Create Class's choices, with the file to write.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassRequest {
    pub class: NewClass,
    /// The `.as` file.
    pub file: PathBuf,
    /// The template text (the class's placeholders not yet filled).
    pub template: String,
    /// Bind to the library's selected movie clip rather than a new one.
    pub use_selected: bool,
    pub open: bool,
}

/// What a file dialog was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseFor {
    /// Create New Project's Root folder.
    Root,
    /// Projects ▸ Open Project….
    OpenProject,
    /// Invalid Project Root ▸ Yes: where the current project's root folder is now.
    MovedRoot,
    /// Project Properties ▸ Save classes in.
    ClassesFolder,
    /// Project Properties ▸ a class template (`true`: the symbol-class one).
    Template(bool),
    /// Project Properties ▸ Locations ▸ Add.
    Location,
    /// Project Properties ▸ Paths ▸ Flex SDK.
    FlexSdk,
    /// Project Properties ▸ Paths: a folder (`false`) or a SWC file (`true`) for list 0
    /// (Source), 1 (Library) or 2 (External Library).
    BuildPath(usize, bool),
}

/// New File's types: label, extension.
const FILE_TYPES: [(&str, &str); 5] = [
    ("FLA Document", "fla"),
    ("ActionScript File", "as"),
    ("JSFL File", "jsfl"),
    ("XML File", "xml"),
    ("Text File", "txt"),
];

/// The Player choices Create New Project offers (indices into `PLAYERS`): the desktop
/// players from 9 on, newest first.
fn project_players() -> Vec<usize> {
    use ide_command::publish_settings::PLAYERS;
    let mut v: Vec<usize> = PLAYERS
        .iter()
        .enumerate()
        .filter(|(_, p)| p.label.contains("Player") && p.version >= 9)
        .map(|(i, _)| i)
        .collect();
    v.reverse();
    v
}

#[derive(Debug, Clone, PartialEq)]
enum Dialog {
    Create {
        name: String,
        root: String,
        make_doc: bool,
        doc_name: String,
        /// Whether the document name was filled in (from the project name) already.
        doc_named: bool,
        player: usize,
        script: u8,
        class_as2: bool,
        error: Option<String>,
    },
    Rename(String),
    DeleteProject {
        contents: bool,
    },
    NewFile {
        dir: PathBuf,
        name: String,
        kind: Option<usize>,
        open: bool,
        error: Option<String>,
    },
    NewFolder {
        dir: PathBuf,
        name: String,
        error: Option<String>,
    },
    NewClass {
        name: String,
        bound: bool,
        use_selected: bool,
        fill_ui: bool,
        full_linkage: bool,
        open: bool,
        error: Option<String>,
    },
    Properties {
        tab: usize,
        as2: bool,
        classpath: String,
        class_template: String,
        bound_template: String,
        locations: Vec<String>,
        selected_location: Option<usize>,
        /// Paths (ActionScript 3.0): Flex SDK, the Source, Library and External Library
        /// lists, the list shown and its selected row.
        flex_sdk: String,
        paths: [Vec<String>; 3],
        path_tab: usize,
        selected_path: Option<usize>,
    },
    PanelPrefs {
        prefs: Box<PanelPrefs>,
        filters: String,
        hide: String,
    },
    ConfirmDelete(PathBuf),
    FileProps(PathBuf),
    Message {
        title: String,
        text: String,
    },
    /// "The project … already exists in this location. Do you wish to open this project?"
    OpenExisting(PathBuf, String),
    /// "Do you wish to overwrite the file …?", over Create File.
    Overwrite {
        path: PathBuf,
        ext: &'static str,
        open: bool,
    },
    /// "The root folder is missing…. Would you like to select a new one?"
    MissingRoot,
}

/// The panel's state.
#[derive(Debug, Default)]
pub struct ProjectPanel {
    prefs: PanelPrefs,
    loaded: bool,
    /// The current project's settings (with its root).
    settings: Option<(PathBuf, Settings)>,
    expanded: HashSet<PathBuf>,
    listings: HashMap<PathBuf, Vec<Entry>>,
    selected: Option<PathBuf>,
    pinned: Option<PathBuf>,
    dialog: Option<Dialog>,
    /// The dialogs under it, which it interrupted: each comes back when the one over it
    /// closes.
    under: Vec<Dialog>,
    acts: Vec<Act>,
    /// Tests: don't write the settings folder.
    pub(crate) no_save: bool,
}

impl ProjectPanel {
    /// The panel; `persist`: read and write the settings folder (not in tests).
    pub fn new(persist: bool) -> Self {
        Self {
            no_save: !persist,
            ..Default::default()
        }
    }

    fn ensure_loaded(&mut self) {
        if !self.loaded {
            self.loaded = true;
            #[cfg(not(target_arch = "wasm32"))]
            if !self.no_save {
                self.prefs = project::load_prefs();
            }
            self.load_current();
        }
    }

    /// Reads the current project's settings; a project whose root is gone asks for a new one.
    fn load_current(&mut self) {
        self.settings = None;
        self.listings.clear();
        self.pinned = None;
        let Some(p) = self.prefs.current().cloned() else {
            return;
        };
        if !p.root.is_dir() {
            self.over(Dialog::MissingRoot);
            return;
        }
        let s = project::load_settings(&p.root).unwrap_or_else(|| Settings::new(&p.id, false));
        self.settings = Some((p.root.clone(), s));
    }

    fn save_prefs(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.no_save
            && let Err(e) = project::save_prefs(&self.prefs)
        {
            self.message("Error", &e);
        }
    }

    fn save_settings(&mut self) {
        if self.no_save {
            return;
        }
        if let Some((root, s)) = &self.settings
            && let Err(e) = project::save_settings(root, s)
        {
            let e = e.clone();
            self.message("Error", &e);
        }
    }

    fn message(&mut self, title: &str, text: &str) {
        self.over(Dialog::Message {
            title: title.into(),
            text: text.into(),
        });
    }

    /// Shows `d` over the dialog that is up, if any.
    fn over(&mut self, d: Dialog) {
        self.under.extend(self.dialog.replace(d));
    }

    /// The current project.
    pub fn current(&self) -> Option<&ProjectRef> {
        self.prefs.current()
    }

    fn root(&self) -> Option<PathBuf> {
        self.settings.as_ref().map(|(r, _)| r.clone())
    }

    /// Shows an error from the app in the panel's message box.
    pub fn error(&mut self, title: &str, text: &str) {
        self.message(title, text);
    }

    /// Whether the message up says `text`.
    #[cfg(test)]
    pub fn shows_message(&self, text: &str) -> bool {
        matches!(&self.dialog, Some(Dialog::Message { text: t, .. }) if t.contains(text))
    }

    /// Forgets the folder listings (after files changed).
    pub fn refresh(&mut self) {
        self.listings.clear();
    }

    /// File ▸ New ▸ Project: Create New Project.
    pub fn new_project(&mut self) {
        self.ensure_loaded();
        self.dialog = Some(Dialog::Create {
            name: String::new(),
            root: String::new(),
            make_doc: true,
            doc_name: String::new(),
            doc_named: false,
            player: crate::app::publishing::project_default_player(),
            script: 3,
            class_as2: false,
            error: None,
        });
    }

    /// A file dialog's choice.
    pub fn browsed(&mut self, what: BrowseFor, path: &Path) {
        let shown = path.to_string_lossy().into_owned();
        let root = self.root();
        match (what, &mut self.dialog) {
            (BrowseFor::Root, Some(Dialog::Create { root, .. })) => *root = shown,
            (BrowseFor::OpenProject, _) => self.open_project(path),
            (BrowseFor::MovedRoot, _) => self.moved_root(path),
            (BrowseFor::ClassesFolder, Some(Dialog::Properties { classpath, .. })) => {
                *classpath = root
                    .and_then(|r| project::rel_path(&r, path))
                    .map_or(shown, |r| if r.is_empty() { ".".into() } else { r });
            }
            (
                BrowseFor::Template(bound),
                Some(Dialog::Properties {
                    class_template,
                    bound_template,
                    ..
                }),
            ) => {
                let ok = path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("as") || e.eq_ignore_ascii_case("txt"));
                if !ok {
                    self.message(
                        "Invalid File Type",
                        "Template files must be an ActionScript or text file.",
                    );
                    return;
                }
                let uri = project::path_to_uri(path, false);
                if bound {
                    *bound_template = uri;
                } else {
                    *class_template = uri;
                }
            }
            (BrowseFor::FlexSdk, Some(Dialog::Properties { flex_sdk, .. })) => *flex_sdk = shown,
            (
                BrowseFor::BuildPath(list, _),
                Some(Dialog::Properties {
                    paths,
                    selected_path,
                    ..
                }),
            ) => {
                let v = root
                    .and_then(|r| project::rel_path(&r, path))
                    .filter(|r| !r.is_empty())
                    .unwrap_or(shown);
                if let Some(l) = paths.get_mut(list) {
                    l.push(v);
                    *selected_path = Some(l.len() - 1);
                }
            }
            (BrowseFor::Location, Some(Dialog::Properties { locations, .. })) => {
                if locations.contains(&shown) {
                    self.message(
                        "Path Exists",
                        "The path you are trying to set already exists.",
                    );
                } else {
                    locations.push(shown);
                }
            }
            _ => {}
        }
    }

    /// Projects ▸ Open Project… on `root`.
    fn open_project(&mut self, root: &Path) {
        if !project::is_project_folder(root) {
            self.message(
                "Folder not valid project",
                "The selected folder is not a valid project.",
            );
            return;
        }
        if let Some(p) = self.prefs.find_root(root).cloned() {
            self.switch_to(&p.id);
            return;
        }
        let s = project::load_settings(root);
        let id = s
            .as_ref()
            .map(|s| s.get("flashProID").to_owned())
            .filter(|i| !i.is_empty() && !self.prefs.projects.iter().any(|p| &p.id == i))
            .unwrap_or_else(project::new_id);
        let name = std::fs::read(root.join(".project"))
            .ok()
            .and_then(|b| ide_xfl::xml::parse(&b).ok())
            .and_then(|e| e.child("name").map(|n| n.text().trim().to_owned()))
            .filter(|n| !n.is_empty())
            .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "Untitled Project".into());
        self.prefs.projects.push(ProjectRef {
            id: id.clone(),
            name,
            root: root.to_path_buf(),
        });
        self.switch_to(&id);
    }

    /// The current project's root folder is `root` now.
    fn moved_root(&mut self, root: &Path) {
        let cur = self.prefs.current.clone();
        if self.prefs.find_root(root).is_some_and(|p| p.id != cur) {
            self.message(
                "Path Exists",
                "The path you are trying to set already exists.",
            );
            return;
        }
        if let Some(p) = self.prefs.projects.iter_mut().find(|p| p.id == cur) {
            p.root = root.to_path_buf();
            self.switch_to(&cur);
        }
    }

    fn switch_to(&mut self, id: &str) {
        self.prefs.current = id.to_owned();
        self.save_prefs();
        self.selected = None;
        self.expanded.clear();
        self.load_current();
    }

    /// Projects ▸ Quick Project for the current document saved as `fla` (`None`: not saved):
    /// a project of its folder named after it, with it as the default document.
    pub fn quick_project(&mut self, fla: Option<&Path>) {
        self.ensure_loaded();
        let Some(fla) = fla else {
            self.message(
                "Document Not Saved",
                "You need to save your document first.",
            );
            return;
        };
        let (Some(root), Some(file)) = (fla.parent(), fla.file_name()) else {
            return;
        };
        let file = file.to_string_lossy().into_owned();
        let stem = fla
            .file_stem()
            .map_or_else(|| file.clone(), |s| s.to_string_lossy().into_owned());
        if let Some(p) = self.prefs.find_root(root).cloned() {
            // Part of an existing project: renamed after the FLA, which becomes its default.
            if let Some(e) = self.prefs.projects.iter_mut().find(|q| q.id == p.id) {
                e.name = stem.clone();
            }
            self.switch_to(&p.id);
            self.set_default(fla);
            self.message(
                "Warning",
                &format!(
                    "'{file}' is part of an existing project. The project will be renamed \
                     '{stem}' and '{file}' will be set as the default application."
                ),
            );
            return;
        }
        let id = project::new_id();
        let as2 = false;
        let result = if project::load_settings(root).is_some() {
            Ok(())
        } else {
            project::write_project_files(root, &stem, &id, as2, Some(&file)).map(drop)
        };
        if let Err(e) = result {
            self.message("Error", &e);
            return;
        }
        self.prefs.projects.push(ProjectRef {
            id: id.clone(),
            name: stem,
            root: root.to_path_buf(),
        });
        self.switch_to(&id);
        self.set_default(fla);
    }

    /// The app made a new project's documents: add it to the list as the current project.
    pub fn project_created(&mut self, p: &NewProject, id: &str) {
        self.prefs.projects.push(ProjectRef {
            id: id.to_owned(),
            name: p.name.clone(),
            root: p.root.clone(),
        });
        self.switch_to(id);
    }

    /// A file was opened from the panel or made: remembered in Recent Files.
    pub fn touched(&mut self, path: &Path) {
        let limit = self.prefs.recent_file_limit;
        if let Some((root, s)) = &mut self.settings {
            let rel = project::stored_path(root, path);
            s.touch_recent(&rel, limit);
            self.save_settings();
        }
    }

    fn set_default(&mut self, path: &Path) {
        if let Some((root, s)) = &mut self.settings {
            let rel = project::stored_path(root, path);
            s.set_default_doc(Some(&rel));
            let mut list = s.publish_list();
            if !list.contains(&rel) {
                list.push(rel);
                s.set_publish_list(&list);
            }
            self.save_settings();
        }
    }

    fn toggle_publish(&mut self, path: &Path) {
        if let Some((root, s)) = &mut self.settings {
            let rel = project::stored_path(root, path);
            let mut list = s.publish_list();
            if let Some(i) = list.iter().position(|r| *r == rel) {
                list.remove(i);
            } else {
                list.push(rel);
            }
            s.set_publish_list(&list);
            self.save_settings();
        }
    }

    fn in_publish_list(&self, path: &Path) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|(root, s)| s.publish_list().contains(&project::stored_path(root, path)))
    }

    fn is_default(&self, path: &Path) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|(root, s)| s.default_doc().is_some_and(|d| root.join(d) == path))
    }

    fn default_doc(&self) -> Option<PathBuf> {
        let (root, s) = self.settings.as_ref()?;
        Some(root.join(s.default_doc()?))
    }

    /// Where New File / New Folder / a class go: the selected folder (or the selected file's).
    fn target_dir(&self) -> Option<PathBuf> {
        let root = self.pinned.clone().or_else(|| self.root())?;
        Some(match &self.selected {
            Some(p) if p.is_dir() => p.clone(),
            Some(p) => p.parent().map_or(root.clone(), Path::to_path_buf),
            None => root,
        })
    }

    /// Where Create Class saves, when it isn't the root itself.
    fn classes_folder(&self) -> Option<PathBuf> {
        let (root, s) = self.settings.as_ref()?;
        let classpath = if s.as2() {
            &self.prefs.as2_classpath
        } else {
            &self.prefs.as3_classpath
        };
        Some(project::classes_folder(root, classpath)).filter(|d| d != root && d.is_dir())
    }

    fn listing(&mut self, dir: &Path) -> Vec<Entry> {
        if let Some(v) = self.listings.get(dir) {
            return v.clone();
        }
        // The classes folder has a row of its own, or none (legacy 5.5's `getDirectory`).
        let classes = self.classes_folder();
        let v = project::list_dir(dir, &self.prefs, classes.as_deref());
        self.listings.insert(dir.to_path_buf(), v.clone());
        v
    }

    /// The panel's body. Returns what the app should do.
    /// `in_flyout`: drawn in an icon column's flyout rather than docked.
    pub fn show(&mut self, ui: &mut egui::Ui, has_doc: bool, in_flyout: bool) -> Vec<Act> {
        self.ensure_loaded();
        ui.horizontal(|ui| {
            let label = self
                .current()
                .map_or_else(|| "Projects".to_owned(), |p| p.name.clone());
            let w = (ui.available_width() - 44.0).max(80.0);
            ui.scope(|ui| {
                ui.set_width(w);
                egui::ComboBox::from_id_salt("project-select")
                    .selected_text(label)
                    .width(w)
                    .show_ui(ui, |ui| self.projects_menu(ui));
            });
            ui.menu_button("⚙", |ui| self.options_menu(ui, has_doc))
                .response
                .on_hover_text("Options");
        });
        ui.separator();
        if let Some(pin) = self.pinned.clone() {
            ui.horizontal(|ui| {
                ui.label("Pinned:");
                ui.strong(pin.file_name().unwrap_or_default().to_string_lossy());
            });
        } else {
            ui.label("File name:");
        }
        let bottom = 30.0;
        // Docked: the tree fills the panel above the buttons. In an icon column's flyout (a
        // scroll area sized by its content) it gets a fixed height.
        let tree_h = if in_flyout {
            360.0
        } else {
            (ui.available_height() - bottom).max(40.0)
        };
        egui::ScrollArea::vertical()
            .id_salt("project-tree")
            .max_height(tree_h)
            .auto_shrink([false, false])
            .show(ui, |ui| self.tree(ui));
        ui.separator();
        ui.horizontal(|ui| {
            let has_project = self.settings.is_some();
            if ui
                .add_enabled(has_project, egui::Button::new("Test Project"))
                .clicked()
            {
                match self.default_doc() {
                    Some(d) => self.acts.push(Act::TestProject(d)),
                    None => self.message(
                        "No Default File",
                        "Test Project requires that a FLA file be marked as the Default \
                         Document.",
                    ),
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let sel = self.selected.clone();
                if icons::button(ui, Icon::Trash, false, sel.is_some(), false)
                    .on_hover_text("Delete")
                    .clicked()
                    && let Some(p) = sel.clone()
                {
                    self.dialog = Some(Dialog::ConfirmDelete(p));
                }
                if icons::button(ui, Icon::ProjNewClass, false, has_project, false)
                    .on_hover_text("Create Class")
                    .clicked()
                    && has_project
                {
                    self.open_new_class();
                }
                if icons::button(ui, Icon::ProjNewFile, false, has_project, false)
                    .on_hover_text("New File")
                    .clicked()
                    && let Some(dir) = self.target_dir()
                {
                    self.dialog = Some(Dialog::NewFile {
                        dir,
                        name: String::new(),
                        kind: None,
                        open: true,
                        error: None,
                    });
                }
                if icons::button(ui, Icon::NewFolder, false, has_project, false)
                    .on_hover_text("New Folder")
                    .clicked()
                    && let Some(dir) = self.target_dir()
                {
                    self.dialog = Some(Dialog::NewFolder {
                        dir,
                        name: String::new(),
                        error: None,
                    });
                }
                let pin_ok = sel.as_ref().is_some_and(|p| p.is_dir()) || self.pinned.is_some();
                let pin_tip = match (&self.pinned, &sel) {
                    (Some(p), _) => format!(
                        "Unpin '{}'",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    (None, Some(p)) if p.is_dir() => format!(
                        "Pin '{}'",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    _ => "Pin Folder".into(),
                };
                if icons::button(ui, Icon::ProjPin, self.pinned.is_some(), pin_ok, false)
                    .on_hover_text(pin_tip)
                    .clicked()
                    && pin_ok
                {
                    self.pinned = match self.pinned {
                        Some(_) => None,
                        None => sel,
                    };
                }
            });
        });
        std::mem::take(&mut self.acts)
    }

    fn projects_menu(&mut self, ui: &mut egui::Ui) {
        if ui.selectable_label(false, "New Project…").clicked() {
            self.new_project();
        }
        if ui.selectable_label(false, "Open Project…").clicked() {
            self.acts.push(Act::Browse(
                BrowseFor::OpenProject,
                ide_jsfl::files::Browse {
                    kind: ide_jsfl::files::BrowseKind::Folder,
                    title: "Select a folder containing a project.".into(),
                },
                home_dir(),
            ));
        }
        if ui.selectable_label(false, "Quick Project").clicked() {
            self.acts.push(Act::QuickProject);
        }
        ui.separator();
        let current = self.prefs.current.clone();
        for p in self.prefs.projects.clone() {
            if ui.selectable_label(p.id == current, &p.name).clicked()
                && (p.id != current || self.settings.is_none())
            {
                self.switch_to(&p.id);
            }
        }
        if !self.prefs.projects.is_empty() {
            ui.separator();
        }
        // Clear Menu: forgets the projects other than the current one.
        if ui
            .add_enabled(
                self.prefs.projects.iter().any(|p| p.id != current),
                egui::Button::new("Clear Menu").frame(false),
            )
            .clicked()
        {
            self.prefs.projects.retain(|p| p.id == current);
            self.save_prefs();
        }
    }

    fn options_menu(&mut self, ui: &mut egui::Ui, has_doc: bool) {
        let _ = has_doc;
        let project = self.settings.is_some();
        let list = self
            .settings
            .as_ref()
            .map(|(r, s)| {
                s.publish_list()
                    .iter()
                    .map(|p| r.join(p))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if ui
            .add_enabled(project, egui::Button::new("Publish Project"))
            .clicked()
        {
            ui.close();
            if list.is_empty() {
                self.message(
                    "No Files in Compile List",
                    "There are no files in the publish, please add some and try again.",
                );
            } else {
                self.acts.push(Act::PublishProject(list));
            }
        }
        ui.separator();
        if ui
            .add_enabled(project, egui::Button::new("Close Project"))
            .clicked()
        {
            ui.close();
            self.prefs.current = "0".into();
            self.save_prefs();
            self.load_current();
        }
        if ui
            .add_enabled(project, egui::Button::new("Delete Project…"))
            .clicked()
        {
            ui.close();
            self.dialog = Some(Dialog::DeleteProject { contents: false });
        }
        if ui
            .add_enabled(project, egui::Button::new("Rename Project…"))
            .clicked()
        {
            ui.close();
            let name = self.current().map(|p| p.name.clone()).unwrap_or_default();
            self.dialog = Some(Dialog::Rename(name));
        }
        ui.separator();
        if ui
            .add_enabled(project, egui::Button::new("Clear Recent Files"))
            .clicked()
        {
            ui.close();
            if let Some((_, s)) = &mut self.settings {
                s.set_recent_files(&[]);
            }
            self.save_settings();
        }
        if ui
            .add_enabled(project, egui::Button::new("Project Properties…"))
            .clicked()
        {
            ui.close();
            self.open_properties();
        }
        if ui
            .add_enabled(project, egui::Button::new(reveal_label(false)))
            .clicked()
        {
            ui.close();
            if let Some(r) = self.root() {
                self.acts.push(Act::Reveal(r));
            }
        }
        if ui
            .add_enabled(project, egui::Button::new("Refresh"))
            .clicked()
        {
            ui.close();
            self.refresh();
        }
        ui.separator();
        if ui.button("Panel Preferences…").clicked() {
            ui.close();
            self.dialog = Some(Dialog::PanelPrefs {
                filters: self.prefs.default_filters.join(", "),
                hide: self.prefs.hide_filters.join(", "),
                prefs: Box::new(self.prefs.clone()),
            });
        }
        if ui.button("Help…").clicked() {
            ui.close();
            self.acts.push(Act::Help);
        }
    }

    fn open_properties(&mut self) {
        let Some((_, s)) = &self.settings else { return };
        let as2 = s.as2();
        let classpath = if as2 {
            &self.prefs.as2_classpath
        } else {
            &self.prefs.as3_classpath
        }
        .clone();
        let (source, library) = self
            .root()
            .and_then(|r| std::fs::read_to_string(r.join(".actionScriptProperties")).ok())
            .map(|t| project::build_paths(&t))
            .unwrap_or_default();
        let external = s
            .get(project::EXTERNAL_LIBRARY_KEY)
            .split(';')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect();
        self.dialog = Some(Dialog::Properties {
            tab: 0,
            as2,
            classpath,
            class_template: s.get("classTemplate").to_owned(),
            bound_template: s.get("boundTemplate").to_owned(),
            locations: s.locations(),
            selected_location: None,
            flex_sdk: s.get(project::FLEX_SDK_KEY).to_owned(),
            paths: [source, library, external],
            path_tab: 0,
            selected_path: None,
        });
    }

    /// Project Properties ▸ Paths (legacy 5.5's): Flex SDK, then the Source, Library and External
    /// Library folder lists with add (an empty row to type in), remove, browse (folder; SWC file
    /// for the libraries) and move up/down.
    fn paths_tab(
        &mut self,
        ui: &mut egui::Ui,
        flex_sdk: &mut String,
        paths: &mut [Vec<String>; 3],
        path_tab: &mut usize,
        selected: &mut Option<usize>,
    ) {
        ui.horizontal(|ui| {
            ui.label("Flex SDK:");
            ui.add(egui::TextEdit::singleline(flex_sdk).desired_width(260.0));
            if ui.button("…").on_hover_text("Browse").clicked() {
                self.acts.push(Act::Browse(
                    BrowseFor::FlexSdk,
                    ide_jsfl::files::Browse {
                        kind: ide_jsfl::files::BrowseKind::Folder,
                        title: "Browse for the Flex SDK.".into(),
                    },
                    home_dir(),
                ));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (i, t) in ["Source", "Library", "External Library"].iter().enumerate() {
                if ui.selectable_label(*path_tab == i, *t).clicked() && *path_tab != i {
                    *path_tab = i;
                    *selected = None;
                }
            }
        });
        let list = *path_tab;
        ui.label(match list {
            0 => "Folders containing ActionScript files:",
            1 => "SWC files or folders containing SWC files:",
            _ => "SWC files used as runtime shared libraries:",
        });
        let rows = &mut paths[list];
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_height(90.0);
            ui.set_min_width(340.0);
            for (i, p) in rows.iter_mut().enumerate() {
                if *selected == Some(i) {
                    ui.add(egui::TextEdit::singleline(p).desired_width(330.0));
                } else if ui.selectable_label(false, p.as_str()).clicked() {
                    *selected = Some(i);
                }
            }
        });
        let root = self.root().unwrap_or_else(home_dir);
        ui.horizontal(|ui| {
            if ui.button("+").on_hover_text("Add new path").clicked() {
                rows.push(String::new());
                *selected = Some(rows.len() - 1);
            }
            if ui
                .add_enabled(selected.is_some(), egui::Button::new("−"))
                .on_hover_text("Remove selected path")
                .clicked()
                && let Some(i) = selected.take()
                && i < rows.len()
            {
                rows.remove(i);
            }
            if ui
                .button("Folder…")
                .on_hover_text("Browse to path")
                .clicked()
            {
                self.acts.push(Act::Browse(
                    BrowseFor::BuildPath(list, false),
                    ide_jsfl::files::Browse {
                        kind: ide_jsfl::files::BrowseKind::Folder,
                        title: "Browse to path".into(),
                    },
                    root.clone(),
                ));
            }
            if list > 0
                && ui
                    .button("SWC…")
                    .on_hover_text("Browse to SWC file")
                    .clicked()
            {
                self.acts.push(Act::Browse(
                    BrowseFor::BuildPath(list, true),
                    ide_jsfl::files::Browse {
                        kind: ide_jsfl::files::BrowseKind::Open,
                        title: "Browse to SWC file".into(),
                    },
                    root.clone(),
                ));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n = rows.len();
                if ui
                    .add_enabled(selected.is_some_and(|i| i + 1 < n), egui::Button::new("▼"))
                    .on_hover_text("Move path down")
                    .clicked()
                    && let Some(i) = *selected
                {
                    rows.swap(i, i + 1);
                    *selected = Some(i + 1);
                }
                if ui
                    .add_enabled(selected.is_some_and(|i| i > 0), egui::Button::new("▲"))
                    .on_hover_text("Move path up")
                    .clicked()
                    && let Some(i) = *selected
                {
                    rows.swap(i, i - 1);
                    *selected = Some(i - 1);
                }
            });
        });
    }

    /// Project Properties ▸ OK: the settings, the panel's class path, and Paths' Source and Library
    /// folders in `.actionScriptProperties` (as legacy 5.5 writes them); Flex SDK and External
    /// Library in the settings, which legacy 5.5 forgets when its panel closes.
    fn apply_properties(&mut self, d: &Dialog) {
        let Dialog::Properties {
            as2,
            classpath,
            class_template,
            bound_template,
            locations,
            flex_sdk,
            paths,
            ..
        } = d
        else {
            return;
        };
        let clean = |l: &[String]| -> Vec<String> {
            l.iter()
                .map(|p| p.trim().to_owned())
                .filter(|p| !p.is_empty())
                .collect()
        };
        if let Some((_, s)) = &mut self.settings {
            s.set("asVersion", if *as2 { "1" } else { "0" });
            s.set("classTemplate", class_template);
            s.set("boundTemplate", bound_template);
            s.set_locations(locations);
            s.set_extra(project::FLEX_SDK_KEY, flex_sdk.trim());
            s.set_extra(project::EXTERNAL_LIBRARY_KEY, &clean(&paths[2]).join(";"));
        }
        if !*as2 && let Some(root) = self.root() {
            let f = root.join(".actionScriptProperties");
            let (source, library) = (clean(&paths[0]), clean(&paths[1]));
            let id = self
                .settings
                .as_ref()
                .map(|(_, s)| s.get("flashProID").to_owned())
                .unwrap_or_default();
            let any = !source.is_empty() || !library.is_empty();
            let text = match std::fs::read_to_string(&f) {
                Err(_) if any && !self.no_save && !f.exists() => {
                    Ok(project::dot_action_script_properties(&id))
                }
                r => r,
            };
            if let Ok(t) = text {
                let t2 = project::with_build_paths(&t, &source, &library);
                if t2 != t {
                    let _ = crate::write_file(&f, t2);
                }
            }
        }
        if *as2 {
            self.prefs.as2_classpath = classpath.clone();
        } else {
            self.prefs.as3_classpath = classpath.clone();
        }
        self.save_settings();
        self.save_prefs();
        self.refresh();
    }

    fn open_new_class(&mut self) {
        self.dialog = Some(Dialog::NewClass {
            name: String::new(),
            bound: false,
            use_selected: false,
            fill_ui: false,
            full_linkage: false,
            open: true,
            error: None,
        });
    }

    fn tree(&mut self, ui: &mut egui::Ui) {
        let Some(root) = self.root() else {
            ui.weak(if self.prefs.current().is_some() {
                "Folder path doesn't exist."
            } else {
                "No project selected"
            });
            return;
        };
        if let Some(pin) = self.pinned.clone() {
            self.folder_rows(ui, &pin, 0);
            return;
        }
        if self.prefs.show_recent_files {
            let recent: Vec<PathBuf> = self
                .settings
                .as_ref()
                .map(|(r, s)| s.recent_files().iter().map(|f| r.join(f)).collect())
                .unwrap_or_default();
            let key = root.join("\u{0}recent");
            let open = self.expanded.contains(&key);
            let r = self.row(
                ui,
                0,
                Some(open),
                Icon::LibFolder,
                "Recent Files",
                false,
                None,
            );
            if r.toggled {
                toggle(&mut self.expanded, &key);
            }
            if open {
                if recent.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(36.0);
                        ui.weak("No files");
                    });
                }
                for p in recent {
                    let name = p
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    self.file_row(ui, &p, &name, 1);
                }
            }
        }
        let locations: Vec<PathBuf> = self
            .settings
            .as_ref()
            .map(|(_, s)| s.locations().iter().map(PathBuf::from).collect())
            .unwrap_or_default();
        for loc in locations {
            let name = loc
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.dir_row(ui, &loc, &name, 0);
        }
        if self.prefs.show_classes_folder
            && let Some(dir) = self.classes_folder()
        {
            let name = dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.dir_row(ui, &dir, &name, 0);
        }
        self.folder_rows(ui, &root, 0);
    }

    fn folder_rows(&mut self, ui: &mut egui::Ui, dir: &Path, depth: usize) {
        for e in self.listing(dir) {
            if e.is_dir {
                self.dir_row(ui, &e.path, &e.name, depth);
            } else {
                self.file_row(ui, &e.path, &e.name, depth);
            }
        }
    }

    fn dir_row(&mut self, ui: &mut egui::Ui, path: &Path, name: &str, depth: usize) {
        let open = self.expanded.contains(path);
        let selected = self.selected.as_deref() == Some(path);
        let r = self.row(ui, depth, Some(open), Icon::LibFolder, name, selected, None);
        if r.toggled || r.double {
            toggle(&mut self.expanded, path);
        }
        if r.clicked {
            self.selected = Some(path.to_path_buf());
        }
        r.resp.context_menu(|ui| {
            self.selected = Some(path.to_path_buf());
            let pin = if self.pinned.as_deref() == Some(path) {
                format!("Unpin '{name}'")
            } else {
                format!("Pin '{name}'")
            };
            if ui.button(pin).clicked() {
                ui.close();
                self.pinned = if self.pinned.as_deref() == Some(path) {
                    None
                } else {
                    Some(path.to_path_buf())
                };
            }
            if ui.button("Delete Folder").clicked() {
                ui.close();
                self.dialog = Some(Dialog::ConfirmDelete(path.to_path_buf()));
            }
            if ui.button("Properties").clicked() {
                ui.close();
                self.dialog = Some(Dialog::FileProps(path.to_path_buf()));
            }
            if ui.button(reveal_label(false)).clicked() {
                ui.close();
                self.acts.push(Act::Reveal(path.to_path_buf()));
            }
        });
        if open {
            self.folder_rows(ui, path, depth + 1);
        }
    }

    fn file_row(&mut self, ui: &mut egui::Ui, path: &Path, name: &str, depth: usize) {
        let is_fla = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("fla"));
        let icon = if is_fla && self.is_default(path) {
            Icon::ProjDefaultFla
        } else if is_fla {
            Icon::ProjFla
        } else {
            Icon::Document
        };
        let check = is_fla.then(|| self.in_publish_list(path));
        let selected = self.selected.as_deref() == Some(path);
        let r = self.row(ui, depth, None, icon, name, selected, check);
        if r.clicked {
            self.selected = Some(path.to_path_buf());
        }
        if r.checked {
            self.toggle_publish(path);
        }
        if r.double {
            self.open_file(path);
        }
        r.resp.context_menu(|ui| {
            self.selected = Some(path.to_path_buf());
            if ui.button("Open File").clicked() {
                ui.close();
                self.open_file(path);
            }
            if is_fla {
                ui.separator();
                for (label, act) in [
                    ("Test Movie", Act::TestMovie(path.to_path_buf())),
                    ("Publish Movie", Act::PublishMovie(path.to_path_buf())),
                    ("Export SWF", Act::ExportSwf(path.to_path_buf())),
                ] {
                    if ui.button(label).clicked() {
                        ui.close();
                        self.acts.push(act);
                    }
                }
                ui.separator();
                if !self.is_default(path) && ui.button("Make Default Document").clicked() {
                    ui.close();
                    self.set_default(path);
                }
                let label = if self.in_publish_list(path) {
                    "Remove file from Publish List"
                } else {
                    "Add file to Publish List"
                };
                if ui.button(label).clicked() {
                    ui.close();
                    self.toggle_publish(path);
                }
            } else if ui.button("Open File With Associated Application").clicked() {
                ui.close();
                self.acts.push(Act::Open(path.to_path_buf()));
            }
            ui.separator();
            if ui.button("Delete File").clicked() {
                ui.close();
                self.dialog = Some(Dialog::ConfirmDelete(path.to_path_buf()));
            }
            ui.separator();
            if ui.button("Properties").clicked() {
                ui.close();
                self.dialog = Some(Dialog::FileProps(path.to_path_buf()));
            }
            ui.separator();
            if ui.button(reveal_label(true)).clicked() {
                ui.close();
                if let Some(d) = path.parent() {
                    self.acts.push(Act::Reveal(d.to_path_buf()));
                }
            }
        });
    }

    fn open_file(&mut self, path: &Path) {
        if !path.exists() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            self.message(
                "File Not Found",
                &format!("The file '{name}' was not found."),
            );
            return;
        }
        self.touched(path);
        self.acts.push(Act::Open(path.to_path_buf()));
    }

    /// One tree row: indent, disclosure triangle (`open`: a folder), icon, name, and for an
    /// FLA the publish-list checkbox at the right.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        depth: usize,
        open: Option<bool>,
        icon: Icon,
        name: &str,
        selected: bool,
        check: Option<bool>,
    ) -> Row {
        let h = 20.0;
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
        let p = ui.painter();
        let visuals = ui.visuals();
        if selected {
            p.rect_filled(rect, 0.0, visuals.selection.bg_fill);
        } else if resp.hovered() {
            p.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
        }
        let mut x = rect.left() + 4.0 + depth as f32 * 16.0;
        let mut toggled = false;
        if let Some(open) = open {
            let c = egui::pos2(x + 5.0, rect.center().y);
            let tri = if open {
                vec![
                    c + egui::vec2(-4.0, -2.0),
                    c + egui::vec2(4.0, -2.0),
                    c + egui::vec2(0.0, 3.0),
                ]
            } else {
                vec![
                    c + egui::vec2(-2.0, -4.0),
                    c + egui::vec2(3.0, 0.0),
                    c + egui::vec2(-2.0, 4.0),
                ]
            };
            p.add(egui::Shape::convex_polygon(
                tri,
                visuals.text_color(),
                egui::Stroke::NONE,
            ));
            let tri_rect = egui::Rect::from_center_size(c, egui::vec2(14.0, h));
            if resp.clicked()
                && resp
                    .interact_pointer_pos()
                    .is_some_and(|q| tri_rect.contains(q))
            {
                toggled = true;
            }
        }
        x += 14.0;
        icons::paint(
            p,
            egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 8.0), egui::vec2(16.0, 16.0)),
            icon,
            true,
        );
        x += 20.0;
        let text_color = if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        p.text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            egui::TextStyle::Body.resolve(ui.style()),
            text_color,
        );
        let mut checked = false;
        if let Some(on) = check {
            let b = egui::Rect::from_center_size(
                egui::pos2(rect.right() - 12.0, rect.center().y),
                egui::vec2(12.0, 12.0),
            );
            p.rect(
                b,
                1.0,
                crate::theme::gray(0xff),
                egui::Stroke::new(1.0, crate::theme::gray(0x80)),
                egui::StrokeKind::Inside,
            );
            if on {
                p.line_segment(
                    [
                        b.left_center() + egui::vec2(2.5, 0.0),
                        b.center_bottom() + egui::vec2(-1.0, -2.5),
                    ],
                    egui::Stroke::new(1.6, crate::theme::gray(0x30)),
                );
                p.line_segment(
                    [
                        b.center_bottom() + egui::vec2(-1.0, -2.5),
                        b.right_top() + egui::vec2(-2.5, 2.5),
                    ],
                    egui::Stroke::new(1.6, crate::theme::gray(0x30)),
                );
            }
            if resp.clicked()
                && resp
                    .interact_pointer_pos()
                    .is_some_and(|q| b.expand(3.0).contains(q))
            {
                checked = true;
            }
        }
        let clicked = resp.clicked() && !toggled && !checked;
        let double = resp.double_clicked() && !checked;
        Row {
            resp,
            toggled,
            clicked,
            double,
            checked,
        }
    }

    /// The panel's dialogs; call every frame.
    pub fn dialogs(&mut self, ctx: &egui::Context, has_doc: bool) -> Vec<Act> {
        let Some(mut d) = self.dialog.take() else {
            return std::mem::take(&mut self.acts);
        };
        let keep = self.dialog_ui(ctx, &mut d, has_doc);
        match (&self.dialog, keep) {
            // A message came up over it: back to it after.
            (Some(_), true) => self.under.push(d),
            (None, true) => self.dialog = Some(d),
            (None, false) => self.dialog = self.under.pop(),
            (Some(_), false) => {}
        }
        std::mem::take(&mut self.acts)
    }

    /// Draws `d`; `false` when it closed.
    fn dialog_ui(&mut self, ctx: &egui::Context, d: &mut Dialog, has_doc: bool) -> bool {
        let title = match d {
            Dialog::Create { .. } => "Create New Project".to_owned(),
            Dialog::Rename(_) => "Rename Project".into(),
            Dialog::DeleteProject { .. } => "Confirm Project Delete".into(),
            Dialog::NewFile { .. } => "Create File".into(),
            Dialog::NewFolder { .. } => "Create Folder".into(),
            Dialog::NewClass { .. } => "Create Class".into(),
            Dialog::Properties { .. } => "Project Properties".into(),
            Dialog::PanelPrefs { .. } => "Panel Preferences".into(),
            Dialog::ConfirmDelete(_) => "Confirm Delete".into(),
            Dialog::FileProps(_) => "File Properties".into(),
            Dialog::Message { title, .. } => title.clone(),
            Dialog::OpenExisting(..) => "Project Exists".into(),
            Dialog::Overwrite { .. } => "File Exists".into(),
            Dialog::MissingRoot => "Invalid Project Root".into(),
        };
        let mut open = true;
        let mut done = false;
        let id = egui::Id::new("project-panel-dialog");
        // Above the panel (which may be in a flyout, itself in front).
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
        egui::Window::new(title)
            .id(id)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show_modal(ctx, |ui| {
                done = self.dialog_body(ui, d, has_doc);
            });
        open && !done
    }

    /// A dialog's contents; `true` when it is finished (OK or Cancel).
    fn dialog_body(&mut self, ui: &mut egui::Ui, d: &mut Dialog, has_doc: bool) -> bool {
        match d {
            Dialog::Message { text, .. } => {
                ui.label(text.as_str());
                ui.add_space(8.0);
                ok_row(ui, "OK", None, true).0
            }
            Dialog::Create {
                name,
                root,
                make_doc,
                doc_name,
                doc_named,
                player,
                script,
                class_as2,
                error,
            } => {
                let grid = egui::Grid::new("create-project")
                    .num_columns(2)
                    .spacing([8.0, 6.0]);
                grid.show(ui, |ui| {
                    ui.label("Project name:");
                    ui.add(egui::TextEdit::singleline(name).desired_width(220.0));
                    ui.end_row();
                    ui.label("Root folder:");
                    ui.horizontal(|ui| {
                        let r = ui.add(egui::TextEdit::singleline(root).desired_width(190.0));
                        // The document name follows the project name once a root is given.
                        if r.changed() && !*doc_named && !root.is_empty() && !name.trim().is_empty()
                        {
                            *doc_name = format!("{}.fla", name.trim());
                            *doc_named = true;
                        }
                        if ui.button("…").on_hover_text("Browse").clicked() {
                            self.acts.push(Act::Browse(
                                BrowseFor::Root,
                                ide_jsfl::files::Browse {
                                    kind: ide_jsfl::files::BrowseKind::Folder,
                                    title: "Select the project folder:".into(),
                                },
                                if root.is_empty() {
                                    home_dir()
                                } else {
                                    PathBuf::from(root.as_str())
                                },
                            ));
                        }
                    });
                    ui.end_row();
                });
                if !*doc_named && !root.is_empty() && !name.trim().is_empty() {
                    *doc_name = format!("{}.fla", name.trim());
                    *doc_named = true;
                }
                ui.separator();
                ui.checkbox(make_doc, "Create default document");
                ui.add_enabled_ui(*make_doc, |ui| {
                    egui::Grid::new("create-project-doc")
                        .num_columns(2)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Default document name:");
                            ui.add(egui::TextEdit::singleline(doc_name).desired_width(220.0));
                            ui.end_row();
                            use ide_command::publish_settings::PLAYERS;
                            ui.label("Player:");
                            egui::ComboBox::from_id_salt("create-player")
                                .selected_text(PLAYERS[*player].label)
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    for i in project_players() {
                                        ui.selectable_value(player, i, PLAYERS[i].label);
                                    }
                                });
                            ui.end_row();
                            let scripts = PLAYERS[*player].scripts;
                            if !scripts.contains(script) {
                                *script = *scripts.last().unwrap_or(&3);
                            }
                            ui.label("Script:");
                            egui::ComboBox::from_id_salt("create-script")
                                .selected_text(as_label(*script))
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    for s in scripts.iter().rev() {
                                        ui.selectable_value(script, *s, as_label(*s));
                                    }
                                });
                            ui.end_row();
                        });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Class template:");
                    egui::ComboBox::from_id_salt("create-class-lang")
                        .selected_text(if *class_as2 { as_label(2) } else { as_label(3) })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(class_as2, false, as_label(3));
                            ui.selectable_value(class_as2, true, as_label(2));
                        });
                });
                if let Some(e) = error {
                    ui.colored_label(crate::theme::Palette::current().error, e.as_str());
                }
                let ready = !name.trim().is_empty() && !root.trim().is_empty();
                let (ok, cancel) = ok_row(ui, "Create Project", Some("Cancel"), ready);
                if cancel {
                    return true;
                }
                if !ok {
                    return false;
                }
                let root_path = PathBuf::from(root.trim());
                if !root_path.is_absolute() {
                    *error = Some("Your project path must point to a valid folder.".into());
                    return false;
                }
                if let Some(p) = self.prefs.find_root(&root_path) {
                    *error = Some(format!(
                        "The project \"{}\" already exists in this location.",
                        p.name
                    ));
                    return false;
                }
                if project::is_project_folder(&root_path) {
                    self.dialog = Some(Dialog::OpenExisting(root_path, name.trim().to_owned()));
                    return true;
                }
                let doc = if *make_doc {
                    let mut f = doc_name.trim().to_owned();
                    if f.is_empty() || f.contains(['/', '\\']) {
                        *error = Some("Default document name is invalid.".into());
                        return false;
                    }
                    if !f.to_ascii_lowercase().ends_with(".fla") {
                        f.push_str(".fla");
                    }
                    // The class template's language has to match the document's.
                    if (*script == 2) != *class_as2 && *script != 1 {
                        *error = Some(
                            "The class template ActionScript version must match the default \
                             document's ActionScript version."
                                .into(),
                        );
                        return false;
                    }
                    Some((f, *player, *script))
                } else {
                    None
                };
                self.acts.push(Act::CreateProject(NewProject {
                    name: name.trim().to_owned(),
                    root: root_path,
                    default_doc: doc,
                    as2: *class_as2,
                }));
                true
            }
            Dialog::Overwrite { path, ext, open } => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                ui.label(format!("Do you wish to overwrite the file \"{name}\"?"));
                let (yes, no) = ok_row(ui, "Yes", Some("No"), true);
                if yes {
                    match self.make_file(path, ext, *open, true) {
                        // Create File is finished too.
                        Ok(()) => {
                            self.under.pop();
                        }
                        Err(e) => self.message("Error creating file.", &e),
                    }
                }
                yes || no
            }
            Dialog::MissingRoot => {
                ui.set_max_width(380.0);
                ui.label(
                    "The root folder is missing, or has been changed. Would you like to select \
                     a new one?",
                );
                let (yes, no) = ok_row(ui, "Yes", Some("No"), true);
                if yes {
                    let was = self.current().map(|p| p.root.clone()).unwrap_or_default();
                    let near = was.ancestors().find(|d| d.is_dir());
                    self.acts.push(Act::Browse(
                        BrowseFor::MovedRoot,
                        ide_jsfl::files::Browse {
                            kind: ide_jsfl::files::BrowseKind::Folder,
                            title: "Select the project folder:".into(),
                        },
                        near.map_or_else(home_dir, Path::to_path_buf),
                    ));
                }
                yes || no
            }
            Dialog::OpenExisting(root, name) => {
                ui.label(format!(
                    "The project \"{name}\" already exists in this location. Do you wish to \
                     open this project?"
                ));
                let (yes, no) = ok_row(ui, "Yes", Some("No"), true);
                if yes {
                    let r = root.clone();
                    self.open_project(&r);
                }
                yes || no
            }
            Dialog::Rename(name) => {
                ui.horizontal(|ui| {
                    ui.label("New name:");
                    ui.text_edit_singleline(name);
                });
                let (ok, cancel) = ok_row(ui, "OK", Some("Cancel"), !name.trim().is_empty());
                if ok {
                    let cur = self.prefs.current.clone();
                    if let Some(p) = self.prefs.projects.iter_mut().find(|p| p.id == cur) {
                        p.name = name.trim().to_owned();
                        let root = p.root.clone();
                        if !self.no_save
                            && let Err(e) = project::rename_dot_project(&root, name.trim())
                        {
                            self.message("Error", &e);
                        }
                    }
                    self.save_prefs();
                }
                ok || cancel
            }
            Dialog::DeleteProject { contents } => {
                let (name, root) = self
                    .current()
                    .map(|p| (p.name.clone(), p.root.clone()))
                    .unwrap_or_default();
                ui.label(format!("Are you sure you want to delete '{name}'?"));
                ui.radio_value(
                    contents,
                    true,
                    format!("Also delete contents under '{}/'", root.display()),
                );
                ui.radio_value(contents, false, "Do not delete contents");
                let (yes, no) = delete_row(ui);
                if yes {
                    let cur = self.prefs.current.clone();
                    self.prefs.projects.retain(|p| p.id != cur);
                    self.save_prefs();
                    self.load_current();
                    if *contents && !self.no_save && std::fs::remove_dir_all(&root).is_err() {
                        self.message("Warning", "All the files could not be deleted.");
                    }
                }
                yes || no
            }
            Dialog::NewFile {
                dir,
                name,
                kind,
                open,
                error,
            } => {
                egui::Grid::new("new-file")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("File name:");
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .hint_text("<Untitled File>")
                                .desired_width(220.0),
                        );
                        ui.end_row();
                        ui.label("File type:");
                        egui::ComboBox::from_id_salt("new-file-type")
                            .selected_text(
                                kind.map_or("-- Select A File Type --", |k| FILE_TYPES[k].0),
                            )
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                for (i, (label, _)) in FILE_TYPES.iter().enumerate() {
                                    ui.selectable_value(kind, Some(i), *label);
                                }
                            });
                        ui.end_row();
                        ui.label("Location:");
                        ui.label(dir.display().to_string());
                        ui.end_row();
                    });
                ui.checkbox(open, "Open file after creation");
                if let Some(e) = error {
                    ui.colored_label(crate::theme::Palette::current().error, e.as_str());
                }
                let (ok, cancel) = ok_row(ui, "Create File", Some("Cancel"), kind.is_some());
                if cancel {
                    return true;
                }
                if !ok {
                    return false;
                }
                let Some(k) = *kind else { return false };
                let mut file = name.trim().to_owned();
                if file.is_empty() || file.contains(['/', '\\']) {
                    *error = Some("You need to input a valid file name.".into());
                    return false;
                }
                let ext = FILE_TYPES[k].1;
                if !file.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
                    file = format!("{file}.{ext}");
                }
                let path = dir.join(&file);
                if path.is_dir() {
                    *error = Some("You need to input a valid file name.".into());
                    return false;
                }
                *error = None;
                if path.exists() {
                    self.over(Dialog::Overwrite {
                        path,
                        ext,
                        open: *open,
                    });
                    return false;
                }
                if !dir.is_dir() {
                    *error =
                        Some("Enclosing folder path doesn't exist. Cannot create file.".into());
                    return false;
                }
                match self.make_file(&path, ext, *open, false) {
                    Ok(()) => true,
                    Err(e) => {
                        *error = Some(e);
                        false
                    }
                }
            }
            Dialog::NewFolder { dir, name, error } => {
                ui.horizontal(|ui| {
                    ui.label("Folder name:");
                    ui.add(egui::TextEdit::singleline(name).desired_width(200.0));
                });
                if let Some(e) = error {
                    ui.colored_label(crate::theme::Palette::current().error, e.as_str());
                }
                let (ok, cancel) =
                    ok_row(ui, "Create Folder", Some("Cancel"), !name.trim().is_empty());
                if cancel {
                    return true;
                }
                if !ok {
                    return false;
                }
                let n = name.trim();
                if n.contains(['/', '\\']) || n == "." || n == ".." {
                    *error = Some("You need to input a valid folder name.".into());
                    return false;
                }
                let path = dir.join(n);
                if path.exists() {
                    *error = Some(format!(
                        "The name '{n}' is already taken. Please choose a different name."
                    ));
                    return false;
                }
                if let Err(e) = std::fs::create_dir(&path) {
                    *error = Some(format!("Folder could not be created. {e}"));
                    return false;
                }
                self.expanded.insert(dir.clone());
                self.selected = Some(path);
                self.refresh();
                true
            }
            Dialog::NewClass {
                name,
                bound,
                use_selected,
                fill_ui,
                full_linkage,
                open,
                error,
            } => {
                ui.horizontal(|ui| {
                    ui.label("Class:");
                    ui.add(egui::TextEdit::singleline(name).desired_width(220.0));
                });
                ui.separator();
                ui.add_enabled(
                    has_doc,
                    egui::Checkbox::new(bound, "Bind class to library symbol"),
                );
                if !has_doc {
                    *bound = false;
                }
                ui.add_enabled_ui(*bound, |ui| {
                    ui.indent("bind", |ui| {
                        ui.radio_value(use_selected, false, "Create new library symbol");
                        ui.radio_value(use_selected, true, "Use selected library symbol");
                        ui.indent("fill", |ui| {
                            ui.add_enabled(
                                *use_selected,
                                egui::Checkbox::new(fill_ui, "Declare stage instances"),
                            );
                        });
                        let as2 = self.settings.as_ref().is_some_and(|(_, s)| s.as2());
                        ui.add_enabled(
                            as2,
                            egui::Checkbox::new(
                                full_linkage,
                                "Use qualified class name for linkage",
                            ),
                        );
                    });
                });
                ui.separator();
                ui.checkbox(open, "Open file after creation");
                if let Some(e) = error {
                    ui.colored_label(crate::theme::Palette::current().error, e.as_str());
                }
                let (ok, cancel) =
                    ok_row(ui, "Create Class", Some("Cancel"), !name.trim().is_empty());
                if cancel {
                    return true;
                }
                if !ok {
                    return false;
                }
                if !project::valid_class_name(name) {
                    *error = Some("Please enter a unique class name.".into());
                    return false;
                }
                let Some((root, s)) = &self.settings else {
                    return true;
                };
                let as2 = s.as2();
                let classpath = if as2 {
                    &self.prefs.as2_classpath
                } else {
                    &self.prefs.as3_classpath
                };
                let folder = project::classes_folder(root, classpath);
                if !folder.is_dir() {
                    *error = Some(
                        "Default class folder not found. Please update where you save your \
                         classes in Project Properties -> Classes tab."
                            .into(),
                    );
                    return false;
                }
                let class = NewClass {
                    qualified: name.trim().to_owned(),
                    as2,
                    bound: *bound,
                    base_class: None,
                    full_linkage: *full_linkage,
                    fill_ui: *fill_ui && *use_selected,
                    instances: Vec::new(),
                };
                let file = folder.join(class.rel_file());
                if file.exists() {
                    *error = Some("Please enter a unique class name.".into());
                    return false;
                }
                let (key, rel) = match (as2, *bound) {
                    (false, false) => ("classTemplate", project::AS3_CLASS),
                    (false, true) => ("boundTemplate", project::AS3_BOUND),
                    (true, false) => ("classTemplate", project::AS2_CLASS),
                    (true, true) => ("boundTemplate", project::AS2_BOUND),
                };
                let config = crate::spelling::config_dir();
                let template = project::template_text(s.get(key), rel, config.as_deref());
                self.acts.push(Act::CreateClass(ClassRequest {
                    class,
                    file,
                    template,
                    use_selected: *use_selected,
                    open: *open,
                }));
                true
            }
            Dialog::Properties {
                tab,
                as2,
                classpath,
                class_template,
                bound_template,
                locations,
                selected_location,
                flex_sdk,
                paths,
                path_tab,
                selected_path,
            } => {
                // Paths is ActionScript 3.0's only.
                let tabs: &[&str] = if *as2 {
                    &["Classes", "Locations"]
                } else {
                    &["Classes", "Locations", "Paths"]
                };
                if *tab >= tabs.len() {
                    *tab = 0;
                }
                ui.horizontal(|ui| {
                    for (i, t) in tabs.iter().enumerate() {
                        ui.selectable_value(tab, i, *t);
                    }
                });
                ui.separator();
                ui.set_min_width(380.0);
                if *tab == 0 {
                    ui.label("ActionScript version:");
                    let was = *as2;
                    egui::ComboBox::from_id_salt("props-as")
                        .selected_text(if *as2 { as_label(2) } else { as_label(3) })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(as2, false, as_label(3));
                            ui.selectable_value(as2, true, as_label(2));
                        });
                    if was != *as2 {
                        let mut t = Settings::new("0", *as2);
                        t.set_as2(*as2);
                        *class_template = t.get("classTemplate").to_owned();
                        *bound_template = t.get("boundTemplate").to_owned();
                        *classpath = if *as2 {
                            self.prefs.as2_classpath.clone()
                        } else {
                            self.prefs.as3_classpath.clone()
                        };
                    }
                    ui.add_space(4.0);
                    for (label, value, what) in [
                        (
                            "Save classes in:",
                            &mut *classpath,
                            BrowseFor::ClassesFolder,
                        ),
                        (
                            "Class template:",
                            &mut *class_template,
                            BrowseFor::Template(false),
                        ),
                        (
                            "Class template for a symbol class:",
                            &mut *bound_template,
                            BrowseFor::Template(true),
                        ),
                    ] {
                        ui.label(label);
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(value).desired_width(330.0));
                            if ui.button("…").on_hover_text("Browse").clicked() {
                                let kind = if what == BrowseFor::ClassesFolder {
                                    ide_jsfl::files::BrowseKind::Folder
                                } else {
                                    ide_jsfl::files::BrowseKind::Open
                                };
                                let title = if what == BrowseFor::ClassesFolder {
                                    "Find a new location to store your classes."
                                } else {
                                    "Browse for a new template file."
                                };
                                self.acts.push(Act::Browse(
                                    what,
                                    ide_jsfl::files::Browse {
                                        kind,
                                        title: title.into(),
                                    },
                                    self.root().unwrap_or_else(home_dir),
                                ));
                            }
                        });
                    }
                } else if *tab == 2 {
                    self.paths_tab(ui, flex_sdk, paths, path_tab, selected_path);
                } else {
                    ui.label(
                        "Specify additional source folders outside of the root project folder",
                    );
                    ui.label("Locations:");
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_min_height(100.0);
                        ui.set_min_width(340.0);
                        for (i, l) in locations.iter().enumerate() {
                            if ui
                                .selectable_label(*selected_location == Some(i), l.as_str())
                                .clicked()
                            {
                                *selected_location = Some(i);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Add").on_hover_text("Add a location").clicked() {
                            self.acts.push(Act::Browse(
                                BrowseFor::Location,
                                ide_jsfl::files::Browse {
                                    kind: ide_jsfl::files::BrowseKind::Folder,
                                    title: "Browse for a new location.".into(),
                                },
                                home_dir(),
                            ));
                        }
                        if ui
                            .add_enabled(selected_location.is_some(), egui::Button::new("Remove"))
                            .on_hover_text("Remove selected location")
                            .clicked()
                            && let Some(i) = selected_location.take()
                            && i < locations.len()
                        {
                            locations.remove(i);
                        }
                    });
                }
                ui.separator();
                let (mut finished, mut ok) = (false, false);
                ui.horizontal(|ui| {
                    if ui.button("Reset To Defaults").clicked() {
                        let t = Settings::new("0", *as2);
                        *class_template = t.get("classTemplate").to_owned();
                        *bound_template = t.get("boundTemplate").to_owned();
                        classpath.clear();
                        locations.clear();
                        flex_sdk.clear();
                        for l in paths.iter_mut() {
                            l.clear();
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").cancel_clicked() {
                            finished = true;
                        }
                        if ui.button("OK").ok_clicked() {
                            finished = true;
                            ok = true;
                        }
                    });
                });
                if ok {
                    self.apply_properties(d);
                }
                finished
            }
            Dialog::PanelPrefs {
                prefs,
                filters,
                hide,
            } => {
                ui.set_min_width(360.0);
                ui.checkbox(&mut prefs.show_hidden_files, "Show hidden files");
                ui.checkbox(&mut prefs.show_recent_files, "Show recent files");
                ui.checkbox(&mut prefs.show_classes_folder, "Show classes folder");
                ui.add_space(4.0);
                ui.label("Change default filters");
                ui.add(egui::TextEdit::singleline(filters).desired_width(340.0));
                ui.label("Hide files or folders beginning with:");
                ui.add(egui::TextEdit::singleline(hide).desired_width(340.0));
                ui.separator();
                let mut finished = false;
                ui.horizontal(|ui| {
                    if ui.button("Reset To Defaults").clicked() {
                        let projects = std::mem::take(&mut prefs.projects);
                        let current = prefs.current.clone();
                        **prefs = PanelPrefs {
                            projects,
                            current,
                            ..PanelPrefs::default()
                        };
                        *filters = prefs.default_filters.join(", ");
                        *hide = prefs.hide_filters.join(", ");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").cancel_clicked() {
                            finished = true;
                        }
                        if ui.button("OK").ok_clicked() {
                            finished = true;
                            let split = |s: &str| -> Vec<String> {
                                s.split([',', ' ', ';'])
                                    .map(|t| {
                                        t.trim().trim_start_matches("*.").trim_start_matches('.')
                                    })
                                    .filter(|t| !t.is_empty())
                                    .map(str::to_owned)
                                    .collect()
                            };
                            let mut p = (**prefs).clone();
                            p.default_filters = split(filters);
                            p.hide_filters = hide
                                .split([',', ';'])
                                .map(str::trim)
                                .filter(|t| !t.is_empty())
                                .map(str::to_owned)
                                .collect();
                            // The project list may have changed meanwhile.
                            p.projects = self.prefs.projects.clone();
                            p.current = self.prefs.current.clone();
                            self.prefs = p;
                            self.save_prefs();
                            self.refresh();
                        }
                    });
                });
                finished
            }
            Dialog::ConfirmDelete(path) => {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                ui.label(format!(
                    "Are you sure you want to delete '{name}' from the file system?"
                ));
                let (yes, no) = delete_row(ui);
                if yes {
                    let r = if path.is_dir() {
                        std::fs::remove_dir_all(&*path)
                    } else {
                        std::fs::remove_file(&*path)
                    };
                    if r.is_err() {
                        self.message(
                            "Error Deleting File or Folder",
                            &format!(
                                "Cannot delete '{name}'. Close any programs that might be using \
                                 '{name}' and try again."
                            ),
                        );
                    } else {
                        if self.pinned.as_deref() == Some(path.as_path()) {
                            self.pinned = None;
                        }
                        self.selected = None;
                        self.forget(path);
                        self.refresh();
                    }
                }
                yes || no
            }
            Dialog::FileProps(path) => {
                let meta = std::fs::metadata(&*path).ok();
                let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
                egui::Grid::new("file-props")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("File name:");
                        ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                        ui.end_row();
                        ui.label("File type:");
                        ui.label(if is_dir {
                            "Folder".to_owned()
                        } else {
                            file_type_name(path)
                        });
                        ui.end_row();
                        ui.label("Location:");
                        ui.label(
                            path.parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default(),
                        );
                        ui.end_row();
                        ui.label("Size:");
                        ui.label(if is_dir {
                            let (n, bytes) = folder_size(path);
                            format!("({}) {n} files", size_text(bytes))
                        } else {
                            size_text(meta.as_ref().map_or(0, std::fs::Metadata::len))
                        });
                        ui.end_row();
                        for (label, t) in [
                            ("Created:", meta.as_ref().and_then(|m| m.created().ok())),
                            ("Modified:", meta.as_ref().and_then(|m| m.modified().ok())),
                        ] {
                            ui.label(label);
                            ui.label(t.map(date_text).unwrap_or_default());
                            ui.end_row();
                        }
                        ui.label("Attributes:");
                        ui.horizontal(|ui| {
                            let mut ro = meta.as_ref().is_some_and(|m| m.permissions().readonly());
                            let mut hidden = path
                                .file_name()
                                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
                            ui.add_enabled(false, egui::Checkbox::new(&mut ro, "Read only"));
                            ui.add_enabled(false, egui::Checkbox::new(&mut hidden, "Hidden"));
                        });
                        ui.end_row();
                    });
                ok_row(ui, "OK", None, true).0
            }
        }
    }

    /// Create File: an FLA by the app, another file empty; selected in the tree.
    fn make_file(
        &mut self,
        path: &Path,
        ext: &str,
        open: bool,
        overwrite: bool,
    ) -> Result<(), String> {
        if ext == "fla" {
            let as2 = self.settings.as_ref().is_some_and(|(_, s)| s.as2());
            self.acts.push(Act::CreateFla {
                path: path.to_path_buf(),
                as2,
                open,
                overwrite,
            });
        } else {
            crate::write_file(path, "")
                .map_err(|e| format!("The file could not be created. {e}"))?;
            if open {
                self.acts.push(Act::Open(path.to_path_buf()));
            }
        }
        self.touched(path);
        if let Some(dir) = path.parent() {
            self.expanded.insert(dir.to_path_buf());
        }
        self.selected = Some(path.to_path_buf());
        self.refresh();
        Ok(())
    }

    /// A deleted file or folder leaves the publish list, the recent files and the default.
    fn forget(&mut self, path: &Path) {
        if let Some((root, s)) = &mut self.settings {
            let rel = project::stored_path(root, path);
            let gone = |r: &String| *r == rel || r.starts_with(&format!("{rel}/"));
            let mut list = s.publish_list();
            list.retain(|r| !gone(r));
            s.set_publish_list(&list);
            let mut recent = s.recent_files();
            recent.retain(|r| !gone(r));
            s.set_recent_files(&recent);
            if s.default_doc().is_some_and(|d| gone(&d.to_owned())) {
                s.set_default_doc(None);
            }
            self.save_settings();
        }
    }
}

struct Row {
    resp: egui::Response,
    toggled: bool,
    clicked: bool,
    double: bool,
    checked: bool,
}

fn toggle(set: &mut HashSet<PathBuf>, p: &Path) {
    if !set.remove(p) {
        set.insert(p.to_path_buf());
    }
}

/// Yes and No under a question about deleting files: Escape is No, and Enter, easily pressed
/// by mistake, nothing.
fn delete_row(ui: &mut egui::Ui) -> (bool, bool) {
    let mut r = (false, false);
    ui.add_space(6.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        r.1 = ui.button("No").cancel_clicked();
        r.0 = ui.button("Yes").clicked();
    });
    r
}

/// The OK-type button (`ok`, enabled when `enabled`) and an optional Cancel-type one at the
/// right: which was chosen, by a click or with Enter or Escape.
fn ok_row(ui: &mut egui::Ui, ok: &str, cancel: Option<&str>, enabled: bool) -> (bool, bool) {
    let mut r = (false, false);
    ui.add_space(6.0);
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if let Some(c) = cancel {
                r.1 = ui.button(c).cancel_clicked();
            }
            let b = ui.add_enabled(enabled, egui::Button::new(ok));
            r.0 = if cancel.is_some() {
                b.ok_clicked()
            } else {
                b.only_clicked()
            };
        },
    );
    r
}

fn as_label(v: u8) -> &'static str {
    match v {
        1 => "ActionScript 1.0",
        2 => "ActionScript 2.0",
        _ => "ActionScript 3.0",
    }
}

/// "Open In Finder" / "Open Enclosing Folder in Explorer" in the platform's words.
fn reveal_label(enclosing: bool) -> &'static str {
    let mac = cfg!(target_os = "macos");
    let win = cfg!(target_os = "windows");
    match (enclosing, mac, win) {
        (false, true, _) => "Open In Finder",
        (false, _, true) => "Open In Explorer",
        (false, _, _) => "Open In File Manager",
        (true, true, _) => "Open Enclosing Folder in Finder",
        (true, _, true) => "Open Enclosing Folder in Explorer",
        (true, _, _) => "Open Enclosing Folder in File Manager",
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn file_type_name(p: &Path) -> String {
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "fla" => "FLA Document".into(),
        "as" => "Actionscript File".into(),
        "jsfl" => "JSFL File".into(),
        "xml" => "XML File".into(),
        "txt" => "Text File".into(),
        "swc" => "SWC Component".into(),
        "" => "File".into(),
        e => format!("{} File", e.to_ascii_uppercase()),
    }
}

fn folder_size(p: &Path) -> (usize, u64) {
    let mut n = 0;
    let mut bytes = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                let (a, b) = folder_size(&path);
                n += a;
                bytes += b;
            } else {
                n += 1;
                bytes += e.metadata().map_or(0, |m| m.len());
            }
        }
    }
    (n, bytes)
}

fn size_text(b: u64) -> String {
    if b < 1024 {
        format!("{b} bytes")
    } else if b < 1024 * 1024 {
        format!("{:.2} KB", b as f64 / 1024.0)
    } else {
        format!("{:.2} MB", b as f64 / (1024.0 * 1024.0))
    }
}

fn date_text(t: std::time::SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    dt.format("%Y-%m-%d %H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("splashcraft-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn panel() -> ProjectPanel {
        ProjectPanel {
            loaded: true,
            no_save: true,
            ..Default::default()
        }
    }

    #[test]
    fn quick_project_makes_the_files() {
        let d = tmp("quick");
        let fla = d.join("game.fla");
        std::fs::write(&fla, b"x").unwrap();
        // no_save: the user's settings folder is left alone (the project files are written).
        let mut p = panel();
        p.quick_project(Some(&fla));
        assert_eq!(p.prefs.projects.len(), 1);
        let cur = p.current().unwrap().clone();
        assert_eq!(cur.name, "game");
        assert_eq!(cur.root, d);
        let s = project::load_settings(&d).unwrap();
        assert_eq!(s.default_doc(), Some("game.fla"));
        assert_eq!(s.publish_list(), vec!["game.fla".to_owned()]);
        assert!(d.join(".project").is_file());
        assert!(p.is_default(&fla));
        assert!(p.in_publish_list(&fla));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Project Properties ▸ Paths: Source and Library into `.actionScriptProperties` as legacy 5.5
    /// writes them; Flex SDK and External Library kept in the settings; read back when the dialog
    /// opens again.
    #[test]
    fn paths_tab_saves_as_legacy() {
        let d = tmp("paths");
        project::write_project_files(&d, "P", "1", false, Some("main.fla")).unwrap();
        let mut p = panel();
        p.prefs.projects.push(ProjectRef {
            id: "1".into(),
            name: "P".into(),
            root: d.clone(),
        });
        p.prefs.current = "1".into();
        p.load_current();
        p.open_properties();
        let mut dlg = p.dialog.take().unwrap();
        if let Dialog::Properties {
            paths, flex_sdk, ..
        } = &mut dlg
        {
            *paths = [
                vec!["src".into(), " ".into()],
                vec!["libs".into()],
                vec!["ext".into()],
            ];
            *flex_sdk = "/opt/flexsdk".into();
        }
        p.apply_properties(&dlg);
        let asp = std::fs::read_to_string(d.join(".actionScriptProperties")).unwrap();
        assert_eq!(
            project::build_paths(&asp),
            (vec!["src".to_owned()], vec!["libs".to_owned()])
        );
        // (no_save: the settings stay in memory.)
        let s = &p.settings.as_ref().unwrap().1;
        assert_eq!(s.get(project::FLEX_SDK_KEY), "/opt/flexsdk");
        assert_eq!(s.get(project::EXTERNAL_LIBRARY_KEY), "ext");
        p.open_properties();
        let Some(Dialog::Properties {
            paths, flex_sdk, ..
        }) = &p.dialog
        else {
            panic!()
        };
        assert_eq!(paths[0], vec!["src".to_owned()]);
        assert_eq!(paths[2], vec!["ext".to_owned()]);
        assert_eq!(flex_sdk, "/opt/flexsdk");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A project `P` at `d`, current in the panel.
    fn project_at(d: &Path) -> ProjectPanel {
        let mut p = panel();
        p.prefs.projects.push(ProjectRef {
            id: "1".into(),
            name: "P".into(),
            root: d.to_path_buf(),
        });
        p.prefs.current = "1".into();
        p.load_current();
        p
    }

    /// Frames of the dialogs, with `key` pressed in the first. What they asked for.
    fn press(p: &mut ProjectPanel, ctx: &egui::Context, key: Option<egui::Key>) -> Vec<Act> {
        let mut acts = Vec::new();
        for k in [None, key, None] {
            let events = k
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                })
                .into_iter()
                .collect();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut o = ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                crate::modal::suspend(&ctx, false);
                acts.extend(p.dialogs(&ctx, false));
            });
            o.textures_delta.clear();
        }
        acts
    }

    /// Another editor's files stay: Quick Project writes only what isn't there, Rename
    /// changes the project's name and nothing else.
    #[test]
    fn another_editors_files_are_kept() {
        let d = tmp("eclipse");
        let theirs = "<?xml version=\"1.0\"?>\n<projectDescription>\n\t<!-- <name>no</name> -->\n\t<comment>mine</comment>\n\t<buildSpec><buildCommand><name>builder</name></buildCommand></buildSpec>\n\t<name>Old &amp; New</name>\n\t<natures><nature>their.nature</nature></natures>\n</projectDescription>\n";
        std::fs::write(d.join(".project"), theirs).unwrap();
        std::fs::write(d.join(".actionScriptProperties"), "theirs").unwrap();
        std::fs::create_dir_all(d.join(".settings")).unwrap();
        let fla = d.join("game.fla");
        std::fs::write(&fla, b"x").unwrap();
        let mut p = panel();
        p.quick_project(Some(&fla));
        let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap();
        assert_eq!(read(".project"), theirs);
        assert_eq!(read(".actionScriptProperties"), "theirs");
        assert!(project::load_settings(&d).is_some());
        project::rename_dot_project(&d, "A <B>").unwrap();
        assert_eq!(
            read(".project"),
            theirs.replace("Old &amp; New", "A &lt;B&gt;")
        );
        // Settings lines that aren't the panel's.
        let f = d.join(project::SETTINGS_FILE);
        std::fs::write(&f, read(project::SETTINGS_FILE) + "other/key=1\n").unwrap();
        let s = project::load_settings(&d).unwrap();
        project::save_settings(&d, &s).unwrap();
        project::save_settings(&d, &s).unwrap();
        assert_eq!(
            read(project::SETTINGS_FILE).matches("other/key=1").count(),
            1
        );
        assert_eq!(project::load_settings(&d).unwrap(), s);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// An invalid choice's message goes back to Project Properties; Create File's overwrite
    /// question has a Yes; Enter and Escape answer, but Enter never deletes.
    #[test]
    fn messages_return_to_their_dialog() {
        use egui::Key;
        let d = tmp("dialogs");
        project::write_project_files(&d, "P", "1", false, Some("main.fla")).unwrap();
        let mut p = project_at(&d);
        let ctx = egui::Context::default();
        p.open_properties();
        press(&mut p, &ctx, None);
        p.browsed(BrowseFor::Template(false), Path::new("/x/picture.png"));
        assert!(matches!(p.dialog, Some(Dialog::Message { .. })));
        press(&mut p, &ctx, Some(Key::Enter));
        assert!(matches!(p.dialog, Some(Dialog::Properties { .. })));
        press(&mut p, &ctx, Some(Key::Escape));
        assert_eq!(p.dialog, None);
        // Over a file that is there.
        let file = d.join("notes.txt");
        std::fs::write(&file, "keep").unwrap();
        let new_file = |name: &str, k: usize| Dialog::NewFile {
            dir: d.clone(),
            name: name.into(),
            kind: Some(k),
            open: false,
            error: None,
        };
        p.dialog = Some(new_file("notes", 4));
        press(&mut p, &ctx, Some(Key::Enter));
        assert!(matches!(p.dialog, Some(Dialog::Overwrite { .. })));
        press(&mut p, &ctx, Some(Key::Escape));
        assert!(matches!(p.dialog, Some(Dialog::NewFile { .. })));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
        press(&mut p, &ctx, Some(Key::Enter));
        press(&mut p, &ctx, Some(Key::Enter));
        assert_eq!((&p.dialog, p.under.len()), (&None, 0));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
        std::fs::write(d.join("main.fla"), "x").unwrap();
        p.dialog = Some(new_file("main", 0));
        press(&mut p, &ctx, Some(Key::Enter));
        let acts = press(&mut p, &ctx, Some(Key::Enter));
        assert!(
            matches!(
                &acts[..],
                [Act::CreateFla {
                    overwrite: true,
                    ..
                }]
            ),
            "{acts:?}"
        );
        // Deleting.
        p.dialog = Some(Dialog::ConfirmDelete(file.clone()));
        press(&mut p, &ctx, Some(Key::Enter));
        assert!(file.exists() && p.dialog.is_some());
        press(&mut p, &ctx, Some(Key::Escape));
        assert!(file.exists() && p.dialog.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A root that was moved is chosen again; FLAs of a Location can be published and be the
    /// default; the classes folder has a row of its own.
    #[test]
    fn moved_root_locations_and_classes() {
        let d = tmp("moved");
        let (old, new, loc) = (d.join("old"), d.join("new"), d.join("loc"));
        project::write_project_files(&old, "P", "1", false, Some("main.fla")).unwrap();
        std::fs::rename(&old, &new).unwrap();
        std::fs::create_dir_all(&loc).unwrap();
        let mut p = project_at(&old);
        assert_eq!(p.dialog, Some(Dialog::MissingRoot));
        let ctx = egui::Context::default();
        let acts = press(&mut p, &ctx, Some(egui::Key::Enter));
        assert!(
            matches!(&acts[..], [Act::Browse(BrowseFor::MovedRoot, _, at)] if *at == d),
            "{acts:?}"
        );
        p.browsed(BrowseFor::MovedRoot, &new);
        assert_eq!(p.root(), Some(new.clone()));
        assert_eq!(p.default_doc(), Some(new.join("main.fla")));
        let far = loc.join("far.fla");
        p.set_default(&far);
        p.touched(&far);
        assert!(p.is_default(&far) && p.in_publish_list(&far));
        assert_eq!(p.default_doc(), Some(far.clone()));
        p.toggle_publish(&far);
        assert!(!p.in_publish_list(&far));
        p.forget(&far);
        assert_eq!(p.default_doc(), None);
        std::fs::create_dir_all(new.join("src/pkg")).unwrap();
        let names = |p: &mut ProjectPanel| -> Vec<String> {
            p.refresh();
            p.listing(&new).into_iter().map(|e| e.name).collect()
        };
        assert!(p.classes_folder().is_none());
        assert!(names(&mut p).contains(&"src".to_owned()));
        p.prefs.as3_classpath = "src".into();
        assert_eq!(p.classes_folder(), Some(new.join("src")));
        assert!(!names(&mut p).contains(&"src".to_owned()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn publish_list_and_forget() {
        let d = tmp("publist");
        project::write_project_files(&d, "P", "1", false, Some("main.fla")).unwrap();
        let mut p = panel();
        p.prefs.projects.push(ProjectRef {
            id: "1".into(),
            name: "P".into(),
            root: d.clone(),
        });
        p.prefs.current = "1".into();
        p.load_current();
        let other = d.join("other.fla");
        p.toggle_publish(&other);
        assert!(p.in_publish_list(&other));
        p.set_default(&other);
        assert!(p.is_default(&other));
        p.forget(&other);
        assert!(!p.in_publish_list(&other));
        assert_eq!(p.default_doc(), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
