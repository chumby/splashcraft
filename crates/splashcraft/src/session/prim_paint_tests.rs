//! Tests of `session.rs`.

use super::*;
use ide_command::restyle::{Change, paints_of};

/// The Paint Bucket and Ink Bottle clicked on a primitive paint it whole, and the Properties
/// panel's changes on the selection merge while dragged.
#[test]
fn bucket_ink_and_properties() {
    let doc = ide_model::Document::new_blank("t.fla");
    let mut s = Session::new("t.fla".into(), doc, None);
    s.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    s.add_primitive(false, (10.0, 10.0), (50.0, 30.0)).unwrap();
    let er = s.selection[0];
    let paints = |s: &Session| paints_of(&s.doc, &s.path(er)).unwrap();
    s.fill = Some(ide_geom::xfl::Paint::solid("#00FF00"));
    s.paint_at((20.0, 20.0), Some(er)).unwrap();
    assert_eq!(paints(&s).0.unwrap().color, "#00FF00");
    let mut pen = s.stroke.clone().unwrap();
    pen.weight = 4.0;
    pen.paint.color = "#0000FF".into();
    s.stroke = Some(pen);
    s.ink_at((20.0, 20.0), 1.0, Some(er)).unwrap();
    let k = paints(&s).1.unwrap();
    assert_eq!((k.paint.color.as_str(), k.weight), ("#0000FF", 4.0));
    // Still a primitive.
    assert!(matches!(
        ide_command::element(&s.doc, &s.path(er)),
        Some(ide_model::PageElement::Primitive(_))
    ));
    // A weight dragged in the panel: one History step.
    let steps = s.history.done().len();
    for w in [5.0, 6.0, 7.5] {
        let mut p = paints(&s).1.unwrap();
        p.weight = w;
        s.restyle(&[er], &Change::Keep, &Change::Set(p), "Stroke", true)
            .unwrap();
    }
    assert_eq!(s.history.done().len(), steps + 1);
    assert_eq!(paints(&s).1.unwrap().weight, 7.5);
    s.undo();
    assert_eq!(paints(&s).1.unwrap().weight, 4.0);
    // The toolbar is its own.
    assert_eq!(s.fill.as_ref().unwrap().color, "#00FF00");
    // Without a primitive hit, the bucket fills areas as before (nothing here).
    s.paint_at((200.0, 200.0), None).unwrap();
}
