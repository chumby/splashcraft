//! Properties ▸ TOOL SETTINGS ▸ Options... and its Tool Settings dialog, as legacy 5.5 has them for
//! the PolyStar tool and other script tools: a row per setting of the tool's options file (a popup
//! for a list, text fields for numbers and text, a checkbox), Cancel and OK; OK clamps numbers to
//! their range.

use crate::modal::{DialogButton as _, ShowModal as _};
/// One setting in the dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// A popup: its items and the one chosen.
    Choice(Vec<String>, usize),
    /// A number typed as text, with its range; `whole` for an integer (else two decimals).
    Number {
        text: String,
        value: f64,
        min: f64,
        max: f64,
        whole: bool,
    },
    Check(bool),
    Text(String),
}

/// A setting's value after OK.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Choice(usize),
    Number(f64),
    Check(bool),
    Text(String),
}

impl Field {
    pub fn number(value: f64, min: f64, max: f64, whole: bool) -> Field {
        Field::Number {
            text: number_text(value, whole),
            value,
            min,
            max,
            whole,
        }
    }

    /// The value OK gives: a number clamped to its range (rounded if whole), the old one if
    /// the text isn't a number.
    pub fn value(&self) -> Value {
        match self {
            Field::Choice(_, i) => Value::Choice(*i),
            Field::Number {
                text,
                value,
                min,
                max,
                whole,
            } => {
                let v = text.trim().parse::<f64>().unwrap_or(*value);
                let v = if *whole { v.round() } else { v };
                Value::Number(v.clamp(*min, *max))
            }
            Field::Check(b) => Value::Check(*b),
            Field::Text(t) => Value::Text(t.clone()),
        }
    }
}

fn number_text(v: f64, whole: bool) -> String {
    if whole {
        format!("{}", v.round())
    } else {
        format!("{v:.2}")
    }
}

/// The open dialog: its rows (label, field).
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    pub rows: Vec<(String, Field)>,
    focused: bool,
}

impl Dialog {
    pub fn new(rows: Vec<(String, Field)>) -> Dialog {
        Dialog {
            rows,
            focused: false,
        }
    }
}

/// The TOOL SETTINGS section: its heading and Options... (`true` when clicked).
pub fn section(ui: &mut egui::Ui) -> bool {
    if !crate::properties::section(ui, "TOOL SETTINGS") {
        return false;
    }
    let clicked = ui
        .horizontal(|ui| {
            ui.add_space(60.0);
            ui.button("Options...")
                .on_hover_text("Tool options")
                .clicked()
        })
        .inner;
    ui.add_space(8.0);
    clicked
}

/// The Tool Settings dialog kept under `id` (opened by [`open`]): `Some(values)` on OK, the
/// dialog gone on OK or Cancel.
pub fn show(ctx: &egui::Context, id: egui::Id) -> Option<Vec<Value>> {
    let mut d: Dialog = ctx.data_mut(|m| m.get_temp(id))?;
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Tool Settings")
        .id(id.with("window"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show_modal(ctx, |ui| {
            egui::Grid::new(id.with("grid"))
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for (i, (label, f)) in d.rows.iter_mut().enumerate() {
                        ui.label(label.trim());
                        match f {
                            Field::Choice(items, cur) => {
                                egui::ComboBox::from_id_salt(id.with(i))
                                    .selected_text(items.get(*cur).cloned().unwrap_or_default())
                                    .show_ui(ui, |ui| {
                                        for (j, item) in items.iter().enumerate() {
                                            ui.selectable_value(cur, j, item);
                                        }
                                    });
                            }
                            Field::Number { text, .. } | Field::Text(text) => {
                                let r =
                                    ui.add(egui::TextEdit::singleline(text).desired_width(110.0));
                                // The first text field starts focused, its text selected.
                                if !d.focused {
                                    d.focused = true;
                                    r.request_focus();
                                    let mut st = egui::TextEdit::load_state(ui.ctx(), r.id)
                                        .unwrap_or_default();
                                    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                        egui::text::CCursor::new(0),
                                        egui::text::CCursor::new(text.chars().count()),
                                    )));
                                    st.store(ui.ctx(), r.id);
                                }
                            }
                            Field::Check(b) => {
                                ui.checkbox(b, "");
                            }
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").cancel_clicked();
                ok = ui.button("OK").ok_clicked();
            });
        });
    if ok || cancel {
        ctx.data_mut(|m| m.remove::<Dialog>(id));
        return ok.then(|| d.rows.iter().map(|(_, f)| f.value()).collect());
    }
    ctx.data_mut(|m| m.insert_temp(id, d));
    None
}

/// Opens the dialog under `id` with `rows`.
pub fn open(ctx: &egui::Context, id: egui::Id, rows: Vec<(String, Field)>) {
    ctx.data_mut(|m| m.insert_temp(id, Dialog::new(rows)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OK clamps to the options file's range, as legacy 5.5 (40 sides → 32, 1.7 → 1.00).
    #[test]
    fn ok_clamps_numbers() {
        let mut f = Field::number(5.0, 3.0, 32.0, true);
        assert_eq!(f, Field::number(5.0, 3.0, 32.0, true));
        if let Field::Number { text, .. } = &mut f {
            *text = "40".into();
        }
        assert_eq!(f.value(), Value::Number(32.0));
        let mut g = Field::number(0.5, 0.0, 1.0, false);
        if let Field::Number { text, .. } = &g {
            assert_eq!(text, "0.50");
        }
        if let Field::Number { text, .. } = &mut g {
            *text = "1.7".into();
        }
        assert_eq!(g.value(), Value::Number(1.0));
        if let Field::Number { text, .. } = &mut g {
            *text = "abc".into();
        }
        assert_eq!(g.value(), Value::Number(0.5));
    }
}
