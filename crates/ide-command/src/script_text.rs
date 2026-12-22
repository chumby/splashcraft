//! The Actions panel's text tools, as legacy 5.5 behaves (`linecomment*.txt`, `blockcomment.txt`):
//!
//! - **Auto Format** with legacy 5.5's default settings: every statement on its own line, tabs for
//!   indentation, braces on their own lines (functions, `if`, `else`, loops, `switch`, `try`),
//!   a single statement after `if`/`else`/a loop put in braces, missing semicolons added,
//!   spaces around binary operators and after commas and keywords (`if (`), none inside
//!   calls (`trace("small")`); object literals keep `a:1`, `case 1 :` and `default :` have a
//!   space before the colon, a `case`'s statements are indented one level more.
//! - **Line comment**: `//` before the first non-blank character of each line.
//! - **Block comment**: `/*` and `*/` around the selection.
//! - **Line endings**: legacy 5.5 saves typed scripts with the platform's line ending (the
//!   corpus: `\r\n` from Windows, `\r` from the Mac, never `\n` alone). Scripts are edited
//!   with `\n` and written back with the ending they had.

/// A script's line ending: the first one found, else `default`.
pub fn line_ending(text: &str, default: &'static str) -> &'static str {
    match text.find(['\r', '\n']) {
        Some(i) if text[i..].starts_with("\r\n") => "\r\n",
        Some(i) if text[i..].starts_with('\r') => "\r",
        Some(_) => "\n",
        None => default,
    }
}

/// `text` with every line ending made `\n` (for editing).
pub fn to_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `text` (with `\n` endings) with `ending` instead.
pub fn from_lf(text: &str, ending: &str) -> String {
    if ending == "\n" || ending.is_empty() {
        text.to_owned()
    } else {
        text.replace('\n', ending)
    }
}

/// What legacy 5.5's script editor does after a key: `before` is the text before it, `after` with
/// it and `at` the cursor (a char index into `after`). With Automatic indentation (`indent`),
/// Return keeps the line's indentation, one tab more after a line ending in `{`, and `}` typed on a
/// line of only indentation takes a tab off; with Automatic close brace as well, Return after a `{`
/// that ends its line also puts a `}` on the line after the cursor's. The new text and cursor, when
/// one of these applies.
pub fn after_typing(
    before: &str,
    after: &str,
    at: usize,
    indent: bool,
    close_brace: bool,
) -> Option<(String, usize)> {
    if !indent || after.chars().count() != before.chars().count() + 1 || at == 0 {
        return None;
    }
    // The byte offset of the char typed, which must be the only change.
    let k = after.char_indices().nth(at - 1)?.0;
    let typed = after[k..].chars().next()?;
    if after[..k] != before[..k.min(before.len())] || after[k + typed.len_utf8()..] != before[k..] {
        return None;
    }
    let line_start = after[..k].rfind('\n').map_or(0, |i| i + 1);
    let line = &after[line_start..k];
    let lead: String = line
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    match typed {
        '\n' => {
            let opens = line.trim_end().ends_with('{');
            let rest_start = k + 1;
            let rest_end = after[rest_start..]
                .find('\n')
                .map_or(after.len(), |i| rest_start + i);
            let rest_empty = after[rest_start..rest_end].trim().is_empty();
            let mut add = lead.clone();
            if opens {
                add.push('\t');
            }
            let mut out = String::with_capacity(after.len() + add.len() * 2 + 2);
            out.push_str(&after[..rest_start]);
            out.push_str(&add);
            if opens && close_brace && rest_empty {
                out.push('\n');
                out.push_str(&lead);
                out.push('}');
            }
            out.push_str(&after[rest_start..]);
            (!add.is_empty() || out != after).then(|| (out, at + add.chars().count()))
        }
        '}' if !line.is_empty() && line.trim().is_empty() => {
            // One level less: a tab, or up to four spaces.
            let cut = if line.ends_with('\t') {
                1
            } else {
                (line.len() - line.trim_end_matches(' ').len()).min(4)
            };
            let mut out = String::with_capacity(after.len());
            out.push_str(&after[..k - cut]);
            out.push_str(&after[k..]);
            Some((out, at - cut))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------
// Auto Format

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Num(String),
    Str(String),
    /// A comment, and whether it is a `//` one.
    Comment(String, bool),
    Punct(&'static str),
    Other(String),
}

/// A token and whether a line break comes before it.
type T = (Tok, bool);

const PUNCTS: &[&str] = &[
    ">>>=", "||=", "&&=", "===", "!==", ">>>", "<<=", ">>=", "...", "==", "!=", "<=", ">=", "&&",
    "||", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "::", "{", "}",
    "(", ")", "[", "]", ";", ",", ".", "?", ":", "=", "<", ">", "+", "-", "*", "/", "%", "&", "|",
    "^", "!", "~", "@",
];

fn letter(s: &str) -> bool {
    s.chars().next().is_some_and(char::is_alphabetic)
}

/// The length of the line at `s` when it is a directive that takes no semicolon.
fn directive(s: &str) -> Option<usize> {
    ["#include", "#initclip", "#endinitclip"]
        .iter()
        .any(|d| {
            s.strip_prefix(d)
                .is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric()))
        })
        .then(|| s.find('\n').unwrap_or(s.len()))
}

/// The length of the regular expression literal at `s` (`/a b+/gi`), if it ends on its line.
fn regex_len(s: &str) -> Option<usize> {
    let mut class = false;
    let mut it = s.char_indices().skip(1);
    while let Some((i, c)) = it.next() {
        match c {
            '\n' => return None,
            '\\' => {
                if it.next()?.1 == '\n' {
                    return None;
                }
            }
            '[' => class = true,
            ']' => class = false,
            '/' if !class => {
                let flags = &s[i + 1..];
                let n = flags.find(|c: char| !c.is_ascii_alphabetic());
                return Some(i + 1 + n.unwrap_or(flags.len()));
            }
            _ => {}
        }
    }
    None
}

/// The length of the XML literal at `s`, its tags closed; all the rest of the script when they
/// aren't (kept as typed). `None`: not XML.
fn xml_len(s: &str) -> Option<usize> {
    let starts = |t: &str| {
        t[1..].starts_with(|c: char| c.is_alphabetic() || matches!(c, '_' | '>' | '{' | '!' | '?'))
    };
    if !starts(s) {
        return None;
    }
    let mut i = 0;
    let mut depth = 0i32;
    while i < s.len() {
        let t = &s[i..];
        let until = |end: &str| t.find(end).map_or(t.len(), |n| n + end.len());
        if t.starts_with("<!--") {
            i += until("-->");
        } else if t.starts_with("<![CDATA[") {
            i += until("]]>");
        } else if t.starts_with("<?") {
            i += until("?>");
        } else if t.starts_with('<') {
            // A tag: to its `>`, over quoted values and `{expressions}`.
            let (mut quote, mut braces, mut end) = (None, 0, None);
            for (k, c) in t.char_indices().skip(1) {
                match (quote, c) {
                    (Some(q), c) if q == c => quote = None,
                    (Some(_), _) => {}
                    (None, '"' | '\'') => quote = Some(c),
                    (None, '{') => braces += 1,
                    (None, '}') => braces -= 1,
                    (None, '>') if braces <= 0 => {
                        end = Some(k);
                        break;
                    }
                    _ => {}
                }
            }
            let Some(k) = end else { return Some(s.len()) };
            if t.starts_with("</") {
                depth -= 1;
            } else if !t[..k].ends_with('/') {
                depth += 1;
            }
            i += k + 1;
        } else if t.starts_with('{') {
            // An expression in the text.
            let mut level = 0i32;
            let end = t.char_indices().find(|&(_, c)| {
                level += i32::from(c == '{') - i32::from(c == '}');
                level == 0
            });
            i += end.map_or(t.len(), |(k, _)| k + 1);
            continue;
        } else {
            i += t.find(['<', '{']).unwrap_or(t.len());
            continue;
        }
        if depth <= 0 {
            return Some(i);
        }
    }
    Some(s.len())
}

fn tokenize(src: &str) -> Vec<T> {
    tokenize_spans(src).0
}

/// The tokens and each one's byte range in `src`.
fn tokenize_spans(src: &str) -> (Vec<T>, Vec<(usize, usize)>) {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut spans = Vec::new();
    let mut i = 0;
    let mut nl = false;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            nl = true;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        // Whether a value has just ended (so `/` divides and `<` compares).
        let last = out.last().map(|t: &T| &t.0);
        let value = last.is_some_and(ends_value);
        // A line break after `}`: a statement starts here.
        let operand = !value || (nl && last == Some(&Tok::Punct("}")));
        let tok = if let Some(n) = directive(&src[i..]).filter(|_| nl || out.is_empty()) {
            // `#include "file"`: a line of its own, without a semicolon.
            i += n;
            Tok::Comment(src[start..i].trim_end().to_owned(), true)
        } else if src[i..].starts_with("//") {
            let end = src[i..].find('\n').map_or(b.len(), |n| i + n);
            i = end;
            Tok::Comment(src[start..end].trim_end().to_owned(), true)
        } else if src[i..].starts_with("/*") {
            let end = src[i + 2..].find("*/").map_or(b.len(), |n| i + 2 + n + 2);
            i = end;
            Tok::Comment(src[start..end].to_owned(), false)
        } else if c == b'"' || c == b'\'' {
            let mut j = i + 1;
            while j < b.len() && b[j] != c && b[j] != b'\n' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            i = (j + 1).min(b.len());
            Tok::Str(src[start..i].to_owned())
        } else if let Some(n) = (c == b'/' && operand)
            .then(|| regex_len(&src[i..]))
            .flatten()
        {
            i += n;
            Tok::Str(src[start..i].to_owned())
        } else if c == b'<'
            && (last == Some(&Tok::Punct(".")) || last == Some(&Tok::Word("new".into())))
        {
            // A type in `Vector.<…>` or `new <…>[…]`.
            let mut level = 0i32;
            let end = src[i..].char_indices().find(|&(_, c)| {
                level += i32::from(c == '<') - i32::from(c == '>');
                level == 0 || c == '\n'
            });
            i = end.map_or(b.len(), |(n, c)| i + n + usize::from(c == '>'));
            Tok::Str(src[start..i].to_owned())
        } else if let Some(n) =
            (c == b'<' && operand && !matches!(last, Some(Tok::Punct("::" | "@"))))
                .then(|| xml_len(&src[i..]))
                .flatten()
        {
            i += n;
            Tok::Str(src[start..i].to_owned())
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let mut j = i + 1;
            let hex = src[i..].starts_with("0x") || src[i..].starts_with("0X");
            while j < b.len()
                && (b[j].is_ascii_alphanumeric()
                    || b[j] == b'.'
                    // `1e-5`.
                    || (!hex
                        && matches!(b[j], b'+' | b'-')
                        && matches!(b[j - 1], b'e' | b'E')
                        && b.get(j + 1).is_some_and(u8::is_ascii_digit)))
            {
                j += 1;
            }
            i = j;
            Tok::Num(src[start..i].to_owned())
        } else if c == b'_' || c == b'$' || c == b'#' || letter(&src[i..]) {
            // Letters of any alphabet (`été`).
            let rest = &src[i + src[i..].chars().next().map_or(1, char::len_utf8)..];
            let n = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
                .unwrap_or(rest.len());
            i = src.len() - rest.len() + n;
            Tok::Word(src[start..i].to_owned())
        } else if let Some(p) = PUNCTS.iter().find(|p| src[i..].starts_with(**p)) {
            i += p.len();
            Tok::Punct(p)
        } else {
            let ch = src[i..].chars().next().unwrap_or(' ');
            i += ch.len_utf8();
            Tok::Other(ch.to_string())
        };
        out.push((tok, nl));
        spans.push((start, i));
        nl = false;
    }
    (out, spans)
}

/// Words that open a statement taking a condition in parentheses and a body.
const CONTROL: &[&str] = &[
    "if",
    "for",
    "while",
    "switch",
    "with",
    "catch",
    "on",
    "onClipEvent",
];

/// Legacy 5.5's Auto Format preferences (Preferences ▸ Auto Format; the defaults are its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FormatOptions {
    /// Insert `{` on line after if, for, switch, while, etc. (legacy 5.5: `if`, `else`, `for`,
    /// `switch`, `do`, `try`, `catch`, `finally`; off also puts `catch` and `finally` after the
    /// `}`).
    pub brace_control: bool,
    /// Insert `{` on line after function, class, and interface keywords (legacy 5.5: also `while`).
    pub brace_function: bool,
    /// Don't cuddle `}` and else (off: `} else`).
    pub no_cuddle: bool,
    /// Insert space after function name in function calls (and declarations: `f (x)`).
    pub call_space: bool,
    /// Insert spaces around operators (off: only assignments keep them).
    pub op_spaces: bool,
    /// Don't format multiline comments: they stay as typed, at the line's start.
    pub keep_comments: bool,
}

impl FormatOptions {
    pub const DEFAULT: Self = Self {
        brace_control: true,
        brace_function: true,
        no_cuddle: true,
        call_space: false,
        op_spaces: true,
        keep_comments: false,
    };
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self::DEFAULT
    }
}

struct Fmt<'a> {
    t: &'a [T],
    /// The source and each token's byte range in it.
    src: &'a str,
    sp: &'a [(usize, usize)],
    o: FormatOptions,
    /// An ActionScript 3.0 document's script (formatted less: see [`auto_format_with`]).
    as3: bool,
    i: usize,
    lines: Vec<String>,
    cur: String,
    depth: usize,
    /// The last statement was a function declaration (no semicolon after it).
    declared: bool,
}

fn binary(p: &str) -> bool {
    matches!(
        p,
        "=" | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "&="
            | "|="
            | "^="
            | "<<="
            | ">>="
            | ">>>="
            | "||="
            | "&&="
            | "=="
            | "!="
            | "==="
            | "!=="
            | "<"
            | ">"
            | "<="
            | ">="
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "&&"
            | "||"
            | "&"
            | "|"
            | "^"
            | "<<"
            | ">>"
            | ">>>"
            | "?"
    )
}

/// An assignment operator (`=`, `+=`, …).
fn assignment(p: &str) -> bool {
    p.ends_with('=') && !matches!(p, "==" | "!=" | "===" | "!==" | "<=" | ">=")
}

/// Whether a line break after this word ends the statement.
fn jumps(t: &Tok) -> bool {
    matches!(t, Tok::Word(w) if matches!(w.as_str(), "return" | "break" | "continue" | "throw"))
}

/// Whether a token on a new line can begin a statement after a whole expression.
fn begins(t: &Tok) -> bool {
    match t {
        Tok::Word(w) => !matches!(w.as_str(), "in" | "instanceof" | "is" | "as" | "and" | "or"),
        Tok::Num(_) | Tok::Str(_) => true,
        _ => false,
    }
}

/// Whether a token ends an expression (so `-` after it is binary, and a line break after it
/// can end the statement).
fn ends_value(t: &Tok) -> bool {
    match t {
        Tok::Word(w) => !matches!(
            w.as_str(),
            "return"
                | "typeof"
                | "new"
                | "delete"
                | "in"
                | "instanceof"
                | "case"
                | "void"
                | "throw"
                | "else"
                | "do"
                | "var"
                | "const"
                | "static"
                | "public"
                | "private"
                | "protected"
                | "override"
                | "extends"
                | "implements"
        ),
        Tok::Num(_) | Tok::Str(_) => true,
        Tok::Punct(p) => matches!(*p, ")" | "]" | "++" | "--" | "}"),
        _ => false,
    }
}

impl Fmt<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i).map(|t| &t.0)
    }
    fn is(&self, p: &str) -> bool {
        matches!(self.peek(), Some(Tok::Punct(q)) if *q == p)
    }
    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(x)) if x == w)
    }
    fn line(&mut self) {
        let s = std::mem::take(&mut self.cur);
        if !s.trim().is_empty() {
            self.lines
                .push(format!("{}{}", "\t".repeat(self.depth), s.trim_end()));
        }
    }
    fn put_line(&mut self, s: &str) {
        self.line();
        self.lines.push(format!("{}{s}", "\t".repeat(self.depth)));
    }

    /// Whether the source has white space before token `i`.
    fn gap_before(&self, i: usize) -> bool {
        i > 0 && i < self.sp.len() && self.sp[i - 1].1 < self.sp[i].0
    }

    /// The source text of tokens `a..b`.
    fn slice(&self, a: usize, b: usize) -> &str {
        if b <= a {
            return "";
        }
        &self.src[self.sp[a].0..self.sp[b - 1].1]
    }

    /// The index of the token closing the bracket at `open` (`(`, `[` or `{`), or the end.
    fn closing(&self, open: usize) -> usize {
        let mut level = 0i32;
        for (j, tok) in self.t.iter().enumerate().skip(open) {
            match tok.0 {
                Tok::Punct("(" | "[" | "{") => level += 1,
                Tok::Punct(")" | "]" | "}") => {
                    level -= 1;
                    if level == 0 {
                        return j;
                    }
                }
                _ => {}
            }
        }
        self.t.len()
    }

    /// A block comment's text: its later lines indented like the code (legacy 5.5 puts the
    /// indentation before each line as typed), or as typed with Don't format multiline comments.
    fn comment_text(&self, c: &str) -> String {
        if self.o.keep_comments {
            c.to_owned()
        } else {
            c.replace('\n', &format!("\n{}", "\t".repeat(self.depth)))
        }
    }

    /// `{` for a body: on a line of its own, or at the end of the header's line.
    fn open_brace(&mut self, own: bool) {
        if own || self.cur.trim().is_empty() {
            self.put_line("{");
        } else {
            self.cur = format!("{} {{", self.cur.trim_end());
            self.line();
        }
    }

    /// Takes a `}` just written back onto the current line (`} else`, `} while`).
    fn cuddle(&mut self) {
        if self.cur.trim().is_empty() && self.lines.last().is_some_and(|l| l.trim() == "}") {
            self.lines.pop();
            self.cur = "} ".to_owned();
        }
    }

    /// Statements until `}` (not taken) or the end.
    fn statements(&mut self) {
        while self.i < self.t.len() && !self.is("}") {
            self.statement();
        }
    }

    /// A comment: on its own line, or after the code on the line before.
    fn comment(&mut self) {
        let (Tok::Comment(c, _), nl) = &self.t[self.i] else {
            return;
        };
        let (c, nl) = (c.clone(), *nl);
        let gap = self.gap_before(self.i);
        self.i += 1;
        let text = self.comment_text(&c);
        if !nl
            && self.cur.is_empty()
            && let Some(last) = self.lines.last_mut()
        {
            // After the code on its line, spaced as typed (`var a = 1;/* x`).
            if gap {
                last.push(' ');
            }
            last.push_str(&text);
            return;
        }
        if self.o.keep_comments && c.starts_with("/*") {
            self.line();
            self.lines.push(text);
        } else {
            self.put_line(&text);
        }
    }

    /// Whether `word` comes next, after comments at most, which are taken: an `if`'s `else` or
    /// a `do`'s `while` (`} // why` and `else` below).
    fn comments_before(&mut self, word: &str) -> bool {
        let next = (self.i..self.t.len())
            .find(|&j| !matches!(self.t[j].0, Tok::Comment(..)))
            .filter(|&j| matches!(&self.t[j].0, Tok::Word(w) if w == word));
        let Some(next) = next else { return false };
        while self.i < next {
            self.comment();
        }
        true
    }

    /// A comment on a line of its own.
    fn own_comment(&mut self) {
        if let Some(Tok::Comment(c, _)) = self.peek().cloned() {
            let text = self.comment_text(&c);
            self.put_line(&text);
        }
        self.i += 1;
    }

    /// A body: a block, or one statement put in braces; `own`: its `{` on a line of its own.
    fn body(&mut self, own: bool) {
        // Comments before the `{` (`if (x) // why`) go inside it.
        let first = (self.i..self.t.len())
            .find(|&j| !matches!(self.t[j].0, Tok::Comment(..)))
            .unwrap_or(self.t.len());
        let block = matches!(self.t.get(first), Some((Tok::Punct("{"), _)));
        if block && first > self.i {
            self.open_brace(own);
            self.depth += 1;
            while self.i < first {
                self.own_comment();
            }
            self.i += 1; // {
            self.statements();
            self.line();
            self.depth -= 1;
            if self.is("}") {
                self.i += 1;
            }
            self.put_line("}");
        } else if block {
            self.block_with(own, true);
        } else {
            self.open_brace(own);
            self.depth += 1;
            while self.i < first {
                self.own_comment();
            }
            self.statement();
            self.line();
            self.depth -= 1;
            self.put_line("}");
        }
    }

    /// `{ statements }` on lines of their own.
    fn block(&mut self) {
        self.block_with(true, true);
    }

    /// `{ statements }`: the `{` on its own line or the header's, the statements indented or not
    /// (legacy 5.5 doesn't indent a function expression's body).
    fn block_with(&mut self, own: bool, indent: bool) {
        self.i += 1; // {
        self.open_brace(own);
        if indent {
            self.depth += 1;
        }
        self.statements();
        self.line();
        if indent {
            self.depth -= 1;
        }
        if self.is("}") {
            self.i += 1;
        }
        self.put_line("}");
    }

    /// Where the `{` of the class, interface or package starting here is.
    fn class_body(&self) -> Option<usize> {
        let word = |i: usize| match self.t.get(i) {
            Some((Tok::Word(w), _)) => w.as_str(),
            _ => "",
        };
        let mut i = self.i;
        while matches!(
            word(i),
            "public"
                | "private"
                | "protected"
                | "internal"
                | "static"
                | "final"
                | "dynamic"
                | "intrinsic"
        ) {
            i += 1;
        }
        if !matches!(word(i), "class" | "interface" | "package") {
            return None;
        }
        let end = (i..self.t.len())
            .find(|&j| matches!(self.t[j].0, Tok::Punct("{" | ";" | "}" | "(" | "=")))?;
        (self.t[end].0 == Tok::Punct("{")).then_some(end)
    }

    fn statement(&mut self) {
        let Some(tok) = self.peek().cloned() else {
            return;
        };
        if let Some(at) = self.class_body() {
            // A class, interface or package (not probed): its header as typed.
            // Comments after it go inside the braces, as an `if`'s.
            let mut end = at;
            while end > self.i && matches!(self.t[end - 1].0, Tok::Comment(..)) {
                end -= 1;
            }
            let header = self.slice(self.i, end).to_owned();
            self.cur.push_str(&header);
            self.i = end;
            self.body(self.o.brace_function);
            return;
        }
        // `CONFIG::debug { … }`: a block compiled or not.
        if self.as3
            && matches!(tok, Tok::Word(_))
            && let Some(
                [
                    (Tok::Punct("::"), _),
                    (Tok::Word(_), _),
                    (Tok::Punct("{"), _),
                ],
            ) = self.t.get(self.i + 1..self.i + 4)
        {
            let header = self.slice(self.i, self.i + 3).to_owned();
            self.cur.push_str(&header);
            self.i += 3;
            self.block_with(self.o.brace_control, true);
            return;
        }
        if tok == Tok::Punct("[") {
            // Metadata (`[Embed(…)]`, not probed): no semicolon, or it would stand alone.
            let end = self.closing(self.i) + 1;
            if matches!(
                self.t.get(end),
                Some((Tok::Word(_) | Tok::Comment(..) | Tok::Punct("["), true))
            ) {
                let text = self.slice(self.i, end).to_owned();
                self.i = end;
                self.put_line(&text);
                return;
            }
        }
        match tok {
            Tok::Comment(..) => self.comment(),
            Tok::Punct("{") => self.block(),
            Tok::Punct(";") => {
                self.i += 1;
            }
            Tok::Word(w) if CONTROL.contains(&w.as_str()) => {
                self.i += 1;
                let ctrl = self.o.brace_control;
                if w == "catch" && !ctrl {
                    self.cuddle();
                }
                self.cur.push_str(&w);
                self.cur.push(' ');
                if w == "for" && self.is_word("each") {
                    self.i += 1;
                    self.cur.push_str("each ");
                }
                if self.is("(") {
                    self.parens();
                }
                if w == "switch" {
                    self.switch_body();
                } else {
                    // Legacy 5.5 puts `while` with the function keywords.
                    self.body(if w == "while" {
                        self.o.brace_function
                    } else {
                        ctrl
                    });
                    if w == "if" && self.comments_before("else") {
                        self.i += 1;
                        if !self.o.no_cuddle {
                            self.cuddle();
                        }
                        self.cur.push_str("else");
                        if self.is_word("if") {
                            self.cur.push(' ');
                            self.statement();
                        } else {
                            self.body(ctrl);
                        }
                    }
                }
            }
            Tok::Word(w) if w == "else" || w == "try" || w == "finally" => {
                self.i += 1;
                if w == "finally" && !self.o.brace_control {
                    self.cuddle();
                }
                self.cur.push_str(&w);
                if w == "try" {
                    self.body(self.o.brace_control);
                    while self.comments_before("catch") || self.comments_before("finally") {
                        self.statement();
                    }
                } else if w == "else" && self.is_word("if") {
                    self.cur.push(' ');
                    self.statement();
                } else {
                    self.body(self.o.brace_control);
                }
            }
            Tok::Word(w) if w == "do" => {
                self.i += 1;
                self.cur.push_str("do");
                self.body(self.o.brace_control);
                if self.comments_before("while") {
                    self.i += 1;
                    self.cuddle();
                    self.cur.push_str("while ");
                    self.parens();
                    self.end_statement();
                }
            }
            _ if self.as3 && !self.is_word("function") => self.as3_statement(),
            _ => {
                self.declared = false;
                self.expression(true);
                if !self.declared {
                    self.end_statement();
                }
            }
        }
    }

    /// `{ case x : … default : … }`: labels one level in, their statements two.
    fn switch_body(&mut self) {
        while matches!(self.peek(), Some(Tok::Comment(..))) {
            self.own_comment();
        }
        if !self.is("{") {
            self.line();
            return;
        }
        self.i += 1;
        self.open_brace(self.o.brace_control);
        self.depth += 1;
        while self.i < self.t.len() && !self.is("}") {
            if self.is_word("case") || self.is_word("default") {
                let Some(Tok::Word(w)) = self.peek().cloned() else {
                    break;
                };
                self.i += 1;
                self.cur.push_str(&w);
                let mut prev: Option<Tok> = Some(Tok::Word(w));
                while let Some(t) = self.peek().cloned() {
                    if t == Tok::Punct(":") {
                        self.i += 1;
                        break;
                    }
                    self.token(&t, prev.as_ref(), false);
                    prev = Some(t);
                }
                self.cur.push_str(" :");
                self.line();
                self.depth += 1;
                while self.i < self.t.len()
                    && !self.is("}")
                    && !self.is_word("case")
                    && !self.is_word("default")
                {
                    self.statement();
                }
                self.line();
                self.depth -= 1;
            } else {
                self.statement();
            }
        }
        self.line();
        self.depth -= 1;
        if self.is("}") {
            self.i += 1;
        }
        self.put_line("}");
    }

    fn end_statement(&mut self) {
        if self.is(";") {
            self.i += 1;
        }
        self.cur.push(';');
        self.line();
    }

    /// `( … )`, written on the current line.
    fn parens(&mut self) {
        if self.as3 {
            self.parens_as_typed();
            return;
        }
        self.i += 1;
        self.cur.push('(');
        let mut level = 1;
        let mut prev: Option<Tok> = Some(Tok::Punct("("));
        while let Some(t) = self.peek().cloned() {
            if t == Tok::Punct(")") {
                level -= 1;
                if level == 0 {
                    self.i += 1;
                    break;
                }
            }
            if t == Tok::Punct("(") {
                level += 1;
            }
            if t == Tok::Punct(";") {
                self.i += 1;
                self.cur.push_str("; ");
                prev = Some(t);
                continue;
            }
            self.token(&t, prev.as_ref(), false);
            prev = Some(t);
        }
        self.cur.push(')');
    }

    /// `( … )` as typed (legacy 5.5 in AS3 documents): a `for` head's parts trimmed and joined with
    /// `; `.
    fn parens_as_typed(&mut self) {
        let open = self.i;
        let close = self.closing(open);
        let a = self.sp[open].1;
        let b = self.sp.get(close).map_or(self.src.len(), |s| s.0);
        let mut parts = Vec::new();
        let (mut from, mut level) = (a, 0i32);
        for j in open + 1..close.min(self.t.len()) {
            match self.t[j].0 {
                Tok::Punct("(" | "[" | "{") => level += 1,
                Tok::Punct(")" | "]" | "}") => level -= 1,
                Tok::Punct(";") if level == 0 => {
                    parts.push(self.src[from..self.sp[j].0].trim());
                    from = self.sp[j].1;
                }
                _ => {}
            }
        }
        let inner = if parts.is_empty() {
            self.src[a..b].to_owned()
        } else {
            parts.push(self.src[from..b].trim());
            parts.join("; ")
        };
        self.cur.push('(');
        self.cur.push_str(&inner);
        self.cur.push(')');
        self.i = (close + 1).min(self.t.len());
    }

    /// An AS3 document's statement: legacy 5.5 formats `var` and assignment statements (`x =
    /// f(a,b);`), and keeps the others as typed (`trace( a ,b );`, `return x*2;`).
    fn as3_statement(&mut self) {
        let (start, lines, cur) = (self.i, self.lines.len(), self.cur.clone());
        self.declared = false;
        self.expression(true);
        if self.declared {
            return;
        }
        let end = self.i;
        let assigns = {
            let mut level = 0i32;
            let mut found = false;
            for t in &self.t[start..end] {
                match t.0 {
                    Tok::Punct("(" | "[" | "{") => level += 1,
                    Tok::Punct(")" | "]" | "}") => level -= 1,
                    Tok::Punct(p) if level == 0 && assignment(p) => found = true,
                    _ => {}
                }
            }
            found
        };
        let declares = matches!(&self.t[start].0, Tok::Word(w) if w == "var" || w == "const");
        if !(assigns || declares) {
            self.lines.truncate(lines);
            let text = match &self.t[start].0 {
                // `return  f( 1 )`: one space after the keyword.
                Tok::Word(w) if end > start + 1 && self.gap_before(start + 1) => {
                    format!("{w} {}", self.slice(start + 1, end))
                }
                _ => self.slice(start, end).to_owned(),
            };
            self.cur = cur + &text;
        }
        self.end_statement();
    }

    /// One token of an expression, spaced after `prev`.
    fn token(&mut self, t: &Tok, prev: Option<&Tok>, object: bool) {
        let space_before =
            |cur: &str| !cur.is_empty() && !cur.ends_with([' ', '(', '[', '{', '.', '!', '~']);
        match t {
            Tok::Word(w) | Tok::Num(w) | Tok::Str(w) | Tok::Other(w) => {
                let after_word = matches!(prev, Some(Tok::Word(_) | Tok::Num(_) | Tok::Str(_)));
                let glued = matches!(
                    prev,
                    Some(Tok::Punct("." | "(" | "[" | "!" | "~" | "@" | "::"))
                ) || matches!(prev, Some(Tok::Punct(":")) if self.cur.ends_with(':'))
                    || matches!(prev, Some(Tok::Punct("-" | "+")) if self.cur.ends_with(['-', '+']) && !self.cur.ends_with(" -") && !self.cur.ends_with(" +"))
                    || matches!(prev, Some(Tok::Punct("++" | "--")) if !self.cur.ends_with(' '))
                    || matches!(prev, Some(Tok::Punct(q)) if binary(q) && !self.cur.ends_with(' '))
                    || (self.as3 && matches!(prev, Some(Tok::Punct(","))));
                if (after_word || (!glued && space_before(&self.cur))) && !self.cur.ends_with(' ') {
                    self.cur.push(' ');
                }
                self.cur.push_str(w);
                self.i += 1;
            }
            Tok::Comment(c, line) => {
                if !self.cur.ends_with(' ') && !self.cur.is_empty() {
                    self.cur.push(' ');
                }
                let text = self.comment_text(c);
                self.cur.push_str(&text);
                self.i += 1;
                // A `//` comment ends its line, whatever follows.
                if *line {
                    self.line();
                }
            }
            Tok::Punct(p) => {
                let p = *p;
                self.i += 1;
                match p {
                    "," => {
                        // AS3 documents: no space after commas.
                        self.cur.push_str(if self.as3 { "," } else { ", " });
                    }
                    "[" if !prev.is_some_and(ends_value) => {
                        // An array literal.
                        if space_before(&self.cur) && !self.cur.ends_with(',') {
                            self.cur.push(' ');
                        }
                        self.cur.push('[');
                    }
                    "." | "[" | "]" | ")" | "::" => {
                        self.cur = self.cur.trim_end().to_owned();
                        self.cur.push_str(p);
                    }
                    "(" => {
                        let keyword = matches!(prev, Some(Tok::Word(w)) if CONTROL.contains(&w.as_str()) || w == "return" || w == "typeof");
                        if !keyword {
                            self.cur = self.cur.trim_end().to_owned();
                            if self.o.call_space && matches!(prev, Some(Tok::Word(_))) {
                                self.cur.push(' ');
                            }
                        } else if !self.cur.ends_with(' ') {
                            self.cur.push(' ');
                        }
                        self.cur.push('(');
                    }
                    "++" | "--" => {
                        if prev.is_some_and(ends_value) {
                            self.cur = self.cur.trim_end().to_owned();
                        } else if space_before(&self.cur) {
                            self.cur.push(' ');
                        }
                        self.cur.push_str(p);
                    }
                    ":" => {
                        if object || self.as3 || !self.ternary_open() {
                            // A type or an object literal's key: no spaces.
                            self.cur = self.cur.trim_end().to_owned();
                            self.cur.push(':');
                        } else {
                            self.cur.push_str(" : ");
                        }
                    }
                    "-" | "+" if !prev.is_some_and(ends_value) => {
                        if space_before(&self.cur) {
                            self.cur.push(' ');
                        }
                        self.cur.push_str(p);
                    }
                    "!" | "~" => {
                        if space_before(&self.cur) {
                            self.cur.push(' ');
                        }
                        self.cur.push_str(p);
                    }
                    "{" => {
                        // An object literal, kept on the line.
                        if space_before(&self.cur) {
                            self.cur.push(' ');
                        }
                        self.cur.push('{');
                        let mut prev2: Option<Tok> = Some(Tok::Punct("{"));
                        while let Some(t2) = self.peek().cloned() {
                            if t2 == Tok::Punct("}") {
                                self.i += 1;
                                break;
                            }
                            self.token(&t2, prev2.as_ref(), true);
                            prev2 = Some(t2);
                        }
                        self.cur = self.cur.trim_end().to_owned();
                        self.cur.push('}');
                    }
                    _ if binary(p) => {
                        self.cur = self.cur.trim_end().to_owned();
                        if !self.o.op_spaces && !assignment(p) {
                            self.cur.push_str(p);
                        } else {
                            self.cur.push(' ');
                            self.cur.push_str(p);
                            self.cur.push(' ');
                            if self.as3 && assignment(p) && p != "=" {
                                // Legacy 5.5: `x +=  1`.
                                self.cur.push(' ');
                            }
                        }
                    }
                    _ => {
                        self.cur.push_str(p);
                    }
                }
            }
        }
    }

    /// Whether a `?` on the current line still waits for its `:`.
    fn ternary_open(&self) -> bool {
        let q = self.cur.matches(" ? ").count();
        let c = self.cur.matches(" : ").count();
        q > c
    }

    /// An expression statement (or `var`, `return`, …) up to `;`, a line break that ends it,
    /// or `}`. A `function` inside it gets a body of its own.
    fn expression(&mut self, _stmt: bool) {
        let mut prev: Option<Tok> = None;
        let mut level = 0i32;
        let import = self.is_word("import");
        while let Some(t) = self.peek().cloned() {
            let nl = self.t[self.i].1;
            if level == 0 {
                if t == Tok::Punct(";") || t == Tok::Punct("}") {
                    break;
                }
                // A line break between two values ends the statement.
                if nl
                    && begins(&t)
                    && prev
                        .as_ref()
                        .is_some_and(|p| ends_value(p) || import && *p == Tok::Punct("*"))
                {
                    break;
                }
            }
            // `return` and the like take nothing from the next line; a block comment on a line of
            // its own, with a new statement after it, isn't part of this one.
            if nl
                && level == 0
                && prev.as_ref().is_some_and(|p| {
                    let after = (self.t[self.i..].iter())
                        .find(|t| !matches!(t.0, Tok::Comment(..)))
                        .map(|t| &t.0);
                    jumps(p)
                        || (matches!(t, Tok::Comment(..))
                            && ends_value(p)
                            && after.is_none_or(begins))
                })
            {
                break;
            }
            // A `//` comment ends the statement only if the next line doesn't go on with it
            // (`return a || // why`).
            if matches!(t, Tok::Comment(_, true))
                && level == 0
                && let Some(p) = &prev
            {
                let after = (self.t[self.i..].iter())
                    .find(|t| !matches!(t.0, Tok::Comment(..)))
                    .map(|t| &t.0);
                let next = match after {
                    None | Some(Tok::Punct(";" | "}" | "{" | "++" | "--")) => true,
                    Some(t) => begins(t),
                };
                if jumps(p) || (ends_value(p) && next) {
                    break;
                }
                self.token(&t, prev.as_ref(), false);
                continue;
            }
            match &t {
                Tok::Punct("(" | "[") => level += 1,
                Tok::Punct(")" | "]") => level -= 1,
                _ => {}
            }
            // `function (…) { … }` inside an expression, and a function declaration.
            if t == Tok::Word("function".into()) {
                let anonymous = matches!(self.t.get(self.i + 1), Some((Tok::Punct("("), _)));
                if self.as3 && anonymous {
                    // Legacy 5.5 keeps an AS3 function expression as typed.
                    let at = self.i;
                    let mut j = self.closing(at + 1) + 1;
                    while j < self.t.len() && self.t[j].0 != Tok::Punct("{") {
                        j += 1;
                    }
                    let end = (self.closing(j) + 1).min(self.t.len());
                    self.token(&t, prev.as_ref(), false);
                    self.cur.truncate(self.cur.len() - "function".len());
                    let text = self.slice(at, end).to_owned();
                    self.cur.push_str(&text);
                    self.i = end;
                    prev = Some(Tok::Punct("}"));
                    continue;
                }
                self.token(&t, prev.as_ref(), false);
                prev = Some(t);
                while let Some(h) = self.peek().cloned() {
                    // (An interface's or intrinsic class's functions have no body.)
                    if matches!(h, Tok::Punct("{" | ";" | "}"))
                        || (self.t[self.i].1
                            && prev.as_ref().is_some_and(|p| {
                                ends_value(p) || matches!(p, Tok::Word(w) if w == "void")
                            })
                            && matches!(h, Tok::Word(_)))
                    {
                        break;
                    }
                    if h == Tok::Punct("(") {
                        if !self.as3 {
                            // `function (y)`; `f (x)` with Insert space after function name.
                            let after_keyword =
                                matches!(&prev, Some(Tok::Word(w)) if w == "function");
                            if after_keyword || self.o.call_space {
                                self.cur.push(' ');
                            }
                        }
                        self.parens();
                        prev = Some(Tok::Punct(")"));
                        continue;
                    }
                    self.token(&h, prev.as_ref(), false);
                    prev = Some(h);
                }
                // A function without a body ends here, at `void` too.
                if matches!(&prev, Some(Tok::Word(w)) if w == "void") {
                    prev = Some(Tok::Punct(")"));
                }
                if self.is("{") {
                    let header = std::mem::take(&mut self.cur);
                    let declaration = level == 0 && header.trim_start().starts_with("function")
                        || header
                            .find(" function ")
                            // (`=` after it: a parameter's default.)
                            .is_some_and(|i| !header[..i].contains('='));
                    self.cur = header;
                    // A function expression's body isn't indented (legacy 5.5).
                    self.block_with(self.o.brace_function, declaration);
                    if declaration {
                        // A declaration ends here, without a semicolon.
                        self.declared = true;
                        return;
                    }
                    // The rest of the expression continues after the closing brace.
                    let last = self.lines.pop().unwrap_or_default();
                    self.cur = last.trim_start().to_owned();
                    prev = Some(Tok::Punct("}"));
                }
                continue;
            }
            if let Tok::Punct("(") = t
                && !matches!(prev, Some(Tok::Word(ref w)) if CONTROL.contains(&w.as_str()))
            {
                self.token(&t, prev.as_ref(), false);
                prev = Some(t);
                continue;
            }
            self.token(&t, prev.as_ref(), false);
            // (An object literal is taken whole.)
            prev = Some(match t {
                Tok::Punct("{") => Tok::Punct("}"),
                t => t,
            });
        }
    }
}

/// Whether two scripts are the same code: the same tokens, comments included, apart from
/// the braces and semicolons Auto Format adds. The Actions panel applies a format only when
/// this holds.
pub fn same_code(a: &str, b: &str) -> bool {
    /// A token, and what is between the one before and it.
    #[derive(Default)]
    struct Gap {
        semi: bool,
        brace: String,
        line: bool,
        space: bool,
    }
    let read = |src: &str| {
        let (toks, spans) = tokenize_spans(src);
        let mut out: Vec<(Tok, Gap)> = Vec::new();
        let (mut gap, mut end) = (Gap::default(), 0);
        for ((t, nl), (from, to)) in toks.into_iter().zip(spans) {
            gap.line |= nl;
            gap.space |= from > end;
            end = to;
            let t = match t {
                Tok::Punct(";") => {
                    gap.semi = true;
                    continue;
                }
                Tok::Punct(b @ ("{" | "}")) => {
                    gap.brace.push_str(b);
                    continue;
                }
                // A block comment's lines may be indented differently.
                Tok::Comment(c, false) => Tok::Comment(
                    c.lines()
                        .map(str::trim_start)
                        .collect::<Vec<_>>()
                        .join("\n"),
                    false,
                ),
                t => t,
            };
            out.push((t, std::mem::take(&mut gap)));
        }
        out.push((Tok::Comment(String::new(), false), gap));
        out
    };
    let (ta, tb) = (read(a), read(b));
    // The braces between two tokens that aren't comments: those there were, in order; a `{`
    // put in only where there was none, as many as `}`.
    let braces = |t: &[(Tok, Gap)]| {
        let mut runs = vec![String::new()];
        for (t, g) in t {
            runs.last_mut().unwrap().push_str(&g.brace);
            if !matches!(t, Tok::Comment(..)) {
                runs.push(String::new());
            }
        }
        runs
    };
    let count = |s: &str, c: char| s.matches(c).count();
    let mut open = 0i32;
    let nested = braces(&ta).iter().zip(&braces(&tb)).all(|(x, y)| {
        let more = |c| count(y, c) as i32 - count(x, c) as i32;
        open += more('{') - more('}');
        x == y || (more('{') >= 0 && more('}') >= 0 && (more('{') == 0 || count(x, '{') == 0))
    }) && open == 0;
    let mut before: Option<&Tok> = None;
    let same = ta.len() == tb.len()
        && ta.iter().zip(&tb).all(|((x, g), (y, h))| {
            let prev = before.replace(x);
            let ends = h.semi || !h.brace.is_empty() || h.line;
            let comment = |t: Option<&Tok>| matches!(t, Some(Tok::Comment(..)));
            // Code the semicolon would cut in two, comments between or not.
            if h.semi && !g.semi && matches!(x, Tok::Word(_)) && !begins(x) {
                return false;
            }
            // A line break that ended the statement before.
            let broke = g.line
                && prev.is_some_and(|p| {
                    jumps(p)
                        || (ends_value(p) && (begins(x) || matches!(x, Tok::Punct("++" | "--"))))
                });
            let other = matches!(x, Tok::Other(_)) || matches!(prev, Some(Tok::Other(_)));
            x == y
                && (ends || !(g.semi || broke))
                // A semicolon only where a statement could end.
                && (!h.semi || g.semi || g.line || !g.brace.is_empty() || !h.brace.is_empty()
                    || comment(prev) || comment(Some(x)))
                // Characters of no kind known here stay as close as they were.
                && (!other || g.space == h.space)
        });
    // A `//` comment must still end its line.
    let line_comments_end = |s: &str| {
        tokenize(s)
            .windows(2)
            .all(|w| !matches!(w[0].0, Tok::Comment(_, true)) || w[1].1)
    };
    same && nested && line_comments_end(b)
}

/// Auto Format: `src` (with `\n` endings) formatted as legacy 5.5 formats it with its default
/// settings in an AS1/AS2 document.
pub fn auto_format(src: &str) -> String {
    auto_format_with(src, &FormatOptions::DEFAULT, false)
}

/// Auto Format with legacy 5.5's preferences `o`; `as3` for an ActionScript 3.0 document's script,
/// which legacy 5.5 formats less: only `var` and assignment statements are spaced (with no space
/// after commas), conditions, other statements and function expressions stay as typed.
pub fn auto_format_with(src: &str, o: &FormatOptions, as3: bool) -> String {
    let (toks, sp) = tokenize_spans(src);
    let mut f = Fmt {
        t: &toks,
        src,
        sp: &sp,
        o: *o,
        as3,
        i: 0,
        lines: Vec::new(),
        cur: String::new(),
        depth: 0,
        declared: false,
    };
    while f.i < toks.len() {
        if f.is("}") {
            // An extra closing brace: kept on its own line.
            f.i += 1;
            f.put_line("}");
            continue;
        }
        f.statement_top();
    }
    f.line();
    f.lines.join("\n")
}

impl Fmt<'_> {
    /// A statement, where a function declaration ends without a semicolon.
    fn statement_top(&mut self) {
        self.declared = false;
        self.statement();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What ActionScript 3.0 scripts have that the formatter took apart.
    #[test]
    fn auto_format_as3_statements() {
        let f = |s: &str| {
            let t = auto_format_with(s, &FormatOptions::DEFAULT, true);
            assert!(same_code(s, &t), "{s}\n{t}");
            t
        };
        assert_eq!(f("a = {b:1}\nc = 2"), "a = {b:1};\nc = 2;");
        assert_eq!(f("import a.*\nvar b"), "import a.*;\nvar b;");
        assert_eq!(f("static const\nA = 1"), "static const A = 1;");
        assert_eq!(f("a ||= b;"), "a ||=  b;");
        assert_eq!(
            f("function a(b:int):void\nfunction c():int"),
            "function a(b:int):void;\nfunction c():int;"
        );
        assert_eq!(
            f("CONFIG::debug { a(); }\nb();"),
            "CONFIG::debug\n{\n\ta();\n}\nb();"
        );
        assert_eq!(
            f("if (a) try { b(); } catch (e) { c(); } else d();"),
            "if (a)\n{\n\ttry\n\t{\n\t\tb();\n\t}\n\tcatch (e)\n\t{\n\t\tc();\n\t}\n}\nelse\n{\n\td();\n}"
        );
    }

    /// Comments in the middle of a statement, before an `else`, after a class's header.
    #[test]
    fn auto_format_around_comments() {
        let f = |s: &str| {
            let t = auto_format(s);
            assert!(same_code(s, &t), "{s}\n{t}");
            assert_eq!(auto_format(&t), t);
            t
        };
        assert_eq!(f("return a || // why\n b;"), "return a || // why\nb;");
        assert_eq!(f("x = a // why\n + b\ny()"), "x = a // why\n + b;\ny();");
        assert_eq!(f("x = a // why\ny()"), "x = a; // why\ny();");
        assert_eq!(
            f("class A extends B // why\n{\n}"),
            "class A extends B\n{\n\t// why\n}"
        );
        assert_eq!(
            f("if (a) {\nb();\n}\n// c\nelse if (d) {\ne();\n}\n// f\nelse {\ng();\n}"),
            "if (a)\n{\n\tb();\n}\n// c\nelse if (d)\n{\n\te();\n}\n// f\nelse\n{\n\tg();\n}"
        );
        assert_eq!(
            f("do {\na();\n} // c\nwhile (b);"),
            "do\n{\n\ta();\n} // c\nwhile (b);"
        );
    }

    /// What the formatter may not take apart, in both languages' formats.
    #[test]
    fn auto_format_keeps_literals() {
        for src in [
            "var r:RegExp = /a b+/g;",
            "s = s.replace(/^\\s+|\\s+$/g, \"\");",
            "var x:XML = <a b=\"1 > 2\"><b>some text; here</b>{f({a:1})}<c/></a>;",
            "var l:XMLList = <><a/><b/></>;",
            "var été:int = 1e-5;",
            "var v:Vector.<int> = new <int>[1,2];",
            "a = b / c / d;",
            "a = (b) / c; d = e[0] / 2 / f;",
            "if (a < b && c > d) { e(); }",
            "for (var i:int = 0; i < n; i++) { f(i); }",
            "t = x..item.(@id == 3);",
            "#include \"a b.as\"\na = 1;",
            "var m:XML = <a>\n\t<b>1</b>\n</a>;\nf();",
        ] {
            for as3 in [false, true] {
                let out = auto_format_with(src, &FormatOptions::DEFAULT, as3);
                assert!(same_code(src, &out), "{src}\n{out}");
                for lit in [
                    "/a b+/g",
                    "/^\\s+|\\s+$/g",
                    "<b>some text; here</b>{f({a:1})}<c/></a>",
                    "<><a/><b/></>",
                    "été",
                    "1e-5",
                    "Vector.<int> = new <int>[1",
                    "#include \"a b.as\"\n",
                    "<a>\n\t<b>1</b>\n</a>",
                ] {
                    assert_eq!(src.contains(lit), out.contains(lit), "{lit}: {out}");
                }
            }
        }
        // A comment before the block.
        let src = "if (a) // why\n{ b(); }\nelse // c\n d();\nf();";
        let want = "if (a)\n{\n\t// why\n\tb();\n}\nelse\n{\n\t// c\n\td();\n}\nf();";
        assert_eq!(auto_format(src), want);
        assert!(same_code(src, want));
        assert!(!same_code(
            src,
            "if (a)\n{\n// why\n}\n{\nb();\n}\nelse // c\n d();\nf();"
        ));
        assert!(!same_code("a = 1; b = 2;", "a = 1 b = 2;"));
        assert!(!same_code("a = 1\nb = 2", "a = 1 b = 2"));
        assert!(!same_code("return\nb = 2", "return b = 2"));
        assert!(!same_code("a = b + c;", "a = b; + c;"));
        assert!(!same_code("a \\b", "a \\ b"));
    }

    /// Classes get a body of statements, in both languages.
    #[test]
    fn auto_format_classes() {
        let src = "package a.b {\n[SWF(width=1)]\npublic class C extends D {\nprivate var x:int = 1\nprivate var y:int;\npublic function f(a:int = 2):void { x = a; }\n}\n}";
        let out = auto_format_with(src, &FormatOptions::DEFAULT, true);
        assert_eq!(
            out,
            "package a.b\n{\n\t[SWF(width=1)]\n\tpublic class C extends D\n\t{\n\t\tprivate var x:int = 1;\n\t\tprivate var y:int;\n\t\tpublic function f(a:int = 2):void\n\t\t{\n\t\t\tx = a;\n\t\t}\n\t}\n}"
        );
        assert!(same_code(src, &out));
        let src = "interface I {\nfunction f(a:Number):Void;\nfunction g():Void\n}\nclass C { var a:String = \"x\" }";
        let out = auto_format(src);
        assert_eq!(
            out,
            "interface I\n{\n\tfunction f(a:Number):Void;\n\tfunction g():Void;\n}\nclass C\n{\n\tvar a:String = \"x\";\n}"
        );
        assert!(same_code(src, &out));
    }

    /// The probe's messy script and legacy 5.5's Auto Format of it (`autoformat.txt`).
    #[test]
    fn auto_format_as_legacy() {
        let src = "function  f(a,b){var x=a+b;if(x>2){trace(\"big\");}else{trace( \"small\" )}\nfor(var i=0;i<3;i++)trace(i)\nreturn x}\nvar o={a:1,b:\"two\"};\nswitch(o.a){case 1:trace(\"one\");break;default:trace(\"other\");}\nwhile(o.a<3)o.a++;";
        let want = "function f(a, b)\n{\n\tvar x = a + b;\n\tif (x > 2)\n\t{\n\t\ttrace(\"big\");\n\t}\n\telse\n\t{\n\t\ttrace(\"small\");\n\t}\n\tfor (var i = 0; i < 3; i++)\n\t{\n\t\ttrace(i);\n\t}\n\treturn x;\n}\nvar o = {a:1, b:\"two\"};\nswitch (o.a)\n{\n\tcase 1 :\n\t\ttrace(\"one\");\n\t\tbreak;\n\tdefault :\n\t\ttrace(\"other\");\n}\nwhile (o.a < 3)\n{\n\to.a++;\n}";
        assert_eq!(auto_format(src), want);
    }

    /// A clip handler with a `//` comment inside: the comment stays on its own line.
    #[test]
    fn handlers_and_line_comments() {
        let src = "onClipEvent(load) {_x = 1; //a\n_y = 2;}";
        let out = auto_format(src);
        assert_eq!(out, "onClipEvent (load)\n{\n\t_x = 1; //a\n\t_y = 2;\n}");
        assert!(same_code(src, &out));
        assert!(!same_code("a = 1; //c\nb = 2;", "a = 1; //c b = 2;"));
    }

    /// Typing in legacy 5.5's Actions panel with its defaults.
    #[test]
    fn typing_as_legacy() {
        // Types `keys` one char at a time from an empty script, as the editor sees them.
        fn typed(keys: &str, indent: bool, close: bool) -> String {
            let (mut text, mut at) = (String::new(), 0usize);
            for c in keys.chars() {
                if c == '←' {
                    at -= 1;
                    continue;
                }
                let before = text.clone();
                let k = text.char_indices().nth(at).map_or(text.len(), |(i, _)| i);
                text.insert(k, c);
                at += 1;
                if let Some((t, a)) = after_typing(&before, &text, at, indent, close) {
                    (text, at) = (t, a);
                }
            }
            text
        }
        assert_eq!(typed("if (x) {\n", true, true), "if (x) {\n\t\n}");
        assert_eq!(
            typed("if (x) {\ny();\n}", true, true),
            "if (x) {\n\ty();\n}\n}"
        );
        assert_eq!(
            typed("if (x) {\ny();\n}\nz();", true, false),
            "if (x) {\n\ty();\n}\nz();"
        );
        assert_eq!(
            typed("if (x) {\ny();\n}\nz();", false, true),
            "if (x) {\ny();\n}\nz();"
        );
        assert_eq!(
            typed("function f() {\nif (a) {\nb();", true, true),
            "function f() {\n\tif (a) {\n\t\tb();\n\t}\n}"
        );
        assert_eq!(typed("g() {}←\nh();", true, true), "g() {\n\th();}");
        assert_eq!(
            typed("if (x) { a();\nb();", true, true),
            "if (x) { a();\nb();"
        );
    }

    #[test]
    fn comments_and_endings() {
        assert_eq!(line_ending("a\r\nb", "\n"), "\r\n");
        assert_eq!(line_ending("a\rb", "\n"), "\r");
        assert_eq!(from_lf(&to_lf("a\rb\rc"), "\r"), "a\rb\rc");
    }
}
