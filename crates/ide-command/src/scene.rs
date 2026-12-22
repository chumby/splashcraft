//! Scenes: Insert ▸ Scene and the Scene panel (add, duplicate, delete, rename, reorder), as legacy
//! 5.5 does them.
//!
//! What legacy 5.5 does:
//! - A new scene goes right after the current one and becomes current. Unnamed, it is
//!   "Scene N" with N the document's `nextSceneIdentifier` (missing in a document means one
//!   more than its scenes); adding or duplicating a scene counts it on by one (named or not).
//!   A new scene has one empty layer, "Layer 1", as a new document's.
//! - A duplicate goes right after its scene and becomes current, named "<name> copy", then
//!   "<name> copy 1", "<name> copy 2", … while the name is taken.
//! - Deleting a scene (never the last one) makes the next one current, else the one before.
//!   Legacy 5.5 then saves `currentTimeline` as if the scenes hadn't moved up (the deleted
//!   scene's position plus one, 1-based): we do too, and read it back clamped.
//! - Reordering moves a scene before another (`before` is a position in the old order; the
//!   end isn't one: JSFL `reorderScene(0, 3)` with three scenes is "Argument number 2 is
//!   invalid"). The current scene stays current wherever it lands.
//! - `currentTimeline` is the current scene, 1-based.

use crate::{Command, Error};
use ide_model::{Document, Item, List, Timeline};

/// The scenes and the attributes a scene edit changes, as one undoable value.
#[derive(Debug, Clone, PartialEq)]
pub struct Scenes {
    pub timelines: Option<List<Timeline>>,
    pub current_timeline: Option<u32>,
    pub next_scene_identifier: Option<u32>,
}

impl Scenes {
    pub fn of(doc: &Document) -> Self {
        Self {
            timelines: doc.dom.timelines.clone(),
            current_timeline: doc.dom.current_timeline,
            next_scene_identifier: doc.dom.next_scene_identifier,
        }
    }

    pub(crate) fn put(self, doc: &mut Document) -> Self {
        let d = &mut doc.dom;
        Self {
            timelines: std::mem::replace(&mut d.timelines, self.timelines),
            current_timeline: std::mem::replace(&mut d.current_timeline, self.current_timeline),
            next_scene_identifier: std::mem::replace(
                &mut d.next_scene_identifier,
                self.next_scene_identifier,
            ),
        }
    }
}

/// The scene the document was saved on (0-based, clamped to its scenes).
pub fn saved_current(doc: &Document) -> usize {
    let n = doc.scenes().count();
    (doc.dom.current_timeline.unwrap_or(1).max(1) as usize - 1).min(n.saturating_sub(1))
}

/// Scene names, in order (an unnamed scene is "Scene N").
pub fn names(doc: &Document) -> Vec<String> {
    doc.scenes()
        .enumerate()
        .map(|(i, s)| s.name.clone().unwrap_or_else(|| format!("Scene {}", i + 1)))
        .collect()
}

fn next_id(doc: &Document) -> u32 {
    doc.dom
        .next_scene_identifier
        .unwrap_or(doc.scenes().count() as u32 + 1)
}

/// A new scene's timeline: one empty layer, as a new document's.
fn blank(name: String) -> Timeline {
    let mut t = Document::new_blank("x")
        .scenes()
        .next()
        .expect("a blank document has a scene")
        .clone();
    t.name = Some(name);
    t
}

/// The result of a scene edit: the command and the scene current after it.
#[derive(Debug)]
pub struct Edit {
    pub command: Command,
    pub current: usize,
}

fn edit(doc: &Document, list: Vec<Timeline>, current: usize, saved: u32, next: u32) -> Edit {
    let mut timelines = doc.dom.timelines.clone().unwrap_or(List::new("timelines"));
    timelines.items = list.into_iter().map(Item::Typed).collect();
    Edit {
        command: Command::SetScenes(Scenes {
            timelines: Some(timelines),
            current_timeline: Some(saved),
            next_scene_identifier: Some(next),
        }),
        current,
    }
}

fn list(doc: &Document) -> Vec<Timeline> {
    doc.scenes().cloned().collect()
}

/// Preferences ▸ General ▸ Named anchor on Scene: the scene's first frame (its top layer's) becomes
/// a named anchor called after the scene, spaces made underscores ("Scene 1" → `Scene_1`). Legacy
/// 5.5 does it for each new scene and a new document's Scene 1; renaming or duplicating a scene
/// leaves the label as it was.
pub fn anchor(t: &mut Timeline) {
    let name = t.name.clone().unwrap_or_default().replace(' ', "_");
    let first = t
        .layers
        .as_mut()
        .and_then(|l| l.iter_mut().next())
        .and_then(|l| l.frames.as_mut()?.iter_mut().next());
    if let Some(f) = first {
        f.name = Some(name);
        f.label_type = Some("anchor".to_owned());
        f.bookmark = Some(true);
    }
}

/// [`anchor`] on each scene of a new document.
pub fn anchor_scenes(doc: &mut Document) {
    if let Some(t) = doc.dom.timelines.as_mut() {
        t.iter_mut().for_each(anchor);
    }
}

/// Insert ▸ Scene (`document.addNewScene([name])`): a new scene after `current`; with
/// `named_anchor` its first frame is a named anchor ([`anchor`]).
pub fn add(doc: &Document, current: usize, name: Option<&str>, named_anchor: bool) -> Edit {
    let id = next_id(doc);
    let mut l = list(doc);
    let at = (current + 1).min(l.len());
    let name = name.map_or_else(|| format!("Scene {id}"), str::to_owned);
    let mut t = blank(name);
    if named_anchor {
        anchor(&mut t);
    }
    l.insert(at, t);
    edit(doc, l, at, at as u32 + 1, id + 1)
}

/// Duplicate Scene (`document.duplicateScene()`): a copy of `current` after it.
pub fn duplicate(doc: &Document, current: usize) -> Result<Edit, Error> {
    let mut l = list(doc);
    let names = names(doc);
    let mut copy = l.get(current).ok_or(Error::NoElement)?.clone();
    let base = format!("{} copy", names[current]);
    let mut name = base.clone();
    let mut k = 1;
    while names.contains(&name) {
        name = format!("{base} {k}");
        k += 1;
    }
    copy.name = Some(name);
    // Its components keep their numbers but not their bindings.
    copy.href_data_bindings_file = None;
    l.insert(current + 1, copy);
    Ok(edit(
        doc,
        l,
        current + 1,
        current as u32 + 2,
        next_id(doc) + 1,
    ))
}

/// Delete Scene (`document.deleteScene()`): `current` goes, unless it is the only scene.
pub fn delete(doc: &Document, current: usize) -> Result<Edit, Error> {
    let mut l = list(doc);
    if l.len() < 2 || current >= l.len() {
        return Err(Error::Unsupported);
    }
    l.remove(current);
    let (now, saved) = if current < l.len() {
        (current, current as u32 + 2)
    } else {
        (current - 1, current as u32)
    };
    let id = next_id(doc);
    Ok(edit(doc, l, now, saved, id))
}

/// Rename a scene (`document.renameScene(name)` renames the current one). Legacy 5.5 refuses an
/// empty name.
pub fn rename(doc: &Document, current: usize, i: usize, name: &str) -> Result<Edit, Error> {
    let mut l = list(doc);
    if name.is_empty() {
        return Err(Error::Unsupported);
    }
    l.get_mut(i).ok_or(Error::NoElement)?.name = Some(name.to_owned());
    let id = next_id(doc);
    Ok(edit(doc, l, current, current as u32 + 1, id))
}

/// Move scene `from` before scene `before` (`document.reorderScene(from, before)`).
pub fn reorder(doc: &Document, current: usize, from: usize, before: usize) -> Result<Edit, Error> {
    let mut l = list(doc);
    if from >= l.len() || before >= l.len() {
        return Err(Error::Unsupported);
    }
    let mut order: Vec<usize> = (0..l.len()).collect();
    let t = l.remove(from);
    order.remove(from);
    let at = if before > from { before - 1 } else { before };
    l.insert(at, t);
    order.insert(at, from);
    let now = order.iter().position(|&o| o == current).unwrap_or(0);
    let id = next_id(doc);
    Ok(edit(doc, l, now, now as u32 + 1, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(doc: &mut Document, e: Edit) -> usize {
        crate::apply(doc, &e.command).unwrap();
        e.current
    }

    /// Named anchor on Scene: a new document's Scene 1 and an added scene start with a named anchor
    /// named after them; renaming and duplicating leave labels alone.
    #[test]
    fn named_anchors() {
        let label = |d: &Document, i: usize| {
            let t = d.scenes().nth(i).unwrap();
            let f = t.layers.as_ref().unwrap().iter().next().unwrap();
            let f = f.frames.as_ref().unwrap().iter().next().unwrap();
            (f.name.clone(), f.label_type.clone(), f.bookmark)
        };
        let mut d = Document::new_blank("t");
        assert_eq!(label(&d, 0), (None, None, None));
        anchor_scenes(&mut d);
        let a = |n: &str| (Some(n.to_owned()), Some("anchor".to_owned()), Some(true));
        assert_eq!(label(&d, 0), a("Scene_1"));
        let e = add(&d, 0, None, true);
        run(&mut d, e);
        assert_eq!(label(&d, 1), a("Scene_2"));
        let e = add(&d, 1, Some("Foo Bar"), true);
        run(&mut d, e);
        assert_eq!(label(&d, 2), a("Foo_Bar"));
        let e = rename(&d, 2, 2, "Baz").unwrap();
        run(&mut d, e);
        assert_eq!(label(&d, 2), a("Foo_Bar"));
        let e = duplicate(&d, 2).unwrap();
        run(&mut d, e);
        assert_eq!(label(&d, 3), a("Foo_Bar"));
        let e = add(&d, 0, None, false);
        run(&mut d, e);
        assert_eq!(label(&d, 1), (None, None, None));
    }

    #[test]
    fn as_legacy() {
        // sc_add_mid: add, back to scene 1, add.
        let mut d = Document::new_blank("t");
        let c = {
            let e = add(&d, 0, None, false);
            run(&mut d, e)
        };
        assert_eq!(c, 1);
        let c = {
            let e = add(&d, 0, None, false);
            run(&mut d, e)
        };
        assert_eq!(
            (names(&d), c),
            (
                vec!["Scene 1".into(), "Scene 3".into(), "Scene 2".into()],
                1
            )
        );
        assert_eq!(d.dom.next_scene_identifier, Some(4));
        // sc_dup_twice.
        let mut d = Document::new_blank("t");
        {
            let e = duplicate(&d, 0).unwrap();
            run(&mut d, e)
        };
        {
            let e = duplicate(&d, 0).unwrap();
            run(&mut d, e)
        };
        assert_eq!(names(&d), ["Scene 1", "Scene 1 copy 1", "Scene 1 copy"]);
        // sc_reorder_back: C before scene 0, C current.
        let mut d = Document::new_blank("t");
        {
            let e = add(&d, 0, Some("B"), false);
            run(&mut d, e)
        };
        let c = {
            let e = add(&d, 1, Some("C"), false);
            run(&mut d, e)
        };
        let c = {
            let e = reorder(&d, c, 2, 0).unwrap();
            run(&mut d, e)
        };
        assert_eq!(
            (names(&d), c),
            (vec!["C".into(), "Scene 1".into(), "B".into()], 0)
        );
        assert_eq!(d.dom.current_timeline, Some(1));
        assert!(reorder(&d, 0, 0, 3).is_err());
        // sc_delete: legacy 5.5's stale currentTimeline.
        let mut d = Document::new_blank("t");
        {
            let e = add(&d, 0, None, false);
            run(&mut d, e)
        };
        let c = {
            let e = delete(&d, 0).unwrap();
            run(&mut d, e)
        };
        assert_eq!(
            (names(&d), c, d.dom.current_timeline),
            (vec!["Scene 2".into()], 0, Some(2))
        );
        assert_eq!(saved_current(&d), 0);
        assert!(delete(&d, 0).is_err());
        // Undo puts everything back.
        let mut d = Document::new_blank("t");
        let before = Scenes::of(&d);
        let e = add(&d, 0, None, false);
        let inv = crate::apply(&mut d, &e.command).unwrap();
        crate::apply(&mut d, &inv).unwrap();
        assert_eq!(Scenes::of(&d), before);
    }
}
