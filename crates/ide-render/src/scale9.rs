//! 9-slice scaling: a movie clip symbol with scaling guides (`scaleGridLeft` …) drawn
//! through an instance that scales it.
//!
//! What SWF Player does (legacy 5.5's Test Movie):
//! - Every point of the clip's shapes (anchors and curve controls, in the symbol's
//!   space) moves piecewise along each axis: the parts outside the guides keep their size,
//!   the part between them takes up the rest. A shape that crosses a guide bends there.
//! - Strokes keep their width.
//! - When the instance is narrower than its two outer parts together, they shrink in
//!   proportion and the middle part vanishes.
//! - Gradient and bitmap fills stretch with their shape.
//! - Bitmaps, text and nested movie clips scale normally; shapes, drawing objects, groups
//!   and graphic symbols are sliced.
//! - Rotated or skewed instances scale normally (legacy 5.5's stage and player agree); mirrored
//!   ones are sliced.
//!
//! The outer parts are measured from the clip's bounds without stroke widths.

use crate::rec::{DefineShape, FillStyle, Matrix as SwfMatrix, ShapeRecord, ShapeStyles, Twips};

/// One axis of a slicing: the content's extent and the guides (symbol space, twips) and the
/// instance's scale along it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub lo: f64,
    pub guide0: f64,
    pub guide1: f64,
    pub hi: f64,
    /// The instance's scale (negative: mirrored).
    pub scale: f64,
}

impl Axis {
    /// A coordinate in symbol space to the instance's scaled space (twips): what
    /// `scale * v` would be under normal scaling.
    pub fn map(&self, v: f64) -> f64 {
        let k = self.scale.abs();
        let sign = self.scale.signum();
        let (lo, hi) = (self.lo, self.hi);
        let (g0, g1) = (self.guide0.clamp(lo, hi), self.guide1.clamp(lo, hi));
        if g1 <= g0 || hi <= lo {
            return self.scale * v;
        }
        let width = (hi - lo) * k;
        let (outer0, outer1) = (g0 - lo, hi - g1);
        let f = if outer0 + outer1 <= width {
            let mid = (width - outer0 - outer1) / (g1 - g0);
            if v < g0 {
                v - lo
            } else if v > g1 {
                width - (hi - v)
            } else {
                outer0 + (v - g0) * mid
            }
        } else {
            let q = width / (outer0 + outer1);
            if v <= g0 {
                (v - lo) * q
            } else if v >= g1 {
                width - (hi - v) * q
            } else {
                outer0 * q
            }
        };
        sign * (lo * k + f)
    }
}

/// A 9-slice instance being drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slice {
    pub x: Axis,
    pub y: Axis,
    /// The instance's scaled space (twips) to device: its translation, then its parent's
    /// matrix.
    pub out: SwfMatrix,
    /// Symbol space to device under normal scaling (for what isn't sliced).
    pub normal: SwfMatrix,
}

impl Slice {
    /// The slicing for an instance with matrix `m` (relative to its parent, whose matrix to
    /// device is `parent`) of a clip whose content spans `bounds` (`x0 y0 x1 y1`, twips) with
    /// guides `grid` (`left top right bottom`, twips). `None` when the instance scales
    /// normally: rotated or skewed, or not scaled at all.
    pub fn new(
        m: &SwfMatrix,
        parent: &SwfMatrix,
        normal: SwfMatrix,
        bounds: [f64; 4],
        grid: [f64; 4],
    ) -> Option<Self> {
        if m.b != 0 || m.c != 0 || m.a == 0 || m.d == 0 || (m.a == 1 << 16 && m.d == 1 << 16) {
            return None;
        }
        let axis = |lo, g0, g1, hi, s: i32| Axis {
            lo,
            guide0: g0,
            guide1: g1,
            hi,
            scale: f64::from(s) / 65536.0,
        };
        let shift = SwfMatrix {
            a: 1 << 16,
            b: 0,
            c: 0,
            d: 1 << 16,
            tx: m.tx,
            ty: m.ty,
        };
        Some(Self {
            x: axis(bounds[0], grid[0], grid[2], bounds[2], m.a),
            y: axis(bounds[1], grid[1], grid[3], bounds[3], m.d),
            out: crate::rec::matrix_concat(&shift, parent),
            normal,
        })
    }

    fn map(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (self.x.map(x), self.y.map(y))
    }
}

/// `[a b c d tx ty]` (twips) of a SWF matrix.
fn values(m: &SwfMatrix) -> [f64; 6] {
    let f = |v: i32| f64::from(v) / 65536.0;
    [
        f(m.a),
        f(m.b),
        f(m.c),
        f(m.d),
        f64::from(m.tx.0),
        f64::from(m.ty.0),
    ]
}

fn from_values(v: [f64; 6]) -> SwfMatrix {
    let f = |x: f64| (x * 65536.0).round() as i32;
    SwfMatrix {
        a: f(v[0]),
        b: f(v[1]),
        c: f(v[2]),
        d: f(v[3]),
        tx: Twips(v[4].round() as i32),
        ty: Twips(v[5].round() as i32),
    }
}

/// `m` after `n`… as SWF composes: first `first`, then `then`.
fn concat(first: [f64; 6], then: [f64; 6]) -> [f64; 6] {
    let [a1, b1, c1, d1, x1, y1] = first;
    let [a2, b2, c2, d2, x2, y2] = then;
    [
        a1 * a2 + b1 * c2,
        a1 * b2 + b1 * d2,
        c1 * a2 + d1 * c2,
        c1 * b2 + d1 * d2,
        x1 * a2 + y1 * c2 + x2,
        x1 * b2 + y1 * d2 + y2,
    ]
}

fn apply(m: [f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// `def` (drawn through `inner`, its matrix in the symbol's space) sliced: in the
/// instance's scaled space, to be drawn through [`Slice::out`].
pub fn slice_def(def: &DefineShape, inner: &SwfMatrix, s: &Slice) -> DefineShape {
    let inner = values(inner);
    let to_symbol = |p: (i32, i32)| apply(inner, (f64::from(p.0), f64::from(p.1)));
    // The shape's box in symbol space and where it lands, for its fills.
    let r = &def.edge_bounds.unwrap_or(def.shape_bounds);
    let corners = [
        (r.x_min.0, r.y_min.0),
        (r.x_max.0, r.y_min.0),
        (r.x_min.0, r.y_max.0),
        (r.x_max.0, r.y_max.0),
    ]
    .map(to_symbol);
    let (x0, x1) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let (y0, y1) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let ratio = |a: f64, b: f64, fa: f64, fb: f64| if b > a { (fb - fa) / (b - a) } else { 0.0 };
    let (fx0, fx1, fy0, fy1) = (s.x.map(x0), s.x.map(x1), s.y.map(y0), s.y.map(y1));
    let (kx, ky) = (ratio(x0, x1, fx0, fx1), ratio(y0, y1, fy0, fy1));
    let stretch = [kx, 0.0, 0.0, ky, fx0 - x0 * kx, fy0 - y0 * ky];
    let fill_matrix = |m: &SwfMatrix| from_values(concat(concat(values(m), inner), stretch));
    let width_scale = (inner[0] * inner[3] - inner[1] * inner[2]).abs().sqrt();
    let styles = |st: &ShapeStyles| ShapeStyles {
        fill_styles: st
            .fill_styles
            .iter()
            .map(|f| match f {
                FillStyle::Solid(_) => f.clone(),
                FillStyle::LinearGradient(g) => {
                    let mut g = g.clone();
                    g.matrix = fill_matrix(&g.matrix);
                    FillStyle::LinearGradient(g)
                }
                FillStyle::RadialGradient(g) => {
                    let mut g = g.clone();
                    g.matrix = fill_matrix(&g.matrix);
                    FillStyle::RadialGradient(g)
                }
                FillStyle::FocalGradient {
                    gradient,
                    focal_point,
                } => {
                    let mut g = gradient.clone();
                    g.matrix = fill_matrix(&g.matrix);
                    FillStyle::FocalGradient {
                        gradient: g,
                        focal_point: *focal_point,
                    }
                }
                FillStyle::Bitmap {
                    id,
                    matrix,
                    repeating,
                    smoothed,
                } => FillStyle::Bitmap {
                    id: *id,
                    matrix: fill_matrix(matrix),
                    repeating: *repeating,
                    smoothed: *smoothed,
                },
            })
            .collect(),
        line_styles: st
            .line_styles
            .iter()
            .map(|l| {
                let mut l = l.clone();
                l.width = Twips((f64::from(l.width.0) * width_scale).round() as i32);
                l
            })
            .collect(),
    };

    let place = |p: (i32, i32)| {
        let (x, y) = s.map(to_symbol(p));
        (x.round() as i32, y.round() as i32)
    };
    let mut records = Vec::with_capacity(def.records.len());
    let (mut pen, mut out_pen) = ((0, 0), (0, 0));
    let mut b: Option<(i32, i32, i32, i32)> = None;
    let mut grow = |p: (i32, i32)| {
        b = Some(match b {
            None => (p.0, p.1, p.0, p.1),
            Some((a, c, d, e)) => (a.min(p.0), c.min(p.1), d.max(p.0), e.max(p.1)),
        });
    };
    for rec in &def.records {
        match rec {
            ShapeRecord::StyleChange(c) => {
                let mut c = (**c).clone();
                if let Some((x, y)) = c.move_to {
                    pen = (x.0, y.0);
                    out_pen = place(pen);
                    grow(out_pen);
                    c.move_to = Some((Twips(out_pen.0), Twips(out_pen.1)));
                }
                if let Some(st) = &c.new_styles {
                    c.new_styles = Some(styles(st));
                }
                records.push(ShapeRecord::StyleChange(Box::new(c)));
            }
            ShapeRecord::StraightEdge { dx, dy } => {
                pen = (pen.0 + dx.0, pen.1 + dy.0);
                let to = place(pen);
                grow(to);
                records.push(ShapeRecord::StraightEdge {
                    dx: Twips(to.0 - out_pen.0),
                    dy: Twips(to.1 - out_pen.1),
                });
                out_pen = to;
            }
            ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let ctrl = (pen.0 + control_dx.0, pen.1 + control_dy.0);
                pen = (ctrl.0 + anchor_dx.0, ctrl.1 + anchor_dy.0);
                let (c, to) = (place(ctrl), place(pen));
                grow(c);
                grow(to);
                records.push(ShapeRecord::CurvedEdge {
                    control_dx: Twips(c.0 - out_pen.0),
                    control_dy: Twips(c.1 - out_pen.1),
                    anchor_dx: Twips(to.0 - c.0),
                    anchor_dy: Twips(to.1 - c.1),
                });
                out_pen = to;
            }
        }
    }
    let new_styles = styles(&def.styles);
    let pad = new_styles
        .line_styles
        .iter()
        .map(|l| l.width.0)
        .max()
        .unwrap_or(0)
        / 2;
    let (x0, y0, x1, y1) = b.unwrap_or((0, 0, 0, 0));
    let rect = |p: i32| crate::rec::Rect {
        x_min: Twips(x0 - p),
        x_max: Twips(x1 + p),
        y_min: Twips(y0 - p),
        y_max: Twips(y1 + p),
    };
    DefineShape {
        version: def.version,
        id: def.id,
        shape_bounds: rect(pad),
        edge_bounds: Some(rect(0)),
        flags: def.flags,
        styles: new_styles,
        records,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(scale: f64) -> Axis {
        // 0..100 px with guides at 25 and 75 (twips).
        Axis {
            lo: 0.0,
            guide0: 500.0,
            guide1: 1500.0,
            hi: 2000.0,
            scale,
        }
    }

    #[test]
    fn outer_parts_keep_their_size() {
        let a = axis(3.0);
        assert_eq!(a.map(0.0), 0.0);
        assert_eq!(a.map(250.0), 250.0);
        assert_eq!(a.map(500.0), 500.0);
        assert_eq!(a.map(2000.0), 6000.0);
        assert_eq!(a.map(1750.0), 5750.0);
        // The middle 1000 twips take 5000.
        assert_eq!(a.map(1000.0), 3000.0);
    }

    #[test]
    fn too_narrow_squeezes_the_outer_parts() {
        let a = axis(0.25);
        // 500 twips wide: the two 500-twip outer parts at half size, no middle.
        assert_eq!(a.map(250.0), 125.0);
        assert_eq!(a.map(1000.0), 250.0);
        assert_eq!(a.map(1750.0), 375.0);
        assert_eq!(a.map(2000.0), 500.0);
    }

    #[test]
    fn mirrored_and_offset() {
        let a = Axis {
            lo: -1000.0,
            guide0: -500.0,
            guide1: 500.0,
            hi: 1000.0,
            scale: -2.0,
        };
        // Normal scaling at the ends; the outer parts keep 500 twips.
        assert_eq!(a.map(-1000.0), 2000.0);
        assert_eq!(a.map(1000.0), -2000.0);
        assert_eq!(a.map(-500.0), 1500.0);
        assert_eq!(a.map(750.0), -1750.0);
    }

    #[test]
    fn rotated_instances_scale_normally() {
        let m = SwfMatrix {
            a: 1 << 16,
            b: 100,
            c: 0,
            d: 1 << 16,
            tx: Twips(0),
            ty: Twips(0),
        };
        let g = [0.0, 0.0, 1.0, 1.0];
        assert!(Slice::new(&m, &m, m, g, g).is_none());
    }
}
