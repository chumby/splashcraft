//! pasteFrames, duplicateLayers and pasteLayers over several layers and between documents, as
//! legacy 5.5.

const HELPERS: &str = r#"
function dump(d) {
  var t = d.getTimeline(), o = [];
  for (var i = 0; i < t.layers.length; i++) {
    var l = t.layers[i], s = l.name;
    for (var f = 0; f < l.frames.length; f++)
      if (l.frames[f].startFrame == f) s += " " + f + "+" + l.frames[f].duration + ":" + l.frames[f].elements.length;
    o.push(s);
  }
  return o.join("|");
}
function mk(list) {
  var d = fl.createDocument("timeline"), t = d.getTimeline();
  for (var i = 0; i < list.length; i++) {
    if (i) t.addNewLayer(list[i]); else t.layers[0].name = list[i];
    d.addNewRectangle({left: 10, top: 120, right: 40, bottom: 150}, 0);
    d.selectNone();
  }
  t.setSelectedFrames(0, 1); t.insertFrames(9, true);
  return d;
}
"#;

#[test]
fn frames_and_layers_between_documents() {
    let script = format!(
        "{HELPERS}{}",
        r#"
mk(["bottom", "mid", "top"]).getTimeline().setSelectedFrames([0, 0, 5, 1, 0, 5, 2, 0, 5], true);
fl.getDocumentDOM().getTimeline().copyFrames();
var b = mk(["x", "y", "z"]);
b.getTimeline().setSelectedFrames([0, 4, 5, 1, 4, 5], true);
b.getTimeline().pasteFrames();
fl.trace(dump(b) + " cur " + b.getTimeline().currentLayer);
var c = mk(["x", "y", "z"]);
c.getTimeline().setSelectedLayers(0, true);
c.getTimeline().setSelectedLayers(2, false);
c.getTimeline().duplicateLayers();
fl.trace(dump(c));
c.getTimeline().copyLayers(0);
var e = mk(["q"]);
e.getTimeline().pasteLayers(0);
fl.trace(dump(e));
"#
    );
    let r = ide_jsfl::run(&script, ide_jsfl::default_host());
    assert!(r.error.is_none(), "{:?}", r.error);
    let want = "z 0+4:1 4+5:1 9+5:1|y 0+4:1 4+5:1 9+5:1|bottom 0+4:0 4+5:1|x 0+10:1 cur 2
z copy 0+10:1|x copy 0+10:1|z 0+10:1|y 0+10:1|x 0+10:1
z copy 0+10:1|q 0+10:1";
    assert_eq!(r.output.trim(), want);
}
