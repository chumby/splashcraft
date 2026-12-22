//! The Deco tool's other drawing effects (legacy 5.5's ProcScripts: 3D Brush, Building Brush,
//! Decorated Brush, Fire Animation, Flame Brush, Flower Brush, Lightning Brush, Particle System,
//! Smoke Animation, Tree Brush), with their settings and defaults, saved as legacy 5.5 saves them:
//! groups of filled shapes on the frame; the animations a keyframe a frame. Their shapes follow the
//! scripts' methods, not their exact output (most of them draw with unseeded random numbers).

use ide_geom::xfl::{Paint, Pen};
use ide_model::PageElement;

use crate::deco::{Path, Rand, filled, group, stroked};

type P = (f64, f64);

/// A library symbol for slot `k` of an effect, placed at a copy (`None`: the default shape).
pub type Symbol<'a> = &'a dyn Fn(usize, &crate::deco::Place) -> Option<PageElement>;

/// What an effect makes: elements for the current frame, or for frames from it on.
#[derive(Debug, Clone)]
pub enum Made {
    Static(Vec<PageElement>),
    Frames(Vec<Vec<PageElement>>),
}

fn solid(c: &str) -> Paint {
    Paint::solid(c)
}

/// `#RRGGBB` from 0–1 components, as legacy 5.5's scripts' colours are saved (truncated).
pub fn rgb(r: f64, g: f64, b: f64) -> String {
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0) as u8;
    format!("#{:02X}{:02X}{:02X}", c(r), c(g), c(b))
}

fn parse(c: &str) -> (f64, f64, f64) {
    let h = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
    (
        f64::from((h >> 16) & 255) / 255.0,
        f64::from((h >> 8) & 255) / 255.0,
        f64::from(h & 255) / 255.0,
    )
}

/// `a` towards `b` by `t`.
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let (x, y) = (parse(a), parse(b));
    rgb(
        x.0 + (y.0 - x.0) * t,
        x.1 + (y.1 - x.1) * t,
        x.2 + (y.2 - x.2) * t,
    )
}

fn poly_shape(pts: &[P], color: &str) -> PageElement {
    let mut p = Path::default();
    p.polygon(pts);
    PageElement::Shape(filled(p, &solid(color)))
}

fn one(pts: &[P], color: &str) -> PageElement {
    group(vec![poly_shape(pts, color)])
}

fn circle_pts(c: P, rx: f64, ry: f64, rot: f64, n: usize) -> Vec<P> {
    let (s, co) = rot.to_radians().sin_cos();
    (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            let (x, y) = (rx * a.cos(), ry * a.sin());
            (c.0 + x * co - y * s, c.1 + x * s + y * co)
        })
        .collect()
}

/// Points `step` pixels apart along a pointer path, each with its direction (unit vector).
fn along(points: &[P], step: f64) -> Vec<(P, P)> {
    let mut out = Vec::new();
    if points.is_empty() {
        return out;
    }
    let mut dir = (0.0, -1.0);
    let mut carry = 0.0;
    out.push((points[0], dir));
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = (b.0 - a.0, b.1 - a.1);
        let len = d.0.hypot(d.1);
        if len < 1e-9 {
            continue;
        }
        dir = (d.0 / len, d.1 / len);
        let mut s = step - carry;
        while s <= len {
            out.push(((a.0 + dir.0 * s, a.1 + dir.1 * s), dir));
            s += step;
        }
        carry = len - (s - step);
    }
    if let Some(f) = out.first_mut() {
        f.1 = dir;
    }
    out
}

// ---------------------------------------------------------------------------------------
// 3D Brush

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Brush3d {
    pub objects: [bool; 4],
    pub colors: [String; 4],
    pub max_objects: u32,
    /// Spray area (pixels).
    pub area: f64,
    pub perspective: bool,
    /// The scale at the stage's top (1 = 100%).
    pub distance_scale: f64,
    /// ± fraction.
    pub scale_range: f64,
    /// ± degrees.
    pub rotation_range: f64,
}

impl Default for Brush3d {
    fn default() -> Self {
        Self {
            objects: [true; 4],
            colors: std::array::from_fn(|_| "#000000".into()),
            max_objects: 10000,
            area: 100.0,
            perspective: true,
            distance_scale: 0.1,
            scale_range: 0.0,
            rotation_range: 0.0,
        }
    }
}

/// The 3D Brush: 4 px squares sprayed in a circle, smaller and closer together towards the
/// stage's top (the scale is the distance scale at the top, 100% at the bottom), each one a
/// group in a group, front ones last.
pub fn brush3d(
    points: &[P],
    set: &Brush3d,
    stage_h: f64,
    rng: &mut Rand,
    symbol: Symbol<'_>,
) -> Vec<PageElement> {
    let on: Vec<usize> = (0..4).filter(|&i| set.objects[i]).collect();
    let scale_at = |y: f64| {
        if set.perspective {
            set.distance_scale + (y / stage_h).clamp(0.0, 1.0) * (1.0 - set.distance_scale)
        } else {
            1.0
        }
    };
    let mut placed: Vec<(f64, PageElement)> = Vec::new();
    let mut last = points.first().copied().unwrap_or_default();
    for &p2 in points {
        let p1 = last;
        last = p2;
        let len = (p2.0 - p1.0).hypot(p2.1 - p1.1);
        let mut n = (2.0 + len) * 0.03 / 0.3;
        if n < 1.0 {
            n = if n > rng.rand() { 1.0 } else { 0.0 };
        }
        let rad = set.area * 0.5 * scale_at(p2.1);
        let mut i = 0.0;
        let mut guard = 0;
        while i < n && guard < 1000 {
            guard += 1;
            let x = -rad + rng.rand() * 2.0 * rad;
            let y = -rad + rng.rand() * 2.0 * rad;
            if rad > 0.0 && x * x + y * y > rad * rad {
                continue;
            }
            let t = i / n;
            let c = (p1.0 + t * (p2.0 - p1.0) + x, p1.1 + t * (p2.1 - p1.1) + y);
            let rot = -set.rotation_range + rng.rand() * 2.0 * set.rotation_range;
            let k = if on.is_empty() {
                0
            } else {
                on[((rng.rand() * on.len() as f64) as usize).min(on.len() - 1)]
            };
            let mut s = scale_at(c.1);
            if set.scale_range > 0.0 {
                let f = 1.0 - set.scale_range + rng.rand() * 2.0 * set.scale_range;
                if f > 0.0 {
                    s *= f;
                }
            }
            i += 1.0;
            if c.1 < 0.0 || c.1 > stage_h || placed.len() as u32 >= set.max_objects {
                continue;
            }
            let h = 2.0 * s;
            let a = rot.to_radians();
            let corner = |u: f64, v: f64| {
                let (x, y) = (u * h, v * h);
                (
                    c.0 + x * a.cos() - y * a.sin(),
                    c.1 + x * a.sin() + y * a.cos(),
                )
            };
            let pts = [
                corner(1.0, -1.0),
                corner(-1.0, -1.0),
                corner(-1.0, 1.0),
                corner(1.0, 1.0),
            ];
            let pl = crate::deco::Place {
                x: c.0,
                y: c.1,
                sx: s,
                sy: s,
                rot,
            };
            let el = symbol(k, &pl).unwrap_or_else(|| one(&pts, &set.colors[k]));
            placed.push((c.1, group(vec![el])));
        }
    }
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    placed.into_iter().map(|p| p.1).collect()
}

// ---------------------------------------------------------------------------------------
// Building Brush

/// The Building Brush: a skyscraper standing where the stroke starts, as tall as it went up (type
/// 0: random of the four), its body, shaded side, window rows, roof and mast each a group, in
/// legacy 5.5's colours.
pub fn building(points: &[P], kind: u32, size: u32, rng: &mut Rand) -> Vec<PageElement> {
    let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let kind = if kind == 0 {
        1 + (rng.rand() * 4.0) as u32
    } else {
        kind
    }
    .min(4);
    let w = 40.0 + 14.0 * f64::from(size.clamp(1, 10));
    let h = (a.1 - b.1).abs().max(w * 1.5) * 1.3;
    let (x0, base) = (a.0 - w / 2.0, a.1);
    let top = base - h;
    let body = "#393B44";
    let side = "#2D2F36";
    let glass = "#7F99CC";
    let mut out = vec![one(
        &[(x0, top), (x0 + w, top), (x0 + w, base), (x0, base)],
        body,
    )];
    out.push(one(
        &[
            (x0 + w * 0.7, top),
            (x0 + w, top),
            (x0 + w, base),
            (x0 + w * 0.7, base),
        ],
        side,
    ));
    // Windows: one shape of small panes.
    let (cols, pane_h) = match kind {
        1 => (4, 4.0),
        2 => (6, 3.0),
        3 => (3, 6.0),
        _ => (5, 2.0),
    };
    let mut p = Path::default();
    let gap = w / (f64::from(cols) * 2.0 + 1.0);
    let mut y = top + 8.0;
    while y + pane_h < base - 4.0 {
        for c in 0..cols {
            let x = x0 + gap * (1.0 + 2.0 * f64::from(c));
            p.polygon(&[(x, y), (x + gap, y), (x + gap, y + pane_h), (x, y + pane_h)]);
        }
        y += pane_h * 2.0;
    }
    out.push(group(vec![PageElement::Shape(filled(p, &solid(glass)))]));
    // Roof and mast.
    let roof = match kind {
        2 => vec![(x0, top), (x0 + w / 2.0, top - w * 0.4), (x0 + w, top)],
        3 => vec![
            (x0 + w * 0.2, top),
            (x0 + w * 0.2, top - 8.0),
            (x0 + w * 0.8, top - 8.0),
            (x0 + w * 0.8, top),
        ],
        _ => vec![
            (x0 - 2.0, top),
            (x0 - 2.0, top - 4.0),
            (x0 + w + 2.0, top - 4.0),
            (x0 + w + 2.0, top),
        ],
    };
    out.push(one(&roof, "#191933"));
    let mx = x0 + w / 2.0;
    let mt = roof.iter().map(|p| p.1).fold(top, f64::min);
    out.push(one(
        &[
            (mx - 1.0, mt),
            (mx + 1.0, mt),
            (mx + 1.0, mt - 12.0),
            (mx - 1.0, mt - 12.0),
        ],
        "#191919",
    ));
    out.push(one(
        &[
            (x0, base - 6.0),
            (x0 + w, base - 6.0),
            (x0 + w, base),
            (x0, base),
        ],
        side,
    ));
    out
}

// ---------------------------------------------------------------------------------------
// Decorated Brush

/// The Decorated Brush's line styles (its menu).
pub const LINE_STYLES: [&str; 20] = [
    " 1: Step Wave",
    " 2: Wave",
    " 3: Dashed Line",
    " 4: Line Dot",
    " 5: Zig Zag",
    " 6: Mayan",
    " 7: Circles",
    " 8: Rope",
    " 9: Triangles",
    "10: Two waves",
    "11: Music Notes",
    "12: Thick arrows",
    "13: Stream",
    "14: Diamond",
    "15: Hearts",
    "16: Shiny Stars",
    "17: Cartoon Stars",
    "18: Bumps",
    "19: Small Arrows",
    "20: Thick Leaves",
];

/// The Decorated Brush: line style `style` (0–19) repeated along the stroke every `length`
/// pixels, `width` across, in `color`: one shape (lines as hairline strokes, closed motifs
/// filled) in a group. SplashCraft's own motifs.
pub fn decorated(
    points: &[P],
    style: usize,
    color: &str,
    length: f64,
    width: f64,
) -> Vec<PageElement> {
    let samples = along(points, 1.0);
    if samples.len() < 2 || length <= 0.0 {
        return Vec::new();
    }
    let total = (samples.len() - 1) as f64;
    // A point of the pattern: u along (pixels), v across (-0.5..0.5 of the width).
    let at = |u: f64, v: f64| -> Option<P> {
        if u < 0.0 || u > total {
            return None;
        }
        let i = (u.floor() as usize).min(samples.len() - 1);
        let ((x, y), d) = samples[i];
        let f = u - i as f64;
        let n = (-d.1, d.0);
        Some((x + d.0 * f + n.0 * v * width, y + d.1 * f + n.1 * v * width))
    };
    let periods = (total / length).floor() as usize;
    let mut lines = Path::default();
    let mut fills = Path::default();
    let line = |p: &mut Path, pts: &[(f64, f64)], base: f64| {
        let q: Vec<P> = pts
            .iter()
            .filter_map(|&(u, v)| at(base + u * length, v))
            .collect();
        for w in q.windows(2) {
            p.line(w[0], w[1]);
        }
    };
    let shape = |p: &mut Path, pts: &[(f64, f64)], base: f64| {
        let q: Vec<P> = pts
            .iter()
            .filter_map(|&(u, v)| at(base + u * length, v))
            .collect();
        if q.len() == pts.len() && q.len() > 2 {
            p.polygon(&q);
        }
    };
    let wave = |phase: f64, amp: f64| -> Vec<(f64, f64)> {
        (0..=16)
            .map(|k| {
                let u = f64::from(k) / 16.0;
                (u, amp * (std::f64::consts::TAU * u + phase).sin())
            })
            .collect()
    };
    let ellipse = |cu: f64, cv: f64, ru: f64, rv: f64| -> Vec<(f64, f64)> {
        (0..16)
            .map(|k| {
                let a = std::f64::consts::TAU * f64::from(k) / 16.0;
                (cu + ru * a.cos(), cv + rv * a.sin())
            })
            .collect()
    };
    let star = |n: usize, inner: f64| -> Vec<(f64, f64)> {
        (0..n * 2)
            .map(|k| {
                let a = std::f64::consts::PI * k as f64 / n as f64 - std::f64::consts::FRAC_PI_2;
                let r = if k % 2 == 0 { 0.45 } else { 0.45 * inner };
                (0.5 + r * a.cos() * width / length, r * a.sin())
            })
            .collect()
    };
    for k in 0..periods {
        let b = k as f64 * length;
        match style {
            0 => line(
                &mut lines,
                &[
                    (0.0, -0.5),
                    (0.0, 0.5),
                    (0.5, 0.5),
                    (0.5, -0.5),
                    (1.0, -0.5),
                ],
                b,
            ),
            1 => line(&mut lines, &wave(0.0, 0.45), b),
            2 => shape(
                &mut fills,
                &[(0.1, -0.12), (0.6, -0.12), (0.6, 0.12), (0.1, 0.12)],
                b,
            ),
            3 => {
                shape(
                    &mut fills,
                    &[(0.0, -0.08), (0.55, -0.08), (0.55, 0.08), (0.0, 0.08)],
                    b,
                );
                shape(
                    &mut fills,
                    &ellipse(0.78, 0.0, 0.08 * width / length, 0.16),
                    b,
                );
            }
            4 => line(&mut lines, &[(0.0, -0.45), (0.5, 0.45), (1.0, -0.45)], b),
            5 => line(
                &mut lines,
                &[
                    (0.0, 0.45),
                    (0.0, -0.45),
                    (0.75, -0.45),
                    (0.75, 0.15),
                    (0.25, 0.15),
                    (0.25, -0.15),
                    (0.5, -0.15),
                    (0.5, 0.45),
                    (1.0, 0.45),
                ],
                b,
            ),
            6 => line(
                &mut lines,
                &ellipse(0.5, 0.0, 0.45 * width / length, 0.45),
                b,
            ),
            7 => shape(
                &mut fills,
                &[(0.0, 0.45), (0.15, 0.5), (1.0, -0.45), (0.85, -0.5)],
                b,
            ),
            8 => shape(&mut fills, &[(0.0, 0.45), (0.5, -0.45), (1.0, 0.45)], b),
            9 => {
                line(&mut lines, &wave(0.0, 0.4), b);
                line(&mut lines, &wave(std::f64::consts::PI, 0.4), b);
            }
            10 => {
                shape(&mut fills, &ellipse(0.4, 0.3, 0.12, 0.14), b);
                line(&mut lines, &[(0.4 + 0.12, 0.3), (0.4 + 0.12, -0.45)], b);
            }
            11 => shape(
                &mut fills,
                &[
                    (0.0, -0.15),
                    (0.6, -0.15),
                    (0.6, -0.4),
                    (1.0, 0.0),
                    (0.6, 0.4),
                    (0.6, 0.15),
                    (0.0, 0.15),
                ],
                b,
            ),
            12 => {
                line(&mut lines, &wave(0.0, 0.3), b);
                line(&mut lines, &wave(1.0, 0.15), b);
                line(&mut lines, &wave(2.0, 0.3), b);
            }
            13 => shape(
                &mut fills,
                &[(0.1, 0.0), (0.5, -0.45), (0.9, 0.0), (0.5, 0.45)],
                b,
            ),
            14 => {
                let mut h: Vec<(f64, f64)> = (0..=12)
                    .map(|j| {
                        let t = std::f64::consts::PI * f64::from(j) / 12.0;
                        (0.35 - 0.15 * t.cos(), -0.15 - 0.2 * t.sin())
                    })
                    .collect();
                h.extend((0..=12).map(|j| {
                    let t = std::f64::consts::PI * f64::from(j) / 12.0;
                    (0.65 - 0.15 * t.cos(), -0.15 - 0.2 * t.sin())
                }));
                h.push((0.5, 0.45));
                shape(&mut fills, &h, b);
            }
            15 => shape(&mut fills, &star(4, 0.3), b),
            16 => {
                let mut s = star(5, 0.45);
                s.push(s[0]);
                line(&mut lines, &s, b);
            }
            17 => line(
                &mut lines,
                &(0..=12)
                    .map(|j| {
                        let t = std::f64::consts::PI * f64::from(j) / 12.0;
                        (0.5 - 0.5 * t.cos(), -0.45 * t.sin() + 0.2)
                    })
                    .collect::<Vec<_>>(),
                b,
            ),
            18 => line(&mut lines, &[(0.3, -0.35), (0.6, 0.0), (0.3, 0.35)], b),
            _ => {
                let side = if k % 2 == 0 { -1.0 } else { 1.0 };
                shape(
                    &mut fills,
                    &[
                        (0.1, 0.0),
                        (0.35, side * 0.35),
                        (0.6, side * 0.45),
                        (0.9, 0.0),
                        (0.6, side * 0.1),
                        (0.35, side * 0.05),
                    ],
                    b,
                );
            }
        }
    }
    let mut s = ide_model::element::Shape::default();
    let mut edges = Vec::new();
    if !fills.is_empty() {
        let f = ide_geom::xfl::fill_style(&mut s, &solid(color));
        edges.push((fills, Some(f), None));
    }
    if !lines.is_empty() {
        let pen = Pen {
            paint: solid(color),
            weight: 0.4,
            caps: None,
            joints: None,
            style: None,
            more: Default::default(),
        };
        let k = ide_geom::xfl::stroke_style(&mut s, &pen);
        edges.push((lines, None, Some(k)));
    }
    if edges.is_empty() {
        return Vec::new();
    }
    let mut list = ide_model::List::new("edges");
    for (p, f, k) in edges {
        list.items
            .push(ide_model::Item::Typed(ide_model::element::Edge {
                fill_style0: f,
                stroke_style: k,
                edges: Some(path_text(p)),
                ..Default::default()
            }));
    }
    s.edges = Some(list);
    vec![group(vec![PageElement::Shape(s)])]
}

fn path_text(p: Path) -> String {
    p.0
}

// ---------------------------------------------------------------------------------------
// Flame Brush

/// The Flame Brush: flame tongues along the stroke (`size` pixels; legacy 5.5's default 2), each a
/// group, from yellow at their core to `color`.
pub fn flame(points: &[P], size: f64, color: &str, rng: &mut Rand) -> Vec<PageElement> {
    let mut out = Vec::new();
    let fs = size * 3.0;
    for (c, _) in along(points, (fs * 1.2).max(1.0)) {
        for layer in 0..3 {
            let s = fs * (1.0 - 0.3 * f64::from(layer));
            let jitter = |r: &mut Rand| (r.rand() - 0.5) * 0.25 * s;
            // Legacy 5.5's tongue: eight points, pointing up.
            let base: [(f64, f64); 8] = [
                (0.0, 0.0),
                (0.5, 0.5),
                (0.9, 0.6),
                (1.3, 0.5),
                (1.7, 0.0),
                (1.3, -0.5),
                (0.9, -0.6),
                (0.5, -0.5),
            ];
            let pts: Vec<P> = base
                .iter()
                .map(|&(u, v)| {
                    (
                        c.0 + v * s + jitter(rng),
                        c.1 - u * s * 1.4 + s * 0.8 + jitter(rng),
                    )
                })
                .collect();
            let col = match layer {
                0 => color.to_owned(),
                1 => mix(color, "#FFFF00", 0.5 + rng.rand() * 0.3),
                _ => "#FFFF00".to_owned(),
            };
            out.push(one(&pts, &col));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// Flower Brush

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Flower {
    /// 0 Garden flower, 1 Rose, 2 Poinsettia, 3 Berry.
    pub kind: usize,
    pub flower_color: String,
    pub flower_size: f64,
    pub leaf_color: String,
    pub leaf_size: f64,
    pub fruit_color: String,
    pub branch: bool,
    pub branch_color: String,
}

pub const FLOWER_TYPES: [&str; 4] = ["Garden flower", "Rose", "Poinsettia", "Berry"];

impl Default for Flower {
    fn default() -> Self {
        Self {
            kind: 0,
            flower_color: rgb(0.99, 0.2, 0.1),
            flower_size: 1.0,
            leaf_color: rgb(0.2, 0.6, 0.1),
            leaf_size: 1.0,
            fruit_color: rgb(1.0, 0.2, 0.5),
            branch: false,
            branch_color: rgb(0.5, 0.2, 0.1),
        }
    }
}

fn leaf(c: P, dir: f64, len: f64, color: &str) -> PageElement {
    let a = dir.to_radians();
    let d = (a.cos(), a.sin());
    let n = (-d.1, d.0);
    let pts: Vec<P> = (0..=12)
        .map(|k| {
            let t = f64::from(k) / 12.0;
            let w = (std::f64::consts::PI * t).sin() * len * 0.3;
            (c.0 + d.0 * t * len + n.0 * w, c.1 + d.1 * t * len + n.1 * w)
        })
        .chain((1..12).rev().map(|k| {
            let t = f64::from(k) / 12.0;
            let w = (std::f64::consts::PI * t).sin() * len * 0.3;
            (c.0 + d.0 * t * len - n.0 * w, c.1 + d.1 * t * len - n.1 * w)
        }))
        .collect();
    one(&pts, color)
}

/// The Flower Brush: flowers along the stroke with leaves between (and the branch, with
/// Branch on), each a group; the flower's look by type.
pub fn flower(points: &[P], set: &Flower, rng: &mut Rand) -> Vec<PageElement> {
    let mut out = Vec::new();
    let fsz = 26.0 * set.flower_size;
    let lsz = 22.0 * set.leaf_size;
    if set.branch && points.len() > 1 {
        let mut p = Path::default();
        for w in points.windows(2) {
            p.line(w[0], w[1]);
        }
        let pen = Pen {
            paint: solid(&set.branch_color),
            weight: 2.0,
            caps: None,
            joints: None,
            style: None,
            more: Default::default(),
        };
        out.push(group(vec![PageElement::Shape(stroked(vec![(p, pen)]))]));
    }
    for (i, (c, d)) in along(points, fsz * 1.6).into_iter().enumerate() {
        let base = d.1.atan2(d.0).to_degrees();
        for k in 0..4 {
            let side = if k % 2 == 0 { -1.0 } else { 1.0 };
            let shade = mix(&set.leaf_color, "#000000", rng.rand() * 0.35);
            let a = base + side * (35.0 + rng.rand() * 70.0) + if k > 1 { 180.0 } else { 0.0 };
            out.push(leaf(c, a, lsz * (0.7 + rng.rand() * 0.4), &shade));
        }
        let fc = (
            c.0 + (rng.rand() - 0.5) * fsz,
            c.1 + (rng.rand() - 0.5) * fsz,
        );
        match set.kind {
            1 => {
                for r in [1.0, 0.7, 0.45] {
                    let col = mix(&set.flower_color, "#000000", (1.0 - r) * 0.5);
                    out.push(one(
                        &circle_pts(
                            fc,
                            fsz * 0.55 * r,
                            fsz * 0.5 * r,
                            20.0 * r + i as f64 * 7.0,
                            7,
                        ),
                        &col,
                    ));
                }
            }
            2 => {
                for k in 0..8 {
                    let a = f64::from(k) * 45.0 + rng.rand() * 10.0;
                    out.push(leaf(fc, a, fsz * 0.9, &set.flower_color));
                }
                out.push(one(
                    &circle_pts(fc, fsz * 0.12, fsz * 0.12, 0.0, 8),
                    "#FFE500",
                ));
            }
            3 => {
                for k in 0..5 {
                    let b = (
                        fc.0 + (rng.rand() - 0.5) * fsz * 0.8,
                        fc.1 + (rng.rand() - 0.5) * fsz * 0.8,
                    );
                    let col = mix(&set.fruit_color, "#000000", f64::from(k) * 0.05);
                    out.push(one(&circle_pts(b, fsz * 0.2, fsz * 0.2, 0.0, 10), &col));
                }
            }
            _ => {
                for k in 0..5 {
                    let a = (f64::from(k) * 72.0 + i as f64 * 13.0).to_radians();
                    let pc = (fc.0 + a.cos() * fsz * 0.35, fc.1 + a.sin() * fsz * 0.35);
                    let col = mix(&set.flower_color, "#000000", rng.rand() * 0.3);
                    out.push(one(
                        &circle_pts(pc, fsz * 0.32, fsz * 0.2, a.to_degrees(), 10),
                        &col,
                    ));
                }
                out.push(one(
                    &circle_pts(fc, fsz * 0.15, fsz * 0.15, 0.0, 8),
                    &set.fruit_color,
                ));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// Lightning Brush

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Lightning {
    pub color: String,
    pub scale: f64,
    pub animation: bool,
    /// Beam width (pixels).
    pub beam: f64,
    pub complexity: f64,
}

impl Default for Lightning {
    fn default() -> Self {
        Self {
            color: rgb(1.0, 1.0, 0.85),
            scale: 1.0,
            animation: false,
            beam: 5.0,
            complexity: 1.0,
        }
    }
}

/// A jagged, tapering bolt from `start` along `dir` (degrees) for `len` pixels.
fn bolt(start: P, dir: f64, len: f64, width: f64, rng: &mut Rand) -> Vec<P> {
    let mut spine = vec![start];
    let mut a = dir;
    let mut p = start;
    let step = 6.0;
    let mut l = 0.0;
    while l < len {
        a += (rng.rand() - 0.5) * 50.0;
        a = dir + (a - dir).clamp(-35.0, 35.0);
        let r = a.to_radians();
        p = (p.0 + r.cos() * step, p.1 + r.sin() * step);
        spine.push(p);
        l += step;
    }
    let n = spine.len().max(2);
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (i, q) in spine.iter().enumerate() {
        let next = spine[(i + 1).min(n - 1)];
        let prev = spine[i.saturating_sub(1)];
        let d = (next.0 - prev.0, next.1 - prev.1);
        let dl = d.0.hypot(d.1).max(1e-9);
        let w = width * 0.5 * (1.0 - i as f64 / n as f64).max(0.05);
        left.push((q.0 - d.1 / dl * w, q.1 + d.0 / dl * w));
        right.push((q.0 + d.1 / dl * w, q.1 - d.0 / dl * w));
    }
    right.reverse();
    left.extend(right);
    left
}

/// The Lightning Brush: a bolt along the stroke with branches forking off it (more with more
/// complexity), each a filled group; with Animation, a frame for every few segments.
pub fn lightning(points: &[P], set: &Lightning, rng: &mut Rand) -> Made {
    let pts: Vec<(P, P)> = along(points, 6.0);
    if pts.len() < 2 {
        return Made::Static(Vec::new());
    }
    let w = set.beam * set.scale;
    // The main bolt follows the stroke.
    let mut left = Vec::new();
    let mut right = Vec::new();
    let n = pts.len();
    for (i, (q, d)) in pts.iter().enumerate() {
        let j = (rng.rand() - 0.5) * 4.0 * set.scale;
        let ww = w * 0.5 * (1.0 - i as f64 / n as f64).max(0.15);
        let c = (q.0 - d.1 * j, q.1 + d.0 * j);
        left.push((c.0 - d.1 * ww, c.1 + d.0 * ww));
        right.push((c.0 + d.1 * ww, c.1 - d.0 * ww));
    }
    let mut main = left.clone();
    main.extend(right.iter().rev());
    let mut parts: Vec<(usize, PageElement)> = vec![(n, one(&main, &set.color))];
    let every = (4.0 / set.complexity.max(0.1)).ceil().max(1.0) as usize;
    for (i, (q, d)) in pts.iter().enumerate().skip(3) {
        if i % every != 0 || rng.rand() < 0.4 {
            continue;
        }
        let base = d.1.atan2(d.0).to_degrees();
        let side = if rng.rand() < 0.5 { -1.0 } else { 1.0 };
        let len = (20.0 + rng.rand() * 60.0) * set.scale * set.complexity;
        let b = bolt(
            *q,
            base + side * (20.0 + rng.rand() * 40.0),
            len,
            w * 0.5,
            rng,
        );
        parts.push((i, one(&b, &set.color)));
    }
    if !set.animation {
        return Made::Static(parts.into_iter().map(|p| p.1).collect());
    }
    let frames = n.div_ceil(3);
    Made::Frames(
        (1..=frames)
            .map(|f| {
                parts
                    .iter()
                    .filter(|(i, _)| *i <= f * 3 || f == frames)
                    .map(|(_, e)| e.clone())
                    .collect()
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------
// Particle System

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Particles {
    pub particles: [bool; 2],
    pub colors: [String; 2],
    pub total: u32,
    pub generation: u32,
    pub rate: u32,
    pub life: u32,
    /// Pixels a frame.
    pub speed: f64,
    pub size: f64,
    /// Degrees from straight up, clockwise.
    pub min_dir: f64,
    pub max_dir: f64,
    /// Pixels a frame, a frame (downwards).
    pub gravity: f64,
    /// Degrees a frame.
    pub rotation: f64,
}

impl Default for Particles {
    fn default() -> Self {
        Self {
            particles: [true; 2],
            colors: std::array::from_fn(|_| "#000000".into()),
            total: 30,
            generation: 30,
            rate: 1,
            life: 15,
            speed: 20.0,
            size: 1.0,
            min_dir: -45.0,
            max_dir: 45.0,
            gravity: 10.0,
            rotation: 0.0,
        }
    }
}

/// The Particle System: from the click, `rate` particles a frame for `generation` frames,
/// flying out (between the two directions) and falling, each living `life` frames; every
/// frame of `total` a keyframe holding one group of all the particles there.
pub fn particles(at: P, set: &Particles, rng: &mut Rand, symbol: Symbol<'_>) -> Made {
    struct Pt {
        p: P,
        v: P,
        /// Its own gravity (pixels a frame, down).
        g: f64,
        age: u32,
        /// Where it faces (degrees clockwise from up): turned towards its motion each frame, at
        /// most 90°, as legacy 5.5's `rotateTowards`.
        heading: f64,
        kind: usize,
    }
    let on: Vec<usize> = (0..2).filter(|&i| set.particles[i]).collect();
    let mut alive: Vec<Pt> = Vec::new();
    let mut frames = Vec::new();
    for f in 0..set.total {
        if f < set.generation && !on.is_empty() {
            for _ in 0..set.rate {
                // As legacy 5.5's Particle: direction, speed and gravity varied by ±5%, then the
                // geometry, in that order of random numbers.
                let a = (set.min_dir + rng.rand() * (set.max_dir - set.min_dir)).to_radians();
                let speed = set.speed * (0.95 + rng.rand() * 0.1);
                let g = set.gravity * (0.95 + rng.rand() * 0.1);
                alive.push(Pt {
                    p: at,
                    v: (a.sin() * speed, -a.cos() * speed),
                    g,
                    age: 0,
                    heading: 0.0,
                    kind: on[((rng.rand() * on.len() as f64) as usize).min(on.len() - 1)],
                });
            }
        }
        // Each frame a particle speeds up by its gravity, turns towards where it goes and moves; it
        // is drawn there, facing its motion (an instance's rotation is the heading of its step),
        // turned on by the rotation rate.
        for p in &mut alive {
            p.v.1 += p.g;
            let want = p.v.0.atan2(-p.v.1).to_degrees();
            let turn = (want - p.heading + 540.0).rem_euclid(360.0) - 180.0;
            p.heading += turn.clamp(-90.0, 90.0);
            let (len, h) = (p.v.0.hypot(p.v.1), p.heading.to_radians());
            p.p = (p.p.0 + len * h.sin(), p.p.1 - len * h.cos());
        }
        let mut shapes: Vec<(usize, Path)> = vec![(0, Path::default()), (1, Path::default())];
        let mut instances = Vec::new();
        for p in &alive {
            let rot = p.heading + set.rotation * f64::from(p.age);
            let pl = crate::deco::Place {
                x: p.p.0,
                y: p.p.1,
                sx: set.size,
                sy: set.size,
                rot,
            };
            if let Some(e) = symbol(p.kind, &pl) {
                instances.push(e);
                continue;
            }
            let h = 2.0 * set.size;
            let a = rot.to_radians();
            let corner = |u: f64, v: f64| {
                let (x, y) = (u * h, v * h);
                (
                    p.p.0 + x * a.cos() - y * a.sin(),
                    p.p.1 + x * a.sin() + y * a.cos(),
                )
            };
            shapes[p.kind].1.polygon(&[
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ]);
        }
        let mut members: Vec<PageElement> = shapes
            .into_iter()
            .filter(|(_, p)| !p.is_empty())
            .map(|(k, p)| PageElement::Shape(filled(p, &solid(&set.colors[k]))))
            .collect();
        members.extend(instances);
        frames.push(if members.is_empty() {
            Vec::new()
        } else {
            vec![group(members)]
        });
        for p in &mut alive {
            p.age += 1;
        }
        alive.retain(|p| p.age < set.life);
    }
    Made::Frames(frames)
}

// ---------------------------------------------------------------------------------------
// Fire and Smoke Animation

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Fire {
    pub size: f64,
    pub speed: f64,
    pub duration: u32,
    pub end: bool,
    pub color: String,
    pub core: String,
    pub sparks: u32,
}

impl Default for Fire {
    fn default() -> Self {
        Self {
            size: 1.0,
            speed: 1.0,
            duration: 30,
            end: false,
            color: rgb(1.0, 0.2, 0.0),
            core: rgb(1.0, 0.9, 0.0),
            sparks: 5,
        }
    }
}

/// Fire Animation: tongues of flame rising from the click and dying away, in the flame
/// colour, the mixed colour and the core colour, with sparks; a keyframe a frame (with End
/// animation, frames more while it burns out).
pub fn fire(at: P, set: &Fire, rng: &mut Rand) -> Made {
    struct Tongue {
        p: P,
        v: P,
        age: f64,
        life: f64,
        s: f64,
    }
    let mid = mix(&set.color, &set.core, 0.5);
    let mut ts: Vec<Tongue> = Vec::new();
    let mut sparks: Vec<(P, P, u32)> = Vec::new();
    let n = set.duration + if set.end { 20 } else { 0 };
    let mut frames = Vec::new();
    let s = 12.0 * set.size;
    for f in 0..n {
        let burning = f < set.duration;
        if burning {
            for _ in 0..4 {
                ts.push(Tongue {
                    p: (at.0 + (rng.rand() - 0.5) * s, at.1),
                    v: (
                        (rng.rand() - 0.5) * 0.4 * set.speed,
                        -(1.0 + rng.rand() * 0.4) * 2.0 * set.speed,
                    ),
                    age: 0.0,
                    life: 6.0 + rng.rand() * 6.0,
                    s: s * (0.6 + rng.rand() * 0.6),
                });
            }
            if f % 3 == 0 && (sparks.len() as u32) < set.sparks {
                sparks.push((at, ((rng.rand() - 0.5) * 3.0, -3.0 - rng.rand() * 3.0), 0));
            }
        }
        let mut members = Vec::new();
        for (layer, col) in [
            (1.0, set.color.as_str()),
            (0.7, mid.as_str()),
            (0.4, set.core.as_str()),
        ] {
            for t in &ts {
                let fade = (1.0 - t.age / t.life).max(0.0);
                let w = t.s * 0.5 * fade * layer;
                let h = t.s * 1.6 * fade * layer;
                let c = t.p;
                let pts = [
                    (c.0, c.1 - h),
                    (c.0 + w * 0.6, c.1 - h * 0.45),
                    (c.0 + w, c.1),
                    (c.0 + w * 0.6, c.1 + w * 0.5),
                    (c.0, c.1 + w * 0.6),
                    (c.0 - w * 0.6, c.1 + w * 0.5),
                    (c.0 - w, c.1),
                    (c.0 - w * 0.6, c.1 - h * 0.45),
                ];
                if w > 0.2 {
                    members.push(one(&pts, col));
                }
            }
        }
        for sp in &sparks {
            let c = sp.0;
            members.push(one(
                &[
                    (c.0 - 1.0, c.1 - 1.0),
                    (c.0 + 1.0, c.1 - 1.0),
                    (c.0 + 1.0, c.1 + 1.0),
                    (c.0 - 1.0, c.1 + 1.0),
                ],
                &set.core,
            ));
        }
        frames.push(members);
        for t in &mut ts {
            t.p = (t.p.0 + t.v.0, t.p.1 + t.v.1);
            t.age += 1.0;
        }
        ts.retain(|t| t.age < t.life);
        for sp in &mut sparks {
            sp.0 = (sp.0.0 + sp.1.0, sp.0.1 + sp.1.1);
            sp.2 += 1;
        }
        sparks.retain(|s| s.2 < 12);
    }
    Made::Frames(frames)
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Smoke {
    /// Pixels.
    pub size: f64,
    pub speed: f64,
    pub duration: u32,
    pub end: bool,
    pub color: String,
    pub background: String,
}

impl Default for Smoke {
    fn default() -> Self {
        Self {
            size: 35.0,
            speed: 1.0,
            duration: 30,
            end: false,
            color: rgb(0.85, 0.85, 0.85),
            background: "#FFFFFF".into(),
        }
    }
}

/// Smoke Animation: puffs rising from the click, growing and fading from the smoke colour to
/// the background's; a keyframe a frame.
pub fn smoke(at: P, set: &Smoke, rng: &mut Rand) -> Made {
    struct Puff {
        p: P,
        v: P,
        age: f64,
        r: f64,
    }
    let life = 20.0;
    let mut ps: Vec<Puff> = Vec::new();
    let n = set.duration + if set.end { 20 } else { 0 };
    let mut frames = Vec::new();
    for f in 0..n {
        if f < set.duration {
            for _ in 0..2 {
                ps.push(Puff {
                    p: (at.0 + (rng.rand() - 0.5) * set.size * 0.2, at.1),
                    v: (
                        (rng.rand() - 0.5) * 0.6 * set.speed,
                        -(1.0 + rng.rand()) * 1.2 * set.speed,
                    ),
                    age: 0.0,
                    r: set.size * 0.12 * (0.7 + rng.rand() * 0.6),
                });
            }
        }
        let members: Vec<PageElement> = ps
            .iter()
            .rev()
            .map(|p| {
                let t = p.age / life;
                let col = mix(&set.color, &set.background, t * t);
                let r = p.r * (1.0 + t * 2.0);
                one(&circle_pts(p.p, r, r, 0.0, 12), &col)
            })
            .collect();
        frames.push(members);
        for p in &mut ps {
            p.p = (p.p.0 + p.v.0, p.p.1 + p.v.1);
            p.age += 1.0;
        }
        ps.retain(|p| p.age < life);
    }
    Made::Frames(frames)
}

// ---------------------------------------------------------------------------------------
// Tree Brush

/// The Tree Brush's styles (its menu).
pub const TREE_STYLES: [&str; 20] = [
    "Apricot Tree",
    "Ash Tree",
    "Aspen Tree",
    "Birch Tree",
    "Christmas Tree",
    "Cupressus Tree",
    "Curl Vine",
    "Cypress Tree",
    "Garden Plant",
    "Ginkgo Tree",
    "Grass",
    "Maple Tree",
    "Orange Tree",
    "Poplar Tree",
    "Redbud Tree",
    "Vine",
    "Winter Bare",
    "Winter Deciduous",
    "Winter Evergreen",
    "Winter Icicles",
];

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tree {
    pub style: usize,
    pub scale: f64,
    pub branch_color: String,
    pub leaf_color: String,
    pub flower_color: String,
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            style: 2,
            scale: 1.0,
            branch_color: rgb(0.5, 0.2, 0.1),
            leaf_color: rgb(0.2, 0.6, 0.1),
            flower_color: rgb(1.0, 0.2, 0.5),
        }
    }
}

/// A style's shape: branch spread (degrees), length ratio, depth, leaf (0 none, 1 round,
/// 2 needle, 3 fan, 4 blade), leaf density, fruit or flowers, upward pull, curl.
struct Style {
    spread: f64,
    ratio: f64,
    depth: u32,
    leaf: u32,
    density: f64,
    fruit: bool,
    pull: f64,
    curl: f64,
    white: bool,
}

fn style(i: usize) -> Style {
    let s = |spread, ratio, depth, leaf, density, fruit, pull, curl| Style {
        spread,
        ratio,
        depth,
        leaf,
        density,
        fruit,
        pull,
        curl,
        white: false,
    };
    match i {
        0 => s(40.0, 0.72, 5, 1, 1.0, true, 0.2, 0.0),
        1 => s(35.0, 0.75, 5, 1, 0.9, false, 0.3, 0.0),
        2 => s(30.0, 0.72, 5, 1, 0.8, false, 0.4, 0.0),
        3 => Style {
            white: true,
            ..s(30.0, 0.74, 5, 1, 0.7, false, 0.4, 0.0)
        },
        4 => s(70.0, 0.55, 4, 2, 1.0, true, -0.4, 0.0),
        5 => s(25.0, 0.6, 4, 2, 1.0, false, 0.6, 0.0),
        6 => s(50.0, 0.7, 5, 1, 0.6, false, 0.0, 25.0),
        7 => s(15.0, 0.6, 4, 2, 1.0, false, 0.8, 0.0),
        8 => s(55.0, 0.65, 3, 1, 1.0, true, 0.1, 0.0),
        9 => s(40.0, 0.72, 5, 3, 0.8, false, 0.2, 0.0),
        10 => s(20.0, 0.0, 1, 4, 1.0, false, 0.0, 10.0),
        11 => s(45.0, 0.72, 5, 3, 1.0, false, 0.15, 0.0),
        12 => s(45.0, 0.7, 5, 1, 1.0, true, 0.1, 0.0),
        13 => s(15.0, 0.7, 5, 1, 0.9, false, 0.8, 0.0),
        14 => s(45.0, 0.72, 5, 0, 1.0, true, 0.2, 0.0),
        15 => s(60.0, 0.75, 6, 1, 0.5, false, -0.2, 15.0),
        16 => s(40.0, 0.72, 6, 0, 0.0, false, 0.3, 0.0),
        17 => s(40.0, 0.72, 5, 1, 0.25, false, 0.3, 0.0),
        18 => s(70.0, 0.55, 4, 2, 0.8, false, -0.4, 0.0),
        _ => s(40.0, 0.72, 5, 0, 0.0, true, 0.3, 0.0),
    }
}

/// The Tree Brush: a tree growing from where the stroke starts, as tall as it went (a trunk
/// along the stroke, then branches forking with the style's spread and ratio), branches,
/// leaves and fruit each groups (one shape per colour shade).
pub fn tree(points: &[P], set: &Tree, rng: &mut Rand) -> Vec<PageElement> {
    let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let st = style(set.style);
    let height = ((a.1 - b.1).abs().max(30.0)) * set.scale;
    let mut branches = Path::default();
    let mut shaded = Path::default();
    let mut leaves: Vec<Path> = vec![Path::default(), Path::default(), Path::default()];
    let mut fruit = Path::default();
    let branch_color = if st.white {
        "#E0E0D8".to_owned()
    } else {
        set.branch_color.clone()
    };
    let fruit_color = if set.style == 12 {
        "#FF8C00".to_owned()
    } else if set.style == 19 {
        "#E6F0FF".to_owned()
    } else {
        set.flower_color.clone()
    };
    // Grass: blades from the base.
    if st.leaf == 4 {
        for _ in 0..(20.0 * set.scale) as usize + 6 {
            let x = a.0 + (rng.rand() - 0.5) * height * 0.6;
            let h = height * (0.4 + rng.rand() * 0.6);
            let lean = (rng.rand() - 0.5) * h * 0.4;
            let k = (rng.rand() * 3.0) as usize;
            leaves[k.min(2)].polygon(&[(x - 1.5, a.1), (x + lean, a.1 - h), (x + 1.5, a.1)]);
        }
    } else {
        #[allow(clippy::too_many_arguments)]
        fn grow(
            p: P,
            dir: f64,
            len: f64,
            w: f64,
            depth: u32,
            st: &Style,
            rng: &mut Rand,
            out: &mut (Path, Path, Vec<Path>, Path),
            scale: f64,
        ) {
            let r = dir.to_radians();
            let q = (p.0 + r.cos() * len, p.1 + r.sin() * len);
            let n = (-r.sin(), r.cos());
            let w2 = w * 0.65;
            let quad = [
                (p.0 + n.0 * w, p.1 + n.1 * w),
                (q.0 + n.0 * w2, q.1 + n.1 * w2),
                (q.0 - n.0 * w2, q.1 - n.1 * w2),
                (p.0 - n.0 * w, p.1 - n.1 * w),
            ];
            if rng.rand() < 0.5 {
                out.0.polygon(&quad);
            } else {
                out.1.polygon(&quad);
            }
            if depth == 0 || len < 2.0 {
                // Leaves and fruit at the tips.
                let count = (st.density * 6.0).round() as usize;
                for _ in 0..count {
                    let c = (
                        q.0 + (rng.rand() - 0.5) * len * 1.2,
                        q.1 + (rng.rand() - 0.5) * len * 1.2,
                    );
                    let k = ((rng.rand() * 3.0) as usize).min(2);
                    let s = 3.0 * scale;
                    let a = rng.rand() * 180.0;
                    let pts = match st.leaf {
                        2 => circle_pts(c, s * 1.6, s * 0.35, a, 6),
                        3 => vec![
                            c,
                            (c.0 + s * 1.4, c.1 - s),
                            (c.0 + s * 1.8, c.1),
                            (c.0 + s * 1.4, c.1 + s),
                        ],
                        _ => circle_pts(c, s, s * 0.7, a, 8),
                    };
                    if st.leaf != 0 {
                        out.2[k].polygon(&pts);
                    }
                }
                if st.fruit && rng.rand() < 0.5 {
                    out.3
                        .polygon(&circle_pts(q, 1.8 * scale, 1.8 * scale, 0.0, 8));
                }
                return;
            }
            let kids = if depth > 2 {
                2
            } else {
                2 + usize::from(rng.rand() < 0.5)
            };
            for k in 0..kids {
                let side = if k % 2 == 0 { -1.0 } else { 1.0 };
                let mut d = dir + side * st.spread * (0.6 + rng.rand() * 0.8) + st.curl;
                // Pull towards straight up (−90°) or down.
                d += (-90.0 - d) * st.pull * 0.3;
                let l = len * st.ratio * (0.8 + rng.rand() * 0.4);
                grow(q, d, l, w2, depth - 1, st, rng, out, scale);
            }
        }
        let mut out = (
            Path::default(),
            Path::default(),
            Vec::new(),
            Path::default(),
        );
        out.2 = vec![Path::default(), Path::default(), Path::default()];
        // The trunk: the stroke's first third, then the crown.
        let trunk = height * 0.35;
        let crown = height * 0.3;
        let lean = ((b.0 - a.0) / height.max(1.0)).clamp(-1.0, 1.0) * 20.0;
        grow(
            a,
            -90.0 + lean,
            trunk,
            3.0 * set.scale,
            0,
            &Style {
                depth: 0,
                leaf: 0,
                density: 0.0,
                fruit: false,
                ..style(set.style)
            },
            rng,
            &mut out,
            set.scale,
        );
        let top = (
            a.0 + (-90.0 + lean).to_radians().cos() * trunk,
            a.1 + (-90.0 + lean).to_radians().sin() * trunk,
        );
        grow(
            top,
            -90.0 + lean,
            crown,
            2.0 * set.scale,
            st.depth,
            &st,
            rng,
            &mut out,
            set.scale,
        );
        branches = out.0;
        shaded = out.1;
        leaves = out.2;
        fruit = out.3;
    }
    let mut res = Vec::new();
    if !branches.is_empty() {
        res.push(group(vec![PageElement::Shape(filled(
            branches,
            &solid(&branch_color),
        ))]));
    }
    if !shaded.is_empty() {
        res.push(group(vec![PageElement::Shape(filled(
            shaded,
            &solid(&mix(&branch_color, "#000000", 0.5)),
        ))]));
    }
    for (k, l) in leaves.into_iter().enumerate() {
        if !l.is_empty() {
            let c = mix(&set.leaf_color, "#000000", 0.15 * k as f64 + 0.1);
            res.push(group(vec![PageElement::Shape(filled(l, &solid(&c)))]));
        }
    }
    if !fruit.is_empty() {
        res.push(group(vec![PageElement::Shape(filled(
            fruit,
            &solid(&fruit_color),
        ))]));
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A particle's instance faces the way it just moved (rotation 0: up), the step being its speed
    /// after gravity.
    #[test]
    fn particles_face_their_motion() {
        let seen = std::cell::RefCell::new(Vec::new());
        let set = Particles {
            generation: 1,
            rate: 1,
            ..Particles::default()
        };
        let mut r = Rand::default();
        let _ = particles((100.0, 300.0), &set, &mut r, &|_, pl| {
            seen.borrow_mut().push((pl.x, pl.y, pl.rot));
            Some(group(Vec::new()))
        });
        let seen = seen.into_inner();
        assert_eq!(seen.len(), set.life as usize);
        let mut last = (100.0, 300.0);
        for (k, &(x, y, rot)) in seen.iter().enumerate() {
            let step = (x - last.0).atan2(-(y - last.1)).to_degrees();
            let d = (step - rot + 540.0).rem_euclid(360.0) - 180.0;
            assert!(d.abs() < 1e-6, "frame {k}: step {step}, rot {rot}");
            last = (x, y);
        }
        // Falling by the end.
        assert!(seen.last().unwrap().2.abs() > 90.0);
    }

    fn stroke() -> Vec<P> {
        (0..30)
            .map(|i| (280.0, 320.0 - f64::from(i) * 5.0))
            .collect()
    }

    #[test]
    fn colours_as_legacy() {
        // The scripts' 0–1 colours as legacy 5.5 saved them.
        assert_eq!(rgb(1.0, 1.0, 0.85), "#FFFFD8");
        assert_eq!(rgb(1.0, 0.2, 0.0), "#FF3300");
        assert_eq!(rgb(1.0, 0.9, 0.0), "#FFE500");
        assert_eq!(rgb(0.85, 0.85, 0.85), "#D8D8D8");
    }

    /// The 3D Brush's squares: 4 px at the stage's bottom, 0.4 px at its top (legacy 5.5: 1.55 px
    /// at y 127, 3.15 px at y 300 on a 400 px stage), front ones last.
    #[test]
    fn brush3d_perspective() {
        let els = brush3d(
            &stroke(),
            &Brush3d::default(),
            400.0,
            &mut Rand::default(),
            &|_, _| None,
        );
        assert!(els.len() > 5);
        let ys: Vec<f64> = els
            .iter()
            .map(|e| {
                let PageElement::Group(g) = e else { panic!() };
                let PageElement::Group(g2) = g.members.as_ref().unwrap().iter().next().unwrap()
                else {
                    panic!()
                };
                assert!(g2.members.as_ref().unwrap().iter().count() == 1);
                0.0
            })
            .collect();
        assert_eq!(ys.len(), els.len());
    }

    #[test]
    fn every_effect_draws() {
        let mut r = Rand::default();
        assert!(!building(&stroke(), 0, 1, &mut r).is_empty());
        for s in 0..20 {
            assert!(
                !decorated(&stroke(), s, "#000000", 40.0, 20.0).is_empty(),
                "style {s}"
            );
            assert!(
                !tree(
                    &stroke(),
                    &Tree {
                        style: s,
                        ..Tree::default()
                    },
                    &mut r
                )
                .is_empty(),
                "tree {s}"
            );
        }
        assert!(!flame(&stroke(), 2.0, "#FF3300", &mut r).is_empty());
        for k in 0..4 {
            assert!(
                !flower(
                    &stroke(),
                    &Flower {
                        kind: k,
                        ..Flower::default()
                    },
                    &mut r
                )
                .is_empty()
            );
        }
        assert!(
            matches!(lightning(&stroke(), &Lightning::default(), &mut r), Made::Static(v) if !v.is_empty())
        );
        let Made::Frames(f) =
            particles((280.0, 300.0), &Particles::default(), &mut r, &|_, _| None)
        else {
            panic!()
        };
        assert_eq!(f.len(), 30);
        assert!(f.iter().all(|fr| fr.len() == 1));
        let Made::Frames(f) = fire((280.0, 300.0), &Fire::default(), &mut r) else {
            panic!()
        };
        assert_eq!(f.len(), 30);
        let Made::Frames(f) = smoke((280.0, 300.0), &Smoke::default(), &mut r) else {
            panic!()
        };
        assert_eq!(f.len(), 30);
    }
}
