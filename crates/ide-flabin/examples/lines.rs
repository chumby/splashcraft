//! Prints each frame shape's line styles and fills (development aid).
use ide_flabin::pic::{self, Node};
fn walk(n: &Node) {
    match n {
        Node::Page(p) => p.obj.children.iter().for_each(walk),
        Node::Layer(l) => l.obj.children.iter().for_each(walk),
        Node::Frame(f) => {
            for l in &f.shape.data.lines {
                println!(
                    "line color={:08x} flags={} inline={:?} caps={:?}",
                    l.color, l.flags, l.inline, l.caps
                );
            }
            for x in &f.shape.data.fills {
                println!("fill {x:?}");
            }
            f.shape.obj.children.iter().for_each(walk)
        }
        Node::Shape(s) => {
            for l in &s.data.lines {
                println!(
                    "  sub line color={:08x} flags={} inline={:?} caps={:?}",
                    l.color, l.flags, l.inline, l.caps
                );
            }
            for x in &s.data.fills {
                println!("  sub fill {x:?}");
            }
            s.obj.children.iter().for_each(walk)
        }
        _ => {}
    }
}
fn main() {
    let p = std::env::args().nth(1).unwrap();
    let c = ide_flabin::read_streams(&std::fs::read(p).unwrap()).unwrap();
    for s in &c.streams {
        if s.path.starts_with("P ") || s.path.starts_with("S ") {
            println!("== {}", s.path);
            walk(&pic::read_stream(&s.data).unwrap());
        }
    }
}
