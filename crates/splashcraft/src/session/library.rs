//! The Library's items: adding, placing, updating, swapping; symbols and instances.

use super::*;

/// Convert to Symbol's Folder: where the new symbol goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SymbolFolder {
    /// Library root.
    #[default]
    Root,
    /// A new folder of this name (Move to folder…'s "untitled folder N" by default).
    New(String),
    /// A folder the library has (full name).
    Existing(String),
}

/// Library panel commands, on library items by full name ("Folder/Name").
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryAction {
    Duplicate(String),
    /// The item and its new short name.
    Rename(String, String),
    Delete(String),
    /// Several items deleted in one step.
    DeleteAll(Vec<String>),
    /// Update…: a bitmap's or sound's source file read again.
    Update(String),
    NewFolder,
    /// Library ▸ New Video: a video object for ActionScript with this name.
    NewVideo(String),
    /// These items into a folder ("" for the top; made if it isn't there), replacing what has
    /// their names there or else called "X copy".
    MoveToFolder(String, Vec<String>, bool),
    /// Symbol Properties: type, linkage and (when the checkbox changed) the 9-slice guides
    /// to set or remove.
    Properties(
        String,
        ide_command::symbol::Kind,
        ide_command::library::ConvertLinkage,
        Option<Option<ide_command::library::ScaleGrid>>,
    ),
    /// A 9-slice guide moved in symbol-editing mode: the symbol's new guides.
    ScaleGrid(String, ide_command::library::ScaleGrid),
}

impl Session {
    /// Insert ▸ New Symbol: an empty symbol, then edited (as legacy 5.5 opens it).
    pub fn new_symbol(
        &mut self,
        name: &str,
        kind: ide_command::symbol::Kind,
    ) -> Result<(), String> {
        let (cmd, name) = ide_command::library::new_symbol(&self.doc, Some(name), kind, now())
            .map_err(|e| e.to_string())?;
        self.document_edit("New Symbol", cmd)?;
        self.selected_item = Some(name.clone());
        self.edit_symbol(&name);
        Ok(())
    }

    /// Runs a Library panel command as one History step.
    /// Library ▸ Update…: bitmap or sound `name`'s source file read again (its path
    /// relative to the document's folder, as `library.updateItem` resolves it).
    /// Bitmap Properties ▸ Import…: bitmap `name` takes the picture `bytes` (from `path`),
    /// which becomes its source file. One step.
    pub fn reimport_bitmap(&mut self, name: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        let c = ide_command::replace_bitmap(&self.doc, name, bytes, now())
            .map_err(|e| e.to_string())?;
        let mut d = (*self.doc).clone();
        ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
        let mut media = d.dom.media.clone();
        for m in media.iter_mut().flat_map(|l| l.iter_mut()) {
            if m.name.as_deref() == Some(name) {
                m.source_external_filepath = Some(path.to_owned());
            }
        }
        let set = Command::SetLibrary {
            media,
            files: Vec::new(),
        };
        self.document_edit("Import", Command::Batch(vec![c, set]))
    }

    /// Video Properties ▸ OK on video `item`: renamed to `name`, and (embedded becoming
    /// `false`) made a video object for ActionScript. One step.
    pub fn video_properties(
        &mut self,
        item: &str,
        name: &str,
        embedded: bool,
    ) -> Result<(), String> {
        let before = self.history.position();
        let mut item = item.to_owned();
        let r = (|| {
            let leaf = item.rsplit('/').next().unwrap_or(&item).to_owned();
            if !name.is_empty() && name != leaf {
                self.library_action(LibraryAction::Rename(item.clone(), name.to_owned()))?;
                item = self.selected_item.clone().unwrap_or(item.clone());
            }
            let embedded_now = self
                .doc
                .dom
                .media
                .iter()
                .flat_map(|l| l.iter())
                .any(|m| m.name.as_deref() == Some(item.as_str()) && m.width.is_some());
            if embedded_now && !embedded {
                let c = ide_command::library::video_to_object(&self.doc, &item)
                    .map_err(|e| e.to_string())?;
                self.document_edit("Video Properties", c)?;
            }
            Ok(())
        })();
        let n = self.history.position().saturating_sub(before);
        if n > 1 {
            self.history.merge_last(n, "Video Properties");
        }
        self.selected_item = Some(item);
        r
    }

    /// Video Properties ▸ Import… / Update: video `name` embeds the FLV `bytes` (from
    /// `path`). One step.
    pub fn reembed_video(&mut self, name: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        let c = ide_command::video_import::reembed(&self.doc, name, path, bytes, now())
            .map_err(|e| e.to_string())?;
        self.edit("Import", c)
    }

    /// A compiled clip's Properties ▸ OK.
    pub fn set_clip_linkage(
        &mut self,
        name: &str,
        l: &ide_command::library::ClipLinkage,
    ) -> Result<(), String> {
        let c = ide_command::library::set_clip_linkage(&self.doc, name, l)
            .map_err(|e| e.to_string())?;
        self.edit("Symbol Properties", c)
    }

    /// Library item `name`'s source file (resolved against the document's folder).
    /// Whether media item `name`'s Edit can open its source file: legacy 5.5 greys it when the file
    /// isn't there.
    pub fn can_edit_source(&self, name: &str) -> bool {
        self.item_source(name)
            .is_some_and(|p| std::path::Path::new(&p).is_file())
    }

    pub fn item_source(&self, name: &str) -> Option<String> {
        let it = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(name))?;
        let src = it.source_external_filepath.clone()?.replace('\\', "/");
        let dir = self
            .file
            .as_ref()
            .and_then(|f| f.parent())
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        Some(ide_command::source_path::resolve(&src, &dir))
    }

    pub(super) fn update_command(&self, name: &str) -> Result<ide_command::Command, String> {
        let it = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.name.as_deref() == Some(name))
            .ok_or_else(|| format!("{name} isn't a bitmap or sound"))?;
        let src = it
            .source_external_filepath
            .clone()
            .ok_or_else(|| format!("{name} has no source file"))?
            .replace('\\', "/");
        let dir = self
            .file
            .as_ref()
            .and_then(|f| f.parent())
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        let path = ide_command::source_path::resolve(&src, &dir);
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
        #[cfg(target_arch = "wasm32")]
        let bytes: Vec<u8> = {
            let _ = &path;
            Vec::new()
        };
        #[cfg(target_arch = "wasm32")]
        if bytes.is_empty() {
            return Err(format!("{path}: files can't be read here"));
        }
        match it.kind.as_str() {
            "DOMBitmapItem" => ide_command::replace_bitmap(&self.doc, name, &bytes, now())
                .map_err(|e| e.to_string()),
            "DOMSoundItem" => ide_command::sound::replace(&self.doc, name, &path, &bytes, now())
                .map_err(|e| e.to_string()),
            _ => Err(format!("{name} can't be updated")),
        }
    }

    /// The Library panel's selected items: the marked ones, or the one last picked.
    pub fn library_selection(&self) -> Vec<String> {
        match &self.selected_item {
            Some(n) if !self.library_marked.contains(n) => vec![n.clone()],
            Some(_) => self.library_marked.clone(),
            None => Vec::new(),
        }
    }

    /// Selects library items `names`, `lead` the one its preview shows (else the last).
    pub fn select_library(&mut self, names: Vec<String>, lead: Option<String>) {
        self.selected_item = lead
            .filter(|l| names.contains(l))
            .or_else(|| names.last().cloned());
        self.library_marked = if names.len() > 1 { names } else { Vec::new() };
    }

    /// Duplicate Symbol's OK: a copy of symbol `from` called `name` in `folder`, of type
    /// `kind`, with this linkage and (`scale9`) 9-slice guides; one step, the copy selected.
    #[allow(clippy::too_many_arguments)]
    pub fn duplicate_symbol_as(
        &mut self,
        from: &str,
        name: &str,
        kind: ide_command::symbol::Kind,
        folder: &SymbolFolder,
        linkage: &ide_command::library::ConvertLinkage,
        scale9: bool,
    ) -> Result<(), String> {
        use ide_command::library as L;
        let err = |e: ide_command::Error| e.to_string();
        let mut d: ide_model::Document = (*self.doc).clone();
        let mut cmds = Vec::new();
        let mut js = Vec::new();
        let lib = format!("{}.library", crate::jsfl::DOC);
        let q = crate::jsfl::q;
        let mut run = |d: &mut ide_model::Document, c: ide_command::Command| {
            ide_command::apply(d, &c).map_err(err)?;
            cmds.push(c);
            Ok::<(), String>(())
        };
        let folder = match folder {
            SymbolFolder::Root => String::new(),
            SymbolFolder::Existing(f) => f.clone(),
            SymbolFolder::New(f) => {
                let (c, made) = L::new_folder(&d, Some(f.trim()), now()).map_err(err)?;
                run(&mut d, c)?;
                js.push(format!("{lib}.newFolder({});", q(&made)));
                made
            }
        };
        let leaf = name.trim();
        if leaf.is_empty() || leaf.contains('/') {
            return Err("Enter a name for the symbol.".into());
        }
        let full = if folder.is_empty() {
            leaf.to_owned()
        } else {
            format!("{folder}/{leaf}")
        };
        let c = L::duplicate_as(&d, from, &full, now()).map_err(err)?;
        run(&mut d, c)?;
        let t = ide_render::TimelineRef::Symbol(from.to_owned());
        let had = L::scale_grid(&self.doc, from);
        let grid = scale9.then(|| {
            had.unwrap_or_else(|| {
                let b = self.renderer.timeline_bounds(&t, 0, true);
                L::default_scale_grid(b.unwrap_or([0.0; 4]))
            })
        });
        let c = L::set_symbol_properties(&d, &full, kind, linkage, Some(grid), now());
        run(&mut d, c.map_err(err)?)?;
        js.push(format!("{lib}.duplicateItem({});", q(from)));
        let copy = L::copy_name(&self.doc, from);
        if copy != full {
            let home = copy.rfind('/').map_or("", |i| &copy[..i]);
            let old = copy.rsplit('/').next().unwrap_or(&copy);
            if old != leaf {
                js.push(format!("{lib}.renameItem({});", q(leaf)));
            }
            if home != folder {
                js.push(format!("{lib}.moveToFolder({});", q(&folder)));
            }
        }
        js.extend(crate::jsfl::library(&LibraryAction::Properties(
            full.clone(),
            kind,
            linkage.clone(),
            Some(grid),
        )));
        let recorded = !self.object_undo();
        self.document_edit("Duplicate Symbol", ide_command::Command::Batch(cmds))?;
        self.record(recorded.then(|| js.join("\n")));
        self.select_library(vec![full], None);
        Ok(())
    }

    /// Library items `names` dropped on the stage at `at` (the edited timeline's pixels): all at
    /// one point, centred there together and selected, one step. Sounds go onto the current
    /// keyframe; folders and fonts stay.
    pub fn add_items_to_stage(&mut self, names: &[String], at: (f64, f64)) -> Result<(), String> {
        let before = self.history.position();
        let mut placed = Vec::new();
        let mut result = Ok(());
        for n in names {
            let sound = crate::sound::item(&self.doc, n).is_some();
            let font = ide_command::fonts::find(&self.doc, n).is_some();
            if font || ide_command::library::is_folder(&self.doc, n) {
                continue;
            }
            let r = if sound {
                self.add_sound(n)
            } else {
                self.add_to_stage(n, at)
            };
            if r.is_err() {
                result = r;
                break;
            }
            if sound {
                continue;
            }
            if let Some((_, m)) = self.selected_matrix() {
                self.move_selection(-m[4], -m[5]);
            }
            placed.append(&mut self.selection);
        }
        self.selection = placed;
        if self.history.position() > before {
            self.centre_import_at(before, at, "Add Library Item To Document");
        }
        result
    }

    pub fn library_action(&mut self, a: LibraryAction) -> Result<(), String> {
        use ide_command::library as L;
        // Leave a symbol that may be going away, before anything: leaving closes a drawing
        // object open for editing, which changes the document. One that can't be closed asks
        // first, and nothing is done.
        if let LibraryAction::Delete(_)
        | LibraryAction::DeleteAll(_)
        | LibraryAction::Rename(..)
        | LibraryAction::MoveToFolder(..) = &a
        {
            self.exit_to(0);
            if self.path.len() > 1 {
                return Ok(());
            }
        }
        let doc = &self.doc;
        let err = |e: ide_command::Error| e.to_string();
        // What the action renames or moves, and the folder it makes first.
        let mut moved: Vec<(String, String)> = Vec::new();
        let mut new_folder = None;
        let (label, cmd, select) = match &a {
            LibraryAction::Duplicate(n) => {
                let (c, name) = L::duplicate(doc, n, now()).map_err(err)?;
                ("Duplicate Symbol", c, Some(name))
            }
            LibraryAction::Rename(n, to) => {
                let to = &ide_command::symbol::clean_name(to);
                let full = match n.rfind('/') {
                    Some(i) => format!("{}/{to}", &n[..i]),
                    None => to.clone(),
                };
                moved = vec![(n.clone(), full.clone())];
                (
                    "Rename",
                    L::rename(doc, n, to, now()).map_err(err)?,
                    Some(full),
                )
            }
            LibraryAction::Delete(n) => ("Delete", L::delete(doc, n).map_err(err)?, None),
            LibraryAction::DeleteAll(names) => {
                ("Delete", L::delete_items(doc, names).map_err(err)?, None)
            }
            LibraryAction::Update(n) => ("Update", self.update_command(n)?, Some(n.clone())),
            LibraryAction::NewFolder => {
                let (c, name) = L::new_folder(doc, None, now()).map_err(err)?;
                ("New Folder", c, Some(name))
            }
            LibraryAction::NewVideo(n) => {
                let (c, name) = L::new_video(doc, Some(n), now()).map_err(err)?;
                ("New Video", c, Some(name))
            }
            LibraryAction::MoveToFolder(folder, names, replace) => {
                let mut d: ide_model::Document = (**doc).clone();
                let mut cmds = Vec::new();
                if !folder.is_empty() && !L::is_folder(&d, folder) {
                    let (c, _) = L::new_folder(&d, Some(folder), now()).map_err(err)?;
                    ide_command::apply(&mut d, &c).map_err(err)?;
                    cmds.push(c);
                    new_folder = Some(folder.clone());
                }
                let (c, pairs) = L::move_items(&d, folder, names, *replace).map_err(err)?;
                if pairs.is_empty() || pairs.iter().all(|(a, b)| a == b) {
                    return Ok(());
                }
                cmds.push(c);
                let lead = pairs.last().map(|(_, to)| to.clone());
                moved = pairs;
                // Legacy 5.5's step name.
                ("Move Library Item", ide_command::Command::Batch(cmds), lead)
            }
            LibraryAction::Properties(n, kind, link, grid) => (
                "Symbol Properties",
                L::set_symbol_properties(doc, n, *kind, link, *grid, now()).map_err(err)?,
                Some(n.clone()),
            ),
            LibraryAction::ScaleGrid(n, grid) => (
                "Move Guide",
                L::set_scale_grid(doc, n, Some(*grid), now()).map_err(err)?,
                self.selected_item.clone(),
            ),
        };
        if let LibraryAction::ScaleGrid(..) = a {
            // A guide moved on the stage in symbol-editing mode: the symbol's step.
            self.edit(label, cmd)?;
            self.record(crate::jsfl::library(&a));
        } else if self.object_undo() {
            // Not a step: the lists of the symbols it renamed or moved follow them (a
            // folder's items too); those of symbols gone go.
            self.document_edit(label, cmd)?;
            let names: std::collections::HashSet<String> = self
                .doc
                .symbols
                .values()
                .filter_map(|s| s.item.name.clone())
                .collect();
            self.history.retarget(&|t| match t {
                TimelineRef::Symbol(n) => {
                    let n = moved
                        .iter()
                        .find_map(|(from, to)| {
                            if n == from {
                                return Some(to.clone());
                            }
                            let rest = n.strip_prefix(&format!("{from}/"))?;
                            Some(format!("{to}/{rest}"))
                        })
                        .unwrap_or_else(|| n.clone());
                    names.contains(&n).then_some(TimelineRef::Symbol(n))
                }
                t => Some(t.clone()),
            });
        } else {
            self.edit(label, cmd)?;
            let made = new_folder.map(|f| {
                let (doc, f) = (crate::jsfl::DOC, crate::jsfl::q(&f));
                format!("{doc}.library.newFolder({f});\n")
            });
            self.record(crate::jsfl::library(&a).map(|js| made.unwrap_or_default() + &js));
        }
        self.selection.clear();
        if let LibraryAction::MoveToFolder(..) = &a {
            self.select_library(moved.into_iter().map(|(_, to)| to).collect(), select);
        } else {
            self.select_library(select.into_iter().collect(), None);
        }
        Ok(())
    }

    /// After an import to the stage (History had `before` steps): the imported selection
    /// moved so it is centred at `at` (the edited timeline's pixels), and the import and the
    /// move made one step named `label`.
    pub fn centre_import_at(&mut self, before: usize, at: (f64, f64), label: &str) {
        let mut b: Option<[f64; 4]> = None;
        for &er in &self.selection {
            if let Some(e) = ide_command::align::bounds(&self.doc, &self.path(er)) {
                b = Some(match b {
                    None => e,
                    Some(o) => [
                        o[0].min(e[0]),
                        o[1].min(e[1]),
                        o[2].max(e[2]),
                        o[3].max(e[3]),
                    ],
                });
            }
        }
        if let Some(b) = b {
            // Bounds are in twips.
            let (cx, cy) = ((b[0] + b[2]) / 40.0, (b[1] + b[3]) / 40.0);
            self.move_selection(at.0 - cx, at.1 - cy);
        }
        let n = self.history.position().saturating_sub(before);
        self.history.merge_last(n, label);
    }

    /// Drops library symbol `name` onto the stage at `at` (the edited timeline's pixels):
    /// an instance on the current layer's keyframe, centred there, selected.
    pub fn add_to_stage(&mut self, name: &str, at: (f64, f64)) -> Result<(), String> {
        let frame = self
            .draw_frame()
            .ok_or("The current layer is locked, or has no frame here.")?;
        let clip = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .any(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name));
        let (cmd, i) = if clip {
            let scene = self.label(&TimelineRef::Scene(self.current_scene()));
            ide_command::swc::add_clip_from_library(&self.doc, name, &frame, &scene, at)
        } else {
            ide_command::library::add_to_stage(&self.doc, &frame, name, at)
        }
        .map_err(|e| e.to_string())?;
        // Legacy 5.5's step name.
        self.edit("Add Library Item To Document", cmd)?;
        self.selection = vec![ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: i,
        }];
        Ok(())
    }

    /// The motion tween keyframe under the playhead on the current layer, when it has a
    /// target (an object library drops replace).
    pub(super) fn tween_target_frame(&self) -> Option<ide_command::FramePath> {
        if self.current().group.is_some() {
            return None;
        }
        let li = self.selected_layer.unwrap_or(0);
        let (fp, _) = ide_command::motion::span_at(
            &self.doc,
            &self.current().timeline,
            li,
            self.current().frame,
        )?;
        let f = ide_command::frame_ref_pub(&self.doc, &fp)?;
        f.elements
            .as_ref()
            .is_some_and(|l| !l.items.is_empty())
            .then_some(fp)
    }

    /// What dropping library item `name` on the stage at `at` asks first, as legacy 5.5 does: onto
    /// a motion tween span, whether it replaces the tween's target; an embedded video onto a
    /// keyframe shorter than it, whether frames go into the span.
    pub fn drop_warning(&self, name: &str, at: (f64, f64)) -> Option<crate::warnings::Pending> {
        use crate::{prefs, warnings};
        if crate::sound::item(&self.doc, name).is_some() {
            return None;
        }
        let then = warnings::Then::Drop {
            name: name.to_owned(),
            at,
        };
        if self.tween_target_frame().is_some() {
            return Some(warnings::Pending::new(prefs::WARN_REPLACE_TARGET, then));
        }
        let want = ide_command::video_import::frames_of(&self.doc, name)?;
        let frame = self.draw_frame()?;
        let have = ide_command::frame_ref_pub(&self.doc, &frame)?.duration();
        (have < want).then(|| warnings::Pending {
            which: prefs::WARN_INSERT_FRAMES,
            text: warnings::insert_frames_text(want),
            then,
        })
    }

    /// Library item `name` dropped on the stage at `at` after [`Self::drop_warning`]'s
    /// question (`yes`: OK / Yes): onto a motion tween span it replaces the tween's target
    /// (Cancel: nothing); an embedded video is placed, its keyframe lengthened to the video's
    /// frames on Yes. One step, "Add Library Item To Document".
    pub fn drop_item(&mut self, name: &str, at: (f64, f64), yes: bool) -> Result<(), String> {
        if let Some(fp) = self.tween_target_frame() {
            if !yes {
                return Ok(());
            }
            let (cmd, i) = ide_command::library::add_to_stage(&self.doc, &fp, name, at)
                .map_err(|e| e.to_string())?;
            let ide_command::Command::SetElements {
                frame,
                elements: Some(mut list),
            } = cmd
            else {
                return Err("This item can't be a tween target.".into());
            };
            let new = list.items.remove(i);
            list.items = vec![new];
            self.edit(
                "Add Library Item To Document",
                ide_command::Command::SetElements {
                    frame,
                    elements: Some(list),
                },
            )?;
            self.selection = vec![ElementRef {
                layer: fp.layer,
                keyframe: fp.keyframe,
                element: 0,
            }];
            return Ok(());
        }
        let want = ide_command::video_import::frames_of(&self.doc, name);
        let (Some(want), Some(frame), true) = (want, self.draw_frame(), yes) else {
            return self.place_item(name, Some(at));
        };
        let (cmd, i) = ide_command::library::add_to_stage(&self.doc, &frame, name, at)
            .map_err(|e| e.to_string())?;
        let mut after = (*self.doc).clone();
        ide_command::apply(&mut after, &cmd).map_err(|e| e.to_string())?;
        let mut layers = after
            .timeline(&frame.timeline)
            .and_then(|t| t.layers.clone())
            .ok_or("no layers")?;
        if let Some(l) = layers.iter_mut().nth(frame.layer) {
            ide_command::frames::lengthen(l, frame.keyframe, want);
        }
        self.edit(
            "Add Library Item To Document",
            ide_command::Command::SetLayers {
                timeline: frame.timeline.clone(),
                layers: Some(layers),
            },
        )?;
        self.selection = vec![ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: i,
        }];
        Ok(())
    }

    /// Copies items of another document's library (an external or common library) into
    /// this one with what they use, one History step. Returns the names copied.
    pub fn import_items(
        &mut self,
        src: &Document,
        names: &[String],
    ) -> Result<Vec<String>, String> {
        let (cmd, done) = ide_command::library::import(&self.doc, src, names)
            .map_err(|_| "The library already has these items.".to_owned())?;
        self.document_edit("Import to Library", cmd)?;
        Ok(done)
    }

    /// Items of another library copied in with conflicts resolved `how` (one History step);
    /// returns `names` as this library calls them now.
    pub fn import_resolved(
        &mut self,
        src: &Document,
        names: &[String],
        how: ide_command::library::Conflict,
    ) -> Result<Vec<String>, String> {
        match ide_command::library::import_resolved(&self.doc, src, names, how) {
            Ok((cmd, _, placed)) => {
                self.document_edit("Import to Library", cmd)?;
                Ok(placed)
            }
            // Nothing new: the library has them all.
            Err(_) => Ok(names.to_vec()),
        }
    }

    /// Items `names` of this library placed on the stage together, centred at `at` (else the
    /// stage's centre), as a drag of several from the Library places them.
    pub fn place_items(&mut self, names: &[String], at: Option<(f64, f64)>) -> Result<(), String> {
        let at = at.unwrap_or_else(|| self.stage_centre());
        self.add_items_to_stage(names, at)
    }

    /// Item `name` of this library placed on the stage, centred at `at` (else the stage's
    /// centre); a sound goes onto the current keyframe.
    pub fn place_item(&mut self, name: &str, at: Option<(f64, f64)>) -> Result<(), String> {
        if crate::sound::item(&self.doc, name).is_some() {
            return self.add_sound(name);
        }
        let at = at.unwrap_or_else(|| self.stage_centre());
        self.add_to_stage(name, at)
    }

    /// The stage's centre (the edited timeline's pixels).
    pub fn stage_centre(&self) -> (f64, f64) {
        let c = (self.doc.dom.width() / 2.0, self.doc.dom.height() / 2.0);
        apply(invert(self.place()), c)
    }

    /// Modify ▸ Convert to Symbol: the selection (elements on any layers of the current
    /// frame, and a selected part of a shape) becomes symbol `name`, and its new instance is
    /// selected. `now`: Unix seconds, for the library item.
    pub fn convert_to_symbol(
        &mut self,
        name: &str,
        kind: ide_command::symbol::Kind,
        reg: ide_command::symbol::Registration,
        now: u64,
    ) -> Result<(), String> {
        let sel = ide_command::symbol::Selection {
            elements: self.selected_by_frame(),
            parts: self.parts.clone(),
        };
        if sel.elements.is_empty() && sel.parts.is_empty() {
            return Err("Select something to convert to a symbol.".into());
        }
        // What was selected goes back if it can't be made.
        let mut made = None;
        self.off_armature("Convert to Symbol", |s| {
            let (cmd, at) = ide_command::symbol::convert(&s.doc, &sel, name, kind, reg, now)
                .map_err(|e| e.to_string())?;
            made = Some(at);
            s.edit("Convert to Symbol", cmd)
        })?;
        let at = made.ok_or("Nothing converted.")?;
        self.record(Some(crate::jsfl::doc_call(
            "convertToSymbol",
            &[
                crate::jsfl::q(crate::jsfl::symbol_type(kind)),
                crate::jsfl::q(name.trim()),
                crate::jsfl::q(crate::jsfl::registration(reg)),
            ],
        )));
        self.selected_item = Some(name.trim().to_owned());
        self.selection = vec![ElementRef {
            layer: at.layer,
            keyframe: at.keyframe,
            element: at.element[0],
        }];
        Ok(())
    }

    /// Convert to Symbol (`reg` its registration) or Insert ▸ New Symbol (`None`, then edited) with
    /// the dialog's Folder and Advanced sections, one History step: the symbol made, its linkage
    /// and (`scale9`) 9-slice guides set, and it moved into `folder` (made first when new).
    #[allow(clippy::too_many_arguments)]
    pub fn convert_to_symbol_with(
        &mut self,
        name: &str,
        kind: ide_command::symbol::Kind,
        reg: Option<ide_command::symbol::Registration>,
        folder: &SymbolFolder,
        linkage: &ide_command::library::ConvertLinkage,
        scale9: bool,
        now: u64,
    ) -> Result<(), String> {
        use ide_command::library as L;
        let name = name.trim().to_owned();
        let err = |e: ide_command::Error| e.to_string();
        // Check the folder before changing anything.
        match folder {
            SymbolFolder::New(f) if L::is_folder(&self.doc, f.trim()) || f.trim().is_empty() => {
                return Err(format!("A folder named \"{}\" already exists.", f.trim()));
            }
            SymbolFolder::Existing(f) if !L::is_folder(&self.doc, f) => {
                return Err(format!("There is no folder \"{f}\"."));
            }
            _ => {}
        }
        if let SymbolFolder::New(f) | SymbolFolder::Existing(f) = folder
            && ide_command::symbol::name_taken(&self.doc, &format!("{}/{name}", f.trim()))
        {
            return Err(format!("The folder already has an item named \"{name}\"."));
        }
        let before = self.history.position();
        let label = match reg {
            Some(reg) => {
                self.convert_to_symbol(&name, kind, reg, now)?;
                "Convert to Symbol"
            }
            None => {
                let (cmd, made) =
                    ide_command::library::new_symbol(&self.doc, Some(&name), kind, now)
                        .map_err(|e| e.to_string())?;
                let recorded = !self.object_undo();
                self.document_edit("New Symbol", cmd)?;
                self.record(recorded.then(|| {
                    format!(
                        "{}.library.addNewItem({}, {});",
                        crate::jsfl::DOC,
                        crate::jsfl::q(crate::jsfl::symbol_type(kind)),
                        crate::jsfl::q(&made)
                    )
                }));
                "New Symbol"
            }
        };
        let r = (|| {
            let grid = scale9.then(|| {
                let t = ide_render::TimelineRef::Symbol(name.clone());
                let b = self
                    .renderer
                    .timeline_bounds(&t, 0, true)
                    .unwrap_or([0.0; 4]);
                L::default_scale_grid(b)
            });
            if linkage.any() || grid.is_some() {
                let cmd =
                    L::set_convert_linkage(&self.doc, &name, linkage, grid, now).map_err(err)?;
                self.edit("Symbol Properties", cmd)?;
                self.record(Some(crate::jsfl::convert_linkage(&name, linkage, grid)));
            }
            let target = match folder {
                SymbolFolder::Root => return Ok(name.clone()),
                SymbolFolder::New(f) => {
                    let (cmd, made) = L::new_folder(&self.doc, Some(f.trim()), now).map_err(err)?;
                    self.edit("New Folder", cmd)?;
                    self.record(Some(format!(
                        "{}.library.newFolder({});",
                        crate::jsfl::DOC,
                        crate::jsfl::q(&made)
                    )));
                    made
                }
                SymbolFolder::Existing(f) => f.clone(),
            };
            let cmd = L::move_to_folder(&self.doc, &target, &name).map_err(err)?;
            self.edit("Move Library Item", cmd)?;
            self.record(crate::jsfl::library(&LibraryAction::MoveToFolder(
                target.clone(),
                vec![name.clone()],
                false,
            )));
            Ok(format!("{target}/{name}"))
        })();
        let n = self.history.position().saturating_sub(before);
        self.history.merge_last(n, label);
        match r {
            Ok(full) => {
                if reg.is_none() {
                    self.edit_symbol(&full);
                }
                self.selected_item = Some(full);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// Swap Symbol: the selected instances show symbol `name` instead.
    pub fn swap_symbol(&mut self, name: &str) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let cmd = ide_command::symbol::swap(&self.doc, &paths, name).map_err(|e| e.to_string())?;
        self.edit("Swap Symbol", cmd)?;
        self.record(Some(crate::jsfl::doc_call(
            "swapElement",
            &[crate::jsfl::q(name)],
        )));
        Ok(())
    }

    /// The selected instances' symbol, if they are all instances (of one symbol).
    /// Properties ▸ a symbol instance's setting (instance name, behaviour, looping, display,
    /// tracking) on the one selected instance, as a History step.
    pub fn set_instance(&mut self, prop: ide_command::symbol::InstanceProp) -> Result<(), String> {
        match self.selection[..] {
            [] => Err("Select an instance.".into()),
            [er] => {
                let path = self.path(er);
                self.set_instance_at(&path, prop)
            }
            // Several instances (the Mixed inspector): each set, one step.
            _ => {
                let paths: Vec<ElementPath> =
                    self.selection.iter().map(|er| self.path(*er)).collect();
                let before = self.history.position();
                let mut first_err = None;
                for p in &paths {
                    if let Err(e) = self.set_instance_at(p, prop.clone()) {
                        first_err.get_or_insert(e);
                    }
                }
                let n = self.history.position() - before;
                if n == 0 {
                    return first_err.map_or(Ok(()), Err);
                }
                let label = self
                    .history
                    .done()
                    .last()
                    .map(|h| h.label.clone())
                    .unwrap_or_default();
                self.history.merge_last(n, &label);
                Ok(())
            }
        }
    }

    /// [`Session::set_instance`] on the instance at `path` (the Actions panel commits an
    /// instance's script after the selection has moved on).
    pub fn set_instance_at(
        &mut self,
        path: &ElementPath,
        prop: ide_command::symbol::InstanceProp,
    ) -> Result<(), String> {
        use ide_command::symbol::InstanceProp as P;
        let path = path.clone();
        let cmd = ide_command::symbol::set_instance(&self.doc, &path, &prop)
            .map_err(|e| e.to_string())?;
        let (label, js) = match &prop {
            P::Name(n) => ("Instance Name", format!("name = {}", crate::jsfl::q(n))),
            P::Behavior(t) => (
                "Instance Property",
                format!("symbolType = {}", crate::jsfl::q(t)),
            ),
            P::Loop(l) => ("Loop", format!("loop = {}", crate::jsfl::q(l))),
            P::FirstFrame(f) => ("First Frame", format!("firstFrame = {f}")),
            P::Render(r) => (
                "Render",
                format!("bitmapRenderMode = {}", crate::jsfl::q(r)),
            ),
            P::Opaque(o) => (
                "Bitmap Render Background",
                format!("useBackgroundColor = {o}"),
            ),
            P::Matte(c) => (
                "Background Color",
                format!("backgroundColor = {}", crate::jsfl::q(c)),
            ),
            P::Blend(m) => ("Blend Mode", format!("blendMode = {}", crate::jsfl::q(m))),
            P::Visible(v) => ("Visible", format!("visible = {v}")),
            P::Locked(l) => ("Lock", format!("locked = {l}")),
            P::Script(t) => ("Actions", format!("actionScript = {}", crate::jsfl::q(t))),
            P::TrackAsMenu(m) => (
                "Tracking",
                format!(
                    "buttonTracking = {}",
                    crate::jsfl::q(if *m { "menu" } else { "button" })
                ),
            ),
        };
        self.edit(label, cmd)?;
        // The script names it by its place in the selection (nothing, when it isn't selected
        // any more: a replay would change another).
        let at = self.selection.iter().position(|er| self.path(*er) == path);
        self.record(at.map(|k| format!("fl.getDocumentDOM().selection[{k}].{js};")));
        Ok(())
    }

    pub fn selected_symbol(&self) -> Option<String> {
        let mut names = self.selection.iter().map(|er| {
            match ide_command::element(&self.doc, &self.path(*er)) {
                Some(ide_model::PageElement::SymbolInstance(i)) => i.library_item_name.clone(),
                _ => None,
            }
        });
        let first = names.next()??;
        names.all(|n| n.as_deref() == Some(&first)).then_some(first)
    }

    /// Modify ▸ Symbol ▸ Duplicate Symbol: a copy of the selected instances' symbol named
    /// `name`, which they then show; it is selected in the Library.
    pub fn duplicate_symbol(&mut self, name: &str, now: u64) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let cmd = ide_command::symbol::duplicate_symbol(&self.doc, &paths, name, now)
            .map_err(|e| e.to_string())?;
        self.edit("Duplicate Symbol", cmd)?;
        self.selected_item = Some(name.trim().to_owned());
        Ok(())
    }

    /// Show in Library: the selected instance's or bitmap's library item becomes the
    /// Library's selection. Returns whether there was one.
    pub fn show_in_library(&mut self) -> bool {
        let name = self.selection.iter().find_map(|er| {
            match ide_command::element(&self.doc, &self.path(*er)) {
                Some(ide_model::PageElement::SymbolInstance(i)) => i.library_item_name.clone(),
                Some(ide_model::PageElement::BitmapInstance(b)) => b.library_item_name.clone(),
                Some(ide_model::PageElement::Video(v)) => v.library_item_name.clone(),
                _ => None,
            }
        });
        let found = name.is_some();
        if found {
            self.selected_item = name;
        }
        found
    }

    /// Modify ▸ Bitmap ▸ Swap Bitmap: the selected bitmap instances show bitmap `name`.
    pub fn swap_bitmap(&mut self, name: &str) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let cmd = ide_command::symbol::swap(&self.doc, &paths, name).map_err(|e| e.to_string())?;
        self.edit("Swap Bitmap", cmd)?;
        self.record(Some(crate::jsfl::doc_call(
            "swapElement",
            &[crate::jsfl::q(name)],
        )));
        Ok(())
    }

    /// The library's bitmaps' names, sorted.
    pub fn bitmap_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .filter(|m| m.kind == "DOMBitmapItem")
            .filter_map(|m| m.name.clone())
            .collect();
        v.sort_by(|a, b| ide_command::symbol::natural_cmp(a, b));
        v
    }

    /// The library's symbol names, sorted.
    pub fn symbol_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .doc
            .symbols
            .values()
            .filter_map(|s| s.item.name.clone())
            .collect();
        v.sort();
        v
    }
}
