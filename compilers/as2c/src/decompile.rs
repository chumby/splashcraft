//! AVM1 bytecode back to ActionScript 1.0 source.
//!
//! The actions are decoded into a tree (function, `with` and `try` bodies nested), then read
//! as the compiler writes them: a stack of expressions, statements where values are used up
//! (`Pop`, `SetVariable`, `SetMember`…), and control flow found by the compiler's own
//! patterns: backward jumps are loops (`while`, `for` when `continue` goes to a step,
//! `do … while`, `for … in` after `Enumerate2`), forward `If`s are `if`/`else`, `?:`, `&&`
//! and `||`, a register compared case by case is a `switch`. Code that doesn't follow the
//! patterns is an [`Error`] (show its assembly instead).
//!
//! What it writes compiles back (with this compiler, as ActionScript 1.0) to the same actions
//! for code the compiler wrote, as far as source can say it: names of register locals
//! (`local3`) and of the compiler's temporaries are lost.

use crate::avm1::{self, PushValue};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// Why the actions couldn't be turned into source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The action's offset in the block.
    pub offset: usize,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "at offset {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for Error {}

fn err<T>(offset: usize, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        offset,
        message: message.into(),
    })
}

/// Decompiler settings.
#[derive(Clone, Debug)]
pub struct Options {
    /// The movie's SWF version (how strings are read: UTF-8 from 6, else Latin-1).
    pub version: u8,
    /// An ActionScript 2.0 class block as its `class` (or `interface`) file; else as the
    /// ActionScript 1.0 code it was compiled to.
    pub classes: bool,
    /// The movie's scenes: (name, 0-based first frame). ActionScript 1.0 and 2.0 movies don't
    /// keep scene names; a jump into a scene not listed names it by its first frame.
    pub scenes: Vec<(String, u32)>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            version: 8,
            classes: true,
            scenes: Vec::new(),
        }
    }
}

/// What [`decompile`] made of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Code for a frame, `#initclip` or a handler (ActionScript 1.0).
    Script(String),
    /// An ActionScript 2.0 class or interface file, and the class's full name.
    Class { name: String, text: String },
}

impl Source {
    pub fn text(&self) -> &str {
        match self {
            Source::Script(t) | Source::Class { text: t, .. } => t,
        }
    }
}

/// The ActionScript 1.0 source of an action block (a frame's, `#initclip`'s, or an event
/// handler's body).
pub fn decompile(actions: &[u8], opts: Options) -> Result<String, Error> {
    decompile_source(actions, opts).map(|s| s.text().to_string())
}

/// As [`decompile`], saying whether it is a class file.
pub fn decompile_source(actions: &[u8], opts: Options) -> Result<Source, Error> {
    let ins = decode(actions, 0, actions.len())?;
    let mut d = Dec {
        version: opts.version,
        scenes: opts.scenes.clone(),
        pool: Vec::new(),
        regs: HashMap::new(),
        temps: HashMap::new(),
        overrides: HashMap::new(),
        stored: HashSet::new(),
        undeclared: HashSet::new(),
        run_id: 0,
        runs: 0,
    };
    let mut st = Vec::new();
    let mut body = Vec::new();
    d.run(
        &ins,
        0,
        ins.len(),
        &mut Vec::new(),
        &mut st,
        &mut body,
        None,
    )?;
    // A class block ends with a call nothing pops.
    body.extend(st.into_iter().map(Stmt::Expr));
    let mut out = String::new();
    let p = Printer {
        utf8: opts.version >= 6,
    };
    if opts.classes
        && let Some(c) = class_of(&body)
    {
        p.class(&mut out, &c);
        return Ok(Source::Class {
            name: c.name,
            text: out,
        });
    }
    p.stmts(&mut out, &body, 0);
    Ok(Source::Script(out))
}

// ---------------------------------------------------------------------------------------
// Decoding

#[derive(Debug)]
struct Insn {
    off: usize,
    next: usize,
    op: Op,
}

#[derive(Debug)]
enum Op {
    Code(u8),
    Push(Vec<PushValue>),
    Jump(usize),
    If(usize),
    Pool(Vec<Vec<u8>>),
    StoreReg(u8),
    GotoFrame(u16),
    GetUrl(Vec<u8>, Vec<u8>),
    GotoLabel(Vec<u8>),
    SetTarget(Vec<u8>),
    WaitForFrame(u16, u8),
    WaitForFrame2(u8),
    GetUrl2(u8),
    GotoFrame2(bool, u16),
    Func(Box<Func>),
    With(Vec<Insn>),
    Try(Box<TryBlock>),
}

#[derive(Debug)]
struct Func {
    name: Vec<u8>,
    /// (register, name); register 0: not in a register.
    params: Vec<(u8, Vec<u8>)>,
    v2: bool,
    flags: u16,
    /// DefineFunction2's register count.
    nregs: u8,
    body: Vec<Insn>,
}

#[derive(Debug)]
struct TryBlock {
    /// The catch variable: a name, or a register.
    var: Result<Vec<u8>, u8>,
    body: Vec<Insn>,
    catch: Option<Vec<Insn>>,
    finally: Option<Vec<Insn>>,
}

fn cstr(b: &[u8], i: &mut usize) -> Vec<u8> {
    let s = *i;
    while *i < b.len() && b[*i] != 0 {
        *i += 1;
    }
    let r = b[s..*i].to_vec();
    *i = (*i + 1).min(b.len());
    r
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([
        b.get(i).copied().unwrap_or(0),
        b.get(i + 1).copied().unwrap_or(0),
    ])
}

/// The actions in `data[from..to]`.
fn decode(data: &[u8], from: usize, to: usize) -> Result<Vec<Insn>, Error> {
    let mut out = Vec::new();
    let mut i = from;
    while i < to {
        let off = i;
        let code = data[i];
        let (body, mut next) = if code >= 0x80 {
            if i + 3 > to {
                return err(off, "a truncated action");
            }
            let len = u16_at(data, i + 1) as usize;
            if i + 3 + len > to {
                return err(off, "an action longer than its block");
            }
            (&data[i + 3..i + 3 + len], i + 3 + len)
        } else {
            (&data[i..i], i + 1)
        };
        let rel = |next: usize| -> Result<usize, Error> {
            let d = i16::from_le_bytes([
                body.first().copied().unwrap_or(0),
                body.get(1).copied().unwrap_or(0),
            ]);
            let t = next as i64 + d as i64;
            if t < 0 {
                return err(off, "a jump before the block");
            }
            Ok(t as usize)
        };
        let op = match code {
            0x96 => Op::Push(avm1::decode_push(body)),
            0x99 => Op::Jump(rel(next)?),
            0x9D => Op::If(rel(next)?),
            0x88 => {
                let n = u16_at(body, 0) as usize;
                let mut k = 2;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(cstr(body, &mut k));
                }
                Op::Pool(v)
            }
            0x87 => Op::StoreReg(body.first().copied().unwrap_or(0)),
            0x81 => Op::GotoFrame(u16_at(body, 0)),
            0x83 => {
                let mut k = 0;
                let u = cstr(body, &mut k);
                let t = cstr(body, &mut k);
                Op::GetUrl(u, t)
            }
            0x8C => Op::GotoLabel(cstr(body, &mut 0)),
            0x8B => Op::SetTarget(cstr(body, &mut 0)),
            0x8A => Op::WaitForFrame(u16_at(body, 0), body.get(2).copied().unwrap_or(0)),
            0x8D => Op::WaitForFrame2(body.first().copied().unwrap_or(0)),
            0x9A => Op::GetUrl2(body.first().copied().unwrap_or(0)),
            0x9F => {
                let f = body.first().copied().unwrap_or(0);
                let bias = if f & 2 != 0 { u16_at(body, 1) } else { 0 };
                Op::GotoFrame2(f & 1 != 0, bias)
            }
            0x9B | 0x8E => {
                let v2 = code == 0x8E;
                let mut k = 0;
                let name = cstr(body, &mut k);
                let n = u16_at(body, k) as usize;
                k += 2;
                let mut flags = 0;
                let mut nregs = 0;
                if v2 {
                    nregs = body.get(k).copied().unwrap_or(0);
                    k += 1;
                    flags = u16_at(body, k);
                    k += 2;
                }
                let mut params = Vec::with_capacity(n);
                for _ in 0..n {
                    let r = if v2 {
                        let r = body.get(k).copied().unwrap_or(0);
                        k += 1;
                        r
                    } else {
                        0
                    };
                    params.push((r, cstr(body, &mut k)));
                }
                let size = u16_at(body, k) as usize;
                if next + size > to {
                    return err(off, "a function longer than its block");
                }
                let inner = decode(data, next, next + size)?;
                next += size;
                Op::Func(Box::new(Func {
                    name,
                    params,
                    v2,
                    flags,
                    nregs,
                    body: inner,
                }))
            }
            0x94 => {
                let size = u16_at(body, 0) as usize;
                if next + size > to {
                    return err(off, "a with block longer than its block");
                }
                let inner = decode(data, next, next + size)?;
                next += size;
                Op::With(inner)
            }
            0x8F => {
                let flags = body.first().copied().unwrap_or(0);
                let (ts, cs, fs) = (
                    u16_at(body, 1) as usize,
                    u16_at(body, 3) as usize,
                    u16_at(body, 5) as usize,
                );
                let var = if flags & 4 != 0 {
                    Err(body.get(7).copied().unwrap_or(0))
                } else {
                    Ok(cstr(body, &mut 7))
                };
                if next + ts + cs + fs > to {
                    return err(off, "a try block longer than its block");
                }
                let t = decode(data, next, next + ts)?;
                let c = (flags & 1 != 0).then(|| decode(data, next + ts, next + ts + cs));
                let f = (flags & 2 != 0).then(|| decode(data, next + ts + cs, next + ts + cs + fs));
                let catch = c.transpose()?;
                let finally = f.transpose()?;
                next += ts + cs + fs;
                Op::Try(Box::new(TryBlock {
                    var,
                    body: t,
                    catch,
                    finally,
                }))
            }
            0x9E => Op::Code(0x9E),
            c if c >= 0x80 => return err(off, format!("action 0x{c:02x} isn't known")),
            c => Op::Code(c),
        };
        out.push(Insn { off, next, op });
        i = next;
    }
    Ok(out)
}

/// The index of the action at `off` in `ins` (the end, `ins.len()`, for the offset after
/// the last).
fn index(ins: &[Insn], off: usize) -> Option<usize> {
    if ins.last().is_some_and(|l| l.next == off) {
        return Some(ins.len());
    }
    ins.binary_search_by_key(&off, |x| x.off).ok()
}

/// The offset where `ins[..to]` ends.
fn end_off(ins: &[Insn], to: usize) -> usize {
    match ins.get(to) {
        Some(x) => x.off,
        None => ins.last().map_or(0, |x| x.next),
    }
}

// ---------------------------------------------------------------------------------------
// Expressions and statements

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Vec<u8>),
    /// A variable, `this`, a parameter, a register local.
    Name(String),
    /// `eval(…)`: a variable named by a string that isn't an identifier, or by an expression.
    Eval(Box<Expr>),
    Member(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    New(Box<Expr>, Vec<Expr>),
    Unary(&'static str, Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Array(Vec<Expr>),
    Object(Vec<(Expr, Expr)>),
    Func(Box<FuncDef>),
    /// An assignment used as a value.
    Assign(Box<Expr>, Box<Expr>),
    /// `x++` / `x--` (true: increment).
    PostInc(Box<Expr>, bool),
    /// Increment / Decrement of a value.
    Inc(Box<Expr>, bool),
    /// A value also stored in a temporary register (still on the stack).
    Temp(u8, Box<Expr>),
    /// A register nothing names.
    Reg(u8),
    /// A built-in function's call syntax: `length(s)`, `getProperty(t, _x)`.
    Fn(&'static str, Vec<Expr>),
    /// A property's name as `getProperty`/`setProperty` take it (`_x`).
    Prop(String),
    /// A getter or setter of the class, by its bare name (`width` for `this.__get__width()`).
    Accessor(String),
    /// The value a `switch` compares (while its cases are read).
    SwitchVal,
    /// The name a `for … in` gives its variable (while its first statement is read).
    ForInKey,
}

/// A `catch` clause: its variable, its type (ActionScript 2.0), its body.
type Catch = (String, Option<Expr>, Vec<Stmt>);

#[derive(Clone, Debug, PartialEq)]
struct FuncDef {
    name: String,
    params: Vec<String>,
    body: Vec<Stmt>,
}

#[derive(Clone, Debug, PartialEq)]
enum Stmt {
    Expr(Expr),
    Var(String, Option<Expr>),
    If(Expr, Vec<Stmt>, Option<Vec<Stmt>>),
    While(Expr, Vec<Stmt>),
    DoWhile(Vec<Stmt>, Expr),
    /// `for (init; cond; step) body`; true: it could as well be `init; while (cond) { body;
    /// step }` (the same actions, but other use counts for registers).
    For(Option<Box<Stmt>>, Expr, Option<Box<Stmt>>, Vec<Stmt>, bool),
    ForIn(bool, Expr, Expr, Vec<Stmt>),
    /// Groups of labels (`None`: default) and their statements.
    Switch(Expr, Vec<(Vec<Option<Expr>>, Vec<Stmt>)>),
    Break,
    Continue,
    Return(Option<Expr>),
    Throw(Expr),
    With(Expr, Vec<Stmt>),
    TellTarget(Expr, Vec<Stmt>),
    IfFrameLoaded(Expr, Vec<Stmt>),
    /// `try`, its `catch` clauses (name, type for ActionScript 2.0's typed ones, body) and
    /// `finally`.
    Try(Vec<Stmt>, Vec<Catch>, Option<Vec<Stmt>>),
    Function(FuncDef),
    Comment(String),
    /// `sub extends sup` (the Extends action): `sub.prototype.__proto__ = sup.prototype` …
    Extends(Expr, Expr),
    /// `class implements interfaces` (the ImplementsOp action).
    Implements(Expr, Vec<Expr>),
}

/// `!e`, simplified: `!!x` is `x`.
fn not(e: Expr) -> Expr {
    match e {
        Expr::Unary("!", x) => *x,
        Expr::Bool(b) => Expr::Bool(!b),
        e => Expr::Unary("!", Box::new(e)),
    }
}

const PROPS: [&str; 22] = [
    "_x",
    "_y",
    "_xscale",
    "_yscale",
    "_currentframe",
    "_totalframes",
    "_alpha",
    "_visible",
    "_width",
    "_height",
    "_rotation",
    "_target",
    "_framesloaded",
    "_name",
    "_droptarget",
    "_url",
    "_highquality",
    "_focusrect",
    "_soundbuftime",
    "_quality",
    "_xmouse",
    "_ymouse",
];

const RESERVED: [&str; 41] = [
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
    "instanceof",
    "new",
    "return",
    "switch",
    "this",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "true",
    "false",
    "null",
    "undefined",
    "add",
    "and",
    "eq",
    "ge",
    "gt",
    "le",
    "lt",
    "ne",
    "not",
    "or",
    "try",
    "catch",
    "finally",
    "throw",
    "on",
    "onClipEvent",
];

fn is_ident(s: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(s) else {
        return false;
    };
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_alphabetic() || f == '_' || f == '$')
        && c.all(|x| x.is_alphanumeric() || x == '_' || x == '$')
        && !RESERVED.contains(&s)
}

/// A variable named by `name` (a string, or an expression).
fn variable(name: Expr) -> Expr {
    match name {
        // `_x` alone is a property of the current clip, not a variable.
        Expr::Str(s)
            if (is_ident(&s) && !PROPS.iter().any(|p| p.as_bytes() == s.as_slice()))
                || s == b"this" =>
        {
            Expr::Name(String::from_utf8_lossy(&s).into_owned())
        }
        n => Expr::Eval(Box::new(n)),
    }
}

/// The number a literal is, if it is one.
fn num(e: &Expr) -> Option<f64> {
    match e {
        Expr::Num(n) => Some(*n),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------
// The decompiler

#[derive(Clone, Debug)]
enum RegKind {
    /// A parameter, or `this`, `arguments`…
    Named(String),
    /// A `var` the compiler put in a register, by the name it is given.
    Local(String),
}

#[derive(Clone, Debug)]
enum TempState {
    /// It holds this value.
    Value(Expr),
    /// The statement at this index of run `.0`'s output assigned it to `.2`: read back
    /// straight after, that assignment is the value (`x = (a = 2)`), else what it assigned.
    Pending(usize, usize, Expr),
}

/// A loop or a `switch` being read: where `break` and `continue` go.
#[derive(Clone, Copy, Debug)]
struct Ctl {
    brk: usize,
    cont: Option<usize>,
    /// A `for … in`'s `break`: the code that empties the stack first.
    drain: Option<usize>,
}

struct Dec {
    version: u8,
    scenes: Vec<(String, u32)>,
    pool: Vec<Vec<u8>>,
    regs: HashMap<u8, RegKind>,
    temps: HashMap<u8, TempState>,
    overrides: HashMap<u8, Expr>,
    /// Register locals given a value so far (the first is `var`).
    stored: HashSet<u8>,
    /// Register locals read before any value: declared at the top.
    undeclared: HashSet<u8>,
    run_id: usize,
    runs: usize,
}

fn local_name(r: u8) -> String {
    format!("local{r}")
}

/// Names for register locals (register, and false for a parameter's fixed name) whose
/// symbol-table buckets put them in register order where their use counts tie: the
/// compiler numbers registers by use count, then by bucket (higher first).
fn local_names(holders: &[(u8, Option<&str>)]) -> HashMap<u8, String> {
    let mut out = HashMap::new();
    let mut upper: i64 = 16;
    for (k, &(r, fixed)) in holders.iter().enumerate() {
        if let Some(n) = fixed {
            upper = crate::scope::bucket(n) as i64;
            continue;
        }
        // The next parameter's bucket bounds it from below.
        let lower = holders[k + 1..]
            .iter()
            .find_map(|h| h.1.map(|n| crate::scope::bucket(n) as i64))
            .unwrap_or(0);
        let want = if upper > lower {
            upper - 1
        } else {
            upper.max(lower)
        };
        let base = local_name(r);
        let name = std::iter::once(base.clone())
            .chain((b'a'..=b'z').map(|c| format!("{base}{}", c as char)))
            .chain((b'a'..=b'z').flat_map(|c| {
                let base = base.clone();
                (b'a'..=b'z').map(move |d| format!("{base}{}{}", c as char, d as char))
            }))
            .find(|n| crate::scope::bucket(n) as i64 == want)
            .unwrap_or(base);
        upper = crate::scope::bucket(&name) as i64;
        out.insert(r, name);
    }
    out
}

impl Dec {
    /// The statements of `ins[from..to]`; `skip_head`: an index whose loop head is already
    /// being read.
    fn block(
        &mut self,
        ins: &[Insn],
        from: usize,
        to: usize,
        ctl: &mut Vec<Ctl>,
        skip_head: Option<usize>,
    ) -> Result<Vec<Stmt>, Error> {
        let mut st = Vec::new();
        let mut out = Vec::new();
        self.run(ins, from, to, ctl, &mut st, &mut out, skip_head)?;
        if let Some(e) = st.pop() {
            // A value left over: the compiler leaves none.
            let text = Printer::default().expr(&e, 0, 0);
            let text: String = text.chars().take(60).collect();
            return err(
                end_off(ins, to),
                format!(
                    "a value is left on the stack ({} in all): {text}",
                    st.len() + 1
                ),
            );
        }
        Ok(out)
    }

    /// `ins[from..to]` as one value with no statements, if it is one.
    fn value(&mut self, ins: &[Insn], from: usize, to: usize, ctl: &mut Vec<Ctl>) -> Option<Expr> {
        let saved = (self.temps.clone(), self.stored.clone(), self.pool.clone());
        let mut st = Vec::new();
        let mut out = Vec::new();
        let ok = self
            .run(ins, from, to, ctl, &mut st, &mut out, None)
            .is_ok();
        if ok && out.is_empty() && st.len() == 1 {
            return st.pop();
        }
        (self.temps, self.stored, self.pool) = saved;
        None
    }

    fn pop(&self, st: &mut Vec<Expr>, at: usize) -> Result<Expr, Error> {
        match st.pop() {
            Some(e) => Ok(e),
            None => err(at, "the stack is empty here"),
        }
    }

    /// A value as used: a temporary register's value stays in the register.
    fn used(&mut self, e: Expr) -> Expr {
        match e {
            Expr::Temp(r, v) => {
                self.temps.insert(r, TempState::Value((*v).clone()));
                *v
            }
            e => e,
        }
    }

    fn pop_used(&mut self, st: &mut Vec<Expr>, at: usize) -> Result<Expr, Error> {
        let e = self.pop(st, at)?;
        Ok(self.used(e))
    }

    /// An argument count, then that many values (first argument on top).
    fn args(&mut self, st: &mut Vec<Expr>, at: usize) -> Result<Vec<Expr>, Error> {
        let n = self.pop(st, at)?;
        let Some(n) = num(&n).filter(|n| *n >= 0.0 && n.fract() == 0.0) else {
            return err(at, "an argument count that isn't a number");
        };
        let mut v = Vec::with_capacity(n as usize);
        for _ in 0..n as usize {
            v.push(self.pop_used(st, at)?);
        }
        Ok(v)
    }

    /// The statement a jump to `t` is, from where `ctl` says.
    fn goto(&self, t: usize, ctl: &[Ctl]) -> Option<Stmt> {
        let inner = ctl.last()?;
        if inner.brk == t || inner.drain == Some(t) {
            return Some(Stmt::Break);
        }
        let lp = ctl.iter().rev().find(|c| c.cont.is_some())?;
        (lp.cont == Some(t)).then_some(Stmt::Continue)
    }

    /// `target = value` as a statement, or folded into a value on the stack (`x++` used).
    fn assign(&mut self, target: Expr, value: Expr, st: &mut Vec<Expr>, out: &mut Vec<Stmt>) {
        let (value, temp) = match value {
            Expr::Temp(r, v) => (*v, Some(r)),
            v => (v, None),
        };
        // `f(x++)`: the old value is on the stack, below.
        if let Expr::Inc(x, up) = &value
            && **x == target
            && st.last() == Some(&target)
            && temp.is_none()
        {
            st.pop();
            st.push(Expr::PostInc(Box::new(target), *up));
            return;
        }
        out.push(Stmt::Expr(Expr::Assign(
            Box::new(target.clone()),
            Box::new(value),
        )));
        if let Some(r) = temp {
            self.temps
                .insert(r, TempState::Pending(self.run_id, out.len() - 1, target));
        }
    }

    /// A register read.
    fn reg(&mut self, r: u8, out: &mut Vec<Stmt>) -> Expr {
        if let Some(e) = self.overrides.get(&r) {
            return e.clone();
        }
        match self.regs.get(&r) {
            Some(RegKind::Named(n)) => return Expr::Name(n.clone()),
            Some(RegKind::Local(n)) => {
                if !self.stored.contains(&r) {
                    self.undeclared.insert(r);
                }
                return Expr::Name(n.clone());
            }
            None => {}
        }
        match self.temps.get(&r).cloned() {
            // The compiler's chained assignments use register 0; class blocks keep the
            // class and its prototype in others.
            Some(TempState::Pending(run, ix, _))
                if r == 0 && run == self.run_id && ix + 1 == out.len() =>
            {
                if let Some(Stmt::Expr(e @ Expr::Assign(..))) = out.pop() {
                    self.temps.remove(&r);
                    return e;
                }
                Expr::Reg(r)
            }
            Some(TempState::Pending(_, _, target)) => target,
            Some(TempState::Value(v)) => v,
            _ => Expr::Reg(r),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        ins: &[Insn],
        from: usize,
        to: usize,
        ctl: &mut Vec<Ctl>,
        st: &mut Vec<Expr>,
        out: &mut Vec<Stmt>,
        skip_head: Option<usize>,
    ) -> Result<(), Error> {
        self.runs += 1;
        let saved_run = self.run_id;
        self.run_id = self.runs;
        let r = self.run_inner(ins, from, to, ctl, st, out, skip_head);
        self.run_id = saved_run;
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn run_inner(
        &mut self,
        ins: &[Insn],
        from: usize,
        to: usize,
        ctl: &mut Vec<Ctl>,
        st: &mut Vec<Expr>,
        out: &mut Vec<Stmt>,
        skip_head: Option<usize>,
    ) -> Result<(), Error> {
        let mut i = from;
        while i < to {
            let at = ins[i].off;
            // `return` in a `for … in` first empties the stack of the names left to visit.
            if i + 3 < to
                && matches!(&ins[i].op, Op::Push(v) if v.as_slice() == [PushValue::Null])
                && matches!(ins[i + 1].op, Op::Code(0x49 | 0x66))
                && matches!(ins[i + 2].op, Op::Code(0x12))
                && matches!(ins[i + 3].op, Op::If(t) if t == at)
                && ctl.iter().any(|c| c.drain.is_some() || c.cont.is_some())
            {
                i += 4;
                continue;
            }
            // A loop starts here: something later jumps back to it.
            if skip_head != Some(i)
                && let Some(k) = (i + 1..to)
                    .rev()
                    .find(|&k| matches!(ins[k].op, Op::Jump(t) | Op::If(t) if t == at))
            {
                if !st.is_empty() {
                    return err(at, "a loop starts with values on the stack");
                }
                i = self.looped(ins, i, k, to, ctl, out)?;
                continue;
            }
            match &ins[i].op {
                // `var d = stop();`: the compiler pushes the name, does the statement and
                // sets undefined to undefined, leaving the name on the stack.
                Op::Push(vals)
                    if vals.as_slice() == [PushValue::Undefined, PushValue::Undefined]
                        && i + 1 < to
                        && matches!(ins[i + 1].op, Op::Code(0x3C | 0x1D))
                        && matches!(out.last(), Some(Stmt::Expr(Expr::Fn(..))))
                        && matches!(st.last(), Some(Expr::Str(n)) if is_ident(n)) =>
                {
                    let Some(Stmt::Expr(f)) = out.pop() else {
                        unreachable!()
                    };
                    let Some(Expr::Str(n)) = st.pop() else {
                        unreachable!()
                    };
                    let n = String::from_utf8_lossy(&n).into_owned();
                    if matches!(ins[i + 1].op, Op::Code(0x3C)) {
                        out.push(Stmt::Var(n, Some(f)));
                    } else {
                        out.push(Stmt::Expr(Expr::Assign(
                            Box::new(Expr::Name(n)),
                            Box::new(f),
                        )));
                    }
                    i += 2;
                    continue;
                }
                Op::Push(vals) => {
                    for v in vals {
                        let e = match v {
                            PushValue::Str(s) => Expr::Str(s.clone()),
                            PushValue::Float(f) => Expr::Num(*f as f64),
                            PushValue::Double(d) => Expr::Num(*d),
                            PushValue::Int(n) => Expr::Num(*n as f64),
                            PushValue::Null => Expr::Null,
                            PushValue::Undefined => Expr::Undefined,
                            PushValue::Bool(b) => Expr::Bool(*b),
                            PushValue::Reg(r) => self.reg(*r, out),
                            PushValue::Const(c) => match self.pool.get(*c as usize) {
                                Some(s) => Expr::Str(s.clone()),
                                None => return err(at, format!("constant {c} isn't in the pool")),
                            },
                        };
                        st.push(e);
                    }
                }
                Op::Pool(p) => self.pool = p.clone(),
                Op::Jump(t) => {
                    let t = *t;
                    match self.goto(t, ctl) {
                        Some(s) => out.push(s),
                        None => return err(at, "a jump that isn't a break or a continue"),
                    }
                }
                Op::If(t) => {
                    i = self.branch(ins, i, *t, to, ctl, st, out)?;
                    continue;
                }
                Op::StoreReg(r) => {
                    let r = *r;
                    if let Some(next) = self.switch(ins, i, r, to, ctl, st, out)? {
                        i = next;
                        continue;
                    }
                    let v = self.pop(st, at)?;
                    let pops = i + 1 < to && matches!(ins[i + 1].op, Op::Code(0x17));
                    match self.regs.get(&r).cloned() {
                        Some(RegKind::Named(n)) => {
                            let t = Expr::Name(n);
                            if pops {
                                let v = self.used(v);
                                self.assign(t, v, st, out);
                                i += 2;
                                continue;
                            }
                            let v = self.used(v);
                            st.push(Expr::Assign(Box::new(t), Box::new(v)));
                        }
                        Some(RegKind::Local(name)) => {
                            let v = self.used(v);
                            if pops {
                                if self.stored.insert(r) && !self.undeclared.contains(&r) {
                                    // `var x;` stores undefined too (and counts one use less).
                                    let v = (v != Expr::Undefined).then_some(v);
                                    out.push(Stmt::Var(name, v));
                                } else {
                                    self.assign(Expr::Name(name), v, st, out);
                                }
                                i += 2;
                                continue;
                            }
                            self.stored.insert(r);
                            st.push(Expr::Assign(Box::new(Expr::Name(name)), Box::new(v)));
                        }
                        None => {
                            if pops {
                                // A temporary set and dropped: kept for its reads.
                                let v = self.used(v);
                                self.temps.insert(r, TempState::Value(v));
                                i += 2;
                                continue;
                            }
                            let v = self.used(v);
                            st.push(Expr::Temp(r, Box::new(v)));
                        }
                    }
                }
                Op::GotoFrame(f) => {
                    let play = i + 1 < to && matches!(ins[i + 1].op, Op::Code(0x06));
                    let name = if play { "gotoAndPlay" } else { "gotoAndStop" };
                    out.push(Stmt::Expr(Expr::Fn(name, vec![Expr::Num(*f as f64 + 1.0)])));
                    if play {
                        i += 1;
                    }
                }
                Op::GotoLabel(l) => {
                    let play = i + 1 < to && matches!(ins[i + 1].op, Op::Code(0x06));
                    let name = if play { "gotoAndPlay" } else { "gotoAndStop" };
                    out.push(Stmt::Expr(Expr::Fn(name, vec![Expr::Str(l.clone())])));
                    if play {
                        i += 1;
                    }
                }
                Op::GotoFrame2(play, bias) => {
                    let f = self.pop_used(st, at)?;
                    let name = if *play { "gotoAndPlay" } else { "gotoAndStop" };
                    // A frame of another scene: `gotoAndPlay("Scene 2", f)`.
                    let args = if *bias != 0 {
                        let start = u32::from(*bias);
                        let scene = match self.scenes.iter().find(|(_, s)| *s == start) {
                            Some((n, _)) => n.clone(),
                            None => {
                                out.push(Stmt::Comment(format!(
                                    "the scene that starts at frame {} (the movie doesn't keep scene names)",
                                    start + 1
                                )));
                                format!("Scene at frame {}", start + 1)
                            }
                        };
                        vec![Expr::Str(scene.into_bytes()), f]
                    } else {
                        vec![f]
                    };
                    out.push(Stmt::Expr(Expr::Fn(name, args)));
                }
                Op::GetUrl(u, t) => out.push(Stmt::Expr(get_url(u, t))),
                Op::GetUrl2(flags) => {
                    let target = self.pop_used(st, at)?;
                    let url = self.pop_used(st, at)?;
                    out.push(Stmt::Expr(get_url2(*flags, url, target)));
                }
                Op::SetTarget(name) => {
                    if name.is_empty() {
                        return err(at, "a tellTarget's end without its start");
                    }
                    let target = Expr::Str(name.clone());
                    i = self.tell_target(ins, i, to, target, ctl, out)?;
                    continue;
                }
                Op::WaitForFrame(f, skip) => {
                    let end = (i + 1 + *skip as usize).min(to);
                    let body = self.block(ins, i + 1, end, ctl, None)?;
                    out.push(Stmt::IfFrameLoaded(Expr::Num(*f as f64 + 1.0), body));
                    i = end;
                    continue;
                }
                Op::WaitForFrame2(skip) => {
                    let f = self.pop_used(st, at)?;
                    let end = (i + 1 + *skip as usize).min(to);
                    let body = self.block(ins, i + 1, end, ctl, None)?;
                    out.push(Stmt::IfFrameLoaded(f, body));
                    i = end;
                    continue;
                }
                Op::Func(f) => {
                    let def = self.function(f)?;
                    if f.name.is_empty() {
                        st.push(Expr::Func(Box::new(def)));
                    } else {
                        out.push(Stmt::Function(def));
                    }
                }
                Op::With(body) => {
                    let obj = self.pop_used(st, at)?;
                    let b = self.block(body, 0, body.len(), &mut ctl.clone(), None)?;
                    out.push(Stmt::With(obj, b));
                }
                Op::Try(t) => {
                    let s = self.try_block(t, ctl)?;
                    out.push(s);
                }
                Op::Code(c) => {
                    i = self.code(ins, i, *c, to, ctl, st, out)?;
                    continue;
                }
            }
            i += 1;
        }
        Ok(())
    }

    /// A simple action at `i`; the index to go on from.
    #[allow(clippy::too_many_arguments)]
    fn code(
        &mut self,
        ins: &[Insn],
        i: usize,
        c: u8,
        to: usize,
        ctl: &mut Vec<Ctl>,
        st: &mut Vec<Expr>,
        out: &mut Vec<Stmt>,
    ) -> Result<usize, Error> {
        let at = ins[i].off;
        let next_is =
            |k: usize, code: u8| i + k < to && matches!(ins[i + k].op, Op::Code(c) if c == code);
        let bin = |op: &'static str, st: &mut Vec<Expr>, d: &mut Dec| -> Result<(), Error> {
            let b = d.pop_used(st, at)?;
            let a = d.pop_used(st, at)?;
            st.push(Expr::Bin(op, Box::new(a), Box::new(b)));
            Ok(())
        };
        let un = |name: &'static str, st: &mut Vec<Expr>, d: &mut Dec| -> Result<(), Error> {
            let a = d.pop_used(st, at)?;
            st.push(Expr::Fn(name, vec![a]));
            Ok(())
        };
        let stmt =
            |name: &'static str, out: &mut Vec<Stmt>| out.push(Stmt::Expr(Expr::Fn(name, vec![])));
        match c {
            0x00 => {}
            0x04 => stmt("nextFrame", out),
            0x05 => stmt("prevFrame", out),
            0x06 => stmt("play", out),
            0x07 => stmt("stop", out),
            0x08 => stmt("toggleHighQuality", out),
            0x09 => stmt("stopAllSounds", out),
            0x0A => bin("+", st, self)?,
            0x0B => {
                let b = self.pop_used(st, at)?;
                let a = self.pop_used(st, at)?;
                // `-x` is `0 - x`.
                if num(&a) == Some(0.0) && num(&b).is_none() {
                    st.push(Expr::Unary("-", Box::new(b)));
                } else {
                    st.push(Expr::Bin("-", Box::new(a), Box::new(b)));
                }
            }
            0x0C => bin("*", st, self)?,
            0x0D => bin("/", st, self)?,
            0x0E => bin("==", st, self)?,
            0x0F => bin("<", st, self)?,
            0x10 => bin("and", st, self)?,
            0x11 => bin("or", st, self)?,
            0x12 => {
                let a = self.pop_used(st, at)?;
                st.push(not(a));
            }
            0x13 => bin("eq", st, self)?,
            0x14 => un("length", st, self)?,
            0x15 => {
                let n = self.pop_used(st, at)?;
                let k = self.pop_used(st, at)?;
                let s = self.pop_used(st, at)?;
                st.push(Expr::Fn("substring", vec![s, k, n]));
            }
            // A class block's package checks pop an empty stack.
            0x17 if st.is_empty() => {}
            0x17 => {
                let e = self.pop(st, at)?;
                match e {
                    // A temporary set and dropped.
                    Expr::Temp(r, v) => {
                        self.temps.insert(r, TempState::Value(*v));
                    }
                    e => out.push(Stmt::Expr(e)),
                }
            }
            0x18 => un("int", st, self)?,
            0x1C => {
                let n = self.pop_used(st, at)?;
                st.push(variable(n));
            }
            0x1D => {
                let v = self.pop(st, at)?;
                let n = self.pop_used(st, at)?;
                match variable(n) {
                    Expr::Eval(n) => {
                        let v = self.used(v);
                        out.push(Stmt::Expr(Expr::Fn("set", vec![*n, v])));
                    }
                    t => self.assign(t, v, st, out),
                }
            }
            0x20 => {
                let t = self.pop_used(st, at)?;
                return self.tell_target(ins, i, to, t, ctl, out);
            }
            0x21 => bin("add", st, self)?,
            0x22 => {
                let p = self.pop_used(st, at)?;
                let t = self.pop_used(st, at)?;
                let prop = prop_name(&p);
                match (&t, prop) {
                    (Expr::Str(s), Some(n)) if s.is_empty() => st.push(Expr::Name(n)),
                    (_, Some(n)) => st.push(Expr::Fn("getProperty", vec![t, Expr::Prop(n)])),
                    _ => st.push(Expr::Fn("getProperty", vec![t, p])),
                }
            }
            0x23 => {
                let v = self.pop_used(st, at)?;
                let p = self.pop_used(st, at)?;
                let t = self.pop_used(st, at)?;
                let prop = prop_name(&p);
                match (&t, prop) {
                    (Expr::Str(s), Some(n)) if s.is_empty() => {
                        self.assign(Expr::Name(n), v, st, out);
                    }
                    (_, Some(n)) => out.push(Stmt::Expr(Expr::Fn(
                        "setProperty",
                        vec![t, Expr::Prop(n), v],
                    ))),
                    _ => out.push(Stmt::Expr(Expr::Fn("setProperty", vec![t, p, v]))),
                }
            }
            0x24 => {
                let depth = self.pop_used(st, at)?;
                let name = self.pop_used(st, at)?;
                let target = self.pop_used(st, at)?;
                let depth = match depth {
                    Expr::Num(n) if n >= 16384.0 => Expr::Num(n - 16384.0),
                    Expr::Bin("+", a, b) if num(&b) == Some(16384.0) => *a,
                    Expr::Bin("+", a, b) if num(&a) == Some(16384.0) => *b,
                    d => Expr::Bin("-", Box::new(d), Box::new(Expr::Num(16384.0))),
                };
                out.push(Stmt::Expr(Expr::Fn(
                    "duplicateMovieClip",
                    vec![target, name, depth],
                )));
            }
            0x25 => {
                let t = self.pop_used(st, at)?;
                out.push(Stmt::Expr(Expr::Fn("removeMovieClip", vec![t])));
            }
            0x26 => {
                let v = self.pop_used(st, at)?;
                out.push(Stmt::Expr(Expr::Fn("trace", vec![v])));
            }
            0x27 => {
                let target = self.pop_used(st, at)?;
                let lock = self.pop_used(st, at)?;
                let constrain = self.pop_used(st, at)?;
                let lock = match lock {
                    Expr::Num(n) => Expr::Bool(n != 0.0),
                    e => e,
                };
                let mut args = vec![target, lock];
                match constrain {
                    Expr::Num(0.0) | Expr::Bool(false) => {}
                    _ => {
                        let b = self.pop_used(st, at)?;
                        let r = self.pop_used(st, at)?;
                        let t = self.pop_used(st, at)?;
                        let l = self.pop_used(st, at)?;
                        args.extend([l, t, r, b]);
                    }
                }
                out.push(Stmt::Expr(Expr::Fn("startDrag", args)));
            }
            0x28 => stmt("stopDrag", out),
            0x29 => bin("lt", st, self)?,
            0x2A => {
                let v = self.pop_used(st, at)?;
                out.push(Stmt::Throw(v));
            }
            0x2B => {
                let obj = self.pop_used(st, at)?;
                let class = self.pop_used(st, at)?;
                st.push(Expr::Call(Box::new(class), vec![obj]));
            }
            0x2C => {
                let class = self.pop_used(st, at)?;
                let ifaces = self.args(st, at)?;
                out.push(Stmt::Implements(class, ifaces));
            }
            0x30 => un("random", st, self)?,
            0x31 => un("mblength", st, self)?,
            0x32 => un("ord", st, self)?,
            0x33 => un("chr", st, self)?,
            0x34 => st.push(Expr::Fn("getTimer", vec![])),
            0x35 => {
                let n = self.pop_used(st, at)?;
                let k = self.pop_used(st, at)?;
                let s = self.pop_used(st, at)?;
                st.push(Expr::Fn("mbsubstring", vec![s, k, n]));
            }
            0x36 => un("mbord", st, self)?,
            0x37 => un("mbchr", st, self)?,
            0x3A => {
                let n = self.pop_used(st, at)?;
                let o = self.pop_used(st, at)?;
                st.push(Expr::Unary(
                    "delete ",
                    Box::new(Expr::Member(Box::new(o), Box::new(n))),
                ));
            }
            0x3B => {
                let n = self.pop_used(st, at)?;
                st.push(Expr::Unary("delete ", Box::new(variable(n))));
            }
            0x3C => {
                let v = self.pop_used(st, at)?;
                let n = self.pop_used(st, at)?;
                match n {
                    Expr::Str(s) if is_ident(&s) => {
                        out.push(Stmt::Var(String::from_utf8_lossy(&s).into_owned(), Some(v)));
                    }
                    _ => return err(at, "var with a name that isn't an identifier"),
                }
            }
            0x41 => {
                let n = self.pop_used(st, at)?;
                match n {
                    Expr::Str(s) if is_ident(&s) => {
                        out.push(Stmt::Var(String::from_utf8_lossy(&s).into_owned(), None));
                    }
                    _ => return err(at, "var with a name that isn't an identifier"),
                }
            }
            0x3D => {
                let name = self.pop_used(st, at)?;
                let args = self.args(st, at)?;
                // `["ASnative"](5, 60)`: an array called is a call by its (only) name.
                let callee = match name {
                    a @ Expr::Array(_) => a,
                    n => variable(n),
                };
                st.push(Expr::Call(Box::new(callee), args));
            }
            0x3E => {
                let v = self.pop_used(st, at)?;
                out.push(Stmt::Return((v != Expr::Undefined).then_some(v)));
            }
            0x3F => bin("%", st, self)?,
            0x40 => {
                let name = self.pop_used(st, at)?;
                let args = self.args(st, at)?;
                st.push(Expr::New(Box::new(variable(name)), args));
            }
            0x42 => {
                let v = self.args(st, at)?;
                st.push(Expr::Array(v));
            }
            0x43 => {
                let n = self.pop(st, at)?;
                let Some(n) = num(&n) else {
                    return err(at, "an object's size that isn't a number");
                };
                let mut v = Vec::with_capacity(n as usize);
                for _ in 0..n as usize {
                    let val = self.pop_used(st, at)?;
                    let key = self.pop_used(st, at)?;
                    v.push((key, val));
                }
                v.reverse();
                st.push(Expr::Object(v));
            }
            0x44 => {
                let a = self.pop_used(st, at)?;
                st.push(Expr::Unary("typeof ", Box::new(a)));
            }
            0x45 => un("targetPath", st, self)?,
            0x46 | 0x55 => return self.for_in(ins, i, c == 0x46, to, ctl, st, out),
            0x47 => bin("+", st, self)?,
            0x48 => bin("<", st, self)?,
            0x49 => bin("==", st, self)?,
            0x4A => un("Number", st, self)?,
            0x4B => un("String", st, self)?,
            0x4C => {
                // `a || b`, `a && b`.
                if let Some(Op::If(t)) = ins.get(i + 1).map(|x| &x.op)
                    && next_is(2, 0x17)
                    && let Some(r) = self.logic(ins, i + 3, *t, to, ctl, st, "||")?
                {
                    return Ok(r);
                }
                if next_is(1, 0x12)
                    && let Some(Op::If(t)) = ins.get(i + 2).map(|x| &x.op)
                    && next_is(3, 0x17)
                    && let Some(r) = self.logic(ins, i + 4, *t, to, ctl, st, "&&")?
                {
                    return Ok(r);
                }
                let top = self.pop(st, at)?;
                st.push(top.clone());
                st.push(top);
            }
            0x4D => {
                // Legacy 5's `a > b`: a, b, StackSwap, Less2.
                if next_is(1, 0x48) {
                    let b = self.pop_used(st, at)?;
                    let a = self.pop_used(st, at)?;
                    st.push(Expr::Bin(">", Box::new(a), Box::new(b)));
                    return Ok(i + 2);
                }
                let b = self.pop(st, at)?;
                let a = self.pop(st, at)?;
                st.push(b);
                st.push(a);
            }
            0x4E => {
                let n = self.pop_used(st, at)?;
                let o = self.pop_used(st, at)?;
                st.push(Expr::Member(Box::new(o), Box::new(n)));
            }
            0x4F => {
                let v = self.pop(st, at)?;
                let n = self.pop_used(st, at)?;
                let o = self.pop_used(st, at)?;
                self.assign(Expr::Member(Box::new(o), Box::new(n)), v, st, out);
            }
            0x50 | 0x51 => {
                let a = self.pop_used(st, at)?;
                st.push(Expr::Inc(Box::new(a), c == 0x50));
            }
            0x52 | 0x53 => {
                let name = self.pop_used(st, at)?;
                let obj = self.pop_used(st, at)?;
                let args = self.args(st, at)?;
                let callee = match name {
                    Expr::Undefined => obj,
                    n => Expr::Member(Box::new(obj), Box::new(n)),
                };
                st.push(if c == 0x52 {
                    Expr::Call(Box::new(callee), args)
                } else {
                    Expr::New(Box::new(callee), args)
                });
            }
            0x54 => bin("instanceof", st, self)?,
            0x60 => bin("&", st, self)?,
            0x61 => bin("|", st, self)?,
            0x62 => {
                let b = self.pop_used(st, at)?;
                let a = self.pop_used(st, at)?;
                if num(&b) == Some(4294967295.0) {
                    st.push(Expr::Unary("~", Box::new(a)));
                } else {
                    st.push(Expr::Bin("^", Box::new(a), Box::new(b)));
                }
            }
            0x63 => bin("<<", st, self)?,
            0x64 => bin(">>", st, self)?,
            0x65 => bin(">>>", st, self)?,
            0x66 => bin("===", st, self)?,
            0x67 => bin(">", st, self)?,
            0x68 => bin("gt", st, self)?,
            0x69 => {
                let sup = self.pop_used(st, at)?;
                let sub = self.pop_used(st, at)?;
                out.push(Stmt::Extends(sub, sup));
            }
            0x9E => {
                let f = self.pop_used(st, at)?;
                out.push(Stmt::Expr(Expr::Fn("call", vec![f])));
            }
            c => return err(at, format!("action 0x{c:02x} isn't known")),
        }
        Ok(i + 1)
    }

    /// `a || b` / `a && b`: the left side is on the stack, the right side is
    /// `ins[from..idx(t)]`.
    #[allow(clippy::too_many_arguments)]
    fn logic(
        &mut self,
        ins: &[Insn],
        from: usize,
        t: usize,
        to: usize,
        ctl: &mut Vec<Ctl>,
        st: &mut Vec<Expr>,
        op: &'static str,
    ) -> Result<Option<usize>, Error> {
        let Some(ti) = index(ins, t).filter(|&ti| ti > from && ti <= to) else {
            return Ok(None);
        };
        let Some(rhs) = self.value(ins, from, ti, ctl) else {
            return Ok(None);
        };
        let lhs = self.pop_used(st, ins[from - 1].off)?;
        st.push(Expr::Bin(op, Box::new(lhs), Box::new(rhs)));
        Ok(Some(ti))
    }

    /// An `If` at `i` to `t`: `?:`, `if`, `if … else`.
    #[allow(clippy::too_many_arguments)]
    fn branch(
        &mut self,
        ins: &[Insn],
        i: usize,
        t: usize,
        to: usize,
        ctl: &mut Vec<Ctl>,
        st: &mut Vec<Expr>,
        out: &mut Vec<Stmt>,
    ) -> Result<usize, Error> {
        let at = ins[i].off;
        let c = self.pop_used(st, at)?;
        let ti = index(ins, t).filter(|&ti| ti > i && ti <= to);
        let Some(ti) = ti else {
            // To a loop's end or start: `if (c) break;`.
            return match self.goto(t, ctl) {
                Some(s) => {
                    out.push(Stmt::If(c, vec![s], None));
                    Ok(i + 1)
                }
                None => err(at, "a branch out of its block"),
            };
        };
        let end = end_off(ins, to);
        // `c ? a : b`: c; If T; b; Jump E; T: a; E:
        if ti > i + 1
            && let Op::Jump(e) = ins[ti - 1].op
            && e > t
            && let Some(ei) = index(ins, e).filter(|&ei| ei <= to)
            && let Some(b) = self.value(ins, i + 1, ti - 1, ctl)
            && let Some(a) = self.value(ins, ti, ei, ctl)
        {
            st.push(Expr::Cond(Box::new(c), Box::new(a), Box::new(b)));
            return Ok(ei);
        }
        // Not a value after all.
        if !st.is_empty() {
            return err(at, "an if with values on the stack");
        }
        let cond = not(c);
        // `if (c) break;` / `if (c) continue;`
        if ti == i + 2
            && let Op::Jump(e) = ins[i + 1].op
            && let Some(s) = self.goto(e, ctl)
        {
            out.push(Stmt::If(cond, vec![s], None));
            return Ok(ti);
        }
        // (An empty `else {}` jumps to where it would start.)
        if ti > i + 1
            && let Op::Jump(e) = ins[ti - 1].op
            && e >= t
            && e <= end
            && let Some(ei) = index(ins, e)
        {
            if e > t {
                let then = self.block(ins, i + 1, ti - 1, ctl, None)?;
                let els = self.block(ins, ti, ei, ctl, None)?;
                out.push(Stmt::If(cond, then, Some(els)));
                return Ok(ei);
            }
            // The jump may as well be the `break` of a `switch` that ends the `if`.
            let saved = (self.temps.clone(), self.stored.clone(), self.pool.clone());
            if let Ok(then) = self.block(ins, i + 1, ti - 1, ctl, None) {
                out.push(Stmt::If(cond, then, Some(Vec::new())));
                return Ok(ei);
            }
            (self.temps, self.stored, self.pool) = saved;
        }
        // A class block: `if (!_global.C) { …; ASSetPropFlags(…) }` with the call's value
        // popped after the if (an empty stack when it didn't run).
        if ti < to && matches!(ins[ti].op, Op::Code(0x17)) {
            let mut st2 = Vec::new();
            let mut then = Vec::new();
            self.run(ins, i + 1, ti, ctl, &mut st2, &mut then, None)?;
            // (Getters' and setters' `addProperty` calls are left on the stack too.)
            if !st2.is_empty() && st2.iter().all(|e| matches!(e, Expr::Call(..))) {
                then.extend(st2.into_iter().map(Stmt::Expr));
                out.push(Stmt::If(cond, then, None));
                return Ok(ti + 1);
            }
            if !st2.is_empty() {
                let p = Printer::default();
                let v: Vec<String> = st2
                    .iter()
                    .map(|e| p.expr(e, 0, 0).chars().take(40).collect())
                    .collect();
                return err(
                    at,
                    format!("an if that leaves values on the stack: {}", v.join(" | ")),
                );
            }
            out.push(Stmt::If(cond, then, None));
            return Ok(ti);
        }
        let then = self.block(ins, i + 1, ti, ctl, None)?;
        out.push(Stmt::If(cond, then, None));
        Ok(ti)
    }

    /// A loop from `i` to the backward jump at `k`; the index after it.
    fn looped(
        &mut self,
        ins: &[Insn],
        i: usize,
        k: usize,
        to: usize,
        ctl: &mut Vec<Ctl>,
        out: &mut Vec<Stmt>,
    ) -> Result<usize, Error> {
        let head = ins[i].off;
        let exit = ins[k].next;
        let _ = to;
        if let Op::If(_) = ins[k].op {
            // do … while (c): body; c; If head.
            ctl.push(Ctl {
                brk: exit,
                cont: None,
                drain: None,
            });
            let mut st = Vec::new();
            let mut body = Vec::new();
            let r = self.run(ins, i, k, ctl, &mut st, &mut body, None);
            ctl.pop();
            r?;
            let c = self.pop_used(&mut st, ins[k].off)?;
            if !st.is_empty() {
                return err(ins[k].off, "a do-while leaves values on the stack");
            }
            out.push(Stmt::DoWhile(body, c));
            return Ok(k + 1);
        }
        // while (c): head: c; If exit; body; Jump head.
        let j = (i..k).find(|&j| matches!(ins[j].op, Op::If(t) if t == exit));
        let cond = j.and_then(|j| self.value(ins, i, j, ctl).map(|c| (j, not(c))));
        let (body_from, cond) = match cond {
            Some((j, c)) => (j + 1, c),
            None => (i, Expr::Bool(true)),
        };
        // A `for` loop's step: where `continue` goes when it isn't the head.
        let step = (body_from..k)
            .filter_map(|m| match ins[m].op {
                Op::Jump(t)
                    if m > 0
                        && matches!(ins[m - 1].op, Op::If(u) if u == ins[m].next)
                        && t > ins[m].off
                        && t < ins[k].off =>
                {
                    Some(t)
                }
                _ => None,
            })
            .max()
            .and_then(|t| index(ins, t).map(|s| (t, s)));
        ctl.push(Ctl {
            brk: exit,
            cont: Some(step.map_or(head, |(t, _)| t)),
            drain: None,
        });
        let skip = None;
        let r = (|| {
            let body = self.block(ins, body_from, step.map_or(k, |(_, s)| s), ctl, skip)?;
            let steps = match step {
                Some((_, s)) => self.block(ins, s, k, ctl, None)?,
                None => Vec::new(),
            };
            Ok::<_, Error>((body, steps))
        })();
        ctl.pop();
        let (mut body, steps) = r?;
        if step.is_some() {
            if steps.len() != 1 {
                return err(head, "a for loop's step isn't one statement");
            }
            let init = for_init(out, &steps[0]);
            out.push(Stmt::For(
                init.map(Box::new),
                cond,
                steps.into_iter().next().map(Box::new),
                body,
                false,
            ));
        } else if let Some(last) = body.last().filter(|s| is_step(s)).cloned()
            && !matches!(cond, Expr::Bool(true))
            && let Some(init) = for_init(out, &last)
        {
            body.pop();
            out.push(Stmt::For(
                Some(Box::new(init)),
                cond,
                Some(Box::new(last)),
                body,
                true,
            ));
        } else {
            out.push(Stmt::While(cond, body));
        }
        Ok(k + 1)
    }

    /// `for (k in o)` at the Enumerate (`by_name`: Enumerate, of a variable named on the
    /// stack) at `e`; the index after it.
    #[allow(clippy::too_many_arguments)]
    fn for_in(
        &mut self,
        ins: &[Insn],
        e: usize,
        by_name: bool,
        to: usize,
        ctl: &mut Vec<Ctl>,
        st: &mut Vec<Expr>,
        out: &mut Vec<Stmt>,
    ) -> Result<usize, Error> {
        let at = ins[e].off;
        let obj = self.pop_used(st, at)?;
        let obj = if by_name { variable(obj) } else { obj };
        let h = e + 1;
        let shape = (
            ins.get(h).map(|x| &x.op),
            ins.get(h + 1).map(|x| &x.op),
            ins.get(h + 2).map(|x| &x.op),
            ins.get(h + 3).map(|x| &x.op),
        );
        let (
            Some(Op::StoreReg(r)),
            Some(Op::Push(n)),
            Some(Op::Code(0x49 | 0x66)),
            Some(Op::If(exit)),
        ) = shape
        else {
            return err(at, "an Enumerate that isn't a for-in loop");
        };
        if n.as_slice() != [PushValue::Null] {
            return err(at, "an Enumerate that isn't a for-in loop");
        }
        let (r, exit) = (*r, *exit);
        let head = ins[h].off;
        let Some(k) = (h + 4..to)
            .rev()
            .find(|&k| matches!(ins[k].op, Op::Jump(t) if t == head))
        else {
            return err(at, "a for-in loop without its end");
        };
        // A `break` empties the stack first: Push null; Equals2; Not; If (itself).
        let drain = match (
            ins.get(k + 1).map(|x| &x.op),
            ins.get(k + 2).map(|x| &x.op),
            ins.get(k + 3).map(|x| &x.op),
            ins.get(k + 4).map(|x| &x.op),
        ) {
            (
                Some(Op::Push(n)),
                Some(Op::Code(0x49 | 0x66)),
                Some(Op::Code(0x12)),
                Some(Op::If(t)),
            ) if n.as_slice() == [PushValue::Null] && *t == ins[k + 1].off => Some(ins[k + 1].off),
            _ => None,
        };
        let after = if drain.is_some() { k + 5 } else { k + 1 };
        if end_off(ins, after) != exit {
            return err(at, "a for-in loop that ends elsewhere");
        }
        ctl.push(Ctl {
            brk: exit,
            cont: Some(head),
            drain,
        });
        // Declared before the loop: `for (x in o)`.
        let before: HashSet<u8> = self.stored.union(&self.undeclared).copied().collect();
        let saved = self.overrides.insert(r, Expr::ForInKey);
        let body = self.block(ins, h + 4, k, ctl, None);
        match saved {
            Some(s) => self.overrides.insert(r, s),
            None => self.overrides.remove(&r),
        };
        ctl.pop();
        let mut body = body?;
        if body.is_empty() {
            return err(at, "a for-in loop without its variable");
        }
        let known = |n: &str| {
            self.regs
                .iter()
                .any(|(r, k)| matches!(k, RegKind::Local(m) if m == n) && before.contains(r))
        };
        let (decl, var) = match body.remove(0) {
            Stmt::Var(n, Some(Expr::ForInKey)) => (!known(&n), Expr::Name(n)),
            Stmt::Expr(Expr::Assign(t, v)) if *v == Expr::ForInKey => {
                // A register local's first value is its `var`.
                let decl = matches!(&*t, Expr::Name(n) if n.starts_with("local") && !known(n));
                (decl, *t)
            }
            _ => return err(at, "a for-in loop's variable isn't set first"),
        };
        out.push(Stmt::ForIn(decl, var, obj, body));
        Ok(after)
    }

    /// A `switch` whose value is stored in register `r` at `s`, if that is one.
    #[allow(clippy::too_many_arguments)]
    fn switch(
        &mut self,
        ins: &[Insn],
        s: usize,
        r: u8,
        to: usize,
        ctl: &mut Vec<Ctl>,
        st: &mut Vec<Expr>,
        out: &mut Vec<Stmt>,
    ) -> Result<Option<usize>, Error> {
        // The first test: StoreRegister r; <case value>; StrictEquals; If.
        let first_test = (s + 1..to).find(|&q| {
            matches!(ins[q].op, Op::Code(0x66))
                && matches!(ins.get(q + 1).map(|x| &x.op), Some(Op::If(_)))
        });
        let Some(q0) = first_test else {
            return Ok(None);
        };
        if !(s + 1..q0).all(|m| matches!(ins[m].op, Op::Push(_) | Op::Code(0x1C | 0x4E))) {
            return Ok(None);
        }
        let at = ins[s].off;
        let value = self.pop_used(st, at)?;
        let saved = self.overrides.insert(r, Expr::SwitchVal);
        let mut cases: Vec<(Expr, usize)> = Vec::new();
        let mut m = s + 1;
        let mut first = true;
        let default = loop {
            if let Some(Op::Jump(d)) = ins.get(m).map(|x| &x.op) {
                break Some(*d);
            }
            let Some(q) = (m..to).find(|&q| {
                matches!(ins[q].op, Op::Code(0x66))
                    && matches!(ins.get(q + 1).map(|x| &x.op), Some(Op::If(_)))
            }) else {
                break None;
            };
            let mut tst = if first {
                vec![Expr::SwitchVal]
            } else {
                Vec::new()
            };
            let mut o = Vec::new();
            let ok = self.run(ins, m, q + 1, ctl, &mut tst, &mut o, None).is_ok();
            let Op::If(t) = ins[q + 1].op else { break None };
            match (ok, o.is_empty(), tst.as_slice()) {
                (true, true, [Expr::Bin("===", a, v)]) if **a == Expr::SwitchVal => {
                    cases.push(((**v).clone(), t));
                }
                _ => break None,
            }
            m = q + 2;
            first = false;
        };
        match saved {
            Some(x) => self.overrides.insert(r, x),
            None => self.overrides.remove(&r),
        };
        let Some(d) = default else {
            return err(at, "a switch without its jump to the default");
        };
        let body_start = m + 1;
        let mut labels: Vec<usize> = cases.iter().map(|c| c.1).collect();
        let max_case = labels.iter().copied().max().unwrap_or(d);
        // Where it ends: the breaks at the ends of cases, else the jump past them.
        let breaks = labels
            .iter()
            .chain([&d])
            .filter_map(|&l| index(ins, l))
            .filter(|&li| li > body_start)
            .filter_map(|li| match ins[li - 1].op {
                Op::Jump(t) if t >= max_case.max(d) => Some(t),
                _ => None,
            })
            .max();
        let end = match breaks {
            Some(b) => b,
            None if d > max_case => d,
            None => end_off(ins, to),
        };
        if d < end {
            labels.push(d);
        }
        labels.sort_unstable();
        labels.dedup();
        if labels.first().copied() != Some(end_off(ins, body_start)) {
            return err(at, "a switch whose cases don't follow its tests");
        }
        let Some(ei) = index(ins, end).filter(|&e| e <= to) else {
            return err(at, "a switch that ends outside its block");
        };
        ctl.push(Ctl {
            brk: end,
            cont: None,
            drain: None,
        });
        let mut groups = Vec::new();
        let mut result = Ok(());
        for (n, &l) in labels.iter().enumerate() {
            let from = index(ins, l).unwrap_or(ei);
            let upto = labels.get(n + 1).and_then(|&x| index(ins, x)).unwrap_or(ei);
            let mut names: Vec<Option<Expr>> = cases
                .iter()
                .filter(|c| c.1 == l)
                .map(|c| Some(c.0.clone()))
                .collect();
            if d == l && d < end {
                names.push(None);
            }
            match self.block(ins, from, upto, ctl, None) {
                Ok(b) => groups.push((names, b)),
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        ctl.pop();
        result?;
        out.push(Stmt::Switch(value, groups));
        Ok(Some(ei))
    }

    /// `tellTarget (t) { … }` from the SetTarget at `i` to the one that resets it.
    fn tell_target(
        &mut self,
        ins: &[Insn],
        i: usize,
        to: usize,
        target: Expr,
        ctl: &mut Vec<Ctl>,
        out: &mut Vec<Stmt>,
    ) -> Result<usize, Error> {
        let Some(j) = (i + 1..to).find(|&j| matches!(&ins[j].op, Op::SetTarget(n) if n.is_empty()))
        else {
            return err(ins[i].off, "a tellTarget without its end");
        };
        let body = self.block(ins, i + 1, j, ctl, None)?;
        out.push(Stmt::TellTarget(target, body));
        Ok(j + 1)
    }

    fn try_block(&mut self, t: &TryBlock, ctl: &mut Vec<Ctl>) -> Result<Stmt, Error> {
        // The try block ends with a jump past the catch block.
        let mut n = t.body.len();
        if t.catch.is_some()
            && let Some(Insn {
                op: Op::Jump(_), ..
            }) = t.body.last()
        {
            n -= 1;
        }
        let body = self.block(&t.body, 0, n, ctl, None)?;
        let catch = match &t.catch {
            Some(c) => {
                let name = match &t.var {
                    Ok(n) => String::from_utf8_lossy(n).into_owned(),
                    Err(r) => match self.regs.get(r) {
                        Some(RegKind::Named(n) | RegKind::Local(n)) => n.clone(),
                        _ => {
                            self.stored.insert(*r);
                            local_name(*r)
                        }
                    },
                };
                match self.typed_catches(c, ctl)? {
                    Some(v) => v,
                    None => vec![(name, None, self.block(c, 0, c.len(), ctl, None)?)],
                }
            }
            None => Vec::new(),
        };
        let finally = match &t.finally {
            Some(f) => Some(self.block(f, 0, f.len(), ctl, None)?),
            None => None,
        };
        Ok(Stmt::Try(body, catch, finally))
    }

    /// ActionScript 2.0's typed `catch (e:T)` clauses, if the catch block `c` is them: the
    /// error in register 0, each clause `T, r0, CastOp, PushDuplicate, null, Equals2, If
    /// next`, its name bound (`DefineLocal`, or a register), its body, `Jump end`; at `next`
    /// a `Pop`; after the last, `Push r0; Throw`.
    fn typed_catches(
        &mut self,
        c: &[Insn],
        ctl: &mut Vec<Ctl>,
    ) -> Result<Option<Vec<Catch>>, Error> {
        let is_r0 = |x: &Insn| matches!(&x.op, Op::Push(v) if v.as_slice() == [PushValue::Reg(0)]);
        let mut out = Vec::new();
        let mut i = 0;
        loop {
            // The rethrow ends them.
            if i + 2 == c.len() && is_r0(&c[i]) && matches!(c[i + 1].op, Op::Code(0x2A)) {
                return Ok((!out.is_empty()).then_some(out));
            }
            let Some(k) = (i..c.len()).find(|&k| matches!(c[k].op, Op::Code(0x2B))) else {
                return Ok(None);
            };
            let shape = k + 4 < c.len()
                && k > i
                && is_r0(&c[k - 1])
                && matches!(c[k + 1].op, Op::Code(0x4C))
                && matches!(&c[k + 2].op, Op::Push(v) if v.as_slice() == [PushValue::Null])
                && matches!(c[k + 3].op, Op::Code(0x49));
            let (true, Op::If(next)) = (shape, &c[k + 4].op) else {
                return Ok(None);
            };
            let Some(ty) = self.value(c, i, k - 1, ctl) else {
                return Ok(None);
            };
            let Some(ni) = index(c, *next).filter(|&n| n > k + 4 && n < c.len()) else {
                return Ok(None);
            };
            // The name: `Push "e"; StackSwap; DefineLocal`, or `StoreRegister n; Pop`.
            let b = k + 5;
            let (name, from) = match (
                c.get(b).map(|x| &x.op),
                c.get(b + 1).map(|x| &x.op),
                c.get(b + 2).map(|x| &x.op),
            ) {
                (Some(Op::Push(v)), Some(Op::Code(0x4D)), Some(Op::Code(0x3C))) => {
                    match v.as_slice() {
                        [PushValue::Str(n)] => (String::from_utf8_lossy(n).into_owned(), b + 3),
                        [PushValue::Const(n)] => match self.pool.get(*n as usize) {
                            Some(n) => (String::from_utf8_lossy(n).into_owned(), b + 3),
                            None => return Ok(None),
                        },
                        _ => return Ok(None),
                    }
                }
                (Some(Op::StoreReg(r)), Some(Op::Code(0x17)), _) => {
                    let n = match self.regs.get(r) {
                        Some(RegKind::Named(n) | RegKind::Local(n)) => n.clone(),
                        _ => local_name(*r),
                    };
                    self.stored.insert(*r);
                    (n, b + 2)
                }
                _ => return Ok(None),
            };
            // The body, then `Jump end` (just before `next`).
            if !matches!(c[ni - 1].op, Op::Jump(_)) || !matches!(c[ni].op, Op::Code(0x17)) {
                return Ok(None);
            }
            let body = self.block(c, from, ni - 1, ctl, None)?;
            out.push((name, Some(ty), body));
            i = ni + 1;
        }
    }

    fn function(&mut self, f: &Func) -> Result<FuncDef, Error> {
        let saved = (
            std::mem::take(&mut self.regs),
            std::mem::take(&mut self.temps),
            std::mem::take(&mut self.overrides),
            std::mem::take(&mut self.stored),
            std::mem::take(&mut self.undeclared),
        );
        if f.v2 {
            let mut r = 1u8;
            for (bit, name) in [
                (0x01, "this"),
                (0x04, "arguments"),
                (0x10, "super"),
                (0x40, "_root"),
                (0x80, "_parent"),
                (0x100, "_global"),
            ] {
                if f.flags & bit != 0 {
                    self.regs.insert(r, RegKind::Named(name.into()));
                    r += 1;
                }
            }
            for (reg, name) in &f.params {
                if *reg != 0 {
                    self.regs.insert(
                        *reg,
                        RegKind::Named(String::from_utf8_lossy(name).into_owned()),
                    );
                }
            }
            // Registers set and dropped (`StoreRegister; Pop`) or read before set are
            // locals; the others the compiler's temporaries.
            let mut locals = HashSet::new();
            find_locals(&f.body, &mut locals);
            let mut holders: Vec<(u8, Option<&str>)> = f
                .params
                .iter()
                .filter(|p| p.0 != 0)
                .map(|p| (p.0, std::str::from_utf8(&p.1).ok()))
                .collect();
            holders.extend(
                locals
                    .iter()
                    .filter(|r| !self.regs.contains_key(r))
                    .map(|&r| (r, None)),
            );
            holders.sort_by_key(|h| h.0);
            let names = local_names(&holders);
            for r in locals {
                if let Some(n) = names.get(&r) {
                    self.regs.entry(r).or_insert(RegKind::Local(n.clone()));
                }
            }
        }
        let r = self.block(&f.body, 0, f.body.len(), &mut Vec::new(), None);
        let undeclared = std::mem::take(&mut self.undeclared);
        let regs = std::mem::take(&mut self.regs);
        (
            self.regs,
            self.temps,
            self.overrides,
            self.stored,
            self.undeclared,
        ) = saved;
        let name_of = |r: u8| match regs.get(&r) {
            Some(RegKind::Local(n) | RegKind::Named(n)) => n.clone(),
            None => local_name(r),
        };
        let mut body = r?;
        // A body ending in `return;` (the compiler's own) needs none.
        let mut un: Vec<u8> = undeclared.into_iter().collect();
        un.sort_unstable();
        for (k, r) in un.into_iter().enumerate() {
            body.insert(k, Stmt::Var(name_of(r), None));
        }
        let mut def = FuncDef {
            name: String::from_utf8_lossy(&f.name).into_owned(),
            params: f
                .params
                .iter()
                .map(|(_, n)| String::from_utf8_lossy(n).into_owned())
                .collect(),
            body,
        };
        if f.v2 {
            let locals: HashMap<u8, String> = regs
                .iter()
                .filter_map(|(r, k)| match k {
                    RegKind::Local(n) => Some((*r, n.clone())),
                    _ => None,
                })
                .collect();
            self.loop_forms(f, &mut def, &locals);
        }
        Ok(def)
    }

    /// Loops that can be `for` or `while` as the function's registers say: the first forms
    /// whose compiled registers are the function's.
    ///
    /// A register local that is an object field's value (`{name: local}`) is tried with the field's
    /// name too: legacy 5.5's code often reads `{name: name}`, and a field with the name of no
    /// variable takes a register of its own.
    ///
    /// Then, if the registers still differ, the locals are named again so that within each
    /// group of variables with the same use count (as the compiler counts them in this
    /// source) their buckets give their registers.
    fn loop_forms(&self, f: &Func, def: &mut FuncDef, locals: &HashMap<u8, String>) {
        let names: HashSet<String> = locals.values().cloned().collect();
        let mut n = 0;
        count_loose(&def.body, &mut n);
        let renames = field_names(&def.body, &names, &def.params);
        if n > 6 {
            return;
        }
        let plain_body = def.body.clone();
        let mut candidates = Vec::new();
        if !renames.is_empty() {
            let mut b = def.body.clone();
            rename(&mut b, &renames);
            candidates.push(b);
        }
        candidates.push(def.body.clone());
        // Unless the registers say otherwise, the fields' names.
        let first = candidates[0].clone();
        // Each also with `var` again in each block that sets a local declared in another.
        let again: Vec<Vec<Stmt>> = candidates.iter().filter_map(|c| redeclared(c)).collect();
        candidates.extend(again);
        let want = reg_trace(f);
        let p = Printer {
            utf8: self.version >= 6,
        };
        for cand in candidates {
            for mask in 0..(1u32 << n) {
                let mut k = 0;
                let body = as_while(cand.clone(), mask, &mut k);
                let mut text = String::new();
                let v = FuncDef {
                    name: "f".into(),
                    params: def.params.clone(),
                    body,
                };
                p.stmt(&mut text, &Stmt::Function(v.clone()), 0);
                if compiled_trace(&text, self.version).as_ref() == Some(&want) {
                    def.body = v.body;
                    return;
                }
            }
        }
        def.body = first.clone();
        // Names for the ties: with the fields' names, then without them.
        let plain = plain_body;
        let mut variants = vec![(first, renames.clone())];
        // All the fields' names but one, then none.
        if renames.len() > 1 && renames.len() <= 8 {
            let mut keys: Vec<&String> = renames.keys().collect();
            keys.sort();
            for k in keys {
                let mut some = renames.clone();
                some.remove(k);
                let mut b = plain.clone();
                rename(&mut b, &some);
                variants.push((b, some));
            }
        }
        if !renames.is_empty() {
            variants.push((plain, HashMap::new()));
        }
        let again: Vec<_> = variants
            .iter()
            .filter_map(|(b, r)| redeclared(b).map(|b| (b, r.clone())))
            .collect();
        variants.extend(again);
        for (body, renames) in variants {
            if let Some(b) = self.tie_names(f, def, body, locals, &renames, &want) {
                def.body = b;
                return;
            }
        }
        // A variable declared again in its own block (`var x` restarts its count): one
        // assignment at a time.
        let mut names = HashSet::new();
        declared_locals(&def.body, &mut names);
        let bases: Vec<Vec<Stmt>> = redeclared(&def.body)
            .into_iter()
            .chain([def.body.clone()])
            .collect();
        for base in bases {
            // How many assignments could be declarations.
            let mut m = 0;
            while declare_nth(&mut base.clone(), &names, &mut { m }) && m < 64 {
                m += 1;
            }
            // One, then (with few) two of them; the later index counts the ones left.
            let mut picks: Vec<Vec<usize>> = (0..m.min(32)).map(|a| vec![a]).collect();
            if m <= 12 {
                for a in 0..m {
                    for b in a..m.saturating_sub(1) {
                        picks.push(vec![a, b]);
                    }
                }
            }
            for pick in picks {
                let mut b = base.clone();
                for &k in &pick {
                    declare_nth(&mut b, &names, &mut { k });
                }
                let v = FuncDef {
                    name: "f".into(),
                    params: def.params.clone(),
                    body: b,
                };
                let mut text = String::new();
                p.stmt(&mut text, &Stmt::Function(v.clone()), 0);
                if compiled_trace(&text, self.version).as_ref() == Some(&want) {
                    def.body = v.body;
                    return;
                }
                // The counts changed: names for the new ties.
                if let Some(b) = self.tie_names(f, def, v.body, locals, &renames, &want) {
                    def.body = b;
                    return;
                }
            }
        }
    }

    /// `body` with its locals named so that within each group of variables with the same
    /// use count their buckets give their registers, if the registers then match `want`.
    fn tie_names(
        &self,
        f: &Func,
        def: &FuncDef,
        body: Vec<Stmt>,
        locals: &HashMap<u8, String>,
        renames: &HashMap<String, String>,
        want: &[u8],
    ) -> Option<Vec<Stmt>> {
        let p = Printer {
            utf8: self.version >= 6,
        };
        let mut v = FuncDef {
            name: "f".into(),
            params: def.params.clone(),
            body,
        };
        let mut text = String::new();
        p.stmt(&mut text, &Stmt::Function(v.clone()), 0);
        let counts = use_counts(&text, self.version)?;
        let renamed: HashMap<u8, String> = locals
            .iter()
            .map(|(r, n)| (*r, renames.get(n).cloned().unwrap_or_else(|| n.clone())))
            .collect();
        let mut groups: HashMap<i64, Vec<(u8, Option<String>)>> = HashMap::new();
        for (r, name) in &f.params {
            let name = String::from_utf8_lossy(name).into_owned();
            if *r != 0
                && let Some(c) = counts.get(&name)
            {
                groups.entry(*c).or_default().push((*r, Some(name)));
            }
        }
        for (r, name) in &renamed {
            // A field's name stays.
            if renames.values().any(|x| x == name) {
                if let Some(c) = counts.get(name) {
                    groups.entry(*c).or_default().push((*r, Some(name.clone())));
                }
                continue;
            }
            if let Some(c) = counts.get(name) {
                groups.entry(*c).or_default().push((*r, None));
            }
        }
        let mut map = HashMap::new();
        for (_, mut g) in groups {
            if g.len() < 2 {
                continue;
            }
            g.sort_by_key(|h| h.0);
            let holders: Vec<(u8, Option<&str>)> =
                g.iter().map(|(r, n)| (*r, n.as_deref())).collect();
            for (r, new) in local_names(&holders) {
                if let Some(old) = renamed.get(&r) {
                    map.insert(old.clone(), new);
                }
            }
        }
        rename(&mut v.body, &map);
        let mut text = String::new();
        p.stmt(&mut text, &Stmt::Function(v.clone()), 0);
        (compiled_trace(&text, self.version).as_deref() == Some(want)).then_some(v.body)
    }
}

/// The registers of `text` (`function f(…) {…}`) compiled as a method of a class, or as its
/// constructor (`ctor`), where `super` means what it does in the class it came from.
fn class_trace(text: &str, version: u8, ctor: bool) -> Option<Vec<u8>> {
    const NAME: &str = "DecompiledTrial";
    let body = if ctor {
        text.replacen("function f(", &format!("function {NAME}("), 1)
    } else {
        format!("function {NAME}() {{\n}}\n{text}")
    };
    let src = format!("dynamic class {NAME} {{\n{body}}}\n");
    let mut fs = crate::MemoryFs::new();
    fs.insert(format!("/decompiled/{NAME}.as"), src.as_bytes());
    let opts = crate::Options {
        version: Some(version),
        class_paths: vec!["/decompiled/".into()],
        files: vec![format!("{NAME}.as")],
        ..Default::default()
    };
    let c = crate::compile(&opts, std::sync::Arc::new(fs), crate::Emit::Classes, None);
    if c.diagnostics
        .iter()
        .any(|d| d.severity == crate::Severity::Error)
    {
        return None;
    }
    let want = format!("__Packages.{NAME}");
    let actions = c.blocks.into_iter().find(|b| b.name == want)?.actions;
    let ins = decode(&actions, 0, actions.len()).ok()?;
    // The constructor first, then the method.
    let funcs: Vec<&Func> = ins
        .iter()
        .filter_map(|x| match &x.op {
            Op::Func(g) => Some(&**g),
            _ => None,
        })
        .collect();
    funcs.get(if ctor { 0 } else { 1 }).map(|g| reg_trace(g))
}

/// The use count the compiler gives each variable of the function `text` declares.
fn use_counts(text: &str, version: u8) -> Option<HashMap<String, i64>> {
    let ast = crate::parser::parse(text, 0, crate::parser::Mode::Script, true, true, None).ok()?;
    let func = ast.iter().find_map(|s| match &s.kind {
        crate::ast::StmtKind::Function(f) => Some(&**f),
        _ => None,
    })?;
    let infos = crate::scope::Analysis::layout(func, version, None, None, Default::default());
    let info = infos.get(&(func as *const crate::ast::Function as usize))?;
    let mut out = HashMap::new();
    for (name, count, _, _) in &info.debug {
        if !name.ends_with('*') {
            out.entry(name.clone()).or_insert(*count);
        }
    }
    Some(out)
}

/// Register locals (of `locals`) that are an object field's value, and the field's name,
/// when that name is no other variable's of the function.
fn field_names(
    body: &[Stmt],
    locals: &HashSet<String>,
    params: &[String],
) -> HashMap<String, String> {
    let mut used: HashSet<String> = params.iter().cloned().collect();
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut b = body.to_vec();
    each_expr(&mut b, &mut |e| match e {
        Expr::Name(n) => {
            used.insert(n.clone());
        }
        Expr::Object(v) => {
            for (k, x) in v.iter() {
                if let (Expr::Str(k), Expr::Name(n)) = (k, x)
                    && locals.contains(n)
                    && is_ident(k)
                {
                    pairs.push((n.clone(), String::from_utf8_lossy(k).into_owned()));
                }
            }
        }
        _ => {}
    });
    let mut out: HashMap<String, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    for (n, k) in pairs {
        if out.contains_key(&n)
            || used.contains(&k)
            || taken.contains(&k)
            || PROPS.contains(&k.as_str())
        {
            continue;
        }
        taken.insert(k.clone());
        out.insert(n, k);
    }
    out
}

/// `v` with variables renamed (`map`: old name, new name).
fn rename(v: &mut [Stmt], map: &HashMap<String, String>) {
    each_expr(v, &mut |e| {
        if let Expr::Name(n) = e
            && let Some(m) = map.get(n)
        {
            *n = m.clone();
        }
    });
    fn decls(v: &mut [Stmt], map: &HashMap<String, String>) {
        for s in v {
            match s {
                Stmt::Var(n, _) => {
                    if let Some(m) = map.get(n) {
                        *n = m.clone();
                    }
                }
                Stmt::For(i, _, st, _, _) => {
                    if let Some(i) = i {
                        decls(std::slice::from_mut(&mut **i), map);
                    }
                    if let Some(st) = st {
                        decls(std::slice::from_mut(&mut **st), map);
                    }
                }
                Stmt::Try(_, catches, _) => {
                    for (n, _, _) in catches {
                        if let Some(m) = map.get(n) {
                            *n = m.clone();
                        }
                    }
                }
                _ => {}
            }
            for l in inner_lists(s) {
                decls(l, map);
            }
        }
    }
    decls(v, map);
}

/// The statement lists inside `s` (not those of functions in its expressions).
fn inner_lists(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match s {
        Stmt::If(_, a, b) => {
            let mut v = vec![a];
            v.extend(b.as_mut());
            v
        }
        Stmt::While(_, b)
        | Stmt::DoWhile(b, _)
        | Stmt::For(_, _, _, b, _)
        | Stmt::ForIn(_, _, _, b)
        | Stmt::With(_, b)
        | Stmt::TellTarget(_, b)
        | Stmt::IfFrameLoaded(_, b) => vec![b],
        Stmt::Switch(_, groups) => groups.iter_mut().map(|(_, b)| b).collect(),
        Stmt::Try(b, c, f) => {
            let mut v = vec![b];
            v.extend(c.iter_mut().map(|(_, _, c)| c));
            v.extend(f.as_mut());
            v
        }
        _ => Vec::new(),
    }
}

/// `v` with a `var` on each assignment to a local outside every block that declares it (a
/// `for` loop's own variable counts as its block's), as code written block by block declares
/// its variables again: the compiler counts such uses otherwise. `None`: nothing to change.
fn redeclared(v: &[Stmt]) -> Option<Vec<Stmt>> {
    fn declared(scopes: &[HashSet<String>], n: &str) -> bool {
        scopes.iter().any(|s| s.contains(n))
    }
    /// `s` as a declaration, if it assigns a local not declared in `scopes`.
    fn declare(s: &mut Stmt, scopes: &mut [HashSet<String>], names: &HashSet<String>) -> bool {
        if let Stmt::Expr(Expr::Assign(t, val)) = s
            && let Expr::Name(n) = &**t
            && names.contains(n)
            && !declared(scopes, n)
        {
            let n = n.clone();
            scopes.last_mut().unwrap().insert(n.clone());
            *s = Stmt::Var(n, Some((**val).clone()));
            return true;
        }
        false
    }
    fn walk(
        v: &mut [Stmt],
        scopes: &mut Vec<HashSet<String>>,
        names: &HashSet<String>,
        changed: &mut bool,
    ) {
        scopes.push(HashSet::new());
        for s in v.iter_mut() {
            match s {
                Stmt::Var(n, _) => {
                    scopes.last_mut().unwrap().insert(n.clone());
                }
                Stmt::Function(_) => {}
                Stmt::For(init, _, _, body, _) => {
                    scopes.push(HashSet::new());
                    if let Some(i) = init {
                        match &mut **i {
                            Stmt::Var(n, _) => {
                                scopes.last_mut().unwrap().insert(n.clone());
                            }
                            i => *changed |= declare(i, scopes, names),
                        }
                    }
                    walk(body, scopes, names, changed);
                    scopes.pop();
                }
                Stmt::ForIn(decl, Expr::Name(n), _, body) => {
                    scopes.push(HashSet::new());
                    if !*decl && names.contains(n.as_str()) && !declared(scopes, n) {
                        *decl = true;
                        *changed = true;
                    }
                    scopes.last_mut().unwrap().insert(n.clone());
                    walk(body, scopes, names, changed);
                    scopes.pop();
                }
                _ => {
                    if declare(s, scopes, names) {
                        *changed = true;
                        continue;
                    }
                    for l in inner_lists(s) {
                        walk(l, scopes, names, changed);
                    }
                }
            }
        }
        scopes.pop();
    }
    let mut names = HashSet::new();
    declared_locals(v, &mut names);
    let mut out = v.to_vec();
    let mut changed = false;
    walk(&mut out, &mut Vec::new(), &names, &mut changed);
    changed.then_some(out)
}

/// The locals `v` declares (not in the functions it defines).
fn declared_locals(v: &[Stmt], out: &mut HashSet<String>) {
    for s in v {
        match s {
            Stmt::Var(n, _) => {
                out.insert(n.clone());
            }
            Stmt::For(Some(init), ..) => {
                if let Stmt::Var(n, _) = &**init {
                    out.insert(n.clone());
                }
            }
            Stmt::ForIn(true, Expr::Name(n), ..) => {
                out.insert(n.clone());
            }
            _ => {}
        }
        if !matches!(s, Stmt::Function(_)) {
            let mut c = s.clone();
            for l in inner_lists(&mut c) {
                declared_locals(l, out);
            }
        }
    }
}

/// `v` with its `k`-th assignment statement to a local of `names` (in source order, not in
/// the functions it defines) made a declaration, `var x = …`; false if it has no such one.
fn declare_nth(v: &mut [Stmt], names: &HashSet<String>, k: &mut usize) -> bool {
    for s in v.iter_mut() {
        if let Stmt::Expr(Expr::Assign(t, val)) = s
            && let Expr::Name(n) = &**t
            && names.contains(n)
        {
            if *k == 0 {
                *s = Stmt::Var(n.clone(), Some((**val).clone()));
                return true;
            }
            *k -= 1;
            continue;
        }
        if matches!(s, Stmt::Function(_)) {
            continue;
        }
        for l in inner_lists(s) {
            if declare_nth(l, names, k) {
                return true;
            }
        }
    }
    false
}

/// How many `for` loops of `v` could be `while` loops.
fn count_loose(v: &[Stmt], n: &mut usize) {
    for s in v {
        if matches!(s, Stmt::For(.., true)) {
            *n += 1;
        }
        let mut s = s.clone();
        for l in inner_lists(&mut s) {
            count_loose(l, n);
        }
    }
}

/// `v` with the loose `for` loops whose bit is set in `mask` as `while` loops (numbered as
/// [`count_loose`] counts them).
fn as_while(v: Vec<Stmt>, mask: u32, n: &mut usize) -> Vec<Stmt> {
    let mut out = Vec::with_capacity(v.len());
    for mut s in v {
        let k = matches!(s, Stmt::For(.., true)).then(|| {
            *n += 1;
            *n - 1
        });
        for l in inner_lists(&mut s) {
            *l = as_while(std::mem::take(l), mask, n);
        }
        match s {
            Stmt::For(Some(init), c, Some(step), mut b, true)
                if k.is_some_and(|k| mask & (1 << k) != 0) =>
            {
                out.push(*init);
                b.push(*step);
                out.push(Stmt::While(c, b));
            }
            s => out.push(s),
        }
    }
    out
}

/// The registers a function uses, in order: its parameters', then each one its code (and
/// its nested functions') stores or reads.
fn reg_trace(f: &Func) -> Vec<u8> {
    fn walk(ins: &[Insn], out: &mut Vec<u8>) {
        for x in ins {
            match &x.op {
                Op::StoreReg(r) => out.push(*r),
                Op::Push(v) => out.extend(v.iter().filter_map(|p| match p {
                    PushValue::Reg(r) => Some(*r),
                    _ => None,
                })),
                Op::Func(g) => {
                    out.push(g.nregs);
                    out.extend(g.params.iter().map(|p| p.0));
                    walk(&g.body, out);
                }
                Op::With(b) => walk(b, out),
                Op::Try(t) => {
                    walk(&t.body, out);
                    if let Some(c) = &t.catch {
                        walk(c, out);
                    }
                    if let Some(f) = &t.finally {
                        walk(f, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = vec![f.nregs];
    out.extend(f.params.iter().map(|p| p.0));
    walk(&f.body, &mut out);
    out
}

/// [`reg_trace`] of the function `text` declares, compiled.
fn compiled_trace(text: &str, version: u8) -> Option<Vec<u8>> {
    // `super` is a class method's own: elsewhere it compiles otherwise.
    if text.contains("super") {
        return class_trace(text, version, false).or_else(|| class_trace(text, version, true));
    }
    let opts = crate::Options {
        version: Some(version),
        as1: true,
        units: vec![crate::Unit {
            id: "f".into(),
            kind: crate::UnitKind::Frame,
            file: "decompiled".into(),
            source: text.as_bytes().to_vec(),
            include_dir: String::new(),
        }],
        ..Default::default()
    };
    let c = crate::compile(
        &opts,
        std::sync::Arc::new(crate::MemoryFs::default()),
        crate::Emit::Classes,
        None,
    );
    if c.diagnostics
        .iter()
        .any(|d| d.severity == crate::Severity::Error)
    {
        return None;
    }
    let actions = c.units.into_iter().next()?.actions;
    let ins = decode(&actions, 0, actions.len()).ok()?;
    ins.iter().find_map(|x| match &x.op {
        Op::Func(g) => Some(reg_trace(g)),
        _ => None,
    })
}

/// Registers a function body sets and drops, or reads with no store before (not in nested
/// functions).
fn find_locals(ins: &[Insn], out: &mut HashSet<u8>) {
    for (k, x) in ins.iter().enumerate() {
        match &x.op {
            Op::StoreReg(r) if matches!(ins.get(k + 1).map(|y| &y.op), Some(Op::Code(0x17))) => {
                out.insert(*r);
            }
            Op::With(b) => find_locals(b, out),
            Op::Try(t) => {
                find_locals(&t.body, out);
                if let Some(c) = &t.catch {
                    find_locals(c, out);
                }
                if let Some(f) = &t.finally {
                    find_locals(f, out);
                }
                if let Err(r) = t.var {
                    out.insert(r);
                }
            }
            _ => {}
        }
    }
}

/// Whether `s` is what a `for` loop's step usually is: `i++`, `i += n`, `i = …`.
fn is_step(s: &Stmt) -> bool {
    matches!(s, Stmt::Expr(Expr::Assign(..)))
}

/// The statement before a loop that sets what its step changes: taken out of `out` to be
/// the `for`'s first part.
fn for_init(out: &mut Vec<Stmt>, step: &Stmt) -> Option<Stmt> {
    let Stmt::Expr(Expr::Assign(t, _)) = step else {
        return None;
    };
    let same = match out.last()? {
        Stmt::Expr(Expr::Assign(t2, _)) => t2 == t,
        Stmt::Var(n, Some(_)) => matches!(&**t, Expr::Name(m) if m == n),
        _ => false,
    };
    if same { out.pop() } else { None }
}

/// The name of a property number (`_x` for 0).
fn prop_name(p: &Expr) -> Option<String> {
    let n = num(p)?;
    (n.fract() == 0.0 && n >= 0.0)
        .then(|| PROPS.get(n as usize).map(|s| s.to_string()))
        .flatten()
}

/// What a GetURL with literal strings was written as.
fn get_url(u: &[u8], t: &[u8]) -> Expr {
    let s = |b: &[u8]| Expr::Str(b.to_vec());
    if let Some(cmd) = u.strip_prefix(b"FSCommand:") {
        return Expr::Fn("fscommand", vec![s(cmd), s(t)]);
    }
    if let Some(n) = level(t) {
        if u.is_empty() {
            return Expr::Fn("unloadMovieNum", vec![Expr::Num(n)]);
        }
        return Expr::Fn("loadMovieNum", vec![s(u), Expr::Num(n)]);
    }
    Expr::Fn("getURL", vec![s(u), s(t)])
}

/// `_level3`: 3.
fn level(t: &[u8]) -> Option<f64> {
    let n = std::str::from_utf8(t.strip_prefix(b"_level")?).ok()?;
    n.parse::<u32>().ok().map(f64::from)
}

/// What a GetURL2 was written as.
fn get_url2(flags: u8, url: Expr, target: Expr) -> Expr {
    let method = match flags & 3 {
        1 => Some(Expr::Str(b"GET".to_vec())),
        2 => Some(Expr::Str(b"POST".to_vec())),
        _ => None,
    };
    let with_method = |mut v: Vec<Expr>| {
        v.extend(method.clone());
        v
    };
    let vars = flags & 0x80 != 0;
    if flags & 0x40 != 0 {
        if !vars && url == Expr::Str(Vec::new()) {
            return Expr::Fn("unloadMovie", vec![target]);
        }
        let name = if vars { "loadVariables" } else { "loadMovie" };
        return Expr::Fn(name, with_method(vec![url, target]));
    }
    if let Expr::Str(t) = &target
        && let Some(n) = level(t)
    {
        let name = if vars {
            "loadVariablesNum"
        } else {
            "loadMovieNum"
        };
        return Expr::Fn(name, with_method(vec![url, Expr::Num(n)]));
    }
    // fscommand(c, a): "FSCommand:" add c.
    if let Expr::Bin("add", a, c) = &url
        && **a == Expr::Str(b"FSCommand:".to_vec())
    {
        return Expr::Fn("fscommand", vec![(**c).clone(), target]);
    }
    Expr::Fn("getURL", with_method(vec![url, target]))
}

// ---------------------------------------------------------------------------------------
// ActionScript 2.0 classes

#[derive(Debug)]
struct ClassDef {
    name: String,
    interface: bool,
    extends: Option<String>,
    implements: Vec<String>,
    members: Vec<Member>,
}

#[derive(Debug)]
enum Accessor {
    Plain,
    Get,
    Set,
}

#[derive(Debug)]
enum Member {
    Ctor(FuncDef),
    Method(bool, Accessor, String, FuncDef),
    /// (static, name, value)
    Var(bool, String, Expr),
}

/// `a.b.C` of a path (`_global.` left out).
fn path_name(e: &Expr) -> Option<String> {
    let s = match e {
        Expr::Name(n) => n.clone(),
        Expr::Member(o, n) => match &**n {
            Expr::Str(s) if is_ident(s) => {
                format!("{}.{}", path_name(o)?, String::from_utf8_lossy(s))
            }
            _ => return None,
        },
        _ => return None,
    };
    Some(s.strip_prefix("_global.").map(str::to_string).unwrap_or(s))
}

/// `_global.a.b = new Object()` under `if (!_global.a.b)`: a package made.
fn package_check(s: &Stmt) -> bool {
    let Stmt::If(Expr::Unary("!", p), then, None) = s else {
        return false;
    };
    matches!(then.as_slice(), [Stmt::Expr(Expr::Assign(t, v))]
        if **t == **p && matches!(&**v, Expr::New(c, a) if a.is_empty() && **c == Expr::Name("Object".into())))
}

/// A class member's name: identifier characters (operator words like `add` too).
fn member_name(s: &[u8]) -> bool {
    let mut c = s.iter();
    matches!(c.next(), Some(f) if f.is_ascii_alphabetic() || *f == b'_' || *f == b'$' || *f >= 0x80)
        && c.all(|x| x.is_ascii_alphanumeric() || *x == b'_' || *x == b'$' || *x >= 0x80)
}

fn member_of<'a>(e: &'a Expr, obj: &Expr) -> Option<&'a str> {
    match e {
        Expr::Member(o, n) if **o == *obj => match &**n {
            Expr::Str(s) if member_name(s) => std::str::from_utf8(s).ok(),
            _ => None,
        },
        _ => None,
    }
}

/// Every expression of `v` (not those in nested functions), children first.
fn each_expr(v: &mut [Stmt], f: &mut dyn FnMut(&mut Expr)) {
    fn expr(e: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
        match e {
            Expr::Eval(a)
            | Expr::Unary(_, a)
            | Expr::PostInc(a, _)
            | Expr::Inc(a, _)
            | Expr::Temp(_, a) => expr(a, f),
            Expr::Member(a, b) | Expr::Bin(_, a, b) | Expr::Assign(a, b) => {
                expr(a, f);
                expr(b, f);
            }
            Expr::Call(a, args) | Expr::New(a, args) => {
                expr(a, f);
                args.iter_mut().for_each(|x| expr(x, f));
            }
            Expr::Cond(a, b, c) => {
                expr(a, f);
                expr(b, f);
                expr(c, f);
            }
            Expr::Array(v) | Expr::Fn(_, v) => v.iter_mut().for_each(|x| expr(x, f)),
            Expr::Object(v) => v.iter_mut().for_each(|(k, x)| {
                expr(k, f);
                expr(x, f);
            }),
            _ => {}
        }
        f(e);
    }
    for s in v {
        match s {
            Stmt::Expr(e) | Stmt::Throw(e) | Stmt::Return(Some(e)) | Stmt::Var(_, Some(e)) => {
                expr(e, f)
            }
            Stmt::If(c, a, b) => {
                expr(c, f);
                each_expr(a, f);
                if let Some(b) = b {
                    each_expr(b, f);
                }
            }
            Stmt::While(c, b) | Stmt::DoWhile(b, c) => {
                expr(c, f);
                each_expr(b, f);
            }
            Stmt::For(i, c, st, b, _) => {
                if let Some(i) = i {
                    each_expr(std::slice::from_mut(&mut **i), f);
                }
                expr(c, f);
                if let Some(st) = st {
                    each_expr(std::slice::from_mut(&mut **st), f);
                }
                each_expr(b, f);
            }
            Stmt::ForIn(_, v, o, b) => {
                expr(v, f);
                expr(o, f);
                each_expr(b, f);
            }
            Stmt::Switch(v, groups) => {
                expr(v, f);
                for (labels, b) in groups {
                    labels.iter_mut().flatten().for_each(|l| expr(l, f));
                    each_expr(b, f);
                }
            }
            Stmt::With(e, b) | Stmt::TellTarget(e, b) | Stmt::IfFrameLoaded(e, b) => {
                expr(e, f);
                each_expr(b, f);
            }
            Stmt::Try(b, c, fin) => {
                each_expr(b, f);
                for (_, _, c) in c {
                    each_expr(c, f);
                }
                if let Some(fin) = fin {
                    each_expr(fin, f);
                }
            }
            _ => {}
        }
    }
}

/// `this.__get__x()` as `x`, `this.__set__x(v)` as `x = v`: how a method names its class's
/// (or a superclass's) getters and setters; the compiler refuses the calls, and compiles
/// `this.x` as the member. Not when a variable of the method has the name.
fn accessors(body: &mut [Stmt], params: &[String]) {
    let mut names: HashSet<String> = params.iter().cloned().collect();
    each_expr(body, &mut |e| {
        if let Expr::Name(n) = e {
            names.insert(n.clone());
        }
    });
    let this = Expr::Name("this".into());
    let prop = |name: &[u8], pre: &str| -> Option<Vec<u8>> {
        let n = name.strip_prefix(pre.as_bytes())?;
        is_ident(n).then(|| n.to_vec())
    };
    each_expr(body, &mut |e| {
        let Expr::Call(callee, args) = e else { return };
        let Expr::Member(o, n) = &**callee else {
            return;
        };
        let Expr::Str(n) = &**n else { return };
        if **o != this {
            return;
        }
        let member = |p: Vec<u8>| {
            let n = String::from_utf8_lossy(&p).into_owned();
            (!names.contains(&n)).then_some(Expr::Accessor(n))
        };
        if args.is_empty()
            && let Some(m) = prop(n, "__get__").and_then(member)
        {
            *e = m;
        } else if args.len() == 1
            && let Some(m) = prop(n, "__set__").and_then(member)
        {
            let v = args.pop().unwrap();
            *e = Expr::Assign(Box::new(m), Box::new(v));
        }
    });
}

/// The class a class block defines, if `body` is one.
fn class_of(body: &[Stmt]) -> Option<ClassDef> {
    let (last, checks) = body.split_last()?;
    if !checks.iter().all(package_check) {
        return None;
    }
    let Stmt::If(Expr::Unary("!", path), inner, None) = last else {
        return None;
    };
    let name = path_name(path)?;
    let (first, rest) = inner.split_first()?;
    let Stmt::Expr(Expr::Assign(target, ctor)) = first else {
        return None;
    };
    let Expr::Func(ctor) = &**ctor else {
        return None;
    };
    if path_name(target)? != name {
        return None;
    }
    let class = (**target).clone();
    if rest.is_empty() {
        // An interface: an empty function, nothing else.
        return ctor.body.is_empty().then(|| ClassDef {
            name,
            interface: true,
            extends: None,
            implements: Vec::new(),
            members: Vec::new(),
        });
    }
    let proto = Expr::Member(
        Box::new(class.clone()),
        Box::new(Expr::Str(b"prototype".to_vec())),
    );
    let mut c = ClassDef {
        name,
        interface: false,
        extends: None,
        implements: Vec::new(),
        members: vec![Member::Ctor((**ctor).clone())],
    };
    let mut flags = false;
    for s in rest {
        if flags {
            return None;
        }
        match s {
            Stmt::Extends(sub, sup)
                if path_name(sub).as_deref() == Some(c.name.as_str()) && c.extends.is_none() =>
            {
                c.extends = Some(path_name(sup)?);
            }
            Stmt::Implements(cl, ifs) if path_name(cl).as_deref() == Some(c.name.as_str()) => {
                for i in ifs {
                    c.implements.push(path_name(i)?);
                }
            }
            Stmt::Expr(Expr::Assign(t, v)) => {
                let (stat, n) = match (member_of(t, &proto), member_of(t, &class)) {
                    (Some(n), _) => (false, n),
                    (None, Some(n)) => (true, n),
                    _ => return None,
                };
                match &**v {
                    Expr::Func(f) => {
                        let (acc, n) = if let Some(p) = n.strip_prefix("__get__") {
                            (Accessor::Get, p)
                        } else if let Some(p) = n.strip_prefix("__set__") {
                            (Accessor::Set, p)
                        } else {
                            (Accessor::Plain, n)
                        };
                        let mut f = (**f).clone();
                        if let Accessor::Set = acc {
                            // The compiler's own `return this.__get__x();`.
                            let own = Expr::Call(
                                Box::new(Expr::Member(
                                    Box::new(if stat {
                                        class.clone()
                                    } else {
                                        Expr::Name("this".into())
                                    }),
                                    Box::new(Expr::Str(format!("__get__{n}").into_bytes())),
                                )),
                                Vec::new(),
                            );
                            if f.body.last() == Some(&Stmt::Return(Some(own))) {
                                f.body.pop();
                            }
                        }
                        c.members.push(Member::Method(stat, acc, n.to_string(), f));
                    }
                    v => c.members.push(Member::Var(stat, n.to_string(), v.clone())),
                }
            }
            // A getter's or setter's property.
            Stmt::Expr(Expr::Call(f, args))
                if (member_of(f, &proto) == Some("addProperty")
                    || member_of(f, &class) == Some("addProperty"))
                    && args.len() == 3 => {}
            Stmt::Expr(Expr::Call(f, args))
                if **f == Expr::Name("ASSetPropFlags".into())
                    && args.len() == 3
                    && args[0] == proto =>
            {
                flags = true;
            }
            _ => return None,
        }
    }
    if !flags {
        return None;
    }
    for m in &mut c.members {
        match m {
            Member::Ctor(f) | Member::Method(false, _, _, f) => {
                let params = f.params.clone();
                accessors(&mut f.body, &params)
            }
            _ => {}
        }
    }
    Some(c)
}

// ---------------------------------------------------------------------------------------
// Printing

#[derive(Default)]
struct Printer {
    utf8: bool,
}

fn bin_prec(op: &str) -> u8 {
    match op {
        "||" | "or" => 3,
        "&&" | "and" => 4,
        "|" => 5,
        "^" => 6,
        "&" => 7,
        "==" | "!=" | "===" | "!==" | "eq" | "ne" => 8,
        "<" | ">" | "<=" | ">=" | "instanceof" | "lt" | "gt" | "le" | "ge" => 9,
        "<<" | ">>" | ">>>" => 10,
        "+" | "-" | "add" => 11,
        _ => 12,
    }
}

const COMPOUND: [&str; 11] = ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", ">>>"];

fn indent(o: &mut String, n: usize) {
    for _ in 0..n {
        o.push_str("    ");
    }
}

impl Printer {
    fn string(&self, s: &[u8]) -> String {
        let mut o = String::from("\"");
        let text = if self.utf8 {
            String::from_utf8(s.to_vec()).ok()
        } else {
            Some(s.iter().map(|&b| b as char).collect())
        };
        match text {
            Some(t) => {
                for c in t.chars() {
                    match c {
                        '"' => o.push_str("\\\""),
                        '\\' => o.push_str("\\\\"),
                        '\n' => o.push_str("\\n"),
                        '\r' => o.push_str("\\r"),
                        '\t' => o.push_str("\\t"),
                        '\u{8}' => o.push_str("\\b"),
                        '\u{c}' => o.push_str("\\f"),
                        c if (c as u32) < 0x20 => {
                            let _ = write!(o, "\\x{:02x}", c as u32);
                        }
                        c => o.push(c),
                    }
                }
            }
            None => {
                for &b in s {
                    match b {
                        b'"' => o.push_str("\\\""),
                        b'\\' => o.push_str("\\\\"),
                        b'\n' => o.push_str("\\n"),
                        b'\r' => o.push_str("\\r"),
                        b'\t' => o.push_str("\\t"),
                        0x20..=0x7e => o.push(b as char),
                        b => {
                            let _ = write!(o, "\\x{b:02x}");
                        }
                    }
                }
            }
        }
        o.push('"');
        o
    }

    fn number(n: f64) -> String {
        if n.is_nan() {
            "NaN".into()
        } else if n.is_infinite() {
            if n > 0.0 {
                "Infinity".into()
            } else {
                "-Infinity".into()
            }
        } else if n.fract() == 0.0 && n.abs() < 1e15 {
            format!("{}", n as i64)
        } else {
            format!("{n}")
        }
    }

    fn args(&self, v: &[Expr], ind: usize) -> String {
        v.iter()
            .map(|a| self.expr(a, 1, ind))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `e` where precedence `min` is needed (parenthesized below it).
    fn expr(&self, e: &Expr, min: u8, ind: usize) -> String {
        let (s, p) = self.expr_p(e, ind);
        if p < min { format!("({s})") } else { s }
    }

    /// An assignment's text: `x = v`, `x += v`, `x++` (statement) / `++x` (value).
    fn assignment(&self, t: &Expr, v: &Expr, stmt: bool, ind: usize) -> String {
        let target = self.expr(t, 15, ind);
        // `width = width + 1` calls the getter and the setter; `width += 1` would not.
        if matches!(t, Expr::Accessor(_)) {
            return format!("{target} = {}", self.expr(v, 1, ind));
        }
        if let Expr::Inc(x, up) = v
            && **x == *t
        {
            let op = if *up { "++" } else { "--" };
            return if stmt {
                format!("{target}{op}")
            } else {
                format!("{op}{target}")
            };
        }
        if let Expr::Bin(op, a, b) = v
            && **a == *t
            && COMPOUND.contains(op)
        {
            return format!("{target} {op}= {}", self.expr(b, 1, ind));
        }
        format!("{target} = {}", self.expr(v, 1, ind))
    }

    fn expr_p(&self, e: &Expr, ind: usize) -> (String, u8) {
        match e {
            Expr::Undefined => ("undefined".into(), 16),
            Expr::Null => ("null".into(), 16),
            Expr::Bool(b) => (b.to_string(), 16),
            Expr::Num(n) => {
                let s = Self::number(*n);
                let p = if s.starts_with('-') { 13 } else { 16 };
                (s, p)
            }
            Expr::Str(s) => (self.string(s), 16),
            Expr::Name(n) => (n.clone(), 16),
            Expr::Prop(n) | Expr::Accessor(n) => (n.clone(), 16),
            Expr::Reg(r) => (format!("register{r}"), 16),
            Expr::SwitchVal => ("switchValue".into(), 16),
            Expr::ForInKey => ("forInKey".into(), 16),
            Expr::Eval(n) => (format!("eval({})", self.expr(n, 1, ind)), 15),
            Expr::Member(o, n) => {
                let obj = match &**o {
                    // `(5).x`: `5.x` would be a number.
                    Expr::Num(_) => format!("({})", self.expr(o, 0, ind)),
                    o => self.expr(o, 15, ind),
                };
                match &**n {
                    Expr::Str(s) if is_ident(s) => {
                        (format!("{obj}.{}", String::from_utf8_lossy(s)), 15)
                    }
                    n => (format!("{obj}[{}]", self.expr(n, 1, ind)), 15),
                }
            }
            Expr::Call(f, a) => {
                let callee = match &**f {
                    Expr::Func(_) => format!("({})", self.expr(f, 0, ind)),
                    f => self.expr(f, 15, ind),
                };
                (format!("{callee}({})", self.args(a, ind)), 15)
            }
            Expr::New(f, a) => {
                let callee = match &**f {
                    Expr::Call(..) => format!("({})", self.expr(f, 0, ind)),
                    f => self.expr(f, 15, ind),
                };
                (format!("new {callee}({})", self.args(a, ind)), 15)
            }
            Expr::Fn(name, a) => (format!("{name}({})", self.args(a, ind)), 15),
            Expr::Unary("!", x) => match &**x {
                Expr::Bin(">", a, b) => self.bin("<=", a, b, ind),
                Expr::Bin("<", a, b) => self.bin(">=", a, b, ind),
                Expr::Bin("==", a, b) => self.bin("!=", a, b, ind),
                Expr::Bin("===", a, b) => self.bin("!==", a, b, ind),
                x => (format!("!{}", self.expr(x, 13, ind)), 13),
            },
            Expr::Unary(op, x) => (format!("{op}{}", self.expr(x, 13, ind)), 13),
            Expr::Bin(op, a, b) => self.bin(op, a, b, ind),
            Expr::Cond(c, a, b) => (
                format!(
                    "{} ? {} : {}",
                    self.expr(c, 3, ind),
                    self.expr(a, 1, ind),
                    self.expr(b, 2, ind)
                ),
                2,
            ),
            Expr::Array(v) => (format!("[{}]", self.args(v, ind)), 16),
            Expr::Object(v) => {
                let items: Vec<String> = v
                    .iter()
                    .map(|(k, x)| {
                        let key = match k {
                            Expr::Str(s) if is_ident(s) => String::from_utf8_lossy(s).into_owned(),
                            k => self.expr(k, 16, ind),
                        };
                        format!("{key}: {}", self.expr(x, 1, ind))
                    })
                    .collect();
                (format!("{{{}}}", items.join(", ")), 16)
            }
            Expr::Func(f) => {
                let mut o = format!("function {}({}) {{\n", f.name, f.params.join(", "));
                if f.name.is_empty() {
                    o = format!("function ({}) {{\n", f.params.join(", "));
                }
                self.stmts(&mut o, &f.body, ind + 1);
                indent(&mut o, ind);
                o.push('}');
                (o, 16)
            }
            Expr::Assign(t, v) => (self.assignment(t, v, false, ind), 1),
            Expr::PostInc(t, up) => (
                format!("{}{}", self.expr(t, 15, ind), if *up { "++" } else { "--" }),
                14,
            ),
            // Increment of a value, not of a variable: the number plus one.
            Expr::Inc(x, up) => (
                format!(
                    "{} {} 1",
                    self.expr(x, 11, ind),
                    if *up { "+" } else { "-" }
                ),
                11,
            ),
            Expr::Temp(_, v) => self.expr_p(v, ind),
        }
    }

    fn bin(&self, op: &str, a: &Expr, b: &Expr, ind: usize) -> (String, u8) {
        let p = bin_prec(op);
        (
            format!("{} {op} {}", self.expr(a, p, ind), self.expr(b, p + 1, ind)),
            p,
        )
    }

    fn block(&self, o: &mut String, body: &[Stmt], ind: usize) {
        o.push_str(" {\n");
        self.stmts(o, body, ind + 1);
        indent(o, ind);
        o.push('}');
    }

    /// A class file. The class is `dynamic`: its code names members as `this.x`, which
    /// needs no declarations then.
    fn class(&self, o: &mut String, c: &ClassDef) {
        if c.interface {
            let _ = writeln!(o, "interface {} {{\n}}", c.name);
            return;
        }
        let short = c.name.rsplit('.').next().unwrap_or(&c.name).to_string();
        let _ = write!(o, "dynamic class {}", c.name);
        if let Some(e) = &c.extends {
            let _ = write!(o, " extends {e}");
        }
        if !c.implements.is_empty() {
            let _ = write!(o, " implements {}", c.implements.join(", "));
        }
        o.push_str(" {\n");
        for m in &c.members {
            if let Member::Var(stat, n, v) = m {
                let _ = writeln!(
                    o,
                    "    {}var {n} = {};",
                    if *stat { "static " } else { "" },
                    self.expr(v, 1, 1)
                );
            }
        }
        for m in &c.members {
            let (head, f) = match m {
                Member::Ctor(f) => (format!("function {short}"), f),
                Member::Method(stat, acc, n, f) => (
                    format!(
                        "{}function {}{n}",
                        if *stat { "static " } else { "" },
                        match acc {
                            Accessor::Plain => "",
                            Accessor::Get => "get ",
                            Accessor::Set => "set ",
                        }
                    ),
                    f,
                ),
                Member::Var(..) => continue,
            };
            o.push('\n');
            let _ = write!(o, "    {head}({})", f.params.join(", "));
            self.block(o, &f.body, 1);
            o.push('\n');
        }
        o.push_str("}\n");
    }

    fn stmts(&self, o: &mut String, v: &[Stmt], ind: usize) {
        for s in v {
            self.stmt(o, s, ind);
        }
    }

    /// A statement without its `;` (a `for`'s parts).
    fn simple(&self, s: &Stmt, ind: usize) -> String {
        match s {
            Stmt::Expr(Expr::Assign(t, v)) => self.assignment(t, v, true, ind),
            Stmt::Expr(e) => self.expr(e, 0, ind),
            Stmt::Var(n, Some(v)) => format!("var {n} = {}", self.expr(v, 1, ind)),
            Stmt::Var(n, None) => format!("var {n}"),
            _ => String::new(),
        }
    }

    fn stmt(&self, o: &mut String, s: &Stmt, ind: usize) {
        indent(o, ind);
        match s {
            Stmt::Expr(_) | Stmt::Var(..) => {
                o.push_str(&self.simple(s, ind));
                o.push(';');
            }
            Stmt::If(c, then, els) => {
                let _ = write!(o, "if ({})", self.expr(c, 0, ind));
                self.block(o, then, ind);
                let mut els = els.as_deref();
                while let Some(e) = els {
                    if let [Stmt::If(c2, t2, e2)] = e {
                        let _ = write!(o, " else if ({})", self.expr(c2, 0, ind));
                        self.block(o, t2, ind);
                        els = e2.as_deref();
                    } else {
                        o.push_str(" else");
                        self.block(o, e, ind);
                        break;
                    }
                }
            }
            Stmt::While(c, b) => {
                let _ = write!(o, "while ({})", self.expr(c, 0, ind));
                self.block(o, b, ind);
            }
            Stmt::DoWhile(b, c) => {
                o.push_str("do");
                self.block(o, b, ind);
                let _ = write!(o, " while ({});", self.expr(c, 0, ind));
            }
            Stmt::For(init, c, step, b, _) => {
                let i = init.as_ref().map_or(String::new(), |s| self.simple(s, ind));
                let s = step.as_ref().map_or(String::new(), |s| self.simple(s, ind));
                let _ = write!(o, "for ({i}; {}; {s})", self.expr(c, 0, ind));
                self.block(o, b, ind);
            }
            Stmt::ForIn(decl, v, obj, b) => {
                let _ = write!(
                    o,
                    "for ({}{} in {})",
                    if *decl { "var " } else { "" },
                    self.expr(v, 15, ind),
                    self.expr(obj, 0, ind)
                );
                self.block(o, b, ind);
            }
            Stmt::Switch(v, groups) => {
                let _ = writeln!(o, "switch ({}) {{", self.expr(v, 0, ind));
                for (labels, body) in groups {
                    for l in labels {
                        indent(o, ind + 1);
                        match l {
                            Some(e) => {
                                let _ = writeln!(o, "case {}:", self.expr(e, 0, ind));
                            }
                            None => o.push_str("default:\n"),
                        }
                    }
                    self.stmts(o, body, ind + 2);
                }
                indent(o, ind);
                o.push('}');
            }
            Stmt::Break => o.push_str("break;"),
            Stmt::Continue => o.push_str("continue;"),
            Stmt::Return(None) => o.push_str("return;"),
            Stmt::Return(Some(e)) => {
                let _ = write!(o, "return {};", self.expr(e, 0, ind));
            }
            Stmt::Throw(e) => {
                let _ = write!(o, "throw {};", self.expr(e, 0, ind));
            }
            Stmt::With(e, b) => {
                let _ = write!(o, "with ({})", self.expr(e, 0, ind));
                self.block(o, b, ind);
            }
            Stmt::TellTarget(e, b) => {
                let _ = write!(o, "tellTarget ({})", self.expr(e, 0, ind));
                self.block(o, b, ind);
            }
            Stmt::IfFrameLoaded(e, b) => {
                let _ = write!(o, "ifFrameLoaded ({})", self.expr(e, 0, ind));
                self.block(o, b, ind);
            }
            Stmt::Try(b, c, f) => {
                o.push_str("try");
                self.block(o, b, ind);
                for (n, ty, cb) in c {
                    match ty {
                        Some(t) => {
                            let _ = write!(o, " catch ({n}:{})", self.expr(t, 15, ind));
                        }
                        None => {
                            let _ = write!(o, " catch ({n})");
                        }
                    }
                    self.block(o, cb, ind);
                }
                if let Some(fb) = f {
                    o.push_str(" finally");
                    self.block(o, fb, ind);
                }
            }
            Stmt::Function(f) => {
                let _ = write!(o, "function {}({})", f.name, f.params.join(", "));
                self.block(o, &f.body, ind);
            }
            Stmt::Comment(c) => {
                let _ = write!(o, "// {c}");
            }
            Stmt::Extends(sub, sup) => {
                // ActionScript 1.0 has no `extends`: what it does.
                let (a, b) = (self.expr(sub, 15, ind), self.expr(sup, 15, ind));
                let _ = writeln!(o, "// {a} extends {b}");
                indent(o, ind);
                let _ = writeln!(o, "{a}.prototype.__proto__ = {b}.prototype;");
                indent(o, ind);
                let _ = write!(o, "{a}.prototype.__constructor__ = {b};");
            }
            Stmt::Implements(c, ifs) => {
                let v: Vec<String> = ifs.iter().map(|e| self.expr(e, 0, ind)).collect();
                let _ = write!(o, "// {} implements {}", self.expr(c, 0, ind), v.join(", "));
            }
        }
        o.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn compile(src: &str) -> Vec<u8> {
        let opts = crate::Options {
            version: Some(8),
            as1: true,
            units: vec![crate::Unit {
                id: "u".into(),
                kind: crate::UnitKind::Frame,
                file: "t".into(),
                source: src.as_bytes().to_vec(),
                include_dir: String::new(),
            }],
            ..Default::default()
        };
        let c = crate::compile(
            &opts,
            Arc::new(crate::MemoryFs::default()),
            crate::Emit::Classes,
            None,
        );
        let errs: Vec<_> = c
            .diagnostics
            .iter()
            .filter(|d| d.severity == crate::Severity::Error)
            .map(|d| d.mtasc_text.clone())
            .collect();
        assert!(errs.is_empty(), "{src}\n{errs:?}");
        c.units.into_iter().next().unwrap().actions
    }

    /// Source compiled, decompiled and compiled again gives the same actions.
    #[track_caller]
    fn round(src: &str) -> String {
        let a = compile(src);
        let text = decompile(&a, Options::default()).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let b = compile(&text);
        assert!(
            a == b,
            "{src}\n--- decompiled:\n{text}\n--- expected:\n{}\n--- got:\n{}",
            crate::avm1::disassemble(&a, Default::default()),
            crate::avm1::disassemble(&b, Default::default())
        );
        text
    }

    #[test]
    fn statements() {
        round("x = 1; y = x + 2 * 3; trace(y);");
        round("if (a) { b(); } else if (c) { d(); }");
        round("if (a) { b(); } else if (c) { d(); } else {}");
        round("if (a <= b && c || !d) { e = a ? b : c; }");
        round("while (i < 10) { i++; if (i == 5) continue; if (i == 7) break; }");
        round("do { i--; } while (i > 0);");
        round("do { while (a) { b(); } c(); } while (d);");
        round("while (true) { if (a) break; b(); }");
        round("while (true) { x(); while (true) { y(); if (a) { break; } z(); } }");
        round("if (a) { switch (b) { case 1: c(); break; case 2: d(); break; } }");
        round("for (var k in o) { trace(k); }");
        round("for (k in o) { if (k == 1) break; trace(k); }");
        round("switch (a) { case 1: b(); break; case 2: case 3: c(); default: d(); }");
        round("with (mc) { _x = 3; }");
        round("tellTarget (\"mc\") { play(); }");
        round("try { a(); } catch (e) { trace(e); } finally { b(); }");
        round("gotoAndPlay(5); gotoAndStop(\"x\"); getURL(\"http://a\", \"_blank\");");
        round("var d = duplicateMovieClip(mc, \"mc2\", 1); x = trace(1);");
    }

    #[test]
    fn functions() {
        round("function f(a, b) { var c = a + b; var d = c * 2; return d; }");
        round("function f(u, s) { s == \"\" ? u += \"?\" : u += s + \"&\"; return u; }");
        round("function f(u, s) { s != \"\" ? u += s + \"&\" : u += \"?\"; return u; }");
        round("o.f = function (x) { for (var i = 0; i < x; i++) { trace(i); } };");
        round("function f(o) { for (var k in o) { trace(k); } }");
        round("function f(o) { for (var k in o) { if (o[k] == 2) { return k; } } return null; }");
        // A for-in variable declared before: its uses are counted as such.
        round(
            "function f(o, p) { var i, k; for (k in o) { trace(o[k] + k + k + k); } for (k in p) { trace(p[k] + k); } i = 2; return i; }",
        );
        // `var s;` (it stores undefined) and loops that declare their variables again.
        round("function f(a) { var s; if (a) { s = 1; } else { s = 2; } return s + s + a; }");
        round(
            "function f(a) { for (var i = 0; i < a; i++) { var q = i * 2; trace(q); } \
             for (var i = 0; i < a; i++) { var q = i + 1; trace(q + q + q); } }",
        );
        // A field named like no variable takes a register of its own.
        round("function f(a) { var v = a * 2; var w = a + 1; g({total: v, w: w}); return v; }");
    }

    /// The block of class `name` compiled from `src` (with `others`: name, source).
    fn compile_class(name: &str, src: &str, others: &[(&str, &str)]) -> Vec<u8> {
        let mut fs = crate::MemoryFs::new();
        for (n, t) in others.iter().chain([&(name, src)]) {
            fs.insert(format!("/c/{}.as", n.replace('.', "/")), t.as_bytes());
        }
        let opts = crate::Options {
            version: Some(8),
            class_paths: vec!["/c/".into()],
            files: vec![format!("{}.as", name.replace('.', "/"))],
            ..Default::default()
        };
        let c = crate::compile(&opts, Arc::new(fs), crate::Emit::Classes, None);
        let errs: Vec<_> = c
            .diagnostics
            .iter()
            .filter(|d| d.severity == crate::Severity::Error)
            .map(|d| d.mtasc_text.clone())
            .collect();
        assert!(errs.is_empty(), "{src}\n{errs:?}");
        let want = format!("__Packages.{name}");
        c.blocks
            .into_iter()
            .find(|b| b.name == want)
            .unwrap()
            .actions
    }

    /// A class compiled, decompiled as a class and compiled again gives the same block.
    #[track_caller]
    fn round_class(name: &str, src: &str, others: &[(&str, &str)]) -> String {
        let a = compile_class(name, src, others);
        let Source::Class { name: got, text } =
            decompile_source(&a, Options::default()).unwrap_or_else(|e| panic!("{src}\n{e}"))
        else {
            panic!(
                "not a class:\n{}",
                decompile(&a, Options::default()).unwrap()
            );
        };
        assert_eq!(got, name);
        let b = compile_class(name, &text, others);
        assert!(
            a == b,
            "{src}\n--- decompiled:\n{text}\n--- expected:\n{}\n--- got:\n{}",
            crate::avm1::disassemble(&a, Default::default()),
            crate::avm1::disassemble(&b, Default::default())
        );
        text
    }

    #[test]
    fn classes() {
        let t = round_class(
            "a.b.Shape",
            "class a.b.Shape extends MovieClip implements a.b.IThing {
                static var COUNT:Number = 0;
                var size:Number = 2;
                private var _w:Number;
                function Shape(w:Number) { super(); _w = w; COUNT++; }
                function area():Number { var s:Number = size; return s * _w; }
                static function make(n:Number):Shape { return null; }
                function get width():Number { return _w; }
                function set width(v:Number):Void { _w = v; }
                function grow():Void { width = width + 1; }
                function add(x:Number):Number { return x; }
                function risky():Void {
                    try { trace(1); } catch (e:Error) { trace(e); }
                }
            }",
            &[("a.b.IThing", "interface a.b.IThing {}")],
        );
        assert!(
            t.starts_with("dynamic class a.b.Shape extends MovieClip implements a.b.IThing {"),
            "{t}"
        );
        assert!(t.contains("function get width()"), "{t}");
        assert!(t.contains("catch (e:Error)"), "{t}");
        let i = compile_class(
            "a.b.IThing",
            "interface a.b.IThing { function area():Number; }",
            &[],
        );
        assert_eq!(
            decompile(&i, Options::default()).unwrap(),
            "interface a.b.IThing {\n}\n"
        );
    }

    #[test]
    fn expressions() {
        round("trace((5).toString()); trace(-a + ~b); x = (a = 2);");
        round(
            "trace(eval(\"_x\")); set(\"_x\", 1); _x = _y; o[\"\"](); duplicateMovieClip(a, \"b\", d);",
        );
        round("f(o.p++); x = ++i; o.p += f(1); a[i] = b[j];");
        round("x = {a: 1, \"b c\": 2}; y = [1, 2, [3]]; z = new Foo(1).bar;");
        round("x = [\"ASnative\"](5, 60);");
    }
}
