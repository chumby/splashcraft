//! Properties' steps written as scripts do the same again when replayed.

use crate::session::Session;
use ide_command::filters::{Op, Value, new_filter};
use std::sync::Arc;

/// Two movie clips beside each other, a shape between them.
const TWO: &str = r#"
d.addNewRectangle({left:0,top:0,right:60,bottom:60}, 0, false, true);
d.selectAll(); d.convertToSymbol("movie clip", "Box", "top left");
d.selectAll(); d.deleteSelection();
d.addItem({x:100,y:100}, fl.getDocumentDOM().library.items[0]);
d.addItem({x:300,y:100}, fl.getDocumentDOM().library.items[0]);
"#;

fn session(js: &str) -> Session {
    let mut app = crate::App::headless();
    app.run(&egui::Context::default(), crate::Command::New);
    let mut s = app.session.take().unwrap();
    run(&mut s, js);
    s
}

fn run(s: &mut Session, js: &str) {
    let js = format!("var d = fl.getDocumentDOM();\n{js}");
    s.run_jsfl(&js).unwrap();
}

fn select(s: &mut Session, els: &[usize]) {
    s.selection = (els.iter())
        .map(|&element| ide_render::ElementRef {
            layer: 0,
            keyframe: 0,
            element,
        })
        .collect();
}

/// Does `act` with `els` selected, then its step's script on the document as it was: the same.
fn replays(s: &mut Session, els: &[usize], act: impl FnOnce(&mut Session)) {
    select(s, els);
    let before = Arc::clone(&s.doc);
    act(s);
    let after = Arc::clone(&s.doc);
    let script = s.history.done().last().unwrap().jsfl.clone();
    let script = script.expect("a script");
    s.doc = before;
    select(s, els);
    s.run_jsfl(&script)
        .unwrap_or_else(|e| panic!("{e}\n{script}"));
    let list = |d: &ide_model::Document| {
        let t = d.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
        let l = t.layers.as_ref().unwrap().iter().next().unwrap();
        l.frames.clone()
    };
    let (a, b) = (format!("{:?}", list(&s.doc)), format!("{:?}", list(&after)));
    if let Some(k) = a.bytes().zip(b.bytes()).position(|(x, y)| x != y) {
        let part = |t: &str| {
            t.chars()
                .skip(k.saturating_sub(300))
                .take(500)
                .collect::<String>()
        };
        panic!("{script}\nreplayed: {}\n\nby hand: {}", part(&a), part(&b));
    }
    assert_eq!(a.len(), b.len());
}

#[test]
fn filter_steps() {
    let mut s = session(TWO);
    let mut glow = new_filter("GradientGlowFilter");
    glow.strength = Some(1.255);
    let shadow = new_filter("DropShadowFilter");
    let op = |o: Op| move |s: &mut Session| s.filters_op(o).unwrap();
    replays(&mut s, &[0], op(Op::Add("BlurFilter".into())));
    replays(&mut s, &[0], op(Op::Append(vec![shadow.clone()])));
    // The two have different filters: both keep theirs.
    replays(&mut s, &[0, 1], op(Op::Append(vec![glow, shadow.clone()])));
    let stops = vec![(0x00FF00, 0.2, 0.0), (0x12, 1.0, 0.4), (0xFF, 1.0, 1.0)];
    let v = Value::Gradient(stops);
    replays(&mut s, &[1], op(Op::Property(0, "gradient".into(), v)));
    let v = Value::Num(33.0);
    replays(&mut s, &[0], op(Op::Property(0, "blurX".into(), v)));
    // (A glow in one, a blur in the other.)
    replays(&mut s, &[0, 1], op(Op::Reset(0)));
    let v = Value::Str("#12345680".into());
    replays(&mut s, &[0], op(Op::Property(1, "color".into(), v)));
    replays(&mut s, &[0, 1], op(Op::Set(vec![shadow])));
}

/// In a motion tween the other filters keep their keyframes.
#[test]
fn filter_steps_in_a_tween() {
    let mut s = session(
        r#"
d.addNewRectangle({left:0,top:0,right:60,bottom:60}, 0, false, true);
d.selectAll(); d.convertToSymbol("movie clip", "Box", "top left");
d.getTimeline().insertFrames(30, true, 0);"#,
    );
    s.motion_tween(0, 0).unwrap();
    let op = |o: Op| move |s: &mut Session| s.filters_op(o).unwrap();
    let prop = |i: usize, v: f64| op(Op::Property(i, "blurX".into(), Value::Num(v)));
    replays(&mut s, &[0], op(Op::Add("BlurFilter".into())));
    replays(&mut s, &[0], prop(0, 10.0));
    s.set_frame(20);
    replays(&mut s, &[0], prop(0, 40.0));
    let prop_y = op(Op::Property(0, "blurY".into(), Value::Num(25.0)));
    replays(&mut s, &[0], prop_y);
    s.set_frame(10);
    let glow = new_filter("GradientGlowFilter");
    replays(&mut s, &[0], op(Op::Append(vec![glow])));
    select(&mut s, &[0]);
    prop(1, 30.0)(&mut s);
    replays(&mut s, &[0], op(Op::Reset(1)));
    let v = Value::Gradient(vec![(0x00FF00, 0.0, 0.0), (0xFF, 1.0, 1.0)]);
    replays(&mut s, &[0], op(Op::Property(1, "gradient".into(), v)));
}

#[test]
fn colour_effects_of_several() {
    use ide_command::color_effect::Effect;
    let mut s = session(TWO);
    let set = |e: Effect| move |s: &mut Session| s.set_color_effect(e).unwrap();
    let e = Effect::Advanced {
        percent: [50.0, 60.0, 70.0, 80.0],
        offset: [1.0, 2.0, 3.0, 4.0],
    };
    replays(&mut s, &[0, 1], set(e));
    replays(&mut s, &[0, 1], set(Effect::None));
    replays(&mut s, &[0, 1], set(Effect::Alpha(40.0)));
}

#[test]
fn display_settings_of_several() {
    use ide_command::symbol::InstanceProp as P;
    let mut s = session(TWO);
    for p in [P::Blend("multiply".into()), P::Visible(false)] {
        replays(&mut s, &[0, 1], |s| s.set_instance(p).unwrap());
    }
}

/// Insert ▸ Motion Tween on frames with keyframes beside them: each selected span becomes a tween,
/// none longer than it was; only a layer of one frame grows, to a second.
#[test]
fn motion_tweens_keep_the_keyframes_after_them() {
    let setup = |more: &str| {
        session(&format!(
            r#"
d.addNewRectangle({{left:0,top:0,right:60,bottom:60}}, 0, false, true);
d.selectAll(); d.convertToSymbol("movie clip", "Box", "top left");
var t = d.getTimeline(); {more}"#
        ))
    };
    let spans = |s: &Session| -> Vec<(u32, u32, bool)> {
        let t = s.doc.timeline(&ide_model::TimelineRef::Scene(0)).unwrap();
        let l = t.layers.as_ref().unwrap().iter().next().unwrap();
        (l.frames.as_ref().unwrap().iter())
            .map(|f| {
                (
                    f.index.unwrap_or(0),
                    f.duration(),
                    f.motion_object.is_some(),
                )
            })
            .collect()
    };
    let tween = |s: &mut Session, from: u32, to: u32| {
        s.select_frames((0, 0), (from, to));
        s.frame_action(crate::session::FrameAction::MotionTween)
            .unwrap();
    };
    let keys = "t.insertFrames(10); t.insertKeyframe(1);";
    let mut s = setup(keys);
    tween(&mut s, 0, 1);
    assert_eq!(spans(&s), [(0, 1, true), (1, 10, false)]);
    // The rest, with the tween there left as it is; one Undo takes both back.
    let mut s = setup(keys);
    tween(&mut s, 0, 11);
    assert_eq!(spans(&s), [(0, 1, true), (1, 10, true)]);
    s.undo();
    assert_eq!(spans(&s), [(0, 1, false), (1, 10, false)]);
    let mut s = setup("");
    tween(&mut s, 0, 1);
    assert_eq!(spans(&s), [(0, 24, true)]);
}

/// Every arranging, frame, layer, scene and library step does the same when replayed (History
/// ▸ Replay, Save As Command).
#[test]
fn steps_do_the_same_replayed() {
    use crate::session::{
        FrameAction as F, LayerAction as L, LibraryAction as I, SceneAction as S,
    };
    use ide_command::layers::{Kind, Prop};
    use ide_command::{Arrange, Combine, ShapeOp, align, transform};
    type Act = Box<dyn Fn(&mut Session) -> Result<(), String>>;
    const SHAPES: &str = r#"
d.addNewRectangle({left:0,top:0,right:60,bottom:60}, 0, false, true);
d.setFillColor(0xff0000);
d.addNewOval({left:200,top:20,right:290,bottom:80}, false, false);
"#;
    const OBJECTS: &str = r#"
fl.objectDrawingMode = true;
d.addNewRectangle({left:0,top:0,right:60,bottom:60}, 0, false, true);
d.addNewRectangle({left:30,top:20,right:100,bottom:90}, 0, false, true);
fl.objectDrawingMode = false;
"#;
    const FRAMES: &str = r#"
d.addNewRectangle({left:0,top:0,right:60,bottom:60}, 0, false, true);
d.selectAll(); d.convertToSymbol("movie clip", "Box", "top left"); d.selectNone();
var t = d.getTimeline(); t.insertFrames(19);
t.insertKeyframe(5); t.insertKeyframe(10); t.insertBlankKeyframe(15);
t.addNewLayer("two"); t.insertKeyframe(7); t.addNewLayer("three");
d.library.newFolder("Fold"); d.addNewScene("Second"); d.editScene(0);
"#;
    let mut cases: Vec<(String, &str, Act)> = Vec::new();
    let mut add = |n: String, doc, act: Act| cases.push((n, doc, act));
    // On the two clips.
    for op in [
        align::Op::Align(align::Edge::Left),
        align::Op::Align(align::Edge::Top),
        align::Op::Distribute(align::Edge::Left),
        align::Op::Match(true, true),
        align::Op::Space(false),
    ] {
        add(
            format!("{op:?}"),
            TWO,
            Box::new(move |s| s.align_selection(op)),
        );
    }
    for op in [
        transform::Op::Rotate(30.0),
        transform::Op::Scale(-1.0, 1.0),
        transform::Op::ScaleRotate(1.5, 20.0),
        transform::Op::Skew(10.0, 5.0),
        transform::Op::RemoveTransform,
    ] {
        let act = move |s: &mut Session| s.transform_selection(op);
        add(format!("{op:?} clips"), TWO, Box::new(act));
        add(format!("{op:?} shape"), SHAPES, Box::new(act));
        add(format!("{op:?} objects"), OBJECTS, Box::new(act));
    }
    for doc in [TWO, SHAPES, OBJECTS] {
        let k = doc.len();
        add(format!("group {k}"), doc, Box::new(|s| s.group_selection()));
        add(
            format!("delete {k}"),
            doc,
            Box::new(|s| s.delete_selection()),
        );
        add(format!("duplicate {k}"), doc, Box::new(|s| s.duplicate()));
        add(
            format!("copy by {k}"),
            doc,
            Box::new(|s| s.copy_selection_by(13.5, 7.25)),
        );
        add(
            format!("to layers {k}"),
            doc,
            Box::new(|s| s.distribute_to_layers()),
        );
        add(format!("lock {k}"), doc, Box::new(|s| s.lock_selection()));
        add(
            format!("break {k}"),
            doc,
            Box::new(|s| s.take_apart_selection(false)),
        );
        add(
            format!("resize {k}"),
            doc,
            Box::new(|s| s.panel_resize(1.5, 0.5)),
        );
        add(
            format!("nudge {k}"),
            doc,
            Box::new(|s| {
                s.nudge(0.35, -10.0);
                Ok(())
            }),
        );
    }
    for op in [
        Arrange::Front,
        Arrange::Forward,
        Arrange::Backward,
        Arrange::Back,
    ] {
        add(
            format!("{op:?}"),
            OBJECTS,
            Box::new(move |s| {
                // One of the two.
                s.selection.truncate(1);
                s.arrange_selection(op)
            }),
        );
    }
    for op in [
        Combine::Union,
        Combine::Intersect,
        Combine::Punch,
        Combine::Crop,
    ] {
        add(
            format!("{op:?}"),
            OBJECTS,
            Box::new(move |s| s.combine_selection(op)),
        );
    }
    for op in [
        ShapeOp::Expand {
            distance: 4.0,
            inset: false,
        },
        ShapeOp::Soften {
            distance: 4.0,
            steps: 3,
            inset: true,
        },
        ShapeOp::Smooth,
        ShapeOp::Straighten,
        ShapeOp::Optimize {
            strength: 60.0,
            multiple: true,
        },
    ] {
        let op2 = op;
        add(
            format!("{op:?}"),
            SHAPES,
            Box::new(move |s| s.modify_shape(op2)),
        );
    }
    add(
        "lines to fills".into(),
        SHAPES,
        Box::new(|s| s.convert_lines_to_fills()),
    );
    // Frames: one, several, on two layers.
    for (a, b, c, d) in [
        (2, 2, 3, 4),
        (2, 2, 3, 12),
        (1, 2, 6, 9),
        (0, 2, 15, 20),
        (2, 2, 5, 6),
    ] {
        for act in [
            F::InsertFrame,
            F::RemoveFrames,
            F::InsertKeyframe,
            F::InsertBlankKeyframe,
            F::ConvertToKeyframes,
            F::ConvertToBlankKeyframes,
            F::ClearKeyframe,
            F::ClearFrames,
            F::Reverse,
            F::ClassicTween,
            F::ShapeTween,
            F::RemoveTween,
            F::MotionTween,
            F::CutFrames,
        ] {
            add(
                format!("{act:?} layers {a}-{b} frames {c}..{d}"),
                FRAMES,
                Box::new(move |s| {
                    s.select_frames((a, b), (c, d));
                    s.frame_action(act)
                }),
            );
        }
    }
    // Layers.
    let layer = |cur: usize, act: L| -> Act {
        Box::new(move |s| {
            s.selected_layer = Some(cur);
            s.layer_action(act.clone())
        })
    };
    for cur in 0..3 {
        for act in [
            L::New(Kind::Normal),
            L::New(Kind::Folder),
            L::New(Kind::Mask),
            L::Delete,
            L::Duplicate,
            L::Cut,
            L::MotionGuide,
            L::ShowAll,
            L::Move {
                to: 0,
                above: true,
                join: None,
            },
            L::Move {
                to: 2,
                above: false,
                join: None,
            },
            L::Solo(cur, Prop::Visible(true)),
            L::Solo(cur, Prop::Locked(true)),
            L::Column(vec![0, 2], Prop::Locked(true)),
            L::SetMany(vec![0, 1], Prop::Visible(false)),
            L::Set(cur, Prop::Name("a \"b\" \\ c".into())),
            L::Set(cur, Prop::Outline(true)),
            L::Set(cur, Prop::Color("#123456".into())),
            L::Set(cur, Prop::Height(200)),
            L::Set(cur, Prop::Type("guide".into())),
            L::Set(cur, Prop::Type("mask".into())),
            L::Set(cur, Prop::Type("folder".into())),
        ] {
            add(format!("{act:?} current {cur}"), FRAMES, layer(cur, act));
        }
    }
    for act in [
        S::Add,
        S::Duplicate,
        S::Delete,
        S::Rename(1, "New \"name\"".into()),
        S::Rename(0, "First".into()),
        S::Reorder(1, 0),
        S::Reorder(0, 2),
    ] {
        let n = format!("{act:?}");
        add(n, FRAMES, Box::new(move |s| s.scene_action(act.clone())));
    }
    for act in [
        I::Duplicate("Box".into()),
        I::Rename("Box".into(), "Crate".into()),
        I::Rename("Fold".into(), "Other".into()),
        I::Delete("Box".into()),
        I::DeleteAll(vec!["Box".into(), "Fold".into()]),
        I::NewFolder,
        I::MoveToFolder("Fold".into(), vec!["Box".into()], false),
        I::MoveToFolder("Made".into(), vec!["Box".into()], false),
    ] {
        let n = format!("{act:?}");
        add(n, FRAMES, Box::new(move |s| s.library_action(act.clone())));
    }
    // What a script can't make the same: times, and which layer or scene is current.
    let text = |d: &ide_model::Document| {
        let mut d = d.clone();
        d.dom.current_timeline = None;
        for t in d.dom.timelines.iter_mut().flat_map(|l| l.iter_mut()) {
            t.current_frame = None;
            for l in t.layers.iter_mut().flat_map(|l| l.iter_mut()) {
                (l.current, l.is_selected) = (None, None);
            }
        }
        let mut items: Vec<String> = (d.symbols.values())
            .map(|s| {
                let mut i = s.item.clone();
                (i.last_modified, i.item_id) = (None, None);
                format!("{i:?}")
            })
            .collect();
        items.sort();
        let folders = strip_ids(&format!("{:?}", d.dom.folders));
        format!("{:?}\n{folders}\n{items:?}", d.dom.timelines)
    };
    let (mut bad, mut none) = (Vec::new(), Vec::new());
    for (name, js, act) in &cases {
        let mut s = session(js);
        s.select_all();
        let (before, n) = (Arc::clone(&s.doc), s.history.position());
        let (selection, layer) = (s.selection.clone(), s.selected_layer);
        if let Err(e) = act(&mut s) {
            none.push(format!("{name}: refused: {e}"));
            continue;
        }
        let made = s.history.position() - n;
        if made == 0 {
            none.push(format!("{name}: no step"));
            continue;
        }
        let picked = &s.history.done()[s.history.done().len() - made..];
        let (script, missing) = crate::jsfl::script(picked);
        if missing > 0 {
            none.push(format!("{name}: no script ({made} steps)"));
            continue;
        }
        let want = text(&s.doc);
        // As it was: the same document, selection and layer, in a window of its own.
        let mut r = session(js);
        r.doc = before;
        r.select_all();
        r.selection = selection;
        if matches!(name.as_str(), "Front" | "Forward" | "Backward" | "Back") {
            r.selection.truncate(1);
        }
        r.selected_layer = layer;
        if let Err(e) = r.run_jsfl(&script) {
            bad.push(format!("{name}: {e}\n   {script}"));
            continue;
        }
        let got = text(&r.doc);
        if !same_within_a_twip(&got, &want) {
            let k = (got.bytes().zip(want.bytes())).position(|(a, b)| a != b);
            let part = |t: &str| {
                let k = k.unwrap_or(0).saturating_sub(80);
                t.chars().skip(k).take(230).collect::<String>()
            };
            bad.push(format!(
                "{name}:\n   {}\n   replayed {}\n   by hand  {}",
                script.replace('\n', "\n   "),
                part(&got),
                part(&want)
            ));
        }
    }
    eprintln!("{} cases\n{}", cases.len(), none.join("\n"));
    assert!(bad.is_empty(), "{} differ\n{}", bad.len(), bad.join("\n"));
}

/// `t` without its item ids, which are made from the time.
fn strip_ids(t: &str) -> String {
    let mut out = String::new();
    for (i, part) in t.split("item_id: Some(\"").enumerate() {
        match part.split_once('"') {
            Some((_, rest)) if i > 0 => out.push_str(rest),
            _ => out.push_str(part),
        }
    }
    out
}

/// Whether two documents' texts are the same but for edges' points up to a twip apart: a
/// script turns a shape in its matrix and merges it after, the stage turns its edges.
fn same_within_a_twip(a: &str, b: &str) -> bool {
    /// A text's numbers inside its `edges: Some("…")`, and all the rest.
    fn split(t: &str) -> (String, Vec<f64>) {
        let (mut rest, mut nums) = (String::new(), Vec::new());
        for (i, part) in t.split("edges: Some(\"").enumerate() {
            let Some((edges, after)) = part.split_once('"').filter(|_| i > 0) else {
                rest.push_str(part);
                continue;
            };
            let mut it = edges.chars().peekable();
            while let Some(c) = it.next() {
                let mut take = |ok: &dyn Fn(char) -> bool| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(|&c| ok(c)) {
                        s.push(c);
                    }
                    s
                };
                if c == '#' {
                    let h = take(&|c| c.is_ascii_hexdigit() || c == '.');
                    let (w, f) = h.split_once('.').unwrap_or((&h, "0"));
                    let w = u32::from_str_radix(w, 16).unwrap();
                    let w = if w >= 0x80_0000 {
                        f64::from(w) - f64::from(0x100_0000)
                    } else {
                        f64::from(w)
                    };
                    let unit = 16f64.powi(f.len() as i32);
                    nums.push(w + f64::from(u32::from_str_radix(f, 16).unwrap()) / unit);
                } else if c == '-' || c.is_ascii_digit() {
                    let d = format!("{c}{}", take(&|c| c.is_ascii_digit() || c == '.'));
                    nums.push(d.parse().unwrap());
                } else if c != ' ' {
                    rest.push(c);
                }
            }
            rest.push_str(after);
        }
        (rest, nums)
    }
    let ((a, x), (b, y)) = (split(a), split(b));
    a == b && x.len() == y.len() && x.iter().zip(&y).all(|(x, y)| (x - y).abs() <= 1.0)
}

/// A script run from the stage sees the merge shape selected there, whole or a part, leaves it
/// selected, and none of its steps leaves it floating, undone or done again.
#[test]
fn scripts_take_merge_shapes() {
    fn run_here(s: &mut Session, js: &str) {
        let i = s.jsfl_input();
        let host = ide_jsfl::default_host();
        let mut out = ide_jsfl::run_at(js, host, i.fonts, i.documents, i.toolbar, i.start);
        let place = out.places.remove(0).unwrap();
        let n = out.steps.len();
        s.apply_jsfl(out).unwrap();
        s.take_jsfl_place(place, n > 0);
    }
    let floating = |s: &Session| format!("{:?}", s.doc.dom.timelines).contains("is_floating: Some");
    for (whole, js, steps) in [
        (
            true,
            "d.moveSelectionBy({x: 300, y: 5}); d.rotateSelection(20);",
            2,
        ),
        (
            false,
            "d.moveSelectionBy({x: 300, y: 5}); d.rotateSelection(20);",
            2,
        ),
        (
            true,
            "d.moveSelectionBy({x: 300, y: 5}); d.selectNone(); d.setFillColor(0x00ff00);",
            2,
        ),
    ] {
        let mut s = session(
            "d.addNewRectangle({left:0,top:0,right:60,bottom:60}, 0, false, true);\nd.setFillColor(0xff0000);\nd.addNewRectangle({left:100,top:0,right:160,bottom:60}, 0, false, true); d.selectNone();",
        );
        s.select_all();
        if !whole {
            let (frame, part) = s.parts[0].clone();
            let mut one = part.clone();
            one.sides.retain(|h| {
                let m = ide_command::merge_map(&s.doc, &frame).unwrap();
                m.edges[h.edge].seg.eval(0.5).0 < 80.0 * 20.0 * 256.0
            });
            assert!(one.sides.len() < part.sides.len() && !one.is_empty());
            s.parts[0].1 = one;
        }
        let start = s.jsfl_start();
        assert_eq!(
            (start.selection.len(), start.part.is_some()),
            (usize::from(whole), !whole)
        );
        let (before, n) = (Arc::clone(&s.doc), s.history.position());
        run_here(&mut s, &format!("var d = fl.getDocumentDOM();\n{js}"));
        assert_eq!(s.history.position() - n, steps, "{js}");
        assert!(!floating(&s));
        assert_eq!(
            s.parts.len(),
            usize::from(!js.contains("selectNone")),
            "{js}"
        );
        let after = Arc::clone(&s.doc);
        for _ in 0..steps {
            s.undo();
            assert!(!floating(&s));
        }
        assert_eq!(
            format!("{:?}", s.doc.dom.timelines),
            format!("{:?}", before.dom.timelines)
        );
        for _ in 0..steps {
            s.redo();
            assert!(!floating(&s));
        }
        assert_eq!(
            format!("{:?}", s.doc.dom.timelines),
            format!("{:?}", after.dom.timelines)
        );
    }
}
