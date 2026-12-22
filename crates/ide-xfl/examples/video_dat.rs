//! Prints a video data file's header, frame and audio counts (development aid).
fn main() {
    for p in std::env::args().skip(1) {
        let Ok(d) = std::fs::read(&p) else { continue };
        match ide_xfl::video::decode(&d) {
            Some(v) => println!(
                "{p}: codec {} {}x{} fps {} rate {} bits {} ch {} length {} special {} frames {} (empty {}) audio {}",
                v.codec,
                v.width,
                v.height,
                v.fps,
                v.rate,
                v.bits,
                v.channels,
                v.length,
                v.special,
                v.frames.len(),
                v.frames.iter().filter(|f| f.1.is_empty()).count(),
                v.audio.len()
            ),
            None => println!("{p}: not a video data file"),
        }
    }
}
