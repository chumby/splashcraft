//! Debugging aid for Convert Lines to Fills soak failures: pass the test's printed
//! `shapes:` list and style, e.g.
//! `convert_debug "line(0, 0, 100, 100, 1); rect(...)" 241 round bevel`.
//! Reports, per stroke whose middle isn't filled, the fill there in the union of outlines
//! alone and after drawing onto the shape.
use ide_geom::Map;
use ide_geom::ops::{draw, fill_at, line, oval, rect};
use ide_geom::outline::{Cap, Join, Style, convert, outlines};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let shapes: Vec<Map> = a[0]
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (name, rest) = s.split_once('(').unwrap();
            let n: Vec<i64> = rest
                .trim_end_matches(')')
                .split(',')
                .map(|v| v.trim().parse().unwrap())
                .collect();
            match name {
                "rect" => rect(n[0], n[1], n[2], n[3], n[4] as u32, n[5] as u32),
                "oval" => oval(n[0], n[1], n[2], n[3], n[4] as u32, n[5] as u32),
                _ => line(n[0], n[1], n[2], n[3], n[4] as u32),
            }
        })
        .collect();
    let style = Style {
        width: a[1].parse().unwrap(),
        cap: match a[2].as_str() {
            "square" => Cap::Square,
            "none" => Cap::None,
            _ => Cap::Round,
        },
        join: match a[3].as_str() {
            "miter" => Join::Miter(3.0),
            "bevel" => Join::Bevel,
            _ => Join::Round,
        },
    };
    let m = shapes.iter().fold(Map::default(), |m, s| draw(&m, s));
    let strokes: Vec<usize> = (0..m.edges.len())
        .filter(|&i| m.edges[i].stroke != 0)
        .collect();
    let mut ids: Vec<u32> = strokes.iter().map(|&i| m.edges[i].stroke).collect();
    ids.sort_unstable();
    ids.dedup();
    let groups: Vec<_> = ids
        .iter()
        .map(|&st| {
            let segs: Vec<_> = strokes
                .iter()
                .filter(|&&i| m.edges[i].stroke == st)
                .map(|&i| m.edges[i].seg)
                .collect();
            (segs, style, 10 + st)
        })
        .collect();
    let u = outlines(&groups);
    let mut base = m.clone();
    for e in &mut base.edges {
        e.stroke = 0;
    }
    base.edges.retain(|e| e.fill0 != e.fill1);
    let d = draw(&base, &u);
    let out = convert(&m, &strokes, |s| Some((style, 10 + s)));
    let (fu, fd, fo) = (u.faces(), d.faces(), out.faces());
    println!(
        "edges: shape {} union {} drawn {} convert {}; checks {:?} {:?} {:?}",
        m.edges.len(),
        u.edges.len(),
        d.edges.len(),
        out.edges.len(),
        u.check().first(),
        d.check().first(),
        out.check().first()
    );
    for &i in &strokes {
        let p = m.edges[i].seg.eval(0.5);
        let got = fill_at(&out, &fo, p);
        if got < 10 {
            println!(
                "stroke edge {i} (style {}) mid {:?}: union {} drawn {} convert {got}",
                m.edges[i].stroke,
                (p.0 / 256.0, p.1 / 256.0),
                fill_at(&u, &fu, p),
                fill_at(&d, &fd, p)
            );
        }
    }
}
