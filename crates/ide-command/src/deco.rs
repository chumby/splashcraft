//! The Spray Brush and the Deco tool's Vine Fill, Grid Fill and Symmetry Brush, as legacy 5.5 draws
//! them (its procedural scripts' algorithms, with their random numbers: `seed = (seed * 9301 +
//! 49297) % 233280`, starting at 1).
//!
//! What they make, as legacy 5.5 saves it:
//! - Spray Brush: a group holding one shape: every dot (a circle 2.5 px across, eight
//!   curves) in one edge list, filled with the colour; or, with a symbol, the instances.
//! - Vine Fill: a group holding one shape of strokes: branches and leaves in the branch
//!   colour, flowers in theirs.
//! - Grid Fill: a group holding a group (one filled shape) per tile.
//! - Symmetry Brush: a group (one filled shape) per spot painted, holding every copy.
//!
//! The procedural engine's units are stage pixels × 20 / the stage's height for Vine Fill
//! (its scene is 20 units high), × 10 for the Spray Brush.

use ide_geom::xfl::{Paint, Pen};
use ide_model::element::{Edge, Group, Shape};
use ide_model::{Item, List, PageElement};

/// Legacy 5.5's procedural scripts' random numbers.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Rand(pub u32);

impl Default for Rand {
    fn default() -> Self {
        Self(1)
    }
}

impl Rand {
    pub fn rand(&mut self) -> f64 {
        self.0 = (self.0 * 9301 + 49297) % 233280;
        f64::from(self.0) / 233280.0
    }
}

/// A placed copy: position (pixels), scale, rotation (degrees, clockwise on screen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub sx: f64,
    pub sy: f64,
    pub rot: f64,
}

/// Twips, rounded (legacy 5.5's procedural shapes are whole twips).
fn tw(v: f64) -> i64 {
    (v * 20.0).round() as i64
}

/// An outline as XFL edges: `!x y` then `|x y` lines and `[cx cy x y` curves (pixels).
#[derive(Debug, Clone, Default)]
pub struct Path(pub String);

impl Path {
    pub fn move_to(&mut self, p: (f64, f64)) {
        self.0.push_str(&format!("!{} {}", tw(p.0), tw(p.1)));
    }
    pub fn line(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.move_to(from);
        self.0.push_str(&format!("|{} {}", tw(to.0), tw(to.1)));
    }
    pub fn curve(&mut self, from: (f64, f64), c: (f64, f64), to: (f64, f64)) {
        self.move_to(from);
        self.0.push_str(&format!(
            "[{} {} {} {}",
            tw(c.0),
            tw(c.1),
            tw(to.0),
            tw(to.1)
        ));
    }
    /// A closed polygon.
    pub fn polygon(&mut self, pts: &[(f64, f64)]) {
        for k in 0..pts.len() {
            self.line(pts[k], pts[(k + 1) % pts.len()]);
        }
    }
    /// A circle as eight curves, from `start` degrees (legacy 5.5's dots).
    pub fn circle(&mut self, c: (f64, f64), r: f64, start: f64) {
        let at = |deg: f64, rr: f64| {
            let a = deg.to_radians();
            (c.0 + rr * a.cos(), c.1 + rr * a.sin())
        };
        // A control point of a 45° arc lies at r / cos(22.5°).
        let rc = r / 22.5f64.to_radians().cos();
        for k in 0..8 {
            let a0 = start - 45.0 * f64::from(k);
            self.curve(at(a0, r), at(a0 - 22.5, rc), at(a0 - 45.0, r));
        }
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn edge(path: Path, fill: Option<u32>, stroke: Option<u32>) -> Edge {
    Edge {
        fill_style0: fill,
        stroke_style: stroke,
        edges: Some(path.0),
        ..Default::default()
    }
}

/// A shape filled with `paint` along `path`.
pub fn filled(path: Path, paint: &Paint) -> Shape {
    let mut s = Shape::default();
    let f = ide_geom::xfl::fill_style(&mut s, paint);
    s.edges = Some(List::from_items("edges", vec![edge(path, Some(f), None)]));
    s
}

/// A shape of strokes: each path with its pen.
pub fn stroked(paths: Vec<(Path, Pen)>) -> Shape {
    let mut s = Shape::default();
    let mut edges = Vec::new();
    for (p, pen) in paths {
        if p.is_empty() {
            continue;
        }
        let k = ide_geom::xfl::stroke_style(&mut s, &pen);
        edges.push(edge(p, None, Some(k)));
    }
    s.edges = Some(List::from_items("edges", edges));
    s
}

/// A group of `members`.
pub fn group(members: Vec<PageElement>) -> PageElement {
    PageElement::Group(Group {
        members: Some(List::from_items("members", members)),
        ..Default::default()
    })
}

trait FromItems<T> {
    fn from_items(name: &str, v: Vec<T>) -> Self;
}

impl<T: ide_model::node::XmlNode> FromItems<T> for List<T> {
    fn from_items(name: &str, v: Vec<T>) -> Self {
        let mut l = List::new(name);
        l.items = v.into_iter().map(Item::Typed).collect();
        l
    }
}

// ---------------------------------------------------------------------------------------
// Spray Brush

/// The Spray Brush's settings (its Properties: Symbol and Brush).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Spray {
    /// Brush width and height (pixels, as the Properties panel shows them) and angle
    /// (degrees clockwise).
    pub width: f64,
    pub height: f64,
    pub angle: f64,
    /// Scale (1 = 100%); a symbol's width and height scales.
    pub scale_x: f64,
    pub scale_y: f64,
    pub random_scaling: bool,
    pub rotate_symbol: bool,
    pub random_rotation: bool,
}

impl Default for Spray {
    /// Legacy 5.5's: 92 × 92 px, 0°, 100%, symbols rotated with the stroke.
    fn default() -> Self {
        Self {
            width: 92.0,
            height: 92.0,
            angle: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            random_scaling: false,
            rotate_symbol: true,
            random_rotation: false,
        }
    }
}

/// The Properties panel's pixels for an engine unit (legacy 5.5 shows the default 2-unit brush as
/// 92 px) and the stage's (its scene is 10 units high).
const SPRAY_SHOWN: f64 = 46.0;

/// Where the Spray Brush puts its copies along `points` (stage pixels, as the pointer went),
/// `stage_h` the stage's height.
pub fn spray(points: &[(f64, f64)], set: &Spray, stage_h: f64, rng: &mut Rand) -> Vec<Place> {
    let k = stage_h / 10.0; // pixels a unit
    let radx = set.width / SPRAY_SHOWN * 0.5;
    let rady = set.height / SPRAY_SHOWN * 0.5;
    let pressure = 30.0;
    let mut out = Vec::new();
    let pts: Vec<(f64, f64)> = points.iter().map(|p| (p.0 / k, -p.1 / k)).collect();
    let Some(&first) = pts.first() else {
        return out;
    };
    // One render a pointer sample: the copies between the last sample and this one.
    let mut last = first;
    let mut heading = (0.0, 1.0);
    for (n, &p2) in pts.iter().enumerate() {
        let p1 = if n == 0 { p2 } else { last };
        let d = (p2.0 - p1.0, p2.1 - p1.1);
        let len = d.0.hypot(d.1);
        if len > 1e-9 {
            heading = (d.0 / len, d.1 / len);
        }
        let count = 1 + ((1.0 + pressure / 4.0) * len).floor() as usize;
        let mut i = 0;
        let mut guard = 0;
        while i < count && guard < count * 50 {
            guard += 1;
            let x = -radx + rng.rand() * 2.0 * radx;
            let y = -rady + rng.rand() * 2.0 * rady;
            if radx > 0.0 && rady > 0.0 && x * x / (radx * radx) + y * y / (rady * rady) > 1.0 {
                continue;
            }
            let (mut sx, mut sy) = (set.scale_x, set.scale_y);
            if set.random_scaling {
                let r = rng.rand();
                sy *= r;
                sx *= r * (0.8 + rng.rand() * 0.4);
            }
            let a = -set.angle.to_radians();
            let (x2, y2) = (x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
            let t = i as f64 / count as f64;
            let base = (p1.0 + t * d.0, p1.1 + t * d.1);
            let mut rot = 0.0;
            if set.rotate_symbol {
                rot += heading.0.atan2(heading.1).to_degrees() - 90.0;
            }
            if set.random_rotation {
                rot += rng.rand() * 360.0;
            }
            // Which geometry (one): a random number all the same.
            let _ = rng.rand();
            out.push(Place {
                x: (base.0 + x2) * k,
                y: -(base.1 + y2) * k,
                sx,
                sy,
                rot,
            });
            i += 1;
        }
        last = p2;
    }
    out
}

/// The default spray: dots (2.5 px across at 100%) in one shape, in a group.
pub fn spray_dots(places: &[Place], paint: &Paint) -> PageElement {
    let mut p = Path::default();
    for pl in places {
        p.circle((pl.x, pl.y), 1.25 * pl.sy.abs(), 45.0 - pl.rot);
    }
    group(vec![PageElement::Shape(filled(p, paint))])
}

/// A library symbol's bounds around its registration point (pixels: x0, y0, x1, y1).
pub fn symbol_bounds(doc: &ide_model::Document, name: &str) -> Option<(f64, f64, f64, f64)> {
    let inst = instance(
        doc,
        name,
        &Place {
            x: 0.0,
            y: 0.0,
            sx: 1.0,
            sy: 1.0,
            rot: 0.0,
        },
    )?;
    crate::symbol::element_bounds(
        doc,
        &PageElement::SymbolInstance(inst),
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        0,
    )
}

/// An instance of library symbol `name` with its registration point on `pl` (turned and scaled
/// about it), as the Spray Brush and Deco place symbols (Grid Fill's tile instances at the tiles'
/// centres).
pub fn instance(
    doc: &ide_model::Document,
    name: &str,
    pl: &Place,
) -> Option<ide_model::element::SymbolInstance> {
    let path = crate::library::file_of(doc, name)?;
    let kind =
        crate::symbol::Kind::of(doc.symbols[&path].item.symbol_type.as_deref().unwrap_or(""));
    let mut inst = ide_model::element::SymbolInstance {
        library_item_name: Some(name.to_owned()),
        symbol_type: kind.attr().map(str::to_owned),
        loop_mode: (kind == crate::symbol::Kind::Graphic).then(|| "loop".to_owned()),
        ..Default::default()
    };
    let (c, s) = (pl.rot.to_radians().cos(), pl.rot.to_radians().sin());
    let (a, bb, cc, d) = (c * pl.sx, s * pl.sx, -s * pl.sy, c * pl.sy);
    let r = |v: f64| (v * 20.0).round() / 20.0;
    let fixed = |v: f64| {
        let v = (v * 65536.0).round() / 65536.0;
        if v.abs() < 1e-12 { 0.0 } else { v }
    };
    crate::set_matrix(
        &mut inst.matrix,
        [fixed(a), fixed(bb), fixed(cc), fixed(d), r(pl.x), r(pl.y)],
    );
    Some(inst)
}

// ---------------------------------------------------------------------------------------
// Grid Fill

/// Grid Fill's layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    #[default]
    Tile,
    Brick,
    Floor,
}

/// Grid Fill's settings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Grid {
    pub layout: Layout,
    pub paint_over_edge: bool,
    pub random_order: bool,
    /// Gaps between tiles (pixels).
    pub h_spacing: f64,
    pub v_spacing: f64,
    pub scale: f64,
    /// Which of tiles 1–4 are on.
    pub tiles: [bool; 4],
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            layout: Layout::Tile,
            paint_over_edge: false,
            random_order: false,
            h_spacing: 20.0,
            v_spacing: 20.0,
            scale: 1.0,
            tiles: [true; 4],
        }
    }
}

/// The default tile: a square 20 px across.
pub const TILE: f64 = 20.0;

/// The tiles Grid Fill places from `at` (the click), in legacy 5.5's order (outwards: right, up,
/// left, down), each one's centre and tile number (0–3); `inside` says whether a point is in the
/// area being filled. Tiles must fit inside it, unless Paint over edge.
pub fn grid(
    at: (f64, f64),
    set: &Grid,
    size: (f64, f64),
    inside: &dyn Fn((f64, f64)) -> bool,
    rng: &mut Rand,
) -> Vec<((f64, f64), usize)> {
    let (w, h) = (size.0 * set.scale, size.1 * set.scale);
    let pitch = (w + set.h_spacing, h + set.v_spacing);
    if pitch.0 <= 0.0 || pitch.1 <= 0.0 {
        return Vec::new();
    }
    let on: Vec<usize> = (0..4).filter(|&i| set.tiles[i]).collect();
    if on.is_empty() {
        return Vec::new();
    }
    let fits = |c: (f64, f64)| {
        if set.paint_over_edge {
            return inside(c);
        }
        [
            (-0.5, -0.5),
            (0.5, -0.5),
            (0.5, 0.5),
            (-0.5, 0.5),
            (0.0, 0.0),
        ]
        .iter()
        .all(|(u, v)| inside((c.0 + u * w, c.1 + v * h)))
    };
    let pos = |i: i64, j: i64| {
        let shift = match set.layout {
            Layout::Brick if j.rem_euclid(2) == 1 => pitch.0 / 2.0,
            _ => 0.0,
        };
        (at.0 + i as f64 * pitch.0 + shift, at.1 - j as f64 * pitch.1)
    };
    let mut seen = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let mut out = Vec::new();
    queue.push_back((0i64, 0i64));
    seen.insert((0, 0));
    while let Some((i, j)) = queue.pop_front() {
        let c = pos(i, j);
        if !fits(c) {
            continue;
        }
        let tile = if set.random_order {
            on[((rng.rand() * on.len() as f64) as usize).min(on.len() - 1)]
        } else {
            // Legacy 5.5's tile pattern: tiles 1–4 along a row, two on in the next row up.
            let k = (i + 2 * j).rem_euclid(4) as usize;
            if set.tiles[k] { k } else { on[k % on.len()] }
        };
        out.push((c, tile));
        if out.len() > 20_000 {
            break;
        }
        for n in [(i + 1, j), (i, j + 1), (i - 1, j), (i, j - 1)] {
            if seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    out
}

/// The default tile shape at `c` (a square, `size` pixels), the Floor layout turning every
/// other one.
pub fn square(c: (f64, f64), w: f64, h: f64, rot: f64) -> Path {
    let a = rot.to_radians();
    let corner = |u: f64, v: f64| {
        let (x, y) = (u * w / 2.0, v * h / 2.0);
        (
            c.0 + x * a.cos() - y * a.sin(),
            c.1 + x * a.sin() + y * a.cos(),
        )
    };
    let mut p = Path::default();
    p.polygon(&[
        corner(-1.0, -1.0),
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(1.0, -1.0),
    ]);
    p
}

// ---------------------------------------------------------------------------------------
// Vine Fill

/// Vine Fill's settings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Vine {
    /// Branch angle (degrees clockwise).
    pub angle: f64,
    /// Pattern scale (1 = 100%).
    pub scale: f64,
    /// Segment length (engine units; the Properties panel shows 6 px for the default).
    pub segment: f64,
    /// A leaf's and a flower's symbol's size (pixels: across, along the growth), when they are
    /// symbols: placed half their length out from the branch and tested by their box, as legacy
    /// 5.5's script sizes them by their bounds.
    pub leaf_size: Option<(f64, f64)>,
    pub flower_size: Option<(f64, f64)>,
    /// Animate Pattern: a keyframe every `frame_step` growth steps (legacy 5.5 makes a 0 step 1
    /// when it is ticked).
    pub animate: bool,
    pub frame_step: u32,
}

impl Default for Vine {
    fn default() -> Self {
        Self {
            angle: 0.0,
            scale: 1.0,
            segment: 0.24827,
            leaf_size: None,
            flower_size: None,
            animate: false,
            frame_step: 0,
        }
    }
}

/// The Properties panel's pixels for Vine Fill's units (6 px for the default segment).
pub const VINE_SHOWN: f64 = 6.0 / 0.24827;

/// What Vine Fill grew: branch segments, leaves and flowers (each a frame: position, heading
/// as a unit vector, all in stage pixels).
#[derive(Debug, Clone, Default)]
pub struct Grown {
    pub lines: Vec<((f64, f64), (f64, f64))>,
    pub leaves: Vec<((f64, f64), (f64, f64))>,
    pub flowers: Vec<((f64, f64), (f64, f64))>,
    /// After each growth step: how many lines, leaves and flowers there were.
    pub steps: Vec<(usize, usize, usize)>,
}

impl Grown {
    /// The part grown between two of [`Grown::steps`]' counts.
    pub fn between(&self, a: (usize, usize, usize), b: (usize, usize, usize)) -> Grown {
        Grown {
            lines: self.lines[a.0..b.0].to_vec(),
            leaves: self.leaves[a.1..b.1].to_vec(),
            flowers: self.flowers[a.2..b.2].to_vec(),
            steps: Vec::new(),
        }
    }

    /// Animate Pattern's frames: every `step` growth steps a frame that adds the part grown since
    /// as one group (`element` makes it) and keeps the frames before (frame k holds k + 1 groups).
    pub fn frames(
        &self,
        step: u32,
        element: &dyn Fn(&Grown) -> PageElement,
    ) -> Vec<Vec<PageElement>> {
        let step = step.max(1) as usize;
        let mut out: Vec<Vec<PageElement>> = Vec::new();
        let mut kept: Vec<PageElement> = Vec::new();
        let mut last = (0, 0, 0);
        let ends: Vec<(usize, usize, usize)> = self
            .steps
            .iter()
            .enumerate()
            .filter(|(i, _)| (i + 1) % step == 0 || i + 1 == self.steps.len())
            .map(|(_, c)| *c)
            .collect();
        for c in ends {
            if c == last {
                continue;
            }
            kept.push(element(&self.between(last, c)));
            last = c;
            out.push(kept.clone());
        }
        out
    }
}

/// A coarse occupancy grid (1 px cells) for Vine Fill's collisions.
struct Occupied {
    w: usize,
    h: usize,
    cells: Vec<bool>,
}

impl Occupied {
    fn new(w: f64, h: f64) -> Self {
        let (w, h) = (w.ceil().max(1.0) as usize, h.ceil().max(1.0) as usize);
        Self {
            w,
            h,
            cells: vec![false; w * h],
        }
    }
    fn at(&self, p: (f64, f64)) -> Option<usize> {
        (p.0 >= 0.0 && p.1 >= 0.0 && (p.0 as usize) < self.w && (p.1 as usize) < self.h)
            .then(|| p.1 as usize * self.w + p.0 as usize)
    }
    fn hit(&self, pts: &[(f64, f64)]) -> bool {
        pts.iter()
            .any(|&p| self.at(p).is_none_or(|i| self.cells[i]))
    }
    fn mark(&mut self, pts: &[(f64, f64)]) {
        for &p in pts {
            if let Some(i) = self.at(p) {
                self.cells[i] = true;
            }
        }
    }
}

fn samples(a: (f64, f64), b: (f64, f64), from: f64) -> Vec<(f64, f64)> {
    let n = ((b.0 - a.0).hypot(b.1 - a.1) * 1.5).ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| k as f64 / n as f64)
        .filter(|t| *t >= from)
        .map(|t| (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)))
        .collect()
}

/// The default leaf's outline around frame `f` (centre, heading): two curves 16 px long at
/// 100%, pointed at both ends.
pub fn leaf_outline(c: (f64, f64), dir: (f64, f64), scale: f64) -> Vec<[(f64, f64); 3]> {
    let side = (-dir.1, dir.0);
    let at = |u: f64, v: f64| {
        (
            c.0 + (dir.0 * u + side.0 * v) * scale,
            c.1 + (dir.1 * u + side.1 * v) * scale,
        )
    };
    let (a, b) = (at(-8.0, 0.0), at(8.0, 0.0));
    vec![[a, at(0.0, 6.0), b], [b, at(0.0, -6.0), a]]
}

/// The default flower's outline at `c`: four round petals, 12 px across at 100%.
pub fn flower_outline(c: (f64, f64), dir: (f64, f64), scale: f64) -> Vec<[(f64, f64); 3]> {
    let side = (-dir.1, dir.0);
    let at = |u: f64, v: f64| {
        (
            c.0 + (dir.0 * u + side.0 * v) * scale,
            c.1 + (dir.1 * u + side.1 * v) * scale,
        )
    };
    let tips = [(6.0, 0.0), (0.0, 6.0), (-6.0, 0.0), (0.0, -6.0)];
    let mut out = Vec::new();
    for (u, v) in tips {
        // A petal: out from the centre to the tip and back, bulging either side.
        let (s1, s2) = ((-v * 0.6, u * 0.6), (v * 0.6, -u * 0.6));
        out.push([at(0.0, 0.0), at(u + s1.0, v + s1.1), at(u, v)]);
        out.push([at(u, v), at(u + s2.0, v + s2.1), at(0.0, 0.0)]);
    }
    out
}

/// The outline and inside of a `w` × `h` box centred at `c`, its height along `dir`
/// (a symbol's box, for collisions).
fn box_points(c: (f64, f64), dir: (f64, f64), w: f64, h: f64) -> Vec<(f64, f64)> {
    let side = (-dir.1, dir.0);
    let mut out = Vec::new();
    let n = (w.max(h) / 2.0).ceil().max(2.0) as i32;
    for i in -n..=n {
        for j in -n..=n {
            let (u, v) = (
                f64::from(i) / f64::from(n) * 0.5,
                f64::from(j) / f64::from(n) * 0.5,
            );
            out.push((
                c.0 + dir.0 * v * h + side.0 * u * w,
                c.1 + dir.1 * v * h + side.1 * u * w,
            ));
        }
    }
    out
}

fn curve_points(cs: &[[(f64, f64); 3]]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for c in cs {
        for k in 0..=12 {
            let t = f64::from(k) / 12.0;
            let m = 1.0 - t;
            out.push((
                m * m * c[0].0 + 2.0 * m * t * c[1].0 + t * t * c[2].0,
                m * m * c[0].1 + 2.0 * m * t * c[1].1 + t * t * c[2].1,
            ));
        }
    }
    out
}

/// Grows Vine Fill from `at` (stage pixels) inside the area `inside` says, on a stage `size`
/// pixels: legacy 5.5's pattern (flowerPattern): a wiggling branch that sprouts a leaf or a side
/// branch every two segments (every third one a branch), alternating sides, ending in a flower
/// after 3 units; anything that would cross what is there already, or leave the area, isn't grown.
pub fn vine(
    at: (f64, f64),
    set: &Vine,
    size: (f64, f64),
    inside: &dyn Fn((f64, f64)) -> bool,
) -> Grown {
    let k = size.1 / 20.0 * set.scale; // pixels a unit
    let len = set.segment;
    let mut occ = Occupied::new(size.0, size.1);
    let mut out = Grown::default();
    // A frame: position (units, y up), heading (unit vector).
    #[derive(Clone, Copy)]
    struct Line {
        pos: (f64, f64),
        dir: (f64, f64),
        dist: f64,
        br_count: u32,
        br_dist: f64,
    }
    let rot = |d: (f64, f64), deg: f64| {
        let a = deg.to_radians();
        (d.0 * a.cos() - d.1 * a.sin(), d.0 * a.sin() + d.1 * a.cos())
    };
    let to_px = |p: (f64, f64)| (at.0 + p.0 * k, at.1 - p.1 * k);
    let dir_px = |d: (f64, f64)| (d.0, -d.1);
    let ok = |pts: &[(f64, f64)], occ: &Occupied| pts.iter().all(|&p| inside(p)) && !occ.hit(pts);
    let start = Line {
        pos: (0.0, 0.0),
        dir: rot((0.0, 1.0), 90.0 - set.angle),
        dist: len,
        br_count: 0,
        br_dist: len,
    };
    let mut current = vec![start];
    let mut steps = 0;
    while !current.is_empty() && steps < 4000 {
        steps += 1;
        let mut next = Vec::new();
        for m in current {
            // The segment itself.
            let end = (m.pos.0 + m.dir.0 * len, m.pos.1 + m.dir.1 * len);
            let (a, b) = (to_px(m.pos), to_px(end));
            let pts = samples(a, b, 0.3);
            if !ok(&pts, &occ) {
                continue;
            }
            occ.mark(&samples(a, b, 0.0));
            out.lines.push((a, b));
            if m.br_count <= 119 && m.br_dist > 0.25 {
                if m.br_count % 3 != 2 {
                    let ang = if m.br_count % 2 == 1 { -60.0 } else { 60.0 };
                    let d = rot(m.dir, ang);
                    let (c, pts) = match set.leaf_size {
                        Some((w, h)) => {
                            let off = (h * 0.5 + 0.25 * w) / k;
                            let c = (end.0 + d.0 * off, end.1 + d.1 * off);
                            (
                                c,
                                box_points(to_px(c), dir_px(d), w * set.scale, h * set.scale),
                            )
                        }
                        None => {
                            let c = (end.0 + d.0 * 0.45, end.1 + d.1 * 0.45);
                            (
                                c,
                                curve_points(&leaf_outline(to_px(c), dir_px(d), k / 20.0)),
                            )
                        }
                    };
                    if ok(&pts, &occ) {
                        occ.mark(&pts);
                        out.leaves.push((to_px(c), dir_px(d)));
                    }
                } else {
                    let ang = if m.br_count % 2 == 1 { -80.0 } else { 80.0 };
                    next.push(Line {
                        pos: end,
                        dir: rot(m.dir, ang),
                        dist: len,
                        br_count: 0,
                        br_dist: len,
                    });
                }
            }
            let branched = m.br_count <= 119 && m.br_dist > 0.25;
            if m.dist > 3.0 {
                let (c, pts) = match set.flower_size {
                    Some((w, h)) => {
                        let off = (h * 0.5) / k + 0.15;
                        let c = (end.0 + m.dir.0 * off, end.1 + m.dir.1 * off);
                        (
                            c,
                            box_points(to_px(c), dir_px(m.dir), w * set.scale, h * set.scale),
                        )
                    }
                    None => {
                        let c = (end.0 + m.dir.0 * 0.45, end.1 + m.dir.1 * 0.45);
                        (
                            c,
                            curve_points(&flower_outline(to_px(c), dir_px(m.dir), k / 20.0)),
                        )
                    }
                };
                if ok(&pts, &occ) {
                    occ.mark(&pts);
                    out.flowers.push((to_px(c), dir_px(m.dir)));
                }
                continue;
            }
            // The wiggle.
            let d = (m.dist + 3.0) * 0.25;
            let d = d - d.floor();
            let ang = if d < 0.5 { 30.0 } else { -30.0 };
            next.push(Line {
                pos: end,
                dir: rot(m.dir, ang * len),
                dist: m.dist + len,
                br_count: m.br_count + u32::from(branched),
                br_dist: if branched { len } else { m.br_dist + len },
            });
        }
        out.steps
            .push((out.lines.len(), out.leaves.len(), out.flowers.len()));
        current = next;
    }
    out
}

/// What Vine Fill grew as legacy 5.5 saves it: one shape of strokes in a group.
pub fn vine_element(
    g: &Grown,
    branch: &Paint,
    leaf: &Paint,
    flower: &Paint,
    scale: f64,
    symbol: &dyn Fn(usize, &Place) -> Option<PageElement>,
) -> PageElement {
    // A leaf's (slot 0) or flower's (slot 1) symbol, its up along the growth.
    let place = |c: (f64, f64), d: (f64, f64)| Place {
        x: c.0,
        y: c.1,
        sx: scale,
        sy: scale,
        rot: d.1.atan2(d.0).to_degrees() + 90.0,
    };
    let mut instances = Vec::new();
    let pen = |p: &Paint| Pen {
        paint: p.clone(),
        weight: 1.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    let mut lines = Path::default();
    for (a, b) in &g.lines {
        lines.line(*a, *b);
    }
    let mut leaves = Path::default();
    for (c, d) in &g.leaves {
        if let Some(e) = symbol(0, &place(*c, *d)) {
            instances.push(e);
            continue;
        }
        for q in leaf_outline(*c, *d, scale) {
            leaves.curve(q[0], q[1], q[2]);
        }
    }
    let mut flowers = Path::default();
    for (c, d) in &g.flowers {
        if let Some(e) = symbol(1, &place(*c, *d)) {
            instances.push(e);
            continue;
        }
        for q in flower_outline(*c, *d, scale) {
            flowers.curve(q[0], q[1], q[2]);
        }
    }
    let same = branch == leaf;
    let mut paths = vec![(lines, pen(branch))];
    if same {
        let mut all = paths.pop().expect("one").0;
        all.0.push_str(&leaves.0);
        paths.push((all, pen(branch)));
    } else {
        paths.push((leaves, pen(leaf)));
    }
    paths.push((flowers, pen(flower)));
    let mut members = vec![PageElement::Shape(stroked(paths))];
    members.extend(instances);
    group(members)
}

// ---------------------------------------------------------------------------------------
// Symmetry Brush

/// Symmetry Brush's modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SymmetryMode {
    ReflectLine,
    ReflectPoint,
    #[default]
    RotateAround,
    GridTranslation,
}

/// The Symmetry Brush's handles (stage pixels): the centre, the axis handle's end and the
/// second handle's end (the copies' angle, or the grid's second vector).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Handles {
    pub centre: (f64, f64),
    pub axis: (f64, f64),
    pub second: (f64, f64),
}

impl Handles {
    /// Legacy 5.5's at first: at the stage's centre, the axis 100 px up, the second handle at 45°
    /// (8 copies).
    pub fn at(centre: (f64, f64)) -> Self {
        let r = 60.0 / 2f64.sqrt();
        Self {
            centre,
            axis: (centre.0, centre.1 - 100.0),
            second: (centre.0 + r, centre.1 - r),
        }
    }
}

/// The module 8 px across (legacy 5.5's default): its copies for a spot at `p`.
pub fn symmetry_copies(p: (f64, f64), mode: SymmetryMode, h: &Handles) -> Vec<Place> {
    let c = h.centre;
    let one = |x: f64, y: f64, rot: f64, sx: f64| Place {
        x,
        y,
        sx,
        sy: 1.0,
        rot,
    };
    match mode {
        SymmetryMode::RotateAround => {
            let a1 = (h.axis.1 - c.1).atan2(h.axis.0 - c.0);
            let a2 = (h.second.1 - c.1).atan2(h.second.0 - c.0);
            let mut step = (a2 - a1).to_degrees().rem_euclid(360.0);
            if step > 180.0 {
                step = 360.0 - step;
            }
            let n = (360.0 / step.max(1.0)).round().clamp(1.0, 360.0) as usize;
            (0..n)
                .map(|i| {
                    let t = (360.0 / n as f64 * i as f64).to_radians();
                    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
                    one(
                        c.0 + dx * t.cos() - dy * t.sin(),
                        c.1 + dx * t.sin() + dy * t.cos(),
                        t.to_degrees(),
                        1.0,
                    )
                })
                .collect()
        }
        SymmetryMode::ReflectLine => {
            let d = (h.axis.0 - c.0, h.axis.1 - c.1);
            let l2 = (d.0 * d.0 + d.1 * d.1).max(1e-9);
            let v = (p.0 - c.0, p.1 - c.1);
            let t = (v.0 * d.0 + v.1 * d.1) / l2;
            let foot = (c.0 + d.0 * t, c.1 + d.1 * t);
            let axis = d.1.atan2(d.0).to_degrees();
            vec![
                one(p.0, p.1, 0.0, 1.0),
                one(2.0 * foot.0 - p.0, 2.0 * foot.1 - p.1, 2.0 * axis, -1.0),
            ]
        }
        SymmetryMode::ReflectPoint => {
            vec![
                one(p.0, p.1, 0.0, 1.0),
                one(2.0 * c.0 - p.0, 2.0 * c.1 - p.1, 180.0, 1.0),
            ]
        }
        SymmetryMode::GridTranslation => {
            let u = (h.second.0 - c.0, h.second.1 - c.1);
            let v = (h.axis.0 - c.0, h.axis.1 - c.1);
            let mut out = Vec::new();
            for i in -2i32..=2 {
                for j in -2i32..=2 {
                    let (fi, fj) = (f64::from(i), f64::from(j));
                    out.push(one(
                        p.0 + u.0 * fi + v.0 * fj,
                        p.1 + u.1 * fi + v.1 * fj,
                        0.0,
                        1.0,
                    ));
                }
            }
            out
        }
    }
}

/// The module's size (pixels) at 100%.
pub const MODULE: f64 = 8.0;

/// A spot's copies as legacy 5.5 saves them: one filled shape in a group.
pub fn symmetry_element(
    copies: &[Place],
    paint: &Paint,
    symbol: &dyn Fn(usize, &Place) -> Option<PageElement>,
) -> PageElement {
    // With a module symbol: its instances, one group a spot.
    let instances: Vec<PageElement> = copies.iter().filter_map(|c| symbol(0, c)).collect();
    if !instances.is_empty() {
        return group(instances);
    }
    let mut p = Path::default();
    for c in copies {
        let sq = square((c.x, c.y), MODULE * c.sx.abs(), MODULE, c.rot);
        p.0.push_str(&sq.0);
    }
    group(vec![PageElement::Shape(filled(p, paint))])
}

/// The spots a Symmetry Brush stroke paints: the points `spacing` pixels apart along it.
pub fn spots(points: &[(f64, f64)], spacing: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for &p in points {
        if out
            .last()
            .is_none_or(|q| (p.0 - q.0).hypot(p.1 - q.1) >= spacing)
        {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_numbers_as_legacy() {
        let mut r = Rand::default();
        assert_eq!(r.rand(), 58598.0 / 233280.0);
        assert_eq!(r.0, 58598);
        r.rand();
        assert_eq!(r.0, (58598 * 9301 + 49297) % 233280);
    }

    /// Grid Fill on the empty 550 × 400 stage from its centre: 13 × 9 tiles 40 px apart, right, up,
    /// left, down first (117 tiles, x from 33.95, y from 40).
    #[test]
    fn grid_as_legacy() {
        let inside = |p: (f64, f64)| p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= 550.0 && p.1 <= 400.0;
        let g = grid(
            (273.95, 200.0),
            &Grid::default(),
            (TILE, TILE),
            &inside,
            &mut Rand::default(),
        );
        assert_eq!(g.len(), 117);
        let firsts: Vec<(f64, f64)> = g.iter().take(5).map(|t| t.0).collect();
        assert_eq!(
            firsts,
            [
                (273.95, 200.0),
                (313.95, 200.0),
                (273.95, 160.0),
                (233.95, 200.0),
                (273.95, 240.0)
            ]
        );
        let min_x = g.iter().map(|t| t.0.0).fold(f64::MAX, f64::min);
        let min_y = g.iter().map(|t| t.0.1).fold(f64::MAX, f64::min);
        assert!((min_x - 33.95).abs() < 1e-9 && (min_y - 40.0).abs() < 1e-9);
    }

    #[test]
    fn spray_stays_in_the_brush() {
        let pts: Vec<(f64, f64)> = (0..20)
            .map(|i| (100.0 + f64::from(i) * 10.0, 200.0))
            .collect();
        let ps = spray(&pts, &Spray::default(), 400.0, &mut Rand::default());
        assert!(ps.len() > 50);
        // 92 px shown is 80 px on a 400 px stage: within 40 px of the stroke.
        assert!(ps.iter().all(|p| (p.y - 200.0).abs() <= 40.0 + 1e-6));
        let el = spray_dots(&ps, &Paint::solid("#000000"));
        assert!(matches!(el, PageElement::Group(_)));
    }

    #[test]
    fn vine_grows_inside() {
        let inside = |p: (f64, f64)| p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= 550.0 && p.1 <= 400.0;
        let g = vine((275.0, 200.0), &Vine::default(), (550.0, 400.0), &inside);
        assert!(g.lines.len() > 100 && !g.leaves.is_empty() && !g.flowers.is_empty());
        assert!(g.lines.iter().all(|(a, b)| inside(*a) && inside(*b)));
    }

    /// Animate Pattern: a keyframe a growth step, each adding one group and keeping the earlier
    /// ones.
    #[test]
    fn vine_animates_a_group_a_frame() {
        let inside = |p: (f64, f64)| p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= 550.0 && p.1 <= 400.0;
        let g = vine((275.0, 200.0), &Vine::default(), (550.0, 400.0), &inside);
        let black = Paint::solid("#000000");
        let el = |part: &Grown| vine_element(part, &black, &black, &black, 1.0, &|_, _| None);
        let fs = g.frames(1, &el);
        assert!(fs.len() > 20);
        for (k, f) in fs.iter().enumerate() {
            assert_eq!(f.len(), k + 1);
        }
        let fs3 = g.frames(3, &el);
        assert_eq!(fs3.len(), g.steps.len().div_ceil(3).min(fs3.len()));
        assert!(fs3.len() < fs.len());
    }

    #[test]
    fn symmetry_rotates_eight() {
        let h = Handles::at((275.0, 200.0));
        let cs = symmetry_copies((375.0, 200.0), SymmetryMode::RotateAround, &h);
        assert_eq!(cs.len(), 8);
        assert_eq!(
            symmetry_copies((300.0, 210.0), SymmetryMode::ReflectLine, &h).len(),
            2
        );
        let r = &symmetry_copies((300.0, 210.0), SymmetryMode::ReflectLine, &h)[1];
        assert!((r.x - 250.0).abs() < 1e-9 && (r.y - 210.0).abs() < 1e-9);
    }
}
