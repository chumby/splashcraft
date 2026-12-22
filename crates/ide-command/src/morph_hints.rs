//! Shape hints: how legacy 5.5 pairs a shape tween's two outlines when the tween's keyframe has
//! hints (hinted morphs it computed from its own keyframes, h1–h10, all within 2 twips here but
//! h3's circle, within 5).
//!
//! - A hint is a point on the start outline (A) and one on the end outline (B), each taken as
//!   its arc-length position along the outline (its nearest point), from the outline's own
//!   start.
//! - One hint: the outlines' starts correspond, and the hint; a hint on A's start counts at
//!   A's end. B is walked forwards.
//! - Several hints: ordered along A; B is walked backwards when the last hint's position on B
//!   is before the first's. Both outlines then start at the first hint, and the hints'
//!   positions along A and along B, each sorted, correspond in order (their keys don't
//!   matter: hints out of order along B pair other points, as legacy 5.5 does).
//! - Between corresponding points the two pieces are matched by length: every vertex of one
//!   splits the other at the same fraction of its piece. A piece of A of no length becomes
//!   one straight line on B.

type F = (f64, f64);

/// A curve from `a` through control `c` to `b` (a line has its midpoint as control).
#[derive(Clone, Copy, Debug)]
struct Seg {
    a: F,
    c: F,
    b: F,
    line: bool,
}

fn dist(p: F, q: F) -> f64 {
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

fn lerp(p: F, q: F, t: f64) -> F {
    (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
}

impl Seg {
    fn at(&self, t: f64) -> F {
        if self.line {
            return lerp(self.a, self.b, t);
        }
        lerp(lerp(self.a, self.c, t), lerp(self.c, self.b, t), t)
    }

    /// Length from the start to parameter `t`.
    fn len_to(&self, t: f64) -> f64 {
        if self.line {
            return dist(self.a, self.b) * t;
        }
        const N: usize = 256;
        let mut l = 0.0;
        let mut prev = self.a;
        for i in 1..=N {
            let q = self.at(t * i as f64 / N as f64);
            l += dist(prev, q);
            prev = q;
        }
        l
    }

    fn len(&self) -> f64 {
        self.len_to(1.0)
    }

    /// The parameter `s` along the curve.
    fn t_at(&self, s: f64) -> f64 {
        let total = self.len();
        if total <= 0.0 {
            return 0.0;
        }
        if self.line {
            return (s / total).clamp(0.0, 1.0);
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 {
            let m = (lo + hi) / 2.0;
            if self.len_to(m) < s {
                lo = m;
            } else {
                hi = m;
            }
        }
        (lo + hi) / 2.0
    }

    fn split(&self, t: f64) -> (Seg, Seg) {
        if self.line {
            let m = lerp(self.a, self.b, t);
            return (Seg::line(self.a, m), Seg::line(m, self.b));
        }
        let c1 = lerp(self.a, self.c, t);
        let c2 = lerp(self.c, self.b, t);
        let m = lerp(c1, c2, t);
        (
            Seg {
                a: self.a,
                c: c1,
                b: m,
                line: false,
            },
            Seg {
                a: m,
                c: c2,
                b: self.b,
                line: false,
            },
        )
    }

    fn line(a: F, b: F) -> Seg {
        Seg {
            a,
            c: lerp(a, b, 0.5),
            b,
            line: true,
        }
    }

    fn reversed(&self) -> Seg {
        Seg {
            a: self.b,
            c: self.c,
            b: self.a,
            line: self.line,
        }
    }

    /// The parameter of the point nearest `p`.
    fn nearest(&self, p: F) -> (f64, f64) {
        if self.line {
            let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((p.0 - self.a.0) * dx + (p.1 - self.a.1) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return (dist(self.at(t), p), t);
        }
        let mut best = (f64::MAX, 0.0);
        for i in 0..=200 {
            let t = i as f64 / 200.0;
            let d = dist(self.at(t), p);
            if d < best.0 - 1e-9 {
                best = (d, t);
            }
        }
        best
    }
}

/// A closed outline as curves (each starting where the last ended).
type Path = Vec<Seg>;

fn total(p: &Path) -> f64 {
    p.iter().map(Seg::len).sum()
}

/// The arc-length position of the point of `p` nearest `q`, and the distance.
fn position(p: &Path, q: F) -> (f64, f64) {
    let mut best = (f64::MAX, 0.0);
    let mut acc = 0.0;
    for s in p {
        let (d, t) = s.nearest(q);
        if d < best.0 - 1e-9 {
            best = (d, acc + s.len_to(t));
        }
        acc += s.len();
    }
    (best.1, best.0)
}

/// The outline started at position `s`.
fn rotate(p: &Path, s: f64) -> Path {
    let mut acc = 0.0;
    for (i, seg) in p.iter().enumerate() {
        let l = seg.len();
        if acc + l > s + 1e-6 {
            let mut out = Vec::with_capacity(p.len() + 1);
            if s - acc > 1e-6 {
                let (x, y) = seg.split(seg.t_at(s - acc));
                out.push(y);
                out.extend_from_slice(&p[i + 1..]);
                out.extend_from_slice(&p[..i]);
                out.push(x);
            } else {
                out.extend_from_slice(&p[i..]);
                out.extend_from_slice(&p[..i]);
            }
            return out;
        }
        acc += l;
    }
    p.clone()
}

fn reversed(p: &Path) -> Path {
    p.iter().rev().map(Seg::reversed).collect()
}

/// The curves between positions `s0` and `s1` (slivers under half a twip left out).
fn cut(p: &Path, s0: f64, s1: f64) -> Path {
    let mut out = Vec::new();
    let mut acc = 0.0;
    for seg in p {
        let l = seg.len();
        let (a, b) = (acc, acc + l);
        acc = b;
        let (lo, hi) = (a.max(s0), b.min(s1));
        if hi - lo < 1.0 {
            continue;
        }
        let mut cur = *seg;
        if hi < b - 1e-6 {
            cur = cur.split(cur.t_at(hi - a)).0;
        }
        if lo > a + 1e-6 {
            cur = cur.split(cur.t_at(lo - a)).1;
        }
        out.push(cur);
    }
    out
}

/// Two pieces split so their vertices fall at the same fractions of their lengths.
fn matched(pa: &Path, pb: &Path) -> Vec<(Seg, Seg)> {
    let (la, lb) = (total(pa), total(pb));
    let fractions = |p: &Path, l: f64| -> Vec<f64> {
        let mut acc = 0.0;
        let mut v = Vec::new();
        for s in &p[..p.len().saturating_sub(1)] {
            acc += s.len();
            v.push(acc / l);
        }
        v
    };
    let mut all = fractions(pa, la);
    all.extend(fractions(pb, lb));
    all.sort_by(f64::total_cmp);
    let mut fr: Vec<f64> = Vec::new();
    for x in all {
        if fr.last().is_none_or(|&l| x - l > 1e-9) {
            fr.push(x);
        }
    }
    let pieces = |p: &Path, l: f64| -> Vec<Seg> {
        let mut bounds = vec![0.0];
        bounds.extend(fr.iter().map(|f| f * l));
        bounds.push(l);
        bounds
            .windows(2)
            .filter_map(|w| {
                cut(p, w[0], w[1])
                    .into_iter()
                    .max_by(|x, y| x.len().total_cmp(&y.len()))
            })
            .collect()
    };
    pieces(pa, la).into_iter().zip(pieces(pb, lb)).collect()
}

/// The two outlines (start, curves as (control, anchor, is a line)) paired with `hints`
/// ((point on A, point on B), in twips); `None` when an outline is empty.
pub(crate) type Curves = ((i64, i64), Vec<((i64, i64), (i64, i64), bool)>);

/// A hint: its point on the start outline and on the end one (twips).
pub(crate) type HintPair = ((i64, i64), (i64, i64));

pub(crate) fn hinted(a: &Curves, b: &Curves, hints: &[HintPair]) -> Option<(Curves, Curves)> {
    let path = |c: &Curves| -> Path {
        let mut from = (c.0.0 as f64, c.0.1 as f64);
        c.1.iter()
            .map(|&(ctrl, to, line)| {
                let to = (to.0 as f64, to.1 as f64);
                let s = Seg {
                    a: from,
                    c: (ctrl.0 as f64, ctrl.1 as f64),
                    b: to,
                    line,
                };
                from = to;
                s
            })
            .collect()
    };
    let (pa, pb) = (path(a), path(b));
    if pa.is_empty() || pb.is_empty() {
        return None;
    }
    let (la, lb) = (total(&pa), total(&pb));
    let f = |p: (i64, i64)| (p.0 as f64, p.1 as f64);
    // A position within a twip of the outline's end is its start (a hint on the start vertex
    // of a shape whose edges sit on half twips: corpus MoonPhases).
    let wrap = |s: f64, l: f64| if s > l - 1.0 { 0.0 } else { s };
    let mut hs: Vec<(f64, f64)> = hints
        .iter()
        .map(|&(x, y)| {
            (
                wrap(position(&pa, f(x)).0, la),
                wrap(position(&pb, f(y)).0, lb),
            )
        })
        .collect();
    let (a0, b0, corr) = if hs.is_empty() {
        // No hints: the outlines' starts correspond.
        (pa, pb, vec![(0.0, 0.0), (la, lb)])
    } else if hs.len() == 1 {
        let (mut sa, sb) = hs[0];
        if sa < 1e-6 {
            sa = la;
        }
        (pa, pb, vec![(0.0, 0.0), (sa, sb), (la, lb)])
    } else {
        hs.sort_by(|x, y| x.0.total_cmp(&y.0));
        let backwards = hs[hs.len() - 1].1 < hs[0].1;
        let (bp, bpos): (Path, Vec<f64>) = if backwards {
            (
                reversed(&pb),
                hs.iter().map(|h| (lb - h.1).rem_euclid(lb)).collect(),
            )
        } else {
            (pb, hs.iter().map(|h| h.1).collect())
        };
        let a0 = rotate(&pa, hs[0].0);
        let b0 = rotate(&bp, bpos[0]);
        let mut ap: Vec<f64> = hs.iter().map(|h| (h.0 - hs[0].0).rem_euclid(la)).collect();
        let mut bq: Vec<f64> = bpos.iter().map(|x| (x - bpos[0]).rem_euclid(lb)).collect();
        ap.sort_by(f64::total_cmp);
        bq.sort_by(f64::total_cmp);
        let mut corr: Vec<(f64, f64)> = ap.into_iter().zip(bq).collect();
        corr.push((la, lb));
        (a0, b0, corr)
    };
    let mut pairs: Vec<(Seg, Seg)> = Vec::new();
    for w in corr.windows(2) {
        let ca = cut(&a0, w[0].0, w[1].0);
        let cb = cut(&b0, w[0].1, w[1].1);
        match (ca.is_empty(), cb.is_empty()) {
            (true, true) => {}
            (true, false) => {
                // A stays at its point; B goes straight to the piece's end.
                let p = pairs.last().map_or(a0[0].a, |l| l.0.b);
                let (s, e) = (cb[0].a, cb[cb.len() - 1].b);
                pairs.push((Seg::line(p, p), Seg::line(s, e)));
            }
            (false, true) => {
                let p = pairs.last().map_or(b0[0].a, |l| l.1.b);
                for s in ca {
                    pairs.push((s, Seg::line(p, p)));
                }
            }
            (false, false) => pairs.extend(matched(&ca, &cb)),
        }
    }
    // Halves round up, as legacy 5.5 stores them (-0.5 is 0).
    let r = |p: F| ((p.0 + 0.5).floor() as i64, (p.1 + 0.5).floor() as i64);
    let out = |start: F, segs: Vec<Seg>| -> Curves {
        (
            r(start),
            segs.iter().map(|s| (r(s.c), r(s.b), s.line)).collect(),
        )
    };
    let (sa, sb) = (a0[0].a, b0[0].a);
    Some((
        out(sa, pairs.iter().map(|p| p.0).collect()),
        out(sb, pairs.iter().map(|p| p.1).collect()),
    ))
}

/// How far `q` is from outline `c` (twips).
pub(crate) fn distance(c: &Curves, q: (i64, i64)) -> f64 {
    let mut from = (c.0.0 as f64, c.0.1 as f64);
    let path: Path =
        c.1.iter()
            .map(|&(ctrl, to, line)| {
                let to = (to.0 as f64, to.1 as f64);
                let s = Seg {
                    a: from,
                    c: (ctrl.0 as f64, ctrl.1 as f64),
                    b: to,
                    line,
                };
                from = to;
                s
            })
            .collect();
    if path.is_empty() {
        return dist(from, (q.0 as f64, q.1 as f64));
    }
    position(&path, (q.0 as f64, q.1 as f64)).1
}
