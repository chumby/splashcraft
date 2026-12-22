//! The Timeline's frames and layers.

use crate::*;

impl Server {
    pub(crate) fn tool_timeline_frames(&mut self, args: &Value) -> ToolResult {
        use ide_command::frames::{LabelType, Op, Tween, TweenProps};
        let tl = timeline_of(args);
        let num = |k: &str| args.get(k).and_then(Value::as_u64).map(|v| v as u32);
        let need = |k: &str| num(k).ok_or_else(|| format!("missing integer argument {k:?}"));
        let range = || -> Result<(u32, u32), String> {
            let from = need("from")?;
            Ok((from, num("to").unwrap_or(from + 1)))
        };
        let op_name = args.get("op").and_then(Value::as_str).unwrap_or("");
        let op = match op_name {
            "insert_frames" => Op::InsertFrames {
                n: num("n").unwrap_or(1),
                at: need("at")?,
            },
            "insert_keyframe" => Op::InsertKeyframe(need("frame")?),
            "insert_blank_keyframe" => Op::InsertBlankKeyframe(need("frame")?),
            "remove_frames" => range().map(|(a, b)| Op::RemoveFrames(a, b))?,
            "clear_keyframes" => range().map(|(a, b)| Op::ClearKeyframes(a, b))?,
            "clear_frames" => range().map(|(a, b)| Op::ClearFrames(a, b))?,
            "convert_to_keyframes" => range().map(|(a, b)| Op::ConvertToKeyframes(a, b))?,
            "convert_to_blank_keyframes" => {
                range().map(|(a, b)| Op::ConvertToBlankKeyframes(a, b))?
            }
            "reverse" => range().map(|(a, b)| Op::Reverse(a, b))?,
            "cut_frames" => range().map(|(a, b)| Op::ClearFrames(a, b))?,
            "script" => {
                let t = args.get("text").and_then(Value::as_str).unwrap_or("");
                Op::Script(need("frame")?, (!t.is_empty()).then(|| t.to_owned()))
            }
            "paste_frames" => {
                let (a, b) = range()?;
                let doc = self.doc()?;
                let t = doc.timeline(&tl).ok_or("no such timeline")?;
                let all: Vec<&ide_model::Layer> = t.layers.iter().flat_map(|l| l.iter()).collect();
                let src = match args.get("layers") {
                    Some(_) => indices(args.get("layers")),
                    None => vec![0],
                };
                if src.is_empty() {
                    return Err("layers: none given".into());
                }
                let clips = src
                    .iter()
                    .filter_map(|&i| all.get(i))
                    .map(|l| ide_command::frames::copy(l, a, b))
                    .collect::<Vec<_>>();
                let target = num("target").map_or(src[0], |v| v as usize);
                let layers: Vec<usize> = (target..(target + clips.len()).min(all.len())).collect();
                let op = Op::Paste {
                    clips,
                    at: need("at")?,
                    to: num("paste_to"),
                };
                let now = 0;
                let cmd = ide_command::frames::apply(doc, &tl, &layers, &op, now)
                    .map_err(|e| e.to_string())?;
                self.edit("Paste Frames", cmd)?;
                return Ok(text(layer_list(self.doc()?, &tl)));
            }
            "classic_tween" => range().map(|(a, b)| Op::Tween(a, b, Tween::Classic))?,
            "shape_tween" => range().map(|(a, b)| Op::Tween(a, b, Tween::Shape))?,
            "remove_tween" => range().map(|(a, b)| Op::Tween(a, b, Tween::None))?,
            "label" => {
                let name = args.get("name").and_then(Value::as_str).unwrap_or("");
                let t = match args.get("label_type").and_then(Value::as_str) {
                    Some("comment") => LabelType::Comment,
                    Some("anchor") => LabelType::Anchor,
                    _ => LabelType::Name,
                };
                Op::Label(
                    need("frame")?,
                    (!name.is_empty()).then(|| (name.to_owned(), t)),
                )
            }
            "tween_settings" => {
                let flag = |k: &str| args.get(k).and_then(Value::as_bool);
                let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_owned);
                Op::Props(
                    need("frame")?,
                    TweenProps {
                        ease: args.get("ease").and_then(Value::as_i64).map(|v| v as i32),
                        rotate: s("rotate").map(|r| (r, num("rotate_times").unwrap_or(1))),
                        scale: flag("scale"),
                        sync: flag("sync"),
                        snap: flag("snap"),
                        orient: flag("orient"),
                        blend: s("blend"),
                    },
                )
            }
            o => return Err(format!("unknown op {o:?}")),
        };
        let doc = self.doc()?;
        let count = doc
            .timeline(&tl)
            .ok_or("no such timeline")?
            .layers
            .as_ref()
            .map_or(0, |l| l.items.len());
        let layers: Vec<usize> = match args.get("layers").and_then(Value::as_array) {
            Some(_) => indices(args.get("layers")),
            None if op_name == "insert_frames" => (0..count).collect(),
            None => vec![0],
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        // A motion tween's own settings: its ease and whether it turns along its path.
        if let Op::Props(f, p) = &op
            && let [l] = layers[..]
            && let Some((fp, _)) = ide_command::motion::span_at(doc, &tl, l, *f)
        {
            if p.rotate.is_some()
                || p.scale.is_some()
                || p.sync.is_some()
                || p.snap.is_some()
                || p.blend.is_some()
            {
                return Err("a motion tween has only ease and orient".into());
            }
            let mut d = doc.clone();
            let mut cmds = Vec::new();
            if let Some(v) = p.ease {
                let c = ide_command::motion::set_easing(&d, &fp, f64::from(v))
                    .map_err(|e| e.to_string())?;
                ide_command::apply(&mut d, &c).map_err(|e| e.to_string())?;
                cmds.push(c);
            }
            if let Some(on) = p.orient {
                cmds.push(ide_command::motion::set_orient(&d, &fp, on).map_err(|e| e.to_string())?);
            }
            self.edit(op_name, Command::Batch(cmds))?;
            return Ok(text(layer_list(self.doc()?, &tl)));
        }
        let cmd =
            ide_command::frames::apply(doc, &tl, &layers, &op, now).map_err(|e| e.to_string())?;
        self.edit(op_name, cmd)?;
        Ok(text(layer_list(self.doc()?, &tl)))
    }

    pub(crate) fn tool_timeline_layer(&mut self, args: &Value) -> ToolResult {
        use ide_command::layers::{self as L, Kind, Prop};
        let tl = timeline_of(args);
        let layer = args.get("layer").and_then(Value::as_u64).unwrap_or(0) as usize;
        let doc = self.doc()?;
        let cmd = match args.get("op").and_then(Value::as_str).unwrap_or("") {
            "new" => {
                let kind = match args.get("kind").and_then(Value::as_str) {
                    Some("folder") => Kind::Folder,
                    Some("guide") => Kind::Guide,
                    Some("mask") => Kind::Mask,
                    _ => Kind::Normal,
                };
                let above = args.get("above").and_then(Value::as_bool).unwrap_or(true);
                let name = args.get("name").and_then(Value::as_str);
                L::new_layer(doc, &tl, layer, name, kind, above).map(|(c, _)| c)
            }
            "delete" => L::delete_layer(doc, &tl, layer),
            "duplicate" => L::duplicate_layer(doc, &tl, layer).map(|(c, _)| c),
            "move" => {
                let above = args.get("above").and_then(Value::as_bool).unwrap_or(true);
                L::reorder_layer(doc, &tl, layer, index(args, "to")?, above).map(|(c, _)| c)
            }
            "set" => {
                let mut props = Vec::new();
                let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_owned);
                let b = |k: &str| args.get(k).and_then(Value::as_bool);
                if let Some(v) = s("name") {
                    props.push(Prop::Name(v));
                }
                if let Some(v) = b("visible") {
                    props.push(Prop::Visible(v));
                }
                if let Some(v) = b("locked") {
                    props.push(Prop::Locked(v));
                }
                if let Some(v) = b("outline") {
                    props.push(Prop::Outline(v));
                }
                if let Some(v) = s("color") {
                    props.push(Prop::Color(v));
                }
                if let Some(v) = s("type") {
                    props.push(Prop::Type(v));
                }
                let mut work = doc.clone();
                let mut cmds = Vec::new();
                for p in &props {
                    let c = L::set_layer(&work, &tl, &[layer], p).map_err(|e| e.to_string())?;
                    ide_command::apply(&mut work, &c).map_err(|e| e.to_string())?;
                    cmds.push(c);
                }
                Ok(ide_command::Command::Batch(cmds))
            }
            o => return Err(format!("unknown op {o:?}")),
        }
        .map_err(|e| e.to_string())?;
        self.edit("Layer", cmd)?;
        Ok(text(layer_list(self.doc()?, &tl)))
    }

    pub(crate) fn tool_distribute_to_layers(&mut self, args: &Value) -> ToolResult {
        let frame = frame_path(args)?;
        let mut sel = vec![(frame.clone(), indices(args.get("elements")))];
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
            sel.push((f, indices(a.get("elements"))));
        }
        let (cmd, first, _) =
            ide_command::layers::distribute(self.doc()?, &sel).map_err(|e| e.to_string())?;
        self.edit("Distribute to Layers", cmd)?;
        Ok(text(format!("the new layers start at layer {first}")))
    }
}
