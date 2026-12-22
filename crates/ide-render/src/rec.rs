//! SWF shape data as the renderer and the publisher share it: `DefineShape` records,
//! styles, matrices and colours, with SWF's own units (twips, 16.16 and 8.8 fixed point).
//! `ide-publish` writes these as SWF tags; [`crate::paint`] draws them.

/// A length in twips (1/20 pixel).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Twips(pub i32);

/// A rectangle in twips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x_min: Twips,
    pub x_max: Twips,
    pub y_min: Twips,
    pub y_max: Twips,
}

/// A colour with straight (not premultiplied) alpha.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

impl std::fmt::Debug for Rgba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "#{:02x}{:02x}{:02x}{:02x}",
            self.r, self.g, self.b, self.a
        )
    }
}

/// A SWF `MATRIX`: (x, y) maps to (a·x + c·y + tx, b·x + d·y + ty); `a b c d` in 16.16
/// fixed point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Matrix {
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub d: i32,
    pub tx: Twips,
    pub ty: Twips,
}

impl Matrix {
    pub const IDENTITY: Self = Self {
        a: 1 << 16,
        b: 0,
        c: 0,
        d: 1 << 16,
        tx: Twips(0),
        ty: Twips(0),
    };

    /// `[a b c d tx ty]` as floating point (translation in the matrix's units).
    pub fn values(&self) -> [f64; 6] {
        let f = |v: i32| f64::from(v) / 65536.0;
        [
            f(self.a),
            f(self.b),
            f(self.c),
            f(self.d),
            f64::from(self.tx.0),
            f64::from(self.ty.0),
        ]
    }

    /// The matrix nearest to `[a b c d tx ty]`.
    pub fn from_values(v: [f64; 6]) -> Self {
        let f = |x: f64| (x * 65536.0).round() as i32;
        Self {
            a: f(v[0]),
            b: f(v[1]),
            c: f(v[2]),
            d: f(v[3]),
            tx: Twips(v[4].round() as i32),
            ty: Twips(v[5].round() as i32),
        }
    }
}

impl Default for Matrix {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// `first`, then `then` (a point goes through `first` first).
pub fn matrix_concat(first: &Matrix, then: &Matrix) -> Matrix {
    let [a1, b1, c1, d1, x1, y1] = first.values();
    let [a2, b2, c2, d2, x2, y2] = then.values();
    Matrix::from_values([
        a1 * a2 + b1 * c2,
        a1 * b2 + b1 * d2,
        c1 * a2 + d1 * c2,
        c1 * b2 + d1 * d2,
        x1 * a2 + y1 * c2 + x2,
        x1 * b2 + y1 * d2 + y2,
    ])
}

/// Point `(x, y)` through `m`, rounded.
pub fn transform_point(m: &Matrix, x: i32, y: i32) -> (i32, i32) {
    let [a, b, c, d, tx, ty] = m.values();
    let (x, y) = (f64::from(x), f64::from(y));
    (
        (a * x + c * y + tx).round() as i32,
        (b * x + d * y + ty).round() as i32,
    )
}

/// A colour transform: per channel `c' = c · mult / 256 + add`, order r g b a.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cxform {
    pub mult: [i32; 4],
    pub add: [i32; 4],
}

impl Default for Cxform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Cxform {
    pub const IDENTITY: Self = Self {
        mult: [256; 4],
        add: [0; 4],
    };

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// `inner` applied first, then `self`: the transform of a child drawn inside this one.
    pub fn concat(&mut self, inner: &Cxform) {
        for i in 0..4 {
            self.add[i] += (self.mult[i] * inner.add[i]) >> 8;
            self.mult[i] = (self.mult[i] * inner.mult[i]) >> 8;
        }
    }

    /// A straight-alpha colour through the transform.
    pub fn apply(&self, c: Rgba) -> Rgba {
        let ch = |v: u8, i: usize| {
            (((i32::from(v) * self.mult[i]) >> 8) + self.add[i]).clamp(0, 255) as u8
        };
        Rgba::new(ch(c.r, 0), ch(c.g, 1), ch(c.b, 2), ch(c.a, 3))
    }

    /// Whether everything drawn through it is invisible.
    pub fn is_invisible(&self) -> bool {
        self.mult[3] + self.add[3] <= 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpreadMode {
    Pad,
    Reflect,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterpolationMode {
    Rgb,
    LinearRgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradientRecord {
    pub ratio: u8,
    pub color: Rgba,
}

/// A gradient: its square (−16384…16384 twips each way) mapped by `matrix`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gradient {
    pub matrix: Matrix,
    pub spread: SpreadMode,
    pub interpolation: InterpolationMode,
    pub records: Vec<GradientRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FillStyle {
    Solid(Rgba),
    LinearGradient(Gradient),
    RadialGradient(Gradient),
    /// `focal_point` in 8.8 fixed point (−1…1 of the radius along the gradient's x axis).
    FocalGradient {
        gradient: Gradient,
        focal_point: i16,
    },
    /// `matrix` maps bitmap pixels to the shape's twips.
    Bitmap {
        id: u16,
        matrix: Matrix,
        repeating: bool,
        smoothed: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapStyle {
    Round,
    None,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinStyle {
    Round,
    Bevel,
    /// The miter limit in 8.8 fixed point.
    Miter(i16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineStyle {
    /// 0: a hairline (one device pixel).
    pub width: Twips,
    pub fill: FillStyle,
    pub start_cap: CapStyle,
    pub end_cap: CapStyle,
    pub join: JoinStyle,
    pub allow_scale_x: bool,
    pub allow_scale_y: bool,
    pub pixel_hinting: bool,
    pub close_path: bool,
}

impl LineStyle {
    /// A round-capped, round-joined, scaling stroke of one colour.
    pub fn simple(width: Twips, color: Rgba) -> Self {
        Self {
            width,
            fill: FillStyle::Solid(color),
            start_cap: CapStyle::Round,
            end_cap: CapStyle::Round,
            join: JoinStyle::Round,
            allow_scale_x: true,
            allow_scale_y: true,
            pixel_hinting: false,
            close_path: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeStyles {
    pub fill_styles: Vec<FillStyle>,
    pub line_styles: Vec<LineStyle>,
}

/// A style change record. Style indices are 1-based within the current style arrays (0:
/// none); `None` leaves the style as it was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleChange {
    pub move_to: Option<(Twips, Twips)>,
    pub fill_style0: Option<u32>,
    pub fill_style1: Option<u32>,
    pub line_style: Option<u32>,
    pub new_styles: Option<ShapeStyles>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeRecord {
    StyleChange(Box<StyleChange>),
    StraightEdge {
        dx: Twips,
        dy: Twips,
    },
    CurvedEdge {
        control_dx: Twips,
        control_dy: Twips,
        anchor_dx: Twips,
        anchor_dy: Twips,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShapeFlags {
    /// Fill with the non-zero winding rule (else even-odd).
    pub uses_fill_winding_rule: bool,
    pub uses_non_scaling_strokes: bool,
    pub uses_scaling_strokes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefineShape {
    pub version: u8,
    pub id: u16,
    pub shape_bounds: Rect,
    pub edge_bounds: Option<Rect>,
    pub flags: ShapeFlags,
    pub styles: ShapeStyles,
    pub records: Vec<ShapeRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MorphGradientRecord {
    pub start_ratio: u8,
    pub start_color: Rgba,
    pub end_ratio: u8,
    pub end_color: Rgba,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MorphFillStyle {
    Solid(Rgba, Rgba),
    /// `kind` 0x10 linear, 0x12 radial.
    Gradient {
        kind: u8,
        start_matrix: Matrix,
        end_matrix: Matrix,
        records: Vec<MorphGradientRecord>,
    },
    /// `kind` 0x40 | 1 (clipped) | 2 (not smoothed).
    Bitmap {
        kind: u8,
        id: u16,
        start_matrix: Matrix,
        end_matrix: Matrix,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MorphLineStyle {
    pub start_width: u16,
    pub end_width: u16,
    pub fill: MorphFillStyle,
}

/// A `DefineMorphShape`: the start records carry the styles; the end records the same
/// edges at the end of the morph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefineMorphShape {
    pub id: u16,
    /// 1 for `DefineMorphShape`, 2 for `DefineMorphShape2`.
    pub version: u8,
    pub start_bounds: Rect,
    pub end_bounds: Rect,
    pub fill_styles: Vec<MorphFillStyle>,
    pub line_styles: Vec<MorphLineStyle>,
    pub start_records: Vec<ShapeRecord>,
    pub end_records: Vec<ShapeRecord>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concat_and_cxform() {
        let s = Matrix {
            a: 2 << 16,
            d: 2 << 16,
            ..Matrix::IDENTITY
        };
        let t = Matrix {
            tx: Twips(100),
            ..Matrix::IDENTITY
        };
        // Scale, then translate.
        assert_eq!(transform_point(&matrix_concat(&s, &t), 10, 10), (120, 20));
        let mut c = Cxform {
            mult: [128, 256, 256, 256],
            add: [0, 10, 0, 0],
        };
        c.concat(&Cxform {
            mult: [256; 4],
            add: [20, 0, 0, 0],
        });
        assert_eq!(c.add[0], 10);
        assert_eq!(
            c.apply(Rgba::new(255, 250, 0, 255)),
            Rgba::new(137, 255, 0, 255)
        );
    }
}
