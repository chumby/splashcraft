//! Saving: the files written, the questions before work is lost, Revert, Save All.

use crate::*;

/// The time as XMP writes it, in UTC in the browser (`2026-11-17T18:30:00Z`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn xmp_now() -> String {
    let iso = String::from(js_sys::Date::new_0().to_iso_string());
    // `2026-11-17T18:30:00.000Z`: XMP's form has no milliseconds.
    match iso.split_once('.') {
        Some((head, _)) => format!("{head}Z"),
        None => iso,
    }
}

/// The local time as XMP writes it (`2026-11-17T10:30:00-08:00`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn xmp_now() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

/// Why a document can't be saved ([`App::write_document`]).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveError {
    /// Another document's file.
    Open,
    ReadOnly,
    Full,
    Other,
}

/// Whether two paths lead to one file.
pub(crate) fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b
        || (std::fs::canonicalize(a).ok()).is_some_and(|a| std::fs::canonicalize(b).ok() == Some(a))
}

/// What the unsaved-changes prompt guards: closing the document, or quitting.
pub(crate) enum Discard {
    Close,
    Quit,
}

/// Writes a file of the user's: what is there stays if it can't be written whole.
pub(crate) fn write_file(
    path: impl AsRef<std::path::Path>,
    data: impl AsRef<[u8]>,
) -> std::io::Result<()> {
    ide_xfl::files::write_safely(path.as_ref(), data.as_ref())
}

impl App {
    /// What is being typed in the Actions panel, into the document.
    pub(crate) fn commit_script(&mut self) {
        if let Some(s) = &mut self.session {
            self.actions.commit(s);
        }
    }

    /// File ▸ Quit (and the window's close button): asks to save each changed document
    /// first (closing them one by one when there are several; Cancel stops).
    pub(crate) fn request_quit(&mut self, ctx: &egui::Context) {
        self.commit_script();
        // Unsaved scripts first; the Scripts panel's Act::Quit comes back here.
        if !std::mem::take(&mut self.scripts_quit_ok) && self.scripts.dirty_count() > 0 {
            self.scripts.ask_quit();
            return;
        }
        // The documents open now, for On launch ▸ Last Documents Open.
        let open: Vec<_> = (0..self.doc_count())
            .filter_map(|i| self.doc_at(i).filter(|s| !s.stale)?.file.clone())
            .collect();
        self.recents.set_last_open(open);
        // Only the window holding a document knows whether it changed.
        let dirty = |s: &Session| s.dirty && !s.stale;
        if self.doc_index(dirty).is_none() {
            self.discard(ctx, Discard::Quit);
        } else if self.others.is_empty() {
            self.save_prompt = Some(Discard::Quit);
        } else {
            self.closing_all = Some(true);
            self.run(ctx, Command::Close);
        }
    }

    /// Gives up the open document for `then`.
    pub(crate) fn discard(&mut self, ctx: &egui::Context, then: Discard) {
        match then {
            Discard::Close => {
                if let Some(mut s) = self.session.take() {
                    self.clips = Some(s.take_clips());
                }
                // The tab after it becomes active (the one before, for the last).
                if !self.others.is_empty() {
                    let i = self.active_at.min(self.others.len() - 1);
                    self.session = Some(self.others.remove(i));
                    self.active_at = i;
                    self.reclaim();
                } else {
                    self.active_at = 0;
                }
                self.document_changed();
                match self.closing_all {
                    Some(_) if self.session.is_some() => self.run(ctx, Command::Close),
                    Some(quit) => {
                        self.closing_all = None;
                        if quit {
                            self.discard(ctx, Discard::Quit);
                        }
                    }
                    None => {}
                }
            }
            Discard::Quit => {
                // Quitting closes every document: their Auto-Recovery copies go.
                #[cfg(not(target_arch = "wasm32"))]
                if self.recovery.keep_only(&[])
                    && let Some(dir) = self.recovery_settings()
                {
                    self.recovery.write_list(&dir);
                }
                self.quit_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// The unsaved-changes prompt while it is up: Save (to the document's file, else
    /// through Save As), Don't Save, or Cancel.
    pub(crate) fn save_prompt_dialog(&mut self, ctx: &egui::Context) {
        if self.save_prompt.is_none() {
            return;
        }
        let Some(s) = &self.session else {
            self.save_prompt = None;
            return;
        };
        // Legacy 5.5 names an untitled document without an extension ("Untitled-464").
        let name = if s.file.is_none() {
            s.stem().to_owned()
        } else {
            s.name.clone()
        };
        if let Some(choice) = save_prompt::show(ctx, &name) {
            self.answer_save_prompt(ctx, choice);
        }
    }

    /// The prompt answered with `choice`.
    pub(crate) fn answer_save_prompt(&mut self, ctx: &egui::Context, choice: save_prompt::Choice) {
        let Some(then) = self.save_prompt.take() else {
            return;
        };
        match choice {
            save_prompt::Choice::Cancel => self.closing_all = None,
            save_prompt::Choice::DontSave => self.discard(ctx, then),
            save_prompt::Choice::Save => {
                #[cfg(not(target_arch = "wasm32"))]
                match self.session.as_ref().and_then(|s| s.file.clone()) {
                    Some(path) => {
                        self.save_to(&path, false);
                        if self.session.as_ref().is_some_and(|s| !s.dirty) {
                            self.discard(ctx, then);
                        } else if self.open.is_some() || self.asks_save_over() {
                            // A read-only file: Save As asks for another. Or the question
                            // whether to save over an older file.
                            self.after_save = Some(then);
                        } else {
                            self.closing_all = None;
                        }
                    }
                    None => {
                        self.after_save = Some(then);
                        self.run(ctx, Command::SaveAs);
                    }
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = then;
                    self.status = "Saving from the browser is not available yet.".into();
                }
            }
        }
    }

    /// Saves the document to `path` ([`Self::write_document`]), with legacy 5.5's alerts when that
    /// fails. Save of a read-only file asks for another, and Save As of one says so and asks again.
    /// Whether it was saved.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_to(&mut self, path: &std::path::Path, save_as: bool) -> bool {
        if !save_as && self.ask_save_over() {
            return false;
        }
        self.save_now(path, save_as)
    }

    /// Whether Save would lose something of document `s`'s file, or what another program wrote
    /// there, and is to ask first.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn saves_over(s: &Session) -> Option<(usize, String)> {
        let (which, text) = warnings::save_over(s.lossy.as_ref(), s.changed_on_disk())?;
        (which != prefs::WARN_OLD_FORMAT || prefs::behavior().warns(which)).then_some((which, text))
    }

    /// Save of a document whose file would lose something: the question is up then, and its
    /// Save goes on (`warnings::Then::Save`). Not over a read-only file, which asks for another.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn ask_save_over(&mut self) -> bool {
        let Some(s) = &self.session else { return false };
        let read_only =
            |f: &std::path::PathBuf| std::fs::metadata(f).is_ok_and(|m| m.permissions().readonly());
        if s.file.as_ref().is_some_and(read_only) {
            return false;
        }
        let Some((which, text)) = Self::saves_over(s) else {
            return false;
        };
        self.warn_ask = Some(warnings::Ask {
            pending: warnings::Pending {
                which,
                text,
                then: warnings::Then::Save(s.id),
            },
            dont: false,
        });
        true
    }

    /// Whether the question of [`App::ask_save_over`] is up.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn asks_save_over(&self) -> bool {
        (self.warn_ask.as_ref()).is_some_and(|a| matches!(a.pending.then, warnings::Then::Save(_)))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_now(&mut self, path: &std::path::Path, save_as: bool) -> bool {
        let alerts = match self.write_document(path, save_as) {
            Ok(()) => return true,
            Err(SaveError::ReadOnly) => {
                self.status = format!("{}: read-only", path.display());
                if save_as {
                    self.alerts([format!(
                        "The file '{}' is read-only.  Please try again with a different filename.",
                        path.display()
                    )]);
                }
                self.ask_save_as();
                return false;
            }
            Err(SaveError::Open) => Some(format!(
                "{} is already open in another window.",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
            Err(SaveError::Full) => Some("Destination disk drive is full.".to_owned()),
            Err(SaveError::Other) => None,
        };
        self.alerts(alerts.into_iter().chain([format!(
            "Unable to save the document as \"{}\".\n\nPlease try saving to a different filename \
             or to a different location.",
            path.display()
        )]));
        false
    }

    /// Alerts, one after another.
    pub(crate) fn alerts(&mut self, texts: impl IntoIterator<Item = String>) {
        self.next_alerts.extend(texts);
        if self.class_alert.is_none() {
            self.class_alert = self.next_alerts.pop_front().map(|t| (t, false));
        }
    }

    /// Save As's dialog, at the document's folder and name.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn ask_save_as(&mut self) {
        let Some(s) = &self.session else { return };
        // An uncompressed document's folder is the thing saved: beside it.
        let folder = s.file.as_deref().and_then(session::document_folder);
        let dir = folder
            .as_deref()
            .or(s.file.as_deref())
            .and_then(|f| f.parent().map(std::path::Path::to_path_buf))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        let lower = s.name.to_ascii_lowercase();
        let name = if lower.ends_with(".fla") || lower.ends_with(".xfl") {
            s.name.clone()
        } else {
            format!("{}.fla", s.name)
        };
        self.open = Some(OpenDialog {
            save: Some(name),
            ..OpenDialog::at(dir)
        });
    }

    /// Writes the document to `path` as an FLA. Save As (`save_as`) of a document that had a file
    /// first makes its sounds' and bitmaps' source paths relative to the new folder, as legacy 5.5
    /// does (`ide_command::source_path`). The reason it can't goes to the status line too.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn write_document(
        &mut self,
        path: &std::path::Path,
        save_as: bool,
    ) -> Result<(), SaveError> {
        // An uncompressed document's folder and marker.
        let folder = file_dialog::xfl_folder(path).map(|dir| {
            let stem = dir
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let marker = dir.join(format!("{stem}.xfl"));
            (dir, stem, marker)
        });
        let file = folder
            .as_ref()
            .map_or(path, |(_, _, m)| m.as_path())
            .to_path_buf();
        let Some(s) = &self.session else {
            return Ok(());
        };
        // Another document's file (its other windows are this document).
        let window = |s: &Session| s.window.map(|(g, _)| g);
        let (id, group) = (s.id, window(s));
        let clash = |o: &Session| {
            o.id != id
                && !o.stale
                && (group.is_none() || window(o) != group)
                && o.file.as_ref().is_some_and(|g| same_file(g, &file))
        };
        if save_as && self.doc_index(clash).is_some() {
            self.status = format!("{}: open already", path.display());
            return Err(SaveError::Open);
        }
        if std::fs::metadata(&file).is_ok_and(|m| m.permissions().readonly()) {
            return Err(SaveError::ReadOnly);
        }
        let Some(s) = &mut self.session else {
            return Ok(());
        };
        // Sources are relative to the folder, as to an FLA's.
        let sources = save_as.then(|| s.doc.clone());
        if save_as {
            s.rebase_sources(&file);
        }
        s.store_playhead();
        s.update_xmp(&file, &xmp_now());
        let (done, shown, name) = match folder {
            Some((dir, stem, _)) => {
                let name = format!("{stem}.xfl");
                (s.save_folder(&dir, &stem), dir, name)
            }
            None => {
                let part = |n: Option<&std::ffi::OsStr>| {
                    n.map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                };
                let bytes = s.fla_bytes_as(&part(path.file_stem()));
                (
                    ide_jsfl::files::write_safely(path, &bytes).map_err(|e| (file.clone(), e)),
                    file.clone(),
                    part(path.file_name()),
                )
            }
        };
        if let Err((at, e)) = done {
            // The document stays with its file, and its sources as that has them.
            if let Some(d) = sources {
                s.put_back(&d);
            }
            self.status = format!("{}: {e}", at.display());
            return Err(match e.kind() {
                std::io::ErrorKind::StorageFull => SaveError::Full,
                _ => SaveError::Other,
            });
        }
        // An uncompressed document's path is its marker, as legacy 5.5's `document.path`.
        s.file = Some(file.clone());
        s.dirty = false;
        s.lossy = None;
        s.disk = session::disk_stamp(&file);
        s.name = name;
        let strings = s.write_strings(&file);
        // Closing it asks again.
        s.dirty = strings.is_err();
        self.recents.add_file(&shown);
        self.status = format!("Saved {}", shown.display());
        if let Err(e) = strings {
            self.status = format!("Saved {}, but not its strings", shown.display());
            self.alerts([format!(
                "The document is saved, but not its strings.\n\n{e}"
            )]);
        }
        Ok(())
    }

    /// Where the file dialog starts: the last folder a file was picked from, else the
    /// document's folder, else the working folder.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn dialog_dir(&self) -> std::path::PathBuf {
        self.recents
            .dirs
            .iter()
            .find(|d| d.is_dir())
            .cloned()
            .or_else(|| {
                self.session
                    .as_ref()
                    .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf))
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default()
    }

    /// Save As's dialog chose `p`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_chosen(&mut self, ctx: &egui::Context, p: &std::path::Path) {
        let saved = self.save_to(p, true);
        self.saved_next(ctx, saved);
    }

    /// After a save the user was asked about.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn saved_next(&mut self, ctx: &egui::Context, saved: bool) {
        // A Save As the unsaved-changes prompt or Save All started: then close or
        // quit, or the next document. Not while it asks again, and no more after a
        // failure.
        if self.open.is_none() {
            self.save_all_next(saved);
            match self.after_save.take() {
                Some(then) if saved => self.discard(ctx, then),
                Some(_) => self.closing_all = None,
                None => {}
            }
        }
    }

    /// Save As's dialog cancelled: so is the close that started it, as in legacy 5.5, and Save All.
    pub(crate) fn save_cancelled(&mut self) {
        if self.after_save.take().is_some() {
            self.closing_all = None;
        }
        self.save_all_next(false);
    }

    /// File ▸ Save All: every document with a file saved to it; then Save As for each untitled one
    /// in turn, until one is cancelled.
    pub(crate) fn save_all(&mut self, ctx: &egui::Context) {
        let start = self.active_at;
        let Some(start_id) = self.session.as_ref().map(|s| s.id) else {
            return;
        };
        let mut ask = std::collections::VecDeque::new();
        let mut groups = std::collections::HashSet::new();
        for i in 0..self.doc_count() {
            // A document with several windows: saved once.
            if let Some((g, _)) = self.doc_at(i).and_then(|s| s.window)
                && !groups.insert(g)
            {
                continue;
            }
            let Some((id, file)) = self.doc_at(i).map(|s| (s.id, s.file.clone())) else {
                continue;
            };
            match file {
                #[cfg(not(target_arch = "wasm32"))]
                Some(path)
                    if !std::fs::metadata(&path).is_ok_and(|m| m.permissions().readonly())
                        && self.doc_at(i).is_none_or(|s| Self::saves_over(s).is_none()) =>
                {
                    self.switch_document(i);
                    self.save_to(&path, false);
                }
                #[cfg(target_arch = "wasm32")]
                Some(_) => {}
                // Untitled, its file read-only, or it would lose something.
                _ => ask.push_back(id),
            }
        }
        self.switch_document(start);
        #[cfg(target_arch = "wasm32")]
        if !ask.is_empty() {
            self.run(ctx, Command::SaveAs);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = ctx;
            self.saving_all = Some((start_id, ask));
            self.ask_save_all();
        }
        #[cfg(target_arch = "wasm32")]
        let _ = start_id;
    }

    /// Save All: Save As for the next document that needs a file; none left, back to the
    /// document it started from.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn ask_save_all(&mut self) {
        while let Some((start, ask)) = &self.saving_all {
            let (next, start) = (ask.front().copied(), *start);
            let i = self.doc_index(|s| s.id == next.unwrap_or(start));
            if let Some(i) = i {
                self.switch_document(i);
            }
            if next.is_none() {
                self.saving_all = None;
            } else if i.is_some() {
                if !self.ask_save_over() {
                    self.ask_save_as();
                }
                return;
            } else if let Some((_, ask)) = &mut self.saving_all {
                ask.pop_front();
            }
        }
    }

    /// Save All's Save As answered: the next document's, as in legacy 5.5, or (cancelled, or it
    /// couldn't be saved) no more of them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_all_next(&mut self, saved: bool) {
        let Some((_, ask)) = &mut self.saving_all else {
            return;
        };
        if saved {
            ask.pop_front();
        } else {
            ask.clear();
        }
        self.ask_save_all();
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn save_all_next(&mut self, _: bool) {}

    /// File ▸ Save as Template…'s warning and dialog while open; Save writes the template.
    pub(crate) fn save_template_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.save_template else {
            return;
        };
        let root = new_document::templates_dir();
        let out = d.show(ctx, self.fonts.as_ref(), root.as_deref());
        if std::mem::take(&mut d.silenced) {
            self.warning_off(ctx, prefs::WARN_TEMPLATE_HISTORY);
        }
        let Some(out) = out else {
            return;
        };
        let (Some(req), Some(s)) = (out, &self.session) else {
            self.save_template = None;
            return;
        };
        // The dialog stays, with what was typed, until it is saved.
        if req.path.exists() {
            let name = req.path.file_stem().unwrap_or_default().to_string_lossy();
            let text = format!(
                "This category already has a template named '{name}'.  Please try again with a \
                 different name."
            );
            self.alerts([text]);
            return;
        }
        let stem = req
            .path
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let bytes = save_template::template_bytes(&s.doc, &req.description, &stem);
        let written = req
            .path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| write_file(&req.path, &bytes));
        match written {
            Ok(()) => {
                self.save_template = None;
                self.status = format!("Saved the template {}", req.path.display());
            }
            Err(e) => self.alerts([format!("{}: {e}", req.path.display())]),
        }
    }

    /// File ▸ Revert's confirmation (legacy 5.5's words), then the saved file reopened.
    pub(crate) fn revert_dialog(&mut self, ctx: &egui::Context) {
        if !self.revert_prompt {
            return;
        }
        let Some(s) = &self.session else {
            self.revert_prompt = false;
            return;
        };
        let mut answer = None;
        let r = crate::modal::alert(ctx, "revert prompt", |ui| {
            ui.set_max_width(380.0);
            ui.label(
                egui::RichText::new(format!(
                    "Do you want to revert to the most recently saved revision of the \
                     document “{}”?",
                    s.name
                ))
                .strong(),
            );
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Your current changes will be lost.").small());
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Revert").ok_clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").cancel_clicked() {
                    answer = Some(false);
                }
            });
        });
        if answer.is_none() && r.should_close() {
            answer = Some(false);
        }
        let Some(revert) = answer else { return };
        self.revert_prompt = false;
        if revert {
            self.revert();
        }
    }

    /// Reloads the document from its file, dropping the changes.
    pub(crate) fn revert(&mut self) {
        let Some((name, path)) = self
            .session
            .as_ref()
            .and_then(|s| Some((s.name.clone(), s.file.clone()?)))
        else {
            return;
        };
        match session::load_path(&path) {
            Ok(doc) => {
                let old = self.session.take();
                if let Some(mut old) = old {
                    self.clips = Some(old.take_clips());
                    self.replace_document(name.clone(), doc, Some(path));
                    if let Some(s) = &mut self.session {
                        s.replaces(&old);
                    }
                }
                self.status = format!("Reverted {name}");
            }
            Err(e) => self.status = format!("{}: {e}", path.display()),
        }
    }
}
