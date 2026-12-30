//! The document itself: files, settings, view, Undo, scripts, Find and Replace.

use crate::*;

impl Server {
    pub(crate) fn tool_open(&mut self, args: &Value) -> ToolResult {
        let p = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or("missing path")?;
        self.open(std::path::Path::new(p))?;
        Ok(text(format!("opened {}", self.name)))
    }

    pub(crate) fn tool_new_document(&mut self, args: &Value) -> ToolResult {
        let n = args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Untitled-1.fla");
        self.doc = Some(Document::new_blank(n));
        self.name = n.to_owned();
        self.path = None;
        self.history = History::default();
        Ok(text(format!("new document {n}")))
    }

    pub(crate) fn tool_save(&mut self, args: &Value) -> ToolResult {
        let path = match args.get("path").and_then(Value::as_str) {
            Some(p) => std::path::PathBuf::from(p),
            None => self.path.clone().ok_or("no file yet: give a path")?,
        };
        let bytes = self.doc()?.save().to_zip(ide_xfl::zip::DosTime::default());
        ide_jsfl::files::write_safely(&path, &bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.path = Some(path.clone());
        Ok(text(format!("saved {}", path.display())))
    }

    pub(crate) fn tool_document_info(&mut self) -> ToolResult {
        let d = self.doc()?;
        let scenes: Vec<Value> = d
            .scenes()
            .enumerate()
            .map(|(i, s)| {
                let layers: Vec<Value> = s
                    .layers
                    .iter()
                    .flat_map(|l| l.iter())
                    .map(|l| json!({ "name": l.name, "type": l.layer_type.clone().unwrap_or_else(|| "normal".into()), "frames": l.frame_count() }))
                    .collect();
                json!({ "index": i, "name": s.name, "frameCount": s.frame_count(), "layers": layers })
            })
            .collect();
        let history: Vec<&str> = self
            .history
            .done()
            .iter()
            .map(|s| s.label.as_str())
            .collect();
        Ok(json_text(&json!({
            "name": self.name, "file": self.path,
            "width": d.dom.width(), "height": d.dom.height(),
            "frameRate": d.dom.frame_rate(), "backgroundColor": d.dom.background_color(),
            "scenes": scenes, "symbols": d.symbols.len(),
            "media": d.dom.media.iter().flat_map(|l| l.iter()).count(),
            "history": history,
        })))
    }

    pub(crate) fn tool_get_element(&mut self, args: &Value) -> ToolResult {
        let tl = self.timeline_json(&timeline_of(args))?;
        let e = &tl["layers"][index(args, "layer")?]["keyframes"][index(args, "keyframe")?]["elements"]
            [index(args, "element")?];
        if e.is_null() {
            return Err("no such element".into());
        }
        Ok(json_text(e))
    }

    pub(crate) fn tool_set_view(&mut self, args: &Value) -> ToolResult {
        let mut v = ide_command::ViewSettings::of(self.doc()?);
        let flag = |k: &str| args.get(k).and_then(Value::as_bool);
        if let Some(b) = flag("gridVisible") {
            v.grid_visible = b;
        }
        if let Some(b) = flag("gridSnap") {
            v.grid_snap = b;
        }
        if let Some(b) = flag("objectsSnap") {
            v.objects_snap = b;
        }
        if let Some(b) = flag("pixelSnap") {
            v.pixel_snap = b;
        }
        if let Some(a) = args.get("gridSpacing").and_then(Value::as_array)
            && let [Some(x), Some(y)] = [a.first(), a.get(1)].map(|v| v.and_then(Value::as_f64))
        {
            v.grid_spacing = (x, y);
        }
        if let Some(c) = args.get("gridColor").and_then(Value::as_str) {
            v.grid_color = c.to_owned();
        }
        let doc = self.doc.as_mut().ok_or("no document is open")?;
        ide_command::apply(doc, &Command::SetView(v.clone())).map_err(|e| e.to_string())?;
        Ok(text(format!("{v:?}")))
    }

    pub(crate) fn tool_set_document(&mut self, args: &Value) -> ToolResult {
        let d = &self.doc()?.dom;
        let s = DocumentSettings {
            width: args
                .get("width")
                .and_then(Value::as_f64)
                .unwrap_or(d.width()),
            height: args
                .get("height")
                .and_then(Value::as_f64)
                .unwrap_or(d.height()),
            frame_rate: args
                .get("frameRate")
                .and_then(Value::as_f64)
                .unwrap_or(d.frame_rate()),
            background_color: args
                .get("backgroundColor")
                .and_then(Value::as_str)
                .map_or_else(|| d.background_color().to_owned(), str::to_owned),
            ..DocumentSettings::of(d)
        };
        self.edit("Document Settings", Command::SetDocument(s))
    }

    pub(crate) fn tool_undo(&mut self) -> ToolResult {
        let doc = self.doc.as_mut().ok_or("no document is open")?;
        Ok(text(
            self.history
                .undo(doc)
                .map_or("nothing to undo".into(), |l| format!("undid {l}")),
        ))
    }

    pub(crate) fn tool_redo(&mut self) -> ToolResult {
        let doc = self.doc.as_mut().ok_or("no document is open")?;
        Ok(text(
            self.history
                .redo(doc)
                .map_or("nothing to redo".into(), |l| format!("redid {l}")),
        ))
    }

    pub(crate) fn tool_find_replace(&mut self, args: &Value) -> ToolResult {
        use ide_command::find::{self, FontStyle, ItemKind, Query, Replacement, Scope};
        let st = |k: &str| args.get(k).and_then(Value::as_str);
        let style = |v: Option<&str>| {
            v.and_then(|v| {
                FontStyle::ALL
                    .into_iter()
                    .find(|s| s.label().eq_ignore_ascii_case(v))
            })
        };
        let what = st("for").unwrap_or("text");
        let find_s = st("find").unwrap_or_default().to_owned();
        let query = match what {
            "text" => Query::Text(find::TextQuery {
                find: find_s,
                whole_word: args
                    .get("whole_word")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                match_case: args
                    .get("match_case")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                regex: args.get("regex").and_then(Value::as_bool).unwrap_or(false),
                ..Default::default()
            }),
            "font" => Query::Font(find::FontQuery {
                family: st("family").map(str::to_owned),
                style: style(st("style")),
                size: args.get("sizeMin").and_then(Value::as_f64).map(|lo| {
                    (
                        lo,
                        args.get("sizeMax").and_then(Value::as_f64).unwrap_or(lo),
                    )
                }),
            }),
            "color" => Query::Color(find::ColorQuery {
                color: find_s,
                text: true,
                fills: true,
                strokes: true,
            }),
            k => Query::Item(
                match k {
                    "symbol" => ItemKind::Symbol,
                    "sound" => ItemKind::Sound,
                    "video" => ItemKind::Video,
                    "bitmap" => ItemKind::Bitmap,
                    _ => return Err(format!("unknown for {k:?}")),
                },
                find_s,
            ),
        };
        let scope = args
            .get("scene")
            .and_then(Value::as_u64)
            .map_or(Scope::Document, |i| Scope::Scene(i as usize));
        let doc = self.doc()?;
        let fonts = self.fonts.clone();
        let rows_text = |rows: &[find::Found]| {
            rows.iter()
                .map(|r| format!("{}\t{}\t{}", r.location, r.matched, r.kind))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let Some(rep) = args.get("replace") else {
            let rows = find::find(doc, scope, &query, fonts.as_deref())?;
            if rows.is_empty() {
                return Ok(text("No items found."));
            }
            return Ok(text(format!(
                "{}\n{}",
                find::found_status(rows.len()),
                rows_text(&rows)
            )));
        };
        let with = match (&query, rep) {
            (Query::Font(_), Value::Object(o)) => Replacement::Font(find::FontChange {
                family: o.get("family").and_then(Value::as_str).map(str::to_owned),
                style: style(o.get("style").and_then(Value::as_str)),
                size: o.get("size").and_then(Value::as_f64),
            }),
            (Query::Text(_), Value::String(v)) => Replacement::Text(v.clone()),
            (Query::Color(_), Value::String(v)) => Replacement::Color(v.clone()),
            (Query::Item(..), Value::String(v)) => Replacement::Item(v.clone()),
            _ => return Err("replace: a string (an object for a font)".into()),
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (cmd, rows) = find::replace_all(doc, scope, &query, &with, fonts.as_deref(), now)?;
        if rows.is_empty() {
            return Ok(text("No items found."));
        }
        self.edit("Replace All", cmd)?;
        Ok(text(format!(
            "{}\n{}",
            find::replaced_status(rows.len()),
            rows_text(&rows)
        )))
    }

    pub(crate) fn tool_run_jsfl(&mut self, args: &Value) -> ToolResult {
        let script = args
            .get("script")
            .and_then(Value::as_str)
            .ok_or("missing script")?;
        // With its file, for `document.path`, `save`, `revert` and `publish`.
        let uri =
            (self.path.as_ref()).map(|p| ide_jsfl::publishing::path_to_uri(&p.to_string_lossy()));
        let open = self
            .doc
            .clone()
            .map(|d| (self.name.clone(), d, uri))
            .into_iter()
            .collect();
        let host: Box<dyn ide_jsfl::Host> = match &self.publish_options {
            Some(o) => Box::new(ide_jsfl::LocalFilesWith(o.clone(), None)),
            None => Box::new(ide_jsfl::LocalFiles),
        };
        let mut r = ide_jsfl::run_with_files(script, host, self.fonts.clone(), open);
        // One undoable step per call that changed the document (already applied to
        // the script's copy, which becomes the document).
        // (By its place: the script may have saved it under another name.)
        if self.doc.is_some()
            && let Some(Some(d)) = r.given.first_mut().map(Option::take)
        {
            self.doc = Some(d);
            if let Some(Some((uri, _))) = r.saved.first() {
                let path = std::path::PathBuf::from(ide_jsfl::uri_to_path(uri));
                if let Some(n) = path.file_name() {
                    self.name = n.to_string_lossy().into_owned();
                }
                self.path = Some(path);
            }
            for st in std::mem::take(&mut r.steps) {
                if st.index != 0 {
                    continue;
                }
                self.history.push(ide_command::Step {
                    label: st.label,
                    command: st.command,
                    inverse: st.inverse,
                    jsfl: st.jsfl,
                    before: None,
                    after: None,
                });
            }
        }
        match r.error {
            None => Ok(text(r.output)),
            Some(e) => Err(format!("{}{e}", r.output)),
        }
    }
}
