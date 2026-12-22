//! Diagnostic wording, as measured on legacy 5.5 (see ~/as2c/docs/flash-ide-notes.md).

use std::sync::Arc;

fn frame_errors(src: &str) -> Vec<String> {
    let opts = as2c::Options {
        units: vec![as2c::Unit {
            id: "u".into(),
            kind: as2c::UnitKind::Frame,
            file: "frame".into(),
            source: src.as_bytes().to_vec(),
            include_dir: String::new(),
        }],
        ..Default::default()
    };
    let c = as2c::compile(
        &opts,
        Arc::new(as2c::MemoryFs::new()),
        as2c::Emit::Classes,
        None,
    );
    c.diagnostics
        .iter()
        .filter(|d| d.severity == as2c::Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

#[test]
fn legacy_wording() {
    let cases: &[(&str, &str)] = &[
        ("trace(1;", "')' or ',' expected"),
        (
            "function f() { trace(1);",
            "Statement block must be terminated by '}'",
        ),
        ("trace(1); }", "Unexpected '}' encountered"),
        (
            "trace(\"abc);",
            "String literal was not properly terminated",
        ),
        ("trace(1) @ 2;", "Syntax error."),
        ("var = 3;", "Identifier expected"),
        ("var function = 1;", "Identifier expected"),
        ("trace(Math.);", "Expected a field name after '.' operator."),
        (
            "var n:Number = \"a\";",
            "Type mismatch in assignment statement: found String where Number is required.",
        ),
        (
            "function f():Number { return \"a\"; }",
            "The expression returned must match the function's return type.",
        ),
        (
            "var x:NoSuchClass;",
            "The class or interface 'NoSuchClass' could not be loaded.",
        ),
        (
            "class Foo { }",
            "Classes may only be defined in external ActionScript 2.0 class scripts.",
        ),
        (
            "interface IFoo { }",
            "Interfaces may only be defined in external ActionScript 2.0 class scripts.",
        ),
        (
            "on (press) {}",
            "Mouse events are permitted only for button instances",
        ),
        (
            "onClipEvent (load) {}",
            "Clip events are permitted only for movie clip instances",
        ),
        (
            "#include \"nope.as\"",
            "Error opening include file nope.as: File not found.",
        ),
        ("#include \"f.as\";", "Malformed #include directive"),
    ];
    let mut bad = Vec::new();
    for (src, want) in cases {
        let got = frame_errors(src);
        if got.first().map(String::as_str) != Some(*want) {
            bad.push(format!("{src:?}: want {want:?}, got {got:?}"));
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn accepted_by_legacy() {
    for src in [
        "break; continue;",
        "import no.such.Thing;",
        "function f() {} function f() {}",
        "Math.PI = 3;",
        "var s:String = 'a'; s.charAt(1, 2, 3);",
        "var m:MovieClip; m.noSuchMethod();",
    ] {
        assert_eq!(frame_errors(src), Vec::<String>::new(), "{src}");
    }
}

/// The words legacy 5.5 doesn't take as names, and what it says.
#[test]
fn reserved_words() {
    let both = "on onClipEvent and or not eq ne lt gt le ge ifFrameLoaded tellTarget this with \
        default typeof instanceof void delete in new case switch try catch finally throw";
    let as2 = "class interface import extends implements dynamic intrinsic static public private";
    let free = "get set each super undefined null true false enum const package add newline";
    let errors = |src: String, as1| {
        let opts = as2c::Options {
            units: vec![as2c::Unit {
                id: "u".into(),
                kind: as2c::UnitKind::Frame,
                file: "frame".into(),
                source: src.into_bytes(),
                include_dir: String::new(),
            }],
            version: Some(8),
            as1,
            ..Default::default()
        };
        let fs = Arc::new(as2c::MemoryFs::new());
        let c = as2c::compile(&opts, fs, as2c::Emit::Classes, None);
        let said = c.diagnostics.iter().map(|d| d.message.clone());
        said.collect::<Vec<_>>()
    };
    let uses = [
        ("var @ = 1;", "Identifier expected"),
        ("o.@ = 1;", "Expected a field name after '.' operator."),
        ("x = {@: 1};", "Identifier expected"),
        ("function f(@) { }", "Parameter name expected"),
        ("function @() { }", "Function name expected"),
    ];
    for (form, want) in uses {
        for w in both.split_whitespace().chain(as2.split_whitespace()) {
            assert_eq!(errors(form.replace('@', w), false), [want], "{form} {w}");
        }
        for w in both.split_whitespace() {
            assert_eq!(errors(form.replace('@', w), true), [want], "AS1 {form} {w}");
        }
        for w in free.split_whitespace() {
            assert_eq!(errors(form.replace('@', w), false), [""; 0], "{form} {w}");
        }
        for w in as2.split_whitespace() {
            assert_eq!(
                errors(form.replace('@', w), true),
                [""; 0],
                "AS1 {form} {w}"
            );
        }
    }
    for (src, want) in [
        ("static = 1;", "Attribute used outside class."),
        ("dynamic = 1;", "A class attribute was used incorrectly."),
        ("and = 1;", "Unexpected 'and' encountered"),
        (
            "finally = 1;",
            "This exception clause is placed improperly.",
        ),
        (
            "on = 1;",
            "Mouse events are permitted only for button instances",
        ),
    ] {
        assert_eq!(errors(src.into(), false), [want], "{src}");
    }
}

/// The warnings and errors of a frame script for a SWF version, with their lines.
fn said(src: &str, version: u8) -> Vec<(as2c::Severity, usize, String)> {
    let opts = as2c::Options {
        units: vec![as2c::Unit {
            id: "u".into(),
            kind: as2c::UnitKind::Frame,
            file: "frame".into(),
            source: src.as_bytes().to_vec(),
            include_dir: String::new(),
        }],
        version: Some(version),
        ..Default::default()
    };
    let fs = Arc::new(as2c::MemoryFs::new());
    (as2c::compile(&opts, fs, as2c::Emit::Classes, None)
        .diagnostics
        .iter())
    .map(|d| {
        let line = d.span.as_ref().map_or(0, |s| s.line);
        (d.severity, line, d.message.clone())
    })
    .collect()
}

/// `add` is an operator up to SWF 7 (d1 to d9).
#[test]
fn add_up_to_swf_7() {
    let src = "var a = \"x\";\nvar b = a add \"b\";";
    assert_eq!(said(src, 7), []);
    let e = said(src, 8);
    assert_eq!((e.len(), e[0].1, e[0].2.as_str()), (1, 2, "Syntax error."));
}

/// A block of more than 32 KB, a function of more than 64: a warning at its line.
#[test]
fn blocks_too_long() {
    let calls = |n: usize| "  f(1, 2, 3, 4, 5, 6, 7, 8, 9, 10);\n".repeat(n);
    let w = said(&format!("var a = 1;\nif (a) {{\n{}}}\n", calls(600)), 8);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!((w[0].0, w[0].1), (as2c::Severity::Warning, 2));
    assert!(w[0].2.starts_with("This block is longer than 32 KB"));
    let w = said(&format!("\nfunction g() {{\n{}}}\n", calls(1500)), 8);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].2.starts_with("This function is longer than 64 KB"),
        "{w:?}"
    );
    assert!((2..=3).contains(&w[0].1), "{w:?}");
    assert_eq!(said(&format!("if (a) {{\n{}}}\n", calls(100)), 8), []);
}

/// The conversions are found however they are capitalised (chumby control panel); another
/// function isn't.
#[test]
fn conversions_in_any_case() {
    let class = |e: &str| {
        let opts = as2c::Options {
            class_paths: vec!["src/".into()],
            units: vec![as2c::Unit {
                id: "u".into(),
                kind: as2c::UnitKind::Frame,
                file: "frame".into(),
                source: b"var a = new A();".to_vec(),
                include_dir: String::new(),
            }],
            version: Some(8),
            ..Default::default()
        };
        let src = format!("class A {{ function f(v) {{ return {e}; }} }}");
        let fs = as2c::MemoryFs::new().with("src/A.as", &src);
        let c = as2c::compile(&opts, Arc::new(fs), as2c::Emit::Classes, None);
        let said: Vec<String> = c.diagnostics.iter().map(|d| d.message.clone()).collect();
        let code: Vec<Vec<u8>> = c.blocks.iter().map(|b| b.actions.clone()).collect();
        (said, code)
    };
    for (any, usual) in [
        ("Int(v)", "int(v)"),
        ("string(v)", "String(v)"),
        ("number(v)", "Number(v)"),
    ] {
        let (said, code) = class(any);
        assert_eq!(said, [""; 0], "{any}");
        assert_eq!(code, class(usual).1, "{any}");
    }
    let said = class("Strin(v)").0;
    assert!(said.iter().any(|m| m.contains("'Strin'")), "{said:?}");
}
