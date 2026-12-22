//! SplashCraft's JSFL extensions for panels legacy 5.5's JSFL had no calls for: the Behaviors
//! panel's definitions and the script text edits it
//! makes (`ide_command::behaviors`). The prelude decides whose script it is (the selected instance,
//! else the current frame) and sets it through the ordinary `actionScript` setters.

use boa_engine::{Context, JsResult, JsString, JsValue};
use ide_command::behaviors::{self as bh, Definition};
use serde_json::{Value, json};

use crate::{arg_string, with_state};

/// The behavior definitions: the settings folder's `Behaviors` folder (as the app's panel
/// lists them), else SplashCraft's built-in ones; by category, then name.
fn definitions() -> Vec<Definition> {
    let mut defs: Vec<Definition> = with_state(|s| {
        let dir = format!("{}Behaviors/", s.host.config_uri()?);
        let names = s.host.list_folder(&dir)?;
        Some(
            names
                .into_iter()
                .filter(|(n, folder)| !folder && n.to_ascii_lowercase().ends_with(".xml"))
                .filter_map(|(n, _)| s.host.read(&format!("{dir}{n}")))
                .filter_map(|b| bh::parse_definition(&String::from_utf8_lossy(&b)))
                .collect(),
        )
    })
    .flatten()
    .unwrap_or_default();
    if defs.is_empty() {
        defs = bh::built_in();
    }
    defs.sort_by(|a, b| (&a.category, &a.name).cmp(&(&b.category, &b.name)));
    defs
}

fn find<'a>(defs: &'a [Definition], name: &str) -> Option<&'a Definition> {
    defs.iter()
        .find(|d| d.name.eq_ignore_ascii_case(name) || d.marker().is_some_and(|m| m == name))
}

/// A handler event from a script's argument: "release", "On Release", "keyPress \"a\"", or `{key:
/// "a"}` / `{key: "Left"}` for On Key Press (a named key written as legacy 5.5's Keypress dialog
/// writes it).
fn event_of(v: &Value) -> Result<String, String> {
    if let Some(k) = v.get("key").and_then(Value::as_str) {
        let key = if k.chars().count() == 1 {
            k.to_owned()
        } else {
            let name = bh::KEY_NAMES
                .iter()
                .find(|n| n.eq_ignore_ascii_case(k))
                .ok_or_else(|| format!("unknown key {k:?}"))?;
            bh::key_name(name)
        };
        return Ok(bh::key_press_event(&key));
    }
    let s = v
        .as_str()
        .ok_or("event: a name such as \"release\", or {key: \"a\"}")?;
    if bh::is_key_press(s) {
        return Ok(s.to_owned());
    }
    if let Some(e) = bh::event_of(s) {
        return Ok(e.to_owned());
    }
    bh::EVENTS
        .iter()
        .find(|(_, e)| e.eq_ignore_ascii_case(s))
        .map(|(_, e)| (*e).to_owned())
        .ok_or_else(|| format!("unknown event {s:?}"))
}

/// `__behavior(op, json)`: one Behaviors panel edit on a script's text; the result as JSON
/// (`{script}` for edits, the list for `list`, `{error}` when it can't be done).
pub fn host_behavior(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = arg_string(args, 0, ctx)?;
    let req: Value = serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or(Value::Null);
    let r = match behavior(&op, &req) {
        Ok(v) => v,
        Err(e) => json!({ "error": e }),
    };
    Ok(JsValue::from(JsString::from(r.to_string().as_str())))
}

fn behavior(op: &str, req: &Value) -> Result<Value, String> {
    let defs = definitions();
    let script = req["script"].as_str().unwrap_or_default();
    let found = bh::parse(script);
    let index = |k: &str| -> Result<usize, String> {
        let i = req[k].as_u64().ok_or("behavior index: a number")? as usize;
        (i < found.len())
            .then_some(i)
            .ok_or_else(|| format!("no behavior {i} (there are {})", found.len()))
    };
    let values = |d: &Definition| {
        let given = &req["values"];
        let mut out: Vec<(String, String)> = Vec::new();
        for (id, default) in &d.properties {
            let v = match given.get(id) {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Null) | None => default.clone(),
                Some(v) => Some(v.to_string()),
            };
            if let Some(v) = v {
                out.push((id.clone(), v));
            }
        }
        out
    };
    Ok(match op {
        "definitions" => Value::Array(
            defs.iter()
                .filter(|d| !d.screen_only)
                .map(|d| {
                    json!({
                        "name": d.name,
                        "category": d.category,
                        "appliesTo": d.class,
                        "defaultEvent": d.default_event.as_deref().and_then(bh::event_of),
                        "properties": d.properties.iter().map(|(id, v)| json!({"id": id, "default": v})).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        ),
        "list" => Value::Array(
            found
                .iter()
                .map(|f| {
                    let def = defs.iter().find(|d| d.marker().as_deref() == Some(f.marker.as_str()));
                    let text = &script[f.range.0..f.range.1];
                    json!({
                        "name": def.map_or_else(|| f.marker.trim_start_matches("//").trim_end_matches(" Behavior").to_owned(), |d| d.name.clone()),
                        "event": f.event,
                        "eventLabel": f.event.as_deref().map(bh::label_of),
                        "values": def.and_then(|d| d.values_of(text)).map(|vs| {
                            vs.into_iter().map(|(k, v)| (k, Value::String(v))).collect::<serde_json::Map<_, _>>()
                        }),
                    })
                })
                .collect(),
        ),
        "add" => {
            let name = req["name"].as_str().unwrap_or_default();
            let d = find(&defs, name).ok_or_else(|| format!("no behavior named {name:?}"))?;
            let what = req["what"].as_str().unwrap_or("frame");
            if !d.applies_to(what) {
                return Err(format!("{:?} can't be added to a {what}", d.name));
            }
            let vs = values(d);
            let text = d.expand(&|id| vs.iter().find(|(k, _)| k == id).map(|x| x.1.clone()));
            let event = if what == "frame" {
                None
            } else if req["event"].is_null() {
                Some(
                    d.default_event
                        .as_deref()
                        .and_then(bh::event_of)
                        .unwrap_or("release")
                        .to_owned(),
                )
            } else {
                Some(event_of(&req["event"])?)
            };
            json!({ "script": bh::add(script, event.as_deref(), &text) })
        }
        "remove" => json!({ "script": bh::remove(script, &found[index("index")?]) }),
        "setEvent" => {
            let f = &found[index("index")?];
            if f.event.is_none() {
                return Err("a frame's behavior has no event".into());
            }
            json!({ "script": bh::set_event(script, f, &event_of(&req["event"])?) })
        }
        "move" => {
            let i = index("index")?;
            let j = if req["down"].as_bool().unwrap_or(true) {
                i + 1
            } else {
                i.checked_sub(1).ok_or("the first behavior can't move up")?
            };
            let s = bh::swap(script, i, j)
                .ok_or("behaviors move only within their handler")?;
            json!({ "script": s })
        }
        "edit" => {
            let f = &found[index("index")?];
            let d = defs
                .iter()
                .find(|d| d.marker().as_deref() == Some(f.marker.as_str()))
                .ok_or("its definition isn't installed")?;
            // Unchanged values as they are now, the rest as given.
            let now = d.values_of(&script[f.range.0..f.range.1]).unwrap_or_default();
            let given = &req["values"];
            let vs: Vec<(String, String)> = d
                .properties
                .iter()
                .filter_map(|(id, default)| {
                    let v = match given.get(id) {
                        Some(Value::String(s)) => Some(s.clone()),
                        Some(Value::Null) | None => now
                            .iter()
                            .find(|(k, _)| k == id)
                            .map(|x| x.1.clone())
                            .or_else(|| default.clone()),
                        Some(v) => Some(v.to_string()),
                    };
                    v.map(|v| (id.clone(), v))
                })
                .collect();
            let text = d.expand(&|id| vs.iter().find(|(k, _)| k == id).map(|x| x.1.clone()));
            json!({ "script": bh::replace(script, f, &text) })
        }
        o => return Err(format!("unknown behavior op {o}")),
    })
}

/// Brush and eraser tip names.
const SHAPES: [&str; 9] = [
    "round", "tallOval", "wideOval", "square", "tallRect", "wideRect", "slant1", "slant2", "slant3",
];
const ERASE: [&str; 5] = ["normal", "fills", "lines", "selectedFills", "inside"];
const GAPS: [&str; 4] = ["none", "small", "medium", "large"];

fn shape_name(s: ide_geom::ops::BrushShape) -> &'static str {
    let i = ide_geom::ops::BrushShape::ALL
        .iter()
        .position(|x| *x == s)
        .unwrap_or(0);
    SHAPES[i]
}

fn shape_of(v: &str) -> Option<ide_geom::ops::BrushShape> {
    let i = SHAPES.iter().position(|n| n.eq_ignore_ascii_case(v))?;
    Some(ide_geom::ops::BrushShape::ALL[i])
}

fn erase_of(i: usize) -> ide_geom::ops::EraseMode {
    use ide_geom::ops::EraseMode as E;
    [E::Normal, E::Fills, E::Lines, E::SelectedFills, E::Inside][i.min(4)]
}

fn gap_of(i: usize) -> ide_command::GapSize {
    use ide_command::GapSize as G;
    [G::None, G::Small, G::Medium, G::Large][i.min(3)]
}

/// `__toolOption(name, value)`: one of the Tools panel's options (`fl.tools.brushSize` …,
/// `fl.selectTool`); with a value it is set first. The value as JSON, or `{error}`.
pub fn host_tool_option(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let name = arg_string(args, 0, ctx)?;
    let v: Value = serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or(Value::Null);
    let r = with_state(|s| tool_option(&mut s.toolbar.tools, &name, &v))
        .unwrap_or_else(|| Err("no tools".into()));
    let out = r.unwrap_or_else(|e| json!({ "error": e }));
    Ok(JsValue::from(JsString::from(out.to_string().as_str())))
}

/// `__appSetting(name, value)`: one of the app's settings (`fl.packagePaths` …); `value`
/// null reads it. Returns the value, or `{error}`.
pub fn host_app_setting(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let name = arg_string(args, 0, ctx)?;
    let v: Value = serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or(Value::Null);
    let r = with_state(|s| app_setting(&mut s.toolbar.app, &name, &v))
        .unwrap_or_else(|| Err("no app".into()));
    let out = r.unwrap_or_else(|e| json!({ "error": e }));
    Ok(JsValue::from(JsString::from(out.to_string().as_str())))
}

fn app_setting(a: &mut crate::edit::AppSettings, name: &str, v: &Value) -> Result<Value, String> {
    let set = !v.is_null();
    let text = |slot: &mut String| {
        if set {
            *slot = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
        }
        json!(slot)
    };
    let size = |slot: &mut u32| -> Result<Value, String> {
        if set {
            *slot = v
                .as_f64()
                .filter(|n| *n >= 0.0)
                .ok_or("a size of 0 or more")? as u32;
        }
        Ok(json!(*slot))
    };
    Ok(match name {
        "contactSensitiveSelection" => {
            if set {
                a.contact_sensitive = v.as_bool().unwrap_or(false);
            }
            json!(a.contact_sensitive)
        }
        "packagePaths" => text(&mut a.as2_class_path),
        "sourcePath" => text(&mut a.as3_source_path),
        "libraryPath" => text(&mut a.as3_library_path),
        "externalLibraryPath" => text(&mut a.as3_external_library_path),
        "flexSDKPath" => text(&mut a.flex_sdk_path),
        "publishCacheEnabled" => {
            if set {
                a.publish_cache.0 = v.as_bool().unwrap_or(false);
            }
            json!(a.publish_cache.0)
        }
        "publishCacheDiskSizeMax" => size(&mut a.publish_cache.1)?,
        "publishCacheMemorySizeMax" => size(&mut a.publish_cache.2)?,
        "publishCacheMemoryEntrySizeLimit" => size(&mut a.publish_cache.3)?,
        "mruRecentFileList" => json!(a.recent_files),
        "scriptAssist" => {
            if set {
                a.script_assist = v.as_bool().unwrap_or(false);
            }
            json!(a.script_assist)
        }
        "createNewTemplateList" => json!(a.template_categories),
        // Whether a Test Movie window was open; they close (closeAllPlayerDocuments).
        "closePlayers" => {
            let was = a.players_open;
            a.players_open = false;
            json!(was)
        }
        _ => return Err(format!("unknown setting {name}")),
    })
}

fn tool_option(t: &mut crate::edit::ToolOptions, name: &str, v: &Value) -> Result<Value, String> {
    let set = !v.is_null();
    let num = |v: &Value| {
        v.as_f64()
            .filter(|n| (1.0..=200.0).contains(n))
            .ok_or("a size of 1 to 200 pixels")
    };
    let pick = |names: &[&str], v: &Value| -> Result<usize, String> {
        let s = v.as_str().unwrap_or_default();
        names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(s))
            .ok_or_else(|| format!("one of {}", names.join(", ")))
    };
    Ok(match name {
        "tool" => {
            if set {
                let s = v.as_str().unwrap_or_default();
                let n = crate::edit::TOOL_NAMES
                    .iter()
                    .find(|n| n.eq_ignore_ascii_case(s))
                    .ok_or_else(|| format!("unknown tool {s:?}"))?;
                t.tool = Some((*n).to_owned());
            }
            json!(t.tool.as_deref().unwrap_or("arrow"))
        }
        "brushSize" => {
            if set {
                t.brush_size = num(v)?;
            }
            json!(t.brush_size)
        }
        // document.getAlignToDocument / setAlignToDocument: the Align panel's To stage.
        "alignToStage" => {
            if set {
                t.align_to_stage = v.as_bool().unwrap_or(false);
            }
            json!(t.align_to_stage)
        }
        // document.zoomFactor: the window's zoom, 4% to 2000% as View ▸ Magnification.
        "zoomFactor" => {
            if set {
                t.zoom = v
                    .as_f64()
                    .filter(|z| (0.04..=20.0).contains(z))
                    .ok_or("a zoom of 0.04 to 20")?;
            }
            json!(t.zoom)
        }
        "eraserSize" => {
            if set {
                t.eraser_size = num(v)?;
            }
            json!(t.eraser_size)
        }
        "brushShape" | "eraserShape" => {
            let slot = if name == "brushShape" {
                &mut t.brush_shape
            } else {
                &mut t.eraser_shape
            };
            if set {
                *slot = shape_of(v.as_str().unwrap_or_default())
                    .ok_or_else(|| format!("one of {}", SHAPES.join(", ")))?;
            }
            json!(shape_name(*slot))
        }
        "eraserMode" => {
            if set {
                t.eraser_mode = erase_of(pick(&ERASE, v)?);
            }
            let i = (0..5).find(|&i| erase_of(i) == t.eraser_mode).unwrap_or(0);
            json!(ERASE[i])
        }
        "gapSize" => {
            if set {
                t.gap_size = gap_of(pick(&GAPS, v)?);
            }
            let i = (0..4).find(|&i| gap_of(i) == t.gap_size).unwrap_or(0);
            json!(GAPS[i])
        }
        "lockFill" => {
            if set {
                t.lock_fill = v.as_bool().unwrap_or(false);
            }
            json!(t.lock_fill)
        }
        "lassoPolygonMode" => {
            if set {
                t.lasso_polygon = v.as_bool().unwrap_or(false);
            }
            json!(t.lasso_polygon)
        }
        // {cornerRadius: n or [tl, tr, br, bl], lockCorners, startAngle, endAngle,
        // innerRadius, closePath}: the primitive tools' (primitiveOptions) or the Rectangle
        // and Oval tools' own (shapeOptions); a partial object changes those given.
        "primitiveOptions" | "shapeOptions" => {
            let o = if name == "primitiveOptions" {
                &mut t.primitive
            } else {
                &mut t.shape_options
            };
            if set {
                let mut n = *o;
                let num = |k: &str| v.get(k).and_then(Value::as_f64);
                if let Some(l) = v.get("lockCorners").and_then(Value::as_bool) {
                    n.lock = l;
                }
                match v.get("cornerRadius") {
                    Some(Value::Array(rs)) => {
                        for (k, r) in rs.iter().take(4).enumerate() {
                            n.radii[k] = r.as_f64().ok_or("cornerRadius: numbers")?;
                        }
                        if v.get("lockCorners").is_none() {
                            n.lock = n.radii.iter().all(|r| *r == n.radii[0]);
                        }
                    }
                    Some(r) => n.radii = [r.as_f64().ok_or("cornerRadius: a number")?; 4],
                    None => {}
                }
                if n.radii.iter().any(|r| r.abs() > 999.0) {
                    return Err("cornerRadius: −999 to 999".into());
                }
                if let Some(a) = num("startAngle") {
                    n.start = a.rem_euclid(360.0);
                }
                if let Some(a) = num("endAngle") {
                    n.end = a.rem_euclid(360.0);
                }
                if let Some(r) = num("innerRadius") {
                    if !(0.0..=99.0).contains(&r) {
                        return Err("innerRadius: 0 to 99".into());
                    }
                    n.inner = r;
                }
                if let Some(c) = v.get("closePath").and_then(Value::as_bool) {
                    n.close = c;
                }
                *o = n;
            }
            json!({
                "cornerRadius": o.radii,
                "lockCorners": o.lock,
                "startAngle": o.start,
                "endAngle": o.end,
                "innerRadius": o.inner,
                "closePath": o.close,
            })
        }
        // {style: "polygon" | "star", sides, starPointSize}.
        "polystarOptions" => {
            if set {
                if let Some(n) = v.get("sides").and_then(Value::as_f64) {
                    if !(3.0..=32.0).contains(&n) {
                        return Err("sides: 3 to 32".into());
                    }
                    t.polystar_sides = n as u32;
                }
                let size = v.get("starPointSize").and_then(Value::as_f64);
                if size.is_some_and(|k| !(0.0..=1.0).contains(&k)) {
                    return Err("starPointSize: 0 to 1".into());
                }
                match v.get("style").and_then(Value::as_str) {
                    Some("polygon") => t.polystar_star = None,
                    Some("star") => t.polystar_star = Some(size.or(t.polystar_star).unwrap_or(0.5)),
                    Some(o) => return Err(format!("style: polygon or star, not {o:?}")),
                    None => {
                        if let (Some(k), Some(_)) = (size, t.polystar_star) {
                            t.polystar_star = Some(k);
                        }
                    }
                }
            }
            json!({
                "style": if t.polystar_star.is_some() { "star" } else { "polygon" },
                "sides": t.polystar_sides,
                "starPointSize": t.polystar_star.unwrap_or(0.5),
            })
        }
        o => return Err(format!("unknown tool option {o}")),
    })
}
