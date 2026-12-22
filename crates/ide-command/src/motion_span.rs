//! Motion tween span commands from legacy 5.5's span menu and Modify ▸ Timeline: Split Motion, Join
//! Motions, Reverse Keyframes, Motion Path ▸ Reverse Path, Convert to Frame by Frame Animation and
//! 3D Tween, as legacy 5.5 does them.
//!
//! What legacy 5.5 does (a 30-frame tween keyed in position and scale at 9, rotation and alpha at
//! 19, a blur from 0):
//! - **Split Motion** at a frame `k` frames into a span (a single frame selected, not the
//!   first): the span becomes two, `k` and `duration - k` long. The first keeps its keys up
//!   to its last frame; a property keyed later gets a key on that frame with its value there
//!   (rotation 45 at 19 → 30.7895 at 13) and loses the later ones. The second has a key at 0
//!   with each property's value at `k`, then the later keys moved back `k` frames; its path
//!   starts at 0 (the position at `k` is in its instance), and its instance is the one shown
//!   at `k` (matrix and colour effect).
//! - **Join Motions** (motion spans next to each other selected): one span over them all, the
//!   first span's instance and settings; each later span's keys follow, moved by its start,
//!   except a property that stays at the value the joined motion already ends on (not keyed
//!   again). Its path offsets are moved by the difference between the instances'
//!   transformation points (not probed: the probe's instances were at the same place).
//! - **Reverse Keyframes**: each property's keys mirrored in time within its own first and
//!   last key (rotation keys at 0, 4, 24 → 0, 20, 24, values in reverse order); the path
//!   starts at 0 again, and the instance is the one shown on the span's last frame.
//! - **Reverse Path**: the same for the path (`Motion_X`, `Motion_Y`) alone; the instance
//!   moves to the path's end.
//! - **Convert to Frame by Frame Animation**: a keyframe per frame (`keyMode` 9728) holding
//!   the instance as shown then; the layer is no longer a motion layer when no tween is left.
//!   Legacy 5.5 stores the matrices in 16.16 and the colour multipliers in 1/256 steps (as we do);
//!   its rotations come from an approximate sine, so its terms can differ from ours in the
//!   fourth decimal.
//! - **3D Tween** toggles JSFL's `convertMotionObjectTo3D` / `convertMotionObjectTo2D`.
//! - Second round: Insert/Clear Keyframe by property group
//!   (`Kind`), View Keyframes (`visibleAnimationKeyframes` bits), Copy/Paste Properties.

use crate::motion::{
    command, each_property, edit_frame, is_3d, keyframe, layers, num, one_line, set_attr, span_at,
    to_2d, to_3d,
};
use crate::{Command, Error, FramePath};
use ide_model::{Document, PageElement, SymbolInstance, TimelineRef};
use ide_tween::motion::Motion;
use ide_xfl::xml::{Element, Node};

/// A property's value: a number, or a colour (`0xRRGGBBAA`) for colour properties.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Value {
    Num(f64),
    Color(u32),
}

/// Property `i` (in document order) of motion `m` at `t` frames, as the span shows it: the
/// path's position for `Motion_X`/`Motion_Y`, eased values for the rest. `None` for a
/// property without keyframes.
fn value_at(m: &Motion, i: usize, t: f64) -> Option<Value> {
    let p = m.properties.get(i)?;
    let first = p.keyframes.first()?;
    if first.color.is_some() {
        return p.color(m.eased(p, t)).map(Value::Color);
    }
    match p.id.as_str() {
        "Motion_X" => Some(Value::Num(m.offset(t).0)),
        "Motion_Y" => Some(Value::Num(m.offset(t).1)),
        _ => p.value(m.eased(p, t)).map(Value::Num),
    }
}

/// A new keyframe at `t` frames holding `v` (its handles on it).
fn key(t: f64, v: Value) -> Element {
    let text = match v {
        Value::Num(v) => keyframe(t, v),
        Value::Color(c) => format!(
            "<Keyframe roving=\"0\" timevalue=\"{}\" value=\"0x{c:08x}\"/>",
            num(t * 1000.0)
        ),
    };
    ide_xfl::xml::parse(text.as_bytes()).expect("keyframe")
}

/// A keyframe's time in frames.
fn time(k: &Element) -> f64 {
    k.attr("timevalue")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1000.0
}

fn set_time(k: &mut Element, t: f64) {
    set_attr(k, "timevalue", &num(t * 1000.0));
}

/// Adds `d` to a keyframe's value and its handles' values.
fn shift_value(k: &mut Element, d: f64) {
    for a in ["anchor", "next", "previous"] {
        let Some(v) = k.attr(a) else { continue };
        let mut it = v.split(',');
        let (t, x) = (
            it.next().unwrap_or("0").to_owned(),
            it.next().unwrap_or("0"),
        );
        let x: f64 = x.trim().parse().unwrap_or(0.0);
        let v = if (x + d).abs() < 1e-9 { 0.0 } else { x + d };
        set_attr(k, a, &format!("{t},{}", num(v)));
    }
}

/// A keyframe's value (`anchor`'s second number).
fn key_value(k: &Element) -> f64 {
    k.attr("anchor")
        .and_then(|a| a.split(',').nth(1))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0.0)
}

/// The keyframe elements of a property.
fn keys(p: &Element) -> Vec<Element> {
    p.elements()
        .filter(|k| k.name == "Keyframe")
        .cloned()
        .collect()
}

fn set_keys(p: &mut Element, ks: Vec<Element>) {
    p.children
        .retain(|c| !matches!(c, Node::Element(k) if k.name == "Keyframe"));
    p.children.extend(ks.into_iter().map(Node::Element));
    one_line(p);
}

fn is_path(p: &Element) -> bool {
    matches!(p.attr("id"), Some("Motion_X" | "Motion_Y"))
}

/// The `<AnimationCore>` of a `<motionObjectXML>`.
fn core_mut(e: &mut Element) -> Option<&mut Element> {
    if e.name == "AnimationCore" {
        return Some(e);
    }
    e.children.iter_mut().find_map(|c| match c {
        Node::Element(x) => core_mut(x),
        _ => None,
    })
}

fn set_duration(xml: &mut Element, frames: u32) {
    if let Some(c) = core_mut(xml) {
        set_attr(c, "duration", &num(f64::from(frames) * 1000.0));
    }
}

/// An instance as legacy 5.5 stores one it computed: matrix terms in 16.16, translations cut to the
/// twip, colour multipliers rounded to 1/256 and offsets whole, defaults left out.
fn stored(mut i: SymbolInstance) -> SymbolInstance {
    if let Some(m) = i.matrix.as_mut().and_then(|w| w.get_mut()) {
        let fixed = |v: Option<f64>, one: f64| {
            let v = (v.unwrap_or(one) * 65536.0).round() / 65536.0;
            (v != one).then_some(v)
        };
        let twips = |v: Option<f64>| {
            let v = (v.unwrap_or(0.0) * 20.0 + 1e-6).floor() / 20.0;
            (v != 0.0).then_some(v)
        };
        (m.a, m.b, m.c, m.d) = (
            fixed(m.a, 1.0),
            fixed(m.b, 0.0),
            fixed(m.c, 0.0),
            fixed(m.d, 1.0),
        );
        (m.tx, m.ty) = (twips(m.tx), twips(m.ty));
    }
    if let Some(c) = i.color.as_mut().and_then(|w| w.get_mut()) {
        let mult = |v: Option<f64>| {
            let v = (v.unwrap_or(1.0) * 256.0).round() / 256.0;
            (v != 1.0).then_some(v)
        };
        let off = |v: Option<f64>| {
            let v = v.unwrap_or(0.0).trunc();
            (v != 0.0).then_some(v)
        };
        (
            c.alpha_multiplier,
            c.red_multiplier,
            c.green_multiplier,
            c.blue_multiplier,
        ) = (
            mult(c.alpha_multiplier),
            mult(c.red_multiplier),
            mult(c.green_multiplier),
            mult(c.blue_multiplier),
        );
        (c.alpha_offset, c.red_offset, c.green_offset, c.blue_offset) = (
            off(c.alpha_offset),
            off(c.red_offset),
            off(c.green_offset),
            off(c.blue_offset),
        );
    }
    i
}

/// The instance of span `f` as shown `offset` frames in.
fn shown(f: &ide_model::Frame, offset: u32) -> Option<SymbolInstance> {
    ide_tween::xfl::motion_tween(f, offset).map(stored)
}

/// `f`'s elements with its one symbol instance replaced by `i`.
fn with_instance(f: &mut ide_model::Frame, i: SymbolInstance) {
    if let Some(e) = f
        .elements
        .iter_mut()
        .flat_map(|l| l.iter_mut())
        .find(|e| matches!(e, PageElement::SymbolInstance(_)))
    {
        *e = PageElement::SymbolInstance(i);
    }
}

/// Motion tween span `f` cut `k` frames in: what Split Motion makes of it, the two spans one
/// after the other. `None` when it isn't a motion tween or `k` isn't inside.
pub fn cut(f: &ide_model::Frame, k: u32) -> Option<(ide_model::Frame, ide_model::Frame)> {
    let dur = f.duration();
    if k == 0 || k >= dur {
        return None;
    }
    let m = ide_tween::xfl::motion_object(f)?;
    let xml = f.motion_object.clone()?;
    let inst = shown(f, k)?;
    let last = f64::from(k - 1);
    let at = f64::from(k);
    let eps = 1e-6;

    let mut a = xml.clone();
    set_duration(&mut a, k);
    let mut i = 0;
    each_property(&mut a, &mut |p| {
        let idx = i;
        i += 1;
        let ks = keys(p);
        if !ks.iter().any(|k| time(k) > last + eps) {
            return;
        }
        let mut kept: Vec<Element> = ks.into_iter().filter(|k| time(k) <= last + eps).collect();
        if !kept.iter().any(|k| (time(k) - last).abs() < eps)
            && let Some(v) = value_at(&m, idx, last)
        {
            kept.push(key(last, v));
        }
        set_keys(p, kept);
    });

    let mut b = xml;
    set_duration(&mut b, dur - k);
    let mut i = 0;
    each_property(&mut b, &mut |p| {
        let idx = i;
        i += 1;
        let ks = keys(p);
        if ks.is_empty() {
            return;
        }
        let Some(v0) = value_at(&m, idx, at) else {
            return;
        };
        let mut out = Vec::new();
        match ks.iter().find(|k| (time(k) - at).abs() < eps) {
            Some(k0) => {
                let mut k0 = k0.clone();
                set_time(&mut k0, 0.0);
                out.push(k0);
            }
            None => out.push(key(0.0, v0)),
        }
        for mut k in ks.into_iter().filter(|k| time(k) > at + eps) {
            let t = time(&k) - at;
            set_time(&mut k, t);
            out.push(k);
        }
        if is_path(p)
            && let Value::Num(v) = v0
        {
            for k in &mut out {
                shift_value(k, -v);
            }
        }
        set_keys(p, out);
    });
    let (mut first, mut second) = (f.clone(), f.clone());
    first.duration = (k > 1).then_some(k);
    first.motion_object = Some(a);
    second.index = Some(f.index.unwrap_or(0) + k);
    second.duration = (dur - k > 1).then_some(dur - k);
    second.motion_object = Some(b);
    second.name = None;
    second.label_type = None;
    second.bookmark = None;
    second.actionscript = None;
    second.sound_name = None;
    second.sound_effect = None;
    second.sound_sync = None;
    second.sound_loop_mode = None;
    second.sound_loop = None;
    second.sound_zoom_level = None;
    second.sound_envelope = None;
    with_instance(&mut second, inst);
    Some((first, second))
}

/// Split Motion: the motion tween span of `layer` holding `frame` split there (`frame` must
/// not be the span's first).
pub fn split(doc: &Document, tl: &TimelineRef, layer: usize, frame: u32) -> Result<Command, Error> {
    let (fp, k) = span_at(doc, tl, layer, frame).ok_or(Error::NoElement)?;
    let f = crate::frame_ref_pub(doc, &fp).ok_or(Error::NoElement)?;
    let (a, b) = cut(f, k).ok_or(Error::Unsupported)?;
    let mut ls = layers(doc, tl)?;
    let frames = ls
        .get_mut(layer)
        .and_then(|l| l.frames.as_mut())
        .ok_or(Error::NoElement)?;
    *frames.iter_mut().nth(fp.keyframe).ok_or(Error::NoElement)? = a;
    frames
        .items
        .insert(fp.keyframe + 1, ide_model::Item::Typed(b));
    Ok(command(tl, ls))
}

/// Motion tween span `f` made as long as its keyframe says (its frames changed): the motion's
/// own length, its keys as they are.
pub(crate) fn fit(f: &mut ide_model::Frame) {
    let want = f.duration();
    if ide_tween::xfl::motion_object(f).is_some()
        && let Some(xml) = f.motion_object.as_mut()
    {
        set_duration(xml, want);
    }
}

/// Changes each key's time in span `f`, or drops the key. A property keeps its last key.
pub(crate) fn retime(f: &mut ide_model::Frame, new: &dyn Fn(f64) -> Option<f64>) {
    let Some(xml) = f.motion_object.as_mut() else {
        return;
    };
    each_property(xml, &mut |p| {
        let old = keys(p);
        let kept: Vec<Element> = (old.iter())
            .filter_map(|k| {
                let mut k = k.clone();
                let t = new(time(&k))?;
                set_time(&mut k, t);
                Some(k)
            })
            .collect();
        if !kept.is_empty() && kept != old {
            set_keys(p, kept);
        }
    });
}

/// Whether Split Motion applies to frame `frame` of `layer`: inside a motion span, not its
/// first frame.
pub fn can_split(doc: &Document, tl: &TimelineRef, layer: usize, frame: u32) -> bool {
    span_at(doc, tl, layer, frame).is_some_and(|(_, k)| k > 0)
}

/// The motion spans of `layer` touching frames `first..=last`, if there are two or more
/// and they follow one another: their keyframe numbers.
fn joinable(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    first: u32,
    last: u32,
) -> Option<Vec<usize>> {
    let l = doc.timeline(tl)?.layers.as_ref()?.iter().nth(layer)?;
    let mut out = Vec::new();
    let mut end = None;
    for (k, f) in l.frames.as_ref()?.iter().enumerate() {
        let s = f.index.unwrap_or(0);
        let e = s + f.duration() - 1;
        if e < first || s > last {
            continue;
        }
        if f.motion_object.is_none() || end.is_some_and(|x| x + 1 != s) {
            return None;
        }
        end = Some(e);
        out.push(k);
    }
    (out.len() >= 2).then_some(out)
}

/// Whether Join Motions applies to frames `first..=last` of `layer`.
pub fn can_join(doc: &Document, tl: &TimelineRef, layer: usize, first: u32, last: u32) -> bool {
    joinable(doc, tl, layer, first, last).is_some()
}

/// A property's place in its motion: its containers' ids (and filter number) and its id.
fn property_keys(e: &Element) -> Vec<String> {
    fn walk(e: &Element, path: &str, out: &mut Vec<String>) {
        if e.name == "Property" {
            out.push(format!("{path}/{}", e.attr("id").unwrap_or("")));
            return;
        }
        let filters = e.name == "PropertyContainer" && e.attr("id") == Some("Filters");
        let mut n = 0;
        for c in e.elements() {
            let here = if e.name == "PropertyContainer" {
                if filters {
                    n += 1;
                    format!("{path}/{}#{}", e.attr("id").unwrap_or(""), n - 1)
                } else {
                    format!("{path}/{}", e.attr("id").unwrap_or(""))
                }
            } else {
                path.to_owned()
            };
            walk(c, &here, out);
        }
    }
    let mut out = Vec::new();
    walk(e, "", &mut out);
    out
}

/// The transformation point of span `f`'s instance on the stage.
fn pivot_on_stage(f: &ide_model::Frame) -> (f64, f64) {
    let Some(PageElement::SymbolInstance(i)) = f.elements.iter().flat_map(|l| l.iter()).next()
    else {
        return (0.0, 0.0);
    };
    let [a, b, c, d, tx, ty] = i.matrix.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    );
    let (px, py) = i
        .transformation_point
        .as_ref()
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
    (a * px + c * py + tx, b * px + d * py + ty)
}

/// Join Motions: the motion spans of `layer` touching frames `first..=last` made one.
pub fn join(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    first: u32,
    last: u32,
) -> Result<Command, Error> {
    let ks = joinable(doc, tl, layer, first, last).ok_or(Error::Unsupported)?;
    let mut ls = layers(doc, tl)?;
    let frames = ls
        .get_mut(layer)
        .and_then(|l| l.frames.as_mut())
        .ok_or(Error::NoElement)?;
    let spans: Vec<ide_model::Frame> = ks
        .iter()
        .filter_map(|&k| frames.iter().nth(k).cloned())
        .collect();
    let head = &spans[0];
    let start = head.index.unwrap_or(0);
    let total: u32 = spans.iter().map(|f| f.duration()).sum();
    let mut xml = head.motion_object.clone().ok_or(Error::Unsupported)?;
    set_duration(&mut xml, total);
    let p0 = pivot_on_stage(head);
    for f in &spans[1..] {
        let o = f64::from(f.index.unwrap_or(0) - start);
        let (px, py) = pivot_on_stage(f);
        let theirs = f.motion_object.clone().ok_or(Error::Unsupported)?;
        let names = property_keys(&theirs);
        let mut props: Vec<Element> = Vec::new();
        let mut t = theirs;
        each_property(&mut t, &mut |p| props.push(p.clone()));
        let ours_now = ide_tween::motion::parse(&xml).unwrap_or_default();
        let our_names = property_keys(&xml);
        let mut appends: Vec<(usize, Vec<Element>)> = Vec::new();
        for (name, p) in names.iter().zip(&props) {
            let Some(j) = our_names.iter().position(|n| n == name) else {
                continue;
            };
            let ks = keys(p);
            if ks.is_empty() {
                continue;
            }
            let end = value_at(&ours_now, j, o - 1.0);
            let d = match p.attr("id") {
                Some("Motion_X") => px - p0.0,
                Some("Motion_Y") => py - p0.1,
                _ => 0.0,
            };
            let constant = ks
                .iter()
                .all(|k| (key_value(k) - key_value(&ks[0])).abs() < 1e-9);
            if constant
                && ks[0].attr("value").is_none()
                && matches!(end, Some(Value::Num(v)) if (v - (key_value(&ks[0]) + d)).abs() < 1e-6)
            {
                continue;
            }
            let moved = ks
                .into_iter()
                .map(|mut k| {
                    let t = time(&k) + o;
                    set_time(&mut k, t);
                    if d != 0.0 {
                        shift_value(&mut k, d);
                    }
                    k
                })
                .collect();
            appends.push((j, moved));
        }
        let mut n = 0;
        each_property(&mut xml, &mut |p| {
            if let Some((_, add)) = appends.iter().find(|(j, _)| *j == n) {
                let mut ks = keys(p);
                ks.extend(add.iter().cloned());
                set_keys(p, ks);
            }
            n += 1;
        });
    }
    let k0 = ks[0];
    for &k in ks[1..].iter().rev() {
        frames.items.remove(k);
    }
    let f = frames.iter_mut().nth(k0).ok_or(Error::NoElement)?;
    f.duration = Some(total);
    f.motion_object = Some(xml);
    Ok(command(tl, ls))
}

/// Reverses each property selected by `which` in time: its keys mirrored within its own first
/// and last key (0, 4, 24 → 0, 20, 24, the values in reverse order), handles mirrored; path
/// offsets start at 0 again. Returns the path's end offset before.
fn reverse_values(xml: &mut Element, which: &dyn Fn(&Element) -> bool) -> (f64, f64) {
    let mut end = (0.0, 0.0);
    each_property(xml, &mut |p| {
        if !which(p) {
            return;
        }
        let ks = keys(p);
        if ks.len() < 2 {
            return;
        }
        let n = ks.len();
        let (t0, t1) = (time(&ks[0]), time(&ks[n - 1]));
        let mut out = Vec::with_capacity(n);
        for src in ks.iter().rev() {
            let mut k = src.clone();
            set_time(&mut k, t0 + t1 - time(src));
            let flip = |s: Option<&str>| {
                let s = s.unwrap_or("0,0");
                let mut it = s.split(',');
                let t: f64 = it.next().unwrap_or("0").trim().parse().unwrap_or(0.0);
                format!("{},{}", num(-t), it.next().unwrap_or("0").trim())
            };
            if src.attr("next").is_some() {
                set_attr(&mut k, "previous", &flip(src.attr("next")));
            }
            if src.attr("previous").is_some() {
                set_attr(&mut k, "next", &flip(src.attr("previous")));
            }
            out.push(k);
        }
        if is_path(p) {
            let last = key_value(&ks[n - 1]);
            if p.attr("id") == Some("Motion_X") {
                end.0 = last;
            } else {
                end.1 = last;
            }
            let first = key_value(&out[0]);
            for k in &mut out {
                shift_value(k, -first);
            }
        }
        set_keys(p, out);
    });
    end
}

/// Reverse Keyframes: span `fp`'s motion played backwards (its keys' values in reverse
/// order), from the instance its last frame shows.
pub fn reverse_keyframes(doc: &Document, fp: &FramePath) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let inst = shown(f, f.duration().saturating_sub(1)).ok_or(Error::Unsupported)?;
    edit_frame(doc, fp, |f| {
        let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
        reverse_values(xml, &|_| true);
        with_instance(f, inst);
        Ok(())
    })
}

/// Motion Path ▸ Reverse Path: span `fp`'s path run from its end to its start.
pub fn reverse_path(doc: &Document, fp: &FramePath) -> Result<Command, Error> {
    edit_frame(doc, fp, |f| {
        let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
        let (dx, dy) = reverse_values(xml, &is_path);
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            if let PageElement::SymbolInstance(i) = e {
                let mut m = i
                    .matrix
                    .as_ref()
                    .and_then(|w| w.get())
                    .cloned()
                    .unwrap_or_default();
                let tw = |v: f64| {
                    let v = (v * 20.0).round() / 20.0;
                    (v != 0.0).then_some(v)
                };
                m.tx = tw(m.tx.unwrap_or(0.0) + dx);
                m.ty = tw(m.ty.unwrap_or(0.0) + dy);
                i.matrix = Some(ide_model::node::Wrapped::new("matrix", m));
            }
        }
        Ok(())
    })
}

/// Convert to Frame by Frame Animation: span `fp` made a keyframe per frame, each holding
/// the instance as the tween shows it there.
pub fn to_frame_by_frame(doc: &Document, fp: &FramePath) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    if f.motion_object.is_none() {
        return Err(Error::Unsupported);
    }
    let start = f.index.unwrap_or(0);
    let mut out = Vec::new();
    for o in 0..f.duration() {
        let mut k = if o == 0 {
            let mut k = f.clone();
            k.duration = None;
            k
        } else {
            ide_model::Frame {
                elements: f.elements.clone(),
                ..Default::default()
            }
        };
        k.index = Some(start + o);
        k.tween_type = None;
        k.motion_tween_rotate = None;
        k.motion_tween_scale = None;
        k.is_motion_object = None;
        k.visible_animation_keyframes = None;
        k.motion_object = None;
        k.key_mode = Some(9728);
        if let Some(i) = shown(f, o) {
            with_instance(&mut k, i);
        }
        out.push(k);
    }
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let frames = l.frames.as_mut().ok_or(Error::NoElement)?;
    frames.items.remove(fp.keyframe);
    for (n, k) in out.into_iter().enumerate() {
        frames
            .items
            .insert(fp.keyframe + n, ide_model::Item::Typed(k));
    }
    if !frames.iter().any(|f| f.motion_object.is_some()) {
        l.animation_type = None;
    }
    Ok(command(&fp.timeline, ls))
}

/// 3D Tween: span `fp` made a 3D tween, or back to 2D when it is one.
pub fn toggle_3d(doc: &Document, fp: &FramePath) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    if is_3d(f) {
        to_2d(doc, fp)
    } else {
        to_3d(doc, fp)
    }
}

/// The property groups of the span menu's Insert Keyframe, Clear Keyframe and View
/// Keyframes submenus, and of Paste Properties Special.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Position,
    Scale,
    Skew,
    Rotation,
    Color,
    Filter,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Position,
        Kind::Scale,
        Kind::Skew,
        Kind::Rotation,
        Kind::Color,
        Kind::Filter,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Position => "Position",
            Kind::Scale => "Scale",
            Kind::Skew => "Skew",
            Kind::Rotation => "Rotation",
            Kind::Color => "Color",
            Kind::Filter => "Filter",
        }
    }

    /// Its bits in a span's `visibleAnimationKeyframes` (unticking each in View Keyframes cleared
    /// these from 2097151).
    pub fn bits(self) -> u32 {
        match self {
            Kind::Position => 0b111,
            Kind::Scale => 0b11 << 3,
            Kind::Skew => 0b11 << 5,
            Kind::Rotation => 0b111 << 7,
            Kind::Color => 0b1111 << 10,
            Kind::Filter => 0b111_1111 << 14,
        }
    }

    /// Whether a property (its id, and whether it sits under `Colors` or `Filters`) is of
    /// this group.
    fn has(self, id: &str, under: Option<&str>) -> bool {
        match self {
            Kind::Position => matches!(id, "Motion_X" | "Motion_Y" | "Motion_Z"),
            Kind::Scale => matches!(id, "Scale_X" | "Scale_Y"),
            Kind::Skew => matches!(id, "Skew_X" | "Skew_Y"),
            Kind::Rotation => matches!(id, "Rotation_X" | "Rotation_Y" | "Rotation_Z"),
            Kind::Color => under == Some("Colors"),
            Kind::Filter => under == Some("Filters"),
        }
    }
}

/// Every view bit (`visibleAnimationKeyframes` of a new tween).
pub const ALL_VISIBLE: u32 = 0x1F_FFFF;

/// Calls `f` with each property of `xml` (in document order) and the top container it sits
/// under (`Colors`, `Filters`, …).
fn each_grouped(xml: &mut Element, f: &mut dyn FnMut(&mut Element, Option<&str>)) {
    fn walk(e: &mut Element, under: Option<&str>, f: &mut dyn FnMut(&mut Element, Option<&str>)) {
        if e.name == "Property" {
            f(e, under);
            return;
        }
        let id = e.attr("id").map(str::to_owned);
        let here = match id.as_deref() {
            Some("Colors" | "Filters") => id.clone(),
            _ => under.map(str::to_owned),
        };
        for c in e.children.iter_mut() {
            if let Node::Element(x) = c {
                walk(x, here.as_deref(), f);
            }
        }
    }
    walk(xml, None, f);
}

/// Insert Keyframe ▸ Position, Scale, …: span `fp` keyed at `offset` in that group's
/// properties (those with keyframes), each at its value there (probe: Position at frame 3
/// keyed Motion_X and Motion_Y at 15.7222, Color at 23 Alpha_Amount at 50, Filter at 26
/// Blur_BlurX and Blur_BlurY).
pub fn insert_key(
    doc: &Document,
    fp: &FramePath,
    offset: u32,
    kind: Kind,
) -> Result<Command, Error> {
    edit_frame(doc, fp, |f| key_at(f, offset, Some(kind)))
}

/// Span `f` keyed at `offset` in the properties of group `kind`, or in all of them, each at its
/// value there.
pub(crate) fn key_at(
    f: &mut ide_model::Frame,
    offset: u32,
    kind: Option<Kind>,
) -> Result<(), Error> {
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let t = f64::from(offset);
    let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
    let mut i = 0;
    each_grouped(xml, &mut |p, under| {
        let idx = i;
        i += 1;
        let id = p.attr("id").unwrap_or("").to_owned();
        if kind.is_some_and(|k| !k.has(&id, under)) {
            return;
        }
        let mut ks = keys(p);
        if ks.is_empty() || ks.iter().any(|k| (time(k) - t).abs() < 1e-6) {
            return;
        }
        let Some(v) = value_at(&m, idx, t) else {
            return;
        };
        let at = ks.iter().position(|k| time(k) > t).unwrap_or(ks.len());
        ks.insert(at, key(t, v));
        set_keys(p, ks);
    });
    Ok(())
}

/// Clear Keyframe ▸ Position, Scale, …: that group's keys at `offset` removed from span `fp`
/// (a property keeps its last key).
pub fn clear_key(
    doc: &Document,
    fp: &FramePath,
    offset: u32,
    kind: Kind,
) -> Result<Command, Error> {
    let t = f64::from(offset);
    edit_frame(doc, fp, |f| {
        let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
        each_grouped(xml, &mut |p, under| {
            let id = p.attr("id").unwrap_or("").to_owned();
            if !kind.has(&id, under) {
                return;
            }
            let ks = keys(p);
            if ks.len() < 2 {
                return;
            }
            let left: Vec<Element> = ks
                .iter()
                .filter(|k| (time(k) - t).abs() >= 1e-6)
                .cloned()
                .collect();
            if left.len() < ks.len() && !left.is_empty() {
                set_keys(p, left);
            }
        });
        Ok(())
    })
}

/// A span's View Keyframes bits (`visibleAnimationKeyframes`; none when it is missing).
pub fn visible(f: &ide_model::Frame) -> u32 {
    f.visible_animation_keyframes
        .as_deref()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// View Keyframes: span `fp`'s bits set to `bits` (All is `ALL_VISIBLE`; None, 0, drops the
/// attribute, as legacy 5.5 saves it).
pub fn set_visible(doc: &Document, fp: &FramePath, bits: u32) -> Result<Command, Error> {
    edit_frame(doc, fp, |f| {
        f.visible_animation_keyframes = (bits != 0).then(|| bits.to_string());
        Ok(())
    })
}

/// Whether a property (by id, under `Colors`/`Filters`) is shown with bits `bits`.
pub fn shows(bits: u32, id: &str, under: Option<&str>) -> bool {
    Kind::ALL
        .iter()
        .any(|k| k.has(id, under) && bits & k.bits() != 0)
}

/// The frames (offsets) span `f` shows keyframe marks on, with its View Keyframes bits:
/// those where a shown property has a key.
pub fn key_offsets(f: &ide_model::Frame) -> Vec<u32> {
    let bits = visible(f);
    let Some(mut xml) = f.motion_object.clone() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    each_grouped(&mut xml, &mut |p, under| {
        if !shows(bits, p.attr("id").unwrap_or(""), under) {
            return;
        }
        for k in keys(p) {
            let t = time(&k).round().max(0.0) as u32;
            if !out.contains(&t) {
                out.push(t);
            }
        }
    });
    out.sort_unstable();
    out
}

/// Property values Copy Properties took: each property with keyframes, by its place in the
/// motion and its group.
#[derive(Debug, Clone, PartialEq)]
pub struct Properties(Vec<(String, Option<Kind>, Value)>);

/// Copy Properties: span `fp`'s property values at `offset`.
pub fn copy_properties(doc: &Document, fp: &FramePath, offset: u32) -> Option<Properties> {
    let f = crate::frame_ref_pub(doc, fp)?;
    let m = ide_tween::xfl::motion_object(f)?;
    let mut xml = f.motion_object.clone()?;
    let names = property_keys(&xml);
    let mut out = Vec::new();
    let mut i = 0;
    each_grouped(&mut xml, &mut |p, under| {
        let idx = i;
        i += 1;
        let id = p.attr("id").unwrap_or("");
        let kind = Kind::ALL.into_iter().find(|k| k.has(id, under));
        if let Some(v) = value_at(&m, idx, f64::from(offset)) {
            out.push((names[idx].clone(), kind, v));
        }
    });
    Some(Properties(out))
}

/// Paste Properties (Special…, with `kinds` the groups ticked): span `fp` keyed at `offset` with
/// the copied values. Legacy 5.5 keys the position always, the others where they differ from the
/// value there (probe: pasted at 25 only the path was keyed; at 5 the path, rotation, scale and
/// alpha, not the unchanged skew and blur).
pub fn paste_properties(
    doc: &Document,
    fp: &FramePath,
    offset: u32,
    props: &Properties,
    kinds: &[Kind],
) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let names = property_keys(f.motion_object.as_ref().ok_or(Error::Unsupported)?);
    let t = f64::from(offset);
    edit_frame(doc, fp, |f| {
        let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
        let mut i = 0;
        each_grouped(xml, &mut |p, _| {
            let idx = i;
            i += 1;
            let Some((_, kind, v)) = props.0.iter().find(|(n, _, _)| Some(n) == names.get(idx))
            else {
                return;
            };
            let Some(kind) = kind.filter(|k| kinds.contains(k)) else {
                return;
            };
            let now = value_at(&m, idx, t);
            let differs = match (now, v) {
                (Some(Value::Num(a)), Value::Num(b)) => (a - b).abs() > 1e-4,
                (a, b) => a != Some(*b),
            };
            if kind != Kind::Position && !differs {
                return;
            }
            let mut ks = keys(p);
            ks.retain(|k| (time(k) - t).abs() >= 1e-6);
            let at = ks.iter().position(|k| time(k) > t).unwrap_or(ks.len());
            ks.insert(at, key(t, *v));
            set_keys(p, ks);
        });
        Ok(())
    })
}
