//! 3D movie clips as legacy 5.5 keeps them.
//!
//! An instance's `matrix3D` is 16 numbers, row vectors with the translation (in twips) in the
//! last row, applied to its parent's coordinates after its 2D `<matrix>`. `rotationX/Y/Z`
//! hold the angles the 3D Rotation tool and the panels show, `centerPoint3DX/Y/Z` the 3D
//! centre (the point the rotation turns about, after the matrix). The document's
//! `viewAngle3D` (default 55°) and `vanishingPoint3DX/Y` (default the stage's centre) set the
//! perspective: focal length f = (stage width / 2) / tan(angle / 2), and a point p at depth
//! z is seen at v + (p − v) · f / (f + z).

use crate::document::format_angle;

/// A 3 × 3 rotation, row vectors (`p' = p · R`).
pub type Rot = [[f64; 3]; 3];

/// The rotation for `rotationX/Y/Z` (degrees) as the Transform panel sets it: `Rx · Ry · Rz` (X 30,
/// Y 40, Z 50).
pub fn rotation(rx: f64, ry: f64, rz: f64) -> Rot {
    mul(&mul(&axis(0, rx), &axis(1, ry)), &axis(2, rz))
}

/// A turn of `deg` degrees about axis `k` (0 X, 1 Y, 2 Z).
pub fn axis(k: usize, deg: f64) -> Rot {
    let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
    match k {
        0 => [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]],
        1 => [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]],
        _ => [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

/// `a · b`.
pub fn mul(a: &Rot, b: &Rot) -> Rot {
    let mut o = [[0.0; 3]; 3];
    for (i, row) in o.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}

/// A parsed `matrix3D`: rotation (with any scale) rows and translation, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix3D {
    pub r: Rot,
    pub t: [f64; 3],
}

impl Matrix3D {
    pub const IDENTITY: Self = Self {
        r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    /// From the attribute's text (16 numbers, translation in twips).
    pub fn parse(s: &str) -> Option<Self> {
        let v: Vec<f64> = s
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        (v.len() == 16).then(|| Self {
            r: [[v[0], v[1], v[2]], [v[4], v[5], v[6]], [v[8], v[9], v[10]]],
            t: [v[12] / 20.0, v[13] / 20.0, v[14] / 20.0],
        })
    }

    /// The attribute's text as legacy 5.5 writes it: each number a float, printed with 15
    /// significant digits.
    pub fn write(&self) -> String {
        let f = |v: f64| {
            let v = f64::from(v as f32);
            if v == 0.0 {
                "0".to_owned()
            } else {
                format_angle(v)
            }
        };
        let r = &self.r;
        let t = self.t.map(|v| v * 20.0);
        [
            r[0][0], r[0][1], r[0][2], 0.0, r[1][0], r[1][1], r[1][2], 0.0, r[2][0], r[2][1],
            r[2][2], 0.0, t[0], t[1], t[2], 1.0,
        ]
        .map(f)
        .join(" ")
    }

    /// A point of the parent (pixels, z 0 before the matrix) after it.
    pub fn apply(&self, (x, y): (f64, f64)) -> [f64; 3] {
        let r = &self.r;
        [
            x * r[0][0] + y * r[1][0] + self.t[0],
            x * r[0][1] + y * r[1][1] + self.t[1],
            x * r[0][2] + y * r[1][2] + self.t[2],
        ]
    }

    /// The matrix turning by `r` about `centre`, which lands where `centre` is: the pivot
    /// before the matrix is found from this matrix (`pivot · R + t = centre`).
    pub fn turned(&self, r: Rot, centre: [f64; 3]) -> Self {
        // pivot = (centre − t) · Rᵀ (the old rotation is orthonormal).
        let d = [
            centre[0] - self.t[0],
            centre[1] - self.t[1],
            centre[2] - self.t[2],
        ];
        let o = &self.r;
        let p = [
            d[0] * o[0][0] + d[1] * o[0][1] + d[2] * o[0][2],
            d[0] * o[1][0] + d[1] * o[1][1] + d[2] * o[1][2],
            d[0] * o[2][0] + d[1] * o[2][1] + d[2] * o[2][2],
        ];
        let t = [0, 1, 2].map(|j| centre[j] - (p[0] * r[0][j] + p[1] * r[1][j] + p[2] * r[2][j]));
        Self { r, t }
    }

    /// The matrix turned further by `d` about `centre`: in Global mode after its rotation (the
    /// stage's axes, `R · d`), in Local mode before it (the clip's own, `d · R`).
    pub fn turned_by(&self, d: &Rot, centre: [f64; 3], local: bool) -> Self {
        let r = if local {
            mul(d, &self.r)
        } else {
            mul(&self.r, d)
        };
        self.turned(r, centre)
    }

    /// The matrix moved by `d` pixels.
    pub fn moved(&self, d: [f64; 3]) -> Self {
        Self {
            r: self.r,
            t: [self.t[0] + d[0], self.t[1] + d[1], self.t[2] + d[2]],
        }
    }

    /// A 2D matrix (a, b, c, d, tx, ty in pixels) applied first, as one 3D matrix (what a
    /// published clip's `transform.matrix3D` is set to).
    pub fn after_2d(&self, m: [f64; 6]) -> Self {
        let [a, b, c, d, tx, ty] = m;
        let row = |x: f64, y: f64| [0, 1, 2].map(|j| x * self.r[0][j] + y * self.r[1][j]);
        let t = self.apply((tx, ty));
        Self {
            r: [row(a, b), row(c, d), self.r[2]],
            t,
        }
    }

    /// A 2D matrix applied last (a graphic's, around a 3D clip in it), as one 3D matrix.
    pub fn then_2d(&self, m: [f64; 6]) -> Self {
        let [a, b, c, d, tx, ty] = m;
        let row = |[x, y, z]: [f64; 3]| [x * a + y * c, x * b + y * d, z];
        let t = row(self.t);
        Self {
            r: self.r.map(row),
            t: [t[0] + tx, t[1] + ty, t[2]],
        }
    }
}

/// The document's perspective (pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Perspective {
    pub focal: f64,
    pub vanishing: (f64, f64),
}

impl Perspective {
    pub fn new(stage_width: f64, angle: f64, vanishing: (f64, f64)) -> Self {
        Self {
            focal: (stage_width / 2.0) / (angle.clamp(1.0, 179.0) / 2.0).to_radians().tan(),
            vanishing,
        }
    }

    /// Where a point is seen.
    pub fn project(&self, [x, y, z]: [f64; 3]) -> (f64, f64) {
        let k = self.focal / (self.focal + z).max(1e-3);
        let (vx, vy) = self.vanishing;
        (vx + (x - vx) * k, vy + (y - vy) * k)
    }

    /// The plane of `m` (parent points, z 0, through the matrix) as seen: a homography
    /// (3 × 3, row-major, column vectors: `[sx·w, sy·w, w] = H · [x, y, 1]`).
    pub fn homography(&self, m: &Matrix3D) -> [[f64; 3]; 3] {
        let (f, (vx, vy)) = (self.focal, self.vanishing);
        let r = &m.r;
        let t = &m.t;
        // w = f + z; sx·w = f(x' − vx) + vx·w.
        let w = [r[0][2], r[1][2], f + t[2]];
        let sx = [
            f * r[0][0] + vx * w[0],
            f * r[1][0] + vx * w[1],
            f * (t[0] - vx) + vx * w[2],
        ];
        let sy = [
            f * r[0][1] + vy * w[0],
            f * r[1][1] + vy * w[1],
            f * (t[1] - vy) + vy * w[2],
        ];
        [sx, sy, w]
    }
}

/// A 3 × 3 matrix's inverse.
pub fn invert3(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let [[a, b, c], [d, e, f], [g, h, i]] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det.abs() < 1e-12 {
        return None;
    }
    let k = 1.0 / det;
    Some([
        [
            (e * i - f * h) * k,
            (c * h - b * i) * k,
            (b * f - c * e) * k,
        ],
        [
            (f * g - d * i) * k,
            (a * i - c * g) * k,
            (c * d - a * f) * k,
        ],
        [
            (d * h - e * g) * k,
            (b * g - a * h) * k,
            (a * e - b * d) * k,
        ],
    ])
}

/// A homography applied to a point.
pub fn map_h(h: &[[f64; 3]; 3], (x, y): (f64, f64)) -> (f64, f64) {
    let w = h[2][0] * x + h[2][1] * y + h[2][2];
    let w = if w.abs() < 1e-9 { 1e-9 } else { w };
    (
        (h[0][0] * x + h[0][1] * y + h[0][2]) / w,
        (h[1][0] * x + h[1][1] * y + h[1][2]) / w,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROT1: &str = "0.983254909515381 -0.147431641817093 -0.107115358114243 0 0 0.587785243988037 -0.80901700258255 0 0.182235538959503 0.79546993970871 0.577942728996277 0 92.09814453125 2459.73315429688 3825.20263671875 1";

    /// rot1.fla: X −54, Y 10.5 about (275, 200).
    #[test]
    fn rotation_as_saved() {
        // A free-ring drag from flat: Ry · Rx of its totals.
        let m =
            Matrix3D::IDENTITY.turned(mul(&axis(1, 10.5), &axis(0, -54.0)), [275.0, 200.0, 0.0]);
        let want = Matrix3D::parse(ROT1).unwrap();
        for i in 0..3 {
            for j in 0..3 {
                assert!((m.r[i][j] - want.r[i][j]).abs() < 1e-7);
            }
            assert!((m.t[i] - want.t[i]).abs() < 1e-3, "{:?} {:?}", m.t, want.t);
        }
        // The numbers as legacy 5.5 prints them (floats, 15 digits). Two of its entries are a float
        // step off the exact product: its drag composes many small turns.
        let w = m.write();
        let (ours, theirs): (Vec<&str>, Vec<&str>) =
            (w.split(' ').collect(), ROT1.split(' ').collect());
        for k in [0, 1, 3, 4, 5, 6, 7, 9, 10, 11, 15] {
            assert_eq!(ours[k], theirs[k], "{k}");
        }
        // Z 100 (rot2): the same turned about (275, 200, 100).
        let z = m.moved([0.0, 0.0, 100.0]);
        assert!((z.t[2] * 20.0 - 5825.20263671875).abs() < 0.05);
        // Turning again about the same centre keeps the pivot.
        let again = z.turned(rotation(0.0, 0.0, 0.0), [275.0, 200.0, 100.0]);
        assert!((again.t[0] - 0.0).abs() < 1e-6 && (again.t[2] - 100.0).abs() < 1e-6);
    }

    /// The Transform panel's angles (zorder.fla), then a Global Z drag of 16° (g1) and X of
    /// 25° (g2), and a Local Z drag of 23° (g3).
    #[test]
    fn panel_and_drags() {
        let m = |s: &str| {
            let v: Vec<f64> = s.split(' ').map(|x| x.parse().unwrap()).collect();
            [[v[0], v[1], v[2]], [v[3], v[4], v[5]], [v[6], v[7], v[8]]]
        };
        let close =
            |a: &Rot, b: &Rot| (0..3).all(|i| (0..3).all(|j| (a[i][j] - b[i][j]).abs() < 1e-6));
        let z0 = m(
            "0.492403835058212 0.586824059486389 -0.642787635326385 -0.456825971603394 0.80287230014801 0.383022218942642 0.740843057632446 0.105040490627289 0.663413941860199",
        );
        assert!(close(&rotation(30.0, 40.0, 50.0), &z0));
        let c = [275.0, 200.0, 0.0];
        let s0 = Matrix3D::IDENTITY.turned(z0, c);
        let g2 = s0
            .turned_by(&axis(2, 16.0), c, false)
            .turned_by(&axis(0, 25.0), c, false);
        let w2 = m(
            "0.311578333377838 0.905902862548828 -0.28680819272995 -0.660430908203125 0.42346853017807 0.620084881782532 0.683191001415253 -0.00378799438476562 0.730229914188385",
        );
        assert!(close(&g2.r, &w2));
        let g3 = g2.turned_by(&axis(2, 23.0), c, true);
        let w3 = m(
            "0.0287584662437439 0.999350309371948 -0.0217218846082687 -0.729673266410828 0.0358403921127319 0.682856023311615 0.683191001415253 -0.00378799438476562 0.730229914188385",
        );
        assert!(close(&g3.r, &w3));
        assert!(
            (g3.t[0] * 20.0 - 8260.451171875).abs() < 0.2
                && (g3.t[2] * 20.0 + 2611.89111328125).abs() < 0.2,
            "{:?}",
            g3.t
        );
    }

    /// The box's corners seen as Properties' 3D W × H (106 × 74 at 55°; 91 × 59 at 70° with
    /// the vanishing point at (200, 200), Z 100 — the stage edges agree to the pixel).
    #[test]
    fn perspective_as_drawn() {
        let m = Matrix3D::parse(ROT1).unwrap();
        let p = Perspective::new(550.0, 55.0, (275.0, 200.0));
        let h = p.homography(&m);
        let pts: Vec<(f64, f64)> = [
            (225.0, 150.0),
            (325.0, 150.0),
            (325.0, 250.0),
            (225.0, 250.0),
        ]
        .iter()
        .map(|&c| map_h(&h, c))
        .collect();
        for (&c, s) in [
            (225.0, 150.0),
            (325.0, 150.0),
            (325.0, 250.0),
            (225.0, 250.0),
        ]
        .iter()
        .zip(&pts)
        {
            let q = p.project(m.apply(c));
            assert!((q.0 - s.0).abs() < 1e-9 && (q.1 - s.1).abs() < 1e-9);
        }
        let w = pts.iter().map(|p| p.0).fold(f64::MIN, f64::max)
            - pts.iter().map(|p| p.0).fold(f64::MAX, f64::min);
        let hh = pts.iter().map(|p| p.1).fold(f64::MIN, f64::max)
            - pts.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        assert_eq!((w.round(), hh.round()), (106.0, 74.0));
        let inv = invert3(&h).unwrap();
        let back = map_h(&inv, pts[2]);
        assert!((back.0 - 325.0).abs() < 1e-6 && (back.1 - 250.0).abs() < 1e-6);
    }
}
