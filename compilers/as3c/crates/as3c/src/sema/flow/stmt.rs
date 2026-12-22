//! FlowAnalyzer: statements, hoisting, and `initializerStatement`.

use super::*;
use crate::sema::builder::BuilderKind;
use as3c_syntax::bridge::with_factory;
use as3c_syntax::token::T;

impl FlowAnalyzer {
    /// `DefinitionNode.attrs`.
    pub(super) fn def_attrs(&self, s: &Sema, n: NodeId) -> Option<NodeId> {
        match s.ast.kind(n) {
            Kind::VariableDefinition { attrs, .. }
            | Kind::FunctionDefinition { attrs, .. }
            | Kind::ClassDefinition { attrs, .. }
            | Kind::NamespaceDefinition { attrs, .. }
            | Kind::PackageDefinition { attrs, .. }
            | Kind::ImportDirective { attrs, .. }
            | Kind::UseDirective { attrs, .. } => *attrs,
            _ => None,
        }
    }

    /// `Node.isConst()`.
    pub(super) fn is_const_node(&self, s: &Sema, n: NodeId) -> bool {
        matches!(
            s.ast.kind(n),
            Kind::ClassDefinition { .. }
                | Kind::FunctionDefinition { .. }
                | Kind::ImportDirective { .. }
                | Kind::PackageDefinition { .. }
                | Kind::NamespaceDefinition { .. }
        )
    }

    /// `node.initializerStatement(cx)`.
    pub(super) fn initializer_statement(&mut self, s: &mut Sema, n: NodeId) -> NodeId {
        match s.ast.kind(n).clone() {
            Kind::VariableDefinition { list, .. } => {
                let items = s.ast.list_items(list).to_vec();
                let mut init_list: Option<NodeId> = None;
                for b in items {
                    let Kind::VariableBinding { attrs, kind, variable, initializer, .. } = *s.ast.kind(b) else {
                        // ASC casts every item to VariableBindingNode.
                        s.cx.abort = true;
                        return s.ast.empty_statement();
                    };
                    let Kind::TypedIdentifier { identifier, ty, .. } = *s.ast.kind(variable) else {
                        continue;
                    };
                    let mut identifier = identifier;
                    if attrs.is_none() && ty.is_none() {
                        let name = s.ast.ident_name(identifier).unwrap_or("").to_string();
                        let p = s.ast.pos(identifier) as i32;
                        let q = with_factory(&mut s.ast, &mut s.shared, -1, |f| f.qualified_identifier(None, &name, p));
                        if let Kind::TypedIdentifier { identifier: i, .. } = s.ast.kind_mut(variable) {
                            *i = q;
                        }
                        identifier = q;
                    }
                    if let Some(init) = initializer {
                        let op = if kind == T::Const { T::Const } else { T::Assign };
                        let r = with_factory(&mut s.ast, &mut s.shared, -1, |f| f.assignment_expression(identifier, op, Some(init)));
                        let Ok(assign) = r else {
                            s.cx.abort = true;
                            return s.ast.empty_statement();
                        };
                        if let Kind::MemberExpression { selector, .. } = *s.ast.kind(assign)
                            && matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Set { .. }, .. }))
                        {
                            self.fd(selector).is_initializer = true;
                        }
                        init_list = Some(with_factory(&mut s.ast, &mut s.shared, -1, |f| f.list(init_list, Some(assign))));
                    }
                }
                match init_list {
                    Some(l) => {
                        let es = with_factory(&mut s.ast, &mut s.shared, -1, |f| f.expression_statement(l));
                        if let Kind::ExpressionStatement { is_var_stmt, .. } = s.ast.kind_mut(es) {
                            *is_var_stmt = true;
                        }
                        es
                    }
                    None => s.ast.empty_statement(),
                }
            }
            Kind::FunctionDefinition { name, pkg, .. } => {
                let scope = s.cx.scope();
                let bui = s.cx.o(scope).builder;
                let k = match s.ast.kind(name) {
                    Kind::FunctionName { kind, .. } => *kind,
                    _ => T::Empty,
                };
                let (is_act, is_cls, is_inst) = match bui {
                    Some(b) => (s.cx.b(b).is_activation(), s.cx.b(b).is_class(), s.cx.b(b).is_instance()),
                    None => (false, false, false),
                };
                if !is_act && (is_cls || is_inst || pkg.is_some() || k == T::Get || k == T::Set) {
                    s.ast.empty_statement()
                } else {
                    self.fun_def(n).needs_init = true;
                    n
                }
            }
            Kind::ClassDefinition { .. } => n,
            Kind::NamespaceDefinition { .. } => {
                self.ns_def(n).needs_init = true;
                n
            }
            _ => s.ast.empty_statement(),
        }
    }

    pub(super) fn statement_list(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::StatementList { has_pragma, .. } = *s.ast.kind(n) else {
            return None;
        };
        if has_pragma {
            let u = *self.number_usage_stack.last().unwrap();
            self.number_usage_stack.push(u);
        }
        let obj = s.cx.scope();
        let inside_class = s.cx.o(obj).builder.map(|b| s.cx.b(b).is_instance() || s.cx.b(b).is_class()).unwrap_or(false);
        let inside_cinit = self.this_contexts.last() == Some(&CINIT_THIS);
        let mut hoisted_defs: Vec<NodeId> = Vec::new();
        let len = s.ast.list_items(n).len();
        for i in (0..len).rev() {
            let item = s.ast.list_items(n)[i];
            if matches!(s.ast.kind(item), Kind::Null) {
                continue;
            }
            let (label, stmt) = match s.ast.kind(item) {
                Kind::Labeled { statement, .. } => (Some(item), *statement),
                _ => (None, item),
            };
            if s.ast.is_definition(stmt) {
                if !s.ast.is_definition_node(stmt) {
                    // A for statement whose initializer is a definition: ASC casts it to
                    // DefinitionNode and gets null, then hoists null.
                    s.cx.abort = true;
                    return None;
                }
                let def = stmt;
                let replace = |s: &mut Sema, with: NodeId| match label {
                    None => s.ast.list_items_mut(n).unwrap()[i] = with,
                    Some(l) => {
                        if let Kind::Labeled { statement, .. } = s.ast.kind_mut(l) {
                            *statement = with;
                        }
                    }
                };
                if matches!(s.ast.kind(def), Kind::IncludeDirective { .. } | Kind::ImportDirective { .. }) {
                    hoisted_defs.push(def);
                } else if self.is_const_node(s, def) || inside_class {
                    hoisted_defs.push(def);
                    let e = s.ast.empty_statement();
                    replace(s, e);
                } else {
                    hoisted_defs.push(def);
                    let intrinsic = match self.def_attrs(s, def) {
                        Some(a) => s.ast.has_attribute(a, "intrinsic").unwrap_or(false),
                        None => false,
                    };
                    if intrinsic {
                        let e = s.ast.empty_statement();
                        replace(s, e);
                    } else {
                        let init = self.initializer_statement(s, def);
                        replace(s, init);
                    }
                }
            } else if !self.endpoint_dominator_is_set
                && self.loop_index == 0
                && matches!(s.ast.kind(stmt), Kind::ExpressionStatement { .. })
                && s.cx.scopes.len() == 1
            {
                self.endpoint_dominator = Some(stmt);
                self.endpoint_dominator_is_set = true;
            }
        }
        let mut inits: Vec<NodeId> = Vec::new();
        for &def in hoisted_defs.iter().rev() {
            let mut is_static = false;
            let mut is_intrinsic = false;
            let is_include = matches!(s.ast.kind(def), Kind::IncludeDirective { .. });
            let is_namespace = matches!(s.ast.kind(def), Kind::NamespaceDefinition { .. });
            let is_use = matches!(s.ast.kind(def), Kind::UseDirective { .. } | Kind::ImportDirective { .. });
            let attrs = self.def_attrs(s, def);
            if is_namespace || is_use || is_include {
                if let Some(a) = attrs {
                    self.eval(s, a);
                    let ad = s.nodes.attrs(a);
                    is_static = ad.has_static;
                    is_intrinsic = ad.has_intrinsic;
                }
                self.eval(s, def);
            } else if let Some(a) = attrs {
                self.eval(s, a);
                let ad = s.nodes.attrs(a);
                is_static = ad.has_static;
                is_intrinsic = ad.has_intrinsic;
            }
            if s.cx.abort {
                return None;
            }
            let needs_init = (!is_use && !is_namespace && !is_intrinsic && self.is_const_node(s, def)) || inside_class;
            if inside_cinit && !is_static {
                self.instanceinits_sets.last_mut().unwrap().push(def);
                if needs_init {
                    let i = self.initializer_statement(s, def);
                    self.instanceinits_sets.last_mut().unwrap().push(i);
                }
            } else {
                let is_class = matches!(s.ast.kind(def), Kind::ClassDefinition { .. });
                if !is_use && !(is_class && needs_init) {
                    inits.push(def);
                }
                if needs_init {
                    let i = self.initializer_statement(s, def);
                    inits.push(i);
                }
            }
        }
        {
            let items = s.ast.list_items_mut(n).unwrap();
            for &i in inits.iter().rev() {
                items.insert(0, i);
            }
        }
        let mut i = 0;
        while i < s.ast.list_items(n).len() {
            if s.cx.abort {
                return None;
            }
            let item = s.ast.list_items(n)[i];
            i += 1;
            // A Java null item equals a null endpoint_dominator.
            let is_dominator =
                if matches!(s.ast.kind(item), Kind::Null) { self.endpoint_dominator.is_none() } else { Some(item) == self.endpoint_dominator };
            if is_dominator {
                self.define_cv = true;
            } else if !self.endpoint_dominator_is_set {
                self.define_cv = true;
                self.endpoint_dominator_is_set = true;
            }
            if !matches!(s.ast.kind(item), Kind::Null) {
                if !self.doing_method && !s.ast.is_definition(item) {
                    self.start_method();
                }
                self.eval(s, item);
            }
        }
        if !self.doing_method {
            self.start_method();
        }
        if has_pragma {
            let u = self.number_usage_stack.pop();
            self.fd(n).number_usage = u;
        }
        None
    }

    pub(super) fn expression_statement(&mut self, s: &mut Sema, n: NodeId, expr: NodeId, is_var_stmt: bool) -> Option<Value> {
        self.eval(s, expr);
        if self.define_cv && !is_var_stmt {
            let gb = self.g.new_def(n);
            self.fd(n).gen_bits = gb.clone();
            if let Some(g) = s.cx.global_scope()
                && let Some(sl) = s.cx.get_slot(g, crate::sema::runtime::SLOT_Global__cv)
            {
                s.cx.sm(sl).add_def_bits(&gb);
            }
        } else {
            let vt = s.cx.void_type();
            crate::sema::nodes::void_result(&s.ast, &mut s.nodes, n);
            let d = self.fd(n);
            d.void_result = true;
            d.expected_type = Some(vt);
        }
        None
    }

    pub(super) fn labeled(&mut self, s: &mut Sema, n: NodeId, label: NodeId, is_loop: bool, statement: NodeId) -> Option<Value> {
        self.eval(s, label);
        // ASC casts the label to a ListNode whose last item is a MemberExpressionNode.
        let mnode = match s.ast.kind(label) {
            Kind::List { items } => items.last().copied(),
            _ => None,
        };
        let Some(mnode) = mnode.filter(|&m| s.ast.is_member_expression(m)) else {
            s.cx.abort = true;
            return None;
        };
        let r = s.nodes.r(mnode);
        let obj = *s.cx.scopes.last().unwrap();
        let mut label_name = None;
        match r {
            None => {
                let p = self.pos(s, n);
                self.error(s, p, kError_InvalidLabel, &[]);
            }
            Some(r) => label_name = Some(s.cx.r(r).name),
        }
        if let Some(ln) = label_name {
            let lns = s.cx.st.label_namespace;
            if s.cx.define_name(obj, K_GET, ln, lns, self.loop_index) == 0 {
                let p = self.pos(s, n);
                self.error(s, p, kError_DuplicateLabel, &[]);
            }
            let llns = s.cx.st.loop_label_namespace;
            if is_loop && s.cx.define_name(obj, K_GET, ln, llns, self.loop_index) == 0 {
                let p = self.pos(s, n);
                self.error(s, p, kError_DuplicateLabel, &[]);
            }
        }
        let li = self.loop_index;
        self.fd(n).loop_index = li;
        if !is_loop {
            self.loop_index += 1;
            self.g.label_statement_begin();
        }
        self.eval(s, statement);
        if !is_loop {
            self.g.label_statement_end();
            self.loop_index -= 1;
        }
        if let Some(ln) = label_name {
            let lns = s.cx.st.label_namespace;
            s.cx.remove_name(obj, K_GET, ln, lns);
        }
        None
    }

    pub(super) fn if_statement(&mut self, s: &mut Sema, n: NodeId, cond: NodeId, then: Option<NodeId>, els: Option<NodeId>) -> Option<Value> {
        let v = self.eval(s, cond);
        let v = self.value_of(s, v);
        let bt = s.cx.boolean_type();
        let boolean = match v {
            Some(Value::Obj(o)) => {
                let ti = s.cx.obj_type(o);
                if s.cx.ti(ti).ty == Some(bt) { Some(s.cx.boolean_value(o)) } else { None }
            }
            Some(Value::Ref(_)) => {
                let _ = bt;
                None
            }
            None => None,
        };
        if let Some(b) = boolean {
            let d = self.fd(n);
            d.is_true = b;
            d.is_false = !b;
            if b {
                if let Some(t) = then {
                    self.eval(s, t);
                }
            } else if let Some(e) = els {
                self.eval(s, e);
            }
        } else {
            self.g.if_();
            if let Some(t) = then {
                self.eval(s, t);
            }
            self.g.else_();
            self.g.patch_if();
            if let Some(e) = els {
                self.eval(s, e);
            }
            self.g.patch_else();
        }
        None
    }

    pub(super) fn switch_statement(&mut self, s: &mut Sema, n: NodeId, expr: NodeId, statements: Option<NodeId>) -> Option<Value> {
        self.allocate_temp();
        self.case_exprs.push(CaseList::default());
        self.g.switch_begin();
        if let Some(st) = statements {
            self.inside_switch += 1;
            let li = self.loop_index;
            self.fd(n).loop_index = li;
            self.loop_index += 1;
            self.eval(s, st);
            self.loop_index -= 1;
            self.inside_switch -= 1;
        }
        let li = self.fnd.get(&n).map(|d| d.loop_index).unwrap_or(0);
        if !self.case_exprs.last().unwrap().has_default {
            self.case_exprs.last_mut().unwrap().items.push(None);
            self.g.case_label(true);
            self.g.break_(li);
        }
        self.g.break_(li);
        self.g.patch_switch_begin();
        self.eval(s, expr);
        let case_expr = self.case_exprs.pop().unwrap();
        let size = case_expr.items.len();
        if size != 0 {
            for c in &case_expr.items {
                if let Some(e) = c {
                    self.eval(s, *e);
                }
                self.g.if_();
                self.g.else_();
                self.g.patch_if();
            }
        }
        for _ in 0..size {
            self.g.patch_else();
        }
        self.g.switch_table();
        self.g.patch_continue();
        self.g.patch_break();
        self.free_temp();
        None
    }

    pub(super) fn case_label(&mut self, s: &mut Sema, n: NodeId, label: Option<NodeId>) -> Option<Value> {
        let cl = self.case_exprs.last_mut().unwrap();
        cl.items.push(label);
        if label.is_none() {
            if cl.has_default {
                let p = self.pos(s, n);
                self.error(s, p, kError_MultipleSwitchDefaults, &[]);
            } else {
                cl.has_default = true;
            }
        }
        self.g.case_label(label.is_none());
        self.fd(n).block = None;
        self.check_feature(n);
        None
    }

    pub(super) fn do_statement(&mut self, s: &mut Sema, n: NodeId, stmt: Option<NodeId>, expr: NodeId) -> Option<Value> {
        self.g.loop_begin();
        self.g.patch_loop_begin();
        if let Some(st) = stmt {
            self.inside_loop += 1;
            let li = self.loop_index;
            self.fd(n).loop_index = li;
            self.loop_index += 1;
            self.eval(s, st);
            self.loop_index -= 1;
            self.inside_loop -= 1;
        }
        self.g.patch_continue();
        self.eval(s, expr);
        self.g.loop_end();
        self.g.patch_break();
        None
    }

    pub(super) fn while_statement(&mut self, s: &mut Sema, n: NodeId, expr: NodeId, stmt: Option<NodeId>) -> Option<Value> {
        self.g.loop_begin();
        if let Some(st) = stmt {
            self.inside_loop += 1;
            let li = self.loop_index;
            self.fd(n).loop_index = li;
            self.loop_index += 1;
            self.eval(s, st);
            self.loop_index -= 1;
            self.inside_loop -= 1;
        }
        self.g.patch_loop_begin();
        self.g.patch_continue();
        self.eval(s, expr);
        self.g.loop_end();
        self.g.patch_break();
        None
    }

    pub(super) fn for_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::For { init, .. } = *s.ast.kind(n) else {
            return None;
        };
        if let Some(i) = init {
            let mut i = i;
            if s.ast.is_definition(i) {
                let es = self.initializer_statement(s, i);
                // ASC casts the result to ExpressionStatementNode.
                match *s.ast.kind(es) {
                    Kind::ExpressionStatement { expr, .. } => {
                        i = expr;
                        if let Kind::For { init, .. } = s.ast.kind_mut(n) {
                            *init = Some(i);
                        }
                    }
                    _ => {
                        s.cx.abort = true;
                        return None;
                    }
                }
            }
            self.eval(s, i);
        }
        let Kind::For { test, incr, stmt, .. } = *s.ast.kind(n) else {
            return None;
        };
        self.g.loop_begin();
        if let Some(st) = stmt {
            self.inside_loop += 1;
            let li = self.loop_index;
            self.fd(n).loop_index = li;
            self.loop_index += 1;
            self.eval(s, st);
            self.loop_index -= 1;
            self.inside_loop -= 1;
        }
        self.g.patch_continue();
        if let Some(x) = incr {
            self.eval(s, x);
        }
        self.g.patch_loop_begin();
        if let Some(t) = test {
            self.eval(s, t);
        }
        self.g.loop_end();
        self.g.patch_break();
        None
    }

    pub(super) fn with_statement(&mut self, s: &mut Sema, n: NodeId, expr: NodeId, stmt: Option<NodeId>) -> Option<Value> {
        self.eval(s, expr);
        let b = s.cx.new_builder(BuilderKind::With, None);
        let act = s.cx.new_obj_built(b, None);
        self.fd(n).activation = Some(act);
        s.cx.push_scope(act);
        if let Some(last) = self.with_used_stack.last_mut() {
            *last = 1;
        }
        let save = s.cx.with_depth;
        s.cx.with_depth = s.cx.scopes.len() as i32 - 1;
        if let Some(st) = stmt {
            self.eval(s, st);
        }
        s.cx.with_depth = save;
        s.cx.pop_scope();
        None
    }

    pub(super) fn continue_statement(&mut self, s: &mut Sema, n: NodeId, id: Option<NodeId>) -> Option<Value> {
        let mut li = self.fnd.get(&n).map(|d| d.loop_index).unwrap_or(0);
        if let Some(i) = id {
            let v = self.eval(s, i);
            if let Some(Value::Ref(r)) = v {
                let lns = s.cx.st.loop_label_namespace;
                s.cx.set_ref_qualifier(r, Some(lns));
                let last = *s.cx.scopes.last().unwrap();
                s.cx.rm(r).base = Some(last);
                s.cx.rm(r).set_kind(K_GET);
                s.cx.ref_slot_kind(r, K_GET);
                li = s.cx.ref_slot_index(r, K_GET);
            }
            if self.inside_loop < 0 {
                li = -1;
            }
        } else if self.inside_loop > 0 {
            li = self.loop_index - 1;
        } else {
            li = -1;
        }
        self.fd(n).loop_index = li;
        if li < 0 {
            let p = self.pos(s, n);
            self.error(s, p, kError_ContinueHasNoTarget, &[]);
        }
        self.g.continue_(li);
        None
    }

    pub(super) fn break_statement(&mut self, s: &mut Sema, n: NodeId, id: Option<NodeId>) -> Option<Value> {
        let mut li = self.fnd.get(&n).map(|d| d.loop_index).unwrap_or(0);
        if let Some(i) = id {
            let v = self.eval(s, i);
            if let Some(Value::Ref(r)) = v {
                let lns = s.cx.st.label_namespace;
                s.cx.set_ref_qualifier(r, Some(lns));
                let last = *s.cx.scopes.last().unwrap();
                s.cx.rm(r).base = Some(last);
                s.cx.rm(r).set_kind(K_GET);
                s.cx.ref_slot_kind(r, K_GET);
                li = s.cx.ref_slot_index(r, K_GET);
            }
        } else if self.inside_loop > 0 || self.inside_switch > 0 {
            li = self.loop_index - 1;
        } else {
            li = -1;
        }
        self.fd(n).loop_index = li;
        if li < 0 {
            let p = self.pos(s, n);
            self.error(s, p, kError_BreakHasNoTarget, &[]);
        }
        self.g.break_(li);
        None
    }

    pub(super) fn return_statement(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        let tc = *self.this_contexts.last().unwrap();
        let p = self.pos(s, n);
        if tc == CINIT_THIS {
            self.error(s, p, kError_CannotReturnFromStaticInit, &[]);
        } else if tc == PACKAGE_THIS {
            self.error(s, p, kError_CannotReturnFromPackageInit, &[]);
        } else if tc == GLOBAL_THIS && s.cx.o(s.cx.scope()).builder.map(|b| s.cx.b(b).is_global()).unwrap_or(false) {
            self.error(s, p, kError_CannotReturnFromGlobalInit, &[]);
        }
        if let Some(e) = expr {
            self.eval(s, e);
        }
        self.g.return_();
        if self.super_context.last() == Some(&SUPER_STATEMENT) {
            *self.super_context.last_mut().unwrap() = SUPER_ERROR2;
        }
        None
    }

    pub(super) fn throw_statement(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        if let Some(e) = expr {
            self.eval(s, e);
        }
        // `isSynthetic()`: position 0 (the rethrow in a finally clause's default catch).
        if s.ast.pos(n) != 0 {
            self.g.throw();
        }
        if self.super_context.last() == Some(&SUPER_STATEMENT) {
            *self.super_context.last_mut().unwrap() = SUPER_ERROR2;
        }
        None
    }

    pub(super) fn try_statement(&mut self, s: &mut Sema, tryblock: NodeId, catchlist: Option<NodeId>, finallyblock: Option<NodeId>) -> Option<Value> {
        self.g.try_();
        self.eval(s, tryblock);
        if let Some(c) = catchlist {
            self.eval(s, c);
        }
        self.g.catch_clauses_end();
        if let Some(f) = finallyblock {
            self.eval(s, f);
        }
        self.g.finally_clause_end();
        None
    }

    pub(super) fn catch_clause(&mut self, s: &mut Sema, n: NodeId, parameter: Option<NodeId>, statements: Option<NodeId>) -> Option<Value> {
        let b = s.cx.new_builder(BuilderKind::Catch { has_parameter: false }, None);
        let nt = s.cx.no_type();
        let act = s.cx.new_obj_built(b, Some(nt));
        self.fd(n).activation = Some(act);
        s.cx.push_scope(act);
        if let Some(p) = parameter {
            if let BuilderKind::Catch { has_parameter } = &mut s.cx.bm(b).kind {
                *has_parameter = true;
            }
            self.eval(s, p);
            // ASC casts the parameter to ParameterNode.
            let Kind::Parameter { ty, .. } = *s.ast.kind(p) else {
                s.cx.abort = true;
                return None;
            };
            if let Some(tr) = s.nodes.get(p).and_then(|d| d.typeref) {
                s.nodes.d(n).typeref = Some(tr);
            }
            if let Some(t) = ty {
                self.flush_unresolved(UnresolvedSet::Rt);
                let v = self.eval(s, t);
                let tr = v.and_then(Value::as_ref);
                s.nodes.d(n).typeref = tr;
                if let Some(tr) = tr {
                    s.cx.rm(tr).set_type_annotation(true);
                }
                let obj = s.cx.scope();
                let is_act = s.cx.o(obj).builder.map(|b| s.cx.b(b).is_activation()).unwrap_or(false);
                self.flush_unresolved(if is_act { UnresolvedSet::Body } else { UnresolvedSet::Ce });
            }
        }
        self.g.catch();
        self.fd(n).block = None;
        self.check_feature(n);
        if let Some(st) = statements {
            self.eval(s, st);
            if let Some(last) = self.exceptions_used_stack.last_mut() {
                *last = 1;
            }
        }
        s.cx.pop_scope();
        None
    }
}
