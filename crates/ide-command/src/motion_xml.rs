//! Motion XML: Commands ▸ Copy Motion as XML, Export Motion XML and Import Motion XML, as legacy
//! 5.5's commands write and read it (its README has the rules): the `<Motion>` of `fl.motion`, with
//! a source instance and keyframes holding what changes from it.
//!
//! - A keyframe's x, y and turn are differences from the source, its scales ratios; each is
//!   written only where it changes. Read back, what isn't given keeps the value before it.
//! - The color effect stays until the next one too (`<Color/>` ends it); the blend mode,
//!   cache as bitmap and the tween's settings are each keyframe's own.
//! - Once a keyframe has filters all do, one it lacks as a copy without effect.
//! - A motion tween is written a keyframe per frame (legacy 5.5 writes its first alone, losing
//!   the motion).

use ide_model::element::SymbolInstance;
use ide_model::geom::{ColorTransform, Matrix, Point};
use ide_model::node::Wrapped;
use ide_model::style::Filter;
use ide_model::{Document, Frame, Item, Layer, List, PageElement};
use ide_tween::{Affine, Parts, compose, decompose};
use ide_xfl::xml::{Element, escape_attr};

use crate::classic_motion::{Flags, instance, paste_from, tp, tp_stage};
use crate::frames::{Clip, MAX_FRAMES};

/// The kinds of filter `fl.motion` has (no Adjust Color).
const FILTERS: [&str; 6] = [
    "BlurFilter",
    "DropShadowFilter",
    "GlowFilter",
    "BevelFilter",
    "GradientGlowFilter",
    "GradientBevelFilter",
];

/// The properties with an ease of their own, in the order legacy 5.5 writes them.
const TARGETS: [&str; 5] = ["position", "scale", "rotation", "color", "filters"];

fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k + 0.0
}

/// `name="value"` after a space.
fn attr(out: &mut String, name: &str, v: impl std::fmt::Display) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    escape_attr(&v.to_string(), out);
    out.push('"');
}

// ---------------------------------------------------------------------------------- Writing

/// A keyframe's place, size and turn (degrees), relative to the source's.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    x: f64,
    y: f64,
    scale_x: f64,
    scale_y: f64,
    skew_x: f64,
    skew_y: f64,
}

/// Where an instance is, to the twip, and its scales and turn.
fn parts(i: &SymbolInstance) -> ((f64, f64), Parts) {
    let m = i
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], Matrix::values);
    let at = tp_stage(i);
    let twip = |v: f64| (v * 20.0).round() / 20.0;
    ((twip(at.0), twip(at.1)), decompose(&Affine::from_array(m)))
}

/// A scale to three decimals, an angle in degrees to one.
fn pose(i: &SymbolInstance, source: &SymbolInstance) -> Pose {
    let ((x0, y0), p0) = parts(source);
    let ((x, y), p) = parts(i);
    let ratio = |a: f64, b: f64| {
        if b.abs() < 1e-12 {
            1.0
        } else {
            round(a / b, 3)
        }
    };
    let turn = |a: f64, b: f64| round((a - b).to_degrees(), 1);
    Pose {
        x: x - x0,
        y: y - y0,
        scale_x: ratio(p.scale_x, p0.scale_x),
        scale_y: ratio(p.scale_y, p0.scale_y),
        skew_x: turn(p.skew_x, p0.skew_x),
        skew_y: turn(p.skew_y, p0.skew_y),
    }
}

/// A motion tween's frames as keyframes, where it changes.
fn untweened(clip: Clip) -> Clip {
    let mut out = Clip::new();
    for f in clip {
        if f.motion_object.is_none() {
            out.push(f);
            continue;
        }
        let (at, n) = (f.index.unwrap_or(0), f.duration());
        let mut last: Option<PageElement> = None;
        for o in 0..n {
            let e = ide_tween::xfl::motion_target(&f, o);
            if o > 0 && (e.is_none() || e == last) {
                if let Some(k) = out.last_mut() {
                    k.duration = Some(k.duration() + 1);
                }
                continue;
            }
            let mut list = List::new("elements");
            list.items.extend(e.clone().map(Item::Typed));
            out.push(Frame {
                index: Some(at + o),
                name: f.name.clone().filter(|_| o == 0),
                elements: Some(list),
                ..Default::default()
            });
            last = e;
        }
    }
    out
}

/// Each keyframe's filters with those only other keyframes have added, without effect, so that
/// all list the same filters in the same order.
fn aligned(lists: &[Vec<Filter>]) -> Vec<Vec<Filter>> {
    // The order: each list's filters merged in turn, those new before those it skips. A slot
    // holds its kind and the first filter that has it; `at[k]` the slots of list k's filters.
    let mut slots: Vec<(usize, Filter)> = Vec::new();
    let mut at: Vec<Vec<usize>> = Vec::new();
    for l in lists {
        // The longest run of kinds common to the slots and the list.
        let (n, m) = (slots.len(), l.len());
        let mut len = vec![vec![0u32; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                len[i][j] = if slots[i].1.kind == l[j].kind {
                    len[i + 1][j + 1] + 1
                } else {
                    len[i + 1][j].max(len[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        let (mut merged, mut mine) = (Vec::new(), Vec::new());
        let mut next = slots.iter().map(|s| s.0 + 1).max().unwrap_or(0);
        while i < n || j < m {
            if i < n && j < m && slots[i].1.kind == l[j].kind {
                mine.push(slots[i].0);
                merged.push(slots[i].clone());
                (i, j) = (i + 1, j + 1);
            } else if j < m && len[i][j + 1] >= if i < n { len[i + 1][j] } else { 0 } {
                mine.push(next);
                merged.push((next, l[j].clone()));
                next += 1;
                j += 1;
            } else {
                merged.push(slots[i].clone());
                i += 1;
            }
        }
        slots = merged;
        at.push(mine);
    }
    let on = |f: &Filter| f.is_enabled != Some(false);
    lists
        .iter()
        .zip(&at)
        .map(|(l, mine)| {
            slots
                .iter()
                .filter_map(|(id, f)| match mine.iter().position(|m| m == id) {
                    Some(k) => on(&l[k]).then(|| l[k].clone()),
                    None => on(f).then(|| {
                        let mut f = f.clone();
                        f.blur_x = Some(0.0);
                        f.blur_y = Some(0.0);
                        f.hide_object = None;
                        if f.kind != "BlurFilter" {
                            f.strength = Some(0.0);
                            if f.kind != "GlowFilter" {
                                f.distance = Some(0.0);
                            }
                        }
                        f
                    }),
                })
                .collect()
        })
        .collect()
}

/// `<Color …/>`'s attributes for a color effect (none: no effect).
fn color_attrs(c: Option<&ColorTransform>) -> String {
    let mut out = String::new();
    let Some(c) = c else { return out };
    let two = |v: f64| round(v, 2);
    if let Some(b) = c.brightness {
        attr(&mut out, "brightness", two(b));
    } else if let Some(t) = c.tint_multiplier {
        attr(
            &mut out,
            "tintColor",
            hex(c.tint_color.as_deref(), "#000000"),
        );
        attr(&mut out, "tintMultiplier", two(t));
    } else {
        let [r, g, b, a, ro, go, bo, ao] = ide_tween::xfl::color_terms(Some(c));
        if !c.advanced && [r, g, b, ro, go, bo, ao] == [1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0] {
            if a != 1.0 {
                attr(&mut out, "alphaMultiplier", two(a));
            }
        } else {
            for (n, v) in [
                ("redMultiplier", two(r)),
                ("greenMultiplier", two(g)),
                ("blueMultiplier", two(b)),
                ("alphaMultiplier", two(a)),
                ("redOffset", ro),
                ("greenOffset", go),
                ("blueOffset", bo),
                ("alphaOffset", ao),
            ] {
                attr(&mut out, n, v);
            }
        }
    }
    out
}

/// `#RRGGBB` as `0xRRGGBB`.
fn hex(c: Option<&str>, default: &str) -> String {
    format!("0x{}", c.unwrap_or(default).trim_start_matches('#'))
}

fn filter_xml(f: &Filter) -> String {
    let n = |v: Option<f64>, d: f64| round(v.unwrap_or(d), 3);
    let alpha = |v: Option<f64>| round(v.unwrap_or(1.0), 2);
    let on = |v: Option<bool>| v == Some(true);
    let k = f.kind.as_str();
    let mut s = format!("<filters:{k}");
    let a = &mut s;
    if !matches!(k, "BlurFilter" | "GlowFilter") {
        attr(a, "distance", n(f.distance, 5.0));
        attr(a, "angle", n(f.angle, 45.0));
    }
    match k {
        "DropShadowFilter" => {
            attr(a, "color", hex(f.color.as_deref(), "#000000"));
            attr(a, "alpha", alpha(f.alpha));
        }
        "BevelFilter" => {
            attr(
                a,
                "highlightColor",
                hex(f.highlight_color.as_deref(), "#FFFFFF"),
            );
            attr(a, "highlightAlpha", alpha(f.highlight_alpha));
            attr(a, "shadowColor", hex(f.shadow_color.as_deref(), "#000000"));
            attr(a, "shadowAlpha", alpha(f.shadow_alpha));
        }
        "GradientGlowFilter" | "GradientBevelFilter" => {
            let es = crate::filters::gradient_entries(f);
            let list = |g: &dyn Fn(&(u32, f64, f64)) -> String| {
                format!("[{}]", es.iter().map(g).collect::<Vec<_>>().join(","))
            };
            attr(
                a,
                "ratios",
                list(&|e| ((e.2 * 255.0).round() as u32).to_string()),
            );
            attr(a, "colors", list(&|e| format!("0x{:06X}", e.0)));
            attr(a, "alphas", list(&|e| round(e.1, 2).to_string()));
        }
        _ => {}
    }
    attr(a, "blurX", n(f.blur_x, 5.0));
    attr(a, "blurY", n(f.blur_y, 5.0));
    if k == "GlowFilter" {
        attr(a, "color", hex(f.color.as_deref(), "#FF0000"));
        attr(a, "alpha", alpha(f.alpha));
    }
    if k != "BlurFilter" {
        attr(a, "strength", n(f.strength, 1.0));
    }
    attr(a, "quality", f.quality.unwrap_or(1));
    match k {
        "DropShadowFilter" | "GlowFilter" => attr(a, "inner", on(f.inner)),
        "BlurFilter" => {}
        _ => attr(a, "type", f.filter_type.as_deref().unwrap_or("inner")),
    }
    if k != "BlurFilter" {
        attr(a, "knockout", on(f.knockout));
    }
    if k == "DropShadowFilter" {
        attr(a, "hideObject", on(f.hide_object));
    }
    s + "/>"
}

fn ease_xml(out: &mut String, target: Option<&str>, pts: &[(f64, f64)]) {
    out.push_str("\t\t\t<CustomEase");
    if let Some(t) = target {
        attr(out, "target", t);
    }
    out.push_str(">\n");
    // As legacy 5.5 rounds them (0.7 is written 0.7000000000000001).
    let n = |v: f64| (v / 1e-5).round() * 1e-5;
    for &(x, y) in &pts[1..pts.len() - 1] {
        out.push_str("\t\t\t\t<geom:Point");
        attr(out, "x", n(x));
        attr(out, "y", n(y));
        out.push_str("/>\n");
    }
    out.push_str("\t\t\t</CustomEase>\n");
}

/// The motion of frames `from..to` of `layer` as XML.
pub fn export(doc: &Document, layer: &Layer, from: u32, to: u32) -> Result<String, &'static str> {
    let clip = untweened(crate::classic_motion::copy(layer, from, to)?);
    let source = clip
        .first()
        .and_then(instance)
        .cloned()
        .ok_or("For copy motion, the first selected frame should have content.")?;
    let name = source.library_item_name.as_deref().unwrap_or("");
    let mut out = String::new();
    let o = &mut out;

    o.push_str("<Motion");
    attr(o, "duration", clip.iter().map(Frame::duration).sum::<u32>());
    o.push_str(
        " xmlns=\"fl.motion.*\" xmlns:geom=\"flash.geom.*\" xmlns:filters=\"flash.filters.*\">\n\t<source>\n\t\t<Source",
    );
    let ((x, y), p) = parts(&source);
    let (skew_x, skew_y) = (
        round(p.skew_x.to_degrees(), 1),
        round(p.skew_y.to_degrees(), 1),
    );
    attr(o, "frameRate", doc.dom.frame_rate());
    attr(o, "x", x);
    attr(o, "y", y);
    attr(o, "scaleX", round(p.scale_x, 3));
    attr(o, "scaleY", round(p.scale_y, 3));
    if skew_x == skew_y {
        attr(o, "rotation", skew_x);
    } else {
        attr(o, "skewX", skew_x);
        attr(o, "skewY", skew_y);
    }
    let kind = match source.symbol_type.as_deref() {
        Some("graphic") => "graphic",
        Some("button") => "button",
        _ => "movie clip",
    };
    attr(o, "elementType", kind);
    if let Some(n) = source.name.as_deref().filter(|n| !n.is_empty()) {
        attr(o, "instanceName", n);
    }
    attr(o, "symbolName", name);
    let b = crate::deco::symbol_bounds(doc, name).unwrap_or_default();
    let (w, h) = (b.2 - b.0, b.3 - b.1);
    let (px, py) = tp(&source);
    let part = |v: f64, size: f64| if size > 0.0 { v / size } else { 0.0 };
    o.push_str(">\n\t\t\t<dimensions>\n\t\t\t\t<geom:Rectangle");
    attr(o, "left", b.0);
    attr(o, "top", b.1);
    attr(o, "width", w);
    attr(o, "height", h);
    o.push_str("/>\n\t\t\t</dimensions>\n\t\t\t<transformationPoint>\n\t\t\t\t<geom:Point");
    attr(o, "x", part(px - b.0, w));
    attr(o, "y", part(py - b.1, h));
    o.push_str("/>\n\t\t\t</transformationPoint>\n\t\t</Source>\n\t</source>\n");

    // Each keyframe's filters; those without an instance take no part.
    let lists: Vec<Vec<Filter>> = clip
        .iter()
        .filter_map(instance)
        .map(|i| {
            i.filters
                .iter()
                .flat_map(List::iter)
                .filter(|f| FILTERS.contains(&f.kind.as_str()))
                .cloned()
                .collect()
        })
        .collect();
    let mut filters = aligned(&lists).into_iter();
    let mut last = pose(&source, &source);
    let mut colored = false;
    for f in &clip {
        let i = instance(f);
        let tweened = f.tween_type.as_deref() == Some("motion");
        let curves: Vec<_> = TARGETS
            .iter()
            .map(|t| (*t, crate::custom_ease::get(f, t)))
            .filter(|(_, p)| p.len() >= 4)
            .collect();
        let custom = tweened && f.has_custom_ease == Some(true);
        let each = custom && f.use_single_ease_curve == Some(false) && !curves.is_empty();

        o.push_str("\n\t<Keyframe");
        attr(o, "index", f.index.unwrap_or(0));
        if let Some(n) = f.name.as_deref().filter(|n| !n.is_empty()) {
            attr(o, "label", n);
        }
        if i.is_none() {
            attr(o, "blank", true);
        }
        if tweened {
            let turns = f.motion_tween_rotate_times.unwrap_or(1);
            match f.motion_tween_rotate.as_deref() {
                Some(d @ ("clockwise" | "counter-clockwise")) => {
                    let d = if d == "clockwise" { "cw" } else { "ccw" };
                    attr(o, "rotateDirection", d);
                    attr(o, "rotateTimes", turns);
                }
                Some("none") => attr(o, "rotateDirection", "none"),
                _ => {}
            }
            if f.motion_tween_orient_to_path == Some(true) {
                attr(o, "orientToPath", true);
            }
            if f.motion_tween_scale == Some(false) {
                attr(o, "tweenScale", false);
            }
            if f.motion_tween_snap == Some(true) {
                attr(o, "tweenSnap", true);
            }
            if f.motion_tween_sync == Some(true) {
                attr(o, "tweenSync", true);
            }
        }
        let mut inside = String::new();
        if let Some(i) = i {
            if let Some(b) = i.blend_mode.as_deref().filter(|b| *b != "normal") {
                attr(o, "blendMode", b);
            }
            if i.cache_as_bitmap == Some(true) {
                attr(o, "cacheAsBitmap", true);
            }
            if i.symbol_type.as_deref() == Some("graphic") {
                attr(o, "loop", i.loop_mode.as_deref().unwrap_or("loop"));
                if let Some(n) = i.first_frame.filter(|n| *n != 0) {
                    attr(o, "firstFrame", n);
                }
            }
            let p = pose(i, &source);
            if p.x != last.x {
                attr(o, "x", p.x);
            }
            if p.y != last.y {
                attr(o, "y", p.y);
            }
            if p.scale_x != last.scale_x || each {
                attr(o, "scaleX", p.scale_x);
            }
            if p.scale_y != last.scale_y || each {
                attr(o, "scaleY", p.scale_y);
            }
            if (p.skew_x, p.skew_y) != (last.skew_x, last.skew_y) || each {
                if p.skew_x == p.skew_y {
                    attr(o, "rotation", p.skew_x);
                } else {
                    attr(o, "skewX", p.skew_x);
                    attr(o, "skewY", p.skew_y);
                }
            }
            last = p;
            let c = color_attrs(i.color.as_ref().and_then(|c| c.get()));
            if !c.is_empty() || colored || each {
                inside += &format!("\t\t<color>\n\t\t\t<Color{c}/>\n\t\t</color>\n");
            }
            colored = !c.is_empty();
        }
        if tweened {
            inside += "\t\t<tweens>\n";
            let all = crate::custom_ease::get(f, "all");
            if each {
                for (t, p) in &curves {
                    ease_xml(&mut inside, Some(t), p);
                }
            } else if custom && all.len() >= 4 {
                ease_xml(&mut inside, None, &all);
            } else {
                inside += "\t\t\t<SimpleEase";
                let a = f64::from(-f.acceleration.unwrap_or(0)) / 100.0;
                attr(&mut inside, "ease", a + 0.0);
                inside += "/>\n";
            }
            inside += "\t\t</tweens>\n";
        }
        if i.is_some()
            && let Some(l) = filters.next()
            && !l.is_empty()
        {
            inside += "\t\t<filters>\n";
            for f in &l {
                inside += &format!("\t\t\t{}\n", filter_xml(f));
            }
            inside += "\t\t</filters>\n";
        }
        if inside.is_empty() {
            o.push_str("/>\n");
        } else {
            o.push_str(">\n");
            o.push_str(&inside);
            o.push_str("\t</Keyframe>\n");
        }
    }
    o.push_str("</Motion>");
    Ok(out)
}

// ---------------------------------------------------------------------------------- Reading

/// A Motion XML file read: its frames, to paste with [`Motion::pasted`].
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    frames: Clip,
    source: SymbolInstance,
    /// The transformation point as a fraction of the symbol's bounds.
    point: Option<(f64, f64)>,
}

/// An attribute's number; one that isn't (legacy 5.5 can write `NaN`) as if left out.
fn number(e: &Element, name: &str) -> Option<f64> {
    e.attr(name)?
        .trim()
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && v.abs() <= 1e6)
}

fn truth(e: &Element, name: &str) -> Option<bool> {
    match e.attr(name)?.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// `0xRRGGBB`, `#RRGGBB` or a decimal number.
fn rgb(s: &str) -> Option<u32> {
    let s = s.trim();
    let v = match s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .or_else(|| s.strip_prefix('#'))
    {
        Some(h) => u32::from_str_radix(h, 16).ok()?,
        None => s.parse().ok()?,
    };
    (v <= 0xFF_FFFF).then_some(v)
}

/// An element's name without its namespace's prefix.
fn local(e: &Element) -> &str {
    e.name.rsplit(':').next().unwrap_or(&e.name)
}

fn child<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    e.elements().find(|c| local(c) == name)
}

/// An instance placed so that its transformation point (its origin) is at `p`.
fn placed(p: &Pose) -> SymbolInstance {
    let (a, b, c, d) = compose(&Parts {
        scale_x: p.scale_x,
        scale_y: p.scale_y,
        skew_x: p.skew_x.to_radians(),
        skew_y: p.skew_y.to_radians(),
    });
    SymbolInstance {
        matrix: Some(Wrapped::new(
            "matrix",
            Matrix {
                a: Some(a),
                b: Some(b),
                c: Some(c),
                d: Some(d),
                tx: Some(p.x),
                ty: Some(p.y),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// `<Color>` as a color effect; `None` without one.
fn color(e: &Element) -> Option<ColorTransform> {
    let unit = |n: &str| number(e, n).map(|v| v.clamp(-1.0, 1.0));
    let mut c = ColorTransform::default();
    if let Some(b) = unit("brightness") {
        c.brightness = Some(b);
    } else if let Some(t) = unit("tintMultiplier") {
        c.tint_multiplier = Some(t.max(0.0));
        c.tint_color = Some(format!(
            "#{:06X}",
            e.attr("tintColor").and_then(rgb).unwrap_or(0)
        ));
    } else {
        let m = |n: &str| {
            unit(n)
                .map(|v| (v * 256.0).round() / 256.0)
                .filter(|v| *v != 1.0)
        };
        let o = |n: &str| {
            number(e, n)
                .map(|v| v.round().clamp(-255.0, 255.0) + 0.0)
                .filter(|v| *v != 0.0)
        };
        c.red_multiplier = m("redMultiplier");
        c.green_multiplier = m("greenMultiplier");
        c.blue_multiplier = m("blueMultiplier");
        c.alpha_multiplier = m("alphaMultiplier");
        c.red_offset = o("redOffset");
        c.green_offset = o("greenOffset");
        c.blue_offset = o("blueOffset");
        c.alpha_offset = o("alphaOffset");
    }
    if c == ColorTransform::default() {
        return None;
    }
    c.advanced = e.attr("redMultiplier").is_some();
    Some(c)
}

fn filter(e: &Element) -> Option<Filter> {
    let kind = local(e);
    if !FILTERS.contains(&kind) {
        return None;
    }
    let blur = |n: &str| number(e, n).map(|v| v.clamp(0.0, 255.0));
    let alpha = |n: &str| {
        number(e, n).map(|v| crate::filters::sig15((v.clamp(0.0, 1.0) * 255.0).round() / 255.0))
    };
    let color = |n: &str| e.attr(n).and_then(rgb).map(|c| format!("#{c:06X}"));
    let mut f = crate::filters::new_filter(kind);
    f.blur_x = blur("blurX");
    f.blur_y = blur("blurY");
    f.quality = number(e, "quality").map(|v| v.clamp(1.0, 3.0) as u32);
    if kind != "BlurFilter" {
        f.strength = number(e, "strength").map(|v| v.clamp(0.0, 255.0));
        f.knockout = truth(e, "knockout");
        if kind != "GlowFilter" {
            f.distance = number(e, "distance").map(|v| v.clamp(-255.0, 255.0));
            f.angle = number(e, "angle");
        }
    }
    match kind {
        "DropShadowFilter" | "GlowFilter" => {
            f.color = color("color");
            f.alpha = alpha("alpha");
            f.inner = truth(e, "inner");
            if kind == "DropShadowFilter" {
                f.hide_object = truth(e, "hideObject");
            }
        }
        "BlurFilter" => {}
        _ => {
            if let Some(t) = e.attr("type")
                && matches!(t, "inner" | "outer" | "full")
            {
                f.filter_type = Some(t.to_owned());
            }
        }
    }
    if kind == "BevelFilter" {
        f.highlight_color = color("highlightColor");
        f.highlight_alpha = alpha("highlightAlpha");
        f.shadow_color = color("shadowColor");
        f.shadow_alpha = alpha("shadowAlpha");
    }
    if matches!(kind, "GradientGlowFilter" | "GradientBevelFilter") {
        let list = |n: &str| {
            let s = e.attr(n).unwrap_or("").trim();
            s.trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(|v| v.trim().to_owned())
                .collect::<Vec<_>>()
        };
        let unit = |s: &String| s.parse().ok().filter(|v: &f64| v.is_finite());
        // (A gradient has 15 colors at most.)
        let es: Vec<(u32, f64, f64)> = list("colors")
            .iter()
            .zip(&list("alphas"))
            .zip(&list("ratios"))
            .take(15)
            .filter_map(|((c, a), r)| {
                Some((
                    rgb(c)?,
                    unit(a)?.clamp(0.0, 1.0),
                    unit(r)?.clamp(0.0, 255.0) / 255.0,
                ))
            })
            .collect();
        if !es.is_empty() {
            crate::filters::set_gradient_entries(&mut f, es);
        }
    }
    crate::filters::normalize(&mut f);
    Some(f)
}

/// A keyframe's `<tweens>` as a classic tween with its settings.
fn tween(f: &mut Frame, k: &Element, tweens: &Element) {
    let rotate = match k.attr("rotateDirection") {
        Some("cw") => "clockwise",
        Some("ccw") => "counter-clockwise",
        Some("none") => "none",
        _ => "auto",
    };
    crate::frames::set_classic(
        f,
        &crate::frames::ClassicSettings {
            rotate,
            times: number(k, "rotateTimes").map_or(1, |v| v.clamp(0.0, 65535.0) as u32),
            scale: truth(k, "tweenScale") != Some(false),
            sync: truth(k, "tweenSync") == Some(true),
            snap: truth(k, "tweenSnap") == Some(true),
            orient: truth(k, "orientToPath") == Some(true),
        },
    );
    let simple = |e: &Element| {
        number(e, "ease").map_or(0, |v| -((v.clamp(-1.0, 1.0) * 100.0).round() as i32))
    };
    let curve = |e: &Element| -> Option<Vec<(f64, f64)>> {
        if local(e) == "SimpleEase" {
            return Some(crate::custom_ease::from_acceleration(simple(e)));
        }
        let mut pts = vec![(0.0, 0.0)];
        for p in e.elements().filter(|p| local(p) == "Point") {
            pts.push((
                number(p, "x").unwrap_or(0.0).clamp(0.0, 1.0),
                number(p, "y").unwrap_or(0.0),
            ));
        }
        pts.push((1.0, 1.0));
        (pts.len() >= 4 && (pts.len() - 1).is_multiple_of(3)).then_some(pts)
    };
    let eases = || {
        tweens
            .elements()
            .filter(|e| matches!(local(e), "SimpleEase" | "CustomEase"))
    };
    let of = |e: &Element| {
        e.attr("target")
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    // Eases of their own for some properties, else one for all.
    for e in eases() {
        if let Some(t) = of(e).filter(|t| TARGETS.contains(&t.as_str()))
            && let Some(p) = curve(e)
        {
            f.custom_eases.retain(|(x, _)| *x != t);
            f.custom_eases.push((t, p));
        }
    }
    if !f.custom_eases.is_empty() {
        f.use_single_ease_curve = Some(false);
        f.has_custom_ease = Some(true);
    } else if let Some(e) = eases().find(|e| of(e).is_none()) {
        if local(e) == "SimpleEase" {
            f.acceleration = Some(simple(e)).filter(|a| *a != 0);
        } else if let Some(p) = curve(e) {
            f.custom_eases.push(("all".into(), p));
            f.has_custom_ease = Some(true);
        }
    }
    crate::custom_ease::write(f);
}

/// Reads a Motion XML file.
pub fn parse(bytes: &[u8]) -> Result<Motion, String> {
    let root = ide_xfl::xml::parse(bytes).map_err(|e| format!("not a Motion XML file: {e}"))?;
    if local(&root) != "Motion" {
        return Err("not a Motion XML file".into());
    }
    let src = child(&root, "source").and_then(|s| child(s, "Source"));
    let get = |n: &str| src.and_then(|s| number(s, n));
    let turn = get("rotation").unwrap_or(0.0);
    let base = Pose {
        x: get("x").unwrap_or(0.0),
        y: get("y").unwrap_or(0.0),
        scale_x: get("scaleX").unwrap_or(1.0),
        scale_y: get("scaleY").unwrap_or(1.0),
        skew_x: get("skewX").unwrap_or(turn),
        skew_y: get("skewY").unwrap_or(turn),
    };
    let point = src
        .and_then(|s| child(s, "transformationPoint"))
        .and_then(|p| child(p, "Point"))
        .and_then(|p| Some((number(p, "x")?, number(p, "y")?)));

    // The keyframes by frame, the last of two on one frame.
    let mut keys = std::collections::BTreeMap::new();
    for k in root.elements().filter(|e| local(e) == "Keyframe") {
        let at = number(k, "index").unwrap_or(0.0);
        if (0.0..f64::from(MAX_FRAMES)).contains(&at) {
            keys.insert(at as u32, k);
        }
    }
    let Some((&end, _)) = keys.last_key_value() else {
        return Err("no keyframes in the file".into());
    };
    let duration =
        number(&root, "duration").map_or(0, |d| d.clamp(0.0, f64::from(MAX_FRAMES)) as u32);
    let duration = duration.max(end + 1);

    // Frames before the first keyframe show the source.
    let first = Element::new("Keyframe");
    keys.entry(0).or_insert(&first);
    let starts: Vec<u32> = keys.keys().copied().collect();
    let mut at = Pose {
        x: 0.0,
        y: 0.0,
        scale_x: 1.0,
        scale_y: 1.0,
        skew_x: 0.0,
        skew_y: 0.0,
    };
    let mut effect: Option<ColorTransform> = None;
    let (mut frames, mut lists) = (Clip::new(), Vec::new());
    for (n, (&index, k)) in keys.iter().enumerate() {
        let mut f = Frame {
            index: Some(index),
            duration: Some(starts.get(n + 1).copied().unwrap_or(duration) - index)
                .filter(|d| *d > 1),
            key_mode: Some(crate::frames::KEY_PLAIN),
            ..Default::default()
        };
        if let Some(l) = k.attr("label").filter(|l| !l.is_empty()) {
            f.name = Some(l.to_owned());
            f.label_type = Some("name".into());
        }
        if let Some(t) = child(k, "tweens") {
            tween(&mut f, k, t);
        }
        let mut list = List::new("elements");
        if truth(k, "blank") != Some(true) {
            for (n, v) in [
                ("x", &mut at.x),
                ("y", &mut at.y),
                ("scaleX", &mut at.scale_x),
                ("scaleY", &mut at.scale_y),
            ] {
                *v = number(k, n).unwrap_or(*v);
            }
            let turn = number(k, "rotation");
            at.skew_x = number(k, "skewX").or(turn).unwrap_or(at.skew_x);
            at.skew_y = number(k, "skewY").or(turn).unwrap_or(at.skew_y);
            let mut i = placed(&Pose {
                x: base.x + at.x,
                y: base.y + at.y,
                scale_x: base.scale_x * at.scale_x,
                scale_y: base.scale_y * at.scale_y,
                skew_x: base.skew_x + at.skew_x,
                skew_y: base.skew_y + at.skew_y,
            });
            if let Some(c) = child(k, "color") {
                effect = child(c, "Color").and_then(color);
            }
            i.color = effect.clone().map(|c| Wrapped::new("color", c));
            i.blend_mode = k
                .attr("blendMode")
                .filter(|b| *b != "normal" && crate::filters::BLEND_MODES.contains(b))
                .map(str::to_owned);
            i.cache_as_bitmap = truth(k, "cacheAsBitmap").filter(|c| *c);
            i.loop_mode = k
                .attr("loop")
                .filter(|l| matches!(*l, "loop" | "play once" | "single frame"))
                .map(str::to_owned);
            i.first_frame =
                number(k, "firstFrame").map(|v| v.clamp(0.0, f64::from(MAX_FRAMES)) as u32);
            lists.push(
                child(k, "filters")
                    .into_iter()
                    .flat_map(Element::elements)
                    .filter_map(filter)
                    .collect::<Vec<_>>(),
            );
            list.items.push(Item::Typed(PageElement::SymbolInstance(i)));
        }
        f.elements = Some(list);
        frames.push(f);
    }
    let mut filters = aligned(&lists).into_iter();
    for e in frames
        .iter_mut()
        .flat_map(|f| f.elements.iter_mut())
        .flat_map(|l| l.iter_mut())
    {
        if let PageElement::SymbolInstance(i) = e
            && let Some(fs) = filters.next().filter(|l| !l.is_empty())
        {
            let mut l = List::new("filters");
            l.items.extend(fs.into_iter().map(|mut f| {
                crate::filters::normalize(&mut f);
                Item::Typed(f)
            }));
            i.filters = Some(l);
        }
    }
    Ok(Motion {
        frames,
        source: placed(&base),
        point,
    })
}

impl Motion {
    /// How many frames it has.
    pub fn duration(&self) -> u32 {
        self.frames.iter().map(Frame::duration).sum()
    }

    /// The frames to paste over the selected ones for the instance `target` there.
    pub fn pasted(&self, doc: &Document, target: &SymbolInstance, flags: Flags) -> Clip {
        let mut target = target.clone();
        // The transformation point goes to the file's place in the target's own bounds, the
        // instance staying where it is.
        if let Some((x, y)) = self.point
            && let Some(b) = target
                .library_item_name
                .as_deref()
                .and_then(|n| crate::deco::symbol_bounds(doc, n))
        {
            let twip = |v: f64| Some((v * 20.0).round() / 20.0).filter(|v| *v != 0.0);
            target.transformation_point = Some(Wrapped::new(
                "transformationPoint",
                Point {
                    x: twip(b.0 + x * (b.2 - b.0)),
                    y: twip(b.1 + y * (b.3 - b.1)),
                    ..Default::default()
                },
            ));
        }
        let graphic = target.symbol_type.as_deref() == Some("graphic");
        let mut out = paste_from(&self.frames, &self.source, &target, flags);
        for (f, k) in out.iter_mut().zip(&self.frames) {
            let Some(k) = instance(k) else { continue };
            for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
                let PageElement::SymbolInstance(i) = e else {
                    continue;
                };
                if k.cache_as_bitmap == Some(true) && !graphic {
                    i.cache_as_bitmap = Some(true);
                }
                if graphic {
                    if let Some(l) = &k.loop_mode {
                        i.loop_mode = Some(l.clone());
                    }
                    if let Some(n) = k.first_frame {
                        i.first_frame = Some(n).filter(|n| *n != 0);
                    }
                }
            }
        }
        out
    }
}
