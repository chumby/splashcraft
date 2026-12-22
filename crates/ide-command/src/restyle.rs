//! A primitive's or drawing object's own fill and stroke: the Paint Bucket and Ink Bottle clicked
//! on one, the Properties panel's Fill and Stroke section with it selected, and JSFL
//! `setCustomFill` / `setCustomStroke` / `setStroke` on the selection.

use ide_geom::xfl::{Paint, Pen};
use ide_model::PageElement;
use ide_model::node::Wrapped;

use crate::{Command, Document, ElementPath, Error, element};

/// A change to one of an element's paints.
#[derive(Clone, Debug, PartialEq)]
pub enum Change<T> {
    /// Leave it as it is.
    Keep,
    /// Paint with this.
    Set(T),
    /// No fill (or no stroke).
    Clear,
}

impl<T> Change<T> {
    fn is_keep(&self) -> bool {
        matches!(self, Change::Keep)
    }
}

/// Whether `restyle` can change the element at `path` (a primitive or a drawing object).
pub fn can_restyle(doc: &Document, path: &ElementPath) -> bool {
    matches!(element(doc, path), Some(PageElement::Primitive(_)))
        || matches!(element(doc, path), Some(PageElement::Shape(s)) if s.is_drawing_object == Some(true))
}

/// Gives the primitive or drawing object at `path` the fill and stroke asked for. `None`
/// when nothing changes (or the element is of another kind). A drawing object's fills all
/// take the new fill and its strokes the new stroke; it can't lose them (`Clear` keeps them).
pub fn restyle(
    doc: &Document,
    path: &ElementPath,
    fill: &Change<Paint>,
    stroke: &Change<Pen>,
) -> Result<Option<Command>, Error> {
    restyle_locked(doc, path, fill, stroke, None)
}

/// [`restyle`], a gradient or bitmap fill given Lock Fill's matrix `lock` (frame pixels)
/// rather than fitted to the element (the Paint Bucket with Lock Fill on).
pub fn restyle_locked(
    doc: &Document,
    path: &ElementPath,
    fill: &Change<Paint>,
    stroke: &Change<Pen>,
    lock: Option<[f64; 6]>,
) -> Result<Option<Command>, Error> {
    // Lock Fill's matrix in the element's own coordinates.
    let local = |e: &PageElement| {
        lock.map(|m| {
            let em = crate::element_matrix(e).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            crate::compose(invert(em), m)
        })
    };
    if fill.is_keep() && stroke.is_keep() {
        return Ok(None);
    }
    let new = match element(doc, path) {
        Some(PageElement::Primitive(p)) => {
            let mut q = p.clone();
            match fill {
                Change::Keep => {}
                Change::Clear => q.fill = None,
                Change::Set(paint) => {
                    // An open oval has no fill (as drawing one with the tool).
                    let open_oval = q.kind == "DOMOvalObject" && q.close_path == Some(false);
                    if !open_oval {
                        let area: Vec<ide_geom::Seg> = ide_geom::primitive::outline(&q)
                            .contours
                            .into_iter()
                            .flatten()
                            .collect();
                        let at = local(&PageElement::Primitive(p.clone()));
                        q.fill = Some(Wrapped::new(
                            "fill",
                            ide_geom::xfl::fill_of_at(paint, &area, at),
                        ));
                    }
                }
            }
            match stroke {
                Change::Keep => {}
                Change::Clear => q.stroke = None,
                Change::Set(pen) => {
                    let along: Vec<ide_geom::Seg> = ide_geom::primitive::outline(&q)
                        .contours
                        .into_iter()
                        .flatten()
                        .collect();
                    let k = ide_geom::xfl::stroke_of_over(pen, Some(&along));
                    q.stroke = Some(Wrapped::new("stroke", k));
                }
            }
            if &q == p {
                return Ok(None);
            }
            PageElement::Primitive(q)
        }
        Some(PageElement::Shape(sh)) if sh.is_drawing_object == Some(true) => {
            let mut q = sh.clone();
            if let Change::Set(paint) = fill {
                let area: Vec<ide_geom::Seg> = ide_geom::xfl::from_shape(sh)
                    .edges
                    .iter()
                    .filter(|e| e.fill0 != 0 || e.fill1 != 0)
                    .map(|e| e.seg)
                    .collect();
                let f =
                    ide_geom::xfl::fill_of_at(paint, &area, local(&PageElement::Shape(sh.clone())));
                for st in q.fills.iter_mut().flat_map(|l| l.iter_mut()) {
                    st.fill = Some(f.clone());
                }
            }
            if let Change::Set(pen) = stroke {
                let along: Vec<ide_geom::Seg> = (ide_geom::xfl::from_shape(sh).edges.iter())
                    .filter(|e| e.stroke != 0)
                    .map(|e| e.seg)
                    .collect();
                let k = ide_geom::xfl::stroke_of_over(pen, Some(&along));
                for st in q.strokes.iter_mut().flat_map(|l| l.iter_mut()) {
                    st.stroke = Some(k.clone());
                }
            }
            if &q == sh {
                return Ok(None);
            }
            PageElement::Shape(q)
        }
        _ => return Ok(None),
    };
    Ok(Some(Command::Replace {
        path: path.clone(),
        element: Box::new(new),
    }))
}

/// The fill and stroke of the primitive or drawing object at `path` (its first fill and
/// stroke styles for a drawing object), for the Properties panel.
pub fn paints_of(doc: &Document, path: &ElementPath) -> Option<(Option<Paint>, Option<Pen>)> {
    let (fill, stroke) = match element(doc, path)? {
        PageElement::Primitive(p) => (
            p.fill.as_ref().and_then(|w| w.get()).cloned(),
            p.stroke.as_ref().and_then(|w| w.get()).cloned(),
        ),
        PageElement::Shape(s) if s.is_drawing_object == Some(true) => (
            s.fills
                .as_ref()
                .and_then(|l| l.iter().find_map(|f| f.fill.clone())),
            s.strokes
                .as_ref()
                .and_then(|l| l.iter().find_map(|f| f.stroke.clone())),
        ),
        _ => return None,
    };
    let fill = fill.and_then(|f| crate::paint_of(doc, &f));
    let stroke = stroke.and_then(|k| crate::pen_of(doc, &k));
    Some((fill, stroke))
}

/// [`paints_of`], and of a merge shape its first fill and stroke (`document.getCustomFill`
/// and `getCustomStroke`).
pub fn own_paints(doc: &Document, path: &ElementPath) -> Option<(Option<Paint>, Option<Pen>)> {
    if let Some(p) = paints_of(doc, path) {
        return Some(p);
    }
    let PageElement::Shape(s) = element(doc, path)? else {
        return None;
    };
    let fill = (s.fills.iter().flat_map(|l| l.iter())).find_map(|f| f.fill.clone());
    let stroke = (s.strokes.iter().flat_map(|l| l.iter())).find_map(|f| f.stroke.clone());
    Some((
        fill.and_then(|f| crate::paint_of(doc, &f)),
        stroke.and_then(|k| crate::pen_of(doc, &k)),
    ))
}

/// The gradient or bitmap fills of the shape, drawing object or primitive at `path`.
fn pattern_fills(e: &mut PageElement) -> Vec<&mut ide_model::style::Fill> {
    match e {
        PageElement::Primitive(p) => p
            .fill
            .as_mut()
            .and_then(Wrapped::get_mut)
            .into_iter()
            .collect(),
        PageElement::Shape(s) => s
            .fills
            .iter_mut()
            .flat_map(|l| l.iter_mut())
            .filter_map(|f| f.fill.as_mut())
            .collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|f| !matches!(f, ide_model::style::Fill::Solid(_)))
    .collect()
}

fn matrix_slot(
    f: &mut ide_model::style::Fill,
) -> Option<&mut Option<Wrapped<ide_model::geom::Matrix>>> {
    match f {
        ide_model::style::Fill::Gradient(g) => Some(&mut g.matrix),
        ide_model::style::Fill::Bitmap(b) => Some(&mut b.matrix),
        ide_model::style::Fill::Solid(_) => None,
    }
}

/// `fill.matrix` of the element at `path`: its first gradient or bitmap fill's matrix as
/// the file has it (a b c d, tx ty in pixels); `None` without one.
pub fn fill_matrix(doc: &Document, path: &ElementPath) -> Option<[f64; 6]> {
    let mut e = element(doc, path)?.clone();
    let mut fills = pattern_fills(&mut e);
    let slot = matrix_slot(fills.first_mut()?)?;
    let m = slot
        .as_ref()
        .and_then(Wrapped::get)
        .cloned()
        .unwrap_or_default();
    Some([
        m.a.unwrap_or(1.0),
        m.b.unwrap_or(0.0),
        m.c.unwrap_or(0.0),
        m.d.unwrap_or(1.0),
        m.tx.unwrap_or(0.0),
        m.ty.unwrap_or(0.0),
    ])
}

/// Sets the gradient and bitmap fills' matrix of the element at `path` (`fill.matrix` with
/// `document.setCustomFill`); `None` when it has none.
pub fn set_fill_matrix(
    doc: &Document,
    path: &ElementPath,
    m: [f64; 6],
) -> Result<Option<Command>, Error> {
    let mut e = element(doc, path).ok_or(Error::NoElement)?.clone();
    let mut any = false;
    for f in pattern_fills(&mut e) {
        if let Some(slot) = matrix_slot(f) {
            let nz = |v: f64, d: f64| ((v - d).abs() > 1e-12).then_some(v);
            *slot = Some(Wrapped::new(
                "matrix",
                ide_model::geom::Matrix {
                    a: nz(m[0], 1.0),
                    b: nz(m[1], 0.0),
                    c: nz(m[2], 0.0),
                    d: nz(m[3], 1.0),
                    tx: nz(m[4], 0.0),
                    ty: nz(m[5], 0.0),
                    ..Default::default()
                },
            ));
            any = true;
        }
    }
    Ok(any.then(|| Command::Replace {
        path: path.clone(),
        element: Box::new(e),
    }))
}

fn invert(m: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, tx, ty] = m;
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    }
    [
        d / det,
        -b / det,
        -c / det,
        a / det,
        (c * ty - d * tx) / det,
        (b * tx - a * ty) / det,
    ]
}

/// The matrix a gradient or bitmap fill would get over the primitive or drawing object at
/// `path`, in frame pixels: what Lock Fill remembers after an unlocked Paint Bucket click.
pub fn fitted_matrix(doc: &Document, path: &ElementPath, paint: &Paint) -> Option<[f64; 6]> {
    match element(doc, path)? {
        PageElement::Primitive(p) => {
            let area: Vec<ide_geom::Seg> = ide_geom::primitive::outline(p)
                .contours
                .into_iter()
                .flatten()
                .collect();
            let m = ide_geom::xfl::fill_matrix(paint, &area)?;
            let em = crate::element_matrix(&PageElement::Primitive(p.clone()))
                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            Some(crate::compose(em, m))
        }
        _ => None,
    }
}

/// The stroke and fill of what is selected of `frame`'s merge shape (`part`): its first
/// selected stroke's and the fill on its first selected side, as the Properties panel shows
/// them for a raw shape selection.
pub fn part_paints(
    doc: &Document,
    frame: &crate::FramePath,
    part: &ide_geom::select::Part,
) -> (Option<Paint>, Option<Pen>) {
    let Ok((_, _, shape, map)) = crate::merge_state(doc, frame) else {
        return (None, None);
    };
    let stroke = part
        .strokes
        .iter()
        .filter_map(|&e| map.edges.get(e))
        .map(|e| e.stroke)
        .find(|&k| k != 0)
        .and_then(|k| {
            shape
                .strokes
                .as_ref()?
                .iter()
                .find(|s| s.index == Some(k))?
                .stroke
                .as_ref()
                .and_then(|st| crate::pen_of(doc, st))
        });
    let fill = part
        .sides
        .iter()
        .filter_map(|h| {
            let e = map.edges.get(h.edge)?;
            Some(if h.fwd { e.fill1 } else { e.fill0 })
        })
        .find(|&f| f != 0)
        .and_then(|f| {
            shape
                .fills
                .as_ref()?
                .iter()
                .find(|s| s.index == Some(f))?
                .fill
                .as_ref()
                .and_then(|fl| crate::paint_of(doc, fl))
        });
    (fill, stroke)
}

/// The Properties panel's Fill and Stroke on a raw shape selection: the selected strokes
/// (`part.strokes`) take `stroke` (`Clear` removes them), the selected fills (the faces on
/// `part.sides`) take `fill` (`Clear` removes them too). `None` when nothing changes.
pub fn restyle_part(
    doc: &Document,
    frame: &crate::FramePath,
    part: &ide_geom::select::Part,
    fill: &Change<Paint>,
    stroke: &Change<Pen>,
) -> Result<Option<Command>, Error> {
    restyle_part_each(doc, frame, part, fill, &|_| stroke.clone())
}

/// [`restyle_part`] with `stroke` asked for each stroke style selected, so that a colour can
/// change while the weights stay.
pub fn restyle_part_each(
    doc: &Document,
    frame: &crate::FramePath,
    part: &ide_geom::select::Part,
    fill: &Change<Paint>,
    stroke: &dyn Fn(Option<Pen>) -> Change<Pen>,
) -> Result<Option<Command>, Error> {
    crate::edit_merge(doc, frame, |m, shape| {
        // A lassoed area: cut out along its outline, restyled, put back.
        if part.region.is_some() {
            let piece = ide_geom::select::piece(m, part);
            let new = restyled(doc, &piece, shape, &all_of(&piece), fill, stroke)?;
            let rest = ide_geom::select::delete(m, part);
            return Some(ide_geom::ops::draw(&rest, &new));
        }
        restyled(doc, m, shape, part, fill, stroke)
    })
}

/// [`restyle_part_each`] on all of the floating shape at `path` ([`crate::float_part`]).
pub fn restyle_floating(
    doc: &Document,
    path: &ElementPath,
    fill: &Change<Paint>,
    stroke: &dyn Fn(Option<Pen>) -> Change<Pen>,
) -> Result<Option<Command>, Error> {
    let Some(PageElement::Shape(s)) = element(doc, path) else {
        return Ok(None);
    };
    let mut s = s.clone();
    let map = ide_geom::xfl::from_shape(&s);
    let Some(new) = restyled(doc, &map, &mut s, &all_of(&map), fill, stroke) else {
        return Ok(None);
    };
    ide_geom::xfl::store(&mut s, &new);
    Ok(Some(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Shape(s)),
    }))
}

/// The areas of a map: the one each side is on, and what bounds each.
#[derive(Default)]
struct Areas {
    of: std::collections::HashMap<ide_geom::map::Half, usize>,
    segs: std::collections::HashMap<usize, Vec<ide_geom::Seg>>,
}

fn areas_of(m: &ide_geom::Map) -> Areas {
    let faces = m.faces();
    let mut out = Areas::default();
    for (c, face) in faces.cycles.iter().zip(m.face_of(&faces)) {
        let Some(f) = face else { continue };
        for h in &c.halves {
            out.of.insert(*h, f);
            out.segs.entry(f).or_default().push(m.edges[h.edge].seg);
        }
    }
    out
}

fn restyled(
    doc: &Document,
    m: &ide_geom::Map,
    shape: &mut ide_model::Shape,
    part: &ide_geom::select::Part,
    fill: &Change<Paint>,
    stroke: &dyn Fn(Option<Pen>) -> Change<Pen>,
) -> Option<ide_geom::Map> {
    let mut out = m.clone();
    // A gradient or bitmap stroke fitted to the selected strokes, as the drawing tools fit one.
    let along: Vec<ide_geom::Seg> = part
        .strokes
        .iter()
        .filter_map(|&e| m.edges.get(e).map(|e| e.seg))
        .collect();
    let mut styles: Vec<_> = part
        .strokes
        .iter()
        .filter_map(|&e| m.edges.get(e).map(|e| e.stroke))
        .filter(|&k| k != 0)
        .collect();
    styles.sort_unstable();
    styles.dedup();
    for old in styles {
        let own = shape
            .strokes
            .iter()
            .flat_map(|l| l.iter())
            .find(|s| s.index == Some(old))
            .and_then(|s| crate::pen_of(doc, s.stroke.as_ref()?));
        let k = match stroke(own) {
            Change::Set(p) => ide_geom::xfl::stroke_style_over(shape, &p, Some(&along)),
            Change::Clear => 0,
            Change::Keep => continue,
        };
        for &e in &part.strokes {
            if m.edges.get(e).is_some_and(|e| e.stroke == old) {
                out.edges[e].stroke = k;
            }
        }
    }
    if let Change::Set(p) = fill {
        // A gradient or bitmap is fitted to each filled area by itself.
        let areas = p.pattern.is_some().then(|| areas_of(m));
        let mut styles = std::collections::HashMap::new();
        for h in &part.sides {
            let area = areas.as_ref().and_then(|a| a.of.get(h).copied());
            let f = *styles.entry(area).or_insert_with(|| {
                let segs = areas.as_ref().zip(area).map(|(a, i)| a.segs[&i].as_slice());
                ide_geom::xfl::fill_style_for(shape, p, segs.unwrap_or(&[]))
            });
            if let Some(e) = out.edges.get_mut(h.edge) {
                // A side has the selected fill on its right.
                if h.fwd {
                    e.fill1 = f;
                } else {
                    e.fill0 = f;
                }
            }
        }
    }
    if matches!(fill, Change::Clear) && !part.sides.is_empty() {
        let fills = ide_geom::select::Part {
            sides: part.sides.clone(),
            ..Default::default()
        };
        out = ide_geom::select::delete(&out, &fills);
    }
    (out != *m).then_some(out)
}

/// The selected part `p` of map `old` in `new`, the same shape restyled: the same edges, by
/// the numbers they have now, without what has no fill or stroke left.
pub fn remap_part(
    old: &ide_geom::Map,
    new: &ide_geom::Map,
    p: &ide_geom::select::Part,
) -> ide_geom::select::Part {
    let find = |e: usize| -> Option<(usize, bool)> {
        let seg = old.edges.get(e)?.seg;
        new.edges.iter().enumerate().find_map(|(i, n)| {
            if n.seg == seg {
                Some((i, true))
            } else if n.seg == seg.reversed() {
                Some((i, false))
            } else {
                None
            }
        })
    };
    let mut part = ide_geom::select::Part {
        strokes: p
            .strokes
            .iter()
            .filter_map(|&e| find(e).map(|(i, _)| i))
            .collect(),
        sides: p
            .sides
            .iter()
            .filter_map(|h| {
                find(h.edge).map(|(i, same)| ide_geom::map::Half {
                    edge: i,
                    fwd: h.fwd == same,
                })
            })
            .collect(),
        region: p.region.clone(),
    };
    part.sides.retain(|h| new.right_fill(*h) != 0);
    part.strokes.retain(|&e| new.edges[e].stroke != 0);
    part
}

/// All of `frame`'s merge shape as a selected part: every stroke and every filled side (JSFL
/// `setCustomFill` / `setCustomStroke` with the raw shape selected restyle all of it).
pub fn whole_part(doc: &Document, frame: &crate::FramePath) -> Option<ide_geom::select::Part> {
    Some(all_of(&crate::merge_map(doc, frame)?))
}

fn all_of(map: &ide_geom::Map) -> ide_geom::select::Part {
    let mut part = ide_geom::select::Part {
        strokes: Vec::new(),
        sides: Vec::new(),
        region: None,
    };
    for (i, e) in map.edges.iter().enumerate() {
        if e.stroke != 0 {
            part.strokes.push(i);
        }
        if e.fill1 != 0 {
            part.sides.push(ide_geom::map::Half { edge: i, fwd: true });
        }
        if e.fill0 != 0 {
            part.sides.push(ide_geom::map::Half {
                edge: i,
                fwd: false,
            });
        }
    }
    part
}
