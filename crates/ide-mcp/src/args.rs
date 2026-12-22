//! A call's arguments against the tool's schema and the open document, before the tool runs:
//! one that is unknown, of the wrong type, out of range or names something that isn't there is
//! the call's error, and the document stays as it is.

use std::sync::LazyLock;

use crate::*;

static TOOLS: LazyLock<Value> = LazyLock::new(tool_list);

/// Pixels, degrees and factors no document has (a shape's coordinates end at 419 430 px).
const FARTHEST: f64 = 1e5;

/// The arguments each operation of a tool with an `op` takes, besides the timeline's. Tools
/// that aren't here say in their schema what they take.
const PER_OP: &[(&str, &[(&str, &str)])] = &[
    (
        "library",
        &[
            ("new_symbol", "name type"),
            ("duplicate", "name"),
            ("rename", "name to"),
            ("delete", "name"),
            ("new_folder", "name"),
            ("move_to_folder", "name to"),
            (
                "properties",
                "name type export_for_as export_in_first_frame identifier class_name base_class",
            ),
            ("add_to_stage", "name scene symbol layer keyframe x y"),
        ],
    ),
    (
        "timeline_layer",
        &[
            ("new", "scene symbol layer above kind name"),
            ("delete", "scene symbol layer"),
            ("duplicate", "scene symbol layer"),
            ("move", "scene symbol layer to above"),
            (
                "set",
                "scene symbol layer name visible locked outline color type",
            ),
        ],
    ),
    (
        "timeline_frames",
        &[
            ("insert_frames", "scene symbol layers n at"),
            ("insert_keyframe", "scene symbol layers frame"),
            ("insert_blank_keyframe", "scene symbol layers frame"),
            ("remove_frames", "scene symbol layers from to"),
            ("clear_keyframes", "scene symbol layers from to"),
            ("clear_frames", "scene symbol layers from to"),
            ("cut_frames", "scene symbol layers from to"),
            ("convert_to_keyframes", "scene symbol layers from to"),
            ("convert_to_blank_keyframes", "scene symbol layers from to"),
            ("reverse", "scene symbol layers from to"),
            ("classic_tween", "scene symbol layers from to"),
            ("shape_tween", "scene symbol layers from to"),
            ("remove_tween", "scene symbol layers from to"),
            ("label", "scene symbol layers frame name label_type"),
            (
                "tween_settings",
                "scene symbol layers frame ease rotate rotate_times scale sync snap orient blend",
            ),
            (
                "paste_frames",
                "scene symbol layers from to at paste_to target",
            ),
            ("script", "scene symbol layers frame text"),
        ],
    ),
];

/// The arguments operation `op` of tool `name` takes, where its schema lists several's.
pub(crate) fn takes(name: &str, op: &str) -> Option<&'static str> {
    let (_, ops) = PER_OP.iter().find(|(t, _)| *t == name)?;
    ops.iter().find(|(o, _)| *o == op).map(|(_, takes)| *takes)
}

/// `args` as tool `name` gets them: without nulls, whole numbers as integers.
pub(crate) fn checked(doc: Option<&Document>, name: &str, args: &Value) -> Result<Value, String> {
    let Some(schema) = (TOOLS["tools"].as_array().into_iter().flatten())
        .find(|t| t["name"] == name)
        .map(|t| &t["inputSchema"])
    else {
        return Err(format!("unknown tool {name:?}"));
    };
    let args = match args {
        Value::Null => json!({}),
        a => value("arguments", a, schema)?,
    };
    if let Some(op) = args["op"].as_str()
        && let Some(takes) = takes(name, op)
        && let Some(k) = (args.as_object().into_iter().flatten())
            .map(|(k, _)| k)
            .find(|k| *k != "op" && !takes.split(' ').any(|t| t == *k))
    {
        return Err(format!("{op} takes no {k:?}, only: {takes}"));
    }
    let has = |k: &str| args.get(k).is_some();
    if schema["properties"].get("y").is_some() && has("x") != has("y") {
        return Err("x and y go together".into());
    }
    if name == "find_replace" && args["for"] == "color" {
        for k in ["find", "replace"] {
            if args
                .get(k)
                .is_some_and(|v| !v.as_str().is_some_and(is_color))
            {
                return Err(format!("{k}: a colour as #RRGGBB, not {}", args[k]));
            }
        }
    }
    if let Some(doc) = doc
        && !matches!(name, "open" | "new_document")
    {
        places(doc, name, &args, schema)?;
    }
    Ok(args)
}

/// `v` as `schema` describes it, named `what` in errors.
fn value(what: &str, v: &Value, schema: &Value) -> Result<Value, String> {
    let want = |t: &str| Err(format!("{what}: {t}, not {v}"));
    let range = |least: f64, most: f64| {
        (
            schema["minimum"].as_f64().unwrap_or(least),
            schema["maximum"].as_f64().unwrap_or(most),
        )
    };
    let out = match schema["type"].as_str() {
        Some("integer") => {
            let Some(n) = v.as_f64().filter(|n| n.fract() == 0.0) else {
                return want("a whole number");
            };
            let (a, b) = range(0.0, f64::from(u16::MAX));
            if !(a..=b).contains(&n) {
                return Err(format!("{what}: between {a} and {b}, not {v}"));
            }
            json!(n as i64)
        }
        Some("number") => {
            let Some(n) = v.as_f64() else {
                return want("a number");
            };
            let (a, b) = range(-FARTHEST, FARTHEST);
            if !(a..=b).contains(&n) {
                return Err(format!("{what}: between {a} and {b}, not {v}"));
            }
            v.clone()
        }
        Some("boolean") if !v.is_boolean() => return want("true or false"),
        Some("string") => {
            let Some(s) = v.as_str() else {
                return want("a text");
            };
            let color = matches!(
                what.rsplit('.').next(),
                Some("fill" | "stroke" | "color" | "backgroundColor" | "gridColor")
            );
            if color && !is_color(s) {
                return want("a colour as #RRGGBB");
            }
            v.clone()
        }
        Some("array") => {
            let Some(list) = v.as_array() else {
                return want("a list");
            };
            let n = |k: &str, d: usize| schema[k].as_u64().map_or(d, |n| n as usize);
            let (a, b) = (n("minItems", 0), n("maxItems", usize::MAX));
            if list.len() < a || list.len() > b {
                return Err(match a == b {
                    true => format!("{what}: {a} items, not {}", list.len()),
                    false => format!("{what}: at least {a} items, not {}", list.len()),
                });
            }
            let item = |(i, x)| value(&format!("{what}[{i}]"), x, &schema["items"]);
            Value::Array(
                list.iter()
                    .enumerate()
                    .map(item)
                    .collect::<Result<_, _>>()?,
            )
        }
        Some("object") => {
            let Some(map) = v.as_object() else {
                return want("an object");
            };
            // The arguments themselves aren't named in front of each.
            let of = |k: &str| match what {
                "arguments" => k.to_owned(),
                _ => format!("{what}.{k}"),
            };
            if what.ends_with("gradient") {
                stops(what, &map.get("stops").cloned().unwrap_or_default())?;
            }
            let mut out = serde_json::Map::new();
            let known = schema["properties"].as_object();
            for (k, x) in map.iter().filter(|(_, x)| !x.is_null()) {
                let Some(s) = known.and_then(|p| p.get(k)) else {
                    let names: Vec<_> = known.into_iter().flat_map(|p| p.keys().cloned()).collect();
                    return Err(match names.is_empty() {
                        true => format!("unknown argument {:?}: there are none", of(k)),
                        false => {
                            format!("unknown argument {:?}, only: {}", of(k), names.join(", "))
                        }
                    });
                };
                out.insert(k.clone(), value(&of(k), x, s)?);
            }
            for k in schema["required"].as_array().into_iter().flatten() {
                let k = k.as_str().unwrap_or_default();
                if !out.contains_key(k) {
                    return Err(format!("missing argument {:?}", of(k)));
                }
            }
            Value::Object(out)
        }
        _ => v.clone(),
    };
    if let Some(list) = schema["enum"].as_array()
        && !list.contains(v)
    {
        let list: Vec<_> = list.iter().map(Value::to_string).collect();
        return Err(format!("{what}: one of {}, not {v}", list.join(", ")));
    }
    Ok(out)
}

/// A gradient's stops: `[position 0–1, "#RRGGBB", alpha 0–1]`, the alpha left out for 1.
fn stops(what: &str, list: &Value) -> Result<(), String> {
    let part = |v: &Value| v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n));
    for s in list.as_array().into_iter().flatten() {
        let ok = part(&s[0])
            && s[1].as_str().is_some_and(is_color)
            && s.get(2).is_none_or(|a| a.is_null() || part(a));
        if !ok {
            return Err(format!(
                "{what}.stops: each [position 0-1, \"#RRGGBB\", alpha 0-1], not {s}"
            ));
        }
    }
    Ok(())
}

fn is_color(s: &str) -> bool {
    s.strip_prefix('#')
        .is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether the timeline, layers, keyframes, elements and bitmap that `args` name are there.
fn places(doc: &Document, name: &str, args: &Value, schema: &Value) -> Result<(), String> {
    let n = |k: &str| args.get(k).and_then(Value::as_u64).map(|v| v as usize);
    if let Some(b) = args.get("bitmap").and_then(Value::as_str)
        && ide_command::bitmap_paint(doc, b).is_none()
    {
        return Err(format!("bitmap: the library has no bitmap {b:?}"));
    }
    if schema["properties"].get("scene").is_none() {
        return Ok(());
    }
    let scenes = doc.scenes().count();
    if let Some(s) = n("scene").filter(|s| *s >= scenes) {
        return Err(format!("scene {s}: the document has {scenes}, from 0"));
    }
    let tl = timeline_of(args);
    let Some(t) = doc.timeline(&tl) else {
        return match &tl {
            TimelineRef::Symbol(s) => Err(format!("symbol: the library has no symbol {s:?}")),
            // (A document without scenes: the tool says so, if it needs one.)
            TimelineRef::Scene(_) => Ok(()),
        };
    };
    let layers: Vec<&ide_model::Layer> = t.layers.iter().flat_map(|l| l.iter()).collect();
    let layer = |what: &str, l: usize| match layers.get(l) {
        Some(l) => Ok(*l),
        None => Err(format!(
            "{what} {l}: the timeline has {}, from 0",
            layers.len()
        )),
    };
    let on_frame = |l: usize, args: &Value| -> Result<(), String> {
        let it = layer("layer", l)?;
        let Some(k) = args.get("keyframe").and_then(Value::as_u64) else {
            return Ok(());
        };
        let keys = it.frames.iter().flat_map(|f| f.iter()).count();
        if k as usize >= keys {
            return Err(format!("keyframe {k}: layer {l} has {keys}, from 0"));
        }
        let frame = ide_command::FramePath {
            timeline: tl.clone(),
            layer: l,
            keyframe: k as usize,
            group: Vec::new(),
        };
        let count = ide_command::frame_elements(doc, &frame).map_or(0, |e| e.items.len());
        let one = args.get("element").and_then(Value::as_u64);
        for e in (one.into_iter().map(|e| e as usize)).chain(indices(args.get("elements"))) {
            if e >= count {
                return Err(format!("element {e}: the keyframe has {count}, from 0"));
            }
        }
        Ok(())
    };
    if let Some(l) = n("layer") {
        on_frame(l, args)?;
    }
    for a in (args.get("also").and_then(Value::as_array).into_iter()).flatten() {
        on_frame(a["layer"].as_u64().unwrap_or(0) as usize, a)?;
    }
    for l in indices(args.get("layers")) {
        layer("layers: layer", l)?;
    }
    if let Some(l) = n("target") {
        layer("target: layer", l)?;
    }
    if name == "timeline_layer" {
        if let Some(l) = n("to") {
            layer("to: layer", l)?;
        }
        if args["op"] != "new" && n("layer").is_none() {
            return Err("missing argument \"layer\"".into());
        }
    }
    Ok(())
}
