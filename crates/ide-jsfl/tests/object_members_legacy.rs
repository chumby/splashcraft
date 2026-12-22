//! The last members of fill, stroke, symbolInstance, text, textAttrs, timeline, frame, library,
//! toolObj, the panels and FLfile (gap analysis §8 step 8), against legacy 5.5's answers (logs
//! f2–f5). Where legacy 5.5's JSFL breaks (an abort, a value it doesn't keep, a member its manual
//! lists but it lacks) the test checks the fix instead and says so.

fn run(script: &str) -> ide_jsfl::Outcome {
    ide_jsfl::run(script, Box::new(ide_jsfl::LocalFiles))
}

fn lines(out: &ide_jsfl::Outcome) -> Vec<String> {
    assert_eq!(out.error, None, "{}", out.output);
    out.output.lines().map(str::to_owned).collect()
}

const J: &str = r##"
    function J(v) {
      if (v === undefined) return "undefined";
      if (v === null) return "null";
      if (typeof v == "object") {
        var s = [];
        for (var k in v) s.push(k + ":" + (typeof v[k] == "object" && v[k] !== null ? J(v[k]) : typeof v[k] == "string" ? '"' + v[k] + '"' : v[k]));
        return (v instanceof Array ? "[" : "{") + s.join(",") + (v instanceof Array ? "]" : "}");
      }
      return typeof v == "string" ? '"' + v + '"' : String(v);
    }
    function T(label, v) { fl.trace(label + " => " + J(v)); }
    var d = fl.createDocument("timeline");
    var tl = d.getTimeline();
"##;

/// symbolInstance's background colour (legacy 5.5 reads and sets it, saves nothing) and `filters`
/// listed but undefined without filters (f3-log.txt, f5-log.txt).
#[test]
fn instance_background_and_filters() {
    let out = run(&format!(
        r##"{J}
        d.addNewRectangle({{left: 10, top: 150, right: 60, bottom: 200}}, 0);
        d.selectAll();
        d.convertToSymbol("movie clip", "M", "top left");
        var inst = d.selection[0];
        T("inst bg", [inst.backgroundColor, inst.useBackgroundColor, inst.cacheAsBitmap, inst.bitmapRenderMode]);
        inst.cacheAsBitmap = true; inst.backgroundColor = "#336699";
        T("inst cache opaque", [inst.backgroundColor, inst.cacheAsBitmap]);
        inst = d.selection[0];
        inst.backgroundColor = 0x112233;
        T("inst set bg int", inst.backgroundColor);
        inst.usesBackgroundColor = true;
        T("uses", [inst.useBackgroundColor, inst.usesBackgroundColor]);
        T("filters", ["filters" in inst, typeof inst.filters]);
        "##
    ));
    assert_eq!(
        lines(&out),
        [
            r##"inst bg => [0:"#ffffff",1:false,2:false,3:"none"]"##,
            r##"inst cache opaque => [0:"#336699",1:true]"##,
            r##"inst set bg int => "#112233""##,
            "uses => [0:true,1:true]",
            r##"filters => [0:true,1:"undefined"]"##,
        ]
    );
}

/// Text accessibility by text type, characterSpacing (f3-log.txt). Fix: an input field's values are
/// saved (legacy 5.5 wrote them empty) and its tab index kept (it stayed 0).
#[test]
fn text_accessibility_and_character_spacing() {
    let out = run(&format!(
        r##"{J}
        d.addNewText({{left: 100, top: 250, right: 200, bottom: 280}}, "hi");
        var t = tl.layers[0].frames[0].elements[0];
        d.selectNone(); d.selection = [t];
        T("static text acc", [t.accName, t.description, t.shortcut, t.silent, t.tabIndex]);
        T("static characterSpacing", [t.textRuns[0].textAttrs.characterSpacing, t.textRuns[0].textAttrs.letterSpacing]);
        d.setElementTextAttr("characterSpacing", 7);
        t = tl.layers[0].frames[0].elements[0];
        T("setElementTextAttr characterSpacing", [t.textRuns[0].textAttrs.characterSpacing, t.textRuns[0].textAttrs.letterSpacing]);
        t.textType = "input";
        t = tl.layers[0].frames[0].elements[0];
        T("input text acc", [t.accName, t.description, t.shortcut, t.silent, t.tabIndex]);
        t.accName = "Nm"; t.description = "Desc"; t.shortcut = "Ctrl+i"; t.tabIndex = 3;
        t = tl.layers[0].frames[0].elements[0];
        T("input set acc", [t.accName, t.description, t.shortcut, t.silent, t.tabIndex]);
        t.textType = "dynamic";
        t = tl.layers[0].frames[0].elements[0];
        T("dynamic text acc", [t.accName, t.description, t.shortcut, t.silent, t.tabIndex]);
        "##
    ));
    assert_eq!(
        lines(&out),
        [
            "static text acc => [0:undefined,1:undefined,2:undefined,3:undefined,4:undefined]",
            "static characterSpacing => [0:0,1:0]",
            "setElementTextAttr characterSpacing => [0:7,1:7]",
            r##"input text acc => [0:"",1:"",2:"",3:false,4:0]"##,
            r##"input set acc => [0:"Nm",1:"Desc",2:"Ctrl+i",3:false,4:3]"##,
            r##"dynamic text acc => [0:undefined,1:"Desc",2:undefined,3:false,4:3]"##,
        ]
    );
    // The three strings set, as in f3-input.fla. Legacy 5.5 saved them empty (`accName=""
    // description="" shortcut=""`); SplashCraft saves them (jsfl-gaps B48, user's choice
    // 2026-12-08).
    let out = run(&format!(
        r##"{J}
        d.addNewText({{left: 100, top: 250, right: 200, bottom: 280}}, "hi");
        var t = tl.layers[0].frames[0].elements[0];
        t.textType = "input";
        t = tl.layers[0].frames[0].elements[0];
        t.accName = "Nm"; t.description = "Desc"; t.shortcut = "Ctrl+i";
        "##
    ));
    assert_eq!(out.error, None);
    let doc = &out.documents.last().unwrap().1;
    let x = ide_model::XmlNode::to_xml(&doc.dom);
    let xml = String::from_utf8(ide_xfl::xml::XmlDoc::new(x).to_bytes()).unwrap();
    assert!(
        xml.contains(
            r##"accName="Nm" description="Desc" shortcut="Ctrl+i" hasAccessibleData="true""##
        ),
        "{xml}"
    );
    let saved = String::from_utf8(doc.save().get("DOMDocument.xml").unwrap().to_vec()).unwrap();
    assert!(
        saved.contains(
            r##"accName="Nm" description="Desc" shortcut="Ctrl+i" hasAccessibleData="true""##
        ),
        "{saved}"
    );
}

/// Timeline: libraryItem, guides, Copy Motion as AS3; frame.tweenInstanceName (f3-log.txt).
/// Fixes: a scene's libraryItem is null (legacy 5.5: undefined), setGuidelines returns a Boolean
/// (legacy 5.5: 0), copyMotionAsAS3 exists, setting tweenInstanceName names the instance
/// (legacy 5.5: abort).
#[test]
fn timeline_and_frame_members() {
    let out = run(&format!(
        r##"{J}
        T("timeline libraryItem scene", tl.libraryItem);
        T("getGuidelines", tl.getGuidelines());
        T("setGuidelines", tl.setGuidelines('<guidelines><guideline direction="h">100</guideline><guideline direction="v">50</guideline></guidelines>'));
        T("getGuidelines after", d.getTimeline().getGuidelines());
        T("setGuidelines bad", d.getTimeline().setGuidelines("junk"));
        d.addNewRectangle({{left: 10, top: 150, right: 60, bottom: 200}}, 0);
        d.selectAll();
        d.convertToSymbol("movie clip", "M", "top left");
        d.selectNone();
        d.library.editItem("M");
        var i = d.getTimeline().libraryItem;
        T("timeline libraryItem symbol", i ? i.name + " " + i.itemType : i);
        d.exitEditMode();
        tl = d.getTimeline();
        tl.insertFrames(9, false, 0);
        tl.setSelectedFrames(0, 5);
        tl.createMotionTween();
        var fr = tl.layers[0].frames[0];
        // A classic tween: "" (as legacy 5.5 read it).
        T("tweenInstanceName", fr.tweenInstanceName);
        tl.setFrameProperty("tweenType", "none", 0, 5);
        tl.createMotionObject(0, 5);
        fr = d.getTimeline().layers[0].frames[0];
        T("motion object tweenInstanceName", [fr.tweenType, fr.tweenInstanceName]);
        fr.tweenInstanceName = "tw1";
        fr = d.getTimeline().layers[0].frames[0];
        T("tweenInstanceName set", [fr.tweenInstanceName, fr.elements[0].name]);
        tl = d.getTimeline();
        tl.setSelectedFrames(0, 5);
        tl.copyMotionAsAS3();
        "##
    ));
    assert_eq!(
        lines(&out),
        [
            "timeline libraryItem scene => null",
            "getGuidelines => \"<guidelines>\n</guidelines>\n\"",
            "setGuidelines => true",
            "getGuidelines after => \"<guidelines>\n<guideline direction=\"h\">100</guideline>\n<guideline direction=\"v\">50</guideline>\n</guidelines>\n\"",
            "setGuidelines bad => false",
            r##"timeline libraryItem symbol => "M movie clip""##,
            r##"tweenInstanceName => """##,
            r##"motion object tweenInstanceName => [0:"motion object",1:""]"##,
            r##"tweenInstanceName set => [0:"tw1",1:"tw1"]"##,
        ]
        .iter()
        .flat_map(|l| l.lines().map(str::to_owned))
        .collect::<Vec<_>>()
    );
    match out.requests.as_slice() {
        [ide_jsfl::AppRequest::CopyText(code)] => assert!(code.contains("tw1"), "{code}"),
        r => panic!("{r:?}"),
    }
}
