//! Prints the shape edges of a binary FLA's symbol (`edges FILE SYMBOL`): per frame shape,
//! each edge's flags, tail byte, style change and points in twips (development aid).
use ide_flabin::pic::{self, Node};

fn walk(n: &Node, depth: usize) {
    match n {
        Node::Page(p) => p.obj.children.iter().for_each(|c| walk(c, depth)),
        Node::Layer(l) => l.obj.children.iter().for_each(|c| walk(c, depth)),
        Node::Frame(f) => {
            println!("frame shape: {} edges", f.shape.data.edges.len());
            for e in &f.shape.data.edges {
                let t = |(x, y): (i32, i32)| (x / 256, y / 256);
                println!(
                    "  {:02x} tail={} style={:?} {:?} {:?} {:?}",
                    e.flags,
                    e.tail,
                    e.style,
                    t(e.from),
                    t(e.control),
                    t(e.to)
                );
            }
            f.shape.obj.children.iter().for_each(|c| walk(c, depth + 1));
        }
        Node::Shape(s) => {
            println!(
                "{:indent$}shape: {} edges",
                "",
                s.data.edges.len(),
                indent = depth * 2
            );
            for e in &s.data.edges {
                let t = |(x, y): (i32, i32)| (x / 256, y / 256);
                println!(
                    "  {:02x} tail={} style={:?} {:?} {:?}",
                    e.flags,
                    e.tail,
                    e.style,
                    t(e.from),
                    t(e.to)
                );
            }
        }
        _ => {}
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let b = std::fs::read(&a[0]).unwrap();
    let c = ide_flabin::read_streams(&b).unwrap();
    let contents = c.streams.iter().find(|s| s.path == "Contents").unwrap();
    let ct = ide_flabin::contents::read(&contents.data).unwrap();
    let sym = ct
        .symbols
        .iter()
        .find(|s| s.name == a[1])
        .expect("no such symbol");
    let st = c.streams.iter().find(|s| s.path == sym.stream).unwrap();
    match pic::read_stream(&st.data) {
        Ok(n) => walk(&n, 0),
        Err(e) => println!("stop: {e:?}"),
    }
}
