//! Moving, transforming, grouping and breaking apart what is selected.

use super::*;

/// The script of copies of the selection made that far from it. (A script's
/// `duplicateSelection` puts them right over it.)
fn duplicate_by(dx: f64, dy: f64) -> String {
    let (x, y) = (crate::jsfl::n(dx), crate::jsfl::n(dy));
    crate::jsfl::call_doc(&format!(
        "duplicateSelection();\n{}.moveSelectionBy({{x: {x}, y: {y}}})",
        crate::jsfl::DOC
    ))
}

impl Session {
    /// Modify ▸ Group: the selected elements and parts of shapes, as one group for each layer. The
    /// groups are selected.
    pub fn group_selection(&mut self) -> Result<(), String> {
        let els = self.selected_by_frame();
        if els.is_empty() && self.parts.is_empty() {
            return Ok(());
        }
        if self.on_armature() {
            return Err("An armature's parts can't be grouped.".into());
        }
        let (c, groups) = ide_command::group_selection(&self.doc, &els, &self.parts)
            .map_err(|e| e.to_string())?;
        self.parts.clear();
        self.selection.clear();
        self.edit("Group", c)?;
        self.selection = groups
            .into_iter()
            .map(|(f, element)| ElementRef {
                layer: f.layer,
                keyframe: f.keyframe,
                element,
            })
            .collect();
        // The top group's layer is current.
        if let Some(top) = self.selection.iter().map(|er| er.layer).min() {
            self.selected_layer = Some(top);
        }
        self.record(Some(crate::jsfl::doc("group")));
        Ok(())
    }

    /// Modify ▸ Align and the Align panel on the selected elements (to the stage if
    /// `align_to_stage`), as one step.
    pub fn align_selection(&mut self, op: ide_command::align::Op) -> Result<(), String> {
        if self.selection.is_empty() && self.parts.is_empty() {
            return Err("Select the elements to align.".into());
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        // Raw shapes: each piece that hangs together is one of the things aligned.
        if !self.parts.is_empty() {
            let mut f = self.lift_parts();
            let done = ide_command::align::apply_mixed(
                &self.doc,
                &paths,
                &mut f.lifted,
                op,
                self.align_to_stage,
            )
            .map_err(|e| e.to_string())?;
            if let Some((elements, _)) = done {
                f.pivot = None;
                self.merge_floating("Align", elements, f)?;
                self.record(Some(crate::jsfl::align(op, self.align_to_stage)));
            }
            return Ok(());
        }
        let cmd = ide_command::align::apply(&self.doc, &paths, op, self.align_to_stage)
            .map_err(|e| e.to_string())?;
        if let Some(c) = cmd {
            self.edit("Align", c)?;
            self.record(Some(crate::jsfl::align(op, self.align_to_stage)));
        }
        Ok(())
    }

    pub fn distribute_to_layers(&mut self) -> Result<(), String> {
        if self.selection.is_empty() && self.parts.is_empty() {
            return Err("Select the elements to distribute to layers.".into());
        }
        if self.current().group.is_some() {
            return Err("Leave the group to distribute its contents to layers.".into());
        }
        // A shape armature stays where it is, as in legacy 5.5.
        if self.selection.iter().any(|er| {
            ide_command::frame_ref_pub(&self.doc, &self.frame_of(*er))
                .is_some_and(ide_command::ik::is_shape)
        }) {
            return Ok(());
        }
        self.off_armature("Distribute to Layers", Self::distribute_selection)
    }

    pub(super) fn distribute_selection(&mut self) -> Result<(), String> {
        // Raw shapes too: their parts lifted first, one step in all.
        let (mut cmds, work, sel) =
            ide_command::lift_parts(&self.doc, &self.selected_by_frame(), &self.parts)
                .map_err(|e| e.to_string())?;
        let (cmd, first, n) =
            ide_command::layers::distribute(&work, &sel).map_err(|e| e.to_string())?;
        cmds.push(cmd);
        let cmd = Command::Batch(cmds);
        self.parts.clear();
        self.edit("Distribute to Layers", cmd)?;
        self.record(Some(crate::jsfl::doc("distributeToLayers")));
        // The new layers have one keyframe each, unless they start after frame 0.
        self.selection = (first..first + n)
            .filter_map(|layer| {
                let l = self.timeline()?.layers.as_ref()?.iter().nth(layer)?;
                let keyframe = l.frames.as_ref()?.items.len().checked_sub(1)?;
                Some(ElementRef {
                    layer,
                    keyframe,
                    element: 0,
                })
            })
            .collect();
        self.selected_layer = Some(first);
        Ok(())
    }

    /// Modify ▸ Transform ▸ Distort on the selected shape: the corners of its bounds to
    /// `corners` (the edited timeline's pixels; top left, top right, bottom right, bottom
    /// left).
    pub fn distort_selection(&mut self, corners: [(f64, f64); 4]) -> Result<(), String> {
        let Some(er) = self.selected_one() else {
            return Err("Select one shape to distort.".into());
        };
        let cmd = ide_command::transform::distort(&self.doc, &self.path(er), corners)
            .map_err(|e| e.to_string())?;
        self.edit("Distort", cmd)
    }

    /// The Transform panel: a field (rotation, a scale, a skew) set on each selected element,
    /// one History step.
    pub fn set_transform_props(
        &mut self,
        fields: &[(ide_command::transform::Prop, f64)],
    ) -> Result<(), String> {
        if self.selection.is_empty() && self.parts.is_empty() {
            return Err("Select the elements to transform.".into());
        }
        // With raw shapes: everything about the selection's middle.
        if !self.parts.is_empty() {
            let m = if self.selection.is_empty() {
                self.parts_matrix()
            } else {
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
            };
            if let Some(c) = self.selection_pivot()
                && let Some(by) = ide_command::transform::set_about(m, fields, c)
            {
                self.transform_mixed(by, "Transform")?;
                let l = ide_command::transform::Op::Matrix([by[0], by[1], by[2], by[3]]);
                self.record(Some(crate::jsfl::transform(l)));
            }
            return Ok(());
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        // Several things: all about the selection's point.
        let about = (paths.len() > 1).then(|| self.selection_pivot()).flatten();
        // In motion tweens: keyed at this frame.
        let f = self.edit_at();
        let keyed =
            ide_command::motion::set_props_in_spans(&self.doc, &paths, f, fields, about, false);
        let c = match keyed {
            Some(c) => c.map(Some),
            None => ide_command::transform::set_about_point(&self.doc, &paths, fields, about),
        }
        .map_err(|e| e.to_string())?;
        if let Some(c) = c {
            self.edit("Transform", c)?;
            let jsfl: Vec<String> = fields
                .iter()
                .map(|&(p, v)| crate::jsfl::transform_prop(p, v, paths.len()))
                .collect();
            self.record(Some(jsfl.join("\n")));
        }
        Ok(())
    }

    /// The Transform panel's Duplicate Selection and Transform: the selection copied in
    /// place, the copies selected and given the panel's fields (as History steps
    /// Duplicate and Transform).
    pub fn duplicate_and_transform(
        &mut self,
        fields: &[(ide_command::transform::Prop, f64)],
    ) -> Result<(), String> {
        if self.selection.is_empty() && self.parts.is_empty() {
            return Err("Select the elements to duplicate.".into());
        }
        if self.on_armature() {
            return Err(ide_command::ik_follow::NO_OBJECTS.into());
        }
        if !self.parts.is_empty() {
            let before = self.history.position();
            let parts = self.parts.clone();
            if !self.selection.is_empty() {
                self.parts.clear();
                self.duplicate_and_transform(&[])?;
                self.parts = parts;
            }
            self.float_copies();
            self.set_transform_props(fields)?;
            let n = self.history.position() - before;
            if n > 1 {
                self.history.merge_last(n, "Duplicate");
            }
            return Ok(());
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let (c, copies) =
            ide_command::transform::duplicate(&self.doc, &paths).map_err(|e| e.to_string())?;
        self.edit("Duplicate", c)?;
        self.record(Some(crate::jsfl::call_doc("duplicateSelection()")));
        self.selection = copies
            .iter()
            .map(|p| ElementRef {
                layer: p.layer,
                keyframe: p.keyframe,
                element: p.element.last().copied().unwrap_or(0),
            })
            .collect();
        if !fields.is_empty() {
            self.set_transform_props(fields)?;
        }
        Ok(())
    }

    /// Properties ▸ W / H on the one selected element: scaled by `kx` × `ky` about the point the
    /// panel shows as X and Y. In a motion tween, keyed at this frame as a transform.
    pub fn panel_resize(&mut self, kx: f64, ky: f64) -> Result<(), String> {
        let [er] = self.selection[..] else {
            return self.transform_selection(ide_command::transform::Op::Scale(kx, ky));
        };
        let p = self.path(er);
        // Its registration point stays where it is at this frame.
        let f = self.edit_at();
        if let Some((x, y)) = ide_command::motion::span_of(&self.doc, &p, f)
            .and_then(|_| ide_command::motion::posed(&self.doc, &p, f))
            .and_then(|e| ide_command::transform::panel_anchor_of(&self.doc, &e))
        {
            let by = [kx, 0.0, 0.0, ky, x * (1.0 - kx), y * (1.0 - ky)];
            if let Some(c) = ide_command::motion::transform_by_in_span(&self.doc, &p, f, by, false)
            {
                self.edit("Size", c.map_err(|e| e.to_string())?)?;
                self.record(Some(crate::jsfl::transform(
                    ide_command::transform::Op::Scale(kx, ky),
                )));
            }
            return Ok(());
        }
        let Some(c) = ide_command::transform::panel_resize(&self.doc, &p, kx, ky)
            .map_err(|e| e.to_string())?
        else {
            return Ok(());
        };
        self.edit("Size", c)?;
        if let Some(m) =
            ide_command::element(&self.doc, &p).map(ide_command::transform::panel_matrix)
        {
            let n = crate::jsfl::n;
            self.record(Some(format!(
                "{}.selection[0].matrix = {{a:{}, b:{}, c:{}, d:{}, tx:{}, ty:{}}};",
                crate::jsfl::DOC,
                n(m[0]),
                n(m[1]),
                n(m[2]),
                n(m[3]),
                n(m[4]),
                n(m[5])
            )));
        }
        Ok(())
    }

    pub fn transform_selection(&mut self, op: ide_command::transform::Op) -> Result<(), String> {
        if self.selection.is_empty() && self.selected_path().is_some() {
            use ide_command::transform::Op;
            let turn = |a: f64, k: f64| {
                let r = a.to_radians();
                [k * r.cos(), k * r.sin(), -k * r.sin(), k * r.cos()]
            };
            let l = match op {
                Op::Rotate(a) => turn(a, 1.0),
                Op::Scale(x, y) => [x, 0.0, 0.0, y],
                Op::ScaleRotate(k, a) => turn(a, k),
                Op::Matrix(m) => m,
                Op::Skew(..) | Op::RemoveTransform => {
                    return Err("A motion path can't be skewed or reset here.".into());
                }
            };
            return self.transform_path(l, None);
        }
        if self.selection.is_empty() && self.parts.is_empty() {
            return Err("Select the elements to transform.".into());
        }
        // With raw shapes: everything about the selection's middle.
        if !self.parts.is_empty() {
            if let Some(c) = self.selection_pivot()
                && let Some(by) = ide_command::transform::about_point(op, self.parts_matrix(), c)
            {
                self.transform_mixed(by, "Transform")?;
                self.record(Some(crate::jsfl::transform(op)));
            }
            return Ok(());
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        // In motion tweens: keyed at this frame.
        let f = self.edit_at();
        if let Some(c) = ide_command::motion::transform_in_spans(&self.doc, &paths, f, op) {
            self.edit("Transform", c.map_err(|e| e.to_string())?)?;
            self.record(Some(crate::jsfl::transform(op)));
            return Ok(());
        }
        if let Some(c) =
            ide_command::transform::apply(&self.doc, &paths, op).map_err(|e| e.to_string())?
        {
            self.edit("Transform", c)?;
            self.record(Some(crate::jsfl::transform(op)));
        }
        Ok(())
    }

    /// Modify ▸ Ungroup (`ungroup`) or Break Apart: each selected group (or, breaking apart,
    /// drawing object) taken apart, as one step.
    pub fn take_apart_selection(&mut self, ungroup: bool) -> Result<(), String> {
        if ungroup {
            return self.take_apart(true);
        }
        // A shape armature's shape is what is left of it.
        let shape = |s: &Self, er: &ElementRef| {
            ide_command::frame_ref_pub(&s.doc, &s.frame_of(*er))
                .is_some_and(ide_command::ik::is_shape)
        };
        if self.selection.iter().any(|er| shape(self, er)) {
            let only = self.selection.iter().all(|er| shape(self, er));
            return self.off_armature("Break Apart", |s| {
                if only {
                    s.selection.clear();
                    s.record(Some(crate::jsfl::doc("breakApart")));
                    return Ok(());
                }
                s.take_apart(false)
            });
        }
        self.off_armature("Break Apart", |s| s.take_apart(false))
    }

    pub(super) fn take_apart(&mut self, ungroup: bool) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let fonts = self.renderer.fonts().map(|f| &**f);
        // Nothing that comes apart: nothing happens.
        let Ok(cmds) = ide_command::take_apart::take_apart(&self.doc, &paths, ungroup, fonts)
        else {
            return Ok(());
        };
        if cmds.is_empty() {
            return Ok(());
        }
        self.selection.clear();
        let before = self.doc.clone();
        self.edit(
            if ungroup { "Ungroup" } else { "Break Apart" },
            Command::Batch(cmds),
        )?;
        // The pieces stay selected, what can't come apart too.
        let pieces = (ide_command::take_apart::pieces(&before, &self.doc, &paths).iter())
            .filter_map(|p| {
                Some(ElementRef {
                    layer: p.layer,
                    keyframe: p.keyframe,
                    element: *p.element.last()?,
                })
            })
            .collect();
        self.select_these(pieces);
        self.record(Some(crate::jsfl::doc(if ungroup {
            "unGroup"
        } else {
            "breakApart"
        })));
        Ok(())
    }

    pub fn delete_selection(&mut self) -> Result<(), String> {
        if self.selected_path().is_some() {
            return self.delete_path();
        }
        if self.selection.is_empty() && self.parts.is_empty() {
            return Ok(());
        }
        // One step per frame touched, as one batch.
        let mut by_frame: std::collections::BTreeMap<(usize, usize), Vec<usize>> =
            Default::default();
        for er in &self.selection {
            by_frame
                .entry((er.layer, er.keyframe))
                .or_default()
                .push(er.element);
        }
        let mut cmds = Vec::new();
        for ((layer, keyframe), els) in by_frame {
            // Inside a group: its members' list.
            let frame = self.frame_of(ElementRef {
                layer,
                keyframe,
                element: 0,
            });
            cmds.push(
                ide_command::delete_elements(&self.doc, &frame, &els).map_err(|e| e.to_string())?,
            );
        }
        // With a selected part (a mixed selection): it goes too, in the same step.
        let elements = (!cmds.is_empty()).then_some(Command::Batch(cmds));
        let cmd = self.with_part(elements, ide_geom::select::delete)?;
        self.selection.clear();
        if let Some(c) = cmd {
            self.edit("Delete", c)?;
            self.record(Some(crate::jsfl::doc("deleteSelection")));
        }
        Ok(())
    }

    /// Edit ▸ Duplicate: copies of the selected elements (or the selected piece of a raw shape) on
    /// top of them, 10 screen pixels right and down, selected (at 25% the copy is 40 pixels off).
    /// One step.
    pub fn duplicate(&mut self) -> Result<(), String> {
        if self.on_armature() {
            return Err(ide_command::ik_follow::NO_OBJECTS.into());
        }
        let d = (10.0 / self.zoom * 20.0).round() / 20.0;
        if let Some((frame, _)) = self.part() {
            let frame = frame.clone();
            let mut items = self.copy_selection()?;
            let bindings = ide_command::databinding::renumber_copies(
                &self.doc,
                &frame.timeline,
                &mut items,
                true,
            );
            let (mut cmd, added, raw) =
                ide_command::paste_pieces(&self.doc, &frame, &items, (d, d), false)
                    .map_err(|e| e.to_string())?;
            if let Some(b) = bindings {
                cmd = Command::Batch(vec![b, cmd]);
            }
            self.parts.clear();
            self.edit("Duplicate", cmd)?;
            self.record(Some(duplicate_by(d, d)));
            self.select_pieces(&frame, &raw);
            self.selection = added
                .into_iter()
                .map(|element| ElementRef {
                    layer: frame.layer,
                    keyframe: frame.keyframe,
                    element,
                })
                .collect();
            return Ok(());
        }
        if self.selection.is_empty() {
            return Ok(());
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|&er| self.path(er)).collect();
        let (c, copies) =
            ide_command::transform::duplicate(&self.doc, &paths).map_err(|e| e.to_string())?;
        let mut cmds = vec![c];
        cmds.extend(copies.iter().map(|p| Command::Translate {
            path: p.clone(),
            dx: d,
            dy: d,
        }));
        self.edit("Duplicate", Command::Batch(cmds))?;
        self.record(Some(duplicate_by(d, d)));
        self.selection = copies
            .iter()
            .filter_map(|p| {
                Some(ElementRef {
                    layer: p.layer,
                    keyframe: p.keyframe,
                    element: *p.element.last()?,
                })
            })
            .collect();
        Ok(())
    }

    /// Moves the selection by `dx`, `dy` stage pixels as one step.
    /// Option-drag with the Selection tool: a copy of the selection moved by `dx`, `dy`, the
    /// original left where it was (one History step; legacy 5.5's label not probed).
    pub fn copy_selection_by(&mut self, dx: f64, dy: f64) -> Result<(), String> {
        if self.on_armature() {
            return Err(ide_command::ik_follow::NO_OBJECTS.into());
        }
        let before = self.history.position();
        let parts = std::mem::take(&mut self.parts);
        let items = self.copy_selection()?;
        if items.is_empty() && parts.is_empty() {
            return Ok(());
        }
        if !items.is_empty() {
            self.paste_home = Some(self.current().timeline.clone());
            self.paste(&items, None)?;
        }
        // Pieces of raw shapes: copies of them move, in their own frames.
        if !parts.is_empty() {
            self.parts = parts;
            self.float_copies();
        }
        self.move_selection(dx, dy);
        let n = self.history.position().saturating_sub(before);
        if n > 1 {
            self.history.merge_last(n, "Move");
        }
        if n > 0 {
            self.record(Some(duplicate_by(dx, dy)));
        }
        Ok(())
    }

    /// An arrow key: the selection moves; pressed again and again it is one step (legacy 5.5).
    pub fn nudge(&mut self, dx: f64, dy: f64) {
        let n = self.history.position();
        let on = (self.revision, self.current().frame, self.selection.clone());
        let again = self.nudged.take() == Some(on);
        self.move_selection(dx, dy);
        if self.history.position() == n + 1 {
            if again {
                self.history.join_last();
            }
            self.nudged = Some((self.revision, self.current().frame, self.selection.clone()));
        }
    }

    pub fn move_selection(&mut self, dx: f64, dy: f64) {
        // A path selected on its own: the whole tween moves.
        if let Some((x, y, _, _)) = self.selected_path_bounds()
            && (dx != 0.0 || dy != 0.0)
        {
            if let Err(e) = self.set_path_bounds([Some(x + dx), Some(y + dy), None, None], "Move") {
                eprintln!("motion path: {e}");
            }
            return;
        }
        if (self.selection.is_empty() && self.parts.is_empty()) || (dx == 0.0 && dy == 0.0) {
            return;
        }
        // A 3D clip moves in 3D (its matrix3D and centre), so it goes where it is dragged.
        let cmds: Vec<Command> = self
            .selection
            .iter()
            .map(|&er| {
                let path = self.path(er);
                match ide_command::element(&self.doc, &path) {
                    Some(PageElement::SymbolInstance(i)) if i.matrix_3d.is_some() => {
                        ide_command::three_d::move_by(
                            &self.doc,
                            std::slice::from_ref(&path),
                            self.edit_at(),
                            [dx, dy, 0.0],
                        )
                        .unwrap_or(Command::Translate { path, dx, dy })
                    }
                    _ => Command::Translate { path, dx, dy },
                }
            })
            .collect();
        // A selected part (alone, or with elements) is cut out, moved and merged again; where it
        // lands stays selected, as in legacy 5.5.
        // Those in motion tweens: each tween's path keyed at this frame.
        let f = self.edit_at();
        let tweened =
            |er: &ElementRef| ide_command::motion::span_of(&self.doc, &self.path(*er), f).is_some();
        let cmd = if self.selection.iter().any(tweened) {
            let paths: Vec<ElementPath> = self.selection.iter().map(|&er| self.path(er)).collect();
            let at = std::cell::Cell::new(0);
            let c = ide_command::motion::in_turn(&self.doc, cmds, |d, _| {
                let p = &paths[at.replace(at.get() + 1)];
                ide_command::motion::move_in_span(d, p, f, dx, dy)
            });
            match c {
                Ok(c) => Some(c),
                Err(e) => {
                    eprintln!("move: {e}");
                    return;
                }
            }
        } else {
            (!cmds.is_empty()).then_some(Command::Batch(cmds))
        };
        let done = match cmd {
            Some(c) if self.parts.is_empty() => self.edit("Move", c),
            elements => {
                let by = [1.0, 0.0, 0.0, 1.0, dx, dy];
                let m = self.parts_matrix();
                let r = self.warp_parts("Move", elements, Some(by), |p| {
                    ide_geom::ops::transform(p, [1.0, 0.0, 0.0, 1.0, dx * 20.0, dy * 20.0])
                });
                // A move doesn't change what the Transform panel shows.
                if let Some(f) = &mut self.floating {
                    f.m = m;
                }
                r
            }
        };
        if let Err(e) = &done {
            eprintln!("move: {e}");
        }
        if done.is_ok() {
            self.record(Some(crate::jsfl::doc_call(
                "moveSelectionBy",
                &[format!(
                    "{{x: {}, y: {}}}",
                    crate::jsfl::n(dx),
                    crate::jsfl::n(dy)
                )],
            )));
        }
    }
}
