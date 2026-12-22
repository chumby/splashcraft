//! File ▸ Save as Template…: legacy 5.5 first warns "SWF history data will be cleared if saved as
//! template." (Don't show again, Cancel, Save As Template), then asks for the Name, a Category
//! (typed, or one of those New from Template lists) and a Description beside a preview, and saves
//! the document as `Templates/<Category>/<Name>.fla` with `templateDescription` set and its SWF
//! HISTORY dropped. The warning is Preferences ▸ Warnings' "Warn on clearing SWF History when
//! saving template". The probe didn't press Save (it would have written into legacy 5.5's own
//! settings), so what legacy 5.5 does to the open document afterwards is not known; here it stays
//! as it was.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ide_model::Document;

/// Whether the warning is shown (Preferences ▸ Warnings).
pub fn warn() -> bool {
    crate::prefs::behavior().warns(crate::prefs::WARN_TEMPLATE_HISTORY)
}

/// The dialog's state: the warning, then the form.
pub struct SaveTemplate {
    warning: bool,
    dont_show: bool,
    /// The warning answered with "Don't show again." ticked (the app turns it off).
    pub silenced: bool,
    pub name: String,
    pub category: String,
    pub description: String,
    categories: Vec<String>,
    preview: Option<egui::TextureHandle>,
    doc: Arc<Document>,
}

/// What Save gives.
pub struct Request {
    pub path: PathBuf,
    pub description: String,
}

impl SaveTemplate {
    pub fn new(doc: Arc<Document>, root: Option<&Path>) -> Self {
        let categories = root
            .map(crate::new_document::scan)
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.name)
            .collect();
        Self {
            warning: warn(),
            dont_show: false,
            silenced: false,
            name: String::new(),
            category: String::new(),
            description: doc.dom.template_description.clone().unwrap_or_default(),
            categories,
            preview: None,
            doc,
        }
    }

    /// The template's file under `root`, once Name and Category are filled in.
    pub fn path(&self, root: &Path) -> Option<PathBuf> {
        let (n, c) = (self.name.trim(), self.category.trim());
        let bad = |s: &str| s.is_empty() || s.contains(['/', '\\']) || s == "." || s == "..";
        if bad(n) || bad(c) {
            return None;
        }
        Some(root.join(c).join(format!("{n}.fla")))
    }

    /// Shows the warning or the form: `Some(None)` when cancelled, `Some(Some(_))` on Save.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        fonts: Option<&Arc<ide_render::fonts::FontDb>>,
        root: Option<&Path>,
    ) -> Option<Option<Request>> {
        if self.warning {
            return self.warning_ui(ctx);
        }
        if self.preview.is_none() {
            let img = ide_publish::export::stage_preview(&self.doc, fonts, 200, 150);
            let rgba: Vec<u8> = img
                .argb
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255])
                .collect();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [img.width as usize, img.height as usize],
                &rgba,
            );
            self.preview =
                Some(ctx.load_texture("save template preview", image, Default::default()));
        }
        let mut out = None;
        let mut open = true;
        egui::Window::new("Save as Template")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Grid::new("save template")
                        .num_columns(2)
                        .spacing([6.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Name:");
                            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(170.0));
                            ui.end_row();
                            ui.label("Category:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.category)
                                        .desired_width(145.0),
                                );
                                egui::ComboBox::from_id_salt("template category")
                                    .selected_text("")
                                    .width(20.0)
                                    .show_ui(ui, |ui| {
                                        for c in &self.categories {
                                            if ui.selectable_label(*c == self.category, c).clicked()
                                            {
                                                self.category = c.clone();
                                            }
                                        }
                                    });
                            });
                            ui.end_row();
                            ui.label("Description:");
                            ui.add(
                                egui::TextEdit::multiline(&mut self.description)
                                    .desired_width(170.0)
                                    .desired_rows(8),
                            );
                            ui.end_row();
                        });
                    ui.vertical(|ui| {
                        ui.label("Preview:");
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(200.0, 150.0),
                                egui::Sense::hover(),
                            );
                            if let Some(tex) = &self.preview {
                                let r =
                                    egui::Rect::from_center_size(rect.center(), tex.size_vec2());
                                ui.painter().image(
                                    tex.id(),
                                    r,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                            }
                        });
                    });
                });
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let path = root.and_then(|r| self.path(r));
                    if ui
                        .add_enabled(path.is_some(), egui::Button::new("Save"))
                        .ok_clicked()
                        && let Some(path) = path
                    {
                        out = Some(Some(Request {
                            path,
                            description: self.description.clone(),
                        }));
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        out = Some(None);
                    }
                });
            });
        if !open {
            out = Some(None);
        }
        out
    }

    fn warning_ui(&mut self, ctx: &egui::Context) -> Option<Option<Request>> {
        let mut out = None;
        let r = crate::modal::alert(ctx, "save template warning", |ui| {
            ui.set_max_width(360.0);
            ui.label("SWF history data will be cleared if saved as template.");
            ui.checkbox(&mut self.dont_show, "Don't show again.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").cancel_clicked() {
                    out = Some(None);
                }
                if ui.button("Save As Template").ok_clicked() {
                    self.silenced = self.dont_show;
                    self.warning = false;
                }
            });
        });
        if out.is_none() && r.should_close() {
            out = Some(None);
        }
        out
    }
}

/// The document as the template file: `templateDescription` set (dropped when empty).
pub fn template_bytes(doc: &Document, description: &str, stem: &str) -> Vec<u8> {
    let mut d = doc.clone();
    d.dom.template_description = (!description.is_empty()).then(|| description.to_owned());
    ide_command::swf_history::clear(&mut d);
    let mut x = d.save();
    x.rename_marker(stem);
    x.to_zip(ide_xfl::zip::DosTime::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_needs_a_name_and_category() {
        let doc = Arc::new(Document::new_blank("Untitled-1.fla"));
        let mut d = SaveTemplate::new(doc, None);
        let root = Path::new("/t");
        assert_eq!(d.path(root), None);
        d.name = "Banner".into();
        assert_eq!(d.path(root), None);
        d.category = "Ads".into();
        assert_eq!(d.path(root), Some(PathBuf::from("/t/Ads/Banner.fla")));
        d.category = "../x".into();
        assert_eq!(d.path(root), None);
    }

    #[test]
    fn template_keeps_its_description() {
        let doc = Document::new_blank("Untitled-1.fla");
        let bytes = template_bytes(&doc, "A banner.", "Banner");
        let x = ide_xfl::XflFiles::from_zip(&bytes).unwrap();
        assert!(x.get("Banner.xfl").is_some());
        let back = Document::load(&x).unwrap();
        assert_eq!(back.dom.template_description.as_deref(), Some("A banner."));
    }
}
