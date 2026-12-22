//! A canonical text dump of a syntax tree, in the format of a Java harness around ASC (not in
//! this repository), so that as3c's trees can be compared with ASC's node for node (shape, flags
//! and positions).
//!
//! Nodes print as `(Kind@pos fields...)`, a missing node as `_`, and a node that was already
//! printed as `#n`, where n is its index in visit order.

use std::collections::HashMap;
use std::fmt::Write;

use crate::ast::*;
use crate::token::T;

struct Dumper<'a> {
    ast: &'a Ast,
    out: String,
    seen: HashMap<NodeId, usize>,
}

fn q(s: &str) -> String {
    q16(&s.encode_utf16().collect::<Vec<u16>>())
}

fn q16(s: &[u16]) -> String {
    let mut b = String::from("\"");
    for &c in s {
        if c == b'"' as u16 || c == b'\\' as u16 {
            b.push('\\');
            b.push(c as u8 as char);
        } else if (0x20..0x7f).contains(&c) {
            b.push(c as u8 as char);
        } else {
            let _ = write!(b, "\\u{c:04x}");
        }
    }
    b.push('"');
    b
}

fn tok(t: T) -> String {
    t.class_name().replace(' ', "_")
}

fn b(v: bool) -> &'static str {
    if v { "1" } else { "0" }
}

fn ty(t: SynthType) -> &'static str {
    match t {
        SynthType::Int => "int",
        SynthType::Any => "*",
    }
}

/// The Java class name ASC uses for a node (for shallow references).
fn java_class(k: &Kind) -> &'static str {
    match k {
        Kind::VariableDefinition { .. } => "VariableDefinitionNode",
        Kind::FunctionDefinition { .. } => "FunctionDefinitionNode",
        Kind::ClassDefinition { is_interface: true, .. } => "InterfaceDefinitionNode",
        Kind::ClassDefinition { .. } => "ClassDefinitionNode",
        Kind::NamespaceDefinition { is_config: true, .. } => "ConfigNamespaceDefinitionNode",
        Kind::NamespaceDefinition { .. } => "NamespaceDefinitionNode",
        Kind::PackageDefinition { .. } => "PackageDefinitionNode",
        Kind::ImportDirective { .. } => "ImportDirectiveNode",
        Kind::IncludeDirective { .. } => "IncludeDirectiveNode",
        Kind::UseDirective { .. } => "UseDirectiveNode",
        _ => "Node",
    }
}

impl Dumper<'_> {
    fn w(&mut self, s: &str) {
        self.out.push(' ');
        self.out.push_str(s);
    }

    fn open(&mut self, id: NodeId, kind: &str) -> bool {
        if let Some(n) = self.seen.get(&id) {
            let s = format!("#{n}");
            self.w(&s);
            return false;
        }
        let n = self.seen.len();
        self.seen.insert(id, n);
        let _ = write!(self.out, " ({}@{}", kind, self.ast.pos(id));
        true
    }

    fn close(&mut self) {
        self.out.push(')');
    }

    fn opt(&mut self, id: Option<NodeId>) {
        match id {
            Some(i) => self.node(i),
            None => self.w("_"),
        }
    }

    fn items(&mut self, items: &[NodeId]) {
        for &i in items {
            self.node(i);
        }
    }

    fn shallow(&mut self, id: Option<NodeId>) {
        match id {
            Some(i) => {
                let s = format!("{}@{}", java_class(self.ast.kind(i)), self.ast.pos(i));
                self.w(&s);
            }
            None => self.w("_"),
        }
    }

    fn node(&mut self, id: NodeId) {
        let ast = self.ast;
        match ast.kind(id) {
            Kind::Null => self.w("_"),
            Kind::Identifier { name, attr, .. } => {
                if self.open(id, "Identifier") {
                    self.w(&q(name));
                    self.w(b(*attr));
                    self.close();
                }
            }
            Kind::QualifiedIdentifier { qualifier, name, attr, is_config_name, .. } => {
                if self.open(id, "QualifiedIdentifier") {
                    self.w(&q(name));
                    self.w(b(*attr));
                    self.w(b(*is_config_name));
                    self.opt(*qualifier);
                    self.close();
                }
            }
            Kind::QualifiedExpression { qualifier, expr, attr } => {
                if self.open(id, "QualifiedExpression") {
                    self.w(b(*attr));
                    self.opt(*qualifier);
                    self.node(*expr);
                    self.close();
                }
            }
            Kind::MemberExpression { base, selector } => {
                if self.open(id, "Member") {
                    self.opt(*base);
                    self.node(*selector);
                    self.close();
                }
            }
            Kind::Selector(s) => {
                let name = match s.kind {
                    SelKind::Get => "Get",
                    SelKind::Set { .. } => "Set",
                    SelKind::Call { .. } => "Call",
                    SelKind::ApplyType { .. } => "ApplyType",
                    SelKind::Delete { .. } => "Delete",
                    SelKind::Increment { .. } => "Increment",
                    SelKind::Invoke { .. } => "Invoke",
                };
                if self.open(id, name) {
                    self.w(&tok(s.mode));
                    self.w(b(s.rvalue));
                    self.w(b(s.attr));
                    self.w(b(s.is_package));
                    match &s.kind {
                        SelKind::Invoke { name, args } => {
                            self.w(&q(name));
                            self.opt(*args);
                        }
                        k => {
                            self.opt(s.expr);
                            match k {
                                SelKind::Set { args, is_constinit } => {
                                    self.opt(*args);
                                    self.w(b(*is_constinit));
                                }
                                SelKind::Call { args, is_new, .. } => {
                                    self.opt(*args);
                                    self.w(b(*is_new));
                                }
                                SelKind::ApplyType { type_args } => self.opt(*type_args),
                                SelKind::Delete { op } => self.w(&tok(*op)),
                                SelKind::Increment { op, is_postfix } => {
                                    self.w(&tok(*op));
                                    self.w(b(*is_postfix));
                                }
                                _ => {}
                            }
                        }
                    }
                    self.close();
                }
            }
            Kind::ArgumentList { items, is_bracket_selector } => {
                if self.open(id, "Args") {
                    self.w(b(*is_bracket_selector));
                    self.items(items);
                    self.close();
                }
            }
            Kind::List { items } => {
                if self.open(id, "List") {
                    self.items(items);
                    self.close();
                }
            }
            Kind::Binary { op, lhs, rhs } => {
                if self.open(id, "Binary") {
                    self.w(&tok(*op));
                    self.node(*lhs);
                    self.node(*rhs);
                    self.close();
                }
            }
            Kind::Unary { op, expr } => {
                if self.open(id, "Unary") {
                    self.w(&tok(*op));
                    self.node(*expr);
                    self.close();
                }
            }
            Kind::Conditional { cond, then, els } => {
                if self.open(id, "Cond") {
                    self.node(*cond);
                    self.node(*then);
                    self.node(*els);
                    self.close();
                }
            }
            Kind::LiteralNull => {
                if self.open(id, "Null") {
                    self.close();
                }
            }
            Kind::LiteralBoolean(v) => {
                if self.open(id, "Bool") {
                    self.w(b(*v));
                    self.close();
                }
            }
            Kind::LiteralNumber(v) => {
                if self.open(id, "Number") {
                    self.w(&q(v));
                    self.close();
                }
            }
            Kind::LiteralString { value, single_quoted } => {
                if self.open(id, "String") {
                    self.w(&q16(value.units()));
                    self.w(b(*single_quoted));
                    self.close();
                }
            }
            Kind::LiteralRegExp(v) => {
                if self.open(id, "RegExp") {
                    self.w(&q16(v.units()));
                    self.close();
                }
            }
            Kind::LiteralArray { elements } => {
                if self.open(id, "Array") {
                    self.opt(*elements);
                    self.close();
                }
            }
            Kind::LiteralObject { fields } => {
                if self.open(id, "Object") {
                    self.opt(*fields);
                    self.close();
                }
            }
            Kind::LiteralField { name, value } => {
                if self.open(id, "Field") {
                    self.node(*name);
                    self.node(*value);
                    self.close();
                }
            }
            Kind::LiteralXml { list, is_xmllist } => {
                if self.open(id, "XML") {
                    self.node(*list);
                    self.w(b(*is_xmllist));
                    self.close();
                }
            }
            Kind::LiteralVector { vector_type, elements } => {
                if self.open(id, "Vector") {
                    self.node(*vector_type);
                    self.opt(*elements);
                    self.close();
                }
            }
            Kind::EmptyElement => {
                if self.open(id, "EmptyElement") {
                    self.close();
                }
            }
            Kind::This => {
                if self.open(id, "This") {
                    self.close();
                }
            }
            Kind::Super { expr } => {
                if self.open(id, "Super") {
                    self.opt(*expr);
                    self.close();
                }
            }
            Kind::RestExpression { expr } => {
                if self.open(id, "RestExpr") {
                    self.node(*expr);
                    self.close();
                }
            }
            Kind::TypeExpression { expr, nullable, explicit } => {
                if self.open(id, "TypeExpr") {
                    self.node(*expr);
                    self.w(b(*nullable));
                    self.w(b(*explicit));
                    self.close();
                }
            }
            Kind::FunctionCommon(fc) => {
                if self.open(id, "FunctionCommon") {
                    self.w(&q(&fc.internal_name));
                    self.node(fc.identifier);
                    self.node(fc.signature);
                    self.opt(fc.body);
                    self.w(b(fc.user_body));
                    let s = fc.needs_arguments.to_string();
                    self.w(&s);
                    self.w(b(fc.is_function_definition));
                    self.opt(fc.default_dxns);
                    self.close();
                }
            }
            Kind::Register => {
                if self.open(id, "Register") {
                    self.close();
                }
            }
            Kind::LoadRegister { reg, ty: t } => {
                if self.open(id, "LoadReg") {
                    self.node(*reg);
                    self.w(ty(*t));
                    self.close();
                }
            }
            Kind::StoreRegister { reg, expr, ty: t } => {
                if self.open(id, "StoreReg") {
                    self.node(*reg);
                    self.node(*expr);
                    self.w(ty(*t));
                    self.close();
                }
            }
            Kind::HasNext { obj, index } => {
                if self.open(id, "HasNext") {
                    self.node(*obj);
                    self.node(*index);
                    self.close();
                }
            }
            Kind::Coerce { expr, expected, explicit } => {
                if self.open(id, "Coerce") {
                    self.node(*expr);
                    self.w(ty(*expected));
                    self.w(b(*explicit));
                    self.close();
                }
            }
            Kind::Error { code, .. } => {
                if self.open(id, "Error") {
                    let s = code.to_string();
                    self.w(&s);
                    self.close();
                }
            }
            Kind::StatementList { items, config_attrs, has_pragma, is_loop, was_empty } => {
                if self.open(id, "Stmts") {
                    self.opt(*config_attrs);
                    self.w(b(*has_pragma));
                    self.w(b(*is_loop));
                    self.w(b(*was_empty));
                    self.items(items);
                    self.close();
                }
            }
            Kind::ExpressionStatement { expr, is_var_stmt } => {
                if self.open(id, "ExprStmt") {
                    self.w(b(*is_var_stmt));
                    self.node(*expr);
                    self.close();
                }
            }
            Kind::EmptyStatement => {
                if self.open(id, "Empty") {
                    self.close();
                }
            }
            Kind::If { cond, then, els } => {
                if self.open(id, "If") {
                    self.node(*cond);
                    self.opt(*then);
                    self.opt(*els);
                    self.close();
                }
            }
            Kind::Switch { expr, statements } => {
                if self.open(id, "Switch") {
                    self.node(*expr);
                    self.opt(*statements);
                    self.close();
                }
            }
            Kind::CaseLabel { label } => {
                if self.open(id, "Case") {
                    self.opt(*label);
                    self.close();
                }
            }
            Kind::Do { stmt, expr } => {
                if self.open(id, "Do") {
                    self.opt(*stmt);
                    self.node(*expr);
                    self.close();
                }
            }
            Kind::While { expr, stmt } => {
                if self.open(id, "While") {
                    self.node(*expr);
                    self.opt(*stmt);
                    self.close();
                }
            }
            Kind::For { init, test, incr, stmt, is_forin } => {
                if self.open(id, "For") {
                    self.opt(*init);
                    self.opt(*test);
                    self.opt(*incr);
                    self.opt(*stmt);
                    self.w(b(*is_forin));
                    self.close();
                }
            }
            Kind::With { expr, stmt } => {
                if self.open(id, "With") {
                    self.node(*expr);
                    self.opt(*stmt);
                    self.close();
                }
            }
            Kind::Continue { id: label } => {
                if self.open(id, "Continue") {
                    self.opt(*label);
                    self.close();
                }
            }
            Kind::Break { id: label } => {
                if self.open(id, "Break") {
                    self.opt(*label);
                    self.close();
                }
            }
            Kind::Return { expr, .. } => {
                if self.open(id, "Return") {
                    self.opt(*expr);
                    self.close();
                }
            }
            Kind::Throw { expr } => {
                if self.open(id, "Throw") {
                    self.opt(*expr);
                    self.close();
                }
            }
            Kind::Try { tryblock, catchlist, finallyblock } => {
                if self.open(id, "Try") {
                    self.node(*tryblock);
                    self.opt(*catchlist);
                    self.opt(*finallyblock);
                    self.close();
                }
            }
            Kind::CatchClause { parameter, statements } => {
                if self.open(id, "Catch") {
                    self.opt(*parameter);
                    self.opt(*statements);
                    self.close();
                }
            }
            Kind::FinallyClause { statements, default_catch } => {
                if self.open(id, "Finally") {
                    self.node(*statements);
                    self.node(*default_catch);
                    self.close();
                }
            }
            Kind::Labeled { label, is_loop, statement } => {
                if self.open(id, "Labeled") {
                    self.node(*label);
                    self.w(b(*is_loop));
                    self.node(*statement);
                    self.close();
                }
            }
            Kind::SuperStatement { call } => {
                if self.open(id, "SuperStmt") {
                    self.node(*call);
                    self.close();
                }
            }
            Kind::DefaultXmlNamespace { expr } => {
                if self.open(id, "DefaultXmlNs") {
                    self.node(*expr);
                    self.close();
                }
            }
            Kind::MetaData { data, def } => {
                if self.open(id, "MetaData") {
                    self.node(*data);
                    self.shallow(*def);
                    self.close();
                }
            }
            Kind::DocComment { data, def, .. } => {
                if self.open(id, "DocComment") {
                    self.node(*data);
                    self.shallow(*def);
                    self.close();
                }
            }
            Kind::AttributeList { items } => {
                if self.open(id, "Attrs") {
                    self.items(items);
                    self.close();
                }
            }
            Kind::VariableDefinition { attrs, kind, list, .. } => {
                if self.open(id, "VarDef") {
                    self.w(&tok(*kind));
                    self.opt(*attrs);
                    self.node(*list);
                    self.close();
                }
            }
            Kind::VariableBinding { attrs, kind, variable, initializer, .. } => {
                if self.open(id, "VarBinding") {
                    self.w(&tok(*kind));
                    self.opt(*attrs);
                    self.node(*variable);
                    self.opt(*initializer);
                    self.close();
                }
            }
            Kind::TypedIdentifier { identifier, ty: t, no_anno } => {
                if self.open(id, "TypedId") {
                    self.w(b(*no_anno));
                    self.node(*identifier);
                    self.opt(*t);
                    self.close();
                }
            }
            Kind::FunctionDefinition { attrs, name, fexpr, .. } => {
                if self.open(id, "FunDef") {
                    self.opt(*attrs);
                    self.node(*name);
                    self.node(*fexpr);
                    self.close();
                }
            }
            Kind::FunctionName { kind, identifier } => {
                if self.open(id, "FunName") {
                    self.w(&tok(*kind));
                    self.node(*identifier);
                    self.close();
                }
            }
            Kind::FunctionSignature { parameter, result, no_anno, void_anno, .. } => {
                if self.open(id, "Sig") {
                    self.opt(*parameter);
                    self.opt(*result);
                    self.w(b(*no_anno));
                    self.w(b(*void_anno));
                    self.close();
                }
            }
            Kind::ParameterList { items } => {
                if self.open(id, "Params") {
                    self.items(items);
                    self.close();
                }
            }
            Kind::Parameter { kind, identifier, ty: t, init, no_anno, is_rest } => {
                if self.open(id, "Param") {
                    self.w(b(*is_rest));
                    self.w(&tok(*kind));
                    self.w(b(*no_anno));
                    self.node(*identifier);
                    self.opt(*t);
                    self.opt(*init);
                    self.close();
                }
            }
            Kind::ClassDefinition { attrs, name, baseclass, interfaces, statements, is_interface, .. } => {
                if self.open(id, "Class") {
                    self.w(b(*is_interface));
                    self.opt(*attrs);
                    self.node(*name);
                    self.opt(*baseclass);
                    self.opt(*interfaces);
                    self.opt(*statements);
                    self.close();
                }
            }
            Kind::NamespaceDefinition { attrs, name, value, is_config, .. } => {
                if self.open(id, "Namespace") {
                    self.w(b(*is_config));
                    self.opt(*attrs);
                    self.node(*name);
                    self.opt(*value);
                    self.close();
                }
            }
            Kind::PackageDefinition { name, statements, .. } => {
                if self.open(id, "Package") {
                    self.node(*name);
                    self.opt(*statements);
                    self.close();
                }
            }
            Kind::PackageName { url, id: ids } => {
                if self.open(id, "PackageName") {
                    self.opt(*url);
                    self.opt(*ids);
                    self.close();
                }
            }
            Kind::PackageIdentifiers { list, is_definition } => {
                if self.open(id, "PackageIds") {
                    self.w(b(*is_definition));
                    self.items(list);
                    self.close();
                }
            }
            Kind::ImportDirective { attrs, name, .. } => {
                if self.open(id, "Import") {
                    self.opt(*attrs);
                    self.node(*name);
                    self.close();
                }
            }
            Kind::IncludeDirective { filespec, program } => {
                if self.open(id, "Include") {
                    self.node(*filespec);
                    self.opt(*program);
                    self.close();
                }
            }
            Kind::UseDirective { attrs, expr, .. } => {
                if self.open(id, "Use") {
                    self.opt(*attrs);
                    self.node(*expr);
                    self.close();
                }
            }
            Kind::Pragma { .. } | Kind::UsePragma { .. } => {
                if self.open(id, "?Pragma") {
                    self.close();
                }
            }
            Kind::Program { statements, .. } => {
                if self.open(id, "Program") {
                    self.node(*statements);
                    self.close();
                }
            }
            // Only built by AbcParser, never by the parser.
            Kind::BinaryProgram { statements } => {
                if self.open(id, "BinaryProgram") {
                    self.node(*statements);
                    self.close();
                }
            }
            Kind::Import { program, .. } => {
                if self.open(id, "Import") {
                    self.node(*program);
                    self.close();
                }
            }
        }
    }
}

/// Dump the tree under `root` in the comparison harness's format.
pub fn dump(ast: &Ast, root: NodeId) -> String {
    let mut d = Dumper { ast, out: String::new(), seen: HashMap::new() };
    d.node(root);
    d.out.trim().to_string()
}
