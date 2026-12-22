//! Prints each binary FLA's video items: name, import path, the 5 tail bytes and the first
//! bytes of the item's stream (development aid for embedded video).
fn main() {
    for p in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(c) = ide_flabin::read_streams(&b) else {
            continue;
        };
        let Some(s) = c.streams.iter().find(|s| s.path == "Contents") else {
            continue;
        };
        let Ok(ct) = ide_flabin::contents::read(&s.data) else {
            continue;
        };
        for m in &ct.media {
            if let ide_flabin::contents::MediaClass::Video { tail } = &m.class {
                let head = c
                    .streams
                    .iter()
                    .find(|x| x.path == m.stream)
                    .map(|x| {
                        x.data
                            .iter()
                            .take(2)
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>()
                    })
                    .unwrap_or_default();
                println!("{p}\t{}\t{}\t{tail:02x?}\t{head}", m.name, m.path);
            }
        }
    }
}
