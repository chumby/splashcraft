//! JSFL members added for batch and Commands-menu scripts (gap analysis §6, items 3–10):
//! FLfile's file calls, editing inside symbols, timeline and library queries, the
//! selection's fill and stroke setters, the script clipboard, object lookup, alert /
//! confirm / prompt without a user interface.

fn run(script: &str) -> ide_jsfl::Outcome {
    ide_jsfl::run(script, Box::new(ide_jsfl::LocalFiles))
}

fn lines(out: &ide_jsfl::Outcome) -> Vec<String> {
    assert_eq!(out.error, None, "{}", out.output);
    out.output.lines().map(str::to_owned).collect()
}

#[test]
fn flfile_calls() {
    let dir = std::env::temp_dir().join(format!("jsfl-flfile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("a.fla"), b"12345").unwrap();
    std::fs::write(dir.join("b.txt"), b"x").unwrap();
    let uri = ide_jsfl::publishing::path_to_uri(&dir.to_string_lossy());
    let out = run(&format!(
        r#"
        var d = "{uri}/";
        fl.trace(FLfile.listFolder(d).join(","));
        fl.trace(FLfile.listFolder(d, "files").join(","));
        fl.trace(FLfile.listFolder(d, "directories").join(","));
        fl.trace(FLfile.listFolder(d + "*.fla").join(","));
        fl.trace(FLfile.getSize(d + "a.fla"));
        fl.trace(FLfile.getModificationDate(d + "a.fla").length);
        fl.trace(FLfile.getAttributes(d + "sub"));
        fl.trace(FLfile.copy(d + "a.fla", d + "c.fla") + " " + FLfile.copy(d + "a.fla", d + "c.fla"));
        fl.trace(FLfile.remove(d + "b.txt") + " " + FLfile.exists(d + "b.txt"));
        fl.trace(FLfile.platformPathToURI(FLfile.uriToPlatformPath(d + "a.fla")) === d + "a.fla");
        "#
    ));
    assert_eq!(
        lines(&out),
        [
            "a.fla,b.txt,sub",
            "a.fla,b.txt",
            "sub",
            "a.fla",
            "5",
            "8",
            "D",
            "true false",
            "true false",
            "true",
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn editing_symbols_queries_and_setters() {
    let out = run(r##"
        var doc = fl.createDocument();
        doc.addNewRectangle({left: 10, top: 10, right: 60, bottom: 40}, 0);
        doc.selectAll();
        doc.convertToSymbol("movie clip", "Box", "top left");
        doc.selection[0].name = "box1";
        // enterEditMode: the selected instance's symbol; edits go there.
        doc.enterEditMode("inPlace");
        fl.trace("editing " + doc.getTimeline().name);
        doc.addNewOval({left: 100, top: 0, right: 120, bottom: 20});
        doc.exitEditMode();
        fl.trace("back " + doc.getTimeline().name);
        // library.editItem by name, then out again.
        fl.trace(doc.library.editItem("Box") + " " + doc.getTimeline().name);
        doc.exitEditMode();
        var box = doc.library.items[doc.library.findItemIndex("Box")];
        var shape = box.timeline.layers[0].frames[0].elements[0];
        fl.trace("box shape wider " + (shape.width > 100));
        // Library queries.
        doc.library.selectItem("Box");
        fl.trace(doc.library.getSelectedItems().length + " " + doc.library.getItemType() + " " +
          doc.library.getItemProperty("symbolType") + " " + doc.library.getItemType("Box"));
        doc.library.selectAll(false);
        fl.trace("selected " + doc.library.getSelectedItems().length);
        // Timeline queries.
        var tl = doc.getTimeline();
        tl.addNewLayer("Top");
        tl.insertFrames(4, true, 0);
        tl.layers[1].frames[0].name = "start";
        fl.trace(tl.findLayerIndex("Top") + " " + tl.findLayerIndex("Nope"));
        tl.setSelectedLayers(1);
        tl.setSelectedFrames(0, 3);
        fl.trace(tl.getSelectedFrames().join(","));
        fl.trace(tl.getFrameProperty("name") + " " + tl.getLayerProperty("name"));
        tl.selectAllFrames();
        fl.trace(tl.getSelectedFrames().join(",") + " " + tl.getSelectedLayers().join(","));
        // Fill and stroke of the selection.
        tl.currentLayer = 1;
        doc.selectAll();
        doc.setFillColor("#FF0000");
        doc.setStroke("#00FF00", 3, "solid");
        fl.trace(doc.getCustomFill().color + " " + doc.getCustomStroke().color + " " + doc.getCustomStroke().thickness);
        doc.swapStrokeAndFill();
        fl.trace(doc.getCustomFill().color + " " + doc.getCustomStroke().color);
        // Lookup.
        var found = fl.findObjectInDocByName("box1", doc);
        fl.trace(found.length + " " + found[0].obj.libraryItem.name + " " + fl.findObjectInDocByType("instance", doc).length);
        fl.trace(fl.findDocumentDOM(doc.id) === doc);
        // No user interface here: Cancel.
        fl.trace(confirm("Sure?") + " " + prompt("Name", "x") + " " + fl.browseForFileURL("open"));
        fl.trace("script " + JSON.stringify(fl.scriptURI));
    "##);
    assert_eq!(
        lines(&out),
        [
            "editing Box",
            "back Scene 1",
            "true Box",
            "box shape wider true",
            "1 movie clip movie clip movie clip",
            "selected 0",
            "0 undefined",
            "1,0,3",
            "start Layer 1",
            "0,0,5,1,0,5 0,1",
            "#ff0000 #00ff00 3",
            "#00ff00 #ff0000",
            "1 Box 1",
            "true",
            "false null null",
            "script \"\"",
        ]
    );
}

#[test]
fn script_clipboard() {
    let out = run(r#"
        var doc = fl.createDocument();
        doc.addNewRectangle({left: 10, top: 10, right: 60, bottom: 40}, 0);
        doc.selectAll();
        doc.group();
        doc.clipCopy();
        doc.clipPaste(true);
        var els = doc.getTimeline().layers[0].frames[0].elements;
        fl.trace(els.length + " " + els[1].left + "," + els[1].top);
        doc.clipPaste();
        els = doc.getTimeline().layers[0].frames[0].elements;
        fl.trace(els.length + " " + (els[2].left + els[2].width / 2) + "," + (els[2].top + els[2].height / 2));
        doc.selectAll();
        doc.clipCut();
        fl.trace(doc.getTimeline().layers[0].frames[0].elements.length);
    "#);
    assert_eq!(lines(&out), ["2 10,10", "3 275,200", "0"]);
}

#[test]
fn publish_profiles_and_versions() {
    let out = run(r#"
        var doc = fl.createDocument();
        fl.trace(doc.publishProfiles.join(",") + " " + doc.currentPublishProfile + " " + doc.asVersion);
        fl.trace(doc.setPlayerVersion("8") + " " + doc.asVersion);
        doc.asVersion = 1;
        fl.trace(doc.asVersion + " " + /<Version>8</.test(doc.exportPublishProfileString()));
        fl.trace(doc.setPlayerVersion("FlashLite40") + " " + doc.setPlayerVersion("nope"));
        var i = doc.addNewPublishProfile("Second");
        fl.trace(i + " " + doc.currentPublishProfile + " " + doc.publishProfiles.join(","));
        fl.trace(doc.duplicatePublishProfile() + " " + doc.currentPublishProfile);
        fl.trace(doc.renamePublishProfile("Third") + " " + doc.publishProfiles.join(","));
        doc.currentPublishProfile = "Default";
        fl.trace(doc.currentPublishProfile);
        var xml = doc.exportPublishProfileString().replace('name="Default"', 'name="Imported"');
        fl.trace(doc.importPublishProfileString(xml) + " " + doc.currentPublishProfile);
        fl.trace(doc.deletePublishProfile() + " " + doc.publishProfiles.join(","));
    "#);
    assert_eq!(
        lines(&out),
        [
            "Default Default 3",
            "true 2",
            "1 true",
            "true false",
            "1 Second Default,Second",
            "2 Second copy",
            "true Default,Second,Third",
            "Default",
            "3 Imported",
            "0 Default,Second,Third",
        ]
    );
}

#[test]
fn actions_panel_on_the_current_frame() {
    let out = run(r#"
        var doc = fl.createDocument();
        var ap = fl.actionsPanel;
        fl.trace(JSON.stringify(ap.getText()) + " " + ap.hasSelection());
        ap.setText("stop();");
        fl.trace(doc.getTimeline().layers[0].frames[0].actionScript);
        ap.setSelection(0, 4);
        fl.trace(ap.getSelectedText() + " " + ap.hasSelection());
        ap.replaceSelectedText("play");
        fl.trace(ap.getText() + " " + ap.getSelection().startIndex);
    "#);
    assert_eq!(
        lines(&out),
        ["\"\" false", "stop();", "stop true", "play(); 4"]
    );
}

/// `setSelectedFrames` on a motion tween takes in its whole span, as legacy 5.5 reads it back; on
/// plain frames it keeps the range.
#[test]
fn selected_frames_take_whole_motion_span() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.addNewRectangle({ left: 100, top: 100, right: 200, bottom: 160 }, 0, false, true);
        doc.selectAll();
        doc.convertToSymbol("movie clip", "Box", "center");
        var tl = doc.getTimeline();
        tl.insertFrames(29, true, 0);
        tl.setSelectedFrames(14, 15);
        fl.trace(tl.getSelectedFrames().join(","));
        tl.createMotionObject(0, 29);
        tl.setSelectedFrames(14, 15);
        fl.trace(tl.getSelectedFrames().join(","));
    "#);
    assert_eq!(lines(&out), ["0,14,15", "0,0,30"]);
}

/// `library.items[i].timeline` of a symbol that isn't being edited: its elements' and
/// frames' properties write to that symbol (the chumby clock test named a digit clip's
/// segments this way), and the edited timeline, layer and selection stay as they were.
#[test]
fn library_item_timelines_are_live() {
    let out = run(r##"
        var doc = fl.createDocument();
        doc.addNewRectangle({left: 10, top: 10, right: 60, bottom: 40}, 0);
        doc.selectAll();
        doc.convertToSymbol("movie clip", "Inner", "top left");
        doc.selectAll();
        doc.convertToSymbol("movie clip", "Outer", "top left");
        doc.selection[0].name = "outer1";
        var item = doc.library.items.filter(function (i) { return i.name == "Outer"; })[0];
        var el = item.timeline.layers[0].frames[0].elements[0];
        el.name = "inner1";
        el.x = 5;
        item.timeline.layers[0].frames[0].actionScript = "stop();";
        item.timeline.layers[0].frames[0].name = "start";
        fl.trace(doc.getTimeline().name + " " + doc.selection.length + " " + doc.selection[0].name);
        var again = doc.library.items.filter(function (i) { return i.name == "Outer"; })[0];
        var f = again.timeline.layers[0].frames[0];
        fl.trace(f.elements[0].name + " " + f.elements[0].x + " " + f.actionScript + " " + f.name);
        doc.library.editItem("Outer");
        fl.trace(doc.getTimeline().layers[0].frames[0].elements[0].name);
        doc.getTimeline().layers[0].frames[0].elements[0].name = "edited";
        doc.exitEditMode();
        fl.trace(item.timeline.layers[0].frames[0].elements[0].name);
        "##);
    assert_eq!(
        lines(&out),
        [
            "Scene 1 1 outer1",
            "inner1 5 stop(); start",
            "inner1",
            "edited"
        ]
    );
}
