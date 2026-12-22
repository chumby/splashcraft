//! Port of ASC's `CodeGenerator`: walks the checked program and drives the ActionBlockEmitter.
//! Runs after ConstantEvaluator (and LintEvaluator) when there are no errors, and reads the
//! data the semantic passes left on nodes, references and slots.

use std::collections::HashMap;

use super::abe::Abe;
use super::rtconst::*;
use crate::sema::Sema;
use crate::sema::constant::ConstNodeData;
use crate::sema::flow::FlowAnalyzer;
use crate::sema::intern::Sym;
use crate::sema::world::*;
use as3c_syntax::ast::*;
use as3c_syntax::token::T;

mod class;
mod expr;
mod stmt;

/// `StackFrame`.
#[derive(Debug, Clone)]
struct Frame {
    catch_index: i32,
    first_inner_scope: i32,
    register_scope_index: i32,
    with_this: bool,
    activation_is_exposed: bool,
    max_temps: i32,
    max_params: i32,
    max_locals: i32,
    function_name: Sym,
    needs_arguments: i32,
}

impl Default for Frame {
    fn default() -> Frame {
        Frame {
            catch_index: 0,
            first_inner_scope: -1,
            register_scope_index: -1,
            with_this: false,
            activation_is_exposed: false,
            max_temps: 0,
            max_params: 0,
            max_locals: 0,
            function_name: Sym::EMPTY,
            needs_arguments: 0,
        }
    }
}

/// `ExceptionState`.
#[derive(Debug, Clone, Copy, Default)]
struct ExceptionState {
    finally_present: bool,
    any_finally_present: bool,
    inside_finally: bool,
    ignore_throws: bool,
}

pub struct CodeGenerator<'f> {
    pub abe: Abe,
    /// `emitScriptNames` (ScriptCompiler): each program is its own script, named after its
    /// file; otherwise every program goes to script `""`.
    pub emit_script_names: bool,
    pub fa: &'f mut FlowAnalyzer,
    cnd: &'f HashMap<NodeId, ConstNodeData>,
    frame: Frame,
    frames: Vec<Frame>,
    exception_state: Option<ExceptionState>,
    current_class: Option<NodeId>,
    used_namespaces_sets: Vec<Option<NssId>>,
    temp_cv_reg: i32,
    in_with: bool,
    in_anonymous_function: bool,
    is_ctor: bool,
    in_typeof: bool,
    case_exprs: Vec<Vec<Option<NodeId>>>,
    /// `Emitter.doing_method` / `doing_class` (set by StartMethod/FinishMethod and
    /// StartClass/FinishClass).
    doing_method: bool,
    doing_class: bool,
    /// Selector `SUPER` / `THIS` flags set while generating member expressions.
    sel_super: HashMap<NodeId, bool>,
    sel_this: HashMap<NodeId, bool>,
    /// `ObjectValue.getDeferredClassMap()`: per scope object, cframe → class definition.
    deferred_classes: HashMap<(ObjId, ObjId), NodeId>,
    /// `ClassDefinitionNode.deferred_subclasses`.
    deferred_subclasses: HashMap<NodeId, Vec<NodeId>>,
    /// `ClassDefinitionNode.needs_init` / `FunctionDefinitionNode.needs_init` as this pass sees
    /// them.
    fundef_inited: HashMap<NodeId, bool>,
    in_include: HashMap<NodeId, bool>,
    include_prev: HashMap<NodeId, crate::sema::cx::SavedCtx>,
    /// `RegisterNode.index` (allocated by this pass).
    reg_index: HashMap<NodeId, i32>,
    /// Whether `frame` is set (ASC's `frame` starts null).
    frame_set: bool,
    frames_set: Vec<bool>,
}

impl std::fmt::Debug for CodeGenerator<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeGenerator").finish()
    }
}

/// The value of an `isVoidResult()` / `void_result` test.
fn vr(s: &Sema, n: NodeId) -> bool {
    s.nodes.get(n).map(|d| d.void_result).unwrap_or(false)
}

fn vflag(s: &Sema, n: NodeId) -> bool {
    s.nodes.get(n).map(|d| d.void_flag).unwrap_or(false)
}

impl<'f> CodeGenerator<'f> {
    pub fn new(s: &Sema, fa: &'f mut FlowAnalyzer, cnd: &'f HashMap<NodeId, ConstNodeData>, emit_debug_info: bool) -> CodeGenerator<'f> {
        CodeGenerator {
            abe: Abe::new(&s.cx, emit_debug_info, false),
            emit_script_names: false,
            fa,
            cnd,
            frame: Frame::default(),
            frames: Vec::new(),
            exception_state: None,
            current_class: None,
            used_namespaces_sets: Vec::new(),
            temp_cv_reg: -1,
            in_with: false,
            in_anonymous_function: false,
            is_ctor: false,
            in_typeof: false,
            case_exprs: Vec::new(),
            doing_method: false,
            doing_class: false,
            sel_super: HashMap::new(),
            sel_this: HashMap::new(),
            deferred_classes: HashMap::new(),
            deferred_subclasses: HashMap::new(),
            fundef_inited: HashMap::new(),
            in_include: HashMap::new(),
            include_prev: HashMap::new(),
            reg_index: HashMap::new(),
            frame_set: false,
            frames_set: Vec::new(),
        }
    }

    fn cd(&self, n: NodeId) -> Option<&ConstNodeData> {
        self.cnd.get(&n)
    }

    /// `pushStackFrame()`: the current frame (if any) is saved.
    fn push_stack_frame(&mut self) {
        if self.frame_set {
            self.frames.push(std::mem::take(&mut self.frame));
            self.frames_set.push(true);
        }
        self.frame = Frame { first_inner_scope: -1, register_scope_index: -1, ..Default::default() };
        self.frame_set = true;
    }

    /// `popStackFrame()`: back to the saved frame, or to none.
    fn pop_stack_frame(&mut self) {
        match self.frames.pop() {
            Some(f) => {
                self.frame = f;
                self.frames_set.pop();
                self.frame_set = true;
            }
            None => {
                self.frame = Frame::default();
                self.frame_set = false;
            }
        }
    }

    /// The innermost open namespace set (`used_namespaces_sets.back()`).
    fn used_ns(&self, s: &Sema) -> Vec<ObjId> {
        match self.used_namespaces_sets.last().copied().flatten() {
            Some(n) => s.cx.nsl(n).to_vec(),
            None => Vec::new(),
        }
    }

    fn sym(&self, s: &mut Sema, t: &str) -> Sym {
        s.cx.intern(t)
    }

    fn type_id_of(&self, s: &Sema, ti: TiId) -> i32 {
        match s.cx.ti(ti).ty {
            Some(t) => s.cx.type_id(t),
            None => 0,
        }
    }

    /// Where ASC would throw (a null dereference or bad cast in its own code).
    fn fail(&self, s: &mut Sema) {
        s.cx.abort = true;
    }

    // ---------------------------------------------------------------- Emitter wrappers

    #[allow(clippy::too_many_arguments)]
    fn start_method(
        &mut self,
        s: &Sema,
        name: Sym,
        param_count: i32,
        local_count: i32,
        temp_count: i32,
        needs_activation: bool,
        needs_arguments: i32,
    ) {
        self.doing_method = true;
        self.abe.start_method(&s.cx, name, param_count, local_count, temp_count, needs_activation, needs_arguments);
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_method(
        &mut self,
        s: &mut Sema,
        name: Sym,
        ty: Option<TiId>,
        activation: Option<ObjId>,
        needs_arguments: i32,
        scope_depth: i32,
        debug_name: &[u16],
        is_native: bool,
        is_interface: bool,
        arg_names: Option<&[Sym]>,
    ) -> i32 {
        self.doing_method = false;
        self.abe.finish_method(&mut s.cx, name, ty, activation, needs_arguments, scope_depth, debug_name, is_native, is_interface, arg_names)
    }

    /// `checkFeature(cx, node)`: record the node's position.
    fn check_feature(&mut self, s: &mut Sema, n: NodeId) {
        if !self.abe.emit_debug_info {
            return;
        }
        let pos = s.ast.pos(n) as i32;
        self.set_position_at(s, pos);
    }

    fn set_position_at(&mut self, s: &mut Sema, pos: i32) {
        let cur = s.cx.cur;
        if let Some(input) = s.cx.ctxs.get_mut(cur).and_then(|c| c.input.as_mut()) {
            let line = input.line(pos.max(0)) as i32;
            let col = input.col(pos.max(0)) as i32;
            self.abe.set_position(line, col, pos);
        }
    }

    fn set_origin(&mut self, s: &Sema) {
        let o = s.cx.ctxs.get(s.cx.cur).map(|c| c.origin.clone()).unwrap_or_default();
        self.abe.set_origin(&o);
    }

    /// `setOrigin(cx.getQualifiedErrorOrigin())` (FunctionCommonNode, IncludeDirectiveNode).
    fn set_qualified_origin(&mut self, s: &Sema) {
        let o =
            s.cx.ctxs
                .get(s.cx.cur)
                .map(|c| c.qualified_origin.clone().filter(|q| !q.is_empty()).unwrap_or_else(|| c.origin.clone()))
                .unwrap_or_default();
        self.abe.set_origin(&o);
    }

    /// `GetActivationObject(base_index)`.
    fn get_activation_object(&mut self, base_index: i32) {
        self.abe.get_base_object(base_index - self.frame.first_inner_scope);
    }

    fn reg_offset(&self, s: &Sema) -> i32 {
        self.abe.register_offset(&s.cx)
    }

    /// `isLocalScope(cx, index)`.
    fn is_local_scope(&self, s: &Sema, index: i32) -> bool {
        index >= 0
            && index >= self.frame.first_inner_scope
            && s.cx.scope_at(index).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).is_activation()).unwrap_or(false)
    }

    // ---------------------------------------------------------------- dispatch

    pub fn eval(&mut self, s: &mut Sema, n: NodeId) {
        if s.cx.abort || self.abe.failed {
            if self.abe.failed {
                s.cx.abort = true;
            }
            return;
        }
        self.check_feature(s, n);
        match s.ast.kind(n).clone() {
            Kind::Identifier { .. } | Kind::TypedIdentifier { .. } => {}
            Kind::QualifiedIdentifier { qualifier: Some(q), .. } => {
                self.eval(s, q);
                let pns = s.cx.public_namespace();
                let name = s.cx.intern("Namespace");
                self.abe.check_type(&mut s.cx, &QName { ns: Some(pns), name, params: None });
            }
            Kind::QualifiedIdentifier { .. } => {}
            Kind::QualifiedExpression { qualifier, .. } => {
                let nss = self.fa.fnd.get(&n).and_then(|d| d.qe_nss);
                if let Some(q) = qualifier
                    && nss.is_none()
                {
                    self.eval(s, q);
                    let pns = s.cx.public_namespace();
                    let name = s.cx.intern("Namespace");
                    self.abe.check_type(&mut s.cx, &QName { ns: Some(pns), name, params: None });
                }
            }
            Kind::This => {
                if s.cx.scopes.len() == 1 {
                    self.abe.get_global_scope();
                } else {
                    self.abe.load_this();
                }
            }
            Kind::LiteralBoolean(b) => {
                if !vr(s, n) {
                    self.abe.push_boolean(b);
                }
            }
            Kind::LiteralNull => {
                if !vr(s, n) {
                    self.abe.push_null();
                }
            }
            Kind::LiteralNumber(_) => {
                if !vr(s, n) {
                    let v = self.cd(n).and_then(|d| d.numeric_value).or_else(|| s.nodes.get(n).and_then(|d| d.numeric_value));
                    let t = self.cd(n).and_then(|d| d.number_type);
                    match (v, t) {
                        (Some(v), Some(t)) => {
                            let id = s.cx.type_id(t);
                            self.abe.push_number(v, id);
                        }
                        _ => self.fail(s),
                    }
                }
            }
            Kind::LiteralString { value, .. } => {
                if !vr(s, n) {
                    self.abe.push_string(value.units());
                }
            }
            Kind::LiteralRegExp(v) => self.literal_regexp(s, n, v.units()),
            Kind::LiteralObject { fields } => {
                let size = fields.map(|f| s.ast.list_items(f).len() as i32).unwrap_or(0);
                if let Some(f) = fields {
                    self.eval(s, f);
                }
                self.abe.new_object(size);
                if vr(s, n) {
                    self.abe.pop();
                }
            }
            Kind::LiteralField { name, value } => {
                match s.nodes.r(n) {
                    Some(r) => {
                        let units = s.cx.strs.get(s.cx.r(r).name).to_vec();
                        self.abe.push_string(&units);
                    }
                    None => {
                        self.eval(s, name);
                        self.abe.to_string();
                    }
                }
                self.eval(s, value);
            }
            Kind::LiteralArray { elements } => {
                let size = elements.map(|e| s.ast.list_items(e).len() as i32).unwrap_or(0);
                if let Some(e) = elements {
                    self.eval(s, e);
                }
                self.abe.new_array(size);
                if vr(s, n) {
                    self.abe.pop();
                }
            }
            Kind::LiteralVector { vector_type, elements } => self.literal_vector(s, n, vector_type, elements),
            Kind::EmptyElement => self.abe.push_undefined(),
            Kind::MemberExpression { .. } => self.member_expression(s, n),
            Kind::Selector(sel) => self.selector(s, n, sel),
            Kind::Unary { .. } => self.unary(s, n),
            Kind::Binary { .. } => self.binary(s, n),
            Kind::Conditional { cond, then, els } => self.conditional(s, cond, then, els),
            Kind::ArgumentList { items, .. } | Kind::List { items } => {
                for i in items {
                    self.eval(s, i);
                }
            }
            Kind::StatementList { .. } => self.statement_list(s, n),
            Kind::EmptyStatement | Kind::Null => {}
            Kind::ExpressionStatement { expr, .. } => self.expression_statement(s, n, expr),
            Kind::Labeled { statement, is_loop, .. } => {
                if !is_loop {
                    self.abe.label_statement_begin(&s.cx);
                }
                self.eval(s, statement);
                if !is_loop {
                    let li = self.fa.fnd.get(&n).map(|d| d.loop_index).unwrap_or(-1);
                    self.abe.label_statement_end(li);
                }
            }
            Kind::If { .. } => self.if_statement(s, n),
            Kind::Switch { .. } => self.switch_statement(s, n),
            Kind::CaseLabel { label } => self.case_label(s, label),
            Kind::Do { .. } => self.do_statement(s, n),
            Kind::While { .. } => self.while_statement(s, n),
            Kind::For { .. } => self.for_statement(s, n),
            Kind::With { .. } => self.with_statement(s, n),
            Kind::Continue { .. } => {
                let li = self.fa.fnd.get(&n).map(|d| d.loop_index).unwrap_or(-1);
                self.abe.continue_(&s.cx, li);
            }
            Kind::Break { .. } => {
                let li = self.fa.fnd.get(&n).map(|d| d.loop_index).unwrap_or(-1);
                self.abe.break_(&s.cx, li);
            }
            Kind::Return { .. } => self.return_statement(s, n),
            Kind::Throw { expr } => self.throw_statement(s, expr),
            Kind::Try { .. } => self.try_statement(s, n),
            Kind::CatchClause { .. } => self.catch_clause(s, n),
            Kind::FinallyClause { .. } => self.finally_clause(s, n),
            Kind::SuperStatement { call } => self.super_statement(s, n, call),
            Kind::Super { expr } => match expr {
                Some(e) => self.eval(s, e),
                None => self.abe.load_this(),
            },
            Kind::Pragma { list: Some(l) } => self.eval(s, l),
            Kind::Pragma { .. } => {}
            Kind::DefaultXmlNamespace { expr } => self.default_xml_namespace(s, n, expr),
            Kind::VariableDefinition { .. } => self.variable_definition(s, n),
            Kind::FunctionDefinition { binary: true, .. } => {}
            Kind::FunctionDefinition { .. } => self.function_definition(s, n),
            Kind::FunctionCommon(_) => self.function_common(s, n),
            Kind::ClassDefinition { binary: true, .. } => {}
            Kind::ClassDefinition { is_interface: true, .. } => self.interface_definition(s, n),
            Kind::ClassDefinition { .. } => self.class_definition(s, n),
            Kind::AttributeList { .. } | Kind::ImportDirective { .. } | Kind::UseDirective { .. } | Kind::NamespaceDefinition { .. } => {}
            Kind::IncludeDirective { .. } => self.include_directive(s, n),
            Kind::Program { .. } => self.program(s, n),
            Kind::LiteralXml { .. } => self.literal_xml(s, n),
            Kind::Coerce { .. } => self.coerce(s, n),
            Kind::LoadRegister { reg, ty } => {
                self.eval(s, reg);
                let ro = self.reg_offset(s);
                let _ = ty;
                if !vr(s, n) {
                    let ri = self.reg_index.get(&reg).copied().unwrap_or(-1);
                    self.abe.load_register(ro + ri);
                }
            }
            Kind::StoreRegister { reg, expr, .. } => {
                self.eval(s, reg);
                let ro = self.reg_offset(s);
                self.eval(s, expr);
                if !vr(s, n) {
                    self.abe.dup();
                }
                let ri = self.reg_index.get(&reg).copied().unwrap_or(-1);
                self.abe.store_register(ro + ri);
            }
            Kind::Register => {
                if self.reg_index.get(&n).copied().unwrap_or(-1) < 0 {
                    let t = self.abe.allocate_temp();
                    self.reg_index.insert(n, t);
                }
            }
            Kind::HasNext { obj, index } => {
                self.eval(s, obj);
                self.eval(s, index);
                let ro = self.reg_offset(s);
                let o = self.reg_index.get(&obj).copied().unwrap_or(-1);
                let i = self.reg_index.get(&index).copied().unwrap_or(-1);
                self.abe.has_next(ro + o, ro + i);
            }
            Kind::TypeExpression { expr, .. } => self.eval(s, expr),
            _ => {}
        }
    }

    /// `CoerceNode`.
    fn coerce(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::Coerce { expr, expected, explicit } = *s.ast.kind(n) else { return };
        self.eval(s, expr);
        if vr(s, n) {
            return;
        }
        let (actual, exp) = match self.cd(n) {
            Some(d) => (d.coerce_actual, d.coerce_expected),
            None => (None, None),
        };
        let exp = match exp {
            Some(e) => e,
            None => {
                let t = match expected {
                    SynthType::Any => s.cx.no_type(),
                    SynthType::Int => s.cx.int_type(),
                };
                s.cx.default_type_info(t)
            }
        };
        let atv = actual.and_then(|a| s.cx.ti(a).ty);
        if explicit {
            let type_id = self.type_id_of(s, exp);
            let ut = s.cx.uint_type();
            let it = s.cx.int_type();
            let dt = s.cx.double_type();
            let nt = s.cx.number_type();
            let bt = s.cx.boolean_type();
            match type_id {
                TYPE_uint => {
                    if atv != Some(ut) {
                        self.abe.to_int();
                    }
                }
                TYPE_int => {
                    if atv != Some(it) {
                        self.abe.to_int();
                    }
                }
                TYPE_double | TYPE_number => {
                    if !(atv == Some(dt) || atv == Some(nt)) {
                        self.abe.to_double();
                    }
                }
                TYPE_boolean => {
                    if atv != Some(bt) {
                        self.abe.to_boolean();
                    }
                }
                _ => {
                    let q = s.cx.ti_name(exp);
                    self.abe.check_type(&mut s.cx, &q);
                }
            }
        } else {
            let q = s.cx.ti_name(exp);
            self.abe.check_type(&mut s.cx, &q);
        }
    }

    fn include_directive(&mut self, s: &mut Sema, n: NodeId) {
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
        self.set_qualified_origin(s);
    }

    // ---------------------------------------------------------------- program

    pub fn program(&mut self, s: &mut Sema, n: NodeId) {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        self.program_inner(s, n);
        s.cx.cur = saved;
    }

    fn program_inner(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::Program { statements, pkgdefs, .. } = s.ast.kind(n).clone() else { return };
        let used = self.fa.program_used_def.get(&n).copied();
        self.used_namespaces_sets.push(used);
        self.set_origin(s);
        let pd = s.nodes.program(n).clone();
        for &f in pd.fexprs.iter().rev() {
            self.eval(s, f);
        }
        for &c in &pd.clsdefs {
            self.eval(s, c);
            if let Some(cf) = s.nodes.class(c).cframe {
                let sc = s.cx.scope();
                self.deferred_classes.insert((sc, cf), c);
            }
        }
        self.push_stack_frame();
        let init = self.sym(s, "$init");
        self.frame.function_name = init;
        self.frame.max_params = 0;
        self.frame.max_locals = pd.var_count;
        self.frame.max_temps = pd.temp_count;
        self.frame.activation_is_exposed = false;
        self.frame.with_this = true;
        self.frame.first_inner_scope = s.cx.scopes.len() as i32 - 1;
        self.frame.register_scope_index = -1;
        let (mp, ml) = (self.frame.max_params, self.frame.max_locals);
        self.start_method(s, init, mp, ml, 0, false, 0);
        self.abe.clear_position_info();
        let (defines_cv, was_empty) = match s.ast.kind(statements) {
            Kind::StatementList { items, was_empty, .. } => {
                let d = items.iter().any(|&i| matches!(s.ast.kind(i), Kind::ExpressionStatement { is_var_stmt: false, .. }));
                (d, *was_empty)
            }
            _ => (false, false),
        };
        self.temp_cv_reg = if defines_cv && !was_empty { self.abe.allocate_temp() } else { -1 };
        self.abe.load_this();
        self.abe.push_scope();
        for &d in &pkgdefs {
            self.eval(s, d);
        }
        self.eval(s, statements);
        let reg_offset = self.reg_offset(s);
        if self.temp_cv_reg != -1 {
            let r = self.temp_cv_reg;
            self.abe.load_register(reg_offset + r);
            self.abe.return_(TYPE_none);
            self.abe.free_temp(r);
        } else {
            self.abe.return_(TYPE_void);
        }
        self.abe.set_position(0, 0, 0);
        let depth = s.cx.scopes.len() as i32;
        let init_info = self.finish_method(s, init, None, None, 0, depth, &[], false, false, None);
        let pname = self.program_name(s);
        self.abe.finish_program(&mut s.cx, pname, init_info);
        self.used_namespaces_sets.pop();
        self.pop_stack_frame();
    }

    /// `getProgramName(cx)`: the file name of the context's input.
    fn program_name(&self, s: &mut Sema) -> Sym {
        let name = if self.emit_script_names && s.cx.ctxs[s.cx.cur].input.is_some() {
            let origin = s.cx.ctxs[s.cx.cur].origin.clone();
            origin.rsplit(['/', std::path::MAIN_SEPARATOR]).next().unwrap_or("").to_string()
        } else {
            String::new()
        };
        s.cx.intern(&name)
    }

    // ---------------------------------------------------------------- statements

    fn statement_list(&mut self, s: &mut Sema, n: NodeId) {
        let temp_count = self.abe.get_temp_count();
        let mut i = 0;
        while i < s.ast.list_items(n).len() {
            if s.cx.abort {
                return;
            }
            let item = s.ast.list_items(n)[i];
            i += 1;
            if !self.doing_method {
                let f = self.frame.clone();
                self.start_method(s, f.function_name, f.max_params, f.max_locals, f.max_temps, f.activation_is_exposed, f.needs_arguments);
            }
            if !matches!(s.ast.kind(item), Kind::Null) {
                self.eval(s, item);
            }
        }
        let mut i = self.abe.get_temp_count();
        while i > temp_count {
            self.abe.free_temp(i - 2);
            i -= 1;
        }
    }

    fn expression_statement(&mut self, s: &mut Sema, n: NodeId, expr: NodeId) {
        let vt = s.cx.void_type();
        let expected = self.fa.fnd.get(&n).and_then(|d| d.expected_type);
        self.eval(s, expr);
        if expected != Some(vt) {
            if s.cx.scopes.len() == 1 && self.temp_cv_reg != -1 {
                let depth = s.cx.scopes.len() as i32 - 1;
                let reg_offset = s.cx.scope_at(depth).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).reg_offset).unwrap_or(0);
                let nt = s.cx.no_type();
                let Some(q) = s.cx.td(nt).qname.clone() else { return self.fail(s) };
                self.abe.check_type(&mut s.cx, &q);
                let r = self.temp_cv_reg;
                self.abe.store_register(reg_offset + r);
            } else {
                self.abe.pop();
            }
        }
    }

    fn variable_definition(&mut self, s: &mut Sema, n: NodeId) {
        // Only debug information (DefineSlotVariable) comes out of variable definitions.
        if !self.abe.emit_debug_info {
            return;
        }
        let Kind::VariableDefinition { list, .. } = *s.ast.kind(n) else { return };
        for b in s.ast.list_items(list).to_vec() {
            let Some(r) = s.nodes.r(b) else { continue };
            let Some(slot) = s.cx.ref_slot(r) else { continue };
            if s.cx.s(slot).var_index() < 0 {
                continue;
            }
            let base_index = s.cx.r(r).scope_index();
            let basebui = if base_index >= 0 { s.cx.scope_at(base_index).and_then(|o| s.cx.o(o).builder) } else { None };
            let is_globalref = base_index == 0;
            let inherited = s.cx.s(slot).declared_by != s.cx.scope_at(base_index);
            let is_instance_init = basebui.map(|b| s.cx.b(b).is_instance()).unwrap_or(false)
                && s.cx.o(s.cx.scope()).builder.map(|b| s.cx.b(b).is_activation()).unwrap_or(false);
            if !is_globalref && !inherited && !self.frame.activation_is_exposed && !is_instance_init && basebui.is_some() {
                let p = s.ast.pos(b) as i32;
                self.set_position_at(s, p);
                let name = s.cx.r(r).name;
                let vi = s.cx.s(slot).var_index();
                self.abe.define_slot_variable(&s.cx, name, vi);
            }
        }
    }

    fn function_definition(&mut self, s: &mut Sema, n: NodeId) {
        let Some(b) = s.cx.o(s.cx.scope()).builder else { return };
        let class_method = s.cx.b(b).is_class() || s.cx.b(b).is_instance();
        let needs_init = self.fa.fundefs.get(&n).map(|d| d.needs_init).unwrap_or(false) && !self.fundef_inited.get(&n).copied().unwrap_or(false);
        if !class_method
            && needs_init
            && let Some(init) = self.fa.fundefs.get(&n).and_then(|d| d.init)
        {
            self.eval(s, init);
            self.fundef_inited.insert(n, true);
        }
    }

    // ---------------------------------------------------------------- functions

    pub fn function_common(&mut self, s: &mut Sema, n: NodeId) {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        self.function_common_inner(s, n);
        s.cx.cur = saved;
    }

    fn function_common_inner(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::FunctionCommon(fc) = s.ast.kind(n).clone() else { return };
        let fd = self.fa.funs.get(&n).cloned().unwrap_or_default();
        self.set_qualified_origin(s);
        let pos = s.ast.pos(n) as i32;
        self.set_position_at(s, pos);
        let internal_name = s.cx.intern(&fc.internal_name);
        if self.doing_method {
            let anon_with_identifier = fd.named_inner_func;
            if anon_with_identifier {
                self.abe.new_object(0);
                self.abe.push_with();
            }
            self.abe.new_function_object(internal_name);
            if anon_with_identifier {
                if !vr(s, n) {
                    self.abe.dup();
                }
                let d = s.cx.scope_depth() - self.frame.first_inner_scope;
                self.abe.get_base_object(d);
                self.abe.swap();
                let name = match s.ast.kind(fc.identifier) {
                    Kind::Identifier { name, .. } | Kind::QualifiedIdentifier { name, .. } => s.cx.intern(name),
                    _ => s.cx.intern(""),
                };
                let pns = s.cx.public_namespace();
                self.abe.set_property(&mut s.cx, name, &[pns], true, false, false, false);
                self.abe.pop_scope();
            } else if vr(s, n) {
                self.abe.pop();
            }
            return;
        }
        let saved_with = s.cx.with_depth;
        if fd.with_depth != -1 {
            s.cx.with_depth = fd.with_depth;
        }
        let saved_scopes = fd.scope_chain.clone().map(|sc| std::mem::replace(&mut s.cx.scopes, sc));
        let Some(r) = s.nodes.r(n) else { return self.fail(s) };
        let get_slot = s.cx.ref_slot_kind(r, K_GET);
        let set_slot = s.cx.ref_slot_kind(r, K_SET);
        let is_method_slot = |s: &Sema, x: Option<SlotIdx>| x.map(|x| !s.cx.s(x).is_variable()).unwrap_or(false);
        let with_this = is_method_slot(s, get_slot) || is_method_slot(s, set_slot);
        let Some(fun) = fd.fun else { return self.fail(s) };
        let Some(activation) = s.cx.o(fun).activation else { return self.fail(s) };
        s.cx.push_scope(activation);
        let needs_activation = !fd.fexprs.is_empty() || fd.with_used || fd.exceptions_used;
        self.used_namespaces_sets.push(fd.used_namespaces);
        for f in fd.fexprs.clone() {
            self.eval(s, f);
        }
        let pos = s.ast.pos(n) as i32;
        self.set_position_at(s, pos);
        self.push_stack_frame();
        let sig = fc.signature;
        let (param_list, inits) = match *s.ast.kind(sig) {
            Kind::FunctionSignature { parameter, inits, .. } => (parameter, inits),
            _ => (None, None),
        };
        // `signature.size()`: rest parameters do not count.
        let sig_size = param_list
            .map(|p| s.ast.list_items(p).iter().filter(|&&i| !matches!(s.ast.kind(i), Kind::Parameter { is_rest: true, .. })).count() as i32)
            .unwrap_or(0);
        self.frame.function_name = internal_name;
        self.frame.max_params = sig_size;
        self.frame.max_locals = if fc.body.is_some() { fd.var_count } else { 0 };
        self.frame.max_temps = if fc.body.is_some() { fd.temp_count } else { 0 };
        self.frame.needs_arguments = fd.needs_arguments as i32;
        self.frame.with_this = with_this;
        self.frame.first_inner_scope = s.cx.scopes.len() as i32 - 1;
        if with_this {
            self.frame.first_inner_scope -= 1;
        }
        self.frame.activation_is_exposed = needs_activation;
        self.frame.register_scope_index = if needs_activation { -1 } else { s.cx.scopes.len() as i32 - 1 };
        let f = self.frame.clone();
        self.start_method(s, f.function_name, f.max_params, f.max_locals, 0, needs_activation, f.needs_arguments);
        let is_ctor_fn = s.cx.str(s.cx.r(r).name) == "$construct";
        if with_this {
            self.abe.load_this();
            self.abe.push_scope();
        }
        let mut firstlocal = sig_size;
        if fd.needs_arguments != 0 {
            firstlocal += 1;
        }
        let Some(ab) = s.cx.o(activation).builder else { return self.fail(s) };
        let reg_offset = s.cx.b(ab).reg_offset;
        let var_offset = s.cx.b(ab).var_offset;
        if needs_activation {
            self.abe.new_activation();
            let temp_activation_reg = self.abe.allocate_temp();
            s.cx.bm(ab).temp_reg = temp_activation_reg;
            self.abe.dup();
            self.abe.store_register(reg_offset + temp_activation_reg);
            self.abe.push_scope();
            self.abe.define_slot_variable(&s.cx, internal_name, temp_activation_reg);
        }
        let slots = s.cx.o(activation).slots.clone();
        let base_offset = if needs_activation { var_offset } else { reg_offset };
        for sl in slots {
            let vi = s.cx.s(sl).var_index();
            if s.cx.s(sl).needs_init() && vi >= firstlocal {
                self.store_default_value(s, base_offset + vi, sl, needs_activation);
            }
        }
        if needs_activation {
            let mut cnt = self.frame.max_params;
            if fd.needs_arguments != 0 {
                cnt += 1;
            }
            for i in 0..cnt {
                let d = s.cx.scopes.len() as i32 - 1;
                self.get_activation_object(d);
                self.abe.load_register(i + 1);
                self.abe.store_var(i);
            }
        }
        let mut arg_names: Option<Vec<Sym>> = None;
        if let Some(pl) = param_list {
            let items = s.ast.list_items(pl).to_vec();
            let mut names = vec![s.cx.intern(""); items.len()];
            for (i, p) in items.into_iter().enumerate() {
                let Some(pr) = s.nodes.r(p) else { continue };
                let Some(slot) = s.cx.ref_slot(pr) else { continue };
                let name = s.cx.r(pr).name;
                let vi = s.cx.s(slot).var_index();
                self.abe.define_slot_variable(&s.cx, name, vi);
                names[i] = name;
            }
            arg_names = Some(names);
        }
        if is_ctor_fn {
            self.do_ctor_setup(s, sig, inits);
        }
        if let Some(body) = fc.body {
            if let Some(d) = fc.default_dxns {
                self.eval(s, d);
            }
            let old = self.in_anonymous_function;
            self.in_anonymous_function = !fc.is_function_definition;
            self.eval(s, body);
            self.in_anonymous_function = old;
        }
        let sp = s.ast.pos(sig) as i32;
        self.set_position_at(s, sp);
        let act = if needs_activation { Some(activation) } else { None };
        let scope_depth = if act.is_some() { s.cx.scopes.len() as i32 } else { s.cx.scopes.len() as i32 - 1 };
        let ty = self.cd(sig).and_then(|d| d.sig_type);
        let is_interface = self.current_class.map(|c| matches!(s.ast.kind(c), Kind::ClassDefinition { is_interface: true, .. })).unwrap_or(false);
        let debug_name: Vec<u16> = fd.debug_name.encode_utf16().collect();
        let mi = self.finish_method(
            s,
            internal_name,
            ty,
            act,
            fd.needs_arguments as i32,
            scope_depth,
            &debug_name,
            fd.native,
            is_interface,
            arg_names.as_deref(),
        );
        s.cx.om(fun).method_info = mi;
        s.cx.pop_scope();
        self.is_ctor = false;
        s.cx.om(fun).activation = None;
        s.cx.om(fun).builder = None;
        self.pop_stack_frame();
        if let Some(sc) = saved_scopes {
            s.cx.scopes = sc;
        }
        s.cx.with_depth = saved_with;
        self.used_namespaces_sets.pop();
    }

    /// `doCtorSetup(node, cx, needs_activation)` (es4_nullability is off).
    fn do_ctor_setup(&mut self, s: &mut Sema, sig: NodeId, inits: Option<NodeId>) {
        self.is_ctor = true;
        let depth = s.cx.scopes.len() as i32;
        let Some(iframe) = s.cx.scope_at(depth - 2) else { return self.fail(s) };
        let Some(cc) = self.current_class else { return self.fail(s) };
        let instanceinits = s.nodes.class(cc).instanceinits.clone();
        for def in instanceinits {
            self.remove_constant_initializers(s, def);
            self.eval(s, def);
            self.abe.clear_position_info();
        }
        self.abe.clear_position_info();
        let sp = s.ast.pos(sig) as i32;
        self.set_position_at(s, sp);
        if let Some(i) = inits {
            s.cx.om(iframe).init_only_view = true;
            self.eval(s, i);
            s.cx.om(iframe).init_only_view = false;
        }
        let ib = s.cx.o(iframe).builder.map(|b| s.cx.b(b).kind.clone());
        match ib {
            Some(crate::sema::builder::BuilderKind::Instance { basebui, calls_super_ctor, .. }) => {
                if basebui.is_some() && !calls_super_ctor {
                    self.abe.load_this();
                    self.abe.invoke_super(&mut s.cx, true, 0);
                }
            }
            _ => self.fail(s),
        }
    }

    /// `removeConstantInitializers(cx, def)`.
    fn remove_constant_initializers(&mut self, s: &mut Sema, def: NodeId) {
        let Kind::ExpressionStatement { expr, .. } = *s.ast.kind(def) else { return };
        let Kind::List { items } = s.ast.kind(expr).clone() else { return };
        for (i, men) in items.into_iter().enumerate() {
            if !matches!(s.ast.kind(men), Kind::MemberExpression { .. }) {
                continue;
            }
            let Some(r) = s.nodes.r(men) else { continue };
            let Some(sl) = s.cx.ref_slot(r) else { continue };
            let iv = s.cx.slot_initializer_value(sl);
            if let Some(iv) = iv
                && s.cx.o(iv).has_value()
            {
                let e = s.ast.empty_statement();
                if let Some(v) = s.ast.list_items_mut(expr) {
                    v[i] = e;
                }
            }
        }
    }

    /// `StoreDefaultValue(cx, index, slot, needs_activation)`.
    fn store_default_value(&mut self, s: &mut Sema, index: i32, sl: SlotIdx, needs_activation: bool) {
        use crate::sema::numbers::NumberConstant;
        if needs_activation {
            let d = s.cx.scopes.len() as i32 - 1;
            self.get_activation_object(d);
        }
        let Some(ti) = s.cx.s(sl).ty else { return self.fail(s) };
        let t = s.cx.ti(ti).ty;
        let it = s.cx.int_type();
        let ut = s.cx.uint_type();
        let bt = s.cx.boolean_type();
        let numt = s.cx.number_type();
        let dt = s.cx.double_type();
        let nt = s.cx.no_type();
        let vt = s.cx.void_type();
        if t == Some(it) {
            self.abe.push_number(NumberConstant::Int(0), TYPE_int);
        } else if t == Some(ut) {
            self.abe.push_number(NumberConstant::Uint(0), TYPE_uint_external);
            let q = s.cx.ti_name(ti);
            self.abe.check_type(&mut s.cx, &q);
        } else if t == Some(bt) {
            self.abe.push_boolean(false);
        } else if t == Some(numt) || t == Some(dt) {
            self.abe.push_number(NumberConstant::Double(f64::NAN), TYPE_double);
        } else if t == Some(nt) {
            let ov = s.cx.slot_object_value(sl);
            if s.cx.is_namespace(ov) {
                self.abe.push_namespace(&mut s.cx, ov.unwrap());
            } else {
                self.abe.push_undefined();
                let q = s.cx.ti_name(ti);
                self.abe.check_type(&mut s.cx, &q);
            }
        } else if t == Some(vt) {
            self.abe.push_undefined();
        } else {
            if s.cx.ti(ti).is_nullable {
                self.abe.push_null();
            } else {
                self.abe.push_uninitialized();
            }
            let q = s.cx.ti_name(ti);
            self.abe.check_type(&mut s.cx, &q);
        }
        if needs_activation {
            self.abe.store_var(index);
        } else {
            self.abe.store_register(index);
        }
    }

    /// `isClassInitializerReference(cx, value)`.
    fn is_class_initializer_reference(&self, s: &Sema, value: Option<Value>) -> bool {
        let Some(Value::Obj(v)) = value else { return false };
        if !s.cx.is_type(v) || self.in_anonymous_function {
            return false;
        }
        if !s.cx.o(v).builder.map(|b| s.cx.b(b).is_class()).unwrap_or(false) {
            return false;
        }
        for i in (0..s.cx.scopes.len()).rev() {
            let scope = s.cx.scopes[i];
            let b = s.cx.o(scope).builder;
            if b.map(|b| s.cx.b(b).is_instance()).unwrap_or(false) {
                return false;
            }
            if scope == v {
                return true;
            }
            if b.map(|b| s.cx.b(b).is_class()).unwrap_or(false) {
                return false;
            }
        }
        false
    }
}
