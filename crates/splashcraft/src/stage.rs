//! The stage view: the current frame drawn by `ide-render` on the pasteboard, with zoom and
//! scrolling.

use crate::modal::{DialogButton as _, ShowModal as _};
use egui::{Color32, Rect, Sense, TextureHandle, TextureOptions, Vec2, pos2};
use ide_command::ElementPath;
use ide_render::{TimelineRef, View};

use crate::session::Session;
use crate::theme::Palette;

/// Zoom levels of the edit bar's menu and of Zoom In/Out.
/// The stage's magnification limits (legacy 5.5: 2000%, and 8% stored as 5/64).
pub const MIN_ZOOM: f64 = 0.078125;
pub const MAX_ZOOM: f64 = 20.0;

/// The edit bar's zoom list's percentages (legacy 5.5's).
pub const ZOOMS: &[f64] = &[0.25, 0.5, 1.0, 2.0, 4.0, 8.0];

/// What the cached texture shows; it is redrawn when any of this changes.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    timeline: TimelineRef,
    frame: u32,
    size: [usize; 2],
    zoom: f64,
    scroll: (f64, f64),
    revision: u64,
    /// The in-place matrix (editing a symbol in place draws its parent dimmed underneath).
    place: Option<[f64; 6]>,
    /// The selection drawn moved by a drag in progress.
    moving: Option<ide_render::Moving>,
    /// A button shown at another state (Enable Simple Buttons).
    button: Option<(ide_render::ElementRef, u32)>,
    /// The group being edited (the rest drawn faded).
    group: Option<ide_render::GroupEdit>,
    /// Onion skin frames drawn under the current one.
    onion: Option<ide_render::Onion>,
    /// How many compiled clip previews are made (a new one is drawn when it arrives).
    previews: usize,
    /// Changes to the FLVPlayback videos shown (`flv_stage`).
    videos: u64,
    /// View ▸ Preview Mode.
    preview: crate::session::PreviewMode,
}

/// The Rectangle Settings or Oval Settings dialog (Alt / Option-click with the Rectangle or Oval
/// tool, as legacy 5.5 3 user guide describes it, ch. 6 "Draw ovals and rectangles"): a shape of a
/// given size where the stage was clicked.
#[derive(Debug, Clone, Copy)]
struct ShapeDialog {
    oval: bool,
    /// From the Rectangle or Oval Primitive tool: OK draws a primitive.
    primitive: bool,
    /// Where the stage was clicked (the edited timeline's pixels).
    at: (f64, f64),
    width: f64,
    height: f64,
    radius: f64,
    center: bool,
}

/// A pose drag under way: the instance, the grabbed point, the shape's node, and Shift.
type IkDrag = (ide_render::ElementRef, (f64, f64), Option<String>, bool);

/// An outline being dragged: which, where the pointer went down and where it is.
type OutlineDrag = (usize, (f64, f64), (f64, f64));

#[derive(Default)]
pub struct StageView {
    /// The open Rectangle / Oval Settings dialog.
    shape_dialog: Option<ShapeDialog>,
    /// Its last size and "from center", for the next time it opens.
    shape_dialog_last: Option<(f64, f64, bool)>,
    texture: Option<(TextureHandle, Key)>,
    /// The stage image last drawn (ARGB, device pixels) and its size, for the Info panel.
    pixels: (Vec<u32>, [usize; 2]),
    /// The Info panel's pointer readout: where the pointer is over the stage (the edited
    /// timeline's pixels) and the colour drawn there (ARGB).
    pub pointer: Option<((f64, f64), Option<ide_render::Rgba>)>,
    /// The centre of the stage area in view (the edited timeline's pixels), for Paste in
    /// Center.
    pub visible_center: Option<(f64, f64)>,
    /// The stage area on the screen (points), and its points as the edited timeline's pixels.
    shown: Option<(egui::Rect, [f64; 6])>,
    /// While dragging the selection: how far it has moved (stage pixels), snapped.
    drag: Option<(f64, f64)>,
    /// Enable Simple Buttons: the button the pointer pressed, until it lets go.
    button_press: Option<ide_render::ElementRef>,
    /// The extensible tools (Tools folder scripts), the app's for as long as it runs.
    pub ext_tools: Vec<crate::ext_tools::ExtTool>,
    /// A file dragged from the Files panel and dropped on the stage, and where (the edited
    /// timeline's pixels); the app imports it.
    pub file_drop: Option<(std::path::PathBuf, (f64, f64))>,
    /// An item dragged from another document's library, dropped at this stage point.
    pub lib_drop: Option<(crate::extlib::LibDrag, (f64, f64))>,
    /// The selection was dragged onto the Library's list: the app opens Convert to Symbol (legacy
    /// 5.5); the selection stays where it was.
    pub to_library: bool,
    /// The Zoom tool's rectangle being dragged (screen points).
    pub zoom_marquee: Option<(egui::Pos2, egui::Pos2)>,
    /// A Selection-tool reshape being dragged: the merge shape, what was grabbed, where the
    /// drag began and where it is (stage pixels), and whether it makes a new corner (Option).
    reshape: Option<Reshape>,
    /// The tool last frame (to activate and deactivate extensible tools).
    last_tool: Option<crate::session::Tool>,
    /// An extensible tool's pointer: pressed, and where it was last reported.
    ext_down: bool,
    ext_at: Option<(f64, f64)>,
    /// While dragging the selection: where it was grabbed and how far the pointer has gone.
    grab: ((f64, f64), (f64, f64)),
    /// The point a dragged part is held by that snaps: a corner of its, or its middle.
    part_held: Option<(f64, f64)>,
    /// What points snap to during the current drag (View ▸ Snapping).
    snapper: Option<ide_command::snap::Snapper>,
    /// The last point that snapped to something (drawn as a ring), while dragging.
    snapped: Option<(f64, f64)>,
    /// Snap Align while dragging the selection: the other objects and the selection's
    /// bounds when the drag began (pixels).
    aligner: Option<(ide_command::snap::SnapAlign, [f64; 4])>,
    /// The alignment guides showing (dashed), while dragging.
    align_guides: Vec<ide_command::snap::AlignGuide>,
    /// A primitive's handle being dragged with the Selection tool: the primitive, the
    /// handle, and where the pointer is (the edited timeline's pixels).
    prim_drag: Option<(
        ide_render::ElementRef,
        ide_command::primitive::Handle,
        (f64, f64),
    )>,
    /// While dragging a Free Transform handle.
    transform: Option<TransformDrag>,
    /// A Distort drag (Free Transform's Distort option): the box's corners when it started
    /// (stage pixels; top left, top right, bottom right, bottom left), the handle (0 to 7,
    /// corners even, sides odd, clockwise from the top left), where it started and where
    /// the pointer is.
    distort_drag: Option<DistortDrag>,
    /// Shift held during that drag: a corner tapers.
    distort_taper: bool,
    /// Free Transform ▸ Envelope on the selected shape.
    envelope: Option<EnvelopeEdit>,
    /// A ruler guide being dragged: vertical or not, which existing guide (`None`: a new one
    /// from a ruler), and where it is (the edited timeline's pixels).
    guide_drag: Option<(bool, Option<usize>, f64)>,
    /// What the rulers mark: the left, top, right and bottom of what was last moved, drawn or
    /// marqueed (stage pixels), kept until the next press.
    ruler_marks: Option<[f64; 4]>,
    /// A 9-slice guide being dragged in symbol-editing mode: which (0 left, 1 top, 2 right,
    /// 3 bottom) and where it is (the symbol's pixels).
    slice_drag: Option<(usize, f64)>,
    /// While dragging the Free Transform tool's transformation point: the element and
    /// where the point is (stage pixels).
    tp_drag: Option<(Option<ide_render::ElementRef>, (f64, f64))>,
    /// While drawing with Line, Rectangle or Oval: start and current stage points.
    drawing: Option<((f64, f64), (f64, f64))>,
    /// While dragging out a bone (Bone tool): the instance it starts from, where it
    /// starts and where it is (the edited timeline's pixels), and the pointer (screen).
    bone_drag: Option<BoneDrag>,
    /// A Bind tool drag: the shape armature (layer, keyframe), what it started on, and
    /// the pointer (screen) where it started and where it is.
    bind_drag: Option<(
        usize,
        usize,
        crate::session::BindSel,
        egui::Pos2,
        egui::Pos2,
    )>,
    /// A Bind tool marquee: where it started and where the pointer is (screen).
    bind_marquee: Option<(egui::Pos2, egui::Pos2)>,
    /// A pose drag (Selection tool on an armature's instance): the instance and the point
    /// of it grabbed (its own pixels).
    /// A pose drag: the instance, the grabbed point, the shape's node, and Shift (one
    /// joint turning alone).
    ik_drag: Option<IkDrag>,
    /// While drawing freehand (Pencil, Brush, Eraser): the path so far (stage pixels).
    path: Vec<(f64, f64)>,
    /// Shift held as that drag began: `None` until the pointer has moved, then whether it keeps to
    /// a horizontal line (else a vertical one) through the start.
    freehand_shift: Option<Option<bool>>,
    /// The Symmetry Brush handle being dragged (0 centre, 1 axis, 2 second).
    deco_handle: Option<u8>,
    /// A Lasso path built from clicks (Polygon Mode, or Alt-clicks in freehand mode) is
    /// open in `path`: the line to the pointer is drawn and the next click adds to it.
    lasso_open: bool,
    /// The pointer over the stage (stage pixels), for that line.
    lasso_hover: Option<(f64, f64)>,
    /// A Selection-tool marquee being dragged: where it started and where it is (screen).
    marquee: Option<(egui::Pos2, egui::Pos2)>,
    /// While dragging a selected part of a shape: how far it has moved (stage pixels), Snap
    /// Align's shift in.
    part_drag: Option<(f64, f64)>,
    /// The pointer's own movement in that drag.
    part_moved: (f64, f64),
    /// The Pen path being built.
    pen: PenPath,
    /// A Gradient Transform handle being dragged: the handle, the frame when the drag
    /// started, where it started and where the pointer is (stage pixels).
    frame_drag: Option<FrameDrag>,
    /// A 3D Rotation or 3D Translation drag.
    three_d: Option<ThreeDDrag>,
    /// A Subselection drag: what it moves and where the pointer is (stage pixels).
    subsel_drag: Option<(SubselGrab, (f64, f64))>,
    /// Dragging an anchor: where it was pressed and where it was (stage pixels).
    subsel_press: Option<((f64, f64), (f64, f64))>,
    /// A Convert Anchor Point press: the anchor (shape units) and where the pointer is.
    convert_drag: Option<(ide_geom::Pt, (f64, f64))>,
    /// The Subselection tool's drag of a whole outline by a line or curve of it: the edge, and
    /// where the pointer went down and is (stage pixels).
    outline_drag: Option<OutlineDrag>,
    /// A Text tool press on empty stage: where it started and where the pointer is (the
    /// edited timeline's pixels): a click makes a growing field, a drag a fixed-width one.
    text_press: Option<((f64, f64), (f64, f64))>,
    /// Selecting characters with the pointer in the field being edited.
    text_selecting: bool,
    /// A text field's handle being dragged.
    text_sizing: Option<TextSizing>,
    /// A motion path being bent or one of its points or handles dragged.
    path_drag: Option<PathDrag>,
    /// A shape hint being dragged: its key and where it is (stage pixels).
    hint_drag: Option<(u32, (f64, f64))>,
    /// The shape hint a right-click was on, for the hint menu (the app's stage menu).
    pub hint_menu: Option<u32>,
}

/// A drag on a selected motion tween's path (offsets from frame 0's transformation point).
#[derive(Debug, Clone, Copy)]
enum PathDrag {
    /// The Selection tool bending a segment grabbed `u` along it.
    Bend {
        seg: ide_command::motion_path::Segment,
        u: f64,
        from: (f64, f64),
        now: (f64, f64),
    },
    /// The Subselection tool moving a keyframe's point or handle (`mirror`: Alt pulled
    /// both handles out of the point).
    Point {
        t: u32,
        part: ide_command::motion_path::Part,
        mirror: bool,
        anchor: (f64, f64),
        now: (f64, f64),
    },
    /// A path selected on its own dragged: the whole tween moves.
    Move { from: (f64, f64), now: (f64, f64) },
    /// The Free Transform tool's handle `h` (-1, 0 or 1 across and down) on a path selected
    /// on its own: its size from the other side.
    Scale {
        h: (i8, i8),
        from: (f64, f64),
        now: (f64, f64),
    },
    /// The Free Transform tool outside a corner: the path turned about its centre (`shift`: in
    /// steps of 45°).
    Rotate {
        centre: (f64, f64),
        from: (f64, f64),
        now: (f64, f64),
        shift: bool,
    },
    /// The Free Transform tool on an edge between handles (`edge` as a handle: (0, 1) the
    /// bottom): the path skewed along it, the other edge staying (bounds `b` at the start).
    Skew {
        edge: (i8, i8),
        b: (f64, f64, f64, f64),
        from: (f64, f64),
        now: (f64, f64),
    },
}

/// The bounds (x0, y0, x1, y1) of path segments.
fn segs_bounds(segs: &[ide_command::motion_path::Segment]) -> (f64, f64, f64, f64) {
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for g in segs {
        for k in 0..=64 {
            let (x, y) = g.eval(f64::from(k) / 64.0);
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    }
    b
}

/// Bounds (x0, y0, x1, y1) with handle `h`'s sides moved by `d`.
fn scaled_bounds(b: (f64, f64, f64, f64), h: (i8, i8), d: (f64, f64)) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = b;
    match h.0 {
        -1 => x0 = (x0 + d.0).min(x1),
        1 => x1 = (x1 + d.0).max(x0),
        _ => {}
    }
    match h.1 {
        -1 => y0 = (y0 + d.1).min(y1),
        1 => y1 = (y1 + d.1).max(y0),
        _ => {}
    }
    (x0, y0, x1, y1)
}

impl PathDrag {
    /// A rotation or skew: its linear map (a, b, c, d) and the point it is about (offsets
    /// from the start, like the segments).
    fn linear(&self) -> Option<([f64; 4], (f64, f64))> {
        match *self {
            PathDrag::Rotate {
                centre,
                from,
                now,
                shift,
            } => {
                let ang = |p: (f64, f64)| (p.1 - centre.1).atan2(p.0 - centre.0);
                let mut a = ang(now) - ang(from);
                if shift {
                    let q = std::f64::consts::FRAC_PI_4;
                    a = (a / q).round() * q;
                }
                Some(([a.cos(), a.sin(), -a.sin(), a.cos()], centre))
            }
            PathDrag::Skew { edge, b, from, now } => {
                let (x0, y0, x1, y1) = b;
                let (w, h) = (x1 - x0, y1 - y0);
                let d = (now.0 - from.0, now.1 - from.1);
                match edge {
                    (0, 1) if h > 1e-9 => Some(([1.0, 0.0, d.0 / h, 1.0], (0.0, y0))),
                    (0, -1) if h > 1e-9 => Some(([1.0, 0.0, -d.0 / h, 1.0], (0.0, y1))),
                    (1, 0) if w > 1e-9 => Some(([1.0, d.1 / w, 0.0, 1.0], (x0, 0.0))),
                    (-1, 0) if w > 1e-9 => Some(([1.0, -d.1 / w, 0.0, 1.0], (x1, 0.0))),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The path's segments as the drag would leave them.
    fn preview(
        &self,
        segs: &[ide_command::motion_path::Segment],
    ) -> Vec<ide_command::motion_path::Segment> {
        use ide_command::motion_path::Part;
        let mut out = segs.to_vec();
        match *self {
            PathDrag::Rotate { .. } | PathDrag::Skew { .. } => {
                if let Some((l, c)) = self.linear() {
                    for g in out.iter_mut() {
                        for q in g.points.iter_mut() {
                            let (x, y) = (q.0 - c.0, q.1 - c.1);
                            *q = (c.0 + l[0] * x + l[2] * y, c.1 + l[1] * x + l[3] * y);
                        }
                    }
                }
            }
            PathDrag::Move { from, now } => {
                let d = (now.0 - from.0, now.1 - from.1);
                for g in out.iter_mut() {
                    for q in g.points.iter_mut() {
                        *q = (q.0 + d.0, q.1 + d.1);
                    }
                }
            }
            PathDrag::Scale { h, from, now } => {
                let b = segs_bounds(segs);
                let n = scaled_bounds(b, h, (now.0 - from.0, now.1 - from.1));
                let k = |v: f64, a0: f64, a1: f64, b0: f64, b1: f64| {
                    if a1 - a0 > 1e-9 {
                        b0 + (v - a0) * (b1 - b0) / (a1 - a0)
                    } else {
                        v
                    }
                };
                for g in out.iter_mut() {
                    for q in g.points.iter_mut() {
                        *q = (k(q.0, b.0, b.2, n.0, n.2), k(q.1, b.1, b.3, n.1, n.3));
                    }
                }
            }
            PathDrag::Bend { seg, u, from, now } => {
                let u = u.clamp(0.05, 0.95);
                let k = 1.0 / (3.0 * (1.0 - u) * u);
                let by = (now.0 - from.0, now.1 - from.1);
                for g in out
                    .iter_mut()
                    .filter(|g| g.from == seg.from && g.to == seg.to)
                {
                    for i in [1, 2] {
                        g.points[i].0 += by.0 * k;
                        g.points[i].1 += by.1 * k;
                    }
                }
            }
            PathDrag::Point {
                t,
                part,
                mirror,
                anchor,
                now,
            } => {
                let d = (now.0 - anchor.0, now.1 - anchor.1);
                for g in out.iter_mut() {
                    match part {
                        Part::Anchor => {
                            if g.from == t {
                                for i in [0, 1] {
                                    g.points[i] = (g.points[i].0 + d.0, g.points[i].1 + d.1);
                                }
                            }
                            if g.to == t {
                                for i in [2, 3] {
                                    g.points[i] = (g.points[i].0 + d.0, g.points[i].1 + d.1);
                                }
                            }
                        }
                        Part::Next => {
                            if g.from == t {
                                g.points[1] = now;
                            }
                            if mirror && g.to == t {
                                g.points[2] = (2.0 * anchor.0 - now.0, 2.0 * anchor.1 - now.1);
                            }
                        }
                        Part::Previous => {
                            if g.to == t {
                                g.points[2] = now;
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// The edits it makes.
    fn edits(&self) -> Vec<(u32, ide_command::motion_path::Part, (f64, f64))> {
        use ide_command::motion_path::Part;
        match *self {
            PathDrag::Bend { .. }
            | PathDrag::Move { .. }
            | PathDrag::Scale { .. }
            | PathDrag::Rotate { .. }
            | PathDrag::Skew { .. } => Vec::new(),
            PathDrag::Point {
                t,
                part,
                mirror,
                anchor,
                now,
            } => {
                let mut e = vec![(t, part, now)];
                if mirror {
                    e.push((
                        t,
                        Part::Previous,
                        (2.0 * anchor.0 - now.0, 2.0 * anchor.1 - now.1),
                    ));
                }
                e
            }
        }
    }
}

/// A field's matrix.
fn text_matrix(t: &ide_model::Text) -> [f64; 6] {
    t.matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values())
}

/// A field's box in its own coordinates (pixels), with the 2-pixel gutter.
fn text_box(t: &ide_model::Text) -> (f64, f64, f64, f64) {
    let (left, top) = (t.left.unwrap_or(0.0), t.top.unwrap_or(0.0));
    (
        left - 2.0,
        top - 2.0,
        left + t.width.unwrap_or(0.0) + 2.0,
        top + t.height.unwrap_or(0.0) + 2.0,
    )
}

/// Whether a field's handle sizes it both ways (dynamic and input text) rather than only
/// its width (static text).
fn sized_both_ways(t: &ide_model::Text) -> bool {
    ide_command::text::Kind::of(&t.kind) != ide_command::text::Kind::Static
}

/// The handles of a field's box, each with where it is in the field's own coordinates: the corners
/// on static text, the middles of the sides too on dynamic and input text.
fn text_handles(t: &ide_model::Text) -> Vec<((i8, i8), (f64, f64))> {
    let b = text_box(t);
    let mut out = Vec::new();
    for y in [-1i8, 0, 1] {
        for x in [-1i8, 0, 1] {
            if (x, y) == (0, 0) || ((x == 0 || y == 0) && !sized_both_ways(t)) {
                continue;
            }
            let on = |k: i8, lo: f64, hi: f64| lo + (hi - lo) * f64::from(k + 1) / 2.0;
            out.push(((x, y), (on(x, b.0, b.2), on(y, b.1, b.3))));
        }
    }
    out
}

/// The handle that shows, while a field is edited, whether its width is fixed (a white
/// square) or follows the text (a circle): top right on static text, bottom right on dynamic,
/// input and vertical text.
fn white_handle(t: &ide_model::Text) -> (i8, i8) {
    if sized_both_ways(t) || ide_render::text::vertical_of(t).is_some() {
        (1, 1)
    } else {
        (1, -1)
    }
}

/// A field's handle being dragged: the field as it was, which handle, where in its own
/// coordinates it was pressed, and whether the pointer has moved enough to size it.
struct TextSizing {
    path: ElementPath,
    from: ide_model::Text,
    handle: (i8, i8),
    at: (f64, f64),
    moved: bool,
}

/// The caret stop nearest a point in a field's own coordinates.
fn nearest_stop(stops: &[ide_render::text::Stop], (x, y): (f64, f64)) -> usize {
    // Vertical text's stops have their axes swapped.
    let (x, y) = if stops.first().is_some_and(|s| s.vertical) {
        (y, x)
    } else {
        (x, y)
    };
    let score = |st: &ide_render::text::Stop| {
        let (top, bottom) = (st.baseline - st.ascent, st.baseline + st.descent);
        let dy = if y < top {
            top - y
        } else if y > bottom {
            y - bottom
        } else {
            0.0
        };
        dy * 1000.0 + (st.x - x).abs()
    };
    (0..stops.len())
        .min_by(|&a, &b| score(&stops[a]).total_cmp(&score(&stops[b])))
        .unwrap_or(0)
}

/// A Gradient Transform drag: handle, starting frame, start point, current point.
/// A 3D tool's handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handle3D {
    /// The red line: rotationX.
    X,
    /// The green line: rotationY.
    Y,
    /// The blue circle: rotationZ.
    Z,
    /// The orange ring: X and Y together.
    Free,
    /// The centre point (the 3D centre moves; the clip stays).
    Centre,
    MoveX,
    MoveY,
    MoveZ,
}

/// The length of a selected 3D clip's axes (Show axes for 3d movie clips), screen points.
const AXES_3D: f32 = 18.0;

/// The gizmo's sizes, screen points: the Z circle's radius (and the axis lines' and arrows'
/// lengths), the free ring's.
const GIZMO: f32 = 50.0;
const GIZMO_RING: f32 = 60.0;

struct ThreeDDrag {
    handle: Handle3D,
    paths: Vec<ide_command::ElementPath>,
    /// The gizmo's centre and where the drag started (screen).
    centre: egui::Pos2,
    from: egui::Pos2,
    /// The pointer's angle about the centre last time, and the turn so far (degrees).
    last_angle: f64,
    total: f64,
    /// The change applied (as one History step, taken back before the next).
    applied: Option<[f64; 3]>,
}

/// Axis `k`'s turning circle (in the plane of the other two `axes`, seen flat), screen: the half
/// facing the viewer, as legacy 5.5 draws it (a run or two of points).
fn gizmo_circle(c: egui::Pos2, axes: &[[f64; 3]; 3], k: usize) -> Vec<Vec<egui::Pos2>> {
    let (u, v) = (axes[(k + 1) % 3], axes[(k + 2) % 3]);
    let mut runs: Vec<Vec<egui::Pos2>> = vec![Vec::new()];
    for n in 0..=96 {
        let t = std::f64::consts::TAU * f64::from(n) / 96.0;
        let (ct, st) = (t.cos(), t.sin());
        let z = u[2] * ct + v[2] * st;
        if z > 1e-6 {
            if !runs.last().is_some_and(Vec::is_empty) {
                runs.push(Vec::new());
            }
            continue;
        }
        runs.last_mut().expect("a run").push(
            c + Vec2::new(
                (f64::from(GIZMO) * (u[0] * ct + v[0] * st)) as f32,
                (f64::from(GIZMO) * (u[1] * ct + v[1] * st)) as f32,
            ),
        );
    }
    runs.retain(|r| r.len() > 1);
    runs
}

fn near_polyline(pts: &[egui::Pos2], p: egui::Pos2, reach: f32) -> bool {
    pts.windows(2).any(|w| {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
        (a + ab * t - p).length() <= reach
    })
}

/// The handle of a 3D tool's gizmo centred at `c` (its `axes`) under screen point `p`.
fn gizmo_handle(
    rotation: bool,
    c: egui::Pos2,
    axes: &[[f64; 3]; 3],
    p: egui::Pos2,
) -> Option<Handle3D> {
    let d = p - c;
    let r = d.length();
    if rotation {
        if r <= 5.0 {
            return Some(Handle3D::Centre);
        }
        for (k, h) in [(0, Handle3D::X), (1, Handle3D::Y), (2, Handle3D::Z)] {
            if gizmo_circle(c, axes, k)
                .iter()
                .any(|run| near_polyline(run, p, 4.0))
            {
                return Some(h);
            }
        }
        if (r - GIZMO_RING).abs() <= 5.0 {
            return Some(Handle3D::Free);
        }
        return None;
    }
    if r <= 6.0 {
        return Some(Handle3D::MoveZ);
    }
    // Only the arrowheads, not the shafts.
    let head = |k: usize, up: bool| {
        let a = axes[k];
        let dir = Vec2::new(a[0] as f32, a[1] as f32) * if up { -1.0 } else { 1.0 };
        near_polyline(&[c + dir * (GIZMO - 10.0), c + dir * GIZMO], p, 5.0)
    };
    if head(0, false) {
        Some(Handle3D::MoveX)
    } else if head(1, true) {
        Some(Handle3D::MoveY)
    } else {
        None
    }
}

/// The 3D tools' cursor on a handle of their gizmo: a black arrowhead with the axis's letter, none
/// on the free ring and the rotation's centre.
fn handle_cursor(h: Handle3D) -> crate::cursors::Cursor {
    crate::cursors::Cursor::Axis(match h {
        Handle3D::X | Handle3D::MoveX => Some('X'),
        Handle3D::Y | Handle3D::MoveY => Some('Y'),
        Handle3D::Z | Handle3D::MoveZ => Some('Z'),
        Handle3D::Free | Handle3D::Centre => None,
    })
}

/// Draws a 3D tool's gizmo at `c` (screen): Global Transform's lines and circle are its axes'
/// circles seen edge-on; Local's are ellipses, with a grey circle.
fn draw_gizmo(painter: &egui::Painter, rotation: bool, c: egui::Pos2, axes: &[[f64; 3]; 3]) {
    let red = Color32::from_rgb(0xFF, 0x00, 0x00);
    let green = Color32::from_rgb(0x00, 0xCC, 0x00);
    let blue = Color32::from_rgb(0x33, 0x33, 0xFF);
    let orange = Color32::from_rgb(0xFF, 0x99, 0x33);
    if rotation {
        painter.circle_stroke(c, GIZMO_RING, egui::Stroke::new(1.0, orange));
        let global = axes[2][2] > 0.999_999 && axes[0][0] > 0.999_999;
        if !global {
            painter.circle_stroke(c, GIZMO, egui::Stroke::new(1.0, Color32::GRAY));
        }
        for (k, col) in [(2, blue), (1, green), (0, red)] {
            for run in gizmo_circle(c, axes, k) {
                painter.add(egui::Shape::line(
                    run,
                    egui::Stroke::new(if k == 2 { 1.5 } else { 2.0 }, col),
                ));
            }
        }
        painter.circle_filled(c, 3.5, Color32::WHITE);
        painter.circle_stroke(c, 3.5, egui::Stroke::new(1.0, Color32::BLACK));
    } else {
        let arrow = |dir: Vec2, col: Color32| {
            if dir.length() < 0.05 {
                return;
            }
            let to = c + dir * GIZMO;
            let u = dir.normalized();
            painter.line_segment([c, to - u * 8.0], egui::Stroke::new(2.0, col));
            let side = Vec2::new(-u.y, u.x);
            painter.add(egui::Shape::convex_polygon(
                vec![to, to - u * 10.0 + side * 5.0, to - u * 10.0 - side * 5.0],
                col,
                egui::Stroke::NONE,
            ));
        };
        let v = |a: [f64; 3]| Vec2::new(a[0] as f32, a[1] as f32);
        arrow(v(axes[0]), red);
        arrow(v(axes[1]) * -1.0, green);
        painter.circle_filled(c, 4.5, blue);
        painter.circle_stroke(c, 4.5, egui::Stroke::new(1.0, Color32::BLACK));
    }
}

type FrameDrag = (
    FrameHandle,
    ide_geom::xfl::FillFrame,
    (f64, f64),
    (f64, f64),
);

/// What a Subselection drag moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SubselGrab {
    /// An anchor point (edge units, the shape's coordinates).
    Anchor(ide_geom::Pt),
    /// The control point of curve `edge`.
    Control(usize),
    /// Handle 1 or 2 of cubic segment `seg` (`ide_geom::cubic`); `alone`: Alt was down at the
    /// press, the other handle at the point stays.
    Handle {
        seg: usize,
        which: usize,
        alone: bool,
    },
}

/// The shape's cubic segments, from its cubic source records (as legacy 5.5 saves them).
fn cubic_segs(
    s: &Session,
    path: &ide_command::ElementPath,
    map: &ide_geom::Map,
) -> Vec<ide_geom::cubic::CubicSeg> {
    ide_geom::cubic::match_records(map, &ide_command::shape_cubics(&s.doc, path))
}

/// A move kept to 0°, 45° or 90°: the nearest of the eight directions, on a diagonal by the larger
/// of the two amounts (legacy 5.5: (40, 10) → (40, 0), (40, 25) → (40, 40)).
pub fn constrain_45((dx, dy): (f64, f64)) -> (f64, f64) {
    let (ax, ay) = (dx.abs(), dy.abs());
    let t = (22.5f64).to_radians().tan();
    if ay <= ax * t {
        (dx, 0.0)
    } else if ax <= ay * t {
        (0.0, dy)
    } else {
        let m = ax.max(ay);
        (m.copysign(dx), m.copysign(dy))
    }
}

/// A Selection-tool drag reshaping a line or outline.
#[derive(Debug, Clone, Copy)]
struct Reshape {
    er: ide_render::ElementRef,
    grab: ide_geom::select::Grab,
    /// Where the end or corner being moved was (stage pixels).
    corner: Option<(f64, f64)>,
    from: (f64, f64),
    to: (f64, f64),
    new_corner: bool,
}

/// Edge units per pixel.
const EU: f64 = 20.0 * ide_geom::seg::PER_TWIP as f64;

/// A stage point (pixels) in a shape's own coordinates (edge units), `m` its matrix.
pub fn to_local(m: [f64; 6], p: (f64, f64)) -> (f64, f64) {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return (p.0 * EU, p.1 * EU);
    }
    let (x, y) = (p.0 - m[4], p.1 - m[5]);
    (
        (m[3] * x - m[2] * y) / det * EU,
        (m[0] * y - m[1] * x) / det * EU,
    )
}

/// A point of a shape (edge units) on the stage (pixels).
pub fn to_stage(m: [f64; 6], p: (f64, f64)) -> (f64, f64) {
    let (x, y) = (p.0 / EU, p.1 / EU);
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The Subselection edit a drag makes: the map as it will be once the drag at `to`
/// (edge units) is let go, snapped to whole twips, and the new cubic source records of the
/// cubics it reshaped (`segs`: the shape's cubic segments).
pub fn subsel_result(
    map: &ide_geom::Map,
    segs: &[ide_geom::cubic::CubicSeg],
    grab: SubselGrab,
    to: (f64, f64),
) -> (ide_geom::Map, Vec<ide_xfl::cubics::Record>) {
    use ide_geom::cubic::{Grab, edit};
    let to = ide_geom::Pt::snapped(to.0, to.1);
    // Cubics within half a pixel, as the Pen draws them at 100%.
    match grab {
        SubselGrab::Anchor(v) => edit(map, segs, Grab::Anchor(v), to),
        SubselGrab::Handle { seg, which, alone } => {
            edit(map, segs, Grab::Handle { seg, which, alone }, to)
        }
        SubselGrab::Control(e) => (ide_geom::select::move_control(map, e, to), Vec::new()),
    }
}

/// The handles shown at anchor `v`: the cubic segments' there, and the control points of
/// curves at `v` that aren't part of a cubic segment.
fn subsel_handles(
    map: &ide_geom::Map,
    segs: &[ide_geom::cubic::CubicSeg],
    v: ide_geom::Pt,
) -> Vec<(SubselGrab, (f64, f64))> {
    let mut out: Vec<(SubselGrab, (f64, f64))> = ide_geom::cubic::handles_at(map, segs, v)
        .into_iter()
        .map(|(seg, which, p)| {
            (
                SubselGrab::Handle {
                    seg,
                    which,
                    alone: false,
                },
                p,
            )
        })
        .collect();
    let in_cubic = |e: usize| segs.iter().any(|s| s.edges.iter().any(|&(i, _)| i == e));
    for (e, c) in ide_geom::select::controls_at(map, v) {
        if !in_cubic(e) {
            out.push((SubselGrab::Control(e), c.f()));
        }
    }
    out
}

/// The handles at the far ends of the cubic segments meeting at anchor `v` (legacy 5.5 shows them
/// with the anchor's own).
fn far_handles(
    map: &ide_geom::Map,
    segs: &[ide_geom::cubic::CubicSeg],
    v: ide_geom::Pt,
) -> Vec<(SubselGrab, (f64, f64))> {
    let mut out = Vec::new();
    for (i, sg) in segs.iter().enumerate() {
        let (a, b) = sg.ends(map);
        let at = |p: (f64, f64), e: ide_geom::Pt| (p.0 - e.f().0).hypot(p.1 - e.f().1) < 1.0;
        for (which, end, other) in [(2, b, a), (1, a, b)] {
            if other == v && end != v && !at(sg.pts[which], end) {
                out.push((
                    SubselGrab::Handle {
                        seg: i,
                        which,
                        alone: false,
                    },
                    sg.pts[which],
                ));
            }
        }
    }
    out
}

/// The Gradient Transform tool's handles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FrameHandle {
    /// Move the fill.
    Centre,
    /// Stretch along the fill's x axis.
    Width,
    /// Stretch along its y axis (bitmaps).
    Height,
    /// Scale both ways (radial gradients and bitmaps).
    Size,
    /// Turn about the centre.
    Rotate,
    /// Move a radial gradient's focal point along its axis.
    Focal,
    /// Skew a bitmap along its x axis (the handle on the top edge).
    SkewTop,
    /// Skew a bitmap along its y axis (the handle on the right edge).
    SkewRight,
}

/// Where a fill frame's handles are (stage pixels), as legacy 5.5 shows them. Linear: width on the
/// right edge, rotation at the top-right corner.
/// Radial: width where the axis meets the circle, size and rotation on the circle 15° and
/// 30° past it, the focal point on the axis. Bitmaps: width on the left edge, height on the
/// bottom, size at the bottom-left corner, rotation at the top-right, skews on the top and
/// right edges.
pub fn frame_handles(f: &ide_geom::xfl::FillFrame) -> Vec<(FrameHandle, (f64, f64))> {
    use ide_geom::xfl::FrameKind;
    let c = f.centre;
    let at = |u: f64, v: f64| (c.0 + f.ex.0 * u + f.ey.0 * v, c.1 + f.ex.1 * u + f.ey.1 * v);
    let on_circle = |deg: f64| {
        let t = deg.to_radians();
        at(t.cos(), t.sin())
    };
    match f.kind {
        FrameKind::Linear => vec![
            (FrameHandle::Centre, c),
            (FrameHandle::Width, at(1.0, 0.0)),
            (FrameHandle::Rotate, at(1.0, -1.0)),
        ],
        FrameKind::Radial => vec![
            (FrameHandle::Centre, c),
            (FrameHandle::Focal, f.focal_point()),
            (FrameHandle::Width, at(1.0, 0.0)),
            (FrameHandle::Size, on_circle(15.0)),
            (FrameHandle::Rotate, on_circle(30.0)),
        ],
        FrameKind::Bitmap(..) => vec![
            (FrameHandle::Centre, c),
            (FrameHandle::Width, at(-1.0, 0.0)),
            (FrameHandle::Height, at(0.0, 1.0)),
            (FrameHandle::Size, at(-1.0, 1.0)),
            (FrameHandle::Rotate, at(1.0, -1.0)),
            (FrameHandle::SkewTop, at(0.0, -1.0)),
            (FrameHandle::SkewRight, at(1.0, 0.0)),
        ],
    }
}

/// Screen pixels from the focal point to the middle of its triangle, which sits on the
/// side of the axis away from the frame's y axis.
const FOCAL_MARK: f64 = 5.5;

/// The focal triangle (screen points): pointing at the axis, turned with the frame. `q`:
/// the focal point on the screen; `ux`, `uy`: the frame's axes on the screen, unit length.
fn focal_triangle(q: egui::Pos2, ux: egui::Vec2, uy: egui::Vec2) -> [egui::Pos2; 3] {
    let apex = q - uy * 2.0;
    let base = q - uy * 9.0;
    [apex, base - ux * 4.5, base + ux * 4.5]
}

/// The frame's axes on the screen as unit vectors (`to_screen`: stage to screen).
fn frame_axes(
    f: &ide_geom::xfl::FillFrame,
    to_screen: impl Fn(f64, f64) -> egui::Pos2,
) -> (egui::Vec2, egui::Vec2) {
    let o = to_screen(f.centre.0, f.centre.1);
    let unit = |v: egui::Vec2| {
        if v.length() > 1e-6 {
            v.normalized()
        } else {
            egui::Vec2::X
        }
    };
    let ux = unit(to_screen(f.centre.0 + f.ex.0, f.centre.1 + f.ex.1) - o);
    let uy = unit(to_screen(f.centre.0 + f.ey.0, f.centre.1 + f.ey.1) - o);
    (ux, uy)
}

/// `f` with handle `h` dragged from `from` to `to` (stage pixels).
pub fn drag_frame(
    f: ide_geom::xfl::FillFrame,
    h: FrameHandle,
    from: (f64, f64),
    to: (f64, f64),
) -> ide_geom::xfl::FillFrame {
    match h {
        FrameHandle::Centre => f.moved(to.0 - from.0, to.1 - from.1),
        FrameHandle::Width if matches!(f.kind, ide_geom::xfl::FrameKind::Bitmap(..)) => {
            f.width_left_to(to)
        }
        FrameHandle::Width => f.width_to(to),
        FrameHandle::Focal => f.focal_to(to),
        FrameHandle::SkewTop => f.skew_top_to(to),
        FrameHandle::SkewRight => f.skew_right_to(to),
        FrameHandle::Height => f.height_to(to),
        FrameHandle::Size => f.sized(from, to),
        FrameHandle::Rotate => f.rotated(from, to),
    }
}

/// A Pen path being built, in stage pixels: clicks add corner points, drags pull out a
/// smooth point's handles; pressing on the first point closes the path, a double click (or
/// Enter, Escape, another tool) ends it open. Kept free of egui so it can be tested.
#[derive(Debug, Default, Clone)]
pub struct PenPath {
    pub anchors: Vec<ide_geom::pen::Anchor>,
    /// The pointer is down on the anchor it placed (or on the first, to close).
    down: Option<usize>,
    closing: bool,
}

/// A finished Pen path: its anchors and whether it is closed.
pub type PenDone = (Vec<ide_geom::pen::Anchor>, bool);

impl PenPath {
    pub fn active(&self) -> bool {
        !self.anchors.is_empty()
    }

    /// The pointer pressed at `p`; `reach`: how close (stage pixels) counts as on a point;
    /// `shift`: keep the new segment at a multiple of 45°.
    pub fn press(&mut self, p: (f64, f64), reach: f64, shift: bool) {
        let near = |a: (f64, f64)| (a.0 - p.0).hypot(a.1 - p.1) <= reach;
        if self.anchors.len() > 2 && near(self.anchors[0].p) {
            self.closing = true;
            self.down = Some(0);
            return;
        }
        if let Some(last) = self.anchors.last()
            && near(last.p)
        {
            // On the last point again (the second press of a double click).
            self.down = None;
            return;
        }
        let p = match (shift, self.anchors.last()) {
            (true, Some(last)) => {
                let (dx, dy) = (p.0 - last.p.0, p.1 - last.p.1);
                let step = std::f64::consts::FRAC_PI_4;
                let ang = (dy.atan2(dx) / step).round() * step;
                let l = dx.hypot(dy);
                (last.p.0 + l * ang.cos(), last.p.1 + l * ang.sin())
            }
            _ => p,
        };
        self.anchors.push(ide_geom::pen::Anchor::corner(p));
        self.down = Some(self.anchors.len() - 1);
    }

    /// The pointer dragged to `h` while down: the point becomes smooth, its outgoing handle at `h`
    /// and the incoming one opposite. With `alt` (Option) only the outgoing handle follows, the
    /// incoming one stays where it was: the handles broken apart (legacy 5.5's manual).
    pub fn drag_alt(&mut self, h: (f64, f64), alt: bool) {
        if let Some(i) = self.down
            && let Some(a) = self.anchors.get_mut(i)
            && h != a.p
        {
            if alt && a.cin.is_some() {
                a.cout = Some(h);
            } else {
                *a = ide_geom::pen::Anchor::smooth(a.p, h);
            }
        }
    }

    /// The pointer released: the finished path if this closed it.
    pub fn release(&mut self) -> Option<PenDone> {
        self.down = None;
        if self.closing {
            self.closing = false;
            return Some((std::mem::take(&mut self.anchors), true));
        }
        None
    }

    /// Ends the path open (nothing if it has fewer than two points).
    pub fn finish(&mut self) -> Option<PenDone> {
        let a = std::mem::take(&mut self.anchors);
        *self = Self::default();
        (a.len() > 1).then_some((a, false))
    }
}

/// A Free Transform drag in progress (stage pixels).
#[derive(Debug, Clone, Copy)]
struct TransformDrag {
    /// The element, or `None` for the selected part of a shape.
    er: Option<ide_render::ElementRef>,
    /// The element's box when the drag started.
    frame: TransformBox,
    /// Scale from handle `i` (0 = top left, clockwise), or rotate (`None`).
    handle: Option<usize>,
    /// Skew instead: by the side whose middle handle is `i` (1 top, 3 right, 5 bottom,
    /// 7 left), about the line through the given box coordinate (y for the top and bottom,
    /// x for the sides).
    skew: Option<(usize, f64)>,
    /// What a rotation turns about: the transformation point (stage pixels).
    pivot: (f64, f64),
    /// The corner (0, 2, 4, 6) a rotation was grabbed beside: with Option (Alt) held it turns about
    /// the opposite corner instead.
    corner: Option<usize>,
    start: (f64, f64),
    now: (f64, f64),
    /// A raw shape (or its part) or a primitive: these scale about the opposite handle and, with
    /// Alt, about the transformation point; other elements the other way round.
    shape: bool,
    /// Alt and Shift held (as the drag goes): Shift keeps a corner's scale proportional.
    alt: bool,
    shift: bool,
}

/// The shape a drawing tool makes from a drag from `a` to `b` (stage pixels), in twips; fill 1 and
/// stroke 1 stand for the toolbar's. Shift: squares, circles, lines at 45° (a square's side the
/// larger of the drag's two); `center` (Alt / Option): drawn out from `a` rather than from a corner
/// or end. `poly`: the PolyStar's sides and star point size (it is dragged from its centre);
/// `opts`: the tool's options: the primitive tools', or the Rectangle and Oval tools' own (corner
/// radii, angles), drawn as a primitive's outline (the same edges).
fn drawn_shape(
    tool: crate::session::Tool,
    a: (f64, f64),
    b: (f64, f64),
    shift: bool,
    center: bool,
    poly: (u32, Option<f64>),
    opts: &ide_command::primitive::Options,
) -> Option<ide_geom::Map> {
    use crate::session::Tool;
    if tool == Tool::PolyStar {
        let m = ide_geom::ops::polystar(
            (a.0 * 20.0, a.1 * 20.0),
            (b.0 * 20.0, b.1 * 20.0),
            poly.0,
            poly.1,
            1,
            1,
        );
        return (!m.edges.is_empty()).then_some(m);
    }
    let tw = |v: f64| (v * 20.0).round() as i64;
    let (mut x0, mut y0) = (tw(a.0), tw(a.1));
    let (mut x1, mut y1) = (tw(b.0), tw(b.1));
    if shift {
        let (dx, dy) = (x1 - x0, y1 - y0);
        match tool {
            Tool::Line => {
                // The nearest of the eight directions.
                let ang = (dy as f64).atan2(dx as f64);
                let snap =
                    (ang / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
                let len = (dx as f64).hypot(dy as f64);
                x1 = x0 + (len * snap.cos()).round() as i64;
                y1 = y0 + (len * snap.sin()).round() as i64;
            }
            _ => {
                let d = dx.abs().max(dy.abs());
                x1 = x0 + d * dx.signum();
                y1 = y0 + d * dy.signum();
            }
        }
    }
    if center {
        // The start is the middle: as far the other way.
        (x0, y0) = (2 * x0 - x1, 2 * y0 - y1);
    }
    let (l, t, r, bt) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
    let px = |v: i64| v as f64 / 20.0;
    let outline = |oval: bool| {
        let p = ide_command::primitive::new(oval, (px(l), px(t), px(r), px(bt)), None, None, opts);
        // An open oval has no fill.
        let fill = u32::from(!oval || opts.close);
        ide_geom::primitive::map(&p, fill, 1)
    };
    if matches!(tool, Tool::RectanglePrimitive | Tool::OvalPrimitive) {
        if r <= l || bt <= t {
            return None;
        }
        let p = ide_command::primitive::new(
            tool == Tool::OvalPrimitive,
            (px(l), px(t), px(r), px(bt)),
            None,
            None,
            opts,
        );
        return Some(ide_geom::primitive::map(&p, 0, 1));
    }
    let rounded = opts.radii.iter().any(|&v| v != 0.0);
    let cut = opts.start != opts.end || opts.inner != 0.0;
    match tool {
        Tool::Line if (x0, y0) != (x1, y1) => Some(ide_geom::ops::line(x0, y0, x1, y1, 1)),
        Tool::Rectangle if r > l && bt > t && rounded => Some(outline(false)),
        Tool::Rectangle if r > l && bt > t => Some(ide_geom::ops::rect(l, t, r, bt, 1, 1)),
        Tool::Oval if r > l && bt > t && cut => Some(outline(true)),
        Tool::Oval if r > l && bt > t => Some(ide_geom::ops::oval(l, t, r, bt, 1, 1)),
        _ => None,
    }
}

/// Handle positions of a box, clockwise from the top left: corners and edge middles.
fn handles((x0, y0, x1, y1): (f64, f64, f64, f64)) -> [(f64, f64); 8] {
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    [
        (x0, y0),
        (mx, y0),
        (x1, y0),
        (x1, my),
        (x1, y1),
        (mx, y1),
        (x0, y1),
        (x0, my),
    ]
}

/// The side of a Free Transform box (by its middle handle's index: 1 top, 3 right, 5 bottom,
/// 7 left) that `p` is within `near` of, away from the handles: dragging there skews.
fn skew_side(hs: &[(f64, f64); 8], p: (f64, f64), near: f64) -> Option<usize> {
    if hs.iter().any(|h| (h.0 - p.0).hypot(h.1 - p.1) <= near) {
        return None;
    }
    [1, 3, 5, 7].into_iter().find(|&i| {
        let (a, b) = (hs[i - 1], hs[(i + 1) % 8]);
        let d = (b.0 - a.0, b.1 - a.1);
        let len2 = d.0 * d.0 + d.1 * d.1;
        if len2 == 0.0 {
            return false;
        }
        let t = ((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / len2;
        let q = (a.0 + t * d.0, a.1 + t * d.1);
        (0.0..=1.0).contains(&t) && (q.0 - p.0).hypot(q.1 - p.1) <= near
    })
}

/// What Free Transform works on: the one selected element (`Some`); or (`None`) several things, one
/// box round them all, or the selected part of one frame's shape (its box round the part's
/// edges); with its box.
fn ft_target(
    s: &mut Session,
    view: &View,
) -> Option<(Option<ide_render::ElementRef>, TransformBox)> {
    s.forget_many_box();
    if s.parts.is_empty()
        && let Some(er) = s.selected_one()
    {
        return Some((Some(er), TransformBox::of(s, er, view)?));
    }
    if let Some(b) = s.many_box() {
        let m = crate::session::compose(view.matrix, b.m);
        return Some((None, TransformBox { m, r: b.r }));
    }
    let r = s.part_bounds()?;
    Some((None, TransformBox { m: view.matrix, r }))
}

/// Free Transform's box: a rectangle in the element's own coordinates and the matrix to the stage,
/// so it turns and skews with the element as legacy 5.5's does.
#[derive(Debug, Clone, Copy)]
struct TransformBox {
    /// The element's local coordinates → stage pixels.
    m: [f64; 6],
    /// Its bounds there: (x0, y0, x1, y1).
    r: (f64, f64, f64, f64),
}

impl TransformBox {
    /// The selected element's box on the stage.
    fn of(s: &mut Session, er: ide_render::ElementRef, view: &ide_render::View) -> Option<Self> {
        let timeline = s.current().timeline.clone();
        let frame = s.edit_at();
        let (m, r) = s.renderer.element_frame(&timeline, frame, er, view)?;
        Some(Self {
            m: crate::session::compose(view.matrix, m),
            r,
        })
    }

    /// Its corners, clockwise from the top left.
    fn corners(&self) -> [(f64, f64); 4] {
        let (x0, y0, x1, y1) = self.r;
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|p| crate::session::apply(self.m, p))
    }

    /// Its handles (see [`handles`]) on the stage.
    fn handles(&self) -> [(f64, f64); 8] {
        handles(self.r).map(|p| crate::session::apply(self.m, p))
    }

    fn centre(&self) -> (f64, f64) {
        let (x0, y0, x1, y1) = self.r;
        crate::session::apply(self.m, ((x0 + x1) / 2.0, (y0 + y1) / 2.0))
    }

    /// Whether stage point `p` is inside.
    fn contains(&self, p: (f64, f64)) -> bool {
        let (x, y) = crate::session::apply(crate::session::invert(self.m), p);
        let (x0, y0, x1, y1) = self.r;
        x >= x0.min(x1) && x <= x0.max(x1) && y >= y0.min(y1) && y <= y0.max(y1)
    }
}

impl TransformDrag {
    /// The transform the drag gives, in stage pixels: scaling about the opposite handle
    /// along the box's own axes, or rotating about the transformation point.
    fn by(&self) -> [f64; 6] {
        let hs = handles(self.frame.r);
        if let Some((i, pivot)) = self.skew {
            // The dragged side follows the pointer along itself; the line through `pivot` stays.
            let to_box = crate::session::invert(self.frame.m);
            let (n, st) = (
                crate::session::apply(to_box, self.now),
                crate::session::apply(to_box, self.start),
            );
            // In whole twips, as legacy 5.5's points are (the box is measured with a little noise).
            let twips = |v: f64| (v * 20.0).round() / 20.0;
            let pivot = twips(pivot);
            let lever = |side: f64| twips(side) - pivot;
            let local = if matches!(i, 1 | 5) {
                let l = lever(hs[i].1);
                let k = if l.abs() < 1e-9 {
                    0.0
                } else {
                    twips(n.0 - st.0) / l
                };
                [1.0, 0.0, k, 1.0, -k * pivot, 0.0]
            } else {
                let l = lever(hs[i].0);
                let k = if l.abs() < 1e-9 {
                    0.0
                } else {
                    twips(n.1 - st.1) / l
                };
                [1.0, k, 0.0, 1.0, 0.0, -k * pivot]
            };
            return crate::session::compose(self.frame.m, crate::session::compose(local, to_box));
        }
        match self.handle {
            Some(i) => {
                // Worked out in the box's own coordinates, then back to the stage. The
                // handle moves as far as the pointer has (a press a little off the handle's
                // centre doesn't make it jump).
                let to_box = crate::session::invert(self.frame.m);
                let (n, st) = (
                    crate::session::apply(to_box, self.now),
                    crate::session::apply(to_box, self.start),
                );
                let (ax, ay) = if self.alt == self.shape {
                    crate::session::apply(to_box, self.pivot)
                } else {
                    hs[(i + 4) % 8]
                };
                let (hx, hy) = hs[i];
                let now = (hx + n.0 - st.0, hy + n.1 - st.1);
                let scale = |p: f64, anchor: f64, h: f64| {
                    if (h - anchor).abs() < 1e-9 {
                        1.0
                    } else {
                        (p - anchor) / (h - anchor)
                    }
                };
                let sx = if matches!(i, 1 | 5) {
                    1.0
                } else {
                    scale(now.0, ax, hx)
                };
                let sy = if matches!(i, 3 | 7) {
                    1.0
                } else {
                    scale(now.1, ay, hy)
                };
                // Shift on a corner: both by the smaller factor.
                let (sx, sy) = if self.shift && i % 2 == 0 {
                    let u = if sx.abs() < sy.abs() { sx } else { sy };
                    (u, u)
                } else {
                    (sx, sy)
                };
                let local = [sx, 0.0, 0.0, sy, ax - sx * ax, ay - sy * ay];
                crate::session::compose(self.frame.m, crate::session::compose(local, to_box))
            }
            None => {
                let (cx, cy) = match self.corner {
                    Some(k) if self.alt => crate::session::apply(self.frame.m, hs[(k + 4) % 8]),
                    _ => self.pivot,
                };
                let ang = |p: (f64, f64)| (p.1 - cy).atan2(p.0 - cx);
                let mut t = ang(self.now) - ang(self.start);
                // Shift: the amount turned snaps to the nearest 45° (about 40° turned 45°, about
                // 15° none).
                if self.shift {
                    let q = std::f64::consts::FRAC_PI_4;
                    t = (t.sin().atan2(t.cos()) / q).round() * q;
                }
                let (cs, sn) = (t.cos(), t.sin());
                [
                    cs,
                    sn,
                    -sn,
                    cs,
                    cx - cs * cx + sn * cy,
                    cy - sn * cx - cs * cy,
                ]
            }
        }
    }

    /// Where the drag maps a point of the original box.
    fn map(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let [a, b, c, d, tx, ty] = self.by();
        (a * x + c * y + tx, b * x + d * y + ty)
    }
}

impl std::fmt::Debug for StageView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StageView").finish_non_exhaustive()
    }
}

impl StageView {
    /// The edited timeline's pixels at screen point `p`; `None` off the stage area.
    pub fn stage_point(&self, p: egui::Pos2) -> Option<(f64, f64)> {
        let (rect, m) = self.shown?;
        rect.contains(p).then(|| {
            let d = p - rect.min;
            crate::session::apply(m, (f64::from(d.x), f64::from(d.y)))
        })
    }

    /// `p` (the edited timeline's pixels) snapped by the current drag's snapper, noting
    /// where it snapped for the ring.
    fn snap(&mut self, s: &Session, p: (f64, f64)) -> (f64, f64) {
        self.snap_by(s, p, 1.0)
    }

    /// [`StageView::snap`] for a drawn line's ends (the reach is Preferences ▸ Connect
    /// lines', `Session::snap_reach`).
    fn snap_draw(&mut self, s: &Session, p: (f64, f64)) -> (f64, f64) {
        self.snap_by(s, p, 1.0)
    }

    fn snap_by(&mut self, s: &Session, p: (f64, f64), k: f64) -> (f64, f64) {
        let Some(sn) = &self.snapper else {
            return p;
        };
        let q = sn.snap(p, s.snap_reach() * k);
        self.snapped = (q != p).then_some(q);
        q
    }

    /// Forgets the drawn frame (after the document or fonts change).
    pub fn invalidate(&mut self) {
        self.texture = None;
    }

    /// Draws the stage and handles its input. Returns the stage's response, for its
    /// right-click menu (the app's `stage_context_menu`).
    pub fn show(&mut self, ui: &mut egui::Ui, s: &mut Session) -> egui::Response {
        self.shape_dialog_window(ui, s);
        // Command held: the Selection tool for now.
        let (command, down) = ui.input(|i| (i.modifiers.command, i.pointer.any_down()));
        let busy = s.text_edit.is_some() || self.pen.active() || self.lasso_open;
        s.hold_command(command, down, busy);
        let p = Palette::current();
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        // Editing in place: the timeline shown dimmed underneath decides the stage and
        // the centring.
        let in_place = s.in_place();
        let place = s.place();
        let unplace = crate::session::invert(place);
        let base = in_place.map_or(s.path.len() - 1, |(d, _)| d);
        let in_symbol = !matches!(s.path[base].timeline, TimelineRef::Scene(_));
        let (sw, sh) = (s.doc.dom.width(), s.doc.dom.height());
        // 100% is larger with other ruler units than pixels; a change of them keeps the
        // percentage and the middle of the view.
        let per = crate::new_document::unit_zoom(s.doc.dom.ruler_units());
        if per != s.zoom_per {
            let z = s.zoom * per / s.zoom_per;
            let half = (
                f64::from(rect.width()) / 2.0,
                f64::from(rect.height()) / 2.0,
            );
            s.scroll.0 += half.0 / s.zoom - half.0 / z;
            s.scroll.1 += half.1 / s.zoom - half.1 / z;
            (s.zoom, s.zoom_per) = (z, per);
        }
        let (min_zoom, max_zoom) = (MIN_ZOOM * per, MAX_ZOOM * per);
        // Centred until the user scrolls or zooms, so panel layout settling doesn't leave it
        // off-centre.
        // Magnification: Fit in Window (kept), Show Frame or Show All (once). Fitted with no margin
        // and centred, as legacy 5.5.
        if s.fit_window && s.magnify.is_none() {
            s.magnify = Some(s.frame_rect());
        }
        if let Some((l, t, r, b)) = s.magnify.take() {
            let (w, h) = (f64::from(rect.width()), f64::from(rect.height()));
            if r > l && b > t && w > 0.0 && h > 0.0 {
                s.zoom = (w / (r - l)).min(h / (b - t)).clamp(min_zoom, max_zoom);
                s.scroll = (
                    (l + r) / 2.0 - w / (2.0 * s.zoom),
                    (t + b) / 2.0 - h / (2.0 * s.zoom),
                );
            }
            s.recentre = false;
        }
        // View ▸ Pasteboard off: the stage at the view's top left (scrolled only within it).
        let no_pasteboard = !s.pasteboard && !in_symbol;
        if no_pasteboard && s.recentre {
            s.scroll = (0.0, 0.0);
            s.recentre = false;
        }
        if s.recentre {
            // The stage, or a symbol's registration point, in the middle of the view.
            let (cx, cy) = if in_symbol {
                (0.0, 0.0)
            } else {
                (sw / 2.0, sh / 2.0)
            };
            s.scroll = (
                cx - f64::from(rect.width()) / (2.0 * s.zoom),
                cy - f64::from(rect.height()) / (2.0 * s.zoom),
            );
        }

        // Scroll with the wheel, pan with the middle button or Space-drag, zoom with Ctrl+wheel
        // about the pointer.
        if resp.hovered() {
            let (wheel, zoom_delta, pointer) =
                ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
            if zoom_delta != 1.0
                && let Some(pt) = pointer
            {
                let at = (
                    s.scroll.0 + f64::from(pt.x - rect.left()) / s.zoom,
                    s.scroll.1 + f64::from(pt.y - rect.top()) / s.zoom,
                );
                s.zoom = (s.zoom * f64::from(zoom_delta)).clamp(min_zoom, max_zoom);
                s.scroll = (
                    at.0 - f64::from(pt.x - rect.left()) / s.zoom,
                    at.1 - f64::from(pt.y - rect.top()) / s.zoom,
                );
                s.recentre = false;
                s.fit_window = false;
            } else if wheel != Vec2::ZERO {
                s.scroll.0 -= f64::from(wheel.x) / s.zoom;
                s.scroll.1 -= f64::from(wheel.y) / s.zoom;
                s.recentre = false;
                s.fit_window = false;
            }
        }
        let panning = resp.dragged_by(egui::PointerButton::Middle)
            || (resp.dragged() && ui.input(|i| i.key_down(egui::Key::Space)))
            || (resp.dragged_by(egui::PointerButton::Primary)
                && s.tool == crate::session::Tool::Hand);
        let (vw, vh) = (f64::from(rect.width()), f64::from(rect.height()));
        // View ▸ Zoom In / Out and the like: about the view's centre.
        if let Some(z) = s.zoom_to.take() {
            let c = (
                s.scroll.0 + vw / (2.0 * s.zoom),
                s.scroll.1 + vh / (2.0 * s.zoom),
            );
            s.zoom = z.clamp(min_zoom, max_zoom);
            s.scroll = (c.0 - vw / (2.0 * s.zoom), c.1 - vh / (2.0 * s.zoom));
            s.recentre = false;
            s.fit_window = false;
        }
        // The Zoom tool, as legacy 5.5's: a click doubles the magnification (Reduce, or Alt: halves
        // it) and centres the clicked point; a step above 2000% stops there, one below 8% is not
        // taken. A drag zooms its rectangle to fill the view, centred.
        if s.tool == crate::session::Tool::Zoom {
            let to_stage = |pt: egui::Pos2, s: &Session| {
                (
                    s.scroll.0 + f64::from(pt.x - rect.left()) / s.zoom,
                    s.scroll.1 + f64::from(pt.y - rect.top()) / s.zoom,
                )
            };
            let mut target = None;
            if resp.clicked()
                && let Some(pt) = resp.interact_pointer_pos()
            {
                let out = s.zoom_reduce != ui.input(|i| i.modifiers.alt);
                let z = if out { s.zoom / 2.0 } else { s.zoom * 2.0 };
                if z >= min_zoom {
                    target = Some((to_stage(pt, s), z.min(max_zoom)));
                }
            }
            if resp.drag_started_by(egui::PointerButton::Primary)
                && let Some(pt) = ui.input(|i| i.pointer.press_origin())
            {
                self.zoom_marquee = Some((pt, pt));
            }
            if let Some((a, _)) = self.zoom_marquee {
                let b = ui.input(|i| i.pointer.interact_pos()).unwrap_or(a);
                self.zoom_marquee = Some((a, b));
                if resp.drag_stopped() {
                    self.zoom_marquee = None;
                    let (p, q) = (to_stage(a, s), to_stage(b, s));
                    let (w, h) = ((q.0 - p.0).abs(), (q.1 - p.1).abs());
                    if w * s.zoom > 2.0 && h * s.zoom > 2.0 {
                        let z = (vw / w).min(vh / h).clamp(min_zoom, max_zoom);
                        target = Some((((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0), z));
                    }
                }
            }
            if let Some((c, z)) = target {
                s.zoom = z;
                s.scroll = (c.0 - vw / (2.0 * z), c.1 - vh / (2.0 * z));
                s.recentre = false;
                s.fit_window = false;
            }
        } else {
            self.zoom_marquee = None;
        }
        if panning {
            let d = resp.drag_delta();
            s.scroll.0 -= f64::from(d.x) / s.zoom;
            s.scroll.1 -= f64::from(d.y) / s.zoom;
            s.recentre = false;
            s.fit_window = false;
        }

        if no_pasteboard {
            let (w, h) = (
                f64::from(rect.width()) / s.zoom,
                f64::from(rect.height()) / s.zoom,
            );
            s.scroll = (
                s.scroll.0.clamp(0.0, (sw - w).max(0.0)),
                s.scroll.1.clamp(0.0, (sh - h).max(0.0)),
            );
        }
        let ppp = ui.ctx().pixels_per_point();
        let size = [
            (rect.width() * ppp).round().max(1.0) as usize,
            (rect.height() * ppp).round().max(1.0) as usize,
        ];
        let key = Key {
            timeline: s.current().timeline.clone(),
            frame: s.current().frame,
            size,
            zoom: s.zoom,
            scroll: s.scroll,
            revision: s.revision,
            previews: s.renderer.previews.lock().map_or(0, |p| p.done.len()),
            videos: s.renderer.previews.lock().map_or(0, |p| p.video_stamp),
            place: in_place.map(|(_, m)| m),
            moving: None,
            onion: None,
            button: None,
            group: s.renderer.group_edit.clone(),
            preview: s.preview_mode,
        };
        // Onion skin and Edit Multiple Frames (not while playing).
        let (shown, editable) = if s.playing {
            (Vec::new(), Vec::new())
        } else {
            s.onion_frames()
        };
        let tl_now = s.current().timeline.clone();
        s.renderer.onion = (!shown.is_empty()).then(|| ide_render::Onion {
            timeline: tl_now.clone(),
            frames: shown,
            outlines: s.onion.outlines && !s.onion.multiple,
            multiple: s.onion.multiple,
        });
        let preview = s.preview_mode;
        use crate::session::PreviewMode as Pm;
        s.renderer.edit_frames = (editable.len() > 1).then_some((tl_now, editable));
        let onion_now = (s.renderer.onion.clone(), s.renderer.edit_frames.clone());
        let bg = s.doc.dom.background_color();
        let stage_color = ide_render::shape::color(Some(bg), None);
        self.visible_center = Some(crate::session::apply(
            crate::session::invert(place),
            (
                s.scroll.0 + size[0] as f64 / 2.0 / (s.zoom * f64::from(ppp)),
                s.scroll.1 + size[1] as f64 / 2.0 / (s.zoom * f64::from(ppp)),
            ),
        ));
        let inv = crate::session::invert(place);
        let o = crate::session::apply(inv, s.scroll);
        let z = s.zoom;
        self.shown = Some((
            rect,
            [inv[0] / z, inv[1] / z, inv[2] / z, inv[3] / z, o.0, o.1],
        ));
        let view = View {
            width: size[0] as u32,
            height: size[1] as u32,
            zoom: s.zoom * f64::from(ppp),
            origin: s.scroll,
            aa_n: if matches!(preview, Pm::Outlines | Pm::Fast) {
                1
            } else {
                4
            },
            background: fl_rgba(p.pasteboard),
            stage: (!in_symbol).then_some((sw, sh, stage_color)),
            matrix: place,
            grid: {
                let d = &s.doc.dom;
                let (gx, gy) = d.grid_spacing();
                let c = ide_render::shape::color(Some(d.grid_color()), None);
                // Show over objects: drawn over the artwork below instead.
                (d.grid_visible == Some(true) && !crate::prefs::behavior().grid_over)
                    .then_some((gx, gy, c))
            },
            pixel_grid: {
                // Snap to Pixels' grid at 400% and above (not at 200%), on the stage; X held hides
                // it, C held too, with pixel snapping off meanwhile.
                let held = |k| {
                    !ui.ctx().egui_wants_keyboard_input()
                        && s.text_edit.is_none()
                        && ui.input(|i| i.key_down(k) && i.modifiers.is_none())
                };
                s.pixel_snap_off = held(egui::Key::C);
                let hide = s.pixel_snap_off || held(egui::Key::X);
                (s.doc.dom.pixel_snap == Some(true) && s.zoom >= 4.0 && !in_symbol && !hide)
                    .then_some(ide_render::Rgba {
                        r: 0x94,
                        g: 0x94,
                        b: 0x94,
                        a: 255,
                    })
            },
        };
        // Rulers and guides: drag a guide out of a ruler, move one, or drop it back on a
        // ruler to remove it.
        let guiding = !panning
            && (self.slice_guides(ui, s, &resp, rect, &view)
                || self.guides(ui, s, &resp, rect, &view));
        // A path selected on its own lets go once anything else is selected.
        if !s.selection.is_empty() || !s.parts.is_empty() {
            s.path_pick = None;
        }
        let transforming = !guiding
            && s.tool == crate::session::Tool::FreeTransform
            && self.free_transform(ui, s, &resp, rect, &view, panning);
        // Another tool chosen (or the document left) with a Pen path open: end it.
        if s.tool != crate::session::Tool::Pen
            && self.pen.active()
            && let Some((a, closed)) = self.pen.finish()
            && let Err(e) = s.pen(&a, closed)
        {
            eprintln!("pen: {e}");
        }
        // A file dragged from the Files panel: the app imports it there.
        if let Some(f) = dropped::<crate::files_panel::DraggedFile>(&resp)
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let ppp = f64::from(ui.ctx().pixels_per_point());
            let at = crate::session::apply(
                crate::session::invert(s.place()),
                (
                    view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                    view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
                ),
            );
            self.file_drop = Some((f.0.clone(), at));
        }
        // An item from another document's library: copied in, then placed there.
        if let Some(d) = dropped::<crate::extlib::LibDrag>(&resp)
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let ppp = f64::from(ui.ctx().pixels_per_point());
            let at = crate::session::apply(
                crate::session::invert(s.place()),
                (
                    view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                    view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
                ),
            );
            self.lib_drop = Some(((*d).clone(), at));
        }
        // A symbol dragged from the Library panel: an instance centred where it drops.
        if let Some(items) = dropped::<crate::library::LibItems>(&resp)
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let ppp = f64::from(ui.ctx().pixels_per_point());
            let at = crate::session::apply(
                crate::session::invert(s.place()),
                (
                    view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                    view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
                ),
            );
            // A sound goes onto the current keyframe of the current layer, as in legacy 5.5.
            // Onto a motion tween span, or a video onto a short span: asked first.
            let r = match &items.0[..] {
                [name] if !ide_command::library::is_folder(&s.doc, name) => {
                    if crate::sound::item(&s.doc, name).is_some() {
                        s.add_sound(name)
                    } else if let Some(p) = s.drop_warning(name, at) {
                        s.warning = Some(p);
                        Ok(())
                    } else {
                        s.add_to_stage(name, at)
                    }
                }
                names => s.add_items_to_stage(names, at),
            };
            if let Err(e) = r {
                eprintln!("add to stage: {e}");
            }
            self.invalidate();
        }
        // A right-click selects what is under the pointer (keeping a selection it is part of); on
        // empty stage it deselects, as in legacy 5.5.
        if resp.secondary_clicked()
            && !s.playing
            && let Some(p) = resp.interact_pointer_pos()
        {
            let ppp = f64::from(ui.ctx().pixels_per_point());
            let at = (
                f64::from(p.x - rect.left()) * ppp,
                f64::from(p.y - rect.top()) * ppp,
            );
            let timeline = s.current().timeline.clone();
            let frame = s.current().frame;
            // On a shape hint: the hint menu (Hint Commands), the selection left as it is.
            let q = crate::session::apply(
                crate::session::invert(s.place()),
                (
                    view.origin.0 + at.0 / view.zoom,
                    view.origin.1 + at.1 / view.zoom,
                ),
            );
            self.hint_menu = self.shape_hint_at(s, q);
            let hit = s.renderer.hit(&timeline, frame, &view, at);
            let editing = s.text_edit.as_ref().map(|e| e.path.clone());
            if self.hint_menu.is_some() {
                // Leave the selection.
            } else if editing.is_some() && hit.map(|er| s.path(er)) == editing {
                // In the field being edited: the text menu, editing going on.
            } else {
                if editing.is_some() {
                    s.text_end();
                    self.invalidate();
                }
                match hit {
                    Some(er) if s.selection.contains(&er) => {}
                    Some(er) => {
                        s.selection = vec![er];
                        s.parts.clear();
                    }
                    None => {
                        s.selection.clear();
                        s.parts.clear();
                    }
                }
            }
        }
        self.switch_ext_tool(s);
        let texting = !guiding && !panning && self.text(ui, s, &resp, rect, &view);
        let pressing =
            !guiding && !texting && !panning && self.simple_buttons(ui, s, &resp, rect, &view);
        if let crate::session::Tool::Extensible(i) = s.tool
            && !guiding
            && !panning
        {
            self.ext_tool(ui, s, &resp, rect, &view, usize::from(i));
        } else if guiding || texting || pressing {
            // The guide drag or the text has the pointer.
        } else if s.tool.draws()
            || s.tool.freehand()
            || matches!(
                s.tool,
                crate::session::Tool::PaintBucket
                    | crate::session::Tool::InkBottle
                    | crate::session::Tool::Pen
                    | crate::session::Tool::GradientTransform
                    | crate::session::Tool::Subselection
                    | crate::session::Tool::AddAnchor
                    | crate::session::Tool::DeleteAnchor
                    | crate::session::Tool::ConvertAnchor
                    | crate::session::Tool::Eyedropper
                    | crate::session::Tool::Lasso
                    | crate::session::Tool::Bone
                    | crate::session::Tool::Bind
                    | crate::session::Tool::Rotation3D
                    | crate::session::Tool::Translation3D
            )
        {
            self.draw_tool(ui, s, &resp, rect, &view, panning);
        } else if matches!(
            s.tool,
            crate::session::Tool::Hand | crate::session::Tool::Zoom
        ) {
            // Scrolling and zooming only.
        } else if !transforming {
            self.select_and_drag(ui, s, &resp, rect, &view, panning);
        }
        // The dragged selection is drawn where it is going (the document changes on release).
        // A part's drag moves the selected elements too (a mixed selection), and the reverse.
        s.renderer.moving = self.drag.or(self.part_drag).map(|by| ide_render::Moving {
            timeline: s.current().timeline.clone(),
            elements: s.selection.clone(),
            by,
        });
        // An edit made above rebuilt the renderer: give it the onion skin again.
        (s.renderer.onion, s.renderer.edit_frames) = onion_now;
        // View ▸ Preview Mode.
        s.renderer.outlines = preview == Pm::Outlines;
        s.renderer.text_aa = preview != Pm::AntiAlias;
        s.renderer.button_state = s
            .button_state
            .map(|(er, f)| (s.current().timeline.clone(), er, f));
        let key = Key {
            revision: s.revision,
            previews: s.renderer.previews.lock().map_or(0, |p| p.done.len()),
            videos: s.renderer.previews.lock().map_or(0, |p| p.video_stamp),
            button: s.button_state,
            moving: s.renderer.moving.clone(),
            onion: s.renderer.onion.clone(),
            ..key
        };
        if self.texture.as_ref().is_none_or(|(_, k)| *k != key) {
            let img = match in_place {
                // The parent drawn faded, then the symbol where its instance is.
                Some((d, _)) => {
                    let parent = View {
                        matrix: ide_render::IDENTITY,
                        grid: None,
                        pixel_grid: None,
                        ..view
                    };
                    let (ptl, pf) = (s.path[d].timeline.clone(), s.path[d].frame);
                    let mut under = s.renderer.render(&ptl, pf, &parent);
                    for v in &mut under.argb {
                        let fade = |c: u32| (c + 255) / 2;
                        let (r, g, b) =
                            (fade(*v >> 16 & 0xFF), fade(*v >> 8 & 0xFF), fade(*v & 0xFF));
                        *v = 0xFF00_0000 | r << 16 | g << 8 | b;
                    }
                    s.renderer
                        .render_onto(&key.timeline, key.frame, &view, under)
                }
                // Inside a group: the frame faded, the group drawn over it as it is.
                None if s.renderer.group_edit.is_some() => {
                    let mut under = s.renderer.render(&key.timeline, key.frame, &view);
                    for v in &mut under.argb {
                        let fade = |c: u32| (c + 255) / 2;
                        let (r, g, b) =
                            (fade(*v >> 16 & 0xFF), fade(*v >> 8 & 0xFF), fade(*v & 0xFF));
                        *v = 0xFF00_0000 | r << 16 | g << 8 | b;
                    }
                    s.renderer.render_group_onto(key.frame, &view, under)
                }
                None => s.renderer.render(&key.timeline, key.frame, &view),
            };
            let pixels: Vec<Color32> = img
                .argb
                .iter()
                .map(|&v| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
                .collect();
            self.pixels = (img.argb.clone(), size);
            let image = egui::ColorImage::new(size, pixels);
            match &mut self.texture {
                Some((t, k)) => {
                    t.set(image, TextureOptions::NEAREST);
                    *k = key;
                }
                None => {
                    let t = ui
                        .ctx()
                        .load_texture("stage", image, TextureOptions::NEAREST);
                    self.texture = Some((t, key));
                }
            }
        }
        if let Some((t, _)) = &self.texture {
            ui.painter().image(
                t.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        // Edit Grid's Show over objects: the grid over the artwork, as the renderer draws it
        // under (on the stage, else the whole view; one device pixel wide).
        if s.doc.dom.grid_visible == Some(true) && crate::prefs::behavior().grid_over {
            let d = &s.doc.dom;
            let (gx, gy) = d.grid_spacing();
            let c = ide_render::shape::color(Some(d.grid_color()), None);
            let stroke = egui::Stroke::new(1.0 / ppp, Color32::from_rgb(c.r, c.g, c.b));
            let z = s.zoom * f64::from(ppp);
            let sx = |x: f64| rect.left() + ((x - s.scroll.0) * z).round() as f32 / ppp;
            let sy = |y: f64| rect.top() + ((y - s.scroll.1) * z).round() as f32 / ppp;
            let (x0, y0, x1, y1) = if in_symbol {
                let w = f64::from(rect.width() * ppp) / z;
                let h = f64::from(rect.height() * ppp) / z;
                (s.scroll.0, s.scroll.1, s.scroll.0 + w, s.scroll.1 + h)
            } else {
                (0.0, 0.0, sw, sh)
            };
            let painter = ui.painter_at(rect);
            if gx > 0.0 && gy > 0.0 {
                let mut x = (x0 / gx).ceil() * gx;
                while x <= x1 {
                    painter.vline(sx(x), sy(y0)..=sy(y1), stroke);
                    x += gx;
                }
                let mut y = (y0 / gy).ceil() * gy;
                while y <= y1 {
                    painter.hline(sx(x0)..=sx(x1), sy(y), stroke);
                    y += gy;
                }
            }
        }
        // Stage point to screen point, rounded to device pixels as the renderer fills them.
        let z = s.zoom * f64::from(ppp);
        let scroll = s.scroll;
        // Window ▸ Info's pointer readout: the colour of the element under it.
        self.pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|h| rect.contains(*h))
            .map(|h| {
                let (dx, dy) = (
                    f64::from(h.x - rect.left()) * f64::from(ppp),
                    f64::from(h.y - rect.top()) * f64::from(ppp),
                );
                let at = crate::session::apply(unplace, (scroll.0 + dx / z, scroll.1 + dy / z));
                (at, s.info_color(&view, (dx, dy), at))
            });
        let to_view = |x: f64, y: f64| {
            pos2(
                rect.left() + (((x - scroll.0) * z).round() / f64::from(ppp)) as f32,
                rect.top() + (((y - scroll.1) * z).round() / f64::from(ppp)) as f32,
            )
        };
        // A point of the edited timeline on the screen.
        let to_screen = |x: f64, y: f64| {
            let (x, y) = crate::session::apply(place, (x, y));
            to_view(x, y)
        };
        let painter = ui.painter_at(rect);
        if !matches!(s.current().timeline, TimelineRef::Scene(_)) {
            // The registration point.
            let c = to_screen(0.0, 0.0);
            let stroke = egui::Stroke::new(1.0, Color32::BLACK);
            painter.line_segment([c - Vec2::new(6.0, 0.0), c + Vec2::new(6.0, 0.0)], stroke);
            painter.line_segment([c - Vec2::new(0.0, 6.0), c + Vec2::new(0.0, 6.0)], stroke);
        }
        if no_pasteboard {
            // Nothing past the stage: #C0C0C0 there, a black line along its right and bottom edges.
            let corner = to_view(sw, sh);
            let grey = Color32::from_gray(0xC0);
            let right = Rect::from_min_max(pos2(corner.x, rect.top()), rect.max);
            let below =
                Rect::from_min_max(pos2(rect.left(), corner.y), pos2(corner.x, rect.bottom()));
            painter.rect_filled(right, 0.0, grey);
            painter.rect_filled(below, 0.0, grey);
            let black = egui::Stroke::new(1.0, Color32::BLACK);
            painter.line_segment(
                [
                    pos2(corner.x, rect.top()),
                    pos2(corner.x, corner.y.min(rect.bottom())),
                ],
                black,
            );
            painter.line_segment(
                [
                    pos2(rect.left(), corner.y),
                    pos2(corner.x.min(rect.right()), corner.y),
                ],
                black,
            );
        } else if !in_symbol {
            painter.rect_stroke(
                Rect::from_min_max(to_view(0.0, 0.0), to_view(sw, sh)),
                0.0,
                egui::Stroke::new(1.0, p.border),
                egui::StrokeKind::Outside,
            );
        }
        // View ▸ Show Tab Order: each instance's tab index in a badge at its top left, #FBC926 on
        // #10246A.
        if s.show_tab_order {
            for (er, k) in s.tab_indexes() {
                let Some(b) = s.element_bounds(er) else {
                    continue;
                };
                let at = to_screen(b.0, b.1);
                let text = k.to_string();
                let font = egui::FontId::monospace(8.0);
                let galley =
                    painter.layout_no_wrap(text, font, Color32::from_rgb(0xFB, 0xC9, 0x26));
                let r = Rect::from_min_size(at, galley.size() + Vec2::new(2.0, 1.0));
                painter.rect_filled(r, 0.0, Color32::from_rgb(0x10, 0x24, 0x6A));
                painter.galley(r.min + Vec2::new(1.0, 0.5), galley, Color32::WHITE);
            }
        }
        self.mark_rulers(ui, s, rect, &view, ppp);
        self.draw_guides(&painter, s, rect, &view, ppp);
        self.draw_slice_guides(&painter, s, rect, &view, ppp);
        self.draw_handles(&painter, s, rect, &view, ppp);
        self.draw_text_edit(&painter, s, &to_screen);
        // A selected field's handles, blue as its box.
        if let Some((_, t, false)) = s.sized_text()
            && !s.hide_edges
            && self.drag.is_none()
        {
            let e = ide_model::PageElement::Text(t.clone());
            let ink = highlight_color(s, s.selection[0], Some(&e));
            for (_, at) in text_handles(t) {
                let (x, y) = crate::session::apply(text_matrix(t), at);
                let r = Rect::from_center_size(to_screen(x, y), Vec2::splat(5.0));
                painter.rect_filled(r, 0.0, ink);
            }
        }
        // A selected primitive's handles (Selection tool), and the one being dragged.
        if s.tool == crate::session::Tool::Selection
            && let Some((_, hs)) = primitive_handles(s)
        {
            let c = Color32::from_rgb(0x99, 0x66, 0xCC);
            // While a handle is dragged, the primitive's outline and handles as the drag
            // would leave them (the change itself lands on release, one undo step).
            let preview = self
                .prim_drag
                .and_then(|(er, h, at)| primitive_drag_preview(s, er, h, at));
            let hs = match preview {
                Some((phs, lines)) => {
                    for l in lines {
                        let pts: Vec<egui::Pos2> =
                            l.into_iter().map(|(x, y)| to_screen(x, y)).collect();
                        painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0, c)));
                    }
                    phs
                }
                None => hs,
            };
            // While the selection is being moved, the handles go with it.
            let (ox, oy) = self.drag.unwrap_or((0.0, 0.0));
            for (_, (x, y)) in hs {
                painter.circle_filled(to_screen(x + ox, y + oy), 3.0, c);
            }
            if let Some((_, _, (x, y))) = self.prim_drag {
                painter.circle_stroke(to_screen(x, y), 4.0, egui::Stroke::new(1.5, c));
            }
        }
        self.draw_bones(&painter, s, &to_screen);
        if s.tool == crate::session::Tool::Bind {
            self.draw_bind(&painter, s, &to_screen);
        }
        // Snap Align's guides: dashed lines along the edges the dragged objects line up with.
        for g in &self.align_guides {
            let (a, b) = if g.vertical {
                (to_screen(g.at, g.from), to_screen(g.at, g.to))
            } else {
                (to_screen(g.from, g.at), to_screen(g.to, g.at))
            };
            painter.extend(egui::Shape::dashed_line(
                &[a, b],
                egui::Stroke::new(1.0, Color32::BLACK),
                4.0,
                3.0,
            ));
        }
        // Where the point being drawn or dragged snapped to.
        if let Some((x, y)) = self.snapped {
            painter.circle_stroke(
                to_screen(x, y),
                5.0,
                egui::Stroke::new(1.5, Color32::from_rgb(0x00, 0x66, 0xFF)),
            );
        }
        // Selected parts of shapes: legacy 5.5's dotted pattern over fills, strokes doubled (none
        // with View ▸ Hide Edges).
        let shown_parts = if s.hide_edges {
            Vec::new()
        } else {
            s.parts.clone()
        };
        for (fpath, part) in &shown_parts {
            if fpath.timeline != s.current().timeline {
                continue;
            }
            let Some(map) = ide_command::merge_map(&s.doc, fpath) else {
                continue;
            };
            let (ox, oy) = self.part_drag.or(self.drag).unwrap_or((0.0, 0.0));
            let piece = ide_geom::select::piece(&map, part);
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            let at = |x: f64, y: f64| to_screen(x / k + ox, y / k + oy);
            let mark = Color32::from_rgb(0x30, 0x30, 0x30);
            for e in &piece.edges {
                if e.stroke == 0 {
                    continue;
                }
                let pts: Vec<egui::Pos2> = (0..=8)
                    .map(|i| {
                        let q = e.seg.eval(i as f64 / 8.0);
                        at(q.0, q.1)
                    })
                    .collect();
                painter.add(egui::Shape::dashed_line(
                    &pts,
                    egui::Stroke::new(2.0, mark),
                    2.0,
                    2.0,
                ));
            }
            let faces = piece.faces();
            if faces.cycles.iter().any(|c| c.area2 > 0.0) {
                let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for e in &piece.edges {
                    let b = e.seg.hull_box();
                    x0 = x0.min(b.0 as f64);
                    y0 = y0.min(b.1 as f64);
                    x1 = x1.max(b.2 as f64);
                    y1 = y1.max(b.3 as f64);
                }
                // A dot every 4 screen pixels (at most ~40,000 tests).
                let mut step = 4.0 / s.local_zoom() * k;
                while ((x1 - x0) / step) * ((y1 - y0) / step) > 40_000.0 {
                    step *= 2.0;
                }
                let mut y = y0 + step / 2.0;
                let mut row = 0;
                while y < y1 {
                    let mut x = x0 + step / 2.0 + if row % 2 == 1 { step / 2.0 } else { 0.0 };
                    while x < x1 {
                        if ide_geom::ops::fill_at(&piece, &faces, (x, y)) != 0 {
                            let c = at(x, y);
                            painter.rect_filled(
                                Rect::from_center_size(c, Vec2::splat(1.0)),
                                0.0,
                                mark,
                            );
                        }
                        x += step;
                    }
                    y += step;
                    row += 1;
                }
            }
        }
        // A marquee being dragged (the Selection tool's or the Zoom tool's).
        if let Some((a, b)) = self.marquee.or(self.zoom_marquee) {
            painter.rect_stroke(
                Rect::from_two_pos(a, b),
                0.0,
                egui::Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Middle,
            );
        }
        // A Lasso path left open by another tool or document: dropped.
        if self.lasso_open && s.tool != crate::session::Tool::Lasso {
            self.lasso_open = false;
            self.path.clear();
        }
        // A freehand stroke in progress (an open Lasso path with its line to the pointer).
        let hover = self.lasso_hover.filter(|_| self.lasso_open);
        if self.path.len() + usize::from(hover.is_some()) > 1 {
            use crate::session::Tool;
            let pts: Vec<egui::Pos2> = self
                .path
                .iter()
                .chain(hover.as_ref())
                .map(|p| to_screen(p.0, p.1))
                .collect();
            let (w, c) = match s.tool {
                Tool::Brush => (
                    s.brush_size as f32,
                    s.fill
                        .as_ref()
                        .map(|f| hex_color(&f.color))
                        .unwrap_or(Color32::GRAY),
                ),
                Tool::Eraser => (s.eraser_size as f32, Color32::from_white_alpha(200)),
                _ => (
                    1.0,
                    s.stroke
                        .as_ref()
                        .map(|p| hex_color(&p.paint.color))
                        .unwrap_or(Color32::GRAY),
                ),
            };
            painter.add(egui::Shape::line(pts, egui::Stroke::new(w, c)));
        }
        // The Pen path so far, and the segment to the pointer.
        if self.pen.active() && s.tool == crate::session::Tool::Pen {
            let blue = Color32::from_rgb(0x00, 0x99, 0xFF);
            let mut anchors: Vec<ide_geom::pen::Anchor> = self
                .pen
                .anchors
                .iter()
                .map(|a| {
                    let tw = |p: (f64, f64)| (p.0 * 20.0, p.1 * 20.0);
                    ide_geom::pen::Anchor {
                        p: tw(a.p),
                        cin: a.cin.map(tw),
                        cout: a.cout.map(tw),
                    }
                })
                .collect();
            // The segment to the pointer: Preferences ▸ Show pen preview (off in legacy 5.5 unless
            // set).
            if self.pen.down.is_none()
                && crate::prefs::behavior().pen_preview
                && let Some(h) = ui.input(|i| i.pointer.hover_pos())
                && rect.contains(h)
            {
                let ppp = f64::from(ppp);
                let q = crate::session::apply(
                    unplace,
                    (
                        scroll.0 + f64::from(h.x - rect.left()) * ppp / z,
                        scroll.1 + f64::from(h.y - rect.top()) * ppp / z,
                    ),
                );
                anchors.push(ide_geom::pen::Anchor::corner((q.0 * 20.0, q.1 * 20.0)));
            }
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            for seg in ide_geom::pen::segments(&anchors, false, 10.0) {
                let pts: Vec<egui::Pos2> = (0..=8)
                    .map(|i| {
                        let q = seg.eval(i as f64 / 8.0);
                        to_screen(q.0 / k, q.1 / k)
                    })
                    .collect();
                painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0, blue)));
            }
            for (i, a) in self.pen.anchors.iter().enumerate() {
                let c = to_screen(a.p.0, a.p.1);
                if Some(i) == self.pen.down || i + 1 == self.pen.anchors.len() {
                    for h in [a.cin, a.cout].into_iter().flatten() {
                        let hp = to_screen(h.0, h.1);
                        painter.line_segment([c, hp], egui::Stroke::new(1.0, blue));
                        painter.circle_filled(hp, 2.5, blue);
                    }
                }
                let r = Rect::from_center_size(c, Vec2::splat(5.0));
                // Preferences ▸ Show solid points: the points not being placed solid.
                if crate::prefs::behavior().solid_points && i + 1 != self.pen.anchors.len() {
                    painter.rect_filled(r, 0.0, blue);
                } else if i == 0 {
                    painter.rect_filled(r, 0.0, Color32::WHITE);
                }
                painter.rect_stroke(
                    r,
                    0.0,
                    egui::Stroke::new(1.0, blue),
                    egui::StrokeKind::Middle,
                );
            }
        }
        // The 3D tools' gizmo on the selected movie clip's 3D centre.
        if matches!(
            s.tool,
            crate::session::Tool::Rotation3D | crate::session::Tool::Translation3D
        ) && let Some(c) = s.three_d_centre()
        {
            draw_gizmo(
                &painter,
                s.tool == crate::session::Tool::Rotation3D,
                to_screen(c.0, c.1),
                &s.three_d_axes(),
            );
        }
        // Preferences ▸ General ▸ Show axes for 3d movie clips: each selected 3D clip's X (red), Y
        // (green, up) and Z (blue) axes from its 3D centre, with the other tools than the 3D ones.
        if crate::prefs::behavior().axes_3d
            && !matches!(
                s.tool,
                crate::session::Tool::Rotation3D | crate::session::Tool::Translation3D
            )
        {
            for (c, axes) in s.three_d_axes_shown() {
                let c = to_screen(c.0, c.1);
                let v = |a: [f64; 3]| Vec2::new(a[0] as f32, a[1] as f32) * AXES_3D;
                for (d, col) in [
                    (v(axes[2]), Color32::from_rgb(0x00, 0x00, 0xFF)),
                    (v(axes[0]), Color32::from_rgb(0xFF, 0x00, 0x00)),
                    (v(axes[1]) * -1.0, Color32::from_rgb(0x00, 0xFF, 0x00)),
                ] {
                    painter.line_segment([c, c + d], egui::Stroke::new(1.0, col));
                }
            }
        }
        // The Gradient Transform tool's fill: its extent and handles (as dragged so far).
        if s.tool == crate::session::Tool::GradientTransform
            && let Some((path, i)) = &s.gradient_target
            && let Some(f) = ide_command::fill_frame(&s.doc, path, *i)
        {
            use ide_geom::xfl::FrameKind;
            let f = match self.frame_drag {
                Some((h, f0, from, to)) => drag_frame(f0, h, from, to),
                None => f,
            };
            let c = f.centre;
            let at = |u: f64, v: f64| {
                to_screen(c.0 + f.ex.0 * u + f.ey.0 * v, c.1 + f.ex.1 * u + f.ey.1 * v)
            };
            let line = egui::Stroke::new(1.0, Color32::from_rgb(0x00, 0x99, 0xFF));
            match f.kind {
                FrameKind::Linear => {
                    painter.line_segment([at(-1.0, -1.0), at(-1.0, 1.0)], line);
                    painter.line_segment([at(1.0, -1.0), at(1.0, 1.0)], line);
                }
                FrameKind::Radial => {
                    let pts: Vec<egui::Pos2> = (0..=64)
                        .map(|k| {
                            let t = std::f64::consts::TAU * f64::from(k) / 64.0;
                            at(t.cos(), t.sin())
                        })
                        .collect();
                    painter.add(egui::Shape::line(pts, line));
                }
                FrameKind::Bitmap(..) => {
                    let pts = vec![
                        at(-1.0, -1.0),
                        at(1.0, -1.0),
                        at(1.0, 1.0),
                        at(-1.0, 1.0),
                        at(-1.0, -1.0),
                    ];
                    painter.add(egui::Shape::line(pts, line));
                }
            }
            let (ux, uy) = frame_axes(&f, to_screen);
            if f.kind == FrameKind::Radial {
                // The axis, rim to rim.
                painter.line_segment([at(-1.0, 0.0), at(1.0, 0.0)], line);
            }
            for (h, p) in frame_handles(&f) {
                let q = to_screen(p.0, p.1);
                match h {
                    FrameHandle::Centre => {
                        painter.circle_filled(q, 4.0, Color32::WHITE);
                        painter.circle_stroke(q, 4.0, line);
                    }
                    FrameHandle::Focal => {
                        let t = focal_triangle(q, ux, uy);
                        painter.add(egui::Shape::convex_polygon(
                            t.to_vec(),
                            Color32::WHITE,
                            line,
                        ));
                    }
                    FrameHandle::SkewTop | FrameHandle::SkewRight => {
                        // A parallelogram along the edge, leaning like a skew.
                        let (along, across) = if h == FrameHandle::SkewTop {
                            (uy, ux)
                        } else {
                            (ux, uy)
                        };
                        let (a, b) = (along * 6.0, across * 3.0);
                        let lean = along * 2.0;
                        let pts = vec![
                            q - a - b - lean,
                            q + a - b - lean,
                            q + a + b + lean,
                            q - a + b + lean,
                        ];
                        painter.add(egui::Shape::convex_polygon(pts, Color32::WHITE, line));
                    }
                    FrameHandle::Rotate | FrameHandle::Size => {
                        painter.circle_filled(q, 4.0, Color32::WHITE);
                        painter.circle_stroke(q, 4.0, line);
                    }
                    FrameHandle::Width | FrameHandle::Height => {
                        let r = Rect::from_center_size(q, Vec2::splat(7.0));
                        painter.rect_filled(r, 0.0, Color32::WHITE);
                        painter.rect_stroke(r, 0.0, line, egui::StrokeKind::Middle);
                    }
                }
            }
        }
        // The Symmetry Brush's handles: the centre, the axis and the second handle, in green as
        // legacy 5.5 draws them.
        if s.tool == crate::session::Tool::Deco
            && s.deco.effect == crate::session::DecoEffect::SymmetryBrush
        {
            let h = s.symmetry_handles();
            let green = egui::Stroke::new(1.0, Color32::from_rgb(0x00, 0xCC, 0x00));
            let c = to_screen(h.centre.0, h.centre.1);
            let ax = to_screen(h.axis.0, h.axis.1);
            let se = to_screen(h.second.0, h.second.1);
            painter.line_segment([c, ax], green);
            painter.line_segment([c, se], green);
            painter.circle_stroke(c, 5.0, green);
            painter.circle_stroke(ax, 3.5, green);
            painter.circle_stroke(se, 3.5, green);
        }
        // A Selection-tool reshape in progress: the edges it changes, where they go.
        if let Some(r) = self.reshape
            && let Some((map, em)) = ide_command::shape_map(&s.doc, &s.path(r.er))
        {
            let (a, b) = (to_local(em, r.from), to_local(em, r.to));
            let out = ide_geom::select::drag(&map, r.grab, (b.0 - a.0, b.1 - a.1), r.new_corner);
            let line = egui::Stroke::new(1.0, Color32::from_rgb(0x00, 0x99, 0xFF));
            let old: std::collections::HashSet<_> = map.edges.iter().map(|e| e.seg).collect();
            for e in out.edges.iter().filter(|e| !old.contains(&e.seg)) {
                let mut pts = Vec::new();
                e.seg.flatten(16, &mut pts);
                let pts: Vec<egui::Pos2> = std::iter::once(e.seg.from.f())
                    .chain(pts)
                    .map(|p| {
                        let q = to_stage(em, p);
                        to_screen(q.0, q.1)
                    })
                    .collect();
                painter.add(egui::Shape::line(pts, line));
            }
        }
        // The Subselection tool's shape: its path, anchor points, the selected anchor's
        // handles, and a drag in progress.
        if matches!(
            s.tool,
            crate::session::Tool::Subselection
                | crate::session::Tool::Pen
                | crate::session::Tool::AddAnchor
                | crate::session::Tool::DeleteAnchor
                | crate::session::Tool::ConvertAnchor
        ) && let Some((path, sel)) = &s.subsel
            && let Some((map, em)) = ide_command::shape_map(&s.doc, path)
        {
            let blue = Color32::from_rgb(0x00, 0x99, 0xFF);
            let line = egui::Stroke::new(1.0, blue);
            let scr = |p: (f64, f64)| {
                let q = to_stage(em, p);
                to_screen(q.0, q.1)
            };
            // A drag shows the edges it moves where they go (cubics redrawn from their points).
            let mut segs = cubic_segs(s, path, &map);
            let mut map = map;
            let mut by = (0, 0);
            // Handles pulled out of an anchor, or a whole outline moved: shown as if done.
            if let Some((v, at)) = self.convert_drag {
                let l = to_local(em, at);
                let to = ide_geom::Pt::snapped(l.0, l.1);
                if to != v
                    && let Some((m, new)) =
                        ide_geom::cubic::convert_anchor(&map, &segs, v, Some(to))
                {
                    let mut recs = ide_command::shape_cubics(&s.doc, path);
                    recs.extend(new);
                    segs = ide_geom::cubic::match_records(&m, &recs);
                    map = m;
                }
            }
            if let Some((edge, from, to)) = self.outline_drag {
                let (a, b) = (to_local(em, from), to_local(em, to));
                let d = (b.0 - a.0, b.1 - a.1);
                (map, segs) = ide_geom::cubic::outline_at(&map, &segs, edge, d);
                by = (d.0.round() as i64, d.1.round() as i64);
            }
            // The selected anchors of an outline on the move.
            let sel = &sel.map(|v| {
                let p = ide_geom::Pt::snapped((v.x + by.0) as f64, (v.y + by.1) as f64);
                if ide_geom::select::vertices(&map).contains(&p) {
                    p
                } else {
                    v
                }
            });
            let mut shown = map.clone();
            let mut shown_segs = segs.clone();
            let mut hidden = std::collections::HashSet::new();
            if let Some((grab, at)) = self.subsel_drag {
                let l = to_local(em, at);
                let to = ide_geom::Pt::snapped(l.0, l.1);
                let cg = match grab {
                    SubselGrab::Anchor(v) => Some(ide_geom::cubic::Grab::Anchor(v)),
                    SubselGrab::Handle { seg, which, alone } => {
                        Some(ide_geom::cubic::Grab::Handle { seg, which, alone })
                    }
                    SubselGrab::Control(_) => None,
                };
                if let Some(cg) = cg {
                    for (i, p) in ide_geom::cubic::moved(&map, &segs, cg, to) {
                        shown_segs[i].pts = p;
                        hidden.extend(segs[i].edges.iter().map(|&(e, _)| e));
                    }
                }
                match grab {
                    SubselGrab::Anchor(v) => {
                        for e in &mut shown.edges {
                            if e.seg.from == v {
                                e.seg.from = to;
                            }
                            if e.seg.to == v {
                                e.seg.to = to;
                            }
                        }
                    }
                    SubselGrab::Control(i) => {
                        if let Some(e) = shown.edges.get_mut(i) {
                            e.seg.ctrl = Some(to);
                        }
                    }
                    SubselGrab::Handle { .. } => {}
                }
            }
            for (i, e) in shown.edges.iter().enumerate() {
                if hidden.contains(&i) {
                    continue;
                }
                let pts: Vec<egui::Pos2> = (0..=8)
                    .map(|i| scr(e.seg.eval(f64::from(i) / 8.0)))
                    .collect();
                painter.add(egui::Shape::line(pts, line));
            }
            for (i, c) in shown_segs.iter().enumerate() {
                if !segs[i].edges.iter().any(|(e, _)| hidden.contains(e)) {
                    continue;
                }
                let [p0, p1, p2, p3] = c.pts;
                let pts: Vec<egui::Pos2> = (0..=24)
                    .map(|k| {
                        let t = f64::from(k) / 24.0;
                        let u = 1.0 - t;
                        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                        scr((
                            w[0] * p0.0 + w[1] * p1.0 + w[2] * p2.0 + w[3] * p3.0,
                            w[0] * p0.1 + w[1] * p1.1 + w[2] * p2.1 + w[3] * p3.1,
                        ))
                    })
                    .collect();
                painter.add(egui::Shape::line(pts, line));
            }
            let anchors = ide_geom::cubic::anchors(&map, &segs);
            if let Some(v) = sel {
                // The selected anchor's handles, where a drag has them.
                let at = match self.subsel_drag {
                    Some((SubselGrab::Anchor(g), at)) if g == *v => {
                        let l = to_local(em, at);
                        ide_geom::Pt::snapped(l.0, l.1)
                    }
                    _ => *v,
                };
                for (g, c) in subsel_handles(&map, &segs, *v) {
                    let c = match g {
                        SubselGrab::Handle { seg, which, .. } => shown_segs[seg].pts[which],
                        SubselGrab::Control(e) => shown.edges[e].seg.ctrl.map_or(c, |q| q.f()),
                        SubselGrab::Anchor(_) => c,
                    };
                    let (a, b) = (scr(at.f()), scr(c));
                    painter.line_segment([a, b], line);
                    painter.circle_filled(b, 3.0, blue);
                }
                // The far handles of the cubics meeting there, from their own anchors.
                for (g, _) in far_handles(&map, &segs, *v) {
                    if let SubselGrab::Handle { seg, which, .. } = g {
                        let p = shown_segs[seg].pts;
                        let (a, b) = (scr(p[if which == 1 { 0 } else { 3 }]), scr(p[which]));
                        painter.line_segment([a, b], line);
                        painter.circle_filled(b, 3.0, blue);
                    }
                }
            }
            let moved_anchor = self.subsel_drag.and_then(|(g, at)| match g {
                SubselGrab::Anchor(v) => {
                    let l = to_local(em, at);
                    Some((v, ide_geom::Pt::snapped(l.0, l.1)))
                }
                _ => None,
            });
            for v in anchors {
                let shown_v = match moved_anchor {
                    Some((from, to)) if from == v => to,
                    _ => v,
                };
                let v = shown_v;
                let r = Rect::from_center_size(scr(v.f()), Vec2::splat(5.0));
                let is_sel = Some(v) == *sel
                    || s.subsel_more.contains(&v)
                    || moved_anchor.is_some_and(|(f, t)| t == v && Some(f) == *sel);
                // Preferences ▸ Show solid points: unselected points solid, selected hollow.
                if is_sel != crate::prefs::behavior().solid_points {
                    painter.rect_filled(r, 0.0, blue);
                } else {
                    painter.rect_filled(r, 0.0, Color32::WHITE);
                    painter.rect_stroke(r, 0.0, line, egui::StrokeKind::Middle);
                }
            }
        }
        // The shape being drawn, as an outline.
        if let Some((a, b)) = self.drawing
            && let Some(m) = drawn_shape(
                s.tool,
                a,
                b,
                ui.input(|i| i.modifiers.shift),
                ui.input(|i| i.modifiers.alt),
                (s.polystar_sides, s.polystar_star),
                s.tool_shape_options(),
            )
        {
            let outline = egui::Stroke::new(1.0, Color32::from_rgb(0x00, 0x99, 0xFF));
            for e in &m.edges {
                let tw = |p: ide_geom::Pt| {
                    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
                    to_screen(p.x as f64 / k, p.y as f64 / k)
                };
                let pts: Vec<egui::Pos2> = match e.seg.ctrl {
                    None => vec![tw(e.seg.from), tw(e.seg.to)],
                    Some(_) => (0..=8)
                        .map(|i| {
                            let q = e.seg.eval(i as f64 / 8.0);
                            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
                            to_screen(q.0 / k, q.1 / k)
                        })
                        .collect(),
                };
                painter.add(egui::Shape::line(pts, outline));
            }
        }
        // A selected motion tween's path: its segments, the transformation point at every frame
        // (dots), bigger at the path's keyframes, as legacy 5.5 shows it; with the Subselection
        // tool its keyframes' points and handles; a drag shown as it goes.
        if let Some(mp) = s.shown_motion_path() {
            let picked = s.selected_path().is_some();
            let o = mp.origin;
            let at = |q: (f64, f64)| to_screen(o.0 + q.0, o.1 + q.1);
            let green = Color32::from_rgb(0x2a, 0x9d, 0x3a);
            let segs = match &self.path_drag {
                Some(d) => d.preview(&mp.segments),
                None => mp.segments.clone(),
            };
            let moves = segs.iter().any(|g| {
                g.points
                    .iter()
                    .any(|q| (q.0 - g.points[0].0).hypot(q.1 - g.points[0].1) > 0.01)
            });
            if moves {
                for g in &segs {
                    let pts: Vec<egui::Pos2> =
                        (0..=48).map(|i| at(g.eval(f64::from(i) / 48.0))).collect();
                    painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0, green)));
                }
                // A path selected on its own: a solid line, its keyframes' dots only, and with the
                // Free Transform tool a box with eight handles and a centre point (legacy 5.5).
                if picked && s.tool == crate::session::Tool::FreeTransform {
                    let (x0, y0, x1, y1) = segs_bounds(&segs);
                    let (a, b) = (at((x0, y0)), at((x1, y1)));
                    let r = Rect::from_two_pos(a, b);
                    let ink = egui::Stroke::new(1.0, Color32::BLACK);
                    painter.rect_stroke(r, 0.0, ink, egui::StrokeKind::Middle);
                    for hx in [r.left(), r.center().x, r.right()] {
                        for hy in [r.top(), r.center().y, r.bottom()] {
                            let c = egui::pos2(hx, hy);
                            if c == r.center() {
                                painter.circle_filled(c, 3.5, Color32::WHITE);
                                painter.circle_stroke(c, 3.5, ink);
                            } else {
                                painter.rect_filled(
                                    Rect::from_center_size(c, Vec2::splat(5.0)),
                                    0.0,
                                    Color32::BLACK,
                                );
                            }
                        }
                    }
                }
                if self.path_drag.is_none() {
                    let keys: Vec<u32> = segs.iter().flat_map(|g| [g.from, g.to]).collect();
                    for k in 0..mp.duration {
                        let key = keys.contains(&k);
                        if picked && !key {
                            continue;
                        }
                        let q = at(mp.motion.offset(f64::from(k)));
                        painter.circle_filled(
                            q,
                            if key { 3.5 } else { 1.8 },
                            if key { Color32::BLACK } else { green },
                        );
                    }
                }
                if s.tool == crate::session::Tool::Subselection {
                    let blue = Color32::from_rgb(0x30, 0x60, 0xd0);
                    for g in &segs {
                        for (a, h) in [(0, 1), (3, 2)] {
                            let (pa, ph) = (g.points[a], g.points[h]);
                            if (pa.0 - ph.0).hypot(pa.1 - ph.1) > 0.01 {
                                painter
                                    .line_segment([at(pa), at(ph)], egui::Stroke::new(1.0, blue));
                                painter.circle_filled(at(ph), 3.0, blue);
                            }
                        }
                        for a in [0, 3] {
                            painter.rect_stroke(
                                Rect::from_center_size(at(g.points[a]), Vec2::splat(6.0)),
                                0.0,
                                egui::Stroke::new(1.0, blue),
                                egui::StrokeKind::Middle,
                            );
                        }
                    }
                }
            }
        }
        // Shape hints: a circle with its letter, yellow on the tween's first keyframe and green on
        // its end keyframe where it lies on the shape's outline, else red (as legacy 5.5).
        if s.show_hints && !s.playing {
            let on_end = s.hints_at().is_some_and(|a| a.end);
            for (k, at, placed) in s.shape_hint_marks() {
                let at = match self.hint_drag {
                    Some((dk, q)) if dk == k => q,
                    _ => at,
                };
                let c = to_screen(at.0, at.1);
                let fill = match (placed, on_end) {
                    (false, _) => Color32::from_rgb(0xff, 0x33, 0x33),
                    (true, false) => Color32::from_rgb(0xff, 0xee, 0x33),
                    (true, true) => Color32::from_rgb(0x44, 0xcc, 0x44),
                };
                painter.circle_filled(c, 7.0, fill);
                painter.circle_stroke(c, 7.0, egui::Stroke::new(1.0, Color32::BLACK));
                let letter = char::from(b'a' + (k.min(25) as u8)).to_string();
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    letter,
                    egui::FontId::proportional(10.0),
                    Color32::BLACK,
                );
            }
        }
        // Selection: a box round each selected element (moved by a drag in progress), in legacy
        // 5.5's highlight colour for its kind. An instance's or a text field's box turns with it; a
        // group's, a drawing object's or a primitive's stays square to the stage.
        let (ddx, ddy) = self.drag.or(self.part_drag).unwrap_or((0.0, 0.0));
        let [a, b, c, d, _, _] = s.place();
        let (ddx, ddy) = (a * ddx + c * ddy, b * ddx + d * ddy);
        let off = Vec2::new((ddx * s.zoom) as f32, (ddy * s.zoom) as f32);
        let timeline = s.current().timeline.clone();
        let frame = s.edit_at();
        // View ▸ Hide Edges: no boxes and no transformation points.
        let boxed = if s.hide_edges {
            Vec::new()
        } else {
            s.selection.clone()
        };
        for er in boxed {
            let e = ide_command::element(&s.doc, &s.path(er));
            let turns = matches!(
                e,
                Some(
                    ide_model::PageElement::SymbolInstance(_)
                        | ide_model::PageElement::BitmapInstance(_)
                        | ide_model::PageElement::Text(_)
                )
            );
            let line = egui::Stroke::new(1.0, highlight_color(s, er, e));
            let instance = matches!(e, Some(ide_model::PageElement::SymbolInstance(_)));
            if turns && let Some(bx) = TransformBox::of(s, er, &view) {
                let screen = |(x, y): (f64, f64)| {
                    rect.min
                        + Vec2::new(
                            ((x - view.origin.0) * view.zoom) as f32 / ppp,
                            ((y - view.origin.1) * view.zoom) as f32 / ppp,
                        )
                        + off
                };
                let pts: Vec<egui::Pos2> = bx.corners().iter().map(|&p| screen(p)).collect();
                painter.add(egui::Shape::closed_line(pts, line));
                // A symbol instance's registration point (its symbol's origin): a small black cross
                // edged in white, as legacy 5.5 marks it.
                if instance {
                    let c = screen(crate::session::apply(bx.m, (0.0, 0.0)));
                    registration_cross(&painter, c, ppp);
                    // Its transformation point: a hollow ring (Free Transform draws its
                    // own, filled, with the handles).
                    if s.tool != crate::session::Tool::FreeTransform {
                        let tp = screen(selected_pivot(s, er).unwrap_or_else(|| bx.centre()));
                        painter.circle_stroke(tp, 3.5, egui::Stroke::new(1.0, Color32::BLACK));
                        painter.circle_stroke(tp, 2.5, egui::Stroke::new(1.0, Color32::WHITE));
                    }
                }
                continue;
            }
            if let Some((x0, y0, x1, y1)) = s.renderer.element_rect(&timeline, frame, er, &view) {
                let k = 1.0 / ppp;
                let r = Rect::from_min_max(
                    rect.min + Vec2::new(x0 as f32 * k, y0 as f32 * k),
                    rect.min + Vec2::new(x1 as f32 * k, y1 as f32 * k),
                )
                .translate(off);
                painter.rect_stroke(r.expand(1.0), 0.0, line, egui::StrokeKind::Outside);
            }
        }
        self.stage_cursor(ui, s, &resp, rect, &view, panning);
        resp
    }

    /// The tool's cursor over the stage: the system cursor hidden and SplashCraft's own drawn at
    /// the pointer ([`crate::cursors`]), unless something has set a system cursor this frame (a
    /// text field's handle, an extensible tool's `fl.tools.setCursor`, a button).
    fn stage_cursor(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
        panning: bool,
    ) {
        use crate::cursors::Cursor as C;
        use crate::session::Tool as T;
        let Some(pos) = resp.hover_pos() else { return };
        if !rect.contains(pos)
            || ui.ctx().output(|o| o.cursor_icon) != egui::CursorIcon::Default
            || matches!(s.tool, T::Extensible(_))
        {
            return;
        }
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let q = (
            view.origin.0 + f64::from(pos.x - rect.left()) * ppp / view.zoom,
            view.origin.1 + f64::from(pos.y - rect.top()) * ppp / view.zoom,
        );
        let reach = 4.0 * ppp / view.zoom;
        let alt = ui.input(|i| i.modifiers.alt);
        let space = ui.input(|i| i.key_down(egui::Key::Space));
        let cursor = if panning || space {
            C::Hand
        } else {
            match s.tool {
                T::Selection => self.selection_cursor(s, q, reach, view, pos, rect, ppp),
                T::Subselection | T::GradientTransform | T::ConvertAnchor => C::WhiteArrow,
                T::AddAnchor | T::DeleteAnchor => C::Pen,
                T::FreeTransform => self.transform_cursor(s, q, view, ppp),
                T::Lasso => {
                    if s.magic_wand && !s.lasso_polygon && s.bitmap_fill_at(q) {
                        C::MagicWand
                    } else {
                        C::Lasso
                    }
                }
                T::Pen => {
                    let first = self.pen.anchors.first().map(|a| a.p);
                    let near = first.is_some_and(|f| {
                        self.pen.anchors.len() > 2 && (f.0 - q.0).hypot(f.1 - q.1) <= 2.0 * reach
                    });
                    if near {
                        C::PenClose
                    } else if crate::prefs::behavior().precise_cursors != crate::caps_lock() {
                        // Preferences ▸ Show precise cursors; Caps Lock switches between the
                        // two (the user guide).
                        C::Cross
                    } else {
                        C::Pen
                    }
                }
                T::Text => C::TextCross,
                T::Pencil => C::Pencil,
                T::Brush => C::Footprint {
                    size: s.brush_size as f32,
                    shape: s.brush_shape,
                    eraser: false,
                },
                T::Eraser => C::Footprint {
                    size: s.eraser_size as f32,
                    shape: s.eraser_shape,
                    eraser: true,
                },
                T::PaintBucket => C::Bucket,
                T::InkBottle => C::InkBottle,
                T::Eyedropper => C::Eyedropper,
                T::Hand => C::Hand,
                T::Zoom => {
                    if alt != s.zoom_reduce {
                        C::ZoomOut
                    } else {
                        C::ZoomIn
                    }
                }
                T::Bone => C::Bone,
                T::Deco => C::Deco,
                T::SprayBrush => C::Spray,
                T::Rotation3D | T::Translation3D => {
                    let handle = self.three_d.as_ref().map(|d| d.handle).or_else(|| {
                        let c = s.three_d_centre()?;
                        let at = |p: f64, o: f64| ((p - o) * view.zoom / ppp) as f32;
                        let c =
                            rect.min + Vec2::new(at(c.0, view.origin.0), at(c.1, view.origin.1));
                        gizmo_handle(s.tool == T::Rotation3D, c, &s.three_d_axes(), pos)
                    });
                    handle.map_or(C::WhiteArrow, handle_cursor)
                }
                T::Bind => {
                    let rigged = armature_joints(s)
                        .iter()
                        .any(|(er, _, _)| s.is_shape_armature(*er));
                    // With a shape armature: the arrow and bone everywhere (`st/bind_*`); without,
                    // the bone and ⊘.
                    if rigged { C::ArrowBone } else { C::BindNone }
                }
                T::Line
                | T::Rectangle
                | T::Oval
                | T::PolyStar
                | T::RectanglePrimitive
                | T::OvalPrimitive => C::Cross,
                _ => C::Arrow,
            }
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("stage cursor"),
        ));
        crate::cursors::draw(&painter, pos, cursor);
    }

    /// The Selection tool's cursor at `q` (stage pixels): over a bone or joint, an object, a
    /// shape's fill or a line.
    #[allow(clippy::too_many_arguments)]
    fn selection_cursor(
        &self,
        s: &mut Session,
        q: (f64, f64),
        reach: f64,
        view: &View,
        pos: egui::Pos2,
        rect: Rect,
        ppp: f64,
    ) -> crate::cursors::Cursor {
        use crate::cursors::Cursor as C;
        if self.drag.is_some() {
            return C::ArrowMove;
        }
        let near_joint = armature_joints(s)
            .iter()
            .any(|(_, j, li)| bones_shown(s, *li) && (j.at.0 - q.0).hypot(j.at.1 - q.1) <= reach);
        if near_joint || bone_at(s, q, reach).is_some() {
            return C::ArrowBone;
        }
        let px = (
            f64::from(pos.x - rect.left()) * ppp,
            f64::from(pos.y - rect.top()) * ppp,
        );
        let tl = s.current().timeline.clone();
        let frame = s.current().frame;
        let Some(er) = s.renderer.hit(&tl, frame, view, px) else {
            return C::Arrow;
        };
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        match s.shape_hover(er, q, reach * k) {
            Some(ide_geom::select::Hover::Line) => C::ArrowArc,
            Some(ide_geom::select::Hover::Corner) => C::ArrowCorner,
            _ => C::ArrowMove,
        }
    }

    /// Free Transform's cursor at `q`: resize on a handle (along it, from the box's centre),
    /// rotate just outside a corner, move inside, else the arrow (as `free_transform` picks).
    fn transform_cursor(
        &self,
        s: &mut Session,
        q: (f64, f64),
        view: &View,
        ppp: f64,
    ) -> crate::cursors::Cursor {
        use crate::cursors::Cursor as C;
        let Some((er, bx)) = ft_target(s, view) else {
            return C::Arrow;
        };
        // Distort and Envelope move single points of a shape's (or a part's) outline.
        if (s.distort || s.envelope)
            && er.map_or(s.selection.is_empty(), |er| {
                ide_command::transform::can_distort(&s.doc, &s.path(er))
            })
        {
            return C::WhiteArrow;
        }
        let near = 6.0 * ppp / view.zoom;
        let far = 20.0 * ppp / view.zoom;
        let hs = bx.handles();
        let dist = |h: (f64, f64)| (h.0 - q.0).hypot(h.1 - q.1);
        if let Some(i) = (0..8).find(|&i| dist(hs[i]) <= near) {
            if s.ft_rotate {
                if i % 2 == 0 {
                    return C::Rotate;
                }
                let (a, b) = (hs[i - 1], hs[(i + 1) % 8]);
                return C::Skew((b.1 - a.1).atan2(b.0 - a.0) as f32);
            }
            let c = bx.centre();
            return C::Resize(((hs[i].1 - c.1).atan2(hs[i].0 - c.0)) as f32);
        }
        if s.ft_scale {
            return if bx.contains(q) {
                C::ArrowMove
            } else {
                C::Arrow
            };
        }
        if let Some(i) = skew_side(&hs, q, near) {
            let (a, b) = (hs[i - 1], hs[(i + 1) % 8]);
            return C::Skew((b.1 - a.1).atan2(b.0 - a.0) as f32);
        }
        if bx.contains(q) {
            return C::ArrowMove;
        }
        if [0, 2, 4, 6].iter().any(|&i| dist(hs[i]) <= far) {
            return C::Rotate;
        }
        C::Arrow
    }

    /// Free Transform: handles on the selected element's box; dragging a corner or edge
    /// scales it about the opposite handle, dragging just outside a corner rotates it about
    /// the box's centre. Returns whether a handle drag is in progress (the click is ours).
    fn free_transform(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
        panning: bool,
    ) -> bool {
        if panning || s.playing {
            return false;
        }
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let to_stage = |p: egui::Pos2| {
            (
                view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
            )
        };
        let Some((er, bx)) = ft_target(s, view) else {
            self.transform = None;
            return false;
        };
        // Envelope: shapes only; the outline's anchors and tangent handles bend them. (Parts of
        // shapes too: cut out, warped and merged again.)
        let shape_or_part = er.map_or(s.selection.is_empty(), |er| {
            ide_command::transform::can_distort(&s.doc, &s.path(er))
        });
        if s.envelope && shape_or_part {
            return self.envelope_tool(s, resp, er, &to_stage, near_px(ppp, view.zoom));
        }
        self.envelope = None;
        // Distort: shapes and parts only; corners and sides move on their own. Without the option,
        // Command (Ctrl) held as a handle is pressed does the same; on other elements it does
        // nothing.
        if s.distort && shape_or_part {
            return self.distort(s, resp, er, &to_stage, near_px(ppp, view.zoom));
        }
        let command = ui.input(|i| i.modifiers.command);
        if shape_or_part
            && (self.distort_drag.is_some() || command)
            && self.distort(s, resp, er, &to_stage, near_px(ppp, view.zoom))
        {
            return true;
        }
        // A part has no transformation point of its own: its box's centre.
        let pivot = ft_pivot(s, er);
        // A double-click on the transformation point puts it on the registration point.
        if resp.double_clicked()
            && let Some(p) = resp.interact_pointer_pos()
            && let (Some(c), Some(e)) = (pivot, er)
            && {
                let sp = to_stage(p);
                (c.0 - sp.0).hypot(c.1 - sp.1) <= 6.0 * ppp / view.zoom
            }
            && let Some(reg) =
                ide_command::transform::registration_point_at(&s.doc, &s.path(e), s.edit_at())
        {
            self.tp_drag = None;
            match ide_command::transform::set_transformation_point_at(
                &s.doc,
                &s.path(e),
                s.edit_at(),
                reg,
            ) {
                Ok(c) => {
                    let _ = s.edit("Set Transformation Point", c);
                }
                Err(e) => eprintln!("transformation point: {e}"),
            }
            return true;
        }
        // The transformation point (the circle): drag to move it.
        if let Some((e, at)) = &mut self.tp_drag {
            if resp.dragged_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                *at = to_stage(p);
            }
            if resp.drag_stopped() {
                let (e, at) = (*e, *at);
                self.tp_drag = None;
                let local = crate::session::apply(crate::session::invert(s.place()), at);
                let Some(e) = e else {
                    s.set_many_pivot(local);
                    return true;
                };
                match ide_command::transform::set_transformation_point_at(
                    &s.doc,
                    &s.path(e),
                    s.edit_at(),
                    local,
                ) {
                    Ok(c) => {
                        let _ = s.edit("Transformation Point", c);
                    }
                    Err(e) => eprintln!("transformation point: {e}"),
                }
            }
            return true;
        }
        // The handle under the press: by the time egui recognises a drag the pointer has
        // moved past its threshold, often out of a 6-pixel handle's reach.
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
        {
            let sp = to_stage(p);
            // Within 6 screen pixels of a handle: scale; 6 to 20 outside a corner: rotate.
            let near = 6.0 * ppp / view.zoom;
            let far = 20.0 * ppp / view.zoom;
            if let Some(c) = pivot
                && (c.0 - sp.0).hypot(c.1 - sp.1) <= near
            {
                self.tp_drag = Some((er, c));
                return true;
            }
            let hs = bx.handles();
            let dist = |h: (f64, f64)| ((h.0 - sp.0).powi(2) + (h.1 - sp.1).powi(2)).sqrt();
            let mut pick = (0..8).find(|&i| dist(hs[i]) <= near);
            let mut side = pick.is_none().then(|| skew_side(&hs, sp, near)).flatten();
            let inside = bx.contains(sp);
            let mut corner = [0, 2, 4, 6]
                .into_iter()
                .filter(|&i| dist(hs[i]) <= far)
                .min_by(|&a, &b| dist(hs[a]).total_cmp(&dist(hs[b])));
            let mut rotate = pick.is_none() && side.is_none() && !inside && corner.is_some();
            // Command on a handle of something that can't be distorted: nothing.
            if command && (pick.is_some() || side.is_some()) {
                pick = None;
                side = None;
            }
            // Modify ▸ Transform ▸ Scale: every handle scales, nothing rotates or skews.
            if s.ft_scale {
                side = None;
                rotate = false;
            }
            // Rotate and Skew: a corner handle rotates, a side's handle skews, nothing scales.
            if s.ft_rotate
                && let Some(i) = pick
            {
                pick = None;
                if i % 2 == 0 {
                    rotate = true;
                    corner = Some(i);
                } else {
                    side = Some(i);
                }
            }
            // Skew about the transformation point, or with Alt the opposite side; a raw shape the
            // other way round.
            let (alt, shift) = ui.input(|inp| (inp.modifiers.alt, inp.modifiers.shift));
            let shape = er.is_none_or(|er| {
                matches!(
                    ide_command::element(&s.doc, &s.path(er)),
                    Some(ide_model::PageElement::Shape(_) | ide_model::PageElement::Primitive(_))
                )
            });
            let skew = side.map(|i| {
                let hb = handles(bx.r);
                let horizontal = matches!(i, 1 | 5);
                let opposite = hb[(i + 4) % 8];
                let about = if alt != shape {
                    opposite
                } else {
                    let c = pivot.unwrap_or_else(|| bx.centre());
                    crate::session::apply(crate::session::invert(bx.m), c)
                };
                (i, if horizontal { about.1 } else { about.0 })
            });
            if pick.is_some() || rotate || skew.is_some() {
                self.transform = Some(TransformDrag {
                    er,
                    frame: bx,
                    handle: pick,
                    skew,
                    pivot: pivot.unwrap_or_else(|| bx.centre()),
                    corner: corner.filter(|_| rotate),
                    start: sp,
                    now: sp,
                    shape,
                    alt,
                    shift,
                });
            }
        }
        let Some(t) = &mut self.transform else {
            return false;
        };
        if resp.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
        {
            t.now = to_stage(p);
            (t.alt, t.shift) = ui.input(|inp| (inp.modifiers.alt, inp.modifiers.shift));
        }
        if resp.drag_stopped() {
            let t = *t;
            self.transform = None;
            let label = if t.skew.is_some() {
                "Skew"
            } else if t.handle.is_some() {
                "Scale"
            } else {
                "Rotate"
            };
            // Worked out on the stage: in the edited timeline's own coordinates.
            let place = s.place();
            let by = crate::session::compose(
                crate::session::invert(place),
                crate::session::compose(t.by(), place),
            );
            let Some(er) = t.er else {
                let done = if s.many_box().is_some() {
                    let rotate = t.handle.is_none() && t.skew.is_none();
                    s.transform_many(by, rotate, label)
                } else {
                    s.transform_parts(by, label)
                };
                if let Err(e) = done {
                    eprintln!("free transform: {e}");
                }
                return true;
            };
            let path = s.path(er);
            // In a motion tween: keyed at this frame.
            if let Some(c) = ide_command::motion::transform_by_in_span(
                &s.doc,
                &path,
                s.edit_at(),
                by,
                t.handle.is_none() && t.skew.is_none(),
            ) {
                if let Ok(c) = c {
                    let _ = s.edit(label, c);
                }
                return true;
            }
            let transform = ide_command::Command::Transform {
                path: path.clone(),
                by,
            };
            let c = match ide_command::transform::free_transform_point(&s.doc, &path) {
                Some(tp) => ide_command::Command::Batch(vec![tp, transform]),
                None => transform,
            };
            let _ = s.edit(label, c);
        }
        true
    }

    /// Free Transform with Distort: drag a corner or side handle of the selected shape's box;
    /// the shape is distorted when the drag ends. True while a handle is held.
    fn distort(
        &mut self,
        s: &mut Session,
        resp: &egui::Response,
        er: Option<ide_render::ElementRef>,
        to_stage: &dyn Fn(egui::Pos2) -> (f64, f64),
        near: f64,
    ) -> bool {
        // The box: the shape's bounds, or the selected parts'.
        let bounds = || match er {
            Some(er) => ide_command::align::bounds(&s.doc, &s.path(er))
                .map(|b| (b[0] / 20.0, b[1] / 20.0, b[2] / 20.0, b[3] / 20.0)),
            None => s.part_bounds(),
        };
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
            && let Some(b) = bounds()
        {
            let place = s.place();
            let c = [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)]
                .map(|q| crate::session::apply(place, q));
            let hs: Vec<(f64, f64)> = (0..8)
                .map(|i| {
                    let (a, b) = (c[i / 2], c[(i / 2 + 1) % 4]);
                    if i.is_multiple_of(2) {
                        a
                    } else {
                        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
                    }
                })
                .collect();
            let sp = to_stage(p);
            if let Some(h) = (0..8).find(|&i| (hs[i].0 - sp.0).hypot(hs[i].1 - sp.1) <= near) {
                self.distort_drag = Some((c, h, sp, sp));
            }
        }
        let Some((c, h, start, _)) = self.distort_drag else {
            return false;
        };
        if let Some(p) = resp.interact_pointer_pos() {
            self.distort_drag = Some((c, h, start, to_stage(p)));
        }
        self.distort_taper = resp.ctx.input(|i| i.modifiers.shift);
        if resp.drag_stopped() {
            let now = self.distort_drag.map_or(start, |d| d.3);
            self.distort_drag = None;
            let unplace = crate::session::invert(s.place());
            let corners = distorted(c, h, (now.0 - start.0, now.1 - start.1), self.distort_taper)
                .map(|q| crate::session::apply(unplace, q));
            let done = match er {
                Some(_) => s.distort_selection(corners),
                None => s.distort_parts(corners),
            };
            if let Err(e) = done {
                eprintln!("distort: {e}");
            }
        }
        true
    }

    /// Free Transform with Envelope: drag an anchor (its tangent handles go with it) or a tangent
    /// handle of the selected shape's envelope; the shape is warped when the drag ends. True while
    /// a handle is held.
    fn envelope_tool(
        &mut self,
        s: &mut Session,
        resp: &egui::Response,
        er: Option<ide_render::ElementRef>,
        to_stage: &dyn Fn(egui::Pos2) -> (f64, f64),
        near: f64,
    ) -> bool {
        // What the document holds now: the shape, or the part's frame's shape.
        let (path, frame) = match er {
            Some(er) => (Some(s.path(er)), None),
            None => match &s.parts[..] {
                [(f, _)] => (None, Some(f.clone())),
                _ => return false,
            },
        };
        let shape = match (&path, &frame) {
            (Some(path), _) => match ide_command::element(&s.doc, path) {
                Some(ide_model::PageElement::Shape(sh)) => sh.clone(),
                _ => return false,
            },
            (None, Some(f)) => match ide_command::merge_shape_of(&s.doc, f) {
                Some(sh) => sh,
                None => return false,
            },
            _ => return false,
        };
        let current = self
            .envelope
            .as_ref()
            .is_some_and(|e| e.er == er && e.holds == shape);
        if !current {
            let start = match (&path, &frame) {
                (Some(path), _) => {
                    ide_command::transform::envelope_box(&s.doc, path).map(|b| (b, None))
                }
                (None, Some(f)) => ide_command::merge_map(&s.doc, f).and_then(|m| {
                    let part = s.parts[0].1.clone();
                    let b = ide_geom::select::bounds(&ide_geom::select::piece(&m, &part))?;
                    (b.2 > b.0 && b.3 > b.1).then_some((b, Some((f.clone(), m, part))))
                }),
                _ => None,
            };
            let Some((b, part)) = start else {
                self.envelope = None;
                return false;
            };
            self.envelope = Some(EnvelopeEdit {
                er,
                part,
                holds: shape.clone(),
                original: shape,
                b,
                env: ide_geom::ops::envelope_of(b),
                drag: None,
            });
        }
        let Some(e) = self.envelope.as_mut() else {
            return false;
        };
        let unplace = crate::session::invert(s.place());
        let local = |p: egui::Pos2| crate::session::apply(unplace, to_stage(p));
        // `near` is in stage pixels; the handles are in the edited timeline's.
        let [a, b, c, d, _, _] = unplace;
        let reach = near * (a * d - b * c).abs().sqrt();
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
        {
            let q = local(p);
            let hs = ide_geom::ops::envelope_handles(&e.env);
            // Anchors first: a tangent handle can sit on its anchor.
            if let Some(h) = (0..24).find(|&h| (hs[h].0 - q.0).hypot(hs[h].1 - q.1) <= reach) {
                e.drag = Some((h, q, q));
            }
        }
        let Some((h, start, _)) = e.drag else {
            return false;
        };
        if let Some(p) = resp.interact_pointer_pos() {
            e.drag = Some((h, start, local(p)));
        }
        if resp.drag_stopped() {
            let env = e.shown();
            e.drag = None;
            let done = match (&path, &e.part) {
                (Some(path), _) => {
                    let cmd = ide_command::transform::envelope(path, &e.original, e.b, &env);
                    s.edit("Envelope", cmd)
                }
                (None, Some((f, m, part))) => {
                    let (f, m, part, b) = (f.clone(), m.clone(), part.clone(), e.b);
                    s.envelope_part(&f, &m, &part, b, &env)
                }
                _ => Ok(()),
            };
            match done {
                Ok(()) => {
                    let now = match (&path, &frame) {
                        (Some(path), _) => match ide_command::element(&s.doc, path) {
                            Some(ide_model::PageElement::Shape(sh)) => Some(sh.clone()),
                            _ => None,
                        },
                        (None, Some(f)) => ide_command::merge_shape_of(&s.doc, f),
                        _ => None,
                    };
                    if let Some(e) = self.envelope.as_mut()
                        && let Some(sh) = now
                    {
                        e.env = env;
                        e.holds = sh;
                    }
                }
                Err(err) => eprintln!("envelope: {err}"),
            }
        }
        true
    }

    /// Line, Rectangle, Oval: drag to draw (merge drawing into the current frame's shape).
    /// Paint Bucket: click to fill the area under the pointer.
    /// Starts dragging the selected parts of shapes, pressed at `p` (stage pixels).
    fn start_part_drag(&mut self, s: &Session, p: (f64, f64)) {
        let held = s.parts_snapper(p);
        self.part_held = held.as_ref().map(|h| h.1);
        self.snapper = held.map(|h| h.0);
        self.snapped = None;
        self.part_drag = Some((0.0, 0.0));
        self.part_moved = (0.0, 0.0);
        self.aligner = s.parts_snap_align();
    }

    /// While a selected part is being dragged: follows the pointer, and moves the part
    /// when the drag ends. False when no part is being dragged.
    fn drag_part(&mut self, s: &mut Session, resp: &egui::Response) -> bool {
        if self.part_drag.is_none() {
            return false;
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            // From the press: the movement that began the drag counts too.
            let (from, now) = resp
                .ctx
                .input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
            if let (Some(from), Some(now)) = (from, now) {
                let delta = now - from;
                self.part_moved = s.local_delta(delta.x, delta.y);
            }
            // Shift: along 0°, 45° or 90°.
            let mut d = if resp.ctx.input(|i| i.modifiers.shift) {
                constrain_45(self.part_moved)
            } else {
                self.part_moved
            };
            // The corner or middle it is held by snaps.
            if let Some(h) = self.part_held {
                let to = self.snap(s, (h.0 + d.0, h.1 + d.1));
                d = (to.0 - h.0, to.1 - h.1);
            }
            // Snap Align, as for elements.
            self.align_guides.clear();
            if self.snapped.is_none()
                && let Some((al, b)) = &self.aligner
            {
                let moved_box = [b[0] + d.0, b[1] + d.1, b[2] + d.0, b[3] + d.1];
                let (shift, guides) = al.align(moved_box, s.align_reach());
                d = (d.0 + shift.0, d.1 + shift.1);
                self.align_guides = guides;
            }
            self.part_drag = Some(d);
        }
        if resp.drag_stopped() {
            let (dx, dy) = self.part_drag.take().unwrap_or_default();
            self.part_held = None;
            self.snapper = None;
            self.snapped = None;
            self.aligner = None;
            self.align_guides.clear();
            if resp
                .ctx
                .pointer_latest_pos()
                .is_some_and(|p| crate::library::over_list(&resp.ctx, p))
            {
                self.to_library = true;
                return true;
            }
            // Moves land on whole twips; selected elements move with the part.
            // Option (Alt) moves a copy.
            let tw = |v: f64| (v * 20.0).round() / 20.0;
            if resp.ctx.input(|i| i.modifiers.alt) {
                if let Err(e) = s.copy_selection_by(tw(dx), tw(dy)) {
                    log::warn!("copy drag: {e}");
                }
            } else {
                s.move_selection(tw(dx), tw(dy));
            }
        }
        true
    }

    /// The Bone tool: a drag from a symbol instance (or an armature's joint) to another
    /// instance joins them with a bone; a drag inside a shape's fill (or from a shape
    /// armature's joint) to a point inside it puts a bone in the shape.
    fn bone_tool(
        &mut self,
        s: &mut Session,
        resp: &egui::Response,
        hit_at: &dyn Fn(&mut Session, egui::Pos2) -> Option<ide_render::ElementRef>,
        to_stage: &dyn Fn(egui::Pos2) -> (f64, f64),
    ) {
        // ActionScript 2.0: no bones; legacy 5.5 says so on the press.
        if crate::extlib::as_version(&s.doc) < 3 {
            if resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked() {
                s.warning = Some(crate::warnings::Pending::new(
                    crate::prefs::WARN_IK_BONES,
                    crate::warnings::Then::Nothing,
                ));
            }
            return;
        }
        let instance = |s: &Session, er: ide_render::ElementRef| {
            matches!(
                ide_command::element(&s.doc, &s.path(er)),
                Some(ide_model::PageElement::SymbolInstance(_))
            )
        };
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
        {
            let q = to_stage(p);
            // An armature's joint near the press: the bone starts there.
            let reach = 6.0 / s.local_zoom().max(1e-6);
            let joint = armature_joints(s)
                .into_iter()
                .filter(|(_, j, _)| (j.at.0 - q.0).hypot(j.at.1 - q.1) <= reach)
                .min_by(|a, b| {
                    let d = |j: &ide_command::ik::Joint| (j.at.0 - q.0).hypot(j.at.1 - q.1);
                    d(&a.1).total_cmp(&d(&b.1))
                })
                .map(|(er, j, _)| (er, j.at, Some(j.node)));
            let start = joint.or_else(|| {
                hit_at(s, p)
                    .filter(|er| instance(s, *er) || s.is_plain_shape(*er))
                    .map(|er| (er, q, None))
            });
            self.bone_drag = start.map(|(er, at, node)| (er, at, at, p, node));
        }
        if let Some(d) = &mut self.bone_drag
            && resp.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
        {
            d.2 = to_stage(p);
            d.3 = p;
        }
        if resp.drag_stopped()
            && let Some((head, from, to, p, node)) = self.bone_drag.take()
        {
            // In a shape: the tail anywhere inside it (not a shape of strokes only).
            if s.is_stroke_only_shape(head) {
                s.notice = Some("IK Bone cannot be applied to stroke.".into());
                return;
            }
            if s.is_plain_shape(head) || s.is_shape_armature(head) {
                if let Err(e) = s.add_shape_bone(head, node.as_deref(), from, to) {
                    eprintln!("bone: {e}");
                }
                return;
            }
            let tail = hit_at(s, p).filter(|er| *er != head && instance(s, *er));
            if let Some(tail) = tail
                && let Err(e) = s.add_bone(head, from, tail, to)
            {
                eprintln!("bone: {e}");
            }
        }
    }

    /// The Bind tool: click a shape armature's bone or outline point to pick it, or drag a marquee
    /// (from anywhere but a point or bone) to pick the points in it, Shift adding to those picked.
    /// With a bone picked, Shift-click a point to bind it to the bone too, Ctrl-click (Command on
    /// the Mac) to toggle it; with points picked, the same on a bone (Ctrl-click unbinds them all
    /// when all follow it, else binds those that don't). A drag from a point (of those picked) to a
    /// bone binds the points to that bone only; one from a bone to a point makes that point the
    /// bone's only one.
    fn bind_tool(
        &mut self,
        s: &mut Session,
        resp: &egui::Response,
        mods: egui::Modifiers,
        to_stage: &dyn Fn(egui::Pos2) -> (f64, f64),
    ) {
        use crate::session::BindSel;
        use ide_command::ik_shape::BindEdit as E;
        let reach = 5.0 / s.local_zoom().max(1e-6);
        let hit = |s: &Session, p: egui::Pos2| bind_hit(s, to_stage(p), reach);
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
        {
            match hit(s, p) {
                Some((l, k, h)) => {
                    // From a picked point: all those picked go (`f2`).
                    let h = match (&h, &s.bind_sel) {
                        (BindSel::Points(a), Some((l2, k2, BindSel::Points(all))))
                            if (*l2, *k2) == (l, k) && all.contains(&a[0]) =>
                        {
                            BindSel::Points(all.clone())
                        }
                        _ => h,
                    };
                    self.bind_drag = Some((l, k, h, p, p));
                }
                None => self.bind_marquee = Some((p, p)),
            }
        }
        if let Some(p) = resp.interact_pointer_pos()
            && resp.dragged_by(egui::PointerButton::Primary)
        {
            if let Some(d) = &mut self.bind_drag {
                d.4 = p;
            }
            if let Some(m) = &mut self.bind_marquee {
                m.1 = p;
            }
        }
        if resp.drag_stopped()
            && let Some((a, b)) = self.bind_marquee.take()
        {
            let (qa, qb) = (to_stage(a), to_stage(b));
            let (x0, x1) = (qa.0.min(qb.0), qa.0.max(qb.0));
            let (y0, y1) = (qa.1.min(qb.1), qa.1.max(qb.1));
            let keep = mods.shift;
            let mine = s.bind_sel.as_ref().and_then(|(l, k, h)| match h {
                BindSel::Points(v) if keep => Some((*l, *k, v.clone())),
                _ => None,
            });
            // The points inside, on the armature already picked from when adding, else
            // the first armature with any (the last point is the first again).
            let found = shape_armatures(s)
                .into_iter()
                .find_map(|(l, k, _, anchors, _)| {
                    if mine.as_ref().is_some_and(|m| (m.0, m.1) != (l, k)) {
                        return None;
                    }
                    let n = anchors.len();
                    let inside: Vec<usize> = anchors
                        .iter()
                        .enumerate()
                        .filter(|(i, q)| {
                            (n < 2 || i + 1 < n)
                                && (x0..=x1).contains(&q.0)
                                && (y0..=y1).contains(&q.1)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    (!inside.is_empty()).then_some((l, k, inside))
                });
            match (found, mine) {
                (Some((l, k, inside)), Some((_, _, mut v))) => {
                    v.extend(
                        inside
                            .into_iter()
                            .filter(|i| !v.contains(i))
                            .collect::<Vec<_>>(),
                    );
                    s.bind_sel = Some((l, k, BindSel::Points(v)));
                }
                (Some((l, k, inside)), None) => s.bind_sel = Some((l, k, BindSel::Points(inside))),
                (None, _) if !keep => s.bind_sel = None,
                (None, _) => {}
            }
            return;
        }
        if resp.drag_stopped()
            && let Some((l, k, from, _, p)) = self.bind_drag.take()
        {
            let edit = match (&from, hit(s, p)) {
                (BindSel::Points(a), Some((l2, k2, BindSel::Bone(b)))) if (l2, k2) == (l, k) => {
                    Some(E::PointTo {
                        anchors: a.clone(),
                        bone: b,
                    })
                }
                (BindSel::Bone(b), Some((l2, k2, BindSel::Points(a)))) if (l2, k2) == (l, k) => {
                    Some(E::BoneTo {
                        bone: *b,
                        anchor: a[0],
                    })
                }
                _ => None,
            };
            if let Some(e) = edit {
                if let Err(e) = s.bind_edit(l, k, e) {
                    eprintln!("bind: {e}");
                }
                s.bind_sel = Some((l, k, from));
            }
            return;
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let add = mods.shift;
            let remove = mods.command;
            let Some((l, k, h)) = hit(s, p) else {
                if !add && !remove {
                    s.bind_sel = None;
                }
                return;
            };
            let picked = s
                .bind_sel
                .as_ref()
                .filter(|x| (x.0, x.1) == (l, k))
                .map(|x| x.2.clone());
            let edit = match (picked.as_ref(), &h) {
                (Some(BindSel::Bone(b)), BindSel::Points(a))
                | (Some(BindSel::Points(a)), BindSel::Bone(b))
                    if add || remove =>
                {
                    let (anchors, bone) = (a.clone(), *b);
                    Some(if add {
                        E::Add { anchors, bone }
                    } else {
                        E::Toggle { anchors, bone }
                    })
                }
                _ => None,
            };
            match edit {
                Some(e) => {
                    if let Err(e) = s.bind_edit(l, k, e) {
                        eprintln!("bind: {e}");
                    }
                }
                None => s.bind_sel = Some((l, k, h)),
            }
        }
    }

    /// The Bind tool's marks (as legacy 5.5 draws them): each outline
    /// point a small blue square; a picked bone yellow with its points as yellow squares (a
    /// triangle for a point that follows other bones too); a picked point red, its bones yellow.
    fn draw_bind(
        &self,
        painter: &egui::Painter,
        s: &Session,
        to_screen: &dyn Fn(f64, f64) -> egui::Pos2,
    ) {
        use crate::session::BindSel;
        let yellow = Color32::from_rgb(0xFF, 0xFF, 0x00);
        let red = Color32::from_rgb(0xFF, 0x00, 0x00);
        let blue = Color32::from_rgb(0x00, 0x33, 0xFF);
        let mark = |p: egui::Pos2, c: Color32, multi: bool| {
            let r = 3.5;
            if multi {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        p + Vec2::new(0.0, -r - 1.0),
                        p + Vec2::new(r + 0.5, r),
                        p + Vec2::new(-r - 0.5, r),
                    ],
                    c,
                    egui::Stroke::new(1.0, Color32::BLACK),
                ));
            } else {
                let rr = egui::Rect::from_center_size(p, Vec2::splat(2.0 * r));
                painter.rect_filled(rr, 0.0, c);
                painter.rect_stroke(
                    rr,
                    0.0,
                    egui::Stroke::new(1.0, Color32::BLACK),
                    egui::StrokeKind::Middle,
                );
            }
        };
        for (l, k, joints, anchors, lists) in shape_armatures(s) {
            let picked = s
                .bind_sel
                .as_ref()
                .filter(|x| (x.0, x.1) == (l, k))
                .map(|x| x.2.clone());
            let bone_line = |b: usize| {
                if let Some(j) = joints.get(b)
                    && let Some(h) = j.parent.and_then(|p| joints.get(p))
                {
                    painter.line_segment(
                        [to_screen(h.at.0, h.at.1), to_screen(j.at.0, j.at.1)],
                        egui::Stroke::new(2.0, yellow),
                    );
                }
            };
            match &picked {
                Some(BindSel::Bone(b)) => bone_line(*b),
                Some(BindSel::Points(v)) => {
                    let mut seen: Vec<usize> = Vec::new();
                    for &a in v {
                        for &b in lists.get(a).into_iter().flatten() {
                            if !seen.contains(&b) {
                                seen.push(b);
                                bone_line(b);
                            }
                        }
                    }
                }
                None => {}
            }
            for (a, p) in anchors.iter().enumerate() {
                let q = to_screen(p.0, p.1);
                let list = lists.get(a).map_or(&[][..], Vec::as_slice);
                // The last point is the first again.
                let me = if a + 1 == anchors.len() && a > 0 {
                    0
                } else {
                    a
                };
                match &picked {
                    Some(BindSel::Points(v)) if v.contains(&me) => mark(q, red, list.len() > 1),
                    Some(BindSel::Bone(b)) if list.contains(b) => mark(q, yellow, list.len() > 1),
                    _ => {
                        painter.rect_filled(
                            egui::Rect::from_center_size(q, Vec2::splat(3.0)),
                            0.0,
                            blue,
                        );
                    }
                }
            }
        }
        if let Some((.., a, b)) = self.bind_drag {
            painter.line_segment([a, b], egui::Stroke::new(1.0, Color32::BLACK));
        }
        if let Some((a, b)) = self.bind_marquee {
            painter.rect_stroke(
                egui::Rect::from_two_pos(a, b),
                0.0,
                egui::Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Middle,
            );
        }
    }

    /// Armatures' bones, as legacy 5.5 shows them (the Solid style, in the layer's colour): while
    /// the Bone tool is chosen, or an armature's instance is selected; and the bone being dragged
    /// out.
    fn draw_bones(
        &self,
        painter: &egui::Painter,
        s: &Session,
        to_screen: &dyn Fn(f64, f64) -> egui::Pos2,
    ) {
        let bone = |a: egui::Pos2, b: egui::Pos2, c: Color32| {
            let d = b - a;
            let len = d.length();
            if len < 0.5 {
                return;
            }
            let n = Vec2::new(-d.y, d.x) / len;
            let w = 4.0f32.min(len / 3.0);
            let fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 200);
            painter.add(egui::Shape::convex_polygon(
                vec![a + n * w, b, a - n * w],
                fill,
                egui::Stroke::new(1.0, c),
            ));
        };
        let wire = |a: egui::Pos2, b: egui::Pos2, c: Color32| {
            let d = b - a;
            let len = d.length();
            if len < 0.5 {
                return;
            }
            let n = Vec2::new(-d.y, d.x) / len;
            let w = 4.0f32.min(len / 3.0);
            painter.add(egui::Shape::closed_line(
                vec![a + n * w, b, a - n * w],
                egui::Stroke::new(1.0, c),
            ));
        };
        let joint = |p: egui::Pos2, c: Color32, root: bool| {
            if root {
                painter.circle_stroke(
                    p,
                    5.0,
                    egui::Stroke::new(2.0, Color32::from_rgb(0x33, 0xCC, 0x33)),
                );
            }
            painter.circle_filled(p, 3.0, c);
        };
        let green = Color32::from_rgb(0x66, 0xCC, 0x33);
        for (layer, joints, c, style, marks) in armatures(s) {
            if !bones_shown(s, layer) || style == "none" {
                continue;
            }
            for j in &joints {
                if let Some(p) = j.parent {
                    let (a, b) = (
                        to_screen(joints[p].at.0, joints[p].at.1),
                        to_screen(j.at.0, j.at.1),
                    );
                    let selected = s
                        .selected_bone
                        .as_ref()
                        .is_some_and(|sb| sb.0 == layer && sb.2 == j.node);
                    let c = if selected { green } else { c };
                    match style.as_str() {
                        "line" => {}
                        "wire" => wire(a, b, c),
                        _ => bone(a, b, c),
                    }
                }
            }
            for j in &joints {
                joint(to_screen(j.at.0, j.at.1), c, j.parent.is_none());
            }
            // Translation ranges: a blue line with ticks at its ends; a pin: a green X.
            for m in &marks {
                let blue = Color32::from_rgb(0x33, 0x66, 0xCC);
                for &(a, b) in &m.ranges {
                    let (a, b) = (to_screen(a.0, a.1), to_screen(b.0, b.1));
                    painter.line_segment([a, b], egui::Stroke::new(1.0, blue));
                    let d = b - a;
                    if d.length() > 0.5 {
                        let n = Vec2::new(-d.y, d.x) / d.length() * 4.0;
                        for p in [a, b] {
                            painter.line_segment([p - n, p + n], egui::Stroke::new(1.0, blue));
                        }
                    }
                }
                if m.pinned
                    && let Some(j) = joints.get(m.index)
                {
                    let p = to_screen(j.at.0, j.at.1);
                    let st = egui::Stroke::new(2.0, Color32::from_rgb(0x99, 0xCC, 0x33));
                    for (dx, dy) in [(6.0, 6.0), (6.0, -6.0)] {
                        let d = Vec2::new(dx, dy);
                        painter.line_segment([p - d, p + d], st);
                    }
                }
            }
        }
        if let Some((_, a, b, _, _)) = self.bone_drag {
            let c = Color32::from_rgb(0x99, 0x33, 0xCC);
            bone(to_screen(a.0, a.1), to_screen(b.0, b.1), c);
            joint(to_screen(a.0, a.1), c, false);
        }
    }

    fn draw_tool(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
        panning: bool,
    ) {
        if panning || s.playing {
            self.drawing = None;
            return;
        }
        // Drawing on an armature's layer or a motion tween: legacy 5.5's alert.
        if (s.tool.draws() || s.tool.freehand() || s.tool == crate::session::Tool::Pen)
            && (resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked())
            && let Some(why) = s.no_drawing()
        {
            s.notice = Some(why);
            self.drawing = None;
            self.path.clear();
            return;
        }
        let ppp = f64::from(ui.ctx().pixels_per_point());
        // Screen to the edited timeline's coordinates.
        let unplace = crate::session::invert(s.place());
        let to_stage = |p: egui::Pos2| {
            crate::session::apply(
                unplace,
                (
                    view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                    view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
                ),
            )
        };
        // The element under a click (output pixels), for the Paint Bucket and Ink Bottle.
        let hit_at = |s: &mut Session, p: egui::Pos2| {
            let px = (
                f64::from(p.x - rect.left()) * ppp,
                f64::from(p.y - rect.top()) * ppp,
            );
            let tl = s.current().timeline.clone();
            let frame = s.current().frame;
            s.renderer.hit(&tl, frame, view, px)
        };
        if s.tool == crate::session::Tool::Bone {
            self.bone_tool(s, resp, &hit_at, &to_stage);
            return;
        }
        if s.tool == crate::session::Tool::Bind {
            let mods = ui.input(|i| i.modifiers);
            self.bind_tool(s, resp, mods, &to_stage);
            return;
        }
        if matches!(
            s.tool,
            crate::session::Tool::Rotation3D | crate::session::Tool::Translation3D
        ) {
            let place = s.place();
            let to_screen = |(x, y): (f64, f64)| {
                let (x, y) = crate::session::apply(place, (x, y));
                egui::pos2(
                    rect.left() + ((x - view.origin.0) * view.zoom / ppp) as f32,
                    rect.top() + ((y - view.origin.1) * view.zoom / ppp) as f32,
                )
            };
            self.three_d_tool(ui, s, rect, &hit_at, &to_screen);
            return;
        }
        if s.tool == crate::session::Tool::PaintBucket {
            if resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
            {
                let hit = hit_at(s, p);
                if let Err(e) = s.paint_at(to_stage(p), hit) {
                    eprintln!("paint bucket: {e}");
                }
            }
            return;
        }
        if s.tool == crate::session::Tool::Lasso {
            let (shift, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
            let reach = ide_geom::select::reach(4.0, s.local_zoom());
            self.lasso_hover = resp.hover_pos().map(to_stage);
            // Straight edges from clicks: every click in Polygon Mode, Alt-clicks otherwise (legacy
            // 5.5). A double-click's point is the last corner and closes the area; in freehand mode
            // a click without Alt does. (egui calls a second click a triple one when a click came
            // just before it.)
            let double = resp.double_clicked() || resp.triple_clicked();
            // Magic Wand: a click (no path being built) selects by colour; drags still
            // lasso.
            if s.magic_wand
                && !self.lasso_open
                && !s.lasso_polygon
                && !alt
                && resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
            {
                s.magic_wand_at(to_stage(p));
                return;
            }
            if (s.lasso_polygon || alt || self.lasso_open)
                && (resp.clicked() || double)
                && let Some(p) = resp.interact_pointer_pos()
            {
                let q = to_stage(p);
                if self.path.last() != Some(&q) {
                    self.path.push(q);
                }
                let done = double || (!s.lasso_polygon && !alt);
                if done {
                    self.lasso_open = false;
                    let path = std::mem::take(&mut self.path);
                    if path.len() > 2 {
                        s.lasso(&path, shift);
                    } else if !shift {
                        s.parts.clear();
                    }
                } else {
                    self.lasso_open = true;
                }
                return;
            }
            if self.lasso_open {
                // Freehand mode: a drag carries an Alt-click path on; Polygon Mode takes
                // only clicks.
                if s.lasso_polygon {
                    return;
                }
            } else if resp.drag_started_by(egui::PointerButton::Primary)
                && let Some(p) = drag_origin(resp)
            {
                if !shift && s.part_contains(to_stage(p), reach) {
                    self.start_part_drag(s, to_stage(p));
                } else if s.lasso_polygon {
                    // Polygon Mode: a drag's start is a corner, as a click's is.
                    self.path = vec![to_stage(p)];
                    self.lasso_open = true;
                } else {
                    self.path = vec![to_stage(p)];
                }
            }
            if self.drag_part(s, resp) || s.lasso_polygon {
                return;
            }
            if !self.path.is_empty()
                && resp.dragged_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                let q = to_stage(p);
                if self.path.last() != Some(&q) {
                    self.path.push(q);
                }
            }
            if resp.drag_stopped() && !self.path.is_empty() {
                // Released without Alt: the area closes; with Alt, straight edges go on.
                if alt {
                    self.lasso_open = true;
                } else {
                    self.lasso_open = false;
                    let path = std::mem::take(&mut self.path);
                    s.lasso(&path, shift);
                }
            }
            if resp.clicked() && !shift {
                s.parts.clear();
            }
            return;
        }
        // Spray Brush and Deco: a click sprays or fills there; the Symmetry Brush's handles
        // drag.
        if matches!(
            s.tool,
            crate::session::Tool::SprayBrush | crate::session::Tool::Deco
        ) {
            let symmetry = s.tool == crate::session::Tool::Deco
                && s.deco.effect == crate::session::DecoEffect::SymmetryBrush;
            if symmetry {
                let h = s.symmetry_handles();
                let reach = 6.0 / s.local_zoom().max(1e-6);
                if resp.drag_started_by(egui::PointerButton::Primary)
                    && let Some(p) = drag_origin(resp)
                {
                    let q = to_stage(p);
                    let near = |a: (f64, f64)| (a.0 - q.0).hypot(a.1 - q.1) <= reach;
                    self.deco_handle = [h.centre, h.axis, h.second]
                        .iter()
                        .position(|a| near(*a))
                        .map(|i| i as u8);
                }
                if let Some(k) = self.deco_handle {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let q = to_stage(p);
                        let mut h = h;
                        match k {
                            0 => {
                                let d = (q.0 - h.centre.0, q.1 - h.centre.1);
                                h.centre = q;
                                h.axis = (h.axis.0 + d.0, h.axis.1 + d.1);
                                h.second = (h.second.0 + d.0, h.second.1 + d.1);
                            }
                            1 => h.axis = q,
                            _ => h.second = q,
                        }
                        s.deco.handles = Some(h);
                    }
                    if resp.drag_stopped() {
                        self.deco_handle = None;
                    }
                    return;
                }
            }
            if resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
            {
                if let Err(e) = s.deco_stroke(&[to_stage(p)]) {
                    eprintln!("deco: {e}");
                }
                return;
            }
        }
        if s.tool.freehand() {
            if resp.drag_started_by(egui::PointerButton::Primary)
                && let Some(p) = drag_origin(resp)
            {
                self.path = vec![to_stage(p)];
                self.freehand_shift = (ui.input(|i| i.modifiers.shift)
                    && matches!(
                        s.tool,
                        crate::session::Tool::Pencil
                            | crate::session::Tool::Brush
                            | crate::session::Tool::Eraser
                    ))
                .then_some(None);
                s.selection.clear();
            }
            if !self.path.is_empty()
                && resp.dragged_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                let mut q = to_stage(p);
                // Shift: along the way the pointer first went, through the start.
                if let Some(lock) = &mut self.freehand_shift {
                    let a = self.path[0];
                    let d = (q.0 - a.0, q.1 - a.1);
                    let near = 2.0 / view.zoom;
                    if lock.is_none() && d.0.hypot(d.1) > near {
                        *lock = Some(d.0.abs() >= d.1.abs());
                    }
                    match lock {
                        Some(true) => q.1 = a.1,
                        Some(false) => q.0 = a.0,
                        None => q = a,
                    }
                }
                if self.path.last() != Some(&q) {
                    self.path.push(q);
                }
            }
            if resp.drag_stopped() && !self.path.is_empty() {
                let mut path = std::mem::take(&mut self.path);
                // A Shift drag is one straight line from the start to where the pointer ended (as
                // legacy 5.5 draws it).
                if self.freehand_shift.take().is_some()
                    && let (Some(&a), Some(&b)) = (path.first(), path.last())
                {
                    path = if a == b { vec![a] } else { vec![a, b] };
                }
                if let Err(e) = s.freehand(&path) {
                    eprintln!("freehand: {e}");
                }
            }
            return;
        }
        if s.tool == crate::session::Tool::Pen {
            self.pen_tool(ui, s, resp, view, rect, to_stage);
            return;
        }
        if s.tool == crate::session::Tool::GradientTransform {
            self.gradient_tool(ui, s, view, rect, to_stage);
            return;
        }
        if s.tool == crate::session::Tool::Subselection {
            if self.motion_path_drag(ui, s, resp, to_stage, None) {
                return;
            }
            self.subsel_tool(ui, s, view, rect, to_stage);
            return;
        }
        if matches!(
            s.tool,
            crate::session::Tool::AddAnchor
                | crate::session::Tool::DeleteAnchor
                | crate::session::Tool::ConvertAnchor
        ) {
            self.anchor_tool(ui, s, view, rect, to_stage);
            return;
        }
        if s.tool == crate::session::Tool::Eyedropper {
            if resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
            {
                let ppp = f64::from(ui.ctx().pixels_per_point());
                let px = (
                    f64::from(p.x - rect.left()) * ppp,
                    f64::from(p.y - rect.top()) * ppp,
                );
                let tl = s.current().timeline.clone();
                let frame = s.current().frame;
                let reach = 4.0 / s.local_zoom().max(1e-6);
                let hit = s.renderer.hit(&tl, frame, view, px);
                let both = ui.input(|i| i.modifiers.shift);
                s.eyedrop(to_stage(p), hit, reach, both);
            }
            return;
        }
        if s.tool == crate::session::Tool::InkBottle {
            let reach = ide_geom::select::reach(4.0, s.local_zoom());
            if resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
            {
                let hit = hit_at(s, p);
                if let Err(e) = s.ink_at(to_stage(p), reach, hit) {
                    eprintln!("ink bottle: {e}");
                }
            }
            return;
        }
        // Alt (Option) and a click with the Rectangle or Oval tool, or their primitive tools: its
        // settings dialog (the PolyStar tool has none).
        if matches!(
            s.tool,
            crate::session::Tool::Rectangle
                | crate::session::Tool::Oval
                | crate::session::Tool::RectanglePrimitive
                | crate::session::Tool::OvalPrimitive
        ) && resp.clicked()
            && ui.input(|i| i.modifiers.alt)
            && let Some(p) = resp.interact_pointer_pos()
        {
            let (width, height, center) = self.shape_dialog_last.unwrap_or((100.0, 100.0, false));
            let primitive = matches!(
                s.tool,
                crate::session::Tool::RectanglePrimitive | crate::session::Tool::OvalPrimitive
            );
            self.shape_dialog = Some(ShapeDialog {
                oval: matches!(
                    s.tool,
                    crate::session::Tool::Oval | crate::session::Tool::OvalPrimitive
                ),
                primitive,
                at: to_stage(p),
                width,
                height,
                radius: if primitive {
                    s.primitive.radii[0]
                } else {
                    s.shape_options.radii[0]
                },
                center,
            });
            return;
        }
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
        {
            self.snapper = Some(s.snapper(&[]));
            let sp = self.snap_draw(s, to_stage(p));
            self.drawing = Some((sp, sp));
            s.selection.clear();
        }
        // Up and Down while dragging a rectangle: its corner radius 1 px less or more a press
        // (held, a press a repeat); the tool keeps it.
        if self.drawing.is_some()
            && matches!(
                s.tool,
                crate::session::Tool::Rectangle | crate::session::Tool::RectanglePrimitive
            )
        {
            let step = ui.input_mut(|i| {
                let mut d = 0.0;
                i.events.retain(|e| match e {
                    egui::Event::Key {
                        key: k @ (egui::Key::ArrowUp | egui::Key::ArrowDown),
                        pressed: true,
                        ..
                    } => {
                        d += if *k == egui::Key::ArrowUp { -1.0 } else { 1.0 };
                        false
                    }
                    egui::Event::Key {
                        key: egui::Key::ArrowUp | egui::Key::ArrowDown,
                        pressed: false,
                        ..
                    } => false,
                    _ => true,
                });
                d
            });
            if step != 0.0 {
                let o = s.tool_shape_options_mut();
                for r in &mut o.radii {
                    *r = (*r + step).clamp(-100.0, 999.0);
                }
            }
        }
        if self.drawing.is_some()
            && resp.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
        {
            let mut q = self.snap_draw(s, to_stage(p));
            // The Rectangle tool pulls a nearly square drag to a square while snapping to objects.
            if s.tool == crate::session::Tool::Rectangle
                && self.snapped.is_none()
                && ide_command::ViewSettings::of(&s.doc).objects_snap
                && let Some((a, _)) = self.drawing
            {
                q = ide_command::snap::pull_square(a, q, s.snap_reach());
            }
            if let Some(d) = &mut self.drawing {
                d.1 = q;
            }
        }
        if resp.drag_stopped() {
            self.snapper = None;
            self.snapped = None;
        }
        if resp.drag_stopped()
            && let Some((a, b)) = self.drawing.take()
        {
            let (shift, center) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
            let opts = *s.tool_shape_options();
            if matches!(
                s.tool,
                crate::session::Tool::RectanglePrimitive | crate::session::Tool::OvalPrimitive
            ) {
                // The box as drawn (Shift: a square), in whole twips.
                if let Some(m) = drawn_shape(
                    crate::session::Tool::Rectangle,
                    a,
                    b,
                    shift,
                    center,
                    (0, None),
                    &ide_command::primitive::Options::default(),
                ) {
                    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
                    let (mut l, mut t, mut r, mut bt) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                    for e in &m.edges {
                        for p in [e.seg.from, e.seg.to] {
                            let (x, y) = (p.x as f64 / k, p.y as f64 / k);
                            (l, t, r, bt) = (l.min(x), t.min(y), r.max(x), bt.max(y));
                        }
                    }
                    let oval = s.tool == crate::session::Tool::OvalPrimitive;
                    if let Err(e) = s.add_primitive(oval, (l, t), (r, bt)) {
                        eprintln!("primitive: {e}");
                    }
                }
            } else if let Some(m) = drawn_shape(
                s.tool,
                a,
                b,
                shift,
                center,
                (s.polystar_sides, s.polystar_star),
                &opts,
            ) {
                let label = match s.tool {
                    crate::session::Tool::Line => "Line",
                    crate::session::Tool::Rectangle => "Rectangle",
                    crate::session::Tool::PolyStar => "PolyStar",
                    _ => "Oval",
                };
                match s.draw_shape(label, &m) {
                    Ok(()) => {
                        if let Some(js) = draw_jsfl(s, &m) {
                            s.record_jsfl(js);
                        }
                    }
                    Err(e) => eprintln!("{label}: {e}"),
                }
            }
        }
    }

    /// The Pen: press to place a point, drag to pull out its handles, press on the first
    /// point to close, double-click, Enter or Escape to end the path open.
    fn pen_tool(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        view: &View,
        rect: Rect,
        to_stage: impl Fn(egui::Pos2) -> (f64, f64),
    ) {
        let (pressed, down, released, pos, shift, double, end, alt, command) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
                i.modifiers.shift,
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary),
                i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape),
                i.modifiers.alt,
                i.modifiers.command,
            )
        });
        // Points within 4 screen pixels count as the same.
        let reach = 4.0 / s.local_zoom().max(1e-6);
        let mut done = None;
        if pressed
            && resp.hovered()
            && let Some(p) = pos
        {
            if self.pen.active() && command {
                // Command-click (Ctrl) ends the path open (legacy 5.5's manual).
                done = self.pen.finish();
            } else if self.pen.active() {
                let q = s.snapper(&[]).snap(to_stage(p), s.snap_reach());
                self.pen.press(q, reach, shift);
            } else if let Some(q) = self.pen_on_path(ui, s, view, rect, p, to_stage(p)) {
                s.selection.clear();
                let q = q.unwrap_or_else(|| s.snapper(&[]).snap(to_stage(p), s.snap_reach()));
                self.pen.press(q, reach, shift);
            }
        } else if down && let Some(p) = pos {
            self.pen.drag_alt(to_stage(p), alt);
        }
        if released {
            done = self.pen.release();
        }
        if done.is_none() && (double || end) {
            done = self.pen.finish();
        }
        if let Some((a, closed)) = done
            && let Err(e) = s.pen(&a, closed)
        {
            eprintln!("pen: {e}");
        }
    }

    /// The Pen pressed at screen point `p` (stage point `q`) while not drawing, as legacy 5.5's:
    /// - On the path shown (the Pen's selected path): at its end the new path continues it;
    ///   an anchor with handles becomes a corner, a corner anchor is deleted, a point on a
    ///   segment gets an anchor (nothing drawn).
    /// - On an anchor of a shape: the new path starts there (continuing it).
    /// - On a shape's outline: its path is shown (selected); nothing is drawn.
    /// - Elsewhere: a new path starts. `Some(start)`: start a path (`Some(None)`: at `q`).
    fn pen_on_path(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        view: &View,
        rect: Rect,
        p: egui::Pos2,
        q: (f64, f64),
    ) -> Option<Option<(f64, f64)>> {
        let reach = 5.0 / s.local_zoom().max(1e-6) * EU;
        if let Some((path, _)) = s.subsel.clone()
            && let Some((map, em)) = ide_command::shape_map(&s.doc, &path)
        {
            let segs = cubic_segs(s, &path, &map);
            let lq = to_local(em, q);
            let anchor = ide_geom::cubic::anchors(&map, &segs)
                .into_iter()
                .map(|v| (v, (v.f().0 - lq.0).hypot(v.f().1 - lq.1)))
                .filter(|(_, d)| *d <= reach)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(v, _)| v);
            // An end of the path (one line or curve ends there): the new path continues it.
            if let Some(v) = anchor
                && map
                    .edges
                    .iter()
                    .filter(|e| e.seg.from == v || e.seg.to == v)
                    .count()
                    == 1
            {
                s.subsel = None;
                return Some(Some(to_stage(em, v.f())));
            }
            type Edit = Box<
                dyn Fn(&ide_geom::Map) -> Option<(ide_geom::Map, Vec<ide_xfl::cubics::Record>)>,
            >;
            let edit: Option<(&str, Edit)> = match anchor {
                Some(v) if !subsel_handles(&map, &segs, v).is_empty() => {
                    let segs = segs.clone();
                    Some((
                        "Convert Anchor Point",
                        Box::new(move |m| ide_geom::cubic::convert_anchor(m, &segs, v, None)),
                    ))
                }
                Some(v) => {
                    let segs = segs.clone();
                    Some((
                        "Delete Anchor Point",
                        Box::new(move |m| {
                            ide_geom::cubic::delete_anchor(m, &segs, v).or_else(|| {
                                ide_geom::select::remove_point(m, v).map(|m| (m, Vec::new()))
                            })
                        }),
                    ))
                }
                None if ide_geom::cubic::add_anchor(&map, &segs, lq, reach).is_some()
                    || ide_geom::select::add_point(&map, lq, reach).is_some() =>
                {
                    let segs = segs.clone();
                    Some((
                        "Add Anchor Point",
                        Box::new(move |m| {
                            ide_geom::cubic::add_anchor(m, &segs, lq, reach).or_else(|| {
                                ide_geom::select::add_point(m, lq, reach).map(|m| (m, Vec::new()))
                            })
                        }),
                    ))
                }
                None => None,
            };
            if let Some((label, f)) = edit {
                if f(&map).is_some() {
                    match ide_command::reshape_shape_with(&s.doc, &path, |m| {
                        f(m).unwrap_or_else(|| (m.clone(), Vec::new()))
                    }) {
                        Ok(c) => {
                            if let Err(e) = s.edit(label, c) {
                                eprintln!("{label}: {e}");
                            }
                            s.subsel = Some((path, None));
                        }
                        Err(e) => eprintln!("{label}: {e}"),
                    }
                }
                return None;
            }
        }
        // Another shape under the pointer: continue from its anchor, or show its path.
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let px = (
            f64::from(p.x - rect.left()) * ppp,
            f64::from(p.y - rect.top()) * ppp,
        );
        let tl = s.current().timeline.clone();
        let frame = s.current().frame;
        if let Some(er) = s.renderer.hit(&tl, frame, view, px) {
            let path = s.path(er);
            if let Some((map, em)) = ide_command::shape_map(&s.doc, &path) {
                let segs = cubic_segs(s, &path, &map);
                let lq = to_local(em, q);
                if let Some(v) = ide_geom::cubic::anchors(&map, &segs)
                    .into_iter()
                    .find(|v| (v.f().0 - lq.0).hypot(v.f().1 - lq.1) <= reach)
                {
                    s.subsel = None;
                    return Some(Some(to_stage(em, v.f())));
                }
                if ide_geom::select::grab(&map, lq, reach).is_some() {
                    s.subsel = Some((path, None));
                    s.subsel_more.clear();
                    return None;
                }
            }
        }
        s.subsel = None;
        Some(None)
    }

    /// Gradient Transform: a click picks the gradient or bitmap fill under the pointer; a drag on
    /// one of its handles moves, stretches, scales or turns it (one step, applied when the drag
    /// ends). 3D Rotation and 3D Translation: a click selects the movie clip under the pointer; a
    /// drag on the gizmo's handles turns or moves the selected clips, live, as one History step
    /// (axis handles turn by the pointer's angle about the centre in whole degrees, the ring 1.5° a
    /// point; arrows and the dot a pixel a pixel, down nearer).
    fn three_d_tool(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        rect: Rect,
        hit_at: &dyn Fn(&mut Session, egui::Pos2) -> Option<ide_render::ElementRef>,
        to_screen: &dyn Fn((f64, f64)) -> egui::Pos2,
    ) {
        let rotation = s.tool == crate::session::Tool::Rotation3D;
        let press = ui.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(p) = press.filter(|p| rect.contains(*p)) {
            let centre = s.three_d_centre().map(to_screen);
            let axes = s.three_d_axes();
            let on = centre.and_then(|c| gizmo_handle(rotation, c, &axes, p).map(|h| (h, c)));
            let grab = match on {
                Some(g) => Some(g),
                None => {
                    // Select the movie clip under the pointer (or nothing).
                    match hit_at(s, p) {
                        Some(er)
                            if ide_command::element(&s.doc, &s.path(er))
                                .is_some_and(ide_command::three_d::capable) =>
                        {
                            s.selection = vec![er];
                        }
                        _ => s.selection.clear(),
                    }
                    None
                }
            };
            if let Some((handle, centre)) = grab {
                let d = p - centre;
                self.three_d = Some(ThreeDDrag {
                    handle,
                    paths: s.three_d_targets(),
                    centre,
                    from: p,
                    last_angle: f64::from(d.y).atan2(f64::from(d.x)).to_degrees(),
                    total: 0.0,
                    applied: None,
                });
            }
        }
        let down = ui.input(|i| i.pointer.primary_down());
        if let Some(d) = &mut self.three_d
            && down
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let v = p - d.from;
            let (lx, ly) = s.local_delta(v.x, v.y);
            let angle = {
                let r = p - d.centre;
                f64::from(r.y).atan2(f64::from(r.x)).to_degrees()
            };
            let step = ide_command::three_d::wrap(angle - d.last_angle);
            d.last_angle = angle;
            d.total += step;
            let turn = d.total.round();
            let axes = s.three_d_axes();
            let local = !s.three_d_global;
            let frame = s.edit_at();
            // Along a (local) axis: the drag's part along the axis as seen.
            let along = |k: usize| {
                let a = axes[k];
                let n2 = (a[0] * a[0] + a[1] * a[1]).max(1e-6);
                let amount = ((lx * a[0] + ly * a[1]) / n2).round();
                [a[0] * amount, a[1] * amount, a[2] * amount]
            };
            let change = match d.handle {
                Handle3D::X => [turn, 0.0, 0.0],
                Handle3D::Y => [0.0, turn, 0.0],
                Handle3D::Z => [0.0, 0.0, turn],
                Handle3D::Free => [
                    (f64::from(v.y) * 3.0).round() / 2.0,
                    (-f64::from(v.x) * 3.0).round() / 2.0,
                    0.0,
                ],
                Handle3D::MoveX => along(0),
                Handle3D::MoveY => along(1),
                Handle3D::MoveZ => {
                    let a = axes[2];
                    let z = -ly.round();
                    [a[0] * z, a[1] * z, a[2] * z]
                }
                Handle3D::Centre => [lx.round(), ly.round(), 0.0],
            };
            if d.applied != Some(change) {
                if d.applied.is_some() {
                    s.undo();
                }
                d.applied = None;
                if change != [0.0; 3] {
                    let (label, cmd) = match d.handle {
                        Handle3D::X | Handle3D::Y | Handle3D::Z | Handle3D::Free => (
                            "3D Rotation",
                            ide_command::three_d::turn_by(
                                &s.doc,
                                &d.paths,
                                frame,
                                change,
                                local,
                                d.handle == Handle3D::Free,
                            ),
                        ),
                        Handle3D::Centre => (
                            "3D Center Point",
                            ide_command::three_d::move_centre(&s.doc, &d.paths, frame, change),
                        ),
                        _ => (
                            "3D Translation",
                            ide_command::three_d::move_by(&s.doc, &d.paths, frame, change),
                        ),
                    };
                    match cmd
                        .map_err(|e| e.to_string())
                        .and_then(|c| s.edit(label, c))
                    {
                        Ok(()) => d.applied = Some(change),
                        Err(e) => eprintln!("3D tool: {e}"),
                    }
                }
            }
        }
        if !down {
            self.three_d = None;
        }
    }

    fn gradient_tool(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        view: &View,
        rect: Rect,
        to_stage: impl Fn(egui::Pos2) -> (f64, f64),
    ) {
        let reach = 6.0 / s.local_zoom().max(1e-6);
        let current = s
            .gradient_target
            .as_ref()
            .and_then(|(path, i)| ide_command::fill_frame(&s.doc, path, *i));
        let press = ui.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(p) = press.filter(|p| rect.contains(*p)) {
            let q = to_stage(p);
            let on = current.and_then(|f| {
                // The focal handle is its triangle, off the axis.
                let per_px = 1.0 / s.local_zoom().max(1e-6);
                let ey = f.ey.0.hypot(f.ey.1).max(1e-9);
                let spot = |h: FrameHandle, at: (f64, f64)| {
                    if h == FrameHandle::Focal {
                        let k = FOCAL_MARK * per_px / ey;
                        (at.0 - f.ey.0 * k, at.1 - f.ey.1 * k)
                    } else {
                        at
                    }
                };
                let d = |h: FrameHandle, at: (f64, f64)| {
                    let p = spot(h, at);
                    (p.0 - q.0).hypot(p.1 - q.1)
                };
                frame_handles(&f)
                    .into_iter()
                    .filter(|&(h, at)| d(h, at) <= reach)
                    .min_by(|a, b| d(a.0, a.1).total_cmp(&d(b.0, b.1)))
                    .map(|(h, at)| (h, f, at))
            });
            match on {
                Some((h, f, at)) => {
                    let from = if h == FrameHandle::Centre { q } else { at };
                    self.frame_drag = Some((h, f, from, q));
                }
                None => {
                    // Pick the fill under the pointer (or nothing).
                    let ppp = f64::from(ui.ctx().pixels_per_point());
                    let px = (
                        f64::from(p.x - rect.left()) * ppp,
                        f64::from(p.y - rect.top()) * ppp,
                    );
                    let tl = s.current().timeline.clone();
                    let frame = s.current().frame;
                    s.gradient_target = s.renderer.hit(&tl, frame, view, px).and_then(|er| {
                        let path = s.path(er);
                        ide_command::fill_frame_at(&s.doc, &path, q).map(|(i, _)| (path, i))
                    });
                    s.selection.clear();
                }
            }
        }
        if let Some(d) = &mut self.frame_drag
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_down())
        {
            d.3 = to_stage(p);
        }
        if ui.input(|i| i.pointer.primary_released())
            && let Some((h, f, from, to)) = self.frame_drag.take()
            && from != to
            && let Some((path, i)) = s.gradient_target.clone()
        {
            match ide_command::set_fill_frame(&s.doc, &path, i, drag_frame(f, h, from, to)) {
                Ok(c) => {
                    if let Err(e) = s.edit("Gradient Transform", c) {
                        eprintln!("gradient transform: {e}");
                    }
                }
                Err(e) => eprintln!("gradient transform: {e}"),
            }
        }
    }

    /// Subselection: a click on a shape shows its anchor points; a drag on one moves it (the
    /// curves ending there follow); a click on one selects it and shows its curves' handles,
    /// which drag too. Each drag is one step.
    fn subsel_tool(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        view: &View,
        rect: Rect,
        to_stage_px: impl Fn(egui::Pos2) -> (f64, f64),
    ) {
        let reach_px = 5.0 / s.local_zoom().max(1e-6);
        let press = ui.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(p) = press.filter(|p| rect.contains(*p)) {
            let q = to_stage_px(p);
            let mut grabbed = None;
            // A Shift-click that took an anchor out of the selection: nothing else happens.
            let mut handled = false;
            if let Some((path, sel)) = s.subsel.clone()
                && let Some((map, em)) = ide_command::shape_map(&s.doc, &path)
            {
                let lq = to_local(em, q);
                let reach = reach_px * EU;
                let segs = cubic_segs(s, &path, &map);
                // A handle of the selected anchor first, then any anchor.
                if let Some(v) = sel {
                    let alt = ui.input(|i| i.modifiers.alt);
                    let near = subsel_handles(&map, &segs, v);
                    for (g, c) in far_handles(&map, &segs, v).into_iter().chain(near) {
                        if (c.0 - lq.0).hypot(c.1 - lq.1) <= reach {
                            grabbed = Some(match g {
                                SubselGrab::Handle { seg, which, .. } => SubselGrab::Handle {
                                    seg,
                                    which,
                                    alone: alt,
                                },
                                g => g,
                            });
                        }
                    }
                }
                if grabbed.is_none()
                    && let Some(v) = ide_geom::cubic::anchors(&map, &segs)
                        .into_iter()
                        .map(|v| (v, (v.f().0 - lq.0).hypot(v.f().1 - lq.1)))
                        .filter(|(_, d)| *d <= reach)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(v, _)| v)
                {
                    // Shift adds the anchor to the selected ones (or takes it out); a click on an
                    // unselected one selects it alone; a drag of a selected one moves them all.
                    let mut chosen = s.subsel_anchors();
                    if ui.input(|i| i.modifiers.shift) {
                        if let Some(i) = chosen.iter().position(|a| *a == v) {
                            chosen.remove(i);
                            handled = true;
                        } else {
                            chosen.insert(0, v);
                        }
                    } else if !chosen.contains(&v) {
                        chosen = vec![v];
                    } else {
                        chosen.retain(|a| *a != v);
                        chosen.insert(0, v);
                    }
                    s.subsel = Some((path, chosen.first().copied()));
                    s.subsel_more = chosen.into_iter().skip(1).collect();
                    if !handled {
                        // Alt pulls handles out of the anchor.
                        if ui.input(|i| i.modifiers.alt && !i.modifiers.shift) {
                            self.convert_drag = Some((v, q));
                            handled = true;
                        } else {
                            grabbed = Some(SubselGrab::Anchor(v));
                        }
                    }
                }
            }
            match grabbed {
                Some(SubselGrab::Anchor(v)) => {
                    // It moves by as much as the pointer, and snaps.
                    let mut at = q;
                    if let Some((path, _)) = &s.subsel
                        && let Some((_, em)) = ide_command::shape_map(&s.doc, path)
                    {
                        let mut points = s.subsel_anchors();
                        points.push(v);
                        self.snapper = Some(s.points_snapper(path, &points));
                        at = to_stage(em, v.f());
                    }
                    self.snapped = None;
                    self.subsel_press = Some((q, at));
                    self.subsel_drag = Some((SubselGrab::Anchor(v), at));
                }
                Some(g) => {
                    self.subsel_press = None;
                    self.subsel_drag = Some((g, q));
                }
                None if handled => {}
                None => {
                    // Pick the shape under the pointer (or nothing).
                    let ppp = f64::from(ui.ctx().pixels_per_point());
                    let px = (
                        f64::from(p.x - rect.left()) * ppp,
                        f64::from(p.y - rect.top()) * ppp,
                    );
                    let tl = s.current().timeline.clone();
                    let frame = s.current().frame;
                    let was = s.subsel.take();
                    s.subsel = s.renderer.hit(&tl, frame, view, px).and_then(|er| {
                        let path = s.path(er);
                        ide_command::shape_map(&s.doc, &path).map(|_| (path, None))
                    });
                    // A click on one of its anchors selects that anchor too (its handles shown).
                    if let Some((path, None)) = s.subsel.clone()
                        && let Some((map, em)) = ide_command::shape_map(&s.doc, &path)
                    {
                        let lq = to_local(em, q);
                        let segs = cubic_segs(s, &path, &map);
                        let v = ide_geom::cubic::anchors(&map, &segs)
                            .into_iter()
                            .map(|v| (v, (v.f().0 - lq.0).hypot(v.f().1 - lq.1)))
                            .filter(|(_, d)| *d <= reach_px * EU)
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .map(|(v, _)| v);
                        // Elsewhere on the outline: a drag moves all of it, its selected anchors
                        // kept.
                        if v.is_none()
                            && let Some(e) = ide_geom::select::edge_at(&map, lq, reach_px * EU)
                        {
                            self.outline_drag = Some((e, q, q));
                        }
                        let same = was.as_ref().is_some_and(|(w, _)| *w == path);
                        if v.is_some() {
                            s.subsel = Some((path, v));
                        } else if self.outline_drag.is_some() && same {
                            s.subsel = was;
                        }
                    }
                    if self.outline_drag.is_none() {
                        s.subsel_more.clear();
                    }
                    s.selection.clear();
                }
            }
        }
        self.convert_anchor_drag(ui, s, &to_stage_px, false);
        self.move_outline_drag(ui, s, &to_stage_px);
        if let Some((grab, _)) = self.subsel_drag
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_down())
        {
            let p = to_stage_px(p);
            let at = match self.subsel_press {
                Some((from, at)) => {
                    let by = (p.0 - from.0, p.1 - from.1);
                    if by.0.hypot(by.1) * s.local_zoom() > 2.0 {
                        self.snap(s, (at.0 + by.0, at.1 + by.1))
                    } else {
                        self.snapped = None;
                        at
                    }
                }
                None => p,
            };
            self.subsel_drag = Some((grab, at));
        }
        let released = ui.input(|i| i.pointer.primary_released());
        if released && self.subsel_drag.is_some() {
            self.snapper = None;
            self.snapped = None;
        }
        if released
            && let Some((grab, at)) = self.subsel_drag.take()
            && let Some((path, _)) = s.subsel.clone()
            && let Some((map, em)) = ide_command::shape_map(&s.doc, &path)
        {
            let to = to_local(em, at);
            let segs = cubic_segs(s, &path, &map);
            let from = match grab {
                SubselGrab::Anchor(v) => v,
                SubselGrab::Control(e) => map.edges[e].seg.ctrl.unwrap_or_default(),
                SubselGrab::Handle { seg, which, .. } => {
                    let p = segs[seg].pts[which];
                    ide_geom::Pt::new(p.0 as i64, p.1 as i64)
                }
            };
            if let SubselGrab::Anchor(v) = grab
                && s.subsel_anchors().len() > 1
            {
                // Every selected anchor, by the same amount.
                let at0 = to_stage(em, v.f());
                if let Err(e) = s.move_anchors((at.0 - at0.0, at.1 - at0.1)) {
                    eprintln!("subselection: {e}");
                }
            } else if ide_geom::Pt::snapped(to.0, to.1) != from {
                match ide_command::reshape_shape_with(&s.doc, &path, |m| {
                    subsel_result(m, &segs, grab, to)
                }) {
                    Ok(c) => {
                        if let Err(e) = s.edit("Move Point", c) {
                            eprintln!("subselection: {e}");
                        }
                        if let SubselGrab::Anchor(_) = grab {
                            s.subsel = Some((path, Some(ide_geom::Pt::snapped(to.0, to.1))));
                        }
                    }
                    Err(e) => eprintln!("subselection: {e}"),
                }
            }
        }
    }

    /// The Pen's anchor tools (Add, Delete, Convert Anchor Point; `ide_geom::cubic`) on the
    /// shape under the pointer, its path and anchors shown as the Subselection tool shows
    /// them.
    fn anchor_tool(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        view: &View,
        rect: Rect,
        to_stage_px: impl Fn(egui::Pos2) -> (f64, f64),
    ) {
        use crate::session::Tool;
        let reach = 5.0 / s.local_zoom().max(1e-6) * EU;
        let press = ui.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(p) = press.filter(|p| rect.contains(*p)) {
            let q = to_stage_px(p);
            // The shape under the pointer becomes the one shown; else the one shown stays.
            let ppp = f64::from(ui.ctx().pixels_per_point());
            let px = (
                f64::from(p.x - rect.left()) * ppp,
                f64::from(p.y - rect.top()) * ppp,
            );
            let tl = s.current().timeline.clone();
            let frame = s.current().frame;
            if let Some(er) = s.renderer.hit(&tl, frame, view, px) {
                let path = s.path(er);
                if ide_command::shape_map(&s.doc, &path).is_some()
                    && s.subsel.as_ref().is_none_or(|(p, _)| *p != path)
                {
                    s.subsel = Some((path, None));
                }
            }
            s.selection.clear();
            let Some((path, _)) = s.subsel.clone() else {
                return;
            };
            let Some((map, em)) = ide_command::shape_map(&s.doc, &path) else {
                return;
            };
            let segs = cubic_segs(s, &path, &map);
            let lq = to_local(em, q);
            let anchor = ide_geom::cubic::anchors(&map, &segs)
                .into_iter()
                .map(|v| (v, (v.f().0 - lq.0).hypot(v.f().1 - lq.1)))
                .filter(|(_, d)| *d <= reach)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(v, _)| v);
            let (label, result) = match s.tool {
                // Lines and curves that aren't cubics too.
                Tool::AddAnchor => (
                    "Add Anchor Point",
                    ide_geom::cubic::add_anchor(&map, &segs, lq, reach).is_some()
                        || ide_geom::select::add_point(&map, lq, reach).is_some(),
                ),
                Tool::DeleteAnchor => (
                    "Delete Anchor Point",
                    anchor.is_some_and(|v| {
                        ide_geom::cubic::delete_anchor(&map, &segs, v).is_some()
                            || ide_geom::select::remove_point(&map, v).is_some()
                    }),
                ),
                _ => {
                    if let Some(v) = anchor {
                        self.convert_drag = Some((v, q));
                        s.subsel = Some((path.clone(), Some(v)));
                    }
                    ("", false)
                }
            };
            if result {
                let c = ide_command::reshape_shape_with(&s.doc, &path, |m| {
                    match s.tool {
                        Tool::AddAnchor => ide_geom::cubic::add_anchor(m, &segs, lq, reach)
                            .or_else(|| {
                                ide_geom::select::add_point(m, lq, reach).map(|m| (m, Vec::new()))
                            }),
                        _ => anchor.and_then(|v| {
                            ide_geom::cubic::delete_anchor(m, &segs, v).or_else(|| {
                                ide_geom::select::remove_point(m, v).map(|m| (m, Vec::new()))
                            })
                        }),
                    }
                    .unwrap_or_else(|| (m.clone(), Vec::new()))
                });
                match c {
                    Ok(c) => {
                        if let Err(e) = s.edit(label, c) {
                            eprintln!("{label}: {e}");
                        }
                    }
                    Err(e) => eprintln!("{label}: {e}"),
                }
            }
        }
        self.convert_anchor_drag(ui, s, &to_stage_px, true);
    }

    /// A press of an outline with the Subselection tool dragged and let go: all of it moves
    /// (one "Move" step); without a drag, its anchors are no longer selected.
    fn move_outline_drag(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        to_stage_px: &impl Fn(egui::Pos2) -> (f64, f64),
    ) {
        if let Some(d) = &mut self.outline_drag
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_down())
        {
            let p = to_stage_px(p);
            // Under two screen pixels it is a click.
            let by = (p.0 - d.1.0).hypot(p.1 - d.1.1) * s.local_zoom();
            if by > 2.0 || d.2 != d.1 {
                d.2 = p;
            }
        }
        if ui.input(|i| i.pointer.primary_released())
            && let Some((edge, from, to)) = self.outline_drag.take()
            && let Err(e) = s.move_outline(edge, from, to)
        {
            eprintln!("subselection: {e}");
        }
    }

    /// Handles being pulled out of an anchor (Convert Anchor Point, or Alt with the
    /// Subselection tool), and let go; `click`: a press without a drag takes them back.
    fn convert_anchor_drag(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        to_stage_px: &impl Fn(egui::Pos2) -> (f64, f64),
        click: bool,
    ) {
        if let Some(d) = &mut self.convert_drag
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
            && ui.input(|i| i.pointer.primary_down())
        {
            d.1 = to_stage_px(p);
        }
        if ui.input(|i| i.pointer.primary_released())
            && let Some((v, at)) = self.convert_drag.take()
            && let Some((path, _)) = s.subsel.clone()
            && let Some((map, em)) = ide_command::shape_map(&s.doc, &path)
        {
            let segs = cubic_segs(s, &path, &map);
            let l = to_local(em, at);
            let to = ide_geom::Pt::snapped(l.0, l.1);
            // A press without a drag (under two screen pixels) is a click.
            let moved = (to.f().0 - v.f().0).hypot(to.f().1 - v.f().1)
                > 2.0 / s.local_zoom().max(1e-6) * EU;
            let drag = moved.then_some(to);
            if !moved && !click {
                return;
            }
            if ide_geom::cubic::convert_anchor(&map, &segs, v, drag).is_some() {
                match ide_command::reshape_shape_with(&s.doc, &path, |m| {
                    ide_geom::cubic::convert_anchor(m, &segs, v, drag)
                        .unwrap_or_else(|| (m.clone(), Vec::new()))
                }) {
                    Ok(c) => {
                        if let Err(e) = s.edit("Convert Anchor Point", c) {
                            eprintln!("convert anchor: {e}");
                        }
                    }
                    Err(e) => eprintln!("convert anchor: {e}"),
                }
            }
        }
    }

    /// Whether a Pen path is being built (Enter and Escape end it rather than play).
    pub fn pen_active(&self) -> bool {
        self.pen.active()
    }

    /// Draws the Free Transform handles, or the box being transformed.
    /// The caret stops of the field being edited.
    fn text_stops(s: &Session) -> Option<Vec<ide_render::text::Stop>> {
        let t = s.edited_text()?;
        let fonts = s.renderer.fonts()?;
        Some(ide_render::text::caret_stops(
            t,
            fonts,
            ide_render::text::Platform::Windows,
        ))
    }

    /// The text field under a point (the edited timeline's pixels), topmost first.
    /// In a group being edited: its own (from outside, grouped text isn't edited: the Text tool
    /// starts a new field over it).
    fn text_at(s: &Session, p: (f64, f64)) -> Option<ElementPath> {
        let hit = |e: &ide_model::PageElement| {
            let ide_model::PageElement::Text(t) = e else {
                return false;
            };
            let local = crate::session::apply(crate::session::invert(text_matrix(t)), p);
            let b = text_box(t);
            (b.0..=b.2).contains(&local.0) && (b.1..=b.3).contains(&local.1)
        };
        if s.current().group.is_some() {
            let frame = s.draw_frame()?;
            let list = ide_command::list_ref(&s.doc, &frame)??;
            let i = list.items.iter().rposition(
                |it| matches!(it, ide_model::Item::Typed(e) if !e.is_locked() && hit(e)),
            )?;
            return Some(ElementPath {
                timeline: frame.timeline,
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: frame.group.into_iter().chain([i]).collect(),
            });
        }
        let tl = s.timeline()?;
        let frame = s.current().frame;
        for (li, l) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
            if l.locked == Some(true) || l.visible == Some(false) {
                continue;
            }
            let Some(ki) = l.frames.iter().flat_map(|f| f.iter()).position(|f| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            }) else {
                continue;
            };
            let f = l.frames.as_ref()?.iter().nth(ki)?;
            let els: Vec<&ide_model::PageElement> =
                f.elements.iter().flat_map(|e| e.iter()).collect();
            for (ei, e) in els.iter().enumerate().rev() {
                if hit(e) {
                    return Some(ElementPath {
                        timeline: s.current().timeline.clone(),
                        layer: li,
                        keyframe: ki,
                        element: vec![ei],
                    });
                }
            }
        }
        None
    }

    /// The caret position nearest a point (the edited timeline's pixels) in field `path`.
    fn caret_at(s: &Session, path: &ElementPath, p: (f64, f64)) -> usize {
        let Some(ide_model::PageElement::Text(t)) = ide_command::element(&s.doc, path) else {
            return 0;
        };
        let Some(fonts) = s.renderer.fonts() else {
            return ide_command::text::chars(t).len();
        };
        let stops = ide_render::text::caret_stops(t, fonts, ide_render::text::Platform::Windows);
        let local = crate::session::apply(crate::session::invert(text_matrix(t)), p);
        nearest_stop(&stops, local)
    }

    /// The Text tool, and editing a field (also from a Selection-tool double-click). Returns
    /// whether it had the pointer.
    fn text(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
    ) -> bool {
        use crate::session::Tool;
        // A text box in a panel keeps its keys to itself.
        if s.text_edit.is_some() && !ui.ctx().text_edit_focused() {
            let composing = s.text_edit.as_ref().is_some_and(|e| e.composing.is_some());
            self.text_keys(ui, s);
            self.input_method(ui, s, rect, view);
            // Ended otherwise than by the input method (a key, a click): it starts anew.
            if composing
                && s.text_edit.as_ref().is_some_and(|e| e.composing.is_none())
                && !ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))))
            {
                ui.memory_mut(|m| m.interrupt_ime());
            }
        }
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let unplace = crate::session::invert(s.place());
        let to_stage = |p: egui::Pos2| {
            crate::session::apply(
                unplace,
                (
                    view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                    view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
                ),
            )
        };
        let (pressed, down, released, shift) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.modifiers.shift,
            )
        });
        let pos = ui.input(|i| i.pointer.interact_pos());
        let mut handled = s.tool == Tool::Text;
        // The field's handles, edited or selected: a drag sizes it, a double-click makes its width
        // follow its text.
        let handle_at = |s: &Session, p: (f64, f64)| {
            let (path, t, editing) = s.sized_text()?;
            let m = text_matrix(t);
            let px = 1.0 / s.local_zoom().max(1e-9);
            let white = white_handle(t);
            text_handles(t)
                .into_iter()
                .map(|(h, at)| {
                    let at = crate::session::apply(m, at);
                    (h, (at.0 - p.0).hypot(at.1 - p.1))
                })
                .filter(|&(h, d)| d <= px * if editing && h == white { 6.0 } else { 4.0 })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(h, _)| (path, t.clone(), editing, h))
        };
        let hit = pos
            .filter(|_| resp.hovered())
            .and_then(|p| handle_at(s, to_stage(p)));
        if let Some((t, h)) = (self.text_sizing.as_ref().map(|z| (&z.from, z.handle)))
            .or(hit.as_ref().map(|(_, t, _, h)| (t, *h)))
        {
            ui.ctx()
                .set_cursor_icon(if ide_render::text::vertical_of(t).is_some() {
                    egui::CursorIcon::ResizeVertical
                } else if !sized_both_ways(t) || h.1 == 0 {
                    egui::CursorIcon::ResizeHorizontal
                } else if h.0 == 0 {
                    egui::CursorIcon::ResizeVertical
                } else if h.0 == h.1 {
                    egui::CursorIcon::ResizeNwSe
                } else {
                    egui::CursorIcon::ResizeNeSw
                });
        }
        if resp.double_clicked()
            && let Some((path, t, editing, h)) = &hit
        {
            self.text_sizing = None;
            let both = sized_both_ways(t);
            if *editing && both && shift {
                // Shift+double-click on a dynamic or input field's handle: scrollable.
                s.text_scrollable(true);
            } else if both || (*editing && *h == white_handle(t)) {
                s.text_extend(path.clone());
            } else if !editing {
                // Static text's handle: edits it, all of it selected.
                let n = ide_command::text::chars(t).len();
                s.text_begin(path.clone(), 0);
                s.text_caret(n, true);
            }
            self.invalidate();
            return true;
        }
        if pressed && let Some((path, t, _, handle)) = hit {
            let at = crate::session::apply(
                crate::session::invert(text_matrix(&t)),
                pos.map(to_stage).unwrap_or_default(),
            );
            self.text_sizing = Some(TextSizing {
                path,
                from: t,
                handle,
                at,
                moved: false,
            });
            return true;
        }
        if let Some(z) = &mut self.text_sizing {
            if let Some(p) = pos.map(to_stage) {
                let m = text_matrix(&z.from);
                let local = crate::session::apply(crate::session::invert(m), p);
                let start = crate::session::apply(m, z.at);
                let gone = (p.0 - start.0).hypot(p.1 - start.1) * s.local_zoom();
                z.moved |= gone > 2.0;
                if z.moved {
                    let by = (local.0 - z.at.0, local.1 - z.at.1);
                    s.text_drag_handle(z.path.clone(), &z.from, z.handle, by);
                }
            }
            if released || !down {
                self.text_sizing = None;
            }
            return true;
        }
        if pressed
            && resp.hovered()
            && let Some(p) = pos.map(to_stage)
        {
            let editing = s.text_edit.as_ref().map(|e| e.path.clone());
            match editing {
                Some(path) if Self::text_at(s, p).as_ref() == Some(&path) => {
                    let c = Self::caret_at(s, &path, p);
                    s.text_caret(c, shift);
                    self.text_selecting = true;
                    handled = true;
                }
                _ => {
                    if editing.is_some() {
                        s.text_end();
                        self.invalidate();
                    }
                    if s.tool == Tool::Text {
                        match Self::text_at(s, p) {
                            Some(path) => {
                                let c = Self::caret_at(s, &path, p);
                                s.text_begin(path, c);
                                self.text_selecting = true;
                            }
                            None => self.text_press = Some((p, p)),
                        }
                    }
                }
            }
        }
        // In the field being edited: a double-click selects a word, a triple-click all.
        if let Some(path) = s.text_edit.as_ref().map(|e| e.path.clone())
            && (resp.double_clicked() || resp.triple_clicked())
            && let Some(p) = pos.map(to_stage)
            && Self::text_at(s, p).as_ref() == Some(&path)
        {
            if resp.triple_clicked() {
                let n = s
                    .edited_text()
                    .map_or(0, |t| ide_command::text::chars(t).len());
                s.text_caret(0, false);
                s.text_caret(n, true);
            } else {
                let c = Self::caret_at(s, &path, p);
                s.text_select_word(c);
            }
            self.text_selecting = false;
            return true;
        }
        // A Selection-tool double-click on a field edits it.
        if s.tool == Tool::Selection
            && resp.double_clicked()
            && let Some(p) = pos.map(to_stage)
            && let Some(path) = Self::text_at(s, p)
        {
            let c = Self::caret_at(s, &path, p);
            s.text_begin(path, c);
            handled = true;
        }
        if down && let Some(p) = pos.map(to_stage) {
            if let Some((a, _)) = self.text_press {
                self.text_press = Some((a, p));
            }
            if self.text_selecting
                && let Some(path) = s.text_edit.as_ref().map(|e| e.path.clone())
            {
                let c = Self::caret_at(s, &path, p);
                s.text_caret(c, true);
            }
        }
        if released {
            self.text_selecting = false;
            if let Some((a, b)) = self.text_press.take() {
                let w = (b.0 - a.0).abs();
                let at = (a.0.min(b.0), a.1.min(b.1));
                let width = (w > 4.0).then_some(w);
                if let Some(why) = s.no_drawing() {
                    s.notice = Some(why);
                } else if let Err(e) = s.text_new(at, width) {
                    eprintln!("text: {e}");
                }
                self.invalidate();
            }
        }
        handled || s.text_edit.is_some()
    }

    /// Asks for the system's input method while a field is edited, its candidates by the caret
    /// (at the start of what is composed).
    fn input_method(&self, ui: &egui::Ui, s: &Session, rect: Rect, view: &View) {
        let (Some(t), Some(e)) = (s.edited_text(), s.text_edit.as_ref()) else {
            return;
        };
        let at = e.composing.as_ref().map_or(e.caret, |c| c.from);
        let b = text_box(t);
        // Without fonts: the field's box.
        let (p, q) = Self::text_stops(s)
            .and_then(|st| {
                let c = *st.get(at.min(st.len().checked_sub(1)?))?;
                let (a, z) = (c.baseline - c.ascent, c.baseline + c.descent);
                Some(if c.vertical {
                    ((a, c.x), (z, c.x))
                } else {
                    ((c.x, a), (c.x, z))
                })
            })
            .unwrap_or(((b.0, b.1), (b.0, b.3)));
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let m = text_matrix(t);
        let place = s.place();
        let to_screen = |p: (f64, f64)| {
            let p = crate::session::apply(place, crate::session::apply(m, p));
            rect.min
                + Vec2::new(
                    ((p.0 - view.origin.0) * view.zoom / ppp) as f32,
                    ((p.1 - view.origin.1) * view.zoom / ppp) as f32,
                )
        };
        let caret = Rect::from_two_pos(to_screen(p), to_screen(q));
        // X11 puts the candidates at its top left, over the text: there, the line's bottom.
        let area = if cfg!(target_os = "linux") {
            Rect::from_min_max(caret.left_bottom(), caret.right_bottom() + Vec2::splat(1.0))
        } else {
            caret
        };
        ui.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                // The candidates go by this one, not by the caret's (egui-winit).
                rect: area,
                cursor_rect: caret,
                should_interrupt_composition: false,
            });
        });
    }

    /// Keys while a field is edited: typing, deleting, moving the caret, selecting, the
    /// clipboard; Escape ends editing.
    fn text_keys(&mut self, ui: &egui::Ui, s: &mut Session) {
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            let Some(e) = s.text_edit.clone() else { return };
            let n = s
                .edited_text()
                .map_or(0, |t| ide_command::text::chars(t).len());
            match ev {
                egui::Event::Text(t) => {
                    let t: String = t.chars().filter(|c| !c.is_control()).collect();
                    if !t.is_empty() {
                        s.text_type(&t);
                    }
                }
                egui::Event::Ime(egui::ImeEvent::Preedit {
                    text,
                    active_range_chars,
                }) => s.text_compose(&text.replace(['\r', '\n'], ""), active_range_chars),
                egui::Event::Ime(egui::ImeEvent::Commit(t)) => {
                    s.text_composed(&t.chars().filter(|c| !c.is_control()).collect::<String>());
                }
                egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
                    before_chars,
                    after_chars,
                }) => {
                    let (lo, hi) = (e.caret.min(e.anchor), e.caret.max(e.anchor));
                    s.text_remove(hi, (hi + after_chars).min(n));
                    s.text_remove(lo.saturating_sub(before_chars), lo);
                }
                // Empty: no text on the clipboard.
                egui::Event::Paste(t) if t.is_empty() => {}
                egui::Event::Paste(t) => crate::text_paste(ui.ctx(), s, &t),
                egui::Event::Copy => crate::text_clip_set(ui.ctx(), s),
                egui::Event::Cut => {
                    crate::text_clip_set(ui.ctx(), s);
                    if e.caret != e.anchor {
                        s.text_delete(true);
                    }
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    // Ctrl+Shift and Ctrl+Alt chords are the Text menu's shortcuts (the
                    // app runs them on the selected characters).
                    use egui::Key as K;
                    if modifiers.command
                        && (modifiers.alt
                            || modifiers.shift
                                && matches!(key, K::P | K::B | K::I | K::L | K::C | K::R | K::J))
                    {
                        continue;
                    }
                    let shift = modifiers.shift;
                    let (lo, hi) = (e.caret.min(e.anchor), e.caret.max(e.anchor));
                    // Vertical text: up and down move along a column, left and right to
                    // the column beside.
                    let vertical = s
                        .edited_text()
                        .is_some_and(|t| ide_render::text::vertical_of(t).is_some());
                    let key = match key {
                        egui::Key::ArrowUp if vertical => egui::Key::ArrowLeft,
                        egui::Key::ArrowDown if vertical => egui::Key::ArrowRight,
                        egui::Key::ArrowLeft if vertical => egui::Key::ArrowUp,
                        egui::Key::ArrowRight if vertical => egui::Key::ArrowDown,
                        k => k,
                    };
                    // Option (Alt): by words; Cmd (Ctrl) ← → to the line's ends, ↑ ↓ to the
                    // text's (as text fields on the Mac).
                    let chars: Vec<char> = s
                        .edited_text()
                        .map(|t| ide_command::text::chars(t).iter().map(|c| c.0).collect())
                        .unwrap_or_default();
                    let key = match key {
                        egui::Key::ArrowLeft if modifiers.command && !vertical => egui::Key::Home,
                        egui::Key::ArrowRight if modifiers.command && !vertical => egui::Key::End,
                        k => k,
                    };
                    match key {
                        egui::Key::ArrowUp | egui::Key::ArrowDown if modifiers.command => {
                            let to = if key == egui::Key::ArrowUp { 0 } else { n };
                            s.text_caret(to, shift);
                        }
                        egui::Key::ArrowLeft | egui::Key::ArrowRight if modifiers.alt => {
                            let to = word_stop(&chars, e.caret, key == egui::Key::ArrowLeft);
                            s.text_caret(to, shift);
                        }
                        egui::Key::Backspace | egui::Key::Delete if modifiers.alt && lo == hi => {
                            let back = key == egui::Key::Backspace;
                            let to = word_stop(&chars, e.caret, back);
                            if to != e.caret {
                                s.text_caret(to, true);
                                s.text_delete(back);
                            }
                        }
                        egui::Key::Backspace => s.text_delete(true),
                        egui::Key::Delete => s.text_delete(false),
                        egui::Key::Enter => s.text_type("\r"),
                        egui::Key::Escape => {
                            s.text_end();
                            self.invalidate();
                            return;
                        }
                        egui::Key::A if modifiers.command => {
                            s.text_caret(0, false);
                            s.text_caret(n, true);
                        }
                        egui::Key::ArrowLeft => {
                            let to = if !shift && lo != hi {
                                lo
                            } else {
                                e.caret.saturating_sub(1)
                            };
                            s.text_caret(to, shift);
                        }
                        egui::Key::ArrowRight => {
                            let to = if !shift && lo != hi { hi } else { e.caret + 1 };
                            s.text_caret(to, shift);
                        }
                        egui::Key::Home
                        | egui::Key::End
                        | egui::Key::ArrowUp
                        | egui::Key::ArrowDown => {
                            let Some(stops) = Self::text_stops(s) else {
                                // No fonts: Home and End go by paragraph.
                                let cs: Vec<char> = s
                                    .edited_text()
                                    .map(|t| {
                                        ide_command::text::chars(t).iter().map(|c| c.0).collect()
                                    })
                                    .unwrap_or_default();
                                let to = match key {
                                    egui::Key::Home => cs[..e.caret.min(cs.len())]
                                        .iter()
                                        .rposition(|&c| c == '\r')
                                        .map_or(0, |i| i + 1),
                                    egui::Key::End => cs[e.caret.min(cs.len())..]
                                        .iter()
                                        .position(|&c| c == '\r')
                                        .map_or(cs.len(), |i| e.caret + i),
                                    _ => continue,
                                };
                                s.text_caret(to, shift);
                                continue;
                            };
                            let here = stops[e.caret.min(stops.len() - 1)];
                            let same = |st: &ide_render::text::Stop| st.baseline == here.baseline;
                            let to = match key {
                                egui::Key::Home => (0..stops.len()).find(|&i| same(&stops[i])),
                                egui::Key::End => (0..stops.len()).rev().find(|&i| same(&stops[i])),
                                _ => {
                                    let up = key == egui::Key::ArrowUp;
                                    let target = stops
                                        .iter()
                                        .map(|st| st.baseline)
                                        .filter(|&b| {
                                            if up {
                                                b < here.baseline
                                            } else {
                                                b > here.baseline
                                            }
                                        })
                                        .fold(None, |m: Option<f64>, b| {
                                            Some(m.map_or(
                                                b,
                                                |m| if up { m.max(b) } else { m.min(b) },
                                            ))
                                        });
                                    target.map(|b| {
                                        (0..stops.len())
                                            .filter(|&i| stops[i].baseline == b)
                                            .min_by(|&a, &c| {
                                                (stops[a].x - here.x)
                                                    .abs()
                                                    .total_cmp(&(stops[c].x - here.x).abs())
                                            })
                                            .unwrap_or(e.caret)
                                    })
                                }
                            };
                            if let Some(to) = to {
                                s.text_caret(to, shift);
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// The field being edited: its box (a round handle when it grows with its text, a
    /// square one when fixed-width), the selected characters and the caret.
    fn draw_text_edit(
        &self,
        painter: &egui::Painter,
        s: &Session,
        to_screen: &dyn Fn(f64, f64) -> egui::Pos2,
    ) {
        let (Some(t), Some(e)) = (s.edited_text(), s.text_edit.as_ref()) else {
            return;
        };
        let m = text_matrix(t);
        let at = |x: f64, y: f64| {
            let (x, y) = crate::session::apply(m, (x, y));
            to_screen(x, y)
        };
        let b = text_box(t);
        let ink = egui::Stroke::new(1.0, Color32::BLACK);
        let corners = [at(b.0, b.1), at(b.2, b.1), at(b.2, b.3), at(b.0, b.3)];
        for i in 0..4 {
            painter.line_segment([corners[i], corners[(i + 1) % 4]], ink);
        }
        let white = white_handle(t);
        let mut h = corners[2];
        for (k, (x, y)) in text_handles(t) {
            if k == white {
                h = at(x, y);
            } else {
                painter.rect_filled(
                    Rect::from_center_size(at(x, y), Vec2::splat(5.0)),
                    0.0,
                    Color32::BLACK,
                );
            }
        }
        if t.scrollable == Some(true) {
            // A scrollable field's handle is filled black.
            painter.rect_filled(
                Rect::from_center_size(h, Vec2::splat(6.0)),
                0.0,
                Color32::BLACK,
            );
        } else if t.auto_expand == Some(true) {
            painter.circle(h, 3.0, Color32::WHITE, ink);
        } else {
            painter.rect(
                Rect::from_center_size(h, Vec2::splat(6.0)),
                0.0,
                Color32::WHITE,
                ink,
                egui::StrokeKind::Middle,
            );
        }
        let Some(stops) = Self::text_stops(s) else {
            return;
        };
        // The highlight and caret span a line's ascent and descent, kept inside the box:
        // Legacy 5.5 sizes a line by its largest font size, which a large
        // run's descent reaches past.
        // Vertical text's stops have their axes swapped: drawn through `atl`.
        let v = stops.first().is_some_and(|st| st.vertical);
        let atl = |p: f64, q: f64| if v { at(q, p) } else { at(p, q) };
        let (b_lo, b_hi) = if v { (b.0, b.2) } else { (b.1, b.3) };
        let span = |st: &ide_render::text::Stop| {
            let top = (st.baseline - st.ascent).clamp(b_lo, b_hi);
            (top, (st.baseline + st.descent).clamp(top, b_hi))
        };
        let (lo, hi) = (e.caret.min(e.anchor), e.caret.max(e.anchor));
        for i in lo..hi.min(stops.len() - 1) {
            let (a, c) = (stops[i], stops[i + 1]);
            let x1 = if c.baseline == a.baseline {
                c.x
            } else {
                a.x + 4.0
            };
            let (top, bottom) = span(&a);
            let r = Rect::from_two_pos(atl(a.x, top), atl(x1, bottom));
            painter.rect_filled(
                r,
                0.0,
                Color32::from_rgba_unmultiplied(0x30, 0x70, 0xd0, 0x70),
            );
        }
        // What an input method is composing is underlined, the part being converted thicker.
        if let Some(c) = &e.composing {
            let active = c.active.clone().unwrap_or(0..0);
            for i in c.from..c.to.min(stops.len() - 1) {
                let (a, z) = (stops[i], stops[i + 1]);
                if z.baseline != a.baseline {
                    continue;
                }
                let (_, y) = span(&a);
                let thick = active.contains(&(i - c.from));
                painter.line_segment(
                    [atl(a.x, y), atl(z.x, y)],
                    egui::Stroke::new(if thick { 2.5 } else { 1.0 }, Color32::BLACK),
                );
            }
        }
        let c = stops[e.caret.min(stops.len() - 1)];
        let (top, bottom) = span(&c);
        painter.line_segment(
            [atl(c.x, top), atl(c.x, bottom)],
            egui::Stroke::new(1.5, Color32::BLACK),
        );
    }

    fn draw_handles(
        &self,
        painter: &egui::Painter,
        s: &mut Session,
        rect: Rect,
        view: &View,
        ppp: f32,
    ) {
        if s.tool != crate::session::Tool::FreeTransform {
            return;
        }
        // Envelope: its outline, anchors (squares) and tangent handles (circles on lines).
        if s.envelope
            && let Some(e) = &self.envelope
            && match e.er {
                Some(er) => s.selected_one() == Some(er),
                None => s.selected_one().is_none() && !s.parts.is_empty(),
            }
        {
            let place = s.place();
            let at = |p: (f64, f64)| {
                let p = crate::session::apply(place, p);
                rect.min
                    + Vec2::new(
                        ((p.0 - view.origin.0) * view.zoom) as f32 / ppp,
                        ((p.1 - view.origin.1) * view.zoom) as f32 / ppp,
                    )
            };
            let env = e.shown();
            let thin = egui::Stroke::new(1.0, Color32::BLACK);
            for seg in &env {
                let pts: Vec<egui::Pos2> = (0..=16)
                    .map(|k| at(ide_geom::ops::cubic_at(seg, f64::from(k) / 16.0)))
                    .collect();
                painter.add(egui::Shape::line(pts, thin));
                painter.line_segment([at(seg[0]), at(seg[1])], thin);
                painter.line_segment([at(seg[3]), at(seg[2])], thin);
            }
            let hs = ide_geom::ops::envelope_handles(&env);
            for (k, &h) in hs.iter().enumerate() {
                let c = at(h);
                if k < 8 {
                    painter.rect_filled(
                        Rect::from_center_size(c, Vec2::splat(6.0)),
                        0.0,
                        Color32::BLACK,
                    );
                } else {
                    painter.circle(c, 2.5, Color32::WHITE, thin);
                }
            }
            return;
        }
        if let Some((c, h, start, now)) = self.distort_drag {
            let c = distorted(c, h, (now.0 - start.0, now.1 - start.1), self.distort_taper);
            let pts: Vec<egui::Pos2> = c
                .iter()
                .map(|&p| {
                    rect.min
                        + Vec2::new(
                            ((p.0 - view.origin.0) * view.zoom) as f32 / ppp,
                            ((p.1 - view.origin.1) * view.zoom) as f32 / ppp,
                        )
                })
                .collect();
            painter.add(egui::Shape::closed_line(
                pts,
                egui::Stroke::new(1.0, Color32::BLACK),
            ));
            return;
        }
        let to_screen = |p: (f64, f64)| {
            rect.min
                + Vec2::new(
                    ((p.0 - view.origin.0) * view.zoom) as f32 / ppp,
                    ((p.1 - view.origin.1) * view.zoom) as f32 / ppp,
                )
        };
        let stroke = egui::Stroke::new(1.0, Color32::BLACK);
        if let Some(t) = &self.transform {
            let pts: Vec<egui::Pos2> = t
                .frame
                .corners()
                .iter()
                .map(|&p| to_screen(t.map(p)))
                .collect();
            painter.add(egui::Shape::closed_line(pts, stroke));
            return;
        }
        let Some((er, bx)) = ft_target(s, view) else {
            return;
        };
        // Several things: an outline round the box. One element: only handles, the line round it is
        // its selection outline.
        if er.is_none() && !s.selection.is_empty() {
            let pts: Vec<egui::Pos2> = bx.corners().iter().map(|&p| to_screen(p)).collect();
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        for h in bx.handles() {
            let r = Rect::from_center_size(to_screen(h), Vec2::splat(6.0));
            painter.rect_filled(r, 0.0, Color32::WHITE);
            painter.rect_stroke(r, 0.0, stroke, egui::StrokeKind::Inside);
        }
        // Several things: each element's own point (not a raw shape's), a smaller circle.
        if er.is_none() && !s.selection.is_empty() {
            for &e in &s.selection {
                let shape = matches!(
                    ide_command::element(&s.doc, &s.path(e)),
                    Some(ide_model::PageElement::Shape(_))
                );
                if !shape && let Some(p) = selected_pivot(s, e) {
                    painter.circle(to_screen(p), 2.5, Color32::WHITE, stroke);
                }
            }
        }
        // The transformation point (where it is being dragged to, during a drag).
        let c = self
            .tp_drag
            .map(|(_, at)| at)
            .or_else(|| ft_pivot(s, er))
            .unwrap_or_else(|| bx.centre());
        painter.circle(to_screen(c), 3.5, Color32::WHITE, stroke);
    }

    /// Rulers and guides. Returns whether a guide drag has the pointer: dragged out of a
    /// ruler (a new guide), or an existing guide dragged with the Selection tool; let go over
    /// a ruler, it is removed.
    fn guides(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
    ) -> bool {
        let v = ide_command::ViewSettings::of(&s.doc);
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let unplace = crate::session::invert(s.place());
        let to_local = |p: egui::Pos2| {
            crate::session::apply(
                unplace,
                (
                    view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                    view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
                ),
            )
        };
        let on_ruler =
            |p: egui::Pos2| v.rulers && (p.x < rect.left() + RULER || p.y < rect.top() + RULER);
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
        {
            if v.rulers && p.y < rect.top() + RULER && p.x >= rect.left() + RULER {
                self.guide_drag = Some((false, None, to_local(p).1));
            } else if v.rulers && p.x < rect.left() + RULER && p.y >= rect.top() + RULER {
                self.guide_drag = Some((true, None, to_local(p).0));
            } else if v.guides_visible
                && !v.guides_locked
                && s.tool == crate::session::Tool::Selection
            {
                let q = to_local(p);
                let near = 3.0 / s.local_zoom().max(1e-9);
                let guides = s.timeline().map(|t| t.guide_lines()).unwrap_or_default();
                if let Some(i) = guides
                    .iter()
                    .position(|g| (if g.vertical { q.0 } else { q.1 } - g.at).abs() <= near)
                {
                    let g = guides[i];
                    self.guide_drag = Some((g.vertical, Some(i), g.at));
                }
            }
        }
        let Some((vertical, which, _)) = self.guide_drag else {
            return false;
        };
        let p = resp.interact_pointer_pos();
        if let Some(p) = p {
            let q = to_local(p);
            let at = if vertical { q.0 } else { q.1 };
            self.guide_drag = Some((vertical, which, at));
        }
        if resp.drag_stopped() {
            self.guide_drag = None;
            let mut guides = s.timeline().map(|t| t.guide_lines()).unwrap_or_default();
            if let Some(i) = which
                && i < guides.len()
            {
                guides.remove(i);
            }
            if let Some(p) = p
                && !on_ruler(p)
            {
                let q = to_local(p);
                // Whole pixels, as legacy 5.5 keeps them.
                let at = if vertical { q.0 } else { q.1 }.round();
                guides.push(ide_model::Guide { vertical, at });
            }
            s.set_guides(guides);
        }
        true
    }

    /// 9-slice guides in symbol-editing mode: drag one with the Selection tool (they don't
    /// snap). Returns whether a guide drag has the pointer.
    fn slice_guides(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
    ) -> bool {
        let Some((name, grid)) = s.scale_grid() else {
            self.slice_drag = None;
            return false;
        };
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let to_local = |p: egui::Pos2| {
            (
                view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
            )
        };
        let along = |i: usize, q: (f64, f64)| if i.is_multiple_of(2) { q.0 } else { q.1 };
        if self.slice_drag.is_none()
            && s.tool == crate::session::Tool::Selection
            && resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = resp.ctx.input(|i| i.pointer.press_origin())
        {
            let q = to_local(p);
            let near = 3.0 / s.local_zoom().max(1e-9);
            if let Some(i) = (0..4)
                .filter(|&i| (along(i, q) - grid[i]).abs() <= near)
                .min_by(|&a, &b| {
                    (along(a, q) - grid[a])
                        .abs()
                        .total_cmp(&(along(b, q) - grid[b]).abs())
                })
            {
                self.slice_drag = Some((i, grid[i]));
            }
        }
        let Some((i, _)) = self.slice_drag else {
            return false;
        };
        if let Some(p) = resp.interact_pointer_pos() {
            // Whole twips, and not past the opposite guide.
            let mut v = (along(i, to_local(p)) * 20.0).round() / 20.0;
            let other = grid[(i + 2) % 4];
            v = if i < 2 {
                v.min(other - 0.05)
            } else {
                v.max(other + 0.05)
            };
            self.slice_drag = Some((i, v));
        }
        if resp.drag_stopped()
            && let Some((i, v)) = self.slice_drag.take()
            && v != grid[i]
        {
            let mut g = grid;
            g[i] = v;
            if let Err(e) = s.library_action(crate::session::LibraryAction::ScaleGrid(name, g)) {
                eprintln!("9-slice guide: {e}");
            }
        }
        true
    }

    /// The 9-slice guides (symbol-editing mode): dashed lines across the view.
    fn draw_slice_guides(
        &self,
        painter: &egui::Painter,
        s: &Session,
        rect: Rect,
        view: &View,
        ppp: f32,
    ) {
        let Some((_, mut grid)) = s.scale_grid() else {
            return;
        };
        if let Some((i, v)) = self.slice_drag {
            grid[i] = v;
        }
        let x = |v: f64| rect.left() + ((v - view.origin.0) * view.zoom) as f32 / ppp;
        let y = |v: f64| rect.top() + ((v - view.origin.1) * view.zoom) as f32 / ppp;
        let stroke = egui::Stroke::new(1.0, Color32::from_gray(0x40));
        for (i, &v) in grid.iter().enumerate() {
            let ends = if i.is_multiple_of(2) {
                [pos2(x(v), rect.top()), pos2(x(v), rect.bottom())]
            } else {
                [pos2(rect.left(), y(v)), pos2(rect.right(), y(v))]
            };
            painter.extend(egui::Shape::dashed_line(&ends, stroke, 4.0, 3.0));
        }
    }

    /// Keeps [`Self::ruler_marks`] as legacy 5.5's rulers: the box of the selection being moved, of
    /// the line or shape being drawn, of the Selection tool's marquee, or where the pointer is
    /// while a guide is dragged. Scaling and freehand drawing mark nothing.
    fn mark_rulers(&mut self, ui: &egui::Ui, s: &Session, rect: Rect, view: &View, ppp: f32) {
        if ui.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer.interact_pos().is_some_and(|p| rect.contains(p))
        }) {
            self.ruler_marks = None;
        }
        let of_screen = |p: egui::Pos2| {
            (
                view.origin.0 + f64::from((p.x - rect.left()) * ppp) / view.zoom,
                view.origin.1 + f64::from((p.y - rect.top()) * ppp) / view.zoom,
            )
        };
        // A box of the edited timeline's pixels, on the stage.
        let place = s.place();
        let placed = |b: [f64; 4]| {
            points_box(
                [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])]
                    .map(|q| crate::session::apply(place, q)),
            )
        };
        let marks = if self.guide_drag.is_some() {
            ui.ctx()
                .pointer_latest_pos()
                .map(|p| points_box([of_screen(p)]))
        } else if let Some((a, b)) = self.marquee {
            (a != b).then(|| points_box([of_screen(a), of_screen(b)]))
        } else if let Some((a, b)) = self.drawing {
            let m = drawn_shape(
                s.tool,
                a,
                b,
                ui.input(|i| i.modifiers.shift),
                ui.input(|i| i.modifiers.alt),
                (s.polystar_sides, s.polystar_star),
                s.tool_shape_options(),
            );
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            m.filter(|m| !m.edges.is_empty()).map(|m| {
                placed(points_box(m.edges.iter().flat_map(|e| {
                    (0..=8).map(|i| {
                        let q = e.seg.eval(f64::from(i) / 8.0);
                        (q.0 / k, q.1 / k)
                    })
                })))
            })
        } else if let Some(d) = self.drag.or(self.part_drag).filter(|d| *d != (0.0, 0.0)) {
            s.mixed_bounds()
                .map(|b| placed([b.0 + d.0, b.1 + d.1, b.2 + d.0, b.3 + d.1]))
        } else {
            None
        };
        if marks.is_some() {
            self.ruler_marks = marks;
        }
    }

    /// The rulers (when shown) and the guides.
    fn draw_guides(&self, painter: &egui::Painter, s: &Session, rect: Rect, view: &View, ppp: f32) {
        let v = ide_command::ViewSettings::of(&s.doc);
        let place = s.place();
        let to_screen = |x: f64, y: f64| {
            let (x, y) = crate::session::apply(place, (x, y));
            pos2(
                rect.left() + ((x - view.origin.0) * view.zoom) as f32 / ppp,
                rect.top() + ((y - view.origin.1) * view.zoom) as f32 / ppp,
            )
        };
        let c = ide_render::shape::color(Some(&v.guides_color), None);
        let colour = Color32::from_rgb(c.r, c.g, c.b);
        let mut lines: Vec<(bool, f64)> = if v.guides_visible {
            s.timeline()
                .map(|t| t.guide_lines())
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .filter(|(i, _)| !matches!(self.guide_drag, Some((_, Some(j), _)) if j == *i))
                .map(|(_, g)| (g.vertical, g.at))
                .collect()
        } else {
            Vec::new()
        };
        if let Some((vertical, _, at)) = self.guide_drag {
            lines.push((vertical, at));
        }
        // Across the view (through the in-place matrix, so a turned symbol's guides turn).
        let inv = crate::session::invert(place);
        let corners = [
            (view.origin.0, view.origin.1),
            (
                view.origin.0 + f64::from(rect.width() * ppp) / view.zoom,
                view.origin.1,
            ),
            (
                view.origin.0 + f64::from(rect.width() * ppp) / view.zoom,
                view.origin.1 + f64::from(rect.height() * ppp) / view.zoom,
            ),
            (
                view.origin.0,
                view.origin.1 + f64::from(rect.height() * ppp) / view.zoom,
            ),
        ]
        .map(|c| crate::session::apply(inv, c));
        let lo = |k: usize| {
            corners
                .iter()
                .map(|c| if k == 0 { c.0 } else { c.1 })
                .fold(f64::MAX, f64::min)
        };
        let hi = |k: usize| {
            corners
                .iter()
                .map(|c| if k == 0 { c.0 } else { c.1 })
                .fold(f64::MIN, f64::max)
        };
        for (vertical, at) in lines {
            let (a, b) = if vertical {
                (to_screen(at, lo(1)), to_screen(at, hi(1)))
            } else {
                (to_screen(lo(0), at), to_screen(hi(0), at))
            };
            painter.line_segment([a, b], egui::Stroke::new(1.0, colour));
        }
        if !v.rulers {
            return;
        }
        // Rulers in the document's ruler units (Modify ▸ Document), ticks every 5 or more
        // screen pixels and no closer than a stage pixel, labelled every tenth.
        let bg = crate::theme::gray(0xE8);
        let ink = crate::theme::gray(0x40);
        let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + RULER));
        let left = Rect::from_min_max(rect.min, pos2(rect.left() + RULER, rect.bottom()));
        painter.rect_filled(top, 0.0, bg);
        painter.rect_filled(left, 0.0, bg);
        let z = view.zoom / f64::from(ppp);
        let units = s.doc.dom.ruler_units();
        let per_unit = crate::new_document::UNIT_SCALE[units].0;
        let unit_step = [
            0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0,
            1000.0,
        ]
        .into_iter()
        .find(|st| st * per_unit >= 1.0 && st * per_unit * z >= 5.0)
        .unwrap_or(1000.0);
        let step = unit_step * per_unit;
        let label_every = step * 10.0;
        let label = |px: f64| {
            let s = format!("{:.2}", px / per_unit);
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        };
        let font = egui::FontId::proportional(8.0);
        let x0 = view.origin.0;
        let x1 = x0 + f64::from(rect.width()) / z;
        let mut k = (x0 / step).floor();
        while k * step <= x1 {
            let x = k * step;
            k += 1.0;
            let sx = rect.left() + ((x - x0) * z) as f32;
            if sx > top.left() + RULER {
                let major = ((x / label_every).round() * label_every - x).abs() < step * 1e-6;
                let len = if major { RULER } else { RULER / 3.0 };
                painter.line_segment(
                    [pos2(sx, top.bottom() - len), pos2(sx, top.bottom())],
                    egui::Stroke::new(1.0, ink),
                );
                if major {
                    painter.text(
                        pos2(sx + 2.0, top.top()),
                        egui::Align2::LEFT_TOP,
                        label(x),
                        font.clone(),
                        ink,
                    );
                }
            }
        }
        let y0 = view.origin.1;
        let y1 = y0 + f64::from(rect.height()) / z;
        let mut k = (y0 / step).floor();
        while k * step <= y1 {
            let y = k * step;
            k += 1.0;
            let sy = rect.top() + ((y - y0) * z) as f32;
            if sy > left.top() + RULER {
                let major = ((y / label_every).round() * label_every - y).abs() < step * 1e-6;
                let len = if major { RULER } else { RULER / 3.0 };
                painter.line_segment(
                    [pos2(left.right() - len, sy), pos2(left.right(), sy)],
                    egui::Stroke::new(1.0, ink),
                );
                if major {
                    painter.text(
                        pos2(left.left() + 1.0, sy + 1.0),
                        egui::Align2::LEFT_TOP,
                        label(y),
                        font.clone(),
                        ink,
                    );
                }
            }
        }
        // The marks of what is moved or drawn, across the rulers.
        if let Some([l, t, r, b]) = self.ruler_marks {
            let mark = egui::Stroke::new(1.0, crate::theme::gray(0x00));
            for x in [l, r] {
                let sx = rect.left() + ((x - x0) * z) as f32;
                painter.line_segment([pos2(sx, top.top()), pos2(sx, top.bottom())], mark);
            }
            for y in [t, b] {
                let sy = rect.top() + ((y - y0) * z) as f32;
                painter.line_segment([pos2(left.left(), sy), pos2(left.right(), sy)], mark);
            }
        }
        painter.rect_filled(Rect::from_min_size(rect.min, Vec2::splat(RULER)), 0.0, bg);
    }

    /// Click to select (Shift adds or removes), drag selected elements to move them; the move
    /// becomes one History step when the drag ends.
    /// Calls `deactivate` on the extensible tool left and `activate` on the one chosen.
    fn switch_ext_tool(&mut self, s: &mut Session) {
        if self.last_tool == Some(s.tool) {
            return;
        }
        if let Some(crate::session::Tool::Extensible(i)) = self.last_tool
            && let Some(t) = self.ext_tools.get_mut(usize::from(i))
        {
            t.call(s, "deactivate", &[]);
        }
        if let crate::session::Tool::Extensible(i) = s.tool
            && let Some(t) = self.ext_tools.get_mut(usize::from(i))
        {
            t.call(s, "activate", &[]);
            t.call(s, "setCursor", &[]);
        }
        self.ext_down = false;
        self.ext_at = None;
        self.last_tool = Some(s.tool);
    }

    /// An extensible tool on the stage: the pointer (in the edited timeline's pixels),
    /// the button and keys go to its `mouseDown`, `mouseMove`, `mouseUp`,
    /// `mouseDoubleClick`, `keyDown` and `keyUp`; its drawing layer shows over the stage.
    fn ext_tool(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
        i: usize,
    ) {
        if i >= self.ext_tools.len() {
            return;
        }
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let unplace = crate::session::invert(s.place());
        let to_local = |p: egui::Pos2| {
            crate::session::apply(
                unplace,
                (
                    view.origin.0 + f64::from(p.x - rect.left()) * ppp / view.zoom,
                    view.origin.1 + f64::from(p.y - rect.top()) * ppp / view.zoom,
                ),
            )
        };
        let (pos, mods, keys) = ui.input(|inp| {
            let keys: Vec<(String, bool)> = inp
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed,
                        repeat: false,
                        ..
                    } => Some((key.name().to_owned(), *pressed)),
                    _ => None,
                })
                .collect();
            (inp.pointer.latest_pos(), inp.modifiers, keys)
        });
        let tool = &mut self.ext_tools[i];
        let at = pos
            .filter(|p| rect.contains(*p) || self.ext_down)
            .map(to_local);
        if let Some(t) = tool.engine.tool() {
            t.input.shift = mods.shift;
            t.input.alt = mods.alt;
            t.input.ctl = mods.ctrl || mods.mac_cmd;
            if let Some(a) = at {
                t.input.pen_loc = a;
            }
        }
        let mut changed = false;
        let point = |a: (f64, f64)| serde_json::json!({"x": a.0, "y": a.1});
        if resp.drag_started_by(egui::PointerButton::Primary)
            || (resp.is_pointer_button_down_on() && !self.ext_down)
        {
            if let (Some(a), Some(t)) = (at, tool.engine.tool()) {
                t.input.pen_down_loc = a;
                t.input.mouse_down = true;
            }
            self.ext_down = true;
            changed |= tool.call(s, "mouseDown", &[]);
        }
        if let Some(a) = at
            && self.ext_at != Some(a)
        {
            self.ext_at = Some(a);
            changed |= tool.call(s, "mouseMove", &[point(a)]);
        }
        let down = ui.input(|inp| inp.pointer.primary_down());
        if self.ext_down && !down {
            self.ext_down = false;
            if let Some(t) = tool.engine.tool() {
                t.input.mouse_down = false;
            }
            changed |= tool.call(s, "mouseUp", &[]);
        }
        if resp.double_clicked() {
            changed |= tool.call(s, "mouseDoubleClick", &[]);
        }
        // `fl.tools.setCursor`'s cursor over the stage (numbers as in legacy 5.5 extensibility
        // reference).
        if resp.hovered()
            && let Some(t) = tool.engine.tool()
        {
            use egui::CursorIcon as C;
            let icon = match t.cursor {
                1 | 2 => C::Default,
                3 => C::Move,
                4 => C::ResizeHorizontal,
                5 => C::ResizeVertical,
                6 => C::NotAllowed,
                7 => C::Grab,
                _ => C::Crosshair,
            };
            ui.ctx().set_cursor_icon(icon);
        }
        if resp.hovered() {
            for (k, pressed) in keys {
                if let Some(t) = tool.engine.tool() {
                    t.input.key = k;
                }
                changed |= tool.call(s, if pressed { "keyDown" } else { "keyUp" }, &[]);
            }
        }
        // The drawing layer, in stage pixels.
        let preview = tool.preview();
        if changed {
            self.invalidate();
        }
        if !preview.is_empty() {
            let painter = ui.painter_at(rect);
            let to_screen = |x: f64, y: f64| {
                egui::pos2(
                    rect.left() + ((x - view.origin.0) * view.zoom / ppp) as f32,
                    rect.top() + ((y - view.origin.1) * view.zoom / ppp) as f32,
                )
            };
            crate::ext_tools::draw_preview(&painter, &preview, &to_screen);
        }
        if self.ext_down {
            ui.ctx().request_repaint();
        }
    }

    /// Control ▸ Enable Simple Buttons with the Selection tool: the button under the pointer
    /// shows its Over frame, and Down while pressed; the press doesn't select it (Alt+click
    /// still does, as does a drag started off the button). Returns whether the pointer is
    /// pressing a button (the click is the button's).
    fn simple_buttons(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
    ) -> bool {
        if !s.simple_buttons || s.playing || s.tool != crate::session::Tool::Selection {
            s.button_state = None;
            return false;
        }
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let (pos, down, press, alt) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.modifiers.alt,
            )
        });
        let over = pos.filter(|p| rect.contains(*p)).and_then(|p| {
            let at = (
                f64::from(p.x - rect.left()) * ppp,
                f64::from(p.y - rect.top()) * ppp,
            );
            let tl = s.current().timeline.clone();
            s.renderer.button_at(&tl, s.current().frame, view, at)
        });
        // A press keeps its button until released, Down only while over it.
        let pressed = self.button_press;
        if press && resp.hovered() && !alt {
            self.button_press = over;
        }
        if !down {
            self.button_press = None;
        }
        s.button_state = match (self.button_press, over) {
            (Some(b), Some(o)) if b == o => Some((b, ide_render::BUTTON_DOWN)),
            (Some(_), _) => None,
            (None, Some(o)) if !down => Some((o, ide_render::BUTTON_OVER)),
            _ => None,
        };
        if over.is_some() || self.button_press.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        self.button_press.is_some() || (pressed.is_some() && resp.clicked())
    }

    /// Drags a shape hint (Selection tool, hints shown) on the keyframe it shows on; it snaps
    /// to its keyframe shape's nearest vertex within reach. True while a hint has the pointer.
    fn shape_hint_drag(
        &mut self,
        s: &mut Session,
        resp: &egui::Response,
        to_stage: impl Fn(egui::Pos2) -> (f64, f64),
    ) -> bool {
        if !s.show_hints {
            return false;
        }
        let reach = 8.0 / s.local_zoom().max(1e-9);
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
        {
            let q = to_stage(p);
            let d = |a: (f64, f64)| (a.0 - q.0).hypot(a.1 - q.1);
            if let Some((k, at, _)) = s
                .shape_hint_marks()
                .into_iter()
                .filter(|m| d(m.1) <= reach)
                .min_by(|a, b| d(a.1).total_cmp(&d(b.1)))
            {
                self.hint_drag = Some((k, at));
                return true;
            }
        }
        let Some((k, _)) = self.hint_drag else {
            return false;
        };
        if resp.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
        {
            let q = to_stage(p);
            let q = s.shape_hint_snap(q, reach).unwrap_or(q);
            self.hint_drag = Some((k, q));
        }
        if resp.drag_stopped() {
            if let Some((k, to)) = self.hint_drag.take() {
                // Let go outside the stage's view (not on the pasteboard), it is removed.
                let out = resp
                    .interact_pointer_pos()
                    .is_some_and(|p| !resp.rect.contains(p));
                let done = if out {
                    s.remove_shape_hint(k)
                } else {
                    s.move_shape_hint(k, to)
                };
                if let Err(e) = done {
                    eprintln!("shape hint: {e}");
                }
            }
            self.invalidate();
        }
        true
    }

    /// The shape hint under stage point `q` (within 8 screen pixels).
    fn shape_hint_at(&self, s: &Session, q: (f64, f64)) -> Option<u32> {
        if !s.show_hints {
            return None;
        }
        let reach = 8.0 / s.local_zoom().max(1e-9);
        let d = |a: (f64, f64)| (a.0 - q.0).hypot(a.1 - q.1);
        s.shape_hint_marks()
            .into_iter()
            .filter(|m| d(m.1) <= reach)
            .min_by(|a, b| d(a.1).total_cmp(&d(b.1)))
            .map(|m| m.0)
    }

    /// Drags on the selected motion tween's path: the Selection tool bends a segment
    /// (not on the instance itself), the Subselection tool moves a keyframe's point or
    /// handle (Alt on a point pulls both handles out). True while the path has the pointer.
    fn motion_path_drag(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        to_stage: impl Fn(egui::Pos2) -> (f64, f64),
        hit: Option<ide_render::ElementRef>,
    ) -> bool {
        use ide_command::motion_path::Part;
        let sub = s.tool == crate::session::Tool::Subselection;
        let ft = s.tool == crate::session::Tool::FreeTransform;
        let picked = s.selected_path().is_some();
        let shown = if sub {
            s.motion_path()
        } else {
            s.shown_motion_path()
        };
        let reach = 6.0 / s.local_zoom().max(1e-9);
        // How far a stage point is from the shown path, the nearest segment and where on it.
        let nearest = |q: (f64, f64)| {
            let mp = shown.as_ref()?;
            let o = (q.0 - mp.origin.0, q.1 - mp.origin.1);
            let mut best: Option<(f64, ide_command::motion_path::Segment, f64)> = None;
            for g in &mp.segments {
                for i in 0..=64 {
                    let u = f64::from(i) / 64.0;
                    let (x, y) = g.eval(u);
                    let dist = (x - o.0).hypot(y - o.1);
                    if best.as_ref().is_none_or(|b| dist < b.0) {
                        best = Some((dist, *g, u));
                    }
                }
            }
            best
        };
        let on_path =
            |q: (f64, f64)| hit.is_none() && nearest(q).is_some_and(|(dist, ..)| dist <= reach);
        // A click on the path (not on something over it) selects the path on its own; a click
        // elsewhere lets it go (legacy 5.5).
        if !sub
            && self.path_drag.is_none()
            && resp.clicked_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
        {
            if let Some(mp) = &shown
                && on_path(to_stage(p))
            {
                s.pick_path(Some(mp.fp.clone()));
                self.invalidate();
                return true;
            }
            s.pick_path(None);
            return false;
        }
        // Moving or (Free Transform) scaling a path selected on its own.
        if !sub
            && picked
            && resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
            && let Some(mp) = &shown
        {
            let q = to_stage(p);
            let o = (q.0 - mp.origin.0, q.1 - mp.origin.1);
            let (x0, y0, x1, y1) = segs_bounds(&mp.segments);
            let mut handle = None;
            if ft {
                for (hx, x) in [(-1i8, x0), (0, (x0 + x1) / 2.0), (1, x1)] {
                    for (hy, y) in [(-1i8, y0), (0, (y0 + y1) / 2.0), (1, y1)] {
                        if (hx, hy) != (0, 0) && (x - o.0).hypot(y - o.1) <= reach {
                            handle = Some((hx, hy));
                        }
                    }
                }
            }
            let inside = ft
                && o.0 >= x0 - reach
                && o.0 <= x1 + reach
                && o.1 >= y0 - reach
                && o.1 <= y1 + reach;
            if let Some(h) = handle {
                self.path_drag = Some(PathDrag::Scale { h, from: o, now: o });
                return true;
            }
            let outside = o.0 < x0 || o.0 > x1 || o.1 < y0 || o.1 > y1;
            // Just outside a corner: rotate (legacy 5.5's Free Transform).
            let corner = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
                .iter()
                .any(|c| (c.0 - o.0).hypot(c.1 - o.1) <= 3.0 * reach);
            if ft
                && outside
                && corner
                && let Some(c) = s.selected_path_centre()
            {
                self.path_drag = Some(PathDrag::Rotate {
                    centre: (c.0 - mp.origin.0, c.1 - mp.origin.1),
                    from: o,
                    now: o,
                    shift: false,
                });
                return true;
            }
            // On an edge between the handles: skew along it.
            let (w, h) = (x1 - x0, y1 - y0);
            let edge = [
                (
                    (0i8, -1i8),
                    (o.1 - y0).abs() <= reach && o.0 > x0 && o.0 < x1 && h > 1e-9,
                ),
                (
                    (0, 1),
                    (o.1 - y1).abs() <= reach && o.0 > x0 && o.0 < x1 && h > 1e-9,
                ),
                (
                    (-1, 0),
                    (o.0 - x0).abs() <= reach && o.1 > y0 && o.1 < y1 && w > 1e-9,
                ),
                (
                    (1, 0),
                    (o.0 - x1).abs() <= reach && o.1 > y0 && o.1 < y1 && w > 1e-9,
                ),
            ]
            .into_iter()
            .find_map(|(e, on)| on.then_some(e));
            if ft && let Some(edge) = edge {
                self.path_drag = Some(PathDrag::Skew {
                    edge,
                    b: (x0, y0, x1, y1),
                    from: o,
                    now: o,
                });
                return true;
            }
            if inside || on_path(q) {
                self.path_drag = Some(PathDrag::Move { from: o, now: o });
                return true;
            }
            s.pick_path(None);
        }
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
            && let Some(mp) = &shown
            && !mp.segments.is_empty()
        {
            let q = to_stage(p);
            let o = (q.0 - mp.origin.0, q.1 - mp.origin.1);
            let d = |a: (f64, f64)| (a.0 - o.0).hypot(a.1 - o.1);
            if sub {
                let alt = ui.input(|i| i.modifiers.alt);
                let mut best: Option<(f64, PathDrag)> = None;
                let mut offer = |dist: f64, drag: PathDrag| {
                    if dist <= reach && best.as_ref().is_none_or(|b| dist < b.0) {
                        best = Some((dist, drag));
                    }
                };
                for g in &mp.segments {
                    for (a, h, t, part) in
                        [(0, 1, g.from, Part::Next), (3, 2, g.to, Part::Previous)]
                    {
                        let (pa, ph) = (g.points[a], g.points[h]);
                        if (pa.0 - ph.0).hypot(pa.1 - ph.1) > 0.01 {
                            // Handles a little ahead of points.
                            offer(
                                d(ph) * 0.9,
                                PathDrag::Point {
                                    t,
                                    part,
                                    mirror: false,
                                    anchor: pa,
                                    now: ph,
                                },
                            );
                        }
                        offer(
                            d(pa),
                            PathDrag::Point {
                                t,
                                part: if alt { Part::Next } else { Part::Anchor },
                                mirror: alt,
                                anchor: pa,
                                now: pa,
                            },
                        );
                    }
                }
                if let Some((_, drag)) = best {
                    self.path_drag = Some(drag);
                    return true;
                }
            } else if on_path(q) {
                // Bent where it was grabbed, selected or not (a drag on the path with nothing
                // selected bends it).
                if let Some((_, seg, u)) = nearest(q)
                    && u > 0.02
                    && u < 0.98
                {
                    self.path_drag = Some(PathDrag::Bend {
                        seg,
                        u,
                        from: o,
                        now: o,
                    });
                    return true;
                }
            }
        }
        let Some(mut drag) = self.path_drag else {
            return false;
        };
        if resp.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
            && let Some(mp) = &shown
        {
            let q = to_stage(p);
            let o = (q.0 - mp.origin.0, q.1 - mp.origin.1);
            match &mut drag {
                PathDrag::Bend { now, .. }
                | PathDrag::Point { now, .. }
                | PathDrag::Move { now, .. }
                | PathDrag::Skew { now, .. }
                | PathDrag::Scale { now, .. } => *now = o,
                PathDrag::Rotate { now, shift, .. } => {
                    *now = o;
                    *shift = resp.ctx.input(|i| i.modifiers.shift);
                }
            }
            self.path_drag = Some(drag);
        }
        if resp.drag_stopped() {
            self.path_drag = None;
            let r = match drag {
                PathDrag::Bend { seg, u, from, now } => {
                    s.bend_motion_path(&seg, u, (now.0 - from.0, now.1 - from.1))
                }
                PathDrag::Point { .. } => s.set_motion_path(&drag.edits()),
                PathDrag::Move { from, now } => match s.selected_path_bounds() {
                    Some((x, y, _, _)) => s.set_path_bounds(
                        [
                            Some(x + now.0 - from.0),
                            Some(y + now.1 - from.1),
                            None,
                            None,
                        ],
                        "Move",
                    ),
                    None => Ok(()),
                },
                PathDrag::Rotate { .. } | PathDrag::Skew { .. } => match (drag.linear(), &shown) {
                    (Some((l, c)), Some(mp)) => {
                        s.transform_path(l, Some((c.0 + mp.origin.0, c.1 + mp.origin.1)))
                    }
                    _ => Ok(()),
                },
                PathDrag::Scale { h, from, now } => match &shown {
                    Some(mp) => {
                        let b = segs_bounds(&mp.segments);
                        let (x0, y0, x1, y1) =
                            scaled_bounds(b, h, (now.0 - from.0, now.1 - from.1));
                        let (ox, oy) = mp.origin;
                        s.set_path_bounds(
                            [
                                Some(ox + x0),
                                Some(oy + y0),
                                (h.0 != 0).then_some(x1 - x0),
                                (h.1 != 0).then_some(y1 - y0),
                            ],
                            "Scale",
                        )
                    }
                    None => Ok(()),
                },
            };
            if let Err(e) = r {
                eprintln!("motion path: {e}");
            }
            self.invalidate();
        }
        true
    }

    fn select_and_drag(
        &mut self,
        ui: &egui::Ui,
        s: &mut Session,
        resp: &egui::Response,
        rect: Rect,
        view: &View,
        panning: bool,
    ) {
        let ppp = f64::from(ui.ctx().pixels_per_point());
        // Preferences ▸ Shift select off: a click on something adds it to the selection
        // without Shift (a click on nothing still clears it: `real_shift`).
        let real_shift = ui.input(|i| i.modifiers.shift);
        let shift = real_shift || !crate::prefs::behavior().shift_select;
        let at = |p: egui::Pos2| {
            (
                f64::from(p.x - rect.left()) * ppp,
                f64::from(p.y - rect.top()) * ppp,
            )
        };
        let timeline = s.current().timeline.clone();
        let frame = s.current().frame;
        if panning || s.playing {
            return;
        }
        let unplace = crate::session::invert(s.place());
        let to_stage = |p: egui::Pos2| {
            let (x, y) = at(p);
            crate::session::apply(
                unplace,
                (view.origin.0 + x / view.zoom, view.origin.1 + y / view.zoom),
            )
        };
        // The slack for clicking strokes: Preferences ▸ Click accuracy.
        let reach = ide_geom::select::reach(crate::prefs::behavior().click_reach(), s.local_zoom());
        // A motion tween's path: bent, or selected on its own, where nothing is over it.
        let hit_path =
            drag_origin(resp).and_then(|p| s.renderer.hit(&timeline, frame, view, at(p)));
        if self.shape_hint_drag(s, resp, to_stage) {
            return;
        }
        if self.motion_path_drag(ui, s, resp, to_stage, hit_path) {
            return;
        }
        // A selected primitive's handles: drag to change its corners, angles or inner radius.
        // The handle is the one under the press: egui starts a drag only once the pointer
        // has moved past its threshold, by when a quick drag has left the handle's reach.
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = drag_origin(resp)
            && let Some((er, handles)) = primitive_handles(s)
        {
            let q = to_stage(p);
            let near = 6.0 / s.local_zoom().max(1e-9);
            if let Some((h, _)) = handles
                .iter()
                .filter(|(_, at)| (at.0 - q.0).hypot(at.1 - q.1) <= near)
                .min_by(|a, b| {
                    let d = |at: (f64, f64)| (at.0 - q.0).hypot(at.1 - q.1);
                    d(a.1).total_cmp(&d(b.1))
                })
            {
                self.prim_drag = Some((er, *h, q));
                return;
            }
        }
        if let Some((er, h, mut at)) = self.prim_drag {
            if resp.dragged_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                at = to_stage(p);
                self.prim_drag = Some((er, h, at));
            }
            if resp.drag_stopped() {
                self.prim_drag = None;
                if let Some(opts) = primitive_drag_options(s, er, h, at)
                    && let Err(e) = s.set_primitive_options(er, &opts)
                {
                    eprintln!("primitive: {e}");
                }
            }
            return;
        }
        // Where a drag began: the press, not where the pointer had moved to by the time the
        // drag was recognised (else a drag from empty space grabs what it passes over).
        let press = resp.ctx.input(|i| i.pointer.press_origin());
        // A marquee (a drag that began on nothing): elements it touches are selected, and the parts
        // of merge shapes inside it, as in legacy 5.5.
        if let Some((a, _)) = self.marquee {
            if let Some(p) = resp.interact_pointer_pos() {
                self.marquee = Some((a, p));
            }
            if resp.drag_stopped() {
                if let Some((a, b)) = self.marquee.take() {
                    self.marquee_select(s, a, b, &at, &to_stage, view, real_shift);
                }
            } else {
                ui.ctx().request_repaint();
            }
            return;
        }
        // A line or outline of a merge shape dragged where it isn't selected: reshaped, as legacy
        // 5.5 does: an end or corner moves, a point bends its edge; Option (Alt) pulls out a new
        // corner there.
        if let Some(mut r) = self.reshape {
            if let Some(p) = resp.interact_pointer_pos() {
                r.to = to_stage(p);
                // An end or corner snaps, a bent side doesn't.
                if let Some(c) = r.corner {
                    let by = (r.to.0 - r.from.0, r.to.1 - r.from.1);
                    let at = self.snap(s, (c.0 + by.0, c.1 + by.1));
                    r.to = (r.from.0 + at.0 - c.0, r.from.1 + at.1 - c.1);
                }
                self.reshape = Some(r);
            }
            if resp.drag_stopped() {
                self.reshape = None;
                self.snapper = None;
                self.snapped = None;
                if let Err(e) = s.reshape_drag(r.er, r.grab, r.from, r.to, r.new_corner) {
                    log::warn!("reshape: {e}");
                }
            } else {
                ui.ctx().request_repaint();
            }
            return;
        }
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = press
            && let Some(er) = s.renderer.hit(&timeline, frame, view, at(p))
            && !s.selection.contains(&er)
            && !s.part_contains(to_stage(p), reach)
            && let Some(grab) = s.reshape_grab(er, to_stage(p), reach)
        {
            let q = to_stage(p);
            let new_corner = ui.input(|i| i.modifiers.alt);
            let path = s.path(er);
            let corner = match grab {
                ide_geom::select::Grab::Corner(v) if !new_corner => {
                    self.snapper = Some(s.points_snapper(&path, &[v]));
                    self.snapped = None;
                    ide_command::shape_map(&s.doc, &path).map(|(_, m)| self::to_stage(m, v.f()))
                }
                _ => None,
            };
            self.reshape = Some(Reshape {
                er,
                grab,
                corner,
                from: q,
                to: resp.interact_pointer_pos().map_or(q, to_stage),
                new_corner,
            });
            return;
        }
        // Parts of merge shapes: pick, drag (cut and drop), double-click.
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = press
            && let Some(er) = s.renderer.hit(&timeline, frame, view, at(p))
            && ide_command::is_merge_shape(&s.doc, &s.path(er))
        {
            // Dragging the selection moves it; dragging elsewhere picks there first.
            let keep = s.part_contains(to_stage(p), reach);
            // Shift held from the press is a Shift-click: nothing moves.
            if real_shift && keep && s.pick_part(er, to_stage(p), reach, false, true) {
                return;
            }
            if keep || s.pick_part(er, to_stage(p), reach, false, false) {
                self.start_part_drag(s, to_stage(p));
                return;
            }
        }
        if self.drag_part(s, resp) {
            return;
        }
        if (resp.clicked() || resp.double_clicked())
            && let Some(p) = resp.interact_pointer_pos()
            && let Some(er) = s.renderer.hit(&timeline, frame, view, at(p))
            && ide_command::is_merge_shape(&s.doc, &s.path(er))
            && s.pick_part(er, to_stage(p), reach, resp.double_clicked(), shift)
        {
            return;
        }
        // A drag on an armature's instance poses the armature; with Shift one joint turns alone;
        // with Command the instance moves the ordinary way, its joint along.
        if let Some((er, grab, node, single)) = self.ik_drag.clone() {
            if resp.dragged_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
                && let Err(e) = s.ik_drag(er, grab, node.as_deref(), to_stage(p), single)
            {
                log::warn!("pose drag: {e}");
            }
            if resp.drag_stopped() {
                self.ik_drag = None;
            }
            return;
        }
        let command = ui.input(|i| i.modifiers.command);
        if resp.drag_started_by(egui::PointerButton::Primary)
            && !command
            && let Some(p) = press
            && let Some(er) = s.renderer.hit(&timeline, frame, view, at(p))
            && let Some((grab, node)) = s.ik_grab(er, to_stage(p))
        {
            s.selected_bone = None;
            s.selection = vec![er];
            self.ik_drag = Some((er, grab, node, real_shift));
            return;
        }
        // Pressed out of its bones' reach, an armature's shape is selected but doesn't move.
        if resp.drag_started_by(egui::PointerButton::Primary)
            && !command
            && let Some(p) = press
            && let Some(er) = s.renderer.hit(&timeline, frame, view, at(p))
            && s.is_bent_shape(er)
        {
            s.selected_bone = None;
            s.selection = vec![er];
            return;
        }
        // A shown armature's bone under a click selects it (bones show once one of the
        // armature's instances or bones is selected).
        if (resp.clicked() || resp.drag_started_by(egui::PointerButton::Primary))
            && let Some(p) = press.or_else(|| resp.interact_pointer_pos())
        {
            let reach = 4.0 / s.local_zoom().max(1e-6);
            if let Some(b) = bone_at(s, to_stage(p), reach) {
                s.selected_bone = Some(b);
                s.selection.clear();
                return;
            }
            s.selected_bone = None;
        }
        // A click or drag elsewhere drops the selected part, unless Shift adds to the
        // selection or the drag grabs a selected element (moving the mixed selection).
        let grabs_selected = press
            .and_then(|p| s.renderer.hit(&timeline, frame, view, at(p)))
            .is_some_and(|er| s.selection.contains(&er));
        if (resp.clicked() && !real_shift)
            || (resp.drag_started() && !real_shift && !grabs_selected)
        {
            s.parts.clear();
        }
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = press
        {
            let hit = s.renderer.hit(&timeline, frame, view, at(p));
            match hit {
                Some(er) if s.selection.contains(&er) => {}
                Some(er) => {
                    if !shift {
                        s.selection.clear();
                    }
                    s.selection.push(er);
                }
                None => {
                    if !real_shift {
                        s.selection.clear();
                    }
                    self.marquee = Some((p, resp.interact_pointer_pos().unwrap_or(p)));
                    return;
                }
            }
            if !s.selection.is_empty() {
                self.drag = Some((0.0, 0.0));
                // The grabbed point snaps; the others stay put among the moved ones.
                let moving: Vec<_> = s.selection.iter().map(|er| s.path(*er)).collect();
                self.snapper = Some(s.snapper(&moving));
                self.aligner = s.snap_align(&moving).zip(s.selection_bounds());
                self.grab = (to_stage(p), (0.0, 0.0));
            }
        }
        if self.drag.is_some() && resp.dragged_by(egui::PointerButton::Primary) {
            let delta = resp.drag_delta();
            let (dx, dy) = s.local_delta(delta.x, delta.y);
            let (g, mut moved) = self.grab;
            moved = (moved.0 + dx, moved.1 + dy);
            self.grab = (g, moved);
            // Shift: along 0°, 45° or 90° (on the diagonal both by the larger amount), as legacy
            // 5.5.
            let moved = if shift { constrain_45(moved) } else { moved };
            let to = self.snap(s, (g.0 + moved.0, g.1 + moved.1));
            let mut d = (to.0 - g.0, to.1 - g.1);
            // Snap Align when the point didn't snap to an object.
            self.align_guides.clear();
            if self.snapped.is_none()
                && let Some((al, b)) = &self.aligner
            {
                let moved_box = [b[0] + d.0, b[1] + d.1, b[2] + d.0, b[3] + d.1];
                let (shift, guides) = al.align(moved_box, s.align_reach());
                d = (d.0 + shift.0, d.1 + shift.1);
                self.align_guides = guides;
            }
            self.drag = Some(d);
        }
        if resp.drag_stopped() {
            self.snapper = None;
            self.snapped = None;
            self.aligner = None;
            self.align_guides.clear();
        }
        if resp.drag_stopped()
            && let Some((dx, dy)) = self.drag.take()
        {
            if let Some(p) = ui.ctx().pointer_latest_pos()
                && crate::library::over_list(ui.ctx(), p)
            {
                self.to_library = true;
                return;
            }
            // Moves land on whole twips. Option (Alt) moves a copy.
            let tw = |v: f64| (v * 20.0).round() / 20.0;
            if ui.input(|i| i.modifiers.alt) {
                if let Err(e) = s.copy_selection_by(tw(dx), tw(dy)) {
                    log::warn!("copy drag: {e}");
                }
            } else {
                s.move_selection(tw(dx), tw(dy));
            }
        }
        // Double-click: an instance is edited in place; empty space while editing in place
        // goes back up a level.
        if resp.double_clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            match s.renderer.hit(&timeline, frame, view, at(p)) {
                Some(er) if s.edit_in_place(er) => return,
                // A group: group-editing mode, what was double-clicked in it selected.
                Some(er) if s.enter_group(er) => {
                    if let Some(inner) = s.renderer.hit(&timeline, frame, view, at(p)) {
                        let merge = ide_command::is_merge_shape(&s.doc, &s.path(inner));
                        if !(merge && s.pick_part(inner, to_stage(p), reach, false, false)) {
                            s.selection = vec![inner];
                        }
                    }
                    return;
                }
                // A drawing object (a primitive asks first): its edit mode, what was double-clicked
                // in it selected.
                Some(er) if s.enter_drawing(er) => {
                    if s.current().group.is_some()
                        && let Some(inner) = s.renderer.hit(&timeline, frame, view, at(p))
                        && !s.pick_part(inner, to_stage(p), reach, false, false)
                    {
                        s.selection = vec![inner];
                    }
                    return;
                }
                // Empty space: out of a group, else up a level while editing in place.
                None if s.exit_group() => return,
                None if s.in_place().is_some() => {
                    s.exit_to(s.path.len() - 2);
                    return;
                }
                _ => {}
            }
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            match s.renderer.hit(&timeline, frame, view, at(p)) {
                Some(er) if shift => {
                    if let Some(i) = s.selection.iter().position(|&x| x == er) {
                        s.selection.remove(i);
                    } else {
                        s.selection.push(er);
                    }
                }
                Some(er) => s.selection = vec![er],
                None if !shift => s.selection.clear(),
                None => {}
            }
        }
    }
}

impl StageView {
    /// The Rectangle / Oval Settings dialog, while open; OK draws the shape there.
    fn shape_dialog_window(&mut self, ui: &egui::Ui, s: &mut Session) {
        let Some(mut d) = self.shape_dialog.take() else {
            return;
        };
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(if d.oval {
            "Oval Settings"
        } else {
            "Rectangle Settings"
        })
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show_modal(ui.ctx(), |ui| {
            egui::Grid::new("shape-settings").show(ui, |ui| {
                ui.label("Width:");
                ui.add(
                    egui::DragValue::new(&mut d.width)
                        .range(0.05..=8192.0)
                        .suffix(" px"),
                );
                ui.end_row();
                ui.label("Height:");
                ui.add(
                    egui::DragValue::new(&mut d.height)
                        .range(0.05..=8192.0)
                        .suffix(" px"),
                );
                ui.end_row();
                if !d.oval {
                    ui.label("Corner radius:");
                    ui.add(
                        egui::DragValue::new(&mut d.radius)
                            .range(-100.0..=999.0)
                            .suffix(" px"),
                    );
                    ui.end_row();
                }
            });
            ui.checkbox(&mut d.center, "Draw from center");
            ui.horizontal(|ui| {
                ok = ui.button("OK").ok_clicked();
                cancel = ui.button("Cancel").cancel_clicked();
            });
        });
        if ok {
            self.shape_dialog_ok(s, &d);
        } else if open && !cancel {
            self.shape_dialog = Some(d);
        }
    }

    /// The Rectangle / Oval Settings dialog's OK: the shape (or primitive) of its size at the
    /// click, centred on it with "Draw from center".
    fn shape_dialog_ok(&mut self, s: &mut Session, d: &ShapeDialog) {
        {
            self.shape_dialog_last = Some((d.width, d.height, d.center));
            let (x, y) = if d.center {
                (d.at.0 - d.width / 2.0, d.at.1 - d.height / 2.0)
            } else {
                d.at
            };
            if d.primitive {
                // A primitive of that box, the dialog's corner radius on all four corners;
                // the tool's own settings are kept.
                let keep = s.primitive;
                if !d.oval {
                    s.primitive.radii = [d.radius; 4];
                    s.primitive.lock = true;
                }
                if let Err(e) = s.add_primitive(d.oval, (x, y), (x + d.width, y + d.height)) {
                    eprintln!("primitive: {e}");
                }
                s.primitive = keep;
                return;
            }
            let mut opts = s.shape_options;
            if !d.oval {
                opts.radii = [d.radius; 4];
            }
            let tool = if d.oval {
                crate::session::Tool::Oval
            } else {
                crate::session::Tool::Rectangle
            };
            if let Some(m) = drawn_shape(
                tool,
                (x, y),
                (x + d.width, y + d.height),
                false,
                false,
                (0, None),
                &opts,
            ) {
                let label = if d.oval { "Oval" } else { "Rectangle" };
                match s.draw_shape(label, &m) {
                    Ok(()) => {
                        if let Some(js) = draw_jsfl(s, &m) {
                            s.record_jsfl(js);
                        }
                    }
                    Err(e) => eprintln!("{label}: {e}"),
                }
            }
        }
    }

    /// A finished marquee from `a` to `b` (screen): the elements whose bounds it touches are
    /// selected, and the parts of the frame's merge shape inside it (added with Shift).
    #[allow(clippy::too_many_arguments)]
    fn marquee_select(
        &mut self,
        s: &mut Session,
        a: egui::Pos2,
        b: egui::Pos2,
        at: &dyn Fn(egui::Pos2) -> (f64, f64),
        to_stage: &dyn Fn(egui::Pos2) -> (f64, f64),
        view: &View,
        shift: bool,
    ) {
        let timeline = s.current().timeline.clone();
        let frame = s.edit_at();
        let (p, q) = (at(a), at(b));
        let (x0, y0, x1, y1) = (p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1));
        let mut got = Vec::new();
        let all = s.stage_elements();
        for &er in &all {
            if ide_command::is_merge_shape(&s.doc, &s.path(er)) {
                continue;
            }
            // Preferences ▸ Contact-sensitive Selection and Lasso tools: what the marquee touches
            // (on, legacy 5.5's default), else only what it encloses.
            let contact = crate::prefs::behavior().contact_sensitive;
            if let Some((ex0, ey0, ex1, ey1)) = s.renderer.element_rect(&timeline, frame, er, view)
                && if contact {
                    ex0 <= x1 && ex1 >= x0 && ey0 <= y1 && ey1 >= y0
                } else {
                    ex0 >= x0 && ex1 <= x1 && ey0 >= y0 && ey1 <= y1
                }
            {
                got.push(er);
            }
        }
        if !shift {
            s.selection.clear();
            s.parts.clear();
        }
        for er in got {
            if !s.selection.contains(&er) {
                s.selection.push(er);
            }
        }
        // And the parts of merge shapes inside it, on every layer it crosses, beside them
        // (a mixed selection; Shift was dealt with above, so this adds).
        let (c0, c1) = (to_stage(a), to_stage(b));
        let corners = [c0, (c1.0, c0.1), c1, (c0.0, c1.1), c0];
        let mut frames: Vec<ide_command::FramePath> = Vec::new();
        for er in all {
            let f = s.frame_of(er);
            if ide_command::is_merge_shape(&s.doc, &s.path(er)) && !frames.contains(&f) {
                frames.push(f);
            }
        }
        for f in frames {
            s.lasso_on(f, &corners, true);
        }
    }
}

/// A Distort drag: the box's corners when it started, the handle, start and current point.
type DistortDrag = ([(f64, f64); 4], usize, (f64, f64), (f64, f64));

/// An envelope being edited: the shape as it was when it got the envelope (each drag warps
/// that again, so bends don't pile up rounding), its box and the envelope now (the edited
/// timeline's pixels). Dropped when the selection or the document changes otherwise.
struct EnvelopeEdit {
    /// The shape enveloped, or `None` for a selected part of a frame's shape (`part`).
    er: Option<ide_render::ElementRef>,
    /// For a part: its frame, that frame's shape map when the envelope was put on, and the
    /// part (each drag cuts it out of that map again).
    part: Option<(
        ide_command::FramePath,
        ide_geom::Map,
        ide_geom::select::Part,
    )>,
    /// The shape the document should hold: the original, or the last warp written. Anything
    /// else (an undo, another edit) starts a new envelope.
    holds: ide_model::Shape,
    original: ide_model::Shape,
    b: (f64, f64, f64, f64),
    env: ide_geom::ops::Envelope,
    /// A handle being dragged (see `ide_geom::ops::envelope_handles`): where it started and
    /// where the pointer is.
    drag: Option<HandleDrag>,
}

/// A handle's drag: its index, where it started and where the pointer is.
type HandleDrag = (usize, (f64, f64), (f64, f64));

impl EnvelopeEdit {
    /// The envelope as it is drawn: with the drag in progress.
    fn shown(&self) -> ide_geom::ops::Envelope {
        match self.drag {
            Some((h, a, b)) => ide_geom::ops::envelope_move(&self.env, h, (b.0 - a.0, b.1 - a.1)),
            None => self.env,
        }
    }
}

/// Six screen pixels in stage pixels.
fn near_px(ppp: f64, zoom: f64) -> f64 {
    6.0 * ppp / zoom
}

/// Where Option-← (`back`) or Option-→ takes the caret at `at` in `chars`: past the spaces
/// and punctuation, then to the far end of the word.
fn word_stop(chars: &[char], at: usize, back: bool) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
    let mut i = at.min(chars.len());
    if back {
        while i > 0 && !word(chars[i - 1]) {
            i -= 1;
        }
        while i > 0 && word(chars[i - 1]) {
            i -= 1;
        }
    } else {
        while i < chars.len() && !word(chars[i]) {
            i += 1;
        }
        while i < chars.len() && word(chars[i]) {
            i += 1;
        }
    }
    i
}

/// The corners a Distort drag gives: handle `h` (corners even, sides odd, clockwise from
/// the top left) moved by `d`; a side moves both its corners.
fn distorted(c: [(f64, f64); 4], h: usize, d: (f64, f64), taper: bool) -> [(f64, f64); 4] {
    let mut c = c;
    // Shift on a corner: a taper along the side the drag runs along, the neighbour on that side
    // moving the opposite way.
    if taper && h.is_multiple_of(2) {
        let k = h / 2;
        if d.0.abs() >= d.1.abs() {
            c[k].0 += d.0;
            c[k ^ 1].0 -= d.0;
        } else {
            c[k].1 += d.1;
            c[3 - k].1 -= d.1;
        }
        return c;
    }
    let mv = |p: &mut (f64, f64)| {
        p.0 += d.0;
        p.1 += d.1;
    };
    if h.is_multiple_of(2) {
        mv(&mut c[h / 2]);
    } else {
        mv(&mut c[h / 2]);
        mv(&mut c[(h / 2 + 1) % 4]);
    }
    c
}

/// The selected element's transformation point on the stage (Free Transform's circle).
/// Free Transform's transformation point on the stage: the element's own, or the shared
/// one of several selected things (`None` for a part: its box's centre).
fn ft_pivot(s: &Session, er: Option<ide_render::ElementRef>) -> Option<(f64, f64)> {
    match er {
        Some(er) => selected_pivot(s, er),
        None => s
            .many_box()
            .map(|b| crate::session::apply(s.place(), b.pivot)),
    }
}

fn selected_pivot(s: &Session, er: ide_render::ElementRef) -> Option<(f64, f64)> {
    let p = ide_command::transform::free_pivot_at(&s.doc, &s.path(er), s.edit_at())?;
    Some(crate::session::apply(s.place(), p))
}

/// The registration cross legacy 5.5 draws on a selected symbol instance: arms 4 pixels long, a
/// 1-pixel black line with a 1-pixel white edge, centred on a pixel.
fn registration_cross(painter: &egui::Painter, at: egui::Pos2, ppp: f32) {
    let px = 1.0 / ppp;
    // On a pixel's centre, so the 1-pixel lines are crisp.
    let snap = |v: f32| ((v * ppp).floor() + 0.5) / ppp;
    let c = egui::pos2(snap(at.x), snap(at.y));
    let arm = 4.0 * px;
    for (w, colour) in [(3.0 * px, Color32::WHITE), (px, Color32::BLACK)] {
        let ext = if colour == Color32::WHITE { px } else { 0.0 };
        let stroke = egui::Stroke::new(w, colour);
        painter.line_segment(
            [c - Vec2::new(arm + ext, 0.0), c + Vec2::new(arm + ext, 0.0)],
            stroke,
        );
        painter.line_segment(
            [c - Vec2::new(0.0, arm + ext), c + Vec2::new(0.0, arm + ext)],
            stroke,
        );
    }
}

/// A selected element's highlight colour (Preferences ▸ General ▸ Highlight color): its layer's
/// outline colour with Use layer color, else the colour for its kind (legacy 5.5's defaults).
fn highlight_color(
    s: &Session,
    er: ide_render::ElementRef,
    e: Option<&ide_model::PageElement>,
) -> Color32 {
    use ide_model::PageElement as E;
    let b = crate::prefs::behavior();
    if b.layer_highlight {
        let path = s.path(er);
        if let Some(l) = s
            .doc
            .timeline(&path.timeline)
            .and_then(|t| t.layers.as_ref()?.iter().nth(path.layer))
        {
            return crate::timeline::outline_color(l);
        }
    }
    let k = match e {
        Some(E::Shape(s)) if s.is_drawing_object == Some(true) => 0,
        Some(E::Primitive(_)) => 1,
        Some(E::Group(_)) => 2,
        Some(E::SymbolInstance(_)) => 3,
        // Other elements: text, bitmaps, shapes.
        _ => 4,
    };
    let [r, g, b] = b.highlight[k];
    Color32::from_rgb(r, g, b)
}

/// Where a drag began: the press. egui recognises a drag only once the pointer has moved
/// past its threshold, by when it may have left a small handle's reach (or a drawn shape
/// would start a few pixels from where the button went down).
fn drag_origin(resp: &egui::Response) -> Option<egui::Pos2> {
    resp.ctx
        .input(|i| i.pointer.press_origin())
        .or_else(|| resp.interact_pointer_pos())
}

/// A primitive's handles and where they are.
type Handles = Vec<(ide_command::primitive::Handle, (f64, f64))>;

/// The selected primitive (when it is the only selection) and its handles, in the edited
/// timeline's pixels.
fn primitive_handles(s: &Session) -> Option<(ide_render::ElementRef, Handles)> {
    let [er] = s.selection[..] else {
        return None;
    };
    let Some(ide_model::PageElement::Primitive(p)) = ide_command::element(&s.doc, &s.path(er))
    else {
        return None;
    };
    let m = ide_command::element_matrix(&ide_model::PageElement::Primitive(p.clone()))
        .unwrap_or(ide_render::IDENTITY);
    let hs = ide_command::primitive::handles(p)
        .into_iter()
        .map(|(h, q)| (h, crate::session::apply(m, q)))
        .collect();
    Some((er, hs))
}

/// The options a primitive's handle drag ends with (`at`: the edited timeline's pixels).
/// Lines through points (the edited timeline's pixels).
type Polylines = Vec<Vec<(f64, f64)>>;

/// A handle drag's preview: the primitive's handles and outline (polylines) as the drag
/// would leave them, in the edited timeline's pixels.
fn primitive_drag_preview(
    s: &Session,
    er: ide_render::ElementRef,
    h: ide_command::primitive::Handle,
    at: (f64, f64),
) -> Option<(Handles, Polylines)> {
    let Some(ide_model::PageElement::Primitive(p)) = ide_command::element(&s.doc, &s.path(er))
    else {
        return None;
    };
    let mut q = p.clone();
    primitive_drag_options(s, er, h, at)?.apply(&mut q);
    let m = ide_command::element_matrix(&ide_model::PageElement::Primitive(q.clone()))
        .unwrap_or(ide_render::IDENTITY);
    let hs = ide_command::primitive::handles(&q)
        .into_iter()
        .map(|(h, p)| (h, crate::session::apply(m, p)))
        .collect();
    // Outline points are in 1/256 twip.
    let px = |p: ide_geom::Pt| {
        let (x, y) = p.f();
        crate::session::apply(m, (x / 5120.0, y / 5120.0))
    };
    let lines = ide_geom::primitive::outline(&q)
        .contours
        .iter()
        .map(|c| {
            let mut l = Vec::new();
            for g in c {
                if l.is_empty() {
                    l.push(px(g.from));
                }
                match g.ctrl {
                    Some(k) => {
                        let (a, k, b) = (px(g.from), px(k), px(g.to));
                        for i in 1..=8 {
                            let t = f64::from(i) / 8.0;
                            let u = 1.0 - t;
                            l.push((
                                u * u * a.0 + 2.0 * u * t * k.0 + t * t * b.0,
                                u * u * a.1 + 2.0 * u * t * k.1 + t * t * b.1,
                            ));
                        }
                    }
                    None => l.push(px(g.to)),
                }
            }
            l
        })
        .collect();
    Some((hs, lines))
}

fn primitive_drag_options(
    s: &Session,
    er: ide_render::ElementRef,
    h: ide_command::primitive::Handle,
    at: (f64, f64),
) -> Option<ide_command::primitive::Options> {
    let Some(ide_model::PageElement::Primitive(p)) = ide_command::element(&s.doc, &s.path(er))
    else {
        return None;
    };
    let m = ide_command::element_matrix(&ide_model::PageElement::Primitive(p.clone()))
        .unwrap_or(ide_render::IDENTITY);
    let local = crate::session::apply(crate::session::invert(m), at);
    Some(ide_command::primitive::drag(p, h, local))
}

/// A bone being dragged out: the element it starts from (an instance, a shape, or a
/// shape armature's instance), where it starts and where it is (the edited timeline's
/// pixels), the pointer (screen), and the joint it starts from (a node's name).
type BoneDrag = (
    ide_render::ElementRef,
    (f64, f64),
    (f64, f64),
    egui::Pos2,
    Option<String>,
);

/// The edited timeline's armatures at the current frame: each armature layer, its joints
/// and its colour.
/// The armatures shown at the current frame: layer, joints, colour, Style and the joints'
/// pins and translation ranges.
type Shown = (
    usize,
    Vec<ide_command::ik::Joint>,
    Color32,
    String,
    Vec<ide_command::ik::JointMark>,
);

fn armatures(s: &Session) -> Vec<Shown> {
    // Edit Multiple Frames shows no bones.
    if s.onion.multiple && !s.playing {
        return Vec::new();
    }
    let frame = s.current().frame;
    let Some(layers) = s.timeline().and_then(|t| t.layers.as_ref()) else {
        return Vec::new();
    };
    layers
        .iter()
        .enumerate()
        .filter(|(_, l)| ide_command::ik::is_armature(l))
        .filter_map(|(li, l)| {
            let f = l.frames.as_ref()?.iter().find(|f| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            })?;
            let offset = frame - f.index.unwrap_or(0);
            let joints = ide_command::ik::joints(f, offset);
            let marks = ide_command::ik::joint_marks(f, offset);
            let c = l
                .color
                .as_deref()
                .map_or(Color32::from_rgb(0x99, 0x33, 0xCC), hex_color);
            // Its Style: Solid unless the tree says (`displayStyle`).
            let style = ide_command::ik::tree(f)
                .and_then(|t| t.attr("displayStyle"))
                .unwrap_or("solid")
                .to_owned();
            Some((li, joints, c, style, marks))
        })
        .collect()
}

/// Whether armature layer `layer`'s bones are shown: the Bone tool is chosen, or one of its
/// instances or bones is selected.
fn bones_shown(s: &Session, layer: usize) -> bool {
    matches!(
        s.tool,
        crate::session::Tool::Bone | crate::session::Tool::Bind
    ) || s.selection.iter().any(|er| er.layer == layer)
        || s.selected_bone.as_ref().is_some_and(|b| b.0 == layer)
}

/// The shown bone within `reach` of `q` (the edited timeline's pixels): its layer,
/// keyframe and tail node.
fn bone_at(s: &Session, q: (f64, f64), reach: f64) -> Option<(usize, usize, String)> {
    let joints = armature_joints(s);
    let mut best: Option<(f64, (usize, usize, String))> = None;
    for (er, j, li) in &joints {
        if !bones_shown(s, *li) {
            continue;
        }
        let Some(p) = j.parent else {
            continue;
        };
        // The parent among this layer's joints (they are listed layer by layer).
        let mine: Vec<&ide_command::ik::Joint> = joints
            .iter()
            .filter(|(_, _, l)| l == li)
            .map(|(_, j, _)| j)
            .collect();
        let Some(h) = mine.get(p) else {
            continue;
        };
        let (a, b) = (h.at, j.at);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (q.0 - a.0 - t * dx).hypot(q.1 - a.1 - t * dy);
        if d <= reach && best.as_ref().is_none_or(|(e, _)| d < *e) {
            best = Some((d, (*li, er.keyframe, j.node.clone())));
        }
    }
    best.map(|(_, b)| b)
}

/// Every joint of the current frame's armatures, with its instance.
fn armature_joints(s: &Session) -> Vec<(ide_render::ElementRef, ide_command::ik::Joint, usize)> {
    if s.onion.multiple && !s.playing {
        return Vec::new();
    }
    let frame = s.current().frame;
    let mut out = Vec::new();
    let Some(layers) = s.timeline().and_then(|t| t.layers.as_ref()) else {
        return out;
    };
    for (li, l) in layers.iter().enumerate() {
        if !ide_command::ik::is_armature(l) {
            continue;
        }
        let Some((ki, f)) = l.frames.as_ref().and_then(|fs| {
            fs.iter().enumerate().find(|(_, f)| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            })
        }) else {
            continue;
        };
        for j in ide_command::ik::joints(f, frame - f.index.unwrap_or(0)) {
            let er = ide_render::ElementRef {
                layer: li,
                keyframe: ki,
                element: j.element,
            };
            out.push((er, j, li));
        }
    }
    out
}

/// The bounds (left, top, right, bottom) of points.
fn points_box(points: impl IntoIterator<Item = (f64, f64)>) -> [f64; 4] {
    points
        .into_iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (x, y)| {
            [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
        })
}

/// The rulers' width in screen points.
const RULER: f32 = 16.0;

/// `#RRGGBB` as a colour.
fn hex_color(hex: &str) -> Color32 {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn fl_rgba(c: Color32) -> ide_render::Rgba {
    ide_render::Rgba::new(c.r(), c.g(), c.b(), 255)
}

/// The JSFL a Line, Rectangle or Oval tool drawing corresponds to (with the Object Drawing
/// mode; the toolbar's colours are the script's own), for History ▸ Save As Command.
fn draw_jsfl(s: &Session, m: &ide_geom::Map) -> Option<String> {
    use crate::jsfl::n;
    use crate::session::Tool;
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let pt = |p: ide_geom::Pt| (p.x as f64 / k, p.y as f64 / k);
    let mode = format!("fl.objectDrawingMode = {};\n", s.object_drawing);
    let doc = "fl.getDocumentDOM()";
    if s.tool == Tool::Line {
        let e = m.edges.first()?;
        let (a, b) = (pt(e.seg.from), pt(e.seg.to));
        return Some(format!(
            "{mode}{doc}.addNewLine({{x: {}, y: {}}}, {{x: {}, y: {}}});",
            n(a.0),
            n(a.1),
            n(b.0),
            n(b.1)
        ));
    }
    let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for e in &m.edges {
        for p in [e.seg.from, e.seg.to] {
            let (x, y) = pt(p);
            (l, t, r, b) = (l.min(x), t.min(y), r.max(x), b.max(y));
        }
    }
    let rect = format!(
        "{{left: {}, top: {}, right: {}, bottom: {}}}",
        n(l),
        n(t),
        n(r),
        n(b)
    );
    let (no_fill, no_stroke) = (s.fill.is_none(), s.stroke.is_none());
    match s.tool {
        Tool::Rectangle => Some(format!(
            "{mode}{doc}.addNewRectangle({rect}, {}, {no_fill}, {no_stroke});",
            n(s.shape_options.radii[0])
        )),
        Tool::Oval => Some(format!(
            "{mode}{doc}.addNewOval({rect}, {no_fill}, {no_stroke});"
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests;

/// What of type `T` was dropped on `resp` this frame. (egui's `dnd_release_payload` takes the
/// payload away whatever its type, so asking for the wrong one first lost a Library drag.)
fn dropped<T: Send + Sync + 'static>(resp: &egui::Response) -> Option<std::sync::Arc<T>> {
    resp.dnd_hover_payload::<T>()?;
    resp.dnd_release_payload::<T>()
}

#[cfg(test)]
mod drag_modifier_tests;

/// The edited timeline's shape armatures at the current frame: layer, keyframe, joints,
/// outline points (the timeline's pixels) and each point's bones.
type ShapeArmature = (
    usize,
    usize,
    Vec<ide_command::ik::Joint>,
    Vec<(f64, f64)>,
    Vec<Vec<usize>>,
);

fn shape_armatures(s: &Session) -> Vec<ShapeArmature> {
    if s.onion.multiple && !s.playing {
        return Vec::new();
    }
    let frame = s.current().frame;
    let Some(layers) = s.timeline().and_then(|t| t.layers.as_ref()) else {
        return Vec::new();
    };
    layers
        .iter()
        .enumerate()
        .filter(|(_, l)| ide_command::ik::is_armature(l))
        .filter_map(|(li, l)| {
            let (ki, f) = l.frames.as_ref()?.iter().enumerate().find(|(_, f)| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            })?;
            if !ide_command::ik::is_shape(f) {
                return None;
            }
            let offset = frame - f.index.unwrap_or(0);
            Some((
                li,
                ki,
                ide_command::ik::joints(f, offset),
                ide_command::ik_shape::anchors_at(f, offset),
                ide_command::ik_shape::anchor_bones(f),
            ))
        })
        .collect()
}

/// What the Bind tool finds at `q` (the edited timeline's pixels) within `reach`: an
/// outline point before a bone; with the shape armature's layer and keyframe.
fn bind_hit(
    s: &Session,
    q: (f64, f64),
    reach: f64,
) -> Option<(usize, usize, crate::session::BindSel)> {
    use crate::session::BindSel;
    let arms = shape_armatures(s);
    let d = |a: (f64, f64)| (a.0 - q.0).hypot(a.1 - q.1);
    let point = arms
        .iter()
        .flat_map(|(l, k, _, anchors, _)| {
            anchors
                .iter()
                .enumerate()
                .map(move |(i, a)| (d(*a), (*l, *k, BindSel::Points(vec![i]))))
        })
        .filter(|x| x.0 <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, h)) = point {
        return Some(h);
    }
    let seg = |a: (f64, f64), b: (f64, f64)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx * dx + dy * dy;
        let t = if l < 1e-12 {
            0.0
        } else {
            (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / l).clamp(0.0, 1.0)
        };
        (a.0 + dx * t - q.0).hypot(a.1 + dy * t - q.1)
    };
    arms.iter()
        .flat_map(|(l, k, joints, _, _)| {
            joints.iter().enumerate().filter_map(move |(b, j)| {
                let h = joints.get(j.parent?)?;
                Some((seg(h.at, j.at), (*l, *k, BindSel::Bone(b))))
            })
        })
        .filter(|x| x.0 <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}
