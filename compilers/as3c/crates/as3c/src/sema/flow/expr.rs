//! FlowAnalyzer: expressions.

use super::*;

impl FlowAnalyzer {
    /// `IdentifierNode`.
    pub(super) fn identifier(&mut self, s: &mut Sema, n: NodeId, name: &str, attr: bool) -> Option<Value> {
        // Parser.generateAs3UseDirective: the identifier of the inserted `use namespace AS3`
        // comes with a reference qualified by ctx.AS3Namespace() (the public namespace).
        if s.nodes.r(n).is_none() && s.ast.as3_identifiers.contains(&n) {
            let sym = s.cx.intern("AS3");
            let ns = s.cx.as3_namespace();
            let r = s.cx.new_ref(None, sym, Some(ns), K_GET);
            s.cx.rm(r).set_is_attribute_identifier(false);
            s.nodes.d(n).r = Some(r);
        }
        if s.nodes.r(n).is_none() {
            let mut namespaces = *self.usednamespaces_sets.last().unwrap();
            let importednames = *self.importednames_sets.last().unwrap();
            let name16: Vec<u16> = name.encode_utf16().collect();
            if let Some(nss) = self.mn_get(importednames, &name16) {
                let mut v = s.cx.nsl(namespaces).to_vec();
                v.extend_from_slice(s.cx.nsl(nss));
                namespaces = s.cx.new_nss(v);
            }
            let sym = s.cx.intern(name);
            let r = s.cx.new_ref_nss(None, sym, namespaces, K_GET);
            s.cx.rm(r).set_is_attribute_identifier(attr);
            s.cx.rm(r).src_position = self.pos(s, n);
            s.nodes.d(n).r = Some(r);
        }
        s.nodes.r(n).map(Value::Ref)
    }

    /// `QualifiedIdentifierNode` and the identifier part of `QualifiedExpressionNode`.
    pub(super) fn qualified_identifier(
        &mut self,
        s: &mut Sema,
        n: NodeId,
        qualifier: Option<NodeId>,
        name: &str,
        attr: bool,
        is_qe: bool,
    ) -> Option<Value> {
        if s.nodes.r(n).is_some() {
            return s.nodes.r(n).map(Value::Ref);
        }
        let mut ns: Option<ObjId> = None;
        let mut nss: Option<Vec<ObjId>> = None;
        match qualifier {
            Some(q) => {
                if let Kind::AttributeList { .. } = s.ast.kind(q) {
                    let attr_nss = s.nodes.get(q).and_then(|d| d.attrs.as_ref()).map(|a| a.namespaces.clone()).unwrap_or_default();
                    if !attr_nss.is_empty() {
                        ns = Some(attr_nss[0]);
                    } else {
                        let p = self.pos(s, n);
                        self.internal_error_at(s, p, "internal error: invalid qualifier in QualifiedIdentifierNode");
                        ns = Some(s.cx.public_namespace());
                    }
                } else {
                    let mut r: Option<Value> = None;
                    if let Kind::MemberExpression { selector, .. } = *s.ast.kind(q) {
                        if self.selector_is_any(s, selector) {
                            r = Some(Value::Obj(s.cx.any_namespace()));
                        } else {
                            let id = self.selector_identifier(s, selector);
                            let id_name = id.and_then(|i| s.ast.ident_name(i).map(|x| x.to_string()));
                            match id_name.as_deref() {
                                Some("internal") => ns = self.default_namespaces.last().copied(),
                                Some("private") => {
                                    if self.private_namespaces.is_empty() {
                                        let p = self.pos(s, q);
                                        self.error(s, p, kError_InvalidPrivate, &[]);
                                    } else {
                                        ns = self.private_namespaces.last().copied();
                                    }
                                }
                                Some("protected") => {
                                    if self.static_protected_namespaces.is_empty() {
                                        let p = self.pos(s, q);
                                        self.error(s, p, kError_InvalidProtected, &[]);
                                    } else {
                                        let mut v = vec![*self.static_protected_namespaces.last().unwrap()];
                                        if !self.protected_namespaces.is_empty() {
                                            let used = *self.usednamespaces_sets.last().unwrap();
                                            for &x in s.cx.nsl(used) {
                                                if s.cx.o(x).ns_kind() == NS_PROTECTED {
                                                    v.push(x);
                                                }
                                            }
                                        }
                                        nss = Some(v);
                                    }
                                }
                                Some("public") => ns = self.public_namespaces.last().copied(),
                                _ => {
                                    self.flush_unresolved(UnresolvedSet::Rt);
                                    self.eval(s, q);
                                    r = s.nodes.r(q).map(Value::Ref);
                                    self.flush_unresolved(UnresolvedSet::Ns);
                                }
                            }
                        }
                    }
                    if let Kind::LiteralString { value, .. } = s.ast.kind(q).clone() {
                        let v = s.cx.strs.intern16(value.units());
                        ns = Some(s.cx.get_namespace(v, NS_PUBLIC));
                    } else if let Some(rv) = r {
                        let value = self.value_of(s, Some(rv));
                        match value {
                            Some(Value::Obj(o)) => ns = Some(o),
                            _ => return None,
                        }
                    } else if ns.is_none() && nss.is_none() {
                        let p = self.pos(s, q);
                        self.error(s, p, kError_UndefinedNamespace, &[]);
                    }
                }
            }
            None => ns = self.default_namespaces.last().copied(),
        }
        if !name.is_empty() {
            let sym = s.cx.intern(name);
            let r = match nss {
                Some(v) => s.cx.new_ref_vec(None, sym, v, K_GET),
                None => s.cx.new_ref(None, sym, ns, K_GET),
            };
            s.cx.rm(r).set_is_attribute_identifier(attr);
            s.cx.rm(r).src_position = self.pos(s, n);
            s.nodes.d(n).r = Some(r);
        } else if is_qe {
            let list = match ns {
                Some(x) => Some(s.cx.new_nss(vec![x])),
                None => nss.map(|v| s.cx.new_nss(v)),
            };
            self.fd(n).qe_nss = list;
        }
        s.nodes.r(n).map(Value::Ref)
    }

    /// `SelectorNode.isAny()` for the selectors that override it.
    pub(super) fn selector_is_any(&self, s: &Sema, sel: NodeId) -> bool {
        match s.ast.kind(sel) {
            Kind::Selector(x) => match (&x.kind, x.expr) {
                (SelKind::Get | SelKind::Call { .. } | SelKind::Delete { .. } | SelKind::Increment { .. }, Some(e)) => {
                    matches!(s.ast.kind(e), Kind::Identifier { any: true, .. } | Kind::QualifiedIdentifier { any: true, .. })
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// `SelectorNode.getIdentifier()`.
    pub(super) fn selector_identifier(&self, s: &Sema, sel: NodeId) -> Option<NodeId> {
        let e = s.ast.selector(sel)?.expr?;
        if s.ast.is_identifier(e) { Some(e) } else { None }
    }

    fn ident_is_attr(&self, s: &Sema, e: Option<NodeId>) -> bool {
        match e.map(|e| s.ast.kind(e)) {
            Some(Kind::Identifier { attr, .. }) | Some(Kind::QualifiedIdentifier { attr, .. }) | Some(Kind::QualifiedExpression { attr, .. }) => {
                *attr
            }
            _ => false,
        }
    }

    pub(super) fn this_expression(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        self.g.add_stmt_to_block();
        match *self.this_contexts.last().unwrap() {
            ERROR_THIS | CINIT_THIS | PACKAGE_THIS => {
                let p = self.pos(s, n);
                self.error(s, p, kError_ThisUsedInStaticFunction, &[]);
            }
            INIT_THIS => {
                let p = self.pos(s, n);
                self.error(s, p, kError_ThisUsedInInitializer, &[]);
            }
            _ => {}
        }
        None
    }

    pub(super) fn member_expression(&mut self, s: &mut Sema, n: NodeId, base: Option<NodeId>, selector: NodeId) -> Option<Value> {
        if base.is_none() {
            let value = self.eval(s, selector);
            let r = value.and_then(Value::as_ref);
            s.nodes.d(n).r = r;
            if let Some(r) = r {
                let k = if s.cx.r(r).kind() == K_SET { K_SET } else { K_GET };
                let slot = s.cx.ref_slot_kind(r, k);
                s.cx.rm(r).slot = None;
                if slot.is_none() {
                    self.unresolved_add(r);
                }
            }
        }
        if let Some(b) = base {
            let v = self.eval(s, b);
            let v = self.value_of(s, v);
            let bobj = v.and_then(Value::obj);
            let undefined = s.cx.st.undefined_value;
            self.fd(selector).selector_base = Some(bobj.unwrap_or(undefined));
            let v = self.eval(s, selector);
            let r = v.and_then(Value::as_ref);
            s.nodes.d(n).r = r;
            if let Some(r) = r
                && bobj.is_some()
                && bobj == s.cx.global_scope()
            {
                s.cx.rm(r).set_scope_index(0);
                if let Kind::MemberExpression { base, .. } = s.ast.kind_mut(n) {
                    *base = None;
                }
            }
        }
        let is_get_or_apply = matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Get | SelKind::ApplyType { .. }, .. }));
        let val = if is_get_or_apply { s.nodes.r(n).map(Value::Ref) } else { None };
        let cur_base = match s.ast.kind(n) {
            Kind::MemberExpression { base, .. } => *base,
            _ => None,
        };
        if let Some(b) = cur_base
            && matches!(s.ast.kind(b), Kind::Super { .. })
        {
            let r = s.nodes.r(n);
            self.adjust_protected_namespace(s, r);
        }
        val
    }

    /// `adjustProtectedNamespace`: for `super.x`, look in the base class's protected namespace.
    pub(super) fn adjust_protected_namespace(&mut self, s: &mut Sema, r: Option<RefId>) {
        let Some(r) = r else { return };
        let Some(cb) = self.class_builder_on_scope_chain(s) else {
            return;
        };
        let (prot, base) = match &s.cx.b(cb).kind {
            super::super::builder::BuilderKind::Class { protected_namespace, basebui, .. } => (*protected_namespace, *basebui),
            _ => return,
        };
        let Some(base) = base else { return };
        let base_prot = match &s.cx.b(base).kind {
            super::super::builder::BuilderKind::Class { protected_namespace, .. } => *protected_namespace,
            _ => None,
        };
        let nss = s.cx.ref_namespaces(r).to_vec();
        if let Some(p) = prot
            && nss.contains(&p)
        {
            let mut v = nss.clone();
            if let Some(i) = v.iter().position(|&x| x == p) {
                v.remove(i);
            }
            if let Some(bp) = base_prot {
                v.push(bp);
            }
            let id = s.cx.intern_nss_vec(v);
            s.cx.rm(r).namespaces = id;
        }
    }

    /// `classBuilderOnScopeChain`.
    pub(super) fn class_builder_on_scope_chain(&self, s: &Sema) -> Option<BuiId> {
        for &scope in s.cx.scopes.iter().rev() {
            if let Some(b) = s.cx.o(scope).builder
                && s.cx.b(b).is_class()
            {
                return Some(b);
            }
        }
        None
    }

    pub(super) fn apply_type_expr(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, type_args: Option<NodeId>) -> Option<Value> {
        if let Some(r) = s.nodes.r(n) {
            return Some(Value::Ref(r));
        }
        self.g.add_stmt_to_block();
        if let Some(t) = type_args {
            self.eval(s, t);
        }
        let value = match expr {
            Some(e) => self.eval(s, e),
            None => None,
        };
        if expr
            .map(|e| matches!(s.ast.kind(e), Kind::Identifier { .. } | Kind::QualifiedIdentifier { .. } | Kind::QualifiedExpression { .. }))
            .unwrap_or(false)
        {
            let mut r = value.and_then(Value::as_ref);
            if let Some(t) = type_args {
                let values = s.nodes.get(t).map(|d| d.values.clone()).unwrap_or_default();
                let typerefs: Vec<RefId> = values.iter().filter_map(|v| v.and_then(Value::as_ref)).collect();
                if typerefs.len() != values.len() {
                    r = None;
                }
                if let Some(rr) = r
                    && let Some(&first) = typerefs.first()
                {
                    s.cx.add_type_param(rr, first);
                }
            }
            s.nodes.d(n).r = r;
        } else {
            s.nodes.d(n).r = None;
        }
        s.nodes.r(n).map(Value::Ref)
    }

    pub(super) fn call_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, args: Option<NodeId>) -> Option<Value> {
        if let Some(r) = s.nodes.r(n) {
            return Some(Value::Ref(r));
        }
        self.allocate_temp();
        self.g.add_stmt_to_block();
        if let Some(a) = args {
            self.eval(s, a);
        }
        let value = match expr {
            Some(e) => self.eval(s, e),
            None => {
                s.cx.abort = true;
                None
            }
        };
        let is_ident = expr.map(|e| s.ast.is_identifier(e)).unwrap_or(false);
        let r = if is_ident { value.and_then(Value::as_ref) } else { None };
        s.nodes.d(n).r = r;
        // The Vector$object rewrite needs a TypeIdentifierNode, which this parser never makes.
        if self.ident_is_attr(s, expr) {
            let p = self.pos(s, n) - 2;
            self.error(s, p, kError_AttributesAreNotCallable, &[]);
        }
        if let Some(r) = r {
            let b = self.fnd.get(&n).and_then(|d| d.selector_base);
            s.cx.rm(r).base = b;
        }
        self.free_temp();
        r.map(Value::Ref)
    }

    pub(super) fn invoke(&mut self, s: &mut Sema, n: NodeId, name: &str, args: Option<NodeId>) -> Option<Value> {
        self.g.add_stmt_to_block();
        let sym = s.cx.intern(name);
        let pns = s.cx.public_namespace();
        let r = s.cx.new_ref(None, sym, Some(pns), K_GET);
        s.cx.rm(r).set_kind(K_EMPTY);
        let b = self.fnd.get(&n).and_then(|d| d.selector_base);
        s.cx.rm(r).base = b;
        s.cx.rm(r).src_position = self.pos(s, n);
        s.nodes.d(n).r = Some(r);
        if let Some(a) = args {
            self.eval(s, a);
        }
        None
    }

    pub(super) fn set_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, args: Option<NodeId>) -> Option<Value> {
        self.g.add_stmt_to_block();
        self.allocate_temp();
        let value = match expr {
            Some(e) => self.eval(s, e),
            None => {
                s.cx.abort = true;
                None
            }
        };
        let r = value.and_then(Value::as_ref);
        s.nodes.d(n).r = r;
        let base = self.fnd.get(&n).and_then(|d| d.selector_base);
        if let Some(r) = r {
            if base.is_some() {
                s.cx.rm(r).base = base;
            }
            if s.cx.with_depth == -1 {
                s.cx.ref_slot_kind(r, K_SET);
                let gb = self.g.new_def(n);
                self.fd(n).gen_bits = gb;
            }
        }
        match args {
            Some(a) => {
                self.eval(s, a);
            }
            None => s.cx.abort = true,
        }
        if let Some(r) = r
            && s.cx.with_depth == -1
        {
            s.cx.rm(r).base = base;
            let slot = s.cx.ref_slot_kind(r, K_GET);
            s.cx.rm(r).set_kind(K_SET);
            if let Some(sl) = slot {
                let gb = self.fnd.get(&n).and_then(|d| d.gen_bits.clone());
                s.cx.sm(sl).add_def_bits(&gb);
            }
        }
        self.free_temp();
        r.map(Value::Ref)
    }

    pub(super) fn delete_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        self.g.add_stmt_to_block();
        let v = match expr {
            Some(e) => self.eval(s, e),
            None => None,
        };
        let r = v.and_then(Value::as_ref);
        s.nodes.d(n).r = r;
        if let Some(r) = r {
            let b = self.fnd.get(&n).and_then(|d| d.selector_base);
            s.cx.rm(r).base = b;
            s.cx.rm(r).set_kind(K_GET);
        }
        r.map(Value::Ref)
    }

    pub(super) fn get_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        self.g.add_stmt_to_block();
        let v = match expr {
            Some(e) => self.eval(s, e),
            None => {
                s.cx.abort = true;
                None
            }
        };
        let r = v.and_then(Value::as_ref);
        s.nodes.d(n).r = r;
        let base = self.fnd.get(&n).and_then(|d| d.selector_base);
        if let Some(r) = r
            && base.is_some()
        {
            s.cx.rm(r).base = base;
            s.cx.rm(r).set_kind(K_GET);
        }
        r.map(Value::Ref)
    }

    pub(super) fn increment(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        self.allocate_temp();
        self.allocate_temp();
        self.allocate_temp();
        let nu = self.number_usage_stack.last().copied();
        self.fd(n).number_usage = nu;
        self.g.add_stmt_to_block();
        let v = match expr {
            Some(e) => self.eval(s, e),
            None => None,
        };
        let r = v.and_then(Value::as_ref);
        s.nodes.d(n).r = r;
        if let Some(r) = r {
            let b = self.fnd.get(&n).and_then(|d| d.selector_base);
            s.cx.rm(r).base = b;
            s.cx.ref_slot_kind(r, K_GET);
        }
        self.free_temp();
        self.free_temp();
        self.free_temp();
        r.map(Value::Ref)
    }

    pub(super) fn literal_field(&mut self, s: &mut Sema, n: NodeId, name: NodeId, value: NodeId) -> Option<Value> {
        self.allocate_temp();
        self.g.add_stmt_to_block();
        if let Kind::Identifier { name: nm, .. } = s.ast.kind(name).clone() {
            let sym = s.cx.intern(&nm);
            let empty = s.cx.new_nss(Vec::new());
            let r = s.cx.new_ref_nss(None, sym, empty, K_GET);
            s.cx.rm(r).set_is_attribute_identifier(false);
            s.cx.rm(r).src_position = self.pos(s, n);
            s.nodes.d(n).r = Some(r);
        } else {
            let v = self.eval(s, name);
            s.nodes.d(n).r = v.and_then(Value::as_ref);
        }
        self.eval(s, value);
        self.free_temp();
        s.nodes.r(n).map(Value::Ref)
    }

    pub(super) fn conditional(&mut self, s: &mut Sema, cond: NodeId, then: NodeId, els: NodeId) -> Option<Value> {
        self.eval(s, cond);
        self.g.if_();
        self.eval(s, then);
        self.g.else_();
        self.g.patch_if();
        self.eval(s, els);
        self.g.patch_else();
        None
    }

    pub(super) fn list(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let items = s.ast.list_items(n).to_vec();
        let mut val = None;
        for item in items {
            val = self.eval(s, item);
            s.nodes.d(n).values.push(val);
        }
        val
    }

    pub(super) fn binary(&mut self, s: &mut Sema, n: NodeId, lhs: NodeId, rhs: NodeId) -> Option<Value> {
        self.g.add_stmt_to_block();
        self.eval(s, lhs);
        self.eval(s, rhs);
        let nu = self.number_usage_stack.last().copied();
        self.fd(n).number_usage = nu;
        None
    }

    pub(super) fn unary(&mut self, s: &mut Sema, n: NodeId, expr: NodeId) -> Option<Value> {
        self.g.add_stmt_to_block();
        self.eval(s, expr);
        let nu = self.number_usage_stack.last().copied();
        self.fd(n).number_usage = nu;
        None
    }

    pub(super) fn literal_boolean(&mut self, s: &mut Sema, b: bool) -> Option<Value> {
        self.g.add_stmt_to_block();
        Some(Value::Obj(if b { s.cx.boolean_true() } else { s.cx.boolean_false() }))
    }

    pub(super) fn literal_number(&mut self, n: NodeId) -> Option<Value> {
        let nu = self.number_usage_stack.last().copied();
        self.fd(n).number_usage = nu;
        self.g.add_stmt_to_block();
        None
    }

    pub(super) fn literal_simple(&mut self) -> Option<Value> {
        self.g.add_stmt_to_block();
        None
    }
}
