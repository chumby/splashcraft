//! No symbol inside itself; what is left under a deleted mask, guide or folder; where a new
//! armature's layer goes (legacy 5.5).

use ide_command::{Command, ElementPath, Error, FramePath, History, ik, layers, library};
use ide_model::{Document, TimelineRef};

fn doc(scene: &str, a: &str) -> Document {
    let dom = format!(
        r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="550" height="400">
     <symbols><Include href="A.xml"/><Include href="B.xml"/><Include href="C.xml"/></symbols>
     <timelines><DOMTimeline name="Scene 1"><layers>{scene}</layers></DOMTimeline></timelines>
</DOMDocument>"#
    );
    let sym = |n: &str, inner: &str| {
        (
            format!("LIBRARY/{n}.xml"),
            format!(
                r#"<DOMSymbolItem xmlns="http://ns.adobe.com/xfl/2008/" name="{n}" itemID="1-{n}"><timeline><DOMTimeline name="{n}"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0" keyMode="9728"><elements>{inner}</elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline></timeline></DOMSymbolItem>"#
            )
            .into_bytes(),
        )
    };
    Document::load(&ide_xfl::XflFiles::from_files(vec![
        ("DOMDocument.xml".to_owned(), dom.into_bytes()),
        sym("A", a),
        sym("B", &inst("A", 0)),
        sym("C", ""),
    ]))
    .unwrap()
}

fn inst(n: &str, x: i32) -> String {
    format!(
        r#"<DOMSymbolInstance libraryItemName="{n}"><matrix><Matrix tx="{x}" ty="50"/></matrix></DOMSymbolInstance>"#
    )
}

fn layer(name: &str, attrs: &str, elements: &str) -> String {
    format!(
        r#"<DOMLayer name="{name}" {attrs}><frames><DOMFrame index="0" keyMode="9728"><elements>{elements}</elements></DOMFrame></frames></DOMLayer>"#
    )
}

fn inside(n: &str) -> FramePath {
    FramePath {
        timeline: TimelineRef::Symbol(n.to_owned()),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    }
}

/// "name:type<parent" of every layer of the scene.
fn shown(d: &Document) -> Vec<String> {
    let tl = d.timeline(&TimelineRef::Scene(0)).unwrap();
    let ls: Vec<_> = tl.layers.as_ref().unwrap().iter().collect();
    ls.iter()
        .map(|l| {
            let p = l
                .parent_layer_index
                .map(|p| ls[p as usize].name.clone().unwrap());
            format!(
                "{}:{}<{}",
                l.name.as_deref().unwrap(),
                l.layer_type.as_deref().unwrap_or("normal"),
                p.unwrap_or_default()
            )
        })
        .collect()
}

#[test]
fn a_symbol_cannot_be_placed_inside_itself() {
    let mut d = doc(&layer("Layer 1", "", ""), &inst("C", 0));
    let mut h = History::default();
    // Itself, and B, which holds it.
    for n in ["A", "B"] {
        let (c, _) = library::add_to_stage(&d, &inside("A"), n, (0.0, 0.0)).unwrap();
        let before = d.clone();
        assert!(matches!(h.run(&mut d, "Add", c), Err(Error::Nested)), "{n}");
        assert_eq!(
            d.timeline(&inside("A").timeline),
            before.timeline(&inside("A").timeline)
        );
    }
    assert!(!h.can_undo());
    // What it holds already may be placed again, and A may go into others.
    for (into, n) in [("A", "C"), ("B", "A")] {
        let (c, _) = library::add_to_stage(&d, &inside(into), n, (0.0, 0.0)).unwrap();
        h.run(&mut d, "Add", c).unwrap();
    }
}

#[test]
fn a_damaged_file_with_such_a_symbol_opens_and_its_undo_works() {
    // Two of itself: a walk without a guard doubles at each of 32 levels.
    let mut d = doc(
        &layer("Layer 1", "", &inst("A", 0)),
        &(inst("A", 5) + &inst("A", 9)),
    );
    let path = ElementPath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    let _ = ide_command::stroked_bounds(&d, &path);
    let mut h = History::default();
    let was = d.timeline(&inside("A").timeline).unwrap().clone();
    let clear = Command::SetElements {
        frame: inside("A"),
        elements: None,
    };
    h.run(&mut d, "Delete", clear).unwrap();
    assert!(h.undo(&mut d).is_some());
    assert_eq!(d.timeline(&inside("A").timeline), Some(&was));
    // One damage for another is refused, and ends.
    let (c, _) = library::add_to_stage(&d, &inside("A"), "B", (0.0, 0.0)).unwrap();
    assert!(matches!(h.run(&mut d, "Add", c), Err(Error::Nested)));
}

#[test]
fn layers_under_a_deleted_mask_or_guide_stay() {
    let tl = TimelineRef::Scene(0);
    for kind in ["mask", "guide", "folder"] {
        let s = layer("f", r#"layerType="folder""#, "")
            + &layer(
                "m",
                &format!(r#"parentLayerIndex="0" layerType="{kind}""#),
                "",
            )
            + &layer("in1", r#"parentLayerIndex="1" locked="true""#, "")
            + &layer("in2", r#"parentLayerIndex="1""#, "")
            + &layer("bottom", "", "");
        let mut d = doc(&s, "");
        let c = layers::delete_layer(&d, &tl, 1).unwrap();
        ide_command::apply(&mut d, &c).unwrap();
        let want: &[&str] = if kind == "folder" {
            &["f:folder<", "bottom:normal<"]
        } else {
            &[
                "f:folder<",
                "in1:normal<f",
                "in2:normal<f",
                "bottom:normal<",
            ]
        };
        assert_eq!(shown(&d), want, "{kind}");
    }
}

#[test]
fn a_new_armature_goes_under_the_same_mask_or_folder() {
    let s = layer("top", "", "")
        + &layer("m", r#"layerType="mask""#, "")
        + &layer(
            "in",
            r#"parentLayerIndex="1""#,
            &(inst("A", 0) + &inst("A", 150)),
        )
        + &layer("fold", r#"layerType="folder""#, "")
        + &layer("inside", r#"parentLayerIndex="3""#, "");
    let mut d = doc(&s, "");
    let at = |e: usize| ElementPath {
        timeline: TimelineRef::Scene(0),
        layer: 2,
        keyframe: 0,
        element: vec![e],
    };
    let c = ik::bone(&d, (&at(0), (0.0, 50.0)), (&at(1), (150.0, 50.0)), "x").unwrap();
    ide_command::apply(&mut d, &c).unwrap();
    let got = shown(&d);
    assert!(
        got[2].starts_with("Armature_") && got[2].ends_with(":normal<m"),
        "{got:?}"
    );
    assert_eq!(
        got[3..],
        ["in:normal<m", "fold:folder<", "inside:normal<fold"]
    );
}
