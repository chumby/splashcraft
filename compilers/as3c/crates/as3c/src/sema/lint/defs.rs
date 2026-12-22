//! LintEvaluator: statements, definitions, classes and the program.

use super::*;

impl LintEvaluator<'_> {
    /// `getPrintableName()` of a scope: a type's simple name, otherwise Java's `Object.toString()`.
    fn printable_name(&self, s: &Sema, o: ObjId) -> String {
        if s.cx.is_type(o) { self.simple_name(s, o) } else { OBJECT_TO_STRING.to_string() }
    }

    fn scope_is_activation(&self, s: &Sema, i: i32) -> bool {
        s.cx.scope_at(i).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).is_activation()).unwrap_or(false)
    }

    /// `attrs.hasUserNamespace() || hasPrivate || hasPublic || hasProtected || hasInternal`.
    fn has_access_attr(&self, s: &Sema, attrs: Option<NodeId>) -> bool {
        let Some(a) = attrs else { return false };
        match s.nodes.get(a).and_then(|d| d.attrs.as_deref()) {
            Some(ad) => ad.user_namespace.is_some() || ad.has_private || ad.has_public || ad.has_protected || ad.has_internal,
            None => false,
        }
    }

    fn is_empty_body(&self, s: &Sema, n: Option<NodeId>) -> bool {
        match n.map(|n| s.ast.kind(n)) {
            Some(Kind::StatementList { items, .. }) => items.len() == 1 && matches!(s.ast.kind(items[0]), Kind::EmptyStatement),
            _ => false,
        }
    }

    pub(super) fn statement_list(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let mut result = None;
        let mut i = 0;
        while i < s.ast.list_items(n).len() {
            if s.cx.abort {
                return None;
            }
            let item = s.ast.list_items(n)[i];
            i += 1;
            if !self.doing_method {
                self.doing_method = true;
            }
            if matches!(s.ast.kind(item), Kind::Null) {
                continue;
            }
            result = self.eval(s, item);
            let ft = s.cx.function_type();
            if result == Some(ft)
                && let Kind::ExpressionStatement { expr, .. } = *s.ast.kind(item)
                && let Kind::List { items } = s.ast.kind(expr)
                && items.len() == 1
                && let Kind::MemberExpression { selector, .. } = *s.ast.kind(items[0])
                && matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Get, .. }))
            {
                let p = self.pos(s, item);
                let vt = s.cx.void_type();
                let vn = self.type_string(s, vt);
                self.warn2(s, p, kWarning_UnlikelyFunctionValue, &vn, "the function");
            }
        }
        result
    }

    pub(super) fn if_statement(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::If { cond, then, els } = *s.ast.kind(n) else { return None };
        if !self.first_pass
            && let Kind::List { items } = s.ast.kind(cond)
            && items.len() == 1
            && let Kind::Coerce { expr, .. } = *s.ast.kind(items[0])
            && let Kind::MemberExpression { selector, .. } = *s.ast.kind(expr)
            && matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Set { .. }, .. }))
        {
            let p = self.gpos(s, n);
            self.warn(s, p, kWarning_AssignmentWithinConditional);
        }
        self.eval(s, cond);
        if let Some(t) = then {
            if !self.first_pass && self.is_empty_body(s, Some(t)) {
                let p = self.gpos(s, n);
                self.warn(s, p, kWarning_UnexpectedEmptyStatement);
            }
            self.eval(s, t);
        }
        if let Some(e) = els {
            self.eval(s, e);
        }
        None
    }

    pub(super) fn while_statement(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::While { expr, stmt } = *s.ast.kind(n) else { return None };
        if let Some(st) = stmt {
            if !self.first_pass && self.is_empty_body(s, Some(st)) {
                let p = self.gpos(s, n);
                self.warn(s, p, kWarning_UnexpectedEmptyStatement);
            }
            self.eval(s, st);
        }
        self.eval(s, expr);
        None
    }

    pub(super) fn for_statement(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::For { init, test, incr, stmt, is_forin } = *s.ast.kind(n) else { return None };
        if is_forin && !self.first_pass {
            let p = self.gpos(s, n);
            self.warn(s, p, kWarning_ForVarInChanges);
        }
        if let Some(i) = init {
            self.eval(s, i);
        }
        if let Some(x) = incr {
            self.eval(s, x);
        }
        if let Some(t) = test {
            self.eval(s, t);
        }
        if let Some(st) = stmt {
            if !self.first_pass && self.is_empty_body(s, Some(st)) {
                let p = self.gpos(s, n);
                self.warn(s, p, kWarning_UnexpectedEmptyStatement);
            }
            self.eval(s, st);
        }
        None
    }

    pub(super) fn with_statement(&mut self, s: &mut Sema, n: NodeId) -> LV {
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
            s.cx.with_depth = save_depth;
            self.in_with = saved;
            if act.is_some() {
                s.cx.pop_scope();
            }
        }
        None
    }

    /// `checkReturnStatementType`.
    fn check_return_type(&mut self, s: &mut Sema, item: NodeId, return_type: LV) {
        let ft = s.cx.function_type();
        let ut = s.cx.uint_type();
        let bo = s.cx.boolean_type();
        let nt = s.cx.no_type();
        let ot = s.cx.object_type();
        let ert = self.expected_return_type;
        if return_type == Some(ft) {
            if matches!(s.ast.kind(item), Kind::MemberExpression { .. }) {
                let Some(r) = s.nodes.r(item) else {
                    s.cx.abort = true;
                    return;
                };
                let Some(e) = ert else {
                    s.cx.abort = true;
                    return;
                };
                let p = self.pos(s, item);
                let en = self.type_string(s, e);
                let name = self.name_of(s, r);
                self.warn2(s, p, kWarning_UnlikelyFunctionValue, &en, &name);
            }
        } else if ert == Some(ut) {
            if matches!(s.ast.kind(item), Kind::LiteralNumber(_)) && self.literal_value(s, item).map(|v| v < 0.0).unwrap_or(false) {
                let p = self.pos(s, item);
                self.warn(s, p, kWarning_NegativeUintLiteral);
            }
        } else if ert == Some(bo)
            && let Some(rt) = self.as_tv(s, return_type)
            && rt != nt
            && rt != ot
        {
            let p = self.gpos(s, item);
            let rn = self.type_string(s, rt);
            self.warn1(s, p, kWarning_BadBoolAssignment, &rn);
        } else if let Some(e) = ert
            && (s.cx.is_numeric_type(e) || e == bo)
            && matches!(s.ast.kind(item), Kind::LiteralNull)
        {
            let p = self.gpos(s, item);
            let en = self.type_string(s, e);
            self.warn1(s, p, kWarning_BadNullAssignment, &en);
        }
    }

    /// `LiteralNumberNode.numericValue.doubleValue()`.
    pub(super) fn literal_value(&self, s: &Sema, n: NodeId) -> Option<f64> {
        self.cd(n).and_then(|d| d.numeric_value).or_else(|| s.nodes.get(n).and_then(|d| d.numeric_value)).map(|v| v.double_value())
    }

    pub(super) fn return_statement(&mut self, s: &mut Sema, expr: Option<NodeId>) -> LV {
        let e = expr?;
        let return_type = self.eval(s, e);
        let vt = s.cx.void_type();
        if return_type != Some(vt) {
            self.body_has_return = true;
        }
        if !self.first_pass && self.expected_return_type != return_type {
            let mut item = e;
            while let Kind::List { items } = s.ast.kind(item) {
                match items.last() {
                    Some(&l) => item = l,
                    None => {
                        s.cx.abort = true;
                        return None;
                    }
                }
            }
            if let Kind::Conditional { then, els, .. } = *s.ast.kind(item) {
                let t = match *s.ast.kind(then) {
                    Kind::Coerce { expr, .. } => expr,
                    _ => then,
                };
                self.check_return_type(s, t, return_type);
                let x = match *s.ast.kind(els) {
                    Kind::Coerce { expr, .. } => expr,
                    _ => els,
                };
                self.check_return_type(s, x, return_type);
            } else {
                self.check_return_type(s, item, return_type);
            }
        }
        None
    }

    // ---------------------------------------------------------------- definitions

    pub(super) fn variable_binding(&mut self, s: &mut Sema, n: NodeId) -> LV {
        if self.first_pass {
            return None;
        }
        let Kind::VariableBinding { attrs, variable, initializer, .. } = *s.ast.kind(n) else { return None };
        let Kind::TypedIdentifier { ty: type_node, no_anno, .. } = *s.ast.kind(variable) else { return None };
        let r = s.nodes.r(n);
        let slot = r.and_then(|r| s.cx.ref_slot_kind(r, K_GET));
        if let Some(sl) = slot {
            if self.slot_already_declared(sl) {
                let p = self.gpos(s, n);
                self.warn1(s, p, kWarning_DuplicateVariableDef, "");
            } else {
                self.data(sl).has_been_declared = true;
            }
        }
        match initializer {
            None => {
                if let Some(sl) = slot
                    && s.cx.s(sl).is_const()
                {
                    let p = self.gpos(s, n);
                    self.warn(s, p, kWarning_ConstNotInitialized);
                }
            }
            Some(init) => {
                if !self.doing_method {
                    self.eval(s, init);
                }
            }
        }
        let typeref = s.nodes.get(n).and_then(|d| d.typeref);
        if typeref.is_none()
            && let Some(r) = r
            && no_anno
        {
            let p = self.gpos(s, n);
            let name = self.name_of(s, r);
            self.warn2(s, p, kWarning_NoTypeDecl, "variable", &name);
        }
        if let Some(tr) = typeref
            && let Some(ts) = s.cx.ref_slot_kind(tr, K_GET)
        {
            let at = type_node.unwrap_or(variable);
            self.check_deprecated_slot(s, at, tr, ts);
        }
        if let Some(r) = r {
            let Some(Some(open)) = self.open_namespaces.last().copied() else {
                s.cx.abort = true;
                return None;
            };
            let name = s.cx.r(r).name;
            for ns in s.cx.nsl(open).to_vec() {
                if s.cx.o(ns).is_package() && s.cx.o(ns).name == name {
                    let p = self.gpos(s, n);
                    self.warn(s, p, kWarning_DefinitionShadowedByPackageName);
                }
            }
        }
        let scopes = s.cx.scopes.len() as i32;
        if scopes == 1 || self.scope_is_activation(s, scopes - 1) {
            return None;
        }
        if self.has_access_attr(s, attrs) {
            return None;
        }
        let Some(r) = r else {
            s.cx.abort = true;
            return None;
        };
        let scope = s.cx.scope_at(scopes - 2)?;
        let ns = self.printable_name(s, scope) + ":";
        let p = self.gpos(s, n);
        let name = self.name_of(s, r);
        self.warn2(s, p, kWarning_MissingNamespaceDecl, &format!("var '{name}'"), &ns);
        None
    }

    pub(super) fn function_definition(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::FunctionDefinition { attrs, .. } = *s.ast.kind(n) else { return None };
        let ft = Some(s.cx.function_type());
        let scope = s.cx.scope();
        let is_interface = s.cx.o(scope).ty.map(|t| s.cx.ti_is_interface(t)).unwrap_or(false);
        let Some(r) = s.nodes.r(n) else { return ft };
        if self.first_pass || is_interface {
            return ft;
        }
        let scopes = s.cx.scopes.len() as i32;
        if scopes == 1 || self.scope_is_activation(s, scopes - 1) {
            return ft;
        }
        if self.has_access_attr(s, attrs) {
            return ft;
        }
        let name = self.name_of(s, r);
        if name == "$construct" {
            return ft;
        }
        let Some(scope2) = s.cx.scope_at(scopes - 2) else { return ft };
        let ns = self.printable_name(s, scope2) + ":";
        let p = self.gpos(s, n);
        self.warn2(s, p, kWarning_MissingNamespaceDecl, &format!("function '{name}'"), &ns);
        ft
    }

    pub(super) fn function_common(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let ft = Some(s.cx.function_type());
        if self.doing_method {
            return ft;
        }
        let Kind::FunctionCommon(fc) = s.ast.kind(n).clone() else { return None };
        let fd = self.fa.funs.get(&n).cloned().unwrap_or_default();
        self.open_namespaces.push(fd.used_namespaces);
        let r = s.nodes.r(n);
        if !self.first_pass
            && let Some(r) = r
        {
            let name = self.name_of(s, r);
            if let Some(list) = self.unsupported_events.get(name.as_str()).cloned()
                && !list.is_empty()
            {
                let slot = s.cx.ref_slot_kind(r, K_GET);
                let scope = s.cx.scope();
                let Some(st) = s.cx.o(scope).ty else { return self.abort(s) };
                let base_type = s.cx.ti(st).ty;
                if let Some(bt) = base_type
                    && slot.is_some()
                    && !self.slot_registered_for_event(slot)
                {
                    for (t, code) in list {
                        if let Some(t) = t
                            && self.includes(s, t, Some(bt))
                        {
                            let p = self.gpos(s, fc.identifier);
                            let m = self.const_msg(code);
                            self.warn1(s, p, kWarning_DepricatedEventHandlerError, m);
                        }
                    }
                }
            }
        }
        let Some(fun) = fd.fun else { return self.abort(s) };
        let Some(act) = s.cx.o(fun).activation else { return self.abort(s) };
        s.cx.push_scope(act);
        if !fc.is_function_definition {
            self.this_contexts.push(GLOBAL_THIS);
        }
        for f in fd.fexprs.clone() {
            self.eval(s, f);
        }
        self.current_function_ref.push(r);
        let Some(r) = r else { return self.abort(s) };
        if self.name_of(s, r) == "$construct" {
            self.expected_return_type = Some(s.cx.void_type());
        } else {
            self.expected_return_type = match self.cd(fc.signature).and_then(|d| d.sig_type) {
                Some(t) => s.cx.ti(t).ty,
                None => Some(s.cx.no_type()),
            };
        }
        self.body_has_return = false;
        if let Some(b) = fc.body {
            self.eval(s, b);
            self.doing_method = false;
        }
        self.expected_return_type = Some(s.cx.no_type());
        self.eval(s, fc.signature);
        self.current_function_ref.pop();
        s.cx.pop_scope();
        let slot = s.cx.ref_slot_kind(r, K_GET);
        if self.first_pass
            && let Some(sl) = slot
        {
            if self.body_has_return {
                self.data(sl).has_return_value = true;
            }
        } else if !self.first_pass
            && let Kind::FunctionSignature { parameter: Some(pl), .. } = *s.ast.kind(fc.signature)
        {
            let mut seen = std::collections::HashSet::new();
            for item in s.ast.list_items(pl).to_vec() {
                let Some(pr) = s.nodes.r(item) else { return self.abort(s) };
                let name = self.name_of(s, pr);
                if !seen.insert(name.clone()) {
                    let p = self.pos(s, item);
                    self.warn1(s, p, kWarning_DuplicateArgumentNames, &name);
                }
            }
        }
        self.open_namespaces.pop();
        if !fc.is_function_definition {
            self.this_contexts.pop();
        }
        ft
    }

    pub(super) fn function_signature(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::FunctionSignature { parameter, result, no_anno, .. } = *s.ast.kind(n) else { return None };
        let Some(&r) = self.current_function_ref.last() else { return self.abort(s) };
        if let Some(r) = r {
            let old = s.cx.scope();
            s.cx.pop_scope();
            s.cx.ref_slot_kind(r, K_GET);
            s.cx.push_scope(old);
        }
        if let Some(p) = parameter {
            self.eval(s, p);
        }
        if let Some(res) = result {
            self.eval(s, res);
        } else if !self.first_pass
            && let Some(r) = r
            && self.name_of(s, r) != "$construct"
            && no_anno
        {
            let p = self.gpos(s, n) - 2;
            let name = self.name_of(s, r);
            self.warn2(s, p, kWarning_NoTypeDecl, "return value for function", &name);
        }
        None
    }

    pub(super) fn parameter(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::Parameter { ty, no_anno, is_rest, .. } = *s.ast.kind(n) else { return None };
        if is_rest {
            return None;
        }
        if !self.first_pass
            && let Some(r) = s.nodes.r(n)
            && ty.is_none()
            && no_anno
        {
            let p = self.gpos(s, n);
            let name = self.name_of(s, r);
            self.warn2(s, p, kWarning_NoTypeDecl, "parameter", &name);
        }
        None
    }

    pub(super) fn namespace_definition(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::NamespaceDefinition { attrs, .. } = *s.ast.kind(n) else { return None };
        let r = s.nodes.r(n)?;
        if self.first_pass {
            return None;
        }
        let scopes = s.cx.scopes.len() as i32;
        let top_is_package = s.cx.scope_at(scopes - 1).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).is_package()).unwrap_or(false);
        if scopes != 1 || top_is_package {
            return None;
        }
        if self.has_access_attr(s, attrs) {
            return None;
        }
        let scope = s.cx.scope_at(scopes - 2)?;
        let ns = self.printable_name(s, scope) + ":";
        let p = self.gpos(s, n);
        let name = self.name_of(s, r);
        self.warn2(s, p, kWarning_MissingNamespaceDecl, &format!("namespace '{name}'"), &ns);
        None
    }

    // ---------------------------------------------------------------- program and classes

    pub(super) fn program(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::Program { statements, pkgdefs, .. } = s.ast.kind(n).clone() else { return None };
        let cur = s.cx.cur;
        match s.cx.ctxs.get(cur) {
            Some(c) if c.input.is_some() && !ignorable_file(&c.origin) => {}
            _ => return None,
        }
        self.initialize(s);
        let pd = s.nodes.program(n).clone();
        let used = self.fa.program_used_def.get(&n).copied();
        for pass in 0..2 {
            self.first_pass = pass == 0;
            self.this_contexts.push(GLOBAL_THIS);
            self.doing_class = false;
            self.doing_method = false;
            self.open_namespaces.push(used);
            for &d in &pkgdefs {
                self.eval(s, d);
            }
            for &d in &pd.clsdefs {
                self.eval(s, d);
            }
            for &d in &pd.fexprs {
                self.eval(s, d);
            }
            self.eval(s, statements);
            self.doing_method = false;
            self.doing_class = false;
            self.this_contexts.pop();
            self.open_namespaces.pop();
            if s.cx.abort {
                return None;
            }
        }
        None
    }

    pub(super) fn class_definition(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::ClassDefinition { attrs, name, baseclass, interfaces, statements, pkg, is_interface, .. } = *s.ast.kind(n) else { return None };
        let c = s.nodes.class(n).clone();
        let cframe = c.cframe;
        if self.doing_method || self.doing_class {
            return cframe;
        }
        let (Some(cf), Some(iframe)) = (cframe, c.iframe) else { return self.abort(s) };
        let used = self.fa.cls_extra.get(&n).map(|x| x.used_namespaces);
        self.open_namespaces.push(used);
        self.doing_class = true;
        if let Some(a) = attrs {
            self.eval(s, a);
        }
        self.eval(s, name);
        if let Some(b) = baseclass {
            self.eval(s, b);
        }
        if let Some(i) = interfaces {
            self.eval(s, i);
        }
        s.cx.push_static_class_scopes(cf);
        self.this_contexts.push(ERROR_THIS);
        for f in self.fa.class_staticfexprs(n) {
            self.doing_method = false;
            self.eval(s, f);
        }
        for cd in self.fa.class_clsdefs(s, n) {
            self.eval(s, cd);
        }
        if let Some(st) = statements {
            self.eval(s, st);
        }
        self.doing_method = false;
        self.this_contexts.pop();
        self.this_contexts.push(INSTANCE_THIS);
        s.cx.push_scope(iframe);
        let mut has_instance_vars = false;
        self.doing_method = true;
        for item in c.instanceinits.clone() {
            self.eval(s, item);
            if matches!(s.ast.kind(item), Kind::VariableDefinition { .. }) {
                has_instance_vars = true;
            }
        }
        self.doing_method = false;
        let class_name = s.nodes.r(n).map(|r| self.name_of(s, r));
        let mut found_constructor = false;
        for f in c.fexprs.clone() {
            let Some(fr) = s.nodes.r(f) else { return self.abort(s) };
            let is_ctor = self.name_of(s, fr) == "$construct";
            let synthetic = s.ast.raw_pos(f) == 0;
            if is_ctor && !synthetic {
                found_constructor = true;
                self.body_has_super = false;
            }
            self.eval(s, f);
            if is_ctor && !is_interface && !synthetic && !self.body_has_super {
                let Some(cn) = class_name.clone() else { return self.abort(s) };
                let p = self.pos(s, f);
                self.warn1(s, p, kWarning_NoExplicitSuperCallInConstructor, &cn);
                self.body_has_super = false;
            }
        }
        if !found_constructor && has_instance_vars && !is_interface {
            let Some(cn) = class_name.clone() else { return self.abort(s) };
            let p = self.pos(s, n);
            self.warn1(s, p, kWarning_NoConstructor, &cn);
        }
        self.doing_method = false;
        self.doing_class = false;
        self.this_contexts.pop();
        s.cx.pop_scope();
        s.cx.pop_static_class_scopes(cf);
        self.open_namespaces.pop();
        if !self.first_pass
            && let Some(cn) = class_name
            && pkg.is_some()
        {
            if self.has_access_attr(s, attrs) {
                return cframe;
            }
            let ns = match s.cx.td(cf).qname.as_ref().and_then(|q| q.ns) {
                Some(ns) => s.cx.str(s.cx.o(ns).name),
                None => return self.abort(s),
            };
            let p = self.gpos(s, n);
            self.warn2(s, p, kWarning_MissingNamespaceDecl, &format!("class '{cn}'"), &ns);
        }
        cframe
    }
}
