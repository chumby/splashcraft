//! The Motion Editor's edits on a motion tween, as legacy 5.5 makes them. A property is addressed
//! by its place among the tween's `<Property>` elements (the order `ide_tween::motion::parse` lists
//! them in), since two filters of one kind share property ids.
//!
//! - The ease checkbox: `ignoreTimeMap="1"` when unticked.
//! - Reset Values: each property keeps only its first keyframe (its value kept).
//! - Dragging a keyframe: to another frame (whole frames; X and Y move together, a path
//!   point) and/or to another value (not rounded); its handles move with it.
//! - A keyframe's Corner point / Smooth point / Smooth left / Smooth right.
//! - Reverse Keyframes, Copy Curve and Paste Curve on one property.
//! - The Color Effect: one at a time, replaced by another keyed at frame 0 with its defaults,
//!   or removed.

use crate::motion::{each_property, edit_core, num, set_attr};
use crate::{Command, Error, FramePath};
use ide_model::Document;
use ide_xfl::xml::{Element, Node};

/// A keyframe's handles (its graph's right-click menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    Corner,
    Smooth,
    SmoothLeft,
    SmoothRight,
    /// The left or right handle taken away (a side that has one).
    LinearLeft,
    LinearRight,
}

/// A colour effect of the Color Effect group's + menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorKind {
    Alpha,
    Brightness,
    Tint,
    Advanced,
}

impl ColorKind {
    pub const ALL: [ColorKind; 4] = [Self::Alpha, Self::Brightness, Self::Tint, Self::Advanced];

    /// As the + menu and the sub-group's head name it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Alpha => "Alpha",
            Self::Brightness => "Brightness",
            Self::Tint => "Tint",
            Self::Advanced => "Advanced Color",
        }
    }

    /// Its container's id.
    pub fn container(self) -> &'static str {
        match self {
            Self::Alpha => "Alpha_ColorXform",
            Self::Brightness => "Brightness_ColorXform",
            Self::Tint => "Tint_ColorXform",
            Self::Advanced => "Advanced_ColorXform",
        }
    }

    /// The effect a container id holds.
    pub fn of(container: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.container() == container)
    }

    /// Its properties keyed at frame 0 with the defaults legacy 5.5 gives them.
    fn xml(self) -> String {
        let num_prop = |id: &str, v: f64| {
            let v = num(v);
            format!(
                "<Property enabled=\"1\" id=\"{id}\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\"><Keyframe anchor=\"0,{v}\" next=\"0,{v}\" previous=\"0,{v}\" roving=\"0\" timevalue=\"0\"/></Property>"
            )
        };
        let props = match self {
            Self::Alpha => num_prop("Alpha_Amount", 100.0),
            Self::Brightness => num_prop("Brightness_Amount", 0.0),
            Self::Tint => format!(
                "<Property enabled=\"1\" id=\"Tint_Color\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\"><Keyframe roving=\"0\" timevalue=\"0\" value=\"0xffffffff\"/></Property>{}",
                num_prop("Tint_Amount", 0.0)
            ),
            Self::Advanced => ["R", "G", "B", "A"]
                .iter()
                .map(|c| {
                    num_prop(&format!("AdvClr_{c}_Pct"), 100.0)
                        + &num_prop(&format!("AdvClr_{c}_Offset"), 0.0)
                })
                .collect(),
        };
        format!(
            "<PropertyContainer id=\"{}\">{props}</PropertyContainer>",
            self.container()
        )
    }
}

/// Runs `f` on property `k` of span `fp`'s tween (with the core, for its partners).
fn on_property(
    doc: &Document,
    fp: &FramePath,
    ks: &[usize],
    mut f: impl FnMut(&mut Element),
) -> Result<Command, Error> {
    let mut found = 0;
    let c = edit_core(doc, fp, |core| {
        let mut i = 0;
        each_property(core, &mut |p| {
            if ks.contains(&i) {
                f(p);
                found += 1;
            }
            i += 1;
        });
        Ok(())
    })?;
    if found == 0 {
        return Err(Error::NoElement);
    }
    Ok(c)
}

/// The ease checkbox of properties `ks`: eased by their ease (`on`) or not.
pub fn set_ease_enabled(
    doc: &Document,
    fp: &FramePath,
    ks: &[usize],
    on: bool,
) -> Result<Command, Error> {
    on_property(doc, fp, ks, |p| {
        if p.attr("ignoreTimeMap").is_some() {
            set_attr(p, "ignoreTimeMap", if on { "0" } else { "1" });
        }
    })
}

fn keyframes(p: &Element) -> impl Iterator<Item = &Element> {
    p.elements().filter(|k| k.name == "Keyframe")
}

fn keyframes_mut(p: &mut Element) -> impl Iterator<Item = &mut Element> {
    p.children.iter_mut().filter_map(|c| match c {
        Node::Element(e) if e.name == "Keyframe" => Some(e),
        _ => None,
    })
}

fn time(k: &Element) -> f64 {
    k.attr("timevalue")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

fn pair(s: Option<&str>) -> (f64, f64) {
    let mut it = s
        .unwrap_or("0,0")
        .split(',')
        .map(|v| v.trim().parse().unwrap_or(0.0));
    (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0))
}

fn put_pair(k: &mut Element, name: &str, (t, v): (f64, f64)) {
    set_attr(k, name, &format!("{},{}", num(t), num(v)));
}

/// Reset Values: properties `ks` keep only their first keyframe.
pub fn reset(doc: &Document, fp: &FramePath, ks: &[usize]) -> Result<Command, Error> {
    on_property(doc, fp, ks, |p| {
        let mut seen = false;
        p.children.retain(|c| match c {
            Node::Element(e) if e.name == "Keyframe" => !std::mem::replace(&mut seen, true),
            _ => true,
        });
    })
}

/// Drags property `k`'s keyframe at frame `from` (of the span) to frame `to` and, with
/// `value`, to that value (its handles moved with it). A path keyframe (X or Y) takes its
/// partner's along in time. Refused onto another keyframe or past its neighbours.
pub fn move_key(
    doc: &Document,
    fp: &FramePath,
    k: usize,
    from: u32,
    to: u32,
    value: Option<f64>,
) -> Result<Command, Error> {
    let (tf, tt) = (f64::from(from) * 1000.0, f64::from(to) * 1000.0);
    let mut ok = true;
    let mut path_id: Option<String> = None;
    let mut i = 0;
    let c = edit_core(doc, fp, |core| {
        each_property(core, &mut |p| {
            if i == k {
                let times: Vec<f64> = keyframes(p).map(time).collect();
                let Some(at) = times.iter().position(|t| (t - tf).abs() < 0.5) else {
                    ok = false;
                    i += 1;
                    return;
                };
                let lo = at.checked_sub(1).map(|j| times[j]);
                let hi = times.get(at + 1).copied();
                // The first keyframe stays at frame 0.
                if from != to
                    && (at == 0 || lo.is_some_and(|l| tt <= l) || hi.is_some_and(|h| tt >= h))
                {
                    ok = false;
                    i += 1;
                    return;
                }
                if let Some(key) = keyframes_mut(p).nth(at) {
                    set_attr(key, "timevalue", &num(tt));
                    if let Some(v) = value {
                        let (_, old) = pair(key.attr("anchor"));
                        let d = v - old;
                        for h in ["anchor", "previous", "next"] {
                            if key.attr(h).is_some() {
                                let (t, hv) = pair(key.attr(h));
                                put_pair(key, h, (t, hv + d));
                            }
                        }
                    }
                }
                if from != to
                    && let Some(id @ ("Motion_X" | "Motion_Y")) = p.attr("id")
                {
                    path_id = Some(
                        if id == "Motion_X" {
                            "Motion_Y"
                        } else {
                            "Motion_X"
                        }
                        .into(),
                    );
                }
            }
            i += 1;
        });
        if let Some(other) = &path_id {
            each_property(core, &mut |p| {
                if p.attr("id") == Some(other.as_str())
                    && let Some(key) = keyframes_mut(p).find(|key| (time(key) - tf).abs() < 0.5)
                {
                    set_attr(key, "timevalue", &num(tt));
                }
            });
        }
        Ok(())
    })?;
    if !ok || i <= k {
        return Err(Error::NoElement);
    }
    Ok(c)
}

/// The handles of property `k`'s keyframe at frame `at`: Corner (none), Smooth (along the line
/// between its neighbours; flat at the ends), or one side smoothed (flat) or made linear, the other
/// side kept. A handle reaches about a third of the way to the neighbouring keyframe: `trunc(0.333
/// · gap) − 1` ms (legacy 5.5: 11000 → 3662, 5000 → 1664).
pub fn set_handle(
    doc: &Document,
    fp: &FramePath,
    k: usize,
    at: u32,
    h: Handle,
) -> Result<Command, Error> {
    let ta = f64::from(at) * 1000.0;
    let mut ok = false;
    let c = on_property(doc, fp, &with_partner(doc, fp, k), |p| {
        let pts: Vec<(f64, f64)> = keyframes(p)
            .map(|key| (time(key), pair(key.attr("anchor")).1))
            .collect();
        let Some(j) = pts.iter().position(|q| (q.0 - ta).abs() < 0.5) else {
            return;
        };
        let (t, v) = pts[j];
        let prev = j.checked_sub(1).map(|i| pts[i]);
        let next = pts.get(j + 1).copied();
        let slope = match (prev, next) {
            (Some(a), Some(b)) => (b.1 - a.1) / (b.0 - a.0).max(1e-9),
            _ => 0.0,
        };
        let Some(key) = keyframes_mut(p).nth(j) else {
            return;
        };
        ok = true;
        // Each side: Some(true) smoothed, Some(false) linear, None kept.
        let (left, right) = match h {
            Handle::Corner => (Some(false), Some(false)),
            Handle::Smooth => (Some(true), Some(true)),
            Handle::SmoothLeft => (Some(true), None),
            Handle::SmoothRight => (None, Some(true)),
            Handle::LinearLeft => (Some(false), None),
            Handle::LinearRight => (None, Some(false)),
        };
        // Smooth left or right alone makes a flat handle; Smooth point follows the line between the
        // neighbours (not probed on a middle key).
        let slope = if h == Handle::Smooth { slope } else { 0.0 };
        let handle = |on: bool, n: Option<(f64, f64)>, sign: f64| match (on, n) {
            (true, Some(n)) => {
                let dt = (((n.0 - t).abs() * 0.333).trunc() - 1.0).max(0.0) * sign;
                (dt, v + slope * dt)
            }
            _ => (0.0, v),
        };
        if let Some(on) = left {
            put_pair(key, "previous", handle(on, prev, -1.0));
        }
        if let Some(on) = right {
            put_pair(key, "next", handle(on, next, 1.0));
        }
    })?;
    if !ok {
        return Err(Error::NoElement);
    }
    Ok(c)
}

/// Which handles a key with these `previous` and `next` (time offset, value) has: left,
/// right (a handle is there when it reaches away in time).
pub fn sides(previous: (f64, f64), next: (f64, f64)) -> (bool, bool) {
    (previous.0 != 0.0, next.0 != 0.0)
}

/// A handle of property `k`'s keyframe at frame `at` dragged to `to` (time offset in ms, value),
/// `right` the next one: whole ms, not past its key. A key with both handles keeps the other in
/// line, its length on screen kept (`scale`: ms and value per pixel), as legacy 5.5's Motion Editor
/// (20 px up moved the next handle 45.7348 → 56.1748 and turned the previous (−2875, 5.093) to
/// (−2132, −0.721449)).
pub fn move_handle(
    doc: &Document,
    fp: &FramePath,
    k: usize,
    at: u32,
    right: bool,
    to: (f64, f64),
    scale: (f64, f64),
) -> Result<Command, Error> {
    let ta = f64::from(at) * 1000.0;
    let mut ok = false;
    let c = on_property(doc, fp, &[k], |p| {
        let Some(key) = keyframes_mut(p).find(|key| (time(key) - ta).abs() < 0.5) else {
            return;
        };
        ok = true;
        let v = pair(key.attr("anchor")).1;
        let (this, other) = if right {
            ("next", "previous")
        } else {
            ("previous", "next")
        };
        let dt = if right { to.0.max(0.0) } else { to.0.min(0.0) }.round();
        let o = pair(key.attr(other));
        if o.0 != 0.0 && dt != 0.0 {
            let px = |(t, x): (f64, f64)| (t / scale.0, (x - v) / scale.1);
            let (ox, oy) = px(o);
            let len = ox.hypot(oy);
            let (nx, ny) = px((dt, to.1));
            let n = nx.hypot(ny).max(1e-9);
            let (rx, ry) = (-nx / n * len, -ny / n * len);
            put_pair(key, other, ((rx * scale.0).round(), v + ry * scale.1));
        }
        put_pair(key, this, (dt, to.1));
    })?;
    if !ok {
        return Err(Error::NoElement);
    }
    Ok(c)
}

/// The keyframe button: property `k` keyed at frame `at` with the value it has there (a
/// colour property with its colour).
pub fn add_key(doc: &Document, fp: &FramePath, k: usize, at: u32) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let p = m.properties.get(k).ok_or(Error::NoElement)?;
    // The path's two together, where the instance is seen.
    if matches!(p.id.as_str(), "Motion_X" | "Motion_Y") {
        let (x, y) = m.offset(f64::from(at));
        return crate::motion::key(doc, fp, at, &[("Motion_X", x), ("Motion_Y", y)]);
    }
    let t = m.eased(p, f64::from(at));
    let v = p.value(t).unwrap_or(0.0);
    let tv = num(f64::from(at) * 1000.0);
    let key = if p.keyframes.first().is_some_and(|q| q.color.is_some()) {
        format!(
            "<Keyframe roving=\"0\" timevalue=\"{tv}\" value=\"0x{:08x}\"/>",
            p.color(t).unwrap_or(0)
        )
    } else {
        let v = num(v);
        format!(
            "<Keyframe anchor=\"0,{v}\" next=\"0,{v}\" previous=\"0,{v}\" roving=\"0\" timevalue=\"{tv}\"/>"
        )
    };
    let key = ide_xfl::xml::parse(key.as_bytes()).map_err(|_| Error::Unsupported)?;
    let ta = f64::from(at) * 1000.0;
    on_property(doc, fp, &[k], |p| {
        let mut place = p.children.len();
        for (i, c) in p.children.iter().enumerate() {
            let Node::Element(e) = c else { continue };
            if e.name != "Keyframe" {
                continue;
            }
            if (time(e) - ta).abs() < 0.5 {
                return;
            }
            if time(e) > ta {
                place = i;
                break;
            }
        }
        // A curve is split there, keeping its shape.
        let mut key = key.clone();
        crate::motion::split_at(p, place, ta, v, &mut key);
        p.children.insert(place, Node::Element(key));
    })
}

/// Property `k` of `fp`'s tween, with its partner when it's the path's X or Y: the two have their
/// keyframes and handles together, as in legacy 5.5.
fn with_partner(doc: &Document, fp: &FramePath, k: usize) -> Vec<usize> {
    let m = crate::frame_ref_pub(doc, fp).and_then(ide_tween::xfl::motion_object);
    let ps = m.map(|m| m.properties).unwrap_or_default();
    let path = |id: &str| matches!(id, "Motion_X" | "Motion_Y");
    if !ps.get(k).is_some_and(|p| path(&p.id)) {
        return vec![k];
    }
    (0..ps.len()).filter(|&i| path(&ps[i].id)).collect()
}

/// Removes property `k`'s keyframe at frame `at` (not the first).
pub fn remove_key(doc: &Document, fp: &FramePath, k: usize, at: u32) -> Result<Command, Error> {
    let ta = f64::from(at) * 1000.0;
    let mut ok = false;
    let c = on_property(doc, fp, &with_partner(doc, fp, k), |p| {
        let mut n = 0;
        p.children.retain(|c| match c {
            Node::Element(e) if e.name == "Keyframe" => {
                n += 1;
                let gone = n > 1 && (time(e) - ta).abs() < 0.5;
                ok |= gone;
                !gone
            }
            _ => true,
        });
    })?;
    if !ok {
        return Err(Error::NoElement);
    }
    Ok(c)
}

/// Reverse Keyframes on property `k`: its keys mirrored between its first and last, the
/// values in reverse order, the handles mirrored.
pub fn reverse(doc: &Document, fp: &FramePath, k: usize) -> Result<Command, Error> {
    on_property(doc, fp, &[k], |p| {
        let ks: Vec<Element> = keyframes(p).cloned().collect();
        if ks.len() < 2 {
            return;
        }
        let (t0, t1) = (time(&ks[0]), time(&ks[ks.len() - 1]));
        let mut out: Vec<Element> = ks
            .iter()
            .rev()
            .map(|src| {
                let mut key = src.clone();
                set_attr(&mut key, "timevalue", &num(t0 + t1 - time(src)));
                if src.attr("next").is_some() {
                    let (t, v) = pair(src.attr("next"));
                    put_pair(&mut key, "previous", (-t, v));
                }
                if src.attr("previous").is_some() {
                    let (t, v) = pair(src.attr("previous"));
                    put_pair(&mut key, "next", (-t, v));
                }
                key
            })
            .collect();
        p.children
            .retain(|c| !matches!(c, Node::Element(e) if e.name == "Keyframe"));
        p.children.extend(out.drain(..).map(Node::Element));
    })
}

/// Copy Curve: property `k`'s keyframes.
pub fn copy_curve(doc: &Document, fp: &FramePath, k: usize) -> Option<Vec<Element>> {
    let f = crate::frame_ref_pub(doc, fp)?;
    let mut xml = f.motion_object.clone()?;
    let mut i = 0;
    let mut out = None;
    each_property(&mut xml, &mut |p| {
        if i == k {
            out = Some(keyframes(p).cloned().collect());
        }
        i += 1;
    });
    out
}

/// Paste Curve: property `k`'s keyframes replaced by `curve`'s (those within the span).
pub fn paste_curve(
    doc: &Document,
    fp: &FramePath,
    k: usize,
    curve: &[Element],
) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let end = f64::from(f.duration().saturating_sub(1)) * 1000.0;
    on_property(doc, fp, &[k], |p| {
        p.children
            .retain(|c| !matches!(c, Node::Element(e) if e.name == "Keyframe"));
        p.children.extend(
            curve
                .iter()
                .filter(|key| time(key) <= end + 0.5)
                .cloned()
                .map(Node::Element),
        );
    })
}

/// The Color Effect + menu (`Some`: that effect, replacing the one there) or − menu
/// (`None`: no effect). The instance's own colour goes too: the tween keys the effect.
pub fn set_color_kind(
    doc: &Document,
    fp: &FramePath,
    kind: Option<ColorKind>,
) -> Result<Command, Error> {
    let new = match kind {
        Some(k) => {
            let mut e = ide_xfl::xml::parse(k.xml().as_bytes()).map_err(|_| Error::Unsupported)?;
            crate::motion::one_line(&mut e);
            Some(e)
        }
        None => None,
    };
    let c = edit_core(doc, fp, |core| {
        let colors = find_container(core, "Colors").ok_or(Error::Unsupported)?;
        colors.children.clear();
        if let Some(e) = new {
            colors.children.push(Node::Element(e));
        }
        Ok(())
    })?;
    // The instance's colour transform, cleared (the effect's defaults change nothing).
    let mut d = doc.clone();
    crate::apply(&mut d, &c)?;
    let p = crate::ElementPath {
        timeline: fp.timeline.clone(),
        layer: fp.layer,
        keyframe: fp.keyframe,
        element: vec![0],
    };
    let c2 = crate::color_effect::set(&d, &[p], &crate::color_effect::Effect::None)?;
    Ok(Command::Batch(vec![c, c2]))
}

/// The Color Effect a tween has.
pub fn color_kind(doc: &Document, fp: &FramePath) -> Option<ColorKind> {
    let f = crate::frame_ref_pub(doc, fp)?;
    let mut xml = f.motion_object.clone()?;
    let colors = find_container(&mut xml, "Colors")?;
    colors
        .elements()
        .find_map(|c| c.attr("id").and_then(ColorKind::of))
}

fn find_container<'a>(e: &'a mut Element, id: &str) -> Option<&'a mut Element> {
    if e.name == "PropertyContainer" && e.attr("id") == Some(id) {
        return Some(e);
    }
    e.children.iter_mut().find_map(|c| match c {
        Node::Element(x) => find_container(x, id),
        _ => None,
    })
}
