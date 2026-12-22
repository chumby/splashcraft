//! Edits through the typed model change exactly what they should, in legacy 5.5's layout.

use ide_model::geom::Matrix;
use ide_model::node::Wrapped;
use ide_model::{Document, Frame, Layer, List, PageElement};
use ide_xfl::XflFiles;

const DOM: &str = r##"<DOMDocument xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns="http://ns.adobe.com/xfl/2008/" width="320" height="240" frameRate="12" currentTimeline="1" xflVersion="2.1" creatorInfo="Adobe Flash Professional CS5.5" platform="Macintosh" versionInfo="Saved by Adobe Flash Macintosh 11.5 build 325" majorVersion="11" minorVersion="5" buildNumber="325" nextSceneIdentifier="2" playOptionsPlayLoop="false" playOptionsPlayPages="false" playOptionsPlayFrameActions="false">
     <timelines>
          <DOMTimeline name="Scene 1">
               <layers>
                    <DOMLayer name="Layer 1" color="#4FFF4F" current="true" isSelected="true">
                         <frames>
                              <DOMFrame index="0" keyMode="9728">
                                   <elements>
                                        <DOMSymbolInstance libraryItemName="Ball" name="ball">
                                             <matrix>
                                                  <Matrix tx="12" ty="12.25"/>
                                             </matrix>
                                             <transformationPoint>
                                                  <Point x="5" y="5"/>
                                             </transformationPoint>
                                        </DOMSymbolInstance>
                                   </elements>
                              </DOMFrame>
                         </frames>
                    </DOMLayer>
               </layers>
          </DOMTimeline>
     </timelines>
     <unknownThing keep="me"/>
</DOMDocument>"##;

fn load() -> (XflFiles, Document) {
    let x = XflFiles::from_files([
        ("DOMDocument.xml".to_owned(), DOM.as_bytes().to_vec()),
        ("mimetype".to_owned(), b"application/vnd.adobe.xfl".to_vec()),
    ]);
    let d = Document::load(&x).unwrap();
    (x, d)
}

fn dom_text(d: &Document) -> String {
    String::from_utf8(d.save().get("DOMDocument.xml").unwrap().to_vec()).unwrap()
}

fn instance(d: &mut Document) -> &mut ide_model::SymbolInstance {
    let tl = d.dom.timelines.as_mut().unwrap().iter_mut().next().unwrap();
    let layer = tl.layers.as_mut().unwrap().iter_mut().next().unwrap();
    let frame = layer.frames.as_mut().unwrap().iter_mut().next().unwrap();
    match frame.elements.as_mut().unwrap().iter_mut().next().unwrap() {
        PageElement::SymbolInstance(s) => s,
        _ => panic!("not an instance"),
    }
}

#[test]
fn unedited_is_byte_identical() {
    let (x, d) = load();
    assert_eq!(d.save().files, x.files);
}

#[test]
fn changing_a_value_changes_only_that_value() {
    let (_, mut d) = load();
    instance(&mut d)
        .matrix
        .as_mut()
        .unwrap()
        .get_mut()
        .unwrap()
        .tx = Some(100.5);
    assert_eq!(
        dom_text(&d),
        DOM.replace(
            r#"<Matrix tx="12" ty="12.25"/>"#,
            r#"<Matrix tx="100.5" ty="12.25"/>"#
        )
    );
}

#[test]
fn new_attribute_and_unknown_content_are_kept_in_place() {
    let (_, mut d) = load();
    let m = instance(&mut d).matrix.as_mut().unwrap().get_mut().unwrap();
    m.a = Some(2.0);
    let out = dom_text(&d);
    // A new attribute follows the typed order (a before tx); unknown elements stay put.
    assert!(
        out.contains(r#"<Matrix a="2" tx="12" ty="12.25"/>"#),
        "{out}"
    );
    assert!(out.contains("     <unknownThing keep=\"me\"/>\n</DOMDocument>"));
}

#[test]
fn removing_and_adding_children_keeps_layout() {
    let (_, mut d) = load();
    instance(&mut d).transformation_point = None;
    let out = dom_text(&d);
    assert!(!out.contains("transformationPoint"));
    assert!(out.contains("                                             </matrix>\n                                        </DOMSymbolInstance>"), "{out}");

    // A new layer with an empty keyframe, written in the file's style.
    let (_, mut d) = load();
    let tl = d.dom.timelines.as_mut().unwrap().iter_mut().next().unwrap();
    let mut frames = List::new("frames");
    frames.push(Frame {
        index: Some(0),
        key_mode: Some(9728),
        ..Default::default()
    });
    let layer = Layer {
        name: Some("Layer 2".into()),
        color: Some("#9933CC".into()),
        frames: Some(frames),
        ..Default::default()
    };
    tl.layers.as_mut().unwrap().push(layer);
    let out = dom_text(&d);
    let expected = "                    </DOMLayer>\n                    <DOMLayer name=\"Layer 2\" color=\"#9933CC\">\n                         <frames>\n                              <DOMFrame index=\"0\" keyMode=\"9728\"/>\n                         </frames>\n                    </DOMLayer>\n               </layers>";
    assert!(out.contains(expected), "{out}");
}

#[test]
fn wrapped_new_matrix() {
    let (_, mut d) = load();
    let inst = instance(&mut d);
    inst.matrix = Some(Wrapped::new(
        "matrix",
        Matrix {
            tx: Some(1.0),
            ..Default::default()
        },
    ));
    let out = dom_text(&d);
    assert!(out.contains("<matrix>\n                                                  <Matrix tx=\"1\"/>\n                                             </matrix>"), "{out}");
}
