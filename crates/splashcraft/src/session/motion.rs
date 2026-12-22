//! Motion tweens' paths and properties, and 3D.

use super::*;

/// The inverse of `m` (the identity if `m` is singular).
/// A selected motion tween's path (`Session::motion_path`).
#[derive(Debug, Clone)]
pub struct MotionPath {
    pub fp: ide_command::FramePath,
    /// The transformation point at frame 0.
    pub origin: (f64, f64),
    pub segments: Vec<ide_command::motion_path::Segment>,
    pub motion: ide_tween::motion::Motion,
    pub duration: u32,
}

/// A 3D clip's unit X, Y and Z axes (rows).
pub type Axes3D = [[f64; 3]; 3];

impl Session {
    /// The selected instance's motion path, when it is a motion tween's: the span, the
    /// transformation point at frame 0 (timeline coordinates) and the path's segments
    /// (offsets from it).
    pub fn motion_path(&self) -> Option<MotionPath> {
        let fp = match self.selection[..] {
            [er] => {
                let p = self.path(er);
                ide_command::motion::span_of(&self.doc, &p, self.edit_at())?.0
            }
            _ => self.selected_path()?,
        };
        self.motion_path_of(fp)
    }

    /// The motion path the stage shows: the selected instance's or path's, else the current layer's
    /// tween's at the playhead (legacy 5.5 shows it with nothing selected).
    pub fn shown_motion_path(&self) -> Option<MotionPath> {
        self.motion_path().or_else(|| {
            let (fp, _) = ide_command::motion::span_at(
                &self.doc,
                &self.current().timeline,
                self.selected_layer?,
                self.current().frame,
            )?;
            self.motion_path_of(fp)
        })
    }

    /// The motion path selected on its own, while it holds: nothing else selected and the
    /// playhead still in its span, which still moves.
    pub fn selected_path(&self) -> Option<ide_command::FramePath> {
        let fp = self.path_pick.as_ref()?;
        if !self.selection.is_empty() || !self.parts.is_empty() {
            return None;
        }
        let (now, _) = ide_command::motion::span_at(
            &self.doc,
            &self.current().timeline,
            fp.layer,
            self.current().frame,
        )?;
        (now == *fp && ide_command::motion::has_path(&self.doc, fp)).then_some(now)
    }

    /// Selects the motion path of span `fp` on its own (`None`: no path selected).
    pub fn pick_path(&mut self, fp: Option<ide_command::FramePath>) {
        if let Some(fp) = &fp {
            self.selection.clear();
            self.parts.clear();
            self.selected_layer = Some(fp.layer);
        }
        self.path_pick = fp;
    }

    /// Delete on the selected path: the tween keeps no path.
    pub fn delete_path(&mut self) -> Result<(), String> {
        let fp = self.selected_path().ok_or("no motion path selected")?;
        let c = ide_command::motion_path::remove(&self.doc, &fp).map_err(|e| e.to_string())?;
        self.path_pick = None;
        self.edit("Delete", c)
    }

    /// Copy on the selected path: the path as a hairline shape in its layer's colour.
    pub fn copy_path(&self) -> Option<ide_model::PageElement> {
        let fp = self.selected_path()?;
        let mp = self.motion_path_of(fp.clone())?;
        let color = self
            .doc
            .timeline(&fp.timeline)
            .and_then(|t| t.layers.as_ref()?.iter().nth(fp.layer)?.color.clone())
            .unwrap_or_else(|| "#4FFF4F".into());
        Some(ide_model::PageElement::Shape(
            ide_command::motion_path::stroke_shape(&mp.segments, mp.origin, &color),
        ))
    }

    /// The selected path's bounds set (stage pixels; `None` leaves one): a move moves the whole
    /// tween, a size scales the path from its other side (legacy 5.5's drag, arrow keys and Free
    /// Transform handles on a path selected alone).
    pub fn set_path_bounds(&mut self, b: [Option<f64>; 4], label: &str) -> Result<(), String> {
        let fp = self.selected_path().ok_or("no motion path selected")?;
        let c = ide_command::motion_props::set_path_bounds(&self.doc, &fp, b[0], b[1], b[2], b[3])
            .map_err(|e| e.to_string())?;
        self.edit(label, c)
    }

    /// The selected motion path transformed by `l` (a, b, c, d) about `about` (its centre when
    /// `None`), one History step "Transform".
    pub fn transform_path(&mut self, l: [f64; 4], about: Option<(f64, f64)>) -> Result<(), String> {
        let fp = self.selected_path().ok_or("no motion path selected")?;
        let about = about
            .or_else(|| ide_command::motion_props::path_centre(&self.doc, &fp))
            .ok_or("no motion path")?;
        let c = ide_command::motion_props::transform_path(&self.doc, &fp, l, about)
            .map_err(|e| e.to_string())?;
        self.edit("Transform", c)
    }

    /// The selected path's centre, as Free Transform turns it.
    pub fn selected_path_centre(&self) -> Option<(f64, f64)> {
        ide_command::motion_props::path_centre(&self.doc, &self.selected_path()?)
    }

    /// The selected path's bounds (x, y, w, h).
    pub fn selected_path_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        ide_command::motion_props::path_bounds(&self.doc, &self.selected_path()?)
    }

    /// The motion path of the tween at span `fp`.
    pub(super) fn motion_path_of(&self, fp: ide_command::FramePath) -> Option<MotionPath> {
        let f = ide_command::frame_ref_pub(&self.doc, &fp)?;
        let m = ide_tween::xfl::motion_object(f)?;
        let Some(ide_model::PageElement::SymbolInstance(i)) =
            f.elements.iter().flat_map(|l| l.iter()).next()
        else {
            return None;
        };
        let tp = i
            .transformation_point
            .as_ref()
            .and_then(|w| w.get())
            .map_or((0.0, 0.0), |q| (q.x.unwrap_or(0.0), q.y.unwrap_or(0.0)));
        let base = i.matrix.as_ref().and_then(|w| w.get()).map_or(
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            ide_model::geom::Matrix::values,
        );
        Some(MotionPath {
            fp,
            origin: apply(base, tp),
            segments: ide_command::motion_path::segments(&m),
            motion: m,
            duration: f.duration(),
        })
    }

    /// Motion Presets ▸ Apply: preset `xml` on the selected instance's keyframe at the
    /// playhead (`jsfl_path` as `fl.presetPanel.applyPreset` names it), one History step.
    pub fn apply_motion_preset(
        &mut self,
        xml: &ide_xfl::xml::Element,
        jsfl_path: &str,
        at_end: bool,
    ) -> Result<(), String> {
        let [er] = self.selection[..] else {
            return Err("Select one symbol instance to apply a motion preset to.".into());
        };
        let p = self.path(er);
        let tl = self.current().timeline.clone();
        let f = self.current().frame;
        // End at current location: the instance moved back by the motion's last offset
        // first, so the motion ends where it is now.
        let shift = at_end
            .then(|| {
                let core = if xml.name == "AnimationCore" {
                    xml.clone()
                } else {
                    xml.elements().find(|e| e.name == "AnimationCore")?.clone()
                };
                let m = ide_tween::motion::parse(&core)?;
                let (x, y) = m.offset((m.duration.round() - 1.0).max(0.0));
                Some(ide_command::Command::Translate {
                    path: p.clone(),
                    dx: -x,
                    dy: -y,
                })
            })
            .flatten();
        let mut moved: ide_model::Document = (*self.doc).clone();
        if let Some(t) = &shift {
            ide_command::apply(&mut moved, t).map_err(|e| e.to_string())?;
        }
        let c = ide_command::motion::apply_preset(&moved, &tl, p.layer, f, xml)
            .map_err(|e| e.to_string())?;
        let c = match shift {
            Some(t) => ide_command::Command::Batch(vec![t, c]),
            None => c,
        };
        self.edit("Apply Motion Preset", c)?;
        self.record(Some(format!(
            "fl.presetPanel.applyPreset({});",
            serde_json::to_string(jsfl_path).unwrap_or_default()
        )));
        Ok(())
    }

    /// The selected instance's tween's motion (to save as a preset).
    pub fn selected_motion(&self) -> Option<ide_xfl::xml::Element> {
        let mp = self.motion_path()?;
        ide_command::frame_ref_pub(&self.doc, &mp.fp)?
            .motion_object
            .clone()
    }

    /// The Selection tool bending the selected tween's path segment `seg` (grabbed `u`
    /// along it) by `by`, one History step.
    pub fn bend_motion_path(
        &mut self,
        seg: &ide_command::motion_path::Segment,
        u: f64,
        by: (f64, f64),
    ) -> Result<(), String> {
        let mp = self.shown_motion_path().ok_or("no motion path")?;
        let c = ide_command::motion_path::bend(&self.doc, &mp.fp, seg, u, by)
            .map_err(|e| e.to_string())?;
        self.edit("Motion Path", c)
    }

    /// The Subselection tool moving the selected tween's path points or handles (offsets
    /// from frame 0's transformation point), one History step.
    pub fn set_motion_path(
        &mut self,
        edits: &[(u32, ide_command::motion_path::Part, (f64, f64))],
    ) -> Result<(), String> {
        let mp = self.motion_path().ok_or("no motion path")?;
        let c =
            ide_command::motion_path::set(&self.doc, &mp.fp, edits).map_err(|e| e.to_string())?;
        self.edit("Motion Path", c)
    }

    /// The Motion Editor: a property keyed or unkeyed at the playhead, or the playhead
    /// moved (one History step for an edit).
    pub fn motion_act(&mut self, a: crate::motion_editor::MotionAct) -> Result<(), String> {
        use crate::motion_editor::MotionAct;
        use ide_command::motion_edit as me;
        // Legacy 5.5's step for the Motion Editor's edits.
        const STEP: &str = "Set Motion Tween Attributes";
        let Some((fp, off)) = crate::motion_editor::span(self) else {
            return Ok(());
        };
        let e = |r: Result<ide_command::Command, ide_command::Error>| r.map_err(|e| e.to_string());
        let doc = &self.doc;
        let (label, c) = match a {
            MotionAct::Goto(f) => {
                self.set_frame(f);
                return Ok(());
            }
            MotionAct::PlayStop | MotionAct::Loop => return Ok(()),
            MotionAct::Key(id, v) => (
                STEP,
                e(ide_command::motion::key(doc, &fp, off, &[(id.as_str(), v)]))?,
            ),
            MotionAct::KeyMany(l) => {
                let l: Vec<(&str, f64)> = l.iter().map(|(i, v)| (i.as_str(), *v)).collect();
                (STEP, e(ide_command::motion::key(doc, &fp, off, &l))?)
            }
            MotionAct::Unkey(id) => (STEP, e(ide_command::motion::unkey(doc, &fp, off, &id))?),
            MotionAct::AddKey(ks) => {
                let mut d = (**doc).clone();
                let mut cmds = Vec::new();
                for k in ks {
                    let c = e(me::add_key(&d, &fp, k, off))?;
                    ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                    cmds.push(c);
                }
                (STEP, ide_command::Command::Batch(cmds))
            }
            MotionAct::RemoveKey(k, at) => (STEP, e(me::remove_key(doc, &fp, k, at))?),
            MotionAct::Easing(v) => (
                "Tween Settings",
                e(ide_command::motion::set_easing(doc, &fp, v))?,
            ),
            MotionAct::EaseProperties(ks, i) => (
                STEP,
                e(ide_command::motion::ease_properties(doc, &fp, &ks, i))?,
            ),
            MotionAct::EaseEnabled(ks, on) => (STEP, e(me::set_ease_enabled(doc, &fp, &ks, on))?),
            MotionAct::Reset(ks) => (STEP, e(me::reset(doc, &fp, &ks))?),
            MotionAct::AddEase(kind) => (
                STEP,
                e(ide_command::motion::add_ease(
                    doc,
                    &fp,
                    &ide_tween::ease::TimeMap::new(&kind),
                ))?,
            ),
            MotionAct::SetEase(i, t) => (STEP, e(ide_command::motion::set_ease(doc, &fp, i, &t))?),
            MotionAct::RemoveEase(i) => (STEP, e(ide_command::motion::remove_ease(doc, &fp, i))?),
            MotionAct::Orient(on) => (
                "Tween Settings",
                e(ide_command::motion::set_orient(doc, &fp, on))?,
            ),
            MotionAct::Roving(on) => (
                STEP,
                e(ide_command::motion_path::set_roving(doc, &fp, off, on))?,
            ),
            MotionAct::RovingAt(at, on) => (
                STEP,
                e(ide_command::motion_path::set_roving(doc, &fp, at, on))?,
            ),
            MotionAct::MoveKey { k, from, to, value } => {
                let c = e(me::move_key(doc, &fp, k, from, to, value))?;
                self.edit(STEP, c)?;
                // The playhead follows the keyframe.
                let start = ide_command::frame_ref_pub(&self.doc, &fp)
                    .and_then(|f| f.index)
                    .unwrap_or(0);
                self.set_frame(start + to);
                return Ok(());
            }
            MotionAct::Handle(k, at, h) => (STEP, e(me::set_handle(doc, &fp, k, at, h))?),
            MotionAct::MoveHandle {
                k,
                at,
                right,
                to,
                scale,
            } => (STEP, e(me::move_handle(doc, &fp, k, at, right, to, scale))?),
            MotionAct::Reverse(k) => (STEP, e(me::reverse(doc, &fp, k))?),
            MotionAct::PasteCurve(k, curve) => (STEP, e(me::paste_curve(doc, &fp, k, &curve))?),
            MotionAct::ColorKind(kind) => {
                use ide_command::motion_edit::ColorKind;
                // Legacy 5.5's steps: Tint "Instance Tint", Advanced Color and removing the effect
                // "Instance Property" (Alpha and Brightness not probed).
                let label = match kind {
                    Some(ColorKind::Tint) => "Instance Tint",
                    Some(ColorKind::Alpha) => "Instance Alpha",
                    Some(ColorKind::Brightness) => "Instance Brightness",
                    _ => "Instance Property",
                };
                (label, e(me::set_color_kind(doc, &fp, kind))?)
            }
            MotionAct::TintColor(hex) => {
                let f = ide_command::frame_ref_pub(doc, &fp).ok_or("No tween")?;
                let m = ide_tween::xfl::motion_object(f).ok_or("No tween")?;
                let amount = m.value("Tint_Amount", f64::from(off)).unwrap_or(0.0);
                (
                    STEP,
                    e(ide_command::motion::key_color(
                        doc,
                        &fp,
                        off,
                        &ide_command::color_effect::Effect::Tint(hex, amount),
                    ))?,
                )
            }
            MotionAct::Filter(l) => {
                let path = self.span_instance(&fp);
                let mut d = (**doc).clone();
                let mut cmds = Vec::new();
                for (i, name, v) in l {
                    let c = e(ide_command::tween_filters::apply(
                        &d,
                        std::slice::from_ref(&path),
                        self.current().frame,
                        &ide_command::filters::Op::Property(i, name, v),
                    ))?;
                    ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                    cmds.push(c);
                }
                (STEP, ide_command::Command::Batch(cmds))
            }
            MotionAct::AddFilter(kind) => {
                let path = self.span_instance(&fp);
                (
                    "Add Filter",
                    e(ide_command::tween_filters::apply(
                        doc,
                        &[path],
                        self.current().frame,
                        &ide_command::filters::Op::Add(kind),
                    ))?,
                )
            }
            MotionAct::RemoveFilter(i) => {
                let path = self.span_instance(&fp);
                (
                    "Remove Filter",
                    e(ide_command::tween_filters::apply(
                        doc,
                        &[path],
                        self.current().frame,
                        &ide_command::filters::Op::Remove(i),
                    ))?,
                )
            }
        };
        self.edit(label, c)
    }

    /// The instance of motion tween span `fp` (its keyframe's first element).
    pub(super) fn span_instance(&self, fp: &ide_command::FramePath) -> ElementPath {
        ElementPath {
            timeline: fp.timeline.clone(),
            layer: fp.layer,
            keyframe: fp.keyframe,
            element: vec![0],
        }
    }

    /// The selected element, if exactly one is selected.
    /// The selected movie clips the 3D tools work on.
    pub fn three_d_targets(&self) -> Vec<ElementPath> {
        // 3D is ActionScript 3.0's (legacy 5.5's tools do nothing in 2.0 documents).
        if crate::extlib::as_version(&self.doc) < 3 {
            return Vec::new();
        }
        self.selection
            .iter()
            .map(|&er| self.path(er))
            .filter(|p| {
                ide_command::element(&self.doc, p).is_some_and(ide_command::three_d::capable)
            })
            .collect()
    }

    /// Where the 3D tools' gizmo is: the first target's 3D centre as seen (the edited
    /// timeline's pixels).
    pub fn three_d_centre(&self) -> Option<(f64, f64)> {
        let p = self.three_d_targets().into_iter().next()?;
        let c = ide_command::three_d::state_at(&self.doc, &p, self.edit_at())?.centre;
        Some(self.doc.dom.perspective().project(c))
    }

    /// The selected 3D clips (those with a 3D matrix): each one's 3D centre as seen and its
    /// own unit axes (x, y, z rows), for Show axes for 3d movie clips.
    pub fn three_d_axes_shown(&self) -> Vec<((f64, f64), Axes3D)> {
        let frame = self.edit_at();
        self.three_d_targets()
            .into_iter()
            .filter(|p| {
                matches!(ide_command::element(&self.doc, p),
                    Some(ide_model::PageElement::SymbolInstance(i)) if i.matrix_3d.is_some())
            })
            .filter_map(|p| {
                let st = ide_command::three_d::state_at(&self.doc, &p, frame)?;
                let axes = st.matrix.r.map(|row| {
                    let n = (row[0] * row[0] + row[1] * row[1] + row[2] * row[2])
                        .sqrt()
                        .max(1e-9);
                    row.map(|v| v / n)
                });
                Some((self.doc.dom.perspective().project(st.centre), axes))
            })
            .collect()
    }

    /// The 3D tools' axes: the stage's (Global Transform) or the first target's own, unit
    /// rows (x, y, z).
    pub fn three_d_axes(&self) -> [[f64; 3]; 3] {
        let id = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        if self.three_d_global {
            return id;
        }
        let Some(p) = self.three_d_targets().into_iter().next() else {
            return id;
        };
        let Some(st) = ide_command::three_d::state_at(&self.doc, &p, self.edit_at()) else {
            return id;
        };
        let r = st.matrix.r;
        r.map(|row| {
            let n = (row[0] * row[0] + row[1] * row[1] + row[2] * row[2])
                .sqrt()
                .max(1e-9);
            row.map(|v| v / n)
        })
    }

    /// The stage menu's Set and Reset Transformation Point (`set`): legacy 5.5's 3D tools' centre
    /// point of each selected symbol instance put at the centre of its bounds (as JSFL measures
    /// them), its matrix and transformation point left alone (both give the same
    /// `centerPoint3DX/Y`). One History step each.
    pub fn centre_point_3d(&mut self, set: bool) -> Result<(), String> {
        let fonts = self.renderer.fonts().cloned();
        let mut cmds = Vec::new();
        for er in self.selection.clone() {
            let path = self.path(er);
            let Some(e) = ide_command::element(&self.doc, &path) else {
                continue;
            };
            let PageElement::SymbolInstance(i) = e else {
                continue;
            };
            let Some((l, t, r, b)) = ide_jsfl::bounds::element(&self.doc, e, 0, fonts.as_deref())
            else {
                continue;
            };
            let tw = |v: f64| (v * 20.0).round() / 20.0;
            let mut i = i.clone();
            i.center_point_3d_x = Some(tw((l + r) / 2.0));
            i.center_point_3d_y = Some(tw((t + b) / 2.0));
            cmds.push(ide_command::Command::Replace {
                path,
                element: Box::new(PageElement::SymbolInstance(i)),
            });
        }
        if cmds.is_empty() {
            return Err("Select a symbol instance.".into());
        }
        let label = if set {
            "Set Transformation Point"
        } else {
            "Reset Transformation Point"
        };
        self.edit(label, ide_command::Command::Batch(cmds))?;
        self.record(None);
        Ok(())
    }
}
