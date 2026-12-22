//! Properties for a selected motion tween span, as legacy 5.5 edits them:
//!
//! - ROTATION: the `Rotation_Z` keyframe at the span's last frame, ±(360·times + degrees),
//!   clockwise positive; no rotation removes that keyframe.
//! - PATH: the bounds of the path the instance's registration point follows, on the stage.
//!   X and Y move the whole tween (the instance at its first frame); W and H scale the path
//!   about its left and top.
//! - Sync graphic symbols: `motionTweenSync` and keyMode's 0x800.

use crate::{Command, Error, FramePath};
use ide_model::Document;

/// Which way ROTATION's Direction turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    None,
    Cw,
    Ccw,
}

/// ROTATION as the panel shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotation {
    pub times: u32,
    /// Degrees past the whole turns, 0 ≤ degrees < 360.
    pub degrees: f64,
    pub direction: Direction,
}

impl Rotation {
    /// The panel's fields for a turn of `total` degrees.
    pub fn of(total: f64) -> Self {
        let a = total.abs();
        let times = (a / 360.0 + 1e-9).floor();
        let degrees = (a - times * 360.0).max(0.0);
        let degrees = if degrees < 1e-9 { 0.0 } else { degrees };
        Self {
            times: times as u32,
            degrees,
            direction: if a < 1e-9 {
                Direction::None
            } else if total > 0.0 {
                Direction::Cw
            } else {
                Direction::Ccw
            },
        }
    }

    /// The turn in degrees (clockwise positive). A count or angle typed with Direction none turns
    /// clockwise (legacy 5.5 picks CW).
    pub fn total(&self) -> f64 {
        let a = f64::from(self.times) * 360.0 + self.degrees;
        match self.direction {
            Direction::Ccw => -a,
            _ => a,
        }
    }

    /// Direction changed in the panel: none clears the turn; CW or CCW from none is one turn,
    /// otherwise the same turn the other way.
    pub fn with_direction(self, d: Direction) -> Self {
        match d {
            Direction::None => Self::of(0.0),
            _ if self.direction == Direction::None => Self {
                times: 1,
                degrees: 0.0,
                direction: d,
            },
            _ => Self {
                direction: d,
                ..self
            },
        }
    }

    /// A count or angle typed: with Direction none the turn is clockwise.
    pub fn typed(times: u32, degrees: f64, d: Direction) -> Self {
        let d = if d == Direction::None {
            Direction::Cw
        } else {
            d
        };
        Self::of(
            Self {
                times,
                degrees: degrees.max(0.0),
                direction: d,
            }
            .total(),
        )
    }
}

fn frame<'a>(doc: &'a Document, fp: &FramePath) -> Option<&'a ide_model::Frame> {
    crate::frame_ref_pub(doc, fp)
}

/// The span's last frame (offset from its first).
fn last(doc: &Document, fp: &FramePath) -> Option<u32> {
    let f = frame(doc, fp)?;
    Some(f.duration.unwrap_or(1).max(1) - 1)
}

/// The tween's turn over the span: `Rotation_Z` at its last frame less at its first.
pub fn rotation(doc: &Document, fp: &FramePath) -> f64 {
    let (Some(f), Some(end)) = (frame(doc, fp), last(doc, fp)) else {
        return 0.0;
    };
    let Some(m) = ide_tween::xfl::motion_object(f) else {
        return 0.0;
    };
    let v = |t: u32| m.value("Rotation_Z", f64::from(t)).unwrap_or(0.0);
    // To the motion XML's precision (the curve's arithmetic leaves 764.9999…).
    ((v(end) - v(0)) * 1e4).round() / 1e4 + 0.0
}

/// Sets the tween's turn (degrees, clockwise positive): the `Rotation_Z` keyframe at the
/// last frame, removed for no turn.
pub fn set_rotation(doc: &Document, fp: &FramePath, total: f64) -> Result<Command, Error> {
    let end = last(doc, fp).ok_or(Error::NoElement)?;
    if end == 0 {
        return Err(Error::Unsupported);
    }
    let f = frame(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let start = m.value("Rotation_Z", 0.0).unwrap_or(0.0);
    let keyed = m.property("Rotation_Z").is_some_and(|p| {
        p.keyframes
            .iter()
            .any(|k| (k.time - f64::from(end)).abs() < 1e-6)
    });
    if total.abs() < 1e-9 {
        if keyed {
            return crate::motion::unkey(doc, fp, end, "Rotation_Z");
        }
        return Ok(Command::Batch(Vec::new()));
    }
    crate::motion::key(doc, fp, end, &[("Rotation_Z", start + total)])
}

/// The path's bounds on the stage: (x, y, w, h) of the transformation point's path (its
/// position at the first frame when the instance doesn't move).
///
/// PATH shows W and H as [`shown_size`].
pub fn path_bounds(doc: &Document, fp: &FramePath) -> Option<(f64, f64, f64, f64)> {
    let f = frame(doc, fp)?;
    let m0 = f
        .elements
        .iter()
        .flat_map(|l| l.iter())
        .next()
        .and_then(crate::element_matrix)?;
    // The transformation point's path (a box registered at its top left, 50, 100, its
    // transformation point at its centre: X 80, Y 130).
    let at = crate::ElementPath {
        timeline: fp.timeline.clone(),
        layer: fp.layer,
        keyframe: fp.keyframe,
        element: vec![0],
    };
    let (tx, ty) = crate::transform::transformation_point(doc, &at).unwrap_or((m0[4], m0[5]));
    let Some(m) = ide_tween::xfl::motion_object(f) else {
        return Some((tx, ty, 0.0, 0.0));
    };
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for s in crate::motion_path::segments(&m) {
        for k in 0..=64 {
            let (x, y) = s.eval(f64::from(k) / 64.0);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    Some((tx + x0, ty + y0, x1 - x0, y1 - y0))
}

/// The selected path's centre for Free Transform and Modify ▸ Transform: its bounds' midpoint in
/// whole twips, rounded down (80 … 279.95 → 179.95).
pub fn path_centre(doc: &Document, fp: &FramePath) -> Option<(f64, f64)> {
    let (x, y, w, h) = path_bounds(doc, fp)?;
    let tw = |v: f64| (v * 20.0).round() as i64;
    let mid = |a: f64, b: f64| (tw(a) + tw(b)).div_euclid(2) as f64 / 20.0;
    Some((mid(x, x + w), mid(y, y + h)))
}

/// The selected path transformed by `l` (a, b, c, d: x' = a·x + c·y, y' = b·x + d·y) about stage
/// point `about`: its keys and handles, and the tween's start moved to match, all in whole twips;
/// the instance itself isn't turned or skewed (Rotate 90° CW, Scale and Rotate 30°, a Free
/// Transform skew and rotation).
pub fn transform_path(
    doc: &Document,
    fp: &FramePath,
    l: [f64; 4],
    about: (f64, f64),
) -> Result<Command, Error> {
    let (ox, oy, _, _) = path_bounds(doc, fp).ok_or(Error::NoElement)?;
    // The start: the transformation point, where the path's offsets are measured from.
    let (minx, miny) = {
        let f = frame(doc, fp).ok_or(Error::NoElement)?;
        let m = ide_tween::xfl::motion_object(f);
        let mut lo = (0.0f64, 0.0f64);
        for s in m.iter().flat_map(crate::motion_path::segments) {
            for k in 0..=64 {
                let (x, y) = s.eval(f64::from(k) / 64.0);
                lo = (lo.0.min(x), lo.1.min(y));
            }
        }
        lo
    };
    let start = (ox - minx, oy - miny);
    let tw = |v: f64| ((v * 20.0 * 1e6).round() / 1e6).round() / 20.0;
    let (rx, ry) = (start.0 - about.0, start.1 - about.1);
    let to = (
        about.0 + tw(l[0] * rx + l[2] * ry),
        about.1 + tw(l[1] * rx + l[3] * ry),
    );
    let mut d = doc.clone();
    let mut cmds = Vec::new();
    let c = crate::motion::edit_core(&d, fp, |core| {
        crate::motion_path::transform_core(core, l);
        Ok(())
    })?;
    crate::apply(&mut d, &c)?;
    cmds.push(c);
    let (dx, dy) = (to.0 - start.0, to.1 - start.1);
    if dx.abs() > 1e-9 || dy.abs() > 1e-9 {
        let mut base = frame(&d, fp)
            .and_then(|f| f.elements.iter().flat_map(|l| l.iter()).next())
            .and_then(crate::element_matrix)
            .ok_or(Error::NoElement)?;
        base[4] = tw(base[4] + dx);
        base[5] = tw(base[5] + dy);
        let c = crate::motion::edit(&d, fp, 0, crate::motion::Change::Move(base))?;
        crate::apply(&mut d, &c)?;
        cmds.push(c);
    }
    Ok(Command::Batch(cmds))
}

/// W or H as PATH shows it: whole pixels, rounded down (199.95 → 199), and 1 for a path with no
/// extent (greyed).
pub fn shown_size(v: f64) -> f64 {
    if v <= 1e-9 { 1.0 } else { (v + 1e-6).floor() }
}

/// PATH's fields set: X and Y move the tween (legacy 5.5's "Move"), W and H scale the path about
/// its left and top ("Scale"). `None` leaves a field.
pub fn set_path_bounds(
    doc: &Document,
    fp: &FramePath,
    x: Option<f64>,
    y: Option<f64>,
    w: Option<f64>,
    h: Option<f64>,
) -> Result<Command, Error> {
    let (bx, by, bw, bh) = path_bounds(doc, fp).ok_or(Error::NoElement)?;
    let mut d = doc.clone();
    let mut cmds = Vec::new();
    let (sx, sy) = (
        w.filter(|_| bw > 1e-9).map_or(1.0, |w| w.max(0.0) / bw),
        h.filter(|_| bh > 1e-9).map_or(1.0, |h| h.max(0.0) / bh),
    );
    if (sx - 1.0).abs() > 1e-12 || (sy - 1.0).abs() > 1e-12 {
        let c = crate::motion::edit_core(&d, fp, |core| {
            crate::motion_path::transform_core(core, [sx, 0.0, 0.0, sy]);
            Ok(())
        })?;
        crate::apply(&mut d, &c)?;
        cmds.push(c);
    }
    // Where the path's left and top are now; then the move to the wanted place.
    let (nx, ny, _, _) = path_bounds(&d, fp).ok_or(Error::NoElement)?;
    let (dx, dy) = (x.unwrap_or(bx) - nx, y.unwrap_or(by) - ny);
    if dx.abs() > 1e-9 || dy.abs() > 1e-9 {
        let mut base = frame(&d, fp)
            .and_then(|f| f.elements.iter().flat_map(|l| l.iter()).next())
            .and_then(crate::element_matrix)
            .ok_or(Error::NoElement)?;
        base[4] += dx;
        base[5] += dy;
        let c = crate::motion::edit(&d, fp, 0, crate::motion::Change::Move(base))?;
        crate::apply(&mut d, &c)?;
        cmds.push(c);
    }
    Ok(Command::Batch(cmds))
}

/// Whether OPTIONS' Sync graphic symbols is ticked.
pub fn sync(doc: &Document, fp: &FramePath) -> bool {
    frame(doc, fp).is_some_and(|f| f.motion_tween_sync == Some(true))
}

/// Ticks or clears Sync graphic symbols (legacy 5.5: `motionTweenSync="true"` and keyMode 0x800,
/// the attribute dropped when off).
pub fn set_sync(doc: &Document, fp: &FramePath, on: bool) -> Result<Command, Error> {
    let mut ls = crate::motion::layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let f = l
        .frames
        .as_mut()
        .and_then(|fr| fr.iter_mut().nth(fp.keyframe))
        .ok_or(Error::NoElement)?;
    f.motion_tween_sync = on.then_some(true);
    let k = f.key_mode.unwrap_or(crate::frames::KEY_PLAIN);
    f.key_mode = Some(if on { k | 0x800 } else { k & !0x800 });
    Ok(crate::motion::command(&fp.timeline, ls))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_fields_as_legacy() {
        // The probe's table.
        let r = Rotation::of(765.0);
        assert_eq!((r.times, r.degrees, r.direction), (2, 45.0, Direction::Cw));
        assert_eq!(Rotation::of(-45.0).direction, Direction::Ccw);
        assert_eq!(Rotation::of(-45.0).times, 0);
        assert_eq!(Rotation::of(0.0).direction, Direction::None);
        let r = Rotation::typed(0, 400.0, Direction::None);
        assert_eq!((r.times, r.degrees, r.direction), (1, 40.0, Direction::Cw));
        assert_eq!(r.total(), 400.0);
        assert_eq!(Rotation::typed(2, 0.0, Direction::None).total(), 720.0);
        assert_eq!(Rotation::typed(2, 45.0, Direction::Ccw).total(), -765.0);
        assert_eq!(
            Rotation::of(0.0).with_direction(Direction::Ccw).total(),
            -360.0
        );
        assert_eq!(
            Rotation::of(765.0).with_direction(Direction::None).total(),
            0.0
        );
        assert_eq!(
            Rotation::of(765.0).with_direction(Direction::Ccw).total(),
            -765.0
        );
    }
}
