//! Port of ASC's `ConstantEvaluator`: computes expression types, checks assignments, calls,
//! property references and overrides (most of the strict-mode errors), folds constants, and
//! inserts coercions. Runs after FlowAnalyzer and reads the data it left on nodes.

use std::collections::HashMap;

use super::Sema;
use super::flow::FlowAnalyzer;
use super::world::*;
use as3c_syntax::ast::*;
use as3c_syntax::errors::*;

mod defs;
mod expr;
mod stmt;

/// ConstantEvaluator's own per-node data.
#[derive(Debug, Default, Clone)]
pub struct ConstNodeData {
    /// `ArgumentListNode.expected_types` / `decl_styles`.
    pub expected_types: Option<Vec<TiId>>,
    pub decl_styles: Option<Vec<u8>>,
    /// `FunctionSignatureNode.type`.
    pub sig_type: Option<TiId>,
    /// `ParameterListNode.types` / `decl_styles` (computed once).
    pub param_types: Vec<TiId>,
    pub param_decl_styles: Vec<u8>,
    /// `ConditionalExpressionNode.thenvalue` / `elsevalue`.
    pub thenvalue: Option<Value>,
    pub elsevalue: Option<Value>,
    /// `BinaryExpressionNode.lhstype` / `rhstype`.
    pub lhstype: Option<TiId>,
    pub rhstype: Option<TiId>,
    pub slot: Option<SlotIdx>,
    /// `LiteralNumberNode.numericValue` / `type`.
    pub numeric_value: Option<super::numbers::NumberConstant>,
    pub number_type: Option<ObjId>,
    /// `CoerceNode` actual and expected types (for coercions this pass inserts).
    pub coerce_actual: Option<TiId>,
    pub coerce_expected: Option<TiId>,
    pub void_result: bool,
    pub value_type: Option<TiId>,
    /// `SuperStatementNode.baseobj` (set by FlowAnalyzer in ASC).
    pub baseobj: Option<ObjId>,
}

#[derive(Debug)]
pub struct ConstantEvaluator<'f> {
    pub fa: &'f mut FlowAnalyzer,
    rch_bits: Option<BitSet>,
    block: Option<super::flowgraph::BlockId>,
    doing_method: bool,
    doing_class: bool,
    in_anonymous_function: bool,
    return_type: TiId,
    in_with: bool,
    this_contexts: Vec<i32>,
    super_context: Vec<i32>,
    type_info_preprocessing_complete: bool,
    pub cnd: HashMap<NodeId, ConstNodeData>,
    in_include: HashMap<NodeId, bool>,
    include_prev: HashMap<NodeId, super::cx::SavedCtx>,
}

/// A ConstantEvaluator's state without its FlowAnalyzer, so the batch compiler can keep it
/// between `PreprocessDefinitionTypeInfo` (ce_part1) and the main pass (ce_part2).
#[derive(Debug)]
pub struct CeSaved {
    rch_bits: Option<BitSet>,
    block: Option<super::flowgraph::BlockId>,
    doing_method: bool,
    doing_class: bool,
    in_anonymous_function: bool,
    return_type: TiId,
    in_with: bool,
    this_contexts: Vec<i32>,
    super_context: Vec<i32>,
    type_info_preprocessing_complete: bool,
    pub cnd: HashMap<NodeId, ConstNodeData>,
    in_include: HashMap<NodeId, bool>,
    include_prev: HashMap<NodeId, super::cx::SavedCtx>,
}

use super::flow::{ERROR_THIS, GLOBAL_THIS, INSTANCE_THIS, SUPER_ERROR, SUPER_STATEMENT};

impl<'f> ConstantEvaluator<'f> {
    pub fn new(s: &mut Sema, fa: &'f mut FlowAnalyzer) -> ConstantEvaluator<'f> {
        let nt = s.cx.no_type();
        let rt = s.cx.default_type_info(nt);
        ConstantEvaluator {
            fa,
            rch_bits: None,
            block: None,
            doing_method: false,
            doing_class: false,
            in_anonymous_function: false,
            return_type: rt,
            in_with: false,
            this_contexts: Vec::new(),
            super_context: Vec::new(),
            type_info_preprocessing_complete: false,
            cnd: HashMap::new(),
            in_include: HashMap::new(),
            include_prev: HashMap::new(),
        }
    }

    /// Detach the state from the FlowAnalyzer.
    pub fn suspend(self) -> CeSaved {
        let ConstantEvaluator {
            fa: _,
            rch_bits,
            block,
            doing_method,
            doing_class,
            in_anonymous_function,
            return_type,
            in_with,
            this_contexts,
            super_context,
            type_info_preprocessing_complete,
            cnd,
            in_include,
            include_prev,
        } = self;
        CeSaved {
            rch_bits,
            block,
            doing_method,
            doing_class,
            in_anonymous_function,
            return_type,
            in_with,
            this_contexts,
            super_context,
            type_info_preprocessing_complete,
            cnd,
            in_include,
            include_prev,
        }
    }

    /// Re-attach saved state to its FlowAnalyzer.
    pub fn resume(fa: &'f mut FlowAnalyzer, saved: CeSaved) -> ConstantEvaluator<'f> {
        let CeSaved {
            rch_bits,
            block,
            doing_method,
            doing_class,
            in_anonymous_function,
            return_type,
            in_with,
            this_contexts,
            super_context,
            type_info_preprocessing_complete,
            cnd,
            in_include,
            include_prev,
        } = saved;
        ConstantEvaluator {
            fa,
            rch_bits,
            block,
            doing_method,
            doing_class,
            in_anonymous_function,
            return_type,
            in_with,
            this_contexts,
            super_context,
            type_info_preprocessing_complete,
            cnd,
            in_include,
            include_prev,
        }
    }

    /// `PreprocessDefinitionTypeInfo(cx, ProgramNode)`: the definition type pass, once, then
    /// the context's unresolved namespaces (the batch compiler runs this before the main pass).
    pub fn preprocess_program(&mut self, s: &mut Sema, n: NodeId) {
        if !self.type_info_preprocessing_complete {
            let statements = match *s.ast.kind(n) {
                as3c_syntax::Kind::Program { statements, .. } | as3c_syntax::Kind::BinaryProgram { statements } => statements,
                _ => return,
            };
            let items = s.ast.list_items(statements).to_vec();
            self.preprocess_list(s, &items, false);
            let ast = &s.ast;
            let pos_of = |x: NodeId| ast.pos(x) as i32;
            s.cx.process_unresolved_namespaces(&pos_of);
        }
        self.type_info_preprocessing_complete = true;
    }

    pub fn cd(&mut self, n: NodeId) -> &mut ConstNodeData {
        self.cnd.entry(n).or_default()
    }

    fn pos(&self, s: &Sema, n: NodeId) -> i32 {
        s.ast.pos(n) as i32
    }

    fn error(&self, s: &mut Sema, pos: i32, code: u32, args: &[&str]) {
        s.cx.error(pos, code, args);
    }

    fn nt_proto(&self, s: &mut Sema) -> Option<Value> {
        let nt = s.cx.no_type();
        s.cx.td(nt).prototype.map(Value::Obj)
    }

    fn nt_ti(&self, s: &mut Sema) -> TiId {
        let nt = s.cx.no_type();
        s.cx.default_type_info(nt)
    }

    fn proto_of_type(&self, s: &mut Sema, t: ObjId) -> Option<Value> {
        s.cx.td(t).prototype.map(Value::Obj)
    }

    fn ti_proto(&self, s: &mut Sema, ti: TiId) -> Option<Value> {
        s.cx.ti_prototype(ti).map(Value::Obj)
    }

    /// `Value.getType(cx)`.
    fn value_type(&self, s: &mut Sema, v: Value) -> TiId {
        match v {
            Value::Obj(o) => s.cx.obj_type(o),
            Value::Ref(r) => s.cx.ref_type(r),
        }
    }

    /// `Value.getValue(cx)`.
    fn value_of(&self, s: &mut Sema, v: Option<Value>) -> Option<Value> {
        match v {
            Some(Value::Ref(r)) => s.cx.ref_value(r),
            other => other,
        }
    }

    fn has_value(&self, s: &Sema, v: Option<Value>) -> bool {
        matches!(v, Some(Value::Obj(o)) if s.cx.obj_has_value(o))
    }

    /// `checkFeature`: track the reaching definitions of the current block.
    fn check_feature(&mut self, s: &Sema, n: NodeId) {
        if let Some(b) = self.fa.fnd.get(&n).and_then(|d| d.block)
            && Some(b) != self.block
            && !matches!(s.ast.kind(n), Kind::EmptyStatement)
        {
            self.rch_bits = self.fa.g.block(b).in_bits.clone();
            self.block = Some(b);
        }
    }

    // ---------------------------------------------------------------- Context.coerce

    /// `Context.coerce(expr, actual, expected, isExplicit, force)`.
    pub fn coerce(
        &mut self,
        s: &mut Sema,
        expr: NodeId,
        actual: &mut Option<TiId>,
        expected: Option<TiId>,
        is_explicit: bool,
        force: bool,
    ) -> NodeId {
        match s.ast.kind(expr).clone() {
            Kind::List { items } if !items.is_empty() => {
                let last = *items.last().unwrap();
                let nl = self.coerce(s, last, actual, expected, is_explicit, force);
                let v = s.ast.list_items_mut(expr).unwrap();
                v.pop();
                v.push(nl);
                return expr;
            }
            Kind::Conditional { then, els, .. } => {
                let tv = self.cnd.get(&expr).and_then(|d| d.thenvalue);
                *actual = tv.map(|v| self.value_type(s, v));
                let nt = self.coerce(s, then, actual, expected, is_explicit, true);
                let ev = self.cnd.get(&expr).and_then(|d| d.elsevalue);
                *actual = ev.map(|v| self.value_type(s, v));
                let ne = self.coerce(s, els, actual, expected, is_explicit, true);
                if let Kind::Conditional { then, els, .. } = s.ast.kind_mut(expr) {
                    *then = nt;
                    *els = ne;
                }
                return expr;
            }
            Kind::Binary { op: as3c_syntax::token::T::LogicalAnd | as3c_syntax::token::T::LogicalOr, lhs, rhs } => {
                let vt = s.cx.void_type();
                let (lt, rt) = {
                    let d = self.cnd.get(&expr);
                    (d.and_then(|d| d.lhstype), d.and_then(|d| d.rhstype))
                };
                let expected_not_void = expected.map(|e| s.cx.ti(e).ty != Some(vt)).unwrap_or(false);
                if expected_not_void || lt != rt {
                    let expected2 = match expected {
                        Some(e) if s.cx.ti(e).ty == Some(vt) => Some(self.nt_ti(s)),
                        other => other,
                    };
                    *actual = lt;
                    let nl = self.coerce(s, lhs, actual, expected2, is_explicit, true);
                    self.cd(expr).lhstype = *actual;
                    *actual = rt;
                    let nr = self.coerce(s, rhs, actual, expected2, is_explicit, true);
                    self.cd(expr).rhstype = *actual;
                    if let Kind::Binary { lhs, rhs, .. } = s.ast.kind_mut(expr) {
                        *lhs = nl;
                        *rhs = nr;
                    }
                    return expr;
                }
            }
            _ => {}
        }
        let Some(expected) = expected else {
            if force {
                let nt = self.nt_ti(s);
                *actual = Some(nt);
                return self.make_coerce(s, expr, None, nt, is_explicit);
            }
            return expr;
        };
        let vt = s.cx.void_type();
        if s.cx.ti(expected).ty == Some(vt) {
            *actual = Some(expected);
            self.void_result(s, expr);
            return expr;
        }
        let Some(act) = *actual else {
            *actual = Some(expected);
            return self.make_coerce(s, expr, None, expected, is_explicit);
        };
        if expected == act || s.cx.ti_includes(expected, act) {
            return if force { self.make_coerce(s, expr, None, expected, is_explicit) } else { expr };
        }
        if s.cx.use_static_semantics {
            let null_t = s.cx.null_type();
            let bool_t = s.cx.boolean_type();
            let atv = s.cx.tv(act);
            let etv = s.cx.tv(expected);
            if atv != null_t && etv != bool_t {
                let nullable = s.cx.type_info(atv, true);
                let vo = s.cx.vector_obj_type();
                let nt = s.cx.no_type();
                let str_t = s.cx.string_type();
                let xml = s.cx.xml_type();
                let xml_list = s.cx.xml_list_type();
                if s.cx.ti_includes(nullable, expected) {
                    if atv == vo && s.cx.td(etv).baseclass == Some(vo) {
                    } else if !is_explicit && atv != nt {
                        let (an, en) = (s.cx.ti_name_string(act), s.cx.ti_name_string(expected));
                        let p = self.pos(s, expr);
                        self.error(s, p, kError_ImplicitCoercionToSubtype, &[&an, &en]);
                    }
                } else if etv == str_t && (atv == xml || atv == xml_list) {
                } else if !(s.cx.ti_is_numeric(expected) && s.cx.ti_is_numeric(act)) {
                    let (an, en) = (s.cx.ti_name_string(act), s.cx.ti_name_string(expected));
                    let p = self.pos(s, expr);
                    self.error(s, p, kError_ImplicitCoercisionOfUnrelatedType, &[&an, &en]);
                }
            }
        }
        if force || is_explicit { self.make_coerce(s, expr, *actual, expected, is_explicit) } else { expr }
    }

    fn coerce_t(&mut self, s: &mut Sema, expr: NodeId, actual: &mut Option<TiId>, expected: Option<ObjId>) -> NodeId {
        let e = expected.map(|t| s.cx.default_type_info(t));
        self.coerce(s, expr, actual, e, false, false)
    }

    fn coerce_t_explicit(&mut self, s: &mut Sema, expr: NodeId, actual: &mut Option<TiId>, expected: ObjId) -> NodeId {
        let e = s.cx.default_type_info(expected);
        self.coerce(s, expr, actual, Some(e), true, false)
    }

    /// `nodeFactory.coerce(expr, actual, expected, isExplicit)`.
    fn make_coerce(&mut self, s: &mut Sema, expr: NodeId, actual: Option<TiId>, expected: TiId, explicit: bool) -> NodeId {
        let id = s.ast.add(Kind::Coerce { expr, expected: SynthType::Any, explicit }, 0);
        s.ast.set_pos_nonterminal(id, Some(expr), -1);
        let d = self.cd(id);
        d.coerce_actual = actual;
        d.coerce_expected = Some(expected);
        id
    }

    /// `Node.voidResult()`.
    fn void_result(&mut self, s: &mut Sema, n: NodeId) {
        crate::sema::nodes::void_result(&s.ast, &mut s.nodes, n);
    }

    // ---------------------------------------------------------------- dispatch

    pub fn eval(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        if s.cx.abort {
            return None;
        }
        self.check_feature(s, n);
        match s.ast.kind(n).clone() {
            Kind::Identifier { .. } => {
                if let Some(r) = s.nodes.r(n) {
                    let rb = self.rch_bits.clone();
                    s.cx.ref_calc_use_definitions(r, &rb);
                }
                s.nodes.r(n).map(Value::Ref)
            }
            Kind::QualifiedIdentifier { qualifier, .. } => {
                if let Some(q) = qualifier {
                    self.eval(s, q);
                }
                None
            }
            Kind::QualifiedExpression { qualifier, expr, .. } => {
                if let Some(q) = qualifier {
                    self.eval(s, q);
                }
                self.eval(s, expr);
                None
            }
            Kind::Selector(sel) => self.selector(s, n, sel),
            Kind::MemberExpression { .. } => self.member_expression(s, n),
            Kind::This => self.this_expression(s),
            Kind::LiteralBoolean(b) => Some(Value::Obj(if b { s.cx.boolean_true() } else { s.cx.boolean_false() })),
            Kind::LiteralNumber(v) => self.literal_number(s, n, &v),
            Kind::LiteralString { value, .. } => {
                let st = s.cx.string_type();
                let ti = s.cx.type_info(st, false);
                let sym = s.cx.strs.intern16(value.units());
                Some(Value::Obj(s.cx.new_obj_value_ti(sym, ti)))
            }
            Kind::LiteralNull => {
                let t = s.cx.null_type();
                self.proto_of_type(s, t)
            }
            Kind::LiteralRegExp(_) => {
                let t = s.cx.regexp_type();
                self.proto_of_type(s, t)
            }
            Kind::LiteralObject { fields } => {
                if let Some(f) = fields {
                    self.eval(s, f);
                }
                let t = s.cx.object_type();
                self.proto_of_type(s, t)
            }
            Kind::LiteralField { name, value } => self.literal_field(s, n, name, value),
            Kind::LiteralArray { elements } => {
                if let Some(e) = elements {
                    self.eval(s, e);
                }
                let t = s.cx.array_type();
                self.proto_of_type(s, t)
            }
            Kind::LiteralVector { vector_type, elements } => self.literal_vector(s, vector_type, elements),
            Kind::LiteralXml { list, is_xmllist } => {
                self.eval(s, list);
                let t = if is_xmllist { s.cx.xml_list_type() } else { s.cx.xml_type() };
                self.proto_of_type(s, t)
            }
            Kind::Unary { op, expr } => self.unary(s, n, op, expr),
            Kind::Binary { .. } => self.binary(s, n),
            Kind::Conditional { .. } => self.conditional(s, n),
            Kind::ArgumentList { .. } => self.argument_list(s, n),
            Kind::List { items } => {
                let mut val = None;
                let size = items.len();
                for (i, &item) in items.iter().enumerate() {
                    val = self.eval(s, item);
                    if i + 1 != size {
                        self.void_result(s, item);
                    }
                }
                val
            }
            Kind::StatementList { .. } => self.statement_list(s, n),
            // `EmptyStatementNode.evaluate` returns null without calling the evaluator.
            Kind::EmptyStatement => None,
            Kind::ExpressionStatement { .. } => self.expression_statement(s, n),
            Kind::Labeled { statement, .. } => {
                self.eval(s, statement);
                self.nt_proto(s)
            }
            Kind::If { .. } => self.if_statement(s, n),
            Kind::Switch { .. } => self.switch_statement(s, n),
            Kind::CaseLabel { label } => {
                if let Some(l) = label {
                    self.eval(s, l);
                }
                self.nt_proto(s)
            }
            Kind::Do { .. } => self.do_statement(s, n),
            Kind::While { .. } => self.while_statement(s, n),
            Kind::For { .. } => self.for_statement(s, n),
            Kind::With { .. } => self.with_statement(s, n),
            Kind::Continue { .. } | Kind::Break { .. } => self.nt_proto(s),
            Kind::Return { expr, .. } => self.return_statement(s, n, expr),
            Kind::Throw { expr } => {
                if let Some(e) = expr {
                    self.eval(s, e);
                }
                self.nt_proto(s)
            }
            Kind::Try { tryblock, catchlist, finallyblock } => {
                self.eval(s, tryblock);
                if let Some(c) = catchlist {
                    self.eval(s, c);
                }
                if let Some(f) = finallyblock {
                    self.eval(s, f);
                }
                self.nt_proto(s)
            }
            Kind::CatchClause { parameter, statements } => {
                let act = self.fa.fnd.get(&n).and_then(|d| d.activation);
                if let Some(a) = act {
                    s.cx.push_scope(a);
                }
                if let Some(p) = parameter {
                    self.eval(s, p);
                }
                if let Some(st) = statements {
                    self.eval(s, st);
                }
                if act.is_some() {
                    s.cx.pop_scope();
                }
                self.nt_proto(s)
            }
            Kind::FinallyClause { statements, default_catch } => {
                self.eval(s, default_catch);
                self.eval(s, statements);
                self.nt_proto(s)
            }
            Kind::Super { expr } => self.super_expression(s, expr),
            Kind::SuperStatement { call } => self.super_statement(s, n, call),
            Kind::DefaultXmlNamespace { expr } => {
                let v = self.eval(s, expr);
                s.nodes.d(n).r = v.and_then(Value::as_ref);
                None
            }
            Kind::Error { code, arg } => {
                let p = self.pos(s, n);
                self.error(s, p, code, &[&arg]);
                self.nt_proto(s)
            }
            Kind::AttributeList { items } => {
                for i in items {
                    if !matches!(s.ast.kind(i), Kind::Null) {
                        self.eval(s, i);
                    }
                }
                Some(Value::Obj(s.cx.st.undefined_value))
            }
            Kind::VariableDefinition { list, .. } => {
                let saved = s.cx.cur;
                if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
                    s.cx.cur = c;
                }
                let v = self.eval(s, list);
                s.cx.cur = saved;
                v
            }
            Kind::VariableBinding { .. } => self.variable_binding(s, n),
            Kind::TypedIdentifier { .. } => {
                let p = self.pos(s, n);
                s.cx.localized(p.max(0), "TypedIdentifierNode not yet implemented".into(), kError_InternalError, false);
                None
            }
            Kind::TypeExpression { expr, .. } => self.eval(s, expr),
            Kind::FunctionDefinition { binary: true, .. } => None,
            Kind::FunctionDefinition { .. } => self.function_definition(s, n),
            Kind::FunctionCommon(_) => self.function_common(s, n),
            Kind::FunctionSignature { .. } => self.function_signature(s, n),
            Kind::Parameter { .. } => self.parameter(s, n),
            Kind::ParameterList { items } => {
                for p in items {
                    self.eval(s, p);
                }
                None
            }
            Kind::ClassDefinition { binary: true, .. } => None,
            Kind::ClassDefinition { .. } => self.class_definition(s, n),
            Kind::NamespaceDefinition { is_config: true, .. } => None,
            Kind::NamespaceDefinition { .. } => {
                let gb = self.fa.fnd.get(&n).and_then(|d| d.gen_bits.clone());
                let kb = self.kill_bits_of_ns(s, n, &gb);
                self.rch_bits = BitSet::reset_set(self.rch_bits.take(), &kb, &gb);
                if let Some(r) = s.nodes.r(n) {
                    let rb = self.rch_bits.clone();
                    s.cx.ref_calc_use_definitions(r, &rb);
                }
                None
            }
            Kind::PackageDefinition { .. } => None,
            Kind::PackageName { .. } | Kind::PackageIdentifiers { .. } => {
                let p = self.pos(s, n);
                let m = if matches!(s.ast.kind(n), Kind::PackageName { .. }) {
                    "PackageNameNode not yet implemented"
                } else {
                    "PackageIdentifiersNode not yet implemented"
                };
                s.cx.localized(p.max(0), m.into(), kError_InternalError, false);
                None
            }
            Kind::ImportDirective { .. } => self.import_directive(s, n),
            Kind::IncludeDirective { .. } => self.include_directive(s, n),
            Kind::UseDirective { .. } | Kind::MetaData { .. } | Kind::DocComment { .. } | Kind::Import { .. } | Kind::EmptyElement | Kind::Null => {
                None
            }
            Kind::Pragma { list } => {
                if let Some(l) = list {
                    self.eval(s, l);
                }
                None
            }
            Kind::UsePragma { .. } => None,
            Kind::RestExpression { .. } => {
                let p = self.pos(s, n);
                s.cx.localized(p.max(0), "RestExpressionNode not yet implemented".into(), kError_InternalError, false);
                None
            }
            Kind::Program { .. } => self.program(s, n),
            Kind::BinaryProgram { statements } => {
                let frame = s.nodes.program(n).frame;
                if let Some(f) = frame {
                    s.cx.push_scope(f);
                }
                self.eval(s, statements);
                if frame.is_some() {
                    s.cx.pop_scope();
                }
                None
            }
            Kind::LoadRegister { ty, .. } => {
                let t = self.synth_type(s, ty);
                self.proto_of_type(s, t)
            }
            Kind::StoreRegister { expr, ty, .. } => {
                let v = self.eval(s, expr);
                let mut actual = v.map(|v| self.value_type(s, v));
                let t = self.synth_type(s, ty);
                let ne = self.coerce_t(s, expr, &mut actual, Some(t));
                if let Kind::StoreRegister { expr, .. } = s.ast.kind_mut(n) {
                    *expr = ne;
                }
                self.proto_of_type(s, t)
            }
            Kind::Register => {
                let t = s.cx.void_type();
                self.proto_of_type(s, t)
            }
            Kind::HasNext { .. } => {
                let t = s.cx.boolean_type();
                self.proto_of_type(s, t)
            }
            Kind::Coerce { expr, expected, .. } => {
                self.eval(s, expr);
                match self.cnd.get(&n).and_then(|d| d.coerce_expected) {
                    Some(e) => self.ti_proto(s, e),
                    None => {
                        let t = self.synth_type(s, expected);
                        self.proto_of_type(s, t)
                    }
                }
            }
            Kind::FunctionName { .. } => None,
        }
    }

    fn synth_type(&self, s: &mut Sema, t: SynthType) -> ObjId {
        match t {
            SynthType::Any => s.cx.no_type(),
            SynthType::Int => s.cx.int_type(),
        }
    }

    /// `NamespaceDefinitionNode.getKillBits()` (the generic definition kill bits).
    fn kill_bits_of_ns(&self, s: &mut Sema, n: NodeId, gen_bits: &Option<BitSet>) -> Option<BitSet> {
        match s.nodes.r(n).and_then(|r| s.cx.r(r).slot) {
            Some(sl) => {
                let db = s.cx.s(sl).def_bits.clone();
                if db.is_some() { BitSet::xor(&db, gen_bits) } else { gen_bits.clone() }
            }
            None => None,
        }
    }

    fn include_directive(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let inside = self.in_include.get(&n).copied().unwrap_or(false);
        if !inside {
            self.in_include.insert(n, true);
            let saved = s.cx.save_context();
            self.include_prev.insert(n, saved);
            if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
                s.cx.switch_to_context(c);
            }
        } else {
            self.in_include.insert(n, false);
            if let Some(p) = self.include_prev.remove(&n) {
                s.cx.switch_to_saved(p);
            }
        }
        None
    }
}
