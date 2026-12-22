//! Shape hints (Modify ▸ Shape ▸ Add Shape Hint, Remove All Hints; the hint menu's Remove Hint;
//! dragging a hint): kept on a shape tween's keyframe as `<morphHintsList>`, each a point on the
//! keyframe's shape and one on the next keyframe's. The tween's `<MorphShape>` is paired again with
//! them after every change (`morph_hints`).

use crate::{Command, Error};
use ide_model::timeline::ShapeHint;
use ide_model::{Document, Frame, TimelineRef};

/// Where a frame is in a shape tween with hints: its layer's keyframe index of the tween,
/// and whether the frame is the tween's end keyframe (where the hints' end points show).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At {
    pub layer: usize,
    pub keyframe: usize,
    pub end: bool,
}

fn frames<'a>(doc: &'a Document, tl: &TimelineRef, layer: usize) -> Option<Vec<&'a Frame>> {
    let t = doc.timeline(tl)?;
    let l = t.layers.as_ref()?.iter().nth(layer)?;
    Some(l.frames.as_ref()?.iter().collect())
}

/// The shape tween that frame `frame` of `layer` shows hints for: the tween starting on it, or
/// the one ending on it (its end keyframe); none between.
pub fn at(doc: &Document, tl: &TimelineRef, layer: usize, frame: u32) -> Option<At> {
    let fr = frames(doc, tl, layer)?;
    let k = fr.iter().position(|f| {
        let s = f.index.unwrap_or(0);
        s <= frame && frame < s + f.duration().max(1)
    })?;
    let tween = |i: usize| {
        fr.get(i)
            .is_some_and(|f| f.tween_type.as_deref() == Some("shape"))
            && fr.get(i + 1).is_some()
    };
    // Shown on the tween's first frame and on its end keyframe only.
    if tween(k) && fr[k].index.unwrap_or(0) == frame {
        return Some(At {
            layer,
            keyframe: k,
            end: false,
        });
    }
    if k > 0 && tween(k - 1) && fr[k].index.unwrap_or(0) == frame {
        return Some(At {
            layer,
            keyframe: k - 1,
            end: true,
        });
    }
    None
}

/// The hints of the tween at `at`.
pub fn hints(doc: &Document, tl: &TimelineRef, at: At) -> Vec<ShapeHint> {
    frames(doc, tl, at.layer)
        .and_then(|f| f.get(at.keyframe).map(|f| f.shape_hints()))
        .unwrap_or_default()
}

/// The command setting the tween's hints to `make(hints)`, its morph paired again.
fn edit(
    doc: &Document,
    tl: &TimelineRef,
    at: At,
    make: impl FnOnce(&mut Vec<ShapeHint>, &Frame, &Frame) -> Result<(), Error>,
) -> Result<Command, Error> {
    let t = doc.timeline(tl).ok_or(Error::NoTimeline)?;
    let mut layers = t.layers.clone().ok_or(Error::NoTimeline)?;
    let l = layers.iter_mut().nth(at.layer).ok_or(Error::NoTimeline)?;
    let fr = l.frames.as_mut().ok_or(Error::NoElement)?;
    let mut list: Vec<Frame> = fr.iter().cloned().collect();
    let (Some(a), Some(b)) = (
        list.get(at.keyframe).cloned(),
        list.get(at.keyframe + 1).cloned(),
    ) else {
        return Err(Error::NoElement);
    };
    let mut hs = a.shape_hints();
    make(&mut hs, &a, &b)?;
    let f = &mut list[at.keyframe];
    f.set_shape_hints(&hs);
    let angular = f.shape_tween_blend.as_deref() == Some("angular");
    f.morph_shape = Some(crate::morph::morph_shape(f, &b, angular));
    for (dst, src) in fr.iter_mut().zip(list) {
        *dst = src;
    }
    Ok(Command::SetLayers {
        timeline: tl.clone(),
        layers: Some(layers),
    })
}

fn centre(f: &Frame) -> (i64, i64) {
    crate::morph::frame_bounds(f).map_or((0, 0), |(x0, y0, x1, y1)| ((x0 + x1) / 2, (y0 + y1) / 2))
}

/// Add Shape Hint: the next letter (a–z), in the middle of both keyframes' shapes.
pub fn add(doc: &Document, tl: &TimelineRef, at: At) -> Result<Command, Error> {
    edit(doc, tl, at, |hs, a, b| {
        let key = (0..26)
            .find(|k| !hs.iter().any(|h| h.key == *k))
            .ok_or(Error::Unsupported)?;
        hs.push(ShapeHint {
            start: centre(a),
            end: centre(b),
            key,
        });
        Ok(())
    })
}

/// A hint dragged: its point on the start keyframe's shape, or with `end` the end's (twips).
pub fn move_hint(
    doc: &Document,
    tl: &TimelineRef,
    at: At,
    key: u32,
    end: bool,
    to: (i64, i64),
) -> Result<Command, Error> {
    edit(doc, tl, at, |hs, _, _| {
        let h = hs
            .iter_mut()
            .find(|h| h.key == key)
            .ok_or(Error::NoElement)?;
        if end {
            h.end = to;
        } else {
            h.start = to;
        }
        Ok(())
    })
}

/// Remove Hint.
pub fn remove(doc: &Document, tl: &TimelineRef, at: At, key: u32) -> Result<Command, Error> {
    edit(doc, tl, at, |hs, _, _| {
        hs.retain(|h| h.key != key);
        Ok(())
    })
}

/// Remove All Hints.
pub fn remove_all(doc: &Document, tl: &TimelineRef, at: At) -> Result<Command, Error> {
    edit(doc, tl, at, |hs, _, _| {
        hs.clear();
        Ok(())
    })
}

/// Whether a hint's point lies on its keyframe's shape outline (within `tolerance` twips): legacy
/// 5.5 draws a placed hint yellow (start) or green (end), else red.
pub fn on_outline(f: &Frame, p: (i64, i64), tolerance: f64) -> bool {
    crate::morph::outline_distance(f, p).is_some_and(|d| d <= tolerance)
}

/// The vertex of a frame's shape outlines nearest `p` within `reach` (twips).
pub fn snap(f: &Frame, p: (i64, i64), reach: f64) -> Option<(i64, i64)> {
    let d = |v: (i64, i64)| (((v.0 - p.0).pow(2) + (v.1 - p.1).pow(2)) as f64).sqrt();
    crate::morph::outline_vertices(f)
        .into_iter()
        .filter(|v| d(*v) <= reach)
        .min_by(|a, b| d(*a).total_cmp(&d(*b)))
}
