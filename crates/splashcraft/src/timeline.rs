//! The Timeline panel: layers on the left, the frame grid on the right, the playhead, and the
//! playback controls (PLAN §10; legacy 5.5's look).

use crate::theme::Palette;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use ide_model::{Frame, Layer};

use crate::session::{FrameAction, LayerAction, Session, ViewKeys};
use ide_command::layers::{Kind, Prop};
use ide_command::motion_span::Kind as PKind;

const ROW_H: f32 = 20.0;

thread_local! {
    /// Scrub Audio's sounds playing (dropped, they stop).
    static SCRUB: std::cell::RefCell<Vec<ide_player::preview::SoundPreview>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
const BUTTON_FRAME_W: f32 = 32.0;

/// The Timeline panel menu's frame view (legacy 5.5's): frame width, Short rows, Tinted Frames. An
/// application setting: documents share it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameView {
    /// Index into `WIDTHS`.
    pub width: usize,
    pub short: bool,
    pub tinted: bool,
    /// Scrub Audio: dragging the playhead plays the stream sounds of each frame it passes.
    pub scrub: bool,
}

impl Default for FrameView {
    fn default() -> Self {
        Self {
            width: 2,
            short: false,
            tinted: true,
            scrub: false,
        }
    }
}

/// Tiny, Small, Normal, Medium, Large, Preview and Preview in Context (one choice in legacy 5.5's
/// menu), and their cells' widths in legacy 5.5 (pixels; the previews' cells are 40 square).
pub const WIDTHS: [(&str, f32); 7] = [
    ("Tiny", 4.0),
    ("Small", 6.0),
    ("Normal", 8.0),
    ("Medium", 16.0),
    ("Large", 24.0),
    ("Preview", PREVIEW),
    ("Preview in Context", PREVIEW),
];

/// The previews' cell size.
const PREVIEW: f32 = 40.0;

/// What a keyframe's preview cell shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Preview {
    /// Its content, scaled to fill the cell.
    Content,
    /// The whole stage, scaled to fit.
    Context,
}

impl FrameView {
    fn frame_w(self) -> f32 {
        WIDTHS[self.width.min(WIDTHS.len() - 1)].1
    }
    /// Short takes 3 pixels off each row, as in legacy 5.5 (17 against 20 here); the previews' rows
    /// are as tall as their cells are wide.
    fn row_h(self) -> f32 {
        if self.preview().is_some() {
            PREVIEW
        } else if self.short {
            ROW_H - 3.0
        } else {
            ROW_H
        }
    }
    fn preview(self) -> Option<Preview> {
        match self.width {
            5 => Some(Preview::Content),
            6 => Some(Preview::Context),
            _ => None,
        }
    }
}

/// A keyframe's preview (legacy 5.5's Preview / Preview in Context): the layer's content alone at
/// that frame on white, fitted to its bounds (inset a pixel) or the stage fitted and centred.
/// Cached by document and revision.
fn preview_texture(
    ctx: &egui::Context,
    s: &Session,
    renderer: &mut Option<ide_render::Renderer>,
    at: (usize, u32),
    mode: Preview,
    cell: f32,
) -> Option<egui::TextureHandle> {
    let (layer, frame) = at;
    let tl = s.current().timeline.clone();
    let ppp = ctx.pixels_per_point();
    let px = (cell * ppp).round().max(1.0) as u32;
    let id = egui::Id::new((
        "timeline-preview",
        s.id,
        s.revision,
        format!("{tl:?}"),
        layer,
        frame,
        mode,
        px,
    ));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let r = renderer.get_or_insert_with(|| {
        let mut r = ide_render::Renderer::new(std::sync::Arc::clone(&s.doc));
        if let Some(f) = s.renderer.fonts() {
            r = r.with_fonts(std::sync::Arc::clone(f));
        }
        r.authoring = true;
        r.dynamic_text = true;
        r
    });
    r.solo_layer = Some(layer);
    let mut view = ide_render::View::stage(&s.doc);
    view.width = px;
    view.height = px;
    view.background = ide_render::shape::color(Some("#FFFFFF"), None);
    let side = f64::from(px);
    match mode {
        Preview::Content => {
            let Some(b) = r.timeline_bounds(&tl, frame, true) else {
                r.solo_layer = None;
                return None;
            };
            let b = b.map(|v| v / 20.0);
            let (w, h) = ((b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0));
            let inner = (side - 2.0 * f64::from(ppp)).max(1.0);
            view.zoom = (inner / w).min(inner / h);
            let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            view.origin = (cx - side / 2.0 / view.zoom, cy - side / 2.0 / view.zoom);
        }
        Preview::Context => {
            let (w, h) = (s.doc.dom.width().max(1.0), s.doc.dom.height().max(1.0));
            view.zoom = (side / w).min(side / h);
            view.origin = (
                w / 2.0 - side / 2.0 / view.zoom,
                h / 2.0 - side / 2.0 / view.zoom,
            );
        }
    }
    let img = r.render(&tl, frame, &view);
    r.solo_layer = None;
    let rgba: Vec<u8> = img
        .argb
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255])
        .collect();
    let image =
        egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &rgba);
    let t = ctx.load_texture("timeline preview", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}
const BUTTON_STATES: [&str; 4] = ["Up", "Over", "Down", "Hit"];
const HEADER_H: f32 = 18.0;
const LAYERS_W: f32 = 190.0;

/// The timeline's colours, from the UI theme.
struct Colors;

impl Colors {
    fn grid_bg() -> Color32 {
        Palette::current().field
    }
    fn grid_line() -> Color32 {
        Palette::current().field_line
    }
    fn five() -> Color32 {
        Palette::current().field_five
    }
    fn content() -> Color32 {
        Palette::current().span_content
    }
    fn classic() -> Color32 {
        Palette::current().span_classic
    }
    fn shape() -> Color32 {
        Palette::current().span_shape
    }
    fn motion() -> Color32 {
        Palette::current().span_motion
    }
    fn armature() -> Color32 {
        Palette::current().span_armature
    }
    fn span_line() -> Color32 {
        Palette::current().span_line
    }
    const PLAYHEAD: Color32 = Color32::from_rgb(0xe0, 0x20, 0x20);
    const SELECTED: Color32 = Color32::from_rgb(0x2a, 0x63, 0xb8);
}

fn tween_color(f: &Frame) -> Option<Color32> {
    match f.tween_type.as_deref() {
        Some("motion") => Some(Colors::classic()),
        Some("shape") => Some(Colors::shape()),
        Some("motion object") => Some(Colors::motion()),
        Some("IK pose") => Some(Colors::armature()),
        _ => None,
    }
}

/// An armature span's poses (`poseLocations`), frames from its start; `None` for other frames.
fn pose_offsets(f: &Frame) -> Option<Vec<u32>> {
    if f.tween_type.as_deref() != Some("IK pose") {
        return None;
    }
    let list = f
        .extra
        .attrs
        .iter()
        .find(|(k, _)| k == "poseLocations")
        .map_or("0", |(_, v)| v.as_str());
    Some(
        list.split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect(),
    )
}

/// Whether layer `i` is inside a closed folder (its row isn't shown).
/// Layer Properties' Layer height (100%, 200% or 300%) as a multiple of the row.
fn height_multiplier(l: &Layer) -> f32 {
    l.extra
        .attrs
        .iter()
        .find(|(k, _)| k == "heightMultiplier")
        .and_then(|(_, v)| v.parse::<u8>().ok())
        .map_or(1.0, |m| f32::from(m.clamp(1, 3)))
}

fn in_closed_folder(layers: &[&Layer], i: usize) -> bool {
    let mut at = layers[i].parent_layer_index;
    let mut steps = 0;
    while let Some(p) = at {
        let Some(l) = layers.get(p as usize) else {
            return false;
        };
        if l.layer_type.as_deref() == Some("folder") && l.open == Some(false) {
            return true;
        }
        at = l.parent_layer_index;
        steps += 1;
        if steps > layers.len() {
            return false;
        }
    }
    false
}

/// A frame menu entry: a frame action or an app menu command.
#[derive(Clone, Copy)]
enum Entry {
    Frame(FrameAction),
    /// A frame action shown ticked when it is on (3D Tween).
    Check(FrameAction),
    /// View Keyframes ▸ a kind, ticked while its keyframes show.
    View(PKind),
    /// A submenu greyed when the span has no motion path (Motion Path).
    PathSub(&'static [(&'static str, Entry)]),
    App(&'static str, &'static str),
    /// A submenu of these.
    Sub(&'static [(&'static str, Entry)]),
    Sep,
}

const KEY_KINDS: &[(&str, Entry)] = &[
    (
        "Position",
        Entry::Frame(FrameAction::InsertKeyOf(PKind::Position)),
    ),
    (
        "Scale",
        Entry::Frame(FrameAction::InsertKeyOf(PKind::Scale)),
    ),
    ("Skew", Entry::Frame(FrameAction::InsertKeyOf(PKind::Skew))),
    (
        "Rotation",
        Entry::Frame(FrameAction::InsertKeyOf(PKind::Rotation)),
    ),
    (
        "Color",
        Entry::Frame(FrameAction::InsertKeyOf(PKind::Color)),
    ),
    (
        "Filter",
        Entry::Frame(FrameAction::InsertKeyOf(PKind::Filter)),
    ),
    ("All", Entry::Frame(FrameAction::InsertKeyframe)),
];
const CLEAR_KINDS: &[(&str, Entry)] = &[
    (
        "Position",
        Entry::Frame(FrameAction::ClearKeyOf(PKind::Position)),
    ),
    ("Scale", Entry::Frame(FrameAction::ClearKeyOf(PKind::Scale))),
    ("Skew", Entry::Frame(FrameAction::ClearKeyOf(PKind::Skew))),
    (
        "Rotation",
        Entry::Frame(FrameAction::ClearKeyOf(PKind::Rotation)),
    ),
    ("Color", Entry::Frame(FrameAction::ClearKeyOf(PKind::Color))),
    (
        "Filter",
        Entry::Frame(FrameAction::ClearKeyOf(PKind::Filter)),
    ),
    ("All", Entry::Frame(FrameAction::ClearKeyframe)),
];
const VIEW_KINDS: &[(&str, Entry)] = &[
    ("Position", Entry::View(PKind::Position)),
    ("Scale", Entry::View(PKind::Scale)),
    ("Skew", Entry::View(PKind::Skew)),
    ("Rotation", Entry::View(PKind::Rotation)),
    ("Color", Entry::View(PKind::Color)),
    ("Filter", Entry::View(PKind::Filter)),
    ("-", Entry::Sep),
    ("All", Entry::Frame(FrameAction::ViewKeys(ViewKeys::All))),
    ("None", Entry::Frame(FrameAction::ViewKeys(ViewKeys::None))),
];
const PATH_MENU: &[(&str, Entry)] = &[
    (
        "Switch keyframes to roving",
        Entry::Frame(FrameAction::Roving(true)),
    ),
    (
        "Switch keyframes to non-roving",
        Entry::Frame(FrameAction::Roving(false)),
    ),
    ("-", Entry::Sep),
    ("Reverse Path", Entry::Frame(FrameAction::ReversePath)),
];

/// Legacy 5.5's armature span menu (MENU 105).
const ARMATURE_FRAME_MENU: &[(&str, Entry)] = &[
    ("Remove Armature", Entry::Frame(FrameAction::RemoveArmature)),
    (
        "Convert to Frame by Frame Animation",
        Entry::Frame(FrameAction::FrameByFrame),
    ),
    ("-", Entry::Sep),
    ("Insert Pose", Entry::Frame(FrameAction::InsertPose)),
    ("Clear Pose", Entry::Frame(FrameAction::ClearPose)),
    ("-", Entry::Sep),
    ("Insert Frame", Entry::Frame(FrameAction::InsertFrame)),
    ("Remove Frames", Entry::Frame(FrameAction::RemoveFrames)),
    (
        "Insert Blank Keyframe",
        Entry::Frame(FrameAction::InsertBlankKeyframe),
    ),
    ("-", Entry::Sep),
    ("Cut Frames", Entry::Frame(FrameAction::CutFrames)),
    ("Copy Frames", Entry::Frame(FrameAction::CopyFrames)),
    ("Paste Frames", Entry::Frame(FrameAction::PasteFrames)),
    ("Clear Frames", Entry::Frame(FrameAction::ClearFrames)),
    ("-", Entry::Sep),
    (
        "Select All Frames",
        Entry::App("Edit", "Timeline ▸ Select All Frames"),
    ),
    ("Reverse Frames", Entry::Frame(FrameAction::Reverse)),
    ("-", Entry::Sep),
    ("Cut Pose", Entry::Frame(FrameAction::CutPose)),
    ("Copy Pose", Entry::Frame(FrameAction::CopyPose)),
    ("Paste Pose", Entry::Frame(FrameAction::PastePose)),
];

/// Legacy 5.5's frame menu (MENU 99).
const FRAME_MENU: &[(&str, Entry)] = &[
    (
        "Create Motion Tween",
        Entry::Frame(FrameAction::MotionTween),
    ),
    ("Create Shape Tween", Entry::Frame(FrameAction::ShapeTween)),
    (
        "Create Classic Tween",
        Entry::Frame(FrameAction::ClassicTween),
    ),
    ("-", Entry::Sep),
    ("Insert Frame", Entry::Frame(FrameAction::InsertFrame)),
    ("Remove Frames", Entry::Frame(FrameAction::RemoveFrames)),
    ("-", Entry::Sep),
    ("Insert Keyframe", Entry::Frame(FrameAction::InsertKeyframe)),
    (
        "Insert Blank Keyframe",
        Entry::Frame(FrameAction::InsertBlankKeyframe),
    ),
    ("Clear Keyframe", Entry::Frame(FrameAction::ClearKeyframe)),
    (
        "Convert to Keyframes",
        Entry::Frame(FrameAction::ConvertToKeyframes),
    ),
    (
        "Convert to Blank Keyframes",
        Entry::Frame(FrameAction::ConvertToBlankKeyframes),
    ),
    ("-", Entry::Sep),
    ("Cut Frames", Entry::Frame(FrameAction::CutFrames)),
    ("Copy Frames", Entry::Frame(FrameAction::CopyFrames)),
    ("Paste Frames", Entry::Frame(FrameAction::PasteFrames)),
    ("Clear Frames", Entry::Frame(FrameAction::ClearFrames)),
    (
        "Select All Frames",
        Entry::App("Edit", "Timeline ▸ Select All Frames"),
    ),
    ("-", Entry::Sep),
    ("Copy Motion", Entry::Frame(FrameAction::CopyMotion)),
    (
        "Copy Motion as ActionScript 3.0…",
        Entry::App("Edit", "Timeline ▸ Copy Motion as ActionScript 3.0…"),
    ),
    ("Paste Motion", Entry::Frame(FrameAction::PasteMotion)),
    (
        "Paste Motion Special…",
        Entry::Frame(FrameAction::PasteMotionSpecial),
    ),
    ("-", Entry::Sep),
    ("Reverse Frames", Entry::Frame(FrameAction::Reverse)),
    (
        "Synchronize Symbols",
        Entry::Frame(FrameAction::SyncSymbols),
    ),
    ("-", Entry::Sep),
    ("Actions", Entry::App("Window", "Actions")),
];

/// Legacy 5.5's motion tween span menu (MENU 100).
const MOTION_FRAME_MENU: &[(&str, Entry)] = &[
    // Legacy 5.5's resource says "Remove Motion"; the menu it shows says "Remove Tween".
    ("Remove Tween", Entry::Frame(FrameAction::RemoveTween)),
    ("3D Tween", Entry::Check(FrameAction::Tween3D)),
    (
        "Convert to Frame by Frame Animation",
        Entry::Frame(FrameAction::FrameByFrame),
    ),
    (
        "Save as Motion Preset…",
        Entry::App("Frame", "Save as Motion Preset…"),
    ),
    ("-", Entry::Sep),
    ("Insert Frame", Entry::Frame(FrameAction::InsertFrame)),
    ("Remove Frames", Entry::Frame(FrameAction::RemoveFrames)),
    ("-", Entry::Sep),
    ("Insert Keyframe", Entry::Sub(KEY_KINDS)),
    (
        "Insert Blank Keyframe",
        Entry::Frame(FrameAction::InsertBlankKeyframe),
    ),
    ("Clear Keyframe", Entry::Sub(CLEAR_KINDS)),
    ("View Keyframes", Entry::Sub(VIEW_KINDS)),
    ("-", Entry::Sep),
    ("Cut Frames", Entry::Frame(FrameAction::CutFrames)),
    ("Copy Frames", Entry::Frame(FrameAction::CopyFrames)),
    ("Paste Frames", Entry::Frame(FrameAction::PasteFrames)),
    ("Clear Frames", Entry::Frame(FrameAction::ClearFrames)),
    (
        "Select All Frames",
        Entry::App("Edit", "Timeline ▸ Select All Frames"),
    ),
    ("-", Entry::Sep),
    ("Copy Motion", Entry::Frame(FrameAction::CopyMotion)),
    (
        "Copy Motion as ActionScript 3.0…",
        Entry::App("Edit", "Timeline ▸ Copy Motion as ActionScript 3.0…"),
    ),
    ("Paste Motion", Entry::Frame(FrameAction::PasteMotion)),
    ("-", Entry::Sep),
    ("Copy Properties", Entry::Frame(FrameAction::CopyProperties)),
    (
        "Paste Properties",
        Entry::Frame(FrameAction::PasteProperties),
    ),
    (
        "Paste Properties Special…",
        Entry::Frame(FrameAction::PastePropertiesSpecial),
    ),
    ("-", Entry::Sep),
    ("Split Motion", Entry::Frame(FrameAction::SplitMotion)),
    ("Join Motions", Entry::Frame(FrameAction::JoinMotions)),
    (
        "Reverse Keyframes",
        Entry::Frame(FrameAction::ReverseKeyframes),
    ),
    ("Motion Path", Entry::PathSub(PATH_MENU)),
];

/// What a frame menu greys and ticks: frame actions that don't apply to the selection,
/// and whether the span is a 3D tween.
struct MenuState {
    off: Vec<FrameAction>,
    is_3d: bool,
    /// The span's View Keyframes bits.
    view: u32,
    has_path: bool,
    /// Several frame ranges selected.
    multi: bool,
}

impl MenuState {
    fn of(s: &Session) -> Self {
        let off = [
            FrameAction::SplitMotion,
            FrameAction::JoinMotions,
            FrameAction::InsertBlankKeyframe,
            FrameAction::ReverseKeyframes,
            FrameAction::ReversePath,
            FrameAction::Roving(true),
            FrameAction::Roving(false),
            FrameAction::FrameByFrame,
            FrameAction::Tween3D,
            FrameAction::CopyProperties,
            FrameAction::PasteProperties,
            FrameAction::PastePropertiesSpecial,
            FrameAction::PasteMotion,
            FrameAction::PasteMotionSpecial,
            FrameAction::SyncSymbols,
            FrameAction::InsertPose,
            FrameAction::ClearPose,
            FrameAction::CutPose,
            FrameAction::CopyPose,
            FrameAction::PastePose,
            // Greyed with several frame ranges.
            FrameAction::CutFrames,
            FrameAction::CopyFrames,
            FrameAction::PasteFrames,
            FrameAction::Reverse,
            FrameAction::ClassicTween,
            FrameAction::ShapeTween,
            FrameAction::MotionTween,
            FrameAction::RemoveTween,
            FrameAction::CopyMotion,
        ]
        .into_iter()
        .filter(|&a| {
            // Roving: greyed with the whole span selected.
            !s.frame_action_enabled(a)
                || matches!(a, FrameAction::Roving(_))
                    && s.frame_selection().frames.1 > s.frame_selection().frames.0 + 1
        })
        .collect();
        let (view, has_path) = s.span_view();
        MenuState {
            off,
            is_3d: s.is_3d_tween(),
            view,
            has_path,
            multi: s.multi_frames().is_some(),
        }
    }
}

/// Draws a frame menu's entries: frame actions run on the session, app commands go back
/// through `app`, the ones SplashCraft lacks (or that don't apply here) greyed out.
fn frame_menu(
    ui: &mut egui::Ui,
    entries: &'static [(&'static str, Entry)],
    state: &MenuState,
    todo: &mut Vec<Deferred>,
    app: &mut Option<(&'static str, &'static str)>,
) {
    for &(label, e) in entries {
        match e {
            Entry::Sep => {
                ui.separator();
            }
            Entry::Sub(items) => {
                ui.menu_button(label, |ui| frame_menu(ui, items, state, todo, app));
            }
            Entry::PathSub(items) => {
                ui.add_enabled_ui(state.has_path, |ui| {
                    ui.menu_button(label, |ui| frame_menu(ui, items, state, todo, app));
                });
            }
            Entry::View(k) => {
                let on = state.view & k.bits() == k.bits();
                if ui.add(egui::Button::new(label).selected(on)).clicked() {
                    let a = FrameAction::ViewKeys(ViewKeys::Kind(k));
                    todo.push(Box::new(move |s| {
                        let _ = s.frame_action(a);
                    }));
                    ui.close();
                }
            }
            Entry::Frame(a) | Entry::Check(a) => {
                let b =
                    egui::Button::new(label).selected(matches!(e, Entry::Check(_)) && state.is_3d);
                if ui.add_enabled(!state.off.contains(&a), b).clicked() {
                    if a == FrameAction::PasteFrames {
                        // It may ask about library items.
                        *app = Some(("Edit", "Timeline ▸ Paste Frames"));
                        ui.close();
                        continue;
                    }
                    todo.push(Box::new(move |s| {
                        let _ = s.frame_action(a);
                    }));
                    ui.close();
                }
            }
            Entry::App(m, item) => {
                // Greyed with several frame ranges, as legacy 5.5.
                let on = item != "Timeline ▸ Copy Motion as ActionScript 3.0…"
                    || !(state.multi || state.off.contains(&FrameAction::CopyMotion));
                if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                    *app = Some((m, item));
                    ui.close();
                }
            }
        }
    }
}

/// Paints a layer's type icon in `r`: page (normal), folder, mask, masked, guide, and an armature's
/// running figure (as legacy 5.5 shows it).
fn layer_icon(p: &egui::Painter, r: Rect, l: &Layer, masked: bool, color: Color32) {
    let st = Stroke::new(1.0, color);
    let c = r.center();
    if l.animation_type.as_deref() == Some("IK pose") {
        let st = Stroke::new(1.4, color);
        p.circle_filled(c + vec2(1.5, -4.5), 1.6, color);
        let line = |pts: &[(f32, f32)]| {
            p.add(egui::Shape::line(
                pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
                st,
            ));
        };
        line(&[(1.0, -2.5), (-0.5, 1.5)]);
        line(&[
            (-3.5, -0.5),
            (-1.0, -2.0),
            (1.0, -2.5),
            (3.0, -0.5),
            (4.5, -1.0),
        ]);
        line(&[(-0.5, 1.5), (2.0, 3.0), (1.5, 5.5)]);
        line(&[(-0.5, 1.5), (-2.5, 4.0), (-4.5, 3.5)]);
        return;
    }
    match l.layer_type.as_deref() {
        Some("folder") => {
            let body = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(11.0, 7.0));
            p.rect_stroke(body, 0.0, st, egui::StrokeKind::Inside);
            p.line_segment(
                [body.left_top(), body.left_top() + vec2(4.0, 0.0)],
                Stroke::new(2.0, color),
            );
        }
        Some("mask") => {
            p.circle_stroke(c, 4.5, st);
            p.circle_filled(c, 2.0, color);
        }
        Some("guide") => {
            p.line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], st);
            p.line_segment([c + vec2(-1.0, 4.0), c + vec2(4.0, -1.0)], st);
        }
        _ => {
            let page = Rect::from_center_size(c, vec2(8.0, 10.0));
            p.rect_stroke(page, 0.0, st, egui::StrokeKind::Inside);
            if masked {
                p.rect_filled(page.shrink(2.0), 0.0, color);
            }
        }
    }
}

/// A change to make once the rows are drawn.
type Deferred = Box<dyn FnOnce(&mut Session)>;

/// A drag in the Timeline: across frame cells from one, or a layer being moved.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// `add` (Cmd held): the cells added to the selection as more ranges.
    Frames {
        layer: usize,
        frame: u32,
        add: bool,
    },
    /// Selected frames being moved, grabbed at this cell.
    Move {
        layer: usize,
        frame: u32,
    },
    /// Cmd/Ctrl-drag of a span's last frame (`frame`; `start` its keyframe): where the
    /// span ends.
    SpanEnd {
        layer: usize,
        start: u32,
        frame: u32,
    },
    /// A motion tween span's edge: the span `start..=end`, its start edge (`left`) or its end being
    /// dragged.
    SpanEdge {
        layer: usize,
        start: u32,
        end: u32,
        left: bool,
    },
    /// A selected property keyframe of a motion tween span, at frame `from`, being moved.
    Key {
        layer: usize,
        from: u32,
    },
    Layer(usize),
    /// Along the eye (`col` 0), lock (1) or outline (2) column from layer `from`: the layers
    /// `lo..=hi` passed get `value` (shown, locked, outlined), as legacy 5.5.
    Column {
        col: u8,
        value: bool,
        lo: usize,
        hi: usize,
    },
}

/// The motion tween span of `layer` (`start..=end`) with an edge within a few pixels of `x`
/// (`fx`: a frame's left edge), and whether it's the start edge. A span's end wins over the
/// start of the span after it.
fn motion_edge(layer: &Layer, x: f32, fx: impl Fn(u32) -> f32) -> Option<(u32, u32, bool)> {
    const NEAR: f32 = 3.0;
    let spans: Vec<(u32, u32)> = layer
        .frames
        .iter()
        .flat_map(|l| l.iter())
        .filter(|fr| ide_tween::xfl::motion_object(fr).is_some())
        .map(|fr| {
            let s = fr.index.unwrap_or(0);
            (s, s + fr.duration().max(1) - 1)
        })
        .collect();
    spans
        .iter()
        .find(|(_, e)| (x - fx(e + 1)).abs() <= NEAR)
        .map(|&(s, e)| (s, e, false))
        .or_else(|| {
            spans
                .iter()
                .find(|(s, _)| (x - fx(*s)).abs() <= NEAR)
                .map(|&(s, e)| (s, e, true))
        })
}

/// Whether frame `f` of `layer` is a property keyframe (not the first frame) of a motion
/// tween span.
fn property_key_at(layer: &Layer, f: u32) -> bool {
    layer.frames.iter().flat_map(|l| l.iter()).any(|fr| {
        let s = fr.index.unwrap_or(0);
        ide_tween::xfl::motion_object(fr).is_some()
            && f > s
            && f < s + fr.duration()
            && ide_command::motion_span::key_offsets(fr).contains(&(f - s))
    })
}

/// The keyframe of the span whose last frame is `f`, if one ends there.
fn span_ending_at(layer: &Layer, f: u32) -> Option<u32> {
    layer
        .frames
        .iter()
        .flat_map(|l| l.iter())
        .find(|fr| fr.index.unwrap_or(0) + fr.duration().max(1) - 1 == f)
        .map(|fr| fr.index.unwrap_or(0))
}

/// The show/hide, lock and outline columns of a layer's name cell.
fn columns(name: Rect) -> (Rect, Rect, Rect) {
    let col =
        |x: f32| Rect::from_center_size(pos2(name.right() - x, name.center().y), vec2(14.0, ROW_H));
    (col(42.0), col(26.0), col(10.0))
}

/// A layer type to set: `kind`, or back to normal if the layer already is one.
/// A layer's kind for the layer menu: "guide", "mask" or "folder" by its type, else "masked"
/// or "guided" under a mask or guide, else "normal".
fn layer_kind(layers: &[&Layer], i: usize) -> &'static str {
    let Some(l) = layers.get(i) else {
        return "normal";
    };
    match l.layer_type.as_deref() {
        Some("guide") => "guide",
        Some("mask") => "mask",
        Some("folder") => "folder",
        _ => match l
            .parent_layer_index
            .and_then(|p| layers.get(p as usize))
            .and_then(|p| p.layer_type.as_deref())
        {
            Some("mask") => "masked",
            Some("guide") => "guided",
            _ => "normal",
        },
    }
}

/// The layer menu's Guide, Add Classic Motion Guide, Mask and Show Masking for a layer of `kind`
/// ([`layer_kind`]): (label, enabled, ticked), as legacy 5.5's. Show Masking is never ticked, and
/// picking it again leaves the layers locked.
fn type_items(kind: &str) -> [(&'static str, bool, bool); 4] {
    [
        ("Guide", matches!(kind, "normal" | "guide"), kind == "guide"),
        ("Add Classic Motion Guide", kind == "normal", false),
        ("Mask", matches!(kind, "normal" | "mask"), kind == "mask"),
        ("Show Masking", matches!(kind, "mask" | "masked"), false),
    ]
}

fn toggle(l: &Layer, kind: &str) -> String {
    if l.layer_type.as_deref() == Some(kind) {
        "normal".into()
    } else {
        kind.into()
    }
}

/// The layer's outline colour swatch.
pub fn outline_color(l: &Layer) -> Color32 {
    l.color
        .as_deref()
        .and_then(|c| c.strip_prefix('#'))
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .map_or(crate::theme::gray(0), |v| {
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        })
}

/// Shows the panel. Returns nothing; changes go to the session (frame, layer, playback).
/// The Timeline panel. Returns a menu command its context menus asked for (a menu and item
/// path, as the app's menus name it).
pub fn show(ui: &mut egui::Ui, s: &mut Session) -> Option<(&'static str, &'static str)> {
    let mut app: Option<(&'static str, &'static str)> = None;
    // A button's timeline: wider frames under Up, Over, Down and Hit, as in legacy 5.5.
    let button = match &s.current().timeline {
        ide_model::TimelineRef::Symbol(n) => s
            .doc
            .symbols
            .values()
            .any(|f| f.item.name.as_deref() == Some(n) && f.item.symbol_type() == "button"),
        _ => false,
    };
    let view = s.frame_view;
    let fw = if button {
        BUTTON_FRAME_W
    } else {
        view.frame_w()
    };
    let rh = view.row_h();
    let center = controls(ui, s);
    // The document as it is now: the session is edited while the rows are drawn.
    let doc = std::sync::Arc::clone(&s.doc);
    let Some(tl) = doc.timeline(&s.current().timeline) else {
        ui.weak("No timeline.");
        return None;
    };
    let layers: Vec<&Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
    let total = s.frame_count();
    let current = s.current().frame;

    let area = ui.available_rect_before_wrap();
    let grid_w = (area.width() - LAYERS_W).max(40.0);
    let visible_frames = (grid_w / fw).floor() as u32;
    // Horizontal scroll: wheel with Shift; and the playhead followed when it moves out of view, by
    // any means: past the right edge its frame is shown first, past the left edge last (legacy
    // 5.5). A frame partly shown is in view.
    let max_scroll = (total + 20).saturating_sub(visible_frames) as f32;
    if s.timeline_seen != Some(current) {
        let f = current as f32;
        if f < s.timeline_scroll.floor() {
            s.timeline_scroll = (f - visible_frames.saturating_sub(1) as f32).max(0.0);
        } else if f >= s.timeline_scroll.floor() + grid_w / fw {
            s.timeline_scroll = f;
        }
        s.timeline_seen = Some(current);
    }
    // Center Frame: the playhead in the middle of the frames shown.
    if center {
        s.timeline_scroll = current.saturating_sub(visible_frames / 2) as f32;
    }
    s.timeline_scroll = s.timeline_scroll.clamp(0.0, max_scroll.max(0.0));
    let first = s.timeline_scroll.floor() as u32;

    // Header: frame numbers and the playhead's box.
    let (header, hresp) =
        ui.allocate_exact_size(vec2(area.width(), HEADER_H), Sense::click_and_drag());
    let grid_x = header.left() + LAYERS_W;
    let painter = ui.painter();
    painter.rect_filled(header, 0.0, crate::theme::gray(0xee));
    // Above the layer columns: Show or Hide All Layers, Lock or Unlock All Layers, Show All
    // Layers as Outlines (each click: all on, or all off if all already are).
    {
        use crate::icons::Icon;
        let names = Rect::from_x_y_ranges(header.left()..=grid_x, header.y_range());
        let (eye, lock, outline) = columns(names);
        let over = hresp.hover_pos();
        for (r, icon, tip) in [
            (eye, Icon::Eye, "Show or Hide All Layers"),
            (lock, Icon::Padlock, "Lock or Unlock All Layers"),
            (outline, Icon::OutlineBox, "Show All Layers as Outlines"),
        ] {
            if over.is_some_and(|p| r.contains(p)) {
                hresp.clone().on_hover_text(tip);
            }
            crate::icons::paint(
                painter,
                Rect::from_center_size(r.center(), vec2(11.0, 11.0)),
                icon,
                true,
            );
        }
        if hresp.clicked()
            && let Some(p) = hresp.interact_pointer_pos()
        {
            let props: Option<Vec<Prop>> = if eye.contains(p) {
                let all = layers.iter().all(|l| l.visible != Some(false));
                Some(vec![Prop::Visible(!all)])
            } else if lock.contains(p) {
                let all = layers.iter().all(|l| l.locked == Some(true));
                Some(vec![Prop::Locked(!all)])
            } else if outline.contains(p) {
                let all = layers.iter().all(|l| l.outline == Some(true));
                Some(vec![Prop::Outline(!all)])
            } else {
                None
            };
            // Every layer at once, one History step named as a click on the column ("Hide Layers",
            // also when showing them).
            if let Some(props) = props {
                let all: Vec<usize> = (0..layers.len()).collect();
                for p in props {
                    let _ = s.layer_action(LayerAction::Column(all.clone(), p));
                }
            }
        }
    }
    // The Loop button's range under the frame numbers (legacy 5.5 draws them over it).
    if let Some((a, b)) = s.active_loop() {
        let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
        let band = Rect::from_x_y_ranges(
            fx(a).max(grid_x)..=fx(b + 1).min(header.right()),
            header.top() + 1.0..=header.bottom() - 1.0,
        );
        if band.width() > 0.0 {
            painter.rect_filled(band, 3.0, crate::theme::gray(0x80));
        }
    }
    for k in 0..=visible_frames {
        let f = first + k;
        let x = grid_x + k as f32 * fw;
        if button {
            if let Some(label) = BUTTON_STATES.get(f as usize) {
                painter.text(
                    pos2(x + fw / 2.0, header.center().y),
                    Align2::CENTER_CENTER,
                    *label,
                    FontId::proportional(9.0),
                    crate::theme::gray(0x40),
                );
            }
        } else if (f + 1).is_multiple_of(5) || f == 0 {
            painter.text(
                pos2(x + fw / 2.0, header.center().y),
                Align2::CENTER_CENTER,
                (f + 1).to_string(),
                FontId::proportional(9.0),
                crate::theme::gray(0x40),
            );
        }
        painter.line_segment(
            [pos2(x, header.bottom() - 3.0), pos2(x, header.bottom())],
            Stroke::new(1.0, crate::theme::gray(0xa0)),
        );
    }
    // The Loop button's range: a dark band with a handle at each end to drag (legacy 5.5).
    let loop_id = ui.id().with("loop-marker-drag");
    let mut loop_drag: Option<bool> = ui.ctx().data(|d| d.get_temp(loop_id));
    if let Some((a, b)) = s.active_loop() {
        let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
        let (x0, x1) = (fx(a), fx(b + 1));
        for x in [x0, x1] {
            if x >= grid_x && x <= header.right() {
                painter.circle(
                    pos2(x, header.center().y),
                    3.5,
                    crate::theme::gray(0xff),
                    Stroke::new(1.0, crate::theme::gray(0x30)),
                );
            }
        }
        if hresp.drag_started()
            && let Some(p) = hresp.interact_pointer_pos()
        {
            if (p.x - x0).abs() <= 4.0 {
                loop_drag = Some(true);
            } else if (p.x - x1).abs() <= 4.0 {
                loop_drag = Some(false);
            }
        }
    }
    if let Some(start) = loop_drag {
        if let Some(p) = hresp.interact_pointer_pos()
            && let Some((a, b)) = s.loop_range
        {
            let edge = (first as f32 + ((p.x - grid_x) / fw).max(0.0)).round() as u32;
            let last = total.saturating_sub(1);
            s.loop_range = Some(if start {
                (edge.min(b).min(last), b)
            } else {
                (a, edge.saturating_sub(1).max(a).min(last))
            });
        }
        if !hresp.dragged() || hresp.drag_stopped() {
            loop_drag = None;
        }
    }
    ui.ctx().data_mut(|d| match loop_drag {
        Some(v) => {
            d.insert_temp(loop_id, v);
        }
        None => d.remove::<bool>(loop_id),
    });
    // Onion skin markers: a band over the frames between them, a handle at each end to
    // drag (otherwise the header moves the playhead).
    let marker_id = ui.id().with("onion-marker-drag");
    let mut marker_drag: Option<bool> = ui.ctx().data(|d| d.get_temp(marker_id));
    if s.onion.markers_shown() {
        let (a, b) = s.onion.range(current, total);
        let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
        let (x0, x1) = (fx(a), fx(b + 1));
        let band = Rect::from_x_y_ranges(
            x0.max(grid_x)..=x1.min(header.right()),
            header.top() + 2.0..=header.bottom() - 2.0,
        );
        if band.width() > 0.0 {
            painter.rect_filled(band, 2.0, Color32::from_black_alpha(0x30));
        }
        for x in [x0, x1] {
            if x >= grid_x && x <= header.right() {
                painter.circle(
                    pos2(x, header.center().y),
                    3.0,
                    crate::theme::gray(0xff),
                    Stroke::new(1.0, crate::theme::gray(0x30)),
                );
            }
        }
        if hresp.drag_started()
            && let Some(p) = hresp.interact_pointer_pos()
        {
            if (p.x - x0).abs() <= 4.0 {
                marker_drag = Some(true);
            } else if (p.x - x1).abs() <= 4.0 {
                marker_drag = Some(false);
            }
        }
    }
    if loop_drag.is_some() {
        // A loop handle is being dragged.
    } else if let Some(start) = marker_drag {
        if let Some(p) = hresp.interact_pointer_pos() {
            let edge = (first as f32 + ((p.x - grid_x) / fw).max(0.0)).round() as u32;
            let f = if start { edge } else { edge.saturating_sub(1) };
            s.onion
                .set_marker(start, f.min(total.saturating_sub(1)), current);
        }
        if !hresp.dragged() || hresp.drag_stopped() {
            marker_drag = None;
        }
    } else if (hresp.clicked() || hresp.dragged())
        && let Some(p) = hresp.interact_pointer_pos()
        && p.x >= grid_x
    {
        let f = first + ((p.x - grid_x) / fw) as u32;
        s.playing = false;
        let before = s.current().frame;
        s.set_frame(f);
        // Scrub Audio: the stream sounds of the frame dragged to.
        let now = s.current().frame;
        if s.frame_view.scrub && hresp.dragged() && now != before {
            let tl = s.current().timeline.clone();
            let players: Vec<_> = crate::sound::frame_slices(&s.doc, &tl, now)
                .into_iter()
                .filter_map(|(rate, ch, pcm)| {
                    ide_player::preview::SoundPreview::play(rate, ch, std::sync::Arc::new(pcm)).ok()
                })
                .collect();
            SCRUB.with(|p| *p.borrow_mut() = players);
        }
    }
    ui.ctx().data_mut(|d| match marker_drag {
        Some(v) => {
            d.insert_temp(marker_id, v);
        }
        None => d.remove::<bool>(marker_id),
    });

    // Rows.
    let mut todo: Vec<Deferred> = Vec::new();
    let mut rows: Vec<(usize, Rect)> = Vec::new();
    let sel = s.frame_sel;
    let ranges = s.frame_ranges();
    let multi = s.multi_frames().is_some();
    let picked = |l: usize, f: u32| {
        ranges
            .iter()
            .any(|&(k, a, b)| k == l && (a..b).contains(&f))
    };
    let selected_layers = s.selected_layers();
    let id = ui.id().with("timeline-rows");
    let (mut rename, drag): (Option<(usize, String)>, Option<Drag>) = ui.ctx().data(|d| {
        (
            d.get_temp::<(usize, String)>(id.with("rename")),
            d.get_temp::<Drag>(id.with("drag")),
        )
    });
    let mut drag_next = drag;
    // Leave room for the scroll slider row below: a control's height plus the spacing
    // before it. Asking for more than the panel has makes a resizable panel grow every
    // frame (the stage above then shrinks away).
    let below = ui.spacing().interact_size.y + 2.0 * ui.spacing().item_spacing.y;
    // Keyframe previews render from the session as it is now (a renderer made on the first
    // one not cached).
    let preview_src: &Session = s;
    let mut preview_renderer: Option<ide_render::Renderer> = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height((ui.available_height() - below).max(0.0))
        .show(ui, |ui| {
            for (i, layer) in layers.iter().enumerate() {
                if in_closed_folder(&layers, i) {
                    continue;
                }
                let masked = layer
                    .parent_layer_index
                    .and_then(|p| layers.get(p as usize))
                    .is_some();
                // A layer 200% or 300% high: its name, icons and columns in the top strip, as tall
                // as any row.
                let (row, resp) = ui.allocate_exact_size(
                    vec2(area.width(), rh * height_multiplier(layer)),
                    Sense::click_and_drag(),
                );
                let head = Rect::from_min_size(row.min, vec2(row.width(), rh));
                rows.push((i, row));
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new(("timeline-row", i)), row));
                let painter = ui.painter_at(row);
                let selected = selected_layers.contains(&i);
                // Layer name column.
                let name_rect = Rect::from_min_size(row.min, vec2(LAYERS_W, row.height()));
                let name_head = Rect::from_min_size(row.min, vec2(LAYERS_W, rh));
                painter.rect_filled(
                    name_rect,
                    0.0,
                    if selected {
                        Colors::SELECTED
                    } else {
                        crate::theme::gray(0xe8)
                    },
                );
                let text_color = if selected {
                    Color32::WHITE
                } else {
                    crate::theme::gray(0)
                };
                let indent = if masked { 14.0 } else { 0.0 };
                // A folder's icon after its disclosure triangle.
                let indent = indent
                    + if layer.layer_type.as_deref() == Some("folder") {
                        7.0
                    } else {
                        0.0
                    };
                // Centred on the row (Short and the previews' rows differ in height).
                let icon = Rect::from_center_size(
                    pos2(row.left() + 11.0 + indent, head.center().y),
                    vec2(14.0, ROW_H),
                );
                layer_icon(&painter, icon, layer, masked, text_color);
                // A folder's disclosure triangle: click to open or close it.
                if layer.layer_type.as_deref() == Some("folder") {
                    let open = layer.open != Some(false);
                    let tri = Rect::from_center_size(
                        pos2(icon.left() - 4.0, head.center().y),
                        vec2(8.0, 8.0),
                    );
                    let c = tri.center();
                    let pts = if open {
                        vec![
                            pos2(c.x - 3.0, c.y - 2.0),
                            pos2(c.x + 3.0, c.y - 2.0),
                            pos2(c.x, c.y + 2.5),
                        ]
                    } else {
                        vec![
                            pos2(c.x - 2.0, c.y - 3.0),
                            pos2(c.x + 2.5, c.y),
                            pos2(c.x - 2.0, c.y + 3.0),
                        ]
                    };
                    painter.add(egui::Shape::convex_polygon(pts, text_color, Stroke::NONE));
                    if ui
                        .interact(tri.expand(2.0), id.with(("fold", i)), Sense::click())
                        .clicked()
                    {
                        todo.push(Box::new(move |s| {
                            // As legacy 5.5: the folder selected too.
                            let _ = s.layer_action(LayerAction::Set(i, Prop::Open(!open)));
                            s.selected_layer = Some(i);
                            s.frame_sel = None;
                        }));
                    }
                }
                let name_at = pos2(icon.right() + 4.0, head.center().y);
                match rename.as_mut().filter(|(k, _)| *k == i) {
                    Some((_, text)) => {
                        let half = (head.height() / 2.0).min(ROW_H / 2.0) - 1.0;
                        let r = Rect::from_min_max(
                            pos2(name_at.x, head.center().y - half),
                            pos2(name_rect.right() - 50.0, head.center().y + half),
                        );
                        let end = crate::theme::rename_field(ui, |ui| {
                            ui.put(
                                r,
                                egui::TextEdit::singleline(text)
                                    .id(id.with(("rename-field", i)))
                                    .font(FontId::proportional(11.0)),
                            )
                        });
                        if let Some(end) = end {
                            let name = text.trim().to_owned();
                            if end == crate::theme::RenameEnd::Commit
                                && !name.is_empty()
                                && layer.name.as_deref() != Some(&name)
                            {
                                todo.push(Box::new(move |s| {
                                    let _ = s.layer_action(LayerAction::Set(i, Prop::Name(name)));
                                }));
                            }
                            rename = None;
                        }
                    }
                    None => {
                        painter.text(
                            name_at,
                            Align2::LEFT_CENTER,
                            layer.name.as_deref().unwrap_or(""),
                            FontId::proportional(11.0),
                            text_color,
                        );
                    }
                }
                // The show/hide, lock and outline columns.
                let (eye, lock, outline) = columns(name_head);
                // As legacy 5.5: a dot, or a red cross (hidden) / a padlock (locked).
                let glyph = |r: Rect, icon: Option<crate::icons::Icon>| match icon {
                    Some(i) => crate::icons::paint(
                        &painter,
                        Rect::from_center_size(r.center(), vec2(11.0, 11.0)),
                        i,
                        true,
                    ),
                    None => {
                        painter.circle_filled(r.center(), 1.6, text_color);
                    }
                };
                // A column drag passing this layer shows what it will be.
                let passed = |c: u8| match drag {
                    Some(Drag::Column { col, value, lo, hi })
                        if col == c && (lo..=hi).contains(&i) =>
                    {
                        Some(value)
                    }
                    _ => None,
                };
                let hidden = passed(0).map_or(layer.visible == Some(false), |v| !v);
                let locked = passed(1).unwrap_or(layer.locked == Some(true));
                let outlined = passed(2).unwrap_or(layer.outline == Some(true));
                glyph(eye, hidden.then_some(crate::icons::Icon::Hidden));
                glyph(lock, locked.then_some(crate::icons::Icon::Padlock));
                let sw = Rect::from_center_size(outline.center(), vec2(8.0, 8.0));
                if outlined {
                    painter.rect_stroke(
                        sw,
                        0.0,
                        Stroke::new(1.5, outline_color(layer)),
                        egui::StrokeKind::Inside,
                    );
                } else {
                    painter.rect_filled(sw, 0.0, outline_color(layer));
                }
                // Frame cells.
                let grid = Rect::from_min_max(pos2(grid_x, row.top()), row.max);
                // Preview / Preview in Context: each visible keyframe's thumbnail.
                let thumbs: Vec<(u32, egui::TextureHandle)> = match view.preview() {
                    Some(mode) if !button => layer
                        .frames
                        .iter()
                        .flat_map(|l| l.iter())
                        .filter(|f| {
                            let st = f.index.unwrap_or(0);
                            st >= first
                                && st <= first + visible_frames
                                && f.elements.iter().any(|l| l.iter().next().is_some())
                        })
                        .filter_map(|f| {
                            let st = f.index.unwrap_or(0);
                            let t = preview_texture(
                                ui.ctx(),
                                preview_src,
                                &mut preview_renderer,
                                (i, st),
                                mode,
                                fw,
                            )?;
                            Some((st, t))
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                frames_row(
                    &painter,
                    grid,
                    layer,
                    first,
                    visible_frames,
                    total,
                    fw,
                    &doc,
                    view.tinted,
                    &thumbs,
                    rh,
                );
                for &(_, a, b) in ranges.iter().filter(|r| r.0 == i) {
                    let x0 = grid_x + (a as f32 - first as f32) * fw;
                    let x1 = grid_x + (b as f32 - first as f32) * fw;
                    let r = Rect::from_min_max(
                        pos2(x0.max(grid_x), row.top()),
                        pos2(x1.min(row.right()), row.bottom() - 1.0),
                    );
                    if r.width() > 0.0 {
                        painter.rect_filled(r, 0.0, Colors::SELECTED.gamma_multiply(0.45));
                    }
                }
                painter.line_segment(
                    [row.left_bottom(), row.right_bottom()],
                    Stroke::new(1.0, Colors::grid_line()),
                );
                let frame_at = |x: f32| first + ((x - grid_x).max(0.0) / fw) as u32;
                let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
                // A motion tween span's edges resize it.
                if let Some(h) = resp.hover_pos()
                    && h.x >= grid_x
                    && drag_next.is_none()
                    && motion_edge(layer, h.x, fx).is_some()
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                let (shift, one, alt) = ui.input(|inp| {
                    (
                        inp.modifiers.shift,
                        inp.modifiers.command,
                        inp.modifiers.alt,
                    )
                });
                // Option-click on a column: this layer alone shown (unlocked, normal), or all.
                let solo = |p: Prop| -> Box<dyn FnOnce(&mut Session)> {
                    Box::new(move |s| {
                        let _ = s.layer_action(LayerAction::Solo(i, p));
                    })
                };
                if let Some(p) = resp.interact_pointer_pos() {
                    if resp.double_clicked() && icon.expand2(vec2(2.0, 0.0)).contains(p) {
                        // The layer's icon: Layer Properties.
                        todo.push(Box::new(move |s| {
                            s.click_layer(i);
                            s.open_layer_props = Some(i);
                        }));
                    } else if resp.double_clicked()
                        && p.x < grid_x
                        && !eye.union(lock).union(outline).contains(p)
                    {
                        rename = Some((i, layer.name.clone().unwrap_or_default()));
                    } else if resp.double_clicked() && p.x >= grid_x && !shift && !one {
                        // As legacy 5.5: the whole keyframe span.
                        let f = frame_at(p.x);
                        todo.push(Box::new(move |s| s.select_span(i, f)));
                    } else if alt && resp.clicked() && eye.contains(p) {
                        todo.push(solo(Prop::Visible(true)));
                    } else if alt && resp.clicked() && lock.contains(p) {
                        todo.push(solo(Prop::Locked(true)));
                    } else if alt && resp.clicked() && outline.contains(p) {
                        todo.push(solo(Prop::Outline(true)));
                    } else if resp.clicked() || resp.secondary_clicked() {
                        if p.x >= grid_x {
                            let f = frame_at(p.x);
                            let keep = resp.secondary_clicked() && picked(i, f);
                            if !keep {
                                todo.push(Box::new(move |s| match (shift, s.frame_sel) {
                                    (true, Some(x)) => s.select_frames(
                                        (x.layers.0.min(i), x.layers.1.max(i)),
                                        (x.frames.0.min(f), x.frames.1.max(f + 1)),
                                    ),
                                    _ if one => s.cmd_click_frame(i, f),
                                    _ => s.click_frame(i, f, false),
                                }));
                            }
                        } else if resp.clicked() && eye.contains(p) {
                            let v = layer.visible == Some(false);
                            todo.push(Box::new(move |s| {
                                let _ = s.layer_action(LayerAction::Set(i, Prop::Visible(v)));
                            }));
                        } else if resp.clicked() && lock.contains(p) {
                            let v = layer.locked != Some(true);
                            todo.push(Box::new(move |s| {
                                let _ = s.layer_action(LayerAction::Set(i, Prop::Locked(v)));
                            }));
                        } else if resp.clicked() && outline.contains(p) {
                            let v = layer.outline != Some(true);
                            todo.push(Box::new(move |s| {
                                let _ = s.layer_action(LayerAction::Set(i, Prop::Outline(v)));
                            }));
                        } else if shift || one {
                            // Shift: a range of layers, Cmd: one more or one fewer.
                            todo.push(Box::new(move |s| s.click_layer_more(i, shift)));
                        } else {
                            // All its frames and what it holds.
                            todo.push(Box::new(move |s| s.click_layer(i)));
                        }
                    }
                    if resp.drag_started() {
                        let f = frame_at(p.x);
                        // Several ranges don't move together (a new selection instead).
                        let on_sel = picked(i, f) && !multi;
                        // Cmd/Ctrl on a span's last frame: dragging sets where it ends (the
                        // frame pressed: a drag starts a few pixels on).
                        let pressed = ui
                            .input(|inp| inp.pointer.press_origin())
                            .map_or(f, |o| frame_at(o.x));
                        let span_end = ui
                            .input(|inp| inp.modifiers.command)
                            .then(|| span_ending_at(layer, pressed))
                            .flatten();
                        let origin = ui.input(|inp| inp.pointer.press_origin()).unwrap_or(p);
                        let column = [eye, lock, outline]
                            .iter()
                            .position(|r| r.contains(origin))
                            .map(|c| Drag::Column {
                                col: c as u8,
                                value: match c {
                                    0 => layer.visible == Some(false),
                                    1 => layer.locked != Some(true),
                                    _ => layer.outline != Some(true),
                                },
                                lo: i,
                                hi: i,
                            });
                        let edge = (origin.x >= grid_x)
                            .then(|| motion_edge(layer, origin.x, fx))
                            .flatten();
                        // A selected property keyframe, alone.
                        let key = sel.is_some_and(|x| {
                            x.layers == (i, i) && x.frames == (pressed, pressed + 1)
                        }) && property_key_at(layer, pressed);
                        drag_next = Some(if let Some(c) = column {
                            c
                        } else if let Some((start, end, left)) = edge {
                            Drag::SpanEdge {
                                layer: i,
                                start,
                                end,
                                left,
                            }
                        } else if key && p.x >= grid_x {
                            Drag::Key {
                                layer: i,
                                from: pressed,
                            }
                        } else if let Some(start) = span_end.filter(|_| p.x >= grid_x) {
                            Drag::SpanEnd {
                                layer: i,
                                start,
                                frame: pressed,
                            }
                        } else if p.x >= grid_x && on_sel {
                            Drag::Move { layer: i, frame: f }
                        } else if p.x >= grid_x {
                            // From the frame pressed (the drag starts a few pixels on).
                            Drag::Frames {
                                layer: i,
                                frame: pressed,
                                add: ui.input(|inp| inp.modifiers.command),
                            }
                        } else {
                            Drag::Layer(i)
                        });
                        if p.x < grid_x && column.is_none() {
                            // Several selected: they go together.
                            todo.push(Box::new(move |s| s.press_layer(i)));
                        }
                    }
                }
                resp.context_menu(|ui| {
                    let on_frames = ui
                        .ctx()
                        .data(|d| d.get_temp::<bool>(id.with("menu-frames")))
                        .unwrap_or(true);
                    if on_frames {
                        // Legacy 5.5's frame menu: a motion tween's span has its own (MENU 100),
                        // other frames MENU 99.
                        let at = sel
                            .filter(|f| (f.layers.0..=f.layers.1).contains(&i))
                            .map_or(current, |f| f.frames.0);
                        let tl_ref = preview_src.current().timeline.clone();
                        let motion = ide_command::motion::span_at(&preview_src.doc, &tl_ref, i, at)
                            .is_some();
                        let armature = layers
                            .get(i)
                            .is_some_and(|l| ide_command::ik::is_armature(l));
                        let entries = if motion {
                            MOTION_FRAME_MENU
                        } else if armature {
                            ARMATURE_FRAME_MENU
                        } else {
                            FRAME_MENU
                        };
                        let state = MenuState::of(preview_src);
                        frame_menu(ui, entries, &state, &mut todo, &mut app);
                    } else {
                        let all: Vec<usize> = (0..layers.len()).collect();
                        let others: Vec<usize> = all.iter().copied().filter(|&k| k != i).collect();
                        let folders: Vec<usize> = all
                            .iter()
                            .copied()
                            .filter(|&k| layers[k].layer_type.as_deref() == Some("folder"))
                            .collect();
                        let folder = layer.layer_type.as_deref() == Some("folder");
                        // Show Masking: the mask and what it masks, locked.
                        let mask = match layer.layer_type.as_deref() {
                            Some("mask") => Some(i),
                            _ => layer.parent_layer_index.map(|p| p as usize).filter(|&p| {
                                layers.get(p).and_then(|l| l.layer_type.as_deref()) == Some("mask")
                            }),
                        };
                        let masking: Vec<usize> =
                            mask.map_or(Vec::new(), |m| {
                                std::iter::once(m)
                                    .chain(all.iter().copied().filter(|&k| {
                                        layers[k].parent_layer_index == Some(m as u32)
                                    }))
                                    .collect()
                            });
                        let types = type_items(layer_kind(&layers, i));
                        let on = |label: &str| types.iter().any(|t| t.0 == label && t.1);
                        let can_paste = preview_src.layer_clip.is_some();
                        // Legacy 5.5's layer menu (MENU 107).
                        let items: Vec<(&str, Option<LayerAction>)> = vec![
                            (
                                "Show All",
                                // Greyed with none hidden or locked.
                                layers
                                    .iter()
                                    .any(|l| l.visible == Some(false) || l.locked == Some(true))
                                    .then_some(LayerAction::ShowAll),
                            ),
                            (
                                "Lock Others",
                                Some(LayerAction::SetMany(others.clone(), Prop::Locked(true))),
                            ),
                            (
                                "Hide Others",
                                Some(LayerAction::SetMany(others.clone(), Prop::Visible(false))),
                            ),
                            ("-", None),
                            ("Insert Layer", Some(LayerAction::New(Kind::Normal))),
                            ("Delete Layers", Some(LayerAction::Delete)),
                            ("-", None),
                            ("Cut Layers", Some(LayerAction::Cut)),
                            ("Copy Layers", Some(LayerAction::Copy)),
                            ("Paste Layers", can_paste.then_some(LayerAction::Paste)),
                            ("Duplicate Layers", Some(LayerAction::Duplicate)),
                            ("-", None),
                            (
                                "Guide",
                                on("Guide").then(|| {
                                    LayerAction::Set(i, Prop::Type(toggle(layer, "guide")))
                                }),
                            ),
                            (
                                "Add Classic Motion Guide",
                                on("Add Classic Motion Guide").then_some(LayerAction::MotionGuide),
                            ),
                            ("-", None),
                            (
                                "Mask",
                                on("Mask").then(|| {
                                    LayerAction::Set(i, Prop::Type(toggle(layer, "mask")))
                                }),
                            ),
                            (
                                "Show Masking",
                                (on("Show Masking") && !masking.is_empty()).then(|| {
                                    LayerAction::SetMany(masking.clone(), Prop::Locked(true))
                                }),
                            ),
                            ("-", None),
                            ("Insert Folder", Some(LayerAction::New(Kind::Folder))),
                            ("Delete Folder", folder.then_some(LayerAction::Delete)),
                            (
                                "Expand Folder",
                                folder.then_some(LayerAction::Set(i, Prop::Open(true))),
                            ),
                            (
                                "Collapse Folder",
                                folder.then_some(LayerAction::Set(i, Prop::Open(false))),
                            ),
                            ("-", None),
                            (
                                "Expand All Folders",
                                (!folders.is_empty()).then(|| {
                                    LayerAction::SetMany(folders.clone(), Prop::Open(true))
                                }),
                            ),
                            (
                                "Collapse All Folders",
                                (!folders.is_empty()).then(|| {
                                    LayerAction::SetMany(folders.clone(), Prop::Open(false))
                                }),
                            ),
                            ("-", None),
                        ];
                        for (label, a) in items {
                            if label == "-" {
                                ui.separator();
                                continue;
                            }
                            let text = if types.iter().any(|t| t.0 == label && t.2) {
                                format!("✔ {label}")
                            } else {
                                label.to_owned()
                            };
                            if ui
                                .add_enabled(a.is_some(), egui::Button::new(text))
                                .clicked()
                                && let Some(a) = a
                            {
                                if a == LayerAction::Paste {
                                    let item = ("Edit", "Timeline ▸ Paste Layers");
                                    todo.push(Box::new(move |s| s.selected_layer = Some(i)));
                                    app = Some(item);
                                    ui.close();
                                    continue;
                                }
                                // Lock Others / Hide Others: this layer unlocked or shown.
                                let mine = match (label, &a) {
                                    ("Lock Others", _) if layer.locked == Some(true) => {
                                        Some(LayerAction::Set(i, Prop::Locked(false)))
                                    }
                                    ("Hide Others", _) if layer.visible == Some(false) => {
                                        Some(LayerAction::Set(i, Prop::Visible(true)))
                                    }
                                    _ => None,
                                };
                                todo.push(Box::new(move |s| {
                                    s.selected_layer = Some(i);
                                    let _ = s.layer_action(a);
                                    if let Some(m) = mine {
                                        let _ = s.layer_action(m);
                                    }
                                }));
                                ui.close();
                            }
                        }
                        if ui.button("Properties…").clicked() {
                            todo.push(Box::new(move |s| {
                                s.selected_layer = Some(i);
                                s.open_layer_props = Some(i);
                            }));
                            ui.close();
                        }
                    }
                });
                if resp.secondary_clicked()
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    let on_frames = p.x >= grid_x;
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(id.with("menu-frames"), on_frames));
                    if !on_frames {
                        todo.push(Box::new(move |s| {
                            // One of several selected layers keeps them selected.
                            let set = s.selected_layers();
                            if set.len() > 1 && set.contains(&i) {
                                s.layer_set = Some((set, i));
                            }
                            s.selected_layer = Some(i);
                            s.frame_sel = None;
                        }));
                    }
                }
            }
        });
    // Dragging: across frame cells extends the selection; a layer moves to where it drops.
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let released = ui.input(|i| i.pointer.any_released());
    let row_at = |y: f32| {
        rows.iter()
            .find(|(_, r)| (r.top()..r.bottom()).contains(&y))
            .map(|(i, r)| (*i, y < r.center().y))
    };
    if let (Some(d), Some(p)) = (drag_next, pointer) {
        let span_limits = match d {
            Drag::SpanEdge { layer, start, .. } => {
                let tl = preview_src.current().timeline.clone();
                ide_command::motion::span_at(&preview_src.doc, &tl, layer, start).and_then(
                    |(fp, _)| ide_command::motion::span_edge_limits(&preview_src.doc, &fp),
                )
            }
            _ => None,
        };
        match d {
            Drag::Frames { layer, frame, add } => {
                let (l2, _) = row_at(p.y).unwrap_or((layer, true));
                let f2 = first + ((p.x - grid_x).max(0.0) / fw) as u32;
                let frames = (frame.min(f2), frame.max(f2) + 1);
                if !add {
                    todo.push(Box::new(move |s| s.select_frames((layer, l2), frames)));
                } else if released {
                    todo.push(Box::new(move |s| s.cmd_add_frames((layer, l2), frames)));
                } else {
                    // The cells to be added.
                    let (top, bottom) = (layer.min(l2), layer.max(l2));
                    let t = rows.iter().find(|(k, _)| *k == top).map(|(_, r)| r.top());
                    let b = rows
                        .iter()
                        .find(|(k, _)| *k == bottom)
                        .map(|(_, r)| r.bottom());
                    if let (Some(t), Some(b)) = (t, b) {
                        let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
                        ui.painter().rect_filled(
                            Rect::from_min_max(pos2(fx(frames.0), t), pos2(fx(frames.1), b)),
                            0.0,
                            Colors::SELECTED.gamma_multiply(0.45),
                        );
                    }
                }
            }
            Drag::Move { layer, frame } => {
                let (l2, _) = row_at(p.y).unwrap_or((layer, true));
                let f2 = first + ((p.x - grid_x).max(0.0) / fw) as u32;
                let (dl, df) = (
                    l2 as isize - layer as isize,
                    i64::from(f2) - i64::from(frame),
                );
                if let Some(x) = sel {
                    // Where the frames would go.
                    let top = rows
                        .iter()
                        .find(|(k, _)| *k as isize == x.layers.0 as isize + dl)
                        .map(|(_, r)| r.top());
                    let bottom = rows
                        .iter()
                        .find(|(k, _)| *k as isize == x.layers.1 as isize + dl)
                        .map(|(_, r)| r.bottom());
                    if let (Some(t), Some(b)) = (top, bottom) {
                        let fx = |f: i64| grid_x + (f as f32 - first as f32) * fw;
                        let r = Rect::from_min_max(
                            pos2(fx(i64::from(x.frames.0) + df), t),
                            pos2(fx(i64::from(x.frames.1) + df), b),
                        );
                        ui.painter().rect_stroke(
                            r,
                            0.0,
                            Stroke::new(2.0, crate::theme::gray(0)),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                if released && (dl != 0 || df != 0) {
                    let copy = ui.input(|i| i.modifiers.alt);
                    todo.push(Box::new(move |s| {
                        if let Err(e) = s.drag_frames(dl, df, copy) {
                            log::warn!("Move Frames: {e}");
                        }
                    }));
                }
            }
            Drag::SpanEdge {
                layer,
                start,
                end,
                left,
            } => {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                // The edge goes to the frame boundary nearest the pointer.
                let b = (first as f32 + ((p.x - grid_x) / fw).round()).max(0.0) as u32;
                // Over the keyframe beside it as far as legacy 5.5 lets it.
                let (lo, hi) = span_limits.unwrap_or((start, Some(end)));
                let (s2, e2) = if left {
                    (b.clamp(lo, end), end)
                } else {
                    let e = b.saturating_sub(1).max(start);
                    (start, hi.map_or(e, |m| e.min(m)))
                };
                if let Some((_, r)) = rows.iter().find(|(k, _)| *k == layer) {
                    let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
                    ui.painter().rect_stroke(
                        Rect::from_min_max(pos2(fx(s2), r.top()), pos2(fx(e2 + 1), r.bottom())),
                        0.0,
                        Stroke::new(2.0, crate::theme::gray(0)),
                        egui::StrokeKind::Inside,
                    );
                }
                if released && (s2, e2) != (start, end) {
                    let keep = ui.input(|i| i.modifiers.shift);
                    todo.push(Box::new(move |s| {
                        if let Err(e) = s.drag_span_edge(layer, start, s2, e2, keep) {
                            log::warn!("motion span: {e}");
                        }
                    }));
                }
            }
            Drag::Key { layer, from } => {
                let to = first + ((p.x - grid_x).max(0.0) / fw) as u32;
                if let Some((_, r)) = rows.iter().find(|(k, _)| *k == layer) {
                    let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
                    ui.painter().rect_stroke(
                        Rect::from_min_max(pos2(fx(to), r.top()), pos2(fx(to + 1), r.bottom())),
                        0.0,
                        Stroke::new(2.0, crate::theme::gray(0)),
                        egui::StrokeKind::Inside,
                    );
                }
                if released && to != from {
                    let copy = ui.input(|i| i.modifiers.alt);
                    todo.push(Box::new(move |s| {
                        if let Err(e) = s.drag_property_key(layer, from, to, copy) {
                            log::warn!("property keyframe: {e}");
                        }
                    }));
                }
            }
            Drag::SpanEnd {
                layer,
                start,
                frame,
            } => {
                let f2 = (first + ((p.x - grid_x).max(0.0) / fw) as u32).max(start);
                // The span as it would be.
                if let Some((_, r)) = rows.iter().find(|(k, _)| *k == layer) {
                    let fx = |f: u32| grid_x + (f as f32 - first as f32) * fw;
                    ui.painter().rect_stroke(
                        Rect::from_min_max(pos2(fx(start), r.top()), pos2(fx(f2 + 1), r.bottom())),
                        0.0,
                        Stroke::new(2.0, crate::theme::gray(0)),
                        egui::StrokeKind::Inside,
                    );
                }
                if released && f2 != frame {
                    todo.push(Box::new(move |s| {
                        let sel = crate::session::FrameSel {
                            layers: (layer, layer),
                            frames: (frame, frame + 1),
                        };
                        let op = ide_command::frames::Op::SpanEnd(frame, f2);
                        if let Err(e) = s.frames_op("Frame Span", sel, &op) {
                            log::warn!("Frame Span: {e}");
                        }
                    }));
                }
            }
            Drag::Column { col, value, lo, hi } => {
                let (lo, hi) = match row_at(p.y) {
                    Some((l, _)) => (lo.min(l), hi.max(l)),
                    None => (lo, hi),
                };
                drag_next = Some(Drag::Column { col, value, lo, hi });
                if released {
                    let which: Vec<usize> = rows
                        .iter()
                        .map(|(k, _)| *k)
                        .filter(|k| (lo..=hi).contains(k))
                        .collect();
                    let prop = match col {
                        0 => Prop::Visible(value),
                        1 => Prop::Locked(value),
                        _ => Prop::Outline(value),
                    };
                    todo.push(Box::new(move |s| {
                        if let Err(e) = s.layer_action(LayerAction::Column(which, prop)) {
                            log::warn!("Layers: {e}");
                        }
                    }));
                }
            }
            // On the trash can: deleted.
            Drag::Layer(from)
                if ui
                    .ctx()
                    .data(|d| d.get_temp::<Rect>(egui::Id::new("timeline-trash")))
                    .is_some_and(|r| r.contains(p)) =>
            {
                if released {
                    todo.push(Box::new(move |s| {
                        s.press_layer(from);
                        if let Err(e) = s.layer_action(LayerAction::Delete) {
                            log::warn!("Delete Layer: {e}");
                        }
                    }));
                }
            }
            Drag::Layer(from) => {
                if let Some((to, above)) = row_at(p.y) {
                    let r = rows.iter().find(|(k, _)| *k == to).map(|(_, r)| *r);
                    // Right of a child's icon: joins the mask or guide layer above the line.
                    let join = r.is_some_and(|r| p.x >= r.left() + 18.0);
                    let joins = |upper: Option<usize>| {
                        upper.and_then(|u| ide_command::layers::drop_parent(&layers, u, join))
                    };
                    let upper = if above { to.checked_sub(1) } else { Some(to) };
                    // The line drawn at the child level when the layer would join.
                    let child = upper != Some(from)
                        && joins(upper).flatten().is_some_and(|p| {
                            upper.is_some_and(|u| {
                                p as usize == u || layers[u].parent_layer_index == Some(p)
                            })
                        });
                    // Over the middle of a folder: into it (the folder outlined).
                    let into = r.is_some_and(|r| (p.y - r.center().y).abs() < r.height() / 4.0)
                        && layers.get(to).and_then(|l| l.layer_type.as_deref()) == Some("folder");
                    if let Some(r) = r {
                        if into {
                            ui.painter().rect_stroke(
                                Rect::from_min_size(r.min, vec2(LAYERS_W, r.height())),
                                0.0,
                                Stroke::new(2.0, crate::theme::gray(0)),
                                egui::StrokeKind::Inside,
                            );
                        } else {
                            let y = if above { r.top() } else { r.bottom() };
                            // From the left edge, or from the child level with a circle.
                            let x0 = r.left() + if child { 18.0 } else { 2.0 };
                            let ink = crate::theme::gray(0);
                            ui.painter().line_segment(
                                [pos2(x0, y), pos2(r.left() + LAYERS_W, y)],
                                Stroke::new(2.0, ink),
                            );
                            ui.painter()
                                .circle_stroke(pos2(x0, y), 2.5, Stroke::new(1.0, ink));
                        }
                    }
                    if released && to != from {
                        todo.push(Box::new(move |s| {
                            s.press_layer(from);
                            let a = if into {
                                LayerAction::IntoFolder(to)
                            } else {
                                LayerAction::Move {
                                    to,
                                    above,
                                    join: Some(join),
                                }
                            };
                            if let Err(e) = s.layer_action(a) {
                                log::warn!("Move Layer: {e}");
                            }
                        }));
                    }
                }
            }
        }
    }
    if released {
        drag_next = None;
    }
    ui.ctx().data_mut(|d| {
        match &rename {
            Some(r) => {
                d.insert_temp(id.with("rename"), r.clone());
            }
            None => d.remove::<(usize, String)>(id.with("rename")),
        }
        match drag_next {
            Some(x) => {
                d.insert_temp(id.with("drag"), x);
            }
            None => d.remove::<Drag>(id.with("drag")),
        }
    });
    for f in todo {
        f(s);
    }

    // The playhead across the rows.
    let x = grid_x + (current as f32 - first as f32 + 0.5) * fw;
    if (grid_x..=area.right()).contains(&x) {
        let top = header.top();
        let bottom = ui.min_rect().bottom();
        let painter = ui.painter();
        painter.line_segment(
            [pos2(x, top), pos2(x, bottom)],
            Stroke::new(1.0, Colors::PLAYHEAD),
        );
        painter.rect_filled(
            Rect::from_center_size(pos2(x, header.center().y), vec2(fw, HEADER_H - 2.0)),
            1.0,
            Colors::PLAYHEAD.gamma_multiply(0.6),
        );
    }

    // Horizontal scroll.
    let hover = ui.rect_contains_pointer(area);
    if hover {
        let (d, shift) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers.shift));
        let dx = if shift { d.y } else { d.x };
        if dx != 0.0 {
            s.timeline_scroll = (s.timeline_scroll - dx / fw).clamp(0.0, max_scroll.max(0.0));
        }
    }
    ui.horizontal(|ui| {
        ui.add_space(LAYERS_W);
        ui.spacing_mut().slider_width = (grid_w - 20.0).max(40.0);
        ui.add(
            egui::Slider::new(&mut s.timeline_scroll, 0.0..=max_scroll.max(0.0)).show_value(false),
        );
    });
    app
}

/// The frame cells of one layer: spans, keyframe dots, tweens, labels and scripts.
#[allow(clippy::too_many_arguments)]
fn frames_row(
    painter: &egui::Painter,
    grid: Rect,
    layer: &Layer,
    first: u32,
    n: u32,
    total: u32,
    fw: f32,
    doc: &ide_model::Document,
    tinted: bool,
    thumbs: &[(u32, egui::TextureHandle)],
    base_h: f32,
) {
    let row_h = grid.height();
    // Where a cell's markers go: as a normal row's, in its bottom strip on a taller layer (keyframe
    // dots and span ends at the bottom).
    let mark = |r: Rect| pos2(r.center().x, r.bottom() - (base_h - 1.0) / 2.0);
    painter.rect_filled(grid, 0.0, Colors::grid_bg());
    for k in 0..n {
        let f = first + k;
        if (f + 1).is_multiple_of(5) && f < total {
            let x = grid.left() + k as f32 * fw;
            painter.rect_filled(
                Rect::from_min_size(pos2(x, grid.top()), vec2(fw, row_h)),
                0.0,
                Colors::five(),
            );
        }
    }
    let cell = |f: u32| -> Option<Rect> {
        let k = f.checked_sub(first)?;
        (k <= n).then(|| {
            Rect::from_min_size(
                pos2(grid.left() + k as f32 * fw, grid.top()),
                vec2(fw, row_h - 1.0),
            )
        })
    };
    if layer.layer_type.as_deref() == Some("folder") {
        return;
    }
    for (ki, fr) in layer.frames.iter().flat_map(|l| l.iter()).enumerate() {
        let start = fr.index.unwrap_or(0);
        let dur = fr.duration().max(1);
        let end = start + dur - 1;
        if end < first || start > first + n {
            continue;
        }
        let has_content = fr.elements.iter().any(|l| l.iter().next().is_some());
        // Tinted Frames off: spans aren't coloured (tweens keep their arrow).
        let fill = if tinted {
            tween_color(fr).unwrap_or(if has_content {
                Colors::content()
            } else {
                Colors::grid_bg()
            })
        } else {
            Colors::grid_bg()
        };
        let (a, b) = (start.max(first), end.min(first + n));
        if let (Some(ra), Some(rb)) = (cell(a), cell(b)) {
            let span = Rect::from_min_max(ra.min, rb.max);
            painter.rect_filled(span, 0.0, fill);
            painter.rect_stroke(
                span,
                0.0,
                Stroke::new(1.0, Colors::span_line()),
                egui::StrokeKind::Inside,
            );
            let poses = pose_offsets(fr);
            if ide_tween::xfl::motion_object(fr).is_some() || poses.is_some() {
                // A motion tween: its property keyframes as diamonds, those of the kinds
                // View Keyframes shows. An armature: its poses, the first one too.
                let times: Vec<u32> = match &poses {
                    Some(p) => p.iter().copied().filter(|&t| t < dur).collect(),
                    None => ide_command::motion_span::key_offsets(fr)
                        .into_iter()
                        .filter(|&t| t > 0 && t < dur)
                        .collect(),
                };
                for t in times {
                    if let Some(r) = cell(start + t) {
                        let c = mark(r) + vec2(0.0, 4.0);
                        let d = 3.0;
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                pos2(c.x, c.y - d),
                                pos2(c.x + d, c.y),
                                pos2(c.x, c.y + d),
                                pos2(c.x - d, c.y),
                            ],
                            crate::theme::ink_on(fill),
                            Stroke::NONE,
                        ));
                    }
                }
            } else if tween_color(fr).is_some() && dur > 1 {
                let y = mark(span).y;
                let ink = match crate::theme::ink_on(fill) {
                    Color32::BLACK => Color32::from_gray(0x30),
                    ink => ink,
                };
                if ide_command::frames::tween_warning(layer, ki).is_some() {
                    // A tween that can't play: dashed, as legacy 5.5 draws it.
                    let (x0, x1) = (span.left() + fw * 0.5, span.right() - 3.0);
                    let mut x = x0;
                    while x + 1.5 <= x1 {
                        painter.line_segment([pos2(x, y), pos2(x + 1.5, y)], Stroke::new(1.0, ink));
                        x += 3.0;
                    }
                } else {
                    // The tween arrow.
                    painter.line_segment(
                        [pos2(span.left() + fw, y), pos2(span.right() - 3.0, y)],
                        Stroke::new(1.0, ink),
                    );
                }
            }
            // A sound: its waveform across the frames it plays over (as far as the span), the part
            // of it and the repeats the keyframe plays, as legacy 5.5 draws it in the layer.
            if let Some(fs) = ide_command::sound::FrameSound::of(fr)
                && let Some(w) = crate::sound::wave(doc, &fs.name)
            {
                let rate = f64::from(w.pcm.rate.max(1));
                let fps = doc.dom.frame_rate().max(1.0);
                let per_frame = rate / fps;
                let part = crate::sound::cut(&w.pcm, &fs);
                let plays = crate::sound::plays(&fs);
                let len = (part.len() as f64 * plays / per_frame).ceil() as u32;
                let last = start.saturating_add(len.max(1) - 1).min(end).min(first + n);
                if let (Some(ra), Some(rb)) = (cell(start.max(first)), cell(last)) {
                    let area = Rect::from_min_max(ra.min, rb.max).shrink2(vec2(0.0, 2.0));
                    let from = f64::from(start.max(first) - start) * per_frame;
                    let to = f64::from(last + 1 - start) * per_frame;
                    let color = Palette::current().span_wave;
                    w.draw_plays(painter, area, 0, from, to, part, plays, color);
                }
            }
            if tween_color(fr).is_none()
                && dur > 1
                && let Some(r) = cell(end)
            {
                // The span's last frame: a hollow box.
                painter.rect_stroke(
                    Rect::from_center_size(mark(r) + vec2(0.0, 3.0), vec2(4.0, 6.0)),
                    0.0,
                    Stroke::new(1.0, Colors::span_line()),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if let Some(r) = cell(start) {
            let c = mark(r) + vec2(0.0, 4.0);
            // Dots and labels dark on a span, the field's ink on the bare field.
            let ink = crate::theme::ink_on(fill);
            if pose_offsets(fr).is_some() {
                // An armature's first pose has its diamond instead.
            } else if has_content {
                painter.circle_filled(c, 2.6, ink);
            } else {
                painter.circle_stroke(c, 2.6, Stroke::new(1.0, ink));
            }
            if fr.actionscript.is_some() {
                painter.text(
                    r.left_top() + Vec2::new(1.0, 0.0),
                    Align2::LEFT_TOP,
                    "a",
                    FontId::proportional(8.0),
                    ink,
                );
            }
            if let Some(name) = fr.name.as_deref().filter(|n| !n.is_empty()) {
                let p = r.left_top() + Vec2::new(2.0, 1.0);
                painter.text(
                    p,
                    Align2::LEFT_TOP,
                    "⚑",
                    FontId::proportional(8.0),
                    Colors::PLAYHEAD,
                );
                // The label's text when it fits in the span after the flag (so wider frames show
                // more labels, as in legacy 5.5).
                let font = FontId::proportional(9.0);
                let galley = painter.layout_no_wrap(name.to_owned(), font.clone(), ink);
                let room = dur as f32 * fw - 11.0;
                if galley.size().x <= room {
                    painter.text(Pos2::new(p.x + 9.0, p.y), Align2::LEFT_TOP, name, font, ink);
                }
            }
        }
    }
    // Preview / Preview in Context: each keyframe's thumbnail over its cell.
    for (f, t) in thumbs {
        if let Some(r) = cell(*f) {
            let r = Rect::from_min_size(r.min, vec2(fw, row_h - 1.0));
            painter.rect_filled(r, 0.0, Colors::grid_bg());
            painter.image(
                t.id(),
                Rect::from_center_size(r.center(), Vec2::splat(fw.min(row_h - 1.0))),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, Colors::span_line()),
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// The layer buttons (New Layer, New Folder, Delete), play/stop and stepping buttons, Center Frame
/// and Loop, the onion skin buttons, and Current Frame, Frame Rate and Elapsed Time (typed or
/// dragged, as legacy 5.5's). Returns whether Center Frame was
/// clicked.
fn controls(ui: &mut egui::Ui, s: &mut Session) -> bool {
    let mut center = false;
    ui.horizontal(|ui| {
        use crate::icons::{Icon, small_button};
        for (icon, tip, a) in [
            (Icon::NewLayer, "New Layer", LayerAction::New(Kind::Normal)),
            (
                Icon::NewFolder,
                "New Folder",
                LayerAction::New(Kind::Folder),
            ),
            (Icon::Trash, "Delete", LayerAction::Delete),
        ] {
            let r = small_button(ui, icon, false, true).on_hover_text(tip);
            if icon == Icon::Trash {
                // Where a dragged layer is dropped to delete it.
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new("timeline-trash"), r.rect));
            }
            if r.clicked()
                && let Err(e) = s.layer_action(a)
            {
                log::warn!("{tip}: {e}");
            }
        }
        ui.separator();
        if small_button(ui, Icon::Rewind, false, true)
            .on_hover_text("Go to first frame")
            .clicked()
        {
            s.playing = false;
            s.set_frame(0);
        }
        if small_button(ui, Icon::StepBack, false, true)
            .on_hover_text("Step back one frame")
            .clicked()
        {
            s.playing = false;
            s.step(-1);
        }
        let label = if s.playing { Icon::Pause } else { Icon::Play };
        if small_button(ui, label, false, true)
            .on_hover_text("Play")
            .clicked()
        {
            s.playing = !s.playing;
            s.play_clock = 0.0;
        }
        if small_button(ui, Icon::StepForward, false, true)
            .on_hover_text("Step forward one frame")
            .clicked()
        {
            s.playing = false;
            s.step(1);
        }
        if small_button(ui, Icon::GoToEnd, false, true)
            .on_hover_text("Go to last frame")
            .clicked()
        {
            s.playing = false;
            let n = s.frame_count();
            s.set_frame(n - 1);
        }
        ui.separator();
        center = small_button(ui, Icon::CenterFrame, false, true)
            .on_hover_text("Center Frame")
            .clicked();
        if small_button(ui, Icon::Loop, s.loop_on, true)
            .on_hover_text("Loop")
            .clicked()
        {
            s.toggle_loop();
        }
        ui.separator();
        onion_controls(ui, s);
        ui.separator();
        frame_fields(ui, s);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            frame_view_menu(ui, &mut s.frame_view);
        });
    });
    center
}

/// Current Frame (1 to the last frame), Frame Rate (one "Modify FLA Document" step) and Elapsed
/// Time (seconds; the frame at the nearest whole frame), each typed or dragged (500 went to the
/// last frame, 2.05 s at 12 fps to index 25).
fn frame_fields(ui: &mut egui::Ui, s: &mut Session) {
    let fps = s.doc.dom.frame_rate().max(0.01);
    let total = s.frame_count().max(1);
    let f = s.current().frame;
    let mut frame = f + 1;
    if ui
        .add(egui::DragValue::new(&mut frame).range(1..=total).speed(1.0))
        .on_hover_text("Current Frame")
        .changed()
    {
        s.playing = false;
        s.set_frame(frame.clamp(1, total) - 1);
    }
    // Applied when the drag or the typing ends: one History step.
    let rate_id = ui.id().with("fps-edit");
    let mut rate = ui.ctx().data(|d| d.get_temp::<f64>(rate_id)).unwrap_or(fps);
    let r = ui
        .add(
            egui::DragValue::new(&mut rate)
                .range(0.01..=120.0)
                .speed(1.0)
                .fixed_decimals(2)
                .suffix(" fps"),
        )
        .on_hover_text("Frame Rate");
    if r.changed() || r.has_focus() || r.dragged() {
        ui.ctx().data_mut(|d| d.insert_temp(rate_id, rate));
    }
    let done = r.drag_stopped() || r.lost_focus();
    if done {
        ui.ctx().data_mut(|d| d.remove::<f64>(rate_id));
    }
    if done && (rate - fps).abs() > 1e-9 {
        let mut v = ide_command::DocumentSettings::of(&s.doc.dom);
        v.frame_rate = rate;
        if let Err(e) = s.modify_document(v) {
            log::warn!("Frame Rate: {e}");
        }
    }
    let mut secs = f64::from(f) / fps;
    if ui
        .add(
            egui::DragValue::new(&mut secs)
                .range(0.0..=f64::from(total - 1) / fps)
                .speed(1.0 / fps)
                .fixed_decimals(1)
                .suffix(" s"),
        )
        .on_hover_text("Elapsed Time")
        .changed()
    {
        s.playing = false;
        s.set_frame(((secs * fps).round() as u32).min(total - 1));
    }
}

/// The Timeline panel's menu, as legacy 5.5's: the frame width (Tiny to Large) or Preview or
/// Preview in Context, Short, Tinted Frames.
fn frame_view_menu(ui: &mut egui::Ui, v: &mut FrameView) {
    ui.menu_button("≡", |ui| {
        for (i, (name, _)) in WIDTHS.iter().enumerate() {
            if ui
                .add(egui::Button::new(*name).selected(v.width == i))
                .clicked()
            {
                v.width = i;
                ui.close();
            }
        }
        ui.separator();
        if ui
            .add(egui::Button::new("Short").selected(v.short))
            .clicked()
        {
            v.short = !v.short;
            ui.close();
        }
        ui.separator();
        if ui
            .add(egui::Button::new("Tinted Frames").selected(v.tinted))
            .clicked()
        {
            v.tinted = !v.tinted;
            ui.close();
        }
        // Legacy 5.5's last item (menu 106).
        ui.separator();
        if ui
            .add(egui::Button::new("Scrub Audio").selected(v.scrub))
            .clicked()
        {
            v.scrub = !v.scrub;
            ui.close();
        }
    })
    .response
    .on_hover_text("Timeline options");
}

/// The onion skin buttons, as legacy 5.5's: Onion Skin and Onion Skin Outlines (one or the other),
/// Edit Multiple Frames, and the Modify Onion Markers menu.
fn onion_controls(ui: &mut egui::Ui, s: &mut Session) {
    use crate::icons::{Icon, small_button};
    let o = &mut s.onion;
    if small_button(ui, Icon::OnionSkin, o.on, true)
        .on_hover_text("Onion Skin")
        .clicked()
    {
        o.on = !o.on;
        o.outlines = false;
    }
    if small_button(ui, Icon::OnionOutlines, o.outlines, true)
        .on_hover_text("Onion Skin Outlines")
        .clicked()
    {
        o.outlines = !o.outlines;
        o.on = false;
    }
    if small_button(ui, Icon::EditMultiple, o.multiple, true)
        .on_hover_text("Edit Multiple Frames")
        .clicked()
    {
        o.multiple = !o.multiple;
    }
    let cur = s.current().frame;
    let count = s.frame_count();
    let button = small_button(ui, Icon::OnionMarkers, false, true).on_hover_text("Modify Markers");
    egui::Popup::menu(&button).show(|ui| {
        let o = &mut s.onion;
        if ui
            .add(egui::Button::new("Always Show Markers").selected(o.always_show_markers))
            .clicked()
        {
            o.always_show_markers = !o.always_show_markers;
            ui.close();
        }
        ui.separator();
        if ui
            .add(egui::Button::new("Anchor Markers").selected(o.anchored.is_some()))
            .clicked()
        {
            o.anchored = match o.anchored {
                Some(_) => None,
                None => Some(o.range(cur, count)),
            };
            ui.close();
        }
        ui.separator();
        for (label, n) in [
            ("Marker Range 2", 2),
            ("Marker Range 5", 5),
            ("Marker Range All", crate::session::ONION_ALL),
        ] {
            if ui.button(label).clicked() {
                o.anchored = None;
                o.before = n;
                o.after = n;
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs one frame of the Timeline with `events`.
    fn frame(ctx: &egui::Context, s: &mut Session, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 300.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| show(ui, s));
        });
        out.textures_delta.clear();
    }

    fn row(ctx: &egui::Context, i: usize) -> Rect {
        ctx.data(|d| d.get_temp(egui::Id::new(("timeline-row", i))))
            .expect("row drawn")
    }

    fn click(p: egui::Pos2) -> Vec<egui::Event> {
        let b = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(p), b(true), b(false)]
    }

    fn key(k: egui::Key) -> egui::Event {
        egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    /// The layer menu's Guide, Add Classic Motion Guide, Mask and Show Masking by layer kind, as
    /// legacy 5.5's.
    #[test]
    fn layer_menu_types_as_legacy() {
        let layer = |t: Option<&str>, parent: Option<u32>| Layer {
            layer_type: t.map(str::to_owned),
            parent_layer_index: parent,
            ..Default::default()
        };
        let layers = [
            layer(Some("guide"), None),
            layer(Some("mask"), None),
            layer(None, Some(1)),
            layer(Some("guide"), None),
            layer(None, Some(3)),
            layer(Some("folder"), None),
            layer(None, Some(5)),
            layer(None, None),
        ];
        let layers: Vec<&Layer> = layers.iter().collect();
        let kinds: Vec<_> = (0..layers.len()).map(|i| layer_kind(&layers, i)).collect();
        assert_eq!(
            kinds,
            [
                "guide", "mask", "masked", "guide", "guided", "folder", "normal", "normal"
            ]
        );
        // (enabled, ticked) of Guide, Add Classic Motion Guide, Mask, Show Masking.
        let row = |k| type_items(k).map(|t| (t.1, t.2));
        let (n, on, tick) = ((false, false), (true, false), (true, true));
        assert_eq!(row("guide"), [tick, n, n, n]);
        assert_eq!(row("mask"), [n, n, tick, on]);
        assert_eq!(row("masked"), [n, n, n, on]);
        assert_eq!(row("guided"), [n, n, n, n]);
        assert_eq!(row("folder"), [n, n, n, n]);
        assert_eq!(row("normal"), [on, on, on, n]);
    }

    /// Layer Properties' Layer height: a 200% layer's row is twice as tall, a 300% layer's three
    /// times; back to 100%, a normal row again.
    #[test]
    fn layer_height_as_legacy() {
        use ide_command::layers::{Kind, Prop};
        let ctx = egui::Context::default();
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        s.layer_action(LayerAction::New(Kind::Normal)).unwrap();
        frame(&ctx, &mut s, vec![]);
        let base = row(&ctx, 0).height();
        s.layer_action(LayerAction::Set(0, Prop::Height(300)))
            .unwrap();
        s.layer_action(LayerAction::Set(1, Prop::Height(200)))
            .unwrap();
        frame(&ctx, &mut s, vec![]);
        assert_eq!(row(&ctx, 0).height(), 3.0 * base);
        assert_eq!(row(&ctx, 1).height(), 2.0 * base);
        s.layer_action(LayerAction::Set(0, Prop::Height(100)))
            .unwrap();
        frame(&ctx, &mut s, vec![]);
        assert_eq!(row(&ctx, 0).height(), base);
    }

    /// The playhead moved out of view is followed: past the right edge its frame comes first, past
    /// the left edge last; scrolling by hand stays (legacy 5.5).
    #[test]
    fn timeline_follows_the_playhead() {
        use crate::session::FrameAction;
        let ctx = egui::Context::default();
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        s.select_frames((0, 0), (0, 299));
        s.frame_action(FrameAction::InsertFrame).unwrap();
        s.frame_sel = None;
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.timeline_scroll, 0.0);
        s.set_frame(149);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.timeline_scroll, 149.0);
        s.set_frame(150);
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.timeline_scroll, 149.0);
        s.set_frame(148);
        frame(&ctx, &mut s, vec![]);
        let shown = s.timeline_scroll;
        assert!(shown < 148.0 && shown > 50.0, "{shown}");
        // Scrolled by hand, the same frame: left where it is.
        s.timeline_scroll = 0.0;
        frame(&ctx, &mut s, vec![]);
        assert_eq!(s.timeline_scroll, 0.0);
    }

    /// The eye and padlock above the layer columns: all hidden / locked, then all back.
    #[test]
    fn header_toggles_all_layers() {
        use ide_command::layers::Kind;
        let ctx = egui::Context::default();
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        s.layer_action(LayerAction::New(Kind::Normal)).unwrap();
        frame(&ctx, &mut s, vec![]);
        let r0 = row(&ctx, 0);
        let names = Rect::from_min_size(
            pos2(r0.left(), r0.top() - HEADER_H),
            vec2(LAYERS_W, HEADER_H),
        );
        let (eye, lock, _) = columns(names);
        let flags = |s: &Session| -> Vec<(bool, bool)> {
            s.timeline()
                .unwrap()
                .layers
                .iter()
                .flat_map(|l| l.iter())
                .map(|l| (l.visible == Some(false), l.locked == Some(true)))
                .collect()
        };
        frame(&ctx, &mut s, click(eye.center()));
        assert_eq!(flags(&s), [(true, false), (true, false)]);
        frame(&ctx, &mut s, click(lock.center()));
        assert_eq!(flags(&s), [(true, true), (true, true)]);
        frame(&ctx, &mut s, click(eye.center()));
        frame(&ctx, &mut s, click(lock.center()));
        assert_eq!(flags(&s), [(false, false), (false, false)]);
        // Each click is one step, named as legacy 5.5 names it, showing too.
        let names: Vec<&str> = s
            .history
            .done()
            .iter()
            .rev()
            .take(4)
            .map(|h| h.label.as_str())
            .collect();
        assert_eq!(
            names,
            ["Lock Layers", "Hide Layers", "Lock Layers", "Hide Layers"]
        );
        s.undo();
        s.undo();
        assert_eq!(flags(&s), [(true, true), (true, true)]);
    }

    /// Dragging a layer onto the middle of a folder puts it in the folder.
    #[test]
    fn drag_into_folder() {
        use ide_command::layers::Kind;
        let ctx = egui::Context::default();
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        s.layer_action(LayerAction::New(Kind::Normal)).unwrap();
        s.layer_action(LayerAction::New(Kind::Folder)).unwrap();
        // [Folder, Layer 2, Layer 1]: drag Layer 1 onto the folder.
        frame(&ctx, &mut s, vec![]);
        let from = row(&ctx, 2).left_center() + vec2(60.0, 0.0);
        let to = row(&ctx, 0).left_center() + vec2(60.0, 0.0);
        let button = |p, pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(
            &ctx,
            &mut s,
            vec![egui::Event::PointerMoved(from), button(from, true)],
        );
        for k in 1..=6 {
            let p = from + (to - from) * (k as f32 / 6.0);
            frame(&ctx, &mut s, vec![egui::Event::PointerMoved(p)]);
        }
        frame(&ctx, &mut s, vec![button(to, false)]);
        frame(&ctx, &mut s, vec![]);
        let layers: Vec<(String, Option<u32>)> = s
            .timeline()
            .unwrap()
            .layers
            .iter()
            .flat_map(|l| l.iter())
            .map(|l| (l.name.clone().unwrap_or_default(), l.parent_layer_index))
            .collect();
        assert_eq!(layers[1], ("Layer 1".to_owned(), Some(0)), "{layers:?}");
    }

    /// Cmd/Ctrl-dragging a span's last frame sets where it ends (legacy 5.5), at Normal and Large
    /// frame widths; without the modifier the drag only selects.
    #[test]
    fn cmd_drag_sets_span_end() {
        use ide_command::frames::Op;
        let spans = |s: &Session| -> Vec<(u32, u32)> {
            s.timeline()
                .unwrap()
                .layers
                .as_ref()
                .unwrap()
                .iter()
                .next()
                .unwrap()
                .frames
                .iter()
                .flat_map(|l| l.iter())
                .map(|f| (f.index.unwrap_or(0), f.duration()))
                .collect()
        };
        for (width, fw) in [(2, 8.0), (4, 24.0)] {
            let ctx = egui::Context::default();
            let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
            s.frame_view.width = width;
            let sel = crate::session::FrameSel {
                layers: (0, 0),
                frames: (0, 1),
            };
            s.frames_op("Insert Frames", sel, &Op::InsertFrames { n: 4, at: 0 })
                .unwrap();
            assert_eq!(spans(&s), [(0, 5)]);
            frame(&ctx, &mut s, vec![]);
            let r = row(&ctx, 0);
            let at = |f: u32| pos2(r.left() + LAYERS_W + (f as f32 + 0.5) * fw, r.center().y);
            let drag = |ctx: &egui::Context, s: &mut Session, from: u32, to: u32, cmd: bool| {
                let mods = if cmd {
                    egui::Modifiers::COMMAND
                } else {
                    egui::Modifiers::NONE
                };
                let run = |ctx: &egui::Context, s: &mut Session, events: Vec<egui::Event>| {
                    let mut all = vec![egui::Event::ModifiersChanged(mods)];
                    all.extend(events);
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 300.0))),
                        events: all,
                        ..Default::default()
                    };
                    let mut out = ctx.run_ui(input, |ui| {
                        egui::CentralPanel::default().show(ui, |ui| show(ui, s));
                    });
                    out.textures_delta.clear();
                };
                let button = |p, pressed| egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: mods,
                };
                let (a, b) = (at(from), at(to));
                run(ctx, s, vec![egui::Event::PointerMoved(a), button(a, true)]);
                for k in 1..=6 {
                    run(
                        ctx,
                        s,
                        vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / 6.0))],
                    );
                }
                run(ctx, s, vec![button(b, false)]);
                run(ctx, s, vec![]);
            };
            drag(&ctx, &mut s, 4, 9, false);
            assert_eq!(
                spans(&s),
                [(0, 5)],
                "a plain drag from the end only selects"
            );
            drag(&ctx, &mut s, 4, 9, true);
            assert_eq!(spans(&s), [(0, 10)], "width {width}");
            drag(&ctx, &mut s, 9, 6, true);
            assert_eq!(spans(&s), [(0, 7)], "width {width}");
            assert!(s.history.can_undo());
        }
    }

    /// Double-clicking a layer's name edits it; typing and Enter rename the layer.
    #[test]
    fn rename_layer() {
        let ctx = egui::Context::default();
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        frame(&ctx, &mut s, vec![]);
        let p = row(&ctx, 0).left_center() + vec2(60.0, 0.0);
        frame(&ctx, &mut s, click(p));
        frame(&ctx, &mut s, click(p));
        for _ in 0..3 {
            frame(&ctx, &mut s, vec![]);
        }
        // Select what's there and type over it.
        let mut ev = vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }];
        ev.push(egui::Event::Text("Sky".into()));
        frame(&ctx, &mut s, ev);
        frame(&ctx, &mut s, vec![key(egui::Key::Enter)]);
        for _ in 0..3 {
            frame(&ctx, &mut s, vec![]);
        }
        let name = s
            .timeline()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .name
            .clone();
        assert_eq!(name.as_deref(), Some("Sky"));
    }
}
