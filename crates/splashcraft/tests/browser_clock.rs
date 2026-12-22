//! The standard library's clocks panic in a browser: the crates the web build has read the
//! time from `web_time`.

use std::path::Path;

/// Files of the desktop build or of tests alone.
const DESKTOP: &[&str] = &["main.rs", "tests.rs"];

#[test]
fn no_clock_of_the_standard_library() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut wrong = Vec::new();
    let mut folders: Vec<_> = [
        "ide-command",
        "ide-geom",
        "ide-jsfl",
        "ide-model",
        "ide-publish",
        "ide-render",
        "ide-tween",
        "ide-xfl",
        "splashcraft",
    ]
    .map(|c| crates.join(c).join("src"))
    .into();
    while let Some(dir) = folders.pop() {
        for f in std::fs::read_dir(&dir).unwrap() {
            let p = f.unwrap().path();
            if p.is_dir() {
                folders.push(p);
                continue;
            }
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || DESKTOP.contains(&name.as_str()) {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            // Without the unit tests at its end.
            let code = text.split("#[cfg(test)]\nmod ").next().unwrap();
            let imported = (code.lines()).any(|l| {
                l.starts_with("use std::time::") && (l.contains("Instant") || l.contains("{self"))
            });
            for (n, l) in code.lines().enumerate() {
                let own = ["std::time::Instant::now", "std::time::SystemTime::now"]
                    .iter()
                    .any(|c| l.contains(c));
                if own || (imported && l.contains("Instant::now")) {
                    wrong.push(format!("{}:{}", p.display(), n + 1));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
