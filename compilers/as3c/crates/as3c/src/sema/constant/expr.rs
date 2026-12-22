//! ConstantEvaluator: expressions.

use super::*;
use crate::sema::builder::BuilderKind;
use crate::sema::runtime::*;
use as3c_syntax::token::T;

const USE_NUMBER: i32 = 0;
const USE_DECIMAL: i32 = 1;
const USE_DOUBLE: i32 = 2;
const USE_INT: i32 = 3;
const USE_UINT: i32 = 4;

impl ConstantEvaluator<'_> {
    fn base_of(&self, n: NodeId) -> Option<ObjId> {
        self.fa.fnd.get(&n).and_then(|d| d.selector_base)
    }

    fn mode(&self, s: &Sema, n: NodeId) -> T {
        s.ast.selector(n).map(|x| x.mode).unwrap_or(T::Empty)
    }

    /// `base.isDynamic() || (base type is Function && builder not Global)` as ASC tests it.
    fn base_is_checked(&self, s: &mut Sema, base: ObjId) -> bool {
        let ft = s.cx.function_type();
        let bt = s.cx.obj_type(base);
        let is_global = s.cx.o(base).builder.map(|b| s.cx.b(b).is_global()).unwrap_or(false);
        !s.cx.is_dynamic(base) || (s.cx.ti(bt).ty == Some(ft) && !is_global)
    }

    fn base_type_name(&self, s: &mut Sema, base: ObjId) -> String {
        let t = s.cx.obj_type(base);
        s.cx.ti_name_string(t)
    }

    /// The "undefined property" / "inaccessible property" check on a reference's base.
    fn undefined_property_check(&mut self, s: &mut Sema, r: RefId, pos: i32) {
        let Some(base) = s.cx.r(r).base else { return };
        if !self.base_is_checked(s, base) {
            return;
        }
        let name = s.cx.r(r).name;
        let ns = s.cx.str(name);
        let tn = self.base_type_name(s, base);
        if s.cx.has_name_unqualified(base, name, K_GET) {
            self.error(s, pos, kError_InaccessiblePropertyReference, &[&ns, &tn]);
        } else {
            self.error(s, pos, kError_UndefinedProperty, &[&ns, &tn]);
        }
    }

    pub(super) fn selector(&mut self, s: &mut Sema, n: NodeId, sel: Selector) -> Option<Value> {
        match sel.kind {
            SelKind::Get => self.get_expression(s, n, sel.expr),
            SelKind::Set { args, .. } => self.set_expression(s, n, sel.expr, args),
            SelKind::Call { args, is_new, .. } => self.call_expression(s, n, sel.expr, args, is_new),
            SelKind::ApplyType { .. } => self.apply_type_expr(s, n, sel.expr),
            SelKind::Delete { .. } => self.delete_expression(s, n, sel.expr),
            SelKind::Increment { op, .. } => self.increment(s, n, sel.expr, op),
            SelKind::Invoke { name, args } => self.invoke(s, name, args),
        }
    }

    fn get_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        let r = s.nodes.r(n);
        if let Some(r) = r {
            let rb = self.rch_bits.clone();
            s.cx.ref_calc_use_definitions(r, &rb);
            if s.cx.ref_used_before_initialized(r)
                && let Some(sl) = s.cx.ref_slot_kind(r, K_GET)
            {
                s.cx.sm(sl).set_needs_init(true);
            }
            s.cx.ref_type_kind(r, K_GET);
            if s.cx.use_static_semantics && s.cx.ref_slot_kind(r, K_GET).is_none() {
                let p = self.pos(s, n);
                self.undefined_property_check(s, r, p);
            }
            return Some(Value::Ref(r));
        }
        let base = self.base_of(n);
        if base.is_some() && self.mode(s, n) == T::LeftBracket {
            if let Some(e) = expr {
                self.eval(s, e);
            }
            let mut val = self.nt_proto(s);
            if let Some(b) = base
                && let Some(t) = s.cx.o(b).ty
            {
                let tv = s.cx.tv(t);
                val = match s.cx.td(tv).indexed_type {
                    Some(it) => self.proto_of_type(s, it),
                    None => self.nt_proto(s),
                };
            }
            return val;
        }
        if let Some(e) = expr {
            self.eval(s, e);
        }
        self.nt_proto(s)
    }

    fn is_lvalue(&self, s: &Sema, n: NodeId) -> bool {
        match s.ast.kind(n) {
            Kind::Identifier { .. } | Kind::QualifiedIdentifier { .. } | Kind::QualifiedExpression { .. } | Kind::StoreRegister { .. } => true,
            Kind::Selector(Selector { kind: SelKind::Get, .. }) => true,
            Kind::List { items } => items.len() == 1 && self.is_lvalue(s, items[0]),
            Kind::MemberExpression { selector, .. } => self.is_lvalue(s, *selector),
            Kind::TypeExpression { expr, .. } => self.is_lvalue(s, *expr),
            _ => false,
        }
    }

    /// `SetExpressionNode.getKillBits()`.
    fn set_kill_bits(&self, s: &Sema, n: NodeId, gen_bits: &Option<BitSet>) -> Option<BitSet> {
        match s.nodes.r(n).and_then(|r| s.cx.r(r).slot) {
            Some(sl) => {
                let db = s.cx.s(sl).def_bits.clone();
                if db.is_some() { BitSet::xor(&db, gen_bits) } else { gen_bits.clone() }
            }
            None => None,
        }
    }

    fn args_add_type(&mut self, args: NodeId, t: TiId) {
        self.cd(args).expected_types.get_or_insert_with(Vec::new).push(t);
    }

    fn set_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, args: Option<NodeId>) -> Option<Value> {
        let base = self.base_of(n);
        let Some(args) = args else {
            s.cx.abort = true;
            return None;
        };
        let r = s.nodes.r(n);
        let expr_lvalue = expr.map(|e| self.is_lvalue(s, e)).unwrap_or(false);
        if base.is_none() && !expr_lvalue {
            let p = self.pos(s, n);
            self.error(s, p, kError_AssignmentToNonRefVar, &[]);
        } else if let Some(r) = r {
            if self.fa.fnd.get(&n).map(|d| d.is_initializer).unwrap_or(false) {
                let rb = self.rch_bits.clone();
                s.cx.ref_calc_use_definitions(r, &rb);
                if !s.cx.ref_used_before_initialized(r)
                    && let Some(sl) = s.cx.ref_slot_kind(r, K_GET)
                {
                    s.cx.sm(sl).set_needs_init(true);
                }
            }
            let slot = s.cx.ref_slot_kind(r, K_SET);
            s.cx.ref_type_kind(r, K_SET);
            match slot {
                Some(sl) => {
                    let types = s.cx.s(sl).types.clone().unwrap_or_default();
                    if s.cx.s(sl).var_index() < 0 && types.len() == 1 {
                        self.args_add_type(args, types[0]);
                    } else {
                        let t = s.cx.s(sl).ty;
                        match t {
                            Some(t) => self.args_add_type(args, t),
                            None => self.cd(args).expected_types.get_or_insert_with(Vec::new).push(TiId(u32::MAX)),
                        }
                    }
                }
                None => {
                    let nt = self.nt_ti(s);
                    self.args_add_type(args, nt);
                }
            }
        } else if base.is_some() && self.mode(s, n) == T::LeftBracket {
            if let Some(e) = expr {
                self.eval(s, e);
            }
            let mut t = self.nt_ti(s);
            if let Some(b) = base
                && let Some(bt) = s.cx.o(b).ty
            {
                let tv = s.cx.tv(bt);
                t = match s.cx.td(tv).indexed_type {
                    Some(it) => s.cx.default_type_info(it),
                    None => self.nt_ti(s),
                };
            }
            self.args_add_type(args, t);
        } else {
            if let Some(e) = expr {
                self.eval(s, e);
            }
            let nt = self.nt_ti(s);
            self.args_add_type(args, nt);
        }
        let val = self.eval(s, args);
        let ty = match val {
            Some(v) => self.value_type(s, v),
            None => self.nt_ti(s),
        };
        if s.cx.use_static_semantics
            && let Some(r) = r
        {
            let mut slot = s.cx.ref_slot_kind(r, K_SET);
            let gen_bits = self.fa.fnd.get(&n).and_then(|d| d.gen_bits.clone());
            let kill = self.set_kill_bits(s, n, &gen_bits);
            let rchkill = and_count(&self.rch_bits, &kill);
            let scope_index = s.cx.r(r).scope_index();
            let base_index = s.cx.scopes.len() as i32 - 1;
            let tt = s.cx.type_type();
            let ft = s.cx.function_type();
            let first_arg = s.ast.list_items(args).first().copied();
            let p = self.pos(s, n);
            let rn = s.cx.str(s.cx.r(r).name);
            let slot_ty = slot.and_then(|sl| s.cx.s(sl).ty).and_then(|t| s.cx.ti(t).ty);
            if let Some(sl) = slot
                && s.cx.s(sl).is_const()
                && slot_ty == Some(tt)
            {
                if !first_arg.map(|a| matches!(s.ast.kind(a), Kind::ClassDefinition { .. })).unwrap_or(false) && s.cx.slot_object_value(sl).is_some()
                {
                    self.error(s, p, kError_AssignmentToDefinedClass, &[&rn]);
                }
            } else if let Some(sl) = slot
                && s.cx.s(sl).is_const()
                && slot_ty == Some(ft)
            {
                let is_fdef = first_arg
                    .map(|a| matches!(s.ast.kind(a), Kind::FunctionCommon(_)) && self.fa.funs.get(&a).and_then(|f| f.def).is_some())
                    .unwrap_or(false);
                if !is_fdef {
                    let is_xml = self.ref_base_is_xml(s, r);
                    if !is_xml && s.cx.slot_object_value(sl).is_some() {
                        self.error(s, p, kError_AssignmentToDefinedFunction, &[&rn]);
                    }
                }
            } else if let Some(sl) = slot
                && s.cx.s(sl).is_const()
                && (s.cx.s(sl).is_imported() || scope_index != base_index || self.has_value(s, val) || rchkill > 0)
            {
                self.error(s, p, kError_AssignmentToConstVar, &[]);
            } else if slot.is_none() {
                slot = s.cx.ref_slot_kind(r, K_GET);
                match slot {
                    Some(sl) => {
                        let st = s.cx.s(sl).ty.and_then(|t| s.cx.ti(t).ty);
                        if st == Some(ft) && s.cx.slot_object_value(sl).is_some() {
                            let fa = first_arg.unwrap_or(n);
                            let synthetic = s.ast.pos(fa) == 0;
                            let coerce_not_fc = match s.ast.kind(fa) {
                                Kind::Coerce { expr, .. } => !matches!(s.ast.kind(*expr), Kind::FunctionCommon(_)),
                                _ => false,
                            };
                            if (!synthetic || coerce_not_fc) && !self.ref_base_is_xml(s, r) {
                                let ep = expr.map(|e| self.pos(s, e)).unwrap_or(0);
                                let pp = if s.ast.pos(n) == 0 { ep } else { p };
                                self.error(s, pp, kError_AssignmentToDefinedFunction, &[&rn]);
                            }
                        } else {
                            self.error(s, p, kError_PropertyIsReadOnly, &[]);
                        }
                    }
                    None => {
                        let ep = expr.map(|e| self.pos(s, e)).unwrap_or(0);
                        self.undefined_property_check(s, r, ep);
                    }
                }
            }
        }
        let gen_bits = self.fa.fnd.get(&n).and_then(|d| d.gen_bits.clone());
        s.cx.set_def_type(&gen_bits, ty);
        let kill = self.set_kill_bits(s, n, &gen_bits);
        self.rch_bits = BitSet::reset_set(self.rch_bits.take(), &kill, &gen_bits);
        if let Some(r) = r {
            let rb = self.rch_bits.clone();
            s.cx.ref_calc_use_definitions(r, &rb);
        }
        self.cd(n).value_type = Some(ty);
        val
    }

    fn ref_base_is_xml(&self, s: &mut Sema, r: RefId) -> bool {
        let Some(base) = s.cx.r(r).base else { return false };
        let t = s.cx.obj_type(base);
        let tv = s.cx.ti(t).ty;
        let (x, xl) = (s.cx.xml_type(), s.cx.xml_list_type());
        tv == Some(x) || tv == Some(xl)
    }

    fn call_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, args: Option<NodeId>, is_new: bool) -> Option<Value> {
        let mut slot: Option<SlotIdx> = None;
        let nt_ti = self.nt_ti(s);
        let mut ty = nt_ti;
        let kind = if is_new { K_NEW } else { K_EMPTY };
        let r = s.nodes.r(n);
        let p = self.pos(s, n);
        if let Some(r) = r {
            let rb = self.rch_bits.clone();
            s.cx.ref_calc_use_definitions(r, &rb);
            slot = s.cx.ref_slot_kind(r, kind);
            ty = s.cx.ref_type_kind(r, kind);
            if s.cx.use_static_semantics {
                if slot.is_none() {
                    slot = s.cx.ref_slot_kind(r, K_GET);
                    if let Some(sl) = slot {
                        let t = s.cx.s(sl).ty.and_then(|t| s.cx.ti(t).ty);
                        let (tt, ft, ot, nt) = (s.cx.type_type(), s.cx.function_type(), s.cx.object_type(), s.cx.no_type());
                        if t != Some(tt) && t != Some(ft) && t != Some(ot) && t != Some(nt) {
                            slot = None;
                            s.cx.rm(r).slot = None;
                        }
                    }
                    if slot.is_none() {
                        let rn = s.cx.str(s.cx.r(r).name);
                        match s.cx.r(r).base {
                            None => {
                                if s.cx.with_depth == -1 {
                                    self.error(s, p, kError_Strict_PlainUndefinedMethod, &[&rn]);
                                }
                            }
                            Some(base) => {
                                if self.base_is_checked(s, base) {
                                    let nt = s.cx.no_type();
                                    let base_is_type = s.cx.is_type(base);
                                    let has_type = s.cx.o(base).ty.map(|t| s.cx.ti(t).ty != Some(nt)).unwrap_or(false);
                                    if base_is_type || has_type {
                                        let class_name = if base_is_type { "Class".to_string() } else { self.base_type_name(s, base) };
                                        let name = s.cx.r(r).name;
                                        if s.cx.has_name_unqualified(base, name, K_GET) {
                                            self.error(s, p, kError_InaccessibleMethodReference, &[&rn, &class_name]);
                                        } else {
                                            self.error(s, p, kError_Strict_UndefinedMethod, &[&rn, &class_name]);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if slot.is_some() {
                        s.cx.rm(r).slot = None;
                        slot = None;
                    }
                }
            }
            if slot.is_none() && is_new {
                let call_slot = s.cx.ref_slot_kind(r, K_EMPTY);
                let get_slot = s.cx.ref_slot_kind(r, K_GET);
                if let (Some(_), Some(g)) = (call_slot, get_slot)
                    && let Some(d) = s.cx.s(g).declared_by
                    && s.cx.o(d).builder.map(|b| s.cx.b(b).is_class() || s.cx.b(b).is_instance()).unwrap_or(false)
                {
                    self.error(s, p, kError_MethodIsNotAConstructor, &[]);
                }
            }
            if is_new
                && let Some(sl) = slot
                && let Some(st) = s.cx.s(sl).ty
            {
                let t = s.cx.tv(st);
                if s.cx.o(t).builder.map(|b| matches!(s.cx.b(b).kind, BuilderKind::Class { is_interface: true, .. })).unwrap_or(false) {
                    self.error(s, p, kError_CannotInstantiateInterface, &[]);
                }
            }
        } else {
            match expr {
                Some(e) => {
                    self.eval(s, e);
                }
                None => s.cx.abort = true,
            }
        }
        let mut call_of_class = false;
        if !is_new
            && let Some(r) = r
            && let Some(ns) = s.cx.ref_slot_kind(r, K_NEW)
            && let Some(t) = s.cx.s(ns).ty
        {
            let nt = s.cx.no_type();
            if s.cx.ti(t).ty != Some(nt) {
                call_of_class = true;
            }
        }
        if call_of_class {
            match args {
                Some(a) => {
                    if s.cx.use_static_semantics && self.cnd.get(&a).and_then(|d| d.expected_types.as_ref()).is_none() {
                        self.args_add_type(a, nt_ti);
                        self.cd(a).decl_styles.get_or_insert_with(Vec::new).push(PARAM_REQUIRED);
                    }
                    self.eval(s, a);
                }
                None => {
                    if s.cx.use_static_semantics {
                        let rn = s.nodes.r(n).map(|r| s.cx.str(s.cx.r(r).name)).unwrap_or_default();
                        if rn != "Date" {
                            self.error(s, p, kError_WrongNumberOfArguments, &["1"]);
                        }
                    }
                }
            }
        } else {
            match args {
                Some(a) => {
                    if let Some(sl) = slot {
                        let types = s.cx.s(sl).types.clone();
                        let styles = s.cx.s(sl).decl_styles().cloned();
                        let d = self.cd(a);
                        d.expected_types = types;
                        d.decl_styles = styles;
                    }
                    if s.cx.use_static_semantics
                        && is_new
                        && let Some(r) = r
                        && s.cx.ref_slot_kind(r, K_NEW).is_some()
                        && self.cnd.get(&a).and_then(|d| d.decl_styles.as_ref()).is_none()
                    {
                        self.error(s, p, kError_WrongNumberOfArguments, &["0"]);
                    }
                    self.eval(s, a);
                }
                None => {
                    if let Some(sl) = slot
                        && s.cx.use_static_semantics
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
                        self.error(s, p, kError_WrongNumberOfArguments, &[&expected.to_string()]);
                    }
                }
            }
        }
        if is_new {
            let tv = s.cx.tv(ty);
            ty = s.cx.type_info(tv, false);
        }
        self.ti_proto(s, ty)
    }

    fn invoke(&mut self, s: &mut Sema, name: &str, args: Option<NodeId>) -> Option<Value> {
        let (arg_t, ty) = match name {
            "[[HasMoreNames]]" => (s.cx.int_type(), s.cx.int_type()),
            "[[NextValue]]" => (s.cx.int_type(), s.cx.no_type()),
            "[[NextName]]" => (s.cx.int_type(), s.cx.string_type()),
            "[[ToXMLString]]" | "[[ToXMLAttrString]]" => (s.cx.no_type(), s.cx.string_type()),
            "[[CheckFilterOperand]]" => (s.cx.no_type(), s.cx.no_type()),
            _ => (s.cx.no_type(), s.cx.no_type()),
        };
        let Some(a) = args else {
            s.cx.abort = true;
            return None;
        };
        let ati = s.cx.default_type_info(arg_t);
        self.args_add_type(a, ati);
        self.eval(s, a);
        self.proto_of_type(s, ty)
    }

    fn apply_type_expr(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        let r = s.nodes.r(n)?;
        let val = match expr {
            Some(e) => self.eval(s, e),
            None => None,
        };
        let rb = self.rch_bits.clone();
        s.cx.ref_calc_use_definitions(r, &rb);
        s.cx.ref_slot_kind(r, K_EMPTY);
        s.cx.ref_type_kind(r, K_EMPTY);
        if s.cx.use_static_semantics
            && let Some(Value::Obj(t)) = val
            && s.cx.is_type(t)
        {
            let nt = s.cx.no_type();
            if t != nt && !s.cx.td(t).is_parameterized {
                s.cx.internal_error("Illegal use of parameterized type");
            }
        }
        Some(Value::Ref(r))
    }

    fn delete_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        if let Some(r) = s.nodes.r(n) {
            let rb = self.rch_bits.clone();
            s.cx.ref_calc_use_definitions(r, &rb);
            if s.cx.use_static_semantics {
                let slot = s.cx.ref_slot_kind(r, K_GET);
                let ep = expr.map(|e| self.pos(s, e)).unwrap_or(0);
                if slot.is_none() {
                    self.undefined_property_check(s, r, ep);
                }
                let is_dynamic = s.cx.r(r).base.map(|b| s.cx.is_dynamic(b)).unwrap_or(false);
                if slot.is_some() && !self.in_with && !is_dynamic {
                    let rn = s.cx.str(s.cx.r(r).name);
                    self.error(s, ep, kError_Strict_AttemptToDeleteFixedProperty, &[&rn]);
                }
            }
        } else if let Some(e) = expr {
            self.eval(s, e);
        }
        let g = s.cx.builtin_scope()?;
        let slot = s.cx.get_slot(g, SLOT_Global_DeleteOp)?;
        self.cd(n).slot = Some(slot);
        let t = s.cx.s(slot).ty?;
        self.ti_proto(s, t)
    }

    fn increment(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, op: T) -> Option<Value> {
        let Some(expr) = expr else {
            s.cx.abort = true;
            return None;
        };
        let mut val = self.eval(s, expr);
        let mode = self.mode(s, n);
        if !(mode == T::Dot || mode == T::Empty) {
            val = None;
        }
        let ty = val.map(|v| self.value_type(s, v));
        let p = self.pos(s, n);
        if let Some(r) = s.nodes.r(n) {
            let rb = self.rch_bits.clone();
            s.cx.ref_calc_use_definitions(r, &rb);
            let slot = s.cx.ref_slot_kind(r, K_GET);
            if s.cx.use_static_semantics && slot.is_none() {
                self.undefined_property_check(s, r, p);
            }
            if let Some(sl) = slot
                && !s.cx.s(sl).is_variable()
                && s.cx.ref_slot_kind(r, K_SET).is_none()
            {
                self.error(s, p, if op == T::PlusPlus { kError_InvalidIncrementOperand } else { kError_InvalidDecrementOperand }, &[]);
            }
        } else if let Kind::QualifiedExpression { .. } = s.ast.kind(expr)
            && self.fa.fnd.get(&expr).and_then(|d| d.qe_nss).is_some()
        {
            self.error(s, p, if op == T::PlusPlus { kError_InvalidIncrementOperand } else { kError_InvalidDecrementOperand }, &[]);
        }
        let g = s.cx.builtin_scope()?;
        let mut slot_index = if op == T::PlusPlus { SLOT_Global_IncrementOp } else { SLOT_Global_DecrementOp };
        let ut = s.cx.uint_type();
        if let Some(t) = ty
            && s.cx.ti(t).ty != Some(ut)
        {
            let tv = s.cx.tv(t);
            slot_index = self.overload_index1(s, g, slot_index, tv);
        }
        let sl = s.cx.get_slot(g, slot_index);
        self.cd(n).slot = sl;
        let sref = match val {
            Some(Value::Ref(r)) => s.cx.ref_slot(r),
            _ => None,
        };
        let mut atype = match (sref, val) {
            (Some(x), _) => s.cx.s(x).ty,
            (None, Some(v)) => Some(self.value_type(s, v)),
            (None, None) => Some(self.nt_ti(s)),
        };
        let cnt = self.current_number_type(s, n);
        self.coerce_t(s, expr, &mut atype, Some(cnt));
        match ty {
            Some(t) => self.ti_proto(s, t),
            None => None,
        }
    }

    fn current_number_type(&self, s: &mut Sema, n: NodeId) -> ObjId {
        let u = self.fa.fnd.get(&n).and_then(|d| d.number_usage).map(|u| u.usage).unwrap_or(USE_NUMBER);
        match u {
            USE_INT => s.cx.int_type(),
            USE_UINT => s.cx.uint_type(),
            USE_DECIMAL => s.cx.decimal_type().unwrap_or_else(|| s.cx.double_type()),
            _ => s.cx.double_type(),
        }
    }

    /// `ObjectValue.getOverloadIndex(cx, slot_index, t1)` (Slot.dispatch).
    pub(super) fn overload_index1(&self, s: &mut Sema, g: ObjId, slot_index: i32, t1: ObjId) -> i32 {
        let Some(sl) = s.cx.get_slot(g, slot_index) else { return slot_index };
        let mut found = false;
        let mut value = 0;
        let mut result = None;
        if let Some(ov) = s.cx.s(sl).unary_overloads.clone() {
            let t1id = s.cx.type_id(t1);
            for (t, idx) in ov {
                if t == t1 {
                    result = Some(idx);
                    break;
                } else if s.cx.type_id(t) & t1id != 0 {
                    if !found {
                        found = true;
                        value = idx;
                    } else {
                        result = Some(0);
                        break;
                    }
                }
            }
        }
        let index = result.unwrap_or(value);
        if index != 0 { index } else { slot_index }
    }

    /// `getOverloadIndex(cx, slot_index, t1, t2)` (Slot.dispatch, which records misses).
    fn overload_index2(&self, s: &mut Sema, g: ObjId, slot_index: i32, t1: Option<ObjId>, t2: Option<ObjId>) -> i32 {
        let nt = s.cx.no_type();
        let t1 = t1.unwrap_or(nt);
        let t2 = t2.unwrap_or(nt);
        let Some(sl) = s.cx.get_slot(g, slot_index) else { return slot_index };
        let mut index = None;
        if let Some(bo) = s.cx.s(sl).binary_overloads.clone() {
            let (id1, id2) = (s.cx.type_id(t1), s.cx.type_id(t2));
            'outer: for (i, inner) in &bo {
                if s.cx.type_id(*i) & id1 != 0 {
                    for (j, idx) in inner {
                        if s.cx.type_id(*j) & id2 != 0 {
                            index = Some(*idx);
                            break 'outer;
                        }
                    }
                }
            }
        }
        let index = match index {
            Some(i) => i,
            None => {
                let slot = s.cx.sm(sl);
                let bo = slot.binary_overloads.get_or_insert_with(Vec::new);
                match bo.iter_mut().find(|(k, _)| *k == t1) {
                    None => {
                        bo.push((t1, vec![(t2, 0)]));
                        0
                    }
                    Some((_, inner)) => match inner.iter().find(|(k, _)| *k == t2) {
                        Some(&(_, v)) => v,
                        None => {
                            inner.push((t2, 0));
                            0
                        }
                    },
                }
            }
        };
        if index != 0 { index } else { slot_index }
    }

    pub(super) fn member_expression(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::MemberExpression { base, selector } = *s.ast.kind(n) else { return None };
        let r = s.nodes.r(n);
        if let Some(b) = base {
            let bv = self.eval(s, b);
            let ty;
            match bv {
                None => {
                    let mut actual = None;
                    let nt = self.nt_ti(s);
                    let nb = self.coerce(s, b, &mut actual, Some(nt), false, true);
                    if let Kind::MemberExpression { base, .. } = s.ast.kind_mut(n) {
                        *base = Some(nb);
                    }
                    ty = nt;
                    if let Some(r) = r {
                        let p = s.cx.ti_prototype(ty);
                        s.cx.rm(r).base = p;
                    }
                }
                Some(v) => {
                    ty = self.value_type(s, v);
                    let tt = s.cx.type_type();
                    if let Some(r) = r {
                        if s.cx.ti(ty).ty == Some(tt) {
                            let v2 = self.value_of(s, Some(v));
                            s.cx.rm(r).base = v2.and_then(Value::obj);
                        } else {
                            let p = s.cx.ti_prototype(ty);
                            s.cx.rm(r).base = p;
                        }
                        if s.cx.ti_is_interface(ty) && !s.cx.r(r).is_qualified() {
                            let tv = s.cx.tv(ty);
                            let protos = crate::sema::walkers::interface_walk_objs(&s.cx, tv, true);
                            let nss: Vec<ObjId> = protos.iter().filter_map(|&p| s.cx.o(p).ty.map(|t| s.cx.tv(t))).collect();
                            let id = s.cx.intern_nss_vec(nss);
                            s.cx.rm(r).namespaces = id;
                        }
                    } else if self.mode(s, selector) == T::LeftBracket {
                        let p = s.cx.ti_prototype(ty);
                        self.fa.fd(selector).selector_base = p;
                    }
                }
            }
        } else if let Some(r) = r {
            if s.cx.use_static_semantics {
                let rb = s.cx.r(r).base;
                let mut is_dynamic = false;
                if let Some(b) = rb {
                    let ft = s.cx.function_type();
                    let bt = s.cx.obj_type(b);
                    let is_global = s.cx.o(b).builder.map(|x| s.cx.b(x).is_global()).unwrap_or(false);
                    is_dynamic = s.cx.is_dynamic(b) && !(s.cx.ti(bt).ty == Some(ft) && is_global);
                }
                let is_set = matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Set { .. }, .. }));
                let ref_type = if is_set { K_SET } else { K_GET };
                let slot = s.cx.ref_slot_kind(r, ref_type);
                if slot.is_none() && !self.in_with && !is_dynamic {
                    let sel_expr = s.ast.selector(selector).and_then(|x| x.expr);
                    let sep = sel_expr.map(|e| self.pos(s, e)).unwrap_or(0);
                    let qualified = sel_expr.map(|e| matches!(s.ast.kind(e), Kind::QualifiedIdentifier { .. })).unwrap_or(false);
                    let rname = s.cx.r(r).name;
                    let rn = s.cx.str(rname);
                    let scopes = s.cx.scopes.clone();
                    let mut found = false;
                    for &scope in &scopes {
                        let is_inst = s.cx.o(scope).builder.map(|b| s.cx.b(b).is_instance()).unwrap_or(false);
                        if is_inst && !qualified && s.cx.has_name_unqualified(scope, rname, K_GET) {
                            let tn = match s.cx.o(scope).ty {
                                Some(t) => s.cx.ti_name_string(t),
                                None => String::new(),
                            };
                            self.error(s, sep, kError_InaccessiblePropertyReference, &[&rn, &tn]);
                            found = true;
                            break;
                        }
                    }
                    let is_call = matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Call { .. }, .. }));
                    if !found && !is_call {
                        let mut qualified_pkg = None;
                        if qualified {
                            let ns0 = s.cx.ref_namespaces(r)[0];
                            if s.cx.o(ns0).is_package() {
                                qualified_pkg = Some(s.cx.str(s.cx.o(ns0).name));
                            }
                        }
                        if is_set {
                            let gs = s.cx.ref_slot_kind(r, K_GET);
                            let ft = s.cx.function_type();
                            let ok = match gs {
                                Some(g) => s.cx.s(g).ty.and_then(|t| s.cx.ti(t).ty) == Some(ft) && s.cx.slot_object_value(g).is_some(),
                                None => false,
                            };
                            if !ok {
                                match &qualified_pkg {
                                    Some(pk) => self.error(s, sep, kError_UnfoundPackageProperty, &[&rn, pk]),
                                    None => self.error(s, sep, kError_UnfoundProperty, &[&rn]),
                                }
                            }
                        } else {
                            let dn = s.cx.ref_diagnostic_type_name(r);
                            let dns = s.cx.str(dn);
                            match &qualified_pkg {
                                Some(pk) => self.error(s, sep, kError_UnfoundPackageProperty, &[&dns, pk]),
                                None => self.error(s, sep, kError_UnfoundProperty, &[&dns]),
                            }
                        }
                    }
                }
            }
            let is_pkg = s.ast.selector(selector).map(|x| x.is_package).unwrap_or(false);
            if is_pkg && s.cx.ref_slot_index(r, K_GET) < 0 {
                let sep = s.ast.selector(selector).and_then(|x| x.expr).map(|e| self.pos(s, e)).unwrap_or(0);
                let rn = s.cx.str(s.cx.r(r).name);
                self.error(s, sep, kError_IllegalPackageReference, &[&rn]);
            }
        }
        let val = self.eval(s, selector);
        let cur_base = match s.ast.kind(n) {
            Kind::MemberExpression { base, .. } => *base,
            _ => None,
        };
        if let Some(b) = cur_base
            && matches!(s.ast.kind(b), Kind::MemberExpression { .. })
        {
            let st = s.nodes.r(b).and_then(|mr| s.cx.ref_slot_kind(mr, K_GET)).and_then(|sl| s.cx.s(sl).ty).and_then(|t| s.cx.ti(t).ty);
            let (x, xl) = (s.cx.xml_type(), s.cx.xml_list_type());
            if st == Some(x) || st == Some(xl) {
                return self.nt_proto(s);
            }
        }
        val
    }

    pub(super) fn this_expression(&mut self, s: &mut Sema) -> Option<Value> {
        let depth = s.cx.scopes.len() as i32 - 1;
        Some(Value::Obj(match *self.this_contexts.last().unwrap_or(&GLOBAL_THIS) {
            INSTANCE_THIS => s.cx.scope_at(depth - 1).unwrap(),
            GLOBAL_THIS => s.cx.scope_at(0).unwrap(),
            _ => s.cx.st.object_prototype,
        }))
    }

    pub(super) fn literal_number(&mut self, s: &mut Sema, n: NodeId, v: &str) -> Option<Value> {
        let u: Vec<u16> = v.encode_utf16().collect();
        let (nc, t) = match s.cx.number_literal(&u) {
            Ok(x) => x,
            Err(_) => {
                s.cx.abort = true;
                return None;
            }
        };
        let d = self.cd(n);
        d.numeric_value = Some(nc);
        d.number_type = Some(t);
        s.nodes.d(n).numeric_value = Some(nc);
        let sym = s.cx.intern(v);
        let o = s.cx.new_obj_value(sym, Some(t));
        s.cx.om(o).number_usage = self.fa.fnd.get(&n).and_then(|d| d.number_usage);
        Some(Value::Obj(o))
    }

    pub(super) fn literal_field(&mut self, s: &mut Sema, n: NodeId, name: NodeId, value: NodeId) -> Option<Value> {
        let nt = self.nt_ti(s);
        let v = self.eval(s, name);
        let mut t = v.map(|v| self.value_type(s, v));
        let nn = self.coerce(s, name, &mut t, Some(nt), false, false);
        let v = self.eval(s, value);
        let mut t = v.map(|v| self.value_type(s, v));
        let nv = self.coerce(s, value, &mut t, Some(nt), false, false);
        if let Kind::LiteralField { name, value } = s.ast.kind_mut(n) {
            *name = nn;
            *value = nv;
        }
        self.nt_proto(s)
    }

    pub(super) fn literal_vector(&mut self, s: &mut Sema, vector_type: NodeId, elements: Option<NodeId>) -> Option<Value> {
        let tr = self.eval(s, vector_type);
        let tv = self.value_of(s, tr);
        if s.cx.use_static_semantics && tv.is_none() {
            let p = self.pos(s, vector_type);
            match tr {
                Some(Value::Ref(r)) => {
                    let dn = s.cx.ref_diagnostic_type_name(r);
                    let dns = s.cx.str(dn);
                    self.error(s, p, kError_UnknownType, &[&dns]);
                }
                _ => self.error(s, p, kError_UnknownType, &[]),
            }
        }
        if let Some(el) = elements {
            if let Some(Value::Obj(t)) = tv
                && s.cx.is_type(t)
            {
                let Some(it) = s.cx.td(t).indexed_type else {
                    s.cx.abort = true;
                    return None;
                };
                let et = s.cx.default_type_info(it);
                let have = self.cnd.get(&el).and_then(|d| d.expected_types.as_ref()).map(|v| v.len()).unwrap_or(0);
                let count = s.ast.list_items(el).len();
                for _ in have..count {
                    self.args_add_type(el, et);
                    self.cd(el).decl_styles.get_or_insert_with(Vec::new).push(PARAM_REQUIRED);
                }
                if s.cx.use_static_semantics {
                    self.check_literal_conversion(s, it, el);
                }
            }
            self.eval(s, el);
        }
        tr
    }

    fn check_literal_conversion(&mut self, s: &mut Sema, dest: ObjId, list: NodeId) {
        let to_int = dest == s.cx.int_type();
        let to_uint = dest == s.cx.uint_type();
        if !to_int && !to_uint {
            return;
        }
        for item in s.ast.list_items(list).to_vec() {
            if let Kind::LiteralNumber(v) = s.ast.kind(item).clone() {
                // ASC reads literal.numericValue, which ConstantEvaluator sets when it evaluates the
                // literal; this check runs before that, so it is null for a first visit.
                let Some(nv) = s.nodes.get(item).and_then(|d| d.numeric_value) else {
                    let _ = v;
                    s.cx.abort = true;
                    return;
                };
                let d = nv.double_value();
                let lossy = if to_int { d != nv.int_value() as f64 } else { d < 0.0 || d != (d as i64) as f64 };
                if lossy {
                    let p = self.pos(s, item);
                    let pn = s.cx.str(s.cx.td(dest).qname.as_ref().unwrap().name);
                    self.error(s, p, kError_LossyConversion, &[&pn]);
                }
            }
        }
    }

    pub(super) fn unary(&mut self, s: &mut Sema, n: NodeId, op: T, expr: NodeId) -> Option<Value> {
        let mut val = self.eval(s, expr);
        let mut ty = val.map(|v| self.value_type(s, v));
        let cnt = self.current_number_type(s, n);
        let slot_index = match op {
            T::Void => SLOT_Global_VoidOp,
            T::Typeof => SLOT_Global_TypeofOp,
            T::Plus => {
                self.coerce_t(s, expr, &mut ty, Some(cnt));
                SLOT_Global_UnaryPlusOp
            }
            T::Minus => {
                self.coerce_t(s, expr, &mut ty, Some(cnt));
                SLOT_Global_UnaryMinusOp
            }
            T::BitwiseNot => {
                self.coerce_t(s, expr, &mut ty, Some(cnt));
                SLOT_Global_BitwiseNotOp
            }
            T::Not => {
                let bt = s.cx.boolean_type();
                self.coerce_t(s, expr, &mut ty, Some(bt));
                SLOT_Global_LogicalNotOp
            }
            _ => {
                s.cx.internal_error("unrecognized unary operator");
                0
            }
        };
        if op == T::Void {
            let vt = s.cx.void_type();
            return self.proto_of_type(s, vt);
        }
        match val {
            Some(v) => {
                if let Some(cv) = self.value_of(s, Some(v)) {
                    let cvt = self.value_type(s, cv);
                    let vt = s.cx.void_type();
                    if s.cx.ti(cvt).ty != Some(vt) {
                        ty = Some(cvt);
                    }
                }
            }
            None => ty = None,
        }
        let g = s.cx.builtin_scope()?;
        let ut = s.cx.uint_type();
        let mut si = slot_index;
        if let Some(t) = ty
            && s.cx.ti(t).ty != Some(ut)
        {
            let tv = s.cx.tv(t);
            si = self.overload_index1(s, g, si, tv);
        }
        let slot = s.cx.get_slot(g, si)?;
        if op != T::Typeof {
            let e0 = s.cx.s(slot).types.as_ref().and_then(|t| t.first().copied());
            let ne = self.coerce(s, expr, &mut ty, e0, false, false);
            if let Kind::Unary { expr, .. } = s.ast.kind_mut(n) {
                *expr = ne;
            }
        }
        self.cd(n).slot = Some(slot);
        let st = s.cx.s(slot).ty?;
        val = self.ti_proto(s, st);
        val
    }

    pub(super) fn binary(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Binary { op, lhs, rhs } = *s.ast.kind(n) else { return None };
        let mut lhsval = None;
        let mut rhsval = None;
        let mut result_type: Option<TiId> = None;
        let mut lhstype: Option<TiId> = None;
        let mut rhstype: Option<TiId> = None;
        if let Some(v) = self.eval(s, lhs) {
            let cv = self.value_of(s, Some(v));
            let sl = match v {
                Value::Ref(r) => s.cx.ref_slot(r),
                _ => None,
            };
            lhstype = match sl {
                Some(x) => s.cx.s(x).ty,
                None => Some(self.value_type(s, v)),
            };
            lhsval = if self.has_value(s, cv) { cv } else { None };
        }
        if let Some(v) = self.eval(s, rhs) {
            let cv = self.value_of(s, Some(v));
            let sl = match v {
                Value::Ref(r) => s.cx.ref_slot(r),
                _ => None,
            };
            rhstype = match sl {
                Some(x) => s.cx.s(x).ty,
                None => Some(self.value_type(s, v)),
            };
            rhsval = if self.has_value(s, cv) { cv } else { None };
            if op == T::As {
                let tv = match cv {
                    Some(Value::Obj(t)) if s.cx.is_type(t) => t,
                    _ => s.cx.object_type(),
                };
                result_type = Some(s.cx.default_type_info(tv));
            }
        }
        if s.cx.use_static_semantics
            && let (Some(lt), Some(rt)) = (lhstype, rhstype)
            && matches!(
                op,
                T::Equals
                    | T::NotEquals
                    | T::LessThan
                    | T::GreaterThan
                    | T::LessThanOrEquals
                    | T::GreaterThanOrEquals
                    | T::StrictNotEquals
                    | T::StrictEquals
            )
        {
            let (nt, bt, null_t, xml, st) = (s.cx.no_type(), s.cx.boolean_type(), s.cx.null_type(), s.cx.xml_type(), s.cx.string_type());
            let (ltv, rtv) = (s.cx.tv(lt), s.cx.tv(rt));
            let ok = ltv == nt
                || rtv == nt
                || ltv == bt
                || rtv == bt
                || s.cx.ti_is_interface(lt)
                || s.cx.ti_is_interface(rt)
                || s.cx.ti_includes(lt, rt)
                || s.cx.ti_includes(rt, lt);
            if ok {
            } else if ltv == null_t || rtv == null_t {
                let report =
                    (ltv == null_t && (s.cx.is_numeric_type(rtv) || rtv == bt)) || (rtv == null_t && (s.cx.is_numeric_type(ltv) || ltv == bt));
                if report {
                    let (a, b) = (s.cx.ti_name_string(lt), s.cx.ti_name_string(rt));
                    let p = self.pos(s, n);
                    self.error(s, p, kError_IncompatableValueComparison, &[&a, &b]);
                }
            } else if ltv == xml && rtv == st {
                // ASC tests `(l == xml && r == String) || (r == String && l == xml)`
            } else if !(s.cx.is_numeric_type(ltv) && s.cx.is_numeric_type(rtv)) {
                let (a, b) = (s.cx.ti_name_string(lt), s.cx.ti_name_string(rt));
                let p = self.pos(s, n);
                self.error(s, p, kError_IncompatableValueComparison, &[&a, &b]);
            }
        }
        let ltv = lhstype.map(|t| s.cx.tv(t));
        let rtv = rhstype.map(|t| s.cx.tv(t));
        let cnt = self.current_number_type(s, n);
        let (it, ut) = (s.cx.int_type(), s.cx.uint_type());
        let is_int = |t: Option<ObjId>| t == Some(it) || t == Some(ut);
        let coerce_both = |this: &mut Self, s: &mut Sema, lt: &mut Option<TiId>, rt: &mut Option<TiId>, to: ObjId| {
            this.coerce_t(s, lhs, lt, Some(to));
            this.coerce_t(s, rhs, rt, Some(to));
        };
        let slot_index = match op {
            T::Mult => {
                if is_int(ltv) && is_int(rtv) {
                    result_type = Some(s.cx.default_type_info(it));
                }
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_MultiplyOp
            }
            T::Div => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_DivideOp
            }
            T::Modulus => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_ModulusOp
            }
            T::Plus => {
                let (xl, x, st) = (s.cx.xml_list_type(), s.cx.xml_type(), s.cx.string_type());
                let ln = ltv.map(|t| s.cx.is_numeric_type(t)).unwrap_or(false);
                let rn = rtv.map(|t| s.cx.is_numeric_type(t)).unwrap_or(false);
                result_type = Some(if (ltv == Some(xl) || ltv == Some(x)) && (rtv == Some(xl) || rtv == Some(x)) {
                    s.cx.default_type_info(xl)
                } else if ln && rn {
                    s.cx.default_type_info(cnt)
                } else if ltv == Some(st) || rtv == Some(st) {
                    s.cx.default_type_info(st)
                } else {
                    self.nt_ti(s)
                });
                SLOT_Global_BinaryPlusOp
            }
            T::Minus => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                if is_int(ltv) && is_int(rtv) {
                    result_type = Some(s.cx.default_type_info(it));
                }
                SLOT_Global_BinaryMinusOp
            }
            T::LeftShift => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_LeftShiftOp
            }
            T::RightShift => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_RightShiftOp
            }
            T::UnsignedRightShift => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_UnsignedRightShiftOp
            }
            T::LessThan => SLOT_Global_LessThanOp,
            T::GreaterThan => SLOT_Global_GreaterThanOp,
            T::LessThanOrEquals => SLOT_Global_LessThanOrEqualOp,
            T::GreaterThanOrEquals => SLOT_Global_GreaterThanOrEqualOp,
            T::Instanceof => SLOT_Global_InstanceofOp,
            T::In => SLOT_Global_InOp,
            T::Is => {
                let tt = s.cx.type_type();
                self.coerce_t(s, rhs, &mut rhstype, Some(tt));
                SLOT_Global_IsLateOp
            }
            T::As => {
                let tt = s.cx.type_type();
                self.coerce_t(s, rhs, &mut rhstype, Some(tt));
                SLOT_Global_AsLateOp
            }
            T::Equals => SLOT_Global_EqualsOp,
            T::NotEquals => SLOT_Global_NotEqualsOp,
            T::StrictEquals => SLOT_Global_StrictEqualsOp,
            T::StrictNotEquals => SLOT_Global_StrictNotEqualsOp,
            T::BitwiseAnd => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_BitwiseAndOp
            }
            T::BitwiseXor => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_BitwiseXorOp
            }
            T::BitwiseOr => {
                coerce_both(self, s, &mut lhstype, &mut rhstype, cnt);
                SLOT_Global_BitwiseOrOp
            }
            T::LogicalAnd => {
                if lhstype == rhstype {
                    result_type = lhstype;
                }
                SLOT_Global_LogicalAndOp
            }
            T::LogicalOr => {
                if lhstype == rhstype {
                    result_type = lhstype;
                }
                SLOT_Global_LogicalOrOp
            }
            T::Empty => 0,
            _ => {
                s.cx.internal_error("unrecognized binary operator");
                0
            }
        };
        if op == T::Empty {
            return None;
        }
        let g = s.cx.builtin_scope()?;
        let mut si = slot_index;
        if ltv != Some(ut) && rtv != Some(ut) {
            si = self.overload_index2(s, g, si, ltv, rtv);
        }
        let slot = s.cx.get_slot(g, si)?;
        let types = s.cx.s(slot).types.clone().unwrap_or_default();
        let nl = self.coerce(s, lhs, &mut lhstype, types.first().copied(), false, false);
        let nr = self.coerce(s, rhs, &mut rhstype, types.get(1).copied(), false, false);
        if let Kind::Binary { lhs, rhs, .. } = s.ast.kind_mut(n) {
            *lhs = nl;
            *rhs = nr;
        }
        {
            let d = self.cd(n);
            d.lhstype = lhstype;
            d.rhstype = rhstype;
            d.slot = Some(slot);
        }
        if let (Some(Value::Obj(lo)), Some(Value::Obj(ro))) = (lhsval, rhsval) {
            let nu = self.fa.fnd.get(&n).and_then(|d| d.number_usage);
            self.compute_binary_expr(s, op, lo, ro, nu)
        } else if let Some(rt) = result_type {
            self.ti_proto(s, rt)
        } else {
            let st = s.cx.s(slot).ty?;
            self.ti_proto(s, st)
        }
    }

    fn compute_binary_expr(&mut self, s: &mut Sema, op: T, lv: ObjId, rv: ObjId, nu: Option<NumberUsage>) -> Option<Value> {
        let lt = s.cx.obj_type(lv);
        let rt = s.cx.obj_type(rv);
        let ltv = s.cx.ti(lt).ty;
        let rtv = s.cx.ti(rt).ty;
        if !matches!(op, T::Minus | T::Mult | T::Div | T::Plus | T::Modulus) {
            return self.nt_proto(s);
        }
        let ln = ltv.map(|t| s.cx.is_numeric_type(t)).unwrap_or(false);
        let rn = rtv.map(|t| s.cx.is_numeric_type(t)).unwrap_or(false);
        if !(ltv.is_some() && ln && rn) {
            return if op == T::Plus { self.nt_proto(s) } else { None };
        }
        let lvs = s.cx.strs.get(s.cx.o(lv).value).to_vec();
        let rvs = s.cx.strs.get(s.cx.o(rv).value).to_vec();
        let (Ok((lval, _)), Ok((rval, _))) = (s.cx.number_literal(&lvs), s.cx.number_literal(&rvs)) else {
            s.cx.abort = true;
            return None;
        };
        // ASC dereferences numberUsage here.
        let Some(nu) = nu else {
            s.cx.abort = true;
            return None;
        };
        let mut usage = nu.usage;
        let force = usage != USE_NUMBER;
        if usage == USE_NUMBER {
            // es4_numerics is off: always double.
            usage = USE_DOUBLE;
        }
        let dt = s.cx.double_type();
        let mk = |s: &mut Sema, v: String, t: ObjId| {
            let sym = s.cx.intern(&v);
            Some(Value::Obj(s.cx.new_obj_value(sym, Some(t))))
        };
        match usage {
            USE_DOUBLE => {
                let (ld, rd) = (lval.double_value(), rval.double_value());
                let d = match op {
                    T::Minus => ld - rd,
                    T::Plus => ld + rd,
                    T::Mult => ld * rd,
                    T::Div => ld / rd,
                    _ => ld % rd,
                };
                mk(s, as3c_abc::java::double_to_string(d), dt)
            }
            USE_INT => {
                let (li, ri) = (lval.int_value(), rval.int_value());
                let (ld, rd) = (lval.double_value(), rval.double_value());
                let (i, d) = match op {
                    T::Minus => (li.wrapping_sub(ri), ld - rd),
                    T::Plus => (li.wrapping_add(ri), ld + rd),
                    T::Mult => (li.wrapping_mul(ri), ld * rd),
                    T::Div => {
                        if ri == 0 {
                            s.cx.abort = true;
                            return None;
                        }
                        (li.wrapping_div(ri), ld / rd)
                    }
                    _ => {
                        if ri == 0 {
                            return mk(s, "NaN".into(), dt);
                        }
                        (li.wrapping_rem(ri), ld % rd)
                    }
                };
                let it = s.cx.int_type();
                if force || (d as i32) == i { mk(s, i.to_string(), it) } else { mk(s, as3c_abc::java::double_to_string(d), dt) }
            }
            USE_UINT => {
                let (ld, rd) = (lval.uint_value(), rval.uint_value());
                let d = match op {
                    T::Minus => ld.wrapping_sub(rd),
                    T::Plus => ld.wrapping_add(rd),
                    T::Mult => ld.wrapping_mul(rd),
                    T::Div => {
                        if rd == 0 {
                            let sv = if ld == 0 {
                                "NaN"
                            } else if ld < 0 {
                                "-Infinity"
                            } else {
                                "Infinity"
                            };
                            return mk(s, sv.into(), dt);
                        }
                        ld / rd
                    }
                    _ => {
                        if rd == 0 {
                            return mk(s, "NaN".into(), dt);
                        }
                        ld % rd
                    }
                };
                let ut = s.cx.uint_type();
                if force || (0..=0xFFFF_FFFF).contains(&d) {
                    mk(s, (d & 0xFFFF_FFFF).to_string(), ut)
                } else {
                    let dval = if op == T::Mult && !(0..=0xFFFF_FFFF).contains(&d) { lval.double_value() * rval.double_value() } else { d as f64 };
                    mk(s, as3c_abc::java::double_to_string(dval), dt)
                }
            }
            _ => None,
        }
    }

    pub(super) fn conditional(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Conditional { cond, then, els } = *s.ast.kind(n) else { return None };
        let v = self.eval(s, cond);
        let mut t = Some(match v {
            Some(v) => self.value_type(s, v),
            None => self.nt_ti(s),
        });
        let bt = s.cx.boolean_type();
        let nc = self.coerce_t_explicit(s, cond, &mut t, bt);
        if let Kind::Conditional { cond, .. } = s.ast.kind_mut(n) {
            *cond = nc;
        }
        let tv = self.eval(s, then);
        self.cd(n).thenvalue = tv;
        let ev = self.eval(s, els);
        self.cd(n).elsevalue = ev;
        None
    }

    pub(super) fn argument_list(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let mut result = None;
        let items_size = s.ast.list_items(n).len();
        let expected = self.cnd.get(&n).and_then(|d| d.expected_types.clone());
        let styles = self.cnd.get(&n).and_then(|d| d.decl_styles.clone());
        let types_size = expected.as_ref().map(|v| v.len()).unwrap_or(0);
        let vt = s.cx.void_type();
        if let Some(ds) = styles.filter(|d| !d.is_empty()) {
            let expected = expected.unwrap_or_default();
            let mut param_count = 0usize;
            let (mut val_index, mut type_index) = (0usize, 0usize);
            let first_ok = expected.first().map(|&e| e != TiId(u32::MAX) && s.cx.ti(e).ty != Some(vt)).unwrap_or(false);
            if first_ok {
                while val_index < items_size && type_index < types_size {
                    let item = s.ast.list_items(n)[val_index];
                    let ty = expected[type_index];
                    let v = self.eval(s, item);
                    let mut actual = v.map(|v| self.value_type(s, v));
                    if ds.get(param_count).copied() != Some(PARAM_REST) {
                        let ni = self.coerce(s, item, &mut actual, Some(ty), false, false);
                        s.ast.list_items_mut(n).unwrap()[val_index] = ni;
                        result = self.ti_proto(s, ty);
                        param_count += 1;
                    } else {
                        let nt = s.cx.no_type();
                        let ni = self.coerce_t(s, item, &mut actual, Some(nt));
                        s.ast.list_items_mut(n).unwrap()[val_index] = ni;
                        result = match actual {
                            Some(a) => self.ti_proto(s, a),
                            None => None,
                        };
                        type_index = type_index.wrapping_sub(1);
                    }
                    val_index += 1;
                    type_index = type_index.wrapping_add(1);
                }
            }
            if s.cx.use_static_semantics {
                let too_many = val_index < items_size;
                let too_few = type_index < types_size && ds.get(param_count).copied() == Some(PARAM_REQUIRED);
                if too_many || too_few {
                    let mut expected_num = if ds[0] == PARAM_VOID { 0 } else { types_size };
                    if too_few {
                        while expected_num > 0 {
                            if ds[expected_num - 1] == PARAM_REQUIRED {
                                break;
                            }
                            expected_num -= 1;
                        }
                    } else if expected_num == 1 && ds[0] == PARAM_VOID {
                        expected_num = 0;
                    }
                    let p = self.pos(s, n);
                    self.error(s, p, if too_few { kError_WrongNumberOfArguments } else { kError_TooManyArguments }, &[&expected_num.to_string()]);
                }
            }
            while val_index < items_size {
                let item = s.ast.list_items(n)[val_index];
                self.eval(s, item);
                val_index += 1;
            }
        } else {
            let expected = expected.unwrap_or_default();
            for i in 0..items_size {
                let item = s.ast.list_items(n)[i];
                let v = self.eval(s, item);
                let mut actual = v.map(|v| self.value_type(s, v));
                let e = expected.get(i).copied().filter(|&e| e != TiId(u32::MAX));
                let ni = self.coerce(s, item, &mut actual, e, false, false);
                s.ast.list_items_mut(n).unwrap()[i] = ni;
                result = match (e, actual) {
                    (Some(e), _) => self.ti_proto(s, e),
                    (None, Some(a)) => self.ti_proto(s, a),
                    _ => None,
                };
            }
        }
        result
    }
}

/// `BitSet.and_count(a, b)`.
fn and_count(a: &Option<BitSet>, b: &Option<BitSet>) -> i32 {
    let (Some(a), Some(b)) = (a, b) else { return 0 };
    let minlen = a.0.len().min(b.0.len());
    (0..minlen).map(|i| (a.0[i] & b.0[i]).count_ones() as i32).sum()
}
