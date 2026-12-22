//! Assembly text back into movies that play: a new movie made from `.avm1`/`.avm2` text, and
//! Compile to Assembly's listings, edited, put back into their document's movie or with
//! their class file (ide_asm::assemble, ide_publish::assembly::movie_for).

use ide_publish::assembly::{file_assembly, movie_for, script_assembly};
use ide_publish::{Options, Source};
use ruffle_core::backend::log::LogBackend;
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{FloatDuration, PlayerBuilder};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

struct Out(Rc<RefCell<String>>);

impl LogBackend for Out {
    fn avm_trace(&self, m: &str) {
        let mut o = self.0.borrow_mut();
        o.push_str(m);
        o.push('\n');
    }
    fn avm_warning(&self, _: &str) {}
}

/// What `swf` traces in its first frames.
fn traces(swf: &[u8]) -> String {
    let out = Rc::new(RefCell::new(String::new()));
    let movie = SwfMovieData::from_data(swf, "file:///t.swf".into(), None, None).unwrap();
    let player = PlayerBuilder::new()
        .with_log(Out(out.clone()))
        .with_movie(movie)
        .with_autoplay(true)
        .build();
    for _ in 0..3 {
        player.lock().unwrap().tick(FloatDuration::from_secs(0.1));
    }
    out.take()
}

/// A document of `version` with one layer of frame scripts.
fn document(version: u32, frames: &[&str]) -> Arc<ide_model::Document> {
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
    let mut ls = String::from("<DOMLayer name=\"l\"><frames>");
    for (i, s) in frames.iter().enumerate() {
        ls.push_str(&format!(
            "<DOMFrame index=\"{i}\" keyMode=\"9728\"><Actionscript><script><![CDATA[{s}]]></script></Actionscript><elements/></DOMFrame>"
        ));
    }
    ls.push_str("</frames></DOMLayer>");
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
    Arc::new(doc)
}

fn frame(f: u32) -> Source {
    Source::Frame {
        timeline: ide_model::TimelineRef::Scene(0),
        layer: 0,
        frame: f,
    }
}

/// `text` with `a` (there once) as `b`.
fn edit(text: &str, a: &str, b: &str) -> String {
    assert_eq!(text.matches(a).count(), 1, "{a} once in\n{text}");
    text.replace(a, b)
}

/// Uncompressed tag data, to compare movies whatever their compression.
fn tags(swf: &[u8]) -> Vec<u8> {
    swf::decompress_swf(swf).unwrap().data
}

#[test]
fn new_movies_from_text() {
    let avm1 = ".swf version=8 frames=2 rate=12 width=200 height=100\n\
        .doaction frame=1\n  Push \"one\"\n  Trace\n.end\n\
        .doaction frame=2\n  Push \"two\"\n  Trace\n  Stop\n.end\n";
    let swf = ide_asm::assemble(ide_asm::Kind::Avm1, avm1, None).unwrap();
    assert_eq!(traces(&swf), "one\ntwo\n");
    // A script entry point (not lazy: flags=0) traces as it is loaded.
    let avm2 = r#".swf version=10 frames=1 rate=24
.abc minor=16 major=46 flags=0
.method m0 returns=* flags=0
.script s0 init=m0
.end
.body m0 maxstack=2 locals=1 initscope=0 maxscope=1
  getlocal0
  pushscope
  findpropstrict QName(PackageNamespace(""), "trace")
  pushstring "from avm2"
  callpropvoid QName(PackageNamespace(""), "trace"), 1
  returnvoid
.end
.endabc
"#;
    let swf = ide_asm::assemble(ide_asm::Kind::Avm2, avm2, None).unwrap();
    assert_eq!(traces(&swf), "from avm2\n");
    // Code that needs the movie it came from, without one.
    let e = ide_asm::assemble(
        ide_asm::Kind::Avm1,
        ".initaction sprite=3\n  Stop\n.end\n",
        None,
    )
    .unwrap_err();
    assert_eq!(e.line, 1, "{e}");
}

#[test]
fn frame_scripts_back_into_their_document() {
    let opts = Options::default();
    for version in [2, 3] {
        let doc = document(version, &["trace(\"one\");", "trace(\"two\"); stop();"]);
        let base = movie_for(Some(doc.clone()), &opts, None).unwrap();
        assert_eq!(traces(&base), "one\ntwo\n", "AS{version}");
        let got = script_assembly(doc.clone(), &opts, &frame(1)).unwrap();
        assert!(got.text.contains("\n.movie document\n"), "{}", got.text);
        // As listed: the same movie.
        let same = ide_asm::assemble(got.kind, &got.text, Some(&base)).unwrap();
        assert_eq!(tags(&same), tags(&base), "AS{version}\n{}", got.text);
        // Edited: the movie with the new code.
        let (a, b) = if version == 3 {
            ("pushstring \"two\"", "pushstring \"changed\"")
        } else {
            ("Push \"two\"", "Push \"changed\"")
        };
        let swf = ide_asm::assemble(got.kind, &edit(&got.text, a, b), Some(&base)).unwrap();
        assert_eq!(traces(&swf), "one\nchanged\n", "AS{version}\n{}", got.text);
    }
}

#[test]
fn class_files_back_into_their_movie() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("assembled-classes");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pkg")).unwrap();
    let opts = Options::default();
    let cases = [
        (
            2,
            "class pkg.Thing {\n  function go() {\n    return 4;\n  }\n}\n",
            "trace(new pkg.Thing().go());",
            ("Push 4", "Push 5"),
        ),
        (
            3,
            "package pkg {\n  public class Thing {\n    public function go():int {\n      return 4;\n    }\n  }\n}\n",
            "import pkg.Thing;\ntrace(new Thing().go());",
            ("pushbyte 4", "pushbyte 5"),
        ),
    ];
    for (version, class, script, (a, b)) in cases {
        let path = dir.join("pkg/Thing.as");
        std::fs::write(&path, class).unwrap();
        let path = path.to_string_lossy().into_owned();
        let doc = document(version, &[script]);
        let got = file_assembly(Some(doc.clone()), &opts, &path, class).unwrap();
        let movie = ide_asm::movie_of(&got.text);
        assert_eq!(
            movie,
            Some(ide_asm::Movie::Document {
                file: Some(path.clone())
            }),
            "{}",
            got.text
        );
        let base = movie_for(Some(doc.clone()), &opts, Some((&path, class))).unwrap();
        assert_eq!(traces(&base), "4\n", "AS{version}");
        let swf = ide_asm::assemble(got.kind, &edit(&got.text, a, b), Some(&base)).unwrap();
        assert_eq!(traces(&swf), "5\n", "AS{version}\n{}", got.text);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
