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
    // The columns, with the gaps between them, and the margins.
    let gap = 20.0 + ui.spacing().item_spacing.x;
    let total = width * 3.0 + gap * 2.0 + margin * 2.0;
    let left = ((ui.available_width() - total) / 2.0).max(8.0);
    ui.add_space(((ui.available_height() - 420.0) / 2.0).max(8.0));
    ui.horizontal_top(|ui| {
        ui.add_space(left);
        // A panel of its own, readable whatever the document area's colour.
        let mut ground = None;
        let card = egui::Frame::new()
            .fill(ui.visuals().window_fill)
            .stroke(ui.visuals().window_stroke)
            .corner_radius(4)
            .inner_margin(egui::Margin {
                top: 0,
                ..egui::Margin::same(margin as i8)
            })
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ground = Some(ui.painter().add(egui::Shape::Noop));
                    name(ui, ui.max_rect().min);
                    ui.add_space(BAR + 16.0);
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
        // The bar behind the name, now that the panel's width is known.
        if let Some(i) = ground {
            let mut bar = card.response.rect;
            bar.set_height(BAR);
            let radius = egui::CornerRadius {
                sw: 0,
                se: 0,
                ..egui::CornerRadius::same(4)
            };
            let bar = egui::Shape::rect_filled(bar, radius, BLUE);
            ui.painter().set(i, bar);
        }
    });
    out
}

/// The height of the bar the program's name is on.
const BAR: f32 = 48.0;
/// The app icon's blue.
const BLUE: egui::Color32 = egui::Color32::from_rgb(3, 81, 199);
/// The height the name's letters are drawn in, from the top of the "h" to the foot of the "p".
const NAME: f32 = 28.0;
/// Where the middle of the capitals is in that height (`tools/make_wordmark.py` prints it).
const NAME_MIDDLE: f32 = 94.0 / 227.0;

/// The program's name in white, on the bar whose top is `at`'s.
fn name(ui: &egui::Ui, at: egui::Pos2) {
    // An image pixel for each of the display's, on them exactly.
    let ppp = ui.ctx().pixels_per_point();
    let id = egui::Id::new("welcome wordmark");
    let kept = ui.data(|d| d.get_temp::<(u32, egui::TextureHandle)>(id));
    let texture = match kept {
        Some((p, t)) if p == ppp.to_bits() => t,
        _ => {
            let Some(image) = wordmark((NAME * ppp).round() as usize) else {
                return;
            };
            let t = ui
                .ctx()
                .load_texture("wordmark", image, egui::TextureOptions::NEAREST);
            ui.data_mut(|d| d.insert_temp(id, (ppp.to_bits(), t.clone())));
            t
        }
    };
    let at = at + egui::vec2(0.0, BAR / 2.0 - NAME * NAME_MIDDLE);
    let at = egui::pos2((at.x * ppp).round() / ppp, (at.y * ppp).round() / ppp);
    ui.painter().image(
        texture.id(),
        egui::Rect::from_min_size(at, texture.size_vec2() / ppp),
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// The name in white (`assets/wordmark.png`), `height` pixels high: each pixel the mean of the
/// ones of the large image it covers.
fn wordmark(height: usize) -> Option<egui::ColorImage> {
    let bytes = &include_bytes!("../assets/wordmark.png")[..];
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let mut from = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut from).ok()?;
    if info.color_type != png::ColorType::Grayscale || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let (w, h) = (info.width as usize, info.height as usize);
    let height = height.max(1);
    let step = h as f32 / height as f32;
    let width = (w as f32 / step).ceil() as usize;
    // The pixels a new one covers in a direction, and how much of each.
    let covered = |i: usize, n: usize| {
        let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
        (a as usize..(b.ceil() as usize).min(n))
            .map(move |j| (j, b.min((j + 1) as f32) - a.max(j as f32)))
    };
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0.0;
            for (j, v) in covered(y, h) {
                for (i, u) in covered(x, w) {
                    sum += u * v * f32::from(from[j * info.line_size + i]);
                }
            }
            let a = (sum / (step * step)).round() as u8;
            pixels.push(egui::Color32::from_white_alpha(a));
        }
    }
    Some(egui::ColorImage::new([width, height], pixels))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// At any scale the name keeps its shape, its letters solid and its ground clear.
    #[test]
    fn wordmark_scales() {
        for height in [28, 35, 42, 56, 84, 227, 400] {
            let i = wordmark(height).unwrap();
            assert_eq!(i.size[1], height);
            let ratio = i.size[0] as f32 / height as f32;
            assert!((ratio - 1161.0 / 227.0).abs() < 0.05, "{height}: {ratio}");
            let ink: f32 = i.pixels.iter().map(|p| f32::from(p.a()) / 255.0).sum();
            let ink = ink / i.pixels.len() as f32;
            assert!((0.3..0.5).contains(&ink), "{height}: {ink}");
            assert!(i.pixels.iter().any(|p| p.a() == 255) && i.pixels.iter().any(|p| p.a() == 0));
        }
    }
}
