//! Prints each frame's top-level elements in a binary FLA, one frame per line: timeline,
//! layer number, frame number, then per element its kind (a shape object with its
//! `CPicObj` flags, extra bytes and child count) (development aid).
use ide_flabin::pic::{self, Node};

fn desc(n: &Node) -> String {
    match n {
        Node::Shape(s) if s.primitive.is_some() => {
            let pts: Vec<(i32, i32)> = s.data.edges.iter().flat_map(|e| [e.from, e.to]).collect();
            let x0 = pts.iter().map(|p| p.0).min().unwrap_or(0) / 256;
            let x1 = pts.iter().map(|p| p.0).max().unwrap_or(0) / 256;
            let y0 = pts.iter().map(|p| p.1).min().unwrap_or(0) / 256;
            let y1 = pts.iter().map(|p| p.1).max().unwrap_or(0) / 256;
            format!(
                "PRIM[edges:{x0},{y0},{x1},{y1};m:{:?};pt:{:?};f{:02x};{:?}]",
                s.matrix, s.obj.point, s.obj.flags, s.primitive
            )
            .replace(' ', "")
        }
        Node::Shape(s) => format!(
            "S[f{:02x},s{},x{:?}/{:?},e{},{}{:?},c{}]",
            s.obj.flags,
            s.obj.schema,
            s.obj.extra1,
            s.obj.extra2,
            u8::from(!s.data.edges.is_empty()),
            if s.primitive.is_some() { "PRIM" } else { "" },
            if s.primitive.is_some() {
                Some(s.matrix)
            } else {
                None
            },
            s.obj.children.len()
        ),
        Node::Instance(_) => "I".into(),
        Node::Text(_) => "T".into(),
        Node::Bitmap(_) => "B".into(),
        _ => "?".into(),
    }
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
        let Ok(Node::Page(p)) = pic::read_stream(&st.data) else {
            continue;
        };
        for (li, l) in p.obj.children.iter().enumerate() {
            let Node::Layer(l) = l else { continue };
            for (fi, f) in l.obj.children.iter().enumerate() {
                let Node::Frame(f) = f else { continue };
                let mut e: Vec<String> = Vec::new();
                if !f.shape.data.edges.is_empty() {
                    e.push("frameshape".into());
                }
                e.extend(f.shape.obj.children.iter().map(desc));
                println!("{}\t{li}\t{fi}\t{}", s.name, e.join(" "));
            }
        }
    }
}
