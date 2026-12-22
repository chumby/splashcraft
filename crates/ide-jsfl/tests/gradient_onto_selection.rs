fn run(script: &str) -> Vec<String> {
    let out = ide_jsfl::run(script, Box::new(ide_jsfl::LocalFiles));
    assert_eq!(out.error, None, "{}", out.output);
    out.output.lines().map(str::to_owned).collect()
}

#[test]
fn own_matrix_is_used_but_not_the_toolbars() {
    let out = run(r##"
        var d = fl.createDocument("timeline"), tl = d.getTimeline();
        function m() { var f = tl.layers[0].frames[0].elements[0].contours, r; for (var i = 0; i < f.length; i++) if (f[i].interior) r = f[i].fill.matrix; return r.a.toFixed(3) + " " + r.tx; }
        function draw() { d.selectAll(); if (d.selection.length) d.deleteSelection(); d.setCustomStroke({style: "noStroke"}); d.setFillColor("#FFFFFF");
            d.addNewOval({left: 60, top: 80, right: 160, bottom: 140}, false, true); d.selectNone(); d.selectAll(); }
        function fill(x) { var g = {style: "radialGradient", colorArray: ["#FF0000", "#00FF0000"], posArray: [0, 255], linearRGB: false, overflow: "extend", focalPoint: 0}; if (x) g.matrix = {a: 0.05, b: 0, c: 0, d: 0.05, tx: 100, ty: 100}; d.setCustomFill(g); }
        draw(); fill(true); fl.trace(m());
        draw(); fill(true); fl.trace(m());
        var kept = d.getCustomFill("toolbar"); draw(); d.setCustomFill(kept); fl.trace(m());
        draw(); fill(false); fl.trace(m());
    "##);
    assert_eq!(out, ["0.050 100", "0.050 100", "0.062 110", "0.062 110"]);
}
