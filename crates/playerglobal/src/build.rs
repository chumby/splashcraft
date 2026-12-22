//! Building a target's `playerglobal.swc` from the inputs: the sources through
//! [`crate::source`], compiled by [`as3c::script`] (ASC's ScriptCompiler, `-builtin`) as one
//! program per script of `scripts.txt`, then split into one declarations-only ABC block per
//! script with its catalog definitions and dependencies.

use crate::Target;
use crate::source::{self, Edit, Key, TagTable};
use as3c_abc::model::{AbcFile, Multiname, TraitData, kind};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What a build reads.
#[allow(missing_debug_implementations)]
pub struct Inputs<'a> {
    /// A file of `as3/` by its relative path (`flash/display/Sprite.as`).
    pub read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// `edits.txt`.
    pub edits: &'a str,
    /// `scripts.txt`.
    pub scripts: &'a str,
    /// `api-tags.tsv`.
    pub tags: &'a str,
    /// `deps.tsv`.
    pub deps: &'a str,
    /// `signatures.tsv`.
    pub signatures: &'a str,
}

/// One script of the SWC.
#[derive(Clone, Debug)]
pub struct ScriptOut {
    pub name: String,
    pub defs: Vec<String>,
    /// (definition, `i` or `s`).
    pub deps: Vec<(String, char)>,
    pub abc: Vec<u8>,
}

#[derive(Debug)]
pub struct Built {
    pub swc: Vec<u8>,
    pub scripts: Vec<ScriptOut>,
    /// Entries of api-tags.tsv no declaration matched.
    pub unused_tags: Vec<Key>,
    /// Definitions the signature table removed (the reference does not have them).
    pub removed: Vec<String>,
    /// Definitions only the signature table has, created.
    pub created: Vec<String>,
}

/// The `CONFIG::API_n` constants are defined for these versions; a tag outside is an error.
const API_RANGE: std::ops::RangeInclusive<u32> = 660..=760;
/// The sources' names in diagnostics: `/as3/<path>`; the generated per-script programs are in
/// `/as3/__scripts__/`.
const ROOT: &str = "/as3/";
const WRAPPERS: &str = "/as3/__scripts__/";
/// The classes legacy 5.5's catalog lists as `<components>` (the compiler loads them first).
/// deps.tsv's pseudo script for the catalog's `<components>` (type `c`).
pub const COMPONENTS_SCRIPT: &str = "<components>";
const COMPONENTS: [&str; 8] = [
    "Array", "Boolean", "Class", "Date", "Function", "Number", "Object", "String",
];

/// The scripts: (name, files) in compile order: the groups of `scripts.txt`, then every other
/// file `globals.as` includes (after the edits).
pub fn script_list(inputs: &Inputs, edits: &[Edit]) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut grouped = HashSet::new();
    for (n, l) in inputs.scripts.lines().enumerate() {
        let l = l.trim();
        if l.is_empty()
            || l.starts_with('#')
            || l.split(':').next().is_some_and(|h| h.ends_with(" deps"))
        {
            continue;
        }
        let Some((name, files)) = l.split_once(':') else {
            return Err(format!("scripts.txt:{}: expected `NAME: FILE...`", n + 1));
        };
        let files: Vec<String> = files.split_whitespace().map(String::from).collect();
        grouped.extend(files.iter().cloned());
        out.push((name.trim().to_string(), files));
    }
    let globals = read_edited(inputs, edits, "globals.as")?;
    for l in globals.lines() {
        let l = l.trim();
        let Some(rest) = l.strip_prefix("include \"") else {
            continue;
        };
        let Some(file) = rest.split('"').next() else {
            continue;
        };
        if grouped.contains(file) {
            return Err(format!(
                "{file} is in a scripts.txt group and included by globals.as"
            ));
        }
        out.push((
            file.trim_end_matches(".as").to_string(),
            vec![file.to_string()],
        ));
    }
    Ok(out)
}

/// The extra dependencies of `scripts.txt` (`NAME deps: DEF:T ...`): script name → (def, type).
pub fn extra_deps(scripts: &str) -> Result<HashMap<String, Vec<(String, char)>>, String> {
    let mut out: HashMap<String, Vec<(String, char)>> = HashMap::new();
    for (n, l) in scripts.lines().enumerate() {
        let l = l.trim();
        let Some((head, rest)) = l.split_once(':') else {
            continue;
        };
        let Some(name) = head.strip_suffix(" deps") else {
            continue;
        };
        if l.starts_with('#') {
            continue;
        }
        for d in rest.split_whitespace() {
            let (def, t) = d
                .rsplit_once(':')
                .ok_or_else(|| format!("scripts.txt:{}: expected DEF:TYPE, not {d:?}", n + 1))?;
            let t = match t {
                "i" | "s" | "e" | "n" => t.chars().next().unwrap(),
                _ => {
                    return Err(format!(
                        "scripts.txt:{}: dependency type {t:?} is not i, s, e or n",
                        n + 1
                    ));
                }
            };
            out.entry(name.trim().to_string())
                .or_default()
                .push((def.to_string(), t));
        }
    }
    Ok(out)
}

/// `deps.tsv` for one target: script → (definition, type), in order.
pub fn listed_deps(
    text: &str,
    target: Target,
) -> Result<HashMap<String, Vec<(String, char)>>, String> {
    let mut out: HashMap<String, Vec<(String, char)>> = HashMap::new();
    for (n, l) in text.lines().enumerate() {
        if l.trim().is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() != 4 {
            return Err(format!(
                "deps.tsv:{}: expected TARGET, SCRIPT, DEFINITION, TYPE",
                n + 1
            ));
        }
        if f[0] != target.table_folder() {
            continue;
        }
        let t = f[3]
            .chars()
            .next()
            .filter(|c| "isencd".contains(*c))
            .ok_or_else(|| format!("deps.tsv:{}: bad type", n + 1))?;
        out.entry(f[1].to_string())
            .or_default()
            .push((f[2].to_string(), t));
    }
    Ok(out)
}

fn read_edited(inputs: &Inputs, edits: &[Edit], rel: &str) -> Result<String, String> {
    let bytes = (inputs.read)(rel).ok_or_else(|| format!("{rel}: not found"))?;
    source::apply_edits(rel, &String::from_utf8_lossy(&bytes), edits)
}

fn wrapper_name(script: &str) -> String {
    format!("{}.as", script.replace('/', "."))
}

/// Resolves includes under `as3/` through the source pipeline, and the wrappers.
struct Resolver<'a> {
    inputs: &'a Inputs<'a>,
    edits: &'a [Edit],
    tags: &'a TagTable,
    target: Target,
    wrappers: HashMap<String, String>,
    used: std::cell::RefCell<HashSet<Key>>,
    error: std::cell::RefCell<Option<String>>,
}

impl Resolver<'_> {
    fn source(&self, rel: &str) -> Result<String, String> {
        let text = read_edited(self.inputs, self.edits, rel)?;
        let (text, used) = self.tags.apply(&text);
        self.used.borrow_mut().extend(used);
        let text = source::preprocess(&text, self.target).map_err(|e| format!("{rel}: {e}"))?;
        Ok(source::config_attributes(&text))
    }
}

impl as3c_syntax::IncludeResolver for Resolver<'_> {
    fn resolve(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        let dir = from.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
        for p in filespec.split('/') {
            match p {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                p => parts.push(p),
            }
        }
        let full = format!("/{}", parts.join("/"));
        let rel = full.strip_prefix(ROOT).unwrap_or(&full);
        match self.source(rel) {
            Ok(t) => Ok((full, t.into_bytes())),
            Err(e) => {
                self.error.borrow_mut().get_or_insert(e);
                Err(full)
            }
        }
    }
}

/// The files a build compiles, as the compiler sees them: the per-script programs
/// (`__scripts__/NAME.as`, in compile order) and every source after the pipeline, by path under
/// `as3/`. For comparing with another compiler (`playerglobal dump`).
pub fn processed_sources(
    target: Target,
    inputs: &Inputs,
    all: &[String],
) -> Result<Vec<(String, String)>, String> {
    let edits = source::parse_edits(inputs.edits)?;
    let tags = TagTable::parse(inputs.tags)?;
    let scripts = script_list(inputs, &edits)?;
    let resolver = Resolver {
        inputs,
        edits: &edits,
        tags: &tags,
        target,
        wrappers: HashMap::new(),
        used: Default::default(),
        error: Default::default(),
    };
    let mut out = Vec::new();
    for (name, srcs) in &scripts {
        let text: String = srcs
            .iter()
            .map(|f| format!("include \"../{f}\"\n"))
            .collect();
        out.push((format!("__scripts__/{}", wrapper_name(name)), text));
    }
    for rel in all {
        out.push((rel.clone(), resolver.source(rel)?));
    }
    Ok(out)
}

/// The `CONFIG::` constants of a target, as ASC's `-config` arguments (`CONFIG::API_660=true`).
pub fn config_args(target: Target) -> Vec<String> {
    API_RANGE
        .map(|n| format!("CONFIG::API_{n}={}", target.has_api(n)))
        .collect()
}

/// The sources compiled for a target, before the signature table.
struct Compiled {
    file: AbcFile,
    script_names: Vec<String>,
    /// The generated programs' names and their scripts'.
    wrappers: HashMap<String, String>,
    /// The entries of api-tags.tsv that matched.
    used: HashSet<Key>,
}

impl Compiled {
    /// Its API lines by definition.
    fn api(&self) -> std::collections::BTreeMap<String, Vec<String>> {
        crate::reconcile::by_owner(as3c_abc::api::api_lines(std::slice::from_ref(&self.file)))
    }
}

fn compile(target: Target, inputs: &Inputs) -> Result<Compiled, String> {
    let edits = source::parse_edits(inputs.edits)?;
    let tags = TagTable::parse(inputs.tags)?;
    let scripts = script_list(inputs, &edits)?;
    let mut wrappers = HashMap::new();
    let mut files = Vec::new();
    for (name, srcs) in &scripts {
        let w = wrapper_name(name);
        let text: String = srcs
            .iter()
            .map(|f| format!("include \"../{f}\"\n"))
            .collect();
        files.push(as3c::script::ScriptSource {
            path: format!("{WRAPPERS}{w}"),
            text: text.clone().into_bytes(),
        });
        wrappers.insert(w, name.clone());
    }
    let resolver = Resolver {
        inputs,
        edits: &edits,
        tags: &tags,
        target,
        wrappers,
        used: Default::default(),
        error: Default::default(),
    };
    let vars: Vec<(String, String, String)> = API_RANGE
        .map(|n| {
            (
                "CONFIG".to_string(),
                format!("API_{n}"),
                target.has_api(n).to_string(),
            )
        })
        .collect();
    let opts = as3c::script::ScriptOptions {
        builtin: true,
        config_code: as3c_syntax::config_code(&vars),
        ..Default::default()
    };
    let r = as3c::script::compile(&opts, &resolver, &files);
    if let Some(e) = resolver.error.borrow().clone() {
        return Err(format!("{}: {e}", target.folder()));
    }
    let errors: Vec<String> = r
        .diags
        .iter()
        .filter(|d| !d.warning)
        .map(|d| {
            format!(
                "{}:{}:{}: {} {}",
                d.origin, d.line, d.col, d.code, d.message
            )
        })
        .collect();
    if !errors.is_empty() || r.aborted {
        return Err(format!(
            "{}: {} errors\n{}",
            target.folder(),
            errors.len(),
            errors.join("\n")
        ));
    }
    let abc = r
        .abc
        .ok_or_else(|| format!("{}: no ABC", target.folder()))?;
    let file = as3c_abc::read(&abc)
        .map_err(|e| format!("{}: generated ABC does not decode: {e}", target.folder()))?;
    if r.script_names.len() != file.scripts.len() {
        return Err(format!(
            "{}: {} script names for {} scripts",
            target.folder(),
            r.script_names.len(),
            file.scripts.len()
        ));
    }

    Ok(Compiled {
        file,
        script_names: r.script_names,
        wrappers: resolver.wrappers,
        used: resolver.used.into_inner(),
    })
}

/// The API a target's SWC must have: the signature table's, or for a player it lacks, what it
/// has for the players before and after (see `reconcile::between` and `reconcile::after`).
fn wanted(
    target: Target,
    compiled: &Compiled,
    inputs: &Inputs,
    sigs: &crate::reconcile::Signatures,
) -> Result<std::collections::BTreeMap<String, Vec<String>>, String> {
    let all = sigs;
    let sigs = &sigs.by_target;
    if let Some(t) = sigs.get(target.folder()) {
        return Ok(t.clone());
    }
    let version = |t: Target| as3c::Target::from(t).swf_version();
    if target.is_air() {
        // AIR 3.x: the player's of its SWF version with what AIR 2.6 has besides, then what
        // came to AIR after 2.6.
        let player = (Target::ALL.into_iter())
            .find(|t| t.folder().starts_with("FP") && version(*t) == version(target))
            .ok_or("no player of the AIR version's SWF version")?;
        let player_compiled = compile(player, inputs)?;
        let player_api = wanted(player, &player_compiled, inputs, all)?;
        let air = compile(Target::Air2_6, inputs)?.api();
        let base = crate::reconcile::join(
            player_api,
            &sigs[Target::Air2_6.folder()],
            &sigs[Target::Fp10_2.folder()],
        );
        let known = crate::reconcile::join(player_compiled.api(), &air, &Default::default());
        return Ok(crate::reconcile::after(&base, &known, &compiled.api()));
    }
    let mut listed: Vec<Target> = (Target::ALL.into_iter())
        .filter(|t| t.folder().starts_with("FP") && sigs.contains_key(t.folder()))
        .collect();
    listed.sort_by_key(|t| version(*t));
    let before = listed.iter().rfind(|t| version(**t) < version(target));
    let next = listed.iter().find(|t| version(**t) > version(target));
    Ok(match (before, next) {
        (Some(b), Some(n)) => {
            crate::reconcile::between(&sigs[b.folder()], &compiled.api(), &sigs[n.folder()])
        }
        (Some(b), None) => crate::reconcile::after(
            &sigs[b.folder()],
            &compile(*b, inputs)?.api(),
            &compiled.api(),
        ),
        _ => Default::default(),
    })
}

/// Build the target's SWC.
pub fn build(target: Target, inputs: &Inputs) -> Result<Built, String> {
    let edits = source::parse_edits(inputs.edits)?;
    let tags = TagTable::parse(inputs.tags)?;
    let scripts = script_list(inputs, &edits)?;
    let compiled = compile(target, inputs)?;
    let sigs = crate::reconcile::Signatures::parse(inputs.signatures)?;
    let want = wanted(target, &compiled, inputs, &sigs)?;
    let want = &want;
    let Compiled {
        file,
        script_names,
        wrappers,
        used,
    } = compiled;

    // Split: one block per script (in compile order), Ruffle's own scripts left out.
    let mut outs = Vec::new();
    let mut def_script: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<(usize, String)> = Vec::new();
    for (i, n) in script_names.iter().enumerate() {
        let name = wrappers
            .get(n)
            .cloned()
            .ok_or_else(|| format!("script {n:?} has no wrapper"))?;
        if !name.starts_with("__ruffle__") {
            order.push((i, name));
        }
    }
    // Keep the scripts.txt / globals.as order.
    let rank: HashMap<&str, usize> = scripts
        .iter()
        .enumerate()
        .map(|(k, (n, _))| (n.as_str(), k))
        .collect();
    order.sort_by_key(|(_, n)| rank.get(n.as_str()).copied().unwrap_or(usize::MAX));
    let ignored = |owner: &str| crate::reference::ignored(&format!("{owner} "));
    let mut removed = Vec::new();
    let mut parts = Vec::new();
    for (i, name) in &order {
        let mut part = as3c_abc::split::split(&file, &[*i]);
        if !want.is_empty() {
            let r = crate::reconcile::reconcile(&mut part, want, &ignored)
                .map_err(|e| format!("{}: {name}: {e}", target.folder()))?;
            removed.extend(r);
            part = as3c_abc::split::split(&part, &[0]);
        }
        parts.push((name.clone(), part));
    }
    // Definitions only the table has: a script each, named as legacy 5.5 names scripts.
    let have: HashSet<String> = parts.iter().flat_map(|(_, p)| definitions(p)).collect();
    let mut created = Vec::new();
    for (owner, lines) in want {
        if have.contains(owner) || ignored(owner) {
            continue;
        }
        let part = crate::reconcile::create(owner, lines)
            .map_err(|e| format!("{}: {owner}: {e}", target.folder()))?;
        parts.push((
            owner.replace(['.', ':'], "/"),
            as3c_abc::split::split(&part, &[0]),
        ));
        created.push(owner.clone());
    }
    for (name, part) in parts {
        let defs = definitions(&part);
        if defs.is_empty() {
            continue;
        }
        for d in &defs {
            def_script.insert(d.clone(), outs.len());
        }
        outs.push((name, defs, part));
    }
    let extra = extra_deps(inputs.scripts)?;
    let listed = listed_deps(inputs.deps, target)?;
    // Definition → the reference script that defines it.
    let mut ref_script: HashMap<&str, &str> = HashMap::new();
    for (script, entries) in &listed {
        for (d, t) in entries {
            if *t == 'd' {
                ref_script.insert(d.as_str(), script.as_str());
            }
        }
    }
    // The reference's <components> (the compiler loads them first), else legacy 5.5's FP10 ones.
    let components: Vec<String> = match listed.get(COMPONENTS_SCRIPT) {
        Some(l) => l.iter().map(|(d, _)| d.clone()).collect(),
        None => COMPONENTS.iter().map(|s| s.to_string()).collect(),
    };
    let mut out_scripts = Vec::new();
    for (k, (name, defs, part)) in outs.iter().enumerate() {
        // The dependencies of the reference scripts that define this script's definitions (in
        // the order of its definitions), else computed ones.
        let mut refs: Vec<&str> = Vec::new();
        for d in defs {
            if let Some(r) = ref_script.get(d.as_str())
                && !refs.contains(r)
            {
                refs.push(r);
            }
        }
        let mut deps: Vec<(String, char)> = Vec::new();
        if refs.is_empty() {
            deps = dependencies(part, &def_script, k);
        } else {
            for r in refs {
                for (d, t) in &listed[r] {
                    if *t != 'd'
                        && def_script.get(d).is_some_and(|&s| s != k || *t == 'e')
                        && !deps.iter().any(|(x, y)| x == d && y == t)
                    {
                        deps.push((d.clone(), *t));
                    }
                }
            }
        }
        for (d, t) in extra.get(name).into_iter().flatten() {
            // Not in this target (Vector before SWF Player 10).
            if !def_script.contains_key(d) {
                continue;
            }
            if !deps.iter().any(|(x, y)| x == d && y == t) {
                deps.push((d.clone(), *t));
            }
        }
        out_scripts.push(ScriptOut {
            name: name.clone(),
            defs: defs.clone(),
            deps,
            abc: as3c_abc::write(part),
        });
    }
    let unused_tags = tags
        .tags
        .keys()
        .filter(|k| !used.contains(*k))
        .cloned()
        .collect();
    Ok(Built {
        swc: write_swc(&out_scripts, &components),
        scripts: out_scripts,
        unused_tags,
        removed,
        created,
    })
}

fn str_of(f: &AbcFile, i: u32) -> String {
    f.cpool
        .string(i)
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .unwrap_or_default()
}

/// `pkg:Name` of a public QName, or None.
fn public_name(f: &AbcFile, mn: u32) -> Option<String> {
    package_name(f, mn, false)
}

/// `pkg:Name` of a public (or, with `internal`, package-internal) QName.
fn package_name(f: &AbcFile, mn: u32, internal: bool) -> Option<String> {
    let Some(Multiname::QName { ns, name, .. }) = f.cpool.multiname(mn) else {
        return None;
    };
    let n = f.cpool.namespace(*ns)?;
    if n.kind != kind::PACKAGE_NS && !(internal && n.kind == kind::PACKAGE_INTERNAL_NS) {
        return None;
    }
    let pkg = str_of(f, n.name);
    let local = str_of(f, *name);
    Some(if pkg.is_empty() {
        local
    } else {
        format!("{pkg}:{local}")
    })
}

/// The script-level definitions, public and package-internal (legacy 5.5's catalog lists both: code
/// in the same package can use an internal one).
pub fn definitions(f: &AbcFile) -> Vec<String> {
    let mut defs = Vec::new();
    for sc in &f.scripts {
        for t in &sc.traits {
            if let Some(d) = package_name(f, t.name, true)
                && !defs.contains(&d)
            {
                defs.push(d);
            }
        }
    }
    defs
}

/// Type names a multiname can mean: a QName's, or a multiname's name in each of its package
/// namespaces.
fn type_names(f: &AbcFile, mn: u32, out: &mut Vec<String>) {
    match f.cpool.multiname(mn) {
        Some(Multiname::QName { .. }) => out.extend(public_name(f, mn)),
        Some(Multiname::Multiname { name, ns_set, .. }) => {
            let local = str_of(f, *name);
            for &ns in f.cpool.ns_set(*ns_set).unwrap_or(&[]) {
                if let Some(n) = f.cpool.namespace(ns)
                    && n.kind == kind::PACKAGE_NS
                {
                    let pkg = str_of(f, n.name);
                    out.push(if pkg.is_empty() {
                        local.clone()
                    } else {
                        format!("{pkg}:{local}")
                    });
                }
            }
        }
        Some(Multiname::TypeName { base, params }) => {
            type_names(f, *base, out);
            for &p in params {
                type_names(f, p, out);
            }
        }
        _ => {}
    }
}

/// Catalog dependencies: `i` for base classes and interfaces, `s` for the types of the
/// non-private members' signatures, each on another script of the SWC.
pub fn dependencies(
    f: &AbcFile,
    def_script: &HashMap<String, usize>,
    me: usize,
) -> Vec<(String, char)> {
    let mut deps: Vec<(String, char)> = Vec::new();
    let mut seen: HashSet<(String, char)> = HashSet::new();
    let mut add = |names: Vec<String>, t: char, deps: &mut Vec<(String, char)>| {
        // A multiname names the first of its candidates that exists.
        if let Some(d) = names.into_iter().find(|n| def_script.contains_key(n))
            && def_script[&d] != me
            && seen.insert((d.clone(), t))
        {
            deps.push((d, t));
        }
    };
    for inst in &f.instances {
        let mut n = Vec::new();
        type_names(f, inst.super_name, &mut n);
        add(n, 'i', &mut deps);
        for &i in &inst.interfaces {
            let mut n = Vec::new();
            type_names(f, i, &mut n);
            add(n, 'i', &mut deps);
        }
    }
    let private = |mn: u32| -> bool {
        match f.cpool.multiname(mn) {
            Some(Multiname::QName { ns, .. }) => f
                .cpool
                .namespace(*ns)
                .is_some_and(|n| n.kind == kind::PRIVATE_NS || n.kind == kind::PACKAGE_INTERNAL_NS),
            _ => false,
        }
    };
    let mut sig_types: Vec<u32> = Vec::new();
    let trait_types = |traits: &[as3c_abc::model::Trait], sig_types: &mut Vec<u32>| {
        for t in traits {
            if private(t.name) {
                continue;
            }
            match t.data {
                TraitData::Slot { type_name, .. } => sig_types.push(type_name),
                TraitData::Method { method, .. } | TraitData::Function { method, .. } => {
                    if let Some(m) = f.methods.get(method as usize) {
                        sig_types.extend(&m.params);
                        sig_types.push(m.return_type);
                    }
                }
                TraitData::Class { .. } => {}
            }
        }
    };
    for (inst, cls) in f.instances.iter().zip(&f.classes) {
        if let Some(m) = f.methods.get(inst.iinit as usize) {
            sig_types.extend(&m.params);
        }
        trait_types(&inst.traits, &mut sig_types);
        trait_types(&cls.traits, &mut sig_types);
    }
    for sc in &f.scripts {
        trait_types(&sc.traits, &mut sig_types);
    }
    for mn in sig_types {
        let mut n = Vec::new();
        type_names(f, mn, &mut n);
        add(n, 's', &mut deps);
    }
    deps
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A SWC: catalog.xml and library.swf (one lazily initialised DoABC2 per script).
pub fn write_swc(scripts: &[ScriptOut], components: &[String]) -> Vec<u8> {
    let mut c = String::from(
        "<?xml version=\"1.0\" encoding =\"utf-8\"?>\n<swc xmlns=\"http://www.adobe.com/flash/swccatalog/9\">\n  <versions>\n    <swc version=\"1.2\" />\n  </versions>\n  <features>\n    <feature-script-deps />\n    <feature-components />\n  </features>\n  <components>\n",
    );
    let all: BTreeSet<&str> = scripts
        .iter()
        .flat_map(|s| s.defs.iter().map(String::as_str))
        .collect();
    for comp in components.iter().filter(|c| all.contains(c.as_str())) {
        c.push_str(&format!("    <component className=\"{comp}\" name=\"{comp}\" uri=\"http://www.adobe.com/2006/mxml\"  />\n"));
    }
    c.push_str("  </components>\n  <libraries>\n    <library path=\"library.swf\">\n");
    for s in scripts {
        c.push_str(&format!(
            "      <script name=\"{}\" mod=\"0\" >\n",
            xml_escape(&s.name)
        ));
        for d in &s.defs {
            c.push_str(&format!("        <def id=\"{}\" />\n", xml_escape(d)));
        }
        for (d, t) in &s.deps {
            c.push_str(&format!(
                "        <dep id=\"{}\" type=\"{t}\" />\n",
                xml_escape(d)
            ));
        }
        c.push_str("      </script>\n");
    }
    c.push_str("    </library>\n  </libraries>\n  <files>\n  </files>\n</swc>\n");
    let mut files = std::collections::BTreeMap::new();
    files.insert("catalog.xml".to_string(), c.into_bytes());
    files.insert("library.swf".to_string(), library_swf(scripts));
    let order = vec!["catalog.xml".to_string(), "library.swf".to_string()];
    ide_xfl::zip::write(
        &order,
        &files,
        ide_xfl::zip::DosTime::new(2026, 1, 1, 0, 0, 0),
    )
}

/// An uncompressed SWF 10: FileAttributes (AS3), the DoABC2 blocks, ShowFrame, End.
fn library_swf(scripts: &[ScriptOut]) -> Vec<u8> {
    fn tag(out: &mut Vec<u8>, code: u16, data: &[u8]) {
        if data.len() < 63 {
            out.extend_from_slice(&((code << 6) | data.len() as u16).to_le_bytes());
        } else {
            out.extend_from_slice(&((code << 6) | 63).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        }
        out.extend_from_slice(data);
    }
    let mut body = vec![0, 0, 24, 1, 0];
    tag(&mut body, 69, &[0x08, 0, 0, 0]);
    for s in scripts {
        let mut d = 1u32.to_le_bytes().to_vec();
        d.extend_from_slice(s.name.as_bytes());
        d.push(0);
        d.extend_from_slice(&s.abc);
        tag(&mut body, 82, &d);
    }
    tag(&mut body, 1, &[]);
    tag(&mut body, 0, &[]);
    let mut out = b"FWS".to_vec();
    out.push(10);
    out.extend_from_slice(&((body.len() + 8) as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}
