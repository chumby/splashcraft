//! The examples of the JSFL manual (`manuals/jsfl/`) run and print what the pages say, and the
//! manual names every object and member (`manuals/README.md` has the marks of the blocks).
//!
//! `MANUAL_PAGES=folder` checks other pages (to try something out).

use std::path::{Path, PathBuf};

fn folder() -> PathBuf {
    std::env::var_os("MANUAL_PAGES").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../manuals/jsfl"),
        PathBuf::from,
    )
}

fn pages() -> Vec<(String, String)> {
    let mut out: Vec<_> = std::fs::read_dir(folder())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&p).unwrap())
        })
        .collect();
    out.sort();
    out
}

/// A page's fenced blocks: what follows the fence, the text, and the line.
fn blocks(page: &str) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let mut open: Option<(String, String, usize)> = None;
    for (n, line) in page.lines().enumerate() {
        match (&mut open, line.strip_prefix("```")) {
            (None, Some(info)) => open = Some((info.trim().to_owned(), String::new(), n + 1)),
            (Some(_), Some(_)) => out.extend(open.take()),
            (Some(b), None) => {
                b.1.push_str(line);
                b.1.push('\n');
            }
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "a code block isn't closed");
    out
}

/// `jsfl` runs with one new document open, `jsfl?empty` with none; `jsfl?part` is only shown.
/// `file:///work/` is an empty folder.
fn run(kind: &str, script: &str) -> Result<String, String> {
    // One for each run: the tests run side by side.
    static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let work = std::env::temp_dir().join(format!("jsfl-manual-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let uri = ide_jsfl::publishing::path_to_uri(&work.to_string_lossy());
    let mut source = script.replace("file:///work", &uri);
    if kind != "jsfl?empty" {
        source = format!("fl.createDocument(); {source}");
    }
    let out = ide_jsfl::run(&source, Box::new(ide_jsfl::LocalFiles));
    let _ = std::fs::remove_dir_all(&work);
    let text = out.output.replace(&uri, "file:///work");
    match out.error {
        None => Ok(text),
        Some(e) => Err(format!("{text}{e}")),
    }
}

#[test]
fn examples_do_what_the_manual_says() {
    let (mut n, mut wrong) = (0, Vec::new());
    for (name, text) in pages() {
        let blocks = blocks(&text);
        for (i, (kind, script, line)) in blocks.iter().enumerate() {
            if kind == "jsfl?part" || !kind.starts_with("jsfl") {
                continue;
            }
            assert!(["jsfl", "jsfl?empty"].contains(&&**kind), "{name}: {kind}");
            n += 1;
            let want = blocks.get(i + 1).filter(|b| b.0 == "text?output");
            match (run(kind, script), want) {
                (Err(e), _) => wrong.push(format!("{name}:{line}: {e}")),
                (Ok(got), Some(w)) if got.trim_end() != w.1.trim_end() => {
                    wrong.push(format!("{name}:{line}: it traces\n{got}"))
                }
                (Ok(got), None) if !got.is_empty() => {
                    wrong.push(format!("{name}:{line}: no output block for\n{got}"))
                }
                _ => {}
            }
        }
    }
    println!("{n} examples");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The members of every object the engine has, one a line.
const MEMBERS: &str = r##"
var seen = {};
function show(o) {
  if (!o) throw new Error("an object is missing");
  for (var p = o, n = 0; p && p !== Object.prototype && n < 4; p = Object.getPrototypeOf(p), n++)
    Object.getOwnPropertyNames(p).forEach(function (k) {
      if (k !== "constructor" && k.slice(0, 2) !== "__" && !/^\d+$/.test(k)) seen[k] = true;
    });
}
var d = fl.getDocumentDOM(), L = d.library, t = d.getTimeline();
show(fl); show(FLfile); show(d); show(L); show(t);
d.addNewRectangle({left: 10, top: 10, right: 60, bottom: 40}, 0);
var f = t.layers[0].frames[0], s = f.elements[0];
show(t.layers[0]); show(f); show(s); show(s.edges[0]); show(s.edges[0].getHalfEdge(0));
show(s.vertices[0]); show(s.contours[0]);
d.selectAll(); show(d.getCustomFill());
["dashed", "dotted", "ragged", "stipple", "hatched"].forEach(function (k) {
  d.setStrokeStyle(k); show(d.getCustomStroke()); });
["linearGradient", "radialGradient"].forEach(function (k) {
  var g = d.getCustomFill("toolbar");
  g.style = k; g.colorArray = ["#000000", "#FFFFFF"]; g.posArray = [0, 255];
  d.setCustomFill(g); show(d.getCustomFill()); });
d.convertToSymbol("movie clip", "A", "center"); show(d.selection[0]); show(L.items[0]);
["dropShadowFilter", "bevelFilter", "adjustColorFilter"].forEach(function (k) { d.addFilter(k); });
d.getFilters().forEach(show);
d.addNewText({left: 100, top: 10, right: 200, bottom: 40}, "Hi");
show(d.selection[0]); show(d.selection[0].textRuns[0]); show(d.selection[0].textRuns[0].textAttrs);
[function () { d.addNewPrimitiveOval({left: 0, top: 200, right: 50, bottom: 240}); },
 function () { d.addNewPrimitiveRectangle({left: 0, top: 300, right: 50, bottom: 340}, 5); }
].forEach(function (make) { t.addNewLayer(); make();
  show(t.layers[t.currentLayer].frames[0].elements[0]); });
["folder", "font", "video"].forEach(function (k) { L.addNewItem(k, k); show(L.items[L.findItemIndex(k)]); });
["drawingLayer", "outputPanel", "compilerErrors", "componentsPanel", "actionsPanel", "presetPanel",
 "tools", "Math", "xmlui"].forEach(function (k) { show(fl[k]); });
show(fl.drawingLayer.newPath()); show(fl.presetPanel.items[0]); show(fl.tools.toolObjs[0]);
fl.trace(Object.keys(seen).sort().join("\n"));
"##;

#[test]
fn every_member_is_in_the_manual() {
    let out = run("jsfl", MEMBERS).unwrap();
    let text: String = pages().into_iter().map(|p| p.1).collect();
    let words: std::collections::HashSet<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    let members: Vec<&str> = out.lines().collect();
    assert!(members.len() > 600, "only {} members", members.len());
    let missing: Vec<_> = (members.iter()).filter(|m| !words.contains(**m)).collect();
    assert!(missing.is_empty(), "not in the manual: {missing:?}");
}
