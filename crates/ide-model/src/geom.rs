//! Matrices, points and colour transforms.

use crate::attrs;
use crate::node::XmlNode;
use crate::xmlmap::{R, W};
use ide_xfl::xml::Element;

attrs! {
    /// `<Matrix>`: an affine transform; omitted attributes are the identity's.
    pub struct Matrix {
        a: f64 = "a",
        b: f64 = "b",
        c: f64 = "c",
        d: f64 = "d",
        tx: f64 = "tx",
        ty: f64 = "ty",
    }
}

impl Matrix {
    /// (a, b, c, d, tx, ty) with defaults applied.
    pub fn values(&self) -> [f64; 6] {
        [
            self.a.unwrap_or(1.0),
            self.b.unwrap_or(0.0),
            self.c.unwrap_or(0.0),
            self.d.unwrap_or(1.0),
            self.tx.unwrap_or(0.0),
            self.ty.unwrap_or(0.0),
        ]
    }

    /// The values as legacy 5.5 holds them: scales and skews in 16.16 fixed point (see
    /// [`to_fixed`]), translations as stored.
    pub fn held(&self) -> [f64; 6] {
        let [a, b, c, d, tx, ty] = self.values();
        [to_fixed(a), to_fixed(b), to_fixed(c), to_fixed(d), tx, ty]
    }
}

/// A stored scale or skew as legacy 5.5 reads it into 16.16 fixed point: truncated toward zero.
/// (legacy 5.5 writes 16.16 values to 15 significant digits, a hair either side of the exact value,
/// and legacy 5.5's dumps of reopened documents show the truncated value.)
pub fn to_fixed(v: f64) -> f64 {
    (v * 65536.0).trunc() / 65536.0
}

attrs! {
    /// `<Point>`.
    pub struct Point {
        x: f64 = "x",
        y: f64 = "y",
    }
}

attrs! {
    /// `<Color>`: an instance's colour effect (alpha, brightness, tint or advanced).
    pub struct ColorTransform {
        // Legacy 5.5's order (the corpus): alpha, red, blue, green; tint multiplier, then colour.
        alpha_multiplier: f64 = "alphaMultiplier",
        red_multiplier: f64 = "redMultiplier",
        blue_multiplier: f64 = "blueMultiplier",
        green_multiplier: f64 = "greenMultiplier",
        alpha_offset: f64 = "alphaOffset",
        red_offset: f64 = "redOffset",
        blue_offset: f64 = "blueOffset",
        green_offset: f64 = "greenOffset",
        brightness: f64 = "brightness",
        tint_multiplier: f64 = "tintMultiplier",
        tint_color: String = "tintColor",
    }
    children {
        /// Set in Advanced mode (in memory only, never saved): legacy 5.5 reports Advanced for
        /// values set there until the document is reopened, even when they are alpha alone.
        advanced: bool,
    }
}

macro_rules! leaf_node {
    ($t:ty, $name:literal) => {
        impl XmlNode for $t {
            fn accepts(name: &str) -> bool {
                name == $name
            }
            fn from_xml(e: &Element) -> Self {
                let mut s = Self::default();
                let mut r = R::new(e);
                s.read_attrs(&mut r);
                (s.meta, s.extra) = r.finish();
                s
            }
            fn to_xml(&self) -> Element {
                let mut w = W::new($name, &self.meta);
                self.write_attrs(&mut w);
                w.finish(&self.extra)
            }
        }
    };
}
pub(crate) use leaf_node;

leaf_node!(Matrix, "Matrix");
leaf_node!(Point, "Point");
leaf_node!(ColorTransform, "Color");
