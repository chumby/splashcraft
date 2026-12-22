//! Prints each symbol instance's colour effect in a binary FLA: timeline, symbol number,
//! mode, percent, tint colour and the (multiplier, offset) pairs (development aid).
use ide_flabin::pic::{self, Node};

fn walk(n: &Node, tl: &str) {
    let kids: &[Node] = match n {
        Node::Page(p) => &p.obj.children,
        Node::Layer(l) => &l.obj.children,
        Node::Frame(f) => &f.shape.obj.children,
        Node::Shape(s) => &s.obj.children,
        Node::Instance(i) => {
            if i.color_mode != 0 {
                println!(
                    "{tl}\t{:?}\t{}\t{}\t{:08x}\t{:?}",
                    i.library, i.color_mode, i.color_percent, i.tint, i.color
                );
            }
            return;
        }
        _ => return,
    };
    kids.iter().for_each(|c| walk(c, tl));
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let b = std::fs::read(&a[0]).unwrap();
    let c = ide_flabin::read_streams(&b).unwrap();
    let contents = c.streams.iter().find(|s| s.path == "Contents").unwrap();
    let ct = ide_flabin::contents::read(&contents.data).unwrap();
    for s in ct.scenes.iter().chain(&ct.symbols) {
        let Some(st) = c.streams.iter().find(|x| x.path == s.stream) else {
            continue;
        };
        if let Ok(n) = pic::read_stream(&st.data) {
            walk(&n, &s.name);
        }
    }
}
