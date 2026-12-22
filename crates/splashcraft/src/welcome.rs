//! The Welcome Screen (Preferences ▸ General ▸ On launch ▸ Welcome Screen, legacy 5.5's default):
//! shown in the document area while no document is open. Three columns: Create from Template (the
//! template categories, then More…) and Create New (New Document's types), as legacy 5.5's start,
//! then Open a Recent Item (the recent documents, then Open…) where legacy 5.5 has Learn.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::path::{Path, PathBuf};

use crate::new_document::{self, Category, TYPES};

/// What was clicked.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// A recent document.
    Recent(PathBuf),
    /// Open…: the file dialog.
    Open,
    /// A New Document type ([`TYPES`] index).
    New(usize),
    /// A template category (index in [`new_document::with_starters`]'s list): New from
    /// Template on it.
    Category(usize),
    /// More…: New from Template.
    More,
}

/// The template categories listed (the settings folder's and SplashCraft's starters).
pub fn categories() -> Vec<Category> {
    new_document::with_starters(
        new_document::templates_dir()
            .as_deref()
            .map(new_document::scan)
            .unwrap_or_default(),
    )
}

/// Draws the screen in `ui`; returns what was clicked.
pub fn show(ui: &mut egui::Ui, recent: &[PathBuf], categories: &[Category]) -> Option<Pick> {
    let mut out = None;
    let width = 220.0;
    let margin = 20.0;
    let total = width * 3.0 + 40.0 + margin * 2.0;
    let left = ((ui.available_width() - total) / 2.0).max(8.0);
    ui.add_space(((ui.available_height() - 420.0) / 2.0).max(8.0));
    ui.horizontal_top(|ui| {
        ui.add_space(left);
        // A panel of its own, readable whatever the document area's colour.
        egui::Frame::new()
            .fill(ui.visuals().window_fill)
            .stroke(ui.visuals().window_stroke)
            .corner_radius(4)
            .inner_margin(margin)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.heading("SplashCraft");
                    ui.add_space(12.0);
                    ui.horizontal_top(|ui| {
                        column(ui, width, "Create from Template", |ui| {
                            for (i, c) in categories.iter().enumerate() {
                                if link(ui, &c.name).clicked() {
                                    out = Some(Pick::Category(i));
                                }
                            }
                            if link(ui, "More…").clicked() {
                                out = Some(Pick::More);
                            }
                        });
                        ui.add_space(20.0);
                        column(ui, width, "Create New", |ui| {
                            for (i, t) in TYPES.iter().enumerate() {
                                if link(ui, t.name).clicked() {
                                    out = Some(Pick::New(i));
                                }
                            }
                        });
                        ui.add_space(20.0);
                        column(ui, width, "Open a Recent Item", |ui| {
                            for p in recent.iter().filter(|p| p.exists()) {
                                if link(ui, &file_name(p))
                                    .on_hover_text(p.display().to_string())
                                    .clicked()
                                {
                                    out = Some(Pick::Recent(p.clone()));
                                }
                            }
                            if link(ui, "Open…").clicked() {
                                out = Some(Pick::Open);
                            }
                        });
                    });
                });
            });
    });
    out
}

fn column(ui: &mut egui::Ui, width: f32, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.strong(title);
        ui.separator();
        body(ui);
    });
}

fn link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Label::new(text).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}
