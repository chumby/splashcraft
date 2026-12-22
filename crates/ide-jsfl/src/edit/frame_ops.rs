//! The Timeline's frames: keyframes, tweens, scripts and sounds on them, Copy and Paste Frames and Motion.

use super::*;

/// Runs `call` if it is one of these (`None`: it isn't).
pub(super) fn op(
    doc: &mut Document,
    st: &mut DocState,
    call: &Call,
    env: &mut Env,
) -> Result<Option<Value>, String> {
    let op = call.op;
    let a = &call.args;
    let tl = call.timeline.clone();
    let count = call.layers;
    let cur = call.layer;
    let frame_op = |doc: &mut Document, op: Op| -> Result<(), String> {
        let c = frames::apply(doc, &tl, &[cur], &op, now()).map_err(err)?;
        apply(doc, &c)
    };
    match op {
        // Timeline: frames.
        "insertFrames" => {
            // Legacy 5.5 leaves nothing selected (mp_long).
            st.selection.clear();
            st.path_selected = None;
            let n = a.u32_or(0, 1);
            let which: Vec<usize> = if a.bool_or(1, true) {
                (0..count).collect()
            } else {
                vec![cur]
            };
            let at = a.u32_or(2, st.frame);
            let c =
                frames::apply(doc, &tl, &which, &Op::InsertFrames { n, at }, now()).map_err(err)?;
            apply(doc, &c)?;
        }
        "insertKeyframe" => frame_op(doc, Op::InsertKeyframe(a.u32_or(0, st.frame)))?,
        "insertBlankKeyframe" => frame_op(doc, Op::InsertBlankKeyframe(a.u32_or(0, st.frame)))?,
        "removeFrames"
        | "clearKeyframes"
        | "clearFrames"
        | "convertToKeyframes"
        | "convertToBlankKeyframes"
        | "reverseFrames"
        | "createMotionTween" => {
            let (f, t) = a.range(0, st.frame);
            frame_op(
                doc,
                match op {
                    "removeFrames" => Op::RemoveFrames(f, t),
                    "clearKeyframes" => Op::ClearKeyframes(f, t),
                    "clearFrames" => Op::ClearFrames(f, t),
                    "convertToKeyframes" => Op::ConvertToKeyframes(f, t),
                    "convertToBlankKeyframes" => Op::ConvertToBlankKeyframes(f, t),
                    "reverseFrames" => Op::Reverse(f, t),
                    _ => Op::Tween(f, t, Tween::Classic),
                },
            )?;
        }
        "setFrameProperty" => {
            // A fifth argument: that layer's frame (`frame.name = …`), not the current one.
            let cur = if a.get(4).is_some_and(Value::is_number) {
                a.usize_or(4, cur)
            } else {
                cur
            };
            let prop = a.str(0).unwrap_or_default();
            let v = a.get(1).cloned().unwrap_or(Value::Null);
            let (from, to) = a.range(2, st.frame);
            let key = layer_list(doc, &tl)
                .get(cur)
                .and_then(|l| {
                    l.frames
                        .iter()
                        .flat_map(List::iter)
                        .find(|f| {
                            let i = f.index.unwrap_or(0);
                            i <= from && from < i + f.duration()
                        })
                        .cloned()
                })
                .ok_or("no frame there")?;
            // Those with a call of their own.
            let other = match prop.as_str() {
                "actionScript" => Some(json!({
                    "op": "setFrameScript",
                    "args": [from, v.as_str().map_or_else(|| v.to_string(), str::to_owned), cur],
                })),
                "soundName" | "soundSync" | "soundEffect" | "soundLoop" | "soundLoopMode" => {
                    Some(json!({ "op": "setFrameSound", "args": [from, cur, prop, v] }))
                }
                "soundLibraryItem" => Some(json!({
                    "op": "setFrameSound",
                    "args": [from, cur, "soundName", v["name"].as_str().unwrap_or("")],
                })),
                "hasCustomEase" | "useSingleEaseCurve" => Some(json!({
                    "op": "frameSetCustomEaseFlag",
                    "args": [cur, key.index.unwrap_or(0), prop, v],
                })),
                _ => None,
            };
            if let Some(req) = other {
                return edit_op(doc, st, &req, env).map(|_| Some(Value::Null));
            }
            // A motion tween keeps its ease and orientation in its motion XML.
            if matches!(prop.as_str(), "tweenEasing" | "motionTweenOrientToPath")
                && key.motion_object.is_some()
            {
                let k = layer_list(doc, &tl)
                    .get(cur)
                    .and_then(|l| {
                        l.frames
                            .iter()
                            .flat_map(List::iter)
                            .position(|f| f.index == key.index)
                    })
                    .ok_or("no frame there")?;
                let fp = ide_command::FramePath {
                    timeline: tl.clone(),
                    layer: cur,
                    keyframe: k,
                    group: Vec::new(),
                };
                let c = if prop == "tweenEasing" {
                    ide_command::motion::set_easing(doc, &fp, v.as_f64().unwrap_or(0.0))
                } else {
                    ide_command::motion::set_orient(doc, &fp, v.as_bool().unwrap_or(false))
                }
                .map_err(err)?;
                apply(doc, &c)?;
                return Ok(Some(Value::Null));
            }
            let s = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let on = v.as_bool().unwrap_or(false);
            let props = |p: TweenProps| Op::Props(from, p);
            let op = match prop.as_str() {
                "tweenEasing" => props(TweenProps {
                    ease: Some(v.as_f64().unwrap_or(0.0) as i32),
                    ..Default::default()
                }),
                "motionTweenRotate" => props(TweenProps {
                    rotate: Some((s, key.motion_tween_rotate_times.unwrap_or(1))),
                    ..Default::default()
                }),
                "motionTweenRotateTimes" => props(TweenProps {
                    rotate: Some((
                        key.motion_tween_rotate.clone().unwrap_or("auto".into()),
                        v.as_f64().unwrap_or(0.0).max(0.0) as u32,
                    )),
                    ..Default::default()
                }),
                "motionTweenScale" => props(TweenProps {
                    scale: Some(on),
                    ..Default::default()
                }),
                "motionTweenSync" => props(TweenProps {
                    sync: Some(on),
                    ..Default::default()
                }),
                "motionTweenSnap" => props(TweenProps {
                    snap: Some(on),
                    ..Default::default()
                }),
                "motionTweenOrientToPath" => props(TweenProps {
                    orient: Some(on),
                    ..Default::default()
                }),
                "shapeTweenBlend" => props(TweenProps {
                    blend: Some(s),
                    ..Default::default()
                }),
                "tweenType" => Op::Tween(
                    from,
                    to,
                    match s.as_str() {
                        "shape" => Tween::Shape,
                        "motion" => Tween::Classic,
                        _ => Tween::None,
                    },
                ),
                "name" => Op::Label(from, (!s.is_empty()).then_some((s, LabelType::Name))),
                "labelType" => {
                    let t = match s.as_str() {
                        "comment" => LabelType::Comment,
                        "anchor" => LabelType::Anchor,
                        _ => LabelType::Name,
                    };
                    Op::Label(from, Some((key.name.clone().unwrap_or_default(), t)))
                }
                p => return Err(format!("setFrameProperty: unsupported property {p}")),
            };
            let classic = matches!(op, Op::Tween(_, _, Tween::Classic));
            let c = frames::apply(doc, &tl, &[cur], &op, now()).map_err(err)?;
            apply(doc, &c)?;
            // `frame.tweenType = "motion"` makes a classic tween without Snap (keyMode 17921,
            // pa_frame_tween); the method and Create Classic Tween snap.
            if classic && a.get(4).is_some_and(Value::is_number) {
                let unsnap = Op::Props(
                    from,
                    TweenProps {
                        snap: Some(false),
                        ..Default::default()
                    },
                );
                let c = frames::apply(doc, &tl, &[cur], &unsnap, now()).map_err(err)?;
                apply(doc, &c)?;
            }
        }
        "setFrameScript" => {
            let f = a.u32_or(0, st.frame);
            let layer = a.usize_or(2, cur);
            // Stored as given, line ends too.
            let text = a.str(1).unwrap_or_default();
            let c = frames::apply(
                doc,
                &tl,
                &[layer],
                &Op::Script(f, (!text.is_empty()).then_some(text)),
                now(),
            )
            .map_err(err)?;
            apply(doc, &c)?;
        }
        // frame.soundName, soundLibraryItem, soundSync, soundEffect, soundLoop,
        // soundLoopMode: `[frame, layer, property, value]`.
        "setFrameSound" => {
            use ide_command::sound::{self as snd, Effect, FrameSound, Sync};
            let f = a.u32_or(0, st.frame);
            let layer = a.usize_or(1, cur);
            let prop = a.str(2).unwrap_or_default();
            let v = a.get(3).cloned().unwrap_or(Value::Null);
            let text = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let fp = keyframe_at(doc, &tl, layer, f).ok_or("no frame there")?;
            let key = layer_list(doc, &tl)
                .into_iter()
                .nth(layer)
                .and_then(|l| {
                    l.frames
                        .iter()
                        .flat_map(List::iter)
                        .nth(fp.keyframe)
                        .cloned()
                })
                .ok_or("no frame there")?;
            let len44 = |name: &str| {
                doc.dom
                    .media
                    .iter()
                    .flat_map(List::iter)
                    .find(|m| m.kind == "DOMSoundItem" && m.name.as_deref() == Some(name))
                    .map_or(0, snd::length44)
            };
            let mut s = FrameSound::of(&key);
            if prop == "soundName" {
                s = (!text.is_empty()).then(|| {
                    let mut x = s.clone().unwrap_or_else(|| FrameSound::new(&text));
                    x.name = text.clone();
                    if x.effect != Effect::Custom {
                        x.envelope = x.effect.envelope(len44(&text));
                    }
                    x
                });
            } else if let Some(x) = s.as_mut() {
                match prop.as_str() {
                    "soundSync" => x.sync = Sync::of_attr(Some(&text)),
                    "soundEffect" => {
                        x.effect = Effect::of_attr(Some(&text));
                        x.envelope = x.effect.envelope(len44(&x.name));
                    }
                    "soundLoop" => x.repeat = v.as_f64().unwrap_or(1.0).max(0.0) as u32,
                    "soundLoopMode" => x.looping = text == "loop",
                    p => return Err(format!("frame.{p} can't be set")),
                }
            }
            let c = frames::apply(doc, &tl, &[layer], &Op::Sound(f, s), now()).map_err(err)?;
            apply(doc, &c)?;
        }
        // presetPanel.addNewItem: the selected instance's motion tween as a preset named
        // `name` (its <AnimationCore>, the names set to it), or null without one.
        "presetMotion" => {
            let name = a.str(0).unwrap_or_default();
            let Some(core) = st
                .selection
                .first()
                .and_then(|p| ide_command::frame_ref_pub(doc, &frame_of(p)))
                .and_then(|f| f.motion_object.clone())
                .and_then(|m| {
                    if m.name == "AnimationCore" {
                        Some(m)
                    } else {
                        m.elements().find(|e| e.name == "AnimationCore").cloned()
                    }
                })
            else {
                return Ok(Some(Value::Null));
            };
            fn rename(e: &mut ide_xfl::xml::Element, name: &str) {
                for c in e.children.iter_mut() {
                    if let ide_xfl::xml::Node::Element(x) = c {
                        if x.name == "name" {
                            match x.attrs.iter_mut().find(|(k, _)| k == "value") {
                                Some((_, v)) => *v = name.to_owned(),
                                None => x.attrs.push(("value".into(), name.to_owned())),
                            }
                        } else {
                            rename(x, name);
                        }
                    }
                }
            }
            let mut core = core;
            rename(&mut core, &name);
            let bytes = ide_xfl::xml::XmlDoc::new(core).to_bytes();
            return Ok(Some(json!(String::from_utf8_lossy(&bytes))));
        }
        // fl.presetPanel.applyPreset: the preset's XML on the selected instance's keyframe.
        "applyPreset" => {
            let xml = a.str(0).unwrap_or_default();
            let Some(p) = st.selection.first().cloned() else {
                return Ok(Some(Value::Bool(false)));
            };
            let preset = ide_xfl::xml::parse(xml.as_bytes()).map_err(|e| e.to_string())?;
            let c = ide_command::motion::apply_preset(doc, &tl, p.layer, st.frame, &preset)
                .map_err(err)?;
            apply(doc, &c)?;
            playhead_to(doc, st)?;
            return Ok(Some(Value::Bool(true)));
        }
        "copyMotion" => {
            let (l, f, t) =
                st.frame_selection
                    .first()
                    .copied()
                    .unwrap_or((cur, st.frame, st.frame + 1));
            match ide_command::motion::copy(doc, &tl, l, f) {
                Some(m) => {
                    st.motion_clip = Some(m);
                    st.classic_clip = None;
                }
                // A classic tween (ide_command::classic_motion).
                None => {
                    let layer = layer_list(doc, &tl)
                        .into_iter()
                        .nth(l)
                        .ok_or("copyMotion: no layer")?;
                    st.classic_clip = Some(ide_command::classic_motion::copy(&layer, f, t)?);
                    st.motion_clip = None;
                }
            }
        }
        "pasteMotion" if st.classic_clip.is_some() => {
            use ide_command::classic_motion as cm;
            let clip = st.classic_clip.clone().unwrap_or_default();
            let (l0, f, t) =
                st.frame_selection
                    .first()
                    .copied()
                    .unwrap_or((cur, st.frame, st.frame + 1));
            let which: Vec<usize> = {
                let mut v: Vec<usize> = st.frame_selection.iter().map(|x| x.0).collect();
                if v.is_empty() {
                    v.push(l0);
                }
                v.sort_unstable();
                v.dedup();
                v
            };
            // Paste Motion Special (a SplashCraft extension, jsfl-gaps A8): an object of
            // the properties to paste, as the dialog's boxes; without one, everything.
            let flags = match a.get(0) {
                Some(o) if o.is_object() => {
                    let d = cm::Flags::default();
                    let b = |k: &str, v: bool| o.get(k).and_then(Value::as_bool).unwrap_or(v);
                    cm::Flags {
                        x: b("x", d.x),
                        y: b("y", d.y),
                        scale_x: b("scaleX", d.scale_x),
                        scale_y: b("scaleY", d.scale_y),
                        rotation: b("rotation", d.rotation),
                        color: b("color", d.color),
                        filters: b("filters", d.filters),
                        blend: b("blend", d.blend),
                        override_scale: b("overrideScale", d.override_scale),
                        override_rotation: b("overrideRotation", d.override_rotation),
                    }
                }
                _ => cm::Flags::ALL,
            };
            let ls = layer_list(doc, &tl);
            let clips = which
                .iter()
                .map(|&l| {
                    let target = ls.get(l).and_then(|x| cm::target(x, f));
                    cm::paste_clip(&clip, target.as_ref(), flags)
                })
                .collect();
            let c = frames::apply(
                doc,
                &tl,
                &which,
                &Op::Paste {
                    clips,
                    at: f,
                    to: Some(t.max(f + 1)),
                },
                now(),
            )
            .map_err(err)?;
            apply(doc, &c)?;
        }
        "pasteMotion" => {
            let m = st
                .motion_clip
                .clone()
                .ok_or("pasteMotion: no motion copied")?;
            let targets: Vec<(usize, u32)> = if st.frame_selection.is_empty() {
                vec![(cur, st.frame)]
            } else {
                st.frame_selection.iter().map(|&(l, f, _)| (l, f)).collect()
            };
            for (l, f) in targets {
                let c = ide_command::motion::paste(doc, &tl, l, f, &m).map_err(err)?;
                apply(doc, &c)?;
            }
        }
        "copyFrames" | "cutFrames" => {
            let ranges: Vec<(usize, u32, u32)> = if a.get(0).is_some() {
                let (f, t) = a.range(0, st.frame);
                vec![(cur, f, t)]
            } else {
                st.frame_selection.clone()
            };
            st.clip = frames::copy_layers(doc, &tl, &ranges);
            st.clip_doc = Some(std::sync::Arc::new(doc.clone()));
            if op == "cutFrames" {
                for &(l, f, t) in &ranges {
                    let c = frames::apply(doc, &tl, &[l], &Op::ClearFrames(f, t), now())
                        .map_err(err)?;
                    apply(doc, &c)?;
                }
            }
        }
        "pasteFrames" => {
            let frames = st.clip.iter().flat_map(|c| c.frames.iter());
            bring_clip(doc, st.clip_doc.as_ref(), frames)?;
            if a.get(0).is_some() {
                let at = a.u32_or(0, st.frame);
                let op = Op::Paste {
                    clips: st.clip.iter().map(|c| c.frames.clone()).collect(),
                    at,
                    to: a.get(1).map(|_| a.u32_or(1, at + 1)),
                };
                let c = frames::apply(doc, &tl, &[cur], &op, now()).map_err(err)?;
                apply(doc, &c)?;
            } else {
                // Onto the selected frames.
                let Some(&(_, f, t)) = st.frame_selection.first() else {
                    return Err("pasteFrames: no frames selected".into());
                };
                let mut which: Vec<usize> = st
                    .frame_selection
                    .iter()
                    .filter(|r| (r.1, r.2) == (f, t))
                    .map(|r| r.0)
                    .collect();
                which.sort_unstable();
                which.dedup();
                if !st.clip.is_empty() {
                    let (c, now_current) =
                        frames::paste_layers(doc, &tl, &which, (f, t), &st.clip, now())
                            .map_err(err)?;
                    apply(doc, &c)?;
                    st.layer = now_current;
                }
            }
        }
        "setSelectedFrames" => {
            // (startFrame, endFrame [, replace]) on the current layer, or a selection list
            // [layer, from, to, ...] [, replace].
            let replace;
            let mut ranges = Vec::new();
            if let Some(list) = a.get(0).and_then(Value::as_array) {
                for c in list.chunks(3) {
                    if let [l, f, t] = c {
                        ranges.push((
                            l.as_f64().unwrap_or(0.0) as usize,
                            f.as_f64().unwrap_or(0.0) as u32,
                            t.as_f64().unwrap_or(0.0) as u32,
                        ));
                    }
                }
                replace = a.bool_or(1, true);
            } else {
                let (f, t) = a.range(0, st.frame);
                ranges.push((cur, f, t));
                replace = a.bool_or(2, true);
            }
            // A range touching a motion tween takes in its whole span, as legacy 5.5 selects
            // (setSelectedFrames(14, 15) on frames 0–29 of a tween reads back as [0, 0, 30]).
            for (l, f, t) in ranges.iter_mut() {
                let spans: Vec<(u32, u32)> = doc
                    .timeline(&st.timeline)
                    .and_then(|tl| tl.layers.as_ref()?.iter().nth(*l))
                    .and_then(|layer| layer.frames.as_ref())
                    .map(|fr| {
                        fr.iter()
                            .filter(|k| k.motion_object.is_some())
                            .map(|k| (k.index.unwrap_or(0), k.index.unwrap_or(0) + k.duration()))
                            .collect()
                    })
                    .unwrap_or_default();
                for (s0, s1) in spans {
                    if s0 < (*t).max(*f + 1) && *f < s1 {
                        *f = (*f).min(s0);
                        *t = (*t).max(s1);
                    }
                }
            }
            if replace {
                st.frame_selection = ranges;
            } else {
                st.frame_selection.extend(ranges);
            }
        }
        "setCurrentFrame" => st.frame = a.u32_or(0, 0),
        "selectAllFrames" => {
            st.frame_selection = layer_list(doc, &tl)
                .iter()
                .enumerate()
                .map(|(l, layer)| (l, 0, ide_command::frames::end(layer)))
                .filter(|r| r.2 > 0)
                .collect();
        }
        // Frame methods on motion tweens and custom eases: [layer, startFrame, …] (the frame
        // object's own keyframe). Where legacy 5.5 stops the script (hasMotionPath,
        // getMotionObjectXML or selectMotionPath on a frame without a tween or path, setCustomEase
        // with an unknown property) this throws.
        "frameIsMotionObject"
        | "frameIs3DMotionObject"
        | "frameHasMotionPath"
        | "frameGetMotionObjectXML"
        | "frameSetMotionObjectXML"
        | "frameSetMotionObjectDuration"
        | "frameSelectMotionPath"
        | "frameConvertMotionObjectTo3D"
        | "frameConvertMotionObjectTo2D"
        | "frameGetCustomEase"
        | "frameSetCustomEase"
        | "frameSetCustomEaseFlag" => {
            let layer = a.u32_or(0, cur as u32) as usize;
            let start = a.u32_or(1, st.frame);
            let fp = keyframe_at(doc, &tl, layer, start).ok_or("no frame there")?;
            let f = ide_command::frame_ref_pub(doc, &fp)
                .cloned()
                .ok_or("no frame there")?;
            let motion = f.motion_object.is_some();
            let name = op.trim_start_matches("frame");
            let not_motion = || format!("{name}: not a motion tween");
            match op {
                "frameIsMotionObject" => return Ok(Some(json!(motion))),
                "frameIs3DMotionObject" => return Ok(Some(json!(ide_command::motion::is_3d(&f)))),
                "frameHasMotionPath" => {
                    if !motion {
                        return Err(not_motion());
                    }
                    return Ok(Some(json!(ide_command::motion::has_path(doc, &fp))));
                }
                "frameGetMotionObjectXML" => {
                    let xml = f.motion_object.as_ref().ok_or_else(not_motion)?;
                    let core = if xml.name == "AnimationCore" {
                        Some(xml)
                    } else {
                        xml.child("AnimationCore")
                    }
                    .ok_or_else(not_motion)?;
                    let s = String::from_utf8_lossy(
                        &ide_xfl::xml::XmlDoc::new(core.clone()).to_bytes(),
                    )
                    .into_owned();
                    return Ok(Some(json!(s)));
                }
                "frameSetMotionObjectXML" => {
                    if !motion {
                        return Err(not_motion());
                    }
                    let s = a.str(2).unwrap_or_default();
                    let core = ide_xfl::xml::parse(s.trim().as_bytes())
                        .map_err(|e| format!("setMotionObjectXML: {e}"))?;
                    let core = if core.name == "motionObjectXML" {
                        core.child("AnimationCore")
                            .cloned()
                            .ok_or("setMotionObjectXML: no AnimationCore")?
                    } else {
                        core
                    };
                    let c = ide_command::motion::set_xml(
                        doc,
                        &tl,
                        layer,
                        start,
                        &core,
                        a.bool_or(3, false),
                    )
                    .map_err(err)?;
                    apply(doc, &c)?;
                }
                "frameSetMotionObjectDuration" => {
                    if !motion {
                        return Err(not_motion());
                    }
                    let n = a.u32_or(2, f.duration());
                    let c = ide_command::motion::set_duration(doc, &fp, n, a.bool_or(3, false))
                        .map_err(err)?;
                    apply(doc, &c)?;
                }
                "frameSelectMotionPath" => {
                    if !motion || !ide_command::motion::has_path(doc, &fp) {
                        return Err(format!("{name}: no motion path"));
                    }
                    // The path is selected with the selected instance (what a move then moves);
                    // `doc.selection` doesn't change (legacy 5.5 lists no path in it).
                    st.path_selected = (a.bool_or(2, false) && !st.selection.is_empty())
                        .then(|| (st.selection.clone(), st.frame));
                }
                "frameConvertMotionObjectTo3D" | "frameConvertMotionObjectTo2D" => {
                    if !motion {
                        return Err(not_motion());
                    }
                    let c = if op.ends_with("3D") {
                        ide_command::motion::to_3d(doc, &fp)
                    } else {
                        ide_command::motion::to_2d(doc, &fp)
                    }
                    .map_err(err)?;
                    apply(doc, &c)?;
                    // To 2D: the 3D centre goes too (legacy 5.5 kept centerPoint3DX/Y: jsfl-gaps
                    // B24).
                    if op.ends_with("2D") {
                        ext::drop_3d_centre(doc, &fp)?;
                    }
                }
                "frameGetCustomEase" => {
                    let target = a.str(2).unwrap_or_else(|| "all".into());
                    let pts: Vec<Value> = ide_command::custom_ease::get(&f, &target)
                        .into_iter()
                        .map(|(x, y)| json!({ "x": x, "y": y }))
                        .collect();
                    return Ok(Some(Value::Array(pts)));
                }
                "frameSetCustomEase" => {
                    // Classic tweens' (a motion tween eases through its motion XML), a cubic Bézier
                    // of 4, 7, 10… points: said, where legacy 5.5 did nothing (jsfl-gaps B23).
                    if motion {
                        return Err("setCustomEase: a classic tween's; a motion tween's eases are in its motion XML (setMotionObjectXML)".into());
                    }
                    let n = a.get(3).and_then(Value::as_array).map_or(0, Vec::len);
                    if n < 4 || !(n - 1).is_multiple_of(3) {
                        return Err(format!(
                            "setCustomEase: a curve of 4, 7, 10… points, not {n}"
                        ));
                    }
                    let target = a.str(2).unwrap_or_default();
                    if !ide_command::custom_ease::TARGETS.contains(&target.as_str()) {
                        return Err(format!("setCustomEase: unknown property {target}"));
                    }
                    let pts: Vec<(f64, f64)> = a
                        .get(3)
                        .and_then(Value::as_array)
                        .map(|v| {
                            v.iter()
                                .map(|p| {
                                    (
                                        p["x"].as_f64().unwrap_or(0.0),
                                        p["y"].as_f64().unwrap_or(0.0),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let c = ide_command::custom_ease::set(doc, &fp, &target, &pts).map_err(err)?;
                    apply(doc, &c)?;
                }
                _ => {
                    // ["hasCustomEase" | "useSingleEaseCurve", value]
                    let on = a.bool_or(3, false);
                    let (has, single) = match a.str(2).as_deref() {
                        Some("hasCustomEase") => (Some(on), None),
                        _ => (None, Some(on)),
                    };
                    let c =
                        ide_command::custom_ease::set_flags(doc, &fp, has, single).map_err(err)?;
                    apply(doc, &c)?;
                }
            }
        }
        // Every span the frames given, or else the selected ones, touch becomes a tween, whole.
        // Without either, the playhead's.
        "createMotionObject" => {
            let ranges = if a.get(0).is_some() {
                let f = a.u32_or(0, st.frame);
                vec![(cur, f, a.u32_or(1, f))]
            } else if st.frame_selection.is_empty() {
                vec![(cur, st.frame, st.frame + 1)]
            } else {
                st.frame_selection.clone()
            };
            let (mut made, mut failed) = (0, None);
            for (l, f, t) in ranges {
                for start in ide_command::motion::spans_in(doc, &tl, l, f, t) {
                    if ide_command::motion::span_at(doc, &tl, l, start).is_some() {
                        continue;
                    }
                    match ide_command::motion::create_span(doc, &tl, l, start) {
                        Ok(c) => {
                            apply(doc, &c)?;
                            made += 1;
                        }
                        Err(e) => failed = Some(e),
                    }
                }
            }
            if made == 0
                && let Some(e) = failed
            {
                return Err(err(e));
            }
        }
        "removeMotionObject" => {
            let c = ide_command::motion::remove(doc, &tl, cur, a.u32_or(0, st.frame));
            apply(doc, &c.map_err(err)?)?;
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}
