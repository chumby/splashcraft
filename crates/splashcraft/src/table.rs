//! Table panels' columns (Library, Find and Replace, Compiler Errors, Strings): widths the
//! user drags at the header's column edges, kept for the session (and between runs through
//! egui's memory), and cells whose text is cut short with "…", the full text in a tooltip.

use egui::{Color32, Id, Rect, Sense, pos2, vec2};

/// The narrowest a column can be dragged.
pub const MIN_WIDTH: f32 = 24.0;

/// One table's column widths.
#[derive(Debug, Clone)]
pub struct Columns {
    id: Id,
    pub widths: Vec<f32>,
}

impl Columns {
    /// The widths last set for table `id`, else `defaults`.
    pub fn load(
        ctx: &egui::Context,
        id: impl std::hash::Hash + std::fmt::Debug,
        defaults: &[f32],
    ) -> Self {
        let id = Id::new(("table-columns", id));
        let widths = ctx
            .data_mut(|d| d.get_persisted::<Vec<f32>>(id))
            .filter(|w| w.len() == defaults.len())
            .unwrap_or_else(|| defaults.to_vec());
        Self { id, widths }
    }

    fn store(&self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_persisted(self.id, self.widths.clone()));
    }

    /// Column `k`'s left edge from the table's left.
    pub fn left(&self, k: usize) -> f32 {
        self.widths[..k.min(self.widths.len())].iter().sum()
    }

    /// All the columns' width.
    pub fn total(&self) -> f32 {
        self.widths.iter().sum()
    }

    /// Column `k`'s part of `row` (whose columns start at `x0`), less a 4-point margin each
    /// side; the last column reaches the row's right if `stretch_last`.
    pub fn cell(&self, row: Rect, x0: f32, k: usize, stretch_last: bool) -> Rect {
        let left = x0 + self.left(k) + 4.0;
        let right = if stretch_last && k + 1 == self.widths.len() {
            row.right().max(left)
        } else {
            x0 + self.left(k + 1) - 4.0
        };
        Rect::from_min_max(pos2(left, row.top()), pos2(right.max(left), row.bottom()))
    }

    /// The header on `rect` (its columns from `x0`): each label, the sorted column's arrow
    /// (`sort`: column, ascending), a line at each column's right edge which can be dragged to
    /// change the column's width. Returns the column clicked.
    pub fn header(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        x0: f32,
        labels: &[&str],
        sort: Option<(usize, bool)>,
    ) -> Option<usize> {
        let clip = rect.intersect(ui.clip_rect());
        let p = ui.painter().with_clip_rect(clip);
        p.rect_filled(rect, 0.0, crate::theme::gray(0xd8));
        let mut clicked = None;
        let colour = ui.visuals().text_color();
        for (k, label) in labels.iter().enumerate().take(self.widths.len()) {
            let (left, w) = (x0 + self.left(k), self.widths[k]);
            let r = Rect::from_min_size(pos2(left, rect.top()), vec2(w, rect.height()));
            let resp = ui.interact(
                r.intersect(clip),
                self.id.with(("header", k)),
                Sense::click(),
            );
            if resp.clicked() {
                clicked = Some(k);
            }
            let room = if sort.is_some_and(|s| s.0 == k) {
                14.0
            } else {
                0.0
            };
            let cell = Rect::from_min_max(
                pos2(left + 4.0, rect.top()),
                pos2((left + w - 4.0 - room).max(left + 4.0), rect.bottom()),
            );
            text_cell(ui, &p, cell, label, colour, self.id.with(("label", k)));
            if let Some((_, up)) = sort.filter(|s| s.0 == k) {
                p.text(
                    pos2(left + w - 6.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    if up { "▲" } else { "▼" },
                    egui::FontId::proportional(9.0),
                    crate::theme::gray(0x70),
                );
            }
            p.vline(
                left + w - 1.0,
                rect.y_range(),
                (1.0, crate::theme::gray(0xb0)),
            );
        }
        // The edges, over the labels so that they take the drag.
        let mut changed = false;
        for k in 0..self.widths.len().min(labels.len()) {
            let edge = x0 + self.left(k + 1);
            let r =
                Rect::from_center_size(pos2(edge - 1.0, rect.center().y), vec2(7.0, rect.height()));
            if !clip.intersects(r) {
                continue;
            }
            let resp = ui.interact(r.intersect(clip), self.id.with(("edge", k)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            }
            if resp.dragged() {
                let dx = resp.drag_delta().x;
                if dx != 0.0 {
                    self.widths[k] = (self.widths[k] + dx).max(MIN_WIDTH);
                    changed = true;
                }
            }
        }
        if changed {
            self.store(ui.ctx());
        }
        clicked
    }
}

/// A single line of `text` (line breaks as spaces) laid out to fit `width`, cut short with
/// "…"; and whether it was cut.
pub fn fit(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> (std::sync::Arc<egui::Galley>, bool) {
    let one: String = text
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect();
    let full = ui.fonts_mut(|f| f.layout_no_wrap(one.clone(), font.clone(), color));
    if full.size().x <= width {
        return (full, false);
    }
    let mut job = egui::text::LayoutJob::simple_singleline(one, font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    (ui.fonts_mut(|f| f.layout_job(job)), true)
}

/// `text` in `cell` (vertically centred), cut short with "…" when it doesn't fit; then, while
/// the pointer rests on it, the full text as a tooltip. Returns whether it was cut.
pub fn text_cell(
    ui: &egui::Ui,
    painter: &egui::Painter,
    cell: Rect,
    text: &str,
    color: Color32,
    id: Id,
) -> bool {
    if text.is_empty() || cell.width() <= 0.0 {
        return false;
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let (g, cut) = fit(ui, text, font, color, cell.width());
    painter
        .with_clip_rect(cell.intersect(painter.clip_rect()))
        .galley(
            pos2(cell.left(), cell.center().y - g.size().y / 2.0),
            g,
            color,
        );
    if cut {
        tooltip_when_resting(ui, cell.intersect(painter.clip_rect()), id, text);
    }
    cut
}

/// `text` as a tooltip at the pointer while it rests on `rect` (after the usual tooltip
/// delay).
pub fn tooltip_when_resting(ui: &egui::Ui, rect: Rect, id: Id, text: &str) {
    if !ui.rect_contains_pointer(rect) || ui.ctx().dragged_id().is_some() {
        return;
    }
    let delay = ui.style().interaction.tooltip_delay;
    let still = ui.input(|i| i.pointer.time_since_last_movement());
    if still < delay {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f32(delay - still));
        return;
    }
    egui::Tooltip::always_open(
        ui.ctx().clone(),
        ui.layer_id(),
        id,
        egui::PopupAnchor::Pointer,
    )
    .show(|ui| {
        ui.label(text);
    });
}

/// A selectable label for a row's first cell, ending at `right` (cut short with "…" if
/// needed); and whether it was cut (callers show the full text as its tooltip then).
pub fn selectable_cell(
    ui: &mut egui::Ui,
    selected: bool,
    text: &str,
    right: f32,
) -> (egui::Response, bool) {
    let avail = (right - ui.cursor().left()).max(MIN_WIDTH);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let full = ui
        .fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, Color32::BLACK))
        .size()
        .x;
    let cut = full + 2.0 * ui.spacing().button_padding.x > avail;
    let r = ui
        .scope(|ui| {
            ui.set_max_width(avail);
            ui.add(egui::Button::selectable(selected, text).truncate())
        })
        .inner;
    (r, cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_edges_and_cells() {
        let ctx = egui::Context::default();
        let c = Columns::load(&ctx, "t", &[100.0, 50.0, 80.0]);
        assert_eq!(
            (c.left(0), c.left(1), c.left(2), c.total()),
            (0.0, 100.0, 150.0, 230.0)
        );
        let row = Rect::from_min_max(pos2(10.0, 0.0), pos2(400.0, 18.0));
        let r = c.cell(row, 10.0, 1, false);
        assert_eq!((r.left(), r.right()), (114.0, 156.0));
        // The last column can reach the row's end.
        assert_eq!(c.cell(row, 10.0, 2, true).right(), 400.0);
        // Widths set before are kept for the same table (and only for the same columns).
        let mut c2 = c.clone();
        c2.widths[0] = 140.0;
        c2.store(&ctx);
        assert_eq!(
            Columns::load(&ctx, "t", &[100.0, 50.0, 80.0]).widths[0],
            140.0
        );
        assert_eq!(
            Columns::load(&ctx, "t", &[100.0, 50.0]).widths,
            vec![100.0, 50.0]
        );
    }

    #[test]
    fn long_text_is_cut_with_an_ellipsis() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let (g, cut) = fit(ui, "short", font.clone(), Color32::BLACK, 200.0);
            assert!(!cut && g.text() == "short");
            let (g, cut) = fit(
                ui,
                "a rather long library item name",
                font,
                Color32::BLACK,
                60.0,
            );
            assert!(cut, "{} {:?}", g.text(), g.size());
            assert!(g.size().x <= 60.5 && g.rows.len() == 1);
        });
        out.textures_delta.clear();
    }
}
