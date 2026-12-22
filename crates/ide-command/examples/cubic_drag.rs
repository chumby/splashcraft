//! Compares our Subselection drag of a Pen anchor with legacy 5.5's: `cubic_drag OURS_BEFORE.fla
//! LEGACY_AFTER.fla` drags the anchor at (160, 180) px to (160, 210) in the first file, then prints
//! both shapes' edges (twips) and cubic records.
use ide_model::{Document, PageElement};

fn load(p: &str) -> Document {
    let b = std::fs::read(p).unwrap();
    Document::load(&ide_xfl::XflFiles::from_zip(&b).unwrap()).unwrap()
}

fn dump(name: &str, d: &Document) {
    let frame = ide_command::FramePath {
        timeline: ide_model::TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let m = ide_command::merge_map(d, &frame).unwrap();
    let k = ide_geom::seg::PER_TWIP as f64;
    let mut rows: Vec<String> = ide_geom::ops::canonical(&m)
        .iter()
        .map(|(s, f0, f1, st)| {
            let p = |q: ide_geom::Pt| format!("{} {}", q.x as f64 / k, q.y as f64 / k);
            format!(
                "{} | {} | {}  {f0}/{f1}/{st}",
                p(s.from),
                s.ctrl.map(p).unwrap_or_default(),
                p(s.to)
            )
        })
        .collect();
    rows.sort();
    println!("== {name}: {} edges", rows.len());
    for r in rows {
        println!("  {r}");
    }
    let path = ide_command::ElementPath {
        timeline: frame.timeline.clone(),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    let mut recs: Vec<String> = ide_command::shape_cubics(d, &path)
        .iter()
        .map(|r| ide_xfl::cubics::write(std::slice::from_ref(r)))
        .collect();
    recs.sort();
    for r in recs {
        println!("  {r}");
    }
    let _ = PageElement::Shape;
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut d = load(&a[1]);
    let path = ide_command::ElementPath {
        timeline: ide_model::TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    let (map, _) = ide_command::shape_map(&d, &path).unwrap();
    let segs = ide_geom::cubic::match_records(&map, &ide_command::shape_cubics(&d, &path));
    let v = ide_geom::Pt::twips(3200, 3600);
    let to = ide_geom::Pt::twips(3200, 4200);
    let c = ide_command::reshape_shape_with(&d, &path, |m| {
        ide_geom::cubic::edit(m, &segs, ide_geom::cubic::Grab::Anchor(v), to)
    })
    .unwrap();
    ide_command::History::default()
        .run(&mut d, "drag", c)
        .unwrap();
    dump("ours", &d);
    dump("legacy", &load(&a[2]));
}
