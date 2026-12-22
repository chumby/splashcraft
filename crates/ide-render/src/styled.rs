//! Dashed and dotted strokes as legacy 5.5 draws and publishes them: a styled stroke becomes
//! ordinary geometry.
//!
//! - **Dashed** (`dash1`, `dash2`: dash and gap in pixels): solid stroke pieces in the
//!   stroke's own line style. The pattern runs back from the end of each path (a full dash
//!   there, the remainder at its start), continuing round its corners; each piece is drawn
//!   end to start.
//! - **Dotted** (`dotSpace`): round dots, the stroke's weight across, filled in its colour,
//!   their centres `weight + dotSpace` pixels apart from the end of each path back.
//!
//! - **Ragged**, **stipple** and **hatched**:
//!   legacy 5.5 draws them with its own repeatable random numbers, which aren't reproduced;
//!   SplashCraft draws them with the same structure and sizes (see [`ragged`], [`stipple`],
//!   [`hatched`]), random numbers seeded from the path, so a stroke looks the same each time
//!   it is drawn or published.
//!
//! A path is a run of joined segments within one `<Edge>`; a move elsewhere starts another.

use ide_xfl::edges::Cmd;

/// A point in twips.
pub type P = (f64, f64);

/// One segment of a path, in twips.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Line(P, P),
    Curve(P, P, P),
}

impl Seg {
    fn start(&self) -> P {
        match *self {
            Seg::Line(a, _) | Seg::Curve(a, _, _) => a,
        }
    }

    fn reversed(&self) -> Seg {
        match *self {
            Seg::Line(a, b) => Seg::Line(b, a),
            Seg::Curve(a, c, b) => Seg::Curve(b, c, a),
        }
    }

    fn at(&self, t: f64) -> P {
        match *self {
            Seg::Line(a, b) => (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t),
            Seg::Curve(a, c, b) => {
                let u = 1.0 - t;
                (
                    u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                    u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
                )
            }
        }
    }

    /// The part from `t0` to `t1`.
    fn part(&self, t0: f64, t1: f64) -> Seg {
        match *self {
            Seg::Line(..) => Seg::Line(self.at(t0), self.at(t1)),
            Seg::Curve(a, c, b) => {
                let w0 = (1.0 - t0) * (1.0 - t1);
                let w1 = (1.0 - t0) * t1 + t0 * (1.0 - t1);
                let w2 = t0 * t1;
                let ctrl = (
                    w0 * a.0 + w1 * c.0 + w2 * b.0,
                    w0 * a.1 + w1 * c.1 + w2 * b.1,
                );
                Seg::Curve(self.at(t0), ctrl, self.at(t1))
            }
        }
    }

    /// Cumulative lengths along the segment, at `N` even steps of `t`.
    fn lengths(&self) -> Vec<f64> {
        const N: usize = 32;
        let mut out = Vec::with_capacity(N + 1);
        let mut len = 0.0;
        let mut prev = self.start();
        out.push(0.0);
        for i in 1..=N {
            let p = self.at(i as f64 / N as f64);
            len += ((p.0 - prev.0).powi(2) + (p.1 - prev.1).powi(2)).sqrt();
            out.push(len);
            prev = p;
        }
        out
    }
}

/// `t` at arc length `s` along a segment, from its cumulative `lengths`.
fn t_at(lengths: &[f64], s: f64) -> f64 {
    let n = lengths.len() - 1;
    if s <= 0.0 {
        return 0.0;
    }
    for i in 1..=n {
        if lengths[i] >= s {
            let span = lengths[i] - lengths[i - 1];
            let f = if span > 0.0 {
                (s - lengths[i - 1]) / span
            } else {
                0.0
            };
            return (i as f64 - 1.0 + f) / n as f64;
        }
    }
    1.0
}

/// The paths an edge's commands draw (coordinates 1/256 twip), in twips.
pub fn paths(cmds: &[Cmd]) -> Vec<Vec<Seg>> {
    let tw = |p: ide_xfl::edges::Point| (f64::from(p.x.0) / 256.0, f64::from(p.y.0) / 256.0);
    let mut out: Vec<Vec<Seg>> = Vec::new();
    let mut pen: Option<P> = None;
    let mut cur: Vec<Seg> = Vec::new();
    for c in cmds {
        match *c {
            Cmd::Move(p) => {
                let p = tw(p);
                if pen != Some(p) && !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                pen = Some(p);
            }
            Cmd::Line(p) => {
                let a = pen.unwrap_or((0.0, 0.0));
                let b = tw(p);
                cur.push(Seg::Line(a, b));
                pen = Some(b);
            }
            Cmd::Curve(c, p) => {
                let a = pen.unwrap_or((0.0, 0.0));
                let b = tw(p);
                cur.push(Seg::Curve(a, tw(c), b));
                pen = Some(b);
            }
            Cmd::Select(_) => {}
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A path walked from its end back to its start.
fn backwards(path: &[Seg]) -> Vec<Seg> {
    path.iter().rev().map(Seg::reversed).collect()
}

/// The dashes of a path (`dash` and `gap` in twips), each a run of joined segments.
pub fn dashes(path: &[Seg], dash: f64, gap: f64) -> Vec<Vec<Seg>> {
    let mut out = Vec::new();
    if dash <= 0.0 {
        return out;
    }
    let period = dash + gap.max(0.0);
    let mut cur: Vec<Seg> = Vec::new();
    // Distance walked along the pattern.
    let mut walked: f64 = 0.0;
    for seg in backwards(path) {
        let lengths = seg.lengths();
        let len = *lengths.last().unwrap_or(&0.0);
        let mut s = 0.0;
        while s < len - 1e-9 {
            let phase = walked.rem_euclid(period);
            let on = phase < dash - 1e-9;
            let left = if on { dash - phase } else { period - phase };
            let step = left.min(len - s);
            if on {
                let (t0, t1) = (t_at(&lengths, s), t_at(&lengths, s + step));
                cur.push(seg.part(t0, t1));
            } else if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            s += step;
            walked += step;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The dot centres of a path (`step` twips apart), from its end back to just short of its
/// start.
pub fn dots(path: &[Seg], step: f64) -> Vec<P> {
    let mut out = Vec::new();
    if step <= 0.0 {
        return out;
    }
    let mut next = 0.0;
    let mut walked = 0.0;
    for seg in backwards(path) {
        let lengths = seg.lengths();
        let len = *lengths.last().unwrap_or(&0.0);
        // Up to the path's start, not on it (legacy 5.5: 40 dots on a 200-pixel line, 5 apart).
        while next < walked + len - 1e-6 {
            out.push(seg.at(t_at(&lengths, next - walked)));
            next += step;
        }
        walked += len;
    }
    out
}

/// A circle of radius `r` about `c` as legacy 5.5 draws a dot: eight curves from the upper-right
/// diagonal clockwise.
pub fn circle(c: P, r: f64) -> Vec<Seg> {
    let d = r * std::f64::consts::FRAC_1_SQRT_2;
    let k = r * (std::f64::consts::PI / 8.0).tan();
    let pts = [
        (d, -d),
        (r, 0.0),
        (d, d),
        (0.0, r),
        (-d, d),
        (-r, 0.0),
        (-d, -d),
        (0.0, -r),
    ];
    // Each curve's control: where the tangents at its ends meet.
    let ctrl = [
        (r, -k),
        (r, k),
        (k, r),
        (-k, r),
        (-r, k),
        (-r, -k),
        (-k, -r),
        (k, -r),
    ];
    (0..8)
        .map(|i| {
            let a = pts[i];
            let b = pts[(i + 1) % 8];
            let q = ctrl[i];
            Seg::Curve(
                (c.0 + a.0, c.1 + a.1),
                (c.0 + q.0, c.1 + q.1),
                (c.0 + b.0, c.1 + b.1),
            )
        })
        .collect()
}

/// A small repeatable random number source (SplitMix64).
struct Rng(u64);

impl Rng {
    /// Seeded from a path's points, so the same path always gets the same numbers.
    fn of(path: &[Seg]) -> Rng {
        let mut h: u64 = 0x9E37_79B9_7F4A_7C15;
        for s in path {
            for p in [s.start(), s.at(1.0)] {
                for v in [p.0, p.1] {
                    h = (h ^ (v.round() as i64 as u64)).wrapping_mul(0x0100_0000_01B3);
                    h = h.rotate_left(17);
                }
            }
        }
        Rng(h)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in [-a, a].
    fn spread(&mut self, a: f64) -> f64 {
        (self.unit() * 2.0 - 1.0) * a
    }

    /// Uniform in `lo..=hi`.
    fn int(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % u64::from(hi - lo + 1)) as u32
    }
}

/// A path walked by arc length: points and directions at distances along it.
struct Walk {
    segs: Vec<Seg>,
    lengths: Vec<Vec<f64>>,
    /// Where each segment starts along the path.
    starts: Vec<f64>,
    total: f64,
}

impl Walk {
    fn new(segs: Vec<Seg>) -> Walk {
        let lengths: Vec<Vec<f64>> = segs.iter().map(Seg::lengths).collect();
        let mut starts = Vec::with_capacity(segs.len());
        let mut total = 0.0;
        for l in &lengths {
            starts.push(total);
            total += l.last().copied().unwrap_or(0.0);
        }
        Walk {
            segs,
            lengths,
            starts,
            total,
        }
    }

    /// The point at distance `s` and the unit direction there.
    fn at(&self, s: f64) -> (P, P) {
        let s = s.clamp(0.0, self.total);
        let i = self
            .starts
            .iter()
            .rposition(|&a| a <= s)
            .unwrap_or(0)
            .min(self.segs.len().saturating_sub(1));
        let seg = &self.segs[i];
        let t = t_at(&self.lengths[i], s - self.starts[i]);
        let p = seg.at(t);
        let (a, b) = (seg.at((t - 1e-3).max(0.0)), seg.at((t + 1e-3).min(1.0)));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let n = dx.hypot(dy);
        let dir = if n > 1e-12 {
            (dx / n, dy / n)
        } else {
            (1.0, 0.0)
        };
        (p, dir)
    }

    /// The point `off` to the left of distance `s` (screen: y down).
    fn beside(&self, s: f64, off: f64) -> P {
        let (p, d) = self.at(s);
        (p.0 + d.1 * off, p.1 - d.0 * off)
    }
}

/// A ragged stroke's settings (`<RaggedStroke pattern waveHeight waveLength>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ragged {
    /// 0 solid, 1 simple, 2 random, 3 dotted, 4 random dotted, 5 triple dotted, 6 random
    /// triple dotted.
    pub pattern: u8,
    /// Wave height in weights: flat 0, wavy ½, very wavy 1, wild 1½.
    pub height: f64,
    /// Wave length in weights: very short 1, short 2, medium 4, long 6.
    pub length: f64,
}

impl Ragged {
    /// From the saved attributes (legacy 5.5's defaults: simple, wavy, short).
    pub fn of(attr: impl Fn(&str) -> Option<String>) -> Ragged {
        let pattern = match attr("pattern").as_deref() {
            Some("solid") => 0,
            Some("random") => 2,
            Some("dotted") => 3,
            Some("random dotted") => 4,
            Some("triple dotted") => 5,
            Some("random triple dotted") => 6,
            _ => 1,
        };
        let height = match attr("waveHeight").as_deref() {
            Some("flat") => 0.0,
            Some("very wavy") => 1.0,
            Some("wild") => 1.5,
            _ => 0.5,
        };
        let length = match attr("waveLength").as_deref() {
            Some("very short") => 1.0,
            Some("medium") => 4.0,
            Some("long") => 6.0,
            _ => 2.0,
        };
        Ragged {
            pattern,
            height,
            length,
        }
    }
}

/// A ragged stroke along `path` of weight `w` (twips), as legacy 5.5 builds one: from the path's
/// end back, pieces of whole waves (`length` weights each; 5–9 of them for the simple patterns,
/// 2–12 for the random ones, all of the path for solid) whose joints wander up to `height` weights
/// to either side, the pieces `w` + 4 twips apart. The dotted patterns put a dot (a 6-twip piece)
/// after each piece, the triple ones three, drawn thinner. Each piece comes with whether it is such
/// a dot of a triple pattern (drawn 0.875 of the weight).
pub fn ragged(path: &[Seg], w: f64, r: &Ragged) -> Vec<(Vec<Seg>, bool)> {
    let walk = Walk::new(backwards(path));
    let mut rng = Rng::of(path);
    let mut out = Vec::new();
    let seg = (r.length * w).max(1.0);
    let amp = r.height * w;
    let gap = w + 4.0;
    let random = matches!(r.pattern, 2 | 4 | 6);
    let dots = match r.pattern {
        3 | 4 => 1,
        5 | 6 => 3,
        _ => 0,
    };
    let mut s = 0.0;
    while s < walk.total - 1e-6 {
        let waves = match r.pattern {
            0 => u32::MAX,
            _ if random => rng.int(2, 12),
            _ => rng.int(5, 9),
        };
        let mut pts = vec![walk.beside(s, 0.0)];
        let mut k = 0;
        // The joints drift rather than jump (legacy 5.5's mostly stay within ⅔ of the height).
        let mut off: f64 = 0.0;
        while k < waves && s < walk.total - 1e-6 {
            s = (s + seg).min(walk.total);
            k += 1;
            let last = k == waves || s >= walk.total - 1e-6;
            off = (off * 0.5 + rng.spread(amp * 0.6)).clamp(-amp, amp);
            pts.push(walk.beside(s, if last { 0.0 } else { off }));
        }
        out.push((
            pts.windows(2).map(|p| Seg::Line(p[0], p[1])).collect(),
            false,
        ));
        for _ in 0..dots {
            s += gap;
            if s + 6.0 > walk.total {
                break;
            }
            out.push((
                vec![Seg::Line(walk.beside(s, 0.0), walk.beside(s + 6.0, 0.0))],
                dots == 3,
            ));
            s += 6.0;
        }
        s += gap;
    }
    out
}

/// A stipple stroke's settings (`<StippleStroke dotSize variation density>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stipple {
    /// The dots' usual diameter (twips): tiny 15, small 26, medium 40, large 54.
    pub size: f64,
    /// How far sizes stray (fraction): one size 0.06, small variation 0.15, varied sizes 0.3;
    /// random sizes (`None`) 0.5–1.5 of `size`.
    pub variation: Option<f64>,
    /// Distance between dots along the path (twips): very dense 18, dense 28, sparse 50,
    /// very sparse 66.
    pub spacing: f64,
}

impl Stipple {
    /// From the saved attributes (legacy 5.5's defaults: small, varied sizes, sparse).
    pub fn of(attr: impl Fn(&str) -> Option<String>) -> Stipple {
        let size = match attr("dotSize").as_deref() {
            Some("tiny") => 15.0,
            Some("medium") => 40.0,
            Some("large") => 54.0,
            _ => 26.0,
        };
        let variation = match attr("variation").as_deref() {
            Some("one size") => Some(0.06),
            Some("small variation") => Some(0.15),
            Some("random sizes") => None,
            _ => Some(0.3),
        };
        let spacing = match attr("density").as_deref() {
            Some("very dense") => 18.0,
            Some("dense") => 28.0,
            Some("very sparse") => 66.0,
            _ => 50.0,
        };
        Stipple {
            size,
            variation,
            spacing,
        }
    }
}

/// A stipple stroke along `path` of weight `w` (twips), as legacy 5.5 builds one: round dots about
/// `spacing` apart along the path, each within half the weight of it to either side; their sizes
/// don't follow the weight. Centres and radii (twips).
pub fn stipple(path: &[Seg], w: f64, st: &Stipple) -> Vec<(P, f64)> {
    let walk = Walk::new(backwards(path));
    let mut rng = Rng::of(path);
    let mut out = Vec::new();
    let mut s = rng.unit() * st.spacing * 0.5;
    while s < walk.total {
        let k = match st.variation {
            Some(v) => 1.0 + rng.spread(v),
            None => 0.5 + rng.unit(),
        };
        out.push((walk.beside(s, rng.spread(w / 2.0)), st.size * k / 2.0));
        s += st.spacing * (0.5 + rng.unit());
    }
    out
}

/// A hatched stroke's settings (`<HatchedStroke hatchThickness space jiggle rotate curve
/// length>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hatched {
    /// The hatches' line width (twips): hairline 1, thin 2, medium 5, thick 7.
    pub thickness: f64,
    /// Distance between hatches (twips): very close 20, close 30, distant 40, very
    /// distant 80.
    pub space: f64,
    /// How far each strays along the path (twips): none 0, bounce 3, loose 6, wild 9.
    pub jiggle: f64,
    /// How far each turns from square (degrees): none 0, slight 9, medium 30, free 90.
    pub rotate: f64,
    /// How far each bows, at most (fraction of its length): straight 0, slight 0.1,
    /// medium 0.25, very curved 0.375.
    pub curve: f64,
    /// How far lengths stray (fraction): equal 0, slight 0.1, medium 0.25, random 0.4.
    pub length: f64,
}

impl Hatched {
    /// From the saved attributes (legacy 5.5's defaults: hairline, very distant, none, none,
    /// straight, equal).
    pub fn of(attr: impl Fn(&str) -> Option<String>) -> Hatched {
        let pick = |k: &str, names: &[&str], vals: &[f64], d: f64| {
            attr(k)
                .and_then(|v| names.iter().position(|n| *n == v))
                .map_or(d, |i| vals[i])
        };
        Hatched {
            thickness: pick(
                "hatchThickness",
                &["hairline", "thin", "medium", "thick"],
                &[1.0, 2.0, 5.0, 7.0],
                1.0,
            ),
            space: pick(
                "space",
                &["very close", "close", "distant", "very distant"],
                &[20.0, 30.0, 40.0, 80.0],
                80.0,
            ),
            jiggle: pick(
                "jiggle",
                &["none", "bounce", "loose", "wild"],
                &[0.0, 3.0, 6.0, 9.0],
                0.0,
            ),
            rotate: pick(
                "rotate",
                &["none", "slight", "medium", "free"],
                &[0.0, 9.0, 30.0, 90.0],
                0.0,
            ),
            curve: pick(
                "curve",
                &["straight", "slight curve", "medium curve", "very curved"],
                &[0.0, 0.1, 0.25, 0.375],
                0.0,
            ),
            length: pick(
                "length",
                &["equal", "slight variation", "medium variation", "random"],
                &[0.0, 0.1, 0.25, 0.4],
                0.0,
            ),
        }
    }
}

/// A hatched stroke along `path` of weight `w` (twips), as legacy 5.5 builds one: short strokes the
/// weight long across the path, `space` apart from its end back to just short of its start, each
/// moved, turned, bowed and lengthened at random as the settings allow.
pub fn hatched(path: &[Seg], w: f64, h: &Hatched) -> Vec<Seg> {
    let walk = Walk::new(backwards(path));
    let mut rng = Rng::of(path);
    let mut out = Vec::new();
    let mut s = 0.0;
    while s < walk.total - 1e-6 {
        let at = (s + rng.spread(h.jiggle)).clamp(0.0, walk.total);
        let (p, d) = walk.at(at);
        let len = w * (1.0 + rng.spread(h.length));
        let turn = rng.spread(h.rotate).to_radians();
        // Across the path (from its left to its right as walked back: top to bottom on a line drawn
        // left to right, as legacy 5.5's), turned.
        let n = (d.1, -d.0);
        let (c, sn) = (turn.cos(), turn.sin());
        let v = (n.0 * c - n.1 * sn, n.0 * sn + n.1 * c);
        let a = (p.0 - v.0 * len / 2.0, p.1 - v.1 * len / 2.0);
        let b = (p.0 + v.0 * len / 2.0, p.1 + v.1 * len / 2.0);
        let bow = rng.spread(h.curve) * len * 2.0;
        out.push(if bow.abs() < 0.5 {
            Seg::Line(a, b)
        } else {
            Seg::Curve(a, (p.0 - v.1 * bow, p.1 + v.0 * bow), b)
        });
        s += h.space;
    }
    out
}

/// The outlines of round dots (centres and radii, twips), overlapping ones merged into one
/// area: each outline with its inside on its right (clockwise on screen).
pub fn union_of_dots(dots: &[(P, f64)]) -> Vec<Vec<Seg>> {
    // Groups of dots that touch, by union-find.
    let n = dots.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    // Dots in order along the path: only near neighbours can touch.
    for i in 0..n {
        for j in i + 1..n.min(i + 64) {
            let ((a, ra), (b, rb)) = (dots[i], dots[j]);
            if (a.0 - b.0).hypot(a.1 - b.1) < ra + rb {
                let (x, y) = (root(&mut parent, i), root(&mut parent, j));
                parent[x] = y;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..n {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    let k = ide_geom::seg::PER_TWIP as f64;
    let pt = |p: P| ide_geom::seg::Pt::new((p.0 * k).round() as i64, (p.1 * k).round() as i64);
    let back = |p: ide_geom::seg::Pt| (p.x as f64 / k, p.y as f64 / k);
    let mut out = Vec::new();
    for members in groups.values() {
        if let [one] = members[..] {
            out.push(circle(dots[one].0, dots[one].1));
            continue;
        }
        let mut edges = Vec::new();
        for &i in members {
            for s in circle(dots[i].0, dots[i].1) {
                if let Seg::Curve(a, c, b) = s {
                    edges.push(ide_geom::Edge {
                        seg: ide_geom::Seg {
                            from: pt(a),
                            ctrl: Some(pt(c)),
                            to: pt(b),
                        },
                        fill0: 0,
                        fill1: 0,
                        stroke: 0,
                    });
                }
            }
        }
        let inside = |q: (f64, f64)| {
            let q = (q.0 / k, q.1 / k);
            members
                .iter()
                .any(|&i| (q.0 - dots[i].0.0).hypot(q.1 - dots[i].0.1) <= dots[i].1)
        };
        let m = ide_geom::ops::fill_arrangement(&edges, inside, 1);
        for e in &m.edges {
            // The fill on the right: forwards when it is fill1.
            let (a, c, b) = if e.fill1 != 0 {
                (e.seg.from, e.seg.ctrl, e.seg.to)
            } else {
                (e.seg.to, e.seg.ctrl, e.seg.from)
            };
            out.push(vec![match c {
                Some(c) => Seg::Curve(back(a), back(c), back(b)),
                None => Seg::Line(back(a), back(b)),
            }]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_run_back_from_the_end() {
        // Legacy 5.5's 6/3 dashes on a 200-pixel line drawn left to right (probe).
        let line = [Seg::Line((400.0, 0.0), (4400.0, 0.0))];
        let d = dashes(&line, 120.0, 60.0);
        assert_eq!(d.len(), 23);
        assert_eq!(d[0], vec![Seg::Line((4400.0, 0.0), (4280.0, 0.0))]);
        assert_eq!(d[22], vec![Seg::Line((440.0, 0.0), (400.0, 0.0))]);
    }

    #[test]
    fn dashes_turn_corners() {
        let path = [
            Seg::Line((0.0, 0.0), (100.0, 0.0)),
            Seg::Line((100.0, 0.0), (100.0, 100.0)),
        ];
        // From (100, 100) back: 0–150 is the first dash, round the corner.
        let d = dashes(&path, 150.0, 30.0);
        assert_eq!(
            d[0],
            vec![
                Seg::Line((100.0, 100.0), (100.0, 0.0)),
                Seg::Line((100.0, 0.0), (50.0, 0.0))
            ]
        );
    }

    /// The probe's 400-pixel line, drawn left to right.
    const LINE: [Seg; 1] = [Seg::Line((1000.0, 600.0), (9000.0, 600.0))];

    fn defaults<T>(of: impl Fn(&dyn Fn(&str) -> Option<String>) -> T) -> T {
        of(&|_: &str| None)
    }

    #[test]
    fn hatches_as_legacy() {
        // Defaults at weight 2: 100 hatches 80 twips apart from the end back, the last at 1080,
        // each 40 twips across from top to bottom (legacy 5.5's exactly).
        let h = defaults(|a| Hatched::of(a));
        let got = hatched(&LINE, 40.0, &h);
        assert_eq!(got.len(), 100);
        assert_eq!(got[0], Seg::Line((9000.0, 580.0), (9000.0, 620.0)));
        assert_eq!(got[99], Seg::Line((1080.0, 580.0), (1080.0, 620.0)));
        // Very close: 20 apart (400 of them).
        let close = Hatched::of(|k| (k == "space").then(|| "very close".to_owned()));
        assert_eq!(hatched(&LINE, 40.0, &close).len(), 400);
    }

    #[test]
    fn ragged_as_legacy() {
        // Simple, wavy, short at weight 2: pieces of 5–9 waves of 80 twips, from the end
        // back, 44 twips apart, ends on the line, joints within a weight of it.
        let r = defaults(|a| Ragged::of(a));
        let got = ragged(&LINE, 40.0, &r);
        assert!((10..=20).contains(&got.len()), "{}", got.len());
        let ends: Vec<(P, P)> = got
            .iter()
            .map(|(p, _)| (p[0].start(), p.last().unwrap().at(1.0)))
            .collect();
        assert_eq!(ends[0].0, (9000.0, 600.0));
        for w in ends.windows(2) {
            assert!((w[0].1.0 - w[1].0.0 - 44.0).abs() < 1e-6);
        }
        for (piece, dot) in &got[..got.len() - 1] {
            assert!(!dot && (5..=9).contains(&piece.len()));
            for s in piece {
                assert!((s.at(1.0).1 - 600.0).abs() <= 20.0);
            }
        }
        // Triple dotted: three thin dots after each piece.
        let t = Ragged::of(|k| (k == "pattern").then(|| "triple dotted".to_owned()));
        let got = ragged(&LINE, 40.0, &t);
        assert!(!got[0].1 && got[1].1 && got[2].1 && got[3].1 && !got[4].1);
        // The same path gives the same stroke.
        assert_eq!(got, ragged(&LINE, 40.0, &t));
    }

    #[test]
    fn stipple_as_legacy() {
        // Small, varied sizes, sparse: about 160 dots on 400 pixels (legacy 5.5: about 10.7 twips²
        // of ink a twip), within half the weight of the line.
        let st = defaults(|a| Stipple::of(a));
        let got = stipple(&LINE, 40.0, &st);
        assert!((130..=190).contains(&got.len()), "{}", got.len());
        assert!(got.iter().all(|(c, _)| (c.1 - 600.0).abs() <= 20.0));
        let ink: f64 = got
            .iter()
            .map(|(_, r)| std::f64::consts::PI * r * r)
            .sum::<f64>()
            / 8000.0;
        assert!((9.0..=13.0).contains(&ink), "{ink}");
    }

    #[test]
    fn dot_union() {
        // Two overlapping dots and one apart: one merged outline (no edges inside the
        // overlap) and one circle.
        let got = union_of_dots(&[
            ((0.0, 0.0), 10.0),
            ((12.0, 0.0), 10.0),
            ((100.0, 0.0), 10.0),
        ]);
        let far: Vec<_> = got.iter().filter(|p| p[0].start().0 > 50.0).collect();
        assert_eq!(far.len(), 1);
        assert_eq!(far[0].len(), 8);
        for p in got.iter().filter(|p| p[0].start().0 < 50.0) {
            for s in p {
                let q = s.at(0.5);
                let d = q.0.hypot(q.1).min((q.0 - 12.0).hypot(q.1));
                assert!(d > 9.0, "an edge inside the overlap at {q:?}");
            }
        }
    }

    #[test]
    fn dots_from_the_end() {
        let line = [Seg::Line((400.0, 0.0), (4400.0, 0.0))];
        let d = dots(&line, 100.0);
        assert_eq!(d.len(), 40);
        assert_eq!((d[0], d[39]), ((4400.0, 0.0), (500.0, 0.0)));
    }
}
