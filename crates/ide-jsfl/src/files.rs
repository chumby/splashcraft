//! `FLfile`'s calls beyond read, write, exists and createFolder: `listFolder`, `copy`, `remove`,
//! `getSize`, `getModificationDate` / `getCreationDate` (legacy 5.5's form: the seconds since 1970
//! as hexadecimal text), `uriToPlatformPath` / `platformPathToURI`. They go through the
//! [`Host`](crate::Host), so a browser host can refuse them.

use boa_engine::{Context, JsResult, JsString, JsValue};

use crate::{arg_string, with_state};

/// A file's or folder's facts the host gives (`FLfile.getSize`, the dates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FileInfo {
    pub size: u64,
    /// Seconds since 1970.
    pub modified: u64,
    pub created: u64,
    pub is_dir: bool,
    /// Read-only (locked, on the Mac).
    pub read_only: bool,
    /// Hidden (a name starting with "." outside Windows).
    pub hidden: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub use ide_xfl::files::write_safely;

/// What `fl.browseForFileURL` / `browseForFolderURL` asks for: legacy 5.5 shows the system's Open
/// dialog for "open" and "select" (the same, an Open button), its Save dialog for "save" (starting
/// at "untitled", asking before replacing a file but writing nothing), and "Choose a Folder" with
/// the description for a folder; each starts in the folder last browsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Browse {
    pub kind: BrowseKind,
    /// The dialog's title (a file) or the description shown in it (a folder); may be empty.
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseKind {
    Open,
    Save,
    Folder,
    /// `fl.saveDocumentAs`: File ▸ Save As for a document, `title` its name.
    SaveDocument,
    /// `document.exportSWF()` or `exportPNG()` without a file: File ▸ Export ▸ Export Movie's
    /// dialog, `title` the file's name.
    ExportMovie,
}

/// `__browse(kind, title)`: "open", "select", "save", "folder", "document" or "movie"; the chosen file's or
/// folder's URI (`null` when cancelled).
pub fn host_browse(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let kind = match arg_string(args, 0, ctx)?.as_str() {
        "save" => BrowseKind::Save,
        "folder" => BrowseKind::Folder,
        "document" => BrowseKind::SaveDocument,
        "movie" => BrowseKind::ExportMovie,
        _ => BrowseKind::Open,
    };
    let title = match args.get(1) {
        Some(v) if !v.is_undefined() && !v.is_null() => arg_string(args, 1, ctx)?,
        _ => String::new(),
    };
    let req = Browse { kind, title };
    Ok(match with_state(|s| s.host.browse(&req)).flatten() {
        Some(p) => JsValue::from(JsString::from(crate::publishing::path_to_uri(&p).as_str())),
        None => JsValue::null(),
    })
}

/// Whether file name `name` matches a `listFolder` mask (`*` and `?` wildcards).
pub fn matches(mask: &str, name: &str) -> bool {
    fn go(m: &[char], n: &[char]) -> bool {
        match (m.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&m[1..], n) || (!n.is_empty() && go(m, &n[1..])),
            (Some('?'), Some(_)) => go(&m[1..], &n[1..]),
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b) && go(&m[1..], &n[1..]),
            _ => false,
        }
    }
    let m: Vec<char> = mask.chars().collect();
    let n: Vec<char> = name.chars().collect();
    go(&m, &n)
}

fn json(v: serde_json::Value) -> JsValue {
    JsValue::from(JsString::from(v.to_string().as_str()))
}

/// `__listFolder(uri, which)`: the names in a folder (a last part with `*` or `?` filters
/// them), `which` "files" or "directories" to keep only those; JSON, `null` when it can't
/// be read.
pub fn host_list_folder(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let which = arg_string(args, 1, ctx)?;
    let (folder, mask) = match uri.rsplit_once('/') {
        Some((d, m)) if m.contains(['*', '?']) => (d.to_owned(), Some(m.to_owned())),
        _ => (uri.trim_end_matches('/').to_owned(), None),
    };
    let list = with_state(|s| s.host.list_folder(&folder)).flatten();
    Ok(match list {
        None => JsValue::null(),
        Some(entries) => {
            let names: Vec<String> = entries
                .into_iter()
                .filter(|(_, dir)| match which.as_str() {
                    "files" => !dir,
                    "directories" => *dir,
                    _ => true,
                })
                .map(|(n, _)| n)
                .filter(|n| mask.as_deref().is_none_or(|m| matches(m, n)))
                .collect();
            json(serde_json::json!(names))
        }
    })
}

/// `__remove(uri)`: a file, or a folder and everything in it.
pub fn host_remove(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    Ok(JsValue::from(
        with_state(|s| s.host.remove(&uri)).unwrap_or(false),
    ))
}

/// `__copy(from, to)`: false when `to` exists already, as in legacy 5.5.
pub fn host_copy(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let from = arg_string(args, 0, ctx)?;
    let to = arg_string(args, 1, ctx)?;
    let ok = with_state(|s| {
        if s.host.exists(&to) {
            return false;
        }
        match s.host.read(&from) {
            Some(b) => s.host.write(&to, &b, false),
            None => false,
        }
    })
    .unwrap_or(false);
    Ok(JsValue::from(ok))
}

/// `__fileInfo(uri)`: `{size, modified, created, isDir}` as JSON, `null` if there's none.
pub fn host_file_info(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    Ok(match with_state(|s| s.host.file_info(&uri)).flatten() {
        None => JsValue::null(),
        Some(i) => json(serde_json::json!({
            "size": i.size,
            "modified": i.modified,
            "created": i.created,
            "isDir": i.is_dir,
            "readOnly": i.read_only,
            "hidden": i.hidden,
        })),
    })
}

/// `__setAttributes(uri, attrs)`: `FLfile.setAttributes`.
pub fn host_set_attributes(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    let attrs = arg_string(args, 1, ctx)?;
    Ok(JsValue::from(
        with_state(|s| s.host.set_attributes(&uri, &attrs)).unwrap_or(false),
    ))
}

/// `__uriToPath(uri)` and `__pathToUri(path)`.
pub fn host_uri_to_path(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let uri = arg_string(args, 0, ctx)?;
    Ok(JsValue::from(JsString::from(
        crate::uri_to_path(&uri).as_str(),
    )))
}

pub fn host_path_to_uri(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let path = arg_string(args, 0, ctx)?;
    Ok(JsValue::from(JsString::from(
        crate::publishing::path_to_uri(&path).as_str(),
    )))
}

/// `__scriptURI()`: the running script's file, if the host knows it.
pub fn host_script_uri(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let u = with_state(|s| s.host.script_uri())
        .flatten()
        .unwrap_or_default();
    Ok(JsValue::from(JsString::from(u.as_str())))
}

#[cfg(test)]
mod tests {
    #[test]
    fn masks() {
        assert!(super::matches("*.fla", "a.FLA"));
        assert!(super::matches("a?c.*", "abc.jsfl"));
        assert!(!super::matches("*.fla", "a.flax"));
    }
}
