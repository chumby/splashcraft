//! Legacy 5.5 batch compiler, `adobe.asc.authoring.AuthBatchCompiler.doCompile` (PLAN.md §5e). A
//! batch compiles several units ("plugs") together: source files found on the class path from the
//! roots, and SWC scripts. ASC's passes run phase by phase over all plugs, and each plug yields one
//! ABC block.
//!
//! Not ported (yet): Flex compiler extensions (Embed, Style), SyntaxTreeEvaluator's metadata
//! checks, timeline plugs (`make_movieclip`, M6), RSL preloading, SWC
//! export, the loader-frame marking, and the `OPTIMIZE` merge.

pub mod embed;
mod flexmeta;
pub mod graph;
pub mod java_map;
pub mod movieclip;

use std::collections::{HashMap, HashSet};

use crate::sema::Sema;
use crate::sema::compile::{assign_include_contexts_from, link_function_definitions_in};
use crate::sema::config::ConfigurationEvaluator;
use crate::sema::constant::{CeSaved, ConstantEvaluator};
use crate::sema::cx::Diag;
use crate::sema::flow::FlowAnalyzer;
use crate::sema::intern::Sym;
use crate::sema::lint::LintEvaluator;
use crate::sema::world::*;
use as3c_syntax::NodeId;
use as3c_syntax::input::InputBuffer;
use graph::{PlugGraph, Weight};

/// Compile switches (`MainCompilerPlug.flags` and friends).
#[derive(Clone, Debug)]
pub struct BatchOptions {
    /// `ASCFLAG_STRICT`.
    pub strict: bool,
    /// `ASCFLAG_AS3_DIALECT` (dialect 10, else 9).
    pub as3: bool,
    /// `ASCFLAG_COACH`: warnings mode.
    pub warnings: bool,
    /// `ASCFLAG_DEBUG`: debug information in the ABC.
    pub debug: bool,
    /// `ASCFLAG_OMIT_TRACE`.
    pub omit_trace: bool,
    /// `ASCFLAG_EMIT_METADATA`.
    pub emit_metadata: bool,
    /// `ASCFLAG_OPTIMIZE`: merge every output block into one (`writeOptimizedABC`). Legacy 5.5's
    /// publish sets it, except when it exports a SWC.
    pub optimize: bool,
    pub swf_version: u8,
    /// The `CONFIG::` constants as the code the parser prepends (`as3c_syntax::config_code`).
    pub config_code: Option<String>,
    /// Warning codes turned off (EnabledWarnings.xml).
    pub disabled_warnings: Vec<i32>,
    /// Whose `java.util.HashMap` iteration order to follow where Flex leaks it ([Embed]): legacy
    /// 5.5's Java 5 (the default), or a current JVM's.
    pub java_maps: java_map::JavaMaps,
    /// The implicit-import script for timeline plugs (`mainplug.includes[0]`): one `import name;\n`
    /// per applicable entry of legacy 5.5's `implicitImports.xml`.
    pub implicit_imports: Option<Vec<u8>>,
    /// Legacy 5.5 exports a SWC (`swcForExport`): each unit's dependencies are recorded for its
    /// catalog ([`UnitOut::catalog_deps`]).
    pub swc_export: bool,
    /// `ASCFLAG_CALC_LOADER_FRAME`: classes are exported on a later frame than the first. The
    /// root (`mainplug.docClassPlug`: the document class or the main timeline's) and the
    /// classes on stage before the export frame (`onStageBeforeExportFrame`), dotted; they and
    /// what they depend on go in the loader frame ([`UnitOut::loader_frame`]).
    pub loader_frame: Option<(String, Vec<String>)>,
    /// `expectedBaseClass`: the class each linked class (dotted) has to extend (dotted).
    pub expected_bases: HashMap<String, String>,
}

impl Default for BatchOptions {
    fn default() -> BatchOptions {
        BatchOptions {
            strict: true,
            as3: true,
            warnings: false,
            debug: false,
            omit_trace: false,
            emit_metadata: false,
            optimize: false,
            loader_frame: None,
            swf_version: 11,
            config_code: None,
            disabled_warnings: Vec::new(),
            java_maps: java_map::JavaMaps::Java5,
            implicit_imports: None,
            swc_export: false,
            expected_bases: HashMap::new(),
        }
    }
}

/// A source file the class path supplies for a definition.
#[derive(Clone, Debug)]
pub struct SourceFile {
    /// The file name ASC sees (the origin of its diagnostics).
    pub path: String,
    /// The class-path root the file was found under.
    pub root: String,
    pub text: Vec<u8>,
}

/// The IDE side of the class path (`AuthCompilerHandler.findDefinition`/`hasDefinition`/
/// `hasPackage`): finds `pkg/Name.as` for a dotted name.
pub trait ClassPath {
    fn find(&self, dotted: &str) -> Option<SourceFile>;
    fn has_package(&self, dotted_pkg: &str) -> bool;
    /// `include "filespec"` in the unit `from`: the resolved name and the file's bytes, or
    /// `Err(resolved name)` when it cannot be read.
    fn include(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        let _ = from;
        Err(filespec.to_string())
    }
    /// The bytes of an `[Embed]` source file, by resolved path.
    fn asset(&self, path: &str) -> Option<Vec<u8>> {
        let _ = path;
        None
    }
}

/// The class path's include resolution, as the parser wants it.
struct Includes<'c>(&'c dyn ClassPath);

impl as3c_syntax::IncludeResolver for Includes<'_> {
    fn resolve(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String> {
        self.0.include(from, filespec)
    }
}

/// One SWC script (`SwcScript`): the definitions it defines, its catalog dependencies, its ABC.
#[derive(Clone, Debug)]
pub struct SwcScript {
    /// `swc path(script name)`, the plug's file name.
    pub filename: String,
    pub defs: Vec<String>,
    /// (definition, type `i`/`s`/`e`/`n`).
    pub deps: Vec<(String, String)>,
    pub abc: Vec<u8>,
}

/// Which SWC group a script comes from; decides whether its plug is output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwcGroupKind {
    /// playerglobal.swc / airglobal.swc: never output.
    PlayerGlobal,
    /// Library path: output as the script's own ABC bytes.
    Library,
    /// External library path: never output.
    External,
}

/// The SWCs of a compile, in legacy 5.5's lookup order.
#[derive(Debug, Default)]
pub struct SwcGroups {
    scripts: Vec<(SwcGroupKind, SwcScript)>,
    /// One map per group kind (`getScriptMap()`): definition → script index.
    maps: [HashMap<String, usize>; 3],
    packages: HashSet<String>,
    /// playerglobal's `<component>` class names, which `init` resolves eagerly.
    pg_components: Vec<String>,
}

impl SwcGroups {
    pub fn add_script(&mut self, kind: SwcGroupKind, script: SwcScript) {
        let i = self.scripts.len();
        let map = &mut self.maps[kind as usize];
        for d in &script.defs {
            map.entry(d.clone()).or_insert(i);
            if let Some((pkg, _)) = d.split_once(':')
                && !pkg.is_empty()
            {
                self.packages.insert(pkg.to_string());
            }
        }
        self.scripts.push((kind, script));
    }

    /// Add every script of a SWC.
    pub fn add_swc(&mut self, kind: SwcGroupKind, swc_path: &str, swc: &crate::swc::Swc) {
        if kind == SwcGroupKind::PlayerGlobal {
            self.pg_components.extend(swc.catalog.components.iter().cloned());
        }
        for lib in &swc.libraries {
            for (i, sc) in lib.scripts.iter().enumerate() {
                let abc = lib.abc.iter().find(|b| b.name == sc.name).or_else(|| lib.abc.get(i)).map(|b| b.abc.clone()).unwrap_or_default();
                let script = SwcScript { filename: format!("{swc_path}({})", sc.name), defs: sc.defs.clone(), deps: sc.deps.clone(), abc };
                self.add_script(kind, script);
            }
        }
    }

    pub(crate) fn lookup(&self, name: &str) -> Option<usize> {
        for k in [SwcGroupKind::PlayerGlobal, SwcGroupKind::Library, SwcGroupKind::External] {
            if let Some(&i) = self.maps[k as usize].get(name) {
                return Some(i);
            }
        }
        None
    }
}

/// The dependency types (`GlobalDependencies` keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Dep {
    I,
    N,
    S,
    E,
}

impl Dep {
    fn from_str(t: &str) -> Option<Dep> {
        Some(match t {
            "i" => Dep::I,
            "n" => Dep::N,
            "s" => Dep::S,
            "e" => Dep::E,
            _ => return None,
        })
    }
    fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Debug)]
enum PlugSource {
    File(SourceFile),
    Swc(usize),
    /// A class Flex generated for an `[Embed]`.
    Generated {
        name: String,
        text: Vec<u8>,
    },
    /// A timeline class (`make_movieclip`), rewritten by MovieClipMaker after parsing.
    Timeline(Box<movieclip::TimelinePlug>),
}

/// `AuthCompilerPlug`.
pub struct Plug {
    /// Dotted class name (`classname`).
    pub classname: String,
    /// The handler key: the file name (source) or `swc(script)`.
    pub key: String,
    source: PlugSource,
    pub is_swc: bool,
    pub is_internal: bool,
    pub is_playerglobal: bool,
    ctx: usize,
    emitter: usize,
    program: Option<NodeId>,
    /// The nodes the plug's parse added (`first..last`).
    nodes: (usize, usize),
    final_mark: i32,
    fa: Option<FlowAnalyzer>,
    ce: Option<CeSaved>,
    /// SWC plugs: `unit.topLevelDefinitions` (colon form).
    top_level: Vec<String>,
    /// SWC plugs: the catalog dependency names per type (`unit.inheritance`, …).
    swc_deps: [Vec<String>; 4],
    swc_deps_resolved: [bool; 4],
    /// [`BatchOptions::swc_export`]: the unit's name sets (`unit.inheritance`, …, a
    /// `HashSet<Name>` each), what its catalog lists.
    catalog: Option<Box<[java_map::JMap<String>; 4]>>,
    /// The ABC this plug contributes, after code generation.
    pub abc: Option<Vec<u8>>,
    /// `unit.metadata` is not empty (SyntaxTreeEvaluator).
    has_metadata: bool,
    /// `unit.inheritance` names from `[Embed(skinClass=…)]` (colon form), not yet resolved.
    skin_classes: Vec<String>,
    /// `unit.expressions` names from Flex metadata (`flexmeta`; colon form), not yet resolved.
    expressions: java_map::JMap<String>,
    /// `unit.styles`: `[Style]` names and whether each inherits.
    styles: Vec<(Option<String>, bool)>,
    /// `unit.getGeneratedSources()` (a HashMap of (dotted name, QName hash)) and their text.
    generated: java_map::JMap<(String, i32)>,
    generated_src: Vec<embed::GenSource>,
    /// `unit.getAssets()`: the [Embed] assets this unit links to classes.
    pub assets: Vec<embed::EmbedAsset>,
    /// `inLoaderFrame` ([`BatchOptions::loader_frame`]).
    pub in_loader_frame: bool,
}

impl std::fmt::Debug for Plug {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plug").field("classname", &self.classname).field("key", &self.key).finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    None,
    Exists,
    Plug(usize),
}

/// A metadata tag: name and (key, value) pairs.
pub type Meta = (String, Vec<(Option<String>, String)>);

/// One output unit of a batch.
#[derive(Debug, Default)]
pub struct UnitOut {
    /// Dotted class name the plug was created for.
    pub classname: String,
    /// The plug's key: the source file name, or `swc(script)`.
    pub key: String,
    pub is_swc: bool,
    /// A class Flex generated for an `[Embed]`.
    pub generated: bool,
    /// A timeline plug (`make_movieclip`).
    pub timeline: bool,
    pub abc: Vec<u8>,
    /// Classes the unit defines: (dotted name, dotted base class or "", is interface).
    pub classes: Vec<(String, String, bool)>,
    /// Source metadata other than the go-to-definition help: (name, values).
    pub metadata: Vec<Meta>,
    /// The [Embed] assets the unit links to classes.
    pub assets: Vec<embed::EmbedAsset>,
    /// [`BatchOptions::swc_export`]: the unit's `<dep>`s in its SWC catalog, (name, type), in
    /// legacy 5.5's order.
    pub catalog_deps: Vec<(String, &'static str)>,
    /// The unit goes in the loader frame ([`BatchOptions::loader_frame`]); merged, its
    /// group's block.
    pub loader_frame: bool,
}

/// The result of a batch.
#[derive(Debug, Default)]
pub struct BatchResult {
    /// Every diagnostic, in the order ASC reported them.
    pub diags: Vec<Diag>,
    /// The units written, in output order.
    pub units: Vec<UnitOut>,
    /// `optimize`: the first unit's `abc` is the merged ABC of all units (or, if ASC's merge
    /// failed, that unit's own ABC: legacy 5.5 then loses the rest); the others' is empty (legacy
    /// 5.5 hands them `null`).
    pub merged: bool,
    /// ASC would have thrown somewhere.
    pub aborted: bool,
    /// [Embed] was used but `mx.core.IFlexAsset` (flex.swc) is not on the library path.
    pub needs_flex_sdk: bool,
    /// [`compile_with_timelines`]: the plug of each timeline, in order ([`Diag::owner`]).
    pub timeline_plugs: Vec<usize>,
}

pub struct Batch<'a> {
    pub s: Sema,
    opts: BatchOptions,
    class_path: &'a dyn ClassPath,
    swcs: &'a SwcGroups,
    swc_plug: HashMap<usize, usize>,
    pub plugs: Vec<Plug>,
    /// `plugs` (the ObjectList): plug indices in processing order.
    order: Vec<usize>,
    find_cache: HashMap<String, Found>,
    package_cache: HashMap<String, bool>,
    inheritance: PlugGraph,
    processed: [HashSet<(usize, usize)>; 4],
    /// The Movie transcoder's state for this compile: decoded SWFs (by resolved path, edited by
    /// `purge`) and `embedProps` (instance names, never cleared).
    swf_dicts: HashMap<String, embed::SwfDict>,
    /// An [Embed] was seen.
    used_embed: bool,
    /// EmbedEvaluator's walk: include directives entered (their saved outer context).
    embed_includes: HashMap<NodeId, crate::sema::cx::SavedCtx>,
    embed_props: java_map::JMap<String>,
    /// The caching transcoders' results by argument hash (`transcodingCache`).
    transcode_cache: HashMap<i32, embed::Transcoded>,
    unprocessed: [Vec<(usize, usize)>; 4],
    fresh: u64,
}

impl std::fmt::Debug for Batch<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Batch").field("plugs", &self.plugs).finish()
    }
}

/// Compile the roots (dotted class names found on the class path).
pub fn compile(opts: &BatchOptions, class_path: &dyn ClassPath, swcs: &SwcGroups, roots: &[String]) -> BatchResult {
    compile_with_timelines(opts, class_path, swcs, &[], roots)
}

/// A SWC script's catalog dependencies of one type in the order legacy 5.5 resolves them: the
/// catalog's `<dep>`s go into `SwcDependencySet`'s `HashSet<String>` in catalog order, `addDeps`
/// copies that set's iteration into the unit's `HashSet<Name>` (`CompilationUnit`: capacity 2 for
/// inheritance and namespaces, 8 for types and expressions) as `flex2.compiler.util.QName`s, whose
/// hash is `namespace.hashCode() ^ localPart.hashCode()` (the local part's alone without a
/// namespace), and `resolveDependenciesForSwcPlug` iterates that set. This decides which SWC
/// classes are found first, so the linked classes' order (FLVPlayback).
fn swc_dep_order(jv: java_map::JavaMaps, deps: &[String], t: Dep) -> Vec<String> {
    swc_unit_set(jv, deps, t).keys()
}

/// A SWC script's unit name set of type `t`, filled by `addDeps` (see [`swc_dep_order`]).
fn swc_unit_set(jv: java_map::JavaMaps, deps: &[String], t: Dep) -> java_map::JMap<String> {
    let mut strings = java_map::JMap::new(jv);
    for d in deps {
        strings.put(java_map::string_hash(d), d.clone());
    }
    let mut names = unit_set(jv, t);
    for d in strings.keys() {
        names.put(qname_hash(&d), d);
    }
    names
}

/// `flex2.compiler.util.QName`'s hash of `ns:local` (the local part's alone without a namespace).
fn qname_hash(n: &str) -> i32 {
    match n.split_once(':') {
        Some((ns, local)) if !ns.is_empty() => java_map::string_hash(ns) ^ java_map::string_hash(local),
        Some((_, local)) => java_map::string_hash(local),
        None => java_map::string_hash(n),
    }
}

/// `CompilationUnit`'s name sets: capacity 2 for inheritance and namespaces, 8 for types and
/// expressions.
fn unit_set(jv: java_map::JavaMaps, t: Dep) -> java_map::JMap<String> {
    let cap = match t {
        Dep::I | Dep::N => 2,
        Dep::S | Dep::E => 8,
    };
    java_map::JMap::with_capacity(jv, cap)
}

/// A unit's catalog `<dep>`s from its name sets, as `AuthSwc.buildLibrary` and Flex's
/// `CatalogWriter` write them: each non-empty set (inheritance, types, namespaces, expressions)
/// copied as strings into a `SwcDependencySet` (a `HashMap` of type to `HashSet<String>`),
/// written in that map's and those sets' iteration order.
fn catalog_deps(jv: java_map::JavaMaps, sets: &[java_map::JMap<String>; 4]) -> Vec<(String, &'static str)> {
    let mut types = java_map::JMap::new(jv);
    let mut strings: Vec<(&'static str, java_map::JMap<String>)> = Vec::new();
    for (t, key) in [(Dep::I, "i"), (Dep::S, "s"), (Dep::N, "n"), (Dep::E, "e")] {
        let names = sets[t.idx()].keys();
        if names.is_empty() {
            continue;
        }
        types.put(java_map::string_hash(key), key);
        let mut set = java_map::JMap::new(jv);
        for n in names {
            set.put(java_map::string_hash(&n), n);
        }
        strings.push((key, set));
    }
    let mut out = Vec::new();
    for key in types.keys() {
        if let Some((_, set)) = strings.iter().find(|(k, _)| *k == key) {
            out.extend(set.keys().into_iter().map(|n| (n, key)));
        }
    }
    out
}

/// A dotted class name as a SWC definition key (`fl.video.FLVPlayback` → `fl.video:FLVPlayback`).
pub fn swc_key(dotted: &str) -> String {
    match dotted.rsplit_once('.') {
        Some((pkg, name)) => format!("{pkg}:{name}"),
        None => dotted.to_string(),
    }
}

/// [`compile`] with timeline plugs first (legacy 5.5's order: symbol timelines, then the main
/// timeline, then the class roots).
pub fn compile_with_timelines(
    opts: &BatchOptions,
    class_path: &dyn ClassPath,
    swcs: &SwcGroups,
    timelines: &[movieclip::TimelinePlug],
    roots: &[String],
) -> BatchResult {
    let order: Vec<PlugRef> = (0..timelines.len()).map(PlugRef::Timeline).chain(roots.iter().cloned().map(PlugRef::Root)).collect();
    compile_in_order(opts, class_path, swcs, timelines, &order)
}

/// A plug the IDE adds before the compile: a timeline (by index) or a root class (dotted).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlugRef {
    Timeline(usize),
    Root(String),
}

/// [`compile_with_timelines`] with the plugs added in `order` (legacy 5.5's IDE adds them symbol by
/// symbol, a timeline class or a linkage class's file each, then the main timeline; the order
/// decides the output's where inheritance doesn't). Every timeline must be in it.
pub fn compile_in_order(
    opts: &BatchOptions,
    class_path: &dyn ClassPath,
    swcs: &SwcGroups,
    timelines: &[movieclip::TimelinePlug],
    order: &[PlugRef],
) -> BatchResult {
    let mut b = Batch::new(opts.clone(), class_path, swcs);
    let mut timeline_plugs = vec![usize::MAX; timelines.len()];
    for r in order {
        match r {
            PlugRef::Timeline(i) => timeline_plugs[*i] = b.add_timeline_plug(timelines[*i].clone()),
            PlugRef::Root(r) => match class_path.find(r) {
                Some(f) => {
                    b.add_source_plug(r, f);
                }
                // A library SWC's class (a compiled clip's: the IDE links the classes of an
                // AS3 component's symbols, e.g. `fl.video.FLVPlayback`), found as
                // `searchSwcGroup` finds it. Missing roots are left out.
                None => {
                    let _ = b.search_swc_groups(&swc_key(r), false);
                }
            },
        }
    }
    b.init_player_global();
    b.run();
    BatchResult { timeline_plugs, ..b.finish() }
}

impl<'a> Batch<'a> {
    pub fn new(opts: BatchOptions, class_path: &'a dyn ClassPath, swcs: &'a SwcGroups) -> Batch<'a> {
        let jv = opts.java_maps;
        let mut s = Sema::default();
        // init(): ContextStatics switches.
        s.cx.use_static_semantics = opts.strict;
        s.cx.dialect = if opts.as3 { 10 } else { 9 };
        // setAbcVersion(swfVersion == 9 ? TARGET_AVM1 : TARGET_AVM2)
        s.cx.es4_numerics = false;
        s.cx.es4_nullability = false;
        s.cx.es4_vectors = opts.swf_version != 9;
        s.cx.abc_version = if opts.swf_version == 9 { 0 } else { 1 };
        Batch {
            s,
            opts,
            class_path,
            swcs,
            swc_plug: HashMap::new(),
            plugs: Vec::new(),
            order: Vec::new(),
            find_cache: HashMap::new(),
            package_cache: HashMap::new(),
            inheritance: PlugGraph::default(),
            processed: Default::default(),
            swf_dicts: HashMap::new(),
            used_embed: false,
            embed_includes: HashMap::new(),
            embed_props: java_map::JMap::new(jv),
            transcode_cache: HashMap::new(),
            unprocessed: Default::default(),
            fresh: 0,
        }
    }

    fn new_plug(&mut self, classname: &str, key: String, source: PlugSource) -> usize {
        let p = self.plugs.len();
        let saved_owner = self.s.cx.new_owner.replace(p);
        let ctx = self.s.cx.new_context(&key, None);
        self.s.cx.new_owner = saved_owner;
        let emitter = self.s.cx.new_emitter();
        self.plugs.push(Plug {
            classname: classname.to_string(),
            key,
            source,
            is_swc: false,
            is_internal: false,
            is_playerglobal: false,
            ctx,
            emitter,
            program: None,
            nodes: (0, 0),
            final_mark: 0,
            fa: None,
            ce: None,
            top_level: Vec::new(),
            swc_deps: Default::default(),
            swc_deps_resolved: [false; 4],
            catalog: None,
            abc: None,
            has_metadata: false,
            skin_classes: Vec::new(),
            expressions: java_map::JMap::with_capacity(self.opts.java_maps, 8),
            styles: Vec::new(),
            generated: java_map::JMap::new(self.opts.java_maps),
            generated_src: Vec::new(),
            assets: Vec::new(),
            in_loader_frame: false,
        });
        p
    }

    /// `addCompilerPlug` for a class file: `initPlug`.
    pub fn add_source_plug(&mut self, classname: &str, file: SourceFile) -> usize {
        let key = file.path.clone();
        let p = self.new_plug(classname, key, PlugSource::File(file));
        self.order.push(p);
        self.inheritance.add_vertex(p);
        p
    }

    /// `addCompilerPlug` for a timeline class (`make_movieclip`).
    pub fn add_timeline_plug(&mut self, t: movieclip::TimelinePlug) -> usize {
        let (classname, key) = (t.classname.clone(), t.filename.clone());
        let p = self.new_plug(&classname, key, PlugSource::Timeline(Box::new(t)));
        self.order.push(p);
        self.inheritance.add_vertex(p);
        p
    }

    /// `initSwcPlug` (no `fill` plug).
    fn init_swc_plug(&mut self, script: usize, name: &str) -> usize {
        let (kind, sc) = &self.swcs.scripts[script];
        let classname = name.replace(':', ".");
        let p = self.new_plug(&classname, sc.filename.clone(), PlugSource::Swc(script));
        {
            let plug = &mut self.plugs[p];
            plug.is_swc = true;
            plug.is_internal = *kind != SwcGroupKind::Library;
            plug.is_playerglobal = *kind == SwcGroupKind::PlayerGlobal;
            for (d, t) in &sc.deps {
                if let Some(t) = Dep::from_str(t) {
                    plug.swc_deps[t.idx()].push(d.clone());
                }
            }
            plug.top_level.push(name.to_string());
            plug.top_level.extend(sc.defs.iter().cloned());
        }
        if self.opts.swc_export {
            // `addDeps`: the unit's sets start with the script's own catalog's.
            let jv = self.opts.java_maps;
            let d = &self.plugs[p].swc_deps;
            let sets = [Dep::I, Dep::N, Dep::S, Dep::E].map(|t| swc_unit_set(jv, &d[t.idx()], t));
            self.plugs[p].catalog = Some(Box::new(sets));
        }
        self.inheritance.add_vertex(p);
        self.swc_plug.insert(script, p);
        self.order.push(p);
        p
    }

    /// `initPlayerGlobalSwcGroup`: resolve playerglobal's components (plugs after the roots).
    pub fn init_player_global(&mut self) {
        let comps = self.swcs.pg_components.clone();
        for c in comps {
            if self.swcs.maps[SwcGroupKind::PlayerGlobal as usize].contains_key(&c) {
                self.search_swc_groups(&c, false);
            }
        }
    }

    // ------------------------------------------------------------------------------- driver

    /// `doCompile`.
    pub fn run(&mut self) {
        let mut start = 0;
        let mut end = self.order.len();
        while start < end {
            self.parse(start, end);
            self.fa_part1(start, end);
            self.resolve_inheritance(start, end);
            self.add_generated_sources(start, end);
            start = end;
            end = self.order.len();
            if start < end {
                continue;
            }
            if !self.sort_inheritance() {
                return;
            }
            self.fa_part2();
            self.resolve_type();
            if self.opts.strict {
                self.resolve_import_statements();
            }
            self.resolve_expression();
            start = end;
            end = self.order.len();
            if start < end {
                continue;
            }
            self.inherit_slots(Dep::S);
            self.inherit_slots(Dep::N);
            self.inherit_slots(Dep::E);
            self.ce_part1();
            self.ce_part2();
            start = end;
            end = self.order.len();
        }
        if self.opts.warnings {
            self.resolve_playerglobal();
            self.lint_evaluate();
        }
        self.mark_loader_frame();
        self.code_generate();
        self.check_base_classes();
    }

    /// `AuthCompilerHandler.authError`: one of legacy 5.5's own errors (5000…), at line 1 of
    /// `origin`.
    fn auth_error(&mut self, p: usize, origin: String, code: u32, message: String) {
        self.s.cx.diags.push(Diag { origin, line: 1, col: 0, code, message, warning: false, owner: Some(p) });
        self.s.cx.err_count += 1;
    }

    /// `checkForFileNameErrors`: a class file has one definition others can see, named for
    /// the file and its folder.
    fn check_file_name(&mut self, p: usize) {
        use as3c_syntax::Kind;
        let path = match &self.plugs[p].source {
            PlugSource::File(f) => f.path.clone(),
            PlugSource::Timeline(t) if t.class_provided => t.filename.clone(),
            _ => return,
        };
        if self.s.cx.diags.iter().any(|d| d.owner == Some(p) && !d.warning) {
            return;
        }
        let Some(program) = self.plugs[p].program else { return };
        let ast = &self.s.ast;
        let Kind::Program { statements: list, .. } = ast.kind(program) else { return };
        let Kind::StatementList { items, .. } = ast.kind(*list) else { return };
        let name_of = |n: NodeId| match ast.kind(n) {
            Kind::Identifier { name, .. } | Kind::QualifiedIdentifier { name, .. } => name.clone(),
            _ => String::new(),
        };
        let package = |pkg: &Option<NodeId>| -> String {
            let Some(pkg) = pkg else { return String::new() };
            let Kind::PackageDefinition { name, .. } = ast.kind(*pkg) else { return String::new() };
            let Kind::PackageName { id: Some(id), .. } = ast.kind(*name) else { return String::new() };
            let Kind::PackageIdentifiers { list, .. } = ast.kind(*id) else { return String::new() };
            list.iter().map(|&i| name_of(i)).collect::<Vec<_>>().join(".")
        };
        let private = |attrs: &Option<NodeId>| match attrs.map(|a| ast.kind(a)) {
            Some(Kind::AttributeList { items }) => items.iter().any(|&i| ast.has_attribute(i, "private").unwrap_or(false)),
            _ => false,
        };
        // (package, name) of each; the package's node is there twice, at its start and its end.
        let mut defs: Vec<(String, String)> = Vec::new();
        let mut inside = false;
        for &n in items {
            match ast.kind(n) {
                Kind::PackageDefinition { .. } => inside = !inside,
                _ if !inside => {}
                Kind::ClassDefinition { attrs, name, pkg, .. } if !private(attrs) => defs.push((package(pkg), name_of(*name))),
                Kind::NamespaceDefinition { attrs, name, pkg, is_config: false, .. } if !private(attrs) => {
                    defs.push((package(pkg), name_of(*name)));
                }
                Kind::FunctionDefinition { attrs, name, pkg, .. } if !private(attrs) => {
                    let name = match ast.kind(*name) {
                        Kind::FunctionName { identifier, .. } => name_of(*identifier),
                        _ => String::new(),
                    };
                    defs.push((package(pkg), name));
                }
                Kind::VariableDefinition { attrs, list, pkg, .. } if !private(attrs) => {
                    let Kind::List { items } = ast.kind(*list) else { continue };
                    for &b in items {
                        let Kind::VariableBinding { variable, .. } = ast.kind(b) else { continue };
                        let Kind::TypedIdentifier { identifier, .. } = ast.kind(*variable) else { continue };
                        defs.push((package(pkg), name_of(*identifier)));
                    }
                }
                _ => {}
            }
        }
        let dotted = |(p, n): &(String, String)| if p.is_empty() { n.clone() } else { format!("{p}.{n}") };
        let (pkg, short) = match self.plugs[p].classname.rsplit_once('.') {
            Some((a, b)) => (a.to_owned(), b.to_owned()),
            None => (String::new(), self.plugs[p].classname.clone()),
        };
        match &defs[..] {
            [] => {
                if self.errors() == 0 {
                    let m = "An ActionScript file must have at least one externally visible definition.";
                    self.auth_error(p, path, 5007, m.to_owned());
                }
            }
            [(dp, dn)] => {
                if *dp != pkg {
                    let m = format!(
                        "The name of package '{dp}' does not reflect the location of this file. Please change the package definition's name inside this file, or move the file. {path}"
                    );
                    self.auth_error(p, path.clone(), 5001, m);
                }
                if *dn != short {
                    let m = format!(
                        "The name of definition '{dn}' does not reflect the location of this file. Please change the definition's name inside this file, or rename the file. {path}"
                    );
                    self.auth_error(p, path, 5008, m);
                }
            }
            [a, b, ..] => {
                let m = format!("An ActionScript file can not have more than one externally visible definition: {}, {}", dotted(a), dotted(b));
                self.auth_error(p, path, 5006, m);
            }
        }
    }

    /// `checkBaseClasses`: a linked class extends what its library item is (a movie clip's may
    /// be a Sprite).
    fn check_base_classes(&mut self) {
        for i in 0..self.order.len() {
            let p = self.order[i];
            let Some(expected) = self.opts.expected_bases.get(&self.plugs[p].classname).cloned() else { continue };
            // A generated class: what is wrong is the base class it was given.
            let (named, path) = match &self.plugs[p].source {
                PlugSource::File(f) => (self.plugs[p].classname.clone(), f.path.clone()),
                PlugSource::Timeline(t) if t.class_provided => (t.classname.clone(), t.filename.clone()),
                PlugSource::Timeline(t) if !t.base_classname.is_empty() && t.base_classname != expected => {
                    let path = self.class_path.find(&t.base_classname).map(|f| f.path);
                    (t.base_classname.clone(), path.unwrap_or_else(|| t.base_classname.clone()))
                }
                _ => continue,
            };
            let Some(program) = self.plugs[p].program else { continue };
            let Some(&class) = self.s.nodes.program(program).clsdefs.first() else { continue };
            let Some(cframe) = self.s.nodes.class(class).cframe else { continue };
            let mut bases = Vec::new();
            let mut at = Some(cframe);
            while let Some(t) = at
                && bases.len() < 1000
            {
                let name = match self.s.cx.o(t).builder.and_then(|b| self.s.cx.b(b).classname.clone()) {
                    Some(q) => Some(q),
                    None => self.s.cx.td(t).qname.clone(),
                };
                if let Some(q) = name {
                    bases.push(self.dotted(&q));
                }
                at = self.s.cx.td(t).baseclass;
            }
            let extends = |c: &str| bases.iter().any(|b| b == c);
            if extends(&expected) || expected == "flash.display.MovieClip" && extends("flash.display.Sprite") {
                continue;
            }
            let m = format!("The class '{named}' must subclass '{expected}' since it is linked to a library symbol of that type.");
            self.auth_error(p, path, 5000, m);
        }
    }

    /// `markLoaderFramePlugs` / `markLoaderFrameDeps` (no RSL handling): the root and every
    /// class on stage before the export frame, with what they depend on (any dependency type;
    /// the walk stops at internal plugs), go in the loader frame.
    fn mark_loader_frame(&mut self) {
        if self.errors() > 0 {
            return;
        }
        let Some((root, on_stage)) = self.opts.loader_frame.clone() else { return };
        let find = |plugs: &[Plug], name: &str| plugs.iter().position(|p| p.classname == name);
        let Some(r) = find(&self.plugs, &root) else { return };
        let mut starts = vec![r];
        for i in 0..self.plugs.len() {
            if on_stage.iter().any(|n| *n == self.plugs[i].classname) {
                starts.push(i);
            }
        }
        // `getPredecessors`: the plugs each one depends on, from every dependency type.
        let mut deps: HashMap<usize, Vec<usize>> = HashMap::new();
        for t in 0..4 {
            for &(dep, def) in self.processed[t].iter().chain(self.unprocessed[t].iter()) {
                deps.entry(dep).or_default().push(def);
            }
        }
        let mut stack = starts;
        while let Some(p) = stack.pop() {
            if self.plugs[p].is_internal || self.plugs[p].in_loader_frame {
                continue;
            }
            self.plugs[p].in_loader_frame = true;
            stack.extend(deps.get(&p).into_iter().flatten().copied());
        }
    }

    pub fn finish(mut self) -> BatchResult {
        let mut units = Vec::new();
        for i in 0..self.order.len() {
            let p = self.order[i];
            let Some(abc) = self.plugs[p].abc.take() else { continue };
            let mut u = UnitOut {
                classname: self.plugs[p].classname.clone(),
                key: self.plugs[p].key.clone(),
                is_swc: self.plugs[p].is_swc,
                generated: matches!(self.plugs[p].source, PlugSource::Generated { .. }),
                timeline: matches!(self.plugs[p].source, PlugSource::Timeline(_)),
                abc,
                loader_frame: self.plugs[p].in_loader_frame,
                ..Default::default()
            };
            u.assets = std::mem::take(&mut self.plugs[p].assets);
            if let Some(sets) = &self.plugs[p].catalog {
                u.catalog_deps = catalog_deps(self.opts.java_maps, sets);
            }
            if !u.is_swc
                && let Some(program) = self.plugs[p].program
            {
                u.classes = self.unit_classes(program);
                u.metadata = self.unit_metadata(p);
            }
            units.push(u);
        }
        let mut merged = false;
        if self.opts.optimize {
            // writeOptimizedABC: nothing at all once there are errors.
            if self.errors() > 0 {
                units.clear();
            } else if !units.is_empty() {
                // One merged block per group (the export frame's, the loader frame's), written
                // through the group's first unit.
                for group in [false, true] {
                    let members: Vec<usize> = (0..units.len()).filter(|&i| units[i].loader_frame == group).collect();
                    let Some(&first) = members.first() else { continue };
                    let blocks: Vec<&[u8]> = members.iter().map(|&i| units[i].abc.as_slice()).collect();
                    let abc = as3c_abc::merge::merge(&blocks, self.opts.debug);
                    for &i in &members[1..] {
                        units[i].abc.clear();
                    }
                    if let Some(abc) = abc {
                        units[first].abc = abc;
                    }
                }
                merged = true;
            }
        }
        let needs_flex_sdk = self.used_embed && self.swcs.lookup("mx.core:IFlexAsset").is_none();
        BatchResult {
            diags: std::mem::take(&mut self.s.cx.diags),
            units,
            aborted: self.s.cx.abort,
            merged,
            needs_flex_sdk,
            timeline_plugs: Vec::new(),
        }
    }

    fn dotted(&mut self, q: &QName) -> String {
        self.s.cx.qname_string(q).replace(':', ".")
    }

    fn unit_classes(&mut self, program: NodeId) -> Vec<(String, String, bool)> {
        let mut out = Vec::new();
        let clsdefs = self.s.nodes.program(program).clsdefs.clone();
        for c in clsdefs {
            let is_interface = matches!(self.s.ast.kind(c), as3c_syntax::Kind::ClassDefinition { is_interface: true, .. });
            let Some(cframe) = self.s.nodes.class(c).cframe else { continue };
            let Some(name) = self.s.cx.o(cframe).builder.and_then(|b| self.s.cx.b(b).classname.clone()) else { continue };
            let name = self.dotted(&name);
            let base = match self.s.cx.td(cframe).baseclass.and_then(|b| self.s.cx.td(b).qname.clone()) {
                Some(q) => self.dotted(&q),
                None => String::new(),
            };
            out.push((name, base, is_interface));
        }
        out
    }

    fn unit_metadata(&mut self, p: usize) -> Vec<Meta> {
        let (first, last) = self.plugs[p].nodes;
        let mut out = Vec::new();
        for i in first..last {
            let n = NodeId(i as u32);
            if !matches!(self.s.ast.kind(n), as3c_syntax::Kind::MetaData { .. }) {
                continue;
            }
            let Some(md) = self.s.nodes.get(n).and_then(|d| d.metadata.clone()) else { continue };
            let id = self.s.cx.str(md.id);
            if id == crate::sema::metadata::GO_TO_DEFINITION_HELP || id == crate::sema::metadata::GO_TO_CTOR_DEFINITION_HELP {
                continue;
            }
            let values = md.values.iter().map(|(k, v)| (k.map(|k| self.s.cx.str(k)), self.s.cx.str(*v))).collect();
            out.push((id, values));
        }
        out
    }

    fn errors(&self) -> i32 {
        self.s.cx.error_count()
    }

    fn with_ctx<R>(&mut self, p: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.s.cx.cur;
        self.s.cx.cur = self.plugs[p].ctx;
        let r = f(self);
        self.s.cx.cur = saved;
        r
    }

    // -------------------------------------------------------------------------------- parse

    fn parse(&mut self, start: usize, end: usize) {
        for i in start..end {
            let p = self.order[i];
            self.s.cx.emitter = self.plugs[p].emitter;
            self.s.cx.new_owner = Some(p);
            let first_node = self.s.ast.nodes.len();
            let program = match &self.plugs[p].source {
                PlugSource::Swc(script) => {
                    let script = *script;
                    let abc = &self.swcs.scripts[script].1.abc;
                    let file = as3c_abc::read(abc).ok();
                    let ctx = self.plugs[p].ctx;
                    match file {
                        Some(f) => {
                            let mut ap = crate::sema::abcparse::AbcParser::new(&mut self.s, &f, ctx);
                            ap.collect_top_level = true;
                            ap.build_ast_for_classes = true;
                            ap.parse_abc(&mut self.s)
                        }
                        None => None,
                    }
                }
                PlugSource::File(f) => {
                    let (text, path) = (f.text.clone(), f.path.clone());
                    self.parse_source(p, &text, &path)
                }
                PlugSource::Generated { name, text } => {
                    let (text, path) = (text.clone(), name.clone());
                    self.parse_source(p, &text, &path)
                }
                PlugSource::Timeline(t) => {
                    let (text, path) = (t.script.clone(), t.filename.clone());
                    let mut f = as3c_syntax::FactoryState::default();
                    let program = self.parse_source_state(p, &text, &path, Some(&mut f));
                    if let Some(prog) = program {
                        let saved = self.s.cx.cur;
                        self.s.cx.cur = self.plugs[p].ctx;
                        self.movie_clip_maker(p, prog, f);
                        self.s.cx.cur = saved;
                    }
                    program
                }
            };
            if program.is_none() {
                // ASC would throw on a null ProgramNode later; stop like an exception would.
                self.s.cx.abort = true;
            }
            self.plugs[p].program = program;
            self.plugs[p].nodes = (first_node, self.s.ast.nodes.len());
            if program.is_some() && !self.plugs[p].is_swc {
                self.plugs[p].has_metadata = self.syntax_tree_metadata(p);
                self.syntax_tree_evaluate(p);
                self.check_file_name(p);
                // Extension.parse1 (EmbedExtension, StyleExtension), each while the plug has
                // no errors.
                if self.plugs[p].has_metadata && self.errors() == 0 {
                    self.embed_skin_classes(p);
                }
                if self.plugs[p].has_metadata && self.errors() == 0 {
                    self.style_evaluate(p);
                }
            }
            // plug.context.getNodeFactory().pkg_defs.clear(); compound_names.clear()
            self.s.shared.compound_names.clear();
            self.s.cx.new_owner = None;
        }
        // Extension.parse2: EmbedExtension.
        for i in start..end {
            let p = self.order[i];
            if self.plugs[p].is_swc || !self.plugs[p].has_metadata || self.errors() != 0 || self.s.cx.abort {
                continue;
            }
            self.embed_evaluate(p);
        }
    }

    fn parse_source(&mut self, p: usize, text: &[u8], path: &str) -> Option<NodeId> {
        self.parse_source_state(p, text, path, None)
    }

    /// [`Self::parse_source`] continuing (and returning in `state`) a NodeFactory state.
    fn parse_source_state(&mut self, p: usize, text: &[u8], path: &str, state: Option<&mut as3c_syntax::FactoryState>) -> Option<NodeId> {
        let ctx = self.plugs[p].ctx;
        let saved = self.s.cx.cur;
        self.s.cx.cur = ctx;
        let includes = Includes(self.class_path);
        let popts = as3c_syntax::ParseOptions {
            as3_dialect: self.s.cx.dialect == 10,
            vectors: self.s.cx.es4_vectors,
            // Only a class file's comment left open is an error (1204): in a frame's script legacy
            // 5.5 says nothing.
            save_comments: match &self.plugs[p].source {
                PlugSource::File(_) => true,
                PlugSource::Timeline(t) => t.class_provided,
                _ => false,
            },
            config_code: self.opts.config_code.clone(),
            prior_errors: self.s.cx.err_count as usize,
            omit_trace: self.opts.omit_trace,
            include_resolver: Some(&includes),
            ..Default::default()
        };
        let first_include = self.s.ast.includes.len();
        let ast = std::mem::take(&mut self.s.ast);
        let parsed = match state {
            Some(f) => as3c_syntax::parse_into_state(ast, text, path, &popts, &mut self.s.shared, f),
            None => as3c_syntax::parse_into(ast, text, path, &popts, &mut self.s.shared),
        };
        self.s.ast = parsed.ast;
        for e in &parsed.errors {
            self.s.cx.diags.push(Diag {
                origin: e.origin.clone(),
                line: e.line as i32,
                col: e.column as i32,
                code: e.code,
                message: e.message.clone(),
                warning: false,
                owner: Some(p),
            });
            self.s.cx.err_count += 1;
        }
        self.s.cx.ctxs[ctx].input = Some(InputBuffer::new(parsed.text.clone()));
        self.plugs[p].final_mark = parsed.final_mark;
        let program = parsed.program;
        if let Some(program) = program {
            self.s.nodes.d(program).cx = Some(ctx);
            assign_include_contexts_from(&mut self.s, first_include);
            let mut ce = ConfigurationEvaluator::new();
            ce.eval(&mut self.s, program);
        }
        self.s.cx.cur = saved;
        program
    }

    // ------------------------------------------------------------------------ flow analysis

    fn fa_part1(&mut self, start: usize, end: usize) {
        for i in start..end {
            let p = self.order[i];
            let Some(program) = self.plugs[p].program else { continue };
            if self.errors() != 0 || self.s.nodes.program(program).state != 0 || self.s.cx.abort {
                continue;
            }
            self.with_ctx(p, |b| {
                let gb = b.s.cx.new_builder(crate::sema::builder::BuilderKind::Global { is_in_package: false }, None);
                let global = b.s.cx.new_obj_built(gb, None);
                b.s.cx.push_scope(global);
                let mut fa = FlowAnalyzer::new();
                fa.unit_mark = b.plugs[p].final_mark;
                let (first, last) = b.plugs[p].nodes;
                link_function_definitions_in(&mut b.s, &mut fa, first, last);
                fa.eval(&mut b.s, program);
                b.s.cx.pop_scope();
                b.plugs[p].fa = Some(fa);
            });
        }
    }

    fn fa_part2(&mut self) {
        self.inherit_slots(Dep::I);
        self.inherit_slots(Dep::N);
        for i in 0..self.order.len() {
            let p = self.order[i];
            let Some(program) = self.plugs[p].program else { break };
            if self.errors() == 0 && self.s.nodes.program(program).state == 1 && self.plugs[p].fa.is_some() && !self.s.cx.abort {
                let frame = self.s.nodes.program(program).frame.expect("frame");
                self.with_ctx(p, |b| {
                    let mut fa = b.plugs[p].fa.take().unwrap();
                    b.s.cx.push_scope(frame);
                    fa.eval(&mut b.s, program);
                    b.s.cx.pop_scope();
                    b.plugs[p].fa = Some(fa);
                });
            }
        }
    }

    // ---------------------------------------------------------------- dependency resolution

    fn add_dependency(&mut self, dep: usize, def: usize, t: Dep, w: Weight) {
        if dep == def {
            return;
        }
        if !self.processed[t.idx()].contains(&(dep, def)) && !self.unprocessed[t.idx()].contains(&(dep, def)) {
            self.unprocessed[t.idx()].push((dep, def));
        }
        if t == Dep::I {
            self.inheritance.add_dependency(dep, def, w);
        }
    }

    /// `addDependency`'s last step when exporting a SWC: the name goes into the unit's set.
    fn record_dep(&mut self, dep: usize, t: Dep, name: &str) {
        if !self.opts.swc_export || name.is_empty() {
            return;
        }
        let jv = self.opts.java_maps;
        let sets = self.plugs[dep]
            .catalog
            .get_or_insert_with(|| Box::new([unit_set(jv, Dep::I), unit_set(jv, Dep::N), unit_set(jv, Dep::S), unit_set(jv, Dep::E)]));
        sets[t.idx()].put(qname_hash(name), name.to_string());
    }

    fn fresh_weight(&mut self) -> Weight {
        self.fresh += 1;
        Weight::Fresh(self.fresh)
    }

    fn take_set(&mut self, p: usize, which: fn(&mut crate::sema::nodes::ProgramData) -> &mut Vec<RefId>) -> Vec<RefId> {
        match self.plugs[p].program {
            Some(prog) => std::mem::take(which(self.s.nodes.program(prog))),
            None => Vec::new(),
        }
    }

    /// `resolveDependenciesForNode`: each reference's open namespaces in order, the first that
    /// names a plug wins. The set is cleared.
    fn resolve_for_node(&mut self, p: usize, refs: Vec<RefId>, t: Dep) {
        let mut seen: HashSet<String> = HashSet::new();
        for r in refs {
            let (name, nss) = {
                let rv = &self.s.cx.refs[r.0 as usize];
                (rv.name, rv.namespaces)
            };
            let nss: Vec<ObjId> = self.s.cx.nsl(nss).to_vec();
            let mut found = None;
            for ns in nss {
                let q = QName::new(ns, name);
                let key = self.s.cx.qname_string(&q);
                let def = match t {
                    Dep::I | Dep::S => self.find(&key, Some((ns, name)), false, true),
                    Dep::N | Dep::E => self.find(&key, Some((ns, name)), false, false),
                };
                if let Some(d) = def {
                    found = Some((d, key));
                    break;
                }
            }
            if let Some((d, key)) = found
                && seen.insert(key.clone())
            {
                if d != p {
                    self.record_dep(p, t, &key);
                }
                self.add_dependency(p, d, t, Weight::Interned(key));
            }
        }
    }

    /// `resolveDependenciesForSwcPlug`: the catalog dependencies of a SWC script, once per type.
    fn resolve_for_swc(&mut self, p: usize, t: Dep) {
        if self.errors() > 0 || self.plugs[p].swc_deps_resolved[t.idx()] {
            return;
        }
        self.plugs[p].swc_deps_resolved[t.idx()] = true;
        let names = swc_dep_order(self.opts.java_maps, &self.plugs[p].swc_deps[t.idx()], t);
        let mut found = Vec::new();
        for n in names {
            let def = match t {
                Dep::I | Dep::S => self.find_class(&n),
                Dep::N | Dep::E => self.find_definition(&n),
            };
            if let Some(d) = def {
                found.push((d, n));
            }
        }
        for (d, n) in found {
            if d != p {
                self.record_dep(p, t, &n);
            }
            let w = self.fresh_weight();
            self.add_dependency(p, d, t, w);
        }
    }

    fn resolve_inheritance(&mut self, start: usize, end: usize) {
        for i in start..end {
            let p = self.order[i];
            if self.plugs[p].is_swc {
                self.resolve_for_swc(p, Dep::I);
                self.resolve_for_swc(p, Dep::N);
            } else {
                let fa = self.take_set(p, |d| &mut d.fa_unresolved);
                self.resolve_for_node(p, fa, Dep::I);
                let ns = self.take_set(p, |d| &mut d.ns_unresolved);
                self.resolve_for_node(p, ns, Dep::N);
                self.resolve_skin_classes(p);
            }
        }
    }

    /// `resolveMultiNameDependencies(plug, "i")`: the unit's inheritance names (only
    /// `skinClass`es here), resolved ones removed from the set.
    fn resolve_skin_classes(&mut self, p: usize) {
        if self.errors() > 0 {
            return;
        }
        let names = std::mem::take(&mut self.plugs[p].skin_classes);
        let mut found = Vec::new();
        for n in names {
            match self.find_class(&n) {
                Some(d) => found.push((d, n)),
                None => self.plugs[p].skin_classes.push(n),
            }
        }
        for (d, n) in found {
            if d != p {
                self.record_dep(p, Dep::I, &n);
            }
            let w = self.fresh_weight();
            self.add_dependency(p, d, Dep::I, w);
        }
    }

    fn resolve_type(&mut self) {
        let n = self.order.len();
        for i in 0..n {
            let p = self.order[i];
            if self.plugs[p].program.is_none() {
                break;
            }
            if self.plugs[p].is_swc {
                self.resolve_for_swc(p, Dep::S);
            } else {
                let ce = self.take_set(p, |d| &mut d.ce_unresolved);
                self.resolve_for_node(p, ce, Dep::S);
            }
        }
        for i in 0..n {
            let p = self.order[i];
            if self.plugs[p].program.is_none() {
                break;
            }
            if !self.plugs[p].is_swc {
                let body = self.take_set(p, |d| &mut d.body_unresolved);
                self.resolve_for_node(p, body, Dep::S);
            }
        }
        for i in 0..n {
            let p = self.order[i];
            if self.plugs[p].program.is_none() {
                break;
            }
            if !self.plugs[p].is_swc {
                let ns = self.take_set(p, |d| &mut d.ns_unresolved);
                self.resolve_for_node(p, ns, Dep::N);
            }
        }
    }

    fn resolve_import_statements(&mut self) {
        let n = self.order.len();
        for i in 0..n {
            let p = self.order[i];
            let Some(program) = self.plugs[p].program else { break };
            let pkgs = self.s.nodes.program(program).package_unresolved.clone();
            for r in pkgs {
                let name = self.s.cx.refs[r.0 as usize].name;
                let dotted = self.s.cx.str(name);
                if self.has_package(&dotted) {
                    let ns = self.with_ctx(p, |b| b.s.cx.get_namespace(name, NS_PUBLIC));
                    self.s.cx.om(ns).set_package(true);
                }
            }
            let defs = self.s.nodes.program(program).import_def_unresolved.clone();
            for r in defs {
                let (name, nss) = {
                    let rv = &self.s.cx.refs[r.0 as usize];
                    (rv.name, rv.namespaces)
                };
                let Some(&ns) = self.s.cx.nsl(nss).first() else { continue };
                let k = self.s.cx.o(ns).ns_kind();
                if k == NS_PUBLIC || k == NS_INTERNAL {
                    let key = self.s.cx.qname_string(&QName::new(ns, name));
                    if self.find(&key, Some((ns, name)), true, false).is_some() {
                        let sym = self.s.cx.intern(&key);
                        self.s.cx.valid_imports.insert(sym);
                    }
                }
            }
        }
    }

    fn resolve_expression(&mut self) {
        let n = self.order.len();
        for i in 0..n {
            let p = self.order[i];
            if self.plugs[p].program.is_none() {
                break;
            }
            if self.plugs[p].is_swc {
                self.resolve_for_swc(p, Dep::E);
            } else {
                let rt = self.take_set(p, |d| &mut d.rt_unresolved);
                self.resolve_for_node(p, rt, Dep::E);
                self.resolve_expression_names(p);
            }
        }
    }

    /// `sortInheritance`: false after a circular inheritance error.
    fn sort_inheritance(&mut self) -> bool {
        let sorted = self.inheritance.topological_sort();
        if sorted.len() < self.order.len() {
            let missing: Vec<usize> = self.order.iter().copied().filter(|p| !sorted.contains(p)).collect();
            for p in missing {
                // CompilerAPI.CircularInheritance, logged against the plug's source.
                let origin = self.plugs[p].key.clone();
                self.s.cx.diags.push(Diag {
                    origin,
                    line: -1,
                    col: -1,
                    code: 0,
                    message: "The definition is in circular inheritance.".into(),
                    warning: false,
                    owner: Some(p),
                });
                self.s.cx.err_count += 1;
            }
            return false;
        }
        self.order = sorted;
        true
    }

    /// `inheritSlots(type)`: link each new (dependent, definer) pair's globals.
    fn inherit_slots(&mut self, t: Dep) {
        let pairs = std::mem::take(&mut self.unprocessed[t.idx()]);
        for &(dep, def) in &pairs {
            if self.plugs[dep].fa.is_none() {
                continue;
            }
            let (Some(dp), Some(fp)) = (self.plugs[dep].program, self.plugs[def].program) else { continue };
            let (Some(dep_frame), Some(def_frame)) = (self.s.nodes.program(dp).frame, self.s.nodes.program(fp).frame) else { continue };
            let Some(bui) = self.s.cx.o(dep_frame).builder else { continue };
            self.with_ctx(dep, |b| b.s.cx.inherit_slots_with(def_frame, dep_frame, bui, true));
        }
        self.processed[t.idx()].extend(pairs);
    }

    // ------------------------------------------------------------------------------- lookup

    fn has_package(&mut self, pkg: &str) -> bool {
        if let Some(&b) = self.package_cache.get(pkg) {
            return b;
        }
        let found = self.swcs.packages.contains(pkg) || self.class_path.has_package(pkg);
        self.package_cache.insert(pkg.to_string(), found);
        found
    }

    /// Does an already-parsed plug define the name? `qn` is the QName of the `QName` overloads
    /// (compared by namespace identity, as ASC does); without it, `key` is the colon form of the
    /// `String` overloads. `classes_only` is findClass's test. Returns (plug, SWC candidate).
    fn search_plugs(&mut self, key: &str, qn: Option<(ObjId, Sym)>, classes_only: bool) -> (Option<usize>, Option<usize>) {
        let (ns, local) = match qn {
            Some(q) => q,
            None => {
                let (pkg, local) = match key.rsplit_once(':') {
                    Some((a, b)) => (a.to_string(), b.to_string()),
                    None => (String::new(), key.to_string()),
                };
                // `plugs.get(0).context.getNamespace(fq.getNamespace())`
                let pn = self.s.cx.intern(&pkg);
                let ns = self.s.cx.get_namespace(pn, NS_PUBLIC);
                (ns, self.s.cx.intern(&local))
            }
        };
        for i in 0..self.order.len() {
            let p = self.order[i];
            let Some(program) = self.plugs[p].program else { break };
            if self.plugs[p].is_swc {
                if self.plugs[p].top_level.iter().any(|d| d == key) {
                    return (None, Some(p));
                }
                continue;
            }
            if classes_only {
                let clsdefs = self.s.nodes.program(program).clsdefs.clone();
                for c in clsdefs {
                    let cframe = self.s.nodes.class(c).cframe;
                    let cn = cframe.and_then(|f| self.s.cx.o(f).builder).and_then(|b| self.s.cx.b(b).classname.clone());
                    let Some(cn) = cn else { continue };
                    let hit = match qn {
                        // `classname.equals(qn)`: namespace identity and name.
                        Some(_) => cn.ns == Some(ns) && cn.name == local && cn.params.is_none(),
                        // `classname.toString().equals(name)`
                        None => self.s.cx.qname_string(&cn) == key,
                    };
                    if hit {
                        return (Some(p), None);
                    }
                }
            } else if let Some(frame) = self.s.nodes.program(program).frame {
                for kind in [GET_NAMES, SET_NAMES, VAR_NAMES, METHOD_NAMES] {
                    if self.s.cx.names_contains(frame, local, ns, kind) {
                        return (Some(p), None);
                    }
                }
            }
        }
        (None, None)
    }

    /// `findDefinition` / `findClass` (one cache; source on the class path beats a SWC).
    fn find(&mut self, key: &str, qn: Option<(ObjId, Sym)>, check_only: bool, classes_only: bool) -> Option<usize> {
        if let Some(&r) = self.find_cache.get(key) {
            match r {
                Found::None => return None,
                Found::Plug(p) => return Some(p),
                Found::Exists if check_only => return Some(usize::MAX),
                Found::Exists => {}
            }
        }
        let (mut result, swc_candidate) = self.search_plugs(key, qn, classes_only);
        if result.is_none() {
            result = self.search_class_path(key, check_only);
        }
        if result.is_none() {
            result = swc_candidate;
        }
        if result.is_none() {
            result = self.search_swc_groups(key, check_only);
        }
        let cached = match result {
            None => Found::None,
            Some(usize::MAX) => Found::Exists,
            Some(p) => Found::Plug(p),
        };
        self.find_cache.insert(key.to_string(), cached);
        result
    }

    /// `findDefinition(String, false, requester)`.
    fn find_definition(&mut self, key: &str) -> Option<usize> {
        self.find(key, None, false, false)
    }

    /// `findClass(String, requester)`.
    fn find_class(&mut self, key: &str) -> Option<usize> {
        self.find(key, None, false, true)
    }

    /// `searchClasspath`: the IDE adds a plug for `pkg/Name.as`. `usize::MAX` = exists.
    fn search_class_path(&mut self, key: &str, check_only: bool) -> Option<usize> {
        let dotted = key.replace(':', ".");
        let f = self.class_path.find(&dotted)?;
        if check_only {
            return Some(usize::MAX);
        }
        Some(self.add_source_plug(&dotted, f))
    }

    /// `searchSwcGroup`: playerglobal, then the library path, then the external library path.
    fn search_swc_groups(&mut self, key: &str, check_only: bool) -> Option<usize> {
        let script = self.swcs.lookup(key)?;
        if let Some(&p) = self.swc_plug.get(&script) {
            if !check_only && !self.plugs[p].top_level.iter().any(|d| d == key) {
                self.plugs[p].top_level.push(key.to_string());
            }
            return Some(p);
        }
        if check_only {
            return Some(usize::MAX);
        }
        Some(self.init_swc_plug(script, key))
    }

    // ----------------------------------------------------------------- constants, lint, code

    fn ce_part1(&mut self) {
        for i in 0..self.order.len() {
            let p = self.order[i];
            if self.plugs[p].ce.is_some() || self.errors() != 0 || self.s.cx.abort {
                continue;
            }
            let (Some(program), Some(mut fa)) = (self.plugs[p].program, self.plugs[p].fa.take()) else { continue };
            let frame = self.s.nodes.program(program).frame.expect("frame");
            let run_mde = (self.opts.emit_metadata || !self.plugs[p].is_swc) && !self.plugs[p].is_internal;
            self.with_ctx(p, |b| {
                b.s.cx.push_scope(frame);
                if run_mde {
                    let mut mde = crate::sema::metadata::MetaDataEvaluator::new(true, true);
                    mde.eval(&mut b.s, program);
                }
                let mut ce = ConstantEvaluator::new(&mut b.s, &mut fa);
                ce.preprocess_program(&mut b.s, program);
                let saved = ce.suspend();
                b.s.cx.pop_scope();
                b.plugs[p].ce = Some(saved);
            });
            self.plugs[p].fa = Some(fa);
        }
    }

    fn ce_part2(&mut self) {
        for i in 0..self.order.len() {
            let p = self.order[i];
            let Some(program) = self.plugs[p].program else { break };
            if self.errors() != 0 || self.s.cx.abort {
                continue;
            }
            let Some(saved) = self.plugs[p].ce.take() else { continue };
            let mut fa = self.plugs[p].fa.take().expect("fa");
            let frame = self.s.nodes.program(program).frame.expect("frame");
            let saved = self.with_ctx(p, |b| {
                b.s.cx.push_scope(frame);
                let mut ce = ConstantEvaluator::resume(&mut fa, saved);
                ce.eval(&mut b.s, program);
                b.s.cx.pop_scope();
                ce.suspend()
            });
            self.plugs[p].ce = Some(saved);
            self.plugs[p].fa = Some(fa);
        }
    }

    /// `resolvePlayerglobal`: every source plug inherits every loaded playerglobal plug.
    fn resolve_playerglobal(&mut self) {
        let pg: Vec<usize> = self.order.iter().copied().filter(|&p| self.plugs[p].is_playerglobal).collect();
        let src: Vec<usize> = self.order.iter().copied().filter(|&p| !self.plugs[p].is_swc).collect();
        for &s in &src {
            for &g in &pg {
                let w = self.fresh_weight();
                self.add_dependency(s, g, Dep::E, w);
            }
        }
        self.inherit_slots(Dep::E);
    }

    fn lint_evaluate(&mut self) {
        for i in 0..self.order.len() {
            let p = self.order[i];
            if self.plugs[p].is_swc || self.errors() != 0 || self.s.cx.abort {
                continue;
            }
            let Some(program) = self.plugs[p].program else { continue };
            let (Some(mut fa), Some(saved)) = (self.plugs[p].fa.take(), self.plugs[p].ce.take()) else { continue };
            let frame = self.s.nodes.program(program).frame.expect("frame");
            let disabled = self.opts.disabled_warnings.clone();
            self.with_ctx(p, |b| {
                b.s.cx.push_scope(frame);
                let cnd = &saved.cnd;
                let mut lint = LintEvaluator::new(&mut b.s, &mut fa, cnd, &disabled);
                lint.eval(&mut b.s, program);
                if !b.s.cx.abort {
                    lint.log_warnings(&mut b.s);
                }
                b.s.cx.pop_scope();
            });
            self.plugs[p].fa = Some(fa);
            self.plugs[p].ce = Some(saved);
        }
    }

    fn code_generate(&mut self) {
        if self.errors() > 0 || self.s.cx.abort {
            return;
        }
        for i in 0..self.order.len() {
            let p = self.order[i];
            if self.plugs[p].is_internal {
                continue;
            }
            if let PlugSource::Swc(script) = self.plugs[p].source {
                self.plugs[p].abc = Some(self.swcs.scripts[script].1.abc.clone());
                continue;
            }
            if self.errors() != 0 || self.s.cx.abort {
                continue;
            }
            let Some(program) = self.plugs[p].program else { continue };
            let (Some(mut fa), Some(saved)) = (self.plugs[p].fa.take(), self.plugs[p].ce.take()) else { continue };
            let frame = self.s.nodes.program(program).frame.expect("frame");
            self.s.cx.emitter = self.plugs[p].emitter;
            let debug = self.opts.debug;
            let classname = self.plugs[p].classname.clone();
            let abc = self.with_ctx(p, |b| {
                b.s.cx.push_scope(frame);
                // With debug info, the debug file name is legacy 5.5's "root;pkg/path;File.as".
                let cur = b.s.cx.cur;
                let saved_origin = b.s.cx.ctxs[cur].origin.clone();
                if debug {
                    b.s.cx.ctxs[cur].origin = get_error_origin(&classname, &saved_origin);
                }
                let mut cg = crate::codegen::cg::CodeGenerator::new(&b.s, &mut fa, &saved.cnd, debug);
                cg.program(&mut b.s, program);
                let out = if b.s.cx.error_count() == 0 && !b.s.cx.abort && !cg.abe.failed { Some(cg.abe.emit()) } else { None };
                if cg.abe.failed {
                    b.s.cx.abort = true;
                }
                if debug {
                    b.s.cx.ctxs[cur].origin = saved_origin;
                }
                b.s.cx.pop_scope();
                out
            });
            let emitted = abc.is_some();
            self.plugs[p].abc = abc;
            self.plugs[p].fa = Some(fa);
            self.plugs[p].ce = Some(saved);
            // Extension.generate (EmbedExtension's asset class checks).
            if emitted && self.errors() == 0 {
                self.embed_generate(p);
            }
        }
    }
}

/// `AuthBatchCompiler.getErrorOrigin(classname, origin)`: `/src/a/b/C.as` for class `a.b.C`
/// becomes `/src;a/b;C.as` (`/src;;C.as` for a top-level class). The origin is returned
/// unchanged when the class's file is not found in it.
pub fn get_error_origin(classname: &str, origin: &str) -> String {
    const SEP: char = std::path::MAIN_SEPARATOR;
    if classname.is_empty() {
        return origin.to_string();
    }
    let mut result = String::new();
    let mut leaf = classname.to_string();
    let first_dot = classname.find('.');
    if let Some(fd) = first_dot {
        let first_pkg = &classname[..fd];
        let mut pkg_path = first_pkg.to_string();
        if let Some(idx) = origin.rfind(&format!("{SEP}{first_pkg}{SEP}")) {
            let last_dot = classname.rfind('.').unwrap_or(fd);
            if last_dot > fd + 1 {
                pkg_path = classname[..last_dot].replace('.', &SEP.to_string());
            }
            leaf = classname[last_dot + 1..].to_string();
            result = format!("{};{};", &origin[..idx], pkg_path);
        }
    }
    if let Some(k) = origin.rfind(&format!("{SEP}{leaf}.")) {
        if first_dot.is_none() {
            result = format!("{};;", &origin[..k]);
        }
        result.push_str(&origin[k + 1..]);
        return result;
    }
    origin.to_string()
}

#[cfg(test)]
mod tests {
    use super::get_error_origin;

    #[test]
    fn error_origin() {
        assert_eq!(get_error_origin("p.C", "/src/p/C.as"), "/src;p;C.as");
        assert_eq!(get_error_origin("a.b.C", "/src/a/b/C.as"), "/src;a/b;C.as");
        assert_eq!(get_error_origin("C", "/src/C.as"), "/src;;C.as");
        assert_eq!(get_error_origin("x.C", "/src/y/D.as"), "/src/y/D.as");
    }
}
