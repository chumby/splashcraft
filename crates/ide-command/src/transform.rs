//! Modify ▸ Transform: Rotate 90° CW / CCW, Flip Horizontal / Vertical, Scale and Rotate… and
//! Remove Transform, as legacy 5.5 does them.
//!
//! What legacy 5.5 does:
//! - Rotate, scale and flip turn the whole selection about one point: a single element's
//!   transformation point, else the centre of the selection's bounds (strokes aside, whole
//!   twips). An element keeps a moved transformation point in its own coordinates (a
//!   group in its parent's); without one it is the centre of its bounds. Each element takes the same map, by its matrix
//!   (a group and its members too; a frame's raw shape has its edges mapped). A rotation
//!   uses cosine and sine in 16.16 fixed point; translations land on the nearest twip.
//! - Scale and Rotate scales, then rotates.
//! - Remove Transform takes away each element's scale, rotation and skew, keeping its
//!   transformation point where it is: an instance's own point, else the centre of the
//!   element's untransformed content. (legacy 5.5 does it by applying the inverse in fixed
//!   point, leaving residues such as `tx="0.05"` or `a="0.999984741210938"`; we leave
//!   none.) A frame's raw shape has no transform to remove.

use crate::{Command, ElementPath, Error};
use ide_model::{Document, PageElement};

const IDENT: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// A Modify ▸ Transform command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    /// Degrees, clockwise (Rotate 90° CW is `Rotate(90.0)`).
    Rotate(f64),
    /// Horizontal and vertical factors (Flip Horizontal is `Scale(-1.0, 1.0)`).
    Scale(f64, f64),
    /// Scale and Rotate: a factor (1 = 100%) and degrees clockwise.
    ScaleRotate(f64, f64),
    /// `document.skewSelection(x, y)`: degrees; the edge argument makes no difference
    /// (xf_skewsel_top, xf_skewsel_left).
    Skew(f64, f64),
    /// `document.transformSelection(a, b, c, d)`: a general matrix, about the same pivot as the
    /// others.
    Matrix([f64; 4]),
    RemoveTransform,
}

/// A Transform panel field (or a JSFL element property): set outright, not by an amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prop {
    /// Rotation, degrees: skew X and Y turned together.
    Rotation,
    ScaleX,
    ScaleY,
    SkewX,
    SkewY,
}

/// A matrix's scales and skews (degrees), as the Transform panel shows them: `a b` is the
/// X axis (scale X, skew Y), `c d` the Y axis (scale Y, skew X).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parts {
    pub scale_x: f64,
    pub scale_y: f64,
    pub skew_x: f64,
    pub skew_y: f64,
}

impl Parts {
    pub fn of(m: [f64; 6]) -> Self {
        let [a, b, c, d, ..] = m;
        Self {
            scale_x: a.hypot(b),
            scale_y: c.hypot(d),
            skew_x: (-c).atan2(d).to_degrees(),
            skew_y: b.atan2(a).to_degrees(),
        }
    }

    /// The rotation, when the skews agree.
    pub fn rotation(&self) -> Option<f64> {
        let diff = (self.skew_x - self.skew_y).rem_euclid(360.0);
        (diff.min(360.0 - diff) < 1e-6).then_some(self.skew_y)
    }

    fn linear(&self) -> [f64; 4] {
        let (kx, ky) = (self.skew_x.to_radians(), self.skew_y.to_radians());
        [
            self.scale_x * ky.cos(),
            self.scale_x * ky.sin(),
            -self.scale_y * kx.sin(),
            self.scale_y * kx.cos(),
        ]
    }
}

/// The matrix the Transform panel reads for an element: its own (a group's too); a frame's
/// raw shape has none.
pub fn panel_matrix(e: &PageElement) -> [f64; 6] {
    match e {
        PageElement::Group(g) => g
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .map_or(IDENT, |m| m.values()),
        _ => crate::element_matrix(e).unwrap_or(IDENT),
    }
}

/// The point Properties' Position and Size shows as X and Y and keeps when W or H change: an
/// instance's registration point (its matrix's translation), else the left and top of the element's
/// bounds (pixels).
pub fn panel_anchor(doc: &Document, path: &ElementPath) -> Option<(f64, f64)> {
    panel_anchor_of(doc, crate::element(doc, path)?)
}

/// [`panel_anchor`] of element `e`.
pub fn panel_anchor_of(doc: &Document, e: &PageElement) -> Option<(f64, f64)> {
    match e {
        PageElement::SymbolInstance(_) => {
            let m = crate::element_matrix(e)?;
            Some((m[4], m[5]))
        }
        _ => {
            let b = crate::align::bounds_of(doc, e)?;
            Some((b[0] / 20.0, b[1] / 20.0))
        }
    }
}

/// Properties ▸ W / H on the element at `path`: scaled by `kx` × `ky` about its [`panel_anchor`],
/// as legacy 5.5's panel does (an instance keeps its matrix's translation, a group its left and
/// top; with W and H locked both scale by the typed one's factor). `None` when nothing changes.
pub fn panel_resize(
    doc: &Document,
    path: &ElementPath,
    kx: f64,
    ky: f64,
) -> Result<Option<Command>, Error> {
    let c = panel_anchor(doc, path).ok_or(Error::Unsupported)?;
    let by = about(linear(Op::Scale(kx, ky)), c);
    // A 3D clip's registration point, in its `<matrix>`.
    if let Some(i) = clip_3d(doc, path) {
        return Ok((by != IDENT).then(|| in_matrix(path, i, by)));
    }
    Ok((by != IDENT).then(|| Command::Transform {
        path: path.clone(),
        by,
    }))
}

/// The 3D clip at `path`, if it is one.
fn clip_3d<'a>(
    doc: &'a Document,
    path: &ElementPath,
) -> Option<&'a ide_model::element::SymbolInstance> {
    match crate::element(doc, path)? {
        PageElement::SymbolInstance(i) if i.matrix_3d.is_some() => Some(i),
        _ => None,
    }
}

/// `by` done to the 3D clip `i`'s `<matrix>` as it stands, under its turn (a turn too, which
/// [`Command::Transform`] does after it).
fn in_matrix(path: &ElementPath, i: &ide_model::element::SymbolInstance, by: [f64; 6]) -> Command {
    let mut i = i.clone();
    crate::three_d::in_matrix(&mut i, by);
    Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::SymbolInstance(i)),
    }
}

/// Sets a Transform panel field on each element at `paths`, each about its own transformation point
/// (JSFL `element.rotation = 30` and the like). From an untransformed element legacy 5.5's results
/// match exactly (xf_rot30, xf_scalex, xf_skewx, …); on one already rotated legacy 5.5 reads the
/// angle back approximately and the result drifts (xf_rot_twice, xf_scale_rotated,
/// xf_skew_rotated): not modelled.
pub fn set(
    doc: &Document,
    paths: &[ElementPath],
    fields: &[(Prop, f64)],
) -> Result<Option<Command>, Error> {
    set_about_point(doc, paths, fields, None)
}

/// The Transform panel's fields on several selected elements: each given them by its own matrix,
/// all about the selection's point `c` (pixels; the middle of its box unless moved), as legacy
/// 5.5's panel does (two instances turned 30° and scaled 200% about their box's middle, whatever
/// their own points). `None` for `c`: each about its own point ([`set`]).
pub fn set_about_point(
    doc: &Document,
    paths: &[ElementPath],
    fields: &[(Prop, f64)],
    c: Option<(f64, f64)>,
) -> Result<Option<Command>, Error> {
    if paths.is_empty() {
        return Err(Error::NoElement);
    }
    let mut cmds = Vec::new();
    for p in paths {
        let e = crate::element(doc, p).ok_or(Error::NoElement)?;
        let m = panel_matrix(e);
        let Some(rel) = relative(m, fields) else {
            continue;
        };
        if let Some(i) = clip_3d(doc, p) {
            cmds.push(in_matrix(p, i, about(rel, crate::three_d::flat_point(i))));
            continue;
        }
        let c = match c {
            Some(c) => c,
            None => transformation_point(doc, p).ok_or(Error::Unsupported)?,
        };
        cmds.push(Command::Transform {
            path: p.clone(),
            by: about(rel, c),
        });
    }
    Ok((!cmds.is_empty()).then_some(Command::Batch(cmds)))
}

/// What takes something whose matrix is `m` to the Transform panel's `fields` (`a b c d`);
/// `None` when it is there already.
fn relative(m: [f64; 6], fields: &[(Prop, f64)]) -> Option<[f64; 4]> {
    let old = Parts::of(m);
    let mut new = old;
    for &(prop, value) in fields {
        match prop {
            Prop::Rotation => {
                let by = value - new.skew_y;
                new.skew_x += by;
                new.skew_y += by;
            }
            Prop::ScaleX => new.scale_x = value,
            Prop::ScaleY => new.scale_y = value,
            Prop::SkewX => new.skew_x = value,
            Prop::SkewY => new.skew_y = value,
        }
    }
    if new == old {
        return None;
    }
    let l = new.linear().map(fixed);
    let inv = invert(m);
    Some([
        l[0] * inv[0] + l[2] * inv[1],
        l[1] * inv[0] + l[3] * inv[1],
        l[0] * inv[2] + l[2] * inv[3],
        l[1] * inv[2] + l[3] * inv[3],
    ])
}

/// The Transform panel's `fields` on a selection with raw shapes in it, so far transformed by `m`:
/// the matrix to apply about its centre `c`.
pub fn set_about(m: [f64; 6], fields: &[(Prop, f64)], c: (f64, f64)) -> Option<[f64; 6]> {
    Some(about(relative(m, fields)?, c))
}

/// `op` about `c` (pixels) on something so far transformed by `m`, which Remove Transform
/// takes back. `None` when it does nothing.
pub fn about_point(op: Op, m: [f64; 6], c: (f64, f64)) -> Option<[f64; 6]> {
    let l = match op {
        Op::RemoveTransform => {
            let i = invert(m);
            [i[0], i[1], i[2], i[3]]
        }
        _ => linear(op),
    };
    let by = about(l, c);
    (by != IDENT).then_some(by)
}

fn fixed(v: f64) -> f64 {
    (v * 65536.0).round() / 65536.0
}

/// The linear part of `op` (`a b c d`).
fn linear(op: Op) -> [f64; 4] {
    let rot = |deg: f64| {
        let r = deg.to_radians();
        let (c, s) = (fixed(r.cos()), fixed(r.sin()));
        [c, s, -s, c]
    };
    match op {
        Op::Rotate(d) => rot(d),
        Op::Scale(sx, sy) => [sx, 0.0, 0.0, sy],
        Op::ScaleRotate(k, d) => {
            let [a, b, c, e] = rot(d);
            [a * k, b * k, c * k, e * k]
        }
        // Tangents truncated to 16.16 (tan 10° = 11555.8/65536 → 11555: xf_skewsel_top).
        Op::Skew(x, y) => {
            let t = |deg: f64| -(deg.to_radians().tan() * 65536.0).trunc() / 65536.0;
            [1.0, t(y), t(x), 1.0]
        }
        Op::Matrix(m) => m,
        Op::RemoveTransform => [1.0, 0.0, 0.0, 1.0],
    }
}

/// `l` (`a b c d`) about point `p` (pixels), as `a b c d tx ty`.
fn about(l: [f64; 4], p: (f64, f64)) -> [f64; 6] {
    let [a, b, c, d] = l;
    [
        a,
        b,
        c,
        d,
        p.0 - (a * p.0 + c * p.1),
        p.1 - (b * p.0 + d * p.1),
    ]
}

/// An element's transform that Remove Transform takes away, and the point it keeps
/// (pixels). `None` for a frame's raw shape or an element without a transform.
fn removal(doc: &Document, e: &PageElement) -> Option<[f64; 6]> {
    let m = match e {
        PageElement::Group(g) => g.matrix.as_ref().and_then(|w| w.get())?.values(),
        _ => crate::element_matrix(e)?,
    };
    let [a, b, c, d, _, _] = m;
    if [a, b, c, d] == [1.0, 0.0, 0.0, 1.0] {
        return None;
    }
    let apply =
        |m: [f64; 6], (x, y): (f64, f64)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
    // The point kept, in the element's untransformed coordinates.
    let local = match e {
        PageElement::SymbolInstance(i) => i
            .transformation_point
            .as_ref()
            .and_then(|w| w.get())
            .map_or((0.0, 0.0), |q| (q.x.unwrap_or(0.0), q.y.unwrap_or(0.0))),
        PageElement::Group(g) => {
            // Members are stored on the stage: undo the group's matrix to measure them.
            let inv = invert(m);
            let b = g
                .members
                .iter()
                .flat_map(|l| l.iter())
                .filter_map(|x| crate::symbol::element_bounds(doc, x, inv, 0))
                .reduce(|p, q| (p.0.min(q.0), p.1.min(q.1), p.2.max(q.2), p.3.max(q.3)))?;
            ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)
        }
        _ => {
            let mut plain = e.clone();
            crate::set_matrix(crate::matrix_slot_any(&mut plain)?, IDENT);
            let b = crate::symbol::element_bounds(doc, &plain, IDENT, 0)?;
            ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)
        }
    };
    let p = apply(m, local);
    // The inverse of the linear part, about the kept point.
    let inv = invert(m);
    Some(about([inv[0], inv[1], inv[2], inv[3]], p))
}

fn invert(m: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, tx, ty] = m;
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return IDENT;
    }
    let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
    [ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)]
}

/// An element's transformation point slot, if its kind keeps one.
fn tp_slot(
    e: &mut PageElement,
) -> Option<&mut Option<ide_model::node::Wrapped<ide_model::geom::Point>>> {
    match e {
        PageElement::Shape(s) => Some(&mut s.transformation_point),
        PageElement::SymbolInstance(i) => Some(&mut i.transformation_point),
        PageElement::BitmapInstance(b) => Some(&mut b.transformation_point),
        PageElement::Group(g) => Some(&mut g.transformation_point),
        PageElement::Primitive(p) => Some(&mut p.transformation_point),
        _ => None,
    }
}

/// Before a Free Transform drag's transform: a primitive without a transformation point gets its
/// default one written out, the centre of its box in its own coordinates, as legacy 5.5 does
/// (`<Point x="175" y="150"/>` for a 150 × 100 box at (100, 100)). JSFL's transforms don't
/// (m4-prim). `None` for anything else.
pub fn free_transform_point(doc: &Document, path: &ElementPath) -> Option<Command> {
    let Some(PageElement::Primitive(p)) = crate::element(doc, path) else {
        return None;
    };
    if p.transformation_point.is_some() {
        return None;
    }
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    let nz = |v: f64| (v != 0.0).then_some(v);
    let (x, y) = (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0));
    let (w, h) = (
        p.object_width.unwrap_or(0.0),
        p.object_height.unwrap_or(0.0),
    );
    let mut f = p.clone();
    f.transformation_point = Some(ide_model::node::Wrapped::new(
        "transformationPoint",
        ide_model::geom::Point {
            x: nz(tw(x + w / 2.0)),
            y: nz(tw(y + h / 2.0)),
            ..Default::default()
        },
    ));
    Some(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Primitive(f)),
    })
}

/// An element's own matrix (identity for none, and for groups, whose point is stored in
/// their parent's coordinates).
fn own_matrix(e: &PageElement) -> [f64; 6] {
    match e {
        PageElement::Group(_) => IDENT,
        _ => crate::element_matrix(e).unwrap_or(IDENT),
    }
}

/// An element's transformation point in its parent's pixels: the one it keeps (in its own
/// coordinates, a group's in its parent's), else the centre of its bounds.
pub fn transformation_point(doc: &Document, path: &ElementPath) -> Option<(f64, f64)> {
    transformation_point_of(doc, crate::element(doc, path)?)
}

/// [`transformation_point`] of the element as it is at `frame` (in a motion tween, on its
/// path).
pub fn transformation_point_at(
    doc: &Document,
    path: &ElementPath,
    frame: u32,
) -> Option<(f64, f64)> {
    transformation_point_of(doc, &crate::motion::posed(doc, path, frame)?)
}

/// [`registration_point`] of the element as it is at `frame`.
pub fn registration_point_at(doc: &Document, path: &ElementPath, frame: u32) -> Option<(f64, f64)> {
    registration_point_of(&crate::motion::posed(doc, path, frame)?)
}

/// [`set_transformation_point`] with `p` where the element is at `frame`.
pub fn set_transformation_point_at(
    doc: &Document,
    path: &ElementPath,
    frame: u32,
    p: (f64, f64),
) -> Result<Command, Error> {
    let stored = crate::element(doc, path).ok_or(Error::NoElement)?;
    let now = crate::motion::posed(doc, path, frame).ok_or(Error::NoElement)?;
    let on = |m: [f64; 6], p: (f64, f64)| {
        (
            m[0] * p.0 + m[2] * p.1 + m[4],
            m[1] * p.0 + m[3] * p.1 + m[5],
        )
    };
    let (a, b) = (own_matrix(stored), own_matrix(&now));
    let p = if a == b { p } else { on(a, on(invert(b), p)) };
    set_transformation_point(doc, path, p)
}

fn transformation_point_of(doc: &Document, e: &PageElement) -> Option<(f64, f64)> {
    let mut copy = e.clone();
    // A tweened text field's, which nothing but its tween sets.
    let slot = match &mut copy {
        PageElement::Text(t) => Some(&mut t.transformation_point),
        other => tp_slot(other),
    };
    let kept = slot
        .and_then(|s| s.as_ref())
        .and_then(|w| w.get())
        .map(|q| (q.x.unwrap_or(0.0), q.y.unwrap_or(0.0)));
    if let Some(q) = kept {
        let m = own_matrix(e);
        return Some((
            m[0] * q.0 + m[2] * q.1 + m[4],
            m[1] * q.0 + m[3] * q.1 + m[5],
        ));
    }
    let b = crate::align::bounds_of(doc, e)?;
    Some(((b[0] + b[2]) / 40.0, (b[1] + b[3]) / 40.0))
}

/// Where an element's registration point is (its parent's pixels): its matrix's
/// translation. None for groups and shapes, which have none (a double-click on the Free
/// Transform tool's circle puts the transformation point there).
pub fn registration_point(doc: &Document, path: &ElementPath) -> Option<(f64, f64)> {
    registration_point_of(crate::element(doc, path)?)
}

fn registration_point_of(e: &PageElement) -> Option<(f64, f64)> {
    if matches!(e, PageElement::Group(_) | PageElement::Shape(_)) {
        return None;
    }
    let m = crate::element_matrix(e)?;
    Some((m[4], m[5]))
}

/// Moves an element's transformation point to `p` (its parent's pixels), as the Free
/// Transform tool's centre circle does; kept on the element in whole twips.
pub fn set_transformation_point(
    doc: &Document,
    path: &ElementPath,
    p: (f64, f64),
) -> Result<Command, Error> {
    let e = crate::element(doc, path).ok_or(Error::NoElement)?;
    let mut f = e.clone();
    let inv = invert(own_matrix(e));
    let q = (
        inv[0] * p.0 + inv[2] * p.1 + inv[4],
        inv[1] * p.0 + inv[3] * p.1 + inv[5],
    );
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    let nz = |v: f64| (v != 0.0).then_some(v);
    let slot = tp_slot(&mut f).ok_or(Error::Unsupported)?;
    *slot = Some(ide_model::node::Wrapped::new(
        "transformationPoint",
        ide_model::geom::Point {
            x: nz(tw(q.0)),
            y: nz(tw(q.1)),
            ..Default::default()
        },
    ));
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(f),
    })
}

/// Whether the element at `path` can be distorted: a frame's raw shape or a drawing object.
pub fn can_distort(doc: &Document, path: &ElementPath) -> bool {
    matches!(crate::element(doc, path), Some(PageElement::Shape(_)))
}

/// Modify ▸ Transform ▸ Distort: the shape at `path` (a frame's raw shape or a drawing object)
/// mapped so the corners of its bounds go to `corners` (its parent's pixels: top left, top right,
/// bottom right, bottom left), by a projective map as legacy 5.5 does it. A drawing object's matrix
/// is baked into its edges. Other elements can't be distorted.
pub fn distort(
    doc: &Document,
    path: &ElementPath,
    corners: [(f64, f64); 4],
) -> Result<Command, Error> {
    let b = crate::align::bounds(doc, path).ok_or(Error::NoElement)?;
    let src = (b[0] / 20.0, b[1] / 20.0, b[2] / 20.0, b[3] / 20.0);
    if src.2 <= src.0 || src.3 <= src.1 {
        return Err(Error::Unsupported);
    }
    if crate::is_merge_shape(doc, path) {
        let mut bad = false;
        let c = crate::reshape_shape(doc, path, |m| {
            ide_geom::ops::distort(m, src, corners).unwrap_or_else(|| {
                bad = true;
                m.clone()
            })
        })?;
        return if bad { Err(Error::Unsupported) } else { Ok(c) };
    }
    let Some(PageElement::Shape(s)) = crate::element(doc, path) else {
        return Err(Error::Unsupported);
    };
    let mut shape = s.clone();
    let mut map = ide_geom::xfl::from_shape(&shape);
    if let Some(m) = shape
        .matrix
        .take()
        .and_then(|w| w.get().map(ide_model::geom::Matrix::values))
    {
        map = ide_geom::ops::transform(&map, [m[0], m[1], m[2], m[3], m[4] * 20.0, m[5] * 20.0]);
    }
    let map = ide_geom::ops::distort(&map, src, corners).ok_or(Error::Unsupported)?;
    ide_geom::xfl::store(&mut shape, &map);
    keep_unbent(s, &mut shape);
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(shape)),
    })
}

/// The box Free Transform ▸ Envelope starts from for the shape at `path`: its bounds (its
/// parent's pixels: x0, y0, x1, y1). `None` for other elements or an empty shape.
pub fn envelope_box(doc: &Document, path: &ElementPath) -> Option<(f64, f64, f64, f64)> {
    if !can_distort(doc, path) {
        return None;
    }
    let b = crate::align::bounds(doc, path)?;
    let r = (b[0] / 20.0, b[1] / 20.0, b[2] / 20.0, b[3] / 20.0);
    (r.2 > r.0 && r.3 > r.1).then_some(r)
}

/// Free Transform ▸ Envelope: the shape at `path` replaced by `original` (the shape as it was
/// when the envelope was put on it, box `b`) warped by `env` (its parent's pixels; see
/// [`ide_geom::ops::envelope`]). A drawing object's matrix is baked into its edges.
pub fn envelope(
    path: &ElementPath,
    original: &ide_model::Shape,
    b: (f64, f64, f64, f64),
    env: &ide_geom::ops::Envelope,
) -> Command {
    let mut shape = original.clone();
    let mut map = ide_geom::xfl::from_shape(&shape);
    if let Some(m) = shape
        .matrix
        .take()
        .and_then(|w| w.get().map(ide_model::geom::Matrix::values))
    {
        map = ide_geom::ops::transform(&map, [m[0], m[1], m[2], m[3], m[4] * 20.0, m[5] * 20.0]);
    }
    let map = ide_geom::ops::envelope(&map, b, env);
    ide_geom::xfl::store(&mut shape, &map);
    keep_unbent(original, &mut shape);
    Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(shape)),
    }
}

/// What `shape`, bent from drawing object `from`, goes back to with Delete Envelope: what
/// `from` was before its own envelope, else `from`.
fn keep_unbent(from: &ide_model::Shape, shape: &mut ide_model::Shape) {
    shape.unbent = None;
    if from.is_drawing_object != Some(true) {
        return;
    }
    let first = unbent(from).unwrap_or_else(|| ide_model::Shape {
        unbent: None,
        ..from.clone()
    });
    shape.unbent = Some(std::sync::Arc::new(ide_model::element::Unbent {
        shape: first,
        bent: shape.edges.clone(),
    }));
}

/// `s` without its envelope, where it is now and in its present fills and strokes. `None`: it has
/// none.
fn unbent(s: &ide_model::Shape) -> Option<ide_model::Shape> {
    let u = s.unbent.as_ref().filter(|u| u.bent == s.edges)?;
    let matrix = |s: &ide_model::Shape| {
        (s.matrix.as_ref().and_then(|w| w.get())).map_or(IDENT, ide_model::geom::Matrix::values)
    };
    let mut out = ide_model::Shape {
        edges: u.shape.edges.clone(),
        unbent: None,
        ..s.clone()
    };
    // The edges name their fills and strokes by number.
    let count = |s: &ide_model::Shape| {
        (
            s.fills.as_ref().map_or(0, |l| l.len()),
            s.strokes.as_ref().map_or(0, |l| l.len()),
        )
    };
    if count(s) != count(&u.shape) {
        out.fills.clone_from(&u.shape.fills);
        out.strokes.clone_from(&u.shape.strokes);
    }
    let m = crate::motion::compose(matrix(s), matrix(&u.shape));
    out.matrix = (m != IDENT).then(|| {
        let or = |v: f64, id: f64| (v != id).then_some(v);
        ide_model::node::Wrapped::new(
            "matrix",
            ide_model::geom::Matrix {
                a: or(m[0], 1.0),
                b: or(m[1], 0.0),
                c: or(m[2], 0.0),
                d: or(m[3], 1.0),
                tx: or(m[4], 0.0),
                ty: or(m[5], 0.0),
                ..Default::default()
            },
        )
    });
    Some(out)
}

/// Whether Delete Envelope has something to do for the element at `path`.
pub fn has_envelope(doc: &Document, path: &ElementPath) -> bool {
    matches!(crate::element(doc, path), Some(PageElement::Shape(s)) if unbent(s).is_some())
}

/// Modify ▸ Combine Objects ▸ Delete Envelope on the drawing objects at `paths`: each as it
/// was before its first envelope. `None`: none of them has one.
pub fn delete_envelope(doc: &Document, paths: &[ElementPath]) -> Option<Command> {
    let cmds: Vec<Command> = paths
        .iter()
        .filter_map(|p| {
            let PageElement::Shape(s) = crate::element(doc, p)? else {
                return None;
            };
            Some(Command::Replace {
                path: p.clone(),
                element: Box::new(PageElement::Shape(unbent(s)?)),
            })
        })
        .collect();
    (!cmds.is_empty()).then_some(Command::Batch(cmds))
}

/// `e` as a copy of it is: its envelope can't be deleted.
pub fn copied(mut e: PageElement) -> PageElement {
    if let PageElement::Shape(s) = &mut e {
        s.unbent = None;
    }
    e
}

/// The point Free Transform turns and scales the element at `path` about as it is at `frame` (its
/// parent's pixels): its transformation point; a 3D clip's is the middle of the box it is seen in.
pub fn free_pivot_at(doc: &Document, path: &ElementPath, frame: u32) -> Option<(f64, f64)> {
    let e = crate::motion::posed(doc, path, frame)?;
    if matches!(&e, PageElement::SymbolInstance(i) if i.matrix_3d.is_some()) {
        return middle(doc, &e);
    }
    transformation_point_of(doc, &e)
}

/// The middle of an element's bounds (pixels).
fn middle(doc: &Document, e: &PageElement) -> Option<(f64, f64)> {
    let b = crate::align::bounds_of(doc, e)?;
    Some(((b[0] + b[2]) / 40.0, (b[1] + b[3]) / 40.0))
}

/// [`apply`] as scripts do it (`document.rotateSelection` and the like): the same, but for one 3D
/// clip, which turns and scales about the middle of the box it is seen in, a turn after its own
/// one. `transformSelection`'s matrix goes under that.
pub fn apply_script(
    doc: &Document,
    paths: &[ElementPath],
    op: Op,
) -> Result<Option<Command>, Error> {
    let ([p], false) = (paths, op == Op::RemoveTransform) else {
        return apply(doc, paths, op);
    };
    let Some(i) = clip_3d(doc, p) else {
        return apply(doc, paths, op);
    };
    let e = PageElement::SymbolInstance(i.clone());
    let c = middle(doc, &e).ok_or(Error::Unsupported)?;
    let by = about(linear(op), c);
    if by == IDENT {
        return Ok(None);
    }
    Ok(Some(if matches!(op, Op::Matrix(_)) {
        let (p0, p1) = (
            crate::three_d::flat_point(i),
            transformation_point_of(doc, &e),
        );
        let p1 = p1.unwrap_or(p0);
        in_matrix(
            p,
            i,
            about(linear(op), (c.0 + p0.0 - p1.0, c.1 + p0.1 - p1.1)),
        )
    } else {
        Command::Transform {
            path: p.clone(),
            by,
        }
    }))
}

/// A scale of the element at `path` about its transformation point: JSFL's `element.width`
/// and `height`.
pub fn scale_about_point(
    doc: &Document,
    path: &ElementPath,
    x: f64,
    y: f64,
) -> Result<Option<Command>, Error> {
    let op = Op::Scale(x, y);
    match clip_3d(doc, path) {
        Some(i) => {
            let by = about(linear(op), crate::three_d::flat_point(i));
            Ok((by != IDENT).then(|| in_matrix(path, i, by)))
        }
        None => apply(doc, std::slice::from_ref(path), op),
    }
}

/// Modify ▸ Transform `op` on the elements at `paths`, as one step. `None` when nothing changes.
/// One 3D clip has its `<matrix>` changed under its turn, about its transformation point, as legacy
/// 5.5 does it; a clip moved since it was turned jumps there, here it stays (user 2026-12-14).
pub fn apply(doc: &Document, paths: &[ElementPath], op: Op) -> Result<Option<Command>, Error> {
    if paths.is_empty() {
        return Err(Error::NoElement);
    }
    let mut cmds = Vec::new();
    if op == Op::RemoveTransform {
        for p in paths {
            let e = crate::element(doc, p).ok_or(Error::NoElement)?;
            if let Some(i) = clip_3d(doc, p) {
                cmds.push(Command::Replace {
                    path: p.clone(),
                    element: Box::new(PageElement::SymbolInstance(crate::three_d::removed(doc, i))),
                });
                continue;
            }
            if let Some(by) = removal(doc, e) {
                cmds.push(Command::Transform {
                    path: p.clone(),
                    by,
                });
            }
        }
    } else {
        // One pivot: a single element's transformation point (tr_tp_inst), else the centre
        // of the selection's bounds.
        let c = match paths {
            [p] => match clip_3d(doc, p) {
                Some(i) => crate::three_d::flat_point(i),
                None => transformation_point(doc, p).ok_or(Error::Unsupported)?,
            },
            _ => {
                let mut u = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                for p in paths {
                    let b = crate::align::bounds(doc, p).ok_or(Error::Unsupported)?;
                    u = [
                        u[0].min(b[0]),
                        u[1].min(b[1]),
                        u[2].max(b[2]),
                        u[3].max(b[3]),
                    ];
                }
                ((u[0] + u[2]) / 40.0, (u[1] + u[3]) / 40.0)
            }
        };
        let by = about(linear(op), c);
        if by == IDENT {
            return Ok(None);
        }
        if let [p] = paths
            && let Some(i) = clip_3d(doc, p)
        {
            return Ok(Some(in_matrix(p, i, by)));
        }
        for p in paths {
            cmds.push(Command::Transform {
                path: p.clone(),
                by,
            });
            // A skewed group keeps the pivot as its transformation point, its members too
            // (xf_group_skew).
            if let Op::Skew(..) = op
                && let Some(PageElement::Group(g)) = crate::element(doc, p)
            {
                let mut g = PageElement::Group(g.clone());
                crate::transform(&mut g, by, p.element.len() > 1);
                let point = || {
                    let nz = |v: f64| (v != 0.0).then_some((v * 20.0).round() / 20.0);
                    Some(ide_model::node::Wrapped::new(
                        "transformationPoint",
                        ide_model::geom::Point {
                            x: nz(c.0),
                            y: nz(c.1),
                            ..Default::default()
                        },
                    ))
                };
                if let PageElement::Group(g) = &mut g {
                    g.transformation_point = point();
                    for m in g.members.iter_mut().flat_map(|l| l.iter_mut()) {
                        if crate::three_d::has(m) {
                            continue;
                        }
                        if let Some(slot) = tp_slot(m) {
                            *slot = point();
                        }
                    }
                }
                *cmds.last_mut().expect("just pushed") = Command::Replace {
                    path: p.clone(),
                    element: Box::new(g),
                };
            }
        }
    }
    Ok((!cmds.is_empty()).then_some(Command::Batch(cmds)))
}

/// Edit ▸ Duplicate as JSFL's `document.duplicateSelection()` does it, and the Transform
/// panel's Duplicate Selection and Transform: each selected element copied in place on top of
/// its keyframe, or of the group it is in, the copies becoming the selection (xf_dup).
/// Returns the command and the copies' paths.
pub fn duplicate(
    doc: &Document,
    paths: &[ElementPath],
) -> Result<(Command, Vec<ElementPath>), Error> {
    use std::collections::BTreeMap;
    let mut frames: BTreeMap<(usize, usize, &[usize]), Vec<usize>> = BTreeMap::new();
    for p in paths {
        if let [group @ .., i] = &p.element[..] {
            let list = frames.entry((p.layer, p.keyframe, group)).or_default();
            list.push(*i);
        }
    }
    let Some(first) = paths.first() else {
        return Err(Error::NoElement);
    };
    let mut cmds = Vec::new();
    let mut out = Vec::new();
    let (mut copies, mut lists) = (Vec::new(), Vec::new());
    for ((layer, keyframe, group), mut idx) in frames {
        idx.sort_unstable();
        let frame = crate::FramePath {
            timeline: first.timeline.clone(),
            layer,
            keyframe,
            group: group.to_vec(),
        };
        let mut list = crate::frame_elements(doc, &frame).ok_or(Error::NoElement)?;
        let els: Vec<PageElement> = list.iter().cloned().collect();
        let first_copy = list.len();
        for i in idx {
            let e = els.get(i).ok_or(Error::NoElement)?;
            // A frame's raw shape can't sit twice in a keyframe; lifted out of it (a script's) it
            // can, until it is deselected.
            if matches!(e, PageElement::Shape(s)
                if s.is_drawing_object != Some(true) && s.is_floating != Some(true))
            {
                continue;
            }
            out.push(ElementPath {
                timeline: first.timeline.clone(),
                layer,
                keyframe,
                element: [group, &[list.len()]].concat(),
            });
            copies.push(copied(e.clone()));
            list.push(copied(e.clone()));
        }
        lists.push((frame, list, first_copy));
    }
    // The component instances' numbers and bindings, over all the frames.
    cmds.extend(crate::databinding::renumber_copies(
        doc,
        &first.timeline,
        &mut copies,
        true,
    ));
    let mut copies = copies.into_iter();
    for (frame, mut list, first_copy) in lists {
        for e in list.iter_mut().skip(first_copy) {
            if let Some(c) = copies.next() {
                *e = c;
            }
        }
        cmds.push(Command::SetElements {
            frame,
            elements: Some(list),
        });
    }
    if out.is_empty() {
        return Err(Error::NoElement);
    }
    Ok((Command::Batch(cmds), out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ide_model::TimelineRef;

    /// Free Transform on a primitive writes out its default transformation point first (the
    /// centre of its box, in its own coordinates), once; the transform composes after it.
    #[test]
    fn free_transform_writes_a_primitives_point() {
        let mut d = Document::new_blank("t");
        let frame = crate::FramePath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let r = crate::primitive::new(
            false,
            (100.0, 100.0, 250.0, 200.0),
            None,
            None,
            &Default::default(),
        );
        let c = crate::primitive::add(&d, &frame, r).unwrap();
        crate::apply(&mut d, &c).unwrap();
        let p = ElementPath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        };
        let tp = free_transform_point(&d, &p).expect("a primitive without a point");
        let by = [1.5, 0.0, 0.0, 1.0, -50.0, 0.0];
        let c = crate::Command::Batch(vec![
            tp,
            crate::Command::Transform {
                path: p.clone(),
                by,
            },
        ]);
        crate::apply(&mut d, &c).unwrap();
        let Some(PageElement::Primitive(q)) = crate::element(&d, &p) else {
            panic!("not a primitive")
        };
        let pt = q
            .transformation_point
            .as_ref()
            .and_then(|w| w.get())
            .unwrap();
        assert_eq!((pt.x, pt.y), (Some(175.0), Some(150.0)));
        assert_eq!(
            crate::element_matrix(&PageElement::Primitive(q.clone())),
            Some(by)
        );
        // Already there: nothing more to write.
        assert!(free_transform_point(&d, &p).is_none());
    }

    /// A drawing object's moved transformation point: rotations turn about it, and it moves
    /// with the object.
    #[test]
    fn about_the_transformation_point() {
        let mut d = Document::new_blank("t");
        let frame = crate::FramePath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        let red = ide_geom::xfl::Paint::solid("#FF0000");
        let c = crate::draw_object(
            &d,
            &frame,
            &ide_geom::ops::rect(200, 400, 2200, 1400, 1, 1),
            Some(&red),
            None,
        )
        .unwrap();
        crate::apply(&mut d, &c).unwrap();
        let p = ElementPath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        };
        assert_eq!(transformation_point(&d, &p), Some((60.0, 45.0)));
        let c = set_transformation_point(&d, &p, (10.0, 20.0)).unwrap();
        crate::apply(&mut d, &c).unwrap();
        let c = crate::Command::Translate {
            path: p.clone(),
            dx: 5.0,
            dy: 0.0,
        };
        crate::apply(&mut d, &c).unwrap();
        assert_eq!(transformation_point(&d, &p), Some((15.0, 20.0)));
        let c = apply(&d, std::slice::from_ref(&p), Op::Rotate(90.0))
            .unwrap()
            .unwrap();
        crate::apply(&mut d, &c).unwrap();
        let e = crate::element(&d, &p).unwrap();
        // About (15, 20), after the move's matrix (x + 5): x' = -y + 35, y' = x + 10.
        assert_eq!(
            crate::element_matrix(e),
            Some([0.0, 1.0, -1.0, 0.0, 35.0, 10.0])
        );
        assert_eq!(transformation_point(&d, &p), Some((15.0, 20.0)));
    }
}
