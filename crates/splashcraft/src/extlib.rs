//! Libraries from other documents: File ▸ Import ▸ Open External Library (Ctrl+Shift+O), Window ▸
//! Common Libraries (legacy 5.5's Buttons, Classes and Sounds), and the Components panel (Window ▸
//! Components, Ctrl+F7). Their items are copied into the document with everything they use
//! (`ide_command::library::import`).
//!
//! Common libraries and components are legacy 5.5's files: SplashCraft ships none. It reads them
//! from its settings folder, where a user with legacy 5.5 can copy them: `Libraries/*.fla` (from
//! legacy 5.5's `Configuration/Libraries`) and `Components/*.fla` (from
//! `Configuration/Components`). Legacy 5.5 ships some as binary FLAs, which are read as well.

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_model::Document;
use std::path::PathBuf;

/// A document's ActionScript version (3 unless its publish settings say otherwise).
pub fn as_version(doc: &Document) -> u32 {
    let mut v = 3;
    if let Some(x) = &doc.publish_settings {
        x.root.walk(&mut |e| {
            if e.name == "ActionScriptVersion"
                && let Ok(n) = e.text().trim().parse()
            {
                v = n;
            }
        });
    }
    v
}

/// A folder in SplashCraft's settings folder.
pub fn settings_dir(name: &str) -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join(name))
}

/// The `.fla` files in `dir`, by name (stem), sorted.
pub fn flas(dir: &std::path::Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")))
                .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Loads a library document.
pub fn load(path: &std::path::Path) -> Result<Document, String> {
    crate::session::load_path(path)
}

/// Where a library item comes from: an external library window (by index), or another open
/// document (by its window group id), chosen in the Library panel's document menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    External(usize),
    Document(u64),
}

/// A library item dragged out of another document's library (an external library window or
/// the Library panel showing another document): dropped on the stage, it is copied in and
/// placed there.
#[derive(Debug, Clone, PartialEq)]
pub struct LibDrag {
    pub from: Source,
    /// The item under the pointer, placed on a stage it is dropped on.
    pub name: String,
    /// Every item dragged: copied into a library they are dropped on.
    pub names: Vec<String>,
}

/// What a library window or the Components panel asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum LibAct {
    /// Copy items of another library into the document's library.
    ToLibrary { from: Source, names: Vec<String> },
    /// Copy an item and place an instance on the stage: centred at `at` (stage pixels, where
    /// it was dropped), else at the stage's centre.
    /// Items `names` of another library placed on the stage (several dragged together go at one
    /// point, centred there together).
    ToStage {
        from: Source,
        names: Vec<String>,
        at: Option<(f64, f64)>,
    },
    /// Place component `name` of components document `group`.
    Component { group: String, name: String },
    /// Place the ActionScript 2.0 V2 component in this SWC.
    V2Component(PathBuf),
    /// Place the ActionScript 3.0 component in this SWC (FLVPlayback).
    As3Component(PathBuf),
}

/// A library shown read-only (an external library, or another document's in the Library
/// panel): the selected item.
#[derive(Default)]
pub struct TreeView {
    pub selected: Option<String>,
}

/// A library's items, name and kind: symbols, bitmaps, sounds and the like, components.
fn items(doc: &Document) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = doc
        .symbols
        .values()
        .filter_map(|f| {
            let kind = match f.item.symbol_type.as_deref() {
                Some("button") => "Button",
                Some("graphic") => "Graphic",
                _ => "Movie Clip",
            };
            Some((f.item.name.clone()?, kind))
        })
        .collect();
    for m in doc.dom.media.iter().flat_map(|l| l.iter()) {
        let kind = match m.kind.as_str() {
            "DOMBitmapItem" => "Bitmap",
            "DOMSoundItem" => "Sound",
            "DOMVideoItem" => "Video",
            "DOMCompiledClipItem" => "Compiled Clip",
            _ => "Media",
        };
        out.extend(m.name.clone().map(|n| (n, kind)));
    }
    for c in ide_command::library::components(doc) {
        out.push((c, "Component"));
    }
    out
}

/// A folder of a read-only library tree: sub-folders and items by name.
#[derive(Default)]
struct Folder {
    entries: std::collections::BTreeMap<String, (Option<&'static str>, Folder)>,
}

/// A read-only library as legacy 5.5 shows an external one: "N items" (folders count), then the
/// folder tree, folders and items sorted together by name. Items drag onto the stage (`LibDrag`); a
/// double-click places one at the stage's centre.
pub fn tree(
    ui: &mut egui::Ui,
    doc: &Document,
    view: &mut TreeView,
    from: Source,
) -> Option<LibAct> {
    let all = items(doc);
    let folders: Vec<String> = doc
        .dom
        .folders
        .iter()
        .flat_map(|l| l.iter())
        .filter_map(|f| f.name.clone())
        .collect();
    let mut root = Folder::default();
    let key = |n: &str| (n.to_lowercase(), n.to_owned());
    for f in &folders {
        let mut node = &mut root;
        for part in f.split('/') {
            node = &mut node
                .entries
                .entry(format!("{}\0{}", key(part).0, part))
                .or_insert((None, Folder::default()))
                .1;
        }
    }
    for (name, kind) in &all {
        let mut node = &mut root;
        let parts: Vec<&str> = name.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            node = &mut node
                .entries
                .entry(format!("{}\0{}", key(part).0, part))
                .or_insert((None, Folder::default()))
                .1;
        }
        let leaf = parts[parts.len() - 1];
        node.entries.insert(
            format!("{}\0{}", key(leaf).0, leaf),
            (Some(*kind), Folder::default()),
        );
    }
    ui.label(crate::library::count_label(all.len() + folders.len()));
    ui.separator();
    let mut out = None;
    fn show(
        ui: &mut egui::Ui,
        node: &Folder,
        prefix: &str,
        view: &mut TreeView,
        from: Source,
        out: &mut Option<LibAct>,
    ) {
        for (k, (kind, child)) in &node.entries {
            let leaf = k.split_once('\0').map_or(k.as_str(), |(_, b)| b);
            let path = if prefix.is_empty() {
                leaf.to_owned()
            } else {
                format!("{prefix}/{leaf}")
            };
            let Some(kind) = kind else {
                let id = egui::Id::new(("read-only library folder", from_key(from), path.clone()));
                egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    false,
                )
                .show_header(ui, |ui| {
                    crate::icons::glyph(ui, crate::icons::Icon::LibFolder, "Folder");
                    ui.label(leaf);
                })
                .body(|ui| show(ui, child, &path, view, from, out));
                continue;
            };
            let r = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    crate::icons::glyph(ui, crate::library::icon(kind), kind);
                    ui.selectable_label(view.selected.as_deref() == Some(path.as_str()), leaf)
                })
                .inner
                .interact(egui::Sense::drag())
                .on_hover_text(*kind);
            if *kind != "Component" {
                r.dnd_set_drag_payload(LibDrag {
                    from,
                    name: path.clone(),
                    names: vec![path.clone()],
                });
            }
            if r.clicked() || r.drag_started() {
                view.selected = Some(path.clone());
            }
            if r.double_clicked() {
                *out = Some(LibAct::ToStage {
                    from,
                    names: vec![path.clone()],
                    at: None,
                });
            }
        }
    }
    fn from_key(f: Source) -> (u8, u64) {
        match f {
            Source::External(k) => (0, k as u64),
            Source::Document(d) => (1, d),
        }
    }
    egui::ScrollArea::vertical()
        .id_salt(("read-only library", from_key(from)))
        .max_height(ui.available_height() - 34.0)
        .auto_shrink([false, false])
        .show(ui, |ui| show(ui, &root, "", view, from, &mut out));
    out
}

/// An external library (File ▸ Import ▸ Open External Library): another document's library in
/// a floating window, read-only.
pub struct ExternalLibrary {
    pub title: String,
    pub doc: Document,
    view: TreeView,
    open: bool,
}

impl ExternalLibrary {
    pub fn new(title: String, doc: Document) -> Self {
        Self {
            title,
            doc,
            view: TreeView::default(),
            open: true,
        }
    }
}

/// Draws the open external libraries; returns what was asked for. Closed ones go.
pub fn windows(ctx: &egui::Context, libs: &mut Vec<ExternalLibrary>) -> Option<LibAct> {
    let mut out = None;
    for (k, lib) in libs.iter_mut().enumerate() {
        let mut open = lib.open;
        egui::Window::new(format!("Library - {}", lib.title))
            .id(egui::Id::new(("external-library", k, lib.title.clone())))
            .open(&mut open)
            .default_size([260.0, 360.0])
            .show(ctx, |ui| {
                let from = Source::External(k);
                if let Some(a) = tree(ui, &lib.doc, &mut lib.view, from) {
                    out = Some(a);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let sel = lib.view.selected.clone();
                    if ui
                        .add_enabled(sel.is_some(), egui::Button::new("Add to Library"))
                        .clicked()
                        && let Some(n) = &sel
                    {
                        out = Some(LibAct::ToLibrary {
                            from,
                            names: vec![n.clone()],
                        });
                    }
                    if ui
                        .add_enabled(sel.is_some(), egui::Button::new("Add to Stage"))
                        .clicked()
                        && let Some(n) = sel
                    {
                        out = Some(LibAct::ToStage {
                            from,
                            names: vec![n],
                            at: None,
                        });
                    }
                });
            });
        lib.open = open;
    }
    libs.retain(|l| l.open);
    out
}

/// A Library panel's document menu (legacy 5.5's): the open documents, by window group id and name,
/// `cur` checked. Returns another one picked.
pub fn doc_chooser(
    ui: &mut egui::Ui,
    docs: &[(u64, String)],
    cur: u64,
    salt: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
) -> Option<u64> {
    let text = docs
        .iter()
        .find(|(d, _)| *d == cur)
        .map_or_else(String::new, |(_, n)| n.clone());
    let mut picked = None;
    egui::ComboBox::from_id_salt(salt)
        .width(width.max(40.0))
        .selected_text(text)
        .show_ui(ui, |ui| {
            for (d, n) in docs {
                if ui.selectable_label(*d == cur, n).clicked() && *d != cur {
                    picked = Some(*d);
                }
            }
        });
    picked
}

/// A paste waiting on Resolve Library Conflict: the elements, and Paste in Center's point.
pub type PasteAsk = (Vec<ide_model::PageElement>, Option<(f64, f64)>);

/// Items brought in from another library that this one has with other contents: legacy 5.5's
/// Resolve Library Conflict dialog asks what to do.
pub struct ConflictAsk {
    pub src: Document,
    pub names: Vec<String>,
    /// Placing on the stage too: where (None: the stage's centre).
    pub stage: Option<Option<(f64, f64)>>,
    /// A paste from another document: its elements and Paste in Center's point.
    pub paste: Option<PasteAsk>,
    pub how: ide_command::library::Conflict,
    /// Paste Layers (`true`) or Paste Frames from another document.
    pub timeline: Option<bool>,
}

impl ConflictAsk {
    pub fn new(src: Document) -> Self {
        Self {
            src,
            names: Vec::new(),
            stage: None,
            paste: None,
            how: Default::default(),
            timeline: None,
        }
    }
}

/// The Resolve Library Conflict dialog: Some(true) on OK, Some(false) on Cancel.
pub fn conflict_dialog(ctx: &egui::Context, ask: &mut ConflictAsk) -> Option<bool> {
    conflict_window(ctx, &mut ask.how, true)
}

/// The same for `how` alone; a move in the library itself has no folder for duplicates.
pub fn conflict_window(
    ctx: &egui::Context,
    how: &mut ide_command::library::Conflict,
    folder: bool,
) -> Option<bool> {
    use ide_command::library::Conflict;
    let mut answer = None;
    egui::Window::new("Resolve Library Conflict")
        .id(egui::Id::new("resolve library conflict"))
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show_modal(ctx, |ui| {
            ui.label("One or more library items already exist in the document:");
            for (v, l) in [
                (Conflict::Keep, "Don't replace existing items"),
                (Conflict::Replace, "Replace existing items"),
                (Conflict::Folder, "Put duplicate items into a folder"),
            ] {
                if folder || v != Conflict::Folder {
                    ui.radio_value(how, v, l);
                }
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("    OK    ").ok_clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").cancel_clicked() {
                    answer = Some(false);
                }
            });
        });
    answer
}

/// The Components panel's state: the component documents found, loaded when first shown.
#[derive(Default)]
pub struct ComponentsPanel {
    groups: Option<Vec<(String, Result<Document, String>)>>,
    /// ActionScript 2.0 components: `Components/<group>/<Name>.swc` (legacy 5.5's
    /// `Configuration/Components` folders: Media, User Interface, Video), V2 SWCs only.
    v2: Option<Vec<V2Group>>,
    /// ActionScript 3.0 component SWCs in the same folders (`Video/FLVPlaybackAS3.swc`), by
    /// group, each under its catalog name.
    as3: Option<Vec<V2Group>>,
    selected: Option<(String, String)>,
}

/// The ActionScript 3.0 component SWCs under `dir`, by group (sub-folder), each named as its
/// catalog names the component, sorted.
fn as3_groups(dir: &std::path::Path) -> Vec<V2Group> {
    let mut groups: Vec<V2Group> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .filter_map(|g| {
                    let mut swcs: Vec<(String, PathBuf)> = std::fs::read_dir(&g)
                        .ok()?
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("swc")))
                        .filter_map(|p| {
                            let b = std::fs::read(&p).ok()?;
                            if ide_command::swc::V2Swc::read(&b).is_some() {
                                return None;
                            }
                            let c = ide_command::swc_as3::read(&b)?;
                            Some((c.name, p))
                        })
                        .collect();
                    swcs.sort();
                    (!swcs.is_empty())
                        .then(|| Some((g.file_name()?.to_string_lossy().into_owned(), swcs)))
                        .flatten()
                })
                .collect()
        })
        .unwrap_or_default();
    groups.sort();
    groups
}

/// A group of V2 components: its name and each SWC's name and file.
type V2Group = (String, Vec<(String, PathBuf)>);

/// The V2 component SWCs under `dir`, by group (sub-folder) and name, sorted.
fn v2_groups(dir: &std::path::Path) -> Vec<V2Group> {
    let mut groups: Vec<V2Group> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .filter_map(|g| {
                    let mut swcs: Vec<(String, PathBuf)> = std::fs::read_dir(&g)
                        .ok()?
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("swc")))
                        .filter(|p| {
                            std::fs::read(p)
                                .ok()
                                .and_then(|b| ide_command::swc::V2Swc::read(&b))
                                .is_some()
                        })
                        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
                        .collect();
                    swcs.sort();
                    (!swcs.is_empty())
                        .then(|| Some((g.file_name()?.to_string_lossy().into_owned(), swcs)))
                        .flatten()
                })
                .collect()
        })
        .unwrap_or_default();
    groups.sort();
    groups
}

impl ComponentsPanel {
    /// An ActionScript 2.0 document's components: the V2 SWCs by group.
    fn show_v2(&mut self, ui: &mut egui::Ui, dir: Option<&std::path::Path>) -> Option<LibAct> {
        let mut out = None;
        let groups = self
            .v2
            .get_or_insert_with(|| dir.map(v2_groups).unwrap_or_default());
        if groups.is_empty() {
            ui.weak(format!(
                "No ActionScript 2.0 components: copy legacy 5.5's component folders \
                 (Configuration/Components/User Interface, Media, Video) to {}.",
                dir.map_or_else(|| "the settings folder".into(), |d| d.display().to_string())
            ));
            return None;
        }
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 34.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (g, swcs) in groups.iter() {
                    egui::CollapsingHeader::new(g)
                        .default_open(true)
                        .show(ui, |ui| {
                            for (c, path) in swcs {
                                let key = (g.clone(), c.clone());
                                let r = ui
                                    .selectable_label(self.selected.as_ref() == Some(&key), c)
                                    .on_hover_text("Double-click to add it to the stage");
                                if r.clicked() {
                                    self.selected = Some(key.clone());
                                }
                                if r.double_clicked() {
                                    out = Some(LibAct::V2Component(path.clone()));
                                }
                                if self.selected.as_ref() == Some(&key) {
                                    chosen = Some(path.clone());
                                }
                            }
                        });
                }
            });
        ui.separator();
        if ui
            .add_enabled(chosen.is_some(), egui::Button::new("Add to Stage"))
            .clicked()
            && let Some(p) = chosen
        {
            out = Some(LibAct::V2Component(p));
        }
        out
    }

    /// The component documents, by group name.
    pub fn group(&self, name: &str) -> Option<&Document> {
        self.groups
            .as_ref()?
            .iter()
            .find(|(g, _)| g == name)
            .and_then(|(_, d)| d.as_ref().ok())
    }

    pub fn show(&mut self, ui: &mut egui::Ui, as_version: u32) -> Option<LibAct> {
        let mut out = None;
        let dir = settings_dir("Components");
        // The panel menu (legacy 5.5's MENU 246): Reload Components reads the folder again.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::icons::menu_button(ui, crate::icons::Icon::PanelMenu, "Panel menu", |ui| {
                    if ui.button("Reload Components").clicked() {
                        self.groups = None;
                        self.v2 = None;
                        self.as3 = None;
                        self.selected = None;
                        ui.close();
                    }
                });
            });
        });
        if as_version < 3 {
            return self.show_v2(ui, dir.as_deref());
        }
        let groups = self.groups.get_or_insert_with(|| {
            dir.as_deref()
                .map(flas)
                .unwrap_or_default()
                .into_iter()
                .map(|(name, p)| (name, load(&p)))
                .collect()
        });
        if groups.is_empty() {
            ui.weak(format!(
                "No components: copy legacy 5.5's component documents (Configuration/Components/\
                 User Interface.fla, Video.fla) to {}.",
                dir.map_or_else(|| "the settings folder".into(), |d| d.display().to_string())
            ));
            return None;
        }
        let as3 = self
            .as3
            .get_or_insert_with(|| dir.as_deref().map(as3_groups).unwrap_or_default())
            .clone();
        let mut swc_chosen = None;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 34.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (g, doc) in groups.iter() {
                    egui::CollapsingHeader::new(g)
                        .default_open(true)
                        .show(ui, |ui| match doc {
                            Err(e) => {
                                ui.weak(e);
                            }
                            Ok(d) => {
                                // The group's AS3 component SWCs first (legacy 5.5 lists
                                // FLVPlayback before the custom UI parts).
                                for (c, path) in
                                    as3.iter().filter(|(ag, _)| ag == g).flat_map(|(_, v)| v)
                                {
                                    let key = (g.clone(), format!("swc:{c}"));
                                    let r = ui
                                        .selectable_label(self.selected.as_ref() == Some(&key), c)
                                        .on_hover_text("Double-click to add it to the stage");
                                    if r.clicked() {
                                        self.selected = Some(key.clone());
                                    }
                                    if r.double_clicked() {
                                        out = Some(LibAct::As3Component(path.clone()));
                                    }
                                    if self.selected.as_ref() == Some(&key) {
                                        swc_chosen = Some(path.clone());
                                    }
                                }
                                for c in ide_command::library::components(d) {
                                    let key = (g.clone(), c.clone());
                                    let r = ui
                                        .selectable_label(self.selected.as_ref() == Some(&key), &c)
                                        .on_hover_text("Double-click to add it to the stage");
                                    if r.clicked() {
                                        self.selected = Some(key.clone());
                                    }
                                    if r.double_clicked() {
                                        out = Some(LibAct::Component {
                                            group: g.clone(),
                                            name: c.clone(),
                                        });
                                    }
                                }
                            }
                        });
                }
            });
        ui.separator();
        if ui
            .add_enabled(self.selected.is_some(), egui::Button::new("Add to Stage"))
            .clicked()
            && let Some((group, name)) = self.selected.clone()
        {
            out = Some(match swc_chosen {
                Some(p) => LibAct::As3Component(p),
                None => LibAct::Component { group, name },
            });
        }
        out
    }
}
