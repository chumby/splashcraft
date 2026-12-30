//! What building widgets by script alone ran into (December 2026): a traced bitmap that stayed
//! floating, bold and italic that didn't take, binary FLAs that didn't open.

use std::path::Path;
use std::sync::Arc;

fn uri(p: &Path) -> String {
    ide_jsfl::publishing::path_to_uri(&p.to_string_lossy())
}

fn run(script: &str) -> ide_jsfl::Outcome {
    let out = ide_jsfl::run(script, Box::new(ide_jsfl::LocalFiles));
    assert_eq!(out.error, None, "{}", out.output);
    out
}

/// `importFile` of an SVG: a group on the stage, selected, or a graphic symbol.
#[test]
fn svg_imports_to_stage_and_library() {
    let dir = std::env::temp_dir().join(format!("jsfl-svg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("logo.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="40">
            <path d="M10 5H50V35H10Z" fill="#5E9C4E"/><circle cx="30" cy="20" r="5" fill="red"/>
            <text x="1" y="9">no fonts here</text></svg>"##,
    )
    .unwrap();
    std::fs::write(dir.join("bad.svg"), "<svg").unwrap();
    let at = uri(&dir);
    let out = run(&format!(
        r#"fl.createDocument("timeline"); var d = fl.getDocumentDOM();
        fl.trace(d.importFile("{at}/logo.svg", true) + " " + d.library.items.length + " "
            + d.library.items[0].itemType + " " + d.getTimeline().layers[0].frames[0].elements.length);
        fl.outputPanel.clear();
        d.importFile("{at}/logo.svg"); var e = d.selection[0], r = d.getSelectionRect();
        fl.trace([d.selection.length, e.elementType, r.left, r.top, r.right, r.bottom].join(" "));
        try {{ d.importFile("{at}/bad.svg"); fl.trace("imported"); }} catch (x) {{ fl.trace("refused"); }}
        fl.trace(d.getTimeline().layers[0].frames[0].elements.length);"#,
    ));
    std::fs::remove_dir_all(&dir).unwrap();
    let lines: Vec<&str> = out.output.lines().collect();
    assert!(
        lines[0].starts_with("logo.svg: left out in importing it: "),
        "{lines:?}"
    );
    assert_eq!(lines[1..], ["1 shape 10 5 50 35", "refused", "1"]);
}

/// `addItem` with another document's folder brings everything in it, subfolders too, and puts
/// nothing on the stage (how merging scripts copy libraries).
#[test]
fn add_item_takes_a_folder() {
    let out = run(
        r#"fl.createDocument("timeline"); var a = fl.getDocumentDOM();
        a.library.newFolder("f"); a.library.newFolder("f/g"); a.library.newFolder("f/empty");
        a.library.addNewItem("movie clip", "f/one"); a.library.addNewItem("graphic", "f/g/two");
        a.library.addNewItem("movie clip", "out");
        fl.createDocument("timeline"); var b = fl.getDocumentDOM();
        b.library.newFolder("f");
        var item = a.library.items[a.library.findItemIndex("f")];
        fl.trace(b.addItem({x: 0, y: 0}, item)); b.deleteSelection();
        var names = []; for each (var i in b.library.items) names.push(i.name);
        fl.trace(names.sort().join(" "));
        fl.trace(b.getTimeline().layers[0].frames[0].elements.length);
        fl.trace(b.addItem({x: 0, y: 0}, item) + " " + b.library.items.length);"#,
    );
    assert_eq!(out.output, "true\nf f/empty f/g f/g/two f/one\n0\ntrue 5\n");
}

/// Symbols copied from several documents keep the characters their text embeds, though every
/// document calls its font symbol "Font 1": the same face's are added up, another face's
/// comes under a free name. An empty field, filled in while the movie plays, counts too.
#[test]
fn copied_text_keeps_its_embedded_characters() {
    let out = run(r#"function make(folder, face, ranges, empty) {
            fl.createDocument("timeline"); var d = fl.getDocumentDOM();
            d.library.newFolder(folder); d.library.addNewItem("font", "Font 1");
            var f = d.library.items[d.library.findItemIndex("Font 1")];
            f.font = face; f.embedRanges = ranges;
            d.library.addNewItem("movie clip", folder + "/m"); d.library.editItem(folder + "/m");
            d.addNewText({left: 0, top: 0, right: 100, bottom: 20}); d.setTextString("x");
            d.setElementProperty("textType", "dynamic"); d.setElementTextAttr("face", f.font);
            if (empty) d.setTextString("");
            d.exitEditMode(); return d;
        }
        var all = [make("a", "Times-Roman", "1"), make("b", "Courier", "5", true), make("c", "Times-Roman", "3")];
        fl.createDocument("timeline"); var t = fl.getDocumentDOM();
        for each (var d in all) t.addItem({x: 0, y: 0}, d.library.items[d.library.findItemIndex("abc".charAt(all.indexOf(d)))]);
        var r = [];
        for each (var i in t.library.items) if (i.itemType == "font") r.push(i.name + " " + i.font + " " + i.embedRanges);
        fl.trace(r.sort().join(", "));"#);
    assert_eq!(out.output, "Font 1 Times-Roman 1|3, Font 2 Courier 5\n");
}

/// Scripts publish with the host's class folders (`splashcraft run-jsfl` and `mcp`: the
/// settings folder's `Classes`).
#[test]
fn publishing_finds_the_hosts_classes() {
    let dir = std::env::temp_dir().join(format!("script-classes-{}", std::process::id()));
    let classes = dir.join("Classes");
    std::fs::create_dir_all(&classes).unwrap();
    std::fs::write(classes.join("Foo.as"), "class Foo { function Foo() {} }").unwrap();
    let script = format!(
        r#"fl.createDocument("timeline"); var d = fl.getDocumentDOM(); d.asVersion = 2;
        d.getTimeline().layers[0].frames[0].actionScript = "var f:Foo = new Foo();";
        d.exportSWF("{0}/t.swf", true); fl.compilerErrors.save("{0}/e.txt");
        fl.trace(FLfile.read("{0}/e.txt").indexOf("Foo") < 0);"#,
        uri(&dir)
    );
    let with = classes.clone();
    let options = Arc::new(move || ide_publish::Options {
        class_paths: vec![with.clone()],
        ..Default::default()
    });
    let host = ide_jsfl::LocalFilesWith(options, None);
    let found = ide_jsfl::run(&script, Box::new(host));
    let without = ide_jsfl::run(&script, Box::new(ide_jsfl::LocalFiles));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((found.error, found.output.as_str()), (None, "true\n"));
    assert_eq!(without.output, "false\n");
}

/// Items a script holds follow their folder's rename and move (the chumby control panel's
/// merging script renames a folder, then the bitmaps in it by the items it holds).
#[test]
fn held_items_follow_their_folder() {
    let out = run(
        r#"fl.createDocument("timeline"); var l = fl.getDocumentDOM().library;
        l.newFolder("a"); l.newFolder("a/b"); l.newFolder("z"); l.addNewItem("graphic", "a/b/one"); l.addNewItem("graphic", "a/b/two");
        var held = l.items, r = [];
        function it(n) { return held[l.findItemIndex(n)]; }
        var b = it("a/b"), one = it("a/b/one"), two = it("a/b/two");
        l.selectItem("a/b"); l.renameItem("c");
        r.push(b.name, one.name, two.name, l.itemExists(one.name));
        l.moveToFolder("z", "a/c"); r.push(b.name, one.name);
        l.moveToFolder("a", one.name); r.push(one.name, two.name);
        l.selectItem(two.name); l.renameItem("three"); r.push(two.name);
        fl.trace(r.join(" "));"#,
    );
    assert_eq!(
        out.output,
        "a/c a/c/one a/c/two true z/c z/c/one a/one z/c/two z/c/three\n"
    );
}

/// `setFillColor` makes a selected gradient solid and keeps the toolbar's fill, as legacy 5.5 (4, 8
/// and 9); with nothing selected it is the toolbar's.
#[test]
fn fill_color_after_a_gradient() {
    let out = run(r##"var d = fl.createDocument("timeline");
        function grad() { d.setCustomFill({style: "radialGradient", colorArray: [0xFF0000, 0x0000FF],
            posArray: [0, 255], focalPoint: 0, linearRGB: false, overflow: "extend",
            matrix: {a: 0.05, b: 0, c: 0, d: 0.05, tx: 30, ty: 40}}); }
        d.setCustomStroke({style: "noStroke"});
        function oval() { d.addNewOval({left: 200, top: 200, right: 260, bottom: 260}, false, true); }
        function show(f) { return f.style == "solid" ? f.color : f.style; }
        function shapes() {
            var r = [], e = d.getTimeline().layers[0].frames[0].elements;
            for (var i = 0; i < e.length; i++) for (var c = 0; c < e[i].contours.length; c++)
                if (e[i].contours[c].interior) r.push(show(e[i].contours[c].fill));
            fl.trace(r.join() + " toolbar " + show(d.getCustomFill("toolbar")));
            d.selectAll(); if (d.selection.length) d.deleteSelection();
        }
        grad(); oval(); d.selectAll(); d.setFillColor("#ABCDEF"); d.selectNone(); shapes();
        grad(); oval(); d.selectAll(); d.setFillColor("#ABCDEF80"); d.selectNone(); shapes();
        grad(); oval(); d.selectAll(); d.setFillColor(null); d.selectNone(); shapes();
        grad(); d.setFillColor("#123456"); oval(); shapes();"##);
    assert_eq!(
        out.output,
        "#abcdef toolbar radialGradient\n#abcdef80 toolbar radialGradient\n \
         toolbar radialGradient\n#123456 toolbar #123456\n"
    );
}

/// A classic tween made on a guided layer starts on its guide at once, from any distance, as legacy
/// 5.5 (in50, out300); not straight up or across.
#[test]
fn a_guided_tween_starts_on_its_guide() {
    for (x, y, to) in [
        (193.9, 91.05, "171.55,135.8"),
        (-168.35, -34.15, "100,100"),
        (100.0, 60.0, "100,60"),
    ] {
        let out = run(&format!(
            r##"var d = fl.createDocument("timeline"), t = d.getTimeline();
            d.addNewRectangle({{left: 0, top: 0, right: 10, bottom: 10}}, 0, false, true);
            d.selectAll(); d.convertToSymbol("graphic", "Box", "center"); d.selectNone();
            t.insertFrames(19, false, 0); t.insertKeyframe(10); t.addMotionGuide();
            t.setSelectedLayers(0); t.currentFrame = 0;
            d.setCustomStroke({{style: "solid", thickness: 1, color: "#00FF00"}});
            d.addNewLine({{x: 100, y: 100}}, {{x: 300, y: 200}}); d.selectNone();
            var f = t.layers[1].frames, a = f[0].elements[0], b = f[10].elements[0];
            a.x = {x}; a.y = {y}; b.x = 300; b.y = 200;
            t.setSelectedLayers(1); t.createMotionTween(0, 10);
            a = t.layers[1].frames[0].elements[0]; fl.trace(a.x + "," + a.y);"##
        ));
        let at =
            |s: &str| -> Vec<f64> { s.trim().split(',').map(|v| v.parse().unwrap()).collect() };
        let (ours, theirs) = (at(&out.output), at(to));
        assert!(
            (ours[0] - theirs[0]).abs() < 0.11 && (ours[1] - theirs[1]).abs() < 0.11,
            "{ours:?} {theirs:?}"
        );
    }
}
