//! The reference manuals in `manuals/`: which there are, their pages in order ([`read`]), and
//! the web pages made of them ([`site`]). The app's Manuals panel uses the same order and the
//! same heading anchors ([`slug`]).

pub mod code;
pub mod site;

use std::path::{Path, PathBuf};

/// The manuals' folders, in the order they are listed.
pub const ORDER: [&str; 7] = [
    "as2-language",
    "as3-language",
    "as2-classes",
    "as3-classes",
    "jsfl",
    "avm1",
    "avm2",
];

#[derive(Debug, Clone)]
pub struct Page {
    /// `types.md`.
    pub name: String,
    pub file: PathBuf,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Manual {
    pub folder: String,
    /// `index.md` first, then the pages in the order it links to them.
    pub pages: Vec<Page>,
}

/// The manuals in `root`. A folder without an `index.md` is left out.
pub fn read(root: &Path) -> std::io::Result<Vec<Manual>> {
    let mut out = Vec::new();
    for folder in ORDER {
        let dir = root.join(folder);
        let Ok(index) = std::fs::read_to_string(dir.join("index.md")) else {
            continue;
        };
        let mut names = vec!["index.md".to_owned()];
        for link in index.split("](").skip(1) {
            let to = link.split([')', '#']).next().unwrap_or("");
            if to.ends_with(".md") && !to.contains('/') && !names.iter().any(|p| p == to) {
                names.push(to.to_owned());
            }
        }
        let mut pages = Vec::new();
        for name in names {
            let file = dir.join(&name);
            let text = std::fs::read_to_string(&file)
                .map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", file.display())))?;
            pages.push(Page { name, file, text });
        }
        out.push(Manual {
            folder: folder.to_owned(),
            pages,
        });
    }
    Ok(out)
}

/// The first line's heading.
pub fn title(md: &str) -> &str {
    let first = md.lines().next().unwrap_or("");
    first.trim_start_matches('#').trim()
}

/// A heading's anchor, as GitHub makes them: lower case, spaces to `-`, punctuation dropped.
pub fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}
