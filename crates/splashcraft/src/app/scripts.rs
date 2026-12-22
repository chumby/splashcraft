//! Scripts: running them, what they ask of the app, and the Commands menu's files.

use crate::*;

/// The user's Commands folder (PLAN §12a): `.jsfl` files there appear in the Commands menu, as
/// legacy 5.5's `Configuration/Commands`. `$XDG_CONFIG_HOME/splashcraft/Commands` (else
/// `~/.config/…`) on Linux, `~/Library/Application Support/SplashCraft/Commands` on a Mac,
/// `%APPDATA%\SplashCraft\Commands` on Windows.
#[cfg(not(target_arch = "wasm32"))]
pub fn commands_dir() -> Option<std::path::PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
    };
    if cfg!(target_os = "windows") {
        return env("APPDATA").map(|d| d.join("SplashCraft").join("Commands"));
    }
    if cfg!(target_os = "macos") {
        return env("HOME").map(|h| h.join("Library/Application Support/SplashCraft/Commands"));
    }
    env("XDG_CONFIG_HOME")
        .or_else(|| env("HOME").map(|h| h.join(".config")))
        .map(|c| c.join("splashcraft").join("Commands"))
}

/// Commands ▸ Manage Saved Commands, while open: the picked command, and the rename or
/// delete being confirmed.
#[derive(Debug, Default)]
pub(crate) struct ManageCommands {
    pub(crate) picked: Option<std::path::PathBuf>,
    /// The new name being typed.
    pub(crate) rename: Option<String>,
    /// Asking before deleting.
    pub(crate) delete: bool,
    pub(crate) error: Option<String>,
}

/// History ▸ Save As Command, while open: the name being typed, what is wrong with it, and
/// the question whether to replace the command already called that.
#[derive(Debug, Default)]
pub(crate) struct SaveCommand {
    pub(crate) name: String,
    pub(crate) error: Option<String>,
    pub(crate) replace: bool,
}

impl SaveCommand {
    /// OK: whether to save now. A name that won't do says why; one already in `dir` asks
    /// first.
    pub(crate) fn ok(&mut self, dir: &std::path::Path) -> bool {
        self.error = None;
        match command_file(dir, &self.name) {
            Err(e) => self.error = Some(e),
            Ok(p) if p.exists() && !self.replace => self.replace = true,
            Ok(_) => return true,
        }
        false
    }
}

/// The file command `name` is saved as in `dir`, if the name will do as a file name.
pub(crate) fn command_file(
    dir: &std::path::Path,
    name: &str,
) -> Result<std::path::PathBuf, String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return Err("Give the command a name (no slashes or colons).".into());
    }
    Ok(dir.join(format!("{name}.jsfl")))
}

/// Renames the saved command at `path` to `name` (in the same folder); returns its new
/// file. Another command already called `name` is not replaced.
pub(crate) fn rename_command(
    path: &std::path::Path,
    name: &str,
) -> Result<std::path::PathBuf, String> {
    let dir = path.parent().ok_or("The command has no folder.")?;
    let to = command_file(dir, name)?;
    if to == path {
        return Ok(to);
    }
    // A change of case only is the same file on case-insensitive file systems.
    let same = path.file_name().zip(to.file_name()).is_some_and(|(a, b)| {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    });
    if to.exists() && !same {
        return Err(format!(
            "There is already a command named \"{}\".",
            name.trim()
        ));
    }
    std::fs::rename(path, &to).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(to)
}

/// Saves `script` as command `name` in the Commands folder; returns its file.
pub(crate) fn save_command(name: &str, script: &str) -> Result<std::path::PathBuf, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = commands_dir().ok_or("No Commands folder on this system.")?;
        let path = command_file(&dir, name)?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        crate::write_file(&path, script).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (name, script);
        Err("Saving commands needs the desktop app; use Copy Steps.".into())
    }
}

/// The saved commands: (menu name, file), by name.
pub(crate) fn saved_commands() -> Vec<(String, std::path::PathBuf)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(dir) = commands_dir() else {
            return Vec::new();
        };
        let mut out: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("jsfl"))
                    })
                    .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by_key(|a| a.0.to_lowercase());
        out
    }
    #[cfg(target_arch = "wasm32")]
    {
        Vec::new()
    }
}

impl App {
    /// Runs a JSFL script (`name` for messages) on the open document: each call that edits
    /// it becomes a History step; its output (or error) shows in the status line.
    pub(crate) fn run_script(&mut self, name: &str, script: &str) {
        let stem = name.strip_suffix(".jsfl").unwrap_or(name).to_owned();
        // On the desktop the script runs on its own thread, so its dialogs can show.
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.job.is_some() {
                self.status = "A command is already running.".into();
                return;
            }
            // What is typed on the stage and in the Actions panel is in before it.
            if let Some(s) = &mut self.session {
                self.actions.commit(s);
                s.text_end();
            }
            self.wait_for_fonts();
            let (mut input, ids) = self.jsfl_input();
            input.script_uri = self
                .script_path
                .take()
                .map(|p| ide_jsfl::publishing::path_to_uri(&p.to_string_lossy()));
            let mut job = xmlui_ui::Job::start(stem, script.to_owned(), input);
            job.docs = ids;
            self.job = Some(job);
            self.status = "Running the command…".into();
        }
        #[cfg(target_arch = "wasm32")]
        self.run_script_now(&stem, script);
    }

    /// Runs `script`, History steps of before, as one step `label` of document `id`.
    pub(crate) fn run_steps(&mut self, id: u64, label: String, name: &str, script: &str) {
        // A command still running keeps its own steps.
        #[cfg(not(target_arch = "wasm32"))]
        let busy = self.job.is_some();
        #[cfg(target_arch = "wasm32")]
        let busy = false;
        if !busy {
            let again = (name == "Replay Steps").then(|| script.to_owned());
            self.replaying = Some((id, label, again));
        }
        self.run_script(name, script);
    }

    /// The script's outcome, as History steps and a status line.
    pub(crate) fn script_done(
        &mut self,
        stem: &str,
        result: Result<String, String>,
        cleared: bool,
    ) {
        self.replaying = None;
        let first = |t: &str| t.lines().last().unwrap_or("").to_owned();
        // Traces go to the Output panel, which opens (as in legacy 5.5); so do errors.
        self.status = match result {
            Ok(out) if out.trim().is_empty() => {
                self.output.take("", cleared);
                format!("Ran {stem}")
            }
            Ok(out) => {
                self.output.take(&out, cleared);
                self.bottom_tab = 1;
                format!("{stem}: {}", first(&out))
            }
            Err(e) => {
                eprintln!("{stem}: {e}");
                self.output.take("", cleared);
                self.output.script_error(stem, &e);
                self.bottom_tab = 1;
                format!("{stem}: {}", first(&e))
            }
        };
        self.stage.invalidate();
    }

    /// Whether a script runs, or its listeners (in the browser scripts run at once).
    pub(crate) fn script_running(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.job.is_some();
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// What the user does while listeners of `fl.addEventListener` run waits for them, so that
    /// a slow one loses no part of a drag or of what is typed. Their dialogs get it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn hold_input(&mut self, raw: &mut egui::RawInput) {
        let waits = (self.job.as_ref())
            .is_some_and(|j| j.event && j.current.is_none() && j.browse.is_none());
        if waits {
            self.held_input.append(&mut raw.events);
        } else if !self.held_input.is_empty() {
            let new = std::mem::replace(&mut raw.events, std::mem::take(&mut self.held_input));
            raw.events.extend(new);
        }
    }

    /// A running script: shows its dialog, and takes its outcome when it ends.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn job_frame(&mut self, ctx: &egui::Context) {
        if self.job.is_none() {
            return;
        }
        let dir = self.dialog_dir();
        let doc_dir = self
            .session
            .as_ref()
            .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf));
        let Some(job) = &mut self.job else { return };
        job.poll();
        if let Some(d) = &mut job.current
            && let Some(ev) = xmlui_ui::show(ctx, d)
            && let Some(d) = job.current.take()
        {
            d.answer(ev);
        }
        // fl.browseForFileURL / FolderURL: the file dialog until the user answers.
        if let Some((b, _)) = &job.browse {
            let dlg = self.script_browse.get_or_insert_with(|| OpenDialog {
                save: match b.kind {
                    ide_jsfl::files::BrowseKind::Save => Some("untitled".into()),
                    ide_jsfl::files::BrowseKind::SaveDocument
                    | ide_jsfl::files::BrowseKind::ExportMovie => Some(b.title.clone()),
                    _ => None,
                },
                browse: Some(b.clone()),
                // Save As starts in the document's own folder (legacy 5.5's started in the last one
                // browsed: jsfl-gaps E2).
                ..OpenDialog::at(match b.kind {
                    ide_jsfl::files::BrowseKind::SaveDocument
                    | ide_jsfl::files::BrowseKind::ExportMovie => {
                        doc_dir.clone().unwrap_or_else(|| dir.clone())
                    }
                    _ => dir.clone(),
                })
            });
            let answer = match dlg.show(ctx, &mut self.recents, doc_dir.as_deref()) {
                file_dialog::Outcome::Open => None,
                file_dialog::Outcome::Cancel => Some(None),
                file_dialog::Outcome::Chosen(p) => Some(Some(p.to_string_lossy().into_owned())),
            };
            if let Some(a) = answer
                && let Some((_, reply)) = job.browse.take()
            {
                self.script_browse = None;
                let _ = reply.send(a);
            }
        }
        // swfPanel.call / setFocus: answered by the open panels.
        let calls = std::mem::take(&mut job.swf_calls);
        let focus = std::mem::take(&mut job.swf_focus);
        for (path, function, args, reply) in calls {
            let (r, out) = self
                .swf_panels
                .call(&path, &function, &args, &mut self.session);
            if !out.is_empty() {
                self.output.take(&out, false);
            }
            let _ = reply.send(r);
        }
        for path in focus {
            if let Some(p) = self
                .swf_panels
                .open
                .iter()
                .find(|p| p.path.to_string_lossy() == path)
            {
                let pane = dock::Pane::Swf(p.file.clone());
                self.show_pane(ctx, pane);
            }
        }
        let Some(job) = &mut self.job else { return };
        // document.testMovie: played as Control ▸ Test Movie plays it.
        if let Some((name, swf, (w, h))) = job.test_movie.take() {
            if let Some(rs) = self.wgpu.clone() {
                let folder = self.session.as_ref().and_then(|s| {
                    Self::swf_folder(s.file.as_deref(), &ide_publish::Settings::of(&s.doc))
                });
                self.play_swf(ctx, &rs, &name, folder, &swf, Some(egui::vec2(w, h)));
            } else {
                self.status = "Test Movie needs the GPU renderer.".into();
            }
        }
        let Some(job) = &mut self.job else { return };
        if job.finished() {
            self.job_done();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }

    /// The script, or its listeners, ended: what they did, and while it has listeners it is
    /// kept for them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn job_done(&mut self) {
        let Some(mut job) = self.job.take() else {
            return;
        };
        let mut out = job.take();
        if job.event {
            // The Tools panel only when they changed it.
            let was = job.toolbar.take();
            out.toolbar = (out.toolbar).filter(|t| was != Some(format!("{t:?}")));
            if !out.given.is_empty() {
                job.synced = None;
            }
            let cleared = out.output_cleared;
            // Nothing is said of errors, as in legacy 5.5.
            if let Ok(text) = self.apply_script(out, &job.docs)
                && (cleared || !text.is_empty())
            {
                self.output.take(&text, cleared);
                if !text.is_empty() {
                    self.bottom_tab = 1;
                }
            }
            self.stage.invalidate();
        } else {
            let stem = job.name.clone();
            let cleared = out.output_cleared;
            let result = self.apply_script(out, &job.docs);
            self.script_done(&stem, result, cleared);
            // The other scripts' listeners hear of it.
            self.watch_events();
        }
        if ide_jsfl::events::listens(job.engine, None) {
            self.listening.push(job);
        }
        // What listeners did isn't told to any.
        self.seen = (!self.listening.is_empty()).then(|| self.seen_now());
    }

    /// What the listeners are told about, as it is now.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn seen_now(&self) -> jsfl_events::Seen {
        let id = |s: &Session| s.window.map_or(s.id, |(g, _)| g);
        let mut docs: Vec<(u64, bool)> = Vec::new();
        for s in (0..self.doc_count()).filter_map(|i| self.doc_at(i)) {
            if docs.iter().all(|d| d.0 != id(s)) {
                docs.push((id(s), s.file.is_some()));
            }
        }
        let place = self.session.as_ref().map(|s| jsfl_events::At {
            timeline: s.current().timeline.clone(),
            layer: s.selected_layer.unwrap_or(0),
            layers: (s.timeline().and_then(|t| t.layers.as_ref())).map_or(0, |l| l.iter().count()),
            frame: s.current().frame,
        });
        jsfl_events::Seen {
            docs,
            current: self.session.as_ref().map(id),
            place,
            pen: self.stage.pointer.map(|(p, _)| p),
        }
    }

    /// `fl.addEventListener`: what has happened since the last time, for the scripts with
    /// listeners.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn watch_events(&mut self) {
        if self.listening.is_empty() {
            self.seen = None;
            return;
        }
        let now = self.seen_now();
        if let Some(was) = &self.seen {
            for e in jsfl_events::between(was, &now) {
                for job in &mut self.listening {
                    // Told late (a dialog is open): once for several in a row.
                    if job.pending.last() != Some(&e)
                        && ide_jsfl::events::listens(job.engine, Some(e))
                    {
                        job.pending.push(e);
                    }
                }
            }
        }
        self.seen = Some(now);
    }

    /// The listeners called, one script's after the other's.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn tell_events(&mut self, ctx: &egui::Context) {
        self.watch_events();
        // Another script removed them.
        (self.listening).retain(|j| ide_jsfl::events::listens(j.engine, None));
        for _ in 0..self.listening.len() {
            if self.job.is_some() {
                return;
            }
            let Some(i) = self.listening.iter().position(|j| !j.pending.is_empty()) else {
                return;
            };
            let mut job = self.listening.remove(i);
            let docs: Vec<&Session> = (0..self.doc_count())
                .filter_map(|i| self.doc_at(i))
                .filter(|d| !d.stale)
                .collect();
            let have: Vec<(u64, u64)> = docs.iter().map(|d| (d.id, d.revision)).collect();
            let same = job.synced.as_ref() == Some(&have);
            job.docs = (docs.iter().map(|d| (window_group(d), d.revision))).collect();
            let mut fire = xmlui_ui::Fire {
                events: std::mem::take(&mut job.pending),
                documents: (!same).then(|| docs.iter().map(|d| d.jsfl_document()).collect()),
                start: self.session.as_ref().map(|s| ide_jsfl::edit::Start {
                    doc: docs.iter().position(|d| d.id == s.id),
                    uris: docs.iter().map(|d| d.jsfl_uri()).collect(),
                    ..s.jsfl_start()
                }),
                toolbar: match &self.session {
                    Some(s) => s.jsfl_toolbar(),
                    None => ide_jsfl::edit::Toolbar {
                        app: prefs::jsfl_app(),
                        ..Default::default()
                    },
                },
                pen: self.stage.pointer.map(|(p, _)| p),
            };
            self.jsfl_app_state(&mut fire.toolbar.app);
            job.toolbar = Some(format!("{:?}", fire.toolbar));
            job.synced = Some(have);
            job.tell(fire);
            let done = job.finished();
            self.job = Some(job);
            // What they did shows.
            ctx.request_repaint();
            if done {
                self.job_done();
            }
        }
    }

    /// Preferences a script changed (fl.contactSensitiveSelection, fl.packagePaths …): kept
    /// and saved.
    pub(crate) fn script_prefs(&mut self) {
        let (b, p) = (prefs::behavior(), prefs::paths());
        if b == self.prefs.behavior && p == self.prefs.paths {
            return;
        }
        self.prefs.behavior = b;
        self.prefs.paths = p;
        if self.persist
            && let Err(e) = self.prefs.save()
        {
            self.status = format!("Preferences not saved: {e}");
        }
    }

    /// Does what finished scripts asked: text onto the clipboard, a script opened, the Test
    /// Movie windows closed.
    pub(crate) fn script_requests(&mut self, ctx: &egui::Context) {
        for r in std::mem::take(&mut self.jsfl_requests) {
            match r {
                ide_jsfl::AppRequest::CopyText(t) => ctx.copy_text(t),
                ide_jsfl::AppRequest::ClosePlayers => self.test_movie = None,
                ide_jsfl::AppRequest::Quit(true) => self.request_quit(ctx),
                // Changes given up, and nothing asked (the manual; not tried in legacy 5.5).
                ide_jsfl::AppRequest::Quit(false) => {
                    self.save_prompt = None;
                    self.closing_all = None;
                    self.discard(ctx, Discard::Quit);
                }
                ide_jsfl::AppRequest::Playback(on) => {
                    let opts = self.play;
                    if let Some(s) = &mut self.session {
                        if on {
                            s.start_playing(opts);
                        } else {
                            s.playing = false;
                        }
                    }
                }
                ide_jsfl::AppRequest::OpenScript { uri, kind, class } => match uri {
                    #[cfg(not(target_arch = "wasm32"))]
                    Some(u) => {
                        let p = std::path::PathBuf::from(ide_jsfl::uri_to_path(&u));
                        self.open_script(ctx, &p);
                    }
                    #[cfg(target_arch = "wasm32")]
                    Some(_) => {}
                    None => {
                        let ty = match kind.to_ascii_uppercase().as_str() {
                            "AS3_CLASS" => "ActionScript 3.0 Class",
                            "AS3_INTERFACE" => "ActionScript 3.0 Interface",
                            "ASC" => "ActionScript Communication File",
                            "JSFL" => "JSFL File",
                            _ => "ActionScript File",
                        };
                        let name = class.unwrap_or_else(|| {
                            if ty.starts_with("ActionScript 3.0 ") {
                                "Untitled".into()
                            } else {
                                String::new()
                            }
                        });
                        self.new_script(ctx, ty, &name);
                    }
                },
            }
        }
    }

    /// Runs a script at once, on this thread (dialogs cancel).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn run_script_now(&mut self, stem: &str, script: &str) {
        self.wait_for_fonts();
        let (input, ids) = self.jsfl_input();
        let out = ide_jsfl::run_at(
            script,
            ide_jsfl::default_host(),
            input.fonts,
            input.documents,
            input.toolbar,
            input.start,
        );
        let cleared = out.output_cleared;
        let result = self.apply_script(out, &ids);
        self.script_done(stem, result, cleared);
    }

    /// What a script starts from: every open document in tab order (`fl.documents`), the
    /// active one current (`fl.getDocumentDOM()`, where the app is in it), each with its
    /// file; and their ids and revisions, to take the outcome back to them.
    pub(crate) fn jsfl_input(&self) -> (session::JsflInput, Vec<(u64, u64)>) {
        let Some(s) = &self.session else {
            let mut toolbar = ide_jsfl::edit::Toolbar {
                app: prefs::jsfl_app(),
                ..Default::default()
            };
            self.jsfl_app_state(&mut toolbar.app);
            let input = session::JsflInput {
                documents: Vec::new(),
                fonts: self.fonts.clone(),
                toolbar,
                start: None,
                script_uri: None,
            };
            return (input, Vec::new());
        };
        let mut input = s.jsfl_input();
        self.jsfl_app_state(&mut input.toolbar.app);
        // A document once, however many windows it has (the active one holds it).
        let docs: Vec<&Session> = (0..self.doc_count())
            .filter_map(|i| self.doc_at(i))
            .filter(|d| !d.stale)
            .collect();
        input.documents = docs.iter().map(|d| d.jsfl_document()).collect();
        if let Some(st) = &mut input.start {
            st.doc = docs.iter().position(|d| d.id == s.id);
            st.uris = docs.iter().map(|d| d.jsfl_uri()).collect();
        }
        let ids = docs.iter().map(|d| (window_group(d), d.revision));
        (input, ids.collect())
    }

    /// What a script's `fl` reads of the app besides the preferences: File ▸ Open Recent,
    /// File ▸ New's template categories, whether a Test Movie window is open.
    pub(crate) fn jsfl_app_state(&self, a: &mut ide_jsfl::edit::AppSettings) {
        a.view_defaults = self.prefs.view_defaults.clone();
        #[cfg(not(target_arch = "wasm32"))]
        {
            a.recent_files = self
                .recents
                .files
                .iter()
                .map(|p| ide_jsfl::publishing::path_to_uri(&p.to_string_lossy()))
                .collect();
            a.template_categories = new_document::with_starters(
                new_document::templates_dir()
                    .as_deref()
                    .map(new_document::scan)
                    .unwrap_or_default(),
            )
            .into_iter()
            .map(|c| c.name)
            .collect();
        }
        a.players_open = self.test_movie.is_some();
        a.script_assist = self.actions.assist;
    }

    /// A script's outcome: each document it was given (`ids`, by place) gets its changes, whichever
    /// tab is active and whichever of its windows holds it now; one it closed closes (unless
    /// changed since); ones it made or opened and left open become tabs, as in legacy 5.5.
    pub(crate) fn apply_script(
        &mut self,
        out: ide_jsfl::Outcome,
        ids: &[(u64, u64)],
    ) -> Result<String, String> {
        // The Actions panel's Script Assist as the script left it.
        if let Some(t) = &out.toolbar {
            self.actions.assist = t.app.script_assist;
        }
        // The Tools panel as the script left it (fill, stroke, tool and options).
        match (out.toolbar.clone(), self.session.as_mut()) {
            (Some(t), Some(s)) => s.take_jsfl_toolbar(t),
            (Some(t), None) => prefs::take_jsfl_app(&t.app),
            _ => {}
        }
        self.script_prefs();
        self.jsfl_requests.extend(out.requests.iter().cloned());
        let mut steps: Vec<Vec<ide_jsfl::ScriptStep>> = vec![Vec::new(); ids.len()];
        for st in out.steps {
            if let Some(v) = steps.get_mut(st.index) {
                v.push(st);
            }
        }
        let mut closed = Vec::new();
        for (i, (&(id, revision), st)) in ids.iter().zip(steps).enumerate() {
            let after = out.given.get(i).cloned();
            let Some(s) = self
                .session
                .iter_mut()
                .chain(self.others.iter_mut())
                .find(|s| !s.stale && window_group(s) == id)
            else {
                continue;
            };
            match after {
                Some(Some(d)) => {
                    let n = st.len();
                    s.apply_jsfl_document(Some(d), st, out.groups.get(i).cloned(), Some(revision))?;
                    if let Some(p) = out.places.get(i).cloned().flatten() {
                        s.take_jsfl_place(p, n > 0);
                    }
                    if let Some((_, label, again)) = self.replaying.as_ref().filter(|r| r.0 == s.id)
                        && n > 0
                    {
                        s.steps_as_one(n, label);
                        // Edit ▸ Repeat Replay Steps (legacy 5.5).
                        if let Some(t) = again {
                            let c = Command::ReplayScript(label.clone(), t.clone());
                            self.repeat = Some((s.id, s.history.position(), c));
                        }
                    }
                }
                Some(None) if !s.dirty => closed.push(id),
                // A listener that left the document as it was can have moved the playhead.
                None => {
                    if let Some(p) = out.places.get(i).cloned().flatten() {
                        s.take_jsfl_place(p, false);
                    }
                }
                _ => {}
            }
            // Saved by the script (fl.saveDocument, saveDocumentAs, document.save): its
            // file and name now, and saved if nothing changed it after.
            if let Some(Some((uri, clean))) = out.saved.get(i) {
                let path = std::path::PathBuf::from(ide_jsfl::uri_to_path(uri));
                if let Some(n) = path.file_name() {
                    s.name = n.to_string_lossy().into_owned();
                }
                #[cfg(not(target_arch = "wasm32"))]
                self.recents.add_file(&path);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    s.disk = session::disk_stamp(&path);
                }
                s.file = Some(path);
                s.lossy = None;
                if *clean {
                    s.dirty = false;
                }
            }
        }
        // Closed by the script.
        for id in closed {
            if let Some(i) = self.doc_index(|s| !s.stale && window_group(s) == id) {
                self.switch_document(i);
                // Its other windows go with it.
                while let Some(k) = self.others.iter().position(|o| window_group(o) == id) {
                    self.others.remove(k);
                    self.active_at -= usize::from(k < self.active_at);
                }
                let mut cur = self.session.take();
                if let Some(c) = &mut cur {
                    self.actions.leave(c);
                    self.clips = Some(c.take_clips());
                }
                if !self.others.is_empty() {
                    let k = self.active_at.min(self.others.len() - 1);
                    self.session = Some(self.others.remove(k));
                    self.active_at = k;
                    self.reclaim();
                } else {
                    self.active_at = 0;
                }
                self.document_changed();
            }
        }
        // Made or opened by the script: tabs of their own.
        #[cfg(not(target_arch = "wasm32"))]
        for (name, doc, uri) in out.opened {
            self.opening_file = uri.map(|u| std::path::PathBuf::from(ide_jsfl::uri_to_path(&u)));
            // Untitled: the app's next number (the script counts its own).
            let name = match self.opening_file.as_ref().and_then(|p| p.file_name()) {
                Some(n) => n.to_string_lossy().into_owned(),
                None => {
                    let _ = name;
                    self.untitled += 1;
                    format!("Untitled-{}.fla", self.untitled)
                }
            };
            self.set_document(name, doc);
        }
        self.stage.invalidate();
        match out.error {
            None => Ok(out.output),
            Some(e) => Err(format!("{}{e}", out.output)),
        }
    }

    /// Clear History's question (legacy 5.5's).
    pub(crate) fn clear_history_question(&mut self, ctx: &egui::Context) -> Option<Command> {
        if !self.clear_history {
            return None;
        }
        let yes = Self::yes_no(
            ctx,
            "clear-history",
            "Clearing the History removes all Undo steps to free up memory and disk space. \
             This command cannot be undone.\nDo you want to continue?",
        )?;
        self.clear_history = false;
        yes.then_some(Command::ClearHistory)
    }

    /// History ▸ Save As Command: the command's name.
    pub(crate) fn save_command_dialog(&mut self, ctx: &egui::Context) -> Option<Command> {
        let d = self.save_command.as_mut()?;
        let left_out = self.session.as_ref().map_or(0, |s| {
            let picked = self.history_sel.pick(s.history.done());
            picked.iter().filter(|s| s.jsfl.is_none()).count()
        });
        let mut open = true;
        let mut out = None;
        let mut close = false;
        egui::Window::new("Save As Command")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                if d.replace {
                    ui.label(format!(
                        "There is already a command named \"{}\".\nDo you want to replace it?",
                        d.name.trim()
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Replace").clicked() {
                            out = Some(Command::SaveSteps(d.name.clone()));
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            d.replace = false;
                        }
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label("Command name:");
                    ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(200.0));
                });
                if left_out > 0 {
                    ui.weak(format!(
                        "{left_out} of the selected steps (marked ×) can't be saved and will be \
                         left out."
                    ));
                }
                if let Some(e) = &d.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                ui.horizontal(|ui| {
                    if ui.button("OK").ok_clicked() {
                        #[cfg(not(target_arch = "wasm32"))]
                        let save = commands_dir().is_none_or(|dir| d.ok(&dir));
                        #[cfg(target_arch = "wasm32")]
                        let save = true;
                        if save {
                            out = Some(Command::SaveSteps(d.name.clone()));
                        }
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        close = true;
                    }
                });
            });
        if out.is_some() || close || !open {
            self.save_command = None;
        }
        out
    }

    pub(crate) fn manage_commands_dialog(&mut self, ctx: &egui::Context) {
        let Some(m) = self.manage_commands.as_mut() else {
            return;
        };
        let saved = saved_commands();
        if m.picked
            .as_ref()
            .is_some_and(|p| !saved.iter().any(|(_, q)| q == p))
        {
            m.picked = None;
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new("Manage Saved Commands")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(240.0, 180.0));
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                if saved.is_empty() {
                                    ui.weak("No saved commands.");
                                }
                                for (name, path) in &saved {
                                    let on = m.picked.as_ref() == Some(path);
                                    if ui.selectable_label(on, name).clicked() {
                                        m.picked = Some(path.clone());
                                        m.rename = None;
                                        m.delete = false;
                                        m.error = None;
                                    }
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        let any = m.picked.is_some();
                        if ui.add_enabled(any, egui::Button::new("Rename…")).clicked() {
                            m.rename = m
                                .picked
                                .as_ref()
                                .and_then(|p| p.file_stem())
                                .map(|n| n.to_string_lossy().into_owned());
                            m.delete = false;
                            m.error = None;
                        }
                        if ui.add_enabled(any, egui::Button::new("Delete")).clicked() {
                            m.delete = true;
                            m.rename = None;
                            m.error = None;
                        }
                        // The keys are for the new name or the question below, if open.
                        let r = ui.button("OK");
                        let keys = m.rename.is_none() && !m.delete;
                        if r.clicked() || (keys && r.only_clicked()) {
                            close = true;
                        }
                    });
                });
                let Some(picked) = m.picked.clone() else {
                    return;
                };
                let shown = picked
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(name) = &mut m.rename {
                    ui.separator();
                    let mut done = None;
                    ui.horizontal(|ui| {
                        ui.label("Command name:");
                        ui.add(egui::TextEdit::singleline(name).desired_width(180.0));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("OK").ok_clicked() {
                            done = Some(true);
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            done = Some(false);
                        }
                    });
                    match done {
                        Some(true) => match rename_command(&picked, name) {
                            Ok(p) => {
                                m.picked = Some(p);
                                m.rename = None;
                                m.error = None;
                            }
                            Err(e) => m.error = Some(e),
                        },
                        Some(false) => m.rename = None,
                        None => {}
                    }
                } else if m.delete {
                    ui.separator();
                    ui.label(format!("Delete the command \"{shown}\"?"));
                    ui.horizontal(|ui| {
                        if ui.button("Delete").ok_clicked() {
                            match std::fs::remove_file(&picked) {
                                Ok(()) => m.picked = None,
                                Err(e) => m.error = Some(format!("{}: {e}", picked.display())),
                            }
                            m.delete = false;
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            m.delete = false;
                        }
                    });
                }
                if let Some(e) = &m.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        if close || !open {
            self.manage_commands = None;
        }
    }
}

impl App {
    /// Compile to Assembly from the Actions panel: the script `source` of the open document,
    /// as published, in a new Scripts panel tab.
    pub(crate) fn script_assembly(&mut self, ctx: &egui::Context, source: &ide_publish::Source) {
        let Some(s) = &mut self.session else { return };
        self.actions.commit(s);
        let doc = s.doc.clone();
        let fla = s.file.clone();
        let name = assembly_name(&s.doc, source);
        let opts = self.publish_options(fla.as_deref());
        let r = ide_publish::assembly::script_assembly(doc, &opts, source);
        self.show_assembly(ctx, r, &name);
    }

    /// Compile to Assembly from the Scripts panel: the file at `path` (its text as edited),
    /// compiled with the open document's settings when it is of its kind.
    pub(crate) fn file_assembly(
        &mut self,
        ctx: &egui::Context,
        path: &std::path::Path,
        text: &str,
    ) {
        let doc = self.session.as_ref().map(|s| s.doc.clone());
        let fla = self.session.as_ref().and_then(|s| s.file.clone());
        let opts = self.publish_options(fla.as_deref());
        // An unsaved file: as if in the document's folder (or the Files panel's).
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            fla.as_deref()
                .and_then(std::path::Path::parent)
                .map_or_else(
                    || self.files.dir().to_path_buf(),
                    std::path::Path::to_path_buf,
                )
                .join(path)
        };
        let stem = path
            .file_stem()
            .map_or("Script".into(), |s| s.to_string_lossy().into_owned());
        let r = ide_publish::assembly::file_assembly(doc, &opts, &path.to_string_lossy(), text);
        self.show_assembly(ctx, r, &stem);
    }

    fn show_assembly(
        &mut self,
        ctx: &egui::Context,
        r: Result<ide_publish::assembly::Assembled, Vec<ide_publish::Message>>,
        stem: &str,
    ) {
        match r {
            Ok(a) => {
                self.scripts.add_assembly(
                    a.kind,
                    &format!("{stem}.{}", a.kind.extension()),
                    &a.text,
                );
                self.show_pane(ctx, dock::Pane::Panel(PANEL_TABS[SCRIPTS_TAB].0.into()));
                self.status = "Compiled to assembly: a new tab in the Scripts panel.".into();
            }
            Err(msgs) => {
                self.show_compiler_errors(&ide_publish::Published {
                    messages: msgs,
                    ..Default::default()
                });
                self.status =
                    "The script can't be compiled. The errors are listed in Compiler Errors panel."
                        .into();
                self.show_pane(ctx, dock::Pane::CompilerErrors);
            }
        }
    }
}

impl App {
    /// Test Assembly: `text` (`.avm1`/`.avm2`, the file `path` if saved, named `name`)
    /// assembled into the movie its `.movie` line names (a SWF file; the open document,
    /// published; or that with a script file in it), else into a new movie, and played.
    pub(crate) fn test_assembly(
        &mut self,
        ctx: &egui::Context,
        path: Option<&std::path::Path>,
        name: &str,
        kind: ide_asm::Kind,
        text: &str,
    ) {
        if let Some(swf) = self.assemble_listing(ctx, path, name, kind, text) {
            let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
            let folder = path
                .and_then(std::path::Path::parent)
                .map(std::path::Path::to_path_buf);
            self.open_swf = Some((format!("{stem}.swf"), swf, folder));
        }
    }

    /// Save SWF's movie, to `p`.
    pub(crate) fn save_assembled(&mut self, p: &std::path::Path) {
        let Some(swf) = self.scripts_swf.take() else {
            return;
        };
        self.status = match std::fs::write(p, &swf) {
            Ok(()) => format!("Saved {} ({} bytes)", p.display(), swf.len()),
            Err(e) => format!("{}: {e}", p.display()),
        };
    }

    /// The movie for Test Assembly and Save SWF; `None` when it can't be made (the status
    /// bar, and Compiler Errors for a document's, say why).
    pub(crate) fn assemble_listing(
        &mut self,
        ctx: &egui::Context,
        path: Option<&std::path::Path>,
        name: &str,
        kind: ide_asm::Kind,
        text: &str,
    ) -> Option<Vec<u8>> {
        let doc = self.session.as_ref().map(|s| s.doc.clone());
        let fla = self.session.as_ref().and_then(|s| s.file.clone());
        let base: Result<Option<Vec<u8>>, String> = match ide_asm::movie_of(text) {
            None => Ok(None),
            Some(ide_asm::Movie::Swf(p)) => {
                // Where it was, else beside the listing.
                let p = std::path::PathBuf::from(p);
                let near = (p.file_name())
                    .and_then(|n| path.and_then(std::path::Path::parent).map(|d| d.join(n)));
                let p = if p.is_file() {
                    Some(p)
                } else {
                    near.filter(|n| n.is_file())
                };
                match p {
                    Some(p) => std::fs::read(&p)
                        .map(Some)
                        .map_err(|e| format!("{}: {e}", p.display())),
                    None => Err(
                        "The movie this assembly came from (its .movie line) isn't there.".into(),
                    ),
                }
            }
            Some(ide_asm::Movie::Document { file }) => {
                let opts = self.publish_options(fla.as_deref());
                // The script file as edited here, else as saved.
                let file_text = file.as_ref().and_then(|f| {
                    let p = std::path::Path::new(f);
                    self.scripts.text_of(p).or_else(|| {
                        std::fs::read(p)
                            .ok()
                            .map(|b| String::from_utf8_lossy(&b).into_owned())
                    })
                });
                if file.is_none() && doc.is_none() {
                    Err("This assembly goes into the open document (.movie document): open it first.".into())
                } else if let (Some(f), None) = (&file, &file_text) {
                    Err(format!(
                        "{f}: the script file this assembly came from isn't there."
                    ))
                } else {
                    let r = ide_publish::assembly::movie_for(
                        doc,
                        &opts,
                        file.as_deref().zip(file_text.as_deref()),
                    );
                    match r {
                        Ok(m) => Ok(Some(m)),
                        Err(msgs) => {
                            self.show_compiler_errors(&ide_publish::Published {
                                messages: msgs,
                                ..Default::default()
                            });
                            self.show_pane(ctx, dock::Pane::CompilerErrors);
                            Err("The movie this assembly goes into has errors: see Compiler Errors.".into())
                        }
                    }
                }
            }
        };
        let swf = base.and_then(|b| {
            // `.include` reads beside the listing.
            let dir = path.and_then(std::path::Path::parent);
            ide_asm::macros::in_folder(dir, || ide_asm::assemble(kind, text, b.as_deref())).map_err(
                |e| {
                    if e.line > 0 {
                        format!("{name}, line {}: {}", e.line, e.message)
                    } else {
                        format!("{name}: {}", e.message)
                    }
                },
            )
        });
        match swf {
            Ok(swf) => Some(swf),
            Err(e) => {
                self.status = e;
                None
            }
        }
    }
}

/// A tab name for a document script's assembly: `Scene 1 frame 3`, `Symbol 2 frame 1`.
fn assembly_name(doc: &ide_model::Document, source: &ide_publish::Source) -> String {
    let (t, frame) = match source {
        ide_publish::Source::Frame {
            timeline, frame, ..
        } => (timeline, *frame),
        ide_publish::Source::Instance(p) => (&p.timeline, p.keyframe as u32),
        ide_publish::Source::File(f) => {
            return std::path::Path::new(f)
                .file_stem()
                .map_or("Script".into(), |s| s.to_string_lossy().into_owned());
        }
    };
    let name = match t {
        ide_model::TimelineRef::Scene(i) => doc
            .scenes()
            .nth(*i)
            .and_then(|t| t.name.clone())
            .unwrap_or_default(),
        ide_model::TimelineRef::Symbol(n) => n.rsplit('/').next().unwrap_or(n).to_owned(),
    };
    let what = if matches!(source, ide_publish::Source::Instance(_)) {
        "instance"
    } else {
        "frame"
    };
    format!("{name} {what} {}", frame + 1)
}
