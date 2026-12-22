//! The Timeline's layers.

use super::*;

/// Runs `call` if it is one of these (`None`: it isn't).
pub(super) fn op(
    doc: &mut Document,
    st: &mut DocState,
    call: &Call,
    _env: &mut Env,
) -> Result<Option<Value>, String> {
    let op = call.op;
    let a = &call.args;
    let tl = call.timeline.clone();
    let count = call.layers;
    let cur = call.layer;
    match op {
        // Timeline: layers.
        "setCurrentLayer" | "setSelectedLayers" => {
            let i = a.usize_or(0, cur);
            if i >= count {
                return Err(format!("{op}: no layer {i}"));
            }
            // setSelectedLayers(i, false) adds to the selection.
            let add = op == "setSelectedLayers" && !a.bool_or(1, true);
            let mut sel = if add {
                let mut v = st.layer_selection.clone();
                v.push(cur);
                v
            } else {
                Vec::new()
            };
            make_current(doc, st, i)?;
            sel.retain(|&k| k != i && k < count);
            sel.dedup();
            st.layer_selection = sel;
        }
        "copyLayers" | "cutLayers" => {
            let idx: Vec<usize> = match a.get(0) {
                Some(Value::Number(n)) => vec![n.as_u64().unwrap_or(0) as usize],
                _ => {
                    let mut v = st.layer_selection.clone();
                    v.push(cur);
                    v
                }
            };
            st.layer_clip = layers::copy_layers(doc, &tl, &idx).map_err(err)?;
            st.layer_clip_doc = Some(std::sync::Arc::new(doc.clone()));
            if op == "cutLayers" {
                let c = layers::delete_layers(doc, &tl, &idx).map_err(err)?;
                apply(doc, &c)?;
                st.layer = current_layer(doc, &tl);
                st.layer_selection.clear();
            }
        }
        "pasteLayers" => {
            let at = match a.get(0) {
                Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as usize,
                _ => st
                    .layer_selection
                    .iter()
                    .copied()
                    .chain([cur])
                    .min()
                    .unwrap_or(cur),
            };
            let frames =
                (st.layer_clip.iter()).flat_map(|l| l.frames.iter().flat_map(|f| f.iter()));
            bring_clip(doc, st.layer_clip_doc.as_ref(), frames)?;
            let (c, at) = layers::paste_layers(doc, &tl, at, &st.layer_clip).map_err(err)?;
            apply(doc, &c)?;
            st.layer = at;
            st.layer_selection.clear();
            return Ok(Some(json!(at)));
        }
        "addNewLayer" => {
            // An empty name is auto-named ("Layer N").
            let name = a.str(0).filter(|n| !n.is_empty());
            let kind = match a.str(1).as_deref() {
                Some("folder") => Kind::Folder,
                Some("guide") => Kind::Guide,
                Some("mask") => Kind::Mask,
                _ => Kind::Normal,
            };
            let (c, at) =
                layers::new_layer(doc, &tl, cur, name.as_deref(), kind, a.bool_or(2, true))
                    .map_err(err)?;
            apply(doc, &c)?;
            st.layer = at;
            return Ok(Some(json!(at)));
        }
        // timeline.addMotionGuide(): a classic motion guide above the current layer.
        "addMotionGuide" => {
            let (c, at) = layers::add_motion_guide(doc, &tl, cur).map_err(err)?;
            apply(doc, &c)?;
            st.layer = at;
            return Ok(Some(json!(at)));
        }
        // timeline.expandFolder(bExpand [, bRecurseNestedParents [, index]]): index -1 every
        // folder (with recursion), default the current layer.
        "expandFolder" => {
            let open = a.bool_or(0, true);
            let recurse = a.bool_or(1, false);
            let index = match a.get(2).and_then(Value::as_i64) {
                Some(-1) => None,
                Some(i) => Some(i.max(0) as usize),
                None => Some(cur),
            };
            let which = layers::folders_of(doc, &tl, index, recurse);
            if !which.is_empty() {
                let c =
                    layers::set_layer(doc, &tl, &which, &layers::Prop::Open(open)).map_err(err)?;
                apply(doc, &c)?;
            }
            return Ok(Some(Value::Null));
        }
        "deleteLayer" => {
            let i = a.usize_or(0, cur);
            let c = layers::delete_layer(doc, &tl, i).map_err(err)?;
            apply(doc, &c)?;
            st.layer = layer_list(doc, &tl)
                .iter()
                .position(|l| l.current == Some(true))
                .unwrap_or(0);
        }
        "duplicateLayers" => {
            // Without an index: every selected layer.
            let idx = match a.get(0).and_then(Value::as_u64) {
                Some(i) => vec![i as usize],
                None => st.layer_selection.iter().copied().chain([cur]).collect(),
            };
            let (c, at) = layers::duplicate_layers(doc, &tl, &idx).map_err(err)?;
            apply(doc, &c)?;
            st.layer = at.start;
            st.layer_selection = at.skip(1).collect();
        }
        "reorderLayer" => {
            let (from, to) = (a.usize_or(0, cur), a.usize_or(1, cur));
            let (c, at) =
                layers::reorder_layer(doc, &tl, from, to, a.bool_or(2, true)).map_err(err)?;
            apply(doc, &c)?;
            if cur == from {
                st.layer = at;
            }
        }
        "setParentLayer" => {
            let i = a.usize_or(0, cur);
            let p = a.get(1).and_then(Value::as_i64).filter(|&p| p >= 0);
            if let Some(c) = layers::set_parent(doc, &tl, i, p.map(|p| p as usize)).map_err(err)? {
                apply(doc, &c)?;
            }
        }
        "setLayerProperty" => {
            // A number in place of "selected"/"all"/"others": that layer (`layer.name = …`).
            let which: Vec<usize> = match a.str(2).as_deref() {
                _ if a.get(2).is_some_and(Value::is_number) => vec![a.usize_or(2, cur)],
                Some("all") => (0..count).collect(),
                Some("others") => (0..count).filter(|&k| k != cur).collect(),
                _ => vec![cur],
            };
            let v = a.get(1).cloned().unwrap_or(Value::Null);
            let b = || match &v {
                Value::Bool(b) => *b,
                Value::String(s) => s == "true",
                _ => false,
            };
            let s = || v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let prop = match a.str(0).as_deref() {
                Some("visible") => Prop::Visible(b()),
                Some("locked") => Prop::Locked(b()),
                Some("outline") => Prop::Outline(b()),
                Some("name") => Prop::Name(s()),
                Some("color") => Prop::Color(s()),
                Some("layerType") => Prop::Type(s()),
                Some("height") => Prop::Height(v.as_f64().map_or(100, |h| h.round() as u32)),
                p => return Err(format!("setLayerProperty: unsupported property {p:?}")),
            };
            let c = layers::set_layer(doc, &tl, &which, &prop).map_err(err)?;
            apply(doc, &c)?;
        }
        // A shape armature stays where it is.
        "distributeToLayers" if on_shape_armature(doc, st) => {}
        "distributeToLayers" => {
            if st.group.is_some() {
                return Err(
                    "distributeToLayers: leave the group to distribute its contents".into(),
                );
            }
            undo_armatures(doc, st)?;
            let parts: Vec<_> = st.part.take().into_iter().collect();
            let sel = by_frame(&st.selection);
            if sel.is_empty() && parts.is_empty() {
                return Ok(Some(Value::Null));
            }
            let (lifted, work, sel) = ide_command::lift_parts(doc, &sel, &parts).map_err(err)?;
            let (c, first, n) = layers::distribute(&work, &sel).map_err(err)?;
            for c in lifted.iter().chain([&c]) {
                apply(doc, c)?;
            }
            st.layer = first;
            let ls = layer_list(doc, &tl);
            st.selection = (first..first + n)
                .filter_map(|layer| {
                    let keyframe = ls.get(layer)?.frames.as_ref()?.items.len().checked_sub(1)?;
                    Some(ElementPath {
                        timeline: tl.clone(),
                        layer,
                        keyframe,
                        element: vec![0],
                    })
                })
                .collect();
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}
