//! View ▸ Snapping: where a pointer position snaps while drawing or dragging, as legacy 5.5 does it
//! (at Normal accuracy).
//!
//! What legacy 5.5 does:
//! - Snap to Objects: a point within 10 screen pixels of another element's vertex snaps to
//!   it (9 px snapped, 11 px did not), else onto its outline within the same distance (a
//!   point beside the middle of an edge lands on the edge).
//! - Snap to Grid: each axis on its own snaps to the nearest grid line within 10 screen
//!   pixels (9 snapped, 10 did not, on a 40-pixel grid); halfway between two lines goes to
//!   the lower one.
//! - Snap to Guides: each axis on its own snaps to a ruler guide within the same 10 pixels
//!   (3, 7 and 9 px snapped, 11 did not); a guide wins over the grid.
//! - Snap to Pixels puts the point on whole pixels.
//!
//! - The Rectangle tool, with Snap to Objects on, pulls a drag whose corner is within the
//!   same 10 screen pixels of the diagonal onto it (a 60 × 55 drag draws a 57.5 square;
//!   60 × 46 a 53 square, 60 × 45 stays): [`pull_square`].
//! - Snap Align (at its defaults): an object dragged with its edges
//!   within 4 screen pixels of another object's edge (left or right to left or right; top or
//!   bottom to top or bottom; anywhere on the frame) or of the stage's edges lands on it,
//!   and a dashed guide shows along the shared line: [`SnapAlign`]. Snap to Objects comes
//!   first.

use crate::{ElementPath, ViewSettings};
use ide_model::{Document, PageElement, TimelineRef};

/// What a point can snap to on one frame.
#[derive(Debug, Clone)]
pub struct Snapper {
    grid: Option<(f64, f64)>,
    /// Edit Grid's Snap accuracy: the grid's reach as a part of Normal's ([`accuracy`]).
    grid_scale: f64,
    /// Edit Guides…' Snap accuracy, the same for guides.
    guides_scale: f64,
    pixels: bool,
    /// Ruler guides: vertical ones' x, horizontal ones' y (pixels).
    guides_x: Vec<f64>,
    guides_y: Vec<f64>,
    /// Vertices, pixels.
    vertices: Vec<(f64, f64)>,
    /// Outline pieces (straight; curves split), pixels.
    lines: Vec<((f64, f64), (f64, f64))>,
}

impl Default for Snapper {
    /// Nothing to snap to, accuracies Normal.
    fn default() -> Self {
        Snapper {
            grid: None,
            grid_scale: 1.0,
            guides_scale: 1.0,
            pixels: false,
            guides_x: Vec::new(),
            guides_y: Vec::new(),
            vertices: Vec::new(),
            lines: Vec::new(),
        }
    }
}

/// How far a point may be from what it snaps to, in screen pixels.
pub const REACH: f64 = 10.0;

/// A Snap accuracy setting's reach as a part of Normal's: under 4, 10 and 16 screen pixels for Must
/// be close, Normal and Can be distant, Always snap at any distance (the grid; guides take the
/// same, only Normal probed).
pub fn accuracy(setting: &str) -> f64 {
    match setting {
        "Must be close" => 4.0 / REACH,
        "Can be distant" => 16.0 / REACH,
        "Always snap" => f64::INFINITY,
        _ => 1.0,
    }
}

fn add_segs(s: &mut Snapper, segs: impl IntoIterator<Item = ide_geom::Seg>, m: [f64; 6]) {
    let k = f64::from(20 * ide_geom::seg::PER_TWIP as i32);
    let px = |p: (f64, f64)| {
        let (x, y) = (p.0 / k, p.1 / k);
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    };
    for g in segs {
        let a = px(g.from.f());
        s.vertices.push(a);
        s.vertices.push(px(g.to.f()));
        match g.ctrl {
            None => s.lines.push((a, px(g.to.f()))),
            Some(_) => {
                let mut prev = a;
                for i in 1..=8 {
                    let q = px(g.eval(f64::from(i) / 8.0));
                    s.lines.push((prev, q));
                    prev = q;
                }
            }
        }
    }
}

fn own(slot: &Option<ide_model::node::Wrapped<ide_model::geom::Matrix>>) -> [f64; 6] {
    slot.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    )
}

fn add_element(s: &mut Snapper, doc: &Document, e: &PageElement) {
    match e {
        PageElement::Shape(sh) => {
            let map = ide_geom::xfl::from_shape(sh);
            add_segs(s, map.edges.iter().map(|e| e.seg), own(&sh.matrix));
        }
        PageElement::Primitive(p) => {
            let o = ide_geom::primitive::outline(p);
            add_segs(s, o.contours.into_iter().flatten(), own(&p.matrix));
        }
        PageElement::Group(g) => {
            for m in g.members.iter().flat_map(|l| l.iter()) {
                add_element(s, doc, m);
            }
        }
        // Instances, bitmaps and text: their bounding box.
        other => {
            let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
            if let Some((x0, y0, x1, y1)) = crate::symbol::element_bounds(doc, other, ident, 0) {
                let c = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
                s.vertices.extend(c);
                for i in 0..4 {
                    s.lines.push((c[i], c[(i + 1) % 4]));
                }
            }
        }
    }
}

impl Snapper {
    /// What to snap to on `timeline` at `frame`: the elements of its visible layers there,
    /// except those at `exclude` (the ones being moved), and the grid, by `view`.
    pub fn new(
        doc: &Document,
        timeline: &TimelineRef,
        frame: u32,
        exclude: &[ElementPath],
        view: &ViewSettings,
    ) -> Self {
        let mut s = Snapper {
            grid: view.grid_snap.then_some(view.grid_spacing),
            grid_scale: accuracy(&view.grid_accuracy),
            guides_scale: accuracy(&view.guides_accuracy),
            pixels: view.pixel_snap,
            ..Default::default()
        };
        let Some(tl) = doc.timeline(timeline) else {
            return s;
        };
        if view.guides_snap {
            for g in tl.guide_lines() {
                if g.vertical {
                    s.guides_x.push(g.at);
                } else {
                    s.guides_y.push(g.at);
                }
            }
        }
        if !view.objects_snap {
            return s;
        }
        for (li, l) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
            if l.visible == Some(false) || matches!(l.layer_type.as_deref(), Some("folder")) {
                continue;
            }
            let Some((ki, f)) =
                l.frames
                    .iter()
                    .flat_map(|f| f.iter())
                    .enumerate()
                    .find(|(_, f)| {
                        let i = f.index.unwrap_or(0);
                        i <= frame && frame < i + f.duration()
                    })
            else {
                continue;
            };
            for (ei, it) in f.elements.iter().flat_map(|e| e.items.iter()).enumerate() {
                let ide_model::Item::Typed(e) = it else {
                    continue;
                };
                let skip = exclude
                    .iter()
                    .any(|p| p.layer == li && p.keyframe == ki && p.element.first() == Some(&ei));
                if !skip {
                    add_element(&mut s, doc, e);
                }
            }
        }
        s
    }

    /// Edges to snap to besides, `m` their matrix: those of a raw shape that stay when a part or an
    /// anchor of it is dragged. For Snap to Objects on.
    pub fn add_edges(&mut self, segs: impl IntoIterator<Item = ide_geom::Seg>, m: [f64; 6]) {
        add_segs(self, segs, m);
    }

    /// Nothing to snap to (all snapping off, or nothing there).
    pub fn is_empty(&self) -> bool {
        self.grid.is_none()
            && !self.pixels
            && self.vertices.is_empty()
            && self.guides_x.is_empty()
            && self.guides_y.is_empty()
    }

    /// Where `p` (pixels) snaps, within `reach` pixels (in the same units: [`REACH`] screen
    /// pixels over the zoom).
    pub fn snap(&self, p: (f64, f64), reach: f64) -> (f64, f64) {
        let d2 = |a: (f64, f64)| (a.0 - p.0).powi(2) + (a.1 - p.1).powi(2);
        let r2 = reach * reach;
        if let Some(v) = self
            .vertices
            .iter()
            .copied()
            .filter(|&v| d2(v) < r2)
            .min_by(|a, b| d2(*a).total_cmp(&d2(*b)))
        {
            return v;
        }
        let on = |(a, b): ((f64, f64), (f64, f64))| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            let t = if len2 == 0.0 {
                0.0
            } else {
                (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
            };
            (a.0 + t * dx, a.1 + t * dy)
        };
        if let Some(q) = self
            .lines
            .iter()
            .map(|&l| on(l))
            .filter(|&q| d2(q) < r2)
            .min_by(|a, b| d2(*a).total_cmp(&d2(*b)))
        {
            return q;
        }
        // Guides, each axis on its own; then the grid for an axis no guide took.
        let guide = |v: f64, lines: &[f64]| {
            lines
                .iter()
                .copied()
                .filter(|g| (g - v).abs() < reach * self.guides_scale)
                .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
        };
        let (gx_hit, gy_hit) = (guide(p.0, &self.guides_x), guide(p.1, &self.guides_y));
        let mut q = p;
        if let Some((gx, gy)) = self.grid {
            // The nearest line; halfway goes to the lower one.
            let near = |v: f64, g: f64| {
                if g <= 0.0 {
                    return v;
                }
                let k = (v / g - 0.5).ceil() * g;
                if (v - k).abs() < reach * self.grid_scale {
                    k
                } else {
                    v
                }
            };
            q = (near(p.0, gx), near(p.1, gy));
        }
        if let Some(x) = gx_hit {
            q.0 = x;
        }
        if let Some(y) = gy_hit {
            q.1 = y;
        }
        if self.pixels {
            q = (q.0.round(), q.1.round());
        }
        q
    }
}

/// How far Snap Align pulls an edge, in screen pixels (legacy 5.5: 3.95 did, 4.05 didn't).
pub const ALIGN_REACH: f64 = 4.0;

/// A nearly square rectangle drag pulled to a square (see the module notes): the corner
/// `to` of a drag from `from` moved onto the nearer diagonal when within `reach` of it.
pub fn pull_square(from: (f64, f64), to: (f64, f64), reach: f64) -> (f64, f64) {
    let (w, h) = (to.0 - from.0, to.1 - from.1);
    if (w.abs() - h.abs()).abs() / std::f64::consts::SQRT_2 >= reach {
        return to;
    }
    let side = (w.abs() + h.abs()) / 2.0;
    (from.0 + side.copysign(w), from.1 + side.copysign(h))
}

/// A dashed line Snap Align shows: along x = `at` (vertical) or y = `at`, from `from` to
/// `to` on the other axis (pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlignGuide {
    pub vertical: bool,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

/// View ▸ Snapping ▸ Snap Align for a drag: the other objects' bounds and the stage, with
/// Edit Snapping…'s settings (stage border, object spacing, centre alignment).
#[derive(Debug, Clone, Default)]
pub struct SnapAlign {
    /// Left, top, right, bottom (pixels).
    others: Vec<[f64; 4]>,
    stage: (f64, f64),
    border: f64,
    spacing: (f64, f64),
    centers: (bool, bool),
}

impl SnapAlign {
    /// The objects of `timeline`'s visible layers at `frame` except `exclude`; `None` with Snap
    /// Align off, or with Snap to Objects on: legacy 5.5 then lines nothing up, an element or a
    /// shape's part dropped 2 px from another's edge staying there.
    pub fn new(
        doc: &Document,
        timeline: &TimelineRef,
        frame: u32,
        exclude: &[ElementPath],
        view: &ViewSettings,
    ) -> Option<Self> {
        if !view.snap_align || view.objects_snap {
            return None;
        }
        let mut s = SnapAlign {
            stage: (doc.dom.width(), doc.dom.height()),
            border: view.snap_align_border,
            spacing: view.snap_align_spacing,
            centers: view.snap_align_center,
            ..Default::default()
        };
        // Symbols have no stage to align to.
        if !matches!(timeline, TimelineRef::Scene(_)) {
            s.stage = (f64::NAN, f64::NAN);
        }
        let tl = doc.timeline(timeline)?;
        for (li, l) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
            if l.visible == Some(false) || matches!(l.layer_type.as_deref(), Some("folder")) {
                continue;
            }
            let Some((ki, f)) =
                l.frames
                    .iter()
                    .flat_map(|f| f.iter())
                    .enumerate()
                    .find(|(_, f)| {
                        let i = f.index.unwrap_or(0);
                        i <= frame && frame < i + f.duration()
                    })
            else {
                continue;
            };
            for ei in 0..f.elements.iter().flat_map(|e| e.items.iter()).count() {
                let path = ElementPath {
                    timeline: timeline.clone(),
                    layer: li,
                    keyframe: ki,
                    element: vec![ei],
                };
                if exclude
                    .iter()
                    .any(|p| p.layer == li && p.keyframe == ki && p.element.first() == Some(&ei))
                {
                    continue;
                }
                if let Some(b) = crate::align::bounds(doc, &path) {
                    s.others
                        .push([b[0] / 20.0, b[1] / 20.0, b[2] / 20.0, b[3] / 20.0]);
                }
            }
        }
        Some(s)
    }

    /// Where the dragged bounds `b` (left, top, right, bottom, pixels) land: the move that
    /// aligns them, each axis on its own, within `reach` pixels, and the guides to show.
    pub fn align(&self, b: [f64; 4], reach: f64) -> ((f64, f64), Vec<AlignGuide>) {
        let mut guides = Vec::new();
        let mut shift = (0.0, 0.0);
        // Each axis's candidates: (dragged edge, where it goes, the other's span across).
        type Cands = Vec<(f64, f64, (f64, f64))>;
        let mut all: Vec<(bool, Cands, usize, usize)> = Vec::new();
        for vertical in [true, false] {
            // This axis's low, high and middle, and the other axis's span.
            let (lo, hi, a0, a1) = if vertical { (0, 2, 1, 3) } else { (1, 3, 0, 2) };
            let (gap, centre, size) = if vertical {
                (self.spacing.0, self.centers.1, self.stage.0)
            } else {
                (self.spacing.1, self.centers.0, self.stage.1)
            };
            let mid = |r: &[f64; 4]| (r[lo] + r[hi]) / 2.0;
            let mut cands: Cands = Vec::new();
            for o in &self.others {
                let span = (o[a0], o[a1]);
                cands.push((b[lo], o[lo], span));
                cands.push((b[hi], o[hi], span));
                cands.push((b[lo], o[hi] + gap, span));
                cands.push((b[hi], o[lo] - gap, span));
                if centre {
                    cands.push((mid(&b), mid(o), span));
                }
            }
            if size.is_finite() {
                let other = if vertical { self.stage.1 } else { self.stage.0 };
                cands.push((b[lo], self.border, (0.0, other)));
                cands.push((b[hi], size - self.border, (0.0, other)));
            }
            let best = cands
                .iter()
                .filter(|(m, t, _)| (t - m).abs() < reach)
                .min_by(|x, y| (x.1 - x.0).abs().total_cmp(&(y.1 - y.0).abs()))
                .copied();
            if let Some((m, t, _)) = best {
                if vertical {
                    shift.0 = t - m;
                } else {
                    shift.1 = t - m;
                }
            }
            all.push((vertical, cands, a0, a1));
        }
        // A guide along each line the moved edges now meet, across both objects.
        let bm = [
            b[0] + shift.0,
            b[1] + shift.1,
            b[2] + shift.0,
            b[3] + shift.1,
        ];
        for (vertical, cands, a0, a1) in all {
            let d = if vertical { shift.0 } else { shift.1 };
            if d == 0.0 && !cands.iter().any(|(m, t, _)| (t - m).abs() < 1e-6) {
                continue;
            }
            for &(m, t, span) in &cands {
                if (m + d - t).abs() < 1e-6
                    && !guides
                        .iter()
                        .any(|g: &AlignGuide| g.vertical == vertical && g.at == t)
                {
                    guides.push(AlignGuide {
                        vertical,
                        at: t,
                        from: span.0.min(bm[a0]),
                        to: span.1.max(bm[a1]),
                    });
                }
            }
        }
        (shift, guides)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(spacing: f64) -> Snapper {
        Snapper {
            grid: Some((spacing, spacing)),
            ..Default::default()
        }
    }

    /// A 10-pixel grid takes every point to the nearest line (5 px off goes down); on a 40-pixel
    /// grid 9 px off snaps and 10 doesn't.
    #[test]
    fn grid_as_legacy() {
        let g = grid(10.0);
        for (v, want) in [
            (21.0, 20.0),
            (44.0, 40.0),
            (85.0, 80.0),
            (126.0, 130.0),
            (185.0, 180.0),
            (226.0, 230.0),
        ] {
            assert_eq!(g.snap((v, 0.0), 10.0).0, want, "{v}");
        }
        let g = grid(40.0);
        for (v, want) in [
            (42.0, 40.0),
            (88.0, 80.0),
            (210.0, 210.0),
            (252.0, 252.0),
            (431.0, 440.0),
        ] {
            assert_eq!(g.snap((v, 0.0), 10.0).0, want, "{v}");
        }
    }

    /// Edit Grid's Snap accuracy: on a 40-pixel grid at 100%, Must be close takes 3.9 px off and
    /// not 4, Normal 9.9 and not 10, Can be distant 15.9 and not 16.
    #[test]
    fn grid_accuracy_reaches() {
        for (setting, near) in [
            ("Must be close", 4.0),
            ("Normal", 10.0),
            ("Can be distant", 16.0),
        ] {
            let g = Snapper {
                grid_scale: accuracy(setting),
                ..grid(40.0)
            };
            assert_eq!(
                g.snap((40.0 + near - 0.05, 0.0), REACH).0,
                40.0,
                "{setting}"
            );
            assert_eq!(
                g.snap((40.0 + near, 0.0), REACH).0,
                40.0 + near,
                "{setting}"
            );
        }
    }

    /// Edit Grid's Always Snap: the nearest line however far, and the setting kept in the document
    /// as legacy 5.5 writes it.
    #[test]
    fn grid_always_snaps() {
        let g = Snapper {
            grid_scale: f64::INFINITY,
            ..grid(40.0)
        };
        assert_eq!(g.snap((210.0, 252.0), 10.0), (200.0, 240.0));
        let mut doc = Document::new_blank("t");
        let mut v = ViewSettings::of(&doc);
        assert_eq!(v.grid_accuracy, "Normal");
        v.grid_accuracy = "Always snap".into();
        crate::apply(&mut doc, &crate::Command::SetView(v)).unwrap();
        assert_eq!(doc.dom.grid_snap_accuracy.as_deref(), Some("Always snap"));
        let mut v = ViewSettings::of(&doc);
        assert!(
            Snapper::new(&doc, &TimelineRef::Scene(0), 0, &[], &{
                v.grid_snap = true;
                v.clone()
            })
            .grid_scale
            .is_infinite()
        );
        v.grid_accuracy = "Normal".into();
        crate::apply(&mut doc, &crate::Command::SetView(v)).unwrap();
        assert_eq!(doc.dom.grid_snap_accuracy, None);
    }

    /// A guide at x = 151 takes 154, 158 and 160, not 162; it wins over the grid.
    #[test]
    fn guides_as_legacy() {
        let s = Snapper {
            guides_x: vec![151.0],
            grid: Some((10.0, 10.0)),
            ..Default::default()
        };
        for (x, want) in [
            (154.0, 151.0),
            (158.0, 151.0),
            (160.0, 151.0),
            (162.0, 160.0),
        ] {
            assert_eq!(s.snap((x, 203.0), 10.0), (want, 200.0), "{x}");
        }
    }

    /// Boxes A (60, 40)–(160, 100) and B 100 × 60 on a 500 × 160 stage; B's edges within 4 px of
    /// A's edges or the stage's land on them.
    #[test]
    fn snap_align_as_legacy() {
        let s = SnapAlign {
            others: vec![[60.0, 40.0, 160.0, 100.0]],
            stage: (500.0, 160.0),
            ..Default::default()
        };
        let b = |x: f64, y: f64| [x, y, x + 100.0, y + 60.0];
        let dx = |x: f64| s.align(b(x, 70.0), 4.0).0.0;
        // Left to A's left: 3 and 3.95 off snap, 4.05 doesn't.
        assert_eq!(dx(63.0), -3.0);
        assert!((dx(56.05) - 3.95).abs() < 1e-9);
        assert_eq!(dx(64.05), 0.0);
        // Left to A's right, right to A's left, the stage's edges.
        assert_eq!(dx(162.0), -2.0);
        assert_eq!(dx(-38.0), -2.0);
        assert_eq!(dx(2.0), -2.0);
        assert_eq!(dx(398.0), 2.0);
        // Top to A's top and bottom, bottom to A's top.
        let dy = |y: f64| s.align(b(300.0, y), 4.0).0.1;
        assert_eq!(dy(42.0), -2.0);
        assert_eq!(dy(102.0), -2.0);
        assert_eq!(dy(-18.0), -2.0);
        // A vertical guide at x = 60 across both boxes.
        let (_, g) = s.align(b(62.0, 70.0), 4.0);
        assert!(g.contains(&AlignGuide {
            vertical: true,
            at: 60.0,
            from: 40.0,
            to: 130.0
        }));
    }

    /// Rectangle drags pulled to a square.
    #[test]
    fn pull_square_as_legacy() {
        let o = (0.0, 0.0);
        assert_eq!(pull_square(o, (60.0, 55.0), 10.0), (57.5, 57.5));
        assert_eq!(pull_square(o, (60.0, 46.0), 10.0), (53.0, 53.0));
        assert_eq!(pull_square(o, (80.0, 66.0), 10.0), (73.0, 73.0));
        assert_eq!(pull_square(o, (60.0, 45.0), 10.0), (60.0, 45.0));
        assert_eq!(pull_square(o, (80.0, 64.0), 10.0), (80.0, 64.0));
        // Up and left too.
        assert_eq!(pull_square(o, (-60.0, 55.0), 10.0), (-57.5, 57.5));
    }

    /// A corner 9 px away snaps, 11 doesn't; beside an edge lands on it.
    #[test]
    fn objects_as_legacy() {
        let mut s = Snapper::default();
        let sq = [(20.0, 130.0), (60.0, 130.0), (60.0, 170.0), (20.0, 170.0)];
        s.vertices.extend(sq);
        for i in 0..4 {
            s.lines.push((sq[i], sq[(i + 1) % 4]));
        }
        assert_eq!(s.snap((69.0, 130.0), 10.0), (60.0, 130.0));
        assert_eq!(s.snap((71.0, 130.0), 10.0), (71.0, 130.0));
        assert_eq!(s.snap((63.0, 150.0), 10.0), (60.0, 150.0));
    }
}
