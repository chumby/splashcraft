//! Recursive-descent parser for scripts (frame, button and clip code) and class files.

use crate::ast::*;
use crate::diag::{Code, Error, Pos};
use crate::lexer::{self, Tok, Token};

/// What kind of source is being parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Timeline, button or clip code.
    Script,
    /// An external `.as` file that defines a class or interface.
    ClassFile,
    /// An `#include`d file inside a script.
    Include,
}

/// Loads an `#include`d file: given the name and the position of the directive, returns the
/// file index and text.
pub type IncludeLoader<'a> = dyn FnMut(&str, Pos) -> Result<(u32, String), Error> + 'a;

#[derive(Debug)]
pub struct Parser<'a> {
    toks: Vec<Token>,
    i: usize,
    file: u32,
    src: &'a str,
    mode: Mode,
    pub as1: bool,
    /// `add` joins strings: up to SWF 7, whatever the ActionScript version (`old_add`).
    pub old_add: bool,
    /// Include nesting depth (guards against include cycles).
    depth: u32,
    /// The next assignment may carry a type annotation (`x:T = v`).
    typed_assign_ok: bool,
}

type R<T> = Result<T, Error>;

/// The words that can't name a variable, a member or an object's key; ActionScript 2.0 has
/// `RESERVED_AS2` besides, and up to SWF 7 `add` is one. `undefined`, `null`, `true` and `false`
/// can be declared, as in legacy 5.5.
const RESERVED: &[&str] = &[
    "break",
    "case",
    "continue",
    "default",
    "delete",
    "do",
    "else",
    "for",
    "function",
    "if",
    "in",
    "new",
    "return",
    "switch",
    "this",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "instanceof",
    "try",
    "catch",
    "finally",
    "throw",
    "on",
    "onClipEvent",
    "ifFrameLoaded",
    "tellTarget",
    "and",
    "or",
    "not",
    "eq",
    "ne",
    "lt",
    "gt",
    "le",
    "ge",
];
const RESERVED_AS2: &[&str] = &[
    "class",
    "interface",
    "import",
    "extends",
    "implements",
    "dynamic",
    "intrinsic",
    "static",
    "public",
    "private",
];

/// Whether `add` is an operator (legacy 5.5: up to SWF 7, in ActionScript 1.0 and 2.0 alike; a
/// syntax error after).
pub fn old_add(version: u8) -> bool {
    version <= 7
}

pub fn parse(
    src: &str,
    file: u32,
    mode: Mode,
    as1: bool,
    old_add: bool,
    include: Option<&mut IncludeLoader<'_>>,
) -> R<Vec<Stmt>> {
    parse_depth(src, file, mode, as1, old_add, include, 0)
}

fn parse_depth(
    src: &str,
    file: u32,
    mode: Mode,
    as1: bool,
    old_add: bool,
    include: Option<&mut IncludeLoader<'_>>,
    depth: u32,
) -> R<Vec<Stmt>> {
    let toks = lexer::tokenize(src).map_err(|e| {
        Error::new(
            e.code,
            e.msg,
            Pos {
                file,
                offset: e.pos,
            },
        )
    })?;
    let mut p = Parser {
        toks,
        i: 0,
        file,
        src,
        mode,
        as1,
        old_add,
        depth,
        typed_assign_ok: false,
    };
    let mut inc = include;
    p.program(&mut inc)
}

impl<'a> Parser<'a> {
    fn pos(&self) -> Pos {
        Pos {
            file: self.file,
            offset: self.toks[self.i].start,
        }
    }
    fn pos_at(&self, i: usize) -> Pos {
        Pos {
            file: self.file,
            offset: self.toks[i.min(self.toks.len() - 1)].start,
        }
    }
    fn prev_end(&self) -> u32 {
        if self.i == 0 {
            0
        } else {
            self.toks[self.i - 1].end
        }
    }
    fn peek(&self) -> &Tok {
        &self.toks[self.i].tok
    }
    fn peek_at(&self, n: usize) -> &Tok {
        &self.toks[(self.i + n).min(self.toks.len() - 1)].tok
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.i].tok.clone();
        if self.i < self.toks.len() - 1 {
            self.i += 1;
        }
        t
    }
    fn is(&self, p: &str) -> bool {
        matches!(self.peek(), Tok::Punct(q) if *q == p)
    }
    fn is_at(&self, n: usize, p: &str) -> bool {
        matches!(self.peek_at(n), Tok::Punct(q) if *q == p)
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == k)
    }
    fn eat(&mut self, p: &str) -> bool {
        if self.is(p) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        if self.is_kw(k) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn err<T>(&self, msg: impl Into<String>) -> R<T> {
        Err(Error::new(Code::Syntax, msg, self.pos()))
    }
    /// Takes a binary or assignment operator, which something has to follow.
    fn operator(&mut self) -> R<()> {
        let name = match self.peek() {
            Tok::Punct(p) => p.to_string(),
            Tok::Ident(s) => s.to_string(),
            _ => String::new(),
        };
        self.bump();
        if matches!(self.peek(), Tok::Punct(";" | ")" | "}" | "]" | "," | ":")) {
            return self.err(format!("Operator '{name}' must be followed by an operand"));
        }
        Ok(())
    }
    fn unexpected<T>(&self) -> R<T> {
        match self.peek() {
            Tok::Eof => self.err("Unexpected end of script"),
            Tok::Punct("@") => self.err("Syntax error."),
            Tok::Punct(p) => self.err(format!("Unexpected '{p}' encountered")),
            _ => self.err("Syntax error."),
        }
    }
    fn expect(&mut self, p: &str) -> R<()> {
        if self.eat(p) {
            Ok(())
        } else {
            match p {
                ")" => self.err("')' expected"),
                "(" => self.err("'(' expected"),
                "{" => self.err("'{' expected"),
                "}" => self.err("'}' expected"),
                "]" => self.err("']' expected"),
                ":" => self.err("':' expected"),
                ";" => self.err("';' expected"),
                _ => self.unexpected(),
            }
        }
    }
    fn reserved(&self, word: &str) -> bool {
        RESERVED.contains(&word)
            || !self.as1 && RESERVED_AS2.contains(&word)
            || self.old_add && word == "add"
    }
    fn ident(&mut self) -> R<String> {
        self.name("Identifier expected")
    }
    /// A name that isn't a reserved word, or the error `expected`.
    fn name(&mut self, expected: &str) -> R<String> {
        match self.peek().clone() {
            Tok::Ident(s) if !self.reserved(&s) => {
                self.bump();
                Ok(s)
            }
            _ => self.err(expected),
        }
    }
    /// What legacy 5.5 says of a reserved word that starts a statement it can't start.
    fn misplaced(&self, word: &str) -> Option<String> {
        Some(match word {
            "class" => {
                "Classes may only be defined in external ActionScript 2.0 class scripts.".into()
            }
            "interface" => {
                "Interfaces may only be defined in external ActionScript 2.0 class scripts.".into()
            }
            "static" | "public" | "private" => "Attribute used outside class.".into(),
            "dynamic" | "intrinsic" => "A class attribute was used incorrectly.".into(),
            "case" | "default" => {
                "'case' statements can only be used inside of a 'switch' statement".into()
            }
            "catch" | "finally" => "This exception clause is placed improperly.".into(),
            "on" => "Mouse events are permitted only for button instances".into(),
            "onClipEvent" => "Clip events are permitted only for movie clip instances".into(),
            "extends" | "implements" | "in" | "instanceof" | "and" | "or" | "eq" | "ne" | "lt"
            | "gt" | "le" | "ge" => format!("Unexpected '{word}' encountered"),
            _ => return None,
        })
    }
    /// Any identifier, reserved words included (packages in `import`).
    fn any_ident(&mut self) -> Option<String> {
        match self.peek().clone() {
            Tok::Ident(s) => {
                self.bump();
                Some(s)
            }
            _ => None,
        }
    }
    fn semi(&mut self) {
        self.eat(";");
    }

    /// After an expression statement: a `;`, a line break, `}` or the end must follow.
    fn end_of_statement(&mut self) -> R<()> {
        if self.eat(";")
            || self.is("}")
            || matches!(self.peek(), Tok::Eof | Tok::Directive(..))
            || self.toks[self.i].nl_before
        {
            return Ok(());
        }
        self.err("Syntax error.")
    }

    fn program(&mut self, inc: &mut Option<&mut IncludeLoader<'_>>) -> R<Vec<Stmt>> {
        let mut out = Vec::new();
        while !matches!(self.peek(), Tok::Eof) {
            self.statement_into(&mut out, inc, true)?;
        }
        Ok(out)
    }

    /// Parses one statement and appends it (an `#include` appends the included statements).
    fn statement_into(
        &mut self,
        out: &mut Vec<Stmt>,
        inc: &mut Option<&mut IncludeLoader<'_>>,
        top: bool,
    ) -> R<()> {
        if let Tok::Directive(name, rest) = self.peek().clone() {
            let pos = self.pos();
            match name.as_str() {
                "include" => {
                    self.bump();
                    let r = rest.trim();
                    let fname = if r.len() >= 2
                        && r.starts_with('"')
                        && r.ends_with('"')
                        && !r[1..r.len() - 1].contains('"')
                    {
                        r[1..r.len() - 1].to_string()
                    } else {
                        return Err(Error::new(
                            Code::Directive,
                            "Malformed #include directive",
                            pos,
                        ));
                    };
                    if self.depth > 32 {
                        return Err(Error::new(
                            Code::Directive,
                            "Too many nested #include directives",
                            pos,
                        ));
                    }
                    let Some(loader) = inc.as_deref_mut() else {
                        return Err(Error::new(
                            Code::IncludeNotFound,
                            format!("Error opening include file {fname}: File not found."),
                            pos,
                        ));
                    };
                    let (fid, text) = loader(&fname, pos)?;
                    let mode = if self.mode == Mode::ClassFile {
                        Mode::ClassFile
                    } else {
                        Mode::Include
                    };
                    let stmts = parse_depth(
                        &text,
                        fid,
                        mode,
                        self.as1,
                        self.old_add,
                        Some(loader),
                        self.depth + 1,
                    )?;
                    out.extend(stmts);
                    return Ok(());
                }
                "initclip" if top => {
                    self.bump();
                    let order = if rest.is_empty() {
                        None
                    } else {
                        match rest.parse::<u32>() {
                            Ok(n) => Some(n),
                            Err(_) => {
                                return Err(Error::new(
                                    Code::Directive,
                                    "Malformed #initclip directive",
                                    pos,
                                ));
                            }
                        }
                    };
                    let mut body = Vec::new();
                    loop {
                        match self.peek() {
                            Tok::Directive(n, _) if n == "endinitclip" => {
                                self.bump();
                                break;
                            }
                            Tok::Eof => {
                                return Err(Error::new(
                                    Code::Directive,
                                    "#initclip without matching #endinitclip",
                                    pos,
                                ));
                            }
                            _ => self.statement_into(&mut body, inc, false)?,
                        }
                    }
                    let end = self.prev_end();
                    out.push(Stmt {
                        kind: StmtKind::InitClip(order, body),
                        pos,
                        end,
                    });
                    return Ok(());
                }
                "strict" => {
                    self.bump();
                    out.push(Stmt {
                        kind: StmtKind::Strict,
                        pos,
                        end: self.prev_end(),
                    });
                    return Ok(());
                }
                "endinitclip" => {
                    return Err(Error::new(Code::Directive, "Unexpected #endinitclip", pos));
                }
                _ => {
                    self.bump();
                    if matches!(self.peek(), Tok::Eof) {
                        return Ok(());
                    }
                    return Err(Error::new(Code::Directive, "Syntax error.", pos));
                }
            }
        }
        let s = self.statement(inc)?;
        out.push(s);
        Ok(())
    }

    fn block_body(&mut self, inc: &mut Option<&mut IncludeLoader<'_>>) -> R<Vec<Stmt>> {
        let open = self.pos();
        self.expect("{")?;
        let mut out = Vec::new();
        loop {
            if self.eat("}") {
                break;
            }
            if matches!(self.peek(), Tok::Eof) {
                return Err(Error::new(
                    Code::Syntax,
                    "Statement block must be terminated by '}'",
                    open,
                ));
            }
            self.statement_into(&mut out, inc, false)?;
        }
        Ok(out)
    }

    fn sub_statement(&mut self, inc: &mut Option<&mut IncludeLoader<'_>>) -> R<Stmt> {
        if matches!(self.peek(), Tok::Directive(..)) {
            let pos = self.pos();
            let mut v = Vec::new();
            self.statement_into(&mut v, inc, false)?;
            let end = self.prev_end();
            return Ok(Stmt {
                kind: StmtKind::Block(v),
                pos,
                end,
            });
        }
        self.statement(inc)
    }

    fn statement(&mut self, inc: &mut Option<&mut IncludeLoader<'_>>) -> R<Stmt> {
        let pos = self.pos();
        let kind = self.statement_kind(inc, pos)?;
        Ok(Stmt {
            kind,
            pos,
            end: self.prev_end(),
        })
    }

    fn statement_kind(
        &mut self,
        inc: &mut Option<&mut IncludeLoader<'_>>,
        pos: Pos,
    ) -> R<StmtKind> {
        if self.is("{") {
            return Ok(StmtKind::Block(self.block_body(inc)?));
        }
        if self.eat(";") {
            return Ok(StmtKind::Empty);
        }
        if self.is("}") {
            return self.err("Unexpected '}' encountered");
        }
        let kw = match self.peek() {
            Tok::Ident(s) => s.clone(),
            _ => String::new(),
        };
        match kw.as_str() {
            "var" => {
                self.bump();
                let v = self.var_decls(true)?;
                self.semi();
                Ok(StmtKind::Var(v))
            }
            "if" => {
                self.bump();
                self.expect("(")?;
                let c = self.expression()?;
                self.expect(")")?;
                let t = self.sub_statement(inc)?;
                let e = if self.eat_kw("else") {
                    Some(Box::new(self.sub_statement(inc)?))
                } else {
                    None
                };
                Ok(StmtKind::If(c, Box::new(t), e))
            }
            "while" => {
                self.bump();
                self.expect("(")?;
                let c = self.expression()?;
                self.expect(")")?;
                let b = self.sub_statement(inc)?;
                Ok(StmtKind::While(c, Box::new(b)))
            }
            "do" => {
                self.bump();
                let b = self.sub_statement(inc)?;
                if !self.eat_kw("while") {
                    return self.err("'while' expected");
                }
                self.expect("(")?;
                let c = self.expression()?;
                self.expect(")")?;
                self.semi();
                Ok(StmtKind::DoWhile(Box::new(b), c))
            }
            "for" => {
                self.bump();
                self.for_statement(inc)
            }
            "return" => {
                self.bump();
                let v = if self.is(";") || self.is("}") || matches!(self.peek(), Tok::Eof) {
                    None
                } else {
                    Some(self.expression()?)
                };
                self.semi();
                Ok(StmtKind::Return(v))
            }
            "break" => {
                self.bump();
                self.semi();
                Ok(StmtKind::Break)
            }
            "continue" => {
                self.bump();
                self.semi();
                Ok(StmtKind::Continue)
            }
            "throw" => {
                self.bump();
                let e = self.expression()?;
                self.semi();
                Ok(StmtKind::Throw(e))
            }
            "switch" => {
                self.bump();
                self.expect("(")?;
                let v = self.expression()?;
                self.expect(")")?;
                self.expect("{")?;
                let mut cases = Vec::new();
                while !self.eat("}") {
                    let cpos = self.pos();
                    let test = if self.eat_kw("case") {
                        Some(self.expression()?)
                    } else if self.eat_kw("default") {
                        None
                    } else if matches!(self.peek(), Tok::Eof) {
                        return self.err("Statement block must be terminated by '}'");
                    } else {
                        return self.err("'case' or 'default' expected");
                    };
                    self.expect(":")?;
                    let mut body = Vec::new();
                    while !(self.is_kw("case")
                        || self.is_kw("default")
                        || self.is("}")
                        || matches!(self.peek(), Tok::Eof))
                    {
                        self.statement_into(&mut body, inc, false)?;
                    }
                    cases.push(Case {
                        test,
                        body,
                        pos: cpos,
                    });
                }
                Ok(StmtKind::Switch(v, cases))
            }
            "try" => {
                self.bump();
                let body = self.block_body(inc)?;
                let mut catches = Vec::new();
                let mut finally = None;
                while self.is_kw("catch") {
                    let cpos = self.pos();
                    self.bump();
                    self.expect("(")?;
                    let name = self.ident()?;
                    let ty = if self.eat(":") {
                        Some(self.type_ref()?)
                    } else {
                        None
                    };
                    self.expect(")")?;
                    let b = self.block_body(inc)?;
                    catches.push(Catch {
                        name,
                        ty,
                        body: b,
                        pos: cpos,
                    });
                }
                if self.eat_kw("finally") {
                    finally = Some(self.block_body(inc)?);
                }
                if catches.is_empty() && finally.is_none() {
                    return self.err("'catch' or 'finally' expected");
                }
                Ok(StmtKind::Try(body, catches, finally))
            }
            "with" => {
                self.bump();
                self.expect("(")?;
                let o = self.expression()?;
                self.expect(")")?;
                let b = self.sub_statement(inc)?;
                Ok(StmtKind::With(o, Box::new(b)))
            }
            "tellTarget" if self.is_at(1, "(") => {
                self.bump();
                self.expect("(")?;
                let t = self.expression()?;
                self.expect(")")?;
                let b = self.sub_statement(inc)?;
                Ok(StmtKind::TellTarget(t, Box::new(b)))
            }
            "ifFrameLoaded" if self.is_at(1, "(") => {
                self.bump();
                self.expect("(")?;
                let a = self.assign_expr()?;
                let (scene, frame) = if self.eat(",") {
                    (Some(a), self.assign_expr()?)
                } else {
                    (None, a)
                };
                self.expect(")")?;
                let b = self.sub_statement(inc)?;
                Ok(StmtKind::IfFrameLoaded(scene, frame, Box::new(b)))
            }
            "function" if matches!(self.peek_at(1), Tok::Ident(_)) => {
                self.bump();
                let f = self.function_rest(Some(pos), true, inc)?;
                Ok(StmtKind::Function(Box::new(f)))
            }
            "import" => {
                self.bump();
                let ipos = self.pos();
                let mut name = self
                    .any_ident()
                    .ok_or_else(|| Error::new(Code::Syntax, "Identifier expected", ipos))?;
                while self.eat(".") {
                    if self.eat("*") {
                        name.push_str(".*");
                        break;
                    }
                    let p = self.pos();
                    let n = self
                        .any_ident()
                        .ok_or_else(|| Error::new(Code::Syntax, "Identifier expected", p))?;
                    name.push('.');
                    name.push_str(&n);
                }
                self.semi();
                Ok(StmtKind::Import(name, ipos))
            }
            "class" | "interface" | "dynamic" | "intrinsic" if self.class_ahead() => {
                if self.mode != Mode::ClassFile {
                    let msg = if kw == "interface" {
                        "Interfaces may only be defined in external ActionScript 2.0 class scripts."
                    } else {
                        "Classes may only be defined in external ActionScript 2.0 class scripts."
                    };
                    return Err(Error::new(Code::ClassDefinition, msg, pos));
                }
                Ok(StmtKind::Class(Box::new(self.class_def(inc)?)))
            }
            "intrinsic" if matches!(self.peek_at(1), Tok::Ident(k) if k == "function" || k == "var") =>
            {
                // Top-level intrinsic declarations (toplevel.as): parsed and ignored.
                self.bump();
                if self.eat_kw("var") {
                    self.var_decls(true)?;
                    self.semi();
                } else {
                    self.bump();
                    let fpos = self.pos();
                    let n = self.ident()?;
                    let mut none = None;
                    self.function_sig_body(Some(n), fpos, false, &mut none)?;
                }
                Ok(StmtKind::Empty)
            }
            "on" if self.is_at(1, "(") && self.handler_ahead() => {
                self.bump();
                let evs = self.handler_events()?;
                let b = self.block_body(inc)?;
                Ok(StmtKind::On(evs, b))
            }
            "onClipEvent" if self.is_at(1, "(") => {
                self.bump();
                let evs = self.handler_events()?;
                let b = self.block_body(inc)?;
                Ok(StmtKind::OnClipEvent(evs, b))
            }
            _ => {
                if self.is("[") && self.mode == Mode::ClassFile {
                    // Metadata before a class.
                    self.skip_metadata()?;
                    return Ok(StmtKind::Empty);
                }
                if let Tok::Ident(word) = self.peek()
                    && self.reserved(word)
                    && let Some(msg) = self.misplaced(word)
                {
                    return self.err(msg);
                }
                self.typed_assign_ok = true;
                let e = self.expression()?;
                self.typed_assign_ok = false;
                self.end_of_statement()?;
                Ok(StmtKind::Expr(e))
            }
        }
    }

    fn class_ahead(&self) -> bool {
        let mut n = 0;
        while matches!(self.peek_at(n), Tok::Ident(s) if s == "dynamic" || s == "intrinsic") {
            n += 1;
        }
        matches!(self.peek_at(n), Tok::Ident(s) if s == "class" || s == "interface")
            && matches!(self.peek_at(n + 1), Tok::Ident(_))
    }

    /// `on (` followed by event names and `)` then `{`.
    fn handler_ahead(&self) -> bool {
        let mut n = 2;
        loop {
            match self.peek_at(n) {
                Tok::Punct(")") => return matches!(self.peek_at(n + 1), Tok::Punct("{")),
                Tok::Eof => return false,
                Tok::Punct("{") | Tok::Punct("}") | Tok::Punct(";") => return false,
                _ => n += 1,
            }
        }
    }

    fn handler_events(&mut self) -> R<Vec<HandlerEvent>> {
        self.expect("(")?;
        let mut evs = Vec::new();
        loop {
            let pos = self.pos();
            let name = match self.bump() {
                Tok::Ident(s) => s,
                _ => return Err(Error::new(Code::Handler, "Syntax error.", pos)),
            };
            let key = if name.eq_ignore_ascii_case("keyPress") {
                match self.peek().clone() {
                    Tok::Str(s) => {
                        self.bump();
                        Some(s)
                    }
                    _ => return Err(Error::new(Code::Handler, "Syntax error.", pos)),
                }
            } else {
                None
            };
            evs.push(HandlerEvent { name, key, pos });
            if self.eat(",") {
                continue;
            }
            self.expect(")")?;
            break;
        }
        Ok(evs)
    }

    fn skip_metadata(&mut self) -> R<()> {
        let mut depth = 0;
        loop {
            match self.bump() {
                Tok::Punct("[") => depth += 1,
                Tok::Punct("]") => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                Tok::Eof => return self.err("']' expected"),
                _ => {}
            }
        }
    }

    fn type_ref(&mut self) -> R<TypeRef> {
        let pos = self.pos();
        let mut name = match self.peek().clone() {
            // (It is `Void`.)
            Tok::Ident(s) if s == "void" => {
                return self.err("A type identifier is expected after the ':'.");
            }
            Tok::Ident(s) => {
                self.bump();
                s
            }
            _ => return self.err("Type name expected"),
        };
        while self.is(".") && matches!(self.peek_at(1), Tok::Ident(_)) {
            self.bump();
            if let Tok::Ident(s) = self.bump() {
                name.push('.');
                name.push_str(&s);
            }
        }
        Ok(TypeRef { name, pos })
    }

    fn var_decls(&mut self, allow_in: bool) -> R<Vec<VarDecl>> {
        let mut v = Vec::new();
        loop {
            let pos = self.pos();
            let name = self.ident()?;
            let ty = if self.eat(":") {
                Some(self.type_ref()?)
            } else {
                None
            };
            let init = if self.eat("=") {
                Some(self.assign_expr_in(allow_in)?)
            } else {
                None
            };
            v.push(VarDecl {
                name,
                ty,
                init,
                pos,
            });
            if !self.eat(",") {
                break;
            }
        }
        Ok(v)
    }

    fn for_statement(&mut self, inc: &mut Option<&mut IncludeLoader<'_>>) -> R<StmtKind> {
        self.expect("(")?;
        // for (var x in o) / for (x in o)
        if self.is_kw("var") {
            let save = self.i;
            self.bump();
            let pos = self.pos();
            let name = self.ident()?;
            let ty = if self.eat(":") {
                Some(self.type_ref()?)
            } else {
                None
            };
            if self.eat_kw("in") {
                let o = self.expression()?;
                self.expect(")")?;
                let b = self.sub_statement(inc)?;
                return Ok(StmtKind::ForIn(
                    ForInVar::Var(VarDecl {
                        name,
                        ty,
                        init: None,
                        pos,
                    }),
                    o,
                    Box::new(b),
                ));
            }
            self.i = save;
        } else if !self.is(";") {
            let save = self.i;
            let lhs = self.unary()?;
            if self.eat_kw("in") {
                let o = self.expression()?;
                self.expect(")")?;
                let b = self.sub_statement(inc)?;
                return Ok(StmtKind::ForIn(ForInVar::Expr(lhs), o, Box::new(b)));
            }
            self.i = save;
        }
        let init = if self.is(";") {
            None
        } else if self.eat_kw("var") {
            Some(ForInit::Var(self.var_decls(false)?))
        } else {
            self.typed_assign_ok = true;
            let e = self.expression_in(false)?;
            self.typed_assign_ok = false;
            Some(ForInit::Expr(e))
        };
        self.expect(";")?;
        let cond = if self.is(";") {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect(";")?;
        let upd = if self.is(")") {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect(")")?;
        let b = self.sub_statement(inc)?;
        Ok(StmtKind::For(init, cond, upd, Box::new(b)))
    }

    /// After `function`: `[name] (params) [:type] { body }`.
    fn function_rest(
        &mut self,
        pos: Option<Pos>,
        need_name: bool,
        inc: &mut Option<&mut IncludeLoader<'_>>,
    ) -> R<Function> {
        let pos = pos.unwrap_or_else(|| self.pos());
        let name = if need_name || matches!(self.peek(), Tok::Ident(_)) {
            Some(self.name("Function name expected")?)
        } else {
            None
        };
        self.function_sig_body(name, pos, true, inc)
    }

    fn function_sig_body(
        &mut self,
        name: Option<String>,
        pos: Pos,
        need_body: bool,
        inc: &mut Option<&mut IncludeLoader<'_>>,
    ) -> R<Function> {
        self.expect("(")?;
        let mut params = Vec::new();
        if !self.eat(")") {
            loop {
                let ppos = self.pos();
                let n = self.name("Parameter name expected")?;
                let ty = if self.eat(":") {
                    Some(self.type_ref()?)
                } else {
                    None
                };
                params.push(Param {
                    name: n,
                    ty,
                    pos: ppos,
                });
                if self.eat(",") {
                    continue;
                }
                if !self.eat(")") {
                    return self.err("')' or ',' expected");
                }
                break;
            }
        }
        let ret = if self.eat(":") {
            Some(self.type_ref()?)
        } else {
            None
        };
        let body = if self.is("{") {
            Some(self.block_body(inc)?)
        } else if need_body {
            return self.err("'{' expected");
        } else {
            self.semi();
            None
        };
        Ok(Function {
            name,
            params,
            ret,
            body,
            pos,
            end: self.prev_end(),
        })
    }

    fn class_def(&mut self, inc: &mut Option<&mut IncludeLoader<'_>>) -> R<ClassDef> {
        let pos = self.pos();
        let mut is_dynamic = false;
        let mut is_intrinsic = false;
        loop {
            if self.eat_kw("dynamic") {
                is_dynamic = true;
            } else if self.eat_kw("intrinsic") {
                is_intrinsic = true;
            } else {
                break;
            }
        }
        let is_interface = self.is_kw("interface");
        self.bump();
        let name = self.type_ref()?.name;
        let mut extends = None;
        let mut implements = Vec::new();
        loop {
            let at = self.pos();
            if self.eat_kw("extends") {
                if extends.is_some() || !is_interface && !implements.is_empty() {
                    return Err(Error::new(
                        Code::ClassDefinition,
                        "The 'extends' clause must appear before the 'implements' clause.",
                        at,
                    ));
                }
                if is_interface {
                    loop {
                        implements.push(self.type_ref()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                } else {
                    extends = Some(self.type_ref()?);
                }
            } else if self.eat_kw("implements") {
                loop {
                    implements.push(self.type_ref()?);
                    if !self.eat(",") {
                        break;
                    }
                }
            } else {
                break;
            }
        }
        let open = self.pos();
        self.expect("{")?;
        let members = self.class_members(is_interface, is_intrinsic, open, false, inc)?;
        Ok(ClassDef {
            name,
            is_interface,
            is_dynamic,
            is_intrinsic,
            extends,
            implements,
            members,
            pos,
            end: self.prev_end(),
        })
    }

    /// A class body's members up to its `}` (with `to_eof`, an included file's, to its end).
    /// An `#include` in a class body brings in the included file's members (legacy 5.5's
    /// components: `mx.core.UIObject` includes `ComponentVersion.as`, `static var version`).
    fn class_members(
        &mut self,
        is_interface: bool,
        is_intrinsic: bool,
        open: Pos,
        to_eof: bool,
        inc: &mut Option<&mut IncludeLoader<'_>>,
    ) -> R<Vec<Member>> {
        let mut members = Vec::new();
        loop {
            if to_eof && matches!(self.peek(), Tok::Eof) {
                break;
            }
            if !to_eof && self.eat("}") {
                break;
            }
            if matches!(self.peek(), Tok::Eof) {
                return Err(Error::new(
                    Code::Syntax,
                    "Statement block must be terminated by '}'",
                    open,
                ));
            }
            if self.eat(";") {
                continue;
            }
            if self.is("[") {
                self.skip_metadata()?;
                continue;
            }
            if let Tok::Directive(n, rest) = self.peek().clone()
                && n == "include"
            {
                let pos = self.pos();
                self.bump();
                let r = rest.trim();
                let fname = if r.len() >= 2 && r.starts_with('"') && r.ends_with('"') {
                    r[1..r.len() - 1].to_string()
                } else {
                    return Err(Error::new(
                        Code::Directive,
                        "Malformed #include directive",
                        pos,
                    ));
                };
                if self.depth > 32 {
                    return Err(Error::new(
                        Code::Directive,
                        "Too many nested #include directives",
                        pos,
                    ));
                }
                let Some(loader) = inc.as_deref_mut() else {
                    // No loader (a syntax check): skipped.
                    continue;
                };
                let (fid, text) = loader(&fname, pos)?;
                let toks = lexer::tokenize(&text).map_err(|e| {
                    Error::new(
                        e.code,
                        e.msg,
                        Pos {
                            file: fid,
                            offset: e.pos,
                        },
                    )
                })?;
                let mut sub = Parser {
                    toks,
                    i: 0,
                    file: fid,
                    src: &text,
                    mode: self.mode,
                    as1: self.as1,
                    old_add: self.old_add,
                    depth: self.depth + 1,
                    typed_assign_ok: false,
                };
                let mut sub_inc: Option<&mut IncludeLoader<'_>> = Some(loader);
                members.extend(sub.class_members(
                    is_interface,
                    is_intrinsic,
                    pos,
                    true,
                    &mut sub_inc,
                )?);
                continue;
            }
            let mpos = self.pos();
            let mut mods = Modifiers::default();
            loop {
                if self.eat_kw("static") {
                    mods.is_static = true;
                } else if self.eat_kw("public") {
                    mods.is_public = true;
                } else if self.eat_kw("private") {
                    mods.is_private = true;
                } else {
                    break;
                }
            }
            if self.eat_kw("var") {
                for v in self.var_decls(true)? {
                    members.push(Member {
                        mods: mods.clone(),
                        kind: MemberKind::Var(v),
                        pos: mpos,
                    });
                }
                self.semi();
            } else if self.eat_kw("function") {
                let fpos = self.pos();
                let accessor = match self.peek() {
                    Tok::Ident(s)
                        if (s == "get" || s == "set")
                            && matches!(self.peek_at(1), Tok::Ident(_)) =>
                    {
                        Some(s.clone())
                    }
                    _ => None,
                };
                if accessor.is_some() {
                    self.bump();
                }
                let n = match self.bump() {
                    Tok::Ident(s) => s,
                    _ => return Err(Error::new(Code::Syntax, "Identifier expected", fpos)),
                };
                let need_body = !(is_interface || is_intrinsic);
                let f = self.function_sig_body(Some(n), fpos, need_body, inc)?;
                let kind = match accessor.as_deref() {
                    Some("get") => MemberKind::Getter(f),
                    Some("set") => MemberKind::Setter(f),
                    _ => MemberKind::Method(f),
                };
                members.push(Member {
                    mods,
                    kind,
                    pos: mpos,
                });
            } else if matches!(self.peek(), Tok::Ident(_)) {
                return self.err("This statement is not permitted in a class definition.");
            } else {
                return self.unexpected();
            }
        }
        Ok(members)
    }

    // ---- expressions ----

    pub fn expression(&mut self) -> R<Expr> {
        self.expression_in(true)
    }

    fn expression_in(&mut self, allow_in: bool) -> R<Expr> {
        let pos = self.pos();
        let e = self.assign_expr_in(allow_in)?;
        if self.is(",") {
            let mut v = vec![e];
            while self.eat(",") {
                v.push(self.assign_expr_in(allow_in)?);
            }
            let end = self.prev_end();
            return Ok(Expr::new(ExprKind::Seq(v), pos, end));
        }
        Ok(e)
    }

    fn assign_expr(&mut self) -> R<Expr> {
        self.assign_expr_in(true)
    }

    fn assign_expr_in(&mut self, allow_in: bool) -> R<Expr> {
        let pos = self.pos();
        let lhs = self.cond_expr(allow_in)?;
        // `x:Type = v` without `var` at the start of a statement (legacy 5.5 accepts it; the type
        // is ignored).
        let typed_ok = std::mem::take(&mut self.typed_assign_ok);
        if typed_ok
            && matches!(lhs.kind, ExprKind::Ident(_))
            && self.is(":")
            && matches!(self.peek_at(1), Tok::Ident(_))
        {
            let save = self.i;
            self.bump();
            let _ = self.type_ref()?;
            if !self.is("=") {
                self.i = save;
            }
        }
        let op = match self.peek() {
            Tok::Punct(p) => match *p {
                "=" => Some(None),
                "+=" => Some(Some(BinOp::Add)),
                "-=" => Some(Some(BinOp::Sub)),
                "*=" => Some(Some(BinOp::Mul)),
                "/=" => Some(Some(BinOp::Div)),
                "%=" => Some(Some(BinOp::Mod)),
                "<<=" => Some(Some(BinOp::Shl)),
                ">>=" => Some(Some(BinOp::Shr)),
                ">>>=" => Some(Some(BinOp::UShr)),
                "&=" => Some(Some(BinOp::BitAnd)),
                "|=" => Some(Some(BinOp::BitOr)),
                "^=" => Some(Some(BinOp::BitXor)),
                _ => None,
            },
            _ => None,
        };
        if let Some(op) = op {
            if !matches!(
                lhs.kind,
                ExprKind::Ident(_)
                    | ExprKind::This
                    | ExprKind::Member(..)
                    | ExprKind::Index(..)
                    | ExprKind::Path(_)
                    | ExprKind::Call(..)
            ) {
                return self.err("Left side of assignment operator must be variable or property.");
            }
            self.operator()?;
            let rhs = self.assign_expr_in(allow_in)?;
            let end = self.prev_end();
            return Ok(Expr::new(
                ExprKind::Assign(op, Box::new(lhs), Box::new(rhs)),
                pos,
                end,
            ));
        }
        Ok(lhs)
    }

    fn cond_expr(&mut self, allow_in: bool) -> R<Expr> {
        let pos = self.pos();
        let c = self.binary(1, allow_in)?;
        if self.eat("?") {
            let a = self.assign_expr_in(true)?;
            self.expect(":")?;
            let b = self.assign_expr_in(allow_in)?;
            let end = self.prev_end();
            return Ok(Expr::new(
                ExprKind::Cond(Box::new(c), Box::new(a), Box::new(b)),
                pos,
                end,
            ));
        }
        Ok(c)
    }

    /// The binary operator at the current token and its precedence level.
    fn binop(&self, allow_in: bool) -> Option<(u8, Result<BinOp, LogicOp>)> {
        use BinOp::*;
        let r = match self.peek() {
            Tok::Punct(p) => match *p {
                "||" => (1, Err(LogicOp::Or)),
                "&&" => (2, Err(LogicOp::And)),
                "|" => (3, Ok(BitOr)),
                "^" => (4, Ok(BitXor)),
                "&" => (5, Ok(BitAnd)),
                "==" => (6, Ok(Eq)),
                "!=" => (6, Ok(Ne)),
                "===" => (6, Ok(StrictEq)),
                "!==" => (6, Ok(StrictNe)),
                "<" => (7, Ok(Lt)),
                ">" => (7, Ok(Gt)),
                "<=" => (7, Ok(Le)),
                ">=" => (7, Ok(Ge)),
                "<<" => (8, Ok(Shl)),
                ">>" => (8, Ok(Shr)),
                ">>>" => (8, Ok(UShr)),
                "+" => (9, Ok(Add)),
                "-" => (9, Ok(Sub)),
                "*" => (10, Ok(Mul)),
                "/" => (10, Ok(Div)),
                "%" => (10, Ok(Mod)),
                _ => return None,
            },
            Tok::Ident(s) => match s.as_str() {
                "or" => (1, Ok(OldOr)),
                "and" => (2, Ok(OldAnd)),
                "eq" => (6, Ok(StrEq)),
                "ne" => (6, Ok(StrNe)),
                "lt" => (6, Ok(StrLt)),
                "gt" => (6, Ok(StrGt)),
                "le" => (6, Ok(StrLe)),
                "ge" => (6, Ok(StrGe)),
                "instanceof" => (7, Ok(InstanceOf)),
                "add" if self.old_add => (9, Ok(StrAdd)),
                "in" if allow_in => return None,
                _ => return None,
            },
            _ => return None,
        };
        Some(r)
    }

    fn binary(&mut self, min: u8, allow_in: bool) -> R<Expr> {
        let pos = self.pos();
        let mut lhs = self.unary()?;
        while let Some((prec, op)) = self.binop(allow_in) {
            if prec < min {
                break;
            }
            self.operator()?;
            let rhs = self.binary(prec + 1, allow_in)?;
            let end = self.prev_end();
            lhs = match op {
                Ok(b) => Expr::new(ExprKind::Binary(b, Box::new(lhs), Box::new(rhs)), pos, end),
                Err(l) => Expr::new(ExprKind::Logical(l, Box::new(lhs), Box::new(rhs)), pos, end),
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> R<Expr> {
        let pos = self.pos();
        let op = match self.peek() {
            Tok::Punct("-") => Some(UnOp::Neg),
            Tok::Punct("+") => Some(UnOp::Plus),
            Tok::Punct("!") => Some(UnOp::Not),
            Tok::Punct("~") => Some(UnOp::BitNot),
            Tok::Ident(s) if s == "typeof" => Some(UnOp::TypeOf),
            Tok::Ident(s) if s == "void" => Some(UnOp::Void),
            Tok::Ident(s) if s == "not" => Some(UnOp::Not),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let e = self.unary()?;
            let end = self.prev_end();
            return Ok(Expr::new(ExprKind::Unary(op, Box::new(e)), pos, end));
        }
        if self.is_kw("delete") {
            self.bump();
            let e = self.unary()?;
            let end = self.prev_end();
            return Ok(Expr::new(ExprKind::Delete(Box::new(e)), pos, end));
        }
        if self.is("++") || self.is("--") {
            let inc = self.is("++");
            self.bump();
            let e = self.unary()?;
            let end = self.prev_end();
            return Ok(Expr::new(
                ExprKind::Update {
                    inc,
                    prefix: true,
                    target: Box::new(e),
                },
                pos,
                end,
            ));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> R<Expr> {
        let pos = self.pos();
        let e = self.call_expr()?;
        if (self.is("++") || self.is("--")) && !self.toks[self.i].nl_before {
            let inc = self.is("++");
            self.bump();
            let end = self.prev_end();
            return Ok(Expr::new(
                ExprKind::Update {
                    inc,
                    prefix: false,
                    target: Box::new(e),
                },
                pos,
                end,
            ));
        }
        Ok(e)
    }

    fn arguments(&mut self) -> R<Vec<Expr>> {
        self.expect("(")?;
        let mut a = Vec::new();
        if self.eat(")") {
            return Ok(a);
        }
        loop {
            a.push(self.assign_expr()?);
            if self.eat(",") {
                continue;
            }
            if !self.eat(")") {
                return self.err("')' or ',' expected");
            }
            return Ok(a);
        }
    }

    fn member_name(&mut self) -> R<String> {
        self.name("Expected a field name after '.' operator.")
    }

    fn call_expr(&mut self) -> R<Expr> {
        let pos = self.pos();
        let mut e = if self.is_kw("new") {
            self.new_expr()?
        } else {
            self.primary()?
        };
        loop {
            if self.eat(".") {
                let n = self.member_name()?;
                let end = self.prev_end();
                e = Expr::new(ExprKind::Member(Box::new(e), n), pos, end);
            } else if self.is("[") {
                self.bump();
                let i = self.expression()?;
                self.expect("]")?;
                let end = self.prev_end();
                e = Expr::new(ExprKind::Index(Box::new(e), Box::new(i)), pos, end);
            } else if self.is("(") {
                let a = self.arguments()?;
                let end = self.prev_end();
                e = Expr::new(ExprKind::Call(Box::new(e), a), pos, end);
            } else {
                break;
            }
        }
        Ok(e)
    }

    /// `new Callee[.x][args]` — the callee is a member expression without calls.
    fn new_expr(&mut self) -> R<Expr> {
        let pos = self.pos();
        self.bump();
        let mut callee = if self.is_kw("new") {
            self.new_expr()?
        } else {
            self.primary()?
        };
        loop {
            if self.eat(".") {
                let n = self.member_name()?;
                let end = self.prev_end();
                callee = Expr::new(ExprKind::Member(Box::new(callee), n), pos, end);
            } else if self.is("[") {
                self.bump();
                let i = self.expression()?;
                self.expect("]")?;
                let end = self.prev_end();
                callee = Expr::new(ExprKind::Index(Box::new(callee), Box::new(i)), pos, end);
            } else {
                break;
            }
        }
        let args = if self.is("(") {
            self.arguments()?
        } else {
            Vec::new()
        };
        let end = self.prev_end();
        Ok(Expr::new(ExprKind::New(Box::new(callee), args), pos, end))
    }

    /// A SWF 4 slash path starting at the current token, if there is one.
    fn slash_path(&mut self) -> Option<String> {
        if !self.as1 {
            return None;
        }
        let start = self.toks[self.i].start as usize;
        let b = self.src.as_bytes();
        if !(b[start] == b'/' || b[start..].starts_with(b"../")) {
            return None;
        }
        let mut j = start;
        while j < b.len()
            && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'/' | b'.' | b'_' | b':' | b'$'))
        {
            j += 1;
        }
        // A trailing '.' belongs to a member access.
        while j > start && b[j - 1] == b'.' && !b[start..j].ends_with(b"..") {
            j -= 1;
        }
        let text = &self.src[start..j];
        if text == "/"
            && !b
                .get(j)
                .is_some_and(|c| c.is_ascii_whitespace() || *c == b';' || *c == b')')
        {
            return None;
        }
        while self.i < self.toks.len() - 1 && (self.toks[self.i].start as usize) < j {
            self.i += 1;
        }
        Some(text.to_string())
    }

    fn primary(&mut self) -> R<Expr> {
        let pos = self.pos();
        if let Some(p) = self.slash_path() {
            let end = self.prev_end();
            return Ok(Expr::new(ExprKind::Path(p), pos, end));
        }
        let t = self.peek().clone();
        let kind = match t {
            Tok::Num(v, raw) => {
                self.bump();
                ExprKind::Num(v, raw)
            }
            Tok::Str(s) => {
                self.bump();
                ExprKind::Str(s)
            }
            Tok::Punct("(") => {
                self.bump();
                let mut e = self.expression()?;
                self.expect(")")?;
                e.paren = true;
                return Ok(e);
            }
            Tok::Punct("[") => {
                self.bump();
                let mut v = Vec::new();
                if !self.eat("]") {
                    loop {
                        v.push(self.assign_expr()?);
                        if self.eat(",") {
                            if self.eat("]") {
                                break;
                            }
                            continue;
                        }
                        if !self.eat("]") {
                            return self.err("']' or ',' expected");
                        }
                        break;
                    }
                }
                ExprKind::Array(v)
            }
            Tok::Punct("{") => {
                self.bump();
                let mut v = Vec::new();
                if !self.eat("}") {
                    loop {
                        let k = match self.bump() {
                            Tok::Ident(s) if !self.reserved(&s) => s,
                            Tok::Str(s) => s,
                            Tok::Num(_, raw) => raw,
                            _ => {
                                return Err(Error::new(
                                    Code::Syntax,
                                    "Identifier expected",
                                    self.pos_at(self.i - 1),
                                ));
                            }
                        };
                        self.expect(":")?;
                        let e = self.assign_expr()?;
                        v.push((k, e));
                        if self.eat(",") {
                            if self.eat("}") {
                                break;
                            }
                            continue;
                        }
                        if !self.eat("}") {
                            return self.err("'}' or ',' expected");
                        }
                        break;
                    }
                }
                ExprKind::Object(v)
            }
            Tok::Ident(s) => match s.as_str() {
                "true" => {
                    self.bump();
                    ExprKind::Bool(true)
                }
                "false" => {
                    self.bump();
                    ExprKind::Bool(false)
                }
                "null" => {
                    self.bump();
                    ExprKind::Null
                }
                "undefined" => {
                    self.bump();
                    ExprKind::Undefined
                }
                "this" => {
                    self.bump();
                    ExprKind::This
                }
                "super" => {
                    self.bump();
                    ExprKind::Super
                }
                "function" => {
                    self.bump();
                    let mut none = None;
                    let f = self.function_rest(Some(pos), false, &mut none)?;
                    ExprKind::Function(Box::new(f))
                }
                _ if self.reserved(&s) => return self.unexpected(),
                _ => {
                    self.bump();
                    ExprKind::Ident(s)
                }
            },
            _ => return self.unexpected(),
        };
        let end = self.prev_end();
        Ok(Expr::new(kind, pos, end))
    }
}

/// Parses a script for a syntax check only (includes are not followed).
pub fn check(src: &str, mode: Mode, as1: bool) -> R<Vec<Stmt>> {
    parse(src, 0, mode, as1, as1, None)
}
