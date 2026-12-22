//! Convert Lines to Fills against legacy 5.5: the expected edges are what legacy 5.5 saved.

use ide_geom::ops::{canonical, draw, line, oval, rect};
use ide_geom::outline::{Cap, Join, Style, convert};
use ide_geom::{Edge, Map, Pt, Seg};
use ide_xfl::edges;

fn legacy(records: &[(u32, u32, u32, &str)]) -> Map {
    let mut out = Vec::new();
    for &(f0, f1, st, s) in records {
        let cmds = edges::parse(s).unwrap();
        for g in edges::segments(&cmds) {
            let p = |q: edges::Point| Pt::new(i64::from(q.x.0), i64::from(q.y.0));
            out.push(Edge {
                seg: Seg {
                    from: p(g.from),
                    ctrl: g.ctrl.map(p),
                    to: p(g.to),
                },
                fill0: f0,
                fill1: f1,
                stroke: st,
            });
        }
    }
    Map { edges: out }
}

/// Edges in ours and not in theirs (and back), and the furthest any end point of ours is
/// from an end point of theirs (twips).
fn compare(ours: &Map, theirs: &Map) -> (usize, usize, f64) {
    let (a, b) = (canonical(ours), canonical(theirs));
    let only_a = a.iter().filter(|e| !b.contains(e)).count();
    let only_b = b.iter().filter(|e| !a.contains(e)).count();
    let pts = |m: &Map| -> Vec<Pt> {
        m.edges
            .iter()
            .flat_map(|e| [e.seg.from, e.seg.to])
            .collect()
    };
    let (pa, pb) = (pts(ours), pts(theirs));
    let far = pa
        .iter()
        .map(|p| {
            pb.iter()
                .map(|q| ((p.x - q.x) as f64).hypot((p.y - q.y) as f64))
                .fold(f64::MAX, f64::min)
        })
        .fold(0.0, f64::max)
        / 256.0;
    (only_a, only_b, far)
}

fn style(px: f64, cap: Cap, join: Join) -> Style {
    Style {
        width: px * 20.0,
        cap,
        join,
    }
}

fn all(m: &Map) -> Vec<usize> {
    (0..m.edges.len()).collect()
}

fn steps(maps: &[Map]) -> Map {
    maps.iter().fold(Map::default(), |m, n| draw(&m, n))
}

/// Legacy 5.5's saved edges per scenario: (scenario, fill0, fill1, stroke, edges).
const LEGACY: &[(&str, u32, u32, u32, &str)] = &[
    (
        "c_corner",
        1,
        0,
        0,
        "!2000 -80S1|0 -80!0 -80[#FFFFDE.E6 #FFFFB0.09 -56.5 -56.5!-56.5 -56.5[#FFFFB0.09 #FFFFDE.E6 -80 0!-80 0[#FFFFB0.09 #21.1A -56.5 56.5!-56.5 56.5[#FFFFDE.E6 #4F.F7 0 80!0 80|1920 80!1920 80|1920 1600!1920 1600[#780.09 #661.1A 1943.5 1656.5!1943.5 1656.5[#7AE.E6 #68F.F7 2000 1680!2000 1680[#7F1.1A #68F.F7 2056.5 1656.5!2056.5 1656.5[#81F.F7 #661.1A 2080 1600!2080 1600|2080 0!2080 0[#81F.F7 #FFFFDE.E6 2056.5 -56.5!2056.5 -56.5[#7F1.1A #FFFFB0.09 2000 -80",
    ),
    (
        "c_crossing",
        1,
        0,
        0,
        "!0 -60S1[-24.890625 #FFFFC3.F7 -42.5 -42.5!-42.5 -42.5[#FFFFC3.F7 -24.890625 -60 0!-60 0[#FFFFC3.F6 #18.E4 -42.5 42.5!-42.5 42.5|915 1000!915 1000|-42.5 1957.5!-42.5 1957.5[#FFFFC3.F6 #7B7.1B -60 2000!-60 2000[#FFFFC3.F7 #7E8.E4 -42.5 2042.5!-42.5 2042.5[-24.890625 #80C.09 0 2060!0 2060[#18.E4 #80C.09 42.5 2042.5!42.5 2042.5|1000 1085!1000 1085|1957.5 2042.5!1957.5 2042.5[#7B7.1B #80C.09 2000 2060!2000 2060[#7E8.E4 #80C.09 2042.5 2042.5!2042.5 2042.5[#80C.09 #7E8.E4 2060 2000!2060 2000[#80C.09 #7B7.1B 2042.5 1957.5!2042.5 1957.5|1085 1000!1085 1000|2042.5 42.5!2042.5 42.5[#80C.09 #18.E4 2060 0!2060 0[#80C.09 -24.890625 2042.5 -42.5!2042.5 -42.5[#7E8.E4 #FFFFC3.F7 2000 -60!2000 -60[#7B7.1B #FFFFC3.F6 1957.5 -42.5!1957.5 -42.5|1000 915!1000 915|42.5 -42.5!42.5 -42.5[#18.E4 #FFFFC3.F6 0 -60",
    ),
    (
        "c_fill_same",
        1,
        0,
        0,
        "!3000 900S1|2000 900!2000 900|2000 0!2000 0|0 0!0 0|0 2000!0 2000|2000 2000!2000 2000|2000 1100!2000 1100|3000 1100!3000 1100[#BE1.51 #44B.E5 3070.5 1070.5!3070.5 1070.5[#C1B.E5 #411.51 3100 1000!3100 1000[#C1B.E5 #3BE.AF 3070.5 929.5!3070.5 929.5[#BE1.51 #384.1B 3000 900",
    ),
    (
        "c_line",
        1,
        0,
        0,
        "!2244.5 1110.5S1|244.5 110.5!244.5 110.5[#CF.81 #5B.EF 168.5 105!168.5 105[#81.3C #76.47 110.5 155.5!110.5 155.5[#5B.E2 #C0.75 105 231.5!105 231.5[#76.51 #10E.B7 155.5 289.5!155.5 289.5|2155.5 1289.5!2155.5 1289.5[#890.7F #51C.1 2231.5 1295!2231.5 1295[#8DE.C5 #501.B8 2289.5 1244.5!2289.5 1244.5[#904.1E #4B7.8B 2295 1168.5!2295 1168.5[#8E9.AE #469.49 2244.5 1110.5",
    ),
    (
        "c_none_bevel",
        1,
        0,
        0,
        "!0 -80S1|0 80!0 80|1920 80!1920 80|1920 1600!1920 1600|2080 1600!2080 1600|2080 0!2080 0|2000 0!2000 0|2000 -80!2000 -80|0 -80",
    ),
    (
        "c_oval",
        1,
        0,
        0,
        "!1738 123.5S1[#598.3F #FFFFC4.01 1000 -60!1000 -60[#237.C1 #FFFFC4.01 262 123.5!262 123.5[-64.375 #13F.9C -60 600!-60 600[-64.4375 #370.77 262 1075.5!262 1075.5[#237.BD #4EC.08 1000 1260!1000 1260[#598.42 #4EC.08 1738 1075.5!1738 1075.5[#810.7 #370.77 2060 600!2060 600[#810.5F #13F.9C 1738 123.5!1940 600[#78F.97 #331.84 1676 972.5!1676 972.5[#573.BD #473.F7 1000 1140!1000 1140[#25C.42 #473.F7 324 972.5!324 972.5[#40.69 #331.84 60 600!60 600[#40.58 #17E.67 324 226.5!324 226.5[#25C.41 #3B.FE 1000 60!1000 60[#573.BF #3B.FE 1676 226.5!1676 226.5[#78F.A7 #17E.67 1940 600",
    ),
    (
        "c_rect",
        2,
        0,
        0,
        "!2000 -40S1|0 -40!0 -40[#FFFFEF.52 -40.109375 -28.5 -28.5!-28.5 -28.5[-40.109375 #FFFFEF.52 -40 0!-40 0|-40 2000!-40 2000[-40.109375 #7E0.AD -28.5 2028.5!-28.5 2028.5[#FFFFEF.52 #7F8.1B 0 2040!0 2040|2000 2040!2000 2040[#7E0.AD #7F8.1B 2028.5 2028.5!2028.5 2028.5[#7F8.1B #7E0.AD 2040 2000!2040 2000|2040 0!2040 0[#7F8.1B #FFFFEF.52 2028.5 -28.5!2028.5 -28.5[#7E0.AD -40.109375 2000 -40",
    ),
    (
        "c_rect",
        2,
        1,
        0,
        "!1960 1960S3|40 1960!40 1960|40 40!40 40|1960 40!1960 40|1960 1960",
    ),
    (
        "c_square_miter",
        1,
        0,
        0,
        "!2080 1680S1|2080 -80!2080 -80|-80 -80!-80 -80|-80 80!-80 80|1920 80!1920 80|1920 1680!1920 1680|2080 1680",
    ),
    (
        "c_thin",
        1,
        0,
        0,
        "!2204.5 1191S1|204.5 191!204.5 191[#C8.D9 #BD.2B 197 190.5!197 190.5[#C0.F9 #BF.CD 191 195.5!191 195.5[#BD.29 #C7.25 190.5 203!190.5 203[#BF.CE #CF.05 195.5 209!195.5 209|2195.5 1209!2195.5 1209[#897.26 #4BA.D5 2203 1209.5!2203 1209.5[#89F.06 #4B8.32 2209 1204.5!2209 1204.5[#8A2.D6 #4B0.DA 2209.5 1197!2209.5 1197[#8A0.31 #4A8.FB 2204.5 1191",
    ),
];

#[test]
fn convert_lines_to_fills_as_cs5_5() {
    let rec = |name: &str| -> Map {
        let r: Vec<(u32, u32, u32, &str)> = LEGACY
            .iter()
            .filter(|r| r.0 == name)
            .map(|r| (r.1, r.2, r.3, r.4))
            .collect();
        legacy(&r)
    };
    let round = |px| style(px, Cap::Round, Join::Round);
    let cases: Vec<(&str, Map)> = vec![
        ("c_line", {
            let m = steps(&[line(200, 200, 2200, 1200, 1)]);
            convert(&m, &all(&m), |_| Some((round(10.0), 1)))
        }),
        ("c_thin", {
            let m = steps(&[line(200, 200, 2200, 1200, 1)]);
            convert(&m, &all(&m), |_| Some((round(1.0), 1)))
        }),
        ("c_corner", {
            let m = steps(&[line(0, 0, 2000, 0, 1), line(2000, 0, 2000, 1600, 1)]);
            convert(&m, &all(&m), |_| Some((round(8.0), 1)))
        }),
        ("c_square_miter", {
            let m = steps(&[line(0, 0, 2000, 0, 1), line(2000, 0, 2000, 1600, 1)]);
            convert(&m, &all(&m), |_| {
                Some((style(8.0, Cap::Square, Join::Miter(3.0)), 1))
            })
        }),
        ("c_none_bevel", {
            let m = steps(&[line(0, 0, 2000, 0, 1), line(2000, 0, 2000, 1600, 1)]);
            convert(&m, &all(&m), |_| {
                Some((style(8.0, Cap::None, Join::Bevel), 1))
            })
        }),
        ("c_crossing", {
            let m = steps(&[line(0, 0, 2000, 2000, 1), line(0, 2000, 2000, 0, 1)]);
            convert(&m, &all(&m), |_| Some((round(6.0), 1)))
        }),
        ("c_rect", {
            let m = steps(&[rect(0, 0, 2000, 2000, 1, 1)]);
            convert(&m, &all(&m), |_| Some((round(4.0), 2)))
        }),
        ("c_oval", {
            let m = steps(&[oval(0, 0, 2000, 1200, 0, 1)]);
            convert(&m, &all(&m), |_| Some((round(6.0), 1)))
        }),
        ("c_fill_same", {
            let m = steps(&[
                rect(0, 0, 2000, 2000, 1, 0),
                line(1000, 1000, 3000, 1000, 1),
            ]);
            let strokes: Vec<usize> = (0..m.edges.len())
                .filter(|&i| m.edges[i].stroke != 0)
                .collect();
            convert(&m, &strokes, |_| Some((round(10.0), 1)))
        }),
    ];
    // Control points: legacy 5.5's within this many 1/256 twips (its offset curves aren't quite
    // tangent-intersection ones; arcs off the axes differ in the last bits).
    let tol = |name: &str| match name {
        "c_oval" => 1200,
        "c_line" | "c_thin" => 48,
        _ => 2,
    };
    for (name, ours) in cases {
        let theirs = rec(name);
        let (_, _, far) = compare(&ours, &theirs);
        assert!(ours.check().is_empty(), "{name}: {:?}", ours.check());
        assert_eq!(ours.edges.len(), theirs.edges.len(), "{name}: edge count");
        assert_eq!(far, 0.0, "{name}: end points");
        let (a, b) = (canonical(&ours), canonical(&theirs));
        for e in &a {
            let t = b
                .iter()
                .find(|t| (t.0.from, t.0.to, t.1, t.2, t.3) == (e.0.from, e.0.to, e.1, e.2, e.3))
                .unwrap_or_else(|| panic!("{name}: no edge of legacy 5.5's like {e:?}"));
            if let (Some(c1), Some(c2)) = (e.0.ctrl, t.0.ctrl) {
                let d = (c1.x - c2.x).abs().max((c1.y - c2.y).abs());
                assert!(d <= tol(name), "{name}: control {c1:?} vs {c2:?}");
            } else {
                assert_eq!(e.0.ctrl, t.0.ctrl, "{name}");
            }
        }
    }
}
