//! FlowAnalyzer: function definitions and function bodies (`FunctionCommonNode`).

use super::defs::FunData;
use super::*;
use crate::sema::abcparse::token_value;
use crate::sema::builder::BuilderKind;
use as3c_syntax::bridge::with_factory;
use as3c_syntax::token::T;

impl FlowAnalyzer {
    fn node_ctx(&self, s: &Sema, n: NodeId) -> usize {
        s.nodes.get(n).and_then(|d| d.cx).unwrap_or(s.cx.cur)
    }

    pub(super) fn function_definition(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let saved = s.cx.cur;
        s.cx.cur = self.node_ctx(s, n);
        let r = self.function_definition_inner(s, n);
        s.cx.cur = saved;
        r
    }

    fn function_definition_inner(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::FunctionDefinition { attrs, name, fexpr, pkg, .. } = *s.ast.kind(n) else {
            return None;
        };
        let Kind::FunctionName { kind: name_kind, identifier } = *s.ast.kind(name) else {
            return None;
        };
        let in_pkg = pkg.is_some() && s.cx.scopes.len() == 1;
        if in_pkg {
            let p = pkg.unwrap();
            let pd = self.pkg(s, p).clone();
            self.public_namespaces.push(pd.public_namespace.unwrap());
            self.default_namespaces.push(pd.internal_namespace.unwrap());
            self.usednamespaces_sets.push(pd.used_namespaces);
            self.used_def_namespaces_sets.push(pd.used_def_namespaces);
            self.importednames_sets.push(pd.imported_names);
            self.set_global_in_package_pub(s, true);
        }
        let p = self.pos(s, n);
        let (mut is_static, mut is_intrinsic, mut is_native, mut is_ctor, mut is_final, mut is_override, mut is_dynamic) =
            (false, false, false, false, false, false, false);
        let is_prototype = self.fundefs.get(&n).map(|d| d.is_prototype).unwrap_or(false);
        let mut namespaces: Vec<ObjId> = Vec::new();
        let mut namespace_ids: Vec<String> = Vec::new();
        if let Some(a) = attrs {
            let ad = s.nodes.attrs(a).clone();
            let ap = self.pos(s, a);
            if ad.has_virtual && ad.has_final {
                self.error(s, ap, kError_FuncIsVirtualAndFinal, &[]);
            }
            if ad.has_static && ad.has_virtual {
                self.error(s, ap, kError_FuncIsStaticAndVirtual, &[]);
            }
            if ad.has_static && ad.has_override {
                self.error(s, ap, kError_FuncIsStaticAndOverride, &[]);
            }
            if ad.has_static && ad.has_dynamic {
                self.error(s, ap, kError_InvalidDynamic, &[]);
            }
            is_static = ad.has_static;
            is_intrinsic = ad.has_intrinsic;
            is_native = ad.has_native;
            is_dynamic = ad.has_dynamic;
            is_final = if is_static { true } else { ad.has_final };
            is_override = ad.has_override;
        }
        self.compute_namespaces(s, attrs, &mut namespaces, &mut namespace_ids);
        if let Some(a) = attrs
            && pkg.is_none()
            && s.cx.scopes.len() == 1
            && s.ast.has_attribute(a, "public").unwrap_or(false)
        {
            let ap = self.pos(s, a);
            self.error(s, ap, kError_InvalidPublic, &[]);
        }
        let iname = s.ast.ident_name(identifier).unwrap_or("").to_string();
        let ipos = s.ast.pos(identifier) as i32;
        let mark = -1;
        let init: Result<NodeId, as3c_syntax::diag::Abort> = with_factory(&mut s.ast, &mut s.shared, mark, |f| {
            let q = f.qualified_identifier(attrs, &iname, ipos);
            let a = f.assignment_expression(q, T::Const, Some(fexpr))?;
            Ok(f.expression_statement(a))
        });
        let Ok(init) = init else {
            s.cx.abort = true;
            return None;
        };
        if let Kind::ExpressionStatement { is_var_stmt, .. } = s.ast.kind_mut(init) {
            *is_var_stmt = true;
        }
        self.fun_def(n).init = Some(init);
        let is_first_time = s.nodes.r(n).is_none();
        let v = self.eval(s, identifier);
        let r = v.and_then(Value::as_ref);
        s.nodes.d(n).r = r;
        let Some(r) = r else {
            s.cx.abort = true;
            return None;
        };
        self.fun(s, fexpr).namespace_ids = namespace_ids.clone();
        let Some(obj) = self.variable_definition_scope(s) else {
            s.cx.abort = true;
            return None;
        };
        let bui = s.cx.o(obj).builder.unwrap();
        let rname = s.cx.str(s.cx.r(r).name);
        let dn = s.cx.debug_name(self.region_name_stack.last().unwrap(), &rname, Some(&namespace_ids), token_value(name_kind));
        self.region_name_stack.push(dn);
        let cname = self.fun_name_stack.last().cloned().unwrap_or_default();
        if cname == rname {
            if s.cx.b(bui).is_instance() {
                is_ctor = true;
                let c = s.cx.intern("$construct");
                s.cx.rm(r).name = c;
                is_final = true;
                let pns = s.cx.public_namespace();
                namespaces.push(pns);
            } else {
                self.error(s, p, kError_ConstructorsMustBeInstanceMethods, &[]);
            }
            if name_kind == T::Set || name_kind == T::Get {
                self.error(s, p, kError_ConstructorCannnotBeGetterSetter, &[]);
            }
            if let Some(a) = attrs {
                let pns = s.cx.public_namespace();
                let ans = s.nodes.attrs(a).namespaces.clone();
                for ns in ans {
                    if ns != pns {
                        self.error(s, p, kError_ConstructorMustBePublic, &[]);
                        break;
                    }
                }
            }
        }
        if s.cx.b(bui).is_activation() && (name_kind == T::Set || name_kind == T::Get) {
            self.error(s, p, kError_InvalidNestedAccessor, &[]);
        }
        let mut is_interface_method = false;
        let mut is_instance_method = false;
        if s.cx.b(bui).is_instance() {
            is_instance_method = true;
            is_interface_method = match s.cx.o(obj).ty {
                Some(t) => s.cx.ti_is_interface(t),
                None => false,
            };
        } else if matches!(s.cx.b(bui).kind, BuilderKind::Class { is_interface: true, .. }) {
            is_interface_method = true;
        }
        let user_body = match s.ast.kind(fexpr) {
            Kind::FunctionCommon(fc) => fc.user_body,
            _ => false,
        };
        if is_interface_method || is_native {
            if is_interface_method && is_native {
                self.error(s, p, kError_InvalidInterfaceNative, &[]);
            }
            if user_body {
                self.error(s, p, if is_interface_method { kError_InterfaceMethodWithBody } else { kError_NativeMethodWithBody }, &[]);
            }
        } else if !user_body && !is_ctor && !is_native && !is_dynamic {
            self.error(s, p, kError_FunctionWithoutBody, &[]);
        }
        let rname = s.cx.str(s.cx.r(r).name);
        if let Some(a) = attrs {
            let ad = s.nodes.attrs(a).clone();
            if ad.has_final && (!is_instance_method || is_interface_method) {
                self.error(s, p, kError_InvalidFinalUsage, &[]);
            }
            if is_interface_method && (ad.has_private || ad.has_protected || ad.has_internal || ad.has_public) && rname != "$construct" {
                self.error(s, p, kError_BadAccessInterfaceMember, &[]);
            }
        }
        if is_static && is_interface_method {
            self.error(s, p, kError_InvalidStatic, &[]);
        }
        let pns = s.cx.public_namespace();
        if is_interface_method {
            if let Some(a) = attrs
                && s.nodes.attrs(a).user_namespace.is_some()
            {
                self.error(s, p, kError_InterfaceNamespaceAttribute, &[]);
            }
        } else if let Some(im) = &self.interface_methods
            && !im.is_empty()
            && namespaces.contains(&pns)
        {
            let ty = if name_kind == T::Set { SET_NAMES } else { GET_NAMES };
            let rn = s.cx.r(r).name;
            let im = im.clone();
            let mut tmp = Obj::plain();
            tmp.names = Some(im);
            let holder = s.cx.alloc_obj(tmp);
            if let Some(q) = s.cx.names_qualifiers(holder, rn, ty) {
                for (ns, _) in q {
                    namespaces.push(ns);
                    namespace_ids.push(s.cx.str(s.cx.o(ns).name));
                }
            }
        }
        let mut slot_id: i32 = -1;
        let kind_tok = if name_kind == T::Set { K_SET } else { K_GET };
        let user_ns = attrs.and_then(|a| s.nodes.get(a).and_then(|d| d.attrs.as_ref()).and_then(|x| x.user_namespace));
        let odn: Vec<ObjId> = if user_ns.is_some() { namespaces.clone() } else { s.cx.nsl(*self.used_def_namespaces_sets.last().unwrap()).to_vec() };
        let rn = s.cx.r(r).name;
        let mut odn2 = odn.clone();
        let has = s.cx.has_names(obj, kind_tok, rn, &mut odn2, true);
        let nt = s.cx.no_type();
        let nk = token_value(name_kind);
        match has {
            Some(has) => {
                if s.cx.b(bui).is_instance() {
                    slot_id = s.cx.get_slot_index(obj, kind_tok, rn, has.last().copied());
                    let implied_id = s.cx.get_implicit_index(obj, slot_id, K_EMPTY);
                    if implied_id >= 0 {
                        if !is_ctor && !namespaces_contains(&namespaces, &has) {
                            let both_protected =
                                namespaces.len() == 1 && has.len() == 1 && s.cx.o(namespaces[0]).is_protected() && s.cx.o(has[0]).is_protected();
                            if !both_protected {
                                self.error(s, p, kError_IncompatibleOverride, &[]);
                            }
                        }
                        let overridden_kind = if slot_id == implied_id { kind_tok } else { K_EMPTY };
                        if overridden_kind != nk && !is_ctor {
                            self.error(s, p, kError_IncompatibleOverride, &[]);
                        }
                        let Some(slot) = s.cx.get_slot(obj, implied_id) else {
                            s.cx.abort = true;
                            return None;
                        };
                        is_dynamic = s.cx.s(slot).is_intrinsic();
                        let method_id = s.cx.s(slot).method_id();
                        if s.cx.s(slot).is_final() && !is_ctor {
                            if name_kind == T::Set || name_kind == T::Get {
                                self.error(s, p, kError_OverrideFinalAccessor, &[]);
                            } else {
                                self.error(s, p, kError_FinalMethodRedefinition, &[]);
                            }
                        }
                        if s.cx.s(slot).declared_by == Some(obj) {
                            self.error(s, p, kError_DuplicateFunction, &[]);
                        } else if is_prototype || is_dynamic {
                            is_override = true;
                        } else if !is_override && !is_ctor {
                            self.error(s, p, kError_OverrideOfFuncNotMarkedForOverride, &[]);
                        }
                        slot_id = match name_kind {
                            T::Get => s.cx.explicit_get(obj, rn, &namespaces, Some(nt), is_final, is_override, -1, method_id, -1),
                            T::Set => s.cx.explicit_set(obj, rn, &namespaces, Some(nt), is_final, is_override, -1, method_id),
                            _ => s.cx.explicit_call(obj, rn, &namespaces, Some(nt), is_final, is_override, -1, method_id, -1),
                        };
                        if !is_ctor {
                            let ii = s.cx.get_implicit_index(obj, slot_id, K_EMPTY);
                            if let Some(os) = s.cx.get_slot(obj, ii) {
                                s.cx.sm(os).overridden_slot = Some(slot);
                            }
                        }
                    }
                } else if s.cx.b(bui).is_class() {
                    self.error(s, p, kError_DuplicateFunction, &[]);
                } else if s.cx.b(bui).is_global() && (pkg.is_some() || namespaces.first() != has.first()) && is_first_time {
                    self.error(s, p, kError_DuplicateFunction, &[]);
                } else if s.cx.use_static_semantics && is_first_time {
                    self.error(s, p, kError_DuplicateFunction, &[]);
                } else {
                    slot_id = s.cx.get_slot_index(obj, K_GET, rn, has.first().copied());
                }
            }
            None => {
                if is_override && !is_ctor {
                    if is_interface_method {
                        self.error(s, p, kError_InvalidOverrideUsage, &[]);
                    } else {
                        let n0 = namespaces[0];
                        let un = match &s.cx.o(n0).kind {
                            ObjKind::Namespace(d) => d.unresolved.as_ref().map(|u| (u.resolved, u.node)),
                            _ => None,
                        };
                        match un {
                            Some((false, Some(unode))) => {
                                let up = self.pos(s, unode);
                                self.error(s, up, kError_Unknown_Namespace, &[]);
                            }
                            _ => self.error(s, p, kError_OverrideNotFound, &[]),
                        }
                    }
                }
                let rns = s.cx.str(rn);
                match name_kind {
                    T::Get => {
                        let mn = s.cx.intern(&format!("{rns}$get"));
                        let method_id = s.cx.bui_method(bui, obj, mn, &namespaces, is_intrinsic);
                        slot_id = s.cx.explicit_get(obj, rn, &namespaces, Some(nt), is_final, is_override, -1, method_id, -1);
                    }
                    T::Set => {
                        let mn = s.cx.intern(&format!("{rns}$set"));
                        let method_id = s.cx.bui_method(bui, obj, mn, &namespaces, is_intrinsic);
                        slot_id = s.cx.explicit_set(obj, rn, &namespaces, Some(nt), is_final, is_override, -1, method_id);
                    }
                    _ => {
                        let method_id = s.cx.bui_method(bui, obj, rn, &namespaces, is_intrinsic);
                        slot_id = s.cx.explicit_call(obj, rn, &namespaces, Some(nt), is_final, is_override, -1, method_id, -1);
                    }
                }
            }
        }
        if !is_intrinsic && slot_id >= 0 {
            self.fun(s, fexpr).native = is_native;
            self.fun(s, fexpr).kind = nk;
            let Some(slot) = s.cx.get_slot(obj, slot_id) else {
                s.cx.abort = true;
                return None;
            };
            let v = self.eval(s, fexpr);
            let v = self.value_of(s, v);
            let ov = v.and_then(Value::obj);
            s.cx.sm(slot).set_value(ov.map(Value::Obj));
            if let Some(fo) = ov {
                let internal = match s.ast.kind(fexpr) {
                    Kind::FunctionCommon(fc) => fc.internal_name.clone(),
                    _ => String::new(),
                };
                let isym = s.cx.intern(&internal);
                if is_ctor {
                    if let BuilderKind::Instance { has_ctor, ctor_name, .. } = &mut s.cx.bm(bui).kind {
                        *has_ctor = true;
                        *ctor_name = Some(isym);
                    } else {
                        self.error(s, p, kError_ConstructorsMustBeInstanceMethods, &[]);
                    }
                }
                let ii = s.cx.get_implicit_index(obj, slot_id, K_EMPTY);
                if let Some(is) = s.cx.get_slot(obj, ii) {
                    s.cx.sm(is).set_method_name(isym);
                    s.cx.sm(is).set_intrinsic(is_dynamic);
                }
                s.cx.om(fo).name = isym;
            }
            let dn = self.region_name_stack.last().cloned().unwrap_or_default();
            self.fun(s, fexpr).debug_name = dn;
        }
        self.region_name_stack.pop();
        if in_pkg {
            self.usednamespaces_sets.pop();
            self.used_def_namespaces_sets.pop();
            self.importednames_sets.pop();
            self.public_namespaces.pop();
            self.default_namespaces.pop();
            self.set_global_in_package_pub(s, false);
        }
        if self.fundefs.get(&n).map(|d| d.needs_init).unwrap_or(false) {
            if in_pkg {
                let p = pkg.unwrap();
                let pd = self.pkg(s, p).clone();
                self.usednamespaces_sets.push(pd.used_namespaces);
                self.used_def_namespaces_sets.push(pd.used_def_namespaces);
                self.importednames_sets.push(pd.imported_names);
                self.public_namespaces.push(pd.public_namespace.unwrap());
                self.default_namespaces.push(pd.internal_namespace.unwrap());
                self.set_global_in_package_pub(s, true);
            }
            self.eval(s, init);
            if in_pkg {
                self.public_namespaces.pop();
                self.default_namespaces.pop();
                self.usednamespaces_sets.pop();
                self.used_def_namespaces_sets.pop();
                self.importednames_sets.pop();
                self.set_global_in_package_pub(s, false);
            }
        }
        None
    }

    fn set_global_in_package_pub(&self, s: &mut Sema, v: bool) {
        let scope = s.cx.scope();
        if let Some(b) = s.cx.o(scope).builder
            && let BuilderKind::Global { is_in_package } = &mut s.cx.bm(b).kind
        {
            *is_in_package = v;
        }
    }

    /// `FunctionCommonNode`.
    pub(super) fn function_common(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let saved_cur = s.cx.cur;
        s.cx.cur = self.node_ctx(s, n);
        let r = self.function_common_inner(s, n);
        s.cx.cur = saved_cur;
        r
    }

    fn function_common_inner(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::FunctionCommon(fc) = s.ast.kind(n).clone() else {
            return None;
        };
        self.fun(s, n);
        let def = self.funs.get(&n).and_then(|f| f.def);
        let pkgdef = def.and_then(|d| match s.ast.kind(d) {
            Kind::FunctionDefinition { pkg, .. } => *pkg,
            _ => None,
        });
        let pkg_pushed = pkgdef.is_some() && s.cx.scopes.len() == 1;
        if pkg_pushed {
            let pd = self.pkg(s, pkgdef.unwrap()).clone();
            self.public_namespaces.push(pd.public_namespace.unwrap());
            self.default_namespaces.push(pd.internal_namespace.unwrap());
            self.usednamespaces_sets.push(pd.used_namespaces);
            self.used_def_namespaces_sets.push(pd.used_def_namespaces);
            self.importednames_sets.push(pd.imported_names);
        }
        let saved_with = s.cx.with_depth;
        let fd = self.funs.get(&n).cloned().unwrap();
        if fd.with_depth != -1 {
            s.cx.with_depth = fd.with_depth;
        }
        let saved_scopes = fd.scope_chain.clone().map(|sc| std::mem::replace(&mut s.cx.scopes, sc));
        if fd.fun.is_none() {
            let used = *self.usednamespaces_sets.last().unwrap();
            let un = match fd.used_namespaces {
                Some(u) => u,
                None => s.cx.new_nss(Vec::new()),
            };
            let add = s.cx.nsl(used).to_vec();
            s.cx.nsl_mut(un).extend(add);
            let imn = match fd.imported_names {
                Some(m) => m,
                None => self.new_mn(),
            };
            let cur_imn = *self.importednames_sets.last().unwrap();
            self.mn_put_all(s, imn, cur_imn);
            let private = self.private_namespaces.last().copied();
            let default = self.default_namespaces.last().copied();
            let pns = s.cx.public_namespace();
            let fb = s.cx.new_builder(BuilderKind::Function, None);
            let ft = s.cx.function_type();
            let fun = s.cx.new_obj_built(fb, Some(ft));
            {
                let f = self.fun(s, n);
                f.used_namespaces = Some(un);
                f.imported_names = Some(imn);
                f.private_namespace = private;
                f.default_namespace = default;
                f.public_namespace = Some(pns);
                f.fun = Some(fun);
            }
            let ident_name = s.ast.ident_name(fc.identifier).unwrap_or("").to_string();
            let mut is_named_anon = false;
            if !fc.is_function_definition && ident_name != "anonymous" && fc.user_body {
                is_named_anon = true;
                self.fun(s, n).named_inner_func = true;
                let sym = s.cx.intern(&ident_name);
                let method_id = s.cx.bui_method(fb, fun, sym, &[pns], false);
                let nt = s.cx.no_type();
                s.cx.explicit_call(fun, sym, &[pns], Some(nt), false, false, -1, method_id, -1);
                s.cx.push_scope(fun);
            }
            if s.cx.with_depth != -1 {
                let wd = s.cx.with_depth;
                self.fun(s, n).with_depth = wd;
            }
            for i in (0..s.cx.scopes.len()).rev() {
                let scope = s.cx.scopes[i];
                if let Some(b) = s.cx.o(scope).builder
                    && (s.cx.b(b).is_catch() || s.cx.b(b).is_with() || s.cx.b(b).is_activation())
                {
                    let chain = s.cx.scopes.clone();
                    self.fun(s, n).scope_chain = Some(chain);
                    break;
                }
            }
            if is_named_anon {
                s.cx.pop_scope();
            }
            let scope = s.cx.scope();
            let is_class = s.cx.o(scope).builder.map(|b| s.cx.b(b).is_class()).unwrap_or(false);
            let set = if is_class { self.staticfexprs_sets.last_mut().unwrap() } else { self.fexprs_sets.last_mut().unwrap() };
            if !set.contains(&n) {
                set.push(n);
            }
        } else if self.doing_method {
        } else if s.nodes.r(n).is_none() {
            self.function_body(s, n, &fc);
        }
        if let Some(sc) = saved_scopes {
            s.cx.scopes = sc;
        }
        s.cx.with_depth = saved_with;
        if pkg_pushed {
            self.public_namespaces.pop();
            self.default_namespaces.pop();
            self.usednamespaces_sets.pop();
            self.used_def_namespaces_sets.pop();
            self.importednames_sets.pop();
        }
        self.funs.get(&n).and_then(|f| f.fun).map(Value::Obj)
    }

    /// The `node.ref == null` branch of FunctionCommonNode: analyze the body.
    fn function_body(&mut self, s: &mut Sema, n: NodeId, fc: &as3c_syntax::ast::FunctionCommon) {
        let fd: FunData = self.funs.get(&n).cloned().unwrap();
        if let Some(u) = fd.used_namespaces {
            self.usednamespaces_sets.push(u);
        }
        if let Some(m) = fd.imported_names {
            self.importednames_sets.push(m);
        }
        self.fexprs_sets.push(Vec::new());
        self.staticfexprs_sets.push(Vec::new());
        self.instanceinits_sets.push(Vec::new());
        let v = self.eval(s, fc.identifier);
        let r = v.and_then(Value::as_ref);
        s.nodes.d(n).r = r;
        let Some(r) = r else {
            s.cx.abort = true;
            return;
        };
        let fun = fd.fun.unwrap();
        let isym = s.cx.intern(&fc.internal_name);
        s.cx.om(fun).name = isym;
        let rn = s.cx.str(s.cx.r(r).name);
        let dn = s.cx.debug_name(self.region_name_stack.last().unwrap(), &rn, Some(&fd.namespace_ids), fd.kind);
        self.region_name_stack.push(dn);
        let ab = s.cx.new_builder(BuilderKind::Activation, None);
        let nt = s.cx.no_type();
        let act = s.cx.new_obj_built(ab, Some(nt));
        s.cx.om(fun).activation = Some(act);
        {
            let top = s.cx.scope_at(s.cx.scopes.len() as i32 - 1).unwrap();
            let cn = s.cx.o(top).builder.and_then(|b| s.cx.b(b).classname.clone());
            s.cx.bm(ab).classname = cn;
            s.cx.om(act).name = isym;
        }
        s.cx.push_scope(act);
        self.fun_name_stack.push(fc.internal_name.clone());
        // `signature.size()`: rest parameters do not count.
        let sig_size = match s.ast.kind(fc.signature) {
            Kind::FunctionSignature { parameter: Some(p), .. } => {
                s.ast.list_items(*p).iter().filter(|&&i| !matches!(s.ast.kind(i), Kind::Parameter { is_rest: true, .. })).count() as i32
            }
            _ => 0,
        };
        self.max_params_stack.push(sig_size);
        let has_body = fc.body.is_some();
        self.max_locals_stack.push(if has_body { fd.var_count } else { 0 });
        self.max_temps_stack.push(if has_body { fd.temp_count } else { 0 });
        self.with_used_stack.push(0);
        self.exceptions_used_stack.push(0);
        self.flush_unresolved(UnresolvedSet::Rt);
        self.eval(s, fc.signature);
        self.flush_unresolved(UnresolvedSet::Ce);
        let obj = s.cx.scope_at(s.cx.scopes.len() as i32 - 1).unwrap();
        let needs = self.funs.get(&n).map(|f| f.needs_arguments).unwrap_or(0);
        if needs & METHOD_ARGUMENTS != 0 {
            let ns = self.funs.get(&n).and_then(|f| f.default_namespace).unwrap();
            let args = s.cx.intern("arguments");
            if !s.cx.has_name(obj, K_GET, args, ns) {
                let var_id = s.cx.bui_variable(obj);
                let at = s.cx.array_type();
                s.cx.explicit_var_1(obj, args, ns, Some(at), -1, -1, var_id);
            } else {
                self.fun(s, n).needs_arguments ^= METHOD_ARGUMENTS;
            }
        }
        let is_constructor = s.cx.str(s.cx.r(r).name) == "$construct";
        let (result, inits) = match s.ast.kind(fc.signature) {
            Kind::FunctionSignature { result, inits, .. } => (*result, *inits),
            _ => (None, None),
        };
        if is_constructor && result.is_some() {
            let p = self.pos(s, n);
            self.error(s, p, kError_CtorWithReturnType, &[]);
        }
        if let Some(body) = fc.body {
            if !fc.is_function_definition {
                self.this_contexts.push(GLOBAL_THIS);
            }
            self.super_context.push(if is_constructor { SUPER_STATEMENT } else { SUPER_ERROR });
            if let Some(i) = inits {
                let depth = s.cx.scopes.len() as i32;
                let iframe = s.cx.scope_at(depth - 2).unwrap();
                let is_inst = s.cx.o(iframe).builder.map(|b| s.cx.b(b).is_instance()).unwrap_or(false);
                if is_inst {
                    s.cx.om(iframe).init_only_view = true;
                }
                self.this_contexts.push(INIT_THIS);
                self.eval(s, i);
                self.this_contexts.pop();
                if is_inst {
                    s.cx.om(iframe).init_only_view = false;
                }
            }
            if is_constructor && s.cx.dialect_is(11) {
                *self.super_context.last_mut().unwrap() = SUPER_ERROR_ES4;
            }
            self.eval(s, body);
            let tc = self.g.temp_count();
            let vc = s.cx.o(act).var_count - sig_size;
            let f = self.fun(s, n);
            f.temp_count = tc;
            f.var_count = vc;
            self.super_context.pop();
            if !fc.is_function_definition {
                self.this_contexts.pop();
            }
        } else {
            self.start_method();
        }
        self.finish_method(s);
        if *self.with_used_stack.last().unwrap() != 0 {
            self.fun(s, n).with_used = true;
        }
        self.with_used_stack.pop();
        if *self.exceptions_used_stack.last().unwrap() != 0 {
            self.fun(s, n).exceptions_used = true;
        }
        self.exceptions_used_stack.pop();
        self.fun_name_stack.pop();
        let fexprs = self.fexprs_sets.last().cloned().unwrap_or_default();
        self.fun(s, n).fexprs = fexprs.clone();
        self.this_contexts.push(GLOBAL_THIS);
        // ASC iterates the list object, which nested evaluations may extend.
        let mut i = 0;
        while i < self.fexprs_sets.last().map(|v| v.len()).unwrap_or(0) {
            let fe = self.fexprs_sets.last().unwrap()[i];
            self.eval(s, fe);
            i += 1;
        }
        self.this_contexts.pop();
        self.instanceinits_sets.pop();
        self.staticfexprs_sets.pop();
        self.fexprs_sets.pop();
        s.cx.pop_scope();
        self.region_name_stack.pop();
        self.usednamespaces_sets.pop();
        self.importednames_sets.pop();
    }
}

/// ActionBlockConstants.METHOD_Arguments.
const METHOD_ARGUMENTS: u32 = 0x01;

/// `namespacesContains(outer, inner)`.
fn namespaces_contains(outer: &[ObjId], inner: &[ObjId]) -> bool {
    inner.iter().all(|i| outer.contains(i))
}
