//! FlowAnalyzer: class and interface definitions (parsed and imported), interfaces, and the
//! topological sort of class definitions.

use super::*;
use crate::sema::builder::BuilderKind;
use crate::sema::walkers::interface_walk_objs;
use as3c_syntax::bridge::with_factory;
use as3c_syntax::token::T;

/// ClassDefinitionNode fields FlowAnalyzer keeps (besides `ClassData`).
#[derive(Debug, Clone)]
pub struct ClsExtra {
    pub used_namespaces: NssId,
    pub used_def_namespaces: NssId,
    pub imported_names: MnId,
    pub namespaces: Vec<ObjId>,
    pub staticfexprs: Vec<NodeId>,
    pub needs_init: bool,
    /// `node.clsdefs` once FlowAnalyzer replaced it with the sorted list.
    pub clsdefs: Option<Vec<NodeId>>,
}

impl FlowAnalyzer {
    pub(super) fn cls(&mut self, s: &mut Sema, n: NodeId) -> &mut ClsExtra {
        if !self.cls_extra.contains_key(&n) {
            let un = s.cx.new_nss(Vec::new());
            let udn = s.cx.new_nss(Vec::new());
            let mn = self.new_mn();
            self.cls_extra.insert(
                n,
                ClsExtra {
                    used_namespaces: un,
                    used_def_namespaces: udn,
                    imported_names: mn,
                    namespaces: Vec::new(),
                    staticfexprs: Vec::new(),
                    needs_init: false,
                    clsdefs: None,
                },
            );
        }
        self.cls_extra.get_mut(&n).unwrap()
    }

    /// `node.clsdefs`.
    fn clsdefs_of(&mut self, s: &mut Sema, n: NodeId) -> Vec<NodeId> {
        if let Some(c) = self.cls(s, n).clsdefs.clone() {
            return c;
        }
        match s.ast.kind(n) {
            Kind::ClassDefinition { clsdefs, .. } => clsdefs.clone(),
            _ => Vec::new(),
        }
    }

    pub(super) fn class_definition(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let v = self.class_definition_inner(s, n);
        s.cx.cur = saved;
        let Kind::ClassDefinition { is_interface: true, attrs, .. } = *s.ast.kind(n) else {
            return v;
        };
        // InterfaceDefinitionNode: after the class part.
        let slot = match v {
            Some(Value::Ref(r)) => s.cx.ref_slot(r),
            _ => None,
        };
        let Some(slot) = slot else {
            let p = self.pos(s, n);
            self.internal_error_at(s, p, "internal error in FA::InterfaceDefinitionNode has no slot");
            return None;
        };
        s.cx.sm(slot).impl_node = Some(n);
        let cframe = s.nodes.class(n).cframe.unwrap();
        let cb = s.cx.o(cframe).builder.unwrap();
        if let BuilderKind::Class { is_interface, .. } = &mut s.cx.bm(cb).kind {
            *is_interface = true;
        }
        // ASC compares the class state with ProgramNode.Inheritance (1), the same value as
        // ClassDefinitionNode.INHERIT: true right after the first evaluation.
        if let Some(a) = attrs
            && s.nodes.class(n).state == 1
        {
            let ad = s.nodes.attrs(a).clone();
            let p = self.pos(s, n);
            for (has, w) in [
                (ad.has_final, "final"),
                (ad.has_dynamic, "dynamic"),
                (ad.has_native, "native"),
                (ad.has_private, "private"),
                (ad.has_protected, "protected"),
            ] {
                if has {
                    self.error(s, p, kError_InvalidInterfaceAttribute, &[w]);
                }
            }
        }
        None
    }

    fn class_definition_inner(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::ClassDefinition { attrs, name, interfaces, statements, pkg, is_interface, is_default_nullable, .. } = s.ast.kind(n).clone() else {
            return None;
        };
        let in_pkg = pkg.is_some() && s.cx.scopes.len() == 1;
        if in_pkg {
            let pd = self.pkg(s, pkg.unwrap()).clone();
            self.public_namespaces.push(pd.public_namespace.unwrap());
            self.default_namespaces.push(pd.internal_namespace.unwrap());
            self.usednamespaces_sets.push(pd.used_namespaces);
            self.used_def_namespaces_sets.push(pd.used_def_namespaces);
            self.importednames_sets.push(pd.imported_names);
        }
        let p = self.pos(s, n);
        let pns = s.cx.public_namespace();
        if s.nodes.class(n).cframe.is_none() {
            let ce = self.cls(s, n).clone();
            let used = *self.usednamespaces_sets.last().unwrap();
            let add = s.cx.nsl(used).to_vec();
            s.cx.nsl_mut(ce.used_namespaces).extend(add);
            let cur_imn = *self.importednames_sets.last().unwrap();
            self.mn_put_all(s, ce.imported_names, cur_imn);
            let dns = *self.default_namespaces.last().unwrap();
            {
                let c = s.nodes.class(n);
                c.public_namespace = Some(pns);
                c.default_namespace = Some(dns);
            }
            if self.clsdefs_sets.len() == 1 && !self.clsdefs_sets.last().unwrap().contains(&n) {
                if !self.package_name.is_empty() {
                    let pn = s.cx.intern(&self.package_name);
                    s.nodes.class(n).package_name = Some(pn);
                }
                self.clsdefs_sets.last_mut().unwrap().push(n);
            }
            let mut is_intrinsic = false;
            if let Some(a) = attrs {
                let ad = s.nodes.attrs(a).clone();
                is_intrinsic = ad.has_intrinsic;
                if ad.has_native {
                    self.error(s, p, kError_InvalidNative, &[]);
                }
            }
            if s.cx.scopes.len() > 1 {
                self.error(s, p, if is_interface { kError_InvalidInterfaceNesting } else { kError_InvalidClassNesting }, &[]);
            }
            if s.nodes.r(n).is_none() {
                let ownerobj = s.cx.scope();
                let mut region_name = self.region_name_stack.last().cloned().unwrap_or_default();
                if !region_name.is_empty() {
                    region_name.push('/');
                }
                let mut namespaces = Vec::new();
                let mut namespace_ids = Vec::new();
                self.compute_namespaces(s, attrs, &mut namespaces, &mut namespace_ids);
                self.cls(s, n).namespaces.extend(namespaces.iter().copied());
                if let Some(a) = attrs
                    && pkg.is_none()
                    && s.cx.scopes.len() == 1
                    && s.ast.has_attribute(a, "public").unwrap_or(false)
                {
                    let ap = self.pos(s, a);
                    self.error(s, ap, kError_InvalidPublic, &[]);
                }
                let v = self.eval(s, name);
                let Some(r) = v.and_then(Value::as_ref) else {
                    s.cx.abort = true;
                    return None;
                };
                s.nodes.d(n).r = Some(r);
                let rname = s.cx.r(r).name;
                let last_ns = *s.cx.ref_namespaces(r).last().unwrap();
                let rsym = s.cx.intern(&region_name);
                let fullname = s.cx.compute_qualified_name(rsym, rname, last_ns, K_EMPTY);
                let fs = s.cx.qname_sym(&fullname);
                let priv_ = s.cx.get_namespace(fs, NS_PRIVATE);
                let prot = s.cx.get_namespace(fs, NS_PROTECTED);
                let sprot = s.cx.get_namespace(fs, NS_STATIC_PROTECTED);
                {
                    let c = s.nodes.class(n);
                    c.private_namespace = Some(priv_);
                    c.protected_namespace = Some(prot);
                    c.static_protected_namespace = Some(sprot);
                }
                let (cframe, iframe);
                if let Some(b) = s.cx.builtin(fs) {
                    cframe = b;
                    iframe = s.cx.td(b).prototype.unwrap();
                } else {
                    let cb = s.cx.new_builder(BuilderKind::class(prot, sprot), Some(fullname.clone()));
                    cframe = s.cx.define_type_value(cb, fullname.clone(), TYPE_OBJECT);
                    if !is_default_nullable {
                        s.cx.tdm(cframe).is_nullable = false;
                    }
                    let tt = s.cx.type_type();
                    let tti = s.cx.default_type_info(tt);
                    s.cx.om(cframe).ty = Some(tti);
                    if let Some(proto) = s.cx.td(cframe).prototype {
                        let ib = s.cx.new_builder(BuilderKind::instance(), Some(fullname.clone()));
                        s.cx.clear_instance_saving_slot_ids(proto, ib, Some(cframe), Sym::EMPTY);
                        iframe = proto;
                    } else {
                        let ib = s.cx.new_builder(BuilderKind::instance(), Some(fullname.clone()));
                        iframe = s.cx.new_obj_built(ib, Some(cframe));
                        s.cx.tdm(cframe).prototype = Some(iframe);
                        s.nodes.class(n).owns_cframe = true;
                    }
                }
                {
                    let c = s.nodes.class(n);
                    c.cframe = Some(cframe);
                    c.iframe = Some(iframe);
                }
                if is_interface {
                    s.nodes.class(n).default_namespace = Some(cframe);
                }
                if let Some(a) = attrs {
                    let ad = s.nodes.attrs(a).clone();
                    let (cb, ib) = (s.cx.o(cframe).builder.unwrap(), s.cx.o(iframe).builder.unwrap());
                    for b in [cb, ib] {
                        let bb = s.cx.bm(b);
                        bb.is_dynamic = ad.has_dynamic;
                        bb.is_final = ad.has_final;
                        bb.is_intrinsic = is_intrinsic;
                    }
                }
                let user_ns = attrs.and_then(|a| s.nodes.get(a).and_then(|d| d.attrs.as_ref()).and_then(|x| x.user_namespace));
                let cls_nss = self.cls(s, n).namespaces.clone();
                let mut odn: Vec<ObjId> =
                    if user_ns.is_some() { cls_nss.clone() } else { s.cx.nsl(*self.used_def_namespaces_sets.last().unwrap()).to_vec() };
                let has = s.cx.has_names(ownerobj, K_GET, rname, &mut odn, true);
                if has.is_none() {
                    let mut var_id = -1;
                    let intrinsic_attr = attrs.map(|a| s.nodes.attrs(a).has_intrinsic).unwrap_or(false);
                    if !intrinsic_attr {
                        var_id = s.cx.bui_variable(ownerobj);
                    }
                    let tt = s.cx.type_type();
                    let slot_id = s.cx.explicit_var(ownerobj, rname, &cls_nss, Some(tt), -1, -1, var_id);
                    if let Some(sl) = s.cx.get_slot(ownerobj, slot_id) {
                        s.cx.sm(sl).set_value(Some(Value::Obj(cframe)));
                        s.cx.sm(sl).set_const(true);
                    }
                    s.cx.implicit_call(ownerobj, slot_id, Some(cframe), CALL_METHOD, -1, -1);
                    s.cx.implicit_construct(ownerobj, slot_id, Some(cframe), CALL_METHOD, -1, -1);
                } else {
                    let np = self.pos(s, name);
                    let rn = s.cx.str(rname);
                    if is_interface {
                        self.error(s, np, kError_DuplicateInterfaceDefinition, &[&rn]);
                    } else {
                        self.error(s, np, kError_DuplicateClassDefinition, &[&rn]);
                        self.found_circular_or_duplicate_class_definition = true;
                    }
                }
            }
            let c = s.nodes.class(n).clone();
            let ce = self.cls(s, n).clone();
            for ns in [c.private_namespace, c.protected_namespace, c.static_protected_namespace].into_iter().flatten() {
                s.cx.nsl_mut(ce.used_namespaces).push(ns);
            }
            for ns in [c.private_namespace, c.public_namespace, c.default_namespace, c.protected_namespace, c.static_protected_namespace]
                .into_iter()
                .flatten()
            {
                s.cx.nsl_mut(ce.used_def_namespaces).push(ns);
            }
            s.nodes.class(n).state = 1; // INHERIT
            let nname = s.ast.ident_name(name).unwrap_or("").to_string();
            let npos = s.ast.pos(name) as i32;
            let init: Result<NodeId, as3c_syntax::diag::Abort> = with_factory(&mut s.ast, &mut s.shared, -1, |f| {
                let q = f.qualified_identifier(attrs, &nname, npos);
                let a = f.assignment_expression(q, T::Const, Some(n))?;
                Ok(f.expression_statement(a))
            });
            let Ok(init) = init else {
                s.cx.abort = true;
                return None;
            };
            if let Kind::ExpressionStatement { is_var_stmt, .. } = s.ast.kind_mut(init) {
                *is_var_stmt = true;
            }
            s.nodes.class(n).init = Some(init);
            self.clsdefs_sets.push(Vec::new());
            let cframe = s.nodes.class(n).cframe.unwrap();
            s.cx.push_static_class_scopes(cframe);
            let rname = s.nodes.r(n).map(|r| s.cx.str(s.cx.r(r).name)).unwrap_or_default();
            let ids = vec![match ce.namespaces.last() {
                Some(&ns) => s.cx.str(s.cx.o(ns).name),
                None => "error".into(),
            }];
            let dn = s.cx.debug_name(self.region_name_stack.last().unwrap(), &rname, Some(&ids), K_EMPTY);
            self.region_name_stack.push(dn);
            self.usednamespaces_sets.push(ce.used_namespaces);
            self.used_def_namespaces_sets.push(ce.used_def_namespaces);
            for c in self.clsdefs_of(s, n) {
                if let Some(a) = self.def_attrs(s, c) {
                    self.eval(s, a);
                }
                self.eval(s, c);
            }
            s.cx.pop_static_class_scopes(cframe);
            self.region_name_stack.pop();
            self.usednamespaces_sets.pop();
            self.used_def_namespaces_sets.pop();
            self.clsdefs_sets.pop();
        } else if self.doing_class || self.doing_method {
        } else if self.resolve_inheritance {
            let Kind::ClassDefinition { baseclass, .. } = *s.ast.kind(n) else {
                return None;
            };
            let cframe = s.nodes.class(n).cframe.unwrap();
            let mut baseclass = baseclass;
            if baseclass.is_none() && Some(cframe) != Some(s.cx.object_type()) {
                let me = with_factory(&mut s.ast, &mut s.shared, -1, |f| {
                    let id = f.identifier("Object", -1);
                    let g = f.get_expression(id);
                    f.member_expression(None, g)
                });
                if let Kind::ClassDefinition { baseclass: b, .. } = s.ast.kind_mut(n) {
                    *b = Some(me);
                }
                baseclass = Some(me);
            }
            if s.nodes.class(n).baseref.is_none()
                && let Some(b) = baseclass
            {
                self.flush_unresolved(UnresolvedSet::Rt);
                let v = self.eval(s, b);
                self.flush_unresolved(UnresolvedSet::Fa);
                let br = v.and_then(Value::as_ref);
                s.nodes.class(n).baseref = br;
                if br.is_none() {
                    let bp = self.pos(s, b);
                    self.error(s, bp, kError_InvalidBaseTypeExpression, &[]);
                }
            }
            if let Some(br) = s.nodes.class(n).baseref {
                let v = s.cx.ref_value(br);
                if let Some(Value::Obj(t)) = v
                    && s.cx.is_type(t)
                {
                    let tb = s.cx.o(t).builder.unwrap();
                    if s.cx.b(tb).is_final || matches!(s.cx.b(tb).kind, BuilderKind::Class { is_interface: true, .. }) {
                    } else {
                        let iframe = s.nodes.class(n).iframe.unwrap();
                        s.cx.inherit_class_slots_static(cframe, iframe, t);
                    }
                }
            }
            if let Some(i) = interfaces {
                self.flush_unresolved(UnresolvedSet::Rt);
                self.eval(s, i);
                self.flush_unresolved(UnresolvedSet::Fa);
            }
            s.nodes.class(n).state = 2; // MAIN
            for c in self.clsdefs_of(s, n) {
                self.eval(s, c);
            }
        } else if self.cls(s, n).needs_init {
            self.cls(s, n).needs_init = false;
            if let Some(init) = s.nodes.class(n).init {
                self.eval(s, init);
            }
            self.cls(s, n).needs_init = true;
        } else {
            self.class_main(s, n, statements, interfaces);
        }
        if in_pkg {
            self.default_namespaces.pop();
            self.public_namespaces.pop();
            self.usednamespaces_sets.pop();
            self.used_def_namespaces_sets.pop();
            self.importednames_sets.pop();
        }
        self.cls(s, n).needs_init = true;
        s.nodes.r(n).map(Value::Ref)
    }

    /// The MAIN state of a class definition: the class body, statics, instance initializers,
    /// the default constructor, and nested classes.
    fn class_main(&mut self, s: &mut Sema, n: NodeId, statements: Option<NodeId>, interfaces: Option<NodeId>) {
        let Kind::ClassDefinition { baseclass, pkg, .. } = *s.ast.kind(n) else {
            return;
        };
        self.this_contexts.push(ERROR_THIS);
        self.strict_context.push(true);
        let ce = self.cls(s, n).clone();
        self.usednamespaces_sets.push(ce.used_namespaces);
        self.used_def_namespaces_sets.push(ce.used_def_namespaces);
        self.importednames_sets.push(ce.imported_names);
        let c = s.nodes.class(n).clone();
        let (cframe, iframe) = (c.cframe.unwrap(), c.iframe.unwrap());
        if let Some(br) = c.baseref {
            let bp = baseclass.map(|b| self.pos(s, b)).unwrap_or(0);
            let v = s.cx.ref_value(br);
            match v {
                Some(Value::Obj(t)) if s.cx.is_type(t) => {
                    let tb = s.cx.o(t).builder.unwrap();
                    if s.cx.b(tb).is_final {
                        self.error(s, bp, kError_BaseClassIsFinal, &[]);
                    } else if matches!(s.cx.b(tb).kind, BuilderKind::Class { is_interface: true, .. }) {
                        self.error(s, bp, kError_CannotExtendInterface, &[]);
                    } else {
                        s.cx.inherit_class_slots_static(cframe, iframe, t);
                        let k = s.cx.r(br).kind();
                        let saved = s.cx.cur;
                        if let Some(cc) = s.nodes.get(n).and_then(|d| d.cx) {
                            s.cx.cur = cc;
                        }
                        let base_slot = s.cx.ref_slot_kind(br, k);
                        s.cx.cur = saved;
                        let Some(base_slot) = base_slot else {
                            s.cx.abort = true;
                            return;
                        };
                        let nt = s.cx.no_type();
                        if s.cx.s(base_slot).is_imported() && t != nt {
                            let ib = s.cx.o(iframe).builder.unwrap();
                            if let BuilderKind::Instance { can_early_bind, .. } = &mut s.cx.bm(ib).kind {
                                *can_early_bind = false;
                            }
                        }
                        let mut ty = Some(t);
                        while let Some(tt) = ty {
                            if tt == cframe || !s.cx.td(tt).resolved {
                                break;
                            }
                            if let Some(sp) = s.cx.class_static_protected_namespace(tt) {
                                s.cx.nsl_mut(ce.used_namespaces).push(sp);
                                s.cx.nsl_mut(ce.used_def_namespaces).push(sp);
                            }
                            ty = s.cx.td(tt).baseclass;
                        }
                    }
                }
                _ => {
                    let rn = s.cx.str(s.cx.r(br).name);
                    self.error(s, bp, kError_UnknownBaseClass, &[&rn]);
                }
            }
        }
        if let Some(il) = interfaces {
            let values = s.nodes.get(il).map(|d| d.values.clone()).unwrap_or_default();
            let items = s.ast.list_items(il).to_vec();
            let mut seen: Vec<ObjId> = Vec::new();
            for (i, v) in values.iter().enumerate() {
                let ip = items.get(i).map(|&x| self.pos(s, x)).unwrap_or(0);
                match v {
                    Some(Value::Ref(r)) => {
                        let r = *r;
                        let v2 = s.cx.ref_value(r);
                        let rn = s.cx.str(s.cx.r(r).name);
                        match v2 {
                            Some(Value::Obj(t)) if s.cx.is_type(t) => {
                                let tb = s.cx.o(t).builder.unwrap();
                                match s.cx.b(tb).kind {
                                    BuilderKind::Class { is_interface, .. } => {
                                        if !is_interface {
                                            self.error(s, ip, kError_CannotExtendClass, &[&rn]);
                                        } else {
                                            if seen.contains(&t) {
                                                let cn = s.nodes.r(n).map(|x| s.cx.str(s.cx.r(x).name)).unwrap_or_default();
                                                self.error(s, ip, kError_DuplicateImplements, &[&cn, &rn]);
                                            } else {
                                                seen.push(t);
                                            }
                                            let ib = s.cx.o(iframe).builder.unwrap();
                                            if let BuilderKind::Instance { interface_refs, .. } = &mut s.cx.bm(ib).kind {
                                                interface_refs.push(r);
                                            }
                                            let is_parsed_interface =
                                                matches!(s.ast.kind(n), Kind::ClassDefinition { is_interface: true, binary: false, .. });
                                            if is_parsed_interface {
                                                s.cx.inherit_class_slots_static(cframe, iframe, t);
                                            }
                                        }
                                    }
                                    _ => self.error(s, ip, kError_UnknownInterface, &[&rn]),
                                }
                            }
                            _ => self.error(s, ip, kError_UnknownInterface, &[&rn]),
                        }
                    }
                    _ => self.error(s, ip, kError_InvalidInterfaceTypeExpression, &[]),
                }
            }
        }
        let last_interface_methods = self.interface_methods.take();
        self.scan_interface_methods(s, n);
        self.process_interface_public_methods(s, iframe);
        self.doing_class = true;
        let rname = s.nodes.r(n).map(|r| s.cx.str(s.cx.r(r).name)).unwrap_or_default();
        let ids = vec![match ce.namespaces.last() {
            Some(&ns) => s.cx.str(s.cx.o(ns).name),
            None => "error".into(),
        }];
        let dn = s.cx.debug_name(self.region_name_stack.last().unwrap(), &rname, Some(&ids), K_EMPTY);
        self.region_name_stack.push(dn);
        let c = s.nodes.class(n).clone();
        self.private_namespaces.push(c.private_namespace.unwrap());
        self.default_namespaces.push(c.default_namespace.unwrap());
        self.public_namespaces.push(c.public_namespace.unwrap());
        self.protected_namespaces.push(c.protected_namespace.unwrap());
        self.static_protected_namespaces.push(c.static_protected_namespace.unwrap());
        s.cx.push_static_class_scopes(cframe);
        self.this_contexts.pop();
        self.this_contexts.push(CINIT_THIS);
        self.fexprs_sets.push(Vec::new());
        self.staticfexprs_sets.push(Vec::new());
        self.instanceinits_sets.push(Vec::new());
        self.fun_name_stack.push(rname.clone());
        self.max_params_stack.push(0);
        self.max_locals_stack.push(c.var_count);
        self.max_temps_stack.push(c.temp_count);
        self.start_method();
        match statements {
            Some(st) => {
                self.eval(s, st);
                let vc = s.cx.o(cframe).var_count;
                let tc = self.g.temp_count();
                let cd = s.nodes.class(n);
                cd.temp_count = tc;
                cd.var_count = vc;
            }
            None => self.start_method(),
        }
        let tc = self.g.temp_count();
        s.nodes.class(n).temp_count = tc;
        self.g.return_();
        self.finish_method(s);
        s.cx.push_scope(iframe);
        self.this_contexts.pop();
        self.this_contexts.push(INSTANCE_THIS);
        let instanceinits = self.instanceinits_sets.last().cloned().unwrap_or_default();
        s.nodes.class(n).instanceinits = instanceinits.clone();
        for ii in instanceinits {
            self.eval(s, ii);
        }
        let ib = s.cx.o(iframe).builder.unwrap();
        let has_ctor = matches!(s.cx.b(ib).kind, BuilderKind::Instance { has_ctor: true, .. });
        if !s.cx.b(ib).is_intrinsic && !has_ctor {
            self.default_constructor(s, n, &rname, pkg);
        }
        self.this_contexts.push(ERROR_THIS);
        s.cx.pop_scope();
        let statics = self.staticfexprs_sets.last().cloned().unwrap_or_default();
        self.cls(s, n).staticfexprs = statics.clone();
        let mut i = 0;
        while i < self.staticfexprs_sets.last().map(|v| v.len()).unwrap_or(0) {
            let f = self.staticfexprs_sets.last().unwrap()[i];
            self.eval(s, f);
            i += 1;
        }
        s.cx.push_scope(iframe);
        self.this_contexts.pop();
        self.fun_name_stack.pop();
        self.max_params_stack.pop();
        self.max_locals_stack.pop();
        self.max_temps_stack.pop();
        let fexprs = self.fexprs_sets.last().cloned().unwrap_or_default();
        s.nodes.class(n).fexprs = fexprs;
        let mut i = 0;
        while i < self.fexprs_sets.last().map(|v| v.len()).unwrap_or(0) {
            let f = self.fexprs_sets.last().unwrap()[i];
            self.eval(s, f);
            i += 1;
        }
        self.fexprs_sets.pop();
        self.private_namespaces.pop();
        self.default_namespaces.pop();
        self.public_namespaces.pop();
        self.protected_namespaces.pop();
        self.static_protected_namespaces.pop();
        self.usednamespaces_sets.pop();
        self.used_def_namespaces_sets.pop();
        self.importednames_sets.pop();
        self.doing_class = false;
        self.this_contexts.pop();
        s.cx.pop_scope();
        let cds = self.clsdefs_of(s, n);
        let sorted = self.sort_class_definitions(s, &cds);
        self.cls(s, n).clsdefs = Some(sorted.clone());
        if !self.found_circular_or_duplicate_class_definition {
            for c in sorted {
                self.eval(s, c);
            }
        }
        self.instanceinits_sets.pop();
        self.staticfexprs_sets.pop();
        s.cx.pop_static_class_scopes(cframe);
        let dn = self.region_name_stack.last().cloned().unwrap_or_default();
        s.nodes.class(n).debug_name = Some(dn.clone());
        if let Some(r) = s.nodes.r(n)
            && let Some(sl) = s.cx.ref_slot_kind(r, K_GET)
        {
            let d = s.cx.intern(&dn);
            s.cx.sm(sl).debug_name = Some(d);
            s.cx.sm(sl).set_const(true);
        }
        self.region_name_stack.pop();
        self.strict_context.pop();
        self.interface_methods = last_interface_methods;
    }

    /// The constructor ASC adds to a class without one.
    fn default_constructor(&mut self, s: &mut Sema, n: NodeId, rname: &str, pkg: Option<NodeId>) {
        let mark = self.unit_mark;
        let made = with_factory(&mut s.ast, &mut s.shared, mark, |f| {
            let id = f.identifier(rname, 0);
            let fname = f.ast().add(Kind::FunctionName { kind: T::Empty, identifier: id }, 0);
            f.ast().set_pos_nonterminal(fname, Some(id), -1);
            let sig = f
                .ast()
                .add(Kind::FunctionSignature { parameter: None, result: None, inits: None, no_anno: false, void_anno: false, is_ctor: false }, 0);
            let fexpr = f.function_common(Some(id), sig, None, 0);
            let pid = f.identifier("public", 0);
            let attrs = f.attribute_list(pid, None);
            (fname, fexpr, attrs, id)
        });
        let (fname, fexpr, attrs, id) = made;
        self.eval(s, attrs);
        // NodeFactory.functionDefinition: qualify the name with the attributes.
        let q = with_factory(&mut s.ast, &mut s.shared, mark, |f| f.qualified_identifier(Some(attrs), rname, 0));
        let _ = id;
        if let Kind::FunctionName { identifier, .. } = s.ast.kind_mut(fname) {
            *identifier = q;
        }
        if let Kind::FunctionCommon(fc) = s.ast.kind_mut(fexpr) {
            fc.identifier = q;
            fc.is_function_definition = true;
        }
        let fdef = s.ast.add(Kind::FunctionDefinition { attrs: Some(attrs), name: fname, fexpr, pkg, binary: false }, 0);
        s.ast.set_pos_nonterminal(fdef, Some(fname), -1);
        self.fun(s, fexpr).def = Some(fdef);
        self.eval(s, fdef);
        let init = self.initializer_statement(s, fdef);
        self.eval(s, init);
        let Kind::ClassDefinition { statements, .. } = *s.ast.kind(n) else {
            return;
        };
        match statements {
            None => {
                let sl = with_factory(&mut s.ast, &mut s.shared, -1, |f| f.statement_list(None, Some(init)));
                if let Kind::ClassDefinition { statements, .. } = s.ast.kind_mut(n) {
                    *statements = Some(sl);
                }
            }
            Some(st) => s.ast.list_items_mut(st).unwrap().insert(0, init),
        }
    }

    /// `BinaryClassDefNode` (and `BinaryInterfaceDefinitionNode`).
    pub(super) fn binary_class_def(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let c = s.nodes.class(n).clone();
        let (cframe, iframe) = (c.cframe.unwrap(), c.iframe.unwrap());
        let node_cx = s.nodes.get(n).and_then(|d| d.cx).unwrap_or(s.cx.cur);
        if self.resolve_inheritance {
            if let Some(br) = c.baseref {
                match s.cx.ref_value(br) {
                    None => {
                        if let Some(last) = self.fa_unresolved_sets.last_mut()
                            && !last.contains(&br)
                        {
                            last.push(br);
                        }
                    }
                    Some(Value::Obj(t)) if s.cx.is_type(t) => {
                        let tb = s.cx.o(t).builder.unwrap();
                        if s.cx.b(tb).is_final || matches!(s.cx.b(tb).kind, BuilderKind::Class { is_interface: true, .. }) {
                        } else {
                            s.cx.inherit_class_slots_static(cframe, iframe, t);
                        }
                    }
                    _ => {}
                }
            }
        } else {
            let saved = s.cx.cur;
            if let Some(br) = c.baseref {
                s.cx.cur = node_cx;
                let bt = s.cx.ref_value(br);
                s.cx.cur = saved;
                // ASC casts the value to TypeValue.
                match bt {
                    Some(Value::Obj(t)) if s.cx.is_type(t) => {
                        let proto = s.cx.td(cframe).prototype.unwrap();
                        s.cx.inherit_class_slots_static(cframe, proto, t);
                    }
                    Some(_) => {
                        s.cx.abort = true;
                        return None;
                    }
                    None => {}
                }
            }
            let Kind::ClassDefinition { interfaces, .. } = *s.ast.kind(n) else {
                return None;
            };
            if let Some(il) = interfaces {
                let values = s.nodes.get(il).map(|d| d.values.clone()).unwrap_or_default();
                let np = self.pos(s, n);
                let is_binary_interface = matches!(s.ast.kind(n), Kind::ClassDefinition { is_interface: true, binary: true, .. });
                for v in values.into_iter().flatten() {
                    let Value::Ref(r) = v else { continue };
                    if s.cx.r(r).slot.is_none() {
                        let mn = s.cx.ref_to_multiname(r);
                        self.error(s, np, kError_UnknownType, &[&mn]);
                        continue;
                    }
                    let ib = s.cx.o(iframe).builder.unwrap();
                    if let BuilderKind::Instance { interface_refs, .. } = &mut s.cx.bm(ib).kind {
                        interface_refs.push(r);
                    }
                    s.cx.cur = node_cx;
                    let v2 = s.cx.ref_value(r);
                    s.cx.cur = saved;
                    if let Some(Value::Obj(t)) = v2
                        && s.cx.is_type(t)
                        && s.cx.is_interface(t)
                        && is_binary_interface
                    {
                        s.cx.inherit_class_slots_static(cframe, iframe, t);
                    }
                }
            }
            s.cx.cur = node_cx;
            if let Some(r) = s.nodes.r(n)
                && let Some(sl) = s.cx.ref_slot_kind(r, K_GET)
            {
                let dn = c.debug_name.as_ref().map(|d| s.cx.intern(d));
                s.cx.sm(sl).debug_name = dn;
                s.cx.sm(sl).set_const(true);
            }
            let last = self.interface_methods.take();
            self.scan_interface_methods(s, n);
            self.process_interface_public_methods(s, iframe);
            self.interface_methods = last;
            let tt = s.cx.type_type();
            let tti = s.cx.default_type_info(tt);
            s.cx.om(cframe).ty = Some(tti);
            s.cx.cur = saved;
        }
        None
    }

    /// `scanInterfaceMethods`.
    fn scan_interface_methods(&mut self, s: &mut Sema, n: NodeId) {
        let iframe = s.nodes.class(n).iframe.unwrap();
        let ifaces = interface_walk_objs(&s.cx, iframe, true);
        if !ifaces.is_empty() {
            self.interface_methods = Some(Names::default());
        }
        let udn = self.cls(s, n).used_def_namespaces;
        for interface_iframe in ifaces {
            let Some(t) = s.cx.o(interface_iframe).ty else {
                continue;
            };
            let interface_cframe = s.cx.tv(t);
            s.cx.nsl_mut(udn).push(interface_cframe);
            let Some(names) = s.cx.o(interface_iframe).names.clone() else {
                continue;
            };
            for e in &names.entries {
                // ObjectValue.compareTo: by name only.
                if s.cx.o(e.ns).name != s.cx.o(interface_cframe).name {
                    continue;
                }
                self.interface_methods_put(s, e.name, interface_cframe, e.ty, 0);
            }
        }
    }

    fn interface_methods_put(&mut self, s: &mut Sema, name: Sym, ns: ObjId, ty: u8, slot: i32) {
        let im = self.interface_methods.take().unwrap_or_default();
        let mut holder = Obj::plain();
        holder.names = Some(im);
        let h = s.cx.alloc_obj(holder);
        s.cx.names_put(h, name, ns, ty, slot);
        self.interface_methods = s.cx.om(h).names.take();
    }

    /// `processInterfacePublicMethods`.
    fn process_interface_public_methods(&mut self, s: &mut Sema, iframe: ObjId) {
        let Some(im) = self.interface_methods.clone() else {
            return;
        };
        let ib = s.cx.o(iframe).builder.unwrap();
        let pns = s.cx.public_namespace();
        for e in &im.entries {
            let (name, ty, ins) = (e.name, e.ty, e.ns);
            let kind = match ty {
                GET_NAMES => K_GET,
                SET_NAMES => K_SET,
                _ => K_EMPTY,
            };
            let slot_id = s.cx.get_slot_index(iframe, if kind == K_EMPTY { K_GET } else { kind }, name, Some(pns));
            if slot_id <= 0 {
                continue;
            }
            let ov = s.cx.b(ib).object_value.unwrap_or(iframe);
            if s.cx.has_name(ov, kind, name, ins) {
                continue;
            }
            match ty {
                GET_NAMES => {
                    s.cx.define_name(iframe, K_GET, name, ins, slot_id);
                    s.cx.bui_name(ib, K_GET, name, ins);
                }
                SET_NAMES => {
                    s.cx.define_name(iframe, K_SET, name, ins, slot_id);
                    s.cx.bui_name(ib, K_SET, name, ins);
                }
                _ => {}
            }
        }
    }

    /// `sortClassDefinitions`: topological order by base class and interfaces.
    pub(super) fn sort_class_definitions(&mut self, s: &mut Sema, clsdefs: &[NodeId]) -> Vec<NodeId> {
        if clsdefs.is_empty() {
            return Vec::new();
        }
        let mut vertex_ids: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut names: Vec<String> = Vec::new();
        let mut map: std::collections::HashMap<String, NodeId> = std::collections::HashMap::new();
        let mut in_degree: Vec<usize> = Vec::new();
        let mut succs: Vec<Vec<usize>> = Vec::new();
        let mut vertex = |nm: &str, names: &mut Vec<String>, in_degree: &mut Vec<usize>, succs: &mut Vec<Vec<usize>>| -> usize {
            if let Some(&i) = vertex_ids.get(nm) {
                return i;
            }
            let i = names.len();
            names.push(nm.to_string());
            in_degree.push(0);
            succs.push(Vec::new());
            vertex_ids.insert(nm.to_string(), i);
            i
        };
        let add_dep = |from: usize, to: usize, in_degree: &mut Vec<usize>, succs: &mut Vec<Vec<usize>>| {
            succs[to].push(from);
            in_degree[from] += 1;
        };
        for &c in clsdefs {
            let cframe = s.nodes.class(c).cframe.unwrap();
            let cb = s.cx.o(cframe).builder.unwrap();
            let cname = match s.cx.b(cb).classname.clone() {
                Some(q) => s.cx.qname_string(&q),
                None => String::new(),
            };
            map.insert(cname.clone(), c);
            let v = vertex(&cname, &mut names, &mut in_degree, &mut succs);
            if let Some(b) = s.cx.td(cframe).baseclass {
                let bn = s.cx.type_name_string(b);
                if bn != "Class" {
                    let d = vertex(&bn, &mut names, &mut in_degree, &mut succs);
                    add_dep(v, d, &mut in_degree, &mut succs);
                }
            }
            let Kind::ClassDefinition { interfaces, .. } = *s.ast.kind(c) else {
                continue;
            };
            if let Some(il) = interfaces {
                let values = s.nodes.get(il).map(|d| d.values.clone()).unwrap_or_default();
                for v2 in values.into_iter().flatten() {
                    if let Value::Ref(r) = v2
                        && let Some(Value::Obj(t)) = s.cx.ref_value(r)
                        && s.cx.is_type(t)
                    {
                        let tb = s.cx.o(t).builder.unwrap();
                        let tn = match s.cx.b(tb).classname.clone() {
                            Some(q) => s.cx.qname_string(&q),
                            None => String::new(),
                        };
                        let d = vertex(&tn, &mut names, &mut in_degree, &mut succs);
                        add_dep(v, d, &mut in_degree, &mut succs);
                    }
                }
            }
        }
        let mut queue: std::collections::VecDeque<usize> = (0..names.len()).filter(|&i| in_degree[i] == 0).collect();
        let mut tsort: Vec<NodeId> = Vec::new();
        while let Some(v) = queue.pop_front() {
            if let Some(&c) = map.get(&names[v]) {
                tsort.push(c);
            }
            for &h in &succs[v] {
                in_degree[h] -= 1;
                if in_degree[h] == 0 {
                    queue.push_back(h);
                }
            }
        }
        if clsdefs.len() > tsort.len() {
            for &c in clsdefs {
                if !tsort.contains(&c) {
                    let cframe = s.nodes.class(c).cframe.unwrap();
                    let cb = s.cx.o(cframe).builder.unwrap();
                    let simple = s.cx.b(cb).classname.as_ref().map(|q| s.cx.str(q.name)).unwrap_or_default();
                    let p = self.pos(s, c);
                    self.error(s, p, kError_CircularReference, &[&simple]);
                    self.found_circular_or_duplicate_class_definition = true;
                }
            }
            clsdefs.to_vec()
        } else {
            tsort
        }
    }
}
