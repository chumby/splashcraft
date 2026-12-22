//! ASC's `Compiler.compile` for one unit with imported ABC: parse, then the semantic passes,
//! each only while no errors have been reported.

use super::config::ConfigurationEvaluator;
use super::constant::ConstantEvaluator;
use super::cx::Diag;
use super::flow::FlowAnalyzer;
use super::lint::LintEvaluator;
use super::{Sema, SemaOptions};
use as3c_syntax::input::InputBuffer;
use as3c_syntax::{IncludeResolver, ParseOptions};

/// How far to run (legacy 5.5's `-Dstop=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stop {
    Config,
    Flow,
    Const,
    All,
}

#[derive(Debug)]
pub struct UnitResult {
    pub diags: Vec<Diag>,
    /// ASC would have thrown (legacy 5.5 prints `X`).
    pub aborted: bool,
    /// The ABC file, after a full compile without errors.
    pub abc: Option<Vec<u8>>,
}

pub struct UnitInput<'a> {
    pub path: &'a str,
    pub source: &'a [u8],
    /// (filespec, decoded ABC or None if it does not decode)
    pub imports: &'a [(String, Option<as3c_abc::model::AbcFile>)],
    pub config_code: Option<String>,
    pub include_resolver: Option<&'a dyn IncludeResolver>,
    pub stop: Stop,
    /// Warnings mode (ASC `-warnings`): run LintEvaluator.
    pub warnings: bool,
    /// Warning codes turned off (ASC's `EnabledWarnings.xml`).
    pub disabled_warnings: &'a [i32],
    /// Emit debug information (ASC `-d`: debugfile, debugline, debug opcodes, parameter names).
    pub debug: bool,
    /// Drop calls to `trace` (`ContextStatics.omitTrace`, legacy 5.5's "Omit trace statements").
    pub omit_trace: bool,
}

impl std::fmt::Debug for UnitInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnitInput").field("path", &self.path).finish()
    }
}

pub fn compile_unit(input: &UnitInput, opts: &SemaOptions) -> UnitResult {
    let mut s = Sema::default();
    let mut abc = None;
    let global = s.start(opts, input.path);
    let main_ctx = s.cx.cur;
    // Imports, each in its own context.
    let mut imports = Vec::new();
    for (spec, abc) in input.imports {
        let p = match abc {
            Some(a) => s.import_abc(a, spec),
            None => None,
        };
        if p.is_none() {
            s.cx.error(-1, as3c_syntax::errors::kError_InvalidAbcFile, &[spec]);
        }
        // nodeFactory.Import(cx2, literalString(filespec, 0), program)
        if let Some(prog) = p {
            let lit = s.ast.add(as3c_syntax::Kind::LiteralString { value: as3c_syntax::ast::JStr::from(spec.as_str()), single_quoted: false }, 0);
            let imp = s.ast.add(as3c_syntax::Kind::Import { filespec: lit, program: prog }, 0);
            s.ast.set_pos_nonterminal(imp, Some(lit), -1);
            imports.push(Some(imp));
        }
    }
    // Parse the unit into the same tree.
    let popts = ParseOptions {
        as3_dialect: opts.dialect == 10,
        vectors: s.cx.es4_vectors,
        save_comments: true,
        include_resolver: input.include_resolver,
        config_code: input.config_code.clone(),
        prior_errors: s.cx.err_count as usize,
        omit_trace: input.omit_trace,
        ..Default::default()
    };
    let ast = std::mem::take(&mut s.ast);
    let parsed = as3c_syntax::parse_into(ast, input.source, input.path, &popts, &mut s.shared);
    s.ast = parsed.ast;
    for e in &parsed.errors {
        s.cx.diags.push(Diag {
            origin: e.origin.clone(),
            line: e.line as i32,
            col: e.column as i32,
            code: e.code,
            message: e.message.clone(),
            warning: false,
            owner: None,
        });
        s.cx.err_count += 1;
    }
    s.cx.ctxs[main_ctx].input = Some(InputBuffer::new(parsed.text.clone()));
    let Some(program) = parsed.program else {
        return UnitResult { diags: s.cx.diags, aborted: true, abc: None };
    };
    s.nodes.d(program).cx = Some(main_ctx);
    assign_include_contexts(&mut s);
    s.nodes.program(program).imports = imports.into_iter().flatten().collect();
    s.cx.push_scope(global);
    if s.cx.error_count() == 0 {
        let mut ce = ConfigurationEvaluator::new();
        ce.eval(&mut s, program);
    }
    if input.stop >= Stop::Flow && s.cx.error_count() == 0 && !s.cx.abort {
        let mut fa = FlowAnalyzer::new();
        fa.unit_mark = parsed.final_mark;
        link_function_definitions(&mut s, &mut fa);
        fa.eval(&mut s, program);
        fa.eval(&mut s, program);
        if input.stop >= Stop::Const && s.cx.error_count() == 0 && !s.cx.abort {
            let mut ce = ConstantEvaluator::new(&mut s, &mut fa);
            ce.eval(&mut s, program);
            let cnd = std::mem::take(&mut ce.cnd);
            if input.stop == Stop::All && input.warnings && s.cx.error_count() == 0 && !s.cx.abort {
                let mut lint = LintEvaluator::new(&mut s, &mut fa, &cnd, input.disabled_warnings);
                lint.eval(&mut s, program);
                if !s.cx.abort {
                    lint.log_warnings(&mut s);
                }
            }
            if input.stop == Stop::All && s.cx.error_count() == 0 && !s.cx.abort {
                let mut cg = crate::codegen::cg::CodeGenerator::new(&s, &mut fa, &cnd, input.debug);
                cg.program(&mut s, program);
                if s.cx.error_count() == 0 && !s.cx.abort && !cg.abe.failed {
                    abc = Some(cg.abe.emit());
                }
                if cg.abe.failed {
                    s.cx.abort = true;
                }
            }
        }
    }
    s.cx.pop_scope();
    UnitResult { diags: s.cx.diags, aborted: s.cx.abort, abc }
}

/// `FunctionCommonNode.def`: ASC's FunctionDefinitionNode constructor points its function at
/// itself.
pub(crate) fn link_function_definitions(s: &mut Sema, fa: &mut FlowAnalyzer) {
    link_function_definitions_in(s, fa, 0, s.ast.nodes.len());
}

/// [`link_function_definitions`] for the nodes `first..last` (one plug of a batch).
pub(crate) fn link_function_definitions_in(s: &mut Sema, fa: &mut FlowAnalyzer, first: usize, last: usize) {
    for i in first..last {
        let n = as3c_syntax::NodeId(i as u32);
        if let as3c_syntax::Kind::FunctionDefinition { fexpr, .. } = *s.ast.kind(n) {
            fa.set_function_def(s, fexpr, n);
        }
    }
}

/// Give nodes parsed from included files their include's context (ASC parses each include with
/// a `new Context(statics)` whose input is the included file).
pub(crate) fn assign_include_contexts(s: &mut Sema) {
    assign_include_contexts_from(s, 0);
}

/// [`assign_include_contexts`] for the includes recorded from index `first` on (one plug).
pub(crate) fn assign_include_contexts_from(s: &mut Sema, first: usize) {
    let includes = s.ast.includes[first..].to_vec();
    // Outer includes first, so nested ranges overwrite them.
    for inc in includes.iter().rev() {
        let c = s.cx.new_context(&inc.origin, Some(as3c_syntax::input::InputBuffer::new(inc.text.clone())));
        s.cx.ctxs[c].qualified_origin = inc.qualified_origin.clone();
        s.nodes.d(inc.directive).cx = Some(c);
        for &n in &inc.extra {
            s.nodes.d(n).cx = Some(c);
        }
        for i in inc.first..inc.last {
            let n = as3c_syntax::NodeId(i);
            use as3c_syntax::Kind::*;
            if matches!(
                s.ast.kind(n),
                FunctionCommon(_)
                    | ClassDefinition { .. }
                    | FunctionDefinition { .. }
                    | PackageDefinition { .. }
                    | ImportDirective { .. }
                    | Program { .. }
            ) {
                s.nodes.d(n).cx = Some(c);
            }
        }
    }
}
