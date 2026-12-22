//! as2c: an ActionScript 1 and 2 compiler that produces AVM1 bytecode laid out the way legacy 5.5
//! lays it out (legacy 5.5, with legacy 8/legacy 3 differences as a flavor).
//!
//! The library never prints or exits, keeps no global state between compilations, and is
//! pure Rust (it builds for `wasm32-unknown-unknown`).

pub mod ast;
pub mod avm1;
mod check;
pub mod classes;
pub mod codegen;
pub mod decompile;
pub mod diag;
pub mod emit;
pub mod encoding;
pub mod events;
pub mod intrinsics;
mod intrinsics_data;
pub mod lexer;
pub mod parser;
pub mod scope;
pub mod vfs;

pub use codegen::SceneResolver;
pub use diag::{Code, Diagnostic, Event, Listener, Severity, Span};
pub use vfs::{DiskFs, Layered, MemoryFs, SourceEncoding, SourceProvider};

use ast::{Stmt, StmtKind};
use codegen::{Config, Gen, TraceMode};
use diag::{Pos, Reporter, SourceMap};
use std::sync::Arc;
#[allow(unused_imports)]
use vfs::join as _join;

/// Which compiler to imitate where they differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flavor {
    /// Legacy 5.5.
    #[default]
    Legacy55,
    /// Legacy 8 and legacy 3.
    Legacy8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitKind {
    /// A timeline frame's script (may contain `#initclip` blocks).
    Frame,
    /// A button instance's script: `on (...)` handlers.
    Button,
    /// A movie clip instance's script: `onClipEvent (...)` and (SWF 6+) `on (...)` handlers.
    Clip,
}

/// One script to compile.
#[derive(Clone, Debug)]
pub struct Unit {
    /// Opaque id, returned in the output and in diagnostics.
    pub id: String,
    pub kind: UnitKind,
    /// The name used for the unit in diagnostics.
    pub file: String,
    pub source: Vec<u8>,
    /// The folder `#include` looks in first (the FLA's folder).
    pub include_dir: String,
}

/// What `compile` should produce.
#[derive(Clone, Debug, Default)]
pub enum Emit {
    /// Type-check only.
    Check,
    /// Return action blocks.
    #[default]
    Classes,
}

#[derive(Clone)]
pub struct Options {
    /// Class paths, searched in order (each ends with `/`, or is empty).
    pub class_paths: Vec<String>,
    /// Class files to compile, relative to a class path (`com/foo/Bar.as`).
    pub files: Vec<String>,
    /// The scripts to compile.
    pub units: Vec<Unit>,
    /// Target SWF version (default 8).
    pub version: Option<u8>,
    /// `Some("no")` omits trace actions; another name calls that function instead.
    pub trace: Option<String>,
    /// The "Export frame for classes" setting.
    pub frame: u32,
    /// Lay out class blocks as legacy 5.5 does (always on; kept for compatibility).
    pub legacy_layout: bool,
    /// ActionScript 1.0 ("ActionScript version" in Publish Settings).
    pub as1: bool,
    pub strict: bool,
    pub infer: bool,
    /// Resolves scene names and labels.
    pub scenes: Option<Arc<dyn SceneResolver>>,
    /// Searched last by `#include` (legacy 5.5's `Configuration/Include`).
    pub include_paths: Vec<String>,
    pub flavor: Flavor,
    /// Compile as legacy 5.5's Debug Movie does: no push merging, no registers.
    pub debug: bool,
    /// Note where each source line's code starts (the outputs' `lines`) without changing the
    /// code, as `debug` notes them for its own: for showing compiled code beside its source.
    pub lines: bool,
    /// For a legacy SWF Lite player, which has `fscommand2`.
    pub lite: bool,
    /// How `.as` files without a byte-order mark are read (legacy 5.5's \"default encoding\").
    pub source_encoding: SourceEncoding,
    /// Register ordering rules (for experiments; leave the default).
    #[doc(hidden)]
    pub count_rules: scope::CountRules,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            class_paths: Vec::new(),
            files: Vec::new(),
            units: Vec::new(),
            version: None,
            trace: None,
            frame: 1,
            legacy_layout: true,
            as1: false,
            strict: false,
            infer: false,
            scenes: None,
            include_paths: Vec::new(),
            flavor: Flavor::default(),
            debug: false,
            lines: false,
            lite: false,
            source_encoding: SourceEncoding::default(),
            count_rules: scope::CountRules::default(),
        }
    }
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("class_paths", &self.class_paths)
            .field("files", &self.files)
            .field("units", &self.units.len())
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

/// Actions and their (line, offset) table.
type Assembled = (Vec<u8>, Vec<(u32, u32)>);

/// A class's action block: the DoInitAction of its `__Packages.<name>` sprite.
#[derive(Clone, Debug)]
pub struct Block {
    pub name: String,
    pub actions: Vec<u8>,
    /// The class file, as found on the class path.
    pub file: String,
    /// Permit debugging (`Options::debug`): (line, offset in `actions`) where each line's
    /// code starts.
    pub lines: Vec<(u32, u32)>,
}

#[derive(Clone, Debug)]
pub struct InitClipOutput {
    /// The `#initclip` order argument.
    pub order: Option<u32>,
    pub actions: Vec<u8>,
    /// As `Block::lines`.
    pub lines: Vec<(u32, u32)>,
}

#[derive(Clone, Debug)]
pub struct HandlerOutput {
    /// Button: BUTTONCONDACTION condition bits (without the key). Clip: CLIPEVENTFLAGS.
    pub events: u32,
    /// The `keyPress` key code.
    pub key: Option<u8>,
    pub actions: Vec<u8>,
    /// The line of its `on` or `onClipEvent`.
    pub line: u32,
    /// As `Block::lines`.
    pub lines: Vec<(u32, u32)>,
}

impl HandlerOutput {
    /// The 16-bit BUTTONCONDACTION condition word: the event bits plus the key code in bits
    /// 9-15.
    pub fn button_condition(&self) -> u16 {
        (self.events as u16 & 0x1ff) | (u16::from(self.key.unwrap_or(0)) << 9)
    }
}

#[derive(Clone, Debug)]
pub struct UnitOutput {
    pub id: String,
    /// The DoAction body (frame units); just ActionEnd when nothing else is left.
    pub actions: Vec<u8>,
    /// As `Block::lines`, for `actions`.
    pub lines: Vec<(u32, u32)>,
    pub init_clips: Vec<InitClipOutput>,
    pub handlers: Vec<HandlerOutput>,
}

#[derive(Clone, Debug, Default)]
pub struct Compilation {
    pub diagnostics: Vec<Diagnostic>,
    /// Class blocks, in the order legacy 5.5 writes them.
    pub blocks: Vec<Block>,
    pub units: Vec<UnitOutput>,
    /// Legacy 5.5's own `mx` classes the compiled code names that were not found, or only their
    /// embedded declarations were: the movie has them only if something else brings them.
    pub names_only: Vec<String>,
}

impl Compilation {
    /// Whether any compiled code has `word` as a string.
    fn names(&self, word: &str) -> bool {
        let w = [word.as_bytes(), &[0]].concat();
        let has = |a: &[u8]| a.windows(w.len()).any(|x| x == w);
        self.blocks.iter().any(|b| has(&b.actions))
            || self.units.iter().any(|u| {
                has(&u.actions)
                    || u.init_clips.iter().any(|c| has(&c.actions))
                    || u.handlers.iter().any(|h| has(&h.actions))
            })
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }
}

struct Session<'l> {
    opts: Options,
    fs: Arc<dyn SourceProvider>,
    sm: SourceMap,
    rep: Reporter<'l>,
    classes: classes::Classes,
}

/// A unit after parsing and class discovery.
struct Parsed {
    unit: Unit,
    stmts: Vec<Stmt>,
    scope: classes::NameScope,
}

/// Compiles the units and class files of `opts`.
pub fn compile(
    opts: &Options,
    fs: Arc<dyn SourceProvider>,
    emit: Emit,
    listener: Option<&mut dyn Listener>,
) -> Compilation {
    let builtins = intrinsics::folders(opts.version.unwrap_or(8));
    let mut classes = classes::Classes::new(fs.clone(), opts.class_paths.clone(), builtins);
    classes.encoding = opts.source_encoding;
    classes.old_add = parser::old_add(opts.version.unwrap_or(8));
    classes.lite = opts.lite;
    classes.version = opts.version.unwrap_or(8);
    let mut s = Session {
        opts: opts.clone(),
        fs,
        sm: SourceMap::default(),
        rep: Reporter::new(listener),
        classes,
    };
    let mut out = Compilation::default();
    let _ = s.classes.load(&mut s.sm, "Object");
    // What literals are: their members are checked.
    for c in [
        "Array",
        "Boolean",
        "Function",
        "MovieClip",
        "Number",
        "String",
    ] {
        let _ = s.classes.load(&mut s.sm, c);
    }
    // 1. Parse the units and find the classes they use.
    let mut parsed = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for u in &opts.units {
        s.rep.unit = Some(u.id.clone());
        if let Some(stmts) = s.parse_unit(u) {
            let scope = classes::NameScope::from_stmts(&stmts, "");
            let mut d = classes::Discover::new(&mut s.classes, &mut s.sm, scope.clone());
            d.stmts(&stmts);
            for c in d.ordered(false) {
                if !used.contains(&c) {
                    used.push(c);
                }
            }
            parsed.push(Parsed {
                unit: u.clone(),
                stmts,
                scope,
            });
        }
        s.flush_class_errors();
        s.rep.unit = None;
    }
    // 2. The class files given.
    let mut roots = used.clone();
    for f in &opts.files {
        let name = f.trim_end_matches(".as").replace(['/', '\\'], ".");
        if s.classes.load(&mut s.sm, &name).is_none() {
            s.rep.report(
                &s.sm,
                Severity::Error,
                Code::ClassNotFound,
                not_loaded(&name),
                None,
            );
        } else if !roots.contains(&name) {
            roots.push(name);
        }
    }
    s.flush_class_errors();
    // 3. Order and discover the classes to compile.
    let order = s.class_order(&roots);
    s.flush_class_errors();
    // 4. Generate.
    for p in &parsed {
        s.rep.unit = Some(p.unit.id.clone());
        if let Some(o) = s.unit(p)
            && !matches!(emit, Emit::Check)
        {
            out.units.push(o);
        }
        s.rep.unit = None;
    }
    for name in order {
        if let Some((b, lines)) = s.class_block(&name)
            && !matches!(emit, Emit::Check)
        {
            out.blocks.push(Block {
                name: format!("__Packages.{name}"),
                actions: b,
                file: s
                    .classes
                    .get(&name)
                    .map(|c| c.file.clone())
                    .unwrap_or_default(),
                lines,
            });
        }
    }
    // Not all of them have a declaration here: mx.controls.Alert is just looked for. So is any
    // name a package's class uses (a method it calls, `Array`), in that package: only one
    // written in full is a class that isn't there.
    let written = |text: &str, name: &str| {
        text.match_indices(name).any(|(i, _)| {
            !text[i + name.len()..].starts_with(|c: char| c.is_alphanumeric() || "_$".contains(c))
        })
    };
    let mut unknown: Vec<&String> = (s.classes.missing.iter())
        .filter(|n| {
            let class = n
                .split('.')
                .position(|w| w.starts_with(|c: char| c.is_uppercase()));
            n.starts_with("mx.")
                && class == Some(n.matches('.').count())
                && s.sm.files.iter().any(|f| written(&f.text, n))
        })
        .collect();
    unknown.sort();
    out.names_only = (s.classes.load_order.iter())
        .filter(|n| (s.classes.get(n)).is_some_and(|c| c.file.starts_with("<builtin>/mx/")))
        .chain(unknown)
        .filter(|n| n.split('.').all(|w| out.names(w)))
        .cloned()
        .collect();
    out.diagnostics = std::mem::take(&mut s.rep.diagnostics);
    // A class whose file has an error is there: only that error is said.
    let broken: Vec<String> = (s.classes.broken.iter())
        .flat_map(|n| [n.as_str(), n.rsplit('.').next().unwrap_or(n)])
        .map(not_loaded)
        .collect();
    out.diagnostics
        .retain(|d| d.code != Code::ClassNotFound || !broken.contains(&d.message));
    out
}

fn not_loaded(name: &str) -> String {
    format!("The class or interface '{name}' could not be loaded.")
}

/// Parses one script without loading anything else, for "Check Syntax" and live error marks.
pub fn check_syntax(src: &str, file: &str) -> Vec<Diagnostic> {
    check_syntax_for(src, file, 8, false)
}

/// [`check_syntax`] for a target SWF version (`add` is an operator up to 7), in ActionScript 1.0
/// if `as1` (the class words are names there).
pub fn check_syntax_for(src: &str, file: &str, version: u8, as1: bool) -> Vec<Diagnostic> {
    let mut sm = SourceMap::default();
    let fid = sm.add(file.to_string(), src.to_string());
    let mode = if file.ends_with(".as") {
        parser::Mode::ClassFile
    } else {
        parser::Mode::Script
    };
    let mut rep = Reporter::new(None);
    let mut loader =
        |_: &str, p: Pos| -> Result<(u32, String), diag::Error> { Ok((p.file, String::new())) };
    if let Err(e) = parser::parse(
        src,
        fid,
        mode,
        as1,
        parser::old_add(version),
        Some(&mut loader),
    ) {
        rep.report(&sm, Severity::Error, e.code, e.msg, Some((e.pos, e.end)));
    }
    rep.diagnostics
}

impl Session<'_> {
    fn version(&self) -> u8 {
        self.opts.version.unwrap_or(8)
    }

    fn trace_mode(&self) -> TraceMode {
        match self.opts.trace.as_deref() {
            None => TraceMode::Normal,
            Some("no") => TraceMode::Omit,
            Some(f) => TraceMode::Function(f.to_string()),
        }
    }

    fn error(&mut self, e: &diag::Error) {
        self.rep.report(
            &self.sm,
            Severity::Error,
            e.code,
            e.msg.clone(),
            Some((e.pos, e.end)),
        );
    }

    fn parse_unit(&mut self, u: &Unit) -> Option<Vec<Stmt>> {
        let text = vfs::decode_source(&u.source);
        let fid = self.sm.add(u.file.clone(), text.clone());
        let fs = self.fs.clone();
        let include_dir = u.include_dir.clone();
        let include_paths = self.opts.include_paths.clone();
        let enc = self.opts.source_encoding;
        let sm = &mut self.sm;
        // Each loaded include remembers its own folder for nested includes.
        let mut dirs: Vec<(u32, String)> = Vec::new();
        let mut loader = |name: &str, at: Pos| -> Result<(u32, String), diag::Error> {
            // (A script written on Windows has `\`.)
            let name = &name.replace('\\', "/");
            let mut cands = vec![vfs::join(&include_dir, name)];
            if let Some((_, d)) = dirs.iter().find(|(f, _)| *f == at.file) {
                cands.push(vfs::join(d, name));
            }
            for p in &include_paths {
                cands.push(vfs::join(p, name));
            }
            for c in cands {
                if let Some(b) = fs.read(&c) {
                    let t = vfs::decode_source_with(&b, enc);
                    let id = sm.add(c.clone(), t.clone());
                    dirs.push((id, vfs::dirname(&c).to_string()));
                    return Ok((id, t));
                }
            }
            Err(diag::Error::new(
                Code::IncludeNotFound,
                format!("Error opening include file {name}: File not found."),
                at,
            ))
        };
        match parser::parse(
            &text,
            fid,
            parser::Mode::Script,
            self.opts.as1,
            parser::old_add(self.opts.version.unwrap_or(8)),
            Some(&mut loader),
        ) {
            Ok(s) => Some(s),
            Err(e) => {
                self.error(&e);
                None
            }
        }
    }

    fn flush_class_errors(&mut self) {
        for e in std::mem::take(&mut self.classes.errors) {
            self.error(&e);
        }
    }

    fn config<'s>(&'s self, scope: &classes::NameScope, class: Option<String>) -> Config<'s> {
        Config {
            version: self.version(),
            as1: self.opts.as1,
            trace: self.trace_mode(),
            scenes: self.opts.scenes.as_deref(),
            unit: self.rep.unit.clone().unwrap_or_default(),
            min_function2: if self.opts.flavor == Flavor::Legacy8 {
                7
            } else {
                6
            },
            rules: self.opts.count_rules,
            debug: self.opts.debug,
            lines: self.opts.lines,
            legacy8: self.opts.flavor == Flavor::Legacy8,
            env: Some(codegen::Env {
                classes: &self.classes,
                scope: scope.clone(),
                class,
            }),
        }
    }

    /// The classes to compile, in the order legacy 5.5 writes them: a depth-first walk that writes
    /// a class after its superclass and interfaces, then visits the classes its code uses.
    fn class_order(&mut self, roots: &[String]) -> Vec<String> {
        let mut done: Vec<String> = Vec::new();
        let mut visiting: std::collections::HashSet<String> = Default::default();
        for r in roots {
            self.visit_class(r, &mut done, &mut visiting);
        }
        done.into_iter()
            .filter(|n| self.classes.get(n).is_some_and(|c| !c.intrinsic))
            .collect()
    }

    fn visit_class(
        &mut self,
        name: &str,
        done: &mut Vec<String>,
        visiting: &mut std::collections::HashSet<String>,
    ) {
        if done.iter().any(|d| d == name) || !visiting.insert(name.to_string()) {
            return;
        }
        // A class found through an import is named without being loaded (`resolve_type`
        // takes the import's word for it): load it now (mx.transitions.Tween's imported
        // OnEnterFrameBeacon and BroadcasterMX, used only in its code).
        if self.classes.get(name).is_none() {
            self.classes.load(&mut self.sm, name);
        }
        let Some(c) = self.classes.get(name) else {
            return;
        };
        let intrinsic = c.intrinsic;
        let deps: Vec<String> = c
            .superclass
            .iter()
            .chain(c.interfaces.iter())
            .cloned()
            .collect();
        for d in deps {
            self.visit_class(&d, done, visiting);
        }
        // The classes its static initialisers use, before it (they run when it is defined:
        // mx.transitions.Tween's OnEnterFrameBeacon and BroadcasterMX come first in legacy 5.5's
        // SWFs).
        if !intrinsic {
            let (def, scope) = {
                let c = self.classes.get(name).unwrap();
                (c.def.clone(), c.scope.clone())
            };
            let mut d = classes::Discover::new(&mut self.classes, &mut self.sm, scope);
            for m in &def.members {
                if let ast::MemberKind::Var(v) = &m.kind
                    && m.mods.is_static
                    && let Some(e) = &v.init
                {
                    d.static_init(e);
                }
            }
            let first: Vec<String> = d.found.clone();
            for f in first {
                if f != name {
                    if self.classes.get(&f).is_none() {
                        self.classes.load(&mut self.sm, &f);
                    }
                    self.visit_class(&f, done, visiting);
                }
            }
        }
        if done.iter().any(|d| d == name) {
            return;
        }
        done.push(name.to_string());
        if intrinsic {
            return;
        }
        let (def, scope) = {
            let c = self.classes.get(name).unwrap();
            (c.def.clone(), c.scope.clone())
        };
        let mut d = classes::Discover::new(&mut self.classes, &mut self.sm, scope);
        d.class(&def);
        let found = d.ordered(false);
        for f in found {
            self.visit_class(&f, done, visiting);
        }
    }

    /// Lines as (line, offset).
    fn lines(&self, l: Vec<(diag::Pos, usize)>) -> Vec<(u32, u32)> {
        l.into_iter()
            .filter_map(|(p, at)| {
                let f = self.sm.files.get(p.file as usize)?;
                Some((f.line_col(p.offset as usize).0 as u32, at as u32))
            })
            .collect()
    }

    fn line_of(&self, p: diag::Pos) -> u32 {
        self.sm
            .files
            .get(p.file as usize)
            .map_or(0, |f| f.line_col(p.offset as usize).0 as u32)
    }

    /// Reports a class's or script's mistakes, one a line as legacy 5.5 does, in their order.
    /// Whether there were any.
    fn wrong(&mut self, mut errs: Vec<diag::Error>) -> bool {
        errs.sort_by_key(|e| (e.pos.file, e.pos.offset));
        let mut last = None;
        for e in &errs {
            let line = Some((e.pos.file, self.line_of(e.pos)));
            if line != last {
                self.error(e);
            }
            last = line;
        }
        last.is_some()
    }

    fn class_block(&mut self, name: &str) -> Option<Assembled> {
        let v = self.version();
        let scope = self.classes.get(name)?.scope.clone();
        let cls = self.classes.get(name)?;
        let mut g = Gen::new(self.config(&scope, Some(name.to_string())));
        let ins = g.class_block(cls);
        let mut errs = std::mem::take(&mut g.errors);
        drop(g);
        errs.extend(check::class(&self.classes, cls));
        if self.wrong(errs) {
            return None;
        }
        let a = emit::assemble_all(ins, v, !self.opts.debug);
        if !a.too_long.is_empty() {
            let mut g = Gen::new(Config {
                debug: true,
                ..self.config(&scope, Some(name.to_string()))
            });
            let ins = g.class_block(self.classes.get(name)?);
            drop(g);
            self.too_long(ins, None);
        }
        Some((a.bytes, self.lines(a.lines)))
    }

    /// Warns about the blocks that don't fit, each at its line: `ins` is the code made again
    /// with its lines (Permit debugging's).
    fn too_long(&mut self, ins: Vec<emit::Ins>, start: Option<diag::Pos>) {
        let a = emit::assemble_all(ins, self.version(), false);
        for t in &a.too_long {
            let before = a.lines.iter().rev().find(|(_, at)| *at <= t.at);
            let pos = before.or(a.lines.first()).map(|l| l.0).or(start);
            self.rep.report(
                &self.sm,
                Severity::Warning,
                Code::TooLong,
                format!(
                    "This {} is longer than {} KB of actions, the most a SWF file can have: the movie will not run it correctly. Divide it into several functions or scripts.",
                    t.what, t.kb
                ),
                pos.map(|p| (p, p.offset)),
            );
        }
    }

    /// Compiles a statement list as one action block.
    fn block(&mut self, stmts: &[Stmt], scope: &classes::NameScope) -> Option<Assembled> {
        let v = self.version();
        let mut g = Gen::new(self.config(scope, None));
        g.collect_functions(stmts);
        let mut ins = Vec::new();
        g.block(&mut ins, stmts);
        let mut errs = std::mem::take(&mut g.errors);
        drop(g);
        errs.extend(check::script(&self.classes, scope, stmts, self.opts.as1));
        if self.wrong(errs) {
            return None;
        }
        let a = emit::assemble_all(ins, v, !self.opts.debug);
        if !a.too_long.is_empty() {
            let mut g = Gen::new(Config {
                debug: true,
                ..self.config(scope, None)
            });
            g.collect_functions(stmts);
            let mut ins = Vec::new();
            g.block(&mut ins, stmts);
            drop(g);
            self.too_long(ins, stmts.first().map(|s| s.pos));
        }
        Some((a.bytes, self.lines(a.lines)))
    }

    fn unit(&mut self, p: &Parsed) -> Option<UnitOutput> {
        let u = &p.unit;
        let stmts = p.stmts.clone();
        let scope = &p.scope;
        let mut out = UnitOutput {
            id: u.id.clone(),
            actions: vec![0],
            lines: Vec::new(),
            init_clips: Vec::new(),
            handlers: Vec::new(),
        };
        let mut ok = true;
        match u.kind {
            UnitKind::Frame => {
                let mut rest = Vec::new();
                for s in stmts {
                    match s.kind {
                        StmtKind::InitClip(order, body) => match self.block(&body, scope) {
                            Some((a, lines)) => out.init_clips.push(InitClipOutput {
                                order,
                                actions: a,
                                lines,
                            }),
                            None => ok = false,
                        },
                        _ => rest.push(s),
                    }
                }
                match self.block(&rest, scope) {
                    Some((a, lines)) => {
                        out.actions = a;
                        out.lines = lines;
                    }
                    None => ok = false,
                }
            }
            UnitKind::Button | UnitKind::Clip => {
                let button = u.kind == UnitKind::Button;
                for s in stmts {
                    let (evs, body, on) = match s.kind {
                        StmtKind::On(e, b) => (e, b, true),
                        StmtKind::OnClipEvent(e, b) => (e, b, false),
                        StmtKind::Empty => continue,
                        _ => {
                            let msg = if button {
                                "Statement must appear within on handler"
                            } else {
                                "Statement must appear within on/onClipEvent handler"
                            };
                            self.error(&diag::Error::new(Code::Handler, msg, s.pos));
                            ok = false;
                            continue;
                        }
                    };
                    if button && !on {
                        self.error(&diag::Error::new(
                            Code::Handler,
                            "Clip events are permitted only for movie clip instances",
                            s.pos,
                        ));
                        ok = false;
                        continue;
                    }
                    let mut flags = 0u32;
                    let mut key = None;
                    for ev in &evs {
                        let f = if button {
                            events::button_event(&ev.name).map(u32::from)
                        } else if on {
                            events::clip_mouse_event(&ev.name)
                        } else {
                            events::clip_event(&ev.name)
                        };
                        let Some(f) = f else {
                            let msg = if on {
                                "Invalid mouse event specified."
                            } else {
                                "Invalid clip event specified."
                            };
                            self.error(&diag::Error::new(Code::Handler, msg, ev.pos));
                            ok = false;
                            continue;
                        };
                        flags |= f;
                        if let Some(k) = &ev.key {
                            match events::key_code(k) {
                                Some(c) => key = Some(c),
                                None => {
                                    self.error(&diag::Error::new(
                                        Code::Handler,
                                        "Invalid key code.",
                                        ev.pos,
                                    ));
                                    ok = false;
                                }
                            }
                        }
                    }
                    let line = self.line_of(s.pos);
                    match self.block(&body, scope) {
                        Some((a, lines)) => out.handlers.push(HandlerOutput {
                            events: flags,
                            key,
                            actions: a,
                            line,
                            lines,
                        }),
                        None => ok = false,
                    }
                }
            }
        }
        ok.then_some(out)
    }
}
