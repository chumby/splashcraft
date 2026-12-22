//! Selecting, and the clipboard.

use super::*;

/// Runs `call` if it is one of these (`None`: it isn't).
pub(super) fn op(
    doc: &mut Document,
    st: &mut DocState,
    call: &Call,
    env: &mut Env,
) -> Result<Option<Value>, String> {
    let op = call.op;
    let raw = call.raw;
    let a = &call.args;
    let tl = call.timeline.clone();
    let cur = call.layer;
    match op {
        // The script's clipboard: the selection copied (and cut), pasted on the current
        // layer's frame in the stage's centre or in place.
        "clipCopy" | "clipCut" => {
            let mut sel: Vec<_> = st
                .selection
                .iter()
                .filter_map(|p| {
                    let at = (std::cmp::Reverse(p.layer), p.keyframe, 1, p.element.clone());
                    // An armature's part as it is posed here.
                    let posed = match p.element[..] {
                        [e] => ide_command::ik_follow::shown(doc, &frame_of(p), e, st.frame),
                        _ => None,
                    };
                    Some((at, posed.or_else(|| ide_command::element(doc, p).cloned())?))
                })
                .collect();
            // A selected part of a raw shape lies below its frame's elements.
            if let Some((f, part)) = &st.part {
                let at = (std::cmp::Reverse(f.layer), f.keyframe, 0, Vec::new());
                sel.push((at, ide_command::copy_part(doc, f, part).map_err(err)?));
            }
            sel.sort_by(|a, b| a.0.cmp(&b.0));
            let lowest = sel.first().map(|((l, ..), _)| l.0);
            *env.clipboard = (sel.into_iter())
                .map(|(_, e)| ide_command::transform::copied(e))
                .collect();
            *env.clip_armature = (op == "clipCopy" && st.part.is_none())
                .then(|| ide_command::ik_follow::copied(doc, &by_frame(&st.selection)))
                .flatten();
            *env.clipboard_doc = Some(std::sync::Arc::new(doc.clone()));
            *env.clipboard_home = Some((env.doc_index, tl.clone()));
            if op == "clipCut"
                && let Some(low) = lowest
            {
                let req = json!({ "op": "deleteSelection", "args": [] });
                edit_op(doc, st, &req, env)?;
                // The lowest layer cut from becomes current.
                if low != st.layer {
                    make_current(doc, st, low)?;
                }
            }
        }
        "clipPaste" => {
            let items = env.clipboard.clone();
            if items.is_empty() {
                return Ok(Some(Value::Null));
            }
            // Onto a locked or hidden layer: nothing, without an error.
            if env.clip_armature.is_none() && !editable_layer(doc, &tl, cur) {
                return Ok(Some(Value::Null));
            }
            // From another document: the library items they use come too, as legacy 5.5 copies them
            // (the pasted Box instance brings Box). Items with those names already here are used as
            // they are.
            if let Some(src) = env.clipboard_doc.clone() {
                let names = ide_command::library::elements_use(&items);
                if !names.is_empty()
                    && let Ok((c, _)) = ide_command::library::import(doc, &src, &names)
                {
                    apply(doc, &c)?;
                }
            }
            let by = match (
                a.bool_or(0, false),
                ide_command::elements_bounds(doc, &items),
            ) {
                (false, Some((l, t, r, b))) => {
                    let tw = |v: f64| (v * 20.0).round() / 20.0;
                    let (cx, cy) = (doc.dom.width() / 2.0, doc.dom.height() / 2.0);
                    (tw(cx - (l + r) / 2.0), tw(cy - (t + b) / 2.0))
                }
                _ => (0.0, 0.0),
            };
            let frame = target_at(st, doc, &tl, cur, st.frame);
            // A whole armature: on a layer of its own.
            if let Some(clip) = env.clip_armature.clone() {
                let start = (frame.as_ref())
                    .and_then(|f| ide_command::frame_ref_pub(doc, f)?.index)
                    .unwrap_or(0);
                let (c, at) =
                    ide_command::ik_follow::paste(doc, &tl, cur, start, &clip, by).map_err(err)?;
                apply(doc, &c)?;
                st.layer = at.layer;
                st.part = None;
                st.selection = (0..items.len())
                    .map(|i| ElementPath {
                        timeline: at.timeline.clone(),
                        layer: at.layer,
                        keyframe: at.keyframe,
                        element: vec![i],
                    })
                    .collect();
                return Ok(Some(Value::Null));
            }
            let frame = frame.ok_or("no frame to paste on")?;
            if ide_command::ik_follow::is_span(doc, &frame) {
                env.output
                    .push_str(&format!("{}\n", ide_command::ik_follow::NO_OBJECTS));
                return Ok(Some(Value::Null));
            }
            // Onto a motion tween: the first that can be is its target.
            let tweened = ide_command::motion::no_drawing(doc, &frame).is_some();
            let items = if tweened {
                let i = (items.iter().position(ide_command::motion::can_be_target))
                    .ok_or(ide_command::motion::NOT_A_PATH)?;
                vec![items[i].clone()]
            } else {
                items
            };
            let mut items = items;
            let here = *env.clipboard_home == Some((env.doc_index, frame.timeline.clone()));
            let bindings =
                ide_command::databinding::renumber_copies(doc, &frame.timeline, &mut items, here);
            // Raw shapes stay apart until deselected.
            let (mut c, mut added, _) =
                ide_command::paste_pieces(doc, &frame, &items, by, true).map_err(err)?;
            if tweened {
                let mut d = doc.clone();
                apply(&mut d, &c)?;
                let path = ElementPath {
                    timeline: frame.timeline.clone(),
                    layer: frame.layer,
                    keyframe: frame.keyframe,
                    element: added.clone(),
                };
                let new = ide_command::element(&d, &path)
                    .cloned()
                    .ok_or("nothing to paste here")?;
                let start = ide_command::frame_ref_pub(doc, &frame)
                    .and_then(|f| f.index)
                    .unwrap_or(0);
                let offset = st.frame.saturating_sub(start);
                let r = ide_command::motion::replace_target(doc, &frame, offset, new);
                (c, _) = r.map_err(err)?;
                added = vec![0];
            }
            if let Some(b) = bindings {
                apply(doc, &b)?;
            }
            apply(doc, &c)?;
            st.part = None;
            st.selection = added
                .into_iter()
                .map(|e| ElementPath {
                    timeline: frame.timeline.clone(),
                    layer: frame.layer,
                    keyframe: frame.keyframe,
                    element: vec![e],
                })
                .collect();
        }
        // Selection.
        "setSelection" => {
            st.selection = raw
                .iter()
                .filter_map(|p| {
                    let mut p = path_of(Some(p), &tl).ok()?;
                    match &st.group {
                        // In a group being edited only its members can be selected.
                        Some(g) => {
                            let n = g.frame.group.len();
                            let inside = (p.layer, p.keyframe) == (g.frame.layer, g.frame.keyframe)
                                && p.element.len() > n
                                && p.element[..n] == g.frame.group[..];
                            p.element.truncate(n + 1);
                            inside.then_some(p)
                        }
                        None => {
                            p.element.truncate(1);
                            Some(p)
                        }
                    }
                })
                .filter(|p| editable_layer(doc, &p.timeline, p.layer))
                .collect();
        }
        "selectNone" => {
            st.selection.clear();
            st.part = None;
        }
        "selectAll" => {
            st.part = None;
            st.selection.clear();
            for (li, l) in layer_list(doc, &tl).iter().enumerate() {
                if l.locked == Some(true) || l.visible == Some(false) || !selectable_layer(st, li) {
                    continue;
                }
                // In group-editing mode, the group's members.
                let Some(f) = target_at(st, doc, &tl, li, st.frame) else {
                    continue;
                };
                let n = ide_command::frame_elements(doc, &f).map_or(0, |e| e.items.len());
                for i in 0..n {
                    st.selection.push(ElementPath {
                        timeline: tl.clone(),
                        layer: li,
                        keyframe: f.keyframe,
                        element: f.group.iter().copied().chain([i]).collect(),
                    });
                }
            }
            // A tween's path, when it has one, is selected too.
            st.path_selected = st
                .selection
                .iter()
                .any(|p| {
                    ide_command::motion::span_of(doc, p, st.frame)
                        .is_some_and(|(fp, _)| ide_command::motion::has_path(doc, &fp))
                })
                .then(|| (st.selection.clone(), st.frame));
        }
        "mouseClick" | "mouseDblClk" => {
            let p = a.get(0).cloned().unwrap_or(Value::Null);
            let (x, y) = (
                p["x"].as_f64().unwrap_or(0.0),
                p["y"].as_f64().unwrap_or(0.0),
            );
            // mouseClick(pt, bToggleSel, bShiftSel); mouseDblClk(pt, bAltDown, bShiftDown,
            // bShiftSelect): the Shift key is bToggleSel / bShiftDown (bShiftSel is the
            // "Shift select" preference; ar_multi_front, cb_union_pos).
            let shift = if op == "mouseClick" {
                a.bool_or(1, false)
            } else {
                a.bool_or(2, false)
            };
            let mut r = ide_render::Renderer::new(std::sync::Arc::new(doc.clone()));
            let view = ide_render::View::stage(doc);
            let Some(er) = r.hit(&tl, st.frame, &view, (x, y)) else {
                if !shift {
                    st.selection.clear();
                    st.part = None;
                }
                return Ok(Some(Value::Null));
            };
            let path = ElementPath {
                timeline: tl.clone(),
                layer: er.layer,
                keyframe: er.keyframe,
                element: vec![er.element],
            };
            if ide_command::is_merge_shape(doc, &path) {
                let frame = FramePath {
                    timeline: tl.clone(),
                    layer: er.layer,
                    keyframe: er.keyframe,
                    group: Vec::new(),
                };
                let Some(map) = ide_command::merge_map(doc, &frame) else {
                    return Ok(Some(Value::Null));
                };
                let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
                let q = (x * k, y * k);
                let reach = ide_geom::select::reach(4.0, 1.0);
                let got = if op == "mouseDblClk" {
                    ide_geom::select::pick_all(&map, q, reach)
                } else {
                    ide_geom::select::pick(&map, q, reach)
                };
                if let Some(got) = got {
                    st.selection.clear();
                    st.part = match st.part.take() {
                        Some((f, old)) if shift && f == frame => Some((f, old.union(&got))),
                        _ => Some((frame, got)),
                    };
                }
            } else {
                st.part = None;
                if shift {
                    if let Some(i) = st.selection.iter().position(|p| *p == path) {
                        st.selection.remove(i);
                    } else {
                        st.selection.push(path);
                    }
                } else {
                    st.selection = vec![path];
                }
            }
        }
        "deleteSelection" => {
            if let Some((frame, part)) = st.part.take() {
                let c = ide_command::edit_merge(doc, &frame, |m, _| {
                    Some(ide_geom::select::delete(m, &part))
                })
                .map_err(err)?;
                if let Some(c) = c {
                    apply(doc, &c)?;
                }
                return Ok(Some(Value::Null));
            }
            // In a group being edited, its members.
            for (f, els) in by_frame(&std::mem::take(&mut st.selection)) {
                let c = ide_command::delete_elements(doc, &f, &els).map_err(err)?;
                apply(doc, &c)?;
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}
