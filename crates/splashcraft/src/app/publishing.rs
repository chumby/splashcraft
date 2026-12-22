//! Publish, Export, Publish Preview and Test Movie.

use crate::*;

/// The Player a Project panel FLA gets (`PLAYERS` index): legacy 5.5's newest desktop one, as new
/// documents have.
pub(crate) fn project_default_player() -> usize {
    ide_command::publish_settings::PLAYERS
        .iter()
        .position(|p| p.external == "FlashPlayer10.2")
        .unwrap_or(0)
}

/// A symbol's named instances (`name`, class) in timeline order, each name once, for Create Class's
/// Declare stage instances (as legacy 5.5's UI auto-fill finds them).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn named_instances(
    doc: &ide_model::Document,
    sym: &ide_model::SymbolItem,
) -> Vec<(String, String)> {
    use ide_model::PageElement as E;
    let mut out: Vec<(String, String)> = Vec::new();
    let Some(t) = sym.timeline() else { return out };
    for layer in t.layers.iter().flat_map(|l| l.iter()) {
        for frame in layer.frames.iter().flat_map(|f| f.iter()) {
            for e in frame.elements.iter().flat_map(|l| l.iter()) {
                let (name, class) = match e {
                    E::Text(t) => (t.name.clone(), "flash.text.TextField".to_owned()),
                    E::Video(v) => (v.name.clone(), "flash.media.Video".to_owned()),
                    E::SymbolInstance(i) => {
                        let item = i
                            .library_item_name
                            .as_deref()
                            .and_then(|n| ide_command::library::symbol_item(doc, n));
                        let class = match item {
                            Some(it) => it
                                .linkage_class_name
                                .clone()
                                .filter(|c| !c.is_empty())
                                .unwrap_or_else(|| match it.symbol_type() {
                                    "button" => "flash.display.SimpleButton".into(),
                                    "graphic" => String::new(),
                                    _ => "flash.display.MovieClip".into(),
                                }),
                            None => String::new(),
                        };
                        (i.name.clone(), class)
                    }
                    _ => (None, String::new()),
                };
                if let Some(n) = name.filter(|n| !n.is_empty())
                    && !out.iter().any(|(m, _)| *m == n)
                {
                    out.push((n, class));
                }
            }
        }
    }
    out
}

/// A compiled clip instance's live preview: its movie (`ide_publish::component_preview`)
/// played offscreen for a few frames (v2 components draw on their first frames).
pub(crate) fn make_preview(
    doc: &ide_model::Document,
    inst: &ide_model::element::SymbolInstance,
    opts: &ide_publish::Options,
) -> Option<ide_render::Preview> {
    #[cfg(not(target_family = "wasm"))]
    {
        let m = inst
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
        // An ActionScript 3.0 component: its own live preview SWF (FLVPlayback's grey box with its
        // version and play button, as legacy 5.5's stage shows it), played at the instance's size
        // (scaled, not turned).
        if let Some((swf, (l, t, r, b))) = as3_live_preview(doc, inst) {
            let (sx, sy) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
            let (w, h) = (
                ((r - l) * sx).round().max(1.0) as u32,
                ((b - t) * sy).round().max(1.0) as u32,
            );
            let px = ide_player::offscreen::render_movie(&swf, w, h, 3).ok()?;
            let argb: Vec<u32> = px
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| {
                    u32::from(c[3]) << 24
                        | u32::from(c[0]) << 16
                        | u32::from(c[1]) << 8
                        | u32::from(c[2])
                })
                .collect();
            let bitmap =
                ide_render::bitmaps::Bitmap::argb(px.width as i32, px.height as i32, &argb)?;
            return Some(ide_render::Preview {
                bitmap: std::sync::Arc::new(bitmap),
                offset: (l * sx, t * sy),
            });
        }
        let p = ide_publish::component_preview(doc, inst, opts)?;
        let px = ide_player::offscreen::render_movie(&p.swf, p.size.0, p.size.1, 3).ok()?;
        // Nothing drawn (an empty UILoader or DataGrid): the stage shows the component's
        // symbol instead.
        if inst.is_component() && px.rgba.as_chunks::<4>().0.iter().all(|c| c[3] == 0) {
            return None;
        }
        let argb: Vec<u32> = px
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| {
                u32::from(c[3]) << 24
                    | u32::from(c[0]) << 16
                    | u32::from(c[1]) << 8
                    | u32::from(c[2])
            })
            .collect();
        let bitmap = ide_render::bitmaps::Bitmap::argb(px.width as i32, px.height as i32, &argb)?;
        Some(ide_render::Preview {
            bitmap: std::sync::Arc::new(bitmap),
            offset: (p.origin.0 - m[4], p.origin.1 - m[5]),
        })
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = (doc, inst, opts);
        None
    }
}

/// An ActionScript 3.0 compiled clip instance's live preview SWF (its item's
/// `livePreviewScmHRef` in `bin/`) and its item's movie rectangle in pixels.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn as3_live_preview(
    doc: &ide_model::Document,
    inst: &ide_model::element::SymbolInstance,
) -> Option<(Vec<u8>, ide_render::Bounds)> {
    let name = inst.library_item_name.as_deref()?;
    let item = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))?;
    let attr = |k: &str| {
        item.extra
            .attrs
            .iter()
            .find(|(a, _)| a == k)
            .map(|(_, v)| v.as_str())
    };
    if attr("actionscriptVersion") != Some("3") {
        return None;
    }
    let swf = doc
        .other
        .get(&format!("bin/{}", attr("livePreviewScmHRef")?))?
        .to_vec();
    let px = |k: &str| attr(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 20.0;
    Some((
        swf,
        (
            px("movieRectLeft"),
            px("movieRectTop"),
            px("movieRectRight"),
            px("movieRectBottom"),
        ),
    ))
}

/// Where a document publishes from: its file, or, never saved, `<name>.fla` in a temporary folder,
/// as legacy 5.5 publishes one into its temporary items folder without a word.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn publish_fla(s: &session::Session) -> std::path::PathBuf {
    (s.file.clone()).unwrap_or_else(|| untitled_dir().join(format!("{}.fla", s.stem())))
}

/// The folder documents never saved publish into: made anew by each run, with a name nobody can
/// take beforehand and, where the temporary folder is all users', closed to the others.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn untitled_dir() -> &'static std::path::Path {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut make = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        let temp = std::env::temp_dir();
        let name = |n: u32| temp.join(format!("SplashCraft-{}-{n}", std::process::id()));
        // (`create` refuses a name that is there.)
        (0..10_000)
            .map(name)
            .find(|d| match make.create(d) {
                Ok(()) => true,
                // No folder can be made there at all: publishing says why.
                Err(e) => e.kind() != std::io::ErrorKind::AlreadyExists,
            })
            .unwrap_or(temp.clone())
    })
}

impl App {
    /// File ▸ Publish (Shift+F12): writes the SWF next to the saved document (a document never
    /// saved: in a temporary folder, see [`publish_fla`]), its errors and warnings in the Compiler
    /// Errors panel (opened when there are any, as in legacy 5.5).
    pub(crate) fn publish(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.session else { return };
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (s, ctx);
            self.status = "Publishing isn't available in the browser yet.".into();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let fla = publish_fla(s);
            // The still images show the playhead's frame, as the document would be saved.
            s.store_playhead();
            let doc = s.doc.clone();
            self.status = self.publish_document(ctx, &doc, &fla).0;
        }
    }

    /// Publishes `doc` saved as `fla` (Publish, the Project panel's Publish Movie / Publish
    /// Project): the files written, errors in the Compiler Errors panel. The status line and
    /// the number of errors.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn publish_document(
        &mut self,
        ctx: &egui::Context,
        doc: &std::sync::Arc<ide_model::Document>,
        fla: &std::path::Path,
    ) -> (String, usize) {
        self.wait_for_fonts();
        {
            let opts = self.publish_options_for(Some(fla), Some(doc));
            let config = spelling::config_dir();
            let read = |p: &str| config.as_ref().and_then(|c| std::fs::read(c.join(p)).ok());
            let Some(out) = ide_publish::files::publish_files(
                doc,
                fla,
                &opts,
                // In Export PNG's colour depth, as legacy 5.5 publishes.
                self.export_memory.png_colors,
                &read,
            ) else {
                return ("Publish Settings have no format ticked.".into(), 0);
            };
            let mut written = Vec::new();
            let mut problems = out.problems;
            // Show warning message's alert.
            if let Some(w) = out.warnings.first() {
                self.class_alert = Some((w.clone(), false));
            }
            let mut errors = 0;
            if out.swf.is_some() {
                self.embed_fonts_note();
            }
            if let Some(p) = &out.swf {
                self.show_compiler_errors(p);
                errors = p.errors().count();
                if !p.messages.is_empty() {
                    self.bottom_tab = 2;
                    self.panels_hidden = false;
                    self.show_pane(ctx, dock::Pane::CompilerErrors);
                }
            }
            for (path, bytes) in out.files {
                match crate::write_file(&path, bytes) {
                    Ok(()) => written.push(path),
                    Err(e) => problems.push(format!("{}: {e}", path.display())),
                }
            }
            if let Some(p) = &out.swf {
                self.record_swf(Some(fla), p.swf.len());
                self.rsl_preload_warning(ctx, p);
            }
            let names: Vec<String> = written
                .iter()
                .map(|p| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            let done = if names.is_empty() {
                String::new()
            } else if errors > 0 {
                format!(
                    "Published {} with {errors} error{}.",
                    names.join(", "),
                    if errors == 1 { "" } else { "s" }
                )
            } else {
                format!("Published {}.", names.join(", "))
            };
            let status = std::iter::once(done)
                .chain(problems)
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            (status, errors)
        }
    }

    /// SWF HISTORY: a published SWF of `size` bytes added to the open document saved as `fla` (the
    /// current document when `None`), as legacy 5.5 does on Publish, Test Movie and Export Movie.
    pub(crate) fn record_swf(&mut self, fla: Option<&std::path::Path>, size: usize) {
        let now = unix_now();
        let s = match fla {
            None => self.session.as_mut(),
            Some(f) => self
                .session
                .iter_mut()
                .chain(self.others.iter_mut())
                .find(|s| !s.stale && s.file.as_deref() == Some(f)),
        };
        if let Some(s) = s {
            s.add_swf_history(size as u64, now);
        }
    }

    /// What publishing needs besides the document: fonts, and on the desktop the FLA's
    /// folder (`fla`'s) and the global class path (the config folder's `Classes`).
    pub(crate) fn publish_options(&self, fla: Option<&std::path::Path>) -> ide_publish::Options {
        self.publish_options_for(fla, self.session.as_ref().map(|s| &*s.doc))
    }

    /// Makes the live previews of compiled clip instances the stage asked for (each component run
    /// offscreen with its parameters, as legacy 5.5's stage draws it). Returns whether it made any
    /// (the stage is drawn again).
    pub(crate) fn make_previews(&mut self) -> bool {
        let Some(s) = self.session.as_ref() else {
            return false;
        };
        let store = std::sync::Arc::clone(&s.renderer.previews);
        let wanted = std::mem::take(&mut store.lock().unwrap_or_else(|e| e.into_inner()).wanted);
        if wanted.is_empty() {
            return false;
        }
        let opts = self.publish_options(None);
        let doc = std::sync::Arc::clone(&s.doc);
        for (key, inst) in wanted {
            let made = make_preview(&doc, &inst, &opts);
            store
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .done
                .insert(key, made.map(std::sync::Arc::new));
        }
        true
    }

    /// [`Self::publish_options`] for `doc` (not necessarily the open one).
    pub(crate) fn publish_options_for(
        &self,
        fla: Option<&std::path::Path>,
        doc: Option<&ide_model::Document>,
    ) -> ide_publish::Options {
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut class_paths = Vec::new();
        // The ActionScript 2.0 class path preference (fl.packagePaths; legacy 5.5's default is the
        // settings folder's Classes).
        #[cfg(not(target_arch = "wasm32"))]
        for d in prefs::paths().as2_folders(spelling::config_dir().as_deref()) {
            if d.is_dir() {
                class_paths.push(d);
            }
        }
        // Legacy 5.5's AS3 configuration folder, copied into the config folder as "ActionScript
        // 3.0" (legacy 5.5's playerglobal.swc and libs are not shipped).
        #[cfg(not(target_arch = "wasm32"))]
        let as3_config = spelling::config_dir()
            .map(|d| d.join("ActionScript 3.0"))
            .filter(|d| d.is_dir());
        #[cfg(target_arch = "wasm32")]
        let as3_config = None;
        // Preferences ▸ ActionScript 3.0 Settings.
        let g = prefs::paths();
        let list = |v: &str| -> Vec<String> {
            v.split(';')
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let as3_global = ide_publish::As3Global {
            source_paths: list(&g.as3_source_path),
            library_paths: list(&g.as3_library_path),
            external_library_paths: list(&g.as3_external_library_path),
            flex_sdk: g.flex_sdk_path.clone(),
        };
        // The SWF's name: the package of AS3's generated timeline classes.
        let swf_name = doc.and_then(|doc| {
            let fla = fla?;
            ide_publish::Settings::of(doc)
                .swf_path(fla)
                .and_then(|p| p.file_stem().map(|n| n.to_string_lossy().into_owned()))
        });
        ide_publish::Options {
            as2c_home: None,
            fla_dir: fla
                .and_then(std::path::Path::parent)
                .map(std::path::Path::to_path_buf),
            fonts: self.fonts.clone(),
            class_paths,
            as3_config,
            as3_global,
            swf_name,
            fla_name: fla.and_then(|f| f.file_stem().map(|n| n.to_string_lossy().into_owned())),
            // XMP: the SWF's MetadataDate and ModifyDate, as legacy 5.5 stamps them. (The browser
            // build keeps the document's: no clock there.)
            #[cfg(not(target_arch = "wasm32"))]
            publish_time: Some(xmp_now()),
            #[cfg(target_arch = "wasm32")]
            publish_time: None,
            link_rsls: false,
            embed_ranges: font_embed::publish_ranges(),
            seed: None,
            // Publish follows Export GIF's last settings, as legacy 5.5.
            gif_export: self.export_memory.gif_options(),
            #[cfg(not(target_arch = "wasm32"))]
            skins: extlib::settings_dir("FLVPlayback Skins"),
            #[cfg(target_arch = "wasm32")]
            skins: None,
            assembly: None,
        }
    }

    /// File ▸ Export to `path` in `format`: SWF Movie is the published SWF, written at once;
    /// the image formats open their options dialog.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn begin_export(
        &mut self,
        kind: export_ui::Kind,
        format: export_ui::Format,
        path: &std::path::Path,
    ) {
        self.wait_for_fonts();
        let Some(s) = &self.session else { return };
        if format.1 == "swf" {
            let opts = self.publish_options(s.file.as_deref());
            let p = ide_publish::publish(s.doc.clone(), &opts);
            self.show_compiler_errors(&p);
            self.status = match p.write_beside(path) {
                Ok(()) => format!("Exported {}.", path.display()),
                Err(e) => format!("{}: {e}", path.display()),
            };
            self.record_swf(None, p.swf.len());
            return;
        }
        let at = (s.current().timeline.clone(), s.current().frame);
        match export_ui::begin(
            &s.doc,
            self.fonts.as_ref(),
            kind,
            format,
            path,
            at,
            &self.export_memory,
        ) {
            Ok(p) => self.export_pending = Some(p),
            Err(e) => self.status = e,
        }
    }

    /// The export options dialog; OK writes the files.
    pub(crate) fn export_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.export_pending else {
            return;
        };
        let Some(outcome) = export_ui::dialog(ctx, p) else {
            return;
        };
        // A width or height out of range: legacy 5.5's alert, the dialog left open.
        if let export_ui::Outcome::Ok = outcome
            && let Some(m) = export_ui::size_alert(p)
        {
            self.class_alert = Some((m, false));
            return;
        }
        let p = self.export_pending.take().expect("checked above");
        if p.kind == export_ui::Kind::Image {
            self.export_memory = p.m.clone();
        } else {
            let include = self.export_memory.include;
            self.export_memory = export_ui::Memory {
                include,
                ..p.m.clone()
            };
        }
        // Kept for the next run, as legacy 5.5 keeps them.
        self.export_memory.save();
        if let export_ui::Outcome::Ok = outcome
            && let Some(s) = &self.session
        {
            self.status = match export_ui::write(&s.doc, self.fonts.as_ref(), &p) {
                Ok(files) if files.len() == 1 => format!("Exported {}.", files[0].display()),
                Ok(files) => format!(
                    "Exported {} files, {} to {}.",
                    files.len(),
                    files
                        .first()
                        .map(|f| f.display().to_string())
                        .unwrap_or_default(),
                    files
                        .last()
                        .map(|f| f.display().to_string())
                        .unwrap_or_default()
                ),
                Err(e) => e,
            };
        }
    }

    /// Publishing's errors and warnings, in the Compiler Errors panel.
    /// The rows in timeline order, as legacy 5.5 lists them: scenes in order, then symbols, each
    /// top layer first, then frame and line; rows without a script's place after them, as they
    /// came.
    pub(crate) fn show_compiler_errors(&mut self, p: &ide_publish::Published) {
        use ide_model::TimelineRef;
        use ide_publish::Source;
        let doc = self.session.as_ref().map(|s| &s.doc);
        let mut rows: Vec<_> = p
            .messages
            .iter()
            .map(|m| {
                let (t, layer, frame, element) = match &m.source {
                    Some(Source::Frame {
                        timeline,
                        layer,
                        frame,
                    }) => (Some(timeline), *layer, *frame, &[][..]),
                    Some(Source::Instance(p)) => (
                        Some(&p.timeline),
                        p.layer,
                        doc.and_then(|d| p.first_frame(d)).unwrap_or(0),
                        &p.element[..],
                    ),
                    _ => (None, 0, 0, &[][..]),
                };
                let key = t.map(|t| {
                    let (order, name) = match t {
                        TimelineRef::Scene(i) => (*i, String::new()),
                        TimelineRef::Symbol(n) => (usize::MAX, n.clone()),
                    };
                    (
                        order,
                        name,
                        layer,
                        frame,
                        element.to_vec(),
                        m.line.unwrap_or(0),
                    )
                });
                (
                    key,
                    output::CompilerError {
                        location: m.location.clone(),
                        description: m.text.clone(),
                        warning: !m.error,
                        source: m.source.clone(),
                        line: m.line,
                    },
                )
            })
            .collect();
        rows.sort_by(|a, b| match (&a.0, &b.0) {
            (Some(x), Some(y)) => x.cmp(y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
        self.compiler_errors
            .set(rows.into_iter().map(|(_, e)| e).collect());
    }

    /// Go to Source in the Compiler Errors panel: a frame's, button's or clip's script in the
    /// Actions panel, a file in the script editor, at `line`.
    pub(crate) fn go_to_source(
        &mut self,
        ctx: &egui::Context,
        source: &ide_publish::Source,
        line: Option<u32>,
    ) {
        if let ide_publish::Source::File(_p) = source {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let p = std::path::Path::new(_p);
                self.open_script(ctx, p);
                if let Some(n) = line
                    && self.prefs.builtin_scripts
                {
                    self.scripts.go_to_line(p, n as usize);
                }
            }
            return;
        }
        let Some(s) = self.session.as_mut() else {
            return;
        };
        if !s.show_script(source) {
            self.status = "That script isn't in the document any more.".into();
            return;
        }
        if let Some(n) = line {
            self.actions.go_to_line(n as usize);
        }
        if !self.pane_showing(&dock::Pane::Panel("ACTIONS".into())) {
            self.show_pane(ctx, dock::Pane::Panel("ACTIONS".into()));
        }
    }

    /// A test movie that couldn't be written beside its document: said in the Output panel,
    /// which opens (the movie plays all the same).
    #[cfg(not(target_arch = "wasm32"))]
    fn not_written(&mut self, ctx: &egui::Context, swf: &std::path::Path, e: &std::io::Error) {
        let text = format!("{} couldn't be written: {e}\n", swf.display());
        self.output.take(&text, false);
        self.show_pane(ctx, dock::Pane::Output);
    }

    /// Control ▸ Test Movie (Ctrl+Enter): publishes the document and plays it in the embedded
    /// player's window. As in legacy 5.5 the Output panel is cleared first, the SWF is also written
    /// where Publish Settings say (when the document is saved), and errors open the Compiler Errors
    /// panel.
    pub(crate) fn test_movie(&mut self, ctx: &egui::Context) {
        // (The player takes the page down with WebGL.)
        if cfg!(target_arch = "wasm32") {
            self.status = "Testing a movie isn't available in the browser yet.".into();
            return;
        }
        let Some(s) = &self.session else { return };
        let Some(rs) = self.wgpu.clone() else {
            self.status = "Test Movie needs the GPU renderer.".into();
            return;
        };
        let fla = s.file.clone();
        let settings = ide_publish::Settings::of(&s.doc);
        let stem = s.stem().to_owned();
        let name = fla
            .as_deref()
            .and_then(|f| settings.swf_path(f))
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| format!("{stem}.swf"));
        let size = egui::vec2(s.doc.dom.width() as f32, s.doc.dom.height() as f32);
        // Test Movie's player fetches nothing: runtime shared libraries are linked in.
        let mut opts = self.publish_options(fla.as_deref());
        opts.link_rsls = true;
        let p = ide_publish::publish(s.doc.clone(), &opts);
        self.show_compiler_errors(&p);
        self.output.text.clear();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(swf) = fla.as_deref().and_then(|f| settings.swf_path(f))
            && let Err(e) = p.write_beside(&swf)
        {
            self.not_written(ctx, &swf, &e);
        }
        if !p.messages.is_empty() {
            self.bottom_tab = 2;
            self.panels_hidden = false;
            self.show_pane(ctx, dock::Pane::CompilerErrors);
        }
        self.embed_fonts_note();
        self.record_swf(None, p.swf.len());
        self.rsl_preload_warning(ctx, &p);
        let folder = Self::swf_folder(fla.as_deref(), &settings);
        self.play_swf(ctx, &rs, &name, folder, &p.swf, Some(size));
    }

    /// Control ▸ Test Scene (Ctrl+Alt+Enter): the current scene published alone and played in Test
    /// Movie's window (the Output panel cleared first, as Test Movie does), and its SWF, "two_Scene
    /// 2.swf", written beside the document's.
    pub(crate) fn test_scene(&mut self, ctx: &egui::Context) {
        // (The player takes the page down with WebGL.)
        if cfg!(target_arch = "wasm32") {
            self.status = "Testing a movie isn't available in the browser yet.".into();
            return;
        }
        let Some(s) = &self.session else { return };
        let Some(rs) = self.wgpu.clone() else {
            self.status = "Test Movie needs the GPU renderer.".into();
            return;
        };
        let scene = match s.path.first().map(|e| &e.timeline) {
            Some(ide_model::TimelineRef::Scene(i)) => *i,
            _ => 0,
        };
        let (doc, name) = ide_publish::scene_alone(&s.doc, scene, s.stem());
        let size = egui::vec2(s.doc.dom.width() as f32, s.doc.dom.height() as f32);
        let file = s.file.clone();
        let settings = ide_publish::Settings::of(&s.doc);
        let folder = Self::swf_folder(file.as_deref(), &settings);
        let mut opts = self.publish_options(file.as_deref());
        opts.link_rsls = true;
        opts.swf_name = name.strip_suffix(".swf").map(str::to_owned);
        let mut p = ide_publish::publish(std::sync::Arc::new(doc), &opts);
        // The scene is the first of the document published.
        for s in p.messages.iter_mut().filter_map(|m| m.source.as_mut()) {
            s.in_scene(scene);
        }
        self.show_compiler_errors(&p);
        self.output.text.clear();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(swf) = file.as_deref().map(|f| {
            let beside = settings.swf_path(f).unwrap_or_else(|| f.to_path_buf());
            beside.with_file_name(&name)
        }) && let Err(e) = p.write_beside(&swf)
        {
            self.not_written(ctx, &swf, &e);
        }
        if !p.messages.is_empty() {
            self.bottom_tab = 2;
            self.panels_hidden = false;
            self.show_pane(ctx, dock::Pane::CompilerErrors);
        }
        self.embed_fonts_note();
        self.rsl_preload_warning(ctx, &p);
        self.play_swf(ctx, &rs, &name, folder, &p.swf, Some(size));
    }

    /// Preferences ▸ Warnings' "RSL preloading causes all content to download before the first
    /// frame will play": after Publish or Test Movie of a movie of more than one frame whose
    /// settings preload runtime shared libraries, legacy 5.5's alert, OK only.
    pub(crate) fn rsl_preload_warning(&mut self, ctx: &egui::Context, p: &ide_publish::Published) {
        if let Some(text) = &p.rsl_warning {
            self.warn(
                ctx,
                warnings::Pending {
                    which: prefs::WARN_RSL_PRELOAD,
                    text: text.trim_end().to_owned(),
                    then: warnings::Then::Nothing,
                },
            );
        }
    }

    /// Preferences ▸ Warnings' "text needs embedded font": legacy 5.5's movie builder line in the
    /// Output panel when input text uses a font the document doesn't embed.
    pub(crate) fn embed_fonts_note(&mut self) {
        let Some(s) = &self.session else { return };
        if prefs::behavior().warns(prefs::WARN_EMBED_FONT) && warnings::needs_embedded_fonts(&s.doc)
        {
            self.output.text.push_str(warnings::EMBED_FONTS);
            self.output.text.push('\n');
        }
    }

    /// The system's fonts as Test Movie's player looks device fonts up (`_sans` and the
    /// other device names included).
    pub(crate) fn device_fonts(&self) -> Option<ide_player::DeviceFonts> {
        let db = self.fonts.clone()?;
        Some(std::sync::Arc::new(move |name: &str, bold, italic| {
            let f = db.find(name, bold, italic)?;
            Some(ide_player::DeviceFont {
                data: f.data()?.to_vec(),
                index: f.index,
            })
        }))
    }

    /// The folder a document's SWF is published to (`None` while it is unsaved): Test
    /// Movie's loads are read from there.
    pub(crate) fn swf_folder(
        fla: Option<&std::path::Path>,
        settings: &ide_publish::Settings,
    ) -> Option<std::path::PathBuf> {
        let swf = settings.swf_path(fla?)?;
        swf.parent().map(std::path::Path::to_path_buf)
    }

    /// Plays `swf` (named `name`, in `folder`) in Test Movie's window, replacing any movie
    /// there. The window is `size` (else the SWF's own stage size).
    pub(crate) fn play_swf(
        &mut self,
        ctx: &egui::Context,
        rs: &eframe::egui_wgpu::RenderState,
        name: &str,
        folder: Option<std::path::PathBuf>,
        swf: &[u8],
        size: Option<egui::Vec2>,
    ) {
        let mut before = None;
        if let Some(mut old) = self.test_movie.take() {
            before = old.window();
            old.close(rs);
        }
        let size = size
            .or_else(|| {
                let h = swf::decompress_swf(swf).ok()?.header;
                let r = h.stage_size();
                Some(egui::vec2(
                    (r.x_max - r.x_min).to_pixels() as f32,
                    (r.y_max - r.y_min).to_pixels() as f32,
                ))
            })
            .unwrap_or(egui::vec2(550.0, 400.0));
        match test_movie::TestMovie::new(
            rs,
            swf,
            name,
            folder,
            self.device_fonts(),
            size,
            ctx.pixels_per_point(),
        ) {
            Ok(mut t) => {
                self.status = format!("Testing {name}");
                // Preferences ▸ General ▸ Open test movie in tabs: a tab beside the
                // documents, in front.
                t.in_tab = prefs::behavior().test_in_tabs;
                t.in_window_of(before);
                self.movie_tab = t.in_tab;
                self.test_movie = Some(t);
            }
            Err(e) => self.status = format!("{name}: {e}"),
        }
    }

    /// Test Movie's window for this frame; its traces go to the Output panel, which opens.
    pub(crate) fn test_movie_window(&mut self, ctx: &egui::Context) {
        if let Some((name, swf, folder)) = self.open_swf.take() {
            match self.wgpu.clone() {
                Some(rs) => self.play_swf(ctx, &rs, &name, folder, &swf, None),
                None => self.status = "Playing a SWF needs the GPU renderer.".into(),
            }
        }
        let (Some(t), Some(rs)) = (&mut self.test_movie, &self.wgpu) else {
            return;
        };
        // In a tab, the stage pane draws it.
        if t.in_tab {
            return;
        }
        let document = self.session.as_ref().map(|s| s.name.clone());
        t.recent.clone_from(&self.recents.files);
        let (out, closed, acts) = t.show(ctx, rs, document.as_deref(), self.controller);
        self.test_movie_results(ctx, out, closed, acts);
    }

    /// What Test Movie's window or tab did this frame: its traces to the Output panel
    /// (which opens), its requests, and closing.
    pub(crate) fn test_movie_results(
        &mut self,
        ctx: &egui::Context,
        out: String,
        closed: bool,
        acts: Vec<test_movie::TestAct>,
    ) {
        // Output ▸ Filter Level ▸ None: what the movie says is dropped.
        let out = if self.output.quiet {
            String::new()
        } else {
            out
        };
        let mut show_output = !out.is_empty();
        if !out.is_empty() {
            self.output.take(&out, false);
        }
        for act in acts {
            match act {
                // List Objects / List Variables replace what the panel shows.
                test_movie::TestAct::List(text) => {
                    self.output.take(&text, true);
                    show_output = true;
                }
                test_movie::TestAct::ShowOutput => show_output = true,
                test_movie::TestAct::Controller => self.controller = !self.controller,
                test_movie::TestAct::Document => {
                    self.movie_tab = false;
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
                }
                // The window's File and Help items: the app's own, its window to the front.
                test_movie::TestAct::App(a) => {
                    use test_movie::AppAct as A;
                    let cmd = match a {
                        A::New => Some(Command::NewDialog),
                        A::Open => Some(Command::Open),
                        A::Recent(i) => self
                            .test_movie
                            .as_ref()
                            .and_then(|t| t.recent.get(i).cloned())
                            .map(Command::OpenRecent),
                        A::CloseAll => Some(Command::CloseAll),
                        A::SaveAll => Some(Command::SaveAll),
                        A::Help => Some(Command::Help),
                        A::About => Some(Command::About),
                    };
                    if let Some(cmd) = cmd {
                        self.movie_tab = false;
                        ctx.send_viewport_cmd_to(
                            egui::ViewportId::ROOT,
                            egui::ViewportCommand::Focus,
                        );
                        self.run(ctx, cmd);
                    }
                }
            }
        }
        if show_output && self.bottom_tab != 1 {
            self.bottom_tab = 1;
            self.panels_hidden = false;
            self.show_pane(ctx, dock::Pane::Output);
        }
        if closed {
            self.test_movie = None;
            self.movie_tab = false;
        }
    }

    /// File ▸ Publish Settings: OK keeps the settings, Publish keeps them and publishes.
    pub(crate) fn publish_settings_dialog(&mut self, ctx: &egui::Context) {
        if self.session.is_none() {
            self.publish_settings = None;
        }
        let Some(d) = &mut self.publish_settings else {
            return;
        };
        if let Some(out) = d.show(ctx) {
            self.publish_settings_done(ctx, out);
        }
    }

    pub(crate) fn publish_settings_done(
        &mut self,
        ctx: &egui::Context,
        out: publish_settings::Outcome,
    ) {
        match out {
            publish_settings::Outcome::Cancel => self.publish_settings = None,
            publish_settings::Outcome::Ok(x) => {
                self.publish_settings = None;
                if let Some(s) = &mut self.session {
                    s.set_publish_settings(x);
                }
            }
            publish_settings::Outcome::Publish(x) => {
                if let Some(s) = &mut self.session {
                    s.set_publish_settings(x);
                }
                self.publish(ctx);
            }
            // Legacy 5.5 opens both in its own Publish Profiles folder; ours is in the settings
            // folder (made when exporting), else the document's.
            publish_settings::Outcome::ImportProfile => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.open = Some(OpenDialog {
                        profile: Some(false),
                        ..OpenDialog::at(self.profile_dir(false))
                    });
                }
            }
            publish_settings::Outcome::FileInfo => self.run(ctx, Command::FileInfo),
            publish_settings::Outcome::Pick(pick) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let dir = self
                        .session
                        .as_ref()
                        .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf))
                        .filter(|d| !d.as_os_str().is_empty())
                        .or_else(|| std::env::current_dir().ok())
                        .unwrap_or_default();
                    // The folder button beside Output file: saving, under the output name.
                    let save = match (pick, &self.publish_settings) {
                        (publish_settings::PathPick::Destination(i), Some(d)) => {
                            Some(d.output_name(i))
                        }
                        _ => None,
                    };
                    self.open = Some(OpenDialog {
                        as_path: Some(pick),
                        save,
                        ..OpenDialog::at(dir)
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _ = pick;
            }
            publish_settings::Outcome::CheckClass(class) => {
                let text = self.check_class_text(&class);
                if let Some(d) = &mut self.publish_settings {
                    d.alert(text);
                }
            }
            publish_settings::Outcome::EditClass(class) => {
                if class.is_empty() {
                    self.create_class = Some(String::new());
                } else {
                    self.open_class(&class, "flash.display.MovieClip", true);
                }
            }
            publish_settings::Outcome::ExportProfile(name, bytes) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.save_text = Some(String::from_utf8_lossy(&bytes).into_owned());
                    self.open = Some(OpenDialog {
                        profile: Some(true),
                        save: Some(format!("{name}.xml")),
                        ..OpenDialog::at(self.profile_dir(true))
                    });
                }
                #[cfg(target_arch = "wasm32")]
                let _ = (name, bytes);
            }
        }
    }

    /// The folder Import profile… and Export profile… start in.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn profile_dir(&self, make: bool) -> std::path::PathBuf {
        if let Some(d) = extlib::settings_dir("Publish Profiles") {
            if make {
                let _ = std::fs::create_dir_all(&d);
            }
            if d.is_dir() {
                return d;
            }
        }
        self.session
            .as_ref()
            .and_then(|s| s.file.as_ref()?.parent().map(std::path::Path::to_path_buf))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default()
    }

    /// File ▸ Publish Preview: publishes, then shows the format: SWF in Test Movie's
    /// player, HTML and the images in the system's browser or viewer.
    pub(crate) fn publish_preview(&mut self, ctx: &egui::Context, p: Preview) {
        self.wait_for_fonts();
        let Some(s) = &self.session else { return };
        let ticked = Preview::ticked(&s.doc);
        let target = match p {
            Preview::Default => Preview::default_of(&ticked).map(|d| d.0),
            p => ticked.iter().find(|t| t.0 == p && t.2).map(|t| t.0),
        };
        let Some(target) = target else {
            self.status = "Publish Settings don't tick that format.".into();
            return;
        };
        if target == Preview::Projector {
            self.status = "Projectors can't be published yet.".into();
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            self.status = "Publish Preview isn't available in the browser yet.".into();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let fla = publish_fla(s);
            let images = ide_publish::images::ImageSettings::of(&s.doc);
            let path = match target {
                Preview::Swf => ide_publish::Settings::of(&s.doc).swf_path(&fla),
                Preview::Html => ide_publish::html::HtmlSettings::of(&s.doc).path(&fla),
                Preview::Gif => images.gif.path(&fla, "gif"),
                Preview::Jpeg => images.jpeg.path(&fla, "jpg"),
                _ => images.png.path(&fla, "png"),
            };
            self.publish(ctx);
            let Some(path) = path.filter(|p| p.exists()) else {
                return;
            };
            if target == Preview::Swf {
                let Some(rs) = self.wgpu.clone() else {
                    self.status = "Previewing SWF needs the GPU renderer.".into();
                    return;
                };
                match std::fs::read(&path) {
                    Ok(swf) => {
                        let name = path
                            .file_name()
                            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                        self.output.text.clear();
                        let folder = path.parent().map(std::path::Path::to_path_buf);
                        self.play_swf(ctx, &rs, &name, folder, &swf, None);
                    }
                    Err(e) => self.status = format!("{}: {e}", path.display()),
                }
            } else if let Err(e) = open_with_system(&path) {
                self.status = format!("{}: {e}", path.display());
            }
        }
    }
}
