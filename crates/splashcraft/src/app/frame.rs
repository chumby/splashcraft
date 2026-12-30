//! Each frame of the window.

use crate::*;

impl eframe::App for App {
    /// A frame; a panic in it ends the program, after what is unsaved is kept.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(not(target_arch = "wasm32"))]
        self.guarded(|app| app.frame_ui(ui));
        #[cfg(target_arch = "wasm32")]
        self.frame_ui(ui);
    }

    /// Development aid for `SPLASHCRAFT_SHOT`: `SPLASHCRAFT_SHOT_CLICKS="x,y;x,y…"` clicks
    /// those window points (logical pixels), one every 10 frames from frame 20, before the
    /// screenshot (to show menus).
    ///
    /// `SPLASHCRAFT_SHOT_POINTER="c:x,y;d:x,y;m:x,y;u:x,y"`: pointer steps, one every 3
    /// frames from frame 20: `c` click, `r` right-click, `d` press, `m` move, `u` release
    /// (for drags);
    /// `k:Q` presses and releases a key (by egui name), `k:ctrl+S` with modifiers; `t:abc`
    /// types text; `h:cmd` (`shift`, `alt`, joined by `+`) holds modifiers until `h:`; `2:x,y`
    /// double-clicks.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Ctrl+V with no text on the clipboard (a picture): a paste too.
        if PASTE_KEY.swap(false, std::sync::atomic::Ordering::Relaxed)
            && !raw
                .events
                .iter()
                .any(|e| matches!(e, egui::Event::Paste(_)))
        {
            raw.events.push(egui::Event::Paste(String::new()));
        }
        if let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_POINTER") {
            let n = self.frames as usize;
            // Only the scripted pointer: the desktop's own cursor may be over the window.
            raw.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::PointerGone
                )
            });
            if let Some(pos) = self.shot_click.take() {
                for pressed in [true, false] {
                    raw.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: self.shot_held,
                    });
                }
            }
            // The frame after a key step with modifiers: let them go (egui takes a frame's
            // last ModifiersChanged, so it can't be in the key's own frame).
            if n >= 21
                && (n - 21).is_multiple_of(3)
                && v.split(';')
                    .nth((n - 21) / 3)
                    .is_some_and(|st| st.trim().starts_with("k:") && st.contains('+'))
            {
                raw.events
                    .push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
            }
            if n >= 20
                && (n - 20).is_multiple_of(3)
                && let Some(step) = v.split(';').nth((n - 20) / 3)
                && let Some(("h", held)) = step.trim().split_once(':')
            {
                let mut m = egui::Modifiers::NONE;
                for part in held.split('+') {
                    match part.trim() {
                        "ctrl" | "cmd" => m |= egui::Modifiers::COMMAND,
                        "shift" => m |= egui::Modifiers::SHIFT,
                        "alt" => m |= egui::Modifiers::ALT,
                        _ => {}
                    }
                }
                self.shot_held = m;
                raw.events.push(egui::Event::ModifiersChanged(m));
            }
            // Modifiers last as set (each frame again, in case the desktop's own change).
            if self.shot_held != egui::Modifiers::NONE {
                raw.events
                    .push(egui::Event::ModifiersChanged(self.shot_held));
            }
            if n >= 20
                && (n - 20).is_multiple_of(3)
                && let Some(step) = v.split(';').nth((n - 20) / 3)
                && let Some((kind, xy)) = step.split_once(':')
                && !(kind.trim() == "t" && {
                    raw.events.push(egui::Event::Text(xy.to_owned()));
                    true
                })
                && !(kind.trim() == "k" && {
                    // `ctrl+S`, `shift+Q`…: modifiers, then the key's egui name.
                    let mut parts: Vec<&str> = xy.trim().split('+').collect();
                    let name = parts.pop().unwrap_or("");
                    let mut modifiers = egui::Modifiers::NONE;
                    for m in parts {
                        match m.to_ascii_lowercase().as_str() {
                            "ctrl" | "cmd" => modifiers |= egui::Modifiers::COMMAND,
                            "shift" => modifiers |= egui::Modifiers::SHIFT,
                            "alt" => modifiers |= egui::Modifiers::ALT,
                            _ => {}
                        }
                    }
                    egui::Key::from_name(name).is_some_and(|key| {
                        raw.events.push(egui::Event::ModifiersChanged(modifiers));
                        for pressed in [true, false] {
                            raw.events.push(egui::Event::Key {
                                key,
                                physical_key: None,
                                pressed,
                                repeat: false,
                                modifiers,
                            });
                        }
                        true
                    })
                })
                && let Some((x, y)) = xy.split_once(',')
                && let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>())
            {
                let pos = egui::pos2(x, y);
                raw.events.push(egui::Event::PointerMoved(pos));
                let button = if kind.trim() == "r" {
                    egui::PointerButton::Secondary
                } else {
                    egui::PointerButton::Primary
                };
                let presses: &[bool] = match kind.trim() {
                    "c" | "r" => &[true, false],
                    // A double-click: the second click in the next frame (egui doesn't count
                    // two in one).
                    "2" => {
                        self.shot_click = Some(pos);
                        &[true, false]
                    }
                    "d" => &[true],
                    "u" => &[false],
                    _ => &[],
                };
                for &pressed in presses {
                    raw.events.push(egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: self.shot_held,
                    });
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.hold_input(raw);
        let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_CLICKS") else {
            return;
        };
        let n = self.frames as usize;
        if n < 20 || !n.is_multiple_of(10) {
            return;
        }
        let Some((x, y)) = v
            .split(';')
            .nth((n - 20) / 10)
            .and_then(|p| p.split_once(','))
            .and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)))
        else {
            return;
        };
        let pos = egui::pos2(x, y);
        raw.events.push(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            raw.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }
}

/// What the user is in the middle of: a press of the mouse or a stay in a text field, each
/// with its own number. The changes a panel makes during one are one History step.
#[derive(Default)]
pub(crate) struct Gesture {
    pub(crate) count: u64,
    pub(crate) pressed: bool,
    pub(crate) field: Option<egui::Id>,
}

impl Gesture {
    /// The one this frame's changes belong to.
    pub(crate) fn now(&mut self, ctx: &egui::Context) -> Option<u64> {
        let field = ctx
            .text_edit_focused()
            .then(|| ctx.memory(|m| m.focused()))
            .flatten();
        let (start, down) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_down()));
        let left = self.field.take();
        let was_pressed = std::mem::replace(&mut self.pressed, down);
        self.field = field;
        // A field just left may only now hand over what was typed.
        if left.is_some() && field != left {
            let k = self.count;
            self.count += 1;
            return Some(k);
        }
        if field.is_some() {
            if left.is_none() {
                self.count += 1;
            }
            return Some(self.count);
        }
        if start {
            self.count += 1;
        }
        // The frame of the release still belongs to the press.
        (down || was_pressed || start).then_some(self.count)
    }
}

impl App {
    /// The system's fonts, indexed: given to the document and kept; the rest (the theme's
    /// fallbacks, Font Mapping) is done by the next frame.
    fn fonts_in(&mut self, mut db: FontDb) {
        for b in &self.dropped_fonts {
            db.add(b.clone());
        }
        let db = Arc::new(db);
        if let Some(s) = &mut self.session {
            s.set_fonts(Arc::clone(&db));
            self.stage.invalidate();
            self.library.invalidate();
        }
        self.fonts = Some(Arc::clone(&db));
        self.fonts_new = Some(db);
        self.fonts_rx = None;
    }

    /// Waits for the system's fonts if they are still being indexed (just after the start):
    /// publishing, Test Movie, exports and scripts before them left the text out.
    pub(crate) fn wait_for_fonts(&mut self) {
        if let Some(rx) = self.fonts_rx.take()
            && let Ok(db) = rx.recv()
        {
            self.fonts_in(db);
        }
    }

    /// What a frame does and draws.
    pub(crate) fn frame_ui(&mut self, ui: &mut egui::Ui) {
        // Preferences ▸ Undo: History follows the timeline being edited (Object-level Undo).
        if let Some(s) = &mut self.session {
            s.sync_history();
        }
        // FLVPlayback videos on the stage: the frames due now.
        if let Some(s) = &mut self.session {
            let store = std::sync::Arc::clone(&s.renderer.previews);
            let tl_ref = s.current().timeline.clone();
            let frame = s.current().frame;
            let fla = s.file.clone();
            let mut flv = std::mem::take(&mut s.flv);
            flv.update(&s.doc, s.timeline(), &tl_ref, frame, fla.as_deref(), &store);
            s.flv = flv;
            if s.flv.playing() {
                ui.ctx().request_repaint();
            }
        }
        self.draw(ui);
        if self.make_previews() {
            ui.ctx().request_repaint();
        }
    }

    /// Draws the whole window.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        // Tab with nothing focused selects the next object (the Selection tool), not the first
        // widget, as egui would.
        if ui.memory(|m| m.focused().is_none())
            && ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::Tab,
                            pressed: true,
                            modifiers,
                            ..
                        } if !modifiers.command && !modifiers.alt
                    )
                })
            })
            && self.session.as_ref().is_some_and(|s| {
                s.chosen_tool() == session::Tool::Selection && s.text_edit.is_none()
            })
        {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let place = self.session.as_ref().map(kept::Place::of);
        if place != self.fields_place {
            let mut keep = self.scripts.editors();
            keep.push(actions::editor_id());
            kept::forget_fields(ui.ctx(), &keep);
            self.fields_place = place;
        }
        // A fill or stroke chosen in the Tools, Color or Swatches panel also goes onto the selected
        // primitives and drawing objects, as JSFL setCustomFill / setCustomStroke do in legacy 5.5.
        // Not when anything else happened in the frame (a new selection or tool, the Eyedropper, an
        // edit of its own).
        let before = self.session.as_ref().map(|s| {
            (
                s.id,
                s.fill.clone(),
                s.stroke.clone(),
                s.selection.clone(),
                s.tool,
                s.history.position(),
            )
        });
        self.draw_frame(ui);
        if let (Some((id, fill, stroke, sel, tool, n)), Some(s)) = (before, &mut self.session)
            && s.id == id
            && s.selection == sel
            && s.tool == tool
            && s.history.position() == n
            && (s.fill != fill || s.stroke != stroke)
        {
            use ide_command::restyle::Change;
            let f = match (&s.fill, s.fill != fill) {
                (_, false) => Change::Keep,
                (Some(p), true) => Change::Set(p.clone()),
                (None, true) => Change::Clear,
            };
            let label = if s.stroke == stroke { "Fill" } else { "Stroke" };
            let now = s.stroke.clone();
            if let Err(e) = s.restyle_selection(&f, |own| stroke_change(&stroke, &now, own), label)
            {
                log::warn!("fill and stroke: {e}");
            }
        }
    }

    pub(crate) fn draw_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = theme::Palette::current();
        #[cfg(not(target_arch = "wasm32"))]
        self.self_screenshot(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.job_frame(&ctx);
        self.script_requests(&ctx);
        if ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::new("icon-gallery"))
                .unwrap_or(false)
        }) {
            icons::gallery(&ctx);
        }
        if ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::new("cursor-gallery"))
                .unwrap_or(false)
        }) {
            cursors::gallery(&ctx);
        }
        let mut commands: Vec<Command> = Vec::new();

        // Fonts arrive from the indexing thread (or were waited for by a command).
        if let Some(rx) = &self.fonts_rx
            && let Ok(db) = rx.try_recv()
        {
            self.fonts_in(db);
        }
        if let Some(db) = self.fonts_new.take() {
            // (Not over why a file named at the start didn't open.)
            if self.status.is_empty() {
                self.status = format!("{} fonts", db.len());
            }
            theme::add_cjk_fallback(&ctx, &db);
            theme::set_code_face(&ctx, Some(&db), &self.prefs.code_font);
            // A document opened before the fonts were read (one named on the command line).
            if self.font_mapping_dialog.is_none() {
                self.font_mapping_on_open();
            }
        }
        // Files the system asks for (macOS), once nothing is in their way.
        #[cfg(not(target_arch = "wasm32"))]
        if !modal::is_open(&ctx) && !self.script_running() {
            for p in opened::take() {
                self.open_path(&p);
            }
        }
        // Dropped files.
        let mut dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if modal::is_open(&ctx) || self.script_running() {
            dropped.clear();
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.take_dropped(&ctx, dropped.iter().map(|f| f.path().to_path_buf()));
        #[cfg(target_arch = "wasm32")]
        for f in dropped {
            {
                let pending = Arc::clone(&self.pending);
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let name = f.path().display().to_string();
                    let r = f.bytes_async().await;
                    if let Ok(mut p) = pending.lock() {
                        p.push((name, r));
                    }
                    ctx.request_repaint();
                });
            }
        }
        // Files read in the background (web drops).
        let ready: Vec<_> = self
            .pending
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default();
        for (name, r) in ready {
            match r {
                Ok(b) => self.open_bytes(name, b),
                Err(e) => self.status = format!("{name}: {e}"),
            }
        }
        // Text in a font symbol's face ("Fnt*") is drawn and measured in the symbol's font.
        ide_render::fonts::set_font_symbols(
            self.session
                .as_ref()
                .map(|s| ide_render::fonts::font_symbols_of(&s.doc))
                .unwrap_or_default(),
        );
        // The Library's list takes its keys first while it has the focus.
        if !modal::is_open(&ctx) && self.session.as_ref().is_none_or(|s| s.text_edit.is_none()) {
            library::take_keys(&ctx);
        }
        self.library_focus = library::is_focused(&ctx);
        let busy = self.script_running();
        commands.extend((self.keys(ui).into_iter()).filter(|c| !busy || *c == Command::Quit));
        // Nothing behind a dialog takes the mouse or the keys, nor anything while a script runs:
        // it works on a copy of the documents, which replaces them.
        modal::suspend(&ctx, busy);

        let bar = egui::Panel::top("menu")
            .frame(theme::bar_frame(p.app_bar))
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    for (title, items) in MENUS {
                        let trimmed = if self.session.is_none() {
                            match menu_without_document(title, items) {
                                Some(v) => Some(v),
                                None => continue,
                            }
                        } else {
                            None
                        };
                        let items: &[&str] = trimmed.as_deref().unwrap_or(items);
                        ui.menu_button(*title, |ui| {
                            if *title == "Text" {
                                match &mut self.session {
                                    Some(s) => {
                                        if let Some(c) = properties::text_menu(ui, s) {
                                            commands.push(match c {
                                                properties::TextDialog::FontEmbedding => {
                                                    Command::FontEmbedding(None, false)
                                                }
                                                properties::TextDialog::CheckSpelling => {
                                                    Command::CheckSpelling
                                                }
                                                properties::TextDialog::SpellingSetup => {
                                                    Command::SpellingSetup
                                                }
                                            });
                                        }
                                    }
                                    None => {
                                        ui.weak("No document is open.");
                                    }
                                }
                                return;
                            }
                            let checked = |item: &str| self.menu_checked(title, item);
                            let enabled = |item: &str| self.menu_enabled(title, item);
                            // File ▸ Open Recent: the recent documents, newest first.
                            let recent = &self.recents.files;
                            let ticked = self
                                .session
                                .as_ref()
                                .map(|s| Preview::ticked(&s.doc))
                                .unwrap_or_default();
                            // Edit ▸ Edit Symbols (Edit Document inside a symbol): its label
                            // and whether it can be chosen; View ▸ Go To's scenes.
                            let edit_symbols = self.session.as_ref().map(|s| {
                                if s.path.len() > 1 {
                                    ("Edit Document", true)
                                } else {
                                    let on = s.selected_symbol().is_some()
                                        && s.selection.len() == 1
                                        || s.selected_item.as_deref().is_some_and(|n| {
                                            s.renderer
                                                .symbol(n)
                                                .and_then(|x| x.timeline())
                                                .is_some()
                                        });
                                    ("Edit Symbols", on)
                                }
                            });
                            let scenes = self
                                .session
                                .as_ref()
                                .map(|s| (s.scene_names(), s.current_scene()));
                            // Edit ▸ Undo / Redo name the step, as legacy 5.5's do ("Undo Convert
                            // to Symbol").
                            // With nothing to redo, the second item repeats the last step when it
                            // can ("Repeat Move").
                            let repeat = self.repeat_label();
                            let history = self.session.as_ref().map(|s| {
                                (
                                    s.history.done().last().map(|x| x.label.clone()),
                                    s.history
                                        .undone()
                                        .last()
                                        .map(|x| x.label.clone())
                                        .or_else(|| repeat.clone()),
                                )
                            });
                            let workspace = self.workspace.clone();
                            let mut dynamic = |ui: &mut egui::Ui, item: &str| {
                                if *title == "Edit" && (item == "Undo" || item == "Redo") {
                                    let undo = item == "Undo";
                                    let (u, r) = history.clone().unwrap_or((None, None));
                                    let step = if undo { u } else { r };
                                    let redo_here = self
                                        .session
                                        .as_ref()
                                        .is_some_and(|s| !s.history.undone().is_empty());
                                    let word = if undo {
                                        "Undo"
                                    } else if redo_here || repeat.is_none() {
                                        "Redo"
                                    } else {
                                        "Repeat"
                                    };
                                    let label = match &step {
                                        Some(l) if !l.is_empty() => format!("{word} {l}"),
                                        _ => word.to_owned(),
                                    };
                                    let mut b = egui::Button::new(label);
                                    // The keyboard shortcut set's.
                                    if let Some(sc) = shortcuts::shown("Edit", item) {
                                        b = b.shortcut_text(ui.ctx().format_shortcut(&sc));
                                    }
                                    if ui.add_enabled(step.is_some(), b).clicked() {
                                        commands.push(if undo {
                                            Command::Undo
                                        } else {
                                            Command::Redo
                                        });
                                        ui.close();
                                    }
                                    return;
                                }
                                if *title == "Edit" && item == "*" {
                                    let (label, on) =
                                        edit_symbols.unwrap_or(("Edit Symbols", false));
                                    let sc = egui::KeyboardShortcut::new(
                                        egui::Modifiers::COMMAND,
                                        egui::Key::E,
                                    );
                                    let b = egui::Button::new(label)
                                        .shortcut_text(ui.ctx().format_shortcut(&sc));
                                    if ui.add_enabled(on, b).clicked() {
                                        commands.push(Command::EditSymbols);
                                        ui.close();
                                    }
                                    return;
                                }
                                // View ▸ Go To: the scenes, the current one ticked.
                                if item == "Go to ▸ *" {
                                    if let Some((names, cur)) = &scenes {
                                        for (i, n) in names.iter().enumerate() {
                                            let b = egui::Button::new(n).selected(i == *cur);
                                            if ui.add(b).clicked() {
                                                commands.push(Command::GoTo(GoTo::Scene(i)));
                                                ui.close();
                                            }
                                        }
                                    }
                                    return;
                                }
                                if item == "Publish Preview ▸ *" {
                                    // "Default - (HTML)" and the formats Publish Settings tick.
                                    let def = Preview::default_of(&ticked);
                                    let label = def.map_or_else(
                                        || "Default".to_owned(),
                                        |d| format!("Default - ({})", d.1),
                                    );
                                    let f12 = egui::KeyboardShortcut::new(
                                        egui::Modifiers::NONE,
                                        egui::Key::F12,
                                    );
                                    let b = egui::Button::new(label)
                                        .shortcut_text(ui.ctx().format_shortcut(&f12));
                                    if ui.add_enabled(def.is_some(), b).clicked() {
                                        commands.push(Command::PublishPreview(Preview::Default));
                                        ui.close();
                                    }
                                    for (p, label, on) in &ticked {
                                        if ui.add_enabled(*on, egui::Button::new(*label)).clicked()
                                        {
                                            commands.push(Command::PublishPreview(*p));
                                            ui.close();
                                        }
                                    }
                                    return;
                                }
                                // Window ▸ Common Libraries: the settings folder's Libraries.
                                if item == "Common Libraries ▸ *" {
                                    let dir = extlib::settings_dir("Libraries");
                                    let libs = dir.as_deref().map(extlib::flas).unwrap_or_default();
                                    if libs.is_empty() {
                                        ui.weak(format!(
                                            "Copy legacy 5.5's Configuration/Libraries/*.fla to {}",
                                            dir.map_or_else(String::new, |d| d
                                                .display()
                                                .to_string())
                                        ));
                                    }
                                    for (name, path) in libs {
                                        if ui.button(name).clicked() {
                                            commands.push(Command::OpenLibraryFile(path));
                                            ui.close();
                                        }
                                    }
                                    return;
                                }
                                if item == "Workspace ▸ *" {
                                    if let Some(c) = workspace_items(ui, &workspace) {
                                        commands.push(c);
                                    }
                                    return;
                                }
                                // Window ▸ Other Panels: the settings folder's Window SWF
                                // panels.
                                if item == "Other Panels ▸ *" {
                                    let panels = swf_panels::available();
                                    if !panels.is_empty() {
                                        ui.separator();
                                    }
                                    for p in panels {
                                        if ui.button(&p.name).on_hover_text(&p.path).clicked() {
                                            commands.push(Command::ShowSwfPanel(p.file));
                                            ui.close();
                                        }
                                    }
                                    return;
                                }
                                if item != "Open Recent ▸ *" {
                                    return;
                                }
                                if recent.is_empty() {
                                    ui.add_enabled(false, egui::Button::new("No Recent Files"));
                                }
                                for p in recent {
                                    let name = p.file_name().map_or_else(
                                        || p.display().to_string(),
                                        |n| n.to_string_lossy().into_owned(),
                                    );
                                    if ui
                                        .button(name)
                                        .on_hover_text(p.display().to_string())
                                        .clicked()
                                    {
                                        commands.push(Command::OpenRecent(p.clone()));
                                        ui.close();
                                    }
                                }
                            };
                            let picked = menu_entries(
                                ui,
                                title,
                                items,
                                "",
                                &checked,
                                &enabled,
                                &mut dynamic,
                            );
                            if *title == "Window" {
                                // The open documents, the active one ticked (as legacy 5.5 lists
                                // them at the menu's end).
                                if self.doc_count() > 0 {
                                    ui.separator();
                                }
                                for i in 0..self.doc_count() {
                                    let Some(d) = self.doc_at(i) else { continue };
                                    let b = egui::Button::new(self.tab_label(d))
                                        .selected(i == self.active_at);
                                    if ui.add(b).clicked() {
                                        commands.push(Command::SwitchDocument(i));
                                        ui.close();
                                    }
                                }
                            }
                            // The user's Commands folder, as legacy 5.5 lists
                            // Configuration/Commands.
                            if *title == "Commands" {
                                let saved = saved_commands();
                                ui.separator();
                                // With no saved commands, legacy 5.5's greyed placeholder (menu
                                // 266/275 in its resources).
                                if saved.is_empty() {
                                    ui.add_enabled(false, egui::Button::new("No Commands Found"));
                                }
                                for (name, path) in &saved {
                                    if ui.button(name).clicked() {
                                        commands.push(Command::RunScript(path.clone()));
                                        ui.close();
                                    }
                                }
                            }
                            if let Some(item) = picked {
                                match Self::menu_command(title, item) {
                                    Some(c) => commands.push(c),
                                    None => {
                                        self.status =
                                            format!("{title} ▸ {item}: not implemented yet");
                                    }
                                }
                                ui.close();
                            }
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(
                            egui::RichText::new(format!("{} ▼", self.workspace.to_uppercase()))
                                .small()
                                .strong(),
                            |ui| {
                                if let Some(c) = self.workspace_menu(ui) {
                                    commands.push(c);
                                }
                            },
                        );
                    });
                });
            });
        // Where the menu bar is: a press there leaves the Library's list its focus, so the
        // Edit menu acts on it.
        library::set_menu_bar(&ctx, bar.response.rect);
        egui::Panel::bottom("status")
            .frame(theme::bar_frame(p.panel))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.small(if self.status.is_empty() {
                        "Ready"
                    } else {
                        &self.status
                    });
                    if let Some(s) = &self.session
                        && !s.renderer.warnings.is_empty()
                    {
                        ui.small("·").on_hover_text(s.renderer.warnings.join("\n"));
                        ui.small(format!("{} drawing warnings", s.renderer.warnings.len()))
                            .on_hover_text(s.renderer.warnings.join("\n"));
                    }
                });
            });
        // The panels, docked as the workspace has them (Window ▸ Hide Panels: the stage
        // alone).
        if self.panels_hidden {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(p.pasteboard))
                .show(ui, |ui| self.stage_pane(ui, &mut commands));
        } else {
            let mut dock = self.dock.take().unwrap_or_else(|| {
                dock::workspace("Essentials", ctx.content_rect().size()).expect("built in")
            });
            if self.flyout_pending.is_some() {
                self.flyout = self.flyout_pending.take();
            }
            // Development aids for the self-screenshot: SPLASHCRAFT_SHOT_WORKSPACE=<name>
            // arranges a built-in workspace; SPLASHCRAFT_SHOT_FLOAT_TOOLS=w,h floats the Tools
            // panel in a window that size.
            #[cfg(not(target_arch = "wasm32"))]
            if self.frames == 30
                && let Ok(name) = std::env::var("SPLASHCRAFT_SHOT_WORKSPACE")
                && let Some(d) = dock::workspace(&name, ctx.content_rect().size())
            {
                dock = d;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if self.frames == 31
                && let Ok(v) = std::env::var("SPLASHCRAFT_SHOT_FLOAT_TOOLS")
                && let Some((w, h)) = v.split_once(',')
                && let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>())
                && let Some(path) = dock.find_tab(&dock::Pane::Tools)
            {
                dock.remove_tab(path);
                let surf = dock.add_window(vec![dock::Pane::Tools]);
                if let Some(ws) = dock.get_window_state_mut(surf) {
                    ws.set_position(egui::pos2(600.0, 150.0));
                    ws.set_size(egui::vec2(w, h));
                }
            }
            dock::pin_widths(&mut dock, self.tools_height, tools_width(self.tools_cols));
            // The stage's own tab would repeat the document tabs drawn above it: no tab bar
            // while it is alone in its group (a panel docked beside it brings the bar back).
            for (_, leaf) in dock.iter_leaves_mut() {
                if leaf.tabs.as_slice() == [dock::Pane::Stage] {
                    leaf.tab_bar_hidden = true;
                }
            }
            self.window_tabs = dock
                .iter_leaves()
                .filter(|(path, _)| path.surface != egui_dock::SurfaceIndex::main())
                .flat_map(|(_, l)| l.tabs.iter().cloned())
                .collect();
            // A fixed-width pane (Tools) dragged by the grip along its top (it has no tab
            // bar, so no tab button reports the drag): it's the tab being dragged.
            if self.dragging_tab.is_none()
                && let Some(press) = ui.input(|i| {
                    i.pointer
                        .is_decidedly_dragging()
                        .then(|| i.pointer.press_origin())
                        .flatten()
                })
                && let Some(p) = dock
                    .iter_leaves()
                    .find_map(|(_, l)| match l.tabs.as_slice() {
                        [only]
                            if l.tab_bar_hidden
                                && only.fixed_width().is_some()
                                && l.rect.contains(press)
                                && press.y < l.rect.top() + 8.0 =>
                        {
                            Some(only.clone())
                        }
                        _ => None,
                    })
            {
                self.dragging_tab = Some(p);
            }
            // Ctrl (Cmd) held when a dragged tab is let go keeps it from docking, as in legacy 5.5:
            // where each tab was, to put one that docked into a window instead.
            let undock = ui.input(|i| i.pointer.primary_released() && i.modifiers.command);
            let before = if undock {
                dock::places(&dock)
            } else {
                Vec::new()
            };
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(p.dock))
                .show(ui, |ui| {
                    egui_dock::DockArea::new(&mut dock)
                        .style(theme::dock_style(ui.style()))
                        .show_add_buttons(false)
                        .show_close_buttons(true)
                        .hidable_tab_bars(true)
                        .show_leaf_close_all_buttons(false)
                        .show_secondary_button_hint(false)
                        .show_inside(
                            ui,
                            &mut Panes {
                                app: self,
                                commands: &mut commands,
                            },
                        );
                });
            // A Window SWF panel whose pane closed stops.
            let shown: Vec<String> = dock
                .iter_all_tabs()
                .filter_map(|(_, t)| match t {
                    dock::Pane::Swf(f) => Some(f.clone()),
                    _ => None,
                })
                .collect();
            let gone: Vec<String> = self
                .swf_panels
                .open
                .iter()
                .map(|p| p.file.clone())
                .filter(|f| !shown.contains(f))
                .collect();
            for f in gone {
                self.swf_panels.close(&f, self.wgpu.as_ref());
            }
            if undock
                && let (Some(p), Some(at)) = (
                    self.dragging_tab.clone(),
                    ui.input(|i| i.pointer.interact_pos()),
                )
            {
                dock::float_moved(&mut dock, &before, &p, at);
            }
            // The Tools panel dragged to the dock's left or right edge: a blue line where
            // it would go; let go there, a full-height column along that edge.
            if let (Some(p), Some(at)) = (
                self.dragging_tab.clone(),
                ui.input(|i| i.pointer.latest_pos()),
            ) && p.fixed_width().is_some()
                && let Some((r, left)) = dock::edge_at(&dock, at)
            {
                if ui.input(|i| i.pointer.any_down()) {
                    let x = if left {
                        r.left() + 2.0
                    } else {
                        r.right() - 2.0
                    };
                    ui.ctx()
                        .layer_painter(egui::LayerId::new(
                            egui::Order::Foreground,
                            egui::Id::new("edge-dock"),
                        ))
                        .vline(
                            x,
                            r.y_range(),
                            egui::Stroke::new(4.0, egui::Color32::from_rgb(0x33, 0x99, 0xFF)),
                        );
                } else {
                    dock::dock_to_edge(&mut dock, &p, at);
                }
            }
            if ui.input(|i| !i.pointer.any_down()) {
                self.dragging_tab = None;
                dock::settle_fixed(&mut dock);
            }
            if let Some(p) = self.close_pane.take() {
                if p == dock::Pane::Tools {
                    self.tools_hidden = true;
                }
                dock::close(&mut dock, &p);
            }
            if let Some(p) = self.close_group.take() {
                let group: Vec<dock::Pane> = dock
                    .iter_leaves()
                    .find(|(_, l)| l.tabs.contains(&p))
                    .map(|(_, l)| l.tabs.clone())
                    .unwrap_or_default();
                for t in group.iter().filter(|t| !matches!(t, dock::Pane::Stage)) {
                    dock::close(&mut dock, t);
                }
            }
            self.icon_flyout(&ctx, &mut dock, &mut commands);
            if let Some(p) = self.toggle_collapse.take() {
                for (_, leaf) in dock.iter_leaves_mut() {
                    if leaf.tabs.contains(&p) {
                        leaf.collapsed = !leaf.collapsed;
                    }
                }
            }
            if self.persist && self.frames.is_multiple_of(120) {
                dock::save_current(&self.workspace, &dock);
            }
            self.dock = Some(dock);
            if let Some(p) = self.show_request.take() {
                self.show_pane(&ctx, p);
            }
        }

        modal::resume(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.open_dialog(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.project_frame(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.files_scripts_frame(&ctx);
        #[cfg(target_arch = "wasm32")]
        if !self.files_acts.is_empty() || !self.scripts_acts.is_empty() {
            self.files_acts.clear();
            self.scripts_acts.clear();
            self.status = "Files and scripts need the desktop app.".into();
        }
        self.prefs_frame(&ctx);
        self.clipboard_focus(&ctx);
        self.warn_frame(&ctx);
        self.create_class_frame(&ctx);
        #[cfg(target_arch = "wasm32")]
        if !self.project_acts.is_empty() {
            self.project_acts.clear();
            self.status = "Projects need the desktop app.".into();
        }
        self.document_settings_dialog(&ctx);
        self.settings_dialogs(&ctx);
        self.new_document_dialog(&ctx);
        self.save_template_dialog(&ctx);
        self.revert_dialog(&ctx);
        self.notice_dialog(&ctx);
        // The Code Snippets panel's dialogs (drawn whether or not the panel is).
        if self.snippets.wants_dialog() {
            let picked = self.actions.selected_text();
            self.snippets.dialogs(&ctx, &picked);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let now = ctx.input(|i| i.time);
            self.auto_save(&ctx, now);
            self.auto_recovery(now);
            self.recovery_dialog(&ctx, now);
            self.sequence_dialog(&ctx);
        }
        self.publish_settings_dialog(&ctx);
        self.test_movie_window(&ctx);
        self.shape_op_dialog(&ctx);
        self.advanced_shape_dialog(&ctx);
        self.convert_dialog(&ctx);
        self.video_dialog(&ctx);
        self.video_import_dialog(&ctx);
        self.wasm_import_dialog(&ctx);
        self.layer_props_dialog(&ctx);
        self.paste_special_dialog(&ctx);
        self.paste_motion_special_dialog(&ctx);
        self.library_dialogs(&ctx);
        // Set Source's Content Path dialog when Properties didn't show it.
        if let Some(s) = &mut self.session
            && properties::content_path_elsewhere(&ctx, s).is_some()
        {
            self.run(&ctx, Command::ContentPathFile);
        }
        self.about.show(&ctx);
        self.help.show(&ctx);
        self.save_preset_dialog(&ctx);
        self.props_dialog(&ctx);
        self.update_dialog(&ctx);
        self.auto_update_sources(&ctx);
        self.class_alert_frame(&ctx);
        self.swf_password_frame(&ctx);
        self.sound_dialogs(&ctx);
        self.color_import();
        if let Some(s) = &mut self.session {
            self.actions.end_frame(s);
        }
        self.swap_dialog(&ctx);
        self.swap_bitmap_dialog(&ctx);
        self.duplicate_symbol_dialog(&ctx);
        self.view_dialog(&ctx);
        self.file_info_dialog(&ctx);
        self.trace_bitmap_dialog(&ctx);
        self.magic_wand_dialog(&ctx);
        if let Some(c) = self.controller_window(&ctx) {
            commands.push(c);
        }
        if let Some(a) = extlib::windows(&ctx, &mut self.external) {
            commands.push(Command::Lib(a));
        }
        if std::mem::take(&mut self.stage.to_library) {
            commands.push(Command::ConvertToSymbol);
        }
        if let Some((d, at)) = self.stage.lib_drop.take() {
            // Every item dragged when the one under the pointer is among them (legacy 5.5).
            let names = if d.names.contains(&d.name) {
                d.names
            } else {
                vec![d.name]
            };
            commands.push(Command::Lib(extlib::LibAct::ToStage {
                from: d.from,
                names,
                at: Some(at),
            }));
        }
        if let Some(ask) = &mut self.lib_conflict
            && let Some(ok) = extlib::conflict_dialog(&ctx, ask)
        {
            self.resolve_conflict(ok);
        }
        if let Some(c) = self.move_dialogs(&ctx) {
            commands.push(c);
        }
        self.scale_rotate_dialog(&ctx);
        self.new_workspace_dialog(&ctx);
        self.manage_workspaces_dialog(&ctx);
        self.grid_dialog(&ctx);
        self.manage_commands_dialog(&ctx);
        self.text_dialogs(&ctx);
        if let Some(c) = self.clear_history_question(&ctx) {
            self.run(&ctx, c);
        }
        if let Some(c) = self.save_command_dialog(&ctx) {
            commands.push(c);
        }
        self.save_prompt_dialog(&ctx);
        self.export_dialog(&ctx);
        // Actions panel ▸ Check Syntax: its errors in Compiler Errors, as legacy 5.5 reports it.
        #[cfg(not(target_arch = "wasm32"))]
        match self.actions_act.take() {
            Some(actions::ActionsAct::Import) => {
                self.open = Some(OpenDialog {
                    as_file: Some(false),
                    ..OpenDialog::at(self.dialog_dir())
                });
            }
            // Default Encoding: legacy 5.5 warns before every export, whatever the text.
            Some(actions::ActionsAct::Export(text)) => {
                if self.prefs.behavior.script.save_utf8 {
                    self.export_script(text);
                } else {
                    let then = warnings::Then::Export(text);
                    self.warn(&ctx, warnings::Pending::new(prefs::WARN_ENCODING, then));
                }
            }
            other => self.actions_act = other,
        }
        if let Some(actions::ActionsAct::Preferences) = self.actions_act {
            self.actions_act = None;
            let mut d = prefs::PrefsDialog::new(&self.prefs).with_fonts(self.fonts.clone());
            d.show_page("ActionScript");
            self.prefs_dialog = Some(d);
        }
        if let Some(actions::ActionsAct::Help) = self.actions_act {
            self.actions_act = None;
            self.help.open_at(Some("actions-panel-and-code-snippets"));
        }
        if let Some(actions::ActionsAct::NotFormatted) = self.actions_act {
            self.actions_act = None;
            self.status = NOT_FORMATTED.into();
        }
        if let Some(actions::ActionsAct::CodeSnippets) = self.actions_act {
            self.actions_act = None;
            self.show_pane(&ctx, dock::Pane::Panel("CODE SNIPPETS".into()));
        }
        // Actions panel ▸ Compile to Assembly: the script as published, in a Scripts tab.
        if let Some(actions::ActionsAct::Assembly(source)) = &self.actions_act {
            let source = source.clone();
            self.actions_act = None;
            self.script_assembly(&ctx, &source);
        }
        if let Some(actions::ActionsAct::Check(source, text)) = self.actions_act.take()
            && let Some(s) = &self.session
        {
            let msgs = ide_publish::check_script(&s.doc, &source, &text);
            let errors = msgs.iter().filter(|m| m.error).count();
            self.show_compiler_errors(&ide_publish::Published {
                messages: msgs,
                ..Default::default()
            });
            if errors == 0 {
                self.status = "This script contains no errors.".into();
            } else {
                self.status = "This script contains errors. The errors encountered are listed in Compiler Errors panel.".into();
                self.show_pane(&ctx, dock::Pane::CompilerErrors);
            }
        }
        // The window's close button, and the system's Quit: as File ▸ Quit.
        let close = ctx.input(|i| i.viewport().close_requested());
        #[cfg(not(target_arch = "wasm32"))]
        let quit = opened::take_quit(&ctx);
        #[cfg(target_arch = "wasm32")]
        let quit = false;
        if (close || quit) && !self.quit_ok {
            if close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            // What is being typed in a field goes into the document when the field loses the
            // keyboard: that first, then the question in the next frame.
            match ctx.memory(egui::Memory::focused) {
                Some(id) if !self.quit_next => {
                    ctx.memory_mut(|m| m.surrender_focus(id));
                    self.quit_next = true;
                    ctx.request_repaint();
                }
                _ => self.request_quit(&ctx),
            }
        } else if std::mem::take(&mut self.quit_next) {
            self.request_quit(&ctx);
        }
        // Closing the page asks when something isn't saved.
        #[cfg(target_arch = "wasm32")]
        web::set_unsaved(
            self.session.iter().chain(&self.others).any(|s| s.dirty)
                || self.scripts.dirty_count() > 0,
        );
        let title = match &self.session {
            Some(s) => format!(
                "{}{} — {PRODUCT_TITLE}",
                s.name,
                if s.dirty { "*" } else { "" }
            ),
            None => PRODUCT_TITLE.to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        commands.append(&mut self.tool_cmds);
        for c in commands {
            self.run(&ctx, c);
        }
        if let Some(p) = self.welcome_pick.take() {
            self.welcome(&ctx, p);
        }
        // Playback.
        if let Some(s) = &mut self.session
            && s.playing
        {
            let dt = f64::from(ctx.input(|i| i.stable_dt)).min(0.25);
            s.tick(dt, self.play);
            let fps = s.doc.dom.frame_rate().max(1.0);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.5 / fps));
        }
        self.stage_sounds();
        #[cfg(not(target_arch = "wasm32"))]
        self.tell_events(&ctx);
        let gesture = self.gesture.now(&ctx);
        if let Some(s) = &mut self.session {
            s.end_frame(gesture);
        }
    }

    /// The stage's sounds for the frames playback entered (none with Mute Sounds); all
    /// stopped when it stops.
    pub(crate) fn stage_sounds(&mut self) {
        let Some(s) = &mut self.session else {
            if !self.stage_audio.is_silent() {
                self.stage_audio.stop_all();
            }
            return;
        };
        let entered = std::mem::take(&mut s.entered);
        if self.mute_sounds {
            if !self.stage_audio.is_silent() {
                self.stage_audio.stop_all();
            }
            return;
        }
        for (tl, frame, next) in entered {
            self.stage_audio.enter(&s.doc, &tl, frame, next);
        }
        // Stopped at the end: stream sounds stop with it, event sounds play on.
        if !s.playing {
            self.stage_audio.stop_streams();
        }
    }
}
