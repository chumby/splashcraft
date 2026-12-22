//! A renderer after an edit keeps what it decoded from data that is the same, and nothing of
//! data that isn't (`Renderer::after_edit`).

use ide_model::XmlNode;
use ide_render::bitmaps::Bitmaps;
use std::sync::Arc;

#[test]
fn bitmaps_are_kept_until_their_data_changes() {
    let mut doc = ide_model::Document::new_blank("t");
    let dat = |c: u32| ide_xfl::bitmap::encode_lossless_argb(2, 2, &c.to_be_bytes().repeat(4));
    let mut item = ide_model::LibItem::from_xml(
        &ide_xfl::xml::parse(b"<DOMBitmapItem name=\"b\" bitmapDataHRef=\"b.dat\"/>").unwrap(),
    );
    item.name = Some("b".into());
    let list = doc
        .dom
        .media
        .get_or_insert_with(|| ide_model::List::new("media"));
    list.push(item);
    (doc.other.files).insert("bin/b.dat".into(), dat(0xFFFF_0000).into());
    let mut b = Bitmaps::default();
    let red = b.id(&doc, "b").and_then(|id| b.get(id)).unwrap();
    let mut b = b.after_edit(&doc.clone());
    let again = b.id(&doc, "b").and_then(|id| b.get(id)).unwrap();
    assert!(Arc::ptr_eq(&red, &again));
    (doc.other.files).insert("bin/b.dat".into(), dat(0xFF00_FF00).into());
    let mut b = b.after_edit(&doc);
    let green = b.id(&doc, "b").and_then(|id| b.get(id)).unwrap();
    assert_eq!(
        (red.pixels()[0], green.pixels()[0]),
        (0xFFFF_0000, 0xFF00_FF00)
    );
}
