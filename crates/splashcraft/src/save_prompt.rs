//! The unsaved-changes prompt legacy 5.5 shows when a changed document is closed (Mac legacy 5.5):
//! "Do you want to save the changes you made in the document “Untitled-464”?", "Your changes will
//! be lost if you don't save them.", and Don't Save at the left, Cancel and Save (the default) at
//! the right.

use crate::modal::DialogButton as _;
/// What the prompt was answered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Save,
    DontSave,
    Cancel,
}

/// The prompt's first line for document `name`.
pub fn question(name: &str) -> String {
    format!("Do you want to save the changes you made in the document “{name}”?")
}

/// Shows the prompt for document `name`; `Some` once it is answered. Enter is Save and
/// Escape is Cancel, as on the Mac.
pub fn show(ctx: &egui::Context, name: &str) -> Option<Choice> {
    let mut out = None;
    let r = crate::modal::alert(ctx, "save prompt", |ui| {
        ui.set_max_width(380.0);
        ui.label(egui::RichText::new(question(name)).strong());
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Your changes will be lost if you don't save them.").small());
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("Don't Save").clicked() {
                out = Some(Choice::DontSave);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Save").ok_clicked() {
                    out = Some(Choice::Save);
                }
                if ui.button("Cancel").cancel_clicked() {
                    out = Some(Choice::Cancel);
                }
            });
        });
    });
    if out.is_none() && r.should_close() {
        out = Some(Choice::Cancel);
    }
    out
}
