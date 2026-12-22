//! Semantic analysis, ported from ASC (`macromedia.asc.semantics`). See PLAN.md §5c.

// ASC's names are kept for constants and methods where that helps reading the two side by side.
#![allow(non_upper_case_globals, clippy::too_many_arguments, clippy::collapsible_if, clippy::if_same_then_else)]

pub mod abcparse;
pub mod builder;
pub mod compile;
pub mod config;
pub mod constant;
pub mod cx;
pub mod dump;
pub mod flow;
pub mod flowgraph;
pub mod inherit;
pub mod intern;
pub mod lint;
pub mod metadata;
pub mod nodes;
pub mod numbers;
pub mod refval;
pub mod runtime;
pub mod walkers;
pub mod world;

use as3c_syntax::SharedState;
use as3c_syntax::ast::Ast;

/// Everything one compile's semantic passes share: the object model and contexts (`cx`), the
/// syntax tree of every unit and import (`ast`, one arena), the data ASC keeps on nodes
/// (`nodes`), and the NodeFactory state shared with the parser.
#[derive(Debug, Default)]
pub struct Sema {
    pub cx: cx::Cx,
    pub ast: Ast,
    pub nodes: nodes::Nodes,
    pub shared: SharedState,
}

impl Sema {
    pub fn nf(&mut self) -> nodes::Nf<'_> {
        nodes::Nf { ast: &mut self.ast, fun_names: &mut self.shared.fun_names }
    }
}

/// Compile options semantics needs (ASC's ContextStatics switches).
#[derive(Clone, Copy, Debug)]
pub struct SemaOptions {
    pub strict: bool,
    /// 10 for AS3 (`-AS3`), 9 for ECMAScript (`-ES`).
    pub dialect: i32,
}

impl Default for SemaOptions {
    fn default() -> SemaOptions {
        SemaOptions { strict: true, dialect: 10 }
    }
}

impl Sema {
    /// `Compiler.doCompile` up to the compile call: statics, the unit's context, and the
    /// global object. Returns the global object.
    pub fn start(&mut self, opts: &SemaOptions, origin: &str) -> world::ObjId {
        self.cx.use_static_semantics = opts.strict;
        self.cx.dialect = opts.dialect;
        // setAbcVersion(TARGET_AVM2)
        self.cx.es4_numerics = false;
        self.cx.es4_nullability = false;
        self.cx.es4_vectors = true;
        self.cx.abc_version = 1;
        let c = self.cx.new_context(origin, None);
        self.cx.cur = c;
        let b = self.cx.new_builder(builder::BuilderKind::Global { is_in_package: false }, None);
        self.cx.new_obj_built(b, None)
    }

    /// AbcParser on one imported ABC file, in its own context (`Compiler.compile`). Returns the
    /// `ProgramNode`, or `None` if ASC's parser would have failed.
    pub fn import_abc(&mut self, abc: &as3c_abc::model::AbcFile, filespec: &str) -> Option<as3c_syntax::NodeId> {
        let _ = filespec;
        // ASC's import contexts never get an origin.
        let ctx = self.cx.new_context("", None);
        let mut p = abcparse::AbcParser::new(self, abc, ctx);
        p.parse_abc(self)
    }
}
