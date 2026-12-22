//! Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0 for a motion tween: the `fl.motion` code
//! legacy 5.5 puts on the clipboard (read back by pasting into a frame script): a `Motion` with a
//! value per frame for each property (trailing repeats left out), relative to the instance's own
//! transform, its filters, and an `AnimatorFactory` for it.
//!
//! What legacy 5.5 writes: `x`, `y` (the path's offsets), `scaleX`, `scaleY` (relative to frame 0,
//! six decimals), `skewX`, `skewY` (relative), `rotationConcat`, then `blendMode`, `cacheAsBitmap`,
//! `opaqueBackground`, `visible`; `alphaMultiplier` (six decimals) with an alpha effect; for
//! filters `initFilters` and an `addFilterPropertyArray` per property.
//! Other numbers are `%g`-style (six significant digits). The variables are named after the
//! instance (`__motion_ball`), or after its symbol (`__motion_Box_2`) when it has no name. Legacy
//! 5.5's own path sampling puts its `x`/`y` up to 0.01 px off ours. Brightness, tint and filters
//! other than Blur were not probed: their names follow `fl.motion`.

/// A `%g`-style number from legacy 5.5's single-precision value (16.01555 is 16.0155).
fn num(v: f64) -> String {
    crate::motion::num(f64::from(v as f32))
}
use crate::{Error, FramePath};
use ide_model::{Document, PageElement};

/// Values with trailing repeats left out.
fn trimmed(mut v: Vec<String>) -> Vec<String> {
    while v.len() > 1 && v[v.len() - 1] == v[v.len() - 2] {
        v.pop();
    }
    v
}

fn ident(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The code for motion tween `fp`.
pub fn code(doc: &Document, fp: &FramePath) -> Result<String, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let Some(PageElement::SymbolInstance(inst)) = f.elements.iter().flat_map(|l| l.iter()).next()
    else {
        return Err(Error::Unsupported);
    };
    let name = match inst.name.as_deref().filter(|n| !n.is_empty()) {
        Some(n) => ident(n),
        None => format!(
            "{}_2",
            ident(
                inst.library_item_name
                    .as_deref()
                    .unwrap_or("instance")
                    .rsplit('/')
                    .next()
                    .unwrap_or("instance")
            )
        ),
    };
    let dur = f.duration().max(1);
    let frames: Vec<f64> = (0..dur).map(f64::from).collect();
    // Six decimals of legacy 5.5's single-precision value.
    let fixed = |v: f64| format!("{:.6}", v as f32);
    let series = |id: &str, f0: &dyn Fn(f64, f64) -> String| -> Vec<String> {
        let base = m.value(id, 0.0).unwrap_or(0.0);
        trimmed(
            frames
                .iter()
                .map(|&t| f0(m.value(id, t).unwrap_or(base), base))
                .collect(),
        )
    };
    let mv = format!("__motion_{name}");
    let mut s = String::from(
        "import fl.motion.AnimatorFactory;\nimport fl.motion.MotionBase;\nimport fl.motion.Motion;\nimport flash.filters.*;\nimport flash.geom.Point;\n",
    );
    s += &format!(
        "var {mv}:MotionBase;\nif({mv} == null) {{\n    {mv} = new Motion();\n    {mv}.duration = {dur};\n\n"
    );
    s += &format!(
        "    // Call overrideTargetTransform to prevent the scale, skew,\n    // or rotation values from being made relative to the target\n    // object's original transform.\n    // {mv}.overrideTargetTransform();\n\n"
    );
    s += "    // The following calls to addPropertyArray assign data values\n    // for each tweened property. There is one value in the Array\n    // for every frame in the tween, or fewer if the last value\n    // remains the same for the rest of the frames.\n";
    let mut prop = |p: &str, v: Vec<String>| {
        s += &format!("    {mv}.addPropertyArray(\"{p}\", [{}]);\n", v.join(","));
    };
    let path: Vec<(f64, f64)> = frames.iter().map(|&t| m.offset(t)).collect();
    prop("x", trimmed(path.iter().map(|p| num(p.0)).collect()));
    prop("y", trimmed(path.iter().map(|p| num(p.1)).collect()));
    let rel_scale = |v: f64, b: f64| fixed(if b.abs() > 1e-12 { v / b } else { 1.0 });
    prop("scaleX", series("Scale_X", &rel_scale));
    prop("scaleY", series("Scale_Y", &rel_scale));
    let rel = |v: f64, b: f64| num(v - b);
    prop("skewX", series("Skew_X", &rel));
    prop("skewY", series("Skew_Y", &rel));
    prop("rotationConcat", series("Rotation_Z", &|v, _| num(v)));
    prop(
        "blendMode",
        vec![format!(
            "\"{}\"",
            inst.blend_mode.as_deref().unwrap_or("normal")
        )],
    );
    prop(
        "cacheAsBitmap",
        vec![(inst.cache_as_bitmap == Some(true)).to_string()],
    );
    prop("opaqueBackground", vec!["null".into()]);
    prop("visible", vec!["true".into()]);
    if m.property("Alpha_Amount").is_some() {
        prop(
            "alphaMultiplier",
            trimmed(
                frames
                    .iter()
                    .map(|&t| fixed(m.value("Alpha_Amount", t).unwrap_or(100.0) / 100.0))
                    .collect(),
            ),
        );
    } else if m.property("Brightness_Amount").is_some() || m.property("Tint_Amount").is_some() {
        // Brightness and tint as the colour transform's terms.
        let terms: Vec<[f64; 8]> = frames.iter().filter_map(|&t| m.color(t)).collect();
        for (k, p) in [
            "redMultiplier",
            "greenMultiplier",
            "blueMultiplier",
            "alphaMultiplier",
            "redOffset",
            "greenOffset",
            "blueOffset",
            "alphaOffset",
        ]
        .iter()
        .enumerate()
        {
            let v: Vec<String> = terms
                .iter()
                .map(|c| if k < 4 { fixed(c[k]) } else { num(c[k]) })
                .collect();
            prop(p, trimmed(v));
        }
    }
    // Filters, by their place in the instance's list.
    let filters: Vec<ide_model::style::Filter> = inst
        .filters
        .as_ref()
        .map(|l| l.iter().cloned().collect())
        .unwrap_or_default();
    if !filters.is_empty() {
        let classes: Vec<String> = filters
            .iter()
            .map(|f| format!("\"flash.filters.{}\"", f.kind))
            .collect();
        let idx: Vec<String> = (0..filters.len()).map(|i| i.to_string()).collect();
        s += &format!(
            "\n    // This call to initFilters supplies the Motion with an Array\n    // of the fully-qualified class names of the filters in the\n    // target's DisplayObject.filters list, in the same order and\n    // indices.\n    {mv}.initFilters([{}], [{}], -1, -1);\n\n",
            classes.join(", "),
            idx.join(", ")
        );
        s += "    // The following calls to addFilterPropertyArray assign data\n    // values for each tweened filter's properties.\n";
        for (i, flt) in filters.iter().enumerate() {
            let props: Vec<&ide_tween::motion::Property> = m
                .properties
                .iter()
                .filter(|p| p.filter == Some(i))
                .collect();
            for p in props.into_iter().filter(|p| !p.keyframes.is_empty()) {
                let Some((_, suffix)) = p.id.split_once('_') else {
                    continue;
                };
                let mut rest = suffix.chars();
                let first = rest.next().into_iter().flat_map(char::to_lowercase);
                let name: String = first.chain(rest).collect();
                let v: Vec<String> = frames
                    .iter()
                    .map(|&t| {
                        let t = m.eased(p, t);
                        match suffix {
                            "Strength" => num(p.value(t).unwrap_or(100.0) / 100.0),
                            _ if p.keyframes.first().is_some_and(|k| k.color.is_some()) => {
                                format!("0x{:06X}", p.color(t).unwrap_or(0) >> 8)
                            }
                            _ => num(p.value(t).unwrap_or(0.0)),
                        }
                    })
                    .collect();
                s += &format!(
                    "    {mv}.addFilterPropertyArray({i}, \"{name}\", [{}], -1, -1);\n",
                    trimmed(v).join(",")
                );
            }
            if flt.kind != "AdjustColorFilter" {
                let q = match flt.quality.unwrap_or(1) {
                    3 => "HIGH",
                    2 => "MEDIUM",
                    _ => "LOW",
                };
                s += &format!(
                    "    {mv}.addFilterPropertyArray({i}, \"quality\", [BitmapFilterQuality.{q}], -1, -1);\n"
                );
            }
        }
    }
    let (px, py) = {
        let mut v = (0.5, 0.5);
        if let Some(x) = f.motion_object.as_ref() {
            x.walk(&mut |e| {
                if e.name == "Settings" {
                    let g = |n: &str| e.attr(n).and_then(|a| a.parse::<f64>().ok());
                    v = (
                        g("xformPtXOffsetPct").unwrap_or(0.5),
                        g("xformPtYOffsetPct").unwrap_or(0.5),
                    );
                }
            });
        }
        v
    };
    let af = format!("__animFactory_{name}");
    s += &format!(
        "\n    // Create an AnimatorFactory instance, which will manage\n    // targets for its corresponding Motion.\n    var {af}:AnimatorFactory = new AnimatorFactory({mv});\n    {af}.transformationPoint = new Point({px:.6}, {py:.6});\n\n"
    );
    s += &format!(
        "    // Call the addTarget function on the AnimatorFactory\n    // instance to target a DisplayObject with this Motion.\n    // The second parameter is the number of times the animation\n    // will play - the default value of 0 means it will loop.\n    // {af}.addTarget(<instance name goes here>, 0);\n}}\n"
    );
    Ok(s)
}
