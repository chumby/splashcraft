//! FlowAnalyzer: programs, imports, directives, namespaces, `super`, and the node dispatch.

use super::*;
use crate::sema::builder::BuilderKind;

impl FlowAnalyzer {
    /// `node.evaluate(cx, this)`.
    pub fn eval(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        // `EmptyStatementNode.evaluate` returns null without calling the evaluator.
        if s.cx.abort || matches!(s.ast.kind(n), Kind::EmptyStatement) {
            return None;
        }
        self.check_feature(n);
        let kind = s.ast.kind(n).clone();
        match kind {
            Kind::Identifier { name, attr, .. } => self.identifier(s, n, &name, attr),
            Kind::QualifiedIdentifier { qualifier, name, attr, .. } => self.qualified_identifier(s, n, qualifier, &name, attr, false),
            Kind::QualifiedExpression { qualifier, expr, attr } => {
                if s.nodes.r(n).is_none() {
                    self.qualified_identifier(s, n, qualifier, "", attr, true);
                    self.eval(s, expr);
                }
                s.nodes.r(n).map(Value::Ref)
            }
            Kind::This => self.this_expression(s, n),
            Kind::LiteralBoolean(b) => self.literal_boolean(s, b),
            Kind::LiteralNull | Kind::LiteralString { .. } | Kind::LiteralRegExp(_) => self.literal_simple(),
            Kind::LiteralNumber(_) => self.literal_number(n),
            Kind::LiteralObject { fields } => {
                self.g.add_stmt_to_block();
                if let Some(f) = fields {
                    self.eval(s, f);
                }
                None
            }
            Kind::LiteralField { name, value } => self.literal_field(s, n, name, value),
            Kind::LiteralArray { elements } => {
                self.g.add_stmt_to_block();
                if let Some(e) = elements {
                    self.eval(s, e);
                }
                None
            }
            Kind::LiteralVector { vector_type, elements } => {
                self.g.add_stmt_to_block();
                self.eval(s, vector_type);
                if let Some(e) = elements {
                    self.eval(s, e);
                }
                None
            }
            Kind::LiteralXml { list, .. } => {
                self.eval(s, list);
                self.g.add_stmt_to_block();
                None
            }
            Kind::MemberExpression { base, selector } => self.member_expression(s, n, base, selector),
            Kind::Selector(sel) => match sel.kind {
                SelKind::Get => self.get_expression(s, n, sel.expr),
                SelKind::Set { args, .. } => self.set_expression(s, n, sel.expr, args),
                SelKind::Call { args, .. } => self.call_expression(s, n, sel.expr, args),
                SelKind::ApplyType { type_args } => self.apply_type_expr(s, n, sel.expr, type_args),
                SelKind::Delete { .. } => self.delete_expression(s, n, sel.expr),
                SelKind::Increment { .. } => self.increment(s, n, sel.expr),
                SelKind::Invoke { name, args } => self.invoke(s, n, name, args),
            },
            Kind::Unary { expr, .. } => self.unary(s, n, expr),
            Kind::Binary { lhs, rhs, .. } => self.binary(s, n, lhs, rhs),
            Kind::Conditional { cond, then, els } => self.conditional(s, cond, then, els),
            Kind::ArgumentList { items, .. } => {
                for i in items {
                    if !matches!(s.ast.kind(i), Kind::Null) {
                        self.eval(s, i);
                    }
                }
                None
            }
            Kind::List { .. } => self.list(s, n),
            Kind::StatementList { .. } => self.statement_list(s, n),
            Kind::EmptyStatement | Kind::EmptyElement | Kind::Null | Kind::MetaData { .. } | Kind::DocComment { .. } => None,
            Kind::ExpressionStatement { expr, is_var_stmt } => self.expression_statement(s, n, expr, is_var_stmt),
            Kind::Labeled { label, is_loop, statement } => self.labeled(s, n, label, is_loop, statement),
            Kind::If { cond, then, els } => self.if_statement(s, n, cond, then, els),
            Kind::Switch { expr, statements } => self.switch_statement(s, n, expr, statements),
            Kind::CaseLabel { label } => self.case_label(s, n, label),
            Kind::Do { stmt, expr } => self.do_statement(s, n, stmt, expr),
            Kind::While { expr, stmt } => self.while_statement(s, n, expr, stmt),
            Kind::For { .. } => self.for_statement(s, n),
            Kind::With { expr, stmt } => self.with_statement(s, n, expr, stmt),
            Kind::Continue { id } => self.continue_statement(s, n, id),
            Kind::Break { id } => self.break_statement(s, n, id),
            Kind::Return { expr, .. } => self.return_statement(s, n, expr),
            Kind::Throw { expr } => self.throw_statement(s, n, expr),
            Kind::Try { tryblock, catchlist, finallyblock } => self.try_statement(s, tryblock, catchlist, finallyblock),
            Kind::CatchClause { parameter, statements } => self.catch_clause(s, n, parameter, statements),
            Kind::FinallyClause { statements, default_catch } => {
                self.eval(s, default_catch);
                self.eval(s, statements);
                None
            }
            Kind::Super { expr } => self.super_expression(s, n, expr),
            Kind::SuperStatement { call } => self.super_statement(s, n, call),
            Kind::DefaultXmlNamespace { expr } => {
                self.eval(s, expr);
                None
            }
            Kind::Error { code, arg } => {
                if !self.error_node_seen {
                    self.error_node_seen = true;
                    let p = self.pos(s, n);
                    self.error(s, p, code, &[&arg]);
                }
                None
            }
            Kind::AttributeList { .. } => self.attribute_list(s, n),
            Kind::VariableDefinition { .. } => self.variable_definition(s, n),
            Kind::VariableBinding { .. } => self.variable_binding(s, n),
            Kind::TypedIdentifier { .. } => {
                let p = self.pos(s, n);
                self.internal_error_at(s, p, "TypedIdentifierNode not yet implemented");
                None
            }
            Kind::TypeExpression { expr, nullable, explicit } => {
                let v = self.eval(s, expr);
                if let Some(Value::Ref(r)) = v {
                    s.cx.rm(r).set_nullable_annotation(explicit, nullable);
                }
                v
            }
            Kind::FunctionDefinition { binary: true, .. } => None,
            Kind::FunctionDefinition { .. } => self.function_definition(s, n),
            Kind::FunctionCommon(_) => self.function_common(s, n),
            Kind::FunctionName { identifier, .. } => {
                let v = self.eval(s, identifier);
                v.and_then(Value::as_ref).map(Value::Ref)
            }
            Kind::FunctionSignature { parameter, result, .. } => self.function_signature(s, n, parameter, result),
            Kind::Parameter { .. } => self.parameter(s, n),
            Kind::ParameterList { items } => {
                for p in items {
                    self.eval(s, p);
                }
                None
            }
            Kind::RestExpression { .. } => {
                let p = self.pos(s, n);
                self.internal_error_at(s, p, "RestExpressionNode not yet implemented");
                None
            }
            Kind::ClassDefinition { binary: true, .. } => self.binary_class_def(s, n),
            Kind::ClassDefinition { .. } => self.class_definition(s, n),
            Kind::NamespaceDefinition { is_config: true, .. } => None,
            Kind::NamespaceDefinition { .. } => self.namespace_definition(s, n),
            Kind::PackageDefinition { name, .. } => self.package_definition(s, n, name),
            Kind::PackageName { id, .. } => match id {
                Some(i) => self.eval(s, i),
                None => {
                    s.cx.abort = true;
                    None
                }
            },
            Kind::PackageIdentifiers { .. } => self.package_identifiers(s, n),
            Kind::ImportDirective { .. } => self.import_directive(s, n),
            Kind::IncludeDirective { .. } => self.include_directive(s, n),
            Kind::UseDirective { .. } => self.use_directive(s, n),
            Kind::Pragma { list } => {
                if let Some(l) = list {
                    self.eval(s, l);
                }
                None
            }
            // `use precision` / `use rounding` / numeric pragmas only adjust NumberUsage, which
            // only matters with decimal support (off for AVM2 targets).
            Kind::UsePragma { .. } => None,
            Kind::Program { .. } => self.program(s, n),
            Kind::BinaryProgram { .. } => self.binary_program(s, n),
            Kind::Import { .. } => self.import_node(s, n),
            Kind::LoadRegister { reg, .. } => {
                self.eval(s, reg);
                None
            }
            Kind::StoreRegister { reg, expr, .. } => {
                self.eval(s, reg);
                self.eval(s, expr);
                None
            }
            Kind::Register | Kind::HasNext { .. } => None,
            Kind::Coerce { expr, .. } => {
                self.eval(s, expr);
                None
            }
        }
    }

    fn super_expression(&mut self, s: &mut Sema, n: NodeId, expr: Option<NodeId>) -> Option<Value> {
        match *self.this_contexts.last().unwrap() {
            GLOBAL_THIS | ERROR_THIS => {
                let p = self.pos(s, n);
                self.error(s, p, kError_InvalidSuperExpression, &[]);
            }
            _ => {}
        }
        if let Some(e) = expr {
            self.eval(s, e);
        }
        if self.super_context.last() == Some(&SUPER_STATEMENT) {
            *self.super_context.last_mut().unwrap() = SUPER_ERROR2;
        }
        None
    }

    fn super_statement(&mut self, s: &mut Sema, n: NodeId, call: NodeId) -> Option<Value> {
        let p = self.pos(s, n);
        match *self.super_context.last().unwrap() {
            SUPER_STATEMENT => {
                let index = s.cx.scopes.len() as i32 - 2;
                let obj = s.cx.scope_at(index).unwrap();
                let bui = s.cx.o(obj).builder;
                match bui.filter(|&b| s.cx.b(b).is_instance()) {
                    None => s.cx.internal_error("internal error: super statement outside of instance constructor"),
                    Some(b) => {
                        if let BuilderKind::Instance { calls_super_ctor, .. } = &mut s.cx.bm(b).kind {
                            *calls_super_ctor = true;
                        }
                    }
                }
                let args = match s.ast.kind(call) {
                    Kind::Selector(Selector { kind: SelKind::Call { args, .. }, .. }) => *args,
                    Kind::MemberExpression { selector, .. } => match s.ast.kind(*selector) {
                        Kind::Selector(Selector { kind: SelKind::Call { args, .. }, .. }) => *args,
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(a) = args {
                    self.eval(s, a);
                }
                // node.baseobj: the base class prototype, or *'s.
                let ty = s.cx.o(obj).ty.map(|t| s.cx.tv(t));
                let basecls = ty.and_then(|t| s.cx.td(t).baseclass);
                let bo = match basecls {
                    Some(b) => s.cx.td(b).prototype,
                    None => {
                        let nt = s.cx.no_type();
                        s.cx.td(nt).prototype
                    }
                };
                if let Some(bo) = bo {
                    self.super_baseobj.insert(n, bo);
                }
                *self.super_context.last_mut().unwrap() = SUPER_ERROR2;
            }
            SUPER_ERROR2 => self.error(s, p, kError_IllegalSuperStatement, &[]),
            SUPER_ERROR_ES4 => self.error(s, p, kError_InvalidES4SuperStatement, &[]),
            _ => self.error(s, p, kError_InvalidSuperStatement, &[]),
        }
        None
    }

    fn namespace_definition(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::NamespaceDefinition { attrs, name, value, pkg, .. } = *s.ast.kind(n) else {
            return None;
        };
        if self.nsdefs.get(&n).map(|d| d.needs_init).unwrap_or(false) {
            self.g.add_stmt_to_block();
            let gb = self.g.new_def(n);
            self.fd(n).gen_bits = gb.clone();
            if let Some(r) = s.nodes.r(n)
                && let Some(sl) = s.cx.ref_slot(r)
            {
                s.cx.sm(sl).add_def_bits(&gb);
            }
            self.ns_def(n).needs_init = false;
            return None;
        }
        if s.nodes.r(n).is_some() {
            return None;
        }
        if let Some(a) = attrs
            && s.ast.has_attribute(a, "static").unwrap_or(false)
        {
            let ap = self.pos(s, a);
            self.error(s, ap, kError_StaticModifiedNamespace, &[]);
        }
        let in_pkg = pkg.is_some() && s.cx.scopes.len() == 1;
        if in_pkg {
            let pd = self.pkg(s, pkg.unwrap()).clone();
            self.public_namespaces.push(pd.public_namespace.unwrap());
            self.default_namespaces.push(pd.internal_namespace.unwrap());
            self.usednamespaces_sets.push(pd.used_namespaces);
            self.importednames_sets.push(pd.imported_names);
        }
        let p = self.pos(s, n);
        if let Some(cb) = self.class_builder_on_scope_chain(s)
            && matches!(s.cx.b(cb).kind, BuilderKind::Class { is_interface: true, .. })
        {
            self.error(s, p, kError_NamespaceInInterface, &[]);
        }
        let mut namespaces = Vec::new();
        let mut namespace_ids = Vec::new();
        self.compute_namespaces(s, attrs, &mut namespaces, &mut namespace_ids);
        let v = self.eval(s, name);
        let Some(r) = v.and_then(Value::as_ref) else {
            s.cx.abort = true;
            return None;
        };
        s.nodes.d(n).r = Some(r);
        let obj = s.cx.scope();
        let bui = s.cx.o(obj).builder.unwrap();
        let rname = s.cx.r(r).name;
        let mut slot_id = -1;
        let mut nss = namespaces.clone();
        if s.cx.has_names(obj, K_GET, rname, &mut nss, true).is_some() {
            self.error(s, p, kError_DuplicateNamespaceDefinition, &[]);
        } else {
            let nt = s.cx.no_type();
            if s.cx.b(bui).is_intrinsic {
                slot_id = s.cx.explicit_var(obj, rname, &namespaces, Some(nt), -1, -1, -1);
            } else {
                let var_id = s.cx.bui_variable(obj);
                slot_id = s.cx.explicit_var(obj, rname, &namespaces, Some(nt), -1, -1, var_id);
            }
        }
        let dn = self.region_name_stack.last().cloned().unwrap_or_default();
        if let Some(sl) = s.cx.get_slot(obj, slot_id) {
            let d = s.cx.intern(&dn);
            s.cx.sm(sl).debug_name = Some(d);
        }
        if slot_id >= 0 {
            let slot = s.cx.get_slot(obj, slot_id).unwrap();
            match value {
                Some(v) => {
                    if let Kind::LiteralString { value: lv, .. } = s.ast.kind(v).clone() {
                        let sym = s.cx.strs.intern16(lv.units());
                        let ns = s.cx.get_namespace(sym, NS_EXPLICIT);
                        s.cx.sm(slot).set_value(Some(Value::Obj(ns)));
                    } else {
                        let val = self.eval(s, v);
                        if let Some(Value::Ref(vr)) = val
                            && let Some(ns_slot) = s.cx.ref_slot(vr)
                        {
                            let ov = s.cx.slot_object_value(ns_slot);
                            if s.cx.is_namespace(ov) {
                                s.cx.sm(slot).set_value(ov.map(Value::Obj));
                            }
                        }
                    }
                }
                None => {
                    let rn = s.cx.str(rname);
                    let name = s.cx.debug_name(&dn, &rn, Some(&namespace_ids), K_EMPTY);
                    let sym = s.cx.intern(&name);
                    let ns = s.cx.get_namespace(sym, NS_INTERNAL);
                    s.cx.sm(slot).set_value(Some(Value::Obj(ns)));
                }
            }
            s.cx.sm(slot).set_const(true);
            if s.cx.slot_object_value(slot).is_none() {
                // ASC reads node.value.pos(), a null dereference without a value.
                match value {
                    Some(v) => {
                        let vp = self.pos(s, v);
                        self.error(s, vp, kError_InvalidNamespaceInitializer, &[]);
                    }
                    None => s.cx.abort = true,
                }
            }
            self.ns_def(n).needs_init = true;
        }
        if in_pkg {
            self.public_namespaces.pop();
            self.default_namespaces.pop();
            self.usednamespaces_sets.pop();
            self.importednames_sets.pop();
        }
        None
    }

    fn use_directive(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::UseDirective { expr, pkg, .. } = *s.ast.kind(n) else {
            return None;
        };
        if s.nodes.r(n).is_some() {
            return None;
        }
        let in_pkg = pkg.is_some() && s.cx.scopes.len() == 1;
        if in_pkg {
            let pd = self.pkg(s, pkg.unwrap()).clone();
            self.public_namespaces.push(pd.public_namespace.unwrap());
            self.default_namespaces.push(pd.internal_namespace.unwrap());
            self.usednamespaces_sets.push(pd.used_namespaces);
            self.importednames_sets.push(pd.imported_names);
        }
        self.flush_unresolved(UnresolvedSet::Rt);
        let v = self.eval(s, expr);
        // ASC casts the value to ReferenceValue and dereferences it.
        let Some(Value::Ref(r)) = v else {
            s.cx.abort = true;
            return None;
        };
        s.nodes.d(n).r = Some(r);
        let obj = s.cx.ref_value(r).and_then(Value::obj);
        self.flush_unresolved(UnresolvedSet::Ns);
        let target = if in_pkg { self.pkg(s, pkg.unwrap()).used_namespaces } else { *self.usednamespaces_sets.last().unwrap() };
        match obj {
            Some(o) => s.cx.nsl_mut(target).push(o),
            None => {
                let r = s.nodes.r(n).unwrap();
                let sur = s.cx.get_unresolved_namespace(n, r);
                s.cx.nsl_mut(target).push(sur);
            }
        }
        if in_pkg {
            self.public_namespaces.pop();
            self.default_namespaces.pop();
            self.usednamespaces_sets.pop();
            self.importednames_sets.pop();
        }
        None
    }

    fn import_directive(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::ImportDirective { name, pkg, .. } = *s.ast.kind(n) else {
            return None;
        };
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let v = self.eval(s, name);
        match v {
            Some(Value::Ref(r)) => {
                let rn = s.cx.r(r).name;
                let is_pkg = s.cx.is_namespace_name(rn) && {
                    let ns = s.cx.get_namespace(rn, NS_PUBLIC);
                    s.cx.o(ns).is_package()
                };
                if !is_pkg && let Some(last) = self.package_unresolved_sets.last_mut() {
                    last.push(r);
                }
                let id = match s.ast.kind(name) {
                    Kind::PackageName { id: Some(i), .. } => Some(*i),
                    _ => None,
                };
                let def_name = id.map(|i| self.def_part(s, i)).unwrap_or_default();
                let pkg_ns = s.cx.get_namespace(rn, NS_PUBLIC);
                if !def_name.is_empty() {
                    let in_pkg = pkg.is_some() && s.cx.scopes.len() == 1;
                    let importednames = if in_pkg { self.pkg(s, pkg.unwrap()).imported_names } else { *self.importednames_sets.last().unwrap() };
                    let dn16: Vec<u16> = def_name.encode_utf16().collect();
                    if self.mn_get(importednames, &dn16).is_none() {
                        let e = s.cx.new_nss(Vec::new());
                        self.mn_put(s, importednames, dn16.clone(), e);
                    }
                    let prop = self.mn_get(importednames, &dn16).unwrap();
                    if !s.cx.nsl(prop).contains(&pkg_ns) {
                        s.cx.nsl_mut(prop).push(pkg_ns);
                        let ds = s.cx.intern(&def_name);
                        let ur = s.cx.new_ref(None, ds, Some(pkg_ns), K_GET);
                        if let Some(last) = self.import_def_unresolved_sets.last_mut() {
                            last.push(ur);
                        }
                    }
                } else {
                    let in_pkg = pkg.is_some() && s.cx.scopes.len() == 1;
                    let target = if in_pkg { self.pkg(s, pkg.unwrap()).used_namespaces } else { *self.usednamespaces_sets.last().unwrap() };
                    s.cx.nsl_mut(target).push(pkg_ns);
                }
            }
            _ => {
                let p = self.pos(s, name);
                self.error(s, p, kError_Unknown_Namespace, &[]);
            }
        }
        s.cx.cur = saved;
        None
    }

    /// `PackageIdentifiersNode.def_part`.
    fn def_part(&self, s: &Sema, n: NodeId) -> String {
        match s.ast.kind(n) {
            Kind::PackageIdentifiers { list, is_definition: true } => match list.last() {
                Some(&l) => {
                    let nm = s.ast.ident_name(l).unwrap_or("");
                    if nm == "*" { String::new() } else { nm.to_string() }
                }
                None => String::new(),
            },
            _ => String::new(),
        }
    }

    fn include_directive(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        // ASC switches the current Context to the included file's (input, origin, shared
        // tables) and back at the closing directive.
        let inside = self.in_include.get(&n).copied().unwrap_or(false);
        if !inside {
            self.in_include.insert(n, true);
            let saved = s.cx.save_context();
            self.include_prev_cx.insert(n, saved);
            if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
                s.cx.switch_to_context(c);
            }
        } else {
            self.in_include.insert(n, false);
            if let Some(prev) = self.include_prev_cx.remove(&n) {
                s.cx.switch_to_saved(prev);
            }
        }
        None
    }

    fn import_node(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Import { program, filespec } = *s.ast.kind(n) else {
            return None;
        };
        let baseobj = s.nodes.program(program).frame;
        let obj = s.cx.scope();
        let id = match s.ast.kind(filespec) {
            Kind::LiteralString { value, .. } => value.to_string_lossy(),
            _ => String::new(),
        };
        let pns = s.cx.public_namespace();
        let idsym = s.cx.intern(&id);
        let bui = s.cx.new_builder(BuilderKind::Import, Some(QName::new(pns, idsym)));
        if let Some(b) = baseobj {
            s.cx.inherit_slots_with(b, obj, bui, false);
        }
        None
    }

    fn binary_program(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let pd = s.nodes.program(n).clone();
        if let Some(frame) = pd.frame {
            let node_cx = s.nodes.get(n).and_then(|d| d.cx).unwrap_or(s.cx.cur);
            let saved = s.cx.cur;
            s.cx.cur = node_cx;
            let scope = s.cx.scope();
            // addNames: copy the frame's names into the scope's table.
            if let Some(names) = s.cx.o(frame).names.clone() {
                for e in names.entries {
                    s.cx.names_put(scope, e.name, e.ns, e.ty, e.slot);
                }
            }
            let sb = s.cx.o(scope).builder.unwrap();
            s.cx.inherit_slots_with(frame, scope, sb, false);
            for c in pd.clsdefs {
                self.clsdefs_sets.last_mut().unwrap().push(c);
            }
            s.cx.cur = saved;
        }
        if let Some(last) = self.ce_unresolved_sets.last_mut() {
            for r in pd.ce_unresolved {
                if !last.contains(&r) {
                    last.push(r);
                }
            }
        }
        None
    }

    fn process_imports(&mut self, s: &mut Sema, node: NodeId, imports: &[NodeId]) {
        let frame = s.cx.scope();
        let gb = s.cx.new_builder(BuilderKind::Global { is_in_package: false }, None);
        let import_frame = s.cx.new_obj_built(gb, None);
        s.nodes.program(node).import_frame = Some(import_frame);
        let mut merged: Option<NodeId> = None;
        for &imp in imports {
            let Kind::Import { program, .. } = *s.ast.kind(imp) else {
                continue;
            };
            match merged {
                None => {
                    let lit = s.ast.add(Kind::LiteralString { value: JStr::from(""), single_quoted: false }, 0);
                    let m = s.ast.add(Kind::Import { filespec: lit, program }, 0);
                    s.ast.set_pos_nonterminal(m, Some(lit), -1);
                    merged = Some(m);
                }
                Some(m) => {
                    let Kind::Import { program: mp, .. } = *s.ast.kind(m) else {
                        continue;
                    };
                    let Kind::Program { statements: ms, .. } = *s.ast.kind(mp) else {
                        continue;
                    };
                    let Kind::Program { statements: is, pkgdefs: ipk, .. } = s.ast.kind(program).clone() else {
                        continue;
                    };
                    let items = s.ast.list_items(is).to_vec();
                    s.ast.list_items_mut(ms).unwrap().extend(items);
                    if let Kind::Program { pkgdefs, .. } = s.ast.kind_mut(mp) {
                        pkgdefs.extend(ipk);
                    }
                }
            }
        }
        if let Some(m) = merged {
            let Kind::Import { program, .. } = *s.ast.kind(m) else {
                return;
            };
            s.cx.pop_scope();
            s.cx.push_scope(import_frame);
            self.import_context.push(true);
            self.eval(s, program);
            self.eval(s, program);
            self.import_context.pop();
            s.cx.pop_scope();
            s.cx.push_scope(frame);
            self.eval(s, m);
        }
    }

    pub fn program(&mut self, s: &mut Sema, n: NodeId) -> Option<Value> {
        let Kind::Program { statements, pkgdefs, .. } = s.ast.kind(n).clone() else {
            return None;
        };
        let state = s.nodes.program(n).state;
        let node_cx = s.nodes.get(n).and_then(|d| d.cx).unwrap_or(s.cx.cur);
        let saved = s.cx.cur;
        s.cx.cur = node_cx;
        if state == 0 {
            if s.nodes.program(n).frame.is_some() {
                s.cx.cur = saved;
                return None;
            }
            self.program_node_temp = self.allocate_temp();
            self.strict_context.push(false);
            let scope = s.cx.scope();
            s.nodes.program(n).frame = Some(scope);
            let imports = s.nodes.program(n).imports.clone();
            self.process_imports(s, n, &imports);
            self.define_cv = false;
            self.endpoint_dominator_is_set = false;
            self.this_contexts.push(GLOBAL_THIS);
            self.super_context.push(SUPER_ERROR);
            self.number_usage_stack.push(NumberUsage::default());
            self.fexprs_sets.push(Vec::new());
            self.clsdefs_sets.push(Vec::new());
            self.staticfexprs_sets.push(Vec::new());
            self.instanceinits_sets.push(Vec::new());
            // ASC pushes the node's own sets (BinaryProgramNodes come with ce_unresolved filled).
            for set in [
                &mut self.package_unresolved_sets,
                &mut self.import_def_unresolved_sets,
                &mut self.ns_unresolved_sets,
                &mut self.fa_unresolved_sets,
                &mut self.ce_unresolved_sets,
                &mut self.body_unresolved_sets,
                &mut self.rt_unresolved_sets,
            ] {
                set.push(Vec::new());
            }
            self.load_unresolved(s, n);
            self.fun_name_stack.push("$init".into());
            self.max_params_stack.push(0);
            let (vc, tc) = (s.nodes.program(n).var_count, s.nodes.program(n).temp_count);
            self.max_locals_stack.push(vc);
            self.max_temps_stack.push(tc);
            s.nodes.program(n).var_count = 0;
            let pns = s.cx.public_namespace();
            let fin = s.cx.get_file_internal_namespace_name();
            let dns = s.cx.get_namespace(fin, NS_PRIVATE);
            self.local_file_namespace = Some(dns);
            {
                let pd = s.nodes.program(n);
                pd.public_namespace = Some(pns);
                pd.default_namespace = Some(dns);
            }
            self.public_namespaces.push(pns);
            self.default_namespaces.push(dns);
            let udn = match self.program_used_def.get(&n) {
                Some(&x) => x,
                None => {
                    let x = s.cx.new_nss(Vec::new());
                    self.program_used_def.insert(n, x);
                    x
                }
            };
            self.usednamespaces_sets.push(udn);
            let fresh = s.cx.new_nss(Vec::new());
            self.used_def_namespaces_sets.push(fresh);
            let mn = self.new_mn();
            self.importednames_sets.push(mn);
            s.cx.nsl_mut(udn).push(pns);
            s.cx.nsl_mut(udn).push(dns);
            s.cx.nsl_mut(fresh).push(pns);
            s.cx.nsl_mut(fresh).push(dns);
            self.region_name_stack.push(String::new());
            for p in pkgdefs {
                self.eval(s, p);
            }
            self.eval(s, statements);
            self.define_cv = false;
            let tc = self.g.temp_count();
            s.nodes.program(n).temp_count = tc;
            self.g.return_();
            self.finish_method(s);
            // Definitions reaching the end of $init get the `*` expected type.
            let out = self.g.block(self.g.get_block()).out_bits.clone();
            let nt = s.cx.no_type();
            for d in self.g.get_defs(&out).into_iter().flatten() {
                if let Kind::ExpressionStatement { .. } = s.ast.kind(d) {
                    self.fd(d).expected_type = Some(nt);
                }
            }
            let fexprs = self.fexprs_sets.last().cloned().unwrap_or_default();
            s.nodes.program(n).fexprs = fexprs;
            let mut i = 0;
            while i < self.fexprs_sets.last().map(|v| v.len()).unwrap_or(0) {
                let f = self.fexprs_sets.last().unwrap()[i];
                self.eval(s, f);
                i += 1;
            }
            self.fexprs_sets.pop();
            self.resolve_inheritance = true;
            let clsdefs = self.clsdefs_sets.last().cloned().unwrap_or_default();
            s.nodes.program(n).clsdefs = clsdefs;
            let mut i = 0;
            while i < self.clsdefs_sets.last().map(|v| v.len()).unwrap_or(0) {
                let c = self.clsdefs_sets.last().unwrap()[i];
                self.eval(s, c);
                i += 1;
            }
            self.resolve_inheritance = false;
            self.flush_unresolved(UnresolvedSet::Rt);
            self.store_unresolved(s, n);
            s.nodes.program(n).state = 1;
        } else {
            self.load_unresolved(s, n);
            let clsdefs = self.clsdefs_sets.last().cloned().unwrap_or_default();
            if !self.found_circular_or_duplicate_class_definition {
                let sorted = self.sort_class_definitions(s, &clsdefs);
                s.nodes.program(n).clsdefs = sorted.clone();
                if !self.found_circular_or_duplicate_class_definition {
                    for c in sorted {
                        self.eval(s, c);
                    }
                }
            }
            self.flush_unresolved(UnresolvedSet::Rt);
            self.store_unresolved(s, n);
            for set in [
                &mut self.package_unresolved_sets,
                &mut self.import_def_unresolved_sets,
                &mut self.ns_unresolved_sets,
                &mut self.fa_unresolved_sets,
                &mut self.ce_unresolved_sets,
                &mut self.body_unresolved_sets,
                &mut self.rt_unresolved_sets,
            ] {
                set.pop();
            }
            self.clsdefs_sets.pop();
            self.instanceinits_sets.pop();
            self.staticfexprs_sets.pop();
            self.region_name_stack.pop();
            self.super_context.pop();
            self.this_contexts.pop();
            self.strict_context.pop();
            self.importednames_sets.pop();
            self.usednamespaces_sets.pop();
            self.used_def_namespaces_sets.pop();
            self.default_namespaces.pop();
            self.public_namespaces.pop();
            self.free_temp();
            s.nodes.program(n).state = 2;
        }
        s.cx.cur = saved;
        None
    }

    /// Make the top of the unresolved-set stacks the program node's sets (ASC pushes the node's
    /// set objects, so the driver's changes between the passes are seen by pass 2).
    fn load_unresolved(&mut self, s: &mut Sema, n: NodeId) {
        let pd = s.nodes.program(n);
        let pairs: [(&mut Vec<Vec<RefId>>, &mut Vec<RefId>); 7] = [
            (&mut self.package_unresolved_sets, &mut pd.package_unresolved),
            (&mut self.import_def_unresolved_sets, &mut pd.import_def_unresolved),
            (&mut self.ns_unresolved_sets, &mut pd.ns_unresolved),
            (&mut self.fa_unresolved_sets, &mut pd.fa_unresolved),
            (&mut self.ce_unresolved_sets, &mut pd.ce_unresolved),
            (&mut self.body_unresolved_sets, &mut pd.body_unresolved),
            (&mut self.rt_unresolved_sets, &mut pd.rt_unresolved),
        ];
        for (stack, set) in pairs {
            if let Some(top) = stack.last_mut() {
                *top = std::mem::take(set);
            }
        }
    }

    /// Give the sets on top of the stacks back to the program node.
    fn store_unresolved(&mut self, s: &mut Sema, n: NodeId) {
        let pd = s.nodes.program(n);
        let pairs: [(&mut Vec<Vec<RefId>>, &mut Vec<RefId>); 7] = [
            (&mut self.package_unresolved_sets, &mut pd.package_unresolved),
            (&mut self.import_def_unresolved_sets, &mut pd.import_def_unresolved),
            (&mut self.ns_unresolved_sets, &mut pd.ns_unresolved),
            (&mut self.fa_unresolved_sets, &mut pd.fa_unresolved),
            (&mut self.ce_unresolved_sets, &mut pd.ce_unresolved),
            (&mut self.body_unresolved_sets, &mut pd.body_unresolved),
            (&mut self.rt_unresolved_sets, &mut pd.rt_unresolved),
        ];
        for (stack, set) in pairs {
            if let Some(top) = stack.last_mut() {
                *set = std::mem::take(top);
            }
        }
    }
}
