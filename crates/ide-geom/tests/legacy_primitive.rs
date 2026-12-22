//! Rectangle and oval primitives against legacy 5.5: each primitive in `data/primitives.txt` was
//! drawn by legacy 5.5 through JSFL and broken apart;
//! the expected edges are what it saved. Compared as sets of segments (direction aside), in whole
//! twips, and then each edge's direction.

use ide_geom::Seg;
use ide_geom::seg::PER_TWIP;
use ide_model::XmlNode;
use std::collections::BTreeSet;

fn key(s: &Seg) -> String {
    let t = |p: ide_geom::Pt| (p.x / PER_TWIP, p.y / PER_TWIP);
    let (mut a, mut b) = (t(s.from), t(s.to));
    if b < a {
        std::mem::swap(&mut a, &mut b);
    }
    match s.ctrl {
        Some(c) => {
            let c = t(c);
            format!("{} {}[{} {} {} {}", a.0, a.1, c.0, c.1, b.0, b.1)
        }
        None => format!("{} {}|{} {}", a.0, a.1, b.0, b.1),
    }
}

fn legacy(s: &str) -> String {
    let cmds = ide_xfl::edges::parse(&format!("!{s}")).unwrap();
    let g = ide_xfl::edges::segments(&cmds).next().unwrap();
    let p = |q: ide_xfl::edges::Point| ide_geom::Pt::new(i64::from(q.x.0), i64::from(q.y.0));
    key(&Seg {
        from: p(g.from),
        ctrl: g.ctrl.map(p),
        to: p(g.to),
    })
}

/// The ends of the edges legacy 5.5 saved for the primitive `xml`, in whole twips.
fn data_edges<'a>(
    xml: &'a str,
    data: &'a str,
) -> impl Iterator<Item = ((i64, i64), (i64, i64))> + 'a {
    data.lines()
        .skip_while(move |l| l.strip_prefix("P ") != Some(xml))
        .skip(1)
        .take_while(|l| l.starts_with("E "))
        .map(|l| {
            let cmds = ide_xfl::edges::parse(&format!("!{}", &l[2..])).unwrap();
            let g = ide_xfl::edges::segments(&cmds).next().unwrap();
            let q = |q: ide_xfl::edges::Point| {
                (i64::from(q.x.0) / PER_TWIP, i64::from(q.y.0) / PER_TWIP)
            };
            (q(g.from), q(g.to))
        })
}

#[test]
fn primitives_break_apart_as_legacy() {
    let data = include_str!("data/primitives.txt");
    let mut cases: Vec<(String, BTreeSet<String>)> = Vec::new();
    for line in data.lines() {
        if let Some(x) = line.strip_prefix("P ") {
            cases.push((x.to_string(), BTreeSet::new()));
        } else if let Some(e) = line.strip_prefix("E ") {
            cases.last_mut().unwrap().1.insert(legacy(e));
        }
    }
    let mut bad = Vec::new();
    for (xml, want) in &cases {
        let p = ide_model::Primitive::from_xml(&ide_xfl::xml::parse(xml.as_bytes()).unwrap());
        let m = ide_geom::primitive::map(&p, 1, 1);
        let got: BTreeSet<String> = m.edges.iter().map(|e| key(&e.seg)).collect();
        // Each saved edge runs as one of ours does.
        let t = |p: ide_geom::Pt| (p.x / PER_TWIP, p.y / PER_TWIP);
        let ours: BTreeSet<_> = m
            .edges
            .iter()
            .map(|e| (t(e.seg.from), t(e.seg.to)))
            .collect();
        let reversed = data_edges(xml, data)
            .filter(|(a, b)| !ours.contains(&(*a, *b)))
            .count();
        if reversed > 0 {
            bad.push(format!("{xml}\n  {reversed} edges run the other way"));
        }
        if &got != want {
            bad.push(format!(
                "{xml}\n  missing: {:?}\n  extra:   {:?}",
                want.difference(&got).collect::<Vec<_>>(),
                got.difference(want).collect::<Vec<_>>()
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} differ:\n{}",
        bad.len(),
        cases.len(),
        bad.join("\n")
    );
}
