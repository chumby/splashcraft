//! An open document and the viewer's state for it: which timeline is being edited, the
//! current frame, playback, zoom and scroll, selections.

mod armature;
mod arrange;
mod clipboard;
mod components;
mod files;
mod frames;
mod importing;
mod layers;
mod levels;
mod library;
mod motion;
mod onion;
mod parts;
mod playback;
mod scripts;
mod shapes;
mod snapping;
mod text;

pub use clipboard::{ClipDoc, Clips, OutsideClip, PasteWhat};
pub use components::BindSel;
pub use files::{Lossy, document_folder, folder_files, left_out, load, load_binary, load_path};
#[cfg(not(target_arch = "wasm32"))]
pub use files::{disk_stamp, load_folder};
pub use importing::SwfImportError;
pub use layers::{LayerAction, SceneAction};
pub use levels::{DrawingLevel, GroupLevel, Leave};
pub use library::{LibraryAction, SymbolFolder};
pub use motion::{Axes3D, MotionPath};
pub use onion::{ONION_ALL, OnionSkin};
use parts::*;
pub use parts::{ManyBox, PartPrint};
pub use playback::{PlayOptions, SimpleAction, simple_actions};
pub use scripts::JsflInput;
use shapes::*;
pub use shapes::{BRUSH_SIZES, ERASER_SIZES};
use std::sync::Arc;
use text::*;
pub use text::{Composing, TextEditing, TextTool, word_at};

use ide_command::{Command, ElementPath, History};
use ide_model::{Document, PageElement, Timeline};
use ide_render::fonts::FontDb;
use ide_render::{ElementRef, Renderer, TimelineRef};

/// The active tool (the tools column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Selection (V): select and move.
    #[default]
    Selection,
    /// Free Transform (Q): scale and rotate with handles.
    FreeTransform,
    /// Line (N).
    Line,
    /// Rectangle (R).
    Rectangle,
    /// Oval (O).
    Oval,
    /// Paint Bucket (K).
    PaintBucket,
    /// Ink Bottle (S).
    InkBottle,
    /// Pencil (Y).
    Pencil,
    /// Brush (B).
    Brush,
    /// Spray Brush (B, in the Brush's group): sprays dots or a symbol's copies.
    SprayBrush,
    /// Deco (U): Vine Fill, Grid Fill, Symmetry Brush.
    Deco,
    /// Eraser (E).
    Eraser,
    /// Pen (P): click for corner points, drag for smooth ones.
    Pen,
    /// Gradient Transform (F): click a gradient or bitmap fill, drag its handles.
    GradientTransform,
    /// Subselection (A): a shape's anchor points and curve handles, dragged to reshape it.
    Subselection,
    /// Hand (H): drag to scroll the stage.
    Hand,
    /// Zoom (Z): click to zoom in about the point, Alt+click to zoom out.
    Zoom,
    /// Eyedropper (I): pick up a fill (then Paint Bucket) or a stroke (then Ink Bottle).
    Eyedropper,
    /// PolyStar: a regular polygon or star, dragged from its centre.
    PolyStar,
    /// An extensible tool (a JSFL script in the Tools folder), by its index.
    Extensible(u8),
    /// 3D Rotation (W): turn a movie clip in 3D with the gizmo's axis lines, circle and ring.
    Rotation3D,
    /// 3D Translation (G): move a movie clip in 3D with the gizmo's arrows and dot.
    Translation3D,
    /// Bone (M): drag from one symbol instance to another to join them with a bone.
    Bone,
    /// Bind (M, with Bone): which of a shape armature's outline points follow which bones.
    Bind,
    /// Rectangle Primitive: a rectangle whose corner radii stay editable.
    RectanglePrimitive,
    /// Oval Primitive: an oval whose angles and inner radius stay editable.
    OvalPrimitive,
    /// Add Anchor Point (=): click a cubic path (one drawn with the Pen) to split it there.
    AddAnchor,
    /// Delete Anchor Point (-): click an anchor between two cubics to join them.
    DeleteAnchor,
    /// Convert Anchor Point (C): click a smooth anchor to make it a corner, drag from one
    /// to pull out smooth handles.
    ConvertAnchor,
    /// Lasso (L): drag around part of a shape to select it (cut along the outline when
    /// moved or deleted); drag the selection to move it.
    Lasso,
    /// Text (T): click for a field that grows with its text, drag for a fixed-width one;
    /// click a field to edit it.
    Text,
}

impl Tool {
    /// A tool by its JSFL name (`fl.selectTool`: legacy 5.5's names, SplashCraft's for the tools
    /// legacy 5.5's JSFL couldn't select; `ide_jsfl::edit::TOOL_NAMES`).
    pub fn of_jsfl(name: &str) -> Option<Tool> {
        Some(match name {
            "arrow" => Tool::Selection,
            "bezierSelect" => Tool::Subselection,
            "freeXform" => Tool::FreeTransform,
            "fillXform" => Tool::GradientTransform,
            "lasso" => Tool::Lasso,
            "pen" => Tool::Pen,
            "penplus" => Tool::AddAnchor,
            "penminus" => Tool::DeleteAnchor,
            "penmodify" => Tool::ConvertAnchor,
            "text" => Tool::Text,
            "line" => Tool::Line,
            "rect" => Tool::Rectangle,
            "rectPrimitive" => Tool::RectanglePrimitive,
            "oval" => Tool::Oval,
            "ovalPrimitive" => Tool::OvalPrimitive,
            "polystar" => Tool::PolyStar,
            "pencil" => Tool::Pencil,
            "brush" => Tool::Brush,
            "sprayBrush" => Tool::SprayBrush,
            "deco" => Tool::Deco,
            "inkBottle" => Tool::InkBottle,
            "bucket" => Tool::PaintBucket,
            "eyeDropper" => Tool::Eyedropper,
            "eraser" => Tool::Eraser,
            "hand" => Tool::Hand,
            "magnifier" => Tool::Zoom,
            "rotate3D" => Tool::Rotation3D,
            "translate3D" => Tool::Translation3D,
            "bone" => Tool::Bone,
            "bind" => Tool::Bind,
            _ => return None,
        })
    }
}

/// View ▸ Preview Mode: how the authoring stage draws (legacy 5.5's default is Anti-Alias Text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    /// Every edge as an unsmoothed hairline in its layer's outline colour.
    Outlines,
    /// Nothing antialiased.
    Fast,
    /// Shapes and bitmaps antialiased, text not.
    AntiAlias,
    #[default]
    AntiAliasText,
    /// Everything as it publishes (here the same as Anti-Alias Text).
    Full,
}

impl PreviewMode {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Outlines, "Outlines"),
        (Self::Fast, "Fast"),
        (Self::AntiAlias, "Anti-Alias"),
        (Self::AntiAliasText, "Anti-Alias Text"),
        (Self::Full, "Full"),
    ];
}

/// The Pencil's mode (its option in the Tools panel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PencilMode {
    /// Straight lines.
    #[default]
    Straighten,
    /// Smooth curves.
    Smooth,
    /// Close to the drawn path.
    Ink,
}

impl Tool {
    /// The tool this one is while Command (Control) is held, if another: the Selection tool, the
    /// Subselection tool for the Pen (and, taken alike, its anchor tools); none for tools with
    /// their own Command (Free Transform distorts, Bind removes) and the selection tools.
    pub fn command_tool(self) -> Option<Tool> {
        use Tool::*;
        match self {
            Selection | Subselection | FreeTransform | GradientTransform | Bind | Extensible(_) => {
                None
            }
            Pen | AddAnchor | DeleteAnchor | ConvertAnchor => Some(Subselection),
            _ => Some(Selection),
        }
    }

    /// Tools that draw by dragging on the stage.
    pub fn draws(self) -> bool {
        matches!(
            self,
            Tool::Line
                | Tool::Rectangle
                | Tool::Oval
                | Tool::PolyStar
                | Tool::RectanglePrimitive
                | Tool::OvalPrimitive
        )
    }

    /// Tools that follow the pointer's path.
    pub fn freehand(self) -> bool {
        matches!(
            self,
            Tool::Pencil | Tool::Brush | Tool::Eraser | Tool::SprayBrush | Tool::Deco
        )
    }
}

pub use ide_command::deco_tool::{DecoEffect, DecoSettings};

/// Seconds since 1970, for library items' `lastModified`.
pub(crate) fn now() -> u64 {
    now_ms() / 1000
}

/// Milliseconds since 1970. (Times come from `web_time`: the standard library's clocks
/// panic in the browser.)
pub(crate) fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// One selected frame range: layer, first frame, frame after the last.
pub type FrameRange = (usize, u32, u32);

/// The stage selection as the main menus see it (`Session::menu_selection`).
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuSelection {
    /// Anything selected.
    pub any: bool,
    /// A shape (raw, a drawing object, or part of one).
    pub shape: bool,
    /// Anything but a raw shape.
    pub object: bool,
    /// Drawing objects and primitives selected (Combine Objects).
    pub objects: usize,
    pub instance: bool,
    pub group: bool,
    /// The current frame (any layer) holds elements; some are locked.
    pub on_frame: bool,
    pub locked: bool,
    /// Scrollable text selected (Break Apart greyed).
    pub scrollable: bool,
}

/// Selected cells of the Timeline's frame grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSel {
    pub layers: (usize, usize),
    pub frames: (u32, u32),
}

/// Timeline frame commands (Insert ▸ Timeline, Edit ▸ Timeline, Modify ▸ Timeline, Insert
/// ▸ tweens), acting on the selected frames (else the current frame of the current layer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameAction {
    InsertFrame,
    RemoveFrames,
    InsertKeyframe,
    InsertBlankKeyframe,
    ClearKeyframe,
    ClearFrames,
    ConvertToKeyframes,
    ConvertToBlankKeyframes,
    Reverse,
    CutFrames,
    CopyFrames,
    PasteFrames,
    ClassicTween,
    ShapeTween,
    /// Insert ▸ Motion Tween (legacy 4 and later).
    MotionTween,
    RemoveTween,
    /// Edit ▸ Timeline ▸ Copy Motion (a motion tween's whole motion).
    CopyMotion,
    /// Edit ▸ Timeline ▸ Paste Motion (onto the selected keyframes' instances).
    PasteMotion,
    /// Edit ▸ Timeline ▸ Paste Motion Special… (a copied classic tween; the dialog's
    /// choices go to [`Session::paste_classic_motion`]).
    PasteMotionSpecial,
    /// Modify ▸ Timeline ▸ Split Motion (at the selected frame of a motion span).
    SplitMotion,
    /// Modify ▸ Timeline ▸ Join Motions (the selected motion spans, next to each other).
    JoinMotions,
    /// The span menu's Reverse Keyframes.
    ReverseKeyframes,
    /// The span menu's Motion Path ▸ Reverse Path.
    ReversePath,
    /// The span menu's Motion Path ▸ Switch keyframes to roving (`true`) / non-roving.
    Roving(bool),
    /// The span menu's Convert to Frame by Frame Animation.
    FrameByFrame,
    /// The span menu's 3D Tween (ticked on a 3D tween).
    Tween3D,
    /// The span menu's Insert Keyframe ▸ Position, Scale, … (All is `InsertKeyframe`).
    InsertKeyOf(ide_command::motion_span::Kind),
    /// The span menu's Clear Keyframe ▸ Position, Scale, … (All is `ClearKeyframe`).
    ClearKeyOf(ide_command::motion_span::Kind),
    /// The span menu's View Keyframes ▸ a kind (toggled), All or None.
    ViewKeys(ViewKeys),
    /// The span menu's Copy Properties (the values at the selected frame).
    CopyProperties,
    /// The span menu's Paste Properties.
    PasteProperties,
    /// The span menu's Paste Properties Special…: its dialog.
    PastePropertiesSpecial,
    /// Modify ▸ Timeline ▸ Synchronize Symbols.
    SyncSymbols,
    /// An armature span's Insert Pose, Clear Pose and Remove Armature (its Convert to Frame
    /// by Frame Animation is `FrameByFrame`).
    InsertPose,
    ClearPose,
    RemoveArmature,
    /// The armature span menu's pose clipboard.
    CutPose,
    CopyPose,
    PastePose,
}

/// A View Keyframes item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKeys {
    Kind(ide_command::motion_span::Kind),
    All,
    None,
}

impl FrameAction {
    /// The commands legacy 5.5 runs on several frame ranges; it greys the others (Cut, Copy and
    /// Paste Frames, Reverse Frames, the tweens…).
    pub fn multi_ok(self) -> bool {
        matches!(
            self,
            Self::InsertFrame
                | Self::InsertKeyframe
                | Self::InsertBlankKeyframe
                | Self::RemoveFrames
                | Self::ClearFrames
                | Self::ClearKeyframe
                | Self::ConvertToKeyframes
                | Self::ConvertToBlankKeyframes
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::InsertFrame => "Insert Frame",
            Self::RemoveFrames => "Remove Frames",
            Self::InsertKeyframe => "Insert Keyframe",
            Self::InsertBlankKeyframe => "Insert Blank Keyframe",
            Self::ClearKeyframe => "Clear Keyframe",
            Self::ClearFrames => "Clear Frames",
            Self::ConvertToKeyframes => "Convert to Keyframes",
            Self::ConvertToBlankKeyframes => "Convert to Blank Keyframes",
            Self::Reverse => "Reverse Frames",
            Self::CutFrames => "Cut Frames",
            Self::CopyFrames => "Copy Frames",
            Self::PasteFrames => "Paste Frames",
            Self::ClassicTween => "Create Classic Tween",
            Self::ShapeTween => "Create Shape Tween",
            Self::MotionTween => "Create Motion Tween",
            Self::RemoveTween => "Remove Tween",
            Self::CopyMotion => "Copy Motion",
            Self::PasteMotion => "Paste Motion",
            Self::PasteMotionSpecial => "Paste Motion Special",
            Self::SplitMotion => "Split Motion",
            Self::JoinMotions => "Join Motions",
            Self::ReverseKeyframes => "Reverse Keyframes",
            Self::ReversePath => "Reverse Path",
            Self::Roving(true) => "Switch keyframes to roving",
            Self::Roving(false) => "Switch keyframes to non-roving",
            Self::FrameByFrame => "Convert to Frame by Frame Animation",
            Self::Tween3D => "3D Tween",
            Self::InsertKeyOf(_) => "Insert Keyframe",
            Self::ClearKeyOf(_) => "Clear Keyframe",
            Self::ViewKeys(_) => "View Keyframes",
            Self::CopyProperties => "Copy Properties",
            Self::PasteProperties | Self::PastePropertiesSpecial => "Paste Properties",
            Self::SyncSymbols => "Synchronize Symbols",
            Self::InsertPose => "Insert Pose",
            Self::ClearPose => "Clear Pose",
            Self::RemoveArmature => "Remove Armature",
            Self::CutPose => "Cut Pose",
            Self::CopyPose => "Copy Pose",
            Self::PastePose => "Paste Pose",
        }
    }
}

/// One timeline in the editing path, with its own current frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Editing {
    pub timeline: TimelineRef,
    pub frame: u32,
    /// Edit in place: the instance's matrix (this timeline in its parent's coordinates);
    /// `None` when the symbol was entered on its own.
    pub place: Option<[f64; 6]>,
    /// Editing inside a group: this level is its parent's timeline and frame, its elements the
    /// group's members.
    pub group: Option<GroupLevel>,
}

#[derive(Debug)]
pub struct Session {
    /// File name shown in the document tab.
    pub name: String,
    /// Tells open documents apart (a script's result goes back to the one it ran on).
    pub id: u64,
    pub doc: Arc<Document>,
    pub renderer: Renderer,
    /// The number of scenes when last looked (to notice an undo adding or removing one).
    pub scene_count: usize,
    /// The scene, then the symbols entered with Edit Symbol (innermost last). Never empty.
    pub path: Vec<Editing>,
    pub playing: bool,
    /// Time since the last frame advanced, while playing.
    pub play_clock: f64,
    /// The frames playback entered since the app last looked (for the stage's sounds): the
    /// timeline, the frame, and whether it came straight after the one before (not a start,
    /// a loop back or another scene).
    pub entered: Vec<(TimelineRef, u32, bool)>,
    /// FLVPlayback instances' videos on the stage (Preview, Play, …).
    pub flv: crate::flv_stage::FlvStage,
    /// Points per stage pixel.
    pub zoom: f64,
    /// Stage point at the stage view's top-left corner.
    pub scroll: (f64, f64),
    /// Centre the view on the next frame (after opening or entering a symbol).
    pub recentre: bool,
    /// View ▸ Magnification's Show Frame or Show All, done on the next frame (the view's
    /// size is known then): the rectangle (the edited timeline's pixels) to fit and centre.
    pub magnify: Option<(f64, f64, f64, f64)>,
    /// View ▸ Magnification ▸ Fit in Window: the stage kept fitting the view until the user zooms
    /// or scrolls (legacy 5.5 shows it ticked).
    pub fit_window: bool,
    /// View ▸ Preview Mode, for this document's window.
    pub preview_mode: PreviewMode,
    /// View ▸ Show Shape Hints.
    pub show_hints: bool,
    /// View ▸ Pasteboard: off, the stage alone at the view's top left, nothing drawn outside it.
    pub pasteboard: bool,
    /// View ▸ Hide Edges: the selection's outline and transformation point not drawn.
    pub hide_edges: bool,
    /// View ▸ Show Tab Order: each instance's tab index in a badge at its top left.
    pub show_tab_order: bool,
    /// The Accessibility panel's next automatic name number (`Text3`), counted from the document as
    /// first opened here.
    acc_next: Option<u32>,
    pub selected_layer: Option<usize>,
    /// Several selected layers (Shift/Cmd-click on names): all of them, in order, and the
    /// current layer they were chosen with. They count only while that layer stays current
    /// (see `selected_layers`).
    pub layer_set: Option<(Vec<usize>, usize)>,
    /// The frames a Timeline click selected, with the stage selection it made: while both are
    /// unchanged Properties shows the Frame inspector, not the selection's (legacy 5.5).
    pub frame_pick: Option<(FrameSel, Vec<ElementRef>)>,
    /// A motion tween's path selected on its own, by a click on it (legacy 5.5): its span. It holds
    /// while nothing else is selected and the playhead stays in the span (see `selected_path`).
    pub path_pick: Option<ide_command::FramePath>,
    /// A message to show in an alert (with OK), as legacy 5.5 shows some refusals.
    pub notice: Option<String>,
    /// C held on the stage: Snap to Pixels off meanwhile.
    pub pixel_snap_off: bool,
    /// The Strings panel's table (kept in XLIFF files beside the document, not in it).
    pub strings: ide_command::strings::Table,
    /// A selected armature bone: its layer, keyframe and tail node (Selection tool).
    pub selected_bone: Option<(usize, usize, String)>,
    /// The Bind tool's selection: a shape armature's layer and keyframe, and the bone or
    /// outline point picked.
    pub bind_sel: Option<(usize, usize, BindSel)>,
    /// Selected frame cells: layers `layers.0..=layers.1`, frames `frames.0..frames.1` (they may
    /// lie past a layer's end, as in legacy 5.5).
    pub frame_sel: Option<FrameSel>,
    /// Several frame ranges (Cmd-click and Cmd-drag, as legacy 5.5): all
    /// of them, one layer each, sorted by layer and frame; they stand while `frame_sel` is still
    /// the first of them.
    pub frame_more: Option<(FrameSel, Vec<FrameRange>)>,
    /// Edit Envelope asked for, on (layer, keyframe), by the Properties panel.
    pub open_envelope: Option<(usize, u32)>,
    /// The Timeline's layer menu asked for Layer Properties on this layer.
    pub open_layer_props: Option<usize>,
    /// Properties ▸ Ease ▸ Edit easing asked for on (layer, keyframe start).
    pub open_ease: Option<(usize, u32)>,
    /// The Color panel's Import… (or Bitmap fill with no bitmap) asked for, for the stroke
    /// (`true`) or the fill.
    pub color_import: Option<bool>,
    pub text_tool: TextTool,
    /// Onion skinning and Edit Multiple Frames (the Timeline's buttons and markers).
    pub onion: OnionSkin,
    /// The Timeline's frame view (width, Short, Tinted Frames): the application's, carried
    /// from document to document.
    pub frame_view: crate::timeline::FrameView,
    /// The Swatches panel's selected swatch (gradient?, index): the last one clicked, for
    /// Duplicate Swatch and Delete Swatch.
    pub selected_swatch: Option<(bool, usize)>,
    /// Control ▸ Enable Simple Buttons: buttons on the stage show Over and Down under the
    /// pointer, and a click on one presses it instead of selecting it.
    pub simple_buttons: bool,
    /// The button under the pointer and the state it shows (Over or Down).
    pub button_state: Option<(ide_render::ElementRef, u32)>,
    /// The text field being edited, if any.
    pub text_edit: Option<TextEditing>,
    /// Copied frames, one clip per layer (Edit ▸ Timeline ▸ Copy Frames).
    pub frame_clip: Vec<ide_command::frames::LayerClip>,
    /// The documents `frame_clip` and `layer_clip` were copied in.
    /// The next paste's elements were copied from this timeline of this document (a
    /// component's bindings are copied with it there).
    pub paste_home: Option<ide_model::TimelineRef>,
    pub frame_clip_doc: Option<ClipDoc>,
    pub layer_clip_doc: Option<ClipDoc>,
    /// Copy Motion's motion and the JSFL that copied it (layer and frame selected).
    pub motion_clip: Option<(ide_xfl::xml::Element, String)>,
    /// Copy Motion's frames of a classic tween and the JSFL that copied them (only one of
    /// this and `motion_clip` is held).
    pub classic_clip: Option<(ide_command::frames::Clip, String)>,
    /// Import Motion XML's motion, until Paste Motion Special's dialog is answered.
    pub xml_motion: Option<ide_command::motion_xml::Motion>,
    /// Copy Properties' values (a motion span's properties at a frame).
    pub props_clip: Option<ide_command::motion_span::Properties>,
    /// The armature span menu's pose clipboard (Copy Pose, Cut Pose).
    pub pose_clip: Option<ide_command::ik::Pose>,
    /// Paste Properties Special… asked for its dialog.
    pub open_paste_special: bool,
    /// Paste Motion Special… was chosen: the app opens its dialog.
    pub open_paste_motion_special: bool,
    /// Copy Layers' layers and the JSFL that copied them.
    pub layer_clip: Option<(Vec<ide_model::Layer>, String)>,
    pub selected_item: Option<String>,
    /// More library items selected with it (Library ▸ Select Unused Items).
    pub library_marked: Vec<String>,
    /// First visible frame column of the timeline.
    pub timeline_scroll: f32,
    /// The playhead's frame the Timeline last showed: when it changes and is out of view, the
    /// Timeline follows it.
    pub timeline_seen: Option<u32>,
    /// The Timeline's Loop button: playback cycles over `loop_range` (first and last frame,
    /// 0-based), kept with the document while the button is off. Separate from Control ▸ Loop
    /// Playback.
    pub loop_on: bool,
    pub loop_range: Option<(u32, u32)>,
    /// Selected elements of the edited timeline's current frame.
    pub selection: Vec<ElementRef>,
    /// The document's revision and where the user was when the program's last frame ended:
    /// some commands empty the selection before they make their step.
    settled: Option<(u64, Arc<StepPlace>)>,
    pub history: History,
    /// Preferences ▸ Undo: Object-level Undo (set from the preferences when made and when
    /// they change).
    pub object_undo: bool,
    /// The last Properties Fill and Stroke change (its label, the elements, the history
    /// length after it), so a colour or weight dragged in place stays one History step.
    restyled: Option<(String, Vec<ElementRef>, usize)>,
    /// The parts of raw shapes `restyled` was about.
    restyled_parts: Vec<SelectedPart>,
    /// The selected raw shapes as the last move, Align or transform left them.
    floating: Option<Floating>,
    /// The merge shapes the last script moved, merged since: to select them as it left them.
    landed: Vec<ide_command::lifted::Landed>,
    /// The armature keyframe as it was when the pose drag under way began (a shape's
    /// outline is bent from there: `ik::drag_pose_from`).
    ik_drag_start: Option<ide_model::Frame>,
    /// Bumped by every edit, so drawn frames are redrawn.
    pub revision: u64,
    /// The last arrow-key move, while nothing else has been done: the revision it made, its
    /// frame and selection.
    nudged: Option<(u64, u32, Vec<ElementRef>)>,
    /// Edited since the last save.
    pub dirty: bool,
    /// The FLA file this document was opened from or last saved to (desktop).
    pub file: Option<std::path::PathBuf>,
    /// When the document was made or opened, as XMP writes dates (its packet's CreateDate
    /// when it has none yet).
    pub created: Option<String>,
    /// Its XMP packet was written (or kept) by a save in this session: later saves leave it.
    pub xmp_saved: bool,
    /// Its XMP packet was made by File ▸ File Info… before any save: the first save only
    /// dates it.
    pub xmp_new: bool,
    /// Edit in New Window: the windows (tabs) of one document share a group, numbered from
    /// 1 (the tab reads `name:2` from the second on). `None`: the document's only window.
    pub window: Option<(u64, u32)>,
    /// Another window of the document holds its current state (document, History, file,
    /// changed mark); this one's are out of date until handed back ([`Session::take_document`]).
    pub stale: bool,
    /// `revision` when this window last held the document (its selection is good while
    /// nothing changed since).
    held_revision: u64,
    /// When (egui's clock, seconds) it was first changed since last saved: Auto-Save's
    /// interval counts from then.
    pub dirty_since: Option<f64>,
    /// Auto-Recovery has asked about saving it and turning on its Auto-Save (once).
    pub recovery_asked: bool,
    /// Saving to its file would lose something of it: asked first.
    pub lossy: Option<Lossy>,
    /// Its file when it was last read or written ([`disk_stamp`]).
    pub disk: Option<u64>,
    pub tool: Tool,
    /// While Command is held: the chosen tool and the one standing in for it as `tool`
    /// (see `Tool::command_tool`).
    pub held: Option<(Tool, Tool)>,
    /// A warning the panels or the stage want asked (Preferences ▸ Warnings); the app
    /// takes it.
    pub warning: Option<crate::warnings::Pending>,
    /// What waits for the question whether it replaces a motion tween's target.
    pending_paste: Option<PasteWhat>,
    /// The toolbar's stroke and fill (`None`: no stroke, no fill).
    pub stroke: Option<ide_geom::xfl::Pen>,
    /// The stroke last switched off: its weight and style come back with a colour, as legacy 5.5's
    /// do.
    pub stroke_off: Option<ide_geom::xfl::Pen>,
    pub fill: Option<ide_geom::xfl::Paint>,
    /// Object Drawing mode (J): drawing tools make drawing objects instead of merging.
    pub object_drawing: bool,
    /// The 3D tools' Global Transform option (D): turn and move along the stage's axes, or
    /// off, the clip's own.
    pub three_d_global: bool,
    /// The Pencil's and Brush's Smoothing (0–100, legacy 5.5's default 50): how far the Pencil's
    /// Smooth mode and the Brush smooth what is drawn.
    pub smoothing: f64,
    /// The Zoom tool's Reduce option (else Enlarge).
    pub zoom_reduce: bool,
    /// A magnification to go to keeping the view's centre (View ▸ Zoom In / Out, the Zoom
    /// tool's icon double-clicked), applied where the view's size is known.
    pub zoom_to: Option<f64>,
    /// The zoom that is 100% in the document's ruler units (`new_document::unit_zoom`).
    pub zoom_per: f64,
    pub pencil_mode: PencilMode,
    /// The Brush's size (screen pixels: the same on screen at every zoom, as legacy 5.5's; one of
    /// [`BRUSH_SIZES`]) and tip shape.
    pub brush_size: f64,
    pub brush_shape: ide_geom::ops::BrushShape,
    /// The Spray Brush's and the Deco tool's settings.
    pub deco: DecoSettings,
    /// The PolyStar tool's settings: sides (3–32) and, for a star, its point size (0–1).
    pub polystar_sides: u32,
    /// The Rectangle Primitive and Oval Primitive tools' options (Properties panel).
    pub primitive: ide_command::primitive::Options,
    /// The Rectangle and Oval tools' own options (corner radii; angles, inner radius), apart from
    /// the primitive tools'.
    pub shape_options: ide_command::primitive::Options,
    pub polystar_star: Option<f64>,
    /// The Eraser's size (screen pixels, one of [`ERASER_SIZES`]) and shape (round or square).
    pub eraser_size: f64,
    pub eraser_shape: ide_geom::ops::BrushShape,
    /// The Brush's and Eraser's modes, and the Eraser's Faucet (a click deletes a whole fill
    /// or stroke run).
    pub brush_mode: ide_geom::ops::BrushMode,
    pub eraser_mode: ide_geom::ops::EraseMode,
    pub faucet: bool,
    /// The Paint Bucket's and Brush's Lock Fill modifier: a gradient or bitmap keeps the placement
    /// it last had instead of being fitted to each area.
    pub lock_fill: bool,
    /// The Paint Bucket's Gap Size modifier.
    pub gap_size: ide_command::GapSize,
    /// The Lasso's Polygon Mode modifier: straight edges between clicks.
    pub lasso_polygon: bool,
    /// The Lasso's Magic Wand modifier: a click on a broken-apart bitmap selects the area
    /// of similar colour there.
    pub magic_wand: bool,
    /// Magic Wand Settings (Threshold, Smoothing).
    pub wand: ide_geom::wand::Settings,
    /// The Magic Wand Settings dialog while open: the values being edited.
    pub wand_dialog: Option<ide_geom::wand::Settings>,
    /// For the Magic Wand's cursor: the drawing frame's shape map, its faces and bitmap
    /// fills, as of revision and frame.
    wand_hover: Option<WandHover>,
    /// That placement (frame pixels) and the fill it belongs to: the last unlocked fill painted, or
    /// the Eyedropper's pick. Choosing another fill drops it (legacy 5.5 then locks at the
    /// identity).
    fill_lock: Option<(ide_geom::xfl::Paint, [f64; 6])>,
    /// Selected parts (fills, strokes) of frames' merge shapes, one per frame: a marquee takes them
    /// on every layer it crosses.
    pub parts: Vec<(ide_command::FramePath, ide_geom::select::Part)>,
    /// Free Transform's box round several selected things as it was left (turned, its shared
    /// transformation point moved), kept while the selection and the document stay as they were
    /// then: see [`Session::many_box`].
    ft_many: Option<(ManyKey, ManyBox)>,
    /// The fill the Gradient Transform tool is on: its shape and fill style.
    pub gradient_target: Option<(ElementPath, u32)>,
    /// The Align panel's To Stage (Modify ▸ Align ▸ Align to Stage).
    pub align_to_stage: bool,
    /// The toolbar fill's matrix a script set (`fill.matrix`), kept for the next script.
    pub fill_matrix: [f64; 6],
    /// The active extensible tool's Property inspector (`setPI`) and its controls hidden and
    /// greyed (`showPIControl`, `enablePIControl`), for the Properties panel.
    pub tool_pi: Option<ide_jsfl::tool::ToolConfig>,
    /// The Free Transform tool's Distort option.
    pub distort: bool,
    /// Free Transform's Envelope modifier (shapes): their outline's handles bend them.
    pub envelope: bool,
    /// Free Transform's Scale modifier: every handle scales (no rotating or skewing).
    pub ft_scale: bool,
    /// Free Transform's Rotate and Skew modifier: corners rotate, sides skew (no scaling).
    pub ft_rotate: bool,
    /// The Swatches panel sets the stroke colour (else the fill).
    pub swatch_to_stroke: bool,
    /// The Subselection tool's shape and, if one is selected, its anchor point (in the
    /// shape's own coordinates, edge units).
    pub subsel: Option<(ElementPath, Option<ide_geom::Pt>)>,
    /// More anchors selected with the Subselection tool (Shift-click), besides `subsel`'s.
    pub subsel_more: Vec<ide_geom::Pt>,
}

/// [`ide_command::Place`]: the timelines entered (each with its frame), the current layer and
/// the selection.
#[derive(Debug)]
struct StepPlace {
    path: Vec<Editing>,
    layer: Option<usize>,
    selection: Vec<ElementRef>,
    parts: Vec<(ide_command::FramePath, ide_geom::select::Part)>,
}

impl StepPlace {
    /// In the same frame of the same timeline (or group) as `o`.
    fn same_frame(&self, o: &StepPlace) -> bool {
        let at = |p: &StepPlace| {
            p.path.last().map(|e| {
                let group = e.group.as_ref();
                let group = group.map(|g| (g.layer, g.keyframe, g.path.clone()));
                (e.timeline.clone(), e.frame, group)
            })
        };
        at(self) == at(o)
    }
}

impl Session {
    pub fn new(name: String, mut doc: Document, fonts: Option<Arc<FontDb>>) -> Self {
        // Shapes saved while they floated merge as legacy 5.5 merges them once deselected.
        if let Ok(Some(c)) = ide_command::drop_all_floating(&doc) {
            let _ = ide_command::apply(&mut doc, &c);
        }
        // Classic tweens with Snap go on their guides, as legacy 5.5 opens a file.
        ide_command::snap_classic_on_open(&mut doc);
        // No 3D in an ActionScript 2.0 document, as legacy 5.5 opens one.
        ide_command::flatten_3d_on_open(&mut doc);
        let doc = Arc::new(doc);
        let mut renderer = Renderer::new(Arc::clone(&doc));
        if let Some(f) = fonts {
            renderer = renderer.with_fonts(f);
        }
        renderer.authoring = true;
        // Opens on the scene it was saved on, at its saved playhead (legacy 5.5).
        let scene = ide_command::scene::saved_current(&doc);
        let scene_count = doc.scenes().count();
        let frame = doc.scenes().nth(scene).map_or(0, |t| {
            t.current_frame
                .unwrap_or(0)
                .min(t.frame_count().saturating_sub(1))
        });
        Self {
            name,
            doc,
            renderer,
            scene_count,
            path: vec![Editing {
                timeline: TimelineRef::Scene(scene),
                frame,
                place: None,
                group: None,
            }],
            playing: false,
            play_clock: 0.0,
            entered: Vec::new(),
            flv: Default::default(),
            zoom: 1.0,
            scroll: (0.0, 0.0),
            recentre: true,
            magnify: None,
            fit_window: false,
            preview_mode: PreviewMode::default(),
            show_hints: true,
            pasteboard: true,
            hide_edges: false,
            show_tab_order: false,
            acc_next: None,
            selected_layer: None,
            selected_bone: None,
            bind_sel: None,
            notice: None,
            pixel_snap_off: false,
            strings: Default::default(),
            selected_item: None,
            library_marked: Vec::new(),
            timeline_scroll: 0.0,
            timeline_seen: None,
            loop_on: false,
            loop_range: None,
            selection: Vec::new(),
            settled: None,
            history: History::default(),
            object_undo: crate::prefs::behavior().object_undo,
            restyled: None,
            restyled_parts: Vec::new(),
            floating: None,
            landed: Vec::new(),
            ik_drag_start: None,
            revision: 0,
            nudged: None,
            dirty: false,
            file: None,
            id: {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
            created: None,
            xmp_saved: false,
            xmp_new: false,
            window: None,
            stale: false,
            held_revision: 0,
            dirty_since: None,
            recovery_asked: false,
            lossy: None,
            disk: None,
            tool: Tool::Selection,
            held: None,
            warning: None,
            pending_paste: None,
            layer_set: None,
            frame_pick: None,
            path_pick: None,
            // Legacy 5.5's default colours: black stroke, white fill.
            stroke_off: None,
            stroke: Some(ide_geom::xfl::Pen {
                paint: ide_geom::xfl::Paint {
                    color: "#000000".into(),
                    alpha: 1.0,
                    pattern: None,
                },
                weight: 1.0,
                caps: None,
                joints: None,
                style: None,
                more: Default::default(),
            }),
            fill: Some(ide_geom::xfl::Paint {
                color: "#FFFFFF".into(),
                alpha: 1.0,
                pattern: None,
            }),
            object_drawing: false,
            three_d_global: true,
            zoom_reduce: false,
            smoothing: 50.0,
            zoom_to: None,
            zoom_per: 1.0,
            pencil_mode: PencilMode::default(),
            brush_size: 10.0,
            brush_shape: Default::default(),
            deco: DecoSettings::default(),
            polystar_sides: 5,
            primitive: ide_command::primitive::Options::default(),
            shape_options: ide_command::primitive::Options::default(),
            polystar_star: None,
            eraser_size: 12.0,
            eraser_shape: Default::default(),
            brush_mode: Default::default(),
            eraser_mode: Default::default(),
            faucet: false,
            lock_fill: false,
            gap_size: ide_command::GapSize::default(),
            lasso_polygon: false,
            magic_wand: false,
            wand: Default::default(),
            wand_dialog: None,
            wand_hover: None,
            fill_lock: None,
            parts: Vec::new(),
            ft_many: None,
            gradient_target: None,
            swatch_to_stroke: false,
            align_to_stage: false,
            fill_matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            tool_pi: None,
            distort: false,
            envelope: false,
            ft_scale: false,
            ft_rotate: false,
            subsel: None,
            subsel_more: Vec::new(),
            frame_sel: None,
            frame_more: None,
            open_envelope: None,
            open_layer_props: None,
            open_ease: None,
            color_import: None,
            frame_clip: Vec::new(),
            paste_home: None,
            frame_clip_doc: None,
            layer_clip_doc: None,
            motion_clip: None,
            classic_clip: None,
            xml_motion: None,
            props_clip: None,
            pose_clip: None,
            open_paste_special: false,
            open_paste_motion_special: false,
            layer_clip: None,
            text_tool: Default::default(),
            onion: OnionSkin::default(),
            frame_view: Default::default(),
            simple_buttons: false,
            selected_swatch: None,
            button_state: None,
            text_edit: None,
        }
    }

    /// Runs an edit as a History step, then redraws.
    /// File ▸ Publish Settings: the document's settings replaced. Not a History step (as in legacy
    /// 5.5), but the document is changed.
    /// Auto-Save asked for a file for this untitled document (legacy 5.5's `autoSaveHasPrompted`,
    /// so it asks once).
    /// Auto-Recovery's Yes: the document's Auto-Save turned on (not an Undo step).
    pub fn enable_auto_save(&mut self) {
        let _ = self.mutate(|doc, _| {
            doc.dom.auto_save_enabled = Some(true);
            Ok::<(), ()>(())
        });
    }

    pub fn mark_auto_save_prompted(&mut self) {
        let _ = self.mutate(|doc, _| {
            doc.dom.auto_save_has_prompted = Some(true);
            Ok::<(), ()>(())
        });
    }

    /// Properties ▸ Document's FPS, Size and Stage edited in place: one History step named as
    /// legacy 5.5 names it. Nothing on the stage moves.
    pub fn modify_document(&mut self, values: ide_command::DocumentSettings) -> Result<(), String> {
        if values == ide_command::DocumentSettings::of(&self.doc.dom) {
            return Ok(());
        }
        self.edit(
            "Modify FLA Document",
            ide_command::Command::SetDocument(values),
        )
    }

    /// SWF HISTORY: a published SWF of `size` bytes at `time` (Unix seconds). Not a History step
    /// (legacy 5.5), but the document is changed.
    pub fn add_swf_history(&mut self, size: u64, time: i64) {
        let _ = self.mutate(|doc, _| {
            ide_command::swf_history::add(doc, size, time);
            Ok::<(), ()>(())
        });
    }

    /// SWF HISTORY's Clear: not a History step either.
    pub fn clear_swf_history(&mut self) {
        if ide_command::swf_history::entries(&self.doc).is_empty() {
            return;
        }
        let _ = self.mutate(|doc, _| {
            ide_command::swf_history::clear(doc);
            Ok::<(), ()>(())
        });
    }

    pub fn set_publish_settings(&mut self, x: ide_xfl::xml::XmlDoc) {
        if self.doc.publish_settings.as_ref().map(|p| p.to_bytes()) == Some(x.to_bytes()) {
            return;
        }
        let _ = self.mutate(|doc, _| {
            doc.publish_settings = Some(x);
            Ok::<(), ()>(())
        });
    }

    /// Preferences ▸ Undo as set now, and with Object-level Undo, the steps of the timeline being
    /// edited as History's. Switching the preference forgets every step.
    pub fn sync_history(&mut self) {
        self.history.set_object_level(self.object_undo);
        let t = self.current().timeline.clone();
        self.history.focus(&t);
    }

    /// Whether Object-level Undo is on (History following the timeline being edited).
    pub fn object_undo(&mut self) -> bool {
        self.sync_history();
        self.history.object_level()
    }

    /// A library, scene or document change: one History step with Document-level Undo, none with
    /// Object-level Undo (legacy 5.5 can't undo those then).
    pub fn document_edit(&mut self, label: &str, cmd: Command) -> Result<(), String> {
        self.sync_history();
        if !self.history.object_level() {
            return self.edit(label, cmd);
        }
        self.text_checkpoint();
        self.mutate(|doc, h| h.run_document(doc, label, cmd).map_err(|e| e.to_string()))?;
        if let Some(e) = &mut self.text_edit {
            e.base = Arc::clone(&self.doc);
        }
        Ok(())
    }

    pub fn edit(&mut self, label: &str, cmd: Command) -> Result<(), String> {
        // While a field is edited: its typing so far first, and editing goes on from the document
        // as this leaves it (legacy 5.5's shortcuts work while editing).
        self.text_checkpoint();
        let r = self.edit_step(label, cmd);
        // Said in an alert (legacy 5.5).
        if let Err(e) = &r
            && *e == ide_command::Error::Nested.to_string()
        {
            self.notice = Some(e.clone());
        }
        if let Some(e) = &mut self.text_edit {
            e.base = Arc::clone(&self.doc);
        }
        r
    }

    fn edit_step(&mut self, label: &str, cmd: Command) -> Result<(), String> {
        // The document as it was, only when something is to follow: held, it makes the edit
        // copy what it changes (the whole scene list or symbol).
        let watched = ide_command::ik_follow::watched;
        let keep = watched(&self.doc) || self.object_undo();
        let old = keep.then(|| self.doc.clone());
        // With Edit Multiple Frames a change holds for every pose.
        let frame = if self.onion.multiple {
            ide_command::ik_follow::EVERY_POSE
        } else {
            self.current().frame
        };
        let at = (self.current().timeline.clone(), frame);
        // Armatures follow what this does to them, at the frame shown.
        let shown = |t: &TimelineRef| if *t == at.0 { at.1 } else { 0 };
        self.mutate(|doc, history| {
            (history.run_settled(doc, label, cmd, old, &shown)).map_err(|e| e.to_string())
        })
    }

    pub fn undo(&mut self) -> Option<String> {
        self.text_checkpoint();
        let n = self.edited_len();
        let was = self.doc.dom.current_timeline;
        self.sync_history();
        let place = self.history.done().last().and_then(|s| s.before.clone());
        let r = self.mutate(|doc, h| h.undo(doc).ok_or(())).ok();
        self.follow_scenes(was);
        if r.is_some() {
            self.go_to_place(place);
        }
        self.text_rebase(n);
        r
    }

    pub fn redo(&mut self) -> Option<String> {
        self.text_checkpoint();
        let n = self.edited_len();
        let was = self.doc.dom.current_timeline;
        self.sync_history();
        let place = self.history.undone().last().and_then(|s| s.after.clone());
        let r = self.mutate(|doc, h| h.redo(doc).ok_or(())).ok();
        self.follow_scenes(was);
        if r.is_some() {
            self.go_to_place(place);
        }
        self.text_rebase(n);
        r
    }

    /// Where the user is, for a History step.
    fn step_place(&self) -> Arc<StepPlace> {
        Arc::new(StepPlace {
            path: self.path.clone(),
            layer: self.selected_layer,
            selection: self.selection.clone(),
            parts: self.parts.clone(),
        })
    }

    /// After Undo or Redo: back to the timeline and frame of the step, with what was selected there
    /// (legacy 5.5). Nothing is selected when that isn't known: the selection is by number, and
    /// those may be other objects now.
    fn go_to_place(&mut self, place: Option<ide_command::Place>) {
        if self.text_edit.is_some() {
            return;
        }
        (self.selection, self.parts) = (Vec::new(), Vec::new());
        self.subsel = None;
        let Some(p) = place.as_ref().and_then(|p| p.downcast_ref::<StepPlace>()) else {
            return;
        };
        if !(p.path.iter()).all(|e| self.renderer.timeline(&e.timeline).is_some()) {
            return;
        }
        if self.current().timeline
            != p.path
                .last()
                .map_or(TimelineRef::Scene(0), |e| e.timeline.clone())
        {
            self.recentre = true;
            self.frame_sel = None;
        }
        let depth = p.path.len();
        self.path = p.path.clone();
        self.sync_group_edit();
        if self.path.len() != depth {
            return;
        }
        let last = self.frame_count().saturating_sub(1);
        self.current_mut().frame = self.current().frame.min(last);
        let layers =
            (self.timeline()).map_or(0, |t| t.layers.iter().flat_map(|l| l.iter()).count());
        self.selected_layer = p.layer.filter(|l| *l < layers);
        let can = (self.renderer).selectable(&self.current().timeline, self.current().frame);
        self.selection = (p.selection.iter().copied())
            .filter(|er| can.contains(er))
            .collect();
        self.parts = p.parts.clone();
    }

    /// After each frame of the program: what the newest step left selected, steps of one
    /// gesture joined, and no more of them than Preferences ▸ Undo levels. Only here, so that
    /// an action of many steps finds them all when it makes them one.
    pub fn end_frame(&mut self, gesture: Option<u64>) {
        let place = self.step_place();
        self.settled = Some((self.revision, Arc::clone(&place)));
        if !self.history.fresh() {
            return;
        }
        self.history.set_last_after(place);
        self.history.end_frame(gesture);
        self.history
            .keep_last(crate::prefs::behavior().undo_levels as usize);
    }

    /// How many characters the field being edited has.
    fn edited_len(&self) -> usize {
        self.edited_text()
            .map_or(0, |t| ide_command::text::chars(t).len())
    }

    /// After an undo or redo while a field is edited (`was`: its length before): editing goes on
    /// from the document as it now is, the caret moved by what the step took away or put back
    /// (where the typing undone began, as legacy 5.5 leaves it), or stops when the field is gone.
    fn text_rebase(&mut self, was: usize) {
        let Some(path) = self.text_edit.as_ref().map(|e| e.path.clone()) else {
            return;
        };
        let n = match ide_command::element(&self.doc, &path) {
            Some(PageElement::Text(t)) => ide_command::text::chars(t).len(),
            _ => {
                self.text_edit = None;
                return;
            }
        };
        let doc = Arc::clone(&self.doc);
        if let Some(e) = &mut self.text_edit {
            e.base = doc;
            e.new = false;
            let at = (e.caret + n).saturating_sub(was).min(n);
            (e.caret, e.anchor) = (at, at);
        }
    }

    /// The scene being edited (the one under any symbols entered).
    pub fn current_scene(&self) -> usize {
        match self.path.first().map(|e| &e.timeline) {
            Some(TimelineRef::Scene(i)) => *i,
            _ => 0,
        }
    }

    /// After an undo or redo: when it was a scene step (the document's current scene
    /// changed, `was` before), or the scene shown is gone, to the scene the document marks
    /// current.
    fn follow_scenes(&mut self, was: Option<u32>) {
        let n = self.doc.scenes().count();
        if self.current_scene() >= n
            || n != self.scene_count
            || self.doc.dom.current_timeline != was
        {
            let saved = ide_command::scene::saved_current(&self.doc);
            if saved != self.current_scene() || self.current_scene() >= n {
                self.go_to_scene(saved);
            }
        }
        self.scene_count = n;
    }

    /// Changes the document in place: the renderer lets go of it first (so it isn't copied)
    /// and is rebuilt afterwards, as its caches are keyed by element address.
    fn mutate<T, E>(
        &mut self,
        f: impl FnOnce(&mut Document, &mut History) -> Result<T, E>,
    ) -> Result<T, E> {
        let fonts = self.renderer.fonts().cloned();
        let dynamic = self.renderer.dynamic_text;
        let previews = Arc::clone(&self.renderer.previews);
        self.sync_history();
        let mut place = self.step_place();
        if place.selection.is_empty()
            && place.parts.is_empty()
            && let Some((revision, p)) = &self.settled
            && *revision == self.revision
            && p.same_frame(&place)
        {
            place = Arc::clone(p);
        }
        let steps = self.history.position();
        self.renderer.let_go();
        let r = f(Arc::make_mut(&mut self.doc), &mut self.history);
        if self.history.position() == steps + 1 && self.history.fresh() {
            self.history.set_last_before(place);
        }
        let blank = Renderer::new(Arc::default());
        let mut renderer =
            std::mem::replace(&mut self.renderer, blank).after_edit(Arc::clone(&self.doc));
        renderer.previews = previews;
        if let Some(f) = fonts {
            renderer = renderer.with_fonts(f);
        }
        renderer.dynamic_text = dynamic;
        renderer.authoring = true;
        self.renderer = renderer;
        self.sync_group_edit();
        if r.is_ok() {
            self.revision += 1;
            self.dirty = true;
            // Part selections index the old map.
            self.parts.clear();
        }
        r
    }

    /// The path of a selected element in the edited timeline.
    pub fn path(&self, er: ElementRef) -> ElementPath {
        // Inside a group: its members.
        if let Some(g) = &self.current().group {
            let mut element = g.path.clone();
            element.push(er.element);
            return ElementPath {
                timeline: self.current().timeline.clone(),
                layer: g.layer,
                keyframe: g.keyframe,
                element,
            };
        }
        ElementPath {
            timeline: self.current().timeline.clone(),
            layer: er.layer,
            keyframe: er.keyframe,
            element: vec![er.element],
        }
    }

    /// The keyframe drawing goes into: the selected layer's (else the top layer's) keyframe
    /// at the current frame. `None` on a locked, folder or guide layer or past its frames.
    /// The keyframe starting at `start` on layer `layer` of the timeline shown.
    pub fn timeline_ref_keyframe(
        &self,
        layer: usize,
        start: u32,
    ) -> Option<ide_command::FramePath> {
        let tl = self.timeline()?;
        let l = tl.layers.as_ref()?.iter().nth(layer)?;
        let k = l
            .frames
            .as_ref()?
            .iter()
            .position(|f| f.index.unwrap_or(0) == start)?;
        Some(ide_command::FramePath {
            timeline: self.current().timeline.clone(),
            layer,
            keyframe: k,
            group: Vec::new(),
        })
    }

    /// Properties ▸ Filters: a filter operation on the selected movie clips, buttons and
    /// text (one History step, recorded as the JSFL filter method).
    pub fn filters_op(&mut self, op: ide_command::filters::Op) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let f = self.edit_at();
        let cmd = ide_command::tween_filters::apply(&self.doc, &paths, f, &op)
            .map_err(|e| e.to_string())?;
        if matches!(&cmd, Command::Batch(c) if c.iter().all(|c| matches!(c, Command::Batch(x) if x.is_empty())))
        {
            return Ok(());
        }
        self.edit("Filters", cmd)?;
        self.record(Some(crate::jsfl::filters(&op, paths.len())));
        Ok(())
    }

    /// Properties ▸ Color Effect on the selected instances (keyed in a motion tween), one
    /// History step.
    pub fn set_color_effect(&mut self, e: ide_command::color_effect::Effect) -> Result<(), String> {
        use ide_command::color_effect::Effect;
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let f = self.edit_at();
        let mut cmds = Vec::new();
        let mut d = (*self.doc).clone();
        for p in &paths {
            let c = match ide_command::motion::span_of(&d, p, f) {
                Some((fp, off)) => ide_command::motion::key_color(&d, &fp, off, &e),
                None => ide_command::color_effect::set(&d, std::slice::from_ref(p), &e),
            }
            .map_err(|e| e.to_string())?;
            ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
            cmds.push(c);
        }
        if cmds.is_empty() {
            return Ok(());
        }
        // Legacy 5.5 names a tint's step "Instance Tint".
        let label = if matches!(e, Effect::Tint(..)) {
            "Instance Tint"
        } else {
            "Color Effect"
        };
        self.edit(label, Command::Batch(cmds))?;
        let n = crate::jsfl::n;
        self.record(Some(match &e {
            Effect::Alpha(a) => format!("fl.getDocumentDOM().setInstanceAlpha({});", n(*a)),
            Effect::Brightness(b) => {
                format!("fl.getDocumentDOM().setInstanceBrightness({});", n(*b))
            }
            Effect::Tint(c, a) => format!(
                "fl.getDocumentDOM().setInstanceTint({}, {});",
                crate::jsfl::q(c),
                n(*a)
            ),
            Effect::None => crate::jsfl::each_element("el.colorMode = \"none\";"),
            Effect::Advanced { percent, offset } => {
                let mut s = "el.colorMode = \"advanced\";".to_owned();
                for (k, c) in ["Red", "Green", "Blue", "Alpha"].into_iter().enumerate() {
                    s += &format!(
                        "\nel.color{c}Percent = {};\nel.color{c}Amount = {};",
                        n(percent[k]),
                        n(offset[k])
                    );
                }
                crate::jsfl::each_element(&s)
            }
        }));
        Ok(())
    }

    /// Properties ▸ Display ▸ Blending on the selected movie clips and buttons.
    pub fn set_blend_mode(&mut self, mode: &str) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let cmd = ide_command::filters::set_blend_mode(&self.doc, &paths, mode)
            .map_err(|e| e.to_string())?;
        if matches!(&cmd, Command::Batch(c) if c.is_empty()) {
            return Ok(());
        }
        self.edit("Blend Mode", cmd)?;
        self.record(Some(crate::jsfl::doc_call(
            "setBlendMode",
            &[crate::jsfl::q(mode)],
        )));
        Ok(())
    }

    /// The Movie Explorer's Go to Location, Go to Symbol Definition and Select Symbol
    /// Instances.
    /// Shows `source`'s timeline and frame with its layer, or its button or clip, selected (in
    /// the groups it is in): the script the Actions panel shows. Whether it is there.
    pub fn show_script(&mut self, source: &ide_publish::Source) -> bool {
        use crate::movie_explorer::{ExplorerAct, Target};
        match source {
            ide_publish::Source::File(_) => false,
            ide_publish::Source::Frame {
                timeline,
                layer,
                frame,
            } => {
                let there = (self.doc.timeline(timeline))
                    .and_then(|t| t.layers.as_ref()?.iter().nth(*layer))
                    .is_some();
                if !there {
                    return false;
                }
                self.explore(ExplorerAct::Go(Target::Frame {
                    timeline: timeline.clone(),
                    layer: None,
                    frame: *frame,
                }));
                self.selected_layer = Some(*layer);
                true
            }
            ide_publish::Source::Instance(p) => {
                let (Some(ide_model::PageElement::SymbolInstance(_)), Some(frame)) =
                    (ide_command::element(&self.doc, p), p.first_frame(&self.doc))
                else {
                    return false;
                };
                for (depth, &element) in p.element.iter().enumerate() {
                    let er = ElementRef {
                        layer: p.layer,
                        keyframe: p.keyframe,
                        element,
                    };
                    if depth == 0 {
                        self.explore(ExplorerAct::Go(Target::Element {
                            timeline: p.timeline.clone(),
                            layer: p.layer,
                            keyframe: p.keyframe,
                            element,
                            frame,
                        }));
                    }
                    if depth + 1 < p.element.len() {
                        if !self.enter_group(er) {
                            return false;
                        }
                    } else {
                        self.selection = vec![er];
                    }
                }
                true
            }
        }
    }

    pub fn explore(&mut self, a: crate::movie_explorer::ExplorerAct) {
        use crate::movie_explorer::{ExplorerAct as E, Target};
        let go = |s: &mut Self, tl: &TimelineRef| {
            if s.current().timeline == *tl {
                // Element numbers are the frame's, not those in a group being edited.
                s.exit_group();
                return;
            }
            match tl {
                TimelineRef::Scene(i) => s.go_to_scene(*i),
                TimelineRef::Symbol(n) => {
                    let scene = s.current_scene();
                    s.go_to_scene(scene);
                    s.edit_symbol(n);
                }
            }
        };
        match a {
            E::Go(Target::Element {
                timeline,
                layer,
                keyframe,
                element,
                frame,
            }) => {
                go(self, &timeline);
                self.set_frame(frame);
                self.drop_parts();
                self.selection = vec![ElementRef {
                    layer,
                    keyframe,
                    element,
                }];
            }
            E::Go(Target::Frame {
                timeline,
                layer,
                frame,
            }) => {
                go(self, &timeline);
                self.set_frame(frame);
                self.selection.clear();
                if let Some(l) = layer {
                    self.click_frame(l, frame, false);
                }
            }
            E::Pick(targets) => {
                let Some(last) = targets.last() else { return };
                let tl = match last {
                    Target::Scene(i) => TimelineRef::Scene(*i),
                    Target::Symbol(n) => TimelineRef::Symbol(n.clone()),
                    Target::Element { timeline, .. } | Target::Frame { timeline, .. } => {
                        timeline.clone()
                    }
                };
                go(self, &tl);
                // The playhead stays; only what is in its frame is selected.
                let now = self.current().frame;
                let mut sel = Vec::new();
                let mut frames = Vec::new();
                for t in &targets {
                    match t {
                        Target::Element {
                            timeline,
                            layer,
                            keyframe,
                            element,
                            frame,
                        } if *timeline == tl
                            && self.span_of(*layer, now).is_some_and(|s| s.0 == *frame) =>
                        {
                            sel.push(ElementRef {
                                layer: *layer,
                                keyframe: *keyframe,
                                element: *element,
                            });
                        }
                        Target::Frame {
                            timeline,
                            layer: Some(l),
                            frame,
                        } if *timeline == tl
                            && self.span_of(*l, now).is_some_and(|s| s.0 == *frame) =>
                        {
                            frames.push(*l);
                        }
                        _ => {}
                    }
                }
                if let ([l], true) = (&frames[..], sel.is_empty()) {
                    self.click_frame(*l, now, false);
                } else {
                    self.parts.clear();
                    self.subsel = None;
                    self.selection = sel;
                }
            }
            E::Go(Target::Scene(i)) => self.go_to_scene(i),
            // The app carries these out.
            E::EditInPlace(_)
            | E::Script(_)
            | E::SetText(..)
            | E::Edit(..)
            | E::Rename(..)
            | E::RenameScene(..)
            | E::EditInNewWindow(_) => {}
            E::Go(Target::Symbol(n)) | E::EditSymbol(n) => go(self, &TimelineRef::Symbol(n)),
            E::SelectInstances(name) => {
                let tl = self.current().timeline.clone();
                let frame = self.current().frame;
                let mut sel = Vec::new();
                if let Some(t) = self.doc.timeline(&tl) {
                    for (li, l) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
                        for (ki, f) in l.frames.iter().flat_map(|f| f.iter()).enumerate() {
                            let start = f.index.unwrap_or(0);
                            let end = start + f.duration.unwrap_or(1).max(1);
                            if !(start..end).contains(&frame) {
                                continue;
                            }
                            for (ei, e) in f.elements.iter().flat_map(|e| e.iter()).enumerate() {
                                if matches!(e, ide_model::PageElement::SymbolInstance(i)
                                    if i.library_item_name.as_deref() == Some(name.as_str()))
                                {
                                    sel.push(ElementRef {
                                        layer: li,
                                        keyframe: ki,
                                        element: ei,
                                    });
                                }
                            }
                        }
                    }
                }
                self.selection = sel;
            }
            E::FindInLibrary(_) => {}
        }
    }

    /// The Accessibility panel: a field on the selected movie clips, buttons and input or
    /// dynamic text fields, or on the document when nothing is selected (one History step).
    /// An unnamed object changed is named `Text3`, `MovieClip4`, … as legacy 5.5 names them.
    pub fn set_accessibility(
        &mut self,
        f: ide_command::accessibility::Field,
    ) -> Result<(), String> {
        use ide_command::accessibility as acc;
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let mut next = match self.acc_next {
            Some(n) => n,
            None => acc::first_name(&self.doc),
        };
        let name_of =
            |doc: &ide_model::Document, p: &ElementPath| match ide_command::element(doc, p) {
                Some(ide_model::PageElement::SymbolInstance(i)) => {
                    i.name.clone().unwrap_or_default()
                }
                Some(ide_model::PageElement::Text(t)) => t.name.clone().unwrap_or_default(),
                _ => String::new(),
            };
        let before: Vec<String> = paths.iter().map(|p| name_of(&self.doc, p)).collect();
        let cmd = if paths.is_empty() {
            acc::set_document(&self.doc, &f)
        } else {
            match acc::set_from_panel(&self.doc, &paths, &f, &mut next)
                .map_err(|e| e.to_string())?
            {
                Command::Batch(c) if c.is_empty() => None,
                c => Some(c),
            }
        };
        if let Some(c) = cmd {
            self.edit("Accessibility", c)?;
            self.acc_next = Some(next);
            let mut js = vec![crate::jsfl::accessibility(&f, paths.len())];
            for (k, (p, old)) in paths.iter().zip(&before).enumerate() {
                let now = name_of(&self.doc, p);
                if old.is_empty() && !now.is_empty() {
                    js.push(crate::jsfl::selection_name(k, &now));
                }
            }
            self.record(Some(js.join("\n")));
        }
        Ok(())
    }

    /// Modify ▸ Convert to Bitmap: the selection on one keyframe (elements and a selected
    /// part of its shape) drawn into a new library bitmap, replaced by an instance of it,
    /// which is selected (`ide_command::to_bitmap`). One History step.
    pub fn convert_to_bitmap(&mut self, now: u64) -> Result<(), String> {
        let part = self.part().cloned();
        let mut frame = part.as_ref().map(|(f, _)| f.clone());
        let mut elements = Vec::new();
        for er in &self.selection {
            let f = self.frame_of(*er);
            match &frame {
                Some(g) if *g != f => {
                    return Err("Convert to Bitmap works on one layer's selection.".into());
                }
                _ => frame = Some(f),
            }
            elements.push(er.element);
        }
        let Some(frame) = frame else {
            return Err("Select something to convert to a bitmap.".into());
        };
        let at = self.current().frame;
        let (cmd, path) = ide_command::to_bitmap::convert_selection(
            &self.doc,
            self.renderer.fonts().cloned(),
            &frame,
            &elements,
            part.as_ref().map(|(_, p)| p),
            at,
            now,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Convert to Bitmap", cmd)?;
        self.record(Some(crate::jsfl::doc_call("convertSelectionToBitmap", &[])));
        self.parts.clear();
        self.selection = vec![ElementRef {
            layer: path.layer,
            keyframe: path.keyframe,
            element: path.element[0],
        }];
        Ok(())
    }

    /// What the stage selection holds, for the main menus' greying.
    pub fn menu_selection(&self) -> MenuSelection {
        use ide_model::PageElement as P;
        let mut m = MenuSelection {
            shape: self.part().is_some(),
            ..Default::default()
        };
        for er in &self.selection {
            let Some(e) = ide_command::element(&self.doc, &self.path(*er)) else {
                continue;
            };
            m.any = true;
            match e {
                P::Shape(sh) if sh.is_drawing_object == Some(true) => {
                    m.shape = true;
                    m.object = true;
                    m.objects += 1;
                }
                P::Shape(_) => m.shape = true,
                P::Primitive(_) => {
                    m.object = true;
                    m.objects += 1;
                }
                P::SymbolInstance(_) => {
                    m.object = true;
                    m.instance = true;
                }
                P::Group(_) => {
                    m.object = true;
                    m.group = true;
                }
                P::Text(t) => {
                    m.object = true;
                    m.scrollable |= t.scrollable == Some(true);
                }
                _ => m.object = true,
            }
        }
        m.any |= m.shape;
        // The current frame of every layer: anything there (Select All), anything locked
        // (Unlock All).
        let f = self.current().frame;
        let layers = self.timeline().and_then(|t| t.layers.as_ref());
        for l in layers.iter().flat_map(|ls| ls.iter()) {
            for fr in l.frames.iter().flat_map(|fs| fs.iter()) {
                let i = fr.index.unwrap_or(0);
                if i <= f && f < i + fr.duration() {
                    for e in fr.elements.iter().flat_map(|es| es.iter()) {
                        m.on_frame = true;
                        m.locked |= e.is_locked();
                    }
                }
            }
        }
        m
    }

    /// Modify ▸ Arrange ▸ Lock: the selection is locked (raw shapes aside) and so no longer
    /// selected.
    pub fn lock_selection(&mut self) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let cmd = ide_command::lock(&self.doc, &paths).map_err(|e| e.to_string())?;
        self.edit("Lock", cmd)?;
        // A script can't lock a shape or a text (`element.locked` of one isn't kept).
        let instances = paths.iter().all(|p| {
            matches!(
                ide_command::element(&self.doc, p),
                Some(
                    ide_model::PageElement::SymbolInstance(_)
                        | ide_model::PageElement::BitmapInstance(_)
                )
            )
        });
        self.record(instances.then(|| crate::jsfl::each_element("el.locked = true;")));
        self.selection.clear();
        self.parts.clear();
        Ok(())
    }

    /// Modify ▸ Arrange ▸ Unlock All: every locked element of the current frame (of the group
    /// being edited, inside one) unlocked and selected.
    pub fn unlock_all(&mut self) -> Result<(), String> {
        let tl = self.current().timeline.clone();
        let frame = self.current().frame;
        let (cmd, paths) = match &self.current().group {
            Some(g) => ide_command::unlock_members(
                &self.doc,
                &ide_command::FramePath {
                    timeline: tl,
                    layer: g.layer,
                    keyframe: g.keyframe,
                    group: g.path.clone(),
                },
            ),
            None => ide_command::unlock_all(&self.doc, &tl, frame),
        }
        .map_err(|e| e.to_string())?;
        self.edit("Unlock All", cmd)?;
        self.selection = paths
            .iter()
            .map(|p| ElementRef {
                layer: p.layer,
                keyframe: p.keyframe,
                element: p.element.last().copied().unwrap_or(0),
            })
            .collect();
        self.parts.clear();
        Ok(())
    }

    /// Whether `layer` of the current timeline is tweened at `frame` (a motion span, or a classic
    /// motion tween): the stage menu's motion entries are greyed otherwise, as in legacy 5.5.
    pub fn tweened_at(&self, layer: usize, frame: u32) -> bool {
        let tl = &self.current().timeline;
        if ide_command::motion::span_at(&self.doc, tl, layer, frame).is_some() {
            return true;
        }
        self.timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
            .and_then(|l| l.frames.as_ref())
            .is_some_and(|fs| {
                fs.iter().any(|f| {
                    let i = f.index.unwrap_or(0);
                    i <= frame
                        && frame < i + f.duration()
                        && f.tween_type.as_deref() == Some("motion")
                })
            })
    }

    /// The text fields of the current frame with a link (a run's URL), in stage order.
    pub fn linked_texts(&self) -> Vec<ElementRef> {
        let tl = self.current().timeline.clone();
        self.renderer
            .selectable(&tl, self.current().frame)
            .into_iter()
            .filter(
                |er| match ide_command::element(&self.doc, &self.path(*er)) {
                    Some(ide_model::PageElement::Text(t)) => t
                        .text_runs
                        .iter()
                        .flat_map(|l| l.iter())
                        .filter_map(|r| r.text_attrs.as_ref().and_then(|a| a.get()))
                        .any(|a| a.url.as_deref().is_some_and(|u| !u.is_empty())),
                    _ => false,
                },
            )
            .collect()
    }

    /// Find Next Link / Find Previous Link: the next (or previous) text field with a link after
    /// the selected one, round, is selected. Returns whether there was one.
    pub fn find_link(&mut self, forward: bool) -> bool {
        let links = self.linked_texts();
        if links.is_empty() {
            return false;
        }
        let at = self
            .selection
            .first()
            .and_then(|er| links.iter().position(|l| l == er));
        let n = links.len();
        let next = match (at, forward) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        self.selection = vec![links[next]];
        self.parts.clear();
        true
    }

    /// Whether the edited (or selected) text field scrolls (Text ▸ Scrollable's tick).
    pub fn text_is_scrollable(&self) -> bool {
        self.edited_text()
            .is_some_and(|t| ide_command::text::Field::of(t).scrollable)
    }

    pub fn selected_bitmap(&self) -> Option<String> {
        self.selection.iter().find_map(|er| {
            match ide_command::element(&self.doc, &self.path(*er)) {
                Some(ide_model::PageElement::BitmapInstance(b)) => b.library_item_name.clone(),
                _ => None,
            }
        })
    }

    pub fn selected_one(&self) -> Option<ElementRef> {
        match self.selection[..] {
            [er] => Some(er),
            _ => None,
        }
    }

    /// The selected element's matrix, if exactly one element with a matrix is selected.
    pub fn selected_matrix(&self) -> Option<(ElementRef, [f64; 6])> {
        let [er] = self.selection[..] else {
            return None;
        };
        let e = ide_command::element(&self.doc, &self.path(er))?;
        Some((er, ide_command::element_matrix(e)?))
    }

    /// Show All's rectangle: the bounds of everything at the current frame (the edited
    /// timeline's pixels); `None` when the frame is empty.
    pub fn content_bounds(&mut self) -> Option<(f64, f64, f64, f64)> {
        let view = ide_render::View {
            width: 1,
            height: 1,
            zoom: 1.0,
            origin: (0.0, 0.0),
            aa_n: 4,
            background: ide_render::Rgba::new(0, 0, 0, 255),
            stage: None,
            matrix: ide_render::IDENTITY,
            grid: None,
            pixel_grid: None,
        };
        let tl = self.current().timeline.clone();
        let f = self.current().frame;
        self.renderer
            .selectable(&tl, f)
            .into_iter()
            .filter_map(|er| self.renderer.element_rect(&tl, f, er, &view))
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    /// Show Frame's rectangle: the stage (in a symbol, the stage's size about the
    /// registration point, where the view centres).
    pub fn frame_rect(&self) -> (f64, f64, f64, f64) {
        let (w, h) = (self.doc.dom.width(), self.doc.dom.height());
        if matches!(self.current().timeline, TimelineRef::Scene(_)) {
            (0.0, 0.0, w, h)
        } else {
            (-w / 2.0, -h / 2.0, w / 2.0, h / 2.0)
        }
    }

    /// Starts drawing text, once the fonts have been indexed.
    pub fn set_fonts(&mut self, fonts: Arc<FontDb>) {
        let dynamic = self.renderer.dynamic_text;
        let previews = Arc::clone(&self.renderer.previews);
        self.renderer = Renderer::new(Arc::clone(&self.doc)).with_fonts(fonts);
        self.renderer.previews = previews;
        self.renderer.dynamic_text = dynamic;
        self.renderer.authoring = true;
        self.sync_group_edit();
    }

    pub fn current(&self) -> &Editing {
        self.path.last().expect("editing path is never empty")
    }

    pub fn current_mut(&mut self) -> &mut Editing {
        self.path.last_mut().expect("editing path is never empty")
    }

    /// The timeline being edited.
    pub fn timeline(&self) -> Option<&Timeline> {
        self.renderer.timeline(&self.current().timeline)
    }

    /// Edit ▸ Select All: every element that can be selected on the current frame (with
    /// Edit Multiple Frames, on every frame between the onion markers).
    /// Every element of every scene's keyframes (layer, keyframe, start frame, element), for
    /// Modify ▸ Document's Match Contents and Scale content with stage.
    fn scene_elements(&self) -> Vec<(TimelineRef, ElementRef, u32)> {
        let mut out = Vec::new();
        for (i, tl) in self.doc.scenes().enumerate() {
            for (l, layer) in tl.layers.iter().flat_map(|v| v.iter()).enumerate() {
                for (k, f) in layer.frames.iter().flat_map(|v| v.iter()).enumerate() {
                    for e in 0..f.elements.as_ref().map_or(0, |v| v.len()) {
                        let er = ElementRef {
                            layer: l,
                            keyframe: k,
                            element: e,
                        };
                        out.push((TimelineRef::Scene(i), er, f.index.unwrap_or(0)));
                    }
                }
            }
        }
        out
    }

    /// Match ▸ Contents: the bounds of everything on every scene's keyframes, strokes included (351
    /// × 291 for content over x 99.5–450.5).
    pub fn contents_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        self.scene_elements()
            .into_iter()
            .filter_map(|(tl, er, _)| {
                let path = ElementPath {
                    timeline: tl,
                    layer: er.layer,
                    keyframe: er.keyframe,
                    element: vec![er.element],
                };
                ide_command::stroked_bounds(&self.doc, &path)
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    /// Modify ▸ Document's OK, one History step: the settings; with `match_contents` the content
    /// moved to start at (0, 0) (the size is already the bounds' then); with `scale_content`
    /// everything scaled about (0, 0) by the smaller of the width's and the height's change.
    /// Preferences ▸ General ▸ Scale Content: Align top left off scales about the centre of the
    /// content's bounds (every layer's) and centres it on the new stage; Include locked and hidden
    /// layers off leaves those layers' content where it is. `scale_content` is those two settings
    /// (align top left, include locked and hidden layers) when scaling.
    pub fn document_settings(
        &mut self,
        values: ide_command::DocumentSettings,
        match_contents: bool,
        scale_content: Option<(bool, bool)>,
        adjust_3d: bool,
    ) -> Result<(), String> {
        let (top_left, all_layers) = scale_content.unwrap_or((true, true));
        let (w0, h0) = (self.doc.dom.width(), self.doc.dom.height());
        let mut by: Option<[f64; 6]> = None;
        if match_contents && let Some((x0, y0, _, _)) = self.contents_bounds() {
            by = Some([1.0, 0.0, 0.0, 1.0, -x0, -y0]);
        }
        let mut scaled = false;
        if scale_content.is_some() && w0 > 0.0 && h0 > 0.0 {
            let k = (values.width / w0).min(values.height / h0);
            if (k - 1.0).abs() > 1e-9 {
                let m = by.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                let (dx, dy) = match self.contents_bounds() {
                    Some((x0, y0, x1, y1)) if !top_left => {
                        // The bounds as `m` leaves them, their centre to the new stage's.
                        let (cx, cy) =
                            (m[0] * (x0 + x1) / 2.0 + m[4], m[3] * (y0 + y1) / 2.0 + m[5]);
                        (values.width / 2.0 - cx * k, values.height / 2.0 - cy * k)
                    }
                    _ => (0.0, 0.0),
                };
                by = Some([m[0] * k, 0.0, 0.0, m[3] * k, m[4] * k + dx, m[5] * k + dy]);
                scaled = true;
            }
        }
        let d = &self.doc.dom;
        let perspective = ide_command::Command::SetPerspective {
            angle: d.view_angle_3d.clone(),
            vanishing: (d.vanishing_point_3d_x, d.vanishing_point_3d_y),
        };
        let mut cmds = vec![ide_command::Command::SetDocument(values)];
        // Adjust 3D Perspective Angle unticked: the angle and vanishing point stay as they were.
        if !adjust_3d {
            cmds.push(perspective);
        }
        if let Some(by) = by {
            for (tl, er, _) in self.scene_elements() {
                // Scale Content: Include locked and hidden layers off.
                if scaled && !all_layers {
                    let layer = self
                        .doc
                        .timeline(&tl)
                        .and_then(|t| t.layers.as_ref()?.iter().nth(er.layer));
                    if layer.is_some_and(|l| l.locked == Some(true) || l.visible == Some(false)) {
                        continue;
                    }
                }
                let path = ElementPath {
                    timeline: tl,
                    layer: er.layer,
                    keyframe: er.keyframe,
                    element: vec![er.element],
                };
                // A 3D clip scaled in depth too, so it looks the same.
                if scaled
                    && let Some(ide_model::PageElement::SymbolInstance(i)) =
                        ide_command::element(&self.doc, &path)
                    && i.matrix_3d.is_some()
                {
                    let i = ide_command::three_d::scale_space(i, by);
                    cmds.push(ide_command::Command::Replace {
                        path,
                        element: Box::new(ide_model::PageElement::SymbolInstance(i)),
                    });
                    continue;
                }
                cmds.push(ide_command::Command::Transform { path, by });
            }
        }
        let cmd = if cmds.len() == 1 {
            cmds.pop().unwrap()
        } else {
            ide_command::Command::Batch(cmds)
        };
        self.document_edit("Document Settings", cmd)
    }

    /// View ▸ Show Tab Order: the current frame's symbol instances and text fields with a tab
    /// index, and it (text fields get the badge too).
    pub fn tab_indexes(&self) -> Vec<(ElementRef, u32)> {
        let tl = self.current().timeline.clone();
        self.renderer
            .selectable(&tl, self.current().frame)
            .into_iter()
            .filter_map(|er| match ide_command::element(&self.doc, &self.path(er)) {
                Some(ide_model::PageElement::SymbolInstance(i)) => i.tab_index.map(|k| (er, k)),
                Some(ide_model::PageElement::Text(t)) => t.tab_index.map(|k| (er, k)),
                _ => None,
            })
            .collect()
    }

    /// An element's bounds in the edited timeline (pixels: x0, y0, x1, y1), strokes aside.
    pub fn element_bounds(&self, er: ElementRef) -> Option<(f64, f64, f64, f64)> {
        let path = self.path(er);
        // In a motion tween: where it is at the playhead.
        let f = self.edit_at();
        let b = match ide_command::motion::span_of(&self.doc, &path, f) {
            Some(_) => ide_command::align::bounds_of(
                &self.doc,
                &ide_command::motion::posed(&self.doc, &path, f)?,
            ),
            None => ide_command::align::bounds(&self.doc, &path),
        }?;
        Some((b[0] / 20.0, b[1] / 20.0, b[2] / 20.0, b[3] / 20.0))
    }

    /// The elements that can be selected on the stage: the current frame's, or with Edit
    /// Multiple Frames those shown of every frame between the markers.
    pub fn stage_elements(&self) -> Vec<ElementRef> {
        let tl = self.current().timeline.clone();
        let (_, frames) = self.onion_frames();
        let mut all = Vec::new();
        for f in frames {
            let on = if self.onion.multiple {
                self.renderer.edited(&tl, f)
            } else {
                self.renderer.selectable(&tl, f)
            };
            for er in on {
                if !all.contains(&er) {
                    all.push(er);
                }
            }
        }
        all
    }

    pub fn select_all(&mut self) {
        let all = self.stage_elements();
        self.select_these(all);
    }

    /// Selects elements, raw shapes as their parts, as the marquee takes them.
    pub(crate) fn select_these(&mut self, mut all: Vec<ElementRef>) {
        self.parts.clear();
        all.retain(|&er| {
            let raw = ide_command::is_merge_shape(&self.doc, &self.path(er));
            if raw {
                let f = self.frame_of(er);
                if let Some(p) = ide_command::restyle::whole_part(&self.doc, &f) {
                    self.parts.push((f, p));
                }
            }
            !raw
        });
        self.selection = all;
        self.ft_many = None;
    }

    /// Tab (`back`: Shift-Tab) with the Selection tool: the next (previous) element in stacking
    /// order, bottom first, raw shapes skipped, wrapping round; with nothing selected the first
    /// (last). One element at a time.
    pub fn tab_select(&mut self, back: bool) {
        let tl = self.current().timeline.clone();
        let list: Vec<_> = self
            .renderer
            .selectable(&tl, self.current().frame)
            .into_iter()
            .filter(
                |er| match ide_command::element(&self.doc, &self.path(*er)) {
                    Some(ide_model::PageElement::Shape(sh)) => sh.is_drawing_object == Some(true),
                    Some(_) => true,
                    None => false,
                },
            )
            .collect();
        if list.is_empty() {
            return;
        }
        let n = list.len();
        let at = self
            .selection
            .first()
            .and_then(|er| list.iter().position(|e| e == er));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.parts.clear();
        self.ft_many = None;
        self.selection = vec![list[next]];
    }

    /// Edit in New Window (the stage menu, on a symbol instance): another window (tab) on this
    /// document, open on the symbol's own timeline (its breadcrumb starts there), with the
    /// document's state handed to it; this window keeps its view. Legacy 5.5 names it `<name>:2`,
    /// with the symbol's contents selected. `None` if the symbol has no timeline.
    pub fn new_window(&mut self, symbol: &str, number: u32) -> Option<Session> {
        self.renderer.symbol(symbol).and_then(|s| s.timeline())?;
        let path = vec![Editing {
            timeline: TimelineRef::Symbol(symbol.to_owned()),
            frame: 0,
            place: None,
            group: None,
        }];
        let mut w = self.window_at(path, number);
        w.select_all();
        Some(w)
    }

    /// Window ▸ Duplicate Window: another window (tab) of this document, `number` in its name
    /// ("Untitled-1:2"), where this one is.
    pub fn duplicate_window(&mut self, number: u32) -> Session {
        let path = self.path.clone();
        let mut w = self.window_at(path, number);
        w.zoom = self.zoom;
        w.zoom_per = self.zoom_per;
        w.scroll = self.scroll;
        w.fit_window = self.fit_window;
        w.preview_mode = self.preview_mode;
        w.recentre = false;
        w
    }

    /// A new window of this document editing `path`.
    fn window_at(&mut self, path: Vec<Editing>, number: u32) -> Session {
        let mut w = Session::new(
            self.name.clone(),
            Document::default(),
            self.renderer.fonts().cloned(),
        );
        let group = self.window.map_or(self.id, |(g, _)| g);
        if self.window.is_none() {
            self.window = Some((group, 1));
        }
        w.window = Some((group, number));
        w.tool = self.tool;
        w.stroke = self.stroke.clone();
        w.fill = self.fill.clone();
        w.onion = self.onion.clone();
        w.take_document(self);
        w.held_revision = w.revision;
        w.path = path;
        w.recentre = true;
        w
    }

    /// Takes the place of `old`, the same document as it was before File ▸ Revert: its other
    /// windows are this one's then.
    pub fn replaces(&mut self, old: &Session) {
        self.window = old.window;
        self.lossy = old.lossy.clone();
        self.disk = old.disk;
        // The other windows see that it changed.
        self.revision = old.revision + 1;
        self.held_revision = self.revision;
    }

    /// Makes this window of a document hold its state, taken from `from` (another window of
    /// it, which becomes out of date): the document, its History, file and changed mark.
    /// This window keeps its view, but not its selection if the document changed since it
    /// last held it, nor symbols that are gone.
    pub fn take_document(&mut self, from: &mut Session) {
        // What `from` last saw, to compare when it takes the document back.
        from.held_revision = from.revision;
        std::mem::swap(&mut self.doc, &mut from.doc);
        std::mem::swap(&mut self.renderer, &mut from.renderer);
        std::mem::swap(&mut self.history, &mut from.history);
        self.strings = std::mem::take(&mut from.strings);
        self.recovery_asked = from.recovery_asked;
        self.lossy = from.lossy.clone();
        self.disk = from.disk;
        self.revision = from.revision;
        self.dirty = from.dirty;
        self.dirty_since = from.dirty_since;
        self.file = from.file.clone();
        self.name = from.name.clone();
        self.created = from.created.clone();
        self.xmp_saved = from.xmp_saved;
        self.xmp_new = from.xmp_new;
        self.scene_count = from.scene_count;
        // `from` keeps copies so it reads sensibly (its tab label) until handed back.
        from.doc = Arc::clone(&self.doc);
        from.stale = true;
        self.stale = false;
        if self.held_revision != self.revision {
            self.selection.clear();
            self.parts.clear();
            self.subsel = None;
            self.frame_sel = None;
            self.text_edit = None;
            self.gradient_target = None;
        }
        // Symbols deleted meanwhile: back out of them.
        while let Some(TimelineRef::Symbol(n)) = self.path.last().map(|e| e.timeline.clone()) {
            if self
                .renderer
                .symbol(&n)
                .and_then(|s| s.timeline())
                .is_some()
            {
                break;
            }
            if self.path.len() > 1 {
                self.path.pop();
            } else {
                self.go_to_scene(0);
                break;
            }
        }
        if self.current_scene() >= self.doc.scenes().count()
            && self.path.len() == 1
            && let TimelineRef::Scene(_) = self.current().timeline
        {
            self.go_to_scene(0);
        }
        self.held_revision = self.revision;
        self.recentre = true;
        self.sync_history();
    }

    /// The tool chosen: the one Command stands in for while it is held.
    pub fn chosen_tool(&self) -> Tool {
        match self.held {
            Some((real, temp)) if self.tool == temp => real,
            _ => self.tool,
        }
    }

    /// Command (Control) held turns the tool into the Selection tool, the Pen into the Subselection
    /// tool, until it is let go. Not while a button is down (a drag keeps its tool to the end) or
    /// `busy` (text being typed, a path being drawn). A tool chosen meanwhile stays.
    pub fn hold_command(&mut self, command: bool, button_down: bool, busy: bool) {
        if button_down {
            return;
        }
        match self.held {
            Some((real, temp)) if !command => {
                if self.tool == temp {
                    self.tool = real;
                }
                self.held = None;
            }
            Some((_, temp)) if self.tool != temp => self.held = None,
            None if command && !busy => {
                if let Some(temp) = self.tool.command_tool() {
                    self.held = Some((self.tool, temp));
                    self.tool = temp;
                }
            }
            _ => {}
        }
    }

    /// In symbol-editing mode (not in place) on a symbol with 9-slice guides: its name and
    /// guides (`left top right bottom`, pixels).
    pub fn scale_grid(&self) -> Option<(String, ide_command::library::ScaleGrid)> {
        let e = self.path.last()?;
        if e.place.is_some() || self.in_place().is_some() {
            return None;
        }
        let TimelineRef::Symbol(name) = &e.timeline else {
            return None;
        };
        Some((
            name.clone(),
            ide_command::library::scale_grid(&self.doc, name)?,
        ))
    }

    /// Changes the document without a History step (it becomes edited): Strings ▸ Import XML…,
    /// which legacy 5.5 doesn't undo.
    pub fn change_quietly(&mut self, cmd: Command) {
        let _ = self.mutate(|doc, _| ide_command::apply(doc, &cmd).map(|_| ()));
    }

    /// Changes View ▸ Grid / Snapping settings: kept in the document (it becomes edited) but not a
    /// History step, as in legacy 5.5.
    pub fn set_view(&mut self, v: ide_command::ViewSettings) {
        let r: Result<(), ()> = self.mutate(|doc, _| {
            let _ = ide_command::apply(doc, &Command::SetView(v));
            Ok(())
        });
        let _ = r;
    }
}

pub fn compose(p: [f64; 6], q: [f64; 6]) -> [f64; 6] {
    [
        p[0] * q[0] + p[2] * q[1],
        p[1] * q[0] + p[3] * q[1],
        p[0] * q[2] + p[2] * q[3],
        p[1] * q[2] + p[3] * q[3],
        p[0] * q[4] + p[2] * q[5] + p[4],
        p[1] * q[4] + p[3] * q[5] + p[5],
    ]
}

pub fn invert(m: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, tx, ty] = m;
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return ide_render::IDENTITY;
    }
    let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
    [ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)]
}

pub fn apply(m: [f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod clipboard_tests;

#[cfg(test)]
mod svg_import_tests;

#[cfg(test)]
mod control_tests;

#[cfg(test)]
mod prim_paint_tests;

#[cfg(test)]
mod eyedropper_tests;

#[cfg(test)]
mod frame_ranges_tests;

#[cfg(test)]
mod object_undo_tests;
