//! Prints each binary FLA's document settings and item counts from `Contents`, tab-separated:
//! file, Contents version, stage width and height (twips), frame rate (8.8), background
//! RGBA, scenes, symbols, media, sounds as format:samples (development aid; compare with the
//! published SWFs).
fn main() {
    for p in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(c) = ide_flabin::read_streams(&b) else {
            continue;
        };
        let Some(s) = c.streams.iter().find(|s| s.path == "Contents") else {
            continue;
        };
        match ide_flabin::contents::read(&s.data) {
            Ok(ct) => println!(
                "{p}\t{:#x}\t{}\t{}\t{}\t{:02x?}\t{}\t{}\t{}\t{}",
                ct.version,
                ct.width(),
                ct.height(),
                ct.frame_rate,
                ct.background,
                ct.scenes.len(),
                ct.symbols.len(),
                ct.media.len(),
                ct.media
                    .iter()
                    .filter_map(|m| match &m.class {
                        ide_flabin::contents::MediaClass::Sound(f) =>
                            Some(format!("{}:{}", f.format, f.samples)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Err(e) => println!("{p}\tERR\t{e}"),
        }
    }
}
