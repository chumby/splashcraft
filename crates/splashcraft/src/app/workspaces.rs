//! Workspaces: the menu, its dialogs, choosing one.

use crate::*;

/// Manage Workspaces' state: the selected workspace, Rename's name being typed, the
/// Delete question showing.
#[derive(Default)]
pub(crate) struct ManageWs {
    pub(crate) sel: Option<String>,
    pub(crate) rename: Option<String>,
    pub(crate) ask_delete: bool,
}

pub(crate) fn workspace_items(ui: &mut egui::Ui, current: &str) -> Option<Command> {
    let mut out = None;
    let users = dock::user_workspaces();
    for name in users.iter().map(String::as_str).chain(
        dock::BUILT_IN
            .iter()
            .copied()
            .filter(|b| !users.iter().any(|u| u == b)),
    ) {
        if ui
            .add(egui::Button::new(name).selected(current == name))
            .clicked()
        {
            out = Some(Command::Workspace(name.to_owned()));
            ui.close();
        }
    }
    // Legacy 5.5's order (menu -533): Reset, New Workspace…, Manage Workspaces….
    ui.separator();
    if ui.button(format!("Reset '{}'", current)).clicked() {
        out = Some(Command::ResetWorkspace);
        ui.close();
    }
    if ui.button("New Workspace…").clicked() {
        out = Some(Command::NewWorkspace);
        ui.close();
    }
    if ui.button("Manage Workspaces…").clicked() {
        out = Some(Command::ManageWorkspaces);
        ui.close();
    }
    out
}

impl App {
    /// Window ▸ Workspace (and the switcher at the top right): the workspaces, New
    /// Workspace…, Manage Workspaces…, Reset.
    pub(crate) fn workspace_menu(&self, ui: &mut egui::Ui) -> Option<Command> {
        workspace_items(ui, &self.workspace)
    }

    /// Window ▸ Workspace ▸ New Workspace: the arrangement as it is, saved under a name.
    pub(crate) fn new_workspace_dialog(&mut self, ctx: &egui::Context) {
        self.workspace_alerts(ctx);
        let Some(name) = &mut self.new_workspace else {
            return;
        };
        let mut open = true;
        // Some(Some(name)): OK; Some(None): Cancel.
        let mut done: Option<Option<String>> = None;
        egui::Window::new("New Workspace")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(name);
                });
                ui.horizontal(|ui| {
                    if ui.button("OK").ok_clicked() {
                        done = Some(Some(name.trim().to_owned()));
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        done = Some(None);
                    }
                });
            });
        match done {
            Some(Some(n)) => {
                if let Some(why) = dock::bad_name(&n) {
                    self.ws_error = Some(why);
                } else if dock::user_workspaces().contains(&n) {
                    self.ws_overwrite = Some(n);
                } else {
                    self.new_workspace = None;
                    self.save_new_workspace(&n);
                }
            }
            Some(None) => self.new_workspace = None,
            None if !open => self.new_workspace = None,
            None => {}
        }
    }

    pub(crate) fn save_new_workspace(&mut self, n: &str) {
        if let Some(d) = &self.dock {
            match dock::save_workspace(n, d) {
                Ok(()) => self.workspace = n.to_owned(),
                Err(e) => self.status = e,
            }
        }
    }

    /// A Yes / No question in a modal (`Some(true)`: Yes; closed: No).
    pub(crate) fn yes_no(ctx: &egui::Context, id: &str, text: &str) -> Option<bool> {
        let r = crate::modal::alert(ctx, id, |ui| {
            ui.set_max_width(380.0);
            ui.label(text);
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Yes").ok_clicked() {
                    Some(true)
                } else if ui.button("No").cancel_clicked() {
                    Some(false)
                } else {
                    None
                }
            })
            .inner
        });
        r.inner.or(r.should_close().then_some(false))
    }

    /// The workspace dialogs' alerts: a refused name (OK), overwrite an existing one?
    pub(crate) fn workspace_alerts(&mut self, ctx: &egui::Context) {
        if let Some(text) = self.ws_error.clone() {
            let r = crate::modal::alert(ctx, "ws error", |ui| {
                ui.set_max_width(380.0);
                ui.label(text);
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.button("OK").only_clicked()
                })
                .inner
            });
            if r.inner || r.should_close() {
                self.ws_error = None;
            }
            return;
        }
        if let Some(name) = self.ws_overwrite.clone() {
            match Self::yes_no(ctx, "ws overwrite", dock::EXISTS_ASK) {
                Some(true) => {
                    self.ws_overwrite = None;
                    self.new_workspace = None;
                    self.save_new_workspace(&name);
                }
                Some(false) => self.ws_overwrite = None,
                None => {}
            }
        }
    }

    /// Window ▸ Workspace ▸ Manage Workspaces…: the saved workspaces with Rename… and Delete
    /// (legacy 5.5's dialog -526; its `workspace.strings` messages).
    pub(crate) fn manage_workspaces_dialog(&mut self, ctx: &egui::Context) {
        let Some(m) = &mut self.manage_ws else {
            return;
        };
        let users = dock::user_workspaces();
        if m.sel.as_ref().is_none_or(|s| !users.contains(s)) {
            m.sel = users.first().cloned();
        }
        let mut open = true;
        let mut close = false;
        let mut error = None;
        egui::Window::new("Manage Workspaces")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Frame::new()
                        .stroke(egui::Stroke::new(1.0, crate::theme::gray(0x99)))
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(220.0, 140.0));
                            ui.vertical(|ui| {
                                for n in &users {
                                    if ui.selectable_label(m.sel.as_ref() == Some(n), n).clicked() {
                                        m.sel = Some(n.clone());
                                        m.rename = None;
                                    }
                                }
                            });
                        });
                    ui.vertical(|ui| {
                        let any = m.sel.is_some();
                        if ui.add_enabled(any, egui::Button::new("Rename…")).clicked() {
                            m.rename = m.sel.clone();
                        }
                        if ui.add_enabled(any, egui::Button::new("Delete")).clicked() {
                            m.ask_delete = true;
                        }
                        ui.add_space(12.0);
                        if ui.button("OK").only_clicked() {
                            close = true;
                        }
                    });
                });
            });
        // Rename Workspace: the new name.
        if let (Some(old), Some(name)) = (m.sel.clone(), &mut m.rename) {
            let mut done = None;
            egui::Window::new("Rename Workspace")
                .collapsible(false)
                .resizable(false)
                .show_modal(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(name);
                    });
                    ui.horizontal(|ui| {
                        if ui.button("OK").ok_clicked() {
                            done = Some(true);
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            done = Some(false);
                        }
                    });
                });
            match done {
                Some(true) => {
                    let new = name.trim().to_owned();
                    if let Some(why) = dock::bad_name(&new) {
                        error = Some(why);
                    } else if new == old {
                        m.rename = None;
                    } else if users.contains(&new) {
                        error = Some(dock::RENAME_FAILED.to_owned());
                    } else if let Err(e) = dock::rename_workspace(&old, &new) {
                        error = Some(e);
                    } else {
                        if self.workspace == old {
                            self.workspace = new.clone();
                        }
                        m.sel = Some(new);
                        m.rename = None;
                    }
                }
                Some(false) => m.rename = None,
                None => {}
            }
        }
        if m.ask_delete {
            match Self::yes_no(ctx, "ws delete", dock::DELETE_ASK) {
                Some(true) => {
                    m.ask_delete = false;
                    if let Some(n) = m.sel.take()
                        && let Err(e) = dock::delete_workspace(&n)
                    {
                        error = Some(e);
                    }
                }
                Some(false) => m.ask_delete = false,
                None => {}
            }
        }
        if close || !open {
            self.manage_ws = None;
        }
        if error.is_some() {
            self.ws_error = error;
        }
    }

    /// Switches to workspace `name` (the user's saved one, else the built-in), or resets it.
    pub(crate) fn set_workspace(&mut self, ctx: &egui::Context, name: &str, reset: bool) {
        let size = ctx.content_rect().size();
        let d = dock::load_workspace(name).or_else(|| dock::workspace(name, size));
        match d {
            Some(d) => {
                let _ = reset;
                self.dock = Some(d);
                self.workspace = name.to_owned();
                self.flyout = None;
                self.tools_hidden = false;
                if self.persist {
                    dock::save_current(name, self.dock.as_ref().expect("set"));
                }
            }
            None => self.status = format!("No workspace named {name}."),
        }
    }
}
