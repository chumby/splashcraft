//! Port of ASC's `Parser`: recursive descent with operator-precedence binary expressions and
//! ASC's error recovery.
//!
//! Java `null` results are `None`. Where ASC would throw (a null dereference or bad cast), the
//! function returns `Err(Abort)`; `parse_directive` catches it and yields no directive, as ASC's
//! `catch (Exception)` does.

use std::collections::HashSet;

use crate::ast::*;
use crate::diag::Sink;
use crate::errors::*;
use crate::factory::{FactoryState, SharedState};
use crate::input::InputBuffer;
use crate::scanner::{Scanner, State};
use crate::token::T;

pub use crate::diag::{Abort, PR};

/// Parsing modes (ASC overlays these on token values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    AbbrevIfElse,
    AbbrevDoWhile,
    AbbrevFunction,
    Abbrev,
    Full,
    AllowIn,
    NoIn,
}

impl Mode {
    fn token(self) -> Option<T> {
        match self {
            Mode::AbbrevIfElse => Some(T::Else),
            Mode::AbbrevDoWhile => Some(T::While),
            Mode::AbbrevFunction => Some(T::Function),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
enum ParseError {
    CatchParameter,
    Syntax,
    Expression,
    Eos,
    Xml,
}

/// Resolves `include "file"` directives.
pub trait IncludeResolver {
    /// Resolve `filespec` relative to the including unit `from`. Returns the resolved name and
    /// the file's bytes, or `Err(resolved_name)` if it cannot be read.
    fn resolve(&self, from: &str, filespec: &str) -> Result<(String, Vec<u8>), String>;
}

/// Options that affect parsing.
#[derive(Default)]
pub struct ParseOptions<'a> {
    /// ASC dialect 10 (AS3): inserts `use namespace AS3`. False is dialect 9 (ECMAScript).
    pub as3_dialect: bool,
    pub omit_trace: bool,
    /// The `CONFIG::` constants as ASC's generated source (`config namespace X; X const a=1;`).
    pub config_code: Option<String>,
    /// Namespaces opened in every unit.
    pub use_namespaces: Vec<String>,
    /// For SWF Player 10+ targets: import `__AS3__.vec.Vector` (ASC `es4_vectors`).
    pub vectors: bool,
    /// Errors already reported earlier in this compile (ASC counts them across units).
    pub prior_errors: usize,
    pub include_resolver: Option<&'a dyn IncludeResolver>,
    /// The scanner keeps comments (ASC's `save_comments`). Only error reporting differs: an
    /// unterminated `/*` is error 1204 only in this mode. ASC's `Parser(cx, in, origin)` turns it
    /// on; Flex turns it on for files and off for in-memory text.
    pub save_comments: bool,
    /// Doc comments reach the parser as metadata and definitions get default doc comments
    /// (ASC's `emit_doc_info`, on in Flex for files). Included files keep comments only in
    /// this mode.
    pub doc_info: bool,
}

impl std::fmt::Debug for ParseOptions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParseOptions")
            .field("as3_dialect", &self.as3_dialect)
            .field("omit_trace", &self.omit_trace)
            .field("config_code", &self.config_code)
            .field("vectors", &self.vectors)
            .finish()
    }
}

pub struct Parser<'a> {
    pub(crate) scanner: Scanner,
    next: T,
    pub(crate) ast: Ast,
    pub(crate) sink: Sink,
    pub(crate) f: FactoryState,
    pub(crate) shared: &'a mut SharedState,
    pub(crate) opts: &'a ParseOptions<'a>,
    block_kind_stack: Vec<T>,
    current_class_name: Option<String>,
    within_package: bool,
    parsing_include: bool,
    config_namespaces: Vec<HashSet<String>>,
    is_xmllist: bool,
    include_paths: Vec<String>,
    /// Set when ASC would have died with an `Error` (stack overflow) rather than an
    /// `Exception`: `parse_directive` does not catch it and the whole unit is lost.
    fatal: bool,
}

impl<'a> Parser<'a> {
    pub fn new(text: Vec<u16>, origin: &str, opts: &'a ParseOptions<'a>, shared: &'a mut SharedState) -> Parser<'a> {
        Parser {
            scanner: Scanner::new(InputBuffer::new(text), opts.save_comments || opts.doc_info),
            next: T::Empty,
            ast: Ast::new(),
            sink: Sink::new(origin, opts.prior_errors),
            f: FactoryState::default(),
            shared,
            opts,
            block_kind_stack: vec![T::Empty],
            current_class_name: None,
            within_package: false,
            parsing_include: false,
            config_namespaces: Vec::new(),
            is_xmllist: false,
            include_paths: Vec::new(),
            fatal: false,
        }
    }

    /// For [`crate::bridge`]: the position `positionOfMark()` reports.
    pub(crate) fn set_mark_for_factory(&mut self, mark: i32) {
        self.scanner.input.set_mark_position(mark);
    }

    pub fn final_mark(&self) -> i32 {
        self.scanner.input.position_of_mark()
    }

    pub fn into_parts(self) -> (Ast, Sink) {
        (self.ast, self.sink)
    }

    // ------------------------------------------------------------------ errors

    fn mark(&self) -> i32 {
        self.scanner.input.position_of_mark()
    }

    fn report(&mut self, pos: i32, code: u32, args: &[&str]) {
        let pos = if pos < 0 { self.mark() } else { pos };
        self.sink.error_at(&mut self.scanner.input, pos, code, args);
    }

    /// ASC `error(errCode)`.
    pub(crate) fn error(&mut self, code: u32) {
        self.report(-1, code, &["", ""]);
    }

    fn error_k(&mut self, _kind: ParseError, code: u32, arg1: &str, arg2: &str, pos: i32) {
        self.report(pos, code, &[arg1, arg2]);
    }

    /// ASC `Context.error(pos, code)` (negative positions become 0).
    fn ctx_error(&mut self, pos: i32, code: u32) {
        let pos = pos.max(0);
        self.sink.error_at(&mut self.scanner.input, pos, code, &["", "", ""]);
    }

    fn error_count(&self) -> usize {
        self.sink.error_count
    }

    fn token_text_or_type(&self, t: T) -> String {
        self.scanner.current_token_text_or_type_text(t)
    }

    fn skiperror_kind(&mut self, e: ParseError) -> PR<()> {
        match e {
            ParseError::CatchParameter => loop {
                self.get_next_token()?;
                if self.next == T::RightParen || self.next == T::Eos {
                    break;
                }
            },
            ParseError::Xml | ParseError::Eos => loop {
                self.get_next_token()?;
                if self.next == T::Eos {
                    break;
                }
            },
            ParseError::Syntax | ParseError::Expression => loop {
                if matches!(
                    self.next,
                    T::LeftParen | T::RightParen | T::LeftBrace | T::RightBrace | T::LeftBracket | T::RightBracket | T::Comma | T::Semicolon | T::Eos
                ) {
                    break;
                }
                self.get_next_token()?;
            },
        }
        Ok(())
    }

    fn skiperror(&mut self, token: T) -> PR<()> {
        loop {
            if self.next == token {
                if token == T::RightBrace {
                    let n = self.block_kind_stack.len();
                    self.block_kind_stack = vec![T::Error; n];
                }
                break;
            } else if self.next == T::Eos {
                break;
            } else if self.next == T::Semicolon && token != T::RightBrace {
                break;
            } else if self.next == T::LeftBrace && token != T::RightBrace {
                self.scanner.retract();
                break;
            } else if self.next == T::RightBrace {
                self.scanner.retract();
                break;
            }
            self.get_next_token()?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------ tokens

    fn shift(&mut self) {
        self.next = T::Empty;
    }

    /// ASC `getNextToken`: comments are skipped, except doc comments when doc info is on.
    fn get_next_token(&mut self) -> PR<()> {
        let mut tok = self.scanner.next_token(true, &mut self.sink)?;
        while matches!(tok, T::SlashSlashComment | T::BlockComment | T::DocComment) {
            if tok == T::DocComment && self.opts.doc_info {
                break;
            }
            tok = self.scanner.next_token(false, &mut self.sink)?;
        }
        self.next = tok;
        Ok(())
    }

    fn lookahead(&mut self) -> PR<T> {
        if self.next == T::Empty {
            self.get_next_token()?;
        }
        Ok(self.next)
    }

    fn change_lookahead(&mut self, t: T) {
        self.next = t;
    }

    fn match_(&mut self, expected: T) -> PR<T> {
        let lt = self.lookahead()?;
        if lt == expected {
            self.shift();
            return Ok(lt);
        }
        if lt == T::Error {
            let r = self.next;
            self.shift();
            return Ok(r);
        }
        if expected == T::Eos {
            if self.error_count() == 0 {
                self.error(kError_Parser_ExtraCharsAfterEndOfProgram);
            }
            self.skiperror(T::Eos)?;
            let r = self.next;
            self.shift();
            Ok(r)
        } else {
            let found = self.token_text_or_type(self.next);
            self.error_k(ParseError::Eos, kError_Parser_ExpectedToken, expected.class_name(), &found, -1);
            self.skiperror(expected)?;
            let r = self.next;
            if self.next != T::Eos {
                self.shift();
            }
            Ok(r)
        }
    }

    fn lookahead_semicolon(&mut self, mode: Mode) -> PR<bool> {
        let lt = self.lookahead()?;
        Ok(lt == T::Semicolon || lt == T::Eos || lt == T::RightBrace || Some(lt) == mode.token() || self.scanner.follows_line_terminator())
    }

    fn match_semicolon(&mut self, mode: Mode) -> PR<T> {
        let lt = self.lookahead()?;
        if lt == T::Semicolon {
            self.shift();
            Ok(T::Semicolon)
        } else if lt == T::Eos || lt == T::RightBrace || self.scanner.follows_line_terminator() {
            Ok(T::Semicolon)
        } else if matches!(mode, Mode::AbbrevIfElse | Mode::AbbrevDoWhile) && Some(lt) == mode.token() {
            Ok(T::Semicolon)
        } else {
            if lt != T::Error {
                if mode == Mode::AbbrevFunction {
                    self.error(kError_Parser_ExpectedLeftBrace);
                    self.skiperror(T::LeftBrace)?;
                } else {
                    let found = self.token_text_or_type(self.next);
                    self.error_k(ParseError::Syntax, kError_Parser_ExpectedSemicolon, &found, "", -1);
                    self.skiperror(T::Semicolon)?;
                }
            }
            Ok(T::Error)
        }
    }

    fn match_noninsertable_semicolon(&mut self, mode: Mode) -> PR<T> {
        match self.lookahead()? {
            T::Semicolon => {
                self.shift();
                return Ok(T::Semicolon);
            }
            T::Eos | T::RightBrace => return Ok(T::Semicolon),
            _ => {}
        }
        if matches!(mode, Mode::AbbrevIfElse | Mode::AbbrevDoWhile) && Some(self.lookahead()?) == mode.token() {
            Ok(T::Semicolon)
        } else {
            let found = self.token_text_or_type(self.next);
            self.error_k(ParseError::Syntax, kError_Parser_ExpectedSemicolon, &found, "", -1);
            self.skiperror(T::Semicolon)?;
            Ok(T::Error)
        }
    }

    fn current_text(&self) -> String {
        self.scanner.current_token_text()
    }

    // ------------------------------------------------------------------ identifiers

    fn parse_identifier(&mut self) -> PR<NodeId> {
        let name = self.parse_identifier_string()?;
        let p = self.mark();
        Ok(self.identifier(&name, p))
    }

    fn parse_identifier_string(&mut self) -> PR<String> {
        Ok(match self.lookahead()? {
            T::Get => {
                self.shift();
                "get".into()
            }
            T::Set => {
                self.shift();
                "set".into()
            }
            T::Namespace => {
                self.shift();
                "namespace".into()
            }
            T::Identifier => {
                self.shift();
                self.current_text()
            }
            _ => {
                if self.match_(T::Identifier)? == T::Identifier {
                    self.current_text()
                } else {
                    "expected identifer".into()
                }
            }
        })
    }

    fn parse_property_identifier(&mut self) -> PR<NodeId> {
        let pos = self.mark();
        let name = self.parse_property_identifier_string()?;
        Ok(self.identifier(&name, pos))
    }

    fn parse_property_identifier_string(&mut self) -> PR<String> {
        let lt = self.lookahead()?;
        Ok(match lt {
            T::Default => {
                self.shift();
                "default".into()
            }
            T::Get => {
                self.shift();
                "get".into()
            }
            T::Set => {
                self.shift();
                "set".into()
            }
            T::Namespace => {
                self.shift();
                "namespace".into()
            }
            T::Identifier => {
                self.shift();
                self.current_text()
            }
            T::Mult | T::MultAssign => {
                if lt == T::Mult {
                    self.shift();
                } else {
                    self.change_lookahead(T::Assign);
                }
                "*".into()
            }
            _ => {
                if self.match_(T::Identifier)? == T::Identifier {
                    self.current_text()
                } else {
                    "expected property identifier".into()
                }
            }
        })
    }

    fn parse_qualifier(&mut self) -> PR<NodeId> {
        Ok(match self.lookahead()? {
            T::Public => {
                self.shift();
                let p = self.mark();
                self.identifier("public", p)
            }
            T::Private => {
                self.shift();
                let p = self.mark();
                self.identifier("private", p)
            }
            T::Protected => {
                self.shift();
                let p = self.mark();
                self.identifier("protected", p)
            }
            _ => self.parse_property_identifier()?,
        })
    }

    fn brackets_expr(&self, men: NodeId) -> PR<NodeId> {
        match self.ast.kind(men) {
            Kind::MemberExpression { selector, .. } => match self.ast.selector(*selector) {
                Some(Selector { kind: SelKind::Get, expr, .. }) => expr.ok_or(Abort),
                _ => Err(Abort),
            },
            _ => Err(Abort),
        }
    }

    fn parse_simple_qualified_identifier(&mut self) -> PR<NodeId> {
        let mut is_attr = false;
        if self.lookahead()? == T::AtSign {
            self.shift();
            is_attr = true;
        }
        let result;
        if is_attr && self.lookahead()? == T::LeftBracket {
            let men = self.parse_brackets(None)?;
            let e = self.brackets_expr(men)?;
            let p = self.ast.pos(e) as i32;
            result = self.qualified_expression(None, e, p);
        } else {
            let first = self.parse_qualifier()?;
            if self.lookahead()? == T::DoubleColon {
                self.shift();
                let g = self.get_expression(Some(first), -1);
                let temp = self.member_expression(None, g, -1);
                if self.lookahead()? == T::LeftBracket {
                    let men = self.parse_brackets(None)?;
                    let e = self.brackets_expr(men)?;
                    let p = self.ast.pos(e) as i32;
                    result = self.qualified_expression(Some(temp), e, p);
                } else {
                    let name = self.parse_property_identifier_string()?;
                    let p = self.mark();
                    let q = self.qualified_identifier(Some(temp), &name, p);
                    let fname = self.ast.ident_name(first).unwrap_or("").to_string();
                    if self.config_namespaces.last().map(|s| s.contains(&fname)).unwrap_or(false)
                        && let Kind::QualifiedIdentifier { is_config_name, .. } = self.ast.kind_mut(q)
                    {
                        *is_config_name = true;
                    }
                    result = q;
                }
            } else {
                result = first;
            }
        }
        self.set_attr(result, is_attr);
        Ok(result)
    }

    fn parse_expression_qualified_identifier(&mut self) -> PR<NodeId> {
        let mut is_attr = false;
        if self.lookahead()? == T::AtSign {
            self.shift();
            is_attr = true;
        }
        let first = self.parse_paren_expression()?;
        self.match_(T::DoubleColon)?;
        let name = self.parse_property_identifier_string()?;
        let p = self.mark();
        let result = self.qualified_identifier(Some(first), &name, p);
        self.set_attr(result, is_attr);
        Ok(result)
    }

    fn parse_qualified_identifier(&mut self) -> PR<NodeId> {
        if self.lookahead()? == T::LeftParen { self.parse_expression_qualified_identifier() } else { self.parse_simple_qualified_identifier() }
    }

    // ------------------------------------------------------------------ primary expressions

    fn parse_primary_expression(&mut self) -> PR<NodeId> {
        let lt = self.lookahead()?;
        let pos = self.mark();
        Ok(match lt {
            T::Null => {
                self.shift();
                self.n(Kind::LiteralNull, pos)
            }
            T::True => {
                self.shift();
                self.literal_boolean(true, pos)
            }
            T::False => {
                self.shift();
                self.literal_boolean(false, pos)
            }
            T::Private => {
                self.shift();
                self.identifier("private", pos)
            }
            T::Public => {
                self.shift();
                self.identifier("public", pos)
            }
            T::Protected => {
                self.shift();
                self.identifier("protected", pos)
            }
            T::NumberLiteral => {
                self.shift();
                let t = self.current_text();
                self.literal_number(&t, pos)
            }
            T::StringLiteral => {
                self.shift();
                let (s, single) = self.scanner.current_string_token_units();
                self.literal_string16(s, pos, single)
            }
            T::This => {
                self.shift();
                self.n(Kind::This, pos)
            }
            T::LeftParen => self.parse_paren_expression_list()?.ok_or(Abort)?,
            T::LeftBracket => self.parse_array_literal()?,
            T::LeftBrace => self.parse_object_literal()?,
            T::Function => {
                self.shift();
                let first = if self.lookahead()? == T::Identifier { Some(self.parse_identifier()?) } else { None };
                self.parse_function_common(first)?
            }
            T::Package => {
                let r = if self.within_package {
                    self.error(kError_NestedPackage);
                    self.error_node(pos, kError_NestedPackage)
                } else {
                    let found = self.token_text_or_type(self.next);
                    self.error_k(ParseError::Syntax, kError_Parser_ExpectedPrimaryExprBefore, &found, "", -1);
                    self.error_node(pos, kError_Parser_ExpectedPrimaryExprBefore)
                };
                self.skiperror(T::LeftBrace)?;
                self.skiperror(T::RightBrace)?;
                r
            }
            T::Catch | T::Finally | T::Else => {
                let found = self.token_text_or_type(self.next);
                self.error_k(ParseError::Syntax, kError_Parser_ExpectedPrimaryExprBefore, &found, "", -1);
                self.skiperror(T::LeftBrace)?;
                self.skiperror(T::RightBrace)?;
                let p = self.mark();
                self.error_node(p, kError_Parser_ExpectedPrimaryExprBefore)
            }
            T::XmlMarkup | T::LessThan => self.parse_xml_literal()?.ok_or(Abort)?,
            T::RegexpLiteral => {
                self.shift();
                let t = self.scanner.current_token_units_or_type_text(T::RegexpLiteral);
                self.n(Kind::LiteralRegExp(JStr(t)), pos)
            }
            _ => self.parse_typename()?,
        })
    }

    // ------------------------------------------------------------------ E4X literals

    fn parse_xml_literal(&mut self) -> PR<Option<NodeId>> {
        self.is_xmllist = false;
        let pos = self.mark();
        let first = if self.lookahead()? == T::XmlMarkup {
            self.shift();
            let t = self.scanner.current_token_units_or_type_text(T::XmlMarkup);
            let s = self.literal_string16(t, pos, false);
            Some(self.list(None, Some(s), -1))
        } else {
            self.scanner.push_state();
            let r = self.parse_xml_element()?;
            self.scanner.pop_state();
            Some(r)
        };
        Ok(match first {
            Some(f) => {
                let list = self.list(None, Some(f), pos);
                let p = self.mark();
                Some(self.n(Kind::LiteralXml { list, is_xmllist: self.is_xmllist }, p))
            }
            None => None,
        })
    }

    fn lit(&mut self, s: &str) -> NodeId {
        self.literal_string(s, 0, false)
    }

    fn parse_xml_element(&mut self) -> PR<NodeId> {
        let mut is_xmllist = false;
        self.match_(T::LessThan)?;
        let mut result;
        if self.lookahead()? == T::GreaterThan {
            is_xmllist = true;
            let s = self.lit("");
            result = self.list(None, Some(s), -1);
        } else {
            let s = self.lit("<");
            result = self.list(None, Some(s), -1);
            result = self.parse_xml_name(result)?;
            result = self.parse_xml_attributes(result)?;
        }
        if self.lookahead()? == T::GreaterThan {
            self.shift();
            if !is_xmllist {
                let s = self.lit(">");
                result = self.concat_xml(result, s);
            }
            result = self.parse_xml_element_content(result)?;
            if self.lookahead()? == T::Eos {
                self.error(kError_Lexical_NoMatchingTag);
                let p = self.mark();
                return Ok(self.error_node(p, kError_Lexical_NoMatchingTag));
            }
            self.match_(T::XmlTagStartEnd)?;
            if self.lookahead()? == T::GreaterThan {
                if !is_xmllist {
                    let p = self.mark();
                    self.ctx_error(p, kError_MissingXMLTagName);
                }
            } else {
                let s = self.lit("</");
                result = self.concat_xml(result, s);
                result = self.parse_xml_name(result)?;
                let s = self.lit(">");
                result = self.concat_xml(result, s);
            }
            self.match_(T::GreaterThan)?;
        } else {
            self.match_(T::XmlTagEndEnd)?;
            let s = self.lit("/>");
            result = self.concat_xml(result, s);
        }
        self.is_xmllist = is_xmllist;
        Ok(result)
    }

    fn string_value(&self, id: NodeId) -> Option<Vec<u16>> {
        match self.ast.kind(id) {
            Kind::LiteralString { value, .. } => Some(value.0.clone()),
            _ => None,
        }
    }

    /// ASC `concatXML`: fold adjacent string literals, otherwise build `left + right`.
    fn concat_xml(&mut self, left: NodeId, right: NodeId) -> NodeId {
        let mut tmp_left = left;
        if let Kind::List { items } = self.ast.kind(left)
            && items.len() == 1
        {
            tmp_left = items[0];
        }
        if let (Some(mut a), Some(b)) = (self.string_value(tmp_left), self.string_value(right)) {
            let p = self.ast.pos(left) as i32;
            a.extend(b);
            return self.literal_string16(a, p, false);
        }
        if let Kind::Binary { op: T::Plus, lhs, rhs } = *self.ast.kind(left)
            && let (Some(mut a), Some(b)) = (self.string_value(rhs), self.string_value(right))
        {
            a.extend(b);
            let s = self.literal_string16(a, -1, false);
            let p = self.ast.pos(left) as i32;
            return self.binary(T::Plus, lhs, s, p);
        }
        self.binary(T::Plus, left, right, -1)
    }

    fn parse_xml_name(&mut self, first: NodeId) -> PR<NodeId> {
        let mut lt = self.lookahead()?;
        let mut result;
        if lt == T::LeftBrace {
            self.shift();
            self.scanner.push_state();
            let e = self.parse_expression_list(Mode::AllowIn)?.ok_or(Abort)?;
            result = self.concat_xml(first, e);
            self.match_(T::RightBrace)?;
            self.scanner.pop_state();
        } else {
            if lt.in_xml_set() || lt == T::Colon {
                self.shift();
                let t = self.scanner.current_token_units_or_type_text(lt);
                let p = self.mark();
                let s = self.literal_string16(t, p, false);
                result = self.concat_xml(first, s);
            } else {
                self.error_k(ParseError::Syntax, kError_ErrorNodeError, "invalid xml name", "", -1);
                self.skiperror_kind(ParseError::Xml)?;
                let p = self.mark();
                result = self.error_node(p, kError_MissingXMLTagName);
            }
            lt = self.lookahead()?;
            loop {
                let sep = match lt {
                    T::Dot => ".",
                    T::Minus => "-",
                    T::Colon => ":",
                    _ => break,
                };
                self.shift();
                lt = self.lookahead()?;
                if lt.in_xml_set() {
                    let s = self.lit(sep);
                    result = self.concat_xml(result, s);
                    let t = self.scanner.current_token_units_or_type_text(lt);
                    let p = self.mark();
                    let s = self.literal_string16(t, p, false);
                    result = self.concat_xml(result, s);
                    self.shift();
                    lt = self.lookahead()?;
                } else {
                    self.error(kError_MissingXMLTagName);
                    self.skiperror_kind(ParseError::Xml)?;
                    let p = self.mark();
                    result = self.error_node(p, kError_MissingXMLTagName);
                }
            }
        }
        Ok(result)
    }

    fn parse_xml_attributes(&mut self, first: NodeId) -> PR<NodeId> {
        let mut result = first;
        let mut lt = self.lookahead()?;
        while !(lt == T::GreaterThan || lt == T::XmlTagEndEnd || lt == T::Eos) {
            let s = self.lit(" ");
            result = self.concat_xml(result, s);
            result = self.parse_xml_attribute(result)?;
            lt = self.lookahead()?;
        }
        Ok(result)
    }

    fn parse_xml_attribute(&mut self, first: NodeId) -> PR<NodeId> {
        let mut result = self.parse_xml_name(first)?;
        if self.lookahead()? == T::Assign {
            self.shift();
            let mut value = None;
            let mut single_quote = false;
            if self.lookahead()? == T::StringLiteral {
                self.shift();
                let (s, single) = self.scanner.current_string_token_units();
                let p = self.mark();
                value = Some(self.literal_string16(s, p, single));
                single_quote = single;
            } else if self.lookahead()? == T::LeftBrace {
                self.shift();
                self.scanner.push_state();
                let expr = self.parse_expression_list(Mode::AllowIn)?;
                let args = self.argument_list(None, expr, -1);
                value = Some(self.invoke("[[ToXMLAttrString]]", args, 0));
                self.match_(T::RightBrace)?;
                self.scanner.pop_state();
            } else {
                self.error(kError_ParserExpectingLeftBraceOrStringLiteral);
            }
            let s = self.lit(if single_quote { "='" } else { "=\"" });
            result = self.concat_xml(result, s);
            // ASC concatenates a null value here when the attribute value is missing; an error
            // node stands in for it.
            let v = match value {
                Some(v) => v,
                None => self.n(Kind::Null, 0),
            };
            result = self.concat_xml(result, v);
            let s = self.lit(if single_quote { "'" } else { "\"" });
            result = self.concat_xml(result, s);
        }
        Ok(result)
    }

    fn parse_xml_element_content(&mut self, first: NodeId) -> PR<NodeId> {
        let mut result = first;
        self.scanner.push_state();
        self.scanner.state = State::XmlText;
        while !(self.lookahead()? == T::XmlTagStartEnd || self.lookahead()? == T::Eos) {
            let lt = self.lookahead()?;
            if lt == T::LeftBrace {
                self.shift();
                self.scanner.push_state();
                let expr = self.parse_expression_list(Mode::AllowIn)?;
                let args = self.argument_list(None, expr, -1);
                let e = self.invoke("[[ToXMLString]]", args, 0);
                result = self.concat_xml(result, e);
                self.match_(T::RightBrace)?;
                self.scanner.pop_state();
            } else if lt == T::LessThan {
                self.scanner.state = State::Start;
                let e = self.parse_xml_element()?;
                result = self.concat_xml(result, e);
            } else if lt == T::XmlMarkup || lt == T::XmlText {
                let m = self.match_(lt)?;
                let t = self.scanner.current_token_units_or_type_text(m);
                let p = self.mark();
                let s = self.literal_string16(t, p, false);
                result = self.concat_xml(result, s);
            } else {
                self.error(kError_MissingXMLTagName);
                self.skiperror(T::RightBrace)?;
                self.scanner.pop_state();
                return Ok(result);
            }
            self.scanner.state = State::XmlText;
        }
        self.scanner.pop_state();
        Ok(result)
    }

    // ------------------------------------------------------------------ parens, functions

    fn parse_paren_expression(&mut self) -> PR<NodeId> {
        self.match_(T::LeftParen)?;
        let mark = self.mark();
        let result = self.parse_assignment_expression(Mode::AllowIn)?;
        self.ast.set_pos(result, mark);
        self.match_(T::RightParen)?;
        Ok(result)
    }

    fn parse_paren_expression_list(&mut self) -> PR<Option<NodeId>> {
        self.match_(T::LeftParen)?;
        let result = self.parse_expression_list(Mode::AllowIn)?;
        self.match_(T::RightParen)?;
        Ok(result)
    }

    fn parse_primary_expression_or_expression_qualified_identifier(&mut self) -> PR<NodeId> {
        if self.lookahead()? == T::LeftParen {
            let first = self.parse_paren_expression_list()?;
            let mut result = first.ok_or(Abort)?;
            if self.lookahead()? == T::DoubleColon {
                self.shift();
                let single = first.filter(|&f| self.ast.list_items(f).len() == 1);
                match single {
                    None => {
                        self.error(kError_Parser_ExpectingASingleExpressionWithinParenthesis);
                        self.skiperror_kind(ParseError::Expression)?;
                        // ASC's error() returns null here.
                        return Err(Abort);
                    }
                    Some(f) => {
                        let last = *self.ast.list_items(f).last().unwrap();
                        let name = self.parse_identifier_string()?;
                        let p = self.mark();
                        let q = self.qualified_identifier(Some(last), &name, p);
                        let g = self.get_expression(Some(q), -1);
                        result = self.member_expression(None, g, -1);
                    }
                }
            }
            Ok(result)
        } else {
            self.parse_primary_expression()
        }
    }

    fn parse_function_common(&mut self, first: Option<NodeId>) -> PR<NodeId> {
        let saved_has_arguments = self.f.has_arguments;
        let saved_has_rest = self.f.has_rest;
        let saved_has_dxns = self.f.has_dxns;
        self.f.has_arguments = false;
        self.f.has_rest = false;
        self.f.has_dxns = false;
        self.block_kind_stack.push(T::Function);
        let second = self.parse_function_signature()?;
        let saved_dxns = self.f.dxns;
        let mut third = None;
        if self.lookahead()? == T::LeftBrace {
            third = self.parse_block(None)?;
            if third.is_none() {
                third = Some(self.statement_list(None, None));
            }
        } else {
            self.match_semicolon(Mode::AbbrevFunction)?;
        }
        let pos = match first {
            Some(f) => self.ast.pos(f) as i32,
            None => self.ast.pos(second) as i32,
        };
        let result = self.function_common(first, second, third, pos);
        let dxns = if self.f.has_dxns { None } else { saved_dxns };
        if let Kind::FunctionCommon(fc) = self.ast.kind_mut(result) {
            fc.default_dxns = dxns;
        }
        self.f.has_arguments = saved_has_arguments;
        self.f.has_rest = saved_has_rest;
        self.f.has_dxns = saved_has_dxns;
        self.block_kind_stack.pop();
        Ok(result)
    }

    // ------------------------------------------------------------------ object and array literals

    fn parse_object_literal(&mut self) -> PR<NodeId> {
        let pos = self.mark();
        let mut first = None;
        self.match_(T::LeftBrace)?;
        if self.lookahead()? == T::RightBrace {
            self.shift();
        } else {
            loop {
                let t = self.parse_literal_field()?;
                first = Some(self.argument_list(first, Some(t), -1));
                if self.lookahead()? != T::Comma {
                    break;
                }
                self.shift();
            }
            self.match_(T::RightBrace)?;
        }
        let id = self.n(Kind::LiteralObject { fields: first }, 0);
        self.ast.set_pos_nonterminal(id, first, pos);
        Ok(id)
    }

    fn parse_literal_field(&mut self) -> PR<NodeId> {
        let mut first = self.parse_field_or_config_name()?;
        let mut l = None;
        if self.ast.is_configuration_name(first)? && self.lookahead()? != T::Colon {
            l = Some(self.list(None, Some(first), -1));
            first = self.parse_field_or_config_name()?;
        }
        self.match_(T::Colon)?;
        let second = self.parse_assignment_expression(Mode::AllowIn)?;
        let mut result = self.n(Kind::LiteralField { name: first, value: second }, 0);
        self.ast.set_pos_nonterminal(result, Some(first), -1);
        if let Some(l) = l {
            result = self.list(Some(l), Some(result), -1);
        }
        Ok(result)
    }

    fn parse_field_or_config_name(&mut self) -> PR<NodeId> {
        let lt = self.lookahead()?;
        Ok(if lt == T::StringLiteral {
            self.shift();
            let (s, single) = self.scanner.current_string_token_units();
            let p = self.mark();
            self.literal_string16(s, p, single)
        } else if lt == T::NumberLiteral {
            self.shift();
            let t = self.current_text();
            let p = self.mark();
            self.literal_number(&t, p)
        } else if lt == T::LeftParen {
            self.parse_paren_expression()?
        } else {
            let ident = self.parse_identifier()?;
            let name = self.ast.ident_name(ident).unwrap_or("").to_string();
            if self.config_namespaces.last().map(|s| s.contains(&name)).unwrap_or(false) && self.lookahead()? == T::DoubleColon {
                self.shift();
                let n = self.parse_identifier_string()?;
                let p = self.mark();
                let q = self.qualified_identifier(Some(ident), &n, p);
                if let Kind::QualifiedIdentifier { is_config_name, .. } = self.ast.kind_mut(q) {
                    *is_config_name = true;
                }
                q
            } else {
                ident
            }
        })
    }

    fn parse_array_literal(&mut self) -> PR<NodeId> {
        let pos = self.mark();
        self.match_(T::LeftBracket)?;
        let mut list = None;
        if self.lookahead()? != T::RightBracket {
            list = self.parse_element_list(true)?;
        }
        let id = self.n(Kind::LiteralArray { elements: list }, 0);
        self.ast.set_pos_nonterminal(id, list, pos);
        self.match_(T::RightBracket)?;
        Ok(id)
    }

    fn parse_vector_literal(&mut self) -> PR<NodeId> {
        let pos = self.mark();
        self.match_(T::LessThan)?;
        let type_list = self.parse_type_expression_list()?;
        let v = self.identifier("Vector", pos);
        let vector_type = self.apply_type_expr(v, type_list, pos);
        self.match_(T::GreaterThan)?;
        self.match_(T::LeftBracket)?;
        let mut list = None;
        if self.lookahead()? != T::RightBracket {
            list = self.parse_element_list(false)?;
        }
        self.match_(T::RightBracket)?;
        Ok(self.n(Kind::LiteralVector { vector_type, elements: list }, pos))
    }

    fn parse_element_list(&mut self, allow_empty: bool) -> PR<Option<NodeId>> {
        let mut result = None;
        loop {
            if let Some(t) = self.parse_literal_element(allow_empty)? {
                result = Some(self.argument_list(result, Some(t), -1));
            }
            if self.lookahead()? != T::Comma {
                break;
            }
            self.shift();
        }
        Ok(result)
    }

    fn parse_literal_element(&mut self, allow_empty: bool) -> PR<Option<NodeId>> {
        let lt = self.lookahead()?;
        if lt == T::Comma && allow_empty {
            let p = self.mark();
            Ok(Some(self.n(Kind::EmptyElement, p)))
        } else if lt == T::RightBracket {
            Ok(None)
        } else {
            let first = self.parse_assignment_expression(Mode::AllowIn)?;
            let lt = self.lookahead()?;
            if self.ast.is_configuration_name(first)? && lt != T::Comma && lt != T::RightBracket {
                let list = self.list(None, Some(first), -1);
                let e = self.parse_assignment_expression(Mode::AllowIn)?;
                Ok(Some(self.list(Some(list), Some(e), -1)))
            } else {
                Ok(Some(first))
            }
        }
    }

    fn parse_super_expression(&mut self) -> PR<NodeId> {
        let pos = self.mark();
        self.shift();
        let mut first = None;
        if self.lookahead()? == T::LeftParen {
            first = Some(self.parse_paren_expression()?);
        }
        Ok(self.n(Kind::Super { expr: first }, pos))
    }

    // ------------------------------------------------------------------ operators

    fn precedence(&self, token: T, mode: Mode) -> u8 {
        if token == T::In && mode == Mode::NoIn {
            return 0;
        }
        token.binary_precedence()
    }

    fn parse_binary_expression(&mut self, mode: Mode, prec: u8) -> PR<NodeId> {
        let mut result = self.parse_unary_expression()?;
        let mut op = self.lookahead()?;
        let mut p1 = self.precedence(op, mode);
        let mut p2 = p1;
        while p1 >= prec && p1 > 0 {
            while p2 == p1 {
                self.shift();
                let t = self.parse_binary_expression(mode, p1 + 1)?;
                result = self.binary(op, result, t, -1);
                op = self.lookahead()?;
                p2 = self.precedence(op, mode);
            }
            p1 -= 1;
        }
        Ok(result)
    }

    fn parse_postfix_expression(&mut self) -> PR<NodeId> {
        let lt = self.lookahead()?;
        let mut first;
        match lt {
            T::Public | T::Private | T::Protected | T::Default | T::Get | T::Set | T::Identifier | T::Namespace | T::Mult | T::AtSign => {
                first = self.parse_attribute_expression()?;
                let lt = self.lookahead()?;
                if (lt == T::PlusPlus || lt == T::MinusMinus) && !self.lookahead_semicolon(Mode::Full)? {
                    first = self.parse_postfix_increment(first)?;
                }
            }
            T::Null
            | T::True
            | T::False
            | T::NumberLiteral
            | T::StringLiteral
            | T::This
            | T::RegexpLiteral
            | T::LeftParen
            | T::LeftBracket
            | T::LeftBrace
            | T::Function => {
                first = self.parse_primary_expression_or_expression_qualified_identifier()?;
            }
            T::Super => {
                first = self.parse_super_expression()?;
            }
            T::New => {
                first = self.parse_short_new_expression()?;
                if !matches!(self.ast.kind(first), Kind::LiteralVector { .. }) {
                    if self.lookahead()? == T::LeftParen {
                        first = self.parse_arguments(first)?;
                    } else {
                        first = self.call_expression(first, None, -1);
                    }
                    first = self.new_expression(first)?;
                    if !self.lookahead_semicolon(Mode::Full)? && (self.lookahead()? == T::PlusPlus || self.lookahead()? == T::MinusMinus) {
                        first = self.parse_postfix_increment(first)?;
                    }
                }
            }
            _ => {
                first = self.parse_full_new_subexpression()?;
                if self.lookahead()? == T::LeftParen {
                    first = self.parse_arguments(first)?;
                }
            }
        }
        self.parse_full_postfix_expression_prime(first)
    }

    fn parse_postfix_increment(&mut self, first: NodeId) -> PR<NodeId> {
        let lt = self.lookahead()?;
        if lt == T::PlusPlus || lt == T::MinusMinus {
            self.shift();
            let p = self.mark();
            Ok(self.postfix_expression(lt, first, p))
        } else {
            self.error(kError_Parser_ExpectingIncrOrDecrOperator);
            self.skiperror_kind(ParseError::Syntax)?;
            Err(Abort)
        }
    }

    fn parse_full_postfix_expression_prime(&mut self, first: NodeId) -> PR<NodeId> {
        let mut first = first;
        loop {
            let lt = self.lookahead()?;
            if matches!(lt, T::Dot | T::LeftBracket | T::DotLessThan | T::DoubleDot) {
                first = self.parse_property_operator(first)?;
            } else if lt == T::LeftParen {
                first = self.parse_arguments(first)?;
            } else if !self.lookahead_semicolon(Mode::Full)? && (lt == T::PlusPlus || lt == T::MinusMinus) {
                first = self.parse_postfix_increment(first)?;
            } else {
                return Ok(first);
            }
        }
    }

    fn parse_attribute_expression(&mut self) -> PR<NodeId> {
        let ident = self.parse_simple_qualified_identifier()?;
        let g = self.get_expression(Some(ident), -1);
        let first = self.member_expression(None, g, -1);
        let lt = self.lookahead()?;
        if matches!(lt, T::Dot | T::LeftBracket | T::DoubleDot | T::LeftParen | T::AtSign) {
            self.parse_attribute_expression_prime(first)
        } else {
            Ok(first)
        }
    }

    fn parse_attribute_expression_prime(&mut self, first: NodeId) -> PR<NodeId> {
        let mut first = first;
        loop {
            let lt = self.lookahead()?;
            if matches!(lt, T::Dot | T::DoubleDot | T::LeftBracket | T::DotLessThan) {
                first = self.parse_property_operator(first)?;
            } else if lt == T::LeftParen {
                first = self.parse_arguments(first)?;
            } else {
                return Ok(first);
            }
        }
    }

    fn parse_full_new_expression(&mut self) -> PR<NodeId> {
        self.shift();
        let first = self.parse_full_new_subexpression()?;
        let a = self.parse_arguments(first)?;
        self.new_expression(a)
    }

    fn parse_full_new_subexpression(&mut self) -> PR<NodeId> {
        let first;
        match self.lookahead()? {
            T::New => {
                first = self.parse_full_new_expression()?;
                if matches!(self.ast.kind(first), Kind::LiteralVector { .. }) {
                    return Ok(first);
                }
            }
            T::Super => {
                let s = self.parse_super_expression()?;
                first = self.parse_property_operator(s)?;
            }
            T::LeftParen => {
                first = self.parse_primary_expression_or_expression_qualified_identifier()?;
            }
            T::Public | T::Private | T::Protected | T::Default | T::Get | T::Set | T::Namespace | T::Mult | T::Identifier | T::AtSign => {
                let q = self.parse_qualified_identifier()?;
                let g = self.get_expression(Some(q), -1);
                first = self.member_expression(None, g, -1);
            }
            _ => {
                first = self.parse_primary_expression()?;
            }
        }
        self.parse_full_new_subexpression_prime(first)
    }

    fn parse_full_new_subexpression_prime(&mut self, first: NodeId) -> PR<NodeId> {
        let mut first = first;
        loop {
            let lt = self.lookahead()?;
            if lt == T::AtSign {
                // ASC's parsePropertyOperator returns null for `@` and this method recurses on
                // it forever: a StackOverflowError that aborts the whole unit.
                self.fatal = true;
                return Err(Abort);
            }
            if matches!(lt, T::Dot | T::LeftBracket | T::DotLessThan | T::DoubleDot) {
                first = self.parse_property_operator(first)?;
            } else {
                return Ok(first);
            }
        }
    }

    fn parse_short_new_expression(&mut self) -> PR<NodeId> {
        self.match_(T::New)?;
        if self.lookahead()? == T::LessThan { self.parse_vector_literal() } else { self.parse_short_new_subexpression() }
    }

    fn parse_short_new_subexpression(&mut self) -> PR<NodeId> {
        if self.lookahead()? == T::New {
            let mut result = self.parse_short_new_expression()?;
            if self.lookahead()? == T::LeftParen {
                result = self.parse_arguments(result)?;
            }
            self.new_expression(result)
        } else {
            self.parse_full_new_subexpression()
        }
    }

    /// ASC `parsePropertyOperator`. Returns `Err(Abort)` where ASC would return null (an `@`
    /// lookahead, which no branch handles).
    fn parse_property_operator(&mut self, first: NodeId) -> PR<NodeId> {
        let lt = self.lookahead()?;
        if lt == T::Dot {
            self.shift();
            if self.lookahead()? == T::LeftParen {
                self.shift();
                let list = self.parse_expression_list(Mode::AllowIn)?;
                let p = self.ast.pos(first) as i32;
                let r = self.filter_operator(first, list, p)?;
                self.match_(T::RightParen)?;
                Ok(r)
            } else {
                let q = self.parse_qualified_identifier()?;
                let g = self.get_expression(Some(q), -1);
                Ok(self.member_expression(Some(first), g, -1))
            }
        } else if lt == T::LeftBracket {
            self.parse_brackets(Some(first))
        } else if lt == T::DoubleDot {
            self.shift();
            let q = self.parse_qualified_identifier()?;
            let g = self.get_expression(Some(q), -1);
            self.set_mode(g, T::DoubleDot);
            Ok(self.member_expression(Some(first), g, -1))
        } else if lt == T::DotLessThan {
            self.parse_templatized_type_expression(first)
        } else {
            Err(Abort)
        }
    }

    fn parse_brackets(&mut self, first: Option<NodeId>) -> PR<NodeId> {
        self.match_(T::LeftBracket)?;
        let second = if self.lookahead()? == T::RightBracket {
            self.error(kError_Lexical_SyntaxError);
            None
        } else {
            let a = self.parse_arguments_with_rest(Mode::AllowIn)?.ok_or(Abort)?;
            if let Kind::ArgumentList { is_bracket_selector, .. } = self.ast.kind_mut(a) {
                *is_bracket_selector = true;
            }
            Some(a)
        };
        self.match_(T::RightBracket)?;
        let g = self.get_expression(second, -1);
        Ok(self.indexed_member_expression(first, g, -1))
    }

    fn parse_arguments(&mut self, first: NodeId) -> PR<NodeId> {
        self.match_(T::LeftParen)?;
        let args = if self.lookahead()? == T::RightParen { None } else { self.parse_arguments_with_rest(Mode::AllowIn)? };
        self.match_(T::RightParen)?;
        Ok(self.call_expression(first, args, -1))
    }

    fn parse_arguments_with_rest(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        let mut result = None;
        loop {
            let t = if self.lookahead()? == T::TripleDot {
                self.shift();
                let e = self.parse_assignment_expression(Mode::AllowIn)?;
                let r = self.n(Kind::RestExpression { expr: e }, 0);
                self.ast.set_pos_nonterminal(r, Some(e), -1);
                r
            } else {
                self.parse_assignment_expression(mode)?
            };
            result = Some(self.argument_list(result, Some(t), -1));
            if self.lookahead()? != T::Comma {
                break;
            }
            self.shift();
        }
        Ok(result)
    }

    fn parse_unary_expression(&mut self) -> PR<NodeId> {
        let op = self.lookahead()?;
        match op {
            T::Delete => {
                self.shift();
                self.lookahead()?;
                let e = self.parse_postfix_expression()?;
                let p = self.mark();
                Ok(self.unary_expression(op, e, p))
            }
            T::Typeof | T::PlusPlus | T::MinusMinus | T::Plus | T::BitwiseNot | T::Not => {
                self.shift();
                self.lookahead()?;
                let e = self.parse_unary_expression()?;
                let p = self.mark();
                Ok(self.unary_expression(op, e, p))
            }
            T::Void => {
                self.shift();
                let la = self.lookahead()?;
                let pos = self.mark();
                if la == T::Comma || la == T::Semicolon || la == T::RightParen {
                    let z = self.literal_number("0", pos);
                    Ok(self.unary_expression(op, z, pos))
                } else {
                    let e = self.parse_unary_expression()?;
                    Ok(self.unary_expression(op, e, pos))
                }
            }
            T::Minus => {
                self.shift();
                if self.lookahead()? == T::NegMinLongLiteral {
                    self.shift();
                    let t = self.current_text();
                    let p = self.mark();
                    let lit = self.literal_number(&t, p);
                    Ok(self.unary_expression(op, lit, p))
                } else {
                    let e = self.parse_unary_expression()?;
                    let p = self.mark();
                    Ok(self.unary_expression(op, e, p))
                }
            }
            _ => self.parse_postfix_expression(),
        }
    }

    fn parse_conditional_expression(&mut self, mode: Mode) -> PR<NodeId> {
        let first = self.parse_binary_expression(mode, 4)?;
        if self.lookahead()? == T::QuestionMark {
            self.shift();
            let second = self.parse_assignment_expression(mode)?;
            self.match_(T::Colon)?;
            let third = self.parse_assignment_expression(mode)?;
            let id = self.n(Kind::Conditional { cond: first, then: second, els: third }, 0);
            self.ast.set_pos_nonterminal(id, Some(first), -1);
            return Ok(id);
        }
        Ok(first)
    }

    fn parse_non_assignment_expression(&mut self, mode: Mode) -> PR<NodeId> {
        let first = self.parse_binary_expression(mode, 4)?;
        if self.lookahead()? == T::QuestionMark {
            self.shift();
            let second = self.parse_non_assignment_expression(mode)?;
            self.match_(T::Colon)?;
            let third = self.parse_non_assignment_expression(mode)?;
            let id = self.n(Kind::Conditional { cond: first, then: second, els: third }, 0);
            self.ast.set_pos_nonterminal(id, Some(first), -1);
            return Ok(id);
        }
        Ok(first)
    }

    fn parse_assignment_expression(&mut self, mode: Mode) -> PR<NodeId> {
        let first = self.parse_conditional_expression(mode)?;
        self.parse_assignment_expression_suffix(mode, first)
    }

    fn parse_assignment_expression_suffix(&mut self, mode: Mode, first: NodeId) -> PR<NodeId> {
        let lt = self.lookahead()?;
        match lt {
            T::LogicalAndAssign
            | T::LogicalXorAssign
            | T::LogicalOrAssign
            | T::Assign
            | T::MultAssign
            | T::DivAssign
            | T::ModulusAssign
            | T::PlusAssign
            | T::MinusAssign
            | T::LeftShiftAssign
            | T::RightShiftAssign
            | T::UnsignedRightShiftAssign
            | T::BitwiseAndAssign
            | T::BitwiseXorAssign
            | T::BitwiseOrAssign => {
                self.shift();
                let third = self.parse_assignment_expression(mode)?;
                self.assignment_expression(first, lt, Some(third), -1)
            }
            _ => Ok(first),
        }
    }

    fn parse_expression_list(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        let mut result = None;
        loop {
            let t = self.parse_assignment_expression(mode)?;
            result = Some(self.list(result, Some(t), -1));
            if self.lookahead()? != T::Comma {
                break;
            }
            self.shift();
        }
        Ok(result)
    }

    /// ASC `parseListExpressionPrime` (note: ASC drops the parsed items' list result).
    fn parse_list_expression_prime(&mut self, mode: Mode, list: NodeId) -> PR<NodeId> {
        while self.lookahead()? == T::Comma {
            self.shift();
            let t = self.parse_assignment_expression(mode)?;
            self.list(Some(list), Some(t), -1);
        }
        Ok(list)
    }

    fn parse_non_attribute_qualified_expression(&mut self) -> PR<NodeId> {
        if self.lookahead()? == T::LeftParen { self.parse_expression_qualified_identifier() } else { self.parse_simple_qualified_identifier() }
    }

    fn parse_simple_type_identifier(&mut self) -> PR<NodeId> {
        let mut result = None;
        loop {
            let t = self.parse_non_attribute_qualified_expression()?;
            let pos = self.ast.pos(t) as i32;
            let g = self.get_expression(Some(t), pos);
            result = Some(self.member_expression(result, g, pos));
            if self.lookahead()? != T::Dot {
                break;
            }
            self.shift();
        }
        result.ok_or(Abort)
    }

    fn parse_templatized_type_expression(&mut self, first: NodeId) -> PR<NodeId> {
        self.shift();
        let list = self.parse_type_expression_list()?;
        let p = self.mark();
        let result = self.apply_type_expr(first, list, p);
        match self.lookahead()? {
            T::UnsignedRightShiftAssign => self.change_lookahead(T::RightShiftAssign),
            T::UnsignedRightShift => self.change_lookahead(T::RightShift),
            T::RightShift => self.change_lookahead(T::GreaterThan),
            T::RightShiftAssign => self.change_lookahead(T::GreaterThanOrEquals),
            T::GreaterThanOrEquals => self.change_lookahead(T::Assign),
            _ => {
                self.match_(T::GreaterThan)?;
            }
        }
        Ok(result)
    }

    fn parse_typename(&mut self) -> PR<NodeId> {
        let first = self.parse_simple_type_identifier()?;
        if self.lookahead()? == T::DotLessThan {
            return self.parse_templatized_type_expression(first);
        }
        Ok(first)
    }

    fn parse_typename_list(&mut self) -> PR<Option<NodeId>> {
        let mut result = None;
        loop {
            let t = self.parse_typename()?;
            result = Some(self.list(result, Some(t), -1));
            if self.lookahead()? != T::Comma {
                break;
            }
            self.shift();
        }
        Ok(result)
    }

    fn parse_type_expression(&mut self) -> PR<NodeId> {
        let first = self.parse_typename()?;
        let mut nullable = true;
        let mut explicit = false;
        match self.lookahead()? {
            T::Not => {
                self.shift();
                nullable = false;
                explicit = true;
            }
            T::QuestionMark => {
                self.shift();
                explicit = true;
            }
            _ => {}
        }
        let id = self.n(Kind::TypeExpression { expr: first, nullable, explicit }, 0);
        self.ast.set_pos_nonterminal(id, Some(first), -1);
        Ok(id)
    }

    // ------------------------------------------------------------------ statements

    fn parse_statement(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        let lt = self.lookahead()?;
        Ok(match lt {
            T::Super => Some(self.parse_super_statement(mode)?),
            T::LeftBrace => self.parse_block(None)?,
            T::LeftBracket | T::XmlLiteral | T::DocComment => Some(self.parse_metadata()?),
            T::If => Some(self.parse_if_statement(mode)?),
            T::Switch => Some(self.parse_switch_statement()?),
            T::Do => {
                let r = self.parse_do_statement()?;
                self.match_semicolon(mode)?;
                Some(r)
            }
            T::While => Some(self.parse_while_statement(mode)?),
            T::For => self.parse_for_statement(mode)?,
            T::With => Some(self.parse_with_statement(mode)?),
            T::Continue | T::Break => {
                self.shift();
                let mut first = None;
                if !self.lookahead_semicolon(Mode::Full)? {
                    first = Some(self.parse_identifier()?);
                }
                let p = self.mark();
                let r = if lt == T::Continue { self.n(Kind::Continue { id: first }, p) } else { self.n(Kind::Break { id: first }, p) };
                self.match_semicolon(mode)?;
                Some(r)
            }
            T::Return => {
                self.shift();
                let mut first = None;
                if !self.lookahead_semicolon(Mode::Full)? {
                    first = self.parse_expression_list(Mode::AllowIn)?;
                }
                let r = self.n(Kind::Return { expr: first, synthetic: false }, 0);
                let p = self.mark();
                self.ast.set_pos_nonterminal(r, first, p);
                self.match_semicolon(mode)?;
                Some(r)
            }
            T::Throw => {
                let r = self.parse_throw_statement()?;
                self.match_semicolon(mode)?;
                Some(r)
            }
            T::Try => self.parse_try_statement()?,
            _ => {
                let r = self.parse_labeled_or_expression_statement(mode)?;
                if !self.ast.is_labeled_statement(r) {
                    self.match_semicolon(mode)?;
                }
                Some(r)
            }
        })
    }

    fn parse_substatement(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        let lt = self.lookahead()?;
        if lt == T::Semicolon {
            self.shift();
            Ok(Some(self.ast.empty_statement()))
        } else if lt == T::Var {
            let r = self.parse_variable_definition(None, mode)?;
            self.match_semicolon(mode)?;
            Ok(Some(r))
        } else {
            self.parse_annotated_substatements_or_statement(mode)
        }
    }

    fn parse_super_statement(&mut self, mode: Mode) -> PR<NodeId> {
        self.shift();
        let p = self.mark();
        let first = self.n(Kind::Super { expr: None }, p);
        if self.lookahead()? == T::LeftParen {
            let call = self.parse_arguments(first)?;
            if self.lookahead_semicolon(mode)? {
                let r = self.n(Kind::SuperStatement { call }, 0);
                self.ast.set_pos_nonterminal(r, Some(call), -1);
                self.match_semicolon(mode)?;
                Ok(r)
            } else {
                let args = match self.ast.selector(call) {
                    Some(Selector { kind: SelKind::Call { args, .. }, .. }) => *args,
                    _ => return Err(Abort),
                };
                match args.filter(|&a| self.ast.list_items(a).len() == 1) {
                    None => self.error(kError_Parser_WrongNumberOfSuperArgs),
                    Some(a) => {
                        let item = self.ast.list_items(a)[0];
                        if let Kind::Super { expr } = self.ast.kind_mut(first) {
                            *expr = Some(item);
                        }
                    }
                }
                let t = self.parse_full_postfix_expression_prime(first)?;
                let l = self.list(None, Some(t), -1);
                let l = self.parse_list_expression_prime(mode, l)?;
                let r = self.expression_statement(l);
                self.match_semicolon(mode)?;
                Ok(r)
            }
        } else if self.lookahead()? == T::Dot || self.lookahead()? == T::LeftBracket {
            let mut t = self.parse_full_postfix_expression_prime(first)?;
            if self.lookahead()? == T::Assign {
                t = self.parse_assignment_expression_suffix(mode, t)?;
            }
            let l = self.list(None, Some(t), -1);
            let l = self.parse_list_expression_prime(mode, l)?;
            let r = self.expression_statement(l);
            self.match_semicolon(mode)?;
            Ok(r)
        } else {
            let la = self.lookahead()?;
            let found = self.token_text_or_type(la);
            self.error_k(ParseError::Eos, kError_Parser_ExpectedToken, T::LeftParen.class_name(), &found, -1);
            let r = self.error_node(-1, kError_Parser_ExpectedToken);
            self.skiperror(T::Semicolon)?;
            Ok(r)
        }
    }

    fn parse_labeled_or_expression_statement(&mut self, mode: Mode) -> PR<NodeId> {
        let first = self.parse_expression_list(Mode::AllowIn)?.ok_or(Abort)?;
        if self.lookahead()? == T::Colon {
            if !self.ast.is_label(first) {
                self.error(kError_Parser_LabelIsNotIdentifier);
            }
            self.shift();
            let s = self.parse_substatement(mode)?;
            Ok(self.labeled_statement(first, s))
        } else {
            Ok(self.expression_statement(first))
        }
    }

    fn parse_block(&mut self, first: Option<NodeId>) -> PR<Option<NodeId>> {
        self.match_(T::LeftBrace)?;
        let result = self.parse_directives(first, None)?;
        self.match_(T::RightBrace)?;
        Ok(result)
    }

    pub(crate) fn parse_metadata(&mut self) -> PR<NodeId> {
        let pos = self.mark();
        let data = if self.lookahead()? == T::DocComment {
            self.shift();
            let t = self.scanner.current_token_units_or_type_text(T::DocComment);
            let s = self.literal_string16(t, pos, false);
            let list = self.list(None, Some(s), -1);
            let x = self.n(Kind::LiteralXml { list, is_xmllist: false }, pos);
            let g = self.get_expression(Some(x), -1);
            let m = self.member_expression(None, g, pos);
            let a = self.argument_list(None, Some(m), -1);
            let arr = self.n(Kind::LiteralArray { elements: Some(a) }, 0);
            self.ast.set_pos_nonterminal(arr, Some(a), pos);
            return Ok(self.n(Kind::DocComment { data: arr, def: None, meta: None, is_default: false }, pos));
        } else if self.lookahead()? == T::XmlLiteral {
            let x = self.parse_xml_literal()?;
            let a = self.argument_list(None, x, -1);
            let arr = self.n(Kind::LiteralArray { elements: Some(a) }, 0);
            self.ast.set_pos_nonterminal(arr, Some(a), -1);
            arr
        } else {
            self.parse_array_literal()?
        };
        Ok(self.n(Kind::MetaData { data, def: None }, pos))
    }

    fn parse_if_statement(&mut self, mode: Mode) -> PR<NodeId> {
        self.shift();
        let first = self.parse_paren_expression_list()?.ok_or(Abort)?;
        let second = self.parse_substatement(Mode::AbbrevIfElse)?;
        let mut third = None;
        if self.lookahead()? == T::Else {
            self.shift();
            third = self.parse_substatement(mode)?;
        }
        Ok(self.if_statement(first, second, third))
    }

    fn parse_switch_statement(&mut self) -> PR<NodeId> {
        self.shift();
        let first = self.parse_paren_expression_list()?.ok_or(Abort)?;
        self.match_(T::LeftBrace)?;
        let second = self.parse_case_statements()?;
        self.match_(T::RightBrace)?;
        let id = self.n(Kind::Switch { expr: first, statements: second }, 0);
        self.ast.set_pos_nonterminal(id, Some(first), -1);
        Ok(id)
    }

    fn parse_case_label(&mut self) -> PR<Option<NodeId>> {
        let lt = self.lookahead()?;
        let mut result = None;
        if lt == T::Case {
            self.shift();
            let l = self.parse_expression_list(Mode::AllowIn)?;
            let p = self.mark();
            result = Some(self.n(Kind::CaseLabel { label: l }, p));
        } else if lt == T::Default {
            self.shift();
            let p = self.mark();
            result = Some(self.n(Kind::CaseLabel { label: None }, p));
        } else {
            self.error(kError_Parser_ExpectedCaseLabel);
            self.skiperror(T::RightBrace)?;
        }
        self.match_(T::Colon)?;
        Ok(result)
    }

    fn parse_case_statements(&mut self) -> PR<Option<NodeId>> {
        let lt = self.lookahead()?;
        if lt == T::RightBrace || lt == T::Eos {
            return Ok(None);
        }
        let first = self.parse_case_label()?;
        let result = self.statement_list(None, first);
        loop {
            let lt = self.lookahead()?;
            if lt == T::RightBrace || lt == T::Eos {
                break;
            }
            let t = if lt == T::Case || lt == T::Default { self.parse_case_label()? } else { self.parse_directive(None, Mode::Full)? };
            self.statement_list(Some(result), t);
        }
        Ok(Some(result))
    }

    fn parse_do_statement(&mut self) -> PR<NodeId> {
        self.shift();
        let first = self.parse_substatement(Mode::AbbrevDoWhile)?;
        self.match_(T::While)?;
        let e = self.parse_paren_expression_list()?.ok_or(Abort)?;
        Ok(self.do_statement(first, e))
    }

    fn parse_while_statement(&mut self, mode: Mode) -> PR<NodeId> {
        self.shift();
        let first = self.parse_paren_expression_list()?.ok_or(Abort)?;
        let second = self.parse_substatement(mode)?;
        Ok(self.while_statement(first, second))
    }

    fn parse_for_statement(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        let mut is_each = false;
        self.shift();
        if self.lookahead()? == T::Identifier {
            self.shift();
            if self.current_text() != "each" {
                self.error(kError_Parser_ExpectedLeftParen);
            }
            is_each = true;
        }
        self.match_(T::LeftParen)?;
        let lt = self.lookahead()?;
        let first = if lt == T::Semicolon {
            None
        } else if lt == T::Const || lt == T::Var {
            Some(self.parse_variable_definition(None, Mode::NoIn)?)
        } else if is_each {
            let e = self.parse_postfix_expression()?;
            Some(self.list(None, Some(e), -1))
        } else {
            self.parse_expression_list(Mode::NoIn)?
        };
        if self.lookahead()? == T::In {
            if let Some(f) = first {
                let too_many = match self.ast.kind(f) {
                    Kind::VariableDefinition { list, .. } => self.ast.list_items(*list).len() > 1,
                    Kind::List { items } => items.len() > 1,
                    _ => false,
                };
                if too_many {
                    self.error(kError_ParserInvalidForInInitializer);
                }
            }
            self.match_(T::In)?;
            let second = self.parse_expression_list(Mode::AllowIn)?.ok_or(Abort)?;
            self.match_(T::RightParen)?;
            let pos = self.mark();
            let body = self.parse_substatement(mode)?;
            Ok(Some(self.for_in_statement(is_each, first.ok_or(Abort)?, second, body, pos)?))
        } else if self.lookahead()? == T::Colon {
            self.match_(T::In)?;
            self.skiperror(T::LeftBrace)?;
            self.parse_substatement(mode)
        } else {
            if is_each {
                self.error(kError_Parser_EachWithoutIn);
            }
            self.match_(T::Semicolon)?;
            let second = if self.lookahead()? == T::Semicolon { None } else { self.parse_expression_list(Mode::AllowIn)? };
            self.match_(T::Semicolon)?;
            let third = if self.lookahead()? == T::RightParen { None } else { self.parse_expression_list(Mode::AllowIn)? };
            self.match_(T::RightParen)?;
            let pos = self.mark();
            let body = self.parse_substatement(mode)?;
            Ok(Some(self.for_statement(first, second, third, body, false, pos)))
        }
    }

    fn parse_with_statement(&mut self, mode: Mode) -> PR<NodeId> {
        let pos = self.mark();
        self.shift();
        let first = self.parse_paren_expression_list()?.ok_or(Abort)?;
        let s = self.parse_substatement(mode)?;
        Ok(self.with_statement(first, s, pos))
    }

    fn parse_throw_statement(&mut self) -> PR<NodeId> {
        let pos = self.mark();
        self.shift();
        self.lookahead()?;
        if self.scanner.follows_line_terminator() {
            self.error_k(ParseError::Syntax, kError_Parser_ThrowWithoutExpression, "", "", pos);
            Ok(self.throw_statement(None, pos))
        } else {
            let e = self.parse_expression_list(Mode::AllowIn)?;
            Ok(self.throw_statement(e, pos))
        }
    }

    fn parse_try_statement(&mut self) -> PR<Option<NodeId>> {
        self.shift();
        let first = self.parse_block(None)?;
        if self.lookahead()? == T::Catch {
            let second = self.parse_catch_clauses()?;
            let fin = if self.lookahead()? == T::Finally { Some(self.parse_finally_clause()?) } else { None };
            Ok(Some(self.try_statement(first, Some(second), fin)))
        } else if self.lookahead()? == T::Finally {
            let thr = self.throw_statement(None, 0);
            let sl = self.statement_list(None, Some(thr));
            let cc = self.catch_clause(None, Some(sl));
            let catch_list = self.statement_list(None, Some(cc));
            let fin = self.parse_finally_clause()?;
            Ok(Some(self.try_statement(first, Some(catch_list), Some(fin))))
        } else {
            self.error(kError_Parser_ExpectingCatchOrFinally);
            self.skiperror(T::Semicolon)?;
            Ok(None)
        }
    }

    fn parse_catch_clauses(&mut self) -> PR<NodeId> {
        let c = self.parse_catch_clause()?;
        let result = self.statement_list(None, Some(c));
        while self.lookahead()? == T::Catch {
            let c = self.parse_catch_clause()?;
            self.statement_list(Some(result), Some(c));
        }
        Ok(result)
    }

    fn parse_catch_clause(&mut self) -> PR<NodeId> {
        self.shift();
        self.match_(T::LeftParen)?;
        let first = self.parse_parameter()?;
        self.match_(T::RightParen)?;
        let b = self.parse_block(None)?;
        Ok(self.catch_clause(Some(first), b))
    }

    fn parse_finally_clause(&mut self) -> PR<NodeId> {
        self.shift();
        let b = self.parse_block(None)?;
        Ok(self.finally_clause(b))
    }

    // ------------------------------------------------------------------ directives

    /// ASC `parseDirective`; an exception inside yields no directive.
    fn parse_directive(&mut self, first: Option<NodeId>, mode: Mode) -> PR<Option<NodeId>> {
        match self.parse_directive_inner(first, mode) {
            Ok(r) => Ok(r),
            Err(e) if self.fatal => Err(e),
            Err(_) => Ok(None),
        }
    }

    fn parse_directive_inner(&mut self, first: Option<NodeId>, mode: Mode) -> PR<Option<NodeId>> {
        let lt = self.lookahead()?;
        match lt {
            T::Semicolon => {
                self.match_noninsertable_semicolon(mode)?;
                Ok(Some(self.ast.empty_statement()))
            }
            T::Interface | T::Var | T::Const | T::Function | T::Class | T::Namespace | T::Import | T::Include | T::Use => {
                self.parse_annotatable_directive_or_pragma_or_include(first, mode)
            }
            T::Default => {
                self.shift();
                if self.match_(T::Identifier)? == T::Identifier && self.current_text() != "xml" && self.lookahead()? == T::Namespace {
                    self.error(kError_Parser_ExpectedXMLBeforeNameSpace);
                }
                self.match_(T::Namespace)?;
                self.match_(T::Assign)?;
                let e = self.parse_non_assignment_expression(Mode::AllowIn)?;
                let id = self.n(Kind::DefaultXmlNamespace { expr: e }, 0);
                self.f.dxns = Some(id);
                self.f.has_dxns = true;
                Ok(Some(id))
            }
            _ => self.parse_annotated_directive_or_statement(mode),
        }
    }

    fn parse_annotated_directive_or_statement(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        let lt = self.lookahead()?;
        if lt.in_statement_set() {
            return self.parse_statement(mode);
        }
        let mut temp = self.parse_labeled_or_expression_statement(mode)?;
        if self.ast.is_labeled_statement(temp) {
            return Ok(Some(temp));
        }
        let directive_string = self.token_text_or_type(self.next);
        if self.lookahead_semicolon(mode)? && !self.ast.is_configuration_name(temp)? {
            self.match_semicolon(mode)?;
            let result = temp;
            if let Kind::ExpressionStatement { expr, .. } = *self.ast.kind(temp) {
                temp = expr;
            }
            let is_attribute_keyword = self.check_attribute(temp)?;
            if is_attribute_keyword {
                let w = self.which_attribute(temp)?;
                self.error_k(ParseError::Syntax, kError_Parser_ExpectingAnnotatableDirectiveAfterAttributes, &w, &directive_string, -1);
            }
            return Ok(Some(result));
        }
        if self.ast.is_attribute(temp) {
            let mut estmt = None;
            if let Kind::ExpressionStatement { expr, .. } = *self.ast.kind(temp) {
                estmt = Some(temp);
                temp = expr;
            }
            let is_attribute_keyword = self.check_attribute(temp)?;
            let first = match self.lookahead()? {
                T::True | T::False | T::Private | T::Public | T::Protected | T::Identifier => {
                    let l = self.parse_attribute_list()?;
                    self.attribute_list(temp, l)
                }
                _ => self.attribute_list(temp, None),
            };
            let lt = self.lookahead()?;
            return match lt {
                T::Var | T::Const | T::Function | T::Class | T::Namespace | T::Import | T::Use | T::Interface | T::DocComment => {
                    self.parse_annotatable_directive_or_pragma_or_include(Some(first), mode)
                }
                _ => {
                    if self.ast.is_configuration_name(temp)? && lt == T::LeftBrace {
                        self.parse_annotatable_directive_or_pragma_or_include(Some(first), mode)
                    } else if lt == T::Package {
                        self.error(kError_AttributesOnPackage);
                        Ok(self.parse_package_definition()?)
                    } else if is_attribute_keyword || self.ast.list_items(first).len() > 1 {
                        let w = self.which_attribute(temp)?;
                        self.error_k(ParseError::Syntax, kError_Parser_ExpectingAnnotatableDirectiveAfterAttributes, &w, &directive_string, -1);
                        self.skiperror(T::Semicolon)?;
                        Ok(None)
                    } else {
                        Ok(estmt)
                    }
                }
            };
        }
        if self.error_count() == 0 {
            self.match_semicolon(mode)?;
        }
        Ok(None)
    }

    fn parse_annotated_substatements_or_statement(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        if self.lookahead()?.in_statement_set() {
            return self.parse_statement(mode);
        }
        let t = self.parse_labeled_or_expression_statement(mode)?;
        if self.ast.is_labeled_statement(t) {
            if self.lookahead()? == T::Semicolon {
                self.shift();
            }
            return Ok(Some(t));
        }
        if self.lookahead_semicolon(mode)? {
            self.match_semicolon(mode)?;
            Ok(Some(t))
        } else if self.ast.is_attribute(t) {
            self.error(kError_InvalidAttribute);
            Ok(None)
        } else {
            self.match_(T::Semicolon)?;
            Ok(None)
        }
    }

    fn parse_annotatable_directive_or_pragma_or_include(&mut self, first: Option<NodeId>, mode: Mode) -> PR<Option<NodeId>> {
        Ok(match self.lookahead()? {
            T::Const | T::Var => {
                let r = self.parse_variable_definition(first, mode)?;
                self.match_semicolon(mode)?;
                Some(r)
            }
            T::Function => Some(self.parse_function_definition(first)?),
            T::Class => Some(self.parse_class_definition(first)?),
            T::Interface => Some(self.parse_interface_definition(first)?),
            T::Namespace => {
                let r = self.parse_namespace_definition(first)?;
                self.match_semicolon(mode)?;
                Some(r)
            }
            T::Import => {
                let r = self.parse_import_directive(first)?;
                self.match_semicolon(mode)?;
                Some(r)
            }
            T::Use => {
                let r = self.parse_use_directive(first)?;
                self.match_semicolon(mode)?;
                r
            }
            T::Include => {
                let r = self.parse_include_directive()?;
                self.match_semicolon(mode)?;
                r
            }
            T::LeftBrace => {
                let stmts = self.parse_block(None)?.ok_or(Abort)?;
                if let Kind::StatementList { config_attrs, .. } = self.ast.kind_mut(stmts) {
                    *config_attrs = first;
                }
                self.match_semicolon(mode)?;
                Some(stmts)
            }
            _ => {
                self.error(kError_Parser_DefinitionOrDirectiveExpected);
                self.skiperror(T::Semicolon)?;
                None
            }
        })
    }

    /// ASC `parseDirectives`.
    pub(crate) fn parse_directives(&mut self, first: Option<NodeId>, list: Option<NodeId>) -> PR<Option<NodeId>> {
        let mut list = list;
        loop {
            let lt = self.lookahead()?;
            if lt == T::RightBrace || lt == T::Eos {
                break;
            }
            let Some(t) = self.parse_directive(first, Mode::Abbrev)? else { break };
            if let Kind::StatementList { config_attrs: None, has_pragma: false, items, .. } = self.ast.kind(t) {
                match list {
                    None => list = Some(t),
                    Some(l) => {
                        let items = items.clone();
                        self.ast.list_items_mut(l).unwrap().extend(items);
                    }
                }
            } else {
                list = Some(self.statement_list(list, Some(t)));
            }
        }
        Ok(list)
    }

    fn parse_use_directive(&mut self, first: Option<NodeId>) -> PR<Option<NodeId>> {
        self.shift();
        if self.lookahead()? == T::Namespace {
            self.shift();
            let e = self.parse_non_assignment_expression(Mode::AllowIn)?;
            Ok(Some(self.use_directive(first, e)))
        } else if self.lookahead()? == T::Include {
            self.parse_include_directive()
        } else {
            self.error(kError_UndefinedNamespace);
            Ok(None)
        }
    }

    fn parse_include_directive(&mut self) -> PR<Option<NodeId>> {
        self.shift();
        let mut filespec = None;
        let mut single = false;
        if self.lookahead()? == T::StringLiteral {
            self.shift();
            let (s, sq) = self.scanner.current_string_token_text();
            filespec = Some(s.trim().to_string());
            single = sq;
        } else {
            self.match_(T::StringLiteral)?;
        }
        let filespec = filespec.ok_or(Abort)?;
        let resolved = match self.opts.include_resolver {
            Some(r) => r.resolve(&self.sink.origin, &filespec),
            None => Err(filespec.clone()),
        };
        let (fixed, bytes) = match resolved {
            Ok(v) => v,
            Err(fixed) => {
                self.error_k(ParseError::Syntax, kError_Parser_UnableToOpenFile, &fixed, "", -1);
                return Ok(None);
            }
        };
        if self.include_paths.contains(&fixed) {
            self.error_k(ParseError::Syntax, kError_Parser_FileIncludesItself, &fixed, "", -1);
            return Ok(None);
        }
        self.include_paths.push(fixed.clone());
        let p = self.mark();
        let first = self.literal_string(&fixed, p, single);
        let first_node = self.ast.nodes.len() as u32;
        let program = self.parse_included(&fixed, &bytes);
        let last_node = self.ast.nodes.len() as u32;
        self.include_paths.pop();
        let id = self.n(Kind::IncludeDirective { filespec: first, program }, 0);
        self.ast.set_pos_nonterminal(id, Some(first), -1);
        let text = crate::input::decode_source(&bytes);
        self.ast.includes.push(crate::ast::IncludeInfo {
            directive: id,
            origin: fixed.clone(),
            text,
            first: first_node,
            last: last_node,
            qualified_origin: None,
            extra: Vec::new(),
        });
        Ok(Some(id))
    }

    /// Parse an included file with the current factory state, as ASC's nested `Parser` does.
    fn parse_included(&mut self, origin: &str, bytes: &[u8]) -> Option<NodeId> {
        let text = crate::input::decode_source(bytes);
        let saved_scanner = std::mem::replace(&mut self.scanner, Scanner::new(InputBuffer::new(text), self.opts.doc_info));
        let saved_next = std::mem::replace(&mut self.next, T::Empty);
        let saved_origin = std::mem::replace(&mut self.sink.origin, origin.to_string());
        let saved_include = std::mem::replace(&mut self.parsing_include, true);
        let saved_within = std::mem::replace(&mut self.within_package, false);
        let saved_class = self.current_class_name.take();
        let saved_stack = self.block_kind_stack.clone();
        let result = self.parse_program_inner();
        self.scanner = saved_scanner;
        self.next = saved_next;
        self.sink.origin = saved_origin;
        self.parsing_include = saved_include;
        self.within_package = saved_within;
        self.current_class_name = saved_class;
        self.block_kind_stack = saved_stack;
        result
    }

    /// ASC `checkAttribute`.
    fn check_attribute(&mut self, node: NodeId) -> PR<bool> {
        let token_id = *self.block_kind_stack.last().unwrap_or(&T::Empty);
        let pos = self.ast.pos(node) as i32;
        if token_id != T::Error && token_id != T::Class && token_id != T::Interface {
            if self.ast.has_attribute(node, "private")? {
                self.ctx_error(pos, kError_InvalidPrivate);
            } else if self.ast.has_attribute(node, "protected")? {
                self.ctx_error(pos, kError_InvalidProtected);
            } else if self.ast.has_attribute(node, "static")? {
                self.ctx_error(pos, kError_InvalidStatic);
            } else if token_id != T::Package && token_id != T::Empty && self.ast.has_attribute(node, "internal")? {
                self.ctx_error(pos, kError_InvalidInternal);
            } else if token_id != T::Package && self.ast.has_attribute(node, "public")? {
                self.ctx_error(pos, kError_InvalidPublic);
            }
        }
        if self.ast.has_attribute(node, "prototype")? {
            self.ctx_error(pos, kError_PrototypeIsAnInvalidAttribute);
        }
        for a in ["static", "public", "private", "protected", "internal", "native", "final", "override", "prototype"] {
            if self.ast.has_attribute(node, a)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn which_attribute(&self, t: NodeId) -> PR<String> {
        if let Kind::List { items } = self.ast.kind(t) {
            let t1 = *items.first().ok_or(Abort)?;
            if let Kind::MemberExpression { selector, .. } = self.ast.kind(t1)
                && let Some(Selector { expr: Some(e), .. }) = self.ast.selector(*selector)
                && self.ast.is_identifier(*e)
            {
                return Ok(self.ast.ident_name(*e).unwrap_or("").to_string());
            }
        }
        for a in ["static", "public", "private", "protected", "internal", "native", "final", "override", "prototype"] {
            if self.ast.has_attribute(t, a)? {
                return Ok(a.to_string());
            }
        }
        Ok("<unknown>".to_string())
    }

    fn parse_attribute_list(&mut self) -> PR<Option<NodeId>> {
        let mut result = None;
        loop {
            let lt = self.lookahead()?;
            let pos = self.mark();
            let t = match lt {
                T::True => {
                    self.shift();
                    self.literal_boolean(true, pos)
                }
                T::False => {
                    self.shift();
                    self.literal_boolean(false, pos)
                }
                T::Private | T::Protected | T::Public => {
                    self.shift();
                    let name = match lt {
                        T::Private => "private",
                        T::Protected => "protected",
                        _ => "public",
                    };
                    let mut t = self.identifier(name, pos);
                    if self.lookahead()? == T::DoubleColon {
                        self.shift();
                        let n = self.parse_identifier_string()?;
                        let p = self.mark();
                        t = self.qualified_identifier(Some(t), &n, p);
                    }
                    t
                }
                T::LeftBracket => self.parse_array_literal()?,
                T::Identifier => self.parse_simple_type_identifier()?,
                _ => break,
            };
            self.check_attribute(t)?;
            result = Some(self.attribute_list(t, result));
        }
        Ok(result)
    }

    fn parse_import_directive(&mut self, first: Option<NodeId>) -> PR<NodeId> {
        let stmt_pos = self.mark();
        self.shift();
        let second = self.parse_package_name(true)?;
        if self.lookahead()? == T::Assign {
            // ASC parses `import a = b.c` but discards the second name.
            self.parse_package_name(true)?;
        }
        self.import_directive(first, second, stmt_pos)
    }

    fn parse_variable_definition(&mut self, first: Option<NodeId>, mode: Mode) -> PR<NodeId> {
        let lt = self.lookahead()?;
        let mut kind = T::Var;
        if lt == T::Const {
            kind = T::Const;
            self.shift();
        } else if lt == T::Var {
            self.shift();
        }
        let mut list = None;
        loop {
            let t = self.parse_variable_binding(first, kind, mode)?;
            list = Some(self.list(list, Some(t), -1));
            if self.lookahead()? != T::Comma {
                break;
            }
            self.shift();
        }
        let list = list.ok_or(Abort)?;
        let pkg = self.f.current_package;
        let p = self.ast.pos(list) as i32;
        let id = self.n(Kind::VariableDefinition { attrs: first, kind, list, pkg }, p);
        self.ast.set_pos_nonterminal(id, Some(list), -1);
        Ok(id)
    }

    fn parse_variable_binding(&mut self, attrs: Option<NodeId>, kind: T, mode: Mode) -> PR<NodeId> {
        let first = self.parse_typed_identifier()?;
        let second = self.parse_variable_initialization(mode)?;
        Ok(self.variable_binding(attrs, kind, first, second))
    }

    fn parse_variable_initialization(&mut self, mode: Mode) -> PR<Option<NodeId>> {
        if self.lookahead()? == T::Assign {
            self.shift();
            let t = self.parse_assignment_expression(mode)?;
            if self.lookahead()? == T::Comma || self.lookahead_semicolon(mode)? {
                return Ok(Some(t));
            }
        }
        Ok(None)
    }

    fn parse_typed_identifier(&mut self) -> PR<NodeId> {
        let first = self.parse_identifier()?;
        let mut second = None;
        let mut no_anno = true;
        if self.lookahead()? == T::Colon {
            self.shift();
            no_anno = false;
            let lt = self.lookahead()?;
            if lt == T::Mult || lt == T::MultAssign {
                if lt == T::Mult {
                    self.shift();
                } else {
                    self.change_lookahead(T::Assign);
                }
            } else if !self.error_if_next_token_is_keyword_instead_of_type_expression()? {
                second = Some(self.parse_type_expression()?);
            }
        }
        let p = match second {
            Some(s) => self.ast.pos(s) as i32,
            None => self.ast.pos(first) as i32,
        };
        let id = self.n(Kind::TypedIdentifier { identifier: first, ty: second, no_anno }, p);
        self.ast.set_pos_nonterminal(id, Some(first), -1);
        Ok(id)
    }

    fn parse_function_definition(&mut self, first: Option<NodeId>) -> PR<NodeId> {
        self.shift();
        let second = self.parse_function_name()?;
        let ident = match self.ast.kind(second) {
            Kind::FunctionName { identifier, .. } => *identifier,
            _ => return Err(Abort),
        };
        let third = self.parse_function_common(Some(ident))?;
        let q = self.def_name(first, ident);
        if let Kind::FunctionName { identifier, .. } = self.ast.kind_mut(second) {
            *identifier = q;
        }
        if let Kind::FunctionCommon(fc) = self.ast.kind_mut(third) {
            fc.identifier = q;
            fc.is_function_definition = true;
        }
        let pkg = self.f.current_package;
        let id = self.n(Kind::FunctionDefinition { attrs: first, name: second, fexpr: third, pkg, binary: false }, 0);
        self.ast.set_pos_nonterminal(id, Some(second), -1);
        Ok(id)
    }

    fn function_name_node(&mut self, kind: T, ident: NodeId) -> NodeId {
        let id = self.n(Kind::FunctionName { kind, identifier: ident }, 0);
        self.ast.set_pos_nonterminal(id, Some(ident), -1);
        id
    }

    fn parse_function_name(&mut self) -> PR<NodeId> {
        let lt = self.lookahead()?;
        if lt == T::Get || lt == T::Set {
            self.shift();
            let word = if lt == T::Get { "get" } else { "set" };
            if self.lookahead()? == T::LeftParen {
                let p = self.mark();
                let i = self.identifier(word, p);
                Ok(self.function_name_node(T::Empty, i))
            } else {
                let i = self.parse_identifier()?;
                Ok(self.function_name_node(lt, i))
            }
        } else {
            let i = self.parse_identifier()?;
            Ok(self.function_name_node(T::Empty, i))
        }
    }

    fn parse_result_signature(&mut self) -> PR<(Option<NodeId>, bool, bool)> {
        let mut no_anno = true;
        let mut void_anno = false;
        let mut result = None;
        if self.lookahead()? == T::Colon {
            no_anno = false;
            self.shift();
            match self.lookahead()? {
                T::Mult => self.shift(),
                T::MultAssign => self.change_lookahead(T::Assign),
                T::Void => {
                    self.shift();
                    void_anno = true;
                }
                _ => {
                    self.error_if_next_token_is_keyword_instead_of_type_expression()?;
                    result = Some(self.parse_type_expression()?);
                }
            }
        }
        Ok((result, no_anno, void_anno))
    }

    fn parse_function_signature(&mut self) -> PR<NodeId> {
        self.match_(T::LeftParen)?;
        let first = self.parse_parameters()?;
        self.match_(T::RightParen)?;
        let (second, no_anno, void_anno) = self.parse_result_signature()?;
        let p = self.mark();
        Ok(self.n(Kind::FunctionSignature { parameter: first, result: second, inits: None, no_anno, void_anno, is_ctor: false }, p))
    }

    fn parse_parameters(&mut self) -> PR<Option<NodeId>> {
        if self.lookahead()? != T::RightParen { self.parse_parameter_list() } else { Ok(None) }
    }

    /// ASC `parameterList`. A missing item (an unnamed rest parameter) is kept as a null.
    fn parameter_list(&mut self, list: Option<NodeId>, item: Option<NodeId>) -> Option<NodeId> {
        let i = match item {
            Some(i) => i,
            None => self.n(Kind::Null, 0),
        };
        match list {
            Some(l) => {
                self.ast.list_items_mut(l).unwrap().push(i);
                Some(l)
            }
            None => {
                let id = self.n(Kind::ParameterList { items: vec![i] }, 0);
                self.ast.set_pos_nonterminal(id, item, -1);
                Some(id)
            }
        }
    }

    fn parse_parameter_list(&mut self) -> PR<Option<NodeId>> {
        let mut result = None;
        loop {
            if self.lookahead()? == T::TripleDot {
                let r = self.parse_rest_parameter()?;
                result = self.parameter_list(result, r);
                break;
            }
            let t = self.parse_parameter()?;
            if self.lookahead()? == T::Assign {
                self.shift();
                let init = self.parse_non_assignment_expression(Mode::AllowIn)?;
                if let Kind::Parameter { init: i, .. } = self.ast.kind_mut(t) {
                    *i = Some(init);
                }
            }
            result = self.parameter_list(result, Some(t));
            if self.lookahead()? != T::Comma {
                break;
            }
            self.shift();
        }
        Ok(result)
    }

    fn parse_rest_parameter(&mut self) -> PR<Option<NodeId>> {
        self.shift();
        let lt = self.lookahead()?;
        let mut first = None;
        if matches!(lt, T::Const | T::Identifier | T::Get | T::Set) {
            first = Some(self.parse_parameter()?);
        }
        let pos = self.mark();
        self.f.has_rest = true;
        match first {
            None => {
                self.ctx_error(pos - 1, kError_RestParameterNotNamed);
                Ok(None)
            }
            Some(p) => {
                if let Kind::Parameter { is_rest, .. } = self.ast.kind_mut(p) {
                    *is_rest = true;
                }
                self.ast.set_pos(p, pos);
                Ok(Some(p))
            }
        }
    }

    fn parse_parameter(&mut self) -> PR<NodeId> {
        let mut third = None;
        let mut no_anno = true;
        let second = self.parse_identifier()?;
        if self.lookahead()? == T::Colon {
            no_anno = false;
            self.shift();
            if self.lookahead()? == T::Mult {
                self.shift();
                self.set_orig_type_token(second, T::Mult);
            } else if self.lookahead()? == T::MultAssign {
                self.change_lookahead(T::Assign);
                self.set_orig_type_token(second, T::MultAssign);
            } else if !self.error_if_next_token_is_keyword_instead_of_type_expression()? {
                third = Some(self.parse_type_expression()?);
            }
        }
        let id = self.n(Kind::Parameter { kind: T::Var, identifier: second, ty: third, init: None, no_anno, is_rest: false }, 0);
        self.ast.set_pos_nonterminal(id, Some(second), -1);
        Ok(id)
    }

    fn set_orig_type_token(&mut self, id: NodeId, t: T) {
        if let Kind::Identifier { orig_type_token, .. } = self.ast.kind_mut(id) {
            *orig_type_token = Some(t);
        }
    }

    fn error_if_next_token_is_keyword_instead_of_type_expression(&mut self) -> PR<bool> {
        let lt = self.lookahead()?;
        if lt == T::Void {
            self.error_k(ParseError::Syntax, kError_Parser_keywordInsteadOfTypeExpr, lt.class_name(), "", -1);
            self.match_(T::Void)?;
            return Ok(true);
        }
        if lt != T::Identifier && lt.in_xml_set() {
            self.error_k(ParseError::Syntax, kError_Parser_keywordInsteadOfTypeExpr, lt.class_name(), "", -1);
            let lt = self.lookahead()?;
            if lt.in_xml_set() {
                self.shift();
            } else {
                self.match_(lt)?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    // ------------------------------------------------------------------ classes, namespaces, packages

    fn parse_class_definition(&mut self, attrs: Option<NodeId>) -> PR<NodeId> {
        self.shift();
        let last = *self.block_kind_stack.last().unwrap_or(&T::Empty);
        if last != T::Package && last != T::Empty {
            self.error(kError_InvalidClassNesting);
        }
        self.block_kind_stack.push(T::Class);
        let (pkgname, ident) = self.parse_class_name()?;
        let temp_class_name = self.current_class_name.take();
        self.current_class_name = self.ast.ident_name(ident).map(|s| s.to_string());
        if pkgname.is_some() {
            self.start_package(pkgname)?;
        }
        self.f.clsdefs_sets.push(Vec::new());
        let (baseclass, interfaces) = self.parse_inheritance()?;
        let third = match self.parse_block(None)? {
            Some(b) => b,
            None => self.statement_list(None, None),
        };
        let result = self.class_definition(attrs, ident, baseclass, interfaces, Some(third), false);
        self.block_kind_stack.pop();
        self.current_class_name = temp_class_name;
        if pkgname.is_some() {
            self.finish_package(None);
        }
        Ok(result)
    }

    /// ASC `parseClassName`: returns the package part (for `class a.b.C`) and the name.
    fn parse_class_name(&mut self) -> PR<(Option<NodeId>, NodeId)> {
        let mut first = self.parse_identifier()?;
        let mut list = None;
        while self.lookahead()? == T::Dot {
            self.shift();
            list = Some(self.package_identifiers(list, first, true));
            first = self.parse_identifier()?;
        }
        let pkgname = list.map(|l| self.package_name_ids(l));
        Ok((pkgname, first))
    }

    fn parse_inheritance(&mut self) -> PR<(Option<NodeId>, Option<NodeId>)> {
        let mut first = None;
        let mut second = None;
        if self.lookahead()? == T::Extends {
            self.shift();
            first = Some(self.parse_typename()?);
        }
        if self.lookahead()? == T::Implements {
            self.shift();
            second = self.parse_typename_list()?;
        }
        Ok((first, second))
    }

    fn parse_type_expression_list(&mut self) -> PR<Option<NodeId>> {
        let mut result = None;
        loop {
            let t = self.parse_type_expression()?;
            result = Some(self.list(result, Some(t), -1));
            if self.lookahead()? != T::Comma {
                break;
            }
            self.shift();
        }
        Ok(result)
    }

    fn parse_interface_definition(&mut self, attrs: Option<NodeId>) -> PR<NodeId> {
        self.shift();
        self.block_kind_stack.push(T::Interface);
        let (pkgname, ident) = self.parse_class_name()?;
        if pkgname.is_some() {
            self.start_package(pkgname)?;
        }
        let mut second = None;
        if self.lookahead()? == T::Extends {
            self.shift();
            second = self.parse_typename_list()?;
        }
        let third = self.parse_block(None)?;
        let result = self.class_definition(attrs, ident, None, second, third, true);
        self.block_kind_stack.pop();
        if pkgname.is_some() {
            self.finish_package(None);
        }
        Ok(result)
    }

    fn parse_namespace_definition(&mut self, first: Option<NodeId>) -> PR<NodeId> {
        self.shift();
        let second = self.parse_identifier()?;
        let is_config = match first {
            Some(f) => self.ast.list_items(f).len() == 1 && self.ast.has_attribute(f, "config")?,
            None => false,
        };
        if is_config {
            let r = self.config_namespace_definition(second);
            let name = self.ast.ident_name(second).unwrap_or("").to_string();
            if let Some(last) = self.config_namespaces.last_mut() {
                last.insert(name);
            }
            return Ok(r);
        }
        let mut third = None;
        if self.lookahead()? == T::Assign {
            self.shift();
            third = Some(self.parse_assignment_expression(Mode::AllowIn)?);
        }
        let pkg = self.f.current_package;
        let id = self.n(Kind::NamespaceDefinition { attrs: first, name: second, value: third, pkg, is_config: false }, 0);
        self.ast.set_pos_nonterminal(id, Some(second), -1);
        Ok(id)
    }

    fn parse_package_definition(&mut self) -> PR<Option<NodeId>> {
        if self.within_package {
            self.error(kError_NestedPackage);
        }
        self.within_package = true;
        self.f.dxns = None;
        self.block_kind_stack.push(T::Package);
        self.shift();
        let conf_ns = self.config_namespaces.last().cloned().unwrap_or_default();
        self.config_namespaces.push(conf_ns);
        let has_packagename = self.lookahead()? != T::LeftBrace;
        let first = if has_packagename { Some(self.parse_package_name(false)?) } else { None };
        self.start_package(first)?;
        let as3_use = self.as3_use_directive();
        let use_directives: Vec<NodeId> = self.opts.use_namespaces.clone().iter().map(|u| self.generated_use_directive(u)).collect();
        let import_directive = if self.opts.vectors { Some(self.vector_import()) } else { None };
        let block = self.parse_block(None)?;
        let result = self.finish_package(block);
        if let Some(r) = result {
            let stmts = match self.ast.kind(r) {
                Kind::PackageDefinition { statements: Some(s), .. } => *s,
                _ => return Err(Abort),
            };
            if self.opts.as3_dialect {
                self.ast.list_items_mut(stmts).unwrap().insert(1, as3_use);
            }
            if !has_packagename && let Some(i) = import_directive {
                self.ast.list_items_mut(stmts).unwrap().insert(1, i);
            }
            for u in use_directives {
                self.ast.list_items_mut(stmts).unwrap().insert(1, u);
            }
            if has_packagename && let Some(i) = import_directive {
                self.ast.list_items_mut(stmts).unwrap().insert(1, i);
            }
        }
        self.block_kind_stack.pop();
        self.config_namespaces.pop();
        self.within_package = false;
        Ok(result)
    }

    /// ASC `parseConfigValues`: parse the generated CONFIG source with positions turned off.
    fn parse_config_values(&mut self) -> Option<NodeId> {
        let code = self.opts.config_code.clone()?;
        let mut input = InputBuffer::from_text(&code);
        input.report_pos = false;
        let saved_scanner = std::mem::replace(&mut self.scanner, Scanner::new(input, true));
        let saved_next = self.next;
        let configs = self.parse_directives(None, None).unwrap_or(None);
        self.scanner = saved_scanner;
        self.next = saved_next;
        configs
    }

    fn parse_package_name(&mut self, is_definition: bool) -> PR<NodeId> {
        if self.lookahead()? == T::StringLiteral {
            self.shift();
            let (s, single) = self.scanner.current_string_token_units();
            let p = self.mark();
            let first = self.literal_string16(s, p, single);
            return Ok(self.package_name_url(first));
        }
        let i = self.parse_identifier()?;
        let mut first = self.package_identifiers(None, i, is_definition);
        while self.lookahead()? == T::Dot {
            self.shift();
            let i = self.parse_property_identifier()?;
            first = self.package_identifiers(Some(first), i, is_definition);
        }
        Ok(self.package_name_ids(first))
    }

    /// ASC `parseProgram`.
    pub fn parse_program(&mut self) -> Option<NodeId> {
        self.parse_program_inner()
    }

    fn parse_program_inner(&mut self) -> Option<NodeId> {
        match self.parse_program_body() {
            Ok(p) => p,
            Err(Abort) => {
                // An exception escaping ASC's parser aborts the unit; report it as ASC's
                // internal error so the unit is not silently accepted.
                self.ctx_error(-1, kError_InternalError);
                None
            }
        }
    }

    fn parse_program_body(&mut self) -> PR<Option<NodeId>> {
        let mut first: Option<NodeId> = None;
        let mut second: Option<NodeId> = None;
        let mut configs = None;
        if !self.parsing_include {
            let mut s = HashSet::new();
            s.insert("CONFIG".to_string());
            self.config_namespaces.push(s);
            configs = self.parse_config_values();
        }
        while self.lookahead()? == T::Package || self.lookahead()? == T::DocComment {
            let mut meta = None;
            if self.lookahead()? == T::DocComment || self.lookahead()? == T::LeftBracket || self.lookahead()? == T::XmlLiteral {
                let m = self.parse_metadata()?;
                second = Some(self.statement_list(second, Some(m)));
                meta = Some(m);
            }
            if self.lookahead()? == T::Package {
                let pkgdef = self.parse_package_definition()?;
                first = Some(self.statement_list(first, pkgdef));
                if let (Some(m), Some(p)) = (meta, pkgdef) {
                    match self.ast.kind_mut(m) {
                        Kind::MetaData { def, .. } | Kind::DocComment { def, .. } => *def = Some(p),
                        _ => {}
                    }
                    self.ast.metadata.entry(p).or_default().push(m);
                }
                if let Some(p) = pkgdef
                    && let Kind::PackageDefinition { statements: Some(s), .. } = *self.ast.kind(p)
                {
                    let items = self.ast.list_items(s).to_vec();
                    match second {
                        None => {
                            let sl = self.statement_list(None, None);
                            let sp = self.ast.raw_pos(s) as i32;
                            self.ast.set_pos(sl, sp);
                            self.ast.list_items_mut(sl).unwrap().extend(items);
                            second = Some(sl);
                        }
                        Some(sl) => self.ast.list_items_mut(sl).unwrap().extend(items),
                    }
                }
            }
        }
        let _ = first;
        second = self.parse_directives(None, second)?;
        if self.opts.as3_dialect
            && !self.parsing_include
            && let Some(s) = second
        {
            let udn = self.as3_use_directive();
            self.ast.list_items_mut(s).unwrap().insert(0, udn);
        }
        if !self.opts.use_namespaces.is_empty()
            && !self.parsing_include
            && let Some(s) = second
        {
            for u in self.opts.use_namespaces.clone() {
                let udn = self.generated_use_directive(&u);
                self.ast.list_items_mut(s).unwrap().insert(0, udn);
            }
        }
        if self.opts.vectors
            && !self.parsing_include
            && let Some(s) = second
        {
            let idn = self.vector_import();
            self.ast.list_items_mut(s).unwrap().insert(0, idn);
        }
        let p = self.mark();
        let result = self.program(second, p);
        self.match_(T::Eos)?;
        if !self.parsing_include {
            let stmts = match self.ast.kind(result) {
                Kind::Program { statements, .. } => *statements,
                _ => unreachable!(),
            };
            if let Some(c) = configs {
                let items = self.ast.list_items(c).to_vec();
                let v = self.ast.list_items_mut(stmts).unwrap();
                for (k, i) in items.into_iter().enumerate() {
                    v.insert(k, i);
                }
            }
            let ident = self.identifier("CONFIG", -1);
            let configdef = self.config_namespace_definition(ident);
            self.ast.list_items_mut(stmts).unwrap().insert(0, configdef);
            self.config_namespaces.pop();
        }
        Ok(Some(result))
    }
}
