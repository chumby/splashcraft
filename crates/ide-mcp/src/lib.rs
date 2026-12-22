//! SplashCraft's MCP server (PLAN §12): headless editing of one document over the Model
//! Context Protocol, JSON-RPC 2.0 messages one per line on stdin/stdout.
//!
//! Tools are thin wrappers over the document model, `ide-command` (every edit is an undoable
//! step), `ide-render` and `ide-jsfl`. Elements are addressed like the JSFL object model:
//! a timeline (`scene` index or `symbol` name), then `layer`, `keyframe` and `element`
//! indices.

// The tool list is one big `json!` literal.
#![recursion_limit = "256"]

mod args;
mod tools;

use std::io::{BufRead, Write};
use std::sync::Arc;

use ide_command::{Command, DocumentSettings, ElementPath, History};
use ide_model::{Document, TimelineRef};
use ide_render::fonts::FontDb;
use serde_json::{Value, json};

use tools::tool_list;

/// The protocol version answered when the client doesn't name one.
const PROTOCOL: &str = "2025-06-18";

/// The server's state: one open document and its History.
pub struct Server {
    doc: Option<Document>,
    name: String,
    path: Option<std::path::PathBuf>,
    history: History,
    fonts: Option<Arc<FontDb>>,
    /// What scripts publish with (the user's `Classes`…); none: what the document has.
    pub publish_options: Option<ide_jsfl::PublishOptions>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("name", &self.name)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

type ToolResult = Result<Value, String>;

fn text(v: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": v.into() }] })
}

fn json_text(v: &Value) -> Value {
    text(serde_json::to_string_pretty(v).unwrap_or_default())
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The fill an edit asks for: `fill` (`#RRGGBB`) and, with `gradient`
/// (`{"type": "linear"|"radial", "stops": [[position 0–1, "#RRGGBB", alpha 0–1], …]}`), a
/// gradient fitted to the area filled; or with `bitmap` (a library bitmap's name), a bitmap
/// fill centred on it. A gradient or bitmap alone is enough.
fn fill_arg(args: &Value, doc: &Document) -> Option<ide_geom::xfl::Paint> {
    if let Some(name) = args.get("bitmap").and_then(Value::as_str) {
        let b = ide_command::bitmap_paint(doc, name)?;
        return Some(ide_geom::xfl::Paint {
            pattern: Some(ide_geom::xfl::Pattern::Bitmap(b)),
            ..ide_geom::xfl::Paint::solid("#000000")
        });
    }
    let gradient = args.get("gradient").and_then(|g| {
        let stops: Vec<(f64, String, f64)> = g
            .get("stops")?
            .as_array()?
            .iter()
            .filter_map(|s| {
                let a = s.as_array()?;
                Some((
                    a.first()?.as_f64()?,
                    a.get(1)?.as_str()?.to_owned(),
                    a.get(2).and_then(Value::as_f64).unwrap_or(1.0),
                ))
            })
            .collect();
        (stops.len() >= 2).then(|| ide_geom::xfl::GradientPaint {
            radial: g.get("type").and_then(Value::as_str) == Some("radial"),
            stops,
            flow: ide_geom::xfl::Flow::from_jsfl(
                g.get("flow").and_then(Value::as_str).unwrap_or(""),
            ),
            linear_rgb: g.get("linearRGB").and_then(Value::as_bool).unwrap_or(false),
        })
    });
    let color = args.get("fill").and_then(Value::as_str);
    match (color, gradient) {
        (None, None) => None,
        (c, gradient) => {
            let first = gradient.as_ref().map(|g| g.stops[0].1.clone());
            Some(ide_geom::xfl::Paint {
                pattern: gradient.map(ide_geom::xfl::Pattern::Gradient),
                ..ide_geom::xfl::Paint::solid(
                    c.map(str::to_owned)
                        .or(first)
                        .as_deref()
                        .unwrap_or("#000000"),
                )
            })
        }
    }
}

fn timeline_of(args: &Value) -> TimelineRef {
    match args.get("symbol").and_then(Value::as_str) {
        Some(s) => TimelineRef::Symbol(s.to_owned()),
        None => TimelineRef::Scene(args.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize),
    }
}

fn index(args: &Value, key: &str) -> Result<usize, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .ok_or_else(|| format!("missing integer argument {key:?}"))
}

fn element_path(args: &Value) -> Result<ElementPath, String> {
    Ok(ElementPath {
        timeline: timeline_of(args),
        layer: index(args, "layer")?,
        keyframe: index(args, "keyframe")?,
        element: vec![index(args, "element")?],
    })
}

/// A timeline's layers, one a line: index, name, type, and keyframe spans
/// (`start+duration`, with the tween and label).
fn layer_list(doc: &Document, tl: &TimelineRef) -> String {
    let Some(t) = doc.timeline(tl) else {
        return String::new();
    };
    let mut out = String::new();
    for (i, l) in t.layers.iter().flat_map(|l| l.iter()).enumerate() {
        let spans: Vec<String> = l
            .frames
            .iter()
            .flat_map(|f| f.iter())
            .map(|f| {
                let mut s = format!("{}+{}", f.index.unwrap_or(0), f.duration());
                if let Some(t) = &f.tween_type {
                    s += &format!(" {t}");
                }
                if let Some(n) = &f.name {
                    s += &format!(" \"{n}\"");
                }
                let n = f.elements.iter().flat_map(|l| l.iter()).count();
                s += &format!(" ({n})");
                s
            })
            .collect();
        out += &format!(
            "{i}: {} [{}]{}{} {}\n",
            l.name.as_deref().unwrap_or(""),
            l.layer_type.as_deref().unwrap_or("normal"),
            if l.visible == Some(false) {
                " hidden"
            } else {
                ""
            },
            if l.locked == Some(true) {
                " locked"
            } else {
                ""
            },
            spans.join(", ")
        );
    }
    out
}

fn frame_path(args: &Value) -> Result<ide_command::FramePath, String> {
    Ok(ide_command::FramePath {
        timeline: timeline_of(args),
        layer: index(args, "layer")?,
        keyframe: index(args, "keyframe")?,
        group: Vec::new(),
    })
}

impl Server {
    pub fn new(fonts: Option<Arc<FontDb>>) -> Self {
        Self {
            doc: None,
            name: String::new(),
            path: None,
            history: History::default(),
            fonts,
            publish_options: None,
        }
    }

    /// Opens a document from a file.
    pub fn open(&mut self, path: &std::path::Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let (doc, converted) = ide_jsfl::load_fla(&bytes, &name)?;
        if doc.other.damaged {
            return Err(format!(
                "{} is damaged; open it in SplashCraft to save what can be read. Not readable: {}",
                path.display(),
                doc.other.warnings.join("; ")
            ));
        }
        self.doc = Some(doc);
        self.name = name;
        // A binary FLA is converted: save needs a path, not to replace it.
        self.path = converted.is_none().then(|| path.to_path_buf());
        self.history = History::default();
        Ok(())
    }

    fn doc(&self) -> Result<&Document, String> {
        self.doc
            .as_ref()
            .ok_or_else(|| "no document is open (use open or new_document)".into())
    }

    fn edit(&mut self, label: &str, cmd: Command) -> ToolResult {
        let doc = self.doc.as_mut().ok_or("no document is open")?;
        let old = std::sync::Arc::new(doc.clone());
        let before = std::sync::Arc::clone(&old);
        let shown = |t: &TimelineRef| {
            before
                .timeline(t)
                .and_then(|t| t.current_frame)
                .unwrap_or(0)
        };
        (self.history.run_settled(doc, label, cmd, Some(old), &shown))
            .map_err(|e| e.to_string())?;
        Ok(text(format!("{label}: done")))
    }

    /// The armatures on `frames` made plain instances, as they are at the timeline's current
    /// frame, before `label` (a command they don't survive), which `then` runs: one step.
    fn off_armature(
        &mut self,
        label: &str,
        frames: &[ide_command::FramePath],
        then: impl FnOnce(&mut Self) -> ToolResult,
    ) -> ToolResult {
        let doc = self.doc.as_mut().ok_or("no document is open")?;
        let at = (frames.first())
            .and_then(|f| doc.timeline(&f.timeline)?.current_frame)
            .unwrap_or(0);
        let c = ide_command::ik_follow::undone(doc, frames, at).map_err(|e| e.to_string())?;
        let Some(c) = c else { return then(self) };
        self.history.run(doc, label, c).map_err(|e| e.to_string())?;
        let r = then(self);
        if r.is_ok() {
            self.history.merge_last(2, label);
        } else if let Some(doc) = self.doc.as_mut() {
            self.history.undo(doc);
        }
        r
    }

    fn snapshot(&self) -> Result<Value, String> {
        Ok(ide_jsfl::snapshot::document_with_fonts(
            self.doc()?,
            &self.name,
            0,
            self.fonts.clone(),
        ))
    }

    /// The JSFL-style view of a timeline.
    fn timeline_json(&self, t: &TimelineRef) -> Result<Value, String> {
        let snap = self.snapshot()?;
        match t {
            TimelineRef::Scene(i) => snap["timelines"]
                .get(*i)
                .cloned()
                .ok_or_else(|| "no such scene".into()),
            TimelineRef::Symbol(name) => snap["items"]
                .as_array()
                .and_then(|items| items.iter().find(|i| i["name"].as_str() == Some(name)))
                .and_then(|i| i.get("timeline").cloned())
                .ok_or_else(|| format!("no symbol {name:?}")),
        }
    }

    fn call(&mut self, name: &str, args: &Value) -> ToolResult {
        // Nothing can be drawn on a motion tween.
        if (matches!(name, "draw_shape" | "add_primitive" | "freehand" | "pen")
            || (name == "text" && args.get("op").and_then(Value::as_str) == Some("new")))
            && let (Ok(f), Ok(doc)) = (frame_path(args), self.doc())
            && let Some(why) = ide_command::motion::no_drawing(doc, &f)
                .or_else(|| ide_command::ik_follow::no_drawing(doc, &f))
        {
            return Err(why);
        }
        // What an armature doesn't survive: its instances as they are posed, then that.
        let op = args.get("op").and_then(Value::as_str);
        let what = match name {
            "group" if op == Some("break_apart") => Some("Break Apart"),
            "convert_to_symbol" => Some("Convert to Symbol"),
            "distribute_to_layers" => Some("Distribute to Layers"),
            _ => None,
        };
        if matches!(name, "group" | "convert_to_symbol" | "distribute_to_layers")
            && let (Ok(f), Ok(doc)) = (frame_path(args), self.doc())
        {
            let mut frames = vec![f];
            for a in (args.get("also").and_then(Value::as_array).into_iter()).flatten() {
                frames.push(ide_command::FramePath {
                    timeline: frames[0].timeline.clone(),
                    layer: index(a, "layer")?,
                    keyframe: index(a, "keyframe")?,
                    group: Vec::new(),
                });
            }
            frames.retain(|f| ide_command::ik_follow::is_span(doc, f));
            let shape = (frames.iter())
                .any(|f| ide_command::frame_ref_pub(doc, f).is_some_and(ide_command::ik::is_shape));
            match what {
                _ if frames.is_empty() => {}
                None if op == Some("ungroup") => {}
                None => return Err("an armature's parts can't be grouped".into()),
                Some("Distribute to Layers") if shape => {
                    return Err("a shape armature can't be distributed to layers".into());
                }
                Some(what) => {
                    return self.off_armature(what, &frames, |s| {
                        // A shape armature's shape is what is left of it.
                        if what == "Break Apart" && shape {
                            return Ok(text(format!("{what}: done")));
                        }
                        s.call(name, args)
                    });
                }
            }
        }
        match name {
            "open" => self.tool_open(args),
            "new_document" => self.tool_new_document(args),
            "save" => self.tool_save(args),
            "document_info" => self.tool_document_info(),
            "list_library" => self.tool_list_library(),
            "get_timeline" => Ok(json_text(&self.timeline_json(&timeline_of(args))?)),
            "get_element" => self.tool_get_element(args),
            "move_element" => self.tool_move_element(args),
            "set_transform" => self.tool_set_transform(args),
            "transform_element" => self.tool_transform_element(args),
            "draw_shape" => self.tool_draw_shape(args),
            "add_primitive" => self.tool_add_primitive(args),
            "set_primitive_options" => self.tool_set_primitive_options(args),
            "paint_bucket" => self.tool_paint_bucket(args),
            "delete_part" | "move_part" => self.edit_part(name, args),
            "freehand" => self.tool_freehand(args),
            "convert_lines_to_fills" => self.tool_convert_lines_to_fills(args),
            "group" => self.tool_group(args),
            "convert_to_symbol" => self.tool_convert_to_symbol(args),
            "align" => self.tool_align(args),
            "transform" => self.tool_transform(args),
            "timeline_frames" => self.tool_timeline_frames(args),
            "text" => self.tool_text(args),
            "library" => self.tool_library(args),
            "timeline_layer" => self.tool_timeline_layer(args),
            "distribute_to_layers" => self.tool_distribute_to_layers(args),
            "set_view" => self.tool_set_view(args),
            "set_transformation_point" => self.tool_set_transformation_point(args),
            "distort" => self.tool_distort(args),
            "swap_symbol" => self.tool_swap_symbol(args),
            "arrange" => self.tool_arrange(args),
            "combine_objects" => self.tool_combine_objects(args),
            "modify_shape" => self.tool_modify_shape(args),
            "import_bitmap" => self.tool_import_bitmap(args),
            "anchor_point" => self.tool_anchor_point(args),
            "move_point" => self.tool_move_point(args),
            "gradient_transform" => self.tool_gradient_transform(args),
            "pen" => self.tool_pen(args),
            "set_document" => self.tool_set_document(args),
            "undo" => self.tool_undo(),
            "redo" => self.tool_redo(),
            "render_frame" => self.render(args),
            "find_replace" => self.tool_find_replace(args),
            "run_jsfl" => self.tool_run_jsfl(args),
            other => Err(format!("unknown tool {other:?}")),
        }
    }

    fn render(&mut self, args: &Value) -> ToolResult {
        let doc = Arc::new(self.doc()?.clone());
        let scale = args
            .get("scale")
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
            .clamp(0.05, 8.0);
        let frame = args.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        let t = timeline_of(args);
        let mut view = ide_render::View::stage(&doc);
        let (w, h) = (doc.dom.width() * scale, doc.dom.height() * scale);
        if w * h > 1e8 {
            return Err(format!("{w:.0} × {h:.0} pixels are too many to draw"));
        }
        view.width = w.round().max(1.0) as u32;
        view.height = h.round().max(1.0) as u32;
        view.zoom = scale;
        if let TimelineRef::Symbol(_) = t {
            // Around the registration point.
            view.origin = (-doc.dom.width() / 2.0, -doc.dom.height() / 2.0);
        }
        let mut r = ide_render::Renderer::new(Arc::clone(&doc));
        if let Some(f) = &self.fonts {
            r = r.with_fonts(Arc::clone(f));
        }
        let img = r.render_ticks(&t, frame, &view);
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, img.width, img.height);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(&img.rgb()).map_err(|e| e.to_string())?;
        }
        Ok(
            json!({ "content": [{ "type": "image", "data": base64(&png), "mimeType": "image/png" }] }),
        )
    }

    /// Handles one JSON-RPC message; returns the response (none for notifications).
    pub fn handle(&mut self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "splashcraft", "version": env!("CARGO_PKG_VERSION") },
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(tool_list()),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                // A fault of ours in a tool is that call's error: the document stays open, as it
                // was before the call.
                let before = self.doc.clone();
                let run = std::panic::AssertUnwindSafe(|| {
                    let args = args::checked(self.doc.as_ref(), name, &args)?;
                    self.call(name, &args)
                });
                let done = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                    self.doc = before;
                    Err(format!("{name}: an internal error"))
                });
                Ok(match done {
                    Ok(v) => v,
                    Err(e) => {
                        json!({ "content": [{ "type": "text", "text": e }], "isError": true })
                    }
                })
            }
            m if m.starts_with("notifications/") => return None,
            m => Err((-32601, format!("method not found: {m}"))),
        };
        let id = id?;
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, message)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
            }
        })
    }

    /// Serves requests, one JSON message per line, until input ends.
    pub fn serve(&mut self, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
        for line in input.split(b'\n') {
            // (Bytes that aren't text are that message's error.)
            let line = line?;
            let line = String::from_utf8_lossy(&line);
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(msg) => self.handle(&msg),
                Err(e) => Some(
                    json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } }),
                ),
            };
            if let Some(r) = reply {
                writeln!(output, "{r}")?;
                output.flush()?;
            }
        }
        Ok(())
    }
}

/// Primitive options given in `args` (radius / radii, startAngle, endAngle, innerRadius,
/// closePath) set in `o`; a single radius locks the corners, four unlock them.
/// An array of indices (missing or malformed entries skipped).
fn indices(v: Option<&Value>) -> Vec<usize> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_u64)
                .map(|v| v as usize)
                .collect()
        })
        .unwrap_or_default()
}

fn primitive_options(args: &Value, o: &mut ide_command::primitive::Options) {
    if let Some(r) = args.get("radius").and_then(Value::as_f64) {
        o.radii = [r; 4];
        o.lock = true;
    }
    if let Some(a) = args.get("radii").and_then(Value::as_array) {
        let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
        if let Ok(r) = <[f64; 4]>::try_from(v) {
            o.radii = r;
            o.lock = false;
        }
    }
    let num = |k: &str| args.get(k).and_then(Value::as_f64);
    if let Some(v) = num("startAngle") {
        o.start = v;
    }
    if let Some(v) = num("endAngle") {
        o.end = v;
    }
    if let Some(v) = num("innerRadius") {
        o.inner = v;
    }
    if let Some(v) = args.get("closePath").and_then(Value::as_bool) {
        o.close = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(s: &mut Server, name: &str, args: Value) -> Value {
        s.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }))
            .unwrap()["result"]
            .clone()
    }

    /// Arguments that once ended the server are that call's error, the document still open.
    #[test]
    fn bad_calls_leave_the_document() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({}));
        let script = "fl.getDocumentDOM().addNewRectangle({left:0,top:0,right:100,bottom:80},0);";
        let r = call(&mut s, "run_jsfl", json!({ "script": script }));
        assert_ne!(r["isError"], true, "{r}");
        for (tool, args) in [
            (
                "timeline_frames",
                json!({ "op": "paste_frames", "layers": [], "start": 0, "end": 1, "at": 5 }),
            ),
            (
                "modify_shape",
                json!({ "layer": 0, "keyframe": 0, "op": "soften", "distance": 4, "steps": 70000 }),
            ),
            ("set_document", json!({ "width": 1e12 })),
            ("set_document", json!({ "frameRate": 0 })),
            (
                "render_frame",
                json!({ "scale": 8, "frame": 0, "symbol": "none" }),
            ),
        ] {
            let r = call(&mut s, tool, args.clone());
            if tool != "render_frame" {
                assert_eq!(r["isError"], true, "{tool} {args}: {r}");
            }
            assert!(s.doc.is_some());
        }
        // The raw shape named and a piece of it: the piece.
        let r = call(
            &mut s,
            "convert_to_symbol",
            json!({ "layer": 0, "keyframe": 0, "elements": [0], "x": 50, "y": 40, "name": "S" }),
        );
        assert_ne!(r["isError"], true, "{r}");
        assert_eq!(s.doc().unwrap().symbols.len(), 1);
    }

    /// A document with a shape, a symbol "S" with an instance, and a folder "F".
    fn small() -> Server {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({}));
        let script = r#"var d = fl.getDocumentDOM(), lib = d.library;
d.addNewRectangle({ left: 0, top: 0, right: 100, bottom: 80 }, 0);
lib.addNewItem("folder", "F"); lib.addNewItem("movie clip", "S");
lib.addItemToDocument({ x: 200, y: 200 }, "S"); d.getTimeline().insertFrames(4);"#;
        let r = call(&mut s, "run_jsfl", json!({ "script": script }));
        assert_ne!(r["isError"], true, "{r}");
        s
    }

    /// Arguments that are unknown, of another type, out of range or that name nothing are
    /// errors which say which, and nothing changes.
    #[test]
    fn wrong_arguments() {
        let mut s = small();
        let before = s.doc().unwrap().save().files;
        for (tool, args, says) in [
            ("set_document", json!({ "with": 100 }), "with"),
            ("set_document", json!({ "width": 99999 }), "width"),
            ("set_document", json!({ "frameRate": 1000 }), "frameRate"),
            (
                "set_document",
                json!({ "backgroundColor": "red" }),
                "backgroundColor",
            ),
            ("set_document", json!({ "width": "wide" }), "width"),
            ("set_view", json!({ "gridSpacing": [0, 5] }), "gridSpacing"),
            ("get_timeline", json!({ "symbol": "None" }), "None"),
            ("get_timeline", json!({ "scene": 3 }), "scene 3"),
            (
                "move_element",
                json!({ "layer": 0, "keyframe": 0, "element": 7, "dx": 1, "dy": 1 }),
                "element 7",
            ),
            (
                "move_element",
                json!({ "layer": 0, "keyframe": 0, "element": 1, "dx": 1, "dy": 1, "frame": 2 }),
                "motion tween",
            ),
            (
                "arrange",
                json!({ "layer": 0, "keyframe": 0, "op": "front", "elements": [0, -1] }),
                "elements[1]",
            ),
            (
                "draw_shape",
                json!({ "layer": 0, "keyframe": 2, "kind": "oval", "x0": 0, "y0": 0, "x1": 9, "y1": 9 }),
                "keyframe 2",
            ),
            (
                "draw_shape",
                json!({ "layer": 0, "keyframe": 0, "kind": "oval", "x0": 0, "y0": 0, "x1": 9, "y1": 9,
                    "gradient": { "stops": [[0, "#FF0000"], [2, "#00FF00"]] } }),
                "stops",
            ),
            (
                "paint_bucket",
                json!({ "layer": 0, "keyframe": 0, "x": 5, "y": 5, "bitmap": "none.png" }),
                "none.png",
            ),
            (
                "timeline_layer",
                json!({ "op": "set", "layer": 0, "type": "bogus" }),
                "type",
            ),
            (
                "timeline_layer",
                json!({ "op": "set", "layer": 0, "color": "red" }),
                "color",
            ),
            ("timeline_layer", json!({ "op": "delete" }), "layer"),
            (
                "timeline_layer",
                json!({ "op": "delete", "layer": 4 }),
                "layer 4",
            ),
            (
                "timeline_layer",
                json!({ "op": "duplicate", "layer": 0, "name": "X" }),
                "name",
            ),
            (
                "timeline_frames",
                json!({ "op": "tween_settings", "frame": 0, "ease": 500 }),
                "ease",
            ),
            (
                "timeline_frames",
                json!({ "op": "label", "frame": 0, "n": 3 }),
                "\"n\"",
            ),
            (
                "library",
                json!({ "op": "move_to_folder", "name": "F", "to": "F" }),
                "itself",
            ),
            (
                "library",
                json!({ "op": "move_to_folder", "name": "S", "to": "None" }),
                "folder",
            ),
            (
                "library",
                json!({ "op": "new_symbol", "name": "None/T" }),
                "folder",
            ),
            (
                "library",
                json!({ "op": "properties", "name": "S", "class_name": "C" }),
                "export_for_as",
            ),
            (
                "find_replace",
                json!({ "for": "color", "find": "red" }),
                "find",
            ),
            ("undo", json!({ "times": 2 }), "times"),
            ("draw", json!({}), "unknown tool"),
        ] {
            let r = call(&mut s, tool, args.clone());
            assert_eq!(r["isError"], true, "{tool} {args}: {r}");
            let t = r["content"][0]["text"].as_str().unwrap();
            assert!(t.contains(says), "{tool} {args}: {t}");
        }
        assert!(s.doc().unwrap().save().files == before);
        // Null is as left out, 2.0 as 2.
        let r = call(
            &mut s,
            "set_document",
            json!({ "width": 300, "height": null }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let r = call(
            &mut s,
            "timeline_frames",
            json!({ "op": "insert_keyframe", "frame": 2.0 }),
        );
        assert_ne!(r["isError"], true, "{r}");
    }

    /// `library`: properties keep what isn't given; a name in use in the folder isn't an error.
    #[test]
    fn library_properties_and_folders() {
        let mut s = small();
        let ok = |s: &mut Server, args: Value| {
            let r = call(s, "library", args);
            assert_ne!(r["isError"], true, "{r}");
            r["content"][0]["text"].as_str().unwrap().to_owned()
        };
        ok(
            &mut s,
            json!({ "op": "properties", "name": "S", "export_for_as": true, "class_name": "a.B",
                "base_class": "a.Base", "export_in_first_frame": false }),
        );
        ok(
            &mut s,
            json!({ "op": "properties", "name": "S", "type": "button" }),
        );
        ok(
            &mut s,
            json!({ "op": "properties", "name": "S", "class_name": "a.C" }),
        );
        let l = ide_command::library::symbol_linkage(s.doc().unwrap(), "S").unwrap();
        assert!(l.export_for_as && !l.export_in_first_frame);
        assert_eq!((&l.class_name[..], &l.base_class[..]), ("a.C", "a.Base"));
        ok(&mut s, json!({ "op": "new_symbol", "name": "F/S" }));
        let t = ok(
            &mut s,
            json!({ "op": "move_to_folder", "name": "S", "to": "F" }),
        );
        assert_eq!(t, "F/\nF/S copy (button)\nF/S (movie clip)");
    }

    /// Every tool with each argument at its ends: an answer, never a fault of ours.
    #[test]
    fn arguments_at_their_ends() {
        fn ends(k: &str, p: &Value) -> Vec<Value> {
            if let Some(e) = p["enum"].as_array() {
                return e.clone();
            }
            let items = |n: usize| {
                ends("", &p["items"])
                    .iter()
                    .map(|v| json!(vec![v; n]))
                    .collect()
            };
            match p["type"].as_str() {
                Some("integer" | "number") => {
                    let least = if p["type"] == "integer" { 0.0 } else { -1e5 };
                    let a = p["minimum"].as_f64().unwrap_or(least);
                    let most = if p["type"] == "integer" { 65535.0 } else { 1e5 };
                    let b = p["maximum"].as_f64().unwrap_or(most);
                    vec![json!(a), json!(1), json!(b)]
                }
                Some("boolean") => vec![json!(true), json!(false)],
                Some("array") => items(p["minItems"].as_u64().unwrap_or(1) as usize),
                Some("object") if k == "gradient" => {
                    vec![json!({ "stops": [[0, "#FF0000"], [1, "#0000FF", 0]] })]
                }
                Some("object") => {
                    let o = p["properties"].as_object().unwrap();
                    (0..3)
                        .map(|i| {
                            let one = |(k, p): (&String, &Value)| {
                                let v = ends(k, p);
                                (k.clone(), v[i % v.len()].clone())
                            };
                            Value::Object(o.iter().map(one).collect())
                        })
                        .collect()
                }
                _ if ["fill", "stroke", "color", "backgroundColor", "gridColor"].contains(&k) => {
                    vec![json!("#102030")]
                }
                _ => vec![json!("S"), json!(""), json!("F")],
            }
        }
        let start = small();
        let (doc, history) = (start.doc.clone(), History::default());
        let mut s = start;
        let tools = tool_list();
        let good = json!({
            "always": { "edge": true, "fill": true, "elements": true, "x": true, "y": true },
            "layer": 0, "keyframe": 0, "element": 0, "elements": [0], "layers": [0],
            "frame": 1, "from": 0, "to": 2, "at": 1, "n": 2, "target": 0, "paste_to": 2,
            "x": 20, "y": 20, "x0": 10, "y0": 10, "x1": 60, "y1": 50, "toX": 30, "toY": 35,
            "dx": 5, "dy": 5, "matrix": [1, 0, 0, 1, 5, 5], "by": [1, 0, 0, 1, 5, 5],
            "corners": [[0, 0], [90, 5], [100, 80], [5, 70]], "points": [[0, 0], [30, 40], [90, 20]],
            "anchors": [{ "x": 0, "y": 0, "out": [20, 0] }, { "x": 50, "y": 60 }], "name": "S"
        });
        let mut ran = std::collections::BTreeMap::new();
        let mut faults: Vec<String> = Vec::new();
        for t in tools["tools"].as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            if matches!(
                name,
                "open" | "save" | "import_bitmap" | "run_jsfl" | "render_frame"
            ) {
                continue;
            }
            let props = t["inputSchema"]["properties"].as_object().unwrap();
            let need = t["inputSchema"]["required"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let ops = props.get("op").map_or(vec![Value::Null], |p| ends("op", p));
            for op in ops {
                // A call that works, one argument of it then at its ends.
                let takes = args::takes(name, op.as_str().unwrap_or(""));
                let mut base = serde_json::Map::new();
                for k in props.keys() {
                    let needed = match takes {
                        Some(t) => t.split(' ').any(|t| t == k) && k != "symbol" && k != "scene",
                        None => need.iter().any(|n| n == k) || good["always"][k] == true,
                    };
                    if needed && k != "op" {
                        let v = ends(k, &props[k]);
                        base.insert(k.clone(), good.get(k).unwrap_or(&v[0]).clone());
                    }
                }
                if !op.is_null() {
                    base.insert("op".into(), op);
                }
                let mut tries = vec![base.clone()];
                for (k, p) in props.iter().filter(|(k, _)| *k != "op") {
                    // (The instance as well as the shape.)
                    let more = match &k[..] {
                        "element" => vec![json!(1)],
                        "elements" => vec![json!([1]), json!([0, 1])],
                        _ => Vec::new(),
                    };
                    for v in ends(k, p).into_iter().chain(more) {
                        let mut a = base.clone();
                        a.insert(k.clone(), v.clone());
                        if k == "x" || k == "y" {
                            a.insert("x".into(), v.clone());
                            a.insert("y".into(), v);
                        }
                        tries.push(a);
                    }
                }
                for a in tries {
                    s.doc = doc.clone();
                    s.history = history.clone();
                    let began = std::time::Instant::now();
                    let r = call(&mut s, name, Value::Object(a.clone()));
                    let told = r["content"][0]["text"].as_str().unwrap_or("");
                    let n: &mut (u32, u32) = ran.entry(name.to_owned()).or_default();
                    if r["isError"] == true {
                        n.1 += 1;
                    } else {
                        n.0 += 1;
                    }
                    if told.contains("internal error") {
                        faults.push(format!("{name} {a:?}"));
                    }
                    let secs = began.elapsed().as_secs_f64();
                    assert!(secs < 20.0, "{name} {a:?}: {secs} s");
                    if secs > 1.0 {
                        println!("{name} {a:?}: {secs:.1} s");
                    }
                }
            }
        }
        println!("{ran:?}");
        assert!(faults.is_empty(), "{faults:#?}");
    }

    /// Bytes that aren't text are answered with an error, and the next message is read.
    #[test]
    fn a_line_that_is_no_text() {
        let mut s = Server::new(None);
        let input = b"\xff\xfe{\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\r\n";
        let mut out = Vec::new();
        s.serve(&input[..], &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<Value> = (out.lines())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines[0]["error"]["code"], -32700);
        assert_eq!(lines[1]["id"], 7);
    }

    /// A script that saves the document under another name: the edits before and after are in
    /// the open document, which has that name now.
    #[test]
    fn a_script_saves_under_a_new_name() {
        let dir = std::env::temp_dir().join(format!("splashcraft-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let uri = ide_jsfl::publishing::path_to_uri(&dir.join("other.fla").to_string_lossy());
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({}));
        let script = format!(
            "var d = fl.getDocumentDOM(); d.getTimeline().addNewLayer('A'); fl.saveDocument(d, '{uri}'); d.getTimeline().addNewLayer('B');"
        );
        let r = call(&mut s, "run_jsfl", json!({ "script": script }));
        assert_ne!(r["isError"], true, "{r}");
        let layers = |s: &Server| {
            let tl = s.doc().unwrap().timeline(&TimelineRef::Scene(0)).unwrap();
            tl.layers.iter().flat_map(|l| l.iter()).count()
        };
        assert_eq!((s.name.as_str(), layers(&s)), ("other.fla", 3));
        call(&mut s, "undo", json!({}));
        call(&mut s, "undo", json!({}));
        assert_eq!(layers(&s), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A script knows the document's file: `document.path`, and `publish` writing beside it
    /// (it had no file before, so publish failed); a new document has none.
    #[test]
    fn scripts_see_the_file() {
        let dir = std::env::temp_dir().join(format!("ide-mcp-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fla = dir.join("m.fla");
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({}));
        let r = call(&mut s, "save", json!({ "path": fla.to_string_lossy() }));
        assert_ne!(r["isError"], true, "{r}");
        let script = "var d = fl.getDocumentDOM(); fl.trace(d.path); fl.trace(d.publish());";
        let r = call(&mut s, "run_jsfl", json!({ "script": script }));
        assert_eq!(
            r["content"][0]["text"],
            format!("{}\ntrue\n", fla.display()),
            "{r}"
        );
        assert!(dir.join("m.swf").is_file() && dir.join("m.html").is_file());
        call(&mut s, "new_document", json!({}));
        let r = call(&mut s, "run_jsfl", json!({ "script": script }));
        assert_eq!(r["content"][0]["text"], "undefined\nfalse\n", "{r}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Break Apart takes all the elements it is given, in one step.
    #[test]
    fn several_broken_apart() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        for x in [0, 100, 200] {
            let at = json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": x, "y0": 0,
                             "x1": x + 50, "y1": 50, "fill": "#FF0000" });
            assert_ne!(call(&mut s, "add_primitive", at)["isError"], true);
        }
        let steps = s.history.done().len();
        let at = json!({ "layer": 0, "keyframe": 0, "op": "break_apart", "elements": [0, 1, 2] });
        let r = call(&mut s, "group", at.clone());
        assert_ne!(r["isError"], true, "{r}");
        let layers = format!("{:?}", s.doc().unwrap().scenes().next().unwrap().layers);
        assert!(!layers.contains("Primitive("), "{layers}");
        assert_eq!(s.history.done().len(), steps + 1);
        // A raw shape doesn't come apart: said, as before.
        let at = json!({ "layer": 0, "keyframe": 0, "op": "ungroup", "elements": [0] });
        assert_eq!(call(&mut s, "group", at)["isError"], true);
    }

    #[test]
    fn primitives() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        let r = call(
            &mut s,
            "add_primitive",
            json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": 10, "y0": 20, "x1": 110, "y1": 70,
                    "fill": "#FF0000", "stroke": "#000000", "radius": 10 }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let r = call(
            &mut s,
            "set_primitive_options",
            json!({ "layer": 0, "keyframe": 0, "element": 0, "radii": [5, 10, 20, 40] }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let e = call(
            &mut s,
            "get_element",
            json!({ "layer": 0, "keyframe": 0, "element": 0 }),
        );
        let t = e["content"][0]["text"].as_str().unwrap();
        assert!(t.contains("isRectangleObject\": true"), "{t}");
        let r = call(
            &mut s,
            "group",
            json!({ "layer": 0, "keyframe": 0, "op": "break_apart", "elements": [0] }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let doc = s.doc.as_ref().unwrap();
        let frame = ide_command::FramePath {
            timeline: ide_model::TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            group: Vec::new(),
        };
        // Legacy 5.5 (stroke weight aside): the 20 px corner in two pieces.
        let m = ide_command::merge_map(doc, &frame).unwrap();
        assert_eq!(m.edges.iter().filter(|e| e.seg.ctrl.is_some()).count(), 6);
    }

    #[test]
    fn symbols() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        let r = call(
            &mut s,
            "draw_shape",
            json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": 10, "y0": 20, "x1": 110, "y1": 70,
                    "fill": "#FF0000", "stroke": "#000000" }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let r = call(
            &mut s,
            "convert_to_symbol",
            json!({ "layer": 0, "keyframe": 0, "elements": [0], "type": "graphic", "registration": "center" }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let t = r["content"][0]["text"].as_str().unwrap();
        assert!(t.contains("\"Symbol 1\"") && t.contains("element 0"), "{t}");
        let doc = s.doc.as_ref().unwrap();
        let p = ElementPath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        };
        let Some(ide_model::PageElement::SymbolInstance(i)) = ide_command::element(doc, &p) else {
            panic!("no instance");
        };
        assert_eq!(i.symbol_type.as_deref(), Some("graphic"));
        assert_eq!(
            ide_command::element_matrix(&ide_model::PageElement::SymbolInstance(i.clone())),
            Some([1.0, 0.0, 0.0, 1.0, 60.0, 45.0])
        );
        let r = call(
            &mut s,
            "convert_to_symbol",
            json!({ "layer": 0, "keyframe": 0, "elements": [0], "name": "Symbol 1" }),
        );
        assert_eq!(r["isError"], true, "{r}");
        let r = call(
            &mut s,
            "convert_to_symbol",
            json!({ "layer": 0, "keyframe": 0, "elements": [0], "name": "Outer" }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let r = call(
            &mut s,
            "swap_symbol",
            json!({ "layer": 0, "keyframe": 0, "elements": [0], "name": "Symbol 1" }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let x = s.doc.as_ref().unwrap().save();
        assert!(x.get("LIBRARY/Outer.xml").is_some());
        let again = ide_model::Document::load(&x).unwrap();
        assert_eq!(again.symbols.len(), 2);
    }

    #[test]
    fn align() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        for (x0, y0, x1, y1) in [(10, 20, 110, 70), (200, 100, 260, 200), (320, 40, 400, 90)] {
            let r = call(
                &mut s,
                "draw_shape",
                json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": x0, "y0": y0, "x1": x1, "y1": y1,
                        "fill": "#FF0000", "stroke": "#000000", "strokeWidth": 10, "object": true }),
            );
            assert_ne!(r["isError"], true, "{r}");
        }
        // Legacy 5.5: strokes aside, everything to x = 10.
        let r = call(
            &mut s,
            "align",
            json!({ "layer": 0, "keyframe": 0, "elements": [0, 1, 2], "op": "align", "edge": "left" }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let doc = s.doc.as_ref().unwrap();
        for i in 0..3 {
            let p = ElementPath {
                timeline: TimelineRef::Scene(0),
                layer: 0,
                keyframe: 0,
                element: vec![i],
            };
            assert_eq!(ide_command::align::bounds(doc, &p).unwrap()[0], 200.0);
        }
    }

    #[test]
    fn transform_menu() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        call(
            &mut s,
            "draw_shape",
            json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": 10, "y0": 20, "x1": 110, "y1": 70,
                    "fill": "#FF0000", "stroke": "#000000", "strokeWidth": 10, "object": true }),
        );
        let p = ElementPath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        };
        // Legacy 5.5: about the centre (60, 45).
        let r = call(
            &mut s,
            "transform",
            json!({ "layer": 0, "keyframe": 0, "elements": [0], "op": "rotate", "degrees": 90 }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let e = ide_command::element(s.doc.as_ref().unwrap(), &p)
            .unwrap()
            .clone();
        assert_eq!(
            ide_command::element_matrix(&e),
            Some([0.0, 1.0, -1.0, 0.0, 105.0, -15.0])
        );
        let r = call(
            &mut s,
            "transform",
            json!({ "layer": 0, "keyframe": 0, "elements": [0], "op": "remove_transform" }),
        );
        assert_ne!(r["isError"], true, "{r}");
        // Back to no matrix at all (legacy 5.5 writes none for the identity).
        let e = ide_command::element(s.doc.as_ref().unwrap(), &p)
            .unwrap()
            .clone();
        assert_eq!(ide_command::element_matrix(&e), None);
    }

    #[test]
    fn timeline_editing() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        call(
            &mut s,
            "draw_shape",
            json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": 10, "y0": 20, "x1": 110, "y1": 70,
                    "fill": "#FF0000" }),
        );
        for args in [
            json!({ "op": "insert_keyframe", "frame": 9 }),
            json!({ "op": "classic_tween", "from": 0 }),
            json!({ "op": "tween_settings", "frame": 0, "ease": 50, "rotate": "clockwise", "rotate_times": 2 }),
            json!({ "op": "label", "frame": 0, "name": "start" }),
        ] {
            let r = call(&mut s, "timeline_frames", args);
            assert_ne!(r["isError"], true, "{r}");
        }
        let r = call(
            &mut s,
            "timeline_layer",
            json!({ "op": "new", "layer": 0, "name": "Top" }),
        );
        let t = r["content"][0]["text"].as_str().unwrap().to_owned();
        assert_eq!(
            t,
            "0: Top [normal] 0+10 (0)\n1: Layer 1 [normal] 0+9 motion \"start\" (1), 9+1 (1)\n"
        );
        let doc = s.doc.as_ref().unwrap();
        let l = doc
            .timeline(&TimelineRef::Scene(0))
            .unwrap()
            .layers
            .as_ref()
            .unwrap();
        let f = l
            .iter()
            .nth(1)
            .unwrap()
            .frames
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap();
        assert_eq!(f.acceleration, Some(-50));
        assert_eq!(f.motion_tween_rotate.as_deref(), Some("clockwise"));
        assert_eq!(f.motion_tween_rotate_times, Some(2));
        assert_eq!(f.key_mode, Some(22017));
        // The tween copied past the end of layer 1.
        let r = call(
            &mut s,
            "timeline_frames",
            json!({ "op": "paste_frames", "layers": [1], "from": 0, "to": 10, "at": 12 }),
        );
        let t = r["content"][0]["text"].as_str().unwrap().to_owned();
        assert!(
            t.ends_with("1: Layer 1 [normal] 0+9 motion \"start\" (1), 9+3 (1), 12+9 motion \"start\" (1), 21+1 (1)\n"),
            "{t}"
        );
    }

    #[test]
    fn library_ops() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        for args in [
            json!({ "op": "new_symbol", "name": "Ball", "type": "graphic" }),
            json!({ "op": "duplicate", "name": "Ball" }),
            json!({ "op": "new_folder", "name": "Parts" }),
            json!({ "op": "move_to_folder", "name": "Ball copy", "to": "Parts" }),
            json!({ "op": "properties", "name": "Ball", "type": "movie clip", "export_for_as": true }),
            json!({ "op": "add_to_stage", "name": "Ball", "layer": 0, "keyframe": 0, "x": 10, "y": 20 }),
        ] {
            let r = call(&mut s, "library", args);
            assert_ne!(r["isError"], true, "{r}");
        }
        let r = call(
            &mut s,
            "library",
            json!({ "op": "rename", "name": "Parts/Ball copy", "to": "Spare" }),
        );
        let t = r["content"][0]["text"].as_str().unwrap();
        assert_eq!(t, "Parts/\nBall (movie clip)\nParts/Spare (graphic)");
        let doc = s.doc.as_ref().unwrap();
        let item = &doc.symbols["LIBRARY/Ball.xml"].item;
        assert_eq!(item.linkage_class_name.as_deref(), Some("Ball"));
    }

    #[test]
    fn distribute_to_layers() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        for x in [10, 150] {
            call(
                &mut s,
                "draw_shape",
                json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": x, "y0": 20, "x1": x + 100, "y1": 70,
                        "fill": "#FF0000", "object": true }),
            );
        }
        let r = call(
            &mut s,
            "distribute_to_layers",
            json!({ "layer": 0, "keyframe": 0, "elements": [0, 1] }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let doc = s.doc.as_ref().unwrap();
        let names: Vec<String> = doc
            .timeline(&TimelineRef::Scene(0))
            .unwrap()
            .layers
            .iter()
            .flat_map(|l| l.iter())
            .map(|l| format!("{} {}", l.name.clone().unwrap(), l.color.clone().unwrap()))
            .collect();
        assert_eq!(
            names,
            ["Layer 1 #4FFF4F", "Layer 2 #9933CC", "Layer 3 #FF800A"]
        );
    }

    #[test]
    fn distort() {
        let mut s = Server::new(None);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        call(
            &mut s,
            "draw_shape",
            json!({ "layer": 0, "keyframe": 0, "kind": "rectangle", "x0": 100, "y0": 120, "x1": 300, "y1": 220,
                    "fill": "#FF0000", "stroke": "#000000", "object": true }),
        );
        let r = call(
            &mut s,
            "distort",
            json!({ "layer": 0, "keyframe": 0, "element": 0,
                    "corners": [[100, 120], [340, 150], [300, 220], [100, 220]] }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let p = ElementPath {
            timeline: TimelineRef::Scene(0),
            layer: 0,
            keyframe: 0,
            element: vec![0],
        };
        let b = ide_command::align::bounds(s.doc.as_ref().unwrap(), &p).unwrap();
        assert_eq!(b, [2000.0, 2400.0, 6800.0, 4400.0]);
    }

    #[test]
    fn session() {
        let mut s = Server::new(None);
        let init = s.handle(&json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } })).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "splashcraft");
        assert!(
            s.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
                .is_none()
        );
        let list = s
            .handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
            .unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().len() >= 10);
        // No document yet: a tool error, not a protocol error.
        assert_eq!(call(&mut s, "document_info", json!({}))["isError"], true);
        call(&mut s, "new_document", json!({ "name": "t.fla" }));
        call(
            &mut s,
            "set_document",
            json!({ "width": 320, "height": 240 }),
        );
        let info = call(&mut s, "document_info", json!({}));
        let text = info["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("\"width\": 320.0") || text.contains("\"width\": 320"),
            "{text}"
        );
        call(&mut s, "undo", json!({}));
        assert_eq!(s.doc.as_ref().unwrap().dom.width(), 550.0);
        let png = call(&mut s, "render_frame", json!({ "scale": 0.1 }));
        assert_eq!(png["content"][0]["mimeType"], "image/png");
        let js = call(
            &mut s,
            "run_jsfl",
            json!({ "script": "fl.trace(fl.getDocumentDOM().width)" }),
        );
        assert_eq!(js["content"][0]["text"], "550\n");
        // A closed pen path with a curve, filled red.
        let r = call(
            &mut s,
            "pen",
            json!({ "layer": 0, "keyframe": 0, "closed": true, "fill": "#FF0000",
                    "anchors": [ { "x": 50, "y": 50 }, { "x": 150, "y": 50, "out": [190, 100] },
                                 { "x": 100, "y": 150 } ] }),
        );
        assert_ne!(r["isError"], true, "{r}");
        let js = call(
            &mut s,
            "run_jsfl",
            json!({ "script": "var e = fl.getDocumentDOM().getTimeline().layers[0].frames[0].elements; fl.trace(e.length + ' ' + e[0].elementType)" }),
        );
        assert_eq!(js["content"][0]["text"], "1 shape\n");
    }

    #[test]
    fn base64_encodes() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
