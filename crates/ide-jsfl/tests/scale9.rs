//! 9-slice guides from JSFL, as legacy 5.5 sets them (`s9.jsfl` / `s9.txt`).

struct NoFiles;

impl ide_jsfl::Host for NoFiles {
    fn read(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn write(&mut self, _: &str, _: &[u8], _: bool) -> bool {
        true
    }
    fn exists(&mut self, _: &str) -> bool {
        false
    }
    fn create_folder(&mut self, _: &str) -> bool {
        true
    }
}

#[test]
fn guides_as_legacy_places_them() {
    let script = r#"
function r(o){ return "L"+o.left+" T"+o.top+" R"+o.right+" B"+o.bottom; }
var doc = fl.createDocument("timeline");
var specs = [["a",10,20,110,60],["b",0.35,0.65,33.65,18.35]];
for (var k = 0; k < specs.length; k++) {
  var s = specs[k];
  doc.selectNone();
  doc.addNewRectangle({left:s[1],top:s[2],right:s[3],bottom:s[4]}, 0, false, true);
  doc.selectAll();
  var sel = doc.selection;
  for (var q = 0; q < sel.length; q++) if (sel[q].elementType == "instance") sel[q].selected = false;
  doc.convertToSymbol("movie clip", s[0], "top left");
}
var lib = doc.library;
for (var k = 0; k < specs.length; k++) {
  lib.selectItem(specs[k][0]);
  fl.trace(specs[k][0] + " before " + lib.items[k].scalingGrid);
  lib.setItemProperty("scalingGrid", true);
  var it = lib.items[k];
  fl.trace(specs[k][0] + " after " + it.scalingGrid + " " + r(it.scalingGridRect));
}
lib.selectItem("b");
lib.setItemProperty("scalingGridRect", {left:-40.3, top:-20.07, right:40, bottom:21.5});
fl.trace("b set " + r(lib.items[1].scalingGridRect));
lib.setItemProperty("scalingGrid", false);
fl.trace("b off " + lib.items[1].scalingGrid);
"#;
    let out = ide_jsfl::run(script, Box::new(NoFiles));
    assert_eq!(out.error, None, "{}", out.output);
    let want = "a before false\n\
                a after true L25 T10 R75 B30\n\
                b before false\n\
                b after true L8.3 T4.4 R25 B13.3\n\
                b set L-40.3 T-20.05 R40 B21.5\n\
                b off false\n";
    assert_eq!(out.output, want);
}

/// `element.selected` reads and changes the document's selection (legacy 5.5's reference:
/// "specifies whether the element is selected").
#[test]
fn element_selected() {
    let script = r#"
var doc = fl.createDocument("timeline");
fl.objectDrawingMode = true;
doc.addNewRectangle({left:0,top:0,right:10,bottom:10}, 0);
doc.addNewRectangle({left:20,top:0,right:30,bottom:10}, 0);
doc.addNewRectangle({left:40,top:0,right:50,bottom:10}, 0);
var els = doc.getTimeline().layers[0].frames[0].elements;
doc.selectNone();
fl.trace(els[0].selected + " " + doc.selection.length);
els[0].selected = true;
els[2].selected = true;
fl.trace(els[0].selected + " " + els[1].selected + " " + els[2].selected + " " + doc.selection.length);
doc.selectAll();
els[1].selected = false;
fl.trace(els[0].selected + " " + els[1].selected + " " + els[2].selected + " " + doc.selection.length);
els[1].selected = false;
fl.trace(doc.selection.length);
"#;
    let out = ide_jsfl::run(script, Box::new(NoFiles));
    assert_eq!(out.error, None, "{}", out.output);
    assert_eq!(
        out.output,
        "false 0\ntrue false true 2\ntrue false true 2\n2\n"
    );
}
