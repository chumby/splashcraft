//! Bones: the Bone and Bind tools, posing, the IK settings.

use super::*;

impl Session {
    /// The current layer's name when it is an armature's (where nothing can be drawn).
    pub fn armature_layer(&self) -> Option<String> {
        let li = self.selected_layer.unwrap_or(0);
        let l = self.timeline()?.layers.as_ref()?.iter().nth(li)?;
        ide_command::ik::is_armature(l).then(|| l.name.clone().unwrap_or_default())
    }

    /// Whether part of the selection is an armature's: nothing can be grouped or duplicated with it
    /// (legacy 5.5).
    pub fn on_armature(&self) -> bool {
        (self.selection.iter())
            .any(|er| ide_command::ik_follow::is_span(&self.doc, &self.frame_of(*er)))
    }

    /// Runs `what` on the selection, the armatures it is on first made plain instances as they are
    /// shown here (legacy 5.5 does so for what they can't stay an armature through). One
    /// History step.
    pub(super) fn off_armature(
        &mut self,
        label: &str,
        what: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let frames: Vec<_> = self.selection.iter().map(|er| self.frame_of(*er)).collect();
        let c = ide_command::ik_follow::undone(&self.doc, &frames, self.edit_at())
            .map_err(|e| e.to_string())?;
        let Some(c) = c else { return what(self) };
        let before = self.history.position();
        let sel = self.selection.clone();
        self.edit(label, c)?;
        self.selection = sel;
        let r = what(self);
        let n = self.history.position().saturating_sub(before);
        if r.is_err() {
            self.undo();
        } else if n > 1 {
            self.history.merge_last(n, label);
        }
        r
    }

    /// Modify ▸ Timeline ▸ Distribute to Layers: each selected element onto a layer of its
    /// own; they stay selected, on the new layers.
    /// The Bone tool: a bone from instance `head` (the drag's start `from`, the edited
    /// timeline's pixels) to instance `tail` (its end `to`). The armature's instances are
    /// selected after, its layer current.
    pub fn add_bone(
        &mut self,
        head: ElementRef,
        from: (f64, f64),
        tail: ElementRef,
        to: (f64, f64),
    ) -> Result<(), String> {
        let seed = format!(
            "{:?} {}",
            web_time::SystemTime::now(),
            self.history.position()
        );
        // Frames into the head's span (its armature's, when it is in one).
        let offset = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(head.layer))
            .and_then(|l| l.frames.as_ref()?.iter().nth(head.keyframe))
            .map_or(0, |f| {
                self.current().frame.saturating_sub(f.index.unwrap_or(0))
            });
        let cmd = ide_command::ik::bone_with(
            &self.doc,
            (&self.path(head), from),
            (&self.path(tail), to),
            &seed,
            offset,
            crate::prefs::behavior().ik_auto_point,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Bone", cmd)?;
        // The armature's layer and its instances.
        let Some(layers) = self.timeline().and_then(|t| t.layers.as_ref()) else {
            return Ok(());
        };
        let layer =
            if ide_command::ik::is_armature(layers.iter().nth(head.layer).ok_or("no layer")?) {
                head.layer
            } else {
                head.layer.min(tail.layer)
            };
        let frame = self.current().frame;
        let found = layers.iter().nth(layer).and_then(|l| {
            l.frames.as_ref()?.iter().enumerate().find(|(_, f)| {
                let i = f.index.unwrap_or(0);
                i <= frame && frame < i + f.duration()
            })
        });
        if let Some((keyframe, f)) = found {
            let n = f.elements.as_ref().map_or(0, |l| l.items.len());
            self.selection = (0..n)
                .map(|element| ElementRef {
                    layer,
                    keyframe,
                    element,
                })
                .collect();
        }
        self.selected_layer = Some(layer);
        Ok(())
    }

    /// The Bind tool's `edit` on the shape armature keyframe `keyframe` of layer `layer`.
    pub fn bind_edit(
        &mut self,
        layer: usize,
        keyframe: usize,
        edit: ide_command::ik_shape::BindEdit,
    ) -> Result<(), String> {
        let fp = ide_command::FramePath {
            timeline: self.current().timeline.clone(),
            layer,
            keyframe,
            group: Vec::new(),
        };
        if let Some(cmd) =
            ide_command::ik_shape::bind(&self.doc, &fp, edit).map_err(|e| e.to_string())?
        {
            self.edit("Bind", cmd)?;
        }
        Ok(())
    }

    /// Whether `er` is a shape on an ordinary layer (the Bone tool can put bones in it).
    pub fn is_plain_shape(&self, er: ElementRef) -> bool {
        let armature = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(er.layer))
            .is_some_and(ide_command::ik::is_armature);
        !armature
            && matches!(
                ide_command::element(&self.doc, &self.path(er)),
                Some(ide_model::PageElement::Shape(_))
            )
    }

    /// Whether `er` is a plain shape with strokes but no fills: the Bone tool refuses it
    /// ("IK Bone cannot be applied to stroke.").
    pub fn is_stroke_only_shape(&self, er: ElementRef) -> bool {
        self.is_plain_shape(er)
            && matches!(
                ide_command::element(&self.doc, &self.path(er)),
                Some(ide_model::PageElement::Shape(sh))
                    if sh.fills.as_ref().is_none_or(|f| f.iter().next().is_none())
            )
    }

    /// Whether `er` is on a shape armature's keyframe (its `ik container` instance).
    pub fn is_shape_armature(&self, er: ElementRef) -> bool {
        self.timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(er.layer))
            .filter(|l| ide_command::ik::is_armature(l))
            .and_then(|l| l.frames.as_ref()?.iter().nth(er.keyframe))
            .is_some_and(ide_command::ik::is_shape)
    }

    /// The Bone tool in a shape: a bone from `from` to `to` (the edited timeline's pixels)
    /// in shape `head`, or from joint `node` of the shape armature `head` is on.
    pub fn add_shape_bone(
        &mut self,
        head: ElementRef,
        node: Option<&str>,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), String> {
        // How far into the armature's span the bone is drawn (a posed armature: there).
        let offset = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(head.layer))
            .and_then(|l| l.frames.as_ref()?.iter().nth(head.keyframe))
            .map_or(0, |f| {
                self.current().frame.saturating_sub(f.index.unwrap_or(0))
            });
        let cmd = ide_command::ik_shape::shape_bone_at(
            &self.doc,
            &self.path(head),
            offset,
            from,
            to,
            node,
            now(),
        )
        .map_err(|e| e.to_string())?;
        self.edit("Bone", cmd)?;
        // The armature's layer (where the shape's was) and its instance.
        let layer = head.layer;
        let frame = self.current().frame;
        let found = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
            .and_then(|l| {
                l.frames.as_ref()?.iter().enumerate().find_map(|(k, f)| {
                    let i = f.index.unwrap_or(0);
                    (i <= frame && frame < i + f.duration())
                        .then(|| (k, f.elements.as_ref().map_or(0, |l| l.items.len())))
                })
            });
        if let Some((keyframe, n)) = found {
            self.selection = (0..n)
                .map(|element| ElementRef {
                    layer,
                    keyframe,
                    element,
                })
                .collect();
        }
        self.selected_layer = Some(layer);
        Ok(())
    }

    /// Sets the selected bone's settings (the Properties panel's IK Bone).
    /// IK Bone Properties' name: the selected bone's `boneName`, legacy 5.5's step "IK Change".
    pub fn rename_bone(&mut self, name: &str) -> Result<(), String> {
        let Some((layer, keyframe, tail)) = self.selected_bone.clone() else {
            return Ok(());
        };
        let frame = ide_command::FramePath {
            timeline: self.current().timeline.clone(),
            layer,
            keyframe,
            group: Vec::new(),
        };
        let f = ide_command::frame_ref_pub(&self.doc, &frame).ok_or("No armature.")?;
        let mut b = ide_command::ik::bone_settings(f, &tail).ok_or("No bone.")?;
        b.name = name.to_owned();
        let cmd = ide_command::ik::set_bone_settings(&self.doc, &frame, &tail, &b)
            .map_err(|e| e.to_string())?;
        self.edit("IK Change", cmd)
    }

    pub fn set_bone_settings(&mut self, s: &ide_command::ik::BoneSettings) -> Result<(), String> {
        let Some((layer, keyframe, tail)) = self.selected_bone.clone() else {
            return Ok(());
        };
        let frame = ide_command::FramePath {
            timeline: self.current().timeline.clone(),
            layer,
            keyframe,
            group: Vec::new(),
        };
        let cmd = ide_command::ik::set_bone_settings(&self.doc, &frame, &tail, s)
            .map_err(|e| e.to_string())?;
        // One step while the same bone's settings change edit after edit (a dragged field).
        let join = self
            .restyled
            .as_ref()
            .is_some_and(|(l, _, n)| *l == format!("bone {tail}") && *n == self.history.position());
        self.edit("Bone Properties", cmd)?;
        if join {
            self.history.merge_last(2, "Bone Properties");
        }
        self.restyled = Some((format!("bone {tail}"), Vec::new(), self.history.position()));
        Ok(())
    }

    /// Sets armature layer `layer`'s settings (the Properties panel's IK Armature), the
    /// ease of the pose holding `frame`.
    pub fn set_armature_settings(
        &mut self,
        layer: usize,
        frame: u32,
        a: &ide_command::ik::ArmatureSettings,
    ) -> Result<(), String> {
        let Some((keyframe, f)) = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
            .and_then(|l| {
                l.frames.as_ref()?.iter().enumerate().find(|(_, f)| {
                    let i = f.index.unwrap_or(0);
                    i <= frame && frame < i + f.duration()
                })
            })
        else {
            return Ok(());
        };
        let pose = ide_command::ik::pose_at(f, frame - f.index.unwrap_or(0));
        let path = ide_command::FramePath {
            timeline: self.current().timeline.clone(),
            layer,
            keyframe,
            group: Vec::new(),
        };
        let cmd = ide_command::ik::set_armature_settings(&self.doc, &path, pose, a)
            .map_err(|e| e.to_string())?;
        let join = self.restyled.as_ref().is_some_and(|(l, _, n)| {
            *l == format!("armature {layer}") && *n == self.history.position()
        });
        self.edit("Armature Properties", cmd)?;
        if join {
            self.history.merge_last(2, "Armature Properties");
        }
        self.restyled = Some((
            format!("armature {layer}"),
            Vec::new(),
            self.history.position(),
        ));
        Ok(())
    }

    /// An armature instance `er` and the point of it under `at` (the edited timeline's
    /// pixels), in its own pixels, as shown at the current frame: where a pose drag grabs it.
    /// `None` when `er` isn't an armature's instance.
    pub fn ik_grab(&self, er: ElementRef, at: (f64, f64)) -> Option<((f64, f64), Option<String>)> {
        // With Edit Multiple Frames a drag moves the instance.
        if self.onion.multiple {
            return None;
        }
        let l = self.timeline()?.layers.as_ref()?.iter().nth(er.layer)?;
        if !ide_command::ik::is_armature(l) {
            return None;
        }
        let f = l.frames.as_ref()?.iter().nth(er.keyframe)?;
        let offset = self.current().frame.checked_sub(f.index.unwrap_or(0))?;
        // A shape armature: the bone nearest the press takes hold.
        if ide_command::ik::is_shape(f) {
            let (node, grab) = ide_command::ik::shape_grab(f, offset, at)?;
            return Some((grab, Some(node)));
        }
        let item = f.elements.as_ref()?.items.get(er.element)?;
        let ide_model::Item::Typed(e) = item else {
            return None;
        };
        let posed =
            ide_tween::xfl::ik_pose(f, offset).and_then(|mut v| v.get_mut(er.element)?.take());
        let Some(ide_model::PageElement::SymbolInstance(i)) = posed.as_ref().or(Some(e)) else {
            return None;
        };
        i.name.as_ref()?;
        let m = i.matrix.as_ref().and_then(|w| w.get()).map_or(
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            ide_model::geom::Matrix::values,
        );
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-12 {
            return None;
        }
        let (x, y) = (at.0 - m[4], at.1 - m[5]);
        Some((
            ((m[3] * x - m[2] * y) / det, (m[0] * y - m[1] * x) / det),
            None,
        ))
    }

    /// Whether `er` is the shape of a shape armature.
    pub fn is_bent_shape(&self, er: ElementRef) -> bool {
        let layers = self.timeline().and_then(|t| t.layers.as_ref());
        layers
            .and_then(|l| l.iter().nth(er.layer))
            .filter(|l| ide_command::ik::is_armature(l))
            .and_then(|l| l.frames.as_ref()?.iter().nth(er.keyframe))
            .is_some_and(ide_command::ik::is_shape)
    }

    /// A pose drag: armature instance `er`'s point `grab` (its own pixels) pulled to `to`;
    /// one History step while the drag lasts. `node`: the node that took hold (a shape
    /// armature's, from [`Self::ik_grab`]), else the instance's own.
    pub fn ik_drag(
        &mut self,
        er: ElementRef,
        grab: (f64, f64),
        node: Option<&str>,
        to: (f64, f64),
        single: bool,
    ) -> Result<(), String> {
        let Some(l) = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(er.layer))
        else {
            return Ok(());
        };
        let Some(f) = l.frames.as_ref().and_then(|fs| fs.iter().nth(er.keyframe)) else {
            return Ok(());
        };
        let offset = self.current().frame.saturating_sub(f.index.unwrap_or(0));
        let Some(name) = node.map(str::to_owned).or_else(|| {
            f.elements
                .as_ref()
                .and_then(|l| match l.items.get(er.element) {
                    Some(ide_model::Item::Typed(ide_model::PageElement::SymbolInstance(i))) => {
                        i.name.clone()
                    }
                    _ => None,
                })
        }) else {
            return Ok(());
        };
        let fp = ide_command::FramePath {
            timeline: self.current().timeline.clone(),
            layer: er.layer,
            keyframe: er.keyframe,
            group: Vec::new(),
        };
        let key = format!("ikdrag {} {}", er.layer, er.element);
        let join = self
            .restyled
            .as_ref()
            .is_some_and(|(l, _, n)| *l == key && *n == self.history.position());
        if !join || self.ik_drag_start.is_none() {
            self.ik_drag_start = Some(f.clone());
        }
        let cmd = ide_command::ik::drag_pose_with(
            &self.doc,
            &fp,
            offset,
            &name,
            grab,
            to,
            self.ik_drag_start.as_ref(),
            single,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Move Pose", cmd)?;
        if join {
            self.history.merge_last(2, "Move Pose");
        }
        self.restyled = Some((key, Vec::new(), self.history.position()));
        Ok(())
    }
}
