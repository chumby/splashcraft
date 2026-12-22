//! XFL reader: legacy 5.5 5/5.5 FLA container (a ZIP, or an unpacked folder) and its XML.
//!
//! M0 scope: tolerant ZIP reading and a generic, order-preserving XML tree. The typed
//! document model and the byte-faithful writer come in M1 (PLAN §5).
//!
//! Library code takes bytes, never paths, so it builds and runs on wasm32 (PLAN §3a).

pub mod bitmap;
pub mod cubics;
pub mod edges;
pub mod files;
mod packed;
pub mod shared;
pub mod video;
pub mod xml;
pub mod zip;

use std::collections::BTreeMap;

pub use shared::Shared;
pub use xml::{Element, Node};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a ZIP archive")]
    NotZip,
    #[error("ZIP: {0}")]
    Zip(String),
    #[error("missing {0}")]
    Missing(String),
    #[error("XML in {file}: {msg}")]
    Xml { file: String, msg: String },
}

/// The files of an XFL document, keyed by their `/`-separated path inside the document.
#[derive(Debug, Default, Clone)]
pub struct XflFiles {
    /// Shared by the document's copies (Undo, recovery, publishing) until changed.
    pub files: BTreeMap<String, Shared<Vec<u8>>>,
    /// Package order of entries, directories (`LIBRARY/`) included, as read from a ZIP.
    /// Saving keeps it; files not listed go after it.
    pub order: Vec<String>,
    /// Problems the tolerant ZIP reader worked around (bad central directory, etc.).
    pub warnings: Vec<String>,
    /// Some of the file couldn't be read (in `warnings`): saving over it would lose that.
    pub damaged: bool,
}

impl XflFiles {
    /// Renames the package's `<name>.xfl` marker to `stem` (legacy 5.5 names it after the file it
    /// saves to), in place in the package order.
    pub fn rename_marker(&mut self, stem: &str) {
        let new = format!("{stem}.xfl");
        let Some(old) = self
            .files
            .keys()
            .find(|k| !k.contains('/') && k.to_ascii_lowercase().ends_with(".xfl"))
            .cloned()
        else {
            return;
        };
        if old == new {
            return;
        }
        if let Some(bytes) = self.files.remove(&old) {
            self.files.insert(new.clone(), bytes);
        }
        for o in &mut self.order {
            if *o == old {
                *o = new.clone();
            }
        }
    }

    /// Reads a zipped FLA.
    pub fn from_zip(bytes: &[u8]) -> Result<Self, Error> {
        let archive = zip::read(bytes)?;
        let mut files = BTreeMap::new();
        for entry in archive.entries {
            let file = Shared::new(entry.data);
            // Saving it unchanged needn't compress it again.
            if let Some((crc, deflated)) = entry.packed {
                let deflated = Some(deflated);
                packed::keep(&file, packed::Packed { crc, deflated });
            }
            files.insert(entry.name, file);
        }
        Ok(Self {
            files,
            order: archive.order,
            warnings: archive.warnings,
            damaged: archive.damaged,
        })
    }

    /// Builds from files gathered by the caller (an unpacked XFL folder, a browser upload).
    pub fn from_files(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        Self {
            files: files.into_iter().map(|(k, v)| (k, v.into())).collect(),
            order: Vec::new(),
            warnings: Vec::new(),
            damaged: false,
        }
    }

    /// Writes a zipped FLA (see [`zip::write`]).
    pub fn to_zip(&self, time: zip::DosTime) -> Vec<u8> {
        zip::write_shared(&self.order, &self.files, time)
    }

    /// Every file's path inside the package.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(|f| f.as_slice())
    }

    /// Parses one XML file of the document.
    pub fn xml(&self, path: &str) -> Result<Element, Error> {
        let bytes = self
            .get(path)
            .ok_or_else(|| Error::Missing(path.to_owned()))?;
        xml::parse(bytes).map_err(|msg| Error::Xml {
            file: path.to_owned(),
            msg,
        })
    }

    /// `DOMDocument.xml`, the root of the document.
    pub fn document(&self) -> Result<Element, Error> {
        self.xml("DOMDocument.xml")
    }

    /// Library item files (`LIBRARY/**.xml`), in path order.
    pub fn library_paths(&self) -> impl Iterator<Item = &str> {
        self.files
            .keys()
            .map(String::as_str)
            .filter(|p| p.starts_with("LIBRARY/") && p.ends_with(".xml"))
    }
}

/// True if `bytes` starts like a ZIP archive.
pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}
