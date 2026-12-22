//! Copy and paste, inside a document and between them.

use super::*;

/// A document something was copied in: which, and as it was then.
pub type ClipDoc = (u64, Arc<ide_model::Document>);

/// What another program put on the system clipboard.
#[derive(Debug, Clone, PartialEq)]
pub enum OutsideClip {
    Text(String),
    /// Width, height and straight RGBA.
    Picture(u32, u32, Vec<u8>),
}

/// What Edit ▸ Paste puts on the stage ([`Session::paste_command`]).
#[derive(Debug, Clone)]
pub enum PasteWhat {
    /// Elements copied here, from document `src` if another.
    Items {
        items: Vec<ide_model::PageElement>,
        src: Option<Arc<ide_model::Document>>,
        center: Option<(f64, f64)>,
        how: ide_command::library::Conflict,
        /// The armature they are all of ([`Session::copied_armature`]).
        armature: Option<Box<ide_model::Layer>>,
    },
    /// Another program's, where to, and the time.
    Outside(OutsideClip, (f64, f64), u64),
}

/// Copied frames, layers, motions and poses, on their way from one document to another.
#[derive(Debug, Default)]
pub struct Clips {
    pub(super) frames: Vec<ide_command::frames::LayerClip>,
    pub(super) frames_doc: Option<ClipDoc>,
    pub(super) layers: Option<(Vec<ide_model::Layer>, String)>,
    pub(super) layers_doc: Option<ClipDoc>,
    pub(super) motion: Option<(ide_xfl::xml::Element, String)>,
    pub(super) classic: Option<(ide_command::frames::Clip, String)>,
    pub(super) props: Option<ide_command::motion_span::Properties>,
    pub(super) pose: Option<ide_command::ik::Pose>,
}

impl Session {
    /// Which document this is: the same for all its windows.
    pub fn doc_group(&self) -> u64 {
        self.window.map_or(self.id, |(g, _)| g)
    }

    pub(super) fn clip_doc(&self) -> ClipDoc {
        (self.doc_group(), Arc::new((*self.doc).clone()))
    }

    /// The copied frames, layers, motions and poses, taken from this document for the next one:
    /// they are the application's.
    pub fn take_clips(&mut self) -> Clips {
        use std::mem::take;
        Clips {
            frames: take(&mut self.frame_clip),
            frames_doc: take(&mut self.frame_clip_doc),
            layers: take(&mut self.layer_clip),
            layers_doc: take(&mut self.layer_clip_doc),
            motion: take(&mut self.motion_clip),
            classic: take(&mut self.classic_clip),
            props: take(&mut self.props_clip),
            pose: take(&mut self.pose_clip),
        }
    }

    /// Gives this document the clips of the one before.
    pub fn put_clips(&mut self, c: Clips) {
        self.frame_clip = c.frames;
        self.frame_clip_doc = c.frames_doc;
        self.layer_clip = c.layers;
        self.layer_clip_doc = c.layers_doc;
        self.motion_clip = c.motion;
        self.classic_clip = c.classic;
        self.props_clip = c.props;
        self.pose_clip = c.pose;
    }

    /// The other document the copied layers (`layers`) or frames come from, and the library
    /// items they use. Copied here: this document as it was then, and those of them deleted or
    /// renamed since (`None`: there are none).
    pub(super) fn clip_source(
        &self,
        layers: bool,
    ) -> Option<(Arc<ide_model::Document>, Vec<String>)> {
        let doc = if layers {
            &self.layer_clip_doc
        } else {
            &self.frame_clip_doc
        };
        let (from, src) = doc.as_ref()?;
        let names = if layers {
            let l = self.layer_clip.iter().flat_map(|c| c.0.iter());
            ide_command::library::frames_use(l.flat_map(|l| l.frames.iter().flat_map(|f| f.iter())))
        } else {
            ide_command::library::frames_use(self.frame_clip.iter().flat_map(|c| c.frames.iter()))
        };
        if *from != self.doc_group() {
            return Some((src.clone(), names));
        }
        let gone = self.gone(names);
        (!gone.is_empty()).then(|| (src.clone(), gone))
    }

    /// Those of `names` this library doesn't have (any more).
    pub fn gone(&self, mut names: Vec<String>) -> Vec<String> {
        names.retain(|n| !ide_command::symbol::has_item(&self.doc, n));
        names
    }

    /// The document copied layers (`layers`) or frames come from when some of what they use
    /// is in this library with other contents: the paste asks first.
    pub fn clip_conflict(&self, layers: bool) -> Option<Arc<ide_model::Document>> {
        let doc = if layers {
            &self.layer_clip_doc
        } else {
            &self.frame_clip_doc
        };
        if doc.as_ref().is_some_and(|(g, _)| *g == self.doc_group()) {
            return None;
        }
        let (src, names) = self.clip_source(layers)?;
        let c = ide_command::library::import_conflicts(&self.doc, &src, &names);
        (!c.is_empty()).then_some(src)
    }

    /// Edit ▸ Timeline ▸ Paste Frames on the selected frames (`frames::paste_layers`), with
    /// the library items they use when copied in another document, as one step. The
    /// selection stays; the last layer pasted to is current.
    pub fn paste_frames(&mut self, how: ide_command::library::Conflict) -> Result<(), String> {
        if self.frame_clip.is_empty() {
            return Err("No frames to paste.".into());
        }
        let sel = self.frame_selection();
        let mut clips = self.frame_clip.clone();
        let before = self.history.position();
        if let Some((src, names)) = self.clip_source(false)
            && let Some((c, map)) = ide_command::library::bring(&self.doc, &src, &names, how)
        {
            self.edit("Paste Frames", c)?;
            let f = clips.iter_mut().flat_map(|c| c.frames.iter_mut());
            ide_command::library::rename_frames_uses(f, &map);
        }
        let targets: Vec<usize> = (sel.layers.0..=sel.layers.1).collect();
        let tl = self.current().timeline.clone();
        let (c, current) =
            ide_command::frames::paste_layers(&self.doc, &tl, &targets, sel.frames, &clips, now())
                .map_err(|e| e.to_string())?;
        self.edit("Paste Frames", c)?;
        self.record(crate::jsfl::frames(FrameAction::PasteFrames, sel));
        let n = self.history.position().saturating_sub(before);
        if n > 1 {
            self.history.merge_last(n, "Paste Frames");
        }
        self.selection.clear();
        self.subsel = None;
        self.gradient_target = None;
        self.select_frames(sel.layers, sel.frames);
        self.selected_layer = Some(current);
        Ok(())
    }

    /// Edit ▸ Timeline ▸ Paste Layers, with what they use as [`Self::paste_frames`].
    pub fn paste_layers(&mut self, how: ide_command::library::Conflict) -> Result<(), String> {
        let before = self.history.position();
        let kept = self.layer_clip.clone();
        if let Some((src, names)) = self.clip_source(true)
            && let Some((c, map)) = ide_command::library::bring(&self.doc, &src, &names, how)
        {
            self.edit("Paste Layers", c)?;
            for l in self.layer_clip.iter_mut().flat_map(|c| c.0.iter_mut()) {
                let f = l.frames.iter_mut().flat_map(|f| f.iter_mut());
                ide_command::library::rename_frames_uses(f, &map);
            }
        }
        let r = self.layer_action(LayerAction::Paste);
        self.layer_clip = kept;
        let n = self.history.position().saturating_sub(before);
        if n > 1 {
            self.history.merge_last(n, "Paste Layers");
        }
        r
    }

    /// The selection as a bitmap for the system clipboard (Preferences ▸ Clipboard: `dpi`,
    /// `bits` 8, 24 or 32): width, height and RGBA pixels; `None` with nothing selected.
    pub fn clipboard_image(&self, dpi: u32, bits: u8) -> Option<(u32, u32, Vec<u8>)> {
        let mut frames: Vec<(ide_command::FramePath, Vec<usize>)> = Vec::new();
        for er in &self.selection {
            let f = self.frame_of(*er);
            match frames.iter_mut().find(|(g, _)| *g == f) {
                Some((_, v)) => v.push(er.element),
                None => frames.push((f, vec![er.element])),
            }
        }
        let part = self.part().cloned();
        ide_command::to_bitmap::clipboard_image(
            &self.doc,
            self.renderer.fonts().cloned(),
            &frames,
            part.as_ref().map(|(f, p)| (f, p)),
            self.current().frame,
            dpi,
            bits,
        )
    }

    /// Delete: the selected part, or the selected elements.
    /// Edit ▸ Copy: the selected elements and pieces of raw shapes, bottom first. Empty when
    /// nothing is selected.
    pub fn copy_selection(&self) -> Result<Vec<ide_model::PageElement>, String> {
        if let Some(e) = self.copy_path() {
            return Ok(vec![e]);
        }
        // Both, in stacking order: a frame's raw shape lies below its other elements.
        type Stacked = (
            (std::cmp::Reverse<usize>, usize, usize),
            ide_model::PageElement,
        );
        let mut out: Vec<Stacked> = Vec::new();
        for (frame, part) in &self.parts {
            let piece =
                ide_command::copy_part(&self.doc, frame, part).map_err(|e| e.to_string())?;
            out.push(((std::cmp::Reverse(frame.layer), frame.keyframe, 0), piece));
        }
        for &er in &self.selection {
            if let Some(e) = ide_command::element(&self.doc, &self.path(er)) {
                let at = (std::cmp::Reverse(er.layer), er.keyframe, er.element + 1);
                // An armature's part as it is posed here.
                let posed = ide_command::ik_follow::shown(
                    &self.doc,
                    &self.frame_of(er),
                    er.element,
                    self.edit_at(),
                );
                out.push((at, posed.unwrap_or_else(|| e.clone())));
            }
        }
        out.sort_by_key(|(at, _)| *at);
        Ok((out.into_iter())
            .map(|(_, e)| ide_command::transform::copied(e))
            .collect())
    }

    /// Edit ▸ Paste of `what`. Onto a motion tween's span (legacy 5.5) a stroke becomes its motion
    /// path, an instance or a text field its target, after the question whether it replaces the one
    /// there; anything else is refused.
    pub fn paste_command(&mut self, what: PasteWhat) -> Result<(), String> {
        let whole = matches!(
            &what,
            PasteWhat::Items {
                armature: Some(_),
                ..
            }
        );
        if whole {
            return self.paste_what(what);
        }
        if self.armature_layer().is_some() {
            self.notice = Some(ide_command::ik_follow::NO_OBJECTS.into());
            return Ok(());
        }
        let span = self
            .draw_frame()
            .filter(|f| ide_command::motion::no_drawing(&self.doc, f).is_some());
        let Some(fp) = span else {
            return self.paste_what(what);
        };
        let target = match &what {
            PasteWhat::Items { items, .. } => {
                if self.paste_path(items)? {
                    return Ok(());
                }
                items.iter().any(ide_command::motion::can_be_target)
            }
            PasteWhat::Outside(clip, ..) => matches!(clip, OutsideClip::Text(_)),
        };
        if !target {
            self.notice = Some(ide_command::motion::NOT_A_PATH.into());
            return Ok(());
        }
        let taken = ide_command::frame_ref_pub(&self.doc, &fp)
            .is_some_and(|f| f.elements.iter().flat_map(|l| l.iter()).next().is_some());
        if taken {
            self.pending_paste = Some(what);
            self.warning = Some(crate::warnings::Pending::new(
                crate::prefs::WARN_REPLACE_TARGET,
                crate::warnings::Then::Paste,
            ));
            return Ok(());
        }
        self.paste_what(what)
    }

    /// The Paste waiting for [`Self::paste_command`]'s question, done (`yes`) or dropped.
    pub fn paste_answered(&mut self, yes: bool) -> Result<(), String> {
        match self.pending_paste.take() {
            Some(what) if yes => self.paste_what(what),
            _ => Ok(()),
        }
    }

    pub(super) fn paste_what(&mut self, what: PasteWhat) -> Result<(), String> {
        match what {
            PasteWhat::Items {
                items,
                src,
                center,
                how,
                armature,
            } => self.paste_with(&items, armature.as_deref(), src.as_deref(), center, how),
            PasteWhat::Outside(clip, at, now) => self.paste_outside(&clip, at, now),
        }
    }

    /// Paste of elements copied from document `src`: the library items they use come too when it's
    /// another document (legacy 5.5's paste), in the same step.
    pub fn paste_from(
        &mut self,
        items: &[ide_model::PageElement],
        src: Option<&ide_model::Document>,
        center: Option<(f64, f64)>,
        how: ide_command::library::Conflict,
    ) -> Result<(), String> {
        self.paste_with(items, None, src, center, how)
    }

    /// The armature the selection is all of, for the clipboard.
    pub fn copied_armature(&self) -> Option<ide_model::Layer> {
        if !self.parts.is_empty() {
            return None;
        }
        ide_command::ik_follow::copied(&self.doc, &self.selected_by_frame())
    }

    /// Paste of a whole armature: on a layer of its own above the current one (legacy 5.5).
    pub(super) fn paste_armature(
        &mut self,
        armature: &ide_model::Layer,
        items: &[ide_model::PageElement],
        center: Option<(f64, f64)>,
    ) -> Result<(), String> {
        let by = match (center, ide_command::elements_bounds(&self.doc, items)) {
            (Some((cx, cy)), Some((l, t, r, b))) => {
                let tw = |v: f64| (v * 20.0).round() / 20.0;
                (tw(cx - (l + r) / 2.0), tw(cy - (t + b) / 2.0))
            }
            _ => (0.0, 0.0),
        };
        let tl = self.current().timeline.clone();
        let layer = self.selected_layer.unwrap_or(0);
        // From the keyframe the playhead is on, as elements are pasted.
        let start = (self.draw_frame())
            .and_then(|f| ide_command::frame_ref_pub(&self.doc, &f)?.index)
            .unwrap_or(0);
        let (c, at) = ide_command::ik_follow::paste(&self.doc, &tl, layer, start, armature, by)
            .map_err(|e| e.to_string())?;
        self.parts.clear();
        self.selection.clear();
        let label = if center.is_some() {
            "Paste in Center"
        } else {
            "Paste in Place"
        };
        self.edit(label, c)?;
        self.selected_layer = Some(at.layer);
        self.selection = (0..items.len())
            .map(|element| ElementRef {
                layer: at.layer,
                keyframe: at.keyframe,
                element,
            })
            .collect();
        self.record(Some(if center.is_some() {
            crate::jsfl::doc("clipPaste")
        } else {
            crate::jsfl::doc_call("clipPaste", &["true".into()])
        }));
        Ok(())
    }

    pub(crate) fn paste_with(
        &mut self,
        items: &[ide_model::PageElement],
        armature: Option<&ide_model::Layer>,
        src: Option<&ide_model::Document>,
        center: Option<(f64, f64)>,
        how: ide_command::library::Conflict,
    ) -> Result<(), String> {
        let before = self.history.position();
        let selected = self.selection.clone();
        let mut items = items.to_vec();
        let mut armature = armature.cloned();
        if let Some(src) = src
            && !std::ptr::eq(src, &*self.doc)
        {
            let names = ide_command::library::elements_use(&items);
            if !names.is_empty()
                && let Ok((c, done, placed)) =
                    ide_command::library::import_resolved(&self.doc, src, &names, how)
                && !done.is_empty()
            {
                self.edit("Paste", c)?;
                let map: Vec<(String, String)> = names
                    .into_iter()
                    .zip(placed)
                    .filter(|(a, b)| a != b)
                    .collect();
                ide_command::library::rename_uses(&mut items, &map);
                if let Some(a) = &mut armature {
                    let f = a.frames.iter_mut().flat_map(|f| f.iter_mut());
                    ide_command::library::rename_frames_uses(f, &map);
                }
            }
        }
        let r = match &armature {
            Some(a) => self.paste_armature(a, &items, center),
            None => self.paste(&items, center),
        };
        // Refused: nor does the Library keep what came for it.
        if r.is_err() {
            if self.history.position() > before {
                self.take_back_to(before);
                self.selection = selected;
            }
            return r;
        }
        let n = self.history.position().saturating_sub(before);
        if n > 1 {
            let label = if center.is_some() {
                "Paste in Center"
            } else {
                "Paste in Place"
            };
            self.history.merge_last(n, label);
        }
        r
    }

    /// Edit ▸ Paste in Center of text or a picture copied in another program (legacy 5.5): step
    /// "Paste", the new text or bitmap instance selected.
    pub fn paste_outside(
        &mut self,
        what: &OutsideClip,
        center: (f64, f64),
        now: u64,
    ) -> Result<(), String> {
        self.draw_frame()
            .ok_or("The current layer is locked, or has no frame here.")?;
        let before = self.history.position();
        let item = match what {
            OutsideClip::Text(t) => {
                let face = (self.renderer.fonts())
                    .and_then(|db| {
                        [
                            "Times-Roman",
                            "Times",
                            "Times New Roman",
                            "Liberation Serif",
                            "DejaVu Serif",
                        ]
                        .into_iter()
                        .find_map(|n| db.find(n, false, false).map(|f| f.postscript.clone()))
                    })
                    .unwrap_or_else(|| "Times-Roman".into());
                let measure = |t: &ide_model::Text| self.measure_text(t);
                PageElement::Text(ide_command::text::pasted(t, &face, &measure))
            }
            OutsideClip::Picture(w, h, rgba) => {
                let (cmd, e) = ide_command::to_bitmap::pasted_picture(&self.doc, *w, *h, rgba, now)
                    .map_err(|e| e.to_string())?;
                self.edit("Paste", cmd)?;
                e
            }
        };
        let r = self.paste(&[item], Some(center));
        let n = self.history.position().saturating_sub(before);
        self.history.merge_last(n, "Paste");
        r
    }

    /// Edit ▸ Paste with a frame of a motion tween span selected and a stroke copied (a shape of
    /// strokes only, one run): the stroke becomes the span's motion path, starting at the object,
    /// the stroke's own place left behind; step "Paste" (legacy 5.5). `Ok(false)`: not such a
    /// paste.
    pub fn paste_path(&mut self, items: &[ide_model::PageElement]) -> Result<bool, String> {
        let [ide_model::PageElement::Shape(sh)] = items else {
            return Ok(false);
        };
        let map = ide_geom::xfl::from_shape(sh);
        if map.edges.is_empty() || map.edges.iter().any(|e| e.fill0 != 0 || e.fill1 != 0) {
            return Ok(false);
        }
        let Some(curves) = stroke_run(&map) else {
            return Ok(false);
        };
        let Some(fp) = self.draw_frame() else {
            return Ok(false);
        };
        let span = ide_command::frame_ref_pub(&self.doc, &fp)
            .is_some_and(|f| ide_tween::xfl::motion_object(f).is_some());
        if !span {
            return Ok(false);
        }
        let c = ide_command::motion_path::from_curves(&self.doc, &fp, &curves)
            .map_err(|e| e.to_string())?;
        self.edit("Paste", c)?;
        Ok(true)
    }

    /// Selects what raw shapes merged into `frame`'s shape became there.
    pub(super) fn select_pieces(&mut self, frame: &ide_command::FramePath, raw: &[ide_geom::Map]) {
        let Some(m) = ide_command::merge_map(&self.doc, frame) else {
            return;
        };
        let part = raw
            .iter()
            .filter_map(|p| ide_geom::select::reselect(&m, p))
            .reduce(|a, b| a.union(&b));
        if let Some(p) = part {
            self.parts.push((frame.clone(), p));
        }
    }

    /// Edit ▸ Paste in Center (`center`: the visible stage's centre, the edited timeline's
    /// pixels; the copy's bounds centred there) or Paste in Place (`None`): onto the drawing
    /// frame, selected. Shape pieces merge into the frame's shape.
    pub fn paste(
        &mut self,
        items: &[ide_model::PageElement],
        center: Option<(f64, f64)>,
    ) -> Result<(), String> {
        let home = self.paste_home.take();
        if items.is_empty() {
            return Ok(());
        }
        let frame = self.draw_frame().ok_or("nothing to paste onto here")?;
        // Onto a motion tween: the first that can be is its target.
        let tweened = ide_command::motion::no_drawing(&self.doc, &frame).is_some();
        let items = if tweened {
            let i = (items.iter().position(ide_command::motion::can_be_target))
                .ok_or(ide_command::motion::NOT_A_PATH)?;
            &items[i..=i]
        } else {
            items
        };
        let by = match (center, ide_command::elements_bounds(&self.doc, items)) {
            (Some((cx, cy)), Some((l, t, r, b))) => {
                // Whole twips, as legacy 5.5 moves things.
                let tw = |v: f64| (v * 20.0).round() / 20.0;
                (tw(cx - (l + r) / 2.0), tw(cy - (t + b) / 2.0))
            }
            _ => (0.0, 0.0),
        };
        let mut items = items.to_vec();
        let bindings = ide_command::databinding::renumber_copies(
            &self.doc,
            &frame.timeline,
            &mut items,
            home.as_ref() == Some(&frame.timeline),
        );
        let (mut cmd, mut added, raw) =
            ide_command::paste_pieces(&self.doc, &frame, &items, by, false)
                .map_err(|e| e.to_string())?;
        if tweened {
            let mut d = (*self.doc).clone();
            ide_command::apply(&mut d, &cmd).map_err(|e| e.to_string())?;
            let path = ElementPath {
                timeline: frame.timeline.clone(),
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: added.clone(),
            };
            let new = ide_command::element(&d, &path)
                .cloned()
                .ok_or("nothing to paste here")?;
            let start = ide_command::frame_ref_pub(&self.doc, &frame)
                .and_then(|f| f.index)
                .unwrap_or(0);
            let offset = self.current().frame - start;
            let (c, removed) = ide_command::motion::replace_target(&self.doc, &frame, offset, new)
                .map_err(|e| e.to_string())?;
            (cmd, added) = (c, vec![0]);
            if removed {
                self.notice = Some(ide_command::motion::REMOVED_PROPERTIES.into());
            }
        }
        if let Some(b) = bindings {
            cmd = Command::Batch(vec![b, cmd]);
        }
        self.parts.clear();
        self.edit(
            if center.is_some() {
                "Paste in Center"
            } else {
                "Paste in Place"
            },
            cmd,
        )?;
        self.select_pieces(&frame, &raw);
        self.selection = added
            .into_iter()
            .map(|element| ElementRef {
                layer: frame.layer,
                keyframe: frame.keyframe,
                element,
            })
            .collect();
        self.record(Some(if center.is_some() {
            crate::jsfl::doc("clipPaste")
        } else {
            crate::jsfl::doc_call("clipPaste", &["true".into()])
        }));
        Ok(())
    }
}
