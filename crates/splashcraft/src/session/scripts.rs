//! Scripts run on the document, and what they change of the app's state.

use super::*;

/// What a JSFL script runs on (see [`Session::jsfl_input`]); it can go to another thread.
#[derive(Debug)]
pub struct JsflInput {
    pub documents: Vec<(String, Document)>,
    pub fonts: Option<Arc<FontDb>>,
    pub toolbar: ide_jsfl::edit::Toolbar,
    /// Where the app is in the document (as the script's `document.selection` and so on).
    pub start: Option<ide_jsfl::edit::Start>,
    /// The script's file (`fl.scriptURI`), when it was run from one.
    pub script_uri: Option<String>,
}

/// The merge shapes a script moved and left floating (its document `after`) merged, as the
/// app's own steps leave them: each step's too, so that none floats after an Undo. Where they
/// were.
fn land_steps(
    before: &Document,
    after: &mut Document,
    steps: &mut [ide_jsfl::ScriptStep],
) -> Result<Vec<ide_command::lifted::Landed>, String> {
    use ide_command::{Command, apply, lifted::land};
    let err = |e: ide_command::Error| e.to_string();
    if !(steps.iter()).any(|s| ide_command::lifted::floats(&s.command)) {
        return Ok(Vec::new());
    }
    let mut landed = Vec::new();
    if let Some((cmd, l)) = land(after).map_err(err)? {
        apply(after, &cmd).map_err(err)?;
        landed = l;
    }
    // Each step first takes back the merging at the end of the one before.
    let mut doc = before.clone();
    let mut float: Option<(Command, Command)> = None;
    for st in steps {
        let (mut cmds, mut invs) = (Vec::new(), Vec::new());
        if let Some((merge, back)) = float.take() {
            apply(&mut doc, &back).map_err(err)?;
            cmds.push(back);
            invs.push(merge);
        }
        apply(&mut doc, &st.command).map_err(err)?;
        cmds.push(st.command.clone());
        invs.insert(0, st.inverse.clone());
        if let Some((merge, _)) = land(&doc).map_err(err)? {
            let back = apply(&mut doc, &merge).map_err(err)?;
            cmds.push(merge.clone());
            invs.insert(0, back.clone());
            float = Some((merge, back));
        }
        if cmds.len() > 1 {
            st.command = Command::Batch(cmds);
            st.inverse = Command::Batch(invs);
        }
    }
    Ok(landed)
}

impl Session {
    /// Runs a JSFL script with this document as `fl.getDocumentDOM()` (PLAN §12a). Each
    /// call that changed the document becomes a History step (named after the method, with
    /// its JSFL), kept when the script stops on an error. Returns its `fl.trace` output, or
    /// the output and the error.
    pub fn run_jsfl(&mut self, script: &str) -> Result<String, String> {
        let input = self.jsfl_input();
        let out = ide_jsfl::run_at(
            script,
            ide_jsfl::default_host(),
            input.fonts,
            input.documents,
            input.toolbar,
            input.start,
        );
        self.apply_jsfl(out)
    }

    /// What a script starts from: this document (as `fl.getDocumentDOM()`), the fonts and the Tools
    /// panel as it is (as in legacy 5.5: fill, stroke and the Text tool's settings).
    pub fn jsfl_input(&self) -> JsflInput {
        JsflInput {
            start: Some(self.jsfl_start()),
            documents: vec![self.jsfl_document()],
            fonts: self.renderer.fonts().cloned(),
            toolbar: self.jsfl_toolbar(),
            script_uri: None,
        }
    }

    /// Where the document is being edited, as a script starts there.
    pub fn jsfl_start(&self) -> ide_jsfl::edit::Start {
        let cur = self.current();
        // Merge shapes: a whole one is an element, else a part (a script has one).
        let mut selection = Vec::new();
        let mut part = None;
        for (f, p) in &self.parts {
            let whole = ide_command::restyle::whole_part(&self.doc, f).is_some_and(|w| {
                p.region.is_none()
                    && w.sides.iter().all(|s| p.sides.contains(s))
                    && w.strokes.iter().all(|s| p.strokes.contains(s))
            });
            match ide_command::merge_shape_path(&self.doc, f).filter(|_| whole) {
                Some(path) => selection.push(path),
                None => part = part.or_else(|| Some((f.clone(), p.clone()))),
            }
        }
        selection.extend(self.selection.iter().map(|er| self.path(*er)));
        ide_jsfl::edit::Start {
            timeline: Some(cur.timeline.clone()),
            scene: self.current_scene(),
            layer: self.selected_layer.unwrap_or(0),
            frame: cur.frame,
            selection,
            part,
            uri: self.jsfl_uri(),
            doc: None,
            uris: Vec::new(),
            group: self.jsfl_group(),
        }
    }

    /// The group (or drawing object) being edited, as a script gets it.
    pub(super) fn jsfl_group(&self) -> Option<ide_jsfl::edit::GroupMode> {
        let cur = self.current();
        cur.group.as_ref().map(|g| ide_jsfl::edit::GroupMode {
            frame: ide_command::FramePath {
                timeline: cur.timeline.clone(),
                layer: g.layer,
                keyframe: g.keyframe,
                group: g.path.clone(),
            },
            drawing: g.drawing.is_some(),
        })
    }

    /// Group-editing mode as a script left it (legacy 5.5 stays in it after the script).
    /// `steps_before`: the undo steps before the script's; `labels`: its steps' names (a drawing
    /// object it opened was opened at its last "Enter Edit Mode").
    pub(super) fn take_jsfl_group(
        &mut self,
        g: Option<ide_jsfl::edit::GroupMode>,
        steps_before: usize,
        labels: &[String],
    ) {
        if g == self.jsfl_group() {
            return;
        }
        // The script closed or changed what was open: its group levels go (the script
        // closed a drawing object it left).
        while self.path.len() > 1 && self.current().group.is_some() {
            self.path.pop();
        }
        if let Some(g) = g
            && g.frame.timeline == self.current().timeline
            && !g.frame.group.is_empty()
        {
            let drawing = g.drawing.then(|| DrawingLevel {
                steps: steps_before
                    + labels
                        .iter()
                        .rposition(|l| l == "Enter Edit Mode")
                        .unwrap_or(labels.len().saturating_sub(1)),
                primitive: false,
            });
            let here = self.current();
            let level = Editing {
                timeline: here.timeline.clone(),
                frame: here.frame,
                place: None,
                group: Some(GroupLevel {
                    layer: g.frame.layer,
                    keyframe: g.frame.keyframe,
                    path: g.frame.group,
                    drawing,
                }),
            };
            self.selected_layer = Some(g.frame.layer);
            self.path.push(level);
            self.playing = false;
        }
        self.selection.clear();
        self.parts.clear();
        self.subsel = None;
        self.sync_group_edit();
    }

    /// The document as a script gets it: on the scene shown.
    pub fn jsfl_document(&self) -> (String, Document) {
        let mut doc = (*self.doc).clone();
        doc.dom.current_timeline = Some(self.current_scene() as u32 + 1);
        (self.name.clone(), doc)
    }

    /// Its name without `.fla` or `.xfl`.
    pub fn stem(&self) -> &str {
        let n = &self.name;
        (n.strip_suffix(".fla").or_else(|| n.strip_suffix(".xfl"))).unwrap_or(n)
    }

    /// Its file as a script names it (`file:///` URI).
    pub fn jsfl_uri(&self) -> Option<String> {
        self.file
            .as_ref()
            .map(|f| ide_jsfl::publishing::path_to_uri(&f.to_string_lossy()))
    }

    /// The Tools panel as a script sees it: fill, stroke and the Text tool's settings.
    pub fn jsfl_toolbar(&self) -> ide_jsfl::edit::Toolbar {
        ide_jsfl::edit::Toolbar {
            fill: self.fill.clone(),
            stroke: self.stroke.clone(),
            text: Some((self.text_tool.field.clone(), self.text_tool.attrs.clone())),
            deco: self.deco.clone(),
            tools: ide_jsfl::edit::ToolOptions {
                tool: None,
                brush_size: self.brush_size,
                brush_shape: self.brush_shape,
                eraser_size: self.eraser_size,
                eraser_shape: self.eraser_shape,
                eraser_mode: self.eraser_mode,
                lock_fill: self.lock_fill,
                gap_size: self.gap_size,
                lasso_polygon: self.lasso_polygon,
                primitive: self.primitive,
                shape_options: self.shape_options,
                polystar_sides: self.polystar_sides,
                polystar_star: self.polystar_star,
                align_to_stage: self.align_to_stage,
                zoom: self.zoom / self.zoom_per,
            },
            app: crate::prefs::jsfl_app(),
            fill_matrix: self.fill_matrix,
        }
    }

    /// Sets the Tools panel's stroke; switched off, its settings are kept for `stroke_like`.
    pub fn set_stroke(&mut self, pen: Option<ide_geom::xfl::Pen>) {
        if pen.is_none() && self.stroke.is_some() {
            self.stroke_off = self.stroke.take();
        }
        self.stroke = pen;
    }

    /// The stroke, or while it is off the one it was: what a new colour's weight and style are.
    pub fn stroke_like(&self) -> Option<&ide_geom::xfl::Pen> {
        self.stroke.as_ref().or(self.stroke_off.as_ref())
    }

    /// The Tools panel as a script left it: fill, stroke, the Text tool's and Deco tool's settings,
    /// the tool it chose and the tools' options (as legacy 5.5's toolbar follows its scripts).
    pub fn take_jsfl_toolbar(&mut self, t: ide_jsfl::edit::Toolbar) {
        self.fill = t.fill;
        self.set_stroke(t.stroke);
        if let Some((field, attrs)) = t.text {
            self.text_tool.field = field;
            self.text_tool.attrs = attrs;
        }
        self.deco = t.deco;
        crate::prefs::take_jsfl_app(&t.app);
        let o = t.tools;
        self.brush_size = o.brush_size;
        self.brush_shape = o.brush_shape;
        self.eraser_size = o.eraser_size;
        self.eraser_shape = o.eraser_shape;
        self.eraser_mode = o.eraser_mode;
        self.lock_fill = o.lock_fill;
        self.gap_size = o.gap_size;
        self.lasso_polygon = o.lasso_polygon;
        self.primitive = o.primitive;
        self.shape_options = o.shape_options;
        self.polystar_sides = o.polystar_sides;
        self.polystar_star = o.polystar_star;
        self.align_to_stage = o.align_to_stage;
        self.fill_matrix = t.fill_matrix;
        // A script's zoomFactor: the window zooms as View ▸ Magnification does.
        if (o.zoom - self.zoom / self.zoom_per).abs() > 1e-9 {
            self.zoom = o.zoom.clamp(0.04, 20.0) * self.zoom_per;
        }
        if let Some(tool) = o.tool.as_deref().and_then(Tool::of_jsfl) {
            self.tool = tool;
        }
    }

    /// Takes a script's outcome: each call that changed this document becomes a History
    /// step (named after the method, with its JSFL), kept when the script stopped on an
    /// error. Returns its `fl.trace` output, or the output and the error.
    pub fn apply_jsfl(&mut self, out: ide_jsfl::Outcome) -> Result<String, String> {
        if let Some(t) = out.toolbar.clone() {
            self.take_jsfl_toolbar(t);
        }
        let after = out
            .documents
            .into_iter()
            .find(|(n, _)| *n == self.name)
            .map(|(_, d)| d);
        let steps: Vec<_> = out
            .steps
            .into_iter()
            .filter(|st| st.document == self.name)
            .collect();
        self.apply_jsfl_document(after, steps, out.groups.into_iter().next(), None)?;
        match out.error {
            None => Ok(out.output),
            Some(e) => Err(format!("{}{e}", out.output)),
        }
    }

    /// A script's changes to this document: it as the script left it (`after`) and the
    /// History steps that took it there.
    pub fn apply_jsfl_document(
        &mut self,
        after: Option<Document>,
        steps: Vec<ide_jsfl::ScriptStep>,
        group: Option<Option<ide_jsfl::edit::GroupMode>>,
        given: Option<u64>,
    ) -> Result<(), String> {
        // Changed since the script got it, by something that doesn't wait for scripts (the SWF
        // HISTORY of a publish just ended, a SWF panel).
        let changed = given.is_some_and(|r| r != self.revision);
        let steps_before = self.history.position();
        let labels: Vec<String> = steps.iter().map(|s| s.label.clone()).collect();
        // What changes without a step: SWF HISTORY by a script's Publish, Test Movie or Export
        // Movie, File Info by `setMetadata`.
        if let Some(d) = &after
            && steps.is_empty()
            && !changed
        {
            let mut now = (*self.doc).clone();
            if ide_command::unstepped::keep(&self.doc, d, &mut now) {
                let _ = self.mutate(|doc, _| {
                    *doc = now;
                    Ok::<(), ()>(())
                });
            }
        }
        self.landed.clear();
        if let Some(mut d) = after
            && !steps.is_empty()
        {
            let mut steps = steps;
            self.landed = land_steps(&self.doc, &mut d, &mut steps)?;
            // One History step per call that changed the document, as legacy 5.5 lists a command's
            // calls; each was applied to the script's copy, so the document becomes that copy and
            // the steps go on as they are.
            self.text_end();
            self.selection.clear();
            self.parts.clear();
            self.mutate(|doc, history| {
                // The script's steps are done again on the document as it is now.
                if changed {
                    for st in steps {
                        let r = history.run(doc, st.label, st.command);
                        r.map_err(|e| format!("The document changed while the script ran: {e}"))?;
                    }
                    return Ok(());
                }
                *doc = d;
                for st in steps {
                    history.push(ide_command::Step {
                        label: st.label,
                        command: st.command,
                        inverse: st.inverse,
                        jsfl: st.jsfl,
                        before: None,
                        after: None,
                    });
                }
                Ok::<(), String>(())
            })?;
            // A script may have added, removed or switched scenes.
            let saved = ide_command::scene::saved_current(&self.doc);
            if saved != self.current_scene() || self.doc.scenes().count() != self.scene_count {
                self.go_to_scene(saved);
            }
            self.scene_count = self.doc.scenes().count();
        }
        if let Some(g) = group {
            self.take_jsfl_group(g, steps_before, &labels);
        }
        Ok(())
    }

    /// The newest `n` History steps as one named `label` (Replay Steps, steps pasted).
    pub fn steps_as_one(&mut self, n: usize, label: &str) {
        let n = n.min(self.history.done().len());
        if n == 1 {
            self.history.relabel_last(label);
        } else {
            self.history.merge_last(n, label);
        }
    }

    /// The frame, layer and selection as a script left them, in the timeline being edited.
    /// `changed`: the script made steps (which had cleared the selection).
    pub fn take_jsfl_place(&mut self, p: ide_jsfl::Place, changed: bool) {
        let cur = self.current();
        if cur.timeline != p.timeline || cur.group.is_some() {
            return;
        }
        let now = self.jsfl_start();
        if !changed && cur.frame == p.frame && now.selection == p.selection && now.part == p.part {
            return;
        }
        self.set_frame(p.frame);
        self.selected_layer = Some(p.layer);
        let can = self.renderer.selectable(&p.timeline, self.current().frame);
        self.subsel = None;
        let landed = std::mem::take(&mut self.landed);
        let of = |f: &ide_command::FramePath| landed.iter().find(|l| l.frame == *f);
        let mut parts: Vec<_> = (landed.iter())
            .filter(|l| {
                let gone =
                    |e: &ElementPath| e.frame() == l.frame && l.place(e.element[0]).is_none();
                p.selection.iter().any(gone)
            })
            .filter_map(|l| Some((l.frame.clone(), l.part(&self.doc)?)))
            .collect();
        let selected = (p.selection.iter())
            .filter_map(|e| {
                let mut e = e.clone();
                if let (Some(l), [i]) = (of(&e.frame()), &mut e.element[..]) {
                    *i = l.place(*i)?;
                }
                Some(e)
            })
            .filter_map(|e| match e.element[..] {
                [element] => Some(ElementRef {
                    layer: e.layer,
                    keyframe: e.keyframe,
                    element,
                }),
                _ => None,
            })
            .filter(|er| can.contains(er))
            .collect();
        // Merge shapes as their parts.
        self.select_these(selected);
        parts.extend(p.part);
        for (f, part) in parts {
            self.parts.retain(|(g, _)| *g != f);
            self.parts.push((f, part));
        }
    }

    /// Records the JSFL the newest History step corresponds to (for steps made outside the
    /// session's own methods, such as the drawing tools).
    pub fn record_jsfl(&mut self, jsfl: String) {
        self.history.set_last_jsfl(jsfl);
    }

    /// Records the JSFL the newest History step corresponds to.
    pub(super) fn record(&mut self, jsfl: Option<String>) {
        if let Some(j) = jsfl {
            self.history.set_last_jsfl(j);
        }
    }
}
