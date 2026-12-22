//! The UI's look: three themes, chosen in Edit ▸ Preferences….
//!
//! - **Classic**, legacy 5.5's: light-gray panels, dark tab strips, colours sampled from its
//!   screens.
//! - **Light**: brighter panels and tab strips.
//! - **Dark** (the default): dark panels, light text; icons have their greys inverted.
//!
//! The theme is global (one per process): [`Palette::current`] is what panels draw with.
//! The document's own colours (stage, symbols, selection outlines) never change with it.

use std::sync::atomic::{AtomicU8, Ordering};

use egui::{Color32, Frame, Margin};
use serde::{Deserialize, Serialize};

/// A UI theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    Classic,
    Light,
    /// The default.
    #[default]
    Dark,
}

impl UiTheme {
    pub const ALL: [UiTheme; 3] = [UiTheme::Classic, UiTheme::Light, UiTheme::Dark];

    pub fn label(self) -> &'static str {
        match self {
            UiTheme::Classic => "Classic",
            UiTheme::Light => "Light",
            UiTheme::Dark => "Dark",
        }
    }

    pub fn palette(self) -> &'static Palette {
        match self {
            UiTheme::Classic => &Palette::CLASSIC,
            UiTheme::Light => &Palette::LIGHT,
            UiTheme::Dark => &Palette::DARK,
        }
    }
}

static THEME: AtomicU8 = AtomicU8::new(UiTheme::Dark as u8);

/// The theme in use.
pub fn current() -> UiTheme {
    match THEME.load(Ordering::Relaxed) {
        1 => UiTheme::Light,
        2 => UiTheme::Dark,
        _ => UiTheme::Classic,
    }
}

/// Uses `t` from now on, and restyles `ctx` for it.
pub fn set(ctx: &egui::Context, t: UiTheme) {
    THEME.store(t as u8, Ordering::Relaxed);
    style(ctx);
    ctx.request_repaint();
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Light text on dark panels.
    pub dark: bool,
    pub app_bar: Color32,
    pub panel: Color32,
    pub tab_strip: Color32,
    pub tab_active: Color32,
    pub tab_text: Color32,
    pub tab_text_idle: Color32,
    /// Between dock groups and splits.
    pub dock: Color32,
    /// Dotted grips, the hidden tab bar's handle.
    pub grip: Color32,
    pub edit_bar: Color32,
    /// Around the stage.
    pub pasteboard: Color32,
    pub border: Color32,
    pub text: Color32,
    /// An icon button under the pointer: fill, outline.
    pub hover: Color32,
    pub hover_line: Color32,
    /// An icon button pressed in (the selected tool): fill, outline.
    pub pressed: Color32,
    pub pressed_line: Color32,
    /// Editing surfaces: the timeline's frames, script editors, graphs, the sound editor.
    pub field: Color32,
    pub field_line: Color32,
    /// The timeline's every fifth frame.
    pub field_five: Color32,
    /// Rulers and headers over a field.
    pub field_header: Color32,
    /// Strokes and text on a field.
    pub field_ink: Color32,
    /// Labels and secondary lines on a field.
    pub field_weak: Color32,
    /// Timeline spans: frames with content, classic / shape / motion tweens, armatures.
    pub span_content: Color32,
    pub span_classic: Color32,
    pub span_shape: Color32,
    pub span_motion: Color32,
    pub span_armature: Color32,
    pub span_line: Color32,
    /// A sound's waveform in the timeline.
    pub span_wave: Color32,
    /// ActionScript colouring.
    pub code_keyword: Color32,
    pub code_identifier: Color32,
    pub code_string: Color32,
    pub code_comment: Color32,
    pub code_plain: Color32,
    /// Error and warning text and marks.
    pub error: Color32,
    pub warning: Color32,
}

const fn g(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Palette {
    pub const CLASSIC: Palette = Palette {
        dark: false,
        app_bar: g(0xb5),
        panel: g(0xd6),
        tab_strip: g(0x91),
        tab_active: g(0xd6),
        tab_text: Color32::BLACK,
        tab_text_idle: g(40),
        dock: g(0x64),
        grip: g(0x8a),
        edit_bar: g(0xdd),
        pasteboard: g(0xd4),
        border: g(0x33),
        text: g(0x1d),
        hover: g(0xe4),
        hover_line: g(0x9a),
        pressed: g(0xa6),
        pressed_line: g(0x70),
        field: Color32::WHITE,
        field_line: g(0xe4),
        field_five: g(0xf2),
        field_header: g(0xee),
        field_ink: Color32::BLACK,
        field_weak: g(0x80),
        span_content: g(0xd5),
        span_classic: rgb(0xc9, 0xc5, 0xf0),
        span_shape: rgb(0xc4, 0xe9, 0xc4),
        span_motion: rgb(0xc2, 0xdc, 0xf6),
        // An IK armature's span (legacy 5.5's timeline).
        span_armature: rgb(0x8c, 0xb0, 0x4a),
        span_line: g(0x55),
        span_wave: rgb(0x30, 0x30, 0xC0),
        code_keyword: rgb(0x80, 0x00, 0x80),
        code_identifier: rgb(0x00, 0x00, 0xFF),
        code_string: rgb(0x00, 0x99, 0x00),
        code_comment: g(0x80),
        code_plain: Color32::BLACK,
        error: rgb(0xc0, 0x20, 0x20),
        warning: rgb(0xb0, 0x70, 0x00),
    };

    pub const LIGHT: Palette = Palette {
        app_bar: g(0xe2),
        panel: g(0xf0),
        tab_strip: g(0xd8),
        tab_active: g(0xf0),
        tab_text: g(0x1d),
        tab_text_idle: g(0x55),
        dock: g(0xc2),
        grip: g(0xa0),
        edit_bar: g(0xf6),
        pasteboard: g(0xe6),
        border: g(0xb0),
        hover: g(0xdd),
        hover_line: g(0xaa),
        pressed: g(0xc4),
        pressed_line: g(0x8c),
        ..Palette::CLASSIC
    };

    pub const DARK: Palette = Palette {
        dark: true,
        app_bar: g(0x2b),
        panel: g(0x38),
        tab_strip: g(0x24),
        tab_active: g(0x38),
        tab_text: g(0xee),
        tab_text_idle: g(0xa0),
        dock: g(0x1b),
        grip: g(0x6a),
        edit_bar: g(0x30),
        pasteboard: g(0x26),
        border: g(0x12),
        text: g(0xdc),
        hover: g(0x4c),
        hover_line: g(0x6a),
        pressed: g(0x24),
        pressed_line: g(0x5a),
        field: g(0x2a),
        field_line: g(0x3a),
        field_five: g(0x32),
        field_header: g(0x30),
        field_ink: g(0xe6),
        field_weak: g(0x8a),
        span_content: g(0x8c),
        span_classic: rgb(0x9c, 0x96, 0xd8),
        span_shape: rgb(0x8c, 0xc4, 0x8c),
        span_motion: rgb(0x8c, 0xb4, 0xdc),
        span_armature: rgb(0x8c, 0xb0, 0x4a),
        span_line: g(0x14),
        span_wave: rgb(0x9c, 0x9c, 0xff),
        code_keyword: rgb(0xd0, 0x8c, 0xd0),
        code_identifier: rgb(0x72, 0xb4, 0xff),
        code_string: rgb(0x8c, 0xd0, 0x8c),
        code_comment: g(0x8a),
        code_plain: g(0xdc),
        error: rgb(0xff, 0x6e, 0x6e),
        warning: rgb(0xe8, 0xb0, 0x40),
    };

    /// The palette of the theme in use.
    pub fn current() -> Palette {
        *self::current().palette()
    }
}

/// Black or the field's light ink, whichever shows on `bg` (a timeline span or the bare
/// field under a keyframe dot or label).
pub fn ink_on(bg: Color32) -> Color32 {
    let l = (u32::from(bg.r()) * 3 + u32::from(bg.g()) * 6 + u32::from(bg.b())) / 10;
    if l >= 0x70 {
        Color32::BLACK
    } else {
        Palette::current().field_ink
    }
}

/// A grey picked for the light themes, in the theme in use: in Dark, white goes to the
/// field's dark grey and black to light grey, the greys between in proportion, so contrast
/// keeps its sense (light fills dark, dark ink light).
pub fn gray(v: u8) -> Color32 {
    adapt(Color32::from_gray(v))
}

/// [`gray`] for any colour: greys (any alpha) are mapped in Dark, hues stay as they are.
/// Icons go through this, so their outlines show on dark panels.
pub fn adapt(c: Color32) -> Color32 {
    let a = c.a();
    if !Palette::current().dark || a == 0 || c.r() != c.g() || c.g() != c.b() {
        return c;
    }
    // Premultiplied: a grey's channels run 0..=alpha.
    let v = (u32::from(c.r()) * 255 / u32::from(a)).min(255);
    let (hi, lo) = (0xe6u32, 0x2au32);
    let m = (hi - v * (hi - lo) / 255) as u8;
    Color32::from_rgba_unmultiplied(m, m, m, a)
}

/// Styles `ctx` for the theme in use, and sets the UI's fonts.
pub fn apply(ctx: &egui::Context) {
    style(ctx);
    ctx.set_fonts(ui_fonts(cjk()));
    // Ctrl+= and Ctrl+- are View ▸ Zoom In and Out, for the Stage, not the interface's size.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

/// The script editors' font family: Hack with Preferences ▸ ActionScript's tab size.
pub const CODE_FONT: &str = "code";

/// The tab size the code font has, and the CJK fallback found (kept to set the fonts again).
static CODE_TAB: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(4);
static CJK: std::sync::Mutex<Option<egui::FontData>> = std::sync::Mutex::new(None);
/// Preferences ▸ ActionScript ▸ Font: its name and face, when not SplashCraft's own.
static CODE_FACE: std::sync::Mutex<Option<(String, egui::FontData)>> = std::sync::Mutex::new(None);

/// Puts the script editors' font (Preferences ▸ ActionScript ▸ Font) in force: the system
/// font `name` (its regular face) from `db`, Hack after it for what it lacks; empty, or a
/// font `db` doesn't have, is Hack alone.
pub fn set_code_face(ctx: &egui::Context, db: Option<&ide_render::fonts::FontDb>, name: &str) {
    let face = (!name.is_empty())
        .then(|| {
            let f = db?.find(name, false, false)?;
            let data = f.face()?.raw_face().data.to_vec();
            let mut fd = egui::FontData::from_owned(data);
            fd.index = f.index;
            Some((name.to_owned(), fd))
        })
        .flatten();
    let Ok(mut c) = CODE_FACE.lock() else { return };
    let before = c.as_ref().map(|f| f.0.clone());
    if before == face.as_ref().map(|f| f.0.clone()) {
        return;
    }
    *c = face;
    drop(c);
    ctx.set_fonts(ui_fonts(cjk()));
}

fn cjk() -> Option<egui::FontData> {
    CJK.lock().ok().and_then(|c| c.clone())
}

/// Sets the code font's tab size (a font setting in egui), when it changes.
pub fn set_code_tab(ctx: &egui::Context, tab: u8) {
    use std::sync::atomic::Ordering;
    if CODE_TAB.swap(tab, Ordering::Relaxed) != tab {
        ctx.set_fonts(ui_fonts(cjk()));
    }
}

fn style(ctx: &egui::Context) {
    let p = Palette::current();
    let (theme, mut v) = if p.dark {
        (egui::Theme::Dark, egui::Visuals::dark())
    } else {
        (egui::Theme::Light, egui::Visuals::light())
    };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.override_text_color = Some(p.text);
    if p.dark {
        v.extreme_bg_color = g(0x22);
        v.faint_bg_color = g(0x3e);
        v.widgets.inactive.weak_bg_fill = g(0x4a);
        v.widgets.inactive.bg_fill = g(0x4a);
        v.widgets.hovered.weak_bg_fill = g(0x58);
        v.widgets.hovered.bg_fill = g(0x58);
        v.widgets.noninteractive.bg_stroke.color = g(0x50);
    } else if current() == UiTheme::Light {
        v.faint_bg_color = g(0xe8);
        v.widgets.inactive.weak_bg_fill = g(0xe2);
        v.widgets.inactive.bg_fill = g(0xe2);
    }
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, v);
    ctx.style_mut_of(theme, |s| {
        s.spacing.item_spacing = egui::vec2(6.0, 3.0);
    });
}

/// egui's fonts, with Hack (its monospace face) also the proportional family's fallback: Ubuntu
/// Light has no geometric shapes, so the "▸" of hints like "File ▸ Open" drew as a box. `cjk`
/// is a system font with Japanese glyphs, added last to both families.
pub(crate) fn ui_fonts(cjk: Option<egui::FontData>) -> egui::FontDefinitions {
    let mut defs = egui::FontDefinitions::default();
    defs.families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("Hack".into());
    // The code font: Hack again, with the tab size as a tweak.
    let mut code = vec!["Hack".to_owned()];
    if let Some(hack) = defs.font_data.get("Hack") {
        let mut fd = (**hack).clone();
        fd.tweak.tab_size = f32::from(CODE_TAB.load(std::sync::atomic::Ordering::Relaxed));
        defs.font_data
            .insert("Hack code".into(), std::sync::Arc::new(fd));
        code = vec!["Hack code".to_owned()];
    }
    code.extend(
        defs.families
            .get(&egui::FontFamily::Monospace)
            .into_iter()
            .flatten()
            .filter(|f| *f != "Hack")
            .cloned()
            .collect::<Vec<_>>(),
    );
    if let Some((_, mut fd)) = CODE_FACE.lock().ok().and_then(|c| c.clone()) {
        fd.tweak.tab_size = f32::from(CODE_TAB.load(std::sync::atomic::Ordering::Relaxed));
        defs.font_data
            .insert("code face".into(), std::sync::Arc::new(fd));
        code.insert(0, "code face".to_owned());
    }
    defs.families
        .insert(egui::FontFamily::Name(CODE_FONT.into()), code);
    if let Some(fd) = cjk {
        defs.font_data.insert("cjk".into(), std::sync::Arc::new(fd));
        for fam in [
            egui::FontFamily::Proportional,
            egui::FontFamily::Monospace,
            egui::FontFamily::Name(CODE_FONT.into()),
        ] {
            defs.families.entry(fam).or_default().push("cjk".into());
        }
    }
    defs
}

pub fn bar_frame(fill: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(4, 2))
}

/// An legacy 5.5 panel tab strip: small caps labels on a dark strip, the active tab panel-coloured.
/// Returns the tab clicked, if any.
pub fn tab_strip(ui: &mut egui::Ui, tabs: &[&str], active: usize) -> Option<usize> {
    let p = Palette::current();
    let mut clicked = None;
    Frame::new().fill(p.tab_strip).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            for (i, t) in tabs.iter().enumerate() {
                let fill = if i == active {
                    p.tab_active
                } else {
                    p.tab_strip
                };
                let r = Frame::new()
                    .fill(fill)
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(*t).size(9.5).strong())
                                .selectable(false),
                        );
                    })
                    .response
                    .interact(egui::Sense::click());
                if r.clicked() {
                    clicked = Some(i);
                }
            }
        });
    });
    clicked
}

/// Adds a system font with Japanese glyphs as the UI's last fallback, so names such as
/// the device fonts `_ゴシック`, `_等幅` and `_明朝` don't draw as boxes (egui's own fonts
/// have no CJK). The first of a few common faces that has them; nothing when none does.
pub fn add_cjk_fallback(ctx: &egui::Context, db: &ide_render::fonts::FontDb) {
    const FACES: &[&str] = &[
        "Hiragino Kaku Gothic Pro",
        "Hiragino Sans",
        "Noto Sans CJK JP",
        "Noto Sans JP",
        "Source Han Sans JP",
        "Yu Gothic",
        "MS Gothic",
        "Osaka",
        "Droid Sans Fallback",
    ];
    let Some((data, index)) = FACES.iter().find_map(|name| {
        let f = db.find(name, false, false)?;
        let face = f.face()?;
        face.glyph_index('ゴ')?;
        Some((face.raw_face().data.to_vec(), f.index))
    }) else {
        return;
    };
    let mut fd = egui::FontData::from_owned(data);
    fd.index = index;
    if let Ok(mut c) = CJK.lock() {
        *c = Some(fd.clone());
    }
    ctx.set_fonts(ui_fonts(Some(fd)));
}

/// How an inline rename field ended this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameEnd {
    /// Enter, or a click elsewhere: take the new name.
    Commit,
    /// Escape: keep the old name.
    Cancel,
}

/// An inline rename field (a layer, library item or scene name): takes the keyboard once
/// when it appears, and ends on Enter or a click elsewhere (commit) or Escape (cancel).
/// `add` puts the text edit where it belongs and returns its response.
pub fn rename_field(
    ui: &mut egui::Ui,
    add: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> Option<RenameEnd> {
    let r = add(ui);
    let started = egui::Id::new(("rename-started", r.id));
    let seen = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(started))
        .unwrap_or(false);
    if !seen {
        r.request_focus();
        ui.ctx().data_mut(|d| d.insert_temp(started, true));
        return None;
    }
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if r.lost_focus() || (!r.has_focus() && !escape) {
        ui.ctx().data_mut(|d| d.remove::<bool>(started));
        return Some(if escape {
            RenameEnd::Cancel
        } else {
            RenameEnd::Commit
        });
    }
    if escape {
        ui.ctx().data_mut(|d| d.remove::<bool>(started));
        return Some(RenameEnd::Cancel);
    }
    None
}

/// The dock's look: the theme's tab strips with the active tab panel-coloured (Classic: legacy
/// 5.5's dark strips, light panel bodies), a blue drop overlay.
pub fn dock_style(base: &egui::Style) -> egui_dock::Style {
    let p = Palette::current();
    let mut s = egui_dock::Style::from_egui(base);
    s.tab_bar.bg_fill = p.tab_strip;
    s.tab_bar.height = 20.0;
    s.tab_bar.hline_color = p.tab_strip;
    s.tab.active.bg_fill = p.tab_active;
    s.tab.inactive.bg_fill = p.tab_strip;
    s.tab.focused.bg_fill = p.tab_active;
    s.tab.hovered.bg_fill = p.tab_active;
    s.tab.tab_body.bg_fill = p.panel;
    s.tab.active.text_color = p.tab_text;
    s.tab.focused.text_color = p.tab_text;
    s.tab.inactive.text_color = p.tab_text_idle;
    s.separator.color_idle = p.dock;
    s.separator.width = 3.0;
    // egui_dock keeps each side of a split at least this long (175 px by default), which made
    // Developer's 47 px Tools row 175 px tall; legacy 5.5's frames go down to a row of tools.
    s.separator.extra = 40.0;
    let blue = Color32::from_rgb(0x2e, 0x7d, 0xf2);
    s.overlay.selection_color = blue.gamma_multiply(0.45);
    s.overlay.button_color = blue;
    s.main_surface_border_stroke = egui::Stroke::NONE;
    // A hidden tab bar's grip (it shows the bar again, or drags the group).
    s.buttons.show_tab_bar_size = 7.0;
    s.buttons.show_tab_bar_color = p.grip;
    s
}
