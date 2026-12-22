//! Edit ▸ Find and Replace against legacy 5.5: the probe's document is built again with its own
//! JSFL, then searched and replaced as legacy 5.5 was.

use ide_command::find::{self, ColorQuery, ItemKind, Query, Replacement, Scope, TextQuery};

/// The probe's `setup.jsfl` (no bitmap, no save) and `short.jsfl`.
const SETUP: &str = r##"
var d = fl.createDocument("timeline");
var tl = d.getTimeline();
tl.layers[0].name = "hello layer";
d.setFillColor("#FF0000");
d.addNewRectangle({left: 20, top: 200, right: 120, bottom: 260}, 0, true, true);
d.selectNone();
d.addNewText({left: 20, top: 120, right: 200, bottom: 140}, "hello world Hello");
d.selectNone();
d.addNewText({left: 220, top: 120, right: 400, bottom: 140}, "say helloworld");
d.selectNone();
tl.layers[0].frames[0].actionScript = 'var s = "hello there";\nvar hello = 1;\n';
tl.addNewLayer("second");
d.addNewOval({left: 300, top: 200, right: 360, bottom: 260}, false, true);
d.selectNone();
d.addNewRectangle({left: 400, top: 200, right: 440, bottom: 240}, 0, false, true);
d.selectNone();
d.mouseClick({x: 420, y: 220}, false, false);
d.convertToSymbol("movie clip", "Ball", "center");
d.selectNone();
tl.setSelectedLayers(1);
tl.insertKeyframe(5);
tl.layers[1].frames[5].name = "hello_label";
d.addNewScene("Scene 2");
d.addNewText({left: 20, top: 120, right: 200, bottom: 140}, "hello again");
d.selectNone();
d.editScene(0);
"##;

const SHORT: &str = r##"
var d = fl.getDocumentDOM();
var tl = d.getTimeline();
tl.layers[0].name = "B"; tl.layers[1].name = "A";
d.editScene(0); d.timelines[0].name = "S";
d.library.editItem("Ball");
d.addNewText({left: 0, top: 0, right: 60, bottom: 20}, "inner");
d.selectNone();
d.exitEditMode();
d.editScene(0);
"##;

fn doc(script: &str) -> ide_model::Document {
    let out = ide_jsfl::run(script, Box::new(ide_jsfl::LocalFiles));
    assert_eq!(out.error, None, "{}", out.output);
    out.documents.last().unwrap().1.clone()
}

fn text(find: &str) -> Query {
    Query::Text(TextQuery {
        find: find.into(),
        ..Default::default()
    })
}

fn rows(rs: &[find::Found]) -> Vec<(&str, &str)> {
    rs.iter().map(|r| (r.kind, r.matched.as_str())).collect()
}

#[test]
fn find_all_text_as_legacy() {
    let d = doc(SETUP);
    let found = find::find(&d, Scope::Document, &text("hello"), None).unwrap();
    let w = "hello world Hello";
    assert_eq!(
        rows(&found),
        [
            ("Layer Label", "hello layer"),
            ("ActionScript", "var s = \"hello there\";"),
            ("ActionScript", "var hello = 1;"),
            ("Text", w),
            ("Text", w),
            ("Text", "say helloworld"),
            ("Frame Label", "hello_label"),
            ("Text", w),
            ("Text", w),
            ("Text", "say helloworld"),
            ("Text", "hello again"),
        ]
    );
    assert_eq!(find::found_status(found.len()), "Found 11 items.");
    // Only the current scene.
    let one = find::find(&d, Scope::Scene(1), &text("hello"), None).unwrap();
    assert_eq!(rows(&one), [("Text", "hello again")]);
    // Whole word and Match case.
    let q = Query::Text(TextQuery {
        find: "hello".into(),
        whole_word: true,
        match_case: true,
        ..Default::default()
    });
    assert_eq!(find::find(&d, Scope::Document, &q, None).unwrap().len(), 6);
}

#[test]
fn replace_all_text_and_color_as_legacy() {
    let d = doc(&format!("{SETUP}{SHORT}"));
    let found = find::find(&d, Scope::Document, &text("hello"), None).unwrap();
    assert_eq!(found.len(), 10);
    // Frame-level rows end with the layer, as legacy 5.5 shows them; elements go on to the frame.
    assert_eq!(found[0].location, "Scene 'S' -> Layer 'A");
    assert_eq!(found[2].location, "Scene 'S' -> Layer 'A' -> Frame '1'");
    assert_eq!(
        found[9].location,
        "Scene 'Scene 2' -> Layer 'Layer 1' -> Frame '1'"
    );

    let (cmd, shown) = find::replace_all(
        &d,
        Scope::Document,
        &text("hello"),
        &Replacement::Text("bye".into()),
        None,
        0,
    )
    .unwrap();
    assert_eq!(
        find::replaced_status(shown.len()),
        "Found and replaced 10 items."
    );
    // Each occurrence shows its text with the ones before it replaced.
    assert_eq!(shown[2].matched, "hello world Hello");
    assert_eq!(shown[3].matched, "bye world Hello");
    let mut d2 = d.clone();
    ide_command::apply(&mut d2, &cmd).unwrap();
    let xml = String::from_utf8_lossy(d2.save().get("DOMDocument.xml").unwrap()).into_owned();
    for s in [
        "bye world bye",
        "say byeworld",
        "var s = \"bye there\";",
        "var bye = 1;",
        "name=\"bye_label\"",
        "bye again",
    ] {
        assert!(xml.contains(s), "{s} missing");
    }
    assert!(!xml.contains("hello"));

    // Colour: every text field in red (6, the one in Ball last), then all of them green. (Text
    // only: legacy 5.5 drew the probe's shapes black, our JSFL's `setFillColor` makes them red.)
    let red = Query::Color(ColorQuery {
        color: "#FF0000".into(),
        text: true,
        fills: false,
        strokes: false,
    });
    let found = find::find(&d2, Scope::Document, &red, None).unwrap();
    let kinds: Vec<&str> = found.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, ["Text Color"; 6]);
    assert_eq!(found[5].matched, "inner");
    assert!(
        found[5]
            .location
            .starts_with("Symbol 'Ball' -> Layer 'Layer 1' -> Frame '1'")
    );
    let (cmd, shown) = find::replace_all(
        &d2,
        Scope::Document,
        &red,
        &Replacement::Color("#00FF00".into()),
        None,
        0,
    )
    .unwrap();
    assert_eq!(shown.len(), 6);
    ide_command::apply(&mut d2, &cmd).unwrap();
    assert!(
        find::find(&d2, Scope::Document, &red, None)
            .unwrap()
            .is_empty()
    );

    // The symbol's one instance.
    let ball = Query::Item(ItemKind::Symbol, "Ball".into());
    let found = find::find(&d2, Scope::Document, &ball, None).unwrap();
    assert_eq!(rows(&found), [("Symbol", "Ball")]);
    assert!(
        found[0]
            .location
            .starts_with("Scene 'S' -> Layer 'B' -> Frame '1'")
    );
    assert_eq!(find::item_names(&d2, ItemKind::Symbol), ["Ball"]);
}
