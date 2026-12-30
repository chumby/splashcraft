//! `splashcraft-cli`: the SplashCraft developer and corpus tool. Native only; the shipped app is
//! `splashcraft` (PLAN §4).

mod asm;
mod binwalk;
mod bitmaps;
mod corpus;
mod credits;
mod drawbench;
mod edges;
mod extract;
mod gradfits;
mod info;
mod jsfldump;
mod morphcheck;
mod planarcheck;
mod render;
mod roundtrip;
mod swfdump;
mod swfextract;
mod swfrec;
mod textcheck;
mod textmetrics;
mod tree;
mod tweencheck;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "splashcraft-cli",
    version,
    about = "SplashCraft developer and corpus tool"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Inventory FLA files: container, authoring version, publish settings, sibling SWFs.
    Info {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// Write one JSON record per FLA to this file.
        #[arg(long)]
        jsonl: Option<PathBuf>,
        /// Print one line per FLA as well as the summary.
        #[arg(long)]
        list: bool,
    },
    /// Load and save every XFL-format document and compare with the original.
    Roundtrip {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many differing files to show per kind.
        #[arg(long, default_value_t = 3)]
        show: usize,
        /// Only this file kind (DOMDocument, LIBRARY, PublishSettings, metadata, ...).
        #[arg(long)]
        kind: Option<String>,
        /// `xml`: parse and rewrite each XML file; `model`: load into ide-model and save.
        #[arg(long, default_value = "model")]
        level: String,
    },
    /// Parse every edge string in the corpus and check the codec's spelling against legacy 5.5's.
    Edges {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many samples to show per kind of difference.
        #[arg(long, default_value_t = 3)]
        show: usize,
    },
    /// Build the planar map of every shape in the corpus and check the planar-map rules.
    PlanarCheck {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many failing shapes to show.
        #[arg(long, default_value_t = 10)]
        show: usize,
    },
    /// Time editing operations on the corpus's largest merge shapes.
    DrawBench {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many shapes to time.
        #[arg(long, default_value_t = 12)]
        top: usize,
        /// Leave out shapes with more edges than this.
        #[arg(long, default_value_t = usize::MAX)]
        max_edges: usize,
    },
    /// How gradient fills' matrices sit against the areas they fill (for fitting new ones).
    GradientFits {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
    },
    /// Render a scene frame of each XFL-format document to PNG (optionally beside its SWF).
    Render {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// Output folder for the PNGs.
        #[arg(long, short)]
        out: PathBuf,
        /// 0-based frame of the first scene.
        #[arg(long, default_value_t = 0)]
        frame: u32,
        /// Also render the sibling SWF with Ruffle's exporter and write a diff.
        #[arg(long)]
        compare: bool,
        /// Channel difference (0-255) above which a pixel counts as different.
        #[arg(long, default_value_t = 8)]
        threshold: u8,
        /// Ruffle's exporter (default: ~/ruffle/target/release/exporter).
        #[arg(long)]
        ruffle: Option<PathBuf>,
        /// Leave out dynamic and input text, which scripts usually change at run time.
        #[arg(long)]
        no_dynamic_text: bool,
        /// Show keyframes as they are instead of interpolating classic tweens.
        #[arg(long)]
        no_tweens: bool,
        /// Draw this library symbol's timeline instead of the first scene (no comparison).
        #[arg(long)]
        symbol: Option<String>,
        /// Draw as the authoring stage does.
        #[arg(long)]
        authoring: bool,
        /// Antialias factor for --symbol views (1, 2 or 4).
        #[arg(long, default_value_t = 4)]
        aa: i32,
        /// Zoom for --symbol views.
        #[arg(long, default_value_t = 1.0)]
        zoom: f64,
    },
    /// Print the layers and elements on a frame of a document's scenes.
    Tree {
        input: PathBuf,
        /// 0-based frame.
        #[arg(long, default_value_t = 0)]
        frame: u32,
        /// How deep to descend into symbols.
        #[arg(long, default_value_t = 4)]
        depth: usize,
        /// Print each shape as the SWF records ide-render converts it to.
        #[arg(long)]
        records: bool,
    },
    /// List a SWF's shapes, sprites and placements.
    SwfShapes {
        input: PathBuf,
        /// Print each shape's path.
        #[arg(long)]
        records: bool,
    },
    /// Decode every bitmap data file (`bin/*.dat`) in the corpus.
    Bitmaps {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// Write the first lossless bitmaps here as PNG, for eyeballing.
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// How many samples to show per failure kind.
        #[arg(long, default_value_t = 3)]
        show: usize,
    },
    /// Compare static text layout with the DefineText records in each sibling SWF.
    TextCheck {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many mismatching texts to show.
        #[arg(long, default_value_t = 20)]
        show: usize,
    },
    /// Compare classic tweens with the per-frame placements in each sibling SWF.
    TweenCheck {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many mismatching tweens to show.
        #[arg(long, default_value_t = 20)]
        show: usize,
    },
    /// Compare motion tweens (legacy 4 and later) with the per-frame placements in each SWF
    MotionCheck {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// Where the SWFs are (by the documents' names; default: beside them).
        #[arg(long)]
        swf_dir: Option<PathBuf>,
        /// How many tweens to show (worst first).
        #[arg(long, default_value_t = 20)]
        show: usize,
    },
    /// Compare shape tweens' morph shapes with the DefineMorphShapes in each sibling SWF.
    MorphCheck {
        /// Files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many mismatches to show.
        #[arg(long, default_value_t = 10)]
        show: usize,
    },
    /// Write a new, empty document (File > New) as an FLA.
    New { output: PathBuf },
    /// Move the first element of the first scene's first layer and save (an edit check).
    Nudge {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 10.0)]
        dx: f64,
        #[arg(long, default_value_t = 5.0)]
        dy: f64,
    },
    /// Run legacy 5.5's dump.jsfl with SplashCraft's JSFL (out/<name>.json in OUT).
    JsflDump {
        inputs: Vec<PathBuf>,
        #[arg(long, short)]
        out: PathBuf,
    },
    /// Compare two dump.jsfl JSON files (ours, then legacy 5.5's).
    JsonDiff { ours: PathBuf, theirs: PathBuf },
    /// Print each text element's font, lines and metrics as JSON lines (for calibration).
    TextMetrics { input: PathBuf },
    /// Load an XFL-format FLA into the model and save it again (for checking our output in legacy
    /// 5.5).
    Resave { input: PathBuf, output: PathBuf },
    /// Publish an XFL-format FLA as a SWF (ActionScript 2 through as2c).
    Publish {
        input: PathBuf,
        output: PathBuf,
        /// A folder on the global ActionScript 2.0 class path (repeatable). Legacy 5.5's `Classes`
        /// folder in ~/.config/splashcraft is on it when present.
        #[arg(long = "classpath")]
        class_paths: Vec<PathBuf>,
    },
    /// Write the file of third-party crates Help ▸ About SplashCraft lists (from cargo
    /// metadata); with --check, only say whether it is current.
    Credits {
        #[arg(long)]
        check: bool,
    },
    /// Write the files in an FLA's package to a folder (legacy 5.5's ZIPs trip up unzip).
    Unpack { input: PathBuf, output: PathBuf },
    /// Write INPUT again as OUTPUT with the files in DIR (as `unpack` wrote them, edited)
    /// put in place of its own, in its file order (for making test documents by hand).
    Repack {
        input: PathBuf,
        dir: PathBuf,
        output: PathBuf,
    },
    /// Convert a binary FLA (FLA v5 … FLA v10) to an XFL-format FLA, listing what was left out.
    Frombin { input: PathBuf, output: PathBuf },
    /// Read every scene and symbol stream of the binary FLAs strictly; count the streams
    /// read to their last byte and why the others stop.
    Binwalk {
        /// FLA files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// How many stop reasons to list.
        #[arg(long, default_value_t = 20)]
        reasons: usize,
    },
    /// Write as2c test cases (docs/test-cases.md in ~/as2c) from FLA/SWF pairs.
    ExtractScripts {
        /// FLA files or folders to scan (default: the known corpus roots).
        paths: Vec<PathBuf>,
        /// Output folder; one case folder per FLA.
        #[arg(long, short)]
        out: PathBuf,
        /// Also copy the published SWF into each case.
        #[arg(long)]
        with_swf: bool,
    },
    /// A movie's scripts (SWF, SWC or ABC) as assembly: `.avm1` for ActionScript 1.0/2.0,
    /// `.avm2` for 3.0. Source lines are comments where debug information gives them (an
    /// SWD beside the SWF; ActionScript 3.0 debugfile/debugline and the files they name).
    Disasm {
        input: PathBuf,
        /// Where to write it (default: beside the input, with .avm1 or .avm2; `-` for stdout).
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// The SWD debug file (default: the input's, if there is one).
        #[arg(long)]
        swd: Option<PathBuf>,
        /// List each ABC block's constant pool, so it assembles back byte for byte.
        #[arg(long)]
        pool: bool,
        /// Leave out debugfile/debugline/debug instructions (their lines stay as comments).
        #[arg(long)]
        strip_debug: bool,
    },
    /// A SWF's parts as files, in folders by kind: bitmaps (JPEG as stored, else PNG), sounds
    /// (MP3 as stored, else WAV) and stream sounds, shapes, morphs, sprites, buttons and static
    /// text as SVG, fonts as TTF/OTF, text fields' text, video as FLV, binary data, the
    /// scripts as assembly, and with --frames the main timeline's frames as PNG.
    Extract {
        input: PathBuf,
        /// The folder (default: NAME_extracted beside the input).
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// Only these kinds, comma-separated: images, sounds, shapes, morphs, sprites,
        /// buttons, fonts, texts, videos, binary, scripts, frames.
        #[arg(long)]
        only: Option<String>,
        /// Frames to draw as PNG: `all` or a list like `1,5-9`.
        #[arg(long)]
        frames: Option<String>,
        /// The frames' size, times the stage's.
        #[arg(long, default_value_t = 1.0)]
        scale: f64,
        /// Frames without the background colour.
        #[arg(long)]
        transparent: bool,
        /// Leave out the scripts.
        #[arg(long)]
        no_scripts: bool,
        /// Only list the parts.
        #[arg(long)]
        list: bool,
    },
    /// ActionScript source decompiled from a SWF's bytecode (or a SWC's, an ABC file's, an
    /// `.avm1` or `.avm2` listing): ActionScript 1.0 from ActionScript 1.0/2.0 code,
    /// ActionScript 3.0 (a file for each script, in their package folders) from ABC code.
    Decompile {
        input: PathBuf,
        /// Where to write it (default: beside the input, NAME.decompiled.as for ActionScript
        /// 1.0, the folder NAME.decompiled for ActionScript 3.0; `-` for stdout).
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Assemble `.avm1` (each block's actions to OUT.N.bin) or `.avm2` (each ABC block to
    /// OUT.abc, or OUT.N.abc when there are more).
    Asm {
        input: PathBuf,
        /// The movie to write (default: beside the input, with .swf); with --raw, the name
        /// the blocks' files start with.
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// The movie (.swf) or document (.fla, published first) the code goes into, in place
        /// of the listing's `.movie`. Without either a new movie is made from its `.swf` line.
        #[arg(long)]
        into: Option<PathBuf>,
        /// Write each block's bytecode alone: OUT.N.bin (AVM1), OUT.abc / OUT.N.abc (AVM2).
        #[arg(long)]
        raw: bool,
    },
    /// A WebAssembly module (C, C++, Rust… compiled for wasm32) as an ActionScript 3.0 class
    /// in a SWC: its exported functions are the class's methods.
    Wasm {
        input: PathBuf,
        /// The class, with its package (default: from the input's name).
        #[arg(long, short)]
        class: Option<String>,
        /// The SWC to write (default: beside the input, with .swc).
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// Also write the class's bytecode alone, for `disasm`.
        #[arg(long)]
        abc: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let r = match cli.cmd {
        Cmd::Info { paths, jsonl, list } => {
            info::run(&corpus::roots_or_default(paths), jsonl.as_deref(), list)
        }
        Cmd::Roundtrip {
            paths,
            show,
            kind,
            level,
        } => roundtrip::run(
            &corpus::roots_or_default(paths),
            show,
            kind.as_deref(),
            &level,
        ),
        Cmd::Edges { paths, show } => edges::run(&corpus::roots_or_default(paths), show),
        Cmd::DrawBench {
            paths,
            top,
            max_edges,
        } => drawbench::run(&corpus::roots_or_default(paths), top, max_edges),
        Cmd::GradientFits { paths } => gradfits::run(&corpus::roots_or_default(paths)),
        Cmd::PlanarCheck { paths, show } => {
            planarcheck::run(&corpus::roots_or_default(paths), show)
        }
        Cmd::Render {
            paths,
            out,
            frame,
            compare,
            threshold,
            ruffle,
            no_dynamic_text,
            no_tweens,
            symbol,
            authoring,
            aa,
            zoom,
        } => {
            let ruffle = ruffle.unwrap_or_else(|| {
                let home = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default();
                home.join("ruffle/target/release/exporter")
            });
            render::run(
                &corpus::roots_or_default(paths),
                &out,
                &render::Options {
                    frame,
                    threshold,
                    ruffle,
                    dynamic_text: !no_dynamic_text,
                    tweens: !no_tweens,
                    compare: compare && symbol.is_none(),
                    symbol,
                    authoring,
                    aa,
                    zoom,
                },
            )
        }
        Cmd::Tree {
            input,
            frame,
            depth,
            records,
        } => tree::run(&input, frame, depth, records),
        Cmd::SwfShapes { input, records } => swfdump::run(&input, records),
        Cmd::Bitmaps { paths, out, show } => {
            bitmaps::run(&corpus::roots_or_default(paths), out.as_deref(), show)
        }
        Cmd::TextCheck { paths, show } => textcheck::run(&corpus::roots_or_default(paths), show),
        Cmd::TweenCheck { paths, show } => tweencheck::run(&corpus::roots_or_default(paths), show),
        Cmd::MotionCheck {
            paths,
            swf_dir,
            show,
        } => tweencheck::run_motion(&corpus::roots_or_default(paths), swf_dir.as_deref(), show),
        Cmd::MorphCheck { paths, show } => morphcheck::run(&corpus::roots_or_default(paths), show),
        Cmd::New { output } => {
            let name = output
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Untitled-1.fla".into());
            let doc = ide_model::Document::new_blank(&name);
            let bytes = doc.save().to_zip(ide_xfl::zip::DosTime::default());
            std::fs::write(&output, bytes).map_err(|e| format!("{}: {e}", output.display()))
        }
        Cmd::Nudge {
            input,
            output,
            dx,
            dy,
        } => nudge(&input, &output, dx, dy),
        Cmd::JsflDump { inputs, out } => jsfldump::run(&inputs, &out),
        Cmd::JsonDiff { ours, theirs } => jsfldump::diff(&ours, &theirs).map(|n| {
            println!("{n} differing properties");
        }),
        Cmd::TextMetrics { input } => textmetrics::run(&input),
        Cmd::Resave { input, output } => resave(&input, &output),
        Cmd::Publish {
            input,
            output,
            class_paths,
        } => publish(&input, &output, class_paths),
        Cmd::Credits { check } => credits::run(check),
        Cmd::Unpack { input, output } => unpack(&input, &output),
        Cmd::Repack { input, dir, output } => repack(&input, &dir, &output),
        Cmd::Binwalk { paths, reasons } => binwalk::run(paths, reasons),
        Cmd::Frombin { input, output } => frombin(&input, &output),
        Cmd::ExtractScripts {
            paths,
            out,
            with_swf,
        } => extract::run(&corpus::roots_or_default(paths), &out, with_swf),
        Cmd::Disasm {
            input,
            out,
            swd,
            pool,
            strip_debug,
        } => asm::disasm(&input, out.as_deref(), swd.as_deref(), pool, strip_debug),
        Cmd::Decompile { input, out } => asm::decompile(&input, out.as_deref()),
        Cmd::Extract {
            input,
            out,
            only,
            frames,
            scale,
            transparent,
            no_scripts,
            list,
        } => swfextract::run(swfextract::Args {
            input: &input,
            out: out.as_deref(),
            only: only.as_deref(),
            frames: frames.as_deref(),
            scale,
            transparent,
            no_scripts,
            list,
        }),
        Cmd::Asm {
            input,
            out,
            into,
            raw,
        } => {
            if raw {
                asm::asm_raw(&input, out.as_deref())
            } else {
                asm::asm(&input, out.as_deref(), into.as_deref())
            }
        }
        Cmd::Wasm {
            input,
            class,
            out,
            abc,
        } => asm::wasm(&input, class, out, abc.as_deref()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("splashcraft-cli: {e}");
            ExitCode::FAILURE
        }
    }
}

fn nudge(
    input: &std::path::Path,
    output: &std::path::Path,
    dx: f64,
    dy: f64,
) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    let mut doc = ide_model::Document::load(&x).map_err(|e| e.to_string())?;
    // The first element of the first layer that has one, in scene 1.
    let tl = doc.scenes().next().ok_or("no scene")?;
    let (layer, keyframe) = tl
        .layers
        .iter()
        .flat_map(|l| l.iter())
        .enumerate()
        .find_map(|(li, l)| {
            l.frames
                .iter()
                .flat_map(|f| f.iter())
                .enumerate()
                .find_map(|(ki, f)| {
                    f.elements
                        .iter()
                        .flat_map(|e| e.iter())
                        .next()
                        .map(|_| (li, ki))
                })
        })
        .ok_or("no element in scene 1")?;
    let path = ide_command::ElementPath {
        timeline: ide_model::TimelineRef::Scene(0),
        layer,
        keyframe,
        element: vec![0],
    };
    ide_command::apply(&mut doc, &ide_command::Command::Translate { path, dx, dy })
        .map_err(|e| e.to_string())?;
    let out = doc.save().to_zip(ide_xfl::zip::DosTime::default());
    std::fs::write(output, &out).map_err(|e| format!("{}: {e}", output.display()))?;
    println!("moved layer {layer} keyframe {keyframe} element 0 by {dx}, {dy}");
    Ok(())
}

fn frombin(input: &std::path::Path, output: &std::path::Path) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let name = input
        .file_name()
        .map_or("Untitled.fla".into(), |n| n.to_string_lossy().into_owned());
    let c = ide_flabin::xfl::convert(&bytes, &name)?;
    for n in &c.notes {
        eprintln!("note: {n}");
    }
    let doc = ide_model::Document::load(&c.files).map_err(|e| e.to_string())?;
    std::fs::write(output, doc.save().to_zip(ide_xfl::zip::DosTime::default()))
        .map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "{} -> {} ({} notes)",
        input.display(),
        output.display(),
        c.notes.len()
    );
    Ok(())
}

fn unpack(input: &std::path::Path, output: &std::path::Path) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    for (name, data) in &x.files {
        // Package paths are relative; refuse anything that would leave the folder.
        let rel = std::path::Path::new(name);
        if rel.is_absolute() || rel.components().any(|c| c.as_os_str() == "..") {
            return Err(format!("{name}: path leaves the output folder"));
        }
        let path = output.join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!("{} files -> {}", x.files.len(), output.display());
    Ok(())
}

fn repack(
    input: &std::path::Path,
    dir: &std::path::Path,
    output: &std::path::Path,
) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let mut x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    let mut n = 0;
    for (name, data) in x.files.iter_mut() {
        if let Ok(b) = std::fs::read(dir.join(name))
            && b != **data
        {
            *data = b.into();
            n += 1;
        }
    }
    std::fs::write(output, x.to_zip(ide_xfl::zip::DosTime::default()))
        .map_err(|e| format!("{}: {e}", output.display()))?;
    println!("{n} files replaced -> {}", output.display());
    Ok(())
}

fn publish(
    input: &std::path::Path,
    output: &std::path::Path,
    class_paths: Vec<PathBuf>,
) -> Result<(), String> {
    let doc = load_fla(input)?;
    let opts = publish_options(input, output, class_paths);
    let p = ide_publish::publish(std::sync::Arc::new(doc), &opts);
    for m in &p.messages {
        println!(
            "{}{}{}",
            if m.error { "error: " } else { "" },
            if m.location.is_empty() {
                String::new()
            } else {
                format!("{}: ", m.location)
            },
            m.text
        );
    }
    p.write_beside(output)
        .map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        p.swf.len()
    );
    Ok(())
}

/// An FLA, as File ▸ Open reads it.
pub(crate) fn load_fla(input: &std::path::Path) -> Result<ide_model::Document, String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    let mut doc = ide_model::Document::load(&x).map_err(|e| e.to_string())?;
    ide_command::snap_classic_on_open(&mut doc);
    Ok(doc)
}

/// Publish settings for the FLA `input` published as `output`, with SplashCraft's settings
/// folder (~/.config/splashcraft) where it has things.
pub(crate) fn publish_options(
    input: &std::path::Path,
    output: &std::path::Path,
    mut class_paths: Vec<PathBuf>,
) -> ide_publish::Options {
    if let Some(h) = std::env::var_os("HOME") {
        let classes = PathBuf::from(h).join(".config/splashcraft/Classes");
        if classes.is_dir() {
            class_paths.push(classes);
        }
    }
    ide_publish::Options {
        as2c_home: None,
        // (A bare file name's is the current folder.)
        fla_dir: input.parent().map(|p| {
            let here = p.as_os_str().is_empty();
            (if here { std::path::Path::new(".") } else { p }).to_path_buf()
        }),
        fonts: Some(std::sync::Arc::new(render::load_fonts(
            &render::default_font_dirs(),
        ))),
        class_paths,
        // Legacy 5.5's AS3 configuration folder (ours): ~/.config/splashcraft/ActionScript 3.0, or
        // SPLASHCRAFT_AS3_CONFIG.
        as3_config: std::env::var_os("SPLASHCRAFT_AS3_CONFIG")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| PathBuf::from(h).join(".config/splashcraft/ActionScript 3.0"))
            })
            .filter(|d| d.is_dir()),
        as3_global: Default::default(),
        swf_name: output.file_stem().map(|s| s.to_string_lossy().into_owned()),
        fla_name: input.file_stem().map(|s| s.to_string_lossy().into_owned()),
        publish_time: None,
        link_rsls: false,
        // Legacy 5.5's character ranges, else the built-in ones:
        // ~/.config/splashcraft/FontEmbedding/UnicodeTable.xml.
        embed_ranges: std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".config/splashcraft/FontEmbedding/UnicodeTable.xml"))
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| ide_command::fonts::parse_ranges(&b).ok())
            .map(std::sync::Arc::new),
        seed: None,
        gif_export: Default::default(),
        skins: std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".config/splashcraft/FLVPlayback Skins")),
        assembly: None,
    }
}

fn resave(input: &std::path::Path, output: &std::path::Path) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let x = ide_xfl::XflFiles::from_zip(&bytes).map_err(|e| e.to_string())?;
    let doc = ide_model::Document::load(&x).map_err(|e| e.to_string())?;
    let out = doc.save().to_zip(ide_xfl::zip::DosTime::default());
    std::fs::write(output, &out).map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "{} -> {} ({} bytes)",
        input.display(),
        output.display(),
        out.len()
    );
    Ok(())
}
