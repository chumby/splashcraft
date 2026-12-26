//! Changing shapes: their edges, Modify's shape commands, groups.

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
    let fonts = env.fonts;
    match op {
        // `shape.endEdit()`: the session's geometry edits (geometry.rs).
        "shapeEdit" => {
            let loc = a
                .get(0)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let edits = a
                .get(1)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if let Some(c) = crate::geometry::edit(doc, &loc, &edits)? {
                apply(doc, &c)?;
            }
        }
        "smoothSelection"
        | "straightenSelection"
        | "advancedSmoothSelection"
        | "advancedStraightenSelection"
        | "optimizeCurves"
        | "expandFill"
        | "softenFillEdges" => {
            let inset = |i: usize| a.str(i).as_deref() == Some("inset");
            let shape_op = match op {
                "smoothSelection" => ide_command::ShapeOp::Smooth,
                "straightenSelection" => ide_command::ShapeOp::Straighten,
                // Advanced Smooth… / Advanced Straighten… (SplashCraft extensions: legacy 5.5 had
                // no calls for them). `below` / `above`: degrees, or null for a box left unticked.
                "advancedSmoothSelection" => ide_command::ShapeOp::AdvancedSmooth {
                    below: a.get(0).and_then(Value::as_f64),
                    above: a.get(1).and_then(Value::as_f64),
                    strength: a.get(2).and_then(Value::as_f64).unwrap_or(0.0),
                },
                "advancedStraightenSelection" => ide_command::ShapeOp::AdvancedStraighten {
                    strength: a.get(0).and_then(Value::as_f64).unwrap_or(0.0),
                },
                "optimizeCurves" => ide_command::ShapeOp::Optimize {
                    strength: a.get(0).and_then(Value::as_f64).unwrap_or(0.0),
                    multiple: a.bool_or(1, false),
                },
                "expandFill" => ide_command::ShapeOp::Expand {
                    distance: a.get(0).and_then(Value::as_f64).unwrap_or(0.0),
                    inset: inset(1),
                },
                _ => ide_command::ShapeOp::Soften {
                    distance: a.get(0).and_then(Value::as_f64).unwrap_or(0.0),
                    steps: a.u32_or(1, 4),
                    inset: inset(2),
                },
            };
            let mut cmds = Vec::new();
            if let Some((frame, part)) = st.part.clone() {
                if let Some(c) =
                    ide_command::shape_op(doc, &frame, Some(&part), shape_op).map_err(err)?
                {
                    cmds.push(c);
                }
            } else {
                for p in st.selection.clone() {
                    let c = if ide_command::is_merge_shape(doc, &p) {
                        ide_command::shape_op(doc, &frame_of(&p), None, shape_op)
                    } else if matches!(ide_command::element(doc, &p), Some(PageElement::Shape(_))) {
                        ide_command::shape_op_in_element(doc, &p, shape_op)
                    } else {
                        continue;
                    };
                    if let Some(c) = c.map_err(err)? {
                        cmds.push(c);
                    }
                }
            }
            for c in cmds {
                apply(doc, &c)?;
            }
        }
        "convertLinesToFills" => {
            let mut cmds = Vec::new();
            if let Some((frame, part)) = st.part.clone() {
                if let Some(c) =
                    ide_command::convert_lines_to_fills(doc, &frame, Some(&part.strokes))
                        .map_err(err)?
                {
                    cmds.push(c);
                }
            } else {
                for p in st.selection.clone() {
                    let c = if ide_command::is_merge_shape(doc, &p) {
                        ide_command::convert_lines_to_fills(doc, &frame_of(&p), None)
                    } else if matches!(ide_command::element(doc, &p), Some(PageElement::Shape(_))) {
                        ide_command::convert_lines_in_element(doc, &p)
                    } else {
                        continue;
                    };
                    if let Some(c) = c.map_err(err)? {
                        cmds.push(c);
                    }
                }
            }
            for c in cmds {
                apply(doc, &c)?;
            }
        }
        "union" | "intersect" | "punch" | "crop" => {
            let mode = match op {
                "union" => ide_command::Combine::Union,
                "intersect" => ide_command::Combine::Intersect,
                "punch" => ide_command::Combine::Punch,
                _ => ide_command::Combine::Crop,
            };
            let Some((frame, which)) = by_frame(&st.selection).into_iter().next() else {
                return Ok(Some(json!(false)));
            };
            let c = ide_command::combine(doc, &frame, &which, mode).map_err(err)?;
            apply(doc, &c)?;
            st.selection.clear();
            return Ok(Some(json!(true)));
        }
        // Whether there was an envelope to delete.
        "deleteEnvelope" => {
            let Some(c) = ide_command::transform::delete_envelope(doc, &st.selection) else {
                return Ok(Some(json!(false)));
            };
            apply(doc, &c)?;
            return Ok(Some(json!(true)));
        }
        "group" => {
            let parts: Vec<_> = st.part.take().into_iter().collect();
            let els = by_frame(&st.selection);
            if parts.is_empty() && els.is_empty() {
                return Ok(Some(Value::Null));
            }
            if on_armature(doc, st) {
                return Err("group: an armature's parts can't be grouped".into());
            }
            let (c, groups) = ide_command::group_selection(doc, &els, &parts).map_err(err)?;
            apply(doc, &c)?;
            // The new groups (one a layer) are selected and the top one's layer is current, as in
            // legacy 5.5 (xf_group_rot).
            if let Some(top) = groups.iter().map(|(f, _)| f.layer).min()
                && top != st.layer
            {
                make_current(doc, st, top)?;
            }
            st.selection = groups
                .into_iter()
                .map(|(frame, i)| ElementPath {
                    timeline: frame.timeline,
                    layer: frame.layer,
                    keyframe: frame.keyframe,
                    element: frame.group.into_iter().chain([i]).collect(),
                })
                .collect();
        }
        // Modify ▸ Bitmap ▸ Trace Bitmap (threshold, minimumArea, curveFit,
        // cornerThreshold): each selected bitmap instance becomes a selected floating shape.
        "traceBitmap" => {
            use ide_geom::trace::{Corners, CurveFit, Settings};
            let s = Settings {
                threshold: a.u32_or(0, 100).min(500),
                min_area: a.u32_or(1, 8).clamp(1, 1000),
                curve_fit: a
                    .str(2)
                    .and_then(|v| CurveFit::from_name(&v))
                    .unwrap_or_default(),
                corners: a
                    .str(3)
                    .and_then(|v| Corners::from_name(&v))
                    .unwrap_or_default(),
            };
            let mut sel = st.selection.clone();
            sel.sort_by_key(|p| (p.layer, p.keyframe, p.element.clone()));
            let mut done = Vec::new();
            for p in sel {
                if !matches!(
                    ide_command::element(doc, &p),
                    Some(PageElement::BitmapInstance(_))
                ) {
                    continue;
                }
                let frame = frame_of(&p);
                let before = ide_command::merge_shape_of(doc, &frame);
                let c = ide_command::trace_bitmap::trace_bitmap(doc, &frame, p.element[0], &s)
                    .map_err(err)?;
                apply(doc, &c)?;
                // Deselecting merges it, as any floating shape.
                st.floating.push((frame, before));
                done.push(p);
            }
            if !done.is_empty() {
                st.selection = done;
            }
        }
        // Modify ▸ Convert to Bitmap: the selection (on one keyframe) drawn into a new
        // library bitmap, replaced by its instance, which is selected.
        "convertSelectionToBitmap" => {
            let Some(first) = st.selection.first().cloned() else {
                return Ok(Some(json!(false)));
            };
            let frame = frame_of(&first);
            if st.selection.iter().any(|p| frame_of(p) != frame) {
                return Ok(Some(json!(false)));
            }
            let which: Vec<usize> = st.selection.iter().map(|p| p.element[0]).collect();
            let (c, path) = ide_command::to_bitmap::convert(
                doc,
                fonts.map(|f| std::sync::Arc::new(f.clone())),
                &frame,
                &which,
                st.frame,
                now(),
            )
            .map_err(err)?;
            apply(doc, &c)?;
            st.selection = vec![path];
            return Ok(Some(json!(true)));
        }
        "unGroup" | "breakApart" => {
            if op == "breakApart" {
                // A shape armature's shape is what is left of it.
                let keep: Vec<bool> = (st.selection.iter())
                    .map(|p| {
                        !ide_command::frame_ref_pub(doc, &frame_of(p))
                            .is_some_and(ide_command::ik::is_shape)
                    })
                    .collect();
                undo_armatures(doc, st)?;
                let mut keep = keep.into_iter();
                st.selection.retain(|_| keep.next() != Some(false));
            }
            let sel = std::mem::take(&mut st.selection);
            let cmds = ide_command::take_apart::take_apart(doc, &sel, op == "unGroup", fonts);
            let before = doc.clone();
            for c in cmds.unwrap_or_default() {
                apply(doc, &c)?;
            }
            // The pieces stay selected; what can't come apart too.
            st.selection = ide_command::take_apart::pieces(&before, doc, &sel);
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}
