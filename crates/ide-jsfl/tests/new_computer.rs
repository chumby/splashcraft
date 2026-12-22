//! Publishing without the legacy program's files: what is built in, and what is said of the
//! rest.

use std::sync::Arc;

fn publish(script: &str) -> ide_publish::Published {
    publish_in(script, None)
}

fn publish_in(script: &str, dir: Option<std::path::PathBuf>) -> ide_publish::Published {
    let out = ide_jsfl::run(
        &format!(
            "var d = fl.createDocument(); d.asVersion = 2; var f = d.getTimeline().layers[0].frames[0];\n{script}"
        ),
        Box::new(ide_jsfl::NoFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    let doc = out.documents.into_iter().next().unwrap().1;
    let opts = ide_publish::Options {
        fla_dir: dir,
        ..Default::default()
    };
    ide_publish::publish(Arc::new(doc), &opts)
}

fn texts(p: &ide_publish::Published) -> Vec<String> {
    p.messages.iter().map(|m| m.text.clone()).collect()
}

/// A class of legacy 5.5's own the movie needs and nothing has: said, once. Its names alone (a
/// declaration of a component's type) need nothing, and a class isn't looked for twice.
#[test]
fn mx_classes_that_are_not_there() {
    for (code, names) in [
        (
            "import mx.transitions.Tween; import mx.transitions.easing.*;\\nvar t = new Tween(this, '_x', Strong.easeOut, 0, Math.abs(1), 1, true); var a = new Array();",
            &["mx.transitions.Tween", "mx.transitions.easing.Strong"][..],
        ),
        ("mx.controls.Alert.show('a');", &["mx.controls.Alert"]),
        // A name looked for in the imported packages, in vain: not a class of theirs.
        (
            "import mx.transitions.*; import mx.controls.*; Setup(); mx.transitions.Tween;",
            &["mx.transitions.Tween"],
        ),
        ("var b:mx.controls.Button; b.label = 'a';", &[]),
    ] {
        let p = publish(&format!("f.actionScript = \"{code}\";"));
        let said = texts(&p);
        assert_eq!(said.len(), names.len(), "{code}: {said:?}");
        for n in names {
            assert!(
                said.iter()
                    .any(|m| m.starts_with(&format!("The class \"{n}\" is not in the movie"))),
                "{n}: {said:?}"
            );
        }
        assert_eq!(p.errors().count(), 0);
    }
}

/// A class path and an `#include` as Windows writes them.
#[test]
fn paths_with_backslashes() {
    let dir = std::env::temp_dir().join(format!("new-computer-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("fla")).unwrap();
    std::fs::create_dir_all(dir.join("as2/sub")).unwrap();
    std::fs::write(dir.join("as2/Away.as"), "class Away { var x:Number = 1; }").unwrap();
    std::fs::write(dir.join("as2/sub/inc.as"), "var included = 1;").unwrap();
    let p = publish_in(
        "f.actionScript = \"#include \\\"..\\\\as2\\\\sub\\\\inc.as\\\"\\nvar a:Away = new Away();\";\n\
         d.importPublishProfileString(d.exportPublishProfileString().replace(/<PackagePaths>[^<]*<.PackagePaths>/, '<PackagePaths>..\\\\as2\\\\</PackagePaths>'));",
        Some(dir.join("fla")),
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(texts(&p), Vec::<String>::new());
}
