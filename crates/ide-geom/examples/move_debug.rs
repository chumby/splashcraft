//! Debugging aid for Subselection soak failures: `move_debug FILE` with lines
//! `E fx fy (cx cy | -) tx ty fill0 fill1 stroke` (edge units) and
//! `W control of edge N to Pt { x: X, y: Y }` or `W vertex Pt { x, y } to Pt { x, y }`.
use ide_geom::{Edge, Map, Pt, Seg};

fn main() {
    let text = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let mut m = Map::default();
    let mut what = String::new();
    for l in text.lines() {
        if let Some(w) = l.strip_prefix("W ") {
            what = w.to_owned();
            continue;
        }
        let t: Vec<&str> = l.split_whitespace().skip(1).collect();
        let n = |i: usize| t[i].parse::<i64>().unwrap();
        let (ctrl, k) = if t[2] == "-" {
            (None, 3)
        } else {
            (Some(Pt::new(n(2), n(3))), 4)
        };
        m.edges.push(Edge {
            seg: Seg {
                from: Pt::new(n(0), n(1)),
                ctrl,
                to: Pt::new(n(k), n(k + 1)),
            },
            fill0: n(k + 2) as u32,
            fill1: n(k + 3) as u32,
            stroke: n(k + 4) as u32,
        });
    }
    let nums: Vec<i64> = what
        .split(|c: char| !(c.is_ascii_digit() || c == '-'))
        .filter(|s| !s.is_empty() && *s != "-")
        .map(|s| s.parse().unwrap())
        .collect();
    let out = if what.starts_with("control") {
        ide_geom::select::move_control(&m, nums[0] as usize, Pt::new(nums[1], nums[2]))
    } else {
        ide_geom::select::move_vertex(&m, Pt::new(nums[0], nums[1]), Pt::new(nums[2], nums[3]))
    };
    println!(
        "before: {} edges, check {:?}; after: {} edges, check {:?}",
        m.edges.len(),
        m.check().first(),
        out.edges.len(),
        out.check().first()
    );
    if let Some(ide_geom::Problem::Crossing { a, b }) = out.check().first() {
        println!("crossing {:?}\n     and {:?}", out.edges[*a], out.edges[*b]);
        println!(
            "intersect: {:?}",
            ide_geom::isect::intersect(&out.edges[*a].seg, &out.edges[*b].seg)
        );
    }
    let f = out.faces();
    let own = out.face_of(&f);
    for (i, c) in f.cycles.iter().enumerate() {
        let sides: Vec<u32> = c.halves.iter().map(|&h| out.right_fill(h)).collect();
        let pts: Vec<(i64, i64)> = c
            .halves
            .iter()
            .map(|&h| {
                let s = out.seg(h);
                (s.from.x / 256, s.from.y / 256)
            })
            .collect();
        println!(
            "cycle {i}: area {:.0} owner {:?} sides {:?} pts {:?}",
            c.area2 / 131072.0,
            own[i],
            sides,
            pts
        );
    }
    if let Some(e) = m.edges.get(nums[0] as usize) {
        println!("moved edge before: {:?}", e);
    }
}
