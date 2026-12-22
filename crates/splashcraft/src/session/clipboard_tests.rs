//! Tests of `session.rs`.

use super::*;

/// Edit ▸ Copy, Paste in Place and in Center, Cut; and a shape piece pasted back into
/// the frame's shape.
#[test]
fn copy_cut_paste() {
    let doc = ide_model::Document::new_blank("t.fla");
    let mut s = Session::new("t.fla".into(), doc, None);
    s.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    s.add_primitive(false, (10.0, 10.0), (50.0, 30.0)).unwrap();
    let copied = s.copy_selection().unwrap();
    assert_eq!(copied.len(), 1);
    let bounds = |s: &Session, er: ElementRef| {
        let e = ide_command::element(&s.doc, &s.path(er)).unwrap().clone();
        ide_command::elements_bounds(&s.doc, &[e]).unwrap()
    };
    s.paste(&copied, None).unwrap();
    assert_eq!(s.selection.len(), 1);
    assert_eq!(s.selection[0].element, 1, "on top");
    assert_eq!(
        bounds(&s, s.selection[0]),
        (10.0, 10.0, 50.0, 30.0),
        "in place"
    );
    s.paste(&copied, Some((200.0, 100.0))).unwrap();
    assert_eq!(
        bounds(&s, s.selection[0]),
        (180.0, 90.0, 220.0, 110.0),
        "centred"
    );
    // Cut: copied, and gone from the frame.
    let cut = s.copy_selection().unwrap();
    s.delete_selection().unwrap();
    assert_eq!(cut.len(), 1);
    let frame = s.draw_frame().unwrap();
    let n = |s: &Session| {
        ide_command::frame_ref_pub(&s.doc, &frame)
            .and_then(|f| f.elements.as_ref())
            .map_or(0, |l| l.items.len())
    };
    assert_eq!(n(&s), 2);
    // A raw shape pasted merges into the frame's shape (no new element on top).
    s.object_drawing = false;
    s.selection.clear();
    let raw = ide_model::PageElement::Shape({
        let mut sh = ide_model::Shape::default();
        ide_geom::xfl::fill_style(&mut sh, &ide_geom::xfl::Paint::solid("#00FF00"));
        ide_geom::xfl::store(&mut sh, &ide_geom::ops::rect(0, 0, 400, 400, 1, 0));
        sh
    });
    s.paste(&[raw], Some((300.0, 300.0))).unwrap();
    assert!(s.selection.is_empty(), "merged, not on top");
    assert_eq!(n(&s), 3, "the frame's shape added below");
}

/// An instance copied in one document and pasted in another brings its symbol, in one step; pasted
/// again, the symbol isn't copied twice.
#[test]
fn paste_into_another_document() {
    let doc = ide_model::Document::new_blank("a.fla");
    let mut a = Session::new("a.fla".into(), doc, None);
    a.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    a.add_primitive(false, (10.0, 10.0), (50.0, 30.0)).unwrap();
    a.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        ide_command::symbol::Registration { col: 0, row: 0 },
        1,
    )
    .unwrap();
    let copied = a.copy_selection().unwrap();
    let src = (*a.doc).clone();
    let mut b = Session::new(
        "b.fla".into(),
        ide_model::Document::new_blank("b.fla"),
        None,
    );
    let steps = b.history.done().len();
    b.paste_from(&copied, Some(&src), None, Default::default())
        .unwrap();
    assert_eq!(b.symbol_names(), ["Box"]);
    assert_eq!(b.history.done().len(), steps + 1);
    b.paste_from(
        &copied,
        Some(&src),
        Some((100.0, 100.0)),
        Default::default(),
    )
    .unwrap();
    assert_eq!(b.symbol_names(), ["Box"]);
    b.undo();
    b.undo();
    assert!(b.symbol_names().is_empty());
}
