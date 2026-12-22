//! Replays a failing drawing sequence (from tests/random_draw.rs) and shows what went wrong.
use ide_geom::ops::{draw, line, oval, rect};
use ide_geom::{Map, Problem};

fn main() {
    // The shapes as the test prints them: "rect(…); oval(…); line(…)".
    let spec = std::env::args().nth(1).expect("shapes");
    let shapes: Vec<Map> = spec
        .split(';')
        .map(|c| {
            let c = c.trim();
            let (name, args) = c.split_once('(').expect("call");
            let v: Vec<i64> = args
                .trim_end_matches(')')
                .split(',')
                .map(|x| x.trim().parse().expect("number"))
                .collect();
            match name {
                "rect" => rect(v[0], v[1], v[2], v[3], v[4] as u32, v[5] as u32),
                "oval" => oval(v[0], v[1], v[2], v[3], v[4] as u32, v[5] as u32),
                _ => line(v[0], v[1], v[2], v[3], v[4] as u32),
            }
        })
        .collect();
    let mut m = Map::default();
    for (i, s) in shapes.iter().enumerate() {
        let before = m.clone();
        m = draw(&m, s);
        let p = m.check();
        if p.is_empty() {
            continue;
        }
        println!("after shape {i}: {p:?}");
        let t = |p: ide_geom::Pt| (p.x as f64 / 256.0, p.y as f64 / 256.0);
        let show = |m: &Map, idx: &[usize]| {
            for &k in idx {
                let e = m.edges[k];
                println!(
                    "  [{k}] {:?} {:?} {:?} {}/{} s{}",
                    t(e.seg.from),
                    e.seg.ctrl.map(t),
                    t(e.seg.to),
                    e.fill0,
                    e.fill1,
                    e.stroke
                );
            }
        };
        if let Some(Problem::FaceFills { cycle, .. }) = p.first() {
            let f = m.faces();
            let c = &f.cycles[*cycle];
            println!("cycle area {:.0}", c.area2 / 2.0 / 65536.0);
            for h in &c.halves {
                let e = m.edges[h.edge];
                let s = m.seg(*h);
                println!(
                    "  [{}] {:?} {:?} {:?} right fill {} (edge {}/{})",
                    h.edge,
                    t(s.from),
                    s.ctrl.map(t),
                    t(s.to),
                    m.right_fill(*h),
                    e.fill0,
                    e.fill1
                );
            }
        }
        if let Some(Problem::Crossing { a, b }) = p.first() {
            show(&m, &[*a, *b]);
            for h in ide_geom::isect::intersect(&m.edges[*a].seg, &m.edges[*b].seg) {
                let q = m.edges[*a].seg.eval(h.ta);
                println!(
                    "  hit ta {:.5} tb {:.5} at ({:.3}, {:.3})",
                    h.ta,
                    h.tb,
                    q.0 / 256.0,
                    q.1 / 256.0
                );
            }
        }
        println!(
            "before: {} edges, after {}",
            before.edges.len(),
            m.edges.len()
        );
        break;
    }
}
