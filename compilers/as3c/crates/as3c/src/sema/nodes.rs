//! Data ASC keeps in node fields during semantic analysis (`node.ref`, `cframe`, the
//! attribute flags, …), stored beside the syntax tree, and the node constructors semantic
//! analysis needs (ASC's `NodeFactory` as used by AbcParser and FlowAnalyzer).

use std::collections::HashMap;

use super::cx::Cx;
use super::intern::Sym;
use super::world::*;
use as3c_syntax::ast::*;
use as3c_syntax::token::T;

/// Fields of `ClassDefinitionNode` that semantics sets.
#[derive(Clone, Debug, Default)]
pub struct ClassData {
    pub baseref: Option<RefId>,
    pub cframe: Option<ObjId>,
    pub iframe: Option<ObjId>,
    pub debug_name: Option<String>,
    pub package_name: Option<Sym>,
    pub owns_cframe: bool,
    pub needs_init: bool,
    pub needs_prototype_ns: bool,
    pub instanceinits: Vec<NodeId>,
    pub fexprs: Vec<NodeId>,
    pub deferred_subclasses: Vec<NodeId>,
    pub init: Option<NodeId>,
    pub var_count: i32,
    pub temp_count: i32,
    pub is_dynamic: i32,
    pub version: i32,
    pub private_namespace: Option<ObjId>,
    pub default_namespace: Option<ObjId>,
    pub public_namespace: Option<ObjId>,
    pub protected_namespace: Option<ObjId>,
    pub static_protected_namespace: Option<ObjId>,
    pub state: i32,
}

/// Fields of `AttributeListNode`.
#[derive(Clone, Debug, Default)]
pub struct AttrData {
    pub has_intrinsic: bool,
    pub has_static: bool,
    pub has_final: bool,
    pub has_virtual: bool,
    pub has_override: bool,
    pub has_dynamic: bool,
    pub has_native: bool,
    pub has_private: bool,
    pub has_protected: bool,
    pub has_public: bool,
    pub has_internal: bool,
    pub has_const: bool,
    pub has_false: bool,
    pub has_prototype: bool,
    /// `compileDefinition` once a configuration attribute decided it (ASC's default is true).
    pub compile_definition_set: Option<bool>,
    pub namespaces: Vec<ObjId>,
    pub namespace_ids: Vec<String>,
    pub user_namespace: Option<ObjId>,
}

/// Fields of `ProgramNode` / `BinaryProgramNode`.
#[derive(Clone, Debug, Default)]
pub struct ProgramData {
    pub frame: Option<ObjId>,
    pub import_frame: Option<ObjId>,
    pub clsdefs: Vec<NodeId>,
    pub fexprs: Vec<NodeId>,
    /// ASC's `ProgramNode.*_unresolved` sets. FlowAnalyzer fills them (its stacks alias them
    /// in ASC); the batch driver reads and clears them between the two FlowAnalyzer passes.
    pub ce_unresolved: Vec<RefId>,
    pub package_unresolved: Vec<RefId>,
    pub import_def_unresolved: Vec<RefId>,
    pub ns_unresolved: Vec<RefId>,
    pub fa_unresolved: Vec<RefId>,
    pub body_unresolved: Vec<RefId>,
    pub rt_unresolved: Vec<RefId>,
    pub default_namespace: Option<ObjId>,
    pub public_namespace: Option<ObjId>,
    pub state: i32,
    pub temp_count: i32,
    pub var_count: i32,
    pub imports: Vec<NodeId>,
    pub toplevel_definitions: Vec<QName>,
}

/// Everything semantics keeps per node. Most nodes use one or two fields.
#[derive(Clone, Debug, Default)]
pub struct NodeData {
    /// `ref` (identifiers, member expressions, selectors, bindings, functions, classes, …).
    pub r: Option<RefId>,
    pub typeref: Option<RefId>,
    /// The `Context` the node belongs to (`node.cx`).
    pub cx: Option<usize>,
    /// `LiteralNumberNode.numericValue` (set by ConfigurationEvaluator and ConstantEvaluator).
    pub numeric_value: Option<super::numbers::NumberConstant>,
    /// `ListNode.values` (ASC adds nulls too).
    pub values: Vec<Option<Value>>,
    /// `FunctionCommonNode.kind` / `FunctionDefinitionNode` kind token.
    pub fun_kind: Option<i32>,
    pub class: Option<Box<ClassData>>,
    pub attrs: Option<Box<AttrData>>,
    pub program: Option<Box<ProgramData>>,
    /// Metadata nodes attached to a definition (`DefinitionNode.metaData`).
    pub metadata_nodes: Vec<NodeId>,
    /// `MetaDataNode` contents (id and values) and the definition it annotates.
    pub metadata: Option<MetaData>,
    /// MetaDataEvaluator has read the node (ASC sets `node.data = null`).
    pub metadata_parsed: bool,
    pub metadata_def: Option<NodeId>,
    /// The `void_result` field (literals, operators, calls, sets, …).
    pub void_result: bool,
    /// `SelectorNode`'s `VOID_RESULT_Flag` (`isVoidResult()` of a selector).
    pub void_flag: bool,
}

#[derive(Debug, Default)]
pub struct Nodes {
    data: HashMap<NodeId, NodeData>,
}

impl Nodes {
    pub fn get(&self, n: NodeId) -> Option<&NodeData> {
        self.data.get(&n)
    }

    pub fn d(&mut self, n: NodeId) -> &mut NodeData {
        self.data.entry(n).or_default()
    }

    pub fn r(&self, n: NodeId) -> Option<RefId> {
        self.data.get(&n).and_then(|d| d.r)
    }

    pub fn class(&mut self, n: NodeId) -> &mut ClassData {
        self.d(n).class.get_or_insert_with(Default::default)
    }

    pub fn class_ref(&self, n: NodeId) -> Option<&ClassData> {
        self.data.get(&n).and_then(|d| d.class.as_deref())
    }

    pub fn attrs(&mut self, n: NodeId) -> &mut AttrData {
        self.d(n).attrs.get_or_insert_with(Default::default)
    }

    pub fn program(&mut self, n: NodeId) -> &mut ProgramData {
        self.d(n).program.get_or_insert_with(Default::default)
    }
}

/// The node constructors semantics uses, on the shared syntax tree. Positions of nodes made
/// for imported ABC do not matter (their context has no input, so errors there report line
/// -1), so they use 0 like ASC's `-1` default after clamping.
#[derive(Debug)]
pub struct Nf<'a> {
    pub ast: &'a mut Ast,
    pub fun_names: &'a mut HashMap<String, u32>,
}

impl Nf<'_> {
    pub fn identifier(&mut self, name: &str) -> NodeId {
        self.ast.add(Kind::Identifier { name: name.to_string(), attr: false, any: name == "*", orig_type_token: None }, 0)
    }

    pub fn qualified_identifier(&mut self, qualifier: Option<NodeId>, name: &str, pos: i32) -> NodeId {
        self.ast.add(Kind::QualifiedIdentifier { qualifier, name: name.to_string(), attr: false, any: name == "*", is_config_name: false }, pos)
    }

    pub fn literal_string(&mut self, value: &[u16]) -> NodeId {
        self.ast.add(Kind::LiteralString { value: JStr(value.to_vec()), single_quoted: false }, 0)
    }

    pub fn literal_number(&mut self, value: &str) -> NodeId {
        self.ast.add(Kind::LiteralNumber(value.to_string()), 0)
    }

    pub fn literal_boolean(&mut self, v: bool) -> NodeId {
        self.ast.add(Kind::LiteralBoolean(v), 0)
    }

    pub fn literal_null(&mut self) -> NodeId {
        self.ast.add(Kind::LiteralNull, 0)
    }

    /// `unaryExpression(VOID_TOKEN, expr)` (no delete rewriting needed).
    pub fn unary(&mut self, op: T, expr: NodeId) -> NodeId {
        let id = self.ast.add(Kind::Unary { op, expr }, 0);
        self.ast.set_pos_nonterminal(id, Some(expr), -1);
        id
    }

    pub fn get_expression(&mut self, expr: NodeId) -> NodeId {
        let id = self
            .ast
            .add(Kind::Selector(Selector { kind: SelKind::Get, expr: Some(expr), mode: T::Dot, rvalue: false, attr: false, is_package: false }), 0);
        self.ast.set_pos_nonterminal(id, Some(expr), -1);
        id
    }

    pub fn member_expression(&mut self, base: Option<NodeId>, selector: NodeId) -> NodeId {
        let id = self.ast.add(Kind::MemberExpression { base, selector }, 0);
        self.ast.set_pos_nonterminal(id, Some(selector), -1);
        id
    }

    /// `applyTypeExpr(identifier, list, -1)` on a bare identifier: ASC makes a
    /// member expression whose selector applies the type arguments.
    pub fn apply_type_on_identifier(&mut self, ident: NodeId, list: NodeId) -> NodeId {
        let sel = self.ast.add(
            Kind::Selector(Selector {
                kind: SelKind::ApplyType { type_args: Some(list) },
                expr: Some(ident),
                mode: T::Dot,
                rvalue: false,
                attr: false,
                is_package: false,
            }),
            0,
        );
        self.ast.set_pos_nonterminal(sel, Some(ident), -1);
        sel
    }

    pub fn list(&mut self, list: Option<NodeId>, item: NodeId) -> NodeId {
        match list {
            Some(l) => {
                self.ast.list_items_mut(l).unwrap().push(item);
                l
            }
            None => {
                let id = self.ast.add(Kind::List { items: vec![item] }, 0);
                self.ast.set_pos_nonterminal(id, Some(item), -1);
                id
            }
        }
    }

    pub fn statement_list_empty(&mut self) -> NodeId {
        self.ast.add(Kind::StatementList { items: Vec::new(), config_attrs: None, has_pragma: false, is_loop: false, was_empty: false }, 0)
    }

    pub fn statement_list(&mut self, item: NodeId) -> NodeId {
        let id = self.ast.add(Kind::StatementList { items: vec![item], config_attrs: None, has_pragma: false, is_loop: false, was_empty: false }, 0);
        self.ast.set_pos_nonterminal(id, Some(item), -1);
        id
    }

    pub fn attribute_list(&mut self, item: NodeId) -> NodeId {
        let p = self.ast.pos(item) as i32;
        let id = self.ast.add(Kind::AttributeList { items: vec![item] }, p);
        self.ast.set_pos_nonterminal(id, Some(item), -1);
        id
    }

    pub fn typed_identifier(&mut self, identifier: NodeId, ty: Option<NodeId>) -> NodeId {
        let id = self.ast.add(Kind::TypedIdentifier { identifier, ty, no_anno: false }, 0);
        self.ast.set_pos_nonterminal(id, Some(identifier), -1);
        id
    }

    /// `variableBinding(attrs, kind, typedIdentifier, init)`: the identifier is qualified by
    /// the attributes.
    pub fn variable_binding(&mut self, attrs: Option<NodeId>, kind: T, typed: NodeId, init: Option<NodeId>) -> NodeId {
        let ident = match self.ast.kind(typed) {
            Kind::TypedIdentifier { identifier, .. } => *identifier,
            _ => typed,
        };
        let name = self.ast.ident_name(ident).unwrap_or("").to_string();
        let p = self.ast.pos(ident) as i32;
        let q = self.qualified_identifier(attrs, &name, p);
        if let Kind::TypedIdentifier { identifier, .. } = self.ast.kind_mut(typed) {
            *identifier = q;
        }
        let node = self.ast.add(Kind::VariableBinding { attrs, kind, variable: typed, initializer: init, pkg: None }, 0);
        self.ast.set_pos_nonterminal(node, Some(typed), -1);
        node
    }

    pub fn variable_definition(&mut self, attrs: Option<NodeId>, kind: T, list: NodeId) -> NodeId {
        let p = self.ast.pos(list) as i32;
        let id = self.ast.add(Kind::VariableDefinition { attrs, kind, list, pkg: None }, p);
        self.ast.set_pos_nonterminal(id, Some(list), -1);
        id
    }

    pub fn namespace_definition(&mut self, attrs: Option<NodeId>, name: NodeId, value: Option<NodeId>) -> NodeId {
        let id = self.ast.add(Kind::NamespaceDefinition { attrs, name, value, pkg: None, is_config: false }, 0);
        self.ast.set_pos_nonterminal(id, Some(name), -1);
        id
    }

    pub fn parameter(&mut self, identifier: NodeId, ty: Option<NodeId>, init: Option<NodeId>, is_rest: bool) -> NodeId {
        let id = self.ast.add(Kind::Parameter { kind: T::Var, identifier, ty, init, no_anno: false, is_rest }, 0);
        self.ast.set_pos_nonterminal(id, Some(identifier), -1);
        id
    }

    pub fn parameter_list(&mut self, list: Option<NodeId>, item: NodeId) -> NodeId {
        match list {
            Some(l) => {
                self.ast.list_items_mut(l).unwrap().push(item);
                l
            }
            None => {
                let id = self.ast.add(Kind::ParameterList { items: vec![item] }, 0);
                self.ast.set_pos_nonterminal(id, Some(item), -1);
                id
            }
        }
    }

    pub fn function_signature(&mut self, parameter: Option<NodeId>, result: Option<NodeId>) -> NodeId {
        self.ast.add(Kind::FunctionSignature { parameter, result, inits: None, no_anno: false, void_anno: false, is_ctor: false }, 0)
    }

    /// `functionCommon(cx, identifier, signature, null)` in a context without input (no
    /// synthetic return, no body).
    pub fn function_common_imported(&mut self, identifier: NodeId, signature: NodeId) -> NodeId {
        let name = self.ast.ident_name(identifier).unwrap_or("").to_string();
        let num = self.fun_names.entry(name.clone()).or_insert(0);
        let internal_name = format!("{name}${num}");
        *num += 1;
        let fc = FunctionCommon {
            identifier,
            internal_name,
            signature,
            body: None,
            user_body: false,
            needs_arguments: 0,
            is_function_definition: false,
            default_dxns: None,
        };
        let id = self.ast.add(Kind::FunctionCommon(Box::new(fc)), 0);
        self.ast.set_pos_nonterminal(id, Some(signature), -1);
        id
    }

    pub fn function_name(&mut self, kind: T, identifier: NodeId) -> NodeId {
        let id = self.ast.add(Kind::FunctionName { kind, identifier }, 0);
        self.ast.set_pos_nonterminal(id, Some(identifier), -1);
        id
    }

    /// `binaryFunctionDefinition(cx, attrs, name, fexpr, -1)`.
    pub fn binary_function_definition(&mut self, attrs: Option<NodeId>, name: NodeId, fexpr: NodeId) -> NodeId {
        let Kind::FunctionName { identifier, .. } = *self.ast.kind(name) else { unreachable!() };
        let n = self.ast.ident_name(identifier).unwrap_or("").to_string();
        let p = self.ast.pos(identifier) as i32;
        let q = self.qualified_identifier(attrs, &n, p);
        if let Kind::FunctionName { identifier, .. } = self.ast.kind_mut(name) {
            *identifier = q;
        }
        if let Kind::FunctionCommon(fc) = self.ast.kind_mut(fexpr) {
            fc.identifier = q;
            fc.is_function_definition = true;
        }
        let id = self.ast.add(Kind::FunctionDefinition { attrs, name, fexpr, pkg: None, binary: true }, 0);
        self.ast.set_pos_nonterminal(id, Some(name), -1);
        id
    }

    /// `binaryClassDefinition` / `binaryInterfaceDefinition`.
    pub fn binary_class_definition(&mut self, attrs: Option<NodeId>, ident: NodeId, statements: NodeId, is_interface: bool) -> NodeId {
        let n = self.ast.ident_name(ident).unwrap_or("").to_string();
        let p = self.ast.pos(ident) as i32;
        let name = self.qualified_identifier(attrs, &n, p);
        let id = self.ast.add(
            Kind::ClassDefinition {
                attrs,
                name,
                baseclass: None,
                interfaces: None,
                statements: Some(statements),
                pkg: None,
                is_interface,
                is_default_nullable: true,
                clsdefs: Vec::new(),
                binary: true,
            },
            0,
        );
        self.ast.set_pos_nonterminal(id, Some(name), -1);
        id
    }

    pub fn meta_data(&mut self) -> NodeId {
        // ASC's MetaDataNode(null) for imported metadata; `data` is never read for these.
        let empty = self.ast.add(Kind::LiteralArray { elements: None }, 0);
        self.ast.add(Kind::MetaData { data: empty, def: None }, 0)
    }
}

impl Cx {
    /// `QName` of a type for messages (`TypeValue.name.toString()`).
    pub fn type_display(&mut self, t: ObjId) -> String {
        self.type_name_string(t)
    }
}

/// ASC's `Node.voidResult()`, with each node class's override: marks the nodes whose value is
/// not used.
pub fn void_result(ast: &as3c_syntax::ast::Ast, nodes: &mut Nodes, n: NodeId) {
    use as3c_syntax::ast::{Kind, SelKind, Selector};
    match ast.kind(n) {
        Kind::List { items } => {
            if let Some(&l) = items.last() {
                void_result(ast, nodes, l);
            }
        }
        Kind::ExpressionStatement { expr, .. } | Kind::TypeExpression { expr, .. } => void_result(ast, nodes, *expr),
        Kind::MemberExpression { selector, .. } => void_result(ast, nodes, *selector),
        Kind::Selector(Selector { kind, expr, .. }) => match kind {
            SelKind::Get => {
                nodes.d(n).void_flag = true;
                if let Some(e) = *expr {
                    void_result(ast, nodes, e);
                }
            }
            SelKind::Call { .. } | SelKind::Delete { .. } => nodes.d(n).void_result = true,
            SelKind::Set { .. } | SelKind::Increment { .. } => {
                nodes.d(n).void_result = true;
                if let Some(e) = *expr {
                    void_result(ast, nodes, e);
                }
            }
            _ => nodes.d(n).void_flag = true,
        },
        Kind::Conditional { then, els, .. } => {
            let (t, e) = (*then, *els);
            void_result(ast, nodes, t);
            void_result(ast, nodes, e);
        }
        Kind::Coerce { expr, .. } => {
            let e = *expr;
            nodes.d(n).void_result = true;
            void_result(ast, nodes, e);
        }
        Kind::StatementList { items, .. } => {
            let items = items.clone();
            for &i in &items {
                if !matches!(ast.kind(i), Kind::Null) {
                    void_result(ast, nodes, i);
                }
            }
            if let Some(&l) = items.last()
                && matches!(ast.kind(l), Kind::LoadRegister { .. })
            {
                nodes.d(l).void_result = true;
            }
        }
        Kind::LiteralNumber(_)
        | Kind::LiteralString { .. }
        | Kind::LiteralBoolean(_)
        | Kind::LiteralNull
        | Kind::LiteralRegExp(_)
        | Kind::LiteralArray { .. }
        | Kind::LiteralObject { .. }
        | Kind::LiteralXml { .. }
        | Kind::LiteralVector { .. }
        | Kind::Binary { .. }
        | Kind::Unary { .. }
        | Kind::FunctionCommon(_)
        | Kind::Register
        | Kind::StoreRegister { .. } => nodes.d(n).void_result = true,
        _ => {}
    }
}
