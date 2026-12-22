//! Scripts: groups being edited, and the library changed under what is selected or edited.

fn run(script: &str) -> String {
    let out = ide_jsfl::run(
        &format!(
            "var doc = fl.createDocument(); var tl = doc.getTimeline(); var lib = doc.library;\n\
             function names() {{ return lib.items.map(function (i) {{ return i.name; }}).sort().join(); }}\n\
             function text(x, s) {{ doc.addNewText({{left: x, top: 0, right: x + 50, bottom: 20}}); doc.setTextString(s); doc.selectNone(); }}\n{script}"
        ),
        Box::new(ide_jsfl::NoFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    out.output
}

#[test]
fn inside_a_group() {
    let start = "text(0, 'a'); text(100, 'b'); doc.selectAll(); doc.group(); doc.enterEditMode();\n\
                 function g() { return tl.layers[tl.layers.length - 1].frames[0].elements[0]; }\n";
    let out = run(&format!(
        "{start}doc.selectNone(); doc.selection = [g().members[0]]; doc.duplicateSelection();\n\
         fl.trace([g().members.length, doc.selection.length].join());\n\
         g().members[1].locked = true; doc.unlockAllElements(); fl.trace(g().members[1].locked);"
    ));
    assert_eq!(out, "3,1\nfalse\n");
}

/// The frame copied has a drawing object, not the group it is open as.
#[test]
fn a_keyframe_with_a_drawing_object_open() {
    let out = run(
        "fl.objectDrawingMode = true; doc.addNewRectangle({left: 0, top: 0, right: 50, bottom: 50}, 0);\n\
         fl.objectDrawingMode = false; doc.selectAll(); doc.enterEditMode(); tl.insertKeyframe();\n\
         fl.trace(tl.layers[0].frames.map(function (f) { return f.elements.map(function (e) {\n\
         return e.isDrawingObject; }).join(); }).join(' '));",
    );
    assert_eq!(out, "true true\n");
}

#[test]
fn library_deletes_and_renames() {
    let start = "lib.newFolder('F'); lib.addNewItem('movie clip', 'F/A'); lib.addNewItem('movie clip', 'B');\n";
    // A folder and what is in it, both selected.
    let out = run(&format!(
        "{start}lib.selectItem('F'); lib.selectItem('F/A', false); lib.deleteItem(); fl.trace(names());"
    ));
    assert_eq!(out, "B\n");
    // The symbol being edited renamed, moved, then deleted.
    let out = run(&format!(
        "{start}lib.editItem('B'); lib.selectItem('B'); lib.renameItem('C'); tl = doc.getTimeline();\n\
         text(0, 'in C'); fl.trace(tl.layers[0].frames[0].elements.length);\n\
         lib.moveToFolder('F', 'C'); text(0, 'again'); fl.trace(doc.getTimeline().layers[0].frames[0].elements.length);\n\
         lib.deleteItem('F/C'); text(0, 'scene'); fl.trace(doc.getTimeline().layers[0].frames[0].elements.length + ' ' + names());"
    ));
    assert_eq!(out, "1\n2\n1 F,F/A\n");
    // What is selected stays so, whatever goes from under it.
    let out = run(&format!(
        "{start}lib.addItemToDocument({{x: 0, y: 0}}, 'B'); text(100, 'kept'); doc.selectNone();\n\
         var e = tl.layers[0].frames[0].elements; doc.selection = [e[e.length - 1]];\n\
         lib.deleteItem('B'); fl.trace(doc.selection.length + ' ' + doc.selection[0].elementType);"
    ));
    assert_eq!(out, "1 text\n");
}

/// A symbol's timeline kept in a variable is the one being edited, after edits too.
#[test]
fn a_symbols_timeline_stays_current() {
    let out = run("lib.addNewItem('movie clip', 'B'); lib.editItem('B');\n\
         var t = doc.getTimeline(); text(0, 'a'); t.addNewLayer('top'); text(0, 'b');\n\
         fl.trace([t.layers.length, t.layers[0].frames[0].elements.length, t === doc.getTimeline(), t.name].join());\n\
         doc.exitEditMode(); fl.trace(doc.getTimeline().layers[0].frames[0].elements.length);");
    assert_eq!(out, "2,1,true,B\n0\n");
}
