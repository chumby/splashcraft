//! ConstantEvaluator: statements, `super`, imports, and the program.

use super::*;

impl ConstantEvaluator<'_> {
    pub(super) fn statement_list(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let mut i = 0;
        while i < s.ast.list_items(n).len() {
            if s.cx.abort {
                return None;
            }
            let item = s.ast.list_items(n)[i];
            if !self.doing_method {
                self.doing_method = true;
            }
            if !matches!(s.ast.kind(item), Kind::Null) {
                let terminal = self.fa.fnd.get(&item).and_then(|d| d.block).map(|b| self.fa.g.block(b).is_terminal).unwrap_or(false);
                if terminal {
                    // Unreachable code is dropped (variable definitions stay for their hoisted slots).
                    if !matches!(s.ast.kind(item), Kind::VariableDefinition { .. }) {
                        let e = s.ast.empty_statement();
                        s.ast.list_items_mut(n).unwrap()[i] = e;
                    }
                } else {
                    self.eval(s, item);
                }
            }
            i += 1;
        }
        Some(Value::Obj(s.cx.st.undefined_value))
    }

    /// `ExpressionStatementNode.getKillBits()`.
    fn es_kill_bits(&self, s: &Sema, n: NodeId, expr: NodeId) -> Option<BitSet> {
        let kb = self.kill_bits_any(s, expr);
        let gen_bits = self.fa.fnd.get(&n).and_then(|d| d.gen_bits.clone());
        match s.nodes.r(n).and_then(|r| s.cx.r(r).slot) {
            Some(sl) => {
                let db = s.cx.s(sl).def_bits.clone();
                if db.is_some() { or(&kb, &BitSet::xor(&db, &gen_bits)) } else { or(&kb, &gen_bits) }
            }
            None => kb,
        }
    }

    /// `Node.getKillBits()` for an expression (only set expressions have their own).
    fn kill_bits_any(&self, s: &Sema, n: NodeId) -> Option<BitSet> {
        match s.ast.kind(n) {
            Kind::Selector(Selector { kind: SelKind::Set { .. }, .. }) => {
                let gen_bits = self.fa.fnd.get(&n).and_then(|d| d.gen_bits.clone());
                match s.nodes.r(n).and_then(|r| s.cx.r(r).slot) {
                    Some(sl) => {
                        let db = s.cx.s(sl).def_bits.clone();
                        if db.is_some() { BitSet::xor(&db, &gen_bits) } else { gen_bits }
                    }
                    None => None,
                }
            }
            Kind::MemberExpression { selector, .. } => self.kill_bits_any(s, *selector),
            Kind::List { items } => items.last().and_then(|&l| self.kill_bits_any(s, l)),
            _ => None,
        }
    }

    pub(super) fn expression_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::ExpressionStatement { expr, .. } = *s.ast.kind(n) else { return None };
        let result = self.eval(s, expr);
        let mut ty = Some(match result {
            Some(v) => self.value_type(s, v),
            None => self.nt_ti(s),
        });
        let et = self.fa.fnd.get(&n).and_then(|d| d.expected_type);
        let eti = et.map(|t| s.cx.default_type_info(t));
        let ne = self.coerce(s, expr, &mut ty, eti, false, false);
        if let Kind::ExpressionStatement { expr, .. } = s.ast.kind_mut(n) {
            *expr = ne;
        }
        let gen_bits = self.fa.fnd.get(&n).and_then(|d| d.gen_bits.clone());
        let kb = self.es_kill_bits(s, n, ne);
        self.rch_bits = BitSet::reset_set(self.rch_bits.take(), &kb, &gen_bits);
        result
    }

    fn cond_coerce(&mut self, s: &mut Sema, e: NodeId) -> NodeId {
        let v = self.eval(s, e);
        let mut t = Some(match v {
            Some(v) => self.value_type(s, v),
            None => self.nt_ti(s),
        });
        let bt = s.cx.boolean_type();
        self.coerce_t_explicit(s, e, &mut t, bt)
    }

    pub(super) fn if_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::If { cond, then, els } = *s.ast.kind(n) else { return None };
        let (is_true, is_false) = self.fa.fnd.get(&n).map(|d| (d.is_true, d.is_false)).unwrap_or((false, false));
        if is_true {
            if let Some(t) = then {
                self.eval(s, t);
            }
        } else if is_false {
            if let Some(e) = els {
                self.eval(s, e);
            }
        } else {
            let nc = self.cond_coerce(s, cond);
            if let Kind::If { cond, .. } = s.ast.kind_mut(n) {
                *cond = nc;
            }
            if let Some(t) = then {
                self.eval(s, t);
            }
            if let Some(e) = els {
                self.eval(s, e);
            }
        }
        self.nt_proto(s)
    }

    pub(super) fn switch_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Switch { expr, statements } = *s.ast.kind(n) else { return None };
        let v = self.eval(s, expr);
        let mut t = Some(match v {
            Some(v) => self.value_type(s, v),
            None => self.nt_ti(s),
        });
        let nt = s.cx.no_type();
        let ne = self.coerce_t(s, expr, &mut t, Some(nt));
        if let Kind::Switch { expr, .. } = s.ast.kind_mut(n) {
            *expr = ne;
        }
        if let Some(st) = statements {
            self.eval(s, st);
        }
        self.nt_proto(s)
    }

    pub(super) fn do_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Do { stmt, expr } = *s.ast.kind(n) else { return None };
        let ne = self.cond_coerce(s, expr);
        if let Kind::Do { expr, .. } = s.ast.kind_mut(n) {
            *expr = ne;
        }
        if let Some(st) = stmt {
            self.eval(s, st);
        }
        self.nt_proto(s)
    }

    pub(super) fn while_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::While { expr, stmt } = *s.ast.kind(n) else { return None };
        if let Some(st) = stmt {
            self.eval(s, st);
        }
        let ne = self.cond_coerce(s, expr);
        if let Kind::While { expr, .. } = s.ast.kind_mut(n) {
            *expr = ne;
        }
        self.nt_proto(s)
    }

    pub(super) fn for_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::For { init, .. } = *s.ast.kind(n) else { return None };
        if let Some(mut i) = init {
            if s.ast.is_definition(i) {
                let es = self.fa.initializer_statement_pub(s, i);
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
            self.void_result(s, i);
        }
        let Kind::For { test, incr, stmt, .. } = *s.ast.kind(n) else { return None };
        if let Some(st) = stmt {
            self.eval(s, st);
        }
        if let Some(x) = incr {
            self.eval(s, x);
            self.void_result(s, x);
        }
        if let Some(t) = test {
            let nt = self.cond_coerce(s, t);
            if let Kind::For { test, .. } = s.ast.kind_mut(n) {
                *test = Some(nt);
            }
        }
        self.nt_proto(s)
    }

    pub(super) fn with_statement(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::With { expr, stmt } = *s.ast.kind(n) else { return None };
        self.eval(s, expr);
        if let Some(st) = stmt {
            let act = self.fa.fnd.get(&n).and_then(|d| d.activation);
            if let Some(a) = act {
                s.cx.push_scope(a);
            }
            let saved = self.in_with;
            self.in_with = true;
            let save_depth = s.cx.with_depth;
            s.cx.with_depth = s.cx.scopes.len() as i32 - 1;
            self.eval(s, st);
            self.in_with = saved;
            s.cx.with_depth = save_depth;
            if act.is_some() {
                s.cx.pop_scope();
            }
        }
        self.nt_proto(s)
    }

    pub(super) fn return_statement(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        let vt = s.cx.void_type();
        let nt = s.cx.no_type();
        let p = self.pos(s, n);
        let rt_tv = s.cx.ti(self.return_type).ty;
        if let Some(e) = expr {
            let v = self.eval(s, e);
            let mut ty = v.map(|v| self.value_type(s, v));
            if rt_tv == Some(vt) {
                if ty.is_none() || ty.map(|t| s.cx.ti(t).ty) != Some(Some(vt)) {
                    self.error(s, p, kError_ReturnTypeMustBeUndefined, &[]);
                } else {
                    return self.proto_of_type(s, vt);
                }
            } else if ty.map(|t| s.cx.ti(t).ty) == Some(Some(vt)) && rt_tv != Some(nt) && s.ast.pos(n) == 0 && s.cx.use_static_semantics {
                self.error(s, p, kError_MustReturnValue, &[]);
            } else {
                let rt = self.return_type;
                let ne = self.coerce(s, e, &mut ty, Some(rt), false, false);
                if let Kind::Return { expr, .. } = s.ast.kind_mut(n) {
                    *expr = Some(ne);
                }
            }
        } else if s.cx.use_static_semantics && rt_tv != Some(vt) && rt_tv != Some(nt) {
            self.error(s, p, kError_MustReturnValue, &[]);
        }
        let rt = self.return_type;
        self.ti_proto(s, rt)
    }

    pub(super) fn super_expression(&mut self, s: &mut Sema, expr: Option<NodeId>) -> Option<Value> {
        let mut this_value = None;
        match expr {
            Some(e) => {
                if let Some(Value::Obj(t)) = self.eval(s, e)
                    && s.cx.is_type(t)
                {
                    this_value = Some(t);
                }
            }
            None => {
                let depth = s.cx.scopes.len() as i32 - 1;
                if let Some(v) = s.cx.scope_at(depth - 2)
                    && s.cx.is_type(v)
                {
                    this_value = Some(v);
                }
            }
        }
        if let Some(t) = this_value
            && let Some(b) = s.cx.td(t).baseclass
        {
            return self.proto_of_type(s, b);
        }
        Some(Value::Obj(s.cx.st.object_prototype))
    }

    pub(super) fn super_statement(&mut self, s: &mut Sema, n: NodeId, call: NodeId) -> Option<Value> {
        let mut slot = None;
        if let Some(baseobj) = self.super_baseobj(n) {
            let pns = s.cx.public_namespace();
            let c = s.cx.intern("$construct");
            let r = s.cx.new_ref(Some(baseobj), c, Some(pns), K_GET);
            slot = s.cx.ref_slot_kind(r, K_EMPTY);
            s.cx.ref_type_kind(r, K_EMPTY);
            if let Some(sl) = slot {
                let empty_types = s.cx.s(sl).types.as_ref().map(|t| t.is_empty()).unwrap_or(true);
                let empty_styles = s.cx.s(sl).decl_styles().map(|d| d.is_empty()).unwrap_or(true);
                if empty_types && empty_styles {
                    s.cx.sm(sl).add_decl_style(PARAM_VOID);
                    let vt = s.cx.void_type();
                    let vti = s.cx.default_type_info(vt);
                    s.cx.sm(sl).add_type(vti);
                }
            }
        }
        let args = match s.ast.kind(call) {
            Kind::Selector(Selector { kind: SelKind::Call { args, .. }, .. }) => *args,
            Kind::MemberExpression { selector, .. } => match s.ast.kind(*selector) {
                Kind::Selector(Selector { kind: SelKind::Call { args, .. }, .. }) => *args,
                _ => None,
            },
            _ => None,
        };
        match args {
            Some(a) => {
                if let Some(sl) = slot {
                    let types = s.cx.s(sl).types.clone();
                    let styles = s.cx.s(sl).decl_styles().cloned();
                    let d = self.cd(a);
                    d.expected_types = types;
                    d.decl_styles = styles;
                }
                self.eval(s, a);
            }
            None => {
                if s.cx.use_static_semantics
                    && let Some(sl) = slot
                    && let Some(ds) = s.cx.s(sl).decl_styles().cloned()
                    && !ds.is_empty()
                    && ds[0] == PARAM_REQUIRED
                {
                    let mut expected = ds.len();
                    while expected > 0 {
                        if ds[expected - 1] == PARAM_REQUIRED {
                            break;
                        }
                        expected -= 1;
                    }
                    let p = self.pos(s, n);
                    self.error(s, p, kError_WrongNumberOfArguments, &[&expected.to_string()]);
                }
            }
        }
        Some(Value::Obj(s.cx.st.undefined_value))
    }

    /// `SuperStatementNode.baseobj`, which FlowAnalyzer sets inside a constructor: the base
    /// class prototype (or `*`'s) of the class being defined.
    fn super_baseobj(&self, n: NodeId) -> Option<ObjId> {
        if let Some(b) = self.cnd.get(&n).and_then(|d| d.baseobj) {
            return Some(b);
        }
        self.fa.super_baseobj.get(&n).copied()
    }

    pub(super) fn import_directive(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::ImportDirective { name, .. } = *s.ast.kind(n) else { return None };
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        if s.cx.use_static_semantics
            && let Kind::PackageName { id: Some(id), .. } = *s.ast.kind(name)
            && let Kind::PackageIdentifiers { list, is_definition } = s.ast.kind(id).clone()
        {
            let pn = if is_definition { list.len().saturating_sub(1) } else { list.len() };
            let package_name = list[..pn].iter().map(|&i| s.ast.ident_name(i).unwrap_or("").to_string()).collect::<Vec<_>>().join(".");
            let def_name = if is_definition {
                let l = s.ast.ident_name(*list.last().unwrap()).unwrap_or("");
                if l == "*" { String::new() } else { l.to_string() }
            } else {
                String::new()
            };
            let np = self.pos(s, name);
            let psym = s.cx.intern(&package_name);
            if !def_name.is_empty() {
                let import_name = if package_name.is_empty() { def_name.clone() } else { format!("{package_name}:{def_name}") };
                let isym = s.cx.intern(&import_name);
                if !s.cx.is_valid_import(isym) {
                    let ns = s.cx.get_namespace(psym, NS_PUBLIC);
                    let ds = s.cx.intern(&def_name);
                    let r = s.cx.new_ref_vec(None, ds, vec![ns], K_GET);
                    if s.cx.ref_slot_kind(r, K_GET).is_none() {
                        self.error(s, np, kError_DefinitionNotFound, &[&import_name]);
                    } else {
                        s.cx.add_valid_import(isym);
                    }
                }
            } else {
                let ns = s.cx.get_namespace(psym, NS_PUBLIC);
                if !s.cx.o(ns).is_package() {
                    self.error(s, np, kError_DefinitionNotFound, &[&package_name]);
                }
            }
        }
        s.cx.cur = saved;
        Some(Value::Obj(s.cx.st.undefined_value))
    }

    pub(super) fn program(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Program { statements, .. } = *s.ast.kind(n) else { return None };
        self.super_context.push(SUPER_ERROR);
        let imports = s.nodes.program(n).imports.clone();
        if let Some(&first) = imports.first()
            && let Kind::Import { program, .. } = *s.ast.kind(first)
        {
            self.eval(s, program);
        }
        if !self.type_info_preprocessing_complete {
            let node_cx = s.nodes.get(n).and_then(|d| d.cx).unwrap_or(s.cx.cur);
            let saved = s.cx.cur;
            s.cx.cur = node_cx;
            let ast = &s.ast;
            let pos_of = |x: NodeId| ast.pos(x) as i32;
            s.cx.process_unresolved_namespaces(&pos_of);
            s.cx.cur = saved;
            let items = s.ast.list_items(statements).to_vec();
            self.preprocess_list(s, &items, false);
        }
        self.doing_method = false;
        self.doing_class = false;
        let pd = s.nodes.program(n).clone();
        for f in pd.fexprs {
            self.eval(s, f);
        }
        for c in pd.clsdefs {
            self.eval(s, c);
        }
        self.this_contexts.push(GLOBAL_THIS);
        self.eval(s, statements);
        self.doing_method = false;
        self.super_context.pop();
        self.this_contexts.pop();
        None
    }
}

/// `BitSet.or(a, b)` (returns one of its arguments when the other is empty).
fn or(a: &Option<BitSet>, b: &Option<BitSet>) -> Option<BitSet> {
    if BitSet::is_empty(a) {
        return b.clone();
    }
    if BitSet::is_empty(b) {
        return a.clone();
    }
    let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
    let minlen = a.0.len().min(b.0.len());
    let maxlen = a.0.len().max(b.0.len());
    let mut t = vec![0u64; maxlen];
    for (i, x) in t.iter_mut().enumerate().take(minlen) {
        *x = a.0[i] | b.0[i];
    }
    if a.0.len() > minlen {
        t[minlen..a.0.len()].copy_from_slice(&a.0[minlen..]);
    } else if b.0.len() > minlen {
        t[minlen..b.0.len()].copy_from_slice(&b.0[minlen..]);
    }
    Some(BitSet(t))
}
