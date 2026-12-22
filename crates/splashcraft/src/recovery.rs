#![cfg_attr(target_arch = "wasm32", allow(dead_code))]
//! Auto-Recovery as legacy 5.5 does it: every so many minutes (Preferences ▸ General) a copy of
//! each changed document is written, the bytes Save would write under the copy's name:
//!
//! - a saved document's beside its file, `RECOVER_<file name>`;
//! - an untitled one's in the settings folder, `RECOVER_<name>_<YYYYMMDDhhmmss>.fla` (local
//!   time of writing);
//! - every copy's full path a line of `AutoRecoverFilenames.txt` in the settings folder.
//!
//! Saving keeps the copy; closing the document deletes it and takes it off the list. Copies left by
//! a crash stay where they are (legacy 5.5 doesn't reopen them).

use std::path::{Path, PathBuf};

/// What the program left when it ended by an error of its own, in the settings folder: read,
/// told and deleted at the next start.
pub const CRASH: &str = "crash.txt";

/// The last panic's message and place, for [`CRASH`].
static PANIC: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Keeps each panic's message for [`crash_text`]; what was done with it goes on.
pub fn keep_panics() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(mut p) = PANIC.lock() {
            *p = info.to_string();
        }
        before(info);
    }));
}

/// [`CRASH`]'s text after the copies `copies` were written, and not for the documents
/// `failed`.
pub fn crash_text(copies: &[PathBuf], failed: &[String]) -> String {
    let mut t = String::from("SplashCraft ended because of an error in the program.\n");
    if !copies.is_empty() {
        t.push_str("\nThe changed documents were saved as they were then, in:\n");
        for c in copies {
            t.push_str(&format!("{}\n", c.display()));
        }
    }
    if !failed.is_empty() {
        t.push_str("\nThese couldn't be saved:\n");
        for f in failed {
            t.push_str(&format!("{f}\n"));
        }
    }
    if let Ok(p) = PANIC.lock()
        && !p.is_empty()
    {
        t.push_str(&format!("\nThe error: {p}\n"));
    }
    t
}

/// The list of the copies written, in the settings folder.
pub const LIST: &str = "AutoRecoverFilenames.txt";

/// Where document `name` (with its file, if saved) has its copy; `stamp` is the local time,
/// `YYYYMMDDhhmmss`, for an untitled document. `None`: no settings folder for an untitled
/// one.
pub fn copy_path(
    file: Option<&Path>,
    name: &str,
    stamp: &str,
    settings: Option<&Path>,
) -> Option<PathBuf> {
    match file {
        Some(f) => {
            // A folder document's path is its marker inside the folder: the copy goes beside
            // the folder.
            let (dir, base) = if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("xfl")) {
                let folder = f.parent()?;
                (
                    folder.parent()?,
                    format!("{}.fla", folder.file_name()?.to_string_lossy()),
                )
            } else {
                (f.parent()?, f.file_name()?.to_string_lossy().into_owned())
            };
            Some(dir.join(format!("RECOVER_{base}")))
        }
        None => Some(settings?.join(format!("RECOVER_{name}_{stamp}.fla"))),
    }
}

/// The list file's text: each copy's path and a line feed.
pub fn list_text(copies: &[PathBuf]) -> String {
    copies
        .iter()
        .map(|p| format!("{}\n", p.display()))
        .collect()
}

/// The copies written for open documents, by their id (`window_group`).
#[derive(Debug, Default)]
pub struct Copies {
    /// (document id, the copy's path, a hash of the bytes written).
    pub written: Vec<(u64, PathBuf, u64)>,
}

impl Copies {
    /// Writes document `id`'s copy to `path` (deleting its earlier copy elsewhere), unless
    /// the same bytes are there already.
    pub fn write(&mut self, id: u64, path: PathBuf, bytes: &[u8]) -> std::io::Result<()> {
        let hash = hash(bytes);
        let old = self.written.iter().position(|w| w.0 == id);
        if let Some(k) = old
            && self.written[k].1 == path
            && self.written[k].2 == hash
        {
            return Ok(());
        }
        crate::write_file(&path, bytes)?;
        // The earlier copy goes once the new one is whole.
        if let Some(k) = old {
            let (_, was, _) = self.written.remove(k);
            if was != path {
                let _ = std::fs::remove_file(was);
            }
        }
        self.written.push((id, path, hash));
        Ok(())
    }

    /// Whether document `id`'s copy is written with the same bytes (none due).
    pub fn has(&self, id: u64, bytes: &[u8]) -> bool {
        let h = hash(bytes);
        self.written.iter().any(|w| w.0 == id && w.2 == h)
    }

    /// Deletes the copies of documents not in `open`; whether any went.
    pub fn keep_only(&mut self, open: &[u64]) -> bool {
        let before = self.written.len();
        self.written.retain(|w| {
            let keep = open.contains(&w.0);
            if !keep {
                let _ = std::fs::remove_file(&w.1);
            }
            keep
        });
        self.written.len() != before
    }

    /// Writes the list of copies into `settings`.
    pub fn write_list(&self, settings: &Path) {
        let paths: Vec<PathBuf> = self.written.iter().map(|w| w.1.clone()).collect();
        let _ = std::fs::create_dir_all(settings);
        let _ = crate::write_file(settings.join(LIST), list_text(&paths));
    }
}

fn hash(b: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_as_legacy() {
        let cfg = Path::new("/cfg");
        assert_eq!(
            copy_path(Some(Path::new("/w/saved.fla")), "saved.fla", "x", Some(cfg)),
            Some(PathBuf::from("/w/RECOVER_saved.fla"))
        );
        assert_eq!(
            copy_path(None, "Untitled-50", "20261203141206", Some(cfg)),
            Some(PathBuf::from("/cfg/RECOVER_Untitled-50_20261203141206.fla"))
        );
        assert_eq!(
            copy_path(Some(Path::new("/w/doc/doc.xfl")), "doc", "x", Some(cfg)),
            Some(PathBuf::from("/w/RECOVER_doc.fla"))
        );
        assert_eq!(
            list_text(&[PathBuf::from("/a/RECOVER_x.fla"), PathBuf::from("/b/c.fla")]),
            "/a/RECOVER_x.fla\n/b/c.fla\n"
        );
    }

    #[test]
    fn copies_written_and_closed() {
        let dir = std::env::temp_dir().join(format!("splashcraft-recover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = Copies::default();
        let a = dir.join("RECOVER_a_1.fla");
        c.write(1, a.clone(), b"one").unwrap();
        assert!(c.has(1, b"one") && !c.has(1, b"two"));
        // A later copy under a new name replaces the first.
        let b = dir.join("RECOVER_a_2.fla");
        c.write(1, b.clone(), b"two").unwrap();
        assert!(!a.exists() && b.exists());
        // One that can't be written leaves the earlier copy.
        assert!(c.write(1, dir.join("none/c.fla"), b"three").is_err());
        assert!(b.exists() && c.has(1, b"two"));
        c.write_list(&dir);
        assert_eq!(
            std::fs::read_to_string(dir.join(LIST)).unwrap(),
            format!("{}\n", b.display())
        );
        // Closed: deleted and off the list.
        assert!(c.keep_only(&[]));
        c.write_list(&dir);
        assert!(!b.exists());
        assert_eq!(std::fs::read_to_string(dir.join(LIST)).unwrap(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
