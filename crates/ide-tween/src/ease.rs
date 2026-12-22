//! Motion tween eases: an `<AnimationCore>`'s `<TimeMap>`s, as legacy 5.5 publishes them.
//!
//! A property with `TimeMapIndex="i"` follows the `i`-th `<TimeMap>`: the ease maps the
//! tween's time (frame 0 to its last frame, the whole span whatever the property's
//! keyframes) and the property's curve is read at the mapped time. Properties without a
//! `TimeMapIndex` aren't eased (every motion has a `<TimeMap strength="0"
//! type="Quadratic"/>` that nothing uses until the Properties panel's Ease is set).

use std::f64::consts::PI;

use ide_xfl::xml::Element;

/// A `<CustomTimeMapPoint>`: its anchor and handles, in the unit square (time, progress).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustomPoint {
    pub anchor: (f64, f64),
    pub previous: (f64, f64),
    pub next: (f64, f64),
}

/// One `<TimeMap>`.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeMap {
    /// `Quadratic`, `Cubic`, `Quartic`, `Quintic` (Simple: Slow to Fastest),
    /// `DualQuadratic`… `DualQuintic` (Stop and Start), `Bounce`, `BounceIn`, `Spring`,
    /// `SineWave`, `SawtoothWave`, `SquareWave`, `RandomSquareWave`, `DampedWave`,
    /// `Custom`.
    pub kind: String,
    pub strength: f64,
    pub points: Vec<CustomPoint>,
}

/// Legacy 5.5's ease types: (type, Motion Editor name, default strength).
pub const KINDS: &[(&str, &str, f64)] = &[
    ("Quadratic", "Simple (Slow)", 0.0),
    ("Cubic", "Simple (Medium)", 50.0),
    ("Quartic", "Simple (Fast)", 50.0),
    ("Quintic", "Simple (Fastest)", 50.0),
    ("DualQuadratic", "Stop and Start (Slow)", 50.0),
    ("DualCubic", "Stop and Start (Medium)", 50.0),
    ("DualQuartic", "Stop and Start (Fast)", 50.0),
    ("DualQuintic", "Stop and Start (Fastest)", 50.0),
    ("Bounce", "Bounce", 4.0),
    ("BounceIn", "Bounce In", 4.0),
    ("Spring", "Spring", 5.0),
    ("SineWave", "Sine Wave", 3.0),
    ("SawtoothWave", "Sawtooth Wave", 3.0),
    ("SquareWave", "Square Wave", 3.0),
    ("RandomSquareWave", "Random", 3.0),
    ("DampedWave", "Damped Wave", 3.0),
    ("Custom", "Custom", 0.0),
];

/// The levels legacy 5.5's Random ease steps to, in turn (it starts its generator afresh).
const RANDOM: [f64; 14] = [
    0.316620, 0.417480, 0.530746, 0.036163, 0.794235, 0.460297, 0.987274, 0.715332, 0.294861,
    0.392197, 0.037033, 0.758331, 0.307297, 0.884232,
];

fn pair(s: Option<&str>) -> (f64, f64) {
    let mut it = s
        .unwrap_or("0,0")
        .split(',')
        .map(|v| v.trim().parse().unwrap_or(0.0));
    (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0))
}

/// A number as legacy 5.5 writes one in motion XML: six significant digits, no trailing zeros.
pub fn num(v: f64) -> String {
    // Rounding noise (6e-15 from a quarter turn) is 0.
    if v.abs() < 1e-9 || !v.is_finite() {
        return "0".into();
    }
    let digits = 6 - (v.abs().log10().floor() as i32 + 1);
    let s = format!("{:.*}", digits.max(0) as usize, v);
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    };
    if s == "-0" { "0".into() } else { s }
}

fn cubic(p: [f64; 4], s: f64) -> f64 {
    let v = 1.0 - s;
    v * v * v * p[0] + 3.0 * v * v * s * p[1] + 3.0 * v * s * s * p[2] + s * s * s * p[3]
}

impl TimeMap {
    pub fn parse(e: &Element) -> TimeMap {
        TimeMap {
            kind: e.attr("type").unwrap_or("Quadratic").to_owned(),
            strength: e
                .attr("strength")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
            points: e
                .elements()
                .filter(|p| p.name == "CustomTimeMapPoint")
                .map(|p| CustomPoint {
                    anchor: pair(p.attr("anchor")),
                    previous: pair(p.attr("previous")),
                    next: pair(p.attr("next")),
                })
                .collect(),
        }
    }

    /// The XML legacy 5.5 writes for it.
    pub fn to_xml(&self) -> String {
        let n = num;
        if self.points.is_empty() {
            return format!(
                "<TimeMap strength=\"{}\" type=\"{}\"/>",
                n(self.strength),
                self.kind
            );
        }
        let mut s = format!(
            "<TimeMap strength=\"{}\" type=\"{}\">",
            n(self.strength),
            self.kind
        );
        for p in &self.points {
            s += &format!(
                "<CustomTimeMapPoint anchor=\"{},{}\" next=\"{},{}\" previous=\"{},{}\"/>",
                n(p.anchor.0),
                n(p.anchor.1),
                n(p.next.0),
                n(p.next.1),
                n(p.previous.0),
                n(p.previous.1)
            );
        }
        s + "</TimeMap>"
    }

    /// The default ease of a type (its default strength; Custom's two points).
    pub fn new(kind: &str) -> TimeMap {
        let strength = KINDS.iter().find(|k| k.0 == kind).map_or(0.0, |k| k.2);
        let points = if kind == "Custom" {
            vec![
                CustomPoint {
                    anchor: (0.0, 0.0),
                    previous: (0.0, 0.0),
                    next: (0.33, 0.33),
                },
                CustomPoint {
                    anchor: (1.0, 1.0),
                    previous: (0.66, 0.66),
                    next: (1.0, 1.0),
                },
            ]
        } else {
            Vec::new()
        };
        TimeMap {
            kind: kind.to_owned(),
            strength,
            points,
        }
    }

    /// The eased progress at `u` (0 to 1 over the tween, which is `frames` long: its last
    /// frame's offset). Bounces fall on whole frames, so they need it.
    pub fn map(&self, u: f64, frames: f64) -> f64 {
        let u = u.clamp(0.0, 1.0);
        let s = self.strength;
        let pow = |p: i32| match self.kind.trim_start_matches("Dual") {
            "Cubic" => 3,
            "Quartic" => 4,
            "Quintic" => 5,
            _ => p,
        };
        match self.kind.as_str() {
            "Quadratic" | "Cubic" | "Quartic" | "Quintic" => {
                // Positive strengths ease out, negative ease in; the strength blends with
                // linear.
                let f = (s / 100.0).clamp(-1.0, 1.0);
                let p = pow(2);
                let e = if f >= 0.0 {
                    1.0 - (1.0 - u).powi(p)
                } else {
                    u.powi(p)
                };
                u + f.abs() * (e - u)
            }
            "DualQuadratic" | "DualCubic" | "DualQuartic" | "DualQuintic" => {
                // Negative: slow at both ends (in-out); positive: fast at both (out-in).
                let f = (s / 100.0).clamp(-1.0, 1.0);
                let p = pow(2);
                let e = if f >= 0.0 {
                    if u < 0.5 {
                        (1.0 - (1.0 - 2.0 * u).powi(p)) / 2.0
                    } else {
                        (1.0 + (2.0 * u - 1.0).powi(p)) / 2.0
                    }
                } else if u < 0.5 {
                    (2.0 * u).powi(p) / 2.0
                } else {
                    1.0 - (2.0 - 2.0 * u).powi(p) / 2.0
                };
                u + f.abs() * (e - u)
            }
            "Bounce" | "BounceIn" => {
                // `strength` hops, the k-th 1/k as long (rounded to whole frames) and
                // e^-k as high; Bounce leaves and comes back to the start, Bounce In
                // rises to the end and hops down from it.
                let n = s.round().max(1.0) as usize;
                let total: f64 = (1..=n).map(|k| 1.0 / k as f64).sum();
                let inward = self.kind == "BounceIn";
                if u >= 1.0 {
                    return if inward { 1.0 } else { 0.0 };
                }
                let t = u * frames;
                let mut start = 0.0;
                for k in 0..n {
                    let w = (frames / (k as f64 + 1.0) / total).round();
                    let end = start + w;
                    if t < end || k + 1 == n {
                        let x = if w > 0.0 { (t - start) / w } else { 0.0 };
                        if inward && k == 0 {
                            return x * x;
                        }
                        let h = (-(k as f64)).exp() * 4.0 * x * (1.0 - x);
                        return if inward { 1.0 - h } else { h };
                    }
                    start = end;
                }
                0.0
            }
            "Spring" => {
                // A quarter sine up to the end value by 0.4/strength, then springs about
                // 70% of the way, settling as e^-strength over the rest.
                let n = s;
                if n <= 0.0 {
                    return u;
                }
                let peak = 0.4 / n;
                if u <= peak || peak >= 1.0 {
                    return (1.25 * PI * n * u).sin();
                }
                let r = (u - peak) / (1.0 - peak);
                0.7 + 0.3 * (-n * r).exp() * (2.0 * PI * n * r).cos()
            }
            "SineWave" => (1.0 - (PI * s * u).cos()) / 2.0,
            "SawtoothWave" => {
                let x = s * u;
                let r = x - x.floor();
                if (x.floor() as i64) % 2 == 0 {
                    r
                } else {
                    1.0 - r
                }
            }
            "SquareWave" => {
                if (s * u).floor() as i64 % 2 == 0 {
                    0.0
                } else {
                    1.0
                }
            }
            "RandomSquareWave" => {
                let k = (s * u).floor() as i64;
                if u >= 1.0 || k % 2 == 0 {
                    0.0
                } else {
                    RANDOM[((k - 1) / 2) as usize % RANDOM.len()]
                }
            }
            "DampedWave" => 0.5 - 0.5 * (1.0 - u).powi(2) * (2.0 * PI * s * u).cos(),
            "Custom" => self.custom(u),
            _ => u,
        }
    }

    /// A Custom ease: Bézier segments between its points, read at time `u`.
    fn custom(&self, u: f64) -> f64 {
        let p = &self.points;
        if p.len() < 2 {
            return u;
        }
        let i = p
            .windows(2)
            .position(|w| u <= w[1].anchor.0)
            .unwrap_or(p.len() - 2);
        let (a, b) = (&p[i], &p[i + 1]);
        let xs = [a.anchor.0, a.next.0, b.previous.0, b.anchor.0];
        let ys = [a.anchor.1, a.next.1, b.previous.1, b.anchor.1];
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..48 {
            let m = (lo + hi) / 2.0;
            if cubic(xs, m) < u {
                lo = m;
            } else {
                hi = m;
            }
        }
        cubic(ys, (lo + hi) / 2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tm(kind: &str, strength: f64) -> TimeMap {
        TimeMap {
            kind: kind.into(),
            strength,
            points: Vec::new(),
        }
    }

    /// Legacy 5.5's published Scale_X progress (100% to 200% over frames 0 to 29), every frame.
    #[test]
    fn as_legacy_publishes() {
        #[rustfmt::skip]
        let cases: &[(&str, f64, [f64; 30])] = &[
            ("Quadratic", 50.0, [0.0000,0.0511,0.1011,0.1498,0.1974,0.2437,0.2889,0.3329,0.3757,0.4173,0.4577,0.4970,0.5351,0.5719,0.6076,0.6421,0.6754,0.7075,0.7384,0.7681,0.7966,0.8240,0.8502,0.8751,0.8989,0.9215,0.9429,0.9631,0.9821,1.0000]),
            ("Quadratic", -100.0, [0.0000,0.0012,0.0047,0.0107,0.0190,0.0297,0.0428,0.0582,0.0761,0.0963,0.1189,0.1439,0.1712,0.2009,0.2330,0.2675,0.3044,0.3436,0.3852,0.4292,0.4756,0.5243,0.5755,0.6290,0.6849,0.7431,0.8038,0.8668,0.9322,1.0000]),
            ("Cubic", -50.0, [0.0000,0.0172,0.0346,0.0523,0.0703,0.0887,0.1078,0.1277,0.1484,0.1701,0.1929,0.2169,0.2423,0.2692,0.2976,0.3278,0.3598,0.3938,0.4299,0.4682,0.5088,0.5519,0.5976,0.6460,0.6972,0.7513,0.8086,0.8690,0.9328,1.0000]),
            ("Quintic", 50.0, [0.0000,0.0977,0.1847,0.2621,0.3309,0.3921,0.4465,0.4950,0.5383,0.5771,0.6120,0.6436,0.6723,0.6985,0.7229,0.7455,0.7668,0.7870,0.8064,0.8251,0.8434,0.8612,0.8789,0.8963,0.9137,0.9310,0.9482,0.9655,0.9827,1.0000]),
            ("DualQuadratic", -50.0, [0.0000,0.0184,0.0392,0.0624,0.0880,0.1159,0.1462,0.1789,0.2140,0.2515,0.2913,0.3335,0.3781,0.4251,0.4744,0.5255,0.5749,0.6219,0.6664,0.7086,0.7485,0.7860,0.8210,0.8537,0.8840,0.9120,0.9375,0.9608,0.9815,1.0000]),
            ("DualQuartic", 50.0, [0.0000,0.0794,0.1464,0.2028,0.2502,0.2901,0.3239,0.3528,0.3778,0.4000,0.4201,0.4388,0.4566,0.4741,0.4913,0.5086,0.5258,0.5433,0.5612,0.5799,0.6000,0.6221,0.6472,0.6761,0.7098,0.7498,0.7972,0.8536,0.9206,1.0000]),
            ("Bounce", 4.0, [0.0000,0.2653,0.4898,0.6734,0.8163,0.9183,0.9796,1.0000,0.9796,0.9183,0.8163,0.6734,0.4898,0.2653,0.0000,0.1802,0.3003,0.3603,0.3603,0.3003,0.1802,0.0000,0.0866,0.1299,0.1299,0.0866,0.0000,0.0442,0.0442,0.0000]),
            ("Bounce", 7.0, [0.0000,0.3306,0.5950,0.7934,0.9256,0.9917,0.9917,0.9256,0.7934,0.5950,0.3306,0.0000,0.2043,0.3270,0.3679,0.3270,0.2043,0.0000,0.1015,0.1353,0.1015,0.0000,0.0442,0.0442,0.0000,0.0183,0.0000,0.0067,0.0000,0.0000]),
            ("BounceIn", 4.0, [0.0000,0.0051,0.0204,0.0459,0.0816,0.1275,0.1837,0.2500,0.3265,0.4132,0.5102,0.6173,0.7347,0.8622,1.0000,0.8198,0.6997,0.6396,0.6396,0.6997,0.8198,1.0000,0.9134,0.8701,0.8701,0.9134,1.0000,0.9557,0.9557,1.0000]),
            ("Spring", 3.0, [0.0000,0.3951,0.7260,0.9386,0.9937,0.8729,0.6932,0.5550,0.5170,0.5765,0.6838,0.7762,0.8117,0.7851,0.7225,0.6622,0.6332,0.6430,0.6786,0.7171,0.7390,0.7372,0.7176,0.6935,0.6777,0.6761,0.6865,0.7013,0.7123,0.7149]),
            ("Spring", 0.0, [0.0000,0.0345,0.0690,0.1034,0.1379,0.1724,0.2069,0.2414,0.2758,0.3103,0.3448,0.3793,0.4138,0.4483,0.4828,0.5172,0.5517,0.5862,0.6207,0.6552,0.6897,0.7241,0.7586,0.7931,0.8276,0.8621,0.8965,0.9310,0.9655,1.0000]),
            ("SineWave", 3.0, [0.0000,0.0262,0.1019,0.2194,0.3662,0.5271,0.6851,0.8237,0.9284,0.9883,0.9971,0.9538,0.8630,0.7342,0.5809,0.4191,0.2658,0.1370,0.0462,0.0029,0.0117,0.0715,0.1763,0.3149,0.4729,0.6338,0.7806,0.8980,0.9738,1.0000]),
            ("SawtoothWave", 3.0, [0.0000,0.1034,0.2068,0.3103,0.4138,0.5172,0.6207,0.7241,0.8275,0.9310,0.9655,0.8620,0.7586,0.6552,0.5517,0.4482,0.3448,0.2413,0.1379,0.0344,0.0690,0.1724,0.2758,0.3793,0.4828,0.5862,0.6897,0.7931,0.8965,1.0000]),
            ("SquareWave", 3.0, [0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,1.0]),
            ("RandomSquareWave", 9.0, [0.0000,0.0000,0.0000,0.0000,0.3166,0.3166,0.3166,0.0000,0.0000,0.0000,0.4175,0.4175,0.4175,0.0000,0.0000,0.0000,0.0000,0.5307,0.5307,0.5307,0.0000,0.0000,0.0000,0.0362,0.0362,0.0362,0.0000,0.0000,0.0000,0.0000]),
            ("DampedWave", 3.0, [0.0000,0.1289,0.3840,0.6488,0.8184,0.8404,0.7283,0.5465,0.3772,0.2841,0.2904,0.3753,0.4907,0.5854,0.6268,0.6104,0.5564,0.4953,0.4534,0.4419,0.4563,0.4822,0.5047,0.5155,0.5148,0.5081,0.5020,0.4993,0.4995,0.5000]),
        ];
        for (kind, strength, want) in cases {
            let m = tm(kind, *strength);
            for (f, w) in want.iter().enumerate() {
                let got = m.map(f as f64 / 29.0, 29.0);
                assert!(
                    (got - w).abs() < 2e-4,
                    "{kind} {strength} frame {f}: {got} vs {w}"
                );
            }
        }
        // Custom: one S curve, then three points.
        let p = |a, pr, n| CustomPoint {
            anchor: a,
            previous: pr,
            next: n,
        };
        let s = TimeMap {
            kind: "Custom".into(),
            strength: 0.0,
            points: vec![
                p((0.0, 0.0), (0.0, 0.0), (0.5, 0.0)),
                p((1.0, 1.0), (0.5, 1.0), (1.0, 1.0)),
            ],
        };
        for (f, w) in [
            (1, 0.0016),
            (8, 0.1322),
            (14, 0.4655),
            (21, 0.8678),
            (29, 1.0),
        ] {
            assert!(
                (s.map(f as f64 / 29.0, 29.0) - w).abs() < 2e-4,
                "custom {f}"
            );
        }
        let c3 = TimeMap {
            kind: "Custom".into(),
            strength: 0.0,
            points: vec![
                p((0.0, 0.0), (0.0, 0.0), (0.2, 0.6)),
                p((0.5, 0.3), (0.3, 0.3), (0.7, 0.3)),
                p((1.0, 1.0), (0.9, 1.0), (1.0, 1.0)),
            ],
        };
        for (f, w) in [
            (1, 0.0972),
            (7, 0.3746),
            (14, 0.3007),
            (20, 0.4706),
            (28, 0.9787),
        ] {
            assert!(
                (c3.map(f as f64 / 29.0, 29.0) - w).abs() < 2e-4,
                "custom3 {f}"
            );
        }
    }
}
