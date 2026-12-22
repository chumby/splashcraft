//! Modify ▸ Break Apart and Ungroup on a whole selection, for the app, scripts and the MCP
//! server.

use ide_model::{Document, Item, PageElement};
use ide_render::fonts::FontDb;

use crate::{Command, ElementPath, Error};

/// Takes the elements at `paths` apart: groups alone (`ungroup`), or all that Break Apart
/// does. Those it can't are left; an error only when that is all of them, the first one's.
/// Returns the commands, to be run one after the other as one step.
///
/// An armature's instances are made plain ones first ([`crate::ik_follow::undone`]).
pub fn take_apart(
    doc: &Document,
    paths: &[ElementPath],
    ungroup: bool,
    fonts: Option<&FontDb>,
) -> Result<Vec<Command>, Error> {
    let mut work = doc.clone();
    // From the top, so that the indices below stay right.
    let mut paths = paths.to_vec();
    paths.sort_by_key(|p| std::cmp::Reverse((p.layer, p.keyframe, p.element.clone())));
    // One taken apart can merge into the frame's raw shape, which may be new at the bottom
    // and push the rest up: each is found again by what it was.
    let was: Vec<Option<PageElement>> = (paths.iter())
        .map(|p| crate::element(doc, p).cloned())
        .collect();
    let (mut cmds, mut failed) = (Vec::new(), None);
    for (path, old) in paths.iter().zip(was) {
        let frame = path.frame();
        let mut index = *path.element.last().ok_or(Error::NoElement)?;
        if let Some(old) = old
            && crate::element(&work, path) != Some(&old)
            && let Some(i) = crate::frame_elements(&work, &frame).and_then(|l| {
                (l.items.iter()).position(|e| matches!(e, Item::Typed(e) if *e == old))
            })
        {
            index = i;
        }
        let c = if ungroup {
            crate::ungroup(&work, &frame, index)
        } else {
            crate::break_apart_with(&work, &frame, index, fonts)
        };
        match c {
            Ok(c) => {
                crate::apply(&mut work, &c)?;
                cmds.push(c);
            }
            Err(e) => failed = failed.or(Some(e)),
        }
    }
    match failed {
        Some(e) if cmds.is_empty() => Err(e),
        _ => Ok(cmds),
    }
}

/// What [`take_apart`] made of the elements at `paths`, from `before` to `after`: it stays selected
/// (sel). A shape that merged into one that was there already isn't told from it, and isn't
/// selected.
pub fn pieces(before: &Document, after: &Document, paths: &[ElementPath]) -> Vec<ElementPath> {
    let mut frames: Vec<crate::FramePath> = Vec::new();
    for p in paths {
        if !frames.contains(&p.frame()) {
            frames.push(p.frame());
        }
    }
    let mut out = Vec::new();
    for f in frames {
        let items = |d| crate::frame_elements(d, &f).map_or_else(Vec::new, |l| l.items);
        let (was, is) = (items(before), items(after));
        // Those that were there before and weren't taken apart.
        let mut old: Vec<&Item<PageElement>> = (was.iter().enumerate())
            .filter(|(i, _)| !(paths.iter()).any(|p| p.frame() == f && p.element.last() == Some(i)))
            .map(|(_, e)| e)
            .collect();
        let raw = |e: &Item<PageElement>| matches!(e, Item::Typed(PageElement::Shape(s)) if s.is_drawing_object != Some(true));
        let merged = old.iter().any(|e| raw(e));
        let first = out.len();
        for (i, e) in is.iter().enumerate() {
            if let Some(k) = old.iter().position(|o| *o == e) {
                old.remove(k);
            } else if !(merged && raw(e)) {
                out.push(ElementPath {
                    timeline: f.timeline.clone(),
                    layer: f.layer,
                    keyframe: f.keyframe,
                    element: f.group.iter().copied().chain([i]).collect(),
                });
            }
        }
        // The topmost first.
        out[first..].reverse();
    }
    out
}
