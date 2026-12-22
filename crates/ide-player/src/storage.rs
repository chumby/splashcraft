//! Test Movie's local shared objects, as legacy 5.5 keeps them: on disk, so a movie finds what it
//! saved in an earlier run, and named by the object alone (`localhost/<name>.sol`, whatever the
//! SWF's path or the `localPath` asked for), so every movie tested shares one store. Without a
//! folder set ([`set_folder`]), or in the browser, they are kept in memory for the run only.

use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use ruffle_core::backend::storage::{MemoryStorageBackend, StorageBackend};

static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where Test Movie keeps shared objects (SplashCraft's settings folder's `SharedObjects`).
pub fn set_folder(folder: Option<PathBuf>) {
    if let Ok(mut f) = FOLDER.lock() {
        *f = folder;
    }
}

/// The store for a movie at `url` (its path is left out of the objects' names).
pub fn backend(url: &str) -> Box<dyn StorageBackend> {
    let folder = FOLDER.lock().ok().and_then(|f| f.clone());
    match folder {
        Some(dir) if cfg!(not(target_family = "wasm")) => Box::new(DiskStore {
            dir,
            movie_path: movie_path(url),
        }),
        _ => Box::new(Names {
            inner: MemoryStorageBackend::new(),
            movie_path: movie_path(url),
        }),
    }
}

/// The SWF URL's path as Ruffle keys shared objects by it (no leading or trailing `/`).
fn movie_path(url: &str) -> String {
    let path = url::Url::parse(url)
        .map(|u| u.path().to_owned())
        .unwrap_or_default();
    path.trim_matches('/').to_owned()
}

/// `localhost/<a prefix of the movie's path>/<name>` (Ruffle's name for an object) as legacy 5.5
/// names it, `localhost/<name>`; other names unchanged.
fn legacy_name(name: &str, movie_path: &str) -> String {
    let Some(rest) = name.strip_prefix("localhost/") else {
        return name.to_owned();
    };
    // The prefixes Ruffle allows as localPath: the whole path, each folder above, none.
    let mut prefixes = vec![movie_path];
    let mut p = movie_path;
    while let Some(i) = p.rfind('/') {
        p = &p[..i];
        prefixes.push(p);
    }
    prefixes.push("");
    for p in prefixes {
        if let Some(n) = rest.strip_prefix(p).and_then(|r| r.strip_prefix('/')) {
            return format!("localhost/{n}");
        }
    }
    name.to_owned()
}

/// Shared objects in memory, named as legacy 5.5 names them.
struct Names {
    inner: MemoryStorageBackend,
    movie_path: String,
}

impl StorageBackend for Names {
    fn get(&self, name: &str) -> Option<Vec<u8>> {
        self.inner.get(&legacy_name(name, &self.movie_path))
    }

    fn put(&mut self, name: &str, value: &[u8]) -> bool {
        self.inner.put(&legacy_name(name, &self.movie_path), value)
    }

    fn remove_key(&mut self, name: &str) {
        self.inner.remove_key(&legacy_name(name, &self.movie_path));
    }
}

/// Shared objects as `.sol` files in `dir`.
struct DiskStore {
    dir: PathBuf,
    movie_path: String,
}

impl DiskStore {
    /// The file for object `name`; `None` for a name that would leave the folder.
    fn file(&self, name: &str) -> Option<PathBuf> {
        let n = legacy_name(name, &self.movie_path);
        let rel = Path::new(&n);
        rel.components()
            .all(|c| matches!(c, Component::Normal(_)))
            .then(|| self.dir.join(format!("{n}.sol")))
    }
}

impl StorageBackend for DiskStore {
    fn get(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.file(name)?).ok()
    }

    fn put(&mut self, name: &str, value: &[u8]) -> bool {
        let Some(path) = self.file(name) else {
            return false;
        };
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return false;
        }
        std::fs::write(path, value).is_ok()
    }

    fn remove_key(&mut self, name: &str) {
        if let Some(path) = self.file(name) {
            let _ = std::fs::remove_file(path);
        }
    }
}
