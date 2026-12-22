//! Library items' source paths (`sourceExternalFilepath`) as legacy 5.5 writes them:
//! - an import records the file's absolute path, and the first save of a new document and
//!   a plain Save write the paths as they are;
//! - Save As of a document that already had a file (saved or opened) rewrites every sound's
//!   and bitmap's path relative to the new FLA's folder, wherever the file is: `./s.wav`,
//!   `./sub/c.wav`, `../p.wav`, `../../d/s.wav`. Later saves keep them relative.
//!
//! Paths use `/`; a relative one is read against the FLA's folder. A Windows path keeps its drive
//! (`C:/d/s.wav`) or server (`//server/share/s.wav`); on another drive than the FLA's it stays
//! absolute.

use std::borrow::Cow;

use ide_model::Document;

/// `path` (as stored) as an absolute path, a relative one taken from `fla_dir`.
pub fn resolve(path: &str, fla_dir: &str) -> String {
    if !is_relative(path) {
        return path.to_owned();
    }
    let fla_dir = slashes(fla_dir);
    let (root, dir) = split_root(&fla_dir);
    let mut parts: Vec<&str> = components(dir);
    for c in path.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    format!("{}/{}", root.unwrap_or_default(), parts.join("/"))
}

/// `abs` (an absolute path) relative to the folder `dir`, as legacy 5.5 writes it: `./` before a
/// path inside the folder, `../` for each level up. `abs` itself when it is on another drive.
pub fn relative(abs: &str, dir: &str) -> String {
    let (abs, dir) = (slashes(abs), slashes(dir));
    let ((a_root, a), (d_root, d)) = (split_root(&abs), split_root(&dir));
    let windows = a_root.is_some_and(|r| !r.is_empty());
    let same = |x: &str, y: &str| x == y || (windows && x.to_lowercase() == y.to_lowercase());
    if !same(a_root.unwrap_or_default(), d_root.unwrap_or_default()) {
        return abs.into_owned();
    }
    let (a, d) = (components(a), components(d));
    let common = (a.iter().zip(&d)).take_while(|(x, y)| same(x, y)).count();
    let up = d.len() - common;
    let rest = a[common..].join("/");
    if up == 0 {
        format!("./{rest}")
    } else {
        format!("{}{rest}", "../".repeat(up))
    }
}

/// Save As from `old_dir` (the folder of the document's file, `None` for a document never
/// saved) to `new_dir`: the sounds' and bitmaps' source paths relative to `new_dir`.
/// Returns whether anything changed. A path on another drive, or of another system, is left as
/// it is.
pub fn rebase(doc: &mut Document, old_dir: Option<&str>, new_dir: &str) -> bool {
    let Some(old_dir) = old_dir else {
        return false;
    };
    let Some(media) = doc.dom.media.as_mut() else {
        return false;
    };
    let mut changed = false;
    for it in media.iter_mut() {
        if !matches!(it.kind.as_str(), "DOMSoundItem" | "DOMBitmapItem") {
            continue;
        }
        let Some(p) = it.source_external_filepath.as_deref() else {
            continue;
        };
        let abs = resolve(p, old_dir);
        let root = |p: &str| split_root(&slashes(p)).0.map(str::to_lowercase);
        if root(&abs).is_none() || root(&abs) != root(new_dir) {
            continue;
        }
        let rel = relative(&abs, new_dir);
        if rel != p {
            it.source_external_filepath = Some(rel);
            changed = true;
        }
    }
    changed
}

fn is_relative(p: &str) -> bool {
    p == "." || p == ".." || p.starts_with("./") || p.starts_with("../")
}

/// `p` with `/` when it is a Windows path (elsewhere a `\\` can be part of a name).
fn slashes(p: &str) -> Cow<'_, str> {
    let drive = matches!(p.as_bytes(), [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic());
    if p.contains('\\') && (drive || p.starts_with("\\\\")) {
        Cow::Owned(p.replace('\\', "/"))
    } else {
        Cow::Borrowed(p)
    }
}

/// An absolute path's root and the rest: `C:`, `//server/share`, or nothing for `/…`. `None`
/// for one that isn't absolute.
fn split_root(p: &str) -> (Option<&str>, &str) {
    if let [d, b':', b'/', ..] = p.as_bytes()
        && d.is_ascii_alphabetic()
    {
        return (Some(&p[..2]), &p[2..]);
    }
    if let Some(rest) = p.strip_prefix("//")
        && !rest.starts_with('/')
    {
        let end = (rest.match_indices('/').nth(1)).map_or(p.len(), |(i, _)| i + 2);
        return (Some(&p[..end]), &p[end..]);
    }
    if p.starts_with('/') {
        return (Some(""), p);
    }
    (None, p)
}

fn components(p: &str) -> Vec<&str> {
    p.split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const J: &str = "/Users/me/work/relp";

    /// The probe's Save As results (`b.fla`, `e.fla`, `o/x/f.fla`).
    #[test]
    fn relative_as_legacy() {
        let cases = [
            ("d", "d/s.wav", "./s.wav"),
            ("d", "d/sub/c.wav", "./sub/c.wav"),
            ("d", "p.wav", "../p.wav"),
            ("d", "o/o.wav", "../o/o.wav"),
            ("", "d/sub/c.wav", "./d/sub/c.wav"),
            ("", "p.png", "./p.png"),
            ("o/x", "o/o.wav", "../o.wav"),
            ("o/x", "d/s.wav", "../../d/s.wav"),
        ];
        for (dir, file, want) in cases {
            let dir = format!("{J}/{dir}");
            let abs = format!("{J}/{file}");
            assert_eq!(
                relative(&abs, dir.trim_end_matches('/')),
                want,
                "{file} from {dir}"
            );
            assert_eq!(resolve(want, &dir), abs);
        }
    }

    #[test]
    fn absolute_kept() {
        assert_eq!(resolve("/a/b.wav", "/x"), "/a/b.wav");
        assert_eq!(resolve("C:\\a\\b.wav", "/x"), "C:\\a\\b.wav");
    }
}
