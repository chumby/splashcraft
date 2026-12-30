//! `splashcraft-cli disasm` and `splashcraft-cli asm`: ActionScript bytecode as `.avm1`/`.avm2` text, and back.

use std::path::{Path, PathBuf};

pub fn disasm(
    input: &Path,
    out: Option<&Path>,
    swd: Option<&Path>,
    pool: bool,
    strip_debug: bool,
) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let swd_path = swd.map(Path::to_path_buf).or_else(|| {
        let p = input.with_extension("swd");
        p.is_file().then_some(p)
    });
    let swd = match &swd_path {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?),
        None => None,
    };
    // ActionScript 3.0: the files debugfile names, as they are on this machine.
    let dir = input.parent().map(Path::to_path_buf).unwrap_or_default();
    let sources = move |name: &str| -> Option<String> {
        let p = PathBuf::from(ide_asm::swf::debug_file_path(name));
        let p = if p.is_absolute() { p } else { dir.join(p) };
        std::fs::read(&p)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let name = input.file_name().map(|n| n.to_string_lossy().into_owned());
    // The movie, for `splashcraft-cli asm` to put the code back into (a SWC's or a bare ABC's has
    // none to go back into).
    let is_swf = matches!(bytes.get(..3), Some(b"FWS" | b"CWS" | b"ZWS"));
    let movie = std::fs::canonicalize(input)
        .ok()
        .filter(|_| is_swf)
        .map(|p| p.to_string_lossy().into_owned());
    let opts = ide_asm::swf::Options {
        swd: swd.as_deref(),
        sources: Some(&sources),
        abc: ide_asm::avm2::Options { pool, strip_debug },
        name: name.as_deref(),
        movie: movie.as_deref(),
    };
    let d = ide_asm::disassemble(&bytes, &opts)?;
    match out {
        Some(p) if p == Path::new("-") => print!("{}", d.text),
        _ => {
            let p = out.map_or_else(
                || input.with_extension(d.kind.extension()),
                Path::to_path_buf,
            );
            std::fs::write(&p, &d.text).map_err(|e| format!("{}: {e}", p.display()))?;
            eprintln!("wrote {}", p.display());
        }
    }
    Ok(())
}

/// ActionScript source from a SWF's code, or from an `.avm1` or `.avm2` listing: ActionScript
/// 1.0 for AVM1 code (one file, `MOVIE.decompiled.as`), ActionScript 3.0 for AVM2 code (a file
/// for each script on a source path, in the folder `MOVIE.decompiled`). `-` prints it all.
pub fn decompile(input: &Path, out: Option<&Path>) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let is_movie = matches!(bytes.get(..3), Some(b"FWS" | b"CWS" | b"ZWS"));
    let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("");
    let listing = if is_movie || ext.eq_ignore_ascii_case("swc") || ext.eq_ignore_ascii_case("abc")
    {
        ide_asm::disassemble(&bytes, &ide_asm::swf::Options::default())?.text
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let err = |e: ide_asm::text::Error| format!("{}: {e}", input.display());
    let to_stdout = out == Some(Path::new("-"));
    if !ide_asm::source::is_avm2(&listing) {
        let text = ide_asm::source::decompile(&listing).map_err(err)?;
        if to_stdout {
            print!("{text}");
        } else {
            let p = out.map_or_else(|| input.with_extension("decompiled.as"), Path::to_path_buf);
            std::fs::write(&p, &text).map_err(|e| format!("{}: {e}", p.display()))?;
            eprintln!("wrote {}", p.display());
        }
        return Ok(());
    }
    if to_stdout {
        print!("{}", ide_asm::source::decompile_any(&listing).map_err(err)?);
        return Ok(());
    }
    let files = ide_asm::source::decompile_avm2(&listing).map_err(err)?;
    let dir = out.map_or_else(|| input.with_extension("decompiled"), Path::to_path_buf);
    let mut not_done = 0;
    for f in &files {
        let p = dir.join(&f.path);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(&p, &f.text).map_err(|e| format!("{}: {e}", p.display()))?;
        not_done += f.failures.len();
    }
    eprintln!("wrote {} files into {}", files.len(), dir.display());
    if not_done > 0 {
        eprintln!("{not_done} methods not decompiled (each says why in a comment)");
    }
    Ok(())
}

/// The listing `input` assembled into a movie: into `into` (a SWF, or an FLA published),
/// else the movie its `.movie` names, else a new one.
pub fn asm(input: &Path, out: Option<&Path>, into: Option<&Path>) -> Result<(), String> {
    let text = std::fs::read_to_string(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let kind = kind_of(input, &text);
    let dir = input.parent().map(Path::to_path_buf).unwrap_or_default();
    let out = out.map_or_else(|| input.with_extension("swf"), Path::to_path_buf);
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let publish = |fla: &Path, file: Option<(&str, &str)>| -> Result<Vec<u8>, String> {
        let doc = std::sync::Arc::new(crate::load_fla(fla)?);
        let opts = crate::publish_options(fla, &out, Vec::new());
        ide_publish::assembly::movie_for(Some(doc), &opts, file).map_err(|errs| {
            let v: Vec<String> = errs
                .iter()
                .map(|m| format!("{} {}", m.location, m.text))
                .collect();
            format!("{}: {}", fla.display(), v.join("; "))
        })
    };
    let fla = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("fla") || e.eq_ignore_ascii_case("xfl"))
    };
    let movie = ide_asm::movie_of(&text);
    let base: Option<Vec<u8>> = match (into, &movie) {
        (Some(p), Some(ide_asm::Movie::Document { file: Some(f) })) if fla(p) => {
            let t = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
            Some(publish(p, Some((f, &t)))?)
        }
        (Some(p), _) if fla(p) => Some(publish(p, None)?),
        (Some(p), _) => Some(read(p)?),
        (None, Some(ide_asm::Movie::Swf(p))) => {
            // Where it was, else beside the listing.
            let p = PathBuf::from(p);
            let near = p.file_name().map(|n| dir.join(n));
            match (p.is_file(), near) {
                (true, _) => Some(read(&p)?),
                (false, Some(n)) if n.is_file() => Some(read(&n)?),
                _ => {
                    return Err(format!(
                        "{}: its movie {} isn't there (--into names another)",
                        input.display(),
                        p.display()
                    ));
                }
            }
        }
        (None, Some(ide_asm::Movie::Document { .. })) => {
            return Err(format!(
                "{}: this code goes into a document: name it with --into DOCUMENT.fla",
                input.display()
            ));
        }
        (None, None) => None,
    };
    // `.include` reads beside the listing.
    let swf = ide_asm::macros::in_folder(input.parent(), || {
        ide_asm::assemble(kind, &text, base.as_deref())
    })
    .map_err(|e| format!("{}: {e}", input.display()))?;
    std::fs::write(&out, &swf).map_err(|e| format!("{}: {e}", out.display()))?;
    eprintln!("wrote {} ({} bytes)", out.display(), swf.len());
    Ok(())
}

/// `.avm2` by its extension or its `.abc` blocks, else `.avm1`.
fn kind_of(input: &Path, text: &str) -> ide_asm::Kind {
    let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("avm2")
        || !ext.eq_ignore_ascii_case("avm1")
            && text.lines().any(|l| l.trim_start().starts_with(".abc"))
    {
        ide_asm::Kind::Avm2
    } else {
        ide_asm::Kind::Avm1
    }
}

/// Each block's bytecode in a file of its own.
pub fn asm_raw(input: &Path, out: Option<&Path>) -> Result<(), String> {
    let text = std::fs::read_to_string(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let stem = out.map_or_else(|| input.with_extension(""), Path::to_path_buf);
    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let write = |p: PathBuf, b: &[u8]| -> Result<(), String> {
        std::fs::write(&p, b).map_err(|e| format!("{}: {e}", p.display()))?;
        eprintln!("wrote {} ({} bytes)", p.display(), b.len());
        Ok(())
    };
    let name = |n: usize, many: bool, e: &str| {
        let s = stem.to_string_lossy();
        PathBuf::from(if many {
            format!("{s}.{n}.{e}")
        } else {
            format!("{s}.{e}")
        })
    };
    if ext == "avm2" {
        let blocks = ide_asm::macros::in_folder(input.parent(), || ide_asm::avm2::assemble(&text))
            .map_err(|e| format!("{}: {e}", input.display()))?;
        let many = blocks.len() > 1;
        for (n, b) in blocks.iter().enumerate() {
            write(name(n + 1, many, "abc"), &as3c_abc::write(&b.abc))?;
        }
    } else {
        let blocks = ide_asm::macros::in_folder(input.parent(), || ide_asm::avm1::assemble(&text))
            .map_err(|e| format!("{}: {e}", input.display()))?;
        for (n, b) in blocks.iter().enumerate() {
            write(name(n + 1, true, "bin"), &b.bytes)?;
        }
    }
    Ok(())
}

/// `splashcraft-cli wasm`: a WebAssembly module as a class in a SWC.
pub fn wasm(
    input: &Path,
    class: Option<String>,
    out: Option<PathBuf>,
    abc: Option<&Path>,
) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let class = class.unwrap_or_else(|| {
        ide_wasm::class_name(&input.file_stem().unwrap_or_default().to_string_lossy())
    });
    let c = ide_wasm::convert(&bytes, &class).map_err(|e| format!("{}: {e}", input.display()))?;
    let write = |p: &Path, b: &[u8]| -> Result<(), String> {
        std::fs::write(p, b).map_err(|e| format!("{}: {e}", p.display()))?;
        eprintln!("wrote {} ({} bytes)", p.display(), b.len());
        Ok(())
    };
    println!("class {class}");
    for m in &c.api {
        println!("  {m}");
    }
    for i in &c.imports {
        println!("  needs {i}");
    }
    if c.wasi {
        println!("  uses the system interface (WASI): see its property wasi");
    }
    if let Some(p) = abc {
        write(p, &c.abc)?;
    }
    let out = out.unwrap_or_else(|| input.with_extension("swc"));
    // Publishing finds the module by its path from the SWC.
    let full = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let dir = full(&out)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let path =
        ide_command::source_path::relative(&full(input).to_string_lossy(), &dir.to_string_lossy());
    write(&out, &c.swc_from(&bytes, &class, &path))
}
