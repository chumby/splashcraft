//! Macros for `.avm1` and `.avm2` text: a pass over the lines before either assembler reads
//! them.
//!
//! ```text
//! .define GREETING "hello"
//! .macro say what, times=1
//!   .rept %times, k
//!     Push %what
//!     Trace
//!   .endr
//! .endm
//!   say %GREETING, 2
//!   say "bye"
//! ```
//!
//! - `.macro NAME a, b=default` … `.endm`: a line `NAME x, y` is the body with `%a`, `%b`
//!   replaced by the arguments as written (a missing one takes its default). `%%name` is a
//!   label of its own in each expansion.
//! - `.define NAME text` and `.undef NAME`: `%NAME` is the text.
//! - `%(expression)`: its value, a number or a quoted string.
//! - `.if expression` / `.elif` / `.else` / `.endif`, `.ifdef NAME`, `.ifndef NAME`.
//! - `.rept count[, name]` … `.endr`: the lines `count` times, `%name` counting from 0.
//! - `.include "file"`: the file's lines (macros it defines are known after it).
//! - `.error "message"`: stops with that message.
//!
//! Expressions: integers (`12`, `0x1f`), strings (`"a"`), names (a macro's arguments,
//! `.rept` counters and `.define`s, whose text is read as an expression),
//! `defined(NAME)`, `true`, `false`, parentheses and the operators of C: `! - ~`, `* / %`,
//! `+ -` (`+` joins strings), `<< >>`, `< <= > >=`, `== !=`, `&`, `^`, `|`, `&&`, `||`.
//! `%` outside strings and comments starts a reference when a name, `(` or `%` follows it;
//! otherwise it stays (the remainder operator, written `a % b`).
//!
//! Text without these directives and without such a `%` is read as it is. An error names the
//! line of the text it came from, and the macros and files it was in.

use crate::text::Error;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Reads an included file by the name written in `.include`.
pub type Include<'a> = &'a dyn Fn(&str) -> Result<String, String>;

/// The reader `.include` uses, set by [`with_includes`].
type Reader = Box<dyn Fn(&str) -> Result<String, String>>;

thread_local! {
    static INCLUDE: RefCell<Option<Reader>> = const { RefCell::new(None) };
}

/// Runs `f` with `.include` reading files through `read` (by default `.include` is an
/// error: the text has no folder to read from).
pub fn with_includes<R>(
    read: impl Fn(&str) -> Result<String, String> + 'static,
    f: impl FnOnce() -> R,
) -> R {
    let old = INCLUDE.with(|c| c.borrow_mut().replace(Box::new(read)));
    let r = f();
    INCLUDE.with(|c| *c.borrow_mut() = old);
    r
}

/// Runs `f` with `.include` reading files from `dir` (names relative to it, or absolute);
/// without a folder, `.include` is an error.
pub fn in_folder<R>(dir: Option<&std::path::Path>, f: impl FnOnce() -> R) -> R {
    let Some(dir) = dir else { return f() };
    let dir = dir.to_path_buf();
    with_includes(
        move |name| {
            let p = std::path::Path::new(name);
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                dir.join(p)
            };
            std::fs::read(&p)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .map_err(|e| format!("{}: {e}", p.display()))
        },
        f,
    )
}

/// The text with its macros expanded, and where each of its lines came from.
#[derive(Debug)]
pub struct Expanded<'a> {
    pub text: Cow<'a, str>,
    /// For each line: the line of the original text, and the macros and files it was in.
    map: Option<Vec<(usize, Rc<[String]>)>>,
}

impl Expanded<'_> {
    /// The original line of expanded line `n` (1-based).
    pub fn line(&self, n: usize) -> usize {
        match &self.map {
            Some(m) if n >= 1 => m.get(n - 1).map_or(n, |o| o.0),
            _ => n,
        }
    }

    /// `e` (of the expanded text) said of the original text.
    pub fn error(&self, e: Error) -> Error {
        let Some(m) = &self.map else { return e };
        let Some((line, trail)) = (e.line >= 1).then(|| m.get(e.line - 1)).flatten() else {
            return e;
        };
        Error {
            line: *line,
            message: with_trail(e.message, trail),
        }
    }
}

fn with_trail(message: String, trail: &[String]) -> String {
    if trail.is_empty() {
        message
    } else {
        format!("{message} ({})", trail.join("; "))
    }
}

const DIRECTIVES: [&str; 14] = [
    "macro", "endm", "define", "undef", "include", "if", "elif", "else", "endif", "ifdef",
    "ifndef", "rept", "endr", "error",
];

/// The directive a line starts with, if it is one of the macro pass's.
fn directive(line: &str) -> Option<(&'static str, &str)> {
    let t = line.trim_start().strip_prefix('.')?;
    let end = t
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(t.len());
    let word = &t[..end];
    let d = DIRECTIVES.iter().find(|d| d.eq_ignore_ascii_case(word))?;
    Some((d, t[end..].trim()))
}

/// The part of a line before its comment (`;` outside strings).
fn code_part(line: &str) -> &str {
    let mut in_str = false;
    let mut esc = false;
    for (i, c) in line.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
        } else if c == ';' {
            return &line[..i];
        }
    }
    line
}

/// Whether a line has a `%` reference outside strings and comments.
fn has_reference(line: &str) -> bool {
    let code = code_part(line);
    let b = code.as_bytes();
    let mut in_str = false;
    let mut esc = false;
    for (i, &c) in b.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if c == b'%'
            && b.get(i + 1)
                .is_some_and(|&n| n == b'%' || n == b'(' || n == b'_' || n.is_ascii_alphabetic())
        {
            return true;
        }
    }
    false
}

/// Expands the macros of `src` (see the module's documentation).
pub fn expand(src: &str) -> Result<Expanded<'_>, Error> {
    if !src
        .lines()
        .any(|l| directive(l).is_some() || has_reference(l))
    {
        return Ok(Expanded {
            text: Cow::Borrowed(src),
            map: None,
        });
    }
    let lines: Vec<Ln> = src
        .lines()
        .enumerate()
        .map(|(i, t)| Ln {
            text: t.to_string(),
            line: i + 1,
            trail: Rc::from(Vec::new()),
            file: None,
            at: i + 1,
        })
        .collect();
    let mut p = Pre::default();
    p.run(&lines, &Frame::default())?;
    let mut text = p.out.join("\n");
    if src.ends_with('\n') {
        text.push('\n');
    }
    Ok(Expanded {
        text: Cow::Owned(text),
        map: Some(p.map),
    })
}

/// A line to read: its text, the original line it is said of, the macros and files it is in,
/// and where it is written (file, line).
#[derive(Clone, Debug)]
struct Ln {
    text: String,
    line: usize,
    trail: Rc<[String]>,
    file: Option<Rc<str>>,
    at: usize,
}

impl Ln {
    fn err(&self, m: impl Into<String>) -> Error {
        Error {
            line: self.line,
            message: with_trail(m.into(), &self.trail),
        }
    }

    /// Where it is written, for a trail.
    fn place(&self) -> String {
        match &self.file {
            Some(f) => format!("{f}, line {}", self.at),
            None => format!("line {}", self.at),
        }
    }
}

struct Macro {
    params: Params,
    body: Vec<Ln>,
}

/// What `%name` means in the lines being read: a macro's arguments, `.rept` counters, and
/// the number that makes `%%label` labels its own.
#[derive(Clone, Default)]
struct Frame {
    vars: HashMap<String, String>,
    unique: Option<usize>,
}

#[derive(Default)]
struct Pre {
    defines: HashMap<String, String>,
    macros: HashMap<String, Rc<Macro>>,
    out: Vec<String>,
    map: Vec<(usize, Rc<[String]>)>,
    next_unique: usize,
    depth: usize,
}

/// At most this many lines come out (a `.rept` or a recursive macro that runs away).
const MAX_LINES: usize = 2_000_000;
/// Macros, repeats and files inside each other.
const MAX_DEPTH: usize = 64;

/// One `.if` level: whether its enclosing levels are on, whether a branch was taken, whether
/// the current branch is on, whether `.else` was seen; and its line.
struct Cond {
    outer: bool,
    taken: bool,
    on: bool,
    in_else: bool,
    at: usize,
}

impl Pre {
    fn run(&mut self, lines: &[Ln], frame: &Frame) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            let at = lines
                .first()
                .map(|l| l.err("macros, .rept or .include nested more than 64 deep"));
            return Err(at.unwrap_or(Error {
                line: 0,
                message: "macros nested too deep".into(),
            }));
        }
        let r = self.run_inner(lines, frame);
        self.depth -= 1;
        r
    }

    fn run_inner(&mut self, lines: &[Ln], frame: &Frame) -> Result<(), Error> {
        let mut conds: Vec<Cond> = Vec::new();
        let on = |c: &[Cond]| c.last().is_none_or(|c| c.on);
        let mut i = 0;
        while i < lines.len() {
            let ln = &lines[i];
            i += 1;
            let d = directive(&ln.text);
            // Conditionals, also where lines are off (to keep their nesting).
            if let Some((name, rest)) = d {
                match name {
                    "if" | "ifdef" | "ifndef" => {
                        let outer = on(&conds);
                        let v = outer && self.condition(name, rest, ln, frame)?;
                        conds.push(Cond {
                            outer,
                            taken: v,
                            on: v,
                            in_else: false,
                            at: i,
                        });
                        continue;
                    }
                    "elif" => {
                        let Some(c) = conds.last() else {
                            return Err(ln.err(".elif without its .if"));
                        };
                        if c.in_else {
                            return Err(ln.err(".elif after .else"));
                        }
                        let (outer, taken) = (c.outer, c.taken);
                        let v = outer && !taken && self.condition("if", rest, ln, frame)?;
                        let c = conds.last_mut().unwrap();
                        c.on = v;
                        c.taken |= v;
                        continue;
                    }
                    "else" => {
                        let Some(c) = conds.last_mut() else {
                            return Err(ln.err(".else without its .if"));
                        };
                        if c.in_else {
                            return Err(ln.err(".else twice"));
                        }
                        c.in_else = true;
                        c.on = c.outer && !c.taken;
                        c.taken = true;
                        continue;
                    }
                    "endif" => {
                        if conds.pop().is_none() {
                            return Err(ln.err(".endif without its .if"));
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            if !on(&conds) {
                continue;
            }
            match d {
                Some(("macro", rest)) => {
                    let (name, params) = macro_head(rest).map_err(|m| ln.err(m))?;
                    let end = matching(lines, i - 1, "macro", "endm")
                        .ok_or_else(|| ln.err(".macro without its .endm"))?;
                    let m = Macro {
                        params,
                        body: lines[i..end].to_vec(),
                    };
                    self.macros.insert(name, Rc::new(m));
                    i = end + 1;
                }
                Some(("endm", _)) => return Err(ln.err(".endm without its .macro")),
                Some(("rept", rest)) => {
                    let end = matching(lines, i - 1, "rept", "endr")
                        .ok_or_else(|| ln.err(".rept without its .endr"))?;
                    let rest = self.subst(rest, ln, frame)?;
                    let (count, var) = match split_args(&rest).as_slice() {
                        [c] => (c.clone(), None),
                        [c, v] if is_name(v) => (c.clone(), Some(v.clone())),
                        _ => return Err(ln.err(".rept count[, name] expected")),
                    };
                    let n = match self.eval(&count, ln, frame)? {
                        Value::Int(n) if (0..=100_000).contains(&n) => n,
                        Value::Int(_) => return Err(ln.err(".rept counts from 0 to 100000 times")),
                        Value::Str(_) => return Err(ln.err(".rept needs a number")),
                    };
                    let body = &lines[i..end];
                    for k in 0..n {
                        let mut f = frame.clone();
                        if let Some(v) = &var {
                            f.vars.insert(v.clone(), k.to_string());
                        }
                        f.unique = Some(self.unique());
                        self.run(body, &f)?;
                    }
                    i = end + 1;
                }
                Some(("endr", _)) => return Err(ln.err(".endr without its .rept")),
                Some(("define", rest)) => {
                    let rest = self.subst(rest, ln, frame)?;
                    let (name, value) = match rest.find(char::is_whitespace) {
                        Some(k) => (&rest[..k], rest[k..].trim()),
                        None => (rest.as_str(), ""),
                    };
                    if !is_name(name) {
                        return Err(ln.err(".define NAME text expected"));
                    }
                    self.defines.insert(name.to_string(), value.to_string());
                }
                Some(("undef", rest)) => {
                    if !is_name(rest) {
                        return Err(ln.err(".undef NAME expected"));
                    }
                    self.defines.remove(rest);
                }
                Some(("include", rest)) => {
                    let rest = self.subst(rest, ln, frame)?;
                    let name = match self.eval(&rest, ln, frame)? {
                        Value::Str(s) => s,
                        Value::Int(_) => return Err(ln.err(".include \"file\" expected")),
                    };
                    let text = INCLUDE
                        .with(|c| c.borrow().as_ref().map(|r| r(&name)))
                        .unwrap_or_else(|| Err("this text has no folder to read files from".into()))
                        .map_err(|e| ln.err(format!("can't include {name}: {e}")))?;
                    let file: Rc<str> = Rc::from(name.as_str());
                    let mut trail = ln.trail.to_vec();
                    trail.push(String::new());
                    let lines: Vec<Ln> = text
                        .lines()
                        .enumerate()
                        .map(|(k, t)| {
                            *trail.last_mut().unwrap() = format!("in {name}, line {}", k + 1);
                            Ln {
                                text: t.to_string(),
                                line: ln.line,
                                trail: Rc::from(trail.clone()),
                                file: Some(file.clone()),
                                at: k + 1,
                            }
                        })
                        .collect();
                    self.run(&lines, frame)?;
                }
                Some(("error", rest)) => {
                    let rest = self.subst(rest, ln, frame)?;
                    let m = match self.eval(&rest, ln, frame) {
                        Ok(Value::Str(s)) => s,
                        Ok(Value::Int(n)) => n.to_string(),
                        Err(_) => rest,
                    };
                    return Err(ln.err(m));
                }
                Some((other, _)) => unreachable!("{other}"),
                None => {
                    // A macro's use: `NAME args`.
                    let code = code_part(&ln.text);
                    let t = code.trim_start();
                    let end = t
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
                        .unwrap_or(t.len());
                    let word = &t[..end];
                    let after = &t[end..];
                    if let Some(m) = self.macros.get(word).cloned()
                        && !after.trim_start().starts_with(':')
                    {
                        let args = self.subst(after.trim(), ln, frame)?;
                        self.call(word, &m, &args, ln)?;
                        continue;
                    }
                    let text = self.subst(&ln.text, ln, frame)?;
                    if self.out.len() >= MAX_LINES {
                        return Err(ln.err("more than 2,000,000 lines come out of the macros"));
                    }
                    self.out.push(text);
                    self.map.push((ln.line, ln.trail.clone()));
                }
            }
        }
        if let Some(c) = conds.last() {
            return Err(lines[c.at - 1].err(".if without its .endif"));
        }
        Ok(())
    }

    fn unique(&mut self) -> usize {
        self.next_unique += 1;
        self.next_unique
    }

    /// Expands macro `m` called as `name args` on line `ln`.
    fn call(&mut self, name: &str, m: &Macro, args: &str, ln: &Ln) -> Result<(), Error> {
        let given = split_args(args);
        if given.len() > m.params.len() {
            return Err(ln.err(format!(
                "macro {name} takes {} argument(s), not {}",
                m.params.len(),
                given.len()
            )));
        }
        let mut f = Frame {
            vars: HashMap::new(),
            unique: Some(self.unique()),
        };
        for (k, (p, default)) in m.params.iter().enumerate() {
            let v = match (given.get(k).filter(|a| !a.is_empty()), default) {
                (Some(a), _) => a.clone(),
                // A default may name .define'd text.
                (None, Some(d)) => self.subst(d, ln, &Frame::default())?,
                (None, None) => return Err(ln.err(format!("macro {name} needs its argument {p}"))),
            };
            f.vars.insert(p.clone(), v);
        }
        let mut trail = ln.trail.to_vec();
        trail.push(String::new());
        let body: Vec<Ln> = m
            .body
            .iter()
            .map(|b| {
                *trail.last_mut().unwrap() = format!("in macro {name}, {}", b.place());
                Ln {
                    text: b.text.clone(),
                    line: ln.line,
                    trail: Rc::from(trail.clone()),
                    file: b.file.clone(),
                    at: b.at,
                }
            })
            .collect();
        self.run(&body, &f)
    }

    /// The value of a conditional directive's test.
    fn condition(&self, name: &str, rest: &str, ln: &Ln, frame: &Frame) -> Result<bool, Error> {
        match name {
            "ifdef" | "ifndef" => {
                if !is_name(rest) {
                    return Err(ln.err(format!(".{name} NAME expected")));
                }
                Ok(self.defines.contains_key(rest) == (name == "ifdef"))
            }
            _ => {
                let rest = self.subst(rest, ln, frame)?;
                Ok(self.eval(&rest, ln, frame)?.truth())
            }
        }
    }

    /// `line` with its `%` references replaced.
    fn subst(&self, line: &str, ln: &Ln, frame: &Frame) -> Result<String, Error> {
        if !has_reference(line) {
            return Ok(line.to_string());
        }
        let code_len = code_part(line).len();
        let b = line.as_bytes();
        let mut out = String::new();
        let mut i = 0;
        let mut in_str = false;
        let mut esc = false;
        let mut plain = 0;
        while i < code_len {
            let c = b[i];
            if in_str {
                if esc {
                    esc = false;
                } else if c == b'\\' {
                    esc = true;
                } else if c == b'"' {
                    in_str = false;
                }
                i += 1;
                continue;
            }
            if c == b'"' {
                in_str = true;
                i += 1;
                continue;
            }
            if c != b'%' {
                i += 1;
                continue;
            }
            let next = b.get(i + 1).copied();
            let name_at = |k: usize| {
                let mut e = k;
                while e < code_len && (b[e].is_ascii_alphanumeric() || b[e] == b'_') {
                    e += 1;
                }
                e
            };
            match next {
                Some(b'%') => {
                    let e = name_at(i + 2);
                    if e == i + 2 {
                        return Err(ln.err("a label name expected after %%"));
                    }
                    let Some(u) = frame.unique else {
                        return Err(ln.err("%%label is for the lines of a macro or .rept"));
                    };
                    out.push_str(&line[plain..i]);
                    out.push_str(&format!("__{u}_{}", &line[i + 2..e]));
                    i = e;
                    plain = e;
                }
                Some(b'(') => {
                    let e = close_paren(line, i + 1, code_len)
                        .ok_or_else(|| ln.err("%( without its )"))?;
                    let inner = self.subst(&line[i + 2..e], ln, frame)?;
                    out.push_str(&line[plain..i]);
                    out.push_str(&self.eval(&inner, ln, frame)?.text());
                    i = e + 1;
                    plain = i;
                }
                Some(n) if n == b'_' || n.is_ascii_alphabetic() => {
                    let e = name_at(i + 1);
                    let name = &line[i + 1..e];
                    let v = frame
                        .vars
                        .get(name)
                        .or_else(|| self.defines.get(name))
                        .ok_or_else(|| {
                            ln.err(format!(
                                "%{name}: no argument, .rept counter or .define of that name"
                            ))
                        })?;
                    out.push_str(&line[plain..i]);
                    out.push_str(v);
                    i = e;
                    plain = e;
                }
                _ => i += 1,
            }
        }
        out.push_str(&line[plain..]);
        Ok(out)
    }

    fn eval(&self, text: &str, ln: &Ln, frame: &Frame) -> Result<Value, Error> {
        let toks = lex(text).map_err(|m| ln.err(m))?;
        let mut e = Expr {
            toks: &toks,
            pos: 0,
            pre: self,
            vars: &frame.vars,
            depth: 0,
        };
        let v = e.or().map_err(|m| ln.err(m))?;
        if e.pos < toks.len() {
            return Err(ln.err(format!(
                "unexpected {} in the expression",
                toks[e.pos].show()
            )));
        }
        Ok(v)
    }
}

/// The index of the line closing the block opened on `lines[open]` (nested ones counted).
fn matching(lines: &[Ln], open: usize, start: &str, end: &str) -> Option<usize> {
    let mut depth = 0;
    for (k, l) in lines.iter().enumerate().skip(open) {
        match directive(&l.text) {
            Some((d, _)) if d == start => depth += 1,
            Some((d, _)) if d == end => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// The `)` matching the `(` at `open`, strings skipped.
fn close_paren(s: &str, open: usize, limit: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0;
    let mut in_str = false;
    let mut esc = false;
    for (k, &c) in b.iter().enumerate().take(limit).skip(open) {
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next()
        .is_some_and(|f| f == '_' || f.is_ascii_alphabetic())
        && c.all(|x| x == '_' || x.is_ascii_alphanumeric())
}

/// A macro's parameters: names and defaults.
type Params = Vec<(String, Option<String>)>;

/// `NAME a, b=default`.
fn macro_head(rest: &str) -> Result<(String, Params), String> {
    let rest = code_part(rest).trim();
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(rest.len());
    let name = &rest[..end];
    if !is_name(name) {
        return Err(".macro NAME [params] expected".into());
    }
    let mut params = Vec::new();
    for p in split_args(&rest[end..]) {
        let (n, d) = match p.split_once('=') {
            Some((n, d)) => (n.trim(), Some(d.trim().to_string())),
            None => (p.trim(), None),
        };
        if !is_name(n) {
            return Err(format!("'{n}' isn't a parameter name"));
        }
        if params.iter().any(|(q, _): &(String, _)| q == n) {
            return Err(format!("parameter {n} twice"));
        }
        params.push((n.to_string(), d));
    }
    Ok((name.to_string(), params))
}

/// Arguments split at commas outside strings and brackets, each trimmed; none for an empty
/// text.
fn split_args(s: &str) -> Vec<String> {
    let s = code_part(s).trim();
    if s.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut start = 0;
    for (k, c) in s.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[start..k].trim().to_string());
                start = k + 1;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim().to_string());
    out
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Int(i64),
    Str(String),
}

impl Value {
    fn truth(&self) -> bool {
        match self {
            Value::Int(n) => *n != 0,
            Value::Str(s) => !s.is_empty(),
        }
    }

    /// As written in assembly: a number, or a quoted string.
    fn text(&self) -> String {
        match self {
            Value::Int(n) => n.to_string(),
            Value::Str(s) => crate::text::quote(s.as_bytes()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Int(i64),
    Str(String),
    Name(String),
    Op(&'static str),
}

impl Tok {
    fn show(&self) -> String {
        match self {
            Tok::Int(n) => n.to_string(),
            Tok::Str(s) => format!("\"{s}\""),
            Tok::Name(n) => n.clone(),
            Tok::Op(o) => format!("'{o}'"),
        }
    }
}

const OPS: [&str; 22] = [
    "&&", "||", "==", "!=", "<=", ">=", "<<", ">>", "!", "~", "*", "/", "%", "+", "-", "<", ">",
    "&", "^", "|", "(", ")",
];

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let t = s[start..i].replace('_', "");
            let v = match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                Some(h) => i64::from_str_radix(h, 16),
                None => t.parse(),
            };
            out.push(Tok::Int(v.map_err(|_| format!("'{t}' isn't a number"))?));
        } else if c == b'"' {
            let mut v = Vec::new();
            i += 1;
            loop {
                let Some(&c) = b.get(i) else {
                    return Err("a string without its closing \"".into());
                };
                i += 1;
                match c {
                    b'"' => break,
                    b'\\' => {
                        let Some(&e) = b.get(i) else {
                            return Err("a string without its closing \"".into());
                        };
                        i += 1;
                        match e {
                            b'n' => v.push(b'\n'),
                            b'r' => v.push(b'\r'),
                            b't' => v.push(b'\t'),
                            b'x' => {
                                let h =
                                    s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
                                let Some(h) = h else {
                                    return Err("\\x needs two hex digits".into());
                                };
                                v.push(h);
                                i += 2;
                            }
                            e => v.push(e),
                        }
                    }
                    c => v.push(c),
                }
            }
            out.push(Tok::Str(String::from_utf8_lossy(&v).into_owned()));
        } else if c == b'_' || c.is_ascii_alphabetic() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::Name(s[start..i].to_string()));
        } else {
            let Some(op) = OPS.iter().find(|o| s[i..].starts_with(**o)) else {
                return Err(format!(
                    "'{}' in an expression",
                    s[i..].chars().next().unwrap()
                ));
            };
            out.push(Tok::Op(op));
            i += op.len();
        }
    }
    Ok(out)
}

struct Expr<'a> {
    toks: &'a [Tok],
    pos: usize,
    pre: &'a Pre,
    /// The macro's arguments and `.rept` counters, found before `.define`s.
    vars: &'a HashMap<String, String>,
    depth: usize,
}

type R = Result<Value, String>;

impl Expr<'_> {
    fn eat(&mut self, op: &str) -> bool {
        if matches!(self.toks.get(self.pos), Some(Tok::Op(o)) if *o == op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn int(v: Value, op: &str) -> Result<i64, String> {
        match v {
            Value::Int(n) => Ok(n),
            Value::Str(_) => Err(format!("'{op}' needs numbers")),
        }
    }

    fn or(&mut self) -> R {
        let mut l = self.and()?;
        while self.eat("||") {
            let r = self.and()?;
            l = Value::Int((l.truth() || r.truth()) as i64);
        }
        Ok(l)
    }

    fn and(&mut self) -> R {
        let mut l = self.bits(0)?;
        while self.eat("&&") {
            let r = self.bits(0)?;
            l = Value::Int((l.truth() && r.truth()) as i64);
        }
        Ok(l)
    }

    /// `|`, `^`, `&` (level 0, 1, 2), then equality.
    fn bits(&mut self, level: usize) -> R {
        if level == 3 {
            return self.equality();
        }
        let op = ["|", "^", "&"][level];
        let mut l = self.bits(level + 1)?;
        loop {
            // `&` but not `&&`, `|` but not `||`.
            if matches!(self.toks.get(self.pos), Some(Tok::Op(o)) if *o == op) {
                self.pos += 1;
                let r = self.bits(level + 1)?;
                let (a, b) = (Self::int(l, op)?, Self::int(r, op)?);
                l = Value::Int(match op {
                    "|" => a | b,
                    "^" => a ^ b,
                    _ => a & b,
                });
            } else {
                return Ok(l);
            }
        }
    }

    fn equality(&mut self) -> R {
        let mut l = self.relation()?;
        loop {
            let eq = if self.eat("==") {
                true
            } else if self.eat("!=") {
                false
            } else {
                return Ok(l);
            };
            let r = self.relation()?;
            l = Value::Int(((l == r) == eq) as i64);
        }
    }

    fn relation(&mut self) -> R {
        let mut l = self.shift()?;
        loop {
            let op = ["<=", ">=", "<", ">"].into_iter().find(|o| self.eat(o));
            let Some(op) = op else { return Ok(l) };
            let r = self.shift()?;
            let ord = match (&l, &r) {
                (Value::Int(a), Value::Int(b)) => a.cmp(b),
                (Value::Str(a), Value::Str(b)) => a.cmp(b),
                _ => return Err(format!("'{op}' compares two numbers or two strings")),
            };
            let v = match op {
                "<=" => ord.is_le(),
                ">=" => ord.is_ge(),
                "<" => ord.is_lt(),
                _ => ord.is_gt(),
            };
            l = Value::Int(v as i64);
        }
    }

    fn shift(&mut self) -> R {
        let mut l = self.sum()?;
        loop {
            let op = ["<<", ">>"].into_iter().find(|o| self.eat(o));
            let Some(op) = op else { return Ok(l) };
            let (a, b) = (Self::int(l, op)?, Self::int(self.sum()?, op)?);
            let b = u32::try_from(b)
                .ok()
                .filter(|b| *b < 64)
                .ok_or("a shift of 0 to 63 bits")?;
            l = Value::Int(if op == "<<" {
                a.wrapping_shl(b)
            } else {
                a >> b
            });
        }
    }

    fn sum(&mut self) -> R {
        let mut l = self.product()?;
        loop {
            if self.eat("+") {
                let r = self.product()?;
                l = match (l, r) {
                    (Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_add(b)),
                    (a, b) => Value::Str(format!("{}{}", a.plain(), b.plain())),
                };
            } else if self.eat("-") {
                let r = self.product()?;
                l = Value::Int(Self::int(l, "-")?.wrapping_sub(Self::int(r, "-")?));
            } else {
                return Ok(l);
            }
        }
    }

    fn product(&mut self) -> R {
        let mut l = self.unary()?;
        loop {
            let op = ["*", "/", "%"].into_iter().find(|o| self.eat(o));
            let Some(op) = op else { return Ok(l) };
            let (a, b) = (Self::int(l, op)?, Self::int(self.unary()?, op)?);
            l = Value::Int(match op {
                "*" => a.wrapping_mul(b),
                _ if b == 0 => return Err("division by zero".into()),
                "/" => a.wrapping_div(b),
                _ => a.wrapping_rem(b),
            });
        }
    }

    fn unary(&mut self) -> R {
        if self.eat("!") {
            return Ok(Value::Int(!self.unary()?.truth() as i64));
        }
        if self.eat("-") {
            return Ok(Value::Int(Self::int(self.unary()?, "-")?.wrapping_neg()));
        }
        if self.eat("~") {
            return Ok(Value::Int(!Self::int(self.unary()?, "~")?));
        }
        self.primary()
    }

    fn primary(&mut self) -> R {
        let Some(t) = self.toks.get(self.pos).cloned() else {
            return Err("the expression ends too early".into());
        };
        self.pos += 1;
        match t {
            Tok::Int(n) => Ok(Value::Int(n)),
            Tok::Str(s) => Ok(Value::Str(s)),
            Tok::Op("(") => {
                let v = self.or()?;
                if !self.eat(")") {
                    return Err("( without its )".into());
                }
                Ok(v)
            }
            Tok::Name(n) if n == "true" => Ok(Value::Int(1)),
            Tok::Name(n) if n == "false" => Ok(Value::Int(0)),
            Tok::Name(n) if n == "defined" => {
                if !self.eat("(") {
                    return Err("defined(NAME) expected".into());
                }
                let Some(Tok::Name(x)) = self.toks.get(self.pos).cloned() else {
                    return Err("defined(NAME) expected".into());
                };
                self.pos += 1;
                if !self.eat(")") {
                    return Err("defined(NAME) expected".into());
                }
                Ok(Value::Int(self.pre.defines.contains_key(&x) as i64))
            }
            Tok::Name(n) => {
                let Some(text) = self.vars.get(&n).or_else(|| self.pre.defines.get(&n)) else {
                    return Err(format!(
                        "{n}: no argument, .rept counter or .define of that name"
                    ));
                };
                if self.depth > 32 {
                    return Err(format!("{n}: .define'd in terms of itself"));
                }
                let toks = lex(text).map_err(|e| format!("{n}: {e}"))?;
                let mut e = Expr {
                    toks: &toks,
                    pos: 0,
                    pre: self.pre,
                    vars: self.vars,
                    depth: self.depth + 1,
                };
                let v = e.or().map_err(|m| format!("{n}: {m}"))?;
                if e.pos < toks.len() {
                    return Err(format!("{n} isn't a value ({text})"));
                }
                Ok(v)
            }
            t => Err(format!("unexpected {} in the expression", t.show())),
        }
    }
}

impl Value {
    /// Without quotes, for joining.
    fn plain(&self) -> String {
        match self {
            Value::Int(n) => n.to_string(),
            Value::Str(s) => s.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex(src: &str) -> String {
        expand(src).unwrap().text.into_owned()
    }

    #[test]
    fn plain_text_is_kept() {
        let src = ".doaction frame=1\n  Push \"100%\", 5\n  ; 50% done\n.end\n";
        let e = expand(src).unwrap();
        assert!(matches!(e.text, Cow::Borrowed(_)));
    }

    #[test]
    fn macros_defines_and_labels() {
        let src = ".define N 2\n.macro twice what, n=%N\n.rept %n, k\n  Push %what, %k\n%%top:\n  Jump %%top\n.endr\n.endm\n  twice \"a\"\n  twice c:\"b\", 1\n";
        let out = ex(src);
        assert_eq!(
            out,
            "  Push \"a\", 0\n__2_top:\n  Jump __2_top\n  Push \"a\", 1\n__3_top:\n  Jump __3_top\n  Push c:\"b\", 0\n__5_top:\n  Jump __5_top\n"
        );
    }

    #[test]
    fn conditions_and_expressions() {
        let src = ".define DEBUG 1\n.define NAME \"x\"\n.if DEBUG && NAME == \"x\"\n  Push %(3 * 4 + 1), %(NAME + \"y\")\n.elif 1\n  Bad\n.else\n  Bad\n.endif\n.ifndef DEBUG\n  Bad\n.endif\n  Push %(17 % 5), %(1 << 4), %(-3 / 2)\n";
        assert_eq!(ex(src), "  Push 13, \"xy\"\n  Push 2, 16, -1\n");
    }

    #[test]
    fn errors_name_their_lines() {
        let src = ".macro m x\n  Push %x\n  Push %y\n.endm\n\n  m 1\n";
        let e = expand(src).err().unwrap();
        assert_eq!(e.line, 6);
        assert!(e.message.contains("in macro m, line 3"), "{}", e.message);
        let e = expand(".if 1\n  Push 1\n").err().unwrap();
        assert_eq!((e.line, e.message.as_str()), (1, ".if without its .endif"));
        let e = expand(".error \"no \" + \"way\"\n").err().unwrap();
        assert_eq!(e.message, "no way");
        // An assembler's error, said of the original line.
        let x = expand(".macro m\n  Push 1\n  Nonsense\n.endm\n  m\n").unwrap();
        let e = x.error(Error {
            line: 2,
            message: "unknown action 'Nonsense'".into(),
        });
        assert_eq!(e.line, 5);
        assert!(e.message.ends_with("(in macro m, line 3)"), "{}", e.message);
    }

    #[test]
    fn includes() {
        let out = with_includes(
            |name| match name {
                "lib.avm1" => Ok(".macro hi\n  Push \"hi\"\n.endm\n".into()),
                _ => Err("no such file".into()),
            },
            || ex(".include \"lib.avm1\"\n  hi\n"),
        );
        assert_eq!(out, "  Push \"hi\"\n");
        let e = expand(".include \"lib.avm1\"\n").err().unwrap();
        assert!(e.message.contains("no folder"), "{}", e.message);
    }

    #[test]
    fn runaway_macros_stop() {
        let e = expand(".macro m\n  m\n.endm\n  m\n").err().unwrap();
        assert!(
            e.message.contains("nested more than 64 deep"),
            "{}",
            e.message
        );
    }
}
