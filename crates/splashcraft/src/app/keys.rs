//! Keys pressed in the window, as commands.

use crate::*;

/// Keys two tools share (legacy 5.5): the key gives the one it gave last, and pressed while that
/// one is chosen, the other.
pub(crate) const SHARED_TOOL_KEYS: [(egui::Key, session::Tool, session::Tool); 3] = [
    (
        egui::Key::R,
        session::Tool::Rectangle,
        session::Tool::RectanglePrimitive,
    ),
    (
        egui::Key::O,
        session::Tool::Oval,
        session::Tool::OvalPrimitive,
    ),
    (
        egui::Key::B,
        session::Tool::Brush,
        session::Tool::SprayBrush,
    ),
];

impl App {
    /// The commands for this frame's key presses, in the keyboard shortcut set in use.
    pub(crate) fn keys(&self, ui: &egui::Ui) -> Vec<Command> {
        // A dialog takes the keys while it is open.
        if modal::is_open(ui.ctx()) {
            return Vec::new();
        }
        let mut out = self.builtin_keys(ui);
        let script = self.actions.typing(ui.ctx());
        let editing = script
            || self.movie_typing()
            || self.session.as_ref().is_some_and(|s| s.text_edit.is_some());
        if !ui.ctx().egui_wants_keyboard_input() || editing {
            let pressed = shortcuts::pressed(&self.key_input(ui));
            shortcuts::remap(&pressed, &mut out);
        }
        if self.movie_in_front() {
            // Test Movie's tab: its own shortcuts are the tab's, and nothing edits the document
            // behind it.
            let off = self.test_movie.as_ref().is_some_and(|t| t.keys_off());
            out.retain(|c| {
                *c == Command::Quit
                    || !off
                        && matches!(
                            c,
                            Command::Open
                                | Command::NewDialog
                                | Command::Save
                                | Command::SaveAs
                                | Command::SaveAll
                                | Command::CloseAll
                                | Command::NextDocument(_)
                                | Command::TestMovie
                                | Command::TestScene
                                | Command::Publish
                                | Command::PublishSettings
                                | Command::PublishPreview(_)
                                | Command::Help
                                | Command::ShowPanel(_)
                                | Command::TogglePanel(_)
                                | Command::ToggleTools
                                | Command::HidePanels
                        )
            });
            return out;
        }
        if script {
            // The editor has its own keys. Those of the file, the movie, the timeline, the zoom and
            // the panels work from it too, those that edit what is selected on the Stage don't.
            use session::FrameAction as F;
            let own = ui.input(shortcuts::actions_panel_key);
            out.retain(|c| {
                let app = matches!(
                    c,
                    Command::ZoomIn
                        | Command::ZoomOut
                        | Command::Zoom(_)
                        | Command::Magnify(_)
                        | Command::Frames(
                            F::InsertFrame
                                | F::RemoveFrames
                                | F::InsertKeyframe
                                | F::InsertBlankKeyframe
                                | F::ClearKeyframe
                        )
                        | Command::ShowPanel(_)
                        | Command::TogglePanel(_)
                        | Command::ShowBottom(_)
                        | Command::ToggleTools
                        | Command::HidePanels
                );
                (app && !own)
                    || matches!(
                        c,
                        Command::Open
                            | Command::NewDialog
                            | Command::Save
                            | Command::SaveAs
                            | Command::SaveAll
                            | Command::Close
                            | Command::CloseAll
                            | Command::Quit
                            | Command::NextDocument(_)
                            | Command::TestMovie
                            | Command::TestScene
                            | Command::Publish
                            | Command::PublishSettings
                            | Command::PublishPreview(_)
                            | Command::Help
                    )
            });
        }
        out
    }

    /// Whether Test Movie's tab is in front of the documents.
    fn movie_in_front(&self) -> bool {
        self.movie_tab && self.test_movie.as_ref().is_some_and(|t| t.in_tab)
    }

    /// Whether the keys go to that movie.
    fn movie_typing(&self) -> bool {
        self.movie_in_front()
            && (self.test_movie.as_ref()).is_some_and(test_movie::TestMovie::view_focused)
    }

    /// This frame's input for the app's shortcuts: while a field is edited, without the keys the
    /// field takes (characters, caret keys, Cut/Copy/Paste, Select All), so the others (F-keys,
    /// Undo, zoom, Save…) still work as in legacy 5.5.
    pub(crate) fn key_input(&self, ui: &egui::Ui) -> egui::InputState {
        let mut input = ui.input(|i| i.clone());
        if self.session.as_ref().is_some_and(|s| s.text_edit.is_some())
            || self.movie_typing()
            || self.actions.typing(ui.ctx())
        {
            input.events.retain(|e| !text_owns(e));
        }
        input
    }

    /// The built-in set's commands for this frame's key presses.
    pub(crate) fn builtin_keys(&self, ui: &egui::Ui) -> Vec<Command> {
        // A focused widget takes the keys, except the stage while it edits a field (it
        // holds the focus then).
        let editing = self.session.as_ref().is_some_and(|s| s.text_edit.is_some())
            || self.movie_typing()
            || self.actions.typing(ui.ctx());
        if ui.ctx().egui_wants_keyboard_input() && !editing {
            return Vec::new();
        }
        // The Text menu's shortcuts, also while a field is edited (on its characters).
        let text = ui.input(|i| {
            use properties::TextOp;
            // Each key press with its own modifiers.
            i.events.iter().find_map(|e| {
                // Ctrl+Shift+C comes as a copy event (egui-winit): Align Center.
                if matches!(e, egui::Event::Copy)
                    && i.modifiers.command
                    && i.modifiers.shift
                    && !i.modifiers.alt
                {
                    return Some(TextOp::Align("center"));
                }
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } = e
                else {
                    return None;
                };
                if !m.command {
                    return None;
                }
                let shifted = [
                    (egui::Key::P, TextOp::Plain),
                    (egui::Key::B, TextOp::Bold),
                    (egui::Key::I, TextOp::Italic),
                    (egui::Key::L, TextOp::Align("left")),
                    (egui::Key::C, TextOp::Align("center")),
                    (egui::Key::R, TextOp::Align("right")),
                    (egui::Key::J, TextOp::Align("justify")),
                ];
                let alted = [
                    (egui::Key::ArrowRight, TextOp::SpacingUp),
                    (egui::Key::ArrowLeft, TextOp::SpacingDown),
                    (egui::Key::ArrowUp, TextOp::SpacingReset),
                ];
                let table: &[(egui::Key, TextOp)] = match (m.shift, m.alt) {
                    (true, false) => &shifted,
                    (false, true) => &alted,
                    _ => &[],
                };
                table.iter().find(|(k, _)| k == key).map(|(_, op)| *op)
            })
        });
        let text_cmd: Vec<Command> = text.map(Command::TextOp).into_iter().collect();
        if !text_cmd.is_empty() {
            return text_cmd;
        }
        // While a field is edited it takes its own keys; the rest are the app's.
        let input = self.key_input(ui);
        {
            let i = &input;
            let mut out = Vec::new();
            let cmd = i.modifiers.command;
            if cmd && !i.modifiers.shift && i.key_pressed(egui::Key::O) {
                out.push(Command::Open);
            }
            // Import to Stage (legacy 5.5).
            if cmd && !i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::R) {
                out.push(Command::Import(true));
            }
            if cmd && !i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::N) {
                out.push(Command::NewDialog);
            }
            if cmd && !i.modifiers.alt && i.key_pressed(egui::Key::S) {
                out.push(if i.modifiers.shift {
                    Command::SaveAs
                } else {
                    Command::Save
                });
            }
            if cmd && i.key_pressed(egui::Key::J) {
                out.push(Command::DocumentSettings);
            }
            if cmd && i.key_pressed(egui::Key::Tab) {
                out.push(Command::NextDocument(i.modifiers.shift));
            }
            // Legacy 5.5's: Edit Symbols ⌘E, Pasteboard ⇧⌘W, Hide Edges ⇧⌘E, Advanced Smooth ⇧⌥⌘M,
            // Advanced Straighten ⇧⌥⌘N, Duplicate Window ⌥⌘K.
            let (alt, shift) = (i.modifiers.alt, i.modifiers.shift);
            if cmd && !alt && !shift && i.key_pressed(egui::Key::E) {
                out.push(Command::EditSymbols);
            }
            if cmd && shift && !alt && i.key_pressed(egui::Key::W) {
                out.push(Command::TogglePasteboard);
            }
            if cmd && shift && !alt && i.key_pressed(egui::Key::E) {
                out.push(Command::ToggleHideEdges);
            }
            if cmd && shift && alt && i.key_pressed(egui::Key::M) {
                out.push(Command::AdvancedSmoothDialog);
            }
            if cmd && shift && alt && i.key_pressed(egui::Key::N) {
                out.push(Command::AdvancedStraightenDialog);
            }
            if cmd && alt && !shift && i.key_pressed(egui::Key::K) {
                out.push(Command::DuplicateWindow);
            }
            // (Shift: View ▸ Pasteboard.)
            if cmd && !i.modifiers.shift && i.key_pressed(egui::Key::W) {
                out.push(if i.modifiers.alt {
                    Command::CloseAll
                } else {
                    Command::Close
                });
            }
            if cmd && (i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus)) {
                out.push(Command::ZoomIn);
            }
            if cmd && i.key_pressed(egui::Key::Minus) {
                out.push(Command::ZoomOut);
            }
            if cmd && i.key_pressed(egui::Key::Z) {
                // Remove Transform.
                out.push(if i.modifiers.shift {
                    Command::Transform(ide_command::transform::Op::RemoveTransform)
                } else {
                    Command::Undo
                });
            }
            // Modify ▸ Transform: Rotate 90° CW / CCW (Ctrl+Shift+9 / 7), Scale and Rotate
            // (Ctrl+Alt+S).
            if cmd && i.modifiers.shift && !i.modifiers.alt {
                if i.key_pressed(egui::Key::Num9) {
                    out.push(Command::Transform(ide_command::transform::Op::Rotate(90.0)));
                }
                if i.key_pressed(egui::Key::Num7) {
                    out.push(Command::Transform(ide_command::transform::Op::Rotate(
                        -90.0,
                    )));
                }
            }
            if cmd && i.key_pressed(egui::Key::Quote) {
                out.push(Command::ToggleView(if i.modifiers.shift {
                    ViewToggle::SnapToGrid
                } else {
                    ViewToggle::ShowGrid
                }));
            }
            // View ▸ Rulers: Ctrl+Alt+Shift+R; Show Guides Ctrl+; and Snap to Guides
            // Ctrl+Shift+;.
            if cmd && i.modifiers.alt && i.modifiers.shift && i.key_pressed(egui::Key::R) {
                out.push(Command::ToggleView(ViewToggle::Rulers));
            }
            // View ▸ Preview Mode: Ctrl+Alt+Shift+O, F, A, T.
            if cmd && i.modifiers.alt && i.modifiers.shift {
                use session::PreviewMode as Pm;
                for (k, m) in [
                    (egui::Key::O, Pm::Outlines),
                    (egui::Key::F, Pm::Fast),
                    (egui::Key::A, Pm::AntiAlias),
                    (egui::Key::T, Pm::AntiAliasText),
                ] {
                    if i.key_pressed(k) {
                        out.push(Command::Preview(m));
                    }
                }
            }
            if cmd && i.key_pressed(egui::Key::Semicolon) {
                out.push(Command::ToggleView(if i.modifiers.shift {
                    ViewToggle::SnapToGuides
                } else {
                    ViewToggle::ShowGuides
                }));
            }
            if cmd && i.modifiers.shift && i.key_pressed(egui::Key::U) {
                out.push(Command::ToggleView(ViewToggle::SnapToObjects));
            }
            if cmd && i.modifiers.shift && i.key_pressed(egui::Key::D) {
                out.push(Command::DistributeToLayers);
            }
            if cmd && i.modifiers.alt && i.key_pressed(egui::Key::S) {
                // With Shift: File ▸ Export ▸ Export Movie (Opt+Shift+Cmd+S).
                out.push(if i.modifiers.shift {
                    Command::Export(export_ui::Kind::Movie)
                } else {
                    Command::ScaleRotateDialog
                });
            }
            // Modify ▸ Align: Ctrl+Alt+1 … 6.
            if cmd && i.modifiers.alt {
                use ide_command::align::{Edge, Op};
                let keys = [
                    (egui::Key::Num1, Edge::Left),
                    (egui::Key::Num2, Edge::HCenter),
                    (egui::Key::Num3, Edge::Right),
                    (egui::Key::Num4, Edge::Top),
                    (egui::Key::Num5, Edge::VCenter),
                    (egui::Key::Num6, Edge::Bottom),
                ];
                for (k, e) in keys {
                    if i.key_pressed(k) {
                        out.push(Command::Align(Op::Align(e)));
                    }
                }
                if i.key_pressed(egui::Key::Num8) {
                    out.push(Command::AlignToStage);
                }
            }
            if !cmd && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::F9) {
                // As Window ▸ Actions.
                out.push(Command::TogglePanel(
                    PANEL_TABS
                        .iter()
                        .position(|(t, _, _)| *t == "ACTIONS")
                        .unwrap_or(0),
                ));
            }
            if cmd && !i.modifiers.shift && i.key_pressed(egui::Key::F2) {
                out.push(Command::ToggleTools);
            }
            // F2 Output, Alt+F2 Compiler Errors, Ctrl+Alt+T Timeline, F4 Hide Panels.
            if !cmd && !i.modifiers.shift && i.key_pressed(egui::Key::F2) {
                out.push(Command::ShowBottom(if i.modifiers.alt { 2 } else { 1 }));
            }
            if cmd && i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::T) {
                out.push(Command::ShowBottom(0));
            }
            // View ▸ Show Shape Hints, Modify ▸ Shape ▸ Add Shape Hint.
            if cmd && i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::H) {
                out.push(Command::ToggleShapeHints);
            }
            if cmd && i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::H) {
                out.push(Command::AddShapeHint);
            }
            if !cmd && i.modifiers.alt && i.key_pressed(egui::Key::F3) {
                out.push(Command::TogglePanel(
                    PANEL_TABS
                        .iter()
                        .position(|(t, _, _)| *t == "MOVIE EXPLORER")
                        .unwrap_or(0),
                ));
            }
            if !cmd && !i.modifiers.any() && i.key_pressed(egui::Key::F4) {
                out.push(Command::HidePanels);
            }
            if !cmd && !i.modifiers.any() && i.key_pressed(egui::Key::F1) {
                out.push(Command::Help);
            }
            if cmd && !i.modifiers.shift && i.key_pressed(egui::Key::F7) {
                out.push(Command::TogglePanel(
                    PANEL_TABS
                        .iter()
                        .position(|(t, _, _)| *t == "COMPONENTS")
                        .unwrap_or(0),
                ));
            }
            if cmd && i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::O) {
                out.push(Command::OpenExternalLibrary);
            }
            // F12 Publish Preview ▸ Default, Shift+F12 Publish, Ctrl+Shift+F12 Publish
            // Settings.
            if i.modifiers.is_none() && i.key_pressed(egui::Key::F12) {
                out.push(Command::PublishPreview(Preview::Default));
            }
            if i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::F12) {
                out.push(if cmd {
                    Command::PublishSettings
                } else {
                    Command::Publish
                });
            }
            // Modify ▸ Arrange ▸ Lock (Ctrl+Alt+L) and Unlock All (Ctrl+Alt+Shift+L).
            if cmd && i.modifiers.alt && i.key_pressed(egui::Key::L) {
                out.push(if i.modifiers.shift {
                    Command::UnlockAll
                } else {
                    Command::Lock
                });
            }
            // Panels: Ctrl+K Align, Shift+F9 Color, Ctrl+I Info, Ctrl+F9 Swatches, Ctrl+T
            // Transform, Ctrl+F10 History, Shift+F2 Scene (legacy 5.5's keys).
            for (c, sh, k, menu) in [
                (true, false, egui::Key::K, "Align"),
                (false, true, egui::Key::F9, "Color"),
                (true, false, egui::Key::I, "Info"),
                (true, false, egui::Key::F9, "Swatches"),
                (true, false, egui::Key::T, "Transform"),
                (true, false, egui::Key::F10, "Other Panels ▸ History"),
                (false, true, egui::Key::F2, "Scene"),
                (false, true, egui::Key::F11, "Accessibility"),
                (false, true, egui::Key::F7, "Component Inspector"),
                (true, false, egui::Key::F11, "Strings"),
                (true, false, egui::Key::L, "Library"),
                (true, false, egui::Key::F3, "Properties"),
                (false, true, egui::Key::F3, "Behaviors"),
            ] {
                if cmd == c
                    && i.modifiers.shift == sh
                    && !i.modifiers.alt
                    && i.key_pressed(k)
                    && let Some(t) = PANEL_TABS.iter().position(|(_, m, _)| m.ends_with(menu))
                {
                    out.push(Command::TogglePanel(t));
                }
            }
            // Shift+F8 Project.
            if i.key_pressed(egui::Key::F8) {
                let project = PANEL_TABS.iter().position(|(_, m, _)| *m == "Project");
                out.push(match project {
                    _ if cmd => Command::NewSymbol,
                    Some(t) if i.modifiers.shift => Command::TogglePanel(t),
                    _ => Command::ConvertToSymbol,
                });
            }
            // Timeline: F5 / Shift+F5 insert / remove frames, F6 / Shift+F6 insert / clear
            // keyframe, F7 blank keyframe, Alt+Backspace clear frames, Ctrl+Alt+A select
            // all frames.
            let shift = i.modifiers.shift;
            for (k, plain, shifted) in [
                (
                    egui::Key::F5,
                    FrameAction::InsertFrame,
                    Some(FrameAction::RemoveFrames),
                ),
                (
                    egui::Key::F6,
                    FrameAction::InsertKeyframe,
                    Some(FrameAction::ClearKeyframe),
                ),
                (egui::Key::F7, FrameAction::InsertBlankKeyframe, None),
            ] {
                if !cmd && i.key_pressed(k) {
                    match (shift, shifted) {
                        (false, _) => out.push(Command::Frames(plain)),
                        (true, Some(a)) => out.push(Command::Frames(a)),
                        _ => {}
                    }
                }
            }
            if i.modifiers.alt && !cmd && i.key_pressed(egui::Key::Backspace) {
                out.push(Command::Frames(FrameAction::ClearFrames));
            }
            if cmd && i.modifiers.alt && i.key_pressed(egui::Key::B) {
                out.push(Command::SimpleButtons);
            }
            // Control ▸ Enable Simple Frame Actions, Mute Sounds, Test Scene.
            if cmd && i.modifiers.alt && !i.modifiers.shift {
                if i.key_pressed(egui::Key::F) {
                    out.push(Command::PlayOption(2));
                }
                if i.key_pressed(egui::Key::M) {
                    out.push(Command::PlayOption(3));
                }
                if i.key_pressed(egui::Key::Enter) {
                    out.push(Command::TestScene);
                }
            }
            if cmd && i.modifiers.alt && i.modifiers.shift && i.key_pressed(egui::Key::A) {
                // View ▸ Preview Mode ▸ Anti-Alias (above).
            } else if cmd && i.modifiers.alt && i.key_pressed(egui::Key::A) {
                out.push(Command::SelectAllFrames);
            } else if cmd && i.key_pressed(egui::Key::A) {
                out.push(if i.modifiers.shift {
                    Command::DeselectAll
                } else {
                    Command::SelectAll
                });
            }
            // Edit ▸ Find and Replace, Find Next.
            if cmd && !i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::F) {
                out.push(Command::FindAndReplace);
            }
            if !cmd && !i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::F3) {
                out.push(Command::FindNext);
            }
            // Cut / Copy / Paste (Ctrl+X / C / V; Paste in Place with Shift), and the
            // frames' (with Alt). The platform sends these as clipboard events, not keys.
            for e in &i.events {
                let alt = i.modifiers.alt;
                match e {
                    egui::Event::Cut => out.push(if alt {
                        Command::Frames(FrameAction::CutFrames)
                    } else {
                        Command::Cut
                    }),
                    // Optimize… ⇧⌥⌘C.
                    egui::Event::Copy if alt && i.modifiers.shift => {
                        out.push(Command::OptimizeDialog);
                    }
                    egui::Event::Copy => out.push(if alt {
                        Command::Frames(FrameAction::CopyFrames)
                    } else {
                        Command::Copy
                    }),
                    egui::Event::Paste(_) => out.push(if alt {
                        Command::Frames(FrameAction::PasteFrames)
                    } else {
                        Command::Paste(!i.modifiers.shift)
                    }),
                    _ => {}
                }
            }
            if cmd && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::Q) {
                out.push(Command::Quit);
            }
            if cmd && i.key_pressed(egui::Key::G) {
                out.push(if i.modifiers.shift {
                    Command::Ungroup
                } else {
                    Command::Group
                });
            }
            // Modify ▸ Arrange: Ctrl+Shift+Up / Ctrl+Up / Ctrl+Down / Ctrl+Shift+Down.
            if cmd && i.key_pressed(egui::Key::ArrowUp) {
                out.push(Command::Arrange(if i.modifiers.shift {
                    ide_command::Arrange::Front
                } else {
                    ide_command::Arrange::Forward
                }));
            }
            if cmd && i.key_pressed(egui::Key::ArrowDown) {
                out.push(Command::Arrange(if i.modifiers.shift {
                    ide_command::Arrange::Back
                } else {
                    ide_command::Arrange::Backward
                }));
            }
            if cmd && !i.modifiers.alt && i.key_pressed(egui::Key::B) {
                out.push(Command::BreakApart);
            }
            if cmd && i.key_pressed(egui::Key::Y) {
                out.push(Command::Redo);
            }
            if cmd && !i.modifiers.alt && !i.modifiers.shift {
                for (k, c) in [
                    (egui::Key::Num1, Command::Zoom(1.0)),
                    (egui::Key::Num2, Command::Magnify(Magnify::Frame)),
                    (egui::Key::Num3, Command::Magnify(Magnify::All)),
                    (egui::Key::Num4, Command::Zoom(4.0)),
                    (egui::Key::Num8, Command::Zoom(8.0)),
                ] {
                    if i.key_pressed(k) {
                        out.push(c);
                    }
                }
                if i.key_pressed(egui::Key::D) {
                    out.push(Command::Duplicate);
                }
            }
            // Workspace Accessibility (legacy 3 help): ⌘F6 / ⇧⌘F6 panel focus, ⌥⌘Home Select Stage.
            if cmd && !i.modifiers.alt && i.key_pressed(egui::Key::F6) {
                out.push(Command::PanelFocus(!i.modifiers.shift));
            }
            if cmd && i.modifiers.alt && !i.modifiers.shift && i.key_pressed(egui::Key::Home) {
                out.push(Command::SelectStage);
            }
            // Ctrl+Enter Test Movie.
            if cmd && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::Enter) {
                out.push(Command::TestMovie);
            }
            if !cmd {
                if i.key_pressed(egui::Key::Enter) && !self.stage.pen_active() {
                    out.push(Command::PlayStop);
                }
                // Shift+, and Shift+. Rewind and Go To End (legacy 5.5's Control menu).
                if i.key_pressed(egui::Key::Comma) {
                    out.push(if i.modifiers.shift {
                        Command::Rewind
                    } else {
                        Command::Step(-1)
                    });
                }
                if i.key_pressed(egui::Key::Period) {
                    out.push(if i.modifiers.shift {
                        Command::End
                    } else {
                        Command::Step(1)
                    });
                }
                let big = if i.modifiers.shift { 10.0 } else { 1.0 };
                for (k, dx, dy) in [
                    (egui::Key::ArrowLeft, -big, 0.0),
                    (egui::Key::ArrowRight, big, 0.0),
                    (egui::Key::ArrowUp, 0.0, -big),
                    (egui::Key::ArrowDown, 0.0, big),
                ] {
                    if i.key_pressed(k) {
                        out.push(Command::Nudge(dx, dy));
                    }
                }
                if i.key_pressed(egui::Key::V) {
                    out.push(Command::Tool(session::Tool::Selection));
                }
                if i.key_pressed(egui::Key::Q) {
                    out.push(Command::Tool(session::Tool::FreeTransform));
                }
                if (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                    && !i.modifiers.alt
                {
                    out.push(Command::Delete);
                }
                if i.key_pressed(egui::Key::J) {
                    out.push(Command::ToggleObjectDrawing);
                }
                // D: the 3D tools' Global Transform option.
                if i.key_pressed(egui::Key::D)
                    && self.session.as_ref().is_some_and(|s| {
                        matches!(
                            s.tool,
                            session::Tool::Rotation3D | session::Tool::Translation3D
                        )
                    })
                {
                    out.push(Command::ToggleGlobal3D);
                }
                // M: the Bone tool, or the Bind tool when Bone is chosen (and back), as legacy 5.5
                // toggles them.
                if i.key_pressed(egui::Key::M) {
                    out.push(Command::Tool(
                        if self
                            .session
                            .as_ref()
                            .is_some_and(|s| s.tool == session::Tool::Bone)
                        {
                            session::Tool::Bind
                        } else {
                            session::Tool::Bone
                        },
                    ));
                }
                for (k, t) in [
                    (egui::Key::S, session::Tool::InkBottle),
                    (egui::Key::Y, session::Tool::Pencil),
                    (egui::Key::U, session::Tool::Deco),
                    (egui::Key::E, session::Tool::Eraser),
                    (egui::Key::N, session::Tool::Line),
                    (egui::Key::K, session::Tool::PaintBucket),
                    (egui::Key::P, session::Tool::Pen),
                    (egui::Key::F, session::Tool::GradientTransform),
                    (egui::Key::A, session::Tool::Subselection),
                    (egui::Key::H, session::Tool::Hand),
                    (egui::Key::Z, session::Tool::Zoom),
                    (egui::Key::I, session::Tool::Eyedropper),
                    (egui::Key::L, session::Tool::Lasso),
                    (egui::Key::T, session::Tool::Text),
                    (egui::Key::Equals, session::Tool::AddAnchor),
                    (egui::Key::Minus, session::Tool::DeleteAnchor),
                    (egui::Key::C, session::Tool::ConvertAnchor),
                    (egui::Key::W, session::Tool::Rotation3D),
                    (egui::Key::G, session::Tool::Translation3D),
                ] {
                    if i.key_pressed(k) {
                        out.push(Command::Tool(t));
                    }
                }
                // R, O, B: the key's last tool; pressed again, the other one.
                let current = self.session.as_ref().map(|s| s.chosen_tool());
                for (k, (key, a, b)) in SHARED_TOOL_KEYS.iter().enumerate() {
                    if i.key_pressed(*key) {
                        out.push(Command::Tool(if current == Some(*a) {
                            *b
                        } else if current == Some(*b) {
                            *a
                        } else {
                            self.key_tools[k]
                        }));
                    }
                }
                // Tab / Shift-Tab: the next / previous object (Selection tool).
                if i.key_pressed(egui::Key::Tab)
                    && current == Some(session::Tool::Selection)
                    && self.session.as_ref().is_some_and(|s| s.text_edit.is_none())
                {
                    out.push(Command::TabSelect(i.modifiers.shift));
                }
                // View ▸ Go To: Home, Page Up, Page Down, End (legacy 5.5's).
                for (k, g) in [
                    (egui::Key::Home, GoTo::First),
                    (egui::Key::PageUp, GoTo::Previous),
                    (egui::Key::PageDown, GoTo::Next),
                    (egui::Key::End, GoTo::Last),
                ] {
                    if i.key_pressed(k) {
                        out.push(Command::GoTo(g));
                    }
                }
            }
            out
        }
    }
}
