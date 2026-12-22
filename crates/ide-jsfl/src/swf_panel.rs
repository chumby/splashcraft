//! Window SWF panels (`fl.swfPanels`, `fl.getSwfPanel`, `swfPanel.call` and `setFocus`), as legacy
//! 5.5 reports them:
//!
//! - The panels are the SWFs in the configuration's `WindowSWF` folder. Each one's `name`
//!   is its localized name from that folder's `names.xml` (`<name source="Project"
//!   target="…"/>`, by file name without ".swf"), or the file name; `path` is the SWF's
//!   platform path ("/Users/…/WindowSWF/Project.swf"). Both are read-only.
//! - `getSwfPanel(name)` matches the localized name, `getSwfPanel(name, false)` the file
//!   name, case and all; no match is `null`. Each call makes a new object.
//! - `call(function, args…)` calls the panel's `ExternalInterface.addCallback` function;
//!   with none (or the panel not running) it returns `undefined`. `setFocus()` returns
//!   `undefined`.
//!
//! Legacy 5.5 lists a panel once it has been opened, in the order they were opened (both of its own
//! panels were listed in the probe). SplashCraft lists every SWF in the folder: `names.xml`'s order
//! first, the others by name.

use boa_engine::{Context, JsResult, JsString, JsValue};

use crate::{arg_string, with_state};

/// A Window SWF panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    /// Its localized name (`names.xml`'s target), or its file name without ".swf".
    pub name: String,
    /// Its file name without ".swf" (the "English" name).
    pub file: String,
    /// The SWF's platform path.
    pub path: String,
}

/// The panels in `config` (a `file:///` URI ending in "/") through `host`.
pub fn panels(host: &mut dyn crate::Host, config: &str) -> Vec<Panel> {
    let dir = format!("{config}WindowSWF/");
    let Some(entries) = host.list_folder(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .into_iter()
        .filter(|(n, folder)| !folder && n.to_ascii_lowercase().ends_with(".swf"))
        .map(|(n, _)| n[..n.len() - 4].to_owned())
        .collect();
    files.sort();
    let names: Vec<(String, String)> = host
        .read(&format!("{dir}names.xml"))
        .and_then(|b| {
            let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b).to_vec();
            ide_xfl::xml::parse(&b).ok()
        })
        .map(|x| {
            x.children_named("name")
                .filter_map(|n| Some((n.attr("source")?.to_owned(), n.attr("target")?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let mut order: Vec<String> = names
        .iter()
        .map(|(s, _)| s.clone())
        .filter(|s| files.contains(s))
        .collect();
    let rest: Vec<String> = files
        .iter()
        .filter(|f| !order.contains(f))
        .cloned()
        .collect();
    order.extend(rest);
    order
        .into_iter()
        .map(|file| Panel {
            name: names
                .iter()
                .find(|(s, _)| *s == file)
                .map_or_else(|| file.clone(), |(_, t)| t.clone()),
            path: crate::uri_to_path(&format!("{dir}{file}.swf")),
            file,
        })
        .collect()
}

/// `__swfPanels()`: the panels as JSON `[{name, file, path}]`.
pub fn host_swf_panels(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let list = with_state(|s| {
        let config = s.host.config_uri()?;
        Some(panels(s.host.as_mut(), &config))
    })
    .flatten()
    .unwrap_or_default();
    let v: Vec<serde_json::Value> = list
        .iter()
        .map(|p| serde_json::json!({ "name": p.name, "file": p.file, "path": p.path }))
        .collect();
    Ok(JsValue::from(JsString::from(
        serde_json::Value::Array(v).to_string().as_str(),
    )))
}

/// `__swfPanelCall(path, json)`: `json` is `[function, args…]`; the result as JSON
/// (`undefined` when there was none).
pub fn host_swf_panel_call(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let path = arg_string(args, 0, ctx)?;
    let list: Vec<serde_json::Value> =
        serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or_default();
    let Some((f, rest)) = list.split_first() else {
        return Ok(JsValue::undefined());
    };
    let name = f.as_str().map_or_else(|| f.to_string(), str::to_owned);
    // The host is taken out of the state for the call: the panel may run JSFL of its own
    // (MMExecute) on this thread, which needs the state free.
    let Some(mut host) = with_state(|s| std::mem::replace(&mut s.host, crate::default_host()))
    else {
        return Ok(JsValue::undefined());
    };
    let r = host.swf_panel_call(&path, &name, rest);
    with_state(|s| s.host = host);
    Ok(match r {
        Some(v) => JsValue::from(JsString::from(v.to_string().as_str())),
        None => JsValue::undefined(),
    })
}

/// `__swfPanelFocus(path)`.
pub fn host_swf_panel_focus(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let path = arg_string(args, 0, ctx)?;
    if let Some(mut host) = with_state(|s| std::mem::replace(&mut s.host, crate::default_host())) {
        host.swf_panel_focus(&path);
        with_state(|s| s.host = host);
    }
    Ok(JsValue::undefined())
}
