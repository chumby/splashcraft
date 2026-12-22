//! Files imported into the document.

use super::*;

/// Why [`Session::import_swf`] failed: the import's own error (protection included), or
/// another.
#[derive(Debug)]
pub enum SwfImportError {
    Import(ide_command::ImportError),
    Other(String),
}

impl std::fmt::Display for SwfImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SwfImportError::Import(e) => e.fmt(f),
            SwfImportError::Other(s) => f.write_str(s),
        }
    }
}

impl Session {
    /// File ▸ Import of an SVG: its paths as drawing objects, grouped on the drawing
    /// frame (`to_stage`, selected) or as a graphic symbol named after the file. `now`:
    /// Unix seconds. Returns the library name (empty on the stage) and what was left out.
    pub fn import_svg(
        &mut self,
        source: &str,
        bytes: &[u8],
        now: u64,
        to_stage: bool,
    ) -> Result<(String, Vec<String>), String> {
        let frame = if to_stage {
            Some(self.plain_frame("nothing to import onto here")?)
        } else {
            None
        };
        let fonts = self.renderer.fonts().cloned();
        let (cmd, name, notes) =
            ide_svg::import(&self.doc, source, bytes, now, frame.as_ref(), fonts)?;
        self.edit(
            if to_stage {
                "Import to Stage"
            } else {
                "Import to Library"
            },
            cmd,
        )?;
        if let Some(f) = frame {
            let n = self
                .timeline()
                .and_then(|t| t.layers.as_ref()?.iter().nth(f.layer))
                .and_then(|l| l.frames.as_ref()?.iter().nth(f.keyframe))
                .and_then(|fr| fr.elements.as_ref())
                .map_or(0, |l| l.items.len());
            self.selection = vec![ElementRef {
                layer: f.layer,
                keyframe: f.keyframe,
                element: n.saturating_sub(1),
            }];
        } else {
            self.selected_item = Some(name.clone());
        }
        Ok((name, notes))
    }

    /// File ▸ Import of a WAV, AIFF or MP3: a sound in the library (also when imported to the
    /// stage, as in legacy 5.5), selected there. `now`: Unix seconds. Returns its name.
    pub fn import_sound(&mut self, source: &str, bytes: &[u8], now: u64) -> Result<String, String> {
        let (cmd, name) = ide_command::sound::import_sound(&self.doc, source, bytes, now)
            .map_err(|e| e.to_string())?;
        self.edit("Import", cmd)?;
        self.selected_item = Some(name.clone());
        Ok(name)
    }

    /// A sound dragged from the Library onto the stage: on the keyframe holding the current frame
    /// of the current layer (event, no effect, as legacy 5.5 sets it).
    pub fn add_sound(&mut self, name: &str) -> Result<(), String> {
        let li = self.selected_layer.unwrap_or(0);
        let f = self.current().frame;
        let sel = FrameSel {
            layers: (li, li),
            frames: (f, f + 1),
        };
        let op = ide_command::frames::Op::Sound(f, Some(ide_command::sound::FrameSound::new(name)));
        let keep = self.frame_sel;
        self.frames_op("Sound", sel, &op)?;
        self.frame_sel = keep;
        Ok(())
    }

    /// Sound Properties ▸ OK: a sound's compression, linkage and device sound (one step, if
    /// anything changes).
    pub fn sound_properties(
        &mut self,
        name: &str,
        c: ide_command::sound::Compression,
        linkage: &ide_command::sound::SoundLinkage,
        device: &str,
    ) -> Result<(), String> {
        if let Some(cmd) =
            ide_command::sound::set_properties(&self.doc, name, c, Some(linkage), Some(device))
        {
            self.document_edit("Sound Properties", cmd)?;
        }
        Ok(())
    }

    /// Sound Properties ▸ Import…: library sound `name`'s data read from another file
    /// (`source`, `bytes`), keeping its name, settings and uses.
    pub fn replace_sound(
        &mut self,
        name: &str,
        source: &str,
        bytes: &[u8],
        now: u64,
    ) -> Result<(), String> {
        let cmd = ide_command::sound::replace(&self.doc, name, source, bytes, now)
            .map_err(|e| e.to_string())?;
        self.document_edit("Import", cmd)
    }

    /// The document as it was before a save that failed.
    pub fn put_back(&mut self, was: &Arc<Document>) {
        let dirty = self.dirty;
        let _ = self.mutate(|d, _| {
            *d = (**was).clone();
            Ok::<(), ()>(())
        });
        self.dirty = dirty;
    }

    /// Sound Properties ▸ Update: the sound's source file read again (a relative path from
    /// the document's folder).
    pub fn update_sound(&mut self, name: &str) -> Result<(), String> {
        let src = crate::sound::item(&self.doc, name)
            .and_then(|it| it.source_external_filepath.clone())
            .ok_or("The sound has no source file.")?;
        let src = match self.file_dir() {
            Some(d) => ide_command::source_path::resolve(&src, &d),
            None => src,
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let bytes = std::fs::read(&src).map_err(|e| format!("{src}: {e}"))?;
            self.replace_sound(name, &src, &bytes, now())
        }
        #[cfg(target_arch = "wasm32")]
        {
            Err(format!("{src} can't be read here."))
        }
    }

    /// File ▸ Import of a PNG or JPEG: into the library, and with `to_stage` onto the
    /// drawing frame (top left, selected). `now`: Unix seconds, for the item's import time.
    /// Returns the library name it got.
    /// File ▸ Import ▸ Import Video, "Embed FLV in SWF and play in timeline": the FLV as a video
    /// item, placed (and the timeline lengthened) on the current keyframe per `embed`, centred on
    /// `centre` (the visible stage's centre, as legacy 5.5); the instance selected. One step.
    pub fn import_video(
        &mut self,
        source: &str,
        bytes: &[u8],
        now: u64,
        embed: ide_command::video_import::Embed,
        centre: Option<(f64, f64)>,
    ) -> Result<String, String> {
        let frame = self.plain_frame("nothing to import onto here")?;
        let (cmd, name) = ide_command::video_import::import_flv(
            &self.doc, source, bytes, now, &frame, embed, centre,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Import Video", cmd)?;
        self.selected_item = Some(name.clone());
        if embed.place {
            let n = self
                .timeline()
                .and_then(|t| t.layers.as_ref()?.iter().nth(frame.layer))
                .and_then(|l| l.frames.as_ref()?.iter().nth(frame.keyframe))
                .and_then(|fr| fr.elements.as_ref())
                .map_or(0, |l| l.items.len());
            self.selection = vec![ElementRef {
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: n.saturating_sub(1),
            }];
        }
        Ok(name)
    }

    /// File ▸ Import of a SWF (`ide_command::swf_import`): its frames as keyframes on the
    /// current layer from the current keyframe (`to_stage`), else a movie clip named after it.
    /// `password`: for a SWF protected from import with one.
    pub fn import_swf(
        &mut self,
        source: &str,
        bytes: &[u8],
        now: u64,
        to_stage: bool,
        password: Option<&str>,
    ) -> Result<String, SwfImportError> {
        let frame = if to_stage {
            Some(
                self.plain_frame("nothing to import onto here")
                    .map_err(SwfImportError::Other)?,
            )
        } else {
            None
        };
        let file = source.rsplit(['/', '\\']).next().unwrap_or(source);
        let (cmd, name) = ide_command::swf_import::import_swf(
            &self.doc,
            file,
            bytes,
            now,
            frame.as_ref(),
            password,
        )
        .map_err(SwfImportError::Import)?;
        self.edit("Import", cmd).map_err(SwfImportError::Other)?;
        self.selection.clear();
        if !name.is_empty() {
            self.selected_item = Some(name.clone());
        }
        Ok(name)
    }

    pub fn import_bitmap(
        &mut self,
        source: &str,
        bytes: &[u8],
        now: u64,
        to_stage: bool,
    ) -> Result<String, String> {
        let frame = if to_stage {
            Some(self.plain_frame("nothing to import onto here")?)
        } else {
            None
        };
        // A PNG to the library comes with a graphic symbol holding it.
        let (cmd, name) = if frame.is_none() && bytes.starts_with(b"\x89PNG") {
            ide_command::import_png_to_library(&self.doc, source, bytes, now)
        } else {
            ide_command::import_bitmap(&self.doc, source, bytes, now, frame.as_ref())
        }
        .map_err(|e| e.to_string())?;
        self.edit("Import", cmd)?;
        self.selected_item = Some(name.clone());
        if let Some(f) = frame {
            let n = self
                .timeline()
                .and_then(|t| t.layers.as_ref()?.iter().nth(f.layer))
                .and_then(|l| l.frames.as_ref()?.iter().nth(f.keyframe))
                .and_then(|fr| fr.elements.as_ref())
                .map_or(0, |l| l.items.len());
            self.selection = vec![ElementRef {
                layer: f.layer,
                keyframe: f.keyframe,
                element: n.saturating_sub(1),
            }];
        }
        Ok(name)
    }

    /// A numbered sequence imported to the stage (`files`: path and bytes, in order), as legacy 5.5
    /// does on Yes to "import all of the images in the sequence?": a keyframe per image on the
    /// current layer from the playhead on, one "Import" step; the playhead ends on the last, its
    /// image selected.
    pub fn import_sequence(
        &mut self,
        files: &[(String, Vec<u8>)],
        now: u64,
    ) -> Result<Vec<String>, String> {
        let fp = self.plain_frame("nothing to import onto here")?;
        if !fp.group.is_empty() {
            return Err("can't import a sequence into a group".into());
        }
        let first = self.current().frame;
        let (cmd, names) =
            ide_command::import_sequence(&self.doc, files, now, &fp.timeline, fp.layer, first)
                .map_err(|e| e.to_string())?;
        self.edit("Import", cmd)?;
        self.selected_item = names.last().cloned();
        let last = first + files.len().saturating_sub(1) as u32;
        self.set_frame(last);
        let k = ide_command::frames::keyframe_index(&self.doc, &fp.timeline, fp.layer, last);
        if let Some(keyframe) = k {
            let n = self
                .timeline()
                .and_then(|t| t.layers.as_ref()?.iter().nth(fp.layer))
                .and_then(|l| l.frames.as_ref()?.iter().nth(keyframe))
                .and_then(|fr| fr.elements.as_ref())
                .map_or(0, |l| l.items.len());
            self.selection = vec![ElementRef {
                layer: fp.layer,
                keyframe,
                element: n.saturating_sub(1),
            }];
        }
        Ok(names)
    }
}
