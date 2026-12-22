//! Fill and stroke styles (`<fills>`, `<strokes>`, swatches).

use crate::attrs;
use crate::geom::{Matrix, leaf_node};
use crate::node::{Wrapped, XmlNode, opt_wrapped};
use crate::xmlmap::{R, W};
use ide_xfl::xml::Element;

attrs! {
    /// `<SolidColor>`.
    pub struct SolidColor {
        color: String = "color",
        alpha: f64 = "alpha",
    }
}
leaf_node!(SolidColor, "SolidColor");

attrs! {
    /// `<GradientEntry>`.
    pub struct GradientEntry {
        color: String = "color",
        alpha: f64 = "alpha",
        ratio: f64 = "ratio",
    }
}
leaf_node!(GradientEntry, "GradientEntry");

attrs! {
    /// `<LinearGradient>` or `<RadialGradient>` (`kind`).
    pub struct Gradient {
        spread_method: String = "spreadMethod",
        interpolation_method: String = "interpolationMethod",
        focal_point_ratio: f64 = "focalPointRatio",
    }
    children {
        /// `LinearGradient` or `RadialGradient`.
        kind: String,
        matrix: Option<Wrapped<Matrix>>,
        entries: Vec<GradientEntry>,
    }
}

impl XmlNode for Gradient {
    fn accepts(name: &str) -> bool {
        matches!(name, "LinearGradient" | "RadialGradient")
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self {
            kind: e.name.clone(),
            ..Default::default()
        };
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.entries = r
            .take_children(|c| c.name == "GradientEntry")
            .into_iter()
            .map(GradientEntry::from_xml)
            .collect();
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new(&self.kind, &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        for e in &self.entries {
            w.child(e.to_xml());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<BitmapFill>`.
    pub struct BitmapFill {
        bitmap_path: String = "bitmapPath",
        bitmap_is_clipped: bool = "bitmapIsClipped",
    }
    children {
        matrix: Option<Wrapped<Matrix>>,
    }
}

impl XmlNode for BitmapFill {
    fn accepts(name: &str) -> bool {
        name == "BitmapFill"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("BitmapFill", &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        w.finish(&self.extra)
    }
}

/// A fill: what a `FillStyle`, a stroke's `<fill>` or a swatch holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    Solid(SolidColor),
    Gradient(Gradient),
    Bitmap(BitmapFill),
}

impl XmlNode for Fill {
    fn accepts(name: &str) -> bool {
        SolidColor::accepts(name) || Gradient::accepts(name) || BitmapFill::accepts(name)
    }
    fn from_xml(e: &Element) -> Self {
        match e.name.as_str() {
            "SolidColor" => Fill::Solid(SolidColor::from_xml(e)),
            "BitmapFill" => Fill::Bitmap(BitmapFill::from_xml(e)),
            _ => Fill::Gradient(Gradient::from_xml(e)),
        }
    }
    fn to_xml(&self) -> Element {
        match self {
            Fill::Solid(f) => f.to_xml(),
            Fill::Gradient(f) => f.to_xml(),
            Fill::Bitmap(f) => f.to_xml(),
        }
    }
}

attrs! {
    /// `<FillStyle index="1">` with its fill.
    pub struct FillStyle {
        index: u32 = "index",
    }
    children {
        fill: Option<Fill>,
    }
}

impl XmlNode for FillStyle {
    fn accepts(name: &str) -> bool {
        name == "FillStyle"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        let mut first = true;
        s.fill = r
            .take_children(|c| Fill::accepts(&c.name) && std::mem::replace(&mut first, false))
            .first()
            .map(|c| Fill::from_xml(c));
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("FillStyle", &self.meta);
        self.write_attrs(&mut w);
        if let Some(f) = &self.fill {
            w.child(f.to_xml());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<SolidStroke>`, `<DashedStroke>`, … (`kind`). Only the solid stroke's settings are
    /// typed in M1; the others' are kept as extra attributes.
    pub struct Stroke {
        // Legacy 5.5 writes a new stroke's `scaleMode` before its `weight` (draw.jsfl scenarios).
        scale_mode: String = "scaleMode",
        weight: f64 = "weight",
        // After `weight`.
        pixel_hinting: bool = "pixelHinting",
        caps: String = "caps",
        joints: String = "joints",
        miter_limit: f64 = "miterLimit",
        solid_style: String = "solidStyle",
    }
    children {
        kind: String,
        fill: Option<Wrapped<Fill>>,
    }
}

impl XmlNode for Stroke {
    fn accepts(name: &str) -> bool {
        name.ends_with("Stroke")
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self {
            kind: e.name.clone(),
            ..Default::default()
        };
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.fill = opt_wrapped(&mut r, "fill");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new(&self.kind, &self.meta);
        self.write_attrs(&mut w);
        if let Some(f) = &self.fill {
            w.child(f.write());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<StrokeStyle index="1">` with its stroke.
    pub struct StrokeStyle {
        index: u32 = "index",
    }
    children {
        stroke: Option<Stroke>,
    }
}

impl XmlNode for StrokeStyle {
    fn accepts(name: &str) -> bool {
        name == "StrokeStyle"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        let mut first = true;
        s.stroke = r
            .take_children(|c| Stroke::accepts(&c.name) && std::mem::replace(&mut first, false))
            .first()
            .map(|c| Stroke::from_xml(c));
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("StrokeStyle", &self.meta);
        self.write_attrs(&mut w);
        if let Some(st) = &self.stroke {
            w.child(st.to_xml());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// A filter (`BlurFilter`, `DropShadowFilter`, `GlowFilter`, `BevelFilter`,
    /// `GradientGlowFilter`, `GradientBevelFilter`, `AdjustColorFilter`; `kind`).
    pub struct Filter {
        blur_x: f64 = "blurX",
        blur_y: f64 = "blurY",
        quality: u32 = "quality",
        strength: f64 = "strength",
        angle: f64 = "angle",
        distance: f64 = "distance",
        color: String = "color",
        alpha: f64 = "alpha",
        highlight_color: String = "highlightColor",
        highlight_alpha: f64 = "highlightAlpha",
        shadow_color: String = "shadowColor",
        shadow_alpha: f64 = "shadowAlpha",
        inner: bool = "inner",
        knockout: bool = "knockout",
        hide_object: bool = "hideObject",
        filter_type: String = "type",
        is_enabled: bool = "isEnabled",
        brightness: f64 = "brightness",
        contrast: f64 = "contrast",
        saturation: f64 = "saturation",
        hue: f64 = "hue",
    }
    children {
        kind: String,
    }
}

impl XmlNode for Filter {
    fn accepts(name: &str) -> bool {
        name.ends_with("Filter")
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self {
            kind: e.name.clone(),
            ..Default::default()
        };
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new(&self.kind, &self.meta);
        self.write_attrs(&mut w);
        w.finish(&self.extra)
    }
}
