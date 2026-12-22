//! The `fl` members added last (gap analysis §8 step 8), against legacy 5.5's answers. Where legacy
//! 5.5's JSFL breaks (a member its manual lists but it lacks, a form the manual gives that it
//! refuses) the test checks the fix instead and says so.

fn run_with(script: &str, app: ide_jsfl::edit::AppSettings) -> ide_jsfl::Outcome {
    ide_jsfl::run_with_toolbar(
        script,
        Box::new(ide_jsfl::LocalFiles),
        None,
        Vec::new(),
        ide_jsfl::edit::Toolbar {
            app,
            ..Default::default()
        },
    )
}

fn run(script: &str) -> ide_jsfl::Outcome {
    run_with(script, Default::default())
}

fn lines(out: &ide_jsfl::Outcome) -> Vec<String> {
    assert_eq!(out.error, None, "{}", out.output);
    out.output.lines().map(str::to_owned).collect()
}

const J: &str = r#"
    function J(v) {
      if (v === undefined) return "undefined";
      if (v === null) return "null";
      if (typeof v == "object") {
        var s = [];
        for (var k in v) s.push(k + ":" + (typeof v[k] == "object" ? J(v[k]) : typeof v[k] == "string" ? '"' + v[k] + '"' : v[k]));
        return (v instanceof Array ? "[" : "{") + s.join(",") + (v instanceof Array ? "]" : "}");
      }
      return typeof v == "string" ? '"' + v + '"' : String(v);
    }
    function T(label, v) { fl.trace(label + " => " + J(v)); }
"#;

/// Fixes: an unknown event type is an error (as in legacy 5.5) but doesn't leave the listeners;
/// removeEventListener(type) as the manual gives it; selectElement (missing in legacy 5.5).
#[test]
fn listener_and_select_fixes() {
    let out = run(&format!(
        r#"{J}
        fl.addEventListener("documentClosed", function () {{}});
        fl.addEventListener("documentClosed", function () {{}});
        var e; try {{ fl.addEventListener("bogus", function () {{}}); }} catch (x) {{ e = String(x); }}
        T("bogus", e);
        T("remove all", fl.removeEventListener("documentClosed"));
        T("remove all again", fl.removeEventListener("documentClosed"));
        var d = fl.createDocument("timeline");
        d.addNewRectangle({{left: 10, top: 10, right: 60, bottom: 60}}, 0);
        d.selectAll();
        d.convertToSymbol("movie clip", "S", "top left");
        d.selectNone();
        var el = d.getTimeline().layers[0].frames[0].elements[0];
        T("selectElement", fl.selectElement(el, false));
        T("selected", d.selection.length);
        T("selectElement edit", fl.selectElement(el, true));
        T("editing", d.getTimeline().name);
        "#
    ));
    assert_eq!(
        lines(&out),
        [
            r#"bogus => "Error: addEventListener: Argument number 1 is invalid.""#,
            "remove all => true",
            "remove all again => false",
            "selectElement => true",
            "selected => 1",
            "selectElement edit => true",
            r#"editing => "S""#,
        ]
    );
}

/// What the app gives and gets: recent files, template categories, the clipboard, scripts
/// to open, Test Movie windows to close.
#[test]
fn app_state_and_requests() {
    let app = ide_jsfl::edit::AppSettings {
        recent_files: vec!["file:///x/a.fla".into(), "file:///x/b.as".into()],
        template_categories: vec!["Animation".into()],
        players_open: true,
        ..Default::default()
    };
    let out = run_with(
        &format!(
            r#"{J}
            T("mru", fl.mruRecentFileList);
            T("mru types", fl.mruRecentFileListType);
            T("templates", fl.createNewTemplateList);
            T("close players", fl.closeAllPlayerDocuments());
            T("close players again", fl.closeAllPlayerDocuments());
            fl.clipCopyString("hello");
            fl.openScript("file:///x/b.as");
            fl.openScript(null, "AS3_CLASS", "pkg.Foo");
            T("fileExists", fl.fileExists("file:///no/such/file"));
            T("isFontInstalled _sans", fl.isFontInstalled("_sans"));
            T("configDirectory", typeof fl.configDirectory);
            "#
        ),
        app,
    );
    assert_eq!(
        lines(&out),
        [
            r#"mru => [0:"file:///x/a.fla",1:"file:///x/b.as"]"#,
            r#"mru types => [0:"fla",1:"as"]"#,
            r#"templates => [0:"Animation"]"#,
            "close players => true",
            "close players again => false",
            "fileExists => false",
            "isFontInstalled _sans => true",
            r#"configDirectory => "string""#,
        ]
    );
    use ide_jsfl::AppRequest as R;
    assert_eq!(
        out.requests,
        [
            R::ClosePlayers,
            R::CopyText("hello".into()),
            R::OpenScript {
                uri: Some("file:///x/b.as".into()),
                kind: "AS".into(),
                class: None
            },
            R::OpenScript {
                uri: None,
                kind: "AS3_CLASS".into(),
                class: Some("pkg.Foo".into())
            },
        ]
    );
}

/// Script Assist mode: the app's setting, read and set (the manual's toggle example).
#[test]
fn script_assist_mode() {
    let app = ide_jsfl::edit::AppSettings {
        script_assist: true,
        ..Default::default()
    };
    let out = run_with(
        r#"
        fl.trace(fl.actionsPanel.getScriptAssistMode());
        if (fl.actionsPanel.getScriptAssistMode()) fl.trace(fl.actionsPanel.setScriptAssistMode(false));
        else fl.actionsPanel.setScriptAssistMode(true);
        fl.trace(fl.actionsPanel.getScriptAssistMode());
        "#,
        app,
    );
    assert_eq!(lines(&out), ["true", "true", "false"]);
    assert!(!out.toolbar.expect("toolbar").app.script_assist);
}
