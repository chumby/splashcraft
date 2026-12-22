//! Timelines, layers and frames.

use crate::attrs;
use crate::element::PageElement;
use crate::node::{List, XmlNode, opt_list};
use crate::xmlmap::{R, W};
use ide_xfl::xml::Element;

attrs! {
    /// `<DOMFrame>`: a keyframe and the span it covers (`duration`).
    pub struct Frame {
        // Legacy 5.5's order (the corpus's frames): new attributes land where legacy 5.5 writes
        // them.
        index: u32 = "index",
        duration: u32 = "duration",
        name: String = "name",
        label_type: String = "labelType",
        bookmark: bool = "bookmark",
        tween_type: String = "tweenType",
        // Classic tweens' custom eases: `useSingleEaseCurve` after `tweenType`, `hasCustomEase`
        // after `motionTweenSnap`.
        use_single_ease_curve: bool = "useSingleEaseCurve",
        motion_tween_rotate: String = "motionTweenRotate",
        motion_tween_rotate_times: u32 = "motionTweenRotateTimes",
        motion_tween_orient_to_path: bool = "motionTweenOrientToPath",
        motion_tween_scale: bool = "motionTweenScale",
        motion_tween_sync: bool = "motionTweenSync",
        motion_tween_snap: bool = "motionTweenSnap",
        has_custom_ease: bool = "hasCustomEase",
        shape_tween_blend: String = "shapeTweenBlend",
        is_motion_object: bool = "isMotionObject",
        visible_animation_keyframes: String = "visibleAnimationKeyframes",
        key_mode: u32 = "keyMode",
        acceleration: i32 = "acceleration",
        sound_effect: String = "soundEffect",
        sound_name: String = "soundName",
        sound_sync: String = "soundSync",
        sound_loop_mode: String = "soundLoopMode",
        sound_loop: u32 = "soundLoop",
        sound_zoom_level: i32 = "soundZoomLevel",
    }
    children {
        /// `<Actionscript>`, kept as XML (scripts may span several CDATA sections).
        actionscript: Option<Element>,
        /// A classic tween's `<tweens>` (its `<CustomEase>` curves as saved), kept as XML.
        tweens: Option<Element>,
        /// Every custom ease curve the frame holds, by target ("all", "position", …): the saved
        /// ones and, in memory only, those legacy 5.5 keeps but doesn't save (set while
        /// `hasCustomEase` is off, or not the ones `useSingleEaseCurve` picks).
        custom_eases: Vec<(String, Vec<(f64, f64)>)>,
        /// A shape tween's `<MorphShape>` (the two keyframes' shapes paired), kept as XML.
        morph_shape: Option<Element>,
        /// A shape tween's hints (`<morphHintsList>` of `<MorphHint>`s, after the morph).
        morph_hints: Option<Element>,
        /// A motion tween's `<motionObjectXML>` (its `<AnimationCore>`), kept as XML.
        motion_object: Option<Element>,
        /// A sound's `<SoundEnvelope>` (its envelope points and in/out marks), kept as XML.
        sound_envelope: Option<Element>,
        elements: Option<List<PageElement>>,
    }
}

/// A shape hint: its point on the start keyframe's shape and on the end keyframe's (twips), and
/// its key (0 is "a").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeHint {
    pub start: (i64, i64),
    pub end: (i64, i64),
    pub key: u32,
}

impl Frame {
    /// The shape hints of a shape tween's keyframe.
    pub fn shape_hints(&self) -> Vec<ShapeHint> {
        let Some(l) = &self.morph_hints else {
            return Vec::new();
        };
        l.children
            .iter()
            .filter_map(|n| match n {
                ide_xfl::xml::Node::Element(e) if e.name == "MorphHint" => Some(ShapeHint {
                    start: e
                        .attr("startPoint")
                        .and_then(ide_xfl::edges::morph_point)
                        .unwrap_or((0, 0)),
                    end: e
                        .attr("endPoint")
                        .and_then(ide_xfl::edges::morph_point)
                        .unwrap_or((0, 0)),
                    key: e.attr("key").and_then(|k| k.parse().ok()).unwrap_or(0),
                }),
                _ => None,
            })
            .collect()
    }

    /// Sets the keyframe's shape hints (none removes the list).
    pub fn set_shape_hints(&mut self, hints: &[ShapeHint]) {
        if hints.is_empty() {
            self.morph_hints = None;
            return;
        }
        let mut l = Element::new("morphHintsList");
        for h in hints {
            let mut e = Element::new("MorphHint");
            let p = |(x, y): (i64, i64)| {
                format!(
                    "{}, {}",
                    ide_xfl::edges::morph_number(x),
                    ide_xfl::edges::morph_number(y)
                )
            };
            e.set_attr("startPoint", p(h.start));
            e.set_attr("endPoint", p(h.end));
            e.set_attr("key", h.key.to_string());
            l.children.push(ide_xfl::xml::Node::Element(e));
        }
        self.morph_hints = Some(l);
    }
}

impl XmlNode for Frame {
    fn accepts(name: &str) -> bool {
        name == "DOMFrame"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.actionscript = r.child("Actionscript").cloned();
        s.tweens = r.child("tweens").cloned();
        s.custom_eases = s.tweens.as_ref().map(ease_curves).unwrap_or_default();
        s.morph_shape = r.child("MorphShape").cloned();
        s.morph_hints = r.child("morphHintsList").cloned();
        s.motion_object = r.child("motionObjectXML").cloned();
        s.sound_envelope = r.child("SoundEnvelope").cloned();
        s.elements = opt_list(&mut r, "elements");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMFrame", &self.meta);
        self.write_attrs(&mut w);
        if let Some(a) = &self.actionscript {
            w.child(a.clone());
        }
        if let Some(t) = &self.tweens {
            w.child(t.clone());
        }
        if let Some(m) = &self.morph_shape {
            w.child(m.clone());
        }
        if let Some(m) = &self.morph_hints {
            w.child(m.clone());
        }
        if let Some(m) = &self.motion_object {
            w.child(m.clone());
        }
        if let Some(e) = &self.sound_envelope {
            w.child(e.clone());
        }
        if let Some(l) = &self.elements {
            w.child(l.write());
        }
        w.finish(&self.extra)
    }
}

impl Frame {
    /// The frame script, if any.
    pub fn script(&self) -> Option<String> {
        self.actionscript
            .as_ref()
            .map(|a| a.child("script").map(Element::text).unwrap_or_default())
    }
    pub fn duration(&self) -> u32 {
        self.duration.unwrap_or(1)
    }
    /// Sets the frame script (`None` or empty removes it), as legacy 5.5 writes it: one CDATA
    /// section, split around any `]]>` in the code (`]]>]]&gt;<![CDATA[`).
    pub fn set_script(&mut self, text: Option<&str>) {
        self.actionscript = script_element(text);
    }
}

/// The curves of a `<tweens>`: each `<CustomEase target>`'s points (a missing x or y is 0).
pub fn ease_curves(tweens: &Element) -> Vec<(String, Vec<(f64, f64)>)> {
    let num = |p: &Element, k: &str| p.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    tweens
        .children_named("CustomEase")
        .map(|c| {
            let target = c.attr("target").unwrap_or("all").to_owned();
            let pts = c
                .children_named("Point")
                .map(|p| (num(p, "x"), num(p, "y")))
                .collect();
            (target, pts)
        })
        .collect()
}

/// A script as legacy 5.5 stores it on a frame or an instance: `<Actionscript><script>` with the
/// text in CDATA (a `]]>` in it split out as text); `None` for no script.
pub fn script_element(text: Option<&str>) -> Option<Element> {
    use ide_xfl::xml::Node;
    let text = text.filter(|t| !t.is_empty())?;
    let mut script = Element {
        name: "script".into(),
        ..Default::default()
    };
    for (i, piece) in text.split("]]>").enumerate() {
        if i > 0 {
            script.children.push(Node::Text("]]>".into()));
        }
        script.children.push(Node::CData(piece.to_owned()));
    }
    let mut a = Element {
        name: "Actionscript".into(),
        ..Default::default()
    };
    a.children.push(Node::Element(script));
    Some(a)
}

attrs! {
    /// `<DOMLayer>`.
    pub struct Layer {
        // Legacy 5.5's order (the corpus's layers): new attributes land where legacy 5.5 writes
        // them.
        name: String = "name",
        color: String = "color",
        parent_layer_index: u32 = "parentLayerIndex",
        locked: bool = "locked",
        outline: bool = "outline",
        current: bool = "current",
        is_selected: bool = "isSelected",
        // After `isSelected`, as legacy 5.5 writes it on the current layer (pa_layer_outline).
        use_outline_view: bool = "useOutlineView",
        auto_named: bool = "autoNamed",
        visible: bool = "visible",
        open: bool = "open",
        layer_type: String = "layerType",
        height_literal: u32 = "heightLiteral",
        animation_type: String = "animationType",
        highlighted: bool = "highlighted",
    }
    children {
        frames: Option<List<Frame>>,
    }
}

impl XmlNode for Layer {
    fn accepts(name: &str) -> bool {
        name == "DOMLayer"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.frames = opt_list(&mut r, "frames");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMLayer", &self.meta);
        self.write_attrs(&mut w);
        if let Some(f) = &self.frames {
            w.child(f.write());
        }
        w.finish(&self.extra)
    }
}

impl Layer {
    /// Frames covered by this layer's keyframes.
    pub fn frame_count(&self) -> u32 {
        self.frames
            .iter()
            .flat_map(List::iter)
            .map(|f| f.index.unwrap_or(0) + f.duration())
            .max()
            .unwrap_or(0)
    }
}

attrs! {
    /// `<DOMTimeline>`: a scene, or a symbol's timeline.
    pub struct Timeline {
        name: String = "name",
        /// A scene's data bindings: the `bin/` file holding them (`ide_command::databinding`).
        href_data_bindings_file: String = "hrefDataBindingsFile",
        current_frame: u32 = "currentFrame",
        guides: String = "guides",
        layer_depth_enabled: bool = "layerDepthEnabled",
    }
    children {
        layers: Option<List<Layer>>,
    }
}

impl XmlNode for Timeline {
    fn accepts(name: &str) -> bool {
        name == "DOMTimeline"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.layers = opt_list(&mut r, "layers");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMTimeline", &self.meta);
        self.write_attrs(&mut w);
        if let Some(l) = &self.layers {
            w.child(l.write());
        }
        w.finish(&self.extra)
    }
}

impl Timeline {
    pub fn frame_count(&self) -> u32 {
        self.layers
            .iter()
            .flat_map(List::iter)
            .map(Layer::frame_count)
            .max()
            .unwrap_or(0)
    }
}

/// A ruler guide: a vertical line at x, or a horizontal one at y (pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub vertical: bool,
    pub at: f64,
}

impl Timeline {
    /// The timeline's guides, from its `guides` attribute
    /// (`<guidelines><guideline direction="h">172</guideline>…</guidelines>`).
    pub fn guide_lines(&self) -> Vec<Guide> {
        let Some(g) = &self.guides else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut rest = g.as_str();
        while let Some(i) = rest.find("<guideline ") {
            rest = &rest[i + "<guideline ".len()..];
            let Some(close) = rest.find('>') else { break };
            let vertical = rest[..close].contains("\"v\"");
            let body = &rest[close + 1..];
            let Some(end) = body.find('<') else { break };
            if let Ok(at) = body[..end].trim().parse::<f64>() {
                out.push(Guide { vertical, at });
            }
            rest = &body[end..];
        }
        out
    }
}

/// The `guides` attribute for these guides, as legacy 5.5 writes it (none for no guides).
pub fn guides_attr(guides: &[Guide]) -> Option<String> {
    if guides.is_empty() {
        return None;
    }
    let mut s = String::from("<guidelines>");
    for g in guides {
        s.push_str(&format!(
            "<guideline direction=\"{}\">{}</guideline>",
            if g.vertical { "v" } else { "h" },
            g.at
        ));
    }
    s.push_str("</guidelines>");
    Some(s)
}

#[cfg(test)]
mod guide_tests {
    use super::*;

    /// As legacy 5.5 saved two guides dragged from the rulers.
    #[test]
    fn guides_as_legacy() {
        let a = r#"<guidelines><guideline direction="h">172</guideline><guideline direction="v">151</guideline></guidelines>"#;
        let t = Timeline {
            guides: Some(a.into()),
            ..Default::default()
        };
        let g = t.guide_lines();
        assert_eq!(
            g,
            [
                Guide {
                    vertical: false,
                    at: 172.0
                },
                Guide {
                    vertical: true,
                    at: 151.0
                }
            ]
        );
        assert_eq!(guides_attr(&g).as_deref(), Some(a));
    }
}
