//! Prints every text element of a binary FLA's symbols, one per line: symbol, text schema,
//! flags, bounds, head bytes (matrix to first run), and each run's schema, font and bytes
//! after the font name (development aid for text fields).
use ide_flabin::pic::{self, Node};

fn walk(n: &Node, sym: &str) {
    let kids: &[Node] = match n {
        Node::Page(p) => &p.obj.children,
        Node::Layer(l) => &l.obj.children,
        Node::Frame(f) => &f.shape.obj.children,
        Node::Shape(s) => &s.obj.children,
        Node::Text(t) => {
            let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
            let runs: Vec<String> = t
                .master
                .iter()
                .map(|r| ("M", r))
                .chain(t.chunks.iter().map(|c| ("C", &c.0)))
                .map(|(k, r)| format!("{k}{}:{}:{}", r.schema, r.font, hex(&r.raw)))
                .collect();
            println!(
                "{sym}\t{}\t{}\t{}\t{:08x}\t{:?}\t{}\t{:?}\t{}",
                t.variable,
                t.instance,
                t.schema,
                t.flags,
                t.bounds,
                hex(&t.head),
                t.text(),
                runs.join(" ")
            );
            return;
        }
        _ => return,
    };
    kids.iter().for_each(|c| walk(c, sym));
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
