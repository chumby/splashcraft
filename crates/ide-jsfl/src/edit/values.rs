//! The values a script gives: those SplashCraft would not store are refused with an error the
//! script can catch, before anything changes. (legacy 5.5 takes some of them and is damaged by
//! them: a stage size out of range ends it at the next script.)

use serde_json::{Value, json};

const LAYER_TYPES: &[&str] = &["normal", "guide", "guided", "mask", "masked", "folder"];
const SYMBOL_TYPES: &[&str] = &["movie clip", "button", "graphic"];

/// What an enumerated property takes; `None` for the others.
fn choices(op: &str, name: &str) -> Option<&'static [&'static str]> {
    Some(match (op, name) {
        ("setLayerProperty", "layerType") => LAYER_TYPES,
        ("setFrameProperty", "tweenType") => &["none", "motion", "shape", "motion object"],
        ("setFrameProperty", "labelType") => &["none", "name", "comment", "anchor"],
        ("setFrameProperty", "motionTweenRotate") => {
            &["none", "auto", "clockwise", "counter-clockwise"]
        }
        ("setFrameProperty", "shapeTweenBlend") => &["distributive", "angular"],
        ("setFrameProperty" | "setFrameSound", "soundSync") => {
            &["event", "start", "stop", "stream"]
        }
        ("setFrameProperty" | "setFrameSound", "soundLoopMode") => &["repeat", "loop"],
        ("setFrameProperty" | "setFrameSound", "soundEffect") => &[
            "none",
            "left channel",
            "right channel",
            "fade left to right",
            "fade right to left",
            "fade in",
            "fade out",
            "custom",
        ],
        ("setItemProperty", "symbolType") => SYMBOL_TYPES,
        ("setElementProp" | "setElementProperty", p) => match p {
            "symbolType" => SYMBOL_TYPES,
            "loop" => &["loop", "play once", "single frame"],
            "blendMode" => &ide_command::filters::BLEND_MODES,
            "bitmapRenderMode" => &["none", "cache", "export"],
            "buttonTracking" => &["button", "menu"],
            "textType" => &["static", "dynamic", "input"],
            "lineType" => &["single line", "multiline", "multiline no wrap", "password"],
            _ => return None,
        },
        _ => return None,
    })
}

fn one_of(what: &str, v: &Value, list: &[&str]) -> Result<(), String> {
    match v.as_str() {
        Some(s) if list.contains(&s) => Ok(()),
        _ => Err(format!("{what}: one of {}", list.join(", "))),
    }
}

/// A colour as the calls read it: "#RRGGBB" or "#RRGGBBAA" (from those, the same without "#"
/// or with "0x", or a number).
fn color(what: &str, v: &Value) -> Result<Value, String> {
    let bad = || format!("{what}: a colour as \"#RRGGBB\", \"#RRGGBBAA\" or a number");
    match v {
        Value::String(s) => {
            let s = s.trim();
            let h = (s.strip_prefix('#'))
                .or_else(|| s.strip_prefix("0x"))
                .or_else(|| s.strip_prefix("0X"))
                .unwrap_or(s);
            let ok = matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit());
            ok.then(|| json!(format!("#{h}"))).ok_or_else(bad)
        }
        Value::Number(n) => {
            let n = n.as_f64().filter(|n| *n >= 0.0).ok_or_else(bad)?;
            Ok(json!(format!("#{:06X}", n as u64 & 0xFF_FFFF)))
        }
        _ => Err(bad()),
    }
}

/// [`color`] without transparency, as a layer's or the Stage's is.
fn opaque(what: &str, v: &Value) -> Result<Value, String> {
    let c = color(what, v)?;
    Ok(json!(c.as_str().unwrap_or_default()[..7].to_uppercase()))
}

fn number(what: &str, v: &Value) -> Result<(), String> {
    match v.as_f64() {
        Some(_) => Ok(()),
        None => Err(format!("{what}: a number")),
    }
}

/// A filter's property given `v` (`what` says whose), as it is to be read.
fn filter_property(what: &str, name: &str, v: &Value) -> Result<Value, String> {
    let what = format!("{what}: {name}");
    match name {
        "blurX" | "blurY" | "strength" | "angle" | "distance" | "brightness" | "contrast"
        | "saturation" | "hue" => match v.as_str() {
            // (Digits as text are read.)
            Some(s) if s.trim().parse().is_ok_and(f64::is_finite) => {}
            _ => number(&what, v)?,
        },
        "color" | "highlightColor" | "shadowColor" => return color(&what, v),
        "quality" if !v.is_number() => one_of(&what, v, &["low", "medium", "high"])?,
        "type" => one_of(&what, v, &["inner", "outer", "full"])?,
        _ => {}
    }
    Ok(v.clone())
}

/// The arguments `raw` of editing call `op` as they are to be read, or why they are refused.
pub(super) fn checked(op: &str, raw: &[Value]) -> Result<Vec<Value>, String> {
    let mut args = raw.to_vec();
    let text = |i: usize| raw.get(i).and_then(Value::as_str).unwrap_or("");
    let null = Value::Null;
    let at = |i: usize| raw.get(i).unwrap_or(&null);
    // Where the property's name is, its value after it.
    let name = match op {
        "setElementProp" => 1,
        "setFrameSound" => 2,
        _ => 0,
    };
    if let Some(list) = choices(op, text(name)) {
        one_of(text(name), at(name + 1), list)?;
    }
    match op {
        "setInstanceAlpha" | "setInstanceBrightness" => number(op, at(0))?,
        "setInstanceTint" => {
            args[0] = opaque(op, at(0))?;
            number(op, at(1))?;
        }
        "setElementProp" | "setElementProperty"
            if text(name).starts_with("color")
                && (text(name).ends_with("Percent") || text(name).ends_with("Amount")) =>
        {
            number(text(name), at(name + 1))?;
        }
        "setFilterProperty" => {
            let v = filter_property(op, text(0), at(2))?;
            args.resize(args.len().max(3), Value::Null);
            args[2] = v;
        }
        "setFilters" => {
            let list = args.first_mut().and_then(Value::as_array_mut);
            for f in list.into_iter().flatten() {
                for (k, v) in f.as_object_mut().into_iter().flatten() {
                    if !v.is_null() {
                        *v = filter_property(op, k, v)?;
                    }
                }
            }
        }
        "setLayerProperty" if text(0) == "color" => args[1] = opaque("layer.color", at(1))?,
        "setDocumentProp" if text(0) == "backgroundColor" => {
            args[1] = opaque("document.backgroundColor", at(1))?;
        }
        "addNewLayer" if !at(1).is_null() && at(1) != "" => {
            one_of("addNewLayer", at(1), LAYER_TYPES)?;
        }
        "addNewItem" => one_of(
            "addNewItem",
            at(0),
            &["movie clip", "button", "graphic", "folder", "font", "video"],
        )?,
        "convertToSymbol" => one_of("convertToSymbol", at(0), SYMBOL_TYPES)?,
        // Null: no fill or stroke.
        "setFillColor" | "setStrokeColor" | "setStroke" if !at(0).is_null() => {
            args[0] = color(op, at(0))?;
        }
        "setElementTextAttr" if text(0) == "fillColor" && !at(1).is_null() => {
            args[1] = color("fillColor", at(1))?;
        }
        "setCustomFill" | "setCustomStroke" => {
            if let Some(o) = args.get_mut(0).and_then(Value::as_object_mut) {
                if let Some(c) = o.get_mut("color").filter(|c| !c.is_null()) {
                    *c = color(op, c)?;
                }
                for c in (o.get_mut("colorArray").and_then(Value::as_array_mut))
                    .into_iter()
                    .flatten()
                {
                    *c = color(op, c)?;
                }
            }
        }
        _ => {}
    }
    Ok(args)
}
