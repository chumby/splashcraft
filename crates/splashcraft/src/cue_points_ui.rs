//! Properties ▸ CUE POINTS for an FLVPlayback instance (AS2 or AS3), as legacy 5.5 has it: a search
//! field with its count; Add ActionScript Cue Point, Delete, Import ActionScript Cue Points and
//! Export Cue Points; the list Name | Time | Type sorted by time (times `HH:MM:SS:FF` at 30 a
//! second, typed as frames, seconds, minutes, hours from the right); a row's menu (Delete for an
//! ActionScript cue point, Disable or Enable for an embedded one); the selected cue point's
//! parameters.
//! Embedded (event and navigation) cue points come from the video and can only be turned off.

use ide_command::cue_points::{self as cp, CuePoint, Kind};

use crate::icons::{Icon, small_button};
use crate::session::Session;

/// What the section asks the app for.
pub enum Ask {
    /// Import ActionScript Cue Points: the file dialog.
    Import,
    /// Export Cue Points: the file dialog, then this text.
    Export(String),
}

/// The section's state between frames (kept in egui's memory).
#[derive(Debug, Clone, Default)]
struct State {
    search: String,
    /// The selected cue point (its index in the list) and the instance it belongs to.
    selected: Option<(String, usize)>,
    /// The selected parameter of the selected cue point.
    param: Option<usize>,
    /// A cell being edited: which, and its text so far.
    edit: Option<(Cell, String)>,
    /// Per instance, the "Cue Point N" names given so far (legacy 5.5 doesn't reuse them).
    given: Vec<(String, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Name(usize),
    Time(usize),
    ParamName(usize),
    ParamValue(usize),
}

/// The section for the selected instance (nothing when it has no cue points parameter).
pub fn section(ui: &mut egui::Ui, s: &mut Session) -> Option<Ask> {
    let (path, _, list) = s.cue_target()?;
    let key = format!("{path:?}");
    let id = egui::Id::new("cue points section");
    let mut st: State = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    if st
        .selected
        .as_ref()
        .is_some_and(|(k, i)| *k != key || *i >= list.len())
    {
        st.selected = None;
        st.param = None;
        st.edit = None;
    }
    let mut out = None;
    let mut new_list: Option<Vec<CuePoint>> = None;
    if !crate::properties::section(ui, "CUE POINTS") {
        return out;
    }
    let needle = st.search.to_lowercase();
    let shown: Vec<usize> = (0..list.len())
        .filter(|&i| {
            needle.is_empty()
                || list[i].name.to_lowercase().contains(&needle)
                || list[i].type_label().to_lowercase().contains(&needle)
        })
        .collect();
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut st.search)
                .hint_text("🔍")
                .desired_width(150.0),
        );
        if !st.search.is_empty() {
            if ui.small_button("×").clicked() {
                st.search.clear();
            }
            ui.label(format!("{} found", shown.len()));
        } else if !list.is_empty() {
            ui.label(format!("{} found", shown.len()));
        }
    });
    let sel = st.selected.as_ref().map(|s| s.1);
    let sel_as = sel.is_some_and(|i| !list[i].embedded());
    ui.horizontal(|ui| {
        if small_button(ui, Icon::Plus, false, true)
            .on_hover_text("Add ActionScript Cue Point")
            .clicked()
        {
            let given = st.given.iter().find(|g| g.0 == key).map_or(0, |g| g.1);
            let name = cp::new_name(&list, given);
            let n: u32 = name["Cue Point ".len()..].parse().unwrap_or(1);
            match st.given.iter_mut().find(|g| g.0 == key) {
                Some(g) => g.1 = n,
                None => st.given.push((key.clone(), n)),
            }
            let mut l = list.clone();
            let at = cp::insert(
                &mut l,
                CuePoint {
                    time: 0,
                    name,
                    kind: Kind::ActionScript,
                    disabled: false,
                    params: Vec::new(),
                },
            );
            st.selected = Some((key.clone(), at));
            st.param = None;
            new_list = Some(l);
        }
        if small_button(ui, Icon::Minus, false, sel_as)
            .on_hover_text("Delete ActionScript Cue Point")
            .clicked()
            && let Some(i) = sel
        {
            let mut l = list.clone();
            l.remove(i);
            st.selected = None;
            new_list = Some(l);
        }
        if small_button(ui, Icon::CueImport, false, true)
            .on_hover_text("Import ActionScript Cue Points")
            .clicked()
        {
            out = Some(Ask::Import);
        }
        if small_button(ui, Icon::CueExport, false, !list.is_empty())
            .on_hover_text("Export Cue Points")
            .clicked()
        {
            out = Some(Ask::Export(cp::export_xml(&list)));
        }
    });
    let weak = ui.visuals().weak_text_color();
    let link = ui.visuals().hyperlink_color;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_height(90.0);
        ui.set_width(ui.available_width());
        egui::Grid::new("cue points list")
            .num_columns(3)
            .striped(true)
            .min_col_width(60.0)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Name").weak());
                ui.label(egui::RichText::new("Time").weak());
                ui.label(egui::RichText::new("Type").weak());
                ui.end_row();
                for &i in &shown {
                    let c = &list[i];
                    let on = sel == Some(i);
                    // Name: double-click edits an ActionScript cue point's.
                    let name_cell = Cell::Name(i);
                    let r = if let Some(t) = edit_cell(ui, &mut st.edit, name_cell) {
                        if let Some(t) = t
                            && !t.is_empty()
                            && t != c.name
                        {
                            let mut l = list.clone();
                            l[i].name = t;
                            new_list = Some(l);
                        }
                        None
                    } else {
                        Some(ui.selectable_label(on, &c.name))
                    };
                    if let Some(r) = &r {
                        if r.clicked() {
                            st.selected = Some((key.clone(), i));
                            st.param = None;
                        }
                        if r.double_clicked() && !c.embedded() {
                            st.edit = Some((name_cell, c.name.clone()));
                        }
                        row_menu(r, c, i, &list, &mut new_list, &mut st);
                    }
                    // Time: an ActionScript cue point's is blue and edited on a click.
                    let time_cell = Cell::Time(i);
                    if let Some(t) = edit_cell(ui, &mut st.edit, time_cell) {
                        if let Some(ms) = t.as_deref().and_then(cp::parse_time)
                            && ms != c.time
                        {
                            let mut l = list.clone();
                            let mut moved = l.remove(i);
                            moved.time = ms;
                            let at = cp::insert(&mut l, moved);
                            st.selected = Some((key.clone(), at));
                            new_list = Some(l);
                        }
                    } else {
                        let text = egui::RichText::new(cp::time_label(c.time))
                            .underline()
                            .color(if c.embedded() { weak } else { link });
                        let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                        if r.clicked() {
                            st.selected = Some((key.clone(), i));
                            st.param = None;
                            if !c.embedded() {
                                st.edit = Some((time_cell, cp::time_label(c.time)));
                            }
                        }
                        row_menu(&r, c, i, &list, &mut new_list, &mut st);
                    }
                    let r = ui.add(egui::Label::new(c.type_label()).sense(egui::Sense::click()));
                    if r.clicked() {
                        st.selected = Some((key.clone(), i));
                        st.param = None;
                    }
                    row_menu(&r, c, i, &list, &mut new_list, &mut st);
                    ui.end_row();
                }
            });
    });
    // The selected cue point's parameters (an embedded one's greyed).
    if let Some(i) = sel
        && new_list.is_none()
    {
        let c = &list[i];
        let editable = !c.embedded();
        ui.horizontal(|ui| {
            if small_button(ui, Icon::Plus, false, editable)
                .on_hover_text("Add Cue Point Parameter")
                .clicked()
            {
                let mut l = list.clone();
                let n = l[i].params.len();
                l[i].params
                    .push((format!("Name_{n}"), format!("Value_{n}")));
                st.param = Some(n);
                new_list = Some(l);
            }
            let on = editable && st.param.is_some_and(|p| p < c.params.len());
            if small_button(ui, Icon::Minus, false, on)
                .on_hover_text("Delete Cue Point Parameter")
                .clicked()
                && let Some(p) = st.param
            {
                let mut l = list.clone();
                l[i].params.remove(p);
                st.param = None;
                new_list = Some(l);
            }
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_height(50.0);
            ui.set_width(ui.available_width());
            ui.add_enabled_ui(editable, |ui| {
                egui::Grid::new("cue point params")
                    .num_columns(2)
                    .striped(true)
                    .min_col_width(80.0)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!("Parameters for “{}”", c.name)).weak(),
                        );
                        ui.label(egui::RichText::new("Value").weak());
                        ui.end_row();
                        for (p, (k, v)) in c.params.iter().enumerate() {
                            for (cell, text) in [(Cell::ParamName(p), k), (Cell::ParamValue(p), v)]
                            {
                                if let Some(t) = edit_cell(ui, &mut st.edit, cell) {
                                    if let Some(t) = t
                                        && t != *text
                                    {
                                        let mut l = list.clone();
                                        let e = &mut l[i].params[p];
                                        if matches!(cell, Cell::ParamName(_)) {
                                            e.0 = t;
                                        } else {
                                            e.1 = t;
                                        }
                                        new_list = Some(l);
                                    }
                                } else {
                                    let r = ui.selectable_label(st.param == Some(p), text);
                                    if r.clicked() {
                                        st.param = Some(p);
                                    }
                                    if r.double_clicked() {
                                        st.edit = Some((cell, text.clone()));
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        });
    }
    ui.data_mut(|d| d.insert_temp(id, st));
    if let Some(l) = new_list
        && let Err(e) = s.set_cue_points(&l)
    {
        eprintln!("cue points: {e}");
    }
    out
}

/// A cell being edited: its text field. `None`: not this cell; `Some(None)`: still editing;
/// `Some(Some(text))`: the edit ended with this text.
fn edit_cell(
    ui: &mut egui::Ui,
    edit: &mut Option<(Cell, String)>,
    cell: Cell,
) -> Option<Option<String>> {
    let (c, text) = edit.as_mut()?;
    if *c != cell {
        return None;
    }
    let r = ui.add(egui::TextEdit::singleline(text).desired_width(90.0));
    if !r.has_focus() && !r.lost_focus() {
        r.request_focus();
    }
    if r.lost_focus() {
        crate::modal::take_keys(ui.ctx());
        let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let t = edit.take().map(|e| e.1);
        return Some(if cancel { None } else { t });
    }
    Some(None)
}

/// A row's right-click menu: Delete for an ActionScript cue point, Disable or Enable for an
/// embedded one.
fn row_menu(
    r: &egui::Response,
    c: &CuePoint,
    i: usize,
    list: &[CuePoint],
    new_list: &mut Option<Vec<CuePoint>>,
    st: &mut State,
) {
    r.context_menu(|ui| {
        if c.embedded() {
            let label = if c.disabled { "Enable" } else { "Disable" };
            if ui.button(label).clicked() {
                let mut l = list.to_vec();
                l[i].disabled = !c.disabled;
                *new_list = Some(l);
                ui.close();
            }
        } else if ui.button("Delete").clicked() {
            let mut l = list.to_vec();
            l.remove(i);
            st.selected = None;
            *new_list = Some(l);
            ui.close();
        }
    });
}
