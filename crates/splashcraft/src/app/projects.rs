//! The Project, Files and Scripts panels' work, Preferences, new documents and scripts.

use crate::*;

impl App {
    /// File ▸ New…'s dialog while open, and what it makes.
    pub(crate) fn new_document_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.new_doc else { return };
        let Some(out) = d.show(ctx, self.fonts.as_ref()) else {
            return;
        };
        self.new_doc = None;
        self.new_outcome(ctx, out);
    }

    /// What File ▸ New (or the Welcome Screen) makes.
    pub(crate) fn new_outcome(&mut self, ctx: &egui::Context, out: new_document::Outcome) {
        match out {
            new_document::Outcome::Cancel => {}
            new_document::Outcome::Create(n) => {
                self.untitled += 1;
                let name = format!("Untitled-{}.fla", self.untitled);
                let mut doc = ide_model::Document::new_document(&name, &n);
                if prefs::behavior().named_anchor {
                    ide_command::scene::anchor_scenes(&mut doc);
                }
                self.prefs.view_defaults.apply(&mut doc);
                self.set_document(name, doc);
            }
            new_document::Outcome::FromTemplate(path) => self.new_from_template(&path),
            new_document::Outcome::Unsupported("Project") => {
                self.show_pane(ctx, dock::Pane::Panel(PANEL_TABS[PROJECT_TAB].0.into()));
                self.project.new_project();
            }
            new_document::Outcome::Script(t, name) => self.new_script(ctx, t, &name),
            new_document::Outcome::Unsupported(t) => {
                self.status = format!("{t}: SplashCraft can't make this yet.");
            }
        }
    }

    /// File ▸ New's script types: a new file in the Scripts panel (`name`: the class or
    /// interface name typed).
    pub(crate) fn new_script(&mut self, ctx: &egui::Context, ty: &str, name: &str) {
        use ide_lsp::Language as L;
        let as2 = self.session.as_ref().is_some_and(|s| s.as2());
        let (lang, ext, text) = match ty {
            "ActionScript 3.0 Class" => {
                let config = spelling::config_dir();
                let template = project::template_text("", project::AS3_CLASS, config.as_deref());
                let class = project::NewClass {
                    qualified: name.to_owned(),
                    as2: false,
                    bound: false,
                    base_class: None,
                    full_linkage: false,
                    fill_ui: false,
                    instances: Vec::new(),
                };
                (L::As3, "as", project::class_source(&template, &class))
            }
            "ActionScript 3.0 Interface" => {
                let (pkg, short) = name.rsplit_once('.').unwrap_or(("", name));
                let pkg = if pkg.is_empty() {
                    String::new()
                } else {
                    format!("{pkg} ")
                };
                (
                    L::As3,
                    "as",
                    format!(
                        "package {pkg}{{\n\t\n\tpublic interface {short} {{\n\t\t\n\t}}\n\t\n}}\n"
                    ),
                )
            }
            "ActionScript Communication File" => (L::Asc, "asc", String::new()),
            "JSFL File" => (L::Jsfl, "jsfl", String::new()),
            _ if as2 => (L::As2, "as", String::new()),
            _ => (L::As3, "as", String::new()),
        };
        let file_name = (!name.is_empty())
            .then(|| format!("{}.{ext}", name.rsplit('.').next().unwrap_or(name)));
        self.scripts
            .new_file(lang, file_name.as_deref(), ext, &text);
        self.show_pane(ctx, dock::Pane::Panel(PANEL_TABS[SCRIPTS_TAB].0.into()));
    }

    /// The Files and Scripts panels' dialogs and file dialog, then what they asked for.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn files_scripts_frame(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.open_script_later.take() {
            self.open_script(ctx, &p);
        }
        if let Some((p, at)) = self.stage.file_drop.take() {
            self.drop_file(ctx, &p, at);
        }
        let acts = self.files.dialogs(ctx);
        self.files_acts.extend(acts);
        let acts = self.scripts.dialogs(ctx);
        self.scripts_acts.extend(acts);
        if let Some((dlg, _)) = &mut self.scripts_browse {
            match dlg.show(ctx, &mut self.recents, None) {
                file_dialog::Outcome::Open => {}
                file_dialog::Outcome::Cancel => {
                    self.scripts_browse = None;
                    self.scripts_swf = None;
                    self.scripts.browse_cancelled();
                }
                file_dialog::Outcome::Chosen(p) => {
                    if let Some((_, what)) = self.scripts_browse.take() {
                        if matches!(what, scripts_panel::BrowseFor::SaveSwf(_)) {
                            self.save_assembled(&p);
                        } else {
                            self.scripts.browsed(&what, &p);
                        }
                    }
                }
            }
        }
        for act in std::mem::take(&mut self.files_acts) {
            match act {
                files_panel::Act::Open(p) => self.open_file(ctx, &p),
                files_panel::Act::Import(p, to_stage) => match std::fs::read(&p) {
                    Ok(b) => self.import_path(&p, &b, to_stage),
                    Err(e) => self.status = format!("{}: {e}", p.display()),
                },
                files_panel::Act::OpenExternalLibrary(p) => self.open_external(&p),
                files_panel::Act::SwfContents(p) => {
                    self.status = self.swf_contents.load(&p);
                    self.show_pane(ctx, dock::Pane::Panel(PANEL_TABS[SWF_TAB].0.into()));
                }
                files_panel::Act::OpenWithSystem(p) | files_panel::Act::Reveal(p) => {
                    if let Err(e) = open_with_system(&p) {
                        self.status = format!("{}: {e}", p.display());
                    }
                }
            }
        }
        // SWF Contents: its Open SWF… and Export… dialogs.
        if let Some((dlg, _)) = &mut self.swf_browse {
            match dlg.show(ctx, &mut self.recents, None) {
                file_dialog::Outcome::Open => {}
                file_dialog::Outcome::Cancel => self.swf_browse = None,
                file_dialog::Outcome::Chosen(p) => {
                    if let Some((_, rows)) = self.swf_browse.take() {
                        self.status = match rows {
                            None => self.swf_contents.load(&p),
                            Some(rows) => self.swf_contents.export(&p, &rows),
                        };
                    }
                }
            }
        }
        for act in std::mem::take(&mut self.swf_acts) {
            use ide_jsfl::files::{Browse, BrowseKind};
            let near = self.swf_contents.path().and_then(std::path::Path::parent);
            let dir = near.map_or_else(|| self.files.dir().to_path_buf(), |d| d.to_path_buf());
            let (kind, title, rows) = match act {
                swf_contents::Act::Open => (BrowseKind::Open, "Open SWF", None),
                swf_contents::Act::Export(rows) => {
                    (BrowseKind::Folder, "Export to a folder", Some(rows))
                }
            };
            let dlg = OpenDialog {
                browse: Some(Browse {
                    kind,
                    title: title.into(),
                }),
                ..OpenDialog::at(dir)
            };
            self.swf_browse = Some((dlg, rows));
        }
        for act in std::mem::take(&mut self.scripts_acts) {
            match act {
                scripts_panel::Act::Status(t) => self.status = t,
                scripts_panel::Act::RunJsfl(name, text, path) => {
                    if path.is_some() {
                        self.script_path = path;
                    }
                    self.run_script(&name, &text);
                }
                scripts_panel::Act::TestMovie => self.run_command(ctx, Command::TestMovie),
                scripts_panel::Act::Help => self.help.open_at(Some("scripts-panel")),
                scripts_panel::Act::Assembly(path, text) => self.file_assembly(ctx, &path, &text),
                scripts_panel::Act::TestAssembly(path, name, kind, text) => {
                    self.test_assembly(ctx, path.as_deref(), &name, kind, &text);
                }
                scripts_panel::Act::SaveSwf(path, name, kind, text) => {
                    if let Some(swf) =
                        self.assemble_listing(ctx, path.as_deref(), &name, kind, &text)
                    {
                        use ide_jsfl::files::{Browse, BrowseKind};
                        let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
                        let dir = (path.as_deref().and_then(std::path::Path::parent)).map_or_else(
                            || self.files.dir().to_path_buf(),
                            std::path::Path::to_path_buf,
                        );
                        let file = format!("{stem}.swf");
                        let dlg = OpenDialog {
                            browse: Some(Browse {
                                kind: BrowseKind::Save,
                                title: "Save SWF".into(),
                            }),
                            save: Some(file.clone()),
                            ..OpenDialog::at(dir)
                        };
                        self.scripts_swf = Some(swf);
                        self.scripts_browse = Some((dlg, scripts_panel::BrowseFor::SaveSwf(file)));
                    }
                }
                scripts_panel::Act::Quit => {
                    self.scripts_quit_ok = true;
                    self.request_quit(ctx);
                }
                scripts_panel::Act::Browse(what) => {
                    use ide_jsfl::files::{Browse, BrowseKind};
                    // Where the Files panel is.
                    let dir = self.files.dir().to_path_buf();
                    let dlg = match &what {
                        scripts_panel::BrowseFor::Open => OpenDialog {
                            browse: Some(Browse {
                                kind: BrowseKind::Open,
                                title: "Open Script".into(),
                            }),
                            ..OpenDialog::at(dir)
                        },
                        scripts_panel::BrowseFor::SaveAs(_, name) => OpenDialog {
                            browse: Some(Browse {
                                kind: BrowseKind::Save,
                                title: "Save Script As".into(),
                            }),
                            save: Some(name.clone()),
                            ..OpenDialog::at(dir)
                        },
                        scripts_panel::BrowseFor::SaveSwf(name) => OpenDialog {
                            browse: Some(Browse {
                                kind: BrowseKind::Save,
                                title: "Save SWF".into(),
                            }),
                            save: Some(name.clone()),
                            ..OpenDialog::at(dir)
                        },
                        scripts_panel::BrowseFor::Import(_) => OpenDialog {
                            browse: Some(Browse {
                                kind: BrowseKind::Open,
                                title: "Import Script".into(),
                            }),
                            ..OpenDialog::at(dir)
                        },
                    };
                    self.scripts_browse = Some((dlg, what));
                }
            }
        }
    }

    /// Starts, restarts or stops the language server as the preferences say.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn apply_lsp(&mut self) {
        let want = self.prefs.lsp.then_some(self.prefs.lsp_port);
        if self.lsp.as_ref().map(ide_lsp::server::Server::port) == want {
            return;
        }
        self.lsp = None;
        self.lsp_error = None;
        if let Some(port) = want {
            match ide_lsp::server::Server::start(port) {
                Ok(s) => self.lsp = Some(s),
                Err(e) => self.lsp_error = Some(format!("Could not listen on port {port}: {e}")),
            }
        }
    }

    /// The language server's state, for Preferences.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn lsp_status(&self) -> String {
        match (&self.lsp, &self.lsp_error) {
            (Some(s), _) => format!(
                "Running on 127.0.0.1:{} ({} client(s) connected).",
                s.port(),
                s.clients()
            ),
            (None, Some(e)) => e.clone(),
            (None, None) => "Not running.".into(),
        }
    }

    /// Edit ▸ Preferences… and its program file dialog.
    pub(crate) fn prefs_frame(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        let status = self.lsp_status();
        #[cfg(target_arch = "wasm32")]
        let status = String::new();
        let documents_open = self.session.is_some() || !self.others.is_empty();
        if let Some(d) = &mut self.prefs_dialog {
            d.documents_open = documents_open;
            let shown = d.show(ctx, &status);
            // The theme previews as it is picked; Cancel puts the saved one back.
            if d.theme() != theme::current() {
                theme::set(ctx, d.theme());
            }
            match shown {
                None => {}
                Some(None) => {
                    self.prefs_dialog = None;
                    theme::set(ctx, self.prefs.ui_theme);
                }
                Some(Some(prefs::PrefsAct::Apply(p))) => {
                    self.prefs_dialog = None;
                    // The paths as the ActionScript Settings dialogs left them.
                    self.prefs = *p;
                    prefs::set_paths(self.prefs.paths.clone());
                    theme::set(ctx, self.prefs.ui_theme);
                    apply_behavior(ctx, self.prefs.behavior);
                    // The Undo mode switched: every document's History forgotten.
                    for s in self.session.iter_mut().chain(self.others.iter_mut()) {
                        s.object_undo = self.prefs.behavior.object_undo;
                        s.sync_history();
                    }
                    prefs::set_text(&self.prefs.text);
                    theme::set_code_face(ctx, self.fonts.as_deref(), &self.prefs.code_font);
                    if self.persist
                        && let Err(e) = self.prefs.save()
                    {
                        self.status = format!("Preferences not saved: {e}");
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    self.apply_lsp();
                }
                #[cfg(target_arch = "wasm32")]
                Some(Some(prefs::PrefsAct::Browse(_) | prefs::PrefsAct::BrowsePath(..))) => {
                    self.status = "Files and folders need the desktop app.".into();
                }
                #[cfg(not(target_arch = "wasm32"))]
                Some(Some(prefs::PrefsAct::Browse(e))) => {
                    use ide_jsfl::files::{Browse, BrowseKind};
                    let dir = if cfg!(target_os = "macos") {
                        std::path::PathBuf::from("/Applications")
                    } else if cfg!(windows) {
                        std::path::PathBuf::from("C:\\Program Files")
                    } else {
                        std::path::PathBuf::from("/usr/bin")
                    };
                    self.prefs_browse = Some((
                        OpenDialog {
                            browse: Some(Browse {
                                kind: BrowseKind::Open,
                                title: "Choose a Program".into(),
                            }),
                            ..OpenDialog::at(dir)
                        },
                        PrefsPick::Program(e),
                    ));
                }
                #[cfg(not(target_arch = "wasm32"))]
                Some(Some(prefs::PrefsAct::BrowsePath(f, pick))) => {
                    let dir = self
                        .session
                        .as_ref()
                        .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf))
                        .filter(|d| !d.as_os_str().is_empty())
                        .or_else(|| std::env::current_dir().ok())
                        .unwrap_or_default();
                    self.prefs_browse = Some((
                        OpenDialog {
                            as_path: Some(pick),
                            ..OpenDialog::at(dir)
                        },
                        PrefsPick::Path(f, pick),
                    ));
                }
            }
        }
        if let Some((dlg, e)) = &mut self.prefs_browse {
            let e = *e;
            match dlg.show(ctx, &mut self.recents, None) {
                file_dialog::Outcome::Open => {}
                file_dialog::Outcome::Cancel => self.prefs_browse = None,
                file_dialog::Outcome::Chosen(p) => {
                    self.prefs_browse = None;
                    if let Some(d) = &mut self.prefs_dialog {
                        match e {
                            PrefsPick::Program(e) => d.browsed(e, &p),
                            PrefsPick::Path(f, pick) => d.picked(f, pick, &p),
                        }
                    }
                }
            }
        }
    }

    /// The Project panel's dialogs and file dialog, then what it asked for this frame.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn project_frame(&mut self, ctx: &egui::Context) {
        let acts = self.project.dialogs(ctx, self.session.is_some());
        self.project_acts.extend(acts);
        if let Some((dlg, what)) = &mut self.project_browse {
            let what = *what;
            match dlg.show(ctx, &mut self.recents, None) {
                file_dialog::Outcome::Open => {}
                file_dialog::Outcome::Cancel => self.project_browse = None,
                file_dialog::Outcome::Chosen(p) => {
                    self.project_browse = None;
                    self.project.browsed(what, &p);
                }
            }
        }
        for act in std::mem::take(&mut self.project_acts) {
            self.project_act(ctx, act);
        }
        self.project_export_done(ctx);
    }

    /// Export SWF is over (written or cancelled): the document opened for it closes, unless it
    /// was changed.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn project_export_done(&mut self, ctx: &egui::Context) {
        if self.open.is_some() || self.export_pending.is_some() {
            return;
        }
        let Some((id, before)) = self.project_export.take() else {
            return;
        };
        let Some(i) = self.doc_index(|s| s.id == id && !s.dirty) else {
            return;
        };
        self.switch_document(i);
        self.discard(ctx, Discard::Close);
        if let Some(i) = before.and_then(|b| self.doc_index(|s| s.id == b)) {
            self.switch_document(i);
        }
    }

    /// Carries out a Project panel request.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn project_act(&mut self, ctx: &egui::Context, act: project_panel::Act) {
        use project_panel::Act;
        if matches!(act, Act::PublishProject(_) | Act::ExportSwf(_)) {
            self.wait_for_fonts();
        }
        let is_fla = |p: &std::path::Path| {
            p.is_dir() || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla"))
        };
        match act {
            Act::Open(p) if is_fla(&p) => self.open_path(&p),
            Act::Open(p) => self.open_file(ctx, &p),
            Act::TestMovie(p) | Act::TestProject(p) => {
                self.open_path(&p);
                if self.session_file_is(&p) {
                    self.test_movie(ctx);
                }
            }
            Act::PublishMovie(p) => match self.document_for(&p) {
                Ok(doc) => {
                    let (status, errors) = self.publish_document(ctx, &doc, &p);
                    self.status = status;
                    if errors > 0 {
                        self.project.error(
                            "Error Publishing FLA File",
                            "There was an error while attempting to publish your FLA file.",
                        );
                    }
                }
                Err(e) => self.status = e,
            },
            Act::ExportSwf(p) => {
                let before = self.session.as_ref().map(|s| s.id);
                let n = self.doc_count();
                self.open_path(&p);
                if self.session_file_is(&p) {
                    if self.doc_count() > n {
                        self.project_export = self.session.as_ref().map(|s| (s.id, before));
                    }
                    // The SWF, whatever Export Movie wrote last.
                    self.export_format[1] = 0;
                    self.run(ctx, Command::Export(export_ui::Kind::Movie));
                }
            }
            Act::PublishProject(list) => {
                let mut done = Vec::new();
                // What is missing is told at the end, the others published (legacy 5.5's
                // `compileList`).
                let (list, missing): (Vec<_>, Vec<_>) = list.into_iter().partition(|p| p.exists());
                let mut missing: Vec<String> =
                    missing.iter().map(|p| p.display().to_string()).collect();
                for p in &list {
                    match self.document_for(p) {
                        Ok(doc) => {
                            let (status, errors) = self.publish_document(ctx, &doc, p);
                            if errors > 0 {
                                self.status = status;
                                self.project.error(
                                    "Error Publishing Project",
                                    "There was an error while publishing the project. Please see \
                                     the Compiler Errors panel for more information.",
                                );
                                return;
                            }
                            done.push(status);
                        }
                        Err(e) => missing.push(format!("{} ({e})", p.display())),
                    }
                }
                self.status = done.join(" ");
                if !missing.is_empty() {
                    self.project.error(
                        "Warning",
                        &format!(
                            "The following files could not be found: {}",
                            missing.join(", ")
                        ),
                    );
                }
            }
            Act::CreateProject(np) => self.create_project(&np),
            Act::CreateFla {
                path,
                as2,
                open,
                overwrite,
            } => {
                let player = project_default_player();
                let script = if as2 { 2 } else { 3 };
                if let Err(e) = self.create_fla(&path, player, script, open, overwrite) {
                    self.project.error("Error creating file.", &e);
                }
            }
            Act::CreateClass(req) => {
                if let Err(e) = self.create_class(ctx, &req) {
                    self.project.error("Create Class Error", &e);
                }
                self.project.refresh();
            }
            Act::QuickProject => {
                let file = self.session.as_ref().map(|s| s.file.clone());
                match file {
                    None => self.project.error("Warning", "No active fla file."),
                    Some(f) => self.project.quick_project(f.as_deref()),
                }
            }
            Act::Browse(what, b, dir) => {
                let dir = if dir.is_dir() { dir } else { self.dialog_dir() };
                self.project_browse = Some((
                    OpenDialog {
                        browse: Some(b),
                        ..OpenDialog::at(dir)
                    },
                    what,
                ));
            }
            Act::Reveal(dir) => {
                if let Err(e) = open_with_system(&dir) {
                    self.status = format!("{}: {e}", dir.display());
                }
            }
            Act::Help => self.help.open_at(Some("project-panel")),
        }
    }

    /// Whether the current document is saved as `p`.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn session_file_is(&self, p: &std::path::Path) -> bool {
        let canon = |q: &std::path::Path| std::fs::canonicalize(q).unwrap_or_else(|_| q.into());
        self.session
            .as_ref()
            .and_then(|s| s.file.as_deref())
            .is_some_and(|f| canon(f) == canon(p))
    }

    /// The document saved as `p`: the open one if it is open (with its unsaved changes, as
    /// publishing an open document does), else read from the file.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn document_for(
        &self,
        p: &std::path::Path,
    ) -> Result<std::sync::Arc<ide_model::Document>, String> {
        let canon = |q: &std::path::Path| std::fs::canonicalize(q).unwrap_or_else(|_| q.into());
        let open = (0..self.doc_count())
            .filter_map(|i| self.doc_at(i))
            .filter(|s| !s.stale)
            .find(|s| s.file.as_deref().is_some_and(|f| canon(f) == canon(p)));
        if let Some(s) = open {
            return Ok(s.doc.clone());
        }
        session::load_path(p).map(std::sync::Arc::new)
    }

    /// A new FLA saved as `path` (legacy 5.5's Project panel makes them through
    /// `fl.createDocument`, so it is an Untitled-N document saved under the name), with Player
    /// `player` (index into `PLAYERS`) and ActionScript `script`; left open when `open`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn create_fla(
        &mut self,
        path: &std::path::Path,
        player: usize,
        script: u8,
        open: bool,
        overwrite: bool,
    ) -> Result<(), String> {
        use ide_command::publish_settings as ps;
        if path.exists() && !overwrite {
            return Err(format!("{} exists already.", path.display()));
        }
        let canon = |q: &std::path::Path| std::fs::canonicalize(q).unwrap_or_else(|_| q.into());
        let is_open = |s: &Session| s.file.as_deref().is_some_and(|f| canon(f) == canon(path));
        if self.doc_index(is_open).is_some() {
            return Err(format!("{} is open. Close it first.", path.display()));
        }
        self.untitled += 1;
        let name = format!("Untitled-{}.fla", self.untitled);
        let mut doc = ide_model::Document::new_document(
            &name,
            &ide_model::document::NewDocument::of(ide_model::document::DocKind::ActionScript3),
        );
        if prefs::behavior().named_anchor {
            ide_command::scene::anchor_scenes(&mut doc);
        }
        let stem = format!("Untitled-{}", self.untitled);
        let mut x = doc
            .publish_settings
            .clone()
            .unwrap_or_else(|| ps::new_document(&stem));
        ps::set_player(&mut x, player);
        ps::set(&mut x, ps::SWF, "ActionScriptVersion", &script.to_string());
        doc.publish_settings = Some(x);
        if open {
            self.set_document(name, doc);
            self.save_to(path, true);
            if !self.session_file_is(path) {
                return Err(self.status.clone());
            }
        } else {
            let mut s = Session::new(name, doc, None);
            s.update_xmp(path, &xmp_now());
            let file_stem = path
                .file_stem()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            crate::write_file(path, s.fla_bytes_as(&file_stem))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        self.project.touched(path);
        self.project.refresh();
        Ok(())
    }

    /// Create New Project: the project's files, its default document (opened) and the
    /// shared-assets document, then the project is current.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn create_project(&mut self, np: &project_panel::NewProject) {
        let id = project::new_id();
        let doc_name = np.default_doc.as_ref().map(|(f, _, _)| f.clone());
        if let Err(e) =
            project::write_project_files(&np.root, &np.name, &id, np.as2, doc_name.as_deref())
        {
            self.project.error("Error", &e);
            return;
        }
        if let Some((file, player, script)) = &np.default_doc {
            let main = np.root.join(file);
            if !main.exists()
                && let Err(e) = self.create_fla(&main, *player, *script, true, false)
            {
                self.project.error("Error creating file.", &e);
            }
            let shared = np.root.join(project::SHARED_ASSETS);
            if !shared.exists()
                && let Err(e) = self.create_fla(&shared, *player, *script, false, false)
            {
                self.project.error("Error creating file.", &e);
            }
        }
        self.project.project_created(np, &id);
    }

    /// Create Class: binds the library symbol when asked (a new movie clip in the class's
    /// package folder, or the selected one), then writes the class from its template.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn create_class(
        &mut self,
        ctx: &egui::Context,
        req: &project_panel::ClassRequest,
    ) -> Result<(), String> {
        use ide_command::library as lib;
        let mut class = req.class.clone();
        if class.bound {
            let Some(s) = &mut self.session else {
                return Err("No active fla file.".into());
            };
            let (pkg, leaf) = class.parts();
            let folder = pkg.replace('.', "/");
            let item = if req.use_selected {
                let Some(sel) = s.selected_item.clone() else {
                    return Err("You must select a symbol in the FLA's library.".into());
                };
                let Some(sym) = lib::symbol_item(&s.doc, &sel) else {
                    return Err("Selected Item is not a movie clip.".into());
                };
                if sym.symbol_type() != "movie clip" {
                    return Err("Selected Item is not a movie clip.".into());
                }
                class.base_class = sym.linkage_base_class.clone();
                if class.fill_ui {
                    class.instances = named_instances(&s.doc, sym);
                }
                let item_leaf = sel.rsplit('/').next().unwrap_or(&sel).to_owned();
                let target = if folder.is_empty() {
                    item_leaf.clone()
                } else {
                    format!("{folder}/{item_leaf}")
                };
                if target != sel && lib::symbol_item(&s.doc, &target).is_some() {
                    return Err("Item already exists in that path.".into());
                }
                if !folder.is_empty() {
                    ensure_library_folder(s, &folder)?;
                    if target != sel {
                        let c = lib::move_to_folder(&s.doc, &folder, &sel)
                            .map_err(|e| e.to_string())?;
                        s.edit("Move to Folder", c)?;
                    }
                }
                target
            } else {
                if !folder.is_empty() {
                    ensure_library_folder(s, &folder)?;
                }
                let path = if folder.is_empty() {
                    leaf.clone()
                } else {
                    format!("{folder}/{leaf}")
                };
                let (c, name) = lib::new_symbol(
                    &s.doc,
                    Some(&path),
                    ide_command::symbol::Kind::MovieClip,
                    session::now(),
                )
                .map_err(|_| "Failed to create new library item.".to_owned())?;
                s.edit("New Symbol", c)?;
                name
            };
            let linkage = lib::Linkage {
                export_for_as: true,
                export_in_first_frame: true,
                class_name: class.class_name(),
                base_class: class.base_class.clone(),
            };
            let c = lib::set_properties(&s.doc, &item, None, Some(&linkage), session::now())
                .map_err(|e| e.to_string())?;
            s.edit("Linkage", c)?;
            s.selected_item = Some(item);
        }
        if req.file.exists() {
            return Err("Please enter a unique class name.".into());
        }
        if let Some(d) = req.file.parent() {
            std::fs::create_dir_all(d).map_err(|_| "Could not create folder".to_owned())?;
        }
        let text = project::class_source(&req.template, &class);
        crate::write_file(&req.file, text).map_err(|e| format!("{}: {e}", req.file.display()))?;
        self.project.touched(&req.file);
        if req.open {
            self.open_file(ctx, &req.file);
        }
        Ok(())
    }

    /// New from Template: the template's content as a new untitled document that names its template
    /// (`templateFilename`), as legacy 5.5 makes it.
    pub(crate) fn new_from_template(&mut self, path: &std::path::Path) {
        match new_document::load_template(path) {
            Ok(mut doc) => {
                self.untitled += 1;
                let stem = format!("Untitled-{}", self.untitled);
                doc.dom.template_filename = Some(path.to_string_lossy().into_owned());
                doc.other.rename_marker(&stem);
                self.opening_file = None;
                self.set_document(format!("{stem}.fla"), doc);
            }
            Err(e) => self.status = format!("{}: {e}", path.display()),
        }
    }
}
