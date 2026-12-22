//! Frames and spans of the Timeline: selecting, moving, tweens, what the Timeline menu does.

use super::*;

impl Session {
    /// The selected frame cells, else the current frame of the current layer.
    pub fn frame_selection(&self) -> FrameSel {
        self.frame_sel.unwrap_or_else(|| {
            let l = self.selected_layer.unwrap_or(0);
            let f = self.current().frame;
            FrameSel {
                layers: (l, l),
                frames: (f, f + 1),
            }
        })
    }

    /// The selected frame ranges, `(layer, from, to)` for each layer, sorted.
    pub fn frame_ranges(&self) -> Vec<(usize, u32, u32)> {
        if let Some(list) = self.multi_frames() {
            return list.to_vec();
        }
        self.frame_sel
            .map(|s| {
                (s.layers.0..=s.layers.1)
                    .map(|l| (l, s.frames.0, s.frames.1))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The frame ranges when there are several (not one rectangle).
    pub fn multi_frames(&self) -> Option<&[(usize, u32, u32)]> {
        match (&self.frame_more, self.frame_sel) {
            (Some((first, list)), Some(s)) if *first == s => Some(list),
            _ => None,
        }
    }

    /// Whether frame `f` of `layer` is selected.
    pub fn frame_selected(&self, layer: usize, f: u32) -> bool {
        self.frame_ranges()
            .iter()
            .any(|&(l, a, b)| l == layer && (a..b).contains(&f))
    }

    /// Selects frame ranges `list` (overlapping ones merged): one rectangle as
    /// [`Self::select_frames`] keeps it, else several.
    pub fn put_frame_ranges(&mut self, mut list: Vec<(usize, u32, u32)>) {
        list.retain(|r| r.2 > r.1);
        list.sort_unstable();
        let mut merged: Vec<(usize, u32, u32)> = Vec::new();
        for r in list {
            match merged.last_mut() {
                Some(m) if m.0 == r.0 && r.1 < m.2 => m.2 = m.2.max(r.2),
                _ => merged.push(r),
            }
        }
        self.frame_more = None;
        let Some(&(l, a, b)) = merged.first() else {
            self.frame_sel = None;
            return;
        };
        let rect = merged
            .iter()
            .enumerate()
            .all(|(k, r)| r.0 == l + k && r.1 == a && r.2 == b);
        let first = FrameSel {
            layers: (l, if rect { l + merged.len() - 1 } else { l }),
            frames: (a, b),
        };
        self.frame_sel = Some(first);
        if !rect {
            self.frame_more = Some((first, merged));
        }
    }

    /// Cmd-click on frame `f` of `layer`, as legacy 5.5: the frame added to the selection as a
    /// range of its own, or taken out of it; the layer current, the playhead there. In a motion
    /// tween's span (or with Span based selection) it selects that one frame, as before.
    pub fn cmd_click_frame(&mut self, layer: usize, f: u32) {
        let tl = self.current().timeline.clone();
        if self.frame_sel.is_none()
            || crate::prefs::behavior().span_select
            || ide_command::motion::span_at(&self.doc, &tl, layer, f).is_some()
        {
            return self.click_frame(layer, f, true);
        }
        let mut list = self.frame_ranges();
        if let Some(k) = list
            .iter()
            .position(|&(l, a, b)| l == layer && (a..b).contains(&f))
        {
            let (l, a, b) = list.remove(k);
            list.push((l, a, f));
            list.push((l, f + 1, b));
        } else {
            list.push((layer, f, f + 1));
        }
        self.add_ranges_done(list, layer, f);
    }

    /// Cmd-drag over layers `layers` and frames `frames.0..frames.1`: those cells added to the
    /// selection.
    pub fn cmd_add_frames(&mut self, layers: (usize, usize), frames: (u32, u32)) {
        let mut list = self.frame_ranges();
        let (l0, l1) = (layers.0.min(layers.1), layers.0.max(layers.1));
        list.extend((l0..=l1).map(|l| (l, frames.0, frames.1)));
        self.add_ranges_done(list, layers.0, frames.0);
    }

    pub(super) fn add_ranges_done(&mut self, list: Vec<(usize, u32, u32)>, layer: usize, f: u32) {
        self.put_frame_ranges(list);
        self.selected_layer = Some(layer);
        self.layer_set = None;
        self.playing = false;
        self.set_frame(f);
    }

    /// A frame command on several ranges, as legacy 5.5 runs them: range by range in layer and
    /// frame order, each at its frames as first selected (Insert Frame or Remove Frames on one
    /// range moves what a later one finds there); Insert Keyframe and Insert Blank Keyframe once,
    /// at the playhead of each layer with a range.
    pub(super) fn multi_frame_action(
        &mut self,
        a: FrameAction,
        list: Vec<(usize, u32, u32)>,
    ) -> Result<(), String> {
        use ide_command::frames::Op;
        if !FrameAction::multi_ok(a) {
            return Err(format!("{} needs one range of frames.", a.label()));
        }
        let tl = self.current().timeline.clone();
        let key = match a {
            FrameAction::InsertKeyframe => Some(false),
            FrameAction::InsertBlankKeyframe => Some(true),
            _ => None,
        };
        let mut d = (*self.doc).clone();
        let mut cmds = Vec::new();
        let mut js = Vec::new();
        if let Some(blank) = key {
            let at = self.current().frame;
            let mut layers: Vec<usize> = list.iter().map(|r| r.0).collect();
            layers.dedup();
            let op = if blank {
                Op::InsertBlankKeyframe(at)
            } else {
                Op::InsertKeyframe(at)
            };
            let c = ide_command::frames::apply(&d, &tl, &layers, &op, now())
                .map_err(|e| e.to_string())?;
            cmds.push(c);
            js.extend(layers.iter().filter_map(|&l| {
                crate::jsfl::frames(
                    a,
                    FrameSel {
                        layers: (l, l),
                        frames: (at, at + 1),
                    },
                )
            }));
        } else {
            for &(l, f0, f1) in &list {
                let op = match a {
                    FrameAction::InsertFrame => Op::InsertFrames { n: f1 - f0, at: f0 },
                    FrameAction::RemoveFrames => Op::RemoveFrames(f0, f1),
                    FrameAction::ClearFrames => Op::ClearFrames(f0, f1),
                    FrameAction::ClearKeyframe => Op::ClearKeyframes(f0, f1),
                    FrameAction::ConvertToKeyframes => Op::ConvertToKeyframes(f0, f1),
                    _ => Op::ConvertToBlankKeyframes(f0, f1),
                };
                let c = ide_command::frames::apply(&d, &tl, &[l], &op, now())
                    .map_err(|e| e.to_string())?;
                ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                cmds.push(c);
                js.extend(crate::jsfl::frames(
                    a,
                    FrameSel {
                        layers: (l, l),
                        frames: (f0, f1),
                    },
                ));
            }
        }
        let keep = (self.frame_sel, self.frame_more.clone());
        self.edit(a.label(), Command::Batch(cmds))?;
        self.record((!js.is_empty()).then(|| js.join("\n")));
        self.selection.clear();
        self.subsel = None;
        self.gradient_target = None;
        // The ranges stay selected (legacy 5.5).
        (self.frame_sel, self.frame_more) = keep;
        Ok(())
    }

    /// Runs a Timeline frame command on the selected frames as one History step.
    pub fn frame_action(&mut self, a: FrameAction) -> Result<(), String> {
        use ide_command::frames::{Op, Tween};
        let stays = matches!(
            a,
            FrameAction::CopyMotion
                | FrameAction::CopyProperties
                | FrameAction::CopyPose
                | FrameAction::ViewKeys(_)
        );
        if !stays && !self.leave_group_first() {
            return Ok(());
        }
        if let Some(list) = self.multi_frames() {
            let list = list.to_vec();
            return self.multi_frame_action(a, list);
        }
        let sel = self.frame_selection();
        let (f0, f1) = sel.frames;
        let single = f1 <= f0 + 1;
        if matches!(a, FrameAction::CopyFrames | FrameAction::CutFrames) {
            let tl = self.current().timeline.clone();
            let ranges: Vec<_> = (sel.layers.0..=sel.layers.1).map(|l| (l, f0, f1)).collect();
            self.frame_clip = ide_command::frames::copy_layers(&self.doc, &tl, &ranges);
            self.frame_clip_doc = Some(self.clip_doc());
        }
        if a == FrameAction::MotionTween {
            return self.motion_tweens();
        }
        if a == FrameAction::CopyMotion {
            let tl = self.current().timeline.clone();
            let Some(m) = ide_command::motion::copy(&self.doc, &tl, sel.layers.0, f0) else {
                // A classic tween (or any frames starting with an instance).
                let layer = self
                    .timeline()
                    .and_then(|t| t.layers.as_ref()?.iter().nth(sel.layers.0))
                    .ok_or("Select frames to copy their motion.")?;
                let clip = ide_command::classic_motion::copy(layer, f0, f1)?;
                let js = format!(
                    "fl.getDocumentDOM().getTimeline().setSelectedFrames([{}, {f0}, {}], true);\nfl.getDocumentDOM().getTimeline().copyMotion();\n",
                    sel.layers.0,
                    f1.max(f0 + 1)
                );
                self.classic_clip = Some((clip, js));
                self.motion_clip = None;
                return Ok(());
            };
            let js = format!(
                "fl.getDocumentDOM().getTimeline().setSelectedFrames([{}, {f0}, {}], true);\nfl.getDocumentDOM().getTimeline().copyMotion();\n",
                sel.layers.0,
                f0 + 1
            );
            self.motion_clip = Some((m, js));
            self.classic_clip = None;
            return Ok(());
        }
        if a == FrameAction::PasteMotion && self.classic_clip.is_some() {
            return self.paste_classic_motion(ide_command::classic_motion::Flags::ALL, false);
        }
        if a == FrameAction::PasteMotionSpecial {
            if self.classic_clip.is_none() {
                return Err("No classic tween's motion to paste.".into());
            }
            self.xml_motion = None;
            self.open_paste_motion_special = true;
            return Ok(());
        }
        if a == FrameAction::PasteMotion {
            let (m, copied) = self.motion_clip.clone().ok_or("No motion to paste.")?;
            let tl = self.current().timeline.clone();
            let mut cmds = Vec::new();
            let mut d = (*self.doc).clone();
            for l in sel.layers.0..=sel.layers.1 {
                let c =
                    ide_command::motion::paste(&d, &tl, l, f0, &m).map_err(|e| e.to_string())?;
                ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                cmds.push(c);
            }
            self.edit("Paste Motion", Command::Batch(cmds))?;
            let list: Vec<String> = (sel.layers.0..=sel.layers.1)
                .map(|l| format!("{l}, {f0}, {}", f0 + 1))
                .collect();
            self.record(Some(format!(
                "{copied}fl.getDocumentDOM().getTimeline().setSelectedFrames([{}], true);\nfl.getDocumentDOM().getTimeline().pasteMotion();",
                list.join(", ")
            )));
            return Ok(());
        }
        // The armature span at the selected frame of the first selected layer.
        let (layer, f0) = (sel.layers.0, sel.frames.0);
        let armature = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
            .filter(|l| ide_command::ik::is_armature(l))
            .and_then(|l| {
                l.frames.as_ref()?.iter().enumerate().find(|(_, f)| {
                    let i = f.index.unwrap_or(0);
                    i <= f0 && f0 < i + f.duration() && ide_command::ik::tree(f).is_some()
                })
            })
            .map(|(k, f)| (k, f0 - f.index.unwrap_or(0)));
        if matches!(
            a,
            FrameAction::InsertPose
                | FrameAction::ClearPose
                | FrameAction::RemoveArmature
                | FrameAction::CutPose
                | FrameAction::CopyPose
                | FrameAction::PastePose
        ) || (a == FrameAction::FrameByFrame && armature.is_some())
        {
            let Some((keyframe, offset)) = armature else {
                return Err("Select a frame of an armature.".into());
            };
            let fp = ide_command::FramePath {
                timeline: self.current().timeline.clone(),
                layer,
                keyframe,
                group: Vec::new(),
            };
            use ide_command::ik;
            if matches!(a, FrameAction::CopyPose | FrameAction::CutPose) {
                let clip = ide_command::frame_ref_pub(&self.doc, &fp)
                    .and_then(|f| ik::copy_pose(f, offset))
                    .ok_or("Select a pose of an armature.")?;
                self.pose_clip = Some(clip);
                if a == FrameAction::CopyPose {
                    return Ok(());
                }
            }
            let c = match a {
                FrameAction::InsertPose => ik::insert_pose(&self.doc, &fp, offset),
                FrameAction::ClearPose | FrameAction::CutPose => {
                    ik::clear_pose(&self.doc, &fp, offset)
                }
                FrameAction::PastePose => {
                    let clip = self.pose_clip.as_ref().ok_or("No pose to paste.")?;
                    ik::paste_pose(&self.doc, &fp, offset, clip)
                }
                FrameAction::RemoveArmature => ik::remove_armature(&self.doc, &fp),
                _ => {
                    let seed = format!(
                        "{:?} {}",
                        web_time::SystemTime::now(),
                        self.history.position()
                    );
                    ik::to_frame_by_frame(&self.doc, &fp, &seed)
                }
            }
            .map_err(|e| e.to_string())?;
            return self.edit(a.label(), c);
        }
        if let Some(r) = self.motion_span_action(a, sel) {
            return r;
        }
        if a == FrameAction::RemoveTween {
            let tl = self.current().timeline.clone();
            if ide_command::motion::span_at(&self.doc, &tl, sel.layers.0, f0).is_some() {
                let c = ide_command::motion::remove(&self.doc, &tl, sel.layers.0, f0)
                    .map_err(|e| e.to_string())?;
                self.edit("Remove Tween", c)?;
                self.record(Some(format!(
                    "fl.getDocumentDOM().getTimeline().setSelectedLayers({});\nfl.getDocumentDOM().getTimeline().removeMotionObject({f0}, {f0});",
                    sel.layers.0
                )));
                return Ok(());
            }
        }
        let op = match a {
            FrameAction::CopyFrames
            | FrameAction::InsertPose
            | FrameAction::ClearPose
            | FrameAction::RemoveArmature
            | FrameAction::CutPose
            | FrameAction::CopyPose
            | FrameAction::PastePose => {
                return Ok(());
            }
            FrameAction::MotionTween
            | FrameAction::CopyMotion
            | FrameAction::PasteMotion
            | FrameAction::PasteMotionSpecial
            | FrameAction::SplitMotion
            | FrameAction::JoinMotions
            | FrameAction::ReverseKeyframes
            | FrameAction::ReversePath
            | FrameAction::Roving(_)
            | FrameAction::FrameByFrame
            | FrameAction::Tween3D
            | FrameAction::InsertKeyOf(_)
            | FrameAction::ClearKeyOf(_)
            | FrameAction::ViewKeys(_)
            | FrameAction::CopyProperties
            | FrameAction::PasteProperties
            | FrameAction::PastePropertiesSpecial => {
                unreachable!("handled above")
            }
            FrameAction::CutFrames => Op::ClearFrames(f0, f1),
            FrameAction::PasteFrames => {
                return self.paste_frames(Default::default());
            }
            FrameAction::InsertFrame => Op::InsertFrames { n: f1 - f0, at: f0 },
            FrameAction::RemoveFrames => Op::RemoveFrames(f0, f1),
            FrameAction::InsertKeyframe if single => Op::InsertKeyframe(f0),
            FrameAction::InsertKeyframe | FrameAction::ConvertToKeyframes => {
                Op::ConvertToKeyframes(f0, f1)
            }
            FrameAction::InsertBlankKeyframe if single => Op::InsertBlankKeyframe(f0),
            FrameAction::InsertBlankKeyframe | FrameAction::ConvertToBlankKeyframes => {
                Op::ConvertToBlankKeyframes(f0, f1)
            }
            FrameAction::ClearKeyframe => Op::ClearKeyframes(f0, f1),
            FrameAction::ClearFrames => Op::ClearFrames(f0, f1),
            FrameAction::Reverse => Op::Reverse(f0, f1),
            FrameAction::SyncSymbols => Op::SyncSymbols(f0, f1),
            FrameAction::ClassicTween => Op::Tween(f0, f1, Tween::Classic),
            FrameAction::ShapeTween => Op::Tween(f0, f1, Tween::Shape),
            FrameAction::RemoveTween => Op::Tween(f0, f1, Tween::None),
        };
        // On a keyframe, a new keyframe goes on the next frame.
        let on_key = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(sel.layers.0))
            .and_then(|l| {
                l.frames
                    .as_ref()?
                    .iter()
                    .find(|f| f.index.unwrap_or(0) == f0)
            })
            .is_some();
        self.frames_op(a.label(), sel, &op)?;
        self.record(crate::jsfl::frames(a, sel));
        if matches!(
            a,
            FrameAction::InsertKeyframe | FrameAction::InsertBlankKeyframe
        ) && single
        {
            let f = if on_key { f0 + 1 } else { f0 };
            self.select_frames(sel.layers, (f, f + 1));
        }
        Ok(())
    }

    /// The motion span commands (Split/Join Motions, Reverse Keyframes, Reverse Path, Convert
    /// to Frame by Frame Animation, 3D Tween) on selection `sel`; `None` for other actions.
    pub(super) fn motion_span_action(
        &mut self,
        a: FrameAction,
        sel: FrameSel,
    ) -> Option<Result<(), String>> {
        use ide_command::motion_span as ms;
        let tl = self.current().timeline.clone();
        let (layer, f0, f1) = (sel.layers.0, sel.frames.0, sel.frames.1);
        let at = ide_command::motion::span_at(&self.doc, &tl, layer, f0);
        let span = at.as_ref().map(|(fp, _)| fp.clone());
        let need = || {
            at.clone()
                .ok_or_else(|| "Select frames of a motion tween.".to_string())
        };
        let keyed = match a {
            FrameAction::InsertKeyOf(k) => Some(need().and_then(|(fp, off)| {
                ms::insert_key(&self.doc, &fp, off, k).map_err(|e| e.to_string())
            })),
            FrameAction::ClearKeyOf(k) => Some(need().and_then(|(fp, off)| {
                ms::clear_key(&self.doc, &fp, off, k).map_err(|e| e.to_string())
            })),
            FrameAction::ViewKeys(v) => Some(need().and_then(|(fp, _)| {
                let bits = ide_command::frame_ref_pub(&self.doc, &fp).map_or(0, ms::visible);
                let new = match v {
                    ViewKeys::All => ms::ALL_VISIBLE,
                    ViewKeys::None => 0,
                    ViewKeys::Kind(k) if bits & k.bits() == k.bits() => bits & !k.bits(),
                    ViewKeys::Kind(k) => bits | k.bits(),
                };
                ms::set_visible(&self.doc, &fp, new).map_err(|e| e.to_string())
            })),
            FrameAction::CopyProperties => {
                let r = need().and_then(|(fp, off)| {
                    ms::copy_properties(&self.doc, &fp, off)
                        .ok_or_else(|| "Select a frame of a motion tween.".to_string())
                });
                return Some(r.map(|p| self.props_clip = Some(p)));
            }
            FrameAction::PasteProperties => Some(need().and_then(|(fp, off)| {
                let p = self.props_clip.as_ref().ok_or("No properties to paste.")?;
                ms::paste_properties(&self.doc, &fp, off, p, &ms::Kind::ALL)
                    .map_err(|e| e.to_string())
            })),
            FrameAction::PastePropertiesSpecial => {
                self.open_paste_special = self.props_clip.is_some();
                return Some(Ok(()));
            }
            _ => None,
        };
        if let Some(r) = keyed {
            return Some(r.and_then(|c| {
                self.edit(a.label(), c)?;
                self.record(None);
                Ok(())
            }));
        }
        // Split Motion over several layers splits each of their spans there, one step.
        if a == FrameAction::SplitMotion && sel.layers.1 > sel.layers.0 {
            let mut work = (*self.doc).clone();
            let mut cmds = Vec::new();
            for l in sel.layers.0..=sel.layers.1 {
                if !ms::can_split(&work, &tl, l, f0) {
                    continue;
                }
                let r = ms::split(&work, &tl, l, f0).and_then(|c| {
                    ide_command::apply(&mut work, &c)?;
                    Ok(c)
                });
                match r {
                    Ok(c) => cmds.push(c),
                    Err(e) => return Some(Err(e.to_string())),
                }
            }
            return Some(
                self.edit(a.label(), ide_command::Command::Batch(cmds))
                    .map(|_| {
                        self.record(None);
                    }),
            );
        }
        let c = match a {
            FrameAction::SplitMotion => ms::split(&self.doc, &tl, layer, f0),
            FrameAction::JoinMotions => ms::join(&self.doc, &tl, layer, f0, f1.max(f0 + 1) - 1),
            FrameAction::ReverseKeyframes
            | FrameAction::ReversePath
            | FrameAction::Roving(_)
            | FrameAction::FrameByFrame
            | FrameAction::Tween3D => {
                let Some(fp) = span else {
                    return Some(Err("Select frames of a motion tween.".into()));
                };
                match a {
                    FrameAction::ReverseKeyframes => ms::reverse_keyframes(&self.doc, &fp),
                    FrameAction::ReversePath => ms::reverse_path(&self.doc, &fp),
                    FrameAction::Roving(on) => {
                        ide_command::motion_path::set_all_roving(&self.doc, &fp, on)
                    }
                    FrameAction::FrameByFrame => ms::to_frame_by_frame(&self.doc, &fp),
                    _ => ms::toggle_3d(&self.doc, &fp),
                }
            }
            _ => return None,
        };
        // Only 3D Tween has a JSFL equivalent (legacy 5.5 has no script call for the others).
        let jsfl = (a == FrameAction::Tween3D).then(|| {
            format!(
                "fl.getDocumentDOM().getTimeline().layers[{layer}].frames[{f0}].convertMotionObjectTo{}();",
                if self.is_3d_tween() { "2D" } else { "3D" }
            )
        });
        Some(c.map_err(|e| e.to_string()).and_then(|c| {
            self.edit(a.label(), c)?;
            self.record(jsfl);
            Ok(())
        }))
    }

    /// The selected frames' motion as XML (Commands ▸ Copy Motion as XML, Export Motion XML).
    pub fn motion_xml(&self) -> Result<String, String> {
        let sel = self.frame_selection();
        let layer = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(sel.layers.0))
            .ok_or("Select frames to copy their motion.")?;
        Ok(ide_command::motion_xml::export(
            &self.doc,
            layer,
            sel.frames.0,
            sel.frames.1,
        )?)
    }

    /// Commands ▸ Import Motion XML: reads the file, then Paste Motion Special's dialog asks
    /// what of it to paste ([`Session::paste_xml_motion`]).
    pub fn import_motion_xml(&mut self, bytes: &[u8]) -> Result<(), String> {
        let m = ide_command::motion_xml::parse(bytes)?;
        if !self.leave_group_first() {
            return Ok(());
        }
        self.xml_targets()?;
        self.xml_motion = Some(m);
        self.open_paste_motion_special = true;
        Ok(())
    }

    /// The instance on the first selected frame of each selected layer.
    fn xml_targets(&self) -> Result<Vec<ide_model::element::SymbolInstance>, String> {
        let sel = self.frame_selection();
        let layers = self.timeline().and_then(|t| t.layers.as_ref());
        (sel.layers.0..=sel.layers.1)
            .map(|l| {
                layers
                    .and_then(|x| x.iter().nth(l))
                    .and_then(|x| ide_command::classic_motion::target(x, sel.frames.0))
                    .ok_or_else(|| {
                        "Select a frame with a symbol instance to import the motion onto.".into()
                    })
            })
            .collect()
    }

    /// The imported motion pasted over the selected frames, as one History step.
    pub fn paste_xml_motion(
        &mut self,
        flags: ide_command::classic_motion::Flags,
    ) -> Result<(), String> {
        let m = self.xml_motion.take().ok_or("No motion to paste.")?;
        let sel = self.frame_selection();
        let (f0, f1) = (sel.frames.0, sel.frames.1.max(sel.frames.0 + 1));
        let clips = self
            .xml_targets()?
            .iter()
            .map(|t| m.pasted(&self.doc, t, flags))
            .collect();
        let op = ide_command::frames::Op::Paste {
            clips,
            at: f0,
            to: Some(f1),
        };
        self.frames_op("Import Motion XML", sel, &op)?;
        // JSFL has no Paste Motion Special.
        self.record(None);
        self.select_frames(sel.layers, (f0, f0 + m.duration()));
        Ok(())
    }

    /// Paste Motion (`special` false) or Paste Motion Special of the copied classic tween
    /// onto each selected layer, as one History step: the selected frames replaced by the
    /// copied ones, their instances made from the target's (`ide_command::classic_motion`).
    pub fn paste_classic_motion(
        &mut self,
        flags: ide_command::classic_motion::Flags,
        special: bool,
    ) -> Result<(), String> {
        use ide_command::classic_motion as cm;
        let (clip, copied) = self.classic_clip.clone().ok_or("No motion to paste.")?;
        let sel = self.frame_selection();
        let (f0, f1) = (sel.frames.0, sel.frames.1.max(sel.frames.0 + 1));
        let layers: Vec<ide_model::Layer> = self
            .timeline()
            .and_then(|t| t.layers.as_ref())
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default();
        let clips: Vec<_> = (sel.layers.0..=sel.layers.1)
            .map(|l| {
                let t = layers.get(l).and_then(|x| cm::target(x, f0));
                cm::paste_clip(&clip, t.as_ref(), flags)
            })
            .collect();
        let len: u32 = clip.iter().map(|f| f.duration()).sum();
        let op = ide_command::frames::Op::Paste {
            clips,
            at: f0,
            to: Some(f1),
        };
        let label = if special {
            "Paste Motion Special"
        } else {
            "Paste Motion"
        };
        self.frames_op(label, sel, &op)?;
        let list: Vec<String> = (sel.layers.0..=sel.layers.1)
            .map(|l| format!("{l}, {f0}, {f1}"))
            .collect();
        // JSFL has no Paste Motion Special.
        self.record((!special).then(|| {
            format!(
                "{copied}fl.getDocumentDOM().getTimeline().setSelectedFrames([{}], true);\nfl.getDocumentDOM().getTimeline().pasteMotion();",
                list.join(", ")
            )
        }));
        self.select_frames(sel.layers, (f0, f0 + len.max(1)));
        Ok(())
    }

    /// Whether the selected frame is in a motion or classic tween.
    pub fn on_motion(&self) -> bool {
        let sel = self.frame_selection();
        let (layer, at) = (sel.layers.0, sel.frames.0);
        let tl = &self.current().timeline;
        ide_command::motion::span_at(&self.doc, tl, layer, at).is_some()
            || self
                .timeline()
                .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
                .and_then(|l| l.frames.as_ref())
                .is_some_and(|fs| {
                    fs.iter().any(|f| {
                        let i = f.index.unwrap_or(0);
                        i <= at
                            && at < i + f.duration()
                            && f.tween_type.as_deref() == Some("motion")
                    })
                })
    }

    /// Whether frame command `a` applies to the selected frames (the span commands need a motion
    /// tween there; Split Motion a frame inside one, Join Motions spans next to each other), as
    /// legacy 5.5 greys its menus.
    pub fn frame_action_enabled(&self, a: FrameAction) -> bool {
        use ide_command::motion_span as ms;
        if self.multi_frames().is_some() {
            return FrameAction::multi_ok(a);
        }
        let sel = self.frame_selection();
        let tl = &self.current().timeline;
        let (layer, f0, f1) = (sel.layers.0, sel.frames.0, sel.frames.1);
        // Frames on several layers: of the motion span commands only Split Motion, at that frame of
        // each (legacy 5.5).
        if sel.layers.1 > sel.layers.0 {
            match a {
                FrameAction::SplitMotion => {
                    return f1 <= f0 + 1
                        && (sel.layers.0..=sel.layers.1)
                            .any(|l| ms::can_split(&self.doc, tl, l, f0));
                }
                FrameAction::CopyMotion
                | FrameAction::PasteMotion
                | FrameAction::PasteMotionSpecial
                | FrameAction::CopyProperties
                | FrameAction::PasteProperties
                | FrameAction::PastePropertiesSpecial
                | FrameAction::ReverseKeyframes
                | FrameAction::ReversePath
                | FrameAction::Roving(_) => return false,
                _ => {}
            }
        }
        let span = || ide_command::motion::span_at(&self.doc, tl, layer, f0).is_some();
        let whole = || {
            ide_command::motion::span_at(&self.doc, tl, layer, f0).is_some_and(|(p, at)| {
                at == 0
                    && ide_command::frame_ref_pub(&self.doc, &p)
                        .is_some_and(|f| f.duration() == f1 - f0)
            })
        };
        // An armature's span converts to frames too.
        let armature = || {
            self.timeline()
                .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
                .filter(|l| ide_command::ik::is_armature(l))
                .and_then(|l| l.frames.as_ref())
                .is_some_and(|fs| {
                    fs.iter().any(|f| {
                        let i = f.index.unwrap_or(0);
                        i <= f0 && f0 < i + f.duration() && ide_command::ik::tree(f).is_some()
                    })
                })
        };
        // The armature pose at the selected frame, and whether it is the first.
        let pose = || {
            self.timeline()
                .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
                .filter(|l| ide_command::ik::is_armature(l))
                .and_then(|l| l.frames.as_ref())
                .and_then(|fs| {
                    fs.iter().find_map(|f| {
                        let i = f.index.unwrap_or(0);
                        (i <= f0 && f0 < i + f.duration() && ide_command::ik::tree(f).is_some())
                            .then(|| ide_command::ik::poses(f).iter().position(|&p| i + p == f0))
                            .flatten()
                    })
                })
        };
        match a {
            FrameAction::FrameByFrame if armature() => true,
            // On a pose (Cut Pose not on the first).
            // Insert Pose off a pose, Clear Pose on one but the first.
            FrameAction::InsertPose => armature() && pose().is_none(),
            FrameAction::ClearPose => pose().is_some_and(|p| p > 0),
            FrameAction::CopyPose => pose().is_some(),
            FrameAction::CutPose => pose().is_some_and(|p| p > 0),
            FrameAction::PastePose => self.pose_clip.is_some() && pose().is_some(),
            // After Copy Motion of a classic tween (greyed after a motion tween's).
            FrameAction::PasteMotionSpecial => self.classic_clip.is_some(),
            FrameAction::PasteMotion => self.classic_clip.is_some() || self.motion_clip.is_some(),
            // Greyed with nothing copied, on one frame, off a tween.
            FrameAction::PasteFrames => !self.frame_clip.is_empty(),
            FrameAction::Reverse => f1 > f0 + 1,
            // On a motion tween's one selected frame greyed, on its whole span not; so is a blank
            // keyframe on either.
            FrameAction::CopyMotion if span() => self.frame_sel.is_none() || f1 > f0 + 1 || whole(),
            FrameAction::InsertBlankKeyframe => !span() && !armature(),
            FrameAction::CopyMotion => self.on_motion(),
            FrameAction::SplitMotion => f1 <= f0 + 1 && ms::can_split(&self.doc, tl, layer, f0),
            FrameAction::JoinMotions => ms::can_join(&self.doc, tl, layer, f0, f1.max(f0 + 1) - 1),
            FrameAction::ReverseKeyframes
            | FrameAction::ReversePath
            | FrameAction::Roving(_)
            | FrameAction::FrameByFrame
            | FrameAction::Tween3D
            | FrameAction::InsertKeyOf(_)
            | FrameAction::ClearKeyOf(_)
            | FrameAction::ViewKeys(_) => span(),
            // A single frame of a span (greyed on the whole span, as legacy 5.5 greys them).
            FrameAction::CopyProperties => f1 <= f0 + 1 && span(),
            FrameAction::PasteProperties | FrameAction::PastePropertiesSpecial => {
                f1 <= f0 + 1 && span() && self.props_clip.is_some()
            }
            // More than one frame, over keyframes holding a graphic instance (greyed on one frame
            // and on movie clips).
            FrameAction::SyncSymbols => {
                f1 > f0 + 1
                    && self
                        .timeline()
                        .and_then(|t| t.layers.as_ref())
                        .is_some_and(|ls| {
                            ls.iter()
                                .enumerate()
                                .filter(|(i, _)| (sel.layers.0..=sel.layers.1).contains(i))
                                .flat_map(|(_, l)| l.frames.iter().flat_map(|f| f.iter()))
                                .filter(|f| {
                                    let s = f.index.unwrap_or(0);
                                    s < f1 && f0 < s + f.duration()
                                })
                                .flat_map(|f| f.elements.iter().flat_map(|l| l.iter()))
                                .any(|e| {
                                    matches!(e, ide_model::PageElement::SymbolInstance(i)
                                    if i.symbol_type.as_deref() == Some("graphic"))
                                })
                        })
            }
            _ => true,
        }
    }

    /// Paste Properties Special…'s OK: the copied values of the groups ticked pasted at the
    /// selected frame, one step.
    pub fn paste_properties_of(
        &mut self,
        kinds: &[ide_command::motion_span::Kind],
    ) -> Result<(), String> {
        let sel = self.frame_selection();
        let tl = self.current().timeline.clone();
        let (fp, off) = ide_command::motion::span_at(&self.doc, &tl, sel.layers.0, sel.frames.0)
            .ok_or("Select a frame of a motion tween.")?;
        let p = self.props_clip.as_ref().ok_or("No properties to paste.")?;
        let c = ide_command::motion_span::paste_properties(&self.doc, &fp, off, p, kinds)
            .map_err(|e| e.to_string())?;
        self.edit("Paste Properties", c)
    }

    /// The span's View Keyframes bits and whether it has a motion path (the span menu's ticks
    /// and its Motion Path submenu).
    pub fn span_view(&self) -> (u32, bool) {
        let sel = self.frame_selection();
        let tl = &self.current().timeline;
        ide_command::motion::span_at(&self.doc, tl, sel.layers.0, sel.frames.0).map_or(
            (0, false),
            |(fp, _)| {
                let bits = ide_command::frame_ref_pub(&self.doc, &fp)
                    .map_or(0, ide_command::motion_span::visible);
                (bits, ide_command::motion::has_path(&self.doc, &fp))
            },
        )
    }

    /// Whether the selected frames are a 3D motion tween (the span menu's 3D Tween ticked).
    pub fn is_3d_tween(&self) -> bool {
        let sel = self.frame_selection();
        let tl = &self.current().timeline;
        ide_command::motion::span_at(&self.doc, tl, sel.layers.0, sel.frames.0)
            .and_then(|(fp, _)| ide_command::frame_ref_pub(&self.doc, &fp))
            .is_some_and(ide_command::motion::is_3d)
    }

    /// The motion of the motion tween span holding the selected frames (Save as Motion
    /// Preset… on the span menu).
    pub fn span_motion(&self) -> Option<ide_xfl::xml::Element> {
        let sel = self.frame_selection();
        let tl = &self.current().timeline;
        ide_command::motion::copy(&self.doc, tl, sel.layers.0, sel.frames.0)
    }

    /// Whether Insert ▸ Motion Tween on the selected frames must first make a symbol (legacy 5.5
    /// asks): `Some(true)` when the keyframe holds several objects, `Some(false)` one that isn't a
    /// symbol instance; `None` when it can tween as it is (or has nothing).
    pub fn tween_needs_symbol(&self) -> Option<bool> {
        let of = |(layer, f)| {
            let fr = self.keyframe_at(layer, f)?;
            let els: Vec<_> = fr.elements.iter().flat_map(|l| l.iter()).collect();
            match els[..] {
                // Text can be tweened as it is.
                []
                | [ide_model::PageElement::SymbolInstance(_) | ide_model::PageElement::Text(_)] => {
                    None
                }
                [_] => Some(false),
                _ => Some(true),
            }
        };
        // Several layers: any of them, several things on one before a single one.
        self.tween_frames().into_iter().filter_map(of).max()
    }

    /// The keyframe of `layer` holding frame `f`.
    pub(super) fn keyframe_at(&self, layer: usize, f: u32) -> Option<&ide_model::Frame> {
        let l = self.timeline()?.layers.as_ref()?.iter().nth(layer)?;
        l.frames.as_ref()?.iter().find(|k| {
            let i = k.index.unwrap_or(0);
            i <= f && f < i + k.duration()
        })
    }

    /// Where Insert ▸ Motion Tween goes: the first selected frame on each layer.
    pub(super) fn tween_frames(&self) -> Vec<(usize, u32)> {
        let sel = self.frame_selection();
        (sel.layers.0..=sel.layers.1)
            .flat_map(|l| {
                ide_command::motion::spans_in(
                    &self.doc,
                    &self.current().timeline,
                    l,
                    sel.frames.0,
                    sel.frames.1,
                )
                .into_iter()
                .map(move |f| (l, f))
            })
            .collect()
    }

    /// Scripts in the way of Insert ▸ Motion Tween on the selected frames (legacy 5.5 warns):
    /// whether a keyframe has a frame script (no tween), and whether one of their objects has a
    /// script of its own (the tween is made).
    pub fn tween_scripts(&self) -> (bool, bool) {
        let mut out = (false, false);
        for (layer, f) in self.tween_frames() {
            let Some(fr) = self.keyframe_at(layer, f) else {
                continue;
            };
            if fr.motion_object.is_some() {
                continue;
            }
            out.0 |= fr.script().is_some_and(|t| !t.trim().is_empty());
            out.1 |= fr.elements.iter().flat_map(|l| l.iter()).any(|e| {
                matches!(e, ide_model::PageElement::SymbolInstance(i)
                    if i.script().is_some_and(|t| !t.trim().is_empty()))
            });
        }
        out
    }

    /// Insert ▸ Motion Tween after legacy 5.5's "convert to a symbol" question: what the keyframe
    /// holds becomes a new movie clip ("Symbol 1", …, registered top left), then tweens.
    pub fn convert_and_tween(&mut self) -> Result<(), String> {
        if !self.leave_group_first() {
            return Ok(());
        }
        let sel = self.frame_selection();
        for (layer, f) in self.tween_frames() {
            let ready = self.keyframe_at(layer, f).is_none_or(|fr| {
                let els: Vec<_> = fr.elements.iter().flat_map(|l| l.iter()).collect();
                matches!(els[..], [] | [ide_model::PageElement::SymbolInstance(_)])
            });
            if ready {
                continue;
            }
            self.set_frame(f);
            self.select_all();
            self.selection.retain(|er| er.layer == layer);
            self.parts.retain(|(p, _)| p.layer == layer);
            let name = ide_command::symbol::next_name(&self.doc);
            self.convert_to_symbol(
                &name,
                ide_command::symbol::Kind::MovieClip,
                ide_command::symbol::Registration::default(),
                now(),
            )?;
        }
        self.frame_sel = Some(sel);
        self.motion_tweens()
    }

    /// Insert ▸ Motion Tween: one on each layer with selected frames, as one step. Layers that
    /// can't have one are left out; an error when none can.
    pub(super) fn motion_tweens(&mut self) -> Result<(), String> {
        let (sel, more) = (self.frame_sel, self.frame_more.clone());
        let before = self.history.position();
        let mut failed = None;
        let frames = self.tween_frames();
        // With several spans, those that are tweens already stay.
        let several = frames.len() > 1;
        for (layer, f) in frames {
            let tween =
                |s: &Self| (s.keyframe_at(layer, f)).is_some_and(|k| k.motion_object.is_some());
            if several && tween(self) {
                continue;
            }
            if let Err(e) = self.motion_tween(layer, f) {
                failed.get_or_insert(e);
            }
        }
        match (self.history.position().saturating_sub(before), failed) {
            (0, Some(e)) => return Err(e),
            (n, _) if n > 1 => self.history.merge_last(n, "Create Motion Tween"),
            _ => {}
        }
        (self.frame_sel, self.frame_more) = (sel, more);
        Ok(())
    }

    /// Insert ▸ Motion Tween on the keyframe of `layer` holding frame `f`: its span becomes a
    /// motion tween (one second long when the layer has only that frame, as legacy 5.5 makes it).
    pub fn motion_tween(&mut self, layer: usize, f: u32) -> Result<(), String> {
        let tl = self.current().timeline.clone();
        let c = ide_command::motion::create_span(&self.doc, &tl, layer, f).map_err(|e| match e {
            ide_command::Error::Unsupported => {
                "A motion tween needs one symbol instance or text field on its keyframe (Modify ▸ Convert to Symbol).".to_owned()
            }
            e => e.to_string(),
        })?;
        self.edit("Create Motion Tween", c)?;
        self.record(Some(format!(
            "fl.getDocumentDOM().getTimeline().setSelectedLayers({layer});\nfl.getDocumentDOM().getTimeline().createMotionObject({f});"
        )));
        Ok(())
    }

    /// Applies a frame operation to the layers of `sel` as one History step.
    pub fn frames_op(
        &mut self,
        label: &str,
        sel: FrameSel,
        op: &ide_command::frames::Op,
    ) -> Result<(), String> {
        use ide_command::frames::Op;
        // What a keyframe has beside its content: no layer or keyframe moves, so the group or
        // drawing object being edited stays open, and the selection.
        let stays = matches!(
            op,
            Op::Script(..) | Op::Label(..) | Op::Props(..) | Op::Sound(..)
        );
        if !stays && !self.leave_group_first() {
            return Ok(());
        }
        let which: Vec<usize> = (sel.layers.0..=sel.layers.1).collect();
        let cmd =
            ide_command::frames::apply(&self.doc, &self.current().timeline, &which, op, now())
                .map_err(|e| e.to_string())?;
        self.edit(label, cmd)?;
        if stays && self.current().group.is_some() {
            return Ok(());
        }
        // Keyframe indices may have moved.
        self.selection.clear();
        self.subsel = None;
        self.gradient_target = None;
        Ok(())
    }

    /// A frame's script on layer `layer` of `tl`, a timeline not being edited (a pinned one in
    /// the Actions panel).
    pub fn frame_script_in(
        &mut self,
        tl: &TimelineRef,
        layer: usize,
        op: &ide_command::frames::Op,
    ) -> Result<(), String> {
        let cmd = ide_command::frames::apply(&self.doc, tl, &[layer], op, now())
            .map_err(|e| e.to_string())?;
        self.edit("Actions", cmd).map(|_| ())
    }

    /// The Frame inspector's label on every keyframe the selected frames touch, over all the
    /// layers, else on the one of layer `li` at `start`; as one step. `kind` alone changes the type
    /// of those that have a label.
    pub fn label_frames(
        &mut self,
        li: usize,
        start: u32,
        name: Option<&str>,
        kind: Option<ide_command::frames::LabelType>,
    ) -> Result<(), String> {
        use ide_command::frames::{LabelType, Op};
        let tl = self.current().timeline.clone();
        let mut ranges = self.frame_ranges();
        if !ranges.iter().any(|r| r.0 == li) {
            ranges = vec![(li, start, start + 1)];
        }
        let mut doc = (*self.doc).clone();
        let mut cmds = Vec::new();
        for (l, a, b) in ranges {
            let keys: Vec<ide_model::Frame> = doc
                .timeline(&tl)
                .and_then(|t| t.layers.as_ref()?.iter().nth(l))
                .iter()
                .flat_map(|x| x.frames.iter())
                .flat_map(|x| x.iter())
                .filter(|f| {
                    let i = f.index.unwrap_or(0);
                    i < b && a < i + f.duration()
                })
                .cloned()
                .collect();
            for f in keys {
                let own = match f.label_type.as_deref() {
                    Some("comment") => LabelType::Comment,
                    Some("anchor") => LabelType::Anchor,
                    _ => LabelType::Name,
                };
                let label = match (name, kind) {
                    (Some(""), _) => None,
                    (Some(n), k) => Some((n.to_owned(), k.unwrap_or(own))),
                    (None, Some(k)) => match &f.name {
                        Some(n) => Some((n.clone(), k)),
                        None => continue,
                    },
                    (None, None) => continue,
                };
                let op = Op::Label(f.index.unwrap_or(0), label);
                let c = ide_command::frames::apply(&doc, &tl, &[l], &op, now())
                    .map_err(|e| e.to_string())?;
                ide_command::apply(&mut doc, &c).map_err(|e| e.to_string())?;
                cmds.push(c);
            }
        }
        self.edit("Frame Label", ide_command::Command::Batch(cmds))
    }

    /// Drags the selected frames `by_layers` layers down and `by_frames` frames on, as one
    /// History step; they stay selected where they went.
    pub fn move_frames(&mut self, by_layers: isize, by_frames: i64) -> Result<(), String> {
        self.drag_frames(by_layers, by_frames, false)
    }

    /// A drag of an edge of the motion tween span of `layer` starting at `start`: it runs
    /// `new_start..=new_end`, its keys scaled or with `keep` (Shift) kept. The span is selected,
    /// the playhead on its moved edge's frame.
    pub fn drag_span_edge(
        &mut self,
        layer: usize,
        start: u32,
        new_start: u32,
        new_end: u32,
        keep: bool,
    ) -> Result<(), String> {
        if !self.leave_group_first() {
            return Ok(());
        }
        let tl = self.current().timeline.clone();
        let (fp, _) = ide_command::motion::span_at(&self.doc, &tl, layer, start)
            .ok_or("not a motion tween")?;
        // Kept within what the keyframes beside it allow.
        let (first, last) =
            ide_command::motion::span_edge_limits(&self.doc, &fp).unwrap_or((0, None));
        let new_start = new_start.max(first);
        let new_end = last.map_or(new_end, |m| new_end.min(m));
        let cmd = ide_command::motion::drag_span(&self.doc, &fp, new_start, new_end, keep)
            .map_err(|e| e.to_string())?;
        self.edit("Motion Span", cmd)?;
        self.selection.clear();
        self.select_frames((layer, layer), (new_start, new_end + 1));
        self.set_frame(if new_start != start {
            new_start
        } else {
            new_end
        });
        self.select_layer_contents(layer);
        Ok(())
    }

    /// A drag of the selected property keyframe at frame `from` of `layer` to `to`: within its
    /// motion tween span its keys move there, the frame selected and the playhead on it; elsewhere
    /// (or with `copy`) the frame moves as frames do.
    pub fn drag_property_key(
        &mut self,
        layer: usize,
        from: u32,
        to: u32,
        copy: bool,
    ) -> Result<(), String> {
        let tl = self.current().timeline.clone();
        let inside =
            ide_command::motion::span_at(&self.doc, &tl, layer, from).filter(|(fp, off)| {
                let s = from - off;
                let d = ide_command::frame_ref_pub(&self.doc, fp).map_or(0, |f| f.duration());
                !copy && to >= s && to < s + d
            });
        let Some((fp, off)) = inside else {
            return self.drag_frames(0, i64::from(to) - i64::from(from), copy);
        };
        let s = from - off;
        let cmd = ide_command::motion::move_key(&self.doc, &fp, off, to - s)
            .map_err(|e| e.to_string())?;
        self.edit("Move Property Keyframe", cmd)?;
        self.selection.clear();
        self.select_frames((layer, layer), (to, to + 1));
        self.select_layer_contents(layer);
        Ok(())
    }

    /// [`Self::move_frames`], or with `copy` (Option held) the frames copied there, the copy
    /// selected; "Move Frames" either way, as legacy 5.5.
    pub fn drag_frames(
        &mut self,
        by_layers: isize,
        by_frames: i64,
        copy: bool,
    ) -> Result<(), String> {
        if !self.leave_group_first() {
            return Ok(());
        }
        let sel = self.frame_selection();
        let (cmd, placed) = ide_command::frames::drag_frames(
            &self.doc,
            &self.current().timeline,
            sel.layers,
            sel.frames,
            by_layers,
            by_frames,
            copy,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Move Frames", cmd)?;
        self.selection.clear();
        self.subsel = None;
        self.gradient_target = None;
        self.select_frames(placed.layers, placed.frames);
        Ok(())
    }

    /// Selects frame cells and moves the playhead to the first (kept within the timeline).
    /// A click on frame `f` of `layer` in the Timeline, as legacy 5.5 selects: that frame alone, on
    /// a motion tween too (a double-click selects the span), except inside a span wholly selected,
    /// which stays so, the playhead on the frame clicked (so a drag moves it).
    pub fn click_frame(&mut self, layer: usize, f: u32, one: bool) {
        let tl = self.current().timeline.clone();
        // A motion tween span stays selected when all of it was; otherwise the frame alone, as
        // elsewhere.
        let span = (!one)
            .then(|| ide_command::motion::span_at(&self.doc, &tl, layer, f))
            .flatten()
            .and_then(|(fp, _)| ide_command::frame_ref_pub(&self.doc, &fp))
            .map(|fr| (fr.index.unwrap_or(0), fr.duration()))
            .filter(|&(start, dur)| {
                self.frame_sel
                    .is_some_and(|x| x.layers == (layer, layer) && x.frames == (start, start + dur))
            })
            // Preferences ▸ Span based selection: any keyframe's span.
            .or_else(|| {
                (!one && crate::prefs::behavior().span_select)
                    .then(|| self.timeline())
                    .flatten()
                    .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
                    .and_then(|l| {
                        l.frames.as_ref()?.iter().find(|fr| {
                            let i = fr.index.unwrap_or(0);
                            i <= f && f < i + fr.duration()
                        })
                    })
                    .map(|fr| (fr.index.unwrap_or(0), fr.duration()))
            });
        match span {
            Some((start, dur)) => {
                self.select_frames((layer, layer), (start, start + dur));
                self.set_frame(f);
            }
            None => self.select_frames((layer, layer), (f, f + 1)),
        }
        // What the layer holds there selected.
        self.select_layer_contents(layer);
        self.frame_pick = self.frame_sel.map(|f| (f, self.selection.clone()));
    }

    /// A double-click on frame `f` of `layer`: the whole keyframe span it's in, the playhead on `f`
    /// (legacy 5.5, with or without Span based selection).
    pub fn select_span(&mut self, layer: usize, f: u32) {
        let span = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
            .and_then(|l| {
                l.frames.as_ref()?.iter().find(|fr| {
                    let i = fr.index.unwrap_or(0);
                    i <= f && f < i + fr.duration()
                })
            })
            .map(|fr| (fr.index.unwrap_or(0), fr.duration()));
        match span {
            Some((start, dur)) => {
                self.select_frames((layer, layer), (start, start + dur));
                self.set_frame(f);
            }
            None => self.select_frames((layer, layer), (f, f + 1)),
        }
        self.frame_pick = self.frame_sel.map(|f| (f, self.selection.clone()));
    }

    /// Whether the selection is still the one a Timeline click made (see `frame_pick`).
    pub fn frame_picked(&self) -> bool {
        matches!((&self.frame_pick, self.frame_sel), (Some((f, sel)), Some(cur)) if *f == cur && *sel == self.selection)
    }

    /// The span of `layer`'s keyframe holding frame `f`, as frames `start..end`.
    pub fn span_of(&self, layer: usize, f: u32) -> Option<(u32, u32)> {
        self.timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
            .and_then(|l| {
                l.frames.as_ref()?.iter().find(|fr| {
                    let i = fr.index.unwrap_or(0);
                    i <= f && f < i + fr.duration()
                })
            })
            .map(|fr| {
                let i = fr.index.unwrap_or(0);
                (i, i + fr.duration())
            })
    }

    /// What `layer` holds at the playhead selected, nothing else (not on a locked or hidden layer):
    /// a click on the layer or one of its frames.
    pub fn select_layer_contents(&mut self, layer: usize) {
        let tl = self.current().timeline.clone();
        let f = self.current().frame;
        self.parts.clear();
        self.subsel = None;
        self.ft_many = None;
        self.selection = self
            .renderer
            .selectable(&tl, f)
            .into_iter()
            .filter(|er| er.layer == layer)
            .collect();
    }

    /// A click on a layer's name: it becomes current, all its frames selected (the playhead stays)
    /// and what it holds there.
    pub fn click_layer(&mut self, layer: usize) {
        let end = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(layer))
            .and_then(|l| {
                l.frames
                    .as_ref()?
                    .iter()
                    .map(|fr| fr.index.unwrap_or(0) + fr.duration())
                    .max()
            })
            .unwrap_or(1);
        self.selected_layer = Some(layer);
        self.layer_set = None;
        self.frame_sel = Some(FrameSel {
            layers: (layer, layer),
            frames: (0, end.max(1)),
        });
        self.playing = false;
        self.select_layer_contents(layer);
    }

    /// The selected parts in brief (their frames and sizes), cheap to keep and compare.
    pub fn part_prints(&self) -> Vec<PartPrint> {
        self.parts
            .iter()
            .map(|(f, p)| {
                (
                    f.clone(),
                    p.sides.len(),
                    p.strokes.len(),
                    p.region.is_some(),
                )
            })
            .collect()
    }

    /// After the stage changed the selection (`before`: what it was): the layer of what was newly
    /// selected becomes current with its keyframe's span selected in the Timeline; nothing selected
    /// leaves no frames selected.
    pub fn follow_stage_selection(&mut self, before: &[ElementRef], before_parts: &[PartPrint]) {
        let parts = self.part_prints();
        if self.selection == before && parts == before_parts {
            return;
        }
        let tl = self.current().timeline.clone();
        let added = self
            .selection
            .iter()
            .rev()
            .find(|er| !before.contains(er))
            .map(|er| er.layer)
            .or_else(|| {
                parts
                    .iter()
                    .rev()
                    .find(|p| p.0.timeline == tl && !before_parts.contains(p))
                    .map(|p| p.0.layer)
            });
        if self.selection.is_empty() && self.parts.is_empty() {
            self.frame_sel = None;
            return;
        }
        let Some(layer) = added else {
            return;
        };
        let f = self.current().frame;
        self.selected_layer = Some(layer);
        self.layer_set = None;
        self.frame_sel = Some(FrameSel {
            layers: (layer, layer),
            frames: self.span_of(layer, f).unwrap_or((f, f + 1)),
        });
    }

    pub fn select_frames(&mut self, layers: (usize, usize), frames: (u32, u32)) {
        let layers = (layers.0.min(layers.1), layers.0.max(layers.1));
        self.frame_sel = Some(FrameSel { layers, frames });
        self.frame_more = None;
        self.selected_layer = Some(layers.0);
        self.layer_set = None;
        self.playing = false;
        self.set_frame(frames.0);
    }

    /// Properties ▸ ROTATION of the selected motion tween span: its turn over the span (degrees,
    /// clockwise positive); legacy 5.5 names the step "Reshape".
    pub fn span_rotation(&mut self, total: f64) -> Result<(), String> {
        let Some((fp, _)) = crate::motion_editor::span(self) else {
            return Ok(());
        };
        let c = ide_command::motion_props::set_rotation(&self.doc, &fp, total)
            .map_err(|e| e.to_string())?;
        self.edit("Reshape", c)
    }

    /// Properties ▸ PATH of the selected motion tween span: X and Y move the tween
    /// ("Move"), W and H scale its path ("Scale").
    pub fn span_path(
        &mut self,
        x: Option<f64>,
        y: Option<f64>,
        w: Option<f64>,
        h: Option<f64>,
    ) -> Result<(), String> {
        let Some((fp, _)) = crate::motion_editor::span(self) else {
            return Ok(());
        };
        let c = ide_command::motion_props::set_path_bounds(&self.doc, &fp, x, y, w, h)
            .map_err(|e| e.to_string())?;
        let label = if w.is_some() || h.is_some() {
            "Scale"
        } else {
            "Move"
        };
        self.edit(label, c)
    }

    /// Properties ▸ Sync graphic symbols of the selected motion tween span.
    pub fn span_sync(&mut self, on: bool) -> Result<(), String> {
        let Some((fp, _)) = crate::motion_editor::span(self) else {
            return Ok(());
        };
        let c =
            ide_command::motion_props::set_sync(&self.doc, &fp, on).map_err(|e| e.to_string())?;
        self.edit("Set Motion Tween Attributes", c)
    }
}
