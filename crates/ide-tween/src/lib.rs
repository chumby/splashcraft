//! Tween interpolation (PLAN §4 `ide-tween`).
//!
//! Classic tweens: legacy 5.5 interpolates an instance between two keyframes by decomposing each
//! matrix into scale, skew and rotation, interpolating those and the position of the instance's
//! transformation point, then rebuilding the matrix. Measured against the per-frame placements
//! legacy 5.5 publishes (`splashcraft-cli tween-check`).

use std::f64::consts::{PI, TAU};

pub mod ease;
pub mod filters;
pub mod motion;
pub mod xfl;

/// An affine transform; translation in pixels, as in XFL.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub fn from_array([a, b, c, d, tx, ty]: [f64; 6]) -> Self {
        Self { a, b, c, d, tx, ty }
    }

    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.tx,
            self.b * x + self.d * y + self.ty,
        )
    }
}

/// A matrix's linear part as legacy 5.5's Transform panel shows it: scales and skews (radians).
/// Rotation is a skew where `skew_x == skew_y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parts {
    pub scale_x: f64,
    pub scale_y: f64,
    pub skew_x: f64,
    pub skew_y: f64,
}

pub fn decompose(m: &Affine) -> Parts {
    Parts {
        scale_x: m.a.hypot(m.b),
        scale_y: m.c.hypot(m.d),
        skew_x: (-m.c).atan2(m.d),
        skew_y: m.b.atan2(m.a),
    }
}

pub fn compose(p: &Parts) -> (f64, f64, f64, f64) {
    (
        p.scale_x * p.skew_y.cos(),
        p.scale_x * p.skew_y.sin(),
        -p.scale_y * p.skew_x.sin(),
        p.scale_y * p.skew_x.cos(),
    )
}

/// A classic tween's Rotate setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rotate {
    /// The shorter way round.
    #[default]
    Auto,
    /// "None": it keeps the first keyframe's turn and skew.
    None,
    /// Clockwise, `n` extra turns.
    Clockwise(u32),
    /// Counter-clockwise, `n` extra turns.
    CounterClockwise(u32),
}

impl Rotate {
    pub fn from_xfl(rotate: Option<&str>, times: Option<u32>) -> Self {
        let n = times.unwrap_or(0);
        match rotate {
            Some("clockwise") => Self::Clockwise(n),
            Some("counter-clockwise") => Self::CounterClockwise(n),
            Some("none") => Self::None,
            _ => Self::Auto,
        }
    }
}

/// What a classic tween's custom ease curve applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Position,
    Rotation,
    Scale,
    Color,
    Filters,
}

/// A classic tween's custom eases (`hasCustomEase`): one curve for everything
/// (`useSingleEaseCurve`) or one per group. A curve is Bézier points, 3n + 1 of them, from
/// (0, 0) to (1, 1); a missing or malformed one is linear.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CustomEase {
    pub position: Vec<(f64, f64)>,
    pub rotation: Vec<(f64, f64)>,
    pub scale: Vec<(f64, f64)>,
    pub color: Vec<(f64, f64)>,
    pub filters: Vec<(f64, f64)>,
}

impl CustomEase {
    /// From a frame's curves by target ("all", "position", …), as legacy 5.5 publishes them: with
    /// `single`, "all" for every group; otherwise each group's own.
    pub fn from_curves(curves: &[(String, Vec<(f64, f64)>)], single: bool) -> Self {
        let get = |t: &str| {
            let t = if single { "all" } else { t };
            curves
                .iter()
                .find(|(n, _)| n == t)
                .map(|(_, p)| p.clone())
                .unwrap_or_default()
        };
        Self {
            position: get("position"),
            rotation: get("rotation"),
            scale: get("scale"),
            color: get("color"),
            filters: get("filters"),
        }
    }

    /// The eased fraction for `group` at time `t` (0–1).
    pub fn at(&self, group: Group, t: f64) -> f64 {
        let c = match group {
            Group::Position => &self.position,
            Group::Rotation => &self.rotation,
            Group::Scale => &self.scale,
            Group::Color => &self.color,
            Group::Filters => &self.filters,
        };
        bezier_ease(c, t)
    }
}

/// A custom ease curve's value at time `t`: the curve's y where its x is `t` (as legacy 5.5
/// publishes classic tweens with one, within a twip). The piece holding `t` is solved for x by
/// bisection.
pub fn bezier_ease(points: &[(f64, f64)], t: f64) -> f64 {
    if points.len() < 4 || !(points.len() - 1).is_multiple_of(3) {
        return t;
    }
    let t = t.clamp(0.0, 1.0);
    let n = (points.len() - 1) / 3;
    let i = (0..n).find(|&i| t <= points[3 * i + 3].0).unwrap_or(n - 1);
    let p = &points[3 * i..3 * i + 4];
    let at = |u: f64, k: fn(&(f64, f64)) -> f64| {
        let v = 1.0 - u;
        v * v * v * k(&p[0])
            + 3.0 * v * v * u * k(&p[1])
            + 3.0 * v * u * u * k(&p[2])
            + u * u * u * k(&p[3])
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..50 {
        let m = (lo + hi) / 2.0;
        if at(m, |q| q.0) < t {
            lo = m;
        } else {
            hi = m;
        }
    }
    at((lo + hi) / 2.0, |q| q.1)
}

/// The settings of a classic tween keyframe.
#[derive(Debug, Clone, PartialEq)]
pub struct Classic {
    pub rotate: Rotate,
    /// Tween scale (`motionTweenScale`; on unless turned off).
    pub scale: bool,
    /// The XFL `acceleration`, −100 … 100. Positive values start slowly: the sign is the opposite
    /// of the Ease field in legacy 5.5's Properties panel (measured on published SWFs).
    pub ease: i32,
    /// Custom eases (`hasCustomEase`), used in place of `ease`.
    pub custom: Option<CustomEase>,
    /// Orient to path: along a guide, the turn relative to the path's direction is what
    /// goes from one keyframe's to the other's.
    pub orient: bool,
}

impl Default for Classic {
    fn default() -> Self {
        Self {
            rotate: Rotate::Auto,
            scale: true,
            ease: 0,
            custom: None,
            orient: false,
        }
    }
}

impl Classic {
    /// The eased fraction for `group` at time `t`.
    pub fn k(&self, group: Group, t: f64) -> f64 {
        match &self.custom {
            Some(c) => c.at(group, t),
            None => ease(t, self.ease),
        }
    }
}

/// Legacy 5.5's classic ease, quadratic: `t − a·t·(1 − t)` with `a` = acceleration / 100, so 100
/// gives `t²` (ease in) and −100 gives `2t − t²` (ease out).
pub fn ease(t: f64, acceleration: i32) -> f64 {
    let a = f64::from(acceleration.clamp(-100, 100)) / 100.0;
    t - a * t * (1.0 - t)
}

/// The angle from `a0` to `a1` the tween turns through.
fn turn(a0: f64, a1: f64, rotate: Rotate) -> f64 {
    let mut d = (a1 - a0).rem_euclid(TAU); // 0 ≤ d < 2π, clockwise on screen
    match rotate {
        Rotate::None => 0.0,
        Rotate::Auto => {
            if d > PI {
                d -= TAU;
            }
            d
        }
        Rotate::Clockwise(n) => d + TAU * f64::from(n),
        Rotate::CounterClockwise(n) => {
            if d > 0.0 {
                d -= TAU;
            }
            d - TAU * f64::from(n)
        }
    }
}

/// The matrix of a classic-tweened instance at `t` (0 at the start keyframe, 1 at the end;
/// uneased). `pivots` are the keyframes' instances' transformation points in their own
/// coordinates; what goes in a straight line is where each has its own.
pub fn classic(
    start: &Affine,
    end: &Affine,
    pivots: [(f64, f64); 2],
    t: f64,
    s: &Classic,
) -> Affine {
    along(start, end, pivots, t, s, None)
}

/// [`classic`], turned from `path.0` to `path.1` more, and at `t` by `path.2` (radians).
fn along(
    start: &Affine,
    end: &Affine,
    [pivot, end_pivot]: [(f64, f64); 2],
    t: f64,
    s: &Classic,
    path: Option<(f64, f64, f64)>,
) -> Affine {
    let (kp, kr, ks) = (
        s.k(Group::Position, t),
        s.k(Group::Rotation, t),
        s.k(Group::Scale, t),
    );
    let (p0, p1) = (decompose(start), decompose(end));
    let lerp = |x: f64, y: f64, k: f64| x + (y - x) * k;
    let (d0, d1, d) = path.unwrap_or_default();
    let skew = |a0: f64, a1: f64| a0 - d0 + turn(a0 - d0, a1 - d1, s.rotate) * kr + d;
    let parts = Parts {
        scale_x: if s.scale {
            lerp(p0.scale_x, p1.scale_x, ks)
        } else {
            p0.scale_x
        },
        scale_y: if s.scale {
            lerp(p0.scale_y, p1.scale_y, ks)
        } else {
            p0.scale_y
        },
        skew_x: skew(p0.skew_x, p1.skew_x),
        skew_y: skew(p0.skew_y, p1.skew_y),
    };
    let (a, b, c, d) = compose(&parts);
    // The transformation point moves in a straight line.
    let (x0, y0) = start.apply(pivot);
    let (x1, y1) = end.apply(end_pivot);
    let (px, py) = (lerp(x0, x1, kp), lerp(y0, y1, kp));
    Affine {
        a,
        b,
        c,
        d,
        tx: px - (a * pivot.0 + c * pivot.1),
        ty: py - (b * pivot.0 + d * pivot.1),
    }
}

/// A motion guide: the stroke a guided classic tween follows, flattened to a polyline (in
/// the parent timeline's pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    points: Vec<(f64, f64)>,
    /// Arc length at each point.
    lengths: Vec<f64>,
    /// The path's direction at the start and the end of each piece between two points.
    directions: Vec<[(f64, f64); 2]>,
}

/// One segment of a guide stroke: start, optional quadratic control point, end.
pub type Segment = ((f64, f64), Option<(f64, f64)>, (f64, f64));

impl Guide {
    /// Chains the stroke's segments into one path: starting from a free end, each step takes
    /// the unused segment that starts or ends where the path is. Strokes that don't touch are
    /// paths of their own.
    pub fn paths(segments: &[Segment]) -> Vec<Self> {
        const EPS: f64 = 0.06; // about a twip
        let near =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < EPS && (a.1 - b.1).abs() < EPS;
        let mut used = vec![false; segments.len()];
        let mut paths = Vec::new();
        while let Some(first) = used.iter().position(|u| !u) {
            // Prefer to start at an end that no other segment touches.
            let degree = |p: (f64, f64)| {
                segments
                    .iter()
                    .enumerate()
                    .filter(|(i, s)| !used[*i] && (near(s.0, p) || near(s.2, p)))
                    .count()
            };
            let start = (0..segments.len())
                .filter(|&i| !used[i])
                .flat_map(|i| [(i, false), (i, true)])
                .find(|&(i, rev)| {
                    let p = if rev { segments[i].2 } else { segments[i].0 };
                    degree(p) == 1
                })
                .unwrap_or((first, false));
            let mut chain: Vec<(f64, f64)> = Vec::new();
            let mut directions = Vec::new();
            let (mut i, mut rev) = start;
            loop {
                used[i] = true;
                let (a, c, b) = segments[i];
                let (a, b) = if rev { (b, a) } else { (a, b) };
                if chain.is_empty() {
                    chain.push(a);
                }
                match c {
                    Some(c) => {
                        const N: u32 = 32;
                        let dir = |t: f64| {
                            let u = 1.0 - t;
                            (
                                u * (c.0 - a.0) + t * (b.0 - c.0),
                                u * (c.1 - a.1) + t * (b.1 - c.1),
                            )
                        };
                        for k in 1..=N {
                            let t = f64::from(k) / f64::from(N);
                            let u = 1.0 - t;
                            directions.push([dir(t - 1.0 / f64::from(N)), dir(t)]);
                            chain.push((
                                u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                                u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
                            ));
                        }
                    }
                    None => {
                        chain.push(b);
                        directions.push([(b.0 - a.0, b.1 - a.1); 2]);
                    }
                }
                // At a junction (strokes split where they cross), continue the way that
                // turns least.
                let dir_in = {
                    let from = c.unwrap_or(a);
                    let from = if from == b { a } else { from };
                    (b.0 - from.0, b.1 - from.1)
                };
                let Some(next) = (0..segments.len())
                    .filter(|&j| !used[j])
                    .filter_map(|j| {
                        let (sa, sc, sb) = segments[j];
                        let (start, other) = if near(sa, b) {
                            (false, sc.unwrap_or(sb))
                        } else if near(sb, b) {
                            (true, sc.unwrap_or(sa))
                        } else {
                            return None;
                        };
                        let d = (other.0 - b.0, other.1 - b.1);
                        let cos = (dir_in.0 * d.0 + dir_in.1 * d.1)
                            / (dir_in.0.hypot(dir_in.1) * d.0.hypot(d.1)).max(1e-12);
                        Some((cos, j, start))
                    })
                    .max_by(|x, y| x.0.total_cmp(&y.0))
                    .map(|(_, j, rev)| (j, rev))
                else {
                    break;
                };
                (i, rev) = next;
            }
            if chain.len() >= 2 {
                paths.push(Guide::from_points(chain, directions));
            }
        }
        paths
    }

    fn from_points(points: Vec<(f64, f64)>, directions: Vec<[(f64, f64); 2]>) -> Self {
        let mut lengths = Vec::with_capacity(points.len());
        let mut total = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                let q = points[i - 1];
                total += (p.0 - q.0).hypot(p.1 - q.1);
            }
            lengths.push(total);
        }
        Self {
            points,
            lengths,
            directions,
        }
    }

    pub fn length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// Whether the path ends where it starts.
    fn closed(&self) -> bool {
        let (a, b) = (self.points[0], self.points[self.points.len() - 1]);
        (a.0 - b.0).hypot(a.1 - b.1) < 0.06
    }

    /// The path's direction (radians) at arc length `s`, going towards its end, or with `back`
    /// towards its start. At a corner it is the direction going on.
    fn direction_at(&self, s: f64, back: bool) -> f64 {
        let i = if back {
            self.lengths.partition_point(|&l| l < s - 1e-9)
        } else {
            self.lengths.partition_point(|&l| l <= s + 1e-9)
        }
        .clamp(1, self.points.len() - 1);
        let (l0, l1) = (self.lengths[i - 1], self.lengths[i]);
        let t = if l1 > l0 {
            ((s - l0) / (l1 - l0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let [a, b] = self.directions[i - 1];
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        if back { (-y).atan2(-x) } else { y.atan2(x) }
    }

    /// The path point nearest `p`: how far it is, and its arc length.
    pub fn nearest(&self, p: (f64, f64)) -> (f64, f64) {
        let mut best = (f64::INFINITY, 0.0);
        for i in 1..self.points.len() {
            let (a, b) = (self.points[i - 1], self.points[i]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = (a.0 + dx * t, a.1 + dy * t);
            let d = (p.0 - q.0).hypot(p.1 - q.1);
            if d < best.0 {
                best = (
                    d,
                    self.lengths[i - 1] + (self.lengths[i] - self.lengths[i - 1]) * t,
                );
            }
        }
        best
    }

    /// The point at arc length `s` (clamped to the path).
    pub fn point_at(&self, s: f64) -> (f64, f64) {
        let s = s.clamp(0.0, self.length());
        let i = self
            .lengths
            .partition_point(|&l| l < s)
            .clamp(1, self.points.len() - 1);
        let (l0, l1) = (self.lengths[i - 1], self.lengths[i]);
        let t = if l1 > l0 { (s - l0) / (l1 - l0) } else { 0.0 };
        let (a, b) = (self.points[i - 1], self.points[i]);
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }
}

/// How near the guide (pixels) both keyframes' transformation points must be for the tween to
/// follow it (3.8 does, 4 doesn't; places are in twips).
pub const GUIDE_REACH: f64 = 4.0 - 0.01;

/// A classic tween along a motion guide: as [`classic`], but the transformation point travels along
/// the guide, the shorter way round a closed one, from the point nearest the first keyframe's to
/// the point nearest the second's. `None`: one of them is further off than [`GUIDE_REACH`] from
/// every one of the `guides`, and the tween doesn't follow any.
pub fn classic_guided(
    start: &Affine,
    end: &Affine,
    pivots: [(f64, f64); 2],
    t: f64,
    s: &Classic,
    guides: &[Guide],
) -> Option<Affine> {
    let (p0, p1) = (start.apply(pivots[0]), end.apply(pivots[1]));
    let (guide, s0, mut s1) = (guides.iter())
        .map(|g| (g, g.nearest(p0), g.nearest(p1)))
        .filter(|(_, (d0, _), (d1, _))| d0.max(*d1) < GUIDE_REACH)
        .min_by(|(_, a, b), (_, c, d)| (a.0 + b.0).total_cmp(&(c.0 + d.0)))
        .map(|(g, a, b)| (g, a.1, b.1))?;
    let len = guide.length();
    let closed = guide.closed();
    if closed && (s1 - s0).abs() > len / 2.0 {
        s1 -= len.copysign(s1 - s0);
    }
    let wrap = |v: f64| if closed { v.rem_euclid(len) } else { v };
    let now = wrap(s0 + (s1 - s0) * s.k(Group::Position, t));
    let path = (s.orient && s0 != s1).then(|| {
        let dir = |v: f64| guide.direction_at(wrap(v), s1 < s0);
        (dir(s0), dir(s1), dir(now))
    });
    let mut m = along(start, end, pivots, t, s, path);
    let (to, from) = (guide.point_at(now), m.apply(pivots[0]));
    m.tx += to.0 - from.0;
    m.ty += to.1 - from.1;
    Some(m)
}

/// Linear interpolation of colour-transform terms (multipliers and offsets) by the eased
/// fraction `k`.
pub fn lerp_color(start: &[f64; 8], end: &[f64; 8], k: f64) -> [f64; 8] {
    std::array::from_fn(|i| start[i] + (end[i] - start[i]) * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Custom eases against legacy 5.5's publishes: the x positions (twips) of a 20-frame classic
    /// tween from 3000 to 7000 with one curve (pub_single) and with a two-piece position curve
    /// (pub_multi), within 2 twips.
    #[test]
    fn custom_ease_as_legacy_publishes() {
        let single = [(0.0, 0.0), (0.6, 0.0), (0.9, 0.4), (1.0, 1.0)];
        let multi = [
            (0.0, 0.0),
            (0.1, 0.8),
            (0.2, 0.5),
            (0.5, 0.5),
            (0.8, 0.5),
            (0.9, 0.2),
            (1.0, 1.0),
        ];
        let swf_single = [
            3000, 3004, 3017, 3040, 3073, 3117, 3173, 3245, 3333, 3437, 3560, 3706, 3880, 4086,
            4331, 4627, 4989, 5448, 6060, 7000,
        ];
        let swf_multi = [
            3000, 4288, 4926, 5170, 5220, 5188, 5130, 5071, 5028, 5002, 4997, 4973, 4930, 4871,
            4812, 4781, 4832, 5075, 5711, 7000,
        ];
        for (curve, swf) in [(&single[..], swf_single), (&multi[..], swf_multi)] {
            for (k, &x) in swf.iter().enumerate() {
                let ours = 3000.0 + 4000.0 * bezier_ease(curve, k as f64 / 19.0);
                assert!(
                    (ours - f64::from(x)).abs() <= 2.0,
                    "frame {k}: {ours} vs {x}"
                );
            }
        }
        // Malformed curves are linear.
        assert_eq!(bezier_ease(&[(0.0, 0.0), (1.0, 1.0)], 0.3), 0.3);
    }

    fn close(a: &Affine, b: &Affine) -> bool {
        [
            a.a - b.a,
            a.b - b.b,
            a.c - b.c,
            a.d - b.d,
            a.tx - b.tx,
            a.ty - b.ty,
        ]
        .iter()
        .all(|v| v.abs() < 1e-9)
    }

    #[test]
    fn endpoints_and_midpoint() {
        let s = Affine::IDENTITY;
        let e = Affine {
            a: 2.0,
            d: 2.0,
            tx: 100.0,
            ..Affine::IDENTITY
        };
        let c = Classic::default();
        assert!(close(&classic(&s, &e, [(0.0, 0.0); 2], 0.0, &c), &s));
        assert!(close(&classic(&s, &e, [(0.0, 0.0); 2], 1.0, &c), &e));
        let m = classic(&s, &e, [(0.0, 0.0); 2], 0.5, &c);
        assert!((m.a - 1.5).abs() < 1e-9 && (m.tx - 50.0).abs() < 1e-9);
    }

    #[test]
    fn rotation_takes_the_short_way_unless_told() {
        let r = |deg: f64| {
            let t = deg.to_radians();
            Affine {
                a: t.cos(),
                b: t.sin(),
                c: -t.sin(),
                d: t.cos(),
                ..Affine::IDENTITY
            }
        };
        let (s, e) = (r(10.0), r(350.0));
        let auto = classic(&s, &e, [(0.0, 0.0); 2], 0.5, &Classic::default());
        assert!((decompose(&auto).skew_y.to_degrees() - 0.0).abs() < 1e-6);
        let cw = Classic {
            rotate: Rotate::Clockwise(1),
            ..Classic::default()
        };
        let m = classic(&s, &e, [(0.0, 0.0); 2], 0.5, &cw);
        // 10° + (340° + 360°) / 2 = 360°.
        let deg = decompose(&m).skew_y.to_degrees().rem_euclid(360.0);
        assert!(deg.min(360.0 - deg) < 1e-6, "{deg}");
    }

    #[test]
    fn pivot_stays_on_its_line() {
        // Scaling about a pivot at (10, 10): the pivot doesn't move.
        let s = Affine::IDENTITY;
        let e = Affine {
            a: 3.0,
            d: 3.0,
            tx: -20.0,
            ty: -20.0,
            ..Affine::IDENTITY
        };
        let m = classic(&s, &e, [(10.0, 10.0); 2], 0.3, &Classic::default());
        let p = m.apply((10.0, 10.0));
        assert!((p.0 - 10.0).abs() < 1e-9 && (p.1 - 10.0).abs() < 1e-9);
    }

    #[test]
    fn guide_follows_the_path() {
        // An L-shaped path: right 100, then down 100, given out of order and reversed.
        let g = Guide::paths(&[
            ((100.0, 100.0), None, (100.0, 0.0)),
            ((0.0, 0.0), None, (100.0, 0.0)),
        ]);
        assert_eq!(g.len(), 1);
        assert!((g[0].length() - 200.0).abs() < 1e-9);
        let s = Affine::IDENTITY;
        let e = Affine {
            tx: 100.0,
            ty: 100.0,
            ..Affine::IDENTITY
        };
        let m = classic_guided(&s, &e, [(0.0, 0.0); 2], 0.5, &Classic::default(), &g).unwrap();
        assert!((m.tx - 100.0).abs() < 1e-6 && m.ty.abs() < 1e-6, "{m:?}");
    }

    #[test]
    fn ease_curve() {
        assert_eq!(ease(0.5, 0), 0.5);
        assert_eq!(ease(0.5, 100), 0.25);
        assert_eq!(ease(0.5, -100), 0.75);
    }
}
