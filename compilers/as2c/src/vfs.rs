//! Source providers: where the compiler reads class files and `#include`d files from.

use std::collections::HashMap;
use std::sync::Arc;

/// A read-only file system. Paths use `/` as the separator and are built as class path (or
/// include folder) + relative file name.
pub trait SourceProvider: Send + Sync {
    /// The file's contents, or `None` when it does not exist.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// Whether the file exists.
    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
}

/// The real file system. In a browser build it finds nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct DiskFs;

impl SourceProvider for DiskFs {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let p = std::path::Path::new(path);
        if !p.is_file() {
            return None;
        }
        std::fs::read(p).ok()
    }
    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).is_file()
    }
}

/// Files held in memory (unsaved buffers, scripts taken from a FLA).
#[derive(Clone, Debug, Default)]
pub struct MemoryFs {
    files: HashMap<String, Vec<u8>>,
}

fn normalize(path: &str) -> String {
    let p = path.replace('\\', "/");
    let mut out: Vec<&str> = Vec::new();
    let abs = p.starts_with('/');
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." if out.last().is_some_and(|l| *l != "..") => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    let j = out.join("/");
    if abs { format!("/{j}") } else { j }
}

impl MemoryFs {
    pub fn new() -> Self {
        Self::default()
    }
    /// Adds a file (builder style).
    pub fn with(mut self, path: impl AsRef<str>, contents: impl AsRef<[u8]>) -> Self {
        self.insert(path, contents);
        self
    }
    pub fn insert(&mut self, path: impl AsRef<str>, contents: impl AsRef<[u8]>) {
        self.files
            .insert(normalize(path.as_ref()), contents.as_ref().to_vec());
    }
    pub fn remove(&mut self, path: &str) {
        self.files.remove(&normalize(path));
    }
}

impl SourceProvider for MemoryFs {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(&normalize(path)).cloned()
    }
}

/// Several providers: the first that has a file wins.
#[derive(Clone, Default)]
pub struct Layered {
    layers: Vec<Arc<dyn SourceProvider>>,
}

impl std::fmt::Debug for Layered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layered")
            .field("layers", &self.layers.len())
            .finish()
    }
}

impl Layered {
    pub fn new(layers: Vec<Arc<dyn SourceProvider>>) -> Self {
        Layered { layers }
    }
}

impl SourceProvider for Layered {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.layers.iter().find_map(|l| l.read(path))
    }
    fn exists(&self, path: &str) -> bool {
        self.layers.iter().any(|l| l.exists(path))
    }
}

/// Joins a folder and a relative path.
pub fn join(dir: &str, rel: &str) -> String {
    let drive = matches!(rel.as_bytes(), [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic());
    if dir.is_empty() || rel.starts_with('/') || drive {
        rel.to_string()
    } else if dir.ends_with('/') {
        format!("{dir}{rel}")
    } else {
        format!("{dir}/{rel}")
    }
}

/// The folder part of a path ("" when there is none).
pub fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[..i],
        None => "",
    }
}

/// How a source file without a byte-order mark is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceEncoding {
    /// UTF-8 (legacy 5.5's "UTF-8" default-encoding preference).
    #[default]
    Utf8,
    /// The Mac system encoding.
    MacRoman,
    /// The Western Windows system encoding.
    Windows1252,
}

/// Decodes source bytes with a byte-order mark, or else in the given encoding.
pub fn decode_source_with(d: &[u8], enc: SourceEncoding) -> String {
    let has_bom = d.starts_with(&[0xEF, 0xBB, 0xBF])
        || d.starts_with(&[0xFF, 0xFE])
        || d.starts_with(&[0xFE, 0xFF]);
    match enc {
        _ if has_bom => decode_source(d),
        SourceEncoding::Utf8 => decode_source(d),
        SourceEncoding::MacRoman => crate::encoding::decode(d, &crate::encoding::MAC_ROMAN),
        SourceEncoding::Windows1252 => crate::encoding::decode(d, &crate::encoding::CP1252),
    }
}

/// Decodes source bytes: UTF-8 (with or without BOM), UTF-16 with BOM, or Latin-1 when the
/// bytes are not valid UTF-8.
pub fn decode_source(d: &[u8]) -> String {
    if let Some(r) = d.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(r).into_owned();
    }
    if d.len() >= 2 && (d[..2] == [0xFF, 0xFE] || d[..2] == [0xFE, 0xFF]) {
        let le = d[0] == 0xFF;
        let u: Vec<u16> = d[2..]
            .chunks(2)
            .map(|c| {
                let (a, b) = (c[0], *c.get(1).unwrap_or(&0));
                if le {
                    u16::from_le_bytes([a, b])
                } else {
                    u16::from_be_bytes([a, b])
                }
            })
            .collect();
        return String::from_utf16_lossy(&u);
    }
    match std::str::from_utf8(d) {
        Ok(s) => s.to_string(),
        Err(_) => d.iter().map(|&b| b as char).collect(),
    }
}
