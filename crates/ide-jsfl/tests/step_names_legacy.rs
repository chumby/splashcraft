//! A script's calls as History steps have legacy 5.5's names: the calls of a script, run here,
//! against legacy 5.5's Edit menu after each.

fn run(script: &str, doc: ide_model::Document) -> ide_jsfl::Outcome {
    let host = Box::new(ide_jsfl::LocalFiles);
    let out = ide_jsfl::run_with_documents(script, host, None, vec![("t".into(), doc)]);
    assert_eq!(out.error, None, "{}", out.output);
    out
}

/// A method made of two edits (the fill's colour, the stroke's) is one step, undone at once.
#[test]
fn swap_colours_is_one_step() {
    let out = run(
        r##"var d = fl.getDocumentDOM(); d.setCustomFill({color: "#ff0000"});
        d.addNewRectangle({left:0,top:0,right:50,bottom:50},0); d.selectAll();"##,
        ide_model::Document::new_blank("t"),
    );
    let doc = out.given[0].clone().unwrap();
    let out = run(
        "var d = fl.getDocumentDOM(); d.selectAll(); d.swapStrokeAndFill(); d.swapStrokeAndFill();",
        doc.clone(),
    );
    let names: Vec<&str> = out.steps.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(names, ["Swap Fill and Stroke"; 2]);
    let mut d = doc.clone();
    for s in &out.steps {
        ide_command::apply(&mut d, &s.command).unwrap();
    }
    let after = out.given[0].as_ref().unwrap();
    assert_eq!(d.save().files, after.save().files);
    for s in out.steps.iter().rev() {
        ide_command::apply(&mut d, &s.inverse).unwrap();
    }
    assert_eq!(d.save().files, doc.save().files);
}

/// Smooth and Straighten write a shape's edges in the same order each time.
#[test]
fn reshaped_edges_keep_their_order() {
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..12 {
        let out = run(
            "var d = fl.getDocumentDOM(); d.addNewOval({left:20,top:20,right:120,bottom:80});\
             d.selectAll(); d.straightenSelection(); d.smoothSelection();",
            ide_model::Document::new_blank("t"),
        );
        let files = out.given[0].as_ref().unwrap().save().files;
        let dom = String::from_utf8(files["DOMDocument.xml"].to_vec()).unwrap();
        let at = dom.find("<edges>").unwrap();
        seen.insert(dom[at..dom.find("</edges>").unwrap()].to_owned());
    }
    assert_eq!(seen.len(), 1);
}
