//! `splashcraft-cli bitmaps`: decode every `bin/*.dat` bitmap in the corpus; optionally write PNGs.

use crate::corpus::{self, Doc};
use ide_xfl::bitmap::{self, BitmapData};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn run(roots: &[PathBuf], out: Option<&Path>, show: usize) -> Result<(), String> {
    let mut tally: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let mut written = 0;
    for doc in corpus::find_docs(roots) {
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(x) = x else { continue };
        for (path, bytes) in &x.files {
            if !(path.starts_with("bin/") && path.ends_with(".dat")) {
                continue;
            }
            let kind = match bitmap::decode(bytes) {
                Ok(BitmapData::Jpeg(_)) => "jpeg".to_owned(),
                Ok(BitmapData::Argb {
                    width,
                    height,
                    pixels,
                    has_alpha,
                }) => {
                    if let Some(dir) = out
                        && written < 40
                    {
                        written += 1;
                        let rgb: Vec<u8> = pixels
                            .iter()
                            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                            .collect();
                        let name = format!("{written:02}_{}x{height}.png", width);
                        crate::render::write_png(&dir.join(name), width, height, &rgb)?;
                    }
                    format!("lossless{}", if has_alpha { " alpha" } else { "" })
                }
                Err(e) => e.to_string(),
            };
            let t = tally.entry(kind).or_default();
            t.0 += 1;
            if t.1.len() < show {
                t.1.push(format!("{} {path}", doc.path().display()));
            }
        }
    }
    for (kind, (n, samples)) in &tally {
        println!("{n:>6} {kind}");
        if !kind.starts_with("jpeg") && !kind.starts_with("lossless") {
            for s in samples {
                println!("         {s}");
            }
        }
    }
    Ok(())
}
