//! Finding the machine's fonts (desktop only). The web build gets fonts from the user.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ide_render::fonts::FontDb;

/// Font folders in priority order: `SPLASHCRAFT_FONT_DIRS` (separated like `PATH`), then the
/// user's and the system's font folders.
pub fn font_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("SPLASHCRAFT_FONT_DIRS")
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        if let Some(h) = &home {
            dirs.push(h.join("Library/Fonts"));
        }
        dirs.extend(["/Library/Fonts", "/System/Library/Fonts"].map(PathBuf::from));
    } else if cfg!(windows) {
        if let Some(w) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(w).join("Fonts"));
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(l).join("Microsoft/Windows/Fonts"));
        }
    } else {
        // In a snap, HOME is the snap's own folder: the user's fonts are under the real one.
        let real_home = std::env::var_os("SNAP_REAL_HOME").map(PathBuf::from);
        for h in home.iter().chain(real_home.iter()) {
            dirs.push(h.join(".local/share/fonts"));
            dirs.push(h.join(".fonts"));
        }
        dirs.extend(["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from));
        // In a Flatpak, /usr is the runtime's: the host's own fonts are mounted here.
        if std::env::var_os("FLATPAK_ID").is_some() {
            dirs.extend(["/run/host/fonts", "/run/host/local-fonts"].map(PathBuf::from));
        }
    }
    dirs
}

/// Indexes every font under `dirs`; their bytes load when text first uses them.
pub fn load(dirs: &[PathBuf]) -> FontDb {
    fn walk(dir: &Path, db: &mut FontDb) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, db);
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if matches!(
                ext.as_str(),
                "ttf" | "otf" | "ttc" | "otc" | "dfont" | "rsrc"
            ) && let Ok(b) = std::fs::read(&p)
            {
                let path = p.clone();
                db.add_lazy(b, Arc::new(move || std::fs::read(&path).ok()));
            }
        }
    }
    let mut db = FontDb::new();
    for d in dirs {
        walk(d, &mut db);
    }
    db
}
