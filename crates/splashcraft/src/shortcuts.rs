//! Edit ▸ Keyboard Shortcuts…: sets of shortcuts for the menu commands ("Drawing Menu Commands"),
//! the tools ("Tools Panel"), the Actions panel, the script editor (the Scripts panel), the Test
//! Movie window and the Debug Movie window (for the debugger, not there yet), as legacy 5.5's
//! groups. The built-in set is SplashCraft's own (legacy 5.5's keys) and can't be changed;
//! Duplicate Set makes one that can. A set keeps only what differs from the built-in one, in the
//! settings folder's `Keyboard Shortcuts/<name>.json`; `keyboard-shortcuts.json` names the set in
//! use.
//!
//! The menus show the set's keys, and [`remap`] turns a key press into the set's command in
//! place of the built-in one.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::{Command, MENU_SHORTCUTS, MENUS, TOOL_SECTIONS};

/// The built-in set's name.
pub const STANDARD: &str = "SplashCraft Standard";

/// The Commands menu's groups, in legacy 5.5's order.
pub const GROUPS: [&str; 7] = [
    "Actions Panel Commands",
    "Debug Movie Commands",
    "Drawing Menu Commands",
    "Script Edit Commands",
    "Test Movie Menu Commands",
    "Tools Panel",
    "Workspace Accessibility Commands",
];
pub const ACTIONS_PANEL: usize = 0;
pub const DEBUG_MOVIE: usize = 1;
pub const DRAWING_MENU: usize = 2;
pub const SCRIPT_EDIT: usize = 3;
pub const TEST_MOVIE: usize = 4;
pub const TOOLS_PANEL: usize = 5;
pub const ACCESSIBILITY: usize = 6;

/// The groups whose keys work in the same place, so that one key can't be two of their
/// commands': the main window's three, each of the others alone.
fn scope(group: usize) -> usize {
    match group {
        DRAWING_MENU | TOOLS_PANEL | ACCESSIBILITY => DRAWING_MENU,
        g => g,
    }
}

/// The groups given by [`GROUP_TABLES`]: their name there.
fn table_name(group: usize) -> Option<&'static str> {
    Some(match group {
        ACTIONS_PANEL => "Actions Panel",
        DEBUG_MOVIE => "Debug Movie",
        SCRIPT_EDIT => "Script Edit",
        TEST_MOVIE => "Test Movie",
        _ => return None,
    })
}

/// The Actions panel's, Debug Movie's, the script editor's and Test Movie's commands.
const GROUP_TABLES: &str = include_str!("shortcut_groups.txt");

/// Legacy 5.5's command descriptions, by group.
const DESCRIPTIONS: &str = include_str!("shortcut_descriptions.txt");

/// The description Keyboard Shortcuts shows for the command `id` of `group`, as legacy 5.5's ("Edit
/// ▸ Copy": "Copy the selection and put it on the Clipboard"); `None` for commands it has none for
/// (Tools, SplashCraft's own).
pub fn description(group: usize, id: &str) -> Option<&'static str> {
    let section = if group == DRAWING_MENU {
        "Drawing Menu Commands"
    } else {
        table_name(group)?
    };
    let path = id
        .strip_prefix(section)
        .and_then(|p| p.strip_prefix(" ▸ "))
        .unwrap_or(id);
    // The Actions panel's are listed flat: matched by the command's own name.
    let path = if section == "Actions Panel" {
        path.rsplit(" ▸ ").next().unwrap_or(path)
    } else {
        path
    };
    let mut inside = false;
    for line in DESCRIPTIONS.lines() {
        if let Some(g) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = g == section;
        } else if inside
            && let Some((p, d)) = line.split_once('\t')
            && p == path
        {
            return Some(d);
        }
    }
    None
}

/// A group of [`GROUP_TABLES`] as entries: ids "<group> ▸ <menu> ▸ <item>" ("Test Movie ▸
/// View ▸ Zoom In", "Actions Panel ▸ Code Collapse ▸ Expand All"); the top level is the
/// tree's branches, except in the Actions panel's, whose commands are listed flat (its
/// Code Collapse a branch among them).
fn table(name: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut inside = false;
    // The line's parents' names, by depth.
    let mut path: Vec<&'static str> = Vec::new();
    let lines: Vec<&'static str> = GROUP_TABLES.lines().collect();
    let depth = |l: &str| (l.len() - l.trim_start().len()) / 2;
    for (n, line) in lines.iter().enumerate() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if let Some(g) = line.strip_prefix('[') {
            inside = g.trim_end_matches(']') == name;
            path.clear();
            continue;
        }
        if !inside {
            continue;
        }
        let d = depth(line);
        let (label, keys) = line
            .trim_start()
            .split_once('\t')
            .unwrap_or((line.trim_start(), ""));
        path.truncate(d);
        if lines.get(n + 1).is_some_and(|next| {
            !next.trim().is_empty() && !next.starts_with('[') && depth(next) > d
        }) {
            path.push(label);
            continue;
        }
        let branch = path.first().copied().unwrap_or("");
        let mut shown: Vec<&str> = path.iter().skip(1).copied().collect();
        shown.push(label);
        let shown = shown.join(" ▸ ");
        let id = if branch.is_empty() {
            format!("{name} ▸ {shown}")
        } else {
            format!("{name} ▸ {branch} ▸ {shown}")
        };
        out.push(Entry {
            id,
            branch,
            label: shown,
            default: keys.split(';').filter_map(parse).collect(),
            command: None,
        });
    }
    out
}

/// The built-in shortcuts of every command of [`GROUP_TABLES`], by id.
fn table_defaults() -> &'static BTreeMap<String, Vec<KeyboardShortcut>> {
    static DEFAULTS: std::sync::OnceLock<BTreeMap<String, Vec<KeyboardShortcut>>> =
        std::sync::OnceLock::new();
    DEFAULTS.get_or_init(|| {
        (0..GROUPS.len())
            .filter_map(table_name)
            .flat_map(table)
            .map(|e| (e.id, e.default))
            .collect()
    })
}

/// The shortcuts of a command of the Actions panel, the script editor or the Test Movie
/// window (`id` as in [`GROUP_TABLES`]: "Test Movie ▸ View ▸ Zoom In") in the set in use.
pub fn keys(id: &str) -> Vec<KeyboardShortcut> {
    let default = table_defaults()
        .get(id)
        .unwrap_or_else(|| panic!("no shortcut table entry {id}"));
    ACTIVE.with(|a| keys_in(a.borrow().as_ref(), id, default))
}

/// Whether a key of command `id` (see [`keys`]) was pressed this frame: the press is taken
/// out of the input. Ctrl+= is also Ctrl++; Ctrl(+Shift/Alt)+C, X and V come as copy, cut
/// and paste events (egui-winit) and count as those keys.
pub fn take(i: &mut egui::InputState, id: &str) -> bool {
    match press_of(i, id) {
        Some(n) => {
            i.events.remove(n);
            true
        }
        None => false,
    }
}

/// Whether a key of one of the Actions panel's own commands was pressed this frame.
pub fn actions_panel_key(i: &egui::InputState) -> bool {
    let defaults = table_defaults();
    (defaults.keys())
        .filter(|id| id.starts_with("Actions Panel ▸ "))
        .any(|id| press_of(i, id).is_some())
}

/// The event that presses a key of command `id`.
fn press_of(i: &egui::InputState, id: &str) -> Option<usize> {
    let ks = keys(id);
    let m = i.modifiers;
    let hit = |key: Key, mods: Modifiers| {
        let sc = KeyboardShortcut::new(mods, key);
        ks.iter().any(|k| {
            same(k, &sc)
                || (k.logical_key == Key::Equals
                    && same(&KeyboardShortcut::new(k.modifiers, Key::Plus), &sc))
        })
    };
    i.events.iter().position(|e| match e {
        egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => hit(*key, *modifiers),
        egui::Event::Copy => hit(Key::C, m),
        egui::Event::Cut => hit(Key::X, m),
        egui::Event::Paste(_) => hit(Key::V, m),
        _ => false,
    })
}

/// Workspace Accessibility Commands (legacy 5.5's menu 204), with legacy 3 help's keys.
fn accessibility() -> Vec<Entry> {
    let k = KeyboardShortcut::new;
    let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let cmd_alt = Modifiers::COMMAND | Modifiers::ALT;
    [
        (
            "Forward Panel Focus",
            k(Modifiers::COMMAND, Key::F6),
            Command::PanelFocus(true),
        ),
        (
            "Backward Panel Focus",
            k(cmd_shift, Key::F6),
            Command::PanelFocus(false),
        ),
        ("Select Stage", k(cmd_alt, Key::Home), Command::SelectStage),
        (
            "Select Next Object",
            k(Modifiers::NONE, Key::Tab),
            Command::TabSelect(false),
        ),
        (
            "Select Previous Object",
            k(Modifiers::SHIFT, Key::Tab),
            Command::TabSelect(true),
        ),
    ]
    .into_iter()
    .map(|(label, key, command)| Entry {
        id: format!("Workspace Accessibility ▸ {label}"),
        branch: "Workspace Accessibility",
        label: label.to_owned(),
        default: vec![key],
        command: Some(command),
    })
    .collect()
}

/// A set: the commands whose shortcuts differ from the built-in set's, by id ("Edit ▸ Copy",
/// "Tools ▸ Pen Tool"), each with its shortcuts as text ("Ctrl+Shift+W").
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Set {
    pub keys: BTreeMap<String, Vec<String>>,
}

thread_local! {
    /// The set in use (the UI thread's); `None`: the built-in one.
    static ACTIVE: RefCell<Option<Set>> = const { RefCell::new(None) };
}

/// Puts `set` in use (`None`: the built-in one).
pub fn activate(set: Option<Set>) {
    ACTIVE.with(|a| *a.borrow_mut() = set);
}

/// One command the dialog lists.
#[derive(Debug, Clone)]
pub struct Entry {
    /// "Edit ▸ Copy", "Tools ▸ Pen Tool".
    pub id: String,
    /// The tree's branch (a menu's title, or "Tools").
    pub branch: &'static str,
    /// Its name in the branch ("Copy", "Timeline ▸ Layer", "Pen Tool").
    pub label: String,
    pub default: Vec<KeyboardShortcut>,
    /// The main window's command (the Drawing Menu, Tools Panel and Workspace Accessibility
    /// groups); the others' are looked up by id where they work ([`keys`], [`take`]).
    pub command: Option<Command>,
}

/// Every command of `group` (an index into [`GROUPS`]) with its built-in shortcuts.
pub fn entries(group: usize) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(name) = table_name(group) {
        return table(name);
    }
    if group == DRAWING_MENU {
        for (title, items) in MENUS {
            for item in items.iter() {
                if *item == "-" || item.ends_with('-') || item.ends_with('*') {
                    continue;
                }
                let Some(command) = crate::App::menu_command(title, item) else {
                    continue;
                };
                let default = MENU_SHORTCUTS
                    .iter()
                    .filter(|(t, i, _)| t == title && i == item)
                    .map(|(_, _, sc)| *sc)
                    .collect();
                out.push(Entry {
                    id: format!("{title} ▸ {item}"),
                    branch: title,
                    label: (*item).to_owned(),
                    default,
                    command: Some(command),
                });
            }
        }
        // Edit Symbols: the Edit menu's run-time entry, before Edit Selected.
        let at = out
            .iter()
            .position(|e| e.id == "Edit ▸ Edit Selected")
            .unwrap_or(out.len());
        out.insert(
            at,
            Entry {
                id: "Edit ▸ Edit Symbols".into(),
                branch: "Edit",
                label: "Edit Symbols".into(),
                default: vec![KeyboardShortcut::new(Modifiers::COMMAND, Key::E)],
                command: Some(Command::EditSymbols),
            },
        );
    } else if group == ACCESSIBILITY {
        out = accessibility();
    } else {
        for e in TOOL_SECTIONS
            .iter()
            .flat_map(|s| s.iter())
            .flat_map(|g| g.iter())
        {
            let tool = e.tool;
            let (name, key) = tool_name_and_key(e.tip);
            out.push(Entry {
                id: format!("Tools ▸ {name}"),
                branch: "Tools",
                label: name.to_owned(),
                default: key
                    .map(|k| KeyboardShortcut::new(Modifiers::NONE, k))
                    .into_iter()
                    .collect(),
                command: Some(Command::Tool(tool)),
            });
        }
    }
    out
}

/// A tool's tip ("Pen Tool (P)") as its name and key.
fn tool_name_and_key(tip: &str) -> (&str, Option<Key>) {
    match tip.rsplit_once(" (") {
        Some((name, k)) => (name, parse_key(k.trim_end_matches(')'))),
        None => (tip, None),
    }
}

fn parse_key(k: &str) -> Option<Key> {
    match k {
        "=" => Some(Key::Equals),
        "-" => Some(Key::Minus),
        "," => Some(Key::Comma),
        "." => Some(Key::Period),
        "/" => Some(Key::Slash),
        ";" => Some(Key::Semicolon),
        "[" => Some(Key::OpenBracket),
        "]" => Some(Key::CloseBracket),
        "\\" => Some(Key::Backslash),
        "'" => Some(Key::Quote),
        "`" => Some(Key::Backtick),
        _ => Key::from_name(k),
    }
}

/// A shortcut as the dialog and the set files write it ("Ctrl+Alt+Shift+M", "PageDown").
pub fn text(sc: &KeyboardShortcut) -> String {
    let m = sc.modifiers;
    let mut s = String::new();
    if m.command || m.ctrl || m.mac_cmd {
        s.push_str("Ctrl+");
    }
    if m.alt {
        s.push_str("Alt+");
    }
    if m.shift {
        s.push_str("Shift+");
    }
    s.push_str(match sc.logical_key {
        Key::Equals => "=",
        Key::Minus => "-",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Slash => "/",
        Key::Semicolon => ";",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Backslash => "\\",
        Key::Quote => "'",
        Key::Backtick => "`",
        k => k.name(),
    });
    s
}

/// The reverse of [`text`].
pub fn parse(s: &str) -> Option<KeyboardShortcut> {
    // The key itself may be "+" or "-": split off the modifiers from the left.
    let mut m = Modifiers::NONE;
    let mut rest = s;
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            m.command = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            m.alt = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            m.shift = true;
            rest = r;
        } else {
            break;
        }
    }
    Some(KeyboardShortcut::new(m, parse_key(rest)?))
}

/// Two shortcuts the same keys (Ctrl and the command key alike).
pub fn same(a: &KeyboardShortcut, b: &KeyboardShortcut) -> bool {
    let n = |m: Modifiers| (m.command || m.ctrl || m.mac_cmd, m.alt, m.shift);
    a.logical_key == b.logical_key && n(a.modifiers) == n(b.modifiers)
}

/// A command's shortcuts in `set` (its own, else the built-in ones).
pub fn keys_in(set: Option<&Set>, id: &str, default: &[KeyboardShortcut]) -> Vec<KeyboardShortcut> {
    match set.and_then(|s| s.keys.get(id)) {
        Some(v) => v.iter().filter_map(|t| parse(t)).collect(),
        None => default.to_vec(),
    }
}

/// The menu item's first shortcut in the set in use (for the menus).
pub fn shown(title: &str, item: &str) -> Option<KeyboardShortcut> {
    let default: Vec<KeyboardShortcut> = MENU_SHORTCUTS
        .iter()
        .filter(|(t, i, _)| *t == title && *i == item)
        .map(|(_, _, sc)| *sc)
        .collect();
    ACTIVE.with(|a| {
        keys_in(a.borrow().as_ref(), &format!("{title} ▸ {item}"), &default)
            .first()
            .copied()
    })
}

/// The set in use's changes to a key press: `out` (the built-in set's commands for the keys
/// pressed this frame) loses the commands whose keys the set moved and gains the ones it gave
/// them.
pub fn remap(pressed: &[KeyboardShortcut], out: &mut Vec<Command>) {
    let Some(set) = ACTIVE.with(|a| a.borrow().clone()) else {
        return;
    };
    if pressed.is_empty() || set.keys.is_empty() {
        return;
    }
    let main = [DRAWING_MENU, TOOLS_PANEL, ACCESSIBILITY];
    let all: Vec<Entry> = main.into_iter().flat_map(entries).collect();
    // A key the set gives a command is that command's alone: the built-in holders of it
    // the set left as they were give it up too.
    let own_of = |e: &Entry| -> Option<Vec<KeyboardShortcut>> {
        set.keys
            .get(&e.id)
            .map(|v| v.iter().filter_map(|t| parse(t)).collect())
    };
    for p in pressed {
        let claimed = all
            .iter()
            .any(|e| own_of(e).is_some_and(|o| o.iter().any(|k| same(k, p))));
        if claimed {
            for e in &all {
                if own_of(e).is_none()
                    && e.default.iter().any(|d| same(d, p))
                    && let Some(c) = &e.command
                {
                    out.retain(|x| x != c);
                }
            }
        }
    }
    for e in all {
        let (Some(own), Some(command)) = (set.keys.get(&e.id), e.command) else {
            continue;
        };
        let own: Vec<KeyboardShortcut> = own.iter().filter_map(|t| parse(t)).collect();
        for p in pressed {
            let was = e.default.iter().any(|d| same(d, p));
            let now = own.iter().any(|d| same(d, p));
            if was && !now {
                if let Some(i) = out.iter().position(|c| *c == command) {
                    out.remove(i);
                }
            } else if now && !was && !out.contains(&command) {
                out.push(command.clone());
            }
        }
    }
}

/// Whether the browser should leave `sc` to SplashCraft, its own action not taken: a key with
/// Ctrl, Alt or the command key, or a function key, that a command has in the set in use.
/// Else the browser also reloads (F5, Ctrl+R), bookmarks (Ctrl+D), finds (Ctrl+F) or switches
/// tabs (Ctrl+1 to 8). Ctrl+C, X and V stay the browser's: they come back as copy, cut and
/// paste. Some keys (Ctrl+N, T, W) browsers keep whatever the page asks.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn claims(sc: &KeyboardShortcut) -> bool {
    let m = sc.modifiers;
    let held = m.ctrl || m.command || m.mac_cmd;
    let name = sc.logical_key.name();
    let function = name.len() > 1 && name.starts_with('F') && name[1..].parse::<u8>().is_ok();
    if !(held || m.alt || function) {
        return false;
    }
    if held && !m.alt && matches!(sc.logical_key, Key::C | Key::V | Key::X) {
        return false;
    }
    ACTIVE.with(|a| {
        let set = a.borrow();
        (0..GROUPS.len()).flat_map(entries).any(|e| {
            keys_in(set.as_ref(), &e.id, &e.default)
                .iter()
                .any(|k| same(k, sc))
        })
    })
}

/// The key presses of this frame as shortcuts (Ctrl+X, C and V come as clipboard events).
pub fn pressed(i: &egui::InputState) -> Vec<KeyboardShortcut> {
    i.events
        .iter()
        .filter_map(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => Some(KeyboardShortcut::new(*modifiers, *key)),
            egui::Event::Cut => Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::X)),
            egui::Event::Copy => Some(KeyboardShortcut::new(i.modifiers, Key::C)),
            egui::Event::Paste(_) => Some(KeyboardShortcut::new(i.modifiers, Key::V)),
            _ => None,
        })
        .collect()
}

fn dir() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("Keyboard Shortcuts"))
}

fn current_path() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("keyboard-shortcuts.json"))
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Current {
    current: String,
}

/// The saved sets' names, sorted.
pub fn saved() -> Vec<String> {
    let mut v: Vec<String> = dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    (p.extension()? == "json")
                        .then(|| p.file_stem()?.to_str().map(str::to_owned))
                        .flatten()
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

pub fn load(name: &str) -> Option<Set> {
    let b = std::fs::read(dir()?.join(format!("{name}.json"))).ok()?;
    let set: Set = serde_json::from_slice(&b).ok()?;
    Some(Set {
        keys: set.keys.into_iter().map(|(k, v)| (renamed(k), v)).collect(),
    })
}

/// A command id as it is now, for sets saved before its menu item was renamed to legacy 5.5's name
/// (View ▸ "Go To" became "Go to", Copy Motion as ActionScript 3.0 gained its "…").
fn renamed(id: String) -> String {
    if let Some(rest) = id.strip_prefix("View ▸ Go To ▸ ") {
        format!("View ▸ Go to ▸ {rest}")
    } else if id == "Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0" {
        format!("{id}…")
    } else {
        id
    }
}

/// The name of the set in use (saved), else the built-in one.
pub fn current() -> String {
    current_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Current>(&b).ok())
        .map(|c| c.current)
        .filter(|n| n == STANDARD || saved().contains(n))
        .unwrap_or_else(|| STANDARD.to_owned())
}

/// At start-up: the saved set in use.
pub fn load_active() {
    let name = current();
    activate((name != STANDARD).then(|| load(&name)).flatten());
}

/// A set name that can be a file name.
pub fn valid_name(n: &str) -> bool {
    let n = n.trim();
    !n.is_empty()
        && n != STANDARD
        && !n.starts_with('.')
        && !n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
}

/// The dialog's OK: the sets written (`removed` deleted), `current` put in use.
pub fn save_all(
    sets: &BTreeMap<String, Set>,
    removed: &[String],
    current: &str,
) -> Result<(), String> {
    let d = dir().ok_or("no settings folder")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    for n in removed {
        let _ = std::fs::remove_file(d.join(format!("{n}.json")));
    }
    for (n, s) in sets {
        let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
        crate::write_file(d.join(format!("{n}.json")), json).map_err(|e| e.to_string())?;
    }
    if let Some(p) = current_path() {
        let json = serde_json::to_string(&Current {
            current: current.to_owned(),
        })
        .map_err(|e| e.to_string())?;
        crate::write_file(p, json).map_err(|e| e.to_string())?;
    }
    activate(
        (current != STANDARD)
            .then(|| sets.get(current).cloned())
            .flatten(),
    );
    Ok(())
}

/// Export Set as HTML: every command's shortcuts in `set`, as a page.
pub fn html(name: &str, set: Option<&Set>) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let mut o = format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>{0}</title>\n\
         <style>body{{font-family:sans-serif}}table{{border-collapse:collapse}}\
         td,th{{border:1px solid #bbb;padding:2px 8px;text-align:left}}</style></head>\n\
         <body><h1>{0}</h1>\n",
        esc(name)
    );
    for (g, title) in GROUPS.iter().enumerate() {
        o.push_str(&format!(
            "<h2>{}</h2>\n<table><tr><th>Command</th><th>Shortcuts</th></tr>\n",
            esc(title)
        ));
        for e in entries(g) {
            let keys: Vec<String> = keys_in(set, &e.id, &e.default).iter().map(text).collect();
            o.push_str(&format!(
                "<tr><td>{}</td><td>{}</td></tr>\n",
                esc(&e.id),
                esc(&keys.join(", "))
            ));
        }
        o.push_str("</table>\n");
    }
    o.push_str("</body></html>\n");
    o
}

/// What the dialog's Duplicate Set or Rename Set is asking for.
#[derive(Debug, Clone, PartialEq)]
enum Naming {
    Duplicate,
    Rename,
}

/// The dialog.
#[derive(Debug)]
pub struct Dialog {
    /// The sets: the built-in one first, then the saved and new ones.
    names: Vec<String>,
    sets: BTreeMap<String, Set>,
    removed: Vec<String>,
    pub set: usize,
    pub group: usize,
    pub selected: Option<String>,
    /// The selected shortcut in the Shortcuts list.
    key: usize,
    /// The Press key field: capturing, and what it caught.
    capturing: bool,
    pub caught: Option<KeyboardShortcut>,
    naming: Option<(Naming, String)>,
    pub message: String,
    entries: Vec<Entry>,
}

/// What the dialog asks the app to do.
pub enum Outcome {
    Open,
    Close,
    /// Export Set as HTML: this page.
    Export(String, String),
}

impl Dialog {
    pub fn new() -> Self {
        let mut names = vec![STANDARD.to_owned()];
        let mut sets = BTreeMap::new();
        for n in saved() {
            if let Some(s) = load(&n) {
                sets.insert(n.clone(), s);
                names.push(n);
            }
        }
        let cur = current();
        let set = names.iter().position(|n| *n == cur).unwrap_or(0);
        Self {
            names,
            sets,
            removed: Vec::new(),
            set,
            group: DRAWING_MENU,
            selected: None,
            key: 0,
            capturing: false,
            caught: None,
            naming: None,
            message: String::new(),
            entries: entries(DRAWING_MENU),
        }
    }

    fn name(&self) -> &str {
        &self.names[self.set]
    }

    fn current_set(&self) -> Option<&Set> {
        self.sets.get(self.name())
    }

    /// The selected command's shortcuts in the chosen set.
    pub fn keys_of(&self, id: &str) -> Vec<KeyboardShortcut> {
        let default = self
            .entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.default.clone())
            .unwrap_or_default();
        keys_in(self.current_set(), id, &default)
    }

    /// Gives command `id` the shortcuts `keys` in the chosen set (refused on the built-in
    /// one).
    pub fn set_keys(&mut self, id: &str, keys: Vec<KeyboardShortcut>) -> bool {
        if self.set == 0 {
            self.message = "The built-in set can't be changed: Duplicate Set… first.".into();
            return false;
        }
        let default = (0..GROUPS.len())
            .flat_map(entries)
            .find(|e| e.id == id)
            .map(|e| e.default)
            .unwrap_or_default();
        let name = self.name().to_owned();
        let set = self.sets.entry(name).or_default();
        let same_as_default =
            keys.len() == default.len() && keys.iter().zip(&default).all(|(a, b)| same(a, b));
        if same_as_default {
            set.keys.remove(id);
        } else {
            set.keys
                .insert(id.to_owned(), keys.iter().map(text).collect());
        }
        true
    }

    /// The command that has `sc` in the chosen set, other than `id`, among the groups whose
    /// keys work where the dialog's group's do ([`scope`]).
    pub fn holder(&self, sc: &KeyboardShortcut, id: &str) -> Option<String> {
        let here = scope(self.group);
        (0..GROUPS.len())
            .filter(|g| scope(*g) == here)
            .flat_map(entries)
            .find_map(|e| {
                (e.id != id
                    && keys_in(self.current_set(), &e.id, &e.default)
                        .iter()
                        .any(|k| same(k, sc)))
                .then_some(e.id)
            })
    }

    /// Change: the selected shortcut of the selected command becomes the one caught (added
    /// when it has none); another command holding it loses it.
    pub fn change(&mut self) {
        let (Some(id), Some(sc)) = (self.selected.clone(), self.caught) else {
            return;
        };
        if self.set == 0 {
            self.set_keys(&id, Vec::new());
            return;
        }
        if let Some(other) = self.holder(&sc, &id) {
            let keep: Vec<KeyboardShortcut> = {
                let all: Vec<Entry> = (0..GROUPS.len()).flat_map(entries).collect();
                let e = all.iter().find(|e| e.id == other);
                keys_in(
                    self.current_set(),
                    &other,
                    e.map_or(&[][..], |e| e.default.as_slice()),
                )
                .into_iter()
                .filter(|k| !same(k, &sc))
                .collect()
            };
            self.set_keys(&other, keep);
            self.message = format!("{} was {other}'s: it is now {id}'s.", text(&sc));
        } else {
            self.message.clear();
        }
        let mut keys = self.keys_of(&id);
        if keys.is_empty() {
            keys.push(sc);
            self.key = 0;
        } else {
            let k = self.key.min(keys.len() - 1);
            keys[k] = sc;
        }
        self.set_keys(&id, keys);
    }

    fn duplicate(&mut self, name: &str) {
        let copy = self.current_set().cloned().unwrap_or_default();
        self.sets.insert(name.to_owned(), copy);
        self.removed.retain(|n| n != name);
        self.names.push(name.to_owned());
        self.set = self.names.len() - 1;
    }

    fn rename(&mut self, name: &str) {
        if self.set == 0 {
            return;
        }
        let old = self.name().to_owned();
        if let Some(s) = self.sets.remove(&old) {
            self.sets.insert(name.to_owned(), s);
        }
        self.removed.push(old);
        self.removed.retain(|n| n != name);
        self.names[self.set] = name.to_owned();
    }

    fn delete(&mut self) {
        if self.set == 0 {
            return;
        }
        let old = self.names.remove(self.set);
        self.sets.remove(&old);
        self.removed.push(old);
        self.set = 0;
    }

    /// OK: the sets saved and the chosen one put in use.
    pub fn apply(&self) -> Result<(), String> {
        save_all(&self.sets, &self.removed, self.name())
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let mut out = Outcome::Open;
        let mut open = true;
        // The Press key field takes the next key press, whatever it is.
        if self.capturing {
            let caught = ctx.input(|i| {
                pressed(i)
                    .into_iter()
                    .find(|k| !matches!(k.logical_key, Key::Escape | Key::Tab) || k.modifiers.any())
            });
            if let Some(k) = caught {
                self.caught = Some(k);
                ctx.input_mut(|i| i.events.clear());
            }
        }
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(440.0)
            .show_modal(ctx, |ui| {
                egui::Grid::new("shortcut sets")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Current set:");
                        ui.horizontal(|ui| {
                            let before = self.set;
                            egui::ComboBox::from_id_salt("shortcut set")
                                .width(200.0)
                                .selected_text(self.name().to_owned())
                                .show_ui(ui, |ui| {
                                    for (i, n) in self.names.iter().enumerate() {
                                        ui.selectable_value(&mut self.set, i, n);
                                    }
                                });
                            if self.set != before {
                                self.message.clear();
                            }
                            if ui.button("Duplicate Set…").clicked() {
                                let n = format!("{} copy", self.name());
                                self.naming = Some((Naming::Duplicate, n));
                            }
                            let own = self.set != 0;
                            if ui
                                .add_enabled(own, egui::Button::new("Rename Set…"))
                                .clicked()
                            {
                                self.naming = Some((Naming::Rename, self.name().to_owned()));
                            }
                            if ui.button("Export Set as HTML…").clicked() {
                                out = Outcome::Export(
                                    format!("{}.html", self.name()),
                                    html(self.name(), self.current_set()),
                                );
                            }
                            if ui
                                .add_enabled(own, egui::Button::new("Delete Set"))
                                .clicked()
                            {
                                self.delete();
                            }
                        });
                        ui.end_row();
                        if let Some((how, name)) = &mut self.naming {
                            ui.label(if *how == Naming::Duplicate {
                                "Duplicate name:"
                            } else {
                                "New name:"
                            });
                            let mut done = None;
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(name);
                                let taken = self.names.iter().any(|n| n == name.trim());
                                let ok = valid_name(name) && !taken;
                                if ui.add_enabled(ok, egui::Button::new("OK")).ok_clicked() {
                                    done = Some(Some(name.trim().to_owned()));
                                }
                                if ui.button("Cancel").cancel_clicked() {
                                    done = Some(None);
                                }
                            });
                            ui.end_row();
                            if let Some(d) = done {
                                let how = how.clone();
                                self.naming = None;
                                if let Some(n) = d {
                                    if how == Naming::Duplicate {
                                        self.duplicate(&n);
                                    } else {
                                        self.rename(&n);
                                    }
                                }
                            }
                        }
                        ui.label("Commands:");
                        let before = self.group;
                        egui::ComboBox::from_id_salt("shortcut group")
                            .width(260.0)
                            .selected_text(GROUPS[self.group])
                            .show_ui(ui, |ui| {
                                for (i, g) in GROUPS.iter().enumerate() {
                                    ui.selectable_value(&mut self.group, i, *g);
                                }
                            });
                        if self.group != before {
                            self.entries = entries(self.group);
                            self.selected = None;
                        }
                        ui.end_row();
                    });
                // The tree: each branch's commands with their shortcuts.
                let set = self.current_set().cloned();
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut branch = "";
                        let mut i = 0;
                        while i < self.entries.len() {
                            branch = if self.entries[i].branch == branch {
                                branch
                            } else {
                                self.entries[i].branch
                            };
                            let end = self.entries[i..]
                                .iter()
                                .position(|e| e.branch != branch)
                                .map_or(self.entries.len(), |n| i + n);
                            // The branch's rows (the Actions panel's top-level commands have
                            // none: listed flat).
                            let rows = |ui: &mut egui::Ui,
                                        selected: &mut Option<String>,
                                        key: &mut usize| {
                                egui::Grid::new(("shortcut rows", branch, i))
                                    .num_columns(2)
                                    .striped(true)
                                    .show(ui, |ui| {
                                        for e in &self.entries[i..end] {
                                            let keys: Vec<String> =
                                                keys_in(set.as_ref(), &e.id, &e.default)
                                                    .iter()
                                                    .map(text)
                                                    .collect();
                                            let on = selected.as_deref() == Some(&e.id);
                                            if ui.selectable_label(on, &e.label).clicked() {
                                                *selected = Some(e.id.clone());
                                                *key = 0;
                                            }
                                            ui.label(keys.join(", "));
                                            ui.end_row();
                                        }
                                    });
                            };
                            let (mut selected, mut key) = (self.selected.clone(), self.key);
                            if branch.is_empty() {
                                rows(ui, &mut selected, &mut key);
                            } else {
                                egui::CollapsingHeader::new(branch)
                                    .id_salt(("shortcut branch", self.group, branch))
                                    .default_open(self.group == TOOLS_PANEL)
                                    .show(ui, |ui| rows(ui, &mut selected, &mut key));
                            }
                            (self.selected, self.key) = (selected, key);
                            i = end;
                        }
                    });
                ui.separator();
                let id = self.selected.clone();
                ui.horizontal(|ui| {
                    ui.label("Description:");
                    let d = id
                        .as_deref()
                        .map(|i| description(self.group, i).unwrap_or(i));
                    ui.label(d.unwrap_or(""));
                });
                let keys = id.as_deref().map(|id| self.keys_of(id)).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label("Shortcuts:");
                    let some = id.is_some();
                    if ui.add_enabled(some, egui::Button::new("+")).clicked() {
                        // A new, empty one: Press key and Change fill it in.
                        self.key = keys.len();
                        self.capturing = true;
                        self.caught = None;
                    }
                    if ui
                        .add_enabled(some && !keys.is_empty(), egui::Button::new("−"))
                        .clicked()
                        && let Some(id) = &id
                    {
                        let mut k = keys.clone();
                        k.remove(self.key.min(k.len() - 1));
                        self.set_keys(id, k);
                        self.key = 0;
                    }
                });
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_height(40.0);
                    ui.set_min_width(ui.available_width());
                    for (i, k) in keys.iter().enumerate() {
                        if ui.selectable_label(i == self.key, text(k)).clicked() {
                            self.key = i;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Press key:");
                    let shown = self.caught.as_ref().map(text).unwrap_or_default();
                    let r = ui.add_sized(
                        [220.0, 20.0],
                        egui::Button::new(if self.capturing && shown.is_empty() {
                            "(press a key)".to_owned()
                        } else {
                            shown
                        })
                        .selected(self.capturing),
                    );
                    if r.clicked() {
                        self.capturing = true;
                        self.caught = None;
                    }
                    let can = id.is_some() && self.caught.is_some();
                    if ui.add_enabled(can, egui::Button::new("Change")).clicked() {
                        self.change();
                        self.capturing = false;
                        self.caught = None;
                    }
                });
                if !self.message.is_empty() {
                    ui.colored_label(ui.visuals().warn_fg_color, &self.message);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancel").cancel_clicked() {
                        out = Outcome::Close;
                    }
                    if ui.button("OK").ok_clicked() {
                        match self.apply() {
                            Ok(()) => out = Outcome::Close,
                            Err(e) => self.message = format!("Not saved: {e}"),
                        }
                    }
                });
            });
        if !open {
            out = Outcome::Close;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn browser_leaves_bound_keys() {
        use super::*;
        let k = |m: Modifiers, key: Key| claims(&KeyboardShortcut::new(m, key));
        // Duplicate, Import to Stage, 100%, Insert Frame, Publish, Timeline.
        assert!(k(Modifiers::COMMAND, Key::D));
        assert!(k(Modifiers::COMMAND, Key::R));
        assert!(k(Modifiers::COMMAND, Key::Num1));
        assert!(k(Modifiers::NONE, Key::F5));
        assert!(k(Modifiers::SHIFT, Key::F12));
        // A key no command has: devtools keep it.
        assert!(!k(Modifiers::NONE, Key::F12));
        assert!(k(Modifiers::COMMAND | Modifiers::ALT, Key::T));
        // The clipboard's, keys with no command, and typing.
        assert!(!k(Modifiers::COMMAND, Key::C));
        assert!(!k(Modifiers::COMMAND, Key::V));
        assert!(!k(Modifiers::NONE, Key::V));
        assert!(!k(Modifiers::SHIFT, Key::A));
        // A key a set takes from its command, and one it gives another.
        let mut set = Set::default();
        set.keys.insert("Edit ▸ Duplicate".into(), vec![]);
        set.keys
            .insert("Edit ▸ Copy".into(), vec!["Ctrl+Alt+Shift+F2".into()]);
        activate(Some(set));
        let (d, f2) = (
            k(Modifiers::COMMAND, Key::D),
            k(
                Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT,
                Key::F2,
            ),
        );
        activate(None);
        assert!(!d);
        assert!(f2);
    }

    #[test]
    fn descriptions_as_legacy() {
        use super::*;
        assert_eq!(
            description(DRAWING_MENU, "Edit ▸ Copy"),
            Some("Copy the selection and put it on the Clipboard")
        );
        assert_eq!(
            description(DRAWING_MENU, "Control ▸ Rewind"),
            Some("Go to first frame")
        );
        assert_eq!(
            description(TEST_MOVIE, "Test Movie ▸ Control ▸ Rewind"),
            Some("Go to first frame")
        );
        assert_eq!(
            description(ACTIONS_PANEL, "Actions Panel ▸ Auto Format"),
            Some("Reformat the script automatically")
        );
        assert_eq!(description(TOOLS_PANEL, "Tools ▸ Pen Tool"), None);
    }

    use super::*;

    #[test]
    fn shortcut_text_round_trips() {
        for (title, item, sc) in MENU_SHORTCUTS {
            let t = text(sc);
            let back = parse(&t).unwrap_or_else(|| panic!("{title} ▸ {item}: {t}"));
            assert!(same(&back, sc), "{title} ▸ {item}: {t}");
        }
        assert_eq!(
            text(&parse("Ctrl+Alt+Shift+M").unwrap()),
            "Ctrl+Alt+Shift+M"
        );
        assert_eq!(text(&parse("=").unwrap()), "=");
        assert_eq!(text(&parse("Ctrl+-").unwrap()), "Ctrl+-");
    }

    #[test]
    fn every_tool_has_an_entry_with_its_key() {
        let tools = entries(TOOLS_PANEL);
        let pen = tools.iter().find(|e| e.id == "Tools ▸ Pen Tool").unwrap();
        assert_eq!(
            pen.default,
            vec![KeyboardShortcut::new(Modifiers::NONE, Key::P)]
        );
        let add = tools
            .iter()
            .find(|e| e.id == "Tools ▸ Add Anchor Point Tool")
            .unwrap();
        assert_eq!(add.default[0].logical_key, Key::Equals);
        // Menu commands: Copy with its key.
        let menus = entries(DRAWING_MENU);
        let copy = menus.iter().find(|e| e.id == "Edit ▸ Copy").unwrap();
        assert_eq!(copy.command, Some(Command::Copy));
        assert_eq!(text(&copy.default[0]), "Ctrl+C");
    }

    #[test]
    fn a_set_moves_a_key_to_another_command() {
        let mut d = Dialog {
            names: vec![STANDARD.into(), "Mine".into()],
            sets: BTreeMap::new(),
            removed: Vec::new(),
            set: 0,
            group: DRAWING_MENU,
            selected: Some("Edit ▸ Copy".into()),
            key: 0,
            capturing: false,
            caught: parse("Ctrl+Shift+K"),
            naming: None,
            message: String::new(),
            entries: entries(DRAWING_MENU),
        };
        // The built-in set refuses.
        d.change();
        assert!(d.message.contains("Duplicate"));
        assert!(d.sets.is_empty());
        d.set = 1;
        d.change();
        assert_eq!(text(&d.keys_of("Edit ▸ Copy")[0]), "Ctrl+Shift+K");
        // Ctrl+D (Duplicate) to Copy: Duplicate loses it.
        d.caught = parse("Ctrl+D");
        d.key = 1;
        d.change();
        assert!(d.message.contains("Edit ▸ Duplicate"), "{}", d.message);
        assert!(d.keys_of("Edit ▸ Duplicate").is_empty());
        let keys: Vec<String> = d.keys_of("Edit ▸ Copy").iter().map(text).collect();
        assert_eq!(keys, ["Ctrl+D"]);
        // In use: Ctrl+D gives Copy, not Duplicate; Ctrl+C nothing.
        activate(d.sets.get("Mine").cloned());
        let mut out = vec![Command::Duplicate];
        remap(&[parse("Ctrl+D").unwrap()], &mut out);
        assert_eq!(out, vec![Command::Copy]);
        let mut out = vec![Command::Copy];
        remap(&[parse("Ctrl+C").unwrap()], &mut out);
        assert!(out.is_empty());
        assert_eq!(
            shown("Edit", "Copy").map(|k| text(&k)).as_deref(),
            Some("Ctrl+D")
        );
        activate(None);
        assert!(html("Mine", d.sets.get("Mine")).contains("<td>Edit ▸ Copy</td><td>Ctrl+D</td>"));
    }

    #[test]
    fn groups_as_legacy_tables() {
        assert_eq!(GROUPS[DRAWING_MENU], "Drawing Menu Commands");
        let ap = entries(ACTIONS_PANEL);
        assert_eq!(ap[0].id, "Actions Panel ▸ Auto Format");
        assert_eq!(ap[0].branch, "");
        assert_eq!(text(&ap[0].default[0]), "Ctrl+Shift+F");
        let ea = ap
            .iter()
            .find(|e| e.id == "Actions Panel ▸ Code Collapse ▸ Expand All")
            .unwrap();
        assert_eq!(
            (ea.branch, ea.label.as_str()),
            ("Code Collapse", "Expand All")
        );
        assert_eq!(text(&ea.default[0]), "Ctrl+Alt+X");
        let tm = entries(TEST_MOVIE);
        let rw = tm
            .iter()
            .find(|e| e.id == "Test Movie ▸ Control ▸ Rewind")
            .unwrap();
        let k: Vec<String> = rw.default.iter().map(text).collect();
        assert_eq!(k, ["Shift+,", "Ctrl+Alt+R"]);
        let m = tm
            .iter()
            .find(|e| e.id == "Test Movie ▸ View ▸ Magnification ▸ 400%")
            .unwrap();
        assert_eq!(
            (m.branch, m.label.as_str()),
            ("View", "Magnification ▸ 400%")
        );
        assert_eq!(text(&m.default[0]), "Ctrl+4");
        let se = entries(SCRIPT_EDIT);
        assert!(
            se.iter()
                .any(|e| e.id == "Script Edit ▸ Control ▸ Test Movie ▸ Test"
                    && text(&e.default[0]) == "Ctrl+Enter")
        );
        assert!(
            entries(DEBUG_MOVIE).iter().any(
                |e| e.id == "Debug Movie ▸ Debug ▸ Step Out" && text(&e.default[0]) == "Alt+F8"
            )
        );
        // Every key of the tables parsed.
        for line in GROUP_TABLES.lines().filter(|l| !l.starts_with('#')) {
            if let Some((_, keys)) = line.trim_start().split_once('\t') {
                for k in keys.split(';') {
                    assert!(parse(k).is_some(), "{k}");
                }
            }
        }
        // No branch name is also a command (each id once).
        let ids: Vec<String> = (0..GROUPS.len()).flat_map(entries).map(|e| e.id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
    }

    #[test]
    fn every_id_the_panels_use_is_in_a_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut n = 0;
        for f in ["actions.rs", "scripts_panel.rs", "test_movie.rs"] {
            let src = std::fs::read_to_string(dir.join(f)).unwrap();
            for part in src.split('"').skip(1).step_by(2) {
                let id = part;
                if ["Actions Panel ▸ ", "Script Edit ▸ ", "Test Movie ▸ "]
                    .iter()
                    .any(|p| id.starts_with(p))
                    && !id.contains('{')
                {
                    assert!(table_defaults().contains_key(id), "{f}: {id}");
                    n += 1;
                }
            }
        }
        assert!(n > 50, "{n}");
        // The Actions panel's menu builds its ids from its labels.
        for l in [
            "Reload Code Hints",
            "Pin Script",
            "Close Script",
            "Close All Scripts",
            "Go to Line…",
            "Find and Replace…",
            "Find Again",
            "Auto Format",
            "Check Syntax",
            "Show Code Hint",
            "Import Script…",
            "Export Script…",
            "Script Assist",
            "Esc Shortcut Keys",
            "Hidden Characters",
            "Line Numbers",
            "Word Wrap",
            "Preferences…",
        ] {
            assert!(
                table_defaults().contains_key(&format!("Actions Panel ▸ {l}")),
                "{l}"
            );
        }
    }

    #[test]
    fn a_set_changes_a_panels_key_and_clashes_stay_in_its_window() {
        let id = "Test Movie ▸ View ▸ Bandwidth Profiler";
        assert_eq!(text(&keys(id)[0]), "Ctrl+B");
        let mut d = Dialog {
            names: vec![STANDARD.into(), "Mine".into()],
            sets: BTreeMap::new(),
            removed: Vec::new(),
            set: 1,
            group: TEST_MOVIE,
            selected: Some(id.into()),
            key: 0,
            capturing: false,
            caught: parse("Ctrl+K"),
            naming: None,
            message: String::new(),
            entries: entries(TEST_MOVIE),
        };
        d.change();
        assert!(d.message.is_empty(), "{}", d.message);
        // Ctrl+L: the Test Movie window's List Objects loses it, the main window's Library
        // (Window ▸ Library) keeps it.
        d.selected = Some(id.into());
        d.caught = parse("Ctrl+L");
        d.change();
        assert!(d.message.contains("List Objects"), "{}", d.message);
        assert!(d.keys_of("Test Movie ▸ Debug ▸ List Objects").is_empty());
        activate(d.sets.get("Mine").cloned());
        let k: Vec<String> = keys(id).iter().map(text).collect();
        assert_eq!(k, ["Ctrl+L"]);
        let mut input = egui::InputState::default();
        input.modifiers = Modifiers::COMMAND;
        input.events.push(egui::Event::Key {
            key: Key::L,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        assert!(!take(&mut input, "Test Movie ▸ Debug ▸ List Objects"));
        assert!(take(&mut input, id));
        assert!(input.events.is_empty());
        activate(None);
        // Ctrl+Shift+C comes as a copy event: Collapse Selection's.
        let mut input = egui::InputState::default();
        input.modifiers = Modifiers::COMMAND | Modifiers::SHIFT;
        input.events.push(egui::Event::Copy);
        assert!(take(
            &mut input,
            "Actions Panel ▸ Code Collapse ▸ Collapse Selection"
        ));
        assert!(html(STANDARD, None).contains("<h2>Test Movie Menu Commands</h2>"));
    }

    #[test]
    fn old_ids_are_renamed() {
        assert_eq!(
            renamed("View ▸ Go To ▸ First".into()),
            "View ▸ Go to ▸ First"
        );
        assert_eq!(
            renamed("Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0".into()),
            "Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0…"
        );
        assert_eq!(renamed("Edit ▸ Copy".into()), "Edit ▸ Copy");
    }
}
