//! FlowAnalyzer: packages, variables, functions and parameters.

use super::*;
use crate::sema::builder::BuilderKind;
use as3c_syntax::bridge::with_factory;
use as3c_syntax::token::T;

/// `PackageDefinitionNode` fields.
#[derive(Debug, Clone)]
pub struct PkgData {
    pub public_namespace: Option<ObjId>,
    pub internal_namespace: Option<ObjId>,
    pub used_namespaces: NssId,
    pub used_def_namespaces: NssId,
    pub imported_names: MnId,
    pub in_this_pkg: bool,
}

/// `FunctionCommonNode` fields.
#[derive(Debug, Clone, Default)]
pub struct FunData {
    pub fun: Option<ObjId>,
    pub with_depth: i32,
    pub scope_chain: Option<Vec<ObjId>>,
    pub used_namespaces: Option<NssId>,
    pub imported_names: Option<MnId>,
    pub private_namespace: Option<ObjId>,
    pub default_namespace: Option<ObjId>,
    pub public_namespace: Option<ObjId>,
    pub namespace_ids: Vec<String>,
    /// The function kind token as ASC stores it (`K_GET`, `K_SET`, `K_EMPTY`).
    pub kind: i32,
    pub var_count: i32,
    pub temp_count: i32,
    pub debug_name: String,
    pub needs_arguments: u32,
    pub named_inner_func: bool,
    pub with_used: bool,
    pub exceptions_used: bool,
    pub native: bool,
    pub fexprs: Vec<NodeId>,
    /// The FunctionDefinitionNode this is the body of (`node.def`).
    pub def: Option<NodeId>,
    pub initialized: bool,
}

/// `FunctionDefinitionNode` fields.
#[derive(Debug, Clone, Default)]
pub struct FunDefData {
    pub init: Option<NodeId>,
    pub needs_init: bool,
    pub is_prototype: bool,
}

/// `NamespaceDefinitionNode` fields.
#[derive(Debug, Clone, Default)]
pub struct NsDefData {
    pub needs_init: bool,
}

impl FlowAnalyzer {
    pub(super) fn fun(&mut self, s: &Sema, n: NodeId) -> &mut FunData {
        let needs = match s.ast.kind(n) {
            Kind::FunctionCommon(fc) => fc.needs_arguments,
            _ => 0,
        };
        self.funs.entry(n).or_insert_with(|| FunData {
            with_depth: -1,
            kind: K_EMPTY,
            needs_arguments: needs,
            initialized: true,
            ..Default::default()
        })
    }

    pub fn set_function_def(&mut self, s: &Sema, fexpr: NodeId, def: NodeId) {
        self.fun(s, fexpr).def = Some(def);
    }

    pub(super) fn fun_def(&mut self, n: NodeId) -> &mut FunDefData {
        self.fundefs.entry(n).or_default()
    }

    pub(super) fn ns_def(&mut self, n: NodeId) -> &mut NsDefData {
        self.nsdefs.entry(n).or_default()
    }

    pub(super) fn pkg(&mut self, s: &mut Sema, n: NodeId) -> &mut PkgData {
        if !self.pkgs.contains_key(&n) {
            let un = s.cx.new_nss(Vec::new());
            let udn = s.cx.new_nss(Vec::new());
            let mn = self.new_mn();
            self.pkgs.insert(
                n,
                PkgData {
                    public_namespace: None,
                    internal_namespace: None,
                    used_namespaces: un,
                    used_def_namespaces: udn,
                    imported_names: mn,
                    in_this_pkg: false,
                },
            );
        }
        self.pkgs.get_mut(&n).unwrap()
    }

    fn push_pkg_namespaces(&mut self, s: &mut Sema, pkg: NodeId) {
        let p = self.pkg(s, pkg).clone();
        self.public_namespaces.push(p.public_namespace.unwrap());
        self.default_namespaces.push(p.internal_namespace.unwrap());
        self.usednamespaces_sets.push(p.used_namespaces);
        self.used_def_namespaces_sets.push(p.used_def_namespaces);
        self.importednames_sets.push(p.imported_names);
    }

    fn pop_pkg_namespaces(&mut self) {
        self.public_namespaces.pop();
        self.default_namespaces.pop();
        self.usednamespaces_sets.pop();
        self.used_def_namespaces_sets.pop();
        self.importednames_sets.pop();
    }

    // ---------------------------------------------------------------- packages

    pub(super) fn package_definition(&mut self, s: &mut Sema, n: NodeId, name: NodeId) -> Option<Value> {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let r = self.package_definition_inner(s, n, name);
        s.cx.cur = saved;
        r
    }

    fn package_definition_inner(&mut self, s: &mut Sema, n: NodeId, name: NodeId) -> Option<Value> {
        if self.pkg(s, n).public_namespace.is_none() {
            if self.doing_package && !*self.import_context.last().unwrap() {
                let p = self.pos(s, n);
                self.error(s, p, kError_NestedPackage, &[]);
                return None;
            }
            if s.nodes.r(n).is_none() {
                let v = self.eval(s, name);
                // ASC casts the value to ReferenceValue.
                match v {
                    Some(Value::Ref(r)) => s.nodes.d(n).r = Some(r),
                    _ => {
                        s.cx.abort = true;
                        return None;
                    }
                }
            }
            let r = s.nodes.r(n).unwrap();
            let rn = s.cx.r(r).name;
            let pubns = s.cx.get_namespace(rn, NS_PUBLIC);
            s.cx.om(pubns).set_package(true);
            let intns = s.cx.get_namespace(rn, NS_INTERNAL);
            let lfn = self.local_file_namespace.unwrap();
            let pns = s.cx.public_namespace();
            let p = self.pkg(s, n);
            p.public_namespace = Some(pubns);
            p.internal_namespace = Some(intns);
            let (un, udn) = (p.used_namespaces, p.used_def_namespaces);
            s.cx.nsl_mut(un).push(lfn);
            s.cx.nsl_mut(udn).push(lfn);
            s.cx.nsl_mut(un).push(pns);
            s.cx.nsl_mut(udn).push(pns);
            if pns != pubns {
                s.cx.nsl_mut(un).push(pubns);
                s.cx.nsl_mut(udn).push(pubns);
            }
            s.cx.nsl_mut(un).push(intns);
            s.cx.nsl_mut(udn).push(intns);
        } else if !self.pkg(s, n).in_this_pkg {
            self.pkg(s, n).in_this_pkg = true;
            self.this_contexts.push(PACKAGE_THIS);
            self.super_context.push(SUPER_ERROR);
            self.strict_context.push(true);
            self.push_pkg_namespaces(s, n);
        } else {
            self.pkg(s, n).in_this_pkg = false;
            self.this_contexts.pop();
            self.super_context.pop();
            self.strict_context.pop();
            self.usednamespaces_sets.pop();
            self.used_def_namespaces_sets.pop();
            self.importednames_sets.pop();
            self.default_namespaces.pop();
            self.public_namespaces.pop();
        }
        None
    }

    /// `PackageIdentifiersNode`: a reference whose name is the dotted package name.
    pub(super) fn package_identifiers(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let pns = s.cx.public_namespace();
        let r = s.cx.new_ref(None, Sym::EMPTY, Some(pns), K_GET);
        s.cx.rm(r).src_position = self.pos(s, n);
        let part = self.pkg_part(s, n);
        let sym = s.cx.intern(&part);
        s.cx.rm(r).name = sym;
        Some(Value::Ref(r))
    }

    /// `PackageIdentifiersNode.pkg_part`: the identifiers joined with dots.
    pub(super) fn pkg_part(&self, s: &Sema, n: NodeId) -> String {
        match s.ast.kind(n) {
            Kind::PackageIdentifiers { list, is_definition } => {
                let n = if *is_definition { list.len().saturating_sub(1) } else { list.len() };
                list[..n].iter().map(|&i| s.ast.ident_name(i).unwrap_or("").to_string()).collect::<Vec<_>>().join(".")
            }
            _ => String::new(),
        }
    }

    // ---------------------------------------------------------------- variables

    /// `getVariableDefinitionScope`: the innermost scope whose builder has a register offset.
    pub(super) fn variable_definition_scope(&self, s: &Sema) -> Option<ObjId> {
        for &scope in s.cx.scopes.iter().rev() {
            if let Some(b) = s.cx.o(scope).builder
                && s.cx.b(b).has_register_offset()
            {
                return Some(scope);
            }
        }
        None
    }

    pub(super) fn variable_definition(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::VariableDefinition { attrs, list, pkg, .. } = *s.ast.kind(n) else {
            return None;
        };
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let in_pkg = pkg.is_some() && s.cx.scopes.len() == 1;
        if in_pkg {
            self.push_pkg_namespaces(s, pkg.unwrap());
        }
        let (mut is_static, mut is_final, mut is_dynamic, mut is_override) = (false, false, false, false);
        if let Some(a) = attrs {
            let ad = s.nodes.attrs(a);
            is_static = ad.has_static;
            is_final = ad.has_final;
            is_dynamic = ad.has_dynamic;
            is_override = ad.has_override;
        }
        let cb = self.class_builder_on_scope_chain(s);
        let p = self.pos(s, n);
        if let Some(b) = cb
            && matches!(s.cx.b(b).kind, BuilderKind::Class { is_interface: true, .. })
        {
            self.error(s, p, kError_VarInInterface, &[]);
        }
        if is_dynamic {
            self.error(s, p, kError_InvalidDynamic, &[]);
        }
        if is_final {
            self.error(s, p, kError_InvalidFinalUsage, &[]);
        }
        if is_override {
            self.error(s, p, kError_InvalidOverrideUsage, &[]);
        }
        let mut val = None;
        if is_static {
            if cb.is_some() {
                val = self.eval(s, list);
            } else {
                let ap = self.pos(s, attrs.unwrap());
                self.error(s, ap, kError_InvalidStatic, &[]);
            }
        } else {
            val = self.eval(s, list);
        }
        if in_pkg {
            self.pop_pkg_namespaces();
        }
        s.cx.cur = saved;
        val
    }

    /// `computeNamespaces`.
    pub(super) fn compute_namespaces(&mut self, s: &mut Sema, attrs: Option<NodeId>, namespaces: &mut Vec<ObjId>, namespace_ids: &mut Vec<String>) {
        let Some(a) = attrs else {
            let d = *self.default_namespaces.last().unwrap();
            namespace_ids.push(s.cx.str(s.cx.o(d).name));
            namespaces.push(d);
            return;
        };
        let ad = s.nodes.attrs(a).clone();
        let pns = s.cx.public_namespace();
        let push = |s: &mut Sema, ns: ObjId, id: String| {
            let x = s.nodes.attrs(a);
            x.namespaces.push(ns);
            x.namespace_ids.push(id);
        };
        if ad.has_private {
            match self.private_namespaces.last().copied() {
                None => {
                    let p = self.pos(s, a);
                    self.error(s, p, kError_InvalidPrivate, &[]);
                    push(s, pns, "private".into());
                }
                Some(x) => push(s, x, "private".into()),
            }
        } else if ad.has_protected {
            let scope = s.cx.scope();
            let is_inst = s.cx.o(scope).builder.map(|b| s.cx.b(b).is_instance()).unwrap_or(false);
            let stack = if is_inst { self.protected_namespaces.last().copied() } else { self.static_protected_namespaces.last().copied() };
            match stack {
                None => {
                    let p = self.pos(s, a);
                    self.error(s, p, kError_InvalidProtected, &[]);
                    push(s, pns, "protected".into());
                }
                Some(x) => push(s, x, "protected".into()),
            }
        } else if ad.has_public {
            match self.public_namespaces.last().copied() {
                None => {
                    let nm = s.cx.str(s.cx.o(pns).name);
                    push(s, pns, nm);
                }
                Some(x) => {
                    let nm = s.cx.str(s.cx.o(x).name);
                    push(s, x, nm);
                }
            }
        } else if ad.has_internal {
            if self.public_namespaces.is_empty() {
                let nm = s.cx.str(s.cx.o(pns).name);
                push(s, pns, nm);
            } else {
                let d = *self.default_namespaces.last().unwrap();
                let nm = s.cx.str(s.cx.o(d).name);
                push(s, d, nm);
            }
        } else if ad.namespaces.is_empty() {
            let d = *self.default_namespaces.last().unwrap();
            let nm = s.cx.str(s.cx.o(d).name);
            push(s, d, nm);
        }
        let ad = s.nodes.attrs(a).clone();
        namespaces.extend(ad.namespaces);
        namespace_ids.extend(ad.namespace_ids);
    }

    pub(super) fn variable_binding(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::VariableBinding { attrs, kind, variable, initializer, pkg } = *s.ast.kind(n) else {
            return None;
        };
        let Kind::TypedIdentifier { identifier, ty, .. } = *s.ast.kind(variable) else {
            return None;
        };
        let mut identifier = identifier;
        let mut is_intrinsic = false;
        let is_const = kind == T::Const;
        let mut namespaces: Vec<ObjId> = Vec::new();
        let mut namespace_ids: Vec<String> = Vec::new();
        let p = self.pos(s, n);
        if let Some(a) = attrs {
            let ad = s.nodes.attrs(a).clone();
            if ad.has_virtual && ad.has_final {
                self.error(s, p, kError_VarIsFinalAndVirtual, &[]);
            }
            if ad.has_native {
                self.error(s, p, kError_NativeVars, &[]);
            }
            if ad.has_virtual {
                self.error(s, p, kError_VirtualVars, &[]);
            }
            is_intrinsic = ad.has_intrinsic;
        }
        if attrs.is_none() && ty.is_none() {
            let ns = *self.default_namespaces.last().unwrap();
            namespaces.push(ns);
            namespace_ids.push(s.cx.str(s.cx.o(ns).name));
            let pns = s.cx.public_namespace();
            let is_public = ns == pns;
            let vp = s.ast.pos(variable) as i32;
            let aln = with_factory(&mut s.ast, &mut s.shared, -1, |f| {
                let id = f.identifier(if is_public { "public" } else { "internal" }, vp);
                f.attribute_list(id, None)
            });
            {
                let a = s.nodes.attrs(aln);
                if is_public {
                    a.has_public = true;
                } else {
                    a.has_internal = true;
                }
                a.namespaces.push(ns);
            }
            identifier = self.requalify_identifier(s, variable, identifier, aln);
            let v = self.eval(s, identifier);
            s.nodes.d(n).r = v.and_then(Value::as_ref);
        } else {
            self.compute_namespaces(s, attrs, &mut namespaces, &mut namespace_ids);
            let v = self.eval(s, identifier);
            s.nodes.d(n).r = v.and_then(Value::as_ref);
            if let Some(a) = attrs
                && pkg.is_none()
                && s.cx.scopes.len() == 1
                && s.ast.has_attribute(a, "public").unwrap_or(false)
            {
                let ap = self.pos(s, a);
                self.error(s, ap, kError_InvalidPublic, &[]);
            }
        }
        let v = self.eval(s, identifier);
        s.nodes.d(n).r = v.and_then(Value::as_ref);
        if let Some(init) = initializer {
            self.eval(s, init);
        }
        let Some(mut obj) = self.variable_definition_scope(s) else {
            s.cx.abort = true;
            return None;
        };
        let bui = s.cx.o(obj).builder.unwrap();
        let Some(r) = s.nodes.r(n) else {
            // ASC dereferences node.ref below.
            s.cx.abort = true;
            return None;
        };
        let rname = s.cx.r(r).name;
        if s.cx.b(bui).is_instance() && s.cx.str(rname) == *self.fun_name_stack.last().unwrap() {
            self.error(s, p, kError_ConstructorsMustBeInstanceMethods, &[]);
        }
        let user_ns = attrs.and_then(|a| s.nodes.get(a).and_then(|d| d.attrs.as_ref()).and_then(|x| x.user_namespace));
        let open_definition_namespaces: Vec<ObjId> =
            if user_ns.is_some() { namespaces.clone() } else { s.cx.nsl(*self.used_def_namespaces_sets.last().unwrap()).to_vec() };
        let mut typeref = None;
        if let Some(t) = ty {
            self.flush_unresolved(UnresolvedSet::Rt);
            let v = self.eval(s, t);
            obj = self.variable_definition_scope(s).unwrap();
            let is_act = s.cx.o(obj).builder.map(|b| s.cx.b(b).is_activation()).unwrap_or(false);
            self.flush_unresolved(if is_act { UnresolvedSet::Body } else { UnresolvedSet::Ce });
            typeref = v.and_then(Value::as_ref);
            s.nodes.d(n).typeref = typeref;
            match typeref {
                Some(tr) => s.cx.rm(tr).set_type_annotation(true),
                None => {
                    let tp = self.pos(s, t);
                    self.error(s, tp, kError_UnknownType, &[""]);
                }
            }
        }
        let bui = s.cx.o(obj).builder.unwrap();
        let mut kind_tok = K_GET;
        let mut odn = open_definition_namespaces.clone();
        let mut matching = s.cx.has_names(obj, K_GET, rname, &mut odn, true);
        if matching.is_none() {
            let mut odn = open_definition_namespaces.clone();
            matching = s.cx.has_names(obj, K_SET, rname, &mut odn, true);
            kind_tok = K_SET;
        }
        let block_set = self.fnd.get(&n).and_then(|d| d.block).is_some();
        match matching {
            None => {
                let nt = s.cx.no_type();
                if s.cx.b(bui).is_intrinsic || is_intrinsic {
                    s.cx.explicit_var(obj, rname, &namespaces, Some(nt), -1, -1, -1);
                } else {
                    let var_id = s.cx.bui_variable(obj);
                    let slot_id = s.cx.explicit_var(obj, rname, &namespaces, Some(nt), -1, -1, var_id);
                    if let Some(sl) = s.cx.get_slot(obj, slot_id) {
                        s.cx.sm(sl).set_const(is_const);
                        s.cx.sm(sl).set_typeref(typeref);
                        if block_set || initializer.is_none() {
                            s.cx.sm(sl).set_needs_init(true);
                        }
                    }
                }
            }
            Some(matching) => {
                let mut nsstr = String::new();
                for &ns in &matching {
                    if !nsstr.is_empty() {
                        nsstr.push(' ');
                    }
                    let o = s.cx.o(ns);
                    if s.cx.strs.get(o.name).is_empty() {
                        nsstr.push_str("public");
                    } else {
                        match o.ns_kind() {
                            NS_PRIVATE => nsstr.push_str("private"),
                            NS_INTERNAL => nsstr.push_str("internal"),
                            NS_PROTECTED => nsstr.push_str("protected"),
                            _ => nsstr.push_str(&s.cx.str(o.name)),
                        }
                    }
                }
                let last = *matching.last().unwrap();
                let slot_index = s.cx.get_slot_index(obj, kind_tok, rname, Some(last));
                let Some(orig) = s.cx.get_slot(obj, slot_index) else {
                    s.cx.abort = true;
                    return None;
                };
                let is_global_def = s.cx.b(bui).is_global() && pkg.is_none();
                let is_local_def = s.cx.b(bui).is_activation();
                let is_gl = is_global_def || is_local_def;
                let idp = self.pos(s, identifier);
                let rn = s.cx.str(rname);
                if is_gl && attrs.is_none() && ty.is_none() {
                    let tt = s.cx.type_type();
                    let otype = s.cx.s(orig).ty.and_then(|t| s.cx.ti(t).ty);
                    if otype == Some(tt) || s.cx.s(orig).is_const() {
                        self.error(s, idp, kError_ConflictingNameInNamespace, &[&rn, "internal"]);
                    } else {
                        let vp = s.ast.pos(variable) as i32;
                        let lname = s.cx.str(s.cx.o(last).name);
                        let aln = with_factory(&mut s.ast, &mut s.shared, -1, |f| {
                            let id = f.identifier(&lname, vp);
                            f.attribute_list(id, None)
                        });
                        s.ast.list_items_mut(aln).unwrap().clear();
                        s.nodes.attrs(aln).namespaces.extend(matching.iter().copied());
                        identifier = self.requalify_identifier(s, variable, identifier, aln);
                        s.nodes.d(identifier).r = None;
                        let v2 = self.eval(s, identifier);
                        // ASC tests the earlier value's type here (val, not val2).
                        s.nodes.d(n).r = if v.map(|x| matches!(x, Value::Ref(_))).unwrap_or(false) { v2.and_then(Value::as_ref) } else { None };
                    }
                } else if s.cx.s(orig).declared_by != Some(obj) {
                    let fullname = match s.cx.s(orig).declared_by {
                        Some(d) => {
                            let t = s.cx.o(d).ty.map(|t| s.cx.tv(t));
                            let tn = t.map(|t| s.cx.type_name_string(t)).unwrap_or_default();
                            format!("{tn}.{rn}")
                        }
                        None => rn.clone(),
                    };
                    self.error(s, idp, kError_ConflictingInheritedNameInNamespace, &[&fullname, &nsstr]);
                } else {
                    let otr = s.cx.s(orig).typeref();
                    let same = match (otr, typeref) {
                        (None, _) | (_, None) => true,
                        (Some(a), Some(b)) => s.cx.r(a).name == s.cx.r(b).name,
                    };
                    if !(is_gl && !s.cx.s(orig).is_const() && same) {
                        self.error(s, idp, kError_ConflictingNameInNamespace, &[&rn, "internal"]);
                    }
                }
                if block_set || initializer.is_none() {
                    s.cx.sm(orig).set_needs_init(true);
                }
            }
        }
        let rname = s.nodes.r(n).map(|r| s.cx.str(s.cx.r(r).name)).unwrap_or_default();
        let dn = s.cx.debug_name(self.region_name_stack.last().unwrap(), &rname, Some(&namespace_ids), K_VAR);
        self.var_debug_names.insert(n, dn);
        None
    }

    /// Give a binding's identifier the attribute list `aln` as qualifier (ASC sets the
    /// qualifier of a QualifiedIdentifierNode, or replaces a plain identifier).
    fn requalify_identifier(&mut self, s: &mut Sema, variable: NodeId, identifier: NodeId, aln: NodeId) -> NodeId {
        if let Kind::QualifiedIdentifier { qualifier, .. } = s.ast.kind_mut(identifier) {
            *qualifier = Some(aln);
            identifier
        } else {
            let name = s.ast.ident_name(identifier).unwrap_or("").to_string();
            let p = s.ast.pos(identifier) as i32;
            let q = with_factory(&mut s.ast, &mut s.shared, -1, |f| f.qualified_identifier(Some(aln), &name, p));
            if let Kind::TypedIdentifier { identifier: i, .. } = s.ast.kind_mut(variable) {
                *i = q;
            }
            q
        }
    }

    // ---------------------------------------------------------------- parameters

    pub(super) fn parameter(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Parameter { identifier, ty, init, is_rest, .. } = *s.ast.kind(n) else {
            return None;
        };
        let obj = s.cx.scope();
        let v = self.eval(s, identifier);
        let r = v.and_then(Value::as_ref);
        s.nodes.d(n).r = r;
        if !is_rest && let Some(i) = init {
            self.eval(s, i);
        }
        let mut typeref = None;
        if let Some(t) = ty {
            let v = self.eval(s, t);
            typeref = v.and_then(Value::as_ref);
            s.nodes.d(n).typeref = typeref;
            match typeref {
                Some(tr) => s.cx.rm(tr).set_type_annotation(true),
                None if !is_rest => {
                    let tp = self.pos(s, t);
                    self.error(s, tp, kError_UnknownType, &[]);
                }
                None => {}
            }
        }
        let Some(r) = r else {
            s.cx.abort = true;
            return None;
        };
        let name = s.cx.r(r).name;
        if is_rest {
            let pns = s.cx.public_namespace();
            let var_id = s.cx.bui_variable(obj);
            let at = s.cx.array_type();
            s.cx.explicit_var(obj, name, &[pns], Some(at), -1, -1, var_id);
        } else {
            let mut default_ns = *self.default_namespaces.last().unwrap();
            if s.cx.is_interface(default_ns) {
                default_ns = s.cx.public_namespace();
            }
            let var_id = s.cx.bui_variable(obj);
            let nt = s.cx.no_type();
            let slot_id = s.cx.explicit_var(obj, name, &[default_ns], Some(nt), -1, -1, var_id);
            if let Some(sl) = s.cx.get_slot(obj, slot_id) {
                s.cx.sm(sl).set_typeref(typeref);
            }
        }
        Some(Value::Ref(r))
    }

    pub(super) fn function_signature(&mut self, s: &mut Sema, n: NodeId, parameter: Option<NodeId>, result: Option<NodeId>) -> Option<Value> {
        if let Some(p) = parameter {
            self.eval(s, p);
        }
        if let Some(r) = result {
            let v = self.eval(s, r);
            let tr = v.and_then(Value::as_ref);
            s.nodes.d(n).typeref = tr;
            match tr {
                None => {
                    let rp = self.pos(s, r);
                    self.error(s, rp, kError_UnknownType, &[]);
                }
                Some(tr) => s.cx.rm(tr).set_type_annotation(true),
            }
        }
        None
    }
}
