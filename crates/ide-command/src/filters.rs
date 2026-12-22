//! Filters and blend modes, as legacy 5.5 writes them.
//!
//! What legacy 5.5 does:
//! - A new filter has no attributes: every default is left out (blur 5 × 5, strength
//!   100%, low quality, angle 45°, distance 5, black, a red glow, a white and black bevel,
//!   inner type). A gradient glow is written `type="outer"`, and gradient filters carry
//!   their colours as `<GradientEntry>` children: a glow white (transparent) to black, a
//!   bevel white, transparent red, black.
//! - Attributes come in alphabetical order, except Adjust Color's brightness, contrast,
//!   saturation, hue.
//! - Strength is a percent stored as a fraction (250 → 2.5); quality low/medium/high is
//!   1/2/3; a colour `#RRGGBBAA` is stored as colour and alpha (AA / 255); angles are kept
//!   in single-precision radians (200° comes back as 199.999995446541).
//! - Disabled filters have `isEnabled="false"`; Remove All leaves no `<filters>`.
//! - A blend mode is `blendMode` on the instance, left out for normal.

use crate::{Command, ElementPath, Error};
use ide_model::style::Filter;
use ide_model::xmlmap::Meta;
use ide_model::{Document, Item, List, PageElement};
use ide_xfl::xml::{Element, Node};

/// The filter kinds, by their JSFL names (`filter.name`) and XFL elements.
pub const KINDS: [(&str, &str); 7] = [
    ("dropShadowFilter", "DropShadowFilter"),
    ("blurFilter", "BlurFilter"),
    ("glowFilter", "GlowFilter"),
    ("bevelFilter", "BevelFilter"),
    ("gradientGlowFilter", "GradientGlowFilter"),
    ("gradientBevelFilter", "GradientBevelFilter"),
    ("adjustColorFilter", "AdjustColorFilter"),
];

/// The blend modes, in the Properties panel's order (`blendMode` values).
pub const BLEND_MODES: [&str; 14] = [
    "normal",
    "layer",
    "darken",
    "multiply",
    "lighten",
    "screen",
    "overlay",
    "hardlight",
    "add",
    "subtract",
    "difference",
    "invert",
    "alpha",
    "erase",
];

/// The XFL element for a JSFL filter name ("blurFilter" → "BlurFilter").
pub fn element_of(name: &str) -> Option<&'static str> {
    KINDS.iter().find(|(j, _)| *j == name).map(|(_, x)| *x)
}

/// The JSFL name for an XFL filter element.
pub fn jsfl_of(element: &str) -> Option<&'static str> {
    KINDS.iter().find(|(_, x)| *x == element).map(|(j, _)| *j)
}

const ORDER: &[&str] = &[
    "alpha",
    "angle",
    "blurX",
    "blurY",
    "color",
    "distance",
    "hideObject",
    "highlightAlpha",
    "highlightColor",
    "inner",
    "isEnabled",
    "knockout",
    "quality",
    "shadowAlpha",
    "shadowColor",
    "strength",
    "type",
];
const ADJUST_ORDER: &[&str] = &["brightness", "contrast", "saturation", "hue", "isEnabled"];

fn entry(color: Option<&str>, alpha: Option<&str>, ratio: &str) -> Node {
    let mut e = Element::new("GradientEntry");
    if let Some(c) = color {
        e.attrs.push(("color".into(), c.into()));
    }
    if let Some(a) = alpha {
        e.attrs.push(("alpha".into(), a.into()));
    }
    e.attrs.push(("ratio".into(), ratio.into()));
    Node::Element(e)
}

/// A new filter as Properties ▸ Add Filter (and JSFL `addFilter`) makes it.
pub fn new_filter(element: &str) -> Filter {
    let mut f = Filter {
        kind: element.to_owned(),
        meta: meta_for(element),
        ..Default::default()
    };
    match element {
        "GradientGlowFilter" => {
            f.filter_type = Some("outer".into());
            f.extra.children = vec![
                (0, entry(Some("#FFFFFF"), Some("0"), "0")),
                (1, entry(None, None, "1")),
            ];
        }
        "GradientBevelFilter" => {
            f.extra.children = vec![
                (0, entry(Some("#FFFFFF"), None, "0")),
                (1, entry(Some("#FF0000"), Some("0"), "0.501960784313725")),
                (2, entry(None, None, "1")),
            ];
        }
        _ => {}
    }
    f
}

fn meta_for(element: &str) -> Meta {
    Meta::with_attr_order(if element == "AdjustColorFilter" {
        ADJUST_ORDER
    } else {
        ORDER
    })
}

/// A value given to a filter property (JSFL's number, string or Boolean).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(f64),
    Str(String),
    Bool(bool),
    /// A gradient's colours: `0xRRGGBB`, alpha and place (0 to 1).
    Gradient(Vec<(u32, f64, f64)>),
}

impl Value {
    fn num(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            Self::Str(s) => s.trim().parse().ok(),
            Self::Bool(b) => Some(f64::from(u8::from(*b))),
            Self::Gradient(_) => None,
        }
        // ("nan" and "inf" are numbers to `parse`.)
        .filter(|n: &f64| n.is_finite())
    }
    fn bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Num(n) => *n != 0.0,
            Self::Str(s) => s == "true",
            Self::Gradient(_) => false,
        }
    }
}

/// Rounds to the 15 significant digits legacy 5.5 writes.
pub fn sig15(v: f64) -> f64 {
    format!("{v:.14e}").parse().unwrap_or(v)
}

/// An angle in degrees as legacy 5.5 keeps it: single-precision radians, computed with
/// single-precision π, and back.
pub fn angle(deg: f64) -> f64 {
    let pi = f64::from(std::f32::consts::PI);
    let rad = f64::from((deg * pi / 180.0) as f32);
    sig15(rad * 180.0 / pi)
}

/// A colour value: `#RRGGBB` and the alpha of `#RRGGBBAA` (`None` when opaque).
fn color(v: &Value) -> Option<(String, Option<f64>)> {
    let s = match v {
        Value::Num(n) => format!("#{:06X}", (*n as i64).clamp(0, 0xFF_FFFF)),
        Value::Str(s) => s.trim().to_owned(),
        Value::Bool(_) | Value::Gradient(_) => return None,
    };
    let hex = s.strip_prefix('#').unwrap_or(&s);
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 => Some((format!("#{}", hex.to_uppercase()), None)),
        8 => {
            let a = u8::from_str_radix(&hex[6..], 16).ok()?;
            let alpha = (a != 255).then(|| sig15(f64::from(a) / 255.0));
            Some((format!("#{}", hex[..6].to_uppercase()), alpha))
        }
        _ => None,
    }
}

/// Sets one property (JSFL `setFilterProperty`'s names) and leaves out defaults. An unknown
/// property is an error; one that doesn't apply to this kind is ignored, as in legacy 5.5.
pub fn set_property(f: &mut Filter, name: &str, v: &Value) -> Result<(), Error> {
    let k = f.kind.clone();
    let has = |names: &[&str]| names.contains(&k.as_str());
    let shadowish = [
        "DropShadowFilter",
        "GlowFilter",
        "BevelFilter",
        "GradientGlowFilter",
        "GradientBevelFilter",
    ];
    let angled = [
        "DropShadowFilter",
        "BevelFilter",
        "GradientGlowFilter",
        "GradientBevelFilter",
    ];
    let num = || v.num().ok_or(Error::Unsupported);
    match name {
        "blurX" | "blurY" if k != "AdjustColorFilter" => {
            let n = num()?.clamp(0.0, 255.0);
            *if name == "blurX" {
                &mut f.blur_x
            } else {
                &mut f.blur_y
            } = Some(n);
        }
        "quality" if k != "AdjustColorFilter" => {
            f.quality = Some(match v {
                Value::Str(s) if s == "low" => 1,
                Value::Str(s) if s == "medium" => 2,
                Value::Str(s) if s == "high" => 3,
                _ => num()?.clamp(1.0, 3.0) as u32,
            });
        }
        "strength" if has(&shadowish) => {
            f.strength = Some(sig15(num()?.clamp(0.0, 25500.0) / 100.0))
        }
        "angle" if has(&angled) => f.angle = Some(angle(num()?)),
        "distance" if has(&angled) => f.distance = Some(num()?.clamp(-255.0, 255.0)),
        "color" if has(&["DropShadowFilter", "GlowFilter"]) => {
            let (c, a) = color(v).ok_or(Error::Unsupported)?;
            f.color = Some(c);
            f.alpha = a;
        }
        "highlightColor" if k == "BevelFilter" => {
            let (c, a) = color(v).ok_or(Error::Unsupported)?;
            f.highlight_color = Some(c);
            f.highlight_alpha = a;
        }
        "shadowColor" if k == "BevelFilter" => {
            let (c, a) = color(v).ok_or(Error::Unsupported)?;
            f.shadow_color = Some(c);
            f.shadow_alpha = a;
        }
        "inner" if has(&["DropShadowFilter", "GlowFilter"]) => f.inner = Some(v.bool()),
        "knockout" if has(&shadowish) => f.knockout = Some(v.bool()),
        "hideObject" if k == "DropShadowFilter" => f.hide_object = Some(v.bool()),
        "type" if has(&["BevelFilter", "GradientGlowFilter", "GradientBevelFilter"]) => {
            let Value::Str(s) = v else {
                return Err(Error::Unsupported);
            };
            if !matches!(s.as_str(), "inner" | "outer" | "full") {
                return Err(Error::Unsupported);
            }
            f.filter_type = Some(s.clone());
        }
        "gradient" if has(&["GradientGlowFilter", "GradientBevelFilter"]) => {
            let Value::Gradient(entries) = v else {
                return Err(Error::Unsupported);
            };
            set_gradient_entries(f, entries.clone());
        }
        "brightness" | "contrast" | "saturation" if k == "AdjustColorFilter" => {
            let n = Some(num()?.clamp(-100.0, 100.0));
            match name {
                "brightness" => f.brightness = n,
                "contrast" => f.contrast = n,
                _ => f.saturation = n,
            }
        }
        "hue" if k == "AdjustColorFilter" => f.hue = Some(num()?.clamp(-180.0, 180.0)),
        "enabled" => f.is_enabled = Some(v.bool()),
        "blurX" | "blurY" | "quality" | "strength" | "angle" | "distance" | "color"
        | "highlightColor" | "shadowColor" | "inner" | "knockout" | "hideObject" | "type"
        | "brightness" | "contrast" | "saturation" | "hue" => {}
        _ => return Err(Error::Unsupported),
    }
    normalize(f);
    Ok(())
}

/// Leaves out values equal to legacy 5.5's defaults and writes the attributes in its order.
pub fn normalize(f: &mut Filter) {
    fn drop<T: PartialEq>(v: &mut Option<T>, d: T) {
        if v.as_ref() == Some(&d) {
            *v = None;
        }
    }
    let glow = f.kind == "GlowFilter";
    drop(&mut f.blur_x, 5.0);
    drop(&mut f.blur_y, 5.0);
    drop(&mut f.quality, 1);
    drop(&mut f.strength, 1.0);
    drop(&mut f.angle, 45.0);
    drop(&mut f.distance, 5.0);
    drop(
        &mut f.color,
        if glow { "#FF0000" } else { "#000000" }.to_owned(),
    );
    drop(&mut f.alpha, 1.0);
    drop(&mut f.highlight_color, "#FFFFFF".to_owned());
    drop(&mut f.highlight_alpha, 1.0);
    drop(&mut f.shadow_color, "#000000".to_owned());
    drop(&mut f.shadow_alpha, 1.0);
    drop(&mut f.inner, false);
    drop(&mut f.knockout, false);
    drop(&mut f.hide_object, false);
    drop(&mut f.is_enabled, true);
    if f.kind != "GradientGlowFilter" {
        drop(&mut f.filter_type, "inner".to_owned());
    }
    for v in [
        &mut f.brightness,
        &mut f.contrast,
        &mut f.saturation,
        &mut f.hue,
    ] {
        drop(v, 0.0);
    }
    f.meta = meta_for(&f.kind);
}

/// The filters and blend mode of an element that can have them (symbol instances and
/// text).
fn filters_of(e: &PageElement) -> Option<&Option<List<Filter>>> {
    match e {
        PageElement::SymbolInstance(s) => Some(&s.filters),
        PageElement::Text(t) => Some(&t.filters),
        _ => None,
    }
}

/// An element's filters (empty when it has none or can't have any).
pub fn get(e: &PageElement) -> Vec<Filter> {
    filters_of(e)
        .and_then(Option::as_ref)
        .map(|l| l.iter().cloned().collect())
        .unwrap_or_default()
}

/// Whether filters apply to this element (movie clips, buttons and text; not graphics).
pub fn takes_filters(e: &PageElement) -> bool {
    match e {
        PageElement::SymbolInstance(s) => s.symbol_type.as_deref() != Some("graphic"),
        PageElement::Text(_) => true,
        _ => false,
    }
}

fn with_filters(e: &PageElement, fs: Vec<Filter>) -> Option<PageElement> {
    let list = (!fs.is_empty()).then(|| {
        let mut l = List::new("filters");
        l.items = fs.into_iter().map(Item::Typed).collect();
        l
    });
    let mut e = e.clone();
    match &mut e {
        PageElement::SymbolInstance(s) => s.filters = list,
        PageElement::Text(t) => t.filters = list,
        _ => return None,
    }
    Some(e)
}

/// One filter operation on elements (Properties ▸ Filters, JSFL's filter methods).
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Adds a new filter of this kind (XFL element name) at the end.
    Add(String),
    Remove(usize),
    RemoveAll,
    /// Moves filter `from` to position `to`.
    Order(usize, usize),
    Enable(usize, bool),
    EnableAll(bool),
    /// Disables every filter but this one (and enables it).
    DisableOthers(usize),
    /// Sets a property of filter `index`.
    Property(usize, String, Value),
    /// Back to what a new filter of its kind has (Reset Filter).
    Reset(usize),
    /// Adds these after the filters there are (Paste).
    Append(Vec<Filter>),
    /// Replaces the filters.
    Set(Vec<Filter>),
}

/// Applies `op` to each element of `paths` that takes filters (one Batch). Elements that
/// don't are left alone; an op on a filter index an element doesn't have is an error.
pub fn apply(doc: &Document, paths: &[ElementPath], op: &Op) -> Result<Command, Error> {
    let mut cmds = Vec::new();
    for p in paths {
        let Some(e) = crate::element(doc, p) else {
            continue;
        };
        if !takes_filters(e) {
            continue;
        }
        let mut fs = get(e);
        let idx = |i: usize| (i < fs.len()).then_some(i).ok_or(Error::NoElement);
        match op {
            Op::Add(kind) => fs.push(new_filter(kind)),
            Op::Remove(i) => {
                fs.remove(idx(*i)?);
            }
            Op::RemoveAll => fs.clear(),
            Op::Order(a, b) => {
                let f = fs.remove(idx(*a)?);
                fs.insert((*b).min(fs.len()), f);
            }
            Op::Enable(i, on) => {
                let i = idx(*i)?;
                fs[i].is_enabled = Some(*on);
                normalize(&mut fs[i]);
            }
            Op::EnableAll(on) => {
                for f in &mut fs {
                    f.is_enabled = Some(*on);
                    normalize(f);
                }
            }
            Op::DisableOthers(i) => {
                let i = idx(*i)?;
                for (k, f) in fs.iter_mut().enumerate() {
                    f.is_enabled = Some(k == i);
                    normalize(f);
                }
            }
            Op::Property(i, name, v) => {
                let i = idx(*i)?;
                set_property(&mut fs[i], name, v)?;
            }
            Op::Reset(i) => {
                let i = idx(*i)?;
                fs[i] = new_filter(&fs[i].kind);
            }
            Op::Append(new) => fs.extend(new.iter().cloned()),
            Op::Set(new) => fs = new.clone(),
        }
        if let Some(n) = with_filters(e, fs)
            && n != *e
        {
            cmds.push(Command::Replace {
                path: p.clone(),
                element: Box::new(n),
            });
        }
    }
    Ok(Command::Batch(cmds))
}

/// Sets the blend mode of the symbol instances among `paths` ("normal" leaves it out).
pub fn set_blend_mode(doc: &Document, paths: &[ElementPath], mode: &str) -> Result<Command, Error> {
    if !BLEND_MODES.contains(&mode) {
        return Err(Error::Unsupported);
    }
    let mut cmds = Vec::new();
    for p in paths {
        if let Some(PageElement::SymbolInstance(s)) = crate::element(doc, p)
            && s.symbol_type.as_deref() != Some("graphic")
        {
            let mut s = s.clone();
            s.blend_mode = (mode != "normal").then(|| mode.to_owned());
            cmds.push(Command::Replace {
                path: p.clone(),
                element: Box::new(PageElement::SymbolInstance(s)),
            });
        }
    }
    Ok(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ide_model::node::XmlNode;

    fn attrs(f: &Filter) -> String {
        let e = f.to_xml();
        e.attrs
            .iter()
            .map(|(k, v)| format!("{k}=\"{v}\""))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn set(kind: &str, props: &[(&str, Value)]) -> Filter {
        let mut f = new_filter(kind);
        for (k, v) in props {
            set_property(&mut f, k, v).unwrap();
        }
        f
    }

    use Value::{Bool as B, Num as N, Str as S};

    /// Legacy 5.5's saved filters.
    #[test]
    fn properties_as_legacy_writes_them() {
        let f = set(
            "DropShadowFilter",
            &[
                ("blurX", N(10.0)),
                ("blurY", N(20.0)),
                ("strength", N(250.0)),
                ("quality", S("high".into())),
                ("angle", N(30.0)),
                ("distance", N(8.0)),
                ("color", S("#FF0000".into())),
                ("inner", B(true)),
                ("knockout", B(true)),
                ("hideObject", B(true)),
            ],
        );
        assert_eq!(
            attrs(&f),
            r##"angle="30" blurX="10" blurY="20" color="#FF0000" distance="8" hideObject="true" inner="true" knockout="true" quality="3" strength="2.5""##
        );
        let f = set("DropShadowFilter", &[("color", S("#33669980".into()))]);
        assert_eq!(attrs(&f), r##"alpha="0.501960784313725" color="#336699""##);
        let f = set(
            "BlurFilter",
            &[
                ("blurX", N(3.0)),
                ("blurY", N(12.5)),
                ("quality", S("low".into())),
            ],
        );
        assert_eq!(attrs(&f), r#"blurX="3" blurY="12.5""#);
        let f = set(
            "GlowFilter",
            &[
                ("blurX", N(15.0)),
                ("color", S("#00FF00".into())),
                ("strength", N(50.0)),
                ("inner", B(true)),
                ("knockout", B(true)),
            ],
        );
        assert_eq!(
            attrs(&f),
            r##"blurX="15" color="#00FF00" inner="true" knockout="true" strength="0.5""##
        );
        let f = set(
            "BevelFilter",
            &[
                ("type", S("outer".into())),
                ("highlightColor", S("#FFFF00".into())),
                ("shadowColor", S("#0000FF".into())),
                ("angle", N(200.0)),
                ("distance", N(-3.0)),
            ],
        );
        assert_eq!(
            attrs(&f),
            r##"angle="199.999995446541" distance="-3" highlightColor="#FFFF00" shadowColor="#0000FF" type="outer""##
        );
        let f = set(
            "BevelFilter",
            &[("type", S("full".into())), ("knockout", B(true))],
        );
        assert_eq!(attrs(&f), r#"knockout="true" type="full""#);
        let f = set(
            "AdjustColorFilter",
            &[
                ("brightness", N(50.0)),
                ("contrast", N(-20.0)),
                ("saturation", N(30.0)),
                ("hue", N(90.0)),
            ],
        );
        assert_eq!(
            attrs(&f),
            r#"brightness="50" contrast="-20" saturation="30" hue="90""#
        );
        let f = set(
            "GradientBevelFilter",
            &[("type", S("inner".into())), ("angle", N(10.0))],
        );
        assert_eq!(attrs(&f), r#"angle="10.0000002845912""#);
        assert_eq!(attrs(&new_filter("GradientGlowFilter")), r#"type="outer""#);
        assert_eq!(new_filter("GradientBevelFilter").extra.children.len(), 3);
    }
}

/// A gradient filter's colours: (RGB, alpha 0–1, ratio 0–1) from its `<GradientEntry>`s.
pub fn gradient_entries(f: &Filter) -> Vec<(u32, f64, f64)> {
    f.extra
        .children
        .iter()
        .filter_map(|(_, n)| match n {
            Node::Element(e) if e.name == "GradientEntry" => Some((
                e.attr("color")
                    .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
                    .unwrap_or(0),
                e.attr("alpha").and_then(|v| v.parse().ok()).unwrap_or(1.0),
                e.attr("ratio").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            )),
            _ => None,
        })
        .collect()
}

/// Sets a gradient filter's colours as legacy 5.5 writes them: black and full alpha left out,
/// alphas and ratios in 255ths.
pub fn set_gradient_entries(f: &mut Filter, mut es: Vec<(u32, f64, f64)>) {
    es.sort_by(|a, b| a.2.total_cmp(&b.2));
    f.extra
        .children
        .retain(|(_, n)| !matches!(n, Node::Element(e) if e.name == "GradientEntry"));
    for (k, (c, a, r)) in es.into_iter().enumerate() {
        let mut e = Element::new("GradientEntry");
        if c != 0 {
            e.attrs.push(("color".into(), format!("#{c:06X}")));
        }
        let a = (a * 255.0).round() / 255.0;
        if a < 1.0 {
            e.attrs.push(("alpha".into(), sig15(a).to_string()));
        }
        let r = (r * 255.0).round() / 255.0;
        e.attrs.push(("ratio".into(), sig15(r).to_string()));
        f.extra.children.push((k, Node::Element(e)));
    }
}

/// The preset file names legacy 5.5 uses for filter kinds (`<filter name="DropShadow">`).
const PRESET_NAMES: [(&str, &str); 7] = [
    ("DropShadow", "DropShadowFilter"),
    ("Blur", "BlurFilter"),
    ("Glow", "GlowFilter"),
    ("Bevel", "BevelFilter"),
    ("GradientGlow", "GradientGlowFilter"),
    ("GradientBevel", "GradientBevelFilter"),
    ("AdjustColor", "AdjustColorFilter"),
];

/// A filter preset file as legacy 5.5 writes one (Properties ▸ Filters ▸ Presets ▸ Save as; probe
/// filter-presets: `Configuration/Filters/<name>.xml`, UTF-8 with a BOM, a tab-indented `<filter>`
/// per filter with every property, colours `#rrggbbaa`, gradients `[#rrggbbaa:ratio], …` in
/// 255ths).
pub fn preset_xml(fs: &[Filter]) -> String {
    // Six significant digits, as legacy 5.5 prints 199.999995 as 200.
    let n = |v: f64| format!("{}", format!("{v:.5e}").parse::<f64>().unwrap_or(v) + 0.0);
    let b = |v: Option<bool>| if v == Some(true) { "true" } else { "false" };
    let rgba = |c: Option<&str>, a: Option<f64>, d: &str| {
        format!(
            "{}{:02x}",
            c.unwrap_or(d).to_lowercase(),
            (a.unwrap_or(1.0) * 255.0).round() as u32
        )
    };
    let mut s = String::from("\u{feff}<?xml version=\"1.0\"?>\n<flash_preset version=\"1.0\">\n");
    for f in fs {
        let Some((name, _)) = PRESET_NAMES.iter().find(|(_, k)| *k == f.kind) else {
            continue;
        };
        let mut a: Vec<(&str, String)> = vec![("name", (*name).into())];
        a.push(("enabled", b(Some(f.is_enabled != Some(false))).into()));
        if f.kind == "AdjustColorFilter" {
            a.push(("brightness", n(f.brightness.unwrap_or(0.0))));
            a.push(("contrast", n(f.contrast.unwrap_or(0.0))));
            a.push(("saturation", n(f.saturation.unwrap_or(0.0))));
            a.push(("hue", n(f.hue.unwrap_or(0.0))));
        } else {
            a.push(("blurX", n(f.blur_x.unwrap_or(5.0))));
            a.push(("blurY", n(f.blur_y.unwrap_or(5.0))));
            if f.kind != "BlurFilter" {
                a.push(("strength", n(f.strength.unwrap_or(1.0) * 100.0)));
            }
            let q = match f.quality.unwrap_or(1) {
                3 => "high",
                2 => "medium",
                _ => "low",
            };
            a.push(("quality", q.into()));
            let angled = f.kind != "BlurFilter" && f.kind != "GlowFilter";
            if angled {
                a.push(("angle", n(f.angle.unwrap_or(45.0))));
                a.push(("distance", n(f.distance.unwrap_or(5.0))));
            }
            if f.kind != "BlurFilter" {
                a.push(("knockout", b(f.knockout).into()));
            }
            match f.kind.as_str() {
                "DropShadowFilter" => {
                    a.push(("inner", b(f.inner).into()));
                    a.push(("color", rgba(f.color.as_deref(), f.alpha, "#000000")));
                    a.push(("hideObject", b(f.hide_object).into()));
                }
                "GlowFilter" => {
                    a.push(("inner", b(f.inner).into()));
                    a.push(("color", rgba(f.color.as_deref(), f.alpha, "#FF0000")));
                }
                "BlurFilter" => {}
                "BevelFilter" => {
                    a.push(("type", f.filter_type.clone().unwrap_or("inner".into())));
                    a.push((
                        "highlightColor",
                        rgba(f.highlight_color.as_deref(), f.highlight_alpha, "#FFFFFF"),
                    ));
                    a.push((
                        "shadowColor",
                        rgba(f.shadow_color.as_deref(), f.shadow_alpha, "#000000"),
                    ));
                }
                _ => {
                    a.push(("type", f.filter_type.clone().unwrap_or("inner".into())));
                    let cs: Vec<String> = gradient_entries(f)
                        .iter()
                        .map(|(c, al, r)| {
                            format!(
                                "[#{c:06x}{:02x}:{}]",
                                (al * 255.0).round() as u32,
                                (r * 255.0).round() as u32
                            )
                        })
                        .collect();
                    a.push(("colors", cs.join(", ")));
                }
            }
        }
        s += "\t<filter";
        for (k, v) in a {
            s += &format!(" {k}=\"{v}\"");
        }
        s += "/>\n";
    }
    s + "</flash_preset>\n"
}

/// The filters of a preset file, as applying it makes them (they replace the element's filters;
/// values go through `set_property` as legacy 5.5 sets them).
pub fn preset_filters(text: &str) -> Result<Vec<Filter>, Error> {
    let x = ide_xfl::xml::parse(text.trim_start_matches('\u{feff}').as_bytes())
        .map_err(|_| Error::Unsupported)?;
    let mut out = Vec::new();
    for e in x.elements().filter(|e| e.name == "filter") {
        let Some((_, kind)) = PRESET_NAMES
            .iter()
            .find(|(n, _)| Some(*n) == e.attr("name"))
        else {
            continue;
        };
        let mut f = new_filter(kind);
        for (k, v) in &e.attrs {
            match k.as_str() {
                "name" => {}
                "colors" => {
                    let es: Vec<(u32, f64, f64)> = v
                        .split(',')
                        .filter_map(|p| {
                            let p = p.trim().trim_start_matches('[').trim_end_matches(']');
                            let (c, r) = p.split_once(':')?;
                            let h = c.trim_start_matches('#');
                            let rgb = u32::from_str_radix(h.get(..6)?, 16).ok()?;
                            let a = h.get(6..8).and_then(|x| u8::from_str_radix(x, 16).ok());
                            let r: f64 = r.trim().parse().ok()?;
                            Some((rgb, f64::from(a.unwrap_or(255)) / 255.0, r / 255.0))
                        })
                        .collect();
                    set_gradient_entries(&mut f, es);
                }
                _ => {
                    let val = match v.as_str() {
                        "true" => Value::Bool(true),
                        "false" => Value::Bool(false),
                        s => match s.parse::<f64>() {
                            Ok(n) => Value::Num(n),
                            Err(_) => Value::Str(s.to_owned()),
                        },
                    };
                    let _ = set_property(&mut f, k, &val);
                }
            }
        }
        out.push(f);
    }
    Ok(out)
}

#[cfg(test)]
mod preset_tests {
    use super::*;

    /// Legacy 5.5's saved presets read back and written out again byte for byte.
    #[test]
    fn presets_as_legacy() {
        for name in ["probe1", "probe2"] {
            let text = std::fs::read_to_string(format!(
                "{}/tests/data/filter-presets/{name}.xml",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let fs = preset_filters(&text).unwrap();
            assert_eq!(preset_xml(&fs), text, "{name}");
        }
        // Applying probe1 gives the filters legacy 5.5 saved after applying it.
        let text = std::fs::read_to_string(format!(
            "{}/tests/data/filter-presets/probe1.xml",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let fs = preset_filters(&text).unwrap();
        let xml: Vec<String> = fs
            .iter()
            .map(|f| {
                String::from_utf8(
                    ide_xfl::xml::XmlDoc::new(ide_model::XmlNode::to_xml(f)).to_bytes(),
                )
                .unwrap()
            })
            .collect();
        assert!(
            xml[0].contains("<BlurFilter blurX=\"12\" quality=\"2\"/>"),
            "{}",
            xml[0]
        );
        assert!(
            xml[1].contains("<DropShadowFilter alpha=\"0.501960784313725\" angle=\"199.999995446541\" color=\"#00FF00\"/>"),
            "{}",
            xml[1]
        );
    }
}
