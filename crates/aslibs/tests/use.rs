//! Code that uses the libraries compiles against the built SWCs (as publishing does without legacy
//! 5.5's configuration folder).

use std::sync::Arc;

fn compile(files: &[(&str, &str)], lib: &str, roots: &[&str]) -> as3c::Reply {
    let mut mem = as3c::MemoryFs::new();
    for (p, t) in files {
        mem.insert(&format!("/src/{p}"), t.as_bytes().to_vec());
    }
    mem.insert("/pg.swc", playerglobal::swc(playerglobal::Target::Fp10_2));
    mem.insert("/lib.swc", aslibs::swc(lib).unwrap());
    let req = as3c::Request {
        global_swc: "/pg.swc".into(),
        source_paths: vec!["/src".into()],
        library_paths: vec!["/lib.swc".into()],
        roots: roots.iter().map(|r| r.to_string()).collect(),
        ..Default::default()
    };
    as3c::compile(&req, Arc::new(mem))
}

fn errors(r: &as3c::Reply) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == as3c::Severity::Error)
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect()
}

#[test]
fn text_layout_framework() {
    let main = r#"package {
    import flash.display.Sprite;
    import flashx.textLayout.container.ContainerController;
    import flashx.textLayout.conversion.TextConverter;
    import flashx.textLayout.edit.EditManager;
    import flashx.textLayout.elements.TextFlow;
    import flashx.textLayout.formats.TextLayoutFormat;
    public class Main extends Sprite {
        public function Main() {
            var flow:TextFlow = TextConverter.importToFlow("<p>Hello <b>TLF</b></p>", TextConverter.TEXT_FIELD_HTML_FORMAT);
            var f:TextLayoutFormat = new TextLayoutFormat();
            f.fontSize = 24;
            flow.hostFormat = f;
            flow.interactionManager = new EditManager();
            flow.flowComposer.addController(new ContainerController(this, 300, 200));
            flow.flowComposer.updateAllControllers();
        }
    }
}"#;
    let r = compile(&[("Main.as", main)], "textLayout.swc", &["Main"]);
    assert_eq!(errors(&r), Vec::<String>::new());
    // The TLF classes it uses are linked in.
    assert!(r.abc_blocks.iter().map(|b| b.bytes.len()).sum::<usize>() > 200_000);
}

#[test]
fn flex_assets() {
    let main = r#"package {
    import flash.display.Sprite;
    import mx.core.BitmapAsset;
    import mx.core.ByteArrayAsset;
    public class Main extends Sprite {
        public function Main() {
            var b:BitmapAsset = new BitmapAsset();
            var d:ByteArrayAsset = new ByteArrayAsset();
            addChild(b);
            trace(d.length);
        }
    }
}"#;
    let r = compile(&[("Main.as", main)], "flex.swc", &["Main"]);
    assert_eq!(errors(&r), Vec::<String>::new());
}
