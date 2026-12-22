//! The decompiler's ActionScript 3.0 tree and its printer.

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Undefined,
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    /// `/pattern/flags`.
    Regex(String, String),
    This,
    /// The global scope object (`getglobalscope`): only read through.
    Global,
    /// A method's activation object: its slots are local variables.
    Activation,
    /// A `catch` clause's scope object: slot 1 is its variable.
    CatchScope(String),
    /// A `with` statement's object as a scope.
    WithScope(Box<Expr>),
    /// A name as written, resolved through the scope chain (`trace`, `Math`, a local).
    Name(String),
    /// The object `findproperty` found for a name: `Name` once read through.
    Find(String),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    /// `obj..name`.
    Descendants(Box<Expr>, String),
    /// `list.(condition)`.
    Filter(Box<Expr>, Box<Expr>),
    /// `super.name`.
    Super(String),
    /// `super(…)`: only as a call.
    SuperCtor,
    Call(Box<Expr>, Vec<Expr>),
    New(Box<Expr>, Vec<Expr>),
    Unary(&'static str, Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Array(Vec<Expr>),
    Object(Vec<(Expr, Expr)>),
    Func(Box<FuncDef>),
    Assign(Box<Expr>, Box<Expr>),
    /// An assignment the code shows was written as a value: never made a statement of its own.
    Nested(Box<Expr>),
    /// `x++` / `x--` (true: `++`), as a value or a statement.
    PostInc(Box<Expr>, bool),
    /// `++x` / `--x`.
    PreInc(Box<Expr>, bool),
    /// `increment`/`decrement` of a value (`x + 1` as the compiler writes `x++`).
    Step(Box<Expr>, bool),
    /// `Vector.<T>`.
    TypeApply(Box<Expr>, Vec<Expr>),
    /// The key / value a `for … in` / `for each` gives its variable (only while its body's first
    /// statement is read).
    ForKey,
    ForValue,
    /// `(e)`: parentheses the compiler reads differently (a conditional expression's
    /// comparison in them is a branch of its own).
    Paren(Box<Expr>),
    /// An XML literal's source.
    Xml(String),
    /// A value escaped for an XML literal's attribute (true) or element: only within one.
    Escaped(bool, Box<Expr>),
    /// `a, b`: a `for` loop's steps.
    Comma(Vec<Expr>),
    /// Something to evaluate before the value that follows it (only while reading).
    First(Box<Expr>),
    /// A value converted to a type by the compiler (`convert_i`, `coerce String`): printed as the
    /// value. The type says what a local it is stored into was declared as.
    Conv(Box<Expr>, String),
}

impl Expr {
    pub fn b(self) -> Box<Expr> {
        Box::new(self)
    }
    /// A name's text (none for anything else).
    pub fn name(self) -> String {
        match self {
            Expr::Name(n) => n,
            _ => String::new(),
        }
    }
    /// Without the compiler's conversions.
    pub fn bare(&self) -> &Expr {
        match self {
            Expr::Conv(e, _) => e.bare(),
            e => e,
        }
    }
    pub fn into_bare(self) -> Expr {
        match self {
            Expr::Conv(e, _) => e.into_bare(),
            e => e,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: String,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FuncDef {
    pub name: Option<String>,
    pub params: Vec<Param>,
    /// `...rest`'s name.
    pub rest: Option<String>,
    pub ret: String,
    pub body: Vec<Stmt>,
}

pub type Catch = (String, String, Vec<Stmt>);

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Expr(Expr),
    /// `var name:Type [= value]`.
    Var(String, String, Option<Expr>),
    If(Expr, Vec<Stmt>, Option<Vec<Stmt>>),
    While(Expr, Vec<Stmt>),
    DoWhile(Vec<Stmt>, Expr),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Box<Stmt>>, Vec<Stmt>),
    /// `for [each] (target in obj)`.
    ForIn(bool, Expr, Expr, Vec<Stmt>),
    Switch(Expr, Vec<(Vec<Option<Expr>>, Vec<Stmt>)>),
    Break(Option<String>),
    Continue(Option<String>),
    Return(Option<Expr>),
    Throw(Expr),
    /// `default xml namespace = e;`
    DefaultXmlNs(Expr),
    Try(Vec<Stmt>, Vec<Catch>, Option<Vec<Stmt>>),
    With(Expr, Vec<Stmt>),
    Label(String, Box<Stmt>),
    Function(FuncDef),
    Comment(String),
}

// ------------------------------------------------------------------------------------------
// Printing

pub fn indent(o: &mut String, n: usize) {
    for _ in 0..n {
        o.push_str("    ");
    }
}

pub fn string_lit(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A number as ActionScript reads it back to the same double.
pub fn number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if n == n.trunc() && n.abs() < 1e21 {
        // `0.0` stays a double (`1.0` is read as the integer 1).
        if n == 0.0 {
            return if n.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
        }
        return format!("{}", n as i64);
    }
    format!("{n:?}")
}

/// A pattern as written between `/`s: line breaks escaped, `/` escaped.
fn regex_source(p: &str) -> String {
    let mut o = String::new();
    let mut esc = false;
    let mut class = false;
    for c in p.chars() {
        match c {
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            '/' if !esc && !class => o.push_str("\\/"),
            c => o.push(c),
        }
        if !esc {
            match c {
                '[' => class = true,
                ']' => class = false,
                _ => {}
            }
        }
        esc = !esc && c == '\\';
    }
    o
}

fn bin_prec(op: &str) -> u8 {
    match op {
        "||" => 3,
        "&&" => 4,
        "|" => 5,
        "^" => 6,
        "&" => 7,
        "==" | "!=" | "===" | "!==" => 8,
        "<" | ">" | "<=" | ">=" | "instanceof" | "is" | "as" | "in" => 9,
        "<<" | ">>" | ">>>" => 10,
        "+" | "-" => 11,
        "*" | "/" | "%" => 12,
        _ => 1,
    }
}

/// `s` as a name source can have: other characters as `_` and their code, a reserved word with
/// `_` after it (obfuscators and other languages' compilers use both; the compiler doesn't find
/// every base class in a package with a `$`).
pub fn legal_name(s: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    if RESERVED.contains(&s) && s != "to" {
        return format!("{s}_");
    }
    let mut o = String::new();
    if s.is_empty() || s.starts_with(|c: char| c.is_numeric()) {
        o.push('_');
    }
    for c in s.chars() {
        if word(c) {
            o.push(c);
        } else {
            let _ = write!(o, "_{:02X}", c as u32);
        }
    }
    o
}

pub fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(ch) if ch.is_alphabetic() || ch == '_' || ch == '$')
        && c.all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$')
        && !RESERVED.contains(&s)
}

const RESERVED: &[&str] = &[
    "as",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "delete",
    "do",
    "else",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "internal",
    "is",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "to",
    "true",
    "try",
    "typeof",
    "use",
    "var",
    "void",
    "while",
    "with",
];

#[derive(Debug)]
pub struct Printer;

impl Printer {
    pub fn expr(&self, e: &Expr, ind: usize) -> String {
        self.expr_p(e, ind).0
    }

    /// Text and precedence (higher binds tighter).
    fn expr_p(&self, e: &Expr, ind: usize) -> (String, u8) {
        match e {
            Expr::Undefined => ("undefined".into(), 20),
            Expr::Null => ("null".into(), 20),
            Expr::Bool(b) => (b.to_string(), 20),
            Expr::Int(n) => (n.to_string(), if *n < 0 { 14 } else { 20 }),
            Expr::Num(n) => {
                let s = number(*n);
                let p = if s.starts_with('-') { 14 } else { 20 };
                (s, p)
            }
            Expr::Str(s) => (string_lit(s), 20),
            Expr::Regex(p, f) => (format!("/{}/{f}", regex_source(p)), 20),
            Expr::This => ("this".into(), 20),
            Expr::Global => ("global".into(), 20),
            Expr::Activation => ("activation".into(), 20),
            Expr::CatchScope(n) => (n.clone(), 20),
            Expr::WithScope(e) => self.expr_p(e, ind),
            Expr::Name(n) | Expr::Find(n) => (n.clone(), 20),
            Expr::Member(o, n) => {
                let (s, p) = self.expr_p(o, ind);
                let s = if p < 17 || matches!(**o, Expr::Int(_) | Expr::Num(_)) { format!("({s})") } else { s };
                (format!("{s}.{n}"), 18)
            }
            Expr::Descendants(o, n) => {
                let (s, p) = self.expr_p(o, ind);
                let s = if p < 17 { format!("({s})") } else { s };
                (format!("{s}..{n}"), 18)
            }
            Expr::Filter(o, c) => {
                let (s, p) = self.expr_p(o, ind);
                let s = if p < 17 { format!("({s})") } else { s };
                (format!("{s}.({})", self.expr(c, ind)), 18)
            }
            Expr::Index(o, i) => {
                let (s, p) = self.expr_p(o, ind);
                let s = if p < 17 { format!("({s})") } else { s };
                (format!("{s}[{}]", self.expr(i, ind)), 18)
            }
            Expr::Super(n) => (format!("super.{n}"), 18),
            Expr::SuperCtor => ("super".into(), 18),
            Expr::Call(f, args) => {
                let (s, p) = self.expr_p(f, ind);
                let s = if p < 17 || matches!(**f, Expr::New(..)) { format!("({s})") } else { s };
                (format!("{s}({})", self.args(args, ind)), 18)
            }
            Expr::New(f, args) => {
                let (s, p) = self.expr_p(f, ind);
                let s = if p < 18 || matches!(**f, Expr::Call(..)) { format!("({s})") } else { s };
                (format!("new {s}({})", self.args(args, ind)), 17)
            }
            Expr::Unary(op, x) => {
                let (s, p) = self.expr_p(x, ind);
                let s = if p < 14 { format!("({s})") } else { s };
                let sep = if op.chars().all(char::is_alphabetic) || (*op == "-" && s.starts_with('-')) || (*op == "+" && s.starts_with('+')) {
                    " "
                } else {
                    ""
                };
                (format!("{op}{sep}{s}"), 14)
            }
            Expr::Bin(op, a, b) => {
                let q = bin_prec(op);
                let (sa, pa) = self.expr_p(a, ind);
                let (sb, pb) = self.expr_p(b, ind);
                let sa = if pa < q { format!("({sa})") } else { sa };
                // Left-associative: an equal-precedence right operand keeps its parentheses.
                let sb = if pb <= q { format!("({sb})") } else { sb };
                (format!("{sa} {op} {sb}"), q)
            }
            Expr::Cond(c, a, b) => {
                let (sc, pc) = self.expr_p(c, ind);
                let sc = if pc <= 2 { format!("({sc})") } else { sc };
                let (sa, pa) = self.expr_p(a, ind);
                let sa = if pa < 2 { format!("({sa})") } else { sa };
                let (sb, pb) = self.expr_p(b, ind);
                let sb = if pb < 2 { format!("({sb})") } else { sb };
                (format!("{sc} ? {sa} : {sb}"), 2)
            }
            Expr::Array(v) => (format!("[{}]", self.args(v, ind)), 20),
            Expr::Object(v) => {
                if v.is_empty() {
                    return ("{}".into(), 20);
                }
                let items: Vec<String> = v
                    .iter()
                    .map(|(k, x)| {
                        let key = match k {
                            Expr::Str(s) if is_ident(s) => s.clone(),
                            Expr::Int(n) if *n >= 0 => n.to_string(),
                            k => self.expr(k, ind),
                        };
                        format!("{key}: {}", self.expr(x, ind))
                    })
                    .collect();
                (format!("{{{}}}", items.join(", ")), 20)
            }
            Expr::Func(f) => {
                let mut o = String::new();
                self.function(&mut o, f, ind, false);
                (o, 19)
            }
            Expr::Assign(t, v) => {
                let st = self.expr(t, ind);
                // `x = x op y` as `x op= y` (a name or a member of a name: evaluated alike).
                if let Expr::Bin(op, a, b) = v.bare()
                    && **a == **t
                    && matches!(**t, Expr::Name(_) | Expr::Member(..))
                    && matches!(&**t, Expr::Name(_) | Expr::Member(_, _) if !matches!(&**t, Expr::Member(o, _) if !matches!(**o, Expr::Name(_) | Expr::This)))
                    && matches!(*op, "+" | "-" | "*" | "/" | "%" | "<<" | ">>" | ">>>" | "&" | "|" | "^")
                {
                    let (sb, pb) = self.expr_p(b, ind);
                    let sb = if pb < 1 { format!("({sb})") } else { sb };
                    return (format!("{st} {op}= {sb}"), 1);
                }
                let (sv, pv) = self.expr_p(v, ind);
                let sv = if pv < 1 { format!("({sv})") } else { sv };
                (format!("{st} = {sv}"), 1)
            }
            Expr::PostInc(x, inc) => {
                let (s, p) = self.expr_p(x, ind);
                let s = if p < 17 { format!("({s})") } else { s };
                (format!("{s}{}", if *inc { "++" } else { "--" }), 15)
            }
            Expr::PreInc(x, inc) => {
                let (s, p) = self.expr_p(x, ind);
                let s = if p < 17 { format!("({s})") } else { s };
                (format!("{}{s}", if *inc { "++" } else { "--" }), 14)
            }
            Expr::Step(x, inc) => {
                let (s, p) = self.expr_p(x, ind);
                let s = if p <= 11 { format!("({s})") } else { s };
                (format!("{s} {} 1", if *inc { "+" } else { "-" }), 11)
            }
            Expr::TypeApply(b, ps) => {
                let s = self.expr(b, ind);
                (format!("{s}.<{}>", self.args(ps, ind)), 18)
            }
            Expr::Xml(s) => (s.clone(), 20),
            Expr::Escaped(_, e) => self.expr_p(e, ind),
            Expr::ForKey => ("/*key*/".into(), 20),
            Expr::ForValue => ("/*value*/".into(), 20),
            Expr::Conv(e, _) | Expr::Nested(e) => self.expr_p(e, ind),
            Expr::Paren(e) => (format!("({})", self.expr(e, ind)), 20),
            Expr::First(e) => self.expr_p(e, ind),
            Expr::Comma(v) => (v.iter().map(|e| self.expr(e, ind)).collect::<Vec<_>>().join(", "), 0),
        }
    }

    fn args(&self, v: &[Expr], ind: usize) -> String {
        v.iter()
            .map(|e| {
                let (s, p) = self.expr_p(e, ind);
                if p < 1 { format!("({s})") } else { s }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn params(&self, f: &FuncDef) -> String {
        let mut v: Vec<String> = f
            .params
            .iter()
            .map(|p| {
                let mut s = format!("{}:{}", p.name, p.ty);
                if let Some(d) = &p.default {
                    let _ = write!(s, " = {}", self.expr(d, 0));
                }
                s
            })
            .collect();
        if let Some(r) = &f.rest {
            v.push(format!("...{r}"));
        }
        v.join(", ")
    }

    /// `function name(params):ret { body }` (no line break after it).
    pub fn function(&self, o: &mut String, f: &FuncDef, ind: usize, stmt: bool) {
        let _ = write!(o, "function {}({}):{}", f.name.as_deref().unwrap_or(""), self.params(f), f.ret);
        if !stmt {
            o.push(' ');
        }
        self.body(o, &f.body, ind);
    }

    /// `{` body `}` with the body one level in from `ind`.
    pub fn body(&self, o: &mut String, v: &[Stmt], ind: usize) {
        o.push_str("{\n");
        self.stmts(o, v, ind + 1);
        indent(o, ind);
        o.push('}');
    }

    pub fn stmts(&self, o: &mut String, v: &[Stmt], ind: usize) {
        for s in v {
            self.stmt(o, s, ind);
        }
    }

    fn simple(&self, s: &Stmt, ind: usize) -> String {
        match s {
            Stmt::Expr(e) => self.expr(e, ind),
            Stmt::Var(n, t, v) => match v {
                Some(v) => format!("var {n}:{t} = {}", self.expr(v, ind)),
                None => format!("var {n}:{t}"),
            },
            _ => String::new(),
        }
    }

    fn sub(&self, o: &mut String, v: &[Stmt], ind: usize) {
        o.push(' ');
        self.body(o, v, ind);
    }

    pub fn stmt(&self, o: &mut String, s: &Stmt, ind: usize) {
        indent(o, ind);
        match s {
            Stmt::Expr(e) => {
                let t = self.expr(e, ind);
                // A function or object literal can't start a statement.
                if t.starts_with('{') || t.starts_with("function") {
                    let _ = writeln!(o, "({t});");
                } else {
                    let _ = writeln!(o, "{t};");
                }
            }
            Stmt::Var(..) => {
                let _ = writeln!(o, "{};", self.simple(s, ind));
            }
            Stmt::If(c, a, b) => {
                let _ = write!(o, "if ({})", self.expr(c, ind));
                self.sub(o, a, ind);
                let mut els = b.as_ref();
                while let Some(e) = els {
                    if let [Stmt::If(c2, a2, b2)] = e.as_slice() {
                        let _ = write!(o, " else if ({})", self.expr(c2, ind));
                        self.sub(o, a2, ind);
                        els = b2.as_ref();
                    } else {
                        o.push_str(" else");
                        // An empty statement keeps the compiler's jump past an `else` that
                        // does nothing (`else { }` has none).
                        let empty = [Stmt::Expr(Expr::Name(String::new()))];
                        self.sub(o, if e.is_empty() { &empty } else { e }, ind);
                        break;
                    }
                }
                o.push('\n');
            }
            Stmt::While(c, b) => {
                let _ = write!(o, "while ({})", self.expr(c, ind));
                self.sub(o, b, ind);
                o.push('\n');
            }
            Stmt::DoWhile(b, c) => {
                o.push_str("do");
                self.sub(o, b, ind);
                let _ = writeln!(o, " while ({});", self.expr(c, ind));
            }
            Stmt::For(i, c, st, b) => {
                let i = i.as_ref().map(|s| self.simple(s, ind)).unwrap_or_default();
                let c = c.as_ref().map(|c| self.expr(c, ind)).unwrap_or_default();
                let st = st.as_ref().map(|s| self.simple(s, ind)).unwrap_or_default();
                let _ = write!(o, "for ({i}; {c}; {st})");
                self.sub(o, b, ind);
                o.push('\n');
            }
            Stmt::ForIn(each, t, obj, b) => {
                let t = match t {
                    Expr::Name(n) => n.clone(),
                    t => self.expr(t, ind),
                };
                let _ = write!(o, "for {}({t} in {})", if *each { "each " } else { "" }, self.expr(obj, ind));
                self.sub(o, b, ind);
                o.push('\n');
            }
            Stmt::Switch(v, cases) => {
                let _ = writeln!(o, "switch ({}) {{", self.expr(v, ind));
                for (labels, body) in cases {
                    for l in labels {
                        indent(o, ind + 1);
                        match l {
                            Some(e) => {
                                let _ = writeln!(o, "case {}:", self.expr(e, ind + 1));
                            }
                            None => o.push_str("default:\n"),
                        }
                    }
                    self.stmts(o, body, ind + 2);
                }
                indent(o, ind);
                o.push_str("}\n");
            }
            Stmt::Break(l) => {
                let _ = writeln!(o, "break{};", l.as_ref().map(|l| format!(" {l}")).unwrap_or_default());
            }
            Stmt::Continue(l) => {
                let _ = writeln!(o, "continue{};", l.as_ref().map(|l| format!(" {l}")).unwrap_or_default());
            }
            Stmt::Return(v) => match v {
                Some(v) => {
                    let _ = writeln!(o, "return {};", self.expr(v, ind));
                }
                None => o.push_str("return;\n"),
            },
            Stmt::Throw(v) => {
                let _ = writeln!(o, "throw {};", self.expr(v, ind));
            }
            Stmt::DefaultXmlNs(v) => {
                let _ = writeln!(o, "default xml namespace = {};", self.expr(v, ind));
            }
            Stmt::Try(b, catches, fin) => {
                o.push_str("try");
                self.sub(o, b, ind);
                for (n, t, c) in catches {
                    let _ = write!(o, " catch ({n}:{t})");
                    self.sub(o, c, ind);
                }
                if let Some(f) = fin {
                    o.push_str(" finally");
                    self.sub(o, f, ind);
                }
                o.push('\n');
            }
            Stmt::With(e, b) => {
                let _ = write!(o, "with ({})", self.expr(e, ind));
                self.sub(o, b, ind);
                o.push('\n');
            }
            Stmt::Label(l, s) => {
                let _ = writeln!(o, "{l}:");
                self.stmt(o, s, ind);
            }
            Stmt::Function(f) => {
                self.function(o, f, ind, true);
                o.push('\n');
            }
            Stmt::Comment(c) => {
                for (k, l) in c.lines().enumerate() {
                    if k > 0 {
                        indent(o, ind);
                    }
                    let _ = writeln!(o, "// {l}");
                }
            }
        }
    }
}
