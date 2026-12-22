//! Classic tweens on the XFL model: the instance a keyframe's tween shows at a frame.

use ide_model::PageElement;
use ide_model::geom::ColorTransform;
use ide_model::style::Filter;

/// The instance of a classic tween `offset` frames into keyframe `f` of `layer`: its matrix
/// and colour interpolated towards the next keyframe's, along the stroke on `guide` (the
/// layer's motion guide) if there is one. `None` when the tween doesn't apply (no next
/// keyframe, or not one symbol instance at each end), so the keyframe is drawn as is.
pub fn classic_tween(
    layer: &ide_model::Layer,
    guide: Option<&ide_model::Layer>,
    f: &ide_model::Frame,
    offset: u32,
) -> Option<ide_model::SymbolInstance> {
    let start = f.index.unwrap_or(0);
    let next = layer
        .frames
        .iter()
        .flat_map(|l| l.iter())
        .find(|n| n.index.unwrap_or(0) == start + f.duration())?;
    let one = |fr: &ide_model::Frame| {
        let mut it = fr.elements.iter().flat_map(|l| l.iter());
        match (it.next(), it.next()) {
            (Some(PageElement::SymbolInstance(i)), None) => Some(i.clone()),
            _ => None,
        }
    };
    let (mut a, b) = (one(f)?, one(next)?);
    let affine = |i: &ide_model::SymbolInstance| {
        i.matrix
            .as_ref()
            .and_then(|w| w.get())
            .map_or(crate::Affine::IDENTITY, |m| {
                crate::Affine::from_array(m.values())
            })
    };
    let pivots = [&a, &b].map(|i| {
        (i.transformation_point.as_ref())
            .and_then(|w| w.get())
            .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)))
    });
    let settings = classic_settings(f);
    let t = f64::from(offset) / f64::from(f.duration());
    let (m0, m1) = (affine(&a), affine(&b));
    let m = guide
        .and_then(|g| guide_paths(g, start))
        .and_then(|g| crate::classic_guided(&m0, &m1, pivots, t, &settings, &g))
        .unwrap_or_else(|| crate::classic(&m0, &m1, pivots, t, &settings));
    let mut mx = ide_model::geom::Matrix::default();
    (mx.a, mx.b, mx.c, mx.d, mx.tx, mx.ty) = (
        Some(m.a),
        Some(m.b),
        Some(m.c),
        Some(m.d),
        Some(m.tx),
        Some(m.ty),
    );
    a.matrix = Some(ide_model::node::Wrapped::new("matrix", mx));
    let c0 = color_terms(a.color.as_ref().and_then(|w| w.get()));
    let c1 = color_terms(b.color.as_ref().and_then(|w| w.get()));
    if c0 != c1 {
        let v = crate::lerp_color(&c0, &c1, settings.k(crate::Group::Color, t));
        let mut ct = ColorTransform::default();
        (
            ct.red_multiplier,
            ct.green_multiplier,
            ct.blue_multiplier,
            ct.alpha_multiplier,
        ) = (Some(v[0]), Some(v[1]), Some(v[2]), Some(v[3]));
        (
            ct.red_offset,
            ct.green_offset,
            ct.blue_offset,
            ct.alpha_offset,
        ) = (Some(v[4]), Some(v[5]), Some(v[6]), Some(v[7]));
        a.color = Some(ide_model::node::Wrapped::new("color", ct));
    }
    let list = |i: &ide_model::SymbolInstance| -> Vec<Filter> {
        i.filters.iter().flat_map(|l| l.iter()).cloned().collect()
    };
    let (f0, f1) = (list(&a), list(&b));
    if !(f0.is_empty() && f1.is_empty()) {
        let k = settings.k(crate::Group::Filters, t);
        let now = crate::filters::between(&f0, &f1, k);
        a.filters = list_of(now);
    }
    Some(a)
}

fn list_of(filters: Vec<Filter>) -> Option<ide_model::node::List<Filter>> {
    (!filters.is_empty()).then(|| {
        let mut l = ide_model::node::List::new("filters");
        filters.into_iter().for_each(|f| l.push(f));
        l
    })
}

/// Makes the filter lists of each classic tween's two keyframes alike ([`crate::filters::align`]),
/// as legacy 5.5 does before it publishes. Whether any changed.
pub fn align_filters(layer: &mut ide_model::Layer) -> bool {
    let mut changed = false;
    let Some(frames) = &mut layer.frames else {
        return false;
    };
    let mut frames: Vec<_> = frames.iter_mut().collect();
    for i in 1..frames.len() {
        let (before, after) = frames.split_at_mut(i);
        let (f, next) = (&mut *before[i - 1], &mut *after[0]);
        if f.tween_type.as_deref() != Some("motion") {
            continue;
        }
        fn one(f: &mut ide_model::Frame) -> Option<&mut ide_model::SymbolInstance> {
            let mut it = f.elements.iter_mut().flat_map(|l| l.iter_mut());
            match (it.next(), it.next()) {
                (Some(PageElement::SymbolInstance(i)), None) => Some(i),
                _ => None,
            }
        }
        let (Some(a), Some(b)) = (one(f), one(next)) else {
            continue;
        };
        let list = |i: &ide_model::SymbolInstance| -> Vec<Filter> {
            i.filters.iter().flat_map(|l| l.iter()).cloned().collect()
        };
        let (f0, f1) = (list(a), list(b));
        let (x, y) = crate::filters::align(&f0, &f1);
        if x.len() != f0.len() {
            a.filters = list_of(x);
            changed = true;
        }
        if y.len() != f1.len() {
            b.filters = list_of(y);
            changed = true;
        }
    }
    changed
}

/// A classic tween keyframe's settings: rotation, scaling, and its ease (custom curves
/// when `hasCustomEase` is on).
pub fn classic_settings(f: &ide_model::Frame) -> crate::Classic {
    crate::Classic {
        rotate: crate::Rotate::from_xfl(
            f.motion_tween_rotate.as_deref(),
            f.motion_tween_rotate_times,
        ),
        scale: f.motion_tween_scale.unwrap_or(true),
        ease: f.acceleration.unwrap_or(0),
        orient: f.motion_tween_orient_to_path == Some(true),
        custom: (f.has_custom_ease == Some(true)).then(|| {
            crate::CustomEase::from_curves(&f.custom_eases, f.use_single_ease_curve.unwrap_or(true))
        }),
    }
}

/// The strokes on a guide layer at `frame`, as paths (pixels). One in a group doesn't count.
fn guide_paths(layer: &ide_model::Layer, frame: u32) -> Option<Vec<crate::Guide>> {
    let f = layer.frames.iter().flat_map(|l| l.iter()).find(|f| {
        let i = f.index.unwrap_or(0);
        i <= frame && frame < i + f.duration()
    })?;
    let px = |p: ide_xfl::edges::Point| (p.x.twips() / 20.0, p.y.twips() / 20.0);
    let mut segs = Vec::new();
    for e in f.elements.iter().flat_map(|l| l.iter()) {
        let PageElement::Shape(sh) = e else { continue };
        for edge in sh.edges.iter().flat_map(|l| l.iter()) {
            if edge.stroke_style.unwrap_or(0) == 0 {
                continue;
            }
            let Some(Ok(cmds)) = edge.edges.as_deref().map(ide_xfl::edges::parse) else {
                continue;
            };
            for sg in ide_xfl::edges::segments(&cmds) {
                segs.push((px(sg.from), sg.ctrl.map(px), px(sg.to)));
            }
        }
    }
    Some(crate::Guide::paths(&segs))
}

/// Snap (`motionTweenSnap`): legacy 5.5 puts the instance of each such classic tween's first
/// keyframe on the guide as it opens the file ([`snap_frame`]). Whether any moved.
pub fn snap_to_guide(layer: &mut ide_model::Layer, guide: &ide_model::Layer) -> bool {
    let mut changed = false;
    for f in layer.frames.iter_mut().flat_map(|l| l.iter_mut()) {
        changed |= snap_frame(f, guide);
    }
    changed
}

/// A classic tween's first keyframe with Snap put on its motion guide: its transformation point on
/// the nearest point, however far, in whole twips. A move straight across, up or down isn't made,
/// nor one of about a twip; the second keyframe stays. Whether it moved.
pub fn snap_frame(f: &mut ide_model::Frame, guide: &ide_model::Layer) -> bool {
    if f.tween_type.as_deref() != Some("motion") || f.motion_tween_snap != Some(true) {
        return false;
    }
    let Some(paths) = guide_paths(guide, f.index.unwrap_or(0)) else {
        return false;
    };
    let mut it = f.elements.iter_mut().flat_map(|l| l.iter_mut());
    let (Some(PageElement::SymbolInstance(i)), None) = (it.next(), it.next()) else {
        return false;
    };
    let pivot = (i.transformation_point.as_ref())
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
    let m = (i.matrix.as_ref())
        .and_then(|w| w.get())
        .map_or(crate::Affine::IDENTITY, |m| {
            crate::Affine::from_array(m.values())
        });
    let p = m.apply(pivot);
    let Some((g, (d, at))) = paths
        .iter()
        .map(|g| (g, g.nearest(p)))
        .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
    else {
        return false;
    };
    let to = g.point_at(at);
    let (dx, dy) = (to.0 - p.0, to.1 - p.1);
    if d <= 0.051 || dx.abs() < 1e-3 || dy.abs() < 1e-3 {
        return false;
    }
    let twip = |v: f64| (v * 20.0).round() / 20.0;
    let mut mx = (i.matrix.as_ref().and_then(|w| w.get()).cloned()).unwrap_or_default();
    mx.tx = Some(twip(m.tx + dx));
    mx.ty = Some(twip(m.ty + dy));
    i.matrix = Some(ide_model::node::Wrapped::new("matrix", mx));
    true
}

/// A colour effect as eight terms: multipliers (1 = unchanged) and offsets, each red, green,
/// blue, alpha. No effect gives the identity.
pub fn color_terms(t: Option<&ColorTransform>) -> [f64; 8] {
    let Some(t) = t else {
        return [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    };
    let mut v = [
        t.red_multiplier.unwrap_or(1.0),
        t.green_multiplier.unwrap_or(1.0),
        t.blue_multiplier.unwrap_or(1.0),
        t.alpha_multiplier.unwrap_or(1.0),
        t.red_offset.unwrap_or(0.0),
        t.green_offset.unwrap_or(0.0),
        t.blue_offset.unwrap_or(0.0),
        t.alpha_offset.unwrap_or(0.0),
    ];
    if let Some(b) = t.brightness {
        v[..3].fill(1.0 - b.abs());
        v[4..7].fill(if b > 0.0 { b * 255.0 } else { 0.0 });
    } else if let Some(tm) = t.tint_multiplier {
        let c = t
            .tint_color
            .as_deref()
            .and_then(|h| h.strip_prefix('#'))
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .unwrap_or(0);
        v[..3].fill(1.0 - tm);
        v[4..7].copy_from_slice(&[c >> 16, c >> 8, c].map(|x| f64::from(x & 0xff) * tm));
    }
    v
}

/// A frame's motion tween (`<motionObjectXML>`), if it is a motion tween's span.
pub fn motion_object(f: &ide_model::Frame) -> Option<crate::motion::Motion> {
    if f.tween_type.as_deref() != Some("motion object") && f.is_motion_object != Some(true) {
        return None;
    }
    crate::motion::parse(f.motion_object.as_ref()?)
}

/// The target of motion tween span `f` `offset` frames in: a symbol instance ([`motion_tween`]), or
/// a text field, which the motion moves, turns, scales and filters but doesn't colour.
pub fn motion_target(f: &ide_model::Frame, offset: u32) -> Option<PageElement> {
    let mut it = f.elements.iter().flat_map(|l| l.iter());
    let (Some(PageElement::Text(text)), None) = (it.next(), it.next()) else {
        return motion_tween(f, offset).map(PageElement::SymbolInstance);
    };
    let m = motion_object(f)?;
    let t = f64::from(offset);
    let mut text = text.clone();
    text.matrix = moved(
        &m,
        text.matrix.as_ref(),
        text.transformation_point.as_ref(),
        t,
    );
    // Legacy 5.5 saves the filters of a tweened text field in the motion only.
    if text.filters.as_ref().is_none_or(|l| l.items.is_empty()) {
        text.filters = filters_of(&m);
    }
    if let Some(list) = &mut text.filters {
        animate_filters(&m, list, t);
    }
    Some(PageElement::Text(text))
}

/// Whether span `f` shows its target other than as stored `offset` frames in: after its first
/// frame, a text field whose filters are in the motion from there, and a 3D tween turned or
/// moved in depth at its first frame (which only its keys have).
pub fn is_posed(f: &ide_model::Frame, offset: u32) -> bool {
    let turned = || {
        motion_object(f).is_some_and(|m| {
            ["Rotation_X", "Rotation_Y", "Rotation_Z", "Motion_Z"]
                .iter()
                .any(|id| m.value(id, 0.0).is_some_and(|v| v != 0.0))
        })
    };
    let first = || f.elements.iter().flat_map(|l| l.iter()).next();
    offset > 0
        || (matches!(first(), Some(PageElement::SymbolInstance(i)) if i.matrix_3d.is_some())
            && turned())
        || (f.motion_object.is_some()
            && f.elements.iter().flat_map(|l| l.iter()).next().is_some_and(
                |e| matches!(e, PageElement::Text(t) if t.filters.as_ref().is_none_or(|l| l.items.is_empty())),
            ))
}

/// The filters a motion has values for, with their defaults.
fn filters_of(m: &crate::motion::Motion) -> Option<ide_model::List<ide_model::style::Filter>> {
    use ide_model::XmlNode;
    let mut list = ide_model::List::new("filters");
    for i in 0.. {
        let Some(p) = m.properties.iter().find(|p| p.filter == Some(i)) else {
            break;
        };
        let name = match p.id.split('_').next()? {
            "AdjColor" => "AdjustColorFilter".to_owned(),
            n => format!("{n}Filter"),
        };
        let x = ide_xfl::xml::Element::new(&name);
        list.items
            .push(ide_model::Item::Typed(ide_model::style::Filter::from_xml(
                &x,
            )));
    }
    (!list.items.is_empty()).then_some(list)
}

/// The matrix `base` with transformation point `pivot` has `t` frames into motion `m`.
fn moved(
    m: &crate::motion::Motion,
    base: Option<&ide_model::node::Wrapped<ide_model::geom::Matrix>>,
    pivot: Option<&ide_model::node::Wrapped<ide_model::geom::Point>>,
    t: f64,
) -> Option<ide_model::node::Wrapped<ide_model::geom::Matrix>> {
    let base = base.and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let pivot = pivot
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
    let [a, b, c, d, tx, ty] = m.matrix(base, pivot, t);
    let mut mx = ide_model::geom::Matrix::default();
    (mx.a, mx.b, mx.c, mx.d, mx.tx, mx.ty) =
        (Some(a), Some(b), Some(c), Some(d), Some(tx), Some(ty));
    Some(ide_model::node::Wrapped::new("matrix", mx))
}

/// The instance of motion tween span `f` `offset` frames in: its matrix, colour effect and
/// filters as the motion has them then. `None` when `f` isn't a motion tween's span or
/// doesn't hold one symbol instance.
pub fn motion_tween(f: &ide_model::Frame, offset: u32) -> Option<ide_model::SymbolInstance> {
    let m = motion_object(f)?;
    let mut it = f.elements.iter().flat_map(|l| l.iter());
    let mut inst = match (it.next(), it.next()) {
        (Some(PageElement::SymbolInstance(i)), None) => i.clone(),
        _ => return None,
    };
    let t = f64::from(offset);
    // A 3D tween: the keyframe's matrix3D, no <matrix>, the transformation point in its parent's
    // coordinates.
    if let Some(m3) = inst
        .matrix_3d
        .as_deref()
        .and_then(ide_model::three_d::Matrix3D::parse)
    {
        inst.matrix_3d = Some(three_d_frame(&m, &inst, &m3, t).write());
        inst.matrix = None;
        return Some(finish(&m, inst, t));
    }
    inst.matrix = moved(
        &m,
        inst.matrix.as_ref(),
        inst.transformation_point.as_ref(),
        t,
    );
    Some(finish(&m, inst, t))
}

/// What a 3D tween's keyframe instance comes to, its `matrix3D` `m3` after its `<matrix>` (a scaled
/// clip's keeps the scale there, its transformation point in the coordinates before it.fla and
/// d3e.fla): the whole matrix, the transformation point in the instance's own coordinates, and
/// where that is in 3D.
pub fn three_d_base(
    inst: &ide_model::SymbolInstance,
    m3: &ide_model::three_d::Matrix3D,
) -> (ide_model::three_d::Matrix3D, (f64, f64), [f64; 3]) {
    let [a, b, c, d, tx, ty] = inst.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let whole = m3.after_2d([a, b, c, d, tx, ty]);
    // Where the transformation point is in the parent, which the keyframe has for a 3D tween.
    let (w, t) = (&whole.r, &whole.t);
    let det = w[0][0] * w[1][1] - w[0][1] * w[1][0];
    let pivot = inst
        .transformation_point
        .as_ref()
        .and_then(|p| p.get())
        .filter(|_| det.abs() > 1e-12)
        .map_or((0.0, 0.0), |p| {
            let (px, py) = (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0));
            let (x, y) = (a * px + c * py + tx - t[0], b * px + d * py + ty - t[1]);
            (
                (w[1][1] * x - w[1][0] * y) / det,
                (w[0][0] * y - w[0][1] * x) / det,
            )
        });
    let at = [0, 1, 2].map(|j| w[0][j] * pivot.0 + w[1][j] * pivot.1 + t[j]);
    (whole, pivot, at)
}

/// A 3D tween's matrix at `t` (frames): the 2D tween (scale, skew, Rotation_Z, the path) on the
/// keyframe matrix's flat part, then Rotation_X, Y and Z about the transformation point (`Rx · Ry ·
/// Rz`, as the Transform panel), then the depth plus Motion_Z. Legacy
/// 5.5's frames matched to the pixel.
fn three_d_frame(
    m: &crate::motion::Motion,
    inst: &ide_model::SymbolInstance,
    m3: &ide_model::three_d::Matrix3D,
    t: f64,
) -> ide_model::three_d::Matrix3D {
    use ide_model::three_d::{Matrix3D, axis, mul};
    let (whole, pivot, at) = three_d_base(inst, m3);
    let r = &whole.r;
    let base = [r[0][0], r[0][1], r[1][0], r[1][1], whole.t[0], whole.t[1]];
    let [la, lb, lc, ld, ltx, lty] = m.matrix_turned(base, pivot, t, false);
    let p = (
        la * pivot.0 + lc * pivot.1 + ltx,
        lb * pivot.0 + ld * pivot.1 + lty,
    );
    let rx = m.value("Rotation_X", t).unwrap_or(0.0);
    let ry = m.value("Rotation_Y", t).unwrap_or(0.0);
    let z = at[2] + m.value("Motion_Z", t).unwrap_or(0.0);
    let rz = m.value("Rotation_Z", t).unwrap_or(0.0);
    let rot = mul(&mul(&axis(0, rx), &axis(1, ry)), &axis(2, rz));
    let row =
        |v: [f64; 3]| [0, 1, 2].map(|j| v[0] * rot[0][j] + v[1] * rot[1][j] + v[2] * rot[2][j]);
    let off = row([ltx - p.0, lty - p.1, 0.0]);
    Matrix3D {
        r: [row([la, lb, 0.0]), row([lc, ld, 0.0]), rot[2]],
        t: [off[0] + p.0, off[1] + p.1, off[2] + z],
    }
}

/// The colour effect and filters of motion `m` at `t` on the tweened instance.
fn finish(
    m: &crate::motion::Motion,
    mut inst: ide_model::SymbolInstance,
    t: f64,
) -> ide_model::SymbolInstance {
    if let Some(v) = m.color(t) {
        let mut ct = ColorTransform::default();
        (
            ct.red_multiplier,
            ct.green_multiplier,
            ct.blue_multiplier,
            ct.alpha_multiplier,
        ) = (Some(v[0]), Some(v[1]), Some(v[2]), Some(v[3]));
        (
            ct.red_offset,
            ct.green_offset,
            ct.blue_offset,
            ct.alpha_offset,
        ) = (Some(v[4]), Some(v[5]), Some(v[6]), Some(v[7]));
        inst.color = Some(ide_model::node::Wrapped::new("color", ct));
    }
    if let Some(list) = &mut inst.filters {
        animate_filters(m, list, t);
    }
    inst
}

/// Sets the filters `list` to what motion `m` has them at `t`.
fn animate_filters(
    m: &crate::motion::Motion,
    list: &mut ide_model::List<ide_model::style::Filter>,
    t: f64,
) {
    let animated = m.filters(t);
    if !animated.is_empty() {
        use crate::motion::FilterValue;
        use ide_model::XmlNode;
        for (i, flt) in list.iter_mut().enumerate() {
            let mut x = flt.to_xml();
            let mut changed = false;
            let set = |x: &mut ide_xfl::xml::Element, attr: &str, v: String| match x
                .attrs
                .iter_mut()
                .find(|(k, _)| k == attr)
            {
                Some((_, old)) => *old = v,
                None => x.attrs.push((attr.to_owned(), v)),
            };
            for (fi, id, v) in &animated {
                if *fi != i {
                    continue;
                }
                let Some((_, suffix)) = id.split_once('_') else {
                    continue;
                };
                match (suffix, v) {
                    ("Strength", FilterValue::Num(n)) => {
                        set(&mut x, "strength", format!("{}", n / 100.0))
                    }
                    (
                        "BlurX" | "BlurY" | "Angle" | "Distance" | "Brightness" | "Contrast"
                        | "Saturation" | "Hue",
                        FilterValue::Num(n),
                    ) => {
                        let mut a = suffix.to_owned();
                        a.replace_range(0..1, &a[0..1].to_lowercase());
                        set(&mut x, &a, format!("{n}"));
                    }
                    (_, FilterValue::Color(c)) => {
                        let (ca, aa) = match suffix {
                            "ShadowColor" => ("shadowColor", "shadowAlpha"),
                            "HilightColor" => ("highlightColor", "highlightAlpha"),
                            _ => ("color", "alpha"),
                        };
                        set(&mut x, ca, format!("#{:06X}", c >> 8));
                        set(&mut x, aa, format!("{}", f64::from(c & 0xFF) / 255.0));
                    }
                    _ => continue,
                }
                changed = true;
            }
            if changed {
                *flt = ide_model::style::Filter::from_xml(&x);
            }
        }
    }
}

/// An IK pose span's elements at frame `offset` of it, as legacy 5.5 draws and publishes them,
/// indexed like the frame's element items (`None`: left as it is). The `<betweenFrameMatrixList>`
/// saved with the armature has a stage-space matrix per element per frame (element by element), put
/// on top of each element's own; its translations are kept to 1/20 px only, so an instance's
/// position comes from its joint's `xArray` / `yArray` in the `<IKTree>` (twips, cut to whole
/// twips: what the SWF places; where the saved value is a whole number of twips, as at a pose,
/// legacy 5.5's own may have been a hair under it and the SWF a twip less). `None` when `f` isn't
/// an IK pose span or the list doesn't fit its elements.
pub fn ik_pose(f: &ide_model::Frame, offset: u32) -> Option<Vec<Option<PageElement>>> {
    use ide_model::XmlNode;
    if f.tween_type.as_deref() != Some("IK pose") {
        return None;
    }
    let child = |name: &str| {
        f.extra.children.iter().find_map(|(_, n)| match n {
            ide_xfl::xml::Node::Element(e) if e.name == name => Some(e),
            _ => None,
        })
    };
    // Scales and skews are 16.16 values written to 15 digits, a hair either side: the
    // nearest one is meant (the SWF has it).
    let fixed = |v: f64| (v * 65536.0).round() / 65536.0;
    let ms: Vec<[f64; 6]> = child("betweenFrameMatrixList")?
        .children_named("Matrix")
        .map(|m| {
            let [a, b, c, d, tx, ty] = ide_model::geom::Matrix::from_xml(m).values();
            [fixed(a), fixed(b), fixed(c), fixed(d), tx, ty]
        })
        .collect();
    let items = &f.elements.as_ref()?.items;
    let frames = f.duration() as usize;
    let k = offset as usize;
    if items.is_empty() || ms.len() != items.len() * frames || k >= frames {
        return None;
    }
    // Each joint's positions by its instance's name.
    let mut at: Vec<(String, f64, f64)> = Vec::new();
    if let Some(tree) = child("IKTree") {
        let mut stack = vec![tree];
        while let Some(e) = stack.pop() {
            if e.name == "ChildNode"
                && let (Some(name), Some(xs), Some(ys)) =
                    (e.attr("name"), e.attr("xArray"), e.attr("yArray"))
                && let (Some(x), Some(y)) = (
                    xs.split(',')
                        .nth(k)
                        .and_then(|v| v.trim().parse::<f64>().ok()),
                    ys.split(',')
                        .nth(k)
                        .and_then(|v| v.trim().parse::<f64>().ok()),
                )
            {
                at.push((name.to_owned(), x.trunc() / 20.0, y.trunc() / 20.0));
            }
            stack.extend(e.children.iter().filter_map(|n| match n {
                ide_xfl::xml::Node::Element(c) => Some(c),
                _ => None,
            }));
        }
    }
    Some(
        items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                let ide_model::Item::Typed(e) = it else {
                    return None;
                };
                let by = ms[i * frames + k];
                if by == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] {
                    return None;
                }
                let name = match e {
                    PageElement::SymbolInstance(s) => s.name.as_deref(),
                    _ => None,
                };
                let to =
                    name.and_then(|n| at.iter().find(|(m, ..)| m == n).map(|&(_, x, y)| (x, y)));
                Some(ik_posed(e, by, to))
            })
            .collect(),
    )
}

/// `e` moved by `by` (a stage-space matrix put on top of its own), its origin put at `to`
/// when given. Elements without a matrix of their own stay as they are.
pub fn ik_posed(e: &PageElement, by: [f64; 6], to: Option<(f64, f64)>) -> PageElement {
    let mut e = e.clone();
    let slot = match &mut e {
        PageElement::SymbolInstance(i) => &mut i.matrix,
        PageElement::BitmapInstance(i) => &mut i.matrix,
        _ => return e,
    };
    let [a, b, c, d, tx, ty] = slot.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let [ba, bb, bc, bd, btx, bty] = by;
    let (x, y) = to.unwrap_or((ba * tx + bc * ty + btx, bb * tx + bd * ty + bty));
    let mut m = ide_model::geom::Matrix::default();
    (m.a, m.b, m.c, m.d, m.tx, m.ty) = (
        Some(ba * a + bc * b),
        Some(bb * a + bd * b),
        Some(ba * c + bc * d),
        Some(bb * c + bd * d),
        Some(x),
        Some(y),
    );
    *slot = Some(ide_model::node::Wrapped::new("matrix", m));
    e
}

#[cfg(test)]
mod ik_tests {
    use super::*;
    use ide_model::XmlNode;

    /// The third instance at frame 20 of the pose span.
    #[test]
    fn pose_matrices_go_on_top() {
        let xml = br##"<DOMFrame index="0" duration="2" tweenType="IK pose" keyMode="9732" isIKPose="true" poseLocations="0,1">
<elements><DOMSymbolInstance libraryItemName="Seg" name="ikNode_3"><matrix><Matrix tx="260" ty="200"/></matrix></DOMSymbolInstance></elements>
<betweenFrameMatrixList><Matrix/><Matrix a="0.920379638671875" b="0.390975952148438" c="-0.390975952148438" d="0.920379638671875" tx="96.15" ty="-51.1"/></betweenFrameMatrixList>
<IKTree name="Armature_2"><IKNode name="ikNode_1"><childNodes><ChildNode name="ikNode_3" xArray="5200.000000,5145.000000" yArray="4000.000883,4694.000000" angleArray="0.000000,0.401694"/></childNodes></IKNode></IKTree>
</DOMFrame>"##;
        let f = ide_model::Frame::from_xml(&ide_xfl::xml::parse(xml).unwrap());
        assert_eq!(ik_pose(&f, 0).unwrap(), vec![None]);
        let Some(PageElement::SymbolInstance(i)) = ik_pose(&f, 1).unwrap().remove(0) else {
            panic!()
        };
        let [a, b, _, _, tx, ty] = i.matrix.unwrap().get().unwrap().values();
        // The 16.16 values meant (b was written 0.390975952148438).
        assert_eq!((a, b), (60318.0 / 65536.0, 25623.0 / 65536.0));
        // The SWF places it at (5145, 4693) twips: legacy 5.5's own 4694 was a hair under, which
        // the saved 4694.000000 doesn't show (a twip off at pose frames, at worst).
        assert_eq!((tx, ty), (257.25, 234.7));
        assert!(ik_pose(&f, 2).is_none());
    }
}
