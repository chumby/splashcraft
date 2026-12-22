//! Prints the filters of every instance, bitmap and text in the binary FLAs named on the
//! command line, one per line: file, stream, object class, filter (development aid).
use ide_flabin::pic::{self, Node};

fn walk(n: &Node, out: &mut Vec<(&'static str, String)>) {
    let (class, fs, obj) = match n {
        Node::Instance(i) => ("instance", &i.filters, &i.obj),
        Node::Bitmap(b) => ("bitmap", &b.filters, &b.obj),
        Node::Text(t) => ("text", &t.filters, &t.obj),
        Node::Page(p) => {
            p.obj.children.iter().for_each(|c| walk(c, out));
            return;
        }
        Node::Layer(l) => {
            l.obj.children.iter().for_each(|c| walk(c, out));
            return;
        }
        Node::Frame(f) => {
            f.shape.obj.children.iter().for_each(|c| walk(c, out));
            return;
        }
        _ => return,
    };
    for f in fs {
        out.push((class, format!("{f:?}")));
    }
    obj.children.iter().for_each(|c| walk(c, out));
}

fn main() {
    for p in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(c) = ide_flabin::read_streams(&b) else {
            continue;
        };
        for s in &c.streams {
            let Ok(n) = pic::read_stream(&s.data) else {
                continue;
            };
            let mut out = Vec::new();
            walk(&n, &mut out);
            for (class, f) in out {
                println!("{p}\t{}\t{class}\t{f}", s.path);
            }
        }
    }
}
