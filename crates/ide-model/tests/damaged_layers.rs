//! Layers whose parents go round in a ring, or don't exist, open without them.

use ide_model::Document;

#[test]
fn layer_parents_that_make_a_ring_are_dropped() {
    let mut x = Document::new_blank("t").save();
    let dom = String::from_utf8(x.files["DOMDocument.xml"].to_vec()).unwrap();
    let (a, b) = (
        dom.find("<layers>").unwrap(),
        dom.find("</layers>").unwrap(),
    );
    let layer = |n: &str, p: &str| format!("<DOMLayer name=\"{n}\" layerType=\"folder\"{p}/>");
    let up = |p: u32| format!(" parentLayerIndex=\"{p}\"");
    let layers = [
        layer("a", &up(1)),
        layer("b", &up(0)),
        layer("c", &up(0)),
        layer("d", &up(3)),
        layer("e", &up(99)),
        layer("f", ""),
        layer("g", &up(5)),
    ]
    .concat();
    let dom = format!("{}<layers>{layers}{}", &dom[..a], &dom[b..]);
    x.files
        .insert("DOMDocument.xml".into(), dom.into_bytes().into());
    let doc = Document::load(&x).unwrap();
    let tl = doc
        .dom
        .timelines
        .iter()
        .flat_map(|l| l.iter())
        .next()
        .unwrap();
    let up: Vec<_> = (tl.layers.iter().flat_map(|l| l.iter()))
        .map(|l| l.parent_layer_index)
        .collect();
    assert_eq!(up, [None, Some(0), Some(0), None, None, None, Some(5)]);
    assert_eq!(doc.other.warnings.len(), 3, "{:?}", doc.other.warnings);
}
