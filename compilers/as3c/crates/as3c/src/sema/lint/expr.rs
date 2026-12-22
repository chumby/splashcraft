//! LintEvaluator: expressions.

use super::*;
use as3c_syntax::token::T;

const USE_DECIMAL: i32 = 1;
const USE_INT: i32 = 3;
const USE_UINT: i32 = 4;

impl LintEvaluator<'_> {
    pub(super) fn selector(&mut self, s: &mut Sema, n: NodeId, sel: Selector) -> LV {
        match sel.kind {
            SelKind::Get => self.get_expression(s, n, &sel),
            SelKind::Set { args, .. } => self.set_expression(s, n, sel.expr, args),
            SelKind::Call { args, is_new, .. } => self.call_expression(s, n, sel.expr, args, is_new),
            SelKind::ApplyType { type_args } => {
                if let Some(t) = type_args {
                    self.eval(s, t);
                }
                None
            }
            SelKind::Delete { .. } => self.delete_expression(s, n, sel.expr),
            SelKind::Increment { .. } => {
                if let Some(e) = sel.expr {
                    self.eval(s, e);
                }
                match self.cd(n).and_then(|d| d.slot) {
                    Some(sl) => match self.slot_tv(s, sl) {
                        Ok(t) => t,
                        Err(()) => self.abort(s),
                    },
                    None => {
                        let u = self.fa.fnd.get(&n).and_then(|d| d.number_usage).map(|u| u.usage);
                        Some(match u {
                            Some(USE_INT) => s.cx.int_type(),
                            Some(USE_UINT) => s.cx.uint_type(),
                            Some(USE_DECIMAL) => s.cx.decimal_type().unwrap_or_else(|| s.cx.double_type()),
                            _ => s.cx.double_type(),
                        })
                    }
                }
            }
            SelKind::Invoke { name, args } => {
                if let Some(a) = args {
                    self.eval(s, a);
                }
                match name {
                    "[[HasMoreNames]]" => Some(s.cx.boolean_type()),
                    "[[NextValue]]" => Some(s.cx.no_type()),
                    "[[NextName]]" | "[[ToXMLString]]" => Some(s.cx.string_type()),
                    _ => None,
                }
            }
        }
    }

    // ---------------------------------------------------------------- calls

    /// `evaluateGenericCallExpression`.
    fn generic_call(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, args: Option<NodeId>, is_new: bool) -> LV {
        let r = s.nodes.r(n);
        if self.first_pass {
            if let Some(a) = args {
                let bt = self.base_type_context.pop().flatten();
                self.base_ref_context.push(None);
                self.eval(s, a);
                self.base_type_context.push(bt);
                self.base_ref_context.pop();
            }
            if let Some(e) = expr {
                self.eval(s, e);
            }
            return Some(s.cx.no_type());
        }
        let mut slot = r.and_then(|r| s.cx.ref_slot_kind(r, if is_new { K_NEW } else { K_EMPTY }));
        if let Some(r) = r
            && slot.is_none()
        {
            let mut search = self.base_type_context.last().copied().flatten();
            if let Some(st) = search
                && self.type_string(s, st) == "Class"
            {
                let br = self.base_ref_context.last().copied().flatten();
                slot = br.and_then(|b| s.cx.ref_slot_kind(b, K_GET));
                let t = slot.and_then(|x| s.cx.slot_object_value(x)).filter(|&o| s.cx.is_type(o));
                search = t.or(search);
            }
            let rx = s.cx.regexp_type();
            let xml = s.cx.xml_type();
            let xl = s.cx.xml_list_type();
            let err_inc = match self.ty(kErrorType) {
                Some(e) => self.includes(s, e, search),
                None => false,
            };
            let name = self.name_of(s, r);
            if search == self.ty(kDateType) || search == Some(rx) || search == Some(xml) || search == Some(xl) || err_inc {
                let Some(st) = search else { return self.abort(s) };
                let p = self.pos(s, n);
                let sn = self.simple_name(s, st);
                self.warn2(s, p, kWarning_BadES3TypeMethod, &name, &sn);
            } else if let Some(list) = self.unsupported_methods.get(name.as_str()).cloned() {
                for (t, code) in list {
                    if let Some(t) = t
                        && self.includes(s, t, search)
                    {
                        let p = self.gpos(s, n);
                        let m = self.const_msg(code);
                        self.warn2(s, p, kWarning_DepricatedFunctionError, &name, m);
                    }
                }
            }
        }
        if let Some(r) = r
            && is_new
            && let Some(call_slot) = s.cx.ref_slot_kind(r, K_EMPTY)
        {
            let tt = s.cx.type_type();
            match self.slot_tv(s, call_slot) {
                Err(()) => return self.abort(s),
                Ok(t) if t != Some(tt) => {
                    let get_slot = s.cx.ref_slot_kind(r, K_GET);
                    let base = s.cx.r(r).base;
                    if base.is_none() && get_slot.is_some() && self.slot_has_return_value(slot) {
                        let p = self.gpos(s, n);
                        let name = self.name_of(s, r);
                        self.warn2(s, p, kWarning_ConstructorReturnsValue, &name, &name);
                    }
                }
                Ok(_) => {}
            }
        }
        if let (Some(sl), Some(r)) = (slot, r) {
            self.check_deprecated_slot(s, n, r, sl);
        }
        if let Some(a) = args {
            let bt = self.base_type_context.pop().flatten();
            self.base_ref_context.push(None);
            self.eval(s, a);
            self.base_ref_context.pop();
            self.base_type_context.push(bt);
        }
        if let Some(e) = expr {
            self.eval(s, e);
        }
        let Some(r) = r else { return Some(s.cx.no_type()) };
        let name = self.name_of(s, r);
        let p = self.gpos(s, n);
        let arg_items = args.map(|a| s.ast.list_items(a).to_vec());
        if is_new {
            if name == "Boolean" && !arg_items.as_ref().map(|i| !i.is_empty()).unwrap_or(false) {
                self.warn(s, p, kWarning_BooleanConstructorWithNoArgs);
            } else if name == "Number" && arg_items.as_ref().map(|i| i.len() == 1).unwrap_or(false) {
                let arg = arg_items.unwrap()[0];
                let at = self.eval(s, arg);
                let st = s.cx.string_type();
                if at == Some(st)
                    && let Kind::LiteralString { value, .. } = s.ast.kind(arg)
                    && java_trim(value.units()).is_empty()
                {
                    self.warn(s, p, kWarning_NumberFromStringChanges);
                }
            } else if name == "XML" {
                self.warn(s, p, kWarning_XML_ClassHasChanged);
            }
        } else if name == "Array" {
            self.warn(s, p, kWarning_BadArrayCast);
        } else if name == "Date" {
            self.warn(s, p, kWarning_BadDateCast);
        } else if name == "XML" {
            self.warn(s, p, kWarning_XML_ClassHasChanged);
        }
        match slot.and_then(|x| s.cx.s(x).ty) {
            Some(t) => s.cx.ti(t).ty,
            None => Some(s.cx.no_type()),
        }
    }

    fn call_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, args: Option<NodeId>, is_new: bool) -> LV {
        let base_type = self.base_type_context.last().copied().flatten();
        let r = s.nodes.r(n);
        if self.first_pass {
            if let Some(r) = r
                && self.name_of(s, r) == "addEventListener"
                && let Some(a) = args
                && s.ast.list_items(a).len() > 1
            {
                let mut arg2 = s.ast.list_items(a)[1];
                for _ in 0..2 {
                    if let Kind::Coerce { expr, .. } = *s.ast.kind(arg2) {
                        arg2 = expr;
                    }
                }
                if let Kind::MemberExpression { selector, .. } = *s.ast.kind(arg2)
                    && let Some(mr) = s.nodes.r(arg2)
                    && matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Get, .. }))
                    && let Some(sl) = s.cx.ref_slot_kind(mr, K_GET)
                {
                    self.data(sl).is_registered_for_event = true;
                }
            }
            return self.generic_call(s, n, expr, args, is_new);
        }
        let Some(r) = r.filter(|_| !is_new) else {
            return self.generic_call(s, n, expr, args, is_new);
        };
        let items = args.map(|a| s.ast.list_items(a).to_vec()).unwrap_or_default();
        let num_args = items.len();
        let name = self.name_of(s, r);
        let nt = s.cx.null_type();
        if name == "__resolve" {
            let p = self.gpos(s, n);
            self.warn(s, p, kWarning_ChangesInResolve);
        } else if base_type == Some(nt) && name == "Number" && num_args == 1 {
            let arg = items[0];
            let at = self.eval(s, arg);
            let st = s.cx.string_type();
            if at == Some(st)
                && let Kind::LiteralString { value, .. } = s.ast.kind(arg)
                && java_trim(value.units()).is_empty()
            {
                let p = self.gpos(s, n);
                self.warn(s, p, kWarning_NumberFromStringChanges);
            }
            return Some(s.cx.double_type());
        } else if (base_type == Some(nt) && name == "String" && num_args == 1) || (base_type != Some(nt) && name == "toString" && num_args == 0) {
            let arg_type = if num_args == 1 {
                let v = self.eval(s, items[0]);
                self.as_tv(s, v)
            } else {
                self.base_type_context.last().copied().flatten()
            };
            let at = s.cx.array_type();
            if arg_type == Some(at) {
                let p = self.gpos(s, n);
                self.warn(s, p, kWarning_ArrayToStringChanges);
            }
            // `checkDeprecatedSlot` with a null slot does nothing.
            if let Some(sl) = s.cx.ref_slot_kind(r, K_EMPTY) {
                self.check_deprecated_slot(s, n, r, sl);
            }
            return Some(s.cx.string_type());
        }
        self.generic_call(s, n, expr, args, is_new)
    }

    fn delete_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> LV {
        match expr {
            Some(e) => {
                self.eval(s, e);
            }
            None => return self.abort(s),
        }
        let slot = s.nodes.r(n).and_then(|r| s.cx.ref_slot_kind(r, K_GET));
        if slot.is_some() && !self.in_with {
            let r = s.nodes.r(n).unwrap();
            let p = self.pos(s, expr.unwrap());
            let name = self.name_of(s, r);
            self.warn1(s, p, kWarning_DeleteOfFixedProperty, &name);
        }
        let void = s.nodes.get(n).map(|d| d.void_result).unwrap_or(false);
        Some(if void { s.cx.void_type() } else { s.cx.boolean_type() })
    }

    // ---------------------------------------------------------------- get / set

    /// `getSlot(proto, cx, node, kind)`: the first namespace the name is found in.
    fn proto_slot(&mut self, s: &mut Sema, proto: ObjId, r: RefId, kind: i32) -> Option<SlotIdx> {
        let name = s.cx.r(r).name;
        let mut nss = s.cx.ref_namespaces(r).to_vec();
        let found = s.cx.has_names(proto, kind, name, &mut nss, true)?;
        let first = *found.first()?;
        let idx = s.cx.get_slot_index(proto, kind, name, Some(first));
        s.cx.get_slot(proto, idx)
    }

    /// The slot of `ref` with its base temporarily replaced by the value of the base reference
    /// (for `Class` bases, see LintEvaluator's comment).
    fn slot_via_class_base(&mut self, s: &mut Sema, r: RefId) -> Option<Option<SlotIdx>> {
        let br = self.base_ref_context.last().copied().flatten()?;
        let real = match s.cx.ref_value(br) {
            Some(Value::Obj(o)) => Some(o),
            Some(Value::Ref(_)) => {
                s.cx.abort = true;
                return None;
            }
            None => None,
        };
        let old = s.cx.r(r).base;
        s.cx.rm(r).base = real;
        let slot = s.cx.ref_slot_kind(r, K_GET);
        s.cx.rm(r).base = old;
        Some(slot)
    }

    fn is_unbound_ref(&self, s: &Sema, r: RefId, kind: i32) -> bool {
        let base_index = s.cx.r(r).scope_index();
        let slot_index = s.cx.ref_slot_index(r, kind);
        let is_globalref = base_index == 0;
        let is_dotref = base_index == -2;
        let is_unbound_lexref = base_index == -1;
        (is_dotref && slot_index < 0) || is_unbound_lexref || (is_globalref && slot_index < 0)
    }

    fn get_expression(&mut self, s: &mut Sema, n: NodeId, sel: &Selector) -> LV {
        let r = s.nodes.r(n);
        if self.first_pass {
            if r.is_none()
                && let Some(e) = sel.expr
            {
                self.eval(s, e);
            }
            return None;
        }
        if sel.mode == T::LeftBracket {
            if let Some(e) = sel.expr {
                self.eval(s, e);
            }
            return Some(s.cx.no_type());
        }
        let Some(r) = r else {
            return match sel.expr {
                Some(e) => self.eval(s, e),
                None => self.abort(s),
            };
        };
        let mut slot = s.cx.ref_slot_kind(r, K_GET);
        let basetype = self.base_type_context.last().copied().flatten();
        let base_is_class = match basetype {
            Some(b) => self.type_string(s, b) == "Class",
            None => false,
        };
        if slot.is_none() && base_is_class {
            match self.slot_via_class_base(s, r) {
                Some(sl) => slot = sl,
                None if s.cx.abort => return None,
                None => {}
            }
        }
        if slot.is_none()
            && let Some(bt) = basetype
            && let Some(proto) = s.cx.td(bt).prototype
        {
            slot = self.proto_slot(s, proto, r, K_GET);
        }
        if let Some(sl) = slot {
            self.check_deprecated_slot(s, n, r, sl);
        }
        let ty = slot.and_then(|sl| s.cx.s(sl).ty).and_then(|t| s.cx.ti(t).ty);
        let name = self.name_of(s, r);
        let mut result = ty;
        if result.is_none() {
            result = Some(s.cx.void_type());
        } else if name == "undefined" {
            result = self.undefined_literal;
        }
        let ignore = TO_IGNORE.contains(&name.as_str());
        if slot.is_none() && !ignore && self.is_unbound_ref(s, r, K_GET) {
            let mut unsupported = false;
            if base_is_class && name == "prototype" {
                return match sel.expr {
                    Some(e) => self.eval(s, e),
                    None => self.abort(s),
                };
            }
            let rx = s.cx.regexp_type();
            let err_inc = match self.ty(kErrorType) {
                Some(e) => self.includes(s, e, basetype),
                None => false,
            };
            if basetype == self.ty(kDateType) || basetype == Some(rx) || err_inc {
                let Some(bt) = basetype else { return self.abort(s) };
                let p = self.pos(s, n);
                let sn = self.simple_name(s, bt);
                self.warn2(s, p, kWarning_BadES3TypeProp, &name, &sn);
            } else {
                if let Some(list) = self.unsupported_props.get(name.as_str()).cloned()
                    && !list.is_empty()
                {
                    let search = self.base_type_context.last().copied().flatten();
                    let search = self.static_search_type(s, search);
                    for (t, code) in list {
                        if let Some(t) = t
                            && self.includes(s, t, search)
                        {
                            unsupported = true;
                            let p = self.gpos(s, n);
                            let m = self.const_msg(code);
                            self.warn2(s, p, kWarning_DepricatedPropertyError, &name, m);
                        }
                    }
                }
                // `node.base`: the selector's base expression (FlowAnalyzer's selector base).
                let has_base = self.fa.fnd.get(&n).and_then(|d| d.selector_base).is_some();
                if !unsupported && name.starts_with("_level") && !has_base {
                    let p = self.gpos(s, n);
                    self.warn(s, p, kWarning_LevelNotSupported);
                }
                let base = s.cx.r(r).base;
                return Some(if base.map(|b| s.cx.is_dynamic(b)).unwrap_or(false) { s.cx.no_type() } else { s.cx.void_type() });
            }
        }
        let ft = s.cx.function_type();
        if ty == Some(ft) {
            let sl = s.cx.ref_slot_kind(r, K_EMPTY);
            let xml = s.cx.xml_type();
            let xl = s.cx.xml_list_type();
            if sl.is_some() && basetype != Some(xml) && basetype != Some(xl) {
                let p = self.gpos(s, n);
                let bn = match self.fa.fnd.get(&n).and_then(|d| d.selector_base) {
                    Some(b) => s.cx.str(s.cx.o(b).name),
                    None => String::new(),
                };
                self.warn2(s, p, kWarning_ScopingChangeInThis, &name, &bn);
            }
        }
        result
    }

    fn set_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>, args: Option<NodeId>) -> LV {
        let Some(args) = args else { return self.abort(s) };
        if self.first_pass {
            return self.eval(s, args);
        }
        let mut slot = None;
        if let Some(r) = s.nodes.r(n) {
            slot = s.cx.ref_slot_kind(r, K_GET);
            let base_type = self.base_type_context.last().copied().flatten();
            let base_is_class = match base_type {
                Some(b) => self.type_string(s, b) == "Class",
                None => false,
            };
            if base_is_class {
                match self.slot_via_class_base(s, r) {
                    Some(sl) => slot = sl,
                    None if s.cx.abort => return None,
                    None => {}
                }
            }
            if slot.is_none()
                && let Some(bt) = base_type
                && let Some(proto) = s.cx.td(bt).prototype
            {
                slot = self.proto_slot(s, proto, r, K_SET);
            }
            let unbound = self.is_unbound_ref(s, r, K_SET);
            if let Some(sl) = slot
                && !expr.map(|e| matches!(s.ast.kind(e), Kind::QualifiedIdentifier { .. })).unwrap_or(false)
            {
                match expr {
                    Some(e) => self.check_deprecated_slot(s, e, r, sl),
                    None => return self.abort(s),
                }
            }
            let name = self.name_of(s, r);
            let items = s.ast.list_items(args).to_vec();
            let ut = s.cx.uint_type();
            let slot_is_uint = match slot {
                Some(sl) => match self.slot_tv(s, sl) {
                    Ok(t) => t == Some(ut),
                    Err(()) => return self.abort(s),
                },
                None => false,
            };
            if base_is_class && name == "prototype" {
            } else if slot.is_some() && slot_is_uint && items.len() == 1 && matches!(s.ast.kind(items[0]), Kind::LiteralNumber(_)) {
                let v = self.cd(items[0]).and_then(|d| d.numeric_value).or_else(|| s.nodes.get(items[0]).and_then(|d| d.numeric_value));
                if v.map(|v| v.double_value() < 0.0).unwrap_or(false) {
                    let p = self.gpos(s, n);
                    self.warn(s, p, kWarning_NegativeUintLiteral);
                }
            } else if slot.is_none() && unbound {
                let pos = match expr {
                    Some(e) => self.gpos(s, e),
                    None => self.gpos(s, n),
                };
                let mut unsupported = false;
                let rx = s.cx.regexp_type();
                let err_inc = match self.ty(kErrorType) {
                    Some(e) => self.includes(s, e, base_type),
                    None => false,
                };
                if base_type == self.ty(kDateType) || base_type == Some(rx) || err_inc {
                    let Some(bt) = base_type else { return self.abort(s) };
                    let p = self.pos(s, n);
                    let sn = self.simple_name(s, bt);
                    self.warn2(s, p, kWarning_BadES3TypeProp, &name, &sn);
                    unsupported = true;
                } else if let Some(list) = self.unsupported_props.get(name.as_str()).cloned()
                    && !list.is_empty()
                {
                    let search = self.base_type_context.last().copied().flatten();
                    let search = self.static_search_type(s, search);
                    for (t, code) in list {
                        if let Some(t) = t
                            && self.includes(s, t, search)
                        {
                            unsupported = true;
                            let m = self.const_msg(code);
                            self.warn2(s, pos, kWarning_DepricatedPropertyError, &name, m);
                        }
                    }
                }
                if !unsupported
                    && base_type.is_some()
                    && let Some(list) = self.unsupported_events.get(name.as_str()).cloned()
                    && !list.is_empty()
                {
                    let search = self.base_type_context.last().copied().flatten();
                    let search = self.static_search_type(s, search);
                    for (t, code) in list {
                        if let Some(t) = t
                            && self.includes(s, t, search)
                        {
                            let m = self.const_msg(code);
                            self.warn1(s, pos, kWarning_DepricatedEventHandlerError, m);
                        }
                    }
                }
                let base = s.cx.r(r).base;
                let vt = s.cx.void_type();
                let nt = s.cx.null_type();
                if let Some(bt) = base_type
                    && bt != vt
                    && bt != nt
                {
                    let sealed_base = base.map(|b| s.cx.is_final(b) && !s.cx.is_dynamic(b)).unwrap_or(false);
                    let dt = s.cx.double_type();
                    let num = s.cx.number_type();
                    let dec = s.cx.decimal_type();
                    let st = s.cx.string_type();
                    let bo = s.cx.boolean_type();
                    let math = self.ty(kMathType);
                    if sealed_base
                        || self.includes(s, dt, Some(bt))
                        || num == bt
                        || (s.cx.es4_numerics && dec == Some(bt))
                        || st == bt
                        || bo == bt
                        || math == Some(bt)
                    {
                        let p = self.gpos(s, n);
                        let sn = self.simple_name(s, bt);
                        self.warn1(s, p, kWarning_ClassIsSealed, &sn);
                    }
                }
            } else if base_type == self.ty(kTextFieldType) && name == "text" {
                let Some(&arg1) = items.first() else { return self.abort(s) };
                if let Kind::Binary { lhs, .. } = *s.ast.kind(arg1)
                    && let Kind::MemberExpression { base: mbase, .. } = *s.ast.kind(lhs)
                    && let Some(mb) = mbase
                    && matches!(s.ast.kind(mb), Kind::MemberExpression { .. })
                    && let Some(mbr) = s.nodes.r(mb)
                    && let Some(br) = self.base_ref_context.last().copied().flatten()
                    && s.cx.r(br).slot == s.cx.r(mbr).slot
                {
                    let p = self.gpos(s, n);
                    self.warn(s, p, kWarning_SlowTextFieldAddition);
                }
            }
        } else if let Some(e) = expr {
            self.eval(s, e);
        } else {
            return self.abort(s);
        }
        let result = self.eval(s, args);
        let nt = s.cx.null_type();
        let bo = s.cx.boolean_type();
        if let Some(sl) = slot {
            let t = match self.slot_tv(s, sl) {
                Ok(t) => t,
                Err(()) => return self.abort(s),
            };
            if result == Some(nt) {
                if let Some(t) = t
                    && (s.cx.is_numeric_type(t) || t == bo)
                {
                    let p = self.gpos(s, args);
                    let tn = self.type_string(s, t);
                    self.warn1(s, p, kWarning_BadNullAssignment, &tn);
                }
            } else if t == Some(bo)
                && let Some(rt) = self.as_tv(s, result)
            {
                let nt = s.cx.no_type();
                let ot = s.cx.object_type();
                if rt != bo && rt != nt && rt != ot {
                    let p = self.gpos(s, args);
                    let rn = self.type_string(s, rt);
                    self.warn1(s, p, kWarning_BadBoolAssignment, &rn);
                }
            }
        }
        result
    }

    // ---------------------------------------------------------------- other expressions

    pub(super) fn this_expression(&mut self, s: &mut Sema) -> LV {
        let this_value = match self.this_contexts.last().copied() {
            Some(GLOBAL_THIS) => s.cx.scope_at(0),
            Some(INSTANCE_THIS) => {
                let depth = s.cx.scopes.len() as i32 - 1;
                s.cx.scope_at(depth - 1)
            }
            None => return self.abort(s),
            _ => None,
        };
        let t = this_value.map(|v| s.cx.obj_type(v))?;
        s.cx.ti(t).ty
    }

    pub(super) fn member_expression(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::MemberExpression { base, selector } = *s.ast.kind(n) else { return None };
        if let Some(b) = base {
            let result = self.eval(s, b);
            let base_type = self.as_tv(s, result);
            let vt = s.cx.void_type();
            if base_type.is_none() || base_type == Some(vt) {
                return Some(vt);
            }
            self.base_type_context.push(base_type);
            let simple = if matches!(s.ast.kind(b), Kind::MemberExpression { .. }) { s.nodes.r(b) } else { None };
            self.base_ref_context.push(simple);
        } else {
            let nt = s.cx.null_type();
            self.base_type_context.push(Some(nt));
            self.base_ref_context.push(None);
        }
        let result = self.eval(s, selector);
        let base_type = self.base_type_context.pop().flatten();
        self.base_ref_context.pop();
        let xml = s.cx.xml_type();
        let xl = s.cx.xml_list_type();
        if base_type == Some(xml) || base_type == Some(xl) { Some(s.cx.no_type()) } else { result }
    }

    /// `memb.ref.name` for an "unlikely function value" warning.
    fn memb_name(&mut self, s: &mut Sema, memb: NodeId) -> Option<String> {
        match s.nodes.r(memb) {
            Some(r) => Some(self.name_of(s, r)),
            None => {
                s.cx.abort = true;
                None
            }
        }
    }

    pub(super) fn unary(&mut self, s: &mut Sema, n: NodeId, op: T, expr: NodeId) -> LV {
        let result = self.eval(s, expr);
        let ft = s.cx.function_type();
        if result == Some(ft) && matches!(s.ast.kind(expr), Kind::MemberExpression { .. }) {
            let name = self.memb_name(s, expr)?;
            let p = self.pos(s, expr);
            let ot = s.cx.object_type();
            let on = self.type_string(s, ot);
            self.warn2(s, p, kWarning_UnlikelyFunctionValue, &on, &name);
        }
        if op == T::Typeof {
            return Some(s.cx.no_type());
        }
        match self.cd(n).and_then(|d| d.slot) {
            Some(sl) => match self.slot_tv(s, sl) {
                Ok(t) => t,
                Err(()) => self.abort(s),
            },
            None => Some(s.cx.void_type()),
        }
    }

    fn binary_result(&mut self, s: &mut Sema, n: NodeId) -> LV {
        match self.cd(n).and_then(|d| d.slot) {
            Some(sl) => match self.slot_tv(s, sl) {
                Ok(t) => t,
                Err(()) => self.abort(s),
            },
            None => Some(s.cx.void_type()),
        }
    }

    /// The `NaN` check of a comparison operand.
    fn is_nan_get(&self, s: &Sema, operand: NodeId) -> Result<bool, ()> {
        if let Kind::MemberExpression { selector, .. } = *s.ast.kind(operand)
            && matches!(s.ast.kind(selector), Kind::Selector(Selector { kind: SelKind::Get, .. }))
        {
            return match s.nodes.r(selector) {
                Some(r) => Ok(s.cx.str(s.cx.r(r).name) == "NaN"),
                None => Err(()),
            };
        }
        Ok(false)
    }

    pub(super) fn binary(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let Kind::Binary { op, lhs, rhs } = *s.ast.kind(n) else { return None };
        if self.first_pass {
            self.eval(s, lhs);
            self.eval(s, rhs);
            return self.binary_result(s, n);
        }
        let lhs_type = self.eval(s, lhs);
        let rhs_type;
        match op {
            T::LessThan
            | T::GreaterThan
            | T::LessThanOrEquals
            | T::GreaterThanOrEquals
            | T::StrictEquals
            | T::StrictNotEquals
            | T::Equals
            | T::NotEquals => {
                rhs_type = self.eval(s, rhs);
                let vt = s.cx.void_type();
                let nt = s.cx.no_type();
                let null_t = s.cx.null_type();
                let ul = self.undefined_literal;
                if lhs_type != rhs_type && lhs_type != Some(vt) && rhs_type != Some(vt) {
                    if (lhs_type == ul && rhs_type != Some(nt)) || (lhs_type != Some(nt) && rhs_type == ul) {
                        let other = if lhs_type == ul { rhs_type } else { lhs_type };
                        // `(TypeValue)` cast of the other operand's type.
                        let Some(o) = other else { return self.abort(s) };
                        if !s.cx.is_type(o) {
                            return self.abort(s);
                        }
                        let tn = self.simple_name(s, o);
                        let p = self.gpos(s, n);
                        self.warn2(s, p, kWarning_BadUndefinedComparision, &tn, &tn);
                    } else if lhs_type == Some(null_t) || rhs_type == Some(null_t) {
                        let other = if lhs_type == Some(null_t) { rhs_type } else { lhs_type };
                        let Some(o) = other else { return self.abort(s) };
                        if !s.cx.is_type(o) {
                            return self.abort(s);
                        }
                        let id = s.cx.type_id(o);
                        if matches!(id, TYPE_BOOLEAN | TYPE_INT | TYPE_UINT | TYPE_DOUBLE | TYPE_DECIMAL) {
                            let tn = self.simple_name(s, o);
                            let p = self.gpos(s, n);
                            self.warn1(s, p, kWarning_BadNullComparision, &tn);
                        }
                    }
                }
                let dt = s.cx.double_type();
                let dec = s.cx.decimal_type();
                let es4 = s.cx.es4_numerics;
                if lhs_type == Some(dt) || (es4 && lhs_type == dec) {
                    match self.is_nan_get(s, lhs) {
                        Ok(true) => {
                            let p = self.gpos(s, n);
                            self.warn(s, p, kWarning_BadNaNComparision);
                        }
                        Ok(false) => {}
                        Err(()) => return self.abort(s),
                    }
                }
                if rhs_type == Some(dt) || (es4 && lhs_type == dec) {
                    match self.is_nan_get(s, rhs) {
                        Ok(true) => {
                            let p = self.gpos(s, n);
                            self.warn(s, p, kWarning_BadNaNComparision);
                        }
                        Ok(false) => {}
                        Err(()) => return self.abort(s),
                    }
                }
            }
            T::Instanceof => {
                let p = self.gpos(s, rhs) - 11;
                self.warn(s, p, kWarning_InstanceOfChanges);
                self.eval(s, rhs);
            }
            T::Mult
            | T::Div
            | T::Modulus
            | T::Minus
            | T::LeftShift
            | T::RightShift
            | T::UnsignedRightShift
            | T::BitwiseAnd
            | T::BitwiseXor
            | T::BitwiseOr
            | T::LogicalAnd
            | T::LogicalOr => {
                rhs_type = self.eval(s, rhs);
                let ft = s.cx.function_type();
                let ot = s.cx.object_type();
                if lhs_type == Some(ft) && matches!(s.ast.kind(lhs), Kind::MemberExpression { .. }) {
                    let name = self.memb_name(s, lhs)?;
                    let p = self.pos(s, lhs);
                    let on = self.type_string(s, ot);
                    self.warn2(s, p, kWarning_UnlikelyFunctionValue, &on, &name);
                }
                if rhs_type == Some(ft) && matches!(s.ast.kind(rhs), Kind::MemberExpression { .. }) {
                    let name = self.memb_name(s, rhs)?;
                    let p = self.pos(s, rhs);
                    let on = self.type_string(s, ot);
                    self.warn2(s, p, kWarning_UnlikelyFunctionValue, &on, &name);
                }
            }
            _ => {
                self.eval(s, rhs);
            }
        }
        self.binary_result(s, n)
    }

    pub(super) fn conditional(&mut self, s: &mut Sema, cond: NodeId, then: NodeId, els: NodeId) -> LV {
        self.eval(s, cond);
        let r1 = self.eval(s, then);
        let r2 = self.eval(s, els);
        if r1 == r2 {
            return r1;
        }
        let (Some(t1), Some(t2)) = (self.as_tv(s, r1), self.as_tv(s, r2)) else { return None };
        if self.includes(s, t1, Some(t2)) {
            Some(t1)
        } else if self.includes(s, t2, Some(t1)) {
            Some(t2)
        } else {
            Some(s.cx.no_type())
        }
    }

    pub(super) fn argument_list(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let items = s.ast.list_items(n).to_vec();
        let styles = self.cd(n).and_then(|d| d.decl_styles.clone()).unwrap_or_default();
        let expected = self.cd(n).and_then(|d| d.expected_types.clone()).unwrap_or_default();
        let vt = s.cx.void_type();
        let mut result = None;
        let num_declared = styles.len();
        if num_declared != 0 && expected.first().map(|&t| s.cx.ti(t).ty) != Some(Some(vt)) {
            if expected.is_empty() {
                // `expected_types.at(0)` on an empty list.
                return self.abort(s);
            }
            let mut param_count = 0usize;
            for item in items {
                result = self.eval(s, item);
                if param_count < num_declared && styles[param_count] != PARAM_REST && self.is_tv(s, result) {
                    let Some(&et) = expected.get(param_count) else { return self.abort(s) };
                    let expected_type = s.cx.ti(et).ty;
                    let ft = s.cx.function_type();
                    let ot = s.cx.object_type();
                    let nt = s.cx.no_type();
                    let ut = s.cx.uint_type();
                    let bo = s.cx.boolean_type();
                    let neg_literal = matches!(s.ast.kind(item), Kind::LiteralNumber(_))
                        && self.cd(item).and_then(|d| d.numeric_value).map(|v| v.double_value() < 0.0).unwrap_or(false);
                    let numeric_or_bool = match expected_type {
                        Some(t) => s.cx.is_numeric_type(t) || t == bo,
                        None => false,
                    };
                    if result != expected_type && result == Some(ft) && expected_type != Some(ot) && expected_type != Some(nt) {
                        if matches!(s.ast.kind(item), Kind::MemberExpression { .. }) {
                            let name = self.memb_name(s, item)?;
                            let p = self.pos(s, item);
                            let Some(et) = expected_type else { return self.abort(s) };
                            let en = self.type_string(s, et);
                            self.warn2(s, p, kWarning_UnlikelyFunctionValue, &en, &name);
                        }
                    } else if expected_type == Some(ut) && neg_literal {
                        let p = self.pos(s, item);
                        self.warn(s, p, kWarning_NegativeUintLiteral);
                    } else if numeric_or_bool && matches!(s.ast.kind(item), Kind::LiteralNull) {
                        let p = self.gpos(s, item);
                        let en = self.type_string(s, expected_type.unwrap());
                        self.warn1(s, p, kWarning_BadNullAssignment, &en);
                    } else if expected_type == Some(bo)
                        && let Some(rt) = self.as_tv(s, result)
                        && rt != bo
                        && rt != nt
                        && rt != ot
                    {
                        let p = self.gpos(s, item);
                        let rn = self.type_string(s, rt);
                        self.warn1(s, p, kWarning_BadBoolAssignment, &rn);
                    }
                    if styles[param_count] != PARAM_REST {
                        param_count += 1;
                    }
                }
            }
        } else {
            for item in items {
                result = self.eval(s, item);
            }
        }
        result
    }

    pub(super) fn coerce(&mut self, s: &mut Sema, n: NodeId, expr: NodeId, expected: SynthType) -> LV {
        let result = self.eval(s, expr);
        let et = match self.cd(n).and_then(|d| d.coerce_expected) {
            Some(e) => e,
            None => {
                let t = self.synth_type(s, expected);
                s.cx.default_type_info(t)
            }
        };
        let etv = s.cx.ti(et).ty;
        let nt = s.cx.no_type();
        if etv == Some(nt) || result == self.undefined_literal {
            return result;
        }
        let ft = s.cx.function_type();
        if result == Some(ft) && etv != Some(ft) && matches!(s.ast.kind(expr), Kind::MemberExpression { .. }) {
            let name = self.memb_name(s, expr)?;
            let p = self.pos(s, expr);
            let en = s.cx.ti_name_string(et);
            self.warn2(s, p, kWarning_UnlikelyFunctionValue, &en, &name);
        }
        result
    }

    pub(super) fn super_expression(&mut self, s: &mut Sema, expr: Option<NodeId>) -> LV {
        let mut super_type = Some(s.cx.no_type());
        let this_value = match expr {
            Some(e) => {
                let r = self.eval(s, e);
                self.as_tv(s, r)
            }
            None => {
                let depth = s.cx.scopes.len() as i32 - 1;
                s.cx.scope_at(depth - 1).filter(|&o| s.cx.is_type(o))
            }
        };
        if let Some(tv) = this_value
            && let Some(bc) = s.cx.td(tv).baseclass
        {
            super_type = Some(bc);
        }
        super_type
    }
}
