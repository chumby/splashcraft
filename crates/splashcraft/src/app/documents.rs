//! The open documents: opening, importing files, switching and closing windows.

use crate::*;

/// A dropped file's name and contents (or read error).
pub(crate) type PendingFile = (String, Result<Vec<u8>, String>);

/// A document's tab label: its name (an untitled one's without `.fla`, as legacy 5.5 shows it), `*`
/// when changed since saved.
pub(crate) fn doc_label(s: &Session) -> String {
    let name = if s.file.is_none() { s.stem() } else { &s.name };
    // A document's second window on: `name:2` (Edit in New Window).
    let n = match s.window {
        Some((_, n)) if n > 1 => format!(":{n}"),
        _ => String::new(),
    };
    format!("{name}{n}{}", if s.dirty { "*" } else { "" })
}

/// A document's window group: the windows of one document share it (Edit in New Window).
pub(crate) fn window_group(s: &Session) -> u64 {
    s.window.map_or(s.id, |(g, _)| g)
}

/// Modify ▸ Document's controls beyond [`ide_command::DocumentSettings`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DocExtra {
    pub(crate) size: (f64, f64),
    pub(crate) matched: u8,
    pub(crate) scale: bool,
    pub(crate) adjust_3d: bool,
    /// Match ▸ Default's size and Match ▸ Contents' bounds, when the dialog opened.
    pub(crate) defaults: (f64, f64),
    pub(crate) contents: Option<(f64, f64, f64, f64)>,
}

impl App {
    /// Opens a document from its bytes.
    pub fn open_bytes(&mut self, name: String, bytes: Vec<u8>) {
        let lower = name.to_ascii_lowercase();
        // Opening a JSFL file runs it, as in legacy 5.5.
        if lower.ends_with(".jsfl") {
            self.run_script(&name, &String::from_utf8_lossy(&bytes));
            return;
        }
        if [".png", ".jpg", ".jpeg", ".svg", ".svgz"]
            .iter()
            .any(|e| lower.ends_with(e))
            || ide_command::sound::is_sound_file(&lower)
        {
            self.import_image(&name, &bytes, true);
            return;
        }
        // A SWF plays in Test Movie's window (legacy 5.5 opens one in SWF Player).
        if lower.ends_with(".swf") {
            self.open_swf = Some((name, bytes, None));
            return;
        }
        if [".ttf", ".otf", ".ttc", ".otc", ".dfont"]
            .iter()
            .any(|e| lower.ends_with(e))
        {
            self.add_font(&name, bytes);
            return;
        }
        if ide_flabin::is_ole(&bytes) {
            // A binary FLA: converted. It is saved as an legacy 5.5 document, so its name says so.
            match session::load_binary(&bytes, &name) {
                Ok((doc, notes)) => {
                    let n = notes.len();
                    for note in &notes {
                        log::warn!("{name}: {note}");
                    }
                    self.opening_converted = Some(notes.clone());
                    self.set_document(name.clone(), doc);
                    self.status = if n == 0 {
                        format!("Opened {name} (converted from a binary FLA)")
                    } else {
                        format!(
                            "Opened {name} (converted from a binary FLA; {n} thing{} left out: {})",
                            if n == 1 { "" } else { "s" },
                            notes[0]
                        )
                    };
                }
                Err(e) => self.fail_open(&name, &e.to_string()),
            }
            return;
        }
        match session::load(bytes) {
            Ok(doc) => self.set_document(name, doc),
            Err(e) => self.fail_open(&name, &e.to_string()),
        }
    }

    /// A document that can't be opened (corrupt, of a format SplashCraft doesn't open, or missing):
    /// legacy 5.5's alert "Failed to open document." with its path straight after (a full stop
    /// after it too), and it leaves Open Recent. The reason goes to the status line.
    pub(crate) fn fail_open(&mut self, name: &str, why: &str) {
        self.status = format!("{name}: {why}");
        let shown = match &self.open_from {
            Some(p) => {
                self.recents.remove_file(p);
                p.display().to_string()
            }
            None => name.to_owned(),
        };
        self.class_alert = Some((format!("Failed to open document.{shown}."), false));
    }

    /// Imports a SWF (`password`: the one it is protected from import with). Protected without a
    /// password: legacy 5.5's alert; with one: Import Password Required asks for it, again after a
    /// wrong one.
    pub(crate) fn import_swf_file(
        &mut self,
        source: &str,
        bytes: &[u8],
        to_stage: bool,
        password: Option<&str>,
    ) {
        use ide_command::ImportError;
        let Some(s) = &mut self.session else {
            return;
        };
        let now = crate::session::now();
        match s.import_swf(source, bytes, now, to_stage, password) {
            Ok(name) => {
                self.swf_password = None;
                let file = source.rsplit(['/', '\\']).next().unwrap_or(source);
                self.status = if to_stage {
                    format!("Imported {file} to the stage")
                } else {
                    format!("Imported {file} as {name}")
                };
                self.library.invalidate();
                self.stage.invalidate();
            }
            Err(session::SwfImportError::Import(ImportError::PasswordRequired)) => {
                self.swf_password = Some(SwfPassword {
                    source: source.to_owned(),
                    bytes: bytes.to_vec(),
                    to_stage,
                    text: String::new(),
                    wrong: false,
                    select: true,
                });
            }
            Err(session::SwfImportError::Import(ImportError::WrongPassword)) => {
                if let Some(p) = &mut self.swf_password {
                    p.wrong = true;
                    p.select = true;
                }
            }
            Err(session::SwfImportError::Import(e @ ImportError::Protected)) => {
                self.swf_password = None;
                self.class_alert = Some((e.to_string(), false));
            }
            Err(e) => {
                self.swf_password = None;
                self.status = format!("{source}: {e}");
            }
        }
    }

    /// Import Password Required: Password, OK, Cancel. A wrong password: the alert "Invalid Entry -
    /// Password required", then the dialog again with it selected; Cancel: the alert that the file
    /// is protected.
    pub(crate) fn swf_password_frame(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.swf_password else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Import Password Required")
            .id(egui::Id::new("swf password"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show_modal(ctx, |ui| {
                ui.add_enabled_ui(!p.wrong, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.label("Password:");
                        let mut out = egui::TextEdit::singleline(&mut p.text)
                            .password(true)
                            .desired_width(250.0)
                            .show(ui);
                        let r = out.response.response.clone();
                        if p.select && !p.wrong {
                            r.request_focus();
                            let all = egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(p.text.chars().count()),
                            );
                            out.state.cursor.set_char_range(Some(all));
                            out.state.store(ui.ctx(), r.id);
                            p.select = false;
                        }
                        ui.vertical(|ui| {
                            ok = ui
                                .add(egui::Button::new("OK").min_size(egui::vec2(70.0, 0.0)))
                                .ok_clicked();
                            cancel = ui
                                .add(egui::Button::new("Cancel").min_size(egui::vec2(70.0, 0.0)))
                                .cancel_clicked();
                        });
                    });
                });
            });
        if p.wrong {
            let mut dismissed = false;
            egui::Window::new(PRODUCT)
                .id(egui::Id::new("swf password alert"))
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show_modal(ctx, |ui| {
                    ui.label(ide_command::ImportError::WrongPassword.to_string());
                    dismissed = ui.button("OK").only_clicked();
                });
            if dismissed {
                p.wrong = false;
                p.select = true;
            }
            return;
        }
        if cancel {
            self.swf_password = None;
            self.class_alert = Some((ide_command::ImportError::Protected.to_string(), false));
        } else if ok {
            let (source, bytes, to_stage, text) = (
                p.source.clone(),
                p.bytes.clone(),
                p.to_stage,
                p.text.clone(),
            );
            self.import_swf_file(&source, &bytes, to_stage, Some(&text));
        }
    }

    /// Imports an image file (PNG, JPEG, GIF, BMP, TIFF, or SVG as drawing objects) or a SWF
    /// into the open document (onto the stage with `to_stage`), or a sound file (WAV, AIFF,
    /// MP3) into its library.
    /// A picture or sound that can't be imported: legacy 5.5's alert, a picture's in the Output
    /// panel too; the reason on the status line.
    pub(crate) fn import_refused(&mut self, source: &str, why: &str) {
        let lower = source.to_ascii_lowercase();
        let known = [".png", ".jpg", ".jpeg", ".gif"];
        let text = if known.iter().any(|e| lower.ends_with(e)) {
            let t = "The import did not finish because an unknown error occurred";
            self.output.text.push_str(t);
            self.output.text.push('\n');
            t
        } else {
            "One or more files were not imported because there were problems reading them."
        };
        self.alerts([text.to_owned()]);
        self.status = format!("{source}: {why}");
    }

    pub(crate) fn import_image(&mut self, source: &str, bytes: &[u8], to_stage: bool) {
        let Some(s) = &mut self.session else {
            self.status = "Open or create a document to import into.".into();
            return;
        };
        let now = crate::session::now();
        let lower = source.to_ascii_lowercase();
        if lower.ends_with(".wasm") {
            self.open_wasm_import(source, bytes);
            return;
        }
        if lower.ends_with(".svg") || lower.ends_with(".svgz") {
            match s.import_svg(source, bytes, now, to_stage) {
                Ok((name, notes)) => {
                    for n in &notes {
                        log::warn!("{source}: {n}");
                    }
                    let what = if name.is_empty() {
                        "to the stage".to_owned()
                    } else {
                        format!("as {name}")
                    };
                    self.status = match notes.first() {
                        None => format!("Imported {source} {what}"),
                        Some(n) => format!(
                            "Imported {source} {what} ({} thing{} left out: {n})",
                            notes.len(),
                            if notes.len() == 1 { "" } else { "s" }
                        ),
                    };
                    self.library.invalidate();
                    self.stage.invalidate();
                }
                Err(e) => self.status = format!("{source}: {e}"),
            }
            return;
        }
        // Video: the Video Import wizard first (an FLV can be embedded, the rest only played by the
        // playback component).
        if is_video_file(&lower) {
            match &mut self.video_import {
                // Picked with the wizard's Browse…: its other choices kept.
                Some(v) => {
                    v.source = source.to_owned();
                    v.bytes = bytes.to_vec();
                    v.deployed = false;
                }
                None => {
                    self.video_import = Some(VideoImport::new(
                        source.to_owned(),
                        bytes.to_vec(),
                        ide_publish::Settings::of(&s.doc).as_version >= 3,
                    ))
                }
            }
            return;
        }
        // A SWF: its frames and what they show (`ide_command::swf_import`).
        if lower.ends_with(".swf") {
            self.import_swf_file(source, bytes, to_stage, None);
            return;
        }
        if ide_command::sound::is_sound_file(&lower) {
            match s.import_sound(source, bytes, now) {
                Ok(name) => {
                    self.status = format!("Imported {name}");
                    self.library.invalidate();
                }
                Err(e) => self.import_refused(source, &e),
            }
            return;
        }
        match s.import_bitmap(source, bytes, now, to_stage) {
            Ok(name) => {
                self.status = format!("Imported {name}");
                self.library.invalidate();
                self.stage.invalidate();
            }
            Err(e) => self.import_refused(source, &e),
        }
    }

    /// Adds a dropped font file (how the web build gets fonts; works on the desktop too).
    pub(crate) fn add_font(&mut self, name: &str, bytes: Vec<u8>) {
        let mut db = self.fonts.as_deref().cloned().unwrap_or_default();
        let n = db.add(bytes.clone());
        if n == 0 {
            self.status = format!("{name}: not a font");
            return;
        }
        let db = Arc::new(db);
        if let Some(s) = &mut self.session {
            s.set_fonts(Arc::clone(&db));
            self.stage.invalidate();
            self.library.invalidate();
        }
        self.fonts = Some(db);
        self.dropped_fonts.push(bytes);
        self.status = format!("Added {n} font face(s) from {name}");
    }

    /// Opens `doc` in a tab of its own after the others, as legacy 5.5 does; a file that is open
    /// already is switched to instead.
    pub(crate) fn set_document(&mut self, name: String, doc: ide_model::Document) {
        let file = self.opening_file.take();
        let converted = self.opening_converted.take();
        if let Some(f) = &file
            && let Some(i) =
                self.doc_index(|s| !s.stale && s.file.as_ref().is_some_and(|g| same_file(g, f)))
        {
            self.switch_document(i);
            self.status = format!("{name} is open already.");
            return;
        }
        if let Some(cur) = self.session.take() {
            let mut cur = cur;
            cur.text_end();
            self.actions.leave(&mut cur);
            self.clips = Some(cur.take_clips());
            self.others
                .insert(self.active_at.min(self.others.len()), cur);
            self.active_at = self.others.len();
        }
        self.replace_document(name, doc, file);
        if let (Some(left_out), Some(s)) = (converted, &mut self.session) {
            s.lossy = Some(session::Lossy {
                converted: true,
                left_out,
            });
        }
        self.font_mapping_on_open();
    }

    /// Opening a document that uses fonts this computer lacks brings up Font Mapping: every time,
    /// even for fonts mapped already, unless Preferences ▸ Text ▸ Show for missing fonts is off.
    /// Cancel keeps the document open and the mapping unchanged.
    pub(crate) fn font_mapping_on_open(&mut self) {
        // Preferences ▸ Text ▸ Font mapping dialog: Show for missing fonts.
        if !self.prefs.text.mapping_dialog {
            return;
        }
        let (Some(s), Some(db)) = (&self.session, self.fonts.as_deref()) else {
            return;
        };
        if font_mapping::missing(&s.doc, db).is_empty() {
            return;
        }
        self.font_mapping_dialog = Some(font_mapping::Dialog::new(
            &s.name,
            &s.doc,
            Some(db),
            self.font_mapping.clone(),
        ));
    }

    /// The tab of the first open document `f` picks.
    pub(crate) fn doc_index(&self, f: impl Fn(&Session) -> bool) -> Option<usize> {
        (0..self.doc_count()).find(|&i| self.doc_at(i).is_some_and(&f))
    }

    /// How many documents are open.
    pub(crate) fn doc_count(&self) -> usize {
        self.others.len() + usize::from(self.session.is_some())
    }

    /// The document in tab `i`.
    pub(crate) fn doc_at(&self, i: usize) -> Option<&Session> {
        let a = self.active_at.min(self.others.len());
        match i.cmp(&a) {
            std::cmp::Ordering::Less => self.others.get(i),
            std::cmp::Ordering::Equal if self.session.is_some() => self.session.as_ref(),
            _ => self.others.get(i - usize::from(self.session.is_some())),
        }
    }

    /// Makes the document in tab `i` the active one.
    /// The Resolve Library Conflict dialog's OK (`ok`) or Cancel: the items copied in as it
    /// says, and placed on the stage when they were dropped there.
    pub(crate) fn resolve_conflict(&mut self, ok: bool) {
        let Some(ask) = self.lib_conflict.take() else {
            return;
        };
        if ok && let Some(s) = &mut self.session {
            if let Some(layers) = ask.timeline {
                let r = if layers {
                    s.paste_layers(ask.how)
                } else {
                    s.paste_frames(ask.how)
                };
                if let Err(e) = r {
                    self.status = e;
                }
                return;
            }
            if let Some((items, at)) = &ask.paste {
                let what = session::PasteWhat::Items {
                    items: items.clone(),
                    src: Some(std::sync::Arc::new(ask.src.clone())),
                    center: *at,
                    how: ask.how,
                    armature: self.clip_armature.clone(),
                };
                if let Err(e) = s.paste_command(what) {
                    self.status = e;
                }
                return;
            }
            let r = s
                .import_resolved(&ask.src, &ask.names, ask.how)
                .and_then(|placed| match ask.stage {
                    Some(at) if placed.len() > 1 => s.place_items(&placed, at),
                    Some(at) => s.place_item(&placed[0], at),
                    None => Ok(()),
                });
            if let Err(e) = r {
                self.status = e;
            }
        }
    }

    pub(crate) fn switch_document(&mut self, i: usize) {
        if i == self.active_at || i >= self.doc_count() {
            return;
        }
        let Some(mut cur) = self.session.take() else {
            return;
        };
        cur.text_end();
        self.actions.leave(&mut cur);
        self.clips = Some(cur.take_clips());
        self.others
            .insert(self.active_at.min(self.others.len()), cur);
        self.session = Some(self.others.remove(i));
        self.active_at = i;
        self.reclaim();
        self.document_changed();
    }

    /// Edit in New Window: a new tab after the others on symbol `name` (`None`: the selected
    /// instance's), sharing this document (`Session::new_window`).
    pub(crate) fn edit_in_new_window(&mut self, name: Option<String>) {
        let Some(s) = &mut self.session else { return };
        let Some(name) = name.or_else(|| s.selected_symbol().filter(|_| s.selection.len() == 1))
        else {
            self.status = "Select one symbol instance to edit in a new window.".into();
            return;
        };
        let group = s.window.map_or(s.id, |(g, _)| g);
        let number = self
            .others
            .iter()
            .chain(std::iter::once(&*s))
            .filter_map(|o| o.window.filter(|(g, _)| *g == group).map(|(_, n)| n))
            .max()
            .unwrap_or(1)
            + 1;
        let Some(w) = s.new_window(&name, number) else {
            self.status = "That symbol has no timeline to edit.".into();
            return;
        };
        let Some(mut cur) = self.session.take() else {
            return;
        };
        self.actions.leave(&mut cur);
        self.clips = Some(cur.take_clips());
        self.others
            .insert(self.active_at.min(self.others.len()), cur);
        self.session = Some(w);
        self.active_at = self.others.len();
        self.document_changed();
    }

    /// Window ▸ Duplicate Window: another tab on the active document, where it is ("Untitled-1:2").
    pub(crate) fn duplicate_window(&mut self) {
        let Some(s) = &mut self.session else { return };
        let group = s.window.map_or(s.id, |(g, _)| g);
        let number = self
            .others
            .iter()
            .chain(std::iter::once(&*s))
            .filter_map(|o| o.window.filter(|(g, _)| *g == group).map(|(_, n)| n))
            .max()
            .unwrap_or(1)
            + 1;
        let w = s.duplicate_window(number);
        let Some(mut cur) = self.session.take() else {
            return;
        };
        self.actions.leave(&mut cur);
        self.clips = Some(cur.take_clips());
        self.others
            .insert(self.active_at.min(self.others.len()), cur);
        self.session = Some(w);
        self.active_at = self.others.len();
        self.document_changed();
    }

    /// The active tab is a window of a document another tab holds: the document's state
    /// comes to it.
    pub(crate) fn reclaim(&mut self) {
        let Some(s) = &mut self.session else { return };
        if !s.stale {
            return;
        }
        let Some((g, _)) = s.window else { return };
        if let Some(h) = self
            .others
            .iter_mut()
            .find(|o| !o.stale && o.window.is_some_and(|(og, _)| og == g))
        {
            s.take_document(h);
        }
    }

    /// A tab's label; a window that doesn't hold its document shows the holder's name and changed
    /// mark (every window of a changed document is marked, as in legacy 5.5).
    pub(crate) fn tab_label(&self, d: &Session) -> String {
        let holder = d.window.filter(|_| d.stale).and_then(|(g, _)| {
            self.session
                .iter()
                .chain(self.others.iter())
                .find(|o| !o.stale && o.window.is_some_and(|(og, _)| og == g))
        });
        match holder {
            Some(h) => {
                let name = if h.file.is_none() { h.stem() } else { &h.name };
                let n = match d.window {
                    Some((_, n)) if n > 1 => format!(":{n}"),
                    _ => String::new(),
                };
                format!("{name}{n}{}", if h.dirty { "*" } else { "" })
            }
            None => doc_label(d),
        }
    }

    /// The other windows (tabs) of the active document.
    pub(crate) fn sibling_windows(&self) -> usize {
        let Some((g, _)) = self.session.as_ref().and_then(|s| s.window) else {
            return 0;
        };
        self.others
            .iter()
            .filter(|o| o.window.is_some_and(|(og, _)| og == g))
            .count()
    }

    /// Closing one window of a document that has others: no prompt; another window takes
    /// the document's state, and a window left alone loses its number.
    pub(crate) fn close_window(&mut self, ctx: &egui::Context) {
        let Some(mut cur) = self.session.take() else {
            return;
        };
        let g = cur.window.map(|(g, _)| g);
        let mut left = self
            .others
            .iter_mut()
            .filter(|o| g.is_some() && o.window.map(|(og, _)| og) == g)
            .collect::<Vec<_>>();
        if let Some(h) = left.first_mut() {
            h.take_document(&mut cur);
        }
        if left.len() == 1 {
            // Window 1 shows no number. What knows the document by its group (Auto-Recovery,
            // a script running, a pinned Library) still finds it.
            if let Some((_, n)) = &mut left[0].window {
                *n = 1;
            }
        }
        self.session = Some(cur);
        self.discard(ctx, Discard::Close);
    }

    /// Another document is active: caches go, and dialogs holding the old one's values
    /// close.
    pub(crate) fn document_changed(&mut self) {
        // (In front of a movie's tab.)
        self.movie_tab = false;
        self.stage.invalidate();
        self.library.invalidate();
        self.doc_settings = None;
        self.publish_settings = None;
        self.save_template = None;
        self.revert_prompt = false;
        if let Some(s) = &mut self.session {
            s.recentre = true;
            if let Some(c) = self.clips.take() {
                s.put_clips(c);
            }
        }
    }

    /// Replaces the active document (a new tab's, or Revert's) with `doc`.
    pub(crate) fn replace_document(
        &mut self,
        name: String,
        doc: ide_model::Document,
        file: Option<std::path::PathBuf>,
    ) {
        let left_out = if file.is_some() {
            session::left_out(&doc)
        } else {
            Vec::new()
        };
        self.status = match &left_out[..] {
            [] => format!("Opened {name}"),
            [one] => format!("Opened {name}, but this couldn't be read: {one}"),
            [one, ..] => {
                let n = left_out.len();
                format!("Opened {name}, but {n} things couldn't be read: {one} …")
            }
        };
        // Onion skin settings are the application's, as in legacy 5.5: the next document keeps them
        // (anchored markers aside).
        let onion = self
            .session
            .as_ref()
            .or(self.others.last())
            .map(|s| session::OnionSkin {
                anchored: None,
                ..s.onion.clone()
            });
        let frame_view = self
            .session
            .as_ref()
            .or(self.others.last())
            .map(|s| s.frame_view);
        let mut next = Session::new(name, doc, self.fonts.clone());
        #[cfg(not(target_arch = "wasm32"))]
        {
            next.created = Some(xmp_now());
        }
        if let Some(o) = onion {
            next.onion = o;
        }
        if let Some(v) = frame_view {
            next.frame_view = v;
        }
        next.file = file;
        next.lossy = (!left_out.is_empty()).then_some(session::Lossy {
            converted: false,
            left_out,
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            next.disk = next.file.as_deref().and_then(session::disk_stamp);
            next.load_strings();
        }
        if let Some(s) = &mut self.session {
            self.clips = Some(s.take_clips());
        }
        self.session = Some(next);
        self.document_changed();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_path(&mut self, path: &std::path::Path) {
        // An uncompressed document by the `.xfl` in its folder.
        let folder = session::document_folder(path);
        let path = folder.as_deref().unwrap_or(path);
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        if path.is_dir() {
            match session::load_folder(path) {
                Ok(doc) => {
                    self.recents.add_file(path);
                    // Save writes the folder back: the document's path is its marker. Open
                    // already, it is switched to.
                    let marker = std::fs::read_dir(path)
                        .ok()
                        .and_then(|rd| {
                            rd.flatten().map(|e| e.path()).find(|p| {
                                p.is_file()
                                    && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xfl"))
                            })
                        })
                        .unwrap_or_else(|| path.join(format!("{name}.xfl")));
                    // Called by its marker's name, as legacy 5.5.
                    let shown = marker
                        .file_name()
                        .map_or(name, |n| n.to_string_lossy().into_owned());
                    self.opening_file = Some(marker);
                    self.set_document(shown, doc);
                }
                Err(e) => {
                    self.open_from = Some(path.to_path_buf());
                    self.fail_open(&name, &e.to_string());
                    self.open_from = None;
                }
            }
            return;
        }
        // A script or text file: a script document, as legacy 5.5 opens `notes.txt`; recent like a
        // document.
        if path.extension().is_some_and(|e| {
            ["as", "asc", "jsfl", "js", "txt"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        }) && path.is_file()
        {
            self.recents.add_file(path);
            self.open_script_later = Some(path.to_path_buf());
            return;
        }
        self.open_from = Some(path.to_path_buf());
        match std::fs::read(path) {
            Ok(b) => {
                if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("fla"))
                {
                    self.opening_file = Some(path.to_path_buf());
                    self.recents.add_file(path);
                }
                self.open_bytes(name, b);
                self.opening_file = None;
                // A SWF opened from disk loads what it loads from its folder.
                if let Some(o) = &mut self.open_swf
                    && o.2.is_none()
                {
                    o.2 = path.parent().map(std::path::Path::to_path_buf);
                }
            }
            Err(e) => self.fail_open(&name, &e.to_string()),
        }
        self.open_from = None;
    }

    /// File ▸ Import's file dialog (to the stage or the library).
    pub(crate) fn open_import_dialog(&mut self, to_stage: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.open = Some(OpenDialog {
                import: Some(to_stage),
                ..OpenDialog::at(self.dialog_dir())
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = to_stage;
            self.status = "Drop a PNG, JPEG, SVG or sound file on the window to import it.".into();
        }
    }

    /// The Color panel's Import…: Import to Library for a bitmap.
    pub(crate) fn color_import(&mut self) {
        let Some(to_stroke) = self.session.as_mut().and_then(|s| s.color_import.take()) else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.replace_sound = None;
            self.bitmap_fill_import = Some(to_stroke);
            self.open = Some(OpenDialog {
                import: Some(false),
                bitmap: true,
                ..OpenDialog::at(self.dialog_dir())
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = to_stroke;
            self.status = "Drop a PNG or JPEG file on the window to import it.".into();
        }
    }

    /// A bitmap imported by the Color panel: an ordinary Import to Library (a PNG with its
    /// graphic symbol), then the stroke's or fill's paint.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn import_bitmap_fill(
        &mut self,
        p: &std::path::Path,
        bytes: &[u8],
        to_stroke: bool,
    ) {
        let Some(s) = &mut self.session else {
            return;
        };
        let source = p.display().to_string();
        let r = s
            .import_bitmap(&source, bytes, session::now(), false)
            .and_then(|name| {
                ide_command::bitmap_paint(&s.doc, &name)
                    .map(|b| (name, b))
                    .ok_or_else(|| "not a bitmap".to_owned())
            });
        match r {
            Ok((name, b)) => {
                let base = if to_stroke {
                    s.stroke.as_ref().map(|p| p.paint.clone())
                } else {
                    s.fill.clone()
                }
                .unwrap_or_else(|| ide_geom::xfl::Paint::solid("#000000"));
                let paint = ide_geom::xfl::Paint {
                    pattern: Some(ide_geom::xfl::Pattern::Bitmap(b)),
                    ..base
                };
                color::set_target_paint(s, to_stroke, Some(paint));
                self.status = format!("Imported {name}");
                self.library.invalidate();
            }
            Err(e) => self.status = format!("{source}: {e}"),
        }
    }

    /// File ▸ Import of the file at `p`: to the stage, a bitmap whose name is numbered
    /// with the next number's file beside it asks first whether to import the whole
    /// sequence ([`Self::sequence_dialog`]); else as [`Self::import_image`].
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn import_path(&mut self, p: &std::path::Path, bytes: &[u8], to_stage: bool) {
        let source = p.display().to_string();
        let lower = source.to_ascii_lowercase();
        let bitmap = [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".tif", ".tiff"]
            .iter()
            .any(|e| lower.ends_with(e));
        if to_stage
            && bitmap
            && self.session.is_some()
            && let Some(files) = ide_command::numbered_sequence(&source, &|q: &str| {
                std::path::Path::new(q).is_file()
            })
        {
            self.seq_ask = Some(files.into_iter().map(std::path::PathBuf::from).collect());
            return;
        }
        self.import_image(&source, bytes, to_stage);
    }

    /// Legacy 5.5's question for a numbered file imported to the stage, in its words: Yes imports
    /// the sequence (a keyframe per image), No the file alone, Cancel nothing.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn sequence_dialog(&mut self, ctx: &egui::Context) {
        let Some(files) = self.seq_ask.clone() else {
            return;
        };
        let (mut yes, mut no, mut cancel) = (false, false, false);
        egui::Window::new(PRODUCT)
            .id(egui::Id::new("sequence ask"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show_modal(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(
                    "This file appears to be part of a sequence of images. Do you want to \
                     import all of the images in the sequence?",
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    cancel = ui.button("Cancel").cancel_clicked();
                    no = ui.button("No").clicked();
                    yes = ui.button("Yes").ok_clicked();
                });
            });
        if !(yes || no || cancel) {
            return;
        }
        self.seq_ask = None;
        if cancel {
            return;
        }
        if no {
            match std::fs::read(&files[0]) {
                Ok(b) => self.import_image(&files[0].display().to_string(), &b, true),
                Err(e) => self.status = format!("{}: {e}", files[0].display()),
            }
            return;
        }
        let mut read = Vec::new();
        for f in &files {
            match std::fs::read(f) {
                Ok(b) => read.push((f.display().to_string(), b)),
                Err(e) => {
                    self.status = format!("{}: {e}", f.display());
                    return;
                }
            }
        }
        let Some(s) = &mut self.session else { return };
        match s.import_sequence(&read, session::now()) {
            Ok(names) => {
                self.status = format!("Imported {} images", names.len());
                self.library.invalidate();
                self.stage.invalidate();
            }
            Err(e) => self.status = format!("{}: {e}", files[0].display()),
        }
    }

    /// A file dragged from the Files panel and dropped on the stage at `at` (the edited
    /// timeline's pixels): a picture imported there (centred), a sound imported and put on
    /// the current keyframe, an FLV through the Video Import choices, an FLA opened; one
    /// History step each.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn drop_file(&mut self, ctx: &egui::Context, p: &std::path::Path, at: (f64, f64)) {
        use files_panel::Importable as I;
        let source = p.display().to_string();
        let kind = files_panel::Importable::of(p);
        if matches!(kind, Some(I::Library) | None) {
            self.open_file(ctx, p);
            return;
        }
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("{source}: {e}");
                return;
            }
        };
        let before = self.session.as_ref().map_or(0, |s| s.history.position());
        match kind {
            Some(I::Image) => {
                self.import_image(&source, &bytes, true);
                if let Some(s) = &mut self.session
                    && s.history.position() > before
                {
                    s.centre_import_at(before, at, "Import to Stage");
                }
            }
            Some(I::Sound) => {
                let Some(s) = &mut self.session else { return };
                let r = s
                    .import_sound(&source, &bytes, session::now())
                    .and_then(|name| s.add_sound(&name).map(|()| name));
                self.status = match r {
                    Ok(name) => format!("Imported {name} onto the current keyframe"),
                    Err(e) => {
                        self.import_refused(&source, &e);
                        return;
                    }
                };
                let n = s.history.position().saturating_sub(before);
                s.history.merge_last(n, "Import Sound");
            }
            // The Video Import choices, then onto the stage.
            _ => self.import_image(&source, &bytes, true),
        }
        self.library.invalidate();
        self.stage.invalidate();
    }

    /// Opens a script or text file in the script editor the preferences name.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_script(&mut self, ctx: &egui::Context, p: &std::path::Path) {
        if self.prefs.builtin_scripts {
            self.scripts.open(p);
            self.show_pane(ctx, dock::Pane::Panel(PANEL_TABS[SCRIPTS_TAB].0.into()));
        } else if let Err(e) = prefs::launch(self.prefs.command(prefs::Editor::Script), p) {
            self.status = format!("{}: {e}", p.display());
        }
    }

    /// Files dropped on the window from the desktop: pictures, sounds and video onto the stage
    /// where they fell ([`Self::drop_file`]; no question about a
    /// numbered picture), anything else opened. The system tells the pointer's place only
    /// after the drop: they wait for its next move, a moment at most, and then fall in the
    /// middle of the view.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn take_dropped(
        &mut self,
        ctx: &egui::Context,
        files: impl Iterator<Item = std::path::PathBuf>,
    ) {
        let now = ctx.input(|i| i.time);
        for p in files {
            if files_panel::Importable::of(&p)
                .is_some_and(|k| k != files_panel::Importable::Library)
                && self.session.is_some()
            {
                self.dropped.push((now, p));
            } else {
                self.open_path(&p);
            }
        }
        let Some((at, _)) = self.dropped.first() else {
            return;
        };
        let moved = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::PointerMoved(_)))
        });
        if !moved && now - at < 0.4 {
            ctx.request_repaint();
            return;
        }
        let at = (moved
            .then(|| ctx.input(|i| i.pointer.latest_pos()))
            .flatten())
        .and_then(|p| self.stage.stage_point(p))
        .or(self.stage.visible_center)
        .unwrap_or((275.0, 200.0));
        for (_, p) in std::mem::take(&mut self.dropped) {
            self.drop_file(ctx, &p, at);
        }
    }

    /// Opens a file by its kind: a document here, a script in the script editor, images,
    /// sounds and video in the preferences' programs, anything else in the system's.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_file(&mut self, ctx: &egui::Context, p: &std::path::Path) {
        use files_panel::FileKind as K;
        let r = match K::of(p) {
            K::Document => {
                self.open_path(p);
                Ok(())
            }
            K::Script | K::Text => {
                self.open_script(ctx, p);
                Ok(())
            }
            K::Image => prefs::launch(self.prefs.command(prefs::Editor::Image), p),
            K::Sound => prefs::launch(self.prefs.command(prefs::Editor::Sound), p),
            K::Video => prefs::launch(self.prefs.command(prefs::Editor::Video), p),
            K::Movie | K::Other => open_with_system(p),
        };
        if let Err(e) = r {
            self.status = format!("{}: {e}", p.display());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_dialog(&mut self, ctx: &egui::Context) {
        let Some(dlg) = &mut self.open else { return };
        let doc_dir = self
            .session
            .as_ref()
            .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf));
        let (chosen, open) = match dlg.show(ctx, &mut self.recents, doc_dir.as_deref()) {
            file_dialog::Outcome::Open => (None, true),
            file_dialog::Outcome::Cancel => (None, false),
            file_dialog::Outcome::Chosen(p) => (Some(p), true),
        };
        if let Some(p) = chosen {
            let saving = self.open.as_ref().is_some_and(|d| d.save.is_some());
            let import = self.open.as_ref().and_then(|d| d.import);
            let swatches = self.open.as_ref().and_then(|d| d.swatches);
            let text = self.open.as_ref().is_some_and(|d| d.text);
            let external = self.open.as_ref().is_some_and(|d| d.external);
            let export = self.open.as_ref().and_then(|d| d.export);
            let preset = self.open.as_ref().and_then(|d| d.preset.clone());
            let as_file = self.open.as_ref().and_then(|d| d.as_file);
            let library = self.open.as_ref().and_then(|d| d.library.clone());
            let strings_xml = self.open.as_ref().is_some_and(|d| d.strings_xml);
            let snippets_xml = self.open.as_ref().and_then(|d| d.snippets_xml);
            let profile = self.open.as_ref().and_then(|d| d.profile);
            let as_path = self.open.as_ref().and_then(|d| d.as_path);
            let cue_points = self.open.as_ref().and_then(|d| d.cue_points);
            let motion_xml = self.open.as_ref().and_then(|d| d.motion_xml);
            let xml_schema = self.open.as_ref().and_then(|d| d.xml_schema);
            let content_path = self.open.as_ref().is_some_and(|d| d.content_path);
            let component = self.open.as_ref().and_then(|d| d.component);
            let frame_png = self.open.as_mut().and_then(|d| d.frame_png.take());
            self.open = None;
            if let Some(png) = frame_png {
                // An FLVPlayback's Export Frame.
                if let Err(e) = crate::write_file(&p, png) {
                    self.status = format!("{}: {e}", p.display());
                }
            } else if content_path {
                properties::content_path_picked(ctx, &p.to_string_lossy());
            } else if let Some(pick) = component {
                if let Some(d) = &mut self.component_def {
                    let bytes = std::fs::read(&p).map_err(|e| e.to_string());
                    d.picked(pick, &p.to_string_lossy(), bytes);
                }
            } else if let Some(field) = xml_schema {
                // Component Inspector ▸ Import XML Schema.
                let r = match (std::fs::read(&p), &mut self.session) {
                    (Ok(b), Some(s)) => s.import_xml_schema(field, &b),
                    (Err(e), _) => Err(e.to_string()),
                    _ => Ok(()),
                };
                if let Err(e) = r {
                    self.status = format!("{}: {e}", p.display());
                }
            } else if let Some(export) = motion_xml {
                // Commands ▸ Export Motion XML / Import Motion XML.
                let r = if export {
                    let text = self.save_text.take().unwrap_or_default();
                    crate::write_file(&p, text).map_err(|e| e.to_string())
                } else {
                    match (std::fs::read(&p), &mut self.session) {
                        (Ok(b), Some(s)) => s.import_motion_xml(&b),
                        (Err(e), _) => Err(e.to_string()),
                        _ => Ok(()),
                    }
                };
                if let Err(e) = r {
                    self.status = format!("{}: {e}", p.display());
                }
            } else if let Some(export) = cue_points {
                // Properties ▸ CUE POINTS ▸ Import… / Export….
                let r = if export {
                    let text = self.save_text.take().unwrap_or_default();
                    crate::write_file(&p, text).map_err(|e| e.to_string())
                } else {
                    match (std::fs::read(&p), &mut self.session) {
                        (Ok(b), Some(s)) => s.import_cue_points(&b),
                        (Err(e), _) => Err(e.to_string()),
                        _ => Ok(()),
                    }
                };
                if let Err(e) = r {
                    self.status = format!("{}: {e}", p.display());
                }
            } else if let Some(pick) = as_path {
                let doc_dir = self
                    .session
                    .as_ref()
                    .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf));
                if let Some(d) = &mut self.publish_settings {
                    d.picked_in(pick, &p, doc_dir.as_deref());
                }
            } else if let Some(export) = profile {
                // Publish Settings ▸ Import profile… / Export profile….
                let r = if export {
                    let text = self.save_text.take().unwrap_or_default();
                    crate::write_file(&p, text).map_err(|e| e.to_string())
                } else {
                    match (std::fs::read(&p), &mut self.publish_settings) {
                        (Ok(b), Some(d)) => d.import_file(b),
                        (Err(e), _) => Err(e.to_string()),
                        _ => Ok(()),
                    }
                };
                if let Err(e) = r {
                    self.status = format!("{}: {e}", p.display());
                }
            } else if let Some(export) = snippets_xml {
                // Code Snippets ▸ Import / Export Code Snippets XML.
                if export {
                    self.snippets.export_file(&p);
                } else {
                    match std::fs::read(&p) {
                        Ok(b) => self.snippets.import_file(&b),
                        Err(e) => self.status = format!("{}: {e}", p.display()),
                    }
                }
            } else if strings_xml {
                // Strings panel ▸ Import XML….
                self.status = match (std::fs::read(&p), &mut self.session) {
                    (Ok(b), Some(s)) => self
                        .strings
                        .import(s, &b)
                        .unwrap_or_else(|e| format!("{}: {e}", p.display())),
                    (Err(e), _) => format!("{}: {e}", p.display()),
                    _ => String::new(),
                };
            } else if let Some(lf) = library {
                self.library_file(lf, &p);
            } else if let Some(export) = as_file {
                // Actions panel ▸ Import Script / Export Script.
                let r = if export {
                    let text = self.save_text.take().unwrap_or_default();
                    crate::write_file(&p, scripts_panel::export_bytes(&text))
                        .map(|()| format!("Exported {}", p.display()))
                } else {
                    std::fs::read(&p).map(|b| {
                        self.actions.import_text(&scripts_panel::import_text(&b));
                        format!("Imported {}", p.display())
                    })
                };
                self.status = r.unwrap_or_else(|e| format!("{}: {e}", p.display()));
            } else if let Some(pf) = preset {
                // Motion Presets ▸ Import… / Export…: the preset file copied.
                let r = match pf {
                    file_dialog::PresetFile::Import(folder) => {
                        match motion_presets::custom_dir(&folder) {
                            Some(d) => std::fs::create_dir_all(&d)
                                .and_then(|()| {
                                    std::fs::copy(&p, d.join(p.file_name().unwrap_or_default()))
                                })
                                .map(|_| format!("Imported {}", p.display()))
                                .map_err(|e| e.to_string()),
                            None => Err("No settings folder for presets.".into()),
                        }
                    }
                    file_dialog::PresetFile::Export(src) => motion_presets::read_bytes(&src)
                        .and_then(|b| crate::write_file(&p, b).map_err(|e| e.to_string()))
                        .map(|()| format!("Exported {}", p.display())),
                };
                self.presets.reload();
                self.status = r.unwrap_or_else(|e| format!("{}: {e}", p.display()));
            } else if let Some((kind, f)) = export {
                self.export_format[usize::from(kind == export_ui::Kind::Movie)] = f;
                self.begin_export(kind, export_ui::formats(kind)[f], &p);
            } else if external {
                self.open_external(&p);
            } else if text {
                let text = self
                    .save_text
                    .take()
                    .unwrap_or_else(|| self.output.text.clone());
                if let Err(e) = crate::write_file(&p, text) {
                    self.status = format!("{}: {e}", p.display());
                }
            } else if let Some(op) = swatches {
                self.swatch_file(op, &p);
            } else if saving {
                self.save_chosen(ctx, &p);
            } else if let Some(to_stage) = import {
                match std::fs::read(&p) {
                    // Sound Properties ▸ Import…: the sound's data from this file.
                    Ok(b) if self.replace_sound.is_some() => {
                        let name = self.replace_sound.take().unwrap_or_default();
                        if let Some(s) = &mut self.session {
                            self.status = match s.replace_sound(
                                &name,
                                &p.display().to_string(),
                                &b,
                                session::now(),
                            ) {
                                Ok(()) => format!("Imported {} into {name}", p.display()),
                                Err(e) => format!("{}: {e}", p.display()),
                            };
                            self.library.invalidate();
                        }
                    }
                    // The Color panel's Import…: the bitmap becomes the target's paint.
                    Ok(b) if self.bitmap_fill_import.is_some() => {
                        let to_stroke = self.bitmap_fill_import.take().unwrap_or(false);
                        self.import_bitmap_fill(&p, &b, to_stroke);
                    }
                    Ok(b) => self.import_path(&p, &b, to_stage),
                    Err(e) => self.status = format!("{}: {e}", p.display()),
                }
            } else {
                self.open_path(&p);
            }
        } else if !open {
            self.open = None;
            self.bitmap_fill_import = None;
            self.save_cancelled();
        }
    }
}
