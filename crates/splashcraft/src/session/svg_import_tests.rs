//! Tests of `session.rs`.

use super::*;

/// File ▸ Import of an SVG: to the stage a group (selected), to the library a graphic
/// symbol named after the file, a second one numbered.
#[test]
fn import_svg_to_stage_and_library() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <rect width="20" height="20" fill="#f00"/><circle cx="30" cy="10" r="8" fill="#00f"/>
        </svg>"##;
    let doc = ide_model::Document::new_blank("t.fla");
    let mut s = Session::new("t.fla".into(), doc, None);
    let (name, notes) = s.import_svg("art/logo.svg", svg, 0, true).unwrap();
    assert_eq!((name.as_str(), notes.len()), ("", 0));
    assert_eq!(s.selection.len(), 1);
    match ide_command::element(&s.doc, &s.path(s.selection[0])) {
        Some(ide_model::PageElement::Group(g)) => {
            assert_eq!(g.members.as_ref().map(|m| m.items.len()), Some(2));
        }
        other => panic!("not a group: {other:?}"),
    }
    let (a, _) = s.import_svg("art/logo.svg", svg, 0, false).unwrap();
    let (b, _) = s.import_svg("art/logo.svg", svg, 0, false).unwrap();
    assert_eq!((a.as_str(), b.as_str()), ("logo", "logo 2"));
    assert!(s.import_svg("x.svg", b"<svg", 0, false).is_err());
}
