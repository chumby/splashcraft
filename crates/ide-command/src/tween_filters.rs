//! Filters on a motion tween's instance, as legacy 5.5 keeps them (probe job m7-ease `fp.jsfl`,
//! draw.jsfl mt_blur): the instance's `<filters>` and, in step, one `<PropertyContainer
//! id="Blur_Filter">` (and so on) per filter in the tween's `Filters` container.
//!
//! What legacy 5.5 does:
//! - Adding a filter anywhere in the span adds it to the whole tween: the instance gets
//!   it, and its container gets every property keyed at frame 0 with the filter's values
//!   (numbers as anchors; colours as `0xRRGGBBAA` values; gradients as `colors` and
//!   `indexes`); quality, knockout, inner, hide object and type are plain `value`s.
//! - Removing or reordering filters does the same to the containers; disabling one marks
//!   its properties `enabled="0"`.
//! - Changing an animatable property inside the span keys it there. (Its JSFL's
//!   `setFilterProperty` also keys the filters' other properties back to what they are on the
//!   instance, so a second call undoes the first: jsfl-gaps B62, not copied.) Plain values
//!   change for the whole tween, on the instance too.

use crate::filters::{self, Op};
use crate::motion::{edit_core, num, one_line};
use crate::{Command, ElementPath, Error, FramePath};
use ide_model::Document;
use ide_model::style::Filter;
use ide_xfl::xml::{Element, Node};

/// How a filter property is kept in a tween.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// Keyframes with a number.
    Num,
    /// One `value` for the whole tween.
    Plain,
    /// Keyframes with a colour.
    Color,
    /// Keyframes with a gradient.
    Gradient,
}

/// (motion id suffix, kind, JSFL property name).
type Prop = (&'static str, Kind, &'static str);

const DROP_SHADOW: &[Prop] = &[
    ("BlurX", Kind::Num, "blurX"),
    ("BlurY", Kind::Num, "blurY"),
    ("Strength", Kind::Num, "strength"),
    ("Quality", Kind::Plain, "quality"),
    ("Angle", Kind::Num, "angle"),
    ("Distance", Kind::Num, "distance"),
    ("Knockout", Kind::Plain, "knockout"),
    ("InnerShadow", Kind::Plain, "inner"),
    ("HideObject", Kind::Plain, "hideObject"),
    ("Color", Kind::Color, "color"),
];
const BLUR: &[Prop] = &[
    ("BlurX", Kind::Num, "blurX"),
    ("BlurY", Kind::Num, "blurY"),
    ("Quality", Kind::Plain, "quality"),
];
const GLOW: &[Prop] = &[
    ("BlurX", Kind::Num, "blurX"),
    ("BlurY", Kind::Num, "blurY"),
    ("Strength", Kind::Num, "strength"),
    ("Quality", Kind::Plain, "quality"),
    ("Color", Kind::Color, "color"),
    ("Knockout", Kind::Plain, "knockout"),
    ("InnerGlow", Kind::Plain, "inner"),
];
const BEVEL: &[Prop] = &[
    ("BlurX", Kind::Num, "blurX"),
    ("BlurY", Kind::Num, "blurY"),
    ("Strength", Kind::Num, "strength"),
    ("Quality", Kind::Plain, "quality"),
    ("ShadowColor", Kind::Color, "shadowColor"),
    ("HilightColor", Kind::Color, "highlightColor"),
    ("Angle", Kind::Num, "angle"),
    ("Distance", Kind::Num, "distance"),
    ("Knockout", Kind::Plain, "knockout"),
    ("Type", Kind::Plain, "type"),
];
const GRADIENT: &[Prop] = &[
    ("BlurX", Kind::Num, "blurX"),
    ("BlurY", Kind::Num, "blurY"),
    ("Strength", Kind::Num, "strength"),
    ("Quality", Kind::Plain, "quality"),
    ("Angle", Kind::Num, "angle"),
    ("Distance", Kind::Num, "distance"),
    ("Knockout", Kind::Plain, "knockout"),
    ("Type", Kind::Plain, "type"),
    ("Gradient", Kind::Gradient, "gradient"),
];
const ADJUST: &[Prop] = &[
    ("Brightness", Kind::Num, "brightness"),
    ("Contrast", Kind::Num, "contrast"),
    ("Saturation", Kind::Num, "saturation"),
    ("Hue", Kind::Num, "hue"),
];

/// A filter element's container id, property id prefix and properties.
fn spec(element: &str) -> Option<(&'static str, &'static str, &'static [Prop])> {
    Some(match element {
        "DropShadowFilter" => ("DropShadow_Filter", "DropShadow", DROP_SHADOW),
        "BlurFilter" => ("Blur_Filter", "Blur", BLUR),
        "GlowFilter" => ("Glow_Filter", "Glow", GLOW),
        "BevelFilter" => ("Bevel_Filter", "Bevel", BEVEL),
        "GradientGlowFilter" => ("GradientGlow_Filter", "GradientGlow", GRADIENT),
        "GradientBevelFilter" => ("GradientBevel_Filter", "GradientBevel", GRADIENT),
        "AdjustColorFilter" => ("AdjustColor_Filter", "AdjColor", ADJUST),
        _ => return None,
    })
}

fn rgba(color: Option<&str>, alpha: Option<f64>, default: &str) -> u32 {
    let c = color.unwrap_or(default);
    let rgb = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
    let a = (alpha.unwrap_or(1.0) * 255.0).round().clamp(0.0, 255.0) as u32;
    (rgb << 8) | a
}

/// A property's value in a filter (with legacy 5.5's defaults), as the tween writes it.
#[derive(Debug, Clone, PartialEq)]
enum Val {
    Num(f64),
    Plain(String),
    Color(u32),
    Gradient(String, String),
}

fn value_of(f: &Filter, jsfl: &str) -> Val {
    let flag = |b: Option<bool>| Val::Plain(if b == Some(true) { "1" } else { "0" }.into());
    match jsfl {
        "blurX" => Val::Num(f.blur_x.unwrap_or(5.0)),
        "blurY" => Val::Num(f.blur_y.unwrap_or(5.0)),
        "strength" => Val::Num((f.strength.unwrap_or(1.0) * 100.0 * 1e6).round() / 1e6),
        "quality" => Val::Plain(f.quality.unwrap_or(1).to_string()),
        "angle" => Val::Num(f.angle.unwrap_or(45.0)),
        "distance" => Val::Num(f.distance.unwrap_or(5.0)),
        "knockout" => flag(f.knockout),
        "inner" => flag(f.inner),
        "hideObject" => flag(f.hide_object),
        "type" => Val::Plain(
            match f.filter_type.as_deref().unwrap_or("inner") {
                "outer" => "1",
                "full" => "2",
                _ => "0",
            }
            .into(),
        ),
        "color" => Val::Color(rgba(
            f.color.as_deref(),
            f.alpha,
            if f.kind == "GlowFilter" {
                "#FF0000"
            } else {
                "#000000"
            },
        )),
        "shadowColor" => Val::Color(rgba(f.shadow_color.as_deref(), f.shadow_alpha, "#000000")),
        "highlightColor" => Val::Color(rgba(
            f.highlight_color.as_deref(),
            f.highlight_alpha,
            "#FFFFFF",
        )),
        "gradient" => {
            let (mut colors, mut indexes) = (Vec::new(), Vec::new());
            for (_, n) in &f.extra.children {
                let Node::Element(e) = n else { continue };
                if e.name != "GradientEntry" {
                    continue;
                }
                let alpha = e.attr("alpha").and_then(|v| v.parse().ok());
                colors.push(format!("0x{:08x}", rgba(e.attr("color"), alpha, "#000000")));
                let r: f64 = e.attr("ratio").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                indexes.push(((r * 255.0).round() as i64).to_string());
            }
            Val::Gradient(colors.join(","), indexes.join(","))
        }
        "brightness" => Val::Num(f.brightness.unwrap_or(0.0)),
        "contrast" => Val::Num(f.contrast.unwrap_or(0.0)),
        "saturation" => Val::Num(f.saturation.unwrap_or(0.0)),
        "hue" => Val::Num(f.hue.unwrap_or(0.0)),
        _ => Val::Num(0.0),
    }
}

fn keyframe(offset: u32, v: &Val) -> String {
    let tv = num(f64::from(offset) * 1000.0);
    match v {
        Val::Num(n) => {
            let n = num(*n);
            format!(
                "<Keyframe anchor=\"0,{n}\" next=\"0,{n}\" previous=\"0,{n}\" roving=\"0\" timevalue=\"{tv}\"/>"
            )
        }
        Val::Color(c) => format!("<Keyframe roving=\"0\" timevalue=\"{tv}\" value=\"0x{c:08x}\"/>"),
        Val::Gradient(c, i) => {
            format!("<Keyframe colors=\"{c}\" indexes=\"{i}\" roving=\"0\" timevalue=\"{tv}\"/>")
        }
        Val::Plain(_) => String::new(),
    }
}

/// A filter's container, every property keyed at frame 0.
fn container(f: &Filter) -> Option<Element> {
    let (cid, prefix, props) = spec(&f.kind)?;
    let enabled = if f.is_enabled == Some(false) {
        "0"
    } else {
        "1"
    };
    let mut s = format!("<PropertyContainer id=\"{cid}\">");
    for &(suffix, kind, jsfl) in props {
        let v = value_of(f, jsfl);
        if kind == Kind::Plain {
            let Val::Plain(p) = &v else { continue };
            s += &format!(
                "<Property enabled=\"{enabled}\" id=\"{prefix}_{suffix}\" readonly=\"0\" value=\"{p}\" visible=\"1\"/>"
            );
        } else {
            s += &format!(
                "<Property enabled=\"{enabled}\" id=\"{prefix}_{suffix}\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\">{}</Property>",
                keyframe(0, &v)
            );
        }
    }
    s += "</PropertyContainer>";
    let mut e = ide_xfl::xml::parse(s.as_bytes()).ok()?;
    one_line(&mut e);
    Some(e)
}

/// The core's `Filters` container.
fn filters_container(core: &mut Element) -> Option<&mut Element> {
    if core.name == "PropertyContainer" && core.attr("id") == Some("Filters") {
        return Some(core);
    }
    core.children.iter_mut().find_map(|c| match c {
        Node::Element(e) => filters_container(e),
        _ => None,
    })
}

/// The `i`-th filter's container's index among `fc`'s children.
fn nth(fc: &Element, i: usize) -> Option<usize> {
    fc.children
        .iter()
        .enumerate()
        .filter(|(_, c)| matches!(c, Node::Element(e) if e.name == "PropertyContainer"))
        .nth(i)
        .map(|(k, _)| k)
}

fn props_mut(c: &mut Element) -> impl Iterator<Item = &mut Element> {
    c.children.iter_mut().filter_map(|n| match n {
        Node::Element(e) if e.name == "Property" => Some(e),
        _ => None,
    })
}

/// Keys property `p` at `offset` (replacing a key there).
fn put_key(p: &mut Element, offset: u32, k: &str) {
    let Ok(k) = ide_xfl::xml::parse(k.as_bytes()) else {
        return;
    };
    let tv = f64::from(offset) * 1000.0;
    let value: f64 = k
        .attr("anchor")
        .and_then(|a| a.split_once(','))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0.0);
    let mut k = k;
    let mut at = p.children.len();
    for (i, c) in p.children.iter_mut().enumerate() {
        let Node::Element(e) = c else { continue };
        let t: f64 = e
            .attr("timevalue")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        if (t - tv).abs() < 0.5 {
            let old = std::mem::replace(e, k);
            crate::motion::keep_handles(&old, e, value);
            one_line(p);
            return;
        }
        if t > tv {
            at = i;
            break;
        }
    }
    crate::motion::split_at(p, at, tv, value, &mut k);
    p.children.insert(at, Node::Element(k));
    one_line(p);
}

/// Brings the tween's containers in step with the instance's filters (`after`) for `op`.
/// `before`: the instance's filters, and as they are at the playhead.
fn sync(
    core: &mut Element,
    op: &Op,
    after: &[Filter],
    before: [&[Filter]; 2],
) -> Result<(), Error> {
    let fc = filters_container(core).ok_or(Error::Unsupported)?;
    match op {
        Op::Add(_) => {
            if let Some(c) = after.last().and_then(container) {
                fc.children.push(Node::Element(c));
            }
        }
        Op::Remove(i) => {
            if let Some(k) = nth(fc, *i) {
                fc.children.remove(k);
            }
        }
        Op::RemoveAll => fc.children.clear(),
        Op::Order(a, b) => {
            if let Some(k) = nth(fc, *a) {
                let c = fc.children.remove(k);
                let to = nth(fc, *b).unwrap_or(fc.children.len());
                fc.children.insert(to, c);
            }
        }
        Op::Enable(..) | Op::EnableAll(_) | Op::DisableOthers(_) => {
            for (i, f) in after.iter().enumerate() {
                let on = if f.is_enabled == Some(false) {
                    "0"
                } else {
                    "1"
                };
                let Some(k) = nth(fc, i) else { continue };
                if let Node::Element(c) = &mut fc.children[k] {
                    for p in props_mut(c) {
                        if let Some((_, v)) = p.attrs.iter_mut().find(|(n, _)| n == "enabled") {
                            *v = on.into();
                        }
                    }
                }
            }
        }
        Op::Reset(i) => {
            if let Some(k) = nth(fc, *i)
                && let Some(c) = after.get(*i).and_then(container)
            {
                fc.children[k] = Node::Element(c);
            }
        }
        Op::Append(new) => {
            let added = &after[after.len().saturating_sub(new.len())..];
            let new = added.iter().filter_map(container).map(Node::Element);
            fc.children.extend(new);
        }
        Op::Set(_) => {
            // A filter that is as it was keeps its keyframes.
            fc.children = after
                .iter()
                .enumerate()
                .filter_map(|(i, f)| {
                    let was = before.iter().any(|b| b.get(i).is_some_and(|b| same(b, f)));
                    match nth(fc, i).filter(|_| was) {
                        Some(k) => Some(fc.children[k].clone()),
                        None => container(f).map(Node::Element),
                    }
                })
                .collect();
        }
        // Handled by `property`.
        Op::Property(..) => {}
    }
    one_line(fc);
    Ok(())
}

/// A tween filter property's id (`Blur_BlurX`): its filter's element name, JSFL's name for
/// it and whether it's one plain value for the whole tween (quality, knockout, …).
pub fn property_name(id: &str) -> Option<(&'static str, &'static str, bool)> {
    [
        "DropShadowFilter",
        "BlurFilter",
        "GlowFilter",
        "BevelFilter",
        "GradientGlowFilter",
        "GradientBevelFilter",
        "AdjustColorFilter",
    ]
    .into_iter()
    .find_map(|el| {
        let (_, prefix, props) = spec(el)?;
        let suffix = id.strip_prefix(prefix)?.strip_prefix('_')?;
        props
            .iter()
            .find(|q| q.0 == suffix)
            .map(|q| (el, q.2, q.1 == Kind::Plain))
    })
}

/// Whether filter property `name` (JSFL's) of a `kind` filter is keyed in tweens.
fn animated(kind: &str, name: &str) -> bool {
    spec(kind)
        .is_some_and(|(_, _, props)| props.iter().any(|&(_, k, j)| j == name && k != Kind::Plain))
}

/// A filter operation on the elements at `paths` with the playhead at `frame`: as
/// `filters::apply`, and on an instance inside a motion tween the tween follows (see the
/// module notes).
pub fn apply(doc: &Document, paths: &[ElementPath], frame: u32, op: &Op) -> Result<Command, Error> {
    let mut d = doc.clone();
    let mut cmds = Vec::new();
    for p in paths {
        let span = crate::motion::span_of(&d, p, frame);
        let c = match span {
            None => filters::apply(&d, std::slice::from_ref(p), op)?,
            Some((fp, offset)) => in_span(&d, p, &fp, offset, op)?,
        };
        crate::apply(&mut d, &c)?;
        cmds.push(c);
    }
    Ok(Command::Batch(cmds))
}

/// Whether two filters are the same to a tween.
fn same(a: &Filter, b: &Filter) -> bool {
    a.kind == b.kind
        && (a.is_enabled == Some(false)) == (b.is_enabled == Some(false))
        && spec(&a.kind).is_some_and(|(_, _, props)| {
            props
                .iter()
                .all(|p| same_value(&value_of(a, p.2), &value_of(b, p.2)))
        })
}

/// As written (six significant digits): 200° kept as 199.999995… is unchanged.
fn same_value(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::Num(a), Val::Num(b)) => num(*a) == num(*b),
        (a, b) => a == b,
    }
}

/// The instance's filters as the tween has them at `offset` (`base`: its own).
fn shown(doc: &Document, fp: &FramePath, offset: u32, base: &[Filter]) -> Vec<Filter> {
    crate::frame_ref_pub(doc, fp)
        .and_then(|f| ide_tween::xfl::motion_tween(f, offset))
        .and_then(|inst| inst.filters)
        .map(|l| l.iter().cloned().collect())
        .filter(|l: &Vec<Filter>| l.len() == base.len())
        .unwrap_or_else(|| base.to_vec())
}

/// The filters of the element at `path` as they are with the playhead at `frame`: inside a
/// motion tween, the tween's.
pub fn filters_at(doc: &Document, path: &ElementPath, frame: u32) -> Vec<Filter> {
    let base = crate::element(doc, path).map_or_else(Vec::new, filters::get);
    match crate::motion::span_of(doc, path, frame) {
        Some((fp, offset)) => shown(doc, &fp, offset, &base),
        None => base,
    }
}

fn in_span(
    doc: &Document,
    p: &ElementPath,
    fp: &FramePath,
    offset: u32,
    op: &Op,
) -> Result<Command, Error> {
    let e = crate::element(doc, p).ok_or(Error::NoElement)?;
    if !filters::takes_filters(e) {
        return Ok(Command::Batch(Vec::new()));
    }
    let before = filters::get(e);
    if let Op::Property(i, name, v) = op {
        return property(doc, p, fp, offset, (*i, name, v), &before);
    }
    let c1 = filters::apply(doc, std::slice::from_ref(p), op)?;
    let mut d = doc.clone();
    crate::apply(&mut d, &c1)?;
    let after = crate::element(&d, p).map(filters::get).unwrap_or_default();
    let now = shown(doc, fp, offset, &before);
    let c2 = edit_core(&d, fp, |core| sync(core, op, &after, [&before, &now]))?;
    Ok(Command::Batch(vec![c1, c2]))
}

/// A filter's property changed inside a tween: the filters as they are at the frame, with the
/// change; every animatable property whose value there differs from the tween's is keyed. A
/// plain value (quality, knockout, …) changes for the whole tween.
fn property(
    doc: &Document,
    p: &ElementPath,
    fp: &FramePath,
    offset: u32,
    (i, name, v): (usize, &str, &filters::Value),
    base: &[Filter],
) -> Result<Command, Error> {
    let kind = base.get(i).ok_or(Error::NoElement)?.kind.clone();
    let mut list: Vec<Filter> = if offset == 0 {
        base.to_vec()
    } else {
        shown(doc, fp, offset, base)
    };
    filters::set_property(&mut list[i], name, v)?;
    let plain = !animated(&kind, name);
    let mut cmds = Vec::new();
    let mut d = doc.clone();
    if plain || offset == 0 {
        let c = filters::apply(
            doc,
            std::slice::from_ref(p),
            &Op::Property(i, name.to_owned(), v.clone()),
        )?;
        crate::apply(&mut d, &c)?;
        cmds.push(c);
    }
    let mut keys = Vec::new();
    for (j, f) in list.iter().enumerate() {
        let Some((_, prefix, props)) = spec(&f.kind) else {
            continue;
        };
        for &(suffix, k, jsfl) in props {
            if k == Kind::Plain {
                continue;
            }
            let want = value_of(f, jsfl);
            let now = current(&d, fp, offset, j, &base[j], jsfl);
            if !same_value(&want, &now) {
                keys.push((j, format!("{prefix}_{suffix}"), want));
            }
        }
    }
    let plain_value = plain.then(|| value_of(&list[i], name));
    let id = spec(&kind)
        .and_then(|(_, prefix, props)| {
            props
                .iter()
                .find(|q| q.2 == name)
                .map(|q| format!("{prefix}_{}", q.0))
        })
        .unwrap_or_default();
    if keys.is_empty() && plain_value.is_none() {
        return Ok(Command::Batch(cmds));
    }
    cmds.push(edit_core(&d, fp, |core| {
        let fc = filters_container(core).ok_or(Error::Unsupported)?;
        for (j, pid, want) in &keys {
            let Some(k) = nth(fc, *j) else { continue };
            let Node::Element(c) = &mut fc.children[k] else {
                continue;
            };
            if let Some(prop) = props_mut(c).find(|q| q.attr("id") == Some(pid.as_str())) {
                put_key(prop, offset, &keyframe(offset, want));
            }
        }
        if let Some(Val::Plain(val)) = &plain_value
            && let Some(k) = nth(fc, i)
            && let Node::Element(c) = &mut fc.children[k]
            && let Some(prop) = props_mut(c).find(|q| q.attr("id") == Some(id.as_str()))
            && let Some((_, old)) = prop.attrs.iter_mut().find(|(n, _)| n == "value")
        {
            *old = val.clone();
        }
        one_line(fc);
        Ok(())
    })?);
    Ok(Command::Batch(cmds))
}

/// Property `name` of filter `i` as the tween has it at `offset`.
fn current(doc: &Document, fp: &FramePath, offset: u32, i: usize, f: &Filter, name: &str) -> Val {
    let base = value_of(f, name);
    let Some((_, prefix, props)) = spec(&f.kind) else {
        return base;
    };
    let Some(&(suffix, _, _)) = props.iter().find(|q| q.2 == name) else {
        return base;
    };
    let id = format!("{prefix}_{suffix}");
    let Some(m) = crate::frame_ref_pub(doc, fp).and_then(ide_tween::xfl::motion_object) else {
        return base;
    };
    let Some(p) = m.filter_property(i, &id) else {
        return base;
    };
    let t = m.eased(p, f64::from(offset));
    match base {
        Val::Num(_) => p.value(t).map_or(base, Val::Num),
        Val::Color(_) => p.color(t).map_or(base, Val::Color),
        other => other,
    }
}

/// Values a `Value` might take, for tests.
#[cfg(test)]
fn v(n: f64) -> filters::Value {
    filters::Value::Num(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_as_legacy() {
        let f = filters::new_filter("BlurFilter");
        let c = container(&f).unwrap();
        let s = String::from_utf8(ide_xfl::xml::XmlDoc::new(c).to_bytes()).unwrap();
        assert!(s.contains("<PropertyContainer id=\"Blur_Filter\"><Property enabled=\"1\" id=\"Blur_BlurX\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\"><Keyframe anchor=\"0,5\" next=\"0,5\" previous=\"0,5\" roving=\"0\" timevalue=\"0\"/></Property><Property enabled=\"1\" id=\"Blur_BlurY\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\"><Keyframe anchor=\"0,5\" next=\"0,5\" previous=\"0,5\" roving=\"0\" timevalue=\"0\"/></Property><Property enabled=\"1\" id=\"Blur_Quality\" readonly=\"0\" value=\"1\" visible=\"1\"/></PropertyContainer>"), "{s}");
        let g = container(&filters::new_filter("GradientBevelFilter")).unwrap();
        let s = String::from_utf8(ide_xfl::xml::XmlDoc::new(g).to_bytes()).unwrap();
        assert!(s.contains("<Keyframe colors=\"0xffffffff,0xff000000,0x000000ff\" indexes=\"0,128,255\" roving=\"0\" timevalue=\"0\"/>"), "{s}");
        assert!(
            s.contains("id=\"GradientBevel_Type\" readonly=\"0\" value=\"0\""),
            "{s}"
        );
        let gg = container(&filters::new_filter("GradientGlowFilter")).unwrap();
        let s = String::from_utf8(ide_xfl::xml::XmlDoc::new(gg).to_bytes()).unwrap();
        assert!(
            s.contains("colors=\"0xffffff00,0x000000ff\" indexes=\"0,255\""),
            "{s}"
        );
        assert!(
            s.contains("id=\"GradientGlow_Type\" readonly=\"0\" value=\"1\""),
            "{s}"
        );
        let mut ds = filters::new_filter("DropShadowFilter");
        filters::set_property(&mut ds, "strength", &v(50.0)).unwrap();
        let s = String::from_utf8(ide_xfl::xml::XmlDoc::new(container(&ds).unwrap()).to_bytes())
            .unwrap();
        assert!(s.contains("anchor=\"0,50\""), "{s}");
        assert!(s.contains("id=\"DropShadow_Color\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\"><Keyframe roving=\"0\" timevalue=\"0\" value=\"0x000000ff\"/>"), "{s}");
    }
}
