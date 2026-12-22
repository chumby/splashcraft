//! Shapes as legacy 5.5 publishes them: identical shapes (up to a translation) share one character,
//! and shapes next to each other in depth are written as one.

use ide_render::rec as fl;
use ide_render::rec::Twips;

/// Where a shape's geometry starts: its edge bounds' top-left corner.
pub fn origin(d: &fl::DefineShape) -> (i32, i32) {
    let r = d.edge_bounds.as_ref().unwrap_or(&d.shape_bounds);
    (r.x_min.0, r.y_min.0)
}

fn shift_rect(r: &mut ide_render::rec::Rect, dx: i32, dy: i32) {
    r.x_min = Twips(r.x_min.0 + dx);
    r.x_max = Twips(r.x_max.0 + dx);
    r.y_min = Twips(r.y_min.0 + dy);
    r.y_max = Twips(r.y_max.0 + dy);
}

fn shift_fill(f: &mut fl::FillStyle, dx: i32, dy: i32) {
    let m = match f {
        fl::FillStyle::Solid(_) => return,
        fl::FillStyle::LinearGradient(g)
        | fl::FillStyle::RadialGradient(g)
        | fl::FillStyle::FocalGradient { gradient: g, .. } => &mut g.matrix,
        fl::FillStyle::Bitmap { matrix, .. } => matrix,
    };
    m.tx = Twips(m.tx.0 + dx);
    m.ty = Twips(m.ty.0 + dy);
}

fn shift_styles(s: &mut fl::ShapeStyles, dx: i32, dy: i32) {
    for f in &mut s.fill_styles {
        shift_fill(f, dx, dy);
    }
    for l in &mut s.line_styles {
        shift_fill(&mut l.fill, dx, dy);
    }
}

/// `d` moved by (`dx`, `dy`) twips.
pub fn shifted(d: &fl::DefineShape, dx: i32, dy: i32) -> fl::DefineShape {
    let mut d = d.clone();
    shift_rect(&mut d.shape_bounds, dx, dy);
    if let Some(r) = &mut d.edge_bounds {
        shift_rect(r, dx, dy);
    }
    shift_styles(&mut d.styles, dx, dy);
    for r in &mut d.records {
        if let fl::ShapeRecord::StyleChange(c) = r {
            if let Some((x, y)) = &mut c.move_to {
                *x = Twips(x.0 + dx);
                *y = Twips(y.0 + dy);
            }
            if let Some(s) = &mut c.new_styles {
                shift_styles(s, dx, dy);
            }
        }
    }
    d
}

fn union(a: &mut ide_render::rec::Rect, b: &ide_render::rec::Rect) {
    a.x_min = Twips(a.x_min.0.min(b.x_min.0));
    a.x_max = Twips(a.x_max.0.max(b.x_max.0));
    a.y_min = Twips(a.y_min.0.min(b.y_min.0));
    a.y_max = Twips(a.y_max.0.max(b.y_max.0));
}

/// Marks a fill's bitmap number as a bitmap instance's own (not a drawn shape's fill).
pub const INSTANCE: u16 = 0x8000;

fn each_styles(d: &mut fl::DefineShape, mut f: impl FnMut(&mut fl::ShapeStyles)) {
    f(&mut d.styles);
    for r in &mut d.records {
        if let fl::ShapeRecord::StyleChange(c) = r
            && let Some(s) = &mut c.new_styles
        {
            f(s);
        }
    }
}

/// `d`'s bitmap numbers `i` as `to[i]`.
pub fn renumber_bitmaps(d: &mut fl::DefineShape, to: &[u16]) {
    each_styles(d, |s| {
        let lines = s.line_styles.iter_mut().map(|l| &mut l.fill);
        for f in s.fill_styles.iter_mut().chain(lines) {
            if let fl::FillStyle::Bitmap { id, .. } = f
                && let Some(n) = to.get(usize::from(*id & !INSTANCE))
            {
                *id = n | (*id & INSTANCE);
            }
        }
    });
}

/// A placed bitmap's box as legacy 5.5 draws it: clockwise from its rightmost, then lowest corner;
/// mirrored, the corners turn the other way, from the bitmap's own top left (upside down, its
/// bottom left) with the fill on the other side. `d` is `bitmap_shape` through matrix `m`. (legacy
/// 5.5 starts a few rotated ones elsewhere.)
pub fn bitmap_path(d: &mut fl::DefineShape, m: [i32; 6]) {
    let Some((segs, _)) = one_path(d) else {
        return;
    };
    if segs.len() != 4 {
        return;
    }
    let mirrored = i64::from(m[0]) * i64::from(m[3]) - i64::from(m[1]) * i64::from(m[2]) < 0;
    let start = if mirrored {
        if m[0] < 0 { 0 } else { 3 }
    } else {
        (0..4).max_by_key(|&k| segs[k].0).unwrap_or(0)
    };
    let mut segs = segs;
    segs.rotate_left(start);
    set_path(d, &segs, if mirrored { (1, 0, 0) } else { (0, 1, 0) });
}

/// `d` as it is written: a bitmap instance's fill, unless it is at 0, 0 as it is, comes after a
/// placeholder, bitmap 65535. Left out of `d` until then: the two forms share one character.
pub fn with_placeholders(d: &fl::DefineShape) -> fl::DefineShape {
    fn add(s: &mut fl::ShapeStyles) -> bool {
        let [
            fl::FillStyle::Bitmap {
                id,
                matrix,
                repeating,
                smoothed,
            },
        ] = s.fill_styles[..]
        else {
            return false;
        };
        let plain = ide_render::rec::Matrix {
            a: 20 << 16,
            d: 20 << 16,
            ..ide_render::rec::Matrix::IDENTITY
        };
        if id & INSTANCE == 0 || matrix == plain {
            return false;
        }
        s.fill_styles.insert(
            0,
            fl::FillStyle::Bitmap {
                id: u16::MAX,
                matrix: plain,
                repeating,
                smoothed,
            },
        );
        true
    }
    let mut d = d.clone();
    let mut on = add(&mut d.styles);
    for r in &mut d.records {
        let fl::ShapeRecord::StyleChange(c) = r else {
            continue;
        };
        if let Some(s) = &mut c.new_styles {
            on = add(s);
        }
        if on {
            for f in [&mut c.fill_style0, &mut c.fill_style1] {
                if *f == Some(1) {
                    *f = Some(2);
                }
            }
        }
    }
    d
}

/// Shapes in one space as one, bottom first: each later part starts with its own styles.
pub fn merged(parts: &[fl::DefineShape]) -> Option<fl::DefineShape> {
    let (first, rest) = parts.split_first()?;
    let mut out = first.clone();
    for p in rest {
        union(&mut out.shape_bounds, &p.shape_bounds);
        match (&mut out.edge_bounds, &p.edge_bounds) {
            (Some(a), Some(b)) => union(a, b),
            (a @ None, Some(b)) => *a = Some(*b),
            _ => {}
        }
        out.version = out.version.max(p.version).max(2);
        out.flags.uses_fill_winding_rule |= p.flags.uses_fill_winding_rule;
        out.flags.uses_non_scaling_strokes |= p.flags.uses_non_scaling_strokes;
        out.flags.uses_scaling_strokes |= p.flags.uses_scaling_strokes;
        // Legacy 5.5 starts each part with a record of its own: a move to 0,0, no styles, and the
        // part's styles (case `frac`).
        out.records
            .push(fl::ShapeRecord::StyleChange(Box::new(fl::StyleChange {
                move_to: Some((Twips(0), Twips(0))),
                fill_style0: Some(0),
                fill_style1: Some(0),
                line_style: Some(0),
                new_styles: Some(p.styles.clone()),
            })));
        out.records.extend(p.records.iter().cloned());
    }
    Some(out)
}

/// `d`'s records with each style field written only when it changes, as legacy 5.5 writes them (a
/// record with new styles keeps its fields).
/// A first move to 0,0 is left out too (the pen starts there).
pub fn minimal_styles(d: &mut fl::DefineShape) {
    if let Some(fl::ShapeRecord::StyleChange(c)) = d.records.first_mut()
        && c.move_to == Some((Twips(0), Twips(0)))
        && c.new_styles.is_none()
    {
        c.move_to = None;
    }
    let (mut f0, mut f1, mut l) = (0, 0, 0);
    for r in &mut d.records {
        let fl::ShapeRecord::StyleChange(c) = r else {
            continue;
        };
        if c.new_styles.is_some() {
            (f0, f1, l) = (0, 0, 0);
        } else {
            for (field, cur) in [
                (&mut c.fill_style0, &mut f0),
                (&mut c.fill_style1, &mut f1),
                (&mut c.line_style, &mut l),
            ] {
                if *field == Some(*cur) {
                    *field = None;
                }
            }
        }
        f0 = c.fill_style0.unwrap_or(f0);
        f1 = c.fill_style1.unwrap_or(f1);
        l = c.line_style.unwrap_or(l);
    }
}

/// What makes two shapes the same for legacy 5.5 (its shapes are shared when this is equal): the
/// styles and the set of edges with their sides' fills and stroke, whatever their order, direction
/// and where paths start. Moved to the origin first.
pub fn same_key(d: &fl::DefineShape) -> String {
    let (ox, oy) = origin(d);
    let d = shifted(d, -ox, -oy);
    let mut styles = vec![format!("{:?}", d.styles)];
    let mut edges = Vec::new();
    let (mut x, mut y) = (0, 0);
    let (mut f0, mut f1, mut l) = (0, 0, 0);
    let mut part = 0;
    for r in &d.records {
        match r {
            fl::ShapeRecord::StyleChange(c) => {
                if let Some(s) = &c.new_styles {
                    part += 1;
                    styles.push(format!("{s:?}"));
                    (f0, f1, l) = (0, 0, 0);
                }
                if let Some((mx, my)) = c.move_to {
                    (x, y) = (mx.0, my.0);
                }
                f0 = c.fill_style0.unwrap_or(f0);
                f1 = c.fill_style1.unwrap_or(f1);
                l = c.line_style.unwrap_or(l);
            }
            fl::ShapeRecord::StraightEdge { dx, dy } => {
                let (ex, ey) = (x + dx.0, y + dy.0);
                edges.push(edge(part, (x, y), None, (ex, ey), (f0, f1, l)));
                (x, y) = (ex, ey);
            }
            fl::ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let c = (x + control_dx.0, y + control_dy.0);
                let (ex, ey) = (c.0 + anchor_dx.0, c.1 + anchor_dy.0);
                edges.push(edge(part, (x, y), Some(c), (ex, ey), (f0, f1, l)));
                (x, y) = (ex, ey);
            }
        }
    }
    edges.sort_unstable();
    format!("{styles:?}{edges:?}")
}

type Edge = (
    u32,
    (i32, i32),
    Option<(i32, i32)>,
    (i32, i32),
    (u32, u32, u32),
);

/// An edge one way round: from its smaller end, the fills swapped when it is turned.
fn edge(
    part: u32,
    a: (i32, i32),
    c: Option<(i32, i32)>,
    b: (i32, i32),
    (f0, f1, l): (u32, u32, u32),
) -> Edge {
    if b < a {
        (part, b, c, a, (f1, f0, l))
    } else {
        (part, a, c, b, (f0, f1, l))
    }
}

/// Prepares a shape as legacy 5.5 writes it: curves whose control and anchor offsets are all within
/// 4 twips become lines (probe: shape publish batch, `c_thin`; legacy 5.5 keeps curves with offsets
/// of 17 and more), and the bounds are the curves' true extremes (not their control points), the
/// strokes' widths around them kept.
pub fn as_legacy(d: &mut fl::DefineShape) {
    for r in &mut d.records {
        if let fl::ShapeRecord::CurvedEdge {
            control_dx,
            control_dy,
            anchor_dx,
            anchor_dy,
        } = *r
            && [control_dx, control_dy, anchor_dx, anchor_dy]
                .iter()
                .all(|v| v.0.abs() <= 4)
        {
            *r = fl::ShapeRecord::StraightEdge {
                dx: Twips(control_dx.0 + anchor_dx.0),
                dy: Twips(control_dy.0 + anchor_dy.0),
            };
        }
    }
    let Some(exact) = bounds(&d.records) else {
        return;
    };
    let old = *d.edge_bounds.as_ref().unwrap_or(&d.shape_bounds);
    let pad = (
        old.x_min.0 - d.shape_bounds.x_min.0,
        d.shape_bounds.x_max.0 - old.x_max.0,
        old.y_min.0 - d.shape_bounds.y_min.0,
        d.shape_bounds.y_max.0 - old.y_max.0,
    );
    d.shape_bounds = ide_render::rec::Rect {
        x_min: Twips(exact.x_min.0 - pad.0),
        x_max: Twips(exact.x_max.0 + pad.1),
        y_min: Twips(exact.y_min.0 - pad.2),
        y_max: Twips(exact.y_max.0 + pad.3),
    };
    if d.edge_bounds.is_some() {
        d.edge_bounds = Some(exact);
    }
}

pub use ide_render::shape::{bounds, transformed};

/// A one-path shape's segments: start, control (curves), end; with the path's styles.
type Seg = ((i32, i32), Option<(i32, i32)>, (i32, i32));

/// The single path of `d` (one move, then edges), its styles (fill 0, fill 1, line).
fn one_path(d: &fl::DefineShape) -> Option<(Vec<Seg>, (u32, u32, u32))> {
    let mut it = d.records.iter();
    let Some(fl::ShapeRecord::StyleChange(c)) = it.next() else {
        return None;
    };
    if c.new_styles.is_some() {
        return None;
    }
    let (mut x, mut y) = c.move_to.map_or((0, 0), |(a, b)| (a.0, b.0));
    let st = (
        c.fill_style0.unwrap_or(0),
        c.fill_style1.unwrap_or(0),
        c.line_style.unwrap_or(0),
    );
    let mut segs = Vec::new();
    for r in it {
        match r {
            fl::ShapeRecord::StyleChange(_) => return None,
            fl::ShapeRecord::StraightEdge { dx, dy } => {
                let e = (x + dx.0, y + dy.0);
                segs.push(((x, y), None, e));
                (x, y) = e;
            }
            fl::ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let c = (x + control_dx.0, y + control_dy.0);
                let e = (c.0 + anchor_dx.0, c.1 + anchor_dy.0);
                segs.push(((x, y), Some(c), e));
                (x, y) = e;
            }
        }
    }
    Some((segs, st))
}

fn set_path(d: &mut fl::DefineShape, segs: &[Seg], (f0, f1, l): (u32, u32, u32)) {
    let Some(first) = segs.first() else {
        return;
    };
    let mut recs = vec![fl::ShapeRecord::StyleChange(Box::new(fl::StyleChange {
        move_to: Some((Twips(first.0.0), Twips(first.0.1))),
        fill_style0: Some(f0),
        fill_style1: Some(f1),
        line_style: Some(l),
        new_styles: None,
    }))];
    for &(a, c, e) in segs {
        recs.push(match c {
            None => fl::ShapeRecord::StraightEdge {
                dx: Twips(e.0 - a.0),
                dy: Twips(e.1 - a.1),
            },
            Some(c) => fl::ShapeRecord::CurvedEdge {
                control_dx: Twips(c.0 - a.0),
                control_dy: Twips(c.1 - a.1),
                anchor_dx: Twips(e.0 - c.0),
                anchor_dy: Twips(e.1 - c.1),
            },
        });
    }
    d.records = recs;
}

/// A primitive's path as legacy 5.5 publishes it (shape publish batch, `m4-prim`), which differs
/// from how it breaks apart: a plain rectangle starts at its top-right corner and runs down (its
/// fill on the right), a full oval one segment further on. Others are left as they are.
pub fn primitive_order(d: &mut fl::DefineShape) {
    let Some((segs, st)) = one_path(d) else {
        return;
    };
    let closed = segs.first().map(|s| s.0) == segs.last().map(|s| s.2);
    if !closed {
        return;
    }
    if segs.len() == 4 && segs.iter().all(|s| s.1.is_none()) {
        // Reversed: the fills change sides.
        let mut rev: Vec<Seg> = segs.iter().rev().map(|&(a, c, e)| (e, c, a)).collect();
        let max_x = rev.iter().map(|s| s.0.0).max().unwrap_or(0);
        let k = rev
            .iter()
            .enumerate()
            .filter(|(_, s)| s.0.0 == max_x)
            .min_by_key(|(_, s)| s.0.1)
            .map_or(0, |(k, _)| k);
        rev.rotate_left(k);
        // Clockwise on screen from the top-right corner: down first.
        if rev[0].2.1 > rev[0].0.1 {
            set_path(d, &rev, (st.1, st.0, st.2));
        }
    } else if segs.len() == 8 && segs.iter().all(|s| s.1.is_some()) {
        let mut s = segs;
        s.rotate_left(1);
        set_path(d, &s, st);
    }
}

/// A segment of a shape's paths: start, control (curves), end, and its styles (fill 0, fill
/// 1, line).
type Styled = ((i32, i32), Option<(i32, i32)>, (i32, i32), (u32, u32, u32));

/// The segments of `d` in record order, if it has no new-styles records after the first.
fn segments(d: &fl::DefineShape) -> Option<Vec<Styled>> {
    let (mut x, mut y) = (0, 0);
    let mut st = (0, 0, 0);
    let mut out = Vec::new();
    for r in &d.records {
        match r {
            fl::ShapeRecord::StyleChange(c) => {
                if c.new_styles.is_some() {
                    return None;
                }
                if let Some((a, b)) = c.move_to {
                    (x, y) = (a.0, b.0);
                }
                st = (
                    c.fill_style0.unwrap_or(st.0),
                    c.fill_style1.unwrap_or(st.1),
                    c.line_style.unwrap_or(st.2),
                );
            }
            fl::ShapeRecord::StraightEdge { dx, dy } => {
                let e = (x + dx.0, y + dy.0);
                out.push(((x, y), None, e, st));
                (x, y) = e;
            }
            fl::ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let c = (x + control_dx.0, y + control_dy.0);
                let e = (c.0 + anchor_dx.0, c.1 + anchor_dy.0);
                out.push(((x, y), Some(c), e, st));
                (x, y) = e;
            }
        }
    }
    Some(out)
}

/// The direction leaving `from` towards `to` (a curve's control point, else its end).
fn heading(from: (i32, i32), to: (i32, i32)) -> f64 {
    f64::from(to.1 - from.1).atan2(f64::from(to.0 - from.0))
}

/// The paths in an order closer to legacy 5.5's: from the first segment, at each point the unused
/// segment that turns furthest left (on screen) from the way the path came, either way round (a
/// turned segment's fills swap sides); at a dead end, on from the latest point passed where an
/// unused segment starts as it is, else from the first unused segment. This keeps all 83 documents
/// of the publish batch and matches 5 of the 16 junction cases (XFL order: 3); legacy 5.5 often
/// starts elsewhere (with the lowest fill's edge: `overlap`, `oval_on_rect`) and orders shapes with
/// `cubics` records by their outline: not found yet.
pub fn chain_order(d: &mut fl::DefineShape) {
    let Some(segs) = segments(d) else { return };
    if segs.len() < 3 {
        return;
    }
    let n = segs.len();
    let mut used = vec![false; n];
    // The segments touching each point (either end), in order, and how many of them are
    // unused: only those are looked at (shapes of styled strokes have thousands of paths).
    let mut touching: std::collections::HashMap<(i32, i32), Vec<usize>> =
        std::collections::HashMap::new();
    for (k, sg) in segs.iter().enumerate() {
        touching.entry(sg.0).or_default().push(k);
        if sg.2 != sg.0 {
            touching.entry(sg.2).or_default().push(k);
        }
    }
    let mut unused_at: std::collections::HashMap<(i32, i32), usize> =
        touching.iter().map(|(p, v)| (*p, v.len())).collect();
    // (segment, turned) in the new order.
    let mut order: Vec<(usize, bool)> = Vec::with_capacity(n);
    // Points passed, in order, with the way the path first came into them.
    let mut seen: Vec<((i32, i32), f64)> = Vec::new();
    let leaving = |k: usize, turned: bool| -> ((i32, i32), (i32, i32), f64, f64) {
        let (a, c, b, _) = segs[k];
        let (s, e) = if turned { (b, a) } else { (a, b) };
        let out = heading(s, c.unwrap_or(e));
        let arrive = heading(c.unwrap_or(s), e);
        (s, e, out, arrive)
    };
    // The unused segment leaving `at` that turns furthest left from heading `h` (on
    // screen: y runs down, so a left turn lessens the angle); `both`: either way round.
    let pick = |used: &[bool], at: (i32, i32), h: f64, both: bool| -> Option<(usize, bool)> {
        let mut best: Option<(f64, usize, bool)> = None;
        for &k in touching.get(&at).map_or(&[][..], |v| &v[..]) {
            if used[k] {
                continue;
            }
            for turned in [false, true] {
                if turned && !both {
                    continue;
                }
                let (s, e, out, _) = leaving(k, turned);
                if s != at || s == e && segs[k].1.is_none() {
                    continue;
                }
                let mut d = out - h;
                while d <= -std::f64::consts::PI {
                    d += 2.0 * std::f64::consts::PI;
                }
                while d > std::f64::consts::PI {
                    d -= 2.0 * std::f64::consts::PI;
                }
                if best.is_none_or(|(bd, _, _)| d < bd - 1e-9) {
                    best = Some((d, k, turned));
                }
            }
        }
        best.map(|(_, k, t)| (k, t))
    };
    let mut passed: std::collections::HashSet<(i32, i32)> = Default::default();
    let mut first_unused = 0;
    while order.len() < n {
        // Points passed with nothing unused left can't be gone on from again.
        while seen
            .last()
            .is_some_and(|(p, _)| unused_at.get(p).copied().unwrap_or(0) == 0)
        {
            seen.pop();
        }
        // Where to go on: the latest point passed where an unused segment starts (as it is),
        // else the unused segment starting furthest left (then up).
        let resume = seen
            .iter()
            .rev()
            .filter(|(p, _)| unused_at.get(p).copied().unwrap_or(0) > 0)
            .find_map(|&(p, h)| pick(&used, p, h, false));
        let mut cur = match resume {
            Some(kt) => kt,
            None => {
                while used[first_unused] {
                    first_unused += 1;
                }
                let k = first_unused;
                let (s, _, out, _) = leaving(k, false);
                seen.push((s, out));
                passed.insert(s);
                (k, false)
            }
        };
        loop {
            used[cur.0] = true;
            let sg = segs[cur.0];
            for p in [sg.0, sg.2] {
                if let Some(c) = unused_at.get_mut(&p) {
                    *c = c.saturating_sub(1);
                }
                if sg.0 == sg.2 {
                    break;
                }
            }
            order.push(cur);
            let (_, e, _, arrive) = leaving(cur.0, cur.1);
            if passed.insert(e) {
                seen.push((e, arrive));
            }
            match pick(&used, e, arrive, true) {
                Some(next) => cur = next,
                None => break,
            }
        }
    }
    if order.iter().enumerate().all(|(i, &(k, t))| k == i && !t) {
        return;
    }
    // The records again: a move where a path starts, styles only where they change.
    let first_move_kept = matches!(
        d.records.first(),
        Some(fl::ShapeRecord::StyleChange(c)) if c.move_to.is_some()
    );
    let mut recs = Vec::new();
    let (mut pos, mut st) = ((0, 0), (0u32, 0u32, 0u32));
    for (i, &(k, turned)) in order.iter().enumerate() {
        let (a, c, b, (f0, f1, l)) = segs[k];
        let (s, e, fs) = if turned {
            (b, a, (f1, f0, l))
        } else {
            (a, b, (f0, f1, l))
        };
        let mv = (s != pos || (i == 0 && first_move_kept)).then_some(s);
        if mv.is_some() || fs != st {
            recs.push(fl::ShapeRecord::StyleChange(Box::new(fl::StyleChange {
                move_to: mv.map(|(x, y)| (Twips(x), Twips(y))),
                fill_style0: (fs.0 != st.0).then_some(fs.0),
                fill_style1: (fs.1 != st.1).then_some(fs.1),
                line_style: (fs.2 != st.2).then_some(fs.2),
                new_styles: None,
            })));
            st = fs;
        }
        recs.push(match c {
            None => fl::ShapeRecord::StraightEdge {
                dx: Twips(e.0 - s.0),
                dy: Twips(e.1 - s.1),
            },
            Some(c) => fl::ShapeRecord::CurvedEdge {
                control_dx: Twips(c.0 - s.0),
                control_dy: Twips(c.1 - s.1),
                anchor_dx: Twips(e.0 - c.0),
                anchor_dy: Twips(e.1 - c.1),
            },
        });
        pos = e;
    }
    d.records = recs;
}
