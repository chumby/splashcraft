//! Timeline frame and layer editing against legacy 5.5. Each scenario in `data/frames.txt` was
//! drawn by legacy 5.5 through JSFL; tm_drag* are frames dragged in legacy 5.5's
//! Timeline over VNC, saved just before its timeline operations (`pre`) and after them (`post`);
//! `ops` lists the operations. We apply them to `pre` and compare every layer (its settings and
//! attribute order) and keyframe (span, tween settings, label, and each element's kind, symbol and
//! matrix) and the library's symbols with legacy 5.5's.

use ide_command::frames::{LabelType, Op, Tween, TweenProps};
use ide_command::layers::{Kind, Prop};
use ide_model::{Document, List, TimelineRef};
use serde_json::Value;

mod common;
use common::frames::{cases, layers, load, summary};

fn run(doc: &Document, ops: &[Value]) -> Document {
    let tl = TimelineRef::Scene(0);
    let mut doc = doc.clone();
    let mut cur = layers(&doc)
        .iter()
        .position(|l| l.current == Some(true))
        .unwrap_or(0);
    let (mut frame, mut sel) = (0u32, Vec::new());
    let mut clip = Vec::new();
    for op in ops {
        let a = op.as_array().unwrap();
        let n = |i: usize| a[i].as_u64().unwrap() as u32;
        let count = layers(&doc).len();
        let frame_op = match a[0].as_str().unwrap() {
            "insframes" => {
                let all = a[2].as_bool().unwrap();
                let which: Vec<usize> = if all { (0..count).collect() } else { vec![cur] };
                let c = ide_command::frames::apply(
                    &doc,
                    &tl,
                    &which,
                    &Op::InsertFrames { n: n(1), at: n(3) },
                    0,
                )
                .unwrap();
                ide_command::apply(&mut doc, &c).unwrap();
                continue;
            }
            "key" => Op::InsertKeyframe(n(1)),
            "blank" => Op::InsertBlankKeyframe(n(1)),
            "rmframes" => Op::RemoveFrames(n(1), n(2)),
            "clearkey" => Op::ClearKeyframes(n(1), n(2)),
            "clearframes" => Op::ClearFrames(n(1), n(2)),
            "tokey" => Op::ConvertToKeyframes(n(1), n(2)),
            "toblank" => Op::ConvertToBlankKeyframes(n(1), n(2)),
            "reverse" => Op::Reverse(n(1), n(2)),
            "mtween" => Op::Tween(n(1), n(2), Tween::Classic),
            "fprop" => {
                let (from, to) = (n(3), n(4));
                let v = a[2]
                    .as_str()
                    .map_or_else(|| a[2].to_string(), str::to_owned);
                let l = &layers(&doc)[cur];
                let key = l
                    .frames
                    .iter()
                    .flat_map(List::iter)
                    .find(|f| {
                        let i = f.index.unwrap_or(0);
                        i <= from && from < i + f.duration()
                    })
                    .unwrap()
                    .clone();
                let props = |p: TweenProps| Op::Props(from, p);
                let on = || a[2].as_bool().unwrap();
                match a[1].as_str().unwrap() {
                    "tweenEasing" => props(TweenProps {
                        ease: Some(a[2].as_i64().unwrap() as i32),
                        ..Default::default()
                    }),
                    "motionTweenRotate" => props(TweenProps {
                        rotate: Some((v, key.motion_tween_rotate_times.unwrap_or(1))),
                        ..Default::default()
                    }),
                    "motionTweenRotateTimes" => props(TweenProps {
                        rotate: Some((
                            key.motion_tween_rotate.clone().unwrap_or("auto".into()),
                            n(2),
                        )),
                        ..Default::default()
                    }),
                    "motionTweenScale" => props(TweenProps {
                        scale: Some(on()),
                        ..Default::default()
                    }),
                    "motionTweenSync" => props(TweenProps {
                        sync: Some(on()),
                        ..Default::default()
                    }),
                    "motionTweenSnap" => props(TweenProps {
                        snap: Some(on()),
                        ..Default::default()
                    }),
                    "motionTweenOrientToPath" => props(TweenProps {
                        orient: Some(on()),
                        ..Default::default()
                    }),
                    "shapeTweenBlend" => props(TweenProps {
                        blend: Some(v),
                        ..Default::default()
                    }),
                    "tweenType" => Op::Tween(
                        from,
                        to,
                        match v.as_str() {
                            "shape" => Tween::Shape,
                            "motion" => Tween::Classic,
                            _ => Tween::None,
                        },
                    ),
                    "name" => Op::Label(from, Some((v, LabelType::Name))),
                    "labelType" => {
                        let f = &key;
                        let t = match v.as_str() {
                            "comment" => LabelType::Comment,
                            "anchor" => LabelType::Anchor,
                            _ => LabelType::Name,
                        };
                        Op::Label(from, Some((f.name.clone().unwrap_or_default(), t)))
                    }
                    p => panic!("frame property {p}"),
                }
            }
            "copyframes" | "cutframes" => {
                clip = ide_command::frames::copy(&layers(&doc)[cur], n(1), n(2));
                if a[0] == "copyframes" {
                    continue;
                }
                Op::ClearFrames(n(1), n(2))
            }
            "pasteframes" => Op::Paste {
                clips: vec![clip.clone()],
                at: n(1),
                to: (a.len() > 2).then(|| n(2)),
            },
            "script" => {
                let t = a[2].as_str().unwrap();
                Op::Script(n(1), (!t.is_empty()).then(|| t.to_owned()))
            }
            "movesel" => {
                let i = |k: usize| a[k].as_i64().unwrap();
                let (c, placed) = ide_command::frames::move_frames(
                    &doc,
                    &tl,
                    (i(1) as usize, i(2) as usize),
                    (i(3) as u32, i(4) as u32),
                    i(5) as isize,
                    i(6),
                )
                .unwrap();
                let l0 = placed.layers.0;
                ide_command::apply(&mut doc, &c).unwrap();
                // The frames stay selected, so their layer becomes the current one.
                let mut l = doc.timeline(&tl).unwrap().layers.clone().unwrap();
                for (k, x) in l.iter_mut().enumerate() {
                    x.current = (k == l0).then_some(true);
                    x.is_selected = (k == l0).then_some(true);
                }
                ide_command::apply(
                    &mut doc,
                    &ide_command::Command::SetLayers {
                        timeline: tl.clone(),
                        layers: Some(l),
                    },
                )
                .unwrap();
                cur = l0;
                continue;
            }
            "goto" => {
                frame = n(1);
                continue;
            }
            "select" => {
                sel = (1..a.len()).map(|i| n(i) as usize).collect();
                continue;
            }
            "move" => {
                let l = &layers(&doc)[cur];
                let k = l
                    .frames
                    .iter()
                    .flat_map(List::iter)
                    .position(|f| {
                        let i = f.index.unwrap_or(0);
                        i <= frame && frame < i + f.duration()
                    })
                    .unwrap();
                for &e in &sel {
                    let c = ide_command::Command::Translate {
                        path: ide_command::ElementPath {
                            timeline: tl.clone(),
                            layer: cur,
                            keyframe: k,
                            element: vec![e],
                        },
                        dx: a[1].as_f64().unwrap(),
                        dy: a[2].as_f64().unwrap(),
                    };
                    ide_command::apply(&mut doc, &c).unwrap();
                }
                continue;
            }
            "curlayer" => {
                cur = n(1) as usize;
                // As setSelectedLayers does: the layer becomes current.
                let mut l = doc.timeline(&tl).unwrap().layers.clone().unwrap();
                for (k, x) in l.iter_mut().enumerate() {
                    x.current = (k == cur).then_some(true);
                    x.is_selected = (k == cur).then_some(true);
                }
                ide_command::apply(
                    &mut doc,
                    &ide_command::Command::SetLayers {
                        timeline: tl.clone(),
                        layers: Some(l),
                    },
                )
                .unwrap();
                continue;
            }
            "newlayer" => {
                let kind = match a[2].as_str().unwrap() {
                    "folder" => Kind::Folder,
                    "guide" => Kind::Guide,
                    "mask" => Kind::Mask,
                    _ => Kind::Normal,
                };
                let (c, at) = ide_command::layers::new_layer(
                    &doc,
                    &tl,
                    cur,
                    a[1].as_str(),
                    kind,
                    a[3].as_bool().unwrap(),
                )
                .unwrap();
                ide_command::apply(&mut doc, &c).unwrap();
                cur = at;
                continue;
            }
            "dellayer" => {
                let c = ide_command::layers::delete_layer(&doc, &tl, n(1) as usize).unwrap();
                ide_command::apply(&mut doc, &c).unwrap();
                cur = layers(&doc)
                    .iter()
                    .position(|l| l.current == Some(true))
                    .unwrap_or(0);
                continue;
            }
            "duplayer" => {
                let (c, at) =
                    ide_command::layers::duplicate_layer(&doc, &tl, n(1) as usize).unwrap();
                ide_command::apply(&mut doc, &c).unwrap();
                cur = at;
                continue;
            }
            "reorder" => {
                let (c, at) = ide_command::layers::reorder_layer(
                    &doc,
                    &tl,
                    n(1) as usize,
                    n(2) as usize,
                    a[3].as_bool().unwrap(),
                )
                .unwrap();
                ide_command::apply(&mut doc, &c).unwrap();
                if cur == n(1) as usize {
                    cur = at;
                }
                continue;
            }
            "lprop" => {
                let which: Vec<usize> = match a[3].as_str().unwrap() {
                    "all" => (0..count).collect(),
                    "others" => (0..count).filter(|&k| k != cur).collect(),
                    _ => vec![cur],
                };
                let prop = match a[1].as_str().unwrap() {
                    "visible" => Prop::Visible(a[2].as_bool().unwrap()),
                    "locked" => Prop::Locked(a[2].as_bool().unwrap()),
                    "outline" => Prop::Outline(a[2].as_bool().unwrap()),
                    "name" => Prop::Name(a[2].as_str().unwrap().to_owned()),
                    "layerType" => Prop::Type(a[2].as_str().unwrap().to_owned()),
                    p => panic!("layer property {p}"),
                };
                let c = ide_command::layers::set_layer(&doc, &tl, &which, &prop).unwrap();
                ide_command::apply(&mut doc, &c).unwrap();
                continue;
            }
            o => panic!("op {o}"),
        };
        let c = ide_command::frames::apply(&doc, &tl, &[cur], &frame_op, 0).unwrap();
        ide_command::apply(&mut doc, &c).unwrap();
    }
    doc
}

#[test]
fn frames_as_legacy() {
    let cases = cases();
    assert_eq!(cases.len(), 100);
    let mut bad = Vec::new();
    for (name, case) in &cases {
        let ours = run(&load(&case.pre), &case.ops);
        let (got, want) = (summary(&ours), summary(&load(&case.post)));
        if got != want {
            bad.push(format!(
                "{name}: {:?}\n--- ours\n{got}--- legacy
{want}",
                case.ops
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} differ:\n{}",
        bad.len(),
        cases.len(),
        bad.join("\n")
    );
}

/// A frame script is written as legacy 5.5 writes it: one CDATA section, split around `]]>`, line
/// breaks (CR too) as they are.
#[test]
fn scripts_written_as_legacy() {
    let cases = cases();
    for name in ["ta_cdata", "ta_lines", "ta_unicode"] {
        let case = &cases[name];
        let doc = run(&load(&case.pre), &case.ops);
        let ours = doc.save();
        let ours = String::from_utf8_lossy(ours.get("DOMDocument.xml").unwrap()).into_owned();
        let want = &case.post["DOMDocument.xml"];
        let cut = |x: &str| {
            let a = x.find("<Actionscript>").unwrap();
            let b = x.find("</Actionscript>").unwrap();
            x[a..b].to_owned()
        };
        assert_eq!(cut(&ours), cut(want), "{name}");
    }
}
