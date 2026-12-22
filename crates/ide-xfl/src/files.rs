//! Writing files of the user's (desktop).

/// Writes `data` to `path` so that a failure part-way (a full disk, a crash) leaves the file that
/// was there as it was: into a new file beside it, which then takes its place. A read-only file is
/// refused. Where no file may be made beside it, `path` itself is written, as legacy 5.5 does in a
/// folder it may not change.
pub fn write_safely(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    if cfg!(target_arch = "wasm32") {
        return std::fs::write(path, data);
    }
    // Through a link, the file it names.
    let to = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let old = std::fs::metadata(&to).ok();
    if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    // Not a plain file (a device, a pipe): written as it is.
    if old.as_ref().is_some_and(|m| !m.is_file()) {
        return std::fs::write(&to, data);
    }
    let Some(dir) = to.parent() else {
        return std::fs::write(&to, data);
    };
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!(".splashcraft-{}-{n}.tmp", std::process::id()));
    let mut f = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return std::fs::write(&to, data);
        }
        // (A full disk: the file that is there isn't touched.)
        Err(e) => return Err(e),
    };
    let done = f
        .write_all(data)
        .and_then(|()| f.sync_all())
        .and_then(|()| {
            drop(f);
            if let Some(m) = old {
                std::fs::set_permissions(&tmp, m.permissions())?;
            }
            std::fs::rename(&tmp, &to)
        });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}
