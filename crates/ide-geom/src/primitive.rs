//! Rectangle and oval primitives (`DOMRectangleObject`, `DOMOvalObject`) as legacy 5.5 draws them:
//! the outlines Break Apart gives, which are also what it draws and publishes.
//!
//! Rectangles: each corner radius (pixels; negative cuts the corner in) is limited to half
//! the shorter side. A corner whose radius is at most 20 px and at most a third of the
//! shorter side is one quadratic whose control point is where the tangents at its ends
//! meet. Larger corners come from a quarter-circle cubic (handles 0.552285 × the radius,
//! rounded to twips) cut in half, each half a quadratic between tangent crossings, so the
//! control points sit a little off the true circle's (r = 600 twips: 248 from the tangent
//! point, not 249).
//!
//! Ovals: an arc from the start angle to the end angle (degrees, clockwise on screen; equal angles
//! make the whole ellipse) in ⌈sweep / 45°⌉ equal quadratics, each control point on the bisecting
//! ray at 1 / cos(half the step), rounded to twips. The points between pieces are the midpoints of
//! their neighbouring control points, halves rounded down; the arc's own ends are exact. (Known
//! gap: legacy 5.5's control points for a wrapped arc from 30° to 0° are up to 4 twips off this;
//! other arcs tried match exactly.) An inner radius (percent) adds the arc again, smaller, and
//! joins the two; without one a partial arc closes through the centre. `closePath = false` leaves
//! the arcs unjoined and unfilled.

use crate::map::{Edge, Map};
use crate::seg::{PER_TWIP, Pt, Seg};

type P = (f64, f64);

/// Whole twips (as `Pt`), halves up.
fn round(p: P) -> Pt {
    Pt::twips((p.0 + 0.5).floor() as i64, (p.1 + 0.5).floor() as i64)
}

/// The midpoint of two control points, halves down (whole twips).
fn mid(a: Pt, b: Pt) -> Pt {
    let h = |u: i64, v: i64| (u + v).div_euclid(2 * PER_TWIP) * PER_TWIP;
    Pt::new(h(a.x, b.x), h(a.y, b.y))
}

#[cfg(test)]
fn tw(p: Pt) -> P {
    (p.x as f64 / PER_TWIP as f64, p.y as f64 / PER_TWIP as f64)
}

/// A primitive's outline: closed contours (or, for an open arc, one open path) in the
/// primitive's own space (its `x`, `y` included, its matrix not applied), and whether it
/// is filled.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outline {
    pub contours: Vec<Vec<Seg>>,
    pub filled: bool,
}

/// A rectangle primitive's corner radii in pixels (top left, top right, bottom right,
/// bottom left), as its attributes give them: with `lockFlag`, all four are the top
/// left's.
pub fn radii(p: &ide_model::Primitive) -> [f64; 4] {
    let tl = p.top_left_radius.unwrap_or(0.0);
    if p.lock_flag == Some(true) {
        return [tl; 4];
    }
    [
        tl,
        p.top_right_radius.unwrap_or(0.0),
        p.bottom_right_radius.unwrap_or(0.0),
        p.bottom_left_radius.unwrap_or(0.0),
    ]
}

/// The outline of a primitive (`kind` `DOMRectangleObject` or `DOMOvalObject`).
pub fn outline(p: &ide_model::Primitive) -> Outline {
    let x = p.x.unwrap_or(0.0) * 20.0;
    let y = p.y.unwrap_or(0.0) * 20.0;
    let w = p.object_width.unwrap_or(0.0) * 20.0;
    let h = p.object_height.unwrap_or(0.0) * 20.0;
    if p.kind == "DOMOvalObject" {
        oval(
            (x, y, w, h),
            p.start_angle.unwrap_or(0.0),
            p.end_angle.unwrap_or(0.0),
            p.inner_radius.unwrap_or(0.0),
            p.close_path.unwrap_or(true),
        )
    } else {
        // Legacy 5.5 breaks a rectangle apart counter-clockwise (all 49 rectangles of
        // `tests/data/primitives.txt`; its ovals run as `oval` draws them).
        let ccw: Vec<Seg> = rect((x, y, w, h), radii(p).map(|r| r * 20.0))
            .into_iter()
            .rev()
            .map(Seg::reversed)
            .collect();
        Outline {
            contours: vec![ccw],
            filled: true,
        }
    }
}

/// The primitive as a map (fill `fill` inside, stroke `stroke` on every edge), in its own
/// space.
pub fn map(p: &ide_model::Primitive, fill: u32, stroke: u32) -> Map {
    let o = outline(p);
    let segs: Vec<Seg> = o.contours.iter().flatten().copied().collect();
    let edges: Vec<Edge> = segs
        .iter()
        .filter(|s| !s.is_degenerate())
        .map(|&seg| Edge {
            seg,
            fill0: 0,
            fill1: 0,
            stroke,
        })
        .collect();
    if !o.filled || fill == 0 {
        if stroke == 0 {
            return Map::default();
        }
        return crate::ops::fill_arrangement(&edges, |_| false, 0);
    }
    crate::ops::fill_arrangement(&edges, |q| crate::map::odd(segs.iter().copied(), q), fill)
}

/// The primitive as a raw shape (as Break Apart makes it, before its matrix is applied):
/// fill style 1 is its fill, stroke style 1 its stroke.
pub fn shape(p: &ide_model::Primitive) -> ide_model::Shape {
    use ide_model::style::{FillStyle, StrokeStyle};
    let mut s = ide_model::Shape::default();
    let filled = outline(p).filled;
    let fill = p
        .fill
        .as_ref()
        .and_then(|f| f.get())
        .filter(|_| filled)
        .cloned();
    let stroke = p.stroke.as_ref().and_then(|f| f.get()).cloned();
    if let Some(f) = fill.clone() {
        let mut l = ide_model::List::new("fills");
        l.push(FillStyle {
            index: Some(1),
            fill: Some(f),
            ..Default::default()
        });
        s.fills = Some(l);
    }
    if let Some(st) = stroke.clone() {
        let mut l = ide_model::List::new("strokes");
        l.push(StrokeStyle {
            index: Some(1),
            stroke: Some(st),
            ..Default::default()
        });
        s.strokes = Some(l);
    }
    let m = map(p, u32::from(fill.is_some()), u32::from(stroke.is_some()));
    crate::xfl::store(&mut s, &m);
    s
}

/// A rounded rectangle (twips: left, top, width, height; radii in twips, clockwise from
/// the top left), clockwise from the end of the top-left corner.
pub fn rect((x, y, w, h): (f64, f64, f64, f64), radii: [f64; 4]) -> Vec<Seg> {
    let (w, h) = (w.abs(), h.abs());
    let lim = w.min(h) / 2.0;
    let short = w.min(h);
    // Corners clockwise from the top left: the corner, then the unit directions along
    // the side before it and the side after it (both pointing away from the corner).
    let corners = [
        ((x, y), (0.0, 1.0), (1.0, 0.0)),
        ((x + w, y), (-1.0, 0.0), (0.0, 1.0)),
        ((x + w, y + h), (0.0, -1.0), (-1.0, 0.0)),
        ((x, y + h), (1.0, 0.0), (0.0, -1.0)),
    ];
    let mut out: Vec<Seg> = Vec::new();
    let mut pen: Option<Pt> = None;
    let mut first: Option<Pt> = None;
    let push = |s: Seg, out: &mut Vec<Seg>| {
        if !s.is_degenerate() {
            out.push(s);
        }
    };
    for (i, &(c, before, after)) in corners.iter().enumerate() {
        let r = radii[i].clamp(-lim, lim);
        let a = r.abs();
        // The corner's ends: on the side before it and the side after it.
        let pa = (c.0 + before.0 * a, c.1 + before.1 * a);
        let pb = (c.0 + after.0 * a, c.1 + after.1 * a);
        let (sa, sb) = (round(pa), round(pb));
        if let Some(p) = pen {
            push(Seg::line(p, sa), &mut out);
        } else {
            first = Some(sa);
        }
        if a > 0.0 {
            // Where the tangents at the corner's ends meet: the corner itself, or for a
            // cut-in corner (centred on the rectangle's corner) the point opposite it.
            let t = if r > 0.0 {
                c
            } else {
                (
                    c.0 + (before.0 + after.0) * a,
                    c.1 + (before.1 + after.1) * a,
                )
            };
            if a <= 400.0 && 3.0 * a <= short {
                push(Seg::quad(sa, round(t), sb), &mut out);
            } else {
                for s in corner_halves(pa, pb, t, a) {
                    push(s, &mut out);
                }
            }
        }
        pen = Some(sb);
    }
    if let (Some(p), Some(f)) = (pen, first) {
        push(Seg::line(p, f), &mut out);
    }
    out
}

/// A quarter circle of radius `r` from `a` to `b` (tangents meeting at `t`) as legacy 5.5 makes a
/// large corner: the cubic with handles of 0.552285 r (whole twips) along the tangents, cut at its
/// middle, each half a quadratic whose control point is where its end tangents cross.
fn corner_halves(a: P, b: P, t: P, r: f64) -> [Seg; 2] {
    let unit = |p: P, q: P| {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let l = dx.hypot(dy);
        (dx / l, dy / l)
    };
    let (ua, ub) = (unit(a, t), unit(b, t));
    let k = (r * (4.0 / 3.0) * (std::f64::consts::SQRT_2 - 1.0)).round();
    let p1 = (a.0 + ua.0 * k, a.1 + ua.1 * k);
    let p2 = (b.0 + ub.0 * k, b.1 + ub.1 * k);
    let m = (
        (a.0 + 3.0 * p1.0 + 3.0 * p2.0 + b.0) / 8.0,
        (a.1 + 3.0 * p1.1 + 3.0 * p2.1 + b.1) / 8.0,
    );
    // The tangent at the middle runs along p2 + b - p1 - a.
    let dm = (p2.0 + b.0 - p1.0 - a.0, p2.1 + b.1 - p1.1 - a.1);
    let meet = |o: P, u: P| {
        // o + s·u on the line m + v·dm.
        let den = u.0 * dm.1 - u.1 * dm.0;
        let s = ((m.0 - o.0) * dm.1 - (m.1 - o.1) * dm.0) / den;
        (o.0 + u.0 * s, o.1 + u.1 * s)
    };
    // Each control point's distance from its end rounded to whole twips, halves down
    // (r = 300: 124.5 → 124).
    let ctrl = |o: P, u: P| {
        let q = meet(o, u);
        let d = ((q.0 - o.0).hypot(q.1 - o.1) - 0.5).ceil();
        round((o.0 + u.0 * d, o.1 + u.1 * d))
    };
    let (c1, c2) = (ctrl(a, ua), ctrl(b, ub));
    let mp = mid(c1, c2);
    [Seg::quad(round(a), c1, mp), Seg::quad(mp, c2, round(b))]
}

/// Quadratic pieces of an elliptical arc around `c` with radii `r` (twips) from `a0` by
/// `sweep` (radians, clockwise on screen; negative runs back), in `n` equal pieces.
fn arc(c: P, r: P, a0: f64, sweep: f64, n: usize) -> Vec<Seg> {
    let step = sweep / n as f64;
    let k = 1.0 / (step / 2.0).cos();
    let at = |t: f64, k: f64| (c.0 + r.0 * k * t.cos(), c.1 + r.1 * k * t.sin());
    let ctrls: Vec<Pt> = (0..n)
        .map(|i| round(at(a0 + step * (i as f64 + 0.5), k)))
        .collect();
    let start = round(at(a0, 1.0));
    let end = round(at(a0 + sweep, 1.0));
    (0..n)
        .map(|i| {
            let from = if i == 0 {
                start
            } else {
                mid(ctrls[i - 1], ctrls[i])
            };
            let to = if i + 1 == n {
                end
            } else {
                mid(ctrls[i], ctrls[i + 1])
            };
            Seg::quad(from, ctrls[i], to)
        })
        .collect()
}

/// The number of pieces legacy 5.5 cuts an arc of `deg` degrees into: one per 45° begun (an arc a
/// hair over 45°, such as 45.01°, is still one).
fn pieces(deg: f64) -> usize {
    ((deg.abs() / 45.0 - 0.01).ceil() as usize).max(1)
}

/// An oval primitive in the box (twips: left, top, width, height).
pub fn oval(
    (x, y, w, h): (f64, f64, f64, f64),
    start: f64,
    end: f64,
    inner: f64,
    close: bool,
) -> Outline {
    let c = (x + w / 2.0, y + h / 2.0);
    let r = (w / 2.0, h / 2.0);
    let inner = inner.clamp(0.0, 99.0) / 100.0;
    let ri = (r.0 * inner, r.1 * inner);
    let mut sweep = (end - start).rem_euclid(360.0);
    let full = sweep == 0.0;
    if full {
        sweep = 360.0;
    }
    let a0 = start.to_radians();
    let n = pieces(sweep);
    let outer = arc(c, r, a0, sweep.to_radians(), n);
    // The inner arc's ends: the outer arc's (rounded) ends moved in towards the centre.
    let towards = |p: Pt| {
        let (x, y) = (p.x as f64 / PER_TWIP as f64, p.y as f64 / PER_TWIP as f64);
        round((c.0 + (x - c.0) * inner, c.1 + (y - c.1) * inner))
    };
    let inner_arc = |from: f64, by: f64| {
        let mut a = arc(c, ri, from, by, n);
        let o = arc(c, r, from, by, n);
        if let (Some(f), Some(l)) = (a.first_mut(), o.first()) {
            f.from = towards(l.from);
        }
        if let (Some(f), Some(l)) = (a.last_mut(), o.last()) {
            f.to = towards(l.to);
        }
        a
    };
    if !close && !full {
        // An inner radius adds the inner arc, also from start to end, on its own (`open-ba.fla`).
        let mut contours = vec![outer];
        if inner > 0.0 {
            contours.push(inner_arc(a0, sweep.to_radians()));
        }
        return Outline {
            contours,
            filled: false,
        };
    }
    let mut contours = vec![];
    if full {
        contours.push(outer);
        if inner > 0.0 {
            contours.push(arc(c, ri, a0, sweep.to_radians(), n));
        }
    } else {
        let mut path = outer;
        let end_pt = path.last().map(|s| s.to).unwrap_or_default();
        let start_pt = path.first().map(|s| s.from).unwrap_or_default();
        if inner > 0.0 {
            let back = inner_arc(a0 + sweep.to_radians(), -sweep.to_radians());
            path.push(Seg::line(end_pt, back[0].from));
            let back_end = back.last().map(|s| s.to).unwrap_or_default();
            path.extend(back);
            path.push(Seg::line(back_end, start_pt));
        } else {
            let centre = round(c);
            path.push(Seg::line(end_pt, centre));
            path.push(Seg::line(centre, start_pt));
        }
        path.retain(|s| !s.is_degenerate());
        contours.push(path);
    }
    Outline {
        contours,
        filled: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn twips(segs: &[Seg]) -> Vec<String> {
        segs.iter()
            .map(|s| {
                let (f, t) = (tw(s.from), tw(s.to));
                match s.ctrl {
                    Some(c) => {
                        let c = tw(c);
                        format!("{} {}[{} {} {} {}", f.0, f.1, c.0, c.1, t.0, t.1)
                    }
                    None => format!("{} {}|{} {}", f.0, f.1, t.0, t.1),
                }
            })
            .collect()
    }

    /// An open arc with an inner radius: both arcs, start to end, not joined (legacy 5.5's Break
    /// Apart of 200 × 160 at (150, 120), 202° to 122°, inner 79%).
    #[test]
    fn open_arc_with_inner_radius() {
        let o = oval((3000.0, 2400.0, 4000.0, 3200.0), 202.0, 122.0, 79.0, false);
        assert!(!o.filled);
        let got: Vec<Vec<String>> = o.contours.iter().map(|c| twips(c)).collect();
        let want = [
            vec![
                "3146 3401[3418 2861 4061 2587",
                "4061 2587[4704 2314 5416 2435",
                "5416 2435[6128 2556 6576 3015",
                "6576 3015[7024 3474 6998 4056",
                "6998 4056[6973 4638 6486 5070",
                "6486 5070[5999 5503 5278 5584",
                "5278 5584[4557 5665 3940 5357",
            ],
            vec![
                "3535 3527[3750 3100 4258 2884",
                "4258 2884[4766 2668 5328 2763",
                "5328 2763[5891 2859 6245 3221",
                "6245 3221[6599 3584 6579 4044",
                "6579 4044[6559 4504 6174 4846",
                "6174 4846[5789 5188 5219 5252",
                "5219 5252[4650 5316 4163 5072",
            ],
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn small_and_large_corners() {
        // 100 × 50 at (10, 20); radii 5, 10, 20, 40 → 25 (as legacy 5.5 breaks it apart).
        let s = twips(&rect(
            (200.0, 400.0, 2000.0, 1000.0),
            [100.0, 200.0, 400.0, 800.0],
        ));
        for want in [
            "200 500[200 400 300 400",
            "2000 400[2200 400 2200 600",
            "2200 1000[2200 1166 2083 1283",
            "2083 1283[1966 1400 1800 1400",
            "700 1400[493 1400 346 1253",
            "346 1253[200 1107 200 900",
        ] {
            assert!(s.contains(&want.to_string()), "{want} not in {s:?}");
        }
    }
}
