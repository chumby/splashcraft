//! How long a script's editing calls take on a document:
//! `cargo run --release -p ide-jsfl --example edit_speed -- FILE.fla [SCRIPT.jsfl]`.

const SCRIPT: &str = r#"
var d = fl.getDocumentDOM(), tl = d.getTimeline(), L = d.library;
function t(name, n, f) {
  var a = Date.now(); for (var i = 0; i < n; i++) f(i);
  fl.trace(name + ": " + ((Date.now() - a) / n).toFixed(1) + " ms");
}
fl.trace(L.items.length + " items");
t("selectNone", 5, function () { d.selectNone(); });
t("frame script", 5, function (i) { tl.layers[0].frames[0].actionScript = "// " + i; });
t("layer name", 5, function (i) { tl.layers[0].name = "n" + i; });
t("add layer", 3, function (i) { tl.addNewLayer("new" + i); });
t("rectangle", 3, function (i) { d.addNewRectangle({left: 10 * i, top: 0, right: 10 * i + 5, bottom: 5}, 0); });
t("item linkage", 3, function (i) { L.items[L.items.length - 1].linkageIdentifier = "id" + i; });
t("new symbol", 3, function (i) { L.addNewItem("movie clip", "speed " + i); });
t("rename item", 3, function (i) { L.selectItem("speed " + i); L.renameItem("fast " + i); });
t("read items", 1, function () { var s = 0; for (var i = 0; i < L.items.length; i++) s += L.items[i].name.length; });
t("read frames", 1, function () {
  var s = 0;
  L.items.forEach(function (it) { if (it.timeline) it.timeline.layers.forEach(function (l) { s += l.frames.length; }); });
});
"#;

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("a document");
    let script = args
        .next()
        .map_or_else(|| SCRIPT.into(), |p| std::fs::read_to_string(p).unwrap());
    let bytes = std::fs::read(&file).unwrap();
    let x = ide_xfl::XflFiles::from_zip(&bytes).unwrap();
    let doc = ide_model::Document::load(&x).unwrap();
    let start = std::time::Instant::now();
    let out = ide_jsfl::run_with_documents(
        &script,
        ide_jsfl::default_host(),
        None,
        vec![("speed".into(), doc)],
    );
    println!("{}", out.output);
    if let Some(e) = out.error {
        println!("error: {e}");
    }
    println!("all: {:?}", start.elapsed());
}
