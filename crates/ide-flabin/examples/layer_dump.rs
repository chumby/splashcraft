//! Prints every listed timeline's layers of one binary FLA as tab-separated lines: timeline,
//! index from the top, name, mode, parent's name, keyframes, schema, tail bytes, and the
//! three bytes before the colour (development aid).
use ide_flabin::pic::{self, Node};

fn main() {
    let p = std::env::args().nth(1).unwrap();
    let b = std::fs::read(&p).unwrap();
    let c = ide_flabin::read_streams(&b).unwrap();
    let stream = |n: &str| c.streams.iter().find(|s| s.path == n).map(|s| &s.data[..]);
    let Ok(ct) = ide_flabin::contents::read(stream("Contents").unwrap()) else {
        return;
    };
    let mut tls: Vec<(String, String)> = ct
        .scenes
        .iter()
        .map(|s| (format!("scene:{}", s.name), s.stream.clone()))
        .collect();
    tls.extend(
        ct.symbols
            .iter()
            .map(|s| (s.name.clone(), s.stream.clone())),
    );
    for (tl, st) in tls {
        let Some(d) = stream(&st) else { continue };
        let Ok(Node::Page(pg)) = pic::read_stream(d) else {
            continue;
        };
        let layers = pic::page_layers(&pg);
        let n = layers.len();
        let name_of = |i: u32| {
            layers
                .iter()
                .find(|l| l.index == i)
                .map_or("?".into(), |l| l.name.clone())
        };
        for (k, l) in layers.iter().enumerate() {
            let parent = l.parent_index().map_or("-".into(), name_of);
            println!(
                "{tl}\t{}\t{}\t{}\t{parent}\t{}\t{}\t{:?}\t{}{}{}",
                n - 1 - k,
                l.name,
                l.mode,
                l.frames().count(),
                l.schema,
                l.tail,
                l.current as u8,
                l.locked as u8,
                l.hidden as u8
            );
        }
    }
}
