//! The Actions panel (F9, a dock panel like the others), as legacy 5.5 has it:
//!
//! - It edits the script of what is selected: one button or movie clip instance in an
//!   ActionScript 1.0/2.0 document ("ACTIONS - BUTTON", "ACTIONS - MOVIE CLIP": its `on (…)`
//!   / `onClipEvent (…)` handlers), else the current layer's keyframe ("ACTIONS - FRAME").
//!   In an ActionScript 3.0 document an instance can have no script: the panel says so. A
//!   pinned script stays in the panel whatever is selected.
//! - The toolbar: Add (the toolbox's categories as a menu), Find and Replace, Insert Target
//!   Path, Check Syntax, Auto Format, Show Code Hint, Debug Options, the collapse tools, the
//!   comment tools, Show/Hide Toolbox; Code Snippets, Script Assist, Help on the right.
//!   (Debug Options is shown but not available.) Script Assist
//!   (`script_assist`) shows a form for the selected statement above the script. Code hints
//!   (`code_hints`): a member menu after `.`, a call's syntax after `(`, Show Code Hint on
//!   Ctrl+Space; Hidden Characters (Cmd/Ctrl+Shift+8) marks spaces, tabs and line ends.
//! - Left: the toolbox (legacy 5.5's action categories; double-click inserts) and the Script
//!   Navigator (every script in the document; a click goes to it).
//! - Code coloured as legacy 5.5 colours it (`code_color`), with line numbers; below it the
//!   script's tab with its pin, and `Line 10 of 10, Col 8`.
//!
//! Leaving the editor (another keyframe or selection, or the panel closed) makes the change one
//! History step, with the line endings the script had (`\r` or `\r\n` for a new one, by the
//! document's platform, as legacy 5.5 saves them).

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_command::ElementPath;
use ide_command::script_text as st;
use ide_model::{PageElement, TimelineRef};

use crate::actions_toolbox::{self as tb, Node};
use crate::icons::{self, Icon};
use crate::session::{FrameSel, Session};

/// What a script belongs to.
#[derive(Debug, Clone, PartialEq)]
enum Target {
    /// A keyframe: timeline, layer and its first frame.
    Frame(TimelineRef, usize, u32),
    /// A button or movie clip instance (ActionScript 1.0/2.0).
    Instance(ElementPath),
}

/// What the panel shows.
#[derive(Clone)]
struct Current {
    target: Option<Target>,
    text: String,
    /// The panel's title.
    title: &'static str,
    /// The script's tab (`actions : 1`, `btn1`).
    tab: String,
    /// A selection that can't have a script (an instance in an AS3 document).
    refused: bool,
}

/// Find and Replace's fields.
#[derive(Debug, Default, Clone)]
pub(crate) struct Find {
    pub(crate) what: String,
    pub(crate) with: String,
    pub(crate) match_case: bool,
    pub(crate) note: String,
}

/// Insert Target Path's state.
#[derive(Debug, Clone)]
struct TargetPath {
    /// The chosen instance's names from the timeline down (empty: the timeline itself).
    chosen: Vec<String>,
    relative: bool,
}

#[derive(Default)]
pub struct ActionsPanel {
    /// Drawn this frame (a hidden panel's edit is committed).
    seen: bool,
    target: Option<Target>,
    pub(crate) text: String,
    /// Edited since loaded.
    pub(crate) dirty: bool,
    /// The loaded script's line ending.
    ending: &'static str,
    /// The toolbox and Script Navigator are hidden.
    toolbox_hidden: bool,
    /// The pinned scripts (they stay whatever is selected), and the one showing; `None`: the
    /// selection's, the first tab.
    pins: Vec<Current>,
    pin: Option<usize>,
    /// The document they are in, and the other documents' (legacy 5.5 keeps each its own).
    pins_of: u64,
    other_pins: std::collections::HashMap<u64, (Vec<Current>, Option<usize>)>,
    /// The editor's selection (char indices), and one to set next frame.
    sel: (usize, usize),
    set_sel: Option<(usize, usize)>,
    find: Option<Find>,
    /// The last Find and Replace, for Find Again.
    last_find: Option<Find>,
    target_path: Option<TargetPath>,
    /// Go to Line's field while it is open.
    go_line: Option<String>,
    /// A line (1-based) to put the cursor on once the next script is shown: Compiler
    /// Errors' Go to Source.
    want_line: Option<usize>,
    /// The panel menu's Line Numbers (on) and Word Wrap (off).
    pub(crate) no_numbers: bool,
    pub(crate) wrap: bool,
    /// The panel menu's Hidden Characters (Cmd/Ctrl+Shift+8): spaces as `·`, tabs as `»`, line ends
    /// as `¶`, as legacy 5.5 draws them.
    pub(crate) hidden_chars: bool,
    /// The panel menu's Esc Shortcut Keys: the toolbox shows each entry's code (`play [Esc-pl]`).
    /// The keys work either way.
    pub(crate) esc_keys: bool,
    /// An Esc shortcut key being typed: the letters after Esc so far.
    esc_typed: Option<String>,
    /// The code hint showing, and one asked for (Show Code Hint, or `.` / `(` typed).
    hint: Option<Shown>,
    want_hint: bool,
    /// When a typed hint comes up (Preferences ▸ ActionScript's delay), in `ui` time.
    hint_at: Option<f64>,
    /// Script Assist is on (one setting, as legacy 5.5 keeps it).
    pub(crate) assist: bool,
    /// Script Assist's selected statement, and its form as edited (by statement and text).
    assist_sel: Option<usize>,
    assist_form: Option<(usize, String, crate::script_assist::Form)>,
    /// Code Collapse's regions (char ranges of `text`, in order, apart), and the text they
    /// were made on (a change elsewhere drops them).
    folds: Vec<(usize, usize)>,
    fold_text: String,
    /// Help was chosen: the app shows it.
    want_help: bool,
    /// Events for the editor next frame (the right-click menu's Undo, Cut, …), and a paste
    /// to ask the window for.
    pending: Vec<egui::Event>,
    paste: bool,
    /// A panel menu command asked for by its key in the editor, run next frame.
    key_cmd: Option<PanelCmd>,
}

/// The panel menu's commands (MENU 48), from the menu or their keys (Keyboard Shortcuts'
/// Actions Panel Commands).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelCmd {
    ReloadHints,
    Pin,
    CloseScript,
    CloseAll,
    GoToLine,
    Find,
    FindAgain,
    Format,
    Check,
    Assembly,
    Hint,
    Import,
    Export,
    Assist,
    EscKeys,
    HiddenChars,
    LineNumbers,
    WordWrap,
    Preferences,
}

/// The Actions panel's keys (`crate::shortcuts`' Actions Panel Commands): the panel menu's.
const PANEL_KEYS: [(&str, PanelCmd); 17] = [
    ("Actions Panel ▸ Auto Format", PanelCmd::Format),
    ("Actions Panel ▸ Check Syntax", PanelCmd::Check),
    ("Actions Panel ▸ Script Assist", PanelCmd::Assist),
    ("Actions Panel ▸ Esc Shortcut Keys", PanelCmd::EscKeys),
    ("Actions Panel ▸ Line Numbers", PanelCmd::LineNumbers),
    ("Actions Panel ▸ Word Wrap", PanelCmd::WordWrap),
    ("Actions Panel ▸ Find Again", PanelCmd::FindAgain),
    ("Actions Panel ▸ Find and Replace…", PanelCmd::Find),
    ("Actions Panel ▸ Go to Line…", PanelCmd::GoToLine),
    ("Actions Panel ▸ Reload Code Hints", PanelCmd::ReloadHints),
    ("Actions Panel ▸ Pin Script", PanelCmd::Pin),
    ("Actions Panel ▸ Close Script", PanelCmd::CloseScript),
    ("Actions Panel ▸ Close All Scripts", PanelCmd::CloseAll),
    ("Actions Panel ▸ Import Script…", PanelCmd::Import),
    ("Actions Panel ▸ Export Script…", PanelCmd::Export),
    ("Actions Panel ▸ Preferences…", PanelCmd::Preferences),
    ("Actions Panel ▸ Hidden Characters", PanelCmd::HiddenChars),
];

/// The editor's own commands' keys (Actions Panel Commands): Code Collapse, braces,
/// indenting, comments.
const EDIT_KEYS: [(&str, Tool); 11] = [
    ("Actions Panel ▸ Balance Braces", Tool::Balance),
    ("Actions Panel ▸ Indent Code", Tool::Indent(true)),
    ("Actions Panel ▸ Outdent Code", Tool::Indent(false)),
    (
        "Actions Panel ▸ Code Collapse ▸ Collapse Between Braces",
        Tool::Collapse(Fold::Braces),
    ),
    (
        "Actions Panel ▸ Code Collapse ▸ Collapse Selection",
        Tool::Collapse(Fold::Selection),
    ),
    (
        "Actions Panel ▸ Code Collapse ▸ Collapse Outside Selection",
        Tool::Collapse(Fold::Outside),
    ),
    (
        "Actions Panel ▸ Code Collapse ▸ Expand Selection",
        Tool::Expand(false),
    ),
    (
        "Actions Panel ▸ Code Collapse ▸ Expand All",
        Tool::Expand(true),
    ),
    ("Actions Panel ▸ Apply /* */ Comment", Tool::BlockComment),
    ("Actions Panel ▸ Apply // Comment", Tool::LineComment),
    ("Actions Panel ▸ Remove Comment", Tool::RemoveComment),
];

/// A code hint on screen.
#[derive(Debug, Clone)]
pub(crate) enum Shown {
    /// The menu: the class's members, the typed part from char `from`, the chosen one (in
    /// the narrowed list).
    Members {
        list: Vec<crate::code_hints::Member>,
        from: usize,
        sel: usize,
    },
    /// The tooltip: a call's syntaxes, its `(` at char `open`, the one shown.
    Call {
        sigs: Vec<String>,
        open: usize,
        which: usize,
    },
}

/// The members of `list` starting with `typed` (any case).
pub(crate) fn narrowed<'a>(
    list: &'a [crate::code_hints::Member],
    typed: &str,
) -> Vec<&'a crate::code_hints::Member> {
    let t = typed.to_lowercase();
    list.iter()
        .filter(|m| m.name.to_lowercase().starts_with(&t))
        .collect()
}

/// What the panel asks the app to do.
pub enum ActionsAct {
    /// Check Syntax: the script shown, where it is and its text.
    Check(ide_publish::Source, String),
    /// Compile to Assembly: the script shown (committed first).
    Assembly(ide_publish::Source),
    /// Auto Format would have changed more than the script's layout: left as it was.
    NotFormatted,
    /// Code Snippets: show that panel.
    CodeSnippets,
    /// Import Script…: pick a file to insert at the cursor.
    Import,
    /// Export Script…: save this text to a file.
    Export(#[cfg_attr(target_arch = "wasm32", allow(dead_code))] String),
    /// Preferences…: Edit ▸ Preferences on its ActionScript category.
    Preferences,
    /// Help, View Help: SplashCraft Help at the Actions panel.
    Help,
}

/// A toolbar tool.
#[derive(Debug, Clone, PartialEq)]
enum Tool {
    Insert(String),
    /// Script Assist: add this toolbox entry; delete; move the statement up / down.
    AssistAdd(&'static Node),
    AssistDelete,
    AssistMove(bool),
    Assist,
    Find,
    TargetPath,
    Check,
    /// Compile to Assembly.
    Assembly,
    Format,
    Unavailable,
    BlockComment,
    LineComment,
    RemoveComment,
    Toolbox,
    CodeSnippets,
    Hint,
    /// Balance Braces (⌘').
    Balance,
    /// Indent Code (⌘], true) / Outdent Code (⌘[).
    Indent(bool),
    /// Code Collapse: between braces (⇧⌘'), the selection (⇧⌘C), outside it (⌥⌘C).
    Collapse(Fold),
    /// The Help button, View Help.
    Help,
    /// Expand Selection (⇧⌘X), Expand All (⌥⌘X).
    Expand(bool),
    /// The editor's own commands from its right-click menu: replayed as key events.
    Edit(EditCmd),
}

/// Code Collapse's kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    Braces,
    Selection,
    Outside,
}

/// The right-click menu's editing commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditCmd {
    SelectAll,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
}

fn timeline_label(s: &Session, t: &TimelineRef) -> String {
    match t {
        TimelineRef::Scene(i) => s
            .scene_names()
            .get(*i)
            .cloned()
            .unwrap_or_else(|| format!("Scene {}", i + 1)),
        TimelineRef::Symbol(n) => n.clone(),
    }
}

fn current(s: &Session, as3: bool) -> Current {
    let none = |title| Current {
        target: None,
        text: String::new(),
        title,
        tab: String::new(),
        refused: false,
    };
    // One button or movie clip instance selected.
    if let [er] = s.selection[..] {
        let path = s.path(er);
        if let Some(PageElement::SymbolInstance(i)) = ide_command::element(&s.doc, &path)
            && i.symbol_type.as_deref() != Some("graphic")
        {
            if as3 {
                return Current {
                    refused: true,
                    tab: "---".into(),
                    ..none("ACTIONS")
                };
            }
            let button = i.symbol_type.as_deref() == Some("button");
            let name = i
                .name
                .clone()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| i.library_item_name.clone().unwrap_or_default());
            return Current {
                target: Some(Target::Instance(path.clone())),
                text: i.script().unwrap_or_default(),
                title: if button {
                    "ACTIONS - BUTTON"
                } else {
                    "ACTIONS - MOVIE CLIP"
                },
                tab: name,
                refused: false,
            };
        }
    }
    // The current layer's keyframe at the current (or first selected) frame.
    let li = s.selected_layer.unwrap_or(0);
    let f = s.frame_sel.map_or(s.current().frame, |x| x.frames.0);
    let Some(layer) = s.timeline().and_then(|t| t.layers.as_ref()?.iter().nth(li)) else {
        return none("ACTIONS");
    };
    let Some(fr) = layer.frames.as_ref().and_then(|fs| {
        fs.iter().find(|fr| {
            let i = fr.index.unwrap_or(0);
            i <= f && f < i + fr.duration()
        })
    }) else {
        return none("ACTIONS");
    };
    let start = fr.index.unwrap_or(0);
    let lname = layer.name.clone().unwrap_or_default();
    Current {
        target: Some(Target::Frame(s.current().timeline.clone(), li, start)),
        text: fr.script().unwrap_or_default(),
        title: "ACTIONS - FRAME",
        tab: format!("{lname} : {}", start + 1),
        refused: false,
    }
}

/// The script the panel shows for the selection.
#[cfg(test)]
pub fn script_shown(s: &Session, as3: bool) -> String {
    current(s, as3).text
}

/// Whether a pinned script's keyframe or instance is still there.
fn still_there(s: &Session, pinned: &Current) -> bool {
    match &pinned.target {
        Some(Target::Frame(tl, li, start)) => (s.doc.timeline(tl))
            .and_then(|t| t.layers.as_ref()?.iter().nth(*li))
            .and_then(|l| l.frames.as_ref())
            .is_some_and(|f| f.iter().any(|f| f.index.unwrap_or(0) == *start)),
        Some(Target::Instance(p)) => matches!(
            ide_command::element(&s.doc, p),
            Some(PageElement::SymbolInstance(_))
        ),
        None => false,
    }
}

/// The pinned script as the document holds it now.
fn refresh(s: &Session, pinned: &Current) -> Current {
    let mut c = pinned.clone();
    c.text = match &pinned.target {
        Some(Target::Frame(tl, li, start)) => s
            .doc
            .timeline(tl)
            .and_then(|t| t.layers.as_ref()?.iter().nth(*li))
            .and_then(|l| {
                l.frames
                    .as_ref()?
                    .iter()
                    .find(|f| f.index.unwrap_or(0) == *start)
            })
            .and_then(|f| f.script())
            .unwrap_or_default(),
        Some(Target::Instance(p)) => match ide_command::element(&s.doc, p) {
            Some(PageElement::SymbolInstance(i)) => i.script().unwrap_or_default(),
            _ => String::new(),
        },
        None => String::new(),
    };
    c
}

/// The 1-based line and column of char index `at` in `text`, and its line count.
fn line_col(text: &str, at: usize) -> (usize, usize, usize) {
    let before: String = text.chars().take(at).collect();
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, col, text.matches('\n').count() + 1)
}

pub(crate) fn byte_of(text: &str, ch: usize) -> usize {
    text.char_indices().nth(ch).map_or(text.len(), |(b, _)| b)
}

/// The event an editing command is in the text editor (none for Select All and Paste).
pub(crate) fn edit_event(cmd: EditCmd) -> Option<egui::Event> {
    use egui::{Event, Key, Modifiers};
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    match cmd {
        EditCmd::Undo => Some(key(Key::Z, Modifiers::COMMAND)),
        EditCmd::Redo => Some(key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT)),
        EditCmd::Cut => Some(Event::Cut),
        EditCmd::Copy => Some(Event::Copy),
        EditCmd::Delete => Some(key(Key::Delete, Modifiers::NONE)),
        EditCmd::SelectAll | EditCmd::Paste => None,
    }
}

/// The editor `id` keeps the keyboard on Escape (egui would take it away before the
/// editor sees the key): Esc starts an Esc shortcut key, or closes a code hint.
pub(crate) fn keep_escape(ui: &egui::Ui, id: egui::Id) {
    if ui.memory(|m| m.has_focus(id)) {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });
    }
}

/// A script editor's command from its right-click menu or keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeMenu {
    Edit(EditCmd),
    /// View Help.
    Help,
    CollapseBraces,
    CollapseSel,
    CollapseOutside,
    ExpandSel,
    ExpandAll,
    BlockComment,
    LineComment,
    RemoveComment,
    /// Run Script: a JSFL file run on the open document (the Scripts panel's).
    RunScript,
}

/// Whether a text editor showing `text` has a change to undo, and one to redo. (Its undo steps
/// hold the cursor too: steps that only move it don't count.)
pub(crate) fn undo_state(state: &egui::text_edit::TextEditState, text: &str) -> (bool, bool) {
    let mut undoer = state.undoer();
    let mut at = (
        state.cursor.char_range().unwrap_or_default(),
        text.to_owned(),
    );
    let redo = undoer.has_redo(&at);
    while let Some(step) = undoer.undo(&at).cloned() {
        if step.1 != text {
            return (true, redo);
        }
        at = step;
    }
    (false, redo)
}

/// A script editor's right-click menu: legacy 5.5's (menu 47). `collapse`: whether Code Collapse is
/// there; `folded`: whether something is collapsed; `run`: whether Run Script is (a JSFL file's);
/// `undo`: whether there is something to undo and to redo ([`undo_state`]). What is greyed is
/// legacy 5.5's (Code Collapse never is, where the file has it; Paste is there without text on
/// the clipboard, which we can't see).
pub(crate) fn code_menu(
    ui: &mut egui::Ui,
    has_sel: bool,
    collapse: bool,
    undo: (bool, bool),
    run: bool,
) -> Option<CodeMenu> {
    let mut cmd = None;
    let mut item = |ui: &mut egui::Ui, on: bool, label: &str, c: CodeMenu| {
        if ui.add_enabled(on, egui::Button::new(label)).clicked() {
            cmd = Some(c);
            ui.close();
        }
    };
    item(ui, true, "Select All", CodeMenu::Edit(EditCmd::SelectAll));
    ui.separator();
    item(ui, undo.0, "Undo", CodeMenu::Edit(EditCmd::Undo));
    item(ui, undo.1, "Redo", CodeMenu::Edit(EditCmd::Redo));
    ui.separator();
    item(ui, has_sel, "Cut", CodeMenu::Edit(EditCmd::Cut));
    item(ui, has_sel, "Copy", CodeMenu::Edit(EditCmd::Copy));
    item(ui, true, "Paste", CodeMenu::Edit(EditCmd::Paste));
    item(ui, has_sel, "Delete", CodeMenu::Edit(EditCmd::Delete));
    ui.separator();
    item(
        ui,
        collapse,
        "Collapse Between Braces",
        CodeMenu::CollapseBraces,
    );
    item(ui, collapse, "Collapse Selection", CodeMenu::CollapseSel);
    item(
        ui,
        collapse,
        "Collapse Outside Selection",
        CodeMenu::CollapseOutside,
    );
    item(ui, collapse, "Expand Selection", CodeMenu::ExpandSel);
    item(ui, collapse, "Expand All", CodeMenu::ExpandAll);
    ui.separator();
    item(ui, true, "Apply /* */ Comment", CodeMenu::BlockComment);
    item(ui, true, "Apply // Comment", CodeMenu::LineComment);
    item(ui, true, "Remove Comment", CodeMenu::RemoveComment);
    ui.separator();
    // A JSFL file's; breakpoints are the debugger's (not there).
    item(ui, run, "Run Script", CodeMenu::RunScript);
    ui.separator();
    ui.add_enabled(false, egui::Button::new("Toggle Breakpoint"));
    ui.add_enabled(false, egui::Button::new("Remove Breakpoints in This File"));
    ui.separator();
    // Legacy 5.5's opens its reference, which we don't have: SplashCraft Help at the editor.
    item(ui, true, "View Help", CodeMenu::Help);
    cmd
}

/// What is typed of a member after the dot hint `h` came from, the cursor at char `at`.
pub(crate) fn typed_part(h: &Option<Shown>, text: &str, at: usize) -> String {
    match h {
        Some(Shown::Members { from, .. }) if at >= *from => {
            text.chars().skip(*from).take(at - from).collect()
        }
        _ => String::new(),
    }
}

/// The member menu's choice, taken from `h`: where it goes (from char `from` to the cursor),
/// what is typed there (a method with its `(`), and whether it is a method (its syntax
/// hint comes next).
pub(crate) fn accepted(
    h: &mut Option<Shown>,
    text: &str,
    at: usize,
) -> Option<(usize, String, bool)> {
    let typed = typed_part(h, text, at);
    let Some(Shown::Members { list, from, sel }) = h.take() else {
        return None;
    };
    let m = narrowed(&list, &typed).get(sel).copied().cloned()?;
    let mut name = m.name.clone();
    let method = m.is_method();
    if method {
        name.push('(');
    }
    Some((from, name, method))
}

/// Opens the hint asked for (`want`), and closes one whose place the cursor (char `at`) has
/// left.
pub(crate) fn update_hint(
    h: &mut Option<Shown>,
    want: &mut bool,
    hints: &crate::code_hints::Hints,
    text: &str,
    at: usize,
) {
    use crate::code_hints::{Place, place};
    if std::mem::take(want) {
        *h = match place(hints, text, at) {
            Some(Place::Members { class, from }) => {
                let list = hints.members_of(&class);
                (!list.is_empty()).then_some(Shown::Members { list, from, sel: 0 })
            }
            Some(Place::Call { callee, open }) => {
                let sigs = hints.calls_of(text, &callee);
                (!sigs.is_empty()).then_some(Shown::Call {
                    sigs,
                    open,
                    which: 0,
                })
            }
            None => None,
        };
        return;
    }
    let keep = match &*h {
        Some(Shown::Members { list, from, .. }) => {
            at >= *from && !narrowed(list, &typed_part(h, text, at)).is_empty()
        }
        Some(Shown::Call { open, .. }) => {
            matches!(place(hints, text, at), Some(Place::Call { open: o, .. }) if o == *open)
        }
        None => true,
    };
    if !keep {
        *h = None;
    }
}

/// Code Collapse's regions (chars) for the selection, bytes `a..b` of `text`.
pub(crate) fn fold_regions(text: &str, a: usize, b: usize, kind: Fold) -> Vec<(usize, usize)> {
    let c = |p| char_of(text, p);
    match kind {
        Fold::Braces => ide_command::code_edit::balance(text, a, b)
            .map(|(a, b)| vec![(c(a), c(b))])
            .unwrap_or_default(),
        Fold::Selection => vec![(c(a), c(b))],
        Fold::Outside => vec![(0, c(a)), (c(b), text.chars().count())],
    }
}

/// A collapsed region (chars `s..e`) added to `folds`: regions inside it go into it, one it
/// overlaps leaves it as it is. Whether it was added.
pub(crate) fn add_fold(folds: &mut Vec<(usize, usize)>, (s, e): (usize, usize)) -> bool {
    if e <= s
        || folds
            .iter()
            .any(|&(fs, fe)| fs < e && fe > s && !(s <= fs && fe <= e))
    {
        return false;
    }
    folds.retain(|&(fs, fe)| !(s <= fs && fe <= e));
    folds.push((s, e));
    folds.sort_unstable();
    true
}

/// Expand Selection (the regions the selection `sel` touches) or Expand All.
pub(crate) fn expand(folds: &mut Vec<(usize, usize)>, sel: (usize, usize), all: bool) {
    if all {
        folds.clear();
    } else {
        let (ca, cb) = (sel.0.min(sel.1), sel.0.max(sel.1));
        folds.retain(|&(s, e)| !(s <= cb && e >= ca));
    }
}

/// An edit in the view (`was`, now `now`) made in `text`: a change touching a collapsed
/// region's label replaces the whole region; regions after it move.
pub(crate) fn view_edit(
    text: &mut String,
    folds: &mut Vec<(usize, usize)>,
    was: &FoldView,
    now: &str,
) {
    let old: Vec<char> = was.text.chars().collect();
    let new: Vec<char> = now.chars().collect();
    let pre = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let max_suf = old.len().min(new.len()) - pre;
    let suf = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(max_suf)
        .take_while(|(a, b)| a == b)
        .count();
    let (fs, fe) = (
        was.to_full(pre, false),
        was.to_full(old.len() - suf, true)
            .max(was.to_full(pre, false)),
    );
    let ins: String = new[pre..new.len() - suf].iter().collect();
    let (bs, be) = (byte_of(text, fs), byte_of(text, fe));
    text.replace_range(bs..be, &ins);
    let delta = ins.chars().count() as isize - (fe - fs) as isize;
    folds.retain(|&(s, e)| !(s < fe && e > fs) && !(s == fs && fe > fs));
    for f in folds.iter_mut() {
        if f.0 >= fe {
            f.0 = (f.0 as isize + delta) as usize;
            f.1 = (f.1 as isize + delta) as usize;
        }
    }
}

/// What the editor shows: the script with each collapsed region as its label (Code Collapse).
pub(crate) struct FoldView {
    /// Per region: its chars `s..e` in the script, where its label starts in the view and
    /// the label's length (chars).
    pub(crate) spans: Vec<(usize, usize, usize, usize)>,
    pub(crate) text: String,
    /// The labels' byte ranges in `text`.
    pub(crate) labels: Vec<std::ops::Range<usize>>,
}

impl FoldView {
    pub(crate) fn new(full: &str, folds: &[(usize, usize)]) -> Self {
        let mut text = String::with_capacity(full.len());
        let mut spans = Vec::new();
        let mut labels = Vec::new();
        let mut from = 0;
        let mut view_chars = 0;
        for &(s, e) in folds {
            let (bs, be) = (byte_of(full, s), byte_of(full, e));
            if s < from || bs >= be {
                continue;
            }
            let before = &full[byte_of(full, from)..bs];
            text.push_str(before);
            view_chars += before.chars().count();
            let label = ide_command::code_edit::fold_label(&full[bs..be]);
            let n = label.chars().count();
            labels.push(text.len()..text.len() + label.len());
            text.push_str(&label);
            spans.push((s, e, view_chars, n));
            view_chars += n;
            from = e;
        }
        text.push_str(&full[byte_of(full, from)..]);
        Self {
            spans,
            text,
            labels,
        }
    }

    /// Script char `p` in the view (inside a region: after its label).
    pub(crate) fn to_view(&self, p: usize) -> usize {
        let mut shift = 0isize;
        for &(s, e, v, n) in &self.spans {
            if p <= s {
                break;
            }
            if p < e {
                return v + n;
            }
            shift += (e - s) as isize - n as isize;
        }
        (p as isize - shift).max(0) as usize
    }

    /// View char `v` in the script (inside a label: the region's start, or with `end` its
    /// end).
    pub(crate) fn to_full(&self, v: usize, end: bool) -> usize {
        let mut shift = 0isize;
        for &(s, e, vs, n) in &self.spans {
            if v <= vs {
                break;
            }
            if v < vs + n {
                return if end { e } else { s };
            }
            shift += (e - s) as isize - n as isize;
        }
        (v as isize + shift).max(0) as usize
    }
}

/// `job`'s text in `ranges` (bytes) on `bg`: the collapsed regions' labels.
pub(crate) fn mark_labels(
    job: &mut egui::text::LayoutJob,
    ranges: &[std::ops::Range<usize>],
    bg: egui::Color32,
) {
    if ranges.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(job.sections.len() + 2 * ranges.len());
    for sec in std::mem::take(&mut job.sections) {
        let (start, end) = (sec.byte_range.start.0, sec.byte_range.end.0);
        let mut cuts = vec![start, end];
        for r in ranges {
            for p in [r.start, r.end] {
                if p > start && p < end {
                    cuts.push(p);
                }
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        for (k, w) in cuts.windows(2).enumerate() {
            let mut format = sec.format.clone();
            if ranges.iter().any(|r| r.start <= w[0] && w[1] <= r.end) {
                format.background = bg;
            }
            out.push(egui::text::LayoutSection {
                leading_space: if k == 0 { sec.leading_space } else { 0.0 },
                byte_range: egui::text::ByteIndex(w[0])..egui::text::ByteIndex(w[1]),
                format,
            });
        }
    }
    job.sections = out;
}

/// Before drawing the text editor `id`: what is selected in it, if the right mouse button is
/// down. egui takes that button as it takes the left one, and lets the selection go that the
/// right-click menu is for. For [`keep_selection`].
pub(crate) fn kept_selection(ui: &egui::Ui, id: egui::Id) -> Option<egui::text::CCursorRange> {
    if !ui.input(|i| i.pointer.secondary_down() || i.pointer.secondary_pressed()) {
        return None;
    }
    egui::text_edit::TextEditState::load(ui.ctx(), id)?
        .cursor
        .char_range()
}

/// After it: a right-click in the selection leaves it as it was, one beside it puts the cursor
/// there.
pub(crate) fn keep_selection(
    ui: &egui::Ui,
    out: &mut egui::text_edit::TextEditOutput,
    was: Option<egui::text::CCursorRange>,
) {
    let (Some(was), Some(now)) = (was, out.state.cursor.char_range()) else {
        return;
    };
    let [a, b] = was.sorted_cursors();
    let at = now.primary.index;
    let pressed = ui.input(|i| i.pointer.secondary_pressed());
    if pressed && !(a.index < b.index && a.index <= at && at <= b.index) {
        return;
    }
    out.cursor_range = Some(was);
    out.state.cursor.set_char_range(Some(was));
    out.state.clone().store(ui.ctx(), out.response.id);
}

/// A ▶ beside each collapsed region of `view`, laid out as `galley`: `place` is the middle of
/// their column and where the galley is, `size` a mark's. The region whose mark was clicked:
/// to be expanded.
pub(crate) fn fold_marks(
    ui: &egui::Ui,
    id: egui::Id,
    place: (f32, egui::Pos2),
    galley: &egui::Galley,
    view: &FoldView,
    size: (f32, f32),
) -> Option<usize> {
    let mut clicked = None;
    for (k, &(_, _, vs, _)) in view.spans.iter().enumerate() {
        let p = galley.pos_from_cursor(egui::text::CCursor::new(vs));
        let y = place.1.y + p.min.y + size.1 / 2.0;
        let r = egui::Rect::from_center_size(egui::pos2(place.0, y), size.into());
        if ui
            .interact(r, id.with(("fold", k)), egui::Sense::click())
            .on_hover_text("Expand")
            .clicked()
        {
            clicked = Some(k);
        }
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            "▶",
            egui::FontId::proportional(9.0),
            crate::theme::gray(0x60),
        );
    }
    clicked
}

/// The char index of byte `b` of `text`.
pub(crate) fn char_of(text: &str, b: usize) -> usize {
    text[..b.min(text.len())].chars().count()
}

// ---------------------------------------------------------------------------------------
// The Script Navigator

/// Where a navigator entry goes.
#[derive(Debug, Clone, PartialEq)]
enum Nav {
    /// Timeline, layer, frame.
    Frame(TimelineRef, usize, u32),
    /// Timeline, layer, keyframe (in the layer's list), element, frame.
    Instance(TimelineRef, usize, usize, usize, u32),
}

struct NavItem {
    label: String,
    nav: Nav,
    button: bool,
}

/// A timeline's scripts: its frame scripts (`Layer : Frame n`) and the instances with
/// scripts on it (`Symbol, <name>`).
fn scripts_of(t: &ide_model::Timeline, tl: &TimelineRef) -> Vec<NavItem> {
    let mut out = Vec::new();
    for (li, l) in t.layers.iter().flat_map(|x| x.iter()).enumerate() {
        let lname = l.name.clone().unwrap_or_default();
        for (ki, f) in l.frames.iter().flat_map(|x| x.iter()).enumerate() {
            let fi = f.index.unwrap_or(0);
            if f.script().is_some_and(|s| !s.is_empty()) {
                out.push(NavItem {
                    label: format!("{lname} : Frame {}", fi + 1),
                    nav: Nav::Frame(tl.clone(), li, fi),
                    button: false,
                });
            }
            for (ei, e) in f.elements.iter().flat_map(|x| x.iter()).enumerate() {
                if let PageElement::SymbolInstance(i) = e
                    && i.script().is_some_and(|s| !s.is_empty())
                {
                    out.push(NavItem {
                        label: format!(
                            "{}, <{}>",
                            i.library_item_name.clone().unwrap_or_default(),
                            i.name.clone().unwrap_or_default()
                        ),
                        nav: Nav::Instance(tl.clone(), li, ki, ei, fi),
                        button: i.symbol_type.as_deref() == Some("button"),
                    });
                }
            }
        }
    }
    out
}

/// Goes to a script: its timeline, layer and frame (and selects the instance).
fn go(s: &mut Session, nav: &Nav) {
    let (tl, layer, frame) = match nav {
        Nav::Frame(t, l, f) | Nav::Instance(t, l, _, _, f) => (t.clone(), *l, *f),
    };
    if s.current().timeline != tl {
        match &tl {
            TimelineRef::Scene(i) => s.go_to_scene(*i),
            TimelineRef::Symbol(n) => {
                s.exit_to(0);
                s.edit_symbol(n);
            }
        }
    }
    s.selected_layer = Some(layer);
    s.frame_sel = None;
    s.set_frame(frame);
    s.selection.clear();
    if let Nav::Instance(_, l, k, e, _) = nav {
        s.selection = vec![ide_render::ElementRef {
            layer: *l,
            keyframe: *k,
            element: *e,
        }];
    }
}

// ---------------------------------------------------------------------------------------
// Insert Target Path

/// The named movie clip and button instances on a timeline's frames, with their symbols.
fn named(t: &ide_model::Timeline) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in t.layers.iter().flat_map(|x| x.iter()) {
        for f in l.frames.iter().flat_map(|x| x.iter()) {
            for e in f.elements.iter().flat_map(|x| x.iter()) {
                if let PageElement::SymbolInstance(i) = e
                    && i.symbol_type.as_deref() != Some("graphic")
                    && let Some(n) = i.name.clone().filter(|n| !n.is_empty())
                    && !out.iter().any(|(x, _)| *x == n)
                {
                    out.push((n, i.library_item_name.clone().unwrap_or_default()));
                }
            }
        }
    }
    out
}

/// Insert Target Path's tree: each named instance, and the named instances inside its
/// symbol.
fn target_tree(
    ui: &mut egui::Ui,
    s: &Session,
    t: &ide_model::Timeline,
    at: &mut Vec<String>,
    chosen: &mut Vec<String>,
    depth: usize,
) {
    if depth > 8 {
        return;
    }
    for (name, sym) in named(t) {
        at.push(name.clone());
        let selected = *chosen == *at;
        let inner = s.doc.timeline(&TimelineRef::Symbol(sym.clone()));
        let has_kids = inner.is_some_and(|i| !named(i).is_empty());
        if !has_kids {
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                if ui.selectable_label(selected, &name).clicked() {
                    *chosen = at.clone();
                }
            });
        } else {
            let id = ui.make_persistent_id(("target", at.clone()));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                .show_header(ui, |ui| {
                    if ui.selectable_label(selected, &name).clicked() {
                        *chosen = at.clone();
                    }
                })
                .body(|ui| {
                    if let Some(i) = inner {
                        target_tree(ui, s, i, at, chosen, depth + 1);
                    }
                });
        }
        at.pop();
    }
}

/// The script editor.
pub(crate) fn editor_id() -> egui::Id {
    egui::Id::new("actions editor")
}

impl ActionsPanel {
    /// Whether the script editor has the keyboard.
    pub(crate) fn typing(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(editor_id()))
    }

    /// Puts an edited script where it belongs.
    pub fn commit(&mut self, s: &mut Session) {
        let Some(target) = self.target.clone() else {
            return;
        };
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let text = st::from_lf(&self.text, self.ending);
        match target {
            Target::Frame(tl, layer, start) => {
                // A pinned script of another timeline.
                if tl != s.current().timeline {
                    let text = (!text.is_empty()).then_some(text);
                    let op = ide_command::frames::Op::Script(start, text);
                    if let Err(e) = s.frame_script_in(&tl, layer, &op) {
                        log::warn!("Actions: {e}");
                    }
                    return;
                }
                let sel = FrameSel {
                    layers: (layer, layer),
                    frames: (start, start + 1),
                };
                let keep = s.frame_sel;
                let text = (!text.is_empty()).then_some(text);
                if let Err(e) = s.frames_op(
                    "Actions",
                    sel,
                    &ide_command::frames::Op::Script(start, text),
                ) {
                    log::warn!("Actions: {e}");
                }
                s.frame_sel = keep;
            }
            Target::Instance(path) => {
                if let Err(e) =
                    s.set_instance_at(&path, ide_command::symbol::InstanceProp::Script(text))
                {
                    log::warn!("Actions: {e}");
                }
            }
        }
    }

    /// Another document becomes the active one: the edit goes to `s` (the one left), and
    /// the panel loads afresh. The document keeps its pinned scripts.
    pub fn leave(&mut self, s: &mut Session) {
        self.commit(s);
        self.target = None;
        self.text.clear();
        self.dirty = false;
        self.take_pins(0);
        self.find = None;
        self.target_path = None;
    }

    /// The pinned scripts of document `id`, those of the one before put away.
    fn take_pins(&mut self, id: u64) {
        if self.pins_of == id {
            return;
        }
        let was = (std::mem::take(&mut self.pins), self.pin.take());
        if !was.0.is_empty() {
            self.other_pins.insert(self.pins_of, was);
        }
        (self.pins, self.pin) = self.other_pins.remove(&id).unwrap_or_default();
        if self.want_line.is_some() {
            self.pin = None;
        }
        self.pins_of = id;
    }

    /// Pin Script, or Close Script when it is pinned: the script showing. After a close the
    /// next one's tab shows, else the selection's.
    fn toggle_pin(&mut self, now: &Current) {
        match self.pins.iter().position(|p| p.target == now.target) {
            Some(i) => {
                self.pins.remove(i);
                self.pin = (i < self.pins.len()).then_some(i);
            }
            None => {
                self.pins.push(now.clone());
                self.pin = Some(self.pins.len() - 1);
            }
        }
    }

    /// After a frame: an edit in a panel no longer shown goes where it belongs.
    pub fn end_frame(&mut self, s: &mut Session) {
        if !self.seen {
            self.commit(s);
        }
        self.seen = false;
    }

    /// Replaces the selection with `text`, the cursor `cursor` chars into it.
    fn insert(&mut self, text: &str, cursor: usize) {
        let (a, b) = (self.sel.0.min(self.sel.1), self.sel.0.max(self.sel.1));
        let (ba, bb) = (byte_of(&self.text, a), byte_of(&self.text, b));
        self.text.replace_range(ba..bb, text);
        self.set_sel = Some((a + cursor, a + cursor));
        self.dirty = true;
    }

    /// What is typed of a member after the dot the menu hint came from.
    fn typed_part(&self) -> String {
        typed_part(&self.hint, &self.text, self.sel.0)
    }

    /// The menu hint's chosen member typed in place of what was typed of it; a method's
    /// `(` too, which brings up its syntax.
    fn accept_member(&mut self) {
        let Some((from, text, method)) = accepted(&mut self.hint, &self.text, self.sel.0) else {
            return;
        };
        self.want_hint |= method;
        self.sel = (from, self.sel.0.max(from));
        let n = text.chars().count();
        self.insert(&text, n);
    }

    /// Opens the hint asked for, and closes one whose place the cursor has left.
    fn update_hint(&mut self, hints: &crate::code_hints::Hints) {
        // A cursor still to be placed (after an insertion): next frame.
        if self.set_sel.is_some() {
            return;
        }
        update_hint(
            &mut self.hint,
            &mut self.want_hint,
            hints,
            &self.text,
            self.sel.0,
        );
    }

    /// The selection as a byte range, in order.
    fn sel_bytes(&self) -> (usize, usize) {
        let (a, b) = (self.sel.0.min(self.sel.1), self.sel.0.max(self.sel.1));
        (byte_of(&self.text, a), byte_of(&self.text, b))
    }

    /// `text` in place of the script, bytes `a..b` of it selected.
    fn replace_text(&mut self, text: String, a: usize, b: usize) {
        let (ca, cb) = (char_of(&text, a), char_of(&text, b));
        if text != self.text {
            self.text = text;
            self.dirty = true;
        }
        self.set_sel = Some((ca, cb));
    }

    /// The editing commands: Balance Braces, Indent/Outdent Code, the comments, Code Collapse, and
    /// the right-click menu's Undo, Cut, ….
    fn edit_cmd(&mut self, tool: Tool) {
        use ide_command::code_edit as ce;
        let (a, b) = self.sel_bytes();
        match tool {
            Tool::BlockComment => {
                let (t, a, b) = ce::block_comment(&self.text, a, b);
                self.replace_text(t, a, b);
            }
            Tool::LineComment => {
                let (t, a, b) = ce::line_comment(&self.text, a, b);
                self.replace_text(t, a, b);
            }
            Tool::RemoveComment => {
                let (t, a, b) = ce::remove_comment(&self.text, a, b);
                self.replace_text(t, a, b);
            }
            Tool::Balance => {
                if let Some((a, b)) = ce::balance(&self.text, a, b) {
                    self.set_sel = Some((char_of(&self.text, a), char_of(&self.text, b)));
                }
            }
            Tool::Indent(more) => {
                let (t, a, b) = ce::indent(&self.text, a, b, more);
                self.replace_text(t, a, b);
            }
            Tool::Collapse(kind) => {
                for r in fold_regions(&self.text, a, b, kind) {
                    if add_fold(&mut self.folds, r) {
                        self.fold_text = self.text.clone();
                    }
                }
            }
            Tool::Expand(all) => expand(&mut self.folds, self.sel, all),
            Tool::Help => self.want_help = true,
            Tool::Edit(cmd) => match cmd {
                EditCmd::SelectAll => self.set_sel = Some((0, self.text.chars().count())),
                // The window is asked for the clipboard: a paste event follows.
                EditCmd::Paste => self.paste = true,
                _ => self.pending.extend(edit_event(cmd)),
            },
            _ => {}
        }
    }

    /// The toolbar, in legacy 5.5's order.
    fn toolbar(&mut self, ui: &mut egui::Ui, enabled: bool, as3: bool) -> Option<Tool> {
        let mut tool = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let add = icons::button(ui, Icon::ActAdd, false, enabled, true)
                .on_hover_text("Add a new item to the script");
            let assist = self.assist;
            if enabled {
                let entries = tb::toolbox_for(as3, assist);
                egui::Popup::menu(&add).show(|ui| {
                    if entries.is_empty() {
                        ui.weak("Legacy 5.5's ActionsPanel files aren't in the settings folder.");
                    }
                    for n in entries {
                        if let Some(n) = add_menu(ui, n) {
                            tool = Some(if assist {
                                Tool::AssistAdd(n)
                            } else {
                                Tool::Insert(n.text.clone().unwrap_or_default())
                            });
                        }
                    }
                });
            }
            if assist {
                // Script Assist's toolbar.
                let unit = self
                    .assist_sel
                    .and_then(|i| crate::script_assist::unit(&self.assist_list(), i));
                let n = self.assist_list().len();
                let sa: [(Icon, &str, Tool, bool); 5] = [
                    (
                        Icon::ActRemoveComment,
                        "Delete the selected action(s)",
                        Tool::AssistDelete,
                        unit.is_some(),
                    ),
                    (Icon::ActFind, "Find", Tool::Find, true),
                    (
                        Icon::ActTarget,
                        "Insert a target path",
                        Tool::Unavailable,
                        false,
                    ),
                    (
                        Icon::ActCollapseBraces,
                        "Move the selected action(s) up",
                        Tool::AssistMove(true),
                        unit.is_some_and(|(a, _)| a > 0),
                    ),
                    (
                        Icon::ActExpandAll,
                        "Move the selected action(s) down",
                        Tool::AssistMove(false),
                        unit.is_some_and(|(_, b)| b + 1 < n),
                    ),
                ];
                for (k, (icon, tip, t, on)) in sa.into_iter().enumerate() {
                    let on = on && enabled;
                    let r = if k == 0 {
                        ui.add_enabled(on, egui::Button::new("\u{2212}").small())
                    } else if k >= 3 {
                        ui.add_enabled(
                            on,
                            egui::Button::new(if k == 3 { "\u{25B2}" } else { "\u{25BC}" }).small(),
                        )
                    } else {
                        icons::button(ui, icon, false, on, false)
                    };
                    if r.on_hover_text(tip).clicked() && on {
                        tool = Some(t);
                    }
                }
                ui.add_space(12.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui.small_button("Code Snippets").clicked() {
                    tool = Some(Tool::CodeSnippets);
                }
                if ui
                    .selectable_label(true, egui::RichText::new("Script Assist").small())
                    .clicked()
                {
                    tool = Some(Tool::Assist);
                }
                if ui.small_button("Help").clicked() {
                    self.want_help = true;
                }
                return;
            }
            let buttons: [(Icon, &str, Tool, bool); 13] = [
                (Icon::ActFind, "Find", Tool::Find, true),
                (
                    Icon::ActTarget,
                    "Insert a target path",
                    Tool::TargetPath,
                    true,
                ),
                (Icon::ActCheck, "Check syntax", Tool::Check, true),
                (Icon::ActFormat, "Auto format", Tool::Format, true),
                (Icon::ActHint, "Show code hint", Tool::Hint, true),
                (Icon::ActDebug, "Debug options", Tool::Unavailable, false),
                (
                    Icon::ActCollapseBraces,
                    "Collapse between braces",
                    Tool::Collapse(Fold::Braces),
                    true,
                ),
                (
                    Icon::ActCollapseSelection,
                    "Collapse selection",
                    Tool::Collapse(Fold::Selection),
                    true,
                ),
                (Icon::ActExpandAll, "Expand all", Tool::Expand(true), true),
                (
                    Icon::ActBlockComment,
                    "Apply block comment",
                    Tool::BlockComment,
                    true,
                ),
                (
                    Icon::ActLineComment,
                    "Apply line comment",
                    Tool::LineComment,
                    true,
                ),
                (
                    Icon::ActRemoveComment,
                    "Remove comment",
                    Tool::RemoveComment,
                    true,
                ),
                (Icon::ActToolbox, "Show/Hide Toolbox", Tool::Toolbox, true),
            ];
            for (i, (icon, tip, t, on)) in buttons.into_iter().enumerate() {
                if matches!(i, 1 | 4 | 6 | 9 | 12) {
                    ui.add_space(6.0);
                }
                let on = on && (enabled || t == Tool::Toolbox);
                if icons::button(ui, icon, false, on, false)
                    .on_hover_text(tip)
                    .clicked()
                    && on
                {
                    tool = Some(t);
                }
                // Compile to Assembly, beside Check Syntax.
                if i == 2
                    && ui
                        .add_enabled(
                            enabled,
                            egui::Button::new(egui::RichText::new("ASM").small()),
                        )
                        .on_hover_text(
                            "Compile to assembly: the script's bytecode in a new script tab",
                        )
                        .clicked()
                {
                    tool = Some(Tool::Assembly);
                }
            }
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui.small_button("Code Snippets").clicked() {
                tool = Some(Tool::CodeSnippets);
            }
            if ui
                .selectable_label(false, egui::RichText::new("Script Assist").small())
                .on_hover_text("Script Assist")
                .clicked()
            {
                tool = Some(Tool::Assist);
            }
            if ui.small_button("Help").clicked() {
                self.want_help = true;
            }
        });
        tool
    }

    /// Carries out a toolbar tool.
    fn run(&mut self, tool: Tool, as3: bool, now: &Current) -> Option<ActionsAct> {
        match tool {
            Tool::Insert(t) => {
                let (text, c) = tb::insertion(&t);
                self.insert(&text, c);
            }
            Tool::Find => {
                self.find.get_or_insert_with(Find::default);
            }
            Tool::TargetPath => {
                self.target_path = Some(TargetPath {
                    chosen: Vec::new(),
                    relative: true,
                });
            }
            Tool::Check => {
                let source = match now.target.clone()? {
                    Target::Frame(timeline, layer, frame) => ide_publish::Source::Frame {
                        timeline,
                        layer,
                        frame,
                    },
                    Target::Instance(path) => ide_publish::Source::Instance(path),
                };
                return Some(ActionsAct::Check(source, self.text.clone()));
            }
            Tool::Assembly => {
                let source = match now.target.clone()? {
                    Target::Frame(timeline, layer, frame) => ide_publish::Source::Frame {
                        timeline,
                        layer,
                        frame,
                    },
                    Target::Instance(path) => ide_publish::Source::Instance(path),
                };
                return Some(ActionsAct::Assembly(source));
            }
            Tool::Format => {
                // Preferences ▸ Auto Format; AS3 documents format less (legacy 5.5).
                let f = st::auto_format_with(&self.text, &crate::prefs::behavior().format, as3);
                // Only a format that keeps the code as it was.
                if !st::same_code(&self.text, &f)
                    || !ide_publish::still_compiles(as3, &self.text, &f)
                {
                    return Some(ActionsAct::NotFormatted);
                }
                if f != self.text {
                    self.text = f;
                    self.dirty = true;
                    self.set_sel = Some((0, 0));
                }
            }
            Tool::BlockComment
            | Tool::LineComment
            | Tool::RemoveComment
            | Tool::Balance
            | Tool::Indent(_)
            | Tool::Collapse(_)
            | Tool::Expand(_)
            | Tool::Help
            | Tool::Edit(_) => self.edit_cmd(tool),
            Tool::Toolbox => self.toolbox_hidden = !self.toolbox_hidden,
            Tool::CodeSnippets => return Some(ActionsAct::CodeSnippets),
            Tool::Hint => {
                self.want_hint = true;
                self.set_sel = Some(self.sel);
            }
            Tool::Unavailable => {}
            Tool::Assist => {
                self.assist = !self.assist;
                self.assist_sel = None;
                self.assist_form = None;
            }
            Tool::AssistAdd(n) => {
                let stmts = crate::script_assist::added(n);
                let (l, sel) =
                    crate::script_assist::add(&self.assist_list(), self.assist_sel, &stmts);
                self.assist_set(l, sel);
            }
            Tool::AssistDelete => {
                if let Some(i) = self.assist_sel
                    && let Some((l, sel)) = crate::script_assist::delete(&self.assist_list(), i)
                {
                    self.assist_set(l, sel);
                }
            }
            Tool::AssistMove(up) => {
                if let Some(i) = self.assist_sel
                    && let Some((l, sel)) =
                        crate::script_assist::move_by(&self.assist_list(), i, up)
                {
                    self.assist_set(l, Some(sel));
                }
            }
        }
        None
    }

    /// The script's statements (Script Assist).
    fn assist_list(&self) -> Vec<String> {
        crate::script_assist::split(&self.text)
    }

    /// Script Assist changed the statements: the script written again.
    fn assist_set(&mut self, list: Vec<String>, sel: Option<usize>) {
        let text = crate::script_assist::render(&list);
        if text != self.text {
            self.text = text;
            self.dirty = true;
        }
        self.assist_sel = sel;
        self.assist_form = None;
    }

    /// Script Assist's form for the selected statement and the statement list; returns
    /// whether the script lost focus (to commit).
    fn assist_view(&mut self, ui: &mut egui::Ui, s: &Session, as3: bool, height: f32) {
        use crate::script_assist as sa;
        let list = self.assist_list();
        if self.assist_sel.is_some_and(|i| i >= list.len()) {
            self.assist_sel = None;
        }
        let tb = tb::toolbox_for(as3, true);
        // The form, kept while it's edited.
        egui::Frame::new().show(ui, |ui| {
            ui.set_min_height(130.0);
            ui.set_width(ui.available_width());
            let Some(i) = self.assist_sel else {
                ui.add_space(4.0);
                return;
            };
            let fresh = !matches!(&self.assist_form, Some((k, t, _)) if *k == i && *t == list[i]);
            if fresh {
                let f = sa::form(&list, i, tb, &s.scene_names(), &[]);
                self.assist_form = Some((i, list[i].clone(), f));
            }
            let Some((_, held, f)) = &mut self.assist_form else {
                return;
            };
            let mut written = None;
            egui::ScrollArea::vertical()
                .id_salt("script assist form")
                .max_height(160.0)
                .show(ui, |ui| {
                    if sa::form_ui(ui, f) {
                        let new = sa::emit(f);
                        if new != list[i] {
                            *held = new.clone();
                            written = Some(new);
                        }
                    }
                });
            if let Some(new) = written {
                let mut l = list.clone();
                l[i] = new;
                self.text = sa::render(&l);
                self.dirty = true;
            }
        });
        ui.separator();
        // The statements, a line each; a click selects one.
        let list = self.assist_list();
        let depths = sa::depths(&list);
        let words = crate::code_color::words(as3);
        let font = crate::prefs::behavior().script.font();
        egui::ScrollArea::both()
            .id_salt("script assist list")
            .max_height((height - 170.0).max(60.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, st) in list.iter().enumerate() {
                    let line = format!("{}{st}", "    ".repeat(depths[i]));
                    let job = crate::code_color::job(&line, words, font.clone());
                    ui.horizontal(|ui| {
                        if !self.no_numbers {
                            ui.add_sized(
                                [28.0, 14.0],
                                egui::Label::new(
                                    egui::RichText::new((i + 1).to_string()).monospace().weak(),
                                ),
                            );
                        }
                        let on = self.assist_sel == Some(i);
                        let r = ui.add(egui::Button::selectable(on, job));
                        if r.clicked() {
                            self.assist_sel = Some(i);
                        }
                    });
                }
            });
        // "Line 3: trace("big");".
        let status = match self.assist_sel {
            Some(i) => format!("Line {}: {}", i + 1, list[i]),
            None => "No action selected.".into(),
        };
        ui.label(egui::RichText::new(status).small());
    }

    /// The panel's contents.
    pub fn body(&mut self, ui: &mut egui::Ui, s: &mut Session) -> Option<ActionsAct> {
        self.seen = true;
        let as3 = ide_publish::Settings::of(&s.doc).as_version >= 3;
        self.take_pins(s.id);
        // A pinned script whose keyframe or instance is gone goes too.
        while let Some(i) = self.pins.iter().position(|p| !still_there(s, p)) {
            self.pins.remove(i);
            self.pin = match self.pin {
                Some(k) if k == i => None,
                Some(k) if k > i => Some(k - 1),
                k => k,
            };
        }
        let chosen = current(s, as3);
        let now = match self.pin.and_then(|i| self.pins.get(i)) {
            Some(p) => refresh(s, p),
            None => chosen.clone(),
        };
        let platform_ending = if s.doc.dom.platform.as_deref() == Some("Macintosh") {
            "\r"
        } else {
            "\r\n"
        };
        if now.target != self.target {
            self.commit(s);
            self.target = now.target.clone();
            self.ending = st::line_ending(&now.text, platform_ending);
            self.text = st::to_lf(&now.text);
            self.sel = (0, 0);
            crate::kept::forget_undo(ui.ctx(), editor_id());
        } else if !self.dirty {
            // Undo, or another change: show what the document holds now.
            self.ending = st::line_ending(&now.text, platform_ending);
            self.text = st::to_lf(&now.text);
        }
        if let Some(n) = self.want_line.take() {
            let at = line_start(&self.text, n);
            self.set_sel = Some((at, at));
        }
        let mut act = None;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(now.title).small().strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(a) = self.panel_menu(ui, &now, as3) {
                    act = Some(a);
                }
            });
        });
        // A panel menu command's key pressed in the editor last frame.
        if let Some(c) = self.key_cmd.take()
            && let Some(a) = self.panel_cmd(c, &now, as3)
        {
            act = Some(a);
        }
        if let Some(t) = self.toolbar(ui, now.target.is_some(), as3) {
            act = self.run(t, as3, &now);
        }
        let mut go_to = None;
        let mut lost = false;
        let mut added: Option<&'static Node> = None;
        let avail = ui.available_height();
        ui.horizontal_top(|ui| {
            if !self.toolbox_hidden {
                ui.vertical(|ui| {
                    ui.set_width(190.0);
                    let half = ((avail - 30.0) * 0.5).max(60.0);
                    egui::ScrollArea::vertical()
                        .id_salt("actions toolbox")
                        .max_height(half)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(if as3 {
                                    "ActionScript 3.0"
                                } else {
                                    "ActionScript 1.0 & 2.0"
                                })
                                .small(),
                            );
                            for n in tb::toolbox_for(as3, self.assist) {
                                if let Some(n) = toolbox_tree(ui, n, self.esc_keys)
                                    && now.target.is_some()
                                {
                                    if self.assist {
                                        added = Some(n);
                                    } else {
                                        let (text, c) =
                                            tb::insertion(n.text.as_deref().unwrap_or(""));
                                        self.insert(&text, c);
                                    }
                                }
                            }
                        });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("actions navigator")
                        .max_height(half)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            go_to = navigator(ui, s, &now);
                        });
                });
                ui.separator();
            }
            ui.vertical(|ui| {
                let room = (ui.available_height() - 46.0).max(40.0);
                if now.refused {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            "In ActionScript 3.0, code cannot be placed directly on objects. \
                             Please select a frame or use the Code Snippets panel to apply \
                             code to the current selection on stage.",
                        );
                    });
                    ui.add_space((room - 80.0).max(0.0));
                } else if now.target.is_none() {
                    ui.weak("No keyframe here: select a frame in the Timeline.");
                    ui.add_space((room - 24.0).max(0.0));
                } else if self.assist {
                    self.assist_view(ui, s, as3, avail - 64.0);
                } else {
                    lost = self.editor(ui, as3, avail - 64.0);
                }
                // The selection's script's tab, the pin (in while the script showing is pinned),
                // then the pinned ones' tabs; below, where the cursor is (legacy 5.5).
                egui::ScrollArea::horizontal()
                    .id_salt("actions tabs")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let small = |t: &str| egui::RichText::new(t).small();
                            if ui
                                .selectable_label(self.pin.is_none(), small(&chosen.tab).strong())
                                .clicked()
                            {
                                self.pin = None;
                            }
                            let pinned = self.pins.iter().any(|p| p.target == now.target);
                            let r = ui.add_enabled(
                                now.target.is_some(),
                                egui::Button::selectable(pinned, small("Pin")),
                            );
                            let r = r.on_hover_text(if pinned {
                                "Close pinned script"
                            } else {
                                "Pin active script"
                            });
                            let mut show = None;
                            for (i, p) in self.pins.iter().enumerate() {
                                let on = self.pin == Some(i);
                                if ui.selectable_label(on, small(&p.tab)).clicked() {
                                    show = Some(i);
                                }
                            }
                            if show.is_some() {
                                self.pin = show;
                            }
                            if r.clicked() {
                                self.toggle_pin(&now);
                            }
                        });
                    });
                // Script Assist shows the selected statement's line instead.
                if !self.assist && now.target.is_some() {
                    // Counted in the lines shown (collapsed ones left out, as legacy 5.5 counts
                    // them: "Line 2 of 5").
                    let v = FoldView::new(&self.text, &self.folds);
                    let (l, c, n) = line_col(&v.text, v.to_view(self.sel.0.max(self.sel.1)));
                    ui.label(egui::RichText::new(format!("Line {l} of {n}, Col {c}")).small());
                }
            });
        });
        if let Some(n) = added {
            self.run(Tool::AssistAdd(n), as3, &now);
        }
        self.find_window(ui);
        self.go_line_window(ui);
        self.target_path_window(ui, s, as3);
        if lost {
            self.commit(s);
        }
        if let Some(n) = go_to {
            self.commit(s);
            self.pin = None;
            go(s, &n);
        }
        if std::mem::take(&mut self.want_help) {
            act = Some(ActionsAct::Help);
        }
        act
    }

    /// Legacy 5.5's panel menu (MENU 48); what SplashCraft lacks is greyed out. Each item shows its
    /// key in the shortcut set in use.
    fn panel_menu(&mut self, ui: &mut egui::Ui, now: &Current, as3: bool) -> Option<ActionsAct> {
        let mut act = None;
        let on = now.target.is_some();
        let pinned = self.pins.iter().any(|p| p.target == now.target);
        let any = !self.pins.is_empty();
        let again = self.last_find.as_ref().is_some_and(|f| !f.what.is_empty());
        let mut picked = None;
        crate::icons::menu_button(ui, Icon::PanelMenu, "Panel menu", |ui| {
            let mut item = |ui: &mut egui::Ui, label: &str, cmd: PanelCmd, on: bool, ticked| {
                let id = format!("Actions Panel ▸ {label}");
                let mut b = egui::Button::new(label).selected(ticked);
                if let Some(k) = crate::shortcuts::keys(&id).first() {
                    b = b.shortcut_text(ui.ctx().format_shortcut(k));
                }
                if ui.add_enabled(on, b).clicked() {
                    picked = Some(cmd);
                    ui.close();
                }
            };
            item(ui, "Reload Code Hints", PanelCmd::ReloadHints, true, false);
            ui.separator();
            item(ui, "Pin Script", PanelCmd::Pin, on && !pinned, false);
            item(ui, "Close Script", PanelCmd::CloseScript, pinned, false);
            item(ui, "Close All Scripts", PanelCmd::CloseAll, any, false);
            ui.separator();
            item(ui, "Go to Line…", PanelCmd::GoToLine, on, false);
            item(ui, "Find and Replace…", PanelCmd::Find, on, false);
            item(ui, "Find Again", PanelCmd::FindAgain, on && again, false);
            ui.separator();
            item(ui, "Auto Format", PanelCmd::Format, on, false);
            item(ui, "Check Syntax", PanelCmd::Check, on, false);
            item(ui, "Compile to Assembly", PanelCmd::Assembly, on, false);
            item(ui, "Show Code Hint", PanelCmd::Hint, on, false);
            ui.separator();
            item(ui, "Import Script…", PanelCmd::Import, on, false);
            item(ui, "Export Script…", PanelCmd::Export, on, false);
            ui.add_enabled(false, egui::Button::new("Print…"));
            ui.separator();
            item(ui, "Script Assist", PanelCmd::Assist, true, self.assist);
            item(
                ui,
                "Esc Shortcut Keys",
                PanelCmd::EscKeys,
                true,
                self.esc_keys,
            );
            item(
                ui,
                "Hidden Characters",
                PanelCmd::HiddenChars,
                true,
                self.hidden_chars,
            );
            item(
                ui,
                "Line Numbers",
                PanelCmd::LineNumbers,
                true,
                !self.no_numbers,
            );
            item(ui, "Word Wrap", PanelCmd::WordWrap, true, self.wrap);
            ui.separator();
            item(ui, "Preferences…", PanelCmd::Preferences, true, false);
        });
        if let Some(c) = picked {
            act = self.panel_cmd(c, now, as3);
        }
        act
    }

    /// A panel menu command, from the menu or its key (what the menu greys does nothing).
    fn panel_cmd(&mut self, cmd: PanelCmd, now: &Current, as3: bool) -> Option<ActionsAct> {
        let on = now.target.is_some();
        match cmd {
            // The ActionsPanel files read again: code hints, the toolbox, the colour lists.
            PanelCmd::ReloadHints => {
                crate::code_hints::reload();
                crate::actions_toolbox::reload();
                crate::code_color::reload();
            }
            PanelCmd::Pin | PanelCmd::CloseScript
                if on
                    && (cmd == PanelCmd::Pin)
                        != self.pins.iter().any(|p| p.target == now.target) =>
            {
                self.toggle_pin(now);
            }
            PanelCmd::CloseAll => {
                self.pins.clear();
                self.pin = None;
            }
            PanelCmd::GoToLine if on => self.go_line = Some(String::new()),
            PanelCmd::Find if on => return self.run(Tool::Find, as3, now),
            PanelCmd::FindAgain if on => {
                if let Some(f) = self.last_find.clone().filter(|f| !f.what.is_empty())
                    && let (_, Some(sel), _) = find_next(&self.text, self.sel, &f, false)
                {
                    self.set_sel = Some(sel);
                }
            }
            PanelCmd::Format if on => return self.run(Tool::Format, as3, now),
            PanelCmd::Check if on => return self.run(Tool::Check, as3, now),
            PanelCmd::Assembly if on => return self.run(Tool::Assembly, as3, now),
            PanelCmd::Hint if on => return self.run(Tool::Hint, as3, now),
            PanelCmd::Import if on => return Some(ActionsAct::Import),
            PanelCmd::Export if on => {
                return Some(ActionsAct::Export(self.text.replace('\n', self.ending)));
            }
            PanelCmd::Assist => {
                self.assist = !self.assist;
                self.assist_sel = None;
                self.assist_form = None;
            }
            PanelCmd::EscKeys => self.esc_keys = !self.esc_keys,
            PanelCmd::HiddenChars => self.hidden_chars = !self.hidden_chars,
            PanelCmd::LineNumbers => self.no_numbers = !self.no_numbers,
            PanelCmd::WordWrap => self.wrap = !self.wrap,
            PanelCmd::Preferences => return Some(ActionsAct::Preferences),
            _ => {}
        }
        None
    }

    /// The editor's selected text (Code Snippets ▸ Create New Code Snippet's Auto-fill).
    pub fn selected_text(&self) -> String {
        let (a, b) = (self.sel.0.min(self.sel.1), self.sel.0.max(self.sel.1));
        self.text.chars().skip(a).take(b - a).collect()
    }

    /// Import Script: a file's text at the cursor.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn import_text(&mut self, text: &str) {
        let t = st::to_lf(text);
        self.insert(&t, t.chars().count());
    }

    /// The cursor to line `n` (1-based) of the script shown next (Compiler Errors' Go to Source:
    /// the Actions panel opens at the error's line).
    pub fn go_to_line(&mut self, n: usize) {
        self.want_line = Some(n);
        // In the script of the frame gone to, not a pinned one.
        self.pin = None;
    }

    /// Go to Line: the cursor at a line's start.
    fn go_line_window(&mut self, ui: &egui::Ui) {
        let Some(mut line) = self.go_line.take() else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Go to Line")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Line number:");
                    let r = ui.text_edit_singleline(&mut line);
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                });
                ui.horizontal(|ui| {
                    ok = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        if ok {
            if let Ok(n) = line.trim().parse::<usize>() {
                let at = line_start(&self.text, n);
                self.set_sel = Some((at, at));
            }
        } else if open && !cancel {
            self.go_line = Some(line);
        }
    }

    /// The code editor: line numbers beside coloured, unwrapped code. Returns whether it
    /// lost the keyboard focus.
    fn editor(&mut self, ui: &mut egui::Ui, as3: bool, height: f32) -> bool {
        let words = crate::code_color::words(as3);
        let prefs = crate::prefs::behavior().script;
        let font = prefs.font();
        let wrap = self.wrap;
        // Collapsed regions made on other text (the script changed under them) are gone.
        if !self.folds.is_empty() && self.fold_text != self.text {
            self.folds.clear();
        }
        let view = FoldView::new(&self.text, &self.folds);
        let mut shown = view.text.clone();
        let labels = view.labels.clone();
        let shown_len = view.text.len();
        let label_bg = crate::theme::gray(0xb4);
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
            let mut job = crate::code_color::job(text.as_str(), words, font.clone());
            // The labels where they are (not while a key changes the text this frame).
            if text.as_str().len() == shown_len {
                mark_labels(&mut job, &labels, label_bg);
            }
            job.wrap.max_width = if wrap { width } else { f32::INFINITY };
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let lines = self.text.matches('\n').count() + 1;
        let folds_w = if self.folds.is_empty() { 0.0 } else { 12.0 };
        let numbers_w = if self.no_numbers {
            folds_w
        } else {
            lines.to_string().len() as f32 * font.size * 0.61 + 6.0 + folds_w
        };
        let id = editor_id();
        // A typed hint whose delay has run out.
        let now = ui.input(|i| i.time);
        if let Some(t) = self.hint_at {
            if now >= t {
                self.hint_at = None;
                self.want_hint = true;
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(t - now));
            }
        }
        if let Some((a, b)) = self.set_sel.take() {
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(view.to_view(a)),
                    egui::text::CCursor::new(view.to_view(b)),
                )));
            state.store(ui.ctx(), id);
            ui.ctx().memory_mut(|m| m.request_focus(id));
            self.sel = (a, b);
        }
        let hints = crate::code_hints::hints(as3);
        let mut cmd = None;
        let mut accept = false;
        let mut esc_insert = None;
        if ui.memory(|m| m.has_focus(id)) {
            use egui::{Key, Modifiers};
            let key = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
            // The Control key itself (the call's signatures, below).
            let ctrl = |k: Key| {
                ui.input_mut(|i| {
                    let m = i.modifiers;
                    let hit = m.ctrl && !m.shift && !m.alt && i.key_pressed(k);
                    if hit {
                        i.consume_key(m, k);
                    }
                    hit
                })
            };
            // Keyboard Shortcuts' Actions Panel Commands, in the set in use (legacy 5.5's keys).
            let take = |id: &str| ui.input_mut(|i| crate::shortcuts::take(i, id));
            if take("Actions Panel ▸ Show Code Hint") {
                self.want_hint = true;
            }
            for (id, c) in PANEL_KEYS {
                if take(id) {
                    self.key_cmd = Some(c);
                }
            }
            for (id, t) in EDIT_KEYS {
                if take(id) {
                    cmd = Some(t);
                }
            }
            let typed = self.typed_part();
            match &mut self.hint {
                Some(Shown::Members { list, sel, .. }) => {
                    let n = narrowed(list, &typed).len();
                    if key(Modifiers::NONE, Key::ArrowDown) {
                        *sel = (*sel + 1).min(n.saturating_sub(1));
                    }
                    if key(Modifiers::NONE, Key::ArrowUp) {
                        *sel = sel.saturating_sub(1);
                    }
                    if key(Modifiers::NONE, Key::Enter) || key(Modifiers::NONE, Key::Tab) {
                        accept = true;
                    }
                }
                Some(Shown::Call { sigs, which, .. }) => {
                    if ctrl(Key::ArrowRight) {
                        *which = (*which + 1) % sigs.len().max(1);
                    }
                    if ctrl(Key::ArrowLeft) {
                        *which = (*which + sigs.len().max(1) - 1) % sigs.len().max(1);
                    }
                }
                None => {}
            }
            if self.hint.is_some() && key(Modifiers::NONE, Key::Escape) {
                self.hint = None;
            } else if key(Modifiers::NONE, Key::Escape) {
                // Esc, then an entry's two letters, inserts it (Esc G P: gotoAndPlay();).
                self.esc_typed = Some(String::new());
            } else if let Some(typed) = &mut self.esc_typed {
                let mut other = false;
                ui.input_mut(|i| {
                    i.events.retain(|e| match e {
                        egui::Event::Text(t) => {
                            typed.push_str(t);
                            false
                        }
                        egui::Event::Key {
                            key:
                                Key::ArrowUp
                                | Key::ArrowDown
                                | Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::Enter
                                | Key::Tab
                                | Key::Backspace
                                | Key::Delete
                                | Key::Home
                                | Key::End
                                | Key::PageUp
                                | Key::PageDown,
                            pressed: true,
                            ..
                        } => {
                            other = true;
                            true
                        }
                        _ => true,
                    })
                });
                if typed.chars().count() >= 2 {
                    let code: String = typed.chars().take(2).collect();
                    self.esc_typed = None;
                    if let Some(n) = tb::by_quickey(as3, &code) {
                        let (text, c) = tb::insertion(n.text.as_deref().unwrap_or(""));
                        esc_insert = Some((text, c));
                    }
                } else if other {
                    self.esc_typed = None;
                }
            }
        }
        if let Some((text, c)) = esc_insert {
            self.insert(&text, c);
        }
        if accept {
            self.accept_member();
        }
        let mut lost = false;
        let height = height.max(60.0);
        // The text before a key, for Automatic indentation and close brace.
        let before = (prefs.auto_indent && ui.memory(|m| m.has_focus(id)) && typing(ui))
            .then(|| self.text.clone());
        egui::Frame::new()
            .fill(prefs.color(1, crate::theme::Palette::current().field))
            .show(ui, |ui| {
                let scroll = if self.wrap {
                    egui::ScrollArea::vertical()
                } else {
                    egui::ScrollArea::both()
                };
                scroll
                    .id_salt("actions code")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            // The line numbers, painted beside each line's first row.
                            let (gutter, _) = ui.allocate_exact_size(
                                egui::vec2(numbers_w, 1.0),
                                egui::Sense::hover(),
                            );
                            // The right-click menu's commands, as the keys they are.
                            if !self.pending.is_empty() || self.paste {
                                ui.ctx().memory_mut(|m| m.request_focus(id));
                                if std::mem::take(&mut self.paste) {
                                    ui.ctx()
                                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                                }
                                let ev = std::mem::take(&mut self.pending);
                                ui.input_mut(|i| i.events.extend(ev));
                            }
                            crate::prefs::yen_to_backslash(ui, id, prefs.yen_backslash);
                            let was = kept_selection(ui, id);
                            let mut out = egui::TextEdit::multiline(&mut shown)
                                .id(id)
                                .code_editor()
                                .layouter(&mut layouter)
                                .frame(egui::Frame::NONE)
                                .desired_rows(((height - 8.0) / 14.0).max(4.0) as usize)
                                .desired_width(f32::INFINITY)
                                .show(ui);
                            keep_selection(ui, &mut out, was);
                            keep_escape(ui, id);
                            if shown != view.text {
                                self.view_edit(&view, &shown);
                            }
                            // The view as it is now, for the cursor and the gutter.
                            let vmap = FoldView::new(&self.text, &self.folds);
                            if let Some(r) = out.cursor_range {
                                self.sel = (
                                    vmap.to_full(r.primary.index.0, true),
                                    vmap.to_full(r.secondary.index.0, true),
                                );
                            }
                            if out.response.changed()
                                && let Some(b) = &before
                                && let Some((t, at)) = st::after_typing(
                                    b,
                                    &self.text,
                                    self.sel.0,
                                    true,
                                    prefs.close_brace,
                                )
                            {
                                self.text = t;
                                self.set_sel = Some((at, at));
                            }
                            if out.response.changed() {
                                // Typing `.` or `(` brings a hint up (with Preferences ▸
                                // ActionScript's Code hints, after its delay), `)` closes a
                                // call's.
                                let at = self.sel.0;
                                match self.text.chars().nth(at.wrapping_sub(1)) {
                                    Some('.' | '(') if at > 0 && prefs.code_hints => {
                                        if prefs.hint_delay > 0.0 {
                                            self.hint_at = Some(now + f64::from(prefs.hint_delay));
                                        } else {
                                            self.want_hint = true;
                                        }
                                    }
                                    Some(')') if matches!(self.hint, Some(Shown::Call { .. })) => {
                                        self.hint = None
                                    }
                                    _ => {}
                                }
                            }
                            self.update_hint(&hints);
                            if out.response.lost_focus() {
                                self.hint = None;
                            }
                            if self.hidden_chars {
                                hidden_characters(ui, &out);
                            }
                            if let Some(h) = &self.hint {
                                let at = egui::text::CCursor::new(vmap.to_view(self.sel.0));
                                let r = out.galley.pos_from_cursor(at);
                                let pos = out.galley_pos + egui::vec2(r.min.x, r.max.y + 2.0);
                                if let Some(i) = hint_popup(ui, h, &self.typed_part(), pos) {
                                    if let Some(Shown::Members { sel, .. }) = &mut self.hint {
                                        *sel = i;
                                    }
                                    self.accept_member();
                                }
                            }
                            // An empty row has no height: centred on a line's.
                            let line_h = ui.fonts_mut(|f| f.row_height(&font));
                            if numbers_w > folds_w {
                                // Each shown line's number in the script (collapsed lines left out,
                                // as legacy 5.5 numbers them).
                                let starts: Vec<usize> = std::iter::once(0)
                                    .chain(
                                        self.text
                                            .chars()
                                            .enumerate()
                                            .filter(|(_, c)| *c == '\n')
                                            .map(|(i, _)| i + 1),
                                    )
                                    .collect();
                                let mut first = true;
                                let mut at = 0;
                                for r in &out.galley.rows {
                                    if first {
                                        let full = vmap.to_full(at, false);
                                        let n = starts.partition_point(|&s| s <= full);
                                        let y = out.galley_pos.y + r.pos.y + line_h / 2.0;
                                        ui.painter().text(
                                            egui::pos2(gutter.right() - 4.0 - folds_w, y),
                                            egui::Align2::RIGHT_CENTER,
                                            n.to_string(),
                                            font.clone(),
                                            crate::theme::gray(0x80),
                                        );
                                    }
                                    at += r.char_count_including_newline().0;
                                    first = r.ends_with_newline;
                                }
                            }
                            let place = (gutter.right() - folds_w / 2.0, out.galley_pos);
                            if let Some(k) =
                                fold_marks(ui, id, place, &out.galley, &vmap, (folds_w, line_h))
                            {
                                self.folds.remove(k);
                            }
                            // The right-click menu (legacy 5.5's menu 47).
                            let has_sel = self.sel.0 != self.sel.1;
                            out.response.context_menu(|ui| {
                                let undo = undo_state(&out.state, &shown);
                                if let Some(c) = code_menu(ui, has_sel, true, undo, false)
                                    .filter(|c| *c != CodeMenu::RunScript)
                                {
                                    cmd = Some(match c {
                                        CodeMenu::Edit(e) => Tool::Edit(e),
                                        CodeMenu::CollapseBraces => Tool::Collapse(Fold::Braces),
                                        CodeMenu::CollapseSel => Tool::Collapse(Fold::Selection),
                                        CodeMenu::CollapseOutside => Tool::Collapse(Fold::Outside),
                                        CodeMenu::ExpandSel => Tool::Expand(false),
                                        CodeMenu::ExpandAll => Tool::Expand(true),
                                        CodeMenu::BlockComment => Tool::BlockComment,
                                        CodeMenu::LineComment => Tool::LineComment,
                                        CodeMenu::RemoveComment => Tool::RemoveComment,
                                        CodeMenu::Help => Tool::Help,
                                        CodeMenu::RunScript => unreachable!(),
                                    });
                                }
                            });
                            lost = out.response.lost_focus();
                            if let Some(r) = out.cursor_range {
                                self.sel = (
                                    vmap.to_full(r.primary.index.0, true),
                                    vmap.to_full(r.secondary.index.0, true),
                                );
                            }
                        });
                    });
            });
        if let Some(t) = cmd {
            self.edit_cmd(t);
        }
        lost
    }

    /// An edit in the view (`was`, now `now`) made in the script: a change touching a
    /// collapsed region's label replaces the whole region; regions after it move.
    fn view_edit(&mut self, was: &FoldView, now: &str) {
        view_edit(&mut self.text, &mut self.folds, was, now);
        self.fold_text = self.text.clone();
        self.dirty = true;
    }

    /// Find and Replace: Find what, Replace with, Match Case; Find Next, Replace, Replace All,
    /// Close (as legacy 5.5's dialog has them).
    fn find_window(&mut self, ui: &egui::Ui) {
        let Some(mut f) = self.find.take() else {
            return;
        };
        let mut open = true;
        let mut action = None;
        egui::Window::new("Find and Replace")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("find grid").show(ui, |ui| {
                    ui.label("Find what:");
                    ui.text_edit_singleline(&mut f.what);
                    if ui.button("Find Next").clicked() {
                        action = Some(0);
                    }
                    ui.end_row();
                    ui.label("Replace with:");
                    ui.text_edit_singleline(&mut f.with);
                    if ui.button("Replace").clicked() {
                        action = Some(1);
                    }
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut f.match_case, "Match Case");
                    if ui.button("Replace All").clicked() {
                        action = Some(2);
                    }
                    ui.end_row();
                    ui.label("");
                    ui.weak(&f.note);
                    if ui.button("Close").clicked() {
                        action = Some(3);
                    }
                    ui.end_row();
                });
            });
        if f.what.is_empty() && matches!(action, Some(0..=2)) {
            action = None;
        }
        match action {
            Some(n @ (0 | 1)) => {
                let (text, sel, note) = find_next(&self.text, self.sel, &f, n == 1);
                if text != self.text {
                    self.text = text;
                    self.dirty = true;
                }
                if let Some(sel) = sel {
                    self.set_sel = Some(sel);
                }
                f.note = note;
            }
            Some(2) => {
                let (text, n) = replace_all(&self.text, &f.what, &f.with, f.match_case);
                if n > 0 {
                    self.text = text;
                    self.dirty = true;
                }
                f.note = format!("{n} replaced.");
            }
            _ => {}
        }
        if !f.what.is_empty() {
            self.last_find = Some(f.clone());
        }
        if open && action != Some(3) {
            self.find = Some(f);
        }
    }

    /// Insert Target Path: the named instances as a tree from `this` (Relative) or `_root`
    /// (Absolute; `this.root` in ActionScript 3.0); OK inserts the path.
    fn target_path_window(&mut self, ui: &egui::Ui, s: &Session, as3: bool) {
        let Some(mut t) = self.target_path.take() else {
            return;
        };
        let base = match (t.relative, as3) {
            (true, _) => "this",
            (false, false) => "_root",
            (false, true) => "root",
        };
        let path = std::iter::once(base.to_owned())
            .chain(t.chosen.iter().cloned())
            .collect::<Vec<_>>()
            .join(".");
        let mut open = true;
        let mut done = None;
        egui::Window::new("Insert Target Path")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show_modal(ui.ctx(), |ui| {
                let mut shown = path.clone();
                ui.add_enabled(
                    false,
                    egui::TextEdit::singleline(&mut shown).desired_width(260.0),
                );
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .show(ui, |ui| {
                        let root = if t.relative {
                            s.timeline()
                        } else {
                            s.doc.timeline(&TimelineRef::Scene(0))
                        };
                        if ui.selectable_label(t.chosen.is_empty(), base).clicked() {
                            t.chosen.clear();
                        }
                        if let Some(root) = root {
                            target_tree(ui, s, root, &mut Vec::new(), &mut t.chosen, 0);
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.radio_value(&mut t.relative, true, "Relative").changed()
                        || ui.radio_value(&mut t.relative, false, "Absolute").changed()
                    {
                        t.chosen.clear();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("OK").ok_clicked() {
                        done = Some(true);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        done = Some(false);
                    }
                });
            });
        match done {
            Some(true) => {
                let n = path.chars().count();
                self.insert(&path, n);
            }
            Some(false) => {}
            None if open => self.target_path = Some(t),
            None => {}
        }
    }
}

/// Find Next (and Replace first, when `replace` and the selection is what is looked for):
/// the text, the found selection (char indices, wrapping round to the start), a note.
/// Where line `n` (1-based) of `text` starts, as a char index (its end past the last line).
pub(crate) fn line_start(text: &str, n: usize) -> usize {
    let at: usize = text
        .split('\n')
        .take(n.max(1) - 1)
        .map(|l| l.chars().count() + 1)
        .sum();
    at.min(text.chars().count())
}

pub(crate) fn find_next(
    text: &str,
    sel: (usize, usize),
    f: &Find,
    replace: bool,
) -> (String, Option<(usize, usize)>, String) {
    let fold = |s: &str| {
        if f.match_case {
            s.to_owned()
        } else {
            s.to_lowercase()
        }
    };
    let mut text = text.to_owned();
    let (a, b) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let mut from = b;
    let (ba, bb) = (byte_of(&text, a), byte_of(&text, b));
    if replace && b > a && fold(&text[ba..bb]) == fold(&f.what) {
        text.replace_range(ba..bb, &f.with);
        from = a + f.with.chars().count();
    }
    // Search char by char, so case folding can't shift byte offsets.
    let chars: Vec<char> = text.chars().collect();
    let needle: Vec<char> = f.what.chars().collect();
    let eq = |x: char, y: char| {
        if f.match_case {
            x == y
        } else {
            x.to_lowercase().eq(y.to_lowercase())
        }
    };
    let at = |i: usize| {
        i + needle.len() <= chars.len()
            && needle.iter().enumerate().all(|(k, c)| eq(chars[i + k], *c))
    };
    let hit = (from..chars.len())
        .find(|&i| at(i))
        .or_else(|| (0..from.min(chars.len())).find(|&i| at(i)));
    match hit {
        Some(i) => (text, Some((i, i + needle.len())), String::new()),
        None => (text, None, "Cannot find the string.".into()),
    }
}

/// Replace All: the text and how many were replaced.
pub(crate) fn replace_all(text: &str, what: &str, with: &str, match_case: bool) -> (String, usize) {
    if what.is_empty() {
        return (text.to_owned(), 0);
    }
    let chars: Vec<char> = text.chars().collect();
    let needle: Vec<char> = what.chars().collect();
    let eq = |x: char, y: char| {
        if match_case {
            x == y
        } else {
            x.to_lowercase().eq(y.to_lowercase())
        }
    };
    let (mut out, mut i, mut n) = (String::new(), 0, 0);
    while i < chars.len() {
        if i + needle.len() <= chars.len()
            && needle.iter().enumerate().all(|(k, c)| eq(chars[i + k], *c))
        {
            out.push_str(with);
            i += needle.len();
            n += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    (out, n)
}

/// The Add menu: a folder as a submenu, an entry as an item. Returns the chosen entry's text.
fn add_menu<'a>(ui: &mut egui::Ui, n: &'a Node) -> Option<&'a Node> {
    let mut out = None;
    match &n.text {
        Some(_) => {
            if ui.button(&n.name).on_hover_text(&n.tip).clicked() {
                out = Some(n);
                ui.close();
            }
        }
        None => {
            ui.menu_button(&n.name, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(480.0)
                    .show(ui, |ui| {
                        for c in &n.children {
                            if let Some(t) = add_menu(ui, c) {
                                out = Some(t);
                            }
                        }
                    });
            });
        }
    }
    out
}

/// The toolbox: folders open and close; double-clicking an entry inserts it.
fn toolbox_tree<'a>(ui: &mut egui::Ui, n: &'a Node, esc_keys: bool) -> Option<&'a Node> {
    let mut out = None;
    match &n.text {
        Some(_) => {
            let name = match &n.quickey {
                Some(q) if esc_keys => format!("{} [Esc-{q}]", n.name),
                _ => n.name.clone(),
            };
            let r = ui
                .add(
                    egui::Label::new(egui::RichText::new(name).small()).sense(egui::Sense::click()),
                )
                .on_hover_text(&n.tip);
            if r.double_clicked() {
                out = Some(n);
            }
        }
        None => {
            egui::CollapsingHeader::new(egui::RichText::new(&n.name).small())
                .id_salt(("toolbox", n as *const Node as usize))
                .default_open(false)
                .show(ui, |ui| {
                    for c in &n.children {
                        if let Some(t) = toolbox_tree(ui, c, esc_keys) {
                            out = Some(t);
                        }
                    }
                });
        }
    }
    out
}

/// The Script Navigator: Current Selection, each scene's scripts, Symbol Definition(s).
fn navigator(ui: &mut egui::Ui, s: &Session, now: &Current) -> Option<Nav> {
    let mut go_to = None;
    let item = |ui: &mut egui::Ui, it: &NavItem, go_to: &mut Option<Nav>| {
        let icon = match it.nav {
            Nav::Frame(..) => Icon::PanelActions,
            Nav::Instance(..) if it.button => Icon::LibButton,
            Nav::Instance(..) => Icon::LibMovieClip,
        };
        ui.horizontal(|ui| {
            icons::glyph(ui, icon, "");
            if ui
                .add(
                    egui::Label::new(egui::RichText::new(&it.label).small())
                        .sense(egui::Sense::click()),
                )
                .clicked()
            {
                *go_to = Some(it.nav.clone());
            }
        });
    };
    egui::CollapsingHeader::new(egui::RichText::new("Current Selection").small())
        .default_open(true)
        .show(ui, |ui| {
            let label = if now.refused {
                "Current selection cannot have actions applied to it".to_owned()
            } else if now.target.is_some() {
                now.tab.replace(" : ", " : Frame ")
            } else {
                String::new()
            };
            ui.label(egui::RichText::new(label).small());
        });
    for (i, t) in s.doc.scenes().enumerate() {
        let tl = TimelineRef::Scene(i);
        egui::CollapsingHeader::new(egui::RichText::new(timeline_label(s, &tl)).small())
            .id_salt(("nav scene", i))
            .default_open(true)
            .show(ui, |ui| {
                for it in scripts_of(t, &tl) {
                    item(ui, &it, &mut go_to);
                }
            });
    }
    egui::CollapsingHeader::new(egui::RichText::new("Symbol Definition(s)").small())
        .default_open(true)
        .show(ui, |ui| {
            for sym in s.doc.symbols.values() {
                let (Some(n), Some(t)) = (sym.item.name.clone(), sym.item.timeline()) else {
                    continue;
                };
                let tl = TimelineRef::Symbol(n.clone());
                let items = scripts_of(t, &tl);
                if items.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(egui::RichText::new(&n).small())
                    .id_salt(("nav symbol", &n))
                    .default_open(false)
                    .show(ui, |ui| {
                        for it in items {
                            item(ui, &it, &mut go_to);
                        }
                    });
            }
        });
    go_to
}

/// Whether a key that types (Return, `}`) comes this frame: the editors then keep the text
/// as it was for [`st::after_typing`].
pub(crate) fn typing(ui: &egui::Ui) -> bool {
    ui.input(|i| {
        i.events.iter().any(|e| match e {
            egui::Event::Text(t) => t.contains('}'),
            egui::Event::Key {
                key: egui::Key::Enter,
                pressed: true,
                ..
            } => true,
            _ => false,
        })
    })
}

/// Hidden Characters: `·` on each space, `»` at each tab, `¶` at each line's end (legacy 5.5's
/// marks).
pub(crate) fn hidden_characters(ui: &egui::Ui, out: &egui::text_edit::TextEditOutput) {
    let font = crate::prefs::behavior().script.font();
    let color = crate::theme::gray(0x50);
    let p = ui.painter();
    let n = out.galley.rows.len();
    for (k, row) in out.galley.rows.iter().enumerate() {
        let base = out.galley_pos + row.pos.to_vec2();
        let mid = base.y + row.height() / 2.0;
        for g in &row.glyphs {
            let (mark, x, align) = match g.chr {
                ' ' => (
                    '·',
                    g.pos.x + g.advance_width / 2.0,
                    egui::Align2::CENTER_CENTER,
                ),
                '\t' => ('»', g.pos.x, egui::Align2::LEFT_CENTER),
                _ => continue,
            };
            p.text(
                egui::pos2(base.x + x, mid),
                align,
                mark,
                font.clone(),
                color,
            );
        }
        if row.ends_with_newline || k + 1 == n {
            let x = base.x + row.glyphs.last().map_or(0.0, |g| g.pos.x + g.advance_width);
            p.text(
                egui::pos2(x + 1.0, mid),
                egui::Align2::LEFT_CENTER,
                '¶',
                font.clone(),
                color,
            );
        }
    }
}

/// Draws a code hint below the cursor at `pos`: the member menu (returns a double-clicked
/// item's place in the narrowed list) or a call's syntax.
pub(crate) fn hint_popup(ui: &egui::Ui, h: &Shown, typed: &str, pos: egui::Pos2) -> Option<usize> {
    let mut picked = None;
    egui::Area::new(egui::Id::new("actions code hint"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| match h {
                Shown::Members { list, sel, .. } => {
                    let items = narrowed(list, typed);
                    egui::ScrollArea::vertical()
                        .max_height(150.0)
                        .show(ui, |ui| {
                            ui.set_min_width(180.0);
                            for (i, m) in items.iter().enumerate() {
                                let r = ui
                                    .selectable_label(i == *sel, &m.name)
                                    .on_hover_text(&m.tip);
                                if i == *sel {
                                    r.scroll_to_me(None);
                                }
                                if r.double_clicked() {
                                    picked = Some(i);
                                }
                            }
                        });
                }
                Shown::Call { sigs, which, .. } => {
                    let sig = sigs.get(*which).map_or("", String::as_str);
                    if sigs.len() > 1 {
                        ui.label(format!("{} of {}  {sig}", which + 1, sigs.len()));
                    } else {
                        ui.label(sig);
                    }
                }
            });
        });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the right-click menu's Undo and Redo go by: neither on an untouched script, Undo after
    /// typing, Redo after undoing it.
    #[test]
    fn undo_state_as_legacy() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("undo state test");
        let mut text = "var a = 1;\n".to_owned();
        let mut time = 0.0;
        let mut state = (true, true);
        let mut frame = |events: Vec<egui::Event>, text: &mut String| {
            time += 2.0;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let out = egui::TextEdit::multiline(text).id(id).show(ui);
                out.response.request_focus();
                state = super::undo_state(&out.state, text);
            });
            out.textures_delta.clear();
            state
        };
        frame(vec![], &mut text);
        assert_eq!(frame(vec![], &mut text), (false, false));
        // Moving the cursor isn't a change.
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let left = key(egui::Key::ArrowLeft, egui::Modifiers::NONE);
        frame(vec![left], &mut text);
        frame(vec![], &mut text);
        assert_eq!(frame(vec![], &mut text), (false, false));
        frame(vec![egui::Event::Text("x".into())], &mut text);
        assert_eq!(frame(vec![], &mut text), (true, false));
        frame(vec![key(egui::Key::Z, egui::Modifiers::COMMAND)], &mut text);
        assert_eq!(text, "var a = 1;\n");
        assert_eq!(frame(vec![], &mut text), (false, true));
    }

    /// Script Assist through the panel's tools: an action added after the selection, moved
    /// up, deleted; the script written again each time and marked for its History step.
    #[test]
    fn script_assist_tools() {
        let mut p = ActionsPanel {
            text: "if (a) {\n}\nstop();\n".into(),
            ..ActionsPanel::default()
        };
        let now = Current {
            target: None,
            text: String::new(),
            title: "",
            tab: String::new(),
            refused: false,
        };
        p.run(Tool::Assist, false, &now);
        assert!(p.assist);
        // trace with the if selected: inside it.
        static TRACE: std::sync::LazyLock<Node> = std::sync::LazyLock::new(|| Node {
            name: "trace".into(),
            id: Some("trace".into()),
            text: Some("trace(% message %);\n".into()),
            ..Node::default()
        });
        p.assist_sel = Some(0);
        p.run(Tool::AssistAdd(&TRACE), false, &now);
        assert_eq!(p.text, "if (a) {\n\ttrace(\"\");\n}\nstop();\n");
        assert!(p.dirty);
        assert_eq!(p.assist_sel, Some(1));
        // stop() up: into the block, last.
        p.assist_sel = Some(3);
        p.run(Tool::AssistMove(true), false, &now);
        assert_eq!(p.text, "if (a) {\n\ttrace(\"\");\n\tstop();\n}\n");
        assert_eq!(p.assist_sel, Some(2));
        // Delete it: trace selected.
        p.run(Tool::AssistDelete, false, &now);
        assert_eq!(p.text, "if (a) {\n\ttrace(\"\");\n}\n");
        assert_eq!(p.assist_sel, Some(1));
        p.run(Tool::Assist, false, &now);
        assert!(!p.assist && p.assist_sel.is_none());
    }

    /// Pinned scripts as legacy 5.5's tabs: the pin closes the script showing when it is pinned,
    /// whichever tab shows it; the next tab shows then, else the selection's; each document keeps
    /// its own.
    #[test]
    fn pinned_scripts() {
        let at = |f: u32| Current {
            target: Some(Target::Frame(ide_model::TimelineRef::Scene(0), 0, f)),
            text: String::new(),
            title: "ACTIONS - FRAME",
            tab: format!("Layer 1 : {}", f + 1),
            refused: false,
        };
        let tabs = |p: &ActionsPanel| {
            let v: Vec<&str> = p.pins.iter().map(|c| c.tab.as_str()).collect();
            (v.join(", "), p.pin)
        };
        let mut p = ActionsPanel::default();
        p.take_pins(7);
        p.toggle_pin(&at(9));
        p.toggle_pin(&at(19));
        assert_eq!(tabs(&p), ("Layer 1 : 10, Layer 1 : 20".into(), Some(1)));
        // Frame 10 from the selection's tab: its pin goes, frame 20's tab shows.
        p.pin = None;
        p.toggle_pin(&at(9));
        assert_eq!(tabs(&p), ("Layer 1 : 20".into(), Some(0)));
        p.toggle_pin(&at(9));
        // Another document and back.
        p.take_pins(8);
        assert_eq!(tabs(&p), (String::new(), None));
        p.take_pins(7);
        assert_eq!(tabs(&p), ("Layer 1 : 20, Layer 1 : 10".into(), Some(1)));
        // The last one closed: the selection's tab.
        p.panel_cmd(PanelCmd::CloseScript, &at(9), true);
        assert_eq!(tabs(&p), ("Layer 1 : 20".into(), None));
        p.panel_cmd(PanelCmd::CloseScript, &at(9), true);
        assert_eq!(tabs(&p).0, "Layer 1 : 20", "not pinned: nothing to close");
        p.panel_cmd(PanelCmd::CloseAll, &at(9), true);
        assert!(p.pins.is_empty());
    }

    fn panel(text: &str) -> ActionsPanel {
        ActionsPanel {
            text: text.into(),
            ..ActionsPanel::default()
        }
    }

    const T: &str =
        "function f(a) {\n\tif (a) {\n\t\ttrace(\"x[1]\");\n\t}\n}\nvar b = [1, (2 + 3)];\n";

    /// The editing commands on the panel's selection: Balance Braces twice, Indent Code, the
    /// comments; each leaves what legacy 5.5 selects.
    #[test]
    fn editing_commands() {
        let mut p = panel(T);
        let at = T.find("x[1]").unwrap() - 1;
        p.sel = (at, at);
        p.edit_cmd(Tool::Balance);
        let s = p.set_sel.take().unwrap();
        assert_eq!(
            T.chars().skip(s.0).take(s.1 - s.0).collect::<String>(),
            "\"x[1]\""
        );
        p.sel = s;
        p.edit_cmd(Tool::Balance);
        p.sel = p.set_sel.take().unwrap();
        p.edit_cmd(Tool::Indent(true));
        assert_eq!(
            p.text,
            "function f(a) {\n\t\tif (a) {\n\t\t\ttrace(\"x[1]\");\n\t\t}\n}\nvar b = [1, (2 + 3)];\n"
        );
        assert!(p.dirty);
        p.sel = p.set_sel.take().unwrap();
        p.edit_cmd(Tool::Indent(false));
        assert_eq!(p.text, T);
        p.sel = (0, 0);
        p.edit_cmd(Tool::LineComment);
        assert!(p.text.starts_with("//function"));
        assert_eq!(p.set_sel, Some((2, 2)));
        p.sel = (2, 2);
        p.edit_cmd(Tool::RemoveComment);
        assert_eq!(p.text, T);
    }

    /// Code Collapse: the view shows a region as its label (legacy 5.5's ` trace(...`), the line
    /// count leaves its lines out, typing after it lands after the hidden text and deleting the
    /// label deletes the region; Expand All shows it again.
    #[test]
    fn code_collapse() {
        let mut p = panel(T);
        let at = T.find("trace").unwrap() + 2;
        p.sel = (at, at);
        p.edit_cmd(Tool::Collapse(Fold::Braces));
        let v = FoldView::new(&p.text, &p.folds);
        assert_eq!(
            v.text,
            "function f(a) {\n\tif (a) { trace(...}\n}\nvar b = [1, (2 + 3)];\n"
        );
        assert_eq!(line_col(&v.text, 0).2, 5);
        // Typing just after the label.
        let end = v.text.find("...}").unwrap() + 3;
        let typed = format!("{}X{}", &v.text[..end], &v.text[end..]);
        p.view_edit(&v, &typed);
        assert_eq!(p.text, T.replace("\n\t}\n}", "\n\tX}\n}"));
        assert_eq!(p.folds.len(), 1);
        // The view maps back: the cursor after the label is after the region.
        let v = FoldView::new(&p.text, &p.folds);
        assert_eq!(v.to_full(end, true), p.text.find("X}").unwrap());
        // A Backspace over the label's last dot takes the region.
        let gone = format!("{}{}", &v.text[..end - 1], &v.text[end..]);
        p.view_edit(&v, &gone);
        assert_eq!(
            p.text,
            "function f(a) {\n\tif (a) {X}\n}\nvar b = [1, (2 + 3)];\n"
        );
        assert!(p.folds.is_empty());
        // Collapse Outside Selection and Expand All.
        let mut p = panel(T);
        p.sel = (16, 25);
        p.edit_cmd(Tool::Collapse(Fold::Outside));
        assert_eq!(p.folds.len(), 2);
        p.edit_cmd(Tool::Expand(true));
        assert!(p.folds.is_empty());
    }

    /// "Line 10 of 10, Col 8" after `stop();` on the probe's tenth line.
    #[test]
    fn line_and_column() {
        let t = "a\nb\nc\nd\ne\nf\ng\nh\ni\nstop();";
        assert_eq!(line_col(t, t.chars().count()), (10, 8, 10));
        assert_eq!(line_col(t, 0), (1, 1, 10));
    }

    #[test]
    fn find_and_replace() {
        let f = Find {
            what: "x".into(),
            with: "yy".into(),
            ..Find::default()
        };
        // Find Next from the cursor, wrapping round.
        assert_eq!(find_next("aXbx", (0, 0), &f, false).1, Some((1, 2)));
        assert_eq!(find_next("aXbx", (2, 2), &f, false).1, Some((3, 4)));
        assert_eq!(find_next("aXbx", (4, 4), &f, false).1, Some((1, 2)));
        // Replace: the selected match, then the next one selected.
        let (t, sel, _) = find_next("aXbx", (1, 2), &f, true);
        assert_eq!((t.as_str(), sel), ("ayybx", Some((4, 5))));
        let cased = Find {
            match_case: true,
            ..f.clone()
        };
        assert_eq!(
            find_next("aXb", (0, 0), &cased, false).2,
            "Cannot find the string."
        );
        assert_eq!(replace_all("xXx", "x", "-", false), ("---".into(), 3));
        assert_eq!(replace_all("xXx", "x", "-", true), ("-X-".into(), 2));
    }
}

#[cfg(test)]
mod right_click_tests {
    use super::*;

    /// A right-click in the selection keeps it for the menu; beside it, the cursor goes there.
    #[test]
    fn right_click_keeps_the_selection() {
        let range = |at_char: usize| {
            let ctx = egui::Context::default();
            let id = egui::Id::new("t");
            let mut pos = egui::Pos2::ZERO;
            let mut got = None;
            let mut step = |events: Vec<egui::Event>, select: bool| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    let mut text = "one two three four";
                    let was = kept_selection(ui, id);
                    let mut te = egui::TextEdit::multiline(&mut text).id(id).show(ui);
                    keep_selection(ui, &mut te, was);
                    let c = te.galley.pos_from_cursor(egui::text::CCursor::new(at_char));
                    pos = te.galley_pos + c.center().to_vec2();
                    if select {
                        te.response.request_focus();
                        let c = egui::text::CCursor::new;
                        let r = egui::text::CCursorRange::two(c(4), c(13));
                        te.state.cursor.set_char_range(Some(r));
                        te.state.store(ui.ctx(), id);
                    }
                    got = te.cursor_range.map(|r| {
                        let [a, b] = r.sorted_cursors();
                        (a.index.0, b.index.0)
                    });
                });
                out.textures_delta.clear();
                (pos, got)
            };
            step(vec![], false);
            let (pos, _) = step(vec![], true);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            };
            step(vec![egui::Event::PointerMoved(pos)], false);
            step(vec![button(true)], false);
            step(vec![], false);
            step(vec![button(false)], false);
            step(vec![], false).1
        };
        assert_eq!(range(8), Some((4, 13)));
        assert_eq!(range(16), Some((16, 16)));
    }
}
