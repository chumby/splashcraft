//! The document's files: opening, saving, XMP and the Strings panel's.

use super::*;

/// What the file of an opened document has that Save wouldn't write.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lossy {
    /// It is of an older format (a binary FLA).
    pub converted: bool,
    /// What couldn't be read of it.
    pub left_out: Vec<String>,
}

/// The size and time of the document file `file`, of all its files for an uncompressed one;
/// `None` when it can't be read.
#[cfg(not(target_arch = "wasm32"))]
pub fn disk_stamp(file: &std::path::Path) -> Option<u64> {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::hash::DefaultHasher::new();
    let mut add = |p: &std::path::Path| {
        let m = std::fs::metadata(p).ok()?;
        (m.len(), m.modified().ok()).hash(&mut h);
        Some(())
    };
    if let Some(dir) = document_folder(file) {
        let mut files = folder_files(&dir).ok()?;
        // Not what is published into it.
        files.retain(|(k, _)| k.ends_with(".xml") || k.ends_with(".dat"));
        files.sort();
        for (_, p) in &files {
            add(p)?;
        }
    } else {
        add(file)?;
    }
    Some(h.finish())
}

/// What an opened document's file lacks, or what couldn't be read of it.
pub fn left_out(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = (doc.other.warnings.iter())
        // A wrong offset that was found out loses nothing.
        .filter(|w| !w.contains("wrong; found at"))
        .cloned()
        .collect();
    for i in doc.dom.symbols.iter().flat_map(|l| l.iter()) {
        if let Some(h) = &i.href
            && !doc.symbols.contains_key(&format!("LIBRARY/{h}"))
            && doc.other.get(&format!("LIBRARY/{h}")).is_none()
        {
            out.push(format!("the library item {}", h.trim_end_matches(".xml")));
        }
    }
    for m in doc.dom.media.iter().flat_map(|l| l.iter()) {
        let data = [&m.bitmap_data_href, &m.sound_data_href, &m.video_data_href];
        if data
            .into_iter()
            .flatten()
            .any(|h| doc.other.get(&format!("bin/{h}")).is_none())
        {
            let name = m.name.as_deref().unwrap_or_default();
            out.push(format!("the contents of the library item {name}"));
        }
    }
    out
}

/// Loads a binary FLA (FLA v5 … FLA v10): converted to XFL package files, then loaded. Also
/// returns what the conversion left out.
pub fn load_binary(bytes: &[u8], name: &str) -> Result<(Document, Vec<String>), String> {
    let c = ide_flabin::xfl::convert(bytes, name)?;
    let doc = Document::load(&c.files).map_err(|e| format!("the converted document: {e}"))?;
    Ok((doc, c.notes))
}

/// Loads a document from a ZIP FLA's bytes or an unpacked XFL folder's files. A binary FLA
/// (FLA v5 … FLA v10) is converted (`ide_flabin::xfl`); see [`load_binary`] for what it left out.
pub fn load(bytes: Vec<u8>) -> Result<Document, String> {
    if ide_flabin::is_ole(&bytes) {
        return load_binary(&bytes, "Untitled.fla").map(|(d, _)| d);
    }
    if !ide_xfl::is_zip(&bytes) {
        return Err("Not an FLA document.".into());
    }
    let x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    Document::load(&x).map_err(|e| e.to_string())
}

/// Loads the document at `path`: an FLA, or an uncompressed one's folder or the `.xfl` in it.
pub fn load_path(path: &std::path::Path) -> Result<Document, String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = document_folder(path) {
        return load_folder(&dir);
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    load(bytes)
}

/// The folder of the uncompressed document `path` names: the folder itself, or the one
/// around its `.xfl` marker.
pub fn document_folder(path: &std::path::Path) -> Option<std::path::PathBuf> {
    if path.is_dir() {
        return Some(path.to_path_buf());
    }
    let dir = path.parent()?;
    (path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xfl"))
        && dir.join("DOMDocument.xml").is_file())
    .then(|| dir.to_path_buf())
}

/// Loads an unpacked XFL folder (desktop only).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_folder(dir: &std::path::Path) -> Result<Document, String> {
    // Every file of it: one left out would be gone after the next Save.
    let files = folder_files(dir)
        .map_err(|(p, e)| format!("{}: {e}", p.display()))?
        .into_iter()
        .map(|(k, p)| match std::fs::read(&p) {
            Ok(b) => Ok((k, b)),
            Err(e) => Err(format!("{}: {e}", p.display())),
        })
        .collect::<Result<Vec<(String, Vec<u8>)>, String>>()?;
    let x = ide_xfl::XflFiles::from_files(files);
    Document::load(&x).map_err(|e| e.to_string())
}

/// An XFL folder's files: their keys (`LIBRARY/a.xml`) and paths. macOS's `._*` and
/// `.DS_Store` files are left out. A folder that can't be read is an error, with its path.
#[allow(clippy::type_complexity)]
pub fn folder_files(
    dir: &std::path::Path,
) -> Result<Vec<(String, std::path::PathBuf)>, (std::path::PathBuf, std::io::Error)> {
    fn walk(
        base: &std::path::Path,
        dir: &std::path::Path,
        out: &mut Vec<(String, std::path::PathBuf)>,
    ) -> Result<(), (std::path::PathBuf, std::io::Error)> {
        let err = |e| (dir.to_path_buf(), e);
        for e in std::fs::read_dir(dir).map_err(err)? {
            let e = e.map_err(err)?;
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("._") || name == ".DS_Store" {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out)?;
            } else if let Ok(rel) = p.strip_prefix(base) {
                let key = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((key, p));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

impl Session {
    /// Save As to `path`: the sounds' and bitmaps' source paths made relative to its folder when
    /// the document already had a file (not a History step, as in legacy 5.5).
    pub fn rebase_sources(&mut self, path: &std::path::Path) {
        let old = self.file_dir();
        let Some(new) = path
            .parent()
            .map(|d| d.to_string_lossy().replace('\\', "/"))
        else {
            return;
        };
        if old.is_none() {
            return;
        }
        let mut doc = (*self.doc).clone();
        if ide_command::source_path::rebase(&mut doc, old.as_deref(), &new) {
            let _ = self.mutate(|d, _| {
                *d = doc;
                Ok::<(), ()>(())
            });
        }
    }

    /// Whether another program has changed the document's file since it was last read or
    /// written here. Not when it is gone: Save then loses nothing.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn changed_on_disk(&self) -> bool {
        let now = self.file.as_deref().and_then(disk_stamp);
        self.disk.is_some() && now.is_some() && now != self.disk
    }

    /// The folder of the document's file, `/`-separated.
    pub fn file_dir(&self) -> Option<String> {
        let d = self.file.as_ref()?.parent()?;
        Some(d.to_string_lossy().replace('\\', "/"))
    }

    /// The Strings panel's XLIFF file for language `code` beside the document at `fla`:
    /// `<folder>/<code>/<name>_<code>.xml` (legacy 5.5's layout).
    pub fn strings_file(fla: &std::path::Path, code: &str) -> std::path::PathBuf {
        let stem = fla
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        fla.parent()
            .unwrap_or(std::path::Path::new("."))
            .join(code)
            .join(format!("{stem}_{code}.xml"))
    }

    /// Reads the Strings panel's table from the XLIFF files beside the document (each active
    /// language's that is there).
    pub fn load_strings(&mut self) {
        let Some(fla) = self.file.clone() else { return };
        let mut t = ide_command::strings::Table::default();
        for code in ide_command::strings::Settings::of(&self.doc).codes() {
            let Ok(b) = std::fs::read(Self::strings_file(&fla, &code)) else {
                continue;
            };
            if let Some((_, rows)) = ide_command::strings::parse_xliff(&b) {
                for (id, text) in rows {
                    t.set(&id, &code, &text);
                }
            }
        }
        self.strings = t;
    }

    /// Writes the Strings panel's XLIFF files beside the document saved at `fla`, as legacy 5.5
    /// does on saving (only when there are strings).
    pub fn write_strings(&self, fla: &std::path::Path) -> Result<(), String> {
        if self.strings.rows.is_empty() {
            return Ok(());
        }
        // A file there that can't be read holds strings the panel doesn't show.
        for code in ide_command::strings::Settings::of(&self.doc).codes() {
            let path = Self::strings_file(fla, &code);
            match std::fs::read(&path) {
                Ok(b) if ide_command::strings::parse_xliff(&b).is_none() => {
                    return Err(format!(
                        "{} is damaged, so it isn't replaced. Move it elsewhere and save again.",
                        path.display()
                    ));
                }
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(format!("{}: {e}", path.display()));
                }
                _ => {}
            }
        }
        let set = ide_command::strings::Settings::of(&self.doc);
        let source = set
            .default
            .as_deref()
            .map_or("en", ide_command::strings::code)
            .to_owned();
        let original = fla
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        for code in set.codes() {
            let path = Self::strings_file(fla, &code);
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            }
            let x = ide_command::strings::xliff(&self.strings, &code, &original, &source);
            crate::write_file(&path, x).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(())
    }

    /// The document as a zipped FLA.
    pub fn fla_bytes(&self) -> Vec<u8> {
        self.doc.save().to_zip(ide_xfl::zip::DosTime::default())
    }

    /// The XMP packet as legacy 5.5 keeps it on saving to `path` at `now` (`ide_model::xmp`): a new
    /// one on the first save of a document without one, new dates (and a new instance when saved as
    /// another file) for a reopened one, untouched by later saves.
    pub fn update_xmp(&mut self, path: &std::path::Path, now: &str) {
        use ide_model::xmp::{self, Save};
        let old = self
            .doc
            .other
            .get(xmp::PATH)
            .filter(|b| !b.is_empty())
            .map(<[u8]>::to_vec);
        let new = match old {
            None => {
                let id = xmp::fresh_guid(&format!("{now} {}", path.display()));
                let created = self.created.clone().unwrap_or_else(|| now.to_owned());
                Some(xmp::new_packet(&created, now, &id, xmp::TOOL).into_bytes())
            }
            Some(_) if self.xmp_saved => None,
            Some(b) => {
                let kind = if self.file.as_deref() == Some(path) || self.xmp_new {
                    Save::InPlace
                } else {
                    Save::AsAnother
                };
                xmp::saved(&b, kind, now, xmp::TOOL)
            }
        };
        self.xmp_saved = true;
        self.xmp_new = false;
        let Some(new) = new else { return };
        self.put_xmp(new);
    }

    /// Writes the scene's playhead into the document as its `currentFrame`, as legacy 5.5 saves and
    /// publishes it (the still images show that frame).
    /// Not an edit: the document stays as dirty as it was.
    pub fn store_playhead(&mut self) {
        let sc = self.current_scene();
        let f = self.path.first().map_or(0, |e| e.frame);
        let want = (f > 0).then_some(f);
        if self
            .doc
            .scenes()
            .nth(sc)
            .is_none_or(|t| t.current_frame == want)
        {
            return;
        }
        let dirty = self.dirty;
        let _ = self.mutate(|doc, _| {
            if let Some(t) = doc.timeline_mut(&TimelineRef::Scene(sc)) {
                t.current_frame = want;
            }
            Ok::<(), ()>(())
        });
        self.dirty = dirty;
    }

    /// The document's XMP packet as text, if it has one.
    pub fn xmp_packet(&self) -> Option<String> {
        self.doc
            .other
            .get(ide_model::xmp::PATH)
            .filter(|b| !b.is_empty())
            .and_then(|b| String::from_utf8(b.to_vec()).ok())
    }

    /// File ▸ File Info…'s Description tab as the document's XMP packet has it.
    pub fn file_info(&self) -> ide_model::file_info::Info {
        self.xmp_packet()
            .map(|p| ide_model::file_info::read(&p))
            .unwrap_or_default()
    }

    /// File ▸ File Info…'s OK at `now`: the fields written into the packet (one made first when the
    /// document has none yet, as File ▸ New would have). Not an undoable step, but the document is
    /// changed (legacy 5.5).
    pub fn set_file_info(&mut self, info: &ide_model::file_info::Info, now: &str) {
        use ide_model::{file_info, xmp};
        if self.file_info() == *info {
            return;
        }
        let packet = match self.xmp_packet() {
            Some(p) => p,
            None => {
                let created = self.created.clone().unwrap_or_else(|| now.to_owned());
                let seed = format!(
                    "{now} {}",
                    self.file
                        .as_deref()
                        .map(|f| f.display().to_string())
                        .unwrap_or_default()
                );
                self.xmp_new = !self.xmp_saved;
                xmp::new_packet(&created, now, &xmp::fresh_guid(&seed), xmp::TOOL)
            }
        };
        if let Some(p) = file_info::write(&packet, info) {
            self.put_xmp(p.into_bytes());
        }
    }

    /// Stores `new` as the document's XMP packet (a changed document).
    pub(super) fn put_xmp(&mut self, new: Vec<u8>) {
        let _ = self.mutate(|doc, _| {
            ide_command::unstepped::set_xmp(doc, Some(new));
            Ok::<(), ()>(())
        });
    }

    /// The document as a zipped FLA saved as `<stem>.fla`: its `.xfl` marker named after it.
    pub fn fla_bytes_as(&self, stem: &str) -> Vec<u8> {
        let mut x = self.saved_doc().save();
        x.rename_marker(stem);
        x.to_zip(ide_xfl::zip::DosTime::default())
    }

    /// Writes the document as an uncompressed XFL folder `dir` (its marker `<stem>.xfl`; no
    /// `mimetype`, as legacy 5.5 writes one). Symbol files (`LIBRARY/…xml`) and data files
    /// (`bin/*.dat`) the document no longer has are removed; nothing else in the folder is touched.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_folder(
        &self,
        dir: &std::path::Path,
        stem: &str,
    ) -> Result<(), (std::path::PathBuf, std::io::Error)> {
        let err = |p: &std::path::Path, e: std::io::Error| (p.to_path_buf(), e);
        let mut doc = self.saved_doc();
        if ide_command::library::files_alike(&doc) {
            ide_command::library::part_files_alike(Arc::make_mut(&mut doc));
        }
        let mut x = doc.save();
        x.rename_marker(stem);
        std::fs::create_dir_all(dir).map_err(|e| err(dir, e))?;
        // `DOMDocument.xml` last: if the others can't all be written, it doesn't name them.
        const DOM: &str = "DOMDocument.xml";
        let others = x.files.iter().filter(|(k, _)| *k != DOM);
        // As the disk calls them: on Windows and most Macs `ball.xml` goes into the `Ball.xml`
        // there is, and Windows leaves dots and spaces out at the end of a folder's name.
        let mut written = std::collections::HashSet::new();
        for (k, v) in others.chain(x.files.get_key_value(DOM)) {
            if k == "mimetype" {
                continue;
            }
            let p = dir.join(k);
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| err(d, e))?;
            }
            ide_jsfl::files::write_safely(&p, v).map_err(|e| err(&p, e))?;
            written.extend(std::fs::canonicalize(&p));
        }
        // Files of items that are gone, and another name's marker.
        let mut stale = Vec::new();
        for (key, _) in folder_files(dir)? {
            let gone = !x.files.contains_key(&key);
            let ours = (key.starts_with("LIBRARY/") && key.ends_with(".xml"))
                || (key.starts_with("bin/") && key.ends_with(".dat"))
                || (!key.contains('/') && key.ends_with(".xfl"));
            if gone && ours {
                stale.push(key);
            }
        }
        for k in stale {
            let p = dir.join(&k);
            if std::fs::canonicalize(&p).is_ok_and(|p| written.contains(&p)) {
                continue;
            }
            std::fs::remove_file(&p).map_err(|e| err(&p, e))?;
        }
        Ok(())
    }
}
