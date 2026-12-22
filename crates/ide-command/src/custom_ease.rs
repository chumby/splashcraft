//! A classic tween's custom eases (JSFL `frame.setCustomEase`, `getCustomEase`, `hasCustomEase`,
//! `useSingleEaseCurve`), as legacy 5.5 keeps and saves them (ct*.fla, pub_*.fla):
//!
//! - A curve is set per target: "all", "position", "rotation", "scale", "color" or
//!   "filters". It needs 3n + 1 points (n ≥ 1): two points set nothing. Each x and y is
//!   kept between 0 and 1 (y 1.5 is read back as 1, −0.5 as 0).
//! - The frame keeps every curve set, but saves them only while `hasCustomEase` is on:
//!   `<tweens>` with a `<CustomEase target>` of `<Point x y/>` (0 left out), only "all"
//!   while `useSingleEaseCurve` is on (the default), otherwise the others, in target order.
//!   `hasCustomEase="true"` is written after `motionTweenSnap`, `useSingleEaseCurve="false"`
//!   after `tweenType`.
//! - Only classic tweens take curves: on a motion tween `setCustomEase` changes nothing; on
//!   a shape tween it saves no curve (and the published tween stays linear) though
//!   `hasCustomEase` is saved.

use crate::{Command, Error, FramePath};
use ide_model::Document;
use ide_xfl::xml::{Element, Node};

/// The targets a curve can be set for, in the order legacy 5.5 saves them.
pub const TARGETS: [&str; 6] = ["all", "position", "rotation", "scale", "color", "filters"];

/// The curve keyframe `f` holds for `target` (empty: none).
pub fn get(f: &ide_model::Frame, target: &str) -> Vec<(f64, f64)> {
    f.custom_eases
        .iter()
        .find(|(t, _)| t == target)
        .map(|(_, p)| p.clone())
        .unwrap_or_default()
}

/// Sets keyframe `fp`'s curve for `target` (`setCustomEase`).
pub fn set(
    doc: &Document,
    fp: &FramePath,
    target: &str,
    points: &[(f64, f64)],
) -> Result<Command, Error> {
    if !TARGETS.contains(&target) {
        return Err(Error::Unsupported);
    }
    crate::motion::edit_frame(doc, fp, |f| {
        if f.tween_type.as_deref() != Some("motion")
            || points.len() < 4
            || !(points.len() - 1).is_multiple_of(3)
        {
            return Ok(());
        }
        let pts: Vec<(f64, f64)> = points
            .iter()
            .map(|&(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
            .collect();
        match f.custom_eases.iter_mut().find(|(t, _)| t == target) {
            Some((_, p)) => *p = pts,
            None => f.custom_eases.push((target.to_owned(), pts)),
        }
        write(f);
        Ok(())
    })
}

/// Edit Easing's OK on keyframe `fp`, as legacy 5.5 commits its dialog: each curve it showed or
/// changed (`curves`, by target) is kept as given (handles may lie past 0 … 1),
/// `useSingleEaseCurve` is set from its checkbox, and `hasCustomEase` turns on once a curve was
/// edited (opening and OK alone leaves it).
pub fn commit_dialog(
    doc: &Document,
    fp: &FramePath,
    curves: &[(String, Vec<(f64, f64)>)],
    single: bool,
    edited: bool,
) -> Result<Command, Error> {
    crate::motion::edit_frame(doc, fp, |f| {
        if f.tween_type.as_deref() != Some("motion") {
            return Err(Error::Unsupported);
        }
        for (target, pts) in curves {
            match f.custom_eases.iter_mut().find(|(t, _)| t == target) {
                Some((_, p)) => *p = pts.clone(),
                None => f.custom_eases.push((target.clone(), pts.clone())),
            }
        }
        f.use_single_ease_curve = (!single).then_some(false);
        if edited {
            f.has_custom_ease = Some(true);
        }
        write(f);
        Ok(())
    })
}

/// Sets `hasCustomEase` and/or `useSingleEaseCurve` on keyframe `fp`.
pub fn set_flags(
    doc: &Document,
    fp: &FramePath,
    has: Option<bool>,
    single: Option<bool>,
) -> Result<Command, Error> {
    crate::motion::edit_frame(doc, fp, |f| {
        if f.motion_object.is_some() {
            return Ok(());
        }
        if let Some(h) = has {
            f.has_custom_ease = h.then_some(true);
        }
        if let Some(s) = single {
            f.use_single_ease_curve = (!s).then_some(false);
        }
        write(f);
        Ok(())
    })
}

/// `<tweens>` as legacy 5.5 saves the frame's curves.
pub(crate) fn write(f: &mut ide_model::Frame) {
    let classic = f.tween_type.as_deref() == Some("motion");
    if f.has_custom_ease != Some(true) || !classic {
        f.tweens = None;
        return;
    }
    let single = f.use_single_ease_curve.unwrap_or(true);
    let mut tweens = Element::new("tweens");
    for target in TARGETS {
        if (target == "all") != single {
            continue;
        }
        let pts = get(f, target);
        if pts.is_empty() {
            continue;
        }
        let mut c = Element::new("CustomEase");
        c.attrs.push(("target".into(), target.into()));
        for (x, y) in pts {
            let mut p = Element::new("Point");
            for (k, v) in [("x", x), ("y", y)] {
                if v != 0.0 {
                    p.attrs.push((k.into(), crate::motion::num(v)));
                }
            }
            c.children.push(Node::Element(p));
        }
        tweens.children.push(Node::Element(c));
    }
    // With no curve to save (unprobed), nothing is written.
    f.tweens = (!tweens.children.is_empty()).then_some(tweens);
}

// Edit Easing (Properties ▸ Ease's pencil, "Custom Ease In / Ease Out"), as legacy 5.5's dialog
// edits a curve. Points are anchors at 0, 3, 6, … with each anchor's handles beside it.

/// A value kept to four decimals, as the dialog writes curves it edited or made on OK
/// (0.3333); it edits at full precision.
pub fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

/// A curve as the dialog writes it on OK.
pub fn rounded(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    points
        .iter()
        .map(|&(x, y)| (round4(x), round4(y)))
        .collect()
}

/// The curve a property shows before it has one: a straight line, handles at thirds.
pub const LINEAR: [(f64, f64); 4] = [
    (0.0, 0.0),
    (1.0 / 3.0, 1.0 / 3.0),
    (2.0 / 3.0, 2.0 / 3.0),
    (1.0, 1.0),
];

/// The curve the dialog starts "all" from when the frame has no custom ease: the tween's
/// quadratic ease (`acceleration`, −100 … 100) as an exact cubic (−50 in Properties, i.e.
/// acceleration 50: (⅓, ⅙), (⅔, ½)).
pub fn from_acceleration(acceleration: i32) -> Vec<(f64, f64)> {
    let a = f64::from(acceleration.clamp(-100, 100)) / 100.0;
    vec![
        (0.0, 0.0),
        (1.0 / 3.0, (1.0 - a) / 3.0),
        (2.0 / 3.0, 1.0 - (1.0 + a) / 3.0),
        (1.0, 1.0),
    ]
}

fn cubic(p: &[(f64, f64)], u: f64) -> (f64, f64) {
    let v = 1.0 - u;
    let (a, b, c, d) = (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u);
    (
        a * p[0].0 + b * p[1].0 + c * p[2].0 + d * p[3].0,
        a * p[0].1 + b * p[1].1 + c * p[2].1 + d * p[3].1,
    )
}

/// The piece holding `x` and the parameter there.
fn locate(points: &[(f64, f64)], x: f64) -> Option<(usize, f64)> {
    let n = points.len().checked_sub(1)? / 3;
    if n == 0 {
        return None;
    }
    let i = (0..n).find(|&i| x <= points[3 * i + 3].0).unwrap_or(n - 1);
    let p = &points[3 * i..3 * i + 4];
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..50 {
        let m = (lo + hi) / 2.0;
        if cubic(p, m).0 < x {
            lo = m;
        } else {
            hi = m;
        }
    }
    Some((i, (lo + hi) / 2.0))
}

/// The curve's y at `x`.
pub fn value_at(points: &[(f64, f64)], x: f64) -> f64 {
    locate(points, x).map_or(x, |(i, u)| cubic(&points[3 * i..3 * i + 4], u).1)
}

/// Cmd/Ctrl-click on the curve: a point added where its x is `x`, the piece split there
/// (its handles shortened to keep the shape).
/// Returns the curve and the new anchor's index.
pub fn insert(points: &[(f64, f64)], x: f64) -> Option<(Vec<(f64, f64)>, usize)> {
    if !(x > 0.0 && x < 1.0) {
        return None;
    }
    let (i, u) = locate(points, x)?;
    let p = &points[3 * i..3 * i + 4];
    let l = |a: (f64, f64), b: (f64, f64)| (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
    let (a, b, c) = (l(p[0], p[1]), l(p[1], p[2]), l(p[2], p[3]));
    let (d, e) = (l(a, b), l(b, c));
    let f = l(d, e);
    let mut out = points[..=3 * i].to_vec();
    out.extend([a, d, f, e, c]);
    out.extend_from_slice(&points[3 * i + 3..]);
    Some((out, 3 * i + 3))
}

/// Delete (Backspace) on a selected inner anchor: it and its handles go, the others stay.
pub fn remove(points: &[(f64, f64)], anchor: usize) -> Vec<(f64, f64)> {
    if anchor == 0 || anchor + 1 >= points.len() || !anchor.is_multiple_of(3) {
        return points.to_vec();
    }
    let mut out = points.to_vec();
    out.drain(anchor - 1..=anchor + 1);
    out
}

/// An inner anchor dragged to `to`: its handles move with it; it stays between its
/// neighbours and inside 0 … 1 (the end anchors don't move).
pub fn move_anchor(points: &[(f64, f64)], anchor: usize, to: (f64, f64)) -> Vec<(f64, f64)> {
    let mut out = points.to_vec();
    if anchor == 0 || anchor + 1 >= points.len() || !anchor.is_multiple_of(3) {
        return out;
    }
    let (lo, hi) = (points[anchor - 3].0, points[anchor + 3].0);
    let x = to.0.clamp(lo, hi);
    let y = to.1.clamp(0.0, 1.0);
    let (dx, dy) = (x - points[anchor].0, y - points[anchor].1);
    for k in anchor - 1..=anchor + 1 {
        out[k] = (points[k].0 + dx, points[k].1 + dy);
    }
    out
}

/// A handle dragged to `to`. The other handle of an inner anchor turns to stay in line, keeping its
/// length on screen (`scale`: the plot's width and height in pixels; legacy 5.5's is 492 × 292).
pub fn move_handle(
    points: &[(f64, f64)],
    handle: usize,
    to: (f64, f64),
    scale: (f64, f64),
) -> Vec<(f64, f64)> {
    let mut out = points.to_vec();
    if handle.is_multiple_of(3) || handle >= points.len() {
        return out;
    }
    let (anchor, other) = if handle % 3 == 1 {
        (handle - 1, handle.checked_sub(2))
    } else {
        (handle + 1, Some(handle + 2))
    };
    out[handle] = to;
    let inner = anchor != 0 && anchor + 1 != points.len();
    if let Some(o) = other.filter(|_| inner) {
        let a = points[anchor];
        let px = |p: (f64, f64)| ((p.0 - a.0) * scale.0, (p.1 - a.1) * scale.1);
        let (hx, hy) = px(out[handle]);
        let (ox, oy) = px(points[o]);
        let (hl, ol) = (hx.hypot(hy), ox.hypot(oy));
        if hl > 1e-9 {
            let k = -ol / hl;
            out[o] = (a.0 + hx * k / scale.0, a.1 + hy * k / scale.1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dialog's edits against what legacy 5.5 kept.
    #[test]
    fn edits_as_legacy() {
        // Ease −50 as a cubic.
        let q = from_acceleration(50);
        assert_eq!(q[1], (1.0 / 3.0, 1.0 / 6.0));
        assert_eq!(q[2], (2.0 / 3.0, 0.5));
        // Cmd-click at x 0.5 on a straight line: split in the middle.
        let (c, i) = insert(&LINEAR, 0.5).unwrap();
        assert_eq!(i, 3);
        assert_eq!(
            rounded(&c),
            [
                (0.0, 0.0),
                (0.1667, 0.1667),
                (0.3333, 0.3333),
                (0.5, 0.5),
                (0.6667, 0.6667),
                (0.8333, 0.8333),
                (1.0, 1.0)
            ]
        );
        // Dragged up 65 of 292 px: the anchor and its handles.
        let c = move_anchor(&c, 3, (0.5, 0.5 + 65.0 / 292.0));
        assert_eq!(
            rounded(&c[2..5]),
            [(0.3333, 0.5559), (0.5, 0.7226), (0.6667, 0.8893)]
        );
        // Deleted: the outer handles stay; then a point at x 0.25 splits the curve there.
        let c = remove(&c, 3);
        assert_eq!(
            rounded(&c),
            [(0.0, 0.0), (0.1667, 0.1667), (0.8333, 0.8333), (1.0, 1.0)]
        );
        let (c, _) = insert(&c, 0.25).unwrap();
        assert_eq!(
            rounded(&c),
            [
                (0.0, 0.0),
                (0.0488, 0.0488),
                (0.1405, 0.1405),
                (0.25, 0.25),
                (0.5143, 0.5143),
                (0.8821, 0.8821),
                (1.0, 1.0)
            ]
        );
        // Its right handle dragged to y 0.8253: the left one turns, same length on screen.
        let c = move_handle(&c, 4, (0.5143, 0.8253), (492.0, 292.0));
        let (dx, dy) = (c[2].0 - 0.25, c[2].1 - 0.25);
        assert!((dx * 492.0).hypot(dy * 292.0) - 62.7 < 0.2);
        assert!((dx / dy - 0.2643 / 0.5753).abs() < 0.01);
        // End anchors don't move.
        assert_eq!(move_anchor(&c, 0, (0.3, 0.3)), c);
    }
}
