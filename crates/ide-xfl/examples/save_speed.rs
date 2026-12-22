//! How long a package takes to write: `save_speed FILE…` makes one of the files given (media,
//! say), then writes it again, reads it and writes that.

use ide_xfl::{XflFiles, zip::DosTime};
use std::time::Instant;

fn main() {
    let files: Vec<(String, Vec<u8>)> = std::env::args()
        .skip(1)
        .enumerate()
        .map(|(i, p)| (format!("bin/M {i}.dat"), std::fs::read(p).unwrap()))
        .collect();
    let size: usize = files.iter().map(|f| f.1.len()).sum();
    println!("{} files, {:.1} MB", files.len(), size as f64 / 1e6);
    let at = Instant::now();
    let one: usize = (files.iter())
        .map(|f| miniz_oxide::deflate::compress_to_vec(&f.1, 6).len())
        .sum();
    println!("one after the other: {:?}, {one} bytes", at.elapsed());
    let x = XflFiles::from_files(files);
    let save = |x: &XflFiles, what: &str| {
        let at = Instant::now();
        let z = x.to_zip(DosTime::default());
        println!("{what}: {:?}, {} bytes", at.elapsed(), z.len());
        z
    };
    let z = save(&x, "first");
    save(&x, "again");
    let y = XflFiles::from_zip(&z).unwrap();
    assert!(y.files == x.files && y.warnings.is_empty());
    let w = save(&y, "read, then written");
    assert_eq!(w.len(), z.len());
    if let Some(out) = std::env::var_os("SAVE_TO") {
        std::fs::write(out, w).unwrap();
    }
}
