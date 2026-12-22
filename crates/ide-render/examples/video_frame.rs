//! Decodes frame `n` of a video data file and writes it as a PPM (development aid):
//! `video_frame <file.dat> <n> <out.ppm>`.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(&a[1]).expect("file");
    let v = ide_xfl::video::decode(&d).expect("a video data file");
    let n: usize = a[2].parse().expect("frame");
    let mut dec = ide_render::video::Decoder::new(v.codec).expect("a codec");
    let Some((w, h, px)) = dec.frame(&v.frames, n, (v.width, v.height)) else {
        eprintln!("frame {n} doesn't decode");
        std::process::exit(1);
    };
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in px {
        out.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    std::fs::write(&a[3], out).expect("writing");
}
