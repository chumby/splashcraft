//! Intermediate action lists and their assembly into AVM1 bytes: labels, push merging, the
//! constant pool, and the sizes of functions, `with`, `try` and `ifFrameLoaded` blocks.

use crate::avm1::{self, PushValue, op};
use std::collections::HashMap;

pub type Label = u32;

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Str(String),
    Int(i32),
    Double(f64),
    Float(f32),
    Bool(bool),
    Null,
    Undef,
    Reg(u8),
}

#[derive(Clone, Debug)]
pub struct FuncHeader {
    pub name: String,
    /// `Some` for DefineFunction2.
    pub v2: Option<Func2>,
    /// DefineFunction parameter names (v1), or (register, name) for v2.
    pub params: Vec<(u8, String)>,
}

#[derive(Clone, Debug)]
pub struct Func2 {
    pub nregs: u8,
    pub flags: u16,
}

#[derive(Clone, Debug)]
pub enum CatchVar {
    Name(String),
    Reg(u8),
}

#[derive(Clone, Debug)]
pub enum Ins {
    Op(u8),
    Push(Vec<Val>),
    /// An action with a fixed body.
    Act(u8, Vec<u8>),
    Jump(Label),
    If(Label),
    Label(Label),
    Function(Box<FuncHeader>, Vec<Ins>),
    With(Vec<Ins>),
    Try {
        var: CatchVar,
        body: Vec<Ins>,
        catch: Option<Vec<Ins>>,
        finally: Option<Vec<Ins>>,
    },
    WaitForFrame(u16, Vec<Ins>),
    WaitForFrame2(Vec<Ins>),
    /// Permit debugging: where a source line's code starts (no bytes; noted for the SWD).
    Line(crate::diag::Pos),
}

/// Merges adjacent pushes (no label between them), recursively.
pub fn merge_pushes(list: &mut Vec<Ins>) {
    let mut out: Vec<Ins> = Vec::with_capacity(list.len());
    for ins in list.drain(..) {
        let ins = match ins {
            Ins::Function(h, mut b) => {
                merge_pushes(&mut b);
                Ins::Function(h, b)
            }
            Ins::With(mut b) => {
                merge_pushes(&mut b);
                Ins::With(b)
            }
            Ins::Try {
                var,
                mut body,
                mut catch,
                mut finally,
            } => {
                merge_pushes(&mut body);
                if let Some(c) = &mut catch {
                    merge_pushes(c);
                }
                if let Some(f) = &mut finally {
                    merge_pushes(f);
                }
                Ins::Try {
                    var,
                    body,
                    catch,
                    finally,
                }
            }
            Ins::WaitForFrame(f, mut b) => {
                merge_pushes(&mut b);
                Ins::WaitForFrame(f, b)
            }
            Ins::WaitForFrame2(mut b) => {
                merge_pushes(&mut b);
                Ins::WaitForFrame2(b)
            }
            other => other,
        };
        // Over line notes too, which then follow the merged push.
        if let Ins::Push(v) = &ins {
            let lines = out
                .iter()
                .rev()
                .take_while(|i| matches!(i, Ins::Line(_)))
                .count();
            let at = out.len() - lines;
            if let Some(Ins::Push(prev)) = at.checked_sub(1).and_then(|k| out.get_mut(k)) {
                prev.extend(v.iter().cloned());
                continue;
            }
        }
        out.push(ins);
    }
    *list = out;
}

fn visit_strings(list: &[Ins], f: &mut dyn FnMut(&str)) {
    for ins in list {
        match ins {
            Ins::Push(v) => {
                for x in v {
                    if let Val::Str(s) = x {
                        f(s);
                    }
                }
            }
            Ins::Function(_, b)
            | Ins::With(b)
            | Ins::WaitForFrame(_, b)
            | Ins::WaitForFrame2(b) => visit_strings(b, f),
            Ins::Try {
                body,
                catch,
                finally,
                ..
            } => {
                visit_strings(body, f);
                if let Some(c) = catch {
                    visit_strings(c, f);
                }
                if let Some(c) = finally {
                    visit_strings(c, f);
                }
            }
            _ => {}
        }
    }
}

/// The constant pool for an action list: when some string is pushed more than once, every
/// pushed string, in order of first use; otherwise none.
pub fn build_pool(list: &[Ins]) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let mut count: HashMap<String, u32> = HashMap::new();
    visit_strings(list, &mut |s| {
        let c = count.entry(s.to_string()).or_insert(0);
        if *c == 0 {
            order.push(s.to_string());
        }
        *c += 1;
    });
    if count.values().any(|&c| c > 1) {
        // The pool's index is 16 bits; strings past that stay inline.
        order.truncate(65535);
        // The action's size is 16 bits too.
        let mut size = 2;
        let fit = order.iter().take_while(|s| {
            size += s.len() + 1;
            size <= usize::from(u16::MAX)
        });
        let n = fit.count();
        order.truncate(n);
        order
    } else {
        Vec::new()
    }
}

/// Encodes strings for the target SWF version: UTF-8 from SWF 6, Latin-1 where possible before.
pub fn encode_str(s: &str, version: u8) -> Vec<u8> {
    if version >= 6 || s.chars().any(|c| c as u32 > 255) {
        s.as_bytes().to_vec()
    } else {
        s.chars().map(|c| c as u8).collect()
    }
}

struct Asm<'a> {
    out: Vec<u8>,
    labels: HashMap<Label, usize>,
    /// (position of the 16-bit offset, offset from which it counts, label)
    fixups: Vec<(usize, usize, Label)>,
    pool: &'a HashMap<String, u16>,
    version: u8,
    /// `Ins::Line`s and where they fell in `out`.
    lines: Vec<(crate::diag::Pos, usize)>,
    /// Blocks longer than their 16-bit size or jump can say.
    too_long: Vec<TooLong>,
}

/// A block of actions too long for the format: what it is and where its action is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong {
    pub what: &'static str,
    /// The most it can be, in KB.
    pub kb: u32,
    pub at: usize,
}

/// What [`assemble_all`] makes.
#[derive(Debug, Default)]
pub struct Assembled {
    pub bytes: Vec<u8>,
    /// Where each `Ins::Line` fell in the bytes.
    pub lines: Vec<(crate::diag::Pos, usize)>,
    /// The blocks that don't fit (the bytes are as legacy 5.5 writes them, their sizes wrapped,
    /// without a word).
    pub too_long: Vec<TooLong>,
}

impl Asm<'_> {
    fn val(&self, v: &Val) -> PushValue {
        match v {
            Val::Str(s) => match self.pool.get(s) {
                Some(&i) => PushValue::Const(i),
                None => PushValue::Str(encode_str(s, self.version)),
            },
            Val::Int(i) => PushValue::Int(*i),
            Val::Double(d) => PushValue::Double(*d),
            Val::Float(f) => PushValue::Float(*f),
            Val::Bool(b) => PushValue::Bool(*b),
            Val::Null => PushValue::Null,
            Val::Undef => PushValue::Undefined,
            Val::Reg(r) => PushValue::Reg(*r),
        }
    }

    fn cstr(&mut self, b: &mut Vec<u8>, s: &str) {
        b.extend(encode_str(s, self.version));
        b.push(0);
    }

    /// Writes an action whose body ends with a 16-bit size, patched after the block.
    fn block_start(&mut self, code: u8, mut body: Vec<u8>) -> usize {
        body.extend_from_slice(&[0, 0]);
        avm1::write_action(&mut self.out, code, &body);
        self.out.len() - 2
    }

    fn patch_size(&mut self, at: usize, what: &'static str) {
        let size = self.out.len() - (at + 2);
        self.fits(size, what, at);
        self.out[at..at + 2].copy_from_slice(&(size as u16).to_le_bytes());
    }

    fn fits(&mut self, size: usize, what: &'static str, at: usize) {
        if size > usize::from(u16::MAX) {
            self.too_long.push(TooLong { what, kb: 64, at });
        }
    }

    fn list(&mut self, list: &[Ins]) {
        for ins in list {
            self.ins(ins);
        }
    }

    fn ins(&mut self, ins: &Ins) {
        match ins {
            Ins::Op(c) => self.out.push(*c),
            Ins::Push(v) => {
                let mut b = Vec::new();
                for x in v {
                    let mut one = Vec::new();
                    self.val(x).encode(&mut one);
                    // More values than one push can hold go in the next.
                    if b.len() + one.len() > usize::from(u16::MAX) {
                        avm1::write_action(&mut self.out, op::PUSH, &b);
                        b.clear();
                    }
                    b.append(&mut one);
                }
                avm1::write_action(&mut self.out, op::PUSH, &b);
            }
            Ins::Act(c, b) => avm1::write_action(&mut self.out, *c, b),
            Ins::Jump(l) | Ins::If(l) => {
                let c = if matches!(ins, Ins::Jump(_)) {
                    op::JUMP
                } else {
                    op::IF
                };
                avm1::write_action(&mut self.out, c, &[0, 0]);
                let at = self.out.len() - 2;
                self.fixups.push((at, self.out.len(), *l));
            }
            Ins::Label(l) => {
                self.labels.insert(*l, self.out.len());
            }
            Ins::Line(p) => self.lines.push((*p, self.out.len())),
            Ins::Function(h, body) => {
                let mut b = Vec::new();
                self.cstr(&mut b, &h.name);
                b.extend_from_slice(&(h.params.len() as u16).to_le_bytes());
                match &h.v2 {
                    None => {
                        for (_, p) in &h.params {
                            self.cstr(&mut b, p);
                        }
                        let at = self.block_start(op::DEFINE_FUNCTION, b);
                        self.list(body);
                        self.patch_size(at, "function");
                    }
                    Some(f2) => {
                        b.push(f2.nregs);
                        b.extend_from_slice(&f2.flags.to_le_bytes());
                        for (r, p) in &h.params {
                            b.push(*r);
                            self.cstr(&mut b, p);
                        }
                        let at = self.block_start(op::DEFINE_FUNCTION2, b);
                        self.list(body);
                        self.patch_size(at, "function");
                    }
                }
            }
            Ins::With(body) => {
                let at = self.block_start(op::WITH, Vec::new());
                self.list(body);
                self.patch_size(at, "with block");
            }
            Ins::Try {
                var,
                body,
                catch,
                finally,
            } => {
                let mut flags = 0u8;
                if catch.is_some() {
                    flags |= 1;
                }
                if finally.is_some() {
                    flags |= 2;
                }
                let mut b = Vec::new();
                if matches!(var, CatchVar::Reg(_)) {
                    flags |= 4;
                }
                b.push(flags);
                b.extend_from_slice(&[0; 6]);
                match var {
                    CatchVar::Reg(r) => b.push(*r),
                    CatchVar::Name(n) => self.cstr(&mut b, n),
                }
                avm1::write_action(&mut self.out, op::TRY, &b);
                let hdr = self.out.len() - b.len();
                let s0 = self.out.len();
                self.list(body);
                let s1 = self.out.len();
                if let Some(c) = catch {
                    self.list(c);
                }
                let s2 = self.out.len();
                if let Some(f) = finally {
                    self.list(f);
                }
                let s3 = self.out.len();
                for (size, what) in [
                    (s1 - s0, "try block"),
                    (s2 - s1, "catch block"),
                    (s3 - s2, "finally block"),
                ] {
                    self.fits(size, what, hdr);
                }
                let sizes = [(s1 - s0) as u16, (s2 - s1) as u16, (s3 - s2) as u16];
                for (k, sz) in sizes.iter().enumerate() {
                    self.out[hdr + 1 + 2 * k..hdr + 3 + 2 * k].copy_from_slice(&sz.to_le_bytes());
                }
            }
            Ins::WaitForFrame(frame, body) => {
                let mut b = frame.to_le_bytes().to_vec();
                b.push(0);
                avm1::write_action(&mut self.out, op::WAIT_FOR_FRAME, &b);
                let at = self.out.len() - 1;
                let s = self.out.len();
                self.list(body);
                let n = avm1::records(&self.out[s..]).len();
                self.out[at] = n.min(255) as u8;
            }
            Ins::WaitForFrame2(body) => {
                avm1::write_action(&mut self.out, op::WAIT_FOR_FRAME2, &[0]);
                let at = self.out.len() - 1;
                let s = self.out.len();
                self.list(body);
                let n = avm1::records(&self.out[s..]).len();
                self.out[at] = n.min(255) as u8;
            }
        }
    }
}

/// Assembles a complete action list (adding its constant pool and the final End action).
pub fn assemble(list: Vec<Ins>, version: u8, merge: bool) -> Vec<u8> {
    assemble_lines(list, version, merge).0
}

/// `assemble`, with where each `Ins::Line` fell in the bytes.
pub fn assemble_lines(
    list: Vec<Ins>,
    version: u8,
    merge: bool,
) -> (Vec<u8>, Vec<(crate::diag::Pos, usize)>) {
    let a = assemble_all(list, version, merge);
    (a.bytes, a.lines)
}

/// `assemble_lines`, with the blocks that are too long.
pub fn assemble_all(mut list: Vec<Ins>, version: u8, merge: bool) -> Assembled {
    // SWF 4 has only string pushes (legacy 5.5 writes numbers as their text), no constant pool, and
    // legacy 5.5 does not merge its pushes.
    if version < 5 {
        stringify_pushes(&mut list);
    }
    if merge && version >= 5 {
        merge_pushes(&mut list);
    } else if !merge {
        // Debug: one value per push, as legacy 5.5 writes them.
        split_pushes(&mut list);
    }
    let pool = if version >= 5 {
        build_pool(&list)
    } else {
        Vec::new()
    };
    let map: HashMap<String, u16> = pool
        .iter()
        .enumerate()
        .map(|(i, s)| (s.clone(), i as u16))
        .collect();
    let mut a = Asm {
        out: Vec::new(),
        labels: HashMap::new(),
        fixups: Vec::new(),
        pool: &map,
        version,
        lines: Vec::new(),
        too_long: Vec::new(),
    };
    if !pool.is_empty() {
        let mut b = (pool.len() as u16).to_le_bytes().to_vec();
        for s in &pool {
            b.extend(encode_str(s, version));
            b.push(0);
        }
        avm1::write_action(&mut a.out, op::CONSTANT_POOL, &b);
    }
    a.list(&list);
    let fixups = std::mem::take(&mut a.fixups);
    for (at, from, l) in fixups {
        let to = a.labels.get(&l).copied().unwrap_or(from);
        let off = to as isize - from as isize;
        if i16::try_from(off).is_err() {
            a.too_long.push(TooLong {
                what: "block",
                kb: 32,
                at,
            });
        }
        a.out[at..at + 2].copy_from_slice(&(off as i16).to_le_bytes());
    }
    a.out.push(op::END);
    a.too_long.sort_by_key(|t| t.at);
    Assembled {
        bytes: a.out,
        lines: a.lines,
        too_long: a.too_long,
    }
}

/// Splits pushes of several values into one push each, recursively.
fn split_pushes(list: &mut Vec<Ins>) {
    let mut out = Vec::with_capacity(list.len());
    for mut ins in list.drain(..) {
        match &mut ins {
            Ins::Push(v) if v.len() > 1 => {
                out.extend(v.drain(..).map(|x| Ins::Push(vec![x])));
                continue;
            }
            Ins::Function(_, b)
            | Ins::With(b)
            | Ins::WaitForFrame(_, b)
            | Ins::WaitForFrame2(b) => split_pushes(b),
            Ins::Try {
                body,
                catch,
                finally,
                ..
            } => {
                split_pushes(body);
                if let Some(c) = catch {
                    split_pushes(c);
                }
                if let Some(f) = finally {
                    split_pushes(f);
                }
            }
            _ => {}
        }
        out.push(ins);
    }
    *list = out;
}

fn stringify_pushes(list: &mut [Ins]) {
    for ins in list.iter_mut() {
        match ins {
            Ins::Push(v) => {
                for x in v.iter_mut() {
                    let s = match x {
                        Val::Int(i) => i.to_string(),
                        Val::Double(d) => crate::codegen::num_to_string(*d),
                        Val::Float(f) => crate::codegen::num_to_string(*f as f64),
                        Val::Bool(b) => {
                            if *b {
                                "1".into()
                            } else {
                                "0".into()
                            }
                        }
                        Val::Undef | Val::Null => String::new(),
                        _ => continue,
                    };
                    *x = Val::Str(s);
                }
            }
            Ins::Function(_, b)
            | Ins::With(b)
            | Ins::WaitForFrame(_, b)
            | Ins::WaitForFrame2(b) => stringify_pushes(b),
            Ins::Try {
                body,
                catch,
                finally,
                ..
            } => {
                stringify_pushes(body);
                if let Some(c) = catch {
                    stringify_pushes(c);
                }
                if let Some(f) = finally {
                    stringify_pushes(f);
                }
            }
            _ => {}
        }
    }
}
