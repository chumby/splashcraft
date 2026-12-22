//! Finding FLA documents and their sibling SWFs on disk.

use std::path::{Path, PathBuf};

/// The folders to search when a command is given none: `SPLASHCRAFT_CORPUS`, a path list (as
/// `PATH` is written), its folders relative to the home folder unless absolute.
pub const CORPUS_VAR: &str = "SPLASHCRAFT_CORPUS";

pub fn roots_or_default(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    if !paths.is_empty() {
        return paths;
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let roots: Vec<PathBuf> = std::env::var_os(CORPUS_VAR)
        .map(|v| std::env::split_paths(&v).map(|r| home.join(r)).collect())
        .unwrap_or_default();
    if roots.is_empty() {
        eprintln!("no folders given and {CORPUS_VAR} is not set");
    }
    roots.into_iter().filter(|p| p.exists()).collect()
}

#[derive(Debug, Clone)]
pub enum Doc {
    /// A `.fla` file (ZIP, OLE2 or something else).
    File(PathBuf),
    /// An unpacked XFL folder (contains `DOMDocument.xml` and a `.xfl` file).
    Folder(PathBuf),
}

impl Doc {
    pub fn path(&self) -> &Path {
        match self {
            Doc::File(p) | Doc::Folder(p) => p,
        }
    }
}

/// All documents under `roots`, sorted by path. Skips build output and VCS folders.
pub fn find_docs(roots: &[PathBuf]) -> Vec<Doc> {
    let mut out = Vec::new();
    for r in roots {
        walk(r, &mut out);
    }
    out.sort_by(|a, b| a.path().cmp(b.path()));
    out
}

fn walk(p: &Path, out: &mut Vec<Doc>) {
    let Ok(meta) = std::fs::metadata(p) else {
        return;
    };
    if meta.is_file() {
        if has_ext(p, "fla") {
            out.push(Doc::File(p.to_owned()));
        }
        return;
    }
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if matches!(name, "target" | ".git" | "node_modules") {
        return;
    }
    let Ok(rd) = std::fs::read_dir(p) else { return };
    let mut entries: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    if entries
        .iter()
        .any(|e| e.file_name().is_some_and(|n| n == "DOMDocument.xml"))
        && entries.iter().any(|e| has_ext(e, "xfl"))
    {
        out.push(Doc::Folder(p.to_owned()));
        return;
    }
    for e in entries {
        walk(&e, out);
    }
}

pub fn has_ext(p: &Path, ext: &str) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// The SWF published next to the document: same stem, `.swf`, any case.
pub fn sibling_swf(doc: &Doc) -> Option<PathBuf> {
    let p = doc.path();
    let (dir, stem) = match doc {
        Doc::File(_) => (p.parent()?, p.file_stem()?.to_str()?.to_owned()),
        // An XFL folder publishes next to itself under the folder's name.
        Doc::Folder(_) => (p.parent()?, p.file_name()?.to_str()?.to_owned()),
    };
    let rd = std::fs::read_dir(dir).ok()?;
    rd.filter_map(Result::ok).map(|e| e.path()).find(|e| {
        has_ext(e, "swf")
            && e.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(&stem))
    })
}

/// Reads an unpacked XFL folder into memory.
pub fn read_xfl_folder(dir: &Path) -> std::io::Result<ide_xfl::XflFiles> {
    let mut files = Vec::new();
    fn rec(base: &Path, p: &Path, files: &mut Vec<(String, Vec<u8>)>) -> std::io::Result<()> {
        for e in std::fs::read_dir(p)? {
            let e = e?.path();
            if e.is_dir() {
                rec(base, &e, files)?;
            } else {
                let rel = e
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.push((rel, std::fs::read(&e)?));
            }
        }
        Ok(())
    }
    rec(dir, dir, &mut files)?;
    Ok(ide_xfl::XflFiles::from_files(files))
}

/// SWF header: signature (`FWS`, `CWS`, `ZWS`) and version byte.
pub fn swf_header(p: &Path) -> Option<(String, u8)> {
    use std::io::Read;
    let mut h = [0u8; 4];
    std::fs::File::open(p).ok()?.read_exact(&mut h).ok()?;
    let sig = std::str::from_utf8(&h[..3]).ok()?;
    matches!(sig, "FWS" | "CWS" | "ZWS").then(|| (sig.to_owned(), h[3]))
}
