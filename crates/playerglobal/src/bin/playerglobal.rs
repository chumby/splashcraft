//! The generator of SplashCraft's playerglobal.swc files (see the crate documentation).
//!
//! ```text
//! playerglobal import RUFFLE_CHECKOUT      copy Ruffle's core/src/avm2/globals/**/*.as into as3/
//! playerglobal tag REFERENCE_DIR           rewrite api-tags.tsv, deps.tsv, signatures.tsv
//!                                          from reference SWCs
//! playerglobal build [TARGET...]            rewrite swc/ from the inputs
//! playerglobal dump TARGET DIR             write the sources as the compiler sees them, and
//!                                          DIR/asc.sh to compile them with ASC (to compare)
//! playerglobal verify REFERENCE_DIR CORPUS_DIR [TARGET...]
//!                                          compile every Test.as under CORPUS_DIR (as a root
//!                                          class on its folder) against the reference SWC and
//!                                          ours: diagnostics and ABC must be the same
//! playerglobal compare REFERENCE_DIR [TARGET...] [--owner PREFIX]
//!                                          how our API differs from the reference SWCs'
//! ```
//!
//! REFERENCE_DIR holds `FP9/`, `FP10/`, `FP10.2/`, `Fl40/` with a `playerglobal.swc` each, and
//! those of the later players of `reference::LATER` (10.3, 11.5 to 11.7; `tag` needs them all)
//! (legacy 5.5's `Common/Configuration/ActionScript 3.0`). Run from anywhere; the inputs are found
//! next to this crate's manifest. Typical update:
//!
//! ```text
//! cargo run -p playerglobal --release -- import ~/ruffle
//! cargo run -p playerglobal --release -- tag REFERENCE_DIR
//! cargo run -p playerglobal --release -- build
//! cargo run -p playerglobal --release -- compare REFERENCE_DIR
//! ```
//!
//! An edit of edits.txt that no longer applies to a new Ruffle stops `tag` and `build` with
//! its line number.

use playerglobal::{InputFiles, Target, reference, source};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("import") if args.len() == 2 => import(Path::new(&args[1])),
        Some("tag") if args.len() == 2 => tag(Path::new(&args[1])),
        Some("build") => build(&args[1..]),
        Some("compare") if args.len() >= 2 => compare(&args[1..]),
        Some("dump") if args.len() == 3 => dump(&args[1], Path::new(&args[2])),
        Some("verify") if args.len() >= 3 => verify(Path::new(&args[1]), Path::new(&args[2]), &args[3..]),
        _ => Err("usage: playerglobal import RUFFLE_CHECKOUT | tag REFERENCE_DIR | build [TARGET...] | dump TARGET DIR | verify REFERENCE_DIR CORPUS_DIR [TARGET...] | compare REFERENCE_DIR [TARGET...] [--owner PREFIX]".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn import(ruffle: &Path) -> Result<(), String> {
    let globals = ruffle.join("core/src/avm2/globals");
    if !globals.is_dir() {
        return Err(format!("{}: not a Ruffle checkout", ruffle.display()));
    }
    let dest = crate_dir().join("as3");
    // Remove the old .as files (Ruffle may have dropped some), keep README and licence.
    let mut removed = 0;
    for f in walk(&dest)? {
        if f.extension().is_some_and(|x| x == "as") {
            std::fs::remove_file(&f).map_err(|e| e.to_string())?;
            removed += 1;
        }
    }
    let mut copied = 0;
    for f in walk(&globals)? {
        if f.extension().is_some_and(|x| x == "as") {
            let rel = f.strip_prefix(&globals).unwrap();
            let to = dest.join(rel);
            std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::copy(&f, &to).map_err(|e| format!("{}: {e}", f.display()))?;
            copied += 1;
        }
    }
    std::fs::copy(ruffle.join("LICENSE.md"), dest.join("LICENSE-RUFFLE.md"))
        .map_err(|e| e.to_string())?;
    // Remove directories left empty.
    for d in walk_dirs(&dest)?.into_iter().rev() {
        let _ = std::fs::remove_dir(&d);
    }
    let rev = std::process::Command::new("git")
        .args([
            "-C",
            &ruffle.to_string_lossy(),
            "log",
            "-1",
            "--format=%h %s",
        ])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();
    println!(
        "as3/: removed {removed}, copied {copied} files from {} ({})",
        globals.display(),
        rev.trim()
    );
    println!("update the commit in as3/README.md, then run `tag` and `build`");
    Ok(())
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                stack.push(p)
            } else {
                out.push(p)
            }
        }
    }
    out.sort();
    Ok(out)
}

fn walk_dirs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                out.push(p.clone());
                stack.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn reference_names(dir: &Path) -> Result<HashMap<&'static str, reference::Names>, String> {
    let mut refs = HashMap::new();
    for v in reference::VERSIONS {
        let p = dir.join(v).join("playerglobal.swc");
        let data = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        refs.insert(v, reference::names(&reference::api_lines(&data)?));
    }
    // The later players' correct Ruffle's version tags (when they are there).
    for (v, _) in reference::LATER {
        if let Ok(data) = std::fs::read(dir.join(v).join("playerglobal.swc")) {
            refs.insert(v, reference::names(&reference::api_lines(&data)?));
        }
    }
    // AIR's SWCs say which of the rest are AIR's (when they are there).
    for v in ["AIR2.5", "AIR2.6"] {
        if let Ok(data) = std::fs::read(dir.join(v).join("airglobal.swc")) {
            refs.insert(v, reference::names(&reference::api_lines(&data)?));
        }
    }
    Ok(refs)
}

const TAGS_HEADER: &str =
    "# Version tags for declarations of as3/ (after edits.txt) whose tag differs from Ruffle's:
# OWNER<TAB>MEMBER<TAB>API. MEMBER is empty for the definition itself, else `[static ]name` with
# protected:: / AS3:: / flash_proxy:: for those namespaces. API is Ruffle's numbering (660 +
# ApiVersion index: 662 SWF Player 10.0, 667 10.1, 670 10.2, 661 AIR, 674 SWF Player 11.0, then 2
# more for each 11.x; 750 and 751: AIR 2.5 or 2.6, and players from 11.0; 760: none).
# `-` means no tag (every version).
#
# Written by `playerglobal tag REFERENCE_DIR` from which reference playerglobal.swc has each name.
";

const DEPS_HEADER: &str = "# Catalog dependencies per target and script: TARGET<TAB>SCRIPT<TAB>DEFINITION<TAB>TYPE (i base
# class or interface, s signature, e expression, n namespace), as the reference playerglobal.swc
# lists them; type d lists the script's definitions (our script that has a definition takes the
# dependencies of the reference script that has it); script <components> with type c lists the
# catalog's components. Written by `playerglobal tag REFERENCE_DIR`.
";

const SIGS_HEADER: &str =
    "# The API of each definition per target: TARGETS<TAB>LINE, LINE as `as3c api-dump` prints it,
# from the reference playerglobal.swc of each target (legacy 5.5's internal names left out). The
# build makes our declarations match. Written by `playerglobal tag REFERENCE_DIR`.
";

fn tag(refdir: &Path) -> Result<(), String> {
    let inputs = InputFiles::load(&crate_dir())?;
    let edits = source::parse_edits(&inputs.edits)?;
    let refs = reference_names(refdir)?;
    let (table, stats) = reference::tag_table(&inputs.sources()?, &edits, &refs)?;
    std::fs::write(crate_dir().join("api-tags.tsv"), table.to_tsv(TAGS_HEADER))
        .map_err(|e| e.to_string())?;
    let mut deps = String::from(DEPS_HEADER);
    let mut n = 0;
    for t in Target::REFERENCED {
        let p = refdir.join(t.folder()).join(t.file_name());
        let data = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        for (script, def, ty) in reference::catalog_deps(&data)? {
            deps.push_str(&format!("{}\t{script}\t{def}\t{ty}\n", t.folder()));
            n += 1;
        }
    }
    std::fs::write(crate_dir().join("deps.tsv"), deps).map_err(|e| e.to_string())?;
    println!("deps.tsv: {n} dependencies");
    let mut all = Vec::new();
    let later = (reference::LATER.iter()).filter_map(|(v, _)| Target::from_folder(v));
    for t in Target::REFERENCED.into_iter().chain(later) {
        let p = refdir.join(t.folder()).join(t.file_name());
        let data = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let lines: Vec<String> = reference::api_lines_with_vectors(&data)?
            .into_iter()
            .filter(|l| !reference::ignored(l))
            .collect();
        all.push((t.folder(), lines));
    }
    let sigs = playerglobal::reconcile::Signatures::to_tsv(&all, SIGS_HEADER);
    std::fs::write(crate_dir().join("signatures.tsv"), &sigs).map_err(|e| e.to_string())?;
    println!("signatures.tsv: {} lines", sigs.lines().count());
    println!(
        "api-tags.tsv: {} entries ({} definitions, {} members; {} change Ruffle's tag)",
        table.tags.len(),
        stats.definitions,
        stats.members,
        stats.retagged
    );
    Ok(())
}

fn build(only: &[String]) -> Result<(), String> {
    let inputs = InputFiles::load(&crate_dir())?;
    let targets: Vec<Target> = (Target::ALL.into_iter())
        .filter(|t| only.is_empty() || only.iter().any(|o| o == t.folder()))
        .collect();
    for (&t, b) in targets.iter().zip(inputs.build_all(&targets)) {
        let b = b?;
        let path = crate_dir().join("swc").join(t.folder()).join(t.file_name());
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, &b.swc).map_err(|e| e.to_string())?;
        println!(
            "{}: {} scripts, {} bytes; signatures.tsv created {} definitions, removed {}",
            t.folder(),
            b.scripts.len(),
            b.swc.len(),
            b.created.len(),
            b.removed.len()
        );
        if t == Target::Fp9 {
            for k in &b.unused_tags {
                println!(
                    "  api-tags.tsv entry matches no declaration: {}\t{}",
                    k.owner, k.member
                );
            }
        }
    }
    Ok(())
}

fn dump(target: &str, dir: &Path) -> Result<(), String> {
    let t = Target::from_folder(target).ok_or_else(|| format!("unknown target {target}"))?;
    let inputs = InputFiles::load(&crate_dir())?;
    let all: Vec<String> = inputs.sources()?.into_iter().map(|(rel, _)| rel).collect();
    let src = crate_dir().join("as3");
    let read = |p: &str| std::fs::read(src.join(p)).ok();
    let inp = playerglobal::Inputs {
        read: &read,
        edits: &inputs.edits,
        scripts: &inputs.scripts,
        tags: &inputs.tags,
        deps: &inputs.deps,
        signatures: &inputs.signatures,
    };
    let files = playerglobal::build::processed_sources(t, &inp, &all)?;
    let mut programs = Vec::new();
    for (rel, text) in &files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&p, text).map_err(|e| e.to_string())?;
        if rel.starts_with("__scripts__/") {
            programs.push(format!("\"$d/{rel}\""));
        }
    }
    let config: Vec<String> = playerglobal::build::config_args(t)
        .into_iter()
        .map(|c| format!("-config {c}"))
        .collect();
    let sh = format!(
        "#!/bin/sh\n# ASC's ScriptCompiler on these files: asc.sh ASC_CLASSPATH OUT_DIR\nd=$(cd \"$(dirname \"$0\")\" && pwd)\nexec java -cp \"$1\" macromedia.asc.embedding.ScriptCompiler -builtin {} -outdir \"$2\" -out playerglobal {}\n",
        config.join(" "),
        programs.join(" ")
    );
    std::fs::write(dir.join("asc.sh"), sh).map_err(|e| e.to_string())?;
    println!("{}: {} files in {}", t.folder(), files.len(), dir.display());
    Ok(())
}

fn verify(refdir: &Path, corpus: &Path, only: &[String]) -> Result<(), String> {
    use std::sync::Arc;
    let mut dirs: Vec<PathBuf> = walk(corpus)?
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "Test.as"))
        .filter_map(|p| p.parent().map(Path::to_path_buf))
        .collect();
    dirs.sort();
    let fs: Arc<dyn as3c::SourceProvider> = Arc::new(as3c::DiskFs);
    let mut failed = false;
    for t in Target::ALL {
        // References exist for some targets only.
        if !refdir.join(t.folder()).join(t.file_name()).exists() {
            continue;
        }
        if !only.is_empty() && !only.iter().any(|o| o == t.folder()) {
            continue;
        }
        let theirs = refdir
            .join(t.folder())
            .join(t.file_name())
            .to_string_lossy()
            .into_owned();
        let ours = crate_dir()
            .join("swc")
            .join(t.folder())
            .join(t.file_name())
            .to_string_lossy()
            .into_owned();
        let (mut same, mut diag, mut blocks) = (0, Vec::new(), Vec::new());
        for d in &dirs {
            let run = |swc: &str| {
                let req = as3c::Request {
                    target: t.into(),
                    global_swc: swc.to_string(),
                    source_paths: vec![d.to_string_lossy().into_owned()],
                    strict: true,
                    roots: vec!["Test".into()],
                    ..Default::default()
                };
                let r = as3c::compile(&req, fs.clone());
                // Diagnostics from inside the SWC name its path: compare the rest.
                let diags: Vec<String> = r
                    .diagnostics
                    .iter()
                    .map(|x| {
                        format!(
                            "{}:{}:{}: {} {}",
                            x.unit_id.replace(swc, "SWC"),
                            x.line,
                            x.column,
                            x.code,
                            x.message
                        )
                    })
                    .collect();
                let abc: Vec<Vec<u8>> = r.abc_blocks.iter().map(|b| b.bytes.clone()).collect();
                (diags, abc)
            };
            let (a, b) = (run(&theirs), run(&ours));
            if a.0 != b.0 {
                let first =
                    a.0.iter()
                        .zip(&b.0)
                        .find(|(x, y)| x != y)
                        .map(|(x, y)| format!("- {x}\n    + {y}"));
                diag.push(format!(
                    "{}\n    {}",
                    d.display(),
                    first.unwrap_or_else(|| format!("{} vs {} diagnostics", a.0.len(), b.0.len()))
                ));
            } else if a.1 != b.1 {
                blocks.push(d.display().to_string());
            } else {
                same += 1;
            }
        }
        println!(
            "== {}: {} compiles, {same} identical, {} diagnostics differ, {} only ABC differs",
            t.folder(),
            dirs.len(),
            diag.len(),
            blocks.len()
        );
        for x in diag.iter().take(10) {
            println!("  {x}");
        }
        for x in blocks.iter().take(10) {
            println!("  ABC: {x}");
        }
        failed |= !diag.is_empty();
    }
    if failed {
        Err("diagnostics differ".into())
    } else {
        Ok(())
    }
}

fn compare(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let owner = match args.iter().position(|a| a == "--owner") {
        Some(i) if i + 1 < args.len() => {
            let o = args.remove(i + 1);
            args.remove(i);
            Some(o)
        }
        _ => None,
    };
    let refdir = PathBuf::from(&args[0]);
    let targets: Vec<Target> = if args.len() > 1 {
        args[1..]
            .iter()
            .map(|a| Target::from_folder(a).ok_or_else(|| format!("unknown target {a}")))
            .collect::<Result<_, _>>()?
    } else {
        (Target::ALL.into_iter())
            .filter(|t| refdir.join(t.folder()).join(t.file_name()).exists())
            .collect()
    };
    for t in targets {
        let p = refdir.join(t.folder()).join(t.file_name());
        let theirs =
            reference::api_lines(&std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?)?;
        let mine = crate_dir().join("swc").join(t.folder()).join(t.file_name());
        let ours = reference::api_lines(
            &std::fs::read(&mine).map_err(|e| format!("{}: {e}", mine.display()))?,
        )?;
        let by = reference::compare(&theirs, &ours);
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
            t.folder(),
            theirs.len(),
            ours.len(),
            by.len()
        );
        if let Some(o) = &owner {
            for (k, lines) in &by {
                if k.starts_with(o.as_str()) {
                    for l in lines {
                        println!("{l}");
                    }
                }
            }
        }
    }
    Ok(())
}
