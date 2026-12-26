//! Values and calls of a script as legacy 5.5 takes them, the probe's own scripts run here, and the
//! values SplashCraft refuses.

use ide_jsfl::{NoFiles, run, run_with_documents};

/// What SplashCraft would not store is refused, and nothing changes.
#[test]
fn refused_values() {
    let script = r##"
var d = fl.createDocument("timeline"), tl = d.getTimeline(), lib = d.library;
lib.addNewItem("movie clip", "A"); lib.addItemToDocument({ x: 50, y: 50 }, "A");
var l = tl.layers[0], e = l.frames[0].elements[0];
function no(what, f, read) {
  var was = read ? read() : "", r = "taken";
  try { f(); } catch (x) { r = "refused"; }
  fl.trace(what + ": " + r + (read && read() !== was ? ", changed" : ""));
}
no("stage color", function () { d.backgroundColor = "red"; }, function () { return d.backgroundColor; });
no("layer color", function () { l.color = "red"; }, function () { return l.color; });
no("layer type", function () { l.layerType = "bogus"; }, function () { return l.layerType; });
no("tween", function () { tl.setFrameProperty("tweenType", "bogus"); }, function () { return l.frames[0].tweenType; });
no("sound", function () { l.frames[0].soundSync = "bogus"; });
no("item", function () { lib.addNewItem("bogus", "Z"); }, function () { return lib.items.length; });
no("name", function () { lib.addNewItem("movie clip", "None/ "); }, function () { return lib.items.length; });
no("font name", function () { lib.addNewItem("font", "None/ "); }, function () { return lib.items.length; });
no("font folder", function () { lib.addNewItem("font", "A/F"); }, function () { return lib.items.length; });
no("blend", function () { e.blendMode = "bogus"; }, function () { return e.blendMode; });
no("type", function () { e.symbolType = "bogus"; }, function () { return e.symbolType; });
no("no item", function () { e.libraryItem = null; }, function () { return e.libraryItem.name; });
no("tint", function () { d.setInstanceTint("red", 50); }, function () { return e.colorMode; });
no("alpha", function () { d.setInstanceAlpha("much"); }, function () { return e.colorMode; });
no("red", function () { e.colorRedPercent = "much"; }, function () { return e.colorMode; });
d.selection = [e]; d.addFilter("dropShadowFilter");
var blur = function () { return d.getFilters()[0].blurX; };
no("blur", function () { d.setFilterProperty("blurX", 0, "nan"); }, blur);
no("infinite blur", function () { d.setFilterProperty("blurX", 0, Infinity); }, blur);
no("shadow", function () { d.setFilterProperty("color", 0, "red"); });
no("filters", function () { var f = d.getFilters(); f[0].blurX = "nan"; d.setFilters(f); }, blur);
no("fill", function () { d.setFillColor("red"); });
d.backgroundColor = 0x112233; l.color = "#AABBCC"; fl.trace(d.backgroundColor + " " + l.color);
"##;
    let out = run(script, Box::new(NoFiles));
    assert_eq!(out.error, None, "{}", out.output);
    let lines: Vec<_> = out.output.lines().collect();
    let (last, refused) = lines.split_last().unwrap();
    assert!(
        refused.iter().all(|l| l.ends_with(": refused")),
        "{lines:#?}"
    );
    assert_eq!(refused.len(), 20);
    assert_eq!(last.to_uppercase(), "#112233 #AABBCC");
}

/// Swap Symbol by `element.libraryItem` and setMetadata are the document's after the script.
#[test]
fn swap_and_metadata_are_kept() {
    let made = run(
        r#"var d = fl.createDocument("timeline"), lib = d.library;
lib.addNewItem("movie clip", "A"); lib.addNewItem("movie clip", "B");
lib.addItemToDocument({ x: 50, y: 50 }, "A");"#,
        Box::new(NoFiles),
    );
    let open = vec![("t.fla".to_owned(), made.documents[0].1.clone())];
    let out = run_with_documents(
        r#"var d = fl.getDocumentDOM(), f = d.getTimeline().layers[0].frames[0];
f.elements[0].libraryItem = d.library.items[d.library.findItemIndex("B")];
d.setMetadata("<x:xmpmeta xmlns:x='adobe:ns:meta/'>kept</x:xmpmeta>");"#,
        Box::new(NoFiles),
        None,
        open,
    );
    assert_eq!(out.error, None);
    assert_eq!(out.steps.len(), 1);
    assert_eq!(out.steps[0].label, "Swap Symbol");
    let jsfl = out.steps[0].jsfl.as_deref().unwrap();
    assert!(
        jsfl.contains(".libraryItem = fl.getDocumentDOM().library.items[1];"),
        "{jsfl}"
    );
    let d = &out.documents[0].1;
    let packet = d.other.get(ide_model::xmp::PATH).unwrap();
    assert!(String::from_utf8_lossy(packet).contains("kept"));
}

/// Scripts that would end the program, or never end: an error of the script's.
#[test]
fn calls_out_of_all_bounds() {
    let fails = |script: &str, says: &str| {
        let out = run(script, Box::new(NoFiles));
        let e = out.error.unwrap_or_default();
        assert!(e.contains(says), "{e}");
    };
    fails(
        &format!("{}1{}", "(".repeat(5000), ")".repeat(5000)),
        "deep",
    );
    let t = "var t = fl.createDocument(\"timeline\").getTimeline(); ";
    fails(&format!("{t}t.insertFrames(4e9);"), "65,535");
    fails(&format!("{t}t.insertKeyframe(70000);"), "65,535");
    let out = run(
        &format!(
            "{t}t.insertFrames(9); t.convertToKeyframes(0, 4e9); fl.trace(t.frameCount + '((((');"
        ),
        Box::new(NoFiles),
    );
    assert_eq!((out.error, &out.output[..]), (None, "10((((\n"));
}
