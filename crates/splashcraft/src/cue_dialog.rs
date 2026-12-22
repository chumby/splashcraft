//! The Cue Points dialog of a Video Cue Points parameter (the pencil of an AS2 FLVPlayback's
//! `cuePoints` row), as legacy 5.5's `IDD_CUE_POINTS_DIALOG`: the cue points (Name, Time, Type)
//! with their add and remove buttons, the chosen one's parameters (Name, Value) with theirs, the
//! note, Cancel and OK. A double-click edits a name, a time or a parameter; the list keeps itself
//! in time order.

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_command::cue_points::{self as cp, CuePoint, Kind};

/// A cell being edited: the cue point, which column (0 name, 1 time; 2 and 3 a parameter's
/// name and value, the parameter given), and the text so far.
#[derive(Clone, Debug)]
struct Editing {
    cue: usize,
    column: u8,
    param: usize,
    text: String,
}

/// The dialog's state, kept in egui's memory while it is open.
#[derive(Clone, Debug)]
struct State {
    /// The parameter edited.
    name: String,
    cues: Vec<CuePoint>,
    cue: Option<usize>,
    param: Option<usize>,
    editing: Option<Editing>,
}

fn id() -> egui::Id {
    egui::Id::new("cue points dialog")
}

/// Opens the dialog on parameter `name`, whose value is `value`.
pub fn open(ctx: &egui::Context, name: &str, value: &str) {
    let st = State {
        name: name.to_owned(),
        cues: cp::parse(value),
        cue: None,
        param: None,
        editing: None,
    };
    ctx.data_mut(|d| d.insert_temp(id(), st));
}

/// A new ActionScript cue point as legacy 5.5's + makes it.
fn new_cue() -> CuePoint {
    CuePoint {
        time: 0,
        name: "New Cue Point".into(),
        kind: Kind::ActionScript,
        disabled: false,
        params: Vec::new(),
    }
}

impl State {
    /// The chosen cue point, if it can be edited (event and navigation ones can't).
    fn editable(&self) -> Option<usize> {
        self.cue
            .filter(|&k| self.cues.get(k).is_some_and(|c| !c.embedded()))
    }

    /// Puts the cell being edited into the list.
    fn commit(&mut self) {
        let Some(e) = self.editing.take() else {
            return;
        };
        let Some(c) = self.cues.get_mut(e.cue) else {
            return;
        };
        match e.column {
            0 => c.name = e.text,
            1 => {
                c.time = cp::parse_dialog_time(&e.text);
                // Back in time order, nothing chosen (as legacy 5.5 leaves it).
                cp::sort(&mut self.cues);
                self.cue = None;
                self.param = None;
            }
            2 => {
                if let Some(p) = c.params.get_mut(e.param) {
                    p.0 = e.text;
                }
            }
            _ => {
                if let Some(p) = c.params.get_mut(e.param) {
                    p.1 = e.text;
                }
            }
        }
    }

    fn add_cue(&mut self) {
        self.commit();
        let k = cp::insert_after(&mut self.cues, new_cue());
        self.cue = Some(k);
        self.param = None;
    }

    fn remove_cue(&mut self) {
        self.commit();
        if let Some(k) = self.editable() {
            self.cues.remove(k);
            self.cue = (!self.cues.is_empty()).then(|| k.min(self.cues.len() - 1));
            self.param = None;
        }
    }

    fn add_param(&mut self) {
        self.commit();
        if let Some(k) = self.editable() {
            let n = self.cues[k].params.len();
            self.cues[k]
                .params
                .push((format!("Name_{n}"), format!("Value_{n}")));
            self.param = Some(n);
        }
    }

    fn remove_param(&mut self) {
        self.commit();
        if let (Some(k), Some(p)) = (self.editable(), self.param)
            && p < self.cues[k].params.len()
        {
            self.cues[k].params.remove(p);
            self.param = None;
        }
    }
}

/// A cell: its text, or a field while it is edited. Returns whether it was clicked and
/// double-clicked.
fn cell(
    ui: &mut egui::Ui,
    st: &mut State,
    at: (usize, u8, usize),
    text: &str,
    selected: bool,
    width: f32,
) -> (bool, bool) {
    if let Some(e) = &mut st.editing
        && (e.cue, e.column, e.param) == at
    {
        let r = ui.add(egui::TextEdit::singleline(&mut e.text).desired_width(width));
        if !r.has_focus() && !r.gained_focus() {
            r.request_focus();
        }
        if r.lost_focus() {
            crate::modal::take_keys(ui.ctx());
            st.commit();
        }
        return (false, false);
    }
    let r = text_cell(ui, text, selected, width);
    (r.clicked(), r.double_clicked())
}

/// A list cell as legacy 5.5 draws one: its text from the left, the row's highlight behind it when
/// chosen.
fn text_cell(ui: &mut egui::Ui, text: &str, selected: bool, width: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::click());
    if selected {
        ui.painter()
            .rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
    }
    let color = if selected {
        ui.visuals().selection.stroke.color
    } else {
        ui.visuals().text_color()
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui
        .painter()
        .layout(text.to_owned(), font, color, f32::INFINITY);
    ui.painter()
        .with_clip_rect(rect.shrink2(egui::vec2(2.0, 0.0)))
        .galley(
            egui::pos2(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
    r
}

/// Draws the dialog while it is open; OK gives the parameter and its new value.
pub fn show(ctx: &egui::Context) -> Option<(String, String)> {
    let mut st: State = ctx.data(|d| d.get_temp(id()))?;
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Cue Points")
        .id(id())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show_modal(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        if ui.button("+").on_hover_text("Add cue point").clicked() {
                            st.add_cue();
                        }
                        if ui
                            .add_enabled(st.editable().is_some(), egui::Button::new("−"))
                            .on_hover_text("Delete cue point")
                            .clicked()
                        {
                            st.remove_cue();
                        }
                    });
                    cue_list(ui, &mut st);
                });
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    // "Parameters for "…":" over the chosen one's parameters.
                    match st.cue.and_then(|k| st.cues.get(k)) {
                        Some(c) => ui.label(format!("Parameters for \"{}\":", c.name)),
                        None => ui.label(""),
                    };
                    let can = st.editable().is_some();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(can, egui::Button::new("+"))
                            .on_hover_text("Add parameter")
                            .clicked()
                        {
                            st.add_param();
                        }
                        if ui
                            .add_enabled(can && st.param.is_some(), egui::Button::new("−"))
                            .on_hover_text("Delete parameter")
                            .clicked()
                        {
                            st.remove_param();
                        }
                    });
                    param_list(ui, &mut st);
                });
            });
            ui.horizontal(|ui| {
                ui.label("Note: Event and Navigation cue points are not editable.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ok = ui.button("OK").ok_clicked();
                    cancel = ui.button("Cancel").cancel_clicked();
                });
            });
        });
    if ok || cancel {
        st.commit();
        ctx.data_mut(|d| d.remove::<State>(id()));
        return ok.then(|| (st.name, cp::write(&st.cues)));
    }
    ctx.data_mut(|d| d.insert_temp(id(), st));
    None
}

/// The cue points: Name, Time and Type.
fn cue_list(ui: &mut egui::Ui, st: &mut State) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_size(egui::vec2(390.0, 220.0));
        egui::ScrollArea::vertical()
            .id_salt("cue list")
            .max_height(220.0)
            .show(ui, |ui| {
                egui::Grid::new("cue points grid")
                    .num_columns(3)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        for h in ["Name", "Time", "Type"] {
                            ui.label(egui::RichText::new(h).weak());
                        }
                        ui.end_row();
                        for k in 0..st.cues.len() {
                            let c = st.cues[k].clone();
                            let sel = st.cue == Some(k);
                            let mut pick = false;
                            let edit = !c.embedded();
                            let (a, a2) = cell(ui, st, (k, 0, 0), &c.name, sel, 170.0);
                            let (b, b2) =
                                cell(ui, st, (k, 1, 0), &cp::time_label_ms(c.time), sel, 110.0);
                            let r = text_cell(ui, c.type_label(), sel, 90.0);
                            pick |= a || b || r.clicked();
                            if pick && !sel {
                                st.commit();
                                st.cue = Some(k);
                                st.param = None;
                            }
                            if edit && (a2 || b2) {
                                st.commit();
                                st.cue = Some(k);
                                st.editing = Some(Editing {
                                    cue: k,
                                    column: u8::from(b2),
                                    param: 0,
                                    text: if b2 {
                                        cp::time_label_ms(c.time)
                                    } else {
                                        c.name.clone()
                                    },
                                });
                            }
                            ui.end_row();
                        }
                    });
            });
    });
}

/// The chosen cue point's parameters: Name and Value.
fn param_list(ui: &mut egui::Ui, st: &mut State) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_size(egui::vec2(230.0, 196.0));
        egui::ScrollArea::vertical()
            .id_salt("cue params")
            .max_height(196.0)
            .show(ui, |ui| {
                egui::Grid::new("cue params grid")
                    .num_columns(2)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Name").weak());
                        ui.label(egui::RichText::new("Value").weak());
                        ui.end_row();
                        let Some(k) = st.cue.filter(|&k| k < st.cues.len()) else {
                            return;
                        };
                        let edit = !st.cues[k].embedded();
                        for p in 0..st.cues[k].params.len() {
                            let (n, v) = st.cues[k].params[p].clone();
                            let sel = st.param == Some(p);
                            let (a, a2) = cell(ui, st, (k, 2, p), &n, sel, 110.0);
                            let (b, b2) = cell(ui, st, (k, 3, p), &v, sel, 110.0);
                            if a || b {
                                st.commit();
                                st.param = Some(p);
                            }
                            if edit && (a2 || b2) {
                                st.commit();
                                st.param = Some(p);
                                st.editing = Some(Editing {
                                    cue: k,
                                    column: if b2 { 3 } else { 2 },
                                    param: p,
                                    text: if b2 { v } else { n },
                                });
                            }
                            ui.end_row();
                        }
                    });
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State {
            name: "cuePoints".into(),
            cues: Vec::new(),
            cue: None,
            param: None,
            editing: None,
        }
    }

    /// Legacy 5.5's dialog, step by step: two new cue points, two parameters on the
    /// second, renamed "b", times 1.5 and 3 (the list re-sorts), then the value saved.
    #[test]
    fn dialog_steps_as_legacy() {
        let mut st = state();
        st.add_cue();
        st.add_cue();
        assert_eq!(st.cue, Some(1));
        st.add_param();
        st.add_param();
        assert_eq!(
            st.cues[1].params,
            [
                ("Name_0".to_owned(), "Value_0".to_owned()),
                ("Name_1".to_owned(), "Value_1".to_owned())
            ]
        );
        st.editing = Some(Editing {
            cue: 1,
            column: 0,
            param: 0,
            text: "b".into(),
        });
        st.commit();
        assert_eq!(st.cue, Some(1));
        st.editing = Some(Editing {
            cue: 1,
            column: 1,
            param: 0,
            text: "1.5".into(),
        });
        st.commit();
        assert_eq!(st.cue, None);
        st.editing = Some(Editing {
            cue: 0,
            column: 1,
            param: 0,
            text: "3".into(),
        });
        st.commit();
        assert_eq!(
            cp::write(&st.cues),
            "t,1500,n,b,t,2,d,0,p,2,Name_0,Value_0,Name_1,Value_1,t,3000,n,New Cue Point,t,2,d,0,p,0"
        );
        // − on the first: the next one chosen.
        st.cue = Some(0);
        st.remove_cue();
        assert_eq!(st.cue, Some(0));
        assert_eq!(st.cues[0].name, "New Cue Point");
    }

    /// Event and navigation cue points can't be removed or given parameters.
    #[test]
    fn embedded_cue_points_not_editable() {
        let mut st = state();
        st.cues.push(CuePoint {
            kind: Kind::Event,
            ..new_cue()
        });
        st.cue = Some(0);
        st.remove_cue();
        st.add_param();
        assert_eq!(st.cues.len(), 1);
        assert!(st.cues[0].params.is_empty());
    }
}
