//! The panels' places: tabs, icons and flyouts, and what each shows.

use crate::*;

/// The panel dock's tabs, in order: the tab's title, its Window menu item, its dock icon's
/// tooltip.
pub(crate) const PANEL_TABS: &[(&str, &str, &str)] = &[
    ("PROPERTIES", "Properties", "Properties"),
    ("LIBRARY", "Library", "Library"),
    ("HISTORY", "Other Panels ▸ History", "History"),
    ("COLOR", "Color", "Color"),
    ("SWATCHES", "Swatches", "Swatches"),
    ("ALIGN", "Align", "Align"),
    ("INFO", "Info", "Info"),
    ("TRANSFORM", "Transform", "Transform"),
    ("SCENE", "Other Panels ▸ Scene", "Scene"),
    (
        "ACCESSIBILITY",
        "Other Panels ▸ Accessibility",
        "Accessibility",
    ),
    ("MOVIE EXPLORER", "Movie Explorer", "Movie Explorer"),
    ("COMPONENTS", "Components", "Components"),
    (
        "COMPONENT INSPECTOR",
        "Component Inspector",
        "Component Inspector",
    ),
    ("CODE SNIPPETS", "Code Snippets", "Code Snippets"),
    ("STRINGS", "Other Panels ▸ Strings", "Strings"),
    ("MOTION PRESETS", "Motion Presets", "Motion Presets"),
    ("ACTIONS", "Actions", "Actions"),
    ("PROJECT", "Project", "Project"),
    ("FILES", "Files", "Files"),
    ("SCRIPTS", "Scripts", "Scripts"),
    ("BEHAVIORS", "Behaviors", "Behaviors"),
    ("SWF CONTENTS", "SWF Contents", "SWF Contents"),
    ("MANUALS", "Other Panels ▸ Manuals", "Manuals"),
];

/// The Project panel's index in `PANEL_TABS`.
pub(crate) const PROJECT_TAB: usize = 17;

/// The Files and Scripts panels' indices in `PANEL_TABS`.
pub(crate) const FILES_TAB: usize = 18;

pub(crate) const SCRIPTS_TAB: usize = 19;

/// The SWF Contents panel's index in `PANEL_TABS`.
pub(crate) const SWF_TAB: usize = 21;

/// The Manuals panel's index in `PANEL_TABS`.
pub(crate) const MANUALS_TAB: usize = 22;

/// A Library panel's document menu and pin.
#[derive(Debug, Clone, Default)]
pub(crate) struct LibState {
    /// The document picked in its menu (window group), else the active one's.
    pub(crate) chosen: Option<u64>,
    /// Pinned: the document it keeps showing whichever is active.
    pub(crate) pinned: Option<u64>,
    /// The active document when it was last drawn: another one gives up `chosen` (an
    /// unpinned panel follows the active document).
    pub(crate) active: u64,
    /// The document drawn last (another one's preview is made again).
    pub(crate) shown: u64,
}

/// One of the buttons right of the Library panel's document menu: a small square with a
/// drawn icon, shown pressed when `on`.
pub(crate) fn lib_header_button(
    ui: &mut egui::Ui,
    on: bool,
    tip: &str,
    paint: fn(&egui::Painter, egui::Rect, egui::Color32),
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(20.0, 18.0), egui::Sense::click());
    let resp = resp.on_hover_text(tip);
    let v = ui.style().interact_selectable(&resp, on);
    if on || resp.hovered() {
        ui.painter().rect_filled(r.shrink(1.0), 2.0, v.weak_bg_fill);
    }
    paint(ui.painter(), r.shrink(4.0), v.fg_stroke.color);
    resp
}

/// The pin: a head, a crossbar and a needle, leaning.
pub(crate) fn paint_pin(p: &egui::Painter, r: egui::Rect, c: egui::Color32) {
    let at = |x: f32, y: f32| r.min + egui::vec2(x * r.width(), y * r.height());
    let s = egui::Stroke::new(1.3, c);
    p.line_segment([at(0.45, 0.05), at(0.95, 0.55)], s);
    p.line_segment([at(0.55, 0.15), at(0.85, 0.45)], egui::Stroke::new(3.0, c));
    p.line_segment([at(0.3, 0.3), at(0.7, 0.7)], s);
    p.line_segment([at(0.5, 0.5), at(0.05, 0.95)], s);
}

/// New library panel: a panel with an arrow into it.
pub(crate) fn paint_new_panel(p: &egui::Painter, r: egui::Rect, c: egui::Color32) {
    let s = egui::Stroke::new(1.2, c);
    let at = |x: f32, y: f32| r.min + egui::vec2(x * r.width(), y * r.height());
    p.rect_stroke(
        egui::Rect::from_min_max(at(0.3, 0.0), at(1.0, 0.75)),
        0.0,
        s,
        egui::StrokeKind::Inside,
    );
    p.line_segment([at(0.0, 0.85), at(0.6, 0.85)], s);
    p.line_segment([at(0.6, 0.85), at(0.45, 0.7)], s);
    p.line_segment([at(0.6, 0.85), at(0.45, 1.0)], s);
}

/// The History panel: done steps, then undone ones greyed. Clicking a step undoes or redoes
/// to just after it; returns how many steps should then be done.
/// What the History panel asks for.
pub(crate) enum HistoryAct {
    UndoTo(usize),
    /// Replay Steps: the selected steps' JSFL run again.
    Replay,
    /// Clear History.
    Clear,
    /// Copy Steps: the done steps' JSFL to the clipboard.
    Copy,
    /// Save As Command: the done steps' JSFL as a saved command.
    SaveAs,
}

/// The History panel's selected steps (indices of done steps) and the Shift-click anchor.
#[derive(Debug, Default)]
pub(crate) struct StepSelection {
    pub(crate) steps: std::collections::BTreeSet<usize>,
    pub(crate) anchor: Option<usize>,
    /// The list they are in (document; with Object-level Undo its timeline too), and how many
    /// steps had gone from its front.
    list: Option<(u64, Option<ide_model::TimelineRef>)>,
    dropped: usize,
    /// History ▸ View: 0 Default, 1 Arguments in Panel, 2 JavaScript in Panel, 3 Arguments
    /// in Tooltip, 4 JavaScript in Tooltip.
    pub(crate) view: u8,
}

impl StepSelection {
    /// A click on done step `i`: Ctrl (Cmd) toggles it, Shift selects from the anchor to it,
    /// else it alone.
    pub(crate) fn click(&mut self, i: usize, toggle: bool, range: bool) {
        if range {
            let a = self.anchor.unwrap_or(i);
            if !toggle {
                self.steps.clear();
            }
            self.steps.extend(a.min(i)..=a.max(i));
        } else if toggle {
            if !self.steps.remove(&i) {
                self.steps.insert(i);
            }
            self.anchor = Some(i);
        } else {
            self.steps = [i].into();
            self.anchor = Some(i);
        }
    }

    /// Keeps the selection on its steps: they move up when the oldest go (Undo levels), and
    /// another document's or timeline's list has none selected.
    pub(crate) fn follow(&mut self, s: &Session) {
        let h = &s.history;
        let dropped = h.position() - h.done().len();
        let list = Some((s.id, h.focused().cloned()));
        if self.list.is_some() && self.list != list {
            self.steps.clear();
            self.anchor = None;
        } else if let Some(gone) = dropped.checked_sub(self.dropped).filter(|&g| g > 0) {
            self.steps = (self.steps.iter())
                .filter_map(|i| i.checked_sub(gone))
                .collect();
            self.anchor = self.anchor.and_then(|i| i.checked_sub(gone));
        }
        (self.list, self.dropped) = (list, dropped);
        self.steps.retain(|&i| i < h.done().len());
    }

    /// The selected steps that are still done, in order.
    pub(crate) fn pick(&self, done: &[ide_command::Step]) -> Vec<ide_command::Step> {
        (self.steps.iter())
            .filter_map(|&i| done.get(i).cloned())
            .collect()
    }
}

pub(crate) fn history_panel(
    ui: &mut egui::Ui,
    s: &Session,
    sel: &mut StepSelection,
) -> Option<HistoryAct> {
    let mut act = None;
    let done = s.history.done();
    sel.follow(s);
    // Those with JSFL: the others can't be replayed, copied or saved.
    let picked = (sel.steps.iter())
        .filter(|&&i| done[i].jsfl.is_some())
        .count();
    let what = "The selected steps";
    ui.horizontal(|ui| {
        let any = !done.is_empty();
        // Legacy 5.5's Replay button, left of its Copy Steps and Save As Command buttons.
        if ui
            .add_enabled(picked > 0, egui::Button::new("Replay"))
            .on_hover_text("Replay the selected steps")
            .clicked()
        {
            act = Some(HistoryAct::Replay);
        }
        if ui
            .add_enabled(picked > 0, egui::Button::new("Copy Steps"))
            .on_hover_text(format!("{what}, as JSFL, to the clipboard"))
            .clicked()
        {
            act = Some(HistoryAct::Copy);
        }
        if ui
            .add_enabled(picked > 0, egui::Button::new("Save As Command…"))
            .on_hover_text(format!("{what}, as a command in the Commands menu"))
            .clicked()
        {
            act = Some(HistoryAct::SaveAs);
        }
        // The panel menu, legacy 5.5's (MENU 171, View 172).
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            icons::menu_button(ui, icons::Icon::PanelMenu, "Panel menu", |ui| {
                if ui
                    .add_enabled(picked > 0, egui::Button::new("Replay Steps"))
                    .clicked()
                {
                    act = Some(HistoryAct::Replay);
                    ui.close();
                }
                if ui
                    .add_enabled(picked > 0, egui::Button::new("Copy Steps"))
                    .clicked()
                {
                    act = Some(HistoryAct::Copy);
                    ui.close();
                }
                if ui
                    .add_enabled(picked > 0, egui::Button::new("Save As Command…"))
                    .clicked()
                {
                    act = Some(HistoryAct::SaveAs);
                    ui.close();
                }
                ui.separator();
                ui.menu_button("View", |ui| {
                    for (i, l) in [
                        "Default",
                        "Arguments in Panel",
                        "JavaScript in Panel",
                        "-",
                        "Arguments in Tooltip",
                        "JavaScript in Tooltip",
                    ]
                    .iter()
                    .filter(|l| **l != "-")
                    .enumerate()
                    {
                        if i == 3 {
                            ui.separator();
                        }
                        if ui
                            .add(egui::Button::new(*l).selected(sel.view == i as u8))
                            .clicked()
                        {
                            sel.view = i as u8;
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui
                    .add_enabled(
                        any || !s.history.undone().is_empty(),
                        egui::Button::new("Clear History"),
                    )
                    .clicked()
                {
                    act = Some(HistoryAct::Clear);
                    ui.close();
                }
            });
        });
    });
    ui.separator();
    let (toggle, range) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
    let undone = s.history.undone();
    let rows = 1 + done.len() + undone.len();
    let mut at = Vec::with_capacity(rows);
    let to = egui::ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            // The slider's path, left of the steps: a click or a drag there takes the document to
            // that step; a click on a step selects it (legacy 5.5).
            const PATH: f32 = 18.0;
            for row in 0..rows {
                // Where it began, the steps done, then those undone, greyed.
                let step = row.checked_sub(1).map(|i| match i.checked_sub(done.len()) {
                    None => (Some(i), &done[i]),
                    Some(k) => (None, &undone[undone.len() - 1 - k]),
                });
                let r = ui
                    .horizontal(|ui| {
                        ui.add_space(PATH);
                        let Some((i, step)) = step else {
                            return ui.weak("Opened");
                        };
                        // Steps with no JSFL equivalent are marked, as legacy 5.5 marks them.
                        // View: the step's arguments or its JavaScript in the panel or its
                        // tooltip.
                        let js = step.jsfl.as_deref().unwrap_or("");
                        let args = js
                            .find('(')
                            .and_then(|a| js.rfind(')').filter(|&b| b > a).map(|b| &js[a + 1..b]))
                            .unwrap_or("");
                        let shown = match sel.view {
                            1 if !args.is_empty() => format!("{} ({args})", step.label),
                            2 if !js.is_empty() => js.lines().last().unwrap_or(js).to_owned(),
                            _ => step.label.clone(),
                        };
                        let Some(i) = i else {
                            return ui.weak(shown);
                        };
                        let shown = if step.jsfl.is_some() {
                            shown
                        } else {
                            format!("{shown} ×")
                        };
                        let r = ui.selectable_label(sel.steps.contains(&i), shown);
                        if r.clicked() {
                            sel.click(i, toggle, range);
                        }
                        if step.jsfl.is_none() {
                            r.on_hover_text("Can't be saved as a command")
                        } else if sel.view == 3 && !args.is_empty() {
                            r.on_hover_text(args)
                        } else if sel.view == 4 {
                            r.on_hover_text(js)
                        } else {
                            r
                        }
                    })
                    .inner;
                at.push(r.rect.y_range());
            }
            let (first, last) = (at[0], at[rows - 1]);
            let left = ui.min_rect().left();
            let path = egui::Rect::from_x_y_ranges(left..=left + PATH, first.min..=last.max);
            let r = ui.interact(
                path,
                ui.id().with("history slider"),
                egui::Sense::click_and_drag(),
            );
            let x = left + 5.0;
            let grey = ui.visuals().weak_text_color();
            ui.painter().vline(
                x,
                first.center()..=last.center(),
                egui::Stroke::new(1.0, grey),
            );
            let y = at[done.len()].center();
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(x - 3.0, y - 5.0),
                    egui::pos2(x + 4.0, y - 5.0),
                    egui::pos2(x + 9.0, y),
                    egui::pos2(x + 4.0, y + 5.0),
                    egui::pos2(x - 3.0, y + 5.0),
                ],
                ui.visuals().text_color(),
                egui::Stroke::NONE,
            ));
            (r.clicked() || r.dragged())
                .then(|| r.interact_pointer_pos())
                .flatten()
                .map(|p| at.iter().filter(|b| p.y > b.max).count().min(rows - 1))
                .filter(|&n| n != done.len())
        })
        .inner;
    act.or(to.map(HistoryAct::UndoTo))
}

/// The panel dock between the stage and the panels (as in legacy 5.5's Essentials workspace): an
/// icon per panel; a click shows that panel's tab. Icons are painted (the UI font lacks most
/// symbols).
/// An icon column's flyout: its group of panels, the one shown, and where it opens.
#[derive(Debug, Clone)]
pub(crate) struct Flyout {
    pub(crate) group: Vec<dock::Pane>,
    pub(crate) shown: usize,
    /// The icon's rectangle (the flyout opens beside it).
    pub(crate) at: egui::Rect,
}

/// The dock's tabs drawn by the app.
pub(crate) struct Panes<'a> {
    pub(crate) app: &'a mut App,
    pub(crate) commands: &'a mut Vec<Command>,
}

impl egui_dock::TabViewer for Panes<'_> {
    type Tab = dock::Pane;

    fn id(&mut self, tab: &mut dock::Pane) -> egui::Id {
        match tab {
            dock::Pane::Icons(_) => egui::Id::new(("dock-icons", format!("{tab:?}"))),
            dock::Pane::Library(n) => egui::Id::new(("dock-library", *n)),
            _ => egui::Id::new(("dock-pane", tab.title())),
        }
    }

    fn title(&mut self, tab: &mut dock::Pane) -> egui::WidgetText {
        match tab {
            dock::Pane::Stage => egui::RichText::new(
                self.app
                    .session
                    .as_ref()
                    .map_or("Untitled".to_owned(), doc_label),
            )
            .size(11.0)
            .into(),
            dock::Pane::Swf(f) => egui::RichText::new(self.app.swf_panels.title(f).to_uppercase())
                .size(9.5)
                .strong()
                .into(),
            // Floating, the Tools panel has only a slim bar (legacy 5.5), so that its window can
            // narrow to one column of tools.
            dock::Pane::Tools if self.app.window_tabs.contains(tab) => "".into(),
            _ => egui::RichText::new(tab.title()).size(9.5).strong().into(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut dock::Pane) {
        self.app.pane_ui(ui, tab, self.commands);
    }

    fn on_tab_button(&mut self, tab: &mut dock::Pane, response: &egui::Response) {
        // Double-clicking a tab collapses its group (again: expands it), as in legacy 5.5.
        if response.double_clicked() {
            self.app.toggle_collapse = Some(tab.clone());
        }
        // The tab being dragged (Ctrl held when it's let go keeps it from docking).
        if response.dragged() {
            self.app.dragging_tab = Some(tab.clone());
        }
    }

    fn is_closeable(&self, tab: &dock::Pane) -> bool {
        // A floating window's panels close with their tab's ✕ (docked ones through the Window menu
        // or the tab's menu, as in legacy 5.5).
        !matches!(tab, dock::Pane::Stage | dock::Pane::Icons(_))
            && self.app.window_tabs.contains(tab)
    }

    fn on_close(
        &mut self,
        tab: &mut dock::Pane,
    ) -> egui_dock::widgets::tab_viewer::OnCloseResponse {
        if *tab == dock::Pane::Tools {
            self.app.tools_hidden = true;
        }
        egui_dock::widgets::tab_viewer::OnCloseResponse::Close
    }

    fn context_menu(
        &mut self,
        ui: &mut egui::Ui,
        tab: &mut dock::Pane,
        _path: egui_dock::NodePath,
    ) {
        if let dock::Pane::Icons(groups) = tab {
            if ui.button("Expand Panels").clicked() {
                self.app.expand_icons = Some(groups.clone());
                ui.close();
            }
        } else if !matches!(tab, dock::Pane::Stage) {
            if ui.button("Collapse to Icons").clicked() {
                self.app.collapse_pane = Some(tab.clone());
                ui.close();
            }
            // Legacy 5.5's panel menus end with Help, Close and Close Group.
            ui.separator();
            // Help: SplashCraft Help at the panel's section (its top if it has none).
            if ui.button("Help").clicked() {
                let at = help::panel_section(&tab.title());
                self.app.help.open_at(at.as_deref());
                ui.close();
            }
            if ui.button("Close").clicked() {
                self.app.close_pane = Some(tab.clone());
                ui.close();
            }
            if ui.button("Close Group").clicked() {
                self.app.close_group = Some(tab.clone());
                ui.close();
            }
        }
    }

    fn allowed_in_windows(&self, tab: &mut dock::Pane) -> bool {
        !matches!(tab, dock::Pane::Stage | dock::Pane::Icons(_))
    }

    fn clear_background(&self, tab: &dock::Pane) -> bool {
        !matches!(tab, dock::Pane::Stage | dock::Pane::Icons(_))
    }

    fn scroll_bars(&self, _tab: &dock::Pane) -> [bool; 2] {
        [false, false]
    }
}

/// A panel's icon in an icon column (`PANEL_TABS` index `t`), as legacy 5.5 draws them (the Color
/// panel's is its palette). Returns its response (a click opens the panel).
pub(crate) fn panel_icon(ui: &mut egui::Ui, t: usize, open: bool) -> egui::Response {
    use egui::{Rect, Sense, Vec2, pos2};
    use icons::Icon as I;
    // `PANEL_TABS` order.
    const ICONS: [I; 18] = [
        I::PanelProperties,
        I::PanelLibrary,
        I::PanelHistory,
        I::PanelColor,
        I::PanelSwatches,
        I::PanelAlign,
        I::PanelInfo,
        I::PanelTransform,
        I::PanelScene,
        I::PanelAccessibility,
        I::PanelMovieExplorer,
        I::PanelComponents,
        I::PanelComponentInspector,
        I::PanelCodeSnippets,
        I::PanelStrings,
        I::PanelMotionPresets,
        I::PanelActions,
        I::PanelProject,
    ];
    let tip = PANEL_TABS.get(t).map_or("", |p| p.2);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 26.0), Sense::click_and_drag());
    let rect = Rect::from_center_size(pos2(ui.max_rect().center().x, rect.center().y), rect.size());
    let painter = ui.painter_at(rect.expand(1.0));
    if open {
        painter.rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
    } else if resp.hovered() {
        painter.rect_filled(rect, 3.0, theme::Palette::current().hover);
    }
    if let Some(&icon) = ICONS.get(t) {
        icons::paint(
            &painter,
            Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
            icon,
            true,
        );
    }
    resp.on_hover_text(tip)
}

/// The Align panel: align, distribute, match size, space; To Stage.
pub(crate) fn align_panel(ui: &mut egui::Ui, s: &mut Session) -> Option<ide_command::align::Op> {
    use icons::Icon as I;
    use ide_command::align::{Edge, Op};
    let mut out = None;
    // As legacy 5.5's panel: a caption, then a row of icon buttons.
    let mut row = |ui: &mut egui::Ui, title: &str, items: &[(I, &str, Op)]| {
        ui.label(egui::RichText::new(title).size(11.0));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for (k, (icon, tip, op)) in items.iter().enumerate() {
                // Align and Distribute: a gap between the horizontal and vertical halves.
                if k == 3 && items.len() == 6 {
                    ui.add_space(8.0);
                }
                if icons::button(ui, *icon, false, true, false)
                    .on_hover_text(*tip)
                    .clicked()
                {
                    out = Some(*op);
                }
            }
        });
        ui.add_space(4.0);
    };
    row(
        ui,
        "Align:",
        &[
            (I::AlignLeft, "Align left edge", Op::Align(Edge::Left)),
            (
                I::AlignHCenter,
                "Align horizontal center",
                Op::Align(Edge::HCenter),
            ),
            (I::AlignRight, "Align right edge", Op::Align(Edge::Right)),
            (I::AlignTop, "Align top edge", Op::Align(Edge::Top)),
            (
                I::AlignVCenter,
                "Align vertical center",
                Op::Align(Edge::VCenter),
            ),
            (I::AlignBottom, "Align bottom edge", Op::Align(Edge::Bottom)),
        ],
    );
    row(
        ui,
        "Distribute:",
        &[
            (
                I::DistributeTop,
                "Distribute top edge",
                Op::Distribute(Edge::Top),
            ),
            (
                I::DistributeVCenter,
                "Distribute vertical center",
                Op::Distribute(Edge::VCenter),
            ),
            (
                I::DistributeBottom,
                "Distribute bottom edge",
                Op::Distribute(Edge::Bottom),
            ),
            (
                I::DistributeLeft,
                "Distribute left edge",
                Op::Distribute(Edge::Left),
            ),
            (
                I::DistributeHCenter,
                "Distribute horizontal center",
                Op::Distribute(Edge::HCenter),
            ),
            (
                I::DistributeRight,
                "Distribute right edge",
                Op::Distribute(Edge::Right),
            ),
        ],
    );
    row(
        ui,
        "Match size:",
        &[
            (I::MatchWidth, "Match width", Op::Match(true, false)),
            (I::MatchHeight, "Match height", Op::Match(false, true)),
            (
                I::MatchBoth,
                "Match width and height",
                Op::Match(true, true),
            ),
        ],
    );
    row(
        ui,
        "Space:",
        &[
            (I::SpaceVertical, "Space evenly vertically", Op::Space(true)),
            (
                I::SpaceHorizontal,
                "Space evenly horizontally",
                Op::Space(false),
            ),
        ],
    );
    ui.checkbox(&mut s.align_to_stage, "Align to stage")
        .on_hover_text("Align/Distribute to stage");
    out
}

impl App {
    /// The edit bar: the editing path (click to go back out), scene and symbol menus, zoom.
    pub(crate) fn edit_bar(&self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        let p = theme::Palette::current();
        egui::Frame::new()
            .fill(p.edit_bar)
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let Some(s) = &self.session else {
                        ui.label("No document");
                        return;
                    };
                    for (d, e) in s.path.iter().enumerate() {
                        if d > 0 {
                            ui.label("›");
                        }
                        // A group being edited: "Group", a drawing object "Drawing Object".
                        let label = if let Some(g) = &e.group {
                            if g.drawing.is_some() {
                                "Drawing Object".to_owned()
                            } else {
                                "Group".to_owned()
                            }
                        } else {
                            s.label(&e.timeline)
                        };
                        if d + 1 < s.path.len() {
                            if ui.link(label).clicked() {
                                commands.push(Command::ExitTo(d));
                            }
                        } else {
                            ui.strong(label);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let zoom = format!("{:.0}%", s.zoom / s.zoom_per * 100.0);
                        egui::ComboBox::from_id_salt("zoom")
                            .selected_text(zoom)
                            .width(70.0)
                            .show_ui(ui, |ui| {
                                // Legacy 5.5's list: the fitting commands, then the percentages,
                                // the zoom ticked when it is one of them.
                                for (label, m) in [
                                    ("Fit in Window", Magnify::Window),
                                    ("Show Frame", Magnify::Frame),
                                    ("Show All", Magnify::All),
                                ] {
                                    if ui.selectable_label(false, label).clicked() {
                                        commands.push(Command::Magnify(m));
                                    }
                                }
                                for &z in stage::ZOOMS {
                                    let on = (s.zoom / s.zoom_per - z).abs() < 1e-9;
                                    if ui
                                        .selectable_label(on, format!("{:.0}%", z * 100.0))
                                        .clicked()
                                    {
                                        commands.push(Command::Zoom(z));
                                    }
                                }
                            });
                        ui.menu_button("Symbols", |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(400.0)
                                .show(ui, |ui| {
                                    let mut names: Vec<&str> = s
                                        .doc
                                        .symbols
                                        .values()
                                        .filter_map(|f| f.item.name.as_deref())
                                        .collect();
                                    names.sort_by_key(|n| n.to_lowercase());
                                    // Legacy 5.5's empty menu (menu 169).
                                    if names.is_empty() {
                                        ui.add_enabled(false, egui::Button::new("No Symbols"));
                                    }
                                    for n in names {
                                        if ui.button(n).clicked() {
                                            commands.push(Command::EditSymbol(n.to_owned()));
                                            ui.close();
                                        }
                                    }
                                });
                        });
                        let scenes = s.scene_names();
                        if scenes.len() > 1 {
                            ui.menu_button("Scenes", |ui| {
                                for (i, n) in scenes.iter().enumerate() {
                                    if ui.button(n).clicked() {
                                        commands.push(Command::Scene(i));
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                });
            });
    }

    /// A panel of the right-hand set (`PANEL_TABS` index `tab`).
    pub(crate) fn panel_body(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        commands: &mut Vec<Command>,
    ) {
        if tab == PROJECT_TAB {
            let acts = self
                .project
                .show(ui, self.session.is_some(), self.in_flyout);
            self.project_acts.extend(acts);
            return;
        }
        if tab == FILES_TAB {
            let acts = self.files.show(ui, self.session.is_some());
            self.files_acts.extend(acts);
            return;
        }
        if tab == SCRIPTS_TAB {
            let acts = self.scripts.show(ui);
            self.scripts_acts.extend(acts);
            return;
        }
        if tab == SWF_TAB {
            let acts = self.swf_contents.show(ui);
            self.swf_acts.extend(acts);
            return;
        }
        if tab == MANUALS_TAB {
            self.manuals.show(ui);
            return;
        }
        if tab == 1 && self.session.is_some() {
            self.library_pane(ui, None, commands);
            return;
        }
        match &mut self.session {
            None => {
                ui.weak("No document open. File ▸ Open (Ctrl+O), or drop an FLA here.");
            }
            Some(s) => {
                if tab == 0 {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        s.tool_pi = None;
                        if let session::Tool::Extensible(i) = s.tool
                            && let Some(t) = self.stage.ext_tools.get(usize::from(i))
                        {
                            s.tool_pi = Some(t.config.clone());
                        }
                        let act = properties::show(ui, s);
                        // A script tool's TOOL SETTINGS after its FILL AND STROKE.
                        if let session::Tool::Extensible(i) = s.tool
                            && let Some(t) = self.stage.ext_tools.get_mut(usize::from(i))
                        {
                            ext_tool_options(ui, t);
                        }
                        match act {
                            Some(properties::Act::Nudge(dx, dy)) => {
                                commands.push(Command::MoveBy(dx, dy));
                            }
                            Some(properties::Act::Swap) => commands.push(Command::SwapSymbol),
                            Some(properties::Act::FontEmbedding) => {
                                commands.push(Command::FontEmbedding(None, false));
                            }
                            Some(properties::Act::ComponentInspector) => {
                                if let Some(t) = PANEL_TABS
                                    .iter()
                                    .position(|(_, m, _)| *m == "Component Inspector")
                                {
                                    commands.push(Command::ShowPanel(t));
                                }
                            }
                            Some(properties::Act::ShowActions) => {
                                if let Some(t) =
                                    PANEL_TABS.iter().position(|(_, m, _)| *m == "Actions")
                                {
                                    commands.push(Command::ShowPanel(t));
                                }
                            }
                            Some(properties::Act::Resize(kx, ky)) => {
                                if let Err(e) = s.scale_selection_from_top_left(kx, ky) {
                                    self.status = e;
                                }
                            }
                            Some(properties::Act::SwapBitmap) => {
                                commands.push(Command::SwapBitmap);
                            }
                            Some(properties::Act::SwapVideo) => {
                                commands.push(Command::SwapVideo);
                            }
                            Some(properties::Act::EditBitmap) => {
                                // The panel enables it only with a source file.
                                if let Some(n) = s.selected_bitmap() {
                                    commands.push(Command::EditSource(n));
                                }
                            }
                            Some(properties::Act::PublishSettings) => {
                                commands.push(Command::PublishSettings);
                            }
                            // Closing the alert turns its warning back on (legacy 5.5).
                            Some(properties::Act::FeatureAlert { publish }) => {
                                commands.push(Command::WarningOn(prefs::WARN_FEATURES));
                                if publish {
                                    commands.push(Command::PublishSettings);
                                }
                            }
                            Some(properties::Act::ScriptSettings) => {
                                commands.push(Command::ScriptSettings);
                            }
                            Some(properties::Act::DocumentSettings) => {
                                commands.push(Command::DocumentSettings);
                            }
                            Some(properties::Act::EditDocumentClass) => {
                                commands.push(Command::EditDocumentClass);
                            }
                            Some(properties::Act::SetDocumentClass(c)) => {
                                commands.push(Command::SetDocumentClass(c));
                            }
                            Some(properties::Act::SwfLog) => commands.push(Command::SwfLog),
                            Some(properties::Act::ImportCuePoints) => {
                                commands.push(Command::CuePointsFile(None));
                            }
                            Some(properties::Act::ExportCuePoints(t)) => {
                                commands.push(Command::CuePointsFile(Some(t)));
                            }
                            Some(properties::Act::BrowseContentPath) => {
                                commands.push(Command::ContentPathFile);
                            }
                            None => {}
                        }
                    });
                } else if tab == 2 {
                    match history_panel(ui, s, &mut self.history_sel) {
                        Some(HistoryAct::UndoTo(n)) => commands.push(Command::UndoTo(n)),
                        Some(HistoryAct::Copy) => commands.push(Command::CopySteps),
                        Some(HistoryAct::Replay) => commands.push(Command::ReplaySteps),
                        Some(HistoryAct::Clear) => self.clear_history = true,
                        Some(HistoryAct::SaveAs) => {
                            self.save_command = Some(SaveCommand::default());
                        }
                        None => {}
                    }
                } else if tab == 3 {
                    egui::ScrollArea::vertical().show(ui, |ui| color::show(ui, s));
                } else if tab == 4 {
                    if let Some(op) = egui::ScrollArea::vertical()
                        .show(ui, |ui| color::swatches(ui, s))
                        .inner
                    {
                        commands.push(Command::SwatchMenu(op));
                    }
                } else if tab == 5 {
                    if let Some(op) = align_panel(ui, s) {
                        commands.push(Command::Align(op));
                    }
                } else if tab >= 6 {
                    let act = match tab {
                        6 => self.panels.info(ui, s, self.stage.pointer),
                        7 => self.panels.transform(ui, s),
                        8 => self.panels.scene(ui, s),
                        9 => self.panels.accessibility(ui, s),
                        10 => self.explorer.show(ui, s).map(panels::Act::Explore),
                        20 => {
                            self.behaviors.show(ui, s);
                            None
                        }
                        12 => self.panels.component_inspector(ui, s),
                        14 => {
                            if let Some(strings_panel::StringsAct::ImportXml) =
                                self.strings.show(ui, s)
                            {
                                #[cfg(not(target_arch = "wasm32"))]
                                {
                                    let dir = s
                                        .file
                                        .as_ref()
                                        .and_then(|f| f.parent().map(std::path::Path::to_path_buf))
                                        .unwrap_or_default();
                                    self.open = Some(OpenDialog {
                                        strings_xml: true,
                                        ..OpenDialog::at(dir)
                                    });
                                }
                            }
                            None
                        }
                        16 => {
                            if let Some(a) = self.actions.body(ui, s) {
                                self.actions_act = Some(a);
                            }
                            None
                        }
                        15 => {
                            let tween = s.motion_path().is_some();
                            let inst = matches!(&s.selection[..], [er] if matches!(
                                ide_command::element(&s.doc, &s.path(*er)),
                                Some(ide_model::PageElement::SymbolInstance(_))
                            ));
                            if let Some(a) = self.presets.show(ui, self.wgpu.as_ref(), tween, inst)
                            {
                                commands.push(Command::Preset(a));
                            }
                            None
                        }
                        13 => {
                            let v = extlib::as_version(&s.doc);
                            match self.snippets.show(ui, v) {
                                Some(snippets::SnippetAct::Add(sn)) => {
                                    commands.push(Command::AddSnippet(sn));
                                }
                                Some(a) => commands.push(Command::Snippets(a)),
                                None => {}
                            }
                            None
                        }
                        _ => {
                            let v = extlib::as_version(&s.doc);
                            if let Some(a) = self.components.show(ui, v) {
                                commands.push(Command::Lib(a));
                            }
                            None
                        }
                    };
                    if let Some(a) = act {
                        commands.push(Command::Panel(a));
                    }
                } else {
                    unreachable!("the Library is drawn by library_pane");
                }
            }
        }
    }

    /// Timeline (0), Output (1), Compiler Errors (2), Motion Editor (3).
    pub(crate) fn bottom_body(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        commands: &mut Vec<Command>,
    ) {
        self.bottom_tab = tab;
        match (tab, &mut self.session) {
            (1, _) => {
                if self.output.show(ui) == Some(output::OutputAct::Save) {
                    commands.push(Command::SaveOutput);
                }
            }
            (2, _) => {
                if let Some(a) = self.compiler_errors.show(ui) {
                    commands.push(Command::CompilerErrors(a));
                }
            }
            (3, Some(s)) => match motion_editor::show(ui, s, self.play.looping) {
                Some(motion_editor::MotionAct::PlayStop) => commands.push(Command::PlayStop),
                Some(motion_editor::MotionAct::Loop) => commands.push(Command::PlayOption(0)),
                Some(a) => commands.push(Command::Motion(a)),
                None => {}
            },
            (3, None) => {
                ui.weak("Motion Editor");
            }
            (_, Some(s)) => {
                if let Some((m, item)) = timeline::show(ui, s)
                    && let Some(c) = App::menu_command(m, item)
                {
                    commands.push(c);
                }
            }
            (_, None) => {
                ui.weak("Timeline");
            }
        }
    }

    /// The document: its edit bar and stage.
    pub(crate) fn stage_pane(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        self.document_tabs(ui, commands);
        // Test Movie in a tab, in front: the movie instead of the document.
        if self.movie_tab
            && let (Some(t), Some(rs)) = (&mut self.test_movie, self.wgpu.clone())
            && t.in_tab
        {
            let document = self.session.as_ref().map(|s| s.name.clone());
            t.recent.clone_from(&self.recents.files);
            let (out, closed, acts) = t.show_in(ui, &rs, document.as_deref(), self.controller);
            let ctx = ui.ctx().clone();
            self.test_movie_results(&ctx, out, closed, acts);
            return;
        }
        if self.edit_bar_shown {
            self.edit_bar(ui, commands);
        }
        match &mut self.session {
            Some(s) => {
                let (before, before_parts) = (s.selection.clone(), s.part_prints());
                let resp = self.stage.show(ui, s);
                // Selecting on the stage: that layer current, its span selected.
                s.follow_stage_selection(&before, &before_parts);
                resp.context_menu(|ui| self.stage_context_menu(ui, commands));
            }
            // On launch ▸ Welcome Screen: the Welcome Screen while no document is open.
            None if prefs::behavior().on_launch == 3 => {
                let cats = self
                    .welcome_categories
                    .get_or_insert_with(welcome::categories);
                if let Some(p) = welcome::show(ui, &self.recents.files, cats) {
                    self.welcome_pick = Some(p);
                }
            }
            None => {
                ui.centered_and_justified(|ui| {
                    ui.weak("File ▸ Open (Ctrl+O), or drop an XFL-format FLA here.");
                });
            }
        }
    }

    /// The open documents' tabs, as legacy 5.5 shows them above the stage (the pane's own tab bar
    /// is hidden): each name with `*` when changed since saved, and a close button.
    pub(crate) fn document_tabs(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        let n = self.doc_count();
        let movie = self
            .test_movie
            .as_ref()
            .filter(|t| t.in_tab)
            .map(|t| t.name.clone());
        if n == 0 && movie.is_none() {
            return;
        }
        let mut close_movie = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for i in 0..n {
                let Some(d) = self.doc_at(i) else { continue };
                let active = i == self.active_at && !self.movie_tab;
                let label = self.tab_label(d);
                let tip = d
                    .file
                    .as_ref()
                    .map_or_else(|| label.clone(), |f| f.display().to_string());
                egui::Frame::new()
                    .fill(if active {
                        ui.visuals().extreme_bg_color
                    } else {
                        ui.visuals().faint_bg_color
                    })
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .corner_radius(egui::CornerRadius {
                        nw: 3,
                        ne: 3,
                        sw: 0,
                        se: 0,
                    })
                    .show(ui, |ui| {
                        // The close button before the name, the file's path as the tip, no menu
                        // (legacy 5.5 on the Mac).
                        ui.horizontal(|ui| {
                            let x = ui.add(
                                egui::Label::new(egui::RichText::new("×").size(11.0))
                                    .sense(egui::Sense::click()),
                            );
                            if x.on_hover_text("Close").clicked() {
                                commands.push(Command::CloseDocument(i));
                            }
                            let text = egui::RichText::new(&label).size(11.0);
                            let text = if active { text.strong() } else { text };
                            let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                            if r.on_hover_text(tip).clicked() && !active {
                                self.movie_tab = false;
                                if i != self.active_at {
                                    commands.push(Command::SwitchDocument(i));
                                }
                            }
                        });
                    });
            }
            // Test Movie in a tab (Open test movie in tabs): the SWF's name, after the documents.
            if let Some(name) = &movie {
                let active = self.movie_tab;
                egui::Frame::new()
                    .fill(if active {
                        ui.visuals().extreme_bg_color
                    } else {
                        ui.visuals().faint_bg_color
                    })
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .corner_radius(egui::CornerRadius {
                        nw: 3,
                        ne: 3,
                        sw: 0,
                        se: 0,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let x = ui.add(
                                egui::Label::new(egui::RichText::new("×").size(11.0))
                                    .sense(egui::Sense::click()),
                            );
                            if x.on_hover_text("Close").clicked() {
                                close_movie = true;
                            }
                            let text = egui::RichText::new(name).size(11.0);
                            let text = if active { text.strong() } else { text };
                            if ui
                                .add(egui::Label::new(text).sense(egui::Sense::click()))
                                .clicked()
                            {
                                self.movie_tab = true;
                                if let Some(t) = &mut self.test_movie {
                                    t.take_keys();
                                }
                            }
                        });
                    });
            }
        });
        if close_movie {
            if let (Some(mut t), Some(rs)) = (self.test_movie.take(), self.wgpu.as_ref()) {
                t.close(rs);
            }
            self.movie_tab = false;
        }
    }

    /// Window ▸ Toolbars ▸ Controller: Stop, Go to First Frame, Step Back, Play, Step
    /// Forward, Go to Last Frame.
    pub(crate) fn controller_window(&mut self, ctx: &egui::Context) -> Option<Command> {
        if !self.controller {
            return None;
        }
        let mut out = None;
        let mut open = true;
        let playing = self.session.as_ref().is_some_and(|s| s.playing);
        egui::Window::new("Controller")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_pos([600.0, 120.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (label, tip, c) in [
                        ("■", "Stop", Command::Stop),
                        ("|◀", "Go to first frame", Command::Rewind),
                        ("◀|", "Step back one frame", Command::Step(-1)),
                        ("▶", "Play", Command::PlayStop),
                        ("|▶", "Step forward one frame", Command::Step(1)),
                        ("▶|", "Go to last frame", Command::End),
                    ] {
                        let on = playing && tip == "Play";
                        if ui.selectable_label(on, label).on_hover_text(tip).clicked() {
                            out = Some(if tip == "Play" && playing {
                                Command::Stop
                            } else {
                                c
                            });
                        }
                    }
                });
            });
        if !open {
            self.controller = false;
        }
        out
    }

    /// Every Library panel's preview made again.
    pub(crate) fn invalidate_libraries(&mut self) {
        self.library.invalidate();
        for (p, _) in self.extra_libraries.values_mut() {
            p.invalidate();
        }
    }

    /// A Library panel (`which`: None the dock's, else a New library panel one): the document menu
    /// with the pin and New library panel buttons, then the library of the document it shows;
    /// another open document's library is edited as this one's.
    pub(crate) fn library_pane(
        &mut self,
        ui: &mut egui::Ui,
        which: Option<u32>,
        commands: &mut Vec<Command>,
    ) {
        let Some(s) = &self.session else {
            ui.weak("No document is open.");
            return;
        };
        let mine = window_group(s);
        let mut docs: Vec<(u64, String)> = vec![(mine, s.name.clone())];
        for o in self.others.iter().filter(|o| !o.stale) {
            let g = window_group(o);
            if !docs.iter().any(|(d, _)| *d == g) {
                docs.push((g, o.name.clone()));
            }
        }
        let (mut panel, mut st) = match which {
            None => (
                std::mem::take(&mut self.library),
                std::mem::take(&mut self.library_state),
            ),
            Some(n) => self.extra_libraries.remove(&n).unwrap_or_default(),
        };
        if st.active != mine {
            st.chosen = None;
            st.active = mine;
        }
        let open = |d: &Option<u64>| d.filter(|d| docs.iter().any(|(x, _)| x == d));
        st.pinned = open(&st.pinned);
        st.chosen = open(&st.chosen);
        let mut cur = st.pinned.or(st.chosen).unwrap_or(mine);
        ui.horizontal(|ui| {
            let salt = ("library document", which);
            let w = ui.available_width() - 54.0;
            if let Some(d) = extlib::doc_chooser(ui, &docs, cur, salt, w) {
                cur = d;
                if st.pinned.is_some() {
                    st.pinned = Some(d);
                } else {
                    st.chosen = (d != mine).then_some(d);
                }
            }
            let pinned = st.pinned.is_some();
            if lib_header_button(ui, pinned, "Pin current library", paint_pin).clicked() {
                // Unpinned, it shows the active document again (legacy 5.5).
                st.pinned = if pinned { None } else { Some(cur) };
                st.chosen = None;
            }
            if lib_header_button(ui, false, "New library panel", paint_new_panel).clicked() {
                commands.push(Command::NewLibraryPanel);
            }
        });
        panel.key = which.unwrap_or(0);
        if st.shown != cur {
            panel.invalidate();
            st.shown = cur;
        }
        panel.clip = self.library_clip.clone();
        if cur == mine {
            panel.foreign = None;
            if let Some(s) = &mut self.session
                && let Some(a) = panel.show(ui, s)
            {
                commands.push(lib_command(a));
            }
        } else if let Some(o) = self
            .others
            .iter_mut()
            .find(|o| !o.stale && window_group(o) == cur)
        {
            panel.foreign = Some(cur);
            match panel.show(ui, o) {
                Some(library::Action::Lib(a)) => commands.push(Command::LibraryIn(cur, a)),
                // Edit and the dialogs go to that document (Edit does in legacy 5.5).
                Some(a) => {
                    commands.push(Command::ToDocument(cur));
                    commands.push(lib_command(a));
                }
                None => {}
            }
        }
        self.library_clip = panel.clip.clone();
        match which {
            None => {
                self.library = panel;
                self.library_state = st;
            }
            Some(n) => {
                self.extra_libraries.insert(n, (panel, st));
            }
        }
    }

    /// A docked pane's contents.
    pub(crate) fn pane_ui(
        &mut self,
        ui: &mut egui::Ui,
        pane: &mut dock::Pane,
        commands: &mut Vec<Command>,
    ) {
        match pane {
            dock::Pane::Stage => self.stage_pane(ui, commands),
            dock::Pane::Tools => {
                if self.tools_pane(ui) {
                    commands.push(Command::ShowPanel(3));
                }
            }
            dock::Pane::Timeline => self.bottom_body(ui, 0, commands),
            dock::Pane::Output => self.bottom_body(ui, 1, commands),
            dock::Pane::CompilerErrors => self.bottom_body(ui, 2, commands),
            dock::Pane::MotionEditor => self.bottom_body(ui, 3, commands),
            dock::Pane::Swf(file) => {
                let file = file.clone();
                self.swf_pane(ui, &file);
            }
            dock::Pane::Library(n) => {
                let n = *n;
                self.library_pane(ui, Some(n), commands);
            }
            dock::Pane::Panel(t) => match PANEL_TABS.iter().position(|p| p.0 == t.as_str()) {
                Some(i) => self.panel_body(ui, i, commands),
                None => {
                    ui.weak(format!("{t}: not available."));
                }
            },
            dock::Pane::Icons(groups) => {
                // As legacy 5.5: the dock's dark grey between groups, each group a light block with
                // a dotted grip at its top.
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, theme::Palette::current().dock);
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for g in groups.iter() {
                        let block = egui::Frame::new()
                            .fill(theme::Palette::current().panel)
                            .corner_radius(2.0)
                            .inner_margin(egui::Margin {
                                left: 0,
                                right: 0,
                                top: 9,
                                bottom: 4,
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                for (k, p) in g.iter().enumerate() {
                                    let i = PANEL_TABS
                                        .iter()
                                        .position(|q| dock::Pane::Panel(q.0.into()) == *p);
                                    let open = self
                                        .flyout
                                        .as_ref()
                                        .is_some_and(|f| f.group.get(f.shown) == Some(p));
                                    let r = match i {
                                        Some(i) => panel_icon(ui, i, open),
                                        None => {
                                            ui.button(p.title().chars().take(2).collect::<String>())
                                        }
                                    };
                                    if r.clicked() {
                                        self.flyout_pending = if open {
                                            None
                                        } else {
                                            Some(Flyout {
                                                group: g.clone(),
                                                shown: k,
                                                at: r.rect,
                                            })
                                        };
                                        if open {
                                            self.flyout = None;
                                        }
                                    }
                                }
                            });
                        // The grip: a dotted line along the block's top.
                        let r = block.response.rect;
                        let mut x = r.left() + 5.0;
                        while x < r.right() - 4.0 {
                            ui.painter().circle_filled(
                                egui::pos2(x, r.top() + 4.0),
                                0.7,
                                theme::Palette::current().grip,
                            );
                            x += 3.0;
                        }
                        ui.add_space(1.0);
                    }
                });
            }
        }
    }

    /// Whether pane `p` shows: the front tab of its group, or open in its icon column's
    /// flyout.
    pub(crate) fn pane_showing(&self, p: &dock::Pane) -> bool {
        if self
            .flyout
            .as_ref()
            .is_some_and(|f| f.group.get(f.shown) == Some(p))
        {
            return true;
        }
        self.dock.as_ref().is_some_and(|d| {
            d.iter_leaves()
                .any(|(_, l)| !l.collapsed && l.tabs.get(l.active.0) == Some(p))
        })
    }

    /// Asks for right-hand panel `tab` (`PANEL_TABS` index) to be shown.
    pub(crate) fn request_panel(&mut self, tab: usize) {
        self.right_tab = tab;
        if let Some(t) = PANEL_TABS.get(tab) {
            self.show_request = Some(dock::Pane::Panel(t.0.into()));
        }
    }

    /// Shows pane `p`: its tab brought forward, its icon column's flyout opened, or (closed)
    /// in a window of its own.
    /// A Window SWF panel's pane: the panel playing (with the document's session handed to
    /// its scripts), its traces to the Output panel.
    pub(crate) fn swf_pane(&mut self, ui: &mut egui::Ui, file: &str) {
        let Some(rs) = self.wgpu.clone() else {
            ui.weak("Window SWF panels need the GPU renderer.");
            return;
        };
        let out = self.swf_panels.show(ui, &rs, file, &mut self.session);
        if !out.is_empty() {
            self.output.take(&out, false);
        }
    }

    pub(crate) fn show_pane(&mut self, ctx: &egui::Context, p: dock::Pane) {
        let Some(d) = &mut self.dock else { return };
        let r = ctx.content_rect();
        // The Actions panel opens wide enough for a script.
        let size = if p == dock::Pane::Panel("ACTIONS".into()) {
            egui::vec2(560.0, 340.0)
        } else if p == dock::Pane::Panel(PANEL_TABS[SCRIPTS_TAB].0.into()) {
            egui::vec2(860.0, 540.0)
        } else if p == dock::Pane::Panel(PANEL_TABS[FILES_TAB].0.into()) {
            egui::vec2(340.0, 480.0)
        } else if p == dock::Pane::Panel(PANEL_TABS[SWF_TAB].0.into()) {
            egui::vec2(460.0, 600.0)
        } else if p == dock::Pane::Panel(PANEL_TABS[MANUALS_TAB].0.into()) {
            egui::vec2(820.0, 640.0)
        } else {
            egui::vec2(300.0, 360.0)
        };
        let at = egui::Rect::from_center_size(r.center(), size);
        if dock::show(d, p.clone(), at).is_some() {
            // In an icon column: open its flyout beside the column.
            let group = d.iter_all_tabs().find_map(|(_, t)| match t {
                dock::Pane::Icons(groups) => groups.iter().find(|g| g.contains(&p)).cloned(),
                _ => None,
            });
            if let Some(g) = group {
                let shown = g.iter().position(|q| *q == p).unwrap_or(0);
                let rect = d
                    .iter_leaves()
                    .find(|(_, l)| l.tabs.iter().any(|t| t.contains(&p)))
                    .map_or(r, |(_, l)| l.rect);
                self.flyout = Some(Flyout {
                    group: g,
                    shown,
                    at: rect,
                });
            }
        }
    }

    /// The open flyout of an icon column, drawn beside it; a click elsewhere closes it.
    /// Also takes a tab collapsed to icons or an icon column expanded.
    pub(crate) fn icon_flyout(
        &mut self,
        ctx: &egui::Context,
        d: &mut egui_dock::DockState<dock::Pane>,
        commands: &mut Vec<Command>,
    ) {
        if let Some(p) = self.collapse_pane.take() {
            // Into the first icon column (a new one at the right edge if none).
            dock::close(d, &p);
            let mut put = false;
            for (_, t) in d.iter_all_tabs_mut() {
                if let dock::Pane::Icons(groups) = t {
                    groups.push(vec![p.clone()]);
                    put = true;
                    break;
                }
            }
            if !put {
                let tree = d.main_surface_mut();
                let [_, new] = tree.split_right(
                    egui_dock::NodeIndex::root(),
                    0.97,
                    vec![dock::Pane::Icons(vec![vec![p]])],
                );
                if let Ok(leaf) = tree.leaf_mut(new) {
                    leaf.tab_bar_hidden = true;
                }
            }
        }
        if let Some(groups) = self.expand_icons.take() {
            // The column's groups become tabbed groups in a window.
            let icons = dock::Pane::Icons(groups.clone());
            dock::close(d, &icons);
            if let dock::Found::Tab(path) = dock::find(d, &icons) {
                d.remove_tab(path);
            }
            for g in groups {
                d.add_window(g);
            }
        }
        let Some(f) = self.flyout.clone() else { return };
        let width = 280.0;
        let pos = egui::pos2((f.at.left() - width - 4.0).max(0.0), f.at.top());
        let mut close = false;
        let area = egui::Area::new(egui::Id::new("icon-flyout"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                theme::bar_frame(theme::Palette::current().panel).show(ui, |ui| {
                    ui.set_width(width);
                    ui.set_max_height(ctx.content_rect().height() * 0.8);
                    ui.horizontal_wrapped(|ui| {
                        for (k, p) in f.group.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    k == f.shown,
                                    egui::RichText::new(p.title()).size(9.5).strong(),
                                )
                                .clicked()
                                && let Some(fl) = &mut self.flyout
                            {
                                fl.shown = k;
                            }
                        }
                        if icons::small_button(ui, icons::Icon::Close, false, true)
                            .on_hover_text("Close")
                            .clicked()
                        {
                            close = true;
                        }
                    });
                    ui.separator();
                    if let Some(p) = f.group.get(f.shown) {
                        let mut p = p.clone();
                        self.in_flyout = true;
                        egui::ScrollArea::vertical()
                            .show(ui, |ui| self.pane_ui(ui, &mut p, commands));
                        self.in_flyout = false;
                    }
                });
            });
        // A click outside the flyout (and its icon) closes it, with Preferences ▸ General ▸
        // Auto-Collapse Icon Panels; without, it stays until its icon or close is clicked.
        let outside = prefs::behavior().auto_collapse
            && ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area.response.rect.contains(p) && !f.at.contains(p))
            });
        if close || outside {
            self.flyout = None;
        }
    }
}
