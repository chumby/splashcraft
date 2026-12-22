//! ASC's later passes call `NodeFactory` too (FlowAnalyzer builds initializer statements and
//! default constructors). [`with_factory`] lends the parser's factory functions to them, on
//! the same tree and shared state.

use crate::SharedState;
use crate::ast::{Ast, Kind, NodeId};
use crate::diag::PR;
use crate::factory::FactoryState;
use crate::parser::{ParseOptions, Parser};
use crate::token::T;

/// The NodeFactory functions semantic passes use.
pub struct Factory<'p, 'a>(&'p mut Parser<'a>);

impl std::fmt::Debug for Factory<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Factory")
    }
}

/// Run `f` with a NodeFactory over `ast`. `mark` is the scanner position ASC's factory would
/// see (`cx.input.positionOfMark()`, used for the synthetic `return` of a function body).
pub fn with_factory<R>(ast: &mut Ast, shared: &mut SharedState, mark: i32, f: impl FnOnce(&mut Factory) -> R) -> R {
    let opts = ParseOptions::default();
    let mut p = Parser::new(Vec::new(), "", &opts, shared);
    p.ast = std::mem::take(ast);
    p.set_mark_for_factory(mark);
    let r = f(&mut Factory(&mut p));
    *ast = std::mem::take(&mut p.ast);
    r
}

/// [`with_factory`] continuing a NodeFactory state (ASC's factory is shared by all parsers and
/// passes of a compile): `state` is lent to the factory and updated afterwards.
pub fn with_factory_state<R>(ast: &mut Ast, shared: &mut SharedState, state: &mut FactoryState, mark: i32, f: impl FnOnce(&mut Factory) -> R) -> R {
    let opts = ParseOptions::default();
    let mut p = Parser::new(Vec::new(), "", &opts, shared);
    p.ast = std::mem::take(ast);
    p.f = std::mem::take(state);
    p.set_mark_for_factory(mark);
    let r = f(&mut Factory(&mut p));
    *state = std::mem::take(&mut p.f);
    *ast = std::mem::take(&mut p.ast);
    r
}

impl Factory<'_, '_> {
    /// The NodeFactory state (`current_package`, `pkg_defs`, …).
    pub fn state(&mut self) -> &mut FactoryState {
        &mut self.0.f
    }
    pub fn package_identifiers(&mut self, node: Option<NodeId>, item: NodeId, is_definition: bool) -> NodeId {
        self.0.package_identifiers(node, item, is_definition)
    }
    /// `packageName(PackageIdentifiersNode)`.
    pub fn package_name(&mut self, ids: NodeId) -> NodeId {
        self.0.package_name_ids(ids)
    }
    pub fn start_package(&mut self, name: Option<NodeId>) -> PR<NodeId> {
        self.0.start_package(name)
    }
    pub fn finish_package(&mut self, statements: Option<NodeId>) -> Option<NodeId> {
        self.0.finish_package(statements)
    }
    /// `StartClassDefs()`.
    pub fn start_class_defs(&mut self) {
        self.0.f.clsdefs_sets.push(Vec::new());
    }
    pub fn class_definition(&mut self, attrs: Option<NodeId>, ident: NodeId, baseclass: Option<NodeId>, statements: Option<NodeId>) -> NodeId {
        self.0.class_definition(attrs, ident, baseclass, None, statements, false)
    }
    /// `includeDirective(cx, filespec, program)`.
    pub fn include_directive(&mut self, filespec: NodeId, program: NodeId) -> NodeId {
        let id = self.0.n(Kind::IncludeDirective { filespec, program: Some(program) }, 0);
        self.0.ast.set_pos_nonterminal(id, Some(filespec), -1);
        id
    }
    /// `functionName(kind, identifier)`.
    pub fn function_name(&mut self, kind: T, ident: NodeId) -> NodeId {
        let id = self.0.n(Kind::FunctionName { kind, identifier: ident }, 0);
        self.0.ast.set_pos_nonterminal(id, Some(ident), -1);
        id
    }
    /// `functionSignature(parameter, result, pos)` (no_anno and void_anno false).
    pub fn function_signature(&mut self, parameter: Option<NodeId>, result: Option<NodeId>, pos: i32) -> NodeId {
        self.0.n(Kind::FunctionSignature { parameter, result, inits: None, no_anno: false, void_anno: false, is_ctor: false }, pos.max(0))
    }
    /// `functionDefinition(cx, attrs, name, fexpr)`: qualifies the name with the attributes.
    pub fn function_definition(&mut self, attrs: Option<NodeId>, name: NodeId, fexpr: NodeId) -> NodeId {
        let ident = match self.0.ast.kind(name) {
            Kind::FunctionName { identifier, .. } => *identifier,
            _ => name,
        };
        let q = self.0.def_name(attrs, ident);
        if let Kind::FunctionName { identifier, .. } = self.0.ast.kind_mut(name) {
            *identifier = q;
        }
        if let Kind::FunctionCommon(fc) = self.0.ast.kind_mut(fexpr) {
            fc.identifier = q;
            fc.is_function_definition = true;
        }
        let pkg = self.0.f.current_package;
        let id = self.0.n(Kind::FunctionDefinition { attrs, name, fexpr, pkg, binary: false }, 0);
        self.0.ast.set_pos_nonterminal(id, Some(name), -1);
        id
    }
    /// `typedIdentifier(identifier, type)`: positioned at the type, else the identifier.
    pub fn typed_identifier(&mut self, identifier: NodeId, ty: Option<NodeId>) -> NodeId {
        let p = match ty {
            Some(t) => self.0.ast.pos(t) as i32,
            None => self.0.ast.pos(identifier) as i32,
        };
        let id = self.0.n(Kind::TypedIdentifier { identifier, ty, no_anno: false }, p);
        self.0.ast.set_pos_nonterminal(id, Some(identifier), -1);
        id
    }
    pub fn variable_binding(&mut self, attrs: Option<NodeId>, kind: T, typed: NodeId, init: Option<NodeId>) -> NodeId {
        self.0.variable_binding(attrs, kind, typed, init)
    }
    /// `variableDefinition(attrs, kind, list)`.
    pub fn variable_definition(&mut self, attrs: Option<NodeId>, kind: T, list: NodeId) -> NodeId {
        let pkg = self.0.f.current_package;
        let p = self.0.ast.pos(list) as i32;
        let id = self.0.n(Kind::VariableDefinition { attrs, kind, list, pkg }, p);
        self.0.ast.set_pos_nonterminal(id, Some(list), -1);
        id
    }
    /// `setExpression(GetExpressionNode, args, is_constinit, pos)`.
    pub fn set_expression_from_get(&mut self, get: NodeId, args: NodeId, is_constinit: bool, pos: i32) -> PR<NodeId> {
        self.0.set_expression_from_get(get, args, is_constinit, pos)
    }
    pub fn ast(&mut self) -> &mut Ast {
        &mut self.0.ast
    }
    pub fn assignment_expression(&mut self, lhs: NodeId, op: T, rhs: Option<NodeId>) -> PR<NodeId> {
        self.0.assignment_expression(lhs, op, rhs, -1)
    }
    pub fn expression_statement(&mut self, expr: NodeId) -> NodeId {
        self.0.expression_statement(expr)
    }
    pub fn list(&mut self, list: Option<NodeId>, item: Option<NodeId>) -> NodeId {
        self.0.list(list, item, -1)
    }
    pub fn identifier(&mut self, name: &str, pos: i32) -> NodeId {
        self.0.identifier(name, pos)
    }
    pub fn qualified_identifier(&mut self, qualifier: Option<NodeId>, name: &str, pos: i32) -> NodeId {
        self.0.qualified_identifier(qualifier, name, pos)
    }
    pub fn get_expression(&mut self, expr: NodeId) -> NodeId {
        self.0.get_expression(Some(expr), -1)
    }
    pub fn member_expression(&mut self, base: Option<NodeId>, selector: NodeId) -> NodeId {
        self.0.member_expression(base, selector, -1)
    }
    pub fn argument_list(&mut self, list: Option<NodeId>, item: Option<NodeId>) -> NodeId {
        self.0.argument_list(list, item, -1)
    }
    pub fn attribute_list(&mut self, item: NodeId, list: Option<NodeId>) -> NodeId {
        self.0.attribute_list(item, list)
    }
    pub fn statement_list(&mut self, list: Option<NodeId>, item: Option<NodeId>) -> NodeId {
        self.0.statement_list(list, item)
    }
    pub fn literal_string(&mut self, value: &str, pos: i32) -> NodeId {
        self.0.literal_string(value, pos, false)
    }
    pub fn function_common(&mut self, identifier: Option<NodeId>, signature: NodeId, body: Option<NodeId>, pos: i32) -> NodeId {
        self.0.function_common(identifier, signature, body, pos)
    }
    pub fn empty_statement(&mut self) -> NodeId {
        self.0.ast.empty_statement()
    }
}
