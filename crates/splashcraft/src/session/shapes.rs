//! Drawing and changing shapes: the drawing tools, paint, shape hints, Modify's commands.

use super::*;

/// The Brush Size pop-up's sizes (screen pixels; the smallest measured nearer 1.75).
pub const BRUSH_SIZES: [f64; 8] = [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0];

/// The Eraser Shape pop-up's sizes (screen pixels), round and square alike.
pub const ERASER_SIZES: [f64; 5] = [4.0, 8.0, 12.0, 14.0, 16.0];

/// [`Session::bitmap_fill_at`]'s cache.
#[derive(Debug)]
pub(super) struct WandHover {
    pub(super) revision: u64,
    pub(super) frame: ide_command::FramePath,
    pub(super) map: ide_geom::Map,
    pub(super) faces: ide_geom::map::Faces,
    pub(super) fills: Vec<u32>,
}

impl Session {
    /// Why nothing can be drawn at the playhead, when the current layer is an armature's or has a
    /// motion tween there: legacy 5.5's alert.
    pub fn no_drawing(&self) -> Option<String> {
        if let Some(name) = self.armature_layer() {
            return Some(format!(
                "The current layer '{name}' is an inverse kinematics pose layer, which does \
                 not support drawing."
            ));
        }
        ide_command::motion::no_drawing(&self.doc, &self.draw_frame()?)
    }

    /// The drawing frame for what can't go into a motion tween's span (a drawing, an import).
    pub(super) fn plain_frame(&self, none: &str) -> Result<ide_command::FramePath, String> {
        let f = self.draw_frame().ok_or(none)?;
        match ide_command::motion::no_drawing(&self.doc, &f) {
            Some(why) => Err(why),
            None => Ok(f),
        }
    }

    /// The shape tween whose hints the current layer and frame show (its start keyframe, or
    /// its end keyframe: `At::end`).
    pub fn hints_at(&self) -> Option<ide_command::shape_hints::At> {
        let li = self.selected_layer.unwrap_or(0);
        ide_command::shape_hints::at(
            &self.doc,
            &self.current().timeline,
            li,
            self.current().frame,
        )
    }

    /// The shape hints shown here: key, point (stage pixels, this timeline's), and whether it lies
    /// on its keyframe's outline (legacy 5.5 draws a placed hint yellow on the start keyframe and
    /// green on the end one, else red).
    pub fn shape_hint_marks(&self) -> Vec<(u32, (f64, f64), bool)> {
        let Some(at) = self.hints_at() else {
            return Vec::new();
        };
        let tl = &self.current().timeline;
        let frames: Vec<ide_model::Frame> = self
            .doc
            .timeline(tl)
            .and_then(|t| t.layers.as_ref()?.iter().nth(at.layer).cloned())
            .and_then(|l| l.frames.map(|f| f.iter().cloned().collect()))
            .unwrap_or_default();
        let Some(on) = frames.get(at.keyframe + usize::from(at.end)) else {
            return Vec::new();
        };
        ide_command::shape_hints::hints(&self.doc, tl, at)
            .into_iter()
            .map(|h| {
                let p = if at.end { h.end } else { h.start };
                let placed = ide_command::shape_hints::on_outline(on, p, 20.0);
                (h.key, (p.0 as f64 / 20.0, p.1 as f64 / 20.0), placed)
            })
            .collect()
    }

    /// Where a dragged hint snaps: its keyframe shape's nearest vertex within `reach` (stage
    /// pixels).
    pub fn shape_hint_snap(&self, q: (f64, f64), reach: f64) -> Option<(f64, f64)> {
        let at = self.hints_at()?;
        let t = self.doc.timeline(&self.current().timeline)?;
        let l = t.layers.as_ref()?.iter().nth(at.layer)?;
        let f = l
            .frames
            .as_ref()?
            .iter()
            .nth(at.keyframe + usize::from(at.end))?;
        let tw = ((q.0 * 20.0).round() as i64, (q.1 * 20.0).round() as i64);
        ide_command::shape_hints::snap(f, tw, reach * 20.0)
            .map(|v| (v.0 as f64 / 20.0, v.1 as f64 / 20.0))
    }

    /// Modify ▸ Shape ▸ Add Shape Hint (on a shape tween's start keyframe); shows the hints.
    pub fn add_shape_hint(&mut self) -> Result<(), String> {
        let at = self
            .hints_at()
            .filter(|a| !a.end)
            .ok_or("Add Shape Hint works on the first keyframe of a shape tween.")?;
        let c = ide_command::shape_hints::add(&self.doc, &self.current().timeline, at)
            .map_err(|e| e.to_string())?;
        self.show_hints = true;
        self.edit("Add Shape Hint", c)
    }

    /// Modify ▸ Shape ▸ Remove All Hints.
    pub fn remove_all_hints(&mut self) -> Result<(), String> {
        let at = self.hints_at().ok_or("No shape tween here.")?;
        let c = ide_command::shape_hints::remove_all(&self.doc, &self.current().timeline, at)
            .map_err(|e| e.to_string())?;
        self.edit("Remove All Hints", c)
    }

    /// The hint menu's Remove Hint.
    pub fn remove_shape_hint(&mut self, key: u32) -> Result<(), String> {
        let at = self.hints_at().ok_or("No shape tween here.")?;
        let c = ide_command::shape_hints::remove(&self.doc, &self.current().timeline, at, key)
            .map_err(|e| e.to_string())?;
        self.edit("Remove Hint", c)
    }

    /// A hint dragged to `to` (stage pixels) on its keyframe.
    pub fn move_shape_hint(&mut self, key: u32, to: (f64, f64)) -> Result<(), String> {
        let at = self.hints_at().ok_or("No shape tween here.")?;
        let tw = ((to.0 * 20.0).round() as i64, (to.1 * 20.0).round() as i64);
        let c = ide_command::shape_hints::move_hint(
            &self.doc,
            &self.current().timeline,
            at,
            key,
            at.end,
            tw,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Move Hint", c)
    }

    pub fn draw_frame(&self) -> Option<ide_command::FramePath> {
        // Inside a group: into its members.
        if let Some(g) = &self.current().group {
            return Some(ide_command::FramePath {
                timeline: self.current().timeline.clone(),
                layer: g.layer,
                keyframe: g.keyframe,
                group: g.path.clone(),
            });
        }
        let tl = self.timeline()?;
        let li = self.selected_layer.unwrap_or(0);
        let layer = tl.layers.as_ref()?.iter().nth(li)?;
        // An armature's layer holds its instances only (legacy 5.5 refuses drawing there).
        if layer.locked == Some(true)
            || matches!(layer.layer_type.as_deref(), Some("folder"))
            || ide_command::ik::is_armature(layer)
        {
            return None;
        }
        let frame = self.current().frame;
        let k = layer.frames.as_ref()?.iter().position(|f| {
            let i = f.index.unwrap_or(0);
            i <= frame && frame < i + f.duration()
        })?;
        Some(ide_command::FramePath {
            timeline: self.current().timeline.clone(),
            layer: li,
            keyframe: k,
            group: Vec::new(),
        })
    }

    /// Draws `shape` (fill 1 / stroke 1 standing for the toolbar's) on the drawing frame
    /// as one step: merged into the frame's shape, or as a drawing object of its own in
    /// Object Drawing mode.
    pub fn draw_shape(&mut self, label: &str, shape: &ide_geom::Map) -> Result<(), String> {
        let frame = self.plain_frame("nothing to draw on here")?;
        let draw = if self.object_drawing {
            ide_command::draw_object
        } else {
            ide_command::draw_on_frame
        };
        let cmd = draw(
            &self.doc,
            &frame,
            shape,
            self.fill.as_ref(),
            self.stroke.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        self.edit(label, cmd)
    }

    /// A rectangle or oval primitive (an oval if `oval`) filling the box from `a` to `b` (stage
    /// pixels), with the toolbar's fill and stroke and the tool's options; it is left selected, as
    /// in legacy 5.5.
    pub fn add_primitive(
        &mut self,
        oval: bool,
        a: (f64, f64),
        b: (f64, f64),
    ) -> Result<(), String> {
        let frame = self.plain_frame("nothing to draw on here")?;
        let p = ide_command::primitive::new(
            oval,
            (a.0, a.1, b.0, b.1),
            self.fill.as_ref(),
            self.stroke.as_ref(),
            &self.primitive,
        );
        let cmd = ide_command::primitive::add(&self.doc, &frame, p).map_err(|e| e.to_string())?;
        self.edit(
            if oval {
                "Oval Primitive"
            } else {
                "Rectangle Primitive"
            },
            cmd,
        )?;
        let n = self
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(frame.layer))
            .and_then(|l| l.frames.as_ref()?.iter().nth(frame.keyframe))
            .and_then(|fr| fr.elements.as_ref())
            .map_or(0, |l| l.items.len());
        self.selection = vec![ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: n.saturating_sub(1),
        }];
        Ok(())
    }

    /// Sets the selected primitive's options (Properties panel).
    pub fn set_primitive_options(
        &mut self,
        er: ElementRef,
        options: &ide_command::primitive::Options,
    ) -> Result<(), String> {
        let path = self.path(er);
        if let Some(cmd) = ide_command::primitive::set_options(&self.doc, &path, options)
            .map_err(|e| e.to_string())?
        {
            self.edit("Primitive Options", cmd)?;
        }
        Ok(())
    }

    /// A finished Pen path (anchors in stage pixels): stroked with the toolbar's stroke,
    /// and filled with its fill if `closed`.
    pub fn pen(&mut self, anchors: &[ide_geom::pen::Anchor], closed: bool) -> Result<(), String> {
        let tw = |p: (f64, f64)| (p.0 * 20.0, p.1 * 20.0);
        let a: Vec<ide_geom::pen::Anchor> = anchors
            .iter()
            .map(|a| ide_geom::pen::Anchor {
                p: tw(a.p),
                cin: a.cin.map(tw),
                cout: a.cout.map(tw),
            })
            .collect();
        // Curves within half a screen pixel.
        let tol = 0.5 / self.zoom.max(1e-6) * 20.0;
        let fill = u32::from(closed && self.fill.is_some());
        let stroke = u32::from(self.stroke.is_some());
        let map = ide_geom::pen::shape(&a, closed, tol, fill, stroke);
        if map.edges.is_empty() {
            return Ok(());
        }
        let frame = self.plain_frame("nothing to draw on here")?;
        // With the cubic source, so legacy 5.5's Subselection tool edits the pen's handles.
        let cubics = ide_geom::pen::cubic_records(&a, closed, tol);
        let draw = if self.object_drawing {
            ide_command::draw_object_with
        } else {
            ide_command::draw_on_frame_with
        };
        let cmd = draw(
            &self.doc,
            &frame,
            &map,
            self.fill.as_ref(),
            self.stroke.as_ref(),
            &cubics,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Pen", cmd)
    }

    /// The options of the current drawing tool: the primitive tools' or the Rectangle and
    /// Oval tools' own.
    pub fn tool_shape_options(&self) -> &ide_command::primitive::Options {
        match self.tool {
            Tool::Rectangle | Tool::Oval => &self.shape_options,
            _ => &self.primitive,
        }
    }

    /// The current tool's options, to change them (see [`Session::tool_shape_options`]).
    pub fn tool_shape_options_mut(&mut self) -> &mut ide_command::primitive::Options {
        match self.tool {
            Tool::Rectangle | Tool::Oval => &mut self.shape_options,
            _ => &mut self.primitive,
        }
    }

    /// Gives the primitives and drawing objects among `ers` the fill and stroke asked for,
    /// as one History step named `label`. With `merge`, a change following one with the same
    /// label on the same elements joins its step (a colour or weight dragged in place).
    pub fn restyle(
        &mut self,
        ers: &[ElementRef],
        fill: &ide_command::restyle::Change<ide_geom::xfl::Paint>,
        stroke: &ide_command::restyle::Change<ide_geom::xfl::Pen>,
        label: &str,
        merge: bool,
    ) -> Result<(), String> {
        self.restyle_each(ers, fill, |_| stroke.clone(), label, merge)
    }

    /// [`Session::restyle`] with each element's stroke change made from its own stroke.
    pub fn restyle_each(
        &mut self,
        ers: &[ElementRef],
        fill: &ide_command::restyle::Change<ide_geom::xfl::Paint>,
        stroke: impl Fn(Option<ide_geom::xfl::Pen>) -> ide_command::restyle::Change<ide_geom::xfl::Pen>,
        label: &str,
        merge: bool,
    ) -> Result<(), String> {
        self.restyle_with(ers, false, fill, &stroke, label, merge)
    }

    /// A colour picked in Tools, Color or Swatches: onto everything selected that has one, raw
    /// shapes and text (its characters take a solid fill) too, but not groups or instances.
    pub fn restyle_selection(
        &mut self,
        fill: &ide_command::restyle::Change<ide_geom::xfl::Paint>,
        stroke: impl Fn(Option<ide_geom::xfl::Pen>) -> ide_command::restyle::Change<ide_geom::xfl::Pen>,
        label: &str,
    ) -> Result<(), String> {
        // New text has the toolbar's fill colour too.
        if let Some(f) = text_paint(fill) {
            if self.text_edit.is_some() {
                self.text_attrs(&f);
            } else {
                f(&mut self.text_tool.attrs);
            }
        }
        if self.text_edit.is_some() {
            return Ok(());
        }
        let ers: Vec<ElementRef> = self
            .selection
            .iter()
            .copied()
            .filter(|er| {
                let p = self.path(*er);
                ide_command::restyle::can_restyle(&self.doc, &p)
                    || matches!(
                        ide_command::element(&self.doc, &p),
                        Some(PageElement::Text(_))
                    )
            })
            .collect();
        self.restyle_with(&ers, true, fill, &stroke, label, true)
    }

    /// Restyles `ers`, and with `parts` the selected parts of raw shapes, as one step.
    pub(super) fn restyle_with(
        &mut self,
        ers: &[ElementRef],
        parts: bool,
        fill: &ide_command::restyle::Change<ide_geom::xfl::Paint>,
        stroke: &dyn Fn(
            Option<ide_geom::xfl::Pen>,
        ) -> ide_command::restyle::Change<ide_geom::xfl::Pen>,
        label: &str,
        merge: bool,
    ) -> Result<(), String> {
        let mut cmds = Vec::new();
        let mut doc = (*self.doc).clone();
        for &er in ers {
            let path = self.path(er);
            let c = if let Some(PageElement::Text(t)) = ide_command::element(&doc, &path) {
                text_paint(fill).and_then(|f| {
                    let new = ide_command::text::set_attrs(t, 0, 0, &f);
                    (new != *t).then(|| Command::Replace {
                        path: path.clone(),
                        element: Box::new(PageElement::Text(new)),
                    })
                })
            } else {
                let own = ide_command::restyle::paints_of(&doc, &path).and_then(|(_, p)| p);
                ide_command::restyle::restyle(&doc, &path, fill, &stroke(own))
                    .map_err(|e| e.to_string())?
            };
            if let Some(c) = c {
                ide_command::apply(&mut doc, &c).map_err(|e| e.to_string())?;
                cmds.push(c);
            }
        }
        let selected = if parts {
            self.parts.clone()
        } else {
            Vec::new()
        };
        let mut selection = self.selection.clone();
        let mut before = Vec::new();
        for (f, p) in &selected {
            before.push(ide_command::merge_map(&doc, f));
            let Some(c) = ide_command::restyle::restyle_part_each(&doc, f, p, fill, stroke)
                .map_err(|e| e.to_string())?
            else {
                continue;
            };
            let at = ide_command::merge_shape_path(&doc, f).and_then(|p| p.element.last().copied());
            ide_command::apply(&mut doc, &c).map_err(|e| e.to_string())?;
            cmds.push(c);
            // Nothing left of the shape: the elements over it move down a place.
            if let Some(at) = at
                && ide_command::merge_map(&doc, f).is_none_or(|m| m.edges.is_empty())
            {
                for er in &mut selection {
                    if self.frame_of(*er) == *f && er.element > at {
                        er.element -= 1;
                    }
                }
            }
        }
        if cmds.is_empty() {
            return Ok(());
        }
        let cmd = if cmds.len() == 1 {
            cmds.remove(0)
        } else {
            Command::Batch(cmds)
        };
        // The same change again on the same things is one step (a colour or weight dragged).
        let same_parts = self.restyled_parts == selected;
        let join = merge
            && same_parts
            && self
                .restyled
                .as_ref()
                .is_some_and(|(l, e, n)| l == label && e == ers && *n == self.history.position());
        let kept = self.parts.clone();
        self.edit(label, cmd)?;
        self.selection = selection;
        if join {
            self.history.merge_last(2, label);
        }
        self.restyled = Some((label.to_owned(), ers.to_vec(), self.history.position()));
        if parts {
            // Still selected (an edit drops the parts): the same edges, numbered as the
            // restyled shape numbers them.
            for ((f, p), old) in kept.iter().zip(before) {
                if let (Some(old), Some(new)) = (old, ide_command::merge_map(&self.doc, f)) {
                    let q = ide_command::restyle::remap_part(&old, &new, p);
                    if !q.is_empty() {
                        self.parts.push((f.clone(), q));
                    }
                }
            }
        }
        self.restyled_parts = if parts {
            self.parts.clone()
        } else {
            Vec::new()
        };
        Ok(())
    }

    /// The fill and stroke of the selected parts of raw shapes (the first part's), for the
    /// Properties panel.
    pub fn part_paints(&self) -> (Option<ide_geom::xfl::Paint>, Option<ide_geom::xfl::Pen>) {
        self.parts
            .first()
            .map(|(f, p)| ide_command::restyle::part_paints(&self.doc, f, p))
            .unwrap_or((None, None))
    }

    /// The Properties panel's Fill and Stroke on the selected parts of raw shapes: their
    /// strokes and fills restyled, one History step (`merge`: joined with the last one when
    /// it was the same change, as a slider drag makes them).
    pub fn restyle_parts(
        &mut self,
        fill: &ide_command::restyle::Change<ide_geom::xfl::Paint>,
        stroke: &ide_command::restyle::Change<ide_geom::xfl::Pen>,
        label: &str,
        merge: bool,
    ) -> Result<(), String> {
        self.restyle_with(&[], true, fill, &|_| stroke.clone(), label, merge)
    }

    /// The selected primitives and drawing objects (what the Properties panel's Fill and
    /// Stroke section changes).
    pub fn restylable_selection(&self) -> Vec<ElementRef> {
        self.selection
            .iter()
            .copied()
            .filter(|er| ide_command::restyle::can_restyle(&self.doc, &self.path(*er)))
            .collect()
    }

    /// The Eyedropper at stage point `p` on `hit` (the element clicked): a stroke (within `reach`
    /// pixels) becomes the toolbar's stroke and the Ink Bottle is chosen; a fill becomes the
    /// toolbar's fill and the Paint Bucket is chosen. A bitmap instance gives the colour of its
    /// pixel there, as a solid fill. A text gives the Text tool its font, size, alignment and
    /// colour, or only its colour to the texts selected. With `both` (Shift), what is there colours
    /// the fill and the stroke, whose weight and style stay, and the tool stays.
    pub fn eyedrop(&mut self, p: (f64, f64), hit: Option<ElementRef>, reach: f64, both: bool) {
        use ide_command::restyle::Change;
        let Some(er) = hit else { return };
        let path = self.path(er);
        let sample = match ide_command::element(&self.doc, &path).cloned() {
            Some(PageElement::Text(t)) => {
                let a = t
                    .text_runs
                    .iter()
                    .flat_map(|l| l.iter())
                    .find_map(|r| r.text_attrs.as_ref().and_then(|w| w.get()).cloned())
                    .unwrap_or_default();
                let paint = ide_geom::xfl::Paint {
                    alpha: a.alpha.unwrap_or(1.0),
                    ..ide_geom::xfl::Paint::solid(a.fill_color.as_deref().unwrap_or("#000000"))
                };
                if !both {
                    let text_selected = self.selection.iter().any(|er| {
                        matches!(
                            ide_command::element(&self.doc, &self.path(*er)),
                            Some(PageElement::Text(_))
                        )
                    });
                    if text_selected {
                        let fill = Change::Set(paint.clone());
                        if let Err(e) = self.restyle_selection(&fill, |_| Change::Keep, "Fill") {
                            log::warn!("eyedropper: {e}");
                        }
                    } else {
                        let to = &mut self.text_tool.attrs;
                        to.face = a.face;
                        to.size = a.size;
                        to.bold = a.bold;
                        to.italic = a.italic;
                        to.alignment = a.alignment;
                        to.fill_color = a.fill_color;
                        to.alpha = a.alpha;
                    }
                    self.fill = Some(paint);
                    self.tool = Tool::Text;
                    return;
                }
                Some(ide_command::Sample::Fill(paint, None))
            }
            Some(ide_model::PageElement::BitmapInstance(b)) => self
                .bitmap_color(&b, p)
                .map(|c| ide_command::Sample::Fill(c, None)),
            _ => ide_command::sample_at(&self.doc, &path, p, reach),
        };
        if both {
            let paint = match sample {
                Some(ide_command::Sample::Fill(f, _)) => f,
                Some(ide_command::Sample::Stroke(pen)) => pen.paint,
                None => return,
            };
            crate::color::set_target_paint(self, true, Some(paint.clone()));
            self.fill = Some(paint);
            return;
        }
        match sample {
            // A fill: the Paint Bucket with Lock Fill on, keeping the fill's placement (legacy 3
            // user guide ch. 7).
            Some(ide_command::Sample::Fill(f, m)) => {
                self.remember_fill(&f, m);
                self.fill = Some(f);
                self.tool = Tool::PaintBucket;
                self.lock_fill = true;
            }
            Some(ide_command::Sample::Stroke(pen)) => {
                self.stroke = Some(pen);
                self.tool = Tool::InkBottle;
            }
            None => {}
        }
    }

    /// Window ▸ Info's R/G/B/A under the pointer: `px` an output pixel of `view` (the current
    /// timeline's view), `p` the same point in the current timeline's coordinates. As legacy 5.5:
    /// the topmost element's own colour, not the blended pixel: a stroke's colour, a solid fill's
    /// colour and alpha, a gradient or bitmap fill as 0, 0, 0, 0%, a text field's colour anywhere
    /// in its box; inside symbol instances, the element there through the instances' colour
    /// effects. `None` (shown as "–") over nothing.
    pub fn info_color(
        &mut self,
        view: &ide_render::View,
        px: (f64, f64),
        p: (f64, f64),
    ) -> Option<ide_render::Rgba> {
        let tl = self.current().timeline.clone();
        let frame = self.current().frame;
        let reach = 1.0 / self.local_zoom().max(1e-6);
        self.info_color_in(tl, frame, *view, px, p, reach, 0)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn info_color_in(
        &mut self,
        tl: TimelineRef,
        frame: u32,
        view: ide_render::View,
        px: (f64, f64),
        p: (f64, f64),
        reach: f64,
        depth: u32,
    ) -> Option<ide_render::Rgba> {
        use ide_render::{Rgba, rec::Cxform};
        if depth > 32 {
            return None;
        }
        let er = self.renderer.hit(&tl, frame, &view, px)?;
        let path = ElementPath {
            timeline: tl.clone(),
            layer: er.layer,
            keyframe: er.keyframe,
            element: vec![er.element],
        };
        let paint = |s: ide_command::Sample| -> Rgba {
            let p = match s {
                ide_command::Sample::Fill(f, _) if f.pattern.is_some() => {
                    return Rgba::new(0, 0, 0, 0);
                }
                ide_command::Sample::Fill(f, _) => f,
                ide_command::Sample::Stroke(pen) => pen.paint,
            };
            paint_rgba(&p.color, p.alpha)
        };
        match ide_command::element(&self.doc, &path)?.clone() {
            PageElement::Shape(_) | PageElement::Primitive(_) => {
                ide_command::sample_at(&self.doc, &path, p, reach).map(paint)
            }
            // A group: its topmost member shape there (instances inside groups aren't looked
            // into).
            PageElement::Group(g) => {
                let n = g.members.as_ref().map_or(0, |m| m.iter().count());
                (0..n).rev().find_map(|i| {
                    let mut q = path.clone();
                    q.element.push(i);
                    ide_command::sample_at(&self.doc, &q, p, reach).map(paint)
                })
            }
            PageElement::Text(t) => {
                let a = t
                    .text_runs
                    .iter()
                    .flat_map(|l| l.iter())
                    .find_map(|r| r.text_attrs.as_ref().and_then(|w| w.get()).cloned());
                let (color, alpha) = a.map_or(("#000000".to_string(), 1.0), |a| {
                    (
                        a.fill_color.unwrap_or_else(|| "#000000".into()),
                        a.alpha.unwrap_or(1.0),
                    )
                });
                Some(paint_rgba(&color, alpha))
            }
            // Unprobed: the bitmap's own pixel there.
            PageElement::BitmapInstance(b) => self
                .bitmap_color(&b, p)
                .map(|f| paint_rgba(&f.color, f.alpha)),
            PageElement::Video(_) => None,
            PageElement::SymbolInstance(i) => {
                let name = i.library_item_name.clone()?;
                let inner = TimelineRef::Symbol(name);
                let count = self.doc.timeline(&inner)?.frame_count();
                // Movie clips and buttons show their first frame on the stage.
                let f = if i.symbol_type.as_deref() == Some("graphic") {
                    let start = self
                        .doc
                        .timeline(&tl)
                        .and_then(|t| t.layers.as_ref()?.iter().nth(er.layer))
                        .and_then(|l| l.frames.as_ref()?.iter().nth(er.keyframe))
                        .and_then(|k| k.index)
                        .unwrap_or(0);
                    ide_render::graphic_frame(&i, frame.saturating_sub(start), count)
                } else {
                    0
                };
                let m = ide_command::element_matrix(&PageElement::SymbolInstance(i.clone()))
                    .unwrap_or(ide_render::IDENTITY);
                let v = ide_render::View {
                    matrix: compose(view.matrix, m),
                    ..view
                };
                let c =
                    self.info_color_in(inner, f, v, px, apply(invert(m), p), reach, depth + 1)?;
                let cx = i
                    .color
                    .as_ref()
                    .and_then(|w| w.get())
                    .map_or(Cxform::IDENTITY, ide_render::cxform);
                Some(cx.apply(c))
            }
        }
    }

    /// The colour of bitmap instance `b`'s pixel under stage point `p` (its source pixel,
    /// unsmoothed), as a solid paint.
    pub(super) fn bitmap_color(
        &mut self,
        b: &ide_model::BitmapInstance,
        p: (f64, f64),
    ) -> Option<ide_geom::xfl::Paint> {
        let m = ide_command::element_matrix(&ide_model::PageElement::BitmapInstance(b.clone()))
            .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-12 {
            return None;
        }
        let (x, y) = (p.0 - m[4], p.1 - m[5]);
        let (u, v) = ((m[3] * x - m[2] * y) / det, (m[0] * y - m[1] * x) / det);
        let (w, h, px) = self
            .renderer
            .bitmap_pixels(b.library_item_name.as_deref()?)?;
        let (i, j) = (u.floor(), v.floor());
        if i < 0.0 || j < 0.0 || i >= f64::from(w) || j >= f64::from(h) {
            return None;
        }
        let c = px[j as usize * w as usize + i as usize];
        let a = c >> 24;
        // Premultiplied: back to the colour itself.
        let un = |k: u32| {
            let v = (c >> k) & 0xFF;
            (v * 255 + a / 2).checked_div(a).map_or(0, |x| x.min(255))
        };
        Some(ide_geom::xfl::Paint {
            alpha: f64::from(a) / 255.0,
            ..ide_geom::xfl::Paint::solid(&format!("#{:02X}{:02X}{:02X}", un(16), un(8), un(0)))
        })
    }

    /// `hit` (the element a click hit) if it is a primitive: the Paint Bucket and Ink Bottle paint
    /// one whole, as legacy 5.5 does.
    pub(super) fn primitive_hit(&self, hit: Option<ElementRef>) -> Option<ElementRef> {
        let er = hit?;
        matches!(
            ide_command::element(&self.doc, &self.path(er)),
            Some(ide_model::PageElement::Primitive(_))
        )
        .then_some(er)
    }

    /// The Paint Bucket at stage point `p`, `hit` the element clicked: a primitive takes the
    /// toolbar's fill; otherwise the closed area there is filled.
    pub fn paint_at(&mut self, p: (f64, f64), hit: Option<ElementRef>) -> Result<(), String> {
        let (Some(frame), Some(fill)) = (self.draw_frame(), self.fill.clone()) else {
            return Ok(());
        };
        let lock = self.locked_matrix();
        if let Some(er) = self.primitive_hit(hit) {
            use ide_command::restyle::Change;
            let path = self.path(er);
            let Some(cmd) = ide_command::restyle::restyle_locked(
                &self.doc,
                &path,
                &Change::Set(fill.clone()),
                &Change::Keep,
                lock,
            )
            .map_err(|e| e.to_string())?
            else {
                return Ok(());
            };
            let used =
                lock.or_else(|| ide_command::restyle::fitted_matrix(&self.doc, &path, &fill));
            self.edit("Paint Bucket", cmd)?;
            self.remember_fill(&fill, used);
            return Ok(());
        }
        let gap = self.gap_size.pixels() / self.local_zoom();
        match ide_command::paint_frame_locked(&self.doc, &frame, p, &fill, lock, gap)
            .map_err(|e| e.to_string())?
        {
            Some((cmd, used)) => {
                self.edit("Paint Bucket", cmd)?;
                self.remember_fill(&fill, used);
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Lock Fill's matrix for the toolbar's fill, when Lock Fill is on and the fill is a
    /// gradient or bitmap: the placement kept for this fill, else the fill's default
    /// (identity; a bitmap at its own size at the origin).
    pub fn locked_matrix(&self) -> Option<[f64; 6]> {
        let fill = self.fill.as_ref().filter(|_| self.lock_fill)?;
        fill.pattern.as_ref()?;
        match &self.fill_lock {
            Some((p, m)) if p == fill => Some(*m),
            _ => ide_geom::xfl::fill_matrix(fill, &[]),
        }
    }

    /// Keeps `m` as the placement of `fill` for Lock Fill.
    pub(super) fn remember_fill(&mut self, fill: &ide_geom::xfl::Paint, m: Option<[f64; 6]>) {
        if let Some(m) = m {
            self.fill_lock = Some((fill.clone(), m));
        }
    }

    /// The keyframe an element is on.
    pub fn frame_of(&self, er: ElementRef) -> ide_command::FramePath {
        self.path(er).frame()
    }

    /// A Selection-tool click (or double click) on the merge shape `er` at stage point
    /// `p`, `reach` the click tolerance in 1/256 twip. Returns whether a part was picked.
    pub fn pick_part(
        &mut self,
        er: ElementRef,
        p: (f64, f64),
        reach: f64,
        double: bool,
        shift: bool,
    ) -> bool {
        if !ide_command::is_merge_shape(&self.doc, &self.path(er)) {
            return false;
        }
        let frame = self.frame_of(er);
        let Some(map) = ide_command::merge_map(&self.doc, &frame) else {
            return false;
        };
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        let q = (p.0 * k, p.1 * k);
        let got = if double {
            ide_geom::select::pick_all(&map, q, reach)
        } else {
            ide_geom::select::pick(&map, q, reach)
        };
        let Some(got) = got else { return false };
        // Shift adds to what is selected, elements included (a mixed selection), or takes out what
        // is selected already.
        if !shift {
            self.selection.clear();
        } else if let Some(k) = self.parts.iter().position(|(f, p)| {
            !double
                && *f == frame
                && p.region.is_none()
                && got.sides.iter().all(|h| p.sides.contains(h))
                && got.strokes.iter().all(|e| p.strokes.contains(e))
        }) {
            let p = &mut self.parts[k].1;
            p.sides.retain(|h| !got.sides.contains(h));
            p.strokes.retain(|e| !got.strokes.contains(e));
            if p.is_empty() {
                self.parts.remove(k);
            }
            return true;
        }
        self.add_part(frame, got, shift);
        true
    }

    /// What the Selection tool's pointer is over on the merge shape `er` at stage point `p`
    /// (`reach` in 1/256 twip), for its cursor; `None` off the shape (or not a merge shape).
    pub fn shape_hover(
        &self,
        er: ElementRef,
        p: (f64, f64),
        reach: f64,
    ) -> Option<ide_geom::select::Hover> {
        if !ide_command::is_merge_shape(&self.doc, &self.path(er)) {
            return None;
        }
        let map = ide_command::merge_map(&self.doc, &self.frame_of(er))?;
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        ide_geom::select::hover(&map, (p.0 * k, p.1 * k), reach)
    }

    /// What a Selection-tool drag from stage point `p` on the merge shape `er` reshapes
    /// (`reach` in 1/256 twip): an end of a line or outline, or a point on one; `None` off
    /// them (the drag then selects and moves).
    pub fn reshape_grab(
        &self,
        er: ElementRef,
        p: (f64, f64),
        reach: f64,
    ) -> Option<ide_geom::select::Grab> {
        let path = self.path(er);
        if !ide_command::is_merge_shape(&self.doc, &path) {
            return None;
        }
        let (map, em) = ide_command::shape_map(&self.doc, &path)?;
        ide_geom::select::grab(&map, crate::stage::to_local(em, p), reach)
    }

    /// The Selection tool's reshape of the merge shape `er`: what `grab` grabbed dragged from stage
    /// point `from` to `to` (Option: a new corner), one History step (labelled "Reshape": legacy
    /// 5.5's label isn't probed).
    pub fn reshape_drag(
        &mut self,
        er: ElementRef,
        grab: ide_geom::select::Grab,
        from: (f64, f64),
        to: (f64, f64),
        new_corner: bool,
    ) -> Result<(), String> {
        let path = self.path(er);
        let (_, em) = ide_command::shape_map(&self.doc, &path).ok_or("not a shape")?;
        let (a, b) = (
            crate::stage::to_local(em, from),
            crate::stage::to_local(em, to),
        );
        let d = (b.0 - a.0, b.1 - a.1);
        if d.0.abs() < 1.0 && d.1.abs() < 1.0 {
            return Ok(());
        }
        let c = ide_command::reshape_shape(&self.doc, &path, |m| {
            ide_geom::select::drag(m, grab, d, new_corner)
        })
        .map_err(|e| e.to_string())?;
        self.edit("Reshape", c)?;
        self.parts.clear();
        Ok(())
    }

    /// Part `got` of `frame`'s merge shape selected: added to that frame's (`shift`), else
    /// in place of every selected part.
    pub(super) fn add_part(
        &mut self,
        frame: ide_command::FramePath,
        got: ide_geom::select::Part,
        shift: bool,
    ) {
        if !shift {
            self.parts.clear();
        }
        match self.parts.iter_mut().find(|(f, _)| *f == frame) {
            Some((_, old)) => *old = std::mem::take(old).union(&got),
            None => self.parts.push((frame, got)),
        }
    }

    /// The selected part one-shape operations work on: the drawing frame's, else the first.
    pub fn part(&self) -> Option<&(ide_command::FramePath, ide_geom::select::Part)> {
        let here = self.draw_frame();
        self.parts
            .iter()
            .find(|(f, _)| Some(f) == here.as_ref())
            .or_else(|| self.parts.first())
    }

    /// A Lasso outline (stage pixels): selects what of the current keyframe's shape lies
    /// inside it (Shift adds to the selection). False when that is nothing.
    pub fn lasso(&mut self, points: &[(f64, f64)], shift: bool) -> bool {
        let Some(frame) = self.draw_frame() else {
            return false;
        };
        self.lasso_on(frame, points, shift)
    }

    /// [`Session::lasso`] on `frame`'s merge shape.
    pub fn lasso_on(
        &mut self,
        frame: ide_command::FramePath,
        points: &[(f64, f64)],
        shift: bool,
    ) -> bool {
        let Some(map) = ide_command::merge_map(&self.doc, &frame) else {
            return false;
        };
        // Points closer than a screen pixel add nothing.
        let step = 20.0 / self.zoom.max(1e-6);
        let mut pts: Vec<(f64, f64)> = Vec::new();
        for p in points {
            let q = (p.0 * 20.0, p.1 * 20.0);
            if pts
                .last()
                .is_none_or(|l| (l.0 - q.0).hypot(l.1 - q.1) >= step)
            {
                pts.push(q);
            }
        }
        let region = ide_geom::ops::lasso_region(&pts, 1);
        let Some(got) = ide_geom::select::Part::within(&map, region) else {
            if !shift {
                self.parts.clear();
            }
            return false;
        };
        if !shift {
            self.selection.clear();
        }
        self.add_part(frame, got, shift);
        true
    }

    /// Whether stage point `p` (pixels) is on a bitmap fill of the drawing frame's shape, where the
    /// Magic Wand shows its own cursor (legacy 5.5: elsewhere, the Lasso's).
    pub fn bitmap_fill_at(&mut self, p: (f64, f64)) -> bool {
        let Some(frame) = self.draw_frame() else {
            return false;
        };
        let fresh = self
            .wand_hover
            .as_ref()
            .is_some_and(|h| h.revision == self.revision && h.frame == frame);
        if !fresh {
            self.wand_hover = Some(
                match ide_command::magic_wand::bitmap_fills(&self.doc, &frame) {
                    Some((map, fills)) => WandHover {
                        revision: self.revision,
                        frame,
                        faces: map.faces(),
                        map,
                        fills,
                    },
                    None => WandHover {
                        revision: self.revision,
                        frame,
                        map: Default::default(),
                        faces: Default::default(),
                        fills: Vec::new(),
                    },
                },
            );
        }
        let Some(h) = &self.wand_hover else {
            return false;
        };
        if h.fills.is_empty() {
            return false;
        }
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        let f = ide_geom::ops::fill_at(&h.map, &h.faces, (p.0 * k, p.1 * k));
        h.fills.contains(&f)
    }

    /// A Magic Wand click at `p` (stage pixels), as legacy 5.5's: on a bitmap fill of the current
    /// keyframe's shape, the area of similar colour there is added to the selection (Shift or not);
    /// on another fill nothing happens; off the shape the selection goes. True when something was
    /// selected.
    pub fn magic_wand_at(&mut self, p: (f64, f64)) -> bool {
        let Some(frame) = self.draw_frame() else {
            return false;
        };
        let region = ide_command::magic_wand::region_at(&self.doc, &frame, p, &self.wand);
        let map = ide_command::merge_map(&self.doc, &frame);
        let Some(region) = region else {
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            let on_fill = map
                .as_ref()
                .is_some_and(|m| ide_geom::ops::fill_at(m, &m.faces(), (p.0 * k, p.1 * k)) != 0);
            if !on_fill {
                self.parts.clear();
                self.selection.clear();
            }
            return false;
        };
        let Some(got) = map.and_then(|m| ide_geom::select::Part::within(&m, region)) else {
            return false;
        };
        self.selection.clear();
        self.add_part(frame, got, true);
        true
    }

    /// The Eraser tool's icon double-clicked: everything on the current frame of every unlocked,
    /// shown layer deleted, the keyframes kept, one "Eraser" step (legacy 5.5).
    pub fn erase_all(&mut self) -> Result<(), String> {
        let Some(tl) = self.timeline() else {
            return Ok(());
        };
        let frame = self.current().frame;
        let mut cmds = Vec::new();
        for (li, layer) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
            if layer.locked == Some(true)
                || layer.visible == Some(false)
                || matches!(layer.layer_type.as_deref(), Some("folder"))
            {
                continue;
            }
            let Some((k, f)) =
                layer
                    .frames
                    .iter()
                    .flat_map(|l| l.iter())
                    .enumerate()
                    .find(|(_, f)| {
                        let i = f.index.unwrap_or(0);
                        i <= frame && frame < i + f.duration()
                    })
            else {
                continue;
            };
            if f.elements.as_ref().is_none_or(|l| l.items.is_empty()) {
                continue;
            }
            let mut empty = f.elements.clone();
            if let Some(l) = empty.as_mut() {
                l.items.clear();
            }
            cmds.push(Command::SetElements {
                frame: ide_command::FramePath {
                    timeline: self.current().timeline.clone(),
                    layer: li,
                    keyframe: k,
                    group: Vec::new(),
                },
                elements: empty,
            });
        }
        if cmds.is_empty() {
            return Ok(());
        }
        self.selection.clear();
        self.parts.clear();
        self.edit("Eraser", Command::Batch(cmds))
    }

    /// The Subselection tool's selected anchors: `subsel`'s and the Shift-clicked ones.
    pub fn subsel_anchors(&self) -> Vec<ide_geom::Pt> {
        match &self.subsel {
            Some((_, Some(v))) => std::iter::once(*v)
                .chain(self.subsel_more.iter().copied().filter(|m| m != v))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The Subselection tool's selected anchors moved by `d` (stage pixels), their curves' handles
    /// with them, one "Move Point" step (legacy 5.5: a drag or the arrow keys move every selected
    /// anchor).
    pub fn move_anchors(&mut self, d: (f64, f64)) -> Result<(), String> {
        let anchors = self.subsel_anchors();
        let Some((path, _)) = self.subsel.clone() else {
            return Ok(());
        };
        if anchors.is_empty() || (d.0 == 0.0 && d.1 == 0.0) {
            return Ok(());
        }
        let mut doc = (*self.doc).clone();
        let mut cmds = Vec::new();
        let mut moved = Vec::new();
        for v in anchors {
            let (map, em) = ide_command::shape_map(&doc, &path).ok_or("not a shape")?;
            let o = crate::stage::to_local(em, (0.0, 0.0));
            let e = crate::stage::to_local(em, d);
            let to = (v.f().0 + e.0 - o.0, v.f().1 + e.1 - o.1);
            let segs =
                ide_geom::cubic::match_records(&map, &ide_command::shape_cubics(&doc, &path));
            let c = ide_command::reshape_shape_with(&doc, &path, |m| {
                crate::stage::subsel_result(m, &segs, crate::stage::SubselGrab::Anchor(v), to)
            })
            .map_err(|e| e.to_string())?;
            ide_command::apply(&mut doc, &c).map_err(|e| e.to_string())?;
            cmds.push(c);
            moved.push(ide_geom::Pt::snapped(to.0, to.1));
        }
        self.edit("Move Point", Command::Batch(cmds))?;
        self.subsel = Some((path, moved.first().copied()));
        self.subsel_more = moved.into_iter().skip(1).collect();
        Ok(())
    }

    /// The Subselection tool's outline with `edge` in it moved as from `from` to `to` (stage
    /// pixels), its selected anchors with it; where it wasn't moved, they are deselected.
    pub fn move_outline(
        &mut self,
        edge: usize,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), String> {
        let Some((path, sel)) = self.subsel.clone() else {
            return Ok(());
        };
        if from == to {
            self.subsel = Some((path, None));
            self.subsel_more.clear();
            return Ok(());
        }
        let (_, em) = ide_command::shape_map(&self.doc, &path).ok_or("not a shape")?;
        let (a, b) = (
            crate::stage::to_local(em, from),
            crate::stage::to_local(em, to),
        );
        let d = (b.0 - a.0, b.1 - a.1);
        let recs = ide_command::shape_cubics(&self.doc, &path);
        let c = ide_command::reshape_shape_with(&self.doc, &path, |m| {
            let segs = ide_geom::cubic::match_records(m, &recs);
            ide_geom::cubic::move_outline(m, &segs, edge, d)
        })
        .map_err(|e| e.to_string())?;
        self.edit("Move", c)?;
        // The anchors that went along (those of another outline stay).
        let there = ide_command::shape_map(&self.doc, &path)
            .map(|(m, _)| ide_geom::select::vertices(&m))
            .unwrap_or_default();
        let follow = |v: ide_geom::Pt| {
            let q = ide_geom::Pt::snapped(v.f().0 + d.0, v.f().1 + d.1);
            [q, v].into_iter().find(|p| there.contains(p))
        };
        self.subsel = Some((path, sel.and_then(follow)));
        self.subsel_more = self
            .subsel_more
            .iter()
            .copied()
            .filter_map(follow)
            .collect();
        Ok(())
    }

    /// Delete with the Subselection tool: the selected anchors go with every line and curve that
    /// ends there; fills no longer closed go too (legacy 5.5 labels it "Pen").
    pub fn delete_anchors(&mut self) -> Result<(), String> {
        let anchors = self.subsel_anchors();
        let Some((path, _)) = self.subsel.clone() else {
            return Ok(());
        };
        if anchors.is_empty() {
            return Ok(());
        }
        let c = ide_command::reshape_shape(&self.doc, &path, |m| {
            let gone: Vec<(usize, ide_geom::Seg)> = m
                .edges
                .iter()
                .enumerate()
                .filter(|(_, e)| anchors.contains(&e.seg.from) || anchors.contains(&e.seg.to))
                .map(|(i, e)| (i, ide_geom::Seg::line(e.seg.from, e.seg.from)))
                .collect();
            ide_geom::ops::reshape(m, &gone)
        })
        .map_err(|e| e.to_string())?;
        self.edit("Pen", c)?;
        self.subsel = Some((path, None));
        self.subsel_more.clear();
        Ok(())
    }

    /// A freehand stroke along `points` (stage pixels) with the Pencil, Brush or Eraser.
    pub fn freehand(&mut self, points: &[(f64, f64)]) -> Result<(), String> {
        if let Some(why) = self.no_drawing() {
            return Err(why);
        }
        let pts: Vec<(f64, f64)> = points.iter().map(|p| (p.0 * 20.0, p.1 * 20.0)).collect();
        // Tolerances in screen pixels, as twips at this zoom.
        let px = |n: f64| n / self.zoom.max(1e-6) * 20.0;
        match self.tool {
            Tool::Pencil => {
                // Preferences ▸ Smooth curves and Recognize lines scale Straighten's tolerances;
                // Smooth mode keeps to its Smoothing alone, as legacy 5.5's. Straighten recognizes
                // shapes (Preferences ▸ Recognize shapes) and keeps curves where the stroke curves.
                let b = crate::prefs::behavior();
                let smoothing = px(3.0 * self.smoothing / 50.0);
                let smooth = (smoothing * b.smooth_factor()).max(px(0.75));
                let segs = match self.pencil_mode {
                    PencilMode::Straighten => ide_geom::fit::recognize(&pts, b.recognize_shapes)
                        .unwrap_or_else(|| {
                            ide_geom::fit::straighten_curves(
                                &pts,
                                px(3.0 * b.lines_factor()),
                                smooth,
                            )
                        }),
                    // Smoothing 50 (the default) is 3 screen pixels of tolerance.
                    PencilMode::Smooth => ide_geom::fit::as_curves(ide_geom::fit::smooth(
                        &pts,
                        smoothing.max(px(0.75)),
                    )),
                    PencilMode::Ink => ide_geom::fit::smooth(&pts, px(0.75)),
                };
                let map = ide_geom::Map {
                    edges: segs
                        .into_iter()
                        .map(|seg| ide_geom::Edge {
                            seg,
                            fill0: 0,
                            fill1: 0,
                            stroke: 1,
                        })
                        .collect(),
                };
                if map.edges.is_empty() || self.stroke.is_none() {
                    return Ok(());
                }
                self.draw_shape("Pencil", &map)
            }
            Tool::Brush => {
                if self.fill.is_none() || pts.is_empty() {
                    return Ok(());
                }
                let size = self.brush_size / self.local_zoom() * 20.0;
                // Smoothing: the path fitted (as the Pencil's Smooth mode) before the tip
                // sweeps it; 0 keeps the drawn points.
                let pts = if self.smoothing > 0.0 && pts.len() > 2 {
                    let segs = ide_geom::fit::smooth(&pts, px(3.0 * self.smoothing / 50.0));
                    let k = ide_geom::seg::PER_TWIP as f64;
                    let mut out = Vec::new();
                    for (i, sg) in segs.iter().enumerate() {
                        if i == 0 {
                            let f = sg.from.f();
                            out.push((f.0 / k, f.1 / k));
                        }
                        let mut q = Vec::new();
                        sg.flatten(8, &mut q);
                        out.extend(q.into_iter().map(|p| (p.0 / k, p.1 / k)));
                    }
                    if out.len() > 1 { out } else { pts }
                } else {
                    pts
                };
                let map = ide_geom::ops::brush_tip(&pts, size, self.brush_shape, 1);
                let Some(frame) = self.draw_frame() else {
                    return Ok(());
                };
                let paint = self.fill.clone().unwrap();
                let lock = self.locked_matrix();
                let segs: Vec<ide_geom::Seg> = map.edges.iter().map(|e| e.seg).collect();
                let used = lock.or_else(|| ide_geom::xfl::fill_matrix(&paint, &segs));
                let cmd =
                    if self.brush_mode == ide_geom::ops::BrushMode::Normal || self.object_drawing {
                        Some(
                            ide_command::draw_locked(
                                &self.doc,
                                &frame,
                                &map,
                                Some(&paint),
                                self.stroke.as_ref(),
                                self.object_drawing,
                                lock,
                            )
                            .map_err(|e| e.to_string())?,
                        )
                    } else {
                        let part = self.part_on(&frame);
                        ide_command::brush_stroke(
                            &self.doc,
                            &frame,
                            &map,
                            &paint,
                            self.brush_mode,
                            pts[0],
                            part.as_ref(),
                            lock,
                        )
                        .map_err(|e| e.to_string())?
                    };
                match cmd {
                    Some(c) => {
                        self.edit("Brush", c)?;
                        self.remember_fill(&paint, used);
                        Ok(())
                    }
                    None => Ok(()),
                }
            }
            Tool::Eraser => {
                let Some(frame) = self.draw_frame() else {
                    return Ok(());
                };
                let Some(&start) = pts.first() else {
                    return Ok(());
                };
                let part = self.part_on(&frame);
                let cmd = if self.faucet {
                    let reach = ide_geom::select::reach(4.0, self.zoom);
                    ide_command::faucet(&self.doc, &frame, start, reach)
                } else {
                    ide_command::erase_stroke(
                        &self.doc,
                        &frame,
                        &pts,
                        self.eraser_size / self.local_zoom() * 20.0,
                        self.eraser_shape,
                        self.eraser_mode,
                        part.as_ref(),
                    )
                }
                .map_err(|e| e.to_string())?;
                match cmd {
                    Some(c) => self.edit("Eraser", c),
                    None => Ok(()),
                }
            }
            Tool::SprayBrush | Tool::Deco => self.deco_stroke(points),
            _ => Ok(()),
        }
    }

    /// The Symmetry Brush's handles (at the stage's centre until moved).
    pub fn symmetry_handles(&self) -> ide_command::deco::Handles {
        self.deco.handles.unwrap_or_else(|| {
            ide_command::deco::Handles::at((
                self.doc.dom.width() / 2.0,
                self.doc.dom.height() / 2.0,
            ))
        })
    }

    /// A Spray Brush stroke, or a Deco tool click or stroke, along `points` (stage pixels):
    /// what it makes goes on top of the frame (as groups), or a keyframe a frame for the
    /// animated effects; one History step (`ide_command::deco_tool`).
    pub fn deco_stroke(&mut self, points: &[(f64, f64)]) -> Result<(), String> {
        if let Some(why) = self.no_drawing() {
            return Err(why);
        }
        let Some(frame) = self.draw_frame() else {
            return Ok(());
        };
        let spray = self.tool == Tool::SprayBrush;
        let painted =
            ide_command::deco_tool::paint(&self.doc, &frame, &mut self.deco, spray, points)
                .map_err(|e| e.to_string())?;
        let Some(p) = painted else {
            return Ok(());
        };
        let f0 = self.current().frame;
        let label = p.label;
        if let Some(c) = ide_command::deco_tool::place(&self.doc, &frame, f0, p.made, now())
            .map_err(|e| e.to_string())?
        {
            self.edit(label, c)?;
        }
        Ok(())
    }

    /// Modify ▸ Shape ▸ Convert Lines to Fills: the selected part's strokes, or all the
    /// strokes of the selected shapes (merge shapes and drawing objects), become fills.
    pub fn convert_lines_to_fills(&mut self) -> Result<(), String> {
        let mut cmds = Vec::new();
        if let Some((frame, part)) = self.part().cloned() {
            if let Some(c) =
                ide_command::convert_lines_to_fills(&self.doc, &frame, Some(&part.strokes))
                    .map_err(|e| e.to_string())?
            {
                cmds.push(c);
            }
        } else {
            for er in self.selection.clone() {
                let path = self.path(er);
                let c = if ide_command::is_merge_shape(&self.doc, &path) {
                    ide_command::convert_lines_to_fills(&self.doc, &self.frame_of(er), None)
                } else if matches!(
                    ide_command::element(&self.doc, &path),
                    Some(ide_model::PageElement::Shape(_))
                ) {
                    ide_command::convert_lines_in_element(&self.doc, &path)
                } else {
                    continue;
                };
                if let Some(c) = c.map_err(|e| e.to_string())? {
                    cmds.push(c);
                }
            }
        }
        if cmds.is_empty() {
            return Ok(());
        }
        self.parts.clear();
        self.edit("Convert Lines to Fills", Command::Batch(cmds))?;
        self.record(Some(crate::jsfl::doc("convertLinesToFills")));
        Ok(())
    }

    /// Modify ▸ Shape ▸ Expand Fill / Soften Fill Edges: on the selected part's fills, or
    /// all the fills of the selected shapes and drawing objects.
    pub fn modify_shape(&mut self, op: ide_command::ShapeOp) -> Result<(), String> {
        let mut cmds = Vec::new();
        if let Some((frame, part)) = self.part().cloned() {
            if let Some(c) = ide_command::shape_op(&self.doc, &frame, Some(&part), op)
                .map_err(|e| e.to_string())?
            {
                cmds.push(c);
            }
        } else {
            for er in self.selection.clone() {
                let path = self.path(er);
                let c = if ide_command::is_merge_shape(&self.doc, &path) {
                    ide_command::shape_op(&self.doc, &self.frame_of(er), None, op)
                } else if matches!(
                    ide_command::element(&self.doc, &path),
                    Some(ide_model::PageElement::Shape(_))
                ) {
                    ide_command::shape_op_in_element(&self.doc, &path, op)
                } else {
                    continue;
                };
                if let Some(c) = c.map_err(|e| e.to_string())? {
                    cmds.push(c);
                }
            }
        }
        if cmds.is_empty() {
            return Err("select a fill first".into());
        }
        self.parts.clear();
        let js = crate::jsfl::shape(op);
        let name = match op {
            ide_command::ShapeOp::Expand { .. } => "Expand Fill",
            ide_command::ShapeOp::Soften { .. } => "Soften Fill Edges",
            ide_command::ShapeOp::Smooth => "Smooth",
            ide_command::ShapeOp::Straighten => "Straighten",
            ide_command::ShapeOp::Optimize { .. } => "Optimize Curves",
            ide_command::ShapeOp::AdvancedSmooth { .. } => "Advanced Smooth",
            ide_command::ShapeOp::AdvancedStraighten { .. } => "Advanced Straighten",
        };
        self.edit(name, Command::Batch(cmds))?;
        self.record(Some(js));
        Ok(())
    }

    /// Modify ▸ Shape ▸ Optimize… with its totals: the curves of the shapes it worked on before and
    /// after (each edge one curve). As legacy 5.5, strength 0 reports 0 curves after, though
    /// nothing changed.
    pub fn optimize_curves(&mut self, op: ide_command::ShapeOp) -> Result<(usize, usize), String> {
        let frames: Vec<ide_command::FramePath> = match self.part() {
            Some((frame, _)) => vec![frame.clone()],
            None => self
                .selection
                .clone()
                .into_iter()
                .filter(|&er| ide_command::is_merge_shape(&self.doc, &self.path(er)))
                .map(|er| self.frame_of(er))
                .collect(),
        };
        let paths: Vec<ElementPath> = if self.part().is_some() {
            Vec::new()
        } else {
            self.selection
                .clone()
                .into_iter()
                .map(|er| self.path(er))
                .filter(|p| !ide_command::is_merge_shape(&self.doc, p))
                .collect()
        };
        // A cubic drawn as several quadratic edges is one curve.
        let joined = |shape: Option<&ide_model::Shape>| -> usize {
            shape
                .and_then(|sh| sh.edges.as_ref())
                .map(|es| {
                    es.iter()
                        .filter_map(|e| e.cubics.as_deref())
                        .filter_map(|c| ide_xfl::cubics::parse(c).ok())
                        .flatten()
                        .map(|r| {
                            // Its edges: between its on-curve points, and its lines.
                            let ons = r.pieces.iter().filter(|p| p.kind == 'q').count();
                            let lines: usize = r
                                .pieces
                                .iter()
                                .filter(|p| p.kind == 'p')
                                .map(|p| p.points.len())
                                .sum();
                            (ons.saturating_sub(1) + lines).saturating_sub(1)
                        })
                        .sum()
                })
                .unwrap_or(0)
        };
        let count = |doc: &ide_model::Document| -> usize {
            let mut frames = frames.clone();
            frames.dedup();
            let in_frames: usize = frames
                .iter()
                .map(|f| {
                    let edges = ide_command::merge_map(doc, f).map_or(0, |m| m.edges.len());
                    edges.saturating_sub(joined(ide_command::merge_shape_of(doc, f).as_ref()))
                })
                .sum();
            let in_elements: usize = paths
                .iter()
                .map(|p| {
                    let edges = ide_command::shape_map(doc, p).map_or(0, |(m, _)| m.edges.len());
                    let shape = match ide_command::element(doc, p) {
                        Some(PageElement::Shape(sh)) => Some(sh),
                        _ => None,
                    };
                    edges.saturating_sub(joined(shape))
                })
                .sum();
            in_frames + in_elements
        };
        let before = count(&self.doc);
        let zero = matches!(op, ide_command::ShapeOp::Optimize { strength, .. } if strength <= 0.0);
        if frames.is_empty() && paths.is_empty() {
            return Err("select a fill first".into());
        }
        if zero {
            // Nothing changes, yet legacy 5.5 makes the step.
            self.edit("Optimize Curves", Command::Batch(Vec::new()))?;
            return Ok((before, 0));
        }
        if self.modify_shape(op).is_err() {
            // Nothing to optimize (a lone oval stays as it is): the step all the same.
            self.edit("Optimize Curves", Command::Batch(Vec::new()))?;
            return Ok((before, before));
        }
        Ok((before, count(&self.doc)))
    }

    /// Modify ▸ Arrange on the selected elements (of one keyframe), overlap judged by legacy 5.5's
    /// element bounds.
    pub fn arrange_selection(&mut self, op: ide_command::Arrange) -> Result<(), String> {
        let Some(first) = self.selection.first().copied() else {
            return Ok(());
        };
        let which: Vec<usize> = self
            .selection
            .iter()
            .filter(|er| er.layer == first.layer && er.keyframe == first.keyframe)
            .map(|er| er.element)
            .collect();
        let frame = self.frame_of(first);
        let doc = &self.doc;
        let at = self.edit_at();
        let c = ide_command::arrange(doc, &frame, &which, op, |i| {
            let e = ide_command::ik_follow::shown(doc, &frame, i, at)?;
            ide_jsfl::bounds::element(doc, &e, 0, None)
        })
        .map_err(|e| e.to_string())?;
        let Some((c, moved)) = c else { return Ok(()) };
        let label = match op {
            ide_command::Arrange::Front => "Bring to Front",
            ide_command::Arrange::Forward => "Bring Forward",
            ide_command::Arrange::Backward => "Send Backward",
            ide_command::Arrange::Back => "Send to Back",
        };
        self.edit(label, c)?;
        let mode = match op {
            ide_command::Arrange::Front => "front",
            ide_command::Arrange::Forward => "forward",
            ide_command::Arrange::Backward => "backward",
            ide_command::Arrange::Back => "back",
        };
        self.record(Some(crate::jsfl::doc_call(
            "arrange",
            &[crate::jsfl::q(mode)],
        )));
        // The selection follows its elements to their new places.
        self.selection = moved
            .into_iter()
            .map(|element| ElementRef { element, ..first })
            .collect();
        Ok(())
    }

    /// Modify ▸ Combine Objects on the selected elements (of one keyframe).
    pub fn combine_selection(&mut self, op: ide_command::Combine) -> Result<(), String> {
        let Some(first) = self.selection.first().copied() else {
            return Ok(());
        };
        let which: Vec<usize> = self
            .selection
            .iter()
            .filter(|er| er.layer == first.layer && er.keyframe == first.keyframe)
            .map(|er| er.element)
            .collect();
        let frame = self.frame_of(first);
        let c = ide_command::combine(&self.doc, &frame, &which, op).map_err(|e| e.to_string())?;
        self.selection.clear();
        let name = match op {
            ide_command::Combine::Union => "Union",
            ide_command::Combine::Intersect => "Intersect",
            ide_command::Combine::Punch => "Punch",
            ide_command::Combine::Crop => "Crop",
        };
        self.edit(name, c)?;
        self.record(Some(crate::jsfl::doc(&name.to_lowercase())));
        Ok(())
    }

    /// Whether a selected drawing object has an envelope to delete.
    pub fn has_envelope(&self) -> bool {
        (self.selection.iter())
            .any(|er| ide_command::transform::has_envelope(&self.doc, &self.path(*er)))
    }

    /// Modify ▸ Combine Objects ▸ Delete Envelope: the selected drawing objects as they were before
    /// their first envelope or distortion.
    pub fn delete_envelope(&mut self) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let Some(c) = ide_command::transform::delete_envelope(&self.doc, &paths) else {
            return Ok(());
        };
        self.edit("Delete Envelope", c)?;
        self.record(Some(crate::jsfl::doc("deleteEnvelope")));
        Ok(())
    }

    /// The selected elements, by the frame they are on.
    pub(super) fn selected_by_frame(&self) -> ide_command::Chosen {
        let mut out: ide_command::Chosen = Vec::new();
        for er in &self.selection {
            let f = self.frame_of(*er);
            match out.iter_mut().find(|(g, _)| *g == f) {
                Some((_, w)) => w.push(er.element),
                None => out.push((f, vec![er.element])),
            }
        }
        out
    }

    /// Modify ▸ Bitmap ▸ Trace Bitmap: each selected bitmap instance traced into a shape
    /// (`ide_command::trace_bitmap`), merged into its frame's and selected. One History step.
    pub fn trace_bitmap(&mut self, settings: &ide_geom::trace::Settings) -> Result<(), String> {
        let mut targets: Vec<ElementRef> = self
            .selection
            .iter()
            .copied()
            .filter(|er| {
                matches!(
                    ide_command::element(&self.doc, &self.path(*er)),
                    Some(ide_model::PageElement::BitmapInstance(_))
                )
            })
            .collect();
        if targets.is_empty() {
            return Err("Select a bitmap to trace.".into());
        }
        targets.sort_by_key(|er| (er.layer, er.keyframe, er.element));
        let mut work = (*self.doc).clone();
        let mut cmds = Vec::new();
        for er in &targets {
            let frame = self.frame_of(*er);
            let c = ide_command::trace_bitmap::trace_bitmap(&work, &frame, er.element, settings)
                .map_err(|e| e.to_string())?;
            ide_command::apply(&mut work, &c).map_err(|e| e.to_string())?;
            cmds.push(c);
        }
        // Merged at once, as the app's other steps leave what legacy 5.5 keeps floating until it is
        // deselected: left floating, a click would take all of it.
        let landed = match ide_command::lifted::land(&work).map_err(|e| e.to_string())? {
            Some((c, l)) => {
                cmds.push(c);
                l
            }
            None => Vec::new(),
        };
        self.edit("Trace Bitmap", ide_command::Command::Batch(cmds))?;
        self.record(Some(crate::jsfl::doc_call(
            "traceBitmap",
            &[
                settings.threshold.to_string(),
                settings.min_area.to_string(),
                crate::jsfl::q(settings.curve_fit.name()),
                crate::jsfl::q(settings.corners.name()),
            ],
        )));
        self.selection.clear();
        self.parts = landed
            .iter()
            .filter_map(|l| Some((l.frame.clone(), l.part(&self.doc)?)))
            .collect();
        Ok(())
    }

    /// The Ink Bottle at stage point `p`: the toolbar's stroke on the strokes there, or
    /// around the fill there.
    /// A primitive (`hit`, the element clicked) takes the stroke whole.
    pub fn ink_at(
        &mut self,
        p: (f64, f64),
        reach: f64,
        hit: Option<ElementRef>,
    ) -> Result<(), String> {
        let (Some(frame), Some(pen)) = (self.draw_frame(), self.stroke.clone()) else {
            return Ok(());
        };
        if let Some(er) = self.primitive_hit(hit) {
            use ide_command::restyle::Change;
            return self.restyle(&[er], &Change::Keep, &Change::Set(pen), "Ink Bottle", false);
        }
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        let q = (p.0 * k, p.1 * k);
        let cmd = ide_command::edit_merge(&self.doc, &frame, |m, shape| {
            let part = ide_geom::select::pick(m, q, reach)?;
            let st = ide_geom::xfl::stroke_style(shape, &pen);
            let mut out = m.clone();
            let edges: Vec<usize> = part
                .strokes
                .iter()
                .copied()
                .chain(part.sides.iter().map(|h| h.edge))
                .collect();
            for i in edges {
                out.edges[i].stroke = st;
            }
            Some(out)
        })
        .map_err(|e| e.to_string())?;
        match cmd {
            Some(c) => self.edit("Ink Bottle", c),
            None => Ok(()),
        }
    }
}
