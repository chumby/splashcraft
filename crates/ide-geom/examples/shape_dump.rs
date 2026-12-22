//! Prints a shape's faces and problems: `shape_dump FILE.xml N` (the Nth `<DOMShape>`, 1-based).
use ide_model::XmlNode;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).expect("read");
    let want: usize = a[2].parse().expect("index");
    let root = ide_xfl::xml::parse(&bytes).expect("xml");
    let mut n = 0;
    root.walk(&mut |e| {
        if e.name != "DOMShape" {
            return;
        }
        n += 1;
        if n != want {
            return;
        }
        let s = ide_model::Shape::from_xml(e);
        let m = ide_geom::xfl::from_shape(&s);
        let f = m.faces();
        for (i, c) in f.cycles.iter().enumerate() {
            let poly = m.polygon(c);
            let bx = poly.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| {
                (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
            });
            let fills: Vec<u32> = c.halves.iter().map(|&h| m.right_fill(h)).collect();
            println!(
                "cycle {i}: comp {} area {:.0} halves {} fills {:?} box ({:.1},{:.1})-({:.1},{:.1}) twips",
                c.component,
                c.area2 / 2.0 / 65536.0,
                c.halves.len(),
                { let mut v = fills.clone(); v.sort(); v.dedup(); v },
                bx.0 / 256.0, bx.1 / 256.0, bx.2 / 256.0, bx.3 / 256.0
            );
        }
        let problems = m.check();
        for p in &problems {
            if let ide_geom::Problem::Crossing { a, b } = p {
                for i in [*a, *b] {
                    let e = m.edges[i];
                    let t = |p: ide_geom::Pt| (p.x as f64 / 256.0, p.y as f64 / 256.0);
                    println!("  edge {i}: {:?} -> {:?} -> {:?} fills {}/{} stroke {}", t(e.seg.from), e.seg.ctrl.map(t), t(e.seg.to), e.fill0, e.fill1, e.stroke);
                }
                let h = ide_geom::isect::intersect(&m.edges[*a].seg, &m.edges[*b].seg);
                for x in h {
                    let q = m.edges[*a].seg.eval(x.ta);
                    println!("  hit ta {:.4} tb {:.4} at ({:.2},{:.2})", x.ta, x.tb, q.0 / 256.0, q.1 / 256.0);
                }
            }
        }
        println!("{problems:?}");
    });
}
