//! Preferences ▸ General ▸ Undo: Object-level Undo: each scene and symbol keeps its own list of
//! steps, and Edit ▸ Undo, Redo and the History panel use the list of the timeline being edited.
//! Changes to the library, the scenes list and the document's settings aren't steps then; a step
//! that also changed the library (Convert to Symbol) leaves the library as it is when undone, as
//! legacy 5.5 does.

use crate::{Command, Step};
use ide_model::TimelineRef;
use std::collections::HashMap;

/// The other timelines' lists while Object-level Undo is on: done and undone steps, and how
/// many older ones were dropped.
#[derive(Debug, Default, Clone)]
pub(crate) struct Lists {
    /// The timeline whose steps the history's own lists hold.
    pub owner: Option<TimelineRef>,
    pub others: HashMap<TimelineRef, (Vec<Step>, Vec<Step>, usize)>,
}

/// The parts of `cmd` that change a timeline's contents (`None`: none do). The library,
/// the scenes list and the document's own settings are left out.
pub fn timeline_part(cmd: &Command) -> Option<Command> {
    match cmd {
        Command::Translate { .. }
        | Command::SetMatrix { .. }
        | Command::Transform { .. }
        | Command::Replace { .. }
        | Command::SetElements { .. }
        | Command::SetLayers { .. }
        | Command::SetGuides { .. }
        | Command::SetCurrentFrame { .. }
        | Command::SetBindings { .. } => Some(cmd.clone()),
        Command::Batch(cmds) => {
            let parts: Vec<Command> = cmds.iter().filter_map(timeline_part).collect();
            (!parts.is_empty()).then_some(Command::Batch(parts))
        }
        Command::SetDocument(_)
        | Command::SetSharedLibraryUrl(_)
        | Command::SetPerspective { .. }
        | Command::SetLibrary { .. }
        | Command::SetDocumentChild { .. }
        | Command::SetSymbols { .. }
        | Command::SetFolders(_)
        | Command::SetFonts(_)
        | Command::SetScenes(_)
        | Command::SetAccessibility(_)
        | Command::SetView(_)
        | Command::ReplaceDocument(_)
        | Command::SetLanguages(_)
        | Command::SetPublishSettings(_) => None,
    }
}

/// A step as Object-level Undo keeps it: only its timeline parts, when it has any and
/// other parts too (a step with none is kept whole).
pub(crate) fn object_step(mut step: Step) -> Step {
    if let (Some(c), Some(i)) = (timeline_part(&step.command), timeline_part(&step.inverse)) {
        step.command = c;
        step.inverse = i;
    }
    step
}

/// Points `cmd`'s timelines where `to` says (after scenes moved or a symbol was renamed);
/// `false` if one of them is gone.
pub fn retarget(cmd: &mut Command, to: &dyn Fn(&TimelineRef) -> Option<TimelineRef>) -> bool {
    let one = |t: &mut TimelineRef| match to(t) {
        Some(n) => {
            *t = n;
            true
        }
        None => false,
    };
    match cmd {
        Command::Translate { path, .. }
        | Command::SetMatrix { path, .. }
        | Command::Transform { path, .. }
        | Command::Replace { path, .. } => one(&mut path.timeline),
        Command::SetElements { frame, .. } => one(&mut frame.timeline),
        Command::SetLayers { timeline, .. }
        | Command::SetGuides { timeline, .. }
        | Command::SetCurrentFrame { timeline, .. }
        | Command::SetBindings { timeline, .. } => one(timeline),
        Command::Batch(cmds) => cmds.iter_mut().all(|c| retarget(c, to)),
        _ => true,
    }
}

/// Retargets a list's steps, dropping those whose timeline is gone.
pub(crate) fn retarget_steps(
    steps: &mut Vec<Step>,
    to: &dyn Fn(&TimelineRef) -> Option<TimelineRef>,
) {
    steps.retain_mut(|s| retarget(&mut s.command, to) && retarget(&mut s.inverse, to));
}

#[cfg(test)]
mod tests {
    use crate::{Command, History, apply, library, symbol::Kind};
    use ide_model::timeline::Guide;
    use ide_model::{Document, TimelineRef};

    fn guide(t: &TimelineRef, at: f64) -> Command {
        Command::SetGuides {
            timeline: t.clone(),
            guides: vec![Guide { vertical: true, at }],
        }
    }

    fn guides(doc: &Document, t: &TimelineRef) -> Vec<f64> {
        doc.timeline(t)
            .map(|t| t.guide_lines().iter().map(|g| g.at).collect())
            .unwrap_or_default()
    }

    fn labels(h: &History) -> Vec<&str> {
        h.done().iter().map(|s| s.label.as_str()).collect()
    }

    /// What one drag or stay in a field changes is one step ([`History::end_frame`]).
    #[test]
    fn a_gesture_is_one_step() {
        let t = TimelineRef::Scene(0);
        let mut doc = Document::new_blank("t");
        let mut h = History::default();
        let frame = |h: &mut History, doc: &mut Document, at: f64, g: Option<u64>| {
            h.run(doc, "Move Guide", guide(&t, at)).unwrap();
            h.set_last_jsfl(format!("guide.set({at})"));
            h.end_frame(g);
            h.end_frame(g);
        };
        for at in [1.0, 2.0, 3.0] {
            frame(&mut h, &mut doc, at, Some(1));
        }
        assert_eq!(h.done().len(), 1);
        assert_eq!(h.done()[0].jsfl.as_deref(), Some("guide.set(3)"));
        // Another gesture, then keys (none): steps of their own.
        frame(&mut h, &mut doc, 4.0, Some(2));
        frame(&mut h, &mut doc, 5.0, None);
        frame(&mut h, &mut doc, 6.0, None);
        assert_eq!(h.done().len(), 4);
        for want in [5.0, 4.0, 3.0] {
            h.undo(&mut doc).unwrap();
            assert_eq!(guides(&doc, &TimelineRef::Scene(0)), [want]);
        }
        h.undo(&mut doc).unwrap();
        assert!(guides(&doc, &TimelineRef::Scene(0)).is_empty());
        h.redo(&mut doc).unwrap();
        assert_eq!(guides(&doc, &TimelineRef::Scene(0)), [3.0]);
        // A step after Undo or Redo isn't joined to the one before.
        frame(&mut h, &mut doc, 7.0, Some(1));
        assert_eq!(h.done().len(), 2);
    }

    /// Calls that change by an amount are all kept in the script.
    #[test]
    fn joined_scripts() {
        let j = |a: &str, b: &str| crate::join_jsfl(Some(a.into()), Some(b.into())).unwrap();
        assert_eq!(j("e.x = 1;", "e.x = 2;"), "e.x = 2;");
        assert_eq!(j("f('size', 1)", "f('size', 2)"), "f('size', 2)");
        assert_eq!(
            j("f('size', 1)", "f('url', 2)"),
            "f('size', 1)\nf('url', 2)"
        );
        assert_eq!(j("moveBy(1)", "moveBy(2)"), "moveBy(1)\nmoveBy(2)");
    }

    /// A document with a symbol "Sym", made before Object-level Undo is turned on.
    fn with_symbol() -> (Document, History) {
        let mut doc = Document::new_blank("t");
        let (c, _) = library::new_symbol(&doc, Some("Sym"), Kind::MovieClip, 1).unwrap();
        apply(&mut doc, &c).unwrap();
        let mut h = History::default();
        h.set_object_level(true);
        (doc, h)
    }

    /// The stage and the symbol each undo their own steps; a list stays when its timeline is left
    /// and is there again when it is entered.
    #[test]
    fn each_timeline_its_own_list() {
        let (mut doc, mut h) = with_symbol();
        let stage = TimelineRef::Scene(0);
        let sym = TimelineRef::Symbol("Sym".into());
        h.focus(&stage);
        h.run(&mut doc, "Stage 1", guide(&stage, 10.0)).unwrap();
        h.focus(&sym);
        assert!(!h.can_undo());
        h.run(&mut doc, "Sym 1", guide(&sym, 20.0)).unwrap();
        h.focus(&stage);
        h.run(&mut doc, "Stage 2", guide(&stage, 30.0)).unwrap();
        assert_eq!(labels(&h), ["Stage 1", "Stage 2"]);
        // Undo on the stage doesn't touch the symbol.
        h.undo(&mut doc);
        h.undo(&mut doc);
        assert!(guides(&doc, &stage).is_empty());
        assert_eq!(guides(&doc, &sym), [20.0]);
        h.focus(&sym);
        assert_eq!(labels(&h), ["Sym 1"]);
        h.undo(&mut doc);
        assert!(guides(&doc, &sym).is_empty());
        // The stage's redo list waits for it.
        h.focus(&stage);
        assert_eq!(h.redo(&mut doc).as_deref(), Some("Stage 1"));
        assert_eq!(guides(&doc, &stage), [10.0]);
    }

    /// Document-level Undo: one list whatever is being edited; switching forgets it.
    #[test]
    fn document_level_one_list_and_switching_clears() {
        let mut doc = Document::new_blank("t");
        let mut h = History::default();
        let stage = TimelineRef::Scene(0);
        h.run(&mut doc, "a", guide(&stage, 1.0)).unwrap();
        h.focus(&TimelineRef::Symbol("x".into()));
        assert_eq!(labels(&h), ["a"]);
        h.set_object_level(true);
        assert!(!h.can_undo());
        h.focus(&stage);
        h.run(&mut doc, "b", guide(&stage, 2.0)).unwrap();
        h.set_object_level(false);
        assert!(!h.can_undo());
        assert_eq!(guides(&doc, &stage), [2.0]);
    }

    /// Library and document changes aren't steps with Object-level Undo; a step that also
    /// changed the library leaves it when undone (Convert to Symbol keeps the symbol).
    #[test]
    fn library_parts_are_not_undone() {
        let (mut doc, mut h) = with_symbol();
        let stage = TimelineRef::Scene(0);
        h.focus(&stage);
        let (folder, _) = library::new_folder(&doc, None, 2).unwrap();
        h.run_document(&mut doc, "New Folder", folder).unwrap();
        assert!(!h.can_undo());
        let (sym2, name) = library::new_symbol(&doc, Some("Two"), Kind::Graphic, 3).unwrap();
        let both = Command::Batch(vec![sym2, guide(&stage, 5.0)]);
        h.run(&mut doc, "Convert", both).unwrap();
        h.undo(&mut doc);
        assert!(guides(&doc, &stage).is_empty());
        assert!(doc.timeline(&TimelineRef::Symbol(name.clone())).is_some());
        h.redo(&mut doc);
        assert_eq!(guides(&doc, &stage), [5.0]);
        assert!(doc.timeline(&TimelineRef::Symbol(name)).is_some());
    }

    /// Scenes moved or a symbol renamed: the lists follow their timelines.
    #[test]
    fn lists_follow_their_timelines() {
        let (mut doc, mut h) = with_symbol();
        let s0 = TimelineRef::Scene(0);
        let sym = TimelineRef::Symbol("Sym".into());
        h.focus(&sym);
        h.run(&mut doc, "in sym", guide(&sym, 7.0)).unwrap();
        h.focus(&s0);
        h.run(&mut doc, "on stage", guide(&s0, 8.0)).unwrap();
        let (c, _) = library::new_symbol(&doc, Some("Other"), Kind::Graphic, 4).unwrap();
        h.run_document(&mut doc, "x", c).unwrap();
        // The symbol renamed "Renamed" (the rename itself made elsewhere).
        let rename = crate::library::rename(&doc, "Sym", "Renamed", 5).unwrap();
        h.run_document(&mut doc, "Rename", rename).unwrap();
        h.retarget(&|t| match t {
            TimelineRef::Symbol(n) if n == "Sym" => Some(TimelineRef::Symbol("Renamed".into())),
            t => Some(t.clone()),
        });
        let renamed = TimelineRef::Symbol("Renamed".into());
        h.focus(&renamed);
        assert_eq!(labels(&h), ["in sym"]);
        h.undo(&mut doc);
        assert!(guides(&doc, &renamed).is_empty());
        // Scene 1 deleted: its list goes.
        h.focus(&s0);
        h.retarget(&|t| match t {
            TimelineRef::Scene(0) => None,
            t => Some(t.clone()),
        });
        assert!(!h.can_undo());
    }
}
