//! CodeGenerator: expressions.

use super::*;
use crate::sema::numbers::NumberConstant;

const DISP_CALL_FINAL: i32 = 0;
const DISP_UNDEFINED: i32 = 1;
const DISP_CALL_PROPERTY: i32 = 2;
const DISP_CONSTRUCT_PROPERTY: i32 = 3;
const DISP_CALL_CLOSURE: i32 = 4;
const DISP_CONSTRUCT_CLOSURE: i32 = 5;
const DISP_CALL_PROP_LEX: i32 = 6;

const THIS_UNDEFINED: i32 = 0;
const THIS_GLOBAL: i32 = 1;
const THIS_SCOPE: i32 = 2;
const THIS_BASE: i32 = 3;
const THIS_TEMP: i32 = 4;
const THIS_NONE: i32 = 5;

const CALL_ARGS: i32 = PUSH_ARGS;
const CALL_ENV_THIS_ARGS: i32 = PUSH_ENV | PUSH_THIS | PUSH_ARGS | PUSH_SIZE;
const CALL_CLOSURE: i32 = CALL_ENV_THIS_ARGS;

/// What a selector's `expr` is, for `getIdentifier()` / `isQualified()` /
/// `isAttributeIdentifier()`.
fn ident_kind(s: &Sema, e: Option<NodeId>) -> Option<(NodeId, bool, bool)> {
    let e = e?;
    match s.ast.kind(e) {
        Kind::Identifier { attr, .. } => Some((e, false, *attr)),
        Kind::QualifiedIdentifier { qualifier, attr, .. } => Some((e, qualifier.is_some(), *attr)),
        Kind::QualifiedExpression { qualifier, attr, .. } => Some((e, qualifier.is_some(), *attr)),
        _ => None,
    }
}

impl CodeGenerator<'_> {
    fn sel_flags(&self, s: &Sema, n: NodeId, sel: &Selector) -> (bool, bool, bool) {
        let has = matches!(sel.kind, SelKind::Get | SelKind::Set { .. } | SelKind::Call { .. } | SelKind::Delete { .. } | SelKind::Increment { .. });
        let (q, a) = match ident_kind(s, sel.expr) {
            Some((_, q, a)) if has => (q, a),
            _ => (false, false),
        };
        let sup = self.sel_super.get(&n).copied().unwrap_or(false);
        (q, a, sup)
    }

    fn ident_name(&self, s: &mut Sema, id: NodeId) -> Sym {
        match s.ast.kind(id) {
            Kind::Identifier { name, .. } | Kind::QualifiedIdentifier { name, .. } => {
                let n = name.clone();
                s.cx.intern(&n)
            }
            _ => s.cx.intern(""),
        }
    }

    fn ref_parts(&self, s: &Sema, r: RefId) -> (Sym, Vec<ObjId>, bool) {
        (s.cx.r(r).name, s.cx.ref_namespaces(r).to_vec(), s.cx.r(r).is_qualified())
    }

    fn qe_nss(&self, s: &Sema, qen: NodeId) -> Option<Vec<ObjId>> {
        self.fa.fnd.get(&qen).and_then(|d| d.qe_nss).map(|n| s.cx.nsl(n).to_vec())
    }

    // ---------------------------------------------------------------- member expressions

    pub(super) fn member_expression(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::MemberExpression { base, selector } = *s.ast.kind(n) else { return };
        let Kind::Selector(sel) = s.ast.kind(selector).clone() else { return };
        let r = s.nodes.r(n);
        let base_index = r.map(|r| s.cx.r(r).scope_index()).unwrap_or(-1);
        let slot = match r {
            Some(r) => {
                let k = if matches!(sel.kind, SelKind::Set { .. }) { K_SET } else { K_GET };
                s.cx.ref_slot_kind(r, k)
            }
            None => None,
        };
        let scope_depth = s.cx.scopes.len() as i32 - 1;
        let is_set = matches!(sel.kind, SelKind::Set { .. });
        let is_delete = matches!(sel.kind, SelKind::Delete { .. });
        let is_call_or_apply = matches!(sel.kind, SelKind::Call { .. } | SelKind::ApplyType { .. });
        if let Some(b) = base {
            let old = self.in_typeof;
            self.in_typeof = false;
            self.eval(s, b);
            self.sel_super.insert(selector, matches!(s.ast.kind(b), Kind::Super { .. }));
            self.sel_this.insert(selector, matches!(s.ast.kind(b), Kind::This));
            if let Some(r) = r {
                s.cx.rm(r).set_scope_index(-2);
            }
            self.in_typeof = old;
        } else if slot.is_some() && self.is_class_initializer_reference(s, slot.and_then(|x| s.cx.s(x).value())) {
            // $cinit referencing the class being initialized.
        } else if base_index == 0 && is_call_or_apply {
            let Some(r) = r else { return self.fail(s) };
            let (_, a, _) = self.sel_flags(s, selector, &sel);
            let is_strict = !is_set && !is_delete && !self.in_typeof;
            let (name, nss, q) = self.ref_parts(s, r);
            self.abe.find_property(&mut s.cx, name, &nss, is_strict, q, a);
        } else if base_index == 0 || self.is_local_scope(s, base_index) {
        } else {
            let is_strict = !is_set && !is_delete && !self.in_typeof;
            if let Some(r) = r {
                let (_, a, _) = self.sel_flags(s, selector, &sel);
                let scope_is_instance = s.cx.scope_at(base_index).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).is_instance()).unwrap_or(false);
                if s.cx.abc_version_at_least(1)
                    && self.doing_class
                    && base_index == scope_depth - 1
                    && scope_is_instance
                    && slot.is_some()
                    && s.cx.s(slot.unwrap()).declared_by == s.cx.scope_at(base_index)
                {
                    self.abe.load_this();
                } else {
                    let (name, nss, q) = self.ref_parts(s, r);
                    self.abe.find_property(&mut s.cx, name, &nss, is_strict, q, a);
                }
            } else if let Some((ident, q, a)) = ident_kind(s, sel.expr) {
                let e = sel.expr.unwrap();
                self.eval(s, e);
                if matches!(s.ast.kind(ident), Kind::QualifiedExpression { .. }) {
                    let Kind::QualifiedExpression { qualifier, expr: qexpr, .. } = *s.ast.kind(ident) else { return };
                    self.eval(s, qexpr);
                    if let Some(nss) = self.qe_nss(s, ident) {
                        self.abe.find_property_late(&mut s.cx, false, a, false, &nss);
                    } else if qualifier.is_some() {
                        self.abe.to_string();
                        self.abe.find_property_late(&mut s.cx, true, a, true, &[]);
                    }
                } else if q {
                    let name = self.ident_name(s, ident);
                    self.abe.find_property_rt(&s.cx, name, true, a);
                } else {
                    let name = self.ident_name(s, ident);
                    let used = self.used_ns(s);
                    self.abe.find_property(&mut s.cx, name, &used, true, false, a);
                }
            }
        }
        self.eval(s, selector);
    }

    pub(super) fn selector(&mut self, s: &mut Sema, n: NodeId, sel: Selector) {
        match sel.kind.clone() {
            SelKind::Get => self.get_expression(s, n, &sel),
            SelKind::Set { args, is_constinit } => self.set_expression(s, n, &sel, args, is_constinit),
            SelKind::Call { args, is_new, .. } => self.call_expression(s, n, &sel, args, is_new),
            SelKind::Delete { .. } => self.delete_expression(s, n, &sel),
            SelKind::ApplyType { type_args } => self.apply_type(s, n, &sel, type_args),
            SelKind::Increment { op, is_postfix } => self.increment(s, n, &sel, op, is_postfix),
            SelKind::Invoke { name, args } => self.invoke(s, n, name, args),
        }
    }

    /// The `qen` handling shared by get/call/apply-type/delete when there is no reference.
    #[allow(clippy::too_many_arguments)]
    fn runtime_ident(
        &mut self,
        s: &mut Sema,
        sel: &Selector,
        is_super: bool,
        a: bool,
        late: fn(&mut Self, &mut Sema, bool, bool, bool, &[ObjId]),
        rt: fn(&mut Self, &mut Sema, Sym, bool, bool),
    ) {
        let Some((ident, _, _)) = ident_kind(s, sel.expr) else { return };
        let e = sel.expr.unwrap();
        self.eval(s, e);
        if let Kind::QualifiedExpression { qualifier, expr: qexpr, .. } = *s.ast.kind(ident) {
            self.eval(s, qexpr);
            if let Some(nss) = self.qe_nss(s, ident) {
                late(self, s, false, is_super, a, &nss);
            } else if qualifier.is_some() {
                self.abe.to_string();
                let used = self.used_ns(s);
                late(self, s, true, is_super, a, &used);
            } else {
                let used = self.used_ns(s);
                late(self, s, false, is_super, a, &used);
            }
        } else {
            let name = self.ident_name(s, ident);
            rt(self, s, name, is_super, a);
        }
    }

    fn late_get(&mut self, s: &mut Sema, q: bool, sup: bool, a: bool, nss: &[ObjId]) {
        self.abe.get_property_late(&mut s.cx, q, sup, a, nss);
    }
    fn rt_get(&mut self, s: &mut Sema, name: Sym, sup: bool, a: bool) {
        self.abe.get_property_rt(&s.cx, name, sup, a);
    }

    // ---------------------------------------------------------------- get

    fn get_expression(&mut self, s: &mut Sema, n: NodeId, sel: &Selector) {
        let (q, a, sup) = self.sel_flags(s, n, sel);
        let r = s.nodes.r(n);
        if sel.mode == T::DoubleDot {
            match r {
                Some(r) => {
                    let (name, nss, rq) = self.ref_parts(s, r);
                    self.abe.get_descendants(&mut s.cx, name, &nss, rq, false, a);
                }
                None => {
                    let Some((ident, _, _)) = ident_kind(s, sel.expr) else { return self.fail(s) };
                    let e = sel.expr.unwrap();
                    self.eval(s, e);
                    if let Kind::QualifiedExpression { qualifier, expr: qexpr, .. } = *s.ast.kind(ident) {
                        self.eval(s, qexpr);
                        let used = self.used_ns(s);
                        if qualifier.is_some() {
                            self.abe.to_string();
                            self.abe.get_descendants_late(&mut s.cx, true, a, &used);
                        } else {
                            self.abe.get_descendants_late(&mut s.cx, false, a, &used);
                        }
                    } else {
                        let name = self.ident_name(s, ident);
                        self.abe.get_descendants_rt(&s.cx, name, sup, a);
                    }
                }
            }
            if vflag(s, n) {
                self.abe.pop();
            }
            return;
        }
        let Some(r) = r else {
            if sel.mode == T::LeftBracket {
                if let Some(e) = sel.expr {
                    self.eval(s, e);
                }
                let used = self.used_ns(s);
                self.abe.get_property_late(&mut s.cx, q, sup, a, &used);
            } else {
                self.runtime_ident(s, sel, sup, a, Self::late_get, Self::rt_get);
            }
            if vflag(s, n) {
                self.abe.pop();
            }
            return;
        };
        let slot = s.cx.ref_slot_kind(r, K_GET);
        let expr_type = s.cx.ref_type(r);
        let base_index = s.cx.r(r).scope_index();
        let slot_index = s.cx.ref_slot_index(r, K_GET);
        let scope_depth = s.cx.scopes.len() as i32 - 1;
        let is_localref = self.is_local_scope(s, base_index);
        let is_globalref = base_index == 0;
        let is_dotref = base_index == -2;
        let is_unbound_ref = (is_dotref && slot_index < 0) || base_index == -1 || (is_globalref && slot_index < 0);
        let (name, nss, rq) = self.ref_parts(s, r);
        if is_unbound_ref {
            if s.cx.ref_slot_kind(r, K_SET).is_some() {
                let p = s.ast.pos(n) as i32;
                s.cx.error(p, as3c_syntax::errors::kError_PropertyIsWriteOnly, &[]);
            }
            if is_globalref {
                self.abe.get_global_scope();
            }
            self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
            if vflag(s, n) {
                self.abe.pop();
            }
        } else if is_globalref {
            let slot = s.cx.ref_slot_kind(r, K_GET);
            let Some(sl) = slot else { return self.fail(s) };
            if s.cx.s(sl).method_id() >= 0 && s.cx.global_scope() == s.cx.s(sl).declared_by {
                self.abe.get_global_scope();
                let mn = s.cx.s(sl).method_name();
                let mi = self.abe.get_method_info(mn);
                self.abe.invoke_method(false, mi, 0);
                if vflag(s, n) {
                    self.abe.pop();
                }
            } else if s.cx.s(sl).value() == s.cx.scope_at(scope_depth).map(Value::Obj) {
                self.abe.load_this();
            } else if !vflag(s, n) {
                let mut var_index = s.cx.s(sl).var_index();
                if s.cx.s(sl).declared_by != s.cx.scope_at(0) {
                    var_index = -1;
                }
                if var_index >= 0 {
                    self.abe.load_global(var_index);
                } else {
                    self.abe.find_property(&mut s.cx, name, &nss, true, rq, a);
                    self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
                }
            }
        } else if is_localref {
            let reg_offset = self.reg_offset(s);
            let var_offset = s.cx.scope_at(scope_depth).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).var_offset).unwrap_or(0);
            let Some(sl) = slot else { return self.fail(s) };
            if s.cx.s(sl).method_id() >= 0 {
                self.get_activation_object(base_index);
                self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
                if vflag(s, n) {
                    self.abe.pop();
                }
            } else if !vflag(s, n) {
                let vi = s.cx.s(sl).var_index();
                if self.frame.register_scope_index != base_index {
                    self.get_activation_object(base_index);
                    self.abe.load_var(var_offset + vi);
                } else {
                    self.abe.load_register(reg_offset + vi);
                }
            }
        } else {
            self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
            if vflag(s, n) {
                self.abe.pop();
            }
        }
        let _ = expr_type;
    }

    // ---------------------------------------------------------------- set

    fn set_expression(&mut self, s: &mut Sema, n: NodeId, sel: &Selector, args: Option<NodeId>, is_constinit_node: bool) {
        let (q, a, sup) = self.sel_flags(s, n, sel);
        let void = vr(s, n);
        let Some(args) = args else { return self.fail(s) };
        let mut temp_val_reg = 0;
        if sel.mode == T::DoubleDot {
            s.cx.internal_error("Descendant assigment not yet supported");
            return;
        }
        let Some(r) = s.nodes.r(n) else {
            let mut reg_offset = -1;
            if let Some(e) = sel.expr {
                self.eval(s, e);
            }
            let is_this = self.sel_this.get(&n).copied().unwrap_or(false);
            let is_constinit = self.is_ctor && is_this;
            let ident = ident_kind(s, sel.expr);
            if ident.is_none() && (sel.mode == T::Empty || sel.mode == T::LeftBracket) {
                self.eval(s, args);
                reg_offset = self.reg_offset(s);
                if !void {
                    temp_val_reg = self.abe.allocate_temp();
                    self.abe.dup();
                    self.abe.store_register(reg_offset + temp_val_reg);
                }
                let used = self.used_ns(s);
                self.abe.set_property_late(&mut s.cx, q, sup, a, &used, is_constinit);
            } else if let Some((ident, _, _)) = ident {
                if let Kind::QualifiedExpression { qualifier, expr: qexpr, .. } = *s.ast.kind(ident) {
                    self.eval(s, qexpr);
                    if qualifier.is_some() {
                        self.abe.to_string();
                    }
                    self.eval(s, args);
                    reg_offset = self.reg_offset(s);
                    if !void {
                        temp_val_reg = self.abe.allocate_temp();
                        self.abe.dup();
                        self.abe.store_register(reg_offset + temp_val_reg);
                    }
                    if let Some(nss) = self.qe_nss(s, ident) {
                        self.abe.set_property_late(&mut s.cx, false, sup, a, &nss, is_constinit);
                    } else if qualifier.is_some() {
                        let used = self.used_ns(s);
                        self.abe.set_property_late(&mut s.cx, true, sup, a, &used, is_constinit);
                    } else {
                        let used = self.used_ns(s);
                        self.abe.set_property_late(&mut s.cx, false, sup, a, &used, is_constinit);
                    }
                } else {
                    self.eval(s, args);
                    reg_offset = self.reg_offset(s);
                    if !void {
                        temp_val_reg = self.abe.allocate_temp();
                        self.abe.dup();
                        self.abe.store_register(reg_offset + temp_val_reg);
                    }
                    let name = self.ident_name(s, ident);
                    self.abe.set_property_rt(&s.cx, name, sup, a);
                }
            } else {
                let p = s.ast.pos(n) as i32;
                s.cx.localized(p, "internal error: lhs is not a reference".into(), as3c_syntax::errors::kError_InternalError, false);
            }
            if !void {
                self.abe.load_register(reg_offset + temp_val_reg);
                self.abe.free_temp(temp_val_reg);
            }
            return;
        };
        let slot = s.cx.ref_slot_kind(r, K_SET);
        let expr_type = s.cx.ref_type(r);
        let base_index = s.cx.r(r).scope_index();
        let slot_index = s.cx.ref_slot_index(r, K_SET);
        let scope_depth = s.cx.scopes.len() as i32 - 1;
        let reg_offset = self.reg_offset(s);
        let var_offset = s.cx.scope_at(scope_depth).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).var_offset).unwrap_or(0);
        let bui = if base_index > 0 { s.cx.scope_at(base_index).and_then(|o| s.cx.o(o).builder) } else { None };
        let is_this = self.sel_this.get(&n).copied().unwrap_or(false);
        let is_constinit = is_constinit_node || (self.is_ctor && is_this) || bui.map(|b| s.cx.b(b).is_instance()).unwrap_or(false);
        let is_const = slot.map(|x| s.cx.s(x).is_const()).unwrap_or(false);
        let is_localref = self.is_local_scope(s, base_index);
        let is_globalref = base_index == 0;
        let is_dotref = base_index == -2;
        let is_unbound_ref = (is_dotref && slot_index < 0) || base_index == -1 || (is_globalref && slot_index < 0);
        let (name, nss, rq) = self.ref_parts(s, r);
        let _ = expr_type;
        if is_unbound_ref {
            if is_globalref {
                self.abe.get_global_scope();
            }
            self.eval(s, args);
            if !void {
                self.abe.dup();
                temp_val_reg = self.abe.allocate_temp();
                self.abe.store_register(reg_offset + temp_val_reg);
            }
            self.abe.set_property(&mut s.cx, name, &nss, rq, sup, a, is_constinit);
            if !void {
                self.abe.load_register(reg_offset + temp_val_reg);
                self.abe.free_temp(temp_val_reg);
            }
        } else if is_globalref {
            let Some(sl) = slot else { return self.fail(s) };
            let mut var_index = s.cx.s(sl).var_index();
            if s.cx.s(sl).declared_by != s.cx.scope_at(0) {
                var_index = -1;
            }
            let method_id = s.cx.s(sl).method_id();
            if method_id >= 0 || var_index < 0 {
                // ASC passes (isQualified, is_super, is_attribute) as (is_strict, is_qualified, is_attr).
                self.abe.find_property(&mut s.cx, name, &nss, rq, sup, a);
            } else if is_const {
                self.abe.get_base_object(0);
            }
            self.eval(s, args);
            if !void {
                self.abe.dup();
                temp_val_reg = self.abe.allocate_temp();
                self.abe.store_register(reg_offset + temp_val_reg);
            }
            if method_id >= 0 && s.cx.global_scope() == s.cx.s(sl).declared_by {
                let mn = s.cx.s(sl).method_name();
                let mi = self.abe.get_method_info(mn);
                self.abe.invoke_method(false, mi, 1);
                if void {
                    self.abe.pop();
                }
            } else if var_index >= 0 && !is_const {
                self.abe.store_global(var_index);
            } else {
                self.abe.set_property(&mut s.cx, name, &nss, rq, sup, a, is_constinit);
            }
            if !void {
                self.abe.load_register(reg_offset + temp_val_reg);
                self.abe.free_temp(temp_val_reg);
            }
        } else if is_localref {
            let Some(sl) = slot else { return self.fail(s) };
            if is_const && !is_constinit {
                let msg: Vec<u16> = format!("Illegal write to local const {}", s.cx.str(name)).encode_utf16().collect();
                self.abe.push_string(&msg);
                self.abe.throw();
            }
            let method_id = s.cx.s(sl).method_id();
            if method_id >= 0 || self.frame.register_scope_index != base_index {
                self.get_activation_object(base_index);
            }
            self.eval(s, args);
            if !void {
                self.abe.dup();
                temp_val_reg = self.abe.allocate_temp();
                self.abe.store_register(reg_offset + temp_val_reg);
            }
            if method_id >= 0 {
                self.abe.invoke_method(true, method_id, 1);
            } else {
                let Some(st) = s.cx.s(sl).ty else { return self.fail(s) };
                let qn = s.cx.ti_name(st);
                self.abe.check_type(&mut s.cx, &qn);
                let vi = s.cx.s(sl).var_index();
                if self.frame.register_scope_index != base_index {
                    self.abe.store_var(var_offset + vi);
                } else {
                    self.abe.store_register(reg_offset + vi);
                }
            }
            if !void {
                self.abe.load_register(reg_offset + temp_val_reg);
                self.abe.free_temp(temp_val_reg);
            }
        } else {
            self.eval(s, args);
            if !void {
                self.abe.dup();
                temp_val_reg = self.abe.allocate_temp();
                self.abe.store_register(reg_offset + temp_val_reg);
            }
            self.abe.set_property(&mut s.cx, name, &nss, rq, sup, a, is_constinit);
            if !void {
                self.abe.load_register(reg_offset + temp_val_reg);
                self.abe.free_temp(temp_val_reg);
            }
        }
    }

    // ---------------------------------------------------------------- delete

    fn late_delete(&mut self, s: &mut Sema, q: bool, sup: bool, a: bool, nss: &[ObjId]) {
        self.abe.delete_property_late(&mut s.cx, q, sup, a, nss);
    }

    fn delete_expression(&mut self, s: &mut Sema, n: NodeId, sel: &Selector) {
        let (q, a, sup) = self.sel_flags(s, n, sel);
        let void = vr(s, n);
        let has_base = self.fa.fnd.get(&n).and_then(|d| d.selector_base).is_some();
        if sel.mode == T::DoubleDot {
            if sup {
                let p = s.ast.pos(n) as i32;
                s.cx.error(p, as3c_syntax::errors::kError_CannotDeleteSuperDecendants, &[]);
            }
            if has_base {
                self.abe.pop();
            }
            if !void {
                self.abe.push_boolean(true);
            }
            return;
        }
        let Some(r) = s.nodes.r(n) else {
            if sel.mode == T::LeftBracket {
                if let Some(e) = sel.expr {
                    self.eval(s, e);
                }
                let used = self.used_ns(s);
                self.abe.delete_property_late(&mut s.cx, q, sup, a, &used);
            } else if let Some((ident, _, _)) = ident_kind(s, sel.expr) {
                if matches!(s.ast.kind(ident), Kind::QualifiedExpression { .. }) {
                    self.runtime_ident(s, sel, sup, a, Self::late_delete, |g, s, name, sup, a| g.abe.delete_property_rt(&s.cx, name, sup, a));
                } else {
                    let e = sel.expr.unwrap();
                    self.eval(s, e);
                    let name = self.ident_name(s, ident);
                    if !has_base {
                        self.abe.find_property_rt(&s.cx, name, true, a);
                    }
                    self.abe.delete_property_rt(&s.cx, name, sup, a);
                }
            } else {
                if !has_base {
                    self.abe.get_global_scope();
                }
                if let Some(e) = sel.expr {
                    self.eval(s, e);
                }
                let used = self.used_ns(s);
                self.abe.delete_property_late(&mut s.cx, q, sup, a, &used);
            }
            if void {
                self.abe.pop();
            }
            return;
        };
        let base_index = s.cx.r(r).scope_index();
        if base_index >= self.frame.first_inner_scope {
            let is_act = s.cx.scope_at(base_index).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).is_activation()).unwrap_or(false);
            if base_index != 0 && !is_act {
                self.abe.pop();
            }
            if !void {
                self.abe.push_boolean(false);
            }
        } else {
            if base_index == 0 {
                self.abe.get_global_scope();
            }
            let (name, nss, rq) = self.ref_parts(s, r);
            self.abe.delete_property(&mut s.cx, name, &nss, rq, sup, a);
            if void {
                self.abe.pop();
            }
        }
    }

    // ---------------------------------------------------------------- apply type

    fn apply_type(&mut self, s: &mut Sema, n: NodeId, sel: &Selector, type_args: Option<NodeId>) {
        let sup = self.sel_super.get(&n).copied().unwrap_or(false);
        let (q, a) = (false, false);
        match s.nodes.r(n) {
            Some(r) => {
                let Some((ident, _, _)) = ident_kind(s, sel.expr) else { return self.fail(s) };
                let name = self.ident_name(s, ident);
                let nss = s.cx.ref_namespaces(r).to_vec();
                self.abe.get_property(&mut s.cx, name, &nss, q, sup, a);
            }
            None => {
                if ident_kind(s, sel.expr).is_some() {
                    self.runtime_ident(s, sel, sup, a, Self::late_get, Self::rt_get);
                } else if let Some(e) = sel.expr {
                    self.eval(s, e);
                }
            }
        }
        let Some(ta) = type_args else { return self.fail(s) };
        let items = s.ast.list_items(ta).to_vec();
        let values = s.nodes.get(ta).map(|d| d.values.clone()).unwrap_or_default();
        for (i, item) in items.iter().enumerate() {
            let r = values.get(i).copied().flatten().and_then(Value::as_ref);
            if let Some(r) = r
                && s.cx.str(s.cx.r(r).name) == "*"
            {
                self.abe.push_null();
            } else {
                self.eval(s, *item);
            }
        }
        self.abe.apply_type(items.len() as i32);
    }

    // ---------------------------------------------------------------- call

    fn call_expression(&mut self, s: &mut Sema, n: NodeId, sel: &Selector, args: Option<NodeId>, is_new: bool) {
        let slot_kind = if is_new { K_NEW } else { K_EMPTY };
        let mut disp_kind = DISP_UNDEFINED;
        let mut call_seq = CALL_CLOSURE;
        let mut this_kind = THIS_UNDEFINED;
        let mut method_name = None;
        let (_q, a, sup) = self.sel_flags(s, n, sel);
        let mut base_index = -1;
        let scope_depth = s.cx.scopes.len() as i32 - 1;
        let mut is_localref = false;
        let r = s.nodes.r(n);
        match r {
            None => {
                call_seq = CALL_ENV_THIS_ARGS;
                disp_kind = if is_new { DISP_CONSTRUCT_CLOSURE } else { DISP_CALL_CLOSURE };
                this_kind = if is_new {
                    THIS_NONE
                } else if sel.rvalue {
                    THIS_GLOBAL
                } else {
                    THIS_BASE
                };
            }
            Some(r) => {
                let slot = s.cx.ref_slot_kind(r, K_GET);
                s.cx.ref_type(r);
                base_index = s.cx.r(r).scope_index();
                let basebui = if base_index >= 0 { s.cx.scope_at(base_index).and_then(|o| s.cx.o(o).builder) } else { None };
                is_localref = self.is_local_scope(s, base_index);
                let is_outerfunc =
                    base_index != 0 && base_index < self.frame.first_inner_scope && basebui.map(|b| s.cx.b(b).is_activation()).unwrap_or(false);
                let is_globalref = base_index == 0;
                let is_dotref = base_index == -2;
                let is_lexref = !(is_localref || is_dotref);
                let is_cinit_ref = slot.is_some() && self.is_class_initializer_reference(s, slot.and_then(|x| s.cx.s(x).value()));
                if is_cinit_ref {
                    self.abe.load_this();
                    call_seq = CALL_ARGS;
                    disp_kind = if is_new { DISP_CONSTRUCT_CLOSURE } else { DISP_CALL_CLOSURE };
                    this_kind = if is_new { THIS_NONE } else { THIS_SCOPE };
                } else if is_localref {
                    call_seq = CALL_ENV_THIS_ARGS;
                    disp_kind = DISP_CALL_CLOSURE;
                    this_kind = THIS_GLOBAL;
                } else if is_globalref || is_dotref {
                    call_seq = CALL_ARGS;
                    disp_kind = if is_new { DISP_CONSTRUCT_PROPERTY } else { DISP_CALL_PROPERTY };
                    this_kind = if is_new { THIS_NONE } else { THIS_BASE };
                } else if is_lexref {
                    call_seq = CALL_ARGS;
                    disp_kind = if is_new {
                        DISP_CONSTRUCT_PROPERTY
                    } else if is_outerfunc {
                        DISP_CALL_PROP_LEX
                    } else {
                        DISP_CALL_PROPERTY
                    };
                    this_kind = if is_new { THIS_NONE } else { THIS_BASE };
                } else {
                    s.cx.internal_error("missing call case");
                }
                let method_slot = s.cx.ref_slot_kind(r, slot_kind);
                if base_index > 0
                    && let Some(ms) = method_slot
                    && is_outerfunc
                    && !self.in_with
                    && s.cx.s(ms).method_id() >= 0
                {
                    call_seq = s.cx.s(ms).call_sequence();
                    method_name = Some(s.cx.s(ms).method_name());
                    disp_kind = DISP_CALL_FINAL;
                    this_kind = THIS_GLOBAL;
                }
                if is_new {
                    this_kind = THIS_NONE;
                }
            }
        }
        let mut temp_this_reg = -1;
        let reg_offset = self.reg_offset(s);
        let var_offset = s.cx.scope_at(scope_depth).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).var_offset).unwrap_or(0);
        match this_kind {
            THIS_GLOBAL | THIS_SCOPE | THIS_NONE => {}
            THIS_BASE => {
                if call_seq & PUSH_ENV != 0 {
                    this_kind = THIS_TEMP;
                    temp_this_reg = self.abe.allocate_temp();
                    self.abe.dup();
                    self.abe.store_register(reg_offset + temp_this_reg);
                }
            }
            _ => s.cx.internal_error("invalid this_kind"),
        }
        let size = args.map(|x| s.ast.list_items(x).len() as i32).unwrap_or(0);
        if call_seq & PUSH_ENV != 0 {
            match r {
                None => {
                    if sel.rvalue {
                        if let Some(e) = sel.expr {
                            self.eval(s, e);
                        }
                    } else if ident_kind(s, sel.expr).is_some() {
                        self.runtime_ident(s, sel, sup, a, Self::late_get, Self::rt_get);
                    } else {
                        if let Some(e) = sel.expr {
                            self.eval(s, e);
                        }
                        let used = self.used_ns(s);
                        let (q, _, _) = self.sel_flags(s, n, sel);
                        self.abe.get_property_late(&mut s.cx, q, sup, a, &used);
                    }
                }
                Some(r) if is_localref => {
                    let Some(gs) = s.cx.ref_slot_kind(r, K_GET) else { return self.fail(s) };
                    let vi = s.cx.s(gs).var_index();
                    if self.frame.register_scope_index != base_index {
                        self.get_activation_object(base_index);
                        self.abe.load_var(var_offset + vi);
                    } else {
                        self.abe.load_register(reg_offset + vi);
                    }
                }
                Some(r) => {
                    let (name, nss, rq) = self.ref_parts(s, r);
                    self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
                }
            }
        }
        if call_seq & PUSH_ENV != 0 {
            self.abe.get_scope_chain();
        }
        match this_kind {
            THIS_GLOBAL => self.abe.get_global_scope(),
            THIS_SCOPE => self.abe.get_base_object(base_index),
            THIS_BASE | THIS_NONE => {}
            THIS_TEMP => self.abe.load_register(reg_offset + temp_this_reg),
            _ => s.cx.internal_error("invalid this_kind"),
        }
        if call_seq & PUSH_ARGS != 0
            && let Some(x) = args
        {
            self.eval(s, x);
        }
        match disp_kind {
            DISP_CALL_PROPERTY | DISP_CALL_PROP_LEX | DISP_CONSTRUCT_PROPERTY => {
                let Some(r) = r else { return self.fail(s) };
                let (name, nss, rq) = self.ref_parts(s, r);
                let is_new_p = disp_kind == DISP_CONSTRUCT_PROPERTY;
                let is_lex = disp_kind == DISP_CALL_PROP_LEX;
                self.abe.call_property(&mut s.cx, name, &nss, size, rq, sup, a, is_new_p, is_lex);
            }
            DISP_CALL_CLOSURE | DISP_CONSTRUCT_CLOSURE => self.abe.invoke_closure(is_new, size),
            DISP_CALL_FINAL => {
                let mn = method_name.unwrap_or(Sym::EMPTY);
                let mi = self.abe.get_method_info(mn);
                self.abe.invoke_method(false, mi, size);
            }
            _ => s.cx.internal_error("invalid disp_kind"),
        }
        if vr(s, n) {
            self.abe.pop();
        }
        if temp_this_reg != -1 {
            self.abe.free_temp(temp_this_reg);
        }
    }

    fn invoke(&mut self, s: &mut Sema, n: NodeId, name: &str, args: Option<NodeId>) {
        let r = s.nodes.r(n);
        if r.is_none() || r.map(|r| s.cx.r(r).scope_index()) == Some(0) {
            self.abe.get_global_scope();
        }
        if let Some(a) = args {
            self.eval(s, a);
        }
        let index = invoke_index(name);
        let used = self.used_ns(s);
        self.abe.invoke_unary(&mut s.cx, index, -1, &used);
    }

    // ---------------------------------------------------------------- increment

    /// Whether a reference is to a global variable of another script, whose slot number means
    /// nothing in this one. ASC doesn't ask this for `x++` (it does for `x` and `x = 1`), and
    /// the player refuses its code with error 1026; here we do better.
    fn is_outside_global(&self, s: &mut Sema, r: RefId) -> bool {
        s.cx.r(r).scope_index() == 0
            && s.cx.ref_slot_index(r, K_GET) >= 0
            && s.cx.ref_slot_kind(r, K_GET).is_some_and(|sl| s.cx.s(sl).declared_by != s.cx.scope_at(0))
    }

    fn increment(&mut self, s: &mut Sema, n: NodeId, sel: &Selector, _op: T, is_postfix: bool) {
        let (_q, a, sup) = self.sel_flags(s, n, sel);
        let void = vr(s, n);
        let mut temp_base_reg = -1;
        let mut temp_name_reg = -1;
        let mut temp_val_reg = -1;
        let mut reg = -1;
        let nt = s.cx.no_type();
        let mut ty = s.cx.default_type_info(nt);
        let scope_depth = s.cx.scopes.len() as i32 - 1;
        let reg_offset = self.reg_offset(s);
        let var_offset = s.cx.scope_at(scope_depth).and_then(|o| s.cx.o(o).builder).map(|b| s.cx.b(b).var_offset).unwrap_or(0);
        let Some(op_slot) = self.cd(n).and_then(|d| d.slot) else { return self.fail(s) };
        let method_id = s.cx.s(op_slot).method_id();
        macro_rules! lazy {
            ($t:ident) => {{
                if $t == -1 {
                    $t = self.abe.allocate_temp();
                }
                $t
            }};
        }
        let r = s.nodes.r(n);
        match r {
            None => {
                self.abe.dup();
                let t = lazy!(temp_base_reg);
                self.abe.store_register(reg_offset + t);
                if let Some(e) = sel.expr {
                    self.eval(s, e);
                }
                self.abe.dup();
                let t = lazy!(temp_name_reg);
                self.abe.store_register(reg_offset + t);
                let used = self.used_ns(s);
                self.abe.invoke_unary(&mut s.cx, UNARY_Get, -1, &used);
                if is_postfix && !void {
                    self.abe.to_double();
                    self.abe.dup();
                }
            }
            Some(r) => {
                let slot = s.cx.ref_slot(r);
                ty = s.cx.ref_type(r);
                let already_int = method_id == UNARY_IncrementOp_I
                    || method_id == UNARY_IncrementLocalOp_I
                    || method_id == UNARY_DecrementOp_I
                    || method_id == UNARY_IncrementLocalOp_I;
                let base_index = s.cx.r(r).scope_index();
                let slot_index = s.cx.ref_slot_index(r, K_GET);
                let (name, nss, rq) = self.ref_parts(s, r);
                if self.is_outside_global(s, r) {
                    self.abe.find_property(&mut s.cx, name, &nss, true, rq, a);
                    self.abe.dup();
                    let t = lazy!(temp_base_reg);
                    self.abe.store_register(reg_offset + t);
                    self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
                } else if slot_index < 0 || base_index < 0 {
                    if base_index == 0 {
                        self.abe.get_global_scope();
                    }
                    self.abe.dup();
                    let t = lazy!(temp_base_reg);
                    self.abe.store_register(reg_offset + t);
                    self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
                } else if base_index == 0 {
                    let Some(sl) = slot else { return self.fail(s) };
                    let vi = s.cx.s(sl).var_index();
                    self.abe.load_global(vi);
                } else if self.is_local_scope(s, base_index) {
                    let Some(gs) = s.cx.ref_slot_kind(r, K_GET) else { return self.fail(s) };
                    let vi = s.cx.s(gs).var_index();
                    reg = vi;
                    if self.frame.register_scope_index != base_index {
                        self.get_activation_object(base_index);
                        self.abe.load_var(var_offset + vi);
                    } else {
                        self.abe.load_register(reg_offset + vi);
                    }
                } else {
                    self.abe.dup();
                    let t = lazy!(temp_base_reg);
                    self.abe.store_register(reg_offset + t);
                    self.abe.get_property(&mut s.cx, name, &nss, rq, sup, a);
                }
                if is_postfix && !void {
                    if !already_int {
                        self.abe.to_double();
                    }
                    self.abe.dup();
                }
            }
        }
        let used = self.used_ns(s);
        self.abe.invoke_unary(&mut s.cx, method_id, reg_offset + reg, &used);
        match r {
            None => {
                if !is_postfix && !void {
                    self.abe.dup();
                }
                let t = lazy!(temp_val_reg);
                self.abe.store_register(reg_offset + t);
                self.abe.load_register(reg_offset + temp_base_reg);
                self.abe.load_register(reg_offset + temp_name_reg);
                self.abe.load_register(reg_offset + t);
                let used = self.used_ns(s);
                self.abe.invoke_unary(&mut s.cx, UNARY_Put, -1, &used);
            }
            Some(r) => {
                let slot = s.cx.ref_slot(r);
                let base_index = s.cx.r(r).scope_index();
                let slot_index = s.cx.ref_slot_index(r, K_SET);
                let (name, nss, rq) = self.ref_parts(s, r);
                if slot_index < 0 || base_index < 0 || self.is_outside_global(s, r) {
                    if !is_postfix && !void {
                        self.abe.dup();
                    }
                    let t = lazy!(temp_val_reg);
                    self.abe.store_register(reg_offset + t);
                    let b = lazy!(temp_base_reg);
                    self.abe.load_register(reg_offset + b);
                    self.abe.load_register(reg_offset + t);
                    self.abe.set_property(&mut s.cx, name, &nss, rq, sup, a, false);
                } else if base_index == 0 {
                    if !is_postfix && !void {
                        self.abe.dup();
                    }
                    let t = lazy!(temp_val_reg);
                    self.abe.store_register(reg_offset + t);
                    self.abe.load_register(reg_offset + t);
                    let Some(sl) = slot else { return self.fail(s) };
                    let vi = s.cx.s(sl).var_index();
                    self.abe.store_global(vi);
                } else if self.is_local_scope(s, base_index) {
                    if !is_postfix && !void {
                        self.abe.dup();
                    }
                    let Some(gs) = s.cx.ref_slot_kind(r, K_GET) else { return self.fail(s) };
                    let Some(st) = s.cx.s(gs).ty else { return self.fail(s) };
                    let qn = s.cx.ti_name(st);
                    self.abe.check_type(&mut s.cx, &qn);
                    let vi = s.cx.s(gs).var_index();
                    if self.frame.register_scope_index != base_index {
                        self.get_activation_object(base_index);
                        self.abe.swap();
                        self.abe.store_var(var_offset + vi);
                    } else {
                        self.abe.store_register(reg_offset + vi);
                    }
                } else {
                    if !is_postfix && !void {
                        self.abe.dup();
                    }
                    let t = lazy!(temp_val_reg);
                    self.abe.store_register(reg_offset + t);
                    let b = lazy!(temp_base_reg);
                    self.abe.load_register(reg_offset + b);
                    self.abe.load_register(reg_offset + t);
                    self.abe.set_property(&mut s.cx, name, &nss, rq, sup, a, false);
                }
            }
        }
        let _ = ty;
        for t in [temp_val_reg, temp_base_reg, temp_name_reg] {
            if t != -1 {
                self.abe.free_temp(t);
            }
        }
    }

    // ---------------------------------------------------------------- operators

    pub(super) fn unary(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::Unary { op, expr } = *s.ast.kind(n) else { return };
        if op == T::Void {
            if !matches!(s.ast.kind(expr), Kind::LiteralNumber(_)) {
                crate::sema::nodes::void_result(&s.ast, &mut s.nodes, expr);
                self.eval(s, expr);
            }
            if !vr(s, n) {
                self.abe.push_undefined();
            }
            return;
        }
        let Some(sl) = self.cd(n).and_then(|d| d.slot) else { return self.fail(s) };
        let call_seq = s.cx.s(sl).call_sequence();
        if call_seq & PUSH_THIS != 0 {
            self.abe.get_global_scope();
        }
        if call_seq & PUSH_OPD1 != 0 {
            if op == T::Typeof {
                let old = self.in_typeof;
                self.in_typeof = true;
                self.eval(s, expr);
                self.in_typeof = old;
            } else {
                self.eval(s, expr);
            }
        }
        let mid = s.cx.s(sl).method_id();
        let used = self.used_ns(s);
        self.abe.invoke_unary(&mut s.cx, mid, -1, &used);
        if vr(s, n) {
            self.abe.pop();
        }
    }

    pub(super) fn binary(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::Binary { op, lhs, rhs } = *s.ast.kind(n) else { return };
        if op == T::Empty {
            self.eval(s, lhs);
        } else {
            let Some(sl) = self.cd(n).and_then(|d| d.slot) else { return self.fail(s) };
            match s.cx.s(sl).method_id() {
                BINARY_LogicalAndOp_II | BINARY_LogicalAndOp_BB => {
                    self.eval(s, lhs);
                    self.abe.dup();
                    self.abe.if_(IF_false);
                    self.abe.pop();
                    self.eval(s, rhs);
                    let ip = self.abe.ip();
                    self.abe.patch_if(ip);
                }
                BINARY_LogicalAndOp => {
                    self.eval(s, lhs);
                    self.abe.dup();
                    self.abe.to_boolean();
                    self.abe.to_native_bool();
                    self.abe.if_(IF_false);
                    self.abe.pop();
                    self.eval(s, rhs);
                    let ip = self.abe.ip();
                    self.abe.patch_if(ip);
                }
                BINARY_LogicalOrOp_II | BINARY_LogicalOrOp_BB => {
                    self.eval(s, lhs);
                    self.abe.dup();
                    self.abe.if_(IF_true);
                    self.abe.pop();
                    self.eval(s, rhs);
                    let ip = self.abe.ip();
                    self.abe.patch_if(ip);
                }
                BINARY_LogicalOrOp => {
                    self.eval(s, lhs);
                    self.abe.dup();
                    self.abe.to_boolean();
                    self.abe.to_native_bool();
                    self.abe.if_(IF_true);
                    self.abe.pop();
                    self.eval(s, rhs);
                    let ip = self.abe.ip();
                    self.abe.patch_if(ip);
                }
                BINARY_IsOp | BINARY_AsOp => self.eval(s, lhs),
                mid => {
                    self.eval(s, lhs);
                    self.eval(s, rhs);
                    self.abe.invoke_binary(mid);
                }
            }
        }
        if vr(s, n) {
            self.abe.pop();
        }
    }

    // ---------------------------------------------------------------- literals

    pub(super) fn literal_regexp(&mut self, s: &mut Sema, n: NodeId, value: &[u16]) {
        if vr(s, n) {
            return;
        }
        let pns = s.cx.public_namespace();
        let name = s.cx.intern("RegExp");
        self.abe.find_property(&mut s.cx, name, &[pns], true, true, false);
        self.abe.get_property(&mut s.cx, name, &[pns], true, false, false);
        let end = value.iter().rposition(|&c| c == b'/' as u16).map(|i| i as i32).unwrap_or(-1);
        let length = value.len() as i32;
        if end > 0 && end < length - 1 {
            self.abe.push_string(&value[1..end as usize]);
            self.abe.push_string(&value[end as usize + 1..]);
            self.abe.invoke_closure(true, 2);
        } else {
            let hi = (length - 1).max(1) as usize;
            self.abe.push_string(value.get(1..hi).unwrap_or(&[]));
            self.abe.invoke_closure(true, 1);
        }
    }

    pub(super) fn literal_vector(&mut self, s: &mut Sema, n: NodeId, vector_type: NodeId, elements: Option<NodeId>) {
        let vname = s.cx.intern("Vector");
        let vns_name = s.cx.intern("__AS3__.vec");
        let vns = s.cx.get_namespace(vns_name, NS_PUBLIC);
        self.abe.find_property(&mut s.cx, vname, &[vns], true, false, false);
        self.eval(s, vector_type);
        let items = elements.map(|e| s.ast.list_items(e).to_vec()).unwrap_or_default();
        let it = s.cx.int_type();
        let tid = s.cx.type_id(it);
        self.abe.push_number(NumberConstant::Int(items.len() as i32), tid);
        self.abe.invoke_closure(true, 1);
        if elements.is_some() {
            let pns = s.cx.public_namespace();
            for (i, item) in items.into_iter().enumerate() {
                self.abe.dup();
                self.abe.push_number(NumberConstant::Int(i as i32), tid);
                self.eval(s, item);
                self.abe.set_property_late(&mut s.cx, false, false, false, &[pns], false);
            }
        }
        if vr(s, n) {
            self.abe.pop();
        }
    }

    pub(super) fn literal_xml(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::LiteralXml { list, is_xmllist } = *s.ast.kind(n) else { return };
        if vr(s, n) {
            return;
        }
        let pns = s.cx.public_namespace();
        let name = s.cx.intern(if is_xmllist { "XMLList" } else { "XML" });
        self.abe.find_property(&mut s.cx, name, &[pns], true, true, false);
        self.abe.get_property(&mut s.cx, name, &[pns], true, false, false);
        self.eval(s, list);
        self.abe.invoke_closure(true, 1);
    }

    // ---------------------------------------------------------------- super, dxns

    pub(super) fn super_statement(&mut self, s: &mut Sema, _n: NodeId, call: NodeId) {
        let depth = s.cx.scopes.len() as i32;
        let Some(iframe) = s.cx.scope_at(depth - 2) else { return self.fail(s) };
        let basebui = match s.cx.o(iframe).builder.map(|b| s.cx.b(b).kind.clone()) {
            Some(crate::sema::builder::BuilderKind::Instance { basebui, .. }) => basebui,
            _ => return self.fail(s),
        };
        if basebui.is_some() {
            self.abe.load_this();
            let sel = match *s.ast.kind(call) {
                Kind::MemberExpression { selector, .. } => selector,
                _ => call,
            };
            let args = match s.ast.kind(sel) {
                Kind::Selector(Selector { kind: SelKind::Call { args, .. }, .. }) => *args,
                _ => None,
            };
            let size = args.map(|a| s.ast.list_items(a).len() as i32).unwrap_or(0);
            if size != 0
                && let Some(a) = args
            {
                self.eval(s, a);
            }
            self.abe.invoke_super(&mut s.cx, true, size);
        }
    }

    pub(super) fn default_xml_namespace(&mut self, s: &mut Sema, n: NodeId, expr: NodeId) {
        match s.nodes.r(n) {
            None => {
                self.eval(s, expr);
                self.abe.default_xml_namespace_late();
            }
            Some(r) => match s.cx.ref_value(r) {
                Some(Value::Obj(o)) => {
                    let name = s.cx.strs.get(s.cx.o(o).name).to_vec();
                    self.abe.default_xml_namespace(&name);
                }
                _ => {
                    self.eval(s, expr);
                    self.abe.default_xml_namespace_late();
                }
            },
        }
    }
}

/// `InvokeNode.index`: the operator an internal invoke names.
fn invoke_index(name: &str) -> i32 {
    match name {
        "[[HasMoreNames]]" => UNARY_HasMoreNames,
        "[[NextName]]" => UNARY_NextName,
        "[[NextValue]]" => UNARY_NextValue,
        "[[ToXMLString]]" => UNARY_ToXMLString,
        "[[ToXMLAttrString]]" => UNARY_ToXMLAttrString,
        "[[CheckFilterOperand]]" => UNARY_CheckFilterOp,
        _ => 0,
    }
}
