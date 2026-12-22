//! Port of ASC's `ConfigurationEvaluator`: evaluates `CONFIG::` constants, drops definitions
//! whose configuration attribute is false, and replaces config references with literals.

use std::collections::HashSet;

use super::Sema;
use super::builder::BuilderKind;
use super::intern::Sym;
use super::world::*;
use as3c_syntax::ast::*;
use as3c_syntax::errors::*;
use as3c_syntax::token::T;

#[derive(Debug, Default)]
pub struct ConfigurationEvaluator {
    fold_expressions: bool,
    top_level: bool,
    config_namespaces: HashSet<Sym>,
}

/// Which child of a node `evalAndFold` replaces.
fn set_opt(ast: &mut Ast, n: NodeId, f: impl FnOnce(&mut Kind)) {
    f(ast.kind_mut(n));
}

impl ConfigurationEvaluator {
    pub fn new() -> ConfigurationEvaluator {
        ConfigurationEvaluator::default()
    }

    fn bool_obj(&self, s: &mut Sema, b: bool) -> Value {
        Value::Obj(if b { s.cx.boolean_true() } else { s.cx.boolean_false() })
    }

    fn has_value(&self, s: &Sema, v: Option<Value>) -> bool {
        matches!(v, Some(Value::Obj(o)) if s.cx.o(o).has_value())
    }

    fn push_config_scope(&self, s: &mut Sema) {
        let b = s.cx.new_builder(BuilderKind::Configuration, None);
        let scope = s.cx.new_obj_built(b, None);
        s.cx.push_scope(scope);
    }

    /// `evalAndFold`: evaluate, and if the result is a config reference, the literal for it.
    fn eval_and_fold(&mut self, s: &mut Sema, n: Option<NodeId>) -> Option<NodeId> {
        let n = n?;
        let val = self.eval(s, n);
        match self.fold_ref_value(s, val) {
            Some(r) => Some(r),
            None => Some(n),
        }
    }

    fn fold_ref_value(&mut self, s: &mut Sema, val: Option<Value>) -> Option<NodeId> {
        let Some(Value::Ref(r)) = val else {
            return None;
        };
        if !s.cx.is_config_ref(r) {
            return None;
        }
        let v = s.cx.ref_value(r);
        let mut ret = None;
        match v {
            None => {
                let (pos, name) = (s.cx.r(r).src_position, s.cx.str(s.cx.r(r).name));
                s.cx.error(pos, kError_UnfoundProperty, &[&name]);
            }
            Some(v) => ret = self.literal_from_value(s, v),
        }
        if let Some(n) = ret {
            self.eval(s, n);
        }
        ret
    }

    fn literal_from_value(&mut self, s: &mut Sema, v: Value) -> Option<NodeId> {
        let Value::Obj(o) = v else { return None };
        let ti = s.cx.obj_type(o);
        let id = s.cx.ti_type_id(ti);
        let value = s.cx.o(o).value;
        match id {
            TYPE_STRING => {
                let u = s.cx.strs.get(value).to_vec();
                Some(s.nf().literal_string(&u))
            }
            TYPE_BOOLEAN => {
                let b = s.cx.boolean_value(o);
                Some(s.nf().literal_boolean(b))
            }
            TYPE_NUMBER | TYPE_INT | TYPE_UINT_EXTERNAL | TYPE_DECIMAL | TYPE_DOUBLE => {
                let st = s.cx.str(value);
                Some(s.nf().literal_number(&st))
            }
            _ => None,
        }
    }

    // ---------------------------------------------------------------- conversions

    fn is_numeric_type(&self, s: &mut Sema, t: ObjId) -> bool {
        t == s.cx.number_type() || t == s.cx.int_type() || t == s.cx.uint_type()
    }

    fn obj_tv(&self, s: &mut Sema, o: ObjId) -> Option<ObjId> {
        let ti = s.cx.obj_type(o);
        s.cx.ti(ti).ty
    }

    fn to_boolean(&self, s: &mut Sema, o: ObjId) -> Option<bool> {
        let tv = self.obj_tv(s, o)?;
        if tv == s.cx.boolean_type() {
            Some(s.cx.boolean_value(o))
        } else if tv == s.cx.string_type() {
            Some(!s.cx.strs.get(s.cx.o(o).value).is_empty())
        } else if self.is_numeric_type(s, tv) {
            let v = s.cx.strs.get(s.cx.o(o).value).to_vec();
            // ASC lets a NumberFormatException escape here; strings never reach this branch.
            let d = s.cx.number_literal(&v).map(|(n, _)| n.double_value()).unwrap_or(f64::NAN);
            Some(!(d.is_nan() || d == 0.0))
        } else {
            None
        }
    }

    fn to_string(&self, s: &mut Sema, o: ObjId) -> Option<Vec<u16>> {
        let tv = self.obj_tv(s, o)?;
        if tv == s.cx.boolean_type() {
            Some((if s.cx.boolean_value(o) { "true" } else { "false" }).encode_utf16().collect())
        } else if tv == s.cx.string_type() {
            Some(s.cx.strs.get(s.cx.o(o).value).to_vec())
        } else if self.is_numeric_type(s, tv) {
            let v = s.cx.strs.get(s.cx.o(o).value).to_vec();
            let n = s.cx.number_literal(&v).ok()?.0;
            Some(n.to_java_string().encode_utf16().collect())
        } else {
            None
        }
    }

    fn to_number(&self, s: &mut Sema, o: ObjId) -> Option<f64> {
        let tv = self.obj_tv(s, o)?;
        if tv == s.cx.boolean_type() {
            Some(if s.cx.boolean_value(o) { 1.0 } else { 0.0 })
        } else if tv == s.cx.string_type() || self.is_numeric_type(s, tv) {
            let v = s.cx.strs.get(s.cx.o(o).value).to_vec();
            s.cx.number_literal(&v).ok().map(|(n, _)| n.double_value())
        } else {
            None
        }
    }

    fn to_int(&self, s: &mut Sema, o: ObjId) -> Option<i32> {
        let d = self.to_number(s, o)?;
        Some(if d.is_infinite() || d.is_nan() || d == 0.0 { 0 } else { d as i32 })
    }

    fn to_uint(&self, s: &mut Sema, o: ObjId) -> Option<i64> {
        let d = self.to_number(s, o)?;
        Some(if d.is_infinite() || d.is_nan() || d == 0.0 { 0 } else { d as i64 })
    }

    /// `lessthan`: "undefined", "true" or "false", or None.
    fn lessthan(&self, s: &mut Sema, l: ObjId, r: ObjId) -> Option<&'static str> {
        let ld = self.to_number(s, l)?;
        let rd = self.to_number(s, r)?;
        Some(if ld.is_nan() || rd.is_nan() {
            "undefined"
        } else if ld == rd {
            "false"
        } else if ld.is_infinite() {
            if ld > 0.0 { "false" } else { "true" }
        } else if rd.is_infinite() {
            if rd < 0.0 { "false" } else { "true" }
        } else if ld < rd {
            "true"
        } else {
            "false"
        })
    }

    fn compare(&self, s: &mut Sema, l: ObjId, r: ObjId) -> bool {
        if s.cx.o(l).has_value() && s.cx.o(r).has_value() {
            if l == r {
                return true;
            }
            let rt = self.obj_tv(s, r);
            let lt = self.obj_tv(s, l);
            let st = s.cx.string_type();
            let bt = s.cx.boolean_type();
            if lt == rt {
                let lt = lt.unwrap();
                if lt == st {
                    let rs = self.to_string(s, r);
                    return Some(s.cx.strs.get(s.cx.o(l).value).to_vec()) == rs;
                } else if lt == bt {
                    return self.to_boolean(s, l) == self.to_boolean(s, r);
                } else if self.is_numeric_type(s, lt) {
                    return self.to_number(s, l) == self.to_number(s, r);
                }
            } else {
                let (lt, rt) = (lt.unwrap(), rt.unwrap());
                let ln = self.is_numeric_type(s, lt);
                let rn = self.is_numeric_type(s, rt);
                if (ln && rn) || (ln && rt == st) || (lt == st && rn) || lt == bt || rt == bt {
                    let d1 = self.to_number(s, l);
                    let d2 = self.to_number(s, r);
                    return matches!((d1, d2), (Some(a), Some(b)) if a == b);
                }
            }
        }
        false
    }

    fn number_value(&self, s: &mut Sema, o: ObjId) -> f64 {
        let v = s.cx.strs.get(s.cx.o(o).value).to_vec();
        s.cx.number_literal(&v).map(|(n, _)| n.double_value()).unwrap_or(f64::NAN)
    }

    // ---------------------------------------------------------------- dispatch

    pub fn eval(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        if s.cx.abort {
            return None;
        }
        let kind = s.ast.kind(n).clone();
        match kind {
            Kind::Identifier { name, .. } => {
                let sym = s.cx.intern(&name);
                let pns = s.cx.public_namespace();
                Some(Value::Ref(s.cx.new_ref(None, sym, Some(pns), K_GET)))
            }
            Kind::QualifiedIdentifier { qualifier, name, .. } => self.qualified_identifier(s, n, qualifier, &name),
            Kind::QualifiedExpression { .. } | Kind::This => None,
            Kind::LiteralBoolean(b) => Some(self.bool_obj(s, b)),
            Kind::LiteralNumber(v) => {
                let u: Vec<u16> = v.encode_utf16().collect();
                let r = s.cx.number_literal(&u).ok();
                s.nodes.d(n).numeric_value = r.map(|(v, _)| v);
                let ty = r.map(|(_, t)| t);
                let sym = s.cx.intern(&v);
                Some(Value::Obj(s.cx.new_obj_value(sym, ty)))
            }
            Kind::LiteralString { value, .. } => {
                let sym = s.cx.strs.intern16(value.units());
                let st = s.cx.string_type();
                Some(Value::Obj(s.cx.new_obj_value(sym, Some(st))))
            }
            Kind::LiteralNull | Kind::LiteralRegExp(_) | Kind::LiteralXml { .. } => None,
            Kind::FunctionCommon(fc) => {
                self.eval(s, fc.signature);
                self.push_config_scope(s);
                if let Some(b) = fc.body {
                    self.eval(s, b);
                }
                s.cx.pop_scope();
                None
            }
            Kind::LiteralObject { fields } => {
                if let Some(f) = fields {
                    self.eval_array_or_object_arg_list(s, f);
                    self.eval(s, f);
                }
                None
            }
            Kind::LiteralField { name, value } => {
                let nn = self.eval_and_fold(s, Some(name)).unwrap();
                let nv = self.eval_and_fold(s, Some(value)).unwrap();
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::LiteralField { name, value } = k {
                        *name = nn;
                        *value = nv;
                    }
                });
                None
            }
            Kind::LiteralArray { elements } => {
                if let Some(e) = elements {
                    self.eval_array_or_object_arg_list(s, e);
                    self.eval(s, e);
                }
                None
            }
            Kind::LiteralVector { vector_type, elements } => {
                self.eval(s, vector_type);
                if let Some(e) = elements {
                    self.eval_array_or_object_arg_list(s, e);
                    self.eval(s, e);
                }
                None
            }
            Kind::Super { expr } => {
                let ne = self.eval_and_fold(s, expr);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Super { expr } = k {
                        *expr = ne;
                    }
                });
                None
            }
            Kind::SuperStatement { call } => {
                self.eval(s, call);
                None
            }
            Kind::MemberExpression { base, selector } => {
                if base.is_some() {
                    let nb = self.eval_and_fold(s, base);
                    set_opt(&mut s.ast, n, |k| {
                        if let Kind::MemberExpression { base, .. } = k {
                            *base = nb;
                        }
                    });
                }
                self.eval(s, selector)
            }
            Kind::Selector(sel) => self.selector(s, n, sel),
            Kind::Unary { op, expr } => self.unary(s, n, op, expr),
            Kind::Binary { op, lhs, rhs } => self.binary(s, n, op, lhs, rhs),
            Kind::Conditional { cond, then, els } => {
                let c = self.eval_and_fold(s, Some(cond)).unwrap();
                let t = self.eval_and_fold(s, Some(then)).unwrap();
                let e = self.eval_and_fold(s, Some(els)).unwrap();
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Conditional { cond, then, els } = k {
                        *cond = c;
                        *then = t;
                        *els = e;
                    }
                });
                None
            }
            Kind::ArgumentList { items, .. } => {
                for (i, &item) in items.iter().enumerate() {
                    if matches!(s.ast.kind(item), Kind::Null) {
                        continue;
                    }
                    let t = self.eval_and_fold(s, Some(item)).unwrap();
                    if t != item {
                        s.ast.list_items_mut(n).unwrap()[i] = t;
                    }
                }
                None
            }
            Kind::List { .. } => {
                let mut val = None;
                let mut i = 0;
                while i < s.ast.list_items(n).len() {
                    let item = s.ast.list_items(n)[i];
                    val = self.eval(s, item);
                    if let Some(t) = self.fold_ref_value(s, val) {
                        s.ast.list_items_mut(n).unwrap()[i] = t;
                        val = self.eval(s, t);
                    }
                    i += 1;
                }
                val
            }
            Kind::StatementList { .. } => {
                self.statement_list(s, n);
                None
            }
            Kind::EmptyElement | Kind::EmptyStatement | Kind::Null => None,
            Kind::ExpressionStatement { expr, .. } => {
                let mut val = self.eval(s, expr);
                if let Some(t) = self.fold_ref_value(s, val) {
                    set_opt(&mut s.ast, n, |k| {
                        if let Kind::ExpressionStatement { expr, .. } = k {
                            *expr = t;
                        }
                    });
                    val = self.eval(s, t);
                }
                val
            }
            Kind::Labeled { label, statement, .. } => {
                let l = self.eval_and_fold(s, Some(label)).unwrap();
                let st = self.eval_and_fold(s, Some(statement)).unwrap();
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Labeled { label, statement, .. } = k {
                        *label = l;
                        *statement = st;
                    }
                });
                None
            }
            Kind::If { cond, then, els } => {
                let c = self.eval_and_fold(s, Some(cond)).unwrap();
                let t = self.eval_and_fold(s, then);
                let e = self.eval_and_fold(s, els);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::If { cond, then, els } = k {
                        *cond = c;
                        *then = t;
                        *els = e;
                    }
                });
                None
            }
            Kind::Switch { expr, statements } => {
                let e = self.eval_and_fold(s, Some(expr)).unwrap();
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Switch { expr, .. } = k {
                        *expr = e;
                    }
                });
                if let Some(st) = statements {
                    self.eval(s, st);
                }
                None
            }
            Kind::CaseLabel { label } => {
                let l = self.eval_and_fold(s, label);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::CaseLabel { label } = k {
                        *label = l;
                    }
                });
                None
            }
            Kind::Do { stmt, expr } => {
                let e = self.eval_and_fold(s, Some(expr)).unwrap();
                let st = self.eval_and_fold(s, stmt);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Do { stmt, expr } = k {
                        *expr = e;
                        *stmt = st;
                    }
                });
                None
            }
            Kind::While { expr, stmt } => {
                let e = self.eval_and_fold(s, Some(expr)).unwrap();
                let st = self.eval_and_fold(s, stmt);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::While { expr, stmt } = k {
                        *expr = e;
                        *stmt = st;
                    }
                });
                None
            }
            Kind::For { init, test, incr, stmt, .. } => {
                let a = self.eval_and_fold(s, init);
                let b = self.eval_and_fold(s, test);
                let c = self.eval_and_fold(s, incr);
                let d = self.eval_and_fold(s, stmt);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::For { init, test, incr, stmt, .. } = k {
                        *init = a;
                        *test = b;
                        *incr = c;
                        *stmt = d;
                    }
                });
                None
            }
            Kind::With { expr, stmt } => {
                let e = self.eval_and_fold(s, Some(expr)).unwrap();
                let st = self.eval_and_fold(s, stmt);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::With { expr, stmt } = k {
                        *expr = e;
                        *stmt = st;
                    }
                });
                None
            }
            Kind::Continue { .. } | Kind::Break { .. } => None,
            Kind::Return { expr, .. } => {
                let e = self.eval_and_fold(s, expr);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Return { expr, .. } = k {
                        *expr = e;
                    }
                });
                None
            }
            Kind::Throw { expr } => {
                let e = self.eval_and_fold(s, expr);
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Throw { expr } = k {
                        *expr = e;
                    }
                });
                None
            }
            Kind::Try { tryblock, catchlist, finallyblock } => {
                self.eval(s, tryblock);
                if let Some(c) = catchlist {
                    self.eval(s, c);
                }
                if let Some(f) = finallyblock {
                    self.eval(s, f);
                }
                None
            }
            Kind::CatchClause { parameter, statements } => {
                if parameter.is_some() {
                    let p = self.eval_and_fold(s, parameter);
                    set_opt(&mut s.ast, n, |k| {
                        if let Kind::CatchClause { parameter, .. } = k {
                            *parameter = p;
                        }
                    });
                }
                if let Some(st) = statements {
                    self.eval(s, st);
                }
                None
            }
            Kind::FinallyClause { statements, default_catch } => {
                self.eval(s, default_catch);
                self.eval(s, statements);
                None
            }
            Kind::UseDirective { .. }
            | Kind::IncludeDirective { .. }
            | Kind::Import { .. }
            | Kind::DocComment { .. }
            | Kind::ImportDirective { .. }
            | Kind::TypeExpression { .. }
            | Kind::FunctionName { .. }
            | Kind::RestExpression { .. }
            | Kind::PackageDefinition { .. }
            | Kind::PackageIdentifiers { .. }
            | Kind::PackageName { .. }
            | Kind::BinaryProgram { .. }
            | Kind::Error { .. }
            | Kind::LoadRegister { .. }
            | Kind::StoreRegister { .. }
            | Kind::Register
            | Kind::HasNext { .. }
            | Kind::UsePragma { .. }
            | Kind::DefaultXmlNamespace { .. } => None,
            Kind::MetaData { data, .. } => {
                // `this.evaluate(cx, node.data)`: the LiteralArrayNode overload.
                if let Kind::LiteralArray { elements: Some(e) } = *s.ast.kind(data) {
                    self.eval_array_or_object_arg_list(s, e);
                    self.eval(s, e);
                }
                None
            }
            Kind::AttributeList { .. } => {
                self.attribute_list(s, n);
                None
            }
            Kind::VariableDefinition { list, .. } => {
                self.eval(s, list);
                let items = s.ast.list_items(list).to_vec();
                for &item in items.iter().rev() {
                    if matches!(s.ast.kind(item), Kind::VariableBinding { .. })
                        && let Some(r) = s.nodes.r(item)
                        && s.cx.is_config_ref(r)
                    {
                        // ASC removes the last item, not this one.
                        s.ast.list_items_mut(list).unwrap().pop();
                    }
                }
                None
            }
            Kind::VariableBinding { .. } => {
                self.variable_binding(s, n);
                None
            }
            Kind::TypedIdentifier { identifier, .. } => self.eval(s, identifier),
            Kind::FunctionDefinition { fexpr, binary, .. } => {
                if !binary {
                    self.eval(s, fexpr);
                }
                None
            }
            Kind::FunctionSignature { parameter, result, .. } => {
                if let Some(p) = parameter {
                    self.eval(s, p);
                }
                if let Some(r) = result {
                    self.eval(s, r);
                }
                None
            }
            Kind::Parameter { init, is_rest, .. } => {
                if !is_rest {
                    let i = self.eval_and_fold(s, init);
                    set_opt(&mut s.ast, n, |k| {
                        if let Kind::Parameter { init, .. } = k {
                            *init = i;
                        }
                    });
                }
                None
            }
            Kind::ParameterList { items } => {
                for p in items {
                    self.eval(s, p);
                }
                None
            }
            Kind::ClassDefinition { statements, binary, .. } => {
                if binary {
                    return None;
                }
                self.push_config_scope(s);
                if let Some(st) = statements {
                    self.eval(s, st);
                }
                s.cx.pop_scope();
                None
            }
            Kind::NamespaceDefinition { name, is_config: true, .. } => {
                self.config_namespace_definition(s, n, name);
                None
            }
            Kind::NamespaceDefinition { name, .. } => {
                let nm = s.ast.ident_name(name).unwrap_or("").to_string();
                let sym = s.cx.intern(&nm);
                if self.config_namespaces.contains(&sym) {
                    let pos = s.ast.pos(n) as i32;
                    s.cx.error(pos, kError_ShadowedConfigNamespace, &[&nm]);
                }
                None
            }
            Kind::Program { statements, .. } => {
                self.push_config_scope(s);
                self.top_level = true;
                self.eval(s, statements);
                self.top_level = false;
                s.cx.pop_scope();
                None
            }
            Kind::Coerce { expr, .. } => {
                let e = self.eval_and_fold(s, Some(expr)).unwrap();
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Coerce { expr, .. } = k {
                        *expr = e;
                    }
                });
                None
            }
            Kind::Pragma { list } => {
                if let Some(l) = list {
                    self.eval(s, l);
                }
                None
            }
        }
    }

    fn qualified_identifier(&mut self, s: &mut Sema, n: NodeId, qualifier: Option<NodeId>, name: &str) -> Option<Value> {
        let mut result = None;
        let mut val = match qualifier {
            Some(q) => self.eval(s, q),
            None => None,
        };
        let attr_items = qualifier.and_then(|q| match s.ast.kind(q) {
            Kind::AttributeList { items } => Some(items.clone()),
            _ => None,
        });
        let name_sym = s.cx.intern(name);
        if let Some(items) = attr_items
            && items.len() == 1
        {
            val = self.eval(s, items[0]);
            if let Some(Value::Ref(r)) = val
                && let Some(sl) = s.cx.ref_slot(r)
                && let Some(ov) = s.cx.slot_object_value(sl)
                && s.cx.o(ov).is_config_ns()
            {
                let temp = s.cx.new_ref(None, name_sym, Some(ov), K_GET);
                s.cx.rm(temp).src_position = s.ast.pos(qualifier.unwrap()) as i32;
                result = Some(Value::Ref(temp));
            }
        } else if let Some(Value::Ref(r)) = val
            && let Some(sl) = s.cx.ref_slot(r)
            && let Some(ov) = s.cx.slot_object_value(sl)
            && s.cx.o(ov).is_config_ns()
        {
            let temp = s.cx.new_ref(None, name_sym, Some(ov), K_GET);
            s.cx.rm(temp).src_position = s.ast.pos(n) as i32;
            result = Some(Value::Ref(temp));
        }
        result
    }

    fn selector(&mut self, s: &mut Sema, n: NodeId, sel: Selector) -> Option<Value> {
        match sel.kind {
            SelKind::Get => match sel.expr {
                Some(e) => self.eval(s, e),
                None => None,
            },
            SelKind::Set { args, .. } => {
                if let Some(a) = args {
                    self.eval(s, a);
                }
                None
            }
            SelKind::Call { args, .. } => {
                if let Some(a) = args {
                    self.eval(s, a);
                }
                None
            }
            SelKind::ApplyType { .. } => None,
            SelKind::Delete { .. } | SelKind::Increment { .. } => {
                let e = self.eval_and_fold(s, sel.expr);
                if let Some(x) = s.ast.selector_mut(n) {
                    x.expr = e;
                }
                None
            }
            SelKind::Invoke { args, .. } => {
                if let Some(a) = args {
                    self.eval(s, a);
                }
                let e = self.eval_and_fold(s, sel.expr);
                if let Some(x) = s.ast.selector_mut(n) {
                    x.expr = e;
                }
                None
            }
        }
    }

    fn eval_array_or_object_arg_list(&mut self, s: &mut Sema, list: NodeId) {
        let mut i = s.ast.list_items(list).len() as i64 - 1;
        while i > 0 {
            let item = s.ast.list_items(list)[i as usize];
            if let Kind::List { items } = s.ast.kind(item).clone()
                && items.len() == 2
                && s.ast.is_configuration_name(items[0]).unwrap_or(false)
            {
                let config_val = self.eval(s, items[0]);
                if let Some(Value::Ref(r)) = config_val
                    && s.cx.is_config_ref(r)
                {
                    match s.cx.ref_value(r) {
                        None => {
                            let (pos, name) = (s.cx.r(r).src_position, s.cx.str(s.cx.r(r).name));
                            s.cx.error(pos, kError_UnfoundProperty, &[&name]);
                        }
                        Some(v) => {
                            let b = match v {
                                Value::Obj(o) => self.to_boolean(s, o),
                                Value::Ref(_) => None,
                            };
                            if b == Some(true) {
                                s.ast.list_items_mut(list).unwrap()[i as usize] = items[1];
                            } else {
                                s.ast.list_items_mut(list).unwrap().remove(i as usize);
                            }
                        }
                    }
                }
            }
            i -= 1;
        }
    }

    fn unary(&mut self, s: &mut Sema, n: NodeId, op: T, expr: NodeId) -> Option<Value> {
        let mut val = None;
        if self.fold_expressions {
            let mut expr_val = self.eval(s, expr);
            if let Some(ne) = self.fold_ref_value(s, expr_val) {
                set_opt(&mut s.ast, n, |k| {
                    if let Kind::Unary { expr, .. } = k {
                        *expr = ne;
                    }
                });
                expr_val = self.eval(s, ne);
            }
            if self.has_value(s, expr_val)
                && op == T::Not
                && let Some(b) = self.to_boolean(s, expr_val.unwrap().obj().unwrap())
            {
                val = Some(self.bool_obj(s, !b));
            }
        } else {
            let ne = self.eval_and_fold(s, Some(expr)).unwrap();
            set_opt(&mut s.ast, n, |k| {
                if let Kind::Unary { expr, .. } = k {
                    *expr = ne;
                }
            });
        }
        val
    }

    fn binary(&mut self, s: &mut Sema, n: NodeId, op: T, lhs: NodeId, rhs: NodeId) -> Option<Value> {
        if !self.fold_expressions {
            let l = self.eval_and_fold(s, Some(lhs)).unwrap();
            let r = self.eval_and_fold(s, Some(rhs)).unwrap();
            set_opt(&mut s.ast, n, |k| {
                if let Kind::Binary { lhs, rhs, .. } = k {
                    *lhs = l;
                    *rhs = r;
                }
            });
            return None;
        }
        let mut lhs_val = self.eval(s, lhs);
        let mut rhs_val = self.eval(s, rhs);
        let new_lhs = self.fold_ref_value(s, lhs_val);
        let new_rhs = self.fold_ref_value(s, rhs_val);
        if let Some(l) = new_lhs {
            set_opt(&mut s.ast, n, |k| {
                if let Kind::Binary { lhs, .. } = k {
                    *lhs = l;
                }
            });
            lhs_val = self.eval(s, l);
        }
        if let Some(r) = new_rhs {
            set_opt(&mut s.ast, n, |k| {
                if let Kind::Binary { rhs, .. } = k {
                    *rhs = r;
                }
            });
            rhs_val = self.eval(s, r);
        }
        if !(self.has_value(s, lhs_val) && self.has_value(s, rhs_val)) {
            return None;
        }
        let (lo, ro) = (lhs_val.unwrap().obj().unwrap(), rhs_val.unwrap().obj().unwrap());
        let lt = self.obj_tv(s, lo).unwrap();
        let rt = self.obj_tv(s, ro).unwrap();
        let num = s.cx.number_type();
        let st = s.cx.string_type();
        let ln = self.is_numeric_type(s, lt);
        let rn = self.is_numeric_type(s, rt);
        let mk_num = |s: &mut Sema, d: f64| {
            let v = s.cx.intern(&as3c_abc::java::double_to_string(d));
            Some(Value::Obj(s.cx.new_obj_value(v, Some(num))))
        };
        let it = s.cx.int_type();
        let mk_int = |s: &mut Sema, v: String| {
            let v = s.cx.intern(&v);
            Some(Value::Obj(s.cx.new_obj_value(v, Some(it))))
        };
        match op {
            T::Plus => {
                if ln && rn {
                    let ld = self.number_value(s, lo);
                    let rd = self.number_value(s, ro);
                    return mk_num(s, ld + rd);
                } else if lt == st || rt == st {
                    let mut ls = self.to_string(s, lo);
                    let rs = self.to_string(s, ro);
                    // Java's string concatenation turns null into "null".
                    let mut v = ls.take().unwrap_or_else(|| "null".encode_utf16().collect());
                    v.extend(rs.unwrap_or_else(|| "null".encode_utf16().collect()));
                    let sym = s.cx.strs.intern16(&v);
                    return Some(Value::Obj(s.cx.new_obj_value(sym, Some(st))));
                }
                None
            }
            T::Minus | T::Mult | T::Div | T::Modulus => {
                if ln && rn {
                    let ld = self.number_value(s, lo);
                    let rd = self.number_value(s, ro);
                    let d = match op {
                        T::Minus => ld - rd,
                        T::Mult => ld * rd,
                        T::Div => ld / rd,
                        _ => ld % rd,
                    };
                    return mk_num(s, d);
                }
                // ASC falls through into the `||` case.
                let b = self.to_boolean(s, lo);
                let b2 = self.to_boolean(s, ro);
                match (b, b2) {
                    (Some(a), Some(c)) => Some(self.bool_obj(s, a || c)),
                    _ => None,
                }
            }
            T::LogicalOr => {
                let b = self.to_boolean(s, lo);
                let b2 = self.to_boolean(s, ro);
                match (b, b2) {
                    (Some(a), Some(c)) => Some(self.bool_obj(s, a || c)),
                    _ => None,
                }
            }
            T::LogicalAnd => {
                let b = self.to_boolean(s, lo);
                let b2 = self.to_boolean(s, ro);
                match (b, b2) {
                    (Some(a), Some(c)) => Some(self.bool_obj(s, a && c)),
                    _ => None,
                }
            }
            T::Equals | T::NotEquals => {
                let b = self.compare(s, lo, ro);
                Some(self.bool_obj(s, if op == T::NotEquals { !b } else { b }))
            }
            T::LessThan | T::GreaterThanOrEquals => {
                let lr = self.lessthan(s, lo, ro);
                let b = if op == T::LessThan {
                    !(lr == Some("undefined") || lr == Some("false"))
                } else {
                    !(lr == Some("undefined") || lr == Some("true"))
                };
                Some(self.bool_obj(s, b))
            }
            T::LessThanOrEquals | T::GreaterThan => {
                let lr = self.lessthan(s, ro, lo);
                let b = if op == T::LessThanOrEquals {
                    !(lr == Some("undefined") || lr == Some("true"))
                } else {
                    !(lr == Some("undefined") || lr == Some("false"))
                };
                Some(self.bool_obj(s, b))
            }
            T::LeftShift | T::RightShift => {
                let li = self.to_int(s, lo);
                let ri = self.to_int(s, ro);
                match (li, ri) {
                    (Some(l), Some(r)) => {
                        let r = r & 0x1f;
                        let v = if op == T::LeftShift { l.wrapping_shl(r as u32) } else { l >> r };
                        mk_int(s, v.to_string())
                    }
                    _ => None,
                }
            }
            T::UnsignedRightShift => {
                let ll = self.to_uint(s, lo);
                let rl = self.to_uint(s, ro);
                match (ll, rl) {
                    (Some(l), Some(r)) => {
                        let r = r & 0x1f;
                        mk_int(s, ((l as u64) >> r).to_string())
                    }
                    _ => None,
                }
            }
            T::BitwiseAnd | T::BitwiseXor | T::BitwiseOr => {
                let li = self.to_int(s, lo);
                let ri = self.to_int(s, ro);
                match (li, ri) {
                    (Some(l), Some(r)) => {
                        let v = match op {
                            T::BitwiseAnd => l & r,
                            T::BitwiseOr => l | r,
                            _ => l ^ r,
                        };
                        mk_int(s, v.to_string())
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn attribute_list(&mut self, s: &mut Sema, n: NodeId) {
        let size = s.ast.list_items(n).len();
        for i in 0..size {
            let Some(&item) = s.ast.list_items(n).get(i) else {
                break;
            };
            let val = self.eval(s, item);
            if let Some(Value::Obj(o)) = val
                && i == size - 1
            {
                let ti = s.cx.obj_type(o);
                let bt = s.cx.boolean_type();
                if s.cx.ti(ti).ty == Some(bt) {
                    let b = s.cx.boolean_value(o);
                    s.nodes.attrs(n).compile_definition_set = Some(b);
                    s.ast.list_items_mut(n).unwrap().pop();
                }
            }
        }
    }

    fn compile_definition(&self, s: &Sema, attrs: NodeId) -> bool {
        s.nodes.get(attrs).and_then(|d| d.attrs.as_ref()).and_then(|a| a.compile_definition_set).unwrap_or(true)
    }

    fn def_attrs(&self, s: &Sema, n: NodeId) -> Option<NodeId> {
        match s.ast.kind(n) {
            Kind::VariableDefinition { attrs, .. }
            | Kind::FunctionDefinition { attrs, .. }
            | Kind::ClassDefinition { attrs, .. }
            | Kind::NamespaceDefinition { attrs, .. }
            | Kind::PackageDefinition { attrs, .. }
            | Kind::ImportDirective { attrs, .. }
            | Kind::UseDirective { attrs, .. } => *attrs,
            _ => None,
        }
    }

    fn statement_list(&mut self, s: &mut Sema, n: NodeId) {
        if let Kind::StatementList { config_attrs: Some(ca), .. } = *s.ast.kind(n) {
            self.eval(s, ca);
            if !self.compile_definition(s, ca) {
                s.ast.list_items_mut(n).unwrap().clear();
            }
            if let Kind::StatementList { config_attrs, .. } = s.ast.kind_mut(n) {
                *config_attrs = None;
            }
        }
        let size = s.ast.list_items(n).len();
        let mut i = 0;
        while i < size {
            let item = s.ast.list_items(n)[i];
            let is_null = matches!(s.ast.kind(item), Kind::Null);
            if !is_null && s.ast.is_definition(item) {
                if !s.ast.is_definition_node(item) {
                    // ASC casts to DefinitionNode here and throws.
                    s.cx.abort = true;
                    return;
                }
                let def = item;
                if let Some(a) = self.def_attrs(s, def) {
                    self.eval(s, a);
                    if !self.compile_definition(s, a) {
                        let empty = s.ast.empty_statement();
                        s.ast.list_items_mut(n).unwrap()[i] = empty;
                        self.remove_metadata(s, def, n, i);
                        i += 1;
                        continue;
                    }
                }
                let old = self.top_level;
                let is_var = matches!(s.ast.kind(def), Kind::VariableDefinition { .. });
                let is_config_ns = matches!(s.ast.kind(def), Kind::NamespaceDefinition { is_config: true, .. });
                if !(is_config_ns || is_var) {
                    self.top_level = false;
                }
                self.eval(s, def);
                self.top_level = old;
                if let Kind::VariableDefinition { list, .. } = *s.ast.kind(def)
                    && s.ast.list_items(list).is_empty()
                {
                    self.remove_metadata(s, def, n, i);
                    let empty = s.ast.empty_statement();
                    s.ast.list_items_mut(n).unwrap()[i] = empty;
                }
            } else if let Kind::StatementList { config_attrs, .. } = *s.ast.kind(item) {
                if let Some(ca) = config_attrs {
                    self.eval(s, ca);
                    if self.compile_definition(s, ca) {
                        if let Some(def) = self.find_next_definition(s, item, 0) {
                            let mut m = i as i64 - 1;
                            while m >= 0 {
                                let temp = s.ast.list_items(n)[m as usize];
                                if s.ast.is_metadata(temp) {
                                    self.attach_metadata(s, temp, def);
                                } else if !matches!(s.ast.kind(temp), Kind::IncludeDirective { .. } | Kind::EmptyStatement) {
                                    break;
                                }
                                m -= 1;
                            }
                        }
                        let last_is_meta = s.ast.list_items(item).last().map(|&l| s.ast.is_metadata(l)).unwrap_or(false);
                        if last_is_meta && let Some(def) = self.find_next_definition(s, n, i + 1) {
                            let items = s.ast.list_items(item).to_vec();
                            for &temp in items.iter().rev() {
                                if s.ast.is_metadata(temp) {
                                    self.attach_metadata(s, temp, def);
                                } else if !matches!(s.ast.kind(temp), Kind::IncludeDirective { .. } | Kind::EmptyStatement) {
                                    break;
                                }
                            }
                        }
                    } else {
                        let empty = s.ast.empty_statement();
                        s.ast.list_items_mut(n).unwrap()[i] = empty;
                    }
                    if let Kind::StatementList { config_attrs, .. } = s.ast.kind_mut(item) {
                        *config_attrs = None;
                    }
                }
                let cur = s.ast.list_items(n)[i];
                let t = self.eval_and_fold(s, Some(cur)).unwrap();
                if t != cur {
                    s.ast.list_items_mut(n).unwrap()[i] = t;
                }
            } else if !is_null {
                let old = self.top_level;
                self.top_level = false;
                let t = self.eval_and_fold(s, Some(item)).unwrap();
                if t != item {
                    s.ast.list_items_mut(n).unwrap()[i] = t;
                }
                self.top_level = old;
            }
            i += 1;
        }
    }

    fn attach_metadata(&mut self, s: &mut Sema, meta: NodeId, def: NodeId) {
        match s.ast.kind_mut(meta) {
            Kind::MetaData { def: d, .. } | Kind::DocComment { def: d, .. } => *d = Some(def),
            _ => {}
        }
        s.ast.metadata.entry(def).or_default().push(meta);
    }

    fn remove_metadata(&mut self, s: &mut Sema, def: NodeId, list: NodeId, def_index: usize) {
        if s.ast.metadata.contains_key(&def) {
            let mut i = def_index as i64 - 1;
            while i >= 0 {
                let temp = s.ast.list_items(list)[i as usize];
                let meta_def = match s.ast.kind(temp) {
                    Kind::MetaData { def, .. } | Kind::DocComment { def, .. } => Some(*def),
                    _ => None,
                };
                if meta_def == Some(Some(def)) {
                    let empty = s.ast.empty_statement();
                    s.ast.list_items_mut(list).unwrap()[i as usize] = empty;
                    match s.ast.kind_mut(temp) {
                        Kind::MetaData { def, .. } | Kind::DocComment { def, .. } => *def = None,
                        _ => {}
                    }
                } else if !matches!(s.ast.kind(temp), Kind::IncludeDirective { .. }) {
                    break;
                }
                i -= 1;
            }
            s.ast.metadata.remove(&def);
        }
    }

    fn find_next_definition(&self, s: &Sema, list: NodeId, start: usize) -> Option<NodeId> {
        for &n in s.ast.list_items(list).iter().skip(start) {
            if s.ast.is_metadata(n) || matches!(s.ast.kind(n), Kind::IncludeDirective { .. }) {
                continue;
            }
            if s.ast.is_definition_node(n) {
                return Some(n);
            }
            break;
        }
        None
    }

    fn variable_binding(&mut self, s: &mut Sema, n: NodeId) {
        let Kind::VariableBinding { attrs, kind, variable, initializer, .. } = *s.ast.kind(n) else {
            return;
        };
        let Kind::TypedIdentifier { identifier, .. } = *s.ast.kind(variable) else {
            return;
        };
        let val = self.eval(s, identifier);
        let r = match val {
            Some(Value::Ref(r)) if s.cx.is_config_ref(r) => r,
            _ => {
                let i = self.eval_and_fold(s, initializer);
                if let Kind::VariableBinding { initializer, .. } = s.ast.kind_mut(n) {
                    *initializer = i;
                }
                return;
            }
        };
        if !self.top_level {
            let pos = s.ast.pos(n) as i32;
            s.cx.error(pos, kError_InvalidConfigLocation, &[]);
            return;
        }
        let obj = s.cx.scope();
        let name = s.cx.r(r).name;
        let mut nss = s.cx.ref_namespaces(r).to_vec();
        let has = s.cx.has_names(obj, K_GET, name, &mut nss, true);
        if has.is_none() {
            let var_id = s.cx.bui_variable(obj);
            let nt = s.cx.no_type();
            let rnss = s.cx.ref_namespaces(r).to_vec();
            let slot_id = s.cx.explicit_var(obj, name, &rnss, Some(nt), -1, -1, var_id);
            let slot = s.cx.get_slot(obj, slot_id).unwrap();
            if kind != T::Const {
                // ASC dereferences node.attrs (a null-pointer exception without attributes).
                let pos = attrs.map(|a| s.ast.pos(a) as i32).unwrap_or(0);
                s.cx.error(pos, kError_NonConstConfigVar, &[]);
            }
            s.cx.sm(slot).set_const(true);
            match initializer {
                None => {
                    let pos = s.ast.pos(n) as i32;
                    s.cx.error(pos, kError_NonConstantConfigInit, &[]);
                }
                Some(init) => {
                    let old = self.fold_expressions;
                    self.fold_expressions = true;
                    let init_val = self.eval(s, init);
                    self.fold_expressions = old;
                    if !self.has_value(s, init_val) {
                        let pos = s.ast.pos(init) as i32;
                        s.cx.error(pos, kError_NonConstantConfigInit, &[]);
                    }
                    s.cx.sm(slot).set_value(init_val);
                }
            }
            s.nodes.d(n).r = Some(r);
        } else {
            let pos = s.ast.pos(identifier) as i32;
            let nm = s.cx.str(name);
            let ns0 = s.cx.ref_namespaces(r)[0];
            let nsn = s.cx.str(s.cx.o(ns0).name);
            s.cx.error(pos, kError_ConflictingNameInNamespace, &[&nm, &nsn]);
        }
    }

    fn config_namespace_definition(&mut self, s: &mut Sema, n: NodeId, name: NodeId) {
        if !self.top_level {
            let pos = s.ast.pos(n) as i32;
            s.cx.error(pos, kError_InvalidConfigLocation, &[]);
            return;
        }
        let pns = s.cx.public_namespace();
        let mut nss = vec![pns];
        let obj = s.cx.scope();
        let nm = s.ast.ident_name(name).unwrap_or("").to_string();
        let sym = s.cx.intern(&nm);
        if s.cx.has_names(obj, K_GET, sym, &mut nss, true).is_none() {
            let var_id = s.cx.bui_variable(obj);
            let nt = s.cx.no_type();
            let slot_id = s.cx.explicit_var(obj, sym, &[pns], Some(nt), -1, -1, var_id);
            let slot = s.cx.get_slot(obj, slot_id).unwrap();
            let dn = s.cx.debug_name("", &nm, Some(&[]), K_EMPTY);
            let dsym = s.cx.intern(&dn);
            let ns = s.cx.get_namespace(dsym, NS_INTERNAL);
            if let ObjKind::Namespace(d) = &mut s.cx.om(ns).kind {
                d.config_ns = true;
            }
            s.cx.sm(slot).set_value(Some(Value::Obj(ns)));
            s.cx.sm(slot).set_const(true);
            self.config_namespaces.insert(sym);
        }
    }
}
