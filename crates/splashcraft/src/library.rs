//! The Library panel: every item in folders, a preview of the selected symbol,
//! double-click to edit a symbol, drag a symbol onto the stage, and the item menu and
//! buttons (New Symbol, New Folder, Properties, Duplicate, Rename, Delete, Move to).

use crate::icons::{self, Icon};
use std::collections::BTreeMap;

use egui::{Color32, Rect, TextureHandle, TextureOptions, pos2, vec2};
use ide_render::{TimelineRef, View};

use crate::session::{LibraryAction, Session};
use crate::theme::Palette;

/// One library item: its full name (`folder/name`) and kind.
#[derive(Debug, Clone)]
struct Item {
    name: String,
    kind: &'static str,
    /// A component's icon.
    pic: Option<ComponentPic>,
}

/// What the user did in the panel.
#[derive(Debug)]
pub enum Action {
    Edit(String),
    Lib(LibraryAction),
    /// Open the New Symbol dialog.
    NewSymbol,
    /// Open Video Properties for a new video (the panel menu's New Video).
    NewVideo,
    /// Open Symbol Properties for this symbol.
    Properties(String),
    /// Open Font Embedding on this font symbol (`None`, `true`: New Font, a font added).
    FontEmbedding(Option<String>, bool),
    /// Edit with…: pick an application to edit this item's source file with.
    EditWith(String),
    /// Edit on a bitmap, sound or video: its source file in the system's application for it.
    EditSource(String),
    /// Edit Class: this item's linkage class file.
    EditClass(String),
    /// Component Definition… on this symbol.
    ComponentDefinition(String),
    /// The panel menu's Runtime Shared Library URL….
    SharedLibraryUrl,
    /// Export SWF…: this symbol published on its own.
    ExportSwf(String),
    /// Export SWC File…: this symbol as a component SWC.
    ExportSwc(String),
    /// Convert to Compiled Clip: this symbol as a compiled clip.
    ConvertToCompiledClip(String),
    /// Bitmap Properties on this bitmap.
    BitmapProperties(String),
    /// Video Properties on this video.
    VideoProperties(String),
    /// A compiled clip's Properties (its linkage).
    ClipProperties(String),
    /// Update…: Update Library Items on these symbols shared at authortime.
    UpdateSymbols(Vec<String>),
    /// Update… on these bitmaps and sounds: the same dialog, their source files read again.
    UpdateMedia(Vec<String>),
    /// Duplicate…: the Duplicate Symbol dialog on this symbol.
    Duplicate(String),
    /// Move to…: the Move to folder… dialog for these items.
    MoveTo(Vec<String>),
    /// These items dragged into this folder ("" the top) where a name is taken: ask.
    MoveAsk(String, Vec<String>),
    /// Items dragged in from another library.
    Import(crate::extlib::Source, Vec<String>),
    /// Paste: the copied items (of that document) into this one's library.
    Paste(std::sync::Arc<ide_model::Document>, Vec<String>),
}

/// Library items dragged out of the active document's Library: every selected one.
#[derive(Debug, Clone, PartialEq)]
pub struct LibItems(pub Vec<String>);

/// A key the Library's list takes while it has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKey {
    /// Up or down a row (`true`: down), extending the selection with Shift (`true`).
    Step(bool, bool),
    /// Right (`true`) unfolds, Left folds.
    Fold(bool),
    /// Copy, or Cut (`true`).
    Copy(bool),
    Paste,
    Delete,
}

/// The ctx data key of the Library panel whose list has the focus (its `key`, and the frame it
/// was last shown in) and of the keys waiting for it.
const FOCUS: &str = "library-focus";
const KEYS: &str = "library-keys";

fn focused(ctx: &egui::Context) -> Option<u32> {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<(u32, u64)>(egui::Id::new(FOCUS)))
        .filter(|(_, nr)| nr + 1 >= now)
        .map(|(k, _)| k)
}

const MENU_BAR: &str = "library-menu-bar";

/// Whether a Library panel's list has the focus.
pub fn is_focused(ctx: &egui::Context) -> bool {
    focused(ctx).is_some()
}

/// The app's menu bar: a press on it keeps the list's focus (its Edit menu then acts here).
pub fn set_menu_bar(ctx: &egui::Context, r: Rect) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(MENU_BAR), r));
}

/// An Edit menu command while a Library list has the focus: given to it as its key, as legacy 5.5's
/// Edit menu acts on the Library then. Whether it took it.
pub fn menu_command(ctx: &egui::Context, k: ListKey) -> bool {
    if focused(ctx).is_none() {
        return false;
    }
    ctx.data_mut(|d| {
        let mut keys = d
            .get_temp::<Vec<ListKey>>(egui::Id::new(KEYS))
            .unwrap_or_default();
        keys.push(k);
        d.insert_temp(egui::Id::new(KEYS), keys);
    });
    true
}

/// Takes the keys a focused Library list acts on out of this frame's input, so they don't
/// act on the stage too. Not while a field or a dialog has the keyboard.
pub fn take_keys(ctx: &egui::Context) {
    if focused(ctx).is_none() || ctx.egui_wants_keyboard_input() {
        return;
    }
    let mut keys: Vec<ListKey> = Vec::new();
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            let k = match e {
                egui::Event::Copy if !i.modifiers.alt && !i.modifiers.shift => ListKey::Copy(false),
                egui::Event::Cut if !i.modifiers.alt && !i.modifiers.shift => ListKey::Copy(true),
                egui::Event::Paste(_) if !i.modifiers.alt && !i.modifiers.shift => ListKey::Paste,
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } if !m.command && !m.ctrl && !m.alt => match key {
                    egui::Key::ArrowUp => ListKey::Step(false, m.shift),
                    egui::Key::ArrowDown => ListKey::Step(true, m.shift),
                    egui::Key::ArrowLeft => ListKey::Fold(false),
                    egui::Key::ArrowRight => ListKey::Fold(true),
                    egui::Key::Delete | egui::Key::Backspace => ListKey::Delete,
                    _ => return true,
                },
                _ => return true,
            };
            keys.push(k);
            false
        });
    });
    if !keys.is_empty() {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(KEYS), keys));
    }
}

/// A row as it was drawn: the item's full name, its place, and for a folder whether it is open.
struct RowAt {
    name: String,
    /// Its name's.
    at: Rect,
    open: Option<bool>,
}

/// What the pointer did to a row.
enum Hit {
    /// Clicked, with these modifiers.
    Pick(egui::Modifiers),
    /// Right-clicked, or dragged: selected unless it is already.
    Hold,
}

#[derive(Default)]
pub struct LibraryPanel {
    /// The row a Shift-click or Shift with an arrow extends from.
    anchor: Option<String>,
    /// A row to scroll to.
    reveal: Option<String>,
    /// The last frame's rows and where their names were, for tests.
    #[cfg(test)]
    shown: Vec<(String, Rect)>,
    /// A closed folder items were dropped on: selected once they are in it.
    into: Option<String>,
    preview: Option<(TextureHandle, String)>,
    /// The symbol preview's view: its top-left (symbol pixels), zoom (texture pixels per
    /// symbol pixel) and texture size, for drawing 9-slice guides over it (the texture is
    /// stretched over the preview's rectangle).
    preview_view: ((f64, f64), f64, [usize; 2]),
    /// The item being renamed and the name typed so far.
    rename: Option<(String, String)>,
    /// A sound playing from the preview's play button.
    player: Option<ide_player::preview::SoundPreview>,
    /// A symbol playing in the preview (Play): its name and when it started; it plays once
    /// at the document's frame rate, then shows its first frame again.
    playing: Option<(String, web_time::Instant)>,
    /// The frame of the symbol the preview texture shows.
    preview_frame: u32,
    /// The preview's menu: the document's background (else white) and the grid.
    preview_movie_bg: bool,
    preview_grid: bool,
    /// Cut / Copy: the document the items were copied from (as it was) and their names, for Paste
    /// into any open document.
    pub clip: Option<(std::sync::Arc<ide_model::Document>, Vec<String>)>,
    /// Showing another open document's library (its window group): its items drag onto
    /// this stage as copies.
    pub foreign: Option<u64>,
    /// Which Library panel this is (0: the dock's; New library panel's by number), for its
    /// widgets' ids.
    pub key: u32,
    /// Components' custom icons as textures, by their `bin/` file.
    icons: std::collections::HashMap<String, egui::TextureHandle>,
    /// The search box's text.
    search: String,
    /// The sort: its column and direction (one for the panel, legacy 5.5's: Name ▲ to begin with),
    /// and the order before the last header click, which ties keep.
    sort: Option<(Col, bool)>,
    tie: std::collections::HashMap<String, usize>,
    /// The columns' horizontal scroll, for the header above them.
    hscroll: f32,
    /// What is in the document at this pointer and revision.
    listing: Option<((usize, u64), std::rc::Rc<Listing>)>,
}

/// The Library panel's columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Col {
    Name,
    Linkage,
    Count,
    Date,
    Type,
}

const COLUMNS: [(Col, &str, f32); 5] = [
    (Col::Name, "Name", 170.0),
    (Col::Linkage, "AS Linkage", 100.0),
    (Col::Count, "Use Count", 70.0),
    (Col::Date, "Date Modified", 120.0),
    (Col::Type, "Type", 90.0),
];

/// What a row shows and sorts by beside its name.
#[derive(Debug, Clone, Default)]
struct RowKey {
    name: String,
    linkage: String,
    count: usize,
    /// Seconds since 1970; none for a folder (which sorts after every date).
    date: Option<u64>,
    kind: &'static str,
    folder: bool,
}

/// Each row's columns, the sort and the order it breaks ties with.
struct Cols {
    keys: std::rc::Rc<std::collections::HashMap<String, RowKey>>,
    sort: (Col, bool),
    tie: std::collections::HashMap<String, usize>,
    /// The columns' left edge (the scrolled content's).
    x0: f32,
    /// Their widths (the user can drag them at the header).
    widths: crate::table::Columns,
}

impl Cols {
    /// Items `a` and `b` (full names) in the panel's order: by the sorted column in its
    /// direction, ties in the order they had (else by name).
    fn order(&self, a: &str, b: &str) -> std::cmp::Ordering {
        let none = RowKey::default();
        let (ka, kb) = (
            self.keys.get(a).unwrap_or(&none),
            self.keys.get(b).unwrap_or(&none),
        );
        let by = match self.sort.0 {
            Col::Name => ka.name.cmp(&kb.name),
            Col::Linkage => ka.linkage.cmp(&kb.linkage),
            Col::Count => ka.count.cmp(&kb.count),
            Col::Date => match (ka.date, kb.date) {
                (Some(x), Some(y)) => x.cmp(&y),
                (x, y) => x.is_none().cmp(&y.is_none()),
            },
            Col::Type => ka.kind.cmp(kb.kind),
        };
        let by = if self.sort.1 { by } else { by.reverse() };
        by.then_with(|| {
            let t = |n: &str| self.tie.get(n).copied().unwrap_or(usize::MAX);
            t(a).cmp(&t(b))
        })
        .then_with(|| ka.name.cmp(&kb.name))
    }

    /// The Name column's right edge (less its margin): a row's name is cut short there.
    fn name_right(&self) -> f32 {
        self.x0 + self.widths.left(1) - 4.0
    }

    /// Row `path`'s cells after the name, on `rect`'s line: cut short with "…" to their
    /// column, the full text as a tooltip.
    fn cells(&self, ui: &egui::Ui, rect: Rect, path: &str) {
        let Some(k) = self.keys.get(path) else {
            return;
        };
        let colour = ui.visuals().text_color();
        let row = Rect::from_min_max(pos2(self.x0, rect.top()), pos2(rect.right(), rect.bottom()));
        for (i, (col, _, _)) in COLUMNS.iter().enumerate().skip(1) {
            let text = match col {
                Col::Linkage => k.linkage.clone(),
                Col::Count if !k.folder => k.count.to_string(),
                Col::Date => k.date.map(date_label).unwrap_or_default(),
                Col::Type => k.kind.to_owned(),
                _ => String::new(),
            };
            let cell = self.widths.cell(row, self.x0, i, false);
            crate::table::text_cell(
                ui,
                ui.painter(),
                cell,
                &text,
                colour,
                egui::Id::new(("library-cell", path, i)),
            );
        }
    }
}

/// Date Modified as legacy 5.5 shows it: `12/2/26 6:31 PM` (local time).
fn date_label(secs: u64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(secs as i64, 0) {
        chrono::LocalResult::Single(d) | chrono::LocalResult::Ambiguous(d, _) => {
            d.format("%-m/%-d/%y %-I:%M %p").to_string()
        }
        chrono::LocalResult::None => String::new(),
    }
}

/// The search's count line: "2 items found".
pub(crate) fn found_label(n: usize) -> String {
    match n {
        1 => "1 item found".into(),
        n => format!("{n} items found"),
    }
}

/// Whether library item or folder `path` matches search `what`: its own name (not its
/// folders' or its class) holds it, case ignored.
pub(crate) fn matches_search(path: &str, what: &str) -> bool {
    let short = path.rsplit('/').next().unwrap_or(path);
    short.to_lowercase().contains(&what.to_lowercase())
}

/// Legacy 5.5's Library panel menu (its Localized.rsrc, MENU 108), "-" a separator.
const OPTIONS: &[&str] = &[
    "New Symbol…",
    "New Folder",
    "New Font…",
    "New Video…",
    "-",
    "Rename",
    "Delete",
    "Duplicate…",
    "Move to…",
    "-",
    "Edit",
    "Edit with…",
    "Edit with Audition",
    "Edit Class",
    "Play",
    "Update…",
    "-",
    "Properties…",
    "Component Definition…",
    "Runtime Shared Library URL…",
    "-",
    "Select Unused Items",
    "-",
    "Expand Folder",
    "Collapse Folder",
    "Expand All Folders",
    "Collapse All Folders",
];

/// What legacy 5.5 puts before every item menu and the empty area's menu.
const CLIPBOARD: [&str; 4] = ["Cut", "Copy", "Paste", "-"];

/// The menu of several items of different kinds.
const SEVERAL: &[&str] = &[
    "Rename",
    "Delete",
    "Duplicate…",
    "Move to…",
    "-",
    "Edit",
    "Edit with…",
    "Edit Class",
    "-",
    "Properties…",
];

/// Legacy 5.5's item context menus by kind (MENU 56–63), as it shows them (a graphic's menu is a
/// movie clip's, its items greyed; a bitmap's has no Edit).
fn context_entries(kind: &str) -> &'static [&'static str] {
    const HEAD: [&str; 5] = ["Rename", "Delete", "Duplicate…", "Move to…", "-"];
    macro_rules! menu {
        ($($e:expr),*) => {{
            const M: &[&str] = &[HEAD[0], HEAD[1], HEAD[2], HEAD[3], HEAD[4], $($e),*];
            M
        }};
    }
    match kind {
        "Folder" => menu!(
            "Expand Folder",
            "Collapse Folder",
            "Expand All Folders",
            "Collapse All Folders"
        ),
        // Edit, named "Edit with <application>".
        "Bitmap" => menu!(
            "Edit",
            "Edit with…",
            "Edit Class",
            "Update…",
            "-",
            "Properties…"
        ),
        "Sound" => menu!(
            "Edit",
            "Edit with…",
            "Edit with Audition",
            "Edit Class",
            "Play",
            "Update…",
            "-",
            "Properties…"
        ),
        // No Play for video; a compiled clip's Edit with…, Edit Class, Update… and Properties….
        "Video" => menu!(
            "Edit",
            "Edit with…",
            "Edit Class",
            "Update…",
            "-",
            "Properties…"
        ),
        "Compiled Clip" => menu!("Edit with…", "Edit Class", "Update…", "-", "Properties…"),
        "Font" => menu!("Edit Class", "-", "Properties…"),
        _ => menu!(
            "Edit",
            "Edit with…",
            "Edit Class",
            "Play",
            "Update…",
            "-",
            "Properties…",
            "Component Definition…",
            "Convert to Compiled Clip",
            "Export SWF…",
            "Export SWC File…"
        ),
    }
}

/// What a Library menu entry asks for.
enum Pick {
    Act(Action),
    Rename(String),
    Play(String),
    /// A folder (`None`: all of them) opened or closed.
    Folders(Option<String>, bool),
    SelectUnused,
    /// Copy (with `true`: Cut) these items.
    Copy(Vec<String>, bool),
    Paste,
}

/// Library item `name`'s linkage class, if it has one (symbols, bitmaps, sounds, fonts).
pub fn class_of(s: &Session, name: &str) -> Option<String> {
    if let Some(it) = ide_command::library::symbol_item(&s.doc, name) {
        return it.linkage_class_name.clone().filter(|c| !c.is_empty());
    }
    let dom = &s.doc.dom;
    dom.media
        .iter()
        .flat_map(|l| l.iter())
        .chain(dom.fonts.iter().flat_map(|l| l.iter()))
        .find(|m| m.name.as_deref() == Some(name))
        .and_then(|m| m.linkage_class_name.clone())
        .filter(|c| !c.is_empty())
}

/// The collapsing state's id of library folder `path` in Library panel `key`.
fn folder_id(key: u32, path: &str) -> egui::Id {
    egui::Id::new(("library-folder", key, path))
}

/// A component's icon in the Library.
#[derive(Debug, Clone)]
enum ComponentPic {
    /// `customIconID` (0: the component blocks).
    Named(u32),
    /// `<customIcon><CustomIcon href=…>`: its pixels' file in `bin/`.
    Custom {
        href: String,
        width: u32,
        height: u32,
    },
}

/// A symbol's icon if it is a component.
fn component_pic(it: &ide_model::SymbolItem) -> Option<ComponentPic> {
    if !it.is_component() {
        return None;
    }
    let custom = it.extra.children.iter().find_map(|(_, n)| match n {
        ide_xfl::xml::Node::Element(e) if e.name == "customIcon" => {
            e.children.iter().find_map(|c| match c {
                ide_xfl::xml::Node::Element(c) if c.name == "CustomIcon" => {
                    let num = |k: &str| c.attr(k).and_then(|v| v.parse().ok()).unwrap_or(18);
                    Some(ComponentPic::Custom {
                        href: c.attr("href")?.to_owned(),
                        width: num("width"),
                        height: num("height"),
                    })
                }
                _ => None,
            })
        }
        _ => None,
    });
    Some(custom.unwrap_or(ComponentPic::Named(it.custom_icon_id.unwrap_or(0))))
}

/// The kind of library item `name` ("Folder", "Bitmap", …), if there is one.
fn kind_of(s: &Session, name: &str) -> Option<&'static str> {
    let dom = &s.doc.dom;
    let is = |n: &Option<String>| n.as_deref() == Some(name);
    if (dom.folders.iter().flat_map(|l| l.iter())).any(|f| is(&f.name)) {
        return Some("Folder");
    }
    (dom.media.iter().flat_map(|l| l.iter()))
        .find(|m| is(&m.name))
        .map(media_kind)
        .or_else(|| ide_command::library::symbol_item(&s.doc, name).map(symbol_kind))
        .or_else(|| {
            (dom.fonts.iter().flat_map(|l| l.iter()))
                .any(|f| is(&f.name))
                .then_some("Font")
        })
}

fn media_kind(m: &ide_model::LibItem) -> &'static str {
    match m.kind.as_str() {
        "DOMBitmapItem" => "Bitmap",
        "DOMSoundItem" => "Sound",
        "DOMVideoItem" => "Video",
        "DOMCompiledClipItem" => "Compiled Clip",
        _ => "Media",
    }
}

fn symbol_kind(it: &ide_model::SymbolItem) -> &'static str {
    match it.symbol_type() {
        "graphic" => "Graphic",
        "button" => "Button",
        _ => "Movie Clip",
    }
}

/// Properties… on item `name` of `kind`: its dialog (none for a folder).
fn properties_of(kind: Option<&str>, name: String) -> Option<Action> {
    match kind? {
        "Graphic" | "Button" | "Movie Clip" | "Sound" => Some(Action::Properties(name)),
        "Font" => Some(Action::FontEmbedding(Some(name), false)),
        "Bitmap" => Some(Action::BitmapProperties(name)),
        "Video" => Some(Action::VideoProperties(name)),
        "Compiled Clip" => Some(Action::ClipProperties(name)),
        _ => None,
    }
}

/// Delete for these items.
fn delete_action(mut all: Vec<String>) -> Option<LibraryAction> {
    match all.len() {
        0 => None,
        1 => Some(LibraryAction::Delete(all.remove(0))),
        _ => Some(LibraryAction::DeleteAll(all)),
    }
}

/// Opens or closes folder `path` in Library panel `key`.
fn fold(ctx: &egui::Context, key: u32, path: &str, open: bool) {
    let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
        ctx,
        folder_id(key, path),
        false,
    );
    st.set_open(open);
    st.store(ctx);
}

/// Draws one menu entry `label` for item `name` (of `kind`), enabled when it applies, and
/// returns what it asks for when chosen.
fn entry(
    ui: &mut egui::Ui,
    s: &Session,
    label: &str,
    name: Option<&str>,
    kind: Option<&str>,
    folders: &[String],
    clip: bool,
) -> Option<Pick> {
    if label == "-" {
        ui.separator();
        return None;
    }
    let symbol = matches!(kind, Some("Graphic" | "Button" | "Movie Clip"));
    let n = name.map(str::to_owned);
    let has_source = |n: &str| {
        s.doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .any(|m| m.name.as_deref() == Some(n) && m.source_external_filepath.is_some())
    };
    // The items it acts on: the selection, or the one the menu is on outside it.
    let sel = s.library_selection();
    let marked = || match &n {
        Some(n) if !sel.contains(n) => vec![n.clone()],
        Some(_) => sel.clone(),
        None => Vec::new(),
    };
    // With several selected only these are on.
    let several = marked().len() > 1;
    let single = several
        && matches!(
            label,
            "Rename"
                | "Duplicate…"
                | "Edit"
                | "Edit with…"
                | "Edit Class"
                | "Play"
                | "Properties…"
                | "Component Definition…"
                | "Convert to Compiled Clip"
                | "Export SWF…"
                | "Export SWC File…"
                | "Expand Folder"
                | "Collapse Folder"
        );
    let (enabled, pick) = match label {
        "Cut" | "Copy" => {
            let all = marked();
            (!all.is_empty(), Some(Pick::Copy(all, label == "Cut")))
        }
        "Paste" => (clip, Some(Pick::Paste)),
        "New Symbol…" => (true, Some(Pick::Act(Action::NewSymbol))),
        "New Folder" => (true, Some(Pick::Act(Action::Lib(LibraryAction::NewFolder)))),
        "New Font…" => (true, Some(Pick::Act(Action::FontEmbedding(None, true)))),
        "New Video…" => (true, Some(Pick::Act(Action::NewVideo))),
        "Rename" => (n.is_some(), n.clone().map(Pick::Rename)),
        "Delete" => {
            let act = delete_action(marked());
            (act.is_some(), act.map(|a| Pick::Act(Action::Lib(a))))
        }
        "Duplicate…" => (symbol, n.clone().map(|n| Pick::Act(Action::Duplicate(n)))),
        "Move to…" => {
            let all = marked();
            (
                !all.is_empty() && kind != Some("Font"),
                Some(Pick::Act(Action::MoveTo(all))),
            )
        }
        // A bitmap's, sound's or video's: its source file opened with the system's application,
        // greyed without the file (a video whose source isn't there).
        "Edit" if matches!(kind, Some("Bitmap" | "Sound" | "Video")) => (
            n.as_deref().is_some_and(|n| s.can_edit_source(n)),
            n.clone().map(|n| Pick::Act(Action::EditSource(n))),
        ),
        "Edit" => (symbol, n.clone().map(|n| Pick::Act(Action::Edit(n)))),
        // A sound, or a symbol of several frames (played in the preview).
        "Play" => (
            kind == Some("Sound") || (symbol && name.is_some_and(|n| symbol_frames(s, n) > 1)),
            n.clone().map(Pick::Play),
        ),
        // Symbols shared at authortime: legacy 5.5's Update Library Items on the marked ones that
        // have a source.
        "Update…" if symbol => {
            let all: Vec<String> = marked()
                .into_iter()
                .filter(|m| ide_command::library::source_link(&s.doc, m).is_some())
                .collect();
            (!all.is_empty(), Some(Pick::Act(Action::UpdateSymbols(all))))
        }
        "Update…" => {
            let media =
                |m: &String| has_source(m) && matches!(kind_of(s, m), Some("Bitmap" | "Sound"));
            let all: Vec<String> = marked().into_iter().filter(media).collect();
            (!all.is_empty(), Some(Pick::Act(Action::UpdateMedia(all))))
        }
        "Properties…" => {
            let a = n.clone().and_then(|n| properties_of(kind, n));
            (a.is_some(), a.map(Pick::Act))
        }
        "Select Unused Items" => (true, Some(Pick::SelectUnused)),
        // Edit with… on a bitmap (here: one with its source file), Edit Class on an item with a
        // linkage class, Component Definition… and Export SWF… on movie clips and buttons, not
        // graphics.
        "Edit with…" => (
            matches!(kind, Some("Bitmap" | "Sound")) && n.as_deref().is_some_and(has_source),
            n.clone().map(|n| Pick::Act(Action::EditWith(n))),
        ),
        "Edit Class" => (
            n.as_deref().is_some_and(|n| class_of(s, n).is_some()),
            n.clone().map(|n| Pick::Act(Action::EditClass(n))),
        ),
        "Component Definition…" => (
            matches!(kind, Some("Button" | "Movie Clip")),
            n.clone().map(|n| Pick::Act(Action::ComponentDefinition(n))),
        ),
        "Runtime Shared Library URL…" => (true, Some(Pick::Act(Action::SharedLibraryUrl))),
        "Export SWF…" => (
            matches!(kind, Some("Button" | "Movie Clip")),
            n.clone().map(|n| Pick::Act(Action::ExportSwf(n))),
        ),
        // A symbol's movie: as a SWC or a compiled clip (movie clips).
        "Export SWC File…" => (
            matches!(kind, Some("Button" | "Movie Clip")),
            n.clone().map(|n| Pick::Act(Action::ExportSwc(n))),
        ),
        "Convert to Compiled Clip" => (
            matches!(kind, Some("Button" | "Movie Clip")),
            n.clone()
                .map(|n| Pick::Act(Action::ConvertToCompiledClip(n))),
        ),
        "Expand Folder" | "Collapse Folder" => (
            kind == Some("Folder"),
            n.clone()
                .map(|n| Pick::Folders(Some(n), label == "Expand Folder")),
        ),
        "Expand All Folders" | "Collapse All Folders" => (
            !folders.is_empty(),
            Some(Pick::Folders(None, label == "Expand All Folders")),
        ),
        // Edit with Audition (no Audition) isn't SplashCraft's.
        _ => (false, None),
    };
    // Legacy 5.5 names a media item's Edit for the application it opens.
    let shown = match (&pick, label) {
        #[cfg(not(target_arch = "wasm32"))]
        (Some(Pick::Act(Action::EditSource(n))), "Edit") => s
            .item_source(n)
            .and_then(|p| crate::library_tools::default_app_name(std::path::Path::new(&p)))
            .map_or_else(|| label.to_owned(), |a| format!("Edit with {a}")),
        _ => label.to_owned(),
    };
    let enabled = enabled && !single;
    if ui.add_enabled(enabled, egui::Button::new(shown)).clicked() {
        ui.close();
        return pick;
    }
    None
}

impl std::fmt::Debug for LibraryPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibraryPanel").finish_non_exhaustive()
    }
}

fn items(s: &Session) -> (Vec<Item>, Vec<String>) {
    let dom = &s.doc.dom;
    let mut out = Vec::new();
    for m in dom.media.iter().flat_map(|l| l.iter()) {
        out.push(Item {
            name: m.name.clone().unwrap_or_default(),
            kind: media_kind(m),
            pic: None,
        });
    }
    for sym in s.doc.symbols.values() {
        out.push(Item {
            name: sym.item.name.clone().unwrap_or_default(),
            kind: symbol_kind(&sym.item),
            pic: component_pic(&sym.item),
        });
    }
    for f in dom.fonts.iter().flat_map(|l| l.iter()) {
        out.push(Item {
            name: f.name.clone().unwrap_or_default(),
            kind: "Font",
            pic: None,
        });
    }
    out.sort_by_key(|i| i.name.to_lowercase());
    let folders = dom
        .folders
        .iter()
        .flat_map(|l| l.iter())
        .filter_map(|f| f.name.clone())
        .collect();
    (out, folders)
}

/// The library as the panel lists it, made again only when the document changes.
struct Listing {
    all: Vec<Item>,
    folders: Vec<String>,
    keys: std::rc::Rc<std::collections::HashMap<String, RowKey>>,
    root: Node,
}

impl Listing {
    fn new(s: &Session) -> Self {
        let (all, folders) = items(s);
        let keys = row_keys(s, &all, &folders, &ide_command::library::use_counts(&s.doc));
        let mut root = Node::default();
        for f in &folders {
            let mut n = &mut root;
            for part in f.split('/') {
                n = n.folders.entry(part.to_owned()).or_default();
            }
        }
        for it in all.iter().cloned() {
            let mut n = &mut root;
            let parts: Vec<&str> = it.name.split('/').collect();
            for part in &parts[..parts.len().saturating_sub(1)] {
                n = n.folders.entry((*part).to_owned()).or_default();
            }
            n.items.push(it);
        }
        Self {
            all,
            folders,
            keys: std::rc::Rc::new(keys),
            root,
        }
    }
}

/// Every item's and folder's columns.
fn row_keys(
    s: &Session,
    all: &[Item],
    folders: &[String],
    counts: &std::collections::HashMap<String, usize>,
) -> std::collections::HashMap<String, RowKey> {
    let dom = &s.doc.dom;
    let mut keys = std::collections::HashMap::new();
    let short = |n: &str| n.rsplit('/').next().unwrap_or(n).to_lowercase();
    // Linkage class and date, by name: a symbol's before another item's.
    type Of<'a> = (Option<&'a String>, Option<u64>);
    let mut of: std::collections::HashMap<&str, Of> = std::collections::HashMap::new();
    for i in s.doc.symbols.values().map(|f| &f.item) {
        if let Some(n) = i.name.as_deref() {
            of.entry(n)
                .or_insert((i.linkage_class_name.as_ref(), i.last_modified));
        }
    }
    for m in
        (dom.media.iter().flat_map(|l| l.iter())).chain(dom.fonts.iter().flat_map(|l| l.iter()))
    {
        if let Some(n) = m.name.as_deref() {
            of.entry(n)
                .or_insert((m.linkage_class_name.as_ref(), m.source_last_imported));
        }
    }
    for it in all {
        let (class, date) = of.get(it.name.as_str()).copied().unwrap_or_default();
        keys.insert(
            it.name.clone(),
            RowKey {
                name: short(&it.name),
                linkage: class.cloned().unwrap_or_default(),
                count: counts.get(&it.name).copied().unwrap_or(0),
                date,
                kind: it.kind,
                folder: false,
            },
        );
    }
    for f in folders {
        keys.insert(
            f.clone(),
            RowKey {
                name: short(f),
                kind: "Folder",
                folder: true,
                ..RowKey::default()
            },
        );
    }
    keys
}

/// The Library panel's count, as legacy 5.5 words it: folders count too.
pub(crate) fn count_label(n: usize) -> String {
    match n {
        0 => "Empty library".into(),
        1 => "1 item".into(),
        n => format!("{n} items"),
    }
}

pub(crate) fn icon(kind: &str) -> Icon {
    match kind {
        "Bitmap" => Icon::LibBitmap,
        "Sound" => Icon::LibSound,
        "Video" => Icon::LibVideo,
        "Graphic" => Icon::LibGraphic,
        "Button" => Icon::LibButton,
        "Font" => Icon::LibFont,
        _ => Icon::LibMovieClip,
    }
}

#[derive(Default)]
struct Node {
    folders: BTreeMap<String, Node>,
    items: Vec<Item>,
}

/// The ctx data key of the library list's rect and the frame it was shown in.
pub const LIST_RECT: &str = "library-list";

/// Whether `p` is over the Library's list, shown this frame or the last.
pub fn over_list(ctx: &egui::Context, p: egui::Pos2) -> bool {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<(egui::Rect, u64)>(egui::Id::new(LIST_RECT)))
        .is_some_and(|(r, nr)| nr + 1 >= now && r.contains(p))
}

impl LibraryPanel {
    /// Opens every folder (measurements).
    #[cfg(test)]
    pub fn unfold_all(&self, ctx: &egui::Context, s: &Session) {
        for f in &items(s).1 {
            fold(ctx, self.key, f, true);
        }
    }

    pub fn invalidate(&mut self) {
        self.preview = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, s: &mut Session) -> Option<Action> {
        let key = (std::sync::Arc::as_ptr(&s.doc) as usize, s.revision);
        let listing = match &self.listing {
            Some((k, l)) if *k == key => std::rc::Rc::clone(l),
            _ => {
                let l = std::rc::Rc::new(Listing::new(s));
                self.listing = Some((key, std::rc::Rc::clone(&l)));
                l
            }
        };
        let (all, folders, root) = (&listing.all, &listing.folders, &listing.root);
        let mut picked: Option<Pick> = None;
        let clip = self.clip.is_some();
        self.show_preview(ui, s);
        let sort = *self.sort.get_or_insert((Col::Name, true));
        let mut cols = Cols {
            keys: std::rc::Rc::clone(&listing.keys),
            sort,
            tie: std::mem::take(&mut self.tie),
            x0: 0.0,
            widths: crate::table::Columns::load(ui.ctx(), "library", &COLUMNS.map(|c| c.2)),
        };
        let what = self.search.trim().to_owned();
        let found: Option<Vec<String>> = (!what.is_empty()).then(|| {
            let mut v: Vec<String> = all
                .iter()
                .map(|i| i.name.clone())
                .chain(folders.iter().cloned())
                .filter(|n| matches_search(n, &what))
                .collect();
            v.sort_by(|a, b| cols.order(a, b));
            v
        });
        ui.horizontal(|ui| {
            ui.label(match &found {
                Some(v) => found_label(v.len()),
                None => count_label(all.len() + folders.len()),
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                icons::menu_button(ui, Icon::PanelMenu, "Panel menu", |ui| {
                    let name = s.selected_item.clone();
                    let kind = name.as_deref().and_then(|n| kind_of(s, n));
                    for l in OPTIONS {
                        if let Some(p) = entry(ui, s, l, name.as_deref(), kind, folders, clip) {
                            picked = Some(p);
                        }
                    }
                });
                // The search box: × clears it.
                if !self.search.is_empty() && ui.small_button("×").on_hover_text("Clear").clicked()
                {
                    self.search.clear();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(90.0)
                        .hint_text("🔍"),
                );
            });
        });
        // The column headers, scrolled with the rows: a click sorts by the column, again the other
        // way; another column keeps the direction.
        let mut widths = crate::table::Columns::load(ui.ctx(), "library", &COLUMNS.map(|c| c.2));
        let (hdr, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), ui.spacing().interact_size.y),
            egui::Sense::hover(),
        );
        let labels = COLUMNS.map(|c| c.1);
        let sorted = COLUMNS.iter().position(|c| c.0 == sort.0);
        let clicked = widths
            .header(
                ui,
                hdr,
                hdr.left() - self.hscroll,
                &labels,
                sorted.map(|k| (k, sort.1)),
            )
            .map(|k| COLUMNS[k].0);
        cols.widths = widths;
        if let Some(col) = clicked {
            // Ties keep the order shown now.
            let mut order = Vec::new();
            flat_order(root, "", &cols, &mut order);
            cols.tie = order.into_iter().enumerate().map(|(i, n)| (n, i)).collect();
            let dir = if col == sort.0 { !sort.1 } else { sort.1 };
            self.sort = Some((col, dir));
            cols.sort = (col, dir);
        }
        let mut action = None;
        let mut rows: Vec<RowAt> = Vec::new();
        let mut hit: Option<(String, Hit)> = None;
        let selection = s.library_selection();
        let reveal = self.reveal.take();
        let below = ui.spacing().interact_size.y + 2.0 * ui.spacing().item_spacing.y;
        let total = cols.widths.total();
        let out = egui::ScrollArea::both()
            .id_salt(("library rows", self.key))
            .auto_shrink([false, false])
            .max_height((ui.available_height() - below).max(0.0))
            .show(ui, |ui| {
                ui.set_min_width(total);
                cols.x0 = ui.max_rect().left();
                let mut t = Tree {
                    s,
                    picked: &mut picked,
                    rename: &mut self.rename,
                    folders,
                    action: &mut action,
                    clip,
                    cols: &cols,
                    foreign: self.foreign,
                    key: self.key,
                    icons: &mut self.icons,
                    rows: &mut rows,
                    hit: &mut hit,
                    selection: &selection,
                    reveal: reveal.as_deref(),
                };
                match &found {
                    Some(v) => t.flat(ui, v, all),
                    None => t.tree(ui, root, ""),
                }
                // The empty space below the items: the panel's own menu.
                let rest = ui.available_rect_before_wrap();
                let r = ui.allocate_rect(rest, egui::Sense::click());
                // Legacy 5.5's: Cut, Copy (greyed), Paste, then the panel menu.
                r.context_menu(|ui| {
                    for l in CLIPBOARD.iter().chain(OPTIONS) {
                        if let Some(p) = entry(ui, s, l, None, None, folders, clip) {
                            picked = Some(p);
                        }
                    }
                });
            });
        self.hscroll = out.state.offset.x;
        let list = out.inner_rect;
        if let Some((name, h)) = hit {
            self.pick(s, &rows, name, &h);
        }
        #[cfg(test)]
        {
            self.shown = rows.iter().map(|r| (r.name.clone(), r.at)).collect();
        }
        if let Some(a) = self.dragged(ui, s, &rows, list) {
            action = Some(a);
        }
        for k in self.keys(ui, list) {
            if let Some(p) = self.key(ui.ctx(), s, &rows, k) {
                picked = Some(p);
            }
        }
        // Items dropped on a closed folder are in it now: the folder is selected.
        if let Some(f) = &self.into
            && (s.library_selection().iter()).all(|n| n.starts_with(&format!("{f}/")))
            && !s.library_selection().is_empty()
        {
            let f = f.clone();
            self.into = None;
            s.select_library(vec![f], None);
        }
        self.tie = cols.tie;
        // Where the list is this frame: a stage selection dropped there converts to a symbol.
        // (The list of a panel showing this document.)
        let nr = ui.ctx().cumulative_frame_nr();
        if self.foreign.is_none() {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new(LIST_RECT), (out.inner_rect, nr)));
        }
        // The panel's buttons: New Symbol, New Folder, Properties, Delete.
        ui.horizontal(|ui| {
            if icons::small_button(ui, Icon::NewSymbol, false, true)
                .on_hover_text("New Symbol...")
                .clicked()
            {
                action = Some(Action::NewSymbol);
            }
            if icons::small_button(ui, Icon::NewFolder, false, true)
                .on_hover_text("New Folder")
                .clicked()
            {
                action = Some(Action::Lib(LibraryAction::NewFolder));
            }
            let sel = s.library_selection();
            let props = match &sel[..] {
                [n] => properties_of(kind_of(s, n), n.clone()),
                _ => None,
            };
            if icons::small_button(ui, Icon::Properties, false, props.is_some())
                .on_hover_text("Properties...")
                .clicked()
            {
                action = props;
            }
            if icons::small_button(ui, Icon::Trash, false, !sel.is_empty())
                .on_hover_text("Delete")
                .clicked()
            {
                action = delete_action(sel).map(Action::Lib);
            }
        });
        match picked {
            Some(Pick::Act(a)) => action = Some(a),
            Some(Pick::Rename(n)) => {
                let short = n.rsplit('/').next().unwrap_or(&n).to_owned();
                self.rename = Some((n, short));
            }
            Some(Pick::Play(n)) => {
                if crate::sound::item(&s.doc, &n).is_some() {
                    self.player = crate::sound::play(&s.doc, &n, None);
                } else {
                    s.selected_item = Some(n.clone());
                    self.playing = Some((n, web_time::Instant::now()));
                }
            }
            Some(Pick::Folders(which, open)) => {
                for f in folders
                    .iter()
                    .filter(|f| which.as_ref().is_none_or(|w| w == *f))
                {
                    fold(ui.ctx(), self.key, f, open);
                }
            }
            Some(Pick::Copy(names, cut)) => {
                self.clip = Some((s.doc.clone(), names.clone()));
                // Text on the system clipboard, so that the platform sends the next Ctrl+V.
                ui.ctx()
                    .copy_text(format!("{} library items", crate::PRODUCT));
                if cut {
                    // Cut: copied, then deleted as Delete does (instances too).
                    action = Some(Action::Lib(match names.len() {
                        1 => LibraryAction::Delete(names[0].clone()),
                        _ => LibraryAction::DeleteAll(names),
                    }));
                }
            }
            Some(Pick::Paste) => {
                if let Some((src, names)) = &self.clip {
                    action = Some(Action::Paste(src.clone(), names.clone()));
                }
            }
            Some(Pick::SelectUnused) => {
                let unused = ide_command::library::unused_items(&s.doc);
                s.selected_item = unused.first().cloned();
                s.library_marked = unused;
            }
            None => {}
        }
        action
    }

    /// A row clicked, right-clicked or dragged: what is selected then. Shift takes the rows from
    /// the last one clicked, Ctrl or Cmd adds or takes away one.
    fn pick(&mut self, s: &mut Session, rows: &[RowAt], name: String, hit: &Hit) {
        self.into = None;
        let mut sel = s.library_selection();
        let m = match hit {
            Hit::Hold if sel.contains(&name) => return,
            Hit::Hold => egui::Modifiers::NONE,
            Hit::Pick(m) => *m,
        };
        if m.shift {
            let from = self.anchor.clone().unwrap_or_else(|| name.clone());
            s.select_library(range(rows, &from, &name), Some(name));
            return;
        }
        self.anchor = Some(name.clone());
        if m.command {
            if sel.contains(&name) {
                sel.retain(|n| *n != name);
                s.select_library(sel, None);
            } else {
                sel.push(name.clone());
                s.select_library(sel, Some(name));
            }
        } else {
            s.select_library(vec![name], None);
        }
    }

    /// Items dragged over the list: the folder they would go into outlined (the whole list for
    /// the top), and what dropping them asks for. On an item, its folder.
    fn dragged(
        &mut self,
        ui: &egui::Ui,
        s: &Session,
        rows: &[RowAt],
        list: Rect,
    ) -> Option<Action> {
        use crate::extlib::{LibDrag, Source};
        let ctx = ui.ctx();
        let own = egui::DragAndDrop::payload::<LibItems>(ctx);
        let other = egui::DragAndDrop::payload::<LibDrag>(ctx);
        // This library's own items, or another's to copy in.
        let (names, from) = match (self.foreign, own, other) {
            (None, Some(i), _) => (i.0.clone(), None),
            (Some(g), _, Some(d)) if d.from == Source::Document(g) => (d.names.clone(), None),
            (None, _, Some(d)) => (d.names.clone(), Some(d.from)),
            _ => return None,
        };
        let p = ui.input(|i| i.pointer.interact_pos())?;
        if !ui.rect_contains_pointer(list) {
            return None;
        }
        let row = rows.iter().find(|r| r.at.y_range().contains(p.y));
        let folder = match (&from, row) {
            (Some(_), _) | (_, None) => String::new(),
            (_, Some(r)) if r.open.is_some() => r.name.clone(),
            (_, Some(r)) => r.name.rfind('/').map_or("", |i| &r.name[..i]).to_owned(),
        };
        let green = Color32::from_rgb(0x00, 0xc0, 0x20);
        let paint = ui.painter_at(list);
        let stroke = egui::Stroke::new(2.0, green);
        match rows.iter().find(|r| r.name == folder) {
            Some(r) => {
                let at = Rect::from_x_y_ranges(list.x_range().shrink(2.0), r.at.y_range());
                paint.rect(
                    at,
                    3.0,
                    green.gamma_multiply(0.3),
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
            None => {
                paint.rect_stroke(list, 0.0, stroke, egui::StrokeKind::Inside);
            }
        }
        if !ui.input(|i| i.pointer.any_released()) {
            return None;
        }
        egui::DragAndDrop::clear_payload(ctx);
        if let Some(from) = from {
            return Some(Action::Import(from, names));
        }
        let stays = |n: &String| n.rfind('/').map_or("", |i| &n[..i]) == folder || *n == folder;
        if names.iter().all(stays) {
            return None;
        }
        self.into = row
            .filter(|r| r.open == Some(false))
            .map(|r| r.name.clone());
        Some(
            if ide_command::library::move_clashes(&s.doc, &folder, &names) {
                Action::MoveAsk(folder, names)
            } else {
                Action::Lib(LibraryAction::MoveToFolder(folder, names, false))
            },
        )
    }

    /// The keys for this list: a press in it gives it the focus, one elsewhere takes it away.
    fn keys(&self, ui: &egui::Ui, list: Rect) -> Vec<ListKey> {
        let ctx = ui.ctx();
        let id = egui::Id::new(FOCUS);
        let mine = focused(ctx) == Some(self.key);
        let mut has = mine;
        let on_bar = ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::new(MENU_BAR)))
            .zip(ui.input(|i| i.pointer.interact_pos()))
            .is_some_and(|(r, p)| r.contains(p));
        if ui.input(|i| i.pointer.any_pressed()) && !egui::Popup::is_any_open(ctx) && !on_bar {
            has = ui.rect_contains_pointer(list);
        }
        if has {
            let nr = ctx.cumulative_frame_nr();
            ctx.data_mut(|d| d.insert_temp(id, (self.key, nr)));
            let blue = Color32::from_rgb(0x40, 0xa8, 0xe8);
            ui.painter_at(list).rect_stroke(
                list,
                0.0,
                egui::Stroke::new(1.0, blue),
                egui::StrokeKind::Inside,
            );
        } else if mine {
            ctx.data_mut(|d| d.remove::<(u32, u64)>(id));
        }
        if !mine {
            return Vec::new();
        }
        ctx.data_mut(|d| d.remove_temp(egui::Id::new(KEYS)))
            .unwrap_or_default()
    }

    /// One key on the list.
    fn key(
        &mut self,
        ctx: &egui::Context,
        s: &mut Session,
        rows: &[RowAt],
        k: ListKey,
    ) -> Option<Pick> {
        let sel = s.library_selection();
        let at = (s.selected_item.as_ref()).and_then(|n| rows.iter().position(|r| r.name == *n));
        match k {
            ListKey::Step(down, extend) => {
                let to = match at {
                    Some(i) if down => (i + 1).min(rows.len().saturating_sub(1)),
                    Some(i) => i.saturating_sub(1),
                    None => 0,
                };
                let name = rows.get(to)?.name.clone();
                let from = self.anchor.clone().filter(|_| extend);
                if let Some(from) = from {
                    s.select_library(range(rows, &from, &name), Some(name.clone()));
                } else {
                    self.anchor = Some(name.clone());
                    s.select_library(vec![name.clone()], None);
                }
                self.into = None;
                self.reveal = Some(name);
            }
            ListKey::Fold(open) => {
                let r = &rows[at?];
                if r.open.is_some() {
                    fold(ctx, self.key, &r.name, open);
                } else if !open && r.name.contains('/') {
                    // Left on an item in a folder leaves nothing selected.
                    s.select_library(Vec::new(), None);
                }
            }
            ListKey::Copy(cut) if !sel.is_empty() => return Some(Pick::Copy(sel, cut)),
            ListKey::Copy(_) => {}
            ListKey::Paste => return Some(Pick::Paste),
            ListKey::Delete => {
                return delete_action(sel).map(|a| Pick::Act(Action::Lib(a)));
            }
        }
        None
    }

    fn show_preview(&mut self, ui: &mut egui::Ui, s: &mut Session) {
        let p = Palette::current();
        let (rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), 120.0), egui::Sense::click());
        // Its menu (MENU 64): the movie's background or white, and the grid.
        resp.context_menu(|ui| {
            if ui
                .add(egui::Button::new("Movie's Background").selected(self.preview_movie_bg))
                .clicked()
            {
                self.preview_movie_bg = true;
                self.preview = None;
                ui.close();
            }
            if ui
                .add(egui::Button::new("White Background").selected(!self.preview_movie_bg))
                .clicked()
            {
                self.preview_movie_bg = false;
                self.preview = None;
                ui.close();
            }
            ui.separator();
            if ui
                .add(egui::Button::new("Show Grid").selected(self.preview_grid))
                .clicked()
            {
                self.preview_grid = !self.preview_grid;
                ui.close();
            }
        });
        let back = if self.preview_movie_bg {
            let c = ide_render::shape::color(Some(s.doc.dom.background_color()), None);
            Color32::from_rgb(c.r, c.g, c.b)
        } else {
            Color32::WHITE
        };
        ui.painter().rect_filled(rect, 0.0, back);
        let Some(name) = s.selected_item.clone() else {
            return;
        };
        let is_symbol = s.renderer.symbol(&name).is_some();
        if crate::sound::item(&s.doc, &name).is_some() {
            self.sound_preview(ui, s, &name, rect);
            return;
        }
        if !is_symbol {
            self.bitmap_preview(ui, s, &name, rect);
            return;
        }
        let ppp = ui.ctx().pixels_per_point();
        let size = [
            (rect.width() * ppp).max(1.0) as usize,
            (rect.height() * ppp).max(1.0) as usize,
        ];
        // Play: the frame due now.
        let frames = symbol_frames(s, &name);
        let mut frame = 0;
        if let Some((n, t0)) = &self.playing {
            let f = (t0.elapsed().as_secs_f64() * s.doc.dom.frame_rate().max(0.01)) as u32;
            if *n != name || f >= frames {
                self.playing = None;
            } else {
                frame = f;
                ui.ctx().request_repaint();
            }
        }
        if self
            .preview
            .as_ref()
            .is_none_or(|(_, n)| *n != name || self.preview_frame != frame)
        {
            self.preview_frame = frame;
            let (image, origin, zoom) =
                symbol_preview_at(&mut s.renderer, &name, frame, size, ppp, back);
            self.preview_view = (origin, zoom, size);
            let tex = ui
                .ctx()
                .load_texture("library preview", image, TextureOptions::LINEAR);
            self.preview = Some((tex, name.clone()));
        }
        if let Some((t, _)) = &self.preview {
            ui.painter().image(
                t.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        // Show Grid: the document's grid over a symbol's preview, at the preview's scale.
        if self.preview_grid {
            let ((ox, oy), zoom, [w, h]) = self.preview_view;
            let (step, step_y) = s.doc.dom.grid_spacing();
            let (step, step_y) = (step.max(1.0), step_y.max(1.0));
            let x =
                |v: f64| rect.left() + ((v - ox) * zoom / w.max(1) as f64) as f32 * rect.width();
            let y =
                |v: f64| rect.top() + ((v - oy) * zoom / h.max(1) as f64) as f32 * rect.height();
            let painter = ui.painter_at(rect);
            let stroke = egui::Stroke::new(1.0, Color32::from_gray(0xC8));
            let span = w.max(1) as f64 / zoom.max(1e-6);
            let (mut gx, mut gy) = ((ox / step).floor() * step, (oy / step_y).floor() * step_y);
            while gx <= ox + span {
                painter.line_segment(
                    [pos2(x(gx), rect.top()), pos2(x(gx), rect.bottom())],
                    stroke,
                );
                gx += step;
            }
            let span_y = h.max(1) as f64 / zoom.max(1e-6);
            while gy <= oy + span_y {
                painter.line_segment(
                    [pos2(rect.left(), y(gy)), pos2(rect.right(), y(gy))],
                    stroke,
                );
                gy += step_y;
            }
        }
        // A symbol with 9-slice scaling shows its guides (legacy 3 help).
        if let Some(g) = ide_command::library::scale_grid(&s.doc, &name) {
            let ((ox, oy), zoom, [w, h]) = self.preview_view;
            let x =
                |v: f64| rect.left() + ((v - ox) * zoom / w.max(1) as f64) as f32 * rect.width();
            let y =
                |v: f64| rect.top() + ((v - oy) * zoom / h.max(1) as f64) as f32 * rect.height();
            let stroke = egui::Stroke::new(1.0, Color32::from_gray(0x40));
            let painter = ui.painter_at(rect);
            for (i, &v) in g.iter().enumerate() {
                let ends = if i.is_multiple_of(2) {
                    [pos2(x(v), rect.top()), pos2(x(v), rect.bottom())]
                } else {
                    [pos2(rect.left(), y(v)), pos2(rect.right(), y(v))]
                };
                painter.extend(egui::Shape::dashed_line(&ends, stroke, 4.0, 3.0));
            }
        }
        // A symbol of several frames: Stop and Play buttons at the top right.
        if frames > 1 {
            let play = Rect::from_min_size(
                pos2(rect.right() - 18.0, rect.top() + 2.0),
                vec2(14.0, 12.0),
            );
            let stop = play.translate(vec2(-16.0, 0.0));
            let r_play = ui.interact(play, ui.id().with("lib-sym-play"), egui::Sense::click());
            let r_stop = ui.interact(stop, ui.id().with("lib-sym-stop"), egui::Sense::click());
            let ink = Color32::from_gray(0x40);
            let painter = ui.painter();
            painter.add(egui::Shape::convex_polygon(
                vec![
                    pos2(play.left() + 3.0, play.top() + 2.0),
                    pos2(play.right() - 3.0, play.center().y),
                    pos2(play.left() + 3.0, play.bottom() - 2.0),
                ],
                ink,
                egui::Stroke::NONE,
            ));
            painter.rect_filled(stop.shrink(3.0), 0.0, ink);
            if r_play.on_hover_text("Play").clicked() {
                self.playing = Some((name.clone(), web_time::Instant::now()));
            }
            if r_stop.on_hover_text("Stop").clicked() {
                self.playing = None;
            }
        }
        ui.painter().rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );
    }
}

/// The frame count of symbol `name`'s timeline.
fn symbol_frames(s: &Session, name: &str) -> u32 {
    ide_command::frames::frame_count(&s.doc, &TimelineRef::Symbol(name.to_owned()))
}

impl LibraryPanel {
    /// A sound's preview (`library-preview.png`): a waveform per channel, with play and
    /// stop buttons at the top right.
    fn sound_preview(&mut self, ui: &mut egui::Ui, s: &mut Session, name: &str, rect: Rect) {
        let painter = ui.painter_at(rect);
        if let Some(w) = crate::sound::wave(&s.doc, name) {
            let n = w.channels().max(1);
            let h = (rect.height() - 16.0) / n as f32;
            for c in 0..n {
                let lane = Rect::from_min_size(
                    pos2(rect.left(), rect.top() + 16.0 + h * c as f32),
                    vec2(rect.width(), h),
                );
                w.draw(
                    &painter,
                    lane.shrink2(vec2(2.0, 6.0)),
                    c,
                    0.0,
                    w.pcm.frames() as f64,
                    crate::sound::WAVE,
                );
            }
        }
        if self
            .player
            .as_ref()
            .is_some_and(ide_player::preview::SoundPreview::finished)
        {
            self.player = None;
        }
        let play = Rect::from_min_size(
            pos2(rect.right() - 18.0, rect.top() + 2.0),
            vec2(14.0, 12.0),
        );
        let stop = play.translate(vec2(-16.0, 0.0));
        let r_play = ui.interact(play, ui.id().with("lib-play"), egui::Sense::click());
        let r_stop = ui.interact(stop, ui.id().with("lib-stop"), egui::Sense::click());
        let ink = Color32::from_gray(0x40);
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(play.left() + 3.0, play.top() + 2.0),
                pos2(play.right() - 3.0, play.center().y),
                pos2(play.left() + 3.0, play.bottom() - 2.0),
            ],
            ink,
            egui::Stroke::NONE,
        ));
        painter.rect_filled(stop.shrink(3.0), 0.0, ink);
        if r_play.on_hover_text("Play").clicked() {
            self.player = crate::sound::play(&s.doc, name, None);
        }
        if r_stop.on_hover_text("Stop").clicked() {
            self.player = None;
        }
        if self.player.is_some() {
            ui.ctx().request_repaint();
        }
    }

    /// A bitmap item's preview: the image fitted into `rect`, over white.
    fn bitmap_preview(&mut self, ui: &mut egui::Ui, s: &mut Session, name: &str, rect: Rect) {
        if self.preview.as_ref().is_none_or(|(_, n)| n != name) {
            // An embedded video: its first frame.
            let Some((w, h, px)) = s
                .renderer
                .bitmap_pixels(name)
                .or_else(|| s.renderer.video_pixels(name, 0))
            else {
                return;
            };
            if w == 0 || h == 0 {
                return;
            }
            let pixels = px
                .iter()
                .map(|&v| {
                    // Premultiplied over white.
                    let a = v >> 24;
                    let c = |sh: u32| (((v >> sh) & 0xFF) + (255 - a)).min(255) as u8;
                    Color32::from_rgb(c(16), c(8), c(0))
                })
                .collect();
            let image = egui::ColorImage::new([w as usize, h as usize], pixels);
            let tex = ui
                .ctx()
                .load_texture("library preview", image, TextureOptions::LINEAR);
            self.preview = Some((tex, name.to_owned()));
        }
        if let Some((t, _)) = &self.preview {
            let size = t.size_vec2();
            let k = (rect.width() / size.x).min(rect.height() / size.y).min(1.0) * 0.95;
            let r = Rect::from_center_size(rect.center(), size * k);
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }
}

struct Tree<'a> {
    s: &'a mut Session,
    picked: &'a mut Option<Pick>,
    action: &'a mut Option<Action>,
    rename: &'a mut Option<(String, String)>,
    folders: &'a [String],
    clip: bool,
    cols: &'a Cols,
    /// The document shown is another open one (its window group).
    foreign: Option<u64>,
    /// The panel's `LibraryPanel::key`.
    key: u32,
    icons: &'a mut std::collections::HashMap<String, egui::TextureHandle>,
    rows: &'a mut Vec<RowAt>,
    hit: &'a mut Option<(String, Hit)>,
    /// The selected items, and a row to scroll to.
    selection: &'a [String],
    reveal: Option<&'a str>,
}

/// The rows from `a` to `b`, both included (`b` alone when `a` isn't shown).
fn range(rows: &[RowAt], a: &str, b: &str) -> Vec<String> {
    let at = |n: &str| rows.iter().position(|r| r.name == n);
    let Some(to) = at(b) else { return Vec::new() };
    let from = at(a).unwrap_or(to);
    rows[from.min(to)..=from.max(to)]
        .iter()
        .map(|r| r.name.clone())
        .collect()
}

/// Every row's full name in the order shown with every folder open.
fn flat_order(node: &Node, prefix: &str, cols: &Cols, out: &mut Vec<String>) {
    let mut rows: Vec<(String, Option<&Node>)> = node
        .folders
        .iter()
        .map(|(n, c)| (join(prefix, n), Some(c)))
        .chain(node.items.iter().map(|it| (it.name.clone(), None)))
        .collect();
    rows.sort_by(|a, b| cols.order(&a.0, &b.0));
    for (path, child) in rows {
        out.push(path.clone());
        if let Some(c) = child {
            flat_order(c, &path, cols, out);
        }
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}/{name}")
    }
}

impl Tree<'_> {
    /// The search's matches, without their folders (a folder that matches has no arrow).
    fn flat(&mut self, ui: &mut egui::Ui, names: &[String], all: &[Item]) {
        for n in names {
            if let Some(it) = all.iter().find(|i| &i.name == n) {
                self.item_row(ui, it);
                continue;
            }
            if self.renaming(ui, n) {
                continue;
            }
            let short = n.rsplit('/').next().unwrap_or(n);
            let selected = self.selection.contains(n);
            let right = self.cols.name_right();
            let (icon, (r, cut)) = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    (
                        icons::glyph(ui, Icon::LibFolder, "Folder"),
                        crate::table::selectable_cell(ui, selected, short, right),
                    )
                })
                .inner;
            let r = if cut { r.on_hover_text(short) } else { r };
            let r = self.row(&r, &icon, n, Some(false), true);
            self.cols.cells(ui, r.rect, n);
            self.menu(&r, n, "Folder");
        }
    }

    /// Row `name` as drawn (`r` its name, `icon`): picked, dragged (`drag`: it can be) and
    /// its name double-clicked to rename it. Returns the name's response.
    fn row(
        &mut self,
        r: &egui::Response,
        icon: &egui::Response,
        name: &str,
        open: Option<bool>,
        drag: bool,
    ) -> egui::Response {
        let r = r.interact(egui::Sense::click_and_drag());
        let icon = icon.interact(egui::Sense::click_and_drag());
        self.rows.push(RowAt {
            name: name.to_owned(),
            at: r.rect,
            open,
        });
        if self.reveal == Some(name) {
            r.scroll_to_me(None);
        }
        if r.clicked() || icon.clicked() {
            let m = r.ctx.input(|i| i.modifiers);
            *self.hit = Some((name.to_owned(), Hit::Pick(m)));
        }
        if r.secondary_clicked() || icon.secondary_clicked() {
            *self.hit = Some((name.to_owned(), Hit::Hold));
        }
        if drag && (r.drag_started() || icon.drag_started()) {
            *self.hit = Some((name.to_owned(), Hit::Hold));
            let names = if self.selection.iter().any(|n| n == name) {
                self.selection.to_vec()
            } else {
                vec![name.to_owned()]
            };
            match self.foreign {
                Some(g) => egui::DragAndDrop::set_payload(
                    &r.ctx,
                    crate::extlib::LibDrag {
                        from: crate::extlib::Source::Document(g),
                        name: name.to_owned(),
                        names,
                    },
                ),
                None => egui::DragAndDrop::set_payload(&r.ctx, LibItems(names)),
            }
        }
        let plain = r.ctx.input(|i| i.modifiers.is_none());
        if r.double_clicked() && plain {
            *self.picked = Some(Pick::Rename(name.to_owned()));
        }
        r
    }

    /// The rename field for `name` if it is being renamed; true while it is.
    fn renaming(&mut self, ui: &mut egui::Ui, name: &str) -> bool {
        let Some((n, text)) = self.rename.as_mut().filter(|(n, _)| n == name) else {
            return false;
        };
        let id = egui::Id::new(("library-rename", self.key, n.as_str()));
        let end =
            crate::theme::rename_field(ui, |ui| ui.add(egui::TextEdit::singleline(text).id(id)));
        if let Some(end) = end {
            let to = text.trim().to_owned();
            let short = n.rsplit('/').next().unwrap_or(n);
            if end == crate::theme::RenameEnd::Commit && !to.is_empty() && to != short {
                *self.action = Some(Action::Lib(LibraryAction::Rename(n.clone(), to)));
            }
            *self.rename = None;
        }
        true
    }

    /// The item's context menu, legacy 5.5's for its kind.
    fn menu(&mut self, r: &egui::Response, name: &str, kind: &str) {
        // Items of several kinds have the short menu. (Looked up only for a menu that is open: not
        // for every row.)
        r.context_menu(|ui| {
            let mixed = self.selection.len() > 1
                && self.selection.iter().any(|n| n == name)
                && (self.selection.iter()).any(|n| kind_of(self.s, n) != Some(kind));
            let entries = if mixed {
                SEVERAL
            } else {
                context_entries(kind)
            };
            for l in CLIPBOARD.iter().chain(entries) {
                if let Some(p) = entry(
                    ui,
                    self.s,
                    l,
                    Some(name),
                    Some(kind),
                    self.folders,
                    self.clip,
                ) {
                    *self.picked = Some(p);
                }
            }
        });
    }

    /// One level of the tree: folders and items sorted together by name, as legacy 5.5 lists them.
    fn tree(&mut self, ui: &mut egui::Ui, node: &Node, prefix: &str) {
        enum Row<'a> {
            Folder(&'a String, &'a Node),
            Item(&'a Item),
        }
        let mut rows: Vec<(String, Row)> = node
            .folders
            .iter()
            .map(|(n, c)| (join(prefix, n), Row::Folder(n, c)))
            .chain(node.items.iter().map(|it| (it.name.clone(), Row::Item(it))))
            .collect();
        rows.sort_by(|a, b| self.cols.order(&a.0, &b.0));
        for (_, row) in rows {
            match row {
                Row::Folder(name, child) => self.folder_row(ui, name, child, prefix),
                Row::Item(it) => self.item_row(ui, it),
            }
        }
    }

    fn folder_row(&mut self, ui: &mut egui::Ui, name: &String, child: &Node, prefix: &str) {
        {
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if self.renaming(ui, &path) {
                return;
            }
            let selected = self.selection.contains(&path);
            let id = folder_id(self.key, &path);
            let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            );
            let open = state.is_open();
            // Its place among the rows, before its contents'.
            let place = self.rows.len();
            let (_, header, _) = state
                .show_header(ui, |ui| {
                    (
                        icons::glyph(ui, Icon::LibFolder, "Folder"),
                        crate::table::selectable_cell(ui, selected, name, self.cols.name_right()),
                    )
                })
                .body(|ui| self.tree(ui, child, &path));
            let (icon, (r, cut)) = header.inner;
            let r = if cut {
                r.on_hover_text(name.as_str())
            } else {
                r
            };
            self.cols.cells(ui, header.response.rect, &path);
            let r = self.row(&r, &icon, &path, Some(open), true);
            if let Some(at) = self.rows.pop() {
                self.rows.insert(place, at);
            }
            // Its icon double-clicked opens or closes it.
            if icon
                .interact(egui::Sense::click_and_drag())
                .double_clicked()
            {
                *self.picked = Some(Pick::Folders(Some(path.clone()), !open));
            }
            self.menu(&r, &path, "Folder");
        }
    }

    /// A component's icon in its row: the icon menu's choice, or its custom picture.
    fn component_glyph(&mut self, ui: &mut egui::Ui, pic: ComponentPic) -> egui::Response {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        match pic {
            ComponentPic::Named(id) => {
                crate::library_tools::paint_component_icon(ui.painter(), r, id);
            }
            ComponentPic::Custom {
                href,
                width,
                height,
            } => {
                let tex = match self.icons.get(&href) {
                    Some(t) => Some(t.clone()),
                    None => {
                        let px = self.s.doc.other.get(&format!("bin/{href}"));
                        px.filter(|b| b.len() == (width * height * 4) as usize)
                            .map(|b| {
                                let rgba: Vec<u8> = b
                                    .as_chunks::<4>()
                                    .0
                                    .iter()
                                    .flat_map(|c| [c[2], c[1], c[0], c[3]])
                                    .collect();
                                let img = egui::ColorImage::from_rgba_unmultiplied(
                                    [width as usize, height as usize],
                                    &rgba,
                                );
                                let t = ui.ctx().load_texture(
                                    format!("component icon {href}"),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                );
                                self.icons.insert(href.clone(), t.clone());
                                t
                            })
                    }
                };
                match tex {
                    Some(t) => {
                        ui.painter().image(
                            t.id(),
                            r,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    None => crate::library_tools::paint_component_icon(ui.painter(), r, 0),
                }
            }
        }
        resp
    }

    fn item_row(&mut self, ui: &mut egui::Ui, it: &Item) {
        {
            if self.renaming(ui, &it.name) {
                return;
            }
            let short = it.name.rsplit('/').next().unwrap_or(&it.name);
            let selected = self.selection.contains(&it.name);
            let symbol = matches!(it.kind, "Graphic" | "Button" | "Movie Clip");
            let right = self.cols.name_right();
            let (icon, (r, cut)) = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let icon = match it.pic.clone() {
                        Some(pic) => self.component_glyph(ui, pic),
                        None => icons::glyph(ui, icon(it.kind), it.kind),
                    };
                    (
                        icon,
                        crate::table::selectable_cell(ui, selected, short, right),
                    )
                })
                .inner;
            // The kind as its tooltip; a name cut short shows in full above it.
            let tip = if cut {
                format!("{short}\n{}", it.kind)
            } else {
                it.kind.to_owned()
            };
            let r = r.on_hover_text(tip);
            let r = self.row(&r, &icon, &it.name, None, it.kind != "Font");
            self.cols.cells(ui, r.rect, &it.name);
            // Its icon double-clicked: a symbol is edited, the rest show their properties (legacy 3
            // help).
            if icon
                .interact(egui::Sense::click_and_drag())
                .double_clicked()
            {
                *self.action = if symbol {
                    Some(Action::Edit(it.name.clone()))
                } else {
                    properties_of(Some(it.kind), it.name.clone())
                };
            }
            self.menu(&r, &it.name, it.kind);
        }
    }
}

/// Symbol `name` drawn to fit `size` (texture pixels) on `back`, as the Library's preview
/// shows it: its drawn bounds found first, then scaled to fit (at most 4× at `ppp`), centred.
/// Returns the image and its view's top-left and zoom.
pub fn symbol_preview(
    r: &mut ide_render::Renderer,
    name: &str,
    size: [usize; 2],
    ppp: f32,
    back: Color32,
) -> (egui::ColorImage, (f64, f64), f64) {
    symbol_preview_at(r, name, 0, size, ppp, back)
}

/// [`symbol_preview`] of frame `frame` (Play), framed as the first frame is.
pub fn symbol_preview_at(
    r: &mut ide_render::Renderer,
    name: &str,
    frame: u32,
    size: [usize; 2],
    ppp: f32,
    back: Color32,
) -> (egui::ColorImage, (f64, f64), f64) {
    let t = TimelineRef::Symbol(name.to_owned());
    let bg = ide_render::Rgba::new(0xFE, 0xFE, 0xFD, 255);
    // First pass: find the drawn bounds around the registration point.
    let probe = View {
        width: 1024,
        height: 1024,
        zoom: 0.5,
        origin: (-1024.0, -1024.0),
        aa_n: 1,
        background: bg,
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let img = r.render(&t, 0, &probe);
    let key = 0xFF00_0000 | 0xFE_FEFD;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (i, &px) in img.argb.iter().enumerate() {
        if px != key {
            let (x, y) = (i as u32 % img.width, i as u32 / img.width);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    let (ox, oy, w, h) = if x0 < x1 {
        (
            f64::from(x0) * 2.0 - 1024.0,
            f64::from(y0) * 2.0 - 1024.0,
            f64::from(x1 - x0) * 2.0,
            f64::from(y1 - y0) * 2.0,
        )
    } else {
        (-50.0, -50.0, 100.0, 100.0)
    };
    let zoom = (size[0] as f64 / w)
        .min(size[1] as f64 / h)
        .min(4.0 * f64::from(ppp))
        * 0.9;
    let view = View {
        width: size[0] as u32,
        height: size[1] as u32,
        zoom,
        origin: (
            ox + w / 2.0 - size[0] as f64 / (2.0 * zoom),
            oy + h / 2.0 - size[1] as f64 / (2.0 * zoom),
        ),
        aa_n: 4,
        background: ide_render::Rgba::new(back.r(), back.g(), back.b(), 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let img = r.render(&t, frame, &view);
    let pixels = img
        .argb
        .iter()
        .map(|&v| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
        .collect();
    (egui::ColorImage::new(size, pixels), view.origin, zoom)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bitmap's menu has Edit before Edit with…; a media item's Edit needs its source file (a
    /// video whose source isn't there has it greyed).
    /// The panel alone in a window, worked with the pointer and keys.
    struct Rig {
        ctx: egui::Context,
        panel: LibraryPanel,
        s: Session,
        time: f64,
        modifiers: egui::Modifiers,
    }

    impl Rig {
        fn new(script: &str) -> Rig {
            let doc = ide_model::Document::new_blank("t");
            let mut s = Session::new("t".into(), doc, None);
            s.run_jsfl(script).unwrap();
            let mut rig = Rig {
                ctx: egui::Context::default(),
                panel: LibraryPanel::default(),
                s,
                time: 0.0,
                modifiers: egui::Modifiers::NONE,
            };
            rig.frame(Vec::new());
            rig.frame(Vec::new());
            rig
        }

        fn frame(&mut self, mut events: Vec<egui::Event>) -> Option<Action> {
            self.time += 0.05;
            events.insert(0, egui::Event::ModifiersChanged(self.modifiers));
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(700.0, 700.0),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut action = None;
            let mut out = self.ctx.clone().run_ui(input, |ui| {
                take_keys(ui.ctx());
                action = self.panel.show(ui, &mut self.s);
            });
            out.textures_delta.clear();
            action
        }

        /// The app's part for what this panel does itself.
        fn act(&mut self, a: Option<Action>) {
            if let Some(Action::Lib(a)) = a {
                self.s.library_action(a).unwrap();
            }
            self.frame(Vec::new());
        }

        fn at(&self, row: &str) -> egui::Pos2 {
            self.rect(row).center()
        }

        fn rect(&self, row: &str) -> Rect {
            self.panel.shown.iter().find(|r| r.0 == row).unwrap().1
        }

        fn button(&self, pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: self.modifiers,
                },
            ]
        }

        fn click(&mut self, pos: egui::Pos2, modifiers: egui::Modifiers) -> Option<Action> {
            self.time += 1.0;
            self.modifiers = modifiers;
            let (down, up) = (self.button(pos, true), self.button(pos, false));
            self.frame(down);
            let a = self.frame(up);
            self.modifiers = egui::Modifiers::NONE;
            self.frame(Vec::new());
            a
        }

        /// Dragged from `a` to `b`: what dropping there asks for.
        fn drag(&mut self, a: egui::Pos2, b: egui::Pos2) -> Option<Action> {
            self.time += 1.0;
            let down = self.button(a, true);
            self.frame(down);
            for t in [0.3, 0.6, 1.0] {
                self.frame(vec![egui::Event::PointerMoved(a + (b - a) * t)]);
            }
            let up = self.button(b, false);
            self.frame(up)
        }

        fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> Option<Action> {
            self.modifiers = modifiers;
            let a = self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }]);
            self.modifiers = egui::Modifiers::NONE;
            self.frame(Vec::new());
            a
        }

        fn selected(&self) -> Vec<String> {
            let mut v = self.s.library_selection();
            v.sort();
            v
        }
    }

    const ITEMS: &str = "var L = fl.getDocumentDOM().library;\n\
        L.newFolder('F1'); L.newFolder('F2');\n\
        L.addNewItem('movie clip', 'A'); L.addNewItem('movie clip', 'B');\n\
        L.addNewItem('button', 'Btn'); L.addNewItem('movie clip', 'C');\n\
        L.addNewItem('movie clip', 'D');\n\
        L.addNewItem('movie clip', 'F1/A'); L.addNewItem('movie clip', 'F1/X');";

    /// Shift, Ctrl and plain clicks, and the rows dragged together into a folder, out of one and
    /// onto another item.
    #[test]
    fn several_items_and_folders() {
        let mut g = Rig::new(ITEMS);
        let none = egui::Modifiers::NONE;
        g.click(g.at("A"), none);
        assert_eq!(g.selected(), ["A"]);
        g.click(g.at("C"), egui::Modifiers::SHIFT);
        assert_eq!(g.selected(), ["A", "B", "Btn", "C"]);
        g.click(g.at("Btn"), egui::Modifiers::COMMAND);
        g.click(g.at("A"), egui::Modifiers::COMMAND);
        assert_eq!(g.selected(), ["B", "C"]);
        // A press on one of them drags both, into the folder, which is selected then.
        let a = g.drag(g.at("B"), g.at("F2"));
        assert!(matches!(
            &a,
            Some(Action::Lib(LibraryAction::MoveToFolder(f, n, false))) if f == "F2" && n.len() == 2
        ));
        g.act(a);
        assert!(g.s.symbol_names().contains(&"F2/B".to_owned()));
        assert!(g.s.symbol_names().contains(&"F2/C".to_owned()));
        assert_eq!(
            g.s.history.done().last().unwrap().label,
            "Move Library Item"
        );
        assert_eq!(g.selected(), ["F2"]);
        // One not selected goes alone; a name taken there asks.
        let a = g.drag(g.at("A"), g.at("F1"));
        assert!(matches!(&a, Some(Action::MoveAsk(f, n)) if f == "F1" && n == &["A"]));
        // Out to the empty part of the list: the top.
        fold(&g.ctx, 0, "F1", true);
        g.time += 5.0;
        for _ in 0..20 {
            g.frame(Vec::new());
        }
        let a = g.drag(g.at("F1/X"), egui::pos2(60.0, 600.0));
        g.act(a);
        assert!(g.s.symbol_names().contains(&"X".to_owned()));
        // Onto an item in a folder: that folder.
        let a = g.drag(g.at("D"), g.at("F1/A"));
        g.act(a);
        assert!(g.s.symbol_names().contains(&"F1/D".to_owned()));
        assert_eq!(g.selected(), ["F1/D"]);
        // Where it is already: nothing.
        assert!(g.drag(g.at("F1/D"), g.at("F1")).is_none());
    }

    /// The list's keys, only with its focus.
    #[test]
    fn list_keys() {
        let mut g = Rig::new(ITEMS);
        let none = egui::Modifiers::NONE;
        g.s.selected_item = Some("A".into());
        g.key(egui::Key::ArrowDown, none);
        assert_eq!(g.selected(), ["A"]);
        g.click(g.at("D"), none);
        g.key(egui::Key::ArrowDown, none);
        assert_eq!(g.selected(), ["F1"]);
        g.key(egui::Key::ArrowRight, none);
        g.time += 5.0;
        for _ in 0..20 {
            g.frame(Vec::new());
        }
        g.key(egui::Key::ArrowDown, none);
        assert_eq!(g.selected(), ["F1/A"]);
        g.key(egui::Key::ArrowDown, egui::Modifiers::SHIFT);
        assert_eq!(g.selected(), ["F1/A", "F1/X"]);
        g.key(egui::Key::ArrowLeft, none);
        assert!(g.selected().is_empty());
        // Copy and Paste ask for the library's; Delete takes the selected ones.
        g.click(g.at("B"), none);
        g.frame(vec![egui::Event::Copy]);
        assert_eq!(g.panel.clip.as_ref().unwrap().1, ["B"]);
        let a = g.frame(vec![egui::Event::Paste("x".into())]);
        assert!(matches!(a, Some(Action::Paste(..))));
        let a = g.key(egui::Key::Backspace, none);
        g.act(a);
        assert!(!g.s.symbol_names().contains(&"B".to_owned()));
    }

    /// A double-click renames on the name; on the icon it edits a symbol or opens a folder.
    #[test]
    fn double_clicks() {
        let mut g = Rig::new(ITEMS);
        let twice = |g: &mut Rig, p: egui::Pos2| {
            g.time += 1.0;
            let mut a = None;
            for _ in 0..2 {
                let (down, up) = (g.button(p, true), g.button(p, false));
                g.frame(down);
                a = g.frame(up);
            }
            g.frame(Vec::new());
            a
        };
        let p = g.at("B");
        let icon = egui::pos2(g.rect("B").left() - 10.0, p.y);
        assert!(twice(&mut g, p).is_none());
        assert_eq!(g.panel.rename.take().unwrap().0, "B");
        g.frame(Vec::new());
        let a = twice(&mut g, icon);
        assert!(matches!(&a, Some(Action::Edit(n)) if n == "B"), "{a:?}");
        let p = g.at("F1");
        let icon = egui::pos2(g.rect("F1").left() - 10.0, p.y);
        twice(&mut g, p);
        assert_eq!(g.panel.rename.take().unwrap().0, "F1");
        g.frame(Vec::new());
        let open = |g: &Rig| g.panel.shown.iter().any(|r| r.0 == "F1/A");
        assert!(!open(&g));
        twice(&mut g, icon);
        assert!(open(&g));
    }

    /// The probe's library: rows, columns and the order after each header click there, ties kept in
    /// the order shown before the click.
    #[test]
    fn sort_and_search_as_legacy() {
        let rows: [(&str, &str, &'static str, usize, Option<u64>); 8] = [
            ("Ball", "Zap", "Movie Clip", 3, Some(120)),
            ("ball two", "", "Movie Clip", 0, Some(60)),
            ("Btn", "", "Button", 0, Some(60)),
            ("pic.png", "", "Bitmap", 0, Some(60)),
            ("Shapes", "", "Folder", 0, None),
            ("Shapes/Box", "", "Graphic", 1, Some(60)),
            ("Shapes/Inner", "", "Folder", 0, None),
            ("Shapes/Inner/Tiny", "", "Graphic", 0, Some(60)),
        ];
        let mut root = Node::default();
        let mut keys = std::collections::HashMap::new();
        for (name, linkage, kind, count, date) in rows {
            let parts: Vec<&str> = name.split('/').collect();
            let mut n = &mut root;
            let folder = kind == "Folder";
            let upto = if folder { parts.len() } else { parts.len() - 1 };
            for p in &parts[..upto] {
                n = n.folders.entry((*p).to_owned()).or_default();
            }
            if !folder {
                n.items.push(Item {
                    name: name.into(),
                    kind,
                    pic: None,
                });
            }
            keys.insert(
                name.to_owned(),
                RowKey {
                    name: parts.last().unwrap().to_lowercase(),
                    linkage: linkage.into(),
                    count,
                    date,
                    kind,
                    folder,
                },
            );
        }
        let mut cols = Cols {
            keys: keys.into(),
            sort: (Col::Name, true),
            tie: Default::default(),
            x0: 0.0,
            widths: crate::table::Columns::load(
                &egui::Context::default(),
                "library",
                &COLUMNS.map(|c| c.2),
            ),
        };
        let shown = |cols: &Cols| {
            let mut v = Vec::new();
            flat_order(&root, "", cols, &mut v);
            v.into_iter()
                .filter(|n| !n.contains('/'))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let click = |cols: &mut Cols, col: Col| {
            let mut order = Vec::new();
            flat_order(&root, "", cols, &mut order);
            cols.tie = order.into_iter().enumerate().map(|(i, n)| (n, i)).collect();
            let dir = if col == cols.sort.0 {
                !cols.sort.1
            } else {
                cols.sort.1
            };
            cols.sort = (col, dir);
        };
        assert_eq!(shown(&cols), "Ball, ball two, Btn, pic.png, Shapes");
        click(&mut cols, Col::Name);
        assert_eq!(shown(&cols), "Shapes, pic.png, Btn, ball two, Ball");
        // Another column keeps ▼: the class first, the rest as they were.
        click(&mut cols, Col::Linkage);
        assert_eq!(shown(&cols), "Ball, Shapes, pic.png, Btn, ball two");
        click(&mut cols, Col::Linkage);
        assert_eq!(shown(&cols), "Shapes, pic.png, Btn, ball two, Ball");
        click(&mut cols, Col::Name);
        assert_eq!(shown(&cols), "Ball, ball two, Btn, pic.png, Shapes");
        click(&mut cols, Col::Type);
        assert_eq!(shown(&cols), "pic.png, Btn, Shapes, Ball, ball two");
        click(&mut cols, Col::Type);
        assert_eq!(shown(&cols), "Ball, ball two, Shapes, Btn, pic.png");
        // Folders count 0.
        click(&mut cols, Col::Count);
        assert_eq!(shown(&cols), "Ball, ball two, Shapes, Btn, pic.png");
        // Folders' blank dates are the greatest.
        click(&mut cols, Col::Date);
        assert_eq!(shown(&cols), "Shapes, Ball, ball two, Btn, pic.png");
        // Then Name and AS Linkage (▼ kept), Date twice: ▲ with ties from before.
        click(&mut cols, Col::Name);
        assert_eq!(shown(&cols), "Shapes, pic.png, Btn, ball two, Ball");
        click(&mut cols, Col::Linkage);
        assert_eq!(shown(&cols), "Ball, Shapes, pic.png, Btn, ball two");
        click(&mut cols, Col::Date);
        click(&mut cols, Col::Date);
        assert_eq!(shown(&cols), "pic.png, Btn, ball two, Ball, Shapes");
        // The search: own names only.
        assert!(matches_search("Shapes/Inner", "inner"));
        assert!(!matches_search("Shapes/Inner/Tiny", "inner"));
        assert_eq!(found_label(1), "1 item found");
        assert_eq!(found_label(0), "0 items found");
    }
}
