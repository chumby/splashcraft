//! What is wrong in ActionScript, and where, against legacy 5.5's: its scripts make, publish and
//! save the Compiler Errors panel's rows of about 60 documents.

/// One helper that assigns a property of many objects, over and over: each gets its own value
/// (the script engine remembers where it found a setter).
#[test]
fn a_helper_assigns_each_object() {
    let script = r#"
        var bad = [], scripts = ["stop();", "play();", "", "var a;"];
        function sc(d, s) { d.getTimeline().layers[0].frames[0].actionScript = s; }
        function cls(it, s) { it.linkageClassName = s; }
        for (var i = 0; i < 4; i++) {
            var d = fl.createDocument("timeline");
            d.library.addNewItem("movie clip", "A");
            d.library.items[0].linkageExportForAS = true;
            for (var j = 0; j < 4; j++) {
                var s = scripts[(i + j) % 4];
                sc(d, s);
                cls(d.library.items[0], "K" + j);
                if (d.getTimeline().layers[0].frames[0].actionScript !== s) bad.push(i + "," + j);
                if (d.library.items[0].linkageClassName !== "K" + j) bad.push("class " + i + "," + j);
            }
        }
        fl.trace("bad: " + bad.join(" "));
    "#;
    let out = ide_jsfl::run(script, ide_jsfl::default_host());
    assert!(out.error.is_none(), "{:?}", out.error);
    assert_eq!(out.output.trim(), "bad:");
}
