//! Element bounds as legacy 5.5 reports them (`left`, `top`, `width`, `height`): in the parent's
//! pixels, tight around the geometry.
//!
//! - Shapes: the edges, curves by their extrema (strokes are not included).
//! - Groups: the members.
//! - Symbol instances: the symbol's content at the frame shown (graphic: `firstFrame`;
//!   others: the first frame), transformed by the instance's matrix.
//! - Text: the text box with its 2 px gutter on each side, transformed.
//! - Bitmaps: the bitmap's rectangle; primitives: theirs; both transformed.

use ide_model::{Document, PageElement, Timeline};
use ide_render::fonts::FontDb;
use ide_xfl::edges::{self, Segment};

/// A text box's height as legacy 5.5 reports it when it opens a document (checked on 103 text
/// fields, 102 match): each line is its font's `hhea` ascent plus descent, rounded (the font size
/// when the font is missing), with the line spacing between lines; static text in a missing font
/// takes that height, everything else the larger of it and the stored height.
pub fn text_height(t: &ide_model::Text, fonts: Option<&FontDb>) -> f64 {
    let stored = t.height.unwrap_or(0.0);
    let Some(fonts) = fonts else { return stored };
    // Vertical text: its height is its columns' length, as stored.
    if ide_render::text::vertical_of(t).is_some() {
        return stored;
    }
    let lay = ide_render::text::layout(t, fonts, ide_render::text::Platform::Windows);
    let a = t
        .text_runs
        .iter()
        .flat_map(|r| r.iter())
        .next()
        .and_then(|r| r.text_attrs.as_ref()?.get().cloned())
        .unwrap_or_default();
    let size = a.size.unwrap_or(12.0);
    let missing = !lay.missing.is_empty();
    let line = if missing {
        size
    } else {
        let Some(face) = lay.faces.first().and_then(|f| f.face()) else {
            return stored;
        };
        let k = size / f64::from(face.units_per_em());
        ((f64::from(face.ascender()) + f64::from(face.descender()).abs()) * k).round()
    };
    let n = lay.lines.len().max(1) as f64;
    let content = n * line + (n - 1.0) * a.line_spacing.unwrap_or(2.0);
    if missing && t.kind == "DOMStaticText" {
        content
    } else {
        stored.max(content)
    }
}

/// `(x0, y0, x1, y1)` in pixels.
pub type Rect = (f64, f64, f64, f64);

pub fn union(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))),
        (a, None) => a,
        (None, b) => b,
    }
}

/// The bounding box of `r` transformed by `m` (`a b c d tx ty`). Legacy 5.5 works in whole twips
/// and rounds each product (`a·x`, `c·y`, …) on its own.
pub fn transform(m: [f64; 6], r: Rect) -> Rect {
    let [a, b, c, d, tx, ty] = m;
    let pts = [(r.0, r.1), (r.2, r.1), (r.0, r.3), (r.2, r.3)];
    let mut out: Option<Rect> = None;
    for (x, y) in pts {
        let (x, y) = ((x * 20.0).round(), (y * 20.0).round());
        let t = |k: f64, v: f64| (k * v).round();
        let px = (t(a, x) + t(c, y) + tx * 20.0) / 20.0;
        let py = (t(b, x) + t(d, y) + ty * 20.0) / 20.0;
        out = union(out, Some((px, py, px, py)));
    }
    out.unwrap_or(r)
}

fn add_point(r: &mut Option<Rect>, (x, y): (f64, f64)) {
    *r = union(*r, Some((x, y, x, y)));
}

/// A segment's tight bounds (pixels) after `m`. Legacy 5.5 snaps the points to whole twips,
/// transforms them, and rounds curve extrema to the nearest twip (halves down).
fn segment(s: &Segment, m: [f64; 6], r: &mut Option<Rect>) {
    let [ma, mb, mc, md, tx, ty] = m;
    let hu = |v: f64| (v + 0.5).floor();
    let px = |p: edges::Point| {
        // 24.8 fixed point to twips as (v + 128) >> 8: halves round up.
        let (x, y) = ((p.x.twips() + 0.5).floor(), (p.y.twips() + 0.5).floor());
        (
            (hu(ma * x) + hu(mc * y) + tx * 20.0) / 20.0,
            (hu(mb * x) + hu(md * y) + ty * 20.0) / 20.0,
        )
    };
    let (a, b) = (px(s.from), px(s.to));
    add_point(r, a);
    add_point(r, b);
    if let Some(c) = s.ctrl.map(px) {
        // Extremum of a quadratic per axis at t = (a − c) / (a − 2c + b).
        let ext = |a: f64, c: f64, b: f64| {
            let den = a - 2.0 * c + b;
            (den.abs() > 1e-12)
                .then(|| (a - c) / den)
                .filter(|t| *t > 0.0 && *t < 1.0)
        };
        let at = |t: f64| {
            let u = 1.0 - t;
            (
                u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
            )
        };
        let snap = |(x, y): (f64, f64)| {
            // Nearest twip, halves down.
            let f = |v: f64| (v * 20.0 - 0.5 - 1e-9).ceil() / 20.0;
            (f(x), f(y))
        };
        if let Some(t) = ext(a.0, c.0, b.0) {
            add_point(r, snap(at(t)));
        }
        if let Some(t) = ext(a.1, c.1, b.1) {
            add_point(r, snap(at(t)));
        }
    }
}

/// A shape's bounds in its parent's pixels: its edges through `m`.
pub fn shape_bounds(s: &ide_model::Shape, m: [f64; 6]) -> Option<Rect> {
    let mut r = None;
    for e in s.edges.iter().flat_map(|l| l.iter()) {
        let Some(Ok(cmds)) = e.edges.as_deref().map(edges::parse) else {
            continue;
        };
        for seg in edges::segments(&cmds) {
            segment(&seg, m, &mut r);
        }
    }
    r
}

/// A shape's bounds in its own coordinates (no matrix applied).
pub fn shape_local(s: &ide_model::Shape) -> Option<Rect> {
    shape_bounds(s, IDENTITY)
}

const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn matrix(m: Option<&ide_model::node::Wrapped<ide_model::geom::Matrix>>) -> [f64; 6] {
    m.and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    )
}

/// Bounds of a timeline's content at `frame`.
pub fn timeline_at(
    doc: &Document,
    tl: &Timeline,
    frame: u32,
    depth: usize,
    fonts: Option<&FontDb>,
) -> Option<Rect> {
    if depth > 32 {
        return None;
    }
    let _inside = ide_model::nest::Inside::enter("script bounds", tl)?;
    let layers: Vec<&ide_model::Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
    let content = |layer: &ide_model::Layer| {
        let f = layer.frames.iter().flat_map(|l| l.iter()).find(|f| {
            let i = f.index.unwrap_or(0);
            i <= frame && frame < i + f.duration()
        })?;
        let mut r = None;
        for e in f.elements.iter().flat_map(|l| l.iter()) {
            r = union(r, element(doc, e, depth + 1, fonts));
        }
        r
    };
    let kind = |i: usize| layers.get(i).and_then(|l| l.layer_type.as_deref());
    let mut r = None;
    for layer in &layers {
        match layer.layer_type.as_deref() {
            Some("guide" | "folder") => continue,
            // A mask's own shapes don't count; its layers count as far as the mask reaches.
            Some("mask") => continue,
            _ => {}
        }
        let mut b = content(layer);
        if let Some(p) = layer.parent_layer_index.map(|p| p as usize)
            && kind(p) == Some("mask")
        {
            let m = content(layers[p]);
            b = match (b, m) {
                (Some(b), Some(m)) => {
                    let x = (b.0.max(m.0), b.1.max(m.1), b.2.min(m.2), b.3.min(m.3));
                    (x.0 <= x.2 && x.1 <= x.3).then_some(x)
                }
                _ => None,
            };
        }
        r = union(r, b);
    }
    r
}

/// An element's bounds in its parent's pixels.
pub fn element(
    doc: &Document,
    e: &PageElement,
    depth: usize,
    fonts: Option<&FontDb>,
) -> Option<Rect> {
    match e {
        PageElement::Shape(s) => shape_bounds(s, matrix(s.matrix.as_ref())),
        PageElement::Group(g) => {
            let mut r = None;
            for m in g.members.iter().flat_map(|l| l.iter()) {
                r = union(r, element(doc, m, depth, fonts));
            }
            r
        }
        PageElement::SymbolInstance(i) => {
            let name = i.library_item_name.as_deref()?;
            let sym = doc
                .symbols
                .values()
                .find(|s| s.item.name.as_deref() == Some(name))?;
            let tl = sym.item.timeline()?;
            // No symbolType: a movie clip.
            let kind = i.symbol_type.as_deref().unwrap_or("movie clip");
            let graphic = kind == "graphic";
            // A first frame past the end wraps, as playback does.
            let frame = if graphic {
                i.first_frame.unwrap_or(0) % tl.frame_count().max(1)
            } else {
                0
            };
            let r = match timeline_at(doc, tl, frame, depth, fonts) {
                // A button with nothing in its up state: the first state that has something.
                None if kind == "button" => {
                    (1..tl.frame_count()).find_map(|f| timeline_at(doc, tl, f, depth, fonts))?
                }
                r => r?,
            };
            // A 3D clip: the box it is seen in (legacy 5.5 gives an empty one until it has drawn
            // the clip).
            if i.matrix_3d.is_some() {
                return Some(ide_command::three_d::seen_box(doc, i, r, IDENTITY));
            }
            Some(transform(matrix(i.matrix.as_ref()), r))
        }
        PageElement::Text(t) => {
            let (l, top) = (t.left.unwrap_or(0.0), t.top.unwrap_or(0.0));
            let r = (
                l - 2.0,
                top - 2.0,
                l + t.width.unwrap_or(0.0) + 2.0,
                top + text_height(t, fonts) + 2.0,
            );
            Some(transform(matrix(t.matrix.as_ref()), r))
        }
        PageElement::BitmapInstance(b) => {
            let name = b.library_item_name.as_deref()?;
            let item = doc
                .dom
                .media
                .iter()
                .flat_map(|l| l.iter())
                .find(|m| m.name.as_deref() == Some(name))?;
            let mut w = (item.frame_right.unwrap_or(0.0) - item.frame_left.unwrap_or(0.0)) / 20.0;
            let mut h = (item.frame_bottom.unwrap_or(0.0) - item.frame_top.unwrap_or(0.0)) / 20.0;
            // Older documents leave the frame out; the data has the size.
            if w <= 0.0 || h <= 0.0 {
                let bytes = item
                    .bitmap_data_href
                    .as_deref()
                    .and_then(|href| doc.other.get(&format!("bin/{href}")));
                if let Some((pw, ph)) = bytes.and_then(ide_xfl::bitmap::size) {
                    (w, h) = (f64::from(pw), f64::from(ph));
                }
            }
            Some(transform(matrix(b.matrix.as_ref()), (0.0, 0.0, w, h)))
        }
        PageElement::Video(v) => Some(transform(matrix(v.matrix.as_ref()), v.frame())),
        PageElement::Primitive(p) => {
            let (x, y) = (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0));
            let r = (
                x,
                y,
                x + p.object_width.unwrap_or(0.0),
                y + p.object_height.unwrap_or(0.0),
            );
            Some(transform(matrix(p.matrix.as_ref()), r))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_extrema_and_transforms() {
        // A curve bulging to y = −50 (control at −100).
        let cmds = edges::parse("!0 0[1000 -2000 2000 0").unwrap();
        let mut r = None;
        for s in edges::segments(&cmds) {
            segment(&s, IDENTITY, &mut r);
        }
        assert_eq!(r, Some((0.0, -50.0, 100.0, 0.0)));
        let t = transform([2.0, 0.0, 0.0, 1.0, 10.0, 0.0], (0.0, 0.0, 5.0, 5.0));
        assert_eq!(t, (10.0, 0.0, 20.0, 5.0));
    }

    /// Legacy 5.5's rounding, from documents it saved.
    #[test]
    fn twip_rounding_as_legacy() {
        let bounds = |e: &str, m: [f64; 6]| {
            let mut r = None;
            for s in edges::segments(&edges::parse(e).unwrap()) {
                segment(&s, m, &mut r);
            }
            r.map(|r| (r.0 * 20.0, r.1 * 20.0, r.2 * 20.0, r.3 * 20.0))
        };
        // Extrema to the nearest twip, halves down (3414.5 and 3412.5; 1270.52 up).
        assert_eq!(
            bounds("!3413 2023[3416 2146 3413 2269", IDENTITY)
                .unwrap()
                .2,
            3414.0
        );
        assert_eq!(
            bounds("!3413 2023[3412 1950 3413 1840", IDENTITY)
                .unwrap()
                .0,
            3412.0
        );
        assert_eq!(
            bounds("!1223 33[1279 70 1269 141", IDENTITY).unwrap().2,
            1271.0
        );
        // Half-twip points round up: −239.5 → −239, 240.5 → 241.
        assert_eq!(
            bounds("!-239.5 0|240.5 0", IDENTITY),
            Some((-239.0, 0.0, 241.0, 0.0))
        );
        // Transformed boxes round each product: half-width 2 × round(38.748) = 78.
        let k = 0.193_740_844_726_562_5;
        let t = transform([k, k, -k, k, 0.0, 0.0], (-10.0, -10.0, 10.0, 10.0));
        assert_eq!((t.0 * 20.0, t.2 * 20.0), (-78.0, 78.0));
    }
}
