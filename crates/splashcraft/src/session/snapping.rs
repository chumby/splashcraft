//! Snapping, guides and the grid.

use super::*;

impl Session {
    /// What points snap to on the current frame (View ▸ Snapping), leaving out `moving`.
    pub fn snapper(&self, moving: &[ElementPath]) -> ide_command::snap::Snapper {
        ide_command::snap::Snapper::new(
            &self.doc,
            &self.current().timeline,
            self.current().frame,
            moving,
            &ide_command::ViewSettings {
                pixel_snap: ide_command::ViewSettings::of(&self.doc).pixel_snap
                    && !self.pixel_snap_off,
                ..ide_command::ViewSettings::of(&self.doc)
            },
        )
    }

    /// What the selection's parts of raw shapes snap to when dragged from `p`, and the point of
    /// them that does: a corner of theirs held there, else their middle; `None` held anywhere else,
    /// where nothing snaps.
    pub fn parts_snapper(&self, p: (f64, f64)) -> Option<(ide_command::snap::Snapper, (f64, f64))> {
        let reach = ide_command::snap::REACH / self.local_zoom().max(1e-9);
        let far = |q: (f64, f64)| (q.0 - p.0).hypot(q.1 - p.1);
        let mut moving: Vec<_> = self.selection.iter().map(|er| self.path(*er)).collect();
        let mut shapes: Vec<(ide_command::FramePath, ide_geom::Map)> = Vec::new();
        let mut held: Option<(f64, f64)> = None;
        for (f, part) in &self.parts {
            if !shapes.iter().any(|(g, _)| g == f) {
                moving.extend(ide_command::merge_shape_path(&self.doc, f));
                shapes.push((f.clone(), ide_command::merge_map(&self.doc, f)?));
            }
            let map = &shapes.iter().find(|(g, _)| g == f)?.1;
            for e in &ide_geom::select::piece(map, part).edges {
                for v in [e.seg.from, e.seg.to] {
                    let q = crate::stage::to_stage([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], v.f());
                    if far(q) <= held.map_or(reach, far) {
                        held = Some(q);
                    }
                }
            }
        }
        let held = held.or_else(|| {
            let b = self.mixed_bounds()?;
            Some(((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)).filter(|&c| far(c) <= reach)
        })?;
        let mut sn = self.snapper(&moving);
        if ide_command::ViewSettings::of(&self.doc).objects_snap {
            for (f, map) in &shapes {
                let parts: Vec<_> = (self.parts.iter())
                    .filter(|(g, _)| g == f)
                    .map(|(_, p)| p)
                    .collect();
                let segs = ide_geom::select::staying(map, &parts);
                sn.add_edges(segs, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            }
        }
        Some((sn, held))
    }

    /// What the corners or anchors `points` of the shape at `path` snap to when dragged: all but
    /// the edges that end there, which follow them.
    pub fn points_snapper(
        &self,
        path: &ElementPath,
        points: &[ide_geom::Pt],
    ) -> ide_command::snap::Snapper {
        let mut sn = self.snapper(std::slice::from_ref(path));
        if ide_command::ViewSettings::of(&self.doc).objects_snap
            && let Some((map, em)) = ide_command::shape_map(&self.doc, path)
        {
            let ends = |i: usize| {
                let s = &map.edges[i].seg;
                points.contains(&s.from) || points.contains(&s.to)
            };
            let mut gone: std::collections::HashSet<usize> =
                (0..map.edges.len()).filter(|&i| ends(i)).collect();
            // The other pieces of a cubic ending there.
            let records = ide_command::shape_cubics(&self.doc, path);
            for c in ide_geom::cubic::match_records(&map, &records) {
                if c.edges.iter().any(|&(e, _)| ends(e)) {
                    gone.extend(c.edges.iter().map(|&(e, _)| e));
                }
            }
            let stay = (map.edges.iter().enumerate()).filter(|(i, _)| !gone.contains(i));
            sn.add_edges(stay.map(|(_, e)| e.seg), em);
        }
        sn
    }

    /// Snap Align for dragging `moving` on the current frame (`None` with it off).
    pub fn snap_align(&self, moving: &[ElementPath]) -> Option<ide_command::snap::SnapAlign> {
        ide_command::snap::SnapAlign::new(
            &self.doc,
            &self.current().timeline,
            self.current().frame,
            moving,
            &ide_command::ViewSettings::of(&self.doc),
        )
    }

    /// Snap Align for dragging the selection's parts of raw shapes (and any elements with them):
    /// the shapes they come from are left out, the parts' bounds go with it.
    pub fn parts_snap_align(&self) -> Option<(ide_command::snap::SnapAlign, [f64; 4])> {
        let mut moving: Vec<_> = self.selection.iter().map(|er| self.path(*er)).collect();
        moving.extend(
            self.parts
                .iter()
                .filter_map(|(f, _)| ide_command::merge_shape_path(&self.doc, f)),
        );
        let b = self.mixed_bounds()?;
        Some((self.snap_align(&moving)?, [b.0, b.1, b.2, b.3]))
    }

    /// The selected elements' bounds together (pixels: left, top, right, bottom).
    pub fn selection_bounds(&self) -> Option<[f64; 4]> {
        self.selection
            .iter()
            .filter_map(|&er| self.element_bounds(er))
            .fold(None, |acc: Option<[f64; 4]>, b| {
                Some(match acc {
                    None => [b.0, b.1, b.2, b.3],
                    Some(a) => [a[0].min(b.0), a[1].min(b.1), a[2].max(b.2), a[3].max(b.3)],
                })
            })
    }

    /// How far Snap Align pulls an edge, in the edited timeline's pixels.
    pub fn align_reach(&self) -> f64 {
        ide_command::snap::ALIGN_REACH / self.local_zoom().max(1e-9)
    }

    /// How far a point snaps, in the edited timeline's pixels.
    pub fn snap_reach(&self) -> f64 {
        // Preferences ▸ Connect lines.
        ide_command::snap::REACH * crate::prefs::behavior().connect_factor()
            / self.local_zoom().max(1e-9)
    }

    /// Sets the edited timeline's ruler guides: kept in the document, no History step.
    pub fn set_guides(&mut self, guides: Vec<ide_model::Guide>) {
        let timeline = self.current().timeline.clone();
        let r: Result<(), ()> = self.mutate(|doc, _| {
            let _ = ide_command::apply(doc, &Command::SetGuides { timeline, guides });
            Ok(())
        });
        let _ = r;
    }
}
