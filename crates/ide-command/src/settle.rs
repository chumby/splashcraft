//! What every edit leaves to do, whoever makes it (the app, a script, the MCP server):
//! armatures follow it and shape tweens are paired again, as part of the same step.

use std::sync::Arc;

use ide_model::{Document, TimelineRef};

use crate::{Command, Error, History, ik_follow, morph};

/// Runs on `doc` (with `run`) what an edit that took it there from `old` leaves to do. `frame`
/// is the frame shown on a timeline ([`ik_follow::follow`]). Returns whether there was any.
pub fn settle<E>(
    old: &Document,
    doc: &mut Document,
    frame: &dyn Fn(&TimelineRef) -> u32,
    mut run: impl FnMut(&mut Document, Command) -> Result<(), E>,
) -> Result<bool, E> {
    let mut any = false;
    if let Some(c) = ik_follow::follow(old, doc, frame) {
        run(doc, c)?;
        any = true;
    }
    // On the document as it is now: these set whole timelines.
    for c in morph::refresh(old, doc) {
        run(doc, c)?;
        any = true;
    }
    Ok(any)
}

impl History {
    /// [`run`](Self::run) and [`settle`], as one step; nothing is done if either fails.
    ///
    /// `old` is the document before, needed where it has armatures or shape tweens
    /// ([`ik_follow::watched`]) and where Undo is object-level. Elsewhere `None` saves the
    /// copy an edit makes of what it changes while `old` is held.
    pub fn run_settled(
        &mut self,
        doc: &mut Document,
        label: &str,
        command: Command,
        old: Option<Arc<Document>>,
        frame: &dyn Fn(&TimelineRef) -> u32,
    ) -> Result<(), Error> {
        self.run(doc, label, command)?;
        let old = match old {
            Some(d) => d,
            None if !ik_follow::watched(doc) => return Ok(()),
            // Its first armature or shape tween: the step taken back, on a copy.
            None => {
                let mut d = doc.clone();
                if let Some(s) = self.done().last() {
                    crate::apply(&mut d, &s.inverse)?;
                }
                Arc::new(d)
            }
        };
        let mut steps = 1;
        let r = settle(&old, doc, frame, |doc, c| {
            self.run(doc, label, c)?;
            steps += 1;
            Ok(())
        });
        self.merge_last(steps, label);
        if r.is_err() {
            self.undo(doc);
            self.undone.clear();
        }
        r.map(|_| ())
    }
}
