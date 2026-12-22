//! Modify ▸ Align (the Align panel): align, distribute, match size and space the selected elements,
//! relative to each other or to the stage, as legacy 5.5 does it.
//!
//! What legacy 5.5 does:
//! - Each element is measured by its bounds without stroke widths (as Convert to Symbol
//!   measures; curves at their extremes, a turned element by its turned outline).
//! - Align moves each element so that its edge or centre meets the selection's (or the
//!   stage's).
//! - Distribute sorts the elements by the chosen edge or centre. The first and last stay,
//!   and those between are spaced evenly. To the stage, the first goes flush with the
//!   stage's start and the last flush with its end.
//! - Space puts equal gaps between the elements, in order of their left (top) edges,
//!   within the selection's span or the stage.
//! - Match Size scales each element about its own centre to the largest width or height
//!   in the selection (or the stage's).
//! - Elements move and scale by their matrices: drawing objects, primitives, instances
//!   and groups (members too). A frame's raw shape has its edges moved (legacy 5.5 floats it
//!   with a matrix until it is deselected, which draws the same). A moved movie clip
//!   instance gets `centerPoint3DX/Y`: its transformation point on the stage.

use crate::{Command, ElementPath, Error};
use ide_model::{Document, PageElement};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    HCenter,
    Right,
    Top,
    VCenter,
    Bottom,
}

impl Edge {
    /// JSFL's names: `"left"`, `"horizontal center"`, `"right"`, `"top"`,
    /// `"vertical center"`, `"bottom"` (with or without `" edge"`, as `distribute` takes).
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().trim_end_matches(" edge") {
            "left" => Edge::Left,
            "horizontal center" | "horizontal centre" => Edge::HCenter,
            "right" => Edge::Right,
            "top" => Edge::Top,
            "vertical center" | "vertical centre" => Edge::VCenter,
            "bottom" => Edge::Bottom,
            _ => return None,
        })
    }
    fn vertical(self) -> bool {
        matches!(self, Edge::Top | Edge::VCenter | Edge::Bottom)
    }
    /// 0 (start), 0.5 (centre) or 1 (end) along its axis.
    fn at(self) -> f64 {
        match self {
            Edge::Left | Edge::Top => 0.0,
            Edge::HCenter | Edge::VCenter => 0.5,
            Edge::Right | Edge::Bottom => 1.0,
        }
    }
}

/// What to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Align(Edge),
    Distribute(Edge),
    /// Width, height.
    Match(bool, bool),
    /// Equal gaps: vertically if true.
    Space(bool),
}

/// Bounds in twips: x0, y0, x1, y1.
type Box4 = [f64; 4];

/// The scale factor that makes the element at `path` `want` pixels wide (`width`) or high, as
/// legacy 5.5's Properties W and H and JSFL `element.width` / `height` work it out: over its
/// bounds, a primitive's with its stroke weight added (200 over 104 for a 100-wide one with a 4 px
/// stroke, 192.3 wide after), in 16.16 fixed point.
pub fn resize_factor(doc: &Document, path: &ElementPath, width: bool, want: f64) -> Option<f64> {
    resize_factor_of(doc, crate::element(doc, path)?, width, want)
}

/// [`resize_factor`] of element `e`.
pub fn resize_factor_of(doc: &Document, e: &PageElement, width: bool, want: f64) -> Option<f64> {
    let b = bounds_of(doc, e)?;
    let mut have = if width { b[2] - b[0] } else { b[3] - b[1] } / 20.0;
    if let PageElement::Primitive(p) = e
        && let Some(k) = p.stroke.as_ref().and_then(|w| w.get())
    {
        have += k.weight.unwrap_or(1.0);
    }
    if have <= 0.0 || want <= 0.0 {
        return None;
    }
    // Truncated, not rounded (200 / 104 → 126030 / 65536; 35 / 74 → 30996 / 65536).
    Some((want / have * 65536.0).floor() / 65536.0)
}

/// An element's bounds as the Align panel measures them: whole twips, `[x0, y0, x1, y1]`,
/// without stroke widths.
pub fn bounds(doc: &Document, path: &ElementPath) -> Option<[f64; 4]> {
    bounds_of(doc, crate::element(doc, path)?)
}

/// [`bounds`] of element `e`.
pub fn bounds_of(doc: &Document, e: &PageElement) -> Option<[f64; 4]> {
    let b = crate::symbol::element_bounds(doc, e, ide_render_identity(), 0)?;
    // In whole twips (a turned primitive's 2039.23 twips measure 2039, as legacy 5.5 matches it).
    let t = |v: f64| (v * 20.0).round();
    Some([t(b.0), t(b.1), t(b.2), t(b.3)])
}

/// Each element's bounds (twips).
fn boxes(doc: &Document, paths: &[ElementPath]) -> Result<Vec<Box4>, Error> {
    paths
        .iter()
        .map(|p| bounds(doc, p).ok_or(Error::Unsupported))
        .collect()
}

fn ide_render_identity() -> [f64; 6] {
    [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
}

/// Along one axis: (start, size).
fn span(b: &Box4, vertical: bool) -> (f64, f64) {
    if vertical {
        (b[1], b[3] - b[1])
    } else {
        (b[0], b[2] - b[0])
    }
}

/// The moves (twips) or scales for `op`: per element, `by` (`a b c d tx ty`, pixels).
fn plan(boxes: &[Box4], op: Op, stage: Option<(f64, f64)>) -> Vec<[f64; 6]> {
    let n = boxes.len();
    let ident = ide_render_identity();
    let stage = stage.map(|(w, h)| (w * 20.0, h * 20.0));
    let union = boxes
        .iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |u, b| {
            [
                u[0].min(b[0]),
                u[1].min(b[1]),
                u[2].max(b[2]),
                u[3].max(b[3]),
            ]
        });
    // The reference along an axis: the stage, else the selection's union.
    let frame = |vertical: bool| match stage {
        Some((w, h)) => (0.0, if vertical { h } else { w }),
        None => span(&union, vertical),
    };
    let shift = |vertical: bool, d: f64| {
        let mut m = ident;
        // Moves land on whole twips: Align rounds down, Distribute up (alfr_hc: -505.5
        // → -506; distfr_vc: 645.25 → 646); Space to nearest.
        let d = match op {
            Op::Align(_) => d.floor(),
            Op::Distribute(_) => d.ceil(),
            _ => d.round(),
        } / 20.0;
        if vertical {
            m[5] = d;
        } else {
            m[4] = d;
        }
        m
    };
    match op {
        Op::Align(edge) => {
            let v = edge.vertical();
            let (s0, len) = frame(v);
            let target = s0 + edge.at() * len;
            boxes
                .iter()
                .map(|b| {
                    let (a, l) = span(b, v);
                    shift(v, target - (a + edge.at() * l))
                })
                .collect()
        }
        Op::Distribute(edge) => {
            let v = edge.vertical();
            let k = edge.at();
            let refs: Vec<f64> = boxes
                .iter()
                .map(|b| {
                    let (a, l) = span(b, v);
                    a + k * l
                })
                .collect();
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&i, &j| refs[i].total_cmp(&refs[j]));
            let (lo, hi) = match stage {
                Some(_) => {
                    let (s0, len) = frame(v);
                    let first = span(&boxes[order[0]], v).1;
                    let last = span(&boxes[order[n - 1]], v).1;
                    (s0 + k * first, s0 + len - (1.0 - k) * last)
                }
                None => (refs[order[0]], refs[order[n - 1]]),
            };
            let mut out = vec![ident; n];
            if n < 2 {
                if stage.is_some() && n == 1 {
                    out[0] = shift(v, lo - refs[0]);
                }
                return out;
            }
            for (rank, &i) in order.iter().enumerate() {
                let target = lo + (hi - lo) * rank as f64 / (n - 1) as f64;
                out[i] = shift(v, target - refs[i]);
            }
            out
        }
        Op::Space(v) => {
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&i, &j| span(&boxes[i], v).0.total_cmp(&span(&boxes[j], v).0));
            let (s0, len) = frame(v);
            let total: f64 = boxes.iter().map(|b| span(b, v).1).sum();
            let mut out = vec![ident; n];
            if n < 2 && stage.is_none() {
                return out;
            }
            let gap = (len - total) / (n.max(2) - 1) as f64;
            let mut at = s0;
            for &i in &order {
                let (a, l) = span(&boxes[i], v);
                out[i] = shift(v, at - a);
                at += l + gap;
            }
            out
        }
        Op::Match(w, h) => {
            let (tw, th) = match stage {
                Some(s) => s,
                None => boxes.iter().fold((0.0f64, 0.0f64), |m, b| {
                    (m.0.max(b[2] - b[0]), m.1.max(b[3] - b[1]))
                }),
            };
            boxes
                .iter()
                .map(|b| {
                    let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
                    // 16.16 fixed point, to nearest (100/60 → 1.66667175).
                    let fixed = |v: f64| (v * 65536.0).round() / 65536.0;
                    let sx = if w && bw > 0.0 { fixed(tw / bw) } else { 1.0 };
                    let sy = if h && bh > 0.0 { fixed(th / bh) } else { 1.0 };
                    // About the element's centre.
                    let (cx, cy) = ((b[0] + b[2]) / 40.0, (b[1] + b[3]) / 40.0);
                    [sx, 0.0, 0.0, sy, cx - sx * cx, cy - sy * cy]
                })
                .collect()
        }
    }
}

/// A movie clip instance's `centerPoint3DX/Y`: its transformation point on its parent (legacy 5.5
/// writes it once the instance has been moved: aligned, or distributed to a layer). Other elements
/// are left alone.
pub(crate) fn set_center_3d(e: &mut PageElement) {
    let PageElement::SymbolInstance(i) = e else {
        return;
    };
    // A 3D clip's is its own.
    if i.symbol_type.is_some() || i.matrix_3d.is_some() {
        return;
    }
    let m = i
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or(ide_render_identity(), ide_model::geom::Matrix::values);
    let t = i
        .transformation_point
        .as_ref()
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |q| (q.x.unwrap_or(0.0), q.y.unwrap_or(0.0)));
    let tw = |v: f64| (v * 20.0).round() / 20.0;
    i.center_point_3d_x = Some(tw(m[0] * t.0 + m[2] * t.1 + m[4]));
    i.center_point_3d_y = Some(tw(m[1] * t.0 + m[3] * t.1 + m[5]));
}

/// The Align panel's `op` on the elements at `paths` (one timeline), relative to the
/// stage (`to_stage`) or to each other, as one step. `None` when nothing moves.
pub fn apply(
    doc: &Document,
    paths: &[ElementPath],
    op: Op,
    to_stage: bool,
) -> Result<Option<Command>, Error> {
    Ok(apply_mixed(doc, paths, &mut [], op, to_stage)?.and_then(|(c, _)| c))
}

/// [`apply`] with raw shapes selected too: each piece of `lifted` that hangs together is an element
/// of its own. Moves the pieces; returns the elements' command and whether a piece moved, `None`
/// when nothing does.
pub fn apply_mixed(
    doc: &Document,
    paths: &[ElementPath],
    lifted: &mut [crate::lifted::Lifted],
    op: Op,
    to_stage: bool,
) -> Result<Option<(Option<Command>, bool)>, Error> {
    if paths.is_empty() && lifted.is_empty() {
        return Err(Error::NoElement);
    }
    let mut b = boxes(doc, paths)?;
    for l in lifted.iter_mut() {
        l.split();
        for p in &l.pieces {
            let r = ide_geom::select::bounds(p).ok_or(Error::Unsupported)?;
            b.push([r.0, r.1, r.2, r.3].map(|v| (v * 20.0).round()));
        }
    }
    let stage = to_stage.then(|| (doc.dom.width(), doc.dom.height()));
    let moves = plan(&b, op, stage);
    let pieces = lifted.iter_mut().flat_map(|l| l.pieces.iter_mut());
    let mut moved = false;
    for (p, by) in pieces.zip(&moves[paths.len()..]) {
        if *by != ide_render_identity() {
            let [a, b, c, d, tx, ty] = *by;
            *p = ide_geom::ops::transform(p, [a, b, c, d, tx * 20.0, ty * 20.0]);
            moved = true;
        }
    }
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    for (p, by) in paths.iter().zip(moves) {
        if by == ide_render_identity() {
            continue;
        }
        let c = Command::Transform {
            path: p.clone(),
            by,
        };
        crate::apply(&mut work, &c)?;
        cmds.push(c);
        // A movie clip's 3D centre follows it (legacy 5.5 writes it once moved).
        if let Some(PageElement::SymbolInstance(i)) = crate::element(&work, p)
            && i.symbol_type.is_none()
        {
            let mut j = PageElement::SymbolInstance(i.clone());
            set_center_3d(&mut j);
            let c = Command::Replace {
                path: p.clone(),
                element: Box::new(j),
            };
            crate::apply(&mut work, &c)?;
            cmds.push(c);
        }
    }
    let elements = (!cmds.is_empty()).then_some(Command::Batch(cmds));
    Ok((moved || elements.is_some()).then_some((elements, moved)))
}
