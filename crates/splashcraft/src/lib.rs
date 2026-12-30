//! SplashCraft: the application shell (PLAN §10). Desktop entry is `main.rs`; the browser
//! entry is [`web::start`].
//!
//! M2 scope: a read-only viewer in legacy 5.5 "Essentials" layout. Open an XFL-format FLA (or XFL
//! folder), see the stage drawn as legacy 5.5 publishes it, play it, browse the Timeline and the
//! Library, enter symbols (Edit Symbol), switch scenes, zoom and scroll. Editing comes in M3.

mod about;
mod actions;
mod actions_toolbox;
mod app;
mod as_api;
mod behaviors_panel;
mod code_color;
mod code_hints;
mod color;
mod color_picker;
mod component_inspector;
mod cue_dialog;
mod cue_points_ui;
mod cursors;
mod deco_ui;
mod dock;
mod ease_dialog;
mod export_ui;
pub mod ext_tools;
mod extlib;
mod file_dialog;
mod file_info;
mod files_panel;
mod filters_ui;
mod find_replace;
mod flv_stage;
mod font_embed;
mod font_mapping;
#[cfg(not(target_arch = "wasm32"))]
pub mod fonts_native;
mod help;
mod icons;
pub mod jsfl;
#[cfg(not(target_arch = "wasm32"))]
mod jsfl_events;
mod kept;
mod library;
mod library_tools;
mod manuals;
mod modal;
mod motion_editor;
mod motion_presets;
mod movie_explorer;
mod new_document;
#[cfg(not(target_arch = "wasm32"))]
pub mod opened;
mod output;
mod panels;
mod prefs;
mod project;
mod project_panel;
mod properties;
mod publish_settings;
mod range_field;
mod recovery;
mod save_prompt;
mod save_template;
mod script_assist;
mod scripts_panel;
pub mod session;
mod shortcuts;
mod snippets;
mod sound;
mod spelling;
mod stage;
mod stage_menu;
mod stage_sound;
mod starter_templates;
mod strings_panel;
mod swatch_popup;
mod swf_contents;
mod swf_panels;
mod table;
mod test_movie;
pub mod theme;
mod timeline;
mod tool_settings;
mod tools_custom;
mod warnings;
mod wasm_import;
mod welcome;
mod xmlui_ui;

use crate::modal::{DialogButton as _, ShowModal as _};
use std::sync::{Arc, mpsc};

pub use app::command::GoTo;
pub use app::command::Magnify;
use app::command::*;
use app::documents::*;
use app::edit_dialogs::*;
use app::frame::*;
use app::keys::*;
use app::library_dialogs::*;
use app::menus::*;
use app::panes::*;
#[cfg(not(target_arch = "wasm32"))]
use app::publishing::*;
use app::saving::*;
#[cfg(not(target_arch = "wasm32"))]
pub use app::scripts::commands_dir;
use app::scripts::*;
use app::shape_dialogs::*;
use app::tools_pane::*;
use app::video_dialogs::*;
use app::workspaces::*;
use file_dialog::OpenDialog;
use ide_render::fonts::FontDb;
use session::{FrameAction, Session};
#[cfg(not(target_arch = "wasm32"))]
pub use xmlui_ui::script_publish_options;

static CAPS_LOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The Caps Lock key was pressed in a SplashCraft window (the event loop's report).
pub fn caps_lock_pressed() {
    CAPS_LOCK.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
}

static PASTE_KEY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Keeps the message of a panic, for what the next start says of it.
#[cfg(not(target_arch = "wasm32"))]
pub fn keep_panics() {
    recovery::keep_panics();
}

/// Ctrl+V was pressed in a SplashCraft window (the event loop's report): egui tells of it only
/// when the system clipboard holds text.
pub fn paste_pressed() {
    PASTE_KEY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// What the system clipboard says after SplashCraft's own Copy of stage elements, frames or
/// library items, which stay in the application.
fn own_clip_text(t: &str) -> bool {
    ["selection", "frames", "library items"]
        .iter()
        .any(|k| t == format!("{PRODUCT} {k}"))
}

/// Caps Lock, which makes the Pen's nib and crosshair change places: on macOS whether it is
/// on, elsewhere whether it was pressed an odd number of times here.
fn caps_lock() -> bool {
    #[cfg(target_os = "macos")]
    return objc2_app_kit::NSEvent::modifierFlags_class()
        .contains(objc2_app_kit::NSEventModifierFlags::CapsLock);
    #[cfg(not(target_os = "macos"))]
    CAPS_LOCK.load(std::sync::atomic::Ordering::Relaxed)
}

/// What another program put on the system clipboard, if it was the last to copy: the text of
/// this frame's paste, else read (`system`) from the clipboard; `ours`: its picture is the
/// last Copy's bitmap.
fn outside_clip(ctx: &egui::Context, system: bool, ours: bool) -> Option<session::OutsideClip> {
    use session::OutsideClip;
    let pasted = ctx.input(|i| {
        i.events.iter().rev().find_map(|e| match e {
            egui::Event::Paste(t) if !t.is_empty() => Some(t.clone()),
            _ => None,
        })
    });
    if let Some(t) = pasted {
        return (!own_clip_text(&t)).then_some(OutsideClip::Text(t));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if system && let Ok(mut cb) = arboard::Clipboard::new() {
        match cb.get_text() {
            Ok(t) if !t.is_empty() => {
                return (!own_clip_text(&t)).then_some(OutsideClip::Text(t));
            }
            _ if ours => {}
            _ => {
                return cb.get_image().ok().map(|i| {
                    OutsideClip::Picture(i.width as u32, i.height as u32, i.bytes.into_owned())
                });
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (system, ours);
    None
}

/// The product name shown to users (PLAN, naming note).
pub const PRODUCT: &str = "SplashCraft";

/// The window title's product part: the name and version, e.g. "SplashCraft 0.3.0".
pub const PRODUCT_TITLE: &str = concat!("SplashCraft ", env!("CARGO_PKG_VERSION"));

/// A document a command carries (Library ▸ Paste's source), equal when it is the same one.
#[derive(Debug, Clone)]
pub struct DocRef(pub std::sync::Arc<ide_model::Document>);

impl PartialEq for DocRef {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Now, in Unix seconds (SWF HISTORY's entries).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn unix_now() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

/// A Unix time as SWF HISTORY shows it, in local time: (`12/2/26`, `10:36 AM`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn local_when(t: i64) -> (String, String) {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(t, 0).single() {
        Some(d) => (
            d.format("%-m/%-d/%y").to_string(),
            d.format("%-I:%M %p").to_string(),
        ),
        None => (String::new(), String::new()),
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn local_when(t: i64) -> (String, String) {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(t as f64 * 1000.0));
    let h = d.get_hours();
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    (
        format!(
            "{}/{}/{:02}",
            d.get_month() + 1,
            d.get_date(),
            d.get_full_year() % 100
        ),
        format!(
            "{h12}:{:02} {}",
            d.get_minutes(),
            if h < 12 { "AM" } else { "PM" }
        ),
    )
}

/// Opens `path` in the program the system uses for it (a browser for HTML).
#[cfg(not(target_arch = "wasm32"))]
fn open_with_system(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        // Explorer rather than `cmd /C start`, which takes `&` and `%` in a name for its own.
        // In quotes, for commas; with `\`, or it opens the Documents folder.
        let mut c = std::process::Command::new("explorer");
        c.raw_arg(format!("\"{}\"", system_path(path).display()));
        c.spawn().map(drop)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(path)
            .spawn()
            .map(drop)
    }
}

/// `path` as other programs are given it: on Windows with `\` alone.
fn system_path(path: &std::path::Path) -> std::path::PathBuf {
    if cfg!(windows) {
        path.to_string_lossy().replace('/', "\\").into()
    } else {
        path.to_path_buf()
    }
}

/// Why another program didn't start. A snap or a Flatpak sees none of the computer's own.
#[cfg(not(target_arch = "wasm32"))]
fn not_started(e: std::io::Error) -> std::io::Error {
    let kind = if std::env::var_os("FLATPAK_ID").is_some() {
        "Flatpak"
    } else if std::env::var_os("SNAP").is_some() {
        "snap"
    } else {
        return e;
    };
    std::io::Error::new(
        e.kind(),
        format!(
            "{e}. The {kind} of {PRODUCT} can't start the computer's other programs by name; \
             with no program chosen, the system's own for the file opens it."
        ),
    )
}

/// What a Preferences browse is for.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
enum PrefsPick {
    Program(prefs::Editor),
    Path(prefs::PathField, publish_settings::PathPick),
}

/// A SWF waiting for its import password ([`App::swf_password`]).
struct SwfPassword {
    source: String,
    bytes: Vec<u8>,
    to_stage: bool,
    text: String,
    /// The password given was wrong: its alert is up.
    wrong: bool,
    /// Focus the field with its text selected.
    select: bool,
}

pub struct App {
    status: String,
    session: Option<Session>,
    fonts: Option<Arc<FontDb>>,
    fonts_rx: Option<mpsc::Receiver<FontDb>>,
    /// Fonts just in, for what the next frame does with them (the theme's fallbacks, Font
    /// Mapping).
    fonts_new: Option<Arc<FontDb>>,
    stage: stage::StageView,
    library: library::LibraryPanel,
    actions: actions::ActionsPanel,
    /// What the panels' fields were about in the frame before.
    fields_place: Option<kept::Place>,
    /// File ▸ Export's options dialogs' settings, and each Format menu's last choice
    /// (Export Image, Export Movie).
    export_memory: export_ui::Memory,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    export_format: [usize; 2],
    /// An export waiting on its options dialog.
    export_pending: Option<export_ui::Pending>,
    /// What the Actions panel asked for this frame.
    actions_act: Option<actions::ActionsAct>,
    /// Window ▸ Tools turned the Tools panel off.
    tools_hidden: bool,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    open: Option<OpenDialog>,
    /// Recent documents (File ▸ Open Recent, the file dialog) and folders.
    recents: file_dialog::Recents,
    /// History ▸ Save As Command, while open.
    save_command: Option<SaveCommand>,
    /// File ▸ New…'s dialog, while open.
    new_doc: Option<new_document::NewDocDialog>,
    /// The script file a command is being run from (`fl.scriptURI`).
    script_path: Option<std::path::PathBuf>,
    /// The open documents other than the active one (`session`), in tab order: the
    /// active one's tab is at `active_at` among them.
    others: Vec<Session>,
    active_at: usize,
    /// File ▸ Close All or Quit under way: once a document closes, the next one does
    /// (`true`: then quit).
    closing_all: Option<bool>,
    /// File ▸ Save as Template…'s dialog, while open.
    save_template: Option<save_template::SaveTemplate>,
    /// File ▸ Revert's confirmation is up.
    revert_prompt: bool,
    /// The unsaved-changes prompt, and what waits on its answer.
    save_prompt: Option<Discard>,
    /// What waits on a Save As the prompt started (desktop: the browser can't save yet).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    after_save: Option<Discard>,
    /// The FLA being opened, for the document it becomes.
    opening_file: Option<std::path::PathBuf>,
    /// The document being opened was converted from a binary FLA: what was left out.
    opening_converted: Option<Vec<String>>,
    /// The file [`Self::open_path`] is opening, for its alert if it can't be opened.
    open_from: Option<std::path::PathBuf>,
    /// Quitting was confirmed (or nothing needed saving): the window may close.
    quit_ok: bool,
    /// The window's close button was pressed while a field had the keyboard: quit next frame.
    quit_next: bool,
    /// Commands ▸ Manage Saved Commands, while open.
    manage_commands: Option<ManageCommands>,
    /// Text ▸ Font Embedding, while open.
    font_embed: Option<font_embed::FontEmbedDialog>,
    /// Spelling Setup's settings and dictionaries; Check Spelling and Spelling Setup
    /// while open.
    spelling: spelling::Spelling,
    /// Edit ▸ Find and Replace's panel.
    find: find_replace::FindReplace,
    /// Window ▸ Behaviors.
    behaviors: behaviors_panel::BehaviorsPanel,
    /// Window ▸ Other Panels ▸ Strings.
    strings: strings_panel::StringsPanel,
    spell_check: Option<spelling::CheckDialog>,
    spell_setup: Option<spelling::SetupDialog>,
    /// A JSFL script running on its own thread (its XMLUI dialogs shown by the app).
    #[cfg(not(target_arch = "wasm32"))]
    job: Option<xmlui_ui::Job>,
    /// The user's input while a script's listeners run ([`App::hold_input`]).
    #[cfg(not(target_arch = "wasm32"))]
    held_input: Vec<egui::Event>,
    /// Scripts that have ended but for their listeners (`fl.addEventListener`), and what
    /// those were told of last.
    #[cfg(not(target_arch = "wasm32"))]
    listening: Vec<xmlui_ui::Job>,
    #[cfg(not(target_arch = "wasm32"))]
    seen: Option<jsfl_events::Seen>,
    /// What finished scripts asked of the app (done on the next frame).
    jsfl_requests: Vec<ide_jsfl::AppRequest>,
    /// Control ▸ Loop Playback, Play All Scenes, Enable Simple Frame Actions.
    play: session::PlayOptions,
    /// Control ▸ Mute Sounds.
    mute_sounds: bool,
    /// The stage's sounds while the document plays.
    stage_audio: stage_sound::StageAudio,
    /// The file dialog for the running script's `fl.browseForFileURL` / `FolderURL`.
    #[cfg(not(target_arch = "wasm32"))]
    script_browse: Option<OpenDialog>,
    /// The History panel's selected steps (for Copy Steps and Save As Command).
    history_sel: StepSelection,
    /// Steps being replayed or pasted: the document, the one History step they become, and the
    /// script when Edit ▸ Repeat can run it again (Replay Steps).
    replaying: Option<(u64, String, Option<String>)>,
    /// What Copy Steps copied last: Paste runs it.
    copied_steps: Option<String>,
    /// Clear History's question is open.
    clear_history: bool,
    gesture: Gesture,
    right_tab: usize,
    /// The Info, Transform and Scene panels' state.
    panels: panels::Panels,
    explorer: movie_explorer::MovieExplorer,
    /// Window ▸ Project.
    project: project_panel::ProjectPanel,
    /// The Project panel's file dialog and what it is for.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    project_browse: Option<(OpenDialog, project_panel::BrowseFor)>,
    /// The document the Project panel's Export SWF opened, closed again once exported, and the
    /// one that was active before.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    project_export: Option<(u64, Option<u64>)>,
    /// The Project panel's requests from this frame, carried out after drawing.
    project_acts: Vec<project_panel::Act>,
    /// While an icon column's flyout draws its panel.
    in_flyout: bool,
    /// Window ▸ Files.
    files: files_panel::FilesPanel,
    /// Window ▸ Scripts.
    scripts: scripts_panel::ScriptsPanel,
    /// The Scripts panel's file dialog and what it is for.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    scripts_browse: Option<(OpenDialog, scripts_panel::BrowseFor)>,
    /// Save SWF's assembled movie, while its Save dialog is up.
    scripts_swf: Option<Vec<u8>>,
    /// A script file File ▸ Open (or Open Recent, a drop) chose: opened in the script
    /// editor at the next frame (`open_path` has no context to show the panel with).
    #[cfg(not(target_arch = "wasm32"))]
    open_script_later: Option<std::path::PathBuf>,
    /// The Files and Scripts panels' requests from this frame, carried out after drawing.
    files_acts: Vec<files_panel::Act>,
    scripts_acts: Vec<scripts_panel::Act>,
    /// Window ▸ SWF Contents, its requests, and its Open SWF… or Export… dialog.
    swf_contents: swf_contents::SwfContents,
    swf_acts: Vec<swf_contents::Act>,
    swf_browse: Option<(OpenDialog, Option<Vec<swf_contents::Row>>)>,
    /// The Scripts panel has let quitting go on.
    scripts_quit_ok: bool,
    /// Edit ▸ Preferences…: the preferences, the dialog, its program file dialog.
    prefs: prefs::AppPrefs,
    prefs_dialog: Option<prefs::PrefsDialog>,
    /// One of legacy 5.5's warnings with "Don't show again." (Preferences ▸ Warnings): which, and
    /// the box.
    warn_ask: Option<warnings::Ask>,
    /// Warnings already answered for the command being run again after them (bits of
    /// [`prefs::WARNINGS`]).
    warn_skip: u32,
    /// Auto-Recovery: the copies written, when its interval last began, and its question
    /// (document id, its path, "Enable auto-recovery", "Don't show again.").
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    recovery: recovery::Copies,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    recovery_at: Option<f64>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    recovery_ask: Option<(u64, String, bool, bool)>,
    /// Import to Stage of a numbered file: legacy 5.5's "import all of the images in the
    /// sequence?", the sequence's files (the one chosen first).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    seq_ask: Option<Vec<std::path::PathBuf>>,
    /// Properties ▸ Document ▸ Class's pencil with no class: "Create ActionScript 3.0
    /// Class", the name typed so far.
    create_class: Option<String>,
    /// Edit ▸ Keyboard Shortcuts…, Customize Tools Panel… and Font Mapping…, while open.
    shortcuts_dialog: Option<shortcuts::Dialog>,
    tools_dialog: Option<tools_custom::Dialog>,
    font_mapping_dialog: Option<font_mapping::Dialog>,
    /// The Tools panel's slots (Customize Tools Panel), and the Font Mapping table.
    tool_layout: tools_custom::Layout,
    font_mapping: font_mapping::Mapping,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    prefs_browse: Option<(OpenDialog, PrefsPick)>,
    /// The language server while it runs, and why it doesn't when it should.
    #[cfg(not(target_arch = "wasm32"))]
    lsp: Option<ide_lsp::server::Server>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    lsp_error: Option<String>,
    /// Open external and common libraries.
    external: Vec<extlib::ExternalLibrary>,
    /// Commands from the Tools panel's options area, run with the frame's others.
    tool_cmds: Vec<Command>,
    /// Edit ▸ Repeat: the last command that made a History step (document id, the History's
    /// length after it, the command).
    repeat: Option<(u64, usize, Command)>,
    /// The Library panel's document menu and pin.
    library_state: LibState,
    /// The Library panels' Cut / Copy (one for them all): the document copied from and the
    /// items' names.
    library_clip: Option<(std::sync::Arc<ide_model::Document>, Vec<String>)>,
    /// The panels New library panel opened, by number (`dock::Pane::Library`).
    extra_libraries: std::collections::BTreeMap<u32, (library::LibraryPanel, LibState)>,
    /// The Resolve Library Conflict dialog, open.
    lib_conflict: Option<extlib::ConflictAsk>,
    /// Library ▸ Move to…, open: the items and the dialog's choice.
    move_items: Option<(Vec<String>, MoveToFolder)>,
    /// Items dragged to a folder ("" the top) that has one of their names: what to do.
    move_ask: Option<(String, Vec<String>, ide_command::library::Conflict)>,
    components: extlib::ComponentsPanel,
    snippets: snippets::SnippetsPanel,
    presets: motion_presets::PresetsPanel,
    /// The bottom dock's tab: Timeline, Output, Compiler Errors, Motion Editor.
    bottom_tab: usize,
    output: output::OutputPanel,
    compiler_errors: output::CompilerErrors,
    /// Window ▸ Hide Panels.
    panels_hidden: bool,
    /// The panels as docked (taken while drawn).
    dock: Option<egui_dock::DockState<dock::Pane>>,
    /// The workspace in use (Window ▸ Workspace).
    workspace: String,
    /// An icon column's panels open as a flyout: the group, the panel shown and where.
    flyout: Option<Flyout>,
    /// A flyout asked for while the dock was being drawn.
    flyout_pending: Option<Flyout>,
    /// Window ▸ Workspace ▸ New Workspace: the name being typed.
    new_workspace: Option<String>,
    /// Window ▸ Workspace ▸ Manage Workspaces…, while open.
    manage_ws: Option<ManageWs>,
    /// New Workspace's name taken: overwrite it? (the name).
    ws_overwrite: Option<String>,
    /// A workspace dialog's refusal (legacy 5.5's message), shown with OK.
    ws_error: Option<String>,
    /// A tab's Collapse to Icons, done after the dock is drawn.
    collapse_pane: Option<dock::Pane>,
    /// The tab being dragged (for Ctrl-drag undocking).
    dragging_tab: Option<dock::Pane>,
    /// The Tools panel's content height last frame (to dock it above or below panels).
    tools_height: f32,
    /// Columns of tool buttons the docked Tools panel wants, to fit its height (its width
    /// is pinned to hold them), and how many it showed last frame.
    tools_cols: usize,
    tools_cols_shown: usize,
    /// The colour controls' height stacked and side by side (last measured; estimates
    /// until then).
    tools_color_h: [f32; 2],
    /// The Tools panel's height besides its tool buttons (extensible tools, colours, Object
    /// Drawing, the tool's options) at each column count tried with the current tool:
    /// what wraps into more rows in one column than in two would otherwise flip the count
    /// every frame (the Eraser's options did).
    tools_rest_h: (
        Option<session::Tool>,
        std::collections::BTreeMap<usize, f32>,
    ),
    /// Panes in floating windows this frame (their tabs get a close button).
    window_tabs: Vec<dock::Pane>,
    /// A pane its tab's menu asked to close.
    close_pane: Option<dock::Pane>,
    /// A tab's menu ▸ Close Group: every tab in its group.
    close_group: Option<dock::Pane>,
    /// A panel to show when the dock is next drawn.
    show_request: Option<dock::Pane>,
    /// A tab double-clicked: its group collapses or expands after the dock is drawn.
    toggle_collapse: Option<dock::Pane>,
    /// Remember the arrangement in the settings folder (the app, not tests).
    persist: bool,
    /// An icon column's Expand Panels, done after the dock is drawn.
    expand_icons: Option<Vec<Vec<dock::Pane>>>,
    /// A Tools panel group's flyout: the group (`TOOL_SECTIONS` order) and where it opens.
    tool_flyout: Option<(usize, egui::Pos2)>,
    /// The member each tool group shows (its last pick), by group.
    tool_picks: Vec<usize>,
    /// The tool each of [`SHARED_TOOL_KEYS`] gave last.
    key_tools: [session::Tool; 3],
    /// Window ▸ Toolbars ▸ Edit Bar shown (the scene/symbol path and zoom above the stage).
    edit_bar_shown: bool,
    /// Window ▸ Toolbars ▸ Controller shown.
    controller: bool,
    /// Frames drawn so far (for the `SPLASHCRAFT_SHOT` self-screenshot).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    frames: u64,
    /// Modifiers held by a `SPLASHCRAFT_SHOT_POINTER` `h:` step.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    shot_held: egui::Modifiers,
    /// A scripted double-click's second click, for the next frame (`2:x,y`).
    shot_click: Option<egui::Pos2>,
    /// Font files dropped on the window, kept to add again when the system fonts arrive.
    dropped_fonts: Vec<Vec<u8>>,
    /// Edit ▸ Copy's elements, the application's (as in legacy 5.5, across documents).
    clipboard: Vec<ide_model::PageElement>,
    /// The armature they are all of.
    clip_armature: Option<Box<ide_model::Layer>>,
    /// The document they were copied from (its window group id, and a copy: its library items
    /// come along into another document).
    clipboard_doc: Option<(u64, Arc<ide_model::Document>)>,
    /// The timeline they came from.
    clipboard_timeline: Option<ide_model::TimelineRef>,
    /// Copied frames, layers and motions while no document holds them.
    clips: Option<session::Clips>,
    /// The last Copy's bitmap (Preferences ▸ Clipboard), put on the system clipboard when
    /// the window loses focus; whether it is there, and whether the window had focus.
    clip_image: Option<(u32, u32, Vec<u8>)>,
    clip_image_out: bool,
    clip_focused: bool,
    /// The system clipboard may be read (not in tests), and whether it held something of
    /// another program's as the window last got the focus.
    system_clip: bool,
    outside_clip: bool,
    /// A Library list had the focus last frame: the Edit menu acts on it.
    library_focus: bool,
    /// Untitled documents made so far (File ▸ New).
    untitled: u32,
    /// The Document Settings dialog's values while it is open.
    doc_settings: Option<ide_command::DocumentSettings>,
    /// Modify ▸ Document's other controls: the size when it opened, Match (0 Default,
    /// 1 Contents), Scale content with stage, Adjust 3D Perspective Angle.
    doc_extra: DocExtra,
    /// File ▸ Publish Settings while open.
    publish_settings: Option<publish_settings::PublishSettingsDialog>,
    /// Control ▸ Test Movie's window while it is open.
    test_movie: Option<test_movie::TestMovie>,
    /// Test Movie's tab is in front (Open test movie in tabs).
    movie_tab: bool,
    /// The Welcome Screen's template categories (read when it first shows) and its click
    /// this frame.
    welcome_categories: Option<Vec<new_document::Category>>,
    welcome_pick: Option<welcome::Pick>,
    /// A SWF opened with File ▸ Open, to play in Test Movie's window next frame.
    /// A SWF opened to play: its name, bytes and folder.
    open_swf: Option<(String, Vec<u8>, Option<std::path::PathBuf>)>,
    /// The app's wgpu device and egui's renderer (none headless), shared with Test Movie.
    wgpu: Option<eframe::egui_wgpu::RenderState>,
    /// The Expand Fill or Soften Fill Edges dialog's values while it is open, and each one's last
    /// settings (kept between uses, as legacy 5.5 does).
    shape_dialog: Option<ide_command::ShapeOp>,
    last_expand: ide_command::ShapeOp,
    last_soften: ide_command::ShapeOp,
    last_optimize: ide_command::ShapeOp,
    /// Optimize Curves' Show totals message (on).
    optimize_totals: bool,
    /// Optimize Curves' Preview box (ticked at each opening).
    optimize_preview_on: bool,
    /// Its preview on the stage: the strength, the selection before it, and the totals
    /// counted before it.
    optimize_preview: Option<OptimizePreview>,
    /// Advanced Smooth… (false) or Advanced Straighten… (true) while open, and its strength.
    adv_dialog: Option<(bool, f64)>,
    /// Their Preview box, ticked at each opening.
    adv_preview_on: bool,
    /// Advanced Smooth's boxes and angles as last used: below (on, degrees), above.
    adv_smooth: ((bool, f64), (bool, f64)),
    /// The Convert to Symbol dialog while it is open, and the type and registration it last used
    /// (legacy 5.5 keeps them).
    convert_dialog: Option<ConvertDialog>,
    /// Video Properties for a new video while it is open: the name typed.
    video_dialog: Option<String>,
    /// The Video Import wizard while it is open.
    video_import: Option<VideoImport>,
    /// Import WebAssembly's dialog.
    wasm_import: Option<wasm_import::WasmImport>,
    /// Layer Properties while it is open.
    layer_props: Option<LayerProps>,
    /// Paste Properties Special…: its six boxes (Position, Rotation, Scale, Skew, Color
    /// Effects, Filters).
    paste_special: Option<[bool; 6]>,
    /// Paste Motion Special… while it is open.
    paste_motion_special: Option<ide_command::classic_motion::Flags>,
    /// Save Preset As (a span's Save as Motion Preset…): the name typed and the motion.
    save_preset: Option<(String, ide_xfl::xml::Element)>,
    /// Library ▸ Component Definition… while open.
    component_def: Option<library_tools::ComponentDialog>,
    /// Library ▸ Runtime Shared Library URL… while open: the URL typed.
    rsl_url: Option<String>,
    /// Bitmap Properties while open: the bitmap and its settings as edited.
    bitmap_props: Option<library_tools::BitmapDialog>,
    /// Video Properties on a library video while it is open.
    video_props: Option<library_tools::VideoDialog>,
    /// A compiled clip's Properties while it is open.
    clip_props: Option<library_tools::ClipDialog>,
    /// Help ▸ About SplashCraft.
    about: about::About,
    help: help::Help,
    /// Help ▸ Manuals.
    manuals: manuals::Manuals,
    /// Edit with…: items being edited outside, their file and its time when last read.
    #[cfg(not(target_arch = "wasm32"))]
    watched: Vec<(String, std::path::PathBuf, Option<std::time::SystemTime>)>,
    /// What a text Save dialog writes (the Compiler Errors'), else the Output panel's text.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    save_text: Option<String>,
    last_convert: (ide_command::symbol::Kind, ide_command::symbol::Registration),
    /// Convert to Symbol shows its Advanced section (kept between uses, as legacy 5.5 does).
    convert_advanced: bool,
    /// The class ✓ / ✎ buttons' alert: its text, and whether it offers Publish Settings….
    class_alert: Option<(String, bool)>,
    /// Alerts to follow it, one after the other's OK.
    next_alerts: std::collections::VecDeque<String>,
    /// Files dropped from the desktop, waiting for the pointer's place, and when (seconds).
    #[cfg(not(target_arch = "wasm32"))]
    dropped: Vec<(f64, std::path::PathBuf)>,
    /// File ▸ Save All asking for files: the document to go back to, and those still to ask
    /// for (their ids), the first being asked now.
    saving_all: Option<(u64, std::collections::VecDeque<u64>)>,
    /// A SWF protected from import with a password, waiting for it (Import Password Required).
    swf_password: Option<SwfPassword>,
    /// ✎ opened a class file: the Scripts panel brought up next frame.
    scripts_reveal: bool,
    /// Library ▸ Update… on symbols shared at authortime (legacy 5.5's Update Library Items).
    update_dialog: Option<UpdateDialog>,
    /// SplashCraft was in front last frame (Update automatically looks as it comes back).
    was_focused: bool,
    /// Move to folder…'s last choice (0 root, 1 new, 2 existing).
    move_to_choice: u8,
    /// The Swap Symbol dialog's chosen symbol while it is open.
    swap_dialog: Option<String>,
    /// The Swap Bitmap dialog while it is open: the bitmap shown now, the one chosen, and
    /// the chosen one's preview.
    swap_bitmap: Option<SwapBitmap>,
    /// The Duplicate Symbol dialog's name while it is open.
    duplicate_symbol: Option<String>,
    /// Edit Guides… (`true`) or Edit Snapping…, open on these settings.
    view_dialog: Option<(bool, ide_command::ViewSettings)>,
    /// File ▸ File Info… while it is open.
    file_info: Option<file_info::FileInfo>,
    /// Trace Bitmap… while it is open, and the settings it last traced with.
    trace_dialog: Option<ide_geom::trace::Settings>,
    /// Trace Bitmap's Preview: the History length and selection before it, and the settings
    /// it traced with (OK keeps it when they are unchanged; Cancel takes it back).
    trace_preview: Option<(
        usize,
        Vec<ide_render::ElementRef>,
        ide_geom::trace::Settings,
    )>,
    last_trace: ide_geom::trace::Settings,
    /// The Scale and Rotate dialog's scale (%) and rotation (degrees) while it is open.
    scale_rotate: Option<(f64, f64)>,
    /// The Edit Grid dialog's values while it is open.
    /// Edit Grid…'s settings while it is open, and its Show over objects.
    grid_dialog: Option<ide_command::ViewSettings>,
    grid_over: bool,
    props_dialog: Option<PropsDialog>,
    /// Edit Envelope, Sound Properties, while open.
    envelope_dialog: Option<sound::EnvelopeDialog>,
    ease_dialog: Option<ease_dialog::EaseDialog>,
    /// Window SWF panels opened (Window ▸ Other Panels), running in the embedded player.
    swf_panels: swf_panels::Panels,
    sound_props: Option<sound::SoundPropsDialog>,
    /// Sound Properties ▸ Import…: the sound the chosen file replaces.
    replace_sound: Option<String>,
    /// The Color panel's Import…: the bitmap imported becomes the stroke's (`true`) or the
    /// fill's paint.
    bitmap_fill_import: Option<bool>,
    /// The window title last set.
    title: String,
    /// Dropped files read asynchronously (web), waiting to open.
    pending: Arc<std::sync::Mutex<Vec<PendingFile>>>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut app = Self::make();
        app.persist = true;
        app.project.no_save = false;
        app.files = files_panel::FilesPanel::new(true);
        app.scripts = scripts_panel::ScriptsPanel::new(true);
        app.prefs = prefs::AppPrefs::load();
        // Test Movie's shared objects, kept between runs as legacy 5.5 keeps them.
        ide_player::storage::set_folder(extlib::settings_dir("SharedObjects"));
        // Development aid: `SPLASHCRAFT_THEME=classic|light|dark` overrides the preference
        // for this run (screenshots of each theme).
        let ui_theme = std::env::var("SPLASHCRAFT_THEME")
            .ok()
            .and_then(|t| serde_json::from_value(serde_json::Value::String(t)).ok())
            .unwrap_or(app.prefs.ui_theme);
        theme::set(&cc.egui_ctx, ui_theme);
        apply_behavior(&cc.egui_ctx, app.prefs.behavior);
        prefs::set_text(&app.prefs.text);
        // Default text orientation is read once, as legacy 5.5 reads it when it starts.
        prefs::set_launch_vertical(app.prefs.text.vertical);
        prefs::set_paths(app.prefs.paths.clone());
        #[cfg(not(target_arch = "wasm32"))]
        app.apply_lsp();
        // The last run ended by an error: what was saved then, once.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(f) = spelling::config_dir().map(|d| d.join(recovery::CRASH))
            && let Ok(text) = std::fs::read_to_string(&f)
        {
            let _ = std::fs::remove_file(&f);
            app.class_alert = Some((text.trim_end().to_owned(), false));
        }
        // The panels as they were left.
        if let Some(saved) = dock::load_current() {
            app.workspace = saved.name;
            app.dock = Some(saved.dock);
        }
        app.finish_new(cc)
    }

    fn make() -> Self {
        Self {
            export_memory: export_ui::Memory::load(),
            recents: file_dialog::Recents::load(),
            ..Self::headless()
        }
    }

    /// The rest of starting: fonts indexed in the background, extensible tools, the file
    /// named on the command line.
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut, unused_variables))]
    fn finish_new(mut self, cc: &eframe::CreationContext<'_>) -> Self {
        let app = &mut self;
        app.wgpu = cc.wgpu_render_state.clone();
        app.system_clip = true;
        // Read once the first frame sees the focus.
        app.clip_focused = false;
        // The browser gives no fonts: text is drawn with the program's own until some are
        // dropped on the window.
        #[cfg(target_arch = "wasm32")]
        {
            let mut db = FontDb::default();
            let own = egui::FontDefinitions::default();
            for name in ["Ubuntu-Light", "Hack"] {
                if let Some(f) = own.font_data.get(name) {
                    db.add(f.font.to_vec());
                }
            }
            app.fonts = Some(Arc::new(db));
            app.status = NO_FONTS.into();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let db = fonts_native::load(&fonts_native::font_dirs());
                let _ = tx.send(db);
                ctx.request_repaint();
            });
            app.fonts_rx = Some(rx);
            // Extensible tools: the Tools folder's scripts.
            if let Some(dir) = ext_tools::tools_dir() {
                app.stage.ext_tools = ext_tools::load(&dir, None);
            }
            // Edit ▸ Keyboard Shortcuts', Customize Tools Panel's and Font Mapping's settings.
            shortcuts::load_active();
            app.tool_layout = tools_custom::load();
            app.font_mapping = font_mapping::load();
            ide_render::fonts::set_font_mapping(app.font_mapping.clone());
            // Each file named on the command line, in its own tab (the last one active).
            let mut named = false;
            opened::wake(&cc.egui_ctx);
            #[cfg(target_os = "macos")]
            opened::free_shape_hints_key();
            let args = std::env::args_os().skip(1).map(std::path::PathBuf::from);
            for path in args.chain(opened::take()) {
                app.open_path(&path);
                named = true;
            }
            if !named && app.persist {
                app.on_launch(&cc.egui_ctx);
            }
        }
        self
    }

    /// Preferences ▸ General ▸ On launch, when no file is named: nothing, a new document,
    /// the documents open when SplashCraft last quit, or the Welcome Screen (shown whenever
    /// no document is open).
    #[cfg(not(target_arch = "wasm32"))]
    fn on_launch(&mut self, ctx: &egui::Context) {
        match prefs::behavior().on_launch {
            1 => self.run(ctx, Command::New),
            2 => {
                for p in self.recents.last_open.clone() {
                    if p.exists() {
                        self.open_path(&p);
                    }
                }
            }
            _ => {}
        }
    }

    /// Commands ▸ Manage Saved Commands: the saved commands, as legacy 5.5 lists them, with Rename…
    /// and Delete for the picked one.
    /// Font Embedding, Check Spelling and Spelling Setup while open.
    fn text_dialogs(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.session else {
            self.font_embed = None;
            self.spell_check = None;
            return;
        };
        if let Some(d) = &mut self.font_embed
            && !d.show(ctx, s)
        {
            self.font_embed = None;
            self.library.invalidate();
        }
        if let Some(d) = &mut self.font_embed
            && std::mem::take(&mut d.help)
        {
            self.help.open_at(Some("font-embedding"));
        }
        if let Some(d) = &mut self.spell_check {
            let (keep, setup) = d.show(ctx, s, &mut self.spelling);
            if !keep {
                self.spell_check = None;
            }
            if setup && self.spell_setup.is_none() {
                self.spell_setup = Some(spelling::SetupDialog::new(&self.spelling));
            }
        }
        if let Some(d) = &mut self.spell_setup
            && !d.show(ctx, &mut self.spelling)
        {
            self.spell_setup = None;
        }
        // Find and Replace: the stage drawn again when it edits or selects.
        let (doc, sel, tl) = (
            std::sync::Arc::as_ptr(&s.doc),
            s.selection.clone(),
            s.current().clone(),
        );
        self.find.show(ctx, s);
        self.behaviors.dialog(ctx, s);
        if !std::ptr::eq(doc, std::sync::Arc::as_ptr(&s.doc))
            || sel != s.selection
            || tl != *s.current()
            || s.text_edit.is_some()
        {
            self.stage.invalidate();
        }
    }

    /// Swatches panel ▸ Add Colors / Replace Colors (reading `path`) or Save Colors
    /// (writing it).
    #[cfg(not(target_arch = "wasm32"))]
    fn swatch_file(&mut self, op: color::SwatchMenu, path: &std::path::Path) {
        use ide_command::{swatch_file, swatches};
        let Some(s) = &mut self.session else { return };
        let shown = path.display();
        self.status = match op {
            color::SwatchMenu::Save => {
                let format = swatch_file::Format::of(&path.to_string_lossy())
                    .unwrap_or(swatch_file::Format::Clr);
                let bytes = swatch_file::write_full(
                    &swatches::of(&s.doc),
                    &swatches::solid_hsl(&s.doc),
                    format,
                );
                match write_file(path, bytes) {
                    Ok(()) => format!("Saved colours to {shown}"),
                    Err(e) => format!("{shown}: {e}"),
                }
            }
            _ => match std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|b| Ok((swatch_file::read_full(&b)?, swatch_file::has_gradients(&b))))
            {
                Ok(((mut sw, hsl), gradients)) => {
                    // A colour table (.act, GIF) changes only the solids, as in legacy 5.5.
                    if !gradients && op == color::SwatchMenu::Replace {
                        sw.gradients = swatches::of(&s.doc).gradients;
                    }
                    let (label, c) = if op == color::SwatchMenu::Add {
                        ("Add Colors", swatches::add_with_hsl(&s.doc, &sw, &hsl))
                    } else {
                        (
                            "Replace Colors",
                            swatches::replace_with_hsl(&s.doc, &sw, &hsl),
                        )
                    };
                    s.selected_swatch = None;
                    match s.edit(label, c) {
                        Ok(()) => format!(
                            "{label}: {} colours, {} gradients from {shown}",
                            sw.solids.len(),
                            sw.gradients.len()
                        ),
                        Err(e) => format!("{label}: {e}"),
                    }
                }
                Err(e) => format!("{shown}: {e}"),
            },
        };
    }

    /// The Swatches panel's menu.
    fn swatch_menu(&mut self, op: color::SwatchMenu) {
        use color::SwatchMenu as M;
        use ide_command::{swatch_file, swatches};
        let Some(s) = &mut self.session else { return };
        match op {
            M::Add | M::Replace | M::Save => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let dir = default_swatches_path()
                        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                        .filter(|d| d.is_dir())
                        .or_else(|| std::env::current_dir().ok())
                        .unwrap_or_default();
                    self.open = Some(OpenDialog {
                        save: (op == M::Save).then(|| "Colors.clr".to_owned()),
                        swatches: Some(op),
                        ..OpenDialog::at(dir)
                    });
                }
                #[cfg(target_arch = "wasm32")]
                {
                    self.status = "Swatch files need the desktop app.".into();
                }
            }
            M::SaveDefault => {
                let bytes = swatch_file::write_full(
                    &swatches::of(&s.doc),
                    &swatches::solid_hsl(&s.doc),
                    swatch_file::Format::Clr,
                );
                self.status = match default_swatches_path() {
                    Some(p) => match p
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| crate::write_file(&p, bytes))
                    {
                        Ok(()) => "Saved these colours as the default".into(),
                        Err(e) => format!("{}: {e}", p.display()),
                    },
                    None => "No settings folder on this system.".into(),
                };
            }
            M::LoadDefault => {
                // The colours saved as the default, else legacy 5.5's.
                s.selected_swatch = None;
                match default_swatches_path()
                    .and_then(|p| std::fs::read(p).ok())
                    .and_then(|b| swatch_file::read_full(&b).ok())
                {
                    Some((sw, hsl)) => {
                        let c = swatches::replace_with_hsl(&s.doc, &sw, &hsl);
                        if let Err(e) = s.edit("Load Default Colors", c) {
                            self.status = format!("Load Default Colors: {e}");
                        }
                    }
                    None => {
                        if let Some(c) = swatches::web216(&s.doc)
                            && let Err(e) = s.edit("Load Default Colors", c)
                        {
                            self.status = format!("Load Default Colors: {e}");
                        }
                    }
                }
            }
            M::Web216 => {
                s.selected_swatch = None;
                if let Some(c) = swatches::web216(&s.doc)
                    && let Err(e) = s.edit("Web 216", c)
                {
                    self.status = format!("Web 216: {e}");
                }
            }
            M::Sort => {
                s.selected_swatch = None;
                let c = swatches::sort_by_color(&s.doc);
                if let Err(e) = s.edit("Sort by Color", c) {
                    self.status = format!("Sort by Color: {e}");
                }
            }
            M::Duplicate | M::Delete => {
                let Some((gradient, i)) = s.selected_swatch else {
                    self.status = "Click a swatch first.".into();
                    return;
                };
                let (label, c) = if op == M::Duplicate {
                    ("Duplicate Swatch", swatches::duplicate(&s.doc, gradient, i))
                } else {
                    ("Delete Swatch", swatches::remove(&s.doc, gradient, i))
                };
                let Some(c) = c else { return };
                match s.edit(label, c) {
                    Ok(()) => {
                        // The copy (at the end of its list) is selected, as in legacy 5.5.
                        let sw = swatches::of(&s.doc);
                        let n = if gradient {
                            sw.gradients.len()
                        } else {
                            sw.solids.len()
                        };
                        s.selected_swatch = if op == M::Duplicate {
                            Some((gradient, n - 1))
                        } else {
                            None
                        };
                    }
                    Err(e) => self.status = format!("{label}: {e}"),
                }
            }
            M::Clear => {
                s.selected_swatch = None;
                // As legacy 5.5: black and white remain.
                let sw = swatches::Swatches {
                    solids: vec![("#000000".into(), 1.0), ("#FFFFFF".into(), 1.0)],
                    gradients: Vec::new(),
                };
                if let Err(e) = s.edit("Clear Colors", swatches::replace(&s.doc, &sw)) {
                    self.status = format!("Clear Colors: {e}");
                }
            }
        }
    }

    /// Opens an FLA's library in a window of its own (File ▸ Import ▸ Open External
    /// Library, Window ▸ Common Libraries).
    fn open_external(&mut self, p: &std::path::Path) {
        match extlib::load(p) {
            Ok(doc) => {
                let title = p
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.external.retain(|l| l.title != title);
                self.external.push(extlib::ExternalLibrary::new(title, doc));
            }
            Err(e) => self.status = e,
        }
    }

    /// What the Welcome Screen's click asks for.
    fn welcome(&mut self, ctx: &egui::Context, p: welcome::Pick) {
        use new_document::{NewDocDialog, Outcome, TYPES};
        match p {
            welcome::Pick::Recent(f) => self.run(ctx, Command::OpenRecent(f)),
            welcome::Pick::Open => self.run(ctx, Command::Open),
            welcome::Pick::New(i) => {
                let t = &TYPES[i];
                if t.kind.is_some() {
                    let n = new_document::settings_for(t);
                    self.new_outcome(ctx, Outcome::Create(n));
                } else if t.ask.is_some() {
                    // The class or interface name: New Document on the type.
                    self.new_doc = Some(NewDocDialog::with_type(i));
                } else if t.name == "Project" {
                    self.new_outcome(ctx, Outcome::Unsupported("Project"));
                } else {
                    self.new_outcome(ctx, Outcome::Script(t.name, String::new()));
                }
            }
            welcome::Pick::Category(c) => {
                let mut d = NewDocDialog::new();
                d.show_templates();
                d.pick_template(c, 0);
                self.new_doc = Some(d);
            }
            welcome::Pick::More => {
                let mut d = NewDocDialog::new();
                d.show_templates();
                self.new_doc = Some(d);
            }
        }
    }
}

impl App {
    /// An app without a window or fonts, for headless checks.
    pub fn headless() -> Self {
        Self {
            status: String::new(),
            session: None,
            fonts: None,
            fonts_rx: None,
            fonts_new: None,
            stage: stage::StageView::default(),
            library: library::LibraryPanel::default(),
            actions: actions::ActionsPanel::default(),
            fields_place: None,
            export_memory: export_ui::Memory::default(),
            export_format: [0, 0],
            export_pending: None,
            actions_act: None,
            tools_hidden: false,
            open: None,
            recents: file_dialog::Recents::default(),
            save_command: None,
            save_prompt: None,
            after_save: None,
            opening_file: None,
            opening_converted: None,
            open_from: None,
            quit_ok: false,
            quit_next: false,
            manage_commands: None,
            font_embed: None,
            spelling: spelling::Spelling::load(),
            find: find_replace::FindReplace::default(),
            behaviors: behaviors_panel::BehaviorsPanel::default(),
            strings: strings_panel::StringsPanel::default(),
            spell_check: None,
            spell_setup: None,
            #[cfg(not(target_arch = "wasm32"))]
            job: None,
            #[cfg(not(target_arch = "wasm32"))]
            held_input: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            listening: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            seen: None,
            jsfl_requests: Vec::new(),
            play: session::PlayOptions::default(),
            mute_sounds: false,
            stage_audio: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            script_browse: None,
            history_sel: StepSelection::default(),
            replaying: None,
            copied_steps: None,
            clear_history: false,
            gesture: Gesture::default(),
            right_tab: 0,
            panels: panels::Panels::default(),
            explorer: movie_explorer::MovieExplorer::default(),
            project: project_panel::ProjectPanel::new(false),
            project_browse: None,
            project_export: None,
            project_acts: Vec::new(),
            in_flyout: false,
            files: files_panel::FilesPanel::new(false),
            scripts: scripts_panel::ScriptsPanel::new(false),
            scripts_browse: None,
            scripts_swf: None,
            #[cfg(not(target_arch = "wasm32"))]
            open_script_later: None,
            files_acts: Vec::new(),
            scripts_acts: Vec::new(),
            swf_contents: Default::default(),
            swf_acts: Vec::new(),
            swf_browse: None,
            scripts_quit_ok: false,
            prefs: prefs::AppPrefs::default(),
            prefs_dialog: None,
            warn_ask: None,
            warn_skip: 0,
            recovery: Default::default(),
            recovery_at: None,
            recovery_ask: None,
            seq_ask: None,
            create_class: None,
            shortcuts_dialog: None,
            tools_dialog: None,
            font_mapping_dialog: None,
            tool_layout: tools_custom::default_layout(),
            font_mapping: font_mapping::Mapping::new(),
            prefs_browse: None,
            #[cfg(not(target_arch = "wasm32"))]
            lsp: None,
            lsp_error: None,
            external: Vec::new(),
            library_state: LibState::default(),
            library_clip: None,
            extra_libraries: Default::default(),
            repeat: None,
            tool_cmds: Vec::new(),
            lib_conflict: None,
            move_items: None,
            move_ask: None,
            components: extlib::ComponentsPanel::default(),
            snippets: snippets::SnippetsPanel::default(),
            presets: motion_presets::PresetsPanel::default(),
            bottom_tab: 0,
            output: output::OutputPanel::default(),
            compiler_errors: output::CompilerErrors::default(),
            panels_hidden: false,
            dock: None,
            workspace: "Essentials".into(),
            flyout: None,
            flyout_pending: None,
            new_workspace: None,
            manage_ws: None,
            ws_overwrite: None,
            ws_error: None,
            show_request: None,
            toggle_collapse: None,
            persist: false,
            collapse_pane: None,
            dragging_tab: None,
            tools_height: 0.0,
            tools_cols: 1,
            tools_cols_shown: 1,
            tools_color_h: [90.0, 26.0],
            tools_rest_h: (None, std::collections::BTreeMap::new()),
            window_tabs: Vec::new(),
            close_pane: None,
            close_group: None,
            expand_icons: None,
            tool_flyout: None,
            tool_picks: Vec::new(),
            key_tools: SHARED_TOOL_KEYS.map(|(_, a, _)| a),
            controller: false,
            edit_bar_shown: true,
            pending: Arc::default(),
            frames: 0,
            shot_held: egui::Modifiers::NONE,
            shot_click: None,
            dropped_fonts: Vec::new(),
            clipboard: Vec::new(),
            clip_armature: None,
            clipboard_doc: None,
            clipboard_timeline: None,
            clips: None,
            clip_image: None,
            clip_image_out: false,
            clip_focused: true,
            system_clip: false,
            outside_clip: false,
            library_focus: false,
            untitled: 0,
            doc_settings: None,
            doc_extra: DocExtra::default(),
            new_doc: None,
            script_path: None,
            others: Vec::new(),
            active_at: 0,
            closing_all: None,
            save_template: None,
            revert_prompt: false,
            publish_settings: None,
            test_movie: None,
            movie_tab: false,
            welcome_categories: None,
            welcome_pick: None,
            open_swf: None,
            wgpu: None,
            shape_dialog: None,
            last_expand: ide_command::ShapeOp::Expand {
                distance: 4.0,
                inset: false,
            },
            last_optimize: ide_command::ShapeOp::Optimize {
                strength: 100.0,
                multiple: true,
            },
            optimize_totals: true,
            optimize_preview_on: true,
            optimize_preview: None,
            adv_dialog: None,
            adv_preview_on: true,
            adv_smooth: ((true, 90.0), (false, 110.0)),
            last_soften: ide_command::ShapeOp::Soften {
                distance: 4.0,
                steps: 4,
                inset: false,
            },
            convert_dialog: None,
            video_dialog: None,
            video_import: None,
            wasm_import: None,
            layer_props: None,
            paste_special: None,
            paste_motion_special: None,
            save_preset: None,
            component_def: None,
            rsl_url: None,
            bitmap_props: None,
            video_props: None,
            clip_props: None,
            about: about::About::default(),
            help: help::Help::default(),
            manuals: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            watched: Vec::new(),
            save_text: None,
            last_convert: Default::default(),
            convert_advanced: false,
            class_alert: None,
            next_alerts: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            dropped: Vec::new(),
            saving_all: None,
            swf_password: None,
            scripts_reveal: false,
            update_dialog: None,
            was_focused: true,
            move_to_choice: 0,
            swap_dialog: None,
            swap_bitmap: None,
            duplicate_symbol: None,
            view_dialog: None,
            file_info: None,
            trace_dialog: None,
            trace_preview: None,
            last_trace: Default::default(),
            scale_rotate: None,
            grid_dialog: None,
            grid_over: false,
            props_dialog: None,
            envelope_dialog: None,
            ease_dialog: None,
            swf_panels: swf_panels::Panels::default(),
            sound_props: None,
            replace_sound: None,
            bitmap_fill_import: None,
            title: String::new(),
        }
    }

    /// Opens a document and drives every panel over it without a window: each scene and
    /// symbol, several frames each, both side tabs, playback. For finding panics and errors.
    pub fn check_document(name: &str, bytes: Vec<u8>) -> Result<usize, String> {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = Self::headless();
        app.open_bytes(name.to_owned(), bytes);
        if app.session.is_none() {
            return Err(app.status);
        }
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut passes = 0;
        let mut pass = |app: &mut Self| {
            let _ = ctx.run_ui(input(), |ui| app.draw(ui));
            passes += 1;
        };
        let (scenes, symbols) = {
            let s = app.session.as_ref().expect("opened");
            let syms: Vec<String> = s
                .doc
                .symbols
                .values()
                .filter_map(|f| f.item.name.clone())
                .collect();
            (s.scene_names().len(), syms)
        };
        let visit = |app: &mut Self, pass: &mut dyn FnMut(&mut Self)| {
            for tab in 0..6 {
                app.request_panel(tab);
                let n = app.session.as_ref().map_or(1, Session::frame_count);
                for f in [0, n / 2, n.saturating_sub(1)] {
                    if let Some(s) = &mut app.session {
                        s.set_frame(f);
                        s.selected_layer = Some(0);
                        if std::env::var_os("SPLASHCRAFT_CHECK_TRACE").is_some() {
                            eprintln!("  {:?} tab {tab} frame {f}", s.current().timeline);
                        }
                    }
                    pass(app);
                }
            }
        };
        for i in 0..scenes {
            app.run(&ctx, Command::Scene(i));
            visit(&mut app, &mut pass);
        }
        for name in symbols.iter().take(20) {
            app.run(&ctx, Command::Scene(0));
            if let Some(s) = &mut app.session {
                s.selected_item = Some(name.clone());
            }
            app.run(&ctx, Command::EditSymbol(name.clone()));
            visit(&mut app, &mut pass);
        }
        app.run(&ctx, Command::Scene(0));
        app.run(&ctx, Command::PlayStop);
        for _ in 0..3 {
            pass(&mut app);
        }
        Ok(passes)
    }
}

impl App {
    /// Preferences ▸ Warnings: turns warning `i` off (its dialog's "Don't show again.").
    fn warning_off(&mut self, ctx: &egui::Context, i: usize) {
        self.prefs.behavior.set_warns(i, false);
        apply_behavior(ctx, self.prefs.behavior);
        if self.persist
            && let Err(e) = self.prefs.save()
        {
            self.status = format!("Preferences not saved: {e}");
        }
    }

    /// Asks warning `p`, or goes on as OK / Yes would when Preferences ▸ Warnings has it
    /// off.
    fn warn(&mut self, ctx: &egui::Context, p: warnings::Pending) {
        if prefs::behavior().warns(p.which) && self.warn_skip & (1 << p.which) == 0 {
            self.warn_ask = Some(warnings::Ask {
                pending: p,
                dont: false,
            });
        } else {
            self.warn_go(ctx, p.then, true);
        }
    }

    /// The warning being asked (`warn_ask`, or the one the session left): legacy 5.5's text, "Don't
    /// show again." and its buttons; OK / Yes goes on with what it asked about.
    fn warn_frame(&mut self, ctx: &egui::Context) {
        if self.warn_ask.is_none()
            && let Some(p) = self.session.as_mut().and_then(|s| s.warning.take())
        {
            self.warn(ctx, p);
        }
        let Some(mut ask) = self.warn_ask.take() else {
            return;
        };
        let buttons = ask.pending.buttons();
        let (mut yes, mut no) = (false, false);
        egui::Window::new(PRODUCT)
            .id(egui::Id::new("warning ask"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show_modal(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(&ask.pending.text);
                if ask.pending.which < prefs::WARN_CHANGED {
                    ui.checkbox(&mut ask.dont, "Don't show again.");
                }
                ui.horizontal(|ui| match buttons {
                    warnings::Buttons::Ok => yes = ui.button("OK").only_clicked(),
                    warnings::Buttons::CancelOk => {
                        no = ui.button("Cancel").cancel_clicked();
                        yes = ui.button("OK").ok_clicked();
                    }
                    warnings::Buttons::CancelSave => {
                        let b = ui.button("Cancel");
                        no = b.ok_clicked() || b.cancel_clicked();
                        yes = ui.button("Save").clicked();
                    }
                    warnings::Buttons::NoYes => {
                        no = ui.button("No").cancel_clicked();
                        yes = ui.button("Yes").ok_clicked();
                    }
                });
            });
        if no {
            self.warn_go(ctx, ask.pending.then, false);
        } else if yes {
            if ask.dont {
                self.warning_off(ctx, ask.pending.which);
            }
            self.warn_go(ctx, ask.pending.then, true);
        } else {
            self.warn_ask = Some(ask);
        }
    }

    /// What follows a warning: `yes` for OK / Yes, else Cancel / No.
    fn warn_go(&mut self, ctx: &egui::Context, then: warnings::Then, yes: bool) {
        use warnings::Then;
        match then {
            Then::Nothing => {}
            #[cfg(target_arch = "wasm32")]
            Then::Save(_) => {}
            #[cfg(not(target_arch = "wasm32"))]
            Then::Save(id) => {
                if !yes {
                    self.save_cancelled();
                    return;
                }
                if let Some(i) = self.doc_index(|s| s.id == id) {
                    self.switch_document(i);
                }
                let file = (self.session.as_ref()).and_then(|s| s.file.clone());
                let saved = file.is_some_and(|f| self.save_now(&f, false));
                self.saved_next(ctx, saved);
            }
            Then::ConvertAndTween => {
                if yes {
                    self.convert_and_tween();
                }
            }
            Then::MotionTween => {
                self.warn_skip |= 1 << prefs::WARN_MOTION_TARGET_SCRIPT;
                self.run_command(ctx, Command::Frames(FrameAction::MotionTween));
                self.warn_skip = 0;
            }
            Then::InstanceBehavior { path, behavior } => {
                if yes && let Some(s) = &mut self.session {
                    let p = ide_command::symbol::InstanceProp::Behavior(behavior);
                    if let Err(e) = s.set_instance_at(&path, p) {
                        self.status = e;
                    }
                    self.stage.invalidate();
                }
            }
            Then::Paste => {
                if let Some(s) = &mut self.session {
                    if let Err(e) = s.paste_answered(yes) {
                        self.status = e;
                    }
                    self.library.invalidate();
                    self.stage.invalidate();
                }
            }
            Then::Drop { name, at } => {
                if let Some(s) = &mut self.session {
                    if let Err(e) = s.drop_item(&name, at, yes) {
                        self.status = e;
                    }
                    self.library.invalidate();
                    self.stage.invalidate();
                }
            }
            Then::Export(text) => {
                if yes {
                    self.export_script(text);
                }
            }
            Then::EditPrimitive(er) => {
                if yes && let Some(s) = &mut self.session {
                    if let Err(e) = s.open_drawing(er) {
                        self.status = e;
                    }
                    self.stage.invalidate();
                }
            }
            Then::KeepGroup { level, leave } => {
                if yes && let Some(s) = &mut self.session {
                    s.keep_group(level);
                    s.leave(leave);
                    self.stage.invalidate();
                }
            }
        }
    }

    /// The Actions panel's Export Script: the save dialog for `text`.
    fn export_script(&mut self, text: String) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.save_text = Some(text);
            self.open = Some(OpenDialog {
                save: Some("Untitled.as".into()),
                as_file: Some(true),
                ..OpenDialog::at(self.dialog_dir())
            });
        }
        #[cfg(target_arch = "wasm32")]
        drop(text);
    }

    /// The warning being asked, if any (its index in [`prefs::WARNINGS`]).
    #[cfg(test)]
    fn asked(&self) -> Option<usize> {
        self.warn_ask.as_ref().map(|a| a.pending.which)
    }

    /// Answers the warning being asked: OK / Yes, or Cancel / No.
    #[cfg(test)]
    fn answer(&mut self, ctx: &egui::Context, yes: bool) {
        let a = self.warn_ask.take().expect("a warning asked");
        self.warn_go(ctx, a.pending.then, yes);
    }

    /// Properties ▸ Document ▸ Class typed: the document class (a Publish Settings value, not a
    /// History step). AS3 asks when no definition is found, as legacy 5.5 does; the class is kept
    /// whatever the answer.
    fn set_document_class(&mut self, class: String) {
        let Some(s) = &mut self.session else { return };
        use ide_command::publish_settings as ps;
        let stem = s.stem().to_owned();
        let mut x = s
            .doc
            .publish_settings
            .clone()
            .unwrap_or_else(|| ps::new_document(&stem));
        ps::set(&mut x, ps::SWF, "DocumentClass", &class);
        let as3 = ps::script(&x) == 3;
        s.set_publish_settings(x);
        let s = self.session.as_ref().expect("checked above");
        if as3
            && !class.is_empty()
            && !self.class_found(s, &class)
            && prefs::behavior().warns(prefs::WARN_CLASS)
        {
            self.warn_ask = Some(warnings::Ask {
                pending: warnings::Pending::new(prefs::WARN_CLASS, warnings::Then::Nothing),
                dont: false,
            });
        }
    }

    /// Properties ▸ Document ▸ Class's pencil: with no class, "Create ActionScript 3.0 Class" asks
    /// for one; else the class's file opens, or a new one from the class template (legacy 5.5 opens
    /// it untitled; here it is saved first).
    fn edit_document_class(&mut self) {
        let Some(s) = &self.session else { return };
        let class = s
            .doc
            .publish_settings
            .as_ref()
            .map(|x| {
                ide_command::publish_settings::get_or(
                    x,
                    ide_command::publish_settings::SWF,
                    "DocumentClass",
                    "",
                )
            })
            .unwrap_or_default();
        if class.trim().is_empty() {
            self.create_class = Some(String::new());
        } else {
            self.open_class(class.trim(), "flash.display.MovieClip", true);
        }
    }

    /// The "Create ActionScript 3.0 Class" dialog: OK sets the document class and opens its new
    /// file.
    fn create_class_frame(&mut self, ctx: &egui::Context) {
        let Some(name) = &mut self.create_class else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Create ActionScript 3.0 Class")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Class name:");
                    let r = ui.add(egui::TextEdit::singleline(name).desired_width(250.0));
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                });
                if name.trim().is_empty() {
                    ui.label("Please enter a class name.");
                }
                ui.horizontal(|ui| {
                    ok |= ui
                        .add_enabled(!name.trim().is_empty(), egui::Button::new("OK"))
                        .ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        if cancel {
            self.create_class = None;
        } else if ok {
            let class = self
                .create_class
                .take()
                .unwrap_or_default()
                .trim()
                .to_owned();
            if let Some(s) = &mut self.session {
                use ide_command::publish_settings as ps;
                let stem = s.stem().to_owned();
                let mut x = s
                    .doc
                    .publish_settings
                    .clone()
                    .unwrap_or_else(|| ps::new_document(&stem));
                ps::set(&mut x, ps::SWF, "DocumentClass", &class);
                s.set_publish_settings(x);
            }
            self.open_class(&class, "flash.display.MovieClip", true);
        }
    }

    /// Whether the document publishes ActionScript 3.0 (Sound Properties then shows a
    /// class, not an identifier).
    fn as3(s: &session::Session) -> bool {
        s.doc
            .publish_settings
            .as_ref()
            .is_some_and(|x| ide_command::publish_settings::script(x) == 3)
    }

    /// File ▸ File Info…: OK writes the Description tab's fields into the document's XMP.
    fn file_info_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.file_info else {
            return;
        };
        match d.show(ctx) {
            file_info::Outcome::Open => {}
            file_info::Outcome::Cancel => self.file_info = None,
            file_info::Outcome::Ok(info) => {
                self.file_info = None;
                if let Some(s) = &mut self.session {
                    s.set_file_info(&info, &xmp_now());
                }
            }
        }
    }

    /// The last Copy's bitmap goes on the system clipboard as the window loses focus (so it
    /// can be pasted into other programs; egui-winit sends Ctrl+V to us only while the
    /// clipboard holds text). Back in focus, if the clipboard holds no text (still the
    /// bitmap), the text marker goes back so Paste works here.
    fn clipboard_focus(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused == self.clip_focused {
            return;
        }
        self.clip_focused = focused;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let marker = format!("{PRODUCT} selection");
            if !focused
                && let Some((w, h, rgba)) = &self.clip_image
                && let Ok(mut cb) = arboard::Clipboard::new()
            {
                // Only over our own marker: text copied since (here or elsewhere) stays.
                if cb.get_text().is_ok_and(|t| t == marker) {
                    let img = arboard::ImageData {
                        width: *w as usize,
                        height: *h as usize,
                        bytes: std::borrow::Cow::Borrowed(rgba.as_slice()),
                    };
                    self.clip_image_out = cb.set_image(img).is_ok();
                } else {
                    self.clip_image = None;
                }
            } else if focused && self.clip_image_out {
                self.clip_image_out = false;
                let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
                if text.is_err() {
                    ctx.copy_text(marker);
                } else {
                    self.clip_image = None;
                }
                self.outside_clip = text.is_ok_and(|t| !t.is_empty() && !own_clip_text(&t));
            } else if focused {
                self.outside_clip = outside_clip(ctx, self.system_clip, false).is_some();
            }
        }
    }

    /// A refusal the session asked to show (legacy 5.5's alert, with OK).
    fn notice_dialog(&mut self, ctx: &egui::Context) {
        let Some(text) = self.session.as_ref().and_then(|s| s.notice.clone()) else {
            return;
        };
        let mut done = false;
        let r = crate::modal::alert(ctx, "notice", |ui| {
            ui.set_max_width(380.0);
            ui.label(text);
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("OK").only_clicked() {
                    done = true;
                }
            });
        });
        if (done || r.should_close())
            && let Some(s) = &mut self.session
        {
            s.notice = None;
        }
    }
}

/// The browser build's first status line.
#[cfg(target_arch = "wasm32")]
const NO_FONTS: &str = "The browser gives no fonts: text shows in a substitute. Drop font files \
                        (.ttf, .otf) on the window to use them.";

#[cfg(target_arch = "wasm32")]
pub mod web {
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::prelude::*;

    /// Browser entry point: draws into `<canvas id="splashcraft">`.
    #[wasm_bindgen(start)]
    pub fn start() {
        wasm_bindgen_futures::spawn_local(async {
            let document = web_sys::window()
                .expect("window")
                .document()
                .expect("document");
            let canvas = document
                .get_element_by_id("splashcraft")
                .expect("canvas #splashcraft")
                .dyn_into::<web_sys::HtmlCanvasElement>()
                .expect("canvas element");
            let page = canvas.parent_node();
            let r = eframe::WebRunner::new()
                .start(
                    canvas,
                    eframe::WebOptions::default(),
                    Box::new(|cc| Ok(Box::new(crate::App::new(cc)))),
                )
                .await;
            if let Err(e) = r {
                log::error!("SplashCraft failed to start: {e:?}");
                // In the page itself: there is nothing to draw with.
                if let Some(page) = page {
                    page.set_text_content(Some(
                        "SplashCraft can't start: this browser offers neither WebGPU nor WebGL 2. \
                         Turn on hardware acceleration in the browser's settings, or use another \
                         browser.",
                    ));
                }
            }
        });
        ask_before_leaving();
        claim_keys();
    }

    /// SplashCraft's shortcuts aren't also the browser's (`shortcuts::claims`): a key press is
    /// seen first, before the page's other listeners, and the browser's own action for it
    /// prevented. Read as egui reads it (the key's name, else its place on the keyboard);
    /// AltGr presses are typing.
    fn claim_keys() {
        let f = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(|e: web_sys::KeyboardEvent| {
            if e.get_modifier_state("AltGraph") {
                return;
            }
            let Some(key) =
                egui::Key::from_name(&e.key()).or_else(|| egui::Key::from_name(&e.code()))
            else {
                return;
            };
            let modifiers = egui::Modifiers {
                alt: e.alt_key(),
                ctrl: e.ctrl_key(),
                shift: e.shift_key(),
                mac_cmd: e.meta_key(),
                command: e.ctrl_key() || e.meta_key(),
            };
            if crate::shortcuts::claims(&egui::KeyboardShortcut::new(modifiers, key)) {
                e.prevent_default();
            }
        });
        if let Some(w) = web_sys::window() {
            let _ = w.add_event_listener_with_callback_and_bool(
                "keydown",
                f.as_ref().unchecked_ref(),
                true,
            );
        }
        f.forget();
    }

    static UNSAVED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Whether leaving the page loses something.
    pub(crate) fn set_unsaved(unsaved: bool) {
        UNSAVED.store(unsaved, std::sync::atomic::Ordering::Relaxed);
    }

    /// The browser asks, in its own words, before the page is closed or left unsaved.
    fn ask_before_leaving() {
        let f =
            Closure::<dyn Fn(web_sys::BeforeUnloadEvent)>::new(|e: web_sys::BeforeUnloadEvent| {
                if UNSAVED.load(std::sync::atomic::Ordering::Relaxed) {
                    e.prevent_default();
                    // (Older browsers.)
                    e.set_return_value("unsaved");
                }
            });
        if let Some(w) = web_sys::window() {
            let _ = w.add_event_listener_with_callback("beforeunload", f.as_ref().unchecked_ref());
        }
        f.forget();
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    /// What [`store`] kept in the browser under `name`.
    pub(crate) fn stored(name: &str) -> Option<String> {
        storage()?.get_item(&format!("splashcraft.{name}")).ok()?
    }

    pub(crate) fn store(name: &str, text: &str) -> Result<(), String> {
        storage()
            .and_then(|s| s.set_item(&format!("splashcraft.{name}"), text).ok())
            .ok_or_else(|| "the browser keeps nothing for this page".into())
    }
}

/// The colours saved with Swatches ▸ Save as Default: `Swatches/Default.clr` in the
/// SplashCraft settings folder (beside `Commands`).
fn default_swatches_path() -> Option<std::path::PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        commands_dir()?
            .parent()
            .map(|d| d.join("Swatches").join("Default.clr"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// Puts the preferences' behaviour settings in force: the global the tools read, the undo
/// levels' limit and the tooltips (Show tooltips off: none appear).
fn apply_behavior(ctx: &egui::Context, b: prefs::Behavior) {
    prefs::set_behavior(b);
    theme::set_code_tab(ctx, b.script.tab_size);
    ctx.global_style_mut(|st| {
        st.interaction.tooltip_delay = if b.tooltips { 0.5 } else { f32::INFINITY };
    });
}

/// Text copied or cut from a field being edited (also put on the system clipboard): the
/// text menu's Paste takes it.
pub(crate) fn text_clip(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(egui::Id::new("text-clip")))
        .filter(|t| !t.is_empty())
}

/// The field's selected characters copied: their text on the system clipboard, and with
/// their attributes kept here for a paste into a field.
pub(crate) fn text_clip_set(ctx: &egui::Context, s: &session::Session) {
    let text = s.text_selected();
    ctx.copy_text(text.clone());
    let styled = s.text_selected_styled();
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new("text-clip"), text);
        d.insert_temp(egui::Id::new("text-clip-styled"), Arc::new(styled));
    });
}

/// Pastes `text` into the field being edited: formatted when it is what was last copied from a
/// field (legacy 5.5 keeps the formatting between fields), else plain, taking the attributes before
/// the caret.
pub(crate) fn text_paste(ctx: &egui::Context, s: &mut session::Session, text: &str) {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    let mine = ctx.data(|d| {
        d.get_temp::<Arc<Vec<(char, ide_model::element::TextAttrs)>>>(egui::Id::new(
            "text-clip-styled",
        ))
    });
    match mine {
        Some(cs)
            if !cs.is_empty()
                && cs
                    .iter()
                    .map(|c| if c.0 == '\n' { '\r' } else { c.0 })
                    .eq(text.chars()) =>
        {
            s.text_type_styled(&cs)
        }
        _ => s.text_type(&text),
    }
}

/// Keys a field being edited takes for itself (stage `text_keys`): characters, the
/// clipboard, caret and editing keys with any modifiers, and plain keys; F-keys and the
/// other Command shortcuts are left for the app.
/// Auto Format's answer when it can't keep the code as it is.
const NOT_FORMATTED: &str =
    "Auto Format left the script as it is: it can't be formatted without changing the code.";

fn text_owns(e: &egui::Event) -> bool {
    use egui::Key as K;
    match e {
        egui::Event::Text(_)
        | egui::Event::Paste(_)
        | egui::Event::Copy
        | egui::Event::Cut
        | egui::Event::Ime(_) => true,
        egui::Event::Key { key, modifiers, .. } => {
            // Caret and deleting keys with any modifier; Enter, Escape and Tab plain (Cmd+Enter
            // is still Test Movie).
            let editing = matches!(
                key,
                K::ArrowLeft
                    | K::ArrowRight
                    | K::ArrowUp
                    | K::ArrowDown
                    | K::Home
                    | K::End
                    | K::Backspace
                    | K::Delete
            ) || (matches!(key, K::Enter | K::Escape | K::Tab) && !modifiers.command);
            let f_key = matches!(
                key,
                K::F1
                    | K::F2
                    | K::F3
                    | K::F4
                    | K::F5
                    | K::F6
                    | K::F7
                    | K::F8
                    | K::F9
                    | K::F10
                    | K::F11
                    | K::F12
            );
            editing || (!modifiers.command && !f_key) || (modifiers.command && *key == K::A)
        }
        _ => false,
    }
}

#[cfg(test)]
mod lost_work_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod movie_tab_tests;
#[cfg(test)]
mod replay_tests;
#[cfg(test)]
mod tests;
