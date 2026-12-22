//! `splashcraft-cli render`: draw a scene frame of each XFL-format document with `ide-render`, and with
//! `--compare` set it beside the sibling SWF as a reference player draws it (PLAN M2 exit test).
//!
//! The reference is Ruffle (its `exporter` binary, run per SWF and cached under
//! `<out>/ruffle/`).

use crate::corpus::{self, Doc};
use ide_render::{Image, Renderer, View};
use std::path::{Path, PathBuf};

pub struct Options {
    pub frame: u32,
    pub compare: bool,
    pub threshold: u8,
    /// Ruffle's `exporter` binary, the reference player.
    pub ruffle: PathBuf,
    /// Draw dynamic and input text (scripts usually change it, so the SWF differs).
    pub dynamic_text: bool,
    /// Interpolate classic tweens.
    pub tweens: bool,
    /// Draw this symbol's timeline (around its registration point) instead of the first scene.
    pub symbol: Option<String>,
    /// Draw as the authoring stage does (hidden/guide/mask rules, clips on frame 1).
    pub authoring: bool,
    /// Antialias factor (1, 2 or 4) and zoom of the view.
    pub aa: i32,
    pub zoom: f64,
}

/// Font folders searched by default, in priority order: the folders of `SPLASHCRAFT_FONTS` (a
/// path list, as `PATH` is written: fonts the documents were made with), then this machine's.
pub fn default_font_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::var_os("SPLASHCRAFT_FONTS")
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    dirs.extend([
        home.join(".local/share/fonts"),
        home.join(".fonts"),
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ]);
    dirs
}

/// Loads every font file under `dirs`.
pub fn load_fonts(dirs: &[PathBuf]) -> ide_render::fonts::FontDb {
    let mut db = ide_render::fonts::FontDb::new();
    fn walk(dir: &Path, db: &mut ide_render::fonts::FontDb) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, db);
            } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                let ext = ext.to_ascii_lowercase();
                if matches!(
                    ext.as_str(),
                    "ttf" | "otf" | "ttc" | "dfont" | "otc" | "rsrc"
                ) && let Ok(b) = std::fs::read(&p)
                {
                    let path = p.clone();
                    db.add_lazy(b, std::sync::Arc::new(move || std::fs::read(&path).ok()));
                }
            }
        }
    }
    for d in dirs {
        walk(d, &mut db);
    }
    db
}

pub fn run(roots: &[PathBuf], out: &Path, opts: &Options) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let fonts = std::sync::Arc::new(load_fonts(&default_font_dirs()));
    eprintln!("{} font faces", fonts.len());
    let (mut n, mut compared, mut close) = (0, 0, 0);
    let mut scores = Vec::new();
    for doc in corpus::find_docs(roots) {
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p).ok().and_then(|b| {
                if ide_flabin::is_ole(&b) {
                    // A binary FLA: converted the way SplashCraft opens it.
                    ide_flabin::xfl::convert(&b, &doc_name(p))
                        .ok()
                        .map(|c| c.files)
                } else if ide_xfl::is_zip(&b) {
                    ide_xfl::XflFiles::from_zip(&b).ok()
                } else {
                    None
                }
            }),
        };
        let Some(x) = x else { continue };
        let Ok(model) = ide_model::Document::load(&x) else {
            continue;
        };
        n += 1;
        let name = doc_name(doc.path());
        let model = std::sync::Arc::new(model);
        let mut r = Renderer::new(model.clone()).with_fonts(fonts.clone());
        r.dynamic_text = opts.dynamic_text;
        r.tweens = opts.tweens;
        r.authoring = opts.authoring;
        if model.scenes().next().is_none() {
            continue;
        }
        let view = View::stage(&model);
        let img = match &opts.symbol {
            Some(name) => {
                let v = View {
                    width: 1024,
                    height: 1024,
                    zoom: opts.zoom,
                    aa_n: opts.aa,
                    origin: (-512.0 / opts.zoom, -512.0 / opts.zoom),
                    ..view
                };
                r.render(
                    &ide_render::TimelineRef::Symbol(name.clone()),
                    opts.frame,
                    &v,
                )
            }
            // The SWF after `frame` ticks: it may have stopped earlier; clips keep playing.
            None => r.render_ticks(&ide_render::TimelineRef::Scene(0), opts.frame, &view),
        };
        save(&out.join(format!("{name}.png")), &img)?;
        let mut line = format!("{}", doc.path().display());
        if !r.warnings.is_empty() {
            line += &format!(" [{}]", r.warnings.join("; "));
        }
        if opts.compare
            && let Some(swf) = corpus::sibling_swf(&doc)
        {
            match ruffle_frame(
                &opts.ruffle,
                &swf,
                opts.frame,
                &view,
                &out.join("ruffle"),
                &name,
            ) {
                Ok(theirs) => {
                    compared += 1;
                    let (diff, frac) = difference(&img, &theirs, opts.threshold);
                    save(&out.join(format!("{name}.swf.png")), &theirs)?;
                    save(&out.join(format!("{name}.diff.png")), &diff)?;
                    if frac < 0.01 {
                        close += 1;
                    }
                    scores.push((frac, name.clone()));
                    line += &format!(" differs {:.2}% (ruffle)", frac * 100.0);
                }
                Err(e) => line += &format!(" (reference: {e})"),
            }
        }
        println!("{line}");
    }
    println!("{n} documents rendered into {}", out.display());
    if opts.compare {
        scores.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{compared} compared with their SWF; {close} differ in under 1% of pixels");
        let worst: Vec<_> = scores.iter().rev().take(10).collect();
        for (f, name) in worst {
            println!("  {:6.2}% {name}", f * 100.0);
        }
    }
    Ok(())
}

fn doc_name(p: &Path) -> String {
    let s: String = p
        .components()
        .rev()
        .take(2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("__");
    s.replace(
        |c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-' && c != '.',
        "_",
    )
}

fn save(path: &Path, img: &Image) -> Result<(), String> {
    write_png(path, img.width, img.height, &img.rgb())
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes 8-bit RGB pixels (`width × height × 3` bytes) as a PNG.
pub fn write_png(path: &Path, width: u32, height: u32, rgb: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgb).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())
}

/// Reads a PNG as width, height and 8-bit RGB pixels (alpha dropped, grey expanded).
pub fn read_png(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let px = &buf[..info.buffer_size()];
    let rgb = match info.color_type {
        png::ColorType::Rgb => px.to_vec(),
        png::ColorType::Rgba => px
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g]).collect(),
        png::ColorType::GrayscaleAlpha => px
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0]])
            .collect(),
        png::ColorType::Indexed => return Err("indexed PNG not expanded".into()),
    };
    Ok((info.width, info.height, rgb))
}

/// Runs Ruffle's exporter for one frame, reusing a cached PNG newer than the SWF.
fn ruffle_frame(
    exe: &Path,
    swf: &Path,
    frame: u32,
    view: &View,
    cache: &Path,
    name: &str,
) -> Result<Image, String> {
    let png = cache.join(format!("{name}.f{frame}.png"));
    let fresh = |p: &Path| -> Option<bool> {
        Some(
            std::fs::metadata(p).ok()?.modified().ok()?
                >= std::fs::metadata(swf).ok()?.modified().ok()?,
        )
    };
    if fresh(&png) != Some(true) {
        std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
        let out = std::process::Command::new(exe)
            .arg(swf)
            .arg(&png)
            .args(["--silent", "--frames", "1", "--skipframes"])
            .arg(frame.to_string())
            .args([
                "--width",
                &view.width.to_string(),
                "--height",
                &view.height.to_string(),
            ])
            .output()
            .map_err(|e| format!("{}: {e}", exe.display()))?;
        if !out.status.success() || !png.exists() {
            let err = String::from_utf8_lossy(&out.stderr);
            let last = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("failed");
            return Err(format!("ruffle: {last}"));
        }
    }
    let (width, height, rgb) = read_png(&png)?;
    let argb = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| 0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
        .collect();
    Ok(Image {
        width,
        height,
        argb,
    })
}

/// A diff image (ours greyed, differing pixels red) and the fraction of differing pixels.
/// A pixel differs when every pixel in the 3×3 neighbourhood of the reference differs from
/// it by more than `threshold` in some channel, so antialiasing that differs between
/// rasterizers is not counted.
fn difference(a: &Image, b: &Image, threshold: u8) -> (Image, f64) {
    if (a.width, a.height) != (b.width, b.height) {
        return (a.clone(), 1.0);
    }
    let (w, h) = (a.width as i64, a.height as i64);
    let close = |p: u32, q: u32| {
        (0..3).all(|s| ((p >> (s * 8)) as u8).abs_diff((q >> (s * 8)) as u8) <= threshold)
    };
    let mut bad = 0usize;
    let mut argb = Vec::with_capacity(a.argb.len());
    for y in 0..h {
        for x in 0..w {
            let p = a.argb[(y * w + x) as usize];
            let ok = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (u, v) = (x + dx, y + dy);
                    (0..w).contains(&u)
                        && (0..h).contains(&v)
                        && close(p, b.argb[(v * w + u) as usize])
                })
            });
            argb.push(if ok {
                let g = (((p >> 16) & 0xFF) + ((p >> 8) & 0xFF) + (p & 0xFF)) / 3;
                let g = 128 + g / 2;
                0xFF00_0000 | g << 16 | g << 8 | g
            } else {
                bad += 1;
                0xFFFF_0000
            });
        }
    }
    let frac = bad as f64 / a.argb.len().max(1) as f64;
    (
        Image {
            width: a.width,
            height: a.height,
            argb,
        },
        frac,
    )
}
