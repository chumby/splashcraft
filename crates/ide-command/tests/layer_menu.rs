//! The Timeline's layer menu: Add Classic Motion Guide, and folders opened and closed (legacy 5.5
//! saves a closed folder as `open="false"`).

use ide_command::layers::{self, Kind, Prop};
use ide_model::{Document, TimelineRef};

fn layers_of(doc: &Document) -> Vec<ide_model::Layer> {
    doc.timeline(&TimelineRef::Scene(0))
        .unwrap()
        .layers
        .iter()
        .flat_map(|l| l.iter())
        .cloned()
        .collect()
}

#[test]
fn motion_guide_guides_the_layer_below_it() {
    let mut doc = Document::new_blank("Untitled-1");
    let tl = TimelineRef::Scene(0);
    let (c, at) = layers::add_motion_guide(&doc, &tl, 0).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    let l = layers_of(&doc);
    assert_eq!(at, 0);
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].name.as_deref(), Some("Guide: Layer 1"));
    assert_eq!(l[0].layer_type.as_deref(), Some("guide"));
    assert_eq!(l[1].parent_layer_index, Some(0));
}

#[test]
fn folders_open_and_close() {
    let mut doc = Document::new_blank("Untitled-1");
    let tl = TimelineRef::Scene(0);
    let (c, f) = layers::new_layer(&doc, &tl, 0, None, Kind::Folder, true).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    assert_eq!(layers::folders_of(&doc, &tl, None, true), vec![f]);
    let c = layers::set_layer(&doc, &tl, &[f], &Prop::Open(false)).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    assert_eq!(layers_of(&doc)[f].open, Some(false));
    assert!(
        doc.save()
            .get("DOMDocument.xml")
            .is_some_and(|x| { String::from_utf8_lossy(x).contains("open=\"false\"") })
    );
    let c = layers::set_layer(&doc, &tl, &[f], &Prop::Open(true)).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    assert_eq!(layers_of(&doc)[f].open, None);
}

/// Several layers dragged together (legacy 5.5): they keep their order; a layer inside a folder
/// that moves too goes with it.
#[test]
fn several_layers_move_together() {
    let mut doc = Document::new_blank("Untitled-1");
    let tl = TimelineRef::Scene(0);
    for _ in 0..3 {
        let (c, _) = layers::new_layer(&doc, &tl, 0, None, Kind::Normal, true).unwrap();
        ide_command::apply(&mut doc, &c).unwrap();
    }
    let (c, f) = layers::new_layer(&doc, &tl, 0, None, Kind::Folder, true).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    let (c, _) = layers::move_into_folder(&doc, &tl, 1, f).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    let names = |doc: &Document| {
        layers_of(doc)
            .iter()
            .map(|l| l.name.clone().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(names(&doc), "Layer 5 Layer 4 Layer 3 Layer 2 Layer 1");
    // The folder, the layer in it and Layer 2, below Layer 1.
    let (c, at) = layers::reorder_layers(&doc, &tl, &[0, 1, 3], 4, false).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    assert_eq!(names(&doc), "Layer 3 Layer 1 Layer 5 Layer 4 Layer 2");
    assert_eq!(at, vec![2, 3, 4]);
    let l = layers_of(&doc);
    assert_eq!(l[3].parent_layer_index, Some(2), "still in its folder");
    assert_eq!(l[4].parent_layer_index, None);
    // Back above Layer 3, in their order.
    let (c, at) = layers::reorder_layers(&doc, &tl, &[2, 4], 0, true).unwrap();
    ide_command::apply(&mut doc, &c).unwrap();
    assert_eq!(names(&doc), "Layer 5 Layer 4 Layer 2 Layer 3 Layer 1");
    assert_eq!(at, vec![0, 2]);
}

/// A layer dragged next to a mask or guide layer (legacy 5.5): below the mask, or below its last
/// masked layer with the pointer right of the child indent, it is masked; further left beside it;
/// below a plain guide (right) it is guided.
#[test]
fn drops_by_mask_and_guide_layers() {
    let dom = r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="500" height="160"><timelines><DOMTimeline name="Scene 1"><layers>
<DOMLayer name="Mask" layerType="mask"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>
<DOMLayer name="Masked" parentLayerIndex="0"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>
<DOMLayer name="Guide" layerType="guide"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>
<DOMLayer name="P1"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>
<DOMLayer name="P2"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>
<DOMLayer name="P3"><frames><DOMFrame index="0"><elements/></DOMFrame></frames></DOMLayer>
</layers></DOMTimeline></timelines></DOMDocument>"#;
    let files = [("DOMDocument.xml".to_owned(), dom.as_bytes().to_vec())];
    let doc = Document::load(&ide_xfl::XflFiles::from_files(files)).unwrap();
    let tl = TimelineRef::Scene(0);
    // P3 (5) dropped: (to, above, join) -> the layers as "name<parent".
    let drop = |to: usize, above: bool, join: bool| -> String {
        let mut d = doc.clone();
        let (c, _) = layers::reorder_layer_with(&d, &tl, 5, to, above, Some(join)).unwrap();
        ide_command::apply(&mut d, &c).unwrap();
        let l = layers_of(&d);
        l.iter()
            .map(|x| {
                let name = x.name.clone().unwrap_or_default();
                match x.parent_layer_index {
                    Some(p) => format!("{name}<{}", l[p as usize].name.clone().unwrap_or_default()),
                    None => name,
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    // Just below Mask (above Masked).
    assert_eq!(drop(1, true, true), "Mask P3<Mask Masked<Mask Guide P1 P2");
    // Below the last masked layer: x decides.
    assert_eq!(drop(1, false, true), "Mask Masked<Mask P3<Mask Guide P1 P2");
    assert_eq!(drop(1, false, false), "Mask Masked<Mask P3 Guide P1 P2");
    // Below a plain guide: guided, or beside it.
    assert_eq!(
        drop(2, false, true),
        "Mask Masked<Mask Guide P3<Guide P1 P2"
    );
    assert_eq!(drop(2, false, false), "Mask Masked<Mask Guide P3 P1 P2");
    // Between ordinary layers: unchanged.
    assert_eq!(drop(4, true, true), "Mask Masked<Mask Guide P1 P3 P2");
}
