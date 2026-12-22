//! Parts of raw shapes: what the Selection and Free Transform tools do to them.

use super::*;

/// A selected part in brief: its frame, how many sides and strokes, whether a region.
pub type PartPrint = (ide_command::FramePath, usize, usize, bool);

/// Part `p` of map `old` found again in `new`, whose edges are the same pieces in another
/// order or direction (after a restyle).
/// A selected part of a frame's raw shape.
pub(super) type SelectedPart = (ide_command::FramePath, ide_geom::select::Part);

/// The selected parts of raw shapes as legacy 5.5 keeps them until they are deselected: lifted out
/// of their shapes (see `ide_command::lifted`).
#[derive(Debug, Clone)]
pub(super) struct Floating {
    /// Holds while the document's revision and the selected parts are these.
    pub(super) revision: u64,
    pub(super) parts: Vec<SelectedPart>,
    pub(super) lifted: Vec<ide_command::lifted::Lifted>,
    /// What transforms they have had so far (the Transform panel's fields) and their
    /// transformation point.
    pub(super) m: [f64; 6],
    pub(super) pivot: Option<(f64, f64)>,
}

/// `p` after `q` (both `a b c d tx ty`).
/// What a kept Free Transform box of several things belongs to: the selection, the
/// number of selected parts and the document revision.
pub(super) type ManyKey = (Vec<ElementRef>, usize, u64);

/// Free Transform's box round several selected things (the edited timeline's pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ManyBox {
    /// The box's own coordinates → the timeline's: a turn the drags gave it.
    pub m: [f64; 6],
    /// The box in its own coordinates.
    pub r: (f64, f64, f64, f64),
    /// The shared transformation point.
    pub pivot: (f64, f64),
}

impl Session {
    /// The selected part, if it is of `frame`'s merge shape.
    pub(super) fn part_on(&self, frame: &ide_command::FramePath) -> Option<ide_geom::select::Part> {
        self.parts
            .iter()
            .find(|(f, _)| f == frame)
            .map(|(_, p)| p.clone())
    }

    /// Whether stage point `p` is on the selected part (in a selected fill, or within
    /// `reach` of a selected stroke).
    pub fn part_contains(&self, p: (f64, f64), reach: f64) -> bool {
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        let q = (p.0 * k, p.1 * k);
        self.parts.iter().any(|(frame, part)| {
            let Some(map) = ide_command::merge_map(&self.doc, frame) else {
                return false;
            };
            let piece = ide_geom::select::piece(&map, part);
            let faces = piece.faces();
            ide_geom::ops::fill_at(&piece, &faces, q) != 0
                || ide_geom::select::pick(&piece, q, reach)
                    .is_some_and(|got| !got.strokes.is_empty())
        })
    }

    /// The selected part's bounds (the edited timeline's pixels, stroke widths left out),
    /// when one frame's part alone is selected: what Free Transform's box goes round.
    pub fn part_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let [(frame, part)] = &self.parts[..] else {
            return None;
        };
        if !self.selection.is_empty() {
            return None;
        }
        let map = ide_command::merge_map(&self.doc, frame)?;
        ide_geom::select::bounds(&ide_geom::select::piece(&map, part))
    }

    /// The selected parts of raw shapes together (pixels, strokes left out).
    pub fn parts_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        self.parts
            .iter()
            .filter_map(|(frame, part)| {
                let map = ide_command::merge_map(&self.doc, frame)?;
                ide_geom::select::bounds(&ide_geom::select::piece(&map, part))
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    /// Everything selected together, elements and parts (pixels, strokes left out, as
    /// JSFL's `getSelectionRect`): the Mixed inspector's POSITION AND SIZE.
    pub fn mixed_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let els = self.selection_bounds().map(|b| (b[0], b[1], b[2], b[3]));
        [els, self.parts_bounds()]
            .into_iter()
            .flatten()
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    /// Properties ▸ W / H on raw shape parts: scaled by `kx` × `ky` about `at` (their top left),
    /// one "Scale" step.
    pub fn scale_parts(&mut self, kx: f64, ky: f64, at: (f64, f64)) -> Result<(), String> {
        let (x, y) = at;
        self.transform_parts([kx, 0.0, 0.0, ky, x * (1.0 - kx), y * (1.0 - ky)], "Scale")
    }

    /// Properties ▸ W / H on several things (the Mixed inspector): scaled by `kx` × `ky`,
    /// their top left kept, one "Scale" step.
    pub fn scale_selection_from_top_left(&mut self, kx: f64, ky: f64) -> Result<(), String> {
        let Some(before) = self.mixed_bounds() else {
            return Ok(());
        };
        let steps = self.history.position();
        if !self.selection.is_empty() {
            self.transform_selection(ide_command::transform::Op::Scale(kx, ky))?;
        }
        if !self.parts.is_empty() {
            self.scale_parts(kx, ky, (before.0, before.1))?;
        }
        if let Some(after) = self.mixed_bounds() {
            self.move_selection(before.0 - after.0, before.1 - after.1);
        }
        match self.history.position() - steps {
            0 => {}
            1 => self.history.rename_last("Scale"),
            n => self.history.merge_last(n, "Scale"),
        }
        Ok(())
    }

    /// Free Transform on the selected part: cut out, transformed by `by` (the edited timeline's
    /// pixels), merged again and still selected.
    pub fn transform_parts(&mut self, by: [f64; 6], label: &str) -> Result<(), String> {
        let [a, b, c, d, tx, ty] = by;
        let twips = [a, b, c, d, tx * 20.0, ty * 20.0];
        self.warp_parts(label, None, Some(by), |piece| {
            ide_geom::ops::transform(piece, twips)
        })
    }

    /// The selected parts of raw shapes as they float: as the last step left them, or lifted
    /// out of their shapes now.
    pub(super) fn lift_parts(&self) -> Floating {
        if let Some(f) = self.floating_now() {
            return f.clone();
        }
        Floating {
            revision: self.revision,
            parts: self.parts.clone(),
            lifted: self
                .parts
                .iter()
                .filter_map(|(f, p)| ide_command::lifted::Lifted::cut(&self.doc, f, p))
                .collect(),
            m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            pivot: None,
        }
    }

    pub(super) fn floating_now(&self) -> Option<&Floating> {
        self.floating.as_ref().filter(|f| {
            !self.parts.is_empty() && f.revision == self.revision && f.parts == self.parts
        })
    }

    /// Copies of the selected parts, over them: what moves them next leaves the parts
    /// themselves where they are.
    pub(super) fn float_copies(&mut self) {
        let mut f = self.lift_parts();
        f.lifted = self
            .parts
            .iter()
            .filter_map(|(f, p)| ide_command::lifted::Lifted::copy(&self.doc, f, p))
            .collect();
        f.revision = self.revision;
        f.parts = self.parts.clone();
        self.floating = Some(f);
    }

    /// The floating parts merged into their frames' shapes, after the selected elements'
    /// change `elements`, as one step; they stay selected, and floating.
    pub(super) fn merge_floating(
        &mut self,
        label: &str,
        elements: Option<Command>,
        mut f: Floating,
    ) -> Result<(), String> {
        let mut work = (*self.doc).clone();
        let mut cmds = Vec::new();
        if let Some(c) = elements {
            ide_command::apply(&mut work, &c).map_err(|e| e.to_string())?;
            cmds.push(c);
        }
        for l in &f.lifted {
            let c = l.merge(&work).map_err(|e| e.to_string())?;
            ide_command::apply(&mut work, &c).map_err(|e| e.to_string())?;
            cmds.push(c);
        }
        let cmd = match cmds.len() {
            0 => return Ok(()),
            1 => cmds.remove(0),
            _ => Command::Batch(cmds),
        };
        self.edit(label, cmd)?;
        for l in &f.lifted {
            if let Some(p) = l.part(&self.doc) {
                self.parts.push((l.frame.clone(), p));
            }
        }
        f.revision = self.revision;
        f.parts = self.parts.clone();
        self.floating = Some(f);
        Ok(())
    }

    /// The transforms the selected parts of raw shapes have had while they floated: what the
    /// Transform panel shows for them.
    pub fn parts_matrix(&self) -> [f64; 6] {
        self.floating_now()
            .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |f| f.m)
    }

    /// The point raw shapes selected alone turn and scale about: their middle, or where
    /// transforms have taken it since.
    pub(super) fn parts_pivot(&self) -> Option<(f64, f64)> {
        self.floating_now().and_then(|f| f.pivot).or_else(|| {
            let b = self.parts_bounds()?;
            Some(((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0))
        })
    }

    /// `by` on a selection with parts of raw shapes in it, elements and all.
    pub(super) fn transform_mixed(&mut self, by: [f64; 6], label: &str) -> Result<(), String> {
        if self.selection.is_empty() {
            self.transform_parts(by, label)
        } else {
            self.transform_many(by, by[1] != 0.0 || by[2] != 0.0, label)
        }
    }

    /// Free Transform's box when several things are selected (elements, or elements and parts of
    /// shapes): round all of them, square to the stage, its shared transformation point in the
    /// middle; after a drag it keeps the turn (and the point) while the selection lasts. `None` for
    /// one element or parts alone.
    pub fn many_box(&self) -> Option<ManyBox> {
        if self.selection.is_empty() || self.selection.len() + self.parts.len() < 2 {
            return None;
        }
        let key = self.many_key();
        if let Some((k, b)) = &self.ft_many
            && *k == key
        {
            return Some(*b);
        }
        let parts = self.parts.iter().filter_map(|(frame, part)| {
            let map = ide_command::merge_map(&self.doc, frame)?;
            ide_geom::select::bounds(&ide_geom::select::piece(&map, part))
        });
        let r = self
            .selection
            .iter()
            .filter_map(|&er| self.element_bounds(er))
            .chain(parts)
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
        Some(ManyBox {
            m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            r,
            pivot: ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0),
        })
    }

    /// The selection's transformation point (the edited timeline's pixels): one element's own,
    /// else the shared one of several things (Free Transform's circle).
    pub fn selection_pivot(&self) -> Option<(f64, f64)> {
        if self.selection.is_empty() {
            return self.parts_pivot();
        }
        if let [er] = self.selection[..]
            && self.parts.is_empty()
        {
            return ide_command::transform::transformation_point_at(
                &self.doc,
                &self.path(er),
                self.edit_at(),
            );
        }
        self.many_box().map(|b| b.pivot)
    }

    /// Forgets the kept box once nothing is selected: the next selection gets a fresh one.
    pub fn forget_many_box(&mut self) {
        if self.selection.is_empty() {
            self.ft_many = None;
        }
    }

    pub(super) fn many_key(&self) -> ManyKey {
        (self.selection.clone(), self.parts.len(), self.revision)
    }

    /// Moves the shared transformation point of several selected things (the edited timeline's
    /// pixels). Legacy 5.5 makes this an Undo step ("Set Transformation Point"); here it is kept
    /// with the selection, as the selection itself is.
    pub fn set_many_pivot(&mut self, at: (f64, f64)) {
        if let Some(mut b) = self.many_box() {
            b.pivot = at;
            self.ft_many = Some((self.many_key(), b));
        }
    }

    /// Free Transform on several selected things: every element and every selected part transformed
    /// by `by` (the edited timeline's pixels) as one History step; an element in a motion tween
    /// keyed at this frame (`rotate`: the drag turned them). The box turns with them.
    pub fn transform_many(
        &mut self,
        by: [f64; 6],
        rotate: bool,
        label: &str,
    ) -> Result<(), String> {
        let Some(b) = self.many_box() else {
            return Ok(());
        };
        let frame = self.edit_at();
        let mut cmds = Vec::new();
        let mut tweened = false;
        for &er in &self.selection {
            let path = self.path(er);
            if ide_command::motion::span_of(&self.doc, &path, frame).is_some() {
                tweened = true;
            } else if let Some(tp) = ide_command::transform::free_transform_point(&self.doc, &path)
            {
                cmds.push(tp);
            }
            cmds.push(Command::Transform { path, by });
        }
        if tweened {
            let c = ide_command::motion::in_turn(&self.doc, cmds, |d, c| match c {
                Command::Transform { path, by } => {
                    ide_command::motion::transform_by_in_span(d, path, frame, *by, rotate)
                }
                _ => None,
            });
            cmds = vec![c.map_err(|e| e.to_string())?];
        }
        let [a, bb, c, d, tx, ty] = by;
        let twips = [a, bb, c, d, tx * 20.0, ty * 20.0];
        self.warp_parts(label, Some(Command::Batch(cmds)), Some(by), |piece| {
            ide_geom::ops::transform(piece, twips)
        })?;
        let turned = ManyBox {
            m: compose(by, b.m),
            r: b.r,
            pivot: apply(by, b.pivot),
        };
        self.ft_many = Some((self.many_key(), turned));
        Ok(())
    }

    /// Free Transform ▸ Distort on the selected parts: the corners of their bounds to `corners`
    /// (the edited timeline's pixels: top left, top right, bottom right, bottom left), cut out,
    /// distorted and merged again.
    pub fn distort_parts(&mut self, corners: [(f64, f64); 4]) -> Result<(), String> {
        let src = self.part_bounds().ok_or("Nothing is selected.")?;
        if src.2 <= src.0 || src.3 <= src.1 {
            return Err("The selection has no area to distort.".into());
        }
        // A distortion that folds the box over leaves the part as it was.
        self.warp_parts("Distort", None, None, |piece| {
            ide_geom::ops::distort(piece, src, corners).unwrap_or_else(|| piece.clone())
        })
    }

    /// Free Transform ▸ Envelope on a selected part of `frame`'s shape: `map` (the shape as it was
    /// when the envelope was put on) with `part` cut out, warped by `env` over its box `b`, and
    /// merged again; the result stays selected.
    pub fn envelope_part(
        &mut self,
        frame: &ide_command::FramePath,
        map: &ide_geom::Map,
        part: &ide_geom::select::Part,
        b: (f64, f64, f64, f64),
        env: &ide_geom::ops::Envelope,
    ) -> Result<(), String> {
        let warped = ide_geom::ops::envelope(&ide_geom::select::piece(map, part), b, env);
        let result = ide_geom::select::warp_part(map, part, |_| warped.clone());
        let Some(cmd) = ide_command::edit_merge(&self.doc, frame, |_, _| Some(result))
            .map_err(|e| e.to_string())?
        else {
            return Ok(());
        };
        self.edit("Envelope", cmd)?;
        self.parts.retain(|(f, _)| f != frame);
        if let Some(m) = ide_command::merge_map(&self.doc, frame)
            && let Some(p) = ide_geom::select::reselect(&m, &warped)
        {
            self.parts.push((frame.clone(), p));
        }
        Ok(())
    }

    /// The selected parts changed by `warp` (`by`: the matrix it is, if it is one), merged
    /// again and still selected, as one step called `label`.
    pub(super) fn warp_parts(
        &mut self,
        label: &str,
        elements: Option<Command>,
        by: Option<[f64; 6]>,
        warp: impl Fn(&ide_geom::Map) -> ide_geom::Map,
    ) -> Result<(), String> {
        let pivot = self.parts_pivot();
        let mut f = self.lift_parts();
        for l in &mut f.lifted {
            l.warp(&warp);
        }
        f.m = by.map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |by| compose(by, f.m));
        f.pivot = by.and_then(|by| Some(apply(by, pivot?)));
        self.merge_floating(label, elements, f)
    }

    /// The command for the selected elements' change `elements` (if any) followed by each
    /// selected part's `part` edit of its merge shape, as one batch. Each edit is worked
    /// out after those before it (a deletion moves a shape in its frame's list).
    pub(super) fn with_part(
        &self,
        elements: Option<Command>,
        part: impl Fn(&ide_geom::Map, &ide_geom::select::Part) -> ide_geom::Map,
    ) -> Result<Option<Command>, String> {
        if self.parts.is_empty() {
            return Ok(elements);
        }
        let mut cmds = Vec::new();
        let mut d: Option<Document> = None;
        let mut step = |c: Command, d: &mut Option<Document>| -> Result<(), String> {
            let doc = d.get_or_insert_with(|| (*self.doc).clone());
            ide_command::apply(doc, &c).map_err(|e| e.to_string())?;
            cmds.push(c);
            Ok(())
        };
        if let Some(c) = elements {
            step(c, &mut d)?;
        }
        for (frame, p) in &self.parts {
            let doc = d.as_ref().unwrap_or(&self.doc);
            let merge = ide_command::edit_merge(doc, frame, |m, _| Some(part(m, p)))
                .map_err(|e| e.to_string())?;
            if let Some(c) = merge {
                step(c, &mut d)?;
            }
        }
        Ok(match cmds.len() {
            0 => None,
            1 => cmds.pop(),
            _ => Some(Command::Batch(cmds)),
        })
    }
}
