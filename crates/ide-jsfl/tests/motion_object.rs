/// `setFilterProperty` past a motion tween's first frame keys that property only, so several
/// calls add up, and `getFilters` gives what is there at the playhead (jsfl-gaps B62).
#[test]
fn filter_properties_are_keyed_one_by_one() {
    let script = r##"
var d = fl.createDocument("timeline"), t = d.getTimeline();
d.addNewRectangle({left: 100, top: 100, right: 180, bottom: 160}, 0); d.selectAll(); d.convertToSymbol("movie clip", "s", "top left");
t.insertFrames(10); t.currentFrame = 0; d.selectAll(); t.createMotionObject();
t.currentFrame = 0; d.selectAll(); d.addFilter("dropShadowFilter");
t.currentFrame = 10; d.selectAll();
d.setFilterProperty("blurX", 0, 25); d.setFilterProperty("blurY", 0, 15);
d.setFilterProperty("distance", 0, 45); d.setFilterProperty("strength", 0, 200);
function show(frame) {
  t.currentFrame = frame; d.selectNone(); d.selectAll();
  var f = d.getFilters()[0], e = t.layers[0].frames[frame].elements[0].filters[0];
  var r = [f, e].map(function (f) { return [f.blurX, f.blurY, f.distance, f.strength].map(Math.round).join(" "); });
  fl.trace(frame + ": " + r.join(" | "));
}
show(0); show(5); show(10);
"##;
    let out = ide_jsfl::run(script, Box::new(ide_jsfl::NoFiles));
    assert_eq!(out.error, None, "{}", out.output);
    assert_eq!(
        out.output.lines().collect::<Vec<_>>(),
        [
            "0: 5 5 5 100 | 5 5 5 100",
            "5: 15 10 25 150 | 15 10 25 150",
            "10: 25 15 45 200 | 25 15 45 200",
        ]
    );
}
