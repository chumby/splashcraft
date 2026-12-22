//! Where things are: moving, aligning, transforming, stacking.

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
    match op {
        "moveSelectionBy" => {
            let d = a.get(0).cloned().unwrap_or(Value::Null);
            let (dx, dy) = (
                d["x"].as_f64().unwrap_or(0.0),
                d["y"].as_f64().unwrap_or(0.0),
            );
            lift(doc, st)?;
            // With its tween's path: the whole tween moves.
            if let Some(p) = st.with_path().cloned()
                && let Some(c) =
                    ide_command::motion::transform_with_path(doc, &p, st.frame, (dx, dy), None)
            {
                apply(doc, &c.map_err(err)?)?;
                playhead_to(doc, st)?;
                return Ok(Some(Value::Null));
            }
            for p in st.selection.clone() {
                // In a motion tween: the path keyed there.
                if let Some(c) = ide_command::motion::move_in_span(doc, &p, st.frame, dx, dy) {
                    apply(doc, &c.map_err(err)?)?;
                    playhead_to(doc, st)?;
                    continue;
                }
                apply(doc, &Command::Translate { path: p, dx, dy })?;
            }
        }
        "arrange" => {
            let mode = match a.str(0).as_deref() {
                Some("front") => ide_command::Arrange::Front,
                Some("forward") => ide_command::Arrange::Forward,
                Some("backward") => ide_command::Arrange::Backward,
                Some("back") => ide_command::Arrange::Back,
                m => return Err(format!("arrange: bad mode {m:?}")),
            };
            let Some((frame, which)) = by_frame(&st.selection).into_iter().next() else {
                return Ok(Some(Value::Null));
            };
            let snapshot = doc.clone();
            let c = ide_command::arrange(&snapshot, &frame, &which, mode, |i| {
                let e = ide_command::ik_follow::shown(&snapshot, &frame, i, st.frame)?;
                crate::bounds::element(&snapshot, &e, 0, None)
            })
            .map_err(err)?;
            if let Some((c, moved)) = c {
                apply(doc, &c)?;
                st.selection = moved
                    .into_iter()
                    .map(|i| ElementPath {
                        timeline: frame.timeline.clone(),
                        layer: frame.layer,
                        keyframe: frame.keyframe,
                        element: vec![i],
                    })
                    .collect();
            }
        }
        "align" | "distribute" | "match" | "space" => {
            let edge = |i: usize| {
                ide_command::align::Edge::parse(&a.str(i).unwrap_or_default())
                    .ok_or_else(|| format!("{op}: bad mode"))
            };
            let (mode, stage) = match op {
                "align" => (ide_command::align::Op::Align(edge(0)?), a.bool_or(1, false)),
                "distribute" => (
                    ide_command::align::Op::Distribute(edge(0)?),
                    a.bool_or(1, false),
                ),
                "match" => (
                    ide_command::align::Op::Match(a.bool_or(0, false), a.bool_or(1, false)),
                    a.bool_or(2, false),
                ),
                _ => (
                    ide_command::align::Op::Space(a.str(0).as_deref() == Some("vertical")),
                    a.bool_or(1, false),
                ),
            };
            // A selected raw shape floats, as for a move, on top of the frame (almix_*).
            lift(doc, st)?;
            raise_floating(doc, st)?;
            split_floating(doc, st)?;
            if let Some(c) =
                ide_command::align::apply(doc, &st.selection, mode, stage).map_err(err)?
            {
                apply(doc, &c)?;
            }
        }
        "scaleSelection" | "rotateSelection" | "skewSelection" | "resetTransformation" => {
            let t = match op {
                "skewSelection" => ide_command::transform::Op::Skew(
                    a.get(0).and_then(Value::as_f64).unwrap_or(0.0),
                    a.get(1).and_then(Value::as_f64).unwrap_or(0.0),
                ),
                "scaleSelection" => ide_command::transform::Op::Scale(
                    a.get(0).and_then(Value::as_f64).unwrap_or(1.0),
                    a.get(1).and_then(Value::as_f64).unwrap_or(1.0),
                ),
                "rotateSelection" => ide_command::transform::Op::Rotate(
                    a.get(0).and_then(Value::as_f64).unwrap_or(0.0),
                ),
                _ => ide_command::transform::Op::RemoveTransform,
            };
            lift(doc, st)?;
            if st.selection.is_empty() {
                return Ok(Some(Value::Null));
            }
            // With its tween's path: both transformed together.
            if let Some(p) = st.with_path().cloned()
                && let Some(c) =
                    ide_command::motion::transform_with_path(doc, &p, st.frame, (0.0, 0.0), Some(t))
            {
                apply(doc, &c.map_err(err)?)?;
                playhead_to(doc, st)?;
                return Ok(Some(Value::Null));
            }
            // In a motion tween: the tween keyed there.
            if let Some(c) =
                ide_command::motion::transform_in_spans(doc, &st.selection, st.frame, t)
            {
                apply(doc, &c.map_err(err)?)?;
                playhead_to(doc, st)?;
                return Ok(Some(Value::Null));
            }
            if let Some(c) =
                ide_command::transform::apply_script(doc, &st.selection, t).map_err(err)?
            {
                apply(doc, &c)?;
            }
        }
        "duplicateSelection" if on_armature(doc, st) => {
            env.output
                .push_str(&format!("{}\n", ide_command::ik_follow::NO_OBJECTS));
        }
        "duplicateSelection" => {
            lift(doc, st)?;
            if let Ok((c, copies)) = ide_command::transform::duplicate(doc, &st.selection) {
                apply(doc, &c)?;
                st.selection = copies;
            }
        }
        // document.setTransformationPoint(point) on the selection;
        // element.setTransformationPoint(point) comes as [point, element path].
        "setTransformationPoint" => {
            let p = a.get(0).cloned().unwrap_or(Value::Null);
            let at = (
                p["x"].as_f64().unwrap_or(0.0),
                p["y"].as_f64().unwrap_or(0.0),
            );
            let paths = match a.get(1) {
                Some(v) if !v.is_null() => vec![path_of(Some(v), &tl)?],
                _ => st.selection.clone(),
            };
            for path in paths {
                // An instance's point is relative to its registration point; the others'
                // to the stage (xf_rot_tpoint, as documented).
                let at = match ide_command::element(doc, &path) {
                    Some(e @ (PageElement::SymbolInstance(_) | PageElement::BitmapInstance(_))) => {
                        let m = ide_command::element_matrix(e)
                            .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                        (
                            m[0] * at.0 + m[2] * at.1 + m[4],
                            m[1] * at.0 + m[3] * at.1 + m[5],
                        )
                    }
                    _ => at,
                };
                let c = ide_command::transform::set_transformation_point(doc, &path, at)
                    .map_err(err)?;
                apply(doc, &c)?;
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::Null))
}
