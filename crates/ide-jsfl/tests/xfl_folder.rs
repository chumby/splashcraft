//! `fl.saveDocument` / `fl.openDocument` with a `.xfl` uri: an uncompressed document, its files in
//! the folder holding the marker (no `mimetype`), as legacy 5.5 saved the probes'.

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn save_and_open_xfl_folder() {
    let tmp = std::env::temp_dir().join(format!("jsfl-xfl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let dir = format!("file://{}", tmp.display());
    let script = format!(
        r#"
        var d = fl.createDocument();
        d.addNewRectangle({{left:0, top:0, right:50, bottom:40}}, 0);
        d.selectAll();
        d.convertToSymbol("movie clip", "Box", "top left");
        FLfile.createFolder("{dir}/c3");
        var ok = fl.saveDocument(d, "{dir}/c3/c3.xfl");
        d.close(false);
        var e = fl.openDocument("{dir}/c3/c3.xfl");
        ok + " " + e.library.items.length + " " + e.library.items[0].name;
        "#
    );
    let out = ide_jsfl::run(&script, Box::new(ide_jsfl::LocalFiles));
    assert_eq!(out.error, None);
    assert_eq!(out.result.as_deref(), Some("true 1 Box"));
    let c3 = tmp.join("c3");
    assert!(c3.join("c3.xfl").is_file());
    assert!(c3.join("DOMDocument.xml").is_file());
    assert!(c3.join("LIBRARY/Box.xml").is_file());
    assert!(!c3.join("mimetype").exists());
    let _ = std::fs::remove_dir_all(&tmp);
}
