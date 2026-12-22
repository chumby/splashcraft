//! Auto-Save, Auto-Recovery and the copies written when the program fails.

use crate::*;

impl App {
    /// Runs `f`; a panic in it goes on once what is unsaved is kept ([`Self::rescue`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn guarded(&mut self, f: impl FnOnce(&mut Self)) {
        let run = std::panic::AssertUnwindSafe(|| f(self));
        if let Err(e) = std::panic::catch_unwind(run) {
            self.rescue();
            std::panic::resume_unwind(e);
        }
    }

    /// After a panic, before the program ends: every changed document's Auto-Recovery copy
    /// (whatever Preferences say of Auto-Recovery), and `recovery::CRASH` for the next start.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn rescue(&mut self) {
        // (The error may have been in this very document.)
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.commit_script()));
        let settings = self.recovery_settings();
        let stamp = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
        let (mut copies, mut failed) = (Vec::new(), Vec::new());
        for s in self.session.iter().chain(self.others.iter()) {
            if !s.dirty || s.stale {
                continue;
            }
            let recovery = &mut self.recovery;
            // The document the error was in may not be writable: the others still are.
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Self::write_recovery_copy(recovery, s, &stamp, settings.as_deref())
            }));
            match done {
                Ok(Some(Ok(p))) => copies.push(p),
                _ => failed.push(s.name.clone()),
            }
        }
        if let Some(dir) = &settings {
            self.recovery.write_list(dir);
            let _ = write_file(
                dir.join(recovery::CRASH),
                recovery::crash_text(&copies, &failed),
            );
        }
    }

    /// Auto-Save (Modify ▸ Document): a document that has had changes for its interval is saved to
    /// its file; an untitled one asks for a file once (Save As), as legacy 5.5 does
    /// (`autoSaveHasPrompted`). Not while a dialog, prompt or script is up.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn auto_save(&mut self, ctx: &egui::Context, now: f64) {
        let mut due = Vec::new();
        // A script being typed is a change too.
        let typed = (self.session.as_ref())
            .filter(|_| self.actions.dirty)
            .map(|s| s.id);
        for s in self.session.iter_mut().chain(self.others.iter_mut()) {
            if !(s.dirty || typed == Some(s.id)) || s.stale {
                s.dirty_since = None;
                continue;
            }
            let since = *s.dirty_since.get_or_insert(now);
            let d = &s.doc.dom;
            let interval = f64::from(d.auto_save_minutes()) * 60.0;
            if d.auto_save_enabled == Some(true)
                && s.lossy.is_none()
                && now - since >= interval
                && (s.file.is_some() || d.auto_save_has_prompted != Some(true))
            {
                due.push(s.id);
            }
        }
        if due.is_empty()
            || self.open.is_some()
            || self.save_prompt.is_some()
            || self.revert_prompt
            || self.job.is_some()
        {
            return;
        }
        self.commit_script();
        let start = self.active_at;
        for id in due {
            let Some(i) = self.doc_index(|s| s.id == id) else {
                continue;
            };
            self.switch_document(i);
            let Some(s) = &mut self.session else { continue };
            match s.file.clone() {
                Some(path) => {
                    if s.changed_on_disk() {
                        s.dirty_since = Some(now);
                        self.status = format!(
                            "Not auto-saved: another program has changed {}",
                            path.display()
                        );
                    } else if self.write_document(&path, false).is_ok() {
                        self.status = format!("Auto-saved {}", path.display());
                    } else {
                        // The status says why; again after the next change's interval.
                        let why = std::mem::take(&mut self.status);
                        self.status = format!("Not auto-saved: {why}");
                        if let Some(s) = &mut self.session {
                            s.dirty_since = Some(now);
                        }
                    }
                }
                None => {
                    // Untitled: Save As, once; it stays on this document.
                    s.mark_auto_save_prompted();
                    s.dirty_since = None;
                    self.run(ctx, Command::SaveAs);
                    return;
                }
            }
        }
        self.switch_document(start);
    }

    /// Auto-Recovery (Preferences ▸ General): every interval, a copy of each changed document
    /// (`recovery`). First, legacy 5.5's question for a saved, changed document without Auto-Save,
    /// once. A closed document's copy goes.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn auto_recovery(&mut self, now: f64) {
        let open: Vec<u64> = self
            .session
            .iter()
            .chain(self.others.iter())
            .map(window_group)
            .collect();
        let settings = self.recovery_settings();
        if self.recovery.keep_only(&open)
            && let Some(dir) = &settings
        {
            self.recovery.write_list(dir);
        }
        let b = prefs::behavior();
        if !b.auto_recovery {
            self.recovery_at = None;
            return;
        }
        let start = *self.recovery_at.get_or_insert(now);
        if now - start < f64::from(b.auto_recovery_minutes.max(1)) * 60.0
            || self.recovery_ask.is_some()
            || self.open.is_some()
            || self.save_prompt.is_some()
            || self.job.is_some()
        {
            return;
        }
        self.commit_script();
        if b.warns(prefs::WARN_RECOVERY)
            && let Some(s) = self
                .session
                .iter_mut()
                .chain(self.others.iter_mut())
                .find(|s| {
                    s.dirty
                        && !s.stale
                        && s.file.is_some()
                        && !s.recovery_asked
                        && s.doc.dom.auto_save_enabled != Some(true)
                })
        {
            s.recovery_asked = true;
            let path = s
                .file
                .as_ref()
                .map(|f| f.display().to_string())
                .unwrap_or_default();
            self.recovery_ask = Some((s.id, path, true, false));
            return;
        }
        self.recovery_at = Some(now);
        self.write_recovery_copies();
    }

    /// The settings folder for Auto-Recovery's list and untitled documents' copies (not in
    /// tests).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn recovery_settings(&self) -> Option<std::path::PathBuf> {
        if self.persist {
            spelling::config_dir()
        } else {
            None
        }
    }

    /// Writes each changed document's Auto-Recovery copy and the list of them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn write_recovery_copies(&mut self) {
        let settings = self.recovery_settings();
        let stamp = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
        for s in self.session.iter().chain(self.others.iter()) {
            if !s.dirty || s.stale {
                continue;
            }
            if let Some(Err(e)) =
                Self::write_recovery_copy(&mut self.recovery, s, &stamp, settings.as_deref())
            {
                log::warn!("Auto-Recovery: {e}");
            }
        }
        if let Some(dir) = &settings {
            self.recovery.write_list(dir);
        }
    }

    /// Writes document `s`'s Auto-Recovery copy, unless it is there already; where it is.
    /// `None`: nowhere to write it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn write_recovery_copy(
        recovery: &mut recovery::Copies,
        s: &Session,
        stamp: &str,
        settings: Option<&std::path::Path>,
    ) -> Option<Result<std::path::PathBuf, String>> {
        let id = window_group(s);
        let path = recovery::copy_path(s.file.as_deref(), &s.name, stamp, settings)?;
        let stem = path
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let bytes = s.fla_bytes_as(&stem);
        if recovery.has(id, &bytes)
            && let Some(w) = recovery.written.iter().find(|w| w.0 == id)
        {
            return Some(Ok(w.1.clone()));
        }
        if let Some(dir) = settings
            && s.file.is_none()
        {
            let _ = std::fs::create_dir_all(dir);
        }
        Some(match recovery.write(id, path.clone(), &bytes) {
            Ok(()) => Ok(path),
            Err(e) => Err(format!("{}: {e}", path.display())),
        })
    }

    /// Auto-Recovery's question, in legacy 5.5's words: No goes on; Yes saves the document and
    /// turns on its Auto-Save. Either way the copies are written then.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn recovery_dialog(&mut self, ctx: &egui::Context, now: f64) {
        let Some((id, path, mut enable, mut dont)) = self.recovery_ask.clone() else {
            return;
        };
        let (mut yes, mut no) = (false, false);
        egui::Window::new(PRODUCT)
            .id(egui::Id::new("auto-recovery ask"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show_modal(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(format!("You have unsaved changes to '{path}'."));
                ui.add_space(6.0);
                ui.label("Would you like to save your document and enable auto-save at this time?");
                ui.checkbox(&mut enable, "Enable auto-recovery");
                ui.checkbox(&mut dont, "Don't show again.");
                ui.horizontal(|ui| {
                    no = ui.button("No").cancel_clicked();
                    yes = ui.button("Yes").ok_clicked();
                });
            });
        self.recovery_ask = Some((id, path, enable, dont));
        if !(yes || no) {
            return;
        }
        self.recovery_ask = None;
        if dont {
            self.warning_off(ctx, prefs::WARN_RECOVERY);
        }
        if !enable {
            self.prefs.behavior.auto_recovery = false;
            apply_behavior(ctx, self.prefs.behavior);
            if self.persist
                && let Err(e) = self.prefs.save()
            {
                self.status = format!("Preferences not saved: {e}");
            }
        }
        if yes && let Some(i) = self.doc_index(|s| s.id == id) {
            let start = self.active_at;
            self.switch_document(i);
            if let Some(s) = &mut self.session {
                s.enable_auto_save();
                if let Some(f) = s.file.clone() {
                    self.save_to(&f, false);
                }
            }
            self.switch_document(start);
        }
        if self.prefs.behavior.auto_recovery {
            self.recovery_at = Some(now);
            self.write_recovery_copies();
        }
    }
}
