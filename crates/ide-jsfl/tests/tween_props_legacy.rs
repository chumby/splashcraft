//! What a script sets on an instance in a motion tween is keyed at the playhead: against legacy
//! 5.5's files and the values it read.

use ide_model::Document;
use ide_model::element::PageElement;

const SETUP: &str = r#"
var d = fl.createDocument("timeline");
d.addNewRectangle({ left: 100, top: 100, right: 200, bottom: 160 }, 0, false, true);
d.selectAll();
d.convertToSymbol("movie clip", "Box", "center");
var tl = d.getTimeline();
tl.insertFrames(23, true, 0);
tl.createMotionObject(0, 23);
"#;

fn run(at: u32, keyed: bool, change: &str) -> (Document, String) {
    let key = if keyed {
        "tl.currentFrame = 23; d.selectAll(); d.rotateSelection(40); d.setInstanceAlpha(20);"
    } else {
        ""
    };
    let out = ide_jsfl::run(
        &format!(
            "{SETUP}{key}\ntl.currentFrame = {at}; d.selectNone(); d.selectAll(); var e = d.selection[0];\n{change}"
        ),
        Box::new(ide_jsfl::NoFiles),
    );
    assert_eq!(out.error, None, "{change}: {}", out.output);
    (out.documents.into_iter().next().unwrap().1, out.output)
}

/// The tween's keys that aren't a lone default, and its instance's matrix and colour.
/// Each property's keys, as (time, value) pairs.
type Keys = Vec<(String, Vec<(f64, f64)>)>;

fn tween(doc: &Document) -> (Keys, [f64; 6], String) {
    let fp = ide_command::FramePath {
        timeline: ide_model::TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let f = ide_command::frame_ref_pub(doc, &fp).unwrap();
    let m = ide_tween::xfl::motion_object(f).unwrap();
    let mut keys: Vec<_> = (m.properties.iter())
        .map(|p| {
            let k = p.keyframes.iter();
            let k = k.map(|k| (k.time, k.color.map_or(k.value, f64::from)));
            (p.id.clone(), k.collect::<Vec<_>>())
        })
        .filter(|(id, k)| {
            let rest = if id.starts_with("Scale") { 100.0 } else { 0.0 };
            k[..] != [(0.0, rest)]
        })
        .collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let e = f.elements.iter().flat_map(|l| l.iter()).next().unwrap();
    let PageElement::SymbolInstance(i) = e else {
        panic!()
    };
    let color = format!("{:?}", i.color.as_ref().and_then(|c| c.get()));
    // (Without how the file was written.)
    let color = color.split(", meta").next().unwrap().to_owned();
    (keys, ide_command::element_matrix(e).unwrap(), color)
}

/// What legacy 5.5 got wrong or left out: a matrix set later in the
/// tween went on its first frame, the colour percentages weren't taken, the colour read was the
/// first frame's.
#[test]
fn keyed_where_legacy_fails() {
    let read = "fl.trace([e.x, e.scaleX, e.colorMode, e.colorAlphaPercent].join());\
                tl.currentFrame = 0; e = tl.layers[0].frames[0].elements[0];\
                fl.trace([e.x, e.scaleX, e.colorMode, e.colorAlphaPercent].join());";
    let set = "var m = e.matrix; m.a = 2; m.tx = 250; e.matrix = m;";
    let (doc, out) = run(10, false, &format!("{set}{read}"));
    assert_eq!(out, "250,2,none,100\n150,1,none,100\n");
    assert_eq!(tween(&doc).1, [1.0, 0.0, 0.0, 1.0, 150.0, 130.0]);
    for set in [
        "e.colorAlphaPercent = 40;",
        "e.colorMode = 'alpha'; e.colorAlphaPercent = 40;",
    ] {
        let (doc, out) = run(10, false, &format!("{set}{read}"));
        assert_eq!(out, "150,1,alpha,40\n150,1,alpha,100\n", "{set}");
        let keys = tween(&doc).0;
        assert_eq!(
            keys,
            [("Alpha_Amount".to_owned(), vec![(0.0, 100.0), (10.0, 40.0)])]
        );
    }
    // Between the keys a script reads what shows there.
    let (_, out) = run(
        0,
        true,
        "tl.currentFrame = 12; e = d.selection[0] || tl.layers[0].frames[0].elements[0];\
         fl.trace([Math.round(e.rotation * 10) / 10, e.width, e.height, e.x].join());",
    );
    // (legacy 5.5: 20.8°, 114.7 × 91.5.)
    let v: Vec<f64> = out.trim().split(',').map(|v| v.parse().unwrap()).collect();
    for (a, b) in v.iter().zip([20.9, 114.7, 91.5, 150.0]) {
        assert!((a - b).abs() < 0.25, "{out}");
    }
}
