//! Window ▸ Scripts: an editor for script and text files: ActionScript 2.0 and 3.0, Server-Side
//! ActionScript, JSFL, Markdown and plain text. Each open file is a tab; the code is coloured
//! as the Actions panel colours it and checked as it is typed (the parsers publishing uses,
//! through [`ide_lsp::check`]), the errors underlined and listed below it. On the left are
//! the recent files (top) and the foreground file's functions (bottom, in file or
//! alphabetical order; a click goes to one), each with a filter.
//!
//! Files keep their encoding (UTF-8 with or without a byte-order mark, UTF-16, or Latin-1
//! when they aren't UTF-8) and line endings; script files are read and saved as Preferences ▸
//! ActionScript's Open/Import and Save/Export say. A file changed by another program is
//! reloaded as its Reload modified files says, when SplashCraft comes to the front. The recent
//! files and open tabs persist in the settings folder's `scripts.json`.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use web_time::Instant;

use ide_lsp::{Diagnostic, Language, Symbol};
use serde::{Deserialize, Serialize};

use crate::actions::{Find, byte_of, find_next, replace_all};
use crate::code_color;

/// What the panel asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Show the file dialog; the choice goes to [`ScriptsPanel::browsed`].
    Browse(BrowseFor),
    /// Every unsaved script was saved or given up: go on quitting.
    Quit,
    /// A line for the status bar.
    Status(String),
    /// Run Script: a JSFL file's text run on the open document (its name, its file).
    RunJsfl(String, String, Option<PathBuf>),
    /// Control ▸ Test Movie ▸ Test (its key while a script is edited).
    TestMovie,
    /// View Help: SplashCraft Help at the Scripts panel.
    Help,
    /// Compile to Assembly: this ActionScript file (its path, or its name when unsaved; its
    /// text as edited) as bytecode assembly in a new tab.
    Assembly(PathBuf, String),
    /// Test Assembly: this `.avm1`/`.avm2` text (its file, if saved; its name) assembled
    /// into its movie and played.
    TestAssembly(Option<PathBuf>, String, ide_asm::Kind, String),
    /// Save SWF: the same, assembled and saved as a movie file (the app asks where).
    SaveSwf(Option<PathBuf>, String, ide_asm::Kind, String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum BrowseFor {
    Open,
    /// Save As for this tab (its id), this file name suggested.
    SaveAs(u64, String),
    /// Import Script: a file's text into this tab (its id), at the cursor.
    Import(u64),
    /// Save SWF: where the assembled movie goes (the app writes it), this name suggested.
    SaveSwf(String),
}

/// How a file's text is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Latin1,
    /// The system's code page (Preferences ▸ ActionScript ▸ Default Encoding).
    System,
}

/// `path` with its links followed, if it exists; on Windows without the `\\?\` that
/// `canonicalize` puts before a drive letter, as the path is shown.
fn full_path(path: &Path) -> PathBuf {
    let Ok(full) = path.canonicalize() else {
        return path.to_path_buf();
    };
    if cfg!(windows)
        && let Some(s) = full.to_str().and_then(|s| s.strip_prefix(r"\\?\"))
        && s.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(s);
    }
    full
}

/// The system's code page, as legacy 5.5's Default Encoding reads and writes script files (Mac
/// Roman on the Mac): Windows-1252 on Windows, and UTF-8 (the system's encoding there) elsewhere.
fn system_code_page() -> &'static encoding_rs::Encoding {
    if cfg!(target_os = "macos") {
        encoding_rs::MACINTOSH
    } else if cfg!(windows) {
        encoding_rs::WINDOWS_1252
    } else {
        encoding_rs::UTF_8
    }
}

/// `bytes` as Preferences ▸ ActionScript ▸ Open/Import reads them: a byte-order mark says the
/// encoding; without one, UTF-8 Encoding (`utf8`) takes UTF-8 and falls back to Latin-1 when the
/// bytes aren't UTF-8, Default Encoding takes the system's code page.
fn decode_as(bytes: &[u8], utf8: bool) -> (String, Encoding, bool) {
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF])
        || bytes.starts_with(&[0xFF, 0xFE])
        || bytes.starts_with(&[0xFE, 0xFF]);
    if utf8 || bom {
        return decode(bytes);
    }
    let (text, _, _) = system_code_page().decode(bytes);
    let (text, crlf) = to_lf(text.into_owned());
    (text, Encoding::System, crlf)
}

/// How Save/Export writes a file read as `enc`: UTF-8 Encoding (`utf8`) always writes UTF-8 with a
/// byte-order mark; Default Encoding the system's code page, or UTF-8 with a byte-order mark when
/// the text has characters it lacks.
fn save_encoding(text: &str, utf8: bool) -> Encoding {
    if utf8 {
        return Encoding::Utf8Bom;
    }
    let (_, _, lossy) = system_code_page().encode(text);
    if lossy {
        Encoding::Utf8Bom
    } else {
        Encoding::System
    }
}

/// `bytes` as text, and how they were stored (CRLF and CR line endings become LF).
fn decode(bytes: &[u8]) -> (String, Encoding, bool) {
    let (text, enc) = if let Some(b) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        (String::from_utf8_lossy(b).into_owned(), Encoding::Utf8Bom)
    } else if let Some(b) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        (String::from_utf16_lossy(&u), Encoding::Utf16Le)
    } else if let Some(b) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let u: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        (String::from_utf16_lossy(&u), Encoding::Utf16Be)
    } else {
        match std::str::from_utf8(bytes) {
            Ok(t) => (t.to_owned(), Encoding::Utf8),
            Err(_) => (bytes.iter().map(|&b| b as char).collect(), Encoding::Latin1),
        }
    };
    let (text, crlf) = to_lf(text);
    (text, enc, crlf)
}

/// `text` with LF line endings, and whether it had CRLF ones (Windows), which saving writes
/// back. The CR ones of old Macs are gone for good: today's Macs use LF.
fn to_lf(text: String) -> (String, bool) {
    if !text.contains('\r') {
        return (text, false);
    }
    let crlf = text.contains("\r\n");
    (text.replace("\r\n", "\n").replace('\r', "\n"), crlf)
}

fn encode(text: &str, enc: Encoding, crlf: bool) -> Vec<u8> {
    let text = if crlf {
        text.replace('\n', "\r\n")
    } else {
        text.to_owned()
    };
    match enc {
        Encoding::Utf8 => text.into_bytes(),
        Encoding::Utf8Bom => [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
        Encoding::Utf16Le => [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
        Encoding::Utf16Be => [0xFE, 0xFF]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect(),
        // Characters Latin-1 lacks make it UTF-8.
        Encoding::Latin1 if text.chars().all(|c| (c as u32) < 256) => {
            text.chars().map(|c| c as u8).collect()
        }
        Encoding::Latin1 => text.into_bytes(),
        Encoding::System => system_code_page().encode(&text).0.into_owned(),
    }
}

/// A script file's text as Preferences ▸ ActionScript ▸ Open/Import reads it (the Actions
/// panel's Import Script).
pub fn import_text(bytes: &[u8]) -> String {
    decode_as(bytes, crate::prefs::behavior().script.open_utf8).0
}

/// A script's bytes as Preferences ▸ ActionScript ▸ Save/Export writes them (the Actions
/// panel's Export Script).
pub fn export_bytes(text: &str) -> Vec<u8> {
    let enc = save_encoding(text, crate::prefs::behavior().script.save_utf8);
    encode(text, enc, false)
}

fn hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// One open file.
#[derive(Debug)]
struct ScriptFile {
    id: u64,
    path: Option<PathBuf>,
    /// The tab's name (an untitled file's `Script-1`).
    name: String,
    text: String,
    /// The text as last saved or read.
    saved: u64,
    dirty: bool,
    lang: Language,
    enc: Encoding,
    crlf: bool,
    mtime: Option<SystemTime>,
    diags: Vec<Diagnostic>,
    /// The text hash the errors are for.
    checked: Option<u64>,
    edited: Instant,
    /// The selection (characters).
    sel: (usize, usize),
    /// A selection to make, and whether to scroll to it.
    set_sel: Option<(usize, usize)>,
    scroll_to: bool,
    /// The coloured layout of the text with that hash.
    job: Option<(u64, egui::text::LayoutJob)>,
    symbols: Option<(u64, Vec<Symbol>)>,
    /// Events for the editor next frame (the right-click menu's Undo, Cut, …), and a paste
    /// to ask the window for.
    pending: Vec<egui::Event>,
    paste: bool,
    /// Code Collapse's regions (char ranges of `text`, in order, apart), and the text they
    /// were made on (a change elsewhere drops them).
    folds: Vec<(usize, usize)>,
    fold_text: String,
    /// The code hint showing, one asked for (Show Code Hint, or `.` / `(` typed), and when
    /// a typed one comes up (Preferences ▸ ActionScript's delay), in `ui` time.
    hint: Option<crate::actions::Shown>,
    want_hint: bool,
    hint_at: Option<f64>,
    /// An Esc shortcut key being typed: the letters after Esc so far.
    esc_typed: Option<String>,
    /// The right-click menu's Run Script was chosen.
    run: bool,
    /// View Help was chosen.
    help: bool,
}

impl ScriptFile {
    fn new(id: u64, path: Option<PathBuf>, name: String, text: String, lang: Language) -> Self {
        Self {
            id,
            saved: hash(&text),
            mtime: path.as_deref().and_then(mtime),
            path,
            name,
            text,
            dirty: false,
            lang,
            enc: Encoding::Utf8,
            crlf: false,
            diags: Vec::new(),
            checked: None,
            edited: Instant::now(),
            sel: (0, 0),
            set_sel: None,
            scroll_to: false,
            job: None,
            symbols: None,
            pending: Vec::new(),
            paste: false,
            folds: Vec::new(),
            fold_text: String::new(),
            hint: None,
            want_hint: false,
            hint_at: None,
            esc_typed: None,
            run: false,
            help: false,
        }
    }

    /// `text` in place of the selection, the cursor `c` characters into it (the Add menu,
    /// an Esc shortcut key, Import Script).
    fn insert(&mut self, text: &str, c: usize) {
        let (a, b) = (self.sel.0.min(self.sel.1), self.sel.0.max(self.sel.1));
        let (bs, be) = (byte_of(&self.text, a), byte_of(&self.text, b));
        self.text.replace_range(bs..be, text);
        let at = a + c;
        self.sel = (at, at);
        self.set_sel = Some((at, at));
        self.edited = Instant::now();
        self.dirty = hash(&self.text) != self.saved;
        if !self.folds.is_empty() {
            self.fold_text = self.text.clone();
        }
    }

    /// Code Collapse is offered: a script file (not Markdown or plain text).
    fn collapsible(&self) -> bool {
        !matches!(self.lang, Language::Markdown | Language::Text)
    }

    /// Code hints are offered: ActionScript 2.0 (`Some(false)`) or 3.0 (`Some(true)`).
    fn hint_as3(&self) -> Option<bool> {
        match self.lang {
            Language::As2 => Some(false),
            Language::As3 => Some(true),
            _ => None,
        }
    }

    fn read(id: u64, path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        // Preferences ▸ ActionScript ▸ Open/Import, for script files; other files as they are.
        let script = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["as", "asc", "jsfl"].contains(&e.to_ascii_lowercase().as_str()));
        let (text, enc, crlf) = if script {
            decode_as(&bytes, crate::prefs::behavior().script.open_utf8)
        } else {
            decode(&bytes)
        };
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into(),
        );
        let lang = Language::detect(&name, &text);
        let mut f = Self::new(id, Some(path.to_path_buf()), name, text, lang);
        f.enc = enc;
        f.crlf = crlf;
        Ok(f)
    }

    fn write(&mut self) -> Result<(), String> {
        let Some(p) = &self.path else {
            return Err("No file".into());
        };
        // Preferences ▸ ActionScript ▸ Save/Export, for scripts (the file's line endings are
        // kept); other files keep their encoding.
        if matches!(
            self.lang,
            Language::As2 | Language::As3 | Language::Asc | Language::Jsfl
        ) {
            self.enc = save_encoding(&self.text, crate::prefs::behavior().script.save_utf8);
        }
        crate::write_file(p, encode(&self.text, self.enc, self.crlf))
            .map_err(|e| format!("{}: {e}", p.display()))?;
        self.saved = hash(&self.text);
        self.dirty = false;
        self.mtime = mtime(p);
        Ok(())
    }

    fn symbols(&mut self) -> &[Symbol] {
        let h = hash(&self.text);
        if self.symbols.as_ref().is_none_or(|(k, _)| *k != h) {
            let list = ide_lsp::symbols(&self.text, self.lang)
                .into_iter()
                .filter(|s| s.is_function() || s.kind == ide_lsp::SymbolKind::Heading)
                .collect();
            self.symbols = Some((h, list));
        }
        self.symbols.as_ref().map_or(&[][..], |(_, v)| v)
    }

    fn check_now(&mut self) {
        // An assembly listing's `.include` reads beside it.
        let dir = self.path.as_deref().and_then(Path::parent);
        self.diags =
            ide_asm::macros::in_folder(dir, || ide_lsp::check(self.lang, &self.name, &self.text));
        self.checked = Some(hash(&self.text));
    }

    /// Selects characters `a..b` and scrolls there.
    fn go(&mut self, a: usize, b: usize) {
        self.set_sel = Some((a, b));
        self.scroll_to = true;
    }

    fn char_of(&self, byte: usize) -> usize {
        self.text[..byte.min(self.text.len())].chars().count()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Dialog {
    /// Close this tab (its id), which has unsaved changes.
    ConfirmClose(u64),
    /// Quitting with unsaved scripts.
    ConfirmQuit,
    Message(String),
    /// Reload modified files ▸ Prompt: this file (its id) changed on disk.
    Reload(u64),
    /// Revert: this file (its id) back to its saved text, once confirmed.
    Revert(u64),
}

/// A document command from the tab menu (legacy 5.5's menu -516) or the options menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocCmd {
    /// New: one of [`NEW_TYPES`].
    New(usize),
    Open,
    Close(u64),
    CloseAll,
    /// Close Other Files: all but this one.
    CloseOthers(u64),
    Save(u64),
    SaveAs(u64),
    SaveAll,
    Revert(u64),
    Import(u64),
}

/// What is kept between runs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    recent: Vec<PathBuf>,
    open: Vec<PathBuf>,
    active: usize,
    alphabetical: bool,
    view: View,
}

/// The options menu's view settings (as the Actions panel's): Hidden Characters, Line
/// Numbers (on), Word Wrap.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct View {
    hidden_chars: bool,
    no_numbers: bool,
    wrap: bool,
    /// Esc Shortcut Keys: the Add menu shows each entry's keys (`play [Esc-pl]`). The keys
    /// work either way, as in the Actions panel.
    esc_keys: bool,
}

const MAX_RECENT: usize = 30;

/// Reload modified files ▸ Prompt's question.
const RELOAD_PROMPT: &str =
    "This file has been modified outside of SplashCraft.\nDo you want to reload it?";

/// The Scripts panel.
#[derive(Debug)]
pub struct ScriptsPanel {
    files: Vec<ScriptFile>,
    active: usize,
    next_id: u64,
    untitled: usize,
    recent: Vec<PathBuf>,
    recent_filter: String,
    methods_filter: String,
    alphabetical: bool,
    view: View,
    find: Option<Find>,
    goto_line: Option<String>,
    dialog: Option<Dialog>,
    acts: Vec<Act>,
    /// Quitting waits on the unsaved scripts.
    quitting: bool,
    /// Close All / Close Other Files: the tabs (ids) still to close, each changed one asked
    /// about in turn.
    closing: Vec<u64>,
    /// The files changed on disk are looked at as SplashCraft comes to the front: whether it
    /// was in front last frame, and whether a look is due.
    was_focused: bool,
    disk_check: bool,
    /// Reload modified files ▸ Prompt: the files (ids) still to ask about.
    reload_ask: Vec<u64>,
    saved: Saved,
    /// Not saved (tests).
    pub no_save: bool,
    /// The editor had the keyboard focus last frame.
    pub focused: bool,
}

fn saved_file() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("scripts.json"))
}

/// New-file templates: menu label, language, file extension, text.
const NEW_TYPES: &[(&str, Language, &str, &str)] = &[
    ("ActionScript 3.0 File", Language::As3, "as", ""),
    (
        "ActionScript 3.0 Class",
        Language::As3,
        "as",
        "package {\n\tpublic class Untitled {\n\t\tpublic function Untitled() {\n\t\t\t\n\t\t}\n\t}\n}\n",
    ),
    ("ActionScript 2.0 File", Language::As2, "as", ""),
    ("ActionScript Communication File", Language::Asc, "asc", ""),
    ("JSFL File", Language::Jsfl, "jsfl", ""),
    ("Markdown File", Language::Markdown, "md", ""),
    ("Text File", Language::Text, "txt", ""),
];

impl ScriptsPanel {
    /// The open files' text editors.
    pub(crate) fn editors(&self) -> Vec<egui::Id> {
        self.files.iter().map(|f| editor_id(f.id)).collect()
    }

    pub fn new(load: bool) -> Self {
        let saved: Saved = if load {
            saved_file()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default()
        } else {
            Saved::default()
        };
        let mut p = Self {
            files: Vec::new(),
            active: 0,
            next_id: 1,
            untitled: 0,
            recent: saved.recent.clone(),
            recent_filter: String::new(),
            methods_filter: String::new(),
            alphabetical: saved.alphabetical,
            view: saved.view,
            find: None,
            goto_line: None,
            dialog: None,
            acts: Vec::new(),
            quitting: false,
            closing: Vec::new(),
            was_focused: false,
            disk_check: true,
            reload_ask: Vec::new(),
            saved: saved.clone(),
            no_save: !load,
            focused: false,
        };
        for f in &saved.open {
            if f.is_file() {
                let id = p.id();
                if let Ok(s) = ScriptFile::read(id, f) {
                    p.files.push(s);
                }
            }
        }
        p.active = saved.active.min(p.files.len().saturating_sub(1));
        p
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// How many open files have unsaved changes.
    pub fn dirty_count(&self) -> usize {
        self.files.iter().filter(|f| f.dirty).count()
    }

    /// Asks about the unsaved scripts before quitting; [`Act::Quit`] when done.
    pub fn ask_quit(&mut self) {
        self.quitting = true;
        self.dialog = Some(Dialog::ConfirmQuit);
    }

    fn add_recent(&mut self, p: &Path) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    /// Whether `path` is open in the editor.
    #[cfg(test)]
    pub fn is_open(&self, path: &Path) -> bool {
        let path = full_path(path);
        self.files.iter().any(|f| f.path.as_ref() == Some(&path))
    }

    /// The cursor at the start of line `n` (1-based) of `path`, the file showing.
    pub fn go_to_line(&mut self, path: &Path, n: usize) {
        let path = full_path(path);
        if let Some(f) = self.files.get_mut(self.active)
            && f.path.as_ref() == Some(&path)
        {
            let at = crate::actions::line_start(&f.text, n);
            f.sel = (at, at);
            f.set_sel = Some((at, at));
        }
    }

    /// The tab shown: its name, language and text.
    #[cfg(test)]
    pub fn active_tab(&self) -> Option<(String, Language, String)> {
        let f = self.files.get(self.active)?;
        Some((f.name.clone(), f.lang, f.text.clone()))
    }

    #[cfg(test)]
    pub fn close_active(&mut self) {
        if let Some(id) = self.files.get(self.active).map(|f| f.id) {
            self.close(id, true);
        }
    }

    #[cfg(test)]
    pub fn tab_count(&self) -> usize {
        self.files.len()
    }

    /// The text of the open file at `path`, as edited.
    pub fn text_of(&self, path: &Path) -> Option<String> {
        let path = full_path(path);
        self.files
            .iter()
            .find(|f| f.path.as_deref() == Some(path.as_path()))
            .map(|f| f.text.clone())
    }

    /// Bytecode assembly in a new, unsaved tab named `name`.
    pub fn add_assembly(&mut self, kind: ide_asm::Kind, name: &str, text: &str) {
        let lang = match kind {
            ide_asm::Kind::Avm1 => Language::Avm1,
            ide_asm::Kind::Avm2 => Language::Avm2,
        };
        // Script-3.avm1 when the name is taken.
        let mut n = name.to_owned();
        let mut k = 2;
        while self.files.iter().any(|f| f.name == n) {
            n = match name.rsplit_once('.') {
                Some((stem, ext)) => format!("{stem}-{k}.{ext}"),
                None => format!("{name}-{k}"),
            };
            k += 1;
        }
        self.new_file(lang, Some(&n), kind.extension(), text);
    }

    /// Opens `path` in a tab (the tab it is in, if open). A movie (`.swf`, `.swc`, `.abc`)
    /// opens as its scripts' assembly, in a new tab.
    pub fn open(&mut self, path: &Path) {
        let path = full_path(path);
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ["swf", "swc", "abc"].contains(&ext.as_str()) {
            self.disassemble(&path);
            return;
        }
        if let Some(i) = self
            .files
            .iter()
            .position(|f| f.path.as_ref() == Some(&path))
        {
            self.active = i;
            return;
        }
        let id = self.id();
        match ScriptFile::read(id, &path) {
            Ok(f) => {
                self.files.push(f);
                self.active = self.files.len() - 1;
                self.add_recent(&path);
            }
            Err(e) => self.acts.push(Act::Status(e)),
        }
    }

    /// The scripts of the movie at `path` as assembly in a new tab, with source lines from
    /// the SWD beside it (ActionScript 1.0/2.0) or the files its debug lines name (3.0).
    fn disassemble(&mut self, path: &Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.acts
                    .push(Act::Status(format!("{}: {e}", path.display())));
                return;
            }
        };
        let swd = std::fs::read(path.with_extension("swd")).ok();
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let sources = move |name: &str| -> Option<String> {
            let p = PathBuf::from(ide_asm::swf::debug_file_path(name));
            let p = if p.is_absolute() { p } else { dir.join(p) };
            std::fs::read(p)
                .ok()
                .map(|b| String::from_utf8_lossy(&b).into_owned())
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        // Test Assembly puts the code back into it (a SWC's or a bare ABC's has none).
        let is_swf = matches!(bytes.get(..3), Some(b"FWS" | b"CWS" | b"ZWS"));
        let movie = is_swf.then(|| path.to_string_lossy().into_owned());
        let opts = ide_asm::swf::Options {
            swd: swd.as_deref(),
            sources: Some(&sources),
            name: name.as_deref(),
            movie: movie.as_deref(),
            ..Default::default()
        };
        match ide_asm::disassemble(&bytes, &opts) {
            Ok(d) => {
                let stem = path
                    .file_stem()
                    .map_or("movie".into(), |s| s.to_string_lossy().into_owned());
                self.add_assembly(d.kind, &format!("{stem}.{}", d.kind.extension()), &d.text);
            }
            Err(e) => self
                .acts
                .push(Act::Status(format!("{}: {e}", path.display()))),
        }
    }

    /// Decompile: the `.avm1` text of tab `index` as ActionScript 1.0 source in a new tab, or
    /// its `.avm2` text as ActionScript 3.0 (each script's file under a `// ---- PATH` line).
    pub fn decompile(&mut self, index: usize) {
        let Some(f) = self
            .files
            .get(index)
            .filter(|f| matches!(f.lang, Language::Avm1 | Language::Avm2))
        else {
            return;
        };
        let lang = if f.lang == Language::Avm2 {
            Language::As3
        } else {
            Language::As2
        };
        let stem = f
            .name
            .rsplit_once('.')
            .map_or(f.name.as_str(), |(s, _)| s)
            .to_string();
        let dir = f.path.as_deref().and_then(Path::parent);
        match ide_asm::macros::in_folder(dir, || ide_asm::source::decompile_any(&f.text)) {
            Ok(text) => {
                self.new_file(lang, Some(&format!("{stem}.decompiled.as")), "as", &text);
            }
            Err(e) => {
                let m = format!("{}: {e}", f.name);
                self.acts.push(Act::Status(m));
            }
        }
    }

    /// A new unsaved file in `lang` holding `text`, named `name` (else `Script-N.ext`).
    pub fn new_file(&mut self, lang: Language, name: Option<&str>, ext: &str, text: &str) {
        let id = self.id();
        let name = match name {
            Some(n) => n.to_owned(),
            None => {
                self.untitled += 1;
                format!("Script-{}.{ext}", self.untitled)
            }
        };
        let mut f = ScriptFile::new(id, None, name, text.to_owned(), lang);
        // A new file is unsaved, even when empty.
        f.dirty = true;
        f.saved = 0;
        self.files.push(f);
        self.active = self.files.len() - 1;
    }

    /// The file dialog's choice for `what`.
    pub fn browsed(&mut self, what: &BrowseFor, path: &Path) {
        match what {
            BrowseFor::Open => self.open(path),
            // The app writes the movie.
            BrowseFor::SaveSwf(_) => {}
            BrowseFor::Import(id) => match std::fs::read(path) {
                Ok(bytes) => {
                    let t = ide_command::script_text::to_lf(&import_text(&bytes));
                    if let Some(i) = self.files.iter().position(|f| f.id == *id) {
                        self.active = i;
                        self.files[i].insert(&t, t.chars().count());
                    }
                }
                Err(e) => self.dialog = Some(Dialog::Message(format!("{}: {e}", path.display()))),
            },
            BrowseFor::SaveAs(id, _) => {
                let Some(f) = self.files.iter_mut().find(|f| f.id == *id) else {
                    return;
                };
                let was = (f.path.clone(), f.name.clone());
                f.path = Some(path.to_path_buf());
                f.name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into(),
                );
                let r = f.write();
                if r.is_err() {
                    (f.path, f.name) = was;
                }
                match r {
                    Ok(()) => {
                        let p = path.to_path_buf();
                        self.add_recent(&p);
                        self.acts
                            .push(Act::Status(format!("Saved {}.", p.display())));
                        self.continue_quit();
                    }
                    Err(e) => {
                        self.quitting = false;
                        self.dialog = Some(Dialog::Message(e));
                    }
                }
            }
        }
    }

    /// The file dialog was cancelled.
    pub fn browse_cancelled(&mut self) {
        self.quitting = false;
        self.closing.clear();
    }

    /// While quitting: the next unsaved file, or quit.
    fn continue_quit(&mut self) {
        if !self.quitting {
            return;
        }
        if self.dirty_count() == 0 {
            self.quitting = false;
            self.acts.push(Act::Quit);
        } else {
            self.dialog = Some(Dialog::ConfirmQuit);
        }
    }

    /// Saves tab `i` (Save As when it has no file). `true` when saved.
    fn save(&mut self, i: usize) -> bool {
        let Some(f) = self.files.get_mut(i) else {
            return false;
        };
        if f.path.is_none() {
            let name = f.name.clone();
            self.acts.push(Act::Browse(BrowseFor::SaveAs(f.id, name)));
            return false;
        }
        match f.write() {
            Ok(()) => {
                let p = f.path.clone().unwrap_or_default();
                self.acts
                    .push(Act::Status(format!("Saved {}.", p.display())));
                true
            }
            Err(e) => {
                self.dialog = Some(Dialog::Message(e));
                false
            }
        }
    }

    fn save_as(&mut self, i: usize) {
        if let Some(f) = self.files.get(i) {
            self.acts
                .push(Act::Browse(BrowseFor::SaveAs(f.id, f.name.clone())));
        }
    }

    fn close(&mut self, id: u64, force: bool) {
        let Some(i) = self.files.iter().position(|f| f.id == id) else {
            return;
        };
        if self.files[i].dirty && !force {
            self.dialog = Some(Dialog::ConfirmClose(id));
            return;
        }
        self.files.remove(i);
        if self.active >= i && self.active > 0 {
            self.active -= 1;
        }
    }

    /// Closes tabs `ids` in turn, asking about each changed one (Cancel stops).
    fn close_many(&mut self, ids: Vec<u64>) {
        self.closing = ids;
        self.next_close();
    }

    /// The next tab of Close All / Close Other Files.
    fn next_close(&mut self) {
        while self.dialog.is_none() && !self.closing.is_empty() {
            let id = self.closing.remove(0);
            if let Some(i) = self.files.iter().position(|f| f.id == id) {
                self.active = i;
            }
            self.close(id, false);
        }
    }

    /// Save All: every changed file with a file saved; the first untitled one asks where.
    fn save_all(&mut self) {
        for i in 0..self.files.len() {
            if self.files[i].dirty && self.files[i].path.is_some() {
                self.save(i);
            }
        }
        if let Some(i) = self.files.iter().position(|f| f.dirty) {
            self.active = i;
            self.save(i);
        }
    }

    /// A tab-menu or options-menu command.
    fn doc_cmd(&mut self, c: DocCmd) {
        let at = |s: &Self, id: u64| s.files.iter().position(|f| f.id == id);
        match c {
            DocCmd::New(k) => {
                if let Some((_, lang, ext, text)) = NEW_TYPES.get(k) {
                    self.new_file(*lang, None, ext, text);
                }
            }
            DocCmd::Open => self.acts.push(Act::Browse(BrowseFor::Open)),
            DocCmd::Close(id) => self.close(id, false),
            DocCmd::CloseAll => {
                let ids = self.files.iter().map(|f| f.id).collect();
                self.close_many(ids);
            }
            DocCmd::CloseOthers(keep) => {
                let ids = self
                    .files
                    .iter()
                    .map(|f| f.id)
                    .filter(|&id| id != keep)
                    .collect();
                self.close_many(ids);
                if let Some(i) = at(self, keep) {
                    self.active = i;
                }
            }
            DocCmd::Save(id) => {
                if let Some(i) = at(self, id) {
                    self.save(i);
                }
            }
            DocCmd::SaveAs(id) => {
                if let Some(i) = at(self, id) {
                    self.save_as(i);
                }
            }
            DocCmd::SaveAll => self.save_all(),
            DocCmd::Revert(id) => {
                if at(self, id).is_some_and(|i| self.can_revert(i)) {
                    self.dialog = Some(Dialog::Revert(id));
                }
            }
            DocCmd::Import(id) => self.acts.push(Act::Browse(BrowseFor::Import(id))),
        }
    }

    /// Revert is offered: a saved file changed since.
    fn can_revert(&self, i: usize) -> bool {
        self.files
            .get(i)
            .is_some_and(|f| f.path.is_some() && f.dirty)
    }

    /// The document commands (menu -516's, then Revert and Import Script) as menu items;
    /// `id` is the tab they are for. `full` adds Revert and Import Script (the options menu).
    fn doc_items(&self, ui: &mut egui::Ui, id: u64, full: bool) -> Option<DocCmd> {
        let mut out = None;
        let i = self.files.iter().position(|f| f.id == id);
        let has = i.is_some();
        let others = self.files.len() > 1;
        if !full {
            ui.menu_button("New", |ui| {
                for (k, (label, ..)) in NEW_TYPES.iter().enumerate() {
                    if ui.button(*label).clicked() {
                        out = Some(DocCmd::New(k));
                        ui.close();
                    }
                }
            });
        }
        let mut item = |ui: &mut egui::Ui, on: bool, label: &str, c: DocCmd| {
            if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                out = Some(c);
                ui.close();
            }
        };
        if !full {
            item(ui, true, "Open…", DocCmd::Open);
            item(ui, has, "Close", DocCmd::Close(id));
        }
        item(ui, has, "Close All", DocCmd::CloseAll);
        item(
            ui,
            has && others,
            "Close Other Files",
            DocCmd::CloseOthers(id),
        );
        ui.separator();
        if !full {
            item(ui, has, "Save", DocCmd::Save(id));
            item(ui, has, "Save As…", DocCmd::SaveAs(id));
        }
        let dirty = self.files.iter().any(|f| f.dirty);
        item(ui, dirty, "Save All", DocCmd::SaveAll);
        if full {
            let revert = i.is_some_and(|i| self.can_revert(i));
            item(ui, revert, "Revert", DocCmd::Revert(id));
            ui.separator();
            item(ui, has, "Import Script…", DocCmd::Import(id));
        }
        out
    }

    fn save_state(&mut self) {
        let now = Saved {
            recent: self.recent.clone(),
            open: self.files.iter().filter_map(|f| f.path.clone()).collect(),
            active: self.active,
            alphabetical: self.alphabetical,
            view: self.view,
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

    /// Files changed by other programs, as Preferences ▸ ActionScript ▸ Reload modified files says:
    /// Always reloads them, unsaved changes or not; Never leaves them; Prompt asks about each ("Do
    /// you want to reload it?"), once for each change.
    fn check_disk(&mut self, mode: u8) {
        let mut reload = Vec::new();
        for f in &mut self.files {
            let Some(p) = f.path.clone() else { continue };
            let now = mtime(&p);
            if now.is_none() || now == f.mtime {
                continue;
            }
            f.mtime = now;
            match mode {
                crate::prefs::RELOAD_ALWAYS => reload.push(f.id),
                crate::prefs::RELOAD_NEVER => {}
                _ => {
                    if !self.reload_ask.contains(&f.id) {
                        self.reload_ask.push(f.id);
                    }
                }
            }
        }
        for id in reload {
            self.reload(id);
        }
    }

    /// Reads file `id` again from its file, in its tab.
    fn reload(&mut self, id: u64) {
        let Some(i) = self.files.iter().position(|f| f.id == id) else {
            return;
        };
        if let Some(p) = self.files[i].path.clone()
            && let Ok(g) = ScriptFile::read(id, &p)
        {
            self.files[i] = g;
        }
    }

    /// SplashCraft came to the front (`focused` this frame): the files changed on disk are
    /// looked at.
    fn focus(&mut self, focused: bool) {
        if focused && !self.was_focused {
            self.disk_check = true;
        }
        self.was_focused = focused;
        if std::mem::take(&mut self.disk_check) {
            self.check_disk(crate::prefs::behavior().script.reload);
        }
    }

    /// Draws the panel; what it asks for this frame.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        self.active = self.active.min(self.files.len().saturating_sub(1));
        self.toolbar(ui);
        self.tabs(ui);
        egui::Panel::left("scripts side")
            .resizable(true)
            .default_size(190.0)
            .min_size(120.0)
            .show(ui, |ui| self.side(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| self.main(ui));
        self.save_state();
        std::mem::take(&mut self.acts)
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let has = !self.files.is_empty();
        // Wrapped: a row wider than the panel would widen the panel past its window.
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("New ▾", |ui| {
                for (label, lang, ext, text) in NEW_TYPES {
                    if ui.button(*label).clicked() {
                        self.new_file(*lang, None, ext, text);
                        ui.close();
                    }
                }
            });
            if ui.button("Open…").clicked() {
                self.acts.push(Act::Browse(BrowseFor::Open));
            }
            let active = self.active;
            if ui
                .add_enabled(has, egui::Button::new("Save"))
                .on_hover_text("Ctrl+S while editing")
                .clicked()
            {
                self.save(active);
            }
            if ui.add_enabled(has, egui::Button::new("Save As…")).clicked() {
                self.save_as(active);
            }
            let checked = self.files.get(active).is_some_and(|f| f.lang.is_checked());
            if ui
                .add_enabled(checked, egui::Button::new("Check Syntax"))
                .clicked()
            {
                self.check_syntax(active);
            }
            // Compile to Assembly: the file compiled, its bytecode in a new tab. An assembly
            // file: Test Assembly, assembled into its movie and played.
            let lang = self.files.get(active).map(|f| f.lang);
            if let Some(f) = self.files.get(active).filter(|_| lang.is_some_and(Language::is_assembly)) {
                if ui
                    .button("Test Assembly")
                    .on_hover_text(
                        "Assembled into the movie it came from (its .movie line), else into a new movie, and played in Test Movie",
                    )
                    .clicked()
                {
                    let kind = if f.lang == Language::Avm2 {
                        ide_asm::Kind::Avm2
                    } else {
                        ide_asm::Kind::Avm1
                    };
                    self.acts.push(Act::TestAssembly(f.path.clone(), f.name.clone(), kind, f.text.clone()));
                }
                if ui
                    .button("Save SWF…")
                    .on_hover_text("Assembled as Test Assembly does, and saved as a SWF file")
                    .clicked()
                {
                    let kind = if f.lang == Language::Avm2 {
                        ide_asm::Kind::Avm2
                    } else {
                        ide_asm::Kind::Avm1
                    };
                    self.acts.push(Act::SaveSwf(f.path.clone(), f.name.clone(), kind, f.text.clone()));
                }
                // Decompile: ActionScript 1.0 source of an ActionScript 1.0/2.0 listing,
                // ActionScript 3.0 of an ABC one.
                let hint = if f.lang == Language::Avm2 {
                    "The bytecode as ActionScript 3.0 source, in a new tab (each class's file under a // ---- line)"
                } else {
                    "The bytecode as ActionScript 1.0 source, in a new tab"
                };
                if ui.button("Decompile").on_hover_text(hint).clicked()
                {
                    self.decompile(active);
                }
            } else {
                let compiled = self.files.get(active).filter(|f| matches!(f.lang, Language::As2 | Language::As3));
                if ui
                    .add_enabled(compiled.is_some(), egui::Button::new("Compile to Assembly"))
                    .on_hover_text("The script compiled, as bytecode assembly in a new tab, its source lines as comments")
                    .clicked()
                    && let Some(f) = compiled
                {
                    let path = f.path.clone().unwrap_or_else(|| PathBuf::from(&f.name));
                    self.acts.push(Act::Assembly(path, f.text.clone()));
                }
            }
            // Run Script: a JSFL file run on the open document, as legacy 5.5's script window's Run
            // Script button does.
            if let Some(f) = self.files.get(active)
                && f.lang == Language::Jsfl
                && ui.button("▶ Run Script").clicked()
            {
                self.acts
                    .push(Act::RunJsfl(f.name.clone(), f.text.clone(), f.path.clone()));
            }
            // Add a new item to the script (legacy 5.5's script window ⊕): the Actions toolbox as
            // menus, with each entry's Esc keys while Esc Shortcut Keys is on.
            if let Some(as3) = self.files.get(active).and_then(ScriptFile::hint_as3) {
                let esc = self.view.esc_keys;
                let mut added = None;
                ui.menu_button("+", |ui| {
                    for n in crate::actions_toolbox::toolbox_for(as3, false) {
                        if let Some(n) = add_menu(ui, n, esc) {
                            added = Some(n);
                        }
                    }
                })
                .response
                .on_hover_text("Add a new item to the script");
                if let Some(n) = added
                    && let Some(f) = self.files.get_mut(active)
                {
                    let (t, c) = crate::actions_toolbox::insertion(n.text.as_deref().unwrap_or(""));
                    f.insert(&t, c);
                }
            }
            if ui
                .add_enabled(has, egui::Button::new("Find"))
                .on_hover_text("Ctrl+F")
                .clicked()
            {
                self.find.get_or_insert_with(Find::default);
            }
            // Show Code Hint and Code Collapse, as on legacy 5.5's script window toolbar.
            let (hints, fold) = self.files.get(active).map_or((false, false), |f| {
                (f.hint_as3().is_some(), f.collapsible())
            });
            ui.spacing_mut().item_spacing.x = 1.0;
            use crate::actions::Fold;
            use crate::icons::{Icon, button};
            for (icon, tip, on, c) in [
                (Icon::ActHint, "Show code hint", hints, None),
                (
                    Icon::ActCollapseBraces,
                    "Collapse between braces",
                    fold,
                    Some(Code::Collapse(Fold::Braces)),
                ),
                (
                    Icon::ActCollapseSelection,
                    "Collapse selection",
                    fold,
                    Some(Code::Collapse(Fold::Selection)),
                ),
                (
                    Icon::ActExpandAll,
                    "Expand all",
                    fold,
                    Some(Code::Expand(true)),
                ),
            ] {
                if button(ui, icon, false, on, true)
                    .on_hover_text(tip)
                    .clicked()
                    && let Some(f) = self.files.get_mut(active)
                {
                    match c {
                        None => f.want_hint = true,
                        Some(c) => code_command(f, c),
                    }
                    if f.set_sel.is_none() {
                        f.set_sel = Some(f.sel);
                    }
                }
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            // Legacy 5.5's script window options (its panel menu's): Auto Format, Hidden
            // Characters, Line Numbers, Word Wrap.
            // With the Script window's File, Edit and View items legacy 5.5 has beside them (menus
            // 287, 288, 289): Close All, Close Other Files, Save All, Revert, Import Script,
            // Indent, Outdent, Balance Braces, Esc Shortcut Keys.
            let mut doc = None;
            ui.menu_button("☰", |ui| {
                let id = self.files.get(active).map_or(0, |f| f.id);
                doc = self.doc_items(ui, id, true);
                ui.separator();
                let mut code = None;
                for (label, c, key) in [
                    (
                        "Indent Code",
                        Code::Indent(true),
                        "Script Edit ▸ Edit ▸ Indent Code",
                    ),
                    (
                        "Outdent Code",
                        Code::Indent(false),
                        "Script Edit ▸ Edit ▸ Outdent Code",
                    ),
                    (
                        "Balance Braces",
                        Code::Balance,
                        "Script Edit ▸ Edit ▸ Balance Braces",
                    ),
                ] {
                    let mut b = egui::Button::new(label);
                    if let Some(k) = crate::shortcuts::keys(key).first() {
                        b = b.shortcut_text(crate::shortcuts::text(k));
                    }
                    if ui.add_enabled(has, b).clicked() {
                        code = Some(c);
                        ui.close();
                    }
                }
                if let Some(c) = code
                    && let Some(f) = self.files.get_mut(active)
                {
                    code_command(f, c);
                    if f.set_sel.is_none() {
                        f.set_sel = Some(f.sel);
                    }
                }
                ui.separator();
                let script = self.files.get(active).is_some_and(|f| {
                    matches!(f.lang, Language::As2 | Language::As3 | Language::Asc)
                });
                if ui
                    .add_enabled(script, egui::Button::new("Auto Format"))
                    .clicked()
                {
                    self.auto_format(active);
                    ui.close();
                }
                ui.separator();
                let v = &mut self.view;
                for (label, on) in [
                    ("Esc Shortcut Keys", &mut v.esc_keys),
                    ("Hidden Characters", &mut v.hidden_chars),
                    ("Line Numbers", &mut v.no_numbers),
                    ("Word Wrap", &mut v.wrap),
                ] {
                    // Line Numbers shows ticked while on (stored as "off").
                    let shown = if label == "Line Numbers" { !*on } else { *on };
                    if ui.add(egui::Button::new(label).selected(shown)).clicked() {
                        *on = !*on;
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Options");
            if let Some(c) = doc {
                self.doc_cmd(c);
            }
            if let Some(f) = self.files.get_mut(active) {
                let before = f.lang;
                // A combo box doesn't go to the next row by itself.
                if ui.available_size_before_wrap().x < 150.0 {
                    ui.end_row();
                }
                egui::ComboBox::from_id_salt("scripts language")
                    .selected_text(f.lang.label())
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for l in Language::ALL {
                            ui.selectable_value(&mut f.lang, l, l.label());
                        }
                    });
                if f.lang != before {
                    f.checked = None;
                    f.job = None;
                    f.symbols = None;
                }
                let (line, col) = line_col(&f.text, f.sel.0);
                ui.weak(format!("Line {line}, Col {col}"));
            }
        });
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        let mut close = None;
        let mut doc = None;
        egui::ScrollArea::horizontal()
            .id_salt("scripts tabs")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, f) in self.files.iter().enumerate() {
                        let label = format!("{}{}", f.name, if f.dirty { " •" } else { "" });
                        let r = ui.selectable_label(i == self.active, label).on_hover_text(
                            f.path
                                .as_ref()
                                .map_or_else(|| "Not saved".into(), |p| p.display().to_string()),
                        );
                        if r.clicked() {
                            self.active = i;
                        }
                        if r.middle_clicked() {
                            close = Some(f.id);
                        }
                        // Legacy 5.5's tab menu (menu -516).
                        r.context_menu(|ui| {
                            if let Some(c) = self.doc_items(ui, f.id, false) {
                                doc = Some(c);
                            }
                        });
                        if ui.small_button("×").on_hover_text("Close").clicked() {
                            close = Some(f.id);
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        if let Some(id) = close {
            self.close(id, false);
        }
        if let Some(c) = doc {
            self.doc_cmd(c);
        }
        ui.separator();
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("scripts recent")
            .resizable(true)
            .default_size(ui.available_height() * 0.4)
            .min_size(60.0)
            .show(ui, |ui| {
                ui.strong("Recent Files");
                ui.add(
                    egui::TextEdit::singleline(&mut self.recent_filter)
                        .hint_text("Filter")
                        .desired_width(f32::INFINITY),
                );
                let f = self.recent_filter.to_lowercase();
                let mut open = None;
                let mut remove = None;
                egui::ScrollArea::vertical()
                    .id_salt("scripts recent list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for p in &self.recent {
                            let name = p.file_name().map_or_else(
                                || p.display().to_string(),
                                |n| n.to_string_lossy().into(),
                            );
                            if !f.is_empty() && !name.to_lowercase().contains(&f) {
                                continue;
                            }
                            let r = ui
                                .selectable_label(false, &name)
                                .on_hover_text(p.display().to_string());
                            if r.clicked() {
                                open = Some(p.clone());
                            }
                            r.context_menu(|ui| {
                                if ui.button("Remove from List").clicked() {
                                    remove = Some(p.clone());
                                    ui.close();
                                }
                            });
                        }
                    });
                if let Some(p) = open {
                    if p.is_file() {
                        self.open(&p);
                    } else {
                        self.acts
                            .push(Act::Status(format!("{} no longer exists.", p.display())));
                        self.recent.retain(|r| *r != p);
                    }
                }
                if let Some(p) = remove {
                    self.recent.retain(|r| *r != p);
                }
            });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                let md = self
                    .files
                    .get(self.active)
                    .is_some_and(|f| f.lang == Language::Markdown);
                ui.strong(if md { "Headings" } else { "Methods" });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.alphabetical { "A–Z" } else { "1–9" };
                    let tip = if self.alphabetical {
                        "Alphabetical order (click for file order)"
                    } else {
                        "File order (click for alphabetical order)"
                    };
                    if ui.small_button(label).on_hover_text(tip).clicked() {
                        self.alphabetical = !self.alphabetical;
                    }
                });
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.methods_filter)
                    .hint_text("Filter")
                    .desired_width(f32::INFINITY),
            );
            let alpha = self.alphabetical;
            let filter = self.methods_filter.to_lowercase();
            let Some(f) = self.files.get_mut(self.active) else {
                return;
            };
            let mut list: Vec<(String, usize, usize)> = f
                .symbols()
                .iter()
                .filter(|s| filter.is_empty() || s.name.to_lowercase().contains(&filter))
                .map(|s| (s.label(), s.start, s.end))
                .collect();
            if alpha {
                list.sort_by_key(|(l, _, _)| l.trim_start().to_lowercase());
            }
            let mut go = None;
            egui::ScrollArea::vertical()
                .id_salt("scripts methods list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if list.is_empty() {
                        ui.weak("None");
                    }
                    for (label, a, b) in &list {
                        let label = if alpha { label.trim_start() } else { label };
                        if ui.selectable_label(false, label).clicked() {
                            go = Some((*a, *b));
                        }
                    }
                });
            if let Some((a, b)) = go {
                let (a, b) = (f.char_of(a), f.char_of(b));
                f.go(a, b);
            }
        });
    }

    fn main(&mut self, ui: &mut egui::Ui) {
        self.focused = false;
        if self.files.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.weak("No scripts open.");
                ui.weak("New ▾ or Open… above, or double-click a script in the Files panel.");
            });
            return;
        }
        let i = self.active;
        self.find_bar(ui);
        self.goto_bar(ui);
        // Live checking, half a second after typing stops.
        {
            let f = &mut self.files[i];
            if f.lang.is_checked() {
                let h = hash(&f.text);
                if f.checked != Some(h) {
                    let wait = Duration::from_millis(500);
                    if f.edited.elapsed() >= wait || f.checked.is_none() {
                        f.check_now();
                    } else {
                        ui.ctx().request_repaint_after(wait);
                    }
                }
            } else {
                f.diags.clear();
            }
        }
        // The errors list.
        let mut go = None;
        if !self.files[i].diags.is_empty() {
            egui::Panel::bottom("scripts problems")
                .resizable(true)
                .default_size(80.0)
                .min_size(36.0)
                .show(ui, |ui| {
                    let f = &self.files[i];
                    ui.strong(format!("{} problem(s)", f.diags.len()));
                    egui::ScrollArea::vertical()
                        .id_salt("scripts problems list")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for d in &f.diags {
                                let colour = if d.error {
                                    crate::theme::Palette::current().error
                                } else {
                                    crate::theme::Palette::current().warning
                                };
                                let text = egui::RichText::new(format!(
                                    "Line {}: {}",
                                    d.start.line + 1,
                                    d.message
                                ))
                                .color(colour);
                                if ui.selectable_label(false, text).clicked() {
                                    go = Some((d.start, d.end));
                                }
                            }
                        });
                });
        }
        if let Some((a, b)) = go {
            let f = &mut self.files[i];
            let (a, b) = (
                f.char_of(ide_lsp::byte_of(&f.text, a)),
                f.char_of(ide_lsp::byte_of(&f.text, b)),
            );
            f.go(a, b);
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            self.focused = editor(ui, &mut self.files[i], self.view);
        });
        // The right-click menu's Run Script, as the toolbar's.
        let f = &mut self.files[i];
        if std::mem::take(&mut f.help) {
            self.acts.push(Act::Help);
        }
        if std::mem::take(&mut f.run) {
            self.acts
                .push(Act::RunJsfl(f.name.clone(), f.text.clone(), f.path.clone()));
        }
        if self.focused {
            self.editor_keys(ui);
        }
    }

    /// Auto Format on file `i` (an ActionScript one): Preferences ▸ Auto Format, only when the
    /// code stays the same.
    fn auto_format(&mut self, i: usize) {
        let Some(f) = self.files.get_mut(i) else {
            return;
        };
        let as3 = f.lang == Language::As3;
        let t = ide_command::script_text::auto_format_with(
            &f.text,
            &crate::prefs::behavior().format,
            as3,
        );
        if !ide_command::script_text::same_code(&f.text, &t)
            || !ide_publish::still_compiles(as3, &f.text, &t)
        {
            self.acts.push(Act::Status(crate::NOT_FORMATTED.into()));
        } else if t != f.text {
            f.text = t;
            f.edited = Instant::now();
            f.dirty = hash(&f.text) != f.saved;
            f.set_sel = Some((0, 0));
        }
    }

    /// Check Syntax on file `i` (an ActionScript or JSFL one), its result in the status bar.
    fn check_syntax(&mut self, i: usize) {
        let Some(f) = self.files.get_mut(i).filter(|f| f.lang.is_checked()) else {
            return;
        };
        f.check_now();
        let n = f.diags.len();
        self.acts.push(Act::Status(if n == 0 {
            "This script contains no errors.".into()
        } else {
            format!("This script contains {n} error(s).")
        }));
    }

    /// The editor's own shortcuts while it has the focus: Keyboard Shortcuts' Script Edit Commands
    /// in the set in use (legacy 5.5's keys).
    fn editor_keys(&mut self, ui: &mut egui::Ui) {
        let take = |id: &str| ui.input_mut(|i| crate::shortcuts::take(i, id));
        let i = self.active;
        if take("Script Edit ▸ Tools ▸ Auto Format") {
            self.auto_format(i);
        }
        if take("Script Edit ▸ Tools ▸ Check Syntax") {
            self.check_syntax(i);
        }
        let v = &mut self.view;
        if take("Script Edit ▸ View ▸ Hidden Characters") {
            v.hidden_chars = !v.hidden_chars;
        }
        if take("Script Edit ▸ View ▸ Line Numbers") {
            v.no_numbers = !v.no_numbers;
        }
        if take("Script Edit ▸ View ▸ Word Wrap") {
            v.wrap = !v.wrap;
        }
        if take("Script Edit ▸ File ▸ Save As…") {
            self.save_as(i);
        }
        if take("Script Edit ▸ File ▸ Save") {
            self.save(i);
        }
        if take("Script Edit ▸ Edit ▸ Find and Replace…") {
            let f = self.find.get_or_insert_with(Find::default);
            // The selection is what to find.
            if let Some(s) = self.files.get(i) {
                let (a, b) = (s.sel.0.min(s.sel.1), s.sel.0.max(s.sel.1));
                if b > a {
                    let t: String = s.text.chars().skip(a).take(b - a).collect();
                    if !t.contains('\n') {
                        f.what = t;
                    }
                }
            }
        }
        if take("Script Edit ▸ Edit ▸ Find Again")
            && let Some(find) = self.find.as_mut().filter(|f| !f.what.is_empty())
            && let Some(f) = self.files.get_mut(i)
        {
            let (_, hit, note) = find_next(&f.text, f.sel, find, false);
            find.note = note;
            if let Some((a, b)) = hit {
                f.go(a, b);
                f.sel = (a, b);
            }
        }
        if take("Script Edit ▸ Edit ▸ Go to Line…") {
            self.goto_line = Some(String::new());
        }
        if take("Script Edit ▸ Control ▸ Test Movie ▸ Test") {
            self.acts.push(Act::TestMovie);
        }
        if take("Script Edit ▸ File ▸ Close")
            && let Some(f) = self.files.get(i)
        {
            let id = f.id;
            self.close(id, false);
        }
    }

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let Some(find) = &mut self.find else { return };
        let f = &mut self.files[self.active];
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Find:");
            let r = ui.add(egui::TextEdit::singleline(&mut find.what).desired_width(140.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.label("Replace:");
            ui.add(egui::TextEdit::singleline(&mut find.with).desired_width(120.0));
            ui.checkbox(&mut find.match_case, "Match case");
            let run = |replace: bool, f: &mut ScriptFile, find: &mut Find| {
                if find.what.is_empty() {
                    return;
                }
                let (text, hit, note) = find_next(&f.text, f.sel, find, replace);
                if text != f.text {
                    f.text = text;
                    f.edited = Instant::now();
                    f.dirty = hash(&f.text) != f.saved;
                }
                find.note = note;
                if let Some((a, b)) = hit {
                    f.go(a, b);
                    f.sel = (a, b);
                }
            };
            if ui.button("Next").clicked() || enter {
                run(false, f, find);
                if enter {
                    r.request_focus();
                }
            }
            if ui.button("Replace").clicked() {
                run(true, f, find);
            }
            if ui.button("Replace All").clicked() && !find.what.is_empty() {
                let (text, n) = replace_all(&f.text, &find.what, &find.with, find.match_case);
                if n > 0 {
                    f.text = text;
                    f.edited = Instant::now();
                    f.dirty = hash(&f.text) != f.saved;
                }
                find.note = format!("{n} replaced.");
            }
            if !find.note.is_empty() {
                ui.weak(&find.note);
            }
            if ui.small_button("×").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        });
        if close {
            self.find = None;
        }
    }

    fn goto_bar(&mut self, ui: &mut egui::Ui) {
        let Some(line) = &mut self.goto_line else {
            return;
        };
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Go to line:");
            let r = ui.add(egui::TextEdit::singleline(line).desired_width(60.0));
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Go").clicked() || enter)
                && let Ok(n) = line.trim().parse::<usize>()
            {
                let f = &mut self.files[self.active];
                let b = ide_lsp::byte_of(
                    &f.text,
                    ide_lsp::Pos {
                        line: n.saturating_sub(1) as u32,
                        col: 0,
                    },
                );
                let c = f.char_of(b);
                f.go(c, c);
                done = true;
            }
            if ui.small_button("×").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = true;
            }
        });
        if done {
            self.goto_line = None;
        }
    }

    /// The dialogs (drawn every frame, so they stay up when the tab is hidden).
    pub fn dialogs(&mut self, ctx: &egui::Context) -> Vec<Act> {
        self.focus(ctx.input(|i| i.focused));
        // Reload modified files ▸ Prompt: one file at a time.
        if self.dialog.is_none() && !self.reload_ask.is_empty() {
            let id = self.reload_ask.remove(0);
            if self.files.iter().any(|f| f.id == id) {
                self.dialog = Some(Dialog::Reload(id));
            }
        }
        if let Some(d) = self.dialog.take() {
            let mut keep = true;
            let id = egui::Id::new("scripts-panel-dialog");
            ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
            let title = match &d {
                Dialog::ConfirmQuit | Dialog::ConfirmClose(_) => "Unsaved Changes",
                Dialog::Message(_) | Dialog::Reload(_) => "Scripts",
                Dialog::Revert(_) => "Revert",
            };
            egui::Window::new(title)
                .id(id)
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show_modal(ctx, |ui| keep = self.dialog_body(ui, &d));
            if keep && self.dialog.is_none() {
                self.dialog = Some(d);
            }
        }
        std::mem::take(&mut self.acts)
    }

    /// `false` when the dialog is done.
    fn dialog_body(&mut self, ui: &mut egui::Ui, d: &Dialog) -> bool {
        match d {
            Dialog::Message(t) => {
                ui.label(t.as_str());
                !ui.button("OK").only_clicked()
            }
            // Legacy 5.5's words, No then Yes.
            Dialog::Reload(id) => {
                let path = self
                    .files
                    .iter()
                    .find(|f| f.id == *id)
                    .and_then(|f| f.path.clone())
                    .unwrap_or_default();
                ui.label(path.display().to_string());
                ui.add_space(6.0);
                ui.label(RELOAD_PROMPT);
                let mut keep = true;
                ui.horizontal(|ui| {
                    if ui.button("No").cancel_clicked() {
                        keep = false;
                    }
                    if ui.button("Yes").ok_clicked() {
                        keep = false;
                        self.reload(*id);
                    }
                });
                keep
            }
            Dialog::ConfirmClose(id) => {
                let name = self
                    .files
                    .iter()
                    .find(|f| f.id == *id)
                    .map_or_else(String::new, |f| f.name.clone());
                ui.label(format!("Save changes to \"{name}\" before closing?"));
                let mut keep = true;
                ui.horizontal(|ui| {
                    if ui.button("Save").ok_clicked() {
                        keep = false;
                        if let Some(i) = self.files.iter().position(|f| f.id == *id)
                            && self.save(i)
                        {
                            self.close(*id, true);
                            self.next_close();
                        } else {
                            // Untitled: Save As asks where; Close All stops there.
                            self.closing.clear();
                        }
                    }
                    if ui.button("Don't Save").clicked() {
                        keep = false;
                        self.close(*id, true);
                        self.next_close();
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        keep = false;
                        self.closing.clear();
                    }
                });
                keep
            }
            // File ▸ Revert's words, as for documents.
            Dialog::Revert(id) => {
                let name = self
                    .files
                    .iter()
                    .find(|f| f.id == *id)
                    .map_or_else(String::new, |f| f.name.clone());
                ui.set_max_width(380.0);
                ui.label(
                    egui::RichText::new(format!(
                        "Do you want to revert to the most recently saved revision of the \
                         document “{name}”?"
                    ))
                    .strong(),
                );
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Your current changes will be lost.").small());
                ui.add_space(10.0);
                let mut keep = true;
                ui.horizontal(|ui| {
                    if ui.button("Cancel").cancel_clicked() {
                        keep = false;
                    }
                    if ui.button("Revert").ok_clicked() {
                        keep = false;
                        self.reload(*id);
                    }
                });
                keep
            }
            Dialog::ConfirmQuit => {
                let names: Vec<String> = self
                    .files
                    .iter()
                    .filter(|f| f.dirty)
                    .map(|f| f.name.clone())
                    .collect();
                ui.label("These scripts have unsaved changes:");
                for n in &names {
                    ui.label(format!("  {n}"));
                }
                let mut keep = true;
                ui.horizontal(|ui| {
                    if ui.button("Save All").ok_clicked() {
                        keep = false;
                        for i in 0..self.files.len() {
                            if self.files[i].dirty && self.files[i].path.is_some() {
                                self.save(i);
                            }
                        }
                        // An untitled one: Save As, then on.
                        if let Some(i) = self.files.iter().position(|f| f.dirty) {
                            self.active = i;
                            self.save(i);
                        } else {
                            self.continue_quit();
                        }
                    }
                    if ui.button("Don't Save").clicked() {
                        keep = false;
                        self.quitting = false;
                        self.acts.push(Act::Quit);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        keep = false;
                        self.quitting = false;
                    }
                });
                keep
            }
        }
    }
}

/// Line and column (1-based) of character `at`.
fn line_col(text: &str, at: usize) -> (usize, usize) {
    let b = byte_of(text, at);
    let before = &text[..b];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, col)
}

/// Markdown colouring: headings, code (fenced and `inline`), list marks, links.
fn markdown_job(text: &str, font: egui::FontId) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let fmt = |c: egui::Color32| egui::TextFormat::simple(font.clone(), c);
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            job.append(line, 0.0, fmt(code_color::comment()));
            continue;
        }
        if fenced {
            job.append(line, 0.0, fmt(code_color::string()));
            continue;
        }
        if t.starts_with('#') {
            job.append(line, 0.0, fmt(code_color::keyword()));
            continue;
        }
        let ind = line.len() - t.len();
        let mark = ["- ", "* ", "+ ", "> "]
            .iter()
            .find(|m| t.starts_with(**m))
            .map(|m| m.len())
            .or_else(|| {
                let d = t.chars().take_while(char::is_ascii_digit).count();
                (d > 0 && t[d..].starts_with(". ")).then_some(d + 2)
            });
        let mut rest = line;
        if let Some(m) = mark {
            job.append(&line[..ind + m], 0.0, fmt(code_color::identifier()));
            rest = &line[ind + m..];
        }
        // Inline code and links.
        let mut at = 0;
        let b = rest.as_bytes();
        let mut plain = 0;
        while at < b.len() {
            if b[at] == b'`'
                && let Some(n) = rest[at + 1..].find('`')
            {
                job.append(&rest[plain..at], 0.0, fmt(code_color::plain()));
                let end = at + 1 + n + 1;
                job.append(&rest[at..end], 0.0, fmt(code_color::string()));
                at = end;
                plain = end;
            } else if b[at] == b'['
                && let Some(close) = rest[at..].find("](")
                && let Some(n) = rest[at + close..].find(')')
            {
                job.append(&rest[plain..at], 0.0, fmt(code_color::plain()));
                let end = at + close + n + 1;
                job.append(&rest[at..end], 0.0, fmt(code_color::identifier()));
                at = end;
                plain = end;
            } else {
                at += rest[at..].chars().next().map_or(1, char::len_utf8);
            }
        }
        job.append(&rest[plain..], 0.0, fmt(code_color::plain()));
    }
    job
}

/// The text editor of open file `file`.
fn editor_id(file: u64) -> egui::Id {
    egui::Id::new(("scripts editor", file))
}

/// The text editor for `f`; whether it has the keyboard focus.
fn editor(ui: &mut egui::Ui, f: &mut ScriptFile, view: View) -> bool {
    use crate::actions::{FoldView, Shown};
    let prefs = crate::prefs::behavior().script;
    let font = prefs.font();
    let id = editor_id(f.id);
    // Collapsed regions made on other text (the file changed under them) are gone.
    if !f.folds.is_empty() && f.fold_text != f.text {
        f.folds.clear();
    }
    if !f.collapsible() {
        f.folds.clear();
    }
    // Typing `.` or `(` brings a hint up: Preferences ▸ ActionScript's Code hints.
    let typed_hints = prefs.code_hints && f.hint_as3().is_some();
    if f.hint_as3().is_none() {
        f.hint = None;
        f.want_hint = false;
    }
    let fview = FoldView::new(&f.text, &f.folds);
    let mut shown = fview.text.clone();
    let labels = fview.labels.clone();
    let shown_len = fview.text.len();
    let label_bg = crate::theme::gray(0xb4);
    if let Some((a, b)) = f.set_sel.take() {
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(fview.to_view(a)),
                egui::text::CCursor::new(fview.to_view(b)),
            )));
        state.store(ui.ctx(), id);
        ui.ctx().memory_mut(|m| m.request_focus(id));
        f.sel = (a, b);
    }
    // The layout, made again only when the text or language changes.
    let h = hash(&f.text) ^ f.lang as u64;
    if f.job.as_ref().is_none_or(|(k, _)| *k != h) {
        f.job = Some((h, code_or_plain(&f.text, f.lang, &font)));
    }
    let mut job = if f.folds.is_empty() {
        f.job.as_ref().map(|(_, j)| j.clone()).unwrap_or_default()
    } else {
        code_or_plain(&shown, f.lang, &font)
    };
    let lines = f.text.matches('\n').count() + 1;
    let folds_w = if f.folds.is_empty() { 0.0 } else { 12.0 };
    let numbers_w = if view.no_numbers {
        2.0 + folds_w
    } else {
        lines.to_string().len() as f32 * font.size * 0.61 + 10.0 + folds_w
    };
    let error_lines: std::collections::HashSet<u32> =
        f.diags.iter().map(|d| d.start.line).collect();
    // The text before a key, for Preferences ▸ ActionScript's Automatic indentation and close
    // brace.
    let before =
        (prefs.auto_indent && ui.memory(|m| m.has_focus(id)) && crate::actions::typing(ui))
            .then(|| f.text.clone());
    // A typed hint whose delay has run out.
    let now = ui.input(|i| i.time);
    if let Some(t) = f.hint_at {
        if now >= t {
            f.hint_at = None;
            f.want_hint = true;
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(t - now));
        }
    }
    let mut focused = false;
    let mut cmd = None;
    let mut accept = false;
    let mut esc_insert = None;
    // Legacy 5.5's keys in a script window.
    if ui.memory(|m| m.has_focus(id)) {
        use crate::actions::Fold;
        use egui::{Key, Modifiers};
        let key = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        // The Control key itself (Show Code Hint is Control+Space on the Mac too).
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
        // Keyboard Shortcuts' Script Edit Commands, in the set in use.
        let take = |id: &str| ui.input_mut(|i| crate::shortcuts::take(i, id));
        if f.hint_as3().is_some() && take("Script Edit ▸ Tools ▸ Show Code Hint") {
            f.want_hint = true;
        }
        use crate::actions::CodeMenu;
        let edits = [
            ("Script Edit ▸ Edit ▸ Balance Braces", Code::Balance),
            ("Script Edit ▸ Edit ▸ Indent Code", Code::Indent(true)),
            ("Script Edit ▸ Edit ▸ Outdent Code", Code::Indent(false)),
            (
                "Script Edit ▸ Edit ▸ Apply /* */ Comment",
                Code::Menu(CodeMenu::BlockComment),
            ),
            (
                "Script Edit ▸ Edit ▸ Apply // Comment",
                Code::Menu(CodeMenu::LineComment),
            ),
            (
                "Script Edit ▸ Edit ▸ Remove Comment",
                Code::Menu(CodeMenu::RemoveComment),
            ),
        ];
        for (id, c) in edits {
            if take(id) {
                cmd = Some(c);
            }
        }
        // Code Collapse, where the file has it (ActionScript, JSFL).
        if f.collapsible() {
            let folds = [
                (
                    "Script Edit ▸ Edit ▸ Code Collapse ▸ Collapse Between Braces",
                    Code::Collapse(Fold::Braces),
                ),
                (
                    "Script Edit ▸ Edit ▸ Code Collapse ▸ Collapse Selection",
                    Code::Collapse(Fold::Selection),
                ),
                (
                    "Script Edit ▸ Edit ▸ Code Collapse ▸ Collapse Outside Selection",
                    Code::Collapse(Fold::Outside),
                ),
                (
                    "Script Edit ▸ Edit ▸ Code Collapse ▸ Expand Selection",
                    Code::Expand(false),
                ),
                (
                    "Script Edit ▸ Edit ▸ Code Collapse ▸ Expand All",
                    Code::Expand(true),
                ),
            ];
            for (id, c) in folds {
                if take(id) {
                    cmd = Some(c);
                }
            }
        }
        let typed = crate::actions::typed_part(&f.hint, &f.text, f.sel.0);
        match &mut f.hint {
            Some(Shown::Members { list, sel, .. }) => {
                let n = crate::actions::narrowed(list, &typed).len();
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
                let n = sigs.len().max(1);
                if ctrl(Key::ArrowRight) {
                    *which = (*which + 1) % n;
                }
                if ctrl(Key::ArrowLeft) {
                    *which = (*which + n - 1) % n;
                }
            }
            None => {}
        }
        if f.hint.is_some() && key(Modifiers::NONE, Key::Escape) {
            f.hint = None;
        } else if let Some(as3) = f.hint_as3() {
            // Esc, then an entry's two letters, inserts it (Esc G P: gotoAndPlay();), as in
            // the Actions panel.
            if key(Modifiers::NONE, Key::Escape) {
                f.esc_typed = Some(String::new());
            } else if let Some(typed) = &mut f.esc_typed {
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
                    f.esc_typed = None;
                    if let Some(n) = crate::actions_toolbox::by_quickey(as3, &code) {
                        esc_insert = Some(crate::actions_toolbox::insertion(
                            n.text.as_deref().unwrap_or(""),
                        ));
                    }
                } else if other {
                    f.esc_typed = None;
                }
            }
        }
    }
    if let Some((t, c)) = esc_insert {
        f.insert(&t, c);
    }
    if accept {
        accept_member(f);
    }
    if !f.pending.is_empty() || f.paste {
        ui.ctx().memory_mut(|m| m.request_focus(id));
        if std::mem::take(&mut f.paste) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        let ev = std::mem::take(&mut f.pending);
        ui.input_mut(|i| i.events.extend(ev));
    }
    let scroll_to = std::mem::take(&mut f.scroll_to);
    let lang = f.lang;
    egui::Frame::new()
        .fill(prefs.color(1, crate::theme::Palette::current().field))
        .show(ui, |ui| {
            let scroll = if view.wrap {
                egui::ScrollArea::vertical()
            } else {
                egui::ScrollArea::both()
            };
            scroll
                .id_salt(("scripts code", f.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let (gutter, _) = ui
                            .allocate_exact_size(egui::vec2(numbers_w, 1.0), egui::Sense::hover());
                        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, w: f32| {
                            // The cached job is for the text as it was; typing changes it,
                            // so lay out the new text afresh then.
                            let s = text.as_str();
                            if job.text != s {
                                job = code_or_plain(s, lang, &font);
                            }
                            let mut j = job.clone();
                            // The collapsed regions' labels where they are (not while a key
                            // changes the text this frame).
                            if s.len() == shown_len {
                                crate::actions::mark_labels(&mut j, &labels, label_bg);
                            }
                            j.wrap.max_width = if view.wrap { w } else { f32::INFINITY };
                            ui.fonts_mut(|fo| fo.layout_job(j))
                        };
                        crate::prefs::yen_to_backslash(ui, id, prefs.yen_backslash);
                        let avail = ui.available_size();
                        let was = crate::actions::kept_selection(ui, id);
                        let mut out = egui::TextEdit::multiline(&mut shown)
                            .id(id)
                            .code_editor()
                            .layouter(&mut layouter)
                            .frame(egui::Frame::NONE)
                            .min_size(avail)
                            .desired_width(f32::INFINITY)
                            .show(ui);
                        crate::actions::keep_selection(ui, &mut out, was);
                        crate::actions::keep_escape(ui, id);
                        if shown != fview.text {
                            crate::actions::view_edit(&mut f.text, &mut f.folds, &fview, &shown);
                            f.fold_text = f.text.clone();
                        }
                        // The view as it is now, for the cursor, the errors and the gutter.
                        let vmap = FoldView::new(&f.text, &f.folds);
                        focused = out.response.has_focus();
                        if let Some(r) = out.cursor_range {
                            f.sel = (
                                vmap.to_full(r.primary.index.0, true),
                                vmap.to_full(r.secondary.index.0, true),
                            );
                        }
                        if view.hidden_chars {
                            crate::actions::hidden_characters(ui, &out);
                        }
                        // The right-click menu (legacy 5.5's menu 47).
                        let has_sel = f.sel.0 != f.sel.1;
                        let collapse = f.collapsible();
                        out.response.context_menu(|ui| {
                            let run = lang == Language::Jsfl;
                            let undo = crate::actions::undo_state(&out.state, &shown);
                            match crate::actions::code_menu(ui, has_sel, collapse, undo, run) {
                                Some(crate::actions::CodeMenu::RunScript) => f.run = true,
                                Some(crate::actions::CodeMenu::Help) => f.help = true,
                                Some(c) => cmd = Some(Code::Menu(c)),
                                None => {}
                            }
                        });
                        // Automatic indentation and close brace, as the Actions panel.
                        if out.response.changed() {
                            f.edited = Instant::now();
                            if let Some(b) = &before
                                && let Some((t, at)) = ide_command::script_text::after_typing(
                                    b,
                                    &f.text,
                                    f.sel.0,
                                    true,
                                    prefs.close_brace,
                                )
                            {
                                f.text = t;
                                f.set_sel = Some((at, at));
                                if !f.folds.is_empty() {
                                    f.fold_text = f.text.clone();
                                }
                            }
                            f.dirty = hash(&f.text) != f.saved;
                            // Typing `.` or `(` brings a hint up (with Preferences ▸
                            // ActionScript's Code hints, after its delay), `)` closes a
                            // call's.
                            let at = f.sel.0;
                            match f.text.chars().nth(at.wrapping_sub(1)) {
                                Some('.' | '(') if at > 0 && typed_hints => {
                                    if prefs.hint_delay > 0.0 {
                                        f.hint_at = Some(now + f64::from(prefs.hint_delay));
                                    } else {
                                        f.want_hint = true;
                                    }
                                }
                                Some(')') if matches!(f.hint, Some(Shown::Call { .. })) => {
                                    f.hint = None
                                }
                                _ => {}
                            }
                        }
                        if let Some(as3) = f.hint_as3()
                            && f.set_sel.is_none()
                        {
                            let hints = crate::code_hints::hints(as3);
                            crate::actions::update_hint(
                                &mut f.hint,
                                &mut f.want_hint,
                                &hints,
                                &f.text,
                                f.sel.0,
                            );
                        }
                        if out.response.lost_focus() {
                            f.hint = None;
                        }
                        if let Some(h) = &f.hint {
                            let at = egui::text::CCursor::new(vmap.to_view(f.sel.0));
                            let r = out.galley.pos_from_cursor(at);
                            let pos = out.galley_pos + egui::vec2(r.min.x, r.max.y + 2.0);
                            let typed = crate::actions::typed_part(&f.hint, &f.text, f.sel.0);
                            if let Some(i) = crate::actions::hint_popup(ui, h, &typed, pos) {
                                if let Some(Shown::Members { sel, .. }) = &mut f.hint {
                                    *sel = i;
                                }
                                accept_member(f);
                            }
                        }
                        let painter = ui.painter();
                        let galley = &out.galley;
                        // Errors: underlined (those inside a collapsed region at its label).
                        for d in &f.diags {
                            let a = vmap.to_view(char_at(&f.text, d.start));
                            let b = vmap.to_view(char_at(&f.text, d.end)).max(a + 1);
                            let ra = galley.pos_from_cursor(egui::text::CCursor::new(a));
                            let rb = galley.pos_from_cursor(egui::text::CCursor::new(b));
                            let y = out.galley_pos.y + ra.max.y;
                            let x1 = out.galley_pos.x + ra.min.x;
                            let x2 = if (rb.min.y - ra.min.y).abs() < 1.0 {
                                out.galley_pos.x + rb.min.x
                            } else {
                                x1 + 8.0
                            };
                            let colour = if d.error {
                                crate::theme::Palette::current().error
                            } else {
                                crate::theme::Palette::current().warning
                            };
                            wavy(painter, x1, x2.max(x1 + 4.0), y, colour);
                        }
                        // Line numbers: each shown line's in the file (collapsed lines left out, as
                        // legacy 5.5 numbers them).
                        let line_h = ui.fonts_mut(|fo| fo.row_height(&font));
                        let starts: Vec<usize> = std::iter::once(0)
                            .chain(
                                f.text
                                    .chars()
                                    .enumerate()
                                    .filter(|(_, c)| *c == '\n')
                                    .map(|(i, _)| i + 1),
                            )
                            .collect();
                        let mut first = true;
                        let mut at = 0;
                        for r in &galley.rows {
                            if first && !view.no_numbers {
                                let full = vmap.to_full(at, false);
                                let n = starts.partition_point(|&s| s <= full);
                                let y = out.galley_pos.y + r.pos.y + line_h / 2.0;
                                let colour = if error_lines.contains(&(n as u32 - 1)) {
                                    crate::theme::Palette::current().error
                                } else {
                                    crate::theme::gray(0x80)
                                };
                                painter.text(
                                    egui::pos2(gutter.right() - 6.0 - folds_w, y),
                                    egui::Align2::RIGHT_CENTER,
                                    n.to_string(),
                                    font.clone(),
                                    colour,
                                );
                            }
                            at += r.char_count_including_newline().0;
                            first = r.ends_with_newline;
                        }
                        let place = (gutter.right() - folds_w / 2.0, out.galley_pos);
                        let size = (folds_w, line_h);
                        if let Some(k) =
                            crate::actions::fold_marks(ui, id, place, galley, &vmap, size)
                        {
                            f.folds.remove(k);
                        }
                        if scroll_to {
                            let c = egui::text::CCursor::new(vmap.to_view(f.sel.0));
                            let r = galley.pos_from_cursor(c);
                            let r = r.translate(out.galley_pos.to_vec2()).expand(line_h);
                            ui.scroll_to_rect(r, Some(egui::Align::Center));
                        }
                    });
                });
        });
    if let Some(c) = cmd {
        code_command(f, c);
    }
    focused
}

/// The Add menu's entries under `n` (a folder is a submenu); the one picked.
fn add_menu(
    ui: &mut egui::Ui,
    n: &'static crate::actions_toolbox::Node,
    esc_keys: bool,
) -> Option<&'static crate::actions_toolbox::Node> {
    let mut out = None;
    if n.text.is_some() {
        let mut b = egui::Button::new(&n.name);
        if esc_keys && let Some(q) = &n.quickey {
            b = b.shortcut_text(format!("Esc+{q}"));
        }
        if ui.add(b).on_hover_text(&n.tip).clicked() {
            out = Some(n);
            ui.close();
        }
    } else {
        ui.menu_button(&n.name, |ui| {
            // Long lists (Global Functions, the classes) scroll.
            egui::ScrollArea::vertical()
                .max_height(ui.ctx().content_rect().height() * 0.6)
                .show(ui, |ui| {
                    for c in &n.children {
                        if let Some(c) = add_menu(ui, c, esc_keys) {
                            out = Some(c);
                        }
                    }
                });
        });
    }
    out
}

/// The member menu's choice typed in place of what was typed of it; a method's `(` too,
/// which brings up its syntax.
fn accept_member(f: &mut ScriptFile) {
    let Some((from, text, method)) = crate::actions::accepted(&mut f.hint, &f.text, f.sel.0) else {
        return;
    };
    f.want_hint |= method;
    let to = f.sel.0.max(from);
    let (bs, be) = (byte_of(&f.text, from), byte_of(&f.text, to));
    f.text.replace_range(bs..be, &text);
    let at = from + text.chars().count();
    f.set_sel = Some((at, at));
    f.edited = Instant::now();
    f.dirty = hash(&f.text) != f.saved;
    if !f.folds.is_empty() {
        f.fold_text = f.text.clone();
    }
}

/// The editing commands in the Scripts panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    /// Balance Braces (⌘').
    Balance,
    /// Indent Code (⌘], true) / Outdent Code (⌘[).
    Indent(bool),
    Menu(crate::actions::CodeMenu),
    /// Code Collapse: between braces (⇧⌘'), the selection (⇧⌘C), outside it (⌥⌘C).
    Collapse(crate::actions::Fold),
    /// Expand Selection (⇧⌘X), Expand All (⌥⌘X).
    Expand(bool),
}

/// `c` on `f`'s text and selection, as the Actions panel does it.
fn code_command(f: &mut ScriptFile, c: Code) {
    use crate::actions::{CodeMenu, EditCmd, Fold, char_of};
    use ide_command::code_edit as ce;
    let (a, b) = (f.sel.0.min(f.sel.1), f.sel.0.max(f.sel.1));
    let (a, b) = (byte_of(&f.text, a), byte_of(&f.text, b));
    let c = match c {
        Code::Menu(CodeMenu::CollapseBraces) => Code::Collapse(Fold::Braces),
        Code::Menu(CodeMenu::CollapseSel) => Code::Collapse(Fold::Selection),
        Code::Menu(CodeMenu::CollapseOutside) => Code::Collapse(Fold::Outside),
        Code::Menu(CodeMenu::ExpandSel) => Code::Expand(false),
        Code::Menu(CodeMenu::ExpandAll) => Code::Expand(true),
        c => c,
    };
    let edited = match c {
        Code::Collapse(kind) => {
            if f.collapsible() {
                for r in crate::actions::fold_regions(&f.text, a, b, kind) {
                    if crate::actions::add_fold(&mut f.folds, r) {
                        f.fold_text = f.text.clone();
                    }
                }
            }
            None
        }
        Code::Expand(all) => {
            crate::actions::expand(&mut f.folds, f.sel, all);
            None
        }
        Code::Balance => {
            if let Some((a, b)) = ce::balance(&f.text, a, b) {
                f.set_sel = Some((char_of(&f.text, a), char_of(&f.text, b)));
            }
            None
        }
        Code::Indent(more) => Some(ce::indent(&f.text, a, b, more)),
        Code::Menu(CodeMenu::BlockComment) => Some(ce::block_comment(&f.text, a, b)),
        Code::Menu(CodeMenu::LineComment) => Some(ce::line_comment(&f.text, a, b)),
        Code::Menu(CodeMenu::RemoveComment) => Some(ce::remove_comment(&f.text, a, b)),
        Code::Menu(CodeMenu::Edit(EditCmd::SelectAll)) => {
            f.set_sel = Some((0, f.text.chars().count()));
            None
        }
        Code::Menu(CodeMenu::Edit(EditCmd::Paste)) => {
            f.paste = true;
            None
        }
        Code::Menu(CodeMenu::Edit(e)) => {
            f.pending.extend(crate::actions::edit_event(e));
            None
        }
        Code::Menu(_) => None,
    };
    if let Some((t, a, b)) = edited {
        f.set_sel = Some((char_of(&t, a), char_of(&t, b)));
        if t != f.text {
            f.text = t;
            f.edited = Instant::now();
            f.dirty = hash(&f.text) != f.saved;
        }
    }
}

/// The character index of `p` in `text`.
fn char_at(text: &str, p: ide_lsp::Pos) -> usize {
    let b = ide_lsp::byte_of(text, p);
    text[..b].chars().count()
}

/// A layout for text that changed since the cached job: coloured.
fn code_or_plain(s: &str, lang: Language, font: &egui::FontId) -> egui::text::LayoutJob {
    match lang {
        Language::Markdown => markdown_job(s, font.clone()),
        Language::Text => egui::text::LayoutJob::simple(
            s.to_owned(),
            font.clone(),
            code_color::plain(),
            f32::INFINITY,
        ),
        Language::As3 => code_color::job(s, code_color::words(true), font.clone()),
        Language::Avm1 | Language::Avm2 => code_color::asm_job(s, font.clone()),
        _ => code_color::job(s, code_color::words(false), font.clone()),
    }
}

/// A wavy underline from `x1` to `x2` at `y`.
fn wavy(p: &egui::Painter, x1: f32, x2: f32, y: f32, c: egui::Color32) {
    let mut pts = Vec::new();
    let mut x = x1;
    let mut up = false;
    while x <= x2 {
        pts.push(egui::pos2(x, if up { y - 1.5 } else { y + 0.5 }));
        x += 2.0;
        up = !up;
    }
    if pts.len() >= 2 {
        p.add(egui::Shape::line(pts, egui::Stroke::new(1.0, c)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel narrower than its toolbar keeps everything inside it: the toolbar wraps, and
    /// the code (lines longer than the panel) scrolls rather than widening it.
    #[test]
    fn narrow_panel_keeps_its_width() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::theme::ui_fonts(None));
        let mut p = ScriptsPanel::new(false);
        let long = format!("// {}\nx = 1;\n", "long comment ".repeat(30));
        p.new_file(Language::As2, Some("a.as"), "as", &long);
        p.find = Some(Find::default());
        for width in [380.0, 520.0, 850.0] {
            let mut used = egui::Rect::NOTHING;
            for _ in 0..3 {
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let rect =
                        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(width, 500.0));
                    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    p.show(&mut inner);
                    used = inner.min_rect();
                });
                out.textures_delta.clear();
            }
            assert!(used.max.x <= 10.0 + width + 0.5, "{width}: {used:?}");
        }
    }

    /// Balance Braces, Outdent Code and a // comment in a script file, with what legacy 5.5 selects
    /// after each.
    #[test]
    fn editing_commands() {
        let t = "if (a) {\n\tb(1);\n}\n";
        let mut f = ScriptFile::new(1, None, "Script-1".into(), t.into(), Language::As3);
        f.sel = (12, 12);
        code_command(&mut f, Code::Balance);
        assert_eq!(f.set_sel, Some((12, 13)));
        f.sel = (11, 11);
        code_command(&mut f, Code::Indent(false));
        assert_eq!(f.text, "if (a) {\nb(1);\n}\n");
        assert_eq!(f.set_sel, Some((9, 15)));
        assert!(f.dirty);
        f.sel = (0, 0);
        code_command(&mut f, Code::Menu(crate::actions::CodeMenu::LineComment));
        assert!(f.text.starts_with("//if"));
    }

    /// Code Collapse in a script file, as in the Actions panel: between braces, an edit
    /// beside the region moving it, Expand All; plain text has none.
    #[test]
    fn code_collapse() {
        use crate::actions::{Fold, FoldView};
        let t = "if (a) {\n\tb(1);\n}\nc();\n";
        let mut f = ScriptFile::new(1, None, "Script-1".into(), t.into(), Language::As3);
        f.sel = (9, 9);
        code_command(&mut f, Code::Collapse(Fold::Braces));
        assert_eq!(f.folds, [(8, 16)]);
        let v = FoldView::new(&f.text, &f.folds);
        assert_eq!(v.text.lines().count(), 2, "{}", v.text);
        // Typing at the start moves the region.
        let now = format!("x{}", v.text);
        crate::actions::view_edit(&mut f.text, &mut f.folds, &v, &now);
        assert_eq!(f.text, format!("x{t}"));
        assert_eq!(f.folds, [(9, 17)]);
        code_command(&mut f, Code::Expand(true));
        assert!(f.folds.is_empty());
        f.lang = Language::Text;
        code_command(&mut f, Code::Collapse(Fold::Selection));
        assert!(f.folds.is_empty());
    }

    /// Show Code Hint after `name.` in an ActionScript 3.0 file lists the class's members;
    /// Enter types the chosen one, a method with its `(` and then its syntax.
    #[test]
    fn code_hint_member() {
        let t = "var a:Array = [];\na.";
        let mut f = ScriptFile::new(1, None, "Script-1".into(), t.into(), Language::As3);
        let at = t.chars().count();
        f.sel = (at, at);
        f.want_hint = true;
        let hints = crate::code_hints::hints(true);
        crate::actions::update_hint(&mut f.hint, &mut f.want_hint, &hints, &f.text, at);
        let Some(crate::actions::Shown::Members { list, .. }) = &f.hint else {
            panic!("no member hint: {:?}", f.hint);
        };
        let k = list.iter().position(|m| m.name == "push").expect("push");
        if let Some(crate::actions::Shown::Members { sel, .. }) = &mut f.hint {
            *sel = k;
        }
        accept_member(&mut f);
        assert_eq!(f.text, "var a:Array = [];\na.push(");
        assert!(f.want_hint && f.dirty);
        let at = f.text.chars().count();
        assert_eq!(f.set_sel, Some((at, at)));
        crate::actions::update_hint(&mut f.hint, &mut f.want_hint, &hints, &f.text, at);
        assert!(
            matches!(f.hint, Some(crate::actions::Shown::Call { .. })),
            "{:?}",
            f.hint
        );
    }

    #[test]
    fn encodings_round_trip() {
        for (bytes, enc, crlf) in [
            (b"a\r\nb".to_vec(), Encoding::Utf8, true),
            (
                [&[0xEF, 0xBB, 0xBF][..], "é\n".as_bytes()].concat(),
                Encoding::Utf8Bom,
                false,
            ),
            (vec![0xFF, 0xFE, b'h', 0, b'i', 0], Encoding::Utf16Le, false),
            (vec![0xFE, 0xFF, 0, b'h'], Encoding::Utf16Be, false),
            (vec![b'c', 0xE9], Encoding::Latin1, false),
        ] {
            let (text, e, c) = decode(&bytes);
            assert_eq!((e, c), (enc, crlf), "{bytes:?}");
            assert!(!text.contains('\r'));
            assert_eq!(encode(&text, e, c), bytes);
        }
        assert_eq!(decode(&[b'c', 0xE9]).0, "cé");
    }

    /// Old Mac files (CR) open with LF, which alone is no change to save; saving writes LF.
    #[test]
    fn old_mac_line_endings() {
        let dir = std::env::temp_dir().join(format!("sc-scripts-cr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bytes, text, saved) in [
            ("a.jsfl", "a;\rb;\r\r", "a;\nb;\n\n", "a;\nb;\n\n"),
            ("b.txt", "a\rb", "a\nb", "a\nb"),
            // Windows ones are kept, for a file with both too.
            ("c.txt", "a\r\nb\rc", "a\nb\nc", "a\r\nb\r\nc"),
        ] {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            let mut s = ScriptsPanel::new(false);
            s.open(&p);
            assert_eq!(s.files[0].text, text, "{name}");
            assert_eq!(s.dirty_count(), 0, "{name}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), bytes, "{name}");
            assert!(s.save(0));
            let got = std::fs::read_to_string(&p).unwrap();
            assert_eq!(got.trim_start_matches('\u{FEFF}'), saved, "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Reload modified files as legacy 5.5: Always reloads, unsaved changes or not; Never leaves
    /// the file; Prompt asks once for each change.
    #[test]
    fn reload_modified_files() {
        use crate::prefs::{RELOAD_ALWAYS, RELOAD_NEVER, RELOAD_PROMPT};
        let dir = std::env::temp_dir().join(format!("sc-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("R.as");
        std::fs::write(&p, "// a\n").unwrap();
        let mut s = ScriptsPanel::new(false);
        s.open(&p);
        let touch = |text: &str, secs: u64| {
            std::fs::write(&p, text).unwrap();
            let f = std::fs::File::options().write(true).open(&p).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
                .unwrap();
        };
        // Always: the unsaved edit gives way.
        s.files[0].text.push_str("// mine\n");
        s.files[0].dirty = true;
        touch("// b\n", 1000);
        s.check_disk(RELOAD_ALWAYS);
        assert_eq!(
            (s.files[0].text.as_str(), s.files[0].dirty),
            ("// b\n", false)
        );
        // Never.
        touch("// c\n", 2000);
        s.check_disk(RELOAD_NEVER);
        assert_eq!(s.files[0].text, "// b\n");
        assert!(s.reload_ask.is_empty());
        // Prompt: asked once; Yes reloads.
        touch("// d\n", 3000);
        s.check_disk(RELOAD_PROMPT);
        s.check_disk(RELOAD_PROMPT);
        assert_eq!(s.reload_ask, vec![s.files[0].id]);
        assert_eq!(s.files[0].text, "// b\n");
        s.reload(s.files[0].id);
        assert_eq!(s.files[0].text, "// d\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Open/Import and Save/Export as legacy 5.5: UTF-8 Encoding reads UTF-8, Latin-1 when the
    /// bytes aren't UTF-8, and saves UTF-8 with a byte-order mark; Default Encoding reads and
    /// writes the system's code page; a byte-order mark wins either way.
    #[test]
    fn open_and_save_encodings() {
        let latin1 = [b'c', b'a', b'f', 0xE9];
        let utf8 = "café".as_bytes();
        assert_eq!(decode_as(&latin1, true).0, "café");
        assert_eq!(decode_as(utf8, true).0, "café");
        let bom = [&[0xEF, 0xBB, 0xBF][..], utf8].concat();
        assert_eq!(
            decode_as(&bom, false),
            ("café".into(), Encoding::Utf8Bom, false)
        );
        let (text, enc, _) = decode_as(&latin1, false);
        assert_eq!(enc, Encoding::System);
        assert_eq!(text, system_code_page().decode(&latin1).0);
        assert_eq!(save_encoding("café", true), Encoding::Utf8Bom);
        assert_eq!(
            encode("café", save_encoding("café", true), false),
            [&[0xEF, 0xBB, 0xBF][..], utf8].concat()
        );
        assert_eq!(save_encoding("café", false), Encoding::System);
        assert_eq!(
            encode("café", Encoding::System, false),
            system_code_page().encode("café").0.into_owned()
        );
        // What the code page lacks stays: UTF-8 with a byte-order mark.
        if system_code_page() != encoding_rs::UTF_8 {
            assert_eq!(save_encoding("ゴ", false), Encoding::Utf8Bom);
        }
        if cfg!(target_os = "macos") {
            assert_eq!(encode("é", Encoding::System, false), [0x8E]);
            assert_eq!(decode_as(&latin1, false).0, "cafÈ");
        }
    }

    #[test]
    fn indents() {
        assert_eq!(line_col("ab\ncd", 4), (2, 2));
    }

    #[test]
    fn markdown_colours_keep_the_text() {
        let t = "# H\n- item `code` [l](u)\n```\nx\n```\n1. n\n";
        assert_eq!(markdown_job(t, egui::FontId::monospace(12.0)).text, t);
    }

    #[test]
    fn open_edit_save() {
        let dir = std::env::temp_dir().join(format!("sc-scripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("A.as");
        std::fs::write(&p, "package {\r\n}\r\n").unwrap();
        let mut s = ScriptsPanel::new(false);
        s.open(&p);
        s.open(&p);
        assert_eq!(s.files.len(), 1);
        assert_eq!(s.files[0].lang, Language::As3);
        s.files[0].text.insert_str(0, "// x\n");
        s.files[0].dirty = true;
        assert_eq!(s.dirty_count(), 1);
        assert!(s.save(0));
        // UTF-8 Encoding: with a byte-order mark, as legacy 5.5 saves.
        assert_eq!(
            std::fs::read(&p).unwrap(),
            b"\xEF\xBB\xBF// x\r\npackage {\r\n}\r\n"
        );
        assert_eq!(s.dirty_count(), 0);
        // A new file asks where to save.
        s.new_file(Language::Markdown, None, "md", "# T\n");
        assert!(!s.save(1));
        let acts = std::mem::take(&mut s.acts);
        let Some(Act::Browse(what)) = acts.iter().find(|a| matches!(a, Act::Browse(_))) else {
            panic!("{acts:?}");
        };
        s.ask_quit();
        s.browsed(what, &dir.join("T.md"));
        assert_eq!(std::fs::read_to_string(dir.join("T.md")).unwrap(), "# T\n");
        assert!(s.acts.contains(&Act::Quit));
        assert_eq!(s.recent.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Close All asks about each changed tab in turn (Cancel stops), Close Other Files keeps
    /// the one, Revert asks first, Import Script puts a file's text at the cursor.
    #[test]
    fn document_commands() {
        let dir = std::env::temp_dir().join(format!("sc-doc-cmds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let open3 = |s: &mut ScriptsPanel| {
            for n in ["A.as", "B.as", "C.as"] {
                let p = dir.join(n);
                std::fs::write(&p, format!("// {n}\n")).unwrap();
                s.open(&p);
            }
            s.files.iter().map(|f| f.id).collect::<Vec<_>>()
        };
        let mut s = ScriptsPanel::new(false);
        let ids = open3(&mut s);
        s.files[1].insert("x", 1);
        assert!(s.files[1].dirty);
        // Close All: A closes, B asks; Cancel keeps B and C.
        s.doc_cmd(DocCmd::CloseAll);
        assert_eq!(s.dialog, Some(Dialog::ConfirmClose(ids[1])));
        assert_eq!(s.files.len(), 2);
        s.dialog = None;
        s.closing.clear();
        s.doc_cmd(DocCmd::CloseAll);
        // Don't Save (as the dialog does it): C closes too.
        s.dialog = None;
        s.close(ids[1], true);
        s.next_close();
        assert!(s.files.is_empty());
        // Close Other Files.
        let ids = open3(&mut s);
        s.doc_cmd(DocCmd::CloseOthers(ids[1]));
        assert_eq!(
            s.files.iter().map(|f| f.id).collect::<Vec<_>>(),
            vec![ids[1]]
        );
        assert_eq!(s.active, 0);
        // Revert: only a changed saved file, after asking.
        s.doc_cmd(DocCmd::Revert(ids[1]));
        assert_eq!(s.dialog, None);
        s.files[0].insert("// mine\n", 8);
        s.doc_cmd(DocCmd::Revert(ids[1]));
        assert_eq!(s.dialog, Some(Dialog::Revert(ids[1])));
        s.reload(ids[1]);
        assert_eq!(
            (s.files[0].text.as_str(), s.files[0].dirty),
            ("// B.as\n", false)
        );
        // Import Script: at the cursor, line ends made LF.
        let imp = dir.join("I.as");
        std::fs::write(&imp, "stop();\r\n").unwrap();
        s.files[0].sel = (0, 0);
        s.doc_cmd(DocCmd::Import(ids[1]));
        assert!(s.acts.contains(&Act::Browse(BrowseFor::Import(ids[1]))));
        s.browsed(&BrowseFor::Import(ids[1]), &imp);
        assert_eq!(s.files[0].text, "stop();\n// B.as\n");
        assert_eq!(s.files[0].sel, (8, 8));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
