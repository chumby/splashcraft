//! The `document` members added last (gap analysis §8 step 8), against legacy 5.5's answers (logs
//! p1–p4 and the saved p3-*.fla files).
//! Where legacy 5.5's JSFL breaks (an abort, a crash, a value against its own manual) the test
//! checks the fix instead and says so.

fn run(script: &str) -> ide_jsfl::Outcome {
    ide_jsfl::run(script, Box::new(ide_jsfl::LocalFiles))
}

fn lines(out: &ide_jsfl::Outcome) -> Vec<String> {
    assert_eq!(out.error, None, "{}", out.output);
    out.output.lines().map(str::to_owned).collect()
}

/// A movie clip "box" (20, 30, 100 × 50) and a drawing-object oval (200, 40, 60 × 60).
const SETUP: &str = r#"
    function J(v) {
      if (v === undefined) return "undefined";
      if (v === null) return "null";
      if (typeof v == "object") {
        var s = [];
        for (var k in v) s.push(k + ":" + (typeof v[k] == "object" ? J(v[k]) : typeof v[k] == "string" ? '"' + v[k] + '"' : v[k]));
        return (v instanceof Array ? "[" : "{") + s.join(",") + (v instanceof Array ? "]" : "}");
      }
      return typeof v == "string" ? '"' + v + '"' : String(v);
    }
    function T(label, v) { fl.trace(label + " => " + J(v)); }
    function sel() {
      var r = [], s = d.selection;
      for (var i = 0; i < s.length; i++) r.push(s[i].elementType + "@" + s[i].left + "," + s[i].top + " " + s[i].width + "x" + s[i].height);
      return r.join(" | ");
    }
    var d = fl.createDocument("timeline");
    var tl = d.getTimeline();
    fl.objectDrawingMode = true;
    d.addNewRectangle({left: 20, top: 30, right: 120, bottom: 80}, 0);
    d.selectAll();
    d.convertToSymbol("movie clip", "Box", "top left");
    d.selection[0].name = "box";
    d.selectNone();
    d.addNewOval({left: 200, top: 40, right: 260, bottom: 100});
    d.selectNone();
    var els = tl.layers[0].frames[0].elements;
"#;

/// Queries on nothing, one element and two.
#[test]
fn selection_queries_as_legacy() {
    let out = run(&format!(
        r#"{SETUP}
        T("getSelectionRect none", d.getSelectionRect());
        T("getBlendMode none", d.getBlendMode());
        T("getElementProperty none", d.getElementProperty("name"));
        T("getTransformationPoint none", d.getTransformationPoint());
        d.selection = [els[0]];
        T("getSelectionRect box", d.getSelectionRect());
        T("getElementProperty name", d.getElementProperty("name"));
        T("getElementProperty width", d.getElementProperty("width"));
        T("getElementProperty matrix", d.getElementProperty("matrix"));
        T("getElementProperty bogus", d.getElementProperty("bogus"));
        T("getTransformationPoint box", d.getTransformationPoint());
        d.selectAll();
        T("getSelectionRect all", d.getSelectionRect());
        T("getTransformationPoint all", d.getTransformationPoint());
        T("getElementProperty top", d.getElementProperty("top"));
        T("getElementProperty depth", d.getElementProperty("elementType"));
        d.selection = [els[0]];
        d.setBlendMode("multiply");
        T("getBlendMode", d.getBlendMode());
        "#
    ));
    assert_eq!(
        lines(&out),
        [
            "getSelectionRect none => 0",
            "getBlendMode none => \"normal\"",
            "getElementProperty none => null",
            "getTransformationPoint none => {x:0,y:0}",
            "getSelectionRect box => {left:20,top:30,right:120,bottom:80}",
            "getElementProperty name => \"box\"",
            "getElementProperty width => 100",
            "getElementProperty matrix => {a:1,b:0,c:0,d:1,tx:20,ty:30}",
            "getElementProperty bogus => undefined",
            "getTransformationPoint box => {x:50,y:25}",
            "getSelectionRect all => {left:20,top:30,right:260,bottom:100}",
            "getTransformationPoint all => {x:140,y:65}",
            // Different values: null, as the manual says (legacy 5.5 answers undefined).
            "getElementProperty top => null",
            "getElementProperty depth => null",
            "getBlendMode => \"multiply\"",
        ]
    );
}

/// The marquee, moving to bounds, a general transformation.
#[test]
fn selection_rect_bounds_transform_as_legacy() {
    let out = run(&format!(
        r#"{SETUP}
        d.setSelectionRect({{left: 10, top: 10, right: 150, bottom: 110}});
        T("enclosed", sel());
        d.setSelectionRect({{left: 190, top: 30, right: 270, bottom: 110}}, false);
        T("added", sel());
        d.setSelectionRect({{left: 0, top: 0, right: 60, bottom: 60}}, true);
        T("partial", sel());
        d.setSelectionRect({{left: 0, top: 0, right: 60, bottom: 60}}, true, true);
        T("contact", sel());
        d.selection = [tl.layers[0].frames[0].elements[0]];
        d.setSelectionBounds({{left: 40, top: 50, right: 240, bottom: 150}});
        T("bounds", sel());
        d.setSelectionBounds({{left: 40, top: 50, right: 140, bottom: 100}}, true);
        T("bounds2", sel());
        d.transformSelection(1, 0, 0, 2);
        T("transformed", sel());
        T("matrix", d.selection[0].matrix);
        T("tp", d.getTransformationPoint());
        "#
    ));
    assert_eq!(
        lines(&out),
        [
            "enclosed => \"instance@20,30 100x50\"",
            "added => \"instance@20,30 100x50 | shape@200,40 60x60\"",
            "partial => \"\"",
            "contact => \"instance@20,30 100x50\"",
            "bounds => \"instance@40,50 200x100\"",
            "bounds2 => \"instance@40,50 100x50\"",
            "transformed => \"instance@40,25 100x100\"",
            "matrix => {a:1,b:0,c:0,d:2,tx:40,ty:25}",
            "tp => {x:50,y:25}",
        ]
    );
}

/// A marquee over half a raw rectangle lifts that half out.
#[test]
fn selection_rect_cuts_raw_shapes() {
    let out = run(r#"
        var d = fl.createDocument("timeline");
        var tl = d.getTimeline();
        fl.objectDrawingMode = false;
        d.addNewRectangle({left: 20, top: 200, right: 120, bottom: 260}, 0);
        d.selectNone();
        d.setSelectionRect({left: 0, top: 190, right: 70, bottom: 270});
        var s = d.selection;
        fl.trace(s.length + " " + s[0].elementType + " " + s[0].left + " " + s[0].width);
        fl.trace(tl.layers[0].frames[0].elements.length);
    "#);
    assert_eq!(lines(&out), ["1 shape 20 50", "2"]);
}

/// The text selection and the text rectangle.
#[test]
fn text_calls_as_legacy() {
    let out = run(r#"
        var d = fl.createDocument("timeline");
        d.addNewText({left: 300, top: 20, right: 420, bottom: 50}, "Hello world");
        fl.trace(d.getTextString() + "|" + d.getTextString(2, 5) + "|" + d.getTextString(6));
        fl.trace(d.getElementTextAttr("size"));
        fl.trace(d.setTextSelection(0, 5) + " " + d.selection[0].selectionStart + " " + d.selection[0].selectionEnd);
        d.setTextString("Bye");
        fl.trace(d.getTextString());
        d.setTextString("X", 2);
        fl.trace(d.getTextString());
        d.setTextString("Z", 1, 3);
        fl.trace(d.getTextString() + " " + d.selection[0].length);
        fl.trace(d.setTextRectangle({left: 300, top: 20, right: 500, bottom: 120}));
        var t = d.selection[0];
        fl.trace(t.left + " " + t.top + " " + t.width + " " + t.autoExpand);
    "#);
    assert_eq!(
        lines(&out),
        [
            "Hello world|llo|world",
            "12",
            "true 0 5",
            "Bye world",
            "ByXe world",
            "BZe world 9",
            "true",
            "300 20 202 false",
        ]
    );
}

/// Locks, Align to stage, mobile settings, revert, the symbol test, screens and live preview,
/// primitives reset.
#[test]
fn document_state_calls() {
    let dir = std::env::temp_dir().join(format!("jsfl-docm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let uri = ide_jsfl::publishing::path_to_uri(&dir.to_string_lossy());
    let out = run(&format!(
        r#"{SETUP}
        // Nothing locked: legacy 5.5 aborts the script ("currently unavailable").
        d.unlockAllElements();
        els[0].locked = true;
        fl.trace("locked " + els[0].locked + " " + d.selection.length);
        tl.addNewLayer("L2");
        d.addNewRectangle({{left: 400, top: 300, right: 450, bottom: 350}}, 0);
        tl.layers[0].frames[0].elements[0].locked = true;
        d.unlockAllElements();
        fl.trace("unlocked " + tl.layers[0].frames[0].elements[0].locked + " " + tl.layers[1].frames[0].elements[0].locked);
        fl.trace("align " + d.getAlignToDocument());
        d.setAlignToDocument(true);
        fl.trace("align " + d.getAlignToDocument());
        fl.trace("mobile " + J(d.getMobileSettings()) + " " + d.setMobileSettings("abc") + " " + d.setMobileSettings("<mobileSettings/>") + " " + d.getMobileSettings());
        fl.trace("revert " + d.canRevert());
        fl.saveDocument(d, "{uri}/s.fla");
        fl.trace("revert saved " + d.canRevert());
        d.addNewLine({{x: 20, y: 350}}, {{x: 120, y: 360}});
        fl.trace("revert dirty " + d.canRevert());
        fl.trace("test " + d.canTestMovie() + " " + d.canTestScene() + " " + d.canEditSymbol());
        fl.trace("screens " + d.allowScreens() + " " + d.livePreview + " " + d.zoomFactor);
        d.livePreview = false;
        d.zoomFactor = 2;
        fl.trace("set " + d.livePreview + " " + d.zoomFactor + " " + d.deleteEnvelope());
        var e = fl.createDocument("timeline");
        fl.trace("empty library " + e.canEditSymbol());
        fl.objectDrawingMode = false;
        e.addNewPrimitiveRectangle({{left: 20, top: 200, right: 120, bottom: 260}}, 0);
        e.selection = [e.getTimeline().layers[0].frames[0].elements[0]];
        e.setRectangleObjectProperty("lockFlag", false);
        e.setRectangleObjectProperty("topLeftRadius", 5);
        e.resetRectangleObject();
        var r = e.selection[0];
        fl.trace("rect " + r.topLeftRadius + " " + r.bottomRightRadius + " " + r.lockFlag);
        e.selectNone();
        e.addNewPrimitiveOval({{left: 200, top: 200, right: 260, bottom: 260}});
        var n = e.getTimeline().layers[0].frames[0].elements.length;
        e.selection = [e.getTimeline().layers[0].frames[0].elements[n - 1]];
        e.setOvalObjectProperty("startAngle", 30);
        e.setOvalObjectProperty("innerRadius", 40);
        e.resetOvalObject();
        var o = e.selection[0];
        fl.trace("oval " + o.startAngle + " " + o.endAngle + " " + o.innerRadius + " " + o.closePath);
        "#
    ));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        lines(&out),
        [
            // Locking deselects, as in legacy 5.5.
            "locked true 0",
            // Every layer's elements at the frame.
            "unlocked false false",
            "align false",
            "align true",
            "mobile \"\" false true <mobileSettings/>",
            "revert false",
            "revert saved false",
            "revert dirty true",
            "test true true true",
            "screens false true 1",
            "set false 2 false",
            "empty library false",
            "rect 0 0 true",
            "oval 0 0 0 true",
        ]
    );
}

/// Data on elements and items, saved as legacy 5.5 saves it; byte arrays read back (legacy 5.5
/// stores the bytes' text and crashes reading it).
#[test]
fn persistent_data_as_legacy() {
    let out = run(&format!(
        r#"{SETUP}
        d.selection = [els[0]];
        d.addDataToSelection("n", "integer", 7);
        d.addDataToSelection("s", "string", "hi");
        d.addDataToSelection("da", "doubleArray", [1.5, 2]);
        d.addDataToSelection("ia", "integerArray", [3, 4]);
        d.addDataToSelection("b", "byteArray", [1, 2, 255]);
        d.addDataToSelection("dd", "double", 2.25);
        var e = d.selection[0];
        T("n", e.getPersistentData("n"));
        T("da", e.getPersistentData("da"));
        T("b", e.getPersistentData("b"));
        T("missing", e.getPersistentData("zz"));
        e.setPersistentData("p", "string", "x");
        T("p", e.getPersistentData("p"));
        T("has", e.hasPersistentData("p"));
        e.removePersistentData("p");
        T("has after", e.hasPersistentData("p"));
        d.removeDataFromSelection("s");
        T("s", d.selection[0].hasPersistentData("s"));
        T("shape", els[1].hasPersistentData("n"));
        var it = d.library.items[0];
        it.addData("libn", "integer", 9);
        T("item", it.getData("libn") + " " + it.hasData("libn"));
        it.removeData("libn");
        T("item gone", it.hasData("libn"));
        it.addData("libn", "integer", 9);
        d.addDataToDocument("da", "doubleArray", [0.5]);
        T("document", d.getDataFromDocument("da"));
        "#
    ));
    assert_eq!(
        lines(&out),
        [
            "n => 7",
            "da => [0:1.5,1:2]",
            "b => [0:1,1:2,2:255]",
            "missing => 0",
            "p => \"x\"",
            "has => true",
            "has after => false",
            "s => false",
            "shape => false",
            "item => \"9 true\"",
            "item gone => false",
            "document => [0:0.5]",
        ]
    );
    let (_, doc) = &out.documents[0];
    let files = doc.save();
    let dom = String::from_utf8(files.get("DOMDocument.xml").unwrap().to_vec()).unwrap();
    for pd in [
        r#"<PD n="n" t="i" v="7"/>"#,
        r#"<PD n="ia" t="I" v="3,4"/>"#,
        r#"<PD n="da" t="D" v="1.500000,2.000000"/>"#,
        r#"<PD n="b" t="B" v="0102FF"/>"#,
        r#"<PD n="dd" t="d" v="2.250000"/>"#,
    ] {
        assert!(dom.contains(pd), "{pd} in {dom}");
    }
    // After the instance's transformation point, as legacy 5.5 writes it.
    let tp = dom.find("</transformationPoint>").unwrap();
    assert!(dom.find("<persistentData>").unwrap() > tp, "{dom}");
    let sym = String::from_utf8(files.get("LIBRARY/Box.xml").unwrap().to_vec()).unwrap();
    assert!(sym.contains(r#"<PD n="libn" t="i" v="9"/>"#), "{sym}");
}

/// The 3D calls, compared with the files legacy 5.5 saved.
#[test]
fn three_d_calls_as_legacy() {
    fn clip(script: &str) -> ide_model::element::SymbolInstance {
        let out = run(&format!(
            r#"
            var d = fl.createDocument("timeline");
            d.addNewRectangle({{left: 20, top: 30, right: 120, bottom: 80}}, 0);
            d.selectAll();
            d.convertToSymbol("movie clip", "Box", "top left");
            {script}
            "#
        ));
        assert_eq!(out.error, None, "{}", out.output);
        let doc = &out.documents[0].1;
        let tl = doc.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
        let f = &tl.layers.as_ref().unwrap().items[0];
        let ide_model::Item::Typed(l) = f else {
            panic!()
        };
        let fr = l.frames.as_ref().unwrap().iter().next().unwrap();
        match fr.elements.as_ref().unwrap().iter().next().unwrap() {
            ide_model::PageElement::SymbolInstance(i) => i.clone(),
            e => panic!("{e:?}"),
        }
    }
    fn close(ours: &str, theirs: &str) {
        let a: Vec<f64> = ours.split(' ').map(|v| v.parse().unwrap()).collect();
        let b: Vec<f64> = theirs.split(' ').map(|v| v.parse().unwrap()).collect();
        assert_eq!(a.len(), 16);
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() < 1e-3, "{ours}\n{theirs}");
        }
    }
    // p3-rg.fla (global) and p3-rl.fla (local) from the identity: X, then Y, then Z.
    for global in ["true", "false"] {
        let i = clip(&format!(
            "d.rotate3DSelection({{x: 10, y: 20, z: 30}}, {global});"
        ));
        close(
            i.matrix_3d.as_deref().unwrap(),
            "0.813797652721405 0.543838143348694 -0.204874098300934 0 -0.469846308231354 \
             0.823172926902771 0.318795800209045 0 0.342020153999329 -0.16317592561245 \
             0.925416529178619 0 777.51416015625 -566.863647460938 -63.8516540527344 1",
        );
        // Degrees, as the 3D tools write them (legacy 5.5's JSFL writes radians).
        assert_eq!(
            (i.rotation_x, i.rotation_y, i.rotation_z),
            (Some(10.0), Some(20.0), Some(30.0))
        );
        assert_eq!(
            (i.center_point_3d_x, i.center_point_3d_y),
            (Some(70.0), Some(55.0))
        );
    }
    // p3-ry90tg / -tl: a move along the stage's axes or the clip's.
    let i = clip(
        "d.rotate3DSelection({x: 0, y: 90, z: 0}, true); \
         d.translate3DSelection({x: 5, y: 6, z: 7}, true);",
    );
    let t: Vec<f64> = i
        .matrix_3d
        .as_deref()
        .unwrap()
        .split(' ')
        .map(|v| v.parse().unwrap())
        .collect();
    assert_eq!((t[12], t[13], t[14]), (1500.0, 120.0, 1540.0));
    assert_eq!(
        (
            i.center_point_3d_x,
            i.center_point_3d_y,
            i.center_point_3d_z
        ),
        (Some(75.0), Some(61.0), Some(7.0))
    );
    let i = clip(
        "d.rotate3DSelection({x: 0, y: 90, z: 0}, true); \
         d.translate3DSelection({x: 5, y: 6, z: 7}, false);",
    );
    let t: Vec<f64> = i
        .matrix_3d
        .as_deref()
        .unwrap()
        .split(' ')
        .map(|v| v.parse().unwrap())
        .collect();
    assert_eq!((t[12], t[13], t[14]), (1540.0, 120.0, 1300.0));
    assert_eq!(
        (
            i.center_point_3d_x,
            i.center_point_3d_y,
            i.center_point_3d_z
        ),
        (Some(77.0), Some(61.0), Some(-5.0))
    );
    // p3-c2 and p3-cr: the centre is set in the clip's own coordinates; turns go about it.
    let i = clip(
        "d.translate3DCenter({x: 100, y: 100, z: 10}); d.translate3DCenter({x: 10, y: 0, z: 0});",
    );
    assert_eq!(
        (
            i.center_point_3d_x,
            i.center_point_3d_y,
            i.center_point_3d_z
        ),
        (Some(30.0), Some(30.0), None)
    );
    let i = clip(
        "d.translate3DCenter({x: 100, y: 100, z: 0}); d.rotate3DSelection({x: 0, y: 0, z: 90}, true);",
    );
    let t: Vec<f64> = i
        .matrix_3d
        .as_deref()
        .unwrap()
        .split(' ')
        .map(|v| v.parse().unwrap())
        .collect();
    assert_eq!((t[12], t[13]), (5000.0, 200.0));
    // p3-t2d: a flat move on a 2D clip.
    let i = clip("d.translate3DSelection({x: 5, y: 6, z: 0}, true);");
    assert_eq!(
        i.matrix_3d.as_deref(),
        Some("1 0 0 0 0 1 0 0 0 0 1 0 100 120 0 1")
    );
}

/// addItem from another document; importSWF; loadCuepointXML; the stage's 3D view.
#[test]
fn items_imports_and_view() {
    let dir = std::env::temp_dir().join(format!("jsfl-docm-items-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("cues.xml"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<FLVCoreCuePoints version="1">
  <CuePoint><Time>1500</Time><Type>event</Type><Name>start &amp; go</Name>
    <Parameters><Parameter><Name>who</Name><Value>me</Value></Parameter></Parameters>
  </CuePoint>
  <CuePoint><Time>3000</Time><Type>navigation</Type><Name>two</Name></CuePoint>
</FLVCoreCuePoints>"#,
    )
    .unwrap();
    let uri = ide_jsfl::publishing::path_to_uri(&dir.to_string_lossy());
    let out = run(&format!(
        r#"
        var a = fl.createDocument("timeline");
        a.addNewRectangle({{left: 0, top: 0, right: 100, bottom: 50}}, 0);
        a.selectAll();
        a.convertToSymbol("movie clip", "Box", "top left");
        var b = fl.createDocument("timeline");
        fl.trace(b.addItem({{x: 300, y: 200}}, a.library.items[0]));
        var e = b.selection[0];
        fl.trace(b.library.items.length + " " + e.left + " " + e.top + " " + e.width);
        var c = b.loadCuepointXML("{uri}/cues.xml");
        fl.trace(c.length + " " + c[0].name + " " + c[0].time + " " + c[0].type + " " + c[0].parameters.who + " " + c[1].time);
        b.setStageViewAngle(80);
        b.setStageVanishingPoint({{x: 100, y: 50}});
        fl.trace(b.viewAngle3D + " " + b.vanishingPoint3D.x + " " + b.vanishingPoint3D.y);
        "#
    ));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        lines(&out),
        [
            "true",
            "1 250 175 100",
            "2 start & go 1.5 event me 3",
            "80 100 50",
        ]
    );
}
