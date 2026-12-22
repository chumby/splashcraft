//! Port of ASC's `NodeFactory`: node construction, including the tree rewrites ASC does while
//! parsing (assignments become set-selectors, calls replace get-selectors, `for-in` and the E4X
//! filter operator are desugared, dotted package names are folded into qualified names).

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::errors::*;
use crate::parser::{Abort, PR, Parser};
use crate::token::T;

/// NodeFactory state that ASC keeps in `ContextStatics`, i.e. shared by every unit parsed in one
/// compile: the internal function-name counters and the set of known package names.
#[derive(Clone, Debug, Default)]
pub struct SharedState {
    pub fun_names: HashMap<String, u32>,
    pub compound_names: HashSet<String>,
}

/// Per-unit NodeFactory state.
#[derive(Debug, Default)]
pub struct FactoryState {
    pub has_arguments: bool,
    pub has_rest: bool,
    pub has_dxns: bool,
    pub has_unnamed_package: bool,
    pub dxns: Option<NodeId>,
    pub current_package: Option<NodeId>,
    pub pkg_names: HashMap<String, NodeId>,
    pub pkg_defs: Vec<NodeId>,
    pub clsdefs_sets: Vec<Vec<NodeId>>,
}

/// METHOD_Arguments / METHOD_Needrest from ASC's ActionBlockConstants.
pub const METHOD_ARGUMENTS: u32 = 0x01;
pub const METHOD_NEEDREST: u32 = 0x04;

impl Parser<'_> {
    pub(crate) fn n(&mut self, kind: Kind, pos: i32) -> NodeId {
        self.ast.add(kind, pos)
    }

    pub(crate) fn identifier(&mut self, name: &str, pos: i32) -> NodeId {
        if name == "arguments" {
            self.f.has_arguments = true;
        }
        self.n(Kind::Identifier { name: name.to_string(), attr: false, any: name == "*", orig_type_token: None }, pos)
    }

    pub(crate) fn qualified_identifier(&mut self, qualifier: Option<NodeId>, name: &str, pos: i32) -> NodeId {
        if name == "arguments" {
            self.f.has_arguments = true;
        }
        self.n(Kind::QualifiedIdentifier { qualifier, name: name.to_string(), attr: false, any: name == "*", is_config_name: false }, pos)
    }

    pub(crate) fn qualified_expression(&mut self, qualifier: Option<NodeId>, expr: NodeId, pos: i32) -> NodeId {
        let id = self.n(Kind::QualifiedExpression { qualifier, expr, attr: false }, self.ast.pos(expr) as i32);
        self.ast.set_pos_nonterminal(id, Some(expr), pos);
        id
    }

    pub(crate) fn set_attr(&mut self, id: NodeId, value: bool) {
        match self.ast.kind_mut(id) {
            Kind::Identifier { attr, .. } | Kind::QualifiedIdentifier { attr, .. } | Kind::QualifiedExpression { attr, .. } => *attr = value,
            Kind::Selector(s) => s.attr = value,
            _ => {}
        }
    }

    pub(crate) fn literal_string(&mut self, value: &str, pos: i32, single_quoted: bool) -> NodeId {
        self.n(Kind::LiteralString { value: JStr::from(value), single_quoted }, pos)
    }

    pub(crate) fn literal_string16(&mut self, value: Vec<u16>, pos: i32, single_quoted: bool) -> NodeId {
        self.n(Kind::LiteralString { value: JStr(value), single_quoted }, pos)
    }

    pub(crate) fn literal_number(&mut self, value: &str, pos: i32) -> NodeId {
        self.n(Kind::LiteralNumber(value.to_string()), pos)
    }

    pub(crate) fn literal_boolean(&mut self, value: bool, pos: i32) -> NodeId {
        self.n(Kind::LiteralBoolean(value), pos)
    }

    pub(crate) fn error_node(&mut self, pos: i32, code: u32) -> NodeId {
        self.n(Kind::Error { code, arg: String::new() }, pos)
    }

    fn selector(&mut self, kind: SelKind, expr: Option<NodeId>, pos: i32) -> NodeId {
        let id = self.n(Kind::Selector(Selector { kind, expr, mode: T::Dot, rvalue: false, attr: false, is_package: false }), 0);
        self.ast.set_pos_nonterminal(id, expr, pos);
        id
    }

    pub(crate) fn get_expression(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        self.selector(SelKind::Get, expr, pos)
    }

    pub(crate) fn set_mode(&mut self, sel: NodeId, mode: T) {
        if let Some(s) = self.ast.selector_mut(sel) {
            s.mode = mode;
        }
    }

    fn get_identifier(&self, sel: NodeId) -> Option<NodeId> {
        let e = self.ast.selector(sel)?.expr?;
        if self.ast.is_identifier(e) { Some(e) } else { None }
    }

    /// ASC `argumentList`: identifiers are wrapped in member expressions.
    pub(crate) fn argument_list(&mut self, list: Option<NodeId>, item: Option<NodeId>, pos: i32) -> NodeId {
        let item = item.map(|i| self.wrap_identifier(i));
        match list {
            Some(l) => {
                if let Some(i) = item {
                    self.ast.list_items_mut(l).unwrap().push(i);
                }
                l
            }
            None => {
                let id = self.n(Kind::ArgumentList { items: item.into_iter().collect(), is_bracket_selector: false }, 0);
                self.ast.set_pos_nonterminal(id, item, pos);
                id
            }
        }
    }

    fn wrap_identifier(&mut self, i: NodeId) -> NodeId {
        if self.ast.is_identifier(i) {
            let g = self.get_expression(Some(i), -1);
            self.member_expression(None, g, -1)
        } else {
            i
        }
    }

    /// ASC `list`.
    pub(crate) fn list(&mut self, list: Option<NodeId>, item: Option<NodeId>, pos: i32) -> NodeId {
        let item = item.map(|i| self.wrap_identifier(i));
        match list {
            Some(l) => {
                if let Some(i) = item {
                    self.ast.list_items_mut(l).unwrap().push(i);
                }
                l
            }
            None => {
                let id = self.n(Kind::List { items: item.into_iter().collect() }, 0);
                self.ast.set_pos_nonterminal(id, item, pos);
                id
            }
        }
    }

    pub(crate) fn attribute_list(&mut self, item: NodeId, list: Option<NodeId>) -> NodeId {
        match list {
            Some(l) => {
                self.ast.list_items_mut(l).unwrap().push(item);
                l
            }
            None => {
                let p = self.ast.pos(item) as i32;
                let id = self.n(Kind::AttributeList { items: vec![item] }, p);
                self.ast.set_pos_nonterminal(id, Some(item), -1);
                id
            }
        }
    }

    pub(crate) fn binary(&mut self, op: T, lhs: NodeId, rhs: NodeId, pos: i32) -> NodeId {
        let id = self.n(Kind::Binary { op, lhs, rhs }, 0);
        self.ast.set_pos_nonterminal(id, Some(lhs), pos);
        id
    }

    /// ASC `memberExpression`, including TRANSLATE_COMPOUND_NAMES.
    pub(crate) fn member_expression(&mut self, base: Option<NodeId>, selector: NodeId, pos: i32) -> NodeId {
        let mut base = base;
        let mut selector = selector;
        if let Some(b) = base
            && let Kind::MemberExpression { selector: bsel, .. } = *self.ast.kind(b)
            && self.ast.is_get_expression(bsel)
            && self.ast.is_get_expression(selector)
        {
            let mut memb = b;
            let mut getx = Some(bsel);
            let pname = self.get_identifier(selector);
            let mut bname: Option<NodeId> = None;
            let mut base_name: Option<String> = None;
            while let Some(g) = getx {
                bname = self.get_identifier(g);
                if let Some(bn) = bname {
                    let n = self.ast.ident_name(bn).unwrap_or("").to_string();
                    base_name = Some(match base_name {
                        None => n,
                        Some(rest) => format!("{n}.{rest}"),
                    });
                    if let Kind::QualifiedIdentifier { qualifier: Some(q), .. } = self.ast.kind(bn)
                        && let Kind::LiteralString { value, .. } = self.ast.kind(*q)
                    {
                        base_name = Some(format!("{}.{}", value.to_string_lossy(), base_name.unwrap()));
                    }
                }
                match self.ast.kind(memb) {
                    Kind::MemberExpression { base: Some(mb), .. } if self.ast.is_member_expression(*mb) => {
                        memb = *mb;
                        let s = match self.ast.kind(memb) {
                            Kind::MemberExpression { selector, .. } => *selector,
                            _ => unreachable!(),
                        };
                        getx = if self.ast.is_get_expression(s) { Some(s) } else { None };
                    }
                    _ => getx = None,
                }
            }
            if let (Some(base_name), Some(pname)) = (base_name, pname) {
                let pn = self.ast.ident_name(pname).unwrap_or("").to_string();
                let compound = format!("{base_name}.{pn}");
                let memb_base = match self.ast.kind(memb) {
                    Kind::MemberExpression { base, .. } => *base,
                    _ => None,
                };
                let spos = self.ast.pos(selector) as i32;
                if self.shared.compound_names.contains(&compound) {
                    let id = self.identifier(&compound, spos);
                    selector = self.get_expression(Some(id), -1);
                    base = memb_base;
                } else if self.shared.compound_names.contains(&base_name) {
                    // ASC uses the last name examined here (a NullPointerException if none).
                    let bn = bname.and_then(|b| self.ast.ident_name(b).map(|s| s.to_string()));
                    if let Some(bn) = bn {
                        let mpos = self.ast.pos(memb) as i32;
                        let nsn = self.literal_string(&bn, mpos, false);
                        let q = self.qualified_identifier(Some(nsn), &pn, spos);
                        selector = self.get_expression(Some(q), -1);
                        base = memb_base;
                    }
                }
            }
        }
        if let Some(b) = base
            && self.ast.is_identifier(b)
        {
            let g = self.get_expression(Some(b), -1);
            base = Some(self.member_expression(None, g, -1));
        }
        if base.is_none() {
            self.set_mode(selector, T::Empty);
            if let Some(ident) = self.get_identifier(selector) {
                let name = self.ast.ident_name(ident).unwrap_or("").to_string();
                if self.shared.compound_names.contains(&name)
                    && let Some(s) = self.ast.selector_mut(selector)
                {
                    s.is_package = true;
                }
            }
        }
        let id = self.n(Kind::MemberExpression { base, selector }, 0);
        self.ast.set_pos_nonterminal(id, Some(selector), pos);
        id
    }

    pub(crate) fn indexed_member_expression(&mut self, base: Option<NodeId>, selector: NodeId, pos: i32) -> NodeId {
        let id = self.member_expression(base, selector, pos);
        if let Kind::MemberExpression { selector, .. } = *self.ast.kind(id) {
            self.set_mode(selector, T::LeftBracket);
        }
        id
    }

    fn member_parts(&self, id: NodeId) -> Option<(Option<NodeId>, NodeId)> {
        match self.ast.kind(id) {
            Kind::MemberExpression { base, selector } => Some((*base, *selector)),
            _ => None,
        }
    }

    fn replace_selector(&mut self, memb: NodeId, sel: NodeId) {
        if let Kind::MemberExpression { selector, .. } = self.ast.kind_mut(memb) {
            *selector = sel;
        }
    }

    /// ASC `callExpression`. With omit-trace, a call to plain `trace` becomes an empty statement.
    pub(crate) fn call_expression(&mut self, expr: NodeId, args: Option<NodeId>, pos: i32) -> NodeId {
        if self.opts.omit_trace
            && let Some((None, sel)) = self.member_parts(expr)
            && self.ast.is_get_expression(sel)
            && let Some(e) = self.ast.selector(sel).and_then(|s| s.expr)
            && self.ast.is_identifier(e)
            && self.ast.ident_name(e) == Some("trace")
        {
            return self.ast.empty_statement();
        }
        if let Some((_, sel)) = self.member_parts(expr)
            && self.ast.is_get_expression(sel)
        {
            let get = self.ast.selector(sel).unwrap().clone();
            let call = self.selector(SelKind::Call { args, is_new: false, void_result: false }, get.expr, 0);
            {
                let s = self.ast.selector_mut(call).unwrap();
                s.mode = get.mode;
                s.is_package = get.is_package;
            }
            self.ast.set_pos_nonterminal(call, Some(expr), pos);
            self.replace_selector(expr, call);
            return expr;
        }
        let call = self.selector(SelKind::Call { args, is_new: false, void_result: false }, Some(expr), 0);
        self.ast.selector_mut(call).unwrap().rvalue = true;
        self.ast.set_pos_nonterminal(call, Some(expr), pos);
        call
    }

    fn mark_new(&mut self, call: NodeId) {
        if let Some(Selector { kind: SelKind::Call { is_new, .. }, .. }) = self.ast.selector_mut(call) {
            *is_new = true;
        }
    }

    /// ASC `newExpression`.
    pub(crate) fn new_expression(&mut self, expr: NodeId) -> PR<NodeId> {
        if let Some((_, sel)) = self.member_parts(expr) {
            if self.ast.is_call_expression(sel) {
                self.mark_new(sel);
                return Ok(expr);
            }
            // ASC asserts here (assertions are off); a non-get selector then throws.
            let get = match self.ast.selector(sel) {
                Some(s) if s.kind == SelKind::Get => s.clone(),
                _ => return Err(Abort),
            };
            let call = self.selector(SelKind::Call { args: None, is_new: false, void_result: false }, get.expr, 0);
            self.ast.selector_mut(call).unwrap().mode = get.mode;
            self.ast.set_pos_nonterminal(call, Some(expr), -1);
            self.replace_selector(expr, call);
            return Ok(expr);
        }
        if self.ast.is_call_expression(expr) {
            self.mark_new(expr);
            return Ok(expr);
        }
        let call = self.selector(SelKind::Call { args: None, is_new: true, void_result: false }, Some(expr), 0);
        self.ast.selector_mut(call).unwrap().mode = T::Empty;
        self.ast.set_pos_nonterminal(call, Some(expr), -1);
        Ok(call)
    }

    /// ASC `applyTypeExpr`.
    pub(crate) fn apply_type_expr(&mut self, expr: NodeId, type_args: Option<NodeId>, pos: i32) -> NodeId {
        if let Some((_, sel)) = self.member_parts(expr) {
            if self.ast.is_get_expression(sel) {
                let get = self.ast.selector(sel).unwrap().clone();
                let apply = self.selector(SelKind::ApplyType { type_args }, get.expr, 0);
                {
                    let s = self.ast.selector_mut(apply).unwrap();
                    s.mode = get.mode;
                    s.is_package = get.is_package;
                }
                self.ast.set_pos_nonterminal(apply, Some(expr), pos);
                self.replace_selector(expr, apply);
                return expr;
            }
        } else if !self.ast.is_identifier(expr) {
            let id = self.n(Kind::Error { code: kError_Parser_keywordInsteadOfTypeExpr, arg: String::new() }, pos);
            return id;
        }
        let apply = self.selector(SelKind::ApplyType { type_args }, Some(expr), 0);
        self.ast.selector_mut(apply).unwrap().rvalue = true;
        self.ast.set_pos_nonterminal(apply, Some(expr), pos);
        apply
    }

    fn set_expression(&mut self, expr: Option<NodeId>, args: NodeId, is_constinit: bool, pos: i32) -> NodeId {
        self.selector(SelKind::Set { args: Some(args), is_constinit }, expr, pos)
    }

    /// ASC `setExpression(GetExpressionNode, ...)`.
    pub(crate) fn set_expression_from_get(&mut self, get: NodeId, args: NodeId, is_constinit: bool, pos: i32) -> PR<NodeId> {
        let gexpr = self.ast.selector(get).and_then(|s| s.expr);
        if self.get_identifier(get).is_some() {
            return Ok(self.set_expression(gexpr, args, is_constinit, pos));
        }
        Ok(match gexpr {
            Some(e) if self.ast.has_side_effect(e) => {
                let reg = self.n(Kind::Register, -1);
                let store = self.n(Kind::StoreRegister { reg, expr: e, ty: SynthType::Any }, 0);
                self.ast.set_pos_nonterminal(store, Some(e), -1);
                let l = self.list(None, Some(store), -1);
                let load = self.n(Kind::LoadRegister { reg, ty: SynthType::Any }, -1);
                let expr = self.list(Some(l), Some(load), -1);
                let load2 = self.n(Kind::LoadRegister { reg, ty: SynthType::Any }, -1);
                if let Some(s) = self.ast.selector_mut(get) {
                    s.expr = Some(load2);
                }
                self.set_expression(Some(expr), args, is_constinit, pos)
            }
            Some(_) => self.set_expression(gexpr, args, is_constinit, pos),
            // ASC dereferences the missing expression of `a[]` here.
            None => return Err(Abort),
        })
    }

    /// ASC `assignmentExpression`. `op` is the assignment token (`CONST` for const initializers).
    pub(crate) fn assignment_expression(&mut self, lhs: NodeId, op: T, rhs: Option<NodeId>, pos: i32) -> PR<NodeId> {
        let mut op = op;
        let mut lhs = lhs;
        let mut rhs = rhs;
        let mut is_constinit = false;
        if op == T::Const {
            op = T::Assign;
            is_constinit = true;
        }
        if op != T::Assign {
            while let Kind::List { items } = self.ast.kind(lhs) {
                if items.len() != 1 {
                    break;
                }
                lhs = items[0];
            }
            let bop = match op {
                T::MultAssign => T::Mult,
                T::DivAssign => T::Div,
                T::ModulusAssign => T::Modulus,
                T::PlusAssign => T::Plus,
                T::MinusAssign => T::Minus,
                T::LeftShiftAssign => T::LeftShift,
                T::RightShiftAssign => T::RightShift,
                T::UnsignedRightShiftAssign => T::UnsignedRightShift,
                T::BitwiseAndAssign => T::BitwiseAnd,
                T::BitwiseXorAssign => T::BitwiseXor,
                T::BitwiseOrAssign => T::BitwiseOr,
                T::LogicalAndAssign => T::LogicalAnd,
                T::LogicalXorAssign => T::LogicalXor,
                T::LogicalOrAssign => T::LogicalOr,
                _ => T::Error,
            };
            let r = rhs.ok_or(Abort)?;
            rhs = Some(self.binary(bop, lhs, r, -1));
        }
        let node;
        if let Some((mbase, sel)) = self.member_parts(lhs) {
            if self.ast.is_get_expression(sel) {
                let args = self.argument_list(None, rhs, -1);
                if self.ast.is_indexed_member_expression(lhs) {
                    let set = self.set_expression_from_get(sel, args, is_constinit, -1)?;
                    node = self.indexed_member_expression(mbase, set, -1);
                } else {
                    let rpos = rhs.map(|r| self.ast.pos(r) as i32).ok_or(Abort)?;
                    let set = self.set_expression_from_get(sel, args, is_constinit, rpos)?;
                    node = self.member_expression(mbase, set, -1);
                }
            } else {
                node = self.n(Kind::Error { code: kError_AssignmentTargetNotRefVal, arg: String::new() }, pos);
            }
        } else {
            let args = self.argument_list(None, rhs, -1);
            let set = self.set_expression(Some(lhs), args, is_constinit, -1);
            node = self.member_expression(None, set, -1);
        }
        self.ast.set_pos_nonterminal(node, Some(lhs), pos);
        Ok(node)
    }

    /// ASC `postfixExpression`.
    pub(crate) fn postfix_expression(&mut self, op: T, expr: NodeId, pos: i32) -> NodeId {
        let member = match self.ast.kind(expr) {
            Kind::List { items } => items.last().copied().filter(|&l| self.ast.is_member_expression(l)),
            Kind::MemberExpression { .. } => Some(expr),
            _ => None,
        };
        if let Some(m) = member
            && let Some((mbase, sel)) = self.member_parts(m)
            && self.ast.is_get_expression(sel)
        {
            let get = self.ast.selector(sel).unwrap().clone();
            let inc = self.selector(SelKind::Increment { op, is_postfix: true }, get.expr, 0);
            self.set_mode(inc, get.mode);
            self.ast.set_pos(inc, pos);
            self.replace_selector(m, inc);
            return if self.ast.is_indexed_member_expression(m) {
                self.indexed_member_expression(mbase, inc, -1)
            } else {
                self.member_expression(mbase, inc, -1)
            };
        }
        let p = self.ast.raw_pos(expr) as i32;
        self.n(Kind::Error { code: kError_IncrementOperatorNotAReference, arg: String::new() }, p)
    }

    /// ASC `unaryExpression`.
    pub(crate) fn unary_expression(&mut self, op: T, expr: NodeId, pos: i32) -> NodeId {
        if op == T::Delete {
            let member = match self.ast.kind(expr) {
                Kind::MemberExpression { .. } => Some(expr),
                Kind::List { items } => items.last().copied().filter(|&l| self.ast.is_member_expression(l)),
                _ => None,
            };
            if let Some(m) = member
                && let Some((mbase, sel)) = self.member_parts(m)
                && self.ast.is_get_expression(sel)
            {
                let get = self.ast.selector(sel).unwrap().clone();
                let del = self.selector(SelKind::Delete { op }, get.expr, 0);
                self.set_mode(del, get.mode);
                self.ast.set_pos_nonterminal(del, Some(expr), pos);
                self.replace_selector(m, del);
                return if self.ast.is_indexed_member_expression(m) {
                    self.indexed_member_expression(mbase, del, -1)
                } else {
                    self.member_expression(mbase, del, -1)
                };
            }
            let del = self.selector(SelKind::Delete { op }, Some(expr), 0);
            self.ast.set_pos_nonterminal(del, Some(expr), pos);
            return del;
        }
        if op == T::PlusPlus || op == T::MinusMinus {
            let mut expr = expr;
            while let Kind::List { items } = self.ast.kind(expr) {
                if items.len() != 1 {
                    let code = if op == T::PlusPlus { kError_InvalidIncrementOperand } else { kError_InvalidDecrementOperand };
                    // ASC calls error(errCode, pos) here: the code and position are swapped.
                    return self.n(Kind::Error { code: pos.max(0) as u32, arg: String::new() }, code as i32);
                }
                expr = items[0];
            }
            if let Some((mbase, sel)) = self.member_parts(expr)
                && self.ast.is_get_expression(sel)
            {
                let get = self.ast.selector(sel).unwrap().clone();
                let inc = self.selector(SelKind::Increment { op, is_postfix: false }, get.expr, 0);
                self.ast.set_pos_nonterminal(inc, Some(expr), pos);
                self.replace_selector(expr, inc);
                return if self.ast.is_indexed_member_expression(expr) {
                    self.indexed_member_expression(mbase, inc, -1)
                } else {
                    self.member_expression(mbase, inc, -1)
                };
            }
            let e = self.n(Kind::Error { code: kError_IncrementOperatorNotAReference, arg: String::new() }, pos);
            self.ast.set_pos_nonterminal(e, Some(expr), pos);
            return e;
        }
        if (op == T::Plus || op == T::Minus)
            && let Kind::LiteralNumber(v) = self.ast.kind_mut(expr)
        {
            if op == T::Minus {
                *v = match v.strip_prefix('-') {
                    Some(rest) => rest.to_string(),
                    None => format!("-{v}"),
                };
            }
            return expr;
        }
        let id = self.n(Kind::Unary { op, expr }, 0);
        self.ast.set_pos_nonterminal(id, Some(expr), pos);
        id
    }

    /// ASC `statementList(list, item)`, including metadata/doc-comment association and the
    /// splicing of included statements.
    pub(crate) fn statement_list(&mut self, list: Option<NodeId>, item: Option<NodeId>) -> NodeId {
        match list {
            Some(l) => {
                let Some(item) = item else {
                    // Java adds the null item.
                    let null = self.n(Kind::Null, 0);
                    self.ast.list_items_mut(l).unwrap().push(null);
                    return l;
                };
                if matches!(self.ast.kind(item), Kind::MetaData { .. }) {
                    let items = self.ast.list_items(l).to_vec();
                    for &n in items.iter().rev() {
                        if let Kind::DocComment { meta, .. } = self.ast.kind_mut(n) {
                            if meta.is_none() {
                                *meta = Some(item);
                            }
                            break;
                        } else if self.ast.is_metadata(n) || self.ast.is_definition_node(n) {
                            break;
                        }
                    }
                }
                if self.ast.is_definition_node(item) && !matches!(self.ast.kind(item), Kind::IncludeDirective { .. }) {
                    let mut has_doc = false;
                    let items = self.ast.list_items(l).to_vec();
                    for &n in items.iter().rev() {
                        if self.ast.is_metadata(n) {
                            let has_def = match self.ast.kind(n) {
                                Kind::MetaData { def, .. } | Kind::DocComment { def, .. } => def.is_some(),
                                _ => true,
                            };
                            if !has_def {
                                match self.ast.kind_mut(n) {
                                    Kind::MetaData { def, .. } | Kind::DocComment { def, .. } => *def = Some(item),
                                    _ => {}
                                }
                                self.ast.metadata.entry(item).or_default().push(n);
                                if let Kind::DocComment { meta: None, .. } = self.ast.kind(n) {
                                    has_doc = true;
                                }
                            }
                        } else if !matches!(self.ast.kind(n), Kind::IncludeDirective { .. }) {
                            break;
                        }
                    }
                    if !has_doc && self.opts.doc_info {
                        let dcn = self.default_doc_comment(item);
                        self.ast.metadata.entry(item).or_default().insert(0, dcn);
                        self.ast.list_items_mut(l).unwrap().push(dcn);
                    }
                }
                if let Kind::IncludeDirective { program: Some(p), .. } = *self.ast.kind(item) {
                    let included = self.program_statements(p);
                    let v = self.ast.list_items_mut(l).unwrap();
                    v.push(item);
                    v.extend(included);
                    v.push(item);
                } else {
                    self.ast.list_items_mut(l).unwrap().push(item);
                }
                l
            }
            None => {
                let pos = item.map(|i| self.ast.pos(i) as i32).unwrap_or(-1);
                if let Some(i) = item
                    && self.opts.doc_info
                    && self.ast.is_definition_node(i)
                {
                    let dcn = self.default_doc_comment(i);
                    self.ast.metadata.entry(i).or_default().push(dcn);
                    let id = self
                        .n(Kind::StatementList { items: vec![dcn, i], config_attrs: None, has_pragma: false, is_loop: false, was_empty: false }, 0);
                    self.ast.set_pos_nonterminal(id, Some(i), pos);
                    return id;
                }
                let id = self.n(
                    Kind::StatementList {
                        items: item.into_iter().collect(),
                        config_attrs: None,
                        has_pragma: false,
                        is_loop: false,
                        was_empty: false,
                    },
                    0,
                );
                self.ast.set_pos_nonterminal(id, item, pos);
                if let Some(i) = item
                    && let Kind::IncludeDirective { program: Some(p), .. } = *self.ast.kind(i)
                {
                    let included = self.program_statements(p);
                    let v = self.ast.list_items_mut(id).unwrap();
                    v.extend(included);
                    v.push(i);
                }
                id
            }
        }
    }

    /// ASC's default `DocCommentNode` for an undocumented definition (doc-info mode).
    fn default_doc_comment(&mut self, def: NodeId) -> NodeId {
        let arr = self.n(Kind::LiteralArray { elements: None }, 0);
        self.n(Kind::DocComment { data: arr, def: Some(def), meta: None, is_default: true }, 0)
    }

    fn program_statements(&self, program: NodeId) -> Vec<NodeId> {
        match self.ast.kind(program) {
            Kind::Program { statements, .. } => self.ast.list_items(*statements).to_vec(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn mark_loop(&mut self, id: NodeId) {
        if let Kind::StatementList { is_loop, .. } = self.ast.kind_mut(id) {
            *is_loop = true;
        }
    }

    fn ensure_statement_list(&mut self, stmt: Option<NodeId>) -> Option<NodeId> {
        stmt.map(|s| if self.ast.is_statement_list(s) { s } else { self.statement_list(None, Some(s)) })
    }

    pub(crate) fn if_statement(&mut self, test: NodeId, tblock: Option<NodeId>, eblock: Option<NodeId>) -> NodeId {
        let tblock = self.ensure_statement_list(tblock);
        let eblock = self.ensure_statement_list(eblock);
        let id = self.n(Kind::If { cond: test, then: tblock, els: eblock }, 0);
        self.ast.set_pos_nonterminal(id, Some(test), -1);
        id
    }

    pub(crate) fn while_statement(&mut self, expr: NodeId, stmt: Option<NodeId>) -> NodeId {
        let stmt = self.ensure_statement_list(stmt);
        let id = self.n(Kind::While { expr, stmt }, 0);
        self.ast.set_pos_nonterminal(id, Some(expr), -1);
        id
    }

    pub(crate) fn do_statement(&mut self, stmt: Option<NodeId>, expr: NodeId) -> NodeId {
        let stmt = self.ensure_statement_list(stmt);
        let id = self.n(Kind::Do { stmt, expr }, 0);
        self.ast.set_pos_nonterminal(id, stmt, -1);
        id
    }

    pub(crate) fn with_statement(&mut self, expr: NodeId, stmt: Option<NodeId>, pos: i32) -> NodeId {
        let stmt = self.ensure_statement_list(stmt);
        let id = self.n(Kind::With { expr, stmt }, 0);
        self.ast.set_pos_nonterminal(id, Some(expr), pos);
        id
    }

    /// ASC `forStatement`.
    pub(crate) fn for_statement(
        &mut self,
        expr1: Option<NodeId>,
        expr2: Option<NodeId>,
        expr3: Option<NodeId>,
        stmt: Option<NodeId>,
        is_forin: bool,
        pos: i32,
    ) -> NodeId {
        let stmt = self.ensure_statement_list(stmt);
        let mut expr1 = expr1;
        let mut vard = None;
        if let Some(e) = expr1
            && self.ast.is_definition(e)
        {
            vard = Some(e);
            expr1 = None;
        }
        let node = self.n(Kind::For { init: expr1, test: expr2, incr: expr3, stmt, is_forin }, 0);
        self.ast.set_pos_nonterminal(node, expr1, pos);
        if let Some(v) = vard {
            let l = self.statement_list(None, Some(v));
            let l = self.statement_list(Some(l), Some(node));
            self.mark_loop(l);
            l
        } else {
            if let Some(s) = stmt {
                self.mark_loop(s);
            }
            node
        }
    }

    /// ASC `forInStatement`: desugared into a `for` loop over `hasnext` with registers.
    pub(crate) fn for_in_statement(&mut self, is_each: bool, expr1: NodeId, expr2: NodeId, stmt: Option<NodeId>, pos: i32) -> PR<NodeId> {
        let stmt = self.ensure_statement_list(stmt);
        let mut vard = None;
        let target = if self.ast.is_definition(expr1) {
            vard = Some(expr1);
            let list = match self.ast.kind(expr1) {
                Kind::VariableDefinition { list, .. } => *list,
                _ => return Err(Abort),
            };
            let varb = *self.ast.list_items(list).last().ok_or(Abort)?;
            let var = match self.ast.kind(varb) {
                Kind::VariableBinding { variable, .. } => *variable,
                _ => return Err(Abort),
            };
            match self.ast.kind(var) {
                Kind::TypedIdentifier { identifier, .. } => *identifier,
                _ => return Err(Abort),
            }
        } else {
            *self.ast.list_items(expr1).last().ok_or(Abort)?
        };
        let ndx_reg = self.n(Kind::Register, pos);
        let obj_reg = self.n(Kind::Register, pos);
        let untyped = self.n(Kind::Coerce { expr: expr2, expected: SynthType::Any, explicit: true }, 0);
        self.ast.set_pos_nonterminal(untyped, Some(expr2), pos);
        let zero = self.literal_number("0", pos);
        let s1 = self.store_register(ndx_reg, zero, SynthType::Int, pos);
        let s2 = self.store_register(obj_reg, untyped, SynthType::Any, pos);
        let l = self.list(None, Some(s1), -1);
        let init = self.list(Some(l), Some(s2), -1);
        let test = self.n(Kind::HasNext { obj: obj_reg, index: ndx_reg }, pos);
        let load_obj = self.n(Kind::LoadRegister { reg: obj_reg, ty: SynthType::Any }, pos);
        let load_ndx = self.n(Kind::LoadRegister { reg: ndx_reg, ty: SynthType::Int }, pos);
        let args = self.argument_list(None, Some(load_ndx), -1);
        let (name, ipos) = if is_each { ("[[NextValue]]", pos) } else { ("[[NextName]]", self.ast.pos(target) as i32) };
        let inv = self.selector(SelKind::Invoke { name, args: Some(args) }, None, 0);
        self.ast.set_pos(inv, ipos);
        let rhs = self.member_expression(Some(load_obj), inv, -1);
        let assign = self.assignment_expression(target, T::Assign, Some(rhs), -1)?;
        let incr = self.expression_statement(assign);
        // ASC calls statementList(StatementListNode, Node) here (stmt is typed Node), so the
        // loop body is nested as one item rather than spliced in.
        let sl = self.statement_list(None, Some(incr));
        let body = self.statement_list(Some(sl), stmt);
        let fpos = if pos == -1 { self.ast.pos(target) as i32 } else { pos };
        let node = self.for_statement(Some(init), Some(test), None, Some(body), true, fpos);
        if let Some(v) = vard {
            let l = self.statement_list(None, Some(v));
            let l = self.statement_list(Some(l), Some(node));
            self.mark_loop(l);
            return Ok(l);
        }
        Ok(node)
    }

    fn store_register(&mut self, reg: NodeId, expr: NodeId, ty: SynthType, pos: i32) -> NodeId {
        let id = self.n(Kind::StoreRegister { reg, expr, ty }, 0);
        self.ast.set_pos_nonterminal(id, Some(expr), pos);
        id
    }

    pub(crate) fn expression_statement(&mut self, expr: NodeId) -> NodeId {
        let id = self.n(Kind::ExpressionStatement { expr, is_var_stmt: false }, 0);
        self.ast.set_pos_nonterminal(id, Some(expr), -1);
        id
    }

    pub(crate) fn invoke(&mut self, name: &'static str, args: NodeId, pos: i32) -> NodeId {
        let id = self.selector(SelKind::Invoke { name, args: Some(args) }, None, 0);
        self.ast.set_pos(id, pos);
        id
    }

    /// ASC `filterOperator`: `x.(cond)` desugared into a loop that builds an XMLList.
    pub(crate) fn filter_operator(&mut self, expr1: NodeId, expr2: Option<NodeId>, pos: i32) -> PR<NodeId> {
        let var_reg = self.n(Kind::Register, pos);
        let tmp_reg = self.n(Kind::Register, pos);
        let ndx_reg = self.n(Kind::Register, pos);
        let obj_reg = self.n(Kind::Register, pos);
        let a = self.argument_list(None, Some(expr1), -1);
        let check = self.invoke("[[CheckFilterOperand]]", a, pos);
        let untyped = self.n(Kind::Coerce { expr: check, expected: SynthType::Any, explicit: true }, 0);
        self.ast.set_pos_nonterminal(untyped, Some(check), pos);
        let zero = self.literal_number("0", pos);
        let s1 = self.store_register(ndx_reg, zero, SynthType::Int, pos);
        let s2 = self.store_register(obj_reg, untyped, SynthType::Any, pos);
        let empty = self.literal_string("", pos, false);
        let xl = self.list(None, Some(empty), -1);
        let xml = self.n(Kind::LiteralXml { list: xl, is_xmllist: true }, pos);
        let s3 = self.store_register(tmp_reg, xml, SynthType::Any, pos);
        let l = self.list(None, Some(s1), -1);
        let l = self.list(Some(l), Some(s2), -1);
        let init = self.list(Some(l), Some(s3), -1);
        let test = self.n(Kind::HasNext { obj: obj_reg, index: ndx_reg }, pos);
        let load_obj = self.n(Kind::LoadRegister { reg: obj_reg, ty: SynthType::Any }, pos);
        let load_ndx = self.n(Kind::LoadRegister { reg: ndx_reg, ty: SynthType::Int }, pos);
        let a = self.argument_list(None, Some(load_ndx), -1);
        let next = self.invoke("[[NextValue]]", a, pos);
        let m = self.member_expression(Some(load_obj), next, -1);
        let sv = self.store_register(var_reg, m, SynthType::Any, pos);
        let incr = self.expression_statement(sv);
        if let Kind::ExpressionStatement { is_var_stmt, .. } = self.ast.kind_mut(incr) {
            *is_var_stmt = true;
        }
        let load_ndx2 = self.n(Kind::LoadRegister { reg: ndx_reg, ty: SynthType::Int }, pos);
        let load_var = self.n(Kind::LoadRegister { reg: var_reg, ty: SynthType::Any }, pos);
        let a = self.argument_list(None, Some(load_var), -1);
        let setx = self.set_expression(Some(load_ndx2), a, false, -1);
        self.set_mode(setx, T::Empty);
        let load_tmp = self.n(Kind::LoadRegister { reg: tmp_reg, ty: SynthType::Any }, pos);
        let me = self.member_expression(Some(load_tmp), setx, pos);
        let es = self.n(Kind::ExpressionStatement { expr: me, is_var_stmt: false }, 0);
        self.ast.set_pos_nonterminal(es, Some(me), pos);
        let stmt2 = self.statement_list(None, Some(es));
        let stmt = self.statement_list(None, Some(incr));
        let cond = self.list(None, Some(expr2.ok_or(Abort)?), -1);
        let ifs = self.if_statement(cond, Some(stmt2), None);
        let load_var2 = self.n(Kind::LoadRegister { reg: var_reg, ty: SynthType::Any }, pos);
        let with = self.with_statement(load_var2, Some(ifs), -1);
        let stmt = self.statement_list(Some(stmt), Some(with));
        let node = self.for_statement(Some(init), Some(test), None, Some(stmt), false, pos);
        let outer = self.statement_list(None, Some(tmp_reg));
        let outer = self.statement_list(Some(outer), Some(node));
        let load_tmp2 = self.n(Kind::LoadRegister { reg: tmp_reg, ty: SynthType::Any }, pos);
        Ok(self.statement_list(Some(outer), Some(load_tmp2)))
    }

    /// ASC `functionCommon`: assigns the internal name (`name$N`) and appends the synthetic
    /// `return` at the closing brace.
    pub(crate) fn function_common(&mut self, identifier: Option<NodeId>, signature: NodeId, body: Option<NodeId>, pos: i32) -> NodeId {
        let identifier = match identifier {
            Some(i) => i,
            None => self.identifier("anonymous", pos),
        };
        let name = self.ast.ident_name(identifier).unwrap_or("").to_string();
        let num = self.shared.fun_names.entry(name.clone()).or_insert(0);
        let internal_name = format!("{name}${num}");
        *num += 1;
        let rtn = self.n(Kind::Return { expr: None, synthetic: true }, 0);
        let mark = self.scanner.input.position_of_mark();
        self.ast.set_pos(rtn, mark);
        let (body, user_body) = match body {
            None => (self.statement_list(None, Some(rtn)), false),
            Some(b) => {
                self.ast.list_items_mut(b).unwrap().push(rtn);
                (b, true)
            }
        };
        let needs_arguments = if self.f.has_rest {
            METHOD_NEEDREST
        } else if self.f.has_arguments {
            METHOD_ARGUMENTS
        } else {
            0
        };
        let fc = FunctionCommon {
            identifier,
            internal_name,
            signature,
            body: Some(body),
            user_body,
            needs_arguments,
            is_function_definition: false,
            default_dxns: None,
        };
        let id = self.n(Kind::FunctionCommon(Box::new(fc)), 0);
        self.ast.set_pos_nonterminal(id, Some(signature), pos);
        id
    }

    /// ASC `qualifiedIdentifier(attrs, name, pos)` as used by definitions: the name qualified
    /// by the attribute list.
    pub(crate) fn def_name(&mut self, attrs: Option<NodeId>, ident: NodeId) -> NodeId {
        let name = self.ast.ident_name(ident).unwrap_or("").to_string();
        let p = self.ast.pos(ident) as i32;
        self.qualified_identifier(attrs, &name, p)
    }

    pub(crate) fn start_package(&mut self, name: Option<NodeId>) -> PR<NodeId> {
        let name = match name {
            Some(n) => n,
            None => {
                let e = self.identifier("", 0);
                let pi = self.package_identifiers(None, e, false);
                self.package_name_ids(pi)
            }
        };
        // ASC reads name.id here, which is null for a string package name.
        if !matches!(self.ast.kind(name), Kind::PackageName { id: Some(_), .. }) {
            return Err(Abort);
        }
        let node = self.n(Kind::PackageDefinition { attrs: None, name, statements: None }, 0);
        self.ast.set_pos_nonterminal(node, Some(name), -1);
        let id = self.package_name_string(name);
        self.f.pkg_names.insert(id, node);
        self.f.pkg_defs.push(node);
        if self.f.current_package.is_some() {
            self.error(kError_NestedPackage);
        }
        self.f.current_package = Some(node);
        Ok(node)
    }

    pub(crate) fn finish_package(&mut self, statements: Option<NodeId>) -> Option<NodeId> {
        let node = self.f.current_package.take()?;
        let statements = match statements {
            Some(s) => s,
            None => self.statement_list(None, None),
        };
        let v = self.ast.list_items_mut(statements).unwrap();
        v.insert(0, node);
        v.push(node);
        if let Kind::PackageDefinition { statements: s, .. } = self.ast.kind_mut(node) {
            *s = Some(statements);
        }
        Some(node)
    }

    pub(crate) fn package_identifiers(&mut self, node: Option<NodeId>, item: NodeId, is_definition: bool) -> NodeId {
        match node {
            Some(n) => {
                if let Kind::PackageIdentifiers { list, .. } = self.ast.kind_mut(n) {
                    list.push(item);
                }
                n
            }
            None => self.n(Kind::PackageIdentifiers { list: vec![item], is_definition }, 0),
        }
    }

    /// ASC `PackageIdentifiersNode.toIdentifierString` (the package part).
    pub fn package_ids_string(&self, pi: NodeId) -> String {
        if let Kind::PackageIdentifiers { list, is_definition } = self.ast.kind(pi) {
            let mut parts = Vec::new();
            for (x, &item) in list.iter().enumerate() {
                if x == list.len() - 1 && *is_definition {
                    continue;
                }
                parts.push(self.ast.ident_name(item).unwrap_or("").to_string());
            }
            parts.join(".")
        } else {
            String::new()
        }
    }

    pub(crate) fn package_name_string(&self, pn: NodeId) -> String {
        match self.ast.kind(pn) {
            Kind::PackageName { id: Some(pi), .. } => self.package_ids_string(*pi),
            Kind::PackageName { url: Some(u), .. } => match self.ast.kind(*u) {
                Kind::LiteralString { value, .. } => value.to_string_lossy(),
                _ => String::new(),
            },
            _ => String::new(),
        }
    }

    pub(crate) fn package_name_ids(&mut self, pi: NodeId) -> NodeId {
        let compound = self.package_ids_string(pi);
        self.shared.compound_names.insert(compound);
        let p = self.ast.pos(pi) as i32;
        let id = self.n(Kind::PackageName { url: None, id: Some(pi) }, p);
        self.ast.set_pos_nonterminal(id, Some(pi), -1);
        id
    }

    pub(crate) fn package_name_url(&mut self, url: NodeId) -> NodeId {
        let p = self.ast.pos(url) as i32;
        let id = self.n(Kind::PackageName { url: Some(url), id: None }, p);
        self.ast.set_pos_nonterminal(id, Some(url), -1);
        id
    }

    pub(crate) fn import_directive(&mut self, attrs: Option<NodeId>, name: NodeId, pos: i32) -> PR<NodeId> {
        // ASC reads name.id here, which is null for `import "string"`.
        if !matches!(self.ast.kind(name), Kind::PackageName { id: Some(_), .. }) {
            return Err(Abort);
        }
        let id = self.package_name_string(name);
        let pkg_node = self.f.pkg_names.get(&id).copied();
        let pkg = self.f.current_package;
        let node = self.n(Kind::ImportDirective { attrs, name, pkg, pkg_node }, 0);
        self.ast.set_pos_nonterminal(node, Some(name), pos);
        Ok(node)
    }

    pub(crate) fn use_directive(&mut self, attrs: Option<NodeId>, expr: NodeId) -> NodeId {
        let pkg = self.f.current_package;
        let node = self.n(Kind::UseDirective { attrs, expr, pkg }, 0);
        self.ast.set_pos_nonterminal(node, Some(expr), -1);
        node
    }

    /// `use namespace <name>` as generated by ASC for configured namespaces.
    pub(crate) fn generated_use_directive(&mut self, name: &str) -> NodeId {
        let i = self.identifier(name, -1);
        let g = self.get_expression(Some(i), -1);
        let m = self.member_expression(None, g, -1);
        self.use_directive(None, m)
    }

    /// ASC `generateAs3UseDirective`: `use namespace AS3` whose identifier is already bound to
    /// the AS3 namespace (recorded in [`Ast::as3_identifiers`]).
    pub(crate) fn as3_use_directive(&mut self) -> NodeId {
        let i = self.identifier("AS3", -1);
        self.ast.as3_identifiers.insert(i);
        let g = self.get_expression(Some(i), -1);
        let m = self.member_expression(None, g, -1);
        self.use_directive(None, m)
    }

    /// `import __AS3__.vec.Vector`, as ASC inserts for SWF Player 10 targets.
    pub(crate) fn vector_import(&mut self) -> NodeId {
        let a = self.identifier("__AS3__", -1);
        let pi = self.package_identifiers(None, a, true);
        let b = self.identifier("vec", -1);
        let pi = self.package_identifiers(Some(pi), b, true);
        let c = self.identifier("Vector", -1);
        let pi = self.package_identifiers(Some(pi), c, true);
        let pn = self.package_name_ids(pi);
        self.import_directive(None, pn, -1).expect("generated import has a dotted name")
    }

    pub(crate) fn config_namespace_definition(&mut self, ident: NodeId) -> NodeId {
        let pkg = self.f.current_package;
        let node = self.n(Kind::NamespaceDefinition { attrs: None, name: ident, value: None, pkg, is_config: true }, 0);
        self.ast.set_pos_nonterminal(node, Some(ident), -1);
        node
    }

    pub(crate) fn variable_binding(&mut self, attrs: Option<NodeId>, kind: T, typed: NodeId, init: Option<NodeId>) -> NodeId {
        let ident = match self.ast.kind(typed) {
            Kind::TypedIdentifier { identifier, .. } => *identifier,
            _ => typed,
        };
        let q = self.def_name(attrs, ident);
        if let Kind::TypedIdentifier { identifier, .. } = self.ast.kind_mut(typed) {
            *identifier = q;
        }
        let pkg = self.f.current_package;
        let node = self.n(Kind::VariableBinding { attrs, kind, variable: typed, initializer: init, pkg }, 0);
        self.ast.set_pos_nonterminal(node, Some(typed), -1);
        node
    }

    pub(crate) fn class_definition(
        &mut self,
        attrs: Option<NodeId>,
        ident: NodeId,
        baseclass: Option<NodeId>,
        interfaces: Option<NodeId>,
        statements: Option<NodeId>,
        is_interface: bool,
    ) -> NodeId {
        let name = self.def_name(attrs, ident);
        let pkg = self.f.current_package;
        let node = self.n(
            Kind::ClassDefinition {
                attrs,
                name,
                baseclass,
                interfaces,
                statements,
                pkg,
                is_interface,
                is_default_nullable: true,
                clsdefs: Vec::new(),
                binary: false,
            },
            0,
        );
        self.ast.set_pos_nonterminal(node, Some(name), -1);
        if is_interface {
            if let Some(last) = self.f.clsdefs_sets.last_mut() {
                last.push(node);
            }
        } else {
            let mine = self.f.clsdefs_sets.pop().unwrap_or_default();
            if let Kind::ClassDefinition { clsdefs, .. } = self.ast.kind_mut(node) {
                *clsdefs = mine;
            }
            if let Some(last) = self.f.clsdefs_sets.last_mut() {
                last.push(node);
            }
        }
        node
    }

    pub(crate) fn try_statement(&mut self, tryblock: Option<NodeId>, catchlist: Option<NodeId>, finallyblock: Option<NodeId>) -> NodeId {
        let tryblock = match tryblock {
            Some(t) => t,
            None => {
                let e = self.ast.empty_statement();
                self.statement_list(None, Some(e))
            }
        };
        let node = self.n(Kind::Try { tryblock, catchlist, finallyblock }, 0);
        self.ast.set_pos_nonterminal(node, Some(tryblock), -1);
        node
    }

    pub(crate) fn throw_statement(&mut self, expr: Option<NodeId>, pos: i32) -> NodeId {
        self.n(Kind::Throw { expr }, pos)
    }

    pub(crate) fn catch_clause(&mut self, parameter: Option<NodeId>, statements: Option<NodeId>) -> NodeId {
        let node = self.n(Kind::CatchClause { parameter, statements }, 0);
        self.ast.set_pos_nonterminal(node, parameter, -1);
        node
    }

    pub(crate) fn finally_clause(&mut self, block: Option<NodeId>) -> NodeId {
        let block = match block {
            Some(b) => b,
            None => {
                let e = self.ast.empty_statement();
                self.statement_list(None, Some(e))
            }
        };
        let thr = self.throw_statement(None, 0);
        let sl = self.statement_list(None, Some(thr));
        let catch = self.catch_clause(None, Some(sl));
        let node = self.n(Kind::FinallyClause { statements: block, default_catch: catch }, 0);
        self.ast.set_pos_nonterminal(node, Some(block), -1);
        node
    }

    pub(crate) fn labeled_statement(&mut self, label: NodeId, statement: Option<NodeId>) -> NodeId {
        let is_loop = match statement {
            Some(s) => match self.ast.kind(s) {
                Kind::For { .. } | Kind::While { .. } | Kind::Do { .. } => true,
                Kind::StatementList { is_loop, .. } => *is_loop,
                _ => false,
            },
            None => false,
        };
        let statement = match statement {
            Some(s) if self.ast.is_statement_list(s) => {
                let t = self.literal_boolean(true, -1);
                let l = self.list(None, Some(t), -1);
                self.if_statement(l, Some(s), None)
            }
            Some(s) => s,
            None => self.ast.empty_statement(),
        };
        let node = self.n(Kind::Labeled { label, is_loop, statement }, 0);
        self.ast.set_pos_nonterminal(node, Some(label), -1);
        node
    }

    pub(crate) fn program(&mut self, statements: Option<NodeId>, pos: i32) -> NodeId {
        let statements = match statements {
            Some(s) => s,
            None => {
                let s = self.statement_list(None, None);
                if let Kind::StatementList { was_empty, .. } = self.ast.kind_mut(s) {
                    *was_empty = true;
                }
                s
            }
        };
        let pkgdefs = self.f.pkg_defs.clone();
        let node = self.n(Kind::Program { statements, pkgdefs, has_unnamed_package: self.f.has_unnamed_package }, 0);
        self.ast.set_pos_nonterminal(node, Some(statements), pos);
        node
    }
}
