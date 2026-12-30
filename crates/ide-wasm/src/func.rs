//! One function's code: WebAssembly instructions to AVM2's.
//!
//! Both are stack machines, but AVM2 calls take the object below the arguments, stores take
//! the address on top, and there are no 64-bit integers. So the translation keeps its own
//! picture of the operand stack ([`V`]): constants, locals and 64-bit halves are only noted,
//! and pushed when an instruction needs them; what is computed is on AVM2's stack (`Real`), in
//! the same order. A comparison ([`Pending::Cond`]) is held back too, as the branch after it
//! can make it, and so is the rounding of an `f32` ([`Pending::Round`]), which a store does.
//!
//! A block's results go in registers of their own, so a branch only has to drop what the block
//! left on AVM2's stack. Code that can't be reached isn't written.

use crate::asm::{Asm, Label, Pool, op};
use crate::module::Module;
use crate::{Result, unsupported};
use as3c_abc::model::MethodInfo;
use wasmparser::{BlockType, FuncType, FunctionBody, MemArg, Operator, ValType};

/// Where a noted value is: a constant, a local, or a register of the translation's own.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ref {
    Int(i32),
    /// The bits of an `f64`.
    Double(u64),
    Local(u32),
    Temp(u32),
}

/// A value of WebAssembly's operand stack.
#[derive(Clone, Copy, Debug, PartialEq)]
enum V {
    /// On AVM2's stack (never an `i64`).
    Real(ValType),
    One(ValType, Ref),
    /// An `i64`, low half and high.
    Two(Ref, Ref),
}

impl V {
    fn ty(self) -> ValType {
        match self {
            V::Real(t) | V::One(t, _) => t,
            V::Two(..) => ValType::I64,
        }
    }
    fn refs(self) -> impl Iterator<Item = Ref> {
        let (a, b) = match self {
            V::Real(_) => (None, None),
            V::One(_, r) => (Some(r), None),
            V::Two(l, h) => (Some(l), Some(h)),
        };
        a.into_iter().chain(b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Test {
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
    /// The value on top is not 0.
    True,
}

impl Test {
    /// (branch if so, branch if not, the instruction for the value)
    fn ops(self) -> (u8, u8, u8) {
        match self {
            Test::Eq => (op::IFEQ, op::IFNE, op::EQUALS),
            Test::Lt => (op::IFLT, op::IFNLT, op::LESSTHAN),
            Test::Le => (op::IFLE, op::IFNLE, op::LESSEQUALS),
            Test::Gt => (op::IFGT, op::IFNGT, op::GREATERTHAN),
            Test::Ge => (op::IFGE, op::IFNGE, op::GREATEREQUALS),
            Test::True => (op::IFTRUE, op::IFFALSE, op::CONVERT_B),
        }
    }
    /// With the operands the other way round.
    fn swapped(self) -> Test {
        match self {
            Test::Lt => Test::Gt,
            Test::Gt => Test::Lt,
            Test::Le => Test::Ge,
            Test::Ge => Test::Le,
            t => t,
        }
    }
}

/// What is still to be done to the topmost value, a `Real`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pending {
    None,
    /// Its operands are on AVM2's stack; `true`: the test's opposite.
    Cond(Test, bool),
    Round,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Function,
    Block,
    Loop,
    If,
    Else,
}

struct Frame {
    kind: Kind,
    /// The end of a block, the start of a loop.
    label: Label,
    otherwise: Option<Label>,
    /// Values below the block's own.
    height: usize,
    /// AVM2's stack below the block's own.
    depth: i32,
    /// What an `if` was given, for its `else`.
    params: Vec<V>,
    /// Where a branch here leaves its values (a loop: its parameters).
    dest: Vec<V>,
    results: Vec<V>,
    /// The block is inside code that isn't reached.
    dead: bool,
}

/// The registers a value of this type needs: two for an `i64`.
pub(crate) fn width(t: ValType) -> u32 {
    if t == ValType::I64 { 2 } else { 1 }
}

pub(crate) fn number_types(ty: &FuncType) -> Result<()> {
    for t in ty.params().iter().chain(ty.results()) {
        number(*t)?;
    }
    if ty.results().len() > 1 {
        return unsupported("functions returning more than one value");
    }
    Ok(())
}

pub(crate) fn number(t: ValType) -> Result<()> {
    match t {
        ValType::I32 | ValType::I64 | ValType::F32 | ValType::F64 => Ok(()),
        t => unsupported(format!("values of type {t}")),
    }
}

pub(crate) struct Func<'a, 'm> {
    a: Asm,
    m: &'a Module<'m>,
    pool: &'a mut Pool,
    /// Each local's first register and type.
    locals: Vec<(u32, ValType)>,
    next: u32,
    free_ints: Vec<u32>,
    free_numbers: Vec<u32>,
    stack: Vec<V>,
    pending: Pending,
    frames: Vec<Frame>,
    dead: bool,
    result: Option<ValType>,
}

/// Translates a function; returns its method.
pub(crate) fn translate(
    m: &Module<'_>,
    pool: &mut Pool,
    ty: &FuncType,
    info: MethodInfo,
    body: &FunctionBody<'_>,
) -> Result<u32> {
    let mut f = Func {
        a: Asm::default(),
        m,
        pool,
        locals: Vec::new(),
        next: 1,
        free_ints: Vec::new(),
        free_numbers: Vec::new(),
        stack: Vec::new(),
        pending: Pending::None,
        frames: Vec::new(),
        dead: false,
        result: ty.results().first().copied(),
    };
    for &t in ty.params() {
        f.local(t);
    }
    for l in body.get_locals_reader()? {
        let (n, t) = l?;
        number(t)?;
        for _ in 0..n {
            let r = f.local(t);
            for i in 0..width(t) {
                if matches!(t, ValType::I32 | ValType::I64) {
                    f.a.int(f.pool, 0);
                } else {
                    f.a.double(f.pool, 0);
                }
                f.a.set(r + i);
            }
        }
    }
    let label = f.a.label();
    let results = ty.results().iter().map(|&t| f.temp(t)).collect::<Vec<_>>();
    f.frames.push(Frame {
        kind: Kind::Function,
        label,
        otherwise: None,
        height: 0,
        depth: 0,
        params: Vec::new(),
        dest: results.clone(),
        results,
        dead: false,
    });
    let mut r = body.get_operators_reader()?;
    while !f.frames.is_empty() {
        let o = r.read()?;
        f.operator(&o)?;
    }
    let (a, locals) = (f.a, f.next);
    Ok(pool.body(info, a, locals))
}

impl Func<'_, '_> {
    fn local(&mut self, t: ValType) -> u32 {
        let r = self.next;
        self.next += width(t);
        self.locals.push((r, t));
        r
    }

    // ---- registers -------------------------------------------------------------------------

    fn reg(&mut self, int: bool) -> u32 {
        let free = if int {
            &mut self.free_ints
        } else {
            &mut self.free_numbers
        };
        free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        })
    }
    fn int_reg(&mut self) -> u32 {
        self.reg(true)
    }
    /// New registers for a value of this type.
    fn temp(&mut self, t: ValType) -> V {
        match t {
            ValType::I64 => V::Two(Ref::Temp(self.int_reg()), Ref::Temp(self.int_reg())),
            t => V::One(t, Ref::Temp(self.reg(t == ValType::I32))),
        }
    }
    fn free(&mut self, v: V) {
        let int = matches!(v.ty(), ValType::I32 | ValType::I64);
        for r in v.refs() {
            if let Ref::Temp(r) = r {
                let free = if int {
                    &mut self.free_ints
                } else {
                    &mut self.free_numbers
                };
                debug_assert!(!free.contains(&r), "register {r} freed twice");
                free.push(r);
            }
        }
    }
    fn free_int(&mut self, r: Ref) {
        self.free(V::One(ValType::I32, r));
    }
    /// Takes back registers freed in a branch that didn't run.
    fn claim(&mut self, v: V) {
        for r in v.refs() {
            if let Ref::Temp(r) = r {
                self.free_ints.retain(|&f| f != r);
                self.free_numbers.retain(|&f| f != r);
            }
        }
    }

    // ---- values ----------------------------------------------------------------------------

    fn push_ref(&mut self, r: Ref) {
        match r {
            Ref::Int(v) => self.a.int(self.pool, v),
            Ref::Double(b) => self.a.double(self.pool, b),
            Ref::Local(r) | Ref::Temp(r) => self.a.get(r),
        }
    }
    /// Pushes a noted value (an `i64`: low, high) and gives up its registers.
    fn push_noted(&mut self, v: V) {
        for r in v.refs() {
            self.push_ref(r);
        }
        self.free(v);
    }
    /// Pops AVM2's stack into a value's registers.
    fn store_to(&mut self, v: V) {
        let refs: Vec<Ref> = v.refs().collect();
        for r in refs.into_iter().rev() {
            if let Ref::Temp(r) | Ref::Local(r) = r {
                self.a.set(r);
            }
        }
    }
    /// Does what is pending to the topmost value.
    fn settle(&mut self) {
        match std::mem::replace(&mut self.pending, Pending::None) {
            Pending::None => {}
            Pending::Cond(t, not) => {
                self.a.op(t.ops().2, if t == Test::True { 0 } else { -1 });
                if not {
                    self.a.op(op::NOT, 0);
                }
                self.a.op(op::CONVERT_I, 0);
            }
            Pending::Round => {
                self.scratch(0);
                self.a.op(op::SF32, -2);
                self.scratch(0);
                self.a.op(op::LF32, 0);
            }
        }
    }
    /// The address of the 16 bytes past the module's memory.
    fn scratch(&mut self, offset: i32) {
        let s = self.pool.public("", "$s");
        self.a.this_get(s);
        if offset != 0 {
            self.a.int(self.pool, offset);
            self.a.op(op::ADD_I, -1);
        }
    }
    fn pop(&mut self) -> V {
        self.stack.pop().expect("validated")
    }
    fn real(&mut self, t: ValType) {
        self.stack.push(V::Real(t));
    }
    fn int(&mut self) {
        self.real(ValType::I32);
    }
    fn cond(&mut self, t: Test, not: bool) {
        self.int();
        self.pending = Pending::Cond(t, not);
    }
    /// Pops a value, making it AVM2's topmost.
    fn pop_real(&mut self) -> ValType {
        let v = self.pop();
        if !matches!(v, V::Real(_)) {
            self.push_noted(v);
        }
        v.ty()
    }
    /// Pops two values onto AVM2's stack; true if they are there the wrong way round, which
    /// only happens when `either` way will do.
    fn pop_two(&mut self, either: bool) -> bool {
        let b = self.pop();
        let a = self.pop();
        match (a, b) {
            (V::Real(_), V::Real(_)) => {}
            (V::Real(_), b) => self.push_noted(b),
            (a, V::Real(_)) => {
                self.push_noted(a);
                if either {
                    return true;
                }
                self.a.op(op::SWAP, 0);
            }
            (a, b) => {
                self.push_noted(a);
                self.push_noted(b);
            }
        }
        false
    }
    /// Pops an `i64`.
    fn pop64(&mut self) -> (Ref, Ref) {
        match self.pop() {
            V::Two(l, h) => (l, h),
            v => unreachable!("an i64, not {v:?}"),
        }
    }
    /// Pops an `i32` that can be pushed more than once.
    fn pop_int_ref(&mut self) -> Ref {
        match self.pop() {
            V::One(_, r) => r,
            _ => {
                let r = self.int_reg();
                self.a.set(r);
                Ref::Temp(r)
            }
        }
    }
    /// AVM2's topmost int, as a new register's.
    fn keep_top(&mut self) -> Ref {
        let r = self.int_reg();
        self.a.set(r);
        Ref::Temp(r)
    }
    /// Moves the topmost `n` values off AVM2's stack.
    fn stash(&mut self, n: usize) {
        let from = self.stack.len() - n;
        for i in (from..self.stack.len()).rev() {
            if let V::Real(t) = self.stack[i] {
                let v = self.temp(t);
                self.store_to(v);
                self.stack[i] = v;
            }
        }
    }
    /// Values noted as local `r`, which is about to change, get its value now.
    fn detach(&mut self, r: u32) {
        for i in 0..self.stack.len() {
            let v = self.stack[i];
            if !v.refs().any(|x| x == Ref::Local(r)) {
                continue;
            }
            let int = matches!(v.ty(), ValType::I32 | ValType::I64);
            let mut keep = |x: Ref| {
                if x != Ref::Local(r) {
                    return x;
                }
                let t = self.reg(int);
                self.a.get(r);
                self.a.set(t);
                Ref::Temp(t)
            };
            self.stack[i] = match v {
                V::One(t, x) => V::One(t, keep(x)),
                V::Two(l, h) => V::Two(keep(l), keep(h)),
                v => v,
            };
        }
    }

    // ---- calls -----------------------------------------------------------------------------

    /// Calls a method of the class with the topmost `n` values (`i64`s as two arguments).
    fn call(&mut self, name: u32, n: usize, result: Option<ValType>, flags: &[bool]) {
        let from = self.stack.len() - n;
        let reals = |s: &[V]| s.iter().filter(|v| matches!(v, V::Real(_))).count();
        let first = n > 0 && matches!(self.stack[from], V::Real(_));
        if first && reals(&self.stack[from..]) == 1 {
            self.a.get(0);
            self.a.op(op::SWAP, 0);
        } else {
            self.stash(n);
            self.a.get(0);
        }
        let mut args = flags.len() as u32;
        for v in self.stack.split_off(from) {
            args += width(v.ty());
            if !matches!(v, V::Real(_)) {
                self.push_noted(v);
            }
        }
        for &f in flags {
            self.a.op(if f { op::PUSHTRUE } else { op::PUSHFALSE }, 1);
        }
        self.a.call(name, args, result.is_some());
        match result {
            None => {}
            Some(ValType::I64) => {
                let l = self.keep_top();
                let hi = self.pool.public("", "$hi");
                self.a.this_get(hi);
                let h = self.keep_top();
                self.stack.push(V::Two(l, h));
            }
            Some(t) => self.real(t),
        }
    }
    /// Calls one of the base class's methods.
    fn help(&mut self, name: &str, n: usize, result: Option<ValType>) {
        let name = self.pool.public("", name);
        self.call(name, n, result, &[]);
    }
    /// `Math`'s function of the topmost value(s).
    fn math(&mut self, name: &str, n: usize) {
        let t = self.stack[self.stack.len() - 1].ty();
        let from = self.stack.len() - n;
        if n == 2 || matches!(self.stack[from], V::One(..)) {
            self.stash(n);
        }
        let math = self.pool.public("", "Math");
        self.a.op1(op::GETLEX, math, 1);
        for v in self.stack.split_off(from) {
            match v {
                V::Real(_) => self.a.op(op::SWAP, 0),
                v => self.push_noted(v),
            }
        }
        let name = self.pool.public("", name);
        self.a.call(name, n as u32, true);
        self.a.op(op::CONVERT_D, 0);
        self.real(t);
    }
    fn trap(&mut self, why: &str) {
        self.a.get(0);
        let s = self.pool.string(why);
        self.a.op1(op::PUSHSTRING, s, 1);
        let trap = self.pool.public("", "$trap");
        self.a.call(trap, 1, true);
        self.a.op(op::THROW, -1);
    }

    // ---- blocks and branches ---------------------------------------------------------------

    fn unreachable(&mut self) {
        let height = self.frames.last().map_or(0, |f| f.height);
        for v in self.stack.split_off(height) {
            self.free(v);
        }
        self.pending = Pending::None;
        self.dead = true;
    }
    fn signature(&self, ty: BlockType) -> Result<(Vec<ValType>, Vec<ValType>)> {
        Ok(match ty {
            BlockType::Empty => Default::default(),
            BlockType::Type(t) => {
                number(t)?;
                (Vec::new(), vec![t])
            }
            BlockType::FuncType(i) => {
                let t = &self.m.types[i as usize];
                for &t in t.params().iter().chain(t.results()) {
                    number(t)?;
                }
                (t.params().to_vec(), t.results().to_vec())
            }
        })
    }
    fn block(&mut self, kind: Kind, ty: BlockType) -> Result<()> {
        if self.dead {
            self.frames.push(Frame {
                kind,
                label: 0,
                otherwise: None,
                height: self.stack.len(),
                depth: 0,
                params: Vec::new(),
                dest: Vec::new(),
                results: Vec::new(),
                dead: true,
            });
            return Ok(());
        }
        let (params, results) = self.signature(ty)?;
        // The values below stay where they are until the block's end.
        let locals: Vec<u32> = (self.stack.iter().flat_map(|v| v.refs()))
            .filter_map(|r| match r {
                Ref::Local(r) => Some(r),
                _ => None,
            })
            .collect();
        for r in locals {
            self.detach(r);
        }
        self.stash(params.len());
        let height = self.stack.len() - params.len();
        let results: Vec<V> = results.iter().map(|&t| self.temp(t)).collect();
        let label = self.a.label();
        let mut dest = results.clone();
        if kind == Kind::Loop {
            // Its parameters in registers a branch back can set.
            dest = params.iter().map(|&t| self.temp(t)).collect();
            let given = self.stack.split_off(height);
            for &v in &given {
                self.push_noted(v);
            }
            for &d in dest.iter().rev() {
                self.store_to(d);
            }
            self.a.place(label, self.a.depth, true);
            // The loop's own copies: the registers change under them.
            for &d in &dest {
                let v = self.temp(d.ty());
                for r in d.refs() {
                    self.push_ref(r);
                }
                self.store_to(v);
                self.stack.push(v);
            }
        }
        let params = self.stack[height..].to_vec();
        self.frames.push(Frame {
            kind,
            label,
            otherwise: None,
            height,
            depth: self.a.depth,
            params,
            dest,
            results,
            dead: false,
        });
        Ok(())
    }
    fn condition(&mut self) -> (u8, u8) {
        let p = std::mem::replace(&mut self.pending, Pending::None);
        if let Pending::Cond(t, not) = p {
            self.pop();
            let (yes, no, _) = t.ops();
            return if not { (no, yes) } else { (yes, no) };
        }
        self.pop_real();
        (op::IFTRUE, op::IFFALSE)
    }
    fn operands(o: u8) -> i32 {
        if matches!(o, op::IFTRUE | op::IFFALSE) {
            -1
        } else {
            -2
        }
    }
    /// Leaves the topmost values where frame `at`'s label wants them and goes there; they
    /// stay noted (the caller drops them).
    fn go(&mut self, at: usize) {
        if at == 0 {
            return self.return_top();
        }
        let dest = self.frames[at].dest.clone();
        let from = self.stack.len() - dest.len();
        // All pushed, then all stored: a loop's may be each other's.
        let reals_on_top = self.stack[from..].iter().all(|v| matches!(v, V::Real(_)));
        if !reals_on_top {
            self.stash(dest.len());
            for i in from..self.stack.len() {
                for r in self.stack[i].refs().collect::<Vec<_>>() {
                    self.push_ref(r);
                }
            }
        }
        for &d in dest.iter().rev() {
            self.store_to(d);
        }
        let (label, depth) = (self.frames[at].label, self.frames[at].depth);
        while self.a.depth > depth {
            self.a.op(op::POP, -1);
        }
        self.a.branch(op::JUMP, label, 0);
    }
    /// Returns the topmost value.
    fn return_top(&mut self) {
        match self.result {
            None => self.a.op(op::RETURNVOID, 0),
            Some(_) => {
                match self.stack[self.stack.len() - 1] {
                    V::Real(_) => {}
                    V::One(_, r) => self.push_ref(r),
                    V::Two(l, h) => {
                        self.a.get(0);
                        self.push_ref(h);
                        let hi = self.pool.public("", "$hi");
                        self.a.op1(op::SETPROPERTY, hi, -2);
                        self.push_ref(l);
                    }
                }
                self.a.op(op::RETURNVALUE, -1);
            }
        }
    }
    /// Whether going to frame `at` is a branch and nothing else.
    fn plain(&self, at: usize) -> bool {
        let f = &self.frames[at];
        at > 0 && f.dest.is_empty() && f.depth == self.a.depth
    }
    fn arity(&self, at: usize) -> usize {
        self.frames[at].dest.len()
    }
    fn br_if(&mut self, depth: u32) {
        let at = self.frames.len() - 1 - depth as usize;
        let n = self.arity(at);
        if n > 0 {
            // The values out of the condition's way.
            self.settle();
            let c = self.pop_int_ref();
            self.stash(n);
            self.stack.push(V::One(ValType::I32, c));
        }
        let (yes, no) = self.condition();
        self.a.stack(Self::operands(yes));
        if self.plain(at) {
            let label = self.frames[at].label;
            return self.a.branch(yes, label, 0);
        }
        let skip = self.a.label();
        self.a.branch(no, skip, 0);
        let before = self.a.depth;
        self.go(at);
        self.a.place(skip, before, false);
    }
    fn br_table(&mut self, targets: &wasmparser::BrTable<'_>) -> Result<()> {
        let mut all = targets
            .targets()
            .collect::<wasmparser::Result<Vec<u32>>>()?;
        all.push(targets.default());
        let frames: Vec<usize> = (all.iter())
            .map(|&d| self.frames.len() - 1 - d as usize)
            .collect();
        let n = self.arity(frames[0]);
        if n > 0 {
            let c = self.pop_int_ref();
            self.stash(n);
            self.stack.push(V::One(ValType::I32, c));
        }
        self.pop_real();
        let before = self.a.depth - 1;
        // Ways that need more than a branch get a few instructions of their own.
        let mut stubs: Vec<(usize, Label)> = Vec::new();
        let mut labels = Vec::new();
        self.a.depth = before;
        for at in frames {
            labels.push(if self.plain(at) {
                self.frames[at].label
            } else if let Some(&(_, l)) = stubs.iter().find(|s| s.0 == at) {
                l
            } else {
                let l = self.a.label();
                stubs.push((at, l));
                l
            });
        }
        self.a.depth = before + 1;
        let default = labels.pop().expect("the default");
        if labels.is_empty() {
            labels.push(default);
        }
        self.a.switch(&labels, default);
        for (at, l) in stubs {
            self.a.place(l, before, false);
            self.go(at);
        }
        self.unreachable();
        Ok(())
    }
    fn start_else(&mut self) {
        let i = self.frames.len() - 1;
        if self.frames[i].dead {
            return;
        }
        if !self.dead {
            self.settle();
            self.go(i);
            self.unreachable();
        }
        let f = &mut self.frames[i];
        f.kind = Kind::Else;
        let (params, depth) = (f.params.clone(), f.depth);
        if let Some(l) = f.otherwise.take() {
            self.a.place(l, depth, false);
        }
        for &v in &params {
            self.claim(v);
        }
        self.stack.extend(params);
        self.dead = false;
    }
    fn end(&mut self) {
        let i = self.frames.len() - 1;
        if self.frames[i].dead {
            self.frames.pop();
            return;
        }
        if self.frames[i].kind == Kind::Function {
            if !self.dead {
                self.settle();
                self.return_top();
            }
            self.frames.pop();
            return;
        }
        if self.frames[i].results.is_empty()
            && let Some(l) = self.frames[i].otherwise.take()
        {
            self.settle();
            self.a.place(l, self.frames[i].depth, false);
            self.dead = false;
        }
        if self.frames[i].otherwise.is_some() {
            // An `if` without `else` hands its parameters on.
            self.start_else();
        }
        let f = self.frames.pop().expect("a block");
        if f.kind == Kind::Loop {
            // Falls out of its end: a loop's label is its start. Its values are its own.
            if !self.dead {
                self.settle();
                let n = f.results.len();
                self.stash(n);
                let from = self.stack.len() - n;
                for v in self.stack.split_off(from) {
                    self.push_noted(v);
                }
                for &r in f.results.iter().rev() {
                    self.store_to(r);
                }
            }
            for d in f.dest {
                self.free(d);
            }
            if self.dead {
                for r in f.results {
                    self.free(r);
                }
            } else {
                debug_assert_eq!(self.a.depth, f.depth);
                self.stack.extend(f.results);
            }
            return;
        }
        if !self.dead {
            self.settle();
            let n = f.results.len();
            let from = self.stack.len() - n;
            if n > 0 {
                self.stash(n);
                for v in self.stack.split_off(from) {
                    self.push_noted(v);
                }
                for &r in f.results.iter().rev() {
                    self.store_to(r);
                }
            }
            debug_assert_eq!(self.a.depth, f.depth);
        }
        if self.a.used(f.label) {
            self.a.place(f.label, f.depth, false);
            self.dead = false;
        }
        if self.dead {
            for r in f.results {
                self.free(r);
            }
        } else {
            self.stack.truncate(f.height);
            self.stack.extend(f.results);
        }
    }

    // ---- instructions ----------------------------------------------------------------------

    fn binary(&mut self, o: u8, either: bool, t: ValType) {
        self.pop_two(either);
        self.a.op(o, -1);
        self.real(t);
    }
    /// An `f32` or `f64` operation.
    fn float(&mut self, o: u8, either: bool, t: ValType) {
        self.binary(o, either, t);
        self.round(t);
    }
    fn round(&mut self, t: ValType) {
        if t == ValType::F32 {
            self.pending = Pending::Round;
        }
    }
    fn unary(&mut self, o: u8, t: ValType) {
        self.pop_real();
        self.a.op(o, 0);
        self.real(t);
    }
    fn add(&mut self, minus: bool) {
        // One more or less has instructions of its own.
        if let Some(V::One(_, Ref::Int(n @ (1 | -1)))) = self.stack.last().copied() {
            self.pop();
            let up = (n == 1) != minus;
            let o = if up { op::INCREMENT_I } else { op::DECREMENT_I };
            return self.unary(o, ValType::I32);
        }
        let o = if minus { op::SUBTRACT_I } else { op::ADD_I };
        self.binary(o, !minus, ValType::I32);
    }
    fn compare(&mut self, t: Test, not: bool) {
        let t = if self.pop_two(true) { t.swapped() } else { t };
        self.cond(t, not);
    }
    /// Pops two `i32`s as uints; true if they are the wrong way round.
    fn pop_two_unsigned(&mut self) -> bool {
        let b = self.pop();
        let a = self.pop();
        let unsigned = |f: &mut Self| f.a.op(op::CONVERT_U, 0);
        match (a, b) {
            (V::Real(_), V::Real(_)) => {
                unsigned(self);
                self.a.op(op::SWAP, 0);
                unsigned(self);
                true
            }
            (a, V::Real(_)) => {
                unsigned(self);
                self.push_noted(a);
                unsigned(self);
                true
            }
            (a, b) => {
                if !matches!(a, V::Real(_)) {
                    self.push_noted(a);
                }
                unsigned(self);
                self.push_noted(b);
                unsigned(self);
                false
            }
        }
    }
    fn compare_unsigned(&mut self, t: Test) {
        let t = if self.pop_two_unsigned() {
            t.swapped()
        } else {
            t
        };
        self.cond(t, false);
    }
    /// `i32` division or remainder.
    fn divide(&mut self, o: u8, unsigned: bool) {
        // The compiler has seen to 0 when it divides by a constant.
        let checked = !matches!(self.stack.last(), Some(V::One(_, Ref::Int(n))) if *n != 0);
        if checked {
            let r = self.pop_int_ref();
            self.push_ref(r);
            let ok = self.a.label();
            self.a.branch(op::IFTRUE, ok, -1);
            let depth = self.a.depth;
            self.trap("integer divide by zero");
            self.a.place(ok, depth, false);
            self.stack.push(V::One(ValType::I32, r));
        }
        if unsigned {
            if self.pop_two_unsigned() {
                self.a.op(op::SWAP, 0);
            }
        } else {
            self.pop_two(false);
        }
        self.a.op(o, -1);
        self.a.op(op::CONVERT_I, 0);
        self.int();
    }
    fn shift_right_unsigned(&mut self) {
        self.binary(op::URSHIFT, false, ValType::I32);
        self.a.op(op::CONVERT_I, 0);
    }
    fn rotate(&mut self, left: bool) {
        let n = self.pop_int_ref();
        let x = self.pop_int_ref();
        // Shifts take their distance modulo 32, so -n is 32 - n.
        let mut half = |o: u8, minus: bool| {
            self.push_ref(x);
            match n {
                Ref::Int(n) if minus => self.a.int(self.pool, n.wrapping_neg() & 31),
                n => {
                    self.push_ref(n);
                    if minus {
                        self.a.op(op::NEGATE_I, 0);
                    }
                }
            }
            self.a.op(o, -1);
        };
        half(op::LSHIFT, !left);
        half(op::URSHIFT, left);
        self.a.op(op::BITOR, -1);
        self.free_int(n);
        self.free_int(x);
        self.int();
    }

    /// Adds an instruction's offset to the address on top.
    fn offset(&mut self, offset: i32) {
        if offset != 0 {
            self.a.int(self.pool, offset);
            self.a.op(op::ADD_I, -1);
        }
    }
    fn push_address(&mut self, r: Ref, offset: i32) {
        if let Ref::Int(n) = r {
            return self.a.int(self.pool, n.wrapping_add(offset));
        }
        self.push_ref(r);
        self.offset(offset);
    }
    fn mem_offset(m: &MemArg) -> i32 {
        m.offset as u32 as i32
    }
    fn address(&mut self, m: &MemArg) {
        let offset = Self::mem_offset(m);
        match self.pop() {
            V::One(_, r) => {
                self.push_address(r, offset);
                self.free_int(r);
            }
            _ => self.offset(offset),
        }
    }
    /// A load of up to 32 bits, or an `f64`; `extend`: the sign extension after it.
    fn load(&mut self, m: &MemArg, o: u8, extend: Option<u8>, t: ValType) {
        self.address(m);
        self.a.op(o, 0);
        if let Some(e) = extend {
            self.a.op(e, 0);
        }
        self.real(t);
    }
    /// An `i64` load of up to 32 bits.
    fn load_long(&mut self, m: &MemArg, o: u8, extend: Option<u8>, signed: bool) {
        self.load(m, o, extend, ValType::I32);
        self.extend(signed);
    }
    fn extend(&mut self, signed: bool) {
        let l = self.pop_int_ref();
        if !signed {
            return self.stack.push(V::Two(l, Ref::Int(0)));
        }
        self.push_ref(l);
        self.a.int(self.pool, 31);
        self.a.op(op::RSHIFT, -1);
        let h = self.keep_top();
        self.stack.push(V::Two(l, h));
    }
    fn load64(&mut self, m: &MemArg) {
        let offset = Self::mem_offset(m);
        let (l, h);
        match self.pop() {
            V::One(_, r) => {
                self.push_address(r, offset);
                self.a.op(op::LI32, 0);
                l = self.keep_top();
                self.push_address(r, offset.wrapping_add(4));
                self.free_int(r);
            }
            _ => {
                self.a.op(op::DUP, 1);
                self.offset(offset);
                self.a.op(op::LI32, 0);
                l = self.keep_top();
                self.offset(offset.wrapping_add(4));
            }
        }
        self.a.op(op::LI32, 0);
        h = self.keep_top();
        self.stack.push(V::Two(l, h));
    }
    fn store(&mut self, m: &MemArg, o: u8) {
        let offset = Self::mem_offset(m);
        let v = self.pop();
        let a = self.pop();
        match (a, v) {
            (V::Real(_), V::Real(_)) => {
                self.a.op(op::SWAP, 0);
                self.offset(offset);
            }
            (V::Real(_), v) => {
                self.offset(offset);
                self.push_noted(v);
                self.a.op(op::SWAP, 0);
            }
            (a, v) => {
                if !matches!(v, V::Real(_)) {
                    self.push_noted(v);
                }
                if let V::One(_, r) = a {
                    self.push_address(r, offset);
                    self.free_int(r);
                }
            }
        }
        self.a.op(o, -2);
    }
    /// A store of an `i64`'s low bits.
    fn store_low(&mut self, m: &MemArg, o: u8) {
        self.wrap();
        self.store(m, o);
    }
    fn store64(&mut self, m: &MemArg) {
        let offset = Self::mem_offset(m);
        let (l, h) = self.pop64();
        let a = self.pop_int_ref();
        for (r, more) in [(l, 0), (h, 4)] {
            self.push_ref(r);
            self.push_address(a, offset.wrapping_add(more));
            self.a.op(op::SI32, -2);
        }
        self.free_int(a);
        self.free(V::Two(l, h));
    }

    /// An `i64`'s low half.
    fn wrap(&mut self) {
        let (l, h) = self.pop64();
        self.free_int(h);
        self.stack.push(V::One(ValType::I32, l));
    }
    fn bitwise64(&mut self, o: u8) {
        let (bl, bh) = self.pop64();
        let (al, ah) = self.pop64();
        let mut half = |a: Ref, b: Ref| {
            // Halves that are 0 or -1 are common: extended or shifted numbers, masks.
            let r = match (o, a, b) {
                (_, Ref::Int(a), Ref::Int(b)) => Ref::Int(match o {
                    op::BITAND => a & b,
                    op::BITOR => a | b,
                    _ => a ^ b,
                }),
                (op::BITAND, _, Ref::Int(0)) | (op::BITAND, Ref::Int(0), _) => Ref::Int(0),
                (op::BITAND, x, Ref::Int(-1)) | (op::BITAND, Ref::Int(-1), x) => x,
                (op::BITOR | op::BITXOR, x, Ref::Int(0)) => x,
                (op::BITOR | op::BITXOR, Ref::Int(0), x) => x,
                _ => {
                    self.push_ref(a);
                    self.push_ref(b);
                    self.a.op(o, -1);
                    self.keep_top()
                }
            };
            for x in [a, b] {
                if x != r {
                    self.free_int(x);
                }
            }
            r
        };
        let l = half(al, bl);
        let h = half(ah, bh);
        self.stack.push(V::Two(l, h));
    }
    /// Whether a < b as uints, as a Boolean on top.
    fn less_unsigned(&mut self, a: Ref, b: Ref) {
        for r in [a, b] {
            self.push_ref(r);
            self.a.op(op::CONVERT_U, 0);
        }
        self.a.op(op::LESSTHAN, -1);
    }
    fn add64(&mut self, minus: bool) {
        let (bl, bh) = self.pop64();
        let (al, ah) = self.pop64();
        let o = if minus { op::SUBTRACT_I } else { op::ADD_I };
        self.push_ref(al);
        self.push_ref(bl);
        self.a.op(o, -1);
        let l = self.keep_top();
        self.push_ref(ah);
        if bh != Ref::Int(0) {
            self.push_ref(bh);
            self.a.op(o, -1);
        }
        if bl != Ref::Int(0) {
            // The carry: a sum below an operand; the borrow: a below b.
            if minus {
                self.less_unsigned(al, bl);
            } else {
                self.less_unsigned(l, al);
            }
            self.a.op(op::CONVERT_I, 0);
            self.a.op(o, -1);
        }
        let h = self.keep_top();
        self.free(V::Two(al, ah));
        self.free(V::Two(bl, bh));
        self.stack.push(V::Two(l, h));
    }
    /// Leaves an int on top that is 0 when the two are equal.
    fn differ(&mut self, a: (Ref, Ref), b: (Ref, Ref)) {
        for (i, (a, b)) in [(a.0, b.0), (a.1, b.1)].into_iter().enumerate() {
            self.push_ref(a);
            if b != Ref::Int(0) {
                self.push_ref(b);
                self.a.op(op::BITXOR, -1);
            }
            if i == 1 {
                self.a.op(op::BITOR, -1);
            }
        }
        self.free(V::Two(a.0, a.1));
        self.free(V::Two(b.0, b.1));
    }
    fn equal64(&mut self, not: bool) {
        let b = self.pop64();
        let a = self.pop64();
        self.differ(a, b);
        self.cond(Test::True, !not);
    }
    /// `swap`: b < a; `not`: the opposite (so a <= b is not b < a).
    fn less64(&mut self, unsigned: bool, swap: bool, not: bool) {
        let mut b = self.pop64();
        let mut a = self.pop64();
        if swap {
            std::mem::swap(&mut a, &mut b);
        }
        let (high, done) = (self.a.label(), self.a.label());
        self.push_ref(a.1);
        self.push_ref(b.1);
        self.a.branch(op::IFNE, high, -2);
        let depth = self.a.depth;
        self.less_unsigned(a.0, b.0);
        self.a.branch(op::JUMP, done, 0);
        self.a.place(high, depth, false);
        if unsigned {
            self.less_unsigned(a.1, b.1);
        } else {
            self.push_ref(a.1);
            self.push_ref(b.1);
            self.a.op(op::LESSTHAN, -1);
        }
        self.a.place(done, depth + 1, false);
        self.free(V::Two(a.0, a.1));
        self.free(V::Two(b.0, b.1));
        self.cond(Test::True, not);
    }
    /// Shifts and rotations: the distance is an `i64` whose low half counts.
    fn shift64(&mut self, name: &str) {
        let (n, high) = self.pop64();
        self.free_int(high);
        let Ref::Int(k) = n else {
            self.stack.push(V::One(ValType::I32, n));
            return self.help(name, 2, Some(ValType::I64));
        };
        let k = k & 63;
        if k == 0 {
            return;
        }
        let (l, h) = self.pop64();
        // A half shifted by `n`, or 0 distance: as it is.
        let part = |f: &mut Self, r: Ref, o: u8, n: i32| {
            f.push_ref(r);
            if n != 0 {
                f.a.int(f.pool, n);
                f.a.op(o, -1);
            }
        };
        let both = |f: &mut Self, a: Ref, up: i32, b: Ref| {
            part(f, a, op::LSHIFT, up);
            part(f, b, op::URSHIFT, 32 - up);
            f.a.op(op::BITOR, -1);
            f.keep_top()
        };
        let one = |f: &mut Self, r: Ref, o: u8, n: i32| {
            part(f, r, o, n);
            if o == op::URSHIFT {
                f.a.op(op::CONVERT_I, 0);
            }
            f.keep_top()
        };
        let v = match name {
            "$shl" if k >= 32 => V::Two(Ref::Int(0), one(self, l, op::LSHIFT, k - 32)),
            "$shl" => V::Two(one(self, l, op::LSHIFT, k), both(self, h, k, l)),
            "$shru" if k >= 32 => V::Two(one(self, h, op::URSHIFT, k - 32), Ref::Int(0)),
            "$shru" => V::Two(both(self, h, 32 - k, l), one(self, h, op::URSHIFT, k)),
            "$shrs" if k >= 32 => V::Two(
                one(self, h, op::RSHIFT, k - 32),
                one(self, h, op::RSHIFT, 31),
            ),
            "$shrs" => V::Two(both(self, h, 32 - k, l), one(self, h, op::RSHIFT, k)),
            _ => {
                let k = if name == "$rotl" { k } else { 64 - k };
                let (l, h) = if k >= 32 { (h, l) } else { (l, h) };
                match k & 31 {
                    0 => V::Two(one(self, l, 0, 0), one(self, h, 0, 0)),
                    k => V::Two(both(self, l, k, h), both(self, h, k, l)),
                }
            }
        };
        self.free(V::Two(l, h));
        self.stack.push(v);
    }

    fn reinterpret(&mut self, to: ValType, store: u8, load: u8) {
        self.pop_real();
        self.scratch(0);
        self.a.op(store, -2);
        self.scratch(0);
        self.a.op(load, 0);
        self.real(to);
    }

    fn select(&mut self) {
        let (yes, no) = self.condition();
        self.a.stack(Self::operands(yes));
        let b = self.pop();
        let a = self.pop();
        let t = a.ty();
        let skip = self.a.label();
        let (ra, rb) = (matches!(a, V::Real(_)), matches!(b, V::Real(_)));
        let push = |f: &mut Self, v: V| {
            for r in v.refs() {
                f.push_ref(r);
            }
        };
        match (ra, rb) {
            (true, true) => {
                // The one not wanted goes.
                self.a.branch(no, skip, 0);
                self.a.op(op::SWAP, 0);
                self.a.place(skip, self.a.depth, false);
                // On top is now the one that is wanted: a if it was swapped up, else b.
                self.a.op(op::SWAP, 0);
                self.a.op(op::POP, -1);
            }
            (true, false) | (false, true) => {
                self.a.branch(if ra { yes } else { no }, skip, 0);
                self.a.op(op::POP, -1);
                push(self, if ra { b } else { a });
                self.a.place(skip, self.a.depth, false);
            }
            (false, false) => {
                let other = self.a.label();
                self.a.branch(no, other, 0);
                let depth = self.a.depth;
                push(self, a);
                self.a.branch(op::JUMP, skip, 0);
                self.a.place(other, depth, false);
                push(self, b);
                self.a.place(skip, self.a.depth, false);
            }
        }
        self.free(a);
        self.free(b);
        if t == ValType::I64 {
            let v = self.temp(t);
            self.store_to(v);
            self.stack.push(v);
        } else {
            self.real(t);
        }
    }

    fn local_get(&mut self, i: u32) {
        let (r, t) = self.locals[i as usize];
        self.stack.push(match t {
            ValType::I64 => V::Two(Ref::Local(r), Ref::Local(r + 1)),
            t => V::One(t, Ref::Local(r)),
        });
    }
    fn local_set(&mut self, i: u32) {
        let (r, t) = self.locals[i as usize];
        let v = self.pop();
        for k in 0..width(t) {
            self.detach(r + k);
        }
        if !matches!(v, V::Real(_)) {
            self.push_noted(v);
        }
        for k in (0..width(t)).rev() {
            self.a.set(r + k);
        }
    }
    fn global(&mut self, i: u32, set: bool) {
        let t = self.m.globals[i as usize].ty;
        let names = [format!("g{i}"), format!("g{i}h")];
        let names = &names[..width(t) as usize];
        if !set {
            for n in names {
                let n = self.pool.private(n);
                self.a.this_get(n);
            }
            if t == ValType::I64 {
                let v = self.temp(t);
                self.store_to(v);
                self.stack.push(v);
            } else {
                self.real(t);
            }
            return;
        }
        let v = self.pop();
        self.a.get(0);
        if let V::Real(_) = v {
            self.a.op(op::SWAP, 0);
            let n = self.pool.private(&names[0]);
            return self.a.op1(op::SETPROPERTY, n, -2);
        }
        for (k, (r, n)) in v.refs().zip(names).enumerate() {
            if k > 0 {
                self.a.get(0);
            }
            self.push_ref(r);
            let n = self.pool.private(n);
            self.a.op1(op::SETPROPERTY, n, -2);
        }
        self.free(v);
    }

    fn mul64(&mut self) {
        let name = self.pool.private(MUL64);
        self.call(name, 2, Some(ValType::I64), &[]);
    }
    fn call_to_int(&mut self, name: &str, unsigned: bool, t: ValType) {
        let name = self.pool.public("", name);
        self.call(name, 1, Some(t), &[unsigned]);
    }
    /// An `i64` as a Number.
    fn number_from_long(&mut self, unsigned: bool, single: bool) {
        if single {
            let name = self.pool.public("", "$forFloat");
            self.call(name, 1, Some(ValType::F32), &[unsigned]);
            self.a.op(op::CONVERT_D, 0);
            return self.round(ValType::F32);
        }
        let (l, h) = self.pop64();
        self.push_ref(h);
        if unsigned {
            self.a.op(op::CONVERT_U, 0);
        }
        self.a.double(self.pool, 4294967296f64.to_bits());
        self.a.op(op::MULTIPLY, -1);
        self.push_ref(l);
        self.a.op(op::CONVERT_U, 0);
        self.a.op(op::ADD, -1);
        self.a.op(op::CONVERT_D, 0);
        self.free(V::Two(l, h));
        self.real(ValType::F64);
    }

    fn operator(&mut self, o: &Operator<'_>) -> Result<()> {
        use Operator as O;
        use ValType::{F32, F64, I32, I64};
        if self.dead {
            match o {
                O::Block { .. } | O::Loop { .. } | O::If { .. } => {
                    self.block(Kind::Block, BlockType::Empty)?
                }
                O::Else => self.start_else(),
                O::End => self.end(),
                _ => {}
            }
            return Ok(());
        }
        // These take a comparison or an unrounded number as it is.
        match (o, self.pending) {
            (
                O::BrIf { .. }
                | O::If { .. }
                | O::Select
                | O::TypedSelect { .. }
                | O::I32Eqz
                | O::Nop,
                Pending::Cond(..),
            )
            | (O::F32Store { .. } | O::F32DemoteF64, Pending::Round) => {}
            _ => self.settle(),
        }
        match o {
            O::Nop => {}
            O::Unreachable => {
                self.trap("unreachable");
                self.unreachable();
            }
            O::Block { blockty } => self.block(Kind::Block, *blockty)?,
            O::Loop { blockty } => self.block(Kind::Loop, *blockty)?,
            O::If { blockty } => {
                let below = self.stack.len() - 1 - self.signature(*blockty)?.0.len();
                let quiet = |(i, v): (usize, &V)| {
                    !(i >= below && matches!(v, V::Real(_)))
                        && !v.refs().any(|r| matches!(r, Ref::Local(_)))
                };
                let n = self.stack.len() - 1;
                if self.stack[..n].iter().enumerate().all(quiet) {
                    // Starting the block takes no code: the test can be the branch's.
                    let (yes, no) = self.condition();
                    let l = self.a.label();
                    self.a.branch(no, l, Self::operands(yes));
                    self.block(Kind::If, *blockty)?;
                    if let Some(f) = self.frames.last_mut() {
                        f.otherwise = Some(l);
                    }
                    return Ok(());
                }
                // The block starts first, so what is below is in place on both ways.
                self.settle();
                let c = match self.pop() {
                    V::Real(_) => self.keep_top(),
                    V::One(_, r) => r,
                    V::Two(..) => unreachable!("an i32"),
                };
                self.block(Kind::If, *blockty)?;
                let l = self.a.label();
                self.push_ref(c);
                self.free_int(c);
                self.a.branch(op::IFFALSE, l, -1);
                if let Some(f) = self.frames.last_mut() {
                    f.otherwise = Some(l);
                }
            }
            O::Else => self.start_else(),
            O::End => self.end(),
            O::Br { relative_depth } => {
                self.go(self.frames.len() - 1 - *relative_depth as usize);
                self.unreachable();
            }
            O::BrIf { relative_depth } => self.br_if(*relative_depth),
            O::BrTable { targets } => self.br_table(targets)?,
            O::Return => {
                self.return_top();
                self.unreachable();
            }
            O::Call { function_index } => {
                let t = self.m.func_type(*function_index);
                let (n, result) = (t.params().len(), t.results().first().copied());
                let name = self.pool.private(&format!("f{function_index}"));
                self.call(name, n, result, &[]);
            }
            O::CallIndirect {
                type_index,
                table_index,
            } => {
                let t = self.m.canonical(*type_index);
                let ty = &self.m.types[t as usize];
                let (n, result) = (ty.params().len(), ty.results().first().copied());
                let name = self.pool.private(&format!("t{table_index}_{t}"));
                self.call(name, n + 1, result, &[]);
            }
            O::Drop => match self.pop() {
                V::Real(_) => self.a.op(op::POP, -1),
                v => self.free(v),
            },
            O::Select | O::TypedSelect { .. } => self.select(),
            O::LocalGet { local_index } => self.local_get(*local_index),
            O::LocalSet { local_index } => self.local_set(*local_index),
            O::LocalTee { local_index } => {
                self.local_set(*local_index);
                self.local_get(*local_index);
            }
            O::GlobalGet { global_index } => self.global(*global_index, false),
            O::GlobalSet { global_index } => self.global(*global_index, true),

            O::I32Const { value } => self.stack.push(V::One(I32, Ref::Int(*value))),
            O::I64Const { value } => (self.stack).push(V::Two(
                Ref::Int(*value as i32),
                Ref::Int((*value >> 32) as i32),
            )),
            O::F32Const { value } => {
                let bits = f64::from(f32::from_bits(value.bits())).to_bits();
                self.stack.push(V::One(F32, Ref::Double(bits)));
            }
            O::F64Const { value } => (self.stack).push(V::One(F64, Ref::Double(value.bits()))),

            O::I32Load { memarg } => self.load(memarg, op::LI32, None, I32),
            O::I32Load8U { memarg } => self.load(memarg, op::LI8, None, I32),
            O::I32Load8S { memarg } => self.load(memarg, op::LI8, Some(op::SXI8), I32),
            O::I32Load16U { memarg } => self.load(memarg, op::LI16, None, I32),
            O::I32Load16S { memarg } => self.load(memarg, op::LI16, Some(op::SXI16), I32),
            O::F32Load { memarg } => self.load(memarg, op::LF32, None, F32),
            O::F64Load { memarg } => self.load(memarg, op::LF64, None, F64),
            O::I64Load { memarg } => self.load64(memarg),
            O::I64Load8U { memarg } => self.load_long(memarg, op::LI8, None, false),
            O::I64Load8S { memarg } => self.load_long(memarg, op::LI8, Some(op::SXI8), true),
            O::I64Load16U { memarg } => self.load_long(memarg, op::LI16, None, false),
            O::I64Load16S { memarg } => self.load_long(memarg, op::LI16, Some(op::SXI16), true),
            O::I64Load32U { memarg } => self.load_long(memarg, op::LI32, None, false),
            O::I64Load32S { memarg } => self.load_long(memarg, op::LI32, None, true),
            O::I32Store { memarg } => self.store(memarg, op::SI32),
            O::I32Store8 { memarg } => self.store(memarg, op::SI8),
            O::I32Store16 { memarg } => self.store(memarg, op::SI16),
            O::F32Store { memarg } => {
                self.pending = Pending::None;
                self.store(memarg, op::SF32);
            }
            O::F64Store { memarg } => self.store(memarg, op::SF64),
            O::I64Store { memarg } => self.store64(memarg),
            O::I64Store8 { memarg } => self.store_low(memarg, op::SI8),
            O::I64Store16 { memarg } => self.store_low(memarg, op::SI16),
            O::I64Store32 { memarg } => self.store_low(memarg, op::SI32),
            O::MemorySize { .. } => self.help("$size", 0, Some(I32)),
            O::MemoryGrow { .. } => self.help("$grow", 1, Some(I32)),
            O::MemoryCopy { .. } => self.help("$copy", 3, None),
            O::MemoryFill { .. } => self.help("$fill", 3, None),

            O::I32Eqz => match self.pending {
                Pending::Cond(t, not) => self.pending = Pending::Cond(t, !not),
                _ => {
                    self.pop_real();
                    self.cond(Test::True, true);
                }
            },
            O::I32Eq => self.compare(Test::Eq, false),
            O::I32Ne => self.compare(Test::Eq, true),
            O::I32LtS => self.compare(Test::Lt, false),
            O::I32LeS => self.compare(Test::Le, false),
            O::I32GtS => self.compare(Test::Gt, false),
            O::I32GeS => self.compare(Test::Ge, false),
            O::I32LtU => self.compare_unsigned(Test::Lt),
            O::I32LeU => self.compare_unsigned(Test::Le),
            O::I32GtU => self.compare_unsigned(Test::Gt),
            O::I32GeU => self.compare_unsigned(Test::Ge),
            O::F32Eq | O::F64Eq => self.compare(Test::Eq, false),
            O::F32Ne | O::F64Ne => self.compare(Test::Eq, true),
            O::F32Lt | O::F64Lt => self.compare(Test::Lt, false),
            O::F32Le | O::F64Le => self.compare(Test::Le, false),
            O::F32Gt | O::F64Gt => self.compare(Test::Gt, false),
            O::F32Ge | O::F64Ge => self.compare(Test::Ge, false),

            O::I32Clz => self.help("$clz", 1, Some(I32)),
            O::I32Ctz => self.help("$ctz", 1, Some(I32)),
            O::I32Popcnt => self.help("$popcnt", 1, Some(I32)),
            O::I32Add => self.add(false),
            O::I32Sub => self.add(true),
            O::I32Mul => self.binary(op::MULTIPLY_I, true, I32),
            O::I32DivS => self.divide(op::DIVIDE, false),
            O::I32DivU => self.divide(op::DIVIDE, true),
            O::I32RemS => self.divide(op::MODULO, false),
            O::I32RemU => self.divide(op::MODULO, true),
            O::I32And => self.binary(op::BITAND, true, I32),
            O::I32Or => self.binary(op::BITOR, true, I32),
            O::I32Xor => self.binary(op::BITXOR, true, I32),
            O::I32Shl => self.binary(op::LSHIFT, false, I32),
            O::I32ShrS => self.binary(op::RSHIFT, false, I32),
            O::I32ShrU => self.shift_right_unsigned(),
            O::I32Rotl => self.rotate(true),
            O::I32Rotr => self.rotate(false),
            O::I32Extend8S => self.unary(op::SXI8, I32),
            O::I32Extend16S => self.unary(op::SXI16, I32),

            O::I64Eqz => {
                self.stack.push(V::Two(Ref::Int(0), Ref::Int(0)));
                self.equal64(false);
            }
            O::I64Eq => self.equal64(false),
            O::I64Ne => self.equal64(true),
            O::I64LtS => self.less64(false, false, false),
            O::I64LtU => self.less64(true, false, false),
            O::I64GtS => self.less64(false, true, false),
            O::I64GtU => self.less64(true, true, false),
            O::I64LeS => self.less64(false, true, true),
            O::I64LeU => self.less64(true, true, true),
            O::I64GeS => self.less64(false, false, true),
            O::I64GeU => self.less64(true, false, true),
            O::I64Clz => self.help("$clz64", 1, Some(I64)),
            O::I64Ctz => self.help("$ctz64", 1, Some(I64)),
            O::I64Popcnt => self.help("$popcnt64", 1, Some(I64)),
            O::I64Add => self.add64(false),
            O::I64Sub => self.add64(true),
            O::I64Mul => self.mul64(),
            O::I64DivS => self.help("$divs", 2, Some(I64)),
            O::I64DivU => self.help("$divu", 2, Some(I64)),
            O::I64RemS => self.help("$rems", 2, Some(I64)),
            O::I64RemU => self.help("$remu", 2, Some(I64)),
            O::I64And => self.bitwise64(op::BITAND),
            O::I64Or => self.bitwise64(op::BITOR),
            O::I64Xor => self.bitwise64(op::BITXOR),
            O::I64Shl => self.shift64("$shl"),
            O::I64ShrS => self.shift64("$shrs"),
            O::I64ShrU => self.shift64("$shru"),
            O::I64Rotl => self.shift64("$rotl"),
            O::I64Rotr => self.shift64("$rotr"),
            O::I32WrapI64 => self.wrap(),
            O::I64ExtendI32S => self.extend(true),
            O::I64ExtendI32U => self.extend(false),
            O::I64Extend8S | O::I64Extend16S | O::I64Extend32S => {
                self.wrap();
                match o {
                    O::I64Extend8S => self.unary(op::SXI8, I32),
                    O::I64Extend16S => self.unary(op::SXI16, I32),
                    _ => {}
                }
                self.extend(true);
            }

            O::F32Neg => self.unary(op::NEGATE, F32),
            O::F64Neg => self.unary(op::NEGATE, F64),
            O::F32Abs | O::F64Abs => self.math("abs", 1),
            O::F32Ceil | O::F64Ceil => self.math("ceil", 1),
            O::F32Floor | O::F64Floor => self.math("floor", 1),
            O::F32Trunc => self.help("$trunc", 1, Some(F32)),
            O::F64Trunc => self.help("$trunc", 1, Some(F64)),
            O::F32Nearest => self.help("$nearest", 1, Some(F32)),
            O::F64Nearest => self.help("$nearest", 1, Some(F64)),
            O::F32Sqrt => {
                self.math("sqrt", 1);
                self.round(F32);
            }
            O::F64Sqrt => self.math("sqrt", 1),
            O::F32Add => self.float(op::ADD, true, F32),
            O::F64Add => self.float(op::ADD, true, F64),
            O::F32Sub => self.float(op::SUBTRACT, false, F32),
            O::F64Sub => self.float(op::SUBTRACT, false, F64),
            O::F32Mul => self.float(op::MULTIPLY, true, F32),
            O::F64Mul => self.float(op::MULTIPLY, true, F64),
            O::F32Div => self.float(op::DIVIDE, false, F32),
            O::F64Div => self.float(op::DIVIDE, false, F64),
            O::F32Min | O::F64Min => self.math("min", 2),
            O::F32Max | O::F64Max => self.math("max", 2),
            O::F32Copysign => self.help("$copysign", 2, Some(F32)),
            O::F64Copysign => self.help("$copysign", 2, Some(F64)),

            O::I32TruncF32S | O::I32TruncF64S => self.call_to_int("$toInt", false, I32),
            O::I32TruncF32U | O::I32TruncF64U => self.call_to_int("$toInt", true, I32),
            O::I32TruncSatF32S | O::I32TruncSatF64S => self.call_to_int("$satInt", false, I32),
            O::I32TruncSatF32U | O::I32TruncSatF64U => self.call_to_int("$satInt", true, I32),
            O::I64TruncF32S | O::I64TruncF64S => self.call_to_int("$toInt64", false, I64),
            O::I64TruncF32U | O::I64TruncF64U => self.call_to_int("$toInt64", true, I64),
            O::I64TruncSatF32S | O::I64TruncSatF64S => self.call_to_int("$satInt64", false, I64),
            O::I64TruncSatF32U | O::I64TruncSatF64U => self.call_to_int("$satInt64", true, I64),
            O::F64ConvertI32S => self.unary(op::CONVERT_D, F64),
            O::F32ConvertI32S => {
                self.unary(op::CONVERT_D, F32);
                self.round(F32);
            }
            O::F64ConvertI32U | O::F32ConvertI32U => {
                let t = if matches!(o, O::F64ConvertI32U) {
                    F64
                } else {
                    F32
                };
                self.unary(op::CONVERT_U, t);
                self.a.op(op::CONVERT_D, 0);
                self.round(t);
            }
            O::F64ConvertI64S => self.number_from_long(false, false),
            O::F64ConvertI64U => self.number_from_long(true, false),
            O::F32ConvertI64S => self.number_from_long(false, true),
            O::F32ConvertI64U => self.number_from_long(true, true),
            O::F64PromoteF32 | O::F32DemoteF64 => {
                // Both are Numbers; the smaller is rounded.
                let v = self.pop();
                let t = if matches!(o, O::F64PromoteF32) {
                    F64
                } else {
                    F32
                };
                if t == F64 && !matches!(v, V::Real(_)) {
                    if let V::One(_, r) = v {
                        self.stack.push(V::One(t, r));
                    }
                } else {
                    if !matches!(v, V::Real(_)) {
                        self.push_noted(v);
                    }
                    self.real(t);
                    self.round(t);
                }
            }
            O::I32ReinterpretF32 => self.reinterpret(I32, op::SF32, op::LI32),
            O::F32ReinterpretI32 => self.reinterpret(F32, op::SI32, op::LF32),
            O::F64ReinterpretI64 => {
                let (l, h) = self.pop64();
                for (r, at) in [(l, 0), (h, 4)] {
                    self.push_ref(r);
                    self.scratch(at);
                    self.a.op(op::SI32, -2);
                }
                self.free(V::Two(l, h));
                self.scratch(0);
                self.a.op(op::LF64, 0);
                self.real(F64);
            }
            O::I64ReinterpretF64 => {
                self.pop_real();
                self.scratch(0);
                self.a.op(op::SF64, -2);
                let [l, h] = [0, 4].map(|at| {
                    self.scratch(at);
                    self.a.op(op::LI32, 0);
                    self.keep_top()
                });
                self.stack.push(V::Two(l, h));
            }
            o => return unsupported(format!("the instruction {o:?}")),
        }
        Ok(())
    }
}

/// The module's 64-bit multiplication.
pub(crate) const MUL64: &str = "mul64";

/// Its body: (al, ah, bl, bh) in registers 1 to 4. In bytecode, as ActionScript has no
/// 32-bit multiplication that wraps.
pub(crate) fn mul64(pool: &mut Pool, info: MethodInfo) -> u32 {
    let mut a = Asm::default();
    let hi = pool.public("", "$hi");
    // 5: a0, 6: a1, 7: b0, 8: b1 (16-bit digits); 9: a0*b0, 10: the middle.
    for (from, low) in [(1, 5), (3, 7)] {
        a.get(from);
        a.int(pool, 0xffff);
        a.op(op::BITAND, -1);
        a.set(low);
        a.get(from);
        a.int(pool, 16);
        a.op(op::URSHIFT, -1);
        a.op(op::CONVERT_I, 0);
        a.set(low + 1);
    }
    let mul = |a: &mut Asm, x: u32, y: u32| {
        a.get(x);
        a.get(y);
        a.op(op::MULTIPLY_I, -1);
    };
    let high = |a: &mut Asm, pool: &mut Pool| {
        a.int(pool, 16);
        a.op(op::URSHIFT, -1);
        a.op(op::CONVERT_I, 0);
    };
    mul(&mut a, 5, 7);
    a.set(9);
    // 10 = a1*b0 + (a0*b0 >>> 16): fits 32 bits.
    mul(&mut a, 6, 7);
    a.get(9);
    high(&mut a, pool);
    a.op(op::ADD_I, -1);
    a.set(10);
    // 11 = a0*b1 + (10 & 0xffff): fits too.
    mul(&mut a, 5, 8);
    a.get(10);
    a.int(pool, 0xffff);
    a.op(op::BITAND, -1);
    a.op(op::ADD_I, -1);
    a.set(11);
    a.get(0);
    mul(&mut a, 6, 8);
    for r in [10, 11] {
        a.get(r);
        high(&mut a, pool);
        a.op(op::ADD_I, -1);
    }
    for (x, y) in [(1, 4), (2, 3)] {
        mul(&mut a, x, y);
        a.op(op::ADD_I, -1);
    }
    a.op1(op::SETPROPERTY, hi, -2);
    a.get(11);
    a.int(pool, 16);
    a.op(op::LSHIFT, -1);
    a.get(9);
    a.int(pool, 0xffff);
    a.op(op::BITAND, -1);
    a.op(op::BITOR, -1);
    a.op(op::RETURNVALUE, -1);
    pool.body(info, a, 12)
}
