//! JSFL in group-editing mode, as legacy 5.5 runs it: `enterEditMode` on a group or drawing object,
//! drawing into it, `selectAll` inside, `exitEditMode`.

fn run(script: &str) -> ide_jsfl::Outcome {
    ide_jsfl::run(script, Box::new(ide_jsfl::LocalFiles))
}

const LOG: &str = r#"
function n(v){return Math.round(v*100)/100;}
function desc(e){var s=e.elementType;if(e.elementType=="shape")s+=(e.isGroup?" group":"")+(e.isDrawingObject?" drawobj":"");return s+" ["+n(e.left)+","+n(e.top)+" "+n(e.width)+"x"+n(e.height)+"]";}
function L(tag){var d=fl.getDocumentDOM();var tl=d.getTimeline();fl.trace("== "+tag+" cur "+tl.currentLayer);for(var i=0;i<tl.layers.length;i++){var els=tl.layers[i].frames[0].elements,a=[];for(var j=0;j<els.length;j++)a.push(desc(els[j]));fl.trace(" L"+i+": "+a.join("; "));}var a=[];for(var k=0;k<d.selection.length;k++)a.push(desc(d.selection[k]));fl.trace(" selection "+d.selection.length+": "+a.join("; "));}
"#;

#[test]
fn group_editing_mode() {
    let out = run(&format!(
        r##"{LOG}
        var d = fl.createDocument("timeline");
        var f = d.getCustomFill("toolbar"); var s = d.getCustomStroke("toolbar");
        s.style = "noStroke"; d.setCustomStroke(s); f.style = "solid"; f.color = "#0000FF"; d.setCustomFill(f);
        d.addNewRectangle({{left:100,top:100,right:200,bottom:160}},0,false,true);
        f.color = "#00CC00"; d.setCustomFill(f);
        d.addNewRectangle({{left:220,top:120,right:300,bottom:180}},0,false,true);
        d.selectAll(); d.group(); d.selectNone();
        var tl = d.getTimeline(); tl.addNewLayer("two");
        f.color = "#FF0000"; d.setCustomFill(f);
        d.addNewRectangle({{left:350,top:100,right:450,bottom:160}},0,false,true);
        fl.objectDrawingMode = true; f.color = "#FF9900"; d.setCustomFill(f);
        d.addNewOval({{left:100,top:250,right:200,bottom:330}},false,true);
        fl.objectDrawingMode = false; d.selectNone();
        tl.currentLayer = 1; d.selection = [tl.layers[1].frames[0].elements[0]];
        d.enterEditMode(); L("group");
        d.addNewRectangle({{left:230,top:200,right:300,bottom:230}},0,false,true); L("drawn");
        d.selectAll(); L("selectAll"); d.selectNone();
        d.exitEditMode(); L("exit");
        tl.currentLayer = 0; var els = tl.layers[0].frames[0].elements; var o = null;
        for (var i = 0; i < els.length; i++) if (els[i].isDrawingObject) o = els[i];
        d.selectNone(); d.selection = [o];
        d.enterEditMode(); L("drawing object");
        d.addNewOval({{left:180,top:300,right:260,bottom:360}},false,true);
        d.exitEditMode(); L("exit 2");
        "##
    ));
    assert_eq!(out.error, None, "{}", out.output);
    let lines: Vec<&str> = out
        .output
        .lines()
        .filter(|l| !l.starts_with(" L0"))
        .collect();
    assert_eq!(
        lines,
        [
            "== group cur 1",
            " L1: shape group [100,100 200x80]",
            " selection 1: shape [100,100 200x80]",
            "== drawn cur 1",
            " L1: shape group [100,100 200x130]",
            " selection 0: ",
            "== selectAll cur 1",
            " L1: shape group [100,100 200x130]",
            " selection 1: shape [100,100 200x130]",
            "== exit cur 1",
            " L1: shape group [100,100 200x130]",
            " selection 1: shape group [100,100 200x130]",
            "== drawing object cur 0",
            " L1: shape group [100,100 200x130]",
            " selection 1: shape [100,250 100x80]",
            "== exit 2 cur 0",
            " L1: shape group [100,100 200x130]",
            " selection 1: shape group drawobj [100,250 160x110]",
        ],
        "{}",
        out.output
    );
    assert!(out.groups.is_empty());
}

/// On a document the app gives: a drawing object's entry and exit are History steps
/// ("Enter Edit Mode", "Exit Edit Mode"), and a group left open goes back to the app.
#[test]
fn steps_and_mode_left_open() {
    let given = |script: &str| {
        ide_jsfl::run_with_documents(
            script,
            Box::new(ide_jsfl::LocalFiles),
            None,
            vec![("a".into(), ide_model::Document::new_blank("a"))],
        )
    };
    let out = given(
        r#"var d = fl.getDocumentDOM();
        fl.objectDrawingMode = true;
        d.addNewOval({left:0,top:0,right:50,bottom:50},false,false);
        fl.objectDrawingMode = false;
        d.selectAll(); d.enterEditMode();
        d.addNewRectangle({left:40,top:40,right:80,bottom:80},0,false,false);
        d.exitEditMode();
        d.addNewRectangle({left:200,top:0,right:250,bottom:50},0,false,false);
        d.selectAll(); d.selection = [d.getTimeline().layers[0].frames[0].elements[1]];
        fl.trace(d.selection[0].isGroup + " " + d.selection.length);"#,
    );
    assert_eq!(out.error, None, "{}", out.output);
    let labels: Vec<&str> = out.steps.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Oval",
            "Enter Edit Mode",
            "Rectangle",
            "Exit Edit Mode",
            "Rectangle"
        ]
    );
    assert_eq!(out.groups, vec![None]);
    let doc = out.given[0].as_ref().unwrap();
    let out = ide_jsfl::run_with_documents(
        r#"var d = fl.getDocumentDOM(); d.selectAll(); d.group(); d.enterEditMode();"#,
        Box::new(ide_jsfl::LocalFiles),
        None,
        vec![("a".into(), doc.clone())],
    );
    assert_eq!(out.error, None, "{}", out.output);
    let g = out.groups[0].as_ref().expect("left in group-editing mode");
    assert!(!g.drawing);
    assert_eq!(g.frame.group.len(), 1);
}

/// Left in group-editing mode, the mode goes back to the app.
#[test]
fn mode_left_open() {
    let out = run(r#"var d = fl.createDocument("timeline");
        d.addNewRectangle({left:0,top:0,right:50,bottom:50},0);
        d.selectAll(); d.group(); d.enterEditMode();"#);
    assert_eq!(out.error, None, "{}", out.output);
    // Made by the script, so not a given document: nothing to hand back.
    assert!(out.groups.is_empty());
}
