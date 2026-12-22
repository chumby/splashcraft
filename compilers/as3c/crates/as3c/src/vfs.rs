//! Source providers (the virtual file system, requirements §2.2).
//!
//! The compiler never touches the disk directly. It asks a [`SourceProvider`] for sources, SWCs
//! and directory listings. [`DiskFs`] reads the real file system; [`MemoryFs`] holds unsaved
//! editor buffers and scripts taken from a FLA; [`Layered`] tries several providers in order.

use std::collections::BTreeMap;
use std::sync::Arc;

pub trait SourceProvider: Send + Sync {
    /// Contents of the file at `path`, or `None` if it is not a readable file.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// Names of the entries directly inside `dir`, or `None` if it is not a directory.
    fn list_dir(&self, dir: &str) -> Option<Vec<String>>;
}

/// The real file system.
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

    fn list_dir(&self, dir: &str) -> Option<Vec<String>> {
        let d = if dir.is_empty() { "." } else { dir };
        let rd = std::fs::read_dir(d).ok()?;
        Some(rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
    }
}

/// Normalize a path: `\` becomes `/`, and empty and `.` segments are dropped. A leading `/` is
/// kept; `..` is kept as is.
pub fn normalize(path: &str) -> String {
    let p = path.replace('\\', "/");
    let abs = p.starts_with('/');
    let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    let j = parts.join("/");
    if abs { format!("/{j}") } else { j }
}

/// Files held in memory, keyed by normalized path. Directories exist implicitly as prefixes.
#[derive(Clone, Debug, Default)]
pub struct MemoryFs {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemoryFs {
    pub fn new() -> MemoryFs {
        MemoryFs::default()
    }

    pub fn insert(&mut self, path: &str, data: impl Into<Vec<u8>>) {
        self.files.insert(normalize(path), data.into());
    }

    pub fn remove(&mut self, path: &str) -> Option<Vec<u8>> {
        self.files.remove(&normalize(path))
    }

    pub fn with(mut self, path: &str, data: impl Into<Vec<u8>>) -> MemoryFs {
        self.insert(path, data);
        self
    }
}

impl SourceProvider for MemoryFs {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(&normalize(path)).cloned()
    }

    fn list_dir(&self, dir: &str) -> Option<Vec<String>> {
        let d = normalize(dir);
        let prefix = if d.is_empty() { String::new() } else { format!("{d}/") };
        let mut out: Vec<String> = Vec::new();
        for k in self.files.keys() {
            if let Some(rest) = k.strip_prefix(&prefix) {
                let name = rest.split('/').next().unwrap_or(rest).to_string();
                if out.last() != Some(&name) && !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        if out.is_empty() && !d.is_empty() { None } else { Some(out) }
    }
}

/// Tries each provider in order; the first that has the file wins. Directory listings are merged.
#[derive(Clone, Default)]
pub struct Layered {
    layers: Vec<Arc<dyn SourceProvider>>,
}

impl std::fmt::Debug for Layered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Layered({} layers)", self.layers.len())
    }
}

impl Layered {
    pub fn new(layers: Vec<Arc<dyn SourceProvider>>) -> Layered {
        Layered { layers }
    }
}

impl SourceProvider for Layered {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.layers.iter().find_map(|l| l.read(path))
    }

    fn list_dir(&self, dir: &str) -> Option<Vec<String>> {
        let mut found = false;
        let mut out: Vec<String> = Vec::new();
        for l in &self.layers {
            if let Some(names) = l.list_dir(dir) {
                found = true;
                for n in names {
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
        }
        found.then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_fs_lists_and_layers() {
        let mem = MemoryFs::new().with("src/a/B.as", "x").with("src/C.as", "y");
        assert_eq!(mem.list_dir("src").unwrap(), vec!["C.as".to_string(), "a".to_string()]);
        assert_eq!(mem.read("./src//C.as").unwrap(), b"y");
        let top = MemoryFs::new().with("src/C.as", "z");
        let l = Layered::new(vec![Arc::new(top), Arc::new(mem)]);
        assert_eq!(l.read("src/C.as").unwrap(), b"z");
        assert_eq!(l.list_dir("src").unwrap().len(), 2);
    }
}
