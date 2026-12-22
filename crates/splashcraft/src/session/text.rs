//! Editing text on the stage.

use super::*;

/// The Text tool's settings for new fields (its Properties panel).
#[derive(Debug, Clone, PartialEq)]
pub struct TextTool {
    pub field: ide_command::text::Field,
    /// Character and paragraph attributes, the colour included (its own, black at first,
    /// set from the Properties panel while no field is being edited).
    pub attrs: ide_model::element::TextAttrs,
}

impl Default for TextTool {
    fn default() -> Self {
        Self::launch(crate::prefs::launch_vertical())
    }
}

impl TextTool {
    /// The settings a new document's Text tool starts with: `vertical` is Preferences ▸ Text ▸
    /// Default text orientation as it was at launch, vertical left to right (whatever Right to left
    /// text flow says).
    pub fn launch(vertical: bool) -> Self {
        Self {
            field: ide_command::text::Field {
                orientation: vertical.then(|| "vertical left to right".to_owned()),
                ..Default::default()
            },
            attrs: ide_model::element::TextAttrs {
                face: Some("Times New Roman".into()),
                size: Some(12.0),
                fill_color: Some("#000000".into()),
                ..Default::default()
            },
        }
    }
}

/// The word around character `at` of `cs`: the run of letters and digits (or else of
/// other characters other than a paragraph break) that holds it, as `from..to`. A paragraph
/// break selects only itself.
pub fn word_at(cs: &[char], at: usize) -> (usize, usize) {
    if cs.is_empty() {
        return (0, 0);
    }
    // The character after the click point, or the last one at the end.
    let i = at.min(cs.len() - 1);
    let class = |c: char| -> u8 {
        if c == '\r' {
            0
        } else if c.is_alphanumeric() || c == '_' || c == '\'' {
            1
        } else if c.is_whitespace() {
            2
        } else {
            3
        }
    };
    let k = class(cs[i]);
    if k == 0 {
        return (i, i + 1);
    }
    let mut a = i;
    while a > 0 && class(cs[a - 1]) == k {
        a -= 1;
    }
    let mut b = i + 1;
    while b < cs.len() && class(cs[b]) == k {
        b += 1;
    }
    (a, b)
}

/// A text field being edited on the stage. Edits show at once without History steps; when
/// editing ends they become one step against `base`, the document as editing began.
#[derive(Debug, Clone)]
pub struct TextEditing {
    pub path: ElementPath,
    /// Caret and the other end of the selection (character indices).
    pub caret: usize,
    pub anchor: usize,
    /// What an input method is composing, in the text already but not settled.
    pub composing: Option<Composing>,
    pub(super) base: Arc<Document>,
    /// Made by this edit (Undo takes it away), rather than an existing field.
    pub(super) new: bool,
}

/// Text an input method (Chinese, Japanese, Korean, accents) is composing: its characters in
/// the field, and the part being converted, counted from its first.
#[derive(Debug, Clone, PartialEq)]
pub struct Composing {
    pub from: usize,
    pub to: usize,
    pub active: Option<std::ops::Range<usize>>,
}

/// The text attributes a solid `fill` sets; `None` for any other.
pub(super) fn text_paint(
    fill: &ide_command::restyle::Change<ide_geom::xfl::Paint>,
) -> Option<impl Fn(&mut ide_model::element::TextAttrs) + use<>> {
    let ide_command::restyle::Change::Set(p) = fill else {
        return None;
    };
    let (color, alpha) = (p.color.to_uppercase(), p.alpha);
    p.pattern
        .is_none()
        .then_some(move |a: &mut ide_model::element::TextAttrs| {
            a.fill_color = Some(color.clone());
            a.alpha = (alpha < 1.0).then_some(alpha);
        })
}

/// A paint's `#rrggbb` colour and alpha (0–1) as an RGBA colour.
pub(super) fn paint_rgba(color: &str, alpha: f64) -> ide_render::Rgba {
    let v = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
    ide_render::Rgba::new(
        (v >> 16) as u8,
        (v >> 8) as u8,
        v as u8,
        (alpha * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// `m` applied to a point.
/// A stroke's edges as one run of cubics (pixels, offsets from its start): from an end
/// (the first edge's start for a closed one), each edge after the last in turn. `None`
/// when they don't make one run.
pub(super) fn stroke_run(map: &ide_geom::Map) -> Option<Vec<[(f64, f64); 4]>> {
    use ide_geom::seg::Seg;
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let segs: Vec<Seg> = map.edges.iter().map(|e| e.seg).collect();
    let degree = |p: ide_geom::seg::Pt| {
        segs.iter()
            .filter(|s| s.from == p)
            .chain(segs.iter().filter(|s| s.to == p))
            .count()
    };
    // From an end: the first edge's start if it is one, else its end, else any end.
    let start = [segs[0].from, segs[0].to]
        .into_iter()
        .chain(segs.iter().flat_map(|s| [s.from, s.to]))
        .find(|&p| degree(p) == 1)
        .unwrap_or(segs[0].from);
    let mut left = segs.clone();
    let mut at = start;
    let mut run = Vec::new();
    while !left.is_empty() {
        let i = left.iter().position(|s| s.from == at || s.to == at)?;
        let s = left.remove(i);
        let s = if s.from == at {
            s
        } else {
            Seg {
                from: s.to,
                ctrl: s.ctrl,
                to: s.from,
            }
        };
        at = s.to;
        run.push(s);
    }
    let o = start.f();
    let p = |q: (f64, f64)| ((q.0 - o.0) / k, (q.1 - o.1) / k);
    Some(
        run.iter()
            .map(|s| {
                let (a, b) = (s.from.f(), s.to.f());
                let c = s
                    .ctrl
                    .map_or(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), |c| c.f());
                // A quadratic as a cubic: handles two thirds of the way to its control point.
                let h =
                    |e: (f64, f64)| (e.0 + (c.0 - e.0) * 2.0 / 3.0, e.1 + (c.1 - e.1) * 2.0 / 3.0);
                [p(a), p(h(a)), p(h(b)), p(b)]
            })
            .collect(),
    )
}

impl Session {
    /// Lays a field out for its size (an estimate without fonts).
    pub fn measure_text(&self, t: &ide_model::Text) -> ide_command::text::Measure {
        match self.renderer.fonts() {
            Some(f) => {
                let (width, height) =
                    ide_render::text::measure(t, f, ide_render::text::Platform::Windows);
                ide_command::text::Measure { width, height }
            }
            None => {
                let cs = ide_command::text::chars(t);
                let size = cs.first().and_then(|c| c.1.size).unwrap_or(12.0);
                let lines = cs.iter().filter(|c| c.0 == '\r').count() + 1;
                ide_command::text::Measure {
                    width: cs.len() as f64 * size * 0.5,
                    height: lines as f64 * (size + 2.0) - 2.0,
                }
            }
        }
    }

    /// The field being edited.
    pub fn edited_text(&self) -> Option<&ide_model::Text> {
        let e = self.text_edit.as_ref()?;
        match ide_command::element(&self.doc, &e.path)? {
            PageElement::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Text tool: a new empty field with its box's top left at `at`, `width` wide (else
    /// growing with its text), being edited.
    pub fn text_new(&mut self, at: (f64, f64), width: Option<f64>) -> Result<(), String> {
        self.text_end();
        let frame = self.plain_frame("The current layer is locked, or has no frame here.")?;
        let mut attrs = self.text_tool.attrs.clone();
        // A face this machine has: the tool's, else a common serif.
        if let Some(db) = self.renderer.fonts() {
            let has = |n: &str| db.find(n, false, false).map(|f| f.postscript.clone());
            if has(attrs.face.as_deref().unwrap_or("")).is_none()
                && let Some(ps) = [
                    "Times New Roman",
                    "Times",
                    "Liberation Serif",
                    "DejaVu Serif",
                ]
                .into_iter()
                .find_map(has)
            {
                attrs.face = Some(ps.clone());
                self.text_tool.attrs.face = Some(ps);
            }
        }
        let base = Arc::clone(&self.doc);
        let measure = |t: &ide_model::Text| self.measure_text(t);
        let (cmd, i) = ide_command::text::new_text(
            &self.doc,
            &frame,
            ide_command::text::Place { at, width },
            &self.text_tool.field,
            &attrs,
            "",
            &measure,
        )
        .map_err(|e| e.to_string())?;
        self.mutate(|doc, _| {
            ide_command::apply(doc, &cmd)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })?;
        self.selection.clear();
        self.text_edit = Some(TextEditing {
            path: ElementPath {
                timeline: frame.timeline,
                layer: frame.layer,
                keyframe: frame.keyframe,
                // Inside a group being edited: a member of it.
                element: frame.group.iter().copied().chain([i]).collect(),
            },
            caret: 0,
            anchor: 0,
            composing: None,
            base,
            new: true,
        });
        Ok(())
    }

    /// Starts editing the field at `path`, the caret at `caret`.
    pub fn text_begin(&mut self, path: ElementPath, caret: usize) {
        self.text_end();
        if !matches!(
            ide_command::element(&self.doc, &path),
            Some(PageElement::Text(_))
        ) {
            return;
        }
        self.selection.clear();
        self.text_edit = Some(TextEditing {
            path,
            caret,
            anchor: caret,
            composing: None,
            base: Arc::clone(&self.doc),
            new: false,
        });
    }

    /// Edit ▸ Edit Selected on a text field: the Text tool, editing it with the caret at its end,
    /// as legacy 5.5. Whether `er` is a field.
    pub fn edit_selected_text(&mut self, er: ElementRef) -> bool {
        let path = self.path(er);
        let Some(PageElement::Text(t)) = ide_command::element(&self.doc, &path) else {
            return false;
        };
        let n = ide_command::text::chars(t).len();
        self.tool = Tool::Text;
        self.text_begin(path, n);
        true
    }

    /// Shows a changed field (sized again) without a History step.
    pub(super) fn text_preview(&mut self, mut t: ide_model::Text) {
        let Some(path) = self.text_edit.as_ref().map(|e| e.path.clone()) else {
            return;
        };
        let m = self.measure_text(&t);
        ide_command::text::fit(&mut t, m);
        let cmd = Command::Replace {
            path,
            element: Box::new(PageElement::Text(t)),
        };
        let _ = self.mutate(|doc, _| ide_command::apply(doc, &cmd).map(|_| ()));
    }

    /// The selected characters (`from..to`) of the field being edited.
    pub fn text_range(&self) -> Option<(usize, usize)> {
        let e = self.text_edit.as_ref()?;
        Some((e.caret.min(e.anchor), e.caret.max(e.anchor)))
    }

    /// Typing: `s` replaces the selected characters.
    pub fn text_type(&mut self, s: &str) {
        self.text_settle();
        self.text_insert(s);
    }

    /// What an input method is composing stays in the text as it is.
    pub(super) fn text_settle(&mut self) {
        if let Some(e) = &mut self.text_edit
            && let Some(c) = e.composing.take()
        {
            (e.caret, e.anchor) = (c.to, c.to);
        }
    }

    /// An input method's text so far, in place of the selection or of what it showed before;
    /// `active`: the part being converted. Empty: given up.
    pub fn text_compose(&mut self, s: &str, active: Option<std::ops::Range<usize>>) {
        let Some(from) = self.text_composed_from() else {
            return;
        };
        // Nothing composed and nothing to show: some systems say so at any time.
        if s.is_empty()
            && self
                .text_edit
                .as_ref()
                .is_none_or(|e| e.composing.is_none())
        {
            return;
        }
        self.text_insert(s);
        let n = s.chars().count();
        if let Some(e) = &mut self.text_edit {
            let active = active.map(|r| r.start.min(n)..r.end.min(n));
            let at = from + active.as_ref().map_or(n, |r| r.end);
            (e.caret, e.anchor) = (at, at);
            e.composing = (n > 0).then_some(Composing {
                from,
                to: from + n,
                active,
            });
        }
    }

    /// An input method's finished text, in place of what it showed.
    pub fn text_composed(&mut self, s: &str) {
        let composing = self
            .text_edit
            .as_ref()
            .is_some_and(|e| e.composing.is_some());
        if (composing || !s.is_empty()) && self.text_composed_from().is_some() {
            self.text_insert(s);
        }
        if let Some(e) = &mut self.text_edit {
            e.composing = None;
        }
    }

    /// Selects what is being composed, if anything; where the selection begins.
    pub(super) fn text_composed_from(&mut self) -> Option<usize> {
        let e = self.text_edit.as_mut()?;
        if let Some(c) = &e.composing {
            (e.anchor, e.caret) = (c.from, c.to);
        }
        Some(e.caret.min(e.anchor))
    }

    /// `s` in place of the selected characters, the caret after it.
    pub(super) fn text_insert(&mut self, s: &str) {
        let (Some(t), Some((a, b))) = (self.edited_text().cloned(), self.text_range()) else {
            return;
        };
        let t = ide_command::text::replace(&t, a, b, s);
        self.text_preview(t);
        let at = a + s.chars().count();
        if let Some(e) = &mut self.text_edit {
            (e.caret, e.anchor) = (at, at);
        }
    }

    /// Takes characters `a..b` out, the caret and selection staying at theirs (an input
    /// method's correction).
    pub fn text_remove(&mut self, a: usize, b: usize) {
        if a >= b {
            return;
        }
        self.text_settle();
        let Some(t) = self.edited_text() else { return };
        let t = ide_command::text::replace(t, a, b, "");
        self.text_preview(t);
        if let Some(e) = &mut self.text_edit {
            for c in [&mut e.caret, &mut e.anchor] {
                *c = if *c >= b { *c - (b - a) } else { (*c).min(a) };
            }
        }
    }

    /// Backspace (`back`) or Delete: the selection, else one character.
    pub fn text_delete(&mut self, back: bool) {
        self.text_settle();
        let (Some(t), Some((a, b))) = (self.edited_text().cloned(), self.text_range()) else {
            return;
        };
        let n = ide_command::text::chars(&t).len();
        let (a, b) = match (a == b, back) {
            (false, _) => (a, b),
            (true, true) if a > 0 => (a - 1, a),
            (true, false) if b < n => (b, b + 1),
            _ => return,
        };
        let t = ide_command::text::replace(&t, a, b, "");
        self.text_preview(t);
        if let Some(e) = &mut self.text_edit {
            (e.caret, e.anchor) = (a, a);
        }
    }

    /// The typing so far (since editing began or the last step) as a History step, editing going
    /// on: "Text Change" as legacy 5.5 names it ("New Text" for a new field's first).
    /// A run of typing ends when the caret moves, and before Undo, Redo or another step.
    pub fn text_checkpoint(&mut self) {
        self.text_settle();
        // Out while this runs: `edit` checks for it.
        let Some(mut e) = self.text_edit.take() else {
            return;
        };
        let t = match ide_command::element(&self.doc, &e.path) {
            Some(PageElement::Text(t)) if !Arc::ptr_eq(&self.doc, &e.base) => Some(t.clone()),
            _ => None,
        };
        let step = t.and_then(|t| {
            let empty = ide_command::text::chars(&t).is_empty();
            let same =
                ide_command::element(&e.base, &e.path) == Some(&PageElement::Text(t.clone()));
            (!(e.new && empty) && !(!e.new && same)).then_some(t)
        });
        if let Some(t) = step {
            let base = Arc::clone(&e.base);
            let _ = self.mutate(|doc, _| {
                let now = std::mem::replace(doc, (*base).clone());
                ide_command::unstepped::keep(&base, &now, doc);
                Ok::<(), ()>(())
            });
            let frame = e.path.frame();
            let (label, cmd) = if e.new {
                let mut list = ide_command::frame_elements(&self.doc, &frame)
                    .unwrap_or_else(|| ide_model::List::new("elements"));
                list.items
                    .push(ide_model::Item::Typed(PageElement::Text(t)));
                (
                    "New Text",
                    Command::SetElements {
                        frame,
                        elements: Some(list),
                    },
                )
            } else {
                (
                    "Text Change",
                    Command::Replace {
                        path: e.path.clone(),
                        element: Box::new(PageElement::Text(t)),
                    },
                )
            };
            if self.edit(label, cmd).is_ok() {
                e.new = false;
            }
            e.base = Arc::clone(&self.doc);
        }
        self.text_edit = Some(e);
    }

    /// Moves the caret (with `extend`, the selection's end) to character `to`.
    pub fn text_caret(&mut self, to: usize, extend: bool) {
        self.text_checkpoint();
        let n = self
            .edited_text()
            .map_or(0, |t| ide_command::text::chars(t).len());
        if let Some(e) = &mut self.text_edit {
            e.caret = to.min(n);
            if !extend {
                e.anchor = e.caret;
            }
        }
    }

    /// Double-click while editing: selects the word (or the run of spaces or punctuation)
    /// at character `at`.
    pub fn text_select_word(&mut self, at: usize) {
        self.text_checkpoint();
        let Some(t) = self.edited_text() else { return };
        let cs: Vec<char> = ide_command::text::chars(t).iter().map(|c| c.0).collect();
        let (a, b) = word_at(&cs, at);
        if let Some(e) = &mut self.text_edit {
            (e.anchor, e.caret) = (a, b);
        }
    }

    /// The field whose handles the stage shows, and whether it is being edited: the edited
    /// one, else the one selected with the Selection tool (an ordinary one, not in a motion
    /// tween).
    pub fn sized_text(&self) -> Option<(ElementPath, &ide_model::Text, bool)> {
        if let Some(e) = &self.text_edit {
            return Some((e.path.clone(), self.edited_text()?, true));
        }
        let [er] = self.selection[..] else {
            return None;
        };
        if self.tool != Tool::Selection || self.playing || !self.parts.is_empty() {
            return None;
        }
        let path = self.path(er);
        let frame = self.current().frame;
        match ide_command::element(&self.doc, &path)? {
            PageElement::Text(t)
                if t.locked != Some(true)
                    && ide_command::motion::span_at(
                        &self.doc,
                        &path.timeline,
                        path.layer,
                        frame,
                    )
                    .is_none() =>
            {
                Some((path, t, false))
            }
            _ => None,
        }
    }

    /// Puts `t` in place of the field at `path`: part of the editing going on, else a History
    /// step (one for a whole drag).
    pub(super) fn text_put(&mut self, path: ElementPath, t: ide_model::Text) {
        if ide_command::element(&self.doc, &path) == Some(&PageElement::Text(t.clone())) {
            return;
        }
        let cmd = Command::Replace {
            path,
            element: Box::new(PageElement::Text(t)),
        };
        let _ = if self.text_edit.is_some() {
            self.mutate(|doc, _| ide_command::apply(doc, &cmd).map(|_| ()))
                .map_err(|e| e.to_string())
        } else {
            let keep = self.selection.clone();
            let r = self.edit("Text Change", cmd);
            self.selection = keep;
            r
        };
    }

    /// The field at `path`, `from` before the drag, with its handle dragged
    /// (`ide_command::text::resize`).
    pub fn text_drag_handle(
        &mut self,
        path: ElementPath,
        from: &ide_model::Text,
        handle: (i8, i8),
        by: (f64, f64),
    ) {
        let t = ide_command::text::resize(from, handle, by, |t| self.measure_text(t));
        self.text_put(path, t);
    }

    /// The edited field's bottom right handle dragged to make it this size.
    #[cfg(test)]
    pub fn text_set_size(&mut self, width: f64, height: Option<f64>) {
        let Some((path, t, _)) = self.sized_text() else {
            return;
        };
        let t = t.clone();
        let by = |now: Option<f64>, to: f64| to - now.unwrap_or(0.0);
        let by = (by(t.width, width), height.map_or(0.0, |h| by(t.height, h)));
        self.text_drag_handle(path, &t, (1, 1), by);
    }

    /// A double-click on a handle of the field at `path`: its width follows its text.
    pub fn text_extend(&mut self, path: ElementPath) {
        if let Some(PageElement::Text(t)) = ide_command::element(&self.doc, &path) {
            let t = ide_command::text::extend(t, |t| self.measure_text(t));
            self.text_put(path, t);
        }
    }

    /// The selected characters with their attributes.
    pub fn text_selected_styled(&self) -> Vec<(char, ide_model::element::TextAttrs)> {
        let (Some(t), Some((a, b))) = (self.edited_text(), self.text_range()) else {
            return Vec::new();
        };
        ide_command::text::chars(t)[a..b].to_vec()
    }

    /// Characters with their own attributes in place of the selection (text copied from a field,
    /// pasted formatted as legacy 5.5 pastes it).
    pub fn text_type_styled(&mut self, cs: &[(char, ide_model::element::TextAttrs)]) {
        self.text_settle();
        let (Some(t), Some((a, b))) = (self.edited_text().cloned(), self.text_range()) else {
            return;
        };
        let t = ide_command::text::replace_styled(&t, a, b, cs);
        self.text_preview(t);
        let at = a + cs.len();
        if let Some(e) = &mut self.text_edit {
            (e.caret, e.anchor) = (at, at);
        }
    }

    /// The selected characters' text.
    pub fn text_selected(&self) -> String {
        let (Some(t), Some((a, b))) = (self.edited_text(), self.text_range()) else {
            return String::new();
        };
        ide_command::text::chars(t)[a..b]
            .iter()
            .map(|c| if c.0 == '\r' { '\n' } else { c.0 })
            .collect()
    }

    /// Character attributes for the selected characters while editing (all of them when
    /// none are selected), else for the selected text fields; and for new text.
    pub fn text_attrs(&mut self, f: &dyn Fn(&mut ide_model::element::TextAttrs)) {
        f(&mut self.text_tool.attrs);
        if let (Some(t), Some((a, b))) = (self.edited_text().cloned(), self.text_range()) {
            let t = ide_command::text::set_attrs(&t, a, b, f);
            self.text_preview(t);
            return;
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let mut cmds = Vec::new();
        for p in paths {
            if let Some(PageElement::Text(t)) = ide_command::element(&self.doc, &p) {
                let mut t = ide_command::text::set_attrs(t, 0, 0, f);
                let m = self.measure_text(&t);
                ide_command::text::fit(&mut t, m);
                cmds.push(Command::Replace {
                    path: p,
                    element: Box::new(PageElement::Text(t)),
                });
            }
        }
        if !cmds.is_empty() {
            let _ = self.edit("Text Property", Command::Batch(cmds));
        }
    }

    /// Field settings (type, instance name, line type, …) for the field being edited or
    /// the selected text fields; and for new text.
    pub fn text_field(&mut self, field: &ide_command::text::Field) {
        let old = self.text_tool.field.clone();
        self.text_tool.field = field.clone();
        if let Some(t) = self.edited_text().cloned() {
            let mut t = t;
            field.apply(&mut t);
            self.text_preview(t);
            return;
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        // Properties shows the first field: only what changed goes onto the others, which
        // keep their names, variables and the rest.
        let before = paths
            .iter()
            .find_map(|p| match ide_command::element(&self.doc, p) {
                Some(PageElement::Text(t)) => Some(ide_command::text::Field::of(t)),
                _ => None,
            })
            .unwrap_or(old);
        let mut cmds = Vec::new();
        for p in paths {
            if let Some(PageElement::Text(t)) = ide_command::element(&self.doc, &p) {
                let mut t = t.clone();
                field
                    .changes_onto(&before, &ide_command::text::Field::of(&t))
                    .apply(&mut t);
                // Sized to the text again (a new orientation turns the box).
                let m = self.measure_text(&t);
                ide_command::text::fit(&mut t, m);
                cmds.push(Command::Replace {
                    path: p,
                    element: Box::new(PageElement::Text(t)),
                });
            }
        }
        if !cmds.is_empty() {
            // Only the anti-alias changed: legacy 5.5's "Font Rendering Method".
            let only_aa = ide_command::text::Field {
                render_mode: field.render_mode.clone(),
                custom_aa: field.custom_aa,
                ..before.clone()
            } == *field
                && before != *field;
            let label = if only_aa {
                "Font Rendering Method"
            } else {
                "Text Properties"
            };
            let _ = self.edit(label, Command::Batch(cmds));
        }
    }

    /// Whether Text ▸ Scrollable applies: the field being edited, or a selected field, is
    /// dynamic or input text.
    pub fn text_scrollable_fields(&self) -> bool {
        let editable = |t: &ide_model::Text| t.kind != "DOMStaticText";
        if let Some(t) = self.edited_text() {
            return editable(t);
        }
        self.selection.iter().any(|er| {
            matches!(ide_command::element(&self.doc, &self.path(*er)),
                Some(PageElement::Text(t)) if editable(t))
        })
    }

    /// Text ▸ Scrollable: turns scrolling on or off for the field being edited, else the
    /// selected dynamic and input fields (one History step). Static text can't scroll.
    pub fn text_scrollable(&mut self, on: bool) {
        if let Some(t) = self.edited_text().cloned() {
            let mut f = ide_command::text::Field::of(&t);
            f.scrollable = on;
            let mut t = t;
            f.apply(&mut t);
            self.text_preview(t);
            return;
        }
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let mut cmds = Vec::new();
        for p in paths {
            if let Some(PageElement::Text(t)) = ide_command::element(&self.doc, &p)
                && t.kind != "DOMStaticText"
                && (t.scrollable == Some(true)) != on
            {
                let mut t = t.clone();
                t.scrollable = on.then_some(true);
                cmds.push(Command::Replace {
                    path: p,
                    element: Box::new(PageElement::Text(t)),
                });
            }
        }
        if !cmds.is_empty() {
            let _ = self.edit("Scrollable", Command::Batch(cmds));
        }
    }

    /// Ends editing: the changes become one History step (an empty new field is dropped,
    /// an emptied one deleted); the field stays selected.
    pub fn text_end(&mut self) {
        let Some(e) = self.text_edit.take() else {
            return;
        };
        // Nothing typed (a field opened by Find and Replace's Live edit, say): the document
        // is the one editing began with, and stays unchanged.
        let emptied = matches!(ide_command::element(&self.doc, &e.path),
            Some(PageElement::Text(t)) if ide_command::text::chars(t).is_empty());
        if !e.new && Arc::ptr_eq(&self.doc, &e.base) && !emptied {
            return;
        }
        let Some(PageElement::Text(t)) = ide_command::element(&self.doc, &e.path).cloned() else {
            return;
        };
        let frame = e.path.frame();
        // (A group's member: its place among them.)
        let Some(&i) = e.path.element.last() else {
            return;
        };
        let empty = ide_command::text::chars(&t).is_empty();
        let unchanged =
            !e.new && ide_command::element(&e.base, &e.path) == Some(&PageElement::Text(t.clone()));
        // Back to the document as it was, then the change as one step.
        let base = Arc::clone(&e.base);
        let _ = self.mutate(|doc, _| {
            let now = std::mem::replace(doc, (*base).clone());
            ide_command::unstepped::keep(&base, &now, doc);
            Ok::<(), ()>(())
        });
        // (An existing field emptied goes, though the last step already emptied it.)
        if (unchanged && !(empty && !e.new)) || (empty && e.new) {
            return;
        }
        let mut list = ide_command::frame_elements(&self.doc, &frame)
            .unwrap_or_else(|| ide_model::List::new("elements"));
        let (label, cmd) = if empty {
            if i < list.items.len() {
                list.items.remove(i);
            }
            (
                "Delete",
                Command::SetElements {
                    frame,
                    elements: Some(list),
                },
            )
        } else if e.new {
            list.items
                .push(ide_model::Item::Typed(PageElement::Text(t)));
            (
                "New Text",
                Command::SetElements {
                    frame,
                    elements: Some(list),
                },
            )
        } else {
            (
                "Text Change",
                Command::Replace {
                    path: e.path.clone(),
                    element: Box::new(PageElement::Text(t)),
                },
            )
        };
        if self.edit(label, cmd).is_ok() && !empty {
            self.selection = vec![ElementRef {
                layer: e.path.layer,
                keyframe: e.path.keyframe,
                element: i,
            }];
        }
    }

    /// The Movie Explorer's Rename on a text field's row: its text becomes `text` (the first
    /// character's look kept), one History step.
    pub fn set_text_at(&mut self, path: &ElementPath, text: &str) -> Result<(), String> {
        let Some(ide_model::PageElement::Text(t)) = ide_command::element(&self.doc, path) else {
            return Err("Text in a group can't be changed here.".into());
        };
        let chars = ide_command::text::chars(t);
        // As the row shows it: lines run together.
        let shown: String = (chars.iter())
            .map(|c| if matches!(c.0, '\r' | '\n') { ' ' } else { c.0 })
            .collect();
        if shown == text {
            return Ok(());
        }
        let t = ide_command::text::replace(t, 0, chars.len(), text);
        self.edit(
            "Text",
            Command::Replace {
                path: path.clone(),
                element: Box::new(ide_model::PageElement::Text(t)),
            },
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }
}
