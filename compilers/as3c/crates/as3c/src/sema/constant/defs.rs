//! ConstantEvaluator: definitions (variables, functions, parameters, classes), the
//! `PreprocessDefinitionTypeInfo` pass, and interface checks.

use super::*;
use crate::sema::builder::BuilderKind;
use crate::sema::walkers::interface_walk_objs;
use as3c_syntax::token::T;

impl ConstantEvaluator<'_> {
    // ---------------------------------------------------------------- PreprocessDefinitionTypeInfo

    fn attrs_static(&self, s: &Sema, attrs: Option<NodeId>) -> Option<bool> {
        attrs.map(|a| s.nodes.get(a).and_then(|d| d.attrs.as_ref()).map(|x| x.has_static).unwrap_or(false))
    }

    pub(super) fn preprocess_list(&mut self, s: &mut Sema, items: &[NodeId], static_context: bool) {
        for &orig in items {
            if s.cx.abort {
                return;
            }
            let it = match s.ast.kind(orig) {
                Kind::Labeled { statement, .. } => *statement,
                _ => orig,
            };
            let is_def = s.ast.is_definition_node(it);
            let attrs = if is_def { self.fa.def_attrs_pub(s, it) } else { None };
            let st = self.attrs_static(s, attrs);
            if is_def && ((st.is_some() && st == Some(static_context)) || (!static_context && (st.is_none() || st == Some(false)))) {
                match s.ast.kind(it).clone() {
                    Kind::ClassDefinition { binary: false, .. } => self.preprocess_class(s, it),
                    Kind::FunctionDefinition { binary: false, fexpr, .. } => {
                        let saved = s.cx.cur;
                        if let Some(c) = s.nodes.get(it).and_then(|d| d.cx) {
                            s.cx.cur = c;
                        }
                        if s.nodes.r(fexpr).is_some() {
                            self.preprocess_function(s, fexpr);
                        }
                        s.cx.cur = saved;
                    }
                    Kind::VariableDefinition { list, .. } => {
                        for b in s.ast.list_items(list).to_vec() {
                            if matches!(s.ast.kind(b), Kind::VariableBinding { .. }) {
                                self.preprocess_binding(s, b);
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }
            match s.ast.kind(it).clone() {
                Kind::MemberExpression { selector, .. } => match s.ast.kind(selector).clone() {
                    Kind::Selector(Selector { kind: SelKind::Set { args, .. }, .. }) => {
                        let first = args.and_then(|a| s.ast.list_items(a).first().copied());
                        if let Some(f) = first {
                            self.preprocess_fn_arg(s, f);
                        }
                    }
                    Kind::Selector(Selector { kind: SelKind::Call { args: Some(a), .. }, .. }) => {
                        for x in s.ast.list_items(a).to_vec() {
                            self.preprocess_fn_arg(s, x);
                        }
                    }
                    _ => {}
                },
                Kind::ExpressionStatement { expr, .. } => {
                    if let Kind::List { items } = s.ast.kind(expr).clone() {
                        self.preprocess_list(s, &items, static_context);
                    }
                }
                Kind::BinaryProgram { statements } => {
                    let clsdefs = s.nodes.program(it).clsdefs.clone();
                    let _ = clsdefs;
                    let items = s.ast.list_items(statements).to_vec();
                    self.preprocess_list(s, &items, false);
                }
                Kind::StatementList { items, .. } => self.preprocess_list(s, &items, static_context),
                _ if !static_context => match s.ast.kind(it).clone() {
                    Kind::If { then, els, .. } => {
                        for b in [then, els].into_iter().flatten() {
                            if let Kind::StatementList { items, .. } = s.ast.kind(b).clone() {
                                self.preprocess_list(s, &items, false);
                            }
                        }
                    }
                    Kind::For { stmt: Some(b), .. } | Kind::While { stmt: Some(b), .. } | Kind::Do { stmt: Some(b), .. } => {
                        if let Kind::StatementList { items, .. } = s.ast.kind(b).clone() {
                            self.preprocess_list(s, &items, false);
                        }
                    }
                    Kind::CatchClause { statements: Some(st), .. } => {
                        let act = self.fa.fnd.get(&it).and_then(|d| d.activation);
                        if let Some(a) = act {
                            s.cx.push_scope(a);
                        }
                        let items = s.ast.list_items(st).to_vec();
                        self.preprocess_list(s, &items, false);
                        if act.is_some() {
                            s.cx.pop_scope();
                        }
                    }
                    Kind::FinallyClause { statements, .. } | Kind::Switch { statements: Some(statements), .. } => {
                        let items = s.ast.list_items(statements).to_vec();
                        self.preprocess_list(s, &items, false);
                    }
                    Kind::Try { tryblock, catchlist, finallyblock } => {
                        let items = s.ast.list_items(tryblock).to_vec();
                        self.preprocess_list(s, &items, false);
                        if let Some(c) = catchlist {
                            let items = s.ast.list_items(c).to_vec();
                            self.preprocess_list(s, &items, false);
                        }
                        if let Some(f) = finallyblock
                            && let Kind::FinallyClause { statements, .. } = *s.ast.kind(f)
                        {
                            let items = s.ast.list_items(statements).to_vec();
                            self.preprocess_list(s, &items, false);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn preprocess_fn_arg(&mut self, s: &mut Sema, f: NodeId) {
        match s.ast.kind(f).clone() {
            Kind::FunctionDefinition { binary: false, fexpr, .. } => {
                if s.nodes.r(fexpr).is_some() {
                    self.preprocess_function(s, fexpr);
                }
            }
            Kind::FunctionCommon(_) => self.preprocess_function(s, f),
            _ => {}
        }
    }

    /// `PreprocessDefinitionTypeInfo(cx, FunctionCommonNode)`.
    fn preprocess_function(&mut self, s: &mut Sema, fcn: NodeId) {
        let Some(fd) = self.fa.funs.get(&fcn).cloned() else { return };
        let Some(fun) = fd.fun else { return };
        let Some(act) = s.cx.o(fun).activation else { return };
        let Kind::FunctionCommon(fc) = s.ast.kind(fcn).clone() else { return };
        s.cx.push_scope(act);
        self.preprocess_signature(s, fc.signature);
        if let Some(b) = fc.body {
            let items = s.ast.list_items(b).to_vec();
            self.preprocess_list(s, &items, false);
        }
        s.cx.pop_scope();
        let Some(r) = s.nodes.r(fcn) else { return };
        if let Some(slot) = s.cx.ref_slot_kind(r, fd.kind) {
            let st = self.cnd.get(&fc.signature).and_then(|d| d.sig_type);
            let t = st.unwrap_or_else(|| self.nt_ti(s));
            s.cx.sm(slot).set_type(Some(t));
            let param = match s.ast.kind(fc.signature) {
                Kind::FunctionSignature { parameter, .. } => *parameter,
                _ => None,
            };
            match param {
                Some(p) => {
                    let d = self.cnd.get(&p).cloned().unwrap_or_default();
                    s.cx.sm(slot).types = Some(d.param_types);
                    s.cx.sm(slot).set_decl_styles(Some(d.param_decl_styles));
                }
                None => {
                    let vt = s.cx.void_type();
                    let vti = s.cx.default_type_info(vt);
                    s.cx.sm(slot).add_type(vti);
                    s.cx.sm(slot).add_decl_style(PARAM_VOID);
                }
            }
        }
    }

    fn preprocess_class(&mut self, s: &mut Sema, n: NodeId) {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let Kind::ClassDefinition { statements, .. } = *s.ast.kind(n) else { return };
        let c = s.nodes.class(n).clone();
        let (Some(cframe), Some(iframe)) = (c.cframe, c.iframe) else {
            s.cx.cur = saved;
            return;
        };
        s.cx.push_static_class_scopes(cframe);
        // ASC dereferences node.statements.items.
        match statements {
            Some(st) => {
                let items = s.ast.list_items(st).to_vec();
                self.preprocess_list(s, &items, true);
            }
            None => s.cx.abort = true,
        }
        s.cx.push_scope(iframe);
        self.preprocess_list(s, &c.instanceinits, false);
        let class_slot = s.nodes.r(n).and_then(|r| s.cx.ref_slot_kind(r, K_NEW));
        if let Some(cs) = class_slot {
            for &init in &c.instanceinits {
                if let Kind::FunctionDefinition { fexpr, .. } = *s.ast.kind(init)
                    && let Some(fr) = s.nodes.r(fexpr)
                    && s.cx.str(s.cx.r(fr).name) == "$construct"
                {
                    let k = self.fa.funs.get(&fexpr).map(|f| f.kind).unwrap_or(K_EMPTY);
                    if let Some(cts) = s.cx.ref_slot_kind(fr, k) {
                        let types = s.cx.s(cts).types.clone();
                        let styles = s.cx.s(cts).decl_styles().cloned();
                        s.cx.sm(cs).types = types;
                        s.cx.sm(cs).set_decl_styles(styles);
                    }
                }
            }
        }
        s.cx.pop_scope();
        s.cx.pop_static_class_scopes(cframe);
        s.cx.cur = saved;
    }

    fn preprocess_binding(&mut self, s: &mut Sema, n: NodeId) {
        if let Some(tr) = s.nodes.get(n).and_then(|d| d.typeref) {
            let ts = s.cx.ref_slot(tr);
            let mut ty = None;
            if let Some(ts) = ts
                && let Some(Value::Obj(tv)) = s.cx.s(ts).value()
                && s.cx.is_type(tv)
            {
                ty = Some(if s.cx.r(tr).has_nullable_anno { s.cx.type_info(tv, s.cx.r(tr).is_nullable) } else { s.cx.default_type_info(tv) });
            }
            if let Some(t) = ty
                && let Some(r) = s.nodes.r(n)
                && let Some(slot) = s.cx.ref_slot(r)
            {
                s.cx.sm(slot).set_type(Some(t));
                let types = s.cx.sm(slot).types.get_or_insert_with(Vec::new);
                types.clear();
                types.push(t);
            }
        }
        if let Kind::VariableBinding { initializer: Some(i), .. } = *s.ast.kind(n)
            && matches!(s.ast.kind(i), Kind::FunctionCommon(_))
        {
            self.preprocess_function(s, i);
        }
    }

    /// The signature's result type (`PreprocessDefinitionTypeInfo(FunctionSignatureNode)` and
    /// `evaluate(FunctionSignatureNode)` compute the same).
    fn signature_type(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::FunctionSignature { result, void_anno, .. } = *s.ast.kind(n) else { return None };
        let mut out = self.nt_proto(s);
        match s.nodes.get(n).and_then(|d| d.typeref) {
            Some(tr) => {
                let mut t = None;
                if let Some(ts) = s.cx.ref_slot(tr) {
                    let tv = match s.cx.s(ts).value() {
                        Some(Value::Obj(x)) if s.cx.is_type(x) => Some(x),
                        _ => None,
                    };
                    t = tv
                        .map(|tv| if s.cx.r(tr).has_nullable_anno { s.cx.type_info(tv, s.cx.r(tr).is_nullable) } else { s.cx.default_type_info(tv) });
                    self.cd(n).sig_type = t;
                }
                match self.cnd.get(&n).and_then(|d| d.sig_type).or(t) {
                    Some(t) => out = self.ti_proto(s, t),
                    None => {
                        let p = result.map(|r| self.pos(s, r)).unwrap_or(0);
                        let dn = s.cx.ref_diagnostic_type_name(tr);
                        let dns = s.cx.str(dn);
                        self.error(s, p, kError_UnknownType, &[&dns]);
                    }
                }
            }
            None if void_anno => {
                let vt = s.cx.void_type();
                let vti = s.cx.default_type_info(vt);
                self.cd(n).sig_type = Some(vti);
                out = self.proto_of_type(s, vt);
            }
            None => {
                let nt = self.nt_ti(s);
                self.cd(n).sig_type = Some(nt);
            }
        }
        out
    }

    fn preprocess_signature(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::FunctionSignature { parameter, .. } = *s.ast.kind(n) else { return None };
        if let Some(p) = parameter {
            self.preprocess_parameter_list(s, p);
        }
        self.signature_type(s, n)
    }

    fn param_type(&mut self, s: &mut Sema, n: NodeId) -> Option<TiId> {
        let Kind::Parameter { ty, .. } = *s.ast.kind(n) else { return None };
        let slot = s.nodes.r(n).and_then(|r| s.cx.ref_slot(r));
        match s.nodes.get(n).and_then(|d| d.typeref) {
            Some(tr) => {
                let mut t = None;
                if let Some(ts) = s.cx.ref_slot(tr) {
                    let tv = match s.cx.s(ts).value() {
                        Some(Value::Obj(x)) if s.cx.is_type(x) => Some(x),
                        _ => None,
                    };
                    t = tv
                        .map(|tv| if s.cx.r(tr).has_nullable_anno { s.cx.type_info(tv, s.cx.r(tr).is_nullable) } else { s.cx.default_type_info(tv) });
                }
                match t {
                    Some(t) => {
                        if let Some(sl) = slot {
                            s.cx.sm(sl).set_type(Some(t));
                        }
                        Some(t)
                    }
                    None => {
                        let p = ty.map(|x| self.pos(s, x)).unwrap_or(0);
                        let dn = s.cx.ref_diagnostic_type_name(tr);
                        let dns = s.cx.str(dn);
                        self.error(s, p, kError_UnknownType, &[&dns]);
                        let nt = self.nt_ti(s);
                        match slot {
                            Some(sl) => s.cx.sm(sl).set_type(Some(nt)),
                            None => s.cx.abort = true,
                        }
                        Some(nt)
                    }
                }
            }
            None => Some(self.nt_ti(s)),
        }
    }

    fn preprocess_parameter_list(&mut self, s: &mut Sema, n: NodeId) {
        if !self.cnd.get(&n).map(|d| d.param_types.is_empty()).unwrap_or(true) {
            return;
        }
        let mut last = PARAM_REQUIRED;
        for item in s.ast.list_items(n).to_vec() {
            let Kind::Parameter { is_rest, init, .. } = *s.ast.kind(item) else { continue };
            let style = if !is_rest {
                let t = self.param_type(s, item);
                // `val.getValue(cx)` is the type's prototype; its type is the TypeInfo itself.
                let ty = t.map(|t| {
                    let proto = s.cx.ti_prototype(t);
                    match proto {
                        Some(p) => s.cx.obj_type(p),
                        None => t,
                    }
                });
                let nt = self.nt_ti(s);
                self.cd(n).param_types.push(ty.unwrap_or(nt));
                if init.is_none() { PARAM_REQUIRED } else { PARAM_OPTIONAL }
            } else {
                self.param_type(s, item);
                if let Some(slot) = s.nodes.r(item).and_then(|r| s.cx.ref_slot(r))
                    && s.nodes.get(item).and_then(|d| d.typeref).is_some()
                {
                    let at = s.cx.array_type();
                    if let Some(t) = s.cx.s(slot).ty
                        && s.cx.ti(t).ty != Some(at)
                    {
                        let p = self.pos(s, item);
                        self.error(s, p, kError_InvalidRestDecl, &[]);
                    }
                }
                let at = s.cx.array_type();
                let ati = s.cx.default_type_info(at);
                self.cd(n).param_types.push(ati);
                PARAM_REST
            };
            self.cd(n).param_decl_styles.push(style);
            if style == PARAM_REQUIRED && last != style {
                let p = self.pos(s, item);
                self.error(s, p, kError_BadRequiredParameter, &[]);
            }
            last = style;
        }
    }

    // ---------------------------------------------------------------- evaluate

    pub(super) fn function_signature(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::FunctionSignature { parameter, .. } = *s.ast.kind(n) else { return None };
        if let Some(p) = parameter {
            self.eval(s, p);
        }
        self.signature_type(s, n)
    }

    pub(super) fn parameter(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Parameter { init, is_rest, .. } = *s.ast.kind(n) else { return None };
        let ty = self.param_type(s, n)?;
        if !is_rest && let Some(i) = init {
            let v = self.eval(s, i);
            let v = self.value_of(s, v);
            let slot = s.nodes.r(n).and_then(|r| s.cx.ref_slot(r));
            match v {
                Some(Value::Obj(ov)) if s.cx.o(ov).has_value() => {
                    let checked = self.check_default_value(s, ty, ov);
                    if checked.is_none() {
                        let p = self.pos(s, i);
                        let ot = s.cx.o(ov).ty.unwrap();
                        let (a, b) = (s.cx.ti_name_string(ot), s.cx.ti_name_string(ty));
                        self.error(s, p, kError_IncompatibleDefaultValue, &[&a, &b]);
                    }
                    if let Some(sl) = slot {
                        s.cx.sm(sl).set_value(checked.map(Value::Obj));
                    }
                }
                _ => {
                    let p = self.pos(s, i);
                    self.error(s, p, kError_NonConstantParamInitializer, &[]);
                }
            }
        }
        self.ti_proto(s, ty)
    }

    /// `checkDefaultValue(cx, type, from)`.
    fn check_default_value(&mut self, s: &mut Sema, ty: TiId, from: ObjId) -> Option<ObjId> {
        let fid = s.cx.o(from).ty.map(|t| s.cx.ti_type_id(t)).unwrap_or(0);
        match s.cx.ti_type_id(ty) {
            TYPE_OBJECT | TYPE_NONE => Some(from),
            TYPE_ARRAY | TYPE_XML => matches!(fid, TYPE_VOID | TYPE_NULL).then_some(from),
            TYPE_STRING => matches!(fid, TYPE_VOID | TYPE_NULL | TYPE_STRING).then_some(from),
            TYPE_FUNCTION => matches!(fid, TYPE_VOID | TYPE_NULL | TYPE_FUNCTION).then_some(from),
            TYPE_TYPE => matches!(fid, TYPE_VOID | TYPE_NULL | TYPE_TYPE).then_some(from),
            TYPE_BOOLEAN => matches!(fid, TYPE_VOID | TYPE_BOOLEAN).then_some(from),
            TYPE_DOUBLE => matches!(fid, TYPE_VOID | TYPE_DOUBLE | TYPE_INT | TYPE_UINT | TYPE_DECIMAL).then_some(from),
            TYPE_DECIMAL => matches!(fid, TYPE_VOID | TYPE_DOUBLE | TYPE_DECIMAL | TYPE_INT).then_some(from),
            TYPE_UINT => match fid {
                TYPE_VOID | TYPE_UINT => Some(from),
                TYPE_INT | TYPE_DECIMAL | TYPE_DOUBLE => {
                    let v = s.cx.strs.get(s.cx.o(from).value).to_vec();
                    let d = s.cx.number_literal(&v).map(|(n, _)| n.double_value()).unwrap_or(f64::NAN);
                    let u = to_uint32(d);
                    if d == u as f64 {
                        Some(from)
                    } else {
                        let sym = s.cx.intern(&u.to_string());
                        let ut = s.cx.uint_type();
                        Some(s.cx.new_obj_value(sym, Some(ut)))
                    }
                }
                // ASC falls through into the int case.
                _ => self.check_int_default(s, fid, from),
            },
            TYPE_INT => self.check_int_default(s, fid, from),
            _ => None,
        }
    }

    fn check_int_default(&mut self, s: &mut Sema, fid: i32, from: ObjId) -> Option<ObjId> {
        match fid {
            TYPE_VOID | TYPE_INT => Some(from),
            TYPE_UINT | TYPE_DECIMAL | TYPE_DOUBLE => {
                let v = s.cx.strs.get(s.cx.o(from).value).to_vec();
                let d = s.cx.number_literal(&v).map(|(n, _)| n.double_value()).unwrap_or(f64::NAN);
                let i = to_int32(d);
                if d == i as f64 {
                    Some(from)
                } else {
                    let sym = s.cx.intern(&i.to_string());
                    let it = s.cx.int_type();
                    Some(s.cx.new_obj_value(sym, Some(it)))
                }
            }
            _ => None,
        }
    }

    pub(super) fn variable_binding(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::VariableBinding { kind, variable, initializer, .. } = *s.ast.kind(n) else { return None };
        let Kind::TypedIdentifier { ty: type_node, .. } = *s.ast.kind(variable) else { return None };
        let Some(r) = s.nodes.r(n) else {
            s.cx.abort = true;
            return None;
        };
        let slot = s.cx.ref_slot(r);
        let mut ty;
        match s.nodes.get(n).and_then(|d| d.typeref) {
            Some(tr) => {
                let ts = s.cx.ref_slot(tr);
                let tp = type_node.map(|t| self.pos(s, t)).unwrap_or(0);
                let tv = ts.and_then(|x| s.cx.s(x).value());
                match tv {
                    None => {
                        let dn = s.cx.ref_diagnostic_type_name(tr);
                        let dns = s.cx.str(dn);
                        self.error(s, tp, kError_UnknownType, &[&dns]);
                        ty = self.nt_ti(s);
                        match slot {
                            Some(sl) => s.cx.sm(sl).set_type(Some(ty)),
                            None => s.cx.abort = true,
                        }
                    }
                    Some(Value::Obj(t)) if s.cx.is_type(t) => {
                        ty = if s.cx.r(tr).has_nullable_anno { s.cx.type_info(t, s.cx.r(tr).is_nullable) } else { s.cx.default_type_info(t) };
                    }
                    Some(_) => {
                        let dn = s.cx.ref_diagnostic_type_name(tr);
                        let dns = s.cx.str(dn);
                        self.error(s, tp, kError_UnknownType, &[&dns]);
                        ty = self.nt_ti(s);
                        match slot {
                            Some(sl) => s.cx.sm(sl).set_type(Some(ty)),
                            None => s.cx.abort = true,
                        }
                    }
                }
            }
            None => ty = self.nt_ti(s),
        }
        if s.cx.abort {
            return None;
        }
        if let (Some(init), Some(sl)) = (initializer, slot) {
            let decl_class =
                s.cx.s(sl).declared_by.and_then(|d| s.cx.o(d).builder).map(|b| s.cx.b(b).is_instance() || s.cx.b(b).is_class()).unwrap_or(false);
            if kind == T::Const || decl_class {
                let v = self.eval(s, init);
                let v = self.value_of(s, v);
                if let Some(Value::Obj(ov)) = v
                    && s.cx.o(ov).has_value()
                {
                    let checked = self.check_default_value(s, ty, ov);
                    if checked.is_none() {
                        let p = self.pos(s, init);
                        let ot = s.cx.o(ov).ty.unwrap();
                        let (a, b) = (s.cx.ti_name_string(ot), s.cx.ti_name_string(ty));
                        self.error(s, p, kError_IncompatibleDefaultValue, &[&a, &b]);
                    }
                    s.cx.sm(sl).set_value(checked.map(Value::Obj));
                }
            }
        }
        let _ = &mut ty;
        self.ti_proto(s, ty)
    }

    pub(super) fn function_definition(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let r = self.function_definition_inner(s, n);
        s.cx.cur = saved;
        r
    }

    fn function_definition_inner(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::FunctionDefinition { attrs, name, fexpr, .. } = *s.ast.kind(n) else { return None };
        let Kind::FunctionName { kind: nk, .. } = *s.ast.kind(name) else { return None };
        if let Some(a) = attrs
            && !self.doing_class
        {
            self.eval(s, a);
        }
        let Some(r) = s.nodes.r(n) else {
            s.cx.abort = true;
            return None;
        };
        let state = if s.cx.str(s.cx.r(r).name) == "$construct" { SUPER_STATEMENT } else { SUPER_ERROR };
        self.super_context.push(state);
        self.eval(s, fexpr);
        self.super_context.pop();
        let old_check = s.cx.check_version;
        s.cx.check_version = false;
        let Kind::FunctionCommon(fc) = s.ast.kind(fexpr).clone() else { return None };
        let Kind::FunctionSignature { parameter, result, void_anno, .. } = *s.ast.kind(fc.signature) else { return None };
        let nt = s.cx.no_type();
        if nk == T::Get || nk == T::Set {
            s.cx.ref_type_kind(r, K_GET);
            s.cx.ref_type_kind(r, K_SET);
            let s1 = s.cx.ref_slot_kind(r, K_GET);
            let s2 = s.cx.ref_slot_kind(r, K_SET);
            if let (Some(s1), Some(s2)) = (s1, s2) {
                let t1 = s.cx.s(s1).ty;
                let t2 = s.cx.s(s2).types.as_ref().and_then(|t| t.first().copied()).or_else(|| Some(self.nt_ti(s)));
                let same = compare_type_infos(s, t1, t2);
                let t1v = t1.map(|t| s.cx.tv(t));
                let t2v = t2.map(|t| s.cx.tv(t));
                if !same && t1v != Some(nt) && t2v != Some(nt) {
                    let p = if nk == T::Get {
                        result.map(|x| self.pos(s, x)).unwrap_or_else(|| self.pos(s, fc.signature))
                    } else {
                        match parameter.and_then(|p| s.ast.list_items(p).first().copied()) {
                            Some(first) => match *s.ast.kind(first) {
                                Kind::Parameter { ty: Some(t), .. } => self.pos(s, t),
                                _ => {
                                    // ASC dereferences the parameter's type node.
                                    s.cx.abort = true;
                                    return None;
                                }
                            },
                            None => self.pos(s, fc.signature),
                        }
                    };
                    s.cx.ref_slot_kind(r, K_SET);
                    self.error(s, p, kError_AccessorTypesMustMatch, &[]);
                }
            }
        }
        if nk == T::Set {
            let vt = s.cx.void_type();
            if let Some(s2) = s.cx.ref_slot_kind(r, K_SET) {
                let rt2 = s.cx.s(s2).ty;
                if let Some(res) = result
                    && rt2.map(|t| s.cx.tv(t)) != Some(vt)
                {
                    let p = self.pos(s, res);
                    self.error(s, p, kError_BadSetterReturnType, &[]);
                }
            }
            match parameter {
                Some(pl) if s.ast.list_items(pl).len() == 1 => {
                    let first = s.ast.list_items(pl)[0];
                    if let Kind::Parameter { init: Some(_), .. } = s.ast.kind(first) {
                        let p = self.pos(s, pl);
                        self.error(s, p, kError_SetterCannotHaveOptional, &[]);
                    }
                }
                _ => {
                    let p = parameter.map(|x| self.pos(s, x)).unwrap_or_else(|| self.pos(s, fc.signature));
                    self.error(s, p, kError_SetterMustHaveOneParameter, &[]);
                }
            }
        } else if nk == T::Get {
            if void_anno {
                let p = self.pos(s, fc.signature);
                self.error(s, p, kError_BadGetterReturnType, &[]);
            }
            if let Some(pl) = parameter
                && !s.ast.list_items(pl).is_empty()
            {
                let p = self.pos(s, pl);
                self.error(s, p, kError_GetterCannotHaveParameters, &[]);
            }
        }
        s.cx.check_version = old_check;
        if self.fa.fundefs.get(&n).map(|d| d.needs_init).unwrap_or(false)
            && let Some(init) = self.fa.fundefs.get(&n).and_then(|d| d.init)
        {
            self.eval(s, init);
        }
        self.nt_proto(s)
    }

    pub(super) fn function_common(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let r = self.function_common_inner(s, n);
        s.cx.cur = saved;
        r
    }

    fn function_common_inner(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::FunctionCommon(fc) = s.ast.kind(n).clone() else { return None };
        let fd = self.fa.funs.get(&n).cloned().unwrap_or_default();
        let fun = fd.fun?;
        let act = s.cx.o(fun).activation?;
        if self.doing_method {
            if let Some(r) = s.nodes.r(n) {
                if let Some(slot) = s.cx.ref_slot_kind(r, fd.kind)
                    && let Some(over) = s.cx.s(slot).overridden_slot
                    && !match_signatures(s, slot, over)
                {
                    let p = self.pos(s, n);
                    self.error(s, p, kError_IncompatibleOverride, &[]);
                }
                s.cx.push_scope(act);
                self.eval(s, fc.signature);
                s.cx.pop_scope();
            }
            return Some(Value::Obj(fun));
        }
        let saved_with = s.cx.with_depth;
        if fd.with_depth != -1 {
            s.cx.with_depth = fd.with_depth;
        }
        let saved_scopes = fd.scope_chain.clone().map(|sc| std::mem::replace(&mut s.cx.scopes, sc));
        s.cx.push_scope(act);
        let Some(r) = s.nodes.r(n) else {
            s.cx.abort = true;
            return None;
        };
        let is_ctor = s.cx.str(s.cx.r(r).name) == "$construct";
        if is_ctor || fd.native {
            let vt = s.cx.void_type();
            self.return_type = s.cx.default_type_info(vt);
        } else {
            let st = self.cnd.get(&fc.signature).and_then(|d| d.sig_type);
            self.return_type = st.unwrap_or_else(|| self.nt_ti(s));
        }
        if is_ctor && s.cx.use_static_semantics {
            let depth = s.cx.scopes.len() as i32;
            let iframe = s.cx.scope_at(depth - 2).unwrap();
            if let Some(ib) = s.cx.o(iframe).builder
                && let BuilderKind::Instance { calls_super_ctor: false, basebui: Some(bb), .. } = s.cx.b(ib).kind.clone()
            {
                let baseobj = s.cx.b(bb).object_value;
                let pns = s.cx.public_namespace();
                let c = s.cx.intern("$construct");
                let rr = s.cx.new_ref(baseobj, c, Some(pns), K_GET);
                let slot = s.cx.ref_slot_kind(rr, K_EMPTY);
                s.cx.ref_type_kind(rr, K_EMPTY);
                if let Some(sl) = slot
                    && s.cx.s(sl).decl_styles().map(|d| !d.is_empty() && d[0] == PARAM_REQUIRED).unwrap_or(false)
                {
                    let cn = match s.cx.b(bb).classname.clone() {
                        Some(q) => s.cx.qname_string(&q),
                        None => "null".into(),
                    };
                    let p = self.pos(s, n);
                    self.error(s, p, kError_NoDefaultBaseclassCtor, &[&cn]);
                }
            }
        }
        let old_anon = self.in_anonymous_function;
        self.in_anonymous_function = !fc.is_function_definition;
        if self.in_anonymous_function {
            self.this_contexts.push(GLOBAL_THIS);
        }
        if let Kind::FunctionSignature { inits: Some(i), .. } = *s.ast.kind(fc.signature) {
            let depth = s.cx.scopes.len() as i32;
            let iframe = s.cx.scope_at(depth - 2).unwrap();
            s.cx.om(iframe).init_only_view = true;
            self.eval(s, i);
            s.cx.om(iframe).init_only_view = false;
        }
        if let Some(body) = fc.body {
            let depth = s.cx.scopes.len() as i32 - 3;
            if depth > 0 {
                let scope = s.cx.scope_at(depth).unwrap();
                let is_iface =
                    s.cx.o(scope).builder.map(|b| matches!(s.cx.b(b).kind, BuilderKind::Class { is_interface: true, .. })).unwrap_or(false);
                if !is_iface {
                    self.eval(s, body);
                }
            } else {
                self.eval(s, body);
            }
        }
        if self.in_anonymous_function {
            self.this_contexts.pop();
        }
        self.in_anonymous_function = old_anon;
        self.doing_method = false;
        self.return_type = self.nt_ti(s);
        for f in fd.fexprs.clone() {
            self.eval(s, f);
        }
        s.cx.pop_scope();
        if let Some(sc) = saved_scopes {
            s.cx.scopes = sc;
        }
        s.cx.with_depth = saved_with;
        Some(Value::Obj(fun))
    }

    pub(super) fn class_definition(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let r = self.class_definition_inner(s, n);
        s.cx.cur = saved;
        r
    }

    fn class_definition_inner(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::ClassDefinition { attrs, name, baseclass, interfaces, .. } = *s.ast.kind(n) else { return None };
        let c = s.nodes.class(n).clone();
        let cframe = c.cframe?;
        let iframe = c.iframe?;
        if self.doing_method {
            return Some(Value::Obj(cframe));
        }
        if self.fa.class_needs_init(n) {
            self.fa.set_class_needs_init(n, false);
            self.doing_method = true;
            if let Some(i) = c.init {
                self.eval(s, i);
            }
            self.doing_method = false;
        }
        let class_slot = s.nodes.r(n).and_then(|r| s.cx.ref_slot_kind(r, K_NEW));
        if let Some(a) = attrs {
            self.eval(s, a);
        }
        self.eval(s, name);
        let Kind::ClassDefinition { baseclass: b2, .. } = *s.ast.kind(n) else { return None };
        if let Some(b) = b2.or(baseclass) {
            self.eval(s, b);
        }
        if self.doing_class {
            return Some(Value::Obj(cframe));
        }
        s.cx.push_static_class_scopes(cframe);
        self.this_contexts.push(ERROR_THIS);
        self.doing_class = true;
        for f in self.fa.class_staticfexprs(n) {
            self.eval(s, f);
        }
        self.doing_class = false;
        for cd in self.fa.class_clsdefs(s, n) {
            self.eval(s, cd);
        }
        self.doing_class = true;
        let Kind::ClassDefinition { statements, .. } = *s.ast.kind(n) else { return None };
        if let Some(st) = statements {
            self.eval(s, st);
        }
        self.doing_method = false;
        s.cx.push_scope(iframe);
        self.this_contexts.pop();
        self.this_contexts.push(INSTANCE_THIS);
        if let Some(i) = interfaces {
            self.eval(s, i);
        }
        let c = s.nodes.class(n).clone();
        for init in c.instanceinits {
            self.doing_method = true;
            if let Kind::FunctionDefinition { fexpr, .. } = *s.ast.kind(init) {
                self.eval(s, init);
                if let Some(fr) = s.nodes.r(fexpr)
                    && s.cx.str(s.cx.r(fr).name) == "$construct"
                {
                    let k = self.fa.funs.get(&fexpr).map(|f| f.kind).unwrap_or(K_EMPTY);
                    let cts = s.cx.ref_slot_kind(fr, k);
                    if let (Some(cs), Some(cts)) = (class_slot, cts) {
                        let types = s.cx.s(cts).types.clone();
                        let styles = s.cx.s(cts).decl_styles().cloned();
                        s.cx.sm(cs).types = types;
                        s.cx.sm(cs).set_decl_styles(styles);
                    }
                }
            } else {
                self.eval(s, init);
            }
        }
        self.doing_method = false;
        for f in c.fexprs {
            self.eval(s, f);
        }
        self.doing_class = false;
        self.check_interface_methods(s, n);
        self.this_contexts.pop();
        s.cx.pop_scope();
        s.cx.pop_static_class_scopes(cframe);
        self.fa.set_class_needs_init(n, true);
        Some(Value::Obj(cframe))
    }

    fn check_interface_methods(&mut self, s: &mut Sema, n: NodeId) {
        let iframe = s.nodes.class(n).iframe.unwrap();
        let is_iface = matches!(s.ast.kind(n), Kind::ClassDefinition { is_interface: true, .. });
        for p in interface_walk_objs(&s.cx, iframe, false) {
            let Some(t) = s.cx.o(p).ty else { continue };
            let icf = s.cx.tv(t);
            let Some(iif) = s.cx.td(icf).prototype else { continue };
            if is_iface {
                self.check_interface_interface(s, n, iif);
            } else {
                self.check_class_interface(s, n, iif);
            }
        }
    }

    fn check_class_interface(&mut self, s: &mut Sema, n: NodeId, iif: ObjId) {
        let iframe = s.nodes.class(n).iframe.unwrap();
        if let Some(names) = s.cx.o(iif).names.clone() {
            let pns = s.cx.public_namespace();
            for e in names.entries {
                let name = s.cx.str(e.name);
                if name == "$construct" {
                    continue;
                }
                let lk = if e.ty == SET_NAMES { K_SET } else { K_GET };
                let mut err = 0;
                let slot_id = s.cx.get_slot_index(iif, lk, e.name, Some(e.ns));
                let implied = s.cx.get_implicit_index(iif, slot_id, K_EMPTY);
                let orig_getter = slot_id == implied;
                if !s.cx.has_name(iframe, lk, e.name, e.ns) {
                    err = kError_UnknownInterfaceMethod;
                } else {
                    let orig = s.cx.get_slot(iif, implied);
                    let sid = s.cx.get_slot_index(iframe, lk, e.name, Some(e.ns));
                    let imp = s.cx.get_implicit_index(iframe, sid, K_EMPTY);
                    let slot_getter = sid == imp;
                    let slot = s.cx.get_slot(iframe, imp);
                    let ok = match (slot, orig) {
                        (Some(a), Some(b)) => match_signatures(s, a, b),
                        _ => {
                            s.cx.abort = true;
                            return;
                        }
                    };
                    if !ok || orig_getter != slot_getter {
                        err = kError_IncompatibleInterfaceMethod;
                    }
                }
                if err != 0 {
                    let nss = if e.ns == pns { "public".to_string() } else { s.cx.str(s.cx.o(e.ns).name) };
                    let prop = if e.ty == SET_NAMES {
                        "set "
                    } else if orig_getter {
                        "get "
                    } else {
                        ""
                    };
                    let it = s.cx.o(iframe).ty.map(|t| s.cx.tv(t)).unwrap();
                    let tn = s.cx.type_name_string(it);
                    let p = self.pos(s, n);
                    self.error(s, p, err, &[&format!("{prop}{name}"), &nss, &tn]);
                }
            }
        }
        for b in s.cx.o(iif).base_objs.clone() {
            self.check_class_interface(s, n, b);
        }
    }

    fn check_interface_interface(&mut self, s: &mut Sema, n: NodeId, iif: ObjId) {
        let iframe = s.nodes.class(n).iframe.unwrap();
        if let Some(names) = s.cx.o(iif).names.clone() {
            for e in names.entries {
                let name = s.cx.str(e.name);
                if name == "$construct" {
                    continue;
                }
                let lk = if e.ty == SET_NAMES { K_SET } else { K_GET };
                if s.cx.has_name(iframe, lk, e.name, e.ns) {
                    let prop = if e.ty == SET_NAMES {
                        "set "
                    } else if e.ty == GET_NAMES {
                        "get "
                    } else {
                        ""
                    };
                    let it = s.cx.o(iif).ty.map(|t| s.cx.tv(t)).unwrap();
                    let tn = s.cx.type_name_string(it);
                    let p = self.pos(s, n);
                    self.error(s, p, kError_ConflictingInheritedNameInInterface, &[&format!("{prop}{name}"), &tn]);
                }
            }
        }
        for b in s.cx.o(iif).base_objs.clone() {
            self.check_interface_interface(s, n, b);
        }
    }
}

/// `matchSignatures(implementingSlot, interfaceSlot)`.
fn match_signatures(s: &Sema, a: SlotIdx, b: SlotIdx) -> bool {
    let (sa, sb) = (s.cx.s(a), s.cx.s(b));
    if sa.ty != sb.ty {
        return false;
    }
    let (ta, tb) = (sa.types.clone().unwrap_or_default(), sb.types.clone().unwrap_or_default());
    if ta.len() != tb.len() {
        return false;
    }
    let (da, db) = (sa.decl_styles().cloned().unwrap_or_default(), sb.decl_styles().cloned().unwrap_or_default());
    for i in 0..ta.len() {
        if ta[i] != tb[i] {
            return false;
        }
        if da.get(i) != db.get(i) {
            return false;
        }
    }
    true
}

/// `compareTypeInfos(t1, t2)`.
fn compare_type_infos(s: &Sema, t1: Option<TiId>, t2: Option<TiId>) -> bool {
    if t1 == t2 {
        return true;
    }
    match (t1, t2) {
        (Some(a), Some(b)) => s.cx.ti(a).is_nullable == s.cx.ti(b).is_nullable && s.cx.ti(a).ty == s.cx.ti(b).ty,
        _ => false,
    }
}

/// `NumericConversions.toUint32`.
fn to_uint32(d: f64) -> i64 {
    if d.is_nan() || d.is_infinite() || d == 0.0 {
        return 0;
    }
    (d.abs().floor() as i64) % 4294967296
}

/// `NumericConversions.toInt32`.
fn to_int32(d: f64) -> i32 {
    let r = (d.signum() as i64) * to_uint32(d);
    if r >= 2147483648 { (r - 4294967296) as i32 } else { r as i32 }
}
