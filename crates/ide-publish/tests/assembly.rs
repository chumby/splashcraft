//! Compile to Assembly: scripts as published, as `.avm1`/`.avm2` text with their source lines,
//! that assembles back to the movie's code.

use ide_publish::Source;
use ide_publish::assembly::{file_assembly, script_assembly};
use std::sync::Arc;

/// A new document of ActionScript `version` whose layers (top first) hold these scripts, one
/// keyframe each (an empty script: an empty keyframe).
fn document(version: u32, layers: &[&[&str]]) -> ide_model::Document {
    use ide_model::document::{DocKind, NewDocument};
    let kind = if version >= 3 {
        DocKind::ActionScript3
    } else {
        DocKind::ActionScript2
    };
    let d = ide_model::Document::new_document("t", &NewDocument::of(kind));
    let mut x = d.save();
    let dom = x.files.get_mut("DOMDocument.xml").unwrap();
    let text = String::from_utf8(dom.to_vec()).unwrap();
    let (before, rest) = text.split_once("<layers>").unwrap();
    let (_, after) = rest.split_once("</layers>").unwrap();
    let mut ls = String::new();
    for (k, frames) in layers.iter().enumerate() {
        ls.push_str(&format!("<DOMLayer name=\"l{k}\"><frames>"));
        for (i, s) in frames.iter().enumerate() {
            let code = if s.is_empty() {
                String::new()
            } else {
                format!("<Actionscript><script><![CDATA[{s}]]></script></Actionscript>")
            };
            ls.push_str(&format!(
                "<DOMFrame index=\"{i}\" keyMode=\"9728\">{code}<elements/></DOMFrame>"
            ));
        }
        ls.push_str("</frames></DOMLayer>");
    }
    *dom = format!("{before}<layers>{ls}</layers>{after}")
        .into_bytes()
        .into();
    let mut doc = ide_model::Document::load(&x).unwrap();
    let ps = doc.publish_settings.as_mut().unwrap();
    use ide_command::publish_settings::{SWF, set};
    set(ps, SWF, "ActionScriptVersion", &version.to_string());
    if version < 3 {
        set(ps, SWF, "Version", "8");
    }
    doc
}

fn frame(layer: usize, frame: u32) -> Source {
    Source::Frame {
        timeline: ide_model::TimelineRef::Scene(0),
        layer,
        frame,
    }
}

/// The movie's DoAction bodies and ABC blocks.
fn code(swf: &[u8]) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let buf = swf::decompress_swf(swf).unwrap();
    let m = swf::parse_swf(&buf).unwrap();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for t in &m.tags {
        match t {
            swf::Tag::DoAction(d) => a.push(d.to_vec()),
            swf::Tag::DoAbc(d) => b.push(d.to_vec()),
            swf::Tag::DoAbc2(d) => b.push(d.data.to_vec()),
            _ => {}
        }
    }
    (a, b)
}

#[test]
fn as2_frame_script() {
    let doc = Arc::new(document(
        2,
        &[&["var a = 1;\ntrace(a);\nfunction f(x) {\n  return x + a;\n}"]],
    ));
    let opts = ide_publish::Options::default();
    let got = script_assembly(doc.clone(), &opts, &frame(0, 0)).unwrap();
    assert_eq!(got.kind, ide_asm::Kind::Avm1);
    for line in ["; 1: var a = 1;", "; 2: trace(a);", "; 4: return x + a;"] {
        assert!(got.text.contains(line), "{line} in\n{}", got.text);
    }
    // The code is the movie's, published as always.
    let blocks = ide_asm::avm1::assemble(&got.text).unwrap();
    let (actions, _) = code(&ide_publish::publish(doc, &opts).swf);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].kind, "doaction");
    assert_eq!(blocks[0].bytes, actions[0]);
}

#[test]
fn as3_frame_scripts() {
    let doc = Arc::new(document(
        3,
        &[
            &["var a:int = 1;\ntrace(a);", "stop();"],
            &["var b:String = 'x';"],
        ],
    ));
    let opts = ide_publish::Options::default();
    let got = script_assembly(doc.clone(), &opts, &frame(0, 1)).unwrap();
    assert_eq!(got.kind, ide_asm::Kind::Avm2);
    // Frame 1's layers, top first, as one script; frame 2's `stop();` has no debugline (as
    // ASC writes a frame function's first call), its end has.
    for line in [
        "; 1: var a:int = 1;",
        "; 2: trace(a);",
        "; 3: var b:String = 'x';",
        "; line 2",
    ] {
        assert!(got.text.contains(line), "{line} in\n{}", got.text);
    }
    assert!(!got.text.contains("debugline"), "{}", got.text);
    // Without the debug instructions it is the movie's code, as published without them.
    let blocks = ide_asm::avm2::assemble(&got.text).unwrap();
    let ours = ide_asm::avm2::disassemble(&blocks[0].abc, "", Default::default(), None);
    let (_, abc) = code(&ide_publish::publish(doc, &opts).swf);
    let f = as3c_abc::read(&abc[0]).unwrap();
    let k = f.scripts.iter().position(|s| !s.traits.is_empty()).unwrap();
    let theirs = ide_asm::avm2::disassemble_scripts(&f, "", Default::default(), None, &[k]);
    let code = |t: &str| {
        t.lines()
            .filter(|l| !l.trim_start().starts_with(';'))
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        code(&ide_asm::avm2::disassemble_scripts(
            &blocks[0].abc,
            "",
            Default::default(),
            None,
            &[k]
        )),
        code(&theirs)
    );
    let _ = ours;
}

#[test]
fn class_files() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("assembly-class-files");
    std::fs::create_dir_all(dir.join("pkg")).unwrap();
    let opts = ide_publish::Options::default();
    // ActionScript 2.0: the text as edited, not as saved.
    let p = dir.join("pkg/Two.as");
    std::fs::write(
        &p,
        "class pkg.Two {\n  function f() {\n    trace(\"saved\");\n  }\n}\n",
    )
    .unwrap();
    let edited = "class pkg.Two {\n  function f() {\n    trace(\"edited\");\n  }\n}\n";
    let got = file_assembly(None, &opts, &p.to_string_lossy(), edited).unwrap();
    assert_eq!(got.kind, ide_asm::Kind::Avm1);
    assert!(got.text.contains(".initaction"), "{}", got.text);
    assert!(got.text.contains("; 3: trace(\"edited\");"), "{}", got.text);
    assert!(!got.text.contains("saved"), "{}", got.text);
    ide_asm::avm1::assemble(&got.text).unwrap();
    // ActionScript 3.0.
    let p = dir.join("pkg/Three.as");
    let text = "package pkg {\n  public class Three {\n    public function f():int {\n      return 3;\n    }\n  }\n}\n";
    std::fs::write(&p, text).unwrap();
    let got = file_assembly(None, &opts, &p.to_string_lossy(), text).unwrap();
    assert_eq!(got.kind, ide_asm::Kind::Avm2);
    assert!(
        got.text
            .contains("name=QName(PackageNamespace(\"pkg\"), \"Three\")"),
        "{}",
        got.text
    );
    assert!(got.text.contains("; 4: return 3;"), "{}", got.text);
    ide_asm::avm2::assemble(&got.text).unwrap();
    // Its errors.
    let bad = "package pkg {\n  public class Three {\n    public function f():int {\n      return ;;3 +;\n    }\n  }\n}\n";
    let errs = file_assembly(None, &opts, &p.to_string_lossy(), bad).unwrap_err();
    assert!(!errs.is_empty());
    // Not a class.
    assert!(file_assembly(None, &opts, &p.to_string_lossy(), "trace(1);\n").is_ok());
}

#[test]
fn scene_jumps() {
    // Scene 1 of 3 frames jumps into Scene 2 (a copy of it).
    let one = document(2, &[&["var n = 1;\ngotoAndPlay(\"Scene 2\", n);", "", ""]]);
    let mut x = one.save();
    let dom = x.files.get_mut("DOMDocument.xml").unwrap();
    let text = String::from_utf8(dom.to_vec()).unwrap();
    let s = text.find("<DOMTimeline").unwrap();
    let e = text.find("</DOMTimeline>").unwrap() + "</DOMTimeline>".len();
    let first = &text[s..e];
    let name = first.split('"').nth(1).unwrap().to_owned();
    let second = first.replacen(&format!("\"{name}\""), "\"Scene 2\"", 1);
    *dom = format!("{}{second}{}", &text[..e], &text[e..])
        .into_bytes()
        .into();
    let doc = Arc::new(ide_model::Document::load(&x).unwrap());
    assert_eq!(doc.scenes().count(), 2);
    let opts = ide_publish::Options::default();
    // Published: frame n of the scene that starts at frame 4 (bias 3).
    let (actions, _) = code(&ide_publish::publish(doc.clone(), &opts).swf);
    assert!(
        actions[0].windows(4).any(|w| w == [0x9F, 3, 0, 3]),
        "{actions:?}"
    );
    // Compile to Assembly names the scenes; Decompile puts the name back.
    let got = script_assembly(doc, &opts, &frame(0, 0)).unwrap();
    assert!(
        got.text.contains(".scene name=\"Scene 2\" frame=4\n"),
        "{}",
        got.text
    );
    let src = ide_asm::source::decompile(&got.text).unwrap();
    assert!(src.contains("gotoAndPlay(\"Scene 2\", n);"), "{src}");
}
