//! Motion tweens (legacy 4 and later: "motion objects"): the `<AnimationCore>` a span's frame keeps
//! in `<motionObjectXML>`, and the instance it shows at a frame, as legacy 5.5 publishes it.
//!
//! What legacy 5.5 does:
//! - A property (`Motion_X`, `Rotation_Z`, `Scale_X`, `Alpha_Amount`, `Blur_BlurX`, …) has
//!   keyframes at `timevalue` (1000 per frame) with a value (`anchor`'s second number) and
//!   Bézier handles: `next` and `previous` are a time offset from the keyframe and an
//!   absolute value. Between keyframes the value follows the cubic through the anchors and
//!   handles in (time, value); before the first and after the last it holds.
//! - `Motion_X` and `Motion_Y` (offsets of the transformation point, pixels) together make
//!   the motion path: between keyframes pinned in time (not `roving`) the instance moves
//!   along it at constant speed (v_bez_t, v_bez_v).
//! - The other transform properties are absolute: the span's instance matrix, decomposed
//!   into scales and skews (as the Transform panel shows them), is what they start from;
//!   `Rotation_Z` adds to both skews; the instance turns and scales about its
//!   transformation point. Translations are cut to the twip below.
//! - Eases: a property with `TimeMapIndex` reads its curve at the time its `<TimeMap>`
//!   maps the tween's time to (`crate::ease`); without one (as the strength-only
//!   v_ease50, v_ease100, v_easem50 are) it isn't eased.
//! - Colour: `Alpha_Amount` and `Brightness_Amount` as whole percentages (cut toward zero);
//!   `Tint_Amount` (percent) with `Tint_Color`.
//! - Legacy 5.5's published rotation terms come from an approximate sine (up to 0.2° and 0.2%
//!   off); we use exact trigonometry.

use crate::ease::TimeMap;
use ide_xfl::xml::Element;

/// One keyframe of a property.
#[derive(Debug, Clone, PartialEq)]
pub struct Keyframe {
    /// Frames from the span's start.
    pub time: f64,
    pub value: f64,
    /// Handles: (time offset in frames, value).
    pub previous: (f64, f64),
    pub next: (f64, f64),
    /// Not pinned in time (moves to keep the motion's speed even).
    pub roving: bool,
    /// A colour property's value (`0xRRGGBBAA`).
    pub color: Option<u32>,
}

/// A property and its keyframes.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub id: String,
    pub enabled: bool,
    pub keyframes: Vec<Keyframe>,
    /// The `<TimeMap>` easing it (`TimeMapIndex`).
    pub time_map: Option<usize>,
    /// The filter it animates: its place in the instance's filters.
    pub filter: Option<usize>,
}

/// A motion tween's animation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Motion {
    /// Frames.
    pub duration: f64,
    pub properties: Vec<Property>,
    pub orient_to_path: bool,
    /// The `<TimeMap>`s, in order.
    pub time_maps: Vec<TimeMap>,
}

fn pair(s: Option<&str>) -> (f64, f64) {
    let mut it = s
        .unwrap_or("0,0")
        .split(',')
        .map(|v| v.trim().parse().unwrap_or(0.0));
    (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0))
}

/// Reads an `<AnimationCore>` (or the `<motionObjectXML>` holding one).
pub fn parse(e: &Element) -> Option<Motion> {
    let core = if e.name == "AnimationCore" {
        e
    } else {
        e.elements().find(|c| c.name == "AnimationCore")?
    };
    let scale = core
        .attr("TimeScale")
        .and_then(|v| v.parse::<f64>().ok())
        .map_or(1000.0, |_| 1000.0);
    let mut m = Motion {
        duration: core
            .attr("duration")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
            / scale,
        ..Default::default()
    };
    m.time_maps = core
        .elements()
        .filter(|x| x.name == "TimeMap")
        .map(TimeMap::parse)
        .collect();
    // Which filter (its container's place in `Filters`) each property belongs to.
    let mut filter_of: Vec<Option<usize>> = Vec::new();
    fn mark(e: &Element, filter: Option<usize>, out: &mut Vec<Option<usize>>) {
        if e.name == "Property" {
            out.push(filter);
            return;
        }
        let filters = e.name == "PropertyContainer" && e.attr("id") == Some("Filters");
        let mut i = 0;
        for c in e.elements() {
            if filters && c.name == "PropertyContainer" {
                mark(c, Some(i), out);
                i += 1;
            } else {
                mark(c, filter, out);
            }
        }
    }
    mark(core, None, &mut filter_of);
    core.walk(&mut |x| match x.name.as_str() {
        "Settings" => m.orient_to_path = x.attr("orientToPath") == Some("1"),
        "Property" => {
            let mut p = Property {
                filter: filter_of.get(m.properties.len()).copied().flatten(),
                id: x.attr("id").unwrap_or("").to_owned(),
                enabled: x.attr("enabled") != Some("0"),
                keyframes: Vec::new(),
                time_map: x
                    .attr("TimeMapIndex")
                    .and_then(|v| v.parse().ok())
                    .filter(|_| x.attr("ignoreTimeMap") != Some("1")),
            };
            for k in x.elements().filter(|k| k.name == "Keyframe") {
                let time = k
                    .attr("timevalue")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0)
                    / scale;
                let (_, value) = pair(k.attr("anchor"));
                let (pt, pv) = pair(k.attr("previous"));
                let (nt, nv) = pair(k.attr("next"));
                p.keyframes.push(Keyframe {
                    time,
                    value,
                    previous: (pt / scale, pv),
                    next: (nt / scale, nv),
                    roving: k.attr("roving") == Some("1"),
                    color: k.attr("value").and_then(|v| {
                        u32::from_str_radix(v.trim_start_matches("0x").trim_start_matches('#'), 16)
                            .ok()
                    }),
                });
            }
            m.properties.push(p);
        }
        _ => {}
    });
    Some(m)
}

fn cubic(p: [f64; 4], u: f64) -> f64 {
    let v = 1.0 - u;
    v * v * v * p[0] + 3.0 * v * v * u * p[1] + 3.0 * v * u * u * p[2] + u * u * u * p[3]
}

/// A property's value at `t` (frames) between keyframes `a` and `b` (`a.time <= t <= b.time`).
fn between(a: &Keyframe, b: &Keyframe, t: f64) -> f64 {
    let times = [a.time, a.time + a.next.0, b.time + b.previous.0, b.time];
    let values = [a.value, a.next.1, b.previous.1, b.value];
    // The handle parameter for time t (time along the curve rises with it).
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..48 {
        let m = (lo + hi) / 2.0;
        if cubic(times, m) < t {
            lo = m;
        } else {
            hi = m;
        }
    }
    cubic(values, (lo + hi) / 2.0)
}

impl Property {
    /// The value at `t` (frames).
    pub fn value(&self, t: f64) -> Option<f64> {
        let k = &self.keyframes;
        let first = k.first()?;
        if t <= first.time || k.len() == 1 {
            return Some(first.value);
        }
        for w in k.windows(2) {
            if t <= w[1].time {
                return Some(between(&w[0], &w[1], t));
            }
        }
        k.last().map(|l| l.value)
    }

    /// A colour property's value at `t`: channels interpolated between keyframes.
    pub fn color(&self, t: f64) -> Option<u32> {
        let k = &self.keyframes;
        let first = k.first()?;
        if t <= first.time || k.len() == 1 {
            return first.color;
        }
        for w in k.windows(2) {
            if t <= w[1].time {
                let (a, b) = (w[0].color?, w[1].color?);
                let s = (t - w[0].time) / (w[1].time - w[0].time).max(1e-9);
                let mut out = 0u32;
                for sh in [24, 16, 8, 0] {
                    let ca = f64::from((a >> sh) & 0xFF);
                    let cb = f64::from((b >> sh) & 0xFF);
                    out |= ((ca + (cb - ca) * s).round().clamp(0.0, 255.0) as u32) << sh;
                }
                return Some(out);
            }
        }
        k.last().and_then(|l| l.color)
    }
}

impl Motion {
    pub fn property(&self, id: &str) -> Option<&Property> {
        self.properties.iter().find(|p| p.id == id && p.enabled)
    }

    /// A property's value at `t` (frames), if the motion has it, eased.
    pub fn value(&self, id: &str, t: f64) -> Option<f64> {
        let p = self.property(id)?;
        p.value(self.eased(p, t))
    }

    /// The time (frames) property `p` is read at for tween time `t`: its ease's mapping of
    /// the tween (frame 0 to the last).
    pub fn eased(&self, p: &Property, t: f64) -> f64 {
        let Some(map) = p.time_map.and_then(|i| self.time_maps.get(i)) else {
            return t;
        };
        let last = (self.duration - 1.0).max(1.0);
        map.map(t / last, last) * last
    }

    /// The motion path's offset at `t` (pixels): along the path at constant speed between
    /// keyframes pinned in time.
    pub fn offset(&self, t: f64) -> (f64, f64) {
        let (px, py) = (self.property("Motion_X"), self.property("Motion_Y"));
        // The path's ease (Motion_X's, else Motion_Y's) maps the time first.
        let t = match px.or(py) {
            Some(p) => self.eased(p, t),
            None => t,
        };
        let raw = |t: f64| {
            (
                px.and_then(|p| p.value(t)).unwrap_or(0.0),
                py.and_then(|p| p.value(t)).unwrap_or(0.0),
            )
        };
        // The pinned keyframe times of the path.
        let mut pins: Vec<f64> = px
            .into_iter()
            .chain(py)
            .flat_map(|p| p.keyframes.iter())
            .filter(|k| !k.roving)
            .map(|k| k.time)
            .collect();
        pins.sort_by(f64::total_cmp);
        pins.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let Some(i) = pins.windows(2).position(|w| w[0] <= t && t <= w[1]) else {
            return raw(t);
        };
        let (t0, t1) = (pins[i], pins[i + 1]);
        if t1 - t0 < 1e-9 {
            return raw(t);
        }
        // Arc length along the segment, sampled.
        const N: usize = 256;
        let pts: Vec<(f64, f64)> = (0..=N)
            .map(|k| raw(t0 + (t1 - t0) * k as f64 / N as f64))
            .collect();
        let mut len = vec![0.0];
        for k in 0..N {
            let d = (pts[k + 1].0 - pts[k].0).hypot(pts[k + 1].1 - pts[k].1);
            len.push(len[k] + d);
        }
        let total = len[N];
        if total < 1e-12 {
            return raw(t);
        }
        let s = total * (t - t0) / (t1 - t0);
        let k = len.partition_point(|&l| l < s).clamp(1, N);
        let (l0, l1) = (len[k - 1], len[k]);
        let f = if l1 > l0 { (s - l0) / (l1 - l0) } else { 0.0 };
        (
            pts[k - 1].0 + (pts[k].0 - pts[k - 1].0) * f,
            pts[k - 1].1 + (pts[k].1 - pts[k - 1].1) * f,
        )
    }

    /// Orient to path: the turn (degrees) of the path's direction at each frame from its direction
    /// at frame 0, frame 0 to the last (legacy 5.5 bakes these into `Rotation_Z`, a key per frame;
    /// its own sampling of the path puts it up to about 1° off this).
    pub fn orient_angles(&self) -> Vec<f64> {
        let last = (self.duration - 1.0).max(0.0).round() as u32;
        let dir = |t: f64| {
            const D: f64 = 0.01;
            let (a, b) = (
                self.offset((t - D).max(0.0)),
                self.offset((t + D).min(f64::from(last))),
            );
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            (dx.hypot(dy) > 1e-9).then(|| dy.atan2(dx))
        };
        let Some(a0) = dir(0.0) else {
            return vec![0.0; last as usize + 1];
        };
        let mut prev = 0.0;
        (0..=last)
            .map(|k| {
                let Some(a) = dir(f64::from(k)) else {
                    return prev;
                };
                // The turn nearest the previous frame's (no jumps at ±180°).
                let mut d = (a - a0).to_degrees();
                while d - prev > 180.0 {
                    d -= 360.0;
                }
                while prev - d > 180.0 {
                    d += 360.0;
                }
                prev = d;
                d
            })
            .collect()
    }

    /// The instance's matrix at `t`, from the span's instance matrix `base` (`a b c d tx
    /// ty`) and its transformation point `pivot` (the instance's own coordinates).
    pub fn matrix(&self, base: [f64; 6], pivot: (f64, f64), t: f64) -> [f64; 6] {
        self.matrix_turned(base, pivot, t, true)
    }

    /// [`Motion::matrix`], with or without Rotation_Z (a 3D tween turns about Z after X and
    /// Y, so it leaves it out here).
    pub fn matrix_turned(&self, base: [f64; 6], pivot: (f64, f64), t: f64, turn: bool) -> [f64; 6] {
        let [a, b, c, d, tx, ty] = base;
        let deg = f64::to_degrees;
        let (sx0, sy0) = (a.hypot(b), c.hypot(d));
        let (kx0, ky0) = (deg((-c).atan2(d)), deg(b.atan2(a)));
        let sx = self.value("Scale_X", t).map_or(sx0, |v| v / 100.0);
        let sy = self.value("Scale_Y", t).map_or(sy0, |v| v / 100.0);
        let rot = if turn {
            self.value("Rotation_Z", t).unwrap_or(0.0)
        } else {
            0.0
        };
        let kx = self.value("Skew_X", t).unwrap_or(kx0) + rot;
        let ky = self.value("Skew_Y", t).unwrap_or(ky0) + rot;
        let (kx, ky) = (kx.to_radians(), ky.to_radians());
        let l = [sx * ky.cos(), sx * ky.sin(), -sy * kx.sin(), sy * kx.cos()];
        // The pivot where it started, moved along the path.
        let p0 = (
            a * pivot.0 + c * pivot.1 + tx,
            b * pivot.0 + d * pivot.1 + ty,
        );
        let (dx, dy) = self.offset(t);
        let p = (p0.0 + dx, p0.1 + dy);
        let twip = |v: f64| (v * 20.0 + 1e-6).floor() / 20.0;
        [
            l[0],
            l[1],
            l[2],
            l[3],
            twip(p.0 - (l[0] * pivot.0 + l[2] * pivot.1)),
            twip(p.1 - (l[1] * pivot.0 + l[3] * pivot.1)),
        ]
    }

    /// The colour effect at `t` as eight terms (multipliers, then offsets in 0–255), or
    /// `None` when the motion animates none.
    pub fn color(&self, t: f64) -> Option<[f64; 8]> {
        let whole = |v: f64| v.trunc();
        if let Some(a) = self.value("Alpha_Amount", t) {
            return Some([1.0, 1.0, 1.0, whole(a) / 100.0, 0.0, 0.0, 0.0, 0.0]);
        }
        if let Some(b) = self.value("Brightness_Amount", t) {
            let b = whole(b) / 100.0;
            return Some(if b < 0.0 {
                [1.0 + b, 1.0 + b, 1.0 + b, 1.0, 0.0, 0.0, 0.0, 0.0]
            } else {
                let o = b * 255.0;
                [1.0 - b, 1.0 - b, 1.0 - b, 1.0, o, o, o, 0.0]
            });
        }
        if let Some(amount) = self.value("Tint_Amount", t) {
            let c = self
                .property("Tint_Color")
                .and_then(|p| p.color(self.eased(p, t)))
                .unwrap_or(0);
            let k = amount / 100.0;
            let ch = |sh: u32| f64::from((c >> sh) & 0xFF) * k;
            return Some([1.0 - k, 1.0 - k, 1.0 - k, 1.0, ch(24), ch(16), ch(8), 0.0]);
        }
        None
    }

    /// Filter `i`'s property `id` (`Blur_BlurX`).
    pub fn filter_property(&self, i: usize, id: &str) -> Option<&Property> {
        self.properties
            .iter()
            .find(|p| p.filter == Some(i) && p.id == id)
    }

    /// Animated filter properties at `t`: (the filter's place among the instance's
    /// filters, its property id, the value: a number, or a colour `0xRRGGBBAA`).
    pub fn filters(&self, t: f64) -> Vec<(usize, String, FilterValue)> {
        let mut out = Vec::new();
        for p in &self.properties {
            let Some(i) = p.filter else { continue };
            let t = self.eased(p, t);
            if p.keyframes.first().is_some_and(|k| k.color.is_some()) {
                if let Some(c) = p.color(t) {
                    out.push((i, p.id.clone(), FilterValue::Color(c)));
                }
            } else if let Some(v) = p.value(t) {
                out.push((i, p.id.clone(), FilterValue::Num(v)));
            }
        }
        out
    }
}

/// An animated filter property's value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilterValue {
    Num(f64),
    /// `0xRRGGBBAA`.
    Color(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kf(t: f64, v: f64) -> Keyframe {
        Keyframe {
            time: t,
            value: v,
            previous: (0.0, v),
            next: (0.0, v),
            roving: false,
            color: None,
        }
    }

    fn motion(props: Vec<(&str, Vec<Keyframe>)>) -> Motion {
        Motion {
            duration: 30.0,
            properties: props
                .into_iter()
                .map(|(id, k)| Property {
                    id: id.into(),
                    enabled: true,
                    keyframes: k,
                    time_map: None,
                    filter: None,
                })
                .collect(),
            orient_to_path: false,
            time_maps: Vec::new(),
        }
    }

    /// Legacy 5.5's published frames: twips of tx, ty.
    #[test]
    fn as_legacy_publishes() {
        let base = [1.0, 0.0, 0.0, 1.0, 150.0, 130.0];
        let tw = |m: [f64; 6]| ((m[4] * 20.0).round() as i64, (m[5] * 20.0).round() as i64);
        // mt_move: linear, cut to the twip.
        let m = motion(vec![
            ("Motion_X", vec![kf(0.0, 0.0), kf(29.0, 200.0)]),
            ("Motion_Y", vec![kf(0.0, 0.0), kf(29.0, 100.0)]),
        ]);
        let want = [
            (1, 3137, 2668),
            (15, 5068, 3634),
            (28, 6862, 4531),
            (29, 7000, 4600),
        ];
        for (f, x, y) in want {
            assert_eq!(
                tw(m.matrix(base, (0.0, 0.0), f as f64)),
                (x, y),
                "frame {f}"
            );
        }
        // v_bez_t: a time handle on Motion_X; the path at constant speed (within 2 twips).
        let mut m = m.clone();
        m.properties[0].keyframes[0].next = (10.0, 0.0);
        m.properties[0].keyframes[1].previous = (-10.0, 200.0);
        let bx = [
            0, 56, 169, 302, 441, 584, 729, 876, 1024, 1173, 1323, 1473, 1623, 1773, 1924,
        ];
        let by = [
            0, 144, 254, 343, 419, 488, 551, 610, 667, 721, 774, 825, 876, 925, 975,
        ];
        for f in 0..15 {
            let (x, y) = tw(m.matrix(base, (0.0, 0.0), f as f64));
            assert!((x - 3000 - bx[f]).abs() <= 2, "frame {f}: x {x}");
            assert!((y - 2600 - by[f]).abs() <= 2, "frame {f}: y {y}");
        }
        // mt_tl_scale: about the transformation point (50, 30) of an instance at (100, 100).
        let m = motion(vec![
            ("Scale_X", vec![kf(0.0, 100.0), kf(29.0, 200.0)]),
            ("Scale_Y", vec![kf(0.0, 100.0), kf(29.0, 200.0)]),
        ]);
        let b = [1.0, 0.0, 0.0, 1.0, 100.0, 100.0];
        assert_eq!(tw(m.matrix(b, (50.0, 30.0), 15.0)), (1482, 1689));
        assert_eq!(tw(m.matrix(b, (50.0, 30.0), 29.0)), (1000, 1400));
        // mt_alpha: whole percentages.
        let m = motion(vec![("Alpha_Amount", vec![kf(0.0, 100.0), kf(29.0, 20.0)])]);
        let a = |f: f64| (m.color(f).unwrap()[3] * 256.0).round();
        assert_eq!(
            (a(1.0), a(2.0), a(28.0), a(29.0)),
            (248.0, 241.0, 56.0, 51.0)
        );
    }

    /// An ease maps the whole tween's time, whatever the property's keyframes (jobs
    /// m7-ease-pub3 g_quad_3k, g_sine_k15).
    #[test]
    fn eases_map_the_tween() {
        let mut m = motion(vec![(
            "Scale_X",
            vec![kf(0.0, 100.0), kf(10.0, 200.0), kf(29.0, 100.0)],
        )]);
        m.properties[0].time_map = Some(0);
        m.time_maps.push(TimeMap {
            kind: "Quadratic".into(),
            strength: 100.0,
            points: Vec::new(),
        });
        let f = |m: &Motion, t: f64| m.value("Scale_X", t).unwrap() / 100.0 - 1.0;
        for (t, w) in [(1.0, 0.1965), (5.0, 0.9137), (6.0, 0.9601), (20.0, 0.1470)] {
            assert!(
                (f(&m, t) - w).abs() < 2e-4,
                "quad 3k frame {t}: {}",
                f(&m, t)
            );
        }
        m.properties[0].keyframes = vec![kf(0.0, 100.0), kf(15.0, 200.0)];
        m.time_maps[0] = TimeMap {
            kind: "SineWave".into(),
            strength: 1.0,
            points: Vec::new(),
        };
        for (t, w) in [(1.0, 0.0056), (10.0, 0.5139), (14.0, 0.9143), (15.0, 1.0)] {
            assert!(
                (f(&m, t) - w).abs() < 2e-4,
                "sine k15 frame {t}: {}",
                f(&m, t)
            );
        }
    }

    /// Orient to path on a curved path (v_bez_v): legacy 5.5's baked Rotation_Z within 1°.
    #[test]
    fn orient_angles_as_legacy() {
        let mut m = motion(vec![
            ("Motion_X", vec![kf(0.0, 0.0), kf(29.0, 200.0)]),
            ("Motion_Y", vec![kf(0.0, 0.0), kf(29.0, 100.0)]),
        ]);
        m.properties[0].keyframes[0].next = (5.0, 300.0);
        m.properties[0].keyframes[1].previous = (-5.0, -100.0);
        let legacy = [
            0.0,
            0.423919,
            0.931296,
            1.5354,
            2.26665,
            3.1793,
            4.3535,
            5.94378,
            8.23699,
            11.9335,
            19.1429,
            40.5066,
            105.877,
            130.661,
            136.498,
            136.547,
            130.884,
            106.809,
            41.3719,
            19.3873,
            12.0402,
            8.30027,
            5.98487,
            4.38268,
            3.20258,
            2.28539,
            1.55046,
            0.944441,
            0.435442,
            -0.00293426,
        ];
        let ours = m.orient_angles();
        assert_eq!(ours.len(), 30);
        for (k, (a, b)) in ours.iter().zip(legacy).enumerate() {
            assert!((a - b).abs() < 1.0, "frame {k}: {a} vs {b}");
        }
    }

    #[test]
    fn parses_animation_core() {
        let x = ide_xfl::xml::parse(br#"<AnimationCore TimeScale="24000" Version="1" duration="30000"><TimeMap strength="0" type="Quadratic"/><metadata><Settings orientToPath="0"/></metadata><PropertyContainer id="headContainer"><PropertyContainer id="Basic_Motion"><Property enabled="1" id="Motion_X" ignoreTimeMap="0" readonly="0" visible="1"><Keyframe anchor="0,0" next="10000,0" previous="0,0" roving="0" timevalue="0"/><Keyframe anchor="0,200" next="0,200" previous="-10000,200" roving="0" timevalue="29000"/></Property></PropertyContainer><PropertyContainer id="Colors"><Property enabled="1" id="Tint_Color"><Keyframe timevalue="0" value="0xff0000ff"/></Property></PropertyContainer></PropertyContainer></AnimationCore>"#).unwrap();
        let m = parse(&x).unwrap();
        assert_eq!(m.duration, 30.0);
        let p = m.property("Motion_X").unwrap();
        assert_eq!(p.keyframes[0].next, (10.0, 0.0));
        assert_eq!(p.keyframes[1].previous, (-10.0, 200.0));
        assert_eq!(
            m.property("Tint_Color").unwrap().keyframes[0].color,
            Some(0xff00_00ff)
        );
    }
}
