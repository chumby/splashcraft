//! SplashCraft's JSFL for SWF code and parts: fl.disassembleSWF, fl.assemble (macros,
//! `.include`, into the listing's movie), fl.decompileSWF, fl.getSWFContents and
//! fl.exportSWFContents, through the local file host.

/// fl.convertWASM and document.importWASM: a WebAssembly module as a class on the library
/// path, used by a frame script.
#[test]
fn webassembly() {
    let dir = std::env::temp_dir().join(format!("jsfl-wasm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("c")).unwrap();
    let module = include_bytes!("../../ide-wasm/tests/data/clib.wasm");
    std::fs::write(dir.join("c/my lib.wasm"), module).unwrap();
    let uri = format!("file://{}", dir.display());
    let script = format!(
        r#"var dir = "{uri}";
var r = fl.convertWASM(dir + "/c/my%20lib.wasm");
fl.trace(r.className + " " + r.functions.length + " " + r.imports.join() + " " + r.wasi);
fl.trace(FLfile.exists(dir + "/c/my%20lib.swc"));
var doc = fl.createDocument("timeline");
doc.asVersion = 3;
fl.saveDocument(doc, dir + "/a.fla");
var before = doc.libraryPath;
r = doc.importWASM(dir + "/c/my%20lib.wasm", "libs.Lib");
fl.trace(r.libraryPath + " " + (doc.libraryPath === before + (before ? ";" : "") + "./Lib.swc"));
doc.getTimeline().layers[0].frames[0].actionScript = "import libs.Lib;\nvar l:Lib = new Lib();\ntrace(l.count(1));";
doc.exportSWF(dir + "/a.swf");
fl.trace(fl.decompileSWF(dir + "/a.swf").indexOf("class Lib") > 0);
try {{ fl.convertWASM(dir + "/a.fla"); }} catch (e) {{ fl.trace("bad " + /not a valid/.test(String(e))); }}
try {{ fl.convertWASM(dir + "/c/my%20lib.wasm", "a b"); }} catch (e) {{ fl.trace("name " + /class name/.test(String(e))); }}
"#
    );
    let out = ide_jsfl::run(&script, Box::new(ide_jsfl::LocalFiles));
    assert_eq!(out.error, None, "{}", out.output);
    let lines: Vec<&str> = out.output.lines().collect();
    let want = [
        "My_lib 14 env.scale,env.report false",
        "true",
        "./Lib.swc true",
        "true",
        "bad true",
        "name true",
    ];
    assert_eq!(lines, want);
    let _ = std::fs::remove_dir_all(&dir);
}
