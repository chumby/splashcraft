//! Library items whose names files can't have: kept through every change, saved and opened again.

use ide_command::symbol::Kind;
use ide_command::{apply, library as L};
use ide_model::Document;

fn reopened(d: &Document) -> Document {
    Document::load(&d.save()).unwrap()
}

/// Each symbol's name, and whether its file and its `<Include>` go together.
fn symbols(d: &Document) -> Vec<(String, bool)> {
    let includes = d.dom.symbols.iter().flat_map(|l| l.iter());
    let hrefs: Vec<String> = includes.filter_map(|i| i.href.clone()).collect();
    assert_eq!(hrefs.len(), d.symbols.len(), "{hrefs:?}");
    d.symbols
        .iter()
        .map(|(k, s)| {
            let file = k.strip_prefix("LIBRARY/").unwrap();
            (
                s.item.name.clone().unwrap(),
                hrefs.iter().any(|h| h == file),
            )
        })
        .collect()
}

/// Older versions write two digits; the item is found by its file.
#[test]
fn names_of_older_versions() {
    let mut d = Document::new_blank("t");
    let (c, _) = L::new_symbol(&d, Some("a<b"), Kind::MovieClip, 5).unwrap();
    apply(&mut d, &c).unwrap();
    let mut x = d.save();
    let file = x.files.remove("LIBRARY/a&#060b.xml").unwrap();
    x.files.insert("LIBRARY/a&#60b.xml".into(), file);
    let dom = String::from_utf8(x.get("DOMDocument.xml").unwrap().to_vec()).unwrap();
    let dom = dom.replace("a&amp;#060b", "a&amp;#60b");
    x.files
        .insert("DOMDocument.xml".into(), dom.into_bytes().into());
    let mut d = Document::load(&x).unwrap();
    assert_eq!(symbols(&d), [("a<b".to_owned(), true)]);
    let c = L::rename(&d, "a<b", "c>d", 5).unwrap();
    apply(&mut d, &c).unwrap();
    assert_eq!(symbols(&reopened(&d)), [("c>d".to_owned(), true)]);
    let c = L::delete(&d, "c>d").unwrap();
    apply(&mut d, &c).unwrap();
    assert!(symbols(&d).is_empty());
}

#[test]
fn capitals_alone_make_no_other_name() {
    let mut d = Document::new_blank("t");
    let (c, _) = L::new_symbol(&d, Some("Ball"), Kind::MovieClip, 5).unwrap();
    apply(&mut d, &c).unwrap();
    assert!(L::new_symbol(&d, Some("ball"), Kind::MovieClip, 5).is_err());
    assert!(L::new_folder(&d, Some("BALL"), 5).is_err());
    // Its own.
    let c = L::rename(&d, "Ball", "ball", 5).unwrap();
    apply(&mut d, &c).unwrap();
    assert_eq!(symbols(&reopened(&d)), [("ball".to_owned(), true)]);
    // Two in a document of an older version get files of their own.
    let mut x = d.save();
    let file = x.get("LIBRARY/ball.xml").unwrap().to_vec();
    let file = String::from_utf8(file)
        .unwrap()
        .replace("\"ball\"", "\"Ball\"");
    x.files
        .insert("LIBRARY/Ball.xml".into(), file.into_bytes().into());
    let dom = String::from_utf8(x.get("DOMDocument.xml").unwrap().to_vec()).unwrap();
    let at = dom.find("<Include ").unwrap();
    let end = at + dom[at..].find("/>").unwrap() + 2;
    let other = dom[at..end].replace("ball.xml", "Ball.xml");
    let dom = format!("{}{other}{}", &dom[..at], &dom[at..]);
    x.files
        .insert("DOMDocument.xml".into(), dom.into_bytes().into());
    let mut d = Document::load(&x).unwrap();
    assert!(L::files_alike(&d));
    L::part_files_alike(&mut d);
    assert!(!L::files_alike(&d));
    let all = symbols(&reopened(&d));
    assert_eq!(
        all.iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>(),
        [("Ball", true), ("ball", true)]
    );
}
