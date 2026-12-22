//! AVM1 (ActionScript 1.0 and 2.0) assembly: `.avm1` text.
//!
//! ```text
//! .doaction frame=1
//!   ConstantPool "a", "b"
//!   ; 1: if (a) b();
//!   Push c:0 "a"
//!   GetVariable
//!   Not
//!   If L1
//!   Push 0, c:1 "b"
//!   CallFunction
//!   Pop
//! L1:
//!   End
//! .end
//! ```
//!
//! One action a line, its name as in the SWF specification. Jumps go to labels (`L1:`);
//! functions, `With` and `Try` hold their actions in braces, so their sizes follow from them.
//! Push values: `"text"`, `12` (integer), `1.5` / `NaN` / `Infinity` (double), `float(1.5)`,
//! `true`, `false`, `null`, `undefined`, `r:2` (register), `c:3` (constant pool entry, which
//! may be followed by its text, a reminder the assembler doesn't read), `c:"text"` (the
//! entry for that text: added to the ConstantPool before it, or to a new one at the block's
//! start, if not there yet). Action names may be written in any case. Anything the
//! disassembler can't write in that form exactly (a malformed action, an unknown one, a
//! function whose size ends inside another action) is written as `Action 0x96 hex(…)`, or
//! with explicit sizes (`size=12`), so that text written by [`disassemble`] assembles back to
//! the same bytes.

use crate::text::{self, Error, Line, Tok};
use as2c::avm1::{self as a1, PushValue, op};
use std::collections::HashMap;
use std::fmt::Write as _;

/// DefineFunction2's flags, bit 0 first.
const FN2_FLAGS: [&str; 9] = [
    "preloadThis",
    "suppressThis",
    "preloadArguments",
    "suppressArguments",
    "preloadSuper",
    "suppressSuper",
    "preloadRoot",
    "preloadParent",
    "preloadGlobal",
];

/// The action code named `name`.
/// An action by its name, in any case (`GetVariable`, `getvariable`).
pub fn code_of(name: &str) -> Option<u8> {
    (0..=255u8).find(|&c| a1::name(c).eq_ignore_ascii_case(name) && a1::name(c) != "Unknown")
}

fn cstr(b: &[u8], i: &mut usize) -> Option<Vec<u8>> {
    let s = *i;
    let n = b.get(s..)?.iter().position(|&c| c == 0)?;
    *i = s + n + 1;
    Some(b[s..s + n].to_vec())
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]))
}

fn push_cstr(o: &mut Vec<u8>, s: &[u8]) {
    o.extend_from_slice(s);
    o.push(0);
}

/// A function header as decoded.
#[derive(Clone, Debug, PartialEq)]
struct FnHead {
    name: Vec<u8>,
    /// (register, name); the register is unused for DefineFunction.
    params: Vec<(u8, Vec<u8>)>,
    /// DefineFunction2: register count and flags.
    v2: Option<(u8, u16)>,
    size: u16,
}

impl FnHead {
    fn decode(code: u8, b: &[u8]) -> Option<FnHead> {
        let mut i = 0;
        let name = cstr(b, &mut i)?;
        let np = u16_at(b, i)?;
        i += 2;
        let mut params = Vec::new();
        let v2 = if code == op::DEFINE_FUNCTION2 {
            let regs = *b.get(i)?;
            let flags = u16_at(b, i + 1)?;
            i += 3;
            for _ in 0..np {
                let r = *b.get(i)?;
                i += 1;
                params.push((r, cstr(b, &mut i)?));
            }
            Some((regs, flags))
        } else {
            for _ in 0..np {
                params.push((0, cstr(b, &mut i)?));
            }
            None
        };
        let size = u16_at(b, i)?;
        (i + 2 == b.len()).then_some(FnHead {
            name,
            params,
            v2,
            size,
        })
    }

    fn encode(&self) -> Vec<u8> {
        let mut o = Vec::new();
        push_cstr(&mut o, &self.name);
        o.extend_from_slice(&(self.params.len() as u16).to_le_bytes());
        if let Some((regs, flags)) = self.v2 {
            o.push(regs);
            o.extend_from_slice(&flags.to_le_bytes());
            for (r, p) in &self.params {
                o.push(*r);
                push_cstr(&mut o, p);
            }
        } else {
            for (_, p) in &self.params {
                push_cstr(&mut o, p);
            }
        }
        o.extend_from_slice(&self.size.to_le_bytes());
        o
    }

    /// `"name" (params) [regs=… flags=…]`, without the size.
    fn text(&self) -> String {
        let ps: Vec<String> = if self.v2.is_some() {
            (self.params.iter())
                .map(|(r, p)| format!("r{r}:{}", text::quote(p)))
                .collect()
        } else {
            self.params.iter().map(|(_, p)| text::quote(p)).collect()
        };
        let mut s = format!("{} ({})", text::quote(&self.name), ps.join(", "));
        if let Some((regs, flags)) = self.v2 {
            let mut fs: Vec<String> = Vec::new();
            for (k, n) in FN2_FLAGS.iter().enumerate() {
                if flags & (1 << k) != 0 {
                    fs.push((*n).into());
                }
            }
            let rest = flags & !0x1ff;
            if rest != 0 {
                fs.push(format!("0x{rest:04x}"));
            }
            let fs = if fs.is_empty() {
                "0".into()
            } else {
                fs.join("|")
            };
            let _ = write!(s, " regs={regs} flags={fs}");
        }
        s
    }
}

/// Try's header as decoded.
#[derive(Clone, Debug, PartialEq)]
struct TryHead {
    flags: u8,
    sizes: [u16; 3],
    /// The catch variable: a register, or a name.
    var: Result<u8, Vec<u8>>,
}

impl TryHead {
    fn decode(b: &[u8]) -> Option<TryHead> {
        let flags = *b.first()?;
        let sizes = [u16_at(b, 1)?, u16_at(b, 3)?, u16_at(b, 5)?];
        let var = if flags & 4 != 0 {
            (b.len() == 8).then_some(())?;
            Ok(b[7])
        } else {
            let mut i = 7;
            let v = cstr(b, &mut i)?;
            (i == b.len()).then_some(())?;
            Err(v)
        };
        Some(TryHead { flags, sizes, var })
    }

    fn encode(&self) -> Vec<u8> {
        let mut o = vec![self.flags];
        for s in self.sizes {
            o.extend_from_slice(&s.to_le_bytes());
        }
        match &self.var {
            Ok(r) => o.push(*r),
            Err(n) => push_cstr(&mut o, n),
        }
        o
    }

    fn var_text(&self) -> String {
        match &self.var {
            Ok(r) => format!("r{r}"),
            Err(n) => text::quote(n),
        }
    }
}

fn push_text(v: &PushValue) -> String {
    match v {
        PushValue::Str(s) => text::quote(s),
        PushValue::Float(f) => {
            if f.is_nan() && f.to_bits() != f32::NAN.to_bits() {
                format!("float(0x{:08x})", f.to_bits())
            } else {
                format!("float({})", text::fmt_f64(f64::from(*f)))
            }
        }
        PushValue::Null => "null".into(),
        PushValue::Undefined => "undefined".into(),
        PushValue::Reg(r) => format!("r:{r}"),
        PushValue::Bool(b) => format!("{b}"),
        PushValue::Double(d) => text::fmt_f64(*d),
        PushValue::Int(i) => format!("{i}"),
        PushValue::Const(c) => format!("c:{c}"),
    }
}

/// The body of a Push of `vals`; constants in `wide` (positions) take two bytes.
fn encode_push(vals: &[PushValue], wide: &[bool]) -> Vec<u8> {
    let mut o = Vec::new();
    for (k, v) in vals.iter().enumerate() {
        match v {
            PushValue::Const(c) if wide.get(k) == Some(&true) => {
                o.push(9);
                o.extend_from_slice(&c.to_le_bytes());
            }
            v => v.encode(&mut o),
        }
    }
    o
}

/// Which of a Push body's values are constants written with two bytes though they'd fit one.
fn wide_consts(b: &[u8]) -> Vec<bool> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let t = b[i];
        i += 1;
        let n = match t {
            0 => b[i..]
                .iter()
                .position(|&c| c == 0)
                .map_or(b.len() - i, |p| p + 1),
            1 | 7 => 4,
            2 | 3 => 0,
            4 | 5 | 8 => 1,
            6 => 8,
            9 => {
                out.push(u16_at(b, i).is_some_and(|v| v < 256));
                i += 2;
                continue;
            }
            _ => break,
        };
        out.push(false);
        i += n;
    }
    out
}

/// What one record prints as, if it isn't a jump or the head of a block.
fn simple(code: u8, b: &[u8], pool: &[Vec<u8>]) -> Option<String> {
    let name = a1::name(code);
    if name == "Unknown" {
        return None;
    }
    let (args, again): (String, Vec<u8>) = match code {
        op::PUSH => {
            let vals = a1::decode_push(b);
            let wide = wide_consts(b);
            let mut ts = Vec::new();
            for (k, v) in vals.iter().enumerate() {
                let mut t = push_text(v);
                if wide.get(k) == Some(&true) {
                    t = t.replacen("c:", "cw:", 1);
                }
                // The entry's text as the last ConstantPool before has it.
                if let PushValue::Const(c) = v
                    && let Some(s) = pool.get(usize::from(*c))
                {
                    t = format!("{t} {}", text::quote(s));
                }
                ts.push(t);
            }
            (ts.join(", "), encode_push(&vals, &wide))
        }
        op::CONSTANT_POOL => {
            let n = u16_at(b, 0)?;
            let mut i = 2;
            let mut p = Vec::new();
            for _ in 0..n {
                p.push(cstr(b, &mut i)?);
            }
            let mut again = n.to_le_bytes().to_vec();
            for s in &p {
                push_cstr(&mut again, s);
            }
            let ts: Vec<String> = p.iter().map(|s| text::quote(s)).collect();
            (ts.join(", "), again)
        }
        op::GOTO_FRAME => {
            let f = u16_at(b, 0)?;
            (f.to_string(), f.to_le_bytes().to_vec())
        }
        op::GET_URL => {
            let mut i = 0;
            let u = cstr(b, &mut i)?;
            let t = cstr(b, &mut i)?;
            let mut again = Vec::new();
            push_cstr(&mut again, &u);
            push_cstr(&mut again, &t);
            (format!("{}, {}", text::quote(&u), text::quote(&t)), again)
        }
        op::STORE_REGISTER | op::GET_URL2 | op::STRICT_MODE => {
            let v = *b.first()?;
            (v.to_string(), vec![v])
        }
        op::WAIT_FOR_FRAME => {
            let f = u16_at(b, 0)?;
            let s = *b.get(2)?;
            let mut again = f.to_le_bytes().to_vec();
            again.push(s);
            (format!("{f} skip={s}"), again)
        }
        op::WAIT_FOR_FRAME2 => {
            let s = *b.first()?;
            (format!("skip={s}"), vec![s])
        }
        op::SET_TARGET | op::GOTO_LABEL => {
            let mut i = 0;
            let s = cstr(b, &mut i)?;
            let mut again = Vec::new();
            push_cstr(&mut again, &s);
            (text::quote(&s), again)
        }
        op::GOTO_FRAME2 => {
            let f = *b.first()?;
            let mut again = vec![f & 3];
            let mut t = String::from(if f & 1 != 0 { "play" } else { "stop" });
            if f & 2 != 0 {
                let bias = u16_at(b, 1)?;
                again.extend_from_slice(&bias.to_le_bytes());
                let _ = write!(t, " bias={bias}");
            }
            (t, again)
        }
        _ if code >= 0x80 => (String::new(), Vec::new()),
        _ => (String::new(), b.to_vec()),
    };
    (again == b).then(|| {
        if args.is_empty() {
            name.into()
        } else {
            format!("{name} {args}")
        }
    })
}

/// A Try or function head's text, with `{` (a block) or explicit sizes.
enum Head {
    Fn(FnHead),
    With(u16),
    Try(TryHead),
}

fn head(code: u8, b: &[u8]) -> Option<Head> {
    match code {
        op::DEFINE_FUNCTION | op::DEFINE_FUNCTION2 => {
            let h = FnHead::decode(code, b)?;
            (h.encode() == b).then_some(Head::Fn(h))
        }
        op::WITH if b.len() == 2 => Some(Head::With(u16_at(b, 0)?)),
        op::TRY => {
            let h = TryHead::decode(b)?;
            (h.encode() == b).then_some(Head::Try(h))
        }
        _ => None,
    }
}

/// Comments to write before the actions at some offsets (source lines).
pub type Notes = HashMap<usize, Vec<String>>;

/// The `.avm1` text of an action list, one level of indentation in. `notes` go before the
/// actions at their offsets.
pub fn disassemble(data: &[u8], notes: &Notes) -> String {
    let recs = a1::records(data);
    let mut starts: Vec<usize> = recs.iter().map(|r| r.offset).collect();
    starts.push(data.len());
    let is_start = |o: usize| starts.binary_search(&o).is_ok();
    // A truncated last record is written as bytes.
    let whole = |r: &a1::Record| {
        r.code < 0x80
            || r.next == r.offset + 3 + r.body.len() && {
                u16_at(data, r.offset + 1) == Some(r.body.len() as u16)
            }
    };
    let mut targets: Vec<usize> = Vec::new();
    for r in &recs {
        if (r.code == op::JUMP || r.code == op::IF) && r.body.len() == 2 {
            let t = r.next as isize + i16::from_le_bytes([r.body[0], r.body[1]]) as isize;
            if t >= 0 && is_start(t as usize) {
                targets.push(t as usize);
            }
        }
    }
    targets.sort_unstable();
    targets.dedup();
    let label = |t: usize| {
        targets
            .binary_search(&t)
            .ok()
            .map(|i| format!("L{}", i + 1))
    };
    let mut out = String::new();
    // Open blocks: (end offset, what closes it, the text after the next block's `}`).
    let mut open: Open = Vec::new();
    let mut pool: Vec<Vec<u8>> = Vec::new();
    let mut k = 0;
    while k < recs.len() {
        let r = &recs[k];
        // Blocks that end here.
        close_blocks(&mut open, &mut out, Some(r.offset));
        let depth = open.len() + 1;
        let ind = "  ".repeat(depth);
        if let Some(l) = label(r.offset) {
            let _ = writeln!(out, "{}{l}:", "  ".repeat(depth - 1));
        }
        if let Some(ns) = notes.get(&r.offset) {
            for n in ns {
                let _ = writeln!(out, "{ind}; {n}");
            }
        }
        if !whole(r) {
            let _ = writeln!(out, "{ind}Bytes hex({})", text::hex(&data[r.offset..]));
            break;
        }
        let limit = open.last().map_or(data.len(), |o| o.0);
        let fits = |a: usize, n: usize| a + n <= limit && is_start(a + n);
        let line = match r.code {
            op::JUMP | op::IF if r.body.len() == 2 => {
                let off = i16::from_le_bytes([r.body[0], r.body[1]]);
                let t = r.next as isize + off as isize;
                let to = (t >= 0).then(|| label(t as usize)).flatten();
                Some(format!(
                    "{} {}",
                    a1::name(r.code),
                    to.unwrap_or_else(|| format!("@{off}"))
                ))
            }
            op::DEFINE_FUNCTION | op::DEFINE_FUNCTION2 | op::WITH | op::TRY => {
                match head(r.code, r.body) {
                    Some(Head::Fn(h)) => {
                        let n = h.size as usize;
                        if fits(r.next, n) && n > 0 {
                            open.push((r.next + n, Vec::new()));
                            Some(format!("{} {} {{", a1::name(r.code), h.text()))
                        } else {
                            Some(format!("{} {} size={n}", a1::name(r.code), h.text()))
                        }
                    }
                    Some(Head::With(n)) => {
                        let n = n as usize;
                        if fits(r.next, n) && n > 0 {
                            open.push((r.next + n, Vec::new()));
                            Some("With {".into())
                        } else {
                            Some(format!("With size={n}"))
                        }
                    }
                    Some(Head::Try(h)) => {
                        let [ts, cs, fs] = h.sizes.map(usize::from);
                        let (c, f) = (h.flags & 1 != 0, h.flags & 2 != 0);
                        let ok = h.flags & !7 == 0
                            && (c || cs == 0)
                            && (f || fs == 0)
                            && ts > 0
                            && fits(r.next, ts)
                            && fits(r.next + ts, cs)
                            && fits(r.next + ts + cs, fs)
                            // Each part holds something, so its braces mark it.
                            && (!c || cs > 0)
                            && (!f || fs > 0);
                        if ok {
                            let mut more = Vec::new();
                            if c {
                                more.push((r.next + ts + cs, "catch"));
                            }
                            if f {
                                more.push((r.next + ts + cs + fs, "finally"));
                            }
                            open.push((r.next + ts, more));
                            Some(format!("Try catch={} {{", h.var_text()))
                        } else {
                            Some(format!(
                                "Try flags={} sizes={ts},{cs},{fs} var={}",
                                h.flags,
                                h.var_text()
                            ))
                        }
                    }
                    None => None,
                }
            }
            op::CONSTANT_POOL => {
                let l = simple(r.code, r.body, &pool);
                if l.is_some() {
                    let mut i = 2;
                    pool = std::iter::from_fn(|| cstr(r.body, &mut i)).collect();
                }
                l
            }
            _ => simple(r.code, r.body, &pool),
        };
        let line = line.unwrap_or_else(|| {
            if r.code >= 0x80 {
                format!("Action 0x{:02x} hex({})", r.code, text::hex(r.body))
            } else {
                format!("Action 0x{:02x}", r.code)
            }
        });
        let _ = writeln!(out, "{ind}{line}");
        k += 1;
    }
    // Blocks that end with the list, and a label there.
    close_blocks(&mut open, &mut out, None);
    if let Some(l) = label(data.len()) {
        let _ = writeln!(out, "{l}:");
    }
    out
}

/// Open blocks: (where the current part ends, the parts after it: (their end, their word)).
type Open = Vec<(usize, Vec<(usize, &'static str)>)>;

/// Closes the blocks that end at or before `at` (all of them for `None`), starting the next
/// part of a Try where it has one.
fn close_blocks(open: &mut Open, out: &mut String, at: Option<usize>) {
    while let Some(k) = open.len().checked_sub(1) {
        if at.is_some_and(|a| a < open[k].0) {
            break;
        }
        let ind = "  ".repeat(open.len());
        if !open[k].1.is_empty() {
            let (next_end, word) = open[k].1.remove(0);
            let _ = writeln!(out, "{ind}}} {word} {{");
            open[k].0 = next_end;
            continue;
        }
        open.pop();
        let _ = writeln!(out, "{ind}}}");
    }
}

// ---- The assembler ----

/// A block of actions read from `.avm1` text: its directive (`doaction`, `initaction`,
/// `button`, `clipevent`, `actions`), its `key=value` settings as written, and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: String,
    pub attrs: Vec<(String, String)>,
    pub bytes: Vec<u8>,
    /// The line of its directive.
    pub line: usize,
}

impl Block {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// The directives that start a block of actions.
pub const BLOCKS: [&str; 5] = ["actions", "doaction", "initaction", "button", "clipevent"];

/// Reads `.avm1` text: every block in it, assembled. Its macros are expanded first
/// ([`crate::macros`]); errors and lines are said of the text as written.
pub fn assemble(src: &str) -> Result<Vec<Block>, Error> {
    let x = crate::macros::expand(src)?;
    let mut blocks = assemble_plain(&x.text).map_err(|e| x.error(e))?;
    for b in &mut blocks {
        b.line = x.line(b.line);
    }
    Ok(blocks)
}

/// As [`assemble`], for text whose macros are expanded.
pub(crate) fn assemble_plain(src: &str) -> Result<Vec<Block>, Error> {
    let lines: Vec<(usize, Vec<Tok>)> = (src.lines().enumerate())
        .map(|(i, l)| text::tokens(l, i + 1).map(|t| (i + 1, t)))
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let (n, toks) = &lines[i];
        i += 1;
        let Some(first) = toks.first() else { continue };
        let Tok::Ident(d) = first else {
            return text::err(*n, "a directive (.doaction …) expected");
        };
        let Some(d) = d.strip_prefix('.') else {
            return text::err(*n, format!("'{d}' outside a block (.actions … .end)"));
        };
        if !BLOCKS.contains(&d) {
            // .avm1, .swf, .sprite: what the file came from, nothing to assemble.
            continue;
        }
        let attrs = attrs(&toks[1..], *n)?;
        let mut asm = Asm::default();
        let mut items = parse_list(&lines, &mut i, &mut asm, &[])?;
        resolve_pools(&mut items, *n)?;
        match lines.get(i) {
            Some((_, t)) if t.first() == Some(&Tok::Ident(".end".into())) => i += 1,
            _ => return text::err(*n, "block without its .end"),
        }
        let bytes = asm.encode(&items)?;
        out.push(Block {
            kind: d.to_owned(),
            attrs,
            bytes,
            line: *n,
        });
    }
    Ok(out)
}

/// `key=value` pairs.
pub fn attrs(toks: &[Tok], n: usize) -> Result<Vec<(String, String)>, Error> {
    let mut l = Line::new(toks, n);
    let mut out = Vec::new();
    while !l.at_end() {
        let k = l.ident()?.to_owned();
        l.expect('=')?;
        let v = match l.next() {
            Some(Tok::Ident(s) | Tok::Num(s)) => s.clone(),
            Some(Tok::Str(s)) => String::from_utf8_lossy(s).into_owned(),
            _ => return l.err(format!("a value for {k} expected")),
        };
        out.push((k, v));
    }
    Ok(out)
}

#[derive(Debug)]
enum Item {
    Label(String),
    /// A whole action.
    Bytes(Vec<u8>),
    Jump(u8, Target, usize),
    /// A head whose last two bytes are the size of the block that follows; the size is
    /// patched.
    Block(u8, Vec<u8>, Vec<Item>),
    Try(TryHead, Vec<Vec<Item>>),
    /// A ConstantPool, encoded once `c:"text"` values have added their strings.
    Pool(Vec<Vec<u8>>),
    /// A Push with `c:"text"` values, encoded once their entries are known.
    Push(Vec<PushArg>),
}

/// A Push value as written.
#[derive(Debug)]
enum PushArg {
    /// A value, and whether a constant is written with two bytes.
    Value(PushValue, bool),
    /// `c:"text"` (`cw:"text"`: written with two bytes).
    Pooled(Vec<u8>, bool),
}

#[derive(Debug)]
enum Target {
    Label(String),
    Raw(i16),
}

#[derive(Default, Debug)]
struct Asm {
    labels: HashMap<String, usize>,
}

/// Lines up to one starting with `}` or `.end` (not taken).
fn parse_list(
    lines: &[(usize, Vec<Tok>)],
    i: &mut usize,
    asm: &mut Asm,
    _ctx: &[()],
) -> Result<Vec<Item>, Error> {
    let mut items = Vec::new();
    while let Some((n, toks)) = lines.get(*i) {
        let n = *n;
        let mut l = Line::new(toks, n);
        match l.peek() {
            None => {
                *i += 1;
                continue;
            }
            Some(Tok::Punct('}')) => return Ok(items),
            Some(Tok::Ident(s)) if s.starts_with('.') => return Ok(items),
            _ => {}
        }
        *i += 1;
        let name = l.ident()?;
        // A label.
        if l.eat(':') {
            l.end()?;
            if asm.labels.insert(name.to_owned(), 0).is_some() {
                return l.err(format!("label {name} defined twice"));
            }
            items.push(Item::Label(name.to_owned()));
            continue;
        }
        items.push(parse_action(name, &mut l, lines, i, asm)?);
    }
    Ok(items)
}

/// `}` closing a block, optionally followed by `word {`.
fn close(
    lines: &[(usize, Vec<Tok>)],
    i: &mut usize,
    open_n: usize,
) -> Result<Option<String>, Error> {
    let Some((n, toks)) = lines.get(*i) else {
        return text::err(open_n, "block without its closing }");
    };
    let mut l = Line::new(toks, *n);
    if !l.eat('}') {
        return text::err(open_n, "block without its closing }");
    }
    *i += 1;
    if l.at_end() {
        return Ok(None);
    }
    let w = l.ident()?.to_owned();
    l.expect('{')?;
    l.end()?;
    Ok(Some(w))
}

fn parse_action(
    name: &str,
    l: &mut Line,
    lines: &[(usize, Vec<Tok>)],
    i: &mut usize,
    asm: &mut Asm,
) -> Result<Item, Error> {
    let n = l.n;
    let whole = |code: u8, body: &[u8]| {
        let mut o = Vec::new();
        a1::write_action(&mut o, code, body);
        o
    };
    if name.eq_ignore_ascii_case("Bytes") {
        let b = text::read_hex(l)?;
        l.end()?;
        return Ok(Item::Bytes(b));
    }
    if name.eq_ignore_ascii_case("Action") {
        let code = l.uint(255)? as u8;
        let body = if l.at_end() {
            Vec::new()
        } else {
            text::read_hex(l)?
        };
        l.end()?;
        if code < 0x80 && !body.is_empty() {
            return l.err("an action below 0x80 has no body");
        }
        if body.len() > usize::from(u16::MAX) {
            return l.err("an action body holds at most 65535 bytes");
        }
        return Ok(Item::Bytes(whole(code, &body)));
    }
    let Some(code) = code_of(name) else {
        return l.err(format!("unknown action '{name}'"));
    };
    let body: Vec<u8> = match code {
        op::JUMP | op::IF => {
            let t = if l.eat('@') {
                Target::Raw(l.int(i16::MIN.into(), i16::MAX.into())? as i16)
            } else {
                Target::Label(l.ident()?.to_owned())
            };
            l.end()?;
            return Ok(Item::Jump(code, t, n));
        }
        op::DEFINE_FUNCTION | op::DEFINE_FUNCTION2 => {
            let fname = l.string()?.to_vec();
            l.expect('(')?;
            let mut params = Vec::new();
            while !l.eat(')') {
                if !params.is_empty() {
                    l.expect(',')?;
                }
                let reg = if code == op::DEFINE_FUNCTION2 {
                    let r = l.ident()?;
                    let Some(r) = r.strip_prefix('r').and_then(|r| r.parse::<u8>().ok()) else {
                        return l.err(format!("a register (r1:\"name\") expected, not '{r}'"));
                    };
                    l.expect(':')?;
                    r
                } else {
                    0
                };
                params.push((reg, l.string()?.to_vec()));
            }
            let v2 = if code == op::DEFINE_FUNCTION2 {
                if !l.eat_key("regs") {
                    return l.err("regs= expected");
                }
                let regs = l.uint(255)? as u8;
                if !l.eat_key("flags") {
                    return l.err("flags= expected");
                }
                let mut flags = 0u16;
                loop {
                    match l.next() {
                        Some(Tok::Ident(f)) => match FN2_FLAGS.iter().position(|x| x == f) {
                            Some(k) => flags |= 1 << k,
                            None => return l.err(format!("unknown flag '{f}'")),
                        },
                        Some(Tok::Num(v)) => match text::parse_uint(v) {
                            Some(v) if v <= 0xffff => flags |= v as u16,
                            _ => return l.err(format!("'{v}' isn't a flag")),
                        },
                        _ => return l.err("a flag expected"),
                    }
                    if !l.eat('|') {
                        break;
                    }
                }
                Some((regs, flags))
            } else {
                None
            };
            let mut h = FnHead {
                name: fname,
                params,
                v2,
                size: 0,
            };
            if l.eat_key("size") {
                h.size = l.uint(0xffff)? as u16;
                l.end()?;
                h.encode()
            } else {
                l.expect('{')?;
                l.end()?;
                let body = parse_list(lines, i, asm, &[])?;
                if close(lines, i, n)?.is_some() {
                    return text::err(n, "a function has one block");
                }
                return Ok(Item::Block(code, h.encode(), body));
            }
        }
        op::WITH => {
            if l.eat_key("size") {
                let s = l.uint(0xffff)? as u16;
                l.end()?;
                s.to_le_bytes().to_vec()
            } else {
                l.expect('{')?;
                l.end()?;
                let body = parse_list(lines, i, asm, &[])?;
                if close(lines, i, n)?.is_some() {
                    return text::err(n, "With has one block");
                }
                return Ok(Item::Block(code, vec![0, 0], body));
            }
        }
        op::TRY => {
            let var = |l: &mut Line| -> Result<Result<u8, Vec<u8>>, Error> {
                match l.peek() {
                    Some(Tok::Str(_)) => Ok(Err(l.string()?.to_vec())),
                    _ => {
                        let r = l.ident()?;
                        match r.strip_prefix('r').and_then(|r| r.parse::<u8>().ok()) {
                            Some(r) => Ok(Ok(r)),
                            None => l.err("a catch variable (\"e\" or r1) expected"),
                        }
                    }
                }
            };
            if l.eat_key("flags") {
                let flags = l.uint(255)? as u8;
                if !l.eat_key("sizes") {
                    return l.err("sizes= expected");
                }
                let mut sizes = [0u16; 3];
                for (k, s) in sizes.iter_mut().enumerate() {
                    if k > 0 {
                        l.expect(',')?;
                    }
                    *s = l.uint(0xffff)? as u16;
                }
                if !l.eat_key("var") {
                    return l.err("var= expected");
                }
                let v = var(l)?;
                l.end()?;
                if v.is_ok() != (flags & 4 != 0) {
                    return l.err("a register catch variable goes with flag 4, a name without");
                }
                TryHead {
                    flags,
                    sizes,
                    var: v,
                }
                .encode()
            } else {
                if !l.eat_key("catch") {
                    return l.err("catch= expected");
                }
                let v = var(l)?;
                l.expect('{')?;
                l.end()?;
                let mut parts = vec![parse_list(lines, i, asm, &[])?];
                let mut flags = if v.is_ok() { 4 } else { 0 };
                let mut next = close(lines, i, n)?;
                for (word, bit) in [("catch", 1), ("finally", 2)] {
                    if next.as_deref() == Some(word) {
                        flags |= bit;
                        parts.push(parse_list(lines, i, asm, &[])?);
                        next = close(lines, i, n)?;
                    } else {
                        parts.push(Vec::new());
                    }
                }
                if let Some(w) = next {
                    return text::err(n, format!("'{w}' after Try's blocks (catch, then finally)"));
                }
                return Ok(Item::Try(
                    TryHead {
                        flags,
                        sizes: [0; 3],
                        var: v,
                    },
                    parts,
                ));
            }
        }
        op::PUSH => {
            let mut args = Vec::new();
            while !l.at_end() {
                if !args.is_empty() {
                    l.expect(',')?;
                }
                args.push(push_value(l)?);
            }
            if args.iter().any(|a| matches!(a, PushArg::Pooled(..))) {
                return Ok(Item::Push(args));
            }
            let (vals, wide): (Vec<PushValue>, Vec<bool>) = args
                .into_iter()
                .map(|a| match a {
                    PushArg::Value(v, w) => (v, w),
                    PushArg::Pooled(..) => unreachable!(),
                })
                .unzip();
            encode_push(&vals, &wide)
        }
        op::CONSTANT_POOL => {
            let mut p = Vec::new();
            while !l.at_end() {
                if !p.is_empty() {
                    l.expect(',')?;
                }
                p.push(l.string()?.to_vec());
            }
            if p.len() > 0xffff {
                return l.err("a constant pool holds at most 65535 strings");
            }
            l.end()?;
            return Ok(Item::Pool(p));
        }
        op::GOTO_FRAME => (l.uint(0xffff)? as u16).to_le_bytes().to_vec(),
        op::GET_URL => {
            let mut b = Vec::new();
            push_cstr(&mut b, l.string()?);
            l.expect(',')?;
            push_cstr(&mut b, l.string()?);
            b
        }
        op::STORE_REGISTER | op::GET_URL2 | op::STRICT_MODE => vec![l.uint(255)? as u8],
        op::WAIT_FOR_FRAME => {
            let mut b = (l.uint(0xffff)? as u16).to_le_bytes().to_vec();
            if !l.eat_key("skip") {
                return l.err("skip= expected");
            }
            b.push(l.uint(255)? as u8);
            b
        }
        op::WAIT_FOR_FRAME2 => {
            if !l.eat_key("skip") {
                return l.err("skip= expected");
            }
            vec![l.uint(255)? as u8]
        }
        op::SET_TARGET | op::GOTO_LABEL => {
            let mut b = Vec::new();
            push_cstr(&mut b, l.string()?);
            b
        }
        op::GOTO_FRAME2 => {
            let play = match l.ident()? {
                "play" => 1u8,
                "stop" => 0,
                w => return l.err(format!("play or stop expected, not '{w}'")),
            };
            if l.eat_key("bias") {
                let mut b = vec![play | 2];
                b.extend_from_slice(&(l.uint(0xffff)? as u16).to_le_bytes());
                b
            } else {
                vec![play]
            }
        }
        _ => Vec::new(),
    };
    l.end()?;
    if code < 0x80 && !body.is_empty() {
        return l.err("an action below 0x80 has no body");
    }
    if body.len() > usize::from(u16::MAX) {
        return l.err("an action body holds at most 65535 bytes");
    }
    Ok(Item::Bytes(whole(code, &body)))
}

/// One Push value.
fn push_value(l: &mut Line) -> Result<PushArg, Error> {
    let v = match l.peek() {
        Some(Tok::Str(s)) => {
            l.pos += 1;
            PushValue::Str(s.clone())
        }
        Some(Tok::Num(s)) if !text::is_float_text(s) => {
            let v = l.int(i32::MIN.into(), i32::MAX.into())?;
            PushValue::Int(v as i32)
        }
        Some(Tok::Num(_)) | Some(Tok::Punct('-')) => PushValue::Double(text::read_f64(l)?),
        Some(Tok::Ident(w)) => match w.as_str() {
            "null" => {
                l.pos += 1;
                PushValue::Null
            }
            "undefined" => {
                l.pos += 1;
                PushValue::Undefined
            }
            "true" | "false" => {
                l.pos += 1;
                PushValue::Bool(w == "true")
            }
            "NaN" | "Infinity" | "double" => PushValue::Double(text::read_f64(l)?),
            "float" => {
                l.pos += 1;
                l.expect('(')?;
                let f = match l.peek() {
                    Some(Tok::Num(s)) if s.starts_with("0x") => {
                        f32::from_bits(l.uint(u32::MAX.into())? as u32)
                    }
                    _ => text::read_f64(l)? as f32,
                };
                l.expect(')')?;
                PushValue::Float(f)
            }
            "r" => {
                l.pos += 1;
                l.expect(':')?;
                PushValue::Reg(l.uint(255)? as u8)
            }
            "c" | "cw" => {
                let wide = w == "cw";
                l.pos += 1;
                l.expect(':')?;
                // `c:"text"`: the entry for that text, wherever it is.
                if let Some(Tok::Str(s)) = l.peek() {
                    let s = s.clone();
                    l.pos += 1;
                    return Ok(PushArg::Pooled(s, wide));
                }
                let c = l.uint(0xffff)? as u16;
                // The entry's text, a reminder only.
                if matches!(l.peek(), Some(Tok::Str(_))) {
                    l.pos += 1;
                }
                return Ok(PushArg::Value(PushValue::Const(c), wide));
            }
            _ => return l.err(format!("'{w}' isn't a Push value")),
        },
        t => {
            return l.err(format!(
                "a Push value expected, not {}",
                t.map_or("the end".into(), text::show)
            ));
        }
    };
    Ok(PushArg::Value(v, false))
}

/// Gives the `c:"text"` values of `items` (a block's) their entries: each string is looked up
/// in the ConstantPool before it in the text (functions' actions included), added there if
/// it isn't, or to a new ConstantPool put at the block's start when there is none before.
/// Then every ConstantPool and such Push is encoded.
fn resolve_pools(items: &mut Vec<Item>, line: usize) -> Result<(), Error> {
    /// Which pool each Pool item is (in order), and the strings added: `pools[0]` is the new
    /// one at the start.
    fn collect(items: &[Item], cur: &mut usize, pools: &mut Vec<Vec<Vec<u8>>>) {
        for it in items {
            match it {
                Item::Pool(p) => {
                    pools.push(p.clone());
                    *cur = pools.len() - 1;
                }
                Item::Push(args) => {
                    for a in args {
                        if let PushArg::Pooled(s, _) = a
                            && !pools[*cur].contains(s)
                        {
                            pools[*cur].push(s.clone());
                        }
                    }
                }
                Item::Block(_, _, body) => collect(body, cur, pools),
                Item::Try(_, parts) => {
                    for p in parts {
                        collect(p, cur, pools);
                    }
                }
                _ => {}
            }
        }
    }
    fn apply(
        items: &mut [Item],
        cur: &mut usize,
        next: &mut usize,
        pools: &[Vec<Vec<u8>>],
        line: usize,
    ) -> Result<(), Error> {
        for it in items.iter_mut() {
            match it {
                Item::Pool(_) => {
                    *cur = *next;
                    *next += 1;
                    *it = Item::Bytes(pool_action(&pools[*cur], line)?);
                }
                Item::Push(args) => {
                    let mut vals = Vec::new();
                    let mut wide = Vec::new();
                    for a in args.iter() {
                        let (v, w) = match a {
                            PushArg::Value(v, w) => (v.clone(), *w),
                            PushArg::Pooled(s, w) => {
                                let k = pools[*cur].iter().position(|x| x == s).unwrap();
                                (PushValue::Const(k as u16), *w || k > 255)
                            }
                        };
                        vals.push(v);
                        wide.push(w);
                    }
                    let mut o = Vec::new();
                    a1::write_action(&mut o, op::PUSH, &encode_push(&vals, &wide));
                    *it = Item::Bytes(o);
                }
                Item::Block(_, _, body) => apply(body, cur, next, pools, line)?,
                Item::Try(_, parts) => {
                    for p in parts {
                        apply(p, cur, next, pools, line)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    let mut pools = vec![Vec::new()];
    collect(items, &mut 0, &mut pools);
    if !pools[0].is_empty() {
        // The new pool is the first Pool item now.
        items.insert(0, Item::Pool(Vec::new()));
        pools.insert(0, Vec::new());
    }
    // pools[1..] are the Pool items in order.
    apply(items, &mut 0, &mut 1, &pools, line)
}

/// A ConstantPool action holding `p`.
fn pool_action(p: &[Vec<u8>], line: usize) -> Result<Vec<u8>, Error> {
    if p.len() > 0xffff {
        return text::err(line, "a constant pool holds at most 65535 strings");
    }
    let mut b = (p.len() as u16).to_le_bytes().to_vec();
    for s in p {
        push_cstr(&mut b, s);
    }
    if b.len() > usize::from(u16::MAX) {
        return text::err(line, "a constant pool holds at most 65535 bytes");
    }
    let mut o = Vec::new();
    a1::write_action(&mut o, op::CONSTANT_POOL, &b);
    Ok(o)
}

impl Asm {
    fn encode(&mut self, items: &[Item]) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        let mut fix: Vec<(usize, String, usize)> = Vec::new();
        self.emit(items, &mut out, &mut fix)?;
        for (at, l, n) in fix {
            let Some(&t) = self.labels.get(&l) else {
                return text::err(n, format!("no label {l}"));
            };
            let off = t as isize - (at as isize + 2);
            let Ok(off) = i16::try_from(off) else {
                return text::err(n, format!("{l} is too far for a jump ({off} bytes)"));
            };
            out[at..at + 2].copy_from_slice(&off.to_le_bytes());
        }
        Ok(out)
    }

    fn emit(
        &mut self,
        items: &[Item],
        out: &mut Vec<u8>,
        fix: &mut Vec<(usize, String, usize)>,
    ) -> Result<(), Error> {
        let size = |start: usize, out: &Vec<u8>| -> Result<u16, ()> {
            u16::try_from(out.len() - start).map_err(|_| ())
        };
        for it in items {
            match it {
                Item::Label(l) => {
                    self.labels.insert(l.clone(), out.len());
                }
                Item::Bytes(b) => out.extend_from_slice(b),
                // `resolve_pools` encodes these first.
                Item::Pool(_) | Item::Push(_) => unreachable!("resolve_pools encodes these"),
                Item::Jump(code, t, n) => {
                    a1::write_action(out, *code, &[0, 0]);
                    let at = out.len() - 2;
                    match t {
                        Target::Raw(o) => out[at..].copy_from_slice(&o.to_le_bytes()),
                        Target::Label(l) => fix.push((at, l.clone(), *n)),
                    }
                }
                Item::Block(code, head, body) => {
                    a1::write_action(out, *code, head);
                    let at = out.len() - 2;
                    let start = out.len();
                    self.emit(body, out, fix)?;
                    let Ok(s) = size(start, out) else {
                        return text::err(0, "a block of more than 65535 bytes");
                    };
                    out[at..at + 2].copy_from_slice(&s.to_le_bytes());
                }
                Item::Try(h, parts) => {
                    let mut h = h.clone();
                    a1::write_action(out, op::TRY, &h.encode());
                    let head_at = out.len() - h.encode().len();
                    for (k, p) in parts.iter().enumerate() {
                        let start = out.len();
                        self.emit(p, out, fix)?;
                        let Ok(s) = size(start, out) else {
                            return text::err(0, "a Try block of more than 65535 bytes");
                        };
                        h.sizes[k] = s;
                    }
                    let b = h.encode();
                    out[head_at..head_at + b.len()].copy_from_slice(&b);
                }
            }
        }
        Ok(())
    }
}
