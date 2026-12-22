//! ASC's `ScriptCompiler` (`macromedia.asc.embedding.ScriptCompiler`): compiles several source
//! files into one ABC with one shared emitter, each file its own script. With `builtin` set
//! (ASC's `-builtin`) the first script is moved last, as the AVM expects of a builtin library
//! such as `playerglobal` (whose `Object` and `Class` the sources define themselves).
//!
//! Not ported: imported ABC files (`-import`), the class-path search for undeclared classes
//! (ASC looks for `pkg/Name.as` relative to the working directory), `-optimize`, `-apiversioning`
//! and the `.h`/`.cpp` native tables.

use crate::sema::Sema;
use crate::sema::compile::{assign_include_contexts_from, link_function_definitions_in};
use crate::sema::config::ConfigurationEvaluator;
use crate::sema::constant::{CeSaved, ConstantEvaluator};
use crate::sema::cx::Diag;
use crate::sema::flow::FlowAnalyzer;
use crate::sema::intern::Sym;
use crate::sema::world::*;
use as3c_syntax::input::InputBuffer;
use as3c_syntax::{IncludeResolver, NodeId};

/// ScriptCompiler's switches.
#[derive(Clone, Debug, Default)]
pub struct ScriptOptions {
    /// `-builtin`: move the first script last.
    pub builtin: bool,
    /// `-strict`.
    pub strict: bool,
    /// `-AS3` (dialect 10; otherwise 9).
    pub as3: bool,
    /// `-d`.
    pub debug: bool,
    /// `CONFIG::` constants as ASC's generated source.
    pub config_code: Option<String>,
}

/// One source file.
#[derive(Clone, Debug)]
pub struct ScriptSource {
    pub path: String,
    pub text: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct ScriptResult {
    pub diags: Vec<Diag>,
    /// ASC would have thrown.
    pub aborted: bool,
    /// The ABC file, when there were no errors.
    pub abc: Option<Vec<u8>>,
    /// The name of each of its scripts (the file name of the program it comes from), in order.
    pub script_names: Vec<String>,
    /// References ASC reports as "not resolved" (on stderr; they are not errors):
    /// (file, line, multiname).
    pub unresolved: Vec<(String, i32, String)>,
}

struct Unit {
    path: String,
    ctx: usize,
    program: Option<NodeId>,
    nodes: (usize, usize),
    final_mark: i32,
    fa: Option<FlowAnalyzer>,
    ce: Option<CeSaved>,
}

/// ScriptCompiler's `Pair` in a Java `HashSet`: iteration follows the bucket of the hash taken
/// when the pair was added (`((17 + i) * 17) + where`), then insertion order.
#[derive(Default)]
struct PairSet {
    items: Vec<(i32, usize, usize, bool)>,
}

impl PairSet {
    fn hash(i: usize, w: usize) -> i32 {
        ((17 + i as i32).wrapping_mul(17)).wrapping_add(w as i32)
    }

    /// `HashSet.contains`: Java looks in the bucket of the pair's hash *now*, but
    /// sortInheritance renumbers pairs in place without rehashing them, so a renumbered pair is
    /// found only while its new hash equals the one it was added with. (importType therefore
    /// inherits most inheritance pairs a second time.)
    fn contains(&self, i: usize, w: usize) -> bool {
        let h = Self::hash(i, w);
        self.items.iter().any(|&(oh, a, b, _)| oh == h && a == i && b == w)
    }

    fn add(&mut self, i: usize, w: usize) {
        if !self.contains(i, w) {
            self.items.push((Self::hash(i, w), i, w, false));
        }
    }

    /// Java 8 `HashMap` iteration: buckets upwards, chains in insertion order.
    fn order(&self) -> Vec<usize> {
        let mut cap = 16usize;
        while self.items.len() > cap * 3 / 4 {
            cap *= 2;
        }
        let mut idx: Vec<usize> = (0..self.items.len()).collect();
        idx.sort_by_key(|&k| {
            let h = self.items[k].0;
            ((h ^ ((h as u32) >> 16) as i32) as usize) & (cap - 1)
        });
        idx
    }

    fn remap(&mut self, tsort: &[usize]) {
        for it in &mut self.items {
            it.1 = tsort.iter().position(|&x| x == it.1).unwrap_or(it.1);
            it.2 = tsort.iter().position(|&x| x == it.2).unwrap_or(it.2);
        }
    }
}

pub struct ScriptCompiler<'a> {
    s: Sema,
    opts: ScriptOptions,
    includes: &'a dyn IncludeResolver,
    units: Vec<Unit>,
    emitter: usize,
    inheritance: PairSet,
    types: PairSet,
    expr: PairSet,
    unresolved: Vec<(String, i32, String)>,
}

impl std::fmt::Debug for ScriptCompiler<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptCompiler").field("units", &self.units.len()).finish()
    }
}

/// Compile `files` (ScriptCompiler's command line order) into one ABC.
pub fn compile(opts: &ScriptOptions, includes: &dyn IncludeResolver, files: &[ScriptSource]) -> ScriptResult {
    let mut c = ScriptCompiler::new(opts.clone(), includes);
    c.run(files)
}

impl<'a> ScriptCompiler<'a> {
    pub fn new(opts: ScriptOptions, includes: &'a dyn IncludeResolver) -> ScriptCompiler<'a> {
        let mut s = Sema::default();
        s.cx.use_static_semantics = opts.strict;
        s.cx.dialect = if opts.as3 { 10 } else { 9 };
        // setAbcVersion(TARGET_AVM2)
        s.cx.es4_numerics = false;
        s.cx.es4_nullability = false;
        s.cx.es4_vectors = true;
        s.cx.abc_version = 1;
        let emitter = s.cx.new_emitter();
        ScriptCompiler {
            s,
            opts,
            includes,
            units: Vec::new(),
            emitter,
            inheritance: PairSet::default(),
            types: PairSet::default(),
            expr: PairSet::default(),
            unresolved: Vec::new(),
        }
    }

    fn errors(&self) -> i32 {
        self.s.cx.error_count()
    }

    fn ok(&self) -> bool {
        self.errors() == 0 && !self.s.cx.abort
    }

    fn with_ctx<R>(&mut self, i: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.s.cx.cur;
        self.s.cx.cur = self.units[i].ctx;
        let r = f(self);
        self.s.cx.cur = saved;
        r
    }

    pub fn run(&mut self, files: &[ScriptSource]) -> ScriptResult {
        for f in files {
            let ctx = self.s.cx.new_context(&f.path, None);
            self.units.push(Unit { path: f.path.clone(), ctx, program: None, nodes: (0, 0), final_mark: 0, fa: None, ce: None });
        }
        for (i, f) in files.iter().enumerate() {
            self.parse(i, &f.text);
        }
        self.fa_part1();
        self.resolve_inheritance();
        self.sort_inheritance();
        self.fa_part2();
        self.resolve_type();
        self.import_pairs(Which::Type);
        self.resolve_expression();
        self.import_pairs(Which::Expr);
        self.md();
        self.ce();
        let (abc, script_names) = match self.cg() {
            Some((a, n)) => (Some(a), n),
            None => (None, Vec::new()),
        };
        ScriptResult {
            diags: std::mem::take(&mut self.s.cx.diags),
            aborted: self.s.cx.abort,
            abc,
            script_names,
            unresolved: std::mem::take(&mut self.unresolved),
        }
    }

    fn parse(&mut self, i: usize, text: &[u8]) {
        let ctx = self.units[i].ctx;
        let path = self.units[i].path.clone();
        self.s.cx.emitter = self.emitter;
        self.s.cx.cur = ctx;
        let first_node = self.s.ast.nodes.len();
        let popts = as3c_syntax::ParseOptions {
            as3_dialect: self.s.cx.dialect == 10,
            vectors: self.s.cx.es4_vectors,
            save_comments: false,
            config_code: self.opts.config_code.clone(),
            prior_errors: self.s.cx.err_count as usize,
            include_resolver: Some(self.includes),
            ..Default::default()
        };
        let first_include = self.s.ast.includes.len();
        let ast = std::mem::take(&mut self.s.ast);
        let parsed = as3c_syntax::parse_into(ast, text, &path, &popts, &mut self.s.shared);
        self.s.ast = parsed.ast;
        for e in &parsed.errors {
            self.s.cx.diags.push(Diag {
                origin: e.origin.clone(),
                line: e.line as i32,
                col: e.column as i32,
                code: e.code,
                message: e.message.clone(),
                warning: false,
                owner: None,
            });
            self.s.cx.err_count += 1;
        }
        self.s.cx.ctxs[ctx].input = Some(InputBuffer::new(parsed.text.clone()));
        self.units[i].final_mark = parsed.final_mark;
        let program = parsed.program;
        if let Some(program) = program {
            self.s.nodes.d(program).cx = Some(ctx);
            assign_include_contexts_from(&mut self.s, first_include);
        }
        self.units[i].program = program;
        self.units[i].nodes = (first_node, self.s.ast.nodes.len());
        self.s.shared.compound_names.clear();
        if let Some(program) = program {
            let mut ce = ConfigurationEvaluator::new();
            ce.eval(&mut self.s, program);
        } else {
            self.s.cx.abort = true;
        }
    }

    fn fa_part1(&mut self) {
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            if !self.ok() || self.s.nodes.program(program).state != 0 {
                continue;
            }
            self.with_ctx(i, |c| {
                let gb = c.s.cx.new_builder(crate::sema::builder::BuilderKind::Global { is_in_package: false }, None);
                let global = c.s.cx.new_obj_built(gb, None);
                c.s.cx.push_scope(global);
                let mut fa = FlowAnalyzer::new();
                fa.unit_mark = c.units[i].final_mark;
                let (first, last) = c.units[i].nodes;
                link_function_definitions_in(&mut c.s, &mut fa, first, last);
                fa.eval(&mut c.s, program);
                c.s.cx.pop_scope();
                c.units[i].fa = Some(fa);
            });
        }
    }

    fn take_refs(&mut self, i: usize, which: fn(&mut crate::sema::nodes::ProgramData) -> &mut Vec<RefId>) -> Vec<RefId> {
        match self.units[i].program {
            Some(p) => std::mem::take(which(self.s.nodes.program(p))),
            None => Vec::new(),
        }
    }

    fn not_resolved(&mut self, i: usize, r: RefId) {
        let pos = self.s.cx.refs[r.0 as usize].src_position;
        let mn = self.s.cx.ref_to_multiname(r);
        let ctx = self.units[i].ctx;
        let line = self.s.cx.ctxs[ctx].input.as_mut().map(|b| b.line(pos) as i32).unwrap_or(-1);
        self.unresolved.push((self.units[i].path.clone(), line, mn));
    }

    /// The first of the reference's namespaces that names a unit. `classes` is findClass,
    /// otherwise findDefinition; `rt` is resolveExpression (resolved forward namespaces count
    /// as found).
    fn resolve_ref(&mut self, r: RefId, classes: bool, rt: bool) -> Option<Option<usize>> {
        let (name, nss) = {
            let rv = &self.s.cx.refs[r.0 as usize];
            (rv.name, rv.namespaces)
        };
        let nss: Vec<ObjId> = self.s.cx.nsl(nss).to_vec();
        for ns in nss {
            if rt && matches!(&self.s.cx.o(ns).kind, ObjKind::Namespace(d) if d.unresolved.as_ref().is_some_and(|u| u.resolved)) {
                return Some(None);
            }
            let w = if classes { self.find_class(ns, name) } else { self.find_definition(ns, name) };
            if let Some(w) = w {
                return Some(Some(w));
            }
        }
        None
    }

    fn find_definition(&mut self, ns: ObjId, name: Sym) -> Option<usize> {
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            let Some(frame) = self.s.nodes.program(program).frame else { continue };
            for kind in [GET_NAMES, SET_NAMES, VAR_NAMES, METHOD_NAMES] {
                if self.s.cx.names_contains(frame, name, ns, kind) {
                    return Some(i);
                }
            }
        }
        None
    }

    fn find_class(&mut self, ns: ObjId, name: Sym) -> Option<usize> {
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            let clsdefs = self.s.nodes.program(program).clsdefs.clone();
            for c in clsdefs {
                let cframe = self.s.nodes.class(c).cframe;
                let cn = cframe.and_then(|f| self.s.cx.o(f).builder).and_then(|b| self.s.cx.b(b).classname.clone());
                if let Some(cn) = cn
                    && cn.ns == Some(ns)
                    && cn.name == name
                    && cn.params.is_none()
                {
                    return Some(i);
                }
            }
        }
        None
    }

    fn resolve_inheritance(&mut self) {
        for i in 0..self.units.len() {
            let refs = self.take_refs(i, |d| &mut d.fa_unresolved);
            for r in refs {
                match self.resolve_ref(r, true, false) {
                    Some(Some(w)) => {
                        if i != w {
                            self.inheritance.add(i, w);
                        }
                    }
                    Some(None) => {}
                    None => self.not_resolved(i, r),
                }
            }
        }
    }

    fn inherit(&mut self, i: usize, w: usize) {
        let (Some(dp), Some(wp)) = (self.units[i].program, self.units[w].program) else { return };
        let (Some(dep_frame), Some(def_frame)) = (self.s.nodes.program(dp).frame, self.s.nodes.program(wp).frame) else { return };
        let Some(bui) = self.s.cx.o(dep_frame).builder else { return };
        // ScriptCompiler calls the four-argument inheritSlots: limitToContext false.
        self.with_ctx(i, |c| c.s.cx.inherit_slots_with(def_frame, dep_frame, bui, false));
    }

    fn sort_inheritance(&mut self) {
        for k in self.inheritance.order() {
            let (_, i, w, processed) = self.inheritance.items[k];
            if !processed {
                self.inherit(i, w);
                self.inheritance.items[k].3 = true;
            }
        }
        // DependencyGraph + Algorithms.topologicalSort (edges equal by ends: null weights).
        let n = self.units.len();
        let mut g = crate::batch::graph::PlugGraph::default();
        let order = self.inheritance.order();
        for v in 0..n {
            g.add_vertex(v);
            for &k in &order {
                let (_, i, w, _) = self.inheritance.items[k];
                if i == v {
                    g.add_dependency(i, w, crate::batch::graph::Weight::Interned(String::new()));
                }
            }
        }
        let tsort = g.topological_sort();
        if tsort.len() < n {
            // ASC prints "<path> in circular reference" and goes on with the files unsorted.
            return;
        }
        let mut old: Vec<Option<Unit>> = std::mem::take(&mut self.units).into_iter().map(Some).collect();
        self.units = tsort.iter().map(|&k| old[k].take().expect("unit")).collect();
        self.types.remap(&tsort);
        self.inheritance.remap(&tsort);
    }

    fn fa_part2(&mut self) {
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            if !self.ok() || self.s.nodes.program(program).state != 1 || self.units[i].fa.is_none() {
                continue;
            }
            let frame = self.s.nodes.program(program).frame.expect("frame");
            self.with_ctx(i, |c| {
                let mut fa = c.units[i].fa.take().unwrap();
                c.s.cx.push_scope(frame);
                fa.eval(&mut c.s, program);
                c.s.cx.pop_scope();
                c.units[i].fa = Some(fa);
            });
        }
    }

    fn resolve_set(&mut self, which: fn(&mut crate::sema::nodes::ProgramData) -> &mut Vec<RefId>, classes: bool) {
        for i in 0..self.units.len() {
            let refs = self.take_refs(i, which);
            for r in refs {
                if self.s.cx.refs[r.0 as usize].is_attribute_identifier() {
                    continue;
                }
                match self.resolve_ref(r, classes, false) {
                    Some(Some(w)) => {
                        if i != w {
                            self.types.add(i, w);
                        }
                    }
                    Some(None) => {}
                    None => self.not_resolved(i, r),
                }
            }
        }
    }

    fn resolve_type(&mut self) {
        self.resolve_set(|d| &mut d.ce_unresolved, true);
        self.resolve_set(|d| &mut d.body_unresolved, true);
        self.resolve_set(|d| &mut d.ns_unresolved, false);
    }

    fn resolve_expression(&mut self) {
        for i in 0..self.units.len() {
            let refs = self.take_refs(i, |d| &mut d.rt_unresolved);
            for r in refs {
                if self.s.cx.refs[r.0 as usize].is_attribute_identifier() {
                    continue;
                }
                if let Some(Some(w)) = self.resolve_ref(r, false, true) {
                    // ASC adds the pair even for the file itself.
                    self.expr.add(i, w);
                }
            }
        }
    }

    /// importType / importExpr: inherit each new pair's definitions unless an inheritance pair
    /// already did.
    fn import_pairs(&mut self, which: Which) {
        let set = match which {
            Which::Type => &self.types,
            Which::Expr => &self.expr,
        };
        let order = set.order();
        for k in order {
            let (_, i, w, processed) = match which {
                Which::Type => self.types.items[k],
                Which::Expr => self.expr.items[k],
            };
            if processed {
                continue;
            }
            if !self.inheritance.contains(i, w) {
                self.inherit(i, w);
            }
            match which {
                Which::Type => self.types.items[k].3 = true,
                Which::Expr => self.expr.items[k].3 = true,
            }
        }
    }

    fn md(&mut self) {
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            if !self.ok() || !self.units[i].path.ends_with(".as") {
                continue;
            }
            let frame = self.s.nodes.program(program).frame.expect("frame");
            self.with_ctx(i, |c| {
                c.s.cx.push_scope(frame);
                let mut mde = crate::sema::metadata::MetaDataEvaluator::new(false, false);
                mde.eval(&mut c.s, program);
                c.s.cx.pop_scope();
            });
        }
    }

    fn ce(&mut self) {
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            if !self.ok() {
                continue;
            }
            let Some(mut fa) = self.units[i].fa.take() else { continue };
            let frame = self.s.nodes.program(program).frame.expect("frame");
            self.with_ctx(i, |c| {
                c.s.cx.push_scope(frame);
                let mut ce = ConstantEvaluator::new(&mut c.s, &mut fa);
                ce.preprocess_program(&mut c.s, program);
                let saved = ce.suspend();
                c.s.cx.pop_scope();
                c.units[i].ce = Some(saved);
            });
            self.units[i].fa = Some(fa);
        }
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            if !self.ok() {
                continue;
            }
            let Some(saved) = self.units[i].ce.take() else { continue };
            let mut fa = self.units[i].fa.take().expect("fa");
            let frame = self.s.nodes.program(program).frame.expect("frame");
            let saved = self.with_ctx(i, |c| {
                c.s.cx.push_scope(frame);
                let mut ce = ConstantEvaluator::resume(&mut fa, saved);
                ce.eval(&mut c.s, program);
                c.s.cx.pop_scope();
                ce.suspend()
            });
            self.units[i].ce = Some(saved);
            self.units[i].fa = Some(fa);
        }
    }

    fn cg(&mut self) -> Option<(Vec<u8>, Vec<String>)> {
        let mut abe: Option<crate::codegen::abe::Abe> = None;
        let debug = self.opts.debug;
        for i in 0..self.units.len() {
            let Some(program) = self.units[i].program else { continue };
            if !self.ok() || !self.units[i].path.ends_with(".as") {
                continue;
            }
            let (Some(mut fa), Some(saved)) = (self.units[i].fa.take(), self.units[i].ce.take()) else { continue };
            let frame = self.s.nodes.program(program).frame.expect("frame");
            self.s.cx.emitter = self.emitter;
            let carried = abe.take();
            let out = self.with_ctx(i, |c| {
                c.s.cx.push_scope(frame);
                let mut cg = crate::codegen::cg::CodeGenerator::new(&c.s, &mut fa, &saved.cnd, debug);
                if let Some(a) = carried {
                    cg.abe = a;
                }
                cg.emit_script_names = true;
                cg.program(&mut c.s, program);
                if cg.abe.failed {
                    c.s.cx.abort = true;
                }
                c.s.cx.pop_scope();
                cg.abe
            });
            abe = Some(out);
            self.units[i].fa = Some(fa);
            self.units[i].ce = Some(saved);
        }
        if !self.ok() {
            return None;
        }
        let mut abe = abe?;
        if self.opts.builtin {
            abe.reorder_main_script();
        }
        let names = abe.script_names().iter().map(|&n| self.s.cx.str(n)).collect();
        Some((abe.emit(), names))
    }
}

#[derive(Clone, Copy)]
enum Which {
    Type,
    Expr,
}
