//! The stage's context menus.

use crate::*;

impl App {
    /// Whether a raw shape (not a drawing object) is in the selection.
    pub(crate) fn raw_shape_selected(&self) -> bool {
        self.session.as_ref().is_some_and(|s| {
            s.selection.iter().any(|er| {
                matches!(ide_command::element(&s.doc, &s.path(*er)),
                    Some(ide_model::PageElement::Shape(h)) if h.is_drawing_object != Some(true))
            })
        })
    }

    /// The selection's kind, for the stage's right-click menu.
    pub(crate) fn stage_menu_kind(&self) -> stage_menu::Kind {
        let Some(s) = &self.session else {
            return stage_menu::Kind::Stage;
        };
        let paths: Vec<_> = s.selection.iter().map(|er| s.path(*er)).collect();
        let selected: Vec<&ide_model::PageElement> = paths
            .iter()
            .filter_map(|p| ide_command::element(&s.doc, p))
            .collect();
        match stage_menu::Kind::of(&selected) {
            stage_menu::Kind::Symbol
                if matches!(selected.first(), Some(ide_model::PageElement::SymbolInstance(i))
                    if flv_stage::is_video_component(&s.doc, i)) =>
            {
                stage_menu::Kind::VideoComponent
            }
            k => k,
        }
    }

    /// A stage menu action's command (`None`: greyed) and tick.
    /// The stage bitmap's Edit, "Edit with <application>" as legacy 5.5 names it.
    pub(crate) fn edit_source_label(&self) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(s) = &self.session
            && let Some(src) = s.selected_bitmap().and_then(|n| s.item_source(&n))
            && let Some(app) = library_tools::default_app_name(std::path::Path::new(&src))
        {
            return format!("Edit with {app}");
        }
        "Edit".to_owned()
    }

    pub(crate) fn stage_act(&mut self, act: stage_menu::Act) -> (Option<Command>, bool) {
        use stage_menu::Act;
        let Some(s) = &mut self.session else {
            return (None, false);
        };
        match act {
            Act::ShowInLibrary => (Some(Command::ShowInLibrary), false),
            // On when the bitmap has a source file, as the Library's.
            Act::EditSource => (
                s.selected_bitmap()
                    .filter(|n| s.can_edit_source(n))
                    .map(Command::EditSource),
                false,
            ),
            Act::EditWith => (
                s.selected_bitmap()
                    .filter(|n| {
                        s.doc.dom.media.iter().flat_map(|l| l.iter()).any(|m| {
                            m.name.as_deref() == Some(n.as_str())
                                && m.source_external_filepath.is_some()
                        })
                    })
                    .map(Command::EditWith),
                false,
            ),
            Act::CentrePoint3D(set) => (
                s.selected_symbol().map(|_| Command::CentrePoint3D(set)),
                false,
            ),
            Act::EditInNewWindow => (
                (s.selection.len() == 1 && s.selected_symbol().is_some())
                    .then_some(Command::EditInNewWindow(None)),
                false,
            ),
            Act::CheckSpelling => (Some(Command::CheckSpelling), false),
            Act::Video(v) => {
                use flv_stage::VideoAct as V;
                let Some(path) = s.selected_flv() else {
                    return (None, false);
                };
                let fla = s.file.clone();
                let on = s.flv.preview_on(&path);
                let enabled = match v {
                    V::Preview | V::SetSource => true,
                    _ => s.flv.showing(&s.doc, &path, fla.as_deref()),
                };
                (enabled.then_some(Command::Video(v)), v == V::Preview && on)
            }
            Act::Scrollable => (
                s.text_scrollable_fields()
                    .then_some(Command::ToggleScrollable),
                s.text_is_scrollable(),
            ),
            Act::FindLink(fwd) => (
                (!s.linked_texts().is_empty()).then_some(Command::FindLink(fwd)),
                false,
            ),
            Act::SwapVideo => (s.selected_video().map(|_| Command::SwapVideo), false),
            Act::CopyMotion
            | Act::CopyMotionAs3
            | Act::SaveMotionPreset
            | Act::ReversePath
            | Act::Roving(_) => {
                // The clicked element's layer at the current frame, as the timeline's
                // command would have it.
                let Some(layer) = s.selection.first().map(|er| er.layer) else {
                    return (None, false);
                };
                let frame = s.current().frame;
                if !s.tweened_at(layer, frame) {
                    return (None, false);
                }
                let saved = s.frame_sel.replace(session::FrameSel {
                    layers: (layer, layer),
                    frames: (frame, frame + 1),
                });
                let (ok, inner) = match act {
                    Act::CopyMotion => (s.on_motion(), Command::Frames(FrameAction::CopyMotion)),
                    Act::ReversePath => (
                        s.frame_action_enabled(FrameAction::ReversePath),
                        Command::Frames(FrameAction::ReversePath),
                    ),
                    Act::Roving(on) => (
                        s.frame_action_enabled(FrameAction::Roving(on)),
                        Command::Frames(FrameAction::Roving(on)),
                    ),
                    Act::CopyMotionAs3 => (s.on_motion(), Command::CopyMotionAs3),
                    _ => (s.span_motion().is_some(), Command::SaveSpanPreset),
                };
                s.frame_sel = saved;
                (
                    ok.then(|| Command::AtFrame(layer, frame, Box::new(inner))),
                    false,
                )
            }
        }
    }

    /// The stage's right-click menu for the selection (`stage_menu`): each entry runs its
    /// main-menu command, ticked and greyed as that is.
    /// A right-click in a field being edited: legacy 5.5's text menu — menu 98 for static text
    /// (Edit always greyed), 88 for dynamic and input text (Find Previous/Next Link first, greyed
    /// without links).
    pub(crate) fn text_edit_menu(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        let stat = s.edited_text().is_some_and(|t| t.kind == "DOMStaticText");
        // As the object menu's: the next field with links (none: greyed).
        let links = !s.linked_texts().is_empty();
        let selected = s.text_range().is_some_and(|(a, b)| a < b);
        let clip = text_clip(ui.ctx());
        let mut close = false;
        if !stat {
            for (label, forward) in [("Find Previous Link", false), ("Find Next Link", true)] {
                if ui.add_enabled(links, egui::Button::new(label)).clicked() {
                    commands.push(Command::FindLink(forward));
                    close = true;
                }
            }
            ui.separator();
        }
        if ui.add_enabled(selected, egui::Button::new("Cut")).clicked() {
            text_clip_set(ui.ctx(), s);
            s.text_delete(true);
            close = true;
        }
        if ui
            .add_enabled(selected, egui::Button::new("Copy"))
            .clicked()
        {
            text_clip_set(ui.ctx(), s);
            close = true;
        }
        if ui
            .add_enabled(clip.is_some(), egui::Button::new("Paste"))
            .clicked()
            && let Some(t) = clip
        {
            text_paste(ui.ctx(), s, &t);
            close = true;
        }
        ui.separator();
        if ui.button("Select All").clicked() {
            let n = s
                .edited_text()
                .map_or(0, |t| ide_command::text::chars(t).len());
            s.text_caret(0, false);
            s.text_caret(n, true);
            close = true;
        }
        ui.separator();
        if stat {
            ui.add_enabled(false, egui::Button::new("Edit"));
            ui.separator();
        }
        if ui.button("Check Spelling…").clicked() {
            commands.push(Command::CheckSpelling);
            close = true;
        }
        if close {
            ui.close();
        }
    }

    pub(crate) fn stage_context_menu(&mut self, ui: &mut egui::Ui, commands: &mut Vec<Command>) {
        // A right-click on a shape hint: legacy 5.5's Hint Commands menu (menus.txt 119).
        if let Some(key) = self.stage.hint_menu {
            let (add, shown) = self.session.as_ref().map_or((false, false), |s| {
                (s.hints_at().is_some_and(|a| !a.end), s.show_hints)
            });
            for (label, cmd, on) in [
                ("Add Hint", Command::AddShapeHint, add),
                ("Remove Hint", Command::RemoveShapeHint(key), true),
                ("Remove All Hints", Command::RemoveAllHints, true),
            ] {
                if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                    commands.push(cmd);
                    ui.close();
                }
            }
            ui.separator();
            let label = if shown {
                "✔ Show Hints"
            } else {
                "Show Hints"
            };
            if ui.button(label).clicked() {
                commands.push(Command::ToggleShapeHints);
                ui.close();
            }
            return;
        }
        if self.session.as_ref().is_some_and(|s| s.text_edit.is_some()) {
            self.text_edit_menu(ui, commands);
            return;
        }
        let kind = self.stage_menu_kind();
        let entries = stage_menu::menu(kind);
        self.stage_menu_entries(ui, kind, &entries, commands);
    }

    pub(crate) fn stage_menu_entries(
        &mut self,
        ui: &mut egui::Ui,
        kind: stage_menu::Kind,
        entries: &[stage_menu::Entry],
        commands: &mut Vec<Command>,
    ) {
        use stage_menu::Entry;
        for e in entries {
            match e {
                Entry::Sep => {
                    ui.separator();
                }
                Entry::Sub(label, items) => {
                    // Greyed when nothing in it applies, as legacy 5.5's Motion Path; Arrange with
                    // a raw shape in the selection too.
                    let any = items.iter().any(|i| match i {
                        Entry::Item(_, Some((t, i))) => self.menu_enabled(t, i),
                        Entry::Act(_, act) => self.stage_act(*act).0.is_some(),
                        _ => false,
                    }) && !(*label == "Arrange" && self.raw_shape_selected());
                    ui.add_enabled_ui(any, |ui| {
                        ui.menu_button(*label, |ui| {
                            self.stage_menu_entries(ui, kind, items, commands);
                        });
                    });
                }
                Entry::Act(label, act) => {
                    let (command, checked) = self.stage_act(*act);
                    let text = if checked {
                        format!("✔ {label}")
                    } else if *act == stage_menu::Act::EditSource {
                        self.edit_source_label()
                    } else {
                        (*label).to_owned()
                    };
                    if ui
                        .add_enabled(command.is_some(), egui::Button::new(text))
                        .clicked()
                        && let Some(c) = command
                    {
                        commands.push(c);
                        ui.close();
                    }
                }
                Entry::Item(label, target) => {
                    let nothing = kind == stage_menu::Kind::Stage
                        && matches!(*label, "Cut" | "Copy" | "Deselect All");
                    let shape_tween =
                        *label == "Create Shape Tween" && stage_menu::shape_tween_greyed(kind);
                    let several = *label == "Edit Selected"
                        && self.session.as_ref().is_some_and(|s| s.selection.len() > 1);
                    let command = target.and_then(|(t, i)| {
                        (self.menu_enabled(t, i) && !nothing && !shape_tween && !several)
                            .then(|| Self::menu_command(t, i))
                            .flatten()
                    });
                    let checked = target.is_some_and(|(t, i)| self.menu_checked(t, i))
                        || (*label == "Actions" && self.menu_checked("Window", "Actions"));
                    let text = if checked {
                        format!("✔ {label}")
                    } else {
                        (*label).to_owned()
                    };
                    if ui
                        .add_enabled(command.is_some(), egui::Button::new(text))
                        .clicked()
                        && let Some(c) = command
                    {
                        commands.push(c);
                        ui.close();
                    }
                }
            }
        }
    }
}
