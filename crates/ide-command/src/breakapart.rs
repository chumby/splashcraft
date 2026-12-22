//! Modify ▸ Break Apart on text, symbol instances and bitmaps, as legacy 5.5 does it; groups,
//! drawing objects and primitives are in [`crate::break_apart`].
//!
//! - Text with more than one character comes apart into one static text per character (not
//!   the spaces), each where its glyph was: auto-sized, `advance + 0.2` wide (half the size at
//!   least: 6.2 for 12 px), as tall as its size, its character's attributes without the
//!   alignment, with `lineSpacing` 0. Dynamic and input text come apart into static text too.
//! - A one-character text becomes its glyph's outline, filled with its colour, merged into the
//!   frame's shape.
//! - A symbol instance becomes what its symbol holds on its first frame (a graphic's
//!   `firstFrame`), every layer bottom first, guide layers aside, through the instance's
//!   matrix: raw shapes merge into the frame's shape, everything else (groups, instances,
//!   text) keeps its kind with the matrix composed. The instance's colour effect, filters and
//!   name go; the library keeps the symbol.
//! - A bitmap instance becomes a rectangle the bitmap's size, filled with the bitmap (not
//!   clipped), through the instance's matrix, merged into the frame's shape.

use ide_model::element::{Edge, TextAttrs, TextRun, TextValue};
use ide_model::style::{BitmapFill, Fill, FillStyle, SolidColor};
use ide_model::{Document, Item, List, PageElement, Text};
use ide_render::fonts::FontDb;
use ide_xfl::edges::{Cmd, Coord, Point};

use crate::{Command, Error, FramePath};

const IDENT: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Break Apart on element `index` of `frame` when it is text (needs `fonts`), a symbol
/// instance or a bitmap; `None` for the other kinds.
pub(crate) fn break_apart(
    doc: &Document,
    frame: &FramePath,
    index: usize,
    fonts: Option<&FontDb>,
) -> Option<Result<Command, Error>> {
    let f = crate::frame_ref(doc, frame)?;
    let list = f.elements.clone()?;
    let target = list.items.get(index)?.clone();
    let out = match &target {
        // Scrollable text doesn't come apart: legacy 5.5 greys the command and its JSFL says "The
        // function breakApart is currently unavailable".
        Item::Typed(PageElement::Text(t)) if t.scrollable == Some(true) => {
            return Some(Err(Error::Unsupported));
        }
        Item::Typed(PageElement::Text(t)) => {
            let Some(fonts) = fonts else {
                return Some(Err(Error::Unsupported));
            };
            text(list, index, t, fonts)
        }
        Item::Typed(PageElement::SymbolInstance(i)) => symbol(doc, list, index, i),
        Item::Typed(PageElement::BitmapInstance(b)) => bitmap(doc, list, index, b),
        _ => return None,
    };
    Some(out.map(|elements| Command::SetElements {
        frame: frame.clone(),
        elements,
    }))
}

type Elements = Option<List<PageElement>>;

/// Element `index` taken out and `new` put in its place, raw shapes among them merged into
/// the frame's shape.
fn replace(mut list: List<PageElement>, index: usize, new: Vec<PageElement>) -> Elements {
    list.items.remove(index);
    let mut raw = Vec::new();
    let mut at = index;
    for e in new {
        match e {
            PageElement::Shape(s) if s.is_drawing_object != Some(true) && s.matrix.is_none() => {
                raw.push(s)
            }
            other => {
                list.items.insert(at, Item::Typed(other));
                at += 1;
            }
        }
    }
    let mut out = Some(list);
    for s in &raw {
        out = crate::merged(out.unwrap_or_else(|| List::new("elements")), s);
    }
    out
}

// ------------------------------------------------------------------------------------------
// Text

/// The `left` legacy 5.5 gives right-to-left vertical letters it breaks apart.
const RTL_LEFT: f64 = 132.0;

fn text(
    list: List<PageElement>,
    index: usize,
    t: &Text,
    fonts: &FontDb,
) -> Result<Elements, Error> {
    // Vertical text: letters of the same orientation.
    let vertical = ide_render::text::vertical_of(t);
    let lay = ide_render::text::layout_exact(t, fonts, ide_render::text::Platform::Windows);
    // The characters with their attributes, paragraph breaks aside: one per laid-out glyph.
    let chars: Vec<(char, TextAttrs)> = crate::text::chars(t)
        .into_iter()
        .filter(|c| c.0 != '\r' && c.0 != '\n')
        .collect();
    let shown: Vec<usize> = (0..lay.glyphs.len().min(chars.len()))
        .filter(|&i| !lay.glyphs[i].ch.is_whitespace())
        .collect();
    let m = crate::element_matrix(&PageElement::Text(t.clone())).unwrap_or(IDENT);
    match shown.len() {
        0 => Err(Error::Unsupported),
        1 => {
            let g = &lay.glyphs[shown[0]];
            let face = g.face.and_then(|i| lay.faces.get(i)).and_then(|f| f.face());
            let faux = g
                .face
                .and_then(|i| lay.faux.get(i))
                .copied()
                .unwrap_or_default();
            let Some(face) = face else {
                return Err(Error::Unsupported);
            };
            let mut s =
                glyph_shape(&face, faux, g, &chars[shown[0]].1).ok_or(Error::Unsupported)?;
            crate::transform_edges(&mut s, m);
            Ok(replace(list, index, vec![PageElement::Shape(s)]))
        }
        _ => {
            let mut new = Vec::new();
            for &i in &shown {
                let g = &lay.glyphs[i];
                let mut a = chars[i].1.clone();
                a.alignment = None;
                a.line_spacing = Some(0.0);
                let size = a.size.unwrap_or(12.0);
                let r = |v: f64| (v * 20.0).round() / 20.0;
                // Horizontal: as wide as the advance + 0.2, as high as the size. Vertical:
                // as wide as the size, as long as its cell down the column + 0.2 (an em
                // upright, the advance rotated).
                let (width, height) = match g.vertical {
                    Some(v) if vertical.is_some() => (size, r(f64::from(v.step) / 20.0 + 0.2)),
                    _ => (r((f64::from(g.advance) / 20.0).max(size / 2.0) + 0.2), size),
                };
                let mut letter = Text {
                    kind: "DOMStaticText".into(),
                    font_rendering_mode: t.font_rendering_mode.clone(),
                    orientation: vertical.and(t.orientation.clone()),
                    width: Some(width),
                    height: Some(height),
                    auto_expand: Some(true),
                    is_selectable: Some(false),
                    text_runs: Some(List {
                        items: vec![Item::Typed(TextRun {
                            characters: Some(TextValue {
                                text: g.ch.to_string(),
                                ..Default::default()
                            }),
                            text_attrs: Some(ide_model::node::Wrapped::new("textAttrs", a)),
                            ..Default::default()
                        })],
                        ..List::new("textRuns")
                    }),
                    ..Default::default()
                };
                // Where its own glyph would be, moved to where the glyph was.
                let own = ide_render::text::layout_exact(
                    &letter,
                    fonts,
                    ide_render::text::Platform::Windows,
                );
                let (dx, dy) = own
                    .glyphs
                    .first()
                    .map_or((0, 0), |o| (g.x - o.x, g.y - o.y));
                let (dx, dy) = (f64::from(dx) / 20.0, f64::from(dy) / 20.0);
                let tw = |v: f64| (v * 20.0).round() / 20.0;
                crate::set_matrix(
                    &mut letter.matrix,
                    [
                        m[0],
                        m[1],
                        m[2],
                        m[3],
                        tw(m[4] + m[0] * dx + m[2] * dy),
                        tw(m[5] + m[1] * dx + m[3] * dy),
                    ],
                );
                // Right to left: legacy 5.5 writes each letter's box at `left="132"`, the matrix
                // moved back by as much (12 pt).
                if vertical == Some(true) {
                    letter.left = Some(RTL_LEFT);
                    if let Some(mut lm) = crate::element_matrix(&PageElement::Text(letter.clone()))
                    {
                        lm[4] = tw(lm[4] - RTL_LEFT);
                        crate::set_matrix(&mut letter.matrix, lm);
                    }
                }
                new.push(PageElement::Text(letter));
            }
            Ok(replace(list, index, new))
        }
    }
}

/// A glyph's outline as a raw shape in the text's own coordinates (twips), filled with the
/// character's colour.
fn glyph_shape(
    face: &ttf_parser::Face<'_>,
    faux: ide_render::fonts::Faux,
    g: &ide_render::text::Glyph,
    a: &TextAttrs,
) -> Option<ide_model::Shape> {
    let gid = face.glyph_index(g.ch)?;
    let mut o = Outline {
        k: f64::from(g.size) / f64::from(face.units_per_em()),
        ox: f64::from(g.x),
        oy: f64::from(g.y),
        contours: Vec::new(),
        cur: Vec::new(),
        pen: (0.0, 0.0),
        rotated: g.vertical.is_some_and(|v| v.rotated),
    };
    faux.outline(face, gid, &mut o);
    o.close_contour();
    if o.contours.is_empty() {
        return None;
    }
    // The fill on the inside: the right of a contour that turns clockwise on the screen (legacy
    // 5.5's text shapes; TrueType's outer contours), else the left. Inner contours turn the other
    // way, so the same side leaves them empty.
    let outer = o
        .contours
        .iter()
        .max_by(|a, b| area(a).abs().total_cmp(&area(b).abs()))?;
    let right = area(outer) > 0.0;
    let edges = o
        .contours
        .iter()
        .map(|c| Item::Typed(edge(c, right)))
        .collect();
    let color = a.fill_color.clone().unwrap_or_else(|| "#000000".into());
    Some(ide_model::Shape {
        fills: Some(List {
            items: vec![Item::Typed(FillStyle {
                index: Some(1),
                fill: Some(Fill::Solid(SolidColor {
                    color: (color != "#000000").then_some(color),
                    alpha: a.alpha.filter(|v| *v != 1.0),
                    ..Default::default()
                })),
                ..Default::default()
            })],
            ..List::new("fills")
        }),
        edges: Some(List {
            items: edges,
            ..List::new("edges")
        }),
        ..Default::default()
    })
}

/// One contour's commands, in twips.
type Contour = Vec<Cmd>;

fn pt(x: f64, y: f64) -> Point {
    Point::new(Coord::from_twips(x.round()), Coord::from_twips(y.round()))
}

fn edge(c: &Contour, right: bool) -> Edge {
    Edge {
        fill_style0: (!right).then_some(1),
        fill_style1: right.then_some(1),
        edges: Some(ide_xfl::edges::write(c)),
        ..Default::default()
    }
}

/// Twice the signed area of a contour (on-curve points), positive when it turns clockwise
/// on the screen (y down).
fn area(c: &Contour) -> f64 {
    let pts: Vec<(f64, f64)> = c
        .iter()
        .filter_map(|cmd| match *cmd {
            Cmd::Move(p) | Cmd::Line(p) | Cmd::Curve(_, p) => Some((p.x.twips(), p.y.twips())),
            Cmd::Select(_) => None,
        })
        .collect();
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum()
}

/// Glyph outlines as contours of lines and quadratic curves (cubics as two quadratics).
struct Outline {
    k: f64,
    ox: f64,
    oy: f64,
    contours: Vec<Contour>,
    cur: Contour,
    pen: (f64, f64),
    rotated: bool,
}

impl Outline {
    fn map(&self, x: f32, y: f32) -> (f64, f64) {
        // A rotated glyph (vertical text's `rotation`) turned 90° clockwise, as drawn.
        let (dx, dy) = if self.rotated {
            (f64::from(y), f64::from(x))
        } else {
            (f64::from(x), -f64::from(y))
        };
        (self.ox + dx * self.k, self.oy + dy * self.k)
    }
    fn close_contour(&mut self) {
        if self.cur.len() > 1 {
            // Back to the start, as legacy 5.5's contours end.
            if let Some(Cmd::Move(start)) = self.cur.first().copied() {
                let end = match self.cur.last() {
                    Some(Cmd::Line(p)) | Some(Cmd::Curve(_, p)) => Some(*p),
                    _ => None,
                };
                if end != Some(start) {
                    self.cur.push(Cmd::Line(start));
                }
            }
            self.contours.push(std::mem::take(&mut self.cur));
        } else {
            self.cur.clear();
        }
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close_contour();
        let p = self.map(x, y);
        self.pen = p;
        self.cur.push(Cmd::Move(pt(p.0, p.1)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.map(x, y);
        self.pen = p;
        self.cur.push(Cmd::Line(pt(p.0, p.1)));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let c = self.map(x1, y1);
        let p = self.map(x, y);
        self.pen = p;
        self.cur.push(Cmd::Curve(pt(c.0, c.1), pt(p.0, p.1)));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        // A cubic as two quadratics, split at t = 1/2.
        let p0 = self.pen;
        let (c1, c2, p3) = (self.map(x1, y1), self.map(x2, y2), self.map(x, y));
        let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let (a, b, c) = (mid(p0, c1), mid(c1, c2), mid(c2, p3));
        let (d, e) = (mid(a, b), mid(b, c));
        let m = mid(d, e);
        let q = |p0: (f64, f64), c1: (f64, f64), c2: (f64, f64), p3: (f64, f64)| {
            (
                (3.0 * (c1.0 + c2.0) - (p0.0 + p3.0)) / 4.0,
                (3.0 * (c1.1 + c2.1) - (p0.1 + p3.1)) / 4.0,
            )
        };
        let q1 = q(p0, a, d, m);
        let q2 = q(m, e, c, p3);
        self.cur.push(Cmd::Curve(pt(q1.0, q1.1), pt(m.0, m.1)));
        self.cur.push(Cmd::Curve(pt(q2.0, q2.1), pt(p3.0, p3.1)));
        self.pen = p3;
    }
    fn close(&mut self) {
        self.close_contour();
    }
}

// ------------------------------------------------------------------------------------------
// Symbols

fn symbol(
    doc: &Document,
    list: List<PageElement>,
    index: usize,
    i: &ide_model::SymbolInstance,
) -> Result<Elements, Error> {
    let name = i.library_item_name.as_deref().ok_or(Error::NoElement)?;
    let item = crate::library::symbol_item(doc, name).ok_or(Error::NoElement)?;
    let tl = item.timeline().ok_or(Error::NoElement)?;
    // A graphic shows its first frame setting; movie clips and buttons their first frame.
    let frame = if item.symbol_type() == "graphic" {
        i.first_frame.unwrap_or(0)
    } else {
        0
    };
    let m = crate::element_matrix(&PageElement::SymbolInstance(i.clone())).unwrap_or(IDENT);
    let mut new = Vec::new();
    let layers: Vec<&ide_model::Layer> = tl.layers.iter().flat_map(|l| l.iter()).collect();
    // Layers are listed top first: their contents come out bottom first.
    for l in layers.into_iter().rev() {
        if matches!(l.layer_type.as_deref(), Some("guide" | "folder")) {
            continue;
        }
        let Some(f) = l.frames.iter().flat_map(|f| f.iter()).find(|f| {
            let at = f.index.unwrap_or(0);
            at <= frame && frame < at + f.duration()
        }) else {
            continue;
        };
        for e in f.elements.iter().flat_map(|l| l.iter()) {
            let mut e = e.clone();
            crate::transform(&mut e, m, false);
            new.push(e);
        }
    }
    Ok(replace(list, index, new))
}

// ------------------------------------------------------------------------------------------
// Bitmaps

fn bitmap(
    doc: &Document,
    list: List<PageElement>,
    index: usize,
    b: &ide_model::BitmapInstance,
) -> Result<Elements, Error> {
    let name = b.library_item_name.as_deref().ok_or(Error::NoElement)?;
    let item = doc
        .dom
        .media
        .iter()
        .flat_map(List::iter)
        .find(|x| x.name.as_deref() == Some(name))
        .ok_or(Error::NoElement)?;
    let (w, h) = (
        item.frame_right.ok_or(Error::Unsupported)?,
        item.frame_bottom.ok_or(Error::Unsupported)?,
    );
    // The bitmap's rectangle (twips), the fill one twip per twentieth of a pixel, as legacy 5.5
    // starts it: from the bottom right corner, anticlockwise on the screen.
    let c = vec![
        Cmd::Move(pt(w, h)),
        Cmd::Line(pt(0.0, h)),
        Cmd::Line(pt(0.0, 0.0)),
        Cmd::Line(pt(w, 0.0)),
        Cmd::Line(pt(w, h)),
    ];
    let mut s = ide_model::Shape {
        fills: Some(List {
            items: vec![Item::Typed(FillStyle {
                index: Some(1),
                fill: Some(Fill::Bitmap(BitmapFill {
                    bitmap_path: Some(name.to_owned()),
                    bitmap_is_clipped: Some(false),
                    matrix: Some(ide_model::node::Wrapped::new(
                        "matrix",
                        ide_model::geom::Matrix {
                            a: Some(20.0),
                            d: Some(20.0),
                            ..Default::default()
                        },
                    )),
                    ..Default::default()
                })),
                ..Default::default()
            })],
            ..List::new("fills")
        }),
        edges: Some(List {
            items: vec![Item::Typed(edge(&c, area(&c) > 0.0))],
            ..List::new("edges")
        }),
        ..Default::default()
    };
    let m = crate::element_matrix(&PageElement::BitmapInstance(b.clone())).unwrap_or(IDENT);
    crate::transform_edges(&mut s, m);
    Ok(replace(list, index, vec![PageElement::Shape(s)]))
}
