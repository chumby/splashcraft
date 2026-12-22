//! Save Default in Edit Grid, Edit Guides and Edit Snapping, as legacy 5.5's: each saves its
//! dialog's fields as they stand (the dialog stays open, and the document isn't changed by it);
//! every new document then starts with them.
//! A setting no Save Default has saved keeps legacy 5.5's own default.

use ide_model::Document;
use serde::{Deserialize, Serialize};

use crate::{Command, ViewSettings};

/// The saved defaults (`None`: legacy 5.5's).
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewDefaults {
    // Edit Grid…
    pub grid_color: Option<String>,
    pub grid_visible: Option<bool>,
    pub grid_snap: Option<bool>,
    pub grid_spacing: Option<(f64, f64)>,
    pub grid_accuracy: Option<String>,
    // Edit Guides…
    pub guides_color: Option<String>,
    pub guides_visible: Option<bool>,
    pub guides_snap: Option<bool>,
    pub guides_locked: Option<bool>,
    pub guides_accuracy: Option<String>,
    // Edit Snapping… (Snap to Grid and Snap to Guides too).
    pub snap_align: Option<bool>,
    pub pixel_snap: Option<bool>,
    pub objects_snap: Option<bool>,
    pub snap_align_center: Option<(bool, bool)>,
    pub snap_align_border: Option<f64>,
    pub snap_align_spacing: Option<(f64, f64)>,
}

impl ViewDefaults {
    /// Edit Grid's Save Default: colour, Show grid, Snap to grid, spacing, accuracy (Show
    /// over objects is an application setting, not saved here).
    pub fn save_grid(&mut self, v: &ViewSettings) {
        self.grid_color = Some(v.grid_color.clone());
        self.grid_visible = Some(v.grid_visible);
        self.grid_snap = Some(v.grid_snap);
        self.grid_spacing = Some(v.grid_spacing);
        self.grid_accuracy = Some(v.grid_accuracy.clone());
    }

    /// Edit Guides' Save Default: colour, Show, Snap to and Lock guides, accuracy.
    pub fn save_guides(&mut self, v: &ViewSettings) {
        self.guides_color = Some(v.guides_color.clone());
        self.guides_visible = Some(v.guides_visible);
        self.guides_snap = Some(v.guides_snap);
        self.guides_locked = Some(v.guides_locked);
        self.guides_accuracy = Some(v.guides_accuracy.clone());
    }

    /// Edit Snapping's Save Default: its five snaps and the advanced Snap Align settings.
    pub fn save_snapping(&mut self, v: &ViewSettings) {
        self.snap_align = Some(v.snap_align);
        self.grid_snap = Some(v.grid_snap);
        self.guides_snap = Some(v.guides_snap);
        self.pixel_snap = Some(v.pixel_snap);
        self.objects_snap = Some(v.objects_snap);
        self.snap_align_center = Some(v.snap_align_center);
        self.snap_align_border = Some(v.snap_align_border);
        self.snap_align_spacing = Some(v.snap_align_spacing);
    }

    /// `v` with the saved defaults in it.
    pub fn over(&self, mut v: ViewSettings) -> ViewSettings {
        fn put<T: Clone>(to: &mut T, from: &Option<T>) {
            if let Some(x) = from {
                *to = x.clone();
            }
        }
        put(&mut v.grid_color, &self.grid_color);
        put(&mut v.grid_visible, &self.grid_visible);
        put(&mut v.grid_snap, &self.grid_snap);
        put(&mut v.grid_spacing, &self.grid_spacing);
        put(&mut v.grid_accuracy, &self.grid_accuracy);
        put(&mut v.guides_color, &self.guides_color);
        put(&mut v.guides_visible, &self.guides_visible);
        put(&mut v.guides_snap, &self.guides_snap);
        put(&mut v.guides_locked, &self.guides_locked);
        put(&mut v.guides_accuracy, &self.guides_accuracy);
        put(&mut v.snap_align, &self.snap_align);
        put(&mut v.pixel_snap, &self.pixel_snap);
        put(&mut v.objects_snap, &self.objects_snap);
        put(&mut v.snap_align_center, &self.snap_align_center);
        put(&mut v.snap_align_border, &self.snap_align_border);
        put(&mut v.snap_align_spacing, &self.snap_align_spacing);
        v
    }

    /// A new document starts with the saved defaults.
    pub fn apply(&self, doc: &mut Document) {
        if *self == Self::default() {
            return;
        }
        let v = self.over(ViewSettings::of(doc));
        let _ = crate::apply(doc, &Command::SetView(v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe's three Save Defaults (grid ↔ 13 and Snap to grid; Lock guides; Snap to Pixels and
    /// horizontal centre alignment), then a new document, as legacy 5.5 saved it
    /// (`all-DOMDocument-head.xml`).
    #[test]
    fn new_document_as_legacy() {
        let mut d = ViewDefaults::default();
        let blank = Document::new_blank("a");
        let mut v = ViewSettings::of(&blank);
        v.grid_snap = true;
        v.grid_spacing.0 = 13.0;
        d.save_grid(&v);
        let mut v = ViewSettings::of(&blank);
        v.guides_locked = true;
        d.save_guides(&v);
        // The Snapping dialog was opened in a document that had the grid defaults.
        let mut v = d.over(ViewSettings::of(&blank));
        v.pixel_snap = true;
        v.snap_align_center.0 = true;
        d.save_snapping(&v);
        let mut doc = Document::new_blank("b");
        d.apply(&mut doc);
        let x = &doc.dom;
        assert_eq!(x.grid_spacing(), (13.0, 10.0));
        assert_eq!(x.grid_snap_to, Some(true));
        assert_eq!(x.guides_locked, Some(true));
        assert_eq!(x.pixel_snap, Some(true));
        assert_eq!(x.snap_align_horizontal_center, Some(true));
        assert_ne!(x.grid_visible, Some(true));
        // Saved defaults equal to legacy 5.5's own leave a new document as it was.
        let mut d = ViewDefaults::default();
        let v = ViewSettings::of(&blank);
        d.save_grid(&v);
        d.save_guides(&v);
        d.save_snapping(&v);
        let mut doc = Document::new_blank("c");
        d.apply(&mut doc);
        assert_eq!(ViewSettings::of(&doc), ViewSettings::of(&blank));
    }
}
