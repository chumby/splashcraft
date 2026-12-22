//! Scripts that once lost work: calls that acted on something other than what was selected,
//! and ones that ended the program.

fn run(script: &str) -> String {
    let out = ide_jsfl::run(
        &format!(
            "var doc = fl.createDocument(); var tl = doc.getTimeline();\n\
             function names() {{ var r = []; for (var i = 0; i < tl.layers.length; i++) {{\n\
             var e = tl.layers[i].frames[0].elements; var k = [];\n\
             for (var j = 0; j < e.length; j++) k.push(e[j].elementType == 'shape' && e[j].isGroup ? 'group' + e[j].members.length : e[j].elementType);\n\
             r.push(tl.layers[i].name + ':' + k.join()); }} return r.join(' '); }}\n\
             function text(x, s) {{ doc.addNewText({{left: x, top: 0, right: x + 50, bottom: 20}}); doc.setTextString(s); doc.selectNone(); }}\n{script}"
        ),
        Box::new(ide_jsfl::NoFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    out.output
}

/// Inside a group being edited, a call takes the members selected, not the group.
#[test]
fn members_of_a_group() {
    let start = "text(0, 'a'); text(100, 'b'); text(200, 'c'); doc.selectAll(); doc.group();\n\
                 doc.enterEditMode(); var g = tl.layers[0].frames[0].elements[0];\n\
                 doc.selectNone(); doc.selection = [g.members[1]];\n";
    for call in ["doc.deleteSelection()", "doc.clipCut()"] {
        assert_eq!(
            run(&format!(
                "{start}{call}; doc.exitEditMode(); fl.trace(names());"
            )),
            "Layer 1:group2\n",
            "{call}"
        );
    }
    let out = run(&format!(
        "{start}doc.setElementTextAttr('size', 33); var m = tl.layers[0].frames[0].elements[0].members;\n\
         fl.trace([m[0].getTextAttr('size'), m[1].getTextAttr('size')].join());"
    ));
    assert_eq!(out, "12,33\n");
    let out = run(&format!(
        "{start}var e = ''; try {{ doc.distributeToLayers(); }} catch (x) {{ e = 'refused'; }}\n\
         doc.exitEditMode(); fl.trace(e + ' ' + names());"
    ));
    assert_eq!(out, "refused Layer 1:group3\n");
}

/// What is selected stays so when layers are deleted, cut, moved or put in.
#[test]
fn the_selection_follows_its_layer() {
    let start = "text(0, 'low'); tl.addNewLayer('Top'); text(100, 'top');\n";
    // Layer 0 is Top, layer 1 Layer 1.
    let pick = |l: u32| {
        format!(
            "{start}doc.selectNone(); doc.selection = [tl.layers[{l}].frames[0].elements[0]];\n"
        )
    };
    for gone in ["tl.deleteLayer(0)", "tl.cutLayers(0)"] {
        assert_eq!(
            run(&format!(
                "{}{gone}; doc.deleteSelection(); fl.trace(names());",
                pick(0)
            )),
            "Layer 1:text\n",
            "{gone}"
        );
        assert_eq!(
            run(&format!(
                "{}{gone}; doc.deleteSelection(); fl.trace(names());",
                pick(1)
            )),
            "Layer 1:\n",
            "{gone}"
        );
    }
    assert_eq!(
        run(&format!(
            "{}tl.reorderLayer(0, 1, false); doc.deleteSelection(); fl.trace(names());",
            pick(0)
        )),
        "Layer 1:text Top:\n"
    );
}

/// A part of a shape picked before a call that gives the shape other edges.
#[test]
fn a_picked_part_after_its_shape_changed() {
    for op in [
        "smoothSelection()",
        "straightenSelection()",
        "optimizeCurves(100, true)",
    ] {
        for then in [
            "deleteSelection()",
            "moveSelectionBy({x: 5, y: 5})",
            "group()",
            "clipCopy()",
            "duplicateSelection()",
            "convertToSymbol('graphic', 'S', 'top left')",
        ] {
            run(&format!(
                "doc.addNewRectangle({{left: 0, top: 0, right: 100, bottom: 80}}, 20);\n\
                 doc.selectNone(); doc.mouseDblClk({{x: 50, y: 0}}, false, false, true);\n\
                 doc.{op}; doc.{op}; doc.{then};"
            ));
        }
    }
}

#[test]
fn a_percent_sign_before_another_alphabet() {
    assert_eq!(
        ide_jsfl::uri_to_path("file:///tmp/100%日本%20x.txt"),
        "/tmp/100%日本 x.txt"
    );
}
