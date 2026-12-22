//! SplashCraft's JSFL extensions: calls for what legacy 5.5's JSFL could not reach.

struct NoFiles;

impl ide_jsfl::Host for NoFiles {
    fn read(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn write(&mut self, _: &str, _: &[u8], _: bool) -> bool {
        true
    }
    fn exists(&mut self, _: &str) -> bool {
        false
    }
    fn create_folder(&mut self, _: &str) -> bool {
        true
    }
}

fn run(script: &str) -> Vec<String> {
    let out = ide_jsfl::run(script, Box::new(NoFiles));
    assert_eq!(out.error, None, "{}", out.output);
    out.output.lines().map(str::to_owned).collect()
}

/// A movie clip tweened over 30 frames, moved at frame 20 (a position key there).
const TWEEN: &str = r#"
    var doc = fl.createDocument("timeline");
    doc.addNewRectangle({ left: 100, top: 100, right: 200, bottom: 160 }, 0, false, true);
    doc.selectAll();
    doc.convertToSymbol("movie clip", "Box", "center");
    var tl = doc.getTimeline();
    tl.insertFrames(29, true, 0);
    tl.createMotionObject(0, 29);
    tl.currentFrame = 20;
    doc.selectAll();
    doc.moveSelectionBy({ x: 100, y: 0 });
    function spans() {
        var out = [], fs = tl.layers[0].frames;
        for (var i = 0; i < fs.length; i++) if (fs[i].startFrame == i) out.push(i + ":" + fs[i].duration);
        return out.join(" ");
    }
    function keys(f) {
        var x = tl.layers[0].frames[f].getMotionObjectXML();
        var m = x.match(/<Keyframe /g);
        return m ? m.length : 0;
    }
"#;

/// A1/A6: Split Motion and Join Motions, Reverse Keyframes.
#[test]
fn motion_spans_split_join_reverse() {
    let out = run(&format!(
        r#"{TWEEN}
        fl.trace(spans());
        tl.splitMotion(10);
        fl.trace(spans());
        tl.joinMotion(0, 30);
        fl.trace(spans());
        var before = tl.layers[0].frames[0].getMotionObjectXML();
        tl.reverseKeyframes(5);
        fl.trace(tl.layers[0].frames[0].getMotionObjectXML() != before);
        tl.convertToFrameByFrame(5);
        fl.trace(tl.layers[0].frames[0].isMotionObject() + " " + tl.layers[0].frames[5].startFrame);
    "#
    ));
    assert_eq!(out, ["0:30", "0:10 10:20", "0:30", "true", "false 5"]);
}

/// A7: property keyframes, View Keyframes, Copy / Paste Properties.
#[test]
fn motion_property_keyframes_and_view() {
    let out = run(&format!(
        r#"{TWEEN}
        var k0 = keys(0);
        tl.insertPropertyKeyframe("position", 5);
        fl.trace(keys(0) - k0);
        tl.clearPropertyKeyframe("position", 5);
        fl.trace(keys(0) - k0);
        fl.trace(tl.getViewKeyframes(0).join(","));
        tl.setViewKeyframes(["position", "rotation"], 0);
        fl.trace(tl.getViewKeyframes(0).join(","));
        fl.trace(tl.copyMotionProperties(20));
        tl.pasteMotionProperties(8, ["position"]);
        fl.trace(keys(0) > k0);
        var bad = "";
        try {{ tl.insertPropertyKeyframe("size", 5); }} catch (e) {{ bad = String(e); }}
        fl.trace(bad.indexOf("unknown property group") >= 0);
    "#
    ));
    assert_eq!(
        out,
        [
            "2",
            "0",
            "position,scale,skew,rotation,color,filter",
            "position,rotation",
            "true",
            "true",
            "true"
        ]
    );
}

/// A1: shape hints on a shape tween.
#[test]
fn shape_hints() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        var tl = doc.getTimeline();
        doc.addNewRectangle({ left: 100, top: 100, right: 200, bottom: 200 }, 0, true, false);
        tl.insertBlankKeyframe(10);
        doc.addNewOval({ left: 300, top: 100, right: 400, bottom: 200 }, true, false);
        tl.setFrameProperty("tweenType", "shape", 0, 1);
        function show(f) {
            return tl.getShapeHints(f).map(function (h) {
                return h.name + " " + h.start.x + "," + h.start.y + " " + h.end.x + "," + h.end.y;
            }).join("; ");
        }
        fl.trace(tl.addShapeHint(0) + " " + tl.addShapeHint(0));
        fl.trace(show(0));
        tl.setShapeHint("a", { x: 100, y: 100 }, { x: 350, y: 100 }, 0);
        fl.trace(show(10));
        tl.removeShapeHint("b", 0);
        fl.trace(show(0));
        tl.removeAllShapeHints(0);
        fl.trace(tl.getShapeHints(0).length);
        var bad = "";
        try { tl.getShapeHints(5); } catch (e) { bad = String(e); }
        fl.trace(bad.indexOf("no shape tween") >= 0);
    "#);
    assert_eq!(
        out,
        [
            "a b",
            "a 150,150 350,150; b 150,150 350,150",
            "a 100,100 350,100; b 150,150 350,150",
            "a 100,100 350,100",
            "0",
            "true"
        ]
    );
}

/// A8: Paste Motion Special with only some properties.
#[test]
fn paste_motion_special() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.addNewRectangle({ left: 0, top: 0, right: 20, bottom: 20 }, 0, false, true);
        doc.selectAll();
        doc.convertToSymbol("movie clip", "A", "top left");
        var tl = doc.getTimeline();
        tl.insertKeyframe(10);
        doc.selectAll();
        doc.moveSelectionBy({ x: 100, y: 50 });
        doc.rotateSelection(45);
        tl.createMotionTween(0, 1);
        tl.setSelectedFrames(0, 11);
        tl.copyMotion();
        tl.addNewLayer("B");
        tl.currentFrame = 0;
        doc.addNewRectangle({ left: 200, top: 200, right: 220, bottom: 220 }, 0, false, true);
        doc.selection = tl.layers[0].frames[0].elements;
        doc.convertToSymbol("movie clip", "B", "top left");
        tl.setSelectedFrames(0, 1);
        tl.pasteMotion({ rotation: false, scaleX: false, scaleY: false });
        var fs = tl.layers[0].frames;
        var e = fs[10].elements[0];
        fl.trace(fs[10].startFrame + " " + Math.round(e.rotation) + " " + Math.round(e.x));
        tl.setSelectedFrames(0, 1);
        tl.pasteMotion();
        fl.trace(Math.round(tl.layers[0].frames[10].elements[0].rotation));
    "#);
    assert_eq!(out, ["10 0 300", "45"]);
}

/// A3: an armature's layer reads "armature"; A12: Synchronize Symbols.
#[test]
fn synchronize_symbols() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.addNewRectangle({ left: 0, top: 0, right: 20, bottom: 20 }, 0, false, true);
        doc.selectAll();
        doc.convertToSymbol("graphic", "G", "top left");
        doc.library.editItem("G");
        doc.getTimeline().insertFrames(9, true, 0);
        doc.exitEditMode();
        var tl = doc.getTimeline();
        tl.insertKeyframe(12);
        tl.synchronizeSymbols(12);
        fl.trace(tl.layers[0].frames[12].elements[0].firstFrame);
    "#);
    assert_eq!(out, ["2"]);
}

/// A4/A5: a movie clip's 3D angles, Z and centre point, and the document's perspective.
#[test]
fn three_d_properties() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.addNewRectangle({ left: 100, top: 100, right: 200, bottom: 160 }, 0, false, true);
        doc.selectAll();
        doc.convertToSymbol("movie clip", "Box", "center");
        var e = doc.getTimeline().layers[0].frames[0].elements[0];
        fl.trace([e.rotationX, e.rotationY, e.rotationZ, e.z, e.centerPoint3DX, e.centerPoint3DY].join(" "));
        e.rotationY = 30;
        e.z = 50;
        e = doc.getTimeline().layers[0].frames[0].elements[0];
        fl.trace([e.rotationX, e.rotationY, e.z].join(" "));
        e.centerPoint3DX = 120;
        e = doc.getTimeline().layers[0].frames[0].elements[0];
        fl.trace(e.centerPoint3DX + " " + e.rotationY);
        fl.trace(doc.viewAngle3D + " " + doc.vanishingPoint3D.x + "," + doc.vanishingPoint3D.y);
        doc.viewAngle3D = 70;
        doc.vanishingPoint3D = { x: 100, y: 50 };
        fl.trace(doc.viewAngle3D + " " + doc.vanishingPoint3D.x + "," + doc.vanishingPoint3D.y);
        doc.addNewRectangle({ left: 300, top: 300, right: 320, bottom: 320 }, 0, false, true);
        var g = doc.getTimeline().layers[0].frames[0].elements.filter(function (x) {
            return x.elementType == "shape";
        })[0];
        fl.trace(g.elementType + " " + g.rotationX);
    "#);
    assert_eq!(
        out,
        [
            "0 0 0 0 150 130",
            "0 30 50",
            "120 30",
            "55 275,200",
            "70 100,50",
            "shape undefined"
        ]
    );
}

/// A9: the Behaviors panel from JSFL: definitions, add, list, change event, edit, move,
/// remove, on an instance and on a frame.
#[test]
fn behaviors() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.asVersion = 2;
        var names = fl.getBehaviorDefinitions().map(function (d) { return d.name; });
        fl.trace(names.indexOf("Go to and Play") >= 0 && names.indexOf("Bring to Front") >= 0);
        doc.addNewRectangle({ left: 0, top: 0, right: 20, bottom: 20 }, 0, false, true);
        doc.selectAll();
        doc.convertToSymbol("movie clip", "mc", "top left");
        doc.addBehavior("Bring to Front");
        doc.addBehavior("Go to and Play", { frame: "5" }, "press");
        function show() {
            return doc.getBehaviors().map(function (b) {
                return b.name + "@" + b.eventLabel + (b.values && b.values.frame ? "=" + b.values.frame : "");
            }).join(" | ");
        }
        fl.trace(show());
        doc.setBehaviorEvent(0, { key: "Left" });
        fl.trace(show());
        doc.editBehavior(1, { frame: "9" });
        fl.trace(show());
        doc.removeBehavior(0);
        doc.removeBehavior(0);
        fl.trace(JSON.stringify(doc.selection[0].actionScript));
        doc.selectNone();
        doc.addBehavior("Bring to Front");
        fl.trace(show());
        var bad = "";
        try { doc.addBehavior("No Such Thing"); } catch (e) { bad = String(e); }
        fl.trace(bad);
    "#);
    assert_eq!(
        out,
        [
            "true",
            "Bring to Front@On Release | Go to and Play@On Press=5",
            "Bring to Front@On Key Press | Go to and Play@On Press=5",
            "Bring to Front@On Key Press | Go to and Play@On Press=9",
            "\"\"",
            "Bring to Front@null",
            "Error: no behavior named \"No Such Thing\""
        ]
    );
}

/// Files kept in memory, shared with the test.
#[derive(Clone, Default)]
struct Mem(std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Vec<u8>>>>);

impl ide_jsfl::Host for Mem {
    fn read(&mut self, uri: &str) -> Option<Vec<u8>> {
        self.0.borrow().get(uri).cloned()
    }
    fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool {
        let mut m = self.0.borrow_mut();
        let e = m.entry(uri.to_owned()).or_default();
        if !append {
            e.clear();
        }
        e.extend_from_slice(data);
        true
    }
    fn exists(&mut self, uri: &str) -> bool {
        self.0.borrow().contains_key(uri)
    }
    fn create_folder(&mut self, _: &str) -> bool {
        true
    }
}

/// A10: the Strings panel from JSFL: settings, IDs on fields, the table, the stage
/// language, and the XLIFF files written on saving and read again.
#[test]
fn strings() {
    let mem = Mem::default();
    let out = ide_jsfl::run(
        r#"
        var doc = fl.createDocument("timeline");
        doc.setStringsSettings({ languages: ["en", "de"], defaultLanguage: "en" });
        var s = doc.getStringsSettings();
        fl.trace(s.languages.join(",") + " " + s.defaultLanguage + " " + s.stageLanguage + " " + s.replace);
        doc.addNewText({ left: 10, top: 10, right: 200, bottom: 40 }, "Hello");
        var t = doc.getTimeline().layers[0].frames[0].elements[0];
        var bad = "";
        try { t.localizationStringID = "IDS_HELLO"; } catch (e) { bad = String(e); }
        fl.trace(bad);
        doc.selectAll();
        doc.setElementProperty("textType", "dynamic");
        t = doc.getTimeline().layers[0].frames[0].elements[0];
        t.localizationStringID = "IDS_HELLO";
        doc.setString("IDS_HELLO", "en", "Hello");
        doc.setString("IDS_HELLO", "de", "Hallo");
        fl.trace(JSON.stringify(doc.getStrings()));
        doc.setStageLanguage("de");
        t = doc.getTimeline().layers[0].frames[0].elements[0];
        fl.trace(t.getTextString() + " " + t.localizationStringID + " " + doc.getStringsSettings().stageLanguage);
        fl.saveDocument(doc, "file:///w/st.fla");
        doc.close(false);
        var d2 = fl.openDocument("file:///w/st.fla");
        fl.trace(JSON.stringify(d2.getStrings()));
    "#,
        Box::new(mem.clone()),
    );
    assert_eq!(out.error, None, "{}", out.output);
    let lines: Vec<&str> = out.output.lines().collect();
    assert_eq!(
        lines,
        [
            "de (German),en (English) en (English) en auto",
            "Static text cannot have an ID associated with it.",
            r#"[{"id":"IDS_HELLO","strings":{"de":"Hallo","en":"Hello"}}]"#,
            "Hallo IDS_HELLO de",
            r#"[{"id":"IDS_HELLO","strings":{"de":"Hallo","en":"Hello"}}]"#,
        ]
    );
    let files = mem.0.borrow();
    assert!(files.contains_key("file:///w/de/st_de.xml"));
    assert!(String::from_utf8_lossy(&files["file:///w/en/st_en.xml"]).contains("Hello"));
}

/// A11: the Deco tool and Spray Brush from JSFL, with settings and a library symbol.
#[test]
fn deco_and_spray() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        var s = doc.getDecoSettings();
        fl.trace(s.effect + " " + s.vine.animate + " " + s.spray.width);
        doc.addNewRectangle({ left: 0, top: 0, right: 16, bottom: 10 }, 0, false, true);
        doc.selectAll();
        doc.convertToSymbol("graphic", "dot", "center");
        doc.deleteSelection();
        fl.trace(doc.decoPaint({ x: 275, y: 200 }, { effect: "symmetryBrush", moduleSymbol: ["dot"] }));
        var els = doc.getTimeline().layers[0].frames[0].elements;
        fl.trace(els.length + " " + els[0].elementType + " " + els[0].members.length + " " + els[0].members[0].libraryItem.name);
        doc.sprayPaint([{ x: 100, y: 100 }, { x: 140, y: 100 }]);
        fl.trace(doc.getTimeline().layers[0].frames[0].elements.length);
        doc.getTimeline().currentFrame = 0;
        fl.trace(doc.decoPaint({ x: 275, y: 200 }, { effect: "particleSystem" }) + " " + doc.getTimeline().frameCount);
        var bad = "";
        try { doc.setDecoSettings({ effect: "nope" }); } catch (e) { bad = String(e); }
        fl.trace(bad.indexOf("settings:") == 0);
    "#);
    assert_eq!(
        out,
        [
            "vineFill false 92",
            "true",
            "1 shape 8 dot",
            "2",
            "true 30",
            "true"
        ]
    );
}

/// A14/A15: choosing any tool, the tools' options, and the toolbar given back to the host.
#[test]
fn tools_and_options() {
    let out = ide_jsfl::run(
        r#"
        fl.trace(fl.tools.activeToolName + " " + fl.tools.brushSize + " " + fl.tools.brushShape);
        fl.selectTool("bone");
        fl.tools.brushSize = 25;
        fl.tools.brushShape = "slant2";
        fl.tools.gapSize = "medium";
        fl.tools.lockFill = true;
        fl.tools.eraserMode = "fills";
        fl.tools.lassoPolygonMode = true;
        fl.trace([fl.tools.activeToolName, fl.tools.brushSize, fl.tools.brushShape, fl.tools.gapSize,
            fl.tools.lockFill, fl.tools.eraserMode, fl.tools.lassoPolygonMode].join(" "));
        var bad = [];
        try { fl.selectTool("nope"); } catch (e) { bad.push(String(e)); }
        try { fl.tools.brushSize = 0; } catch (e) { bad.push(String(e)); }
        fl.trace(bad.join(" | "));
    "#,
        Box::new(NoFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    assert_eq!(
        out.output.lines().collect::<Vec<_>>(),
        [
            "arrow 10 round",
            "bone 25 slant2 medium true fills true",
            "Error: tool: unknown tool \"nope\" | Error: brushSize: a size of 1 to 200 pixels"
        ]
    );
    let t = out.toolbar.unwrap().tools;
    assert_eq!(t.tool.as_deref(), Some("bone"));
    assert_eq!(t.brush_size, 25.0);
    assert!(t.lock_fill && t.lasso_polygon);
}

/// A2/A3: IK from JSFL: a bone between two instances, the armature's layer, its settings,
/// a bone's settings, poses, Remove Armature.
#[test]
fn ik_armature() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.addNewRectangle({ left: 100, top: 100, right: 140, bottom: 120 }, 0, false, true);
        doc.selectAll();
        doc.convertToSymbol("movie clip", "seg", "center");
        doc.selectNone();
        doc.addNewRectangle({ left: 200, top: 100, right: 240, bottom: 120 }, 0, false, true);
        doc.selection = doc.getTimeline().layers[0].frames[0].elements.filter(function (e) {
            return e.elementType == "shape";
        });
        doc.convertToSymbol("movie clip", "seg2", "center");
        var els = doc.getTimeline().layers[0].frames[0].elements;
        doc.addBone(els[0], els[1]);
        var tl = doc.getTimeline();
        var n = -1;
        for (var i = 0; i < tl.layers.length; i++) if (tl.layers[i].layerType == "armature") n = i;
        fl.trace(n >= 0);
        tl.currentLayer = n;
        var arm = tl.getArmature(0);
        fl.trace(arm.type + " " + arm.bones.length + " " + arm.poses.join(","));
        var bone = arm.bones[0].node;
        tl.setArmatureProperties({ type: "runtime", style: "wire" }, 0);
        tl.setBoneProperties(bone, { pinned: true, rotation: { constrained: true, min: -45, max: 45 } }, 0);
        arm = tl.getArmature(0);
        var b = arm.bones[0].settings;
        fl.trace(arm.type + " " + arm.style + " " + b.pinned + " " + b.rotation.constrained + " " + b.rotation.min);
        tl.setArmatureProperties({ type: "authortime" }, 0);
        tl.setBoneProperties(bone, { pinned: false, rotation: { constrained: false } }, 0);
        tl.insertFrames(19, false, 0);
        tl.insertPose(10);
        fl.trace(tl.getArmature(0).poses.join(","));
        tl.poseBone(bone, { x: 160, y: 200 }, 10);
        var moved = tl.getArmature(10).bones[0];
        fl.trace(Math.round(moved.y) > 120);
        tl.copyPose(10);
        tl.clearPose(10);
        fl.trace(tl.getArmature(0).poses.join(","));
        tl.removeArmature(0);
        fl.trace(tl.layers[n].layerType + " " + (tl.layers[n].frames[0].elements.length));
    "#);
    assert_eq!(
        out,
        [
            "true",
            "authortime 1 0",
            "runtime wire true true -45",
            "0,10",
            "true",
            "0",
            "normal 2"
        ]
    );
}

/// A2: bones in a shape, and the Bind tool's edits.
#[test]
fn ik_shape_bind() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.addNewRectangle({ left: 100, top: 180, right: 400, bottom: 220 }, 0, false, true);
        var shape = doc.getTimeline().layers[0].frames[0].elements[0];
        doc.addShapeBone(shape, { x: 120, y: 200 }, { x: 250, y: 200 });
        var tl = doc.getTimeline();
        var n = -1;
        for (var i = 0; i < tl.layers.length; i++) if (tl.layers[i].layerType == "armature") n = i;
        tl.currentLayer = n;
        var a = tl.getArmature(0);
        doc.addShapeBone(tl.layers[n].frames[0].elements[0], { x: 250, y: 200 }, { x: 380, y: 200 }, a.bones[0].node);
        a = tl.getArmature(0);
        fl.trace(a.shape + " " + a.bones.length);
        var pts = tl.getShapeBindings(0);
        var first = a.bones[0].node, second = a.bones[1].node;
        var i0 = -1;
        for (var k = 0; k < pts.length; k++) if (pts[k].bones.indexOf(second) >= 0 && pts[k].bones.indexOf(first) < 0) i0 = k;
        tl.bindShape("only", [i0], first, 0);
        fl.trace(tl.getShapeBindings(0)[i0].bones.join(","));
        tl.bindShape("add", [i0], second, 0);
        fl.trace(tl.getShapeBindings(0)[i0].bones.join(",") == first + "," + second);
    "#);
    assert_eq!(out[0], "true 2");
    assert_eq!(out[2], "true");
}

/// A17/A18/A19/A23: Find and Replace, the library clipboard between documents, view
/// settings, ruler units and Auto-Save.
#[test]
fn find_library_view_document() {
    let out = run(r#"
        var doc = fl.createDocument("timeline");
        doc.addNewText({ left: 10, top: 10, right: 200, bottom: 40 }, "Hello world");
        var rows = doc.findAndReplace({ find: "world" });
        fl.trace(rows.length + " " + rows[0].matched);
        doc.findAndReplace({ find: "world", replace: "there" });
        fl.trace(doc.getTimeline().layers[0].frames[0].elements[0].getTextString());
        var v = doc.getViewSettings();
        fl.trace(v.gridVisible + " " + v.guidesAccuracy);
        doc.setViewSettings({ gridVisible: true, gridSpacing: { x: 20, y: 30 }, guidesLocked: true });
        v = doc.getViewSettings();
        fl.trace(v.gridVisible + " " + v.gridSpacing.x + "," + v.gridSpacing.y + " " + v.guidesLocked);
        fl.trace(doc.rulerUnits + " " + doc.autoSave);
        doc.rulerUnits = "centimeters";
        doc.autoSave = true;
        doc.autoSaveMinutes = 5;
        fl.trace(doc.rulerUnits + " " + doc.autoSave + " " + doc.autoSaveMinutes);
        doc.selectAll();
        doc.addNewRectangle({ left: 300, top: 300, right: 320, bottom: 320 }, 0, false, true);
        doc.selection = doc.getTimeline().layers[0].frames[0].elements.filter(function (e) { return e.elementType == "shape"; });
        doc.convertToSymbol("graphic", "Shared", "center");
        fl.trace(doc.library.copyItems(["Shared"]));
        var d2 = fl.createDocument("timeline");
        fl.trace(d2.library.pasteItems() + " " + d2.library.items.map(function (i) { return i.name; }).join(","));
    "#);
    assert_eq!(
        out,
        [
            "1 Hello world",
            "Hello there",
            "false Normal",
            "true 20,30 true",
            "pixels false",
            "centimeters true 5",
            "true",
            "true Shared"
        ]
    );
}

/// Memory files with a settings folder at `file:///cfg/`.
#[derive(Clone, Default)]
struct MemCfg(Mem);

impl ide_jsfl::Host for MemCfg {
    fn read(&mut self, uri: &str) -> Option<Vec<u8>> {
        self.0.read(uri)
    }
    fn write(&mut self, uri: &str, data: &[u8], append: bool) -> bool {
        self.0.write(uri, data, append)
    }
    fn exists(&mut self, uri: &str) -> bool {
        self.0.exists(uri)
    }
    fn create_folder(&mut self, _: &str) -> bool {
        true
    }
    fn config_uri(&mut self) -> Option<String> {
        Some("file:///cfg/".into())
    }
}

/// A22: Save as Template into the settings folder's Templates.
#[test]
fn save_as_template() {
    let host = MemCfg::default();
    let out = ide_jsfl::run(
        r#"
        var doc = fl.createDocument("timeline");
        fl.trace(fl.saveAsTemplate(doc, "Banner", "My Ads", "A wide banner"));
        fl.trace(fl.saveAsTemplate(doc, "", "x"));
    "#,
        Box::new(host.clone()),
    );
    assert_eq!(out.error, None, "{}", out.output);
    assert_eq!(out.output.lines().collect::<Vec<_>>(), ["true", "false"]);
    let files = host.0.0.borrow();
    let fla = files
        .get("file:///cfg/Templates/My%20Ads/Banner.fla")
        .expect("template");
    let x = ide_xfl::XflFiles::from_zip(fla).unwrap();
    let dom = String::from_utf8_lossy(x.get("DOMDocument.xml").unwrap()).into_owned();
    assert!(
        dom.contains(r#"templateDescription="A wide banner""#),
        "{dom}"
    );
}

/// A15: the primitive, Rectangle/Oval and PolyStar tools' options; an oval primitive drawn
/// with the Oval Primitive tool's angles, a rectangle primitive with its roundness (B41).
#[test]
fn primitive_tool_options() {
    let out = ide_jsfl::run(
        r#"
        var p = fl.tools.primitiveOptions;
        fl.trace(p.cornerRadius.join(",") + " " + p.lockCorners + " " + p.startAngle + " " + p.closePath);
        fl.tools.primitiveOptions = { startAngle: 45, endAngle: 270, innerRadius: 30 };
        fl.tools.shapeOptions = { cornerRadius: [5, 10, 5, 10] };
        fl.tools.polystarOptions = { style: "star", sides: 7, starPointSize: 0.3 };
        p = fl.tools.primitiveOptions;
        var s = fl.tools.shapeOptions, q = fl.tools.polystarOptions;
        fl.trace(p.startAngle + " " + p.endAngle + " " + p.innerRadius);
        fl.trace(s.cornerRadius.join(",") + " " + s.lockCorners);
        fl.trace(q.style + " " + q.sides + " " + q.starPointSize);
        var bad = [];
        try { fl.tools.primitiveOptions = { innerRadius: 120 }; } catch (e) { bad.push(String(e)); }
        try { fl.tools.polystarOptions = { sides: 2 }; } catch (e) { bad.push(String(e)); }
        fl.trace(bad.join(" | "));
        var doc = fl.createDocument("timeline");
        doc.addNewPrimitiveOval({ left: 0, top: 0, right: 100, bottom: 100 }, false, false);
        doc.addNewPrimitiveRectangle({ left: 200, top: 0, right: 300, bottom: 100 }, 12, false, false);
        var els = doc.getTimeline().layers[0].frames[0].elements;
        var o = els.filter(function (e) { return e.isOvalObject; })[0];
        var r = els.filter(function (e) { return e.isRectangleObject; })[0];
        fl.trace(o.startAngle + " " + o.endAngle + " " + o.innerRadius + " " + r.topLeftRadius);
    "#,
        Box::new(NoFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    assert_eq!(
        out.output.lines().collect::<Vec<_>>(),
        [
            "0,0,0,0 true 0 true",
            "45 270 30",
            "5,10,5,10 false",
            "star 7 0.3",
            "Error: primitiveOptions: innerRadius: 0 to 99 | Error: polystarOptions: sides: 3 to 32",
            "45 270 30 12"
        ]
    );
    let t = out.toolbar.unwrap().tools;
    assert_eq!(
        (t.primitive.start, t.polystar_sides, t.polystar_star),
        (45.0, 7, Some(0.3))
    );
}
