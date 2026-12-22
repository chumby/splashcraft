//! The syntax tree, mirroring ASC's node classes.
//!
//! ASC's tree is an object graph rather than a tree: a package definition appears at both ends of
//! its statement list, an include directive brackets the included statements, the empty
//! statement is a shared singleton, and metadata nodes point at the definitions they annotate.
//! The later passes (ported from ASC) depend on that sharing. So nodes live in an arena
//! ([`Ast`]) and refer to each other by [`NodeId`]; the same id may appear in several places.

use crate::diag::{Abort, PR};
use crate::token::T;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

/// A string as UTF-16 code units, like a Java `String`. String literals can hold unpaired
/// surrogates (`"\uD83D"`), which a Rust `String` cannot.
#[derive(Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JStr(pub Vec<u16>);

impl JStr {
    pub fn units(&self) -> &[u16] {
        &self.0
    }

    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(&self.0)
    }
}

impl From<&str> for JStr {
    fn from(s: &str) -> JStr {
        JStr(s.encode_utf16().collect())
    }
}

impl std::fmt::Debug for JStr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_string_lossy())
    }
}

/// The type a synthetic register or coercion node carries (ASC passes `cx.noType()` or
/// `cx.intType()` here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthType {
    /// `*`
    Any,
    Int,
}

/// What kind of selector a member expression applies (ASC's `SelectorNode` subclasses).
#[derive(Clone, Debug, PartialEq)]
pub enum SelKind {
    Get,
    Set {
        args: Option<NodeId>,
        is_constinit: bool,
    },
    Call {
        args: Option<NodeId>,
        is_new: bool,
        void_result: bool,
    },
    ApplyType {
        type_args: Option<NodeId>,
    },
    Delete {
        op: T,
    },
    Increment {
        op: T,
        is_postfix: bool,
    },
    /// Internal operations like `[[ToXMLString]]`, `[[NextName]]`.
    Invoke {
        name: &'static str,
        args: Option<NodeId>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    pub kind: SelKind,
    pub expr: Option<NodeId>,
    /// `DOT`, `LEFTBRACKET` (indexed), `DOUBLEDOT` (descendants) or `EMPTY` (no base).
    pub mode: T,
    pub rvalue: bool,
    pub attr: bool,
    pub is_package: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FunctionCommon {
    pub identifier: NodeId,
    pub internal_name: String,
    pub signature: NodeId,
    pub body: Option<NodeId>,
    pub user_body: bool,
    /// ASC `METHOD_Arguments` (1) / `METHOD_Needrest` (4), or 0.
    pub needs_arguments: u32,
    pub is_function_definition: bool,
    /// The `default xml namespace` statement in effect where the function was defined, unless
    /// the function sets its own.
    pub default_dxns: Option<NodeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    // ---- identifiers
    Identifier {
        name: String,
        attr: bool,
        any: bool,
        orig_type_token: Option<T>,
    },
    QualifiedIdentifier {
        qualifier: Option<NodeId>,
        name: String,
        attr: bool,
        any: bool,
        is_config_name: bool,
    },
    /// `ns::[expr]` and `@[expr]`.
    QualifiedExpression {
        qualifier: Option<NodeId>,
        expr: NodeId,
        attr: bool,
    },

    // ---- expressions
    MemberExpression {
        base: Option<NodeId>,
        selector: NodeId,
    },
    Selector(Selector),
    ArgumentList {
        items: Vec<NodeId>,
        is_bracket_selector: bool,
    },
    List {
        items: Vec<NodeId>,
    },
    Binary {
        op: T,
        lhs: NodeId,
        rhs: NodeId,
    },
    Unary {
        op: T,
        expr: NodeId,
    },
    Conditional {
        cond: NodeId,
        then: NodeId,
        els: NodeId,
    },
    LiteralNull,
    LiteralBoolean(bool),
    LiteralNumber(String),
    LiteralString {
        value: JStr,
        single_quoted: bool,
    },
    LiteralRegExp(JStr),
    LiteralArray {
        elements: Option<NodeId>,
    },
    LiteralObject {
        fields: Option<NodeId>,
    },
    LiteralField {
        name: NodeId,
        value: NodeId,
    },
    LiteralXml {
        list: NodeId,
        is_xmllist: bool,
    },
    LiteralVector {
        vector_type: NodeId,
        elements: Option<NodeId>,
    },
    EmptyElement,
    This,
    Super {
        expr: Option<NodeId>,
    },
    RestExpression {
        expr: NodeId,
    },
    TypeExpression {
        expr: NodeId,
        nullable: bool,
        explicit: bool,
    },
    FunctionCommon(Box<FunctionCommon>),
    // synthetic (for-in and filter desugaring)
    Register,
    LoadRegister {
        reg: NodeId,
        ty: SynthType,
    },
    StoreRegister {
        reg: NodeId,
        expr: NodeId,
        ty: SynthType,
    },
    HasNext {
        obj: NodeId,
        index: NodeId,
    },
    Coerce {
        expr: NodeId,
        expected: SynthType,
        explicit: bool,
    },
    Error {
        code: u32,
        arg: String,
    },

    // ---- statements
    StatementList {
        items: Vec<NodeId>,
        config_attrs: Option<NodeId>,
        has_pragma: bool,
        is_loop: bool,
        was_empty: bool,
    },
    ExpressionStatement {
        expr: NodeId,
        is_var_stmt: bool,
    },
    EmptyStatement,
    If {
        cond: NodeId,
        then: Option<NodeId>,
        els: Option<NodeId>,
    },
    Switch {
        expr: NodeId,
        statements: Option<NodeId>,
    },
    CaseLabel {
        label: Option<NodeId>,
    },
    Do {
        stmt: Option<NodeId>,
        expr: NodeId,
    },
    While {
        expr: NodeId,
        stmt: Option<NodeId>,
    },
    For {
        init: Option<NodeId>,
        test: Option<NodeId>,
        incr: Option<NodeId>,
        stmt: Option<NodeId>,
        is_forin: bool,
    },
    With {
        expr: NodeId,
        stmt: Option<NodeId>,
    },
    Continue {
        id: Option<NodeId>,
    },
    Break {
        id: Option<NodeId>,
    },
    Return {
        expr: Option<NodeId>,
        synthetic: bool,
    },
    Throw {
        expr: Option<NodeId>,
    },
    Try {
        tryblock: NodeId,
        catchlist: Option<NodeId>,
        finallyblock: Option<NodeId>,
    },
    CatchClause {
        parameter: Option<NodeId>,
        statements: Option<NodeId>,
    },
    FinallyClause {
        statements: NodeId,
        default_catch: NodeId,
    },
    Labeled {
        label: NodeId,
        is_loop: bool,
        statement: NodeId,
    },
    SuperStatement {
        call: NodeId,
    },
    DefaultXmlNamespace {
        expr: NodeId,
    },
    MetaData {
        data: NodeId,
        def: Option<NodeId>,
    },
    DocComment {
        data: NodeId,
        def: Option<NodeId>,
        meta: Option<NodeId>,
        is_default: bool,
    },

    // ---- definitions (ASC DefinitionNode subclasses; `pkg` is the enclosing package)
    AttributeList {
        items: Vec<NodeId>,
    },
    VariableDefinition {
        attrs: Option<NodeId>,
        kind: T,
        list: NodeId,
        pkg: Option<NodeId>,
    },
    VariableBinding {
        attrs: Option<NodeId>,
        kind: T,
        variable: NodeId,
        initializer: Option<NodeId>,
        pkg: Option<NodeId>,
    },
    TypedIdentifier {
        identifier: NodeId,
        ty: Option<NodeId>,
        no_anno: bool,
    },
    /// `binary`: a `BinaryFunctionDefinitionNode` built by AbcParser from imported ABC.
    FunctionDefinition {
        attrs: Option<NodeId>,
        name: NodeId,
        fexpr: NodeId,
        pkg: Option<NodeId>,
        binary: bool,
    },
    FunctionName {
        kind: T,
        identifier: NodeId,
    },
    FunctionSignature {
        parameter: Option<NodeId>,
        result: Option<NodeId>,
        inits: Option<NodeId>,
        no_anno: bool,
        void_anno: bool,
        is_ctor: bool,
    },
    ParameterList {
        items: Vec<NodeId>,
    },
    Parameter {
        kind: T,
        identifier: NodeId,
        ty: Option<NodeId>,
        init: Option<NodeId>,
        no_anno: bool,
        is_rest: bool,
    },
    ClassDefinition {
        attrs: Option<NodeId>,
        name: NodeId,
        baseclass: Option<NodeId>,
        interfaces: Option<NodeId>,
        /// `None` for an interface with an empty body (ASC keeps null there).
        statements: Option<NodeId>,
        pkg: Option<NodeId>,
        is_interface: bool,
        is_default_nullable: bool,
        /// Classes and interfaces defined inside this one (ASC `clsdefs`).
        clsdefs: Vec<NodeId>,
        /// A `BinaryClassDefNode` / `BinaryInterfaceDefinitionNode` built by AbcParser.
        binary: bool,
    },
    NamespaceDefinition {
        attrs: Option<NodeId>,
        name: NodeId,
        value: Option<NodeId>,
        pkg: Option<NodeId>,
        is_config: bool,
    },
    PackageDefinition {
        attrs: Option<NodeId>,
        name: NodeId,
        statements: Option<NodeId>,
    },
    PackageName {
        url: Option<NodeId>,
        id: Option<NodeId>,
    },
    PackageIdentifiers {
        list: Vec<NodeId>,
        is_definition: bool,
    },
    ImportDirective {
        attrs: Option<NodeId>,
        name: NodeId,
        pkg: Option<NodeId>,
        pkg_node: Option<NodeId>,
    },
    IncludeDirective {
        filespec: NodeId,
        program: Option<NodeId>,
    },
    UseDirective {
        attrs: Option<NodeId>,
        expr: NodeId,
        pkg: Option<NodeId>,
    },
    Pragma {
        list: Option<NodeId>,
    },
    UsePragma {
        id: NodeId,
        argument: Option<NodeId>,
    },

    Program {
        statements: NodeId,
        pkgdefs: Vec<NodeId>,
        has_unnamed_package: bool,
    },
    /// ASC `BinaryProgramNode`: the definitions AbcParser builds from one imported ABC file.
    BinaryProgram {
        statements: NodeId,
    },
    /// ASC `ImportNode` (an imported program; not the `import` directive).
    Import {
        filespec: NodeId,
        program: NodeId,
    },

    /// A Java `null` stored in a statement list. ASC appends these for empty blocks in some
    /// places (`for (k in o) {}`, `case 1: {}`), and later passes skip them.
    Null,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pos: u32,
    pub kind: Kind,
}

/// An included file: ASC parses it with its own `Context`, which later passes report errors
/// against.
#[derive(Clone, Debug)]
pub struct IncludeInfo {
    pub directive: NodeId,
    /// The resolved path (the error origin).
    pub origin: String,
    pub text: Vec<u16>,
    /// Nodes created while parsing the included file: `first..last`.
    pub first: u32,
    pub last: u32,
    /// `Context.setQualifiedOrigin` (legacy 5.5's frame scripts: `pkg.Class::frame1`), the debug
    /// file name of functions in this unit.
    pub qualified_origin: Option<String>,
    /// Nodes built outside `first..last` that belong to this unit's context (functions a later
    /// pass builds for it).
    pub extra: Vec<NodeId>,
}

/// The node arena for one compile unit.
#[derive(Clone, Debug, Default)]
pub struct Ast {
    /// Included files, innermost first.
    pub includes: Vec<IncludeInfo>,
    pub nodes: Vec<Node>,
    /// Metadata attached to definitions (ASC `DefinitionNode.metaData`).
    pub metadata: std::collections::HashMap<NodeId, Vec<NodeId>>,
    /// Identifiers of the `use namespace AS3` directives ASC inserts, which come pre-bound to
    /// the AS3 namespace rather than being looked up.
    pub as3_identifiers: std::collections::HashSet<NodeId>,
    empty_statement: Option<NodeId>,
}

/// ASC packs the position into 26 bits of a flags word and clamps negatives to 0.
fn clamp_pos(p: i32) -> u32 {
    if p < 0 { 0 } else { (p as u32) & 0x3ff_ffff }
}

impl Ast {
    pub fn new() -> Ast {
        Ast::default()
    }

    pub fn add(&mut self, kind: Kind, pos: i32) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node { pos: clamp_pos(pos), kind });
        id
    }

    pub fn kind(&self, id: NodeId) -> &Kind {
        &self.nodes[id.0 as usize].kind
    }

    pub fn kind_mut(&mut self, id: NodeId) -> &mut Kind {
        &mut self.nodes[id.0 as usize].kind
    }

    /// The shared empty statement (ASC `EmptyStatementNode.getInstance()`).
    pub fn empty_statement(&mut self) -> NodeId {
        match self.empty_statement {
            Some(id) => id,
            None => {
                let id = self.add(Kind::EmptyStatement, 0);
                self.empty_statement = Some(id);
                id
            }
        }
    }

    pub fn set_pos(&mut self, id: NodeId, p: i32) {
        self.nodes[id.0 as usize].pos = clamp_pos(p);
    }

    /// ASC `Node.pos()`: list-like nodes report the position of their last item.
    pub fn pos(&self, id: NodeId) -> u32 {
        match self.kind(id) {
            Kind::List { items } | Kind::AttributeList { items } | Kind::ArgumentList { items, .. } => {
                items.last().map(|&i| self.pos(i)).unwrap_or(0)
            }
            Kind::PackageIdentifiers { list, .. } => list.last().map(|&i| self.pos(i)).unwrap_or(0),
            _ => self.nodes[id.0 as usize].pos,
        }
    }

    /// The stored position, ignoring the list-node override.
    pub fn raw_pos(&self, id: NodeId) -> u32 {
        self.nodes[id.0 as usize].pos
    }

    /// ASC `setPositionNonterminal(expr, pos)`.
    pub fn set_pos_nonterminal(&mut self, id: NodeId, expr: Option<NodeId>, pos: i32) {
        let p = if pos >= 0 {
            pos
        } else if let Some(e) = expr {
            self.pos(e) as i32
        } else {
            0
        };
        self.set_pos(id, p);
    }

    pub fn selector(&self, id: NodeId) -> Option<&Selector> {
        match self.kind(id) {
            Kind::Selector(s) => Some(s),
            _ => None,
        }
    }

    pub fn selector_mut(&mut self, id: NodeId) -> Option<&mut Selector> {
        match self.kind_mut(id) {
            Kind::Selector(s) => Some(s),
            _ => None,
        }
    }

    pub fn list_items(&self, id: NodeId) -> &[NodeId] {
        match self.kind(id) {
            Kind::List { items }
            | Kind::AttributeList { items }
            | Kind::ArgumentList { items, .. }
            | Kind::StatementList { items, .. }
            | Kind::ParameterList { items } => items,
            _ => &[],
        }
    }

    pub fn list_items_mut(&mut self, id: NodeId) -> Option<&mut Vec<NodeId>> {
        match self.kind_mut(id) {
            Kind::List { items }
            | Kind::AttributeList { items }
            | Kind::ArgumentList { items, .. }
            | Kind::StatementList { items, .. }
            | Kind::ParameterList { items } => Some(items),
            _ => None,
        }
    }

    pub fn ident_name(&self, id: NodeId) -> Option<&str> {
        match self.kind(id) {
            Kind::Identifier { name, .. } | Kind::QualifiedIdentifier { name, .. } => Some(name),
            Kind::QualifiedExpression { .. } => Some(""),
            _ => None,
        }
    }

    // ---- ASC Node predicates

    pub fn is_identifier(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::Identifier { .. } | Kind::QualifiedIdentifier { .. } | Kind::QualifiedExpression { .. })
    }

    pub fn is_member_expression(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::MemberExpression { .. })
    }

    pub fn is_list(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::List { .. })
    }

    pub fn is_statement_list(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::StatementList { .. })
    }

    pub fn is_get_expression(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::Selector(Selector { kind: SelKind::Get, .. }))
    }

    pub fn is_call_expression(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::Selector(Selector { kind: SelKind::Call { .. }, .. }))
    }

    pub fn is_labeled_statement(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::Labeled { .. })
    }

    pub fn is_literal_number(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::LiteralNumber(_))
    }

    pub fn is_metadata(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::MetaData { .. } | Kind::DocComment { .. })
    }

    /// ASC `instanceof DefinitionNode`.
    pub fn is_definition_node(&self, id: NodeId) -> bool {
        matches!(
            self.kind(id),
            Kind::VariableDefinition { .. }
                | Kind::FunctionDefinition { .. }
                | Kind::ClassDefinition { .. }
                | Kind::NamespaceDefinition { .. }
                | Kind::PackageDefinition { .. }
                | Kind::ImportDirective { .. }
                | Kind::IncludeDirective { .. }
                | Kind::UseDirective { .. }
        )
    }

    /// ASC `Node.isDefinition()`.
    pub fn is_definition(&self, id: NodeId) -> bool {
        match self.kind(id) {
            Kind::PackageDefinition { .. } => false,
            Kind::For { init, .. } => init.map(|i| self.is_definition(i)).unwrap_or(false),
            Kind::PackageIdentifiers { is_definition, .. } => *is_definition,
            _ => self.is_definition_node(id),
        }
    }

    pub fn is_indexed_member_expression(&self, id: NodeId) -> bool {
        match self.kind(id) {
            Kind::MemberExpression { selector, .. } => self.selector(*selector).map(|s| s.mode == T::LeftBracket).unwrap_or(false),
            _ => false,
        }
    }

    /// ASC `isAttribute()`. `None` where ASC would throw (null dereference).
    pub fn is_attribute(&self, id: NodeId) -> bool {
        match self.kind(id) {
            Kind::Identifier { .. } | Kind::QualifiedIdentifier { .. } | Kind::QualifiedExpression { .. } => true,
            Kind::Selector(Selector { kind: SelKind::Get, .. }) => true,
            Kind::MemberExpression { selector, .. } => self.is_attribute(*selector),
            Kind::List { items } => items.iter().all(|&i| self.is_attribute(i)),
            Kind::ExpressionStatement { expr, .. } => self.is_attribute(*expr),
            // ASC's AttributeListNode.isAttribute is inverted (false if any item is one).
            Kind::AttributeList { items } => !items.iter().any(|&i| self.is_attribute(i)),
            _ => false,
        }
    }

    /// ASC `isLabel()`.
    pub fn is_label(&self, id: NodeId) -> bool {
        match self.kind(id) {
            Kind::MemberExpression { base: None, selector } => match self.selector(*selector) {
                Some(Selector { kind: SelKind::Get, expr, .. }) => {
                    expr.map(|e| !matches!(self.kind(e), Kind::QualifiedIdentifier { .. } | Kind::QualifiedExpression { .. })).unwrap_or(true)
                }
                _ => false,
            },
            Kind::List { items } | Kind::AttributeList { items } => items.len() == 1 && self.is_label(items[0]),
            _ => false,
        }
    }

    /// ASC `hasAttribute(name)`. `Err(Abort)` where ASC throws (a GetExpression whose expression
    /// is not an identifier, which ASC casts).
    pub fn has_attribute(&self, id: NodeId, name: &str) -> PR<bool> {
        Ok(match self.kind(id) {
            Kind::Identifier { name: n, .. } | Kind::QualifiedIdentifier { name: n, .. } => n == name,
            Kind::QualifiedExpression { .. } => name.is_empty(),
            Kind::Selector(Selector { kind: SelKind::Get, expr, .. }) => match expr {
                Some(e) if self.is_identifier(*e) => self.has_attribute(*e, name)?,
                _ => return Err(Abort),
            },
            Kind::MemberExpression { base: None, selector } => self.has_attribute(*selector, name)?,
            Kind::List { items } | Kind::AttributeList { items } => {
                for &i in items {
                    if self.has_attribute(i, name)? {
                        return Ok(true);
                    }
                }
                false
            }
            Kind::TypeExpression { expr, .. } => self.has_attribute(*expr, name)?,
            Kind::VariableDefinition { attrs: Some(a), .. } => self.has_attribute(*a, name)?,
            _ => false,
        })
    }

    /// ASC `isConfigurationName()`. `Err(Abort)` where ASC dereferences a missing selector
    /// expression (`a[]`).
    pub fn is_configuration_name(&self, id: NodeId) -> PR<bool> {
        Ok(match self.kind(id) {
            Kind::QualifiedIdentifier { is_config_name, .. } => *is_config_name,
            Kind::Selector(Selector { kind: SelKind::Get, expr, .. }) => match expr {
                Some(e) => self.is_configuration_name(*e)?,
                None => return Err(Abort),
            },
            Kind::MemberExpression { selector, .. } => self.is_configuration_name(*selector)?,
            Kind::List { items } => items.len() == 1 && self.is_configuration_name(items[0])?,
            Kind::ExpressionStatement { expr, .. } => self.is_configuration_name(*expr)?,
            _ => false,
        })
    }

    /// ASC `hasSideEffect()`.
    pub fn has_side_effect(&self, id: NodeId) -> bool {
        match self.kind(id) {
            Kind::ArgumentList { items, .. } => items.iter().any(|&i| self.has_side_effect(i)),
            Kind::MemberExpression { selector, .. } => self.has_side_effect(*selector),
            Kind::Selector(Selector { kind: SelKind::Set { .. } | SelKind::Increment { .. }, .. }) => true,
            Kind::TypeExpression { expr, .. } => self.has_side_effect(*expr),
            _ => false,
        }
    }
}
