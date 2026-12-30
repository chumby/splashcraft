//! J2: JSFL's editing methods (PLAN §12a). The prelude calls `__edit(doc, request)` with a JSON
//! request `{op, args}`; each op becomes one or more `ide_command` commands on the open document,
//! so the edits match what the app does (and legacy 5.5, through the same scenarios).
//! Defaults for missing arguments follow legacy 5.5 extensibility reference.

use ide_command::frames::{self, LabelType, Op, Tween, TweenProps};
use ide_command::layers::{self, Kind, Prop};
use ide_command::library as lib;
use ide_command::symbol::Kind as SymbolKind;
use ide_command::{Command, ElementPath, FramePath, text};
use ide_geom::xfl::{GradientPaint, Paint, Pattern, Pen};
use ide_model::element::TextAttrs;
use ide_model::{Document, Layer, List, PageElement, TimelineRef};
use ide_render::fonts::FontDb;
use serde_json::{Value, json};

/// A document's editing state: what `fl.getDocumentDOM()`'s selection and current timeline,
/// layer and frame are.
#[derive(Debug, Clone)]
pub struct DocState {
    pub timeline: TimelineRef,
    /// The current scene (`document.currentTimeline`), also while a symbol is edited.
    pub scene: usize,
    pub layer: usize,
    pub frame: u32,
    pub selection: Vec<ElementPath>,
    /// Frames from Copy Frames / Cut Frames, one clip per layer.
    pub clip: Vec<frames::LayerClip>,
    /// The document `clip` was copied in: what the frames use comes along.
    pub clip_doc: Option<std::sync::Arc<Document>>,
    /// The same of `layer_clip`.
    pub layer_clip_doc: Option<std::sync::Arc<Document>>,
    /// `setSelectedFrames`: `(layer, from, to)` ranges.
    pub frame_selection: Vec<(usize, u32, u32)>,
    /// The Library panel's selected items (names with folders).
    pub library_selection: Vec<String>,
    /// What items no longer exported had (`library::set_script_linkage`).
    pub kept_linkage: std::collections::HashMap<String, lib::KeptLinkage>,
    /// A selected part of a keyframe's merge shape (a Selection-tool click on a fill or
    /// stroke).
    pub part: Option<(FramePath, ide_geom::select::Part)>,
    /// Keyframes holding a floating shape (a moved or transformed raw-shape selection, kept
    /// apart until deselected), with their shapes as they were before the lift.
    pub floating: Vec<(FramePath, Option<ide_model::Shape>)>,
    /// Select All in a motion tween with a path selects the path too: the selection and
    /// frame it was made with (it holds while they do).
    pub path_selected: Option<(Vec<ElementPath>, u32)>,
    /// Copy Motion's motion (`<motionObjectXML>`).
    pub motion_clip: Option<ide_xfl::xml::Element>,
    /// copyMotion's frames of a classic tween (only one of this and `motion_clip` is held).
    pub classic_clip: Option<frames::Clip>,
    /// Copy Layers / Cut Layers' layers.
    pub layer_clip: Vec<ide_model::Layer>,
    /// Layers selected besides the current one (`setSelectedLayers(i, false)`).
    pub layer_selection: Vec<usize>,
    /// A motion span's property values from `copyMotionProperties` (Copy Properties).
    pub motion_props: Option<ide_command::motion_span::Properties>,
    /// The Strings panel's table, read from the XLIFF files beside the document when a
    /// script first asks for it (written back when the script saves the document).
    pub strings: Option<ide_command::strings::Table>,
    /// Copy Pose's pose (`timeline.copyPose`).
    pub pose_clip: Option<ide_command::ik::Pose>,
    /// Group-editing mode (`enterEditMode` on a group or drawing object).
    pub group: Option<GroupMode>,
}

/// A group (or drawing object) being edited, as legacy 5.5's `enterEditMode` opens one: drawing
/// goes into its members, `selectAll` selects them, `exitEditMode` leaves it.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupMode {
    /// Its keyframe, `group` the path to it (outermost first): the members are the list.
    pub frame: FramePath,
    /// A drawing object opened for editing (held as a group until it is left).
    pub drawing: bool,
}

/// The Tools panel's colours, shared by all documents as in legacy 5.5. Its toolbar as legacy 5.5
/// Mac keeps it: fill #FFCC00, stroke #000000 1 px.
#[derive(Debug, Clone)]
pub struct Toolbar {
    pub fill: Option<Paint>,
    pub stroke: Option<Pen>,
    /// The Text tool's settings for `addNewText`; `None`: legacy 5.5's own (static text, Times New
    /// Roman 12 pt) in the toolbar's fill colour, as legacy 5.5 colours new text.
    pub text: Option<(text::Field, TextAttrs)>,
    /// The Spray Brush's and Deco tool's settings (`document.decoPaint`, `sprayPaint`).
    pub deco: ide_command::deco_tool::DecoSettings,
    /// The tool and the tools' options (`fl.selectTool`, `fl.tools.brushSize` …).
    pub tools: ToolOptions,
    /// The app's settings and state scripts read and set (`fl.packagePaths` …).
    pub app: AppSettings,
    /// The toolbar fill's `matrix` as a script set it (a b c d tx ty; legacy 5.5 keeps it with the
    /// toolbar's fill).
    pub fill_matrix: [f64; 6],
}

/// What `fl` tells a script about the app, and the preferences it can change (legacy 5.5's
/// defaults).
#[derive(Debug, Clone, PartialEq)]
pub struct AppSettings {
    /// Preferences ▸ General: Contact-sensitive Selection and Lasso tools.
    pub contact_sensitive: bool,
    /// ActionScript 2.0 Settings: the class path (`fl.packagePaths`, `;` between entries).
    pub as2_class_path: String,
    /// ActionScript 3.0 Settings: the source path (`fl.sourcePath`, `fl.as3PackagePaths`),
    /// library path, external library path and Flex SDK path.
    pub as3_source_path: String,
    pub as3_library_path: String,
    pub as3_external_library_path: String,
    pub flex_sdk_path: String,
    /// The publish cache's settings (kept for scripts; SplashCraft has no publish cache):
    /// on, disk size (MB), memory size (MB), largest entry kept in memory (KB).
    pub publish_cache: (bool, u32, u32, u32),
    /// File ▸ Open Recent, newest first (`file:///` URIs).
    pub recent_files: Vec<String>,
    /// File ▸ New's template categories.
    pub template_categories: Vec<String>,
    /// Whether a Test Movie window is open (`fl.closeAllPlayerDocuments`).
    pub players_open: bool,
    /// The Actions panel's Script Assist (`actionsPanel.getScriptAssistMode`; a change
    /// goes back to the app).
    pub script_assist: bool,
    /// Preferences ▸ General ▸ Named anchor on Scene: new scenes and documents start with
    /// a named anchor ([`ide_command::scene::anchor`]).
    pub named_anchor: bool,
    /// Save Default's grid, guides and snapping settings: new documents start with them.
    pub view_defaults: ide_command::view_defaults::ViewDefaults,
}

/// The class path legacy 5.5 starts with (ActionScript 2.0).
pub const DEFAULT_AS2_CLASS_PATH: &str = ".;$(UserConfig)/Classes";
/// The Flex SDK path legacy 5.5 starts with.
pub const DEFAULT_FLEX_SDK_PATH: &str = "$(AppConfig)/ActionScript 3.0/flex_sdk/4.0.0/";

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            contact_sensitive: true,
            as2_class_path: DEFAULT_AS2_CLASS_PATH.into(),
            as3_source_path: String::new(),
            as3_library_path: String::new(),
            as3_external_library_path: String::new(),
            flex_sdk_path: DEFAULT_FLEX_SDK_PATH.into(),
            publish_cache: (true, 250, 10, 10),
            recent_files: Vec::new(),
            template_categories: Vec::new(),
            players_open: false,
            script_assist: false,
            named_anchor: false,
            view_defaults: Default::default(),
        }
    }
}

/// The tool chosen and the Tools panel's options (SplashCraft extensions, jsfl-gaps
/// A14/A15): what a script sets for the app to take back.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOptions {
    /// `fl.selectTool`'s tool (JSFL name, [`TOOL_NAMES`]); `None` until a script picks one.
    pub tool: Option<String>,
    pub brush_size: f64,
    pub brush_shape: ide_geom::ops::BrushShape,
    pub eraser_size: f64,
    pub eraser_shape: ide_geom::ops::BrushShape,
    pub eraser_mode: ide_geom::ops::EraseMode,
    /// Paint Bucket and Brush: Lock Fill.
    pub lock_fill: bool,
    /// Paint Bucket: Gap Size.
    pub gap_size: ide_command::GapSize,
    /// Lasso: Polygon Mode.
    pub lasso_polygon: bool,
    /// The Rectangle Primitive and Oval Primitive tools' options.
    pub primitive: ide_command::primitive::Options,
    /// The Rectangle and Oval tools' own (corner radii; angles, inner radius).
    pub shape_options: ide_command::primitive::Options,
    /// The PolyStar tool's sides (3–32) and, for a star, its point size (0–1).
    pub polystar_sides: u32,
    pub polystar_star: Option<f64>,
    /// The Align panel's Align to stage (`document.getAlignToDocument`).
    pub align_to_stage: bool,
    /// The document window's zoom (`document.zoomFactor`, 1 = 100%).
    pub zoom: f64,
}

impl Default for ToolOptions {
    /// As legacy 5.5 starts: brush 10 px, eraser 12 px, round tips.
    fn default() -> Self {
        Self {
            tool: None,
            brush_size: 10.0,
            brush_shape: Default::default(),
            eraser_size: 12.0,
            eraser_shape: Default::default(),
            eraser_mode: Default::default(),
            lock_fill: false,
            gap_size: Default::default(),
            lasso_polygon: false,
            primitive: Default::default(),
            shape_options: Default::default(),
            polystar_sides: 5,
            polystar_star: None,
            align_to_stage: false,
            zoom: 1.0,
        }
    }
}

/// `fl.selectTool`'s names: legacy 5.5's (`arrow`, `bezierSelect`, …), and SplashCraft's for the
/// tools legacy 5.5's couldn't select.
pub const TOOL_NAMES: &[&str] = &[
    "arrow",
    "bezierSelect",
    "freeXform",
    "fillXform",
    "lasso",
    "pen",
    "penplus",
    "penminus",
    "penmodify",
    "text",
    "line",
    "rect",
    "rectPrimitive",
    "oval",
    "ovalPrimitive",
    "polystar",
    "pencil",
    "brush",
    "sprayBrush",
    "deco",
    "inkBottle",
    "bucket",
    "eyeDropper",
    "eraser",
    "hand",
    "magnifier",
    "rotate3D",
    "translate3D",
    "bone",
    "bind",
];

impl Default for Toolbar {
    fn default() -> Self {
        Self {
            fill: Some(Paint::solid("#FFCC00")),
            stroke: Some(Pen {
                paint: Paint::solid("#000000"),
                weight: 1.0,
                caps: None,
                joints: None,
                style: None,
                more: Default::default(),
            }),
            text: None,
            deco: Default::default(),
            tools: Default::default(),
            app: Default::default(),
            fill_matrix: IDENTITY,
        }
    }
}

/// What edits share across documents: the machine's fonts and the toolbar.
pub struct Env<'a> {
    pub fonts: Option<&'a FontDb>,
    pub toolbar: &'a mut Toolbar,
    /// Reads a file through the host (`file:///` URI).
    pub read: &'a mut dyn FnMut(&str) -> Option<Vec<u8>>,
    /// The Output panel's text, for messages legacy 5.5 writes there.
    pub output: &'a mut String,
    /// `document.clipCopy` / `clipCut`'s elements, for `clipPaste` (the script's own
    /// clipboard).
    pub clipboard: &'a mut Vec<ide_model::PageElement>,
    /// The document the clipboard's elements came from.
    pub clipboard_doc: &'a mut Option<std::sync::Arc<Document>>,
    /// The document edited (its place in the script's list), and the one and the timeline the
    /// clipboard's elements came from.
    pub doc_index: usize,
    pub clipboard_home: &'a mut Option<(usize, ide_model::TimelineRef)>,
    /// The armature the copied elements are all of.
    pub clip_armature: &'a mut Option<ide_model::Layer>,
    /// `library.copyItems` / `cutItems`: the document they came from and their names, for
    /// `pasteItems` into any document.
    pub library_clip: &'a mut Option<(Box<Document>, Vec<String>)>,
    /// The document's file (`file:///` URI), for source paths relative to its folder.
    pub doc_uri: Option<&'a str>,
    /// Publishing's settings for the document (`item.convertToCompiledClip` publishes the
    /// symbol).
    pub publish: Option<ide_publish::Options>,
}

impl std::fmt::Debug for Env<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Env")
            .field("toolbar", &self.toolbar)
            .finish_non_exhaustive()
    }
}

/// Where the app is when it starts a script: the timeline shown (and the scene under it),
/// the current layer and frame, and the selection (as `document.selection` then).
#[derive(Debug, Clone, Default)]
pub struct Start {
    pub timeline: Option<TimelineRef>,
    pub scene: usize,
    pub layer: usize,
    pub frame: u32,
    pub selection: Vec<ElementPath>,
    /// A selected part of a keyframe's merge shape (all of one is in `selection`).
    pub part: Option<(FramePath, ide_geom::select::Part)>,
    /// Which of the documents given to the script this is, and current (`None`: the last).
    pub doc: Option<usize>,
    /// Every given document's file (`file:///` URI), by place, for `document.save` and the
    /// like on the others.
    pub uris: Vec<Option<String>>,
    /// The file it was opened from or saved to (a `file:///` URI), for `document.save`,
    /// `revert` and `publish`.
    pub uri: Option<String>,
    /// The group (or drawing object) being edited in the app.
    pub group: Option<GroupMode>,
}

impl DocState {
    /// Takes the clips of the document a script worked on before: they are the application's.
    pub fn take_clips(&mut self, from: &mut Self) {
        use std::mem::take;
        self.clip = take(&mut from.clip);
        self.clip_doc = take(&mut from.clip_doc);
        self.layer_clip_doc = take(&mut from.layer_clip_doc);
        self.motion_clip = take(&mut from.motion_clip);
        self.classic_clip = take(&mut from.classic_clip);
        self.layer_clip = take(&mut from.layer_clip);
        self.motion_props = take(&mut from.motion_props);
        self.pose_clip = take(&mut from.pose_clip);
    }

    /// The state of a document the app hands over where it is.
    pub fn at(doc: &Document, start: Start) -> Self {
        let mut st = Self::of(doc);
        st.scene = start.scene;
        st.timeline = start.timeline.unwrap_or(TimelineRef::Scene(start.scene));
        st.layer = start.layer;
        st.frame = start.frame;
        st.selection = start.selection;
        st.part = start.part;
        st.group = start.group;
        st
    }

    /// The state of a document as opened: the scene it was saved on, its current layer (as
    /// the file marks it), frame 0, nothing selected.
    pub fn of(doc: &Document) -> Self {
        let scene = ide_command::scene::saved_current(doc);
        let timeline = TimelineRef::Scene(scene);
        let layer = current_layer(doc, &timeline);
        Self {
            timeline,
            scene,
            layer,
            frame: 0,
            selection: Vec::new(),
            clip: Vec::new(),
            clip_doc: None,
            layer_clip_doc: None,
            frame_selection: Vec::new(),
            library_selection: Vec::new(),
            kept_linkage: Default::default(),
            part: None,
            floating: Vec::new(),
            path_selected: None,
            motion_clip: None,
            classic_clip: None,
            layer_clip: Vec::new(),
            layer_selection: Vec::new(),
            motion_props: None,
            strings: None,
            pose_clip: None,
            group: None,
        }
    }

    /// The selected instance whose tween's path is selected with it.
    fn with_path(&self) -> Option<&ElementPath> {
        match (&self.path_selected, &self.selection[..]) {
            (Some((sel, f)), [p]) if *sel == self.selection && *f == self.frame => Some(p),
            _ => None,
        }
    }

    /// For the prelude: the current layer and frame and the selection (a selected part
    /// shows as its shape).
    pub fn to_json(&self, doc: &Document) -> Value {
        let mut sel: Vec<Value> = self
            .selection
            .iter()
            .map(|p| match p.element.as_slice() {
                // Inside a group: the indices in it after an owner (none).
                [e, inner @ ..] if !inner.is_empty() => {
                    json!([p.layer, p.keyframe, e, Value::Null, inner])
                }
                _ => json!([p.layer, p.keyframe, p.element.first().copied().unwrap_or(0)]),
            })
            .collect();
        if let Some((f, _)) = &self.part
            && let Some(i) = merge_index(doc, f)
        {
            sel.push(json!([f.layer, f.keyframe, i]));
        }
        let symbol = match &self.timeline {
            TimelineRef::Symbol(n) => Value::from(n.as_str()),
            TimelineRef::Scene(_) => Value::Null,
        };
        let frames: Vec<Value> = self
            .frame_selection
            .iter()
            .flat_map(|&(l, f, t)| [json!(l), json!(f), json!(t)])
            .collect();
        json!({
            "layer": self.layer,
            "frame": self.frame,
            "selection": sel,
            "scene": self.scene,
            "symbol": symbol,
            "frameSelection": frames,
            "librarySelection": self.library_selection,
        })
    }
}

/// An accessibility property set from JSFL (`element.accName = …`, `document.silent = …`).
fn access_field(name: &str, v: &Value) -> Option<ide_command::accessibility::Field> {
    use ide_command::accessibility::Field;
    let s = || v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    let b = || v.as_bool().unwrap_or(v.as_str() == Some("true"));
    Some(match name {
        "silent" => Field::Accessible(!b()),
        "forceSimple" => Field::Children(!b()),
        "autoLabel" => Field::AutoLabel(b()),
        "accName" => Field::Name(s()),
        "description" => Field::Description(s()),
        "shortcut" => Field::Shortcut(s()),
        "tabIndex" => Field::TabIndex(v.as_f64().map_or(0, |n| n.max(0.0) as u32)),
        _ => return None,
    })
}

/// The layer a timeline marks current.
fn current_layer(doc: &Document, tl: &TimelineRef) -> usize {
    layer_list(doc, tl)
        .iter()
        .position(|l| l.current == Some(true))
        .unwrap_or(0)
}

/// Makes scene `i` the one edited: its current layer, frame 0, nothing selected. The document
/// remembers it (`currentTimeline`, saved as legacy 5.5 saves it) without a History step.
fn go_to_scene(doc: &mut Document, st: &mut DocState, i: usize) {
    // Each scene keeps its playhead: the one left is recorded, the one entered goes back to its own
    // (Select All after `editScene(0)` selects at frame 5).
    if let Some(t) = doc.timeline_mut(&st.timeline) {
        t.current_frame = (st.frame > 0).then_some(st.frame);
    }
    st.scene = i;
    st.timeline = TimelineRef::Scene(i);
    st.layer = current_layer(doc, &st.timeline);
    st.frame = doc
        .timeline(&st.timeline)
        .and_then(|t| t.current_frame)
        .unwrap_or(0);
    st.selection.clear();
    st.frame_selection.clear();
    st.part = None;
}

/// Out of the symbol being edited, to its scene.
fn leave_symbol(doc: &Document, st: &mut DocState) {
    let t = TimelineRef::Scene(st.scene);
    st.layer = current_layer(doc, &t);
    st.frame = doc.timeline(&t).and_then(|x| x.current_frame).unwrap_or(0);
    st.timeline = t;
    st.selection.clear();
    st.frame_selection.clear();
    st.part = None;
    st.group = None;
}

/// Library items renamed or moved (from, to; a folder with what is in it): the symbol being
/// edited goes on being edited under its new name.
fn follow_items(st: &mut DocState, moved: &[(String, String)]) {
    let follow = |t: &mut TimelineRef| {
        if let TimelineRef::Symbol(n) = t {
            for (from, to) in moved {
                if n == from {
                    n.clone_from(to);
                    return;
                }
                if let Some(rest) = n.strip_prefix(&format!("{from}/")) {
                    *n = format!("{to}/{rest}");
                    return;
                }
            }
        }
    };
    follow(&mut st.timeline);
    for p in &mut st.selection {
        follow(&mut p.timeline);
    }
    if let Some((f, _)) = &mut st.part {
        follow(&mut f.timeline);
    }
}

/// The library items copied `frames` use, brought from `src`, the document they were copied
/// in; ones with those names already here are used as they are.
fn bring_clip<'a>(
    doc: &mut Document,
    src: Option<&std::sync::Arc<Document>>,
    frames: impl Iterator<Item = &'a ide_model::Frame>,
) -> Result<(), String> {
    let Some(src) = src else { return Ok(()) };
    let names = ide_command::library::frames_use(frames);
    let how = ide_command::library::Conflict::Keep;
    if let Some((c, _)) = ide_command::library::bring(doc, src, &names, how) {
        apply(doc, &c)?;
    }
    Ok(())
}

fn layer_list(doc: &Document, tl: &TimelineRef) -> Vec<Layer> {
    doc.timeline(tl)
        .map(|t| t.layers.iter().flat_map(List::iter).cloned().collect())
        .unwrap_or_default()
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

thread_local! {
    /// While logging ([`logged`]): each command applied, with its inverse.
    static LOG: std::cell::RefCell<Option<Vec<(Command, Command)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Every document change goes through here, so a call's changes can be kept as one
/// History step.
fn apply(doc: &mut Document, c: &Command) -> Result<(), String> {
    let inverse = ide_command::apply(doc, c).map_err(err)?;
    LOG.with_borrow_mut(|l| {
        if let Some(l) = l {
            l.push((c.clone(), inverse));
        }
    });
    Ok(())
}

/// What a call that took the document from `old` leaves to do (`ide_command::settle`), as part
/// of the same call. One that failed part way (not `ok`) leaves armatures as they are.
pub fn settle(old: &Document, doc: &mut Document, st: &DocState, ok: bool) -> Result<(), String> {
    if !ok {
        return (ide_command::morph::refresh(old, doc).iter()).try_for_each(|c| apply(doc, c));
    }
    // The frame the document's timeline shows.
    let shown = |t: &TimelineRef| if *t == st.timeline { st.frame } else { 0 };
    ide_command::settle::settle(old, doc, &shown, |doc, c| apply(doc, &c)).map(|_| ())
}

/// The armatures the selection is on made plain instances as they are shown
/// (`ik_follow::undone`), before a command they don't survive.
fn undo_armatures(doc: &mut Document, st: &DocState) -> Result<(), String> {
    let frames: Vec<FramePath> = st.selection.iter().map(frame_of).collect();
    match ide_command::ik_follow::undone(doc, &frames, st.frame).map_err(err)? {
        Some(c) => apply(doc, &c),
        None => Ok(()),
    }
}

/// Whether part of the selection is an armature's.
fn on_armature(doc: &Document, st: &DocState) -> bool {
    (st.selection.iter()).any(|p| ide_command::ik_follow::is_span(doc, &frame_of(p)))
}

/// Whether the selection is on a shape armature.
fn on_shape_armature(doc: &Document, st: &DocState) -> bool {
    (st.selection.iter()).any(|p| {
        ide_command::frame_ref_pub(doc, &frame_of(p)).is_some_and(ide_command::ik::is_shape)
    })
}

/// Runs `f`, returning also the commands it applied to documents (with their inverses), in
/// order, including those of a call that failed part way.
pub fn logged<T>(f: impl FnOnce() -> T) -> (T, Vec<(Command, Command)>) {
    let saved = LOG.replace(Some(Vec::new()));
    let r = f();
    let log = LOG.replace(saved).unwrap_or_default();
    (r, log)
}

struct Args<'a>(&'a [Value]);

impl Args<'_> {
    fn get(&self, i: usize) -> Option<&Value> {
        self.0.get(i).filter(|v| !v.is_null())
    }
    fn u32_or(&self, i: usize, d: u32) -> u32 {
        self.get(i)
            .and_then(Value::as_f64)
            .map_or(d, |v| v.max(0.0) as u32)
    }
    fn usize_or(&self, i: usize, d: usize) -> usize {
        self.u32_or(i, d as u32) as usize
    }
    fn bool_or(&self, i: usize, d: bool) -> bool {
        self.get(i).map_or(d, |v| match v {
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_f64() != Some(0.0),
            Value::String(s) => !s.is_empty(),
            _ => d,
        })
    }
    fn str(&self, i: usize) -> Option<String> {
        self.get(i).map(|v| match v {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        })
    }
    /// A frame range: `start` (default the current frame) to `end` (default `start + 1`).
    fn range(&self, i: usize, cur: u32) -> (u32, u32) {
        let a = self.u32_or(i, cur);
        let b = self.u32_or(i + 1, a + 1);
        (a, b.max(a + 1))
    }
}

/// Makes layer `i` the current and only selected one, as `setSelectedLayers` does.
fn make_current(doc: &mut Document, st: &mut DocState, i: usize) -> Result<(), String> {
    let tl = st.timeline.clone();
    let Some(mut l) = doc.timeline(&tl).and_then(|t| t.layers.clone()) else {
        return Ok(());
    };
    for (k, x) in l.iter_mut().enumerate() {
        x.current = (k == i).then_some(true);
        x.is_selected = (k == i).then_some(true);
    }
    apply(
        doc,
        &Command::SetLayers {
            timeline: tl,
            layers: Some(l),
        },
    )?;
    st.layer = i;
    Ok(())
}

/// A field's size as laid out with `fonts` (a rough guess without them).
fn measure(t: &ide_model::Text, fonts: Option<&FontDb>) -> text::Measure {
    match fonts {
        Some(f) => {
            let (width, height) =
                ide_render::text::measure(t, f, ide_render::text::Platform::Windows);
            text::Measure { width, height }
        }
        None => {
            let cs = text::chars(t);
            let size = cs.first().and_then(|c| c.1.size).unwrap_or(12.0);
            let lines = cs.iter().filter(|c| c.0 == '\r').count() + 1;
            text::Measure {
                width: cs.len() as f64 * size * 0.5,
                height: lines as f64 * (size + 2.0) - 2.0,
            }
        }
    }
}

/// An element path from the prelude's `[layer, keyframe, element]`, on timeline `tl`, or
/// `[layer, keyframe, element, symbol]` on that library symbol's (an element of
/// `library.items[i].timeline` while another timeline is edited).
fn path_of(v: Option<&Value>, tl: &TimelineRef) -> Result<ElementPath, String> {
    let p = v.and_then(Value::as_array).ok_or("no element")?;
    let tl = &match p.get(3).and_then(Value::as_str) {
        Some(name) => TimelineRef::Symbol(name.to_owned()),
        None => tl.clone(),
    };
    let n = |i: usize| -> Result<usize, String> {
        p.get(i)
            .and_then(Value::as_f64)
            .map(|v| v as usize)
            .ok_or_else(|| "bad element".to_owned())
    };
    Ok(ElementPath {
        timeline: tl.clone(),
        layer: n(0)?,
        keyframe: n(1)?,
        // A group member's path goes on with the indices inside the group.
        element: std::iter::once(n(2)?)
            .chain(
                p.get(4)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_f64)
                    .map(|v| v as usize),
            )
            .collect(),
    })
}

/// Sets an element's JSFL property (`[name, value]`): an instance's name, or a text field's
/// settings.
use ide_command::symbol::InstanceProp;

/// A JSFL symbol-instance property (name and value) as an [`InstanceProp`].
trait FromJsfl: Sized {
    fn of(name: &str, v: &Value) -> Option<Self>;
}

impl FromJsfl for InstanceProp {
    fn of(name: &str, v: &Value) -> Option<Self> {
        let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
        let b = v.as_bool().unwrap_or(s == "true");
        Some(match name {
            "name" => InstanceProp::Name(s),
            "symbolType" => InstanceProp::Behavior(s),
            "loop" => InstanceProp::Loop(s),
            "firstFrame" => InstanceProp::FirstFrame(v.as_f64().unwrap_or(0.0).max(0.0) as u32),
            "cacheAsBitmap" => InstanceProp::Render((if b { "cache" } else { "none" }).into()),
            "bitmapRenderMode" => InstanceProp::Render(s),
            "blendMode" => InstanceProp::Blend(s),
            "visible" => InstanceProp::Visible(b),
            "buttonTracking" => InstanceProp::TrackAsMenu(s == "menu"),
            "actionScript" => InstanceProp::Script(s),
            "locked" => InstanceProp::Locked(b),
            _ => return None,
        })
    }
}

/// `sourceLibraryName = name` on symbol `item`: symbol `name` of the item's source
/// document, read through the host for its item ID and `lastModified`.
fn source_symbol(
    doc: &Document,
    item: &str,
    name: &str,
    env: &mut Env,
) -> Result<lib::SourceField, String> {
    let path = ide_command::library::symbol_item(doc, item)
        .and_then(|s| s.source_fla_filepath.clone())
        .ok_or("the symbol has no source file")?;
    let uri = crate::publishing::path_to_uri(&path);
    let bytes = (env.read)(&uri).ok_or_else(|| format!("Could not read {path}"))?;
    let (src, _) = crate::load_fla(&bytes, &path)?;
    let s = src
        .symbols
        .values()
        .map(|s| &s.item)
        .find(|s| s.name.as_deref() == Some(name))
        .ok_or_else(|| format!("{path} has no symbol {name}"))?;
    Ok(lib::SourceField::LibraryName {
        name: name.to_owned(),
        item_id: s.item_id.clone().unwrap_or_default(),
        last_modified: s.last_modified,
    })
}

/// A font item's family and style as JSFL reports them (the face's family, its style
/// merged with the item's own flags).
fn font_style(fonts: Option<&FontDb>, it: &ide_model::LibItem) -> (String, bool, bool) {
    let stored = it.font.as_deref().unwrap_or("");
    let (bold, italic) = (it.bold == Some(true), it.italic == Some(true));
    match fonts.and_then(|db| Some((db, db.find(stored, bold, italic)?))) {
        Some((db, face)) => {
            let family = if db.has_suitcases() && !db.in_suitcase(face) {
                face.mac_full.clone()
            } else {
                face.legacy_family.clone()
            };
            (family, bold || face.bold, italic || face.italic)
        }
        None => (stored.to_owned(), bold, italic),
    }
}

fn element_property(
    doc: &mut Document,
    path: &ElementPath,
    nv: &[Value],
    fonts: Option<&FontDb>,
) -> Result<(), String> {
    let name = nv.first().and_then(Value::as_str).unwrap_or("");
    let v = nv.get(1).cloned().unwrap_or(Value::Null);
    let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    let b = v.as_bool().unwrap_or(s == "true");
    let new = match ide_command::element(doc, path).cloned() {
        Some(PageElement::SymbolInstance(_)) if InstanceProp::of(name, &v).is_some() => {
            let Some(prop) = InstanceProp::of(name, &v) else {
                return Ok(());
            };
            let c = ide_command::symbol::set_instance(doc, path, &prop).map_err(err)?;
            return apply(doc, &c);
        }
        Some(PageElement::Text(mut t)) => {
            let mut f = text::Field::of(&t);
            match name {
                "name" => f.name = (!s.is_empty()).then_some(s),
                "textType" => {
                    f.kind = text::Kind::of(match s.as_str() {
                        "dynamic" => "DOMDynamicText",
                        "input" => "DOMInputText",
                        _ => "DOMStaticText",
                    })
                }
                "lineType" => f.line_type = s,
                "renderAsHTML" => f.html = b,
                "selectable" => f.selectable = b,
                "border" => f.border = b,
                "scrollable" => f.scrollable = b,
                "fontRenderingMode" => {
                    f.render_mode = (s != "advanced" && !s.is_empty()).then_some(s);
                }
                "maxCharacters" => {
                    f.max_chars = v.as_f64().filter(|&n| n > 0.0).map(|n| n as u32);
                }
                "variableName" => f.variable = (!s.is_empty()).then_some(s),
                // As legacy 5.5 saves them.
                "antiAliasSharpness" | "antiAliasThickness" => {
                    let (lo, hi) = if name == "antiAliasSharpness" {
                        (-400.0, 400.0)
                    } else {
                        (-200.0, 200.0)
                    };
                    // On the field's settings, which are written onto the text after.
                    let n = v.as_f64().unwrap_or(0.0).clamp(lo, hi);
                    if name == "antiAliasSharpness" {
                        f.custom_aa.1 = n;
                    } else {
                        f.custom_aa.0 = n;
                    }
                }
                // Static text only (dynamic and input text stay horizontal in legacy 5.5).
                "orientation" => {
                    if t.kind == "DOMStaticText" {
                        // Through the field's settings: `apply` turns the box.
                        f.orientation = (s != "horizontal" && !s.is_empty()).then_some(s);
                    }
                }
                "autoExpand" => t.auto_expand = b.then_some(true),
                // Characters to embed: legacy 5.5 marks the field's outlines included.
                "embeddedCharacters" | "embedRanges" => {
                    if t.kind != "DOMStaticText" && !s.is_empty() {
                        t.include_outlines = Some(true);
                    }
                }
                // Use device fonts is the field's device rendering (the anti-alias menu's first
                // entry); legacy 5.5 saved nothing for it (jsfl-gaps B3).
                "useDeviceFonts" => {
                    if b {
                        f.render_mode = Some("device".into());
                    } else if f.render_mode.as_deref() == Some("device") {
                        f.render_mode = None;
                    }
                }
                // Accepted; nothing in the file holds it (embedding is the font symbols').
                "embedVariantGlyphs" => return Ok(()),
                other => return Err(format!("text property {other} is not supported yet")),
            }
            f.apply(&mut t);
            let m = measure(&t, fonts);
            text::fit(&mut t, m);
            PageElement::Text(t)
        }
        Some(PageElement::Video(mut vi)) if name == "name" => {
            vi.name = (!s.is_empty()).then_some(s);
            PageElement::Video(vi)
        }
        Some(_) => {
            return Err(format!(
                "property {name} is not supported on this element yet"
            ));
        }
        None => return Err("no element".into()),
    };
    apply(
        doc,
        &Command::Replace {
            path: path.clone(),
            element: Box::new(new),
        },
    )
}

/// Whether JavaScript takes `v` for true.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// The library item call that sets property `prop` of an item of `kind` (`LibItem::kind`,
/// "" for a symbol) to `v`, with whether `v` is one it can be; `None` when such an item has
/// no such property. Symbols' own are `setItemProperty`'s.
fn item_call(kind: &str, prop: &str, v: &Value) -> Option<(&'static str, bool)> {
    let text = v.as_str().unwrap_or("");
    let among = |l: &[&str]| l.iter().any(|x| x.eq_ignore_ascii_case(text));
    Some(match (kind, prop) {
        (_, "name") => ("renameItem", v.is_string()),
        ("DOMBitmapItem", "compressionType") => ("setBitmapItem", among(&["photo", "lossless"])),
        ("DOMBitmapItem", "quality") => ("setBitmapItem", v.is_number()),
        ("DOMBitmapItem", "allowSmoothing" | "useImportedJPEGQuality" | "useDeblocking") => {
            ("setBitmapItem", true)
        }
        ("DOMSoundItem", "compressionType") => (
            "setSoundItem",
            among(&["Default", "ADPCM", "MP3", "Raw", "Speech"]),
        ),
        (
            "DOMSoundItem",
            "useImportedMP3Quality"
            | "bitRate"
            | "bits"
            | "sampleRate"
            | "quality"
            | "convertStereoToMono",
        ) => ("setSoundItem", true),
        (
            "DOMFontItem",
            "font"
            | "size"
            | "bold"
            | "italic"
            | "bitmap"
            | "embeddedCharacters"
            | "embedRanges"
            | "embedVariantGlyphs"
            | "isDefineFont4Symbol",
        ) => ("setFontItem", true),
        _ => return None,
    })
}

/// Sets JSFL text attribute `name` to `v` on `a`.
fn text_attr(a: &mut TextAttrs, name: &str, v: &Value) -> Result<(), String> {
    let s = || v.as_str().map(str::to_owned);
    let f = || v.as_f64();
    let b = || v.as_bool();
    match name {
        // "#rrggbbaa" sets the alpha too (as legacy 5.5 drew such text).
        "fillColor" if v.is_null() => a.fill_color = None,
        "fillColor" => {
            let (rgb, alpha) = color_of(v);
            a.fill_color = Some(rgb);
            a.alpha = (alpha != 1.0).then_some(alpha);
        }
        "size" => a.size = f(),
        "face" => a.face = s(),
        "bold" => a.bold = b(),
        "italic" => a.italic = b(),
        "alignment" => a.alignment = s(),
        "autoKern" => a.auto_kern = b(),
        "letterSpacing" | "characterSpacing" => a.letter_spacing = f(),
        "lineSpacing" => a.line_spacing = f(),
        "indent" => a.indent = f(),
        "leftMargin" => a.left_margin = f(),
        "rightMargin" => a.right_margin = f(),
        "url" => a.url = s(),
        "target" => a.target = s(),
        "characterPosition" => a.character_position = s(),
        "rotation" => a.rotation = b(),
        _ => return Err(format!("setTextAttr: unsupported attribute {name}")),
    }
    Ok(())
}

/// Bold or italic turned on or off (`None` leaves it), as legacy 5.5 saves it: the family's face
/// with that style by its name alone; what no face of the family has is flagged, and drawn from the
/// nearest one (`ComicSansMS-Bold` with `italic="true"`).
fn set_style(fonts: Option<&FontDb>, a: &mut TextAttrs, bold: Option<bool>, italic: Option<bool>) {
    let flags = (a.bold == Some(true), a.italic == Some(true));
    let stored = a.face.clone().unwrap_or_else(|| "Times New Roman".into());
    let face = fonts.and_then(|db| Some((db, db.find(&stored, flags.0, flags.1)?)));
    let of_face = face.map_or((false, false), |(_, f)| f.bold_italic());
    let now = (flags.0 || of_face.0, flags.1 || of_face.1);
    let want = (bold.unwrap_or(now.0), italic.unwrap_or(now.1));
    if want == now {
        return;
    }
    let found = face.and_then(|(db, f)| {
        let styled = |s: (bool, bool)| {
            db.find(&f.legacy_family, s.0, s.1)
                .filter(|g| g.bold_italic() == s)
                .or_else(|| {
                    db.styles(&f.family)
                        .into_iter()
                        .find(|g| g.bold_italic() == s)
                })
        };
        // The whole style, else one half of it, else the plain face.
        [want, (want.0, false), (false, want.1), (false, false)]
            .into_iter()
            .find_map(|s| Some((s, styled(s)?)))
    });
    let has = match found {
        Some((s, f)) => {
            a.face = Some(f.postscript.clone());
            s
        }
        None => (false, false),
    };
    a.bold = (want.0 && !has.0).then_some(true);
    a.italic = (want.1 && !has.1).then_some(true);
}

/// The index of a keyframe's merge shape among its elements.
fn merge_index(doc: &Document, f: &FramePath) -> Option<usize> {
    let els = ide_command::frame_elements(doc, f)?;
    (0..els.items.len()).find(|&i| {
        ide_command::is_merge_shape(
            doc,
            &ElementPath {
                timeline: f.timeline.clone(),
                layer: f.layer,
                keyframe: f.keyframe,
                element: vec![i],
            },
        )
    })
}

/// Before moving or transforming: a selected part of a raw shape, or a selected whole raw shape, is
/// lifted into a floating shape (as legacy 5.5 does) that takes the selection's place.
fn lift(doc: &mut Document, st: &mut DocState) -> Result<(), String> {
    if let Some((frame, part)) = st.part.take() {
        let before = ide_command::merge_shape_of(doc, &frame);
        let (c, i) = ide_command::float_part(doc, &frame, Some(&part)).map_err(err)?;
        apply(doc, &c)?;
        st.selection = vec![ElementPath {
            timeline: frame.timeline.clone(),
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: vec![i],
        }];
        st.floating.push((frame, before));
        return Ok(());
    }
    for k in 0..st.selection.len() {
        let p = st.selection[k].clone();
        if !ide_command::is_merge_shape(doc, &p) {
            continue;
        }
        let frame = frame_of(&p);
        let before = ide_command::merge_shape_of(doc, &frame);
        let (c, i) = ide_command::float_part(doc, &frame, None).map_err(err)?;
        apply(doc, &c)?;
        // The whole shape lifted: the floating shape takes its index.
        st.selection[k].element = vec![i];
        st.floating.push((frame, before));
    }
    Ok(())
}

fn is_floating(doc: &Document, p: &ElementPath) -> bool {
    matches!(ide_command::element(doc, p), Some(PageElement::Shape(s)) if s.is_floating == Some(true))
}

/// Restyles what is selected of raw shapes: a part, or all of the selected ones.
fn restyle_raw(
    doc: &mut Document,
    st: &mut DocState,
    fill: &ide_command::restyle::Change<Paint>,
    stroke: &dyn Fn(Option<Pen>) -> ide_command::restyle::Change<Pen>,
) -> Result<(), String> {
    use ide_command::restyle;
    if let Some((frame, part)) = st.part.clone() {
        let old = ide_command::merge_map(doc, &frame);
        if let Some(c) =
            restyle::restyle_part_each(doc, &frame, &part, fill, stroke).map_err(err)?
        {
            apply(doc, &c)?;
            st.part = old
                .zip(ide_command::merge_map(doc, &frame))
                .map(|(old, new)| restyle::remap_part(&old, &new, &part))
                .filter(|p| !p.is_empty())
                .map(|p| (frame, p));
        }
    }
    for path in st.selection.clone() {
        if is_floating(doc, &path) {
            if let Some(c) = restyle::restyle_floating(doc, &path, fill, stroke).map_err(err)? {
                apply(doc, &c)?;
            }
            continue;
        }
        if !ide_command::is_merge_shape(doc, &path) {
            continue;
        }
        let frame = path.frame();
        let Some(part) = restyle::whole_part(doc, &frame) else {
            continue;
        };
        if let Some(c) =
            restyle::restyle_part_each(doc, &frame, &part, fill, stroke).map_err(err)?
        {
            apply(doc, &c)?;
            // Nothing left of it: the elements over it move down a place.
            if ide_command::merge_map(doc, &frame).is_none_or(|m| m.edges.is_empty()) {
                st.selection.retain(|p| *p != path);
                let last = path.element.len() - 1;
                for q in st.selection.iter_mut().filter(|q| frame_of(q) == frame) {
                    if q.element[last] > path.element[last] {
                        q.element[last] -= 1;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Selected floating shapes into the pieces that hang together, each selected: Align takes them one
/// by one.
fn split_floating(doc: &mut Document, st: &mut DocState) -> Result<(), String> {
    let mut k = 0;
    while k < st.selection.len() {
        let p = st.selection[k].clone();
        let Some((c, at)) = ide_command::lifted::split_floating(doc, &p).map_err(err)? else {
            k += 1;
            continue;
        };
        apply(doc, &c)?;
        let (frame, last) = (frame_of(&p), p.element.len() - 1);
        for q in st.selection.iter_mut().filter(|q| frame_of(q) == frame) {
            if q.element[last] > p.element[last] {
                q.element[last] += at.len() - 1;
            }
        }
        let n = at.len();
        st.selection.splice(
            k..=k,
            at.into_iter().map(|i| {
                let mut q = p.clone();
                q.element[last] = i;
                q
            }),
        );
        k += n;
    }
    Ok(())
}

/// Floating shapes to the top of their keyframes, the selection following its elements.
fn raise_floating(doc: &mut Document, st: &mut DocState) -> Result<(), String> {
    for (frame, _) in st.floating.clone() {
        let Some(list) = ide_command::frame_elements(doc, &frame) else {
            continue;
        };
        let n = list.items.len();
        let is_float = |i: usize| matches!(&list.items[i], ide_model::Item::Typed(PageElement::Shape(s)) if s.is_floating == Some(true));
        let order: Vec<usize> = (0..n)
            .filter(|&i| !is_float(i))
            .chain((0..n).filter(|&i| is_float(i)))
            .collect();
        if order.iter().enumerate().all(|(k, &i)| k == i) {
            continue;
        }
        let mut out = List::new("elements");
        out.items = order.iter().map(|&i| list.items[i].clone()).collect();
        out.meta = list.meta.clone();
        out.extra = list.extra.clone();
        apply(
            doc,
            &Command::SetElements {
                frame: frame.clone(),
                elements: Some(out),
            },
        )?;
        for p in st.selection.iter_mut().filter(|p| frame_of(p) == frame) {
            if let Some(k) = order.iter().position(|&i| i == p.element[0]) {
                p.element = vec![k];
            }
        }
    }
    Ok(())
}

/// The document's name for new Publish Settings' file names: its `.xfl` marker's.
fn doc_stem(doc: &Document) -> String {
    doc.other
        .files
        .keys()
        .find(|k| !k.contains('/') && k.to_ascii_lowercase().ends_with(".xfl"))
        .map_or_else(|| "Untitled".to_owned(), |k| k[..k.len() - 4].to_owned())
}

/// JSFL's Publish Settings methods on `PublishSettings.xml`, as one step when it changes.
fn publish_settings_op(doc: &mut Document, op: &str, a: &Args) -> Result<Value, String> {
    use ide_command::publish_settings as ps;
    let stem = doc_stem(doc);
    let before = doc.publish_settings.clone();
    let mut x = before.clone().unwrap_or_else(|| ps::new_document(&stem));
    let name = a.str(0).filter(|n| !n.is_empty() && n != "undefined");
    let r = match op {
        "setPlayerVersion" => {
            let v = a.str(0).unwrap_or_default();
            // "FlashPlayer9" (and 5–8) as the number alone (legacy 5.5 refused it: jsfl-gaps B21;
            // "FlashPlayer10" and later name their own entries).
            let num = v
                .trim()
                .strip_prefix("FlashPlayer")
                .filter(|n| matches!(n.parse::<u8>(), Ok(5..=9)))
                .unwrap_or(v.trim());
            let i = match num.parse::<u8>() {
                Ok(n @ 5..=9) => ps::PLAYERS
                    .iter()
                    .position(|p| p.version == n && p.external.is_empty()),
                Ok(10) => ps::PLAYERS
                    .iter()
                    .position(|p| p.external == "FlashPlayer10"),
                _ => ps::PLAYERS
                    .iter()
                    .position(|p| p.external.eq_ignore_ascii_case(v.trim())),
            };
            match i {
                Some(i) => {
                    ps::set_player(&mut x, i);
                    json!(true)
                }
                None => json!(false),
            }
        }
        "setAsVersion" => match a.u32_or(0, 0) {
            v @ 1..=3 => {
                ps::set(&mut x, ps::SWF, "ActionScriptVersion", &v.to_string());
                json!(true)
            }
            _ => return Err("asVersion: 1, 2 or 3".into()),
        },
        "addNewPublishProfile" | "duplicatePublishProfile" => {
            let names = ps::profiles(&x);
            let base = match (&name, op) {
                (Some(n), _) => n.clone(),
                (None, "duplicatePublishProfile") => {
                    format!(
                        "{} copy",
                        names.get(ps::current(&x)).cloned().unwrap_or_default()
                    )
                }
                _ => format!("Profile {}", names.len() + 1),
            };
            ps::add_profile(&mut x, &base, op == "duplicatePublishProfile", &stem);
            json!(ps::current(&x))
        }
        "deletePublishProfile" => {
            ps::delete_profile(&mut x);
            json!(ps::current(&x))
        }
        "renamePublishProfile" => match name {
            Some(n) => {
                ps::rename_profile(&mut x, &n);
                json!(true)
            }
            None => json!(false),
        },
        // document.docClass, as3StrictMode, as3WarningsMode, as3AutoDeclare, as3ExportFrame,
        // as3Dialect, sourcePath, libraryPath, externalLibraryPath.
        "setPublishProp" => {
            let v = a.get(1).cloned().unwrap_or(Value::Null);
            let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let b = v.as_bool().unwrap_or(s == "true");
            let list = || s.split(';').map(str::to_owned).collect::<Vec<_>>();
            match a.str(0).unwrap_or_default().as_str() {
                "docClass" => ps::set(&mut x, ps::SWF, "DocumentClass", &s),
                "as3StrictMode" => ps::set_as3_switch(&mut x, ps::AS3_STRICT, b),
                "as3WarningsMode" => ps::set_as3_switch(&mut x, ps::AS3_WARNINGS, b),
                "as3AutoDeclare" => ps::set_as3_switch(&mut x, ps::AS3_AUTO_DECLARE, b),
                "as3ExportFrame" => ps::set(
                    &mut x,
                    ps::SWF,
                    "AS3ExportFrame",
                    &(v.as_f64().unwrap_or(1.0).max(1.0) as u32).to_string(),
                ),
                "as3Dialect" => ps::set(&mut x, ps::SWF, "AS3Dialect", &s),
                "sourcePath" => ps::set_paths(&mut x, "AS3PackagePaths", &list()),
                "libraryPath" => ps::set_library_paths(&mut x, false, &list()),
                "externalLibraryPath" => ps::set_library_paths(&mut x, true, &list()),
                // document.importWASM's SWC.
                "addLibraryPath" => ps::add_library_path(&mut x, &s),
                p => return Err(format!("document.{p} can't be set")),
            }
            json!(true)
        }
        "setCurrentPublishProfile" => {
            match ps::profiles(&x)
                .iter()
                .position(|p| Some(p) == name.as_ref())
            {
                Some(i) => {
                    ps::select_profile(&mut x, i);
                    json!(true)
                }
                None => json!(false),
            }
        }
        // A <flash_profile> (as exportPublishProfileString gives): added, or in place of the
        // profile of that name, and made current.
        _ => {
            let text = a.str(0).unwrap_or_default();
            match ps::import_profile(&mut x, text.as_bytes()) {
                Some(i) => json!(i),
                None => return Ok(json!(-1)),
            }
        }
    };
    if before.as_ref() != Some(&x) {
        apply(doc, &Command::SetPublishSettings(Some(Box::new(x))))?;
    }
    Ok(r)
}

/// Deselecting: floating shapes merge back into their keyframes' shapes.
fn drop_floating(doc: &mut Document, st: &mut DocState) -> Result<(), String> {
    for (frame, before) in std::mem::take(&mut st.floating) {
        if let Some(c) = ide_command::drop_floating(doc, &frame, before.as_ref()).map_err(err)? {
            apply(doc, &c)?;
        }
        st.selection.retain(|p| frame_of(p) != frame);
    }
    Ok(())
}

/// The calls that leave group-editing mode first, as the app does: they move layers, keyframes
/// or symbols, by which the group being edited is known, or copy its frame (with a drawing
/// object open as the group it is held as).
const LEAVE_GROUP: &[&str] = &[
    "cutLayers",
    "pasteLayers",
    "addNewLayer",
    "addMotionGuide",
    "deleteLayer",
    "duplicateLayers",
    "reorderLayer",
    "setParentLayer",
    "insertFrames",
    "insertKeyframe",
    "insertBlankKeyframe",
    "removeFrames",
    "clearKeyframes",
    "clearFrames",
    "convertToKeyframes",
    "convertToBlankKeyframes",
    "reverseFrames",
    "createMotionTween",
    "createMotionObject",
    "copyFrames",
    "cutFrames",
    "pasteFrames",
    "copyLayers",
    "renameItem",
    "deleteItem",
    "moveToFolder",
];

/// Methods that leave the selection (so a floating shape merges back first): new
/// selections, drawing, and timeline, library and text changes.
const DESELECTS: &[&str] = &[
    "editItem",
    "enterEditMode",
    "exitEditMode",
    "clipPaste",
    "selectNone",
    "selectAll",
    "setSelection",
    "addNewRectangle",
    "addNewOval",
    "addNewLine",
    "addNewText",
    "addNewPrimitiveRectangle",
    "addNewPrimitiveOval",
    "makePath",
    "insertFrames",
    "insertKeyframe",
    "insertBlankKeyframe",
    "removeFrames",
    "clearKeyframes",
    "clearFrames",
    "convertToKeyframes",
    "convertToBlankKeyframes",
    "reverseFrames",
    "createMotionTween",
    "setFrameProperty",
    "copyFrames",
    "cutFrames",
    "pasteFrames",
    "setCurrentFrame",
    "setCurrentLayer",
    "setSelectedLayers",
    "addNewLayer",
    "deleteLayer",
    "duplicateLayers",
    "reorderLayer",
    "setLayerProperty",
    "addItemToDocument",
    "setTextAttr",
    "setTextString",
];

/// Selected elements grouped by keyframe, in selection order.
fn by_frame(sel: &[ElementPath]) -> Vec<(FramePath, Vec<usize>)> {
    let mut out: Vec<(FramePath, Vec<usize>)> = Vec::new();
    for p in sel {
        let f = frame_of(p);
        match out.iter_mut().find(|(g, _)| *g == f) {
            // A group's member: its place among them.
            Some((_, w)) => w.extend(p.element.last()),
            None => out.push((f, p.element.last().copied().into_iter().collect())),
        }
    }
    out
}

pub(super) fn frame_of(p: &ElementPath) -> FramePath {
    p.frame()
}

/// The keyframe of layer `layer` at frame `frame`.
fn keyframe_at(doc: &Document, tl: &TimelineRef, layer: usize, frame: u32) -> Option<FramePath> {
    let l = layer_list(doc, tl).into_iter().nth(layer)?;
    let keyframe = l.frames.iter().flat_map(List::iter).position(|f| {
        let i = f.index.unwrap_or(0);
        i <= frame && frame < i + f.duration()
    })?;
    Some(FramePath {
        timeline: tl.clone(),
        layer,
        keyframe,
        group: Vec::new(),
    })
}

/// The list drawing and pasting go into on layer `layer` at frame `frame`: its keyframe's, or the
/// members of the group being edited there.
pub(super) fn target_at(
    st: &DocState,
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
) -> Option<FramePath> {
    let mut f = keyframe_at(doc, tl, layer, frame)?;
    if let Some(g) = &st.group
        && g.frame.timeline == f.timeline
        && g.frame.layer == f.layer
        && g.frame.keyframe == f.keyframe
    {
        f.group = g.frame.group.clone();
    }
    Some(f)
}

/// Whether things on layer `layer` can be selected, and others put there: it is neither locked nor
/// hidden.
fn editable_layer(doc: &Document, tl: &TimelineRef, layer: usize) -> bool {
    layer_list(doc, tl)
        .get(layer)
        .is_none_or(|l| l.locked != Some(true) && l.visible != Some(false))
}

/// The frame a script draws on; an error on a locked or hidden layer (there legacy 5.5 ends the
/// script, past catching) and on a motion tween's span, as legacy 5.5's.
fn drawing_at(
    st: &DocState,
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
) -> Result<FramePath, String> {
    let f = target_at(st, doc, tl, layer, st.frame).ok_or("no frame to draw on")?;
    if !editable_layer(doc, tl, layer) {
        return Err("The current layer is locked or hidden.".into());
    }
    if let Some(why) = ide_command::ik_follow::no_drawing(doc, &f) {
        return Err(why);
    }
    match ide_command::motion::no_drawing(doc, &f) {
        Some(why) => Err(why),
        None => Ok(f),
    }
}

/// Whether layer `layer` takes part in selections: any layer, or in group-editing mode only
/// the group's.
pub(super) fn selectable_layer(st: &DocState, layer: usize) -> bool {
    st.group.as_ref().is_none_or(|g| g.frame.layer == layer)
}

/// Leaves group-editing mode: a drawing object opened is closed back into one (kept a group when it
/// holds more than shapes), and the outermost group entered is selected, as legacy 5.5's
/// `exitEditMode` leaves it.
pub(super) fn leave_group(doc: &mut Document, st: &mut DocState) -> Result<(), String> {
    let Some(g) = st.group.take() else {
        return Ok(());
    };
    let Some((&index, outer)) = g.frame.group.split_last() else {
        return Ok(());
    };
    let frame = FramePath {
        group: outer.to_vec(),
        ..g.frame.clone()
    };
    if g.drawing && ide_command::drawing_edit::closes(doc, &frame, index) {
        let c = ide_command::drawing_edit::close(doc, &frame, index).map_err(err)?;
        apply(doc, &c)?;
    }
    st.part = None;
    st.selection = vec![ElementPath {
        timeline: g.frame.timeline.clone(),
        layer: g.frame.layer,
        keyframe: g.frame.keyframe,
        element: vec![g.frame.group[0]],
    }];
    Ok(())
}

/// A JSFL colour ("#RRGGBB", "#RRGGBBAA" or a number) as `#RRGGBB` and alpha.
fn color_of(c: &Value) -> (String, f64) {
    match c {
        Value::String(s) => {
            let h = s.trim_start_matches('#');
            let alpha = (h.len() == 8)
                .then(|| u8::from_str_radix(&h[6..8], 16).ok())
                .flatten()
                .map_or(1.0, |a| f64::from(a) / 255.0);
            (format!("#{}", h[..h.len().min(6)].to_uppercase()), alpha)
        }
        Value::Number(n) => (format!("#{:06X}", n.as_u64().unwrap_or(0) & 0xFF_FFFF), 1.0),
        _ => ("#000000".into(), 1.0),
    }
}

/// A JSFL fill object (`{style, color, colorArray, posArray}`) as a paint; `None` for
/// "noFill".
fn paint_of(v: &Value) -> Option<Paint> {
    match v["style"].as_str().unwrap_or("solid") {
        "noFill" => None,
        s @ ("linearGradient" | "radialGradient") => {
            let colors = v["colorArray"].as_array().cloned().unwrap_or_default();
            let pos = v["posArray"].as_array().cloned().unwrap_or_default();
            let stops = colors
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let (rgb, a) = color_of(c);
                    let p = pos.get(i).and_then(Value::as_f64).unwrap_or(0.0) / 255.0;
                    (p, rgb, a)
                })
                .collect();
            let (first, _) = colors.first().map_or(("#000000".into(), 1.0), color_of);
            Some(Paint {
                color: first,
                alpha: 1.0,
                pattern: Some(Pattern::Gradient(GradientPaint {
                    radial: s == "radialGradient",
                    stops,
                    flow: ide_geom::xfl::Flow::from_jsfl(v["overflow"].as_str().unwrap_or("")),
                    linear_rgb: v["linearRGB"].as_bool().unwrap_or(false),
                })),
            })
        }
        _ => {
            let (rgb, alpha) = color_of(&v["color"]);
            Some(Paint {
                color: rgb,
                alpha,
                pattern: None,
            })
        }
    }
}

/// A stroke's `color` with the paint `p`: a gradient's is its first stop.
fn paint_color(p: &Paint) -> Value {
    let f = fill_json(Some(p));
    match &f["colorArray"][0] {
        Value::Null => f["color"].clone(),
        first => first.clone(),
    }
}

const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn matrix_json(m: [f64; 6]) -> Value {
    json!({"a": m[0], "b": m[1], "c": m[2], "d": m[3], "tx": m[4], "ty": m[5]})
}

/// A script's `fill.matrix` as legacy 5.5 keeps it: a b c d in 16.16 fixed point (truncated: 0.05
/// is 0.04998779296875), tx ty to the twip. `None` without a matrix.
fn matrix_of(v: &Value) -> Option<[f64; 6]> {
    let m = v.get("matrix").filter(|m| m.is_object())?;
    let n = |k: &str, d: f64| m[k].as_f64().unwrap_or(d);
    let fixed = |x: f64| (x * 65536.0).trunc() / 65536.0;
    let twip = |x: f64| (x * 20.0).round() / 20.0;
    Some([
        fixed(n("a", 1.0)),
        fixed(n("b", 0.0)),
        fixed(n("c", 0.0)),
        fixed(n("d", 1.0)),
        twip(n("tx", 0.0)),
        twip(n("ty", 0.0)),
    ])
}

/// A fill object's keys in legacy 5.5's order: color, style, matrix, then the rest.
fn fill_order(f: Value) -> Value {
    let Value::Object(o) = f else { return f };
    let mut out = serde_json::Map::new();
    for k in ["color", "style", "matrix"] {
        if let Some(v) = o.get(k) {
            out.insert(k.into(), v.clone());
        }
    }
    for (k, v) in o {
        if !out.contains_key(&k) {
            out.insert(k, v);
        }
    }
    Value::Object(out)
}

/// A paint as a JSFL fill object.
fn fill_json(p: Option<&Paint>) -> Value {
    let hex = |c: &str, a: f64| {
        if a < 1.0 {
            format!("{}{:02x}", c.to_lowercase(), (a * 255.0).round() as u8)
        } else {
            c.to_lowercase()
        }
    };
    match p {
        None => json!({ "style": "noFill", "color": "#000000" }),
        Some(Paint {
            pattern: Some(Pattern::Gradient(g)),
            ..
        }) => json!({
            "style": if g.radial { "radialGradient" } else { "linearGradient" },
            "colorArray": g.stops.iter().map(|s| hex(&s.1, s.2)).collect::<Vec<_>>(),
            "posArray": g.stops.iter().map(|s| (s.0 * 255.0).round()).collect::<Vec<_>>(),
            "linearRGB": g.linear_rgb,
            "overflow": g.flow.jsfl(),
        }),
        // A bitmap fill: the library bitmap and whether it is clipped.
        Some(Paint {
            pattern: Some(Pattern::Bitmap(b)),
            ..
        }) => json!({
            "style": "bitmap",
            "bitmapPath": b.path,
            "bitmapIsClipped": b.clipped,
        }),
        Some(p) => json!({ "style": "solid", "color": hex(&p.color, p.alpha) }),
    }
}

/// Where a timeline method leaves the playhead, as legacy 5.5 does through JSFL (the `currentFrame`
/// it saves; draw.jsfl's tf_/tg_/tc_ scenarios): on the last frame inserted, on a new keyframe, on
/// the first frame of Clear Keyframes, on the last frame of the other ranges (if they start on the
/// timeline), on the first frame of a paste or a frame selection (within the frames there were).
/// Scripts and layer methods leave it.
fn playhead(doc: &Document, st: &DocState, op: &str, a: &Args) -> Option<u32> {
    let tl = &st.timeline;
    let count = frames::frame_count(doc, tl).max(1);
    let last = count - 1;
    let ranged = |i: usize| a.get(i).is_some();
    match op {
        "insertFrames" => Some(a.u32_or(2, st.frame) + a.u32_or(0, 1).max(1) - 1),
        "insertKeyframe" | "insertBlankKeyframe" => {
            let f = a.u32_or(0, st.frame);
            let on_key = layer_list(doc, tl).get(st.layer).is_some_and(|l| {
                l.frames
                    .iter()
                    .flat_map(List::iter)
                    .any(|k| k.index.unwrap_or(0) == f)
            });
            Some(if on_key { f + 1 } else { f })
        }
        "clearKeyframes" => Some(a.range(0, st.frame).0).filter(|&f| f < count),
        "removeFrames"
        | "clearFrames"
        | "convertToKeyframes"
        | "convertToBlankKeyframes"
        | "reverseFrames"
        | "createMotionTween" => {
            let (f, t) = a.range(0, st.frame);
            (f < count).then_some(t - 1)
        }
        "copyFrames" | "cutFrames" if ranged(0) => {
            let (f, t) = a.range(0, st.frame);
            (f < count).then_some(t - 1)
        }
        // An assignment (`frame.name = …`, a fifth argument) leaves the playhead.
        "setFrameProperty" if ranged(2) && a.get(4).is_none() => {
            let (f, t) = a.range(2, st.frame);
            (f < count).then_some(t - 1)
        }
        "pasteFrames" if ranged(0) => {
            let at = a.u32_or(0, st.frame);
            Some(if ranged(1) {
                a.u32_or(1, at + 1).max(at + 1) - 1
            } else {
                at.min(last)
            })
        }
        "setSelectedFrames" => {
            let start = match a.get(0) {
                Some(Value::Array(l)) => l.get(1).and_then(Value::as_f64).unwrap_or(0.0) as u32,
                _ => a.u32_or(0, st.frame),
            };
            Some(start.min(last))
        }
        _ => None,
    }
}

/// Saves the playhead where the script is (an edit keyed in a motion tween leaves it there,
/// mt_move).
fn playhead_to(doc: &mut Document, st: &DocState) -> Result<(), String> {
    let now = doc
        .timeline(&st.timeline)
        .map(|t| t.current_frame.unwrap_or(0));
    if now.is_some_and(|n| n != st.frame) {
        apply(
            doc,
            &Command::SetCurrentFrame {
                timeline: st.timeline.clone(),
                frame: Some(st.frame),
            },
        )?;
    }
    Ok(())
}

/// Runs one editing request. Returns the method's JSFL return value.
///
/// A fault of ours in it is an error of the script's, not the end of the program.
pub fn edit(
    doc: &mut Document,
    st: &mut DocState,
    req: &Value,
    env: &mut Env,
) -> Result<Value, String> {
    let run = std::panic::AssertUnwindSafe(|| edit_following(doc, st, req, env));
    std::panic::catch_unwind(run).unwrap_or_else(|_| {
        st.selection.clear();
        st.part = None;
        Err(format!(
            "{}: an internal error",
            req["op"].as_str().unwrap_or("")
        ))
    })
}

/// [`edit_request`], the selection then kept on what was selected when the call moved layers or
/// changed the shape a selected part is of.
fn edit_following(
    doc: &mut Document,
    st: &mut DocState,
    req: &Value,
    env: &mut Env,
) -> Result<Value, String> {
    let op = req["op"].as_str().unwrap_or("");
    let here = req["symbol"].as_str().is_none();
    let layers = (here
        && matches!(
            op,
            "addNewLayer"
                | "addMotionGuide"
                | "cutLayers"
                | "deleteLayer"
                | "duplicateLayers"
                | "pasteLayers"
                | "reorderLayer"
                | "setParentLayer"
        )
        && (!st.selection.is_empty() || st.part.is_some()))
    .then(|| (st.timeline.clone(), layer_contents(doc, &st.timeline)));
    let part = (st.part.clone()).filter(|_| {
        here && matches!(
            op,
            "smoothSelection"
                | "straightenSelection"
                | "advancedSmoothSelection"
                | "advancedStraightenSelection"
                | "optimizeCurves"
                | "expandFill"
                | "softenFillEdges"
                | "convertLinesToFills"
        )
    });
    // Whether all of its shape is selected.
    let whole = part.as_ref().is_some_and(|(f, p)| {
        ide_command::merge_map(doc, f)
            .is_some_and(|m| ide_geom::select::staying(&m, &[p]).is_empty())
    });
    let r = edit_request(doc, st, req, env)?;
    if let Some((tl, was)) = layers.filter(|(tl, _)| *tl == st.timeline) {
        let now = layer_contents(doc, &tl);
        st.selection
            .retain_mut(|p| match followed(&was, &now, p.layer) {
                Some(l) => {
                    p.layer = l;
                    true
                }
                None => false,
            });
        if let Some((mut f, p)) = st.part.take()
            && let Some(l) = followed(&was, &now, f.layer)
        {
            f.layer = l;
            st.part = Some((f, p));
        }
    }
    // The part's edges are other ones now: all of the shape again, or nothing.
    if let Some((f, p)) = part
        && st.part.as_ref().is_some_and(|now| *now == (f.clone(), p))
    {
        st.part = ide_command::merge_map(doc, &f)
            .filter(|_| whole)
            .and_then(|m| ide_geom::select::reselect(&m, &m))
            .map(|p| (f, p));
    }
    Ok(r)
}

/// The layers of a timeline by what is in them, to know them again after they moved.
fn layer_contents(doc: &Document, tl: &TimelineRef) -> Vec<Layer> {
    layer_list(doc, tl)
        .into_iter()
        .map(|l| Layer {
            name: l.name.clone(),
            frames: l.frames.clone(),
            ..Default::default()
        })
        .collect()
}

/// Where layer `i` of `was` is in `now` (`None`: it is gone). Of several alike, the one as far
/// from the bottom: new layers go above.
fn followed(was: &[Layer], now: &[Layer], i: usize) -> Option<usize> {
    let l = was.get(i)?;
    let below = was[i + 1..].iter().filter(|x| *x == l).count();
    (now.iter().enumerate().rev())
        .filter(|(_, x)| *x == l)
        .nth(below)
        .map(|(k, _)| k)
}

fn edit_request(
    doc: &mut Document,
    st: &mut DocState,
    req: &Value,
    env: &mut Env,
) -> Result<Value, String> {
    let op = req["op"].as_str().unwrap_or("");
    let raw = req["args"].as_array().map_or(&[][..], Vec::as_slice);
    let raw = values::checked(op, raw)?;
    let mut given = req.clone();
    given["args"] = Value::Array(raw.clone());
    let req = &given;
    let to = playhead(doc, st, op, &Args(&raw));
    if DESELECTS.contains(&op) || op == "mouseClick" || op == "mouseDblClk" {
        drop_floating(doc, st)?;
    }
    if st.group.is_some() && LEAVE_GROUP.contains(&op) {
        leave_group(doc, st)?;
    }
    // An op on another symbol's timeline (an element or frame of
    // `library.items[i].timeline`): run as if that symbol were edited, the editing state
    // put back after.
    if let Some(name) = req["symbol"].as_str() {
        let t = TimelineRef::Symbol(name.to_owned());
        if doc.timeline(&t).is_none() {
            return Err(format!("no symbol {name}"));
        }
        let saved = st.clone();
        st.layer = current_layer(doc, &t);
        st.timeline = t;
        st.frame = 0;
        st.selection.clear();
        st.frame_selection.clear();
        st.part = None;
        let r = edit_op(doc, st, req, env);
        *st = DocState {
            clip: std::mem::take(&mut st.clip),
            clip_doc: std::mem::take(&mut st.clip_doc),
            layer_clip: std::mem::take(&mut st.layer_clip),
            layer_clip_doc: std::mem::take(&mut st.layer_clip_doc),
            library_selection: std::mem::take(&mut st.library_selection),
            kept_linkage: std::mem::take(&mut st.kept_linkage),
            ..saved
        };
        return r;
    }
    let r = edit_op(doc, st, req, env)?;
    // Locked elements can't stay selected (element.locked = true deselects it in legacy 5.5).
    if matches!(op, "setElementProp" | "setElementProperty")
        && raw.iter().any(|v| v.as_str() == Some("locked"))
    {
        st.selection
            .retain(|p| !ide_command::element(doc, p).is_some_and(PageElement::is_locked));
    }
    if let Some(f) = to {
        st.frame = f;
        let now = doc
            .timeline(&st.timeline)
            .map(|t| t.current_frame.unwrap_or(0));
        if now.is_some_and(|n| n != f) {
            apply(
                doc,
                &Command::SetCurrentFrame {
                    timeline: st.timeline.clone(),
                    frame: Some(f),
                },
            )?;
        }
    }
    Ok(r)
}

/// One call of a script: the operation, its arguments, and the timeline and layer it is on.
struct Call<'a> {
    op: &'a str,
    raw: &'a [Value],
    args: Args<'a>,
    timeline: TimelineRef,
    /// The current layer, and how many there are.
    layer: usize,
    layers: usize,
    object_drawing: bool,
}

fn edit_op(
    doc: &mut Document,
    st: &mut DocState,
    req: &Value,
    env: &mut Env,
) -> Result<Value, String> {
    let raw = req["args"].as_array().map_or(&[][..], Vec::as_slice);
    let timeline = st.timeline.clone();
    let layers = layer_list(doc, &timeline).len();
    let call = Call {
        op: req["op"].as_str().unwrap_or(""),
        raw,
        args: Args(raw),
        layer: st.layer.min(layers.saturating_sub(1)),
        timeline,
        layers,
        object_drawing: req["objectDrawing"].as_bool().unwrap_or(false),
    };
    // Each knows its own operations; none is in two of them.
    for op in [
        frame_ops::op,
        layer_ops::op,
        library_ops::op,
        document_ops::op,
        selection_ops::op,
        draw_ops::op,
        shape_ops::op,
        place_ops::op,
        element_ops::op,
    ] {
        if let Some(v) = op(doc, st, &call, env)? {
            return Ok(v);
        }
    }
    let Call {
        op,
        args,
        layer,
        timeline,
        ..
    } = &call;
    ext::op(doc, st, op, args, *layer, timeline, env)
}

mod document_ops;
mod draw_ops;
mod element_ops;
mod frame_ops;
mod layer_ops;
mod library_ops;
mod place_ops;
mod selection_ops;
mod shape_ops;
mod values;

#[path = "edit_doc.rs"]
mod docm;
#[path = "edit_ext.rs"]
mod ext;
pub(crate) use ext::strings_uri;

/// A 3D property of movie clip instances set from JSFL (`rotationX`…, `z`,
/// `centerPoint3DX`…), as the Transform and Properties panels set them; `None` for other
/// names.
fn three_d_prop(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    name: &str,
    v: Option<&Value>,
) -> Result<Option<Command>, String> {
    use ide_command::three_d as td;
    let axis = match name {
        "rotationX" | "centerPoint3DX" => 0,
        "rotationY" | "centerPoint3DY" => 1,
        "rotationZ" | "centerPoint3DZ" | "z" => 2,
        _ => return Ok(None),
    };
    let n = v
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("{name}: not a number"))?;
    let mut to = [None; 3];
    to[axis] = Some(n);
    let paths: Vec<ElementPath> = paths
        .iter()
        .filter(|p| ide_command::element(doc, p).is_some_and(td::capable))
        .cloned()
        .collect();
    if paths.is_empty() {
        return Err(format!(
            "{name}: only movie clip instances have 3D properties"
        ));
    }
    let c = match name {
        "z" => td::set_position(doc, &paths, frame, to),
        n if n.starts_with("rotation") => td::set_angles(doc, &paths, frame, to),
        _ => td::set_centre(doc, &paths, frame, to),
    }
    .map_err(err)?;
    Ok(Some(c))
}

/// A JSFL value as a filter property value.
fn filter_value(v: &Value) -> ide_command::filters::Value {
    use ide_command::filters::Value as V;
    match v {
        Value::Bool(b) => V::Bool(*b),
        Value::Number(n) => V::Num(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => V::Str(s.clone()),
        // A gradient (SplashCraft's): colours "#rrggbb" or "#rrggbbaa", ratios 0 to 255.
        Value::Array(l) => V::Gradient(
            (l.iter())
                .filter_map(|e| {
                    let c = e["color"].as_str()?.trim_start_matches('#');
                    let rgb = u32::from_str_radix(c.get(..6)?, 16).ok()?;
                    let a = match c.get(6..8) {
                        Some(a) => f64::from(u8::from_str_radix(a, 16).ok()?) / 255.0,
                        None => 1.0,
                    };
                    Some((rgb, a, e["ratio"].as_f64()?.clamp(0.0, 255.0) / 255.0))
                })
                .collect(),
        ),
        _ => V::Str(String::new()),
    }
}

/// The properties a filter object of each kind has (besides `name` and `enabled`).
fn filter_props(element: &str) -> &'static [&'static str] {
    match element {
        "DropShadowFilter" => &[
            "angle",
            "blurX",
            "blurY",
            "color",
            "distance",
            "hideObject",
            "inner",
            "knockout",
            "quality",
            "strength",
        ],
        "BlurFilter" => &["blurX", "blurY", "quality"],
        "GlowFilter" => &[
            "blurX", "blurY", "color", "inner", "knockout", "quality", "strength",
        ],
        "BevelFilter" => &[
            "angle",
            "blurX",
            "blurY",
            "distance",
            "highlightColor",
            "knockout",
            "quality",
            "shadowColor",
            "strength",
            "type",
        ],
        "GradientGlowFilter" | "GradientBevelFilter" => &[
            "angle", "blurX", "blurY", "distance", "knockout", "quality", "strength", "type",
        ],
        "AdjustColorFilter" => &["brightness", "contrast", "hue", "saturation"],
        _ => &[],
    }
}

/// A filter as JSFL's Filter object (`getFilters`): strength as a percent, quality as
/// low/medium/high, colours as `#rrggbb` with alpha appended when not opaque.
fn filter_json(f: &ide_model::style::Filter) -> Value {
    let color = |c: &Option<String>, a: Option<f64>, d: &str| {
        let mut s = c.as_deref().unwrap_or(d).to_lowercase();
        if let Some(a) = a.filter(|a| *a != 1.0) {
            s.push_str(&format!(
                "{:02x}",
                (a * 255.0).round().clamp(0.0, 255.0) as u8
            ));
        }
        s
    };
    // (Between a tween's keys 25 may be 24.99999999999992.)
    let num = |v: f64| json!((v * 1e6).round() / 1e6);
    let glow = f.kind == "GlowFilter";
    let mut o = serde_json::Map::new();
    o.insert(
        "name".into(),
        json!(ide_command::filters::jsfl_of(&f.kind).unwrap_or(&f.kind)),
    );
    o.insert("enabled".into(), json!(f.is_enabled.unwrap_or(true)));
    for p in filter_props(&f.kind) {
        let v = match *p {
            // (Saved as radians are, 400 is 399.99999.)
            "angle" => json!((f.angle.unwrap_or(45.0) * 1e4).round() / 1e4),
            "blurX" => num(f.blur_x.unwrap_or(5.0)),
            "blurY" => num(f.blur_y.unwrap_or(5.0)),
            "distance" => num(f.distance.unwrap_or(5.0)),
            "color" => json!(color(
                &f.color,
                f.alpha,
                if glow { "#FF0000" } else { "#000000" }
            )),
            "highlightColor" => json!(color(&f.highlight_color, f.highlight_alpha, "#FFFFFF")),
            "shadowColor" => json!(color(&f.shadow_color, f.shadow_alpha, "#000000")),
            "hideObject" => json!(f.hide_object.unwrap_or(false)),
            "inner" => json!(f.inner.unwrap_or(false)),
            "knockout" => json!(f.knockout.unwrap_or(false)),
            "quality" => json!(match f.quality.unwrap_or(1) {
                3 => "high",
                2 => "medium",
                _ => "low",
            }),
            "strength" => json!((f.strength.unwrap_or(1.0) * 100.0).round()),
            "type" => json!(f.filter_type.as_deref().unwrap_or("inner")),
            "brightness" => num(f.brightness.unwrap_or(0.0)),
            "contrast" => num(f.contrast.unwrap_or(0.0)),
            "hue" => num(f.hue.unwrap_or(0.0)),
            "saturation" => num(f.saturation.unwrap_or(0.0)),
            _ => continue,
        };
        o.insert((*p).into(), v);
    }
    if filter_props(&f.kind).contains(&"type") && f.kind != "BevelFilter" {
        let g = ide_command::filters::gradient_entries(f);
        o.insert("gradient".into(), gradient_json(&g));
    }
    Value::Object(o)
}

/// A gradient as scripts have it: `{color: "#rrggbb[aa]", ratio: 0 to 255}`.
fn gradient_json(g: &[(u32, f64, f64)]) -> Value {
    g.iter()
        .map(|(c, a, r)| {
            let mut color = format!("#{c:06x}");
            if *a < 1.0 {
                color.push_str(&format!("{:02x}", (a * 255.0).round() as u8));
            }
            json!({"color": color, "ratio": (r * 255.0).round()})
        })
        .collect()
}

/// A filter written in a script, for `setFilters`.
pub fn filter_source(f: &ide_model::style::Filter) -> String {
    let mut v = filter_json(f);
    if let (Some(s), Some(x)) = (f.strength, v.get_mut("strength")) {
        // (`getFilters` rounds it.)
        *x = json!(ide_command::filters::sig15(s * 100.0));
    }
    v.to_string()
}

/// A gradient's colours, for `setFilterProperty("gradient", …)`.
pub fn gradient_source(g: &[(u32, f64, f64)]) -> String {
    gradient_json(g).to_string()
}

/// `setFilters`' array of Filter objects as filters: each object's properties applied to a new
/// filter of its kind (unknown properties, such as gradient colour arrays, are ignored, as in
/// legacy 5.5).
fn filters_from_json(v: &Value) -> Result<Vec<ide_model::style::Filter>, String> {
    let Some(list) = v.as_array() else {
        return Err("setFilters needs an array of filters".into());
    };
    let mut out = Vec::new();
    for o in list {
        let name = o["name"].as_str().unwrap_or_default();
        let kind = ide_command::filters::element_of(name)
            .ok_or_else(|| format!("setFilters: unknown filter {name}"))?;
        let mut f = ide_command::filters::new_filter(kind);
        for p in filter_props(kind)
            .iter()
            .copied()
            .chain(["gradient", "enabled"])
        {
            if let Some(x) = o.get(p).filter(|x| !x.is_null()) {
                let _ = ide_command::filters::set_property(&mut f, p, &filter_value(x));
            }
        }
        out.push(f);
    }
    Ok(out)
}

fn lib_exists(doc: &Document, name: &str) -> bool {
    doc.dom
        .symbols
        .iter()
        .flat_map(List::iter)
        .any(|i| i.href.as_deref().map(|h| h.trim_end_matches(".xml")) == Some(name))
        || doc
            .dom
            .folders
            .iter()
            .flat_map(List::iter)
            .any(|f| f.name.as_deref() == Some(name))
        || doc
            .dom
            .media
            .iter()
            .chain(&doc.dom.fonts)
            .flat_map(List::iter)
            .any(|m| m.name.as_deref() == Some(name))
}

/// Seconds since 1970, for symbols a tween makes.
fn now() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
