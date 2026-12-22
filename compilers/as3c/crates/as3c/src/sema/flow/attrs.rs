//! FlowAnalyzer: attribute lists, and Context's unresolved namespaces.

use super::*;
use crate::sema::cx::Cx;

impl FlowAnalyzer {
    pub(super) fn attribute_list(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        {
            let a = s.nodes.attrs(n);
            if !a.namespace_ids.is_empty() || !a.namespaces.is_empty() {
                return None;
            }
        }
        let (mut set_private, mut set_protected, mut set_public, mut set_internal) = (false, false, false, false);
        let (mut set_dynamic, mut set_virtual, mut set_final, mut set_override) = (false, false, false, false);
        let (mut set_static, mut set_native, mut set_prototype) = (false, false, false);
        let items = s.ast.list_items(n).to_vec();
        let np = self.pos(s, n);
        for item in items {
            if matches!(s.ast.kind(item), Kind::Null) {
                continue;
            }
            let has = |s: &mut Sema, name: &str| -> Option<bool> {
                match s.ast.has_attribute(item, name) {
                    Ok(b) => Some(b),
                    Err(_) => {
                        s.cx.abort = true;
                        None
                    }
                }
            };
            let ip = self.pos(s, item);
            let is_private = has(s, "private")?;
            if is_private {
                if set_private {
                    self.error(s, ip, kError_DuplicateAttribute, &["private"]);
                }
                set_private = true;
                s.nodes.attrs(n).has_private = true;
                continue;
            }
            let is_protected = has(s, "protected")?;
            if is_protected {
                if set_protected {
                    self.error(s, ip, kError_DuplicateAttribute, &["protected"]);
                }
                set_protected = true;
                s.nodes.attrs(n).has_protected = true;
                continue;
            }
            let is_public = has(s, "public")?;
            if is_public {
                if set_public {
                    self.error(s, ip, kError_DuplicateAttribute, &["public"]);
                }
                set_public = true;
                s.nodes.attrs(n).has_public = true;
                continue;
            }
            let is_internal = has(s, "internal")?;
            if is_internal {
                if set_internal {
                    self.error(s, ip, kError_DuplicateAttribute, &["internal"]);
                }
                set_internal = true;
                s.nodes.attrs(n).has_internal = true;
                continue;
            }
            let is_proto = has(s, "prototype")?;
            if is_proto {
                if set_prototype {
                    self.error(s, ip, kError_DuplicateAttribute, &["prototype"]);
                }
                set_prototype = true;
                s.nodes.attrs(n).has_prototype = true;
            }
            self.flush_unresolved(UnresolvedSet::Rt);
            let val1 = self.eval(s, item);
            self.flush_unresolved(UnresolvedSet::Ns);
            if s.cx.abort {
                return None;
            }
            let Some(Value::Ref(r)) = val1 else {
                self.error(s, np, kError_InvalidAttribute, &[]);
                continue;
            };
            let val2 = s.cx.ref_value(r);
            let scope = s.cx.scope();
            let (in_inst, in_class) = match s.cx.o(scope).builder {
                Some(b) => (s.cx.b(b).is_instance(), s.cx.b(b).is_class()),
                None => (false, false),
            };
            let st = s.cx.st;
            match val2.and_then(Value::obj) {
                Some(obj) => {
                    if obj == st.intrinsic_attribute {
                        s.nodes.attrs(n).has_intrinsic = true;
                        self.error(s, ip, kError_Unsupported_Intrinsic, &[]);
                    } else if obj == st.static_attribute {
                        if set_static {
                            self.error(s, ip, kError_DuplicateAttribute, &["static"]);
                        }
                        set_static = true;
                        s.nodes.attrs(n).has_static = true;
                        if !in_inst && !in_class {
                            self.error(s, ip, kError_InvalidStatic, &[]);
                        }
                    } else if obj == st.dynamic_attribute {
                        if set_dynamic {
                            self.error(s, ip, kError_DuplicateAttribute, &["dynamic"]);
                        }
                        set_dynamic = true;
                        s.nodes.attrs(n).has_dynamic = true;
                    } else if obj == st.virtual_attribute {
                        if set_virtual {
                            self.error(s, ip, kError_DuplicateAttribute, &["virtual"]);
                        }
                        set_virtual = true;
                        s.nodes.attrs(n).has_virtual = true;
                        if !in_inst && !in_class {
                            self.error(s, ip, kError_InvalidVirtual, &[]);
                        }
                    } else if obj == st.final_attribute {
                        if set_final {
                            self.error(s, ip, kError_DuplicateAttribute, &["final"]);
                        }
                        set_final = true;
                        s.nodes.attrs(n).has_final = true;
                    } else if obj == st.override_attribute {
                        if set_override {
                            self.error(s, ip, kError_DuplicateAttribute, &["override"]);
                        }
                        set_override = true;
                        s.nodes.attrs(n).has_override = true;
                        if !in_inst && !in_class {
                            self.error(s, ip, kError_InvalidOverride, &[]);
                        }
                    } else if obj == st.native_attribute {
                        if set_native {
                            self.error(s, ip, kError_DuplicateAttribute, &["native"]);
                        }
                        set_native = true;
                        s.nodes.attrs(n).has_native = true;
                    } else {
                        if s.cx.str(s.cx.o(obj).name) == "false" {
                            s.nodes.attrs(n).has_false = true;
                        }
                        if !(in_class || in_inst) {
                            self.error(s, np, kError_InvalidNamespace, &[]);
                        } else {
                            let rn = s.cx.str(s.cx.r(r).name);
                            let a = s.nodes.attrs(n);
                            a.namespaces.push(obj);
                            a.namespace_ids.push(rn);
                        }
                    }
                }
                None => {
                    if !(in_class || in_inst) {
                        self.error(s, np, kError_InvalidNamespace, &[]);
                    } else {
                        let un = s.cx.get_unresolved_namespace(n, r);
                        let rn = s.cx.str(s.cx.r(r).name);
                        let a = s.nodes.attrs(n);
                        a.namespaces.push(un);
                        a.namespace_ids.push(rn);
                    }
                }
            }
        }
        let nss = s.nodes.attrs(n).namespaces.clone();
        if !nss.is_empty() {
            let mut found = false;
            for ns in nss {
                if !s.cx.o(ns).is_namespace_value() {
                    self.error(s, np, kError_InvalidAttribute, &[]);
                } else if !found {
                    found = true;
                    s.nodes.attrs(n).user_namespace = Some(ns);
                } else {
                    self.error(s, np, kError_MultipleNamespaceAttributes, &[]);
                    break;
                }
            }
        }
        let a = s.nodes.attrs(n).clone();
        if (a.has_private as i32 + a.has_public as i32 + a.has_protected as i32 + a.has_internal as i32) > 1 {
            self.error(s, np, kError_ConflictingAccessSpecifiers, &[]);
        }
        if a.user_namespace.is_some() && (a.has_private || a.has_public || a.has_protected || a.has_internal) {
            self.error(s, np, kError_NamespaceAccessSpecifiers, &[]);
        }
        None
    }
}

impl Cx {
    /// `Context.getUnresolvedNamespace(cx, node, ref)`.
    pub fn get_unresolved_namespace(&mut self, node: NodeId, r: RefId) -> ObjId {
        let rname = self.r(r).name;
        let rnss: Vec<Sym> = self.ref_namespaces(r).iter().map(|&n| self.o(n).name).collect();
        let cur = self.cur;
        if let Some(m) = self.ctxs[cur].unresolved_namespaces {
            for (ns, _) in &self.unresolved_maps[m] {
                if let ObjKind::Namespace(d) = &self.o(*ns).kind
                    && let Some(u) = &d.unresolved
                    && let Some(vr) = u.r
                {
                    let vn: Vec<Sym> = self.ref_namespaces(vr).iter().map(|&n| self.o(n).name).collect();
                    if self.r(vr).name == rname && vn == rnss {
                        return *ns;
                    }
                }
            }
        }
        // `cx.makeCopyOf()`: errors are later reported against the input current now.
        let (o, inp) = (self.ctxs[cur].origin.clone(), self.ctxs[cur].input.clone());
        let snapshot = self.new_context(&o, inp);
        self.ctxs[snapshot].owner = self.ctxs[cur].owner;
        let ns = self.alloc_obj(Obj::plain());
        let name = self.intern(&format!("__unresolved__ns__{}", self.unresolved_ns_count));
        self.unresolved_ns_count += 1;
        {
            let o = self.om(ns);
            o.kind = ObjKind::Namespace(NsData {
                ns_kind: NS_PUBLIC,
                config_ns: false,
                unresolved: Some(Box::new(UnresolvedNs { node: Some(node), r: Some(r), resolved: false, ctx: snapshot })),
            });
            o.name = name;
        }
        let scopes = self.scopes.clone();
        let m = match self.ctxs[cur].unresolved_namespaces {
            Some(m) => m,
            None => {
                self.unresolved_maps.push(Vec::new());
                let m = self.unresolved_maps.len() - 1;
                self.ctxs[cur].unresolved_namespaces = Some(m);
                m
            }
        };
        let pos = self.unresolved_maps[m].binary_search_by(|(k, _)| self.ov_compare(*k, ns)).unwrap_or_else(|e| e);
        self.unresolved_maps[m].insert(pos, (ns, scopes));
        ns
    }

    /// `Context.processUnresolvedNamespaces()`.
    pub fn process_unresolved_namespaces(&mut self, pos_of: &dyn Fn(NodeId) -> i32) {
        let cur = self.cur;
        let Some(m) = self.ctxs[cur].unresolved_namespaces.take() else {
            return;
        };
        let list = std::mem::take(&mut self.unresolved_maps[m]);
        for (ns, scopes) in list {
            let (r, node, uctx) = match &self.o(ns).kind {
                ObjKind::Namespace(NsData { unresolved: Some(u), .. }) => (u.r, u.node, u.ctx),
                _ => continue,
            };
            let temp = std::mem::replace(&mut self.scopes, scopes);
            let slot = r.and_then(|r| self.ref_slot(r));
            self.scopes = temp;
            match slot {
                Some(sl) => {
                    if let Some(Value::Obj(real)) = self.s(sl).value() {
                        let (rn, rk) = (self.o(real).name, self.o(real).ns_kind());
                        let o = self.om(ns);
                        o.name = rn;
                        if let ObjKind::Namespace(d) = &mut o.kind {
                            d.ns_kind = rk;
                            if let Some(u) = &mut d.unresolved {
                                u.resolved = true;
                            }
                        }
                    }
                }
                None => {
                    let save = self.cur;
                    self.cur = uctx;
                    let p = node.map(pos_of).unwrap_or(0);
                    self.error(p, as3c_syntax::errors::kError_Unknown_Namespace, &[]);
                    self.cur = save;
                }
            }
            if let ObjKind::Namespace(NsData { unresolved: Some(u), .. }) = &mut self.om(ns).kind {
                u.node = None;
                u.r = None;
            }
        }
    }
}
