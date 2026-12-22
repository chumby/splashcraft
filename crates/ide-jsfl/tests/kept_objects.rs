//! A script's objects after an edit: the host sends only what differs (`sent.rs`), so the
//! objects kept must read the same as a document's objects made anew, after any edit, with
//! their links to each other.

use ide_jsfl::{default_host, run, run_with_documents};

/// `check(name)`: compares the document's objects with new ones; `step(name, f)`: an edit,
/// then that.
const COMPARE: &str = r##"
var HIDDEN = ["__path", "__loc", "__index", "__layer", "__parent"];
var bad = 0;
function same(a, b) {
  var pairs = [], todo = [["doc", a, b]], n = 0;
  while (todo.length) {
    var t = todo.pop(), at = t[0], x = t[1], y = t[2];
    if (typeof x !== typeof y) return at + ": " + typeof x + " / " + typeof y;
    if (typeof x === "function") continue;
    if (x === null || y === null || typeof x !== "object") {
      if (x !== y && !(x !== x && y !== y)) return at + ": " + x + " / " + y;
      continue;
    }
    var seen = Object.getOwnPropertyDescriptor(x, "__pair");
    if (seen && seen.value.of === a && seen.value.round === round) {
      if (seen.value.to !== y) return at + ": linked to another object";
      continue;
    }
    Object.defineProperty(x, "__pair", { value: { of: a, round: round, to: y }, configurable: true, writable: true, enumerable: false });
    n++;
    var keys = {}, k;
    for (k in x) keys[k] = 1;
    for (k in y) keys[k] = (keys[k] || 0) + 2;
    HIDDEN.forEach(function (h) { keys[h] = 3; });
    for (k in keys) {
      if (k === "selectionStart" || k === "selectionEnd") continue;
      if (keys[k] !== 3) {
        // (A property gone from a live object reads undefined, and isn't listed.)
        if (x[k] === undefined && y[k] === undefined) continue;
        return at + "." + k + ": only in " + (keys[k] === 1 ? "the kept" : "the new");
      }
      todo.push([at + "." + k, x[k], y[k]]);
    }
  }
  return "";
}
var round = 0;
function check(name) {
  round++;
  var d = fl.getDocumentDOM(), r = same(d, fl.__anew());
  if (r) { bad++; fl.trace(name + ": " + r); }
}
function step(name, f) {
  try { f(fl.getDocumentDOM()); } catch (e) { fl.trace(name + " threw " + e); bad++; }
  check(name);
}
"##;

const MAKE: &str = r##"
fl.createDocument();
var d = fl.getDocumentDOM(), L = d.library;
d.addNewRectangle({ left: 0, top: 0, right: 50, bottom: 40 }, 0);
d.selectAll(); d.convertToSymbol("movie clip", "inner", "center");
d.selectAll(); d.convertToSymbol("movie clip", "middle", "center");
d.selectAll(); d.convertToSymbol("graphic", "outer", "center");
d.addNewText({ left: 60, top: 0, right: 160, bottom: 20 }); d.setTextString("hello");
d.selectNone();
d.addNewPrimitiveOval({ left: 200, top: 0, right: 240, bottom: 40 });
d.selectNone();
d.getTimeline().addNewLayer("shapes");
d.getTimeline().layers[1].locked = true;
d.addNewRectangle({ left: 0, top: 100, right: 50, bottom: 140 }, 0);
d.addNewRectangle({ left: 100, top: 100, right: 150, bottom: 140 }, 0);
d.selectAll(); d.group(); d.selectNone();
d.getTimeline().layers[1].locked = false;
d.addNewOval({ left: 300, top: 100, right: 350, bottom: 140 });
d.selectNone();
L.addNewItem("movie clip", "unused"); L.newFolder("things");
"##;

const EDITS: &str = r##"
function tl() { return fl.getDocumentDOM().getTimeline(); }
function inst(name) {
  var r = null;
  tl().layers.forEach(function (l) { l.frames.forEach(function (f) { f.elements.forEach(function (e) {
    if (!r && e.libraryItem && e.libraryItem.name === name) r = e; }); }); });
  return r;
}
check("at first");
if (HOLD) L.items.forEach(function (i) { if (i.timeline) held.push(i.timeline); });
check("timelines read");
step("select none", function (d) { d.selectNone(); });
step("select all", function (d) { d.selectAll(); });
step("move", function (d) { d.moveSelectionBy({ x: 3, y: 4 }); });
step("layer name", function () { tl().layers[0].name = "renamed"; });
step("lock", function () { tl().layers[1].locked = true; });
step("unlock", function () { tl().layers[1].locked = false; });
step("instance name", function () { inst("outer").name = "o"; });
step("matrix", function () { var e = inst("outer"), m = e.matrix; m.tx += 12; m.a = 2; e.matrix = m; });
step("matrix read and changed only", function (d) { inst("outer").matrix.tx = 999; d.selectNone(); });
step("edit inner through the library", function () {
  var t = L.items[L.findItemIndex("inner")].timeline;
  t.layers[0].frames[0].actionScript = "stop();";
});
step("enter inner", function () { L.editItem("inner"); });
step("bigger inner", function (d) { d.addNewRectangle({ left: -100, top: -100, right: 100, bottom: 100 }, 0); });
step("frames in inner", function () { tl().insertFrames(5); });
step("keyframe in inner", function () { tl().insertKeyframe(3); });
step("go to frame", function () { tl().currentFrame = 3; });
step("inner's layer", function () { tl().addNewLayer("second"); });
step("straight to middle", function () { L.editItem("middle"); });
step("edit middle", function (d) { d.selectAll(); d.moveSelectionBy({ x: 7, y: 0 }); });
step("out", function (d) { d.exitEditMode(); d.exitEditMode(); d.editScene(0); });
step("rename inner", function () { L.selectItem("inner"); L.renameItem("core"); });
step("rename by its name", function () { L.items[L.findItemIndex("middle")].name = "centre"; });
step("rename while in it", function () { L.editItem("core"); L.selectItem("core"); L.renameItem("core2"); });
step("edit it then", function () { tl().layers[0].name = "x"; });
step("out again", function (d) { d.editScene(0); });
step("into a folder", function () { L.moveToFolder("things", "centre", true); });
step("duplicate", function () { L.duplicateItem("outer"); });
step("linkage", function () { L.items[L.findItemIndex("outer")].linkageExportForAS = true; });
step("type", function () { L.items[L.findItemIndex("outer")].symbolType = "button"; });
step("new item", function () { L.addNewItem("button", "fresh"); });
step("new folder", function () { L.newFolder("more"); });
step("place fresh", function () { L.addItemToDocument({ x: 5, y: 5 }, "fresh"); });
step("swap", function () { inst("outer").libraryItem = L.items[L.findItemIndex("unused")]; });
step("swap back", function () { inst("unused").libraryItem = L.items[L.findItemIndex("outer")]; });
step("delete a symbol used", function () { L.deleteItem("core2"); });
step("a symbol of that name again", function () { L.addNewItem("movie clip", "core2"); });
step("keyframes", function () { tl().insertFrames(10); tl().insertKeyframe(5); tl().insertBlankKeyframe(7); });
step("cut frames", function () { tl().removeFrames(2, 4); });
step("layers reordered", function () { tl().reorderLayer(0, 1, false); });
step("mask", function () { tl().layers[0].layerType = "mask"; });
step("layer sorted by a script", function (d) { tl().layers.reverse(); d.selectNone(); });
step("elements sorted by a script", function (d) { tl().layers.forEach(function (l) { l.frames[0].elements.reverse(); }); d.selectNone(); });
step("layer deleted", function () { tl().addNewLayer("z"); tl().deleteLayer(0); });
step("text", function () {
  tl().layers.forEach(function (l) { l.frames[0].elements.forEach(function (e) {
    if (e.elementType === "text") { e.textType = "dynamic"; e.setTextString("more words"); e.setTextAttr("size", 20); } }); });
});
step("text back", function () {
  tl().layers.forEach(function (l) { l.frames[0].elements.forEach(function (e) {
    if (e.elementType === "text") e.textType = "static"; }); });
});
step("an outline's point", function () {
  var done = false;
  tl().layers.forEach(function (l) { l.frames[0].elements.forEach(function (e) {
    if (done || e.elementType !== "shape" || e.isGroup || !e.vertices.length) return;
    var b = [e.left, e.top], v = e.vertices.length;
    e.beginEdit(); e.edges[0].splitEdge(0.5); e.endEdit(); done = true;
  }); });
  if (!done) fl.trace("no outline");
});
step("ungroup", function (d) { d.selectAll(); d.unGroup(); });
step("arrange", function (d) { d.selectAll(); d.arrange("back"); d.selectNone(); });
step("delete everything", function (d) { d.selectAll(); d.deleteSelection(); });
step("new scene", function (d) { d.addNewScene("two"); });
step("draw there", function (d) { d.addNewOval({ left: 0, top: 0, right: 50, bottom: 40 }); });
step("first scene", function (d) { d.editScene(0); });
step("duplicate scene", function (d) { d.duplicateScene(); });
step("delete scene", function (d) { d.deleteScene(); });
step("stage", function (d) { d.width = 800; d.frameRate = 30; });
step("delete items", function () { L.deleteItem("outer"); L.deleteItem("things"); });
fl.trace("bad: " + bad);
"##;

#[test]
fn as_made_anew_after_each_edit() {
    for hold in [false, true] {
        let script = format!("{COMPARE}{MAKE}var HOLD = {hold}, held = [];{EDITS}");
        let out = run(&script, default_host());
        assert_eq!(out.error, None, "{}", out.output);
        assert_eq!(out.output.trim(), "bad: 0", "held: {hold}");
    }
}

/// Symbols' timelines a script holds follow edits, and their objects are the same ones.
#[test]
fn held_timelines_follow() {
    let script = format!(
        "{MAKE}{}",
        r##"
var t = L.items[L.findItemIndex("inner")].timeline, k = t.layers[0].frames[0], e = k.elements[0];
var o = L.items[L.findItemIndex("outer")].timeline.layers[0].frames[0].elements[0], w = o.width;
t.layers[0].frames[0].actionScript = "stop();";
fl.trace(k.actionScript + " " + (t === L.items[L.findItemIndex("inner")].timeline) + " " + (k.elements[0] === e));
// Two symbols up, the size follows.
e.width = 200;
fl.trace(w + " " + o.width + " " + (L.items[L.findItemIndex("outer")].timeline.layers[0].frames[0].elements[0] === o));
"##
    );
    let out = run(&script, default_host());
    assert_eq!(out.error, None, "{}", out.output);
    assert_eq!(out.output.trim(), "stop(); true true\n50 200 true");
}

/// On documents of `KEPT_FLAS` (a list of files, `:` between): run by hand.
#[test]
#[ignore = "needs documents"]
fn on_real_documents() {
    for f in std::env::var("KEPT_FLAS").unwrap().split(':') {
        let x = ide_xfl::XflFiles::from_zip(&std::fs::read(f).unwrap()).unwrap();
        let doc = ide_model::Document::load(&x).unwrap();
        let script = format!(
            "{COMPARE}{}",
            r##"
var L = fl.getDocumentDOM().library;
check("at first");
var syms = L.items.filter(function (i) { return i.timeline; });
for (var i = 0; i < 4; i++) {
  var s = syms[Math.floor(i * syms.length / 4)], n = s.name;
  step("script " + n, function () { s.timeline.layers[0].frames[0].actionScript = "// x"; });
  step("enter " + n, function () { L.editItem(n); });
  step("draw in " + n, function (d) {
    d.getTimeline().layers.forEach(function (l) { if (l.locked) l.locked = false; if (!l.visible) l.visible = true; });
    d.addNewRectangle({ left: -900, top: 0, right: 900, bottom: 50 }, 0);
  });
  step("rename " + n, function () { L.selectItem(n); L.renameItem("kept " + i); });
  step("leave " + n, function (d) { d.editScene(0); });
  step("select", function (d) { d.selectAll(); d.moveSelectionBy({ x: 1, y: 0 }); });
  if (i % 4 === 3) step("delete " + n, function () { if (!L.deleteItem(s.name)) throw "not deleted"; });
}
fl.trace("bad: " + bad);
"##
        );
        let out = run_with_documents(&script, default_host(), None, vec![("d".into(), doc)]);
        assert_eq!(out.error, None, "{}", out.output);
        assert_eq!(out.output.trim(), "bad: 0", "{f}");
        println!("{f}: as made anew");
    }
}
