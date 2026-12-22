//! CodeGenerator: classes and interfaces.

use super::*;

impl CodeGenerator<'_> {
    /// `pushStaticScopesHelper(cx, cframe)`: push the static scopes of a base class chain onto
    /// the runtime scope stack; the number pushed.
    fn push_static_scopes_helper(&mut self, s: &mut Sema, cframe: Option<ObjId>) -> i32 {
        let Some(cf) = cframe else { return 0 };
        let mut count = 0;
        if let Some(b) = s.cx.td(cf).baseclass {
            count = self.push_static_scopes_helper(s, Some(b));
        }
        let Some(q) = s.cx.td(cf).qname.clone() else {
            self.fail(s);
            return count;
        };
        let Some(ns) = q.ns else {
            self.fail(s);
            return count;
        };
        self.abe.find_property(&mut s.cx, q.name, &[ns], true, true, false);
        self.abe.get_property(&mut s.cx, q.name, &[ns], true, false, false);
        self.abe.push_scope();
        count + 1
    }

    fn class_name_of(&self, s: &Sema, cframe: ObjId) -> Option<QName> {
        s.cx.o(cframe).builder.and_then(|b| s.cx.b(b).classname.clone())
    }

    fn attr_flags(&self, s: &Sema, attrs: Option<NodeId>) -> (bool, bool, bool) {
        match attrs.and_then(|a| s.nodes.get(a)).and_then(|d| d.attrs.as_deref()) {
            Some(a) => (a.has_intrinsic, a.has_dynamic, a.has_final),
            None => (false, false, false),
        }
    }

    pub(super) fn class_definition(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::ClassDefinition { attrs, .. } = *s.ast.kind(n) else { return };
        if self.attr_flags(s, attrs).0 {
            return;
        }
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        self.class_definition_inner(s, n);
        s.cx.cur = saved;
    }

    fn class_definition_inner(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::ClassDefinition { attrs, name, baseclass, statements, pkg, .. } = *s.ast.kind(n) else { return };
        self.set_origin(s);
        let c = s.nodes.class(n).clone();
        let Some(cframe) = c.cframe else { return self.fail(s) };
        if self.doing_method || self.doing_class {
            if self.fa.class_needs_init(n) {
                let base = s.cx.td(cframe).baseclass;
                let sc = s.cx.scope();
                let base_node = base.and_then(|b| self.deferred_classes.get(&(sc, b)).copied());
                if let Some(bn) = base_node
                    && self.fa.class_needs_init(bn)
                {
                    let my_name = self.class_ident(s, name);
                    let base_name = match *s.ast.kind(bn) {
                        Kind::ClassDefinition { name, .. } => self.class_ident(s, name),
                        _ => String::new(),
                    };
                    if !(my_name == "Object" && base_name == "Class") {
                        let p = baseclass.map(|b| s.ast.pos(b) as i32).unwrap_or(0);
                        s.cx.error(p, as3c_syntax::errors::kError_ForwardReferenceToBaseClass, &[&base_name]);
                        self.deferred_subclasses.entry(bn).or_default().push(n);
                        return;
                    }
                }
                self.fa.set_class_needs_init(n, false);
                if let Some(i) = c.init {
                    self.eval(s, i);
                }
                if let Some(subs) = self.deferred_subclasses.remove(&n) {
                    for sub in subs {
                        self.eval(s, sub);
                    }
                }
                return;
            }
            let mut pop_count = 0;
            let Kind::ClassDefinition { baseclass: b2, .. } = *s.ast.kind(n) else { return };
            if let Some(b) = b2.or(baseclass) {
                let bc = s.cx.td(cframe).baseclass;
                pop_count = self.push_static_scopes_helper(s, bc);
                self.eval(s, b);
            } else {
                self.abe.push_null();
            }
            let Some(cn) = self.class_name_of(s, cframe) else { return self.fail(s) };
            self.abe.new_class_object(&mut s.cx, &cn);
            for _ in 0..pop_count {
                self.abe.pop_scope();
            }
            return;
        }
        let pkg_used = if pkg.is_some() && s.cx.scopes.len() == 1 { pkg.and_then(|p| self.fa.pkgs.get(&p).map(|d| d.used_namespaces)) } else { None };
        if pkg_used.is_some() {
            self.used_namespaces_sets.push(pkg_used);
        }
        let used = self.fa.cls_extra.get(&n).map(|x| x.used_namespaces);
        self.used_namespaces_sets.push(used);
        s.cx.push_static_class_scopes(cframe);
        for cd in self.fa.class_clsdefs(s, n) {
            self.eval(s, cd);
            if let Some(cf) = s.nodes.class(cd).cframe {
                let sc = s.cx.scope();
                self.deferred_classes.insert((sc, cf), cd);
            }
        }
        self.current_class = Some(n);
        self.doing_class = true;
        {
            self.push_stack_frame();
            let Some(cn) = self.class_name_of(s, cframe) else { return self.fail(s) };
            let qs = s.cx.qname_string(&cn);
            let fname = s.cx.intern(&format!("{qs}$cinit"));
            self.frame.function_name = fname;
            self.frame.max_params = 0;
            self.frame.max_locals = 0;
            self.frame.max_temps = c.temp_count;
            self.frame.activation_is_exposed = false;
            self.frame.with_this = true;
            self.frame.first_inner_scope = s.cx.scopes.len() as i32 - 1;
            self.frame.register_scope_index = -1;
            self.start_method(s, fname, 0, 0, 0, false, 0);
            self.abe.load_this();
            self.abe.push_scope();
            if !s.cx.o(cframe).builder.map(|b| s.cx.b(b).is_class()).unwrap_or(false) {
                s.cx.internal_error("internal error: invalid class builder");
            }
            match c.private_namespace {
                Some(p) => self.abe.new_namespace(&mut s.cx, p),
                None => return self.fail(s),
            }
            if let Some(st) = statements {
                self.eval(s, st);
            }
            self.abe.clear_position_info();
            self.abe.set_position(0, 0, 0);
            self.abe.return_(TYPE_void);
            let depth = s.cx.scopes.len() as i32;
            self.finish_method(s, fname, None, None, 0, depth, &[], false, false, None);
            for f in self.fa.class_staticfexprs(n) {
                self.eval(s, f);
            }
            self.pop_stack_frame();
        }
        let Some(iframe) = c.iframe else { return self.fail(s) };
        s.cx.push_scope(iframe);
        for f in c.fexprs.clone() {
            self.eval(s, f);
        }
        let (_, is_dynamic, is_final) = self.attr_flags(s, attrs);
        let mut basename = None;
        if let Some(bc) = s.cx.td(cframe).baseclass {
            basename = self.class_name_of(s, bc);
            if let Some(b) = &basename
                && s.cx.str(b.name) == "Class"
            {
                basename = None;
            }
        }
        let Some(cn) = self.class_name_of(s, cframe) else { return self.fail(s) };
        let nullable = s.cx.td(cframe).is_nullable;
        self.doing_class = false;
        self.abe.finish_class(&mut s.cx, &cn, basename.as_ref(), is_dynamic, is_final, false, nullable);
        s.cx.pop_scope();
        s.cx.pop_static_class_scopes(cframe);
        self.used_namespaces_sets.pop();
        if pkg_used.is_some() {
            self.used_namespaces_sets.pop();
        }
    }

    fn class_ident(&self, s: &Sema, name: NodeId) -> String {
        match s.ast.kind(name) {
            Kind::Identifier { name, .. } | Kind::QualifiedIdentifier { name, .. } => name.clone(),
            _ => String::new(),
        }
    }

    pub(super) fn interface_definition(&mut self, s: &mut Sema, n: NodeId) {
        let c = s.nodes.class(n).clone();
        let Some(cframe) = c.cframe else { return self.fail(s) };
        if self.doing_method || self.doing_class {
            if self.fa.class_needs_init(n) {
                self.fa.set_class_needs_init(n, false);
                if let Some(i) = c.init {
                    self.eval(s, i);
                }
                return;
            }
            self.abe.push_null();
            let Some(cn) = self.class_name_of(s, cframe) else { return self.fail(s) };
            self.abe.new_class_object(&mut s.cx, &cn);
            return;
        }
        self.current_class = Some(n);
        self.doing_class = true;
        s.cx.push_static_class_scopes(cframe);
        self.push_stack_frame();
        {
            let Some(cn) = self.class_name_of(s, cframe) else { return self.fail(s) };
            let qs = s.cx.qname_string(&cn);
            let fname = s.cx.intern(&format!("{qs}$cinit"));
            self.frame.function_name = fname;
            self.frame.max_params = 0;
            self.frame.max_locals = 0;
            self.frame.register_scope_index = -1;
            self.frame.max_temps = c.temp_count;
            self.frame.activation_is_exposed = false;
            self.start_method(s, fname, 0, 0, 0, false, 0);
            self.abe.return_(TYPE_void);
            let depth = s.cx.scopes.len() as i32;
            self.finish_method(s, fname, None, None, 0, depth, &[], false, false, None);
        }
        let Some(iframe) = c.iframe else { return self.fail(s) };
        s.cx.push_scope(iframe);
        self.pop_stack_frame();
        for f in c.fexprs.clone() {
            self.eval(s, f);
        }
        let Some(cn) = self.class_name_of(s, cframe) else { return self.fail(s) };
        let nullable = s.cx.td(cframe).is_nullable;
        self.doing_class = false;
        self.abe.finish_class(&mut s.cx, &cn, None, false, false, true, nullable);
        s.cx.pop_scope();
        s.cx.pop_static_class_scopes(cframe);
    }
}
