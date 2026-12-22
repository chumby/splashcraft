//! `splashcraft-cli extract`: a SWF's parts written to files in folders by kind (images, sounds,
//! shapes …), its scripts as assembly, and frames of its main timeline as PNG.

use std::path::{Path, PathBuf};

use ide_command::swf_extract::{Contents, Kind};

fn kind_by_name(s: &str) -> Option<Vec<Kind>> {
    let s = s.trim().to_ascii_lowercase();
    let k = Kind::ALL.iter().copied().filter(|k| {
        k.folder() == s
            || k.label().to_ascii_lowercase() == s
            || k.label().to_ascii_lowercase().trim_end_matches('s') == s
    });
    let v: Vec<Kind> = k.collect();
    (!v.is_empty()).then_some(v)
}

pub struct Args<'a> {
    pub input: &'a Path,
    pub out: Option<&'a Path>,
    pub only: Option<&'a str>,
    pub frames: Option<&'a str>,
    pub scale: f64,
    pub transparent: bool,
    pub no_scripts: bool,
    pub list: bool,
}

pub fn run(a: Args<'_>) -> Result<(), String> {
    let bytes = std::fs::read(a.input).map_err(|e| format!("{}: {e}", a.input.display()))?;
    let c = Contents::read(&bytes)?;
    if a.list {
        println!(
            "SWF {}, {} × {} px, {} fps, {} frames{}",
            c.version,
            c.width,
            c.height,
            c.frame_rate,
            c.frames,
            if c.as3 { ", ActionScript 3.0" } else { "" }
        );
        for it in &c.items {
            println!("{:<14} {:<32} {}", it.kind.folder(), it.title(), it.info);
        }
        return Ok(());
    }
    let kinds: Option<Vec<Kind>> = match a.only {
        None => None,
        Some(s) => {
            let mut v = Vec::new();
            for w in s.split(',').filter(|w| !w.trim().is_empty()) {
                let w = w.trim();
                if matches!(w, "frames" | "scripts") {
                    continue;
                }
                v.extend(kind_by_name(w).ok_or(format!(
                    "'{w}': kinds are images, sounds, shapes, morphs, sprites, buttons, fonts, \
                     texts, videos, binary, frames and scripts"
                ))?);
            }
            Some(v)
        }
    };
    let wants = |w: &str| a.only.is_none_or(|s| s.split(',').any(|x| x.trim() == w));
    let dir: PathBuf = a.out.map_or_else(
        || {
            let stem = a.input.file_stem().unwrap_or_default().to_string_lossy();
            a.input.with_file_name(format!("{stem}_extracted"))
        },
        Path::to_path_buf,
    );
    let which: Vec<usize> = (0..c.items.len())
        .filter(|&i| kinds.as_ref().is_none_or(|k| k.contains(&c.items[i].kind)))
        .collect();
    let mut written = 0usize;
    let mut write = |rel: &str, data: Vec<u8>| -> Result<(), String> {
        let p = dir.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(&p, data).map_err(|e| format!("{}: {e}", p.display()))?;
        written += 1;
        Ok(())
    };
    let errors = c.export(&which, &mut write)?;
    // Scripts.
    if !a.no_scripts && wants("scripts") {
        let name = a
            .input
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let opts = ide_asm::swf::Options {
            swd: None,
            sources: None,
            abc: ide_asm::avm2::Options::default(),
            name: name.as_deref(),
            movie: None,
        };
        if let Ok(d) = ide_asm::disassemble(&bytes, &opts)
            && d.text
                .lines()
                .any(|l| !l.trim().is_empty() && !l.starts_with(';'))
        {
            let stem = a.input.file_stem().unwrap_or_default().to_string_lossy();
            write(
                &format!("scripts/{stem}.{}", d.kind.extension()),
                d.text.into_bytes(),
            )?;
        }
    }
    // Frames.
    if let Some(f) = a.frames {
        let list = ide_command::swf_extract::frame_list(f, c.frames)?;
        let digits = c.frames.max(1).to_string().len();
        let mut each = |n: u16, p: ide_player::offscreen::Pixels| -> Result<(), String> {
            let rgba = unpremultiply(p.rgba);
            let png = encode_png(p.width, p.height, &rgba)?;
            write(&format!("frames/frame_{n:0digits$}.png"), png)
        };
        ide_player::offscreen::render_frames(
            &bytes,
            (c.width, c.height),
            a.scale,
            a.transparent,
            &list,
            &mut each,
        )?;
    }
    for e in &errors {
        eprintln!("left out: {e}");
    }
    eprintln!("wrote {written} files to {}", dir.display());
    Ok(())
}

pub fn unpremultiply(mut rgba: Vec<u8>) -> Vec<u8> {
    for p in rgba.chunks_mut(4) {
        let a = u32::from(p[3]);
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    rgba
}

fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut wr = e.write_header().map_err(|e| e.to_string())?;
    wr.write_image_data(rgba).map_err(|e| e.to_string())?;
    drop(wr);
    Ok(out)
}
