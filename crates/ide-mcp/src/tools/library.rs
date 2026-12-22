//! The Library.

use crate::*;

impl Server {
    pub(crate) fn tool_list_library(&mut self) -> ToolResult {
        let snap = self.snapshot()?;
        let items: Vec<Value> = snap["items"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|i| json!({ "name": i["name"], "itemType": i["itemType"] }))
                    .collect()
            })
            .unwrap_or_default();
        Ok(json_text(&json!(items)))
    }

    pub(crate) fn tool_library(&mut self, args: &Value) -> ToolResult {
        use ide_command::library as L;
        use ide_command::symbol::Kind;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let st = |k: &str| args.get(k).and_then(Value::as_str);
        let need = |k: &str| st(k).ok_or_else(|| format!("missing argument {k:?}"));
        let doc = self.doc()?;
        let kind = st("type").map(Kind::of);
        let e = |e: ide_command::Error| e.to_string();
        let cmd = match st("op").unwrap_or("") {
            "new_symbol" => {
                L::new_symbol(doc, st("name"), kind.unwrap_or(Kind::MovieClip), now)
                    .map_err(e)?
                    .0
            }
            "duplicate" => L::duplicate(doc, need("name")?, now).map_err(e)?.0,
            "rename" => L::rename(doc, need("name")?, need("to")?, now).map_err(e)?,
            "delete" => L::delete(doc, need("name")?).map_err(e)?,
            "new_folder" => L::new_folder(doc, st("name"), now).map_err(e)?.0,
            "move_to_folder" => {
                let (name, to) = (need("name")?, st("to").unwrap_or(""));
                if L::holds(name, to) {
                    return Err(format!("{name:?} can't go into itself"));
                }
                // Where the name is taken, it becomes "<name> copy", as in the Library panel.
                let (c, _) = L::move_items(doc, to, &[name.to_owned()], false).map_err(e)?;
                c
            }
            "properties" => {
                let name = need("name")?;
                let l = linkage(doc, name, args)?;
                let was = L::symbol_item(doc, name).and_then(|s| s.symbol_type.as_deref());
                let kind = kind.unwrap_or_else(|| Kind::of(was.unwrap_or("")));
                L::set_symbol_properties(doc, name, kind, &l, None, now).map_err(e)?
            }
            "add_to_stage" => {
                let at = (
                    args.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                    args.get("y").and_then(Value::as_f64).unwrap_or(0.0),
                );
                L::add_to_stage(doc, &frame_path(args)?, need("name")?, at)
                    .map_err(e)?
                    .0
            }
            o => return Err(format!("unknown op {o:?}")),
        };
        self.edit("Library", cmd)?;
        let doc = self.doc()?;
        let mut out: Vec<String> = doc
            .dom
            .folders
            .iter()
            .flat_map(|l| l.iter())
            .filter_map(|f| f.name.clone().map(|n| format!("{n}/")))
            .collect();
        out.extend(doc.symbols.values().filter_map(|f| {
            let n = f.item.name.clone()?;
            Some(format!(
                "{n} ({})",
                f.item.symbol_type.as_deref().unwrap_or("movie clip")
            ))
        }));
        Ok(text(out.join("\n")))
    }

    pub(crate) fn tool_import_bitmap(&mut self, args: &Value) -> ToolResult {
        let path = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or("missing path")?;
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        let frame = if args.get("layer").is_some() {
            Some(frame_path(args)?)
        } else {
            None
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (cmd, name) =
            ide_command::import_bitmap(self.doc()?, path, &bytes, now, frame.as_ref())
                .map_err(|e| e.to_string())?;
        self.edit("Import", cmd)?;
        Ok(text(format!("imported as {name}")))
    }
}

/// Symbol `name`'s linkage with what `args` give of it changed.
fn linkage(
    doc: &Document,
    name: &str,
    args: &Value,
) -> Result<ide_command::library::ConvertLinkage, String> {
    use ide_command::library as L;
    let st = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_owned);
    let flag = |k: &str| args.get(k).and_then(Value::as_bool);
    let mut l = L::symbol_linkage(doc, name).ok_or("no such symbol")?;
    let was = l.export_for_as;
    l.export_for_as = flag("export_for_as").unwrap_or(was);
    let given = [
        "export_in_first_frame",
        "identifier",
        "class_name",
        "base_class",
    ]
    .into_iter()
    .find(|k| args.get(k).is_some());
    if !l.export_for_as {
        return match given {
            Some(k) => Err(format!("{k}: only with export_for_as true")),
            None => Ok(l),
        };
    }
    let as2 = (doc.publish_settings.as_ref())
        .is_some_and(|x| ide_command::publish_settings::script(x) < 3);
    if !as2 && args.get("identifier").is_some() {
        return Err("identifier: only in ActionScript 2.0 documents, else class_name".into());
    }
    if !was {
        // (Export in frame 1 is on in the dialog when exporting starts.)
        l.export_in_first_frame = true;
        l.import_for_rs = false;
    }
    if let Some(on) = flag("export_in_first_frame") {
        l.export_in_first_frame = on;
    }
    if let Some(c) = st("class_name") {
        l.class_name = c;
    }
    if let Some(i) = st("identifier") {
        l.identifier = i;
    }
    if let Some(b) = st("base_class") {
        l.base_class = b;
    }
    let plain = name.replace([' ', '/'], "");
    let id = if as2 {
        &mut l.identifier
    } else {
        &mut l.class_name
    };
    if id.is_empty() {
        *id = plain;
    }
    if L::identifier_taken(doc, name, id) {
        return Err(ide_command::Error::IdentifierTaken.to_string());
    }
    Ok(l)
}
