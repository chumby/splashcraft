//! Drawing, and changing shapes.

use crate::*;

impl Server {
    pub(crate) fn tool_draw_shape(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let num = |k: &str| {
            args.get(k)
                .and_then(Value::as_f64)
                .ok_or(format!("missing {k}"))
        };
        let tw = |v: f64| (v * 20.0).round() as i64;
        let (x0, y0, x1, y1) = (
            tw(num("x0")?),
            tw(num("y0")?),
            tw(num("x1")?),
            tw(num("y1")?),
        );
        let (l, t, r, b) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
        let paint = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .map(|c| ide_geom::xfl::Paint {
                    color: c.to_owned(),
                    alpha: 1.0,
                    pattern: None,
                })
        };
        let fill = fill_arg(args, self.doc()?);
        let stroke = paint("stroke").map(|p| ide_geom::xfl::Pen {
            paint: p,
            weight: args
                .get("strokeWidth")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            caps: None,
            joints: None,
            style: None,
            more: Default::default(),
        });
        let kind = args.get("kind").and_then(Value::as_str).unwrap_or("");
        let map = match kind {
            "rectangle" if r > l && b > t => ide_geom::ops::rect(l, t, r, b, 1, 1),
            "oval" if r > l && b > t => ide_geom::ops::oval(l, t, r, b, 1, 1),
            "line" if (x0, y0) != (x1, y1) => ide_geom::ops::line(x0, y0, x1, y1, 1),
            "polystar" if (x0, y0) != (x1, y1) => ide_geom::ops::polystar(
                (x0 as f64, y0 as f64),
                (x1 as f64, y1 as f64),
                args.get("sides").and_then(Value::as_u64).unwrap_or(5) as u32,
                args.get("star").and_then(Value::as_f64),
                1,
                1,
            ),
            _ => return Err(format!("nothing to draw for {kind:?} with these points")),
        };
        let object = args.get("object").and_then(Value::as_bool) == Some(true);
        let draw = if object {
            ide_command::draw_object
        } else {
            ide_command::draw_on_frame
        };
        let cmd = draw(self.doc()?, &frame, &map, fill.as_ref(), stroke.as_ref())
            .map_err(|e| e.to_string())?;
        self.edit("Draw", cmd)
    }

    pub(crate) fn tool_add_primitive(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let num = |k: &str| {
            args.get(k)
                .and_then(Value::as_f64)
                .ok_or(format!("missing {k}"))
        };
        let (x0, y0, x1, y1) = (num("x0")?, num("y0")?, num("x1")?, num("y1")?);
        if (x0 - x1).abs() < 0.05 || (y0 - y1).abs() < 0.05 {
            return Err("the box is empty".into());
        }
        let fill = fill_arg(args, self.doc()?);
        let stroke = args
            .get("stroke")
            .and_then(Value::as_str)
            .map(|c| ide_geom::xfl::Pen {
                paint: ide_geom::xfl::Paint::solid(c),
                weight: args
                    .get("strokeWidth")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0),
                caps: None,
                joints: None,
                style: None,
                more: Default::default(),
            });
        let oval = match args.get("kind").and_then(Value::as_str) {
            Some("oval") => true,
            Some("rectangle") => false,
            k => return Err(format!("unknown kind {k:?}")),
        };
        let mut opts = ide_command::primitive::Options::default();
        primitive_options(args, &mut opts);
        let p = ide_command::primitive::new(
            oval,
            (x0, y0, x1, y1),
            fill.as_ref(),
            stroke.as_ref(),
            &opts,
        );
        let cmd = ide_command::primitive::add(self.doc()?, &frame, p).map_err(|e| e.to_string())?;
        self.edit(
            if oval {
                "Oval Primitive"
            } else {
                "Rectangle Primitive"
            },
            cmd,
        )
    }

    pub(crate) fn tool_set_primitive_options(&mut self, args: &Value) -> ToolResult {
        let path = element_path(args)?;
        let Some(ide_model::PageElement::Primitive(p)) = ide_command::element(self.doc()?, &path)
        else {
            return Err("not a primitive".into());
        };
        let mut opts = ide_command::primitive::Options::of(p);
        primitive_options(args, &mut opts);
        match ide_command::primitive::set_options(self.doc()?, &path, &opts)
            .map_err(|e| e.to_string())?
        {
            Some(cmd) => self.edit("Primitive Options", cmd),
            None => Ok(text("no change".to_owned())),
        }
    }

    pub(crate) fn tool_paint_bucket(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let num = |k: &str| {
            args.get(k)
                .and_then(Value::as_f64)
                .ok_or(format!("missing {k}"))
        };
        let fill = fill_arg(args, self.doc()?).ok_or("missing fill")?;
        use ide_command::GapSize;
        let gap = match args.get("gapSize").and_then(Value::as_str) {
            None | Some("none") => GapSize::None,
            Some("small") => GapSize::Small,
            Some("medium") => GapSize::Medium,
            Some("large") => GapSize::Large,
            Some(g) => return Err(format!("unknown gapSize {g}")),
        };
        match ide_command::paint_frame_locked(
            self.doc()?,
            &frame,
            (num("x")?, num("y")?),
            &fill,
            None,
            gap.pixels(),
        )
        .map_err(|e| e.to_string())?
        .map(|(c, _)| c)
        {
            Some(cmd) => self.edit("Paint Bucket", cmd),
            None => Ok(text("no closed area there".to_owned())),
        }
    }

    pub(crate) fn edit_part(&mut self, name: &str, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let num = |k: &str| {
            args.get(k)
                .and_then(Value::as_f64)
                .ok_or(format!("missing {k}"))
        };
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        let p = (num("x")? * k, num("y")? * k);
        let double = args.get("double").and_then(Value::as_bool).unwrap_or(false);
        let mv = if name == "move_part" {
            Some((num("dx")?, num("dy")?))
        } else {
            None
        };
        let reach = ide_geom::select::reach(4.0, 1.0);
        let cmd = ide_command::edit_merge(self.doc()?, &frame, |m, _| {
            let part = if double {
                ide_geom::select::pick_all(m, p, reach)
            } else {
                ide_geom::select::pick(m, p, reach)
            }?;
            Some(match mv {
                Some((dx, dy)) => ide_geom::select::move_part(m, &part, dx, dy),
                None => ide_geom::select::delete(m, &part),
            })
        })
        .map_err(|e| e.to_string())?;
        match cmd {
            Some(c) => self.edit(if mv.is_some() { "Move" } else { "Delete" }, c),
            None => Ok(text("nothing there".to_owned())),
        }
    }

    pub(crate) fn tool_freehand(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let pts: Vec<(f64, f64)> = args
            .get("points")
            .and_then(Value::as_array)
            .ok_or("missing points")?
            .iter()
            .filter_map(|p| {
                let a = p.as_array()?;
                Some((a.first()?.as_f64()? * 20.0, a.get(1)?.as_f64()? * 20.0))
            })
            .collect();
        let size = args.get("size").and_then(Value::as_f64).unwrap_or(10.0) * 20.0;
        let shape = {
            use ide_geom::ops::BrushShape as B;
            match args.get("shape").and_then(Value::as_str) {
                Some("tall-oval") => B::TallOval,
                Some("wide-oval") => B::WideOval,
                Some("square") => B::Square,
                Some("tall-rect") => B::TallRect,
                Some("wide-rect") => B::WideRect,
                Some("slant1") => B::Slant1,
                Some("slant2") => B::Slant2,
                Some("slant3") => B::Slant3,
                _ => B::Round,
            }
        };
        let paint = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .map(|c| ide_geom::xfl::Paint {
                    color: c.to_owned(),
                    alpha: 1.0,
                    pattern: None,
                })
        };
        let tool = args.get("tool").and_then(Value::as_str).unwrap_or("");
        let cmd = match tool {
            "pencil" => {
                let pen = ide_geom::xfl::Pen {
                    paint: paint("stroke").unwrap_or(ide_geom::xfl::Paint {
                        color: "#000000".into(),
                        alpha: 1.0,
                        pattern: None,
                    }),
                    weight: args
                        .get("strokeWidth")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0),
                    caps: None,
                    joints: None,
                    style: None,
                    more: Default::default(),
                };
                // Tolerances as the app's at 100% zoom.
                let segs = match args
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("straighten")
                {
                    // All curves, as legacy 5.5's.
                    "smooth" => ide_geom::fit::as_curves(ide_geom::fit::smooth(&pts, 60.0)),
                    "ink" => ide_geom::fit::smooth(&pts, 15.0),
                    _ => ide_geom::fit::straighten(&pts, 60.0),
                };
                let map = ide_geom::Map {
                    edges: segs
                        .into_iter()
                        .map(|seg| ide_geom::Edge {
                            seg,
                            fill0: 0,
                            fill1: 0,
                            stroke: 1,
                        })
                        .collect(),
                };
                Some(
                    ide_command::draw_on_frame(self.doc()?, &frame, &map, None, Some(&pen))
                        .map_err(|e| e.to_string())?,
                )
            }
            "brush" => {
                use ide_geom::ops::BrushMode;
                let fill = fill_arg(args, self.doc()?).ok_or("missing fill")?;
                let map = ide_geom::ops::brush_tip(&pts, size, shape, 1);
                let mode = match args.get("mode").and_then(Value::as_str) {
                    Some("fills") => BrushMode::Fills,
                    Some("behind") => BrushMode::Behind,
                    Some("inside") => BrushMode::Inside,
                    _ => BrushMode::Normal,
                };
                if mode == BrushMode::Normal {
                    Some(
                        ide_command::draw_on_frame(self.doc()?, &frame, &map, Some(&fill), None)
                            .map_err(|e| e.to_string())?,
                    )
                } else {
                    let &start = pts.first().ok_or("missing points")?;
                    ide_command::brush_stroke(
                        self.doc()?,
                        &frame,
                        &map,
                        &fill,
                        mode,
                        start,
                        None,
                        None,
                    )
                    .map_err(|e| e.to_string())?
                }
            }
            "eraser" => {
                use ide_geom::ops::EraseMode;
                let mode = match args.get("mode").and_then(Value::as_str) {
                    Some("faucet") => {
                        let &p = pts.first().ok_or("missing points")?;
                        let reach = ide_geom::select::reach(4.0, 1.0);
                        let c = ide_command::faucet(self.doc()?, &frame, p, reach)
                            .map_err(|e| e.to_string())?;
                        return match c {
                            Some(c) => self.edit("Faucet", c),
                            None => Ok(text("nothing there".to_owned())),
                        };
                    }
                    Some("fills") => EraseMode::Fills,
                    Some("lines") => EraseMode::Lines,
                    Some("inside") => EraseMode::Inside,
                    _ => EraseMode::Normal,
                };
                ide_command::erase_stroke(self.doc()?, &frame, &pts, size, shape, mode, None)
                    .map_err(|e| e.to_string())?
            }
            _ => return Err(format!("unknown tool {tool:?}")),
        };
        match cmd {
            Some(c) => self.edit("Freehand", c),
            None => Ok(text("nothing to draw".to_owned())),
        }
    }

    pub(crate) fn tool_convert_lines_to_fills(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let doc = self.doc()?;
        let cmd = if let Some(el) = args.get("element").and_then(Value::as_u64) {
            let path = ElementPath {
                timeline: frame.timeline.clone(),
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: vec![el as usize],
            };
            if ide_command::is_merge_shape(doc, &path) {
                ide_command::convert_lines_to_fills(doc, &frame, None)
            } else {
                ide_command::convert_lines_in_element(doc, &path)
            }
        } else if let (Some(x), Some(y)) = (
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
            let Some(part) = part.filter(|p| !p.strokes.is_empty()) else {
                return Ok(text("no stroke there".to_owned()));
            };
            ide_command::convert_lines_to_fills(doc, &frame, Some(&part.strokes))
        } else {
            ide_command::convert_lines_to_fills(doc, &frame, None)
        }
        .map_err(|e| e.to_string())?;
        match cmd {
            Some(c) => self.edit("Convert Lines to Fills", c),
            None => Ok(text("no strokes to convert".to_owned())),
        }
    }

    pub(crate) fn tool_combine_objects(&mut self, args: &Value) -> ToolResult {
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
            Some("union") => (ide_command::Combine::Union, "Union"),
            Some("intersect") => (ide_command::Combine::Intersect, "Intersect"),
            Some("punch") => (ide_command::Combine::Punch, "Punch"),
            Some("crop") => (ide_command::Combine::Crop, "Crop"),
            other => return Err(format!("unknown op {other:?}")),
        };
        let cmd = ide_command::combine(doc, &frame, &els, op).map_err(|e| e.to_string())?;
        self.edit(label, cmd)
    }

    pub(crate) fn tool_modify_shape(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let doc = self.doc()?;
        let distance = args.get("distance").and_then(Value::as_f64).unwrap_or(4.0);
        let inset = args.get("inset").and_then(Value::as_bool).unwrap_or(false);
        let (op, label) = match args.get("op").and_then(Value::as_str) {
            Some("smooth") => (ide_command::ShapeOp::Smooth, "Smooth"),
            Some("straighten") => (ide_command::ShapeOp::Straighten, "Straighten"),
            Some("optimize") => (
                ide_command::ShapeOp::Optimize {
                    strength: args
                        .get("strength")
                        .and_then(Value::as_f64)
                        .unwrap_or(100.0),
                    multiple: args
                        .get("multiple")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                },
                "Optimize Curves",
            ),
            Some("expand") => (
                ide_command::ShapeOp::Expand { distance, inset },
                "Expand Fill",
            ),
            Some("soften") => (
                ide_command::ShapeOp::Soften {
                    distance,
                    steps: args.get("steps").and_then(Value::as_u64).unwrap_or(4) as u32,
                    inset,
                },
                "Soften Fill Edges",
            ),
            other => return Err(format!("unknown op {other:?}")),
        };
        let cmd = if let Some(el) = args.get("element").and_then(Value::as_u64) {
            let path = ElementPath {
                timeline: frame.timeline.clone(),
                layer: frame.layer,
                keyframe: frame.keyframe,
                element: vec![el as usize],
            };
            if ide_command::is_merge_shape(doc, &path) {
                ide_command::shape_op(doc, &frame, None, op)
            } else {
                ide_command::shape_op_in_element(doc, &path, op)
            }
        } else if let (Some(x), Some(y)) = (
            args.get("x").and_then(Value::as_f64),
            args.get("y").and_then(Value::as_f64),
        ) {
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            let Some(map) = ide_command::merge_map(doc, &frame) else {
                return Ok(text("no shape on this frame".to_owned()));
            };
            let reach = ide_geom::select::reach(4.0, 1.0);
            let Some(part) = ide_geom::select::pick(&map, (x * k, y * k), reach) else {
                return Ok(text("nothing there".to_owned()));
            };
            ide_command::shape_op(doc, &frame, Some(&part), op)
        } else {
            ide_command::shape_op(doc, &frame, None, op)
        }
        .map_err(|e| e.to_string())?;
        match cmd {
            Some(c) => self.edit(label, c),
            None => Ok(text("no fills there".to_owned())),
        }
    }

    pub(crate) fn tool_anchor_point(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let num = |k: &str| {
            args.get(k)
                .and_then(Value::as_f64)
                .ok_or(format!("missing {k}"))
        };
        let path = ElementPath {
            timeline: frame.timeline.clone(),
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: vec![index(args, "element")?],
        };
        let doc = self.doc()?;
        let (map, em) = ide_command::shape_map(doc, &path).ok_or("not a shape")?;
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        let local = |x: f64, y: f64| {
            let det = em[0] * em[3] - em[1] * em[2];
            let (x, y) = (x - em[4], y - em[5]);
            (
                (em[3] * x - em[2] * y) / det * k,
                (em[0] * y - em[1] * x) / det * k,
            )
        };
        let at = local(num("x")?, num("y")?);
        use ide_geom::cubic::{add_anchor, anchors, convert_anchor, delete_anchor, match_records};
        let segs = match_records(&map, &ide_command::shape_cubics(doc, &path));
        if segs.is_empty() {
            return Ok(text(
                "the shape has no cubic paths (draw one with the pen)".to_owned(),
            ));
        }
        let nearest = || {
            anchors(&map, &segs).into_iter().min_by(|a, b| {
                let d = |v: ide_geom::Pt| (v.f().0 - at.0).hypot(v.f().1 - at.1);
                d(*a).total_cmp(&d(*b))
            })
        };
        let op = args.get("op").and_then(Value::as_str).unwrap_or("");
        let drag = match (
            args.get("toX").and_then(Value::as_f64),
            args.get("toY").and_then(Value::as_f64),
        ) {
            (Some(x), Some(y)) => {
                let l = local(x, y);
                Some(ide_geom::Pt::snapped(l.0, l.1))
            }
            _ => None,
        };
        let v = nearest();
        let label = match op {
            "add" => "Add Anchor Point",
            "delete" => "Delete Anchor Point",
            "convert" => "Convert Anchor Point",
            other => return Err(format!("unknown op {other:?}")),
        };
        let f = |m: &ide_geom::Map| match op {
            "add" => add_anchor(m, &segs, at, 5.0 * k),
            "delete" => v.and_then(|v| delete_anchor(m, &segs, v)),
            _ => v.and_then(|v| convert_anchor(m, &segs, v, drag)),
        };
        if f(&map).is_none() {
            return Ok(text(
                match op {
                    "add" => "no cubic path within 5 pixels of that point",
                    "delete" => "that anchor doesn't join two cubics",
                    _ => "no cubic at that anchor",
                }
                .to_owned(),
            ));
        }
        let cmd = ide_command::reshape_shape_with(doc, &path, |m| {
            f(m).unwrap_or_else(|| (m.clone(), Vec::new()))
        })
        .map_err(|e| e.to_string())?;
        self.edit(label, cmd)
    }

    pub(crate) fn tool_move_point(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let num = |k: &str| {
            args.get(k)
                .and_then(Value::as_f64)
                .ok_or(format!("missing {k}"))
        };
        let path = ElementPath {
            timeline: frame.timeline.clone(),
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: vec![index(args, "element")?],
        };
        let doc = self.doc()?;
        let (map, em) = ide_command::shape_map(doc, &path).ok_or("not a shape")?;
        // Pixels in the shape's coordinates (edge units).
        let local = |x: f64, y: f64| {
            let det = em[0] * em[3] - em[1] * em[2];
            let (x, y) = (x - em[4], y - em[5]);
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            (
                (em[3] * x - em[2] * y) / det * k,
                (em[0] * y - em[1] * x) / det * k,
            )
        };
        let at = local(num("x")?, num("y")?);
        let to = local(num("toX")?, num("toY")?);
        let to = ide_geom::Pt::snapped(to.0, to.1);
        // Paths with cubic source (the Pen's) edit as cubics: their anchors and handles, as
        // legacy 5.5's Subselection tool shows them.
        use ide_geom::cubic::{Grab, anchors, edit, match_records};
        let segs = match_records(&map, &ide_command::shape_cubics(doc, &path));
        let dist = |p: (f64, f64)| (p.0 - at.0).hypot(p.1 - at.1);
        let cmd = if args.get("control").and_then(Value::as_bool) == Some(true) {
            let in_cubic = |e: usize| segs.iter().any(|s| s.edges.iter().any(|&(i, _)| i == e));
            let quad = map
                .edges
                .iter()
                .enumerate()
                .filter(|&(i, _)| !in_cubic(i))
                .filter_map(|(i, e)| e.seg.ctrl.map(|c| (Err(i), dist(c.f()))));
            let cubic = segs
                .iter()
                .enumerate()
                .flat_map(|(k, s)| [1, 2].map(|w| (Ok((k, w)), dist(s.pts[w]))));
            let (which, _) = quad
                .chain(cubic)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .ok_or("the shape has no curves")?;
            match which {
                Err(i) => ide_command::reshape_shape(doc, &path, |m| {
                    ide_geom::select::move_control(m, i, to)
                }),
                Ok((seg, w)) => ide_command::reshape_shape_with(doc, &path, |m| {
                    edit(
                        m,
                        &segs,
                        Grab::Handle {
                            seg,
                            which: w,
                            alone: args.get("alt").and_then(Value::as_bool) == Some(true),
                        },
                        to,
                    )
                }),
            }
        } else {
            let v = anchors(&map, &segs)
                .into_iter()
                .min_by(|a, b| dist(a.f()).total_cmp(&dist(b.f())))
                .ok_or("the shape has no points")?;
            ide_command::reshape_shape_with(doc, &path, |m| edit(m, &segs, Grab::Anchor(v), to))
        }
        .map_err(|e| e.to_string())?;
        self.edit("Move Point", cmd)
    }

    pub(crate) fn tool_gradient_transform(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let num = |k: &str| {
            args.get(k)
                .and_then(Value::as_f64)
                .ok_or(format!("missing {k}"))
        };
        let pair = |k: &str, d: f64| {
            args.get(k).and_then(Value::as_array).map_or((d, d), |a| {
                (
                    a.first().and_then(Value::as_f64).unwrap_or(d),
                    a.get(1).and_then(Value::as_f64).unwrap_or(d),
                )
            })
        };
        let path = ElementPath {
            timeline: frame.timeline.clone(),
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: vec![args.get("element").and_then(Value::as_u64).unwrap_or(0) as usize],
        };
        let doc = self.doc()?;
        let Some((index, f)) = ide_command::fill_frame_at(doc, &path, (num("x")?, num("y")?))
        else {
            return Ok(text("no gradient or bitmap fill there".to_owned()));
        };
        let (dx, dy) = pair("move", 0.0);
        let (sx, sy) = pair("scale", 1.0);
        let t = args
            .get("rotate")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .to_radians();
        let mut f = f.moved(dx, dy);
        f.ex = (f.ex.0 * sx, f.ex.1 * sx);
        f.ey = (f.ey.0 * sy, f.ey.1 * sy);
        let c = f.centre;
        let mut f = f.rotated((c.0 + 1.0, c.1), (c.0 + t.cos(), c.1 + t.sin()));
        let (kx, ky) = pair("skew", 0.0);
        if kx != 0.0 {
            let top = (c.0 - f.ey.0 + kx * f.ex.0, c.1 - f.ey.1 + kx * f.ex.1);
            f = f.skew_top_to(top);
        }
        if ky != 0.0 {
            let right = (c.0 + f.ex.0 + ky * f.ey.0, c.1 + f.ex.1 + ky * f.ey.1);
            f = f.skew_right_to(right);
        }
        if let Some(r) = args.get("focal").and_then(Value::as_f64) {
            if f.kind != ide_geom::xfl::FrameKind::Radial {
                return Ok(text("focal: not a radial gradient".to_owned()));
            }
            f.focal = (r * 255.0).trunc().clamp(-255.0, 255.0) / 255.0;
        }
        let cmd = ide_command::set_fill_frame(doc, &path, index, f).map_err(|e| e.to_string())?;
        self.edit("Gradient Transform", cmd)
    }

    pub(crate) fn tool_pen(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let pt = |v: &Value| -> Option<(f64, f64)> {
            let a = v.as_array()?;
            Some((a.first()?.as_f64()? * 20.0, a.get(1)?.as_f64()? * 20.0))
        };
        let anchors: Vec<ide_geom::pen::Anchor> = args
            .get("anchors")
            .and_then(Value::as_array)
            .ok_or("missing anchors")?
            .iter()
            .map(|a| {
                let n = |k: &str| a.get(k).and_then(Value::as_f64);
                let p = (
                    n("x").ok_or("anchor without x")? * 20.0,
                    n("y").ok_or("anchor without y")? * 20.0,
                );
                let cout = a.get("out").and_then(pt);
                let cin = a
                    .get("in")
                    .and_then(pt)
                    .or_else(|| cout.map(|h| (2.0 * p.0 - h.0, 2.0 * p.1 - h.1)));
                Ok(ide_geom::pen::Anchor { p, cin, cout })
            })
            .collect::<Result<_, String>>()?;
        let closed = args.get("closed").and_then(Value::as_bool).unwrap_or(false);
        let paint = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .map(|c| ide_geom::xfl::Paint {
                    color: c.to_owned(),
                    alpha: 1.0,
                    pattern: None,
                })
        };
        let fill = fill_arg(args, self.doc()?).filter(|_| closed);
        let stroke = paint("stroke")
            .or_else(|| {
                fill.is_none().then(|| ide_geom::xfl::Paint {
                    color: "#000000".into(),
                    alpha: 1.0,
                    pattern: None,
                })
            })
            .map(|p| ide_geom::xfl::Pen {
                paint: p,
                weight: args
                    .get("strokeWidth")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0),
                caps: None,
                joints: None,
                style: None,
                more: Default::default(),
            });
        // Curves within half a pixel, as the app's at 100% zoom.
        let map = ide_geom::pen::shape(
            &anchors,
            closed,
            10.0,
            u32::from(fill.is_some()),
            u32::from(stroke.is_some()),
        );
        if map.edges.is_empty() {
            return Ok(text("nothing to draw".to_owned()));
        }
        let draw = if args.get("objectDrawing").and_then(Value::as_bool) == Some(true) {
            ide_command::draw_object_with
        } else {
            ide_command::draw_on_frame_with
        };
        let cubics = ide_geom::pen::cubic_records(&anchors, closed, 10.0);
        let cmd = draw(
            self.doc()?,
            &frame,
            &map,
            fill.as_ref(),
            stroke.as_ref(),
            &cubics,
        )
        .map_err(|e| e.to_string())?;
        self.edit("Pen", cmd)
    }
}
