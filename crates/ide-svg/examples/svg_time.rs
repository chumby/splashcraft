//! Times converting each SVG given and prints a hash of what it made (development aid:
//! the hash checks a speed-up changed nothing).
use std::hash::{Hash, Hasher};

fn main() {
    for p in std::env::args().skip(1) {
        let b = std::fs::read(&p).unwrap();
        let t = std::time::Instant::now();
        match ide_svg::convert(&b) {
            Ok(i) => {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                format!(
                    "{:?}{:?}",
                    i.elements,
                    i.bitmaps.iter().map(|b| &b.0).collect::<Vec<_>>()
                )
                .hash(&mut h);
                println!(
                    "{p}: {:?} elements {} bitmaps {} hash {:016x}",
                    t.elapsed(),
                    i.elements.len(),
                    i.bitmaps.len(),
                    h.finish()
                );
            }
            Err(e) => println!("{p}: {e}"),
        }
    }
}
