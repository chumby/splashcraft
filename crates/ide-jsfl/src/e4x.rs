//! E4X and JavaScript 1.6 `for each` for a modern engine (PLAN §12a): a source-to-source
//! rewrite run before Boa sees a script. The XML objects themselves are `XML`/`XMLList` in
//! `e4x.js`; the rewrite turns E4X syntax into plain property accesses and calls on them:
//!
//! - XML literals (`<a b={x}>{y}</a>`, `<>…</>`) → `__e4x.lit([text…], [exprs…], kinds)`,
//!   the interpolated expressions rewritten too. Whether `<` starts a literal is decided as
//!   for a regular expression's `/`: by whether an expression is expected there.
//! - `x.@a`, `x.@*`, `x.@[e]` → `x["@a"]`, `x["@*"]`, `x["@" + (e)]`.
//! - `x..a`, `x..*`, `x..@a` → `x["..a"]`, `x["..*"]`, `x["..@a"]`; `x.*` → `x["*"]`.
//! - `x.(pred)` → a filter: `x[__e4x.F](function (__x) { with (__x) { return (pred); } })`,
//!   with a bare `@a` inside it → `__x["@a"]`.
//! - `for each (v in o)` → `for (v of __e4x.values(o))`.
//! - `default xml namespace = …` → an assignment to `__e4x.defaultNamespace` (namespaces are
//!   otherwise not supported).
//! - Then (`rewrite_add`) `a + b` → `__e4x.add(a, b)` where neither is a literal, so two XML
//!   values add up to an XMLList.
//!
//! Text outside these constructs is copied unchanged, so line numbers in errors still match
//! (a literal keeps its line breaks after the call).

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Ident,
    Num,
    Str,
    Punct,
    Regex,
    Template,
    Xml(String),
    Eof,
}

#[derive(Debug, Clone)]
struct Tok {
    kind: Kind,
    /// Where the whitespace and comments before the token start.
    lead: usize,
    start: usize,
    end: usize,
}

/// Punctuators, longest first.
const PUNCT: &[&str] = &[
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=",
    "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "<<", ">>", "**", "..", "::",
];

/// Keywords after which an expression starts.
const EXPR_KEYWORDS: &[&str] = &[
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "case",
    "do",
    "else",
    "yield",
    "await",
];

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$' || c == '\\'
}

fn is_ident_part(c: char) -> bool {
    is_ident_start(c) || c.is_ascii_digit() || c == '\u{200c}' || c == '\u{200d}'
}

struct Lexer<'a> {
    src: &'a str,
    i: usize,
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<char> {
        self.src[self.i..].chars().next()
    }

    fn at(&self, j: usize) -> Option<char> {
        self.src.get(j..).and_then(|s| s.chars().next())
    }

    fn starts(&self, s: &str) -> bool {
        self.src[self.i..].starts_with(s)
    }

    fn err<T>(&self, msg: &str) -> Result<T, String> {
        let line = self.src[..self.i].matches('\n').count() + 1;
        Err(format!("SyntaxError: {msg} (line {line})"))
    }

    fn skip_trivia(&mut self) -> Result<(), String> {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() || c == '\u{feff}' => self.i += c.len_utf8(),
                Some('/') if self.starts("//") => {
                    self.i = self.src[self.i..]
                        .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                        .map_or(self.src.len(), |n| self.i + n);
                }
                Some('/') if self.starts("/*") => match self.src[self.i + 2..].find("*/") {
                    Some(n) => self.i += n + 4,
                    None => return self.err("unterminated comment"),
                },
                _ => return Ok(()),
            }
        }
    }

    fn quoted(&mut self, q: char) -> Result<(), String> {
        self.i += q.len_utf8();
        while let Some(c) = self.peek() {
            self.i += c.len_utf8();
            if c == '\\' {
                if let Some(d) = self.peek() {
                    self.i += d.len_utf8();
                }
            } else if c == q {
                return Ok(());
            } else if (c == '\n' || c == '\r') && q != '`' {
                break;
            }
        }
        self.err("unterminated string literal")
    }

    fn template(&mut self) -> Result<(), String> {
        self.i += 1;
        while let Some(c) = self.peek() {
            self.i += c.len_utf8();
            match c {
                '\\' => {
                    if let Some(d) = self.peek() {
                        self.i += d.len_utf8();
                    }
                }
                '`' => return Ok(()),
                '$' if self.peek() == Some('{') => {
                    self.i += 1;
                    self.balanced_brace()?;
                }
                _ => {}
            }
        }
        self.err("unterminated template literal")
    }

    /// Past the `}` matching an already consumed `{`; returns the tokens' end before it.
    fn balanced_brace(&mut self) -> Result<usize, String> {
        let mut depth = 0usize;
        let mut prev: Option<Tok> = None;
        loop {
            let t = self.token(prev.as_ref())?;
            match (&t.kind, &self.src[t.start..t.end]) {
                (Kind::Eof, _) => return self.err("missing }"),
                (Kind::Punct, "{" | "(" | "[") => depth += 1,
                (Kind::Punct, "}") if depth == 0 => return Ok(t.start),
                (Kind::Punct, "}" | ")" | "]") => depth = depth.saturating_sub(1),
                _ => {}
            }
            prev = Some(t);
        }
    }

    fn regex(&mut self) -> Result<(), String> {
        self.i += 1;
        let mut class = false;
        loop {
            let Some(c) = self.peek() else {
                return self.err("unterminated regular expression");
            };
            self.i += c.len_utf8();
            match c {
                '\\' => {
                    if let Some(d) = self.peek() {
                        self.i += d.len_utf8();
                    }
                }
                '[' => class = true,
                ']' => class = false,
                '/' if !class => break,
                '\n' | '\r' => return self.err("unterminated regular expression"),
                _ => {}
            }
        }
        while self.peek().is_some_and(is_ident_part) {
            self.i += self.peek().map_or(1, char::len_utf8);
        }
        Ok(())
    }

    fn number(&mut self) {
        let s = &self.src[self.i..];
        if s.len() > 1
            && s.starts_with('0')
            && matches!(s.as_bytes()[1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
        {
            self.i += 2;
            while self
                .peek()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                self.i += 1;
            }
            return;
        }
        let digits = |l: &mut Self| {
            while l.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
                l.i += 1;
            }
        };
        digits(self);
        // One dot only: `1..toString()` is `1.` then `.toString`.
        if self.peek() == Some('.') {
            self.i += 1;
            digits(self);
        }
        if matches!(self.peek(), Some('e' | 'E'))
            && (self.at(self.i + 1).is_some_and(|c| c.is_ascii_digit())
                || (matches!(self.at(self.i + 1), Some('+' | '-'))
                    && self.at(self.i + 2).is_some_and(|c| c.is_ascii_digit())))
        {
            self.i += 2;
            digits(self);
        }
        if self.peek() == Some('n') {
            self.i += 1;
        }
    }

    /// The next token; `prev` decides whether `/` and `<` start literals.
    fn token(&mut self, prev: Option<&Tok>) -> Result<Tok, String> {
        let lead = self.i;
        self.skip_trivia()?;
        let start = self.i;
        let tok = |l: &Self, kind| Tok {
            kind,
            lead,
            start,
            end: l.i,
        };
        let Some(c) = self.peek() else {
            return Ok(tok(self, Kind::Eof));
        };
        let expr = expects_expr(self.src, prev);
        if is_ident_start(c) {
            while let Some(c) = self.peek().filter(|&c| is_ident_part(c)) {
                self.i += c.len_utf8();
                if c == '\\' && self.peek() == Some('u') {
                    self.i += 1;
                }
            }
            return Ok(tok(self, Kind::Ident));
        }
        if c.is_ascii_digit()
            || (c == '.' && self.at(self.i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            self.number();
            return Ok(tok(self, Kind::Num));
        }
        match c {
            '"' | '\'' => {
                self.quoted(c)?;
                return Ok(tok(self, Kind::Str));
            }
            '`' => {
                self.template()?;
                return Ok(tok(self, Kind::Template));
            }
            '/' if expr => {
                self.regex()?;
                return Ok(tok(self, Kind::Regex));
            }
            '<' if expr
                && self
                    .at(self.i + 1)
                    .is_some_and(|d| is_ident_start(d) || matches!(d, '>' | '!' | '?' | '{')) =>
            {
                let js = self.xml()?;
                return Ok(tok(self, Kind::Xml(js)));
            }
            _ => {}
        }
        let p = PUNCT
            .iter()
            .find(|p| self.starts(p))
            .map_or(c.len_utf8(), |p| p.len());
        self.i += p;
        Ok(tok(self, Kind::Punct))
    }

    /// An XML literal starting at `<`: the JavaScript that builds it.
    fn xml(&mut self) -> Result<String, String> {
        let from = self.i;
        let mut parts = vec![String::new()];
        let mut exprs: Vec<String> = Vec::new();
        let mut kinds = String::new();
        let mut depth = 0usize;
        // Copies source text into the current part.
        fn copy(parts: &mut [String], s: &str) {
            parts.last_mut().unwrap().push_str(s);
        }
        let mut embed = |l: &mut Self, kind: char, parts: &mut Vec<String>| -> Result<(), String> {
            l.i += 1;
            let start = l.i;
            let end = l.balanced_brace()?;
            exprs.push(rewrite(&l.src[start..end])?);
            kinds.push(kind);
            parts.push(String::new());
            Ok(())
        };
        loop {
            if depth > 0 && !self.starts("<") {
                // Content: text up to a tag or an interpolation.
                match self.peek() {
                    None => return self.err("unterminated XML literal"),
                    Some('{') => embed(self, 'c', &mut parts)?,
                    Some(c) => {
                        copy(&mut parts, &c.to_string());
                        self.i += c.len_utf8();
                    }
                }
                continue;
            }
            for (open, close) in [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")] {
                if self.starts(open) {
                    let Some(n) = self.src[self.i..].find(close) else {
                        return self.err("unterminated XML literal");
                    };
                    let end = self.i + n + close.len();
                    copy(&mut parts, &self.src[self.i..end]);
                    self.i = end;
                }
            }
            if !self.starts("<") {
                if depth == 0 {
                    break;
                }
                continue;
            }
            let closing = self.starts("</");
            let n = if closing { 2 } else { 1 };
            copy(&mut parts, &self.src[self.i..self.i + n]);
            self.i += n;
            // Inside a tag: names, attributes, interpolations, up to `>` or `/>`.
            let mut value_next = false;
            loop {
                match self.peek() {
                    None => return self.err("unterminated XML tag"),
                    Some('{') => {
                        embed(self, if value_next { 'a' } else { 'n' }, &mut parts)?;
                        value_next = false;
                    }
                    Some(q @ ('"' | '\'')) => {
                        let s = self.i;
                        self.quoted(q)?;
                        copy(&mut parts, &self.src[s..self.i]);
                        value_next = false;
                    }
                    Some('=') => {
                        copy(&mut parts, "=");
                        self.i += 1;
                        value_next = true;
                    }
                    Some('/') if self.starts("/>") => {
                        copy(&mut parts, "/>");
                        self.i += 2;
                        break;
                    }
                    Some('>') => {
                        copy(&mut parts, ">");
                        self.i += 1;
                        if closing {
                            depth = depth.saturating_sub(1);
                        } else {
                            depth += 1;
                        }
                        break;
                    }
                    Some(c) => {
                        copy(&mut parts, &c.to_string());
                        self.i += c.len_utf8();
                    }
                }
            }
            if depth == 0 {
                break;
            }
        }
        let lit = |s: &String| serde_json::to_string(s).unwrap_or_default();
        let lines = self.src[from..self.i].matches('\n').count();
        Ok(format!(
            "(__e4x.lit([{}], [{}], {:?}){})",
            parts.iter().map(lit).collect::<Vec<_>>().join(", "),
            exprs
                .iter()
                .map(|e| format!("({e})"))
                .collect::<Vec<_>>()
                .join(", "),
            kinds,
            "\n".repeat(lines),
        ))
    }
}

/// Whether an expression (so a regular expression or XML literal) can start after `prev`.
fn expects_expr(src: &str, prev: Option<&Tok>) -> bool {
    let Some(p) = prev else { return true };
    let text = &src[p.start..p.end];
    match p.kind {
        Kind::Punct => !matches!(text, ")" | "]" | "++" | "--"),
        Kind::Ident => EXPR_KEYWORDS.contains(&text),
        Kind::Eof => true,
        _ => false,
    }
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let mut l = Lexer { src, i: 0 };
    let mut out: Vec<Tok> = Vec::new();
    loop {
        let t = l.token(out.last())?;
        let eof = t.kind == Kind::Eof;
        out.push(t);
        if eof {
            return Ok(out);
        }
    }
}

/// Rewrites a script's E4X and `for each` into plain JavaScript (see the module docs).
pub fn rewrite(src: &str) -> Result<String, String> {
    // Most scripts have none of it: leave them alone.
    if !(src.contains('<')
        || src.contains('@')
        || src.contains("..")
        || src.contains(".*")
        || src.contains(".(")
        || src.contains("each")
        || src.contains("default")
        || src.contains("typeof"))
    {
        return Ok(src.to_owned());
    }
    let toks = lex(src)?;
    // Matching brackets.
    let mut pair = vec![usize::MAX; toks.len()];
    let mut stack = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if t.kind != Kind::Punct {
            continue;
        }
        match &src[t.start..t.end] {
            "(" | "[" | "{" => stack.push(i),
            ")" | "]" | "}" => {
                if let Some(o) = stack.pop() {
                    pair[o] = i;
                    pair[i] = o;
                }
            }
            _ => {}
        }
    }
    let mut out = String::with_capacity(src.len() + 64);
    let w = Writer {
        src,
        toks: &toks,
        pair: &pair,
    };
    w.emit(0, toks.len(), false, &mut out)?;
    Ok(out)
}

struct Writer<'a> {
    src: &'a str,
    toks: &'a [Tok],
    pair: &'a [usize],
}

impl Writer<'_> {
    fn text(&self, i: usize) -> &str {
        let t = &self.toks[i];
        &self.src[t.start..t.end]
    }

    fn lead(&self, i: usize) -> &str {
        let t = &self.toks[i];
        &self.src[t.lead..t.start]
    }

    fn is(&self, i: usize, kind: &Kind, text: &str) -> bool {
        i < self.toks.len() && self.toks[i].kind == *kind && self.text(i) == text
    }

    fn punct(&self, i: usize, text: &str) -> bool {
        self.is(i, &Kind::Punct, text)
    }

    fn ident(&self, i: usize) -> bool {
        i < self.toks.len() && self.toks[i].kind == Kind::Ident
    }

    fn close(&self, i: usize) -> Result<usize, String> {
        match self.pair.get(i) {
            Some(&c) if c != usize::MAX && c > i => Ok(c),
            _ => Err(format!("SyntaxError: unbalanced {:?}", self.text(i))),
        }
    }

    /// The end of a member/call chain starting at `k` (the operand of a unary operator), if
    /// it is one.
    fn operand(&self, k: usize) -> Result<Option<usize>, String> {
        let t = &self.toks[k];
        let mut j = match t.kind {
            Kind::Punct if matches!(self.text(k), "(" | "[") => self.close(k)? + 1,
            Kind::Ident
                if ![
                    "typeof", "new", "void", "delete", "function", "await", "yield",
                ]
                .contains(&self.text(k)) =>
            {
                k + 1
            }
            Kind::Num | Kind::Str | Kind::Template | Kind::Regex | Kind::Xml(_) => k + 1,
            _ => return Ok(None),
        };
        loop {
            if self.punct(j, ".") || self.punct(j, "..") || self.punct(j, "?.") {
                j += 1;
                if self.punct(j, "@") {
                    j += 1;
                }
                if self.punct(j, "(") || self.punct(j, "[") {
                    j = self.close(j)? + 1;
                } else if j < self.toks.len() && self.toks[j].kind != Kind::Eof {
                    j += 1;
                }
            } else if self.punct(j, "(") || self.punct(j, "[") {
                j = self.close(j)? + 1;
            } else {
                return Ok(Some(j));
            }
        }
    }

    /// Writes tokens `from..to`, rewritten; `filter`: inside a `.( … )` predicate.
    fn emit(&self, from: usize, to: usize, filter: bool, out: &mut String) -> Result<(), String> {
        let mut i = from;
        while i < to {
            let t = &self.toks[i];
            // for each (… in …)
            if self.is(i, &Kind::Ident, "for")
                && self.is(i + 1, &Kind::Ident, "each")
                && self.punct(i + 2, "(")
            {
                let close = self.close(i + 2)?;
                let mut j = i + 3;
                let mut at = None;
                while j < close {
                    if self.is(j, &Kind::Ident, "in") {
                        at = Some(j);
                        break;
                    }
                    j = if matches!(self.text(j), "(" | "[" | "{")
                        && self.toks[j].kind == Kind::Punct
                    {
                        self.close(j)? + 1
                    } else {
                        j + 1
                    };
                }
                let Some(at) = at else {
                    return Err("SyntaxError: for each without in".into());
                };
                out.push_str(self.lead(i));
                out.push_str("for");
                out.push_str(self.lead(i + 2));
                out.push('(');
                self.emit(i + 3, at, filter, out)?;
                out.push_str(self.lead(at));
                out.push_str("of");
                // The object's leading space goes before the call.
                let mut obj = String::new();
                self.emit(at + 1, close, filter, &mut obj)?;
                let sp = self.lead(at + 1);
                out.push_str(sp);
                out.push_str("__e4x.values(");
                out.push_str(&obj[sp.len()..]);
                out.push_str(self.lead(close));
                out.push_str("))");
                i = close + 1;
                continue;
            }
            // typeof gives "xml" for XML values.
            if self.is(i, &Kind::Ident, "typeof")
                && let Some(end) = self.operand(i + 1)?
            {
                let k = i + 1;
                out.push_str(self.lead(i));
                if end == k + 1 && self.ident(k) {
                    // A bare name may be undeclared: typeof must not throw.
                    let n = self.text(k);
                    out.push_str(&format!(
                        "(typeof {n} === \"object\" && __e4x.isXML({n}) ? \"xml\" : typeof {n})"
                    ));
                } else {
                    let mut e = String::new();
                    self.emit(k, end, filter, &mut e)?;
                    out.push_str("__e4x.typeOf(");
                    out.push_str(e.trim_start());
                    out.push(')');
                }
                i = end;
                continue;
            }
            // default xml namespace = …
            if self.is(i, &Kind::Ident, "default")
                && self.is(i + 1, &Kind::Ident, "xml")
                && self.is(i + 2, &Kind::Ident, "namespace")
            {
                out.push_str(self.lead(i));
                out.push_str("__e4x.defaultNamespace");
                i += 3;
                continue;
            }
            if let Kind::Xml(js) = &t.kind {
                out.push_str(self.lead(i));
                out.push_str(js);
                i += 1;
                continue;
            }
            if t.kind == Kind::Punct {
                match self.text(i) {
                    "." | ".." => {
                        let dots = self.text(i);
                        let n = i + 1;
                        // A name (or `*`), maybe qualified (`ns::name`), as the property
                        // key expression with `prefix` ("@", ".." or both), and the tokens
                        // it takes.
                        let name = |w: &Self, k: usize, prefix: &str| -> Option<(String, usize)> {
                            let one = |k: usize| {
                                if w.ident(k) {
                                    Some(w.text(k).to_owned())
                                } else if w.punct(k, "*") {
                                    Some("*".into())
                                } else {
                                    None
                                }
                            };
                            let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
                            let first = one(k)?;
                            if w.punct(k + 1, "::")
                                && let Some(local) = one(k + 2)
                            {
                                let key = if first == "*" {
                                    q(&format!("{prefix}\u{0}*\u{0}{local}"))
                                } else {
                                    format!("__e4x.qkey({first}, {}, {})", q(&local), q(prefix))
                                };
                                return Some((key, 3));
                            }
                            Some((q(&format!("{prefix}{first}")), 1))
                        };
                        let prefix = if dots == ".." { ".." } else { "" };
                        if self.punct(n, "@") {
                            if let Some((key, len)) = name(self, n + 1, &format!("{prefix}@")) {
                                out.push_str(self.lead(i));
                                out.push_str(&format!("[{key}]"));
                                i = n + 1 + len;
                                continue;
                            }
                            if self.punct(n + 1, "[") {
                                let close = self.close(n + 1)?;
                                out.push_str(self.lead(i));
                                out.push_str(&format!("[\"{prefix}@\" + ("));
                                self.emit(n + 2, close, filter, out)?;
                                out.push_str(")]");
                                i = close + 1;
                                continue;
                            }
                            return Err("SyntaxError: bad attribute name after @".into());
                        }
                        if dots == ".." {
                            if let Some((key, len)) = name(self, n, "..") {
                                out.push_str(self.lead(i));
                                out.push_str(&format!("[{key}]"));
                                i = n + len;
                                continue;
                            }
                        } else if let Some((key, 3)) = name(self, n, "") {
                            out.push_str(self.lead(i));
                            out.push_str(&format!("[{key}]"));
                            i = n + 3;
                            continue;
                        } else if self.punct(n, "*") {
                            out.push_str(self.lead(i));
                            out.push_str("[\"*\"]");
                            i = n + 1;
                            continue;
                        } else if self.punct(n, "(") {
                            let close = self.close(n)?;
                            out.push_str(self.lead(i));
                            out.push_str("[__e4x.F](function (__x) { with (__x) { return (");
                            self.emit(n + 1, close, true, out)?;
                            out.push_str(self.lead(close));
                            out.push_str("); } })");
                            i = close + 1;
                            continue;
                        }
                    }
                    "@" if filter => {
                        let a = if self.ident(i + 1) {
                            self.text(i + 1).to_owned()
                        } else if self.punct(i + 1, "*") {
                            "*".into()
                        } else {
                            return Err("SyntaxError: bad attribute name after @".into());
                        };
                        out.push_str(self.lead(i));
                        out.push_str(&format!("__x[\"@{a}\"]"));
                        i += 2;
                        continue;
                    }
                    _ => {}
                }
            }
            out.push_str(&self.src[t.lead..t.end]);
            i += 1;
        }
        Ok(())
    }
}

/// Parses XML text (any number of top-level nodes: E4X parses `XML` and `XMLList` text as
/// the content of an element) into the JSON tree `e4x.js` builds its nodes from: elements
/// `{"e": name, "a": [[name, value]…], "c": [children]}`, text and CDATA `{"t": text}`,
/// comments `{"m": text}`, processing instructions `{"p": "target data"}`.
pub fn parse_json(text: &str) -> Result<String, String> {
    use ide_xfl::xml::Node;
    use serde_json::{Value, json};
    fn node(n: &Node) -> Value {
        match n {
            Node::Element(e) => json!({
                "e": e.name,
                "a": e.attrs.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
                "c": e.children.iter().map(node).collect::<Vec<_>>(),
            }),
            Node::Text(t) | Node::CData(t) => json!({ "t": t }),
            Node::Comment(t) => json!({ "m": t }),
            Node::Pi(t) => json!({ "p": t }),
        }
    }
    let wrapped = format!("<e4x-root>{text}</e4x-root>");
    let root =
        ide_xfl::xml::parse(wrapped.as_bytes()).map_err(|e| format!("SyntaxError: XML: {e}"))?;
    Ok(Value::Array(root.children.iter().map(node).collect()).to_string())
}

/// E4X's `+` (ECMA-357 §11.4.1): two XML or XMLList values add up to an XMLList of their
/// nodes. Run on the rewritten script when it uses XML: each binary `+` whose operands are
/// neither literals becomes `__e4x.add(a, b)`, and `x += y` on a plain variable
/// `x = __e4x.add(x, y)` (`__e4x.add` is `+` for anything else). The script is parsed by Boa
/// for the operands' places; one that doesn't parse is left alone for the engine to report.
/// No line breaks are added, so line numbers in errors still match.
pub fn rewrite_add(js: &str) -> String {
    use boa_engine::ast::expression::Expression;
    use boa_engine::ast::expression::operator::assign::{AssignOp, AssignTarget};
    use boa_engine::ast::expression::operator::binary::{ArithmeticOp, BinaryOp};
    use boa_engine::ast::expression::operator::{Assign, Binary};
    use boa_engine::ast::visitor::{VisitWith, Visitor};
    use boa_engine::ast::{Position, Spanned};
    use std::ops::ControlFlow;

    if !js.contains("__e4x") && !js.contains("XML") {
        return js.to_owned();
    }
    let mut interner = boa_engine::interner::Interner::default();
    let scope = boa_engine::ast::scope::Scope::new_global();
    let Ok(script) = boa_engine::parser::Parser::new(boa_engine::Source::from_bytes(js))
        .parse_script(&scope, &mut interner)
    else {
        return js.to_owned();
    };
    // Line starts, with Boa's line terminators; columns count characters.
    let mut lines = vec![0];
    let mut it = js.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '\r' => {
                if it.peek().is_some_and(|&(_, n)| n == '\n') {
                    it.next();
                }
                lines.push(it.peek().map_or(js.len(), |&(j, _)| j));
            }
            '\n' | '\u{2028}' | '\u{2029}' => lines.push(i + c.len_utf8()),
            _ => {}
        }
    }
    let offset = |p: Position| -> Option<usize> {
        let start = *lines.get(p.line_number() as usize - 1)?;
        let col = p.column_number() as usize - 1;
        match js[start..].char_indices().nth(col) {
            Some((k, _)) => Some(start + k),
            None => Some(js.len()),
        }
    };
    // An operand's end: Boa's span for a computed member (`a["b"]`) stops before its `]`, so
    // the end goes on past brackets the operand's text leaves open (strings and comments
    // skipped).
    let close = |from: usize, to: usize| -> Option<usize> {
        let b = js.as_bytes();
        let (mut k, mut depth) = (from, 0i32);
        while k < b.len() && (k < to || depth > 0) {
            match b[k] {
                q @ (b'"' | b'\'' | b'`') => {
                    k += 1;
                    while k < b.len() && b[k] != q {
                        k += if b[k] == b'\\' { 2 } else { 1 };
                    }
                }
                b'/' if b.get(k + 1) == Some(&b'/') => {
                    k += js[k..].find('\n').unwrap_or(js.len() - k) - 1;
                }
                b'/' if b.get(k + 1) == Some(&b'*') => {
                    k += js[k + 2..].find("*/").map_or(js.len() - k, |e| e + 3);
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth < 0 {
                        return None;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        (depth == 0).then_some(k.max(to))
    };
    let offset_end =
        |start: Position, end: Position| -> Option<usize> { close(offset(start)?, offset(end)?) };
    // An operand's start: its span's, or its leftmost part's when that is earlier (Boa's span
    // for `a.f()` starts at the call's `(`).
    fn leftmost(e: &Expression, out: &mut Vec<Position>) {
        use boa_engine::ast::expression::access::PropertyAccess as P;
        out.push(e.span().start());
        match e {
            Expression::Call(c) => leftmost(c.function(), out),
            Expression::PropertyAccess(P::Simple(a)) => leftmost(a.target(), out),
            Expression::PropertyAccess(P::Private(a)) => leftmost(a.target(), out),
            Expression::Binary(b) => leftmost(b.lhs(), out),
            Expression::Conditional(c) => leftmost(c.condition(), out),
            Expression::TaggedTemplate(t) => leftmost(t.tag(), out),
            Expression::Optional(o) => leftmost(o.target(), out),
            Expression::Assign(a) => {
                if let AssignTarget::Access(P::Simple(x)) = a.lhs() {
                    leftmost(x.target(), out);
                } else {
                    out.push(a.lhs().span().start());
                }
            }
            _ => {}
        }
    }
    let offset_start = |e: &Expression| -> Option<usize> {
        let mut ps = Vec::new();
        leftmost(e, &mut ps);
        ps.into_iter()
            .map(offset)
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .min()
    };
    // The `+` (or `+=`) between two operands, past whitespace and comments.
    let operator = |from: usize, to: usize, op: &str| -> Option<usize> {
        let s = js.get(from..to)?;
        let mut k = 0;
        while k < s.len() {
            let r = &s[k..];
            if r.starts_with("//") {
                k += r.find('\n').unwrap_or(r.len());
            } else if let Some(body) = r.strip_prefix("/*") {
                k += body.find("*/").map_or(r.len(), |e| e + 4);
            } else if r.starts_with(op) {
                return Some(from + k);
            } else {
                k += r.chars().next().map_or(1, char::len_utf8);
            }
        }
        None
    };
    let literal =
        |e: &Expression| matches!(e, Expression::Literal(_) | Expression::TemplateLiteral(_));

    // (offset, order, text): at one offset, closing parentheses go before openings.
    struct Edits<'a, S, F, E, G, L> {
        out: Vec<(usize, u8, String, usize)>,
        start: S,
        offset: F,
        end: E,
        operator: G,
        literal: L,
        js: &'a str,
    }
    impl<'ast, S, F, E, G, L> Visitor<'ast> for Edits<'_, S, F, E, G, L>
    where
        S: Fn(&Expression) -> Option<usize>,
        F: Fn(Position) -> Option<usize>,
        E: Fn(Position, Position) -> Option<usize>,
        G: Fn(usize, usize, &str) -> Option<usize>,
        L: Fn(&Expression) -> bool,
    {
        type BreakTy = ();
        fn visit_binary(&mut self, node: &'ast Binary) -> ControlFlow<()> {
            if node.op() == BinaryOp::Arithmetic(ArithmeticOp::Add)
                && !(self.literal)(node.lhs())
                && !(self.literal)(node.rhs())
                && let (Some(a), Some(ae), Some(bs), Some(be)) = (
                    (self.start)(node.lhs()),
                    (self.end)(node.lhs().span().start(), node.lhs().span().end()),
                    (self.start)(node.rhs()),
                    (self.end)(node.rhs().span().start(), node.rhs().span().end()),
                )
                && let Some(plus) = (self.operator)(ae, bs, "+")
            {
                self.out.push((a, 1, "__e4x.add(".into(), 0));
                self.out.push((plus, 1, ",".into(), 1));
                self.out.push((be, 0, ")".into(), 0));
            }
            node.visit_with(self)
        }
        fn visit_assign(&mut self, node: &'ast Assign) -> ControlFlow<()> {
            if node.op() == AssignOp::Add
                && !(self.literal)(node.rhs())
                && let AssignTarget::Identifier(id) = node.lhs()
                && let (Some(ns), Some(ne), Some(bs), Some(be)) = (
                    (self.offset)(id.span().start()),
                    (self.offset)(id.span().end()),
                    (self.start)(node.rhs()),
                    (self.end)(node.rhs().span().start(), node.rhs().span().end()),
                )
                && let Some(op) = (self.operator)(ne, bs, "+=")
            {
                let name = &self.js[ns..ne];
                self.out.push((op, 1, format!("= __e4x.add({name},"), 2));
                self.out.push((be, 0, ")".into(), 0));
            }
            node.visit_with(self)
        }
    }
    let mut v = Edits {
        out: Vec::new(),
        start: offset_start,
        offset,
        end: offset_end,
        operator,
        literal,
        js,
    };
    let _ = script.visit_with(&mut v);
    if v.out.is_empty() {
        return js.to_owned();
    }
    // Applied from the end: (offset, order, text, characters replaced).
    let mut edits = v.out;
    edits.sort_by_key(|e| std::cmp::Reverse((e.0, e.1)));
    let mut s = js.to_owned();
    for (at, _, text, cut) in edits {
        s.replace_range(at..at + cut, &text);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::rewrite;

    #[test]
    fn parses() {
        assert_eq!(
            super::parse_json("<a x=\"1&amp;\"> hi <b/><!--c--><![CDATA[<d>]]></a>t").unwrap(),
            r#"[{"e":"a","a":[["x","1&"]],"c":[{"t":" hi "},{"e":"b","a":[],"c":[]},{"m":"c"},{"t":"<d>"}]},{"t":"t"}]"#
        );
        assert!(super::parse_json("<a>").is_err());
    }

    fn r(s: &str) -> String {
        rewrite(s).unwrap()
    }

    #[test]
    fn additions() {
        let a = super::rewrite_add;
        // Only scripts that use XML.
        assert_eq!(a("var s = x + y;"), "var s = x + y;");
        assert_eq!(
            a("var q = XML; s = x + y;"),
            "var q = XML; s = __e4x.add(x , y);"
        );
        assert_eq!(
            a("XML; a + b + c; (d) + f(e + 1, \"<\" + g)"),
            "XML; __e4x.add(__e4x.add(a , b) , c); __e4x.add((d) , f(e + 1, \"<\" + g))"
        );
        assert_eq!(
            a("XML; a + (b + c);"),
            "XML; __e4x.add(a , (__e4x.add(b , c)));"
        );
        assert_eq!(
            a("XML; x += y; o.p += y; s += 'a'; x /* + */ + // +\n y"),
            "XML; x = __e4x.add(x, y); o.p += y; s += 'a'; __e4x.add(x /* + */ , // +\n y)"
        );
        assert_eq!(a("XML; é + b"), "XML; __e4x.add(é , b)");
        // Boa's span for `a.f()` starts at its `(`.
        assert_eq!(
            a("XML; s += a.name() + \"=\" + a + \";\"; t = o.f(1).g() + x;"),
            "XML; s = __e4x.add(s, __e4x.add(a.name() + \"=\" , a) + \";\"); t = __e4x.add(o.f(1).g() , x);"
        );
        // Boa's span for a computed member ends before its `]`.
        assert_eq!(
            a("XML; s += i[\"@id\"]; t = a[\"]\"] + b[c[0]];"),
            "XML; s = __e4x.add(s, i[\"@id\"]); t = __e4x.add(a[\"]\"] , b[c[0]]);"
        );
        // Not parsed: as it was.
        assert_eq!(a("XML; a + ("), "XML; a + (");
    }

    #[test]
    fn plain_scripts_unchanged() {
        for s in [
            "var a = b < c; if (a<b) x = 1..toString(); var re = /a<b/g; f(a / b / c);",
            "var s = '<a>' + \"@b\" + `x${1 + {a: 1}.a}`; // <b>\n/* .@x */ [...a];",
            "for (var i = 0; i < n; i++) {} x = a++ < b;",
        ] {
            assert_eq!(r(s), s);
        }
    }

    #[test]
    fn accessors() {
        assert_eq!(r("x.@id"), "x[\"@id\"]");
        assert_eq!(r("x.@*"), "x[\"@*\"]");
        assert_eq!(r("x.@[n + 1] = 2"), "x[\"@\" + (n + 1)] = 2");
        assert_eq!(r("x..item.@name"), "x[\"..item\"][\"@name\"]");
        assert_eq!(r("x..@id; x..*; x.*"), "x[\"..@id\"]; x[\"..*\"]; x[\"*\"]");
        assert_eq!(r("delete x.a.@b;"), "delete x.a[\"@b\"];");
        assert_eq!(
            r("x.ns::a.@ns::b; x..ns::c; x.*::d"),
            "x[__e4x.qkey(ns, \"a\", \"\")][__e4x.qkey(ns, \"b\", \"@\")]; \
             x[__e4x.qkey(ns, \"c\", \"..\")]; x[\"\\u0000*\\u0000d\"]"
        );
        assert_eq!(
            r("typeof x == typeof a.b(1)[0]"),
            "(typeof x === \"object\" && __e4x.isXML(x) ? \"xml\" : typeof x) == __e4x.typeOf(a.b(1)[0])"
        );
        assert_eq!(r("typeof -1"), "typeof -1");
        assert_eq!(
            r("x.item.(@id == 2 && name == 'a')"),
            "x.item[__e4x.F](function (__x) { with (__x) { return (__x[\"@id\"] == 2 && name == 'a'); } })"
        );
    }

    #[test]
    fn for_each() {
        assert_eq!(
            r("for each (var v in o.a) f(v);"),
            "for (var v of __e4x.values(o.a)) f(v);"
        );
        assert_eq!(
            r("for each(k in f(a, b in c)) {}"),
            "for(k of __e4x.values(f(a, b in c))) {}"
        );
    }

    #[test]
    fn literals() {
        assert_eq!(
            r("var x = <a b=\"1\"><c>{v + 1}</c></a>;"),
            "var x = (__e4x.lit([\"<a b=\\\"1\\\"><c>\", \"</c></a>\"], [(v + 1)], \"c\"));"
        );
        assert_eq!(
            r("x = <{n} k={v}/>;"),
            "x = (__e4x.lit([\"<\", \" k=\", \"/>\"], [(n), (v)], \"na\"));"
        );
        assert_eq!(
            r("return <><a/><!-- c --></>;"),
            "return (__e4x.lit([\"<><a/><!-- c --></>\"], [], \"\"));"
        );
        // Nested literals in interpolations, and line breaks kept.
        assert_eq!(
            r("f(<a>{<b>{1}</b>}\n</a>)"),
            "f((__e4x.lit([\"<a>\", \"\\n</a>\"], [((__e4x.lit([\"<b>\", \"</b>\"], [(1)], \"c\")))], \"c\")\n))"
        );
    }

    #[test]
    fn errors() {
        assert!(rewrite("x = <a>").is_err());
        assert!(rewrite("for each (v of o) {}").is_err());
    }
}
