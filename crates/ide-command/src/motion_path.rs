//! A motion tween's path on the stage: its segments between path keyframes (a 2D Bézier of
//! `Motion_X` and `Motion_Y`'s value handles, which is what legacy 5.5 publishes, v_bez_v) and
//! edits to its points and handles: the Selection tool bends a segment (both of its handles move),
//! the Subselection tool drags a keyframe's point or one of its handles.
//! Handles get a third of the segment's time when they had none, the same for both axes,
//! so the path's shape is the values' Bézier; a tween oriented to its path is re-baked.

use crate::motion::{edit_core, num, one_line};
use crate::{Command, Error, FramePath};
use ide_model::Document;
use ide_xfl::xml::{Element, Node};

/// One segment of the path, in offsets from the instance's transformation point at frame
/// 0: from the keyframe at frame `from` to the one at `to`, its Bézier points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub from: u32,
    pub to: u32,
    pub points: [(f64, f64); 4],
}

impl Segment {
    pub fn eval(&self, u: f64) -> (f64, f64) {
        let v = 1.0 - u;
        let (a, b, c, d) = (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u);
        let p = &self.points;
        (
            a * p[0].0 + b * p[1].0 + c * p[2].0 + d * p[3].0,
            a * p[0].1 + b * p[1].1 + c * p[2].1 + d * p[3].1,
        )
    }
}

/// What a path edit moves at a keyframe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Anchor,
    Previous,
    Next,
}

/// The path's segments (none when it doesn't move).
pub fn segments(m: &ide_tween::motion::Motion) -> Vec<Segment> {
    let (Some(px), Some(py)) = (m.property("Motion_X"), m.property("Motion_Y")) else {
        return Vec::new();
    };
    let mut times: Vec<u32> = px
        .keyframes
        .iter()
        .chain(&py.keyframes)
        .map(|k| k.time.round() as u32)
        .collect();
    times.sort_unstable();
    times.dedup();
    let axis = |p: &ide_tween::motion::Property, a: u32, b: u32| {
        let k = &p.keyframes;
        let i = k.iter().position(|k| k.time.round() as u32 == a);
        let j = k.iter().position(|k| k.time.round() as u32 == b);
        match (i, j) {
            (Some(i), Some(j)) if j == i + 1 => {
                [k[i].value, k[i].next.1, k[j].previous.1, k[j].value]
            }
            _ => {
                let (va, vb) = (
                    p.value(f64::from(a)).unwrap_or(0.0),
                    p.value(f64::from(b)).unwrap_or(0.0),
                );
                [va, va, vb, vb]
            }
        }
    };
    times
        .windows(2)
        .map(|w| {
            let (x, y) = (axis(px, w[0], w[1]), axis(py, w[0], w[1]));
            Segment {
                from: w[0],
                to: w[1],
                points: [(x[0], y[0]), (x[1], y[1]), (x[2], y[2]), (x[3], y[3])],
            }
        })
        .collect()
}

fn pair(s: Option<&str>) -> (f64, f64) {
    let mut it = s
        .unwrap_or("0,0")
        .split(',')
        .map(|v| v.trim().parse().unwrap_or(0.0));
    (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0))
}

fn property_mut<'a>(e: &'a mut Element, id: &str) -> Option<&'a mut Element> {
    if e.name == "Property" && e.attr("id") == Some(id) {
        return Some(e);
    }
    e.children.iter_mut().find_map(|c| match c {
        Node::Element(x) => property_mut(x, id),
        _ => None,
    })
}

/// A keyframe's parts: time (frames), value, previous and next handles (time offset in
/// frames, value).
#[derive(Debug, Clone, Copy)]
struct Key {
    t: f64,
    v: f64,
    prev: (f64, f64),
    next: (f64, f64),
    roving: bool,
}

fn keys(p: &Element) -> Vec<Key> {
    p.elements()
        .filter(|k| k.name == "Keyframe")
        .map(|k| {
            let (pt, pv) = pair(k.attr("previous"));
            let (nt, nv) = pair(k.attr("next"));
            Key {
                t: k.attr("timevalue")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0)
                    / 1000.0,
                v: pair(k.attr("anchor")).1,
                prev: (pt / 1000.0, pv),
                next: (nt / 1000.0, nv),
                roving: k.attr("roving") == Some("1"),
            }
        })
        .collect()
}

fn write(p: &mut Element, ks: &[Key]) {
    p.children = ks
        .iter()
        .map(|k| {
            let s = format!(
                "<Keyframe anchor=\"0,{}\" next=\"{},{}\" previous=\"{},{}\" roving=\"{}\" timevalue=\"{}\"/>",
                num(k.v),
                num(k.next.0 * 1000.0),
                num(k.next.1),
                num(k.prev.0 * 1000.0),
                num(k.prev.1),
                u8::from(k.roving),
                num(k.t * 1000.0)
            );
            Node::Element(ide_xfl::xml::parse(s.as_bytes()).expect("keyframe"))
        })
        .collect();
    one_line(p);
}

/// The span's path made `curves` (cubic Béziers, the first starting at the object, in offsets from
/// frame 0's transformation point), the object moving along it at even speed: a path keyframe at
/// each joint, those between the span's ends roving (Edit ▸ Paste of a stroke onto a span, legacy
/// 5.5).
pub fn from_curves(
    doc: &Document,
    fp: &FramePath,
    curves: &[[(f64, f64); 4]],
) -> Result<Command, Error> {
    if curves.is_empty() {
        return Err(Error::NoElement);
    }
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    let end = (m.duration - 1.0).max(1.0);
    let n = curves.len();
    let axis = |a: usize| -> Vec<Key> {
        let c = |i: usize, j: usize| {
            if a == 0 {
                curves[i][j].0
            } else {
                curves[i][j].1
            }
        };
        (0..=n)
            .map(|i| {
                let t = end * i as f64 / n as f64;
                let dt = end / n as f64 / 3.0;
                let v = if i < n { c(i, 0) } else { c(n - 1, 3) };
                Key {
                    t,
                    v,
                    prev: if i > 0 { (-dt, c(i - 1, 2)) } else { (0.0, v) },
                    next: if i < n { (dt, c(i, 1)) } else { (0.0, v) },
                    roving: i > 0 && i < n,
                }
            })
            .collect()
    };
    let (mut xs, mut ys) = (axis(0), axis(1));
    retime(&mut xs, &mut ys);
    edit_core(doc, fp, |core| {
        for (id, ks) in [("Motion_X", &xs), ("Motion_Y", &ys)] {
            let p = property_mut(core, id).ok_or(Error::Unsupported)?;
            write(p, ks);
        }
        if m.orient_to_path {
            crate::motion::bake_orient(core);
        }
        Ok(())
    })
}

/// Moves parts of the path: at keyframe frame `t`, its point or a handle to `to`
/// (offsets from frame 0's transformation point). A frame without a path keyframe gets
/// one (at its place on the path).
pub fn set(
    doc: &Document,
    fp: &FramePath,
    edits: &[(u32, Part, (f64, f64))],
) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    edit_core(doc, fp, |core| {
        let mut axes = Vec::new();
        for id in ["Motion_X", "Motion_Y"] {
            let p = property_mut(core, id).ok_or(Error::Unsupported)?;
            axes.push(keys(p));
        }
        for &(t, part, to) in edits {
            let t = f64::from(t);
            // Both axes keyed at t.
            for (a, ks) in axes.iter_mut().enumerate() {
                if !ks.iter().any(|k| (k.t - t).abs() < 1e-6) {
                    let (x, y) = m.offset(t);
                    let v = if a == 0 { x } else { y };
                    let at = ks.iter().position(|k| k.t > t).unwrap_or(ks.len());
                    ks.insert(
                        at,
                        Key {
                            t,
                            v,
                            prev: (0.0, v),
                            next: (0.0, v),
                            roving: false,
                        },
                    );
                }
            }
            // The handles' time: what either axis has, else a third of the segment.
            let i = axes[0]
                .iter()
                .position(|k| (k.t - t).abs() < 1e-6)
                .unwrap_or(0);
            let j = axes[1]
                .iter()
                .position(|k| (k.t - t).abs() < 1e-6)
                .unwrap_or(0);
            let span = |ks: &[Key], i: usize, next: bool| {
                if next {
                    ks.get(i + 1).map_or(0.0, |n| (n.t - ks[i].t) / 3.0)
                } else if i > 0 {
                    -(ks[i].t - ks[i - 1].t) / 3.0
                } else {
                    0.0
                }
            };
            let pick = |a: f64, b: f64, d: f64| {
                if a != 0.0 {
                    a
                } else if b != 0.0 {
                    b
                } else {
                    d
                }
            };
            match part {
                Part::Anchor => {
                    for (a, k) in [(0usize, i), (1, j)] {
                        let key = &mut axes[a][k];
                        let d = if a == 0 { to.0 } else { to.1 } - key.v;
                        key.v += d;
                        key.prev.1 += d;
                        key.next.1 += d;
                    }
                }
                Part::Next => {
                    let dt = pick(
                        axes[0][i].next.0,
                        axes[1][j].next.0,
                        span(&axes[0], i, true),
                    );
                    axes[0][i].next = (dt, to.0);
                    axes[1][j].next = (dt, to.1);
                }
                Part::Previous => {
                    let dt = pick(
                        axes[0][i].prev.0,
                        axes[1][j].prev.0,
                        span(&axes[0], i, false),
                    );
                    axes[0][i].prev = (dt, to.0);
                    axes[1][j].prev = (dt, to.1);
                }
            }
        }
        if let [xs, ys] = &mut axes[..] {
            retime(xs, ys);
        }
        for (id, ks) in ["Motion_X", "Motion_Y"].iter().zip(&axes) {
            if let Some(p) = property_mut(core, id) {
                write(p, ks);
            }
        }
        if m.orient_to_path {
            crate::motion::bake_orient(core);
        }
        Ok(())
    })
}

/// The path's points and handles mapped by linear `l` (`a b c d`), as offsets from its
/// start: both axes keyed at each other's keyframes first.
pub(crate) fn transform_core(core: &mut Element, l: [f64; 4]) {
    let (Some(mut xs), Some(mut ys)) = (
        property_mut(core, "Motion_X").map(|p| keys(p)),
        property_mut(core, "Motion_Y").map(|p| keys(p)),
    ) else {
        return;
    };
    let m = ide_tween::motion::parse(core).unwrap_or_default();
    let fill = |ks: &mut Vec<Key>, other: &[Key], id: &str| {
        for o in other {
            if !ks.iter().any(|k| (k.t - o.t).abs() < 1e-6) {
                let v = m.value(id, o.t).unwrap_or(0.0);
                let at = ks.iter().position(|k| k.t > o.t).unwrap_or(ks.len());
                ks.insert(
                    at,
                    Key {
                        t: o.t,
                        v,
                        prev: (0.0, v),
                        next: (0.0, v),
                        roving: false,
                    },
                );
            }
        }
    };
    let (x0, y0) = (xs.clone(), ys.clone());
    fill(&mut xs, &y0, "Motion_X");
    fill(&mut ys, &x0, "Motion_Y");
    // In whole twips, as legacy 5.5 keeps a transformed path (mt_copy_mix).
    // Rounded half away from zero once float error is gone (30° of 199.95: 99.975 → 100).
    let tw = |v: f64| ((v * 20.0 * 1e6).round() / 1e6).round() / 20.0 + 0.0;
    let map = |x: f64, y: f64| (tw(l[0] * x + l[2] * y), tw(l[1] * x + l[3] * y));
    for (kx, ky) in xs.iter_mut().zip(ys.iter_mut()) {
        let (a, b) = map(kx.v, ky.v);
        (kx.v, ky.v) = (a, b);
        let (a, b) = map(kx.prev.1, ky.prev.1);
        (kx.prev.1, ky.prev.1) = (a, b);
        let (a, b) = map(kx.next.1, ky.next.1);
        (kx.next.1, ky.next.1) = (a, b);
    }
    if let Some(p) = property_mut(core, "Motion_X") {
        write(p, &xs);
    }
    if let Some(p) = property_mut(core, "Motion_Y") {
        write(p, &ys);
    }
}

/// Roving path keyframes (not pinned in time) placed in time by how far along the path they are
/// between the pinned keyframes around them, and the handles of the keys in such a stretch a third
/// of their segment's time, as legacy 5.5 re-times them (a roving key at frame 5 of 29 moved to
/// 10.254, handles ±3.418 and ±6.249, whole ms).
/// Both axes have keys at the same times.
fn retime(xs: &mut [Key], ys: &mut [Key]) {
    let n = xs.len().min(ys.len());
    if n < 3 {
        return;
    }
    fn pt(k: &Key, j: &Key, w: usize) -> (f64, f64) {
        match w {
            1 => (k.next.1, j.next.1),
            2 => (k.prev.1, j.prev.1),
            _ => (k.v, j.v),
        }
    }
    fn seg_len(xs: &[Key], ys: &[Key], i: usize) -> f64 {
        let s = Segment {
            from: 0,
            to: 0,
            points: [
                pt(&xs[i], &ys[i], 0),
                pt(&xs[i], &ys[i], 1),
                pt(&xs[i + 1], &ys[i + 1], 2),
                pt(&xs[i + 1], &ys[i + 1], 0),
            ],
        };
        let mut len = 0.0;
        let mut last = s.eval(0.0);
        for k in 1..=64 {
            let q = s.eval(f64::from(k) / 64.0);
            len += (q.0 - last.0).hypot(q.1 - last.1);
            last = q;
        }
        len
    }
    let ms = |t: f64| (t * 1000.0).round() / 1000.0;
    let mut a = 0;
    while a < n - 1 {
        let Some(b) = (a + 1..n).find(|&k| !xs[k].roving || k == n - 1) else {
            break;
        };
        if b > a + 1 {
            let lens: Vec<f64> = (a..b).map(|i| seg_len(xs, ys, i)).collect();
            let total: f64 = lens.iter().sum();
            let (ta, tb) = (xs[a].t, xs[b].t);
            let mut acc = 0.0;
            for k in a + 1..b {
                acc += lens[k - a - 1];
                let t = if total > 1e-9 {
                    ms(ta + (tb - ta) * acc / total)
                } else {
                    xs[k].t
                };
                xs[k].t = t;
                ys[k].t = t;
            }
            for k in a..=b {
                for ks in [&mut *xs, &mut *ys] {
                    if k < b {
                        ks[k].next.0 = ms((ks[k + 1].t - ks[k].t) / 3.0);
                    }
                    if k > a {
                        ks[k].prev.0 = -ms((ks[k].t - ks[k - 1].t) / 3.0);
                    }
                }
            }
        }
        a = b;
    }
}

/// Makes the path keyframe at frame `t` roving (or pins it), re-timing the roving keys (Motion
/// Editor ▸ Roving, legacy 5.5's "Switch keyframes to roving"). The first and last keyframes stay
/// pinned.
pub fn set_roving(doc: &Document, fp: &FramePath, t: u32, on: bool) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    edit_core(doc, fp, |core| {
        let (mut xs, mut ys) = paired(core, &m).ok_or(Error::Unsupported)?;
        let i = xs
            .iter()
            .position(|k| (k.t - f64::from(t)).abs() < 1e-6)
            .ok_or(Error::NoElement)?;
        if i == 0 || i + 1 == xs.len() {
            return Err(Error::Unsupported);
        }
        xs[i].roving = on;
        ys[i].roving = on;
        retime(&mut xs, &mut ys);
        for (id, ks) in [("Motion_X", &xs), ("Motion_Y", &ys)] {
            if let Some(p) = property_mut(core, id) {
                write(p, ks);
            }
        }
        if m.orient_to_path {
            crate::motion::bake_orient(core);
        }
        Ok(())
    })
}

/// Motion Path ▸ Switch keyframes to roving (`on`) or non-roving: every path keyframe but the
/// first and last, re-timed along the path (as `set_roving` does for one).
pub fn set_all_roving(doc: &Document, fp: &FramePath, on: bool) -> Result<Command, Error> {
    let f = crate::frame_ref_pub(doc, fp).ok_or(Error::NoElement)?;
    let m = ide_tween::xfl::motion_object(f).ok_or(Error::Unsupported)?;
    edit_core(doc, fp, |core| {
        let (mut xs, mut ys) = paired(core, &m).ok_or(Error::Unsupported)?;
        if xs.len() < 3 {
            return Err(Error::Unsupported);
        }
        let n = xs.len();
        for ks in [&mut xs, &mut ys] {
            for k in &mut ks[1..n - 1] {
                k.roving = on;
            }
        }
        retime(&mut xs, &mut ys);
        for (id, ks) in [("Motion_X", &xs), ("Motion_Y", &ys)] {
            if let Some(p) = property_mut(core, id) {
                write(p, ks);
            }
        }
        if m.orient_to_path {
            crate::motion::bake_orient(core);
        }
        Ok(())
    })
}

/// Motion_X's and Motion_Y's keys, each keyed where the other is.
fn paired(core: &mut Element, m: &ide_tween::motion::Motion) -> Option<(Vec<Key>, Vec<Key>)> {
    let mut xs = keys(property_mut(core, "Motion_X")?);
    let mut ys = keys(property_mut(core, "Motion_Y")?);
    let fill = |ks: &mut Vec<Key>, other: &[Key], id: &str| {
        for o in other {
            if !ks.iter().any(|k| (k.t - o.t).abs() < 1e-6) {
                let v = m.value(id, o.t).unwrap_or(0.0);
                let at = ks.iter().position(|k| k.t > o.t).unwrap_or(ks.len());
                ks.insert(
                    at,
                    Key {
                        t: o.t,
                        v,
                        prev: (0.0, v),
                        next: (0.0, v),
                        roving: o.roving,
                    },
                );
            }
        }
    };
    let (x0, y0) = (xs.clone(), ys.clone());
    fill(&mut xs, &y0, "Motion_X");
    fill(&mut ys, &x0, "Motion_Y");
    Some((xs, ys))
}

/// The Selection tool bending segment `seg` where it was grabbed (`u` along it) by
/// `by`: both handles move so that point follows the pointer.
pub fn bend(
    doc: &Document,
    fp: &FramePath,
    seg: &Segment,
    u: f64,
    by: (f64, f64),
) -> Result<Command, Error> {
    let u = u.clamp(0.05, 0.95);
    let k = 1.0 / (3.0 * (1.0 - u) * u);
    let (p1, p2) = (seg.points[1], seg.points[2]);
    set(
        doc,
        fp,
        &[
            (seg.from, Part::Next, (p1.0 + by.0 * k, p1.1 + by.1 * k)),
            (seg.to, Part::Previous, (p2.0 + by.0 * k, p2.1 + by.1 * k)),
        ],
    )
}

/// Delete on a path selected on its own (legacy 5.5): `Motion_X` and `Motion_Y` keep only their
/// keyframe at frame 0, so the instance stays where it starts all through the span, which stays a
/// motion tween.
pub fn remove(doc: &Document, fp: &FramePath) -> Result<Command, Error> {
    edit_core(doc, fp, |core| {
        for id in ["Motion_X", "Motion_Y"] {
            if let Some(p) = property_mut(core, id) {
                p.children.retain(|c| match c {
                    Node::Element(k) if k.name == "Keyframe" => k
                        .attr("timevalue")
                        .and_then(|v| v.parse::<f64>().ok())
                        .is_none_or(|t| t.abs() < 1e-9),
                    _ => true,
                });
            }
        }
        Ok(())
    })
}

/// Copy on a path selected on its own (legacy 5.5): a raw shape of the path's segments (`origin` +
/// their points, stage pixels), a hairline in `color` (the layer's outline colour).
pub fn stroke_shape(segs: &[Segment], origin: (f64, f64), color: &str) -> ide_model::Shape {
    use ide_geom::pen::Anchor;
    let tw = |q: (f64, f64)| ((origin.0 + q.0) * 20.0, (origin.1 + q.1) * 20.0);
    let handle =
        |a: (f64, f64), h: (f64, f64)| ((a.0 - h.0).hypot(a.1 - h.1) > 1e-6).then(|| tw(h));
    let mut anchors: Vec<Anchor> = Vec::new();
    for g in segs {
        let p = g.points;
        match anchors.last_mut() {
            Some(last) => last.cout = handle(p[0], p[1]),
            None => anchors.push(Anchor {
                p: tw(p[0]),
                cin: None,
                cout: handle(p[0], p[1]),
            }),
        }
        anchors.push(Anchor {
            p: tw(p[3]),
            cin: handle(p[3], p[2]),
            cout: None,
        });
    }
    let mut shape = ide_model::Shape::default();
    let pen = ide_geom::xfl::Pen {
        paint: ide_geom::xfl::Paint::solid(color),
        weight: ide_geom::xfl::HAIRLINE_WEIGHT,
        caps: None,
        joints: None,
        style: None,
        more: ide_geom::xfl::PenMore {
            hairline: true,
            ..Default::default()
        },
    };
    let stroke = ide_geom::xfl::stroke_style(&mut shape, &pen);
    let map = ide_geom::pen::shape(&anchors, false, 10.0, 0, stroke);
    ide_geom::xfl::store(&mut shape, &map);
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Legacy 5.5's re-timing: 0 → (51.7241, 150) at 5 (made roving) → (300, 0) at 29 becomes the
    /// key at 10.254 with handles ±3.418 and ±6.249.
    #[test]
    fn roving_keys_retimed_as_legacy() {
        let k = |t: f64, v: f64, roving: bool| Key {
            t,
            v,
            prev: (0.0, v),
            next: (0.0, v),
            roving,
        };
        let mut xs = vec![
            k(0.0, 0.0, false),
            k(5.0, 51.7241, true),
            k(29.0, 300.0, false),
        ];
        let mut ys = vec![k(0.0, 0.0, false), k(5.0, 150.0, true), k(29.0, 0.0, false)];
        retime(&mut xs, &mut ys);
        let ms = |v: f64| (v * 1000.0).round();
        assert_eq!(ms(xs[1].t), 10254.0);
        assert_eq!(ms(ys[1].t), 10254.0);
        assert_eq!((ms(xs[0].next.0), ms(xs[1].prev.0)), (3418.0, -3418.0));
        assert_eq!((ms(xs[1].next.0), ms(xs[2].prev.0)), (6249.0, -6249.0));
    }

    #[test]
    fn bending_moves_the_grabbed_point() {
        let seg = Segment {
            from: 0,
            to: 29,
            points: [(0.0, 0.0), (0.0, 0.0), (300.0, 0.0), (300.0, 0.0)],
        };
        let u = 0.5;
        let k = 1.0 / (3.0 * (1.0 - u) * u);
        let mut bent = seg;
        bent.points[1].1 += 40.0 * k;
        bent.points[2].1 += 40.0 * k;
        let (a, b) = (seg.eval(u), bent.eval(u));
        assert!((b.1 - a.1 - 40.0).abs() < 1e-9 && (b.0 - a.0).abs() < 1e-9);
    }
}
