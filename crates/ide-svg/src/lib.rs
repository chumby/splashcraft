//! SVG import: an SVG document, parsed and simplified by the resvg project's `usvg` (every shape a
//! path, styles resolved, `use` expanded, gradient units in user space), as legacy 5.5 drawing
//! objects, one per painted path, bottom first. Legacy 5.5 has no SVG import; this follows its
//! Illustrator import, which also makes each path a drawing object.
//!
//! Converted: paths (lines, quadratics; cubics as quadratics within a twentieth of a pixel, snapped
//! to twips as legacy 5.5's drawing tools do), fills (nonzero and even-odd), solid colours, linear
//! and radial gradients with their exact geometry and spread method, strokes (width under the
//! path's transform, caps, joins), fill, stroke, stop and group opacity (multiplied into the
//! colours), clip paths (each shape cropped to the union of the clip's shapes, as Combine Objects ▸
//! Crop does), and PNG and JPEG images (bitmaps for the library: an instance each, or, under a clip
//! path, a rectangle filled with the bitmap and cropped), SVG images (converted in place), filled
//! open paths (closed, as SVG fills them), and masks: of solid shapes, exactly (the content cropped
//! to each mask shape's visible area, at its luminance or alpha as opacity; strokes the crop cuts
//! become fills, as Convert Lines to Fills makes them); softer ones (gradients, images) by drawing
//! the masked group into a bitmap with resvg, as GIF and WebP images are. Groups with a blend mode
//! legacy 5.5 has (multiply, screen, overlay, darken, lighten, hard light, difference) or a lone
//! Gaussian blur or drop shadow filter become movie clips whose instances carry them
//! ([`Imported::clips`]). Left out, each with a note: text when no fonts are given, other filters
//! and blend modes, and pattern strokes. Pattern fills become repeating bitmap fills of one tile
//! drawn by resvg. Images seen through opacity are put in a movie clip with that alpha. Gradient
//! strokes are FLA gradient strokes. Text, given fonts ([`convert_with_fonts`]), is laid out and
//! shaped by usvg and imported as outlines.

use ide_geom::xfl::{Paint, Pen};
use ide_geom::{Edge, Map, Pt, Seg};
mod import;

pub use import::import;

use ide_model::PageElement;
use usvg::tiny_skia_path::PathSegment;

/// An SVG as drawing objects.
#[derive(Debug, Default)]
pub struct Imported {
    /// Drawing objects (`DOMShape isDrawingObject`), bottom first, in stage pixels with
    /// the SVG's origin at (0, 0).
    pub elements: Vec<PageElement>,
    /// What was left out, once per kind.
    pub notes: Vec<String>,
    /// The images, for the library: a name each (`image 1.png`; elements refer to it as
    /// the bitmap's library name) and the PNG or JPEG file.
    pub bitmaps: Vec<(String, Vec<u8>)>,
    /// The document's size in pixels.
    pub size: (f64, f64),
    /// Groups with a blend mode or filters legacy 5.5 has: each becomes a movie clip (these
    /// elements, its timeline) whose instance has them. The instance is among the elements (or
    /// another clip's) with this `id` as its library name, for the caller to rename.
    /// Inner clips come before the clips holding them.
    pub clips: Vec<Clip>,
}

/// A group drawn through a movie clip, for its blend mode or filters.
#[derive(Debug)]
pub struct Clip {
    pub id: String,
    pub elements: Vec<PageElement>,
    /// Legacy 5.5's `blendMode` (`multiply`, …).
    pub blend: Option<&'static str>,
    pub filters: Vec<ClipFilter>,
    /// An Alpha colour effect (0–1): an image's opacity, which a bitmap can't have.
    pub alpha: Option<f64>,
}

/// The elements from `start` on, moved into a new clip (its instance in their place).
fn wrap_clip(
    out: &mut Imported,
    start: usize,
    blend: Option<&'static str>,
    filters: Vec<ClipFilter>,
    alpha: Option<f64>,
) {
    let elements: Vec<PageElement> = out.elements.drain(start..).collect();
    if elements.is_empty() {
        return;
    }
    let id = format!("#clip {}", out.clips.len() + 1);
    out.elements.push(PageElement::SymbolInstance(
        ide_model::element::SymbolInstance {
            library_item_name: Some(id.clone()),
            ..Default::default()
        },
    ));
    out.clips.push(Clip {
        id,
        elements,
        blend,
        filters,
        alpha,
    });
}

/// An FLA filter: its XFL element (`BlurFilter`, `DropShadowFilter`) and properties by
/// their JSFL names (`blurX`, `angle`, `color` as `#RRGGBBAA`, …).
#[derive(Debug, Clone, PartialEq)]
pub struct ClipFilter {
    pub kind: &'static str,
    pub props: Vec<(&'static str, Prop)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prop {
    Num(f64),
    Str(String),
}

/// SVG's blend mode as legacy 5.5's, where legacy 5.5 has it.
fn legacy_blend(b: usvg::BlendMode) -> Result<Option<&'static str>, ()> {
    use usvg::BlendMode as B;
    Ok(Some(match b {
        B::Normal => return Ok(None),
        B::Multiply => "multiply",
        B::Screen => "screen",
        B::Overlay => "overlay",
        B::Darken => "darken",
        B::Lighten => "lighten",
        B::HardLight => "hardlight",
        B::Difference => "difference",
        _ => return Err(()),
    }))
}

/// A Gaussian blur's standard deviation (pixels) as an FLA blur size at high quality:
/// three box passes of width w spread as σ² = (w² − 1) / 4 (Ruffle's box blur), so
/// w = √(4σ² + 1); none for no blur.
fn blur_size(sigma: f64) -> f64 {
    if sigma <= 0.0 {
        return 0.0;
    }
    ((4.0 * sigma * sigma + 1.0).sqrt() * 100.0).round() / 100.0
}

/// What a filter step makes, as far as legacy 5.5's filters go.
#[derive(Clone, Copy, Debug)]
enum Fx {
    /// The group as drawn, blurred by (σx, σy) (0 for not at all).
    Source(f64, f64),
    /// A flood of colour (RGB, alpha).
    Flood([u8; 3], f64),
    /// The group's silhouette in one colour: RGB, alpha, blur (σ), offset.
    Shadow([u8; 3], f64, (f64, f64), (f64, f64)),
    /// A shadow under the group as drawn.
    Drop([u8; 3], f64, (f64, f64), (f64, f64)),
}

/// A filter's steps worked through for what legacy 5.5 can do: a blur of the group, or a drop
/// shadow under it however it is built (`feDropShadow`; Inkscape's flood, composite, blur, offset
/// and composite or merge; a colour matrix on the alpha). `None` otherwise.
fn filter_effect(f: &usvg::filter::Filter) -> Option<Fx> {
    use std::collections::HashMap;
    use usvg::filter::{ColorMatrixKind, CompositeOperator, Input, Kind};
    let mut results: HashMap<&str, Fx> = HashMap::new();
    let mut last: Option<Fx> = None;
    let rgb = |c: usvg::Color| [c.red, c.green, c.blue];
    for p in f.primitives() {
        let get = |i: &Input| -> Option<Fx> {
            match i {
                Input::SourceGraphic => Some(Fx::Source(0.0, 0.0)),
                Input::SourceAlpha => Some(Fx::Shadow([0; 3], 1.0, (0.0, 0.0), (0.0, 0.0))),
                Input::Reference(r) => results.get(r.as_str()).copied(),
            }
        };
        let blur = |a: (f64, f64), b: (f64, f64)| (a.0.hypot(b.0), a.1.hypot(b.1));
        let v = match p.kind() {
            Kind::GaussianBlur(b) => {
                let s = (
                    f64::from(b.std_dev_x().get()),
                    f64::from(b.std_dev_y().get()),
                );
                match get(b.input())? {
                    Fx::Source(x, y) => {
                        let (x, y) = blur((x, y), s);
                        Fx::Source(x, y)
                    }
                    Fx::Shadow(c, a, bl, off) => Fx::Shadow(c, a, blur(bl, s), off),
                    _ => return None,
                }
            }
            Kind::Offset(o) => match get(o.input())? {
                Fx::Shadow(c, a, bl, off) => Fx::Shadow(
                    c,
                    a,
                    bl,
                    (off.0 + f64::from(o.dx()), off.1 + f64::from(o.dy())),
                ),
                _ => return None,
            },
            Kind::Flood(fl) => Fx::Flood(rgb(fl.color()), f64::from(fl.opacity().get())),
            Kind::ColorMatrix(m) => {
                // Every colour a constant, alpha scaled: a silhouette in that colour.
                let ColorMatrixKind::Matrix(v) = m.kind() else {
                    return None;
                };
                let zero = |r: usize| v[r * 5..r * 5 + 4].iter().all(|x| *x == 0.0);
                if !(zero(0) && zero(1) && zero(2))
                    || v[15..18].iter().any(|x| *x != 0.0)
                    || v[19] != 0.0
                {
                    return None;
                }
                let c = [v[4], v[9], v[14]].map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
                let k = f64::from(v[18]);
                match get(m.input())? {
                    Fx::Source(..) => Fx::Shadow(c, k, (0.0, 0.0), (0.0, 0.0)),
                    Fx::Shadow(_, a, bl, off) => Fx::Shadow(c, a * k, bl, off),
                    _ => return None,
                }
            }
            Kind::Composite(c) => match (c.operator(), get(c.input1())?, get(c.input2())?) {
                // A flood cut to the silhouette: the shadow's colour.
                (CompositeOperator::In, Fx::Flood(col, a), Fx::Source(0.0, 0.0)) => {
                    Fx::Shadow(col, a, (0.0, 0.0), (0.0, 0.0))
                }
                (CompositeOperator::In, Fx::Flood(col, a), Fx::Shadow(_, b, bl, off)) => {
                    Fx::Shadow(col, a * b, bl, off)
                }
                // The group over its shadow.
                (CompositeOperator::Over, Fx::Source(0.0, 0.0), Fx::Shadow(col, a, bl, off)) => {
                    Fx::Drop(col, a, bl, off)
                }
                _ => return None,
            },
            Kind::Merge(m) => {
                let ins: Vec<Fx> = m.inputs().iter().map(get).collect::<Option<_>>()?;
                match ins[..] {
                    [Fx::Shadow(col, a, bl, off), Fx::Source(x, y)] if x == 0.0 && y == 0.0 => {
                        Fx::Drop(col, a, bl, off)
                    }
                    _ => return None,
                }
            }
            Kind::DropShadow(d) => match get(d.input())? {
                Fx::Source(x, y) if x == 0.0 && y == 0.0 => Fx::Drop(
                    rgb(d.color()),
                    f64::from(d.opacity().get()),
                    (
                        f64::from(d.std_dev_x().get()),
                        f64::from(d.std_dev_y().get()),
                    ),
                    (f64::from(d.dx()), f64::from(d.dy())),
                ),
                _ => return None,
            },
            _ => return None,
        };
        results.insert(p.result(), v);
        last = Some(v);
    }
    last
}

/// A group's filters as legacy 5.5's (see [`filter_effect`]), in stage pixels (`sx`, `sy`: the
/// group's scale). `None` when one of them is something else.
fn legacy_filters(g: &usvg::Group, sx: f64, sy: f64) -> Option<Vec<ClipFilter>> {
    let mut out = Vec::new();
    for f in g.filters() {
        match filter_effect(f)? {
            Fx::Source(x, y) if x > 0.0 || y > 0.0 => out.push(ClipFilter {
                kind: "BlurFilter",
                props: vec![
                    ("blurX", Prop::Num(blur_size(x * sx))),
                    ("blurY", Prop::Num(blur_size(y * sy))),
                    ("quality", Prop::Str("high".into())),
                ],
            }),
            Fx::Source(..) => {}
            Fx::Drop(c, a, (bx, by), (dx, dy)) => {
                let (dx, dy) = (dx * sx, dy * sy);
                let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
                out.push(ClipFilter {
                    kind: "DropShadowFilter",
                    props: vec![
                        ("blurX", Prop::Num(blur_size(bx * sx))),
                        ("blurY", Prop::Num(blur_size(by * sy))),
                        ("quality", Prop::Str("high".into())),
                        (
                            "distance",
                            Prop::Num((dx.hypot(dy) * 100.0).round() / 100.0),
                        ),
                        (
                            "angle",
                            Prop::Num(dy.atan2(dx).to_degrees().rem_euclid(360.0)),
                        ),
                        (
                            "color",
                            Prop::Str(format!("#{:02X}{:02X}{:02X}{a:02X}", c[0], c[1], c[2])),
                        ),
                    ],
                });
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Where text finds its fonts: a family name, bold and italic to a font file's bytes and the face's
/// index in it. Generic CSS families come as legacy 5.5's device font names (`_serif`, `_sans`,
/// `_typewriter`); an empty name asks for any font at all.
pub type Fonts = dyn Fn(&str, bool, bool) -> Option<(Vec<u8>, u32)> + Send + Sync;

/// Converts SVG (or SVGZ) bytes, without fonts (text is left out, with a note).
pub fn convert(bytes: &[u8]) -> Result<Imported, String> {
    convert_with_fonts(bytes, None)
}

/// The names a CSS family is asked for by: generic ones as legacy 5.5's device fonts (which the
/// caller resolves to the machine's faces), cursive and fantasy as common faces, then sans.
fn generic(f: &usvg::FontFamily) -> Vec<String> {
    let names: &[&str] = match f {
        usvg::FontFamily::Serif => &["_serif"],
        usvg::FontFamily::SansSerif => &["_sans"],
        usvg::FontFamily::Monospace => &["_typewriter"],
        usvg::FontFamily::Cursive => &["Comic Sans MS", "Apple Chancery", "_sans"],
        usvg::FontFamily::Fantasy => &["Impact", "Papyrus", "_sans"],
        usvg::FontFamily::Named(n) => return vec![n.clone()],
    };
    names.iter().map(|s| (*s).to_owned()).collect()
}

/// usvg's font resolver over `fonts`: each face asked for is loaded into its database once
/// (only the faces the SVG's text uses are read).
fn resolver(fonts: &Fonts) -> usvg::FontResolver<'_> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use usvg::fontdb::{Database, ID, Source};
    // (family, bold, italic) to the face loaded for it (None: none there).
    type Loaded = HashMap<(String, bool, bool), Option<ID>>;
    let loaded: Arc<Mutex<Loaded>> = Arc::default();
    let load = move |name: &str, bold: bool, italic: bool, db: &mut Arc<Database>| {
        let key = (name.to_owned(), bold, italic);
        let mut loaded = loaded.lock().ok()?;
        if let Some(id) = loaded.get(&key) {
            return *id;
        }
        let id = fonts(name, bold, italic).and_then(|(data, index)| {
            let ids = Arc::make_mut(db).load_font_source(Source::Binary(Arc::new(data)));
            ids.get(index as usize).or(ids.first()).copied()
        });
        loaded.insert(key, id);
        id
    };
    let load = Arc::new(load);
    let fallback = Arc::clone(&load);
    usvg::FontResolver {
        select_font: Box::new(move |font, db| {
            let bold = font.weight() >= 600;
            let italic = font.style() != usvg::FontStyle::Normal;
            font.families()
                .iter()
                .flat_map(generic)
                .find_map(|name| load(&name, bold, italic, db))
                .or_else(|| load("", bold, italic, db))
        }),
        // A character the chosen face lacks: any font that has it, else none.
        select_fallback: Box::new(move |c, used, db| {
            let id = fallback("", false, false, db)?;
            let has = db
                .with_face_data(id, |data, i| {
                    ttf_parser::Face::parse(data, i).is_ok_and(|f| f.glyph_index(c).is_some())
                })
                .unwrap_or(false);
            (has && !used.contains(&id)).then_some(id)
        }),
    }
}

/// Converts SVG (or SVGZ) bytes. Text is laid out with `fonts` and imported as outlines
/// (drawing objects, as Break Apart twice leaves text); without fonts it is left out.
pub fn convert_with_fonts(bytes: &[u8], fonts: Option<&Fonts>) -> Result<Imported, String> {
    let mut opt = usvg::Options::default();
    if let Some(f) = fonts {
        opt.font_resolver = resolver(f);
    }
    let tree = usvg::Tree::from_data(bytes, &opt).map_err(|e| e.to_string())?;
    let mut out = Imported {
        size: (
            f64::from(tree.size().width()),
            f64::from(tree.size().height()),
        ),
        ..Default::default()
    };
    // Text that found no font is dropped by usvg; say so.
    if fonts.is_none() && contains(bytes, b"<text") {
        note(
            &mut out.notes,
            "Text is left out (no fonts here; convert it to outlines first).",
        );
    }
    let cx = Ctx {
        base: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        opacity: 1.0,
        clips: Vec::new(),
    };
    group(tree.root(), &cx, &mut out);
    Ok(out)
}

/// What a node inherits: a transform before its own absolute one (an SVG image's
/// placement), the opacity of its groups, and the clip regions it lies in (edge units).
#[derive(Clone)]
struct Ctx {
    base: M,
    opacity: f64,
    clips: Vec<Map>,
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn note(notes: &mut Vec<String>, n: &str) {
    if !notes.iter().any(|x| x == n) {
        notes.push(n.to_owned());
    }
}

fn group(g: &usvg::Group, cx: &Ctx, out: &mut Imported) {
    let mut cx = cx.clone();
    cx.opacity *= f64::from(g.opacity().get());
    if let Some(cp) = g.clip_path() {
        // The clip is in the user space the group's own transform makes.
        let region = clip_region(cp, concat(cx.base, m_of(g.abs_transform())));
        cx.clips.push(region);
    }
    // A blend mode or filters legacy 5.5 has: the group goes into a movie clip with them.
    let blend = legacy_blend(g.blend_mode()).unwrap_or_else(|()| {
        note(
            &mut out.notes,
            "Blend modes SWF lacks (color dodge, soft light…) are drawn as normal.",
        );
        None
    });
    let filters = if g.filters().is_empty() {
        Vec::new()
    } else {
        let m = concat(cx.base, m_of(g.abs_transform()));
        legacy_filters(g, m[0].hypot(m[1]), m[2].hypot(m[3])).unwrap_or_else(|| {
            note(
                &mut out.notes,
                "Filters other than a lone blur or drop shadow are left out.",
            );
            Vec::new()
        })
    };
    if blend.is_none() && filters.is_empty() {
        children(g, &cx, out);
        return;
    }
    let start = out.elements.len();
    children(g, &cx, out);
    wrap_clip(out, start, blend, filters, None);
}

/// A group's children, converted into `out`.
fn children(g: &usvg::Group, cx: &Ctx, out: &mut Imported) {
    let cx = cx.clone();
    for n in g.children() {
        match n {
            usvg::Node::Group(c) if c.mask().is_some() => masked(n, c, &cx, out),
            usvg::Node::Group(c) => group(c, &cx, out),
            usvg::Node::Path(p) => {
                if p.is_visible() {
                    path(p, &cx, out);
                }
            }
            usvg::Node::Image(i) => {
                if i.is_visible() {
                    image(n, i, &cx, out);
                }
            }
            // Laid out and shaped by usvg: its glyphs as paths.
            usvg::Node::Text(t) => group(t.flattened(), &cx, out),
        }
    }
}

/// An affine matrix: x' = a x + c y + tx, y' = b x + d y + ty.
type M = [f64; 6];

fn m_of(t: usvg::Transform) -> M {
    [t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(f64::from)
}

/// `p` then `q` (q ∘ p).
fn concat(q: M, p: M) -> M {
    [
        q[0] * p[0] + q[2] * p[1],
        q[1] * p[0] + q[3] * p[1],
        q[0] * p[2] + q[2] * p[3],
        q[1] * p[2] + q[3] * p[3],
        q[0] * p[4] + q[2] * p[5] + q[4],
        q[1] * p[4] + q[3] * p[5] + q[5],
    ]
}

fn apply(m: M, (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Edge units (1/256 twip) per pixel.
const K: f64 = 20.0 * 256.0;

fn hex(c: usvg::Color) -> String {
    format!("#{:02X}{:02X}{:02X}", c.red, c.green, c.blue)
}

/// A path's outline through `m`: segments (edge units, snapped to twips), polygons
/// (pixels, for the fill rule), and the lines that close its open subpaths (a fill closes
/// them; a stroke doesn't draw them).
type Outline = (Vec<Seg>, Vec<Vec<(f64, f64)>>, Vec<Seg>);

fn outline(data: &usvg::tiny_skia_path::Path, m: M) -> Outline {
    let mut segs: Vec<Seg> = Vec::new();
    let mut closers: Vec<Seg> = Vec::new();
    let mut open = false;
    let mut polys: Vec<Vec<(f64, f64)>> = Vec::new();
    let px = |x: f32, y: f32| apply(m, (f64::from(x), f64::from(y)));
    let snap = |(x, y): (f64, f64)| Pt::snapped(x * K, y * K);
    let (mut start, mut cur) = ((0.0, 0.0), (0.0, 0.0));
    let line = |segs: &mut Vec<Seg>, a: (f64, f64), b: (f64, f64)| {
        let (f, t) = (snap(a), snap(b));
        if f != t {
            segs.push(Seg::line(f, t));
        }
    };
    for s in data.segments() {
        match s {
            PathSegment::MoveTo(q) => {
                if open {
                    line(&mut closers, cur, start);
                }
                open = true;
                cur = px(q.x, q.y);
                start = cur;
                polys.push(vec![cur]);
            }
            PathSegment::LineTo(q) => {
                let to = px(q.x, q.y);
                line(&mut segs, cur, to);
                cur = to;
                if let Some(pl) = polys.last_mut() {
                    pl.push(cur);
                }
            }
            PathSegment::QuadTo(c, q) => {
                let (c, to) = (px(c.x, c.y), px(q.x, q.y));
                let (f, k, t) = (snap(cur), snap(c), snap(to));
                if f != t {
                    segs.push(if k == f || k == t {
                        Seg::line(f, t)
                    } else {
                        Seg::quad(f, k, t)
                    });
                }
                if let Some(pl) = polys.last_mut() {
                    for i in 1..=8 {
                        let u = f64::from(i) / 8.0;
                        let v = 1.0 - u;
                        pl.push((
                            v * v * cur.0 + 2.0 * v * u * c.0 + u * u * to.0,
                            v * v * cur.1 + 2.0 * v * u * c.1 + u * u * to.1,
                        ));
                    }
                }
                cur = to;
            }
            PathSegment::CubicTo(c1, c2, q) => {
                let (c1, c2, to) = (px(c1.x, c1.y), px(c2.x, c2.y), px(q.x, q.y));
                let tw = |p: (f64, f64)| (p.0 * 20.0, p.1 * 20.0);
                // Within a twentieth of a pixel (one twip).
                segs.extend(ide_geom::pen::cubic_segs(
                    [tw(cur), tw(c1), tw(c2), tw(to)],
                    1.0,
                ));
                if let Some(pl) = polys.last_mut() {
                    for i in 1..=16 {
                        let u = f64::from(i) / 16.0;
                        let v = 1.0 - u;
                        let b = |a: f64, b: f64, c: f64, d: f64| {
                            v * v * v * a
                                + 3.0 * v * v * u * b
                                + 3.0 * v * u * u * c
                                + u * u * u * d
                        };
                        pl.push((b(cur.0, c1.0, c2.0, to.0), b(cur.1, c1.1, c2.1, to.1)));
                    }
                }
                cur = to;
            }
            PathSegment::Close => {
                line(&mut segs, cur, start);
                cur = start;
                open = false;
            }
        }
    }
    if open {
        line(&mut closers, cur, start);
    }
    (segs, polys, closers)
}

/// The area a path's outline encloses by its fill rule, filled with `fill`, its segments
/// stroked with `stroke` (either may be 0).
fn area(
    segs: &[Seg],
    polys: Vec<Vec<(f64, f64)>>,
    closers: &[Seg],
    even_odd: bool,
    fill: u32,
    stroke: u32,
) -> Map {
    let mut edges: Vec<Edge> = segs
        .iter()
        .map(|&seg| Edge {
            seg,
            fill0: 0,
            fill1: 0,
            stroke,
        })
        .collect();
    if fill == 0 {
        return Map { edges };
    }
    edges.extend(closers.iter().map(|&seg| Edge {
        seg,
        fill0: 0,
        fill1: 0,
        stroke: 0,
    }));
    // In edge units, as the arrangement's points are, each with its bounds: a polygon
    // the point's rightward ray can't cross adds nothing (artwork paths can have thousands
    // of subpaths).
    let polys: Vec<Bounded> = polys
        .into_iter()
        .map(|pl| {
            let pl: Vec<(f64, f64)> = pl.into_iter().map(|(x, y)| (x * K, y * K)).collect();
            let (y0, y1, x1) = pl
                .iter()
                .fold((f64::MAX, f64::MIN, f64::MIN), |(a, b, c), &(x, y)| {
                    (a.min(y), b.max(y), c.max(x))
                });
            ((y0, y1, x1), pl)
        })
        .collect();
    ide_geom::ops::fill_arrangement(
        &edges,
        |q| {
            let w: i32 = polys
                .iter()
                .filter(|((y0, y1, x1), _)| q.1 >= *y0 && q.1 <= *y1 && q.0 <= *x1)
                .map(|(_, pl)| winding(pl, q))
                .sum();
            if even_odd { w % 2 != 0 } else { w != 0 }
        },
        fill,
    )
}

/// A polygon (edge units) with its lowest and highest y and its rightmost x.
type Bounded = ((f64, f64, f64), Vec<(f64, f64)>);

/// A clip path's region (edge units, filled with 1): the union of its shapes' areas by
/// their clip rules, through `user` (the clipped element's user space), its own transform
/// and its groups'; cut by its own clip path if it has one.
fn clip_region(cp: &usvg::ClipPath, user: M) -> Map {
    fn walk(g: &usvg::Group, m: M, maps: &mut Vec<Map>) {
        for n in g.children() {
            match n {
                usvg::Node::Group(c) => walk(c, concat(m, m_of(c.transform())), maps),
                usvg::Node::Path(p) => {
                    let (segs, polys, closers) = outline(p.data(), m);
                    let even_odd = p
                        .fill()
                        .is_some_and(|f| f.rule() == usvg::FillRule::EvenOdd);
                    if !segs.is_empty() {
                        maps.push(area(&segs, polys, &closers, even_odd, 1, 0));
                    }
                }
                _ => {}
            }
        }
    }
    let m = concat(user, m_of(cp.transform()));
    let mut maps = Vec::new();
    walk(cp.root(), m, &mut maps);
    let region = ide_geom::ops::union(&maps, 1);
    match cp.clip_path() {
        Some(inner) => ide_geom::ops::clip(&region, &clip_region(inner, m), true),
        None => region,
    }
}

/// Whether a clip region's edge runs through the width of stroke `si` (`half`: half its
/// width, edge units): points across it, at a quarter, half and three quarters of each
/// stroked edge, don't all fall on the same side.
fn stroke_cut(map: &Map, si: u32, half: f64, clips: &[Map]) -> bool {
    let regions: Vec<(&Map, ide_geom::map::Faces)> = clips.iter().map(|r| (r, r.faces())).collect();
    for e in map.edges.iter().filter(|e| e.stroke == si) {
        let (a, b) = (e.seg.from.f(), e.seg.to.f());
        let c = e.seg.ctrl.map(|c| c.f());
        for t in [0.25, 0.5, 0.75] {
            let u = 1.0 - t;
            let (p, d) = match c {
                Some(c) => (
                    (
                        u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                        u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
                    ),
                    (
                        2.0 * u * (c.0 - a.0) + 2.0 * t * (b.0 - c.0),
                        2.0 * u * (c.1 - a.1) + 2.0 * t * (b.1 - c.1),
                    ),
                ),
                None => (
                    (u * a.0 + t * b.0, u * a.1 + t * b.1),
                    (b.0 - a.0, b.1 - a.1),
                ),
            };
            let len = d.0.hypot(d.1);
            if len == 0.0 {
                continue;
            }
            let k = 0.9 * half / len;
            let (nx, ny) = (-d.1 * k, d.0 * k);
            for (r, faces) in &regions {
                let inside = |q: (f64, f64)| ide_geom::ops::fill_at(r, faces, q) != 0;
                let sides = [
                    inside((p.0 + nx, p.1 + ny)),
                    inside(p),
                    inside((p.0 - nx, p.1 - ny)),
                ];
                if sides.iter().any(|&x| x != sides[0]) {
                    return true;
                }
            }
        }
    }
    false
}

/// `map` cropped to every clip region it lies in.
fn clipped(mut map: Map, clips: &[Map]) -> Map {
    for r in clips {
        if map.edges.is_empty() {
            break;
        }
        map = ide_geom::ops::clip(&map, r, true);
    }
    map
}

fn path(p: &usvg::Path, cx: &Ctx, out: &mut Imported) {
    // A dashed stroke: the fill from the whole path, the stroke along its dashes (cut in the path's
    // own coordinates, as SVG dashes it), each dash a stroke legacy 5.5 can edit.
    if let Some(s) = p.stroke()
        && let Some(arr) = s.dasharray()
    {
        let dash = usvg::tiny_skia_path::StrokeDash::new(arr.to_vec(), s.dashoffset());
        if let Some(dashed) = dash.and_then(|d| p.data().dash(&d, 1.0)) {
            if p.fill().is_some() {
                path_with(p, p.data(), true, false, cx, out);
            }
            path_with(p, &dashed, false, true, cx, out);
            return;
        }
    }
    path_with(p, p.data(), true, true, cx, out);
}

/// A path drawn from `data` (its own, or its dashes), with its fill and/or its stroke.
fn path_with(
    p: &usvg::Path,
    data: &usvg::tiny_skia_path::Path,
    with_fill: bool,
    with_stroke: bool,
    cx: &Ctx,
    out: &mut Imported,
) {
    let m = concat(cx.base, m_of(p.abs_transform()));
    let opacity = cx.opacity;
    let (segs, polys, closers) = outline(data, m);
    if segs.is_empty() {
        return;
    }
    let mut shape = ide_model::Shape {
        is_drawing_object: Some(true),
        ..Default::default()
    };
    // The fill: a solid colour through the shared styles, a gradient exactly.
    let mut fi = 0;
    if let Some(f) = p.fill().filter(|_| with_fill) {
        let a = opacity * f64::from(f.opacity().get());
        fi = match f.paint() {
            usvg::Paint::Color(c) => ide_geom::xfl::fill_style_for(
                &mut shape,
                &Paint {
                    color: hex(*c),
                    alpha: a,
                    pattern: None,
                },
                &segs,
            ),
            usvg::Paint::LinearGradient(g) => gradient_style(&mut shape, Grad::Linear(g), m, a),
            usvg::Paint::RadialGradient(g) => gradient_style(&mut shape, Grad::Radial(g), m, a),
            usvg::Paint::Pattern(pt) => pattern_style(&mut shape, pt, m, a, out),
        };
    }
    let mut si = 0;
    // The stroke's outline style and paint, for drawing it as a fill under a clip.
    let mut stroke_outline: Option<(ide_geom::outline::Style, Paint)> = None;
    if let Some(s) = p.stroke().filter(|_| with_stroke) {
        let a = opacity * f64::from(s.opacity().get());
        // A gradient stroke: legacy 5.5's own (its fill a gradient); its first colour stands for it
        // where the stroke must become a fill under a clip.
        let mut grad = None;
        let color = match s.paint() {
            usvg::Paint::Color(c) => Some(hex(*c)),
            usvg::Paint::LinearGradient(g) => {
                grad = Some(gradient_fill(Grad::Linear(g), m, a));
                g.stops().first().map(|st| hex(st.color()))
            }
            usvg::Paint::RadialGradient(g) => {
                grad = Some(gradient_fill(Grad::Radial(g), m, a));
                g.stops().first().map(|st| hex(st.color()))
            }
            usvg::Paint::Pattern(_) => {
                note(&mut out.notes, "Pattern strokes are left out.");
                None
            }
        };
        if let Some(color) = color {
            // The width under the path's transform (its area scale).
            let scale = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
            let weight = ((f64::from(s.width().get()) * scale * 20.0).round() / 20.0).max(0.05);
            let pen = Pen {
                paint: Paint {
                    color,
                    alpha: a,
                    pattern: None,
                },
                weight,
                caps: match s.linecap() {
                    usvg::LineCap::Butt => Some("none".into()),
                    usvg::LineCap::Square => Some("square".into()),
                    usvg::LineCap::Round => None,
                },
                joints: match s.linejoin() {
                    usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => Some("miter".into()),
                    usvg::LineJoin::Bevel => Some("bevel".into()),
                    usvg::LineJoin::Round => None,
                },
                style: None,
                more: Default::default(),
            };
            si = match grad {
                None => ide_geom::xfl::stroke_style(&mut shape, &pen),
                Some(fill) => gradient_stroke(&mut shape, &pen, fill),
            };
            stroke_outline = Some((
                ide_geom::outline::Style::from_xfl(
                    pen.weight,
                    pen.caps.as_deref(),
                    pen.joints.as_deref(),
                    Some(f64::from(s.miterlimit().get())),
                ),
                pen.paint.clone(),
            ));
        }
    }
    if fi == 0 && si == 0 {
        return;
    }
    let even_odd = p
        .fill()
        .is_some_and(|f| with_fill && f.rule() == usvg::FillRule::EvenOdd);
    let a = area(&segs, polys, &closers, even_odd, fi, si);
    // A filled area is already an arrangement; a stroke alone may cross itself.
    let map = if fi != 0 {
        a
    } else {
        ide_geom::ops::draw(&Map::default(), &a)
    };
    // Under a clip or mask a stroke can be cut along its length (an outline masked to its
    // outer half, say), which an FLA stroke can't show: where a clip's edge runs through
    // its width, the stroke becomes a fill of its outline first, as Convert Lines to Fills
    // makes it.
    let mut map = map;
    if !cx.clips.is_empty()
        && si != 0
        && let Some((style, paint)) = &stroke_outline
        && stroke_cut(&map, si, style.width / 2.0 * 256.0, &cx.clips)
    {
        let sf = ide_geom::xfl::fill_style_for(&mut shape, paint, &segs);
        let stroked: Vec<usize> = (0..map.edges.len())
            .filter(|&i| map.edges[i].stroke == si)
            .collect();
        map = ide_geom::outline::convert(&map, &stroked, |st| (st == si).then_some((*style, sf)));
    }
    let m = clipped(map, &cx.clips);
    if m.edges.is_empty() {
        return;
    }
    ide_geom::xfl::store(&mut shape, &m);
    out.elements.push(PageElement::Shape(shape));
}

/// An image: PNG and JPEG as library bitmaps (an instance, or under a clip path a cropped
/// rectangle filled with it), GIF and WebP drawn to PNG, an SVG image converted in place.
fn image(n: &usvg::Node, i: &usvg::Image, cx: &Ctx, out: &mut Imported) {
    let m = concat(cx.base, m_of(i.abs_transform()));
    let (bytes, ext) = match i.kind() {
        usvg::ImageKind::PNG(b) => (b, "png"),
        usvg::ImageKind::JPEG(b) => (b, "jpg"),
        usvg::ImageKind::SVG(tree) => {
            let inner = Ctx {
                base: m,
                ..cx.clone()
            };
            group(tree.root(), &inner, out);
            return;
        }
        usvg::ImageKind::GIF(_) | usvg::ImageKind::WEBP(_) => {
            rasterize(n, cx, out);
            return;
        }
    };
    let name = add_bitmap(bytes, ext, out);
    let (w, h) = (f64::from(i.size().width()), f64::from(i.size().height()));
    let start = out.elements.len();
    place_bitmap(name, (w, h), m, cx, out);
    faded(out, start, cx.opacity);
}

/// A bitmap placed from `start` on, seen through `opacity`: in a clip with that alpha
/// (a bitmap instance can't have a colour effect).
fn faded(out: &mut Imported, start: usize, opacity: f64) {
    if opacity < 1.0 {
        wrap_clip(out, start, None, Vec::new(), Some(opacity));
    }
}

/// A library bitmap for `bytes` (one per image data): its name.
fn add_bitmap(bytes: &[u8], ext: &str, out: &mut Imported) -> String {
    match out.bitmaps.iter().find(|(_, b)| b[..] == bytes[..]) {
        Some((n, _)) => n.clone(),
        None => {
            let n = format!("image {}.{ext}", out.bitmaps.len() + 1);
            out.bitmaps.push((n.clone(), bytes.to_vec()));
            n
        }
    }
}

/// Bitmap `name` (`w` × `h` pixels) drawn through `m`: an instance, or under clip paths a
/// rectangle filled with it, cropped.
fn place_bitmap(name: String, (w, h): (f64, f64), m: M, cx: &Ctx, out: &mut Imported) {
    let opt = |v: f64, d: f64| ((v - d).abs() > 1e-9).then_some(v);
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    if cx.clips.is_empty() {
        // The bitmap is drawn a pixel to a unit at the instance's identity.
        let matrix = ide_model::geom::Matrix {
            a: opt(m[0], 1.0),
            b: opt(m[1], 0.0),
            c: opt(m[2], 0.0),
            d: opt(m[3], 1.0),
            tx: opt(tw(m[4]), 0.0),
            ty: opt(tw(m[5]), 0.0),
            ..Default::default()
        };
        out.elements.push(PageElement::BitmapInstance(
            ide_model::element::BitmapInstance {
                library_item_name: Some(name),
                matrix: Some(ide_model::node::Wrapped::new("matrix", matrix)),
                ..Default::default()
            },
        ));
        return;
    }
    // Under a clip: its rectangle, filled with the bitmap (a bitmap fill's matrix is in
    // twips per bitmap pixel), cropped.
    let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|q| apply(m, q));
    let poly: Vec<(f64, f64)> = corners.to_vec();
    let snap = |(x, y): (f64, f64)| Pt::snapped(x * K, y * K);
    let segs: Vec<Seg> = (0..4)
        .map(|k| Seg::line(snap(corners[k]), snap(corners[(k + 1) % 4])))
        .filter(|s| s.from != s.to)
        .collect();
    if segs.len() < 3 {
        return;
    }
    let mut shape = ide_model::Shape {
        is_drawing_object: Some(true),
        ..Default::default()
    };
    let fill = ide_model::style::Fill::Bitmap(ide_model::style::BitmapFill {
        bitmap_path: Some(name),
        matrix: Some(ide_model::node::Wrapped::new(
            "matrix",
            ide_model::geom::Matrix {
                a: opt(m[0] * 20.0, 1.0),
                b: opt(m[1] * 20.0, 0.0),
                c: opt(m[2] * 20.0, 0.0),
                d: opt(m[3] * 20.0, 1.0),
                tx: opt(tw(m[4]), 0.0),
                ty: opt(tw(m[5]), 0.0),
                ..Default::default()
            },
        )),
        ..Default::default()
    });
    shape
        .fills
        .get_or_insert_with(|| ide_model::List::new("fills"))
        .push(ide_model::style::FillStyle {
            index: Some(1),
            fill: Some(fill),
            ..Default::default()
        });
    let map = area(&segs, vec![poly], &[], false, 1, 0);
    let map = clipped(ide_geom::ops::draw(&Map::default(), &map), &cx.clips);
    if map.edges.is_empty() {
        return;
    }
    ide_geom::xfl::store(&mut shape, &map);
    out.elements.push(PageElement::Shape(shape));
}

/// A pattern fill: one tile drawn by resvg (twice its size, for zooming; at most 2,880
/// pixels a side; a whole number of pixels, so the tiles meet) into a repeating bitmap
/// fill, mapped through the pattern's transform and the path's. The fill's opacity goes
/// into the pixels. Returns the fill style's index (0 for an empty tile).
fn pattern_style(
    shape: &mut ide_model::Shape,
    pt: &usvg::Pattern,
    path_m: M,
    opacity: f64,
    out: &mut Imported,
) -> u32 {
    let r = pt.rect();
    let (tw_, th_) = (f64::from(r.width()), f64::from(r.height()));
    let s = 2.0f64.min(2880.0 / tw_.max(th_).max(1e-9));
    let (pw, ph) = ((tw_ * s).round().max(1.0), (th_ * s).round().max(1.0));
    let (sx, sy) = (pw / tw_, ph / th_);
    let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(pw as u32, ph as u32) else {
        return 0;
    };
    let node = usvg::Node::Group(Box::new(pt.root().clone()));
    let Some(bbox) = node.abs_layer_bounding_box() else {
        return 0;
    };
    // The content's space (its origin the tile's corner) to the tile's pixels; render_node
    // starts drawing at the content's own corner.
    let t = resvg::tiny_skia::Transform::from_row(
        sx as f32,
        0.0,
        0.0,
        sy as f32,
        (f64::from(bbox.x()) * sx) as f32,
        (f64::from(bbox.y()) * sy) as f32,
    );
    resvg::render_node(&node, t, &mut pixmap.as_mut());
    if opacity < 1.0 {
        let k = opacity.clamp(0.0, 1.0);
        for p in pixmap.data_mut() {
            *p = (f64::from(*p) * k).round() as u8;
        }
    }
    let Ok(png) = pixmap.encode_png() else {
        return 0;
    };
    let name = add_bitmap(&png, "png", out);
    // Tile pixels to the stage: unscale, to the tile's corner, the pattern's transform,
    // the path's.
    let m = concat(
        path_m,
        concat(
            m_of(pt.transform()),
            [
                1.0 / sx,
                0.0,
                0.0,
                1.0 / sy,
                f64::from(r.x()),
                f64::from(r.y()),
            ],
        ),
    );
    let opt = |v: f64, d: f64| ((v - d).abs() > 1e-9).then_some(v);
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    let fill = ide_model::style::Fill::Bitmap(ide_model::style::BitmapFill {
        bitmap_path: Some(name),
        matrix: Some(ide_model::node::Wrapped::new(
            "matrix",
            ide_model::geom::Matrix {
                a: opt(m[0] * 20.0, 1.0),
                b: opt(m[1] * 20.0, 0.0),
                c: opt(m[2] * 20.0, 0.0),
                d: opt(m[3] * 20.0, 1.0),
                tx: opt(tw(m[4]), 0.0),
                ty: opt(tw(m[5]), 0.0),
                ..Default::default()
            },
        )),
        ..Default::default()
    });
    let list = shape
        .fills
        .get_or_insert_with(|| ide_model::List::new("fills"));
    let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
    list.push(ide_model::style::FillStyle {
        index: Some(index),
        fill: Some(fill),
        ..Default::default()
    });
    index
}

/// Node `n` drawn by resvg into a PNG (twice its size, for zooming; at most legacy 5.5's 2,880
/// pixels a side) and placed as a bitmap: what legacy 5.5's vectors can't show (soft masks, GIF and
/// WebP images).
fn rasterize(n: &usvg::Node, cx: &Ctx, out: &mut Imported) {
    let Some(bbox) = n.abs_layer_bounding_box() else {
        return;
    };
    let (bw, bh) = (f64::from(bbox.width()), f64::from(bbox.height()));
    let s = 2.0f64.min(2880.0 / bw.max(bh).max(1e-9));
    let (w, h) = ((bw * s).ceil().max(1.0), (bh * s).ceil().max(1.0));
    let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(w as u32, h as u32) else {
        return;
    };
    let t = resvg::tiny_skia::Transform::from_scale(s as f32, s as f32);
    if resvg::render_node(n, t, &mut pixmap.as_mut()).is_none() {
        return;
    }
    let Ok(png) = pixmap.encode_png() else {
        return;
    };
    let name = add_bitmap(&png, "png", out);
    let m = concat(
        cx.base,
        [
            1.0 / s,
            0.0,
            0.0,
            1.0 / s,
            f64::from(bbox.x()),
            f64::from(bbox.y()),
        ],
    );
    let start = out.elements.len();
    place_bitmap(name, (w, h), m, cx, out);
    faded(out, start, cx.opacity);
}

/// A masked group: with a mask of solid shapes, its content once per shape's visible area,
/// cropped to it, at that shape's luminance (or alpha) times its opacity; a softer mask
/// (gradients, images) draws the group as a bitmap.
fn masked(n: &usvg::Node, g: &usvg::Group, cx: &Ctx, out: &mut Imported) {
    let Some(mask) = g.mask() else {
        return group(g, cx, out);
    };
    let user = concat(cx.base, m_of(g.abs_transform()));
    match solid_mask(mask, user) {
        Some(regions) => {
            for (region, v) in regions {
                let mut c = cx.clone();
                c.clips.push(region);
                c.opacity *= v;
                group(g, &c, out);
            }
        }
        None => {
            note(
                &mut out.notes,
                "Soft masks (gradients, images) are drawn as bitmaps.",
            );
            rasterize(n, cx, out);
        }
    }
}

/// A mask of solid-filled shapes as regions (edge units) and the mask value over each:
/// paint order decides, each shape over the ones below it (exact for opaque mask shapes);
/// all cut to the mask's rectangle. `None` for anything else (gradients, images, strokes,
/// text, nested masks or effects).
fn solid_mask(mask: &usvg::Mask, user: M) -> Option<Vec<(Map, f64)>> {
    fn walk(
        g: &usvg::Group,
        m: M,
        opacity: f64,
        luminance: bool,
        shapes: &mut Vec<(Map, f64)>,
    ) -> Option<()> {
        for n in g.children() {
            match n {
                usvg::Node::Group(c) => {
                    if c.mask().is_some() || c.clip_path().is_some() || !c.filters().is_empty() {
                        return None;
                    }
                    walk(
                        c,
                        concat(m, m_of(c.transform())),
                        opacity * f64::from(c.opacity().get()),
                        luminance,
                        shapes,
                    )?;
                }
                usvg::Node::Path(p) => {
                    if !p.is_visible() {
                        continue;
                    }
                    if p.stroke().is_some() {
                        return None;
                    }
                    let Some(f) = p.fill() else { continue };
                    let usvg::Paint::Color(c) = f.paint() else {
                        return None;
                    };
                    let lum = if luminance {
                        (0.2125 * f64::from(c.red)
                            + 0.7154 * f64::from(c.green)
                            + 0.0721 * f64::from(c.blue))
                            / 255.0
                    } else {
                        1.0
                    };
                    let (segs, polys, closers) = outline(p.data(), m);
                    if segs.is_empty() {
                        continue;
                    }
                    let even_odd = f.rule() == usvg::FillRule::EvenOdd;
                    let v = lum * opacity * f64::from(f.opacity().get());
                    shapes.push((area(&segs, polys, &closers, even_odd, 1, 0), v));
                }
                _ => return None,
            }
        }
        Some(())
    }
    if mask.mask().is_some() {
        return None;
    }
    let luminance = mask.kind() == usvg::MaskType::Luminance;
    let mut shapes = Vec::new();
    walk(mask.root(), user, 1.0, luminance, &mut shapes)?;
    // The mask's rectangle (user space).
    let r = mask.rect();
    let corners = [
        (r.left(), r.top()),
        (r.right(), r.top()),
        (r.right(), r.bottom()),
        (r.left(), r.bottom()),
    ]
    .map(|(x, y)| apply(user, (f64::from(x), f64::from(y))));
    let snap = |(x, y): (f64, f64)| Pt::snapped(x * K, y * K);
    let segs: Vec<Seg> = (0..4)
        .map(|k| Seg::line(snap(corners[k]), snap(corners[(k + 1) % 4])))
        .filter(|s| s.from != s.to)
        .collect();
    let rect = area(&segs, vec![corners.to_vec()], &[], false, 1, 0);
    // Top first: each shape's part not under the ones above it.
    let mut out = Vec::new();
    let mut covered = Map::default();
    for (shape, v) in shapes.into_iter().rev() {
        let mine = if covered.edges.is_empty() {
            shape.clone()
        } else {
            ide_geom::ops::clip(&shape, &covered, false)
        };
        covered = if covered.edges.is_empty() {
            shape
        } else {
            ide_geom::ops::union(&[covered, shape], 1)
        };
        if v > 0.002 && !mine.edges.is_empty() {
            let mine = ide_geom::ops::clip(&mine, &rect, true);
            if !mine.edges.is_empty() {
                out.push((mine, v.min(1.0)));
            }
        }
    }
    out.reverse();
    Some(out)
}

/// The winding number of closed polygon `pl` around `p`.
fn winding(pl: &[(f64, f64)], p: (f64, f64)) -> i32 {
    let mut w = 0;
    for i in 0..pl.len() {
        let (a, b) = (pl[i], pl[(i + 1) % pl.len()]);
        let cross = (b.0 - a.0) * (p.1 - a.1) - (p.0 - a.0) * (b.1 - a.1);
        if a.1 <= p.1 {
            if b.1 > p.1 && cross > 0.0 {
                w += 1;
            }
        } else if b.1 <= p.1 && cross < 0.0 {
            w -= 1;
        }
    }
    w
}

enum Grad<'a> {
    Linear(&'a usvg::LinearGradient),
    Radial(&'a usvg::RadialGradient),
}

/// A gradient fill style: legacy 5.5's gradient square (1,638.4 px across, centred on the origin;
/// linear along x) mapped onto the SVG gradient's line or circle, through its own transform and the
/// path's. Returns its index.
fn gradient_style(shape: &mut ide_model::Shape, g: Grad<'_>, path_m: M, opacity: f64) -> u32 {
    use ide_model::style::FillStyle;
    let fill = gradient_fill(g, path_m, opacity);
    let list = shape
        .fills
        .get_or_insert_with(|| ide_model::List::new("fills"));
    let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
    list.push(FillStyle {
        index: Some(index),
        fill: Some(fill),
        ..Default::default()
    });
    index
}

/// A stroke style like `pen` but filled with gradient `fill` (a style of its own).
fn gradient_stroke(shape: &mut ide_model::Shape, pen: &Pen, fill: ide_model::style::Fill) -> u32 {
    use ide_model::style::{Stroke, StrokeStyle};
    let list = shape
        .strokes
        .get_or_insert_with(|| ide_model::List::new("strokes"));
    let index = list.iter().filter_map(|f| f.index).max().unwrap_or(0) + 1;
    list.push(StrokeStyle {
        index: Some(index),
        stroke: Some(Stroke {
            kind: "SolidStroke".into(),
            scale_mode: Some("normal".into()),
            weight: (pen.weight != 1.0).then_some(pen.weight),
            caps: pen.caps.clone(),
            joints: pen.joints.clone(),
            fill: Some(ide_model::node::Wrapped::new("fill", fill)),
            ..Default::default()
        }),
        ..Default::default()
    });
    index
}

/// An SVG gradient as legacy 5.5's, its matrix through the path's transform `path_m`.
fn gradient_fill(g: Grad<'_>, path_m: M, opacity: f64) -> ide_model::style::Fill {
    use ide_model::style::{Fill, Gradient, GradientEntry};
    const SQ: f64 = 1638.4;
    let mut focal = None;
    let (kind, local, base) = match g {
        Grad::Linear(l) => {
            let (x1, y1, x2, y2) = (
                f64::from(l.x1()),
                f64::from(l.y1()),
                f64::from(l.x2()),
                f64::from(l.y2()),
            );
            let (dx, dy) = (x2 - x1, y2 - y1);
            (
                "LinearGradient",
                [
                    dx / SQ,
                    dy / SQ,
                    -dy / SQ,
                    dx / SQ,
                    (x1 + x2) / 2.0,
                    (y1 + y2) / 2.0,
                ],
                &**l as &usvg::BaseGradient,
            )
        }
        Grad::Radial(r) => {
            let rad = f64::from(r.r().get());
            // The focal point: legacy 5.5's lies on the gradient's x axis, so the circle is turned
            // to put it there (a circle doesn't change), at its distance from the centre in radii
            // (8.8 fixed, as SWF keeps it; inside the circle, as SVG moves it).
            let (fx, fy) = (f64::from(r.fx() - r.cx()), f64::from(r.fy() - r.cy()));
            let d = fx.hypot(fy);
            let (cos, sin) = if d > 1e-6 {
                (fx / d, fy / d)
            } else {
                (1.0, 0.0)
            };
            if rad > 0.0 && d > 1e-6 {
                focal = Some(((d / rad).min(1.0) * 256.0).round() / 256.0);
            }
            let s = 2.0 * rad / SQ;
            (
                "RadialGradient",
                [
                    s * cos,
                    s * sin,
                    -s * sin,
                    s * cos,
                    f64::from(r.cx()),
                    f64::from(r.cy()),
                ],
                &**r as &usvg::BaseGradient,
            )
        }
    };
    let m = concat(path_m, concat(m_of(base.transform()), local));
    let opt = |v: f64, d: f64| ((v - d).abs() > 1e-9).then_some(v);
    let matrix = ide_model::geom::Matrix {
        a: opt(m[0], 1.0),
        b: opt(m[1], 0.0),
        c: opt(m[2], 0.0),
        d: opt(m[3], 1.0),
        tx: opt((m[4] * 20.0).round() / 20.0, 0.0),
        ty: opt((m[5] * 20.0).round() / 20.0, 0.0),
        ..Default::default()
    };
    // Ratios in 255ths, as legacy 5.5 keeps them.
    let ratio = |r: f64| (r.clamp(0.0, 1.0) * 255.0).round() / 255.0;
    let entries = base
        .stops()
        .iter()
        .map(|st| {
            let c = hex(st.color());
            let a = opacity * f64::from(st.opacity().get());
            GradientEntry {
                color: (c != "#000000").then_some(c),
                alpha: (a < 1.0).then_some(a),
                ratio: Some(ratio(f64::from(st.offset().get()))),
                ..Default::default()
            }
        })
        .collect();
    Fill::Gradient(Gradient {
        kind: kind.into(),
        spread_method: match base.spread_method() {
            usvg::SpreadMethod::Pad => None,
            usvg::SpreadMethod::Reflect => Some("reflect".into()),
            usvg::SpreadMethod::Repeat => Some("repeat".into()),
        },
        matrix: Some(ide_model::node::Wrapped::new("matrix", matrix)),
        focal_point_ratio: focal.filter(|f: &f64| *f != 0.0),
        entries,
        ..Default::default()
    })
}

/// An SVG drawn to pixels, scaled to fit `max` pixels on its longer side (never above its
/// own size times `max_scale`): width, height and premultiplied RGBA. For previews (the SWF
/// Contents panel's).
pub fn draw_preview(bytes: &[u8], max: u32, max_scale: f32) -> Result<(u32, u32, Vec<u8>), String> {
    let opt = usvg::Options::default();
    let tree = usvg::Tree::from_data(bytes, &opt).map_err(|e| e.to_string())?;
    let size = tree.size();
    let (w, h) = (size.width().max(1.0), size.height().max(1.0));
    let s = (max as f32 / w.max(h)).min(max_scale);
    let (pw, ph) = (
        ((w * s).round() as u32).max(1),
        ((h * s).round() as u32).max(1),
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph).ok_or("too large")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(s, s),
        &mut pixmap.as_mut(),
    );
    Ok((pw, ph, pixmap.take()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges_of(e: &PageElement) -> Vec<String> {
        let PageElement::Shape(s) = e else {
            panic!("not a shape")
        };
        s.edges
            .as_ref()
            .map(|l| l.iter().filter_map(|e| e.edges.clone()).collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_red_square_with_a_stroke() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">
            <rect x="10" y="10" width="20" height="20" fill="#ff0000" stroke="blue" stroke-width="2"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert_eq!(im.size, (100.0, 50.0));
        assert_eq!(im.elements.len(), 1);
        let PageElement::Shape(s) = &im.elements[0] else {
            panic!()
        };
        assert_eq!(s.is_drawing_object, Some(true));
        assert_eq!(s.fills.as_ref().map(|f| f.items.len()), Some(1));
        assert_eq!(s.strokes.as_ref().map(|f| f.items.len()), Some(1));
        let e = edges_of(&im.elements[0]).join(" ");
        // 10 px = 200 twips.
        assert!(e.contains("200 200") && e.contains("600 600"), "{e}");
        assert!(im.notes.is_empty(), "{:?}", im.notes);
    }

    #[test]
    fn even_odd_leaves_a_hole() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <path fill-rule="evenodd" d="M0 0H90V90H0Z M30 30H60V60H30Z"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        let PageElement::Shape(s) = &im.elements[0] else {
            panic!()
        };
        let m = ide_geom::xfl::from_shape(s);
        let faces = m.faces();
        let at = |x: f64, y: f64| ide_geom::ops::fill_at(&m, &faces, (x * K, y * K));
        assert_ne!(at(10.0, 10.0), 0, "outside the hole is filled");
        assert_eq!(at(45.0, 45.0), 0, "the hole isn't");
    }

    #[test]
    fn linear_gradient_spans_its_line() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
            <defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="200" y2="0">
              <stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#000"/></linearGradient></defs>
            <rect width="200" height="100" fill="url(#g)"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        let PageElement::Shape(s) = &im.elements[0] else {
            panic!()
        };
        let f = s.fills.as_ref().unwrap().iter().next().unwrap();
        let Some(ide_model::style::Fill::Gradient(g)) = &f.fill else {
            panic!("not a gradient")
        };
        assert_eq!(g.kind, "LinearGradient");
        let m = g.matrix.as_ref().and_then(|w| w.get()).unwrap();
        assert!((m.a.unwrap() - 200.0 / 1638.4).abs() < 1e-9);
        assert_eq!((m.tx, m.ty), (Some(100.0), None));
        assert_eq!(g.entries.len(), 2);
    }

    /// The filled area of a converted shape at (x, y) pixels.
    fn fill_at(e: &PageElement, x: f64, y: f64) -> u32 {
        let PageElement::Shape(s) = e else {
            panic!("not a shape")
        };
        let m = ide_geom::xfl::from_shape(s);
        let faces = m.faces();
        ide_geom::ops::fill_at(&m, &faces, (x * K, y * K))
    }

    /// A dashed stroke: its dashes as strokes (a 100 px line dashed 10 on, 5 off: seven);
    /// a filled shape keeps its fill whole under a dashed outline.
    #[test]
    fn dashes_are_cut() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
            <path d="M0 10 L100 10" stroke="#000" stroke-width="2" stroke-dasharray="10 5"/>
            <rect x="120" y="20" width="60" height="60" fill="#0f0" stroke="#000" stroke-dasharray="4"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        let PageElement::Shape(line) = &im.elements[0] else {
            panic!("not a shape")
        };
        let m = ide_geom::xfl::from_shape(line);
        let mut xs: Vec<(i64, i64)> = m
            .edges
            .iter()
            .filter(|e| e.stroke != 0)
            .map(|e| {
                let (a, b) = (e.seg.from.x / K as i64, e.seg.to.x / K as i64);
                (a.min(b), a.max(b))
            })
            .collect();
        xs.sort_unstable();
        assert_eq!(
            xs,
            [
                (0, 10),
                (15, 25),
                (30, 40),
                (45, 55),
                (60, 70),
                (75, 85),
                (90, 100)
            ]
        );
        // The rectangle: its fill (one element), then its dashes (another).
        assert_eq!(im.elements.len(), 3);
        assert_ne!(fill_at(&im.elements[1], 150.0, 50.0), 0);
    }

    /// A gradient stroke: an FLA stroke filled with the gradient (two such strokes of one
    /// width keep their own styles).
    #[test]
    fn gradient_strokes_are_gradients() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs>
              <linearGradient id="a"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient>
              <radialGradient id="b"><stop offset="0" stop-color="#0f0"/><stop offset="1" stop-color="#000"/></radialGradient>
            </defs>
            <path d="M10 10 L90 10 M10 30 L90 30" stroke="url(#a)" stroke-width="4"/>
            <rect x="20" y="50" width="40" height="40" fill="none" stroke="url(#b)" stroke-width="4"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        let kinds: Vec<String> = im
            .elements
            .iter()
            .map(|e| {
                let PageElement::Shape(s) = e else {
                    panic!("not a shape")
                };
                let st = s.strokes.as_ref().unwrap().iter().next().unwrap();
                match st
                    .stroke
                    .as_ref()
                    .unwrap()
                    .fill
                    .as_ref()
                    .and_then(|w| w.get())
                {
                    Some(ide_model::style::Fill::Gradient(g)) => {
                        assert_eq!(g.entries.len(), 2);
                        g.kind.clone()
                    }
                    other => panic!("not a gradient: {other:?}"),
                }
            })
            .collect();
        assert_eq!(kinds, ["LinearGradient", "RadialGradient"]);
    }

    /// A radial gradient's focal point: legacy 5.5's focal ratio along an axis turned toward it.
    #[test]
    fn focal_points_are_kept() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs><radialGradient id="g" gradientUnits="userSpaceOnUse" cx="50" cy="50" r="40" fx="50" fy="30">
              <stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#00f"/></radialGradient></defs>
            <circle cx="50" cy="50" r="40" fill="url(#g)"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        let PageElement::Shape(s) = &im.elements[0] else {
            panic!("not a shape")
        };
        let Some(ide_model::style::Fill::Gradient(g)) = s
            .fills
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .fill
            .as_ref()
        else {
            panic!("not a gradient")
        };
        // 20 of 40 up: ratio 0.5, the axis turned to point up (−90°).
        assert_eq!(g.focal_point_ratio, Some(0.5));
        let m = g.matrix.as_ref().unwrap().get().unwrap();
        let (a, b) = (m.a.unwrap_or(1.0), m.b.unwrap_or(0.0));
        assert!(a.abs() < 1e-9 && b < 0.0, "{m:?}");
    }

    #[test]
    fn clip_path_crops() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs><clipPath id="c"><rect x="0" y="0" width="50" height="50"/></clipPath></defs>
            <g clip-path="url(#c)"><rect width="100" height="100" fill="#0f0" stroke="#000"/></g>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        assert_eq!(im.elements.len(), 1);
        assert_ne!(fill_at(&im.elements[0], 25.0, 25.0), 0);
        assert_eq!(fill_at(&im.elements[0], 75.0, 75.0), 0, "outside the clip");
    }

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAEElEQVR4nGP4z8AARwzIHABvqgf5gNwAKAAAAABJRU5ErkJggg==";

    #[test]
    fn png_image_is_a_bitmap_instance() {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <image x="10" y="20" width="8" height="4" href="data:image/png;base64,{PNG}"/></svg>"#
        );
        let im = convert(svg.as_bytes()).unwrap();
        assert_eq!(im.bitmaps.len(), 1);
        assert_eq!(im.bitmaps[0].0, "image 1.png");
        let PageElement::BitmapInstance(b) = &im.elements[0] else {
            panic!("not a bitmap instance")
        };
        assert_eq!(b.library_item_name.as_deref(), Some("image 1.png"));
        let m = b.matrix.as_ref().and_then(|w| w.get()).unwrap();
        // A 4 × 2 bitmap drawn 8 × 4 at (10, 20).
        assert_eq!(
            (m.a, m.d, m.tx, m.ty),
            (Some(2.0), Some(2.0), Some(10.0), Some(20.0))
        );
    }

    /// An image seen through opacity: its instance in a clip with that alpha (a bitmap
    /// instance can't be faded); an opaque one stays a plain instance.
    #[test]
    fn faded_image_is_a_clip_with_alpha() {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <g opacity="0.5"><image width="8" height="4" href="data:image/png;base64,{PNG}"/></g>
            <image x="50" width="8" height="4" href="data:image/png;base64,{PNG}"/></svg>"#
        );
        let im = convert(svg.as_bytes()).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        assert_eq!(im.clips.len(), 1);
        assert_eq!(im.clips[0].alpha, Some(0.5));
        assert!(matches!(
            im.clips[0].elements[..],
            [PageElement::BitmapInstance(_)]
        ));
        assert!(matches!(
            im.elements[..],
            [
                PageElement::SymbolInstance(_),
                PageElement::BitmapInstance(_)
            ]
        ));
    }

    /// A pattern fill: a repeating bitmap fill of one tile (drawn at twice its size).
    #[test]
    fn pattern_is_a_bitmap_fill() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs><pattern id="p" width="20" height="20" patternUnits="userSpaceOnUse">
              <rect width="10" height="10" fill="#c00"/></pattern></defs>
            <rect width="100" height="100" fill="url(#p)"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        assert_eq!(im.bitmaps.len(), 1);
        let png = &im.bitmaps[0].1;
        // 20 × 20 at twice the size.
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 40);
        let PageElement::Shape(s) = &im.elements[0] else {
            panic!("not a shape")
        };
        let Some(ide_model::style::Fill::Bitmap(b)) = s
            .fills
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .fill
            .as_ref()
        else {
            panic!("not a bitmap fill")
        };
        assert_eq!(b.bitmap_path.as_deref(), Some("image 1.png"));
        // A tile pixel is half a stage pixel: 10 twips.
        let m = b.matrix.as_ref().unwrap().get().unwrap();
        assert_eq!((m.a, m.d), (Some(10.0), Some(10.0)));
        assert_eq!(b.bitmap_is_clipped, None, "repeats");
    }

    #[test]
    fn clipped_image_is_a_cropped_bitmap_fill() {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs><clipPath id="c"><circle cx="20" cy="20" r="10"/></clipPath></defs>
            <image clip-path="url(#c)" x="0" y="0" width="40" height="40" preserveAspectRatio="none"
              href="data:image/png;base64,{PNG}"/></svg>"#
        );
        let im = convert(svg.as_bytes()).unwrap();
        let PageElement::Shape(s) = &im.elements[0] else {
            panic!("not a shape")
        };
        let f = s.fills.as_ref().unwrap().iter().next().unwrap();
        assert!(matches!(f.fill, Some(ide_model::style::Fill::Bitmap(_))));
        assert_ne!(fill_at(&im.elements[0], 20.0, 20.0), 0);
        assert_eq!(
            fill_at(&im.elements[0], 2.0, 2.0),
            0,
            "a corner outside the circle"
        );
    }

    #[test]
    fn solid_mask_crops_and_fades() {
        // Black everywhere, white on the left half, mid grey (#808080) on the right half's
        // top quarter: the content shows fully on the left, at about half there, not
        // elsewhere.
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs><mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="100" height="100">
              <rect width="100" height="100" fill="#000"/>
              <rect width="50" height="100" fill="#fff"/>
              <rect x="50" width="50" height="25" fill="#808080"/>
            </mask></defs>
            <g mask="url(#m)"><rect width="100" height="100" fill="#f00"/></g>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        assert!(im.bitmaps.is_empty());
        assert_eq!(im.elements.len(), 2, "one copy per visible mask area");
        let alpha = |e: &PageElement| {
            let PageElement::Shape(s) = e else { panic!() };
            match &s.fills.as_ref().unwrap().iter().next().unwrap().fill {
                Some(ide_model::style::Fill::Solid(c)) => c.alpha.unwrap_or(1.0),
                _ => panic!("not solid"),
            }
        };
        let (full, half) = if alpha(&im.elements[0]) > 0.9 {
            (&im.elements[0], &im.elements[1])
        } else {
            (&im.elements[1], &im.elements[0])
        };
        assert!(
            (alpha(half)
                - 0.2125 * 128.0 / 255.0
                - 0.7154 * 128.0 / 255.0
                - 0.0721 * 128.0 / 255.0)
                .abs()
                < 1e-6
        );
        assert_ne!(fill_at(full, 25.0, 50.0), 0);
        assert_eq!(fill_at(full, 75.0, 50.0), 0);
        assert_ne!(fill_at(half, 75.0, 10.0), 0);
        assert_eq!(fill_at(half, 75.0, 50.0), 0);
    }

    #[test]
    fn gradient_mask_is_a_bitmap() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs><linearGradient id="g"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#000"/></linearGradient>
            <mask id="m"><rect width="100" height="100" fill="url(#g)"/></mask></defs>
            <g mask="url(#m)"><rect x="10" y="10" width="80" height="40" fill="#00f"/></g>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert_eq!(im.bitmaps.len(), 1);
        assert!(im.bitmaps[0].1.starts_with(b"\x89PNG"));
        let PageElement::BitmapInstance(b) = &im.elements[0] else {
            panic!("not a bitmap")
        };
        let m = b.matrix.as_ref().and_then(|w| w.get()).unwrap();
        // Drawn at twice the size, placed at the group's box.
        assert_eq!((m.a, m.tx, m.ty), (Some(0.5), Some(10.0), Some(10.0)));
        assert_eq!(im.notes.len(), 1);
    }

    /// An outline masked to its outer half (artwork's "outside stroke"): the stroke
    /// becomes a fill so the crop can cut along it; a stroke the crop leaves whole stays.
    #[test]
    fn clipped_stroke_becomes_a_fill() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs><mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="100" height="100">
              <rect width="100" height="100" fill="#fff"/><rect x="20" y="20" width="60" height="60" fill="#000"/>
            </mask></defs>
            <rect x="20" y="20" width="60" height="60" fill="none" stroke="#000" stroke-width="10" mask="url(#m)"/>
            <g mask="url(#m)"><rect x="5" y="5" width="8" height="8" fill="none" stroke="#000"/></g>
        </svg>"##;
        let im = convert(svg).unwrap();
        let PageElement::Shape(cut) = &im.elements[0] else {
            panic!()
        };
        assert!(
            cut.strokes.as_ref().is_none_or(|l| l.items.is_empty()),
            "now a fill"
        );
        assert_ne!(fill_at(&im.elements[0], 17.0, 50.0), 0, "the outer half");
        assert_eq!(
            fill_at(&im.elements[0], 23.0, 50.0),
            0,
            "the inner half is masked"
        );
        let PageElement::Shape(whole) = &im.elements[1] else {
            panic!()
        };
        assert_eq!(
            whole.strokes.as_ref().map(|l| l.items.len()),
            Some(1),
            "still a stroke"
        );
    }

    /// A filled path left open is filled as if closed, without stroking the closing line.
    #[test]
    fn open_path_fills_closed() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <path d="M10 10 L90 10 L90 90" fill="#f00"/>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert_ne!(fill_at(&im.elements[0], 70.0, 30.0), 0);
        assert_eq!(fill_at(&im.elements[0], 30.0, 70.0), 0);
    }

    /// Text with fonts: outlines (filled drawing objects) where it is laid out; the family
    /// asked for reaches the font source, generic ones as common faces.
    #[test]
    fn text_becomes_outlines() {
        let path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";
        let Ok(data) = std::fs::read(path) else {
            return; // No such font here.
        };
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&asked);
        let fonts = move |name: &str, bold: bool, _italic: bool| {
            log.lock().unwrap().push((name.to_owned(), bold));
            Some((data.clone(), 0))
        };
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="50">
            <text x="10" y="40" font-family="sans-serif" font-size="30" font-weight="bold" fill="#00f">Hi</text>
        </svg>"##;
        let im = convert_with_fonts(svg, Some(&fonts)).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        assert!(!im.elements.is_empty());
        // "H" spans about x 10..30 and y 18..40: its left stem is filled.
        assert!(im.elements.iter().any(|e| fill_at(e, 14.0, 30.0) != 0));
        assert!(im.elements.iter().all(|e| fill_at(e, 5.0, 30.0) == 0));
        // sans-serif as legacy 5.5's _sans device font, bold.
        assert_eq!(asked.lock().unwrap()[0], ("_sans".to_owned(), true));
    }

    /// Blend modes and a lone blur or drop shadow: movie clips with them (legacy 5.5's own); a
    /// blend mode or filter chain legacy 5.5 lacks: drawn without it, with a note.
    #[test]
    fn blend_modes_and_filters_become_clips() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
            <defs>
              <filter id="b"><feGaussianBlur stdDeviation="4"/></filter>
              <filter id="s"><feDropShadow dx="3" dy="4" stdDeviation="2" flood-color="#f00" flood-opacity="0.5"/></filter>
            </defs>
            <g style="mix-blend-mode:multiply"><rect width="10" height="10" fill="#0af"/></g>
            <g transform="scale(2)"><g filter="url(#b)"><rect width="10" height="10"/></g></g>
            <g filter="url(#s)"><rect x="50" width="10" height="10"/></g>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.notes.is_empty(), "{:?}", im.notes);
        assert_eq!(im.clips.len(), 3);
        // Each clip's instance is among the elements, in paint order.
        let names: Vec<_> = im
            .elements
            .iter()
            .map(|e| match e {
                PageElement::SymbolInstance(i) => i.library_item_name.clone().unwrap(),
                _ => panic!("not an instance"),
            })
            .collect();
        assert_eq!(names, ["#clip 1", "#clip 2", "#clip 3"]);
        assert_eq!(im.clips[0].blend, Some("multiply"));
        // σ 4 at scale 2 is σ 8: √(4·64 + 1) = 16.03.
        let f = &im.clips[1].filters[0];
        assert_eq!(f.kind, "BlurFilter");
        assert_eq!(f.props[0], ("blurX", Prop::Num(16.03)));
        let d = &im.clips[2].filters[0];
        assert_eq!(d.kind, "DropShadowFilter");
        assert!(d.props.contains(&("distance", Prop::Num(5.0))));
        assert!(d.props.contains(&("color", Prop::Str("#FF000080".into()))));
        let Some((_, Prop::Num(angle))) = d.props.iter().find(|p| p.0 == "angle") else {
            panic!("no angle")
        };
        assert!((angle - 53.13).abs() < 0.01, "{angle}");
        // Inkscape's drop shadow (flood, composite in, blur, offset, composite over) and
        // the older one (blur of the alpha, offset, flood, composite in, merge).
        for filter in [
            r##"<filter id="f" style="color-interpolation-filters:sRGB">
                <feFlood flood-opacity="0.5" flood-color="rgb(0,0,255)" result="flood"/>
                <feComposite in="flood" in2="SourceGraphic" operator="in" result="composite1"/>
                <feGaussianBlur in="composite1" stdDeviation="2" result="blur"/>
                <feOffset dx="3" dy="4" result="offset"/>
                <feComposite in="SourceGraphic" in2="offset" operator="over" result="composite2"/>
              </filter>"##,
            r##"<filter id="f">
                <feGaussianBlur in="SourceAlpha" stdDeviation="2" result="b"/>
                <feOffset in="b" dx="3" dy="4" result="o"/>
                <feFlood flood-color="#0000ff" flood-opacity="0.5" result="c"/>
                <feComposite in="c" in2="o" operator="in" result="s"/>
                <feMerge><feMergeNode in="s"/><feMergeNode in="SourceGraphic"/></feMerge>
              </filter>"##,
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><defs>{filter}</defs>
                <g filter="url(#f)"><rect width="10" height="10"/></g></svg>"#
            );
            let im = convert(svg.as_bytes()).unwrap();
            assert!(im.notes.is_empty(), "{:?}", im.notes);
            let d = &im.clips[0].filters[0];
            assert_eq!(d.kind, "DropShadowFilter");
            assert!(d.props.contains(&("distance", Prop::Num(5.0))), "{d:?}");
            assert!(
                d.props.contains(&("color", Prop::Str("#0000FF80".into()))),
                "{d:?}"
            );
            assert!(
                d.props.contains(&("blurX", Prop::Num(blur_size(2.0)))),
                "{d:?}"
            );
        }
        // Legacy 5.5 lacks these: drawn plainly, noted.
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">
            <defs><filter id="m"><feMorphology radius="2"/></filter></defs>
            <g style="mix-blend-mode:color-dodge"><rect width="10" height="10"/></g>
            <g filter="url(#m)"><rect width="10" height="10"/></g>
        </svg>"##;
        let im = convert(svg).unwrap();
        assert!(im.clips.is_empty());
        assert_eq!(im.elements.len(), 2);
        assert_eq!(im.notes.len(), 2, "{:?}", im.notes);
    }

    #[test]
    fn text_is_noted() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text x="0" y="5">Hi</text></svg>"#;
        let im = convert(svg).unwrap();
        assert!(im.elements.is_empty());
        assert_eq!(im.notes.len(), 1);
    }
}
