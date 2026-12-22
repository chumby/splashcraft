//! Between the XFL model (`<DOMShape>` edges) and the planar map.

use ide_xfl::edges::{self, Cmd, Coord, Point};

use crate::map::{Edge, Map};
use crate::seg::{PER_TWIP, Pt, Seg};

fn pt(p: Point) -> Pt {
    Pt::new(i64::from(p.x.0), i64::from(p.y.0))
}

fn point(p: Pt) -> Point {
    // Coordinates stay well inside i32 (legacy 5.5's 24.8 fixed point).
    let c = |v: i64| Coord(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
    Point::new(c(p.x), c(p.y))
}

/// The map of a shape's edges (in the shape's own coordinates). Edges whose strings don't
/// parse are left out.
pub fn from_shape(s: &ide_model::Shape) -> Map {
    let mut edges = Vec::new();
    for e in s.edges.iter().flat_map(|l| l.iter()) {
        let Some(Ok(cmds)) = e.edges.as_deref().map(edges::parse) else {
            continue;
        };
        for g in edges::segments(&cmds) {
            edges.push(Edge {
                seg: Seg {
                    from: pt(g.from),
                    ctrl: g.ctrl.map(pt),
                    to: pt(g.to),
                },
                fill0: e.fill_style0.unwrap_or(0),
                fill1: e.fill_style1.unwrap_or(0),
                stroke: e.stroke_style.unwrap_or(0),
            });
        }
    }
    Map { edges }
}

/// A run of edges being written: their styles, commands, and the pen position.
type Run = ((u32, u32, u32), Vec<Cmd>, Pt);

/// The map's edges as XFL `<Edge>` records: one per run of consecutive edges with the same
/// styles, each joined path continuing without a move.
pub fn to_edges(m: &Map) -> Vec<ide_model::Edge> {
    let mut out: Vec<ide_model::Edge> = Vec::new();
    let mut run: Option<Run> = None;
    let flush = |run: &mut Option<Run>, out: &mut Vec<ide_model::Edge>| {
        if let Some(((f0, f1, st), cmds, _)) = run.take() {
            out.push(ide_model::Edge {
                fill_style0: (f0 != 0).then_some(f0),
                fill_style1: (f1 != 0).then_some(f1),
                stroke_style: (st != 0).then_some(st),
                edges: Some(edges::write(&cmds)),
                ..Default::default()
            });
        }
    };
    for e in &m.edges {
        let styles = (e.fill0, e.fill1, e.stroke);
        if run.as_ref().is_some_and(|r| r.0 != styles) {
            flush(&mut run, &mut out);
        }
        let r = run.get_or_insert_with(|| (styles, Vec::new(), Pt::new(i64::MIN, i64::MIN)));
        if r.2 != e.seg.from {
            r.1.push(Cmd::Move(point(e.seg.from)));
        }
        r.1.push(match e.seg.ctrl {
            None => Cmd::Line(point(e.seg.to)),
            Some(c) => Cmd::Curve(point(c), point(e.seg.to)),
        });
        r.2 = e.seg.to;
    }
    flush(&mut run, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_round_trip() {
        let mut list = ide_model::node::List::new("edges");
        list.items.push(ide_model::Item::Typed(ide_model::Edge {
            fill_style1: Some(1),
            stroke_style: Some(2),
            edges: Some("!0 0|200 0!200 0[300 100 200 200|0 0".into()),
            ..Default::default()
        }));
        let s = ide_model::Shape {
            edges: Some(list),
            ..Default::default()
        };
        let m = from_shape(&s);
        assert_eq!(m.edges.len(), 3);
        let e = to_edges(&m);
        assert_eq!(e.len(), 1);
        assert_eq!(
            e[0].edges.as_deref(),
            Some("!0 0|200 0[300 100 200 200|0 0")
        );
    }

    /// Gradient strokes drawn in legacy 5.5's GUI: its matrices.
    #[test]
    fn stroke_gradients_fit_as_legacy() {
        let segs = |edges: &str| {
            let mut list = ide_model::node::List::new("edges");
            list.items.push(ide_model::Item::Typed(ide_model::Edge {
                stroke_style: Some(1),
                edges: Some(edges.into()),
                ..Default::default()
            }));
            let m = from_shape(&ide_model::Shape {
                edges: Some(list),
                ..Default::default()
            });
            m.edges.iter().map(|e| e.seg).collect::<Vec<_>>()
        };
        let rect = segs(
            "!5319 2780|5319 5180!5319 5180|1320 5180!1320 5180|1320 2780!1320 2780|5319 2780",
        );
        assert_eq!(
            fit_stroke_gradient(false, &rect, 1.0),
            Some([0.122650146484375, 0.0, 0.0, 0.0738525390625, 165.95, 199.0])
        );
        let oval = segs(
            "!6979 2905[7439 2580 8089 2580!8089 2580[8739 2580 9199 2905!9199 2905[9659 3230 9659 3690\
             !9659 3690[9659 4150 9199 4475!9199 4475[8739 4800 8089 4800!8089 4800[7439 4800 6979 4475\
             !6979 4475[6519 4150 6519 3690!6519 3690[6519 3230 6979 2905",
        );
        assert_eq!(
            fit_stroke_gradient(false, &oval, 4.0),
            Some([0.0982666015625, 0.0, 0.0, 0.0701904296875, 404.45, 184.5])
        );
        let thin =
            segs("!1020 2380|1020 5380!1020 5380|220 5380!220 5380|220 2380!220 2380|1020 2380");
        assert_eq!(
            fit_stroke_gradient(true, &thin, 4.0),
            Some([0.09716796875, 0.0, 0.0, 0.09716796875, 31.0, 194.0])
        );
    }
}

/// A fill: `#RRGGBB` and alpha (0–1), or a gradient or bitmap (then `color` and `alpha`
/// only stand for it where one colour is needed, such as a stroke).
#[derive(Debug, Clone, PartialEq)]
pub struct Paint {
    pub color: String,
    pub alpha: f64,
    pub pattern: Option<Pattern>,
}

/// What a fill holds besides a solid colour.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Gradient(GradientPaint),
    Bitmap(BitmapPaint),
}

/// A bitmap fill: a library bitmap, its size in pixels, and whether it is clipped (edge
/// pixels carried on beyond it) rather than tiled.
#[derive(Debug, Clone, PartialEq)]
pub struct BitmapPaint {
    pub path: String,
    pub width: f64,
    pub height: f64,
    pub clipped: bool,
}

impl Paint {
    /// A solid colour, fully opaque.
    pub fn solid(color: &str) -> Self {
        Self {
            color: color.to_owned(),
            alpha: 1.0,
            pattern: None,
        }
    }

    /// The gradient, if this is one.
    pub fn gradient(&self) -> Option<&GradientPaint> {
        match &self.pattern {
            Some(Pattern::Gradient(g)) => Some(g),
            _ => None,
        }
    }
}

/// A linear or radial gradient, as the toolbar holds one (its matrix is fitted to each area
/// it fills, see [`fit_gradient`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GradientPaint {
    pub radial: bool,
    /// Colour stops in order: position 0–1, `#RRGGBB`, alpha 0–1.
    pub stops: Vec<(f64, String, f64)>,
    /// The Color panel's Flow: what lies beyond the gradient's ends.
    pub flow: Flow,
    /// The Color panel's Linear RGB: colours mixed in linear RGB (SVG's linearRGB).
    pub linear_rgb: bool,
}

/// A gradient's Flow (legacy 5.5's Color panel; JSFL `overflow`; XFL `spreadMethod`, written only
/// for Reflect and Repeat).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flow {
    /// The end colours carry on (JSFL "Extend"; XFL default, `pad`).
    #[default]
    Extend,
    Reflect,
    Repeat,
}

impl Flow {
    /// The XFL `spreadMethod` value (`None` for Extend).
    pub fn spread_method(self) -> Option<&'static str> {
        match self {
            Flow::Extend => None,
            Flow::Reflect => Some("reflect"),
            Flow::Repeat => Some("repeat"),
        }
    }

    /// From an XFL `spreadMethod` value.
    pub fn from_spread_method(v: Option<&str>) -> Self {
        match v {
            Some("reflect") => Flow::Reflect,
            Some("repeat") => Flow::Repeat,
            _ => Flow::Extend,
        }
    }

    /// The JSFL `overflow` value.
    pub fn jsfl(self) -> &'static str {
        match self {
            Flow::Extend => "Extend",
            Flow::Reflect => "Reflect",
            Flow::Repeat => "Repeat",
        }
    }

    /// From a JSFL `overflow` value (any case; anything else is Extend).
    pub fn from_jsfl(v: &str) -> Self {
        match v.to_ascii_lowercase().as_str() {
            "reflect" => Flow::Reflect,
            "repeat" => Flow::Repeat,
            _ => Flow::Extend,
        }
    }
}

impl GradientPaint {
    /// Two stops, `from` at 0 and `to` at 1.
    pub fn two(radial: bool, from: &str, to: &str) -> Self {
        Self {
            radial,
            stops: vec![(0.0, from.to_owned(), 1.0), (1.0, to.to_owned(), 1.0)],
            ..Default::default()
        }
    }
}

/// The exact bounds of `segs` (curves by their extremes): (x0, y0, x1, y1), edge units.
fn bounds(segs: &[Seg]) -> Option<(f64, f64, f64, f64)> {
    let mut b: Option<(f64, f64, f64, f64)> = None;
    let mut add = |p: (f64, f64)| {
        b = Some(match b {
            None => (p.0, p.1, p.0, p.1),
            Some(q) => (q.0.min(p.0), q.1.min(p.1), q.2.max(p.0), q.3.max(p.1)),
        });
    };
    for s in segs {
        add(s.from.f());
        add(s.to.f());
        if let Some(c) = s.ctrl {
            let (a, c, e) = (s.from.f(), c.f(), s.to.f());
            for (a, c, e) in [(a.0, c.0, e.0), (a.1, c.1, e.1)] {
                let den = a - 2.0 * c + e;
                if den != 0.0 {
                    let t = (a - c) / den;
                    if t > 0.0 && t < 1.0 {
                        add(s.eval(t));
                    }
                }
            }
        }
    }
    b
}

/// How far from `c` (edge units) the area `segs` bounds reaches, in whole twips, as legacy 5.5
/// measures it for a radial gradient (322 ovals and other shapes to the twip). It follows each
/// curve, from its start as it is stored, in 32 steps and in sixteenths of a twip, cut to whole
/// twips: the second difference is rounded, and the first one lacks its half of it. So it ends past
/// the curve's end, by up to 1/32 of the curve's bend and 16 twips, and the circle round an oval is
/// up to 7 % larger than the oval.
fn farthest(segs: &[Seg], c: (f64, f64)) -> f64 {
    let k = crate::seg::PER_TWIP as f64;
    // From the centre as the matrix has it, in whole twips.
    let c = ((c.0 / k).round(), (c.1 / k).round());
    let mut r: f64 = 0.0;
    let mut reach = |x: f64, y: f64| r = r.max((x - c.0).hypot(y - c.1));
    for s in segs {
        let at = |p: crate::Pt| (p.f().0 / k, p.f().1 / k);
        let (a, e) = (at(s.from), at(s.to));
        reach(a.0, a.1);
        reach(e.0, e.1);
        let Some(m) = s.ctrl.map(at) else { continue };
        let second = |a: f64, m: f64, e: f64| ((a - 2.0 * m + e) / 32.0 + 0.5).floor();
        let (ddx, ddy) = (second(a.0, m.0, e.0), second(a.1, m.1, e.1));
        let (mut x, mut y) = (a.0 * 16.0, a.1 * 16.0);
        let (mut dx, mut dy) = (m.0 - a.0, m.1 - a.1);
        for _ in 0..32 {
            x += dx;
            y += dy;
            dx += ddx;
            dy += ddy;
            reach((x / 16.0).floor(), (y / 16.0).floor());
        }
    }
    r.round()
}

/// The matrix (`a b c d tx ty`, translation in pixels) legacy 5.5 gives a gradient drawn over the
/// area `segs` bounds: linear, the gradient square stretched over the bounding box; radial, a
/// circle about the box's centre through the farthest point, as [`farthest`] measures (for a
/// rectangle, through its corners), its radius in whole twips. Scales are 16.16 fixed point,
/// translations whole twips.
pub fn fit_gradient(radial: bool, segs: &[Seg]) -> Option<[f64; 6]> {
    let (x0, y0, x1, y1) = bounds(segs)?;
    let k = crate::seg::PER_TWIP as f64 * 20.0; // edge units per pixel
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (sx, sy) = if radial {
        let r = farthest(segs, (cx, cy)) * crate::seg::PER_TWIP as f64;
        (2.0 * r, 2.0 * r)
    } else {
        (x1 - x0, y1 - y0)
    };
    // The gradient square is 32,768 twips (1,638.4 pixels) across.
    let scale = |v: f64| (v / k / 1638.4 * 65536.0).round() / 65536.0;
    let twip = |v: f64| (v / k * 20.0).round() / 20.0;
    Some([scale(sx), 0.0, 0.0, scale(sy), twip(cx), twip(cy)])
}

/// The matrix legacy 5.5 gives a gradient stroke `weight` pixels wide drawn along `segs`
/// (rectangles and an oval drawn in its GUI): the fill's fit over the stroked bounds. Linear: the
/// edges' bounds grown by the weight; radial: the fill's circle across ([`farthest`]) plus the
/// weight. The centre in whole twips, a half twip going
/// down (165.975 px is 165.95).
pub fn fit_stroke_gradient(radial: bool, segs: &[Seg], weight: f64) -> Option<[f64; 6]> {
    let (x0, y0, x1, y1) = bounds(segs)?;
    let k = crate::seg::PER_TWIP as f64 * 20.0; // edge units per pixel
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (sx, sy) = if radial {
        // In pixels: the fill's circle across, and the weight.
        let d = 2.0 * farthest(segs, (cx, cy)) / 20.0 + weight;
        (d, d)
    } else {
        ((x1 - x0) / k + weight, (y1 - y0) / k + weight)
    };
    let scale = |v: f64| (v / 1638.4 * 65536.0).round() / 65536.0;
    let twip = |v: f64| {
        // A whole twip (within rounding) stays; a part of one goes down.
        let t = v / k * 20.0;
        let r = t.round();
        (if (t - r).abs() < 1e-6 { r } else { t.floor() }) / 20.0
    };
    Some([scale(sx), 0.0, 0.0, scale(sy), twip(cx), twip(cy)])
}

/// The matrix legacy 5.5 gives a bitmap fill drawn over the area `segs` bounds: the bitmap at its
/// own size (20 twips a pixel), centred on the bounding box; translations whole twips.
pub fn fit_bitmap(width: f64, height: f64, segs: &[Seg]) -> Option<[f64; 6]> {
    let (x0, y0, x1, y1) = bounds(segs)?;
    let k = crate::seg::PER_TWIP as f64 * 20.0;
    let twip = |v: f64| (v * 20.0).round() / 20.0;
    Some([
        20.0,
        0.0,
        0.0,
        20.0,
        twip((x0 + x1) / 2.0 / k - width / 2.0),
        twip((y0 + y1) / 2.0 / k - height / 2.0),
    ])
}

fn xfl_matrix(m: [f64; 6]) -> ide_model::geom::Matrix {
    let opt = |v: f64, default: f64| (v != default).then_some(v);
    ide_model::geom::Matrix {
        a: opt(m[0], 1.0),
        b: opt(m[1], 0.0),
        c: opt(m[2], 0.0),
        d: opt(m[3], 1.0),
        tx: opt(m[4], 0.0),
        ty: opt(m[5], 0.0),
        ..Default::default()
    }
}

/// The XFL fill for `p`, a gradient's or bitmap's matrix fitted to `area` (identity, or
/// the bitmap at the origin, without one).
pub fn fill_of(p: &Paint, area: &[Seg]) -> ide_model::style::Fill {
    use ide_model::style::{BitmapFill, Fill, Gradient, GradientEntry};
    let g = match &p.pattern {
        None => return Fill::Solid(solid(p)),
        Some(Pattern::Bitmap(b)) => {
            let m = fit_bitmap(b.width, b.height, area).unwrap_or([20.0, 0.0, 0.0, 20.0, 0.0, 0.0]);
            return Fill::Bitmap(BitmapFill {
                bitmap_path: Some(b.path.clone()),
                bitmap_is_clipped: b.clipped.then_some(true),
                matrix: Some(ide_model::node::Wrapped::new("matrix", xfl_matrix(m))),
                ..Default::default()
            });
        }
        Some(Pattern::Gradient(g)) => g,
    };
    let m = fit_gradient(g.radial, area).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let matrix = xfl_matrix(m);
    // Positions in 255ths, written to 15 significant digits as legacy 5.5 writes them.
    let ratio = |r: f64| {
        let q = (r.clamp(0.0, 1.0) * 255.0).round() / 255.0;
        format!("{q:.14e}").parse::<f64>().unwrap_or(q)
    };
    Fill::Gradient(Gradient {
        kind: if g.radial {
            "RadialGradient"
        } else {
            "LinearGradient"
        }
        .into(),
        matrix: Some(ide_model::node::Wrapped::new("matrix", matrix)),
        entries: g
            .stops
            .iter()
            .map(|(r, c, a)| GradientEntry {
                color: (!c.eq_ignore_ascii_case("#000000")).then(|| c.to_ascii_uppercase()),
                alpha: (*a < 1.0).then_some(*a),
                ratio: Some(ratio(*r)),
                ..Default::default()
            })
            .collect(),
        spread_method: g.flow.spread_method().map(str::to_owned),
        interpolation_method: g.linear_rgb.then(|| "linearRGB".to_owned()),
        ..Default::default()
    })
}

/// A stroke: its paint, weight in pixels, and its caps and joins as XFL spells them
/// (`none`/`square`, `bevel`/`miter`; `None` for round); `style` for a dashed, dotted,
/// ragged, stipple or hatched one (`None`: solid).
#[derive(Debug, Clone, PartialEq)]
pub struct Pen {
    pub paint: Paint,
    pub weight: f64,
    pub caps: Option<String>,
    pub joints: Option<String>,
    pub style: Option<PenStyle>,
    /// Scale, Hinting and Miter, as Properties sets them.
    pub more: PenMore,
}

/// A stroke's Scale (`None` for normal, else `horizontal`, `vertical` or `none`, which the
/// file keeps as no `scaleMode`), Hinting (`pixelHinting`) and Miter limit (`miterLimit`,
/// `None`: 3, not written).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PenMore {
    pub scale: Option<String>,
    pub hinting: bool,
    pub miter: Option<f64>,
    /// A solid stroke's Sharp corners (`sharpCorners`, JSFL `breakAtCorners`); other styles
    /// keep theirs in [`PenStyle`].
    pub sharp: bool,
    /// Style ▸ Hairline: a solid stroke one screen pixel wide at any zoom, saved `weight="0.05"
    /// solidStyle="hairline"`.
    pub hairline: bool,
}

/// The weight legacy 5.5 saves a hairline with.
pub const HAIRLINE_WEIGHT: f64 = 0.05;

/// A stroke style other than solid, as XFL keeps it: the element (`DashedStroke`, `DottedStroke`,
/// `RaggedStroke`, `StippleStroke`, `HatchedStroke`), its settings as attributes in legacy 5.5's
/// order (`dash1`, `dash2`; `dotSpace`; `pattern`, `waveHeight`, `waveLength`; `dotSize`,
/// `variation`, `density`; `curve`, `hatchThickness`, `jiggle`, `length`, `rotate`, `space`),
/// defaults left out, and Sharp corners (`sharpCorners`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PenStyle {
    pub kind: String,
    pub attrs: Vec<(String, String)>,
    pub sharp_corners: bool,
}

/// A style's JSFL name, its XFL element, and its settings with their defaults.
pub type PenStyleDef = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// Each style: its JSFL name, its XFL element, and its settings with their defaults (left out of
/// the file). `dash1`, `dash2` and `dotSpace` are numbers in JSFL, the others strings.
pub const PEN_STYLES: &[PenStyleDef] = &[
    ("dashed", "DashedStroke", &[("dash1", "6"), ("dash2", "6")]),
    ("dotted", "DottedStroke", &[("dotSpace", "2")]),
    (
        "ragged",
        "RaggedStroke",
        &[
            ("pattern", "simple"),
            ("waveHeight", "wavy"),
            ("waveLength", "short"),
        ],
    ),
    (
        "stipple",
        "StippleStroke",
        &[
            ("dotSize", "small"),
            ("variation", "varied sizes"),
            ("density", "sparse"),
        ],
    ),
    (
        "hatched",
        "HatchedStroke",
        &[
            ("hatchThickness", "hairline"),
            ("space", "very distant"),
            ("jiggle", "none"),
            ("rotate", "none"),
            ("curve", "straight"),
            ("length", "equal"),
        ],
    ),
];

impl PenStyle {
    /// A style from its JSFL name ("dashed"…; `None` for "solid" or an unknown one) and
    /// settings (`get`: a setting's value as given, if given), defaults left out.
    pub fn from_jsfl(style: &str, get: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let (_, kind, settings) = PEN_STYLES.iter().find(|(n, _, _)| *n == style)?;
        let attrs = settings
            .iter()
            .filter_map(|(k, d)| {
                let v = get(k)?;
                let num = |x: &str| x.parse::<f64>().ok();
                let same = match (num(&v), num(d)) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                    _ => v == *d,
                };
                (!same).then(|| ((*k).to_owned(), v))
            })
            .collect();
        Some(Self {
            kind: (*kind).to_owned(),
            attrs,
            sharp_corners: false,
        })
    }

    /// The JSFL name ("dashed"…) and every setting, defaults filled in.
    pub fn jsfl(&self) -> (&'static str, Vec<(&'static str, String)>) {
        let Some((name, _, settings)) = PEN_STYLES.iter().find(|(_, k, _)| *k == self.kind) else {
            return ("solid", Vec::new());
        };
        let vals = settings
            .iter()
            .map(|(k, d)| {
                let v = self
                    .attrs
                    .iter()
                    .find(|(n, _)| n == k)
                    .map_or_else(|| (*d).to_owned(), |(_, v)| v.clone());
                (*k, v)
            })
            .collect();
        (name, vals)
    }

    /// The style of an XFL stroke (`None` for a solid one).
    pub fn of(k: &ide_model::style::Stroke) -> Option<Self> {
        if k.kind == "SolidStroke" || k.kind.is_empty() {
            return None;
        }
        let attrs = k
            .extra
            .attrs
            .iter()
            .filter(|(n, _)| n != "sharpCorners")
            .cloned()
            .collect();
        let sharp = k
            .extra
            .attrs
            .iter()
            .any(|(n, v)| n == "sharpCorners" && v == "true");
        Some(Self {
            kind: k.kind.clone(),
            attrs,
            sharp_corners: sharp,
        })
    }
}

fn solid(p: &Paint) -> ide_model::style::SolidColor {
    ide_model::style::SolidColor {
        // Legacy 5.5 leaves out black and full opacity.
        color: (!p.color.eq_ignore_ascii_case("#000000")).then(|| p.color.to_ascii_uppercase()),
        alpha: (p.alpha < 1.0).then_some(p.alpha),
        ..Default::default()
    }
}

fn same_solid(s: &ide_model::style::SolidColor, p: &Paint) -> bool {
    s.color
        .as_deref()
        .unwrap_or("#000000")
        .eq_ignore_ascii_case(&p.color)
        && (s.alpha.unwrap_or(1.0) - p.alpha).abs() < 1e-9
}

/// The matrix [`fill_of`] gives `p` over `area` (frame pixels): a gradient's or bitmap's,
/// fitted; `None` for a solid colour. What Lock Fill keeps for later paints.
pub fn fill_matrix(p: &Paint, area: &[Seg]) -> Option<[f64; 6]> {
    match &p.pattern {
        None => None,
        Some(Pattern::Gradient(g)) => {
            Some(fit_gradient(g.radial, area).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]))
        }
        Some(Pattern::Bitmap(b)) => {
            Some(fit_bitmap(b.width, b.height, area).unwrap_or([20.0, 0.0, 0.0, 20.0, 0.0, 0.0]))
        }
    }
}

/// [`fill_of`] with a gradient's or bitmap's matrix given (Lock Fill) instead of fitted,
/// when `lock` is `Some`.
pub fn fill_of_at(p: &Paint, area: &[Seg], lock: Option<[f64; 6]>) -> ide_model::style::Fill {
    use ide_model::style::Fill;
    let mut f = fill_of(p, area);
    if let Some(m) = lock {
        // An identity matrix isn't written (a gradient locked just after it was chosen).
        let w = (m != [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
            .then(|| ide_model::node::Wrapped::new("matrix", xfl_matrix(m)));
        match &mut f {
            Fill::Gradient(g) => g.matrix = w,
            Fill::Bitmap(b) => b.matrix = w,
            Fill::Solid(_) => {}
        }
    }
    f
}

/// [`fill_style_for`] with Lock Fill's matrix, when `lock` is `Some` (see [`fill_of_at`]).
pub fn fill_style_at(
    s: &mut ide_model::Shape,
    p: &Paint,
    area: &[Seg],
    lock: Option<[f64; 6]>,
) -> u32 {
    use ide_model::style::FillStyle;
    if lock.is_none() || p.pattern.is_none() {
        return fill_style_for(s, p, area);
    }
    let fill = fill_of_at(p, area, lock);
    let list = s.fills.get_or_insert_with(|| ide_model::List::new("fills"));
    if let Some(f) = list.iter().find(|f| f.fill.as_ref() == Some(&fill)) {
        return f.index.unwrap_or(0);
    }
    let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
    list.push(FillStyle {
        index: Some(index),
        fill: Some(fill),
        ..Default::default()
    });
    index
}

/// The index of `p` in the shape's fill styles, adding it if there is none. A gradient gets
/// an identity matrix; see [`fill_style_for`].
pub fn fill_style(s: &mut ide_model::Shape, p: &Paint) -> u32 {
    fill_style_for(s, p, &[])
}

/// The index of `p` in the shape's fill styles, a gradient fitted to the area `area` bounds (as
/// drawing it there in legacy 5.5 does), adding it if there is none.
pub fn fill_style_for(s: &mut ide_model::Shape, p: &Paint, area: &[Seg]) -> u32 {
    use ide_model::style::{Fill, FillStyle};
    if p.pattern.is_some() {
        let fill = fill_of(p, area);
        let list = s.fills.get_or_insert_with(|| ide_model::List::new("fills"));
        if let Some(f) = list.iter().find(|f| f.fill.as_ref() == Some(&fill)) {
            return f.index.unwrap_or(0);
        }
        let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
        list.push(FillStyle {
            index: Some(index),
            fill: Some(fill),
            ..Default::default()
        });
        return index;
    }
    let list = s.fills.get_or_insert_with(|| ide_model::List::new("fills"));
    for f in list.iter() {
        if let Some(Fill::Solid(c)) = &f.fill
            && same_solid(c, p)
        {
            return f.index.unwrap_or(0);
        }
    }
    let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
    list.push(FillStyle {
        index: Some(index),
        fill: Some(Fill::Solid(solid(p))),
        ..Default::default()
    });
    index
}

/// The XFL stroke for `pen` (as [`stroke_style`] writes it into a shape).
pub fn stroke_of(pen: &Pen) -> ide_model::style::Stroke {
    stroke_of_over(pen, None)
}

/// [`stroke_of`], a gradient or bitmap stroke fitted to `area` (see [`stroke_style_over`]).
pub fn stroke_of_over(pen: &Pen, area: Option<&[Seg]>) -> ide_model::style::Stroke {
    let mut scratch = ide_model::Shape::default();
    stroke_style_over(&mut scratch, pen, area);
    scratch
        .strokes
        .and_then(|l| l.iter().next().and_then(|s| s.stroke.clone()))
        .unwrap_or_default()
}

/// The index of `pen` in the shape's stroke styles, adding it if there is none. A gradient or
/// bitmap stroke gets no matrix (as legacy 5.5's scripts draw them); see [`stroke_style_over`] for
/// one drawn by hand.
pub fn stroke_style(s: &mut ide_model::Shape, pen: &Pen) -> u32 {
    stroke_style_over(s, pen, None)
}

/// [`stroke_style`], a gradient or bitmap stroke fitted to `area` (the edges it is drawn along) as
/// legacy 5.5's drawing tools fit it ([`fit_stroke_gradient`]).
pub fn stroke_style_over(s: &mut ide_model::Shape, pen: &Pen, area: Option<&[Seg]>) -> u32 {
    use ide_model::node::Wrapped;
    use ide_model::style::{Fill, Stroke, StrokeStyle};
    // A gradient or bitmap stroke's fill: fitted to what it is drawn along, else no matrix.
    let pen_fill: Option<Fill> = pen.paint.pattern.as_ref().map(|pat| {
        let mut f = fill_of(&pen.paint, area.unwrap_or(&[]));
        let m = match (pat, area) {
            (Pattern::Gradient(g), Some(a)) => fit_stroke_gradient(g.radial, a, pen.weight),
            (Pattern::Bitmap(b), Some(a)) => fit_bitmap(b.width, b.height, a),
            _ => None,
        };
        let w = m.map(|m| Wrapped::new("matrix", xfl_matrix(m)));
        match &mut f {
            Fill::Gradient(g) => g.matrix = w,
            Fill::Bitmap(b) => b.matrix = w,
            Fill::Solid(_) => {}
        }
        f
    });
    let list = s
        .strokes
        .get_or_insert_with(|| ide_model::List::new("strokes"));
    for st in list.iter() {
        let Some(k) = &st.stroke else { continue };
        if PenStyle::of(k) == pen.style
            && (k.solid_style.as_deref() == Some("hairline"))
                == (pen.more.hairline && pen.style.is_none())
            && (pen.style.is_some()
                || k.extra
                    .attrs
                    .iter()
                    .any(|(n, v)| n == "sharpCorners" && v == "true")
                    == pen.more.sharp)
            && (k.weight.unwrap_or(1.0) - pen.weight).abs() < 1e-9
            && k.scale_mode.as_deref().unwrap_or("none")
                == pen.more.scale.as_deref().unwrap_or("normal")
            && (k.pixel_hinting == Some(true)) == pen.more.hinting
            && k.miter_limit == pen.more.miter
            && k.caps == pen.caps
            && k.joints == pen.joints
            && match (k.fill.as_ref().and_then(|w| w.get()), &pen_fill) {
                (Some(Fill::Solid(c)), None) => same_solid(c, &pen.paint),
                (Some(f), Some(g)) => f == g,
                _ => false,
            }
        {
            return st.index.unwrap_or(0);
        }
    }
    let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
    list.push(StrokeStyle {
        index: Some(index),
        stroke: Some({
            let mut k = Stroke {
                kind: pen
                    .style
                    .as_ref()
                    .map_or_else(|| "SolidStroke".into(), |st| st.kind.clone()),
                // Scale None is written as no `scaleMode`.
                scale_mode: match pen.more.scale.as_deref() {
                    None => Some("normal".into()),
                    Some("none") => None,
                    Some(m) => Some(m.into()),
                },
                weight: (pen.weight != 1.0).then_some(pen.weight),
                solid_style: (pen.more.hairline && pen.style.is_none()).then(|| "hairline".into()),
                caps: pen.caps.clone(),
                joints: pen.joints.clone(),
                miter_limit: pen.more.miter,
                pixel_hinting: pen.more.hinting.then_some(true),
                fill: Some(Wrapped::new(
                    "fill",
                    pen_fill
                        .clone()
                        .unwrap_or_else(|| Fill::Solid(solid(&pen.paint))),
                )),
                ..Default::default()
            };
            // Legacy 5.5 writes `sharpCorners` after `weight` and the style's settings last;
            // dashed's `dash1` and `dash2` come first.
            if let Some(st) = &pen.style {
                let (first, mut rest): (Vec<_>, Vec<_>) = st
                    .attrs
                    .iter()
                    .cloned()
                    .partition(|(n, _)| n == "dash1" || n == "dash2");
                rest.sort();
                let mut order: Vec<&str> = first.iter().map(|(n, _)| n.as_str()).collect();
                // `pixelHinting` after `weight`, `sharpCorners` before `miterLimit`.
                order.extend([
                    "scaleMode",
                    "weight",
                    "pixelHinting",
                    "caps",
                    "joints",
                    "sharpCorners",
                    "miterLimit",
                ]);
                order.extend(rest.iter().map(|(n, _)| n.as_str()));
                k.meta = ide_model::xmlmap::Meta::with_attr_order(&order);
                k.extra.attrs.extend(first.iter().cloned());
                if st.sharp_corners {
                    k.extra.attrs.push(("sharpCorners".into(), "true".into()));
                }
                k.extra.attrs.extend(rest.iter().cloned());
            } else if pen.more.sharp {
                k.meta = ide_model::xmlmap::Meta::with_attr_order(&[
                    "scaleMode",
                    "weight",
                    "pixelHinting",
                    "caps",
                    "joints",
                    "sharpCorners",
                    "miterLimit",
                ]);
                k.extra.attrs.push(("sharpCorners".into(), "true".into()));
            }
            k
        }),
        ..Default::default()
    });
    index
}

/// Stores `m` as the shape's edges, drops the styles no edge uses and numbers the rest
/// from 1 in their order.
pub fn store(s: &mut ide_model::Shape, m: &Map) {
    use std::collections::HashMap;
    let mut fills_used: Vec<u32> = m.edges.iter().flat_map(|e| [e.fill0, e.fill1]).collect();
    let mut strokes_used: Vec<u32> = m.edges.iter().map(|e| e.stroke).collect();
    fills_used.sort_unstable();
    strokes_used.sort_unstable();
    let mut fill_map: HashMap<u32, u32> = HashMap::from([(0, 0)]);
    let mut stroke_map: HashMap<u32, u32> = HashMap::from([(0, 0)]);
    if let Some(list) = s.fills.as_mut() {
        list.items.retain(|it| match it {
            ide_model::Item::Typed(f) => fills_used.binary_search(&f.index.unwrap_or(0)).is_ok(),
            ide_model::Item::Other(_) => false,
        });
        for (n, f) in list.iter_mut().enumerate() {
            fill_map.insert(f.index.unwrap_or(0), n as u32 + 1);
            f.index = Some(n as u32 + 1);
        }
        if list.items.is_empty() {
            s.fills = None;
        }
    }
    if let Some(list) = s.strokes.as_mut() {
        list.items.retain(|it| match it {
            ide_model::Item::Typed(f) => strokes_used.binary_search(&f.index.unwrap_or(0)).is_ok(),
            ide_model::Item::Other(_) => false,
        });
        for (n, f) in list.iter_mut().enumerate() {
            stroke_map.insert(f.index.unwrap_or(0), n as u32 + 1);
            f.index = Some(n as u32 + 1);
        }
        if list.items.is_empty() {
            s.strokes = None;
        }
    }
    let renumbered = Map {
        edges: m
            .edges
            .iter()
            .map(|e| Edge {
                fill0: fill_map.get(&e.fill0).copied().unwrap_or(0),
                fill1: fill_map.get(&e.fill1).copied().unwrap_or(0),
                stroke: stroke_map.get(&e.stroke).copied().unwrap_or(0),
                ..*e
            })
            .collect(),
    };
    let mut list = s
        .edges
        .take()
        .unwrap_or_else(|| ide_model::List::new("edges"));
    let kept = kept_cubics(&list, m);
    list.items = to_edges(&renumbered)
        .into_iter()
        .chain(kept)
        .map(ide_model::Item::Typed)
        .collect();
    s.edges = Some(list);
}

/// The cubic source records (`cubics`) of `old` whose quadratic pieces are all still edges of `m`
/// (within a twip), as `<Edge cubics>` records of their own after the edges, as legacy 5.5 writes
/// them. Legacy 5.5's Subselection tool keeps editing those as cubics; the rest are dropped (legacy
/// 5.5 rebuilds cubics from the edges then).
fn kept_cubics(old: &ide_model::List<ide_model::Edge>, m: &Map) -> Vec<ide_model::Edge> {
    use ide_xfl::cubics;
    use std::collections::HashMap;
    let tw = |v: i64| (v as f64 / PER_TWIP as f64).round() as i64;
    let key_pt = |p: Pt| (tw(p.x), tw(p.y));
    let key_c = |p: cubics::P| (tw(i64::from(p.0.0)), tw(i64::from(p.1.0)));
    // Edges by their ends (whole twips), both ways round.
    type Ends = ((i64, i64), (i64, i64));
    let mut by_ends: HashMap<Ends, Vec<Option<Pt>>> = HashMap::new();
    for g in &m.edges {
        let (a, b) = (key_pt(g.seg.from), key_pt(g.seg.to));
        by_ends.entry((a, b)).or_default().push(g.seg.ctrl);
        by_ends.entry((b, a)).or_default().push(g.seg.ctrl);
    }
    let near = |a: Pt, b: cubics::P| {
        (a.x - i64::from(b.0.0)).abs() <= PER_TWIP && (a.y - i64::from(b.1.0)).abs() <= PER_TWIP
    };
    let mut out = Vec::new();
    for e in old.iter() {
        let Some(src) = e.cubics.as_deref() else {
            continue;
        };
        let Ok(recs) = cubics::parse(src) else {
            continue;
        };
        let keep: Vec<cubics::Record> = recs
            .into_iter()
            .filter(|r| {
                let q = r.quads();
                !q.is_empty()
                    && q.iter().all(|&(a, c, b)| {
                        by_ends.get(&(key_c(a), key_c(b))).is_some_and(|ctrls| {
                            ctrls.iter().any(|&k| match (k, c) {
                                (None, None) => true,
                                (Some(p), Some(q)) => near(p, q),
                                _ => false,
                            })
                        })
                    })
            })
            .collect();
        if !keep.is_empty() {
            out.push(ide_model::Edge {
                cubics: Some(cubics::write(&keep)),
                ..Default::default()
            });
        }
    }
    out
}

/// A gradient's or bitmap fill's placement, as the Gradient Transform tool shows it (in
/// the shape's pixels): its centre and the vectors from there to the middle of its right
/// and bottom edges (a gradient: its 1,638.4-pixel square; a bitmap: the image).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillFrame {
    pub centre: (f64, f64),
    pub ex: (f64, f64),
    pub ey: (f64, f64),
    pub kind: FrameKind,
    /// A radial gradient's focal point: −1…1 of the way along its x axis, in 255ths (legacy 5.5's
    /// `focalPointRatio`); 0 for other fills.
    pub focal: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FrameKind {
    Linear,
    Radial,
    /// A bitmap of this size (pixels).
    Bitmap(f64, f64),
}

/// Half the gradient square, in pixels.
const HALF: f64 = 819.2;

impl FillFrame {
    /// The frame of an XFL gradient or bitmap fill (`size`: the bitmap's size in pixels,
    /// for a bitmap fill).
    pub fn of(fill: &ide_model::style::Fill, size: Option<(f64, f64)>) -> Option<Self> {
        use ide_model::style::Fill;
        let focal = match fill {
            Fill::Gradient(g) if g.kind == "RadialGradient" => g.focal_point_ratio.unwrap_or(0.0),
            _ => 0.0,
        };
        let (m, kind, scale) = match fill {
            Fill::Gradient(g) => (
                &g.matrix,
                if g.kind == "RadialGradient" {
                    FrameKind::Radial
                } else {
                    FrameKind::Linear
                },
                1.0,
            ),
            Fill::Bitmap(b) => {
                let (w, h) = size?;
                (&b.matrix, FrameKind::Bitmap(w, h), 20.0)
            }
            Fill::Solid(_) => return None,
        };
        let v = m
            .as_ref()
            .and_then(|w| w.get())
            .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
        let (a, b, c, d) = (v[0] / scale, v[1] / scale, v[2] / scale, v[3] / scale);
        let (cu, cv, hu, hv) = match kind {
            FrameKind::Bitmap(w, h) => (w / 2.0, h / 2.0, w / 2.0, h / 2.0),
            _ => (0.0, 0.0, HALF, HALF),
        };
        Some(Self {
            centre: (a * cu + c * cv + v[4], b * cu + d * cv + v[5]),
            ex: (a * hu, b * hu),
            ey: (c * hv, d * hv),
            kind,
            focal,
        })
    }

    /// The XFL matrix for this frame: scales in 16.16 fixed point, translations whole twips.
    pub fn matrix(&self) -> [f64; 6] {
        let (cu, cv, hu, hv, scale) = match self.kind {
            FrameKind::Bitmap(w, h) => (w / 2.0, h / 2.0, w / 2.0, h / 2.0, 20.0),
            _ => (0.0, 0.0, HALF, HALF, 1.0),
        };
        let (a, b) = (self.ex.0 / hu, self.ex.1 / hu);
        let (c, d) = (self.ey.0 / hv, self.ey.1 / hv);
        let tx = self.centre.0 - a * cu - c * cv;
        let ty = self.centre.1 - b * cu - d * cv;
        let fixed = |v: f64| (v * scale * 65536.0).round() / 65536.0;
        let twip = |v: f64| (v * 20.0).round() / 20.0;
        [fixed(a), fixed(b), fixed(c), fixed(d), twip(tx), twip(ty)]
    }

    /// Moved by (`dx`, `dy`).
    pub fn moved(self, dx: f64, dy: f64) -> Self {
        Self {
            centre: (self.centre.0 + dx, self.centre.1 + dy),
            ..self
        }
    }

    /// The width handle dragged to `p`: the x axis stretched (or flipped) to reach `p`'s
    /// projection on it.
    pub fn width_to(self, p: (f64, f64)) -> Self {
        Self {
            ex: Self::stretch(self.centre, self.ex, p),
            ..self
        }
    }

    /// The height handle dragged to `p`.
    pub fn height_to(self, p: (f64, f64)) -> Self {
        Self {
            ey: Self::stretch(self.centre, self.ey, p),
            ..self
        }
    }

    /// The width handle on the left edge (bitmaps) dragged to `p`.
    pub fn width_left_to(self, p: (f64, f64)) -> Self {
        let e = Self::stretch(self.centre, (-self.ex.0, -self.ex.1), p);
        Self {
            ex: (-e.0, -e.1),
            ..self
        }
    }

    /// `p` in the frame's own coordinates: (u, v) with `p = centre + u·ex + v·ey`.
    pub fn local(&self, p: (f64, f64)) -> Option<(f64, f64)> {
        let det = self.ex.0 * self.ey.1 - self.ex.1 * self.ey.0;
        if det.abs() < 1e-12 {
            return None;
        }
        let (x, y) = (p.0 - self.centre.0, p.1 - self.centre.1);
        Some((
            (x * self.ey.1 - y * self.ey.0) / det,
            (self.ex.0 * y - self.ex.1 * x) / det,
        ))
    }

    /// Where the focal point is (on the x axis).
    pub fn focal_point(&self) -> (f64, f64) {
        (
            self.centre.0 + self.ex.0 * self.focal,
            self.centre.1 + self.ex.1 * self.focal,
        )
    }

    /// The focal handle dragged to `p`: the focal point goes to `p`'s place along the x axis, in
    /// whole 255ths toward the centre, at most the radius either way (the pointer, not the drag's
    /// distance, places it).
    pub fn focal_to(self, p: (f64, f64)) -> Self {
        let Some((u, _)) = self.local(p) else {
            return self;
        };
        Self {
            focal: (u * 255.0).trunc().clamp(-255.0, 255.0) / 255.0,
            ..self
        }
    }

    /// The skew handle on the top edge (bitmaps) dragged to `p`: the top edge slides along
    /// the x axis to `p` and the bottom edge the other way; the centre stays.
    pub fn skew_top_to(self, p: (f64, f64)) -> Self {
        let Some((u, _)) = self.local(p) else {
            return self;
        };
        Self {
            ey: (self.ey.0 - u * self.ex.0, self.ey.1 - u * self.ex.1),
            ..self
        }
    }

    /// The skew handle on the right edge (bitmaps) dragged to `p`: the right edge slides
    /// along the y axis to `p` and the left edge the other way.
    pub fn skew_right_to(self, p: (f64, f64)) -> Self {
        let Some((_, v)) = self.local(p) else {
            return self;
        };
        Self {
            ex: (self.ex.0 + v * self.ey.0, self.ex.1 + v * self.ey.1),
            ..self
        }
    }

    fn stretch(c: (f64, f64), e: (f64, f64), p: (f64, f64)) -> (f64, f64) {
        let l2 = e.0 * e.0 + e.1 * e.1;
        if l2 == 0.0 {
            return e;
        }
        let s = ((p.0 - c.0) * e.0 + (p.1 - c.1) * e.1) / l2;
        // Never quite to nothing (the matrix would lose its axis).
        let s = if s.abs() < 1e-3 {
            1e-3f64.copysign(s)
        } else {
            s
        };
        (e.0 * s, e.1 * s)
    }

    /// The handle at `from` dragged to `to`: both axes scaled by the change in distance
    /// from the centre (the size handle).
    pub fn sized(self, from: (f64, f64), to: (f64, f64)) -> Self {
        let d = |p: (f64, f64)| (p.0 - self.centre.0).hypot(p.1 - self.centre.1);
        let s = (d(to) / d(from).max(1e-9)).max(1e-3);
        Self {
            ex: (self.ex.0 * s, self.ex.1 * s),
            ey: (self.ey.0 * s, self.ey.1 * s),
            ..self
        }
    }

    /// The handle at `from` dragged to `to`: both axes turned about the centre by the
    /// change in angle (the rotation handle).
    pub fn rotated(self, from: (f64, f64), to: (f64, f64)) -> Self {
        let ang = |p: (f64, f64)| (p.1 - self.centre.1).atan2(p.0 - self.centre.0);
        let t = ang(to) - ang(from);
        let r = |v: (f64, f64)| (v.0 * t.cos() - v.1 * t.sin(), v.0 * t.sin() + v.1 * t.cos());
        Self {
            ex: r(self.ex),
            ey: r(self.ey),
            ..self
        }
    }

    /// `m` (`a b c d tx ty`, pixels) applied to the frame: for a fill inside an element with
    /// that matrix, its frame on the stage.
    pub fn transformed(self, m: [f64; 6]) -> Self {
        let p = |v: (f64, f64)| {
            (
                m[0] * v.0 + m[2] * v.1 + m[4],
                m[1] * v.0 + m[3] * v.1 + m[5],
            )
        };
        let l = |v: (f64, f64)| (m[0] * v.0 + m[2] * v.1, m[1] * v.0 + m[3] * v.1);
        Self {
            centre: p(self.centre),
            ex: l(self.ex),
            ey: l(self.ey),
            ..self
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    fn grad(radial: bool, m: [f64; 6]) -> ide_model::style::Fill {
        let p = Paint {
            pattern: Some(Pattern::Gradient(GradientPaint::two(
                radial, "#000000", "#FFFFFF",
            ))),
            ..Paint::solid("#000000")
        };
        let mut f = fill_of(&p, &[]);
        if let ide_model::style::Fill::Gradient(g) = &mut f {
            g.matrix = Some(ide_model::node::Wrapped::new("matrix", xfl_matrix(m)));
        }
        f
    }

    #[test]
    fn frames_round_trip() {
        // Legacy 5.5's fitted linear gradient over a 100 × 60 rectangle centred at (75, 179).
        let m = [0.06103515625, 0.0, 0.0, 0.03662109375, 75.0, 179.0];
        let f = FillFrame::of(&grad(false, m), None).unwrap();
        assert!((f.centre.0 - 75.0).abs() < 1e-9 && (f.centre.1 - 179.0).abs() < 1e-9);
        assert!((f.ex.0 - 50.0).abs() < 1e-6 && (f.ey.1 - 30.0).abs() < 1e-6);
        assert_eq!(f.matrix(), m);
        // A bitmap fill: 40 × 30 at 1:1, centred at (75, 179).
        let bm = ide_model::style::Fill::Bitmap(ide_model::style::BitmapFill {
            matrix: Some(ide_model::node::Wrapped::new(
                "matrix",
                xfl_matrix([20.0, 0.0, 0.0, 20.0, 55.0, 164.0]),
            )),
            ..Default::default()
        });
        let b = FillFrame::of(&bm, Some((40.0, 30.0))).unwrap();
        assert_eq!(b.centre, (75.0, 179.0));
        assert_eq!((b.ex, b.ey), ((20.0, 0.0), (0.0, 15.0)));
        assert_eq!(b.matrix(), [20.0, 0.0, 0.0, 20.0, 55.0, 164.0]);
    }

    #[test]
    fn handles_edit_the_frame() {
        let f = FillFrame {
            centre: (100.0, 100.0),
            ex: (50.0, 0.0),
            ey: (0.0, 30.0),
            kind: FrameKind::Radial,
            focal: 0.0,
        };
        assert_eq!(f.moved(5.0, -5.0).centre, (105.0, 95.0));
        assert_eq!(f.width_to((200.0, 140.0)).ex, (100.0, 0.0));
        assert_eq!(f.height_to((0.0, 160.0)).ey, (0.0, 60.0));
        let s = f.sized((150.0, 100.0), (175.0, 100.0));
        assert_eq!((s.ex, s.ey), ((75.0, 0.0), (0.0, 45.0)));
        let r = f.rotated((150.0, 100.0), (100.0, 150.0));
        assert!((r.ex.0).abs() < 1e-9 && (r.ex.1 - 50.0).abs() < 1e-9);
        assert!((r.ey.0 + 30.0).abs() < 1e-9 && (r.ey.1).abs() < 1e-9);
        // A rotated frame's matrix.
        let m = r.matrix();
        assert_eq!(m[4], 100.0);
        assert!((m[1] - 50.0 / 819.2).abs() < 1e-4 && (m[2] + 30.0 / 819.2).abs() < 1e-4);
    }

    /// Flow and Linear RGB written as legacy 5.5 writes them: `spreadMethod` only for Reflect and
    /// Repeat, then `interpolationMethod`.
    #[test]
    fn flow_and_linear_rgb() {
        let fill = |flow, linear_rgb| {
            let p = Paint {
                pattern: Some(Pattern::Gradient(GradientPaint {
                    flow,
                    linear_rgb,
                    ..GradientPaint::two(false, "#FF0000", "#0000FF")
                })),
                ..Paint::solid("#FF0000")
            };
            let ide_model::style::Fill::Gradient(g) = fill_of(&p, &[]) else {
                panic!("not a gradient")
            };
            (g.spread_method, g.interpolation_method)
        };
        assert_eq!(fill(Flow::Extend, false), (None, None));
        assert_eq!(
            fill(Flow::Reflect, true),
            (Some("reflect".into()), Some("linearRGB".into()))
        );
        assert_eq!(fill(Flow::Repeat, false), (Some("repeat".into()), None));
    }

    /// Focal and skew handles, as legacy 5.5 moved them.
    #[test]
    fn focal_and_skew() {
        // Legacy 5.5's radial gradient: radius 111.53 px turned 60°, centre (250, 170).
        let m = [
            0.0680694580078125,
            0.1179046630859375,
            -0.1179046630859375,
            0.0680694580078125,
            250.0,
            170.0,
        ];
        let f = FillFrame::of(&grad(true, m), None).unwrap();
        let (c, s) = (60f64.to_radians().cos(), 60f64.to_radians().sin());
        let at = |d: f64, off: (f64, f64)| (250.0 + d * c + off.0, 170.0 + d * s + off.1);
        // Pointer at 30 px along the (unturned) axis gave 68; on the turned axis the
        // pointer's projection counts: 81.39 px gave 186, 90.59 px 207; past the rim 255;
        // −55.57 px −127.
        let unturned = FillFrame {
            ex: (111.53, 0.0),
            ey: (0.0, 111.53),
            ..f
        };
        assert_eq!(unturned.focal_to((280.0, 163.0)).focal, 68.0 / 255.0);
        assert_eq!(f.focal_to((295.0, 238.0)).focal, 186.0 / 255.0);
        assert_eq!(f.focal_to((303.0, 244.0)).focal, 207.0 / 255.0);
        assert_eq!(f.focal_to(at(200.0, (0.0, 0.0))).focal, 1.0);
        assert_eq!(f.focal_to((222.0, 122.0)).focal, -127.0 / 255.0);
        // A bitmap 40 × 40 at 2.5×, centred at (400, 140): the top skew handle 30 px right,
        // then the right one 20 px down.
        let bm = ide_model::style::Fill::Bitmap(ide_model::style::BitmapFill {
            matrix: Some(ide_model::node::Wrapped::new(
                "matrix",
                xfl_matrix([50.0, 0.0, 0.0, 50.0, 350.0, 90.0]),
            )),
            ..Default::default()
        });
        let b = FillFrame::of(&bm, Some((40.0, 40.0))).unwrap();
        let b = b.skew_top_to((430.0, 90.0));
        assert_eq!(b.matrix(), [50.0, 0.0, -30.0, 50.0, 380.0, 90.0]);
        let b = b.skew_right_to((450.0, 160.0));
        assert_eq!(b.matrix(), [38.0, 20.0, -30.0, 50.0, 392.0, 70.0]);
        // The left width handle.
        let w = FillFrame::of(&bm, Some((40.0, 40.0)))
            .unwrap()
            .width_left_to((330.0, 140.0));
        assert_eq!(w.ex, (70.0, 0.0));
    }
}
