//! 3D movie clips: the 3D Rotation and 3D Translation tools, Properties' "3D Position and View" and
//! the Transform panel's 3D fields, as legacy 5.5 saves them. The model and the perspective are in
//! [`ide_model::three_d`].

use ide_model::element::SymbolInstance;
use ide_model::three_d::{Matrix3D, axis, mul, rotation};
use ide_model::{Document, PageElement};

use crate::{Command, ElementPath, Error};

/// An instance's 3D state: its matrix, angles and centre (parent pixels, after the matrix).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    pub matrix: Matrix3D,
    pub angles: [f64; 3],
    pub centre: [f64; 3],
}

/// Whether an element can be made 3D: legacy 5.5's tools take movie clips only.
pub fn capable(e: &PageElement) -> bool {
    matches!(e, PageElement::SymbolInstance(i)
        if i.symbol_type.as_deref().is_none_or(|t| t == "movie clip") && !i.is_compiled_clip())
}

/// An instance's 3D state; a 2D one's is the identity about its transformation point.
pub fn state(i: &SymbolInstance) -> State {
    let matrix = i
        .matrix_3d
        .as_deref()
        .and_then(Matrix3D::parse)
        .unwrap_or(Matrix3D::IDENTITY);
    let [a, b, c, d, tx, ty] = i.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let (px, py) = i
        .transformation_point
        .as_ref()
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
    let flat = (a * px + c * py + tx, b * px + d * py + ty);
    let centre = match (i.center_point_3d_x, i.center_point_3d_y) {
        (Some(x), Some(y)) if i.matrix_3d.is_some() => [x, y, i.center_point_3d_z.unwrap_or(0.0)],
        _ => {
            let p = matrix.apply(flat);
            [p[0], p[1], p[2]]
        }
    };
    State {
        matrix,
        angles: [
            i.rotation_x.unwrap_or(0.0),
            i.rotation_y.unwrap_or(0.0),
            i.rotation_z.unwrap_or(0.0),
        ],
        centre,
    }
}

/// The instance with state `s`, written as legacy 5.5 writes it: `matrix3D`, the angles that aren't
/// 0, `centerPoint3DX/Y`, and `centerPoint3DZ` unless 0. The `<matrix>` stays.
pub fn with_state(i: &SymbolInstance, s: &State) -> SymbolInstance {
    let mut i = i.clone();
    let nz = |v: f64| (v != 0.0).then_some(v);
    i.matrix_3d = Some(s.matrix.write());
    i.rotation_x = nz(s.angles[0]);
    i.rotation_y = nz(s.angles[1]);
    i.rotation_z = nz(s.angles[2]);
    i.center_point_3d_x = Some(round(s.centre[0]));
    i.center_point_3d_y = Some(round(s.centre[1]));
    i.center_point_3d_z = nz(round(s.centre[2]));
    i
}

/// Whether an element holds a 3D clip: itself, or a group's member.
pub fn has(e: &PageElement) -> bool {
    match e {
        PageElement::SymbolInstance(i) => i.matrix_3d.is_some(),
        PageElement::Group(g) => g.members.iter().flat_map(|l| l.iter()).any(has),
        _ => false,
    }
}

/// `by` only moves or turns: what legacy 5.5 does after a 3D clip's turn, in its parent's plane.
/// Anything else it does to the clip's `<matrix>`, before the turn.
fn turns([a, b, c, d, ..]: [f64; 6]) -> bool {
    (a - d).abs() < 1e-4 && (b + c).abs() < 1e-4 && (a * a + b * b - 1.0).abs() < 1e-3
}

fn own(i: &SymbolInstance) -> [f64; 6] {
    i.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    )
}

fn on([a, b, c, d, tx, ty]: [f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (a * x + c * y + tx, b * x + d * y + ty)
}

fn point(i: &SymbolInstance) -> (f64, f64) {
    (i.transformation_point.as_ref())
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)))
}

/// Keeps the transformation point at `p` (the parent's pixels, through `<matrix>`).
pub fn keep_point(i: &mut SymbolInstance, p: (f64, f64)) {
    let [a, b, c, d, tx, ty] = own(i);
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return;
    }
    let (x, y) = (p.0 - tx, p.1 - ty);
    let nz = |v: f64| {
        let v = twips(v);
        (v != 0.0).then_some(v)
    };
    i.transformation_point = Some(ide_model::node::Wrapped::new(
        "transformationPoint",
        ide_model::geom::Point {
            x: nz((d * x - c * y) / det),
            y: nz((a * y - b * x) / det),
            ..Default::default()
        },
    ));
}

fn twips(v: f64) -> f64 {
    (v * 20.0).round() / 20.0
}

/// How far the clip was moved (or turned aside) since it was made 3D: its 3D centre from
/// where that is in `<matrix>`'s plane.
fn aside(i: &SymbolInstance) -> (f64, f64) {
    let s = state(i);
    let d = [0, 1, 2].map(|k| s.centre[k] - s.matrix.t[k]);
    let back = |r: [f64; 3]| {
        let n = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
        (d[0] * r[0] + d[1] * r[1] + d[2] * r[2]) / n.max(1e-12)
    };
    (
        s.centre[0] - back(s.matrix.r[0]),
        s.centre[1] - back(s.matrix.r[1]),
    )
}

/// A 3D clip transformed by `by` (its parent's pixels), as legacy 5.5 does it: a move or a turn
/// goes into `matrix3D`, the 3D centre and the transformation point with it and the panel's angles
/// left; anything else into `<matrix>`.
/// That is worked out where the clip was before it was moved, as legacy 5.5's Free Transform does;
/// its scripts and menus don't, and the clip jumps.
pub(crate) fn transform(i: &mut SymbolInstance, by: [f64; 6]) {
    if !turns(by) {
        let (x, y) = aside(i);
        let to = crate::compose([1.0, 0.0, 0.0, 1.0, -x, -y], by);
        in_matrix(i, crate::compose(to, [1.0, 0.0, 0.0, 1.0, x, y]));
        return;
    }
    let s = state(i);
    let [a, b, c, d, ..] = by;
    let at = on(own(i), point(i));
    let (tx, ty) = on(by, (s.matrix.t[0], s.matrix.t[1]));
    let (cx, cy) = on(by, (s.centre[0], s.centre[1]));
    *i = with_state(
        i,
        &State {
            matrix: Matrix3D {
                r: s.matrix
                    .r
                    .map(|[x, y, z]| [a * x + c * y, b * x + d * y, z]),
                t: [tx, ty, s.matrix.t[2]],
            },
            angles: s.angles,
            centre: [twips(cx), twips(cy), s.centre[2]],
        },
    );
    let at = on(by, at);
    keep_point(i, (twips(at.0), twips(at.1)));
}

/// `by` (in `<matrix>`'s plane) done to a 3D clip's `<matrix>`, under its turn. On a clip that was
/// moved the transformation point stays on the same spot of the clip; legacy 5.5 lets it drift off,
/// and the next flip would throw the clip aside.
pub(crate) fn in_matrix(i: &mut SymbolInstance, by: [f64; 6]) {
    let (x, y) = aside(i);
    let at = on(by, flat_point(i));
    crate::transform_slot(&mut i.matrix, by);
    if x.hypot(y) > 0.1 {
        keep_point(i, (at.0 + x, at.1 + y));
    }
}

/// A 3D clip with all its space scaled by `by` (one scale, then a move): Scale Content.
pub fn scale_space(i: &SymbolInstance, by: [f64; 6]) -> SymbolInstance {
    let k = by[0];
    let s = state(i);
    let mut j = with_state(
        i,
        &State {
            matrix: Matrix3D {
                r: s.matrix.r,
                t: s.matrix.t.map(|v| v * k),
            },
            angles: s.angles,
            centre: s.centre.map(|v| twips(v * k)),
        },
    );
    crate::transform_slot(&mut j.matrix, [k, 0.0, 0.0, k, 0.0, 0.0]);
    transform(&mut j, [1.0, 0.0, 0.0, 1.0, by[4], by[5]]);
    j
}

/// Where the transformation point of a 3D clip is in `<matrix>`'s plane: what a transform of
/// `<matrix>` about it has to turn about for the point to stay.
pub(crate) fn flat_point(i: &SymbolInstance) -> (f64, f64) {
    let (p, d) = (on(own(i), point(i)), aside(i));
    (p.0 - d.0, p.1 - d.1)
}

/// Modify ▸ Transform ▸ Remove Transform on a 3D clip: flat, its transformation point where it was
/// seen, as a flat clip keeps it. Legacy 5.5 adds `<matrix>`'s and `matrix3D`'s translations
/// instead, and the clip jumps (not copied, user 2026-12-14).
pub(crate) fn removed(doc: &Document, i: &SymbolInstance) -> SymbolInstance {
    let flat = flat_point(i);
    let seen = (doc.dom.perspective()).project(state(i).matrix.apply(flat));
    let mut j = i.clone();
    // The same spot of the clip, in its own coordinates.
    keep_point(&mut j, flat);
    let p = point(&j);
    flatten(&mut j);
    crate::set_matrix(
        &mut j.matrix,
        [1.0, 0.0, 0.0, 1.0, twips(seen.0 - p.0), twips(seen.1 - p.1)],
    );
    j
}

/// Takes a clip's 3D away, `<matrix>` left: what becoming a graphic or a button does.
pub fn flatten(i: &mut SymbolInstance) {
    if i.matrix_3d.take().is_none() {
        return;
    }
    (i.rotation_x, i.rotation_y, i.rotation_z) = (None, None, None);
    (i.center_point_3d_x, i.center_point_3d_y) = (None, None);
    i.center_point_3d_z = None;
}

/// The box a 3D clip is seen in: its content's flat bounds `b` (after `<matrix>`'s own
/// coordinates), turned, in a parent placed by `m`, in perspective.
pub fn seen_box(
    doc: &Document,
    i: &SymbolInstance,
    b: (f64, f64, f64, f64),
    m: [f64; 6],
) -> (f64, f64, f64, f64) {
    let (own, t, p) = (own(i), state(i).matrix, doc.dom.perspective());
    let q = [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)].map(|c| {
        let [x, y, z] = t.apply(on(own, c));
        let (x, y) = on(m, (x, y));
        p.project([x, y, z])
    });
    q.iter()
        .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |r, &(x, y)| {
            (r.0.min(x), r.1.min(y), r.2.max(x), r.3.max(y))
        })
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Angles in (−180, 180], as the panels show them.
pub fn wrap(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// In a 3D motion tween at `frame`: the tween's frame, the offset, and the clip's state there
/// (angles the tween's Rotation_X/Y/Z, the centre its transformation point moved along the
/// path and in depth).
fn tween_state(
    doc: &Document,
    p: &ElementPath,
    frame: u32,
) -> Option<(crate::FramePath, u32, State)> {
    let (fp, off) = crate::motion::span_of(doc, p, frame)?;
    let f = crate::frame_ref_pub(doc, &fp)?;
    if !crate::motion::is_3d(f) {
        return None;
    }
    let m = ide_tween::motion::parse(f.motion_object.as_ref()?)?;
    let inst = ide_tween::xfl::motion_tween(f, off)?;
    let matrix = inst.matrix_3d.as_deref().and_then(Matrix3D::parse)?;
    let t = f64::from(off);
    let PageElement::SymbolInstance(i) = crate::element(doc, p)? else {
        return None;
    };
    let base = (i.matrix_3d.as_deref())
        .and_then(Matrix3D::parse)
        .unwrap_or(Matrix3D::IDENTITY);
    let (_, _, at) = ide_tween::xfl::three_d_base(i, &base);
    let (dx, dy) = m.offset(t);
    let v = |id: &str| m.value(id, t).unwrap_or(0.0);
    Some((
        fp,
        off,
        State {
            matrix,
            angles: [v("Rotation_X"), v("Rotation_Y"), v("Rotation_Z")],
            centre: [at[0] + dx, at[1] + dy, at[2] + v("Motion_Z")],
        },
    ))
}

/// The clip's 3D state as shown at `frame` (in a motion tween, the tween's there).
pub fn state_at(doc: &Document, p: &ElementPath, frame: u32) -> Option<State> {
    if let Some((_, _, s)) = tween_state(doc, p, frame) {
        return Some(s);
    }
    match crate::motion::posed(doc, p, frame)? {
        PageElement::SymbolInstance(i) => Some(state(&i)),
        _ => None,
    }
}

fn edit(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    f: &dyn Fn(State) -> State,
) -> Result<Command, Error> {
    let mut cmds = Vec::new();
    for p in paths {
        let Some(e) = crate::element(doc, p) else {
            continue;
        };
        if !capable(e) {
            continue;
        }
        let PageElement::SymbolInstance(i) = e else {
            continue;
        };
        // In a 3D motion tween: property keyframes at the frame (a turn keys its Rotation_*, a move
        // keys Motion_X, Y and Z together; the keyframe's instance takes the angles).
        if let Some((fp, off, s0)) = tween_state(doc, p, frame) {
            let s1 = f(s0);
            let mut keys: Vec<(&str, f64)> = Vec::new();
            if s1.angles != s0.angles {
                for (k, id) in ["Rotation_X", "Rotation_Y", "Rotation_Z"]
                    .into_iter()
                    .enumerate()
                {
                    if s1.angles[k] != s0.angles[k] {
                        keys.push((id, s0.angles[k] + wrap(s1.angles[k] - s0.angles[k])));
                    }
                }
            } else if s1.matrix.t != s0.matrix.t {
                let m = crate::frame_ref_pub(doc, &fp)
                    .and_then(|f| f.motion_object.as_ref())
                    .and_then(ide_tween::motion::parse)
                    .unwrap_or_default();
                let t = f64::from(off);
                for (k, id) in ["Motion_X", "Motion_Y", "Motion_Z"].into_iter().enumerate() {
                    keys.push((
                        id,
                        m.value(id, t).unwrap_or(0.0) + (s1.centre[k] - s0.centre[k]),
                    ));
                }
            }
            if keys.is_empty() {
                continue;
            }
            cmds.push(crate::motion::key(doc, &fp, off, &keys)?);
            if s1.angles != s0.angles {
                let mut j = i.clone();
                let nz = |v: f64| (v != 0.0).then_some(v);
                (j.rotation_x, j.rotation_y, j.rotation_z) =
                    (nz(s1.angles[0]), nz(s1.angles[1]), nz(s1.angles[2]));
                cmds.push(Command::Replace {
                    path: p.clone(),
                    element: Box::new(PageElement::SymbolInstance(j)),
                });
            }
            continue;
        }
        // In a 2D motion tween: a move on the stage's plane keys its path; anything deeper
        // makes it a 3D tween first (not probed; the target alone changed left the tween as
        // it was).
        if let Some((fp, _)) = crate::motion::span_of(doc, p, frame) {
            let Some(s0) = state_at(doc, p, frame) else {
                continue;
            };
            let s1 = f(s0);
            let d = [0, 1, 2].map(|k| s1.matrix.t[k] - s0.matrix.t[k]);
            let turned = s1.matrix.r != s0.matrix.r || s1.angles != s0.angles;
            if turned || d[2] != 0.0 {
                let to_3d = crate::motion::to_3d(doc, &fp)?;
                let mut now = doc.clone();
                crate::apply(&mut now, &to_3d)?;
                if tween_state(&now, p, frame).is_none() {
                    return Err(Error::Unsupported);
                }
                cmds.push(to_3d);
                cmds.push(edit(&now, std::slice::from_ref(p), frame, f)?);
            } else if (d[0] != 0.0 || d[1] != 0.0)
                && let Some(c) = crate::motion::move_in_span(doc, p, frame, d[0], d[1])
            {
                cmds.push(c?);
            }
            continue;
        }
        let s0 = state(i);
        let s = f(s0);
        let mut j = with_state(i, &s);
        // A move takes the transformation point along, as the 3D centre's place in the parent.
        if s.matrix.r == s0.matrix.r && s.matrix.t[..2] != s0.matrix.t[..2] {
            let at = on(own(i), point(i));
            let d = [0, 1].map(|k| s.centre[k] - s0.centre[k]);
            keep_point(&mut j, (at.0 + d[0], at.1 + d[1]));
        }
        cmds.push(Command::Replace {
            path: p.clone(),
            element: Box::new(PageElement::SymbolInstance(j)),
        });
    }
    Ok(Command::Batch(cmds))
}

/// Sets the angles (degrees; `None` keeps one): the clip turns about its centre.
pub fn set_angles(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    angles: [Option<f64>; 3],
) -> Result<Command, Error> {
    edit(doc, paths, frame, &|s| {
        let a = [0, 1, 2].map(|k| wrap(angles[k].unwrap_or(s.angles[k])));
        State {
            matrix: s.matrix.turned(rotation(a[0], a[1], a[2]), s.centre),
            angles: a,
            centre: s.centre,
        }
    })
}

/// Turns by `d` degrees (the 3D Rotation tool's drag) about the stage's axes, or with `local` the
/// clip's own; the angles shown add `d` (the matrix turns further, so after drags the angles no
/// longer rebuild it). A `free` turn (the orange ring) is `Ry · Rx` of its X and Y (rot1.fla).
pub fn turn_by(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    d: [f64; 3],
    local: bool,
    free: bool,
) -> Result<Command, Error> {
    let r = if free {
        mul(&axis(1, d[1]), &axis(0, d[0]))
    } else {
        mul(&mul(&axis(0, d[0]), &axis(1, d[1])), &axis(2, d[2]))
    };
    edit(doc, paths, frame, &|s| State {
        matrix: s.matrix.turned_by(&r, s.centre, local),
        angles: [0, 1, 2].map(|k| wrap(s.angles[k] + d[k])),
        centre: s.centre,
    })
}

/// `document.rotate3DSelection(d, global)`: as [`turn_by`], but legacy 5.5's JSFL turns about X
/// first, then Y, then Z (`Rz · Ry · Rx` in row form).
pub fn turn_by_script(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    d: [f64; 3],
    local: bool,
) -> Result<Command, Error> {
    let r = mul(&mul(&axis(2, d[2]), &axis(1, d[1])), &axis(0, d[0]));
    edit(doc, paths, frame, &|s| State {
        matrix: s.matrix.turned_by(&r, s.centre, local),
        angles: [0, 1, 2].map(|k| wrap(s.angles[k] + d[k])),
        centre: s.centre,
    })
}

/// Moves the 3D centre by `d` pixels (dragging the 3D Rotation tool's centre point: the clip
/// stays).
pub fn move_centre(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    d: [f64; 3],
) -> Result<Command, Error> {
    edit(doc, paths, frame, &|s| State {
        centre: [s.centre[0] + d[0], s.centre[1] + d[1], s.centre[2] + d[2]],
        ..s
    })
}

/// Moves by `d` pixels in 3D (the 3D Translation tool; Properties' 3D X, Y, Z).
pub fn move_by(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    d: [f64; 3],
) -> Result<Command, Error> {
    edit(doc, paths, frame, &|s| State {
        matrix: s.matrix.moved(d),
        angles: s.angles,
        centre: [s.centre[0] + d[0], s.centre[1] + d[1], s.centre[2] + d[2]],
    })
}

/// Sets the 3D position (Properties' X, Y, Z: the centre; `None` keeps one).
pub fn set_position(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    to: [Option<f64>; 3],
) -> Result<Command, Error> {
    edit(doc, paths, frame, &|s| {
        let d = [0, 1, 2].map(|k| to[k].map_or(0.0, |v| v - s.centre[k]));
        State {
            matrix: s.matrix.moved(d),
            angles: s.angles,
            centre: [s.centre[0] + d[0], s.centre[1] + d[1], s.centre[2] + d[2]],
        }
    })
}

/// Sets the 3D centre point (the Transform panel's; the clip stays where it is).
pub fn set_centre(
    doc: &Document,
    paths: &[ElementPath],
    frame: u32,
    to: [Option<f64>; 3],
) -> Result<Command, Error> {
    edit(doc, paths, frame, &|s| State {
        centre: [0, 1, 2].map(|k| to[k].unwrap_or(s.centre[k])),
        ..s
    })
}

/// The document's perspective angle (degrees, 1 to 179) and vanishing point; `None` keeps
/// either. Defaults (55°, the stage centre) aren't written.
pub fn set_perspective(
    doc: &Document,
    angle: Option<f64>,
    vanishing: Option<(f64, f64)>,
) -> Option<Command> {
    let d = &doc.dom;
    let angle = match angle {
        Some(a) => {
            let a = a.clamp(1.0, 179.0);
            ((a - ide_model::document::DEFAULT_VIEW_ANGLE).abs() > 1e-9)
                .then(|| ide_model::document::format_angle(a))
        }
        None => d.view_angle_3d.clone(),
    };
    let vanishing = match vanishing {
        Some((x, y)) => (
            ((x - d.width() / 2.0).abs() > 1e-9).then_some(x),
            ((y - d.height() / 2.0).abs() > 1e-9).then_some(y),
        ),
        None => (d.vanishing_point_3d_x, d.vanishing_point_3d_y),
    };
    (angle != d.view_angle_3d || vanishing != (d.vanishing_point_3d_x, d.vanishing_point_3d_y))
        .then_some(Command::SetPerspective { angle, vanishing })
}

/// An instance's seen corners (its flat bounds `b` in its own coordinates), for Properties'
/// 3D W and H and the stage's outline.
pub fn seen_corners(
    doc: &Document,
    i: &SymbolInstance,
    b: (f64, f64, f64, f64),
) -> [(f64, f64); 4] {
    let [a, bb, c, d, tx, ty] = i.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let m = state(i).matrix;
    let p = doc.dom.perspective();
    [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)]
        .map(|(x, y)| p.project(m.apply((a * x + c * y + tx, bb * x + d * y + ty))))
}

/// An instance's seen width and height (Properties' greyed 3D W and H).
pub fn seen_size(doc: &Document, i: &SymbolInstance) -> Option<(f64, f64)> {
    let mut flat = i.clone();
    flat.matrix = None;
    flat.matrix_3d = None;
    let b = crate::symbol::element_bounds(
        doc,
        &PageElement::SymbolInstance(flat),
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        0,
    )?;
    let c = seen_corners(doc, i, b);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in c {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    Some((x1 - x0, y1 - y0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A free turn to X −54, Y 10.5 and Z 100 as rot1.fla and rot2 saved them.
    #[test]
    fn saved_as_legacy() {
        let mut i = SymbolInstance::default();
        let mut m = ide_model::geom::Matrix::default();
        (m.tx, m.ty) = (Some(275.0), Some(200.0));
        i.matrix = Some(ide_model::node::Wrapped::new("matrix", m));
        let s = state(&i);
        assert_eq!(s.centre, [275.0, 200.0, 0.0]);
        // rot1 was a free-ring drag: Ry · Rx of its totals.
        let a = [-54.0, 10.5, 0.0];
        let s = State {
            matrix: s
                .matrix
                .turned(mul(&axis(1, a[1]), &axis(0, a[0])), s.centre),
            angles: a,
            centre: s.centre,
        };
        let j = with_state(&i, &s);
        assert_eq!(
            (j.rotation_x, j.rotation_y, j.rotation_z),
            (Some(-54.0), Some(10.5), None)
        );
        assert_eq!(
            (
                j.center_point_3d_x,
                j.center_point_3d_y,
                j.center_point_3d_z
            ),
            (Some(275.0), Some(200.0), None)
        );
        let t = Matrix3D::parse(j.matrix_3d.as_deref().unwrap()).unwrap().t;
        assert!(
            (t[0] * 20.0 - 92.098).abs() < 0.01 && (t[2] * 20.0 - 3825.2).abs() < 0.01,
            "{t:?}"
        );
        // State read back, then Z 100.
        let s2 = state(&j);
        assert_eq!(s2.centre, [275.0, 200.0, 0.0]);
        let k = with_state(
            &j,
            &State {
                matrix: s2.matrix.moved([0.0, 0.0, 100.0]),
                centre: [275.0, 200.0, 100.0],
                ..s2
            },
        );
        assert_eq!(k.center_point_3d_z, Some(100.0));
        let t = Matrix3D::parse(k.matrix_3d.as_deref().unwrap()).unwrap().t;
        assert!((t[2] * 20.0 - 5825.2).abs() < 0.01);
    }
}
