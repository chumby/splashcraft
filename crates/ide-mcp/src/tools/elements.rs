//! Elements: moving, transforming, aligning, grouping, symbols.

use crate::*;

impl Server {
    pub(crate) fn tool_move_element(&mut self, args: &Value) -> ToolResult {
        let path = element_path(args)?;
        let dx = args.get("dx").and_then(Value::as_f64).ok_or("missing dx")?;
        let dy = args.get("dy").and_then(Value::as_f64).ok_or("missing dy")?;
        if let Some((path, at)) = self.in_tween(&path, args)? {
            let c = ide_command::motion::move_in_span(self.doc()?, &path, at, dx, dy)
                .ok_or("not in a motion tween")?;
            return self.edit("Move", c.map_err(|e| e.to_string())?);
        }
        self.edit("Move", Command::Translate { path, dx, dy })
    }

    pub(crate) fn tool_set_transform(&mut self, args: &Value) -> ToolResult {
        let path = element_path(args)?;
        let m: Vec<f64> = args
            .get("matrix")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let matrix: [f64; 6] = m.try_into().map_err(|_| "matrix needs 6 numbers")?;
        if let Some((path, at)) = self.in_tween(&path, args)? {
            let c = ide_command::motion::matrix_in_span(self.doc()?, &path, at, matrix)
                .ok_or("not in a motion tween")?;
            return self.edit("Transform", c.map_err(|e| e.to_string())?);
        }
        self.edit("Transform", Command::SetMatrix { path, matrix })
    }

    /// Where a call edits the element at `path` in a motion tween: at its `frame`, else the
    /// tween's first. `None` when it isn't in one (or in a 3D one, edited as it is).
    fn in_tween(
        &self,
        path: &ElementPath,
        args: &Value,
    ) -> Result<Option<(ElementPath, u32)>, String> {
        let doc = self.doc()?;
        let Some(start) =
            ide_command::frame_ref_pub(doc, &path.frame()).map(|f| f.index.unwrap_or(0))
        else {
            return Ok(None);
        };
        let given = args.get("frame").and_then(Value::as_u64).map(|f| f as u32);
        let at = given.unwrap_or(start);
        let flat = |(fp, off): (ide_command::FramePath, u32)| {
            ide_command::motion::matrix_at(doc, &fp, off).is_some()
                && !ide_command::frame_ref_pub(doc, &fp).is_some_and(ide_command::motion::is_3d)
        };
        match ide_command::motion::span_of(doc, path, at) {
            Some(span) if flat(span.clone()) => Ok(Some((path.clone(), at))),
            Some(_) if given.is_some() => Err("frame: a 3D tween can't be keyed here".into()),
            Some(_) => Ok(None),
            None if given.is_some() && ide_command::motion::span_of(doc, path, start).is_some() => {
                Err(format!("frame {at} isn't in the element's motion tween"))
            }
            None if given.is_some() => Err("frame: the element isn't in a motion tween".into()),
            None => Ok(None),
        }
    }

    pub(crate) fn tool_transform_element(&mut self, args: &Value) -> ToolResult {
        let path = element_path(args)?;
        let m: Vec<f64> = args
            .get("by")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let by: [f64; 6] = m.try_into().map_err(|_| "by needs 6 numbers")?;
        if let Some((path, at)) = self.in_tween(&path, args)? {
            let c = ide_command::motion::transform_by_in_span(self.doc()?, &path, at, by, false)
                .ok_or("not in a motion tween")?;
            return self.edit("Transform", c.map_err(|e| e.to_string())?);
        }
        self.edit("Transform", Command::Transform { path, by })
    }

    pub(crate) fn tool_group(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let doc = self.doc()?;
        let op = args.get("op").and_then(Value::as_str).unwrap_or("group");
        let els: Vec<usize> = args
            .get("elements")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_u64)
                    .map(|v| v as usize)
                    .collect()
            })
            .unwrap_or_default();
        let cmd = match op {
            "group" => {
                if let (Some(x), Some(y)) = (
                    args.get("x").and_then(Value::as_f64),
                    args.get("y").and_then(Value::as_f64),
                ) {
                    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
                    let reach = ide_geom::select::reach(4.0, 1.0);
                    let double = args.get("double").and_then(Value::as_bool).unwrap_or(false);
                    let Some(map) = ide_command::merge_map(doc, &frame) else {
                        return Ok(text("no shape on this frame".to_owned()));
                    };
                    let part = if double {
                        ide_geom::select::pick_all(&map, (x * k, y * k), reach)
                    } else {
                        ide_geom::select::pick(&map, (x * k, y * k), reach)
                    };
                    let Some(part) = part else {
                        return Ok(text("nothing there".to_owned()));
                    };
                    ide_command::group_part(doc, &frame, &part)
                } else {
                    ide_command::group(doc, &frame, &els)
                }
            }
            "ungroup" | "break_apart" => {
                if els.is_empty() {
                    return Err("missing elements".into());
                }
                let paths: Vec<ElementPath> = (els.iter())
                    .map(|&i| ElementPath {
                        timeline: frame.timeline.clone(),
                        layer: frame.layer,
                        keyframe: frame.keyframe,
                        element: frame.group.iter().copied().chain([i]).collect(),
                    })
                    .collect();
                let fonts = self.fonts.as_deref();
                ide_command::take_apart::take_apart(doc, &paths, op == "ungroup", fonts)
                    .map(Command::Batch)
            }
            _ => return Err(format!("unknown op {op:?}")),
        }
        .map_err(|e| e.to_string())?;
        let label = match op {
            "group" => "Group",
            "ungroup" => "Ungroup",
            _ => "Break Apart",
        };
        self.edit(label, cmd)
    }

    pub(crate) fn tool_convert_to_symbol(&mut self, args: &Value) -> ToolResult {
        use ide_command::symbol::{Kind, Registration, Selection};
        let frame = frame_path(args)?;
        let doc = self.doc()?;
        let mut sel = Selection::default();
        let els = indices(args.get("elements"));
        if !els.is_empty() {
            sel.elements.push((frame.clone(), els));
        }
        for a in args
            .get("also")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let f = ide_command::FramePath {
                timeline: frame.timeline.clone(),
                layer: index(a, "layer")?,
                keyframe: index(a, "keyframe")?,
                group: Vec::new(),
            };
            sel.elements.push((f, indices(a.get("elements"))));
        }
        if let (Some(x), Some(y)) = (
            args.get("x").and_then(Value::as_f64),
            args.get("y").and_then(Value::as_f64),
        ) {
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            let reach = ide_geom::select::reach(4.0, 1.0);
            let double = args.get("double").and_then(Value::as_bool).unwrap_or(false);
            let map = ide_command::merge_map(doc, &frame).ok_or("no shape on this frame")?;
            let part = if double {
                ide_geom::select::pick_all(&map, (x * k, y * k), reach)
            } else {
                ide_geom::select::pick(&map, (x * k, y * k), reach)
            };
            // (The raw shape among `elements` is what the part is of.)
            for (f, w) in &mut sel.elements {
                w.retain(|&i| {
                    *f != frame
                        || !ide_command::is_merge_shape(
                            doc,
                            &ElementPath {
                                timeline: f.timeline.clone(),
                                layer: f.layer,
                                keyframe: f.keyframe,
                                element: f.group.iter().copied().chain([i]).collect(),
                            },
                        )
                });
            }
            sel.parts = vec![(frame.clone(), part.ok_or("nothing there")?)];
        }
        let name = match args.get("name").and_then(Value::as_str) {
            Some(n) => n.to_owned(),
            None => ide_command::symbol::next_name(doc),
        };
        let kind = Kind::of(args.get("type").and_then(Value::as_str).unwrap_or(""));
        let reg = match args.get("registration").and_then(Value::as_str) {
            Some(r) => Registration::parse(r).ok_or(format!("unknown registration {r:?}"))?,
            None => Registration::default(),
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (cmd, at) = ide_command::symbol::convert(doc, &sel, &name, kind, reg, now)
            .map_err(|e| e.to_string())?;
        self.edit("Convert to Symbol", cmd)?;
        Ok(text(format!(
            "converted to symbol {name:?}; its instance is element {} on layer {}, keyframe {}",
            at.element[0], at.layer, at.keyframe
        )))
    }

    pub(crate) fn tool_align(&mut self, args: &Value) -> ToolResult {
        use ide_command::align::{Edge, Op};
        let frame = frame_path(args)?;
        let flag = |k: &str| args.get(k).and_then(Value::as_bool).unwrap_or(false);
        let edge = || {
            let e = args.get("edge").and_then(Value::as_str).unwrap_or("");
            Edge::parse(e).ok_or(format!("unknown edge {e:?}"))
        };
        let op = match args.get("op").and_then(Value::as_str).unwrap_or("") {
            "align" => Op::Align(edge()?),
            "distribute" => Op::Distribute(edge()?),
            "match" => Op::Match(flag("width"), flag("height")),
            "space" => Op::Space(flag("vertical")),
            o => return Err(format!("unknown op {o:?}")),
        };
        let paths: Vec<ElementPath> = indices(args.get("elements"))
            .into_iter()
            .map(|i| ElementPath {
                timeline: frame.timeline.clone(),
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: vec![i],
            })
            .collect();
        match ide_command::align::apply(self.doc()?, &paths, op, flag("toStage"))
            .map_err(|e| e.to_string())?
        {
            Some(c) => self.edit("Align", c),
            None => Ok(text("nothing to move".to_owned())),
        }
    }

    pub(crate) fn tool_transform(&mut self, args: &Value) -> ToolResult {
        use ide_command::transform::Op;
        let frame = frame_path(args)?;
        let num = |k: &str, d: f64| args.get(k).and_then(Value::as_f64).unwrap_or(d);
        let op = match args.get("op").and_then(Value::as_str).unwrap_or("") {
            "rotate" => Op::Rotate(num("degrees", 0.0)),
            "scale" => Op::Scale(num("sx", 1.0), num("sy", 1.0)),
            "scale_rotate" => Op::ScaleRotate(num("scale", 1.0), num("degrees", 0.0)),
            "flip_horizontal" => Op::Scale(-1.0, 1.0),
            "flip_vertical" => Op::Scale(1.0, -1.0),
            "remove_transform" => Op::RemoveTransform,
            o => return Err(format!("unknown op {o:?}")),
        };
        let paths: Vec<ElementPath> = indices(args.get("elements"))
            .into_iter()
            .map(|i| ElementPath {
                timeline: frame.timeline.clone(),
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: vec![i],
            })
            .collect();
        if args.get("frame").is_some() && paths.len() != 1 {
            return Err("frame: for one element at a time".into());
        }
        if let [p] = &paths[..]
            && let Some((path, at)) = self.in_tween(p, args)?
        {
            let c = ide_command::motion::transform_in_span(self.doc()?, &path, at, op)
                .ok_or("not in a motion tween")?;
            return self.edit("Transform", c.map_err(|e| e.to_string())?);
        }
        match ide_command::transform::apply_script(self.doc()?, &paths, op)
            .map_err(|e| e.to_string())?
        {
            Some(c) => self.edit("Transform", c),
            None => Ok(text("nothing to transform".to_owned())),
        }
    }

    pub(crate) fn tool_set_transformation_point(&mut self, args: &Value) -> ToolResult {
        let path = element_path(args)?;
        let (x, y) = (
            args.get("x").and_then(Value::as_f64),
            args.get("y").and_then(Value::as_f64),
        );
        let (Some(x), Some(y)) = (x, y) else {
            let p = ide_command::transform::transformation_point(self.doc()?, &path)
                .ok_or("no such element")?;
            return Ok(text(format!("at {}, {}", p.0, p.1)));
        };
        let cmd = ide_command::transform::set_transformation_point(self.doc()?, &path, (x, y))
            .map_err(|e| e.to_string())?;
        self.edit("Transformation Point", cmd)
    }

    pub(crate) fn tool_distort(&mut self, args: &Value) -> ToolResult {
        let path = element_path(args)?;
        let c: Vec<(f64, f64)> = args
            .get("corners")
            .and_then(Value::as_array)
            .ok_or("missing corners")?
            .iter()
            .filter_map(|p| {
                let a = p.as_array()?;
                Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
            })
            .collect();
        let corners: [(f64, f64); 4] = c
            .try_into()
            .map_err(|_| "corners: four [x, y] points".to_owned())?;
        let cmd = ide_command::transform::distort(self.doc()?, &path, corners)
            .map_err(|e| e.to_string())?;
        self.edit("Distort", cmd)
    }

    pub(crate) fn tool_swap_symbol(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .ok_or("missing name")?;
        let paths: Vec<ElementPath> = indices(args.get("elements"))
            .into_iter()
            .map(|i| ElementPath {
                timeline: frame.timeline.clone(),
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: vec![i],
            })
            .collect();
        let cmd =
            ide_command::symbol::swap(self.doc()?, &paths, name).map_err(|e| e.to_string())?;
        self.edit("Swap Symbol", cmd)
    }

    pub(crate) fn tool_arrange(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let doc = self.doc()?;
        let els: Vec<usize> = args
            .get("elements")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_u64)
                    .map(|v| v as usize)
                    .collect()
            })
            .unwrap_or_default();
        let (op, label) = match args.get("op").and_then(Value::as_str) {
            Some("front") => (ide_command::Arrange::Front, "Bring to Front"),
            Some("forward") => (ide_command::Arrange::Forward, "Bring Forward"),
            Some("backward") => (ide_command::Arrange::Backward, "Send Backward"),
            Some("back") => (ide_command::Arrange::Back, "Send to Back"),
            other => return Err(format!("unknown op {other:?}")),
        };
        let at = (doc.timeline(&frame.timeline))
            .and_then(|t| t.current_frame)
            .unwrap_or(0);
        let c = ide_command::arrange(doc, &frame, &els, op, |i| {
            let e = ide_command::ik_follow::shown(doc, &frame, i, at)?;
            ide_jsfl::bounds::element(doc, &e, 0, None)
        })
        .map_err(|e| e.to_string())?;
        match c {
            Some((c, moved)) => {
                self.edit(label, c)?;
                Ok(text(format!("now at indices {moved:?}")))
            }
            None => Ok(text("nothing moves".to_owned())),
        }
    }
}
