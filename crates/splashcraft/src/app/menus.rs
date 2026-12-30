//! The menus: their tables, what is enabled and ticked, and the command behind each item.

use crate::*;

/// The menu bar, as legacy 5.5 lays it out. "A ▸ B" is item B of submenu A (the full string is the
/// item's name for `menu_command` and `menu_checked`); "-" (or "A ▸ -") a separator; "A ▸ *" a
/// submenu filled when drawn (`menu_entries`' `dynamic`).
pub(crate) const MENUS: &[(&str, &[&str])] = &[
    (
        "File",
        &[
            "New…",
            "Open…",
            "Open Recent ▸ *",
            "Close",
            "Close All",
            "-",
            "Save",
            "Save As…",
            "Save as Template…",
            "Save All",
            "Revert",
            "-",
            "Import ▸ Import to Stage…",
            "Import ▸ Import to Library…",
            "Import ▸ Open External Library…",
            "Import ▸ Import Video…",
            "Import ▸ Import WebAssembly…",
            "Export ▸ Export Image…",
            "Export ▸ Export Selection…",
            "Export ▸ Export Movie…",
            "-",
            "Publish Settings…",
            "Publish Preview ▸ *",
            "Publish",
            "-",
            "ActionScript Settings…",
            "-",
            "File Info…",
            "-",
            "Quit",
        ],
    ),
    (
        "Edit",
        &[
            "Undo",
            "Redo",
            "-",
            "Cut",
            "Copy",
            "Paste in Center",
            "Paste in Place",
            "Clear",
            "-",
            "Duplicate",
            "Select All",
            "Deselect All",
            "-",
            "Find and Replace",
            "Find Next",
            "-",
            "Timeline ▸ Remove Frames",
            "Timeline ▸ -",
            "Timeline ▸ Cut Frames",
            "Timeline ▸ Copy Frames",
            "Timeline ▸ Paste Frames",
            "Timeline ▸ Clear Frames",
            "Timeline ▸ Select All Frames",
            "Timeline ▸ -",
            "Timeline ▸ Cut Layers",
            "Timeline ▸ Copy Layers",
            "Timeline ▸ Paste Layers",
            "Timeline ▸ Duplicate Layers",
            "Timeline ▸ -",
            "Timeline ▸ Copy Motion",
            "Timeline ▸ Copy Motion as ActionScript 3.0…",
            "Timeline ▸ Paste Motion",
            "Timeline ▸ Paste Motion Special…",
            "-",
            // Edit Symbols, or Edit Document inside a symbol (drawn at run time).
            "*",
            "Edit Selected",
            "Edit in Place",
            "Edit All",
            "-",
            "Preferences…",
            "Customize Tools Panel…",
            "Font Mapping…",
            "Keyboard Shortcuts…",
        ],
    ),
    (
        "View",
        &[
            "Go to ▸ First",
            "Go to ▸ Previous",
            "Go to ▸ Next",
            "Go to ▸ Last",
            "Go to ▸ -",
            "Go to ▸ *",
            "-",
            "Zoom In",
            "Zoom Out",
            "Magnification ▸ Fit in Window",
            "Magnification ▸ -",
            "Magnification ▸ 25%",
            "Magnification ▸ 50%",
            "Magnification ▸ 100%",
            "Magnification ▸ 200%",
            "Magnification ▸ 400%",
            "Magnification ▸ 800%",
            "Magnification ▸ -",
            "Magnification ▸ Show Frame",
            "Magnification ▸ Show All",
            "-",
            "Preview Mode ▸ Outlines",
            "Preview Mode ▸ Fast",
            "Preview Mode ▸ Anti-Alias",
            "Preview Mode ▸ Anti-Alias Text",
            "Preview Mode ▸ Full",
            "Pasteboard",
            "-",
            "Rulers",
            "Grid ▸ Show Grid",
            "Grid ▸ Edit Grid…",
            "Guides ▸ Show Guides",
            "Guides ▸ Lock Guides",
            "Guides ▸ -",
            "Guides ▸ Edit Guides…",
            "Guides ▸ Clear Guides",
            "Snapping ▸ Snap Align",
            "Snapping ▸ Snap to Grid",
            "Snapping ▸ Snap to Guides",
            "Snapping ▸ Snap to Pixels",
            "Snapping ▸ Snap to Objects",
            "Snapping ▸ -",
            "Snapping ▸ Edit Snapping…",
            "-",
            "Hide Edges",
            "Show Shape Hints",
            "Show Tab Order",
        ],
    ),
    (
        "Insert",
        &[
            "New Symbol…",
            "-",
            "Motion Tween",
            "Shape Tween",
            "Classic Tween",
            "-",
            "Timeline ▸ Layer",
            "Timeline ▸ Layer Folder",
            "Timeline ▸ -",
            "Timeline ▸ Frame",
            "Timeline ▸ Keyframe",
            "Timeline ▸ Blank Keyframe",
            "-",
            "Scene",
        ],
    ),
    (
        "Modify",
        &[
            "Document…",
            "-",
            "Convert to Symbol…",
            "Convert to Bitmap",
            "Break Apart",
            "-",
            "Bitmap ▸ Swap Bitmap…",
            "Bitmap ▸ Trace Bitmap…",
            "Symbol ▸ Swap Symbol…",
            "Symbol ▸ Duplicate Symbol…",
            "Shape ▸ Smooth",
            "Shape ▸ Straighten",
            "Shape ▸ Advanced Smooth…",
            "Shape ▸ Advanced Straighten…",
            "Shape ▸ Optimize…",
            "Shape ▸ -",
            "Shape ▸ Convert Lines to Fills",
            "Shape ▸ Expand Fill…",
            "Shape ▸ Soften Fill Edges…",
            "Shape ▸ -",
            "Shape ▸ Add Shape Hint",
            "Shape ▸ Remove All Hints",
            "Combine Objects ▸ Delete Envelope",
            "Combine Objects ▸ -",
            "Combine Objects ▸ Union",
            "Combine Objects ▸ Intersect",
            "Combine Objects ▸ Punch",
            "Combine Objects ▸ Crop",
            "-",
            "Timeline ▸ Distribute to Layers",
            "Timeline ▸ Layer Properties…",
            "Timeline ▸ -",
            "Timeline ▸ Reverse Frames",
            "Timeline ▸ Synchronize Symbols",
            "Timeline ▸ -",
            "Timeline ▸ Convert to Keyframes",
            "Timeline ▸ Clear Keyframe",
            "Timeline ▸ Convert to Blank Keyframes",
            "Timeline ▸ -",
            "Timeline ▸ Split Motion",
            "Timeline ▸ Join Motions",
            "-",
            "Transform ▸ Free Transform",
            "Transform ▸ Distort",
            "Transform ▸ Envelope",
            "Transform ▸ Scale",
            "Transform ▸ Rotate and Skew",
            "Transform ▸ Scale and Rotate…",
            "Transform ▸ -",
            "Transform ▸ Rotate 90° CW",
            "Transform ▸ Rotate 90° CCW",
            "Transform ▸ -",
            "Transform ▸ Flip Vertical",
            "Transform ▸ Flip Horizontal",
            "Transform ▸ -",
            "Transform ▸ Remove Transform",
            "Arrange ▸ Bring to Front",
            "Arrange ▸ Bring Forward",
            "Arrange ▸ Send Backward",
            "Arrange ▸ Send to Back",
            "Arrange ▸ -",
            "Arrange ▸ Lock",
            "Arrange ▸ Unlock All",
            "Align ▸ Left",
            "Align ▸ Horizontal Center",
            "Align ▸ Right",
            "Align ▸ -",
            "Align ▸ Top",
            "Align ▸ Vertical Center",
            "Align ▸ Bottom",
            "Align ▸ -",
            "Align ▸ Distribute Widths",
            "Align ▸ Distribute Heights",
            "Align ▸ Make Same Width",
            "Align ▸ Make Same Height",
            "Align ▸ -",
            "Align ▸ Align to Stage",
            "-",
            "Group",
            "Ungroup",
        ],
    ),
    // Font, Size, Style, Align, Letter Spacing: built from the fonts and the text's
    // settings (`properties::text_menu`).
    ("Text", &[]),
    (
        "Commands",
        &[
            "Manage Saved Commands…",
            "Get More Commands…",
            "Run Command…",
            "-",
            "Copy Font Name for ActionScript",
            "Copy Motion as XML",
            "Export Motion XML",
            "Import Motion XML",
        ],
    ),
    (
        "Control",
        &[
            "Play",
            "Rewind",
            "Go To End",
            "-",
            "Step Forward One Frame",
            "Step Backward One Frame",
            "-",
            // As legacy 5.5 has it: only the authoring tool itself can test.
            "Test Movie ▸ in SplashCraft",
            "Test Movie ▸ in AIR Debug Launcher (Desktop)",
            "Test Movie ▸ in AIR Debug Launcher (Mobile)",
            "Test Movie ▸ on Device via USB",
            "Test Movie ▸ -",
            "Test Movie ▸ Test",
            "Test Scene",
            "-",
            "Clear Publish Cache",
            "Clear Publish Cache and Test Movie",
            "-",
            "Loop Playback",
            "Play All Scenes",
            "-",
            "Enable Simple Frame Actions",
            "Enable Simple Buttons",
            "Enable Live Preview",
            "Mute Sounds",
        ],
    ),
    ("Debug", &["Debug Movie"]),
    (
        "Window",
        &[
            // Legacy 5.5's order, flat (cs55-menu resources, menu 278), with SplashCraft's Files
            // and Scripts after Project. No Debug Panels (no ActionScript debugger), Extensions or
            // Other Panels ▸ Web Services (not planned).
            "Duplicate Window",
            "-",
            "Toolbars ▸ Controller",
            "Toolbars ▸ Edit Bar",
            "Timeline",
            "Motion Editor",
            "Tools",
            "Properties",
            "Library",
            "Common Libraries ▸ *",
            "Motion Presets",
            "Project",
            "Files",
            "Scripts",
            "SWF Contents",
            "-",
            "Actions",
            "Code Snippets",
            "Behaviors",
            "Compiler Errors",
            "Movie Explorer",
            "Output",
            "-",
            "Align",
            "Color",
            "Info",
            "Swatches",
            "Transform",
            "-",
            "Components",
            "Component Inspector",
            "Other Panels ▸ Accessibility",
            "Other Panels ▸ History",
            "Other Panels ▸ Manuals",
            "Other Panels ▸ Scene",
            "Other Panels ▸ Strings",
            "Other Panels ▸ *",
            "-",
            "Workspace ▸ *",
            "Hide Panels",
        ],
    ),
    (
        "Help",
        &["SplashCraft Help", "Manuals", "About SplashCraft"],
    ),
];

/// The menu items' keyboard shortcuts (legacy 5.5's), shown beside them in each platform's style
/// (⌘⇧S on macOS, Ctrl+Shift+S elsewhere). Each one is what [`App::keys`] does: the test
/// `menu_shortcuts_are_the_keys` presses every one and checks it gives the item's command.
pub(crate) const MENU_SHORTCUTS: &[(&str, &str, egui::KeyboardShortcut)] = {
    use egui::{Key as K, KeyboardShortcut as S, Modifiers as M};
    const C: M = M::COMMAND;
    const CS: M = M::COMMAND.plus(M::SHIFT);
    const CA: M = M::COMMAND.plus(M::ALT);
    const CAS: M = M::COMMAND.plus(M::ALT).plus(M::SHIFT);
    const SH: M = M::SHIFT;
    const A: M = M::ALT;
    const N: M = M::NONE;
    &[
        ("File", "New…", S::new(C, K::N)),
        ("File", "Open…", S::new(C, K::O)),
        ("File", "Close", S::new(C, K::W)),
        ("File", "Close All", S::new(CA, K::W)),
        ("File", "Save", S::new(C, K::S)),
        ("File", "Save As…", S::new(CS, K::S)),
        // Legacy 5.5's File ▸ Import ▸ Import to Stage is ⌘R.
        ("File", "Import ▸ Import to Stage…", S::new(C, K::R)),
        ("File", "Import ▸ Open External Library…", S::new(CS, K::O)),
        ("File", "Publish Settings…", S::new(CS, K::F12)),
        ("File", "Publish", S::new(SH, K::F12)),
        ("File", "Export ▸ Export Movie…", S::new(CAS, K::S)),
        ("File", "Quit", S::new(C, K::Q)),
        ("Edit", "Undo", S::new(C, K::Z)),
        ("Edit", "Redo", S::new(C, K::Y)),
        ("Edit", "Cut", S::new(C, K::X)),
        ("Edit", "Copy", S::new(C, K::C)),
        ("Edit", "Paste in Center", S::new(C, K::V)),
        ("Edit", "Paste in Place", S::new(CS, K::V)),
        ("Edit", "Clear", S::new(N, K::Backspace)),
        ("Edit", "Duplicate", S::new(C, K::D)),
        ("Edit", "Select All", S::new(C, K::A)),
        ("Edit", "Deselect All", S::new(CS, K::A)),
        ("Edit", "Find and Replace", S::new(C, K::F)),
        ("Edit", "Find Next", S::new(N, K::F3)),
        ("Edit", "Timeline ▸ Remove Frames", S::new(SH, K::F5)),
        ("Edit", "Timeline ▸ Cut Frames", S::new(CA, K::X)),
        ("Edit", "Timeline ▸ Copy Frames", S::new(CA, K::C)),
        ("Edit", "Timeline ▸ Paste Frames", S::new(CA, K::V)),
        ("Edit", "Timeline ▸ Clear Frames", S::new(A, K::Backspace)),
        ("Edit", "Timeline ▸ Select All Frames", S::new(CA, K::A)),
        ("View", "Zoom In", S::new(C, K::Equals)),
        ("View", "Zoom Out", S::new(C, K::Minus)),
        ("View", "Magnification ▸ 100%", S::new(C, K::Num1)),
        ("View", "Magnification ▸ Show Frame", S::new(C, K::Num2)),
        ("View", "Magnification ▸ Show All", S::new(C, K::Num3)),
        ("View", "Magnification ▸ 400%", S::new(C, K::Num4)),
        ("View", "Magnification ▸ 800%", S::new(C, K::Num8)),
        ("View", "Preview Mode ▸ Outlines", S::new(CAS, K::O)),
        ("View", "Preview Mode ▸ Fast", S::new(CAS, K::F)),
        ("View", "Preview Mode ▸ Anti-Alias", S::new(CAS, K::A)),
        ("View", "Preview Mode ▸ Anti-Alias Text", S::new(CAS, K::T)),
        ("View", "Rulers", S::new(CAS, K::R)),
        ("View", "Show Shape Hints", S::new(CA, K::H)),
        ("View", "Go to ▸ First", S::new(N, K::Home)),
        ("View", "Go to ▸ Previous", S::new(N, K::PageUp)),
        ("View", "Go to ▸ Next", S::new(N, K::PageDown)),
        ("View", "Go to ▸ Last", S::new(N, K::End)),
        ("View", "Pasteboard", S::new(CS, K::W)),
        ("View", "Hide Edges", S::new(CS, K::E)),
        ("Edit", "Edit Symbols", S::new(C, K::E)),
        ("Modify", "Shape ▸ Advanced Smooth…", S::new(CAS, K::M)),
        ("Modify", "Shape ▸ Advanced Straighten…", S::new(CAS, K::N)),
        ("Modify", "Shape ▸ Optimize…", S::new(CAS, K::C)),
        ("Modify", "Transform ▸ Remove Transform", S::new(CS, K::Z)),
        ("Window", "Project", S::new(SH, K::F8)),
        ("Window", "Duplicate Window", S::new(CA, K::K)),
        ("Modify", "Shape ▸ Add Shape Hint", S::new(CS, K::H)),
        ("View", "Grid ▸ Show Grid", S::new(C, K::Quote)),
        ("View", "Guides ▸ Show Guides", S::new(C, K::Semicolon)),
        ("View", "Snapping ▸ Snap to Grid", S::new(CS, K::Quote)),
        (
            "View",
            "Snapping ▸ Snap to Guides",
            S::new(CS, K::Semicolon),
        ),
        ("View", "Snapping ▸ Snap to Objects", S::new(CS, K::U)),
        ("Insert", "New Symbol…", S::new(C, K::F8)),
        ("Insert", "Timeline ▸ Frame", S::new(N, K::F5)),
        ("Insert", "Timeline ▸ Keyframe", S::new(N, K::F6)),
        ("Insert", "Timeline ▸ Blank Keyframe", S::new(N, K::F7)),
        ("Modify", "Document…", S::new(C, K::J)),
        ("Modify", "Convert to Symbol…", S::new(N, K::F8)),
        ("Modify", "Break Apart", S::new(C, K::B)),
        (
            "Modify",
            "Timeline ▸ Distribute to Layers",
            S::new(CS, K::D),
        ),
        ("Modify", "Timeline ▸ Clear Keyframe", S::new(SH, K::F6)),
        ("Modify", "Transform ▸ Free Transform", S::new(N, K::Q)),
        ("Modify", "Transform ▸ Scale and Rotate…", S::new(CA, K::S)),
        ("Modify", "Transform ▸ Rotate 90° CW", S::new(CS, K::Num9)),
        ("Modify", "Transform ▸ Rotate 90° CCW", S::new(CS, K::Num7)),
        ("Modify", "Arrange ▸ Bring to Front", S::new(CS, K::ArrowUp)),
        ("Modify", "Arrange ▸ Bring Forward", S::new(C, K::ArrowUp)),
        ("Modify", "Arrange ▸ Send Backward", S::new(C, K::ArrowDown)),
        ("Modify", "Arrange ▸ Send to Back", S::new(CS, K::ArrowDown)),
        ("Modify", "Arrange ▸ Lock", S::new(CA, K::L)),
        ("Modify", "Arrange ▸ Unlock All", S::new(CAS, K::L)),
        ("Modify", "Align ▸ Left", S::new(CA, K::Num1)),
        ("Modify", "Align ▸ Horizontal Center", S::new(CA, K::Num2)),
        ("Modify", "Align ▸ Right", S::new(CA, K::Num3)),
        ("Modify", "Align ▸ Top", S::new(CA, K::Num4)),
        ("Modify", "Align ▸ Vertical Center", S::new(CA, K::Num5)),
        ("Modify", "Align ▸ Bottom", S::new(CA, K::Num6)),
        ("Modify", "Align ▸ Align to Stage", S::new(CA, K::Num8)),
        ("Modify", "Group", S::new(C, K::G)),
        ("Modify", "Ungroup", S::new(CS, K::G)),
        ("Control", "Play", S::new(N, K::Enter)),
        ("Control", "Rewind", S::new(SH, K::Comma)),
        ("Control", "Go To End", S::new(SH, K::Period)),
        ("Control", "Step Forward One Frame", S::new(N, K::Period)),
        ("Control", "Step Backward One Frame", S::new(N, K::Comma)),
        ("Control", "Test Movie ▸ Test", S::new(C, K::Enter)),
        ("Control", "Test Scene", S::new(CA, K::Enter)),
        ("Control", "Enable Simple Frame Actions", S::new(CA, K::F)),
        ("Control", "Enable Simple Buttons", S::new(CA, K::B)),
        ("Control", "Mute Sounds", S::new(CA, K::M)),
        ("Window", "Timeline", S::new(CA, K::T)),
        ("Window", "Properties", S::new(C, K::F3)),
        ("Window", "Library", S::new(C, K::L)),
        ("Window", "Tools", S::new(C, K::F2)),
        ("Window", "Actions", S::new(N, K::F9)),
        ("Window", "Output", S::new(N, K::F2)),
        ("Window", "Components", S::new(C, K::F7)),
        ("Window", "Compiler Errors", S::new(A, K::F2)),
        ("Window", "Movie Explorer", S::new(A, K::F3)),
        ("Window", "Component Inspector", S::new(SH, K::F7)),
        ("Window", "Align", S::new(C, K::K)),
        ("Window", "Color", S::new(SH, K::F9)),
        ("Window", "Info", S::new(C, K::I)),
        ("Window", "Swatches", S::new(C, K::F9)),
        ("Window", "Transform", S::new(C, K::T)),
        ("Window", "Other Panels ▸ Accessibility", S::new(SH, K::F11)),
        ("Window", "Other Panels ▸ History", S::new(C, K::F10)),
        ("Window", "Other Panels ▸ Scene", S::new(SH, K::F2)),
        ("Window", "Other Panels ▸ Strings", S::new(C, K::F11)),
        ("Window", "Behaviors", S::new(SH, K::F3)),
        ("Window", "Hide Panels", S::new(N, K::F4)),
        ("Help", "SplashCraft Help", S::new(N, K::F1)),
    ]
};

/// Legacy 5.5's menu bar with no document open: File, Edit, Commands, Window and Help only, File,
/// Edit and Window cut down. Edit keeps SplashCraft's Preferences items (in the Mac's application
/// menu there). `None`: the menu isn't shown.
pub(crate) fn menu_without_document<'a>(title: &str, items: &[&'a str]) -> Option<Vec<&'a str>> {
    let keep = |i: &str| match title {
        "File" => matches!(
            i,
            "New…"
                | "Open…"
                | "Open Recent ▸ *"
                | "Close"
                | "Close All"
                | "Save"
                | "Save As…"
                | "Save as Template…"
                | "Save All"
                | "Import ▸ Open External Library…"
                | "Quit"
        ),
        "Edit" => matches!(
            i,
            "Undo"
                | "Redo"
                | "Cut"
                | "Copy"
                | "Paste in Center"
                | "Paste in Place"
                | "Preferences…"
                | "Customize Tools Panel…"
                | "Font Mapping…"
                | "Keyboard Shortcuts…"
        ),
        "Window" => {
            matches!(
                i,
                "Toolbars ▸ Controller"
                    | "Tools"
                    | "Common Libraries ▸ *"
                    | "Project"
                    | "Files"
                    | "Scripts"
                    | "SWF Contents"
                    | "Workspace ▸ *"
                    | "Hide Panels"
            ) || i.starts_with("Other Panels ▸ ")
        }
        "Commands" | "Help" => true,
        _ => false,
    };
    if !matches!(title, "File" | "Edit" | "Window" | "Commands" | "Help") {
        return None;
    }
    // The items kept, a separator only between two of them.
    let mut out: Vec<&str> = Vec::new();
    for &i in items {
        if i == "-" {
            if out.last().is_some_and(|l| *l != "-") {
                out.push(i);
            }
        } else if keep(i) {
            out.push(i);
        }
    }
    if out.last() == Some(&"-") {
        out.pop();
    }
    // Legacy 5.5's names without a document: Edit's "Paste", and Controller in Window itself, after
    // Tools.
    for i in &mut out {
        if *i == "Paste in Center" {
            *i = "Paste";
        }
    }
    if let Some(k) = out.iter().position(|i| *i == "Toolbars ▸ Controller") {
        out.remove(k);
        let at = out.iter().position(|i| *i == "Tools").map_or(0, |t| t + 1);
        out.insert(at, "Controller");
    }
    Some(out)
}

/// A no-document menu name (`menu_without_document`) as the menus' own.
pub(crate) fn menu_alias<'a>(title: &str, item: &'a str) -> &'a str {
    match (title, item) {
        ("Edit", "Paste") => "Paste in Center",
        ("Window", "Controller") => "Toolbars ▸ Controller",
        _ => item,
    }
}

/// Whether a submenu (its items' prefix `sub`, "Bitmap ▸ ") has an enabled item; items
/// listed at run time (`*`) count as enabled.
pub(crate) fn submenu_enabled(items: &[&str], sub: &str, enabled: &dyn Fn(&str) -> bool) -> bool {
    items.iter().any(|&i| {
        i.strip_prefix(sub)
            .is_some_and(|r| r != "-" && (r.ends_with('*') || enabled(i)))
    })
}

pub(crate) fn menu_entries<'a>(
    ui: &mut egui::Ui,
    title: &str,
    items: &[&'a str],
    prefix: &str,
    checked: &dyn Fn(&str) -> bool,
    enabled: &dyn Fn(&str) -> bool,
    dynamic: &mut dyn FnMut(&mut egui::Ui, &str),
) -> Option<&'a str> {
    let mut picked = None;
    let mut done: Vec<&str> = Vec::new();
    for &item in items {
        let Some(rest) = item.strip_prefix(prefix) else {
            continue;
        };
        if rest == "-" {
            ui.separator();
        } else if rest == "*" || (title == "Edit" && matches!(rest, "Undo" | "Redo")) {
            // Run-time entries (Edit ▸ Undo / Redo name their step).
            dynamic(ui, item);
        } else if let Some((head, _)) = rest.split_once(" ▸ ") {
            if done.contains(&head) {
                continue;
            }
            done.push(head);
            let sub = format!("{prefix}{head} ▸ ");
            // Greyed when none of its items is enabled, as legacy 5.5's (Modify ▸ Bitmap, Symbol,
            // Transform… with nothing selected).
            let on = submenu_enabled(items, &sub, enabled);
            ui.add_enabled_ui(on, |ui| {
                ui.menu_button(head, |ui| {
                    if let Some(p) = menu_entries(ui, title, items, &sub, checked, enabled, dynamic)
                    {
                        picked = Some(p);
                    }
                })
            });
        } else {
            let mut b = egui::Button::new(rest).selected(checked(item));
            // The keyboard shortcut set's (Edit ▸ Keyboard Shortcuts…).
            if let Some(sc) = shortcuts::shown(title, menu_alias(title, item)) {
                b = b.shortcut_text(ui.ctx().format_shortcut(&sc));
            }
            if ui.add_enabled(enabled(item), b).clicked() {
                picked = Some(item);
            }
        }
    }
    picked
}

impl App {
    /// Whether a toggling menu item is on (shown highlighted).
    /// Whether a menu item can be chosen now (greyed if not), as legacy 5.5 has the Control menu;
    /// the other menus' items always can.
    pub(crate) fn menu_enabled(&self, title: &str, item: &str) -> bool {
        // A submenu's own name: enabled when one of its items is.
        let sub = format!("{item} ▸ ");
        if let Some((_, items)) = MENUS.iter().find(|(t, _)| *t == title)
            && items.iter().any(|i| i.starts_with(&sub))
        {
            return submenu_enabled(items, &sub, &|i| self.menu_enabled(title, i));
        }
        let s = self.session.as_ref();
        // No document: what legacy 5.5 shows, these greyed.
        let Some(ss) = s else {
            let item = menu_alias(title, item);
            let shown = menu_without_document(title, &[item]).is_some_and(|v| !v.is_empty());
            return shown
                && !matches!(
                    (title, item),
                    (
                        "File",
                        "Close"
                            | "Close All"
                            | "Save"
                            | "Save As…"
                            | "Save as Template…"
                            | "Save All"
                    ) | (
                        "Edit",
                        "Undo" | "Redo" | "Cut" | "Copy" | "Paste in Center" | "Paste in Place"
                    ) | ("Window", "Other Panels ▸ Scene")
                        | ("Commands", "Get More Commands…")
                );
        };
        // The selection's kinds (legacy 5.5 read with nothing, a shape, an instance, a group and a
        // text field selected).
        let m = ss.menu_selection();
        let frames = ss.frame_sel.is_some() || m.any;
        if let Some(Command::Frames(a)) = Self::menu_command(title, item)
            && !ss.frame_action_enabled(a)
        {
            return false;
        }
        // The Library's list focused: Cut, Copy and Clear act on its items; Duplicate and Import to
        // Stage are greyed (legacy 5.5).
        if self.library_focus {
            match (title, item) {
                ("Edit", "Cut" | "Copy" | "Clear") => return true,
                ("Edit", "Duplicate") | ("File", "Import ▸ Import to Stage…") => return false,
                _ => {}
            }
        }
        match (title, item) {
            // A new document can be saved, one saved and unchanged can't.
            ("File", "Save") => return ss.dirty || ss.file.is_none(),
            ("File", "Revert") => return ss.file.is_some() && ss.dirty,
            ("Edit", "Undo") => return !ss.history.done().is_empty(),
            ("Edit", "Redo") => {
                return !ss.history.undone().is_empty() || self.repeat_label().is_some();
            }
            // Greyed on an armature's parts.
            ("Edit", "Duplicate") | ("Modify", "Group" | "Convert to Bitmap")
                if ss.on_armature() =>
            {
                return false;
            }
            ("Edit", "Cut" | "Copy" | "Clear" | "Duplicate" | "Deselect All")
            | ("Modify", "Convert to Symbol…" | "Timeline ▸ Distribute to Layers") => {
                return m.any;
            }
            ("Edit", "Select All") => return m.on_frame,
            // Nothing of another program's.
            ("Edit", "Paste in Place") if self.outside_clip => return false,
            (
                "Edit",
                "Timeline ▸ Cut Frames" | "Timeline ▸ Copy Frames" | "Timeline ▸ Clear Frames",
            )
            | ("Insert", "Motion Tween" | "Classic Tween")
            | ("Modify", "Timeline ▸ Clear Keyframe") => return frames,
            ("Edit", "Timeline ▸ Paste Layers") => return ss.layer_clip.is_some(),
            ("Edit", "Timeline ▸ Copy Motion as ActionScript 3.0…") => {
                return ss.frame_action_enabled(FrameAction::CopyMotion);
            }
            ("Edit", "Edit Selected") if !m.object => return false,
            ("Edit", "Edit in Place") if !(m.instance || m.group) => return false,
            ("View", "Guides ▸ Clear Guides") => {
                return ss.timeline().is_some_and(|t| !t.guide_lines().is_empty());
            }
            ("View", "Show Shape Hints") => return ss.hints_at().is_some(),
            ("Insert", "Shape Tween") => return m.shape || ss.frame_sel.is_some(),
            ("Modify", "Break Apart") => return m.object && !m.scrollable,
            ("Modify", "Symbol ▸ Swap Symbol…") => return m.instance,
            ("Modify", "Ungroup") => return m.group || m.objects > 0 && m.shape,
            ("Modify", "Combine Objects ▸ Union") => return m.shape,
            (
                "Modify",
                "Combine Objects ▸ Intersect"
                | "Combine Objects ▸ Punch"
                | "Combine Objects ▸ Crop",
            ) => return m.objects >= 2,
            (
                "Modify",
                "Arrange ▸ Bring to Front"
                | "Arrange ▸ Bring Forward"
                | "Arrange ▸ Send Backward"
                | "Arrange ▸ Send to Back"
                | "Arrange ▸ Lock",
            ) => return m.object,
            ("Modify", "Arrange ▸ Unlock All") => return m.locked,
            ("Modify", "Transform ▸ Distort" | "Transform ▸ Envelope") if !m.shape => {
                return false;
            }
            ("Modify", i)
                if i.starts_with("Transform ▸ ") && !m.any && ss.selected_path().is_none() =>
            {
                return false;
            }
            ("Modify", i)
                if i.starts_with("Shape ▸ ")
                    && !matches!(i, "Shape ▸ Add Shape Hint" | "Shape ▸ Remove All Hints") =>
            {
                return m.shape;
            }
            _ => {}
        }
        // Several frame ranges: only the commands legacy 5.5 runs range by range.
        if let Some(s) = s
            && s.multi_frames().is_some()
        {
            match Self::menu_command(title, item) {
                Some(Command::Frames(a)) if !session::FrameAction::multi_ok(a) => return false,
                Some(Command::CopyMotionAs3) => return false,
                _ => {}
            }
        }
        match (title, item) {
            (
                "Control",
                "Play"
                | "Rewind"
                | "Go To End"
                | "Step Forward One Frame"
                | "Step Backward One Frame",
            ) => s.is_some_and(|s| s.frame_count() > 1),
            // Only the authoring tool itself can test here.
            (
                "Control",
                "Test Movie ▸ in AIR Debug Launcher (Desktop)"
                | "Test Movie ▸ in AIR Debug Launcher (Mobile)"
                | "Test Movie ▸ on Device via USB",
            ) => false,
            ("Control", "Enable Simple Frame Actions") => s.is_some_and(|s| s.as2()),
            // Inside a group these are greyed; Edit All works below the top level.
            ("Edit", "Edit Selected" | "Edit in Place") => {
                s.is_some_and(|s| s.current().group.is_none())
            }
            ("Edit", "Edit All") => s.is_some_and(|s| s.path.len() > 1),
            ("Modify", "Bitmap ▸ Trace Bitmap…") => {
                s.is_some_and(|s| s.selected_bitmap().is_some())
            }
            ("Modify", "Bitmap ▸ Swap Bitmap…") => {
                s.is_some_and(|s| s.selected_bitmap().is_some())
            }
            ("Modify", "Symbol ▸ Duplicate Symbol…") => {
                s.is_some_and(|s| s.selected_symbol().is_some())
            }
            // A motion path selected on its own: no Distort, Envelope or Remove Transform (legacy
            // 5.5).
            (
                "Modify",
                "Transform ▸ Distort" | "Transform ▸ Envelope" | "Transform ▸ Remove Transform",
            ) => !s.is_some_and(|s| s.selection.is_empty() && s.selected_path().is_some()),
            ("Modify", "Convert to Bitmap") => {
                s.is_some_and(|s| !s.selection.is_empty() || s.part().is_some())
            }
            ("Edit", "Timeline ▸ Paste Motion") => {
                s.is_some_and(|s| s.frame_action_enabled(FrameAction::PasteMotion))
            }
            ("Edit", "Timeline ▸ Paste Motion Special…") => {
                s.is_some_and(|s| s.frame_action_enabled(FrameAction::PasteMotionSpecial))
            }
            ("Modify", "Timeline ▸ Split Motion") => {
                s.is_some_and(|s| s.frame_action_enabled(FrameAction::SplitMotion))
            }
            ("Modify", "Timeline ▸ Synchronize Symbols") => {
                s.is_some_and(|s| s.frame_action_enabled(FrameAction::SyncSymbols))
            }
            ("Modify", "Timeline ▸ Join Motions") => {
                s.is_some_and(|s| s.frame_action_enabled(FrameAction::JoinMotions))
            }
            // Ticked and greyed in legacy 5.5's documents.
            ("Control", "Enable Live Preview") => false,
            // Deferred or not planned (docs/gap-analysis.md §9): the debugger, the vendor's
            // extension site.
            ("Debug", "Debug Movie") | ("Commands", "Get More Commands…") => false,
            // FXG only (not planned).
            ("File", "Export ▸ Export Selection…") => false,
            // SplashCraft applies an envelope to the shape itself: nothing keeps one to delete
            // (legacy 5.5 greys it for shapes and instances).
            ("Modify", "Combine Objects ▸ Delete Envelope") => {
                s.is_some_and(|s| s.has_envelope())
            }
            ("View", "Go to ▸ First" | "Go to ▸ Previous") => {
                s.is_some_and(|s| s.current_scene() > 0)
            }
            ("View", "Go to ▸ Next" | "Go to ▸ Last") => {
                s.is_some_and(|s| s.current_scene() + 1 < s.scene_names().len())
            }
            // On a shape tween's first keyframe; Remove All Hints where it has hints.
            ("Modify", "Shape ▸ Add Shape Hint") => {
                s.is_some_and(|s| s.hints_at().is_some_and(|a| !a.end))
            }
            ("Modify", "Shape ▸ Remove All Hints") => {
                s.is_some_and(|s| !s.shape_hint_marks().is_empty())
            }
            _ => true,
        }
    }

    pub(crate) fn menu_checked(&self, title: &str, item: &str) -> bool {
        let item = menu_alias(title, item);
        if (title, item) == ("Window", "Tools") {
            return !self.tools_hidden;
        }
        if (title, item) == ("Window", "Project") {
            return self.pane_showing(&dock::Pane::Panel(PANEL_TABS[PROJECT_TAB].0.into()));
        }
        if (title, item) == ("Window", "Files") {
            return self.pane_showing(&dock::Pane::Panel(PANEL_TABS[FILES_TAB].0.into()));
        }
        if (title, item) == ("Window", "Scripts") {
            return self.pane_showing(&dock::Pane::Panel(PANEL_TABS[SCRIPTS_TAB].0.into()));
        }
        if (title, item) == ("Window", "SWF Contents") {
            return self.pane_showing(&dock::Pane::Panel(PANEL_TABS[SWF_TAB].0.into()));
        }
        if (title, item) == ("Window", "Other Panels ▸ Manuals") {
            return self.pane_showing(&dock::Pane::Panel(PANEL_TABS[MANUALS_TAB].0.into()));
        }
        let Some(s) = &self.session else {
            return false;
        };
        let v = || ide_command::ViewSettings::of(&s.doc);
        match (title, item) {
            ("View", "Magnification ▸ Fit in Window") => s.fit_window,
            ("View", m) if m.starts_with("Preview Mode ▸ ") => {
                session::PreviewMode::ALL.iter().any(|(p, n)| {
                    *p == s.preview_mode && m.strip_prefix("Preview Mode ▸ ") == Some(*n)
                })
            }
            ("View", "Grid ▸ Show Grid") => v().grid_visible,
            ("View", "Rulers") => v().rulers,
            ("View", "Show Shape Hints") => s.show_hints,
            ("View", "Pasteboard") => s.pasteboard,
            ("View", "Hide Edges") => s.hide_edges,
            ("View", "Show Tab Order") => s.show_tab_order,
            ("Modify", "Transform ▸ Distort") => {
                s.tool == session::Tool::FreeTransform && s.distort
            }
            ("Modify", "Transform ▸ Envelope") => {
                s.tool == session::Tool::FreeTransform && s.envelope
            }
            ("Modify", "Transform ▸ Scale") => {
                s.tool == session::Tool::FreeTransform && s.ft_scale
            }
            ("Modify", "Transform ▸ Rotate and Skew") => {
                s.tool == session::Tool::FreeTransform && s.ft_rotate
            }
            ("View", "Guides ▸ Show Guides") => v().guides_visible,
            ("View", "Snapping ▸ Snap to Guides") => v().guides_snap,
            ("View", "Snapping ▸ Snap to Grid") => v().grid_snap,
            ("View", "Snapping ▸ Snap to Pixels") => v().pixel_snap,
            ("View", "Snapping ▸ Snap to Objects") => v().objects_snap,
            ("View", "Guides ▸ Lock Guides") => v().guides_locked,
            ("View", "Snapping ▸ Snap Align") => v().snap_align,
            ("Modify", "Align ▸ Align to Stage") => s.align_to_stage,
            ("Window", "Timeline") => self.pane_showing(&dock::Pane::Timeline),
            ("Window", "Output") => self.pane_showing(&dock::Pane::Output),
            ("Window", "Compiler Errors") => self.pane_showing(&dock::Pane::CompilerErrors),
            ("Window", "Hide Panels") => self.panels_hidden,
            ("Window", "Toolbars ▸ Controller") => self.controller,
            ("Window", "Toolbars ▸ Edit Bar") => self.edit_bar_shown,
            ("Window", "Motion Editor") => self.pane_showing(&dock::Pane::MotionEditor),
            ("Window", p) if PANEL_TABS.iter().any(|(_, m, _)| *m == p) => PANEL_TABS
                .iter()
                .find(|(_, m, _)| *m == p)
                .is_some_and(|(t, _, _)| self.pane_showing(&dock::Pane::Panel((*t).into()))),
            ("Control", "Enable Simple Buttons") => s.simple_buttons,
            ("Control", "Test Movie ▸ in SplashCraft") => true,
            ("Control", "Loop Playback") => self.play.looping,
            ("Control", "Play All Scenes") => self.play.all_scenes,
            ("Control", "Enable Simple Frame Actions") => self.play.frame_actions,
            ("Control", "Enable Live Preview") => true,
            ("Control", "Mute Sounds") => self.mute_sounds,
            _ => false,
        }
    }

    pub(crate) fn menu_command(title: &str, item: &str) -> Option<Command> {
        let item = menu_alias(title, item);
        Some(match (title, item) {
            ("File", "Open…") => Command::Open,
            ("Commands", "Run Command…") => Command::PickScript,
            ("Commands", "Manage Saved Commands…") => Command::ManageCommands,
            ("Commands", "Copy Font Name for ActionScript") => Command::CopyFontName,
            ("Commands", "Copy Motion as XML") => Command::CopyMotionXml,
            ("Commands", "Export Motion XML") => Command::MotionXmlFile(true),
            ("Commands", "Import Motion XML") => Command::MotionXmlFile(false),
            ("File", "New…") => Command::NewDialog,
            ("File", "Close All") => Command::CloseAll,
            ("File", "Save All") => Command::SaveAll,
            ("File", "Save as Template…") => Command::SaveAsTemplate,
            ("File", "Revert") => Command::Revert,
            ("File", "Save") => Command::Save,
            ("File", "Save As…") => Command::SaveAs,
            ("File", "Publish") => Command::Publish,
            ("File", "Export ▸ Export Image…") => Command::Export(export_ui::Kind::Image),
            ("File", "Export ▸ Export Movie…") => Command::Export(export_ui::Kind::Movie),
            ("File", "Export ▸ Export Selection…") => Command::ExportSelection,
            ("File", "Publish Settings…") => Command::PublishSettings,
            ("File", "ActionScript Settings…") => Command::ScriptSettings,
            ("Control", "Test Movie ▸ Test" | "Test Movie ▸ in SplashCraft") => {
                Command::TestMovie
            }
            ("Control", "Test Scene") => Command::TestScene,
            ("Control", "Clear Publish Cache") => Command::ClearPublishCache(false),
            ("Control", "Clear Publish Cache and Test Movie") => Command::ClearPublishCache(true),
            ("Control", "Loop Playback") => Command::PlayOption(0),
            ("Control", "Play All Scenes") => Command::PlayOption(1),
            ("Control", "Enable Simple Frame Actions") => Command::PlayOption(2),
            ("Control", "Mute Sounds") => Command::PlayOption(3),
            ("Modify", "Document…") => Command::DocumentSettings,
            ("File", "File Info…") => Command::FileInfo,
            ("File", "Import ▸ Import to Stage…") => Command::Import(true),
            ("Modify", "Convert to Symbol…") => Command::ConvertToSymbol,
            ("Modify", "Symbol ▸ Swap Symbol…") => Command::SwapSymbol,
            ("Modify", "Bitmap ▸ Swap Bitmap…") => Command::SwapBitmap,
            ("Modify", "Bitmap ▸ Trace Bitmap…") => Command::TraceBitmap,
            ("Modify", "Symbol ▸ Duplicate Symbol…") => Command::DuplicateSymbol,
            ("Modify", "Arrange ▸ Lock") => Command::Lock,
            ("Modify", "Convert to Bitmap") => Command::ConvertToBitmap,
            ("Modify", "Arrange ▸ Unlock All") => Command::UnlockAll,
            ("Modify", "Group") => Command::Group,
            ("Modify", "Ungroup") => Command::Ungroup,
            ("Modify", "Break Apart") => Command::BreakApart,
            ("Modify", "Shape ▸ Expand Fill…") => Command::ShapeDialog(false),
            ("Modify", "Arrange ▸ Bring to Front") => {
                Command::Arrange(ide_command::Arrange::Front)
            }
            ("Modify", "Arrange ▸ Bring Forward") => {
                Command::Arrange(ide_command::Arrange::Forward)
            }
            ("Modify", "Arrange ▸ Send Backward") => {
                Command::Arrange(ide_command::Arrange::Backward)
            }
            ("Modify", "Arrange ▸ Send to Back") => Command::Arrange(ide_command::Arrange::Back),
            ("Modify", "Align ▸ Align to Stage") => Command::AlignToStage,
            ("Modify", "Timeline ▸ Distribute to Layers") => Command::DistributeToLayers,
            ("Modify", "Timeline ▸ Layer Properties…") => Command::LayerProperties,
            ("Modify", "Timeline ▸ Reverse Frames") => Command::Frames(FrameAction::Reverse),
            ("Modify", "Timeline ▸ Synchronize Symbols") => {
                Command::Frames(FrameAction::SyncSymbols)
            }
            ("Help", "About SplashCraft") => Command::About,
            ("Edit", "Preferences…") => Command::Preferences,
            ("Edit", "Keyboard Shortcuts…") => Command::KeyboardShortcuts,
            ("Edit", "Customize Tools Panel…") => Command::CustomizeTools,
            ("Edit", "Font Mapping…") => Command::FontMapping,
            ("Help", "SplashCraft Help") => Command::Help,
            ("Help", "Manuals") => Command::ShowPanel(MANUALS_TAB),
            ("Modify", "Timeline ▸ Split Motion") => Command::Frames(FrameAction::SplitMotion),
            ("Modify", "Timeline ▸ Join Motions") => Command::Frames(FrameAction::JoinMotions),
            ("Frame", "Save as Motion Preset…") => Command::SaveSpanPreset,
            ("Modify", "Timeline ▸ Convert to Keyframes") => {
                Command::Frames(FrameAction::ConvertToKeyframes)
            }
            ("Modify", "Timeline ▸ Clear Keyframe") => {
                Command::Frames(FrameAction::ClearKeyframe)
            }
            ("Modify", "Timeline ▸ Convert to Blank Keyframes") => {
                Command::Frames(FrameAction::ConvertToBlankKeyframes)
            }
            ("Insert", "Timeline ▸ Layer") => {
                Command::Layer(session::LayerAction::New(ide_command::layers::Kind::Normal))
            }
            ("Insert", "Timeline ▸ Layer Folder") => {
                Command::Layer(session::LayerAction::New(ide_command::layers::Kind::Folder))
            }
            ("Insert", "New Symbol…") => Command::NewSymbol,
            ("Window", "Timeline") => Command::ShowBottom(0),
            ("Window", "Output") => Command::ShowBottom(1),
            ("Window", "Compiler Errors") => Command::ShowBottom(2),
            ("Window", "Hide Panels") => Command::HidePanels,
            ("Window", "Toolbars ▸ Controller") => Command::ToggleController,
            ("Window", "Toolbars ▸ Edit Bar") => Command::ToggleEditBar,
            ("Window", "Motion Editor") => Command::ShowBottom(3),
            ("Insert", "Scene") => Command::Panel(panels::Act::Scene(session::SceneAction::Add)),
            ("Window", p) if PANEL_TABS.iter().any(|(_, m, _)| *m == p) => {
                Command::TogglePanel(PANEL_TABS.iter().position(|(_, m, _)| *m == p)?)
            }
            ("Window", "Tools") => Command::ToggleTools,
            ("Insert", "Timeline ▸ Frame") => Command::Frames(FrameAction::InsertFrame),
            ("Insert", "Timeline ▸ Keyframe") => Command::Frames(FrameAction::InsertKeyframe),
            ("Insert", "Timeline ▸ Blank Keyframe") => {
                Command::Frames(FrameAction::InsertBlankKeyframe)
            }
            ("Insert", "Classic Tween") => Command::Frames(FrameAction::ClassicTween),
            ("Insert", "Shape Tween") => Command::Frames(FrameAction::ShapeTween),
            ("Insert", "Motion Tween") => Command::Frames(FrameAction::MotionTween),
            ("Edit", "Timeline ▸ Remove Frames") => Command::Frames(FrameAction::RemoveFrames),
            ("Edit", "Timeline ▸ Clear Frames") => Command::Frames(FrameAction::ClearFrames),
            ("Edit", "Timeline ▸ Cut Frames") => Command::Frames(FrameAction::CutFrames),
            ("Edit", "Timeline ▸ Copy Frames") => Command::Frames(FrameAction::CopyFrames),
            ("Edit", "Timeline ▸ Paste Frames") => Command::Frames(FrameAction::PasteFrames),
            ("Edit", "Timeline ▸ Select All Frames") => Command::SelectAllFrames,
            ("Edit", "Timeline ▸ Copy Motion") => Command::Frames(FrameAction::CopyMotion),
            ("Edit", "Timeline ▸ Paste Motion") => Command::Frames(FrameAction::PasteMotion),
            ("Edit", "Timeline ▸ Paste Motion Special…") => {
                Command::Frames(FrameAction::PasteMotionSpecial)
            }
            ("Edit", "Timeline ▸ Copy Motion as ActionScript 3.0…") => Command::CopyMotionAs3,
            ("Edit", "Timeline ▸ Cut Layers") => Command::Layer(session::LayerAction::Cut),
            ("Edit", "Timeline ▸ Copy Layers") => Command::Layer(session::LayerAction::Copy),
            ("Edit", "Timeline ▸ Paste Layers") => Command::Layer(session::LayerAction::Paste),
            ("Edit", "Timeline ▸ Duplicate Layers") => {
                Command::Layer(session::LayerAction::Duplicate)
            }
            ("Edit", "Select All") => Command::SelectAll,
            ("Edit", "Deselect All") => Command::DeselectAll,
            ("Edit", "Find and Replace") => Command::FindAndReplace,
            ("Edit", "Find Next") => Command::FindNext,
            ("Modify", "Transform ▸ Free Transform") => {
                Command::Tool(session::Tool::FreeTransform)
            }
            ("Modify", "Transform ▸ Distort") => Command::TransformMode {
                distort: true,
                envelope: false,
                scale: false,
                rotate: false,
            },
            ("Modify", "Transform ▸ Envelope") => Command::TransformMode {
                distort: false,
                envelope: true,
                scale: false,
                rotate: false,
            },
            ("Modify", "Transform ▸ Scale") => Command::TransformMode {
                distort: false,
                envelope: false,
                scale: true,
                rotate: false,
            },
            ("Modify", "Transform ▸ Rotate and Skew") => Command::TransformMode {
                distort: false,
                envelope: false,
                scale: false,
                rotate: true,
            },
            ("Edit", "Edit Symbols") => Command::EditSymbols,
            ("View", "Go to ▸ First") => Command::GoTo(GoTo::First),
            ("View", "Go to ▸ Previous") => Command::GoTo(GoTo::Previous),
            ("View", "Go to ▸ Next") => Command::GoTo(GoTo::Next),
            ("View", "Go to ▸ Last") => Command::GoTo(GoTo::Last),
            ("View", "Pasteboard") => Command::TogglePasteboard,
            ("View", "Hide Edges") => Command::ToggleHideEdges,
            ("View", "Show Tab Order") => Command::ToggleTabOrder,
            ("Modify", "Shape ▸ Advanced Smooth…") => Command::AdvancedSmoothDialog,
            ("Modify", "Shape ▸ Advanced Straighten…") => Command::AdvancedStraightenDialog,
            ("Window", "Duplicate Window") => Command::DuplicateWindow,
            ("Modify", "Transform ▸ Scale and Rotate…") => Command::ScaleRotateDialog,
            ("Modify", "Transform ▸ Rotate 90° CW") => {
                Command::Transform(ide_command::transform::Op::Rotate(90.0))
            }
            ("Modify", "Transform ▸ Rotate 90° CCW") => {
                Command::Transform(ide_command::transform::Op::Rotate(-90.0))
            }
            ("Modify", "Transform ▸ Flip Vertical") => {
                Command::Transform(ide_command::transform::Op::Scale(1.0, -1.0))
            }
            ("Modify", "Transform ▸ Flip Horizontal") => {
                Command::Transform(ide_command::transform::Op::Scale(-1.0, 1.0))
            }
            ("Modify", "Transform ▸ Remove Transform") => {
                Command::Transform(ide_command::transform::Op::RemoveTransform)
            }
            ("Modify", a) if a.starts_with("Align ▸ ") => {
                use ide_command::align::{Edge, Op};
                Command::Align(match &a["Align ▸ ".len()..] {
                    "Distribute Widths" => Op::Space(false),
                    "Distribute Heights" => Op::Space(true),
                    "Make Same Width" => Op::Match(true, false),
                    "Make Same Height" => Op::Match(false, true),
                    e => Op::Align(Edge::parse(&e.to_lowercase())?),
                })
            }
            ("Modify", "Shape ▸ Optimize…") => Command::OptimizeDialog,
            ("Modify", "Shape ▸ Add Shape Hint") => Command::AddShapeHint,
            ("Modify", "Shape ▸ Remove All Hints") => Command::RemoveAllHints,
            ("View", "Show Shape Hints") => Command::ToggleShapeHints,
            ("Modify", "Shape ▸ Smooth") => Command::Shape(ide_command::ShapeOp::Smooth),
            ("Modify", "Shape ▸ Straighten") => Command::Shape(ide_command::ShapeOp::Straighten),
            ("Modify", "Shape ▸ Soften Fill Edges…") => Command::ShapeDialog(true),
            ("Modify", "Combine Objects ▸ Delete Envelope") => Command::DeleteEnvelope,
            ("Modify", "Combine Objects ▸ Union") => {
                Command::Combine(ide_command::Combine::Union)
            }
            ("Modify", "Combine Objects ▸ Intersect") => {
                Command::Combine(ide_command::Combine::Intersect)
            }
            ("Modify", "Combine Objects ▸ Punch") => {
                Command::Combine(ide_command::Combine::Punch)
            }
            ("Modify", "Combine Objects ▸ Crop") => Command::Combine(ide_command::Combine::Crop),
            ("File", "Import ▸ Import to Library…") => Command::Import(false),
            ("File", "Import ▸ Open External Library…") => Command::OpenExternalLibrary,
            ("File", "Import ▸ Import Video…") => Command::ImportVideo,
            ("File", "Import ▸ Import WebAssembly…") => Command::ImportWasm,
            ("Modify", "Shape ▸ Convert Lines to Fills") => Command::ConvertLinesToFills,
            ("File", "Close") => Command::Close,
            ("File", "Quit") => Command::Quit,
            ("Edit", "Cut") => Command::Cut,
            ("Edit", "Copy") => Command::Copy,
            ("Edit", "Paste in Center") => Command::Paste(true),
            ("Edit", "Paste in Place") => Command::Paste(false),
            ("Edit", "Clear") => Command::Delete,
            ("View", "Zoom In") => Command::ZoomIn,
            ("View", "Magnification ▸ Fit in Window") => Command::Magnify(Magnify::Window),
            ("View", "Magnification ▸ Show Frame") => Command::Magnify(Magnify::Frame),
            ("View", "Magnification ▸ Show All") => Command::Magnify(Magnify::All),
            ("View", "Magnification ▸ 25%") => Command::Zoom(0.25),
            ("View", "Magnification ▸ 50%") => Command::Zoom(0.5),
            ("View", "Magnification ▸ 100%") => Command::Zoom(1.0),
            ("View", "Magnification ▸ 200%") => Command::Zoom(2.0),
            ("View", "Magnification ▸ 400%") => Command::Zoom(4.0),
            ("View", "Magnification ▸ 800%") => Command::Zoom(8.0),
            ("Edit", "Duplicate") => Command::Duplicate,
            ("View", "Grid ▸ Show Grid") => Command::ToggleView(ViewToggle::ShowGrid),
            ("View", "Grid ▸ Edit Grid…") => Command::EditGrid,
            ("View", m) if m.starts_with("Preview Mode ▸ ") => {
                match session::PreviewMode::ALL
                    .iter()
                    .find(|(_, n)| m.strip_prefix("Preview Mode ▸ ") == Some(*n))
                {
                    Some((p, _)) => Command::Preview(*p),
                    None => return None,
                }
            }
            ("View", "Rulers") => Command::ToggleView(ViewToggle::Rulers),
            ("View", "Guides ▸ Show Guides") => Command::ToggleView(ViewToggle::ShowGuides),
            ("View", "Guides ▸ Clear Guides") => Command::ClearGuides,
            ("View", "Guides ▸ Lock Guides") => Command::ToggleView(ViewToggle::LockGuides),
            ("View", "Guides ▸ Edit Guides…") => Command::EditGuides,
            ("View", "Snapping ▸ Snap Align") => Command::ToggleView(ViewToggle::SnapAlign),
            ("View", "Snapping ▸ Edit Snapping…") => Command::EditSnapping,
            ("View", "Snapping ▸ Snap to Guides") => {
                Command::ToggleView(ViewToggle::SnapToGuides)
            }
            ("View", "Snapping ▸ Snap to Grid") => Command::ToggleView(ViewToggle::SnapToGrid),
            ("View", "Snapping ▸ Snap to Pixels") => {
                Command::ToggleView(ViewToggle::SnapToPixels)
            }
            ("View", "Snapping ▸ Snap to Objects") => {
                Command::ToggleView(ViewToggle::SnapToObjects)
            }
            ("View", "Zoom Out") => Command::ZoomOut,
            ("Control", "Play") => Command::PlayStop,
            ("Control", "Rewind") => Command::Rewind,
            ("Edit", "Edit in Place") => Command::EditInPlace,
            ("Edit", "Edit Selected") => Command::EditSelected,
            ("Edit", "Edit All") => Command::EditAll,
            ("Edit", "Undo") => Command::Undo,
            ("Edit", "Redo") => Command::Redo,
            ("Control", "Go To End") => Command::End,
            ("Control", "Step Forward One Frame") => Command::Step(1),
            ("Control", "Step Backward One Frame") => Command::Step(-1),
            ("Control", "Enable Simple Buttons") => Command::SimpleButtons,
            _ => return None,
        })
    }
}
