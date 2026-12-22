//! Scripts compiled against every target's SWC: each can be used, and has what its player has.

use playerglobal::Target;
use std::sync::Arc;

/// The errors of a class with `import` and `body` as its method's code.
fn errors(target: Target, import: &str, body: &str) -> Vec<String> {
    let mut fs = as3c::MemoryFs::new();
    fs.insert("/pg.swc", playerglobal::swc(target));
    let text = format!(
        "package {{ import flash.display.*; import flash.utils.*; {import} \
         public class Test extends Sprite {{ public function f():void {{ {body} }} }} }}"
    );
    fs.insert("/src/Test.as", text.into_bytes());
    let req = as3c::Request {
        target: target.into(),
        global_swc: "/pg.swc".into(),
        source_paths: vec!["/src".into()],
        strict: true,
        roots: vec!["Test".into()],
        ..Default::default()
    };
    let r = as3c::compile(&req, Arc::new(fs));
    (r.diagnostics.iter())
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

#[test]
fn every_target_compiles_code() {
    for t in Target::ALL {
        let code = "var b:ByteArray = new ByteArray(); b.writeInt(1); var i:IDataInput = b; \
                    graphics.clear(); trace(i.bytesAvailable);";
        assert_eq!(errors(t, "", code), [""; 0], "{}", t.folder());
    }
}

/// What came with each player, the first that has it and the last that lacks it.
#[test]
fn players_have_their_own_api() {
    for (import, code, without, with) in [
        ("", "JSON.parse(\"1\");", "FP10.3", "FP11.0"),
        (
            "",
            "stage.stage3Ds[0].requestContext3D();",
            "FP10.3",
            "FP11.0",
        ),
        (
            "import flash.system.Worker;",
            "Worker.current;",
            "FP11.3",
            "FP11.4",
        ),
        (
            "import flash.concurrent.Mutex;",
            "new Mutex();",
            "FP11.4",
            "FP11.5",
        ),
        ("", "stopAllMovieClips();", "FP11.7", "FP11.8"),
    ] {
        let of = |f: &str| errors(Target::from_folder(f).unwrap(), import, code);
        assert_eq!(of(with), [""; 0], "{with}: {code}");
        assert_ne!(of(without), [""; 0], "{without}: {code}");
        assert_eq!(of("FP11.9"), [""; 0], "FP11.9: {code}");
    }
}

/// AIR 3.x has AIR's classes, its player's, and AIR's own forms of members both have.
#[test]
fn air_has_both() {
    let import = "import flash.events.*; import flash.media.*; import flash.filesystem.*;";
    let air = "var f:File = File.applicationDirectory; new StageWebView().viewPort = null; \
               trace(LocationChangeEvent.LOCATION_CHANGING); var m:NativeMenu = contextMenu;";
    for t in Target::ALL.into_iter().filter(|t| t.is_air()) {
        assert_eq!(errors(t, import, air), [""; 0], "{}", t.folder());
        let json = errors(t, "", "JSON.parse(\"1\");").is_empty();
        assert_eq!(json, t.is_later(), "{}", t.folder());
    }
    assert_ne!(errors(Target::Fp11_9, import, air), [""; 0]);
}
