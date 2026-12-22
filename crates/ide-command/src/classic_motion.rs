//! Copy Motion of a classic tween, Paste Motion and Paste Motion Special onto another instance, as
//! legacy 5.5 does them (a 10-frame classic tween moving (+200, +100), scaling 1.5×, turning 30°
//! and fading to 50%, pasted onto instances scaled 0.5 × 0.8 and turned 10°).
//!
//! - Copy Motion holds the selected frames (as Copy Frames does); the first must hold a
//!   symbol instance ("For copy motion, the first selected frame should have content.").
//! - Pasting replaces the target layer's selected frames with them (as Paste Frames over a
//!   selection: one frame selected in a 10-frame span leaves its other 9 after the paste).
//!   Each keyframe's instance becomes a copy of the target's instance (its symbol, name,
//!   transformation point, 3D centre moved with it), changed as the copied keyframe is
//!   changed from the first:
//!   - X and Y position: the target's transformation point moved as the copied one moves.
//!   - Scale, rotation and skew: the copied values themselves with Override ticked,
//!     otherwise the target's scaled by (and turned by) the copied change.
//!   - Color, Filters, Blend mode: the copied keyframe's.
//!   - A property not pasted keeps the target's value throughout.
//! - Paste Motion is Paste Motion Special with everything ticked, both overrides too (the
//!   pasted tween's scale and rotation are the copied ones); the dialog opens with the eight
//!   properties ticked and both overrides not.
//!
//! Legacy 5.5 goes through Motion XML on the way, so its scales and transformation points come back
//! a hair off (0.99998 for 1, 24.95 for 25); here they are exact.

use ide_model::{Frame, Layer, element::SymbolInstance, geom::Matrix, node::Wrapped};
use ide_tween::{Affine, Parts, compose, decompose};

use crate::PageElement;
use crate::frames::Clip;

/// What Paste Motion Special pastes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flags {
    pub x: bool,
    pub y: bool,
    pub scale_x: bool,
    pub scale_y: bool,
    pub rotation: bool,
    pub color: bool,
    pub filters: bool,
    pub blend: bool,
    pub override_scale: bool,
    pub override_rotation: bool,
}

impl Default for Flags {
    /// The dialog as it opens: every property, neither override.
    fn default() -> Self {
        Self {
            x: true,
            y: true,
            scale_x: true,
            scale_y: true,
            rotation: true,
            color: true,
            filters: true,
            blend: true,
            override_scale: false,
            override_rotation: false,
        }
    }
}

impl Flags {
    /// Plain Paste Motion.
    pub const ALL: Self = Self {
        x: true,
        y: true,
        scale_x: true,
        scale_y: true,
        rotation: true,
        color: true,
        filters: true,
        blend: true,
        override_scale: true,
        override_rotation: true,
    };
}

/// The first symbol instance of `f`.
pub(crate) fn instance(f: &Frame) -> Option<&SymbolInstance> {
    f.elements
        .iter()
        .flat_map(|l| l.iter())
        .find_map(|e| match e {
            PageElement::SymbolInstance(i) => Some(i),
            _ => None,
        })
}

/// Copy Motion of frames `from..to` of `layer` (a classic tween, or any frames whose first
/// holds a symbol instance).
pub fn copy(layer: &Layer, from: u32, to: u32) -> Result<Clip, &'static str> {
    let clip = crate::frames::copy(layer, from, to.max(from + 1));
    if clip.first().and_then(instance).is_none() {
        return Err("For copy motion, the first selected frame should have content.");
    }
    Ok(clip)
}

/// The instance on `layer`'s frame `frame` (the paste's target).
pub fn target(layer: &Layer, frame: u32) -> Option<SymbolInstance> {
    layer
        .frames
        .iter()
        .flat_map(|l| l.iter())
        .find(|f| {
            let i = f.index.unwrap_or(0);
            i <= frame && frame < i + f.duration()
        })
        .and_then(instance)
        .cloned()
}

fn affine(i: &SymbolInstance) -> Affine {
    Affine::from_array(
        i.matrix
            .as_ref()
            .and_then(|w| w.get())
            .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], Matrix::values),
    )
}

pub(crate) fn tp(i: &SymbolInstance) -> (f64, f64) {
    i.transformation_point
        .as_ref()
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)))
}

/// Where `i`'s transformation point is on its timeline.
pub(crate) fn tp_stage(i: &SymbolInstance) -> (f64, f64) {
    affine(i).apply(tp(i))
}

/// `[a, b, c, d, tx, ty]` as stored: defaults left out, positions to the twip.
fn matrix(v: [f64; 6]) -> Matrix {
    let near = |x: f64, d: f64| (x - d).abs() < 1e-9;
    let tw = |x: f64| Some((x * 20.0).round() / 20.0).filter(|x| *x != 0.0);
    Matrix {
        a: (!near(v[0], 1.0)).then_some(v[0]),
        b: (!near(v[1], 0.0)).then_some(v[1]),
        c: (!near(v[2], 0.0)).then_some(v[2]),
        d: (!near(v[3], 1.0)).then_some(v[3]),
        tx: tw(v[4]),
        ty: tw(v[5]),
        ..Default::default()
    }
}

/// The pasted instance for copied keyframe instance `k`, `first` the copied tween's first.
fn pasted(
    target: &SymbolInstance,
    first: &SymbolInstance,
    k: &SymbolInstance,
    f: Flags,
) -> SymbolInstance {
    let (pt, p0, pk) = (
        decompose(&affine(target)),
        decompose(&affine(first)),
        decompose(&affine(k)),
    );
    let ratio = |a: f64, b: f64| if b.abs() < 1e-12 { 1.0 } else { a / b };
    let scale = |on: bool, t: f64, s0: f64, sk: f64| match (on, f.override_scale) {
        (false, _) => t,
        (true, true) => sk,
        (true, false) => t * ratio(sk, s0),
    };
    let skew = |t: f64, s0: f64, sk: f64| match (f.rotation, f.override_rotation) {
        (false, _) => t,
        (true, true) => sk,
        (true, false) => t + (sk - s0),
    };
    let parts = Parts {
        scale_x: scale(f.scale_x, pt.scale_x, p0.scale_x, pk.scale_x),
        scale_y: scale(f.scale_y, pt.scale_y, p0.scale_y, pk.scale_y),
        skew_x: skew(pt.skew_x, p0.skew_x, pk.skew_x),
        skew_y: skew(pt.skew_y, p0.skew_y, pk.skew_y),
    };
    let (a, b, c, d) = compose(&parts);
    let (t0, s0, sk) = (tp_stage(target), tp_stage(first), tp_stage(k));
    let at = (
        t0.0 + if f.x { sk.0 - s0.0 } else { 0.0 },
        t0.1 + if f.y { sk.1 - s0.1 } else { 0.0 },
    );
    let (lx, ly) = tp(target);
    let (tx, ty) = (at.0 - (a * lx + c * ly), at.1 - (b * lx + d * ly));
    let mut out = target.clone();
    let mx = matrix([a, b, c, d, tx, ty]);
    let Affine {
        tx: old_tx,
        ty: old_ty,
        ..
    } = affine(target);
    let [.., new_tx, new_ty] = mx.values();
    if let Some(x) = &mut out.center_point_3d_x {
        *x += new_tx - old_tx;
    }
    if let Some(y) = &mut out.center_point_3d_y {
        *y += new_ty - old_ty;
    }
    out.matrix = Some(Wrapped::new("matrix", mx));
    out.selected = None;
    if f.color {
        out.color = k.color.clone();
    }
    if f.filters {
        out.filters = k.filters.clone();
    }
    if f.blend {
        out.blend_mode = k.blend_mode.clone();
    }
    out
}

/// `clip` (from [`copy`]) as pasted onto `target` with `flags` (`None`: the copied
/// instances as they are): each keyframe's instance replaced.
pub fn paste_clip(clip: &Clip, target: Option<&SymbolInstance>, flags: Flags) -> Clip {
    let Some(first) = clip.first().and_then(instance).cloned() else {
        return clip.clone();
    };
    paste_from(clip, &first, target.unwrap_or(&first), flags)
}

/// `clip` pasted onto `target`, changed as each keyframe's instance is from `first`.
pub(crate) fn paste_from(
    clip: &Clip,
    first: &SymbolInstance,
    target: &SymbolInstance,
    flags: Flags,
) -> Clip {
    clip.iter()
        .map(|f| {
            let mut f = f.clone();
            for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
                if let PageElement::SymbolInstance(i) = e {
                    *i = pasted(target, first, i, flags);
                    break;
                }
            }
            f
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(m: [f64; 6], tp: (f64, f64)) -> SymbolInstance {
        let mut i = SymbolInstance {
            library_item_name: Some("Box".into()),
            ..Default::default()
        };
        i.matrix = Some(Wrapped::new("matrix", matrix(m)));
        i.transformation_point = Some(Wrapped::new(
            "transformationPoint",
            ide_model::geom::Point {
                x: Some(tp.0),
                y: Some(tp.1),
                ..Default::default()
            },
        ));
        i
    }

    fn vals(i: &SymbolInstance) -> [f64; 6] {
        let m = affine(i);
        [m.a, m.b, m.c, m.d, m.tx, m.ty]
    }

    fn close(a: [f64; 6], b: [f64; 6], tol: [f64; 2]) {
        for k in 0..6 {
            let t = if k < 4 { tol[0] } else { tol[1] };
            assert!((a[k] - b[k]).abs() <= t, "{a:?} vs {b:?}");
        }
    }

    /// The probe's source tween and target (`s.txt`), and legacy 5.5's results (`d2.txt`).
    #[test]
    fn as_legacy() {
        let first = inst([1.0, 0.0, 0.0, 1.0, 75.0, 85.0], (25.0, 15.0));
        let last = inst(
            [1.299038, 0.75, -0.75, 1.299038, 278.8, 161.75],
            (25.0, 15.0),
        );
        let tgt = inst(
            [0.492401, 0.086823, -0.138916, 0.787827, 89.75, 286.0],
            (25.05, 15.0),
        );
        let go = |f: Flags| {
            (
                vals(&pasted(&tgt, &first, &first, f)),
                vals(&pasted(&tgt, &first, &last, f)),
            )
        };
        // Paste Motion (T0).
        let (a, b) = go(Flags::ALL);
        close(a, [1.0, 0.0, 0.0, 1.0, 75.0, 285.0], [2e-5, 0.1]);
        close(
            b,
            [1.29889, 0.74994, -0.74994, 1.29889, 278.75, 361.85],
            [2e-4, 0.25],
        );
        // Paste Motion Special as it opens (T1, its target at x 239.8).
        let t1 = inst(
            [0.492401, 0.086823, -0.138916, 0.787827, 239.8, 286.0],
            (25.0, 15.0),
        );
        let f = Flags::default();
        close(
            vals(&pasted(&t1, &first, &first, f)),
            [0.492386, 0.086807, -0.138931, 0.787811, 239.8, 286.05],
            [2e-4, 0.25],
        );
        close(
            vals(&pasted(&t1, &first, &last, f)),
            [0.574509, 0.482101, -0.771271, 0.919144, 447.25, 374.2],
            [2e-4, 0.25],
        );
        // No X, rotation or colour; scale overridden (T2, at x 389.8).
        let t2 = inst(
            [0.492401, 0.086823, -0.138916, 0.787827, 389.8, 286.0],
            (25.0, 15.0),
        );
        let f = Flags {
            x: false,
            rotation: false,
            color: false,
            override_scale: true,
            ..Flags::default()
        };
        close(
            vals(&pasted(&t2, &first, &first, f)),
            [0.984772, 0.173645, -0.17363, 0.984772, 378.1, 280.95],
            [2e-4, 0.25],
        );
        let mut faded = last.clone();
        faded.color = Some(Wrapped::new(
            "color",
            ide_model::geom::ColorTransform {
                alpha_multiplier: Some(0.5),
                ..Default::default()
            },
        ));
        let p = pasted(&t2, &first, &faded, f);
        assert!(p.color.is_none());
        close(
            vals(&p),
            [1.477203, 0.260483, -0.260452, 1.477203, 367.2, 371.45],
            [2e-4, 0.25],
        );
        assert!(pasted(&t2, &first, &faded, Flags::ALL).color.is_some());
    }
}
