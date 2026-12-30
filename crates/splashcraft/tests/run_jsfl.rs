//! `splashcraft run-jsfl`, the program itself.

/// `fl.scriptURI` is the script's whole path, given a relative one too: scripts find the
/// files beside them with it.
#[test]
fn script_uri() {
    let dir = std::env::temp_dir().join(format!("splashcraft run-jsfl {}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub/a.jsfl"), "fl.trace(fl.scriptURI);").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_splashcraft"))
        .current_dir(&dir)
        .args(["run-jsfl", "sub/a.jsfl"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("file:///"), "{text}");
    let name = format!(
        "/splashcraft%20run-jsfl%20{}/sub/a.jsfl",
        std::process::id()
    );
    assert!(text.trim_end().ends_with(&name), "{text}");
}
