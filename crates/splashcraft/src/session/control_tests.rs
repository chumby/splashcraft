//! Tests of `session.rs`.

use super::*;

/// A document from a JSFL script (on a new document), as a session.
fn made(script: &str) -> Session {
    let out = ide_jsfl::run(
        &format!("var doc = fl.createDocument(); var tl = doc.getTimeline();\n{script}"),
        Box::new(ide_jsfl::NoFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    let mut s = Session::new("t.fla".into(), out.documents[0].1.clone(), None);
    // The script's playhead aside (a document opens at its saved one): frame 1.
    s.path[0].frame = 0;
    s
}

/// Plays from the current frame for up to `steps` frames: the frames visited.
fn play(s: &mut Session, opts: PlayOptions, steps: usize) -> Vec<(usize, u32)> {
    s.start_playing(opts);
    let mut seen = Vec::new();
    for _ in 0..steps {
        if !s.playing {
            break;
        }
        let at = |s: &Session| {
            let scene = match s.current().timeline {
                TimelineRef::Scene(i) => i,
                _ => 99,
            };
            (scene, s.current().frame)
        };
        let before = at(s);
        s.play_step(opts);
        // The step that stops at the end doesn't move.
        if !s.playing && at(s) == before {
            break;
        }
        seen.push(at(s));
    }
    seen
}

#[test]
fn actions_are_parsed() {
    assert_eq!(
        simple_actions(
            "stop();\n// play();\nthis.gotoAndPlay(\"intro\"); _root.gotoAndStop(\"Scene 2\", 5); nextFrame(); foo(); prevScene()"
        ),
        [
            SimpleAction::Stop,
            SimpleAction::Goto("\"intro\"".into(), true),
            SimpleAction::Goto("5".into(), false),
            SimpleAction::NextFrame,
            SimpleAction::Scene(-1),
        ]
    );
}

/// Typing while a field is edited, as legacy 5.5: each run of typing a "Text Change" step, Undo
/// takes the last run away and editing goes on; other commands (F5) work meanwhile and stay when
/// editing ends.
#[test]
fn typing_steps_while_editing() {
    let mut s = made(
        "doc.addNewText({left: 100, top: 150, right: 260, bottom: 170}, 'Static one');\n\
             doc.selectNone();",
    );
    let er = s.renderer.selectable(&s.current().timeline.clone(), 0)[0];
    let path = s.path(er);
    let text = |s: &Session| match ide_command::element(&s.doc, &path) {
        Some(PageElement::Text(t)) => t.plain_text(),
        _ => String::new(),
    };
    s.text_begin(path.clone(), 6);
    s.text_type("AB");
    s.text_caret(7, false);
    s.text_type("C");
    assert_eq!(text(&s), "StaticACB one");
    assert_eq!(s.undo().as_deref(), Some("Text Change"));
    assert_eq!(text(&s), "StaticAB one");
    assert!(s.text_edit.is_some(), "still editing");
    assert_eq!(s.text_range(), Some((7, 7)));
    assert_eq!(s.history.done().len(), 1);
    // F5 meanwhile: its own step after the typing; both stay.
    s.text_type("X");
    s.frame_action(FrameAction::InsertFrame).unwrap();
    assert_eq!(s.history.done().len(), 3);
    assert!(s.text_edit.is_some());
    s.text_type("Y");
    s.text_end();
    assert_eq!(text(&s), "StaticAXYB one");
    assert_eq!(s.frame_count(), 2);
    assert_eq!(s.history.done().len(), 4);
    // Emptied, then ended: the field goes.
    s.text_begin(path.clone(), 0);
    let n = text(&s).chars().count();
    s.text_caret(n, true);
    s.text_delete(true);
    s.text_caret(0, false);
    s.text_end();
    assert!(
        s.renderer
            .selectable(&s.current().timeline.clone(), 0)
            .is_empty()
    );
}

/// Several selected layers as legacy 5.5: layers a (bottom), b, c, d (top), one rectangle each.
#[test]
fn several_selected_layers() {
    let mut s = made(
        "tl.layers[0].name = 'a';\n\
             doc.addNewRectangle({left: 50, top: 100, right: 130, bottom: 160}, 0, false, true);\n\
             tl.addNewLayer('b');\n\
             doc.addNewRectangle({left: 150, top: 100, right: 230, bottom: 160}, 0, false, true);\n\
             tl.addNewLayer('c');\n\
             doc.addNewRectangle({left: 250, top: 100, right: 330, bottom: 160}, 0, false, true);\n\
             tl.addNewLayer('d');\n\
             doc.addNewRectangle({left: 350, top: 100, right: 430, bottom: 160}, 0, false, true);\n\
             doc.selectNone();",
    );
    let names = |s: &Session| -> String {
        s.timeline()
            .and_then(|t| t.layers.as_ref())
            .map(|l| {
                l.iter()
                    .map(|x| x.name.clone().unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    };
    assert_eq!(names(&s), "d c b a");
    // c, then Shift-click a: c b a, a current, three shapes.
    s.click_layer(1);
    s.click_layer_more(3, true);
    assert_eq!(
        (s.selected_layers(), s.selected_layer),
        (vec![1, 2, 3], Some(3))
    );
    assert_eq!(s.selection.len(), 3);
    // Cmd-click d: added, current.
    s.click_layer_more(0, false);
    assert_eq!(
        (s.selected_layers(), s.selected_layer),
        (vec![0, 1, 2, 3], Some(0))
    );
    // Cmd-click b away: the next selected below (a) current.
    s.click_layer_more(2, false);
    assert_eq!(
        (s.selected_layers(), s.selected_layer),
        (vec![0, 1, 3], Some(3))
    );
    // Cmd-click a away: none below, the topmost (d).
    s.click_layer_more(3, false);
    assert_eq!(
        (s.selected_layers(), s.selected_layer),
        (vec![0, 1], Some(0))
    );
    assert_eq!(s.selection.len(), 2);
    // Delete: both, b current; undone.
    s.layer_action(LayerAction::Delete).unwrap();
    assert_eq!(names(&s), "b a");
    assert_eq!(s.selected_layers(), vec![0]);
    assert_eq!(s.undo().as_deref(), Some("Delete Layer"));
    assert_eq!(names(&s), "d c b a");
    // d and c dragged (by c) to between b and a: in their order, c current.
    s.click_layer(0);
    s.click_layer_more(1, true);
    s.press_layer(1);
    assert_eq!(s.selected_layers(), vec![0, 1]);
    s.layer_action(LayerAction::Move {
        to: 3,
        above: true,
        join: None,
    })
    .unwrap();
    assert_eq!(names(&s), "b d c a");
    assert_eq!(
        (s.selected_layers(), s.selected_layer),
        (vec![1, 2], Some(2))
    );
    // Copy Layers, b clicked, Paste Layers: above b, both selected, the top one current.
    s.layer_action(LayerAction::Copy).unwrap();
    s.click_layer(0);
    s.layer_action(LayerAction::Paste).unwrap();
    assert_eq!(names(&s), "d c b d c a");
    assert_eq!(
        (s.selected_layers(), s.selected_layer),
        (vec![0, 1], Some(0))
    );
    // A drag down the eye column: all hidden, one step; the selected layers kept.
    s.layer_action(LayerAction::Column(
        (0..6).collect(),
        ide_command::layers::Prop::Visible(false),
    ))
    .unwrap();
    assert!(
        s.timeline()
            .and_then(|t| t.layers.as_ref())
            .is_some_and(|l| l.iter().all(|x| x.visible == Some(false)))
    );
    assert_eq!(s.selected_layers(), vec![0, 1]);
    assert_eq!(s.undo().as_deref(), Some("Hide Layers"));
    // A layer dragged onto the trash: the one pressed alone (not selected) goes.
    s.press_layer(2);
    s.layer_action(LayerAction::Delete).unwrap();
    assert_eq!(names(&s), "d c d c a");
    assert_eq!(s.selected_layer, Some(2));
}

/// Stage ↔ timeline selection as legacy 5.5: Layer 1 a blue shape (frame 1), "two" a red shape
/// (frames 1–5), "three" a green group (frames 1–5).
#[test]
fn stage_and_timeline_selection() {
    let mut s = made(
        "doc.addNewRectangle({left: 100, top: 100, right: 200, bottom: 160}, 0, false, true);\n\
             tl.addNewLayer('two');\n\
             doc.addNewRectangle({left: 250, top: 100, right: 350, bottom: 160}, 0, false, true);\n\
             tl.insertFrames(4, false, 0);\n\
             tl.addNewLayer('three');\n\
             doc.addNewRectangle({left: 400, top: 100, right: 500, bottom: 160}, 0, false, true);\n\
             tl.insertFrames(4, false, 0);\n\
             doc.selectNone();\n\
             doc.setSelectionRect({left: 390, top: 90, right: 510, bottom: 170});\n\
             doc.group(); doc.selectNone(); tl.setSelectedLayers(2);",
    );
    let tl = s.current().timeline.clone();
    let on = |s: &Session, layer: usize| {
        s.renderer
            .selectable(&tl, s.current().frame)
            .into_iter()
            .filter(|er| er.layer == layer)
            .collect::<Vec<_>>()
    };
    s.selected_layer = Some(2);
    // A click on the red shape (a part of a raw shape): "two" current, frames 0..5.
    let (b, bp) = (s.selection.clone(), s.part_prints());
    let red = on(&s, 1)[0];
    let reach = ide_geom::select::reach(4.0, 1.0);
    assert!(s.pick_part(red, (300.0, 130.0), reach, false, false));
    s.follow_stage_selection(&b, &bp);
    assert_eq!(s.selected_layer, Some(1));
    assert_eq!(
        s.frame_sel.map(|x| (x.layers, x.frames)),
        Some(((1, 1), (0, 5)))
    );
    // The group: "three".
    let (b, bp) = (s.selection.clone(), s.part_prints());
    s.parts.clear();
    s.selection = on(&s, 0);
    s.follow_stage_selection(&b, &bp);
    assert_eq!(s.selected_layer, Some(0));
    // Shift-click the blue shape: the last clicked's layer.
    let (b, bp) = (s.selection.clone(), s.part_prints());
    let blue = on(&s, 2)[0];
    assert!(s.pick_part(blue, (150.0, 130.0), reach, true, false));
    s.follow_stage_selection(&b, &bp);
    assert_eq!(s.selected_layer, Some(2));
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((0, 1)));
    // Empty stage: the layer kept, no frames.
    let (b, bp) = (s.selection.clone(), s.part_prints());
    s.selection.clear();
    s.parts.clear();
    s.follow_stage_selection(&b, &bp);
    assert_eq!((s.selected_layer, s.frame_sel), (Some(2), None));
    // The layer name "two": all its frames, what it holds, the playhead kept.
    s.set_frame(4);
    s.click_layer(1);
    assert_eq!(s.current().frame, 4);
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((0, 5)));
    assert_eq!(s.selection, on(&s, 1));
    assert_eq!(s.selection.len(), 1);
    // Frame 1 of Layer 1: the blue shape.
    s.click_frame(2, 0, false);
    assert_eq!(s.selection, on(&s, 2));
    assert_eq!(s.selection.len(), 1);
    // Properties shows the Frame inspector for it, until the stage selection changes.
    assert!(s.frame_picked());
    let (b, bp) = (s.selection.clone(), s.part_prints());
    s.selection.clear();
    s.follow_stage_selection(&b, &bp);
    assert!(!s.frame_picked());
    s.click_frame(2, 0, false);
    // Frame 10 of Layer 1 (past its end): nothing.
    s.click_frame(2, 9, false);
    assert!(s.selection.is_empty());
    // A locked layer: frames but nothing on the stage.
    s.set_frame(0);
    s.layer_action(LayerAction::Set(1, ide_command::layers::Prop::Locked(true)))
        .unwrap();
    s.click_layer(1);
    assert_eq!(s.frame_sel.map(|x| x.frames), Some((0, 5)));
    assert!(s.selection.is_empty());
}

/// Command held: the Selection tool for most tools, the Subselection tool for the Pen, no change
/// for Free Transform; back when let go, not in the middle of a drag.
#[test]
fn command_holds_the_selection_tool() {
    let mut s = made("");
    s.tool = Tool::Rectangle;
    s.hold_command(true, false, false);
    assert_eq!(
        (s.tool, s.chosen_tool()),
        (Tool::Selection, Tool::Rectangle)
    );
    s.hold_command(false, true, false);
    assert_eq!(s.tool, Tool::Selection, "kept to the end of a drag");
    s.hold_command(false, false, false);
    assert_eq!((s.tool, s.held), (Tool::Rectangle, None));
    s.tool = Tool::Pen;
    s.hold_command(true, false, false);
    assert_eq!(s.tool, Tool::Subselection);
    s.hold_command(false, false, false);
    assert_eq!(s.tool, Tool::Pen);
    s.hold_command(true, false, true);
    assert_eq!(s.tool, Tool::Pen, "not while a path is drawn");
    s.hold_command(false, false, false);
    for t in [Tool::FreeTransform, Tool::Subselection, Tool::Bind] {
        s.tool = t;
        s.hold_command(true, false, false);
        assert_eq!(s.tool, t);
        s.hold_command(false, false, false);
    }
    // A tool chosen while Command is down stays.
    s.tool = Tool::Brush;
    s.hold_command(true, false, false);
    s.tool = Tool::Oval;
    s.hold_command(true, false, false);
    s.hold_command(false, false, false);
    assert_eq!((s.tool, s.held), (Tool::Oval, None));
}

/// Group-editing mode as legacy 5.5: a group of two rectangles on Layer 1 and a red rectangle on
/// layer "two"; double-clicking the group makes its members the elements, drawing goes into it,
/// leaving selects it again.
/// A script's enterEditMode on a group or drawing object leaves the app in group-editing mode, as
/// legacy 5.5; exitEditMode in a later script, or the app's own exit, leaves it (a drawing object
/// closed again).
#[test]
fn group_mode_from_scripts() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left: 0, top: 0, right: 50, bottom: 50}, 0);\n\
             d.selectAll(); d.group(); d.enterEditMode();",
    )
    .unwrap();
    assert_eq!(
        s.current().group.as_ref().map(|g| g.path.clone()),
        Some(vec![0])
    );
    assert!(s.renderer.group_edit.is_some());
    // The next script starts inside it: its rectangle goes into the group.
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left: 100, top: 0, right: 150, bottom: 50}, 0);\n\
             d.exitEditMode();",
    )
    .unwrap();
    assert!(s.current().group.is_none());
    assert!(s.renderer.group_edit.is_none());
    let fp = ide_command::FramePath {
        timeline: s.current().timeline.clone(),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    assert_eq!(
        ide_command::frame_elements(&s.doc, &fp)
            .unwrap()
            .items
            .len(),
        1
    );
    // A drawing object opened by a script, closed by the app's Edit All.
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM(); fl.objectDrawingMode = true;\n\
             d.addNewOval({left: 0, top: 0, right: 50, bottom: 50}, false, false);\n\
             fl.objectDrawingMode = false; d.selectAll(); d.enterEditMode();\n\
             d.addNewRectangle({left: 40, top: 40, right: 90, bottom: 90}, 0, false, false);",
    )
    .unwrap();
    assert!(
        s.current()
            .group
            .as_ref()
            .is_some_and(|g| g.drawing.is_some())
    );
    let before = s.history.done().len();
    assert!(s.exit_group());
    assert!(s.current().group.is_none());
    let e = ide_command::element(
        &s.doc,
        &ide_command::ElementPath {
            timeline: s.current().timeline.clone(),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        },
    );
    assert!(matches!(e, Some(PageElement::Shape(x)) if x.is_drawing_object == Some(true)));
    // Its steps since it was opened made one.
    assert!(s.history.done().len() < before);
}

#[test]
fn group_editing_mode() {
    let mut s = made(
        "doc.addNewRectangle({left: 100, top: 100, right: 200, bottom: 160}, 0, false, true);\n\
             doc.addNewRectangle({left: 220, top: 120, right: 300, bottom: 180}, 0, false, true);\n\
             doc.selectAll(); doc.group(); doc.selectNone();\n\
             tl.addNewLayer('two');\n\
             doc.addNewRectangle({left: 350, top: 100, right: 450, bottom: 160}, 0, false, true);\n\
             doc.selectNone();",
    );
    let tl = s.current().timeline.clone();
    let group = s
        .renderer
        .selectable(&tl, 0)
        .into_iter()
        .find(|&er| {
            matches!(
                ide_command::element(&s.doc, &s.path(er)),
                Some(ide_model::PageElement::Group(_))
            )
        })
        .expect("the group");
    let keyframe = s.path(group).frame();
    assert!(s.enter_group(group));
    assert_eq!(s.path.len(), 2);
    assert_eq!(s.selected_layer, Some(group.layer));
    // Only the group's members can be picked: its one merge shape.
    let members = s.renderer.selectable(&tl, 0);
    assert_eq!(members.len(), 1, "{members:?}");
    assert!(ide_command::is_merge_shape(&s.doc, &s.path(members[0])));
    assert_eq!(
        s.element_bounds(members[0]),
        Some((100.0, 100.0, 300.0, 180.0))
    );
    // A rectangle drawn now goes into the group's shape.
    let top = |s: &Session| ide_command::frame_elements(&s.doc, &keyframe).map(|l| l.items.len());
    let before = top(&s);
    let r = ide_geom::ops::rect(2400, 4000, 3600, 4600, 1, 0);
    s.draw_shape("Rectangle", &r).unwrap();
    assert_eq!(top(&s), before, "nothing added outside the group");
    let members = s.renderer.selectable(&tl, 0);
    assert_eq!(members.len(), 1);
    assert_eq!(
        s.element_bounds(members[0]),
        Some((100.0, 100.0, 300.0, 230.0))
    );
    assert_eq!(s.path.len(), 2, "still inside");
    // A click in the blue rectangle picks it.
    let reach = ide_geom::select::reach(4.0, 1.0);
    assert!(s.pick_part(members[0], (150.0, 130.0), reach, false, false));
    assert_eq!(s.part_bounds(), Some((100.0, 100.0, 200.0, 160.0)));
    s.parts.clear();
    // Deleting a member leaves the rest of the frame alone.
    s.selection = vec![members[0]];
    s.delete_selection().unwrap();
    assert_eq!(top(&s), before);
    assert_eq!(s.renderer.selectable(&tl, 0).len(), 0, "the group is empty");
    assert_eq!(s.undo().as_deref(), Some("Delete"));
    assert!(s.undo().is_some());
    // Leaving: the group selected again.
    assert!(s.exit_group());
    assert_eq!(s.path.len(), 1);
    assert_eq!(s.selection, vec![group]);
    assert!(s.renderer.group_edit.is_none());
    assert_eq!(s.renderer.selectable(&tl, 0).len(), 2);
    // Edit All leaves too; another frame does as well.
    assert!(s.enter_group(group));
    s.exit_to(0);
    assert!(s.renderer.group_edit.is_none());
}

/// Free Transform on two instances of a 100 × 60 box (registration top left, point in the centre)
/// at (100, 120) and (250, 200), and a raw rectangle: one box round all, its shared point in the
/// middle; each drag one step; a turn kept on the box while the selection lasts.
#[test]
fn free_transform_on_several_elements() {
    let mut s = made(
        "doc.addNewRectangle({left: 0, top: 0, right: 100, bottom: 60}, 0, false, true);\n\
             doc.selectAll(); doc.convertToSymbol('movie clip', 'Box', 'top left');\n\
             doc.deleteSelection();\n\
             doc.library.addItemToDocument({x: 0, y: 0}, 'Box');\n\
             doc.selection[0].x = 100; doc.selection[0].y = 120; doc.selectNone();\n\
             doc.library.addItemToDocument({x: 0, y: 0}, 'Box');\n\
             doc.selection[0].x = 250; doc.selection[0].y = 200; doc.selectNone();",
    );
    s.select_all();
    assert_eq!(s.selection.len(), 2);
    let b = s.many_box().expect("a box round both");
    assert_eq!(b.r, (100.0, 120.0, 350.0, 260.0));
    assert_eq!(b.pivot, (225.0, 190.0));
    let matrices = |s: &Session| -> Vec<[f64; 6]> {
        s.selection
            .iter()
            .map(|&er| {
                let e = ide_command::element(&s.doc, &s.path(er)).unwrap();
                ide_command::element_matrix(e).unwrap()
            })
            .collect()
    };
    // Within a twip: legacy 5.5 rounds the moved positions either way (211.4 here, the Option
    // skew's 245.75 up).
    let near = |a: [f64; 6], b: [f64; 6]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.051);
    // The bottom-right corner +30, +20: about the opposite corner (Free Transform's
    // raw-shape rule, the stage's part).
    let (sx, sy) = (280.0 / 250.0, 160.0 / 140.0);
    let by = [sx, 0.0, 0.0, sy, 100.0 - 100.0 * sx, 120.0 - 120.0 * sy];
    s.transform_many(by, false, "Scale").unwrap();
    let m = matrices(&s);
    assert!(near(m[0], [1.12, 0.0, 0.0, 1.1429, 100.0, 120.0]), "{m:?}");
    assert!(near(m[1], [1.12, 0.0, 0.0, 1.1429, 268.0, 211.43]), "{m:?}");
    assert_eq!(s.undo().as_deref(), Some("Scale"));
    // A turn about the centre stays on the box.
    let (c, n) = (20f64.to_radians().cos(), 20f64.to_radians().sin());
    let turn = |p: (f64, f64)| {
        [
            c,
            n,
            -n,
            c,
            p.0 - c * p.0 + n * p.1,
            p.1 - n * p.0 - c * p.1,
        ]
    };
    s.transform_many(turn((225.0, 190.0)), true, "Rotate")
        .unwrap();
    let b = s.many_box().unwrap();
    assert_eq!(b.r, (100.0, 120.0, 350.0, 260.0), "the box's own size");
    assert!((b.m[1] - n).abs() < 1e-9, "turned: {:?}", b.m);
    assert!((b.pivot.0 - 225.0).abs() < 1e-9 && (b.pivot.1 - 190.0).abs() < 1e-9);
    // Reselecting: square to the stage again.
    s.selection.clear();
    s.select_all();
    assert_eq!(s.many_box().unwrap().m, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(s.undo().as_deref(), Some("Rotate"));
    // The shared point moved to the top left: a turn about it.
    s.select_all();
    s.set_many_pivot((100.0, 120.0));
    assert_eq!(s.many_box().unwrap().pivot, (100.0, 120.0));
    s.transform_many(turn((100.0, 120.0)), true, "Rotate")
        .unwrap();
    let m = matrices(&s);
    assert!(near(m[0], [c, n, -n, c, 100.0, 120.0]), "{m:?}");
    // With a raw shape too: all three in one step.
    s.undo();
    let _ = s.run_jsfl(
        "var doc = fl.getDocumentDOM(); doc.selectNone();\n\
             doc.addNewRectangle({left: 400, top: 140, right: 480, bottom: 200}, 0, false, true);",
    );
    s.selection.clear();
    s.select_all();
    assert_eq!((s.selection.len(), s.parts.len()), (2, 1));
    let b = s.many_box().unwrap();
    assert_eq!(b.r, (100.0, 120.0, 480.0, 260.0));
    let k = 420.0 / 380.0;
    s.transform_many([k, 0.0, 0.0, 1.0, 100.0 - 100.0 * k, 0.0], false, "Scale")
        .unwrap();
    let r = s.parts_bounds().expect("the rectangle");
    assert!(
        (r.2 - 520.0).abs() < 0.06 && (r.0 - (100.0 + 300.0 * k)).abs() < 0.06,
        "{r:?}"
    );
    assert_eq!(s.undo().as_deref(), Some("Scale"));
}

/// The Timeline's Loop button: the playhead ±7 frames inside the timeline, kept when turned off and
/// on, playback cycling over it and jumping into it from outside, whatever Control ▸ Loop Playback
/// says.
#[test]
fn loop_button_range_and_playback() {
    let mut s = made("tl.insertFrames(29);");
    assert_eq!(s.frame_count(), 30);
    s.set_frame(5);
    s.toggle_loop();
    assert_eq!(s.active_loop(), Some((0, 12)), "frame 6: 1-13");
    s.toggle_loop();
    assert_eq!(s.active_loop(), None);
    s.set_frame(19);
    s.toggle_loop();
    assert_eq!(s.active_loop(), Some((0, 12)), "kept");
    let mut t = made("tl.insertFrames(29);");
    t.set_frame(28);
    t.toggle_loop();
    assert_eq!(t.active_loop(), Some((21, 29)), "frame 29 of 30: 22-30");
    // Playing from outside the range goes to its start, then cycles.
    s.loop_range = Some((3, 5));
    s.set_frame(20);
    s.start_playing(PlayOptions::default());
    assert_eq!(s.current().frame, 20);
    let seen: Vec<u32> = (0..6)
        .map(|_| {
            s.play_step(PlayOptions::default());
            s.current().frame
        })
        .collect();
    assert_eq!(seen, [3, 4, 5, 3, 4, 5]);
    assert!(s.playing);
}

/// A document opens at its saved playhead and saves (or publishes) the live one, as legacy 5.5;
/// moving it is no edit.
#[test]
fn playhead_saved_and_restored() {
    let out = ide_jsfl::run(
        "var doc = fl.createDocument(); var tl = doc.getTimeline();\n\
             tl.insertFrames(4); tl.currentFrame = 3;",
        Box::new(ide_jsfl::NoFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    let mut s = Session::new("t.fla".into(), out.documents[0].1.clone(), None);
    assert_eq!(s.current().frame, 3);
    s.set_frame(1);
    s.store_playhead();
    assert!(!s.dirty);
    assert_eq!(s.doc.scenes().next().unwrap().current_frame, Some(1));
    s.set_frame(0);
    s.store_playhead();
    assert_eq!(s.doc.scenes().next().unwrap().current_frame, None);
}

#[test]
fn playback_stops_or_loops() {
    let mut s = made("tl.insertFrames(3);");
    let none = PlayOptions::default();
    assert_eq!(play(&mut s, none, 10), [(0, 1), (0, 2), (0, 3)]);
    assert!(!s.playing);
    // Play at the end starts again from the first frame.
    assert_eq!(play(&mut s, none, 10)[0], (0, 1));
    let looping = PlayOptions {
        looping: true,
        ..none
    };
    s.set_frame(2);
    assert_eq!(play(&mut s, looping, 3), [(0, 3), (0, 0), (0, 1)]);
}

#[test]
fn play_all_scenes_goes_on() {
    let mut s = made(
        "tl.insertFrames(1); doc.addNewScene(); doc.getTimeline().insertFrames(1); doc.editScene(0);",
    );
    let all = PlayOptions {
        all_scenes: true,
        ..Default::default()
    };
    assert_eq!(play(&mut s, all, 10), [(0, 1), (1, 0), (1, 1)]);
    let both = PlayOptions {
        looping: true,
        ..all
    };
    assert_eq!(play(&mut s, both, 3), [(0, 0), (0, 1), (1, 0)]);
}

#[test]
fn simple_frame_actions_in_as2_documents() {
    let script = r#"
            doc.asVersion = 2;
            tl.insertFrames(9);
            tl.convertToKeyframes(2); tl.layers[0].frames[2].name = "loop";
            tl.convertToKeyframes(5); tl.layers[0].frames[5].actionScript = 'gotoAndPlay("loop");';
            tl.addNewLayer("actions");
            tl.convertToKeyframes(4); tl.layers[0].frames[4].actionScript = "stop();";
        "#;
    let mut s = made(script);
    assert!(s.as2());
    let on = PlayOptions {
        frame_actions: true,
        ..Default::default()
    };
    // Stops at frame 5 (index 4).
    assert_eq!(play(&mut s, on, 10), [(0, 1), (0, 2), (0, 3), (0, 4)]);
    // From there on, frame 6 goes back to the label.
    assert_eq!(play(&mut s, on, 3), [(0, 2), (0, 3), (0, 4)]);
    // Off: plays through to the end.
    s.set_frame(0);
    assert_eq!(
        play(&mut s, PlayOptions::default(), 20).last(),
        Some(&(0, 9))
    );
    // An ActionScript 3.0 document ignores them.
    let mut s3 = made(&script.replace("doc.asVersion = 2;", ""));
    assert!(!s3.as2());
    assert_eq!(play(&mut s3, on, 20).last(), Some(&(0, 9)));
}

/// File Info changed by a script that makes no step is kept, and marks the document changed.
#[test]
fn metadata_set_by_a_script() {
    let mut s = made("");
    let (steps, revision) = (s.history.position(), s.revision);
    s.run_jsfl(
        r#"fl.getDocumentDOM().setMetadata("<x:xmpmeta xmlns:x='adobe:ns:meta/'>mine</x:xmpmeta>");"#,
    )
    .unwrap();
    let packet = s.doc.other.get(ide_model::xmp::PATH).unwrap();
    assert!(String::from_utf8_lossy(packet).contains("mine"));
    assert_eq!(s.history.position(), steps);
    assert!(s.revision > revision);
    let revision = s.revision;
    s.run_jsfl("fl.getDocumentDOM().getMetadata();").unwrap();
    assert_eq!(s.revision, revision);
}
