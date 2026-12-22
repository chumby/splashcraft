//! Symbols: Modify ▸ Convert to Symbol (F8) and Swap Symbol, written as legacy 5.5 writes them.
//!
//! What legacy 5.5 does on Convert to Symbol:
//! - The registration point is a corner, an edge midpoint or the centre of the selection's
//!   bounds. The bounds are the geometry's, without stroke widths, with curves measured at
//!   their extremes. A midpoint is rounded down to whole twips.
//! - The new symbol has one layer, "Layer 1", with one keyframe. Its content is the selection
//!   moved so that the registration point is at (0, 0). Raw shapes have their edges moved;
//!   drawing objects, primitives, instances and groups (and the members of groups) have
//!   their matrices moved. Raw shapes from several layers merge into one shape, upper layers
//!   on top. Other elements keep their order, lower layers first.
//! - The selection leaves the stage. A selected part of a frame's shape is cut out of it.
//! - An instance takes the selection's place on top of the topmost layer that had selected
//!   elements. Its matrix moves it to the registration point. Its transformation point is
//!   the bounds' centre, relative to the registration point. A graphic instance loops.
//! - `<Include>` gets `itemIcon="1"` for a graphic and `"0"` for a button. The `itemID` is
//!   the save time in hex, then a counter. The `<symbols>` list is kept in library order
//!   (see [`natural_cmp`]).

use crate::{Command, ElementPath, Error, FramePath};
use ide_model::node::Wrapped;
use ide_model::{Document, Item, List, PageElement, TimelineRef};

/// A symbol's behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    MovieClip,
    Button,
    Graphic,
}

impl Kind {
    /// The `symbolType` attribute (`None` for a movie clip, legacy 5.5's default).
    pub fn attr(self) -> Option<&'static str> {
        match self {
            Kind::MovieClip => None,
            Kind::Button => Some("button"),
            Kind::Graphic => Some("graphic"),
        }
    }
    pub fn of(symbol_type: &str) -> Self {
        match symbol_type {
            "button" => Kind::Button,
            "graphic" => Kind::Graphic,
            _ => Kind::MovieClip,
        }
    }
    fn icon(self) -> Option<&'static str> {
        match self {
            Kind::MovieClip => None,
            Kind::Button => Some("0"),
            Kind::Graphic => Some("1"),
        }
    }
}

/// The registration grid: column and row, each 0 (left, top), 1 (centre) or 2 (right,
/// bottom).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registration {
    pub col: u8,
    pub row: u8,
}

impl Default for Registration {
    /// Top left, legacy 5.5's default.
    fn default() -> Self {
        Self { col: 0, row: 0 }
    }
}

impl Registration {
    /// JSFL's names: `"top left"`, `"center"`, `"bottom right"`, …
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().to_ascii_lowercase();
        if s == "center" || s == "centre" {
            return Some(Self { col: 1, row: 1 });
        }
        let mut row = 1;
        let mut col = 1;
        let mut words = 0;
        for w in s.split_whitespace() {
            words += 1;
            match w {
                "top" => row = 0,
                "bottom" => row = 2,
                "left" => col = 0,
                "right" => col = 2,
                "center" | "centre" => {}
                _ => return None,
            }
        }
        (words > 0).then_some(Self { col, row })
    }
}

/// What to convert: elements of keyframes (one timeline), and selected parts of frames'
/// merge shapes (one for a frame).
#[derive(Debug, Clone, Default)]
pub struct Selection {
    pub elements: Vec<(FramePath, Vec<usize>)>,
    pub parts: Vec<(FramePath, ide_geom::select::Part)>,
}

/// A library item name not yet in use: "Symbol 1", "Symbol 2", …
pub fn next_name(doc: &Document) -> String {
    (1..)
        .map(|n| format!("Symbol {n}"))
        .find(|n| !name_taken(doc, n))
        .unwrap_or_default()
}

/// Whether a library item (symbol, bitmap, folder, …) already has this name, be it in other
/// capitals: legacy 5.5 refuses "ball" where there is "Ball".
pub fn name_taken(doc: &Document, name: &str) -> bool {
    // (Nor can "a?b" and an item really called "a&#063b" share a file.)
    let file = format!("LIBRARY/{}", href(name));
    let name = name.to_lowercase();
    names(doc).any(|n| n.to_lowercase() == name)
        || doc
            .symbols
            .get(&file)
            .is_some_and(|s| s.item.name.is_some())
}

/// Whether there is a library item of exactly this name. (Documents of older versions can have
/// "ball" and "Ball".)
pub fn has_item(doc: &Document, name: &str) -> bool {
    names(doc).any(|n| n == name)
}

fn names(doc: &Document) -> impl Iterator<Item = &str> {
    let symbols = doc.symbols.values().filter_map(|s| s.item.name.as_deref());
    let others = [&doc.dom.media, &doc.dom.folders, &doc.dom.fonts]
        .into_iter()
        .flatten()
        .flat_map(List::iter)
        .filter_map(|m| m.name.as_deref());
    symbols.chain(others)
}

/// An item's name as the library takes it from what was typed: without spaces around it, `\` as
/// `-`.
pub fn clean_name(typed: &str) -> String {
    typed.trim().replace('\\', "-")
}

/// The file of a symbol called `name`, in `LIBRARY`, and so its `<Include>`'s `href`: the
/// characters files can't have everywhere are written `&#` and three digits.
pub fn href(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        if "\"*,:;<=>?[]|".contains(c) {
            out.push_str(&format!("&#{:03}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out + ".xml"
}

/// A fresh `itemID`: `now` in hex, then one past the highest counter used with it.
pub(crate) fn item_id(doc: &Document, now: u64) -> String {
    let prefix = format!("{now:08x}-");
    let ids = doc
        .symbols
        .values()
        .filter_map(|s| s.item.item_id.clone())
        .chain(
            [&doc.dom.media, &doc.dom.folders, &doc.dom.fonts]
                .into_iter()
                .flatten()
                .flat_map(List::iter)
                .filter_map(|m| m.item_id.clone()),
        );
    let n = ids
        .filter_map(|id| u64::from_str_radix(id.strip_prefix(&prefix)?, 16).ok())
        .max()
        .unwrap_or(0)
        + 1;
    format!("{prefix}{n:08x}")
}

/// Bounds `(x0, y0, x1, y1)` in pixels.
type Rect = (f64, f64, f64, f64);

fn union(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))),
        (a, None) => a,
        (None, b) => b,
    }
}

fn apply_m(m: [f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The bounds of segments (edge units) mapped through `m` (pixels), curves at their extremes.
fn segs_bounds<'a>(segs: impl IntoIterator<Item = &'a ide_geom::Seg>, m: [f64; 6]) -> Option<Rect> {
    let k = f64::from(20 * ide_geom::seg::PER_TWIP as i32);
    let px = |p: ide_geom::Pt| apply_m(m, (p.x as f64 / k, p.y as f64 / k));
    // Each axis: the ends, and a curve's extreme where it lies between them.
    let mut r: Option<Rect> = None;
    for s in segs {
        let (a, e) = (px(s.from), px(s.to));
        let (mut lo, mut hi) = ((a.0.min(e.0), a.1.min(e.1)), (a.0.max(e.0), a.1.max(e.1)));
        if let Some(c) = s.ctrl {
            let c = px(c);
            let ext = |a: f64, c: f64, e: f64| {
                let den = a - 2.0 * c + e;
                let t = if den == 0.0 { -1.0 } else { (a - c) / den };
                (t > 0.0 && t < 1.0)
                    .then_some((1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * c + t * t * e)
            };
            if let Some(v) = ext(a.0, c.0, e.0) {
                (lo.0, hi.0) = (lo.0.min(v), hi.0.max(v));
            }
            if let Some(v) = ext(a.1, c.1, e.1) {
                (lo.1, hi.1) = (lo.1.min(v), hi.1.max(v));
            }
        }
        r = union(r, Some((lo.0, lo.1, hi.0, hi.1)));
    }
    r
}

fn rect_bounds(m: [f64; 6], (x0, y0, x1, y1): Rect) -> Option<Rect> {
    let mut r = None;
    for p in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        let (x, y) = apply_m(m, p);
        r = union(r, Some((x, y, x, y)));
    }
    r
}

fn own_matrix(slot: &Option<Wrapped<ide_model::geom::Matrix>>) -> [f64; 6] {
    slot.as_ref().and_then(|w| w.get()).map_or(
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        ide_model::geom::Matrix::values,
    )
}

/// An element's bounds through `m`, without stroke widths (as legacy 5.5 measures a selection for
/// Convert to Symbol).
pub(crate) fn element_bounds(
    doc: &Document,
    e: &PageElement,
    m: [f64; 6],
    depth: u32,
) -> Option<Rect> {
    match e {
        PageElement::Shape(s) => {
            let map = ide_geom::xfl::from_shape(s);
            let m = crate::compose(m, own_matrix(&s.matrix));
            segs_bounds(map.edges.iter().map(|e| &e.seg), m)
        }
        PageElement::Primitive(p) => {
            let o = ide_geom::primitive::outline(p);
            let m = crate::compose(m, own_matrix(&p.matrix));
            segs_bounds(o.contours.iter().flatten(), m)
        }
        PageElement::Group(g) => g
            .members
            .iter()
            .flat_map(List::iter)
            .fold(None, |r, x| union(r, element_bounds(doc, x, m, depth))),
        PageElement::SymbolInstance(i) => {
            if depth > 32 {
                return None;
            }
            // A 3D clip: as it is seen.
            if i.matrix_3d.is_some() {
                let mut flat = i.clone();
                (flat.matrix, flat.matrix_3d) = (None, None);
                let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                let b = element_bounds(doc, &PageElement::SymbolInstance(flat), ident, depth)?;
                return Some(crate::three_d::seen_box(doc, i, b, m));
            }
            let name = i.library_item_name.as_deref()?;
            let m = crate::compose(m, own_matrix(&i.matrix));
            // A compiled clip (an AS2 v2 component): its box (a Button 100 × 22).
            if i.is_compiled_clip() {
                let (x0, y0, x1, y1) = doc.compiled_clip_rect(name)?;
                let p = |x: f64, y: f64| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
                let pts = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
                let xs = pts.iter().map(|q| q.0);
                let ys = pts.iter().map(|q| q.1);
                return Some((
                    xs.clone().fold(f64::MAX, f64::min),
                    ys.clone().fold(f64::MAX, f64::min),
                    xs.fold(f64::MIN, f64::max),
                    ys.fold(f64::MIN, f64::max),
                ));
            }
            let tl = doc.timeline(&TimelineRef::Symbol(name.to_owned()))?;
            let _inside = ide_model::nest::Inside::enter("element bounds", tl)?;
            let at = i.first_frame.unwrap_or(0);
            let mut r = None;
            for l in tl.layers.iter().flat_map(List::iter) {
                if matches!(l.layer_type.as_deref(), Some("guide" | "folder")) {
                    continue;
                }
                let f = l.frames.iter().flat_map(List::iter).find(|f| {
                    let i = f.index.unwrap_or(0);
                    i <= at && at < i + f.duration.unwrap_or(1)
                });
                for x in f
                    .iter()
                    .flat_map(|f| f.elements.iter())
                    .flat_map(List::iter)
                {
                    r = union(r, element_bounds(doc, x, m, depth + 1));
                }
            }
            r
        }
        PageElement::BitmapInstance(b) => {
            let name = b.library_item_name.as_deref()?;
            let item = doc
                .dom
                .media
                .iter()
                .flat_map(List::iter)
                .find(|x| x.name.as_deref() == Some(name))?;
            let (w, h) = (item.frame_right? / 20.0, item.frame_bottom? / 20.0);
            rect_bounds(crate::compose(m, own_matrix(&b.matrix)), (0.0, 0.0, w, h))
        }
        PageElement::Video(v) => rect_bounds(crate::compose(m, own_matrix(&v.matrix)), v.frame()),
        PageElement::Text(t) => {
            let (l, top) = (t.left.unwrap_or(0.0), t.top.unwrap_or(0.0));
            rect_bounds(
                crate::compose(m, own_matrix(&t.matrix)),
                (
                    l,
                    top,
                    l + t.width.unwrap_or(0.0),
                    top + t.height.unwrap_or(0.0),
                ),
            )
        }
    }
}

/// A raw shape on a frame (not a drawing object, not in a group): merged when drawn.
fn is_raw(e: &PageElement) -> bool {
    matches!(e, PageElement::Shape(s) if s.is_drawing_object != Some(true) && s.matrix.is_none())
}

/// The new symbol's file, with one layer holding `elements`.
pub(crate) fn symbol_file(
    name: &str,
    kind: Kind,
    id: &str,
    now: u64,
    elements: List<PageElement>,
) -> ide_model::SymbolFile {
    const XML: &str = concat!(
        r#"<DOMSymbolItem xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" "#,
        r#"xmlns="http://ns.adobe.com/xfl/2008/" name="" itemID="" symbolType="" "#,
        r#"lastModified="0">"#,
        "\n  <timeline>",
        "\n    <DOMTimeline name=\"\">",
        "\n      <layers>",
        "\n        <DOMLayer name=\"Layer 1\" color=\"#4FFF4F\" current=\"true\" isSelected=\"true\">",
        "\n          <frames>",
        "\n            <DOMFrame index=\"0\" keyMode=\"9728\">",
        "\n              <elements/>",
        "\n            </DOMFrame>",
        "\n          </frames>",
        "\n        </DOMLayer>",
        "\n      </layers>",
        "\n    </DOMTimeline>",
        "\n  </timeline>",
        "\n</DOMSymbolItem>"
    );
    use ide_model::XmlNode;
    let d = ide_xfl::xml::parse_document(XML.as_bytes()).expect("the symbol template parses");
    let mut item = ide_model::SymbolItem::from_xml(&d.root);
    item.name = Some(name.to_owned());
    item.item_id = Some(id.to_owned());
    item.symbol_type = kind.attr().map(str::to_owned);
    item.last_modified = Some(now);
    let tl = item
        .timeline
        .as_mut()
        .and_then(|l| l.iter_mut().next())
        .expect("the template has a timeline");
    tl.name = Some(name.to_owned());
    let frame = tl
        .layers
        .as_mut()
        .and_then(|l| l.iter_mut().next())
        .and_then(|l| l.frames.as_mut())
        .and_then(|f| f.iter_mut().next())
        .expect("the template has a frame");
    frame.elements = Some(elements);
    ide_model::SymbolFile {
        item,
        style: d.style,
    }
}

/// Library order: case aside, with runs of digits compared as numbers ("5-GR" < "60_gr" <
/// "168x128_ad", as in the corpus's `<symbols>` lists).
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (m, n) = (run(&mut x), run(&mut y));
                let (m, n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let o = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// The command that adds symbol `file` (named `name`) to the library: its file, and its `<Include>`
/// in legacy 5.5's library order (legacy 5.5 keeps the list sorted so; job m4-sym-rt).
pub(crate) fn add_symbol(
    doc: &Document,
    name: &str,
    kind: Kind,
    id: String,
    now: u64,
    file: ide_model::SymbolFile,
) -> Command {
    let href = href(name);
    let mut includes = doc
        .dom
        .symbols
        .clone()
        .unwrap_or_else(|| List::new("symbols"));
    let at = includes
        .items
        .iter()
        .position(|it| match it {
            Item::Typed(i) => i
                .href
                .as_deref()
                .and_then(|h| h.strip_suffix(".xml"))
                .is_some_and(|n| natural_cmp(n, name) == std::cmp::Ordering::Greater),
            _ => false,
        })
        .unwrap_or(includes.items.len());
    includes.items.insert(
        at,
        Item::Typed(ide_model::Include {
            href: Some(href.clone()),
            item_icon: kind.icon().map(str::to_owned),
            load_immediate: Some(false),
            item_id: Some(id),
            last_modified: Some(now),
            ..Default::default()
        }),
    );
    Command::SetSymbols {
        includes: Some(includes),
        files: vec![(format!("LIBRARY/{href}"), Some(file.into()))],
    }
}

/// Modify ▸ Convert to Symbol: the selection becomes a new symbol `name` of `kind`, and an
/// instance of it takes the selection's place. `now` (Unix seconds) stamps the library item.
/// Returns the command and where the new instance is.
pub fn convert(
    doc: &Document,
    sel: &Selection,
    name: &str,
    kind: Kind,
    reg: Registration,
    now: u64,
) -> Result<(Command, ElementPath), Error> {
    let name = &clean_name(name);
    if name.is_empty() || name.contains('/') {
        return Err(Error::BadName);
    }
    if name_taken(doc, name) {
        return Err(Error::NameTaken);
    }
    // The frames involved, bottom layer first.
    let mut frames: Vec<FramePath> = sel.elements.iter().map(|(f, _)| f.clone()).collect();
    frames.extend(sel.parts.iter().map(|(f, _)| f.clone()));
    frames.sort_by_key(|f| std::cmp::Reverse((f.layer, f.keyframe)));
    frames.dedup();
    let Some(top) = frames.last().cloned() else {
        return Err(Error::NoElement);
    };
    if frames.iter().any(|f| f.timeline != top.timeline) {
        return Err(Error::Unsupported);
    }

    // Take the selection off each frame, keeping what was taken in stacking order.
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    let mut taken: Vec<PageElement> = Vec::new();
    for f in &frames {
        let mut which: Vec<usize> = sel
            .elements
            .iter()
            .filter(|(g, _)| g == f)
            .flat_map(|(_, w)| w.iter().copied())
            .collect();
        which.sort_unstable();
        which.dedup();
        let mut list = crate::frame_ref(&work, f)
            .and_then(|x| x.elements.clone())
            .unwrap_or_else(|| List::new("elements"));
        let mut mine = Vec::new();
        for &i in which.iter().rev() {
            if i >= list.items.len() {
                continue;
            }
            match list.items.remove(i) {
                Item::Typed(e) => mine.push(e),
                // A kind the model keeps as XML can't be moved yet: put it back.
                other => list.items.insert(i, other),
            }
        }
        mine.reverse();
        if !which.is_empty() {
            let c = Command::SetElements {
                frame: f.clone(),
                elements: Some(list),
            };
            crate::apply(&mut work, &c)?;
            cmds.push(c);
        }
        if let Some((_, part)) = sel.parts.iter().find(|(g, _)| g == f) {
            let (list, at, shape, map) = crate::merge_state(&work, f)?;
            let piece = ide_geom::select::piece(&map, part);
            if !piece.edges.is_empty() {
                let rest = ide_geom::select::delete(&map, part);
                let mut cut = ide_model::Shape {
                    fills: shape.fills.clone(),
                    strokes: shape.strokes.clone(),
                    ..Default::default()
                };
                ide_geom::xfl::store(&mut cut, &piece);
                let c = Command::SetElements {
                    frame: f.clone(),
                    elements: crate::with_shape(list, at, shape, &rest),
                };
                crate::apply(&mut work, &c)?;
                cmds.push(c);
                // The part was drawn in the merge shape, below the frame's other elements.
                mine.insert(0, PageElement::Shape(cut));
            }
        }
        taken.extend(mine);
    }
    if taken.is_empty() {
        return Err(Error::NoElement);
    }

    // The registration point (twips).
    let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let b = taken
        .iter()
        .fold(None, |r, e| union(r, element_bounds(doc, e, ident, 0)))
        .unwrap_or((0.0, 0.0, 0.0, 0.0));
    let tw = |v: f64| (v * 20.0).round();
    let (x0, y0, x1, y1) = (tw(b.0), tw(b.1), tw(b.2), tw(b.3));
    let (cx, cy) = (((x0 + x1) / 2.0).floor(), ((y0 + y1) / 2.0).floor());
    let rx = [x0, cx, x1][usize::from(reg.col.min(2))];
    let ry = [y0, cy, y1][usize::from(reg.row.min(2))];

    // The symbol's content, moved so the registration point is its origin.
    let by = [1.0, 0.0, 0.0, 1.0, -rx / 20.0, -ry / 20.0];
    let mut content: Option<List<PageElement>> = Some(List::new("elements"));
    for mut e in taken {
        crate::transform(&mut e, by, false);
        let list = content.take().unwrap_or_else(|| List::new("elements"));
        content = if is_raw(&e) {
            let PageElement::Shape(s) = &e else {
                unreachable!()
            };
            crate::merged(list, s)
        } else {
            let mut list = list;
            list.items.push(Item::Typed(e));
            Some(list)
        };
    }
    let content = content.unwrap_or_else(|| List::new("elements"));

    // The library item.
    let id = item_id(doc, now);
    let file = symbol_file(name, kind, &id, now, content);
    cmds.insert(0, add_symbol(doc, name, kind, id, now, file));

    // The instance, on top of the topmost frame.
    let nz = |v: f64| (v != 0.0).then_some(v);
    let mut inst = ide_model::element::SymbolInstance {
        library_item_name: Some(name.to_owned()),
        symbol_type: kind.attr().map(str::to_owned),
        loop_mode: (kind == Kind::Graphic).then(|| "loop".to_owned()),
        transformation_point: Some(Wrapped::new(
            "transformationPoint",
            ide_model::geom::Point {
                x: nz((cx - rx) / 20.0),
                y: nz((cy - ry) / 20.0),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    crate::set_matrix(&mut inst.matrix, [1.0, 0.0, 0.0, 1.0, rx / 20.0, ry / 20.0]);
    let mut list = crate::frame_ref(&work, &top)
        .and_then(|x| x.elements.clone())
        .unwrap_or_else(|| List::new("elements"));
    list.items
        .push(Item::Typed(PageElement::SymbolInstance(inst)));
    let at = ElementPath {
        timeline: top.timeline.clone(),
        layer: top.layer,
        keyframe: top.keyframe,
        element: vec![list.items.len() - 1],
    };
    cmds.push(Command::SetElements {
        frame: top,
        elements: Some(list),
    });
    Ok((Command::Batch(cmds), at))
}

/// A symbol instance's own setting, as the Properties panel and JSFL set them.
#[derive(Debug, Clone, PartialEq)]
pub enum InstanceProp {
    /// The instance name ("" for none).
    Name(String),
    /// "movie clip", "graphic" or "button".
    Behavior(String),
    /// A graphic's Looping ▸ Options: "loop", "play once", "single frame".
    Loop(String),
    /// A graphic's first frame, zero-based (Properties shows it one-based).
    FirstFrame(u32),
    /// Display ▸ Render: "none" (Original), "cache", "export".
    Render(String),
    /// Display ▸ Render ▸ Export as Bitmap's background: Opaque (`true`) or Transparent.
    Opaque(bool),
    /// Export as Bitmap's Opaque background colour (`#RRGGBB`; white is the default).
    Matte(String),
    /// Display ▸ Blending ("normal" for none).
    Blend(String),
    /// Display ▸ Visible.
    Visible(bool),
    /// A button's Tracking ▸ Track as Menu Item.
    TrackAsMenu(bool),
    /// The instance's ActionScript 2.0 handlers (the Actions panel; "" for none).
    Script(String),
    /// Locked on the stage (Modify ▸ Arrange ▸ Lock; `element.locked`).
    Locked(bool),
}

/// Sets `prop` on the symbol instance at `path`, as legacy 5.5 saves it:
/// - a new behaviour writes `symbolType` (none for a movie clip); a graphic gets
///   `loop="loop"`, the others lose `loop` and `firstFrame` (pi_mc_to_*, pi_graphic_to_mc);
/// - the first frame stays within the graphic's frames (pa_inst_loop);
/// - Render writes `cacheAsBitmap` or `exportAsBitmap`; Visible off `isVisible="false"`;
///   Track as Menu Item `trackAsMenu`.
pub fn set_instance(
    doc: &Document,
    path: &ElementPath,
    prop: &InstanceProp,
) -> Result<Command, Error> {
    let mut i = match crate::element(doc, path).cloned() {
        Some(PageElement::SymbolInstance(i)) => i,
        // A video instance has only its name (Properties ▸ instance name).
        Some(PageElement::Video(mut v)) => {
            let InstanceProp::Name(n) = prop else {
                return Err(Error::NoElement);
            };
            v.name = (!n.is_empty()).then(|| n.clone());
            return Ok(Command::Replace {
                path: path.clone(),
                element: Box::new(PageElement::Video(v)),
            });
        }
        _ => return Err(Error::NoElement),
    };
    match prop {
        InstanceProp::Name(n) => i.name = (!n.is_empty()).then(|| n.clone()),
        InstanceProp::Behavior(t) => {
            let t = match t.as_str() {
                "graphic" => "graphic",
                "button" => "button",
                _ => "movie clip",
            };
            i.symbol_type = (t != "movie clip").then(|| t.to_owned());
            // Only movie clips are 3D.
            if t != "movie clip" {
                crate::three_d::flatten(&mut i);
            }
            // A graphic loses its script (legacy 5.5), filters and blend mode; its colour effect
            // stays. Legacy 5.5 drops its name too: ours is there again when it is changed back.
            if t == "graphic" {
                i.loop_mode.get_or_insert_with(|| "loop".to_owned());
                i.set_script(None);
                i.filters = None;
                i.blend_mode = None;
            } else {
                i.loop_mode = None;
                i.first_frame = None;
            }
            if t != "button" {
                i.track_as_menu = None;
            }
        }
        InstanceProp::Loop(l) => i.loop_mode = Some(l.clone()),
        InstanceProp::FirstFrame(n) => {
            let sym = crate::TimelineRef::Symbol(i.library_item_name.clone().unwrap_or_default());
            let last = crate::frames::frame_count(doc, &sym).saturating_sub(1);
            let n = (*n).min(last);
            i.first_frame = (n > 0).then_some(n);
        }
        InstanceProp::Render(r) => {
            i.cache_as_bitmap = (r == "cache").then_some(true);
            i.export_as_bitmap = (r == "export").then_some(true);
            // The background goes with Export as Bitmap and Cache as Bitmap (an opaque cached
            // instance publishes it).
            if r != "export" && r != "cache" {
                i.bits32 = None;
                i.matte_color = None;
            }
        }
        // `bits32="false"`, and `<MatteColor color="#FF0000"/>` unless white.
        InstanceProp::Opaque(o) => i.bits32 = o.then_some(false),
        InstanceProp::Matte(c) => {
            let c = c.to_ascii_uppercase();
            i.matte_color = (c != "#FFFFFF").then(|| {
                let mut e = ide_xfl::xml::Element::new("MatteColor");
                e.set_attr("color", c);
                e
            });
        }
        InstanceProp::Blend(m) => i.blend_mode = (m != "normal").then(|| m.clone()),
        InstanceProp::Visible(v) => i.is_visible = (!v).then_some(false),
        InstanceProp::TrackAsMenu(m) => i.track_as_menu = m.then_some(true),
        InstanceProp::Script(t) => i.set_script(Some(t)),
        InstanceProp::Locked(l) => i.locked = l.then_some(true),
    }
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::SymbolInstance(i)),
    })
}

/// Modify ▸ Symbol ▸ Duplicate Symbol: a copy of the instances' symbol named `new`, and the
/// instances at `paths` show it (others of the symbol stay).
pub fn duplicate_symbol(
    doc: &Document,
    paths: &[ElementPath],
    new: &str,
    now: u64,
) -> Result<Command, Error> {
    let Some(PageElement::SymbolInstance(first)) =
        paths.first().and_then(|p| crate::element(doc, p))
    else {
        return Err(Error::NoElement);
    };
    let name = first.library_item_name.clone().ok_or(Error::NoSymbol)?;
    let mut cmds = vec![crate::library::duplicate_as(doc, &name, new, now)?];
    for p in paths {
        if let Some(PageElement::SymbolInstance(i)) = crate::element(doc, p) {
            let mut j = i.clone();
            j.library_item_name = Some(new.trim().to_owned());
            cmds.push(Command::Replace {
                path: p.clone(),
                element: Box::new(PageElement::SymbolInstance(j)),
            });
        }
    }
    Ok(Command::Batch(cmds))
}

/// Swap Symbol: the instances at `paths` show symbol `name` instead. Everything else about them
/// (type, matrix, transformation point, colour, filters) stays, as in legacy 5.5.
/// When `name` is a library bitmap, Swap Bitmap: the bitmap instances at `paths` show it instead,
/// their matrices kept (menu and `swapElement` alike).
pub fn swap(doc: &Document, paths: &[ElementPath], name: &str) -> Result<Command, Error> {
    let kind = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.name.as_deref() == Some(name))
        .map(|m| m.kind.as_str());
    if matches!(kind, Some("DOMBitmapItem" | "DOMVideoItem")) {
        // Swap Bitmap, or the video instance menu's Swap Video.
        let cmds: Vec<Command> = paths
            .iter()
            .filter_map(|p| {
                let e = match crate::element(doc, p) {
                    Some(PageElement::BitmapInstance(b))
                        if kind == Some("DOMBitmapItem")
                            && b.library_item_name.as_deref() != Some(name) =>
                    {
                        let mut b = b.clone();
                        b.library_item_name = Some(name.to_owned());
                        PageElement::BitmapInstance(b)
                    }
                    Some(PageElement::Video(v))
                        if kind == Some("DOMVideoItem")
                            && v.library_item_name.as_deref() != Some(name) =>
                    {
                        let mut v = v.clone();
                        v.library_item_name = Some(name.to_owned());
                        PageElement::Video(v)
                    }
                    _ => return None,
                };
                Some(Command::Replace {
                    path: p.clone(),
                    element: Box::new(e),
                })
            })
            .collect();
        if cmds.is_empty() {
            return Err(Error::NoElement);
        }
        return Ok(Command::Batch(cmds));
    }
    if doc
        .timeline(&TimelineRef::Symbol(name.to_owned()))
        .is_none()
    {
        return Err(Error::NoSymbol);
    }
    let mut cmds = Vec::new();
    for p in paths {
        let Some(PageElement::SymbolInstance(i)) = crate::element(doc, p) else {
            continue;
        };
        if i.library_item_name.as_deref() == Some(name) {
            continue;
        }
        let mut j = i.clone();
        j.library_item_name = Some(name.to_owned());
        cmds.push(Command::Replace {
            path: p.clone(),
            element: Box::new(PageElement::SymbolInstance(j)),
        });
    }
    if cmds.is_empty() {
        return Err(Error::NoElement);
    }
    Ok(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_order() {
        let mut v = vec![
            "Gfx",
            "btn",
            "168x128_ad",
            "60_gr",
            "5-GR",
            "Clip",
            "_close",
            "a10",
            "a9",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            [
                "5-GR",
                "60_gr",
                "168x128_ad",
                "_close",
                "a9",
                "a10",
                "btn",
                "Clip",
                "Gfx"
            ]
        );
    }

    #[test]
    fn registration_names() {
        let r = |s| Registration::parse(s).map(|r| (r.col, r.row));
        assert_eq!(r("top left"), Some((0, 0)));
        assert_eq!(r("center"), Some((1, 1)));
        assert_eq!(r("bottom right"), Some((2, 2)));
        assert_eq!(r("top"), Some((1, 0)));
        assert_eq!(r("right"), Some((2, 1)));
        assert_eq!(r("middle"), None);
    }
}
