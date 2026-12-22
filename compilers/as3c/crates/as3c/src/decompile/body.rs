//! A method body back to statements.
//!
//! The code is read in regions, as the compiler lays its statements out: a forward `jump` to a
//! condition followed by a `label` is a loop, a forward conditional branch an `if` (or a
//! conditional expression, or `&&`/`||` after a `dup`), a forward `jump` to a `lookupswitch`
//! dispatch a `switch`, an exception range a `try`. Locals live in registers or, in a function
//! that needs an activation, in the activation's slots; their declarations are put back where
//! the compiler gives them the same registers.

use as3c_abc::model::Exception;
use std::collections::{HashMap, HashSet};

use as3c_abc::model::{Multiname, TraitData, kind, method_flag};
use as3c_abc::op::{self, Args};

use super::Ctx;
use super::ast::{Expr, FuncDef, Param, Printer, Stmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Method,
    Constructor,
    ClassInit,
    ScriptInit,
    /// Only the parameters and the return type.
    Signature,
    /// A function expression's body.
    Closure,
}

type R<T> = Result<T, String>;

fn fail<T>(off: u32, msg: impl Into<String>) -> R<T> {
    Err(format!("at {off}: {}", msg.into()))
}

#[derive(Clone, Debug)]
struct Ins {
    off: u32,
    end: u32,
    op: u8,
    args: Args,
}

impl Ins {
    fn u30(&self) -> u32 {
        match self.args {
            Args::U30(v) => v,
            Args::U30U30(v, _) => v,
            Args::U8(v) => v as u32,
            _ => 0,
        }
    }
    fn u30b(&self) -> u32 {
        match self.args {
            Args::U30U30(_, v) => v,
            _ => 0,
        }
    }
    /// A branch's target.
    fn target(&self) -> u32 {
        match self.args {
            Args::Branch(d) => (self.end as i64 + d as i64) as u32,
            _ => 0,
        }
    }
    fn is_cond(&self) -> bool {
        matches!(self.op, 0x0c..=0x0f | 0x11..=0x1a)
    }
    fn is_branch(&self) -> bool {
        self.op == 0x10 || self.is_cond()
    }
    /// A register this instruction reads or writes.
    fn local(&self) -> Option<u32> {
        match self.op {
            0x62 | 0x63 | 0x08 | 0x92 | 0x94 | 0xc2 | 0xc3 => Some(self.u30()),
            0xd0..=0xd3 => Some((self.op - 0xd0) as u32),
            0xd4..=0xd7 => Some((self.op - 0xd4) as u32),
            _ => None,
        }
    }
    fn is_getlocal(&self) -> bool {
        self.op == 0x62 || (0xd0..=0xd3).contains(&self.op)
    }
    fn is_setlocal(&self) -> bool {
        self.op == 0x63 || (0xd4..=0xd7).contains(&self.op)
    }
    fn is_push_int(&self) -> Option<i64> {
        match (self.op, &self.args) {
            (0x24, Args::U8(b)) => Some(*b as i8 as i64),
            (0x25, Args::U30(v)) => Some(*v as i16 as i64),
            _ => None,
        }
    }
}

/// A multiname's runtime parts.
#[derive(Default)]
struct Rt {
    idx: Option<Expr>,
    ns: Option<Expr>,
}

/// A loop or `switch` being read: where `break` and `continue` go.
#[derive(Clone, Debug)]
struct Ctl {
    id: usize,
    brk: u32,
    cont: Option<u32>,
    /// A loop (`continue` applies), not a `switch`.
    is_loop: bool,
}

/// One local variable: a register or an activation slot.
#[derive(Clone, Debug, Default)]
struct Local {
    name: String,
    ty: Option<String>,
    /// Given its type's default value first thing (the compiler does that for each variable
    /// not declared with a value at the function's top level).
    hoisted: bool,
    param: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Slot {
    Reg(u32),
    Act(u32),
}

pub(crate) fn method(cx: &Ctx, m: u32, kind: Kind) -> R<FuncDef> {
    let Some(mi) = cx.abc.methods.get(m as usize) else { return Err(format!("no method {m}")) };
    let n = mi.params.len();
    let mut params: Vec<Param> = mi.params.iter().map(|&t| Param { name: String::new(), ty: cx.type_name(t), default: None }).collect();
    if mi.flags & method_flag::HAS_OPTIONAL != 0 {
        let first = n.saturating_sub(mi.optional.len());
        for (k, &(vi, vk)) in mi.optional.iter().enumerate() {
            if let Some(p) = params.get_mut(first + k) {
                p.default = cx.value(vi, vk).or(Some(Expr::Undefined));
            }
        }
    }
    let ret = cx.type_name(mi.return_type);
    let rest = mi.flags & method_flag::NEED_REST != 0;
    let body = cx.abc.bodies.iter().find(|b| b.method == m);
    // Names: debug information, else the method's parameter names, else made up.
    let mut debug_names: HashMap<u32, String> = HashMap::new();
    let mut ins = Vec::new();
    if let Some(b) = body {
        let decoded = op::decode(&b.code).map_err(|e| format!("bad code: {e}"))?;
        for (k, d) in decoded.iter().enumerate() {
            let end = decoded.get(k + 1).map_or(b.code.len() as u32, |x| x.offset);
            if let Args::Debug { kind: 1, name, reg, .. } = d.args {
                debug_names.entry(reg as u32 + 1).or_insert_with(|| super::ast::legal_name(&cx.string(name)));
            }
            ins.push(Ins { off: d.offset, end, op: d.op, args: d.args.clone() });
        }
    }
    let given: Vec<String> = mi.param_names.iter().map(|&s| cx.string(s)).collect();
    let given_ok = mi.flags & method_flag::HAS_PARAM_NAMES != 0
        && given.len() == n
        && given.iter().all(|g| super::ast::is_ident(g))
        && given.iter().collect::<HashSet<_>>().len() == n;
    for (k, p) in params.iter_mut().enumerate() {
        let r = k as u32 + 1;
        p.name = debug_names.get(&r).cloned().unwrap_or_else(|| if given_ok { given[k].clone() } else { format!("param{r}") });
    }
    let rest_name = rest.then(|| debug_names.get(&(n as u32 + 1)).cloned().unwrap_or_else(|| "rest".into()));
    let mut f = FuncDef { name: None, params, rest: rest_name, ret, body: Vec::new() };
    if kind == Kind::Signature {
        return Ok(f);
    }
    let Some(b) = body else { return Ok(f) };
    let (plain, exceptions) = tidy_code(ins.clone(), &b.exceptions, b.code.len() as u32, false);
    let mut d = Dec::new(cx, plain, exceptions, b, &f, mi.flags, debug_names.clone(), kind);
    f.body = match d.read() {
        Ok(v) => v,
        // Once more without what can't be reached (obfuscators jump over junk). Not the first
        // time: the compiler's own unreachable jumps tell how the source was written.
        Err(e) if cx.open_functions.borrow().len() < 6 => {
            let (live, exceptions) = tidy_code(ins, &b.exceptions, b.code.len() as u32, true);
            d = Dec::new(cx, live, exceptions, b, &f, mi.flags, debug_names, kind);
            d.read().map_err(|_| e)?
        }
        Err(e) => return Err(e),
    };
    // Parameter names an activation gave its copies.
    for (k, p) in f.params.iter_mut().enumerate() {
        if let Some(nm) = d.param_names.get(&(k as u32 + 1)) {
            p.name = nm.clone();
        }
    }
    if let (Some(r), Some(nm)) = (&mut f.rest, d.param_names.get(&(n as u32 + 1))) {
        *r = nm.clone();
    }
    Ok(f)
}

/// The code without debug instructions, what jumped to one going on at the next instruction;
/// with `live` also without unreachable instructions and jumps to the next one.
fn tidy_code(mut ins: Vec<Ins>, exceptions: &[Exception], len: u32, live: bool) -> (Vec<Ins>, Vec<Exception>) {
    let mut exceptions = exceptions.to_vec();
    let mut keep: Vec<bool> = ins.iter().map(|x| !matches!(x.op, 0x01 | 0xef..=0xf3)).collect();
    if live {
        let at: HashMap<u32, usize> = ins.iter().enumerate().map(|(k, x)| (x.off, k)).collect();
        let mut seen = vec![false; ins.len()];
        let mut todo = vec![0u32];
        loop {
            while let Some(off) = todo.pop() {
                let Some(&k) = at.get(&off) else { continue };
                if std::mem::replace(&mut seen[k], true) {
                    continue;
                }
                let x = &ins[k];
                if x.is_branch() {
                    todo.push(x.target());
                }
                if let Args::LookupSwitch { default, cases } = &x.args {
                    todo.extend(std::iter::once(default).chain(cases).map(|&c| (x.off as i64 + c as i64) as u32));
                }
                if !matches!(x.op, 0x10 | 0x1b | 0x03 | 0x47 | 0x48) {
                    todo.push(x.end);
                }
            }
            // The handlers of the code reached.
            for e in &exceptions {
                if at.get(&e.target).is_some_and(|&k| !seen[k]) && ins.iter().zip(&seen).any(|(x, s)| *s && x.off >= e.from && x.off < e.to) {
                    todo.push(e.target);
                }
            }
            if todo.is_empty() {
                break;
            }
        }
        for (k, s) in keep.iter_mut().zip(seen) {
            *k &= s;
        }
    }
    loop {
        // Where each instruction's offset is now: its own, or the next one's that stays.
        let mut now: HashMap<u32, u32> = HashMap::from([(len, len)]);
        let mut next = len;
        for (x, k) in ins.iter_mut().zip(&keep).rev() {
            let old = x.off;
            if *k {
                match &mut x.args {
                    // (A target that isn't an instruction stays wrong.)
                    Args::Branch(d) => {
                        let t = (x.end as i64 + *d as i64) as u32;
                        *d = (now.get(&t).copied().unwrap_or(t) as i64 - next as i64) as i32;
                    }
                    Args::LookupSwitch { .. } => {}
                    _ => {}
                }
                x.end = next;
                next = old;
            }
            now.insert(old, next);
        }
        // Branches back: their targets come earlier, unknown above.
        for (x, k) in ins.iter_mut().zip(&keep) {
            let (off, end) = (x.off, x.end);
            if !*k {
                continue;
            }
            match &mut x.args {
                Args::Branch(d) => {
                    let t = (end as i64 + *d as i64) as u32;
                    *d = (now.get(&t).copied().unwrap_or(t) as i64 - end as i64) as i32;
                }
                Args::LookupSwitch { default, cases } => {
                    for c in std::iter::once(default).chain(cases) {
                        let t = (off as i64 + *c as i64) as u32;
                        *c = (now.get(&t).copied().unwrap_or(t) as i64 - off as i64) as i32;
                    }
                }
                _ => {}
            }
        }
        for e in &mut exceptions {
            for o in [&mut e.from, &mut e.to, &mut e.target] {
                *o = now.get(o).copied().unwrap_or(*o);
            }
        }
        let mut k = keep.iter();
        ins.retain(|_| *k.next().unwrap_or(&true));
        keep = ins.iter().map(|x| !(live && x.op == 0x10 && x.target() == x.end)).collect();
        if keep.iter().all(|k| *k) {
            exceptions.retain(|e| e.from < e.to);
            return (ins, exceptions);
        }
    }
}

/// Temporaries, scopes, tries read and enclosing `finally`s ([`Dec::save`]).
type Saved = (HashMap<u32, Expr>, Vec<Expr>, HashSet<u32>, Vec<u32>);

struct Dec<'a> {
    cx: &'a Ctx<'a>,
    ins: Vec<Ins>,
    body: &'a as3c_abc::model::MethodBody,
    exceptions: Vec<Exception>,
    kind: Kind,
    /// Registers below this are `this`, the parameters, `...rest`/`arguments`.
    first_local: u32,
    act_reg: Option<u32>,
    /// Activation slot id → (name, type).
    act_slots: HashMap<u32, (String, String)>,
    locals: HashMap<Slot, Local>,
    /// Registers the compiler uses for its own values (it `kill`s them).
    temp_regs: HashSet<u32>,
    /// Where a variable is stored in a register a `for … in` also uses (Haxe).
    var_sets: HashSet<u32>,
    temps: HashMap<u32, Expr>,
    scopes: Vec<Expr>,
    param_names: HashMap<u32, String>,
    reg_names: HashMap<u32, String>,
    /// Members of the class `this` is (bare names read through `this`).
    members: HashSet<String>,
    /// In a static method or class initializer: the class (`getlocal0`).
    static_class: Option<String>,
    ctl_ids: usize,
    labels_used: HashSet<usize>,
    conts_used: HashSet<usize>,
    /// Exception ranges already read as a `try`.
    tries_done: HashSet<u32>,
    /// Where the code of each enclosing `finally` starts: `pushbyte k; jump F` there leaves
    /// the `try` (a `return` or `break` through the `finally`).
    finally_starts: Vec<u32>,
}

impl<'a> Dec<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        cx: &'a Ctx<'a>,
        ins: Vec<Ins>,
        exceptions: Vec<Exception>,
        body: &'a as3c_abc::model::MethodBody,
        f: &FuncDef,
        flags: u8,
        reg_names: HashMap<u32, String>,
        kind: Kind,
    ) -> Dec<'a> {
        let nparams = f.params.len() as u32;
        let extra = (flags & (method_flag::NEED_REST | method_flag::NEED_ARGUMENTS) != 0) as u32;
        let mut temp_regs = HashSet::new();
        for i in &ins {
            if i.op == 0x08 {
                temp_regs.insert(i.u30());
            }
            if i.op == 0x32 {
                temp_regs.insert(i.u30());
                temp_regs.insert(i.u30b());
            }
        }
        // The compiler `kill`s its temporaries. A register of a `for … in` that never is can be
        // a variable's as well: where it is stored for something else than the loop.
        let killed: HashSet<u32> = ins.iter().filter(|x| x.op == 0x08).map(|x| x.u30()).collect();
        let mut var_sets = HashSet::new();
        for (k, x) in ins.iter().enumerate().filter(|(_, x)| x.is_setlocal()) {
            let Some(r) = x.local().filter(|r| temp_regs.contains(r) && !killed.contains(r)) else { continue };
            let next = |k: usize| ins.get(k).map_or(0, |x| x.op);
            let of_loop = (ins.iter().enumerate().skip(k + 1))
                .find(|(_, y)| y.local() == Some(r) || y.op == 0x32 && (y.u30() == r || y.u30b() == r))
                .is_some_and(|(n, y)| y.op == 0x32 || y.is_getlocal() && (matches!(next(n + 1), 0x1e | 0x23) || matches!(next(n + 2), 0x1e | 0x23)));
            if !of_loop {
                var_sets.insert(x.off);
            }
        }
        let mut act_slots = HashMap::new();
        for t in &body.traits {
            if let TraitData::Slot { slot_id, type_name, .. } = t.data {
                act_slots.insert(slot_id, (cx.trait_name(t).0, cx.type_name(type_name)));
            }
        }
        let mut param_names = HashMap::new();
        for (k, p) in f.params.iter().enumerate() {
            param_names.insert(k as u32 + 1, p.name.clone());
        }
        if let Some(r) = &f.rest {
            param_names.insert(nparams + 1, r.clone());
        } else if flags & method_flag::NEED_ARGUMENTS != 0 {
            param_names.insert(nparams + 1, "arguments".into());
        }
        let mut members = HashSet::new();
        let mut static_class = None;
        if matches!(kind, Kind::Method | Kind::Constructor | Kind::ClassInit) {
            // Members of the class whose method this is.
            let m = body.method;
            for (ci, inst) in cx.abc.instances.iter().enumerate() {
                let cls = &cx.abc.classes[ci];
                let is_method = |ts: &[as3c_abc::model::Trait]| ts.iter().any(|t| matches!(t.data, TraitData::Method { method, .. } if method == m));
                if inst.iinit == m || is_method(&inst.traits) {
                    for t in &inst.traits {
                        members.insert(cx.trait_name(t).0);
                    }
                    break;
                }
                if cls.cinit == m || is_method(&cls.traits) {
                    for t in &cls.traits {
                        members.insert(cx.trait_name(t).0);
                    }
                    static_class = Some(cx.qname_parts(inst.name).1);
                    break;
                }
            }
        }
        Dec {
            cx,
            ins,
            body,
            exceptions,
            kind,
            first_local: nparams + 1 + extra,
            act_reg: None,
            act_slots,
            locals: HashMap::new(),
            temp_regs,
            var_sets,
            temps: HashMap::new(),
            scopes: Vec::new(),
            param_names,
            reg_names,
            members,
            static_class,
            ctl_ids: 0,
            labels_used: HashSet::new(),
            conts_used: HashSet::new(),
            tries_done: HashSet::new(),
            finally_starts: Vec::new(),
        }
    }

    fn idx(&self, off: u32) -> R<usize> {
        self.ins.binary_search_by_key(&off, |i| i.off).or_else(|_| {
            if off as usize == self.body.code.len() { Ok(self.ins.len()) } else { fail(off, "a branch into the middle of an instruction") }
        })
    }

    fn off(&self, i: usize) -> u32 {
        self.ins.get(i).map_or(self.body.code.len() as u32, |x| x.off)
    }

    // --------------------------------------------------------------------------------------
    // The whole body

    fn read(&mut self) -> R<Vec<Stmt>> {
        let mut i = 0;
        // `getlocal0; pushscope`: `this` (or the global object) as scope 0.
        if self.ins.len() >= 2 && self.ins[0].op == 0xd0 && self.ins[1].op == 0x30 {
            self.scopes.push(if self.kind == Kind::ScriptInit { Expr::Global } else { Expr::This });
            i = 2;
        }
        // `newactivation; dup; setlocal r; pushscope`.
        if self.ins.get(i).is_some_and(|x| x.op == 0x57)
            && self.ins.get(i + 1).is_some_and(|x| x.op == 0x2a)
            && self.ins.get(i + 2).is_some_and(|x| x.is_setlocal())
            && self.ins.get(i + 3).is_some_and(|x| x.op == 0x30)
        {
            self.act_reg = self.ins[i + 2].local();
            self.scopes.push(Expr::Activation);
            i += 4;
        }
        // `newactivation; pushscope` (Haxe).
        if self.ins.get(i).is_some_and(|x| x.op == 0x57) && self.ins.get(i + 1).is_some_and(|x| x.op == 0x30) {
            self.scopes.push(Expr::Activation);
            i += 2;
        }
        // Default values for variables, in ascending order, and (in a function with an
        // activation) parameters copied into their slots: `getscopeobject 1; getlocal k;
        // setslot s`.
        let mut last: Option<Slot> = None;
        loop {
            if self.act_reg.is_some()
                && self.ins.get(i).is_some_and(|x| x.op == 0x65 && x.u30() == 1)
                && let Some(g) = self.ins.get(i + 1).filter(|x| x.is_getlocal())
                && let Some(r) = g.local().filter(|&r| r >= 1 && r < self.first_local)
                && let Some(s) = self.ins.get(i + 2).filter(|x| x.op == 0x6d)
            {
                let slot = s.u30();
                if let Some((nm, _)) = self.act_slots.get(&slot) {
                    self.param_names.insert(r, nm.clone());
                }
                self.locals.insert(
                    Slot::Act(slot),
                    Local { name: self.param_names.get(&r).cloned().unwrap_or_default(), param: true, ..Default::default() },
                );
                i += 3;
                continue;
            }
            // The compiler's defaults come before the parameters: a value after them was written.
            if self.locals.values().any(|l| l.param) {
                break;
            }
            let Some((slot, ty, len)) = self.default_init(i) else { break };
            if last.is_some_and(|l| slot <= l) {
                break;
            }
            last = Some(slot);
            let name = self.slot_name(slot);
            self.locals.insert(slot, Local { name, ty, hoisted: true, param: false });
            i += len;
        }
        let ctl = Vec::new();
        let mut out = self.block(i, self.ins.len(), &ctl)?;
        // A final `return;` is the compiler's.
        if matches!(out.last(), Some(Stmt::Return(None))) {
            out.pop();
        }
        // `if (skip) return; super(); …` (Haxe): nothing can return before `super()`.
        if self.kind == Kind::Constructor
            && let Some(k) = out.iter().position(|s| matches!(s, Stmt::Expr(Expr::Call(f, _)) if **f == Expr::SuperCtor))
            && k > 0
            && let Stmt::If(c, then, None) = &out[k - 1]
            && then[..] == [Stmt::Return(None)]
        {
            let c = not(c.clone());
            let rest = out.split_off(k);
            out[k - 1] = Stmt::If(c, rest, None);
        }
        // A script returns the value of its last statement (other compilers write that out).
        if self.kind == Kind::ScriptInit
            && let Some(Stmt::Return(Some(e))) = out.last().cloned()
        {
            out.pop();
            if !matches!(e, Expr::Name(_)) {
                out.push(Stmt::Expr(e));
            }
        }
        self.tidy_all(&mut out);
        self.declare(&mut out);
        Ok(out)
    }

    /// A variable's default value at `i`: (where, its type, instructions).
    fn default_init(&self, i: usize) -> Option<(Slot, Option<String>, usize)> {
        let act = self.act_reg.is_some() && self.ins.get(i).is_some_and(|x| x.op == 0x65 && x.u30() == 1);
        let j = i + act as usize;
        let push = self.ins.get(j)?;
        let mut ty = match push.op {
            0x28 => Some("Number".to_string()),
            0x24 if push.is_push_int() == Some(0) => Some("int".into()),
            0x27 => Some("Boolean".into()),
            0x20 => None,
            0x21 => Some("*".into()),
            _ => return None,
        };
        let mut k = j + 1;
        if let Some(c) = self.ins.get(k).filter(|x| matches!(x.op, 0x80 | 0x82 | 0x85 | 0x74 | 0x73 | 0x75 | 0x76)) {
            ty = Some(match c.op {
                0x80 => self.cx.type_name(c.u30()),
                0x82 => "*".into(),
                0x85 => "String".into(),
                0x74 => "uint".into(),
                0x73 => "int".into(),
                0x75 => "Number".into(),
                _ => "Boolean".into(),
            });
            k += 1;
        }
        let st = self.ins.get(k)?;
        if act {
            if st.op != 0x6d {
                return None;
            }
            let s = st.u30();
            if self.locals.get(&Slot::Act(s)).is_some_and(|l| l.param) {
                return None;
            }
            let ty = self.act_slots.get(&s).map(|(_, t)| t.clone()).or(ty);
            return Some((Slot::Act(s), ty, k + 1 - i));
        }
        let r = st.is_setlocal().then(|| st.local()).flatten()?;
        if r < self.first_local || self.temp_regs.contains(&r) || Some(r) == self.act_reg {
            return None;
        }
        Some((Slot::Reg(r), ty, k + 1 - i))
    }

    fn slot_name(&self, s: Slot) -> String {
        match s {
            Slot::Act(id) => self.act_slots.get(&id).map(|x| x.0.clone()).unwrap_or_else(|| format!("slot{id}")),
            Slot::Reg(r) => {
                if let Some(n) = self.param_names.get(&r) {
                    return n.clone();
                }
                self.reg_names.get(&r).cloned().unwrap_or_else(|| format!("local{r}"))
            }
        }
    }

    fn local_expr(&mut self, s: Slot) -> Expr {
        let name = self.slot_name(s);
        let param = matches!(s, Slot::Reg(r) if r < self.first_local);
        self.locals.entry(s).or_insert_with(|| Local { name: name.clone(), param, ..Default::default() });
        Expr::Name(name)
    }

    // --------------------------------------------------------------------------------------
    // Regions

    fn block(&mut self, from: usize, to: usize, ctl: &[Ctl]) -> R<Vec<Stmt>> {
        let mut st = Vec::new();
        let mut out = Vec::new();
        self.run(from, to, &mut st, &mut out, ctl)?;
        if let Some(e) = st.last() {
            let t: String = Printer.expr(e, 0).chars().take(60).collect();
            return fail(self.off(to), format!("a value is left on the stack: {t}"));
        }
        Ok(out)
    }

    /// The reading state, for trying a region one way and then another.
    fn save(&self) -> Saved {
        (self.temps.clone(), self.scopes.clone(), self.tries_done.clone(), self.finally_starts.clone())
    }

    fn restore(&mut self, s: Saved) {
        (self.temps, self.scopes, self.tries_done, self.finally_starts) = s;
    }

    /// `ins[from..to]` as one value with no statements, if it is one.
    fn value(&mut self, from: usize, to: usize, ctl: &[Ctl]) -> Option<Expr> {
        let saved = self.save();
        let mut st = Vec::new();
        let mut out = Vec::new();
        if self.run(from, to, &mut st, &mut out, ctl).is_ok() && st.len() == 1 {
            if out.is_empty() {
                return st.pop();
            }
            // `if (!x) x = …;` before the value (Haxe's inlined functions).
            if matches!(out[..], [Stmt::If(_, _, None)])
                && let (Some(first), Some(v)) = (as_value(&out), st.pop())
            {
                return Some(Expr::Paren(Expr::Comma(vec![first, v.into_bare()]).b()));
            }
        }
        self.restore(saved);
        None
    }

    fn pop(&self, st: &mut Vec<Expr>, at: u32) -> R<Expr> {
        match st.pop() {
            Some(e) => match st.pop_if(|f| matches!(f, Expr::First(_))) {
                Some(Expr::First(f)) => Ok(Expr::Paren(Expr::Comma(vec![*f, e.into_bare()]).b())),
                _ => Ok(e),
            },
            None => fail(at, "the stack is empty"),
        }
    }

    fn pop_n(&self, st: &mut Vec<Expr>, n: u32, at: u32) -> R<Vec<Expr>> {
        let mut v = (0..n).map(|_| self.pop(st, at)).collect::<R<Vec<_>>>()?;
        v.reverse();
        Ok(v)
    }

    /// A jump to `t`: `break` or `continue` of an enclosing loop or switch.
    fn goto(&mut self, t: u32, ctl: &[Ctl]) -> Option<Stmt> {
        let innermost_brk = ctl.last().map(|c| c.id);
        let innermost_loop = ctl.iter().rev().find(|c| c.is_loop).map(|c| c.id);
        for c in ctl.iter().rev() {
            if c.brk == t {
                if Some(c.id) == innermost_brk {
                    return Some(Stmt::Break(None));
                }
                self.labels_used.insert(c.id);
                return Some(Stmt::Break(Some(format!("loop{}", c.id))));
            }
            if c.cont == Some(t) {
                self.conts_used.insert(c.id);
                if Some(c.id) == innermost_loop {
                    return Some(Stmt::Continue(None));
                }
                self.labels_used.insert(c.id);
                return Some(Stmt::Continue(Some(format!("loop{}", c.id))));
            }
        }
        None
    }

    fn new_ctl(&mut self) -> usize {
        self.ctl_ids += 1;
        self.ctl_ids
    }

    fn labelled(&self, id: usize, s: Stmt) -> Stmt {
        if self.labels_used.contains(&id) { Stmt::Label(format!("loop{id}"), Box::new(s)) } else { s }
    }

    fn run(&mut self, from: usize, to: usize, st: &mut Vec<Expr>, out: &mut Vec<Stmt>, ctl: &[Ctl]) -> R<()> {
        let mut i = from;
        while i < to {
            // A `try` starting here.
            if let Some(next) = self.try_at(i, to, st, out, ctl)? {
                i = next;
                continue;
            }
            let x = self.ins[i].clone();
            let at = x.off;
            match x.op {
                // jump
                0x10 => {
                    let t = x.target();
                    if t > at
                        && let Some(next) = self.structure(i, to, out, ctl)?
                    {
                        i = next;
                        continue;
                    }
                    if let Some(s) = self.goto(t, ctl) {
                        if !st.is_empty() {
                            return fail(at, "a break with values on the stack");
                        }
                        out.push(s);
                        i = self.skip_dead(i + 1, to);
                        continue;
                    }
                    if let Some((s, next)) = self.through_finally(i, to, st, ctl)? {
                        out.push(s);
                        i = self.skip_dead(next, to);
                        continue;
                    }
                    return fail(at, format!("a jump to {t} that isn't a statement"));
                }
                _ if x.is_cond() => {
                    i = self.branch(i, to, st, out, ctl)?;
                    continue;
                }
                // `label; …; jump label`: a loop tested where it starts (Haxe).
                0x09 if let Some(k) = self.back_jump(i, to, ctl) => {
                    let id = self.new_ctl();
                    let mut ctl2 = ctl.to_vec();
                    ctl2.push(Ctl { id, brk: self.off(k + 1), cont: Some(at), is_loop: true });
                    let mut body = self.block(i + 1, k, &ctl2)?;
                    // `while (true) { if (!c) break; … }`.
                    let cond = match body.first() {
                        Some(Stmt::If(c, a, None)) if a[..] == [Stmt::Break(None)] => Some(not(c.clone())),
                        _ => None,
                    };
                    let cond = cond.inspect(|_| drop(body.remove(0))).unwrap_or(Expr::Bool(true));
                    out.push(self.labelled(id, Stmt::While(cond, body)));
                    i = k + 1;
                    continue;
                }
                0x1b => {
                    i = self.plain_switch(i, to, st, out, ctl)?;
                    continue;
                }
                // pushwith: `with (obj) { … }`.
                // `function name() {…}` as a value: `newobject 0; pushwith; newfunction; dup;
                // getscopeobject; swap; setproperty name; popscope`.
                0x1c if self.ins.get(i + 1..i + 7).is_some_and(|w| w.iter().map(|y| y.op).eq([0x40, 0x2a, 0x65, 0x2b, 0x61, 0x1d]))
                    && matches!(st.last().map(Expr::bare), Some(Expr::Object(v)) if v.is_empty()) =>
                {
                    self.pop(st, at)?;
                    let make = self.ins[i + 1].clone();
                    self.code(&make, st, out)?;
                    let name = self.prop_name(self.ins[i + 5].u30());
                    if let Some(Expr::Func(f)) = st.last_mut() {
                        f.name = name;
                    }
                    i += 7;
                    continue;
                }
                0x1c => {
                    let obj = self.pop(st, at)?;
                    let end = self.scope_end(i + 1, to)?;
                    self.scopes.push(Expr::WithScope(obj.clone().b()));
                    let body = self.block(i + 1, end, ctl)?;
                    self.scopes.pop();
                    out.push(Stmt::With(obj.into_bare(), body));
                    i = end + 1;
                    continue;
                }
                // `v; dup; setlocal t; set x; getlocal t; kill t`: the assignment is a value.
                _ if x.is_getlocal()
                    && i > from
                    && (self.ins[i - 1].is_setlocal() || matches!(self.ins[i - 1].op, 0x05 | 0x61 | 0x68 | 0x6d))
                    && self.ins.get(i + 1).is_some_and(|y| y.op == 0x08 && y.local() == x.local())
                    && matches!((out.last(), x.local().and_then(|r| self.temps.get(&r))),
                        (Some(Stmt::Expr(Expr::Assign(_, v))), Some(w)) if v.bare() == w.bare()) =>
                {
                    if let Some(Stmt::Expr(e)) = out.pop() {
                        st.push(Expr::Nested(e.b()));
                    }
                }
                // Out of a `catch` with `break` or `continue`: its scopes are popped first.
                0x1d if matches!(self.scopes.last(), Some(Expr::CatchScope(_)))
                    && let Some(j) = (i..to).find(|&k| !matches!(self.ins[k].op, 0x1d | 0x08))
                    && self.ins[j].op == 0x10
                    && let Some(s) = self.goto(self.ins[j].target(), ctl) =>
                {
                    out.push(s);
                    i = self.skip_dead(j + 1, to);
                    continue;
                }
                0x78 => {
                    i = self.filter(i, to, st, ctl)?;
                    continue;
                }
                _ => self.code(&x, st, out)?,
            }
            i += 1;
            if matches!(x.op, 0x47 | 0x48 | 0x03) {
                i = self.skip_dead(i, to);
            }
        }
        Ok(())
    }

    /// The last unconditional jump back to the label at `i` (none for a loop already open).
    fn back_jump(&self, i: usize, to: usize, ctl: &[Ctl]) -> Option<usize> {
        let at = self.ins[i].off;
        if ctl.iter().any(|c| c.cont == Some(at)) {
            return None;
        }
        (i + 1..to).rev().find(|&k| self.ins[k].op == 0x10 && self.ins[k].target() == at)
    }

    /// `<int>; lookupswitch`, the cases' code after it, each ending in a jump past the last
    /// (Haxe): the index after it.
    fn plain_switch(&mut self, i: usize, to: usize, st: &mut Vec<Expr>, out: &mut Vec<Stmt>, ctl: &[Ctl]) -> R<usize> {
        let x = self.ins[i].clone();
        let at = x.off;
        let Args::LookupSwitch { default, cases } = &x.args else { return fail(at, "not a lookupswitch") };
        let target = |d: i32| (at as i64 + d as i64) as u32;
        let dflt = target(*default);
        let cases: Vec<u32> = cases.iter().map(|&c| target(c)).collect();
        let mut starts: Vec<u32> = cases.iter().copied().chain([dflt]).collect();
        starts.sort_unstable();
        starts.dedup();
        if starts.first() != Some(&x.end) {
            return fail(at, "a lookupswitch outside a switch");
        }
        // Where the first case that jumps out goes is the end.
        let mut end = None;
        for s in &starts[1..] {
            let j = self.idx(*s)?;
            if self.ins[j - 1].op == 0x10 && self.ins[j - 1].target() >= *starts.last().unwrap_or(&0) {
                end = Some(self.ins[j - 1].target());
                break;
            }
        }
        let end = end.unwrap_or(self.off(to));
        let ei = self.idx(end)?;
        if ei > to {
            return fail(at, "a lookupswitch whose cases go on past their statement");
        }
        let value = self.pop(st, at)?.into_bare();
        if !st.is_empty() {
            return fail(at, "a switch with values on the stack");
        }
        let id = self.new_ctl();
        let mut ctl2 = ctl.to_vec();
        ctl2.push(Ctl { id, brk: end, cont: None, is_loop: false });
        let mut groups = Vec::new();
        for (k, &s) in starts.iter().enumerate() {
            if s >= end {
                continue;
            }
            let e = starts.get(k + 1).copied().unwrap_or(end).min(end);
            let mut labels: Vec<Option<Expr>> =
                cases.iter().enumerate().filter(|(_, c)| **c == s && s != dflt).map(|(n, _)| Some(Expr::Int(n as i64))).collect();
            if s == dflt {
                labels.push(None);
            }
            let mut body = self.block(self.idx(s)?, self.idx(e)?, &ctl2)?;
            self.tidy(&mut body);
            groups.push((labels, body));
        }
        out.push(self.labelled(id, Stmt::Switch(value, groups)));
        Ok(ei)
    }

    /// `list.(condition)`: `checkfilter`, then a loop adding the nodes for which the condition,
    /// read with the node as a `with` scope, holds to a new XMLList.
    fn filter(&mut self, i: usize, to: usize, st: &mut Vec<Expr>, ctl: &[Ctl]) -> R<usize> {
        let at = self.ins[i].off;
        // `checkfilter; coerce_a; setlocal o; getlex XMLList; ""; construct 1; setlocal res;
        // jump H; label; getlocal o; getlocal idx; nextvalue; dup; setlocal v; dup; setlocal w;
        // pushwith; <condition>; iffalse P; getlocal res; getlocal idx; getlocal v; setproperty;
        // P: popscope; …; H: hasnext2; iftrue; kill o; kill idx; getlocal res; kill res`.
        let op = |k: usize| self.ins.get(k).map_or(0, |x| x.op);
        // (`findpropstrict XMLList; getproperty XMLList` in others' code: one more.)
        let first = i;
        let i = if op(i + 4) == 0x66 { i + 1 } else { i };
        let body = i + 17;
        if first + 7 >= to || op(i + 7) != 0x10 || op(i + 8) != 0x09 || op(i + 11) != 0x23 || op(i + 16) != 0x1c {
            return fail(at, "a filter this decompiler doesn't read");
        }
        let end = self.scope_end(body, to)?;
        let h = self.idx(self.ins[i + 7].target())?;
        let Some(test) = end.checked_sub(5).filter(|&k| k >= body && self.ins[k].is_cond() && self.ins[k].target() == self.ins[end].off) else {
            return fail(at, "a filter without its condition");
        };
        if op(h) != 0x32 || !self.ins.get(h + 4).is_some_and(|x| x.is_getlocal()) || op(h + 5) != 0x08 {
            return fail(at, "a filter without its loop");
        }
        let list = self.pop(st, at)?.into_bare();
        self.scopes.push(Expr::WithScope(Expr::Null.b()));
        let (mut cs, mut stmts) = (Vec::new(), Vec::new());
        self.run(body, test, &mut cs, &mut stmts, ctl)?;
        let x = self.ins[test].clone();
        let cond = not(self.taken(&x, &mut cs)?);
        self.scopes.pop();
        if !cs.is_empty() || !stmts.is_empty() {
            return fail(at, "a filter condition with statements");
        }
        st.push(Expr::Filter(list.b(), cond.b()));
        Ok(h + 6)
    }

    /// Past unreachable code after a `return`, `throw` or `break` (up to the next instruction
    /// something branches to).
    /// `pushbyte k; jump F` to an enclosing `finally`'s code, then the stub its lookupswitch
    /// comes back to: `label; pop; label;` and `getlocal t; kill t; returnvalue` (`return v;`,
    /// `v` stored in `t` before), `returnvoid` (`return;`) or `jump L` (`break`, `continue`).
    /// The statement and the index after the stub.
    fn through_finally(&mut self, i: usize, to: usize, st: &mut Vec<Expr>, ctl: &[Ctl]) -> R<Option<(Stmt, usize)>> {
        let x = self.ins[i].clone();
        if !self.finally_starts.contains(&x.target()) || !matches!(st.last(), Some(Expr::Int(k)) if *k >= 0) {
            return Ok(None);
        }
        let mut p = i + 1;
        while p < to && matches!(self.ins[p].op, 0x09 | 0x29) {
            p += 1;
        }
        let Some(y) = self.ins.get(p).cloned() else { return Ok(None) };
        let s = match y.op {
            0x47 => Stmt::Return(None),
            0x10 => match self.goto(y.target(), ctl) {
                Some(s) => s,
                None => return Ok(None),
            },
            _ if y.is_getlocal() && self.ins.get(p + 1).is_some_and(|z| z.op == 0x08) && self.ins.get(p + 2).is_some_and(|z| z.op == 0x48) => {
                let r = y.local().unwrap_or(0);
                let Some(v) = self.temps.remove(&r) else { return Ok(None) };
                p += 2;
                Stmt::Return(Some(v.into_bare()))
            }
            _ => return Ok(None),
        };
        st.pop();
        if !st.is_empty() {
            return fail(x.off, "a return through a finally with values on the stack");
        }
        Ok(Some((s, p + 1)))
    }

    fn skip_dead(&self, mut i: usize, to: usize) -> usize {
        let targets = self.targets();
        while i < to && !targets.contains(&self.ins[i].off) && self.ins[i].op != 0x09 {
            if self.exceptions.iter().any(|e| e.from == self.ins[i].off || e.target == self.ins[i].off) {
                break;
            }
            i += 1;
        }
        i
    }

    /// Nothing reaches the instruction at `k`.
    fn is_dead(&self, k: usize) -> bool {
        k > 0 && matches!(self.ins[k - 1].op, 0x47 | 0x48 | 0x03 | 0x10) && !self.targets().contains(&self.ins[k].off)
    }

    fn targets(&self) -> HashSet<u32> {
        let mut t = HashSet::new();
        for x in &self.ins {
            if x.is_branch() {
                t.insert(x.target());
            }
            if let Args::LookupSwitch { default, cases } = &x.args {
                t.insert((x.off as i64 + *default as i64) as u32);
                for c in cases {
                    t.insert((x.off as i64 + *c as i64) as u32);
                }
            }
        }
        t
    }

    /// The `popscope` that ends a scope pushed just before `from`.
    fn scope_end(&self, from: usize, to: usize) -> R<usize> {
        let mut depth = 0;
        // A nested handler first pushes the scopes around it again, which nothing pops.
        let mut restoring = false;
        for k in from..to {
            if self.exceptions.iter().any(|e| e.target == self.ins[k].off) {
                restoring = true;
            }
            if restoring {
                restoring = self.ins[k].op != 0x5a;
                continue;
            }
            match self.ins[k].op {
                0x30 | 0x1c => depth += 1,
                0x1d => {
                    if depth == 0 {
                        return Ok(k);
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        fail(self.off(from), "a scope that isn't popped")
    }

    // --------------------------------------------------------------------------------------
    // Loops and switch

    /// A forward `jump` at `i` that starts a loop or a `switch`: the index after it.
    fn structure(&mut self, i: usize, to: usize, out: &mut Vec<Stmt>, ctl: &[Ctl]) -> R<Option<usize>> {
        let t = self.ins[i].target();
        let ti = self.idx(t)?;
        if ti > to {
            return Ok(None);
        }
        let Some(lab) = self.ins.get(i + 1).filter(|x| x.op == 0x09) else { return Ok(None) };
        let lb = lab.off;
        // switch: a lookupswitch past `t` with `lb` among its targets.
        if let Some(sw) = (ti..to).find(|&k| self.ins[k].op == 0x1b) {
            let x = &self.ins[sw];
            if let Args::LookupSwitch { default, cases } = &x.args {
                let tg: Vec<u32> = std::iter::once(*default).chain(cases.iter().copied()).map(|d| (x.off as i64 + d as i64) as u32).collect();
                if tg.contains(&lb) && !(ti..sw).any(|k| self.ins[k].is_cond() && self.ins[k].target() == lb) {
                    return self.switch(i, ti, sw, out, ctl).map(Some);
                }
            }
        }
        if t == lab.end {
            // do … while: the last conditional branch back to the label.
            let Some(k) = (i + 2..to).rev().find(|&k| self.ins[k].is_branch() && self.ins[k].target() == lb) else { return Ok(None) };
            let id = self.new_ctl();
            let brk = self.off(k + 1);
            // `continue` goes to the condition: known for `while (true)`, else where the last
            // forward jump goes, tried when the body doesn't read without it.
            let cont = if self.ins[k].op == 0x10 {
                Some(self.off(k))
            } else {
                (i + 2..k).filter(|&q| self.ins[q].op == 0x10).map(|q| self.ins[q].target()).filter(|&x| x > lb && x < self.off(k)).max()
            };
            let first = if self.ins[k].op == 0x10 { cont } else { None };
            let saved = self.save();
            let (body, cond) = match self.do_while(i + 2, k, Ctl { id, brk, cont: first, is_loop: true }, ctl) {
                Err(e) if first != cont => {
                    self.restore(saved);
                    self.do_while(i + 2, k, Ctl { id, brk, cont, is_loop: true }, ctl).map_err(|_| e)?
                }
                r => r?,
            };
            out.push(self.labelled(id, Stmt::DoWhile(body, cond)));
            return Ok(Some(k + 1));
        }
        // while / for: the condition at `t` branches back to the label.
        let Some(k) = (ti..to).find(|&k| self.ins[k].is_branch() && self.ins[k].target() == lb) else { return Ok(None) };
        let id = self.new_ctl();
        let brk = self.off(k + 1);
        // for … in / for each … in: `hasnext2 obj, index; iftrue`.
        if k == ti + 1 && self.ins[ti].op == 0x32 {
            let objreg = self.ins[ti].u30();
            let obj = self.temps.get(&objreg).cloned().ok_or_else(|| format!("at {t}: a for-in over an unknown object"))?;
            let mut ctl2 = ctl.to_vec();
            ctl2.push(Ctl { id, brk, cont: Some(t), is_loop: true });
            let mut body = self.block(i + 2, ti, &ctl2)?;
            // `x = (v = next).f()` → `v = next; x = v.f()`.
            self.tidy(&mut body);
            // Its variable may be set inside the first statement (`(a = next as T).f()`).
            let next = match body.first_mut() {
                Some(Stmt::Expr(e) | Stmt::If(e, ..) | Stmt::Return(Some(e)) | Stmt::Switch(e, _)) => take_next(e),
                _ => None,
            };
            if let Some(a) = next {
                body.insert(0, Stmt::Expr(a));
            }
            let (each, target) = match body.first() {
                Some(Stmt::Expr(Expr::Assign(target, v))) if matches!(v.bare(), Expr::ForKey | Expr::ForValue) => {
                    (matches!(v.bare(), Expr::ForValue), target.as_ref().clone().into_bare())
                }
                // The key or value used as it comes (Haxe): a variable of our own, unless it
                // isn't in the first statement.
                Some(Stmt::Expr(e)) => {
                    let name = Expr::Name(format!("item{lb}"));
                    let Some(each) = name_next(e) else { return fail(t, "a for-in whose body doesn't start with its variable") };
                    let slot = Slot::Reg(0x1_0000 + lb);
                    self.locals.insert(slot, Local { name: format!("item{lb}"), ..Default::default() });
                    let mut first = e.clone();
                    replace_next(&mut first, &name);
                    body[0] = Stmt::Expr(first);
                    body.insert(0, Stmt::Break(None));
                    (each, name)
                }
                _ => return fail(t, "a for-in whose body doesn't start with its variable"),
            };
            body.remove(0);
            out.push(self.labelled(id, Stmt::ForIn(each, target, obj.into_bare(), body)));
            return Ok(Some(k + 1));
        }
        // A `for` loop's step: a statement before the condition that `continue` jumps to.
        let step_at = (i + 2..ti)
            .filter(|&j| self.ins[j].op == 0x10 && self.ins[j].target() > self.ins[j].off && self.ins[j].target() < t)
            .map(|j| self.ins[j].target())
            .filter(|&x| {
                self.idx(x).is_ok_and(|xi| (xi..ti).all(|q| !self.ins[q].is_branch() && !matches!(self.ins[q].op, 0x09 | 0x1d)))
                    && !(i + 2..ti).any(|q| self.ins[q].is_branch() && self.ins[q].target() > x && self.ins[q].target() < t)
            })
            .min();
        let mut ctl2 = ctl.to_vec();
        ctl2.push(Ctl { id, brk, cont: Some(step_at.unwrap_or(t)), is_loop: true });
        let mut body_end = match step_at {
            Some(x) => self.idx(x)?,
            None => ti,
        };
        let saved = self.save();
        let mut step_at = step_at;
        let body = match self.block(i + 2, body_end, &ctl2) {
            Ok(b) => b,
            // The jump was something else (a conditional expression's first arm ending at
            // the loop's last statement): a loop without a step.
            Err(e) if step_at.is_some() => {
                self.restore(saved);
                step_at = None;
                body_end = ti;
                ctl2.last_mut().into_iter().for_each(|c| c.cont = Some(t));
                self.block(i + 2, body_end, &ctl2).map_err(|_| e)?
            }
            Err(e) => return Err(e),
        };
        let step = match step_at {
            Some(_) => {
                let mut s = self.block(body_end, ti, &ctl2)?;
                self.tidy(&mut s);
                if s.len() == 1 {
                    s.pop()
                } else {
                    // `i++, j += 2`: the compiler writes each as a statement of its own.
                    let mut v = Vec::new();
                    for x in s {
                        match x {
                            Stmt::Expr(e) => v.push(e),
                            _ => return fail(self.off(body_end), "a for loop step with a statement that isn't an expression"),
                        }
                    }
                    Some(Stmt::Expr(Expr::Comma(v)))
                }
            }
            None => None,
        };
        let mut st = Vec::new();
        let mut pre = Vec::new();
        self.run(ti, k, &mut st, &mut pre, ctl)?;
        if !pre.is_empty() {
            return fail(t, "a loop condition with statements");
        }
        let cond = self.loop_cond(k, &mut st)?;
        let s = match step {
            Some(s) => Stmt::For(None, Some(cond), Some(Box::new(s)), body),
            None => {
                let has_cont = self.conts_used.contains(&id);
                Stmt::While(cond, body).with_cont(has_cont)
            }
        };
        out.push(self.labelled(id, s));
        Ok(Some(k + 1))
    }

    /// A `do … while`'s body from `from` and its condition, which the branch at `k` ends.
    fn do_while(&mut self, from: usize, k: usize, own: Ctl, ctl: &[Ctl]) -> R<(Vec<Stmt>, Expr)> {
        let mut ctl2 = ctl.to_vec();
        ctl2.push(own);
        let mut st = Vec::new();
        let mut body = Vec::new();
        self.run(from, k, &mut st, &mut body, &ctl2)?;
        let cond = self.loop_cond(k, &mut st)?;
        if !st.is_empty() {
            return fail(self.off(k), "a value left in a do-while");
        }
        Ok((body, cond))
    }

    /// The condition under which the loop branch at `k` goes back.
    fn loop_cond(&mut self, k: usize, st: &mut Vec<Expr>) -> R<Expr> {
        let x = self.ins[k].clone();
        if x.op == 0x10 {
            return Ok(Expr::Bool(true));
        }
        self.taken(&x, st)
    }

    /// The `switch` whose case code is `ins[i+1..ti]` and whose dispatch is `ins[ti..=sw]`.
    fn switch(&mut self, i: usize, ti: usize, sw: usize, out: &mut Vec<Stmt>, ctl: &[Ctl]) -> R<usize> {
        // The value: `<expr>; setlocal t`.
        let Some(set) = (ti..sw).find(|&k| self.ins[k].is_setlocal() && self.ins[k].local().is_some_and(|r| self.temp_regs.contains(&r))) else {
            return fail(self.off(ti), "a switch without its value");
        };
        let treg = self.ins[set].local().unwrap_or(0);
        let value = self.value(ti, set, ctl).ok_or_else(|| format!("at {}: a switch value with statements", self.off(ti)))?;
        // Each case: `<value>; getlocal t; ifstrictne next; push index; jump end`.
        let mut labels: Vec<(i64, Expr)> = Vec::new();
        let mut default_index: Option<i64> = None;
        let mut p = set + 1;
        while p < sw {
            let x = &self.ins[p];
            if x.op == 0x10 {
                p = self.idx(x.target())?;
                continue;
            }
            if x.op == 0x08 {
                p += 1;
                continue;
            }
            // The default's index after `if (false)` (Flex's compiler), then on its own.
            if x.op == 0x27 && self.ins.get(p + 1).is_some_and(|y| y.op == 0x12) {
                p = self.idx(self.ins[p + 1].target())?;
                continue;
            }
            // A pushed index that isn't a case's value (`<value>; getlocal t; ifstrictne`).
            let is_case_value =
                self.ins.get(p + 1).is_some_and(|y| y.is_getlocal() && y.local() == Some(treg)) && self.ins.get(p + 2).is_some_and(|y| y.op == 0x1a);
            if !is_case_value && let Some(n) = x.is_push_int().or(self.int_const(x)) {
                default_index = Some(n);
                p += 1;
                // `jump end` or straight to `kill`.
                continue;
            }
            let Some(g) = (p..sw)
                .find(|&q| self.ins[q].is_getlocal() && self.ins[q].local() == Some(treg) && self.ins.get(q + 1).is_some_and(|y| y.op == 0x1a))
            else {
                return fail(x.off, "a switch case this decompiler doesn't read");
            };
            let case = self.value(p, g, ctl).ok_or_else(|| format!("at {}: a case label with statements", self.off(p)))?;
            let ne = &self.ins[g + 1];
            let next = self.idx(ne.target())?;
            let idx_ins = &self.ins[g + 2];
            let n = idx_ins.is_push_int().or(self.int_const(idx_ins)).ok_or_else(|| format!("at {}: a case without its index", idx_ins.off))?;
            labels.push((n, case.into_bare()));
            p = next;
        }
        let x = self.ins[sw].clone();
        let Args::LookupSwitch { default, cases } = &x.args else { unreachable!() };
        let target = |d: i32| (x.off as i64 + d as i64) as u32;
        let dflt = target(*default);
        let case_t: Vec<u32> = cases.iter().map(|&c| target(c)).collect();
        let end = self.off(sw + 1);
        // Case code starts, in order, each with its labels.
        let mut starts: Vec<u32> = case_t.clone();
        starts.push(dflt);
        starts.retain(|&s| s >= self.ins[i + 1].off && s < self.off(ti));
        starts.sort_unstable();
        starts.dedup();
        let id = self.new_ctl();
        let mut ctl2 = ctl.to_vec();
        ctl2.push(Ctl { id, brk: end, cont: None, is_loop: false });
        let mut groups = Vec::new();
        for (k, &s) in starts.iter().enumerate() {
            let e = starts.get(k + 1).copied().unwrap_or(self.off(ti));
            let mut ls: Vec<Option<Expr>> = Vec::new();
            for (n, l) in &labels {
                if case_t.get(*n as usize) == Some(&s) {
                    ls.push(Some(l.clone()));
                }
            }
            let is_default = default_index.and_then(|d| case_t.get(d as usize)).copied().unwrap_or(dflt) == s;
            if is_default {
                ls.push(None);
            }
            let mut body = self.block(self.idx(s)?, self.idx(e)?, &ctl2)?;
            self.tidy(&mut body);
            // The compiler ends the last case with a jump of its own (a `break` written there
            // is a second one).
            let to_end = |k: usize| self.ins.get(k).is_some_and(|x| x.op == 0x10 && x.target() == end);
            if k + 1 == starts.len() && to_end(ti - 1) && !(ti >= 2 && to_end(ti - 2)) && body.last() == Some(&Stmt::Break(None)) {
                body.pop();
            }
            // The compiler's own default: nothing, last.
            if is_default && ls.len() == 1 && k + 1 == starts.len() && body.is_empty() {
                continue;
            }
            groups.push((ls, body));
        }
        out.push(self.labelled(id, Stmt::Switch(value.into_bare(), groups)));
        Ok(sw + 1)
    }

    fn int_const(&self, x: &Ins) -> Option<i64> {
        if x.op == 0x2d {
            return self.cx.abc.cpool.ints.get(x.u30().checked_sub(1)? as usize).map(|&v| v as i64);
        }
        None
    }

    // --------------------------------------------------------------------------------------
    // Branches

    /// The condition under which the branch `x` is taken (its operands popped).
    fn taken(&mut self, x: &Ins, st: &mut Vec<Expr>) -> R<Expr> {
        let at = x.off;
        if matches!(x.op, 0x11 | 0x12) {
            let v = self.pop(st, at)?.into_bare();
            return Ok(if x.op == 0x11 { v } else { not(v) });
        }
        let b = self.pop(st, at)?.into_bare();
        let a = self.pop(st, at)?.into_bare();
        let bin = |op| Expr::Bin(op, a.clone().b(), b.clone().b());
        Ok(match x.op {
            0x13 => bin("=="),
            0x14 => bin("!="),
            0x15 => bin("<"),
            0x16 => bin("<="),
            0x17 => bin(">"),
            0x18 => bin(">="),
            0x19 => bin("==="),
            0x1a => bin("!=="),
            0x0c => Expr::Unary("!", bin("<").b()),
            0x0d => Expr::Unary("!", bin("<=").b()),
            0x0e => Expr::Unary("!", bin(">").b()),
            0x0f => Expr::Unary("!", bin(">=").b()),
            _ => return fail(at, "not a branch"),
        })
    }

    /// A forward conditional branch at `i`: `&&`/`||`, a conditional expression, an `if`.
    fn branch(&mut self, i: usize, to: usize, st: &mut Vec<Expr>, out: &mut Vec<Stmt>, ctl: &[Ctl]) -> R<usize> {
        let x = self.ins[i].clone();
        let t = x.target();
        if t <= x.off {
            return fail(x.off, "a branch back that isn't a loop");
        }
        let ti = self.idx(t)?;
        // `a; dup; iffalse L; pop; b; L:`  →  `a && b` (iftrue: `||`).
        // (Other compilers convert the copy: `a; dup; convert_b; iffalse L; pop; b; L:`.)
        let copied = i > 0 && (self.ins[i - 1].op == 0x2a || i > 1 && self.ins[i - 1].op == 0x76 && self.ins[i - 2].op == 0x2a);
        if matches!(x.op, 0x11 | 0x12) && copied && self.ins.get(i + 1).is_some_and(|y| y.op == 0x29) {
            self.pop(st, x.off)?;
            let a = self.pop(st, x.off)?;
            let Some(b) = self.value(i + 2, ti, ctl) else { return fail(x.off, "the right side of && or || isn't a value") };
            st.push(Expr::Bin(if x.op == 0x12 { "&&" } else { "||" }, a.into_bare().b(), b.into_bare().b()));
            return Ok(ti);
        }
        let taken = self.taken(&x, st)?;
        let cond = not(taken);
        // `false; c; iffalse L; pop; b; L:`  →  `c && b`; with `true` and iftrue `c || b` (Haxe).
        if let Some(Expr::Bool(known)) = st.last().map(|e| e.bare().clone())
            && self.ins.get(i + 1).is_some_and(|y| y.op == 0x29)
            && ti <= to
        {
            let Some(b) = self.value(i + 2, ti, ctl) else { return fail(x.off, "the right side of && or || isn't a value") };
            st.pop();
            let (op, a) = if known { ("||", not(cond)) } else { ("&&", cond) };
            st.push(Expr::Bin(op, a.b(), b.into_bare().b()));
            return Ok(ti);
        }
        if ti > to {
            // A branch out of the region: `if (c) break;` written as one instruction.
            if let Some(s) = self.goto(t, ctl) {
                out.push(Stmt::If(not(cond), vec![s], None));
                return Ok(i + 1);
            }
            return fail(x.off, "a branch out of its statement");
        }
        // `then` ends with a forward jump: an `else`, or a conditional expression.
        let last = ti.checked_sub(1).map(|k| self.ins[k].clone());
        // (With a branch inside to `t` the jump is a `break` or `continue` ending `then`.)
        let inner = (i + 1..ti.saturating_sub(1)).any(|q| self.ins[q].is_branch() && self.ins[q].target() == t);
        if let Some(j) = last.filter(|j| j.op == 0x10 && ti > i + 1 && j.target() >= t && !inner) {
            let e = j.target();
            let ei = match self.idx(e) {
                Ok(k) => k,
                // An unreachable jump (`then` returns), which mergers leave with a target that
                // isn't right any more: where `else` ends makes no difference.
                Err(_) if self.is_dead(ti - 1) => to,
                Err(x) => return Err(x),
            };
            // `if (c) { … } else { }`.
            if e == t {
                if st.is_empty() && !ctl.iter().any(|c| c.brk == t || c.cont == Some(t)) {
                    let then = self.block(i + 1, ti - 1, ctl)?;
                    out.push(Stmt::If(cond, then, Some(Vec::new())));
                    return Ok(ti);
                }
            } else if ei <= to {
                let saved = self.save();
                if let Some(a) = self.value(i + 1, ti - 1, ctl)
                    && let Some(b) = self.value(ti, ei, ctl)
                {
                    // A comparison folded into the branch was written in parentheses.
                    let cond = if matches!(x.op, 0x11 | 0x12) { cond } else { Expr::Paren(cond.b()) };
                    st.push(Expr::Cond(cond.b(), a.into_bare().b(), b.into_bare().b()));
                    return Ok(ei);
                }
                self.restore(saved);
                // `c ? value : throw …` (Haxe).
                if st.is_empty() && matches!(self.ins[ei - 1].op, 0x47 | 0x48 | 0x03) {
                    let saved = self.save();
                    if let Some(a) = self.value(i + 1, ti - 1, ctl) {
                        let els = self.block(ti, ei, ctl)?;
                        out.push(Stmt::If(not(cond), els, None));
                        st.push(a);
                        return Ok(ei);
                    }
                    self.restore(saved);
                }
                if st.is_empty() {
                    let then = self.block(i + 1, ti - 1, ctl)?;
                    let els = self.block(ti, ei, ctl)?;
                    out.push(Stmt::If(cond, then, Some(els)));
                    return Ok(ei);
                }
            }
        }
        let then = self.block(i + 1, ti, ctl)?;
        if !st.is_empty() {
            // Inside an expression: before the value that comes next (Haxe's inlined functions).
            let Some(first) = as_value(&[Stmt::If(cond, then, None)]) else { return fail(x.off, "an if with values on the stack") };
            st.push(Expr::First(first.b()));
            return Ok(ti);
        }
        out.push(Stmt::If(cond, then, None));
        Ok(ti)
    }

    // --------------------------------------------------------------------------------------
    // try

    /// A `try` whose range starts at `i`: the index after it.
    fn try_at(&mut self, i: usize, to: usize, st: &mut [Expr], out: &mut Vec<Stmt>, ctl: &[Ctl]) -> R<Option<usize>> {
        let off = self.ins[i].off;
        if self.tries_done.contains(&off) {
            return Ok(None);
        }
        let ex: Vec<Exception> = self.exceptions.iter().filter(|e| e.from == off).cloned().collect();
        if ex.is_empty() {
            return Ok(None);
        }
        if !st.is_empty() {
            return fail(off, "a try with values on the stack");
        }
        self.tries_done.insert(off);
        // The innermost range's handlers are the catch clauses (a `finally` adds an outer one).
        let inner_to = ex.iter().map(|e| e.to).min().unwrap_or(off);
        let catches: Vec<_> = ex.iter().filter(|e| e.to == inner_to).cloned().collect();
        let outer: Vec<_> = ex.iter().filter(|e| e.to != inner_to).cloned().collect();
        let body_end = self.idx(inner_to)?;
        // Where the finally's code starts (its handler's `jump`), for returns through it.
        let fin_start = outer.first().and_then(|fx| {
            let fi = self.idx(fx.target).ok()?;
            let sw = (fi..to).find(|&k| self.ins[k].op == 0x1b)?;
            let jf = (fi..sw).find(|&k| self.ins[k].op == 0x10)?;
            Some(self.ins[jf].target())
        });
        self.finally_starts.extend(fin_start);
        let body = self.block(i, body_end, ctl);
        let body = match body {
            Ok(b) => b,
            Err(e) => {
                if fin_start.is_some() {
                    self.finally_starts.pop();
                }
                return Err(e);
            }
        };
        // `jump end` after the body.
        let jx = self.ins.get(body_end).cloned().ok_or_else(|| format!("at {inner_to}: a try body at the end of the code"))?;
        if jx.op != 0x10 {
            return fail(inner_to, "a try body that doesn't jump past its handlers");
        }
        let mut end = jx.target();
        let mut targets: Vec<u32> = catches.iter().map(|e| e.target).collect();
        targets.sort_unstable();
        let finally = outer.first().cloned();
        let has_finally = finally.is_some();
        let mut clauses = Vec::new();
        for (k, e) in catches.iter().enumerate() {
            let hi = self.idx(e.target)?;
            let next = targets.get(k + 1).copied().unwrap_or(end);
            let ni = self.idx(next)?;
            let name = if e.var_name == 0 { String::new() } else { self.cx.qname_parts(e.var_name).1 };
            let ty = self.cx.type_name(e.exc_type);
            // The handler's start: `getlocal0; pushscope; [getlocal r; pushscope]…; newcatch n;
            // dup; setlocal r; dup; pushscope; swap; setslot 1` (without a variable a `finally`'s
            // rethrow: `…; newcatch n; dup; setlocal r; pushscope; throw`).
            let mut p = hi;
            let skip = |p: &mut usize, op: u8| {
                if self.ins.get(*p).is_some_and(|x| x.op == op) {
                    *p += 1;
                    true
                } else {
                    false
                }
            };
            skip(&mut p, 0xd0);
            skip(&mut p, 0x30);
            // The activation, and the catch scopes (or `with` objects) around this one.
            while self.ins.get(p).is_some_and(|x| x.is_getlocal()) && self.ins.get(p + 1).is_some_and(|x| x.op == 0x30) {
                p += 2;
            }
            if e.var_name == 0 && !has_finally && self.ins.get(p).is_some_and(|x| x.op != 0x5a) {
                // The error only on the stack (Haxe): given a name of our own.
                let name = format!("error{}", e.target);
                let (mut st, mut cb) = (vec![Expr::Name(name.clone())], Vec::new());
                self.run(p, ni, &mut st, &mut cb, ctl)?;
                if !st.is_empty() {
                    return fail(e.target, "a catch that leaves its error on the stack");
                }
                self.tidy(&mut cb);
                clauses.push((name, ty, cb));
                continue;
            }
            if !skip(&mut p, 0x5a) {
                return fail(e.target, "a catch without newcatch");
            }
            if has_finally && e.var_name == 0 {
                // The rethrowing handler a `finally` without catch clauses has.
                continue;
            }
            for op in [0x2a, 0x63, 0x2a, 0x30, 0x2b, 0x6d] {
                let ok = match op {
                    0x63 => {
                        let r = self.ins.get(p).is_some_and(|x| x.is_setlocal());
                        if r {
                            p += 1;
                        }
                        r
                    }
                    op => skip(&mut p, op),
                };
                if !ok {
                    return fail(e.target, "a catch clause this decompiler doesn't read");
                }
            }
            // It ends with `popscope; kill r` (others before them are a `break`'s).
            let ends = ni >= p + 2 && self.ins[ni - 1].op == 0x08 && self.ins[ni - 2].op == 0x1d;
            let close = if ends { ni - 2 } else { self.scope_end(p, ni)? };
            self.scopes.push(Expr::CatchScope(name.clone()));
            let mut cb = self.block(p, close, ctl)?;
            self.scopes.pop();
            self.tidy(&mut cb);
            clauses.push((name, ty, cb));
        }
        let mut fin = None;
        if let Some(fx) = finally {
            // `pushbyte -1; jump F` (normal path) … at F the finally code, ending in a
            // lookupswitch whose default goes on after the try.
            let fi = self.idx(fx.target)?;
            let Some(sw) = (fi..to).find(|&k| self.ins[k].op == 0x1b) else { return fail(fx.target, "a finally without its lookupswitch") };
            // Its code starts where the handler's `jump` goes.
            let Some(jf) = (fi..sw).find(|&k| self.ins[k].op == 0x10) else { return fail(fx.target, "a finally handler without its jump") };
            let fstart = self.idx(self.ins[jf].target())?;
            let mut fb = self.block(fstart, sw, ctl)?;
            self.tidy(&mut fb);
            fin = Some(fb);
            let x = &self.ins[sw];
            if let Args::LookupSwitch { default, .. } = x.args {
                end = (x.off as i64 + default as i64) as u32;
            }
            self.tries_done.insert(fx.from);
        }
        if fin_start.is_some() {
            self.finally_starts.pop();
        }
        out.push(Stmt::Try(body, clauses, fin));
        Ok(Some(self.idx(end)?))
    }

    // --------------------------------------------------------------------------------------
    // Instructions

    fn mn(&self, i: u32) -> Option<&'a Multiname> {
        self.cx.abc.cpool.multiname(i)
    }

    /// A property name as written after `.`: plain, `ns::name`, `@name`; `None` for runtime names.
    fn prop_name(&self, i: u32) -> Option<String> {
        let (attr, text) = match self.mn(i)? {
            Multiname::QName { attr, ns, name } => {
                let n = if *name == 0 { "*".into() } else { self.cx.name(*name) };
                let text = match self.cx.access(*ns) {
                    super::Access::Named(ns) => format!("{ns}::{n}"),
                    _ => n,
                };
                (*attr, text)
            }
            Multiname::Multiname { attr, name, .. } => (*attr, if *name == 0 { "*".into() } else { self.cx.name(*name) }),
            Multiname::RTQName { .. } | Multiname::RTQNameL { .. } | Multiname::MultinameL { .. } => return None,
            Multiname::TypeName { .. } => (false, self.cx.type_name(i)),
        };
        Some(if attr { format!("@{text}") } else { text })
    }

    /// A name read as a variable (`getlex`, `findpropstrict`): imported if it is a definition in
    /// another package.
    fn lex_name(&self, i: u32) -> String {
        if let Some(Multiname::QName { ns, .. }) = self.mn(i)
            && let Some(n) = self.cx.abc.cpool.namespace(*ns)
            && matches!(n.kind, kind::PACKAGE_NS | kind::NAMESPACE)
            && let (pkg, name) = self.cx.qname_parts(i)
            && (n.kind == kind::PACKAGE_NS || !pkg.is_empty())
        {
            let written = self.cx.import(&pkg, &name);
            // The class's own member of that name would be found first.
            return if self.members.contains(&name) && !pkg.is_empty() && !pkg.contains(':') { format!("{pkg}.{name}") } else { written };
        }
        if let Some(Multiname::Multiname { attr: false, ns_set, .. }) = self.mn(i)
            && let Some(name) = self.prop_name(i).filter(|n| !self.members.contains(n))
        {
            return self.cx.import_from_set(*ns_set, &name);
        }
        self.prop_name(i).unwrap_or_default()
    }

    /// `obj.name` for a multiname and its runtime parts.
    fn member(&mut self, obj: Expr, i: u32, rt: Rt) -> Expr {
        if let Some(ns) = rt.ns {
            let ns = Printer.expr(ns.bare(), 0);
            let name = match rt.idx {
                Some(ix) => format!("{ns}::[{}]", Printer.expr(ix.bare(), 0)),
                None => {
                    let n = match self.mn(i) {
                        Some(Multiname::RTQName { name, .. }) => self.cx.name(*name),
                        _ => self.prop_name(i).unwrap_or_default(),
                    };
                    format!("{ns}::{n}")
                }
            };
            return match obj.into_bare() {
                Expr::Find(_) | Expr::Global | Expr::WithScope(_) => Expr::Name(name),
                o => Expr::Member(o.b(), name),
            };
        }
        if let Some(r) = rt.idx {
            return Expr::Index(obj.into_bare().b(), r.into_bare().b());
        }
        let name = self.prop_name(i).unwrap_or_default();
        // `ns::x` is an own member `x` (its namespace is opened with `use namespace`).
        let plain = name.rsplit_once("::").map_or(name.as_str(), |(_, b)| b).to_string();
        match obj.into_bare() {
            // A static member under a local of the same name.
            Expr::Find(_) if self.kind != Kind::ClassInit && self.act_slots.is_empty() && self.shadowed(&name) && self.is_static(&name) => {
                Expr::Name(format!("{}.{name}", self.static_class.as_deref().unwrap_or_default()))
            }
            Expr::Find(f) if f == name || f == self.lex_name(i) => Expr::Name(self.lex_name(i)),
            Expr::Find(_) => Expr::Name(name),
            Expr::This if self.members.contains(&plain) && !self.shadowed(&plain) => Expr::Name(name),
            Expr::Name(c) if Some(&c) == self.static_class.as_ref() && self.members.contains(&plain) && !self.shadowed(&plain) => Expr::Name(name),
            Expr::Global => Expr::Name(name),
            Expr::WithScope(_) => Expr::Name(name),
            // A name only the running movie knows.
            o if name != "*" && !name.contains("::") && !name.starts_with('@') && name != "to" && !super::ast::is_ident(&name) => {
                Expr::Index(o.b(), Expr::Str(name).b())
            }
            o => Expr::Member(o.b(), name),
        }
    }

    fn is_static(&self, name: &str) -> bool {
        let class = self.static_class.as_ref().and_then(|c| self.class_slots(c));
        class.is_some_and(|c| c.iter().any(|t| self.cx.trait_name(t).0 == name))
    }

    fn shadowed(&self, name: &str) -> bool {
        self.param_names.values().any(|n| n == name) || self.locals.values().any(|l| l.name == name) || self.reg_names.values().any(|n| n == name)
    }

    /// A multiname's runtime parts popped: the index of `obj[i]`, a namespace (`obj.ns::name`).
    fn runtime(&self, i: u32, st: &mut Vec<Expr>, at: u32) -> R<Rt> {
        match self.mn(i) {
            Some(Multiname::MultinameL { .. }) => Ok(Rt { idx: Some(self.pop(st, at)?), ns: None }),
            Some(Multiname::RTQNameL { .. }) => {
                let n = self.pop(st, at)?;
                let ns = self.pop(st, at)?;
                Ok(Rt { idx: Some(n), ns: Some(ns) })
            }
            Some(Multiname::RTQName { .. }) => Ok(Rt { idx: None, ns: Some(self.pop(st, at)?) }),
            _ => Ok(Rt::default()),
        }
    }

    fn args(&mut self, st: &mut Vec<Expr>, n: u32, at: u32) -> R<Vec<Expr>> {
        Ok(self.pop_n(st, n, at)?.into_iter().map(Expr::into_bare).collect())
    }

    /// A value stored into a local, a property, a slot.
    fn store(&mut self, target: Expr, v: Expr, st: &mut Vec<Expr>, out: &mut Vec<Stmt>) {
        let bare = v.bare().clone();
        // `v; dup; dup; setlocal r` with nothing under it: `r = v;` and reads of `r` after it
        // (the compiler's peephole turns `setlocal r; getlocal r` into `dup; setlocal r`).
        let copies = st.iter().rev().take_while(|l| l.bare() == &bare).count();
        if copies >= 2 && copies == st.len() && matches!(target.bare(), Expr::Name(n) if self.is_local_name(n)) {
            st.clear();
            out.push(Stmt::Expr(Expr::Assign(target.clone().b(), v.b())));
            st.extend(std::iter::repeat_n(target, copies));
            return;
        }
        // `v; dup; set`: the assignment is the value left.
        if st.last().is_some_and(|l| l.bare() == &bare) {
            st.pop();
            match &bare {
                Expr::Step(x, inc) if same_place(x, &target) => st.push(Expr::PreInc(target.b(), *inc)),
                _ => st.push(Expr::Assign(target.b(), v.b())),
            }
            return;
        }
        // `x; dup; increment; set x`: `x++` as a value.
        if let Expr::Step(x, inc) = &bare
            && same_place(x, &target)
            && st.last().is_some_and(|l| same_place(l.bare(), &target))
        {
            st.pop();
            st.push(Expr::PostInc(target.b(), *inc));
            return;
        }
        out.push(Stmt::Expr(Expr::Assign(target.b(), v.b())));
    }

    fn code(&mut self, x: &Ins, st: &mut Vec<Expr>, out: &mut Vec<Stmt>) -> R<()> {
        let at = x.off;
        let cp = &self.cx.abc.cpool;
        macro_rules! un {
            ($op:expr) => {{
                let a = self.pop(st, at)?.into_bare();
                st.push(Expr::Unary($op, a.b()));
            }};
        }
        macro_rules! bin {
            ($op:expr) => {{
                let b = self.pop(st, at)?.into_bare();
                let a = self.pop(st, at)?.into_bare();
                st.push(Expr::Bin($op, a.b(), b.b()));
            }};
        }
        macro_rules! conv {
            ($ty:expr) => {{
                let a = self.pop(st, at)?;
                st.push(Expr::Conv(a.into_bare().b(), $ty.into()));
            }};
        }
        match x.op {
            0x02 | 0x09 | 0x01 | 0xef | 0xf0 | 0xf1 | 0xf2 | 0xf3 => {}
            0x08 => {
                self.temps.remove(&x.u30());
            }
            0x07 => {
                let v = self.pop(st, at)?.into_bare();
                out.push(Stmt::DefaultXmlNs(v));
            }
            0x06 => {
                let uri = self.cx.string(x.u30());
                out.push(Stmt::DefaultXmlNs(Expr::Str(uri)));
            }
            0x03 => {
                let v = self.pop(st, at)?.into_bare();
                out.push(Stmt::Throw(v));
            }
            0x04 => {
                let rt = self.runtime(x.u30(), st, at)?;
                self.pop(st, at)?;
                let n = self.prop_name(x.u30()).unwrap_or_default();
                st.push(match rt.idx {
                    Some(r) => Expr::Index(Expr::Name("super".into()).b(), r.b()),
                    None => Expr::Super(n),
                });
            }
            0x05 => {
                let v = self.pop(st, at)?;
                let rt = self.runtime(x.u30(), st, at)?;
                self.pop(st, at)?;
                let n = self.prop_name(x.u30()).unwrap_or_default();
                let t = match rt.idx {
                    Some(r) => Expr::Index(Expr::Name("super".into()).b(), r.b()),
                    None => Expr::Super(n),
                };
                self.store(t, v, st, out);
            }
            0x1d => {
                self.scopes.pop();
            }
            0x30 => {
                let v = self.pop(st, at)?;
                self.scopes.push(v);
            }
            0x1e | 0x23 => {
                let _idx = self.pop(st, at)?;
                let _obj = self.pop(st, at)?;
                st.push(if x.op == 0x1e { Expr::ForKey } else { Expr::ForValue });
            }
            0x20 => st.push(Expr::Null),
            0x21 => st.push(Expr::Undefined),
            0x24 | 0x25 => st.push(Expr::Int(x.is_push_int().unwrap_or(0))),
            0x26 => st.push(Expr::Bool(true)),
            0x27 => st.push(Expr::Bool(false)),
            0x28 => st.push(Expr::Num(f64::NAN)),
            0x29 => {
                let v = self.pop(st, at)?.into_bare();
                out.push(Stmt::Expr(v));
            }
            0x2a => {
                let v = st.last().cloned().ok_or_else(|| format!("at {at}: dup of nothing"))?;
                st.push(v);
            }
            0x2b => {
                let n = st.len();
                if n < 2 {
                    return fail(at, "swap of fewer than two values");
                }
                st.swap(n - 1, n - 2);
            }
            0x2c => st.push(Expr::Str(self.cx.string(x.u30()))),
            0x2d => st.push(Expr::Int(cp.ints.get((x.u30() as usize).wrapping_sub(1)).copied().unwrap_or(0) as i64)),
            0x2e => st.push(Expr::Int(cp.uints.get((x.u30() as usize).wrapping_sub(1)).copied().unwrap_or(0) as i64)),
            0x2f => st.push(Expr::Num(cp.doubles.get((x.u30() as usize).wrapping_sub(1)).copied().unwrap_or(0.0))),
            0x31 => st.push(Expr::Str(self.cx.abc.cpool.namespace(x.u30()).map(|n| self.cx.string(n.name)).unwrap_or_default())),
            0x40 => {
                // A function that creates itself (or one of those around it) can't be written
                // out; damaged or protected files can nest without end.
                let m = x.u30();
                let depth = self.cx.open_functions.borrow().len();
                if m == self.body.method || depth >= 32 || self.cx.open_functions.borrow().contains(&m) {
                    return fail(at, "a function inside itself");
                }
                self.cx.open_functions.borrow_mut().push(m);
                let f = method(self.cx, m, Kind::Closure);
                self.cx.open_functions.borrow_mut().pop();
                st.push(Expr::Func(Box::new(f?)));
            }
            0x41 => {
                let args = self.args(st, x.u30(), at)?;
                let _recv = self.pop(st, at)?;
                let f = self.pop(st, at)?.into_bare();
                st.push(Expr::Call(f.b(), args));
            }
            0x42 => {
                let args = self.args(st, x.u30(), at)?;
                let f = self.pop(st, at)?.into_bare();
                // `/pattern/flags`: `getlex RegExp; "p"; "f"; construct 2` (without flags
                // `construct 1`; `new RegExp("p")` is a `constructprop`).
                let e = match (&f, args.as_slice()) {
                    (Expr::Name(n), [text]) if (n == "XML" || n == "XMLList") && xml_literal(text).is_some() => {
                        let x = xml_literal(text).unwrap_or_default();
                        Expr::Xml(if n == "XMLList" && !x.starts_with("<>") { format!("<>{x}</>") } else { x })
                    }
                    (Expr::Name(n), [Expr::Str(p), Expr::Str(fl)]) if n == "RegExp" => Expr::Regex(p.clone(), fl.clone()),
                    (Expr::Name(n), [Expr::Str(p)]) if n == "RegExp" && !p.is_empty() && !p.starts_with('*') => Expr::Regex(p.clone(), String::new()),
                    _ => Expr::New(f.b(), args),
                };
                st.push(e);
            }
            0x45 | 0x4e => {
                let args = self.args(st, x.u30b(), at)?;
                let rt = self.runtime(x.u30(), st, at)?;
                self.pop(st, at)?;
                let n = self.prop_name(x.u30()).unwrap_or_default();
                let f = match rt.idx {
                    Some(r) => Expr::Index(Expr::Name("super".into()).b(), r.b()),
                    None => Expr::Super(n),
                };
                let c = Expr::Call(f.b(), args);
                if x.op == 0x4e { out.push(Stmt::Expr(c)) } else { st.push(c) }
            }
            0x46 | 0x4c | 0x4f | 0x4a => {
                let args = self.args(st, x.u30b(), at)?;
                let rt = self.runtime(x.u30(), st, at)?;
                let obj = self.pop(st, at)?;
                let f = self.member(obj, x.u30(), rt);
                if x.op == 0x4a {
                    st.push(Expr::New(f.b(), args));
                } else {
                    let c = Expr::Call(f.b(), args);
                    if x.op == 0x4f { out.push(Stmt::Expr(c)) } else { st.push(c) }
                }
            }
            0x47 => out.push(Stmt::Return(None)),
            0x48 => {
                let v = self.pop(st, at)?.into_bare();
                out.push(Stmt::Return(Some(v)));
            }
            0x49 => {
                let args = self.args(st, x.u30(), at)?;
                self.pop(st, at)?;
                out.push(Stmt::Expr(Expr::Call(Expr::SuperCtor.b(), args)));
            }
            0x53 => {
                let ps = self.args(st, x.u30(), at)?;
                let b = self.pop(st, at)?.into_bare();
                st.push(Expr::TypeApply(b.b(), ps));
            }
            0x55 => {
                let v = self.pop_n(st, x.u30() * 2, at)?;
                let mut pairs = Vec::new();
                let mut it = v.into_iter();
                while let (Some(k), Some(val)) = (it.next(), it.next()) {
                    pairs.push((k.into_bare(), val.into_bare()));
                }
                st.push(Expr::Object(pairs));
            }
            0x56 => {
                let v = self.args(st, x.u30(), at)?;
                st.push(Expr::Array(v));
            }
            0x59 => {
                let rt = self.runtime(x.u30(), st, at)?;
                let obj = self.pop(st, at)?.into_bare();
                let n = self.prop_name(x.u30()).unwrap_or_default();
                st.push(match rt.idx {
                    Some(r) => Expr::Index(Expr::Descendants(obj.b(), String::new()).b(), r.b()),
                    None => Expr::Descendants(obj.b(), n),
                });
            }
            // A value in an XML literal's element (`<a>{x}</a>`) or attribute (`<a b={x}/>`).
            0x71 | 0x72 => {
                let v = self.pop(st, at)?.into_bare();
                st.push(Expr::Escaped(x.op == 0x72, v.b()));
            }
            0x5d | 0x5e => {
                let rt = self.runtime(x.u30(), st, at)?;
                if rt.idx.is_some() {
                    return fail(at, "findproperty of a runtime name");
                }
                st.push(match rt.ns {
                    // `ns::name`, looked up.
                    Some(_) => Expr::Find(self.member(Expr::Global, x.u30(), rt).name()),
                    None => Expr::Find(self.lex_name(x.u30())),
                });
            }
            0x60 => {
                let name = self.lex_name(x.u30());
                // The class's own private or protected member, under a local of the same name.
                let own = match self.mn(x.u30()) {
                    Some(Multiname::QName { ns, .. }) => matches!(self.cx.access(*ns), super::Access::Private | super::Access::Protected),
                    _ => false,
                };
                let e = if own && matches!(self.kind, Kind::Method | Kind::Constructor) && self.shadowed(&name) && !self.is_static(&name) {
                    Expr::Member(Expr::This.b(), name)
                } else {
                    Expr::Name(name)
                };
                st.push(e);
            }
            0x61 | 0x68 => {
                let v = self.pop(st, at)?;
                let rt = self.runtime(x.u30(), st, at)?;
                let obj = self.pop(st, at)?;
                // A bare member name is assigned with `initproperty`: `setproperty` on `this`
                // was `this.x = …`.
                let explicit = x.op == 0x61 && obj.bare() == &Expr::This && rt.idx.is_none() && rt.ns.is_none();
                let t =
                    if explicit { Expr::Member(Expr::This.b(), self.prop_name(x.u30()).unwrap_or_default()) } else { self.member(obj, x.u30(), rt) };
                self.store(t, v, st, out);
            }
            0x62 | 0xd0..=0xd3 => {
                let r = x.local().unwrap_or(0);
                let e = self.get_local(r, at)?;
                st.push(e);
            }
            0x63 | 0xd4..=0xd7 => {
                let r = x.local().unwrap_or(0);
                let v = self.pop(st, at)?;
                // A class kept while its statics are set (Haxe).
                let class = self.kind == Kind::ScriptInit && matches!(v.bare(), Expr::Name(n) if self.class_slots(n).is_some());
                if self.temp_regs.contains(&r) && !self.var_sets.contains(&at) || Some(r) == self.act_reg || class {
                    self.temps.insert(r, v);
                } else {
                    self.temps.remove(&r);
                    let slot = Slot::Reg(r);
                    let t = self.local_expr(slot);
                    let ty = match &v {
                        Expr::Conv(_, ty) => Some(ty.clone()),
                        v => self.guess_type(v),
                    };
                    if let Some(l) = self.locals.get_mut(&slot)
                        && l.ty.is_none()
                    {
                        l.ty = ty;
                    }
                    self.store(t, v, st, out);
                }
            }
            0x64 => st.push(Expr::Global),
            0x65 => {
                let n = x.u30() as usize;
                let s = self.scopes.get(n).cloned().ok_or_else(|| format!("at {at}: scope {n} isn't there"))?;
                st.push(s);
            }
            0x66 => {
                let rt = self.runtime(x.u30(), st, at)?;
                let obj = self.pop(st, at)?;
                let m = self.member(obj, x.u30(), rt);
                st.push(m);
            }
            0x6a => {
                let rt = self.runtime(x.u30(), st, at)?;
                let obj = self.pop(st, at)?;
                let m = self.member(obj, x.u30(), rt);
                st.push(Expr::Unary("delete", m.b()));
            }
            0x6c => {
                let obj = self.pop(st, at)?;
                let e = self.slot_of(obj, x.u30(), at)?;
                st.push(e);
            }
            0x6d => {
                let v = self.pop(st, at)?;
                let obj = self.pop(st, at)?;
                let t = self.slot_of(obj, x.u30(), at)?;
                if let Expr::Name(n) = &t
                    && let Some((_, l)) = self.locals.iter_mut().find(|(_, l)| l.name == *n)
                    && l.ty.is_none()
                    && let Expr::Conv(_, ty) = &v
                {
                    l.ty = Some(ty.clone());
                }
                self.store(t, v, st, out);
            }
            0x70 => conv!("String"),
            0x73 | 0x83 => conv!("int"),
            0x74 | 0x88 => conv!("uint"),
            0x75 | 0x84 => conv!("Number"),
            0x76 | 0x81 => conv!("Boolean"),
            0x77 | 0x89 => conv!("Object"),
            0x82 => conv!("*"),
            0x85 => conv!("String"),
            0x80 => {
                let ty = self.cx.type_name(x.u30());
                conv!(ty)
            }
            0x86 => {
                let v = self.pop(st, at)?.into_bare();
                let ty = self.cx.type_name(x.u30());
                st.push(Expr::Bin("as", v.b(), Expr::Name(ty).b()));
            }
            0xb2 => {
                let v = self.pop(st, at)?.into_bare();
                let ty = self.cx.type_name(x.u30());
                st.push(Expr::Bin("is", v.b(), Expr::Name(ty).b()));
            }
            0x87 => bin!("as"),
            0xb3 => bin!("is"),
            0x90 | 0xc4 => un!("-"),
            0x96 => {
                let a = self.pop(st, at)?.into_bare();
                st.push(not(a));
            }
            0x97 => un!("~"),
            0x95 => un!("typeof"),
            0x91 | 0xc0 | 0x93 | 0xc1 => {
                let a = self.pop(st, at)?.into_bare();
                st.push(Expr::Step(a.b(), matches!(x.op, 0x91 | 0xc0)));
            }
            0x92 | 0xc2 | 0x94 | 0xc3 => {
                let r = x.local().unwrap_or(0);
                let t = self.get_local(r, at)?;
                out.push(Stmt::Expr(Expr::PostInc(t.b(), matches!(x.op, 0x92 | 0xc2))));
            }
            0xa0 | 0xc5 => bin!("+"),
            0xa1 | 0xc6 => bin!("-"),
            0xa2 | 0xc7 => bin!("*"),
            0xa3 => bin!("/"),
            0xa4 => bin!("%"),
            0xa5 => bin!("<<"),
            0xa6 => bin!(">>"),
            0xa7 => bin!(">>>"),
            0xa8 => bin!("&"),
            0xa9 => bin!("|"),
            0xaa => bin!("^"),
            0xab => bin!("=="),
            0xac => bin!("==="),
            0xad => bin!("<"),
            0xae => bin!("<="),
            0xaf => bin!(">"),
            0xb0 => bin!(">="),
            0xb1 => bin!("instanceof"),
            0xb4 => bin!("in"),
            0x57 => return fail(at, "newactivation inside the code"),
            0x58 if self.kind == Kind::ScriptInit => {
                // A class definition: `getlex Base; newclass c` (its scopes pushed around it).
                self.pop(st, at)?;
                let name = self.cx.abc.instances.get(x.u30() as usize).map(|c| self.cx.qname_parts(c.name).1);
                st.push(Expr::Name(name.unwrap_or_default()));
            }
            0x58 => return fail(at, "newclass inside a method"),
            0x5a => return fail(at, "newcatch outside a catch clause"),
            0x32 => return fail(at, "hasnext2 outside a for-in"),
            0x22 => st.push(Expr::Undefined),
            op => {
                let name = op::info(op).map_or("?", |i| i.name);
                return fail(at, format!("{name} isn't decompiled yet"));
            }
        }
        Ok(())
    }

    fn get_local(&mut self, r: u32, at: u32) -> R<Expr> {
        if r == 0 {
            return Ok(match (&self.kind, &self.static_class) {
                (Kind::ScriptInit, _) => Expr::Global,
                (_, Some(c)) => Expr::Name(c.clone()),
                _ => Expr::This,
            });
        }
        if let Some(v) = self.temps.get(&r) {
            return Ok(v.clone());
        }
        if Some(r) == self.act_reg {
            return Ok(Expr::Activation);
        }
        if r < self.first_local {
            return Ok(Expr::Name(self.param_names.get(&r).cloned().unwrap_or_else(|| format!("param{r}"))));
        }
        if self.temp_regs.contains(&r) && !self.locals.contains_key(&Slot::Reg(r)) {
            return fail(at, format!("register {r} read before it is set"));
        }
        Ok(self.local_expr(Slot::Reg(r)))
    }

    /// Slot `id` of a scope object: a local of the activation, a catch variable, a
    /// package-level definition.
    fn slot_of(&mut self, obj: Expr, id: u32, at: u32) -> R<Expr> {
        match obj.into_bare() {
            Expr::Activation => Ok(self.local_expr(Slot::Act(id))),
            Expr::CatchScope(n) => Ok(Expr::Name(n)),
            Expr::Global => {
                // A definition of the script this code is in.
                for s in &self.cx.abc.scripts {
                    for t in &s.traits {
                        let sid = match t.data {
                            TraitData::Slot { slot_id, .. } | TraitData::Class { slot_id, .. } | TraitData::Function { slot_id, .. } => slot_id,
                            _ => continue,
                        };
                        if sid == id && s.init == self.cx.script_init.get() {
                            let (pkg, name) = self.cx.qname_parts(t.name);
                            self.cx.import(&pkg, &name);
                            return Ok(Expr::Name(name));
                        }
                    }
                }
                fail(at, format!("global slot {id}"))
            }
            o => {
                let slots = match &o {
                    Expr::Name(n) => self.class_slots(n),
                    _ => None,
                };
                let name = slots.into_iter().flatten().find_map(|t| match t.data {
                    TraitData::Slot { slot_id, .. } if slot_id == id => Some(self.cx.trait_name(t).0),
                    _ => None,
                });
                Ok(Expr::Member(o.b(), name.unwrap_or_else(|| format!("slot{id}"))))
            }
        }
    }

    /// The static members of the class of this name.
    fn class_slots(&self, name: &str) -> Option<&'a [as3c_abc::model::Trait]> {
        let k = self.cx.abc.instances.iter().position(|c| self.cx.qname_parts(c.name).1 == name)?;
        self.cx.abc.classes.get(k).map(|c| c.traits.as_slice())
    }

    fn guess_type(&self, v: &Expr) -> Option<String> {
        Some(match v.bare() {
            Expr::Str(_) => "String".into(),
            Expr::Int(_) => "int".into(),
            Expr::Num(_) => "Number".into(),
            Expr::Bool(_) => "Boolean".into(),
            Expr::Array(_) => "Array".into(),
            Expr::Object(_) => "Object".into(),
            Expr::Func(_) => "Function".into(),
            Expr::New(c, _) => match &**c {
                Expr::Name(n) => n.clone(),
                Expr::TypeApply(..) => Printer.expr(c, 0),
                _ => return None,
            },
            _ => return None,
        })
    }

    // --------------------------------------------------------------------------------------
    // Tidying and declarations

    /// `x = x + 1` written by `increment` as `x++`, `x = x op y` as `x op= y`, a leading
    /// assignment used as a value split off.
    fn tidy(&self, v: &mut Vec<Stmt>) {
        for s in std::mem::take(v) {
            self.tidy_into(s, v);
        }
    }

    /// A statement tidied into `out`; statements split off it are tidied again (each split
    /// leaves less to split, so this ends).
    fn tidy_into(&self, s: Stmt, out: &mut Vec<Stmt>) {
        let mut tmp = Vec::new();
        self.tidy_one(s, &mut tmp);
        if tmp.len() > 1 {
            for t in tmp {
                self.tidy_into(t, out);
            }
        } else {
            out.extend(tmp);
        }
    }

    fn tidy_one(&self, s: Stmt, v: &mut Vec<Stmt>) {
        {
            let s = match s {
                Stmt::Expr(Expr::Assign(t, val)) => match val.into_bare() {
                    Expr::Step(x, inc) if same_place(&x, &t) => Stmt::Expr(Expr::PostInc(x, inc)),
                    val => Stmt::Expr(Expr::Assign(t, val.b())),
                },
                Stmt::Expr(Expr::PreInc(t, inc)) => Stmt::Expr(Expr::PostInc(t, inc)),
                s => s,
            };
            // `(v = x).f()` → `v = x; v.f()` for a local `v` (the compiler's `dup; setlocal`
            // for `v = x; v.f()`); likewise an `if`'s, `return`'s, `switch`'s value.
            let is_local = |n: &str| self.is_local_name(n);
            match s {
                Stmt::Expr(e) => match split_head(&e, &is_local) {
                    Some((a, rest)) => {
                        v.push(Stmt::Expr(a));
                        v.push(Stmt::Expr(rest));
                    }
                    None => v.push(Stmt::Expr(e)),
                },
                Stmt::If(c, a, b) => match split_cond(&c, &is_local) {
                    Some((x, rest)) => {
                        v.push(Stmt::Expr(x));
                        v.push(Stmt::If(rest, a, b));
                    }
                    None => v.push(Stmt::If(c, a, b)),
                },
                Stmt::Return(Some(e)) => match split_cond(&e, &is_local) {
                    Some((x, rest)) => {
                        v.push(Stmt::Expr(x));
                        v.push(Stmt::Return(Some(rest)));
                    }
                    None => v.push(Stmt::Return(Some(e))),
                },
                Stmt::Switch(e, cases) => match split_cond(&e, &is_local) {
                    Some((x, rest)) => {
                        v.push(Stmt::Expr(x));
                        v.push(Stmt::Switch(rest, cases));
                    }
                    None => v.push(Stmt::Switch(e, cases)),
                },
                s => v.push(s),
            }
        }
    }

    /// [`Self::tidy`] for every statement list, nested ones too.
    fn tidy_all(&self, v: &mut Vec<Stmt>) {
        for s in v.iter_mut() {
            match s {
                Stmt::If(_, a, b) => {
                    self.tidy_all(a);
                    if let Some(b) = b {
                        self.tidy_all(b);
                    }
                }
                Stmt::While(_, b) | Stmt::DoWhile(b, _) | Stmt::For(_, _, _, b) | Stmt::ForIn(_, _, _, b) | Stmt::With(_, b) => self.tidy_all(b),
                Stmt::Switch(_, cases) => {
                    for (_, b) in cases {
                        self.tidy_all(b);
                    }
                }
                Stmt::Try(b, cs, f) => {
                    self.tidy_all(b);
                    for (_, _, c) in cs {
                        self.tidy_all(c);
                    }
                    if let Some(f) = f {
                        self.tidy_all(f);
                    }
                }
                Stmt::Label(_, s) => {
                    let mut one = vec![std::mem::replace(s.as_mut(), Stmt::Break(None))];
                    self.tidy_all(&mut one);
                    if one.len() == 1 {
                        **s = one.pop().unwrap_or(Stmt::Break(None));
                    }
                }
                _ => {}
            }
        }
        self.tidy(v);
    }

    fn is_local_name(&self, n: &str) -> bool {
        self.locals.values().any(|l| l.name == n && !l.param)
    }

    /// `var` declarations where the compiler gives each local the register or slot it has: at
    /// the top level, in register order; a variable with no default value first is declared at
    /// its first assignment.
    fn declare(&self, out: &mut Vec<Stmt>) {
        let mut vars: Vec<(&Slot, &Local)> = self.locals.iter().filter(|(_, l)| !l.param).collect();
        vars.sort_by_key(|(s, _)| **s);
        let ty_of = |l: &Local| -> String { l.ty.clone().unwrap_or_else(|| "*".into()) };
        // Variables declared with their first top-level assignment.
        let mut anchored: Vec<(usize, Slot)> = Vec::new();
        for (slot, l) in &vars {
            if l.hoisted {
                continue;
            }
            let pos = out.iter().position(|s| matches!(s, Stmt::Expr(Expr::Assign(t, _)) if matches!(t.bare(), Expr::Name(n) if *n == l.name)));
            match pos {
                Some(p) => {
                    if let Stmt::Expr(Expr::Assign(_, v)) = &out[p] {
                        let v = v.as_ref().clone().into_bare();
                        let ty = match &l.ty {
                            Some(t) => t.clone(),
                            None => self.guess_type(&v).unwrap_or_else(|| "*".into()),
                        };
                        out[p] = Stmt::Var(l.name.clone(), ty, Some(v));
                    }
                    anchored.push((p, **slot));
                }
                None => anchored.push((usize::MAX, **slot)),
            }
        }
        // The others: before the first anchored variable that comes after them.
        let mut inserts: Vec<(usize, Stmt)> = Vec::new();
        for (slot, l) in &vars {
            let at = if l.hoisted {
                anchored
                    .iter()
                    .filter(|(_, s)| *s > **slot)
                    .map(|(p, _)| *p)
                    .min()
                    .unwrap_or_else(|| anchored.iter().filter(|(p, _)| *p != usize::MAX).map(|(p, _)| p + 1).max().unwrap_or(0))
            } else if anchored.iter().any(|(p, s)| s == *slot && *p == usize::MAX) {
                0
            } else {
                continue;
            };
            inserts.push((at.min(out.len()), Stmt::Var(l.name.clone(), ty_of(l), None)));
        }
        inserts.sort_by_key(|(p, _)| *p);
        for (k, (p, s)) in inserts.into_iter().enumerate() {
            out.insert(p + k, s);
        }
    }
}

trait WithCont {
    fn with_cont(self, has: bool) -> Stmt;
}

impl WithCont for Stmt {
    fn with_cont(self, _has: bool) -> Stmt {
        self
    }
}

/// The same variable or property: `this.n` and a bare member `n` are one place.
fn same_place(a: &Expr, b: &Expr) -> bool {
    match (a.bare(), b.bare()) {
        (x, y) if x == y => true,
        (Expr::Member(o, n), Expr::Name(m)) | (Expr::Name(m), Expr::Member(o, n)) => **o == Expr::This && n == m,
        _ => false,
    }
}

/// The source of an XML literal compiled to `text`: a string, or strings and escaped values
/// added up.
fn xml_literal(text: &Expr) -> Option<String> {
    fn parts<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
        match e.bare() {
            Expr::Bin("+", a, b) => {
                parts(a, out);
                parts(b, out);
            }
            e => out.push(e),
        }
    }
    let mut v = Vec::new();
    parts(text, &mut v);
    let mut o = String::new();
    let mut unquote = false;
    for (k, e) in v.iter().enumerate() {
        match e {
            Expr::Str(s) => {
                let s = if std::mem::take(&mut unquote) { s.strip_prefix('"')? } else { s };
                // An attribute's value: the compiler puts the quotes around it.
                let s = if matches!(v.get(k + 1), Some(Expr::Escaped(true, _))) { s.strip_suffix('"')? } else { s };
                if s.contains(['{', '}']) {
                    return None;
                }
                o.push_str(s);
            }
            Expr::Escaped(attr, e) => {
                unquote = *attr;
                o.push('{');
                o.push_str(&Printer.expr(e, 0));
                o.push('}');
            }
            _ => return None,
        }
    }
    (o.starts_with('<') && o.ends_with('>') && !unquote).then_some(o)
}

/// Statements as one expression, if they can be: `if (c) e;` is `c && e`.
fn as_value(stmts: &[Stmt]) -> Option<Expr> {
    let mut v = Vec::new();
    for s in stmts {
        v.push(match s {
            Stmt::Expr(e) => e.clone(),
            Stmt::If(c, then, None) => Expr::Bin("&&", c.clone().b(), Expr::Paren(as_value(then)?.b()).b()),
            _ => return None,
        });
    }
    if v.len() > 1 { Some(Expr::Comma(v)) } else { v.pop() }
}

/// `!e`, simplified.
fn not(e: Expr) -> Expr {
    match e {
        Expr::Unary("!", x) => *x,
        Expr::Bool(b) => Expr::Bool(!b),
        Expr::Bin("==", a, b) => Expr::Bin("!=", a, b),
        Expr::Bin("!=", a, b) => Expr::Bin("==", a, b),
        Expr::Bin("===", a, b) => Expr::Bin("!==", a, b),
        Expr::Bin("!==", a, b) => Expr::Bin("===", a, b),
        e => Expr::Unary("!", e.b()),
    }
}

/// A value (a condition, a returned value) whose first evaluated part is an assignment to a
/// local: (that assignment, the value with the local in its place).
fn split_cond(e: &Expr, is_local: &dyn Fn(&str) -> bool) -> Option<(Expr, Expr)> {
    fn head(e: &mut Expr, is_local: &dyn Fn(&str) -> bool) -> Option<Expr> {
        match e {
            Expr::Assign(t, _) if matches!(t.bare(), Expr::Name(n) if is_local(n)) => {
                let name = t.as_ref().clone();
                Some(std::mem::replace(e, name))
            }
            Expr::Member(o, _) | Expr::Index(o, _) | Expr::Descendants(o, _) | Expr::Unary(_, o) | Expr::Conv(o, _) | Expr::Paren(o) => {
                head(o, is_local)
            }
            Expr::Bin(_, a, _) | Expr::Cond(a, _, _) => head(a, is_local),
            Expr::Call(f, _) => match f.as_mut() {
                Expr::Member(o, _) | Expr::Index(o, _) => head(o, is_local),
                _ => None,
            },
            _ => None,
        }
    }
    let mut copy = e.clone();
    let a = head(&mut copy, is_local)?;
    Some((a, copy))
}

/// The assignment of a `for … in`'s next key or value taken out of the statement's value it is
/// the first evaluated part of, its variable left in its place (none when the value is that
/// assignment).
fn take_next(e: &mut Expr) -> Option<Expr> {
    fn at(e: &mut Expr, top: bool) -> Option<Expr> {
        match e {
            Expr::Assign(t, v) if matches!(v.bare(), Expr::ForKey | Expr::ForValue) => {
                if top {
                    return None;
                }
                let name = t.as_ref().clone();
                Some(std::mem::replace(e, name))
            }
            Expr::Assign(t, v) => match t.as_mut() {
                Expr::Name(_) => at(v, false),
                Expr::Member(o, _) | Expr::Index(o, _) => at(o, false),
                _ => None,
            },
            Expr::Member(o, _)
            | Expr::Index(o, _)
            | Expr::Descendants(o, _)
            | Expr::Filter(o, _)
            | Expr::Unary(_, o)
            | Expr::Conv(o, _)
            | Expr::Paren(o)
            | Expr::Nested(o)
            | Expr::Bin(_, o, _)
            | Expr::Cond(o, _, _) => at(o, false),
            Expr::Call(f, _) => at(f, false),
            _ => None,
        }
    }
    at(e, true)
}

/// Whether a statement's call takes a `for … in`'s key (false) or value (true) as an argument.
fn name_next(e: &Expr) -> Option<bool> {
    match e.bare() {
        Expr::ForKey => Some(false),
        Expr::ForValue => Some(true),
        Expr::Call(f, args) => args.iter().find_map(name_next).or_else(|| name_next(f)),
        Expr::Member(o, _) => name_next(o),
        Expr::Index(o, i) | Expr::Assign(o, i) | Expr::Bin(_, o, i) => name_next(o).or_else(|| name_next(i)),
        _ => None,
    }
}

/// `name` in place of the key or value [`name_next`] found.
fn replace_next(e: &mut Expr, name: &Expr) {
    match e {
        Expr::ForKey | Expr::ForValue => *e = name.clone(),
        Expr::Conv(o, _) | Expr::Member(o, _) => replace_next(o, name),
        Expr::Call(f, args) => {
            replace_next(f, name);
            args.iter_mut().for_each(|a| replace_next(a, name));
        }
        Expr::Index(o, i) | Expr::Assign(o, i) | Expr::Bin(_, o, i) => {
            replace_next(o, name);
            replace_next(i, name);
        }
        _ => {}
    }
}

/// An expression whose first evaluated part is an assignment to a local: (that assignment,
/// the expression with the local in its place).
fn split_head(e: &Expr, is_local: &dyn Fn(&str) -> bool) -> Option<(Expr, Expr)> {
    fn head(e: &mut Expr, is_local: &dyn Fn(&str) -> bool) -> Option<Expr> {
        match e {
            Expr::Assign(t, _) if matches!(t.bare(), Expr::Name(n) if is_local(n)) => {
                let name = t.as_ref().clone();
                Some(std::mem::replace(e, name))
            }
            Expr::Member(o, _) | Expr::Index(o, _) | Expr::Descendants(o, _) => head(o, is_local),
            Expr::Call(f, _) => match f.as_mut() {
                Expr::Member(o, _) | Expr::Index(o, _) => head(o, is_local),
                _ => None,
            },
            Expr::Assign(t, v) => match t.as_mut() {
                Expr::Member(o, _) | Expr::Index(o, _) => head(o, is_local),
                Expr::Name(_) => head(v, is_local),
                _ => None,
            },
            Expr::Conv(x, _) => head(x, is_local),
            _ => None,
        }
    }
    let mut copy = e.clone();
    // A plain `x = y` keeps its form.
    if matches!(&copy, Expr::Assign(t, _) if matches!(t.bare(), Expr::Name(n) if is_local(n)))
        && let Expr::Assign(_, v) = &mut copy
    {
        let a = head(v, is_local)?;
        return Some((a, copy));
    }
    let a = head(&mut copy, is_local)?;
    Some((a, copy))
}
