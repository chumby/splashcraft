//! Motion tweens (legacy 4 and later): Insert ▸ Motion Tween, JSFL `timeline.createMotionObject`
//! and `removeMotionObject`, and property keyframes from edits inside a span, as legacy 5.5 writes
//! them.
//!
//! What legacy 5.5 does:
//! - A motion tween is one frame spanning the tween (`tweenType="motion object"`,
//!   `motionTweenRotate="none"`, `motionTweenScale="false"`, `isMotionObject="true"`,
//!   `visibleAnimationKeyframes="2097151"`, `keyMode="8195"`) holding the instance and a
//!   `<motionObjectXML>` with its `<AnimationCore>` on one line; the layer gets
//!   `animationType="motion object"`.
//! - A new tween has a keyframe at 0 for `Motion_X`, `Motion_Y`, `Rotation_Z` (0), `Skew_X`,
//!   `Skew_Y`, `Scale_X`, `Scale_Y` (the instance matrix decomposed, `%g`-style numbers),
//!   empty `Colors` and `Filters`, and the transformation point as a fraction of the
//!   instance's bounds (`xformPtXOffsetPct`).
//! - Changing the instance at a frame inside the span keys the changed properties there
//!   (moving keys both `Motion_X` and `Motion_Y`).

use crate::{Command, Error, FramePath};
use ide_model::{Document, Item, Layer, List, PageElement, TimelineRef};
use ide_xfl::xml::{Element, Node};

/// A number as legacy 5.5 writes one in motion XML: six significant digits, no trailing zeros.
pub fn num(v: f64) -> String {
    ide_tween::ease::num(v)
}

/// Lays `e` out on one line (no whitespace between children), as legacy 5.5 writes motion XML.
pub(crate) fn one_line(e: &mut Element) {
    let n = e
        .children
        .iter()
        .filter(|c| matches!(c, Node::Element(_)))
        .count();
    if n > 0 {
        e.layout = Some(vec![String::new(); n + 1]);
    }
    for c in e.children.iter_mut() {
        if let Node::Element(x) = c {
            one_line(x);
        }
    }
}

pub(crate) fn keyframe(t: f64, v: f64) -> String {
    let v = num(v);
    format!(
        "<Keyframe anchor=\"0,{v}\" next=\"0,{v}\" previous=\"0,{v}\" roving=\"0\" timevalue=\"{}\"/>",
        num(t * 1000.0)
    )
}

fn property(id: &str, keys: &[(f64, f64)]) -> String {
    let mut s = format!(
        "<Property enabled=\"1\" id=\"{id}\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\">"
    );
    for &(t, v) in keys {
        s += &keyframe(t, v);
    }
    s + "</Property>"
}

/// An instance matrix's parts as motion properties: skew X, skew Y (degrees), scale X,
/// scale Y (percent).
pub fn parts(m: [f64; 6]) -> (f64, f64, f64, f64) {
    let [a, b, c, d, ..] = m;
    (
        (-c).atan2(d).to_degrees(),
        b.atan2(a).to_degrees(),
        a.hypot(b) * 100.0,
        c.hypot(d) * 100.0,
    )
}

/// A new tween's `<motionObjectXML>`, `frames` long, for an instance with matrix `m` and
/// its transformation point at `(px, py)` of its bounds.
fn new_xml(frames: u32, m: [f64; 6], (px, py): (f64, f64)) -> Element {
    let (kx, ky, sx, sy) = parts(m);
    let s = format!(
        "<motionObjectXML><AnimationCore TimeScale=\"24000\" Version=\"1\" duration=\"{}\">\
         <TimeMap strength=\"0\" type=\"Quadratic\"/><metadata><names><name langID=\"en_US\" \
         value=\"\"/></names><Settings orientToPath=\"0\" xformPtXOffsetPct=\"{}\" \
         xformPtYOffsetPct=\"{}\" xformPtZOffsetPixels=\"0\"/></metadata>\
         <PropertyContainer id=\"headContainer\"><PropertyContainer id=\"Basic_Motion\">{}{}{}\
         </PropertyContainer><PropertyContainer id=\"Transformation\">{}{}{}{}\
         </PropertyContainer><PropertyContainer id=\"Colors\"/><PropertyContainer \
         id=\"Filters\"/></PropertyContainer></AnimationCore></motionObjectXML>",
        frames * 1000,
        num(px),
        num(py),
        property("Motion_X", &[(0.0, 0.0)]),
        property("Motion_Y", &[(0.0, 0.0)]),
        property("Rotation_Z", &[(0.0, 0.0)]),
        property("Skew_X", &[(0.0, kx)]),
        property("Skew_Y", &[(0.0, ky)]),
        property("Scale_X", &[(0.0, sx)]),
        property("Scale_Y", &[(0.0, sy)]),
    );
    let mut e = ide_xfl::xml::parse(s.as_bytes()).expect("well-formed motion XML");
    one_line(&mut e);
    e
}

/// Changes keyframe `fp` with `f`, as one command.
pub(crate) fn edit_frame(
    doc: &Document,
    fp: &FramePath,
    f: impl FnOnce(&mut ide_model::Frame) -> Result<(), Error>,
) -> Result<Command, Error> {
    let mut ls = layers(doc, &fp.timeline)?;
    let fr = ls
        .get_mut(fp.layer)
        .and_then(|l| l.frames.as_mut())
        .and_then(|fr| fr.iter_mut().nth(fp.keyframe))
        .ok_or(Error::NoElement)?;
    f(fr)?;
    Ok(command(&fp.timeline, ls))
}

pub(crate) fn layers(doc: &Document, tl: &TimelineRef) -> Result<Vec<Layer>, Error> {
    let t = doc.timeline(tl).ok_or(Error::NoTimeline)?;
    t.layers
        .iter()
        .flat_map(|l| l.items.iter())
        .map(|it| match it {
            Item::Typed(l) => Ok(l.clone()),
            _ => Err(Error::Unsupported),
        })
        .collect()
}

pub(crate) fn command(tl: &TimelineRef, layers: Vec<Layer>) -> Command {
    let mut list = List::new("layers");
    list.items = layers.into_iter().map(Item::Typed).collect();
    Command::SetLayers {
        timeline: tl.clone(),
        layers: Some(list),
    }
}

/// The frames where the keyframes of `layer` whose spans frames `from`.`to` touch start: what a
/// motion tween made of a selection tweens.
pub fn spans_in(doc: &Document, tl: &TimelineRef, layer: usize, from: u32, to: u32) -> Vec<u32> {
    let l = layers(doc, tl)
        .ok()
        .and_then(|ls| ls.into_iter().nth(layer));
    (l.iter()
        .filter_map(|l| l.frames.as_ref())
        .flat_map(|f| f.iter()))
    .map(|f| (f.index.unwrap_or(0), f.duration()))
    .filter(|&(i, n)| i < to.max(from + 1) && from < i + n)
    .map(|(i, _)| i)
    .collect()
}

/// Insert ▸ Motion Tween on the keyframe of `layer` holding `frame`: its whole span, no frame more
/// or less. Only a layer of one single frame grows, to a second (a frame with keyframes after it,
/// or before, stays one frame).
pub fn create_span(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
) -> Result<Command, Error> {
    let ls = layers(doc, tl)?;
    let frames = ls.get(layer).and_then(|l| l.frames.as_ref());
    let frames = frames.ok_or(Error::NoElement)?;
    let (start, n) = (frames.iter())
        .map(|f| (f.index.unwrap_or(0), f.duration()))
        .find(|&(i, n)| i <= frame && frame < i + n)
        .ok_or(Error::NoElement)?;
    let alone = n == 1 && frames.iter().count() == 1;
    let n = if alone {
        (doc.dom.frame_rate().round() as u32).max(2)
    } else {
        n
    };
    create(doc, tl, layer, start, start + n - 1)
}

/// Makes the keyframe of `layer` at frame `start` a motion tween through frame `end`
/// (the span grows over the frames after it, which it takes). Its one element must be a
/// symbol instance.
pub fn create(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    start: u32,
    end: u32,
) -> Result<Command, Error> {
    let mut ls = layers(doc, tl)?;
    let l = ls.get_mut(layer).ok_or(Error::NoElement)?;
    let frames = l.frames.as_mut().ok_or(Error::NoElement)?;
    let k = frames
        .iter()
        .position(|f| {
            let i = f.index.unwrap_or(0);
            i <= start && start < i + f.duration()
        })
        .ok_or(Error::NoElement)?;
    let f0 = frames.iter().nth(k).cloned().ok_or(Error::NoElement)?;
    let first = f0.index.unwrap_or(0);
    let end = end.max(first);
    let mut target = match f0
        .elements
        .iter()
        .flat_map(|l| l.iter())
        .collect::<Vec<_>>()[..]
    {
        [e @ (PageElement::SymbolInstance(_) | PageElement::Text(_))] => e.clone(),
        _ => return Err(Error::Unsupported),
    };
    centre_text(doc, &mut target);
    let m = crate::element_matrix(&target).ok_or(Error::Unsupported)?;
    let tp = pivot_of(&target);
    // The transformation point as a fraction of the target's own bounds.
    let pct = own_bounds(doc, &target).map_or((0.5, 0.5), |b| {
        let f = |v: f64, lo: f64, hi: f64| if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
        (f(tp.0, b.0, b.2), f(tp.1, b.1, b.3))
    });
    let mut f = f0.clone();
    if matches!(target, PageElement::Text(_))
        && let Some(Item::Typed(e)) = (f.elements.as_mut())
            .and_then(|l| l.items.iter_mut().find(|i| matches!(i, Item::Typed(_))))
    {
        *e = target;
    }
    f.duration = (end > first).then_some(end - first + 1);
    f.tween_type = Some("motion object".into());
    f.motion_tween_rotate = Some("none".into());
    f.motion_tween_rotate_times = None;
    f.motion_tween_scale = Some(false);
    f.motion_tween_orient_to_path = None;
    f.motion_tween_sync = None;
    f.motion_tween_snap = None;
    f.acceleration = None;
    f.is_motion_object = Some(true);
    f.visible_animation_keyframes = Some("2097151".into());
    f.key_mode = Some(8195);
    let mut xml = new_xml(end - first + 1, m, pct);
    // A 3D clip: its turn goes into the motion too.
    if let Some(Item::Typed(PageElement::SymbolInstance(i))) =
        (f.elements.as_mut()).and_then(|l| l.items.iter_mut().find(|i| matches!(i, Item::Typed(_))))
        && let Some(m3) = (i.matrix_3d.as_deref()).and_then(ide_model::three_d::Matrix3D::parse)
    {
        let angles = into_3d_tween(i, m, tp, &m3);
        add_3d_properties(&mut xml, angles);
    }
    f.motion_object = Some(xml);
    // The span takes the frames after it up to `end`.
    let mut out: Vec<ide_model::Frame> = Vec::new();
    for (i, g) in frames.iter().enumerate() {
        if i == k {
            out.push(f.clone());
            continue;
        }
        let gi = g.index.unwrap_or(0);
        let ge = gi + g.duration();
        if gi > first && gi <= end {
            if ge > end + 1 {
                // Keeps what lies beyond the span.
                let mut rest = g.clone();
                rest.index = Some(end + 1);
                rest.duration = (ge - end - 1 > 1).then_some(ge - end - 1);
                out.push(rest);
            }
            continue;
        }
        out.push(g.clone());
    }
    let mut list = List::new("frames");
    list.items = out.into_iter().map(Item::Typed).collect();
    l.frames = Some(list);
    l.animation_type = Some("motion object".into());
    Ok(command(tl, ls))
}

/// Edit ▸ Timeline ▸ Paste Motion (JSFL `pasteMotion`) onto the keyframe of `layer` at
/// `frame`: a motion tween of the copied motion's length made there, its `<motionObjectXML>`
/// the copied one as it was (jobs m7-copymotion*: the target instance keeps its own place).
pub fn paste(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
    motion: &Element,
) -> Result<Command, Error> {
    let m = ide_tween::motion::parse(motion).ok_or(Error::Unsupported)?;
    let frames = (m.duration.round() as u32).max(1);
    let start = layers(doc, tl)?
        .get(layer)
        .and_then(|l| {
            l.frames.as_ref()?.iter().find_map(|f| {
                let i = f.index.unwrap_or(0);
                (i <= frame && frame < i + f.duration()).then_some(i)
            })
        })
        .ok_or(Error::NoElement)?;
    // An existing tween there is replaced.
    let mut d = doc.clone();
    let mut cmds = Vec::new();
    if span_at(&d, tl, layer, start).is_some() {
        let c = remove(&d, tl, layer, start)?;
        crate::apply(&mut d, &c)?;
        cmds.push(c);
    }
    let c = create(&d, tl, layer, start, start + frames - 1)?;
    crate::apply(&mut d, &c)?;
    cmds.push(c);
    let mut ls = layers(&d, tl)?;
    let f = ls
        .get_mut(layer)
        .and_then(|l| l.frames.as_mut())
        .and_then(|fr| fr.iter_mut().find(|f| f.index.unwrap_or(0) == start))
        .ok_or(Error::NoElement)?;
    f.motion_object = Some(motion.clone());
    cmds.push(command(tl, ls));
    Ok(Command::Batch(cmds))
}

/// A Motion Preset (its `<AnimationCore>`) applied to the instance of `layer`'s keyframe at
/// `frame`, as legacy 5.5 applies one (job m7-presets, mp_*): the keyframe's span becomes a motion
/// tween of the preset's length (a longer span cut, a tween there replaced), with the preset's
/// motion; the instance keeps its place, its transformation point moved to the preset's fraction of
/// its bounds (to the twip below).
pub fn apply_preset(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
    preset: &Element,
) -> Result<Command, Error> {
    let core = if preset.name == "AnimationCore" {
        preset.clone()
    } else {
        preset
            .elements()
            .find(|e| e.name == "AnimationCore")
            .cloned()
            .ok_or(Error::Unsupported)?
    };
    let m = ide_tween::motion::parse(&core).ok_or(Error::Unsupported)?;
    let len = (m.duration.round() as u32).max(1);
    let (pct_x, pct_y) = {
        let mut v = (0.5, 0.5);
        core.walk(&mut |e| {
            if e.name == "Settings" {
                let f = |n: &str| e.attr(n).and_then(|x| x.parse::<f64>().ok());
                v = (
                    f("xformPtXOffsetPct").unwrap_or(0.5),
                    f("xformPtYOffsetPct").unwrap_or(0.5),
                );
            }
        });
        v
    };
    let mut d = doc.clone();
    let mut cmds = Vec::new();
    let mut run = |d: &mut Document, c: Command| -> Result<(), Error> {
        crate::apply(d, &c)?;
        cmds.push(c);
        Ok(())
    };
    if span_at(&d, tl, layer, frame).is_some() {
        let c = remove(&d, tl, layer, frame)?;
        run(&mut d, c)?;
    }
    let (start, dur) = layers(&d, tl)?
        .get(layer)
        .and_then(|l| {
            l.frames.as_ref()?.iter().find_map(|f| {
                let i = f.index.unwrap_or(0);
                (i <= frame && frame < i + f.duration()).then_some((i, f.duration()))
            })
        })
        .ok_or(Error::NoElement)?;
    if dur > len {
        let c = crate::frames::apply(
            &d,
            tl,
            &[layer],
            &crate::frames::Op::RemoveFrames(start + len, start + dur),
            0,
        )?;
        run(&mut d, c)?;
    }
    // The transformation point at the preset's place in the instance's bounds.
    let kf = layers(&d, tl)?
        .get(layer)
        .and_then(|l| {
            l.frames
                .as_ref()?
                .iter()
                .position(|f| f.index.unwrap_or(0) == start)
        })
        .ok_or(Error::NoElement)?;
    let path = crate::ElementPath {
        timeline: tl.clone(),
        layer,
        keyframe: kf,
        element: vec![0],
    };
    let Some(PageElement::SymbolInstance(i)) = crate::element(&d, &path).cloned() else {
        return Err(Error::Unsupported);
    };
    let mut plain = PageElement::SymbolInstance(i.clone());
    if let PageElement::SymbolInstance(p) = &mut plain {
        (p.matrix, p.matrix_3d) = (None, None);
    }
    let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    if let Some(b) = crate::symbol::element_bounds(&d, &plain, ident, 0) {
        let floor = |v: f64| (v * 20.0 + 1e-6).floor() / 20.0 + 0.0;
        let (x, y) = (
            floor(b.0 + pct_x * (b.2 - b.0)),
            floor(b.1 + pct_y * (b.3 - b.1)),
        );
        let mut i = i;
        let mut p = ide_model::geom::Point::default();
        (p.x, p.y) = ((x != 0.0).then_some(x), (y != 0.0).then_some(y));
        i.transformation_point = Some(ide_model::node::Wrapped::new("transformationPoint", p));
        run(
            &mut d,
            Command::Replace {
                path,
                element: Box::new(PageElement::SymbolInstance(i)),
            },
        )?;
    }
    let c = create(&d, tl, layer, start, start + len - 1)?;
    run(&mut d, c)?;
    // The instance takes the preset's colour effect at its first frame (mp_fly_in_left:
    // alpha 0).
    let effect = if let Some(a) = m.value("Alpha_Amount", 0.0) {
        crate::color_effect::Effect::Alpha(a)
    } else if let Some(b) = m.value("Brightness_Amount", 0.0) {
        crate::color_effect::Effect::Brightness(b)
    } else if let Some(t) = m.value("Tint_Amount", 0.0) {
        let c = m
            .property("Tint_Color")
            .and_then(|p| p.color(0.0))
            .unwrap_or(0);
        crate::color_effect::Effect::Tint(format!("#{:06X}", c >> 8), t)
    } else {
        crate::color_effect::Effect::None
    };
    if effect != crate::color_effect::Effect::None
        && effect != crate::color_effect::Effect::Alpha(100.0)
    {
        let p = crate::ElementPath {
            timeline: tl.clone(),
            layer,
            keyframe: kf,
            element: vec![0],
        };
        if let Some(PageElement::SymbolInstance(mut i)) = crate::element(&d, &p).cloned() {
            i.color = effect
                .color()
                .map(|c| ide_model::node::Wrapped::new("color", c));
            run(
                &mut d,
                Command::Replace {
                    path: p,
                    element: Box::new(PageElement::SymbolInstance(i)),
                },
            )?;
        }
    }
    // The preset's motion, with the Settings the instance now has.
    let mut ls = layers(&d, tl)?;
    let f = ls
        .get_mut(layer)
        .and_then(|l| l.frames.as_mut())
        .and_then(|fr| fr.iter_mut().find(|f| f.index.unwrap_or(0) == start))
        .ok_or(Error::NoElement)?;
    let made = f.motion_object.clone().ok_or(Error::Unsupported)?;
    let mut settings = None;
    made.walk(&mut |e| {
        if e.name == "Settings" {
            settings = Some(e.clone());
        }
    });
    let mut core = core;
    fn put(e: &mut Element, s: &Element) {
        for c in e.children.iter_mut() {
            if let Node::Element(x) = c {
                if x.name == "Settings" {
                    for (k, v) in &s.attrs {
                        if k.starts_with("xformPt") {
                            match x.attrs.iter_mut().find(|(n, _)| n == k) {
                                Some((_, o)) => *o = v.clone(),
                                None => x.attrs.push((k.clone(), v.clone())),
                            }
                        }
                    }
                } else {
                    put(x, s);
                }
            }
        }
    }
    if let Some(st) = &settings {
        put(&mut core, st);
    }
    one_line(&mut core);
    let mut xml = Element::new("motionObjectXML");
    xml.children.push(Node::Element(core));
    one_line(&mut xml);
    f.motion_object = Some(xml);
    cmds.push(command(tl, ls));
    Ok(Command::Batch(cmds))
}

/// The `<motionObjectXML>` of the motion tween covering `frame` on `layer` (Edit ▸
/// Timeline ▸ Copy Motion, JSFL `copyMotion`: the whole tween, whatever frames of it are
/// selected).
pub fn copy(doc: &Document, tl: &TimelineRef, layer: usize, frame: u32) -> Option<Element> {
    let (fp, _) = span_at(doc, tl, layer, frame)?;
    crate::frame_ref_pub(doc, &fp)?.motion_object.clone()
}

/// Remove Tween: the span stays, a plain keyframe with the instance as it starts.
pub fn remove(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
) -> Result<Command, Error> {
    let mut ls = layers(doc, tl)?;
    let l = ls.get_mut(layer).ok_or(Error::NoElement)?;
    let frames = l.frames.as_mut().ok_or(Error::NoElement)?;
    let f = frames
        .iter_mut()
        .find(|f| {
            let i = f.index.unwrap_or(0);
            i <= frame && frame < i + f.duration()
        })
        .ok_or(Error::NoElement)?;
    if f.motion_object.is_none() {
        return Err(Error::Unsupported);
    }
    f.motion_object = None;
    f.tween_type = None;
    f.motion_tween_rotate = None;
    f.motion_tween_scale = None;
    f.is_motion_object = None;
    f.visible_animation_keyframes = None;
    f.key_mode = Some(9728);
    let any = frames.iter().any(|f| f.motion_object.is_some());
    if !any {
        l.animation_type = None;
    }
    Ok(command(tl, ls))
}

/// The motion tween span of `layer` holding `frame`, and `frame`'s offset into it.
pub fn span_at(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
) -> Option<(FramePath, u32)> {
    let t = doc.timeline(tl)?;
    let l = t.layers.as_ref()?.iter().nth(layer)?;
    let (k, f) = l.frames.as_ref()?.iter().enumerate().find(|(_, f)| {
        let i = f.index.unwrap_or(0);
        i <= frame && frame < i + f.duration()
    })?;
    f.motion_object.as_ref()?;
    Some((
        FramePath {
            timeline: tl.clone(),
            layer,
            keyframe: k,
            group: Vec::new(),
        },
        frame - f.index.unwrap_or(0),
    ))
}

/// Why nothing can be drawn on `fp`: it is a motion tween's span. Legacy 5.5's alert, also a
/// script's error.
pub fn no_drawing(doc: &Document, fp: &FramePath) -> Option<String> {
    if !fp.group.is_empty() {
        return None;
    }
    crate::frame_ref_pub(doc, fp)?.motion_object.as_ref()?;
    let l = doc.timeline(&fp.timeline)?;
    let l = l.layers.as_ref()?.iter().nth(fp.layer)?;
    Some(format!(
        "The current selection in layer '{}' is a tween span, which does not support drawing.",
        l.name.as_deref().unwrap_or("")
    ))
}

/// Whether `e` can be a motion tween's target.
pub fn can_be_target(e: &PageElement) -> bool {
    matches!(e, PageElement::SymbolInstance(_) | PageElement::Text(_))
}

/// The alert for something put on a motion tween's span that can't be its target (legacy 5.5).
pub const NOT_A_PATH: &str = "The object you are trying to paste cannot be interpreted as a \
     path. Only strokes with two endpoints are valid for this operation.";

/// The alert after text became the target of a motion it can't have all of.
pub const REMOVED_PROPERTIES: &str = "The motion contained color, filter and/or 3D properties \
     that cannot be applied the selected object(s). The unsupported properties were removed.";

/// An element's transformation point, in its own coordinates.
fn pivot_of(e: &PageElement) -> (f64, f64) {
    let p = match e {
        PageElement::SymbolInstance(i) => i.transformation_point.as_ref(),
        PageElement::Text(t) => t.transformation_point.as_ref(),
        _ => None,
    };
    p.and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)))
}

/// An element's bounds in its own coordinates.
fn own_bounds(doc: &Document, e: &PageElement) -> Option<(f64, f64, f64, f64)> {
    let mut plain = e.clone();
    match &mut plain {
        PageElement::SymbolInstance(i) => (i.matrix, i.matrix_3d) = (None, None),
        PageElement::Text(t) => t.matrix = None,
        _ => {}
    }
    crate::symbol::element_bounds(doc, &plain, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0)
}

/// A text field about to be tweened gets its transformation point: its middle.
fn centre_text(doc: &Document, e: &mut PageElement) {
    let Some(b) = own_bounds(doc, e) else { return };
    if let PageElement::Text(t) = e
        && t.transformation_point.is_none()
    {
        let mut p = ide_model::geom::Point::default();
        (p.x, p.y) = (Some((b.0 + b.2) / 2.0), Some((b.1 + b.3) / 2.0));
        t.transformation_point = Some(ide_model::node::Wrapped::new("transformationPoint", p));
    }
}

/// Makes `new`, placed as it is to appear `offset` frames in, the target of span `fp` in place of
/// the one there (legacy 5.5's Paste): the motion stays and gives it its size, turn, colour and
/// filters; its transformation point is where it was placed. With text, what a text field can't
/// have leaves the motion: `true` then.
pub fn replace_target(
    doc: &Document,
    fp: &FramePath,
    offset: u32,
    new: PageElement,
) -> Result<(Command, bool), Error> {
    if !can_be_target(&new) {
        return Err(Error::Unsupported);
    }
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let old = f.elements.iter().flat_map(|l| l.iter()).next().cloned();
    let mut new = new;
    centre_text(doc, &mut new);
    let was = crate::element_matrix(&new).ok_or(Error::Unsupported)?;
    let tp = pivot_of(&new);
    let spot = (
        was[0] * tp.0 + was[2] * tp.1 + was[4],
        was[1] * tp.0 + was[3] * tp.1 + was[5],
    );
    let by = if offset == 0 {
        (0.0, 0.0)
    } else {
        m.offset(f64::from(offset))
    };
    // The old target's size and turn at the start, which the motion's keys go with.
    let l = match &old {
        Some(PageElement::SymbolInstance(i)) if i.matrix_3d.is_some() => was,
        Some(e) => crate::element_matrix(e).unwrap_or(was),
        None => was,
    };
    let twip = |v: f64| (v * 20.0).round() / 20.0;
    let mx = [
        l[0],
        l[1],
        l[2],
        l[3],
        twip(spot.0 - by.0 - (l[0] * tp.0 + l[2] * tp.1)),
        twip(spot.1 - by.1 - (l[1] * tp.0 + l[3] * tp.1)),
    ];
    let text = match &mut new {
        PageElement::SymbolInstance(i) => {
            crate::set_matrix(&mut i.matrix, mx);
            if let Some(PageElement::SymbolInstance(o)) = &old {
                (i.color, i.filters) = (o.color.clone(), o.filters.clone());
            }
            false
        }
        PageElement::Text(t) => {
            crate::set_matrix(&mut t.matrix, mx);
            match &old {
                Some(PageElement::SymbolInstance(o)) => t.filters = o.filters.clone(),
                Some(PageElement::Text(o)) => t.filters = o.filters.clone(),
                _ => {}
            }
            true
        }
        _ => false,
    };
    let mut removed = false;
    let c = edit_frame(doc, fp, |f| {
        if text && let Some(xml) = f.motion_object.as_mut() {
            removed = leave_text_properties(xml);
        }
        let mut list = List::new("elements");
        list.items.push(Item::Typed(new.clone()));
        f.elements = Some(list);
        Ok(())
    })?;
    Ok((c, removed))
}

/// Takes what a text field can't have out of a motion: colour effects and 3D. Whether there
/// was any.
fn leave_text_properties(e: &mut Element) -> bool {
    let colors = e.name == "PropertyContainer" && e.attr("id") == Some("Colors");
    let n = e.children.len();
    e.children.retain(|c| match c {
        Node::Element(x) => !(colors || x.attr("id").is_some_and(|id| PROPS_3D.contains(&id))),
        _ => !colors,
    });
    let mut gone = e.children.len() != n;
    for c in e.children.iter_mut() {
        if let Node::Element(x) = c {
            gone |= leave_text_properties(x);
        }
    }
    gone
}

/// Writes the 3D clip `i` (its `<matrix>` `m`, transformation point `tp`, `matrix3D` `m3` put on
/// top) as a 3D tween's keyframe has it, where it was (as legacy 5.5): `matrix3D` with the turn,
/// and the place of the transformation point; `<matrix>`
/// only for a scale or skew; the point in the parent's coordinates. Returns the turn as Rotation_X,
/// Y and Z.
fn into_3d_tween(
    i: &mut ide_model::SymbolInstance,
    m: [f64; 6],
    tp: (f64, f64),
    m3: &ide_model::three_d::Matrix3D,
) -> [f64; 3] {
    let [a, b, c, d, tx, ty] = m;
    let r = &m3.r;
    let angles = [
        r[1][2].atan2(r[2][2]),
        (-r[0][2]).clamp(-1.0, 1.0).asin(),
        r[0][1].atan2(r[0][0]),
    ]
    .map(f64::to_degrees);
    let flat = (a * tp.0 + c * tp.1 + tx, b * tp.0 + d * tp.1 + ty);
    let at = [0, 1, 2].map(|j| flat.0 * r[0][j] + flat.1 * r[1][j] + m3.t[j]);
    let det = a * d - b * c;
    let plain = [a, b, c, d] == [1.0, 0.0, 0.0, 1.0] || det.abs() < 1e-12;
    let mut out = *m3;
    out.t = at;
    let point = if plain {
        // The whole matrix in `matrix3D`.
        let o = [0, 1, 2].map(|j| tp.0 * r[0][j] + tp.1 * r[1][j]);
        out.t = [0, 1, 2].map(|j| at[j] - o[j]);
        i.matrix = None;
        (at[0], at[1])
    } else {
        let by = (a * tp.0 + c * tp.1, b * tp.0 + d * tp.1);
        crate::set_matrix(&mut i.matrix, [a, b, c, d, -by.0, -by.1]);
        let (x, y) = (at[0] + by.0, at[1] + by.1);
        ((d * x - c * y) / det, (a * y - b * x) / det)
    };
    i.matrix_3d = Some(out.write());
    let mut p = ide_model::geom::Point::default();
    (p.x, p.y) = (
        (point.0 != 0.0).then_some(point.0),
        (point.1 != 0.0).then_some(point.1),
    );
    i.transformation_point = Some(ide_model::node::Wrapped::new("transformationPoint", p));
    angles
}

/// A new motion's Motion_Z, Rotation_X and Rotation_Y after Motion_Y, and its turn `angles`.
fn add_3d_properties(xml: &mut Element, angles: [f64; 3]) {
    let Some(basic) = container_mut(xml, "Basic_Motion") else {
        return;
    };
    let one = |s: String| {
        let mut e = ide_xfl::xml::parse(s.as_bytes()).expect("well-formed property");
        one_line(&mut e);
        Node::Element(e)
    };
    basic.children = vec![
        one(property("Motion_X", &[(0.0, 0.0)])),
        one(property("Motion_Y", &[(0.0, 0.0)])),
        one(property("Motion_Z", &[(0.0, 0.0)])),
        one(property("Rotation_X", &[(0.0, angles[0])])),
        one(property("Rotation_Y", &[(0.0, angles[1])])),
        one(property("Rotation_Z", &[(0.0, angles[2])])),
    ];
    one_line(basic);
}

fn container_mut<'a>(e: &'a mut Element, id: &str) -> Option<&'a mut Element> {
    if e.name == "PropertyContainer" && e.attr("id") == Some(id) {
        return Some(e);
    }
    e.children.iter_mut().find_map(|c| match c {
        Node::Element(x) => container_mut(x, id),
        _ => None,
    })
}

/// Keys properties at `offset` frames into span `fp`: each `(id, value)` sets that
/// property's keyframe there (adding one, or changing the one at that time).
pub fn key(
    doc: &Document,
    fp: &FramePath,
    offset: u32,
    values: &[(&str, f64)],
) -> Result<Command, Error> {
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let f = l
        .frames
        .as_mut()
        .and_then(|fr| fr.iter_mut().nth(fp.keyframe))
        .ok_or(Error::NoElement)?;
    let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
    let tv = num(f64::from(offset) * 1000.0);
    let before = ide_tween::motion::parse(xml).unwrap_or_default();
    let orient = before.orient_to_path;
    // X or Y alone takes the other along, kept where the instance is seen there (legacy 5.5: X
    // typed 300 on a curved path, Y stayed 135.4).
    let mut values = values.to_vec();
    if offset > 0 {
        let (x, y) = before.offset(f64::from(offset));
        for (id, other, v) in [("Motion_X", "Motion_Y", y), ("Motion_Y", "Motion_X", x)] {
            if values.iter().any(|q| q.0 == id)
                && !values.iter().any(|q| q.0 == other)
                && let Some(p) = before.property(other)
                && !p
                    .keyframes
                    .iter()
                    .any(|k| (k.time - f64::from(offset)).abs() < 1e-6)
            {
                values.push((other, v));
            }
        }
    }
    for &(id, v) in &values {
        // Oriented to its path, a turn turns every frame's baked rotation (as legacy 5.5 does).
        if orient && id == "Rotation_Z" {
            let delta = v - before.value(id, f64::from(offset)).unwrap_or(0.0);
            if let Some(p) = property_mut(xml, id) {
                shift_keys(p, delta);
            }
            continue;
        }
        let mut done = false;
        // The property, by id, in any container (added to its container if missing).
        fn find<'a>(e: &'a mut Element, id: &str) -> Option<&'a mut Element> {
            if e.name == "Property" && e.attr("id") == Some(id) {
                return Some(e);
            }
            for c in e.children.iter_mut() {
                if let Node::Element(x) = c
                    && let Some(p) = find(x, id)
                {
                    return Some(p);
                }
            }
            None
        }
        // Its container (a colour effect's in its own under Colors).
        let (container, sub) = match id {
            "Motion_X" | "Motion_Y" | "Motion_Z" | "Rotation_X" | "Rotation_Y" | "Rotation_Z" => {
                ("Basic_Motion", None)
            }
            "Skew_X" | "Skew_Y" | "Scale_X" | "Scale_Y" => ("Transformation", None),
            s if s.starts_with("Alpha_") => ("Colors", Some("Alpha_ColorXform")),
            s if s.starts_with("Brightness_") => ("Colors", Some("Brightness_ColorXform")),
            s if s.starts_with("Tint_") => ("Colors", Some("Tint_ColorXform")),
            _ => ("Filters", None),
        };
        if let Some(sub) = sub {
            let has = {
                fn has(e: &Element, id: &str) -> bool {
                    (e.name == "PropertyContainer" && e.attr("id") == Some(id))
                        || e.elements().any(|c| has(c, id))
                }
                has(xml, sub)
            };
            if !has {
                fn colors(e: &mut Element) -> Option<&mut Element> {
                    if e.name == "PropertyContainer" && e.attr("id") == Some("Colors") {
                        return Some(e);
                    }
                    e.children.iter_mut().find_map(|c| match c {
                        Node::Element(x) => colors(x),
                        _ => None,
                    })
                }
                if let Some(c) = colors(xml) {
                    let mut pc = Element::new("PropertyContainer");
                    pc.attrs.push(("id".into(), sub.into()));
                    c.children.push(Node::Element(pc));
                    one_line(c);
                }
            }
        }
        let container = sub.unwrap_or(container);
        if find(xml, id).is_none() {
            fn container_of<'a>(e: &'a mut Element, id: &str) -> Option<&'a mut Element> {
                if e.name == "PropertyContainer" && e.attr("id") == Some(id) {
                    return Some(e);
                }
                for c in e.children.iter_mut() {
                    if let Node::Element(x) = c
                        && let Some(p) = container_of(x, id)
                    {
                        return Some(p);
                    }
                }
                None
            }
            let Some(c) = container_of(xml, container) else {
                continue;
            };
            let mut p = ide_xfl::xml::parse(property(id, &[]).as_bytes()).expect("property");
            p.children.clear();
            c.children.push(Node::Element(p));
            one_line(c);
        }
        let Some(p) = find(xml, id) else { continue };
        // A colour property's keyframes hold the colour (`v` as 0xRRGGBB, alpha ff).
        let text = if id == "Tint_Color" {
            format!(
                "<Keyframe roving=\"0\" timevalue=\"{}\" value=\"0x{:06x}ff\"/>",
                num(f64::from(offset) * 1000.0),
                v as u32 & 0xFF_FFFF
            )
        } else {
            keyframe(f64::from(offset), v)
        };
        let k = ide_xfl::xml::parse(text.as_bytes()).expect("keyframe");
        let mut at = p.children.len();
        for (i, c) in p.children.iter_mut().enumerate() {
            let Node::Element(e) = c else { continue };
            let t: f64 = e
                .attr("timevalue")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0);
            if num(t) == tv {
                // A keyframe already there keeps its handles, moved with it.
                let old = std::mem::replace(e, k.clone());
                keep_handles(&old, e, v);
                done = true;
                break;
            }
            if t > f64::from(offset) * 1000.0 {
                at = i;
                break;
            }
        }
        if !done {
            let mut k = k;
            // Inside a curved stretch of a property's graph the curve is split there, as legacy 5.5
            // does, keeping its shape: the new key's handles are the split's, moved with the value
            // typed.
            split_at(p, at, f64::from(offset) * 1000.0, v, &mut k);
            p.children.insert(at, Node::Element(k));
        }
        one_line(p);
    }
    // A changed path re-bakes the rotations along it.
    if orient && values.iter().any(|(id, _)| id.starts_with("Motion_")) {
        bake_orient(xml);
    }
    Ok(command(&fp.timeline, ls))
}

/// Keyframe `k` (value `v`) taking the place of `old`: the handles `old` has, moved with the
/// value.
pub(crate) fn keep_handles(old: &Element, k: &mut Element, v: f64) {
    let pair = |name: &str| -> Option<(f64, f64)> {
        let (t, x) = old.attr(name)?.split_once(',')?;
        Some((t.trim().parse().ok()?, x.trim().parse().ok()?))
    };
    let Some((_, was)) = pair("anchor") else {
        return;
    };
    for h in ["previous", "next"] {
        if let Some((t, x)) = pair(h).filter(|q| q.0 != 0.0) {
            let s = format!("{},{}", num(t), num(x - was + v));
            match k.attrs.iter_mut().find(|(n, _)| n == h) {
                Some(a) => a.1 = s,
                None => k.attrs.push((h.into(), s)),
            }
        }
    }
}

/// A key `k` going in at child `at` of property `p`, time `t` (ms), value `v`: if the
/// stretch it falls in is curved (a handle between its keys), that cubic is split at `t`
/// (de Casteljau): the keys around keep the outer halves' handles and `k` gets the inner
/// ones, shifted by `v` less the curve's value there; times in whole ms.
pub(crate) fn split_at(p: &mut Element, at: usize, t: f64, v: f64, k: &mut Element) {
    let pair = |e: &Element, name: &str| -> (f64, f64) {
        let mut it = e
            .attr(name)
            .unwrap_or("0,0")
            .split(',')
            .map(|x| x.trim().parse().unwrap_or(0.0));
        (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0))
    };
    let time = |e: &Element| -> f64 {
        e.attr("timevalue")
            .and_then(|x| x.parse().ok())
            .unwrap_or(0.0)
    };
    let before = p.children[..at]
        .iter()
        .rposition(|c| matches!(c, Node::Element(_)));
    let after = p.children[at..]
        .iter()
        .position(|c| matches!(c, Node::Element(_)))
        .map(|i| i + at);
    let (Some(ia), Some(ib)) = (before, after) else {
        return;
    };
    let (Node::Element(a), Node::Element(b)) = (&p.children[ia], &p.children[ib]) else {
        return;
    };
    let (ta, tb) = (time(a), time(b));
    let (an, bp) = (pair(a, "next"), pair(b, "previous"));
    if an.0 == 0.0 && bp.0 == 0.0 || !(ta < t && t < tb) {
        return;
    }
    let p0 = (ta, pair(a, "anchor").1);
    let p3 = (tb, pair(b, "anchor").1);
    let p1 = (ta + an.0, an.1);
    let p2 = (tb + bp.0, bp.1);
    let lerp =
        |x: (f64, f64), y: (f64, f64), u: f64| (x.0 + (y.0 - x.0) * u, x.1 + (y.1 - x.1) * u);
    let at_u = |u: f64| {
        let (q01, q12, q23) = (lerp(p0, p1, u), lerp(p1, p2, u), lerp(p2, p3, u));
        let (q012, q123) = (lerp(q01, q12, u), lerp(q12, q23, u));
        (q01, q012, lerp(q012, q123, u), q123, q23)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..80 {
        let mid = (lo + hi) / 2.0;
        if at_u(mid).2.0 < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (q01, q012, m, q123, q23) = at_u((lo + hi) / 2.0);
    let d = v - m.1;
    let put = |e: &mut Element, name: &str, (dt, x): (f64, f64)| {
        let s = format!("{},{}", num(dt.round()), num(x));
        match e.attrs.iter_mut().find(|(n, _)| n == name) {
            Some(a) => a.1 = s,
            None => e.attrs.push((name.into(), s)),
        }
    };
    put(k, "previous", (q012.0 - t, q012.1 + d));
    put(k, "next", (q123.0 - t, q123.1 + d));
    if let Node::Element(a) = &mut p.children[ia] {
        put(a, "next", (q01.0 - ta, q01.1));
    }
    if let Node::Element(b) = &mut p.children[ib] {
        put(b, "previous", (q23.0 - tb, q23.1));
    }
}

/// Property `id`, in any container.
fn property_mut<'a>(e: &'a mut Element, id: &str) -> Option<&'a mut Element> {
    if e.name == "Property" && e.attr("id") == Some(id) {
        return Some(e);
    }
    e.children.iter_mut().find_map(|c| match c {
        Node::Element(x) => property_mut(x, id),
        _ => None,
    })
}

/// Adds `delta` to every keyframe's value (and its handles') of property `p`.
fn shift_keys(p: &mut Element, delta: f64) {
    shift(p, delta, false);
}

/// [`shift_keys`] but for the keyframe at the span's start.
fn shift_keys_after_first(p: &mut Element, delta: f64) {
    shift(p, delta, true);
}

fn shift(p: &mut Element, delta: f64, after_first: bool) {
    for c in p.children.iter_mut() {
        let Node::Element(k) = c else { continue };
        let time = k.attr("timevalue").and_then(|t| t.parse::<f64>().ok());
        if after_first && time.unwrap_or(0.0) <= 0.0 {
            continue;
        }
        for (name, v) in k.attrs.iter_mut() {
            if matches!(name.as_str(), "anchor" | "next" | "previous")
                && let Some((t, x)) = v.split_once(',')
                && let Ok(x) = x.parse::<f64>()
            {
                *v = format!("{t},{}", num(x + delta));
            }
        }
    }
}

/// Orient to path: `Rotation_Z` keyed on every frame with the path's turn from frame 0 added to its
/// frame-0 value (`ignoreTimeMap="1"`), as legacy 5.5 bakes it.
pub(crate) fn bake_orient(xml: &mut Element) {
    let Some(m) = ide_tween::motion::parse(xml) else {
        return;
    };
    let base = m
        .properties
        .iter()
        .find(|p| p.id == "Rotation_Z")
        .and_then(|p| p.keyframes.first())
        .map_or(0.0, |k| k.value);
    let angles = m.orient_angles();
    let Some(p) = property_mut(xml, "Rotation_Z") else {
        return;
    };
    set_attr(p, "ignoreTimeMap", "1");
    p.children = angles
        .iter()
        .enumerate()
        .map(|(k, a)| {
            Node::Element(
                ide_xfl::xml::parse(keyframe(k as f64, base + a).as_bytes()).expect("keyframe"),
            )
        })
        .collect();
    one_line(p);
}

pub(crate) fn set_attr(e: &mut Element, name: &str, v: &str) {
    match e.attrs.iter_mut().find(|(k, _)| k == name) {
        Some((_, old)) => *old = v.into(),
        None => e.attrs.push((name.into(), v.into())),
    }
}

/// Whether motion tween `f` is a 3D one (`frame.is3DMotionObject`): its motion has
/// `Motion_Z` (what `convertMotionObjectTo3D` adds).
pub fn is_3d(f: &ide_model::Frame) -> bool {
    fn find(e: &Element) -> bool {
        (e.name == "Property" && e.attr("id") == Some("Motion_Z"))
            || e.children
                .iter()
                .any(|c| matches!(c, Node::Element(x) if find(x)))
    }
    f.motion_object.as_ref().is_some_and(find)
}

/// JSFL `frame.setMotionObjectDuration(frames, stretch)`: motion tween `fp` made `frames` long, as
/// legacy 5.5 does it (dur*.fla): the motion's `duration` follows; stretched, every key's time is
/// scaled to the new length (29000 → 39000 for 30 → 40 frames); otherwise keys stay where they are
/// and those past the new end are dropped.
/// Later frames on the layer move with the span's end (a keyframe at 30 after a 29-frame span went
/// to 25 when it became 24).
pub fn set_duration(
    doc: &Document,
    fp: &FramePath,
    frames: u32,
    stretch: bool,
) -> Result<Command, Error> {
    let n = frames.max(1);
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let list = l.frames.as_mut().ok_or(Error::NoElement)?;
    let old = list
        .iter()
        .nth(fp.keyframe)
        .ok_or(Error::NoElement)?
        .duration();
    let start = list
        .iter()
        .nth(fp.keyframe)
        .and_then(|f| f.index)
        .unwrap_or(0);
    for (k, f) in list.iter_mut().enumerate() {
        if k == fp.keyframe {
            retime_span(f, old, n, stretch, false)?;
        } else if f.index.unwrap_or(0) > start {
            let i = f.index.unwrap_or(0);
            f.index = Some((i + n).saturating_sub(old).max(start + n));
        }
    }
    Ok(command(&fp.timeline, ls))
}

/// The `<AnimationCore>` of motion tween frame `f`.
fn core_mut(f: &mut ide_model::Frame) -> Result<&mut Element, Error> {
    let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
    if xml.name == "AnimationCore" {
        return Ok(xml);
    }
    xml.children
        .iter_mut()
        .find_map(|c| match c {
            Node::Element(e) if e.name == "AnimationCore" => Some(e),
            _ => None,
        })
        .ok_or(Error::Unsupported)
}

/// Motion tween frame `f`, `old` frames long, made `n` long: its motion's `duration`, its
/// keys scaled (`stretch`; rounded to whole frames with `round`) or kept (those past the
/// end dropped).
fn retime_span(
    f: &mut ide_model::Frame,
    old: u32,
    n: u32,
    stretch: bool,
    round: bool,
) -> Result<(), Error> {
    let core = core_mut(f)?;
    set_attr(core, "duration", &num(f64::from(n) * 1000.0));
    let last = f64::from(n - 1) * 1000.0;
    let scale = if old > 1 {
        f64::from(n - 1) / f64::from(old - 1)
    } else {
        1.0
    };
    retime(core, stretch, scale, last);
    if stretch && round {
        round_keys(core);
    }
    if ide_tween::motion::parse(core).is_some_and(|m| m.orient_to_path) {
        bake_orient(core);
    }
    one_line(core);
    f.duration = (n > 1).then_some(n);
    Ok(())
}

/// Every key's time rounded to a whole frame (1000 ms).
fn round_keys(e: &mut Element) {
    for c in e.children.iter_mut() {
        let Node::Element(x) = c else { continue };
        if x.name == "Keyframe" {
            for (name, v) in x.attrs.iter_mut() {
                if name == "timevalue"
                    && let Ok(t) = v.parse::<f64>()
                {
                    *v = num((t / 1000.0).round() * 1000.0);
                }
            }
        } else {
            round_keys(x);
        }
    }
}

/// The keyframe at item `i` of `list`.
fn typed_mut(
    list: &mut ide_model::List<ide_model::Frame>,
    i: usize,
) -> Option<&mut ide_model::Frame> {
    match list.items.get_mut(i) {
        Some(Item::Typed(f)) => Some(f),
        _ => None,
    }
}

/// Whether keyframe `f` holds nothing a span edge may run over: no elements, script, label
/// or sound (legacy 5.5 ran one over empty keyframes; the others weren't tried, so they
/// count as holding something).
fn empty_key(f: &ide_model::Frame) -> bool {
    f.elements
        .as_ref()
        .is_none_or(|e| e.iter().next().is_none())
        && f.actionscript.is_none()
        && f.name.is_none()
        && f.sound_name.is_none()
        && f.motion_object.is_none()
}

/// How far the edges of motion tween span `fp` can be dragged: the earliest start and the latest
/// end (`None`: no limit). An edge runs over the keyframe next to it on that side only: all of it
/// when it is empty, all but its farthest frame otherwise (a motion tween there not at all); with
/// none, to frame 1 or without end.
pub fn span_edge_limits(doc: &Document, fp: &FramePath) -> Option<(u32, Option<u32>)> {
    let l = doc
        .timeline(&fp.timeline)?
        .layers
        .as_ref()?
        .iter()
        .nth(fp.layer)?;
    let frames: Vec<&ide_model::Frame> = l.frames.as_ref()?.iter().collect();
    let f = frames.get(fp.keyframe)?;
    let (s, e) = (
        f.index.unwrap_or(0),
        f.index.unwrap_or(0) + f.duration() - 1,
    );
    let first = match fp.keyframe.checked_sub(1).and_then(|k| frames.get(k)) {
        None => 0,
        Some(p) if p.motion_object.is_some() => s,
        Some(p) => p.index.unwrap_or(0) + u32::from(!empty_key(p)),
    };
    let last = frames.get(fp.keyframe + 1).map(|n| {
        let ne = n.index.unwrap_or(0) + n.duration() - 1;
        if n.motion_object.is_some() {
            e
        } else {
            ne - u32::from(!empty_key(n))
        }
    });
    Some((first, last))
}

/// Dragging an edge of motion tween span `fp` in the Timeline: the span runs `start..=end` (one
/// edge moved, the other where it was), kept within [`span_edge_limits`]. The keys are scaled to
/// the new length and rounded to whole frames (frame 12 of 24 → 15 of 30, → 9 of 18; the start
/// moved 1 → 5: → 10 of 20), or with `keep` (Shift) stay at their times from the span's start,
/// those past its end dropped.
///
/// The keyframe beside the moved edge gives up the frames the span takes (an empty one
/// going when it has none left), or an empty one takes those it lets go. Otherwise frames
/// let go at the start become a blank keyframe, and at the end the layer's later frames
/// move back with it.
pub fn drag_span(
    doc: &Document,
    fp: &FramePath,
    start: u32,
    end: u32,
    keep: bool,
) -> Result<Command, Error> {
    let (first, last) = span_edge_limits(doc, fp).ok_or(Error::NoElement)?;
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let list = l.frames.as_mut().ok_or(Error::NoElement)?;
    let f = list.iter().nth(fp.keyframe).ok_or(Error::NoElement)?;
    let (s, old) = (f.index.unwrap_or(0), f.duration());
    let e = s + old - 1;
    let dur = |d: u32| (d > 1).then_some(d);
    // The item positions of the keyframes before and after the span.
    let typed: Vec<usize> = list
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| matches!(it, Item::Typed(_)))
        .map(|(i, _)| i)
        .collect();
    let at = *typed.get(fp.keyframe).ok_or(Error::NoElement)?;
    let prev = fp
        .keyframe
        .checked_sub(1)
        .and_then(|k| typed.get(k).copied());
    let next = typed.get(fp.keyframe + 1).copied();
    if start != s {
        if end != e || start > e {
            return Err(Error::Unsupported);
        }
        let start = start.max(first);
        if start == s {
            return Err(Error::Unsupported);
        }
        let f = typed_mut(list, at).ok_or(Error::NoElement)?;
        retime_span(f, old, e - start + 1, !keep, true)?;
        f.index = Some(start);
        match prev {
            Some(p) if start < s => {
                let pf = typed_mut(list, p).ok_or(Error::NoElement)?;
                let ps = pf.index.unwrap_or(0);
                if start <= ps {
                    list.items.remove(p);
                } else {
                    pf.duration = dur(start - ps);
                }
            }
            Some(p) if typed_mut(list, p).is_some_and(|pf| empty_key(pf)) => {
                let pf = typed_mut(list, p).ok_or(Error::NoElement)?;
                pf.duration = dur(pf.duration() + (start - s));
            }
            _ if start > s => {
                let mut blank = crate::frames::keyframe(s, crate::frames::empty());
                blank.duration = dur(start - s);
                list.items.insert(at, Item::Typed(blank));
            }
            _ => {}
        }
        return Ok(command(&fp.timeline, ls));
    }
    let end = last.map_or(end, |m| end.min(m)).max(s);
    if end == e {
        return Err(Error::Unsupported);
    }
    let next_empty = next.is_some_and(|n| typed_mut(list, n).is_some_and(|nf| empty_key(nf)));
    match next {
        // Nothing after it, or a keyframe holding something when it gets shorter: the
        // layer's later frames move with its end.
        None => return set_duration_rounded(doc, fp, end - s + 1, !keep),
        Some(_) if end < e && !next_empty => {
            return set_duration_rounded(doc, fp, end - s + 1, !keep);
        }
        Some(n) => {
            let nf = typed_mut(list, n).ok_or(Error::NoElement)?;
            let ne = nf.index.unwrap_or(0) + nf.duration() - 1;
            if end >= ne {
                list.items.remove(n);
            } else {
                nf.index = Some(end + 1);
                nf.duration = dur(ne - end);
            }
        }
    }
    let f = typed_mut(list, at).ok_or(Error::NoElement)?;
    retime_span(f, old, end - s + 1, !keep, true)?;
    Ok(command(&fp.timeline, ls))
}

/// [`set_duration`] with the keys rounded to whole frames, as a drag of the span's end.
fn set_duration_rounded(
    doc: &Document,
    fp: &FramePath,
    frames: u32,
    stretch: bool,
) -> Result<Command, Error> {
    let n = frames.max(1);
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let list = l.frames.as_mut().ok_or(Error::NoElement)?;
    let f = list.iter().nth(fp.keyframe).ok_or(Error::NoElement)?;
    let (start, old) = (f.index.unwrap_or(0), f.duration());
    for (k, f) in list.iter_mut().enumerate() {
        if k == fp.keyframe {
            retime_span(f, old, n, stretch, true)?;
        } else if f.index.unwrap_or(0) > start {
            let i = f.index.unwrap_or(0);
            f.index = Some((i + n).saturating_sub(old).max(start + n));
        }
    }
    Ok(command(&fp.timeline, ls))
}

/// Dragging a property keyframe of motion tween span `fp` in the Timeline from `from` to `to`
/// frames into the span: every property's key at `from` goes to `to`, replacing a key there (frame
/// 12 onto 20's: 20 takes 12's values); dropped on the span's first frame it goes, the keys there
/// staying.
pub fn move_key(doc: &Document, fp: &FramePath, from: u32, to: u32) -> Result<Command, Error> {
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let list = l.frames.as_mut().ok_or(Error::NoElement)?;
    let f = list.iter_mut().nth(fp.keyframe).ok_or(Error::NoElement)?;
    if from == 0 || from == to || to >= f.duration() {
        return Err(Error::Unsupported);
    }
    let core = core_mut(f)?;
    if !move_keys(core, f64::from(from) * 1000.0, f64::from(to) * 1000.0) {
        return Err(Error::NoElement);
    }
    if ide_tween::motion::parse(core).is_some_and(|m| m.orient_to_path) {
        bake_orient(core);
    }
    one_line(core);
    Ok(command(&fp.timeline, ls))
}

/// Moves each property's key at `from` ms to `to` (see [`move_key`]); whether one moved.
fn move_keys(e: &mut Element, from: f64, to: f64) -> bool {
    let time = |n: &Node| match n {
        Node::Element(k) if k.name == "Keyframe" => {
            k.attr("timevalue").and_then(|v| v.parse::<f64>().ok())
        }
        _ => None,
    };
    let near = |t: Option<f64>, v: f64| t.is_some_and(|t| (t - v).abs() < 0.5);
    let mut moved = false;
    if e.children.iter().any(|c| near(time(c), from)) {
        let i = e
            .children
            .iter()
            .position(|c| near(time(c), from))
            .unwrap_or(0);
        let mut key = e.children.remove(i);
        moved = true;
        if to > 0.5 {
            e.children.retain(|c| !near(time(c), to));
            if let Node::Element(k) = &mut key {
                set_attr(k, "timevalue", &num(to));
            }
            let at = e
                .children
                .iter()
                .position(|c| time(c).is_some_and(|t| t > to))
                .or_else(|| {
                    e.children
                        .iter()
                        .rposition(|c| time(c).is_some())
                        .map(|p| p + 1)
                })
                .unwrap_or(e.children.len());
            e.children.insert(at, key);
        }
    }
    for c in e.children.iter_mut() {
        if let Node::Element(x) = c
            && x.name != "Keyframe"
        {
            moved |= move_keys(x, from, to);
        }
    }
    moved
}

/// Scales every key's time (and its handles' time offsets) by `scale` (`stretch`), or
/// drops keys after `last` ms.
fn retime(e: &mut Element, stretch: bool, scale: f64, last: f64) {
    let time = |k: &Element| {
        k.attr("timevalue")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    if !stretch {
        e.children.retain(|c| match c {
            Node::Element(k) if k.name == "Keyframe" => time(k) <= last + 1e-6,
            _ => true,
        });
    }
    for c in e.children.iter_mut() {
        let Node::Element(x) = c else { continue };
        if x.name == "Keyframe" {
            if stretch {
                for (name, v) in x.attrs.iter_mut() {
                    if name == "timevalue" {
                        if let Ok(t) = v.parse::<f64>() {
                            *v = num(t * scale);
                        }
                    } else if matches!(name.as_str(), "next" | "previous")
                        && let Some((t, rest)) = v.split_once(',')
                        && let Ok(t) = t.parse::<f64>()
                    {
                        *v = format!("{},{rest}", num(t * scale));
                    }
                }
            }
        } else {
            retime(x, stretch, scale, last);
        }
    }
}

/// JSFL `frame.setMotionObjectXML(xml, endAtCurrentLocation)`: the motion (an `<AnimationCore>`, as
/// `getMotionObjectXML` gives it) put on the motion tween of `layer` at `frame`, as legacy 5.5 does
/// it (setxml*.fla): the span takes the motion's length and the instance keeps its place, or with
/// `end_here` is moved so that the motion ends where it is.
pub fn set_xml(
    doc: &Document,
    tl: &TimelineRef,
    layer: usize,
    frame: u32,
    core: &Element,
    end_here: bool,
) -> Result<Command, Error> {
    let mut wrapped = Element::new("motionObjectXML");
    wrapped.children.push(Node::Element(core.clone()));
    one_line(&mut wrapped);
    let c = paste(doc, tl, layer, frame, &wrapped)?;
    if !end_here {
        return Ok(c);
    }
    let m = ide_tween::motion::parse(core).ok_or(Error::Unsupported)?;
    let mut d = doc.clone();
    crate::apply(&mut d, &c)?;
    let (fp, _) = span_at(&d, tl, layer, frame).ok_or(Error::NoElement)?;
    let (dx, dy) = m.offset((m.duration.round() - 1.0).max(0.0));
    let mv = edit_frame(&d, &fp, |f| {
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            if let PageElement::SymbolInstance(i) = e {
                let mut mx = i
                    .matrix
                    .as_ref()
                    .and_then(|w| w.get())
                    .cloned()
                    .unwrap_or_default();
                let [.., tx, ty] = mx.values();
                // To the twip, as positions are kept.
                let tw = |v: f64| Some((v * 20.0).round() / 20.0).filter(|v| *v != 0.0);
                (mx.tx, mx.ty) = (tw(tx - dx), tw(ty - dy));
                i.matrix = Some(ide_model::node::Wrapped::new("matrix", mx));
            }
        }
        Ok(())
    })?;
    Ok(Command::Batch(vec![c, mv]))
}

/// The properties `convertMotionObjectTo3D` adds before `Rotation_Z`.
const PROPS_3D: [&str; 3] = ["Motion_Z", "Rotation_X", "Rotation_Y"];

/// JSFL `frame.convertMotionObjectTo3D()`, as legacy 5.5 saves it: `Motion_Z` (keyed 0 wherever
/// `Motion_X` is), `Rotation_X` and `Rotation_Y` (0 at the start) before `Rotation_Z`; the
/// instance's `<matrix>` becomes `matrix3D` (16 numbers, translation in twips), and its
/// transformation point and `centerPoint3DX/Y` its transformation point on the stage.
pub fn to_3d(doc: &Document, fp: &FramePath) -> Result<Command, Error> {
    edit_frame(doc, fp, |f| {
        if is_3d(f) {
            return Ok(());
        }
        let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
        let times: Vec<f64> = property_mut(xml, "Motion_X")
            .map(|p| {
                p.children_named("Keyframe")
                    .filter_map(|k| k.attr("timevalue")?.parse::<f64>().ok())
                    .map(|t| t / 1000.0)
                    .collect()
            })
            .unwrap_or_else(|| vec![0.0]);
        let z: Vec<(f64, f64)> = times.iter().map(|&t| (t, 0.0)).collect();
        let add = format!(
            "<x>{}{}{}</x>",
            property("Motion_Z", &z),
            property("Rotation_X", &[(0.0, 0.0)]),
            property("Rotation_Y", &[(0.0, 0.0)])
        );
        let new = ide_xfl::xml::parse(add.as_bytes()).map_err(|_| Error::Unsupported)?;
        fn container(e: &mut Element) -> Option<&mut Element> {
            if e.name == "PropertyContainer" && e.attr("id") == Some("Basic_Motion") {
                return Some(e);
            }
            e.children.iter_mut().find_map(|c| match c {
                Node::Element(x) => container(x),
                _ => None,
            })
        }
        let basic = container(xml).ok_or(Error::Unsupported)?;
        let at = basic
            .children
            .iter()
            .position(|c| matches!(c, Node::Element(p) if p.attr("id") == Some("Rotation_Z")))
            .unwrap_or(basic.children.len());
        for (k, c) in new.children.into_iter().enumerate() {
            basic.children.insert(at + k, c);
        }
        one_line(xml);
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            let PageElement::SymbolInstance(i) = e else {
                continue;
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
            let (sx, sy) = (a * px + c * py + tx, b * px + d * py + ty);
            i.matrix_3d = Some(
                [
                    a,
                    b,
                    0.0,
                    0.0,
                    c,
                    d,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                    0.0,
                    tx * 20.0,
                    ty * 20.0,
                    0.0,
                    1.0,
                ]
                .map(num)
                .join(" "),
            );
            i.matrix = None;
            i.center_point_3d_x = Some(sx);
            i.center_point_3d_y = Some(sy);
            let mut p = ide_model::geom::Point::default();
            (p.x, p.y) = ((sx != 0.0).then_some(sx), (sy != 0.0).then_some(sy));
            i.transformation_point = Some(ide_model::node::Wrapped::new("transformationPoint", p));
        }
        Ok(())
    })
}

/// JSFL `frame.convertMotionObjectTo2D()`, as legacy 5.5 saves it (to2d.fla): the 3D properties
/// removed (the motion as it was before), the instance's `<matrix>` back from `matrix3D` and its
/// transformation point back in its own coordinates; `centerPoint3DX/Y` stay.
pub fn to_2d(doc: &Document, fp: &FramePath) -> Result<Command, Error> {
    edit_frame(doc, fp, |f| {
        if !is_3d(f) {
            return Ok(());
        }
        fn strip(e: &mut Element) {
            e.children.retain(|c| {
                !matches!(c, Node::Element(p) if p.name == "Property"
                    && p.attr("id").is_some_and(|id| PROPS_3D.contains(&id)))
            });
            for c in e.children.iter_mut() {
                if let Node::Element(x) = c {
                    strip(x);
                }
            }
        }
        if let Some(xml) = f.motion_object.as_mut() {
            strip(xml);
            one_line(xml);
        }
        for e in f.elements.iter_mut().flat_map(|l| l.iter_mut()) {
            let PageElement::SymbolInstance(i) = e else {
                continue;
            };
            let Some(m3) = i.matrix_3d.take() else {
                continue;
            };
            let v: Vec<f64> = m3
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            if v.len() != 16 {
                continue;
            }
            let (a, b, c, d, tx, ty) = (v[0], v[1], v[4], v[5], v[12] / 20.0, v[13] / 20.0);
            let mut mx = ide_model::geom::Matrix::default();
            (mx.a, mx.b, mx.c, mx.d, mx.tx, mx.ty) = (
                (a != 1.0).then_some(a),
                (b != 0.0).then_some(b),
                (c != 0.0).then_some(c),
                (d != 1.0).then_some(d),
                (tx != 0.0).then_some(tx),
                (ty != 0.0).then_some(ty),
            );
            i.matrix = Some(ide_model::node::Wrapped::new("matrix", mx));
            // The stage point back in the instance's own coordinates.
            if let Some(p) = i.transformation_point.as_mut().and_then(|w| w.get_mut()) {
                let (sx, sy) = (p.x.unwrap_or(0.0) - tx, p.y.unwrap_or(0.0) - ty);
                let det = a * d - b * c;
                if det.abs() > 1e-12 {
                    let (lx, ly) = ((d * sx - c * sy) / det, (a * sy - b * sx) / det);
                    let r = |v: f64| if v.abs() < 1e-9 { None } else { Some(v) };
                    (p.x, p.y) = (r(lx), r(ly));
                }
            }
        }
        Ok(())
    })
}

/// Whether motion tween `fp` is oriented to its path (Properties ▸ Orient to path, JSFL
/// `motionTweenOrientToPath`).
pub fn orient(doc: &Document, fp: &FramePath) -> bool {
    crate::frame_ref_pub(doc, fp)
        .and_then(ide_tween::xfl::motion_object)
        .is_some_and(|m| m.orient_to_path)
}

/// Orients motion tween `fp` to its path or stops: on, `Rotation_Z` is baked a key per
/// frame (see `bake_orient`); off, it keeps only its frame-0 key (`ignoreTimeMap="0"`).
pub fn set_orient(doc: &Document, fp: &FramePath, on: bool) -> Result<Command, Error> {
    edit_core(doc, fp, |core| {
        fn settings(e: &mut Element) -> Option<&mut Element> {
            if e.name == "Settings" {
                return Some(e);
            }
            e.children.iter_mut().find_map(|c| match c {
                Node::Element(x) => settings(x),
                _ => None,
            })
        }
        if let Some(st) = settings(core) {
            set_attr(st, "orientToPath", if on { "1" } else { "0" });
        }
        if on {
            bake_orient(core);
        } else if let Some(p) = property_mut(core, "Rotation_Z") {
            set_attr(p, "ignoreTimeMap", "0");
            let mut first = true;
            p.children.retain(|c| match c {
                Node::Element(_) if first => {
                    first = false;
                    true
                }
                Node::Element(_) => false,
                _ => true,
            });
            one_line(p);
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_legacy() {
        assert_eq!(num(29.99993), "29.9999");
        assert_eq!(num(115.46905), "115.469");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(num(100.0), "100");
        assert_eq!(num(-59.0), "-59");
        assert_eq!(num(29000.0), "29000");
        assert_eq!(num(0.500664), "0.500664");
        // mt_base_rot's instance matrix: legacy 5.5 wrote 40.8934, 21.0519, 139.197, 114.565 from
        // its own unrounded record of the rotation and scale (the saved 16.16 matrix gives these).
        let (kx, ky, sx, sy) = parts([
            1.29774475097656,
            0.499130249023438,
            -0.748367309570312,
            0.864990234375,
            0.0,
            0.0,
        ]);
        assert_eq!(
            (num(kx), num(ky), num(sx), num(sy)),
            (
                "40.8655".into(),
                "21.0374".into(),
                "139.042".into(),
                "114.379".into()
            )
        );
    }
}

/// What an edit inside a motion tween did to the instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// Moved: the new matrix.
    Move([f64; 6]),
    /// Moved at the span's first frame: its start alone, what comes later staying where it is on
    /// the stage (legacy 5.5).
    Start([f64; 6]),
    /// Turned by degrees (Rotation_Z keys), giving the new matrix.
    Rotate(f64, [f64; 6]),
    /// Scaled or skewed: the new matrix.
    Transform([f64; 6]),
    /// A property of the Transform panel (not the rotation) set to a value, the matrix then.
    Prop(crate::transform::Prop, f64, [f64; 6]),
}

/// The tweened instance's matrix at `offset` frames into span `fp`.
pub fn matrix_at(doc: &Document, fp: &FramePath, offset: u32) -> Option<[f64; 6]> {
    let f = crate::frame_ref_pub(doc, fp)?;
    if offset == 0 {
        return f
            .elements
            .iter()
            .flat_map(|l| l.iter())
            .next()
            .and_then(crate::element_matrix);
    }
    let e = ide_tween::xfl::motion_target(f, offset)?;
    // A 3D tween's target has no flat matrix.
    if matches!(&e, PageElement::SymbolInstance(i) if i.matrix.is_none()) {
        return None;
    }
    crate::element_matrix(&e)
}

/// Keys the instance of span `fp` at `offset` after `change` (Motion_X/Y for a move, the rotation
/// for a turn, scales and skews for the rest), as legacy 5.5 keys an edit in a tween (mt_move,
/// mt_rotate, mt_scale, mt_skew). At the span's first frame the instance itself changes too.
pub fn edit(doc: &Document, fp: &FramePath, offset: u32, change: Change) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let inst = match f.elements.iter().flat_map(|l| l.iter()).collect::<Vec<_>>()[..] {
        [e] if can_be_target(e) => e.clone(),
        _ => return Err(Error::Unsupported),
    };
    let base = crate::element_matrix(&inst).ok_or(Error::Unsupported)?;
    let tp = pivot_of(&inst);
    let t = f64::from(offset);
    let new = match change {
        Change::Move(n)
        | Change::Start(n)
        | Change::Rotate(_, n)
        | Change::Transform(n)
        | Change::Prop(_, _, n) => n,
    };
    let mut keys: Vec<(&str, f64)> = Vec::new();
    // Where the transformation point, which the path follows, is at the start and now.
    let at = |m: [f64; 6]| {
        (
            m[0] * tp.0 + m[2] * tp.1 + m[4],
            m[1] * tp.0 + m[3] * tp.1 + m[5],
        )
    };
    let (p0, p1) = (at(base), at(new));
    let was = at(matrix_at(doc, fp, offset).unwrap_or(base));
    let moved = (p1.0 - was.0).abs() > 1e-6 || (p1.1 - was.1).abs() > 1e-6;
    // A change that moves it (a scale from a side) keys the path too.
    if offset > 0 && (moved || matches!(change, Change::Move(_))) {
        keys.push(("Motion_X", p1.0 - p0.0));
        keys.push(("Motion_Y", p1.1 - p0.1));
    }
    match change {
        // At the first frame the whole tween moves with its instance, or its start does.
        Change::Move(_) | Change::Start(_) => {}
        Change::Rotate(deg, _) => {
            let r = m.value("Rotation_Z", t).unwrap_or(0.0);
            keys.push(("Rotation_Z", r + deg));
        }
        Change::Prop(prop, v, _) => {
            use crate::transform::Prop;
            let r = m.value("Rotation_Z", t).unwrap_or(0.0);
            keys.push(match prop {
                Prop::ScaleX => ("Scale_X", v * 100.0),
                Prop::ScaleY => ("Scale_Y", v * 100.0),
                Prop::SkewX => ("Skew_X", v - r),
                Prop::SkewY => ("Skew_Y", v - r),
                Prop::Rotation => return Err(Error::Unsupported),
            });
        }
        Change::Transform(n) => {
            let r = m.value("Rotation_Z", t).unwrap_or(0.0);
            let (kx, ky, sx, sy) = parts(n);
            let (okx, oky, osx, osy) = parts(matrix_at(doc, fp, offset).unwrap_or(base));
            let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
            if !near(kx, okx) {
                keys.push(("Skew_X", kx - r));
            }
            if !near(ky, oky) {
                keys.push(("Skew_Y", ky - r));
            }
            if !near(sx, osx) {
                keys.push(("Scale_X", sx));
            }
            if !near(sy, osy) {
                keys.push(("Scale_Y", sy));
            }
        }
    }
    let mut cmds = Vec::new();
    if !keys.is_empty() {
        cmds.push(key(doc, fp, offset, &keys)?);
    }
    if offset == 0 && moved && !matches!(change, Change::Move(_)) {
        let mut d = doc.clone();
        for c in &cmds {
            crate::apply(&mut d, c)?;
        }
        cmds.push(edit_frame(&d, fp, |f| {
            let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
            for (id, by) in [("Motion_X", p0.0 - p1.0), ("Motion_Y", p0.1 - p1.1)] {
                if let Some(p) = property_mut(xml, id) {
                    shift_keys_after_first(p, by);
                }
            }
            if ide_tween::motion::parse(xml).is_some_and(|m| m.orient_to_path) {
                bake_orient(xml);
            }
            Ok(())
        })?);
    }
    if offset == 0 {
        // The instance at the span's start is the tween's start.
        let mut i = inst;
        let slot = match &mut i {
            PageElement::SymbolInstance(i) => &mut i.matrix,
            PageElement::Text(t) => &mut t.matrix,
            _ => return Err(Error::Unsupported),
        };
        let mut mx = slot
            .as_ref()
            .and_then(|w| w.get())
            .cloned()
            .unwrap_or_default();
        let [a, b, c, d, tx, ty] = new;
        (mx.a, mx.b, mx.c, mx.d, mx.tx, mx.ty) = (
            (a != 1.0).then_some(a),
            (b != 0.0).then_some(b),
            (c != 0.0).then_some(c),
            (d != 1.0).then_some(d),
            (tx != 0.0).then_some(tx),
            (ty != 0.0).then_some(ty),
        );
        *slot = Some(ide_model::node::Wrapped::new("matrix", mx));
        let path = crate::ElementPath {
            timeline: fp.timeline.clone(),
            layer: fp.layer,
            keyframe: fp.keyframe,
            element: vec![0],
        };
        // Applied after the keys (which replace the layer list).
        cmds.push(Command::Replace {
            path,
            element: Box::new(i),
        });
    }
    Ok(Command::Batch(cmds))
}

/// Keys the colour effect `e` at `offset` into span `fp`, as legacy 5.5 keys `setInstanceAlpha` and
/// the like in a tween (mt_alpha, mt_bright, mt_tint): an effect of another kind goes with its
/// keys, and the instance has the colour of the tween's first frame. No effect takes the tween's
/// away; an advanced one is the whole tween's, as long as no other is keyed.
pub fn key_color(
    doc: &Document,
    fp: &FramePath,
    offset: u32,
    e: &crate::color_effect::Effect,
) -> Result<Command, Error> {
    use crate::color_effect::Effect;
    use crate::motion_edit::{ColorKind, color_kind, set_color_kind};
    let path = crate::ElementPath {
        timeline: fp.timeline.clone(),
        layer: fp.layer,
        keyframe: fp.keyframe,
        element: vec![0],
    };
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    f.motion_object.as_ref().ok_or(Error::Unsupported)?;
    let had = color_kind(doc, fp);
    let kind = match e {
        Effect::Alpha(_) => ColorKind::Alpha,
        Effect::Brightness(_) => ColorKind::Brightness,
        Effect::Tint(..) => ColorKind::Tint,
        Effect::None => return set_color_kind(doc, fp, None),
        Effect::Advanced { .. } if had.is_none() => {
            return crate::color_effect::set(doc, &[path], e);
        }
        Effect::Advanced { .. } => return Err(Error::Unsupported),
    };
    let mut cmds = Vec::new();
    let mut d = doc.clone();
    let mut run = |d: &mut Document, c: Command| -> Result<(), Error> {
        crate::apply(d, &c)?;
        cmds.push(c);
        Ok(())
    };
    if had.is_some_and(|k| k != kind) {
        let c = set_color_kind(&d, fp, None)?;
        run(&mut d, c)?;
    }
    let keys = |e: &Effect| match e {
        Effect::Alpha(p) => vec![("Alpha_Amount", *p)],
        // Saved as legacy 5.5 rounds brightness (−60 keys −59).
        Effect::Brightness(b) => {
            let saved = Effect::Brightness(*b).color().and_then(|c| c.brightness);
            vec![("Brightness_Amount", (saved.unwrap_or(0.0) * 100.0).round())]
        }
        Effect::Tint(col, amount) => {
            let rgb = u32::from_str_radix(col.trim_start_matches('#'), 16).unwrap_or(0);
            vec![("Tint_Color", f64::from(rgb)), ("Tint_Amount", *amount)]
        }
        _ => Vec::new(),
    };
    let color = |d: &Document| match crate::element(d, &path) {
        Some(PageElement::SymbolInstance(i)) => i.color.as_ref().and_then(|w| w.get()).cloned(),
        _ => None,
    };
    if offset > 0 && had != Some(kind) {
        // From the colour the instance has, if it is of that kind; else from none of it (a tint
        // from red, as legacy 5.5 starts one).
        let base = color(&d);
        let same = match (Effect::of(base.as_ref()), e) {
            (b @ Effect::Alpha(_), Effect::Alpha(_))
            | (b @ Effect::Brightness(_), Effect::Brightness(_))
            | (b @ Effect::Tint(..), Effect::Tint(..)) => Some(b),
            _ => None,
        };
        let start = same.clone().unwrap_or(match e {
            Effect::Alpha(_) => Effect::Alpha(100.0),
            Effect::Brightness(_) => Effect::Brightness(0.0),
            _ => Effect::Tint("#FF0000".into(), 0.0),
        });
        let c = key(&d, fp, 0, &keys(&start))?;
        run(&mut d, c)?;
        if same.is_none() {
            // The effect's empty start: a bare <Color/>, a tint's red.
            let ct = ide_model::geom::ColorTransform {
                tint_color: matches!(e, Effect::Tint(..)).then(|| "#FF0000".into()),
                ..Default::default()
            };
            let c = with_color(&d, &path, ct)?;
            run(&mut d, c)?;
        }
    }
    let c = key(&d, fp, offset, &keys(e))?;
    run(&mut d, c)?;
    if offset == 0 {
        let c = with_color(&d, &path, e.color().unwrap_or_default())?;
        run(&mut d, c)?;
    }
    Ok(Command::Batch(cmds))
}

/// The instance at `path` given the colour transform `ct`.
fn with_color(
    doc: &Document,
    path: &crate::ElementPath,
    ct: ide_model::geom::ColorTransform,
) -> Result<Command, Error> {
    let Some(PageElement::SymbolInstance(i)) = crate::element(doc, path) else {
        return Err(Error::Unsupported);
    };
    let mut i = i.clone();
    i.color = Some(ide_model::node::Wrapped::new("color", ct));
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::SymbolInstance(i)),
    })
}

/// [`span_of`], a frame outside the tween standing for its first: where a script or a tool that
/// names the element edits it.
pub fn tween_of(doc: &Document, path: &crate::ElementPath, frame: u32) -> Option<(FramePath, u32)> {
    span_of(doc, path, frame).or_else(|| {
        let start = crate::frame_ref_pub(doc, &path.frame())?.index.unwrap_or(0);
        span_of(doc, path, start)
    })
}

/// `doc` with the instances and texts tweened at `frame` of `timeline` as they show there: their
/// place and size, colour effect and filters. What scripts read, as legacy 5.5 gives them (it gives
/// the colour of the first frame). `None` when `doc` shows them as it has them.
pub fn posed_doc(doc: &Document, timeline: &TimelineRef, frame: u32) -> Option<Document> {
    let mut out: Option<Document> = None;
    let n = (doc.timeline(timeline)?.layers.as_ref()).map_or(0, |l| l.iter().count());
    for layer in 0..n {
        let Some((fp, off)) = span_at(doc, timeline, layer, frame) else {
            continue;
        };
        let path = crate::ElementPath {
            timeline: timeline.clone(),
            layer,
            keyframe: fp.keyframe,
            element: vec![0],
        };
        let Some(f) = crate::frame_ref_pub(doc, &fp) else {
            continue;
        };
        let color = color_at(f, off);
        let posed = ide_tween::xfl::is_posed(f, off);
        if !posed && color.is_none() {
            continue;
        }
        let e = if posed {
            ide_tween::xfl::motion_target(f, off)
        } else {
            crate::element(doc, &path).cloned()
        };
        let Some(mut e) = e else {
            continue;
        };
        // (A keyed 200% is worked out as 199.99999…)
        if let Some(m) = crate::element_matrix(&e) {
            let m = m.map(|v| (v * 1e9).round() / 1e9);
            match &mut e {
                PageElement::SymbolInstance(i) if i.matrix.is_some() => {
                    crate::set_matrix(&mut i.matrix, m);
                }
                PageElement::Text(t) => crate::set_matrix(&mut t.matrix, m),
                _ => {}
            }
        }
        if let PageElement::SymbolInstance(i) = &mut e
            && let Some(c) = color
        {
            i.color = Some(ide_model::node::Wrapped::new("color", c));
        }
        if let Some(slot) = crate::element_mut_pub(out.get_or_insert_with(|| doc.clone()), &path) {
            *slot = e;
        }
    }
    out
}

/// The colour effect a tween has keyed, `offset` frames in, as an instance would have it.
fn color_at(f: &ide_model::Frame, offset: u32) -> Option<ide_model::geom::ColorTransform> {
    use crate::color_effect::Effect;
    let m = ide_tween::xfl::motion_object(f)?;
    let t = f64::from(offset);
    if let Some(a) = m.value("Alpha_Amount", t) {
        let c = Effect::Alpha(a).color().unwrap_or_default();
        return Some(ide_model::geom::ColorTransform {
            alpha_multiplier: c.alpha_multiplier.or(Some(1.0)),
            ..c
        });
    }
    if let Some(b) = m.value("Brightness_Amount", t) {
        return Some(ide_model::geom::ColorTransform {
            brightness: Some(b.trunc() / 100.0),
            ..Default::default()
        });
    }
    let amount = m.value("Tint_Amount", t)?;
    let p = m.property("Tint_Color")?;
    let c = p.color(m.eased(p, t)).unwrap_or(0) >> 8;
    Effect::Tint(format!("#{c:06X}"), amount).color()
}

/// The matrix of the element at `path` in a motion tween set to `new` at `frame`: keyed there.
/// `None` when it isn't in one.
pub fn matrix_in_span(
    doc: &Document,
    path: &crate::ElementPath,
    frame: u32,
    new: [f64; 6],
) -> Option<Result<Command, Error>> {
    let (fp, off) = tween_of(doc, path, frame)?;
    Some((|| {
        let (a, b) = (
            parts(matrix_at(doc, &fp, off).ok_or(Error::NoElement)?),
            parts(new),
        );
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
        let turn = crate::three_d::wrap(b.1 - a.1);
        let only_turned = near(crate::three_d::wrap(b.0 - a.0), turn)
            && near(a.2, b.2)
            && near(a.3, b.3)
            && !near(turn, 0.0);
        let change = if only_turned {
            Change::Rotate(turn, new)
        } else {
            Change::Transform(new)
        };
        edit(doc, &fp, off, change)
    })())
}

/// The Transform panel's `fields` (and scripts' `element.scaleX` and the like) on elements some of
/// which are in motion tweens at `frame`: those keyed there, the others changed
/// ([`crate::transform::set_about_point`]). `position`: their place is keyed along, as legacy 5.5
/// does for a script's. `None` when none is in a tween.
pub fn set_props_in_spans(
    doc: &Document,
    paths: &[crate::ElementPath],
    frame: u32,
    fields: &[(crate::transform::Prop, f64)],
    about: Option<(f64, f64)>,
    position: bool,
) -> Option<Result<Command, Error>> {
    // (A 3D tween's instance has no flat matrix to key.)
    let flat = |d: &Document, p: &crate::ElementPath| {
        tween_of(d, p, frame).filter(|(fp, off)| {
            matrix_at(d, fp, *off).is_some() && !crate::frame_ref_pub(d, fp).is_some_and(is_3d)
        })
    };
    if !paths.iter().any(|p| flat(doc, p).is_some()) {
        return None;
    }
    Some((|| {
        use crate::transform::{Prop, set_about_point};
        let mut d = doc.clone();
        let mut cmds = Vec::new();
        for p in paths {
            let one = std::slice::from_ref(p);
            if flat(&d, p).is_none() {
                if let Some(c) = set_about_point(&d, one, fields, about)? {
                    crate::apply(&mut d, &c)?;
                    cmds.push(c);
                }
                continue;
            }
            for &field in fields {
                let (fp, off) = flat(&d, p).ok_or(Error::NoElement)?;
                let mt = matrix_at(&d, &fp, off).ok_or(Error::NoElement)?;
                let mut shown = d.clone();
                if off > 0
                    && let Some(e) = crate::frame_ref_pub(&d, &fp)
                        .and_then(|f| ide_tween::xfl::motion_target(f, off))
                    && let Some(slot) = crate::element_mut_pub(&mut shown, p)
                {
                    *slot = e;
                }
                let Some(Command::Batch(c)) = set_about_point(&shown, one, &[field], about)? else {
                    continue;
                };
                let Some(Command::Transform { by, .. }) = c.first() else {
                    return Err(Error::Unsupported);
                };
                let new = compose(*by, mt);
                let change = match field {
                    (Prop::Rotation, v) => {
                        Change::Rotate(crate::three_d::wrap(v - parts(mt).1), new)
                    }
                    (prop, v) => Change::Prop(prop, v, new),
                };
                let c = edit(&d, &fp, off, change)?;
                crate::apply(&mut d, &c)?;
                cmds.push(c);
                if position && off > 0 {
                    let at = matrix_at(&d, &fp, off).ok_or(Error::NoElement)?;
                    let c = edit(&d, &fp, off, Change::Move(at))?;
                    crate::apply(&mut d, &c)?;
                    cmds.push(c);
                }
            }
        }
        Ok(Command::Batch(cmds))
    })())
}

/// The motion tween span holding the element at `path` at `frame`, and the offset into it
/// (`None`: the element isn't in one there). A frame before the span stands for its first
/// (Edit Multiple Frames edits a tween at its keyframe, wherever the playhead is).
pub fn span_of(doc: &Document, path: &crate::ElementPath, frame: u32) -> Option<(FramePath, u32)> {
    if path.element.len() != 1 {
        return None;
    }
    let start = crate::frame_ref_pub(doc, &path.frame())?.index.unwrap_or(0);
    let (fp, off) = span_at(doc, &path.timeline, path.layer, frame.max(start))?;
    (fp.keyframe == path.keyframe).then_some((fp, off))
}

pub(crate) fn compose(p: [f64; 6], q: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, tx, ty] = p;
    let [qa, qb, qc, qd, qx, qy] = q;
    [
        a * qa + c * qb,
        b * qa + d * qb,
        a * qc + c * qd,
        b * qc + d * qd,
        a * qx + c * qy + tx,
        b * qx + d * qy + ty,
    ]
}

/// The element at `path` as it is at `frame`: a tweened instance in its pose and look there,
/// anything else as stored. Properties shows this one.
pub fn posed(doc: &Document, path: &crate::ElementPath, frame: u32) -> Option<PageElement> {
    let e = crate::element(doc, path)?;
    Some(
        span_of(doc, path, frame)
            .and_then(|(fp, off)| {
                ide_tween::xfl::motion_target(crate::frame_ref_pub(doc, &fp)?, off)
            })
            .unwrap_or_else(|| e.clone()),
    )
}

/// A Modify ▸ Transform operation on several elements at `frame`, some of them in motion tweens:
/// each of those keyed there, the others changed. `None` when none is in one.
pub fn transform_in_spans(
    doc: &Document,
    paths: &[crate::ElementPath],
    frame: u32,
    op: crate::transform::Op,
) -> Option<Result<Command, Error>> {
    if let [p] = paths {
        return transform_in_span(doc, p, frame, op);
    }
    if !paths.iter().any(|p| span_of(doc, p, frame).is_some()) {
        return None;
    }
    Some((|| {
        let mut d = doc.clone();
        for p in paths {
            if span_of(doc, p, frame).is_some()
                && let Some(e) = posed(doc, p, frame)
                && let Some(slot) = crate::element_mut_pub(&mut d, p)
            {
                *slot = e;
            }
        }
        let each = match crate::transform::apply(&d, paths, op)? {
            Some(Command::Batch(c)) => c,
            Some(c) => vec![c],
            None => Vec::new(),
        };
        let rotate = matches!(op, crate::transform::Op::Rotate(_));
        in_turn(doc, each, |d, c| match c {
            Command::Transform { path, by } => transform_by_in_span(d, path, frame, *by, rotate),
            _ => None,
        })
    })())
}

/// `cmds` as one command, each put through `keyed` (what it is in a motion tween, `None`
/// elsewhere) on the document the ones before it leave: a tween's command holds its whole
/// timeline.
pub fn in_turn(
    doc: &Document,
    cmds: Vec<Command>,
    keyed: impl Fn(&Document, &Command) -> Option<Result<Command, Error>>,
) -> Result<Command, Error> {
    let mut d = doc.clone();
    let mut out = Vec::new();
    for c in cmds {
        let c = keyed(&d, &c).unwrap_or(Ok(c))?;
        crate::apply(&mut d, &c)?;
        out.push(c);
    }
    Ok(Command::Batch(out))
}

/// A Modify ▸ Transform operation on the element at `path` at `frame`, when it is in a
/// motion tween there: the tween keyed instead of the instance changed. `None` when it
/// isn't in one.
pub fn transform_in_span(
    doc: &Document,
    path: &crate::ElementPath,
    frame: u32,
    op: crate::transform::Op,
) -> Option<Result<Command, Error>> {
    let (fp, off) = span_of(doc, path, frame)?;
    Some((|| {
        let mt = matrix_at(doc, &fp, off).ok_or(Error::NoElement)?;
        // The operation on the instance as it shows at that frame.
        let mut d = doc.clone();
        if let Some(e) = crate::element_mut_pub(&mut d, path)
            && let PageElement::SymbolInstance(i) = e
        {
            let mut mx = ide_model::geom::Matrix::default();
            let [a, b, c, dd, tx, ty] = mt;
            (mx.a, mx.b, mx.c, mx.d, mx.tx, mx.ty) =
                (Some(a), Some(b), Some(c), Some(dd), Some(tx), Some(ty));
            i.matrix = Some(ide_model::node::Wrapped::new("matrix", mx));
            // The tween's 3D has keys of its own.
            crate::three_d::flatten(i);
        }
        let by = match crate::transform::apply(&d, std::slice::from_ref(path), op)? {
            Some(Command::Batch(c)) => match c.first() {
                Some(Command::Transform { by, .. }) => *by,
                _ => return Err(Error::Unsupported),
            },
            _ => return Ok(Command::Batch(Vec::new())),
        };
        let new = compose(by, mt);
        let change = match op {
            crate::transform::Op::Rotate(deg) => Change::Rotate(deg, new),
            _ => Change::Transform(new),
        };
        edit(doc, &fp, off, change)
    })())
}

/// A move of the element at `path` by (dx, dy) at `frame`, when it is in a motion tween
/// there (the path keyed). `None` when it isn't in one.
pub fn move_in_span(
    doc: &Document,
    path: &crate::ElementPath,
    frame: u32,
    dx: f64,
    dy: f64,
) -> Option<Result<Command, Error>> {
    let (fp, off) = span_of(doc, path, frame)?;
    Some((|| {
        let mut m = matrix_at(doc, &fp, off).ok_or(Error::NoElement)?;
        m[4] += dx;
        m[5] += dy;
        if off == 0 {
            let mut base = crate::frame_ref_pub(doc, &fp)
                .and_then(|f| f.elements.iter().flat_map(|l| l.iter()).next())
                .and_then(crate::element_matrix)
                .ok_or(Error::NoElement)?;
            base[4] += dx;
            base[5] += dy;
            return edit(doc, &fp, 0, Change::Start(base));
        }
        edit(doc, &fp, off, Change::Move(m))
    })())
}

/// Whether the motion tween at span `fp` has a path (its instance moves): what JSFL's
/// Select All then selects along with the instance.
pub fn has_path(doc: &Document, fp: &FramePath) -> bool {
    crate::frame_ref_pub(doc, fp)
        .and_then(|f| Some((ide_tween::xfl::motion_object(f)?, f.duration())))
        .is_some_and(|(m, dur)| {
            (0..dur).any(|k| {
                let (x, y) = m.offset(f64::from(k));
                x.hypot(y) > 1e-6
            })
        })
}

/// The instance at `path` and its tween's motion path, selected together (JSFL's Select All in a
/// tween with a path), moved by `by` or transformed by `op` at `frame`, as legacy 5.5 does it
/// (mt_combo, mt_move_mid, mt_copy_mix): a move moves the whole tween; a turn or scale is about the
/// centre of the instance's and the path's bounds together, the path turned or scaled with it and
/// the instance keyed there. `None` when it isn't in such a tween (or the transform is one this
/// doesn't cover).
pub fn transform_with_path(
    doc: &Document,
    path: &crate::ElementPath,
    frame: u32,
    by: (f64, f64),
    op: Option<crate::transform::Op>,
) -> Option<Result<Command, Error>> {
    use crate::transform::Op;
    let (fp, off) = span_of(doc, path, frame)?;
    if !has_path(doc, &fp) {
        return None;
    }
    let lin = match op {
        None => None,
        Some(Op::Rotate(deg)) => {
            let (s, c) = deg.to_radians().sin_cos();
            Some([c, s, -s, c])
        }
        Some(Op::Scale(sx, sy)) => Some([sx, 0.0, 0.0, sy]),
        Some(_) => return None,
    };
    if lin.is_some() && off == 0 {
        return None;
    }
    Some((|| {
        let f = crate::frame_ref_pub(doc, &fp).ok_or(Error::NoElement)?;
        let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
        let inst = match f.elements.iter().flat_map(|l| l.iter()).collect::<Vec<_>>()[..] {
            [PageElement::SymbolInstance(i)] => i.clone(),
            _ => return Err(Error::Unsupported),
        };
        let base = inst.matrix.as_ref().and_then(|w| w.get()).map_or(
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            ide_model::geom::Matrix::values,
        );
        let tp = inst
            .transformation_point
            .as_ref()
            .and_then(|w| w.get())
            .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
        let p0 = (
            base[0] * tp.0 + base[2] * tp.1 + base[4],
            base[1] * tp.0 + base[3] * tp.1 + base[5],
        );
        let mut cmds = Vec::new();
        let mut d = doc.clone();
        // The new start of the path.
        let p0n = match lin {
            None => (p0.0 + by.0, p0.1 + by.1),
            Some(l) => {
                // The instance keyed as the transform leaves it.
                let mt = matrix_at(doc, &fp, off).ok_or(Error::NoElement)?;
                let change = match op {
                    Some(Op::Rotate(deg)) => Change::Rotate(deg, mt),
                    _ => Change::Transform([
                        l[0] * mt[0] + l[2] * mt[1],
                        l[1] * mt[0] + l[3] * mt[1],
                        l[0] * mt[2] + l[2] * mt[3],
                        l[1] * mt[2] + l[3] * mt[3],
                        mt[4],
                        mt[5],
                    ]),
                };
                let c = edit(&d, &fp, off, change)?;
                crate::apply(&mut d, &c)?;
                cmds.push(c);
                // About the centre of the instance (as it shows there) and the path.
                let shown = ide_tween::xfl::motion_tween(f, off).ok_or(Error::Unsupported)?;
                let b = crate::symbol::element_bounds(
                    doc,
                    &PageElement::SymbolInstance(shown),
                    [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                    0,
                )
                .ok_or(Error::Unsupported)?;
                let (mut x0, mut y0, mut x1, mut y1) = b;
                for k in 0..f.duration() {
                    let (dx, dy) = m.offset(f64::from(k));
                    let q = (p0.0 + dx, p0.1 + dy);
                    (x0, y0, x1, y1) = (x0.min(q.0), y0.min(q.1), x1.max(q.0), y1.max(q.1));
                }
                let c = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let r = (p0.0 - c.0, p0.1 - c.1);
                // The path's points and handles turn or scale with it.
                let c2 = edit_core(&d, &fp, |core| {
                    crate::motion_path::transform_core(core, l);
                    Ok(())
                })?;
                crate::apply(&mut d, &c2)?;
                cmds.push(c2);
                (c.0 + l[0] * r.0 + l[2] * r.1, c.1 + l[1] * r.0 + l[3] * r.1)
            }
        };
        // The tween's start moves with its path.
        let f = crate::frame_ref_pub(&d, &fp).ok_or(Error::NoElement)?;
        let PageElement::SymbolInstance(mut i) = f
            .elements
            .iter()
            .flat_map(|l| l.iter())
            .next()
            .cloned()
            .ok_or(Error::NoElement)?
        else {
            return Err(Error::Unsupported);
        };
        let mut mx = i
            .matrix
            .as_ref()
            .and_then(|w| w.get())
            .cloned()
            .unwrap_or_default();
        let (tx, ty) = (
            mx.tx.unwrap_or(0.0) + p0n.0 - p0.0,
            mx.ty.unwrap_or(0.0) + p0n.1 - p0.1,
        );
        // Whole twips (legacy 5.5's own centre puts mt_combo's a twip off: -51.6, ours -51.65).
        let tw = |v: f64| (v * 20.0).round() / 20.0;
        (mx.tx, mx.ty) = (
            (tw(tx) != 0.0).then_some(tw(tx)),
            (tw(ty) != 0.0).then_some(tw(ty)),
        );
        i.matrix = Some(ide_model::node::Wrapped::new("matrix", mx));
        cmds.push(Command::Replace {
            path: crate::ElementPath {
                timeline: fp.timeline.clone(),
                layer: fp.layer,
                keyframe: fp.keyframe,
                element: vec![0],
            },
            element: Box::new(PageElement::SymbolInstance(i)),
        });
        Ok(Command::Batch(cmds))
    })())
}

/// A transform `by` (parent coordinates) of the element at `path` at `frame`, when it is in
/// a motion tween there (a Free Transform drag): keyed, as a rotation when `rotate`. `None`
/// when it isn't in one.
pub fn transform_by_in_span(
    doc: &Document,
    path: &crate::ElementPath,
    frame: u32,
    by: [f64; 6],
    rotate: bool,
) -> Option<Result<Command, Error>> {
    let (fp, off) = span_of(doc, path, frame)?;
    Some((|| {
        let mt = matrix_at(doc, &fp, off).ok_or(Error::NoElement)?;
        let new = compose(by, mt);
        let change = if rotate {
            Change::Rotate(by[1].atan2(by[0]).to_degrees(), new)
        } else {
            Change::Transform(new)
        };
        edit(doc, &fp, off, change)
    })())
}

/// Removes property `id`'s keyframe at `offset` frames into span `fp` (not the first one).
/// Edits span `fp`'s `<AnimationCore>`.
pub(crate) fn edit_core(
    doc: &Document,
    fp: &FramePath,
    f: impl FnOnce(&mut Element) -> Result<(), Error>,
) -> Result<Command, Error> {
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let fr = l
        .frames
        .as_mut()
        .and_then(|fr| fr.iter_mut().nth(fp.keyframe))
        .ok_or(Error::NoElement)?;
    let xml = fr.motion_object.as_mut().ok_or(Error::Unsupported)?;
    let core = if xml.name == "AnimationCore" {
        xml
    } else {
        xml.children
            .iter_mut()
            .find_map(|c| match c {
                Node::Element(e) if e.name == "AnimationCore" => Some(e),
                _ => None,
            })
            .ok_or(Error::Unsupported)?
    };
    f(core)?;
    one_line(core);
    Ok(command(&fp.timeline, ls))
}

pub(crate) fn each_property(e: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    if e.name == "Property" {
        f(e);
        return;
    }
    for c in e.children.iter_mut() {
        if let Node::Element(x) = c {
            each_property(x, f);
        }
    }
}

fn set_time_map_index(p: &mut Element, i: Option<usize>) {
    p.attrs.retain(|(k, _)| k != "TimeMapIndex");
    if let Some(i) = i {
        p.attrs.insert(0, ("TimeMapIndex".into(), i.to_string()));
    }
}

fn time_maps(core: &Element) -> Vec<ide_tween::ease::TimeMap> {
    core.elements()
        .filter(|e| e.name == "TimeMap")
        .map(ide_tween::ease::TimeMap::parse)
        .collect()
}

fn element(xml: &str) -> Element {
    ide_xfl::xml::parse(xml.as_bytes()).expect("well-formed motion XML")
}

/// Replaces (or with `index` past the end, appends) the core's `index`-th `<TimeMap>`.
fn put_time_map(core: &mut Element, index: usize, map: &ide_tween::ease::TimeMap) {
    let e = element(&map.to_xml());
    let at: Vec<usize> = core
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| matches!(c, Node::Element(x) if x.name == "TimeMap"))
        .map(|(i, _)| i)
        .collect();
    match at.get(index) {
        Some(&i) => core.children[i] = Node::Element(e),
        None => {
            let after = at.last().map_or(0, |&i| i + 1);
            core.children.insert(after, Node::Element(e));
        }
    }
}

/// The ease of motion tween `fp` (Properties ▸ Ease, JSFL `tweenEasing`): its first
/// `<TimeMap>`'s strength.
pub fn easing(doc: &Document, fp: &FramePath) -> Option<f64> {
    let f = crate::frame_ref_pub(doc, fp)?;
    let m = ide_tween::xfl::motion_object(f)?;
    m.time_maps.first().map(|t| t.strength)
}

/// Properties ▸ Ease (JSFL `tweenEasing`) on motion tween `fp`: sets the first `<TimeMap>`'s
/// strength and eases every property by it (as legacy 5.5 does, even at 0, and over any other ease
/// a property had); the frame itself keeps no `acceleration`.
pub fn set_easing(doc: &Document, fp: &FramePath, strength: f64) -> Result<Command, Error> {
    edit_core(doc, fp, |core| {
        let mut first = time_maps(core)
            .into_iter()
            .next()
            .unwrap_or_else(|| ide_tween::ease::TimeMap::new("Quadratic"));
        first.strength = strength.clamp(-100.0, 100.0).round();
        put_time_map(core, 0, &first);
        each_property(core, &mut |p| set_time_map_index(p, Some(0)));
        Ok(())
    })
}

/// The Motion Editor's Eases: adds `map` to motion tween `fp` (after its others).
pub fn add_ease(
    doc: &Document,
    fp: &FramePath,
    map: &ide_tween::ease::TimeMap,
) -> Result<Command, Error> {
    edit_core(doc, fp, |core| {
        let n = time_maps(core).len();
        put_time_map(core, n, map);
        Ok(())
    })
}

/// The Motion Editor's Eases: changes motion tween `fp`'s `index`-th ease.
pub fn set_ease(
    doc: &Document,
    fp: &FramePath,
    index: usize,
    map: &ide_tween::ease::TimeMap,
) -> Result<Command, Error> {
    edit_core(doc, fp, |core| {
        if index >= time_maps(core).len() {
            return Err(Error::NoElement);
        }
        put_time_map(core, index, map);
        Ok(())
    })
}

/// The Motion Editor's Eases: removes motion tween `fp`'s `index`-th ease (not the first,
/// the Properties panel's); properties it eased are no longer eased, later ones renumber.
pub fn remove_ease(doc: &Document, fp: &FramePath, index: usize) -> Result<Command, Error> {
    edit_core(doc, fp, |core| {
        if index == 0 || index >= time_maps(core).len() {
            return Err(Error::Unsupported);
        }
        let mut seen = 0;
        core.children.retain(|c| {
            if let Node::Element(x) = c
                && x.name == "TimeMap"
            {
                seen += 1;
                return seen - 1 != index;
            }
            true
        });
        each_property(core, &mut |p| {
            let i: Option<usize> = p.attr("TimeMapIndex").and_then(|v| v.parse().ok());
            match i {
                Some(i) if i == index => set_time_map_index(p, None),
                Some(i) if i > index => set_time_map_index(p, Some(i - 1)),
                _ => {}
            }
        });
        Ok(())
    })
}

/// The Motion Editor's ease menu for properties `ks` (by place, as two filters of one kind have
/// properties of the same ids) of motion tween `fp`: ease them by
/// its `index`-th ease, or (`None`) not at all.
pub fn ease_properties(
    doc: &Document,
    fp: &FramePath,
    ks: &[usize],
    index: Option<usize>,
) -> Result<Command, Error> {
    edit_core(doc, fp, |core| {
        if index.is_some_and(|i| i >= time_maps(core).len()) {
            return Err(Error::NoElement);
        }
        let mut i = 0;
        each_property(core, &mut |p| {
            if ks.contains(&i) {
                set_time_map_index(p, index);
            }
            i += 1;
        });
        Ok(())
    })
}

pub fn unkey(doc: &Document, fp: &FramePath, offset: u32, id: &str) -> Result<Command, Error> {
    if offset == 0 {
        return Err(Error::Unsupported);
    }
    // The path's X and Y are keyed together, and lose their keyframes together.
    let ids: &[&str] = match id {
        "Motion_X" | "Motion_Y" => &["Motion_X", "Motion_Y"],
        _ => &[id],
    };
    let mut ls = layers(doc, &fp.timeline)?;
    let l = ls.get_mut(fp.layer).ok_or(Error::NoElement)?;
    let f = l
        .frames
        .as_mut()
        .and_then(|fr| fr.iter_mut().nth(fp.keyframe))
        .ok_or(Error::NoElement)?;
    let xml = f.motion_object.as_mut().ok_or(Error::Unsupported)?;
    let tv = num(f64::from(offset) * 1000.0);
    let mut gone = false;
    fn walk(e: &mut Element, id: &str, tv: &str, gone: &mut bool) {
        if e.name == "Property" && e.attr("id") == Some(id) {
            let before = e.children.len();
            e.children.retain(|c| {
                !matches!(c, Node::Element(k) if k.attr("timevalue").and_then(|t| t.parse::<f64>().ok()).map(num).as_deref() == Some(tv))
            });
            if e.children.len() != before {
                *gone = true;
                one_line(e);
            }
            return;
        }
        for c in e.children.iter_mut() {
            if let Node::Element(x) = c {
                walk(x, id, tv, gone);
            }
        }
    }
    for id in ids {
        walk(xml, id, &tv, &mut gone);
    }
    if !gone {
        return Err(Error::NoElement);
    }
    Ok(command(&fp.timeline, ls))
}
