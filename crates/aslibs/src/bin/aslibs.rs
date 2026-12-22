//! The generator of SplashCraft's library SWCs (see the crate documentation and libs.txt).
//!
//! ```text
//! aslibs import LIBRARY CHECKOUT   copy the library's sources from a checkout of its repository
//!                                  (`all`: every .as file of the folder; `used`: only the files
//!                                  its roots need)
//! aslibs tag REFERENCE_DIR         rewrite deps.tsv from the reference SWCs
//! aslibs build [LIBRARY...]        rewrite swc/
//! aslibs compare REFERENCE_DIR [LIBRARY...] [--lines]
//!                                  how our API differs from the reference SWC's
//! ```
//!
//! REFERENCE_DIR is legacy 5.5's "ActionScript 3.0" configuration folder.

use aslibs::{Library, parse_libs, read_sources};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn libs() -> Result<Vec<Library>, String> {
    parse_libs(&std::fs::read_to_string(crate_dir().join("libs.txt")).map_err(|e| e.to_string())?)
}

fn deps_text() -> String {
    std::fs::read_to_string(crate_dir().join("deps.tsv")).unwrap_or_default()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("import") if args.len() == 3 => import(&args[1], Path::new(&args[2])),
        Some("tag") if args.len() == 2 => tag(Path::new(&args[1])),
        Some("build") => build(&args[1..]),
        Some("compare") if args.len() >= 2 => compare(Path::new(&args[1]), &args[2..]),
        _ => Err("usage: aslibs import LIBRARY CHECKOUT | tag REFERENCE_DIR | build [LIBRARY...] | compare REFERENCE_DIR [LIBRARY...] [--lines]".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn find(name: &str) -> Result<Library, String> {
    libs()?
        .into_iter()
        .find(|l| l.name == name)
        .ok_or_else(|| format!("no library {name} in libs.txt"))
}

/// The include files a source names (`include "x.as"`), relative to `rel`'s folder.
fn includes(rel: &str, text: &str) -> Vec<String> {
    let dir = rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut out = Vec::new();
    for l in text.lines() {
        let t = l.trim();
        if let Some(rest) = t.strip_prefix("include \"")
            && let Some(spec) = rest.split('"').next()
        {
            let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
            for p in spec.split('/') {
                match p {
                    ".." => {
                        parts.pop();
                    }
                    "." | "" => {}
                    p => parts.push(p),
                }
            }
            out.push(parts.join("/"));
        }
    }
    out
}

fn import(name: &str, checkout: &Path) -> Result<(), String> {
    let lib = find(name)?;
    let (repo, rev, folder, mode) = &lib.import;
    let src = checkout.join(folder);
    if !src.is_dir() {
        return Err(format!(
            "{}: not a checkout of {repo} (no {folder})",
            checkout.display()
        ));
    }
    let all = read_sources(&src)?;
    let files: Vec<String> = match mode.as_str() {
        "all" => all.keys().cloned().collect(),
        "used" => {
            let compiled = aslibs::compile(&lib, &all)?;
            // The files read, and what they include.
            let mut set: HashSet<String> = compiled.files_read.into_iter().collect();
            let mut todo: Vec<String> = set.iter().cloned().collect();
            while let Some(f) = todo.pop() {
                if let Some(text) = all.get(&f) {
                    for inc in includes(&f, &String::from_utf8_lossy(text)) {
                        if all.contains_key(&inc) && set.insert(inc.clone()) {
                            todo.push(inc);
                        }
                    }
                }
            }
            set.into_iter().collect()
        }
        m => return Err(format!("libs.txt: import mode {m:?} is not all or used")),
    };
    let dest = crate_dir().join(&lib.name);
    if dest.is_dir() {
        // Replace the old copy's sources (keep README, LICENSE, NOTICE).
        for f in read_sources(&dest)?.keys() {
            std::fs::remove_file(dest.join(f)).map_err(|e| e.to_string())?;
        }
    }
    for f in &files {
        let to = dest.join(f);
        std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&to, &all[f]).map_err(|e| e.to_string())?;
    }
    for extra in ["LICENSE", "NOTICE"] {
        if let Ok(b) = std::fs::read(checkout.join(extra)) {
            std::fs::write(dest.join(extra), b).map_err(|e| e.to_string())?;
        }
    }
    let commit = std::process::Command::new("git")
        .args([
            "-C",
            &checkout.to_string_lossy(),
            "log",
            "-1",
            "--format=%H %ad",
            "--date=short",
        ])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();
    let readme = format!(
        "# {name} sources\n\nThe sources of SplashCraft's `{swc}` (see `../libs.txt` and `../src/lib.rs`), copied unchanged by\n`aslibs import {name} CHECKOUT` from {repo} (revision `{rev}`, commit `{}`), folder\n`{folder}` ({} files, mode `{mode}`). Licensed under the Apache License 2.0: see `LICENSE` and\n`NOTICE`.\n",
        commit.trim(),
        files.len(),
        swc = lib.swc
    );
    std::fs::write(dest.join("README.md"), readme).map_err(|e| e.to_string())?;
    println!("{}: {} files from {}", lib.name, files.len(), src.display());
    Ok(())
}

fn reference_swc(refdir: &Path, lib: &Library) -> Result<Vec<u8>, String> {
    let p = refdir.join(&lib.reference);
    std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
}

fn tag(refdir: &Path) -> Result<(), String> {
    let mut out = String::from(
        "# Catalog dependencies of the reference SWCs' scripts: LIBRARY<TAB>SCRIPT<TAB>DEFINITION<TAB>TYPE\n# (i, s, e, n; d lists the script's definitions). Written by `aslibs tag REFERENCE_DIR`.\n",
    );
    let mut n = 0;
    for lib in libs()? {
        // Our own libraries (fl.ik, fl.lang) may have no reference SWC.
        if lib.reference.is_empty() {
            continue;
        }
        let data = reference_swc(refdir, &lib)?;
        let swc = as3c::swc::read_swc(&data).map_err(|e| e.0)?;
        for l in &swc.catalog.libraries {
            for sc in &l.scripts {
                for d in &sc.defs {
                    out.push_str(&format!("{}\t{}\t{d}\td\n", lib.name, sc.name));
                }
                for (d, t) in &sc.deps {
                    out.push_str(&format!("{}\t{}\t{d}\t{t}\n", lib.name, sc.name));
                    n += 1;
                }
            }
        }
    }
    std::fs::write(crate_dir().join("deps.tsv"), out).map_err(|e| e.to_string())?;
    println!("deps.tsv: {n} dependencies");
    Ok(())
}

fn build(only: &[String]) -> Result<(), String> {
    let deps = deps_text();
    for lib in libs()? {
        if !only.is_empty() && !only.contains(&lib.name) {
            continue;
        }
        let sources = read_sources(&crate_dir().join(&lib.name))?;
        let swc = aslibs::build(&lib, &sources, &deps)?;
        std::fs::write(crate_dir().join("swc").join(&lib.swc), &swc).map_err(|e| e.to_string())?;
        println!("{}: {} bytes", lib.swc, swc.len());
    }
    Ok(())
}

fn api(data: &[u8]) -> Result<Vec<String>, String> {
    playerglobal::reference::api_lines(data)
}

fn compare(refdir: &Path, args: &[String]) -> Result<(), String> {
    let lines = args.iter().any(|a| a == "--lines");
    let only: Vec<&String> = args.iter().filter(|a| *a != "--lines").collect();
    for lib in libs()? {
        if (!only.is_empty() && !only.contains(&&lib.name)) || lib.reference.is_empty() {
            continue;
        }
        let theirs = api(&reference_swc(refdir, &lib)?)?;
        let ours =
            api(&std::fs::read(crate_dir().join("swc").join(&lib.swc))
                .map_err(|e| e.to_string())?)?;
        let by: BTreeMap<String, Vec<String>> = playerglobal::reference::compare(&theirs, &ours);
        let minus: usize = by
            .values()
            .map(|v| v.iter().filter(|l| l.starts_with('-')).count())
            .sum();
        let plus: usize = by
            .values()
            .map(|v| v.iter().filter(|l| l.starts_with('+')).count())
            .sum();
        println!(
            "== {}: reference {} lines, ours {}; only reference {minus}, only ours {plus}, definitions differing {}",
            lib.swc,
            theirs.len(),
            ours.len(),
            by.len()
        );
        if lines {
            for v in by.values() {
                for l in v {
                    println!("{l}");
                }
            }
        }
    }
    Ok(())
}
