//! Edit ▸ Preferences…: SplashCraft's own preferences, kept in the settings folder's
//! `preferences.json`: which editor opens scripts (the Scripts panel or another program),
//! the programs that open images, sounds and videos from the Files panel, and the language
//! server (on or off, its port), and the UI theme.
//!
//! A program is a command line: its words split as a shell splits them (quotes keep spaces),
//! `%f` replaced by the file, or the file added at the end when there is no `%f`. On macOS an
//! application bundle (`/Applications/X.app`) is opened with `open -a`. An empty command
//! opens the file in the program the system uses for it.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPrefs {
    /// Scripts open in the Scripts panel (else in `script_editor`).
    pub builtin_scripts: bool,
    pub script_editor: String,
    pub image_editor: String,
    pub sound_editor: String,
    pub video_editor: String,
    /// The language server runs.
    pub lsp: bool,
    pub lsp_port: u16,
    /// The UI's look.
    pub ui_theme: crate::theme::UiTheme,
    /// Legacy 5.5's General and Drawing preferences.
    pub behavior: Behavior,
    /// The global class paths and publish cache settings (`fl.packagePaths` …).
    pub paths: ScriptPaths,
    /// The Clipboard category.
    pub clipboard: ClipboardPrefs,
    /// The Text category.
    pub text: TextPrefs,
    /// ActionScript ▸ Font: the script editors' face (empty: SplashCraft's own, Hack).
    pub code_font: String,
    /// Save Default in Edit Grid, Edit Guides and Edit Snapping.
    pub view_defaults: ide_command::view_defaults::ViewDefaults,
}

/// Legacy 5.5's Text category (its preferences file's keys in brackets).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextPrefs {
    /// Font mapping default (`System_Default_Font`, `_sans`): what a missing font nothing
    /// maps is drawn and published with, the "System Default Font" of Font Mapping.
    pub mapping_default: String,
    /// Its style (`None`: the text's own; greyed for device fonts).
    pub mapping_style: Option<String>,
    /// Show Asian / right-to-left text options (`TLF_Show_Asian_Options`,
    /// `TLF_Show_RTL_Options`): TLF text's, which SplashCraft doesn't have. Kept.
    pub tlf_asian: bool,
    pub tlf_rtl: bool,
    /// Font mapping dialog: Show for missing fonts (`UseFontMappingDlg`): opening a
    /// document that uses missing fonts brings Font Mapping up.
    pub mapping_dialog: bool,
    /// Vertical text: Default text orientation (`DefaultTextOrientation`): the Text tool
    /// starts vertical (left to right), from the next launch on.
    pub vertical: bool,
    /// Right to left text flow (`RightToLeftTextFlow`) and No kerning (`NoKerning`): kept; legacy
    /// 5.5 showed no effect of either on the Text tool or new text.
    pub vertical_rtl: bool,
    pub no_kerning: bool,
    /// Input method: Text input window (`UseBottomLineIME`). Kept; the system's input
    /// method edits in place.
    pub input_window: bool,
    /// Font menus: Show font names in English (`EnglishFontNames`).
    pub english_names: bool,
    /// Show font preview (`ShowTextMenuPreview`) and its size (`TextMenuPreviewSize`, 0
    /// Small … 4 Huge, [`PREVIEW_SIZES`]).
    pub font_preview: bool,
    pub preview_size: u8,
}

impl Default for TextPrefs {
    fn default() -> Self {
        Self {
            mapping_default: "_sans".into(),
            mapping_style: None,
            tlf_asian: false,
            tlf_rtl: false,
            mapping_dialog: true,
            vertical: false,
            vertical_rtl: false,
            no_kerning: false,
            input_window: false,
            english_names: false,
            font_preview: true,
            preview_size: 1,
        }
    }
}

/// The font preview's sizes, as the Text category's menu lists them.
pub const PREVIEW_SIZES: [&str; 5] = ["Small", "Medium", "Large", "Extra Large", "Huge"];

/// The device fonts the font menus list first, in groups (Latin, then Japanese).
pub const DEVICE_FONTS: [&[&str]; 2] = [
    &["_sans", "_serif", "_typewriter"],
    &["_ゴシック", "_等幅", "_明朝"],
];

/// A font's name as the font menus show it: the Japanese device fonts' English names when Show font
/// names in English is on (legacy 5.5's `_gothic`, `_gothicMono`, `_mincho`).
pub fn menu_name(name: &str, english: bool) -> &str {
    match (name, english) {
        ("_ゴシック", true) => "_gothic",
        ("_等幅", true) => "_gothicMono",
        ("_明朝", true) => "_mincho",
        _ => name,
    }
}

/// Use ¥ key to insert \ character: a ¥ typed while the script editor `id` has the focus
/// becomes a backslash. Call it before the editor is drawn.
pub fn yen_to_backslash(ui: &egui::Ui, id: egui::Id, on: bool) {
    if !on || !ui.memory(|m| m.has_focus(id)) {
        return;
    }
    ui.input_mut(|i| {
        for e in &mut i.events {
            if let egui::Event::Text(t) = e
                && t.contains('¥')
            {
                *t = t.replace('¥', "\\");
            }
        }
    });
}

static TEXT: std::sync::RwLock<Option<TextPrefs>> = std::sync::RwLock::new(None);

/// The Text category's settings in force.
pub fn text() -> TextPrefs {
    TEXT.read().ok().and_then(|t| t.clone()).unwrap_or_default()
}

/// Puts the Text category's settings in force: Font mapping default is what missing
/// fonts nothing maps are drawn and published with.
pub fn set_text(t: &TextPrefs) {
    ide_render::fonts::set_default_substitute(&t.mapping_default, t.mapping_style.clone());
    if let Ok(mut w) = TEXT.write() {
        *w = Some(t.clone());
    }
}

static LAUNCH_VERTICAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Default text orientation as it was at launch: the Text tool of each new document starts vertical
/// (legacy 5.5 reads it only when it starts).
pub fn launch_vertical() -> bool {
    LAUNCH_VERTICAL.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_launch_vertical(on: bool) {
    LAUNCH_VERTICAL.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Legacy 5.5's Clipboard category: the bitmap Edit ▸ Copy puts on the system clipboard for other
/// programs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardPrefs {
    /// Type: 0 Bitmap 8-bit Color, 1 Bitmap 24-bit Color, 2 Bitmap 32-bit Color (alpha
    /// channel), the default.
    pub bitmap_type: u8,
    /// Resolution in dpi (72: one pixel a point).
    pub dpi: u32,
}

impl Default for ClipboardPrefs {
    fn default() -> Self {
        Self {
            bitmap_type: 2,
            dpi: 72,
        }
    }
}

/// The Clipboard category's Type menu.
pub const CLIPBOARD_TYPES: [&str; 3] = [
    "Bitmap 8-bit Color",
    "Bitmap 24-bit Color",
    "Bitmap 32-bit Color (alpha channel)",
];

/// The ActionScript 2.0 and 3.0 Settings' global paths, and the publish cache settings scripts read
/// and set (legacy 5.5's defaults). Entries are separated by `;`; `$(UserConfig)` is the settings
/// folder, `$(AppConfig)` its "ActionScript 3.0" folder's parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScriptPaths {
    /// ActionScript 2.0's class path: searched after the document's.
    pub as2_class_path: String,
    pub as3_source_path: String,
    pub as3_library_path: String,
    pub as3_external_library_path: String,
    pub flex_sdk_path: String,
    /// On, disk size (MB), memory size (MB), memory entry limit (KB). SplashCraft keeps no
    /// publish cache; the values are kept for scripts.
    pub publish_cache: (bool, u32, u32, u32),
    /// The ActionScript 2.0 Settings dialog's Export frame for classes (legacy 5.5 shows 0; kept,
    /// documents have their own).
    pub as2_export_frame: u32,
}

impl Default for ScriptPaths {
    fn default() -> Self {
        let a = ide_jsfl::edit::AppSettings::default();
        Self {
            as2_class_path: a.as2_class_path,
            as3_source_path: a.as3_source_path,
            as3_library_path: a.as3_library_path,
            as3_external_library_path: a.as3_external_library_path,
            flex_sdk_path: a.flex_sdk_path,
            publish_cache: a.publish_cache,
            as2_export_frame: 0,
        }
    }
}

impl ScriptPaths {
    /// ActionScript 2.0's global class path folders: `$(UserConfig)` expanded, `.` (the
    /// document's folder, searched anyway) and empty entries left out.
    pub fn as2_folders(&self, config: Option<&Path>) -> Vec<PathBuf> {
        self.as2_class_path
            .split(';')
            .map(str::trim)
            .filter(|e| !e.is_empty() && *e != ".")
            .filter_map(|e| match e.strip_prefix("$(UserConfig)") {
                Some(rest) => config.map(|c| c.join(rest.trim_start_matches(['/', '\\']))),
                None => Some(PathBuf::from(e)),
            })
            .collect()
    }
}

static PATHS: std::sync::RwLock<Option<ScriptPaths>> = std::sync::RwLock::new(None);

/// The script paths in force.
pub fn paths() -> ScriptPaths {
    PATHS
        .read()
        .ok()
        .and_then(|p| p.clone())
        .unwrap_or_default()
}

/// Puts `p` in force.
pub fn set_paths(p: ScriptPaths) {
    if let Ok(mut w) = PATHS.write() {
        *w = Some(p);
    }
}

/// What a script's `fl` reads of the app's settings (the app adds its recent files,
/// templates and Test Movie window).
pub fn jsfl_app() -> ide_jsfl::edit::AppSettings {
    let p = paths();
    ide_jsfl::edit::AppSettings {
        contact_sensitive: behavior().contact_sensitive,
        as2_class_path: p.as2_class_path,
        as3_source_path: p.as3_source_path,
        as3_library_path: p.as3_library_path,
        as3_external_library_path: p.as3_external_library_path,
        flex_sdk_path: p.flex_sdk_path,
        publish_cache: p.publish_cache,
        named_anchor: behavior().named_anchor,
        ..Default::default()
    }
}

/// A script's changes to the settings put in force.
pub fn take_jsfl_app(a: &ide_jsfl::edit::AppSettings) {
    let mut b = behavior();
    if b.contact_sensitive != a.contact_sensitive {
        b.contact_sensitive = a.contact_sensitive;
        set_behavior(b);
    }
    set_paths(ScriptPaths {
        as2_class_path: a.as2_class_path.clone(),
        as3_source_path: a.as3_source_path.clone(),
        as3_library_path: a.as3_library_path.clone(),
        as3_external_library_path: a.as3_external_library_path.clone(),
        flex_sdk_path: a.flex_sdk_path.clone(),
        publish_cache: a.publish_cache,
        as2_export_frame: paths().as2_export_frame,
    });
}

/// Legacy 5.5's General and Drawing preferences (its resources' dialog; defaults from its
/// preferences file: `Undo_Items` 100, `Contact_Sensitive_Selection` 1, `ToolTips` 1, the drawing
/// assistant's `Connect`/`Curve`/`Line`/`Shape`/`Tap` all "Normal", `ShowPreciseCursors`,
/// `ShowAnchorsAsSolid`, `ShowFWStylePenTrail` 0, `IKAutoSetTransformPt` 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Behavior {
    /// Undo levels (2 to 300).
    pub undo_levels: u32,
    /// Object-level Undo: a History for each scene and symbol (off: Document-level Undo).
    pub object_undo: bool,
    /// Shift select: off, a click adds to the selection without Shift.
    pub shift_select: bool,
    pub tooltips: bool,
    /// Contact-sensitive Selection and Lasso tools: a marquee selects what it touches (off:
    /// only what it encloses).
    pub contact_sensitive: bool,
    /// Span based selection: a click on a frame selects its whole keyframe span.
    pub span_select: bool,
    pub pen_preview: bool,
    pub solid_points: bool,
    pub precise_cursors: bool,
    /// Connect lines: 0 must be close, 1 normal, 2 can be distant.
    pub connect_lines: u8,
    /// Smooth curves: 0 off, 1 rough, 2 normal, 3 smooth.
    pub smooth_curves: u8,
    /// Recognize lines and shapes: 0 off, 1 strict, 2 normal, 3 tolerant.
    pub recognize_lines: u8,
    pub recognize_shapes: u8,
    /// Click accuracy: 0 strict, 1 normal, 2 tolerant.
    pub click_accuracy: u8,
    /// IK Bone tool: Auto Set Transformation Point.
    pub ik_auto_point: bool,
    /// The Auto Format category.
    pub format: ide_command::script_text::FormatOptions,
    /// The ActionScript category.
    pub script: ScriptPrefs,
    /// The Warnings category: bit `i` set turns warning `i` of [`WARNINGS`] off (its
    /// dialog's "Don't show again.").
    pub warn_off: u32,
    /// Auto-Recovery: every so many minutes a changed document's copy is written (`RECOVER_…fla`;
    /// legacy 5.5's default: on, 10 minutes).
    pub auto_recovery: bool,
    pub auto_recovery_minutes: u32,
    /// On launch (`DocOnLaunch`): 0 No Document, 1 New Document, 2 Last Documents Open, 3
    /// Welcome Screen ([`ON_LAUNCH`]).
    pub on_launch: u8,
    /// Workspace: Open test movie in tabs (`TestMovieInTabs`): Test Movie plays in a tab
    /// beside the documents, not a window of its own.
    pub test_in_tabs: bool,
    /// Edit Grid…'s Show over objects: the grid drawn over the artwork (an application setting in
    /// legacy 5.5).
    pub grid_over: bool,
    /// Auto-Collapse Icon Panels (`Autoclose_Flyout`): a panel opened from an icon column
    /// closes again when you click elsewhere.
    pub auto_collapse: bool,
    /// Show axes for 3d movie clips (`Show_3D_Axis`): a selected 3D clip shows its X, Y and
    /// Z axes.
    pub axes_3d: bool,
    /// Timeline: Named anchor on Scene (`BookmarkScenes`): each new scene's first frame (a
    /// new document's Scene 1 too) is a named anchor called after it.
    pub named_anchor: bool,
    /// Highlight color: Use layer color (else the colours by kind, `Hilite_*`, in
    /// [`HIGHLIGHTS`]' order).
    pub layer_highlight: bool,
    pub highlight: [[u8; 3]; 5],
    /// Scale Content (Modify ▸ Document's Scale content with stage): Align top left
    /// (`ScaleContentAndAlignTopLeft`; off: the content is centred on the new stage) and
    /// Include locked and hidden layers (`ScaleContentIncludingAllLayers`).
    pub scale_top_left: bool,
    pub scale_all_layers: bool,
}

/// General ▸ On launch's menu.
pub const ON_LAUNCH: [&str; 4] = [
    "No Document",
    "New Document",
    "Last Documents Open",
    "Welcome Screen",
];

/// General ▸ Highlight color's kinds, in [`Behavior::highlight`]'s order.
pub const HIGHLIGHTS: [&str; 5] = [
    "Drawing objects",
    "Drawing primitives",
    "Groups",
    "Symbols",
    "Other elements",
];

/// Legacy 5.5's Warnings category, in its order, and whether SplashCraft gives the warning (the
/// others show greyed).
pub const WARNINGS: [(&str, bool); 24] = [
    ("Warn on save for CS4 compatibility", true),
    ("Warn on URL changes in launch and edit", false),
    ("Warn on inserting frames when importing content", true),
    (
        "Warn on encoding conflicts when exporting ActionScript files",
        true,
    ),
    ("Warn on conversion of effect graphic objects", false),
    ("Warn on sites with overlapped root folder", false),
    ("Warn on behavior symbol conversion", false),
    ("Warn on symbol conversion", true),
    (
        "Warn on automatically converting from drawing object to group",
        true,
    ),
    (
        "Warn on automatically converting object to drawing object",
        true,
    ),
    ("Show incompatibility warnings on feature controls", true),
    (
        "Warn on automatically generating ActionScript classes for timelines",
        true,
    ),
    (
        "Warn on compiled clips defining ActionScript classes for symbols",
        true,
    ),
    (
        "Warn on converting multiple selection to symbol for tween",
        true,
    ),
    ("Warn on convert selection to symbol for tween", true),
    ("Warn on replacing current tween target", true),
    ("Warn on motion frame contains ActionScript", true),
    ("Warn on motion target object contains ActionScript", true),
    ("Warn on IK bones not showing", true),
    ("Warn on text needs embedded font", true),
    ("Warn on clearing SWF History when saving template", true),
    (
        "Warn on RSL preloading causes all content to download before the first frame will play",
        true,
    ),
    ("Warn on remove default value from RSL list", false),
    ("Warn on document auto-save and auto-recovery", true),
];

/// [`WARNINGS`]' entries SplashCraft gives (texts in [`crate::warnings`]).
/// Save over a file of an older format.
pub const WARN_OLD_FORMAT: usize = 0;
/// Not in [`WARNINGS`], so always asked: Save over a file of which parts couldn't be read.
pub const WARN_LEFT_OUT: usize = 31;
/// Likewise: Save over a file another program has changed.
pub const WARN_CHANGED: usize = 30;
pub const WARN_INSERT_FRAMES: usize = 2;
pub const WARN_ENCODING: usize = 3;
pub const WARN_SYMBOL_CONVERSION: usize = 7;
pub const WARN_DRAWING_TO_GROUP: usize = 8;
pub const WARN_TO_DRAWING_OBJECT: usize = 9;
/// Feature controls: on, controls the target player lacks are greyed; either way picking such a
/// setting gives legacy 5.5's alert, whose closing turns the warning back on.
pub const WARN_FEATURES: usize = 10;
pub const WARN_CLASS: usize = 11;
pub const WARN_COMPILED_CLIP: usize = 12;
pub const WARN_TWEEN_MULTIPLE: usize = 13;
pub const WARN_TWEEN_CONVERT: usize = 14;
pub const WARN_REPLACE_TARGET: usize = 15;
pub const WARN_MOTION_FRAME_SCRIPT: usize = 16;
pub const WARN_MOTION_TARGET_SCRIPT: usize = 17;
pub const WARN_IK_BONES: usize = 18;
pub const WARN_EMBED_FONT: usize = 19;
pub const WARN_TEMPLATE_HISTORY: usize = 20;
pub const WARN_RSL_PRELOAD: usize = 21;
pub const WARN_RECOVERY: usize = 23;

/// Legacy 5.5's ActionScript category: the script editors' settings (the Actions and Scripts
/// panels). Its defaults.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScriptPrefs {
    /// Automatic close brace: Return after a `{` ending its line also adds the `}`.
    pub close_brace: bool,
    /// Automatic indentation: Return keeps the line's indentation (one tab more after `{`).
    pub auto_indent: bool,
    /// A tab's width, in spaces.
    pub tab_size: u8,
    /// Code hints come up as `.` or `(` is typed (Show Code Hint works either way).
    pub code_hints: bool,
    /// How long after the typing they come up, in seconds.
    pub hint_delay: f32,
    /// The font size, in points (legacy 5.5: Monaco 10; SplashCraft's face is Hack).
    pub font_size: u8,
    /// Code coloring.
    pub coloring: bool,
    /// The colours chosen (`None`: the theme's), in [`CODE_COLORS`]' order.
    pub colors: [Option<[u8; 3]>; 6],
    /// The Text category's ActionScript Editing: Use ¥ key to insert \ character
    /// (`UseYenForBackslash`): a ¥ typed in a script editor puts a backslash.
    pub yen_backslash: bool,
    /// Code hints' Cache size, in files (legacy 5.5's class cache; kept, SplashCraft reads class
    /// files as it needs them).
    pub cache_size: u32,
    /// Open/Import: UTF-8 Encoding (else Default Encoding, the system's code page) for script files
    /// without a byte-order mark.
    pub open_utf8: bool,
    /// Save/Export: UTF-8 Encoding (UTF-8 with a byte-order mark), else Default Encoding.
    pub save_utf8: bool,
    /// Reload modified files ([`RELOAD`]): what a script open in the Scripts panel does when
    /// another program changed its file, checked as SplashCraft comes to the front.
    pub reload: u8,
}

/// Reload modified files' choices, legacy 5.5's order.
pub const RELOAD: [&str; 3] = ["Always", "Never", "Prompt"];
pub const RELOAD_ALWAYS: u8 = 0;
pub const RELOAD_NEVER: u8 = 1;
pub const RELOAD_PROMPT: u8 = 2;

/// Open/Import's and Save/Export's choices.
const ENCODINGS: [&str; 2] = ["UTF-8 Encoding", "Default Encoding"];

/// The syntax colours' labels, in [`ScriptPrefs::colors`]' order.
pub const CODE_COLORS: [&str; 6] = [
    "Foreground:",
    "Background:",
    "Keywords:",
    "Comments:",
    "Identifiers:",
    "Strings:",
];

impl ScriptPrefs {
    pub const DEFAULT: Self = Self {
        close_brace: true,
        auto_indent: true,
        tab_size: 4,
        code_hints: true,
        hint_delay: 0.0,
        font_size: 10,
        coloring: true,
        colors: [None; 6],
        yen_backslash: false,
        cache_size: 800,
        open_utf8: true,
        save_utf8: true,
        reload: RELOAD_PROMPT,
    };

    /// The editors' font: Hack at the size chosen (10 points draw at 12 pixels, as before).
    pub fn font(&self) -> egui::FontId {
        egui::FontId::new(
            f32::from(self.font_size.clamp(6, 72)) * 1.2,
            egui::FontFamily::Name(crate::theme::CODE_FONT.into()),
        )
    }

    /// Colour `i` ([`CODE_COLORS`]' order): the one chosen, else `theme`'s.
    pub fn color(&self, i: usize, theme: egui::Color32) -> egui::Color32 {
        self.colors
            .get(i)
            .copied()
            .flatten()
            .map_or(theme, |[r, g, b]| egui::Color32::from_rgb(r, g, b))
    }
}

impl Default for ScriptPrefs {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Behavior {
    pub const DEFAULT: Self = Self {
        undo_levels: 100,
        object_undo: false,
        shift_select: true,
        tooltips: true,
        contact_sensitive: true,
        span_select: false,
        pen_preview: false,
        solid_points: false,
        precise_cursors: false,
        connect_lines: 1,
        smooth_curves: 2,
        recognize_lines: 2,
        recognize_shapes: 2,
        click_accuracy: 1,
        ik_auto_point: true,
        format: ide_command::script_text::FormatOptions::DEFAULT,
        script: ScriptPrefs::DEFAULT,
        warn_off: 0,
        auto_recovery: true,
        auto_recovery_minutes: 10,
        on_launch: 3,
        test_in_tabs: false,
        grid_over: false,
        auto_collapse: true,
        axes_3d: true,
        named_anchor: false,
        layer_highlight: false,
        // Legacy 5.5's `Hilite_*_Color`s.
        highlight: [
            [0x60, 0x5C, 0xA8],
            [0xA8, 0x63, 0xA8],
            [0x1C, 0xBB, 0xB4],
            [0x00, 0xA8, 0xFF],
            [0x00, 0x66, 0xFF],
        ],
        scale_top_left: true,
        scale_all_layers: true,
    };

    /// Whether warning `i` of [`WARNINGS`] is on.
    pub fn warns(&self, i: usize) -> bool {
        self.warn_off & (1 << i) == 0
    }

    pub fn set_warns(&mut self, i: usize, on: bool) {
        if on {
            self.warn_off &= !(1 << i);
        } else {
            self.warn_off |= 1 << i;
        }
    }

    /// Click accuracy: how far from a line's middle a click selects it, in screen pixels (legacy
    /// 5.5 on a 2 px line: Strict 1, Normal 3, Tolerant 7).
    pub fn click_reach(&self) -> f64 {
        [1.0, 3.0, 7.0][usize::from(self.click_accuracy.min(2))]
    }

    /// Connect lines as a factor on the snapping reach (`ide_command::snap::REACH`, 10 screen
    /// pixels at Normal): legacy 5.5 snapped a line's start from 2 px but not 4 with Must be close,
    /// from 8 but not 11 with Normal, from 14 but not 17 with Can be distant: 3, 10 and 15 px. Its
    /// manual: it also sets snapping to objects.
    pub fn connect_factor(&self) -> f64 {
        [0.3, 1.0, 1.5][usize::from(self.connect_lines.min(2))]
    }

    /// Smooth curves as a factor on the Pencil's smoothing tolerance in Straighten mode (a noisy
    /// sine wave came out as 26, 15, 7 and 7 curves at Off, Rough, Normal and Smooth; ours 32, 14,
    /// 8 and 8 with these). Smooth mode ignores it (legacy 5.5's four results were the same).
    pub fn smooth_factor(&self) -> f64 {
        [0.6, 0.7, 1.0, 1.0][usize::from(self.smooth_curves.min(3))]
    }

    /// Recognize lines as a factor on the Pencil's straightening tolerance (0: none; in legacy
    /// 5.5 a wobbly three-part line came out as 14 curves at Off, 4 lines
    /// and a curve at Strict, 5 lines at Normal and Tolerant; ours curves at Off, then 5, 3
    /// and 3 lines).
    pub fn lines_factor(&self) -> f64 {
        [0.0, 0.75, 1.0, 1.5][usize::from(self.recognize_lines.min(3))]
    }
}

impl Default for Behavior {
    fn default() -> Self {
        Self::DEFAULT
    }
}

static BEHAVIOR: std::sync::RwLock<Behavior> = std::sync::RwLock::new(Behavior::DEFAULT);

/// The preferences' behaviour settings in force.
pub fn behavior() -> Behavior {
    BEHAVIOR.read().map(|b| *b).unwrap_or_default()
}

/// Puts `b` in force.
pub fn set_behavior(b: Behavior) {
    if let Ok(mut w) = BEHAVIOR.write() {
        *w = b;
    }
}

impl Default for AppPrefs {
    fn default() -> Self {
        Self {
            builtin_scripts: true,
            script_editor: String::new(),
            image_editor: String::new(),
            sound_editor: String::new(),
            video_editor: String::new(),
            lsp: false,
            lsp_port: ide_lsp::DEFAULT_PORT,
            ui_theme: crate::theme::UiTheme::Dark,
            behavior: Behavior::DEFAULT,
            paths: ScriptPaths::default(),
            clipboard: ClipboardPrefs::default(),
            text: TextPrefs::default(),
            code_font: String::new(),
            view_defaults: Default::default(),
        }
    }
}

fn file() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("preferences.json"))
}

impl AppPrefs {
    pub fn load() -> Self {
        #[cfg(target_arch = "wasm32")]
        let text = crate::web::stored("preferences");
        #[cfg(not(target_arch = "wasm32"))]
        let text = file().and_then(|p| std::fs::read_to_string(p).ok());
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// In the browser: kept there, for this page's address.
    #[cfg(target_arch = "wasm32")]
    pub fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        crate::web::store("preferences", &text)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self) -> Result<(), String> {
        let p = file().ok_or("No settings folder")?;
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::write_file(&p, text).map_err(|e| e.to_string())
    }
}

/// Which program a file is opened with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Script,
    Image,
    Sound,
    Video,
}

impl AppPrefs {
    pub fn command(&self, e: Editor) -> &str {
        match e {
            Editor::Script => &self.script_editor,
            Editor::Image => &self.image_editor,
            Editor::Sound => &self.sound_editor,
            Editor::Video => &self.video_editor,
        }
    }

    fn command_mut(&mut self, e: Editor) -> &mut String {
        match e {
            Editor::Script => &mut self.script_editor,
            Editor::Image => &mut self.image_editor,
            Editor::Sound => &mut self.sound_editor,
            Editor::Video => &mut self.video_editor,
        }
    }
}

/// `cmd`'s words, as a shell splits them: white space between words, quotes (`"…"`, `'…'`)
/// around words with spaces, and (outside single quotes) `\` before a character to keep it.
pub fn split_words(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = cmd.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => word.push(c),
            // On Windows a backslash is a path's.
            (_, '\\') if !cfg!(windows) => {
                if let Some(n) = chars.next() {
                    word.push(n);
                }
                in_word = true;
            }
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            (None, c) => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        out.push(word);
    }
    out
}

/// The program and arguments that open `path` with `cmd` (`None`: the system's program).
pub fn command_line(cmd: &str, path: &Path) -> Option<Vec<String>> {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return None;
    }
    let file = crate::system_path(path).display().to_string();
    // A macOS application bundle, spaces and all.
    if cfg!(target_os = "macos") && cmd.trim_end_matches('/').ends_with(".app") {
        return Some(vec!["open".into(), "-a".into(), cmd.into(), file]);
    }
    let mut words = split_words(cmd);
    if words.is_empty() {
        return None;
    }
    if words.iter().skip(1).any(|w| w.contains("%f")) {
        for w in words.iter_mut().skip(1) {
            *w = w.replace("%f", &file);
        }
    } else {
        words.push(file);
    }
    Some(words)
}

/// Opens `path` with `cmd` (see [`command_line`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn launch(cmd: &str, path: &Path) -> std::io::Result<()> {
    match command_line(cmd, path) {
        None => crate::open_with_system(path),
        Some(words) => std::process::Command::new(&words[0])
            .args(&words[1..])
            .spawn()
            .map(drop)
            .map_err(crate::not_started),
    }
}

/// What the Preferences dialog asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum PrefsAct {
    /// OK: these are the preferences now.
    Apply(Box<AppPrefs>),
    /// Browse… for this program; the choice goes to [`PrefsDialog::browsed`].
    Browse(Editor),
    /// A path list's folder or SWC button; the choice goes to [`PrefsDialog::picked`].
    BrowsePath(PathField, crate::publish_settings::PathPick),
}

/// The global path lists of the ActionScript 2.0 and 3.0 Settings dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathField {
    As2Class,
    As3Source,
    As3Library,
    As3External,
    FlexSdk,
}

/// An editable list of paths with its selected row.
#[derive(Debug, Clone, Default)]
struct PathList {
    items: Vec<String>,
    sel: Option<usize>,
}

impl PathList {
    fn of(v: &str) -> Self {
        Self {
            items: v
                .split(';')
                .filter(|e| !e.is_empty())
                .map(str::to_owned)
                .collect(),
            sel: None,
        }
    }

    fn value(&self) -> String {
        self.items
            .iter()
            .map(|e| e.trim())
            .filter(|e| !e.is_empty())
            .collect::<Vec<_>>()
            .join(";")
    }

    /// The toolbar (+ − [SWC] folder ↑ ↓, legacy 5.5's order) and the rows; a browse asked for.
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        note: &str,
        swc: bool,
    ) -> Option<crate::publish_settings::PathPick> {
        use crate::icons::{Icon, small_button};
        use crate::publish_settings::PathPick;
        let mut pick = None;
        let n = self.items.len();
        let sel = self.sel.filter(|&i| i < n);
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_button(ui, Icon::ArrowDown, false, sel.is_some_and(|i| i + 1 < n))
                    .clicked()
                    && let Some(i) = sel
                {
                    self.items.swap(i, i + 1);
                    self.sel = Some(i + 1);
                }
                if small_button(ui, Icon::ArrowUp, false, sel.is_some_and(|i| i > 0)).clicked()
                    && let Some(i) = sel
                {
                    self.items.swap(i, i - 1);
                    self.sel = Some(i - 1);
                }
                let (folder, tip) = if swc {
                    (PathPick::LibFolder(sel), "Browse to SWC folder")
                } else {
                    (PathPick::SourceFolder(sel), "Browse to path")
                };
                if small_button(ui, Icon::LibFolder, false, true)
                    .on_hover_text(tip)
                    .clicked()
                {
                    pick = Some(folder);
                }
                if swc
                    && small_button(ui, Icon::Swc, false, true)
                        .on_hover_text("Browse to SWC file")
                        .clicked()
                {
                    pick = Some(PathPick::Swc(sel));
                }
                if small_button(ui, Icon::Minus, false, sel.is_some())
                    .on_hover_text("Remove selected path")
                    .clicked()
                    && let Some(i) = sel
                {
                    self.items.remove(i);
                    self.sel = None;
                }
                if small_button(ui, Icon::Plus, false, true)
                    .on_hover_text("Add new path")
                    .clicked()
                {
                    self.items.push(String::new());
                    self.sel = Some(self.items.len() - 1);
                }
            });
        });
        egui::Frame::new()
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .inner_margin(4.0)
            .show(ui, |ui| {
                ui.set_min_size(egui::vec2(370.0, 70.0));
                egui::ScrollArea::vertical()
                    .id_salt(label)
                    .max_height(110.0)
                    .show(ui, |ui| {
                        for (i, p) in self.items.iter_mut().enumerate() {
                            let r = ui.add(
                                egui::TextEdit::singleline(p)
                                    .desired_width(360.0)
                                    .background_color(if self.sel == Some(i) {
                                        ui.visuals().selection.bg_fill
                                    } else {
                                        ui.visuals().extreme_bg_color
                                    }),
                            );
                            if r.gained_focus() || r.clicked() {
                                self.sel = Some(i);
                            }
                        }
                    });
            });
        if !note.is_empty() {
            ui.label(note);
        }
        pick
    }

    /// A browsed path: replaces the selected row's, else is added.
    fn picked(&mut self, at: Option<usize>, path: &str) {
        match at.filter(|&i| i < self.items.len()) {
            Some(i) => self.items[i] = path.to_owned(),
            None => {
                self.items.push(path.to_owned());
                self.sel = Some(self.items.len() - 1);
            }
        }
    }
}

/// Legacy 5.5's ActionScript 2.0 Settings or ActionScript 3.0 Advanced Settings (from the
/// ActionScript category's Language buttons), while open.
#[derive(Debug, Clone)]
struct LanguageDialog {
    as3: bool,
    export_frame: String,
    flex_sdk: String,
    lists: [PathList; 3],
}

impl LanguageDialog {
    fn new(as3: bool, p: &ScriptPaths) -> Self {
        Self {
            as3,
            export_frame: p.as2_export_frame.to_string(),
            flex_sdk: p.flex_sdk_path.clone(),
            lists: if as3 {
                [
                    PathList::of(&p.as3_source_path),
                    PathList::of(&p.as3_library_path),
                    PathList::of(&p.as3_external_library_path),
                ]
            } else {
                [
                    PathList::of(&p.as2_class_path),
                    PathList::default(),
                    PathList::default(),
                ]
            },
        }
    }

    fn store(&self, p: &mut ScriptPaths) {
        if self.as3 {
            p.flex_sdk_path = self.flex_sdk.trim().to_owned();
            p.as3_source_path = self.lists[0].value();
            p.as3_library_path = self.lists[1].value();
            p.as3_external_library_path = self.lists[2].value();
        } else {
            p.as2_class_path = self.lists[0].value();
            if let Ok(n) = self.export_frame.trim().parse() {
                p.as2_export_frame = n;
            }
        }
    }

    fn list_of(&mut self, f: PathField) -> Option<&mut PathList> {
        match f {
            PathField::As2Class | PathField::As3Source => Some(&mut self.lists[0]),
            PathField::As3Library => Some(&mut self.lists[1]),
            PathField::As3External => Some(&mut self.lists[2]),
            PathField::FlexSdk => None,
        }
    }

    /// Draws the dialog: `Some(true)` OK, `Some(false)` Cancel, and a browse asked for.
    fn show(
        &mut self,
        ctx: &egui::Context,
    ) -> (
        Option<bool>,
        Option<(PathField, crate::publish_settings::PathPick)>,
    ) {
        let mut done = None;
        let mut pick = None;
        let title = if self.as3 {
            "ActionScript 3.0 Advanced Settings"
        } else {
            "ActionScript 2.0 Settings"
        };
        egui::Window::new(title)
            .id(egui::Id::new("prefs language settings"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show_modal(ctx, |ui| {
                if self.as3 {
                    ui.horizontal(|ui| {
                        ui.label("Flex SDK Path:");
                        ui.add(egui::TextEdit::singleline(&mut self.flex_sdk).desired_width(260.0));
                        if crate::icons::small_button(
                            ui,
                            crate::icons::Icon::LibFolder,
                            false,
                            true,
                        )
                        .on_hover_text("Browse to Flex SDK")
                        .clicked()
                        {
                            pick = Some((
                                PathField::FlexSdk,
                                crate::publish_settings::PathPick::SourceFolder(None),
                            ));
                        }
                    });
                    ui.label("The folder containing bin, frameworks, lib and other folders.");
                    ui.separator();
                    for (k, (field, label, note, swc)) in [
                        (
                            PathField::As3Source,
                            "Source path:",
                            "Folders containing ActionScript class files.",
                            false,
                        ),
                        (
                            PathField::As3Library,
                            "Library path:",
                            "SWC files or folders containing SWC files.",
                            true,
                        ),
                        (
                            PathField::As3External,
                            "External library path:",
                            "SWC files used as runtime shared libraries.",
                            true,
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if let Some(p) = self.lists[k].show(ui, label, note, swc) {
                            pick = Some((field, p));
                        }
                        ui.separator();
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Export frame for classes:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.export_frame).desired_width(56.0),
                        );
                    });
                    if let Some(p) = self.lists[0].show(ui, "Classpath:", "", false) {
                        pick = Some((PathField::As2Class, p));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("OK").ok_clicked() {
                        done = Some(true);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        done = Some(false);
                    }
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            done = Some(false);
        }
        (done, pick)
    }
}

/// The Preferences dialog: the preferences being edited.
#[derive(Debug, Clone)]
pub struct PrefsDialog {
    draft: AppPrefs,
    port: String,
    page: Page,
    /// ActionScript 2.0 / 3.0 Settings…, while open.
    language: Option<LanguageDialog>,
    /// The Publish Cache number fields as typed.
    cache: [String; 3],
    /// The fonts the Text category's Font mapping default menu lists.
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
    /// Whether a document is open (the Undo mode's alert is given then).
    pub documents_open: bool,
    /// The Undo mode's alert, while shown.
    undo_alert: bool,
    /// An out-of-range field's alert, while shown.
    range_alert: Option<String>,
}

/// Undo levels: "Please enter a number between 2 and 300.".
const UNDO_LEVELS: crate::range_field::Range = whole(2.0, 300.0);
/// The other number fields' ranges, as their alerts give them.
const AUTO_RECOVERY: crate::range_field::Range = whole(1.0, 1440.0);
const TAB_SIZE: crate::range_field::Range = whole(1.0, 64.0);
const CACHE_SIZE: crate::range_field::Range = whole(1.0, 5000.0);
const CLIPBOARD_DPI: crate::range_field::Range = whole(72.0, 600.0);
/// Publish Cache: disk and memory cache limits, the largest memory cache entry ("between 1 and
/// 32767", "between 0 and 32767").
const CACHE_DISK: crate::range_field::Range = whole(1.0, 32767.0);
const CACHE_MEMORY: crate::range_field::Range = whole(1.0, 32767.0);
const CACHE_ENTRY: crate::range_field::Range = whole(0.0, 32767.0);

const fn whole(min: f64, max: f64) -> crate::range_field::Range {
    crate::range_field::Range {
        min,
        max,
        decimals: 0,
        unit: "",
    }
}

/// Preferences' checked number fields: their names and ranges.
const RANGE_FIELDS: [(&str, crate::range_field::Range); 5] = [
    ("prefs undo levels", UNDO_LEVELS),
    ("prefs auto-recovery", AUTO_RECOVERY),
    ("prefs tab size", TAB_SIZE),
    ("prefs cache size", CACHE_SIZE),
    ("prefs clipboard dpi", CLIPBOARD_DPI),
];

/// The dialog's categories: legacy 5.5's General and Drawing, then SplashCraft's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    ActionScript,
    AutoFormat,
    Clipboard,
    Drawing,
    Text,
    Warnings,
    PublishCache,
    SplashCraft,
}

/// The categories' tabs, in legacy 5.5's order (no PSD and AI importers: deferred).
const PAGES: [(Page, &str); 9] = [
    (Page::General, "General"),
    (Page::ActionScript, "ActionScript"),
    (Page::AutoFormat, "Auto Format"),
    (Page::Clipboard, "Clipboard"),
    (Page::Drawing, "Drawing"),
    (Page::Text, "Text"),
    (Page::Warnings, "Warnings"),
    (Page::PublishCache, "Publish Cache"),
    (Page::SplashCraft, "SplashCraft"),
];

/// A pop-up of `options`, `v` the index chosen.
fn choice(ui: &mut egui::Ui, label: &str, v: &mut u8, options: &[&str]) {
    choice_on(ui, label, v, options, None);
}

/// [`choice`], greyed with `off`'s reason when it's given.
fn choice_on(ui: &mut egui::Ui, label: &str, v: &mut u8, options: &[&str], off: Option<&str>) {
    ui.label(label);
    let r = ui
        .add_enabled_ui(off.is_none(), |ui| {
            egui::ComboBox::from_id_salt(label)
                .selected_text(options.get(usize::from(*v)).copied().unwrap_or(""))
                .show_ui(ui, |ui| {
                    for (i, o) in options.iter().enumerate() {
                        ui.selectable_value(v, i as u8, *o);
                    }
                });
        })
        .response;
    if let Some(why) = off {
        r.on_disabled_hover_text(why);
    }
    ui.end_row();
}

/// The Undo pop-up's modes (legacy 5.5's `IDC_UNDO_MODE`).
const UNDO_MODES: [&str; 2] = ["Document-level Undo", "Object-level Undo"];

/// Legacy 5.5's alert as a document is open and the Undo mode is changed (it names its IK as the
/// feature).
pub const UNDO_MODE_ALERT: &str = "Switching between document-level and object-level Undo will \
delete your current undo history.\nYour file will not change, but you will lose your current \
Undo history.\n\nObject-level Undo may not function properly with the following features:\n\n    - \
    Inverse Kinematics";

/// Legacy 5.5's General category (its resources' dialog).
fn general(ui: &mut egui::Ui, b: &mut Behavior) {
    egui::Grid::new("prefs general")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            choice(ui, "On launch:", &mut b.on_launch, &ON_LAUNCH);
            ui.label("Undo:");
            ui.vertical(|ui| {
                egui::ComboBox::from_id_salt("prefs undo mode")
                    .selected_text(UNDO_MODES[usize::from(b.object_undo)])
                    .show_ui(ui, |ui| {
                        for (i, m) in UNDO_MODES.iter().enumerate() {
                            ui.selectable_value(&mut b.object_undo, i == 1, *m);
                        }
                    });
                ui.horizontal(|ui| {
                    crate::range_field::field(
                        ui,
                        "prefs undo levels",
                        f64::from(b.undo_levels),
                        &UNDO_LEVELS,
                        40.0,
                    );
                    ui.label("levels");
                });
            });
            ui.end_row();
            ui.label("Workspace:");
            ui.vertical(|ui| {
                ui.checkbox(&mut b.test_in_tabs, "Open test movie in tabs");
                ui.checkbox(&mut b.auto_collapse, "Auto-Collapse Icon Panels");
            });
            ui.end_row();
            ui.label("Selection:");
            ui.vertical(|ui| {
                ui.checkbox(&mut b.shift_select, "Shift select");
                ui.checkbox(&mut b.tooltips, "Show tooltips");
                ui.checkbox(
                    &mut b.contact_sensitive,
                    "Contact-sensitive Selection and Lasso tools",
                );
                ui.checkbox(&mut b.axes_3d, "Show axes for 3d movie clips");
            });
            ui.end_row();
            ui.label("Timeline:");
            ui.vertical(|ui| {
                ui.checkbox(&mut b.span_select, "Span based selection");
                ui.checkbox(&mut b.named_anchor, "Named anchor on Scene");
            });
            ui.end_row();
            ui.label("Highlight color:");
            ui.vertical(|ui| {
                ui.radio_value(&mut b.layer_highlight, true, "Use layer color");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut b.layer_highlight, false, "");
                    ui.vertical(|ui| {
                        ui.add_enabled_ui(!b.layer_highlight, |ui| {
                            for (c, l) in b.highlight.iter_mut().zip(HIGHLIGHTS) {
                                ui.horizontal(|ui| {
                                    crate::swatch_popup::rgb_button(
                                        ui,
                                        c,
                                        crate::swatch_popup::PLAIN,
                                        None,
                                    );
                                    ui.label(l);
                                });
                            }
                        });
                    });
                });
            });
            ui.end_row();
            ui.label("Auto-Recovery:");
            ui.horizontal(|ui| {
                ui.checkbox(&mut b.auto_recovery, "");
                ui.add_enabled_ui(b.auto_recovery, |ui| {
                    crate::range_field::field(
                        ui,
                        "prefs auto-recovery",
                        f64::from(b.auto_recovery_minutes),
                        &AUTO_RECOVERY,
                        40.0,
                    );
                });
                ui.label("minutes");
            });
            ui.end_row();
            ui.label("Scale Content:");
            ui.vertical(|ui| {
                ui.checkbox(&mut b.scale_top_left, "Align top left");
                ui.checkbox(&mut b.scale_all_layers, "Include locked and hidden layers");
            });
            ui.end_row();
        });
}

/// Legacy 5.5's ActionScript category: Editing, Font, encodings, Reload modified files and Syntax
/// colors (the class editor greyed: legacy 5.5's other choices need another program).
fn actionscript(
    ui: &mut egui::Ui,
    s: &mut ScriptPrefs,
    font: &mut String,
    fonts: Option<&ide_render::fonts::FontDb>,
) -> Option<bool> {
    let mut language = None;
    egui::Grid::new("prefs actionscript")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Editing:");
            ui.vertical(|ui| {
                ui.checkbox(&mut s.close_brace, "Automatic close brace");
                ui.checkbox(&mut s.auto_indent, "Automatic indentation");
                ui.horizontal(|ui| {
                    ui.label("Tab size:");
                    crate::range_field::field(
                        ui,
                        "prefs tab size",
                        f64::from(s.tab_size),
                        &TAB_SIZE,
                        32.0,
                    );
                });
                ui.checkbox(&mut s.code_hints, "Code hints");
                ui.add_enabled_ui(s.code_hints, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Cache size:");
                        crate::range_field::field(
                            ui,
                            "prefs cache size",
                            f64::from(s.cache_size),
                            &CACHE_SIZE,
                            48.0,
                        );
                        ui.label("files");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Delay:");
                        ui.add(
                            egui::Slider::new(&mut s.hint_delay, 0.0..=4.0)
                                .step_by(0.5)
                                .suffix(" seconds"),
                        );
                    });
                });
            });
            ui.end_row();
            // The system's fonts, as legacy 5.5 lists them, after SplashCraft's own.
            ui.label("Font:");
            ui.horizontal(|ui| {
                let shown = if font.is_empty() {
                    BUILTIN_CODE_FONT
                } else {
                    font.as_str()
                };
                egui::ComboBox::from_id_salt("prefs code font")
                    .width(200.0)
                    .height(400.0)
                    .selected_text(shown.to_owned())
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(font.is_empty(), BUILTIN_CODE_FONT)
                            .clicked()
                        {
                            font.clear();
                        }
                        for f in fonts
                            .map(ide_render::fonts::FontDb::families)
                            .unwrap_or_default()
                        {
                            if ui.selectable_label(*font == f, &f).clicked() {
                                *font = f;
                            }
                        }
                    });
                // Legacy 5.5's size pop-up.
                const SIZES: [u8; 16] =
                    [8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72];
                egui::ComboBox::from_id_salt("prefs code size")
                    .width(48.0)
                    .selected_text(s.font_size.to_string())
                    .show_ui(ui, |ui| {
                        for v in SIZES {
                            ui.selectable_value(&mut s.font_size, v, v.to_string());
                        }
                    });
            });
            ui.end_row();
            // Style: greyed at Regular, as legacy 5.5's.
            ui.label("Style:");
            ui.add_enabled_ui(false, |ui| {
                egui::ComboBox::from_id_salt("prefs code style")
                    .width(200.0)
                    .selected_text("Regular")
                    .show_ui(ui, |_| {});
            });
            ui.end_row();
            let mut open = u8::from(!s.open_utf8);
            choice(ui, "Open/Import:", &mut open, &ENCODINGS);
            s.open_utf8 = open == 0;
            let mut save = u8::from(!s.save_utf8);
            choice(ui, "Save/Export:", &mut save, &ENCODINGS);
            s.save_utf8 = save == 0;
            choice(ui, "Reload modified files:", &mut s.reload, &RELOAD);
            // Class editor: legacy 5.5's other editor choices need another program; greyed.
            choice_on(
                ui,
                "Class editor:",
                &mut 0,
                &["SplashCraft"],
                Some("Classes are edited in SplashCraft."),
            );
            ui.label("Syntax colors:");
            ui.vertical(|ui| {
                ui.checkbox(&mut s.coloring, "Code coloring");
                let p = crate::theme::Palette::current();
                let theme = [
                    p.code_plain,
                    p.field,
                    p.code_keyword,
                    p.code_comment,
                    p.code_identifier,
                    p.code_string,
                ];
                egui::Grid::new("prefs code colors")
                    .num_columns(4)
                    .show(ui, |ui| {
                        for (i, label) in CODE_COLORS.iter().enumerate() {
                            ui.label(*label);
                            let c = s.color(i, theme[i]);
                            let mut rgb = [c.r(), c.g(), c.b()];
                            if crate::swatch_popup::rgb_button(
                                ui,
                                &mut rgb,
                                crate::swatch_popup::PLAIN,
                                None,
                            )
                            .changed()
                            {
                                s.colors[i] = Some(rgb);
                            }
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            });
            ui.end_row();
            ui.label("Language:");
            ui.vertical(|ui| {
                if ui.button("ActionScript 2.0 Settings...").clicked() {
                    language = Some(false);
                }
                if ui.button("ActionScript 3.0 Settings...").clicked() {
                    language = Some(true);
                }
            });
            ui.end_row();
        });
    ui.add_space(6.0);
    if ui.button("Reset to Defaults").clicked() {
        // The Text category's ¥ setting isn't this page's.
        *s = ScriptPrefs {
            yen_backslash: s.yen_backslash,
            ..ScriptPrefs::DEFAULT
        };
        font.clear();
    }
    language
}

/// The script editors' own font, first in ActionScript ▸ Font.
pub const BUILTIN_CODE_FONT: &str = "Hack (SplashCraft)";

/// Legacy 5.5's Clipboard category: Bitmaps' Type and Resolution.
fn clipboard(ui: &mut egui::Ui, c: &mut ClipboardPrefs) {
    ui.label("Bitmaps:");
    egui::Grid::new("prefs clipboard")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            choice(ui, "Type:", &mut c.bitmap_type, &CLIPBOARD_TYPES);
            ui.label("Resolution:");
            ui.horizontal(|ui| {
                crate::range_field::field(
                    ui,
                    "prefs clipboard dpi",
                    f64::from(c.dpi),
                    &CLIPBOARD_DPI,
                    48.0,
                );
                ui.label("dpi");
            });
            ui.end_row();
        });
    ui.add_space(4.0);
    ui.weak("Edit > Copy also puts the selection on the system clipboard as this bitmap, for other programs.");
}

/// Legacy 5.5's Publish Cache category. SplashCraft keeps no publish cache; the settings are kept
/// (and scripts read them).
fn publish_cache(ui: &mut egui::Ui, c: &mut (bool, u32, u32, u32), text: &mut [String; 3]) {
    ui.label("Caching exported fonts and sounds can reduce publish time.");
    ui.checkbox(&mut c.0, "Enable Publish Cache");
    ui.add_enabled_ui(c.0, |ui| {
        egui::Grid::new("prefs publish cache")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (k, (label, unit)) in [
                    ("Disk cache size limit:", "MB"),
                    ("Memory cache size limit:", "MB"),
                    ("Maximum size for memory cache entry:", "kB"),
                ]
                .into_iter()
                .enumerate()
                {
                    ui.label(label);
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut text[k]).desired_width(56.0));
                        ui.label(unit);
                    });
                    if let Ok(n) = text[k].trim().parse::<u32>() {
                        match k {
                            0 => c.1 = n,
                            1 => c.2 = n,
                            _ => c.3 = n,
                        }
                    }
                    ui.end_row();
                }
            });
    });
}

/// Legacy 5.5's Auto Format category: its six options, a preview of legacy 5.5's own sample and
/// Reset to Defaults.
fn auto_format(ui: &mut egui::Ui, o: &mut ide_command::script_text::FormatOptions) {
    ui.checkbox(
        &mut o.brace_control,
        "Insert { on line after if, for, switch, while, etc.",
    );
    ui.checkbox(
        &mut o.brace_function,
        "Insert { on line after function, class, and interface keywords",
    );
    ui.checkbox(&mut o.no_cuddle, "Don't cuddle } and else");
    ui.checkbox(
        &mut o.call_space,
        "Insert space after function name in function calls",
    );
    ui.checkbox(&mut o.op_spaces, "Insert spaces around operators");
    ui.checkbox(&mut o.keep_comments, "Don't format multiline comments");
    ui.add_space(6.0);
    ui.label("Preview:");
    let preview = ide_command::script_text::auto_format_with(
        "function f(x){if(x<=0){return 1;}else{return x*f(x-1);}}",
        o,
        false,
    )
    .replace('\t', "  ");
    egui::Frame::default()
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .inner_margin(4.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(preview).monospace());
        });
    ui.add_space(6.0);
    if ui.button("Reset to Defaults").clicked() {
        *o = ide_command::script_text::FormatOptions::DEFAULT;
    }
}

/// Legacy 5.5's Text category: `fonts` fills the Font mapping default menu.
fn text_page(
    ui: &mut egui::Ui,
    t: &mut TextPrefs,
    script: &mut ScriptPrefs,
    fonts: Option<&ide_render::fonts::FontDb>,
) {
    let device = DEVICE_FONTS
        .iter()
        .any(|g| g.contains(&t.mapping_default.as_str()));
    let styles: Vec<String> = match fonts {
        Some(db) if !device => db
            .styles(&t.mapping_default)
            .iter()
            .map(|f| f.style.clone())
            .collect(),
        _ => Vec::new(),
    };
    egui::Grid::new("prefs text")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Font mapping default:");
            egui::ComboBox::from_id_salt("prefs mapping default")
                .width(200.0)
                .height(360.0)
                .selected_text(menu_name(&t.mapping_default, t.english_names))
                .show_ui(ui, |ui| {
                    let mut pick = None;
                    for (k, group) in DEVICE_FONTS.iter().enumerate() {
                        if k > 0 {
                            ui.separator();
                        }
                        for f in *group {
                            let on = t.mapping_default == *f;
                            if ui.selectable_label(on, menu_name(f, t.english_names)).clicked() {
                                pick = Some((*f).to_owned());
                            }
                        }
                    }
                    if let Some(db) = fonts {
                        ui.separator();
                        for f in db.families() {
                            if ui.selectable_label(t.mapping_default == f, &f).clicked() {
                                pick = Some(f);
                            }
                        }
                    }
                    if let Some(f) = pick
                        && f != t.mapping_default
                    {
                        // A font's first style; none for a device font (its menu greyed).
                        t.mapping_style = fonts
                            .and_then(|db| db.styles(&f).first().map(|x| x.style.clone()))
                            .filter(|_| !DEVICE_FONTS.iter().any(|g| g.contains(&f.as_str())));
                        t.mapping_default = f;
                    }
                });
            ui.end_row();
            ui.label("Style:");
            ui.add_enabled_ui(!styles.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("prefs mapping style")
                    .width(200.0)
                    .selected_text(t.mapping_style.clone().unwrap_or_default())
                    .show_ui(ui, |ui| {
                        for st in &styles {
                            let on = t.mapping_style.as_ref() == Some(st);
                            if ui.selectable_label(on, st).clicked() {
                                t.mapping_style = Some(st.clone());
                            }
                        }
                    });
            });
            ui.end_row();
            let tlf = "For TLF text, which SplashCraft doesn't have.";
            ui.label("");
            ui.vertical(|ui| {
                ui.add_enabled(false, egui::Checkbox::new(&mut t.tlf_asian, "Show Asian text options"))
                    .on_disabled_hover_text(tlf);
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(&mut t.tlf_rtl, "Show right-to-left text options"),
                )
                .on_disabled_hover_text(tlf);
            });
            ui.end_row();
            ui.label("Font mapping dialog:");
            ui.checkbox(&mut t.mapping_dialog, "Show for missing fonts")
                .on_hover_text("Opening a document that uses fonts this computer lacks brings up Font Mapping.");
            ui.end_row();
            ui.label("Vertical text:");
            ui.vertical(|ui| {
                ui.checkbox(&mut t.vertical, "Default text orientation")
                    .on_hover_text("The Text tool starts vertical, from the next launch on.");
                ui.checkbox(&mut t.vertical_rtl, "Right to left text flow");
                ui.checkbox(&mut t.no_kerning, "No kerning");
            });
            ui.end_row();
            ui.label("Input method:");
            ui.checkbox(&mut t.input_window, "Text input window");
            ui.end_row();
            ui.label("ActionScript Editing:");
            ui.checkbox(&mut script.yen_backslash, "Use ¥ key to insert \\ character");
            ui.end_row();
            ui.label("Font menus:");
            ui.vertical(|ui| {
                ui.checkbox(&mut t.english_names, "Show font names in English");
                ui.checkbox(&mut t.font_preview, "Show font preview");
                ui.add_enabled_ui(t.font_preview, |ui| {
                    egui::ComboBox::from_id_salt("prefs preview size")
                        .selected_text(PREVIEW_SIZES[usize::from(t.preview_size.min(4))])
                        .show_ui(ui, |ui| {
                            for (i, l) in PREVIEW_SIZES.iter().enumerate() {
                                ui.selectable_value(&mut t.preview_size, i as u8, *l);
                            }
                        });
                });
            });
            ui.end_row();
        });
}

/// Legacy 5.5's Warnings category: its list, the warnings SplashCraft doesn't give greyed.
fn warnings(ui: &mut egui::Ui, b: &mut Behavior) {
    for (i, (label, given)) in WARNINGS.iter().enumerate() {
        let mut on = b.warns(i);
        let r = ui.add_enabled(*given, egui::Checkbox::new(&mut on, *label));
        if r.changed() {
            b.set_warns(i, on);
        }
        r.on_disabled_hover_text("SplashCraft doesn't give this warning.");
    }
}

/// Legacy 5.5's Drawing category: Pen tool, the drawing settings, IK Bone tool.
fn drawing(ui: &mut egui::Ui, b: &mut Behavior) {
    egui::Grid::new("prefs drawing")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Pen tool:");
            ui.vertical(|ui| {
                ui.checkbox(&mut b.pen_preview, "Show pen preview");
                ui.checkbox(&mut b.solid_points, "Show solid points");
                ui.checkbox(&mut b.precise_cursors, "Show precise cursors");
            });
            ui.end_row();
            choice(
                ui,
                "Connect lines:",
                &mut b.connect_lines,
                &["Must be close", "Normal", "Can be distant"],
            );
            choice(
                ui,
                "Smooth curves:",
                &mut b.smooth_curves,
                &["Off", "Rough", "Normal", "Smooth"],
            );
            choice(
                ui,
                "Recognize lines:",
                &mut b.recognize_lines,
                &["Off", "Strict", "Normal", "Tolerant"],
            );
            choice(
                ui,
                "Recognize shapes:",
                &mut b.recognize_shapes,
                &["Off", "Strict", "Normal", "Tolerant"],
            );
            choice(
                ui,
                "Click accuracy:",
                &mut b.click_accuracy,
                &["Strict", "Normal", "Tolerant"],
            );
            ui.label("IK Bone tool:");
            ui.checkbox(&mut b.ik_auto_point, "Auto Set Transformation Point");
            ui.end_row();
        });
}

impl PrefsDialog {
    pub fn new(p: &AppPrefs) -> Self {
        let mut draft = p.clone();
        // The paths in force (scripts may have changed them).
        draft.paths = paths();
        let c = draft.paths.publish_cache;
        Self {
            port: p.lsp_port.to_string(),
            cache: [c.1.to_string(), c.2.to_string(), c.3.to_string()],
            draft,
            page: Page::General,
            language: None,
            fonts: None,
            documents_open: false,
            undo_alert: false,
            range_alert: None,
        }
    }

    /// The fonts the Text category lists.
    pub fn with_fonts(mut self, fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>) -> Self {
        self.fonts = fonts;
        self
    }

    /// A path list's browse answered.
    pub fn picked(&mut self, f: PathField, pick: crate::publish_settings::PathPick, path: &Path) {
        use crate::publish_settings::PathPick;
        let Some(d) = &mut self.language else { return };
        let path = path.to_string_lossy();
        if f == PathField::FlexSdk {
            d.flex_sdk = path.into_owned();
            return;
        }
        let at = match pick {
            PathPick::Swc(at) | PathPick::LibFolder(at) | PathPick::SourceFolder(at) => at,
            PathPick::PreloaderSwf | PathPick::Destination(_) | PathPick::Palette(_) => None,
        };
        if let Some(l) = d.list_of(f) {
            l.picked(at, &path);
        }
    }

    /// Shows the category named `name` (as its tab reads), if there is one.
    pub fn show_page(&mut self, name: &str) {
        if let Some((p, _)) = PAGES.iter().find(|(_, l)| l.eq_ignore_ascii_case(name)) {
            self.page = *p;
        }
    }

    /// The theme chosen so far (shown while the dialog is open).
    pub fn theme(&self) -> crate::theme::UiTheme {
        self.draft.ui_theme
    }

    pub fn browsed(&mut self, e: Editor, path: &Path) {
        let mut s = path.display().to_string();
        if s.contains(char::is_whitespace) && !cfg!(target_os = "macos") {
            s = format!("\"{s}\"");
        }
        *self.draft.command_mut(e) = s;
    }

    /// The checked number fields' values into the draft, or the first one's alert (in the dialog's
    /// order, as legacy 5.5 checks them).
    fn take_ranges(&mut self, ctx: &egui::Context) -> Result<(), String> {
        use crate::range_field::take;
        let d = &mut self.draft;
        let n = |v: f64| v.round() as u32;
        d.behavior.undo_levels = n(take(
            ctx,
            RANGE_FIELDS[0].0,
            f64::from(d.behavior.undo_levels),
            &UNDO_LEVELS,
        )?);
        if d.behavior.auto_recovery {
            d.behavior.auto_recovery_minutes = n(take(
                ctx,
                RANGE_FIELDS[1].0,
                f64::from(d.behavior.auto_recovery_minutes),
                &AUTO_RECOVERY,
            )?);
        }
        d.behavior.script.tab_size = n(take(
            ctx,
            RANGE_FIELDS[2].0,
            f64::from(d.behavior.script.tab_size),
            &TAB_SIZE,
        )?) as u8;
        if d.behavior.script.code_hints {
            d.behavior.script.cache_size = n(take(
                ctx,
                RANGE_FIELDS[3].0,
                f64::from(d.behavior.script.cache_size),
                &CACHE_SIZE,
            )?);
        }
        d.clipboard.dpi = n(take(
            ctx,
            RANGE_FIELDS[4].0,
            f64::from(d.clipboard.dpi),
            &CLIPBOARD_DPI,
        )?);
        // Publish Cache's fields, while it is on.
        if d.paths.publish_cache.0 {
            let mut v = [0u32; 3];
            for (k, r) in [CACHE_DISK, CACHE_MEMORY, CACHE_ENTRY].iter().enumerate() {
                v[k] = n(r.parse(&self.cache[k]).ok_or_else(|| r.message())?);
            }
            let c = &mut d.paths.publish_cache;
            (c.1, c.2, c.3) = (v[0], v[1], v[2]);
        }
        Ok(())
    }

    /// Draws the dialog; `lsp` is the language server's state as a line of text. `None`
    /// while it stays open, else whether it closed with an act.
    pub fn show(&mut self, ctx: &egui::Context, lsp: &str) -> Option<Option<PrefsAct>> {
        let mut open = true;
        let mut out: Option<Option<PrefsAct>> = None;
        egui::Window::new("Preferences")
            .id(egui::Id::new("app preferences"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show_modal(ctx, |ui| {
                let mut port_ok = true;
                // Legacy 5.5's layout: the categories listed on the left, the page's title over it
                // on the right.
                ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label("Category");
                    egui::Frame::new()
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .fill(ui.visuals().extreme_bg_color)
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(120.0, 360.0));
                            for (p, l) in PAGES {
                                ui.selectable_value(&mut self.page, p, l);
                            }
                        });
                });
                ui.vertical(|ui| {
                ui.set_width(460.0);
                let title = PAGES.iter().find(|(p, _)| *p == self.page).map_or("", |(_, l)| l);
                ui.label(title);
                ui.separator();
                match self.page {
                    Page::General => {
                        let mode = self.draft.behavior.object_undo;
                        general(ui, &mut self.draft.behavior);
                        // Given as the mode is picked, not on OK.
                        if mode != self.draft.behavior.object_undo && self.documents_open {
                            self.undo_alert = true;
                        }
                    }
                    Page::ActionScript => {
                        if let Some(as3) = actionscript(
                            ui,
                            &mut self.draft.behavior.script,
                            &mut self.draft.code_font,
                            self.fonts.as_deref(),
                        ) {
                            self.language = Some(LanguageDialog::new(as3, &self.draft.paths));
                        }
                    }
                    Page::Clipboard => clipboard(ui, &mut self.draft.clipboard),
                    Page::PublishCache => publish_cache(
                        ui,
                        &mut self.draft.paths.publish_cache,
                        &mut self.cache,
                    ),
                    Page::AutoFormat => auto_format(ui, &mut self.draft.behavior.format),
                    Page::Drawing => drawing(ui, &mut self.draft.behavior),
                    Page::Text => text_page(
                        ui,
                        &mut self.draft.text,
                        &mut self.draft.behavior.script,
                        self.fonts.as_deref(),
                    ),
                    Page::Warnings => warnings(ui, &mut self.draft.behavior),
                    Page::SplashCraft => {
                ui.heading("Appearance");
                ui.horizontal(|ui| {
                    ui.label("Theme:");
                    for t in crate::theme::UiTheme::ALL {
                        ui.radio_value(&mut self.draft.ui_theme, t, t.label());
                    }
                });
                // The rest is programs, files and sockets: none in a browser.
                if !cfg!(target_arch = "wasm32") {
                ui.add_space(8.0);
                ui.heading("Scripts");
                ui.radio_value(
                    &mut self.draft.builtin_scripts,
                    true,
                    "Edit scripts in the Scripts panel",
                );
                ui.radio_value(
                    &mut self.draft.builtin_scripts,
                    false,
                    "Edit scripts in another program:",
                );
                let builtin = self.draft.builtin_scripts;
                if let Some(e) = ui
                    .add_enabled_ui(!builtin, |ui| self.program_row(ui, Editor::Script, ""))
                    .inner
                {
                    out = Some(Some(PrefsAct::Browse(e)));
                }
                ui.add_space(8.0);
                ui.heading("Files panel");
                ui.weak("Double-clicking a file opens it with these programs. Leave one empty for the system's.");
                egui::Grid::new("prefs programs")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (e, label) in [
                            (Editor::Image, "Images:"),
                            (Editor::Sound, "Sounds:"),
                            (Editor::Video, "Video:"),
                        ] {
                            ui.label(label);
                            if let Some(e) = self.program_row(ui, e, label) {
                                out = Some(Some(PrefsAct::Browse(e)));
                            }
                            ui.end_row();
                        }
                    });
                ui.weak("A program is a command line; %f stands for the file (added at the end without it).");
                ui.add_space(8.0);
                ui.heading("Language server");
                ui.checkbox(
                    &mut self.draft.lsp,
                    "Check ActionScript for other editors (Language Server Protocol over TCP)",
                );
                ui.add_enabled_ui(self.draft.lsp, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Port:");
                        ui.add(egui::TextEdit::singleline(&mut self.port).desired_width(60.0));
                        match self.port.trim().parse::<u16>() {
                            Ok(p) if p > 0 => self.draft.lsp_port = p,
                            _ => {
                                port_ok = false;
                                ui.colored_label(crate::theme::Palette::current().error, "1 to 65535");
                            }
                        }
                        ui.weak(format!("(default {})", ide_lsp::DEFAULT_PORT));
                    });
                    ui.weak(format!(
                        "Clients on this computer connect to 127.0.0.1:{}.",
                        self.draft.lsp_port
                    ));
                });
                ui.label(lsp);
                }
                    }
                }
                });
                });
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ok = ui.add_enabled(port_ok || !self.draft.lsp, egui::Button::new("OK"));
                        if ok.ok_clicked() {
                            // A level count out of range: legacy 5.5's alert, the dialog left open
                            // with what was typed.
                            match self.take_ranges(ui.ctx()) {
                                Ok(()) => {
                                    out =
                                        Some(Some(PrefsAct::Apply(Box::new(self.draft.clone()))));
                                }
                                Err(m) => self.range_alert = Some(m),
                            }
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            out = Some(None);
                        }
                    });
                });
            });
        if let Some(d) = &mut self.language {
            let (done, pick) = d.show(ctx);
            match done {
                Some(true) => {
                    d.store(&mut self.draft.paths);
                    self.language = None;
                }
                Some(false) => self.language = None,
                None => {}
            }
            if let Some((f, p)) = pick
                && out.is_none()
            {
                out = Some(Some(PrefsAct::BrowsePath(f, p)));
            }
        }
        if let Some(m) = &self.range_alert {
            let mut ok = false;
            crate::modal::alert(ctx, "prefs range alert", |ui| {
                ui.set_max_width(420.0);
                ui.label(m.as_str());
                ui.vertical_centered(|ui| ok = ui.button("OK").only_clicked());
            });
            if ok {
                self.range_alert = None;
            }
            return None;
        }
        if self.undo_alert {
            let mut ok = false;
            crate::modal::alert(ctx, "prefs undo alert", |ui| {
                ui.set_max_width(420.0);
                ui.label(UNDO_MODE_ALERT);
                ui.vertical_centered(|ui| ok = ui.button("OK").only_clicked());
            });
            if ok {
                self.undo_alert = false;
            }
            // The dialog waits for it.
            return None;
        }
        if !open || out.is_some() {
            for (name, _) in RANGE_FIELDS {
                crate::range_field::forget(ctx, name);
            }
        }
        if !open {
            return Some(None);
        }
        out
    }

    /// A program's command field and Browse… button; the editor to browse for.
    fn program_row(&mut self, ui: &mut egui::Ui, e: Editor, label: &str) -> Option<Editor> {
        let mut browse = None;
        ui.horizontal(|ui| {
            let hint = if e == Editor::Script {
                "Command, e.g. code --goto %f"
            } else {
                "System default"
            };
            ui.add(
                egui::TextEdit::singleline(self.draft.command_mut(e))
                    .hint_text(hint)
                    .desired_width(320.0),
            )
            .on_hover_text(label);
            if ui.button("Browse…").clicked() {
                browse = Some(e);
            }
        });
        browse
    }
}

#[cfg(test)]
mod tests {
    /// Out-of-range numbers at OK: legacy 5.5's alerts; in range, the value taken.
    #[test]
    fn number_fields_alert_as_legacy() {
        let ctx = egui::Context::default();
        let typed = |name: &str, t: &str| {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(("range-field", name)), t.to_owned()))
        };
        let mut d = PrefsDialog::new(&AppPrefs::default());
        for (name, text, alert) in [
            ("prefs undo levels", "9999", "between 2 and 300."),
            ("prefs auto-recovery", "0", "between 1 and 1440."),
            ("prefs tab size", "0", "between 1 and 64."),
            ("prefs cache size", "0", "between 1 and 5000."),
            ("prefs clipboard dpi", "0", "between 72 and 600."),
        ] {
            typed(name, text);
            let e = d.take_ranges(&ctx).unwrap_err();
            assert_eq!(e, format!("Please enter a number {alert}"), "{name}");
            for (n, _) in RANGE_FIELDS {
                crate::range_field::forget(&ctx, n);
            }
        }
        // Publish Cache.
        d.draft.paths.publish_cache.0 = true;
        for (k, text, alert) in [
            (0, "99999999", "between 1 and 32767."),
            (1, "0", "between 1 and 32767."),
            (2, "99999999", "between 0 and 32767."),
        ] {
            let keep = d.cache.clone();
            d.cache[k] = text.into();
            assert_eq!(
                d.take_ranges(&ctx).unwrap_err(),
                format!("Please enter a number {alert}")
            );
            d.cache = keep;
        }
        d.cache = ["300".into(), "12".into(), "0".into()];
        typed("prefs undo levels", "250");
        typed("prefs tab size", "8");
        assert_eq!(d.take_ranges(&ctx), Ok(()));
        assert_eq!(d.draft.paths.publish_cache, (true, 300, 12, 0));
        assert_eq!(d.draft.behavior.undo_levels, 250);
        assert_eq!(d.draft.behavior.script.tab_size, 8);
    }

    use super::*;

    #[test]
    fn splits_like_a_shell() {
        assert_eq!(
            split_words(r#"code  --goto "%f"  'a b' c\ d"#),
            ["code", "--goto", "%f", "a b", "c d"]
        );
        assert_eq!(split_words(r#""""#), [""]);
        assert!(split_words("  ").is_empty());
    }

    #[test]
    fn command_lines() {
        let p = Path::new("/tmp/a b.png");
        assert_eq!(command_line("", p), None);
        assert_eq!(command_line("gimp", p).unwrap(), ["gimp", "/tmp/a b.png"]);
        assert_eq!(
            command_line("ed --file=%f -x", p).unwrap(),
            ["ed", "--file=/tmp/a b.png", "-x"]
        );
    }

    /// Older preferences files get legacy 5.5's defaults for its General and Drawing settings (its
    /// preferences file: 100 undo levels, contact-sensitive selection, every drawing setting
    /// Normal, pen preview and solid points off).
    #[test]
    fn language_settings_edit_the_global_paths() {
        // Legacy 5.5's defaults: AS2 ".;$(UserConfig)/Classes", AS3 lists empty.
        let mut p = ScriptPaths::default();
        let mut d = LanguageDialog::new(false, &p);
        assert_eq!(d.lists[0].items, [".", "$(UserConfig)/Classes"]);
        d.lists[0].sel = Some(1);
        d.lists[0].picked(None, "/x/classes");
        d.lists[0].items.swap(0, 2);
        d.store(&mut p);
        assert_eq!(p.as2_class_path, "/x/classes;$(UserConfig)/Classes;.");
        let mut d = LanguageDialog::new(true, &p);
        assert!(d.lists.iter().all(|l| l.items.is_empty()));
        d.lists[1].picked(None, "/libs/a.swc");
        d.lists[1].items.push("  ".into());
        d.flex_sdk = "/sdk".into();
        d.store(&mut p);
        assert_eq!(
            (
                p.as3_library_path.as_str(),
                p.as3_source_path.as_str(),
                p.flex_sdk_path.as_str()
            ),
            ("/libs/a.swc", "", "/sdk")
        );
    }

    #[test]
    fn behavior_defaults_as_legacy() {
        let p: AppPrefs = serde_json::from_str(r#"{"ui_theme":"dark"}"#).unwrap();
        let b = p.behavior;
        assert_eq!(b, Behavior::DEFAULT);
        assert_eq!(b.undo_levels, 100);
        assert!(b.shift_select && b.tooltips && b.contact_sensitive && b.ik_auto_point);
        assert!(!b.span_select && !b.pen_preview && !b.solid_points && !b.precise_cursors);
        assert_eq!(
            (
                b.click_reach(),
                b.connect_factor(),
                b.smooth_factor(),
                b.lines_factor()
            ),
            (3.0, 1.0, 1.0, 1.0)
        );
        // A partial block keeps the rest's defaults.
        let p: AppPrefs = serde_json::from_str(r#"{"behavior":{"undo_levels":7}}"#).unwrap();
        assert_eq!(p.behavior.undo_levels, 7);
        assert!(p.behavior.shift_select);
    }

    #[test]
    fn old_files_get_defaults() {
        let p: AppPrefs = serde_json::from_str(r#"{"image_editor":"gimp"}"#).unwrap();
        assert!(p.builtin_scripts && !p.lsp);
        assert_eq!(p.lsp_port, 6016);
        assert_eq!(p.image_editor, "gimp");
        assert_eq!(p.ui_theme, crate::theme::UiTheme::Dark);
        let p: AppPrefs = serde_json::from_str(r#"{"ui_theme":"classic"}"#).unwrap();
        assert_eq!(p.ui_theme, crate::theme::UiTheme::Classic);
    }
}
