//! Where editing happens: symbols, groups and drawing objects entered and left, sources.

use super::*;

/// The group a level of the editing path edits: its layer and keyframe, and its indices
/// from the keyframe's list (outermost first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupLevel {
    pub layer: usize,
    pub keyframe: usize,
    pub path: Vec<usize>,
    /// A drawing object opened for editing (see [`ide_command::drawing_edit`]).
    pub drawing: Option<DrawingLevel>,
}

/// A drawing object being edited, held as a group while it is: how many undo steps there
/// were before it was opened (leaving makes the steps since one), and whether it was a
/// primitive (which stays a drawing object even when left unchanged).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawingLevel {
    pub steps: usize,
    pub primitive: bool,
}

/// A way of leaving editing levels, to go on with after a warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// Out of the groups being edited ([`Session::exit_group`]).
    Group,
    /// Back to this level ([`Session::exit_to`]).
    To(usize),
    /// To this scene ([`Session::go_to_scene`]).
    Scene(usize),
}

impl Session {
    /// Nothing of a raw shape is selected any more: not a part, nor a point of it.
    pub(super) fn drop_parts(&mut self) {
        self.parts.clear();
        self.subsel = None;
        self.subsel_more.clear();
    }

    /// Edit Symbol: enters a symbol's timeline (if it has one).
    pub fn edit_symbol(&mut self, name: &str) {
        self.selection.clear();
        self.drop_parts();
        if self
            .renderer
            .symbol(name)
            .and_then(|s| s.timeline())
            .is_none()
        {
            return;
        }
        self.path.push(Editing {
            timeline: TimelineRef::Symbol(name.to_owned()),
            frame: 0,
            place: None,
            group: None,
        });
        self.sync_history();
        self.playing = false;
        self.recentre = true;
        self.selected_layer = None;
    }

    /// Edit in Place (double-click an instance): enters the symbol of the instance `er` of
    /// the current frame, drawn where the instance is with the rest of the frame dimmed.
    /// False if `er` is not an instance of a symbol with a timeline.
    pub fn edit_in_place(&mut self, er: ElementRef) -> bool {
        let Some(ide_model::PageElement::SymbolInstance(i)) =
            ide_command::element(&self.doc, &self.path(er))
        else {
            return false;
        };
        let Some(name) = i.library_item_name.clone() else {
            return false;
        };
        if self
            .renderer
            .symbol(&name)
            .and_then(|s| s.timeline())
            .is_none()
        {
            return false;
        }
        let m = ide_command::element_matrix(&ide_model::PageElement::SymbolInstance(i.clone()))
            .unwrap_or(ide_render::IDENTITY);
        // A graphic shows its first frame.
        let frame = if i.symbol_type.as_deref() == Some("graphic") {
            i.first_frame.unwrap_or(0)
        } else {
            0
        };
        // A symbol with 9-slice guides can't be edited in place: it opens on its own (legacy 3
        // help, "Edit movie clip symbols with 9-slice scaling").
        let place = ide_command::library::scale_grid(&self.doc, &name)
            .is_none()
            .then_some(m);
        self.selection.clear();
        self.parts.clear();
        self.path.push(Editing {
            timeline: TimelineRef::Symbol(name),
            frame,
            place,
            group: None,
        });
        self.playing = false;
        self.selected_layer = None;
        true
    }

    /// Group-editing mode (double-click a group, Edit ▸ Edit Selected): the group `er` becomes a
    /// level of the editing path, on the same timeline and frame, its members what is selected and
    /// drawn on, the rest of the stage dimmed. Its layer becomes current. False if `er` isn't a
    /// group.
    pub fn enter_group(&mut self, er: ElementRef) -> bool {
        let p = self.path(er);
        if !matches!(
            ide_command::element(&self.doc, &p),
            Some(ide_model::PageElement::Group(_))
        ) {
            return false;
        }
        let here = self.current();
        let level = Editing {
            timeline: here.timeline.clone(),
            frame: here.frame,
            place: None,
            group: Some(GroupLevel {
                layer: p.layer,
                keyframe: p.keyframe,
                path: p.element,
                drawing: None,
            }),
        };
        self.selection.clear();
        self.parts.clear();
        self.subsel = None;
        self.selected_layer = Some(level.group.as_ref().map_or(0, |g| g.layer));
        self.path.push(level);
        self.playing = false;
        self.sync_group_edit();
        true
    }

    /// Double-click on a drawing object (element `er` of the level edited) opens it for editing as
    /// legacy 5.5 does: the "Double Click" step makes it a group of its shape, entered as a group
    /// is. A primitive asks first (warning "converting object to drawing object"). False if `er` is
    /// neither.
    pub fn enter_drawing(&mut self, er: ElementRef) -> bool {
        match ide_command::element(&self.doc, &self.path(er)) {
            Some(PageElement::Shape(s)) if s.is_drawing_object == Some(true) => {
                self.open_drawing(er).is_ok()
            }
            Some(PageElement::Primitive(_)) => {
                self.warning = Some(crate::warnings::Pending::new(
                    crate::prefs::WARN_TO_DRAWING_OBJECT,
                    crate::warnings::Then::EditPrimitive(er),
                ));
                true
            }
            _ => false,
        }
    }

    /// Opens the drawing object or primitive `er` for editing (see [`Self::enter_drawing`]).
    pub fn open_drawing(&mut self, er: ElementRef) -> Result<(), String> {
        let p = self.path(er);
        let primitive = matches!(
            ide_command::element(&self.doc, &p),
            Some(PageElement::Primitive(_))
        );
        let steps = self.history.position();
        let c = ide_command::drawing_edit::open(
            &self.doc,
            &p.frame(),
            p.element.last().copied().unwrap_or(0),
        )
        .map_err(|e| e.to_string())?;
        self.edit("Double Click", c)?;
        if !self.enter_group(er) {
            return Err("not a group".into());
        }
        if let Some(g) = self.path.last_mut().and_then(|e| e.group.as_mut()) {
            g.drawing = Some(DrawingLevel { steps, primitive });
        }
        Ok(())
    }

    /// Before leaving the editing levels above `depth`: each drawing object among them
    /// closes back into a drawing object of what was drawn in it, the steps since it was
    /// opened made one (none when it was left as it was). One holding more than shapes asks
    /// first (warning "converting from drawing object to group"; OK goes on with `leave`):
    /// false then, nothing left.
    pub fn close_drawings(&mut self, depth: usize, leave: Leave) -> bool {
        for k in (depth + 1..self.path.len()).rev() {
            let Some(g) = self.path[k].group.clone() else {
                continue;
            };
            let Some(d) = g.drawing else { continue };
            let Some((&index, outer)) = g.path.split_last() else {
                continue;
            };
            let frame = ide_command::FramePath {
                timeline: self.path[k].timeline.clone(),
                layer: g.layer,
                keyframe: g.keyframe,
                group: outer.to_vec(),
            };
            if !ide_command::drawing_edit::closes(&self.doc, &frame, index) {
                self.warning = Some(crate::warnings::Pending::new(
                    crate::prefs::WARN_DRAWING_TO_GROUP,
                    crate::warnings::Then::KeepGroup { level: k, leave },
                ));
                return false;
            }
            let done = self.history.position();
            if done == d.steps + 1 && !d.primitive {
                // Left as it was: no step.
                let _ = self.mutate(|doc, h| if h.take_back(doc) { Ok(()) } else { Err(()) });
            } else if let Ok(c) = ide_command::drawing_edit::close(&self.doc, &frame, index) {
                let label = if done <= d.steps + 1 {
                    "Double Click".to_owned()
                } else {
                    self.history
                        .done()
                        .last()
                        .map_or_else(String::new, |s| s.label.clone())
                };
                if self.edit(&label, c).is_ok() {
                    let n = self.history.position().saturating_sub(d.steps);
                    self.history.merge_last(n, label);
                }
            }
            if let Some(g) = self.path.get_mut(k).and_then(|e| e.group.as_mut()) {
                g.drawing = None;
            }
        }
        true
    }

    /// Warning "converting from drawing object to group", OK: the drawing object edited at
    /// `level` stays the group it is held as, the steps since it was opened made one "Exit
    /// Edit Mode" step.
    pub fn keep_group(&mut self, level: usize) {
        if let Some(g) = self.path.get_mut(level).and_then(|e| e.group.as_mut())
            && let Some(d) = g.drawing.take()
        {
            let n = self.history.position().saturating_sub(d.steps);
            self.history.merge_last(n, "Exit Edit Mode");
            if n == 1 {
                self.history.rename_last("Exit Edit Mode");
            }
        }
    }

    /// The document as it is saved: drawing objects open for editing (held as groups) closed
    /// back into drawing objects where they hold only shapes.
    pub fn saved_doc(&self) -> Arc<Document> {
        let mut doc = Arc::clone(&self.doc);
        // Bindings of components deleted since.
        if (doc.scenes()).any(|t| t.href_data_bindings_file.is_some()) {
            ide_command::databinding::drop_dead_bindings(Arc::make_mut(&mut doc));
        }
        for e in self.path.iter().rev() {
            let Some(g) = &e.group else { continue };
            if g.drawing.is_none() {
                continue;
            }
            let Some((&index, outer)) = g.path.split_last() else {
                continue;
            };
            let frame = ide_command::FramePath {
                timeline: e.timeline.clone(),
                layer: g.layer,
                keyframe: g.keyframe,
                group: outer.to_vec(),
            };
            if let Ok(c) = ide_command::drawing_edit::close(&doc, &frame, index) {
                let _ = ide_command::apply(Arc::make_mut(&mut doc), &c);
            }
        }
        doc
    }

    /// Takes back the History steps after the first `steps` (undone, nothing left to redo).
    pub fn take_back_to(&mut self, steps: usize) {
        while self.history.position() > steps {
            if self
                .mutate(|doc, h| if h.take_back(doc) { Ok(()) } else { Err(()) })
                .is_err()
            {
                break;
            }
        }
        self.selection.clear();
    }

    /// An authortime sharing source as written (`sourceFlashFilepath`): a path, absolute or
    /// relative to this document's folder (`./src.fla`).
    pub fn source_path(&self, file: &str) -> std::path::PathBuf {
        let p = std::path::Path::new(file);
        match self.file.as_ref().and_then(|f| f.parent()) {
            Some(dir) if p.is_relative() => dir.join(p),
            _ => p.to_path_buf(),
        }
    }

    /// A source as Symbol Properties and Library ▸ Update show it: `./src.fla` for one in this
    /// document's folder, else as written.
    pub fn source_shown(&self, file: &str) -> String {
        let p = self.source_path(file);
        match (self.file.as_ref().and_then(|f| f.parent()), p.parent()) {
            (Some(a), Some(b)) if a == b => format!(
                "./{}",
                p.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            ),
            _ => file.to_owned(),
        }
    }

    /// The source document `file` names, read.
    pub fn load_source(&self, file: &str) -> Result<Document, String> {
        let p = self.source_path(file);
        load_path(&p)
    }

    /// Library ▸ Update… on a symbol shared at authortime: its source's contents again when
    /// the source is newer (one "Update" step). Whether it changed.
    pub fn update_symbol_source(&mut self, name: &str) -> Result<bool, String> {
        let link = ide_command::library::source_link(&self.doc, name)
            .ok_or_else(|| format!("{name} has no source"))?;
        let src = self.load_source(&link.file)?;
        match ide_command::library::update_from_source(&self.doc, name, &src, now()) {
            Some(c) => {
                self.document_edit("Update", c.map_err(|e| e.to_string())?)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Symbols shared at authortime with Update automatically on: each brought up to date with its
    /// source (as legacy 5.5 does when the document opens or comes back to the front). How many
    /// changed; sources that can't be read are left.
    pub fn auto_update_sources(&mut self) -> usize {
        let names: Vec<String> = self
            .doc
            .symbols
            .values()
            .filter(|f| f.item.source_auto_update == Some(true))
            .filter_map(|f| f.item.name.clone())
            .collect();
        names
            .iter()
            .filter(|n| self.update_symbol_source(n).unwrap_or(false))
            .count()
    }

    /// Leaves editing levels as `leave` says.
    pub fn leave(&mut self, leave: Leave) {
        match leave {
            Leave::Group => {
                self.exit_group();
            }
            Leave::To(d) => self.exit_to(d),
            Leave::Scene(i) => self.go_to_scene(i),
        }
    }

    /// Hands the group being edited (if any) to the renderer, which is rebuilt after each
    /// edit; leaves group levels whose group is gone (an undo, say), and symbols that are gone
    /// from the library.
    pub fn sync_group_edit(&mut self) {
        self.sync_history();
        let gone = |e: &Editing| {
            matches!(e.timeline, TimelineRef::Symbol(_)) && self.doc.timeline(&e.timeline).is_none()
        };
        if let Some(k) = self.path.iter().skip(1).position(gone) {
            self.path.truncate(k + 1);
            self.selection.clear();
            self.parts.clear();
            self.selected_layer = None;
            self.recentre = true;
        }
        while let Some(g) = self.current().group.clone() {
            let frame = ide_command::FramePath {
                timeline: self.current().timeline.clone(),
                layer: g.layer,
                keyframe: g.keyframe,
                group: g.path.clone(),
            };
            if ide_command::list_ref(&self.doc, &frame).is_some() {
                break;
            }
            self.path.pop();
            self.selection.clear();
            self.parts.clear();
        }
        self.renderer.group_edit = self
            .current()
            .group
            .as_ref()
            .map(|g| ide_render::GroupEdit {
                timeline: self.current().timeline.clone(),
                layer: g.layer,
                keyframe: g.keyframe,
                group: g.path.clone(),
            });
    }

    /// Before a change to the timeline's layers or frames: out of any group being edited, whose
    /// place is by layer and keyframe, a drawing object closed (else its frames would hold the
    /// group it is open as). False when that asks first; nothing is to be done then.
    pub fn leave_group_first(&mut self) -> bool {
        if self.current().group.is_some() {
            self.exit_group();
        }
        self.current().group.is_none()
    }

    /// Leaves group-editing mode (any groups entered last), the group then selected, as legacy 5.5
    /// leaves it. False when not editing a group.
    pub fn exit_group(&mut self) -> bool {
        let n = self
            .path
            .iter()
            .rev()
            .take_while(|e| e.group.is_some())
            .count();
        if n == 0 {
            return false;
        }
        let depth = self.path.len() - 1 - n;
        let Some(g) = self.path[depth + 1].group.clone() else {
            return false;
        };
        if !self.close_drawings(depth, Leave::Group) {
            return true;
        }
        self.path.truncate(depth + 1);
        self.parts.clear();
        self.subsel = None;
        self.sync_group_edit();
        // The outermost group left, as an element of the level now edited.
        let inner = self.current().group.as_ref().map_or(0, |p| p.path.len());
        self.selection = g.path.get(inner).map_or_else(Vec::new, |&element| {
            vec![ElementRef {
                layer: g.layer,
                keyframe: g.keyframe,
                element,
            }]
        });
        true
    }

    /// While editing in place: the editing path's index of the timeline shown dimmed
    /// underneath (the last one entered on its own), and the edited timeline's matrix in
    /// its coordinates.
    pub fn in_place(&self) -> Option<(usize, [f64; 6])> {
        let mut m = ide_render::IDENTITY;
        let mut depth = self.path.len() - 1;
        // Groups being edited are on their parent's timeline.
        while depth > 0 && self.path[depth].group.is_some() {
            depth -= 1;
        }
        let mut any = false;
        while let Some(p) = self.path[depth].place {
            m = compose(p, m);
            any = true;
            if depth == 0 {
                break;
            }
            depth -= 1;
        }
        any.then_some((depth, m))
    }

    /// The edited timeline's matrix on the view (identity unless editing in place).
    pub fn place(&self) -> [f64; 6] {
        self.in_place().map_or(ide_render::IDENTITY, |(_, m)| m)
    }

    /// Screen pixels (at 1 point per pixel) per pixel of the edited timeline: the zoom
    /// times the in-place scale, for pick distances.
    pub fn local_zoom(&self) -> f64 {
        let [a, b, c, d, _, _] = self.place();
        self.zoom * (a * d - b * c).abs().sqrt().max(1e-9)
    }

    /// A drag of (`dx`, `dy`) screen points in the edited timeline's pixels.
    pub fn local_delta(&self, dx: f32, dy: f32) -> (f64, f64) {
        let [a, b, c, d, _, _] = invert(self.place());
        let (x, y) = (f64::from(dx) / self.zoom, f64::from(dy) / self.zoom);
        (a * x + c * y, b * x + d * y)
    }

    /// Goes back to the `depth`-th timeline of the editing path.
    pub fn exit_to(&mut self, depth: usize) {
        if !self.close_drawings(depth, Leave::To(depth)) {
            return;
        }
        if depth + 1 < self.path.len() {
            self.selection.clear();
            // Leaving in-place editing (or a group) keeps the view where it is.
            let keep = self.path[depth + 1..]
                .iter()
                .all(|e| e.place.is_some() || e.group.is_some());
            self.path.truncate(depth + 1);
            self.playing = false;
            self.recentre = !keep;
            self.selected_layer = None;
            self.parts.clear();
            self.sync_group_edit();
        }
    }

    /// The label shown for a timeline in the edit bar.
    pub fn label(&self, t: &TimelineRef) -> String {
        match t {
            TimelineRef::Scene(i) => self
                .scene_names()
                .get(*i)
                .cloned()
                .unwrap_or_else(|| "Scene".into()),
            TimelineRef::Symbol(n) => n.rsplit('/').next().unwrap_or(n).to_owned(),
        }
    }
}
