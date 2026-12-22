//! The Output panel (Window ▸ Output, F2) and the Compiler Errors panel (Window ▸ Compiler Errors,
//! Alt+F2), as legacy 5.5 has them.

use crate::actions::{self, Fold, FoldView};

/// What the Output panel's menu asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputAct {
    /// Save to File…: pick a file for the panel's text.
    Save,
}

/// The Output panel: text kept across scripts and test movies until cleared.
#[derive(Debug, Default)]
pub struct OutputPanel {
    pub text: String,
    /// Find: the text looked for (matches highlighted).
    pub find: String,
    /// Filter Level ▸ None: what a test movie says is dropped (else Verbose).
    pub quiet: bool,
    /// Word Wrap (off: long lines scroll sideways).
    pub no_wrap: bool,
    /// Find Again: the match last selected (its byte offset).
    hit: Option<usize>,
    /// Find…: the Find field to take the keyboard.
    focus_find: bool,
    /// Find Again was chosen: the match is selected and scrolled to once.
    jump: bool,
    /// The collapsed regions (chars of `text`) and the text they were made in, which new output
    /// comes after.
    folds: Vec<(usize, usize)>,
    fold_text: String,
    /// What to select (chars of `text`) once its regions have changed.
    set_sel: Option<(usize, usize)>,
}

/// The right-click menu's folding: as the Actions panel's Code Collapse.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Folding {
    Collapse(Fold),
    Expand,
    ExpandAll,
}

impl OutputPanel {
    /// A script's or a test movie's output: after the existing text, or instead of it when
    /// the script cleared the panel.
    pub fn take(&mut self, out: &str, cleared: bool) {
        if cleared {
            self.text.clear();
        }
        self.text.push_str(out);
        let n = self.text.len();
        ide_player::keep_latest(&mut self.text);
        if self.text.len() < n {
            self.hit = None;
            self.folds.clear();
        }
    }

    /// A JavaScript error, as legacy 5.5 writes one into the panel.
    pub fn script_error(&mut self, stem: &str, e: &str) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
        }
        self.text += &format!("The following JavaScript error(s) occurred:\n\n{stem}: {e}\n");
    }

    /// Find Again: the next match after the one selected, from the top again.
    fn find_again(&mut self) {
        let from = self.hit.map_or(0, |h| {
            h + self.text[h..].chars().next().map_or(0, char::len_utf8)
        });
        self.hit = self.text[from.min(self.text.len())..]
            .find(self.find.as_str())
            .map(|i| i + from)
            .or_else(|| self.text.find(self.find.as_str()));
        self.jump = self.hit.is_some();
        // One inside a collapsed region: expanded.
        if let Some(h) = self.hit {
            let a = actions::char_of(&self.text, h);
            let b = a + self.find.chars().count();
            self.folds.retain(|&(s, e)| !(s < b && e > a));
        }
    }

    /// Collapses or expands, with `sel` (chars of the text) selected.
    fn fold(&mut self, what: Folding, sel: (usize, usize)) {
        match what {
            Folding::Collapse(kind) => {
                let byte = |c| {
                    let at = self.text.char_indices().nth(c);
                    at.map_or(self.text.len(), |(i, _)| i)
                };
                let (a, b) = (byte(sel.0), byte(sel.1));
                for r in actions::fold_regions(&self.text, a, b, kind) {
                    actions::add_fold(&mut self.folds, r);
                }
                self.fold_text = self.text.clone();
            }
            Folding::Expand => actions::expand(&mut self.folds, sel, false),
            Folding::ExpandAll => actions::expand(&mut self.folds, sel, true),
        }
        self.set_sel = Some(sel);
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<OutputAct> {
        let mut out = None;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Find").weak());
            let r = ui.add(egui::TextEdit::singleline(&mut self.find).desired_width(160.0));
            if std::mem::take(&mut self.focus_find) {
                r.request_focus();
            }
            if r.changed() {
                self.hit = None;
            }
            let n = if self.find.is_empty() {
                0
            } else {
                self.text.matches(self.find.as_str()).count()
            };
            if !self.find.is_empty() {
                ui.weak(format!("{n} found"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Legacy 5.5's panel menu (MENU 45).
                crate::icons::menu_button(ui, crate::icons::Icon::PanelMenu, "Panel menu", |ui| {
                    if ui
                        .add(egui::Button::new("Word Wrap").selected(!self.no_wrap))
                        .clicked()
                    {
                        self.no_wrap = !self.no_wrap;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(self.text.clone());
                        ui.close();
                    }
                    if ui.button("Clear").clicked() {
                        self.text.clear();
                        self.hit = None;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Find…").clicked() {
                        self.focus_find = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(n > 0, egui::Button::new("Find Again"))
                        .clicked()
                    {
                        self.find_again();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Save to File…").clicked() {
                        out = Some(OutputAct::Save);
                        ui.close();
                    }
                    // Printing isn't SplashCraft's.
                    ui.add_enabled(false, egui::Button::new("Print…"));
                    ui.separator();
                    ui.menu_button("Filter Level", |ui| {
                        if ui.selectable_label(self.quiet, "None").clicked() {
                            self.quiet = true;
                            ui.close();
                        }
                        if ui.selectable_label(!self.quiet, "Verbose").clicked() {
                            self.quiet = false;
                            ui.close();
                        }
                    });
                });
            });
        });
        // Cleared since: the regions are gone.
        if !self.folds.is_empty() && !self.text.starts_with(&self.fold_text) {
            self.folds.clear();
        }
        let fview = FoldView::new(&self.text, &self.folds);
        let label_bg = crate::theme::gray(0xb4);
        let find = self.find.clone();
        let no_wrap = self.no_wrap;
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
            let mut job = egui::text::LayoutJob::default();
            let font = egui::FontId::monospace(12.0);
            let plain = egui::TextFormat::simple(font.clone(), ui.visuals().text_color());
            let hit = egui::TextFormat {
                background: ui.visuals().selection.bg_fill,
                ..plain.clone()
            };
            let t = text.as_str();
            let mut at = 0;
            if !find.is_empty() {
                for (i, m) in t.match_indices(find.as_str()) {
                    job.append(&t[at..i], 0.0, plain.clone());
                    job.append(m, 0.0, hit.clone());
                    at = i + m.len();
                }
            }
            job.append(&t[at..], 0.0, plain);
            actions::mark_labels(&mut job, &fview.labels, label_bg);
            job.wrap.max_width = if no_wrap { f32::INFINITY } else { wrap };
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let scroll = if self.no_wrap {
            egui::ScrollArea::both()
        } else {
            egui::ScrollArea::vertical()
        };
        let hit = std::mem::take(&mut self.jump)
            .then_some(self.hit)
            .flatten()
            .map(|h| (h, self.find.len()));
        scroll
            .auto_shrink([false, false])
            .stick_to_bottom(hit.is_none())
            .show(ui, |ui| {
                let folds_w = if self.folds.is_empty() { 0.0 } else { 12.0 };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (gutter, _) =
                        ui.allocate_exact_size(egui::vec2(folds_w, 1.0), egui::Sense::hover());
                    let mut view = fview.text.as_str();
                    let id = egui::Id::new("output panel text");
                    let was = actions::kept_selection(ui, id);
                    let mut te = egui::TextEdit::multiline(&mut view)
                        .id(id)
                        .desired_width(f32::INFINITY)
                        .layouter(&mut layouter)
                        .frame(egui::Frame::NONE)
                        .show(ui);
                    actions::keep_selection(ui, &mut te, was);
                    let line_h = ui.fonts_mut(|f| f.row_height(&egui::FontId::monospace(12.0)));
                    // What is selected, in the text itself.
                    let sel = te.cursor_range.map_or((0, 0), |r| {
                        let [a, b] = r.sorted_cursors();
                        let a = fview.to_full(a.index.0, false);
                        (a, fview.to_full(b.index.0, true).max(a))
                    });
                    let selected = (sel.0 < sel.1).then(|| {
                        let t = self.text.chars().skip(sel.0).take(sel.1 - sel.0);
                        t.collect::<String>()
                    });
                    // Copied with the keys: the collapsed text, not its label.
                    if !self.folds.is_empty()
                        && te.response.has_focus()
                        && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
                        && let Some(t) = &selected
                    {
                        ui.ctx().copy_text(t.clone());
                    }
                    let place = (gutter.center().x, te.galley_pos);
                    if let Some(k) =
                        actions::fold_marks(ui, id, place, &te.galley, &fview, (folds_w, line_h))
                    {
                        self.set_sel = Some(self.folds.remove(k));
                    }
                    // Right-click: Copy, Clear, Find…, Find Again, and folding.
                    let found = !self.find.is_empty() && self.text.contains(self.find.as_str());
                    te.response.context_menu(|ui| {
                        if ui.button("Copy").clicked() {
                            ui.ctx()
                                .copy_text(selected.clone().unwrap_or_else(|| self.text.clone()));
                            ui.close();
                        }
                        if ui.button("Clear").clicked() {
                            self.text.clear();
                            self.hit = None;
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Find…").clicked() {
                            self.focus_find = true;
                            ui.close();
                        }
                        if ui
                            .add_enabled(found, egui::Button::new("Find Again"))
                            .clicked()
                        {
                            self.find_again();
                            ui.close();
                        }
                        ui.separator();
                        for (label, what) in [
                            ("Collapse Selection", Folding::Collapse(Fold::Selection)),
                            (
                                "Collapse Outside Selection",
                                Folding::Collapse(Fold::Outside),
                            ),
                            ("Expand Selection", Folding::Expand),
                            ("Expand All", Folding::ExpandAll),
                        ] {
                            if ui.button(label).clicked() {
                                self.fold(what, sel);
                                ui.close();
                            }
                        }
                    });
                    // Find Again: the match selected, scrolled to; a region collapsed or
                    // expanded: the selection where it is now.
                    let start = hit.map(|(at, len)| {
                        let a = actions::char_of(&self.text, at);
                        let n = self.find[..len.min(self.find.len())].chars().count();
                        (a, a + n)
                    });
                    if let Some((a, b)) = start.or_else(|| self.set_sel.take()) {
                        let now = FoldView::new(&self.text, &self.folds);
                        let a = egui::text::CCursor::new(now.to_view(a));
                        let b = egui::text::CCursor::new(now.to_view(b));
                        let mut st = te.state.clone();
                        st.cursor
                            .set_char_range(Some(egui::text::CCursorRange::two(a, b)));
                        st.store(ui.ctx(), id);
                        te.response.request_focus();
                        if start.is_some() {
                            let r = te.galley.pos_from_cursor(a);
                            ui.scroll_to_rect(
                                r.translate(te.galley_pos.to_vec2()),
                                Some(egui::Align::Center),
                            );
                        }
                    }
                });
            });

        out
    }
}

/// One Compiler Errors row.
#[derive(Debug, Clone, PartialEq)]
pub struct CompilerError {
    /// "Scene 1, Layer 'Actions', Frame 1, Line 3" (AS3), "Scene=Scene 1, layer=Layer 1,
    /// frame=1, Line 2" (AS2), or a file and line.
    pub location: String,
    pub description: String,
    pub warning: bool,
    /// Its script, when there is one to go to, and the line in it.
    pub source: Option<ide_publish::Source>,
    pub line: Option<u32>,
}

/// The Compiler Errors panel: the last publish's errors and warnings, as legacy 5.5's: Location and
/// Description, the Go To Source / Previous / Next and Clear buttons, and the Show Errors and Show
/// Warnings toggles with their counts.
#[derive(Debug, Default)]
pub struct CompilerErrors {
    entries: Vec<CompilerError>,
    selected: Option<usize>,
    hide_errors: bool,
    hide_warnings: bool,
}

/// What the Compiler Errors panel asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum ErrorsAct {
    /// Go to Source: this script, at this line (1-based).
    GoTo(ide_publish::Source, Option<u32>),
}

/// What a row's menu or the toolbar asked for.
#[derive(Clone, Copy, PartialEq)]
enum Do {
    Source,
    Previous,
    Next,
    Clear,
}

impl CompilerErrors {
    /// A publish's messages, in `order` (the panel's: timeline order, see the app), the first
    /// selected, as legacy 5.5 shows them.
    pub fn set(&mut self, entries: Vec<CompilerError>) {
        self.entries = entries;
        self.selected = (!self.entries.is_empty()).then_some(0);
    }

    #[cfg(test)]
    pub fn entries(&self) -> &[CompilerError] {
        &self.entries
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.selected = None;
    }

    /// The rows shown: errors and warnings unless their toggle is off.
    fn shown(&self) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&i| {
                let w = self.entries[i].warning;
                !(w && self.hide_warnings || !w && self.hide_errors)
            })
            .collect()
    }

    /// The selected row's place among the shown rows.
    fn at(&self, shown: &[usize]) -> Option<usize> {
        self.selected
            .and_then(|s| shown.iter().position(|&i| i == s))
    }

    /// Go To Previous / Next: the row before or after the selected one (none past the ends),
    /// selected and its source shown.
    fn step(&mut self, forward: bool) -> Option<ErrorsAct> {
        let shown = self.shown();
        let at = self.at(&shown);
        let to = match (at, forward) {
            (None, _) => *shown.first()?,
            (Some(a), true) => *shown.get(a + 1)?,
            (Some(a), false) => *shown.get(a.checked_sub(1)?)?,
        };
        self.selected = Some(to);
        self.go_to(to)
    }

    fn go_to(&self, i: usize) -> Option<ErrorsAct> {
        let e = self.entries.get(i)?;
        e.source.clone().map(|s| ErrorsAct::GoTo(s, e.line))
    }

    fn act(&mut self, what: Do) -> Option<ErrorsAct> {
        match what {
            Do::Source => self.selected.and_then(|i| self.go_to(i)),
            Do::Previous => self.step(false),
            Do::Next => self.step(true),
            Do::Clear => {
                self.clear();
                None
            }
        }
    }

    /// Which of Go To Source, Previous and Next can be used now.
    fn can(&self) -> (bool, bool, bool) {
        let shown = self.shown();
        let at = self.at(&shown);
        let source = at.is_some_and(|a| self.entries[shown[a]].source.is_some());
        let prev = at.is_some_and(|a| a > 0);
        let next = match at {
            Some(a) => a + 1 < shown.len(),
            None => !shown.is_empty(),
        };
        (source, prev, next)
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<ErrorsAct> {
        use crate::icons::{self, Icon};
        let mut out = None;
        let mut todo: Option<Do> = None;
        let sel = self.selected.and_then(|i| self.entries.get(i)).cloned();
        let shown = self.shown();
        let (can_source, can_prev, can_next) = self.can();
        let any = !shown.is_empty();
        // The toolbar at the top right, and the panel menu: the row menu's items, as legacy 5.5
        // shows it (not its resource MENU 234).
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                icons::menu_button(ui, Icon::PanelMenu, "Panel menu", |ui| {
                    if ui
                        .add_enabled(sel.is_some(), egui::Button::new("Copy"))
                        .clicked()
                        && let Some(e) = &sel
                    {
                        ui.ctx()
                            .copy_text(format!("{}\t{}\n", e.location, e.description));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Clear").clicked() {
                        todo = Some(Do::Clear);
                        ui.close();
                    }
                    ui.separator();
                    for (label, on, what) in [
                        ("Go to Source", can_source, Do::Source),
                        ("Go to Previous", can_prev, Do::Previous),
                        ("Go to Next", can_next, Do::Next),
                    ] {
                        if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                            todo = Some(what);
                            ui.close();
                        }
                    }
                });
                for (icon, on, tip, what) in [
                    (Icon::Close, any, "Clear", Do::Clear),
                    (Icon::ArrowRight, can_next, "Go To Next", Do::Next),
                    (Icon::ArrowLeft, can_prev, "Go To Previous", Do::Previous),
                    (Icon::ArrowUp, can_source, "Go To Source", Do::Source),
                ] {
                    if icons::small_button(ui, icon, false, on)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        todo = Some(what);
                    }
                }
            });
        });
        // The Show Errors and Show Warnings toggles with their counts, at the bottom.
        let errors = self.entries.iter().filter(|e| !e.warning).count();
        let warnings = self.entries.len() - errors;
        egui::Panel::bottom(ui.id().with("compiler-errors-status"))
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if toggle(ui, false, !self.hide_errors, &format!("{errors} Error(s)"))
                        .on_hover_text("Show Errors")
                        .clicked()
                    {
                        self.hide_errors = !self.hide_errors;
                    }
                    if toggle(
                        ui,
                        true,
                        !self.hide_warnings,
                        &format!("{warnings} Warning(s)"),
                    )
                    .on_hover_text("Show Warnings")
                    .clicked()
                    {
                        self.hide_warnings = !self.hide_warnings;
                    }
                });
            });
        // Location and Description: the header's column edges can be dragged; a cell too
        // narrow for its text ends in "…", the full text as a tooltip.
        let mut cols = crate::table::Columns::load(ui.ctx(), "compiler errors", &[200.0, 400.0]);
        let row_h = ui.spacing().interact_size.y;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(cols.total());
                let w = ui.available_width();
                let (head, _) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::hover());
                cols.header(ui, head, head.left(), &["Location", "Description"], None);
                for (n, &i) in shown.iter().enumerate() {
                    let e = &self.entries[i];
                    let (rect, r) =
                        ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
                    let sel = self.selected == Some(i);
                    let color = if sel {
                        ui.painter()
                            .rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
                        ui.visuals().selection.stroke.color
                    } else {
                        if n % 2 == 1 {
                            ui.painter()
                                .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                        }
                        ui.visuals().text_color()
                    };
                    for (k, t) in [&e.location, &e.description].into_iter().enumerate() {
                        crate::table::text_cell(
                            ui,
                            ui.painter(),
                            cols.cell(rect, rect.left(), k, true),
                            t,
                            color,
                            egui::Id::new(("compiler-error-cell", i, k)),
                        );
                    }
                    if r.clicked() || r.secondary_clicked() {
                        self.selected = Some(i);
                    }
                    // Double-click: Go to Source, as in legacy 5.5.
                    if r.double_clicked() {
                        out = self.go_to(i);
                    }
                    // The row's menu (legacy 5.5's MENU 235).
                    let row = format!("{}\t{}\n", e.location, e.description);
                    r.context_menu(|ui| {
                        if ui.button("Copy").clicked() {
                            ui.ctx().copy_text(row.clone());
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Clear").clicked() {
                            todo = Some(Do::Clear);
                            ui.close();
                        }
                        ui.separator();
                        for (label, on, what) in [
                            ("Go to Source", can_source, Do::Source),
                            ("Go to Previous", can_prev, Do::Previous),
                            ("Go to Next", can_next, Do::Next),
                        ] {
                            if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                                todo = Some(what);
                                ui.close();
                            }
                        }
                    });
                }
            });
        if let Some(what) = todo {
            out = self.act(what).or(out);
        }
        out
    }
}

/// A Show Errors (red dot) or Show Warnings (yellow triangle) toggle and its count: pale
/// while off.
fn toggle(ui: &mut egui::Ui, warning: bool, on: bool, text: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(12.0),
        ui.visuals().text_color(),
    );
    let size = egui::vec2(18.0 + galley.size().x + 4.0, 18.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(rect, 2.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let c = rect.left_center() + egui::vec2(8.0, 0.0);
    let fade = |c: egui::Color32| if on { c } else { c.gamma_multiply(0.4) };
    if warning {
        let pts = vec![
            c + egui::vec2(0.0, -6.0),
            c + egui::vec2(6.5, 5.0),
            c + egui::vec2(-6.5, 5.0),
        ];
        p.add(egui::Shape::convex_polygon(
            pts,
            fade(egui::Color32::from_rgb(240, 196, 40)),
            egui::Stroke::new(1.0, fade(egui::Color32::from_rgb(150, 110, 0))),
        ));
        p.text(
            c + egui::vec2(0.0, 1.0),
            egui::Align2::CENTER_CENTER,
            "!",
            egui::FontId::proportional(9.0),
            fade(egui::Color32::BLACK),
        );
    } else {
        p.circle(
            c,
            6.0,
            fade(egui::Color32::from_rgb(220, 30, 30)),
            egui::Stroke::new(1.0, fade(egui::Color32::from_rgb(120, 0, 0))),
        );
    }
    p.galley(
        egui::pos2(rect.left() + 18.0, rect.center().y - galley.size().y / 2.0),
        galley,
        ui.visuals().text_color(),
    );
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(n: u32) -> ide_publish::Source {
        ide_publish::Source::Frame {
            timeline: ide_model::TimelineRef::Scene(0),
            layer: 0,
            frame: n,
        }
    }

    fn row(location: &str, n: u32, warning: bool) -> CompilerError {
        CompilerError {
            source: Some(frame(n)),
            line: Some(3),
            location: location.into(),
            description: "d".into(),
            warning,
        }
    }

    /// Collapsing in the Output panel, as legacy 5.5's: the region is its label, new output comes
    /// after it, clearing the panel forgets it.
    #[test]
    fn output_folds_as_legacy() {
        let mut p = OutputPanel::default();
        let text: String = (1..8)
            .map(|i| format!("line {i} of the output\n"))
            .collect();
        p.take(&text, false);
        let view = |p: &OutputPanel| FoldView::new(&p.text, &p.folds).text;
        let at = |t: &str| text.find(t).unwrap();
        let sel = (at("line 2"), at("line 4") + "line 4 of the".len());
        p.fold(Folding::Collapse(Fold::Selection), sel);
        assert!(view(&p).starts_with("line 1 of the output\nline 2... output\nline 5"));
        p.take("one more line\n", false);
        let ctx = egui::Context::default();
        let show = |p: &mut OutputPanel| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                p.show(ui);
            });
            out.textures_delta.clear();
        };
        show(&mut p);
        assert!(view(&p).ends_with("output\none more line\n"));
        assert_eq!(p.folds.len(), 1);
        // Find Again goes into it.
        p.find = "line 3".into();
        p.find_again();
        assert!(p.folds.is_empty());
        p.fold(Folding::Collapse(Fold::Outside), sel);
        assert_eq!(p.folds.len(), 2);
        p.fold(Folding::ExpandAll, sel);
        assert_eq!(view(&p), p.text);
        p.fold(Folding::Collapse(Fold::Selection), sel);
        p.fold(Folding::Expand, sel);
        assert!(p.folds.is_empty());
        p.fold(Folding::Collapse(Fold::Selection), sel);
        p.take("new\n", true);
        show(&mut p);
        assert_eq!(view(&p), "new\n");
    }

    /// Legacy 5.5's Compiler Errors: the first row selected, Next and Previous stop at the ends,
    /// the toggles hide rows and grey every button, Clear empties it.
    #[test]
    fn navigation_and_toggles_as_legacy() {
        let mut p = CompilerErrors::default();
        p.set(vec![
            row("Scene 1, Layer 'More', Frame 1, Line 1", 0, false),
            row("Scene 1, Layer 'Actions', Frame 1, Line 3", 1, false),
            row("Scene=Scene 1, layer=Layer 1, frame=2, Line 4", 2, true),
        ]);
        assert_eq!(p.selected, Some(0));
        assert_eq!(p.can(), (true, false, true));
        assert_eq!(p.act(Do::Next), Some(ErrorsAct::GoTo(frame(1), Some(3))));
        assert!(p.act(Do::Next).is_some());
        assert_eq!(p.selected, Some(2));
        assert_eq!(p.can(), (true, true, false));
        assert_eq!(p.act(Do::Next), None);
        assert_eq!(p.selected, Some(2));
        // Warnings hidden: the selected warning isn't shown; Next starts from the top.
        p.hide_warnings = true;
        assert_eq!(p.shown(), vec![0, 1]);
        assert_eq!(p.can(), (false, false, true));
        p.hide_errors = true;
        assert_eq!(p.can(), (false, false, false));
        p.hide_errors = false;
        p.hide_warnings = false;
        assert_eq!(
            p.act(Do::Previous),
            Some(ErrorsAct::GoTo(frame(1), Some(3)))
        );
        p.act(Do::Clear);
        assert!(p.entries.is_empty());
        assert_eq!(p.can(), (false, false, false));
    }
}
