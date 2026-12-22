//! SplashCraft's own ActionScript 3 libraries, for movies made without legacy 5.5's "ActionScript
//! 3.0" configuration folder: `textLayout.swc` (the Text Layout Framework 2.0, which TLF text
//! needs) and `flex.swc` (Flex's `mx.core` classes, which `[Embed]` needs).
//!
//! Both are built from Apache-licensed sources (Apache Flex TLF, Apache Flex SDK), copied
//! unchanged into a folder per library; `libs.txt` says what each library is: its roots,
//! `CONFIG` constants, player target, where its sources come from and which legacy 5.5 SWC it
//! stands in for. As with `crates/playerglobal`, the SWCs are generated and the generator is
//! meant to be run again when the inputs change:
//!
//! ```text
//! cargo run -p aslibs --release -- import textLayout ~/src/flex-tlf   (a checkout of the REV)
//! cargo run -p aslibs --release -- tag REFERENCE_DIR      (deps.tsv)
//! cargo run -p aslibs --release -- build
//! cargo run -p aslibs --release -- compare REFERENCE_DIR
//! ```
//!
//! A library is compiled with as3c (`as3c::compile`, one block per unit as compc writes them)
//! against the built-in `playerglobal.swc` of its target. Unlike playerglobal, the code is the
//! real code: classes a movie uses from these SWCs are linked into it.

use std::collections::HashMap;
use std::sync::Arc;

/// A library `libs.txt` describes.
#[derive(Clone, Debug, Default)]
pub struct Library {
    pub name: String,
    pub swc: String,
    pub target: String,
    pub roots: Vec<String>,
    pub defines: Vec<(String, String, String)>,
    /// (repository, revision, folder, mode `all` / `used`).
    pub import: (String, String, String, String),
    pub reference: String,
    /// `link all`: each script depends on every other (a small library of our own, linked
    /// whole whenever any of it is used).
    pub link_all: bool,
}

/// Parse `libs.txt`.
pub fn parse_libs(text: &str) -> Result<Vec<Library>, String> {
    let mut out: Vec<Library> = Vec::new();
    for (n, l) in text.lines().enumerate() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let (key, rest) = l.split_once(' ').unwrap_or((l, ""));
        let words: Vec<String> = rest.split_whitespace().map(String::from).collect();
        let err = |m: &str| format!("libs.txt:{}: {m}", n + 1);
        if key == "library" {
            out.push(Library {
                name: rest.trim().to_string(),
                ..Default::default()
            });
            continue;
        }
        let lib = out
            .last_mut()
            .ok_or_else(|| err("expected `library NAME` first"))?;
        match key {
            "swc" => lib.swc = rest.trim().to_string(),
            "target" => lib.target = rest.trim().to_string(),
            "roots" => lib.roots.extend(words),
            "define" => {
                for d in words {
                    let (ns, r) = d
                        .split_once("::")
                        .ok_or_else(|| err("define NS::NAME=VALUE"))?;
                    let (name, value) = r
                        .split_once('=')
                        .ok_or_else(|| err("define NS::NAME=VALUE"))?;
                    lib.defines.push((ns.into(), name.into(), value.into()));
                }
            }
            "import" => {
                let [repo, rev, dir, mode] = words.as_slice() else {
                    return Err(err("import REPO REV DIR all|used"));
                };
                lib.import = (repo.clone(), rev.clone(), dir.clone(), mode.clone());
            }
            "reference" => lib.reference = rest.trim().to_string(),
            "link" if rest.trim() == "all" => lib.link_all = true,
            _ => return Err(err(&format!("unknown key {key:?}"))),
        }
    }
    Ok(out)
}

static TEXT_LAYOUT: &[u8] = include_bytes!("../swc/textLayout.swc");
static FLEX: &[u8] = include_bytes!("../swc/flex.swc");
static IK: &[u8] = include_bytes!("../swc/ik.swc");
static LANG: &[u8] = include_bytes!("../swc/lang.swc");

/// A prebuilt SWC by file name (`textLayout.swc`, `flex.swc`).
pub fn swc(file: &str) -> Option<&'static [u8]> {
    match file {
        "textLayout.swc" => Some(TEXT_LAYOUT),
        "flex.swc" => Some(FLEX),
        "ik.swc" => Some(IK),
        "lang.swc" => Some(LANG),
        _ => None,
    }
}

/// Where a library's sources appear to the compiler.
const SRC: &str = "/src";
const PG: &str = "/playerglobal.swc";

/// A source provider that records the files read under [`SRC`] (for `import ... used`).
struct Recording {
    inner: Arc<dyn as3c::SourceProvider>,
    read: std::sync::Mutex<Vec<String>>,
}

impl as3c::SourceProvider for Recording {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let r = self.inner.read(path);
        if r.is_some()
            && let Some(rel) = path.strip_prefix(&format!("{SRC}/"))
        {
            self.read.lock().unwrap().push(rel.to_string());
        }
        r
    }

    fn list_dir(&self, path: &str) -> Option<Vec<String>> {
        self.inner.list_dir(path)
    }
}

/// The result of compiling a library.
#[derive(Debug)]
pub struct Compiled {
    pub blocks: Vec<as3c::AbcBlock>,
    /// The source files the compile read (relative to the library's folder).
    pub files_read: Vec<String>,
}

/// Compile a library's roots from `sources` (relative path → bytes).
pub fn compile(lib: &Library, sources: &HashMap<String, Vec<u8>>) -> Result<Compiled, String> {
    let target = playerglobal::Target::from_folder(&lib.target)
        .ok_or_else(|| format!("{}: unknown target {}", lib.name, lib.target))?;
    let mut mem = as3c::MemoryFs::new();
    for (rel, bytes) in sources {
        mem.insert(&format!("{SRC}/{rel}"), bytes.clone());
    }
    mem.insert(PG, playerglobal::swc(target));
    let fs = Arc::new(Recording {
        inner: Arc::new(mem),
        read: Default::default(),
    });
    let req = as3c::Request {
        target: target.into(),
        global_swc: PG.into(),
        source_paths: vec![SRC.into()],
        strict: true,
        warnings: false,
        config: lib
            .defines
            .iter()
            .map(|(ns, name, value)| as3c::ConfigConstant {
                namespace: ns.clone(),
                name: name.clone(),
                value: value.clone(),
            })
            .collect(),
        roots: lib.roots.clone(),
        merge_abc: false,
        ..Default::default()
    };
    let r = as3c::compile(&req, fs.clone());
    let errors: Vec<String> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity == as3c::Severity::Error)
        .map(|d| {
            format!(
                "{}:{}:{}: {} {}",
                d.unit_id, d.line, d.column, d.code, d.message
            )
        })
        .collect();
    if !errors.is_empty() {
        return Err(format!(
            "{}: {} errors\n{}",
            lib.name,
            errors.len(),
            errors.join("\n")
        ));
    }
    let mut files_read = fs.read.lock().unwrap().clone();
    files_read.sort();
    files_read.dedup();
    Ok(Compiled {
        blocks: r.abc_blocks,
        files_read,
    })
}

/// `deps.tsv` for one library: reference script → (definition, type; `d` for its
/// definitions).
pub fn listed_deps(text: &str, lib: &str) -> HashMap<String, Vec<(String, char)>> {
    let mut out: HashMap<String, Vec<(String, char)>> = HashMap::new();
    for l in text.lines() {
        if l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() == 4
            && f[0] == lib
            && let Some(t) = f[3].chars().next()
        {
            out.entry(f[1].to_string())
                .or_default()
                .push((f[2].to_string(), t));
        }
    }
    out
}

/// Build a library's SWC: one script per compiled unit, named as compc names them
/// (`flashx/textLayout/elements/TextFlow`). Catalog dependencies are the reference's for the
/// script that defines the same definitions (`deps.tsv`), then the computed ones (base classes,
/// interfaces, signature types) it lacks.
pub fn build(
    lib: &Library,
    sources: &HashMap<String, Vec<u8>>,
    deps: &str,
) -> Result<Vec<u8>, String> {
    let compiled = compile(lib, sources)?;
    let listed = listed_deps(deps, &lib.name);
    let mut ref_script: HashMap<&str, &str> = HashMap::new();
    for (script, entries) in &listed {
        for (d, t) in entries {
            if *t == 'd' {
                ref_script.insert(d.as_str(), script.as_str());
            }
        }
    }
    let mut parts = Vec::new();
    let mut def_script: HashMap<String, usize> = HashMap::new();
    for b in &compiled.blocks {
        let f = as3c_abc::read(&b.bytes).map_err(|e| format!("{}: {}: {e}", lib.name, b.name))?;
        let defs = playerglobal::build::definitions(&f);
        for d in &defs {
            def_script.insert(d.clone(), parts.len());
        }
        parts.push((b.name.replace('.', "/"), defs, f, b.bytes.clone()));
    }
    let mut scripts = Vec::new();
    for (k, (name, defs, f, bytes)) in parts.iter().enumerate() {
        let mut refs: Vec<&str> = Vec::new();
        for d in defs {
            if let Some(r) = ref_script.get(d.as_str())
                && !refs.contains(r)
            {
                refs.push(r);
            }
        }
        let deps = if refs.is_empty() {
            playerglobal::build::dependencies(f, &def_script, k)
        } else {
            let mut deps: Vec<(String, char)> = Vec::new();
            for r in refs {
                for (d, t) in &listed[r] {
                    // Dependencies on the player's classes stay: the compiler finds them in
                    // playerglobal.
                    if *t != 'd'
                        && !deps.iter().any(|(x, y)| x == d && y == t)
                        && def_script.get(d) != Some(&k)
                    {
                        deps.push((d.clone(), *t));
                    }
                }
            }
            // Ours can depend on more (Apache Flex's classes implement newer interfaces).
            for d in playerglobal::build::dependencies(f, &def_script, k) {
                if !deps.contains(&d) {
                    deps.push(d);
                }
            }
            deps
        };
        let mut deps = deps;
        if lib.link_all {
            for (j, (_, other, _, _)) in parts.iter().enumerate() {
                if j == k {
                    continue;
                }
                for d in other {
                    if !deps.iter().any(|(x, _)| x == d) {
                        deps.push((d.clone(), 'e'));
                    }
                }
            }
        }
        scripts.push(playerglobal::build::ScriptOut {
            name: name.clone(),
            defs: defs.clone(),
            deps,
            abc: bytes.clone(),
        });
    }
    Ok(playerglobal::build::write_swc(&scripts, &[]))
}

/// A library's sources from a folder on disk: every `.as` file (relative path → bytes).
pub fn read_sources(dir: &std::path::Path) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut out = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "as") {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&p).map_err(|e| e.to_string())?);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libs_txt_parses() {
        let libs = parse_libs(include_str!("../libs.txt")).unwrap();
        assert_eq!(libs.len(), 4);
        assert_eq!(libs[0].name, "textLayout");
        assert_eq!(libs[0].defines.len(), 2);
        assert!(libs[1].roots.len() > 40);
        assert_eq!(libs[2].name, "ik");
        assert!(libs[2].link_all && !libs[0].link_all);
        assert_eq!(libs[3].name, "lang");
        assert!(libs[3].reference.is_empty());
    }
}
