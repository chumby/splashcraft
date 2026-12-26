//! The web pages: links that lead somewhere, well-formed pages, nothing left out.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../manuals")
}

fn site() -> HashMap<String, String> {
    manuals::site::files(&manuals::read(&root()).unwrap(), "https://example.org/m/")
        .into_iter()
        .filter_map(|(n, b)| Some((n, String::from_utf8(b).ok()?)))
        .collect()
}

/// The values of attribute `name` in `html`.
fn values<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let start = format!(" {name}=\"");
    html.split(&start)
        .skip(1)
        .filter_map(|p| p.split('"').next())
        .collect()
}

/// Every folder in `manuals/` is listed, and is on the first page.
#[test]
fn every_manual_is_there() {
    let site = site();
    let folders: Vec<_> = std::fs::read_dir(root())
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    assert_eq!(folders.len(), manuals::ORDER.len());
    for f in folders {
        assert!(manuals::ORDER.contains(&f.as_str()), "{f} isn't in ORDER");
        let to = format!("{f}/index.html");
        assert!(
            values(&site["index.html"], "href").contains(&to.as_str()),
            "{f}"
        );
    }
}

#[test]
fn links_lead_somewhere() {
    let site = site();
    let mut ids: HashMap<&str, HashSet<&str>> = HashMap::new();
    for (name, html) in site.iter().filter(|(n, _)| n.ends_with(".html")) {
        let all = values(html, "id");
        let once: HashSet<&str> = all.iter().copied().collect();
        assert_eq!(all.len(), once.len(), "{name} has an id twice");
        ids.insert(name, once);
    }
    let mut wrong = Vec::new();
    let mut n = 0;
    for (name, html) in site.iter().filter(|(n, _)| n.ends_with(".html")) {
        for to in values(html, "href").into_iter().chain(values(html, "src")) {
            // The pages about the program, one level up, aren't made here.
            if to.contains("://") || to == "../" || to == "../../" {
                continue;
            }
            n += 1;
            let (file, id) = to.split_once('#').unwrap_or((to, ""));
            let folder = name.rsplit_once('/').map_or("", |(f, _)| f);
            let file = if file.is_empty() {
                name.clone()
            } else if let Some(f) = file.strip_prefix("../") {
                f.to_owned()
            } else if folder.is_empty() {
                file.to_owned()
            } else {
                format!("{folder}/{file}")
            };
            let there = file == "icon.png" || site.contains_key(&file);
            if !there || !id.is_empty() && !ids[file.as_str()].contains(id) {
                wrong.push(format!("{name}: {to}"));
            }
        }
    }
    assert!(n > 5000, "only {n} links");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The search index knows where a name is explained.
#[test]
fn names_are_found() {
    let site = site();
    let line = |page: &str| {
        let start = format!("[\"{page}\"");
        let mut all = site["words.js"].lines();
        all.find(|l| l.starts_with(&start)).unwrap().to_owned()
    };
    for (page, name) in [
        ("as2-classes/functions.html", " gotoandplay "),
        ("avm2/instructions.html", " lookupswitch "),
    ] {
        assert!(line(page).contains(name), "{page}: {name}");
    }
}

/// Every element is closed in its turn, and there is one title.
#[test]
fn pages_are_well_formed() {
    const EMPTY: [&str; 7] = ["meta", "link", "img", "input", "br", "hr", "!DOCTYPE"];
    for (name, html) in site().iter().filter(|(n, _)| n.ends_with(".html")) {
        let mut open: Vec<&str> = Vec::new();
        for part in html.split('<').skip(1) {
            let tag = part.split('>').next().unwrap();
            let word = tag.split([' ', '\n']).next().unwrap();
            if let Some(end) = word.strip_prefix('/') {
                assert_eq!(open.pop(), Some(end), "{name}: </{end}>");
            } else if !EMPTY.contains(&word) {
                open.push(word);
            }
        }
        assert!(open.is_empty(), "{name}: {open:?} not closed");
        assert_eq!(html.matches("<h1").count(), 1, "{name}");
        assert!(
            !html.contains("name=\"description\" content=\"\""),
            "{name}: no description"
        );
    }
}
