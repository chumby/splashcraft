//! AVM1 action records: opcodes, an encoder for flat action lists, and a decoder and
//! disassembler (used by tests and tools).

use std::fmt::Write as _;

/// Action codes (SWF file format specification, "Actions").
pub mod op {
    pub const END: u8 = 0x00;
    pub const NEXT_FRAME: u8 = 0x04;
    pub const PREV_FRAME: u8 = 0x05;
    pub const PLAY: u8 = 0x06;
    pub const STOP: u8 = 0x07;
    pub const TOGGLE_QUALITY: u8 = 0x08;
    pub const STOP_SOUNDS: u8 = 0x09;
    pub const ADD: u8 = 0x0A;
    pub const SUBTRACT: u8 = 0x0B;
    pub const MULTIPLY: u8 = 0x0C;
    pub const DIVIDE: u8 = 0x0D;
    pub const EQUALS: u8 = 0x0E;
    pub const LESS: u8 = 0x0F;
    pub const AND: u8 = 0x10;
    pub const OR: u8 = 0x11;
    pub const NOT: u8 = 0x12;
    pub const STRING_EQUALS: u8 = 0x13;
    pub const STRING_LENGTH: u8 = 0x14;
    pub const STRING_EXTRACT: u8 = 0x15;
    pub const POP: u8 = 0x17;
    pub const TO_INTEGER: u8 = 0x18;
    pub const GET_VARIABLE: u8 = 0x1C;
    pub const SET_VARIABLE: u8 = 0x1D;
    pub const SET_TARGET2: u8 = 0x20;
    pub const STRING_ADD: u8 = 0x21;
    pub const GET_PROPERTY: u8 = 0x22;
    pub const SET_PROPERTY: u8 = 0x23;
    pub const CLONE_SPRITE: u8 = 0x24;
    pub const REMOVE_SPRITE: u8 = 0x25;
    pub const TRACE: u8 = 0x26;
    pub const START_DRAG: u8 = 0x27;
    pub const END_DRAG: u8 = 0x28;
    pub const STRING_LESS: u8 = 0x29;
    pub const THROW: u8 = 0x2A;
    pub const CAST_OP: u8 = 0x2B;
    pub const IMPLEMENTS_OP: u8 = 0x2C;
    pub const FSCOMMAND2: u8 = 0x2D;
    pub const RANDOM_NUMBER: u8 = 0x30;
    pub const MB_STRING_LENGTH: u8 = 0x31;
    pub const CHAR_TO_ASCII: u8 = 0x32;
    pub const ASCII_TO_CHAR: u8 = 0x33;
    pub const GET_TIME: u8 = 0x34;
    pub const MB_STRING_EXTRACT: u8 = 0x35;
    pub const MB_CHAR_TO_ASCII: u8 = 0x36;
    pub const MB_ASCII_TO_CHAR: u8 = 0x37;
    pub const DELETE: u8 = 0x3A;
    pub const DELETE2: u8 = 0x3B;
    pub const DEFINE_LOCAL: u8 = 0x3C;
    pub const CALL_FUNCTION: u8 = 0x3D;
    pub const RETURN: u8 = 0x3E;
    pub const MODULO: u8 = 0x3F;
    pub const NEW_OBJECT: u8 = 0x40;
    pub const DEFINE_LOCAL2: u8 = 0x41;
    pub const INIT_ARRAY: u8 = 0x42;
    pub const INIT_OBJECT: u8 = 0x43;
    pub const TYPE_OF: u8 = 0x44;
    pub const TARGET_PATH: u8 = 0x45;
    pub const ENUMERATE: u8 = 0x46;
    pub const ADD2: u8 = 0x47;
    pub const LESS2: u8 = 0x48;
    pub const EQUALS2: u8 = 0x49;
    pub const TO_NUMBER: u8 = 0x4A;
    pub const TO_STRING: u8 = 0x4B;
    pub const PUSH_DUPLICATE: u8 = 0x4C;
    pub const STACK_SWAP: u8 = 0x4D;
    pub const GET_MEMBER: u8 = 0x4E;
    pub const SET_MEMBER: u8 = 0x4F;
    pub const INCREMENT: u8 = 0x50;
    pub const DECREMENT: u8 = 0x51;
    pub const CALL_METHOD: u8 = 0x52;
    pub const NEW_METHOD: u8 = 0x53;
    pub const INSTANCE_OF: u8 = 0x54;
    pub const ENUMERATE2: u8 = 0x55;
    pub const BIT_AND: u8 = 0x60;
    pub const BIT_OR: u8 = 0x61;
    pub const BIT_XOR: u8 = 0x62;
    pub const BIT_LSHIFT: u8 = 0x63;
    pub const BIT_RSHIFT: u8 = 0x64;
    pub const BIT_URSHIFT: u8 = 0x65;
    pub const STRICT_EQUALS: u8 = 0x66;
    pub const GREATER: u8 = 0x67;
    pub const STRING_GREATER: u8 = 0x68;
    pub const EXTENDS: u8 = 0x69;
    pub const GOTO_FRAME: u8 = 0x81;
    pub const GET_URL: u8 = 0x83;
    pub const STORE_REGISTER: u8 = 0x87;
    pub const CONSTANT_POOL: u8 = 0x88;
    pub const STRICT_MODE: u8 = 0x89;
    pub const WAIT_FOR_FRAME: u8 = 0x8A;
    pub const SET_TARGET: u8 = 0x8B;
    pub const GOTO_LABEL: u8 = 0x8C;
    pub const WAIT_FOR_FRAME2: u8 = 0x8D;
    pub const DEFINE_FUNCTION2: u8 = 0x8E;
    pub const TRY: u8 = 0x8F;
    pub const WITH: u8 = 0x94;
    pub const PUSH: u8 = 0x96;
    pub const JUMP: u8 = 0x99;
    pub const GET_URL2: u8 = 0x9A;
    pub const DEFINE_FUNCTION: u8 = 0x9B;
    pub const IF: u8 = 0x9D;
    pub const CALL: u8 = 0x9E;
    pub const GOTO_FRAME2: u8 = 0x9F;
}

/// The mnemonic of an action code, as used by the disassembler.
pub fn name(code: u8) -> &'static str {
    use op::*;
    match code {
        END => "End",
        NEXT_FRAME => "NextFrame",
        PREV_FRAME => "PrevFrame",
        PLAY => "Play",
        STOP => "Stop",
        TOGGLE_QUALITY => "ToggleQuality",
        STOP_SOUNDS => "StopSounds",
        ADD => "Add",
        SUBTRACT => "Subtract",
        MULTIPLY => "Multiply",
        DIVIDE => "Divide",
        EQUALS => "Equals",
        LESS => "Less",
        AND => "And",
        OR => "Or",
        NOT => "Not",
        STRING_EQUALS => "StringEquals",
        STRING_LENGTH => "StringLength",
        STRING_EXTRACT => "StringExtract",
        POP => "Pop",
        TO_INTEGER => "ToInteger",
        GET_VARIABLE => "GetVariable",
        SET_VARIABLE => "SetVariable",
        SET_TARGET2 => "SetTarget2",
        STRING_ADD => "StringAdd",
        GET_PROPERTY => "GetProperty",
        SET_PROPERTY => "SetProperty",
        CLONE_SPRITE => "CloneSprite",
        REMOVE_SPRITE => "RemoveSprite",
        TRACE => "Trace",
        START_DRAG => "StartDrag",
        END_DRAG => "EndDrag",
        STRING_LESS => "StringLess",
        THROW => "Throw",
        CAST_OP => "CastOp",
        IMPLEMENTS_OP => "ImplementsOp",
        FSCOMMAND2 => "FSCommand2",
        RANDOM_NUMBER => "RandomNumber",
        MB_STRING_LENGTH => "MBStringLength",
        CHAR_TO_ASCII => "CharToAscii",
        ASCII_TO_CHAR => "AsciiToChar",
        GET_TIME => "GetTime",
        MB_STRING_EXTRACT => "MBStringExtract",
        MB_CHAR_TO_ASCII => "MBCharToAscii",
        MB_ASCII_TO_CHAR => "MBAsciiToChar",
        DELETE => "Delete",
        DELETE2 => "Delete2",
        DEFINE_LOCAL => "DefineLocal",
        CALL_FUNCTION => "CallFunction",
        RETURN => "Return",
        MODULO => "Modulo",
        NEW_OBJECT => "NewObject",
        DEFINE_LOCAL2 => "DefineLocal2",
        INIT_ARRAY => "InitArray",
        INIT_OBJECT => "InitObject",
        TYPE_OF => "TypeOf",
        TARGET_PATH => "TargetPath",
        ENUMERATE => "Enumerate",
        ADD2 => "Add2",
        LESS2 => "Less2",
        EQUALS2 => "Equals2",
        TO_NUMBER => "ToNumber",
        TO_STRING => "ToString",
        PUSH_DUPLICATE => "PushDuplicate",
        STACK_SWAP => "StackSwap",
        GET_MEMBER => "GetMember",
        SET_MEMBER => "SetMember",
        INCREMENT => "Increment",
        DECREMENT => "Decrement",
        CALL_METHOD => "CallMethod",
        NEW_METHOD => "NewMethod",
        INSTANCE_OF => "InstanceOf",
        ENUMERATE2 => "Enumerate2",
        BIT_AND => "BitAnd",
        BIT_OR => "BitOr",
        BIT_XOR => "BitXor",
        BIT_LSHIFT => "BitLShift",
        BIT_RSHIFT => "BitRShift",
        BIT_URSHIFT => "BitURShift",
        STRICT_EQUALS => "StrictEquals",
        GREATER => "Greater",
        STRING_GREATER => "StringGreater",
        EXTENDS => "Extends",
        GOTO_FRAME => "GotoFrame",
        GET_URL => "GetURL",
        STORE_REGISTER => "StoreRegister",
        CONSTANT_POOL => "ConstantPool",
        STRICT_MODE => "StrictMode",
        WAIT_FOR_FRAME => "WaitForFrame",
        SET_TARGET => "SetTarget",
        GOTO_LABEL => "GotoLabel",
        WAIT_FOR_FRAME2 => "WaitForFrame2",
        DEFINE_FUNCTION2 => "DefineFunction2",
        TRY => "Try",
        WITH => "With",
        PUSH => "Push",
        JUMP => "Jump",
        GET_URL2 => "GetURL2",
        DEFINE_FUNCTION => "DefineFunction",
        IF => "If",
        CALL => "Call",
        GOTO_FRAME2 => "GotoFrame2",
        _ => "Unknown",
    }
}

/// A value pushed by the Push action.
#[derive(Clone, Debug, PartialEq)]
pub enum PushValue {
    Str(Vec<u8>),
    Float(f32),
    Null,
    Undefined,
    Reg(u8),
    Bool(bool),
    Double(f64),
    Int(i32),
    Const(u16),
}

impl PushValue {
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            PushValue::Str(s) => {
                out.push(0);
                out.extend_from_slice(s);
                out.push(0);
            }
            PushValue::Float(f) => {
                out.push(1);
                out.extend_from_slice(&f.to_le_bytes());
            }
            PushValue::Null => out.push(2),
            PushValue::Undefined => out.push(3),
            PushValue::Reg(r) => {
                out.push(4);
                out.push(*r);
            }
            PushValue::Bool(b) => {
                out.push(5);
                out.push(*b as u8);
            }
            PushValue::Double(d) => {
                out.push(6);
                out.extend_from_slice(&encode_double(*d));
            }
            PushValue::Int(i) => {
                out.push(7);
                out.extend_from_slice(&i.to_le_bytes());
            }
            PushValue::Const(c) => {
                if *c < 256 {
                    out.push(8);
                    out.push(*c as u8);
                } else {
                    out.push(9);
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
    }
}

/// AVM1 doubles are stored as two little-endian 32-bit words, high word first.
pub fn encode_double(d: f64) -> [u8; 8] {
    let b = d.to_le_bytes();
    [b[4], b[5], b[6], b[7], b[0], b[1], b[2], b[3]]
}

pub fn decode_double(b: &[u8]) -> f64 {
    f64::from_le_bytes([b[4], b[5], b[6], b[7], b[0], b[1], b[2], b[3]])
}

/// Writes one action record: the code, and for codes >= 0x80 the 16-bit length and body.
pub fn write_action(out: &mut Vec<u8>, code: u8, body: &[u8]) {
    out.push(code);
    if code >= 0x80 {
        out.extend_from_slice(&(body.len() as u16).to_le_bytes());
        out.extend_from_slice(body);
    }
}

/// One decoded action record.
#[derive(Clone, Debug)]
pub struct Record<'a> {
    pub offset: usize,
    pub code: u8,
    pub body: &'a [u8],
    /// Offset just after the record.
    pub next: usize,
}

/// Splits an action list into records. Stops at the end of the data; a truncated record
/// ends the list.
pub fn records(data: &[u8]) -> Vec<Record<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let code = data[i];
        let (body, next) = if code >= 0x80 {
            if i + 3 > data.len() {
                break;
            }
            let len = u16::from_le_bytes([data[i + 1], data[i + 2]]) as usize;
            let end = (i + 3 + len).min(data.len());
            (&data[i + 3..end], end)
        } else {
            (&data[i..i], i + 1)
        };
        out.push(Record {
            offset: i,
            code,
            body,
            next,
        });
        i = next;
    }
    out
}

fn cstr(b: &[u8], i: &mut usize) -> Vec<u8> {
    let s = *i;
    while *i < b.len() && b[*i] != 0 {
        *i += 1;
    }
    let r = b[s..*i].to_vec();
    if *i < b.len() {
        *i += 1;
    }
    r
}

/// Decodes the values of a Push body.
pub fn decode_push(b: &[u8]) -> Vec<PushValue> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let t = b[i];
        i += 1;
        let need = |n: usize| i + n <= b.len();
        let v = match t {
            0 => PushValue::Str(cstr(b, &mut i)),
            1 if need(4) => {
                let v = f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
                i += 4;
                PushValue::Float(v)
            }
            2 => PushValue::Null,
            3 => PushValue::Undefined,
            4 if need(1) => {
                i += 1;
                PushValue::Reg(b[i - 1])
            }
            5 if need(1) => {
                i += 1;
                PushValue::Bool(b[i - 1] != 0)
            }
            6 if need(8) => {
                let v = decode_double(&b[i..i + 8]);
                i += 8;
                PushValue::Double(v)
            }
            7 if need(4) => {
                let v = i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
                i += 4;
                PushValue::Int(v)
            }
            8 if need(1) => {
                i += 1;
                PushValue::Const(b[i - 1] as u16)
            }
            9 if need(2) => {
                let v = u16::from_le_bytes([b[i], b[i + 1]]);
                i += 2;
                PushValue::Const(v)
            }
            _ => break,
        };
        out.push(v);
    }
    out
}

fn quote(s: &[u8]) -> String {
    let s = String::from_utf8_lossy(s);
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 32 => {
                let _ = write!(o, "\\x{:02x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn fmt_double(d: f64) -> String {
    if d.is_finite() && d == d.trunc() && d.abs() < 1e15 {
        if d == 0.0 && d.is_sign_negative() {
            "-0.0".into()
        } else {
            format!("{d:.1}")
        }
    } else {
        format!("{d:?}")
    }
}

/// Disassembly options.
#[derive(Clone, Copy, Debug, Default)]
pub struct DisasmOptions {
    /// Resolve constant pool references to the strings they name (the pool itself is still
    /// listed), so that two lists that differ only in pool order compare equal apart from the
    /// pool line.
    pub resolve_pool: bool,
}

/// Disassembles an action list. Jump targets are shown as labels `L<n>`, numbered by
/// position, so two lists with the same structure give the same text.
pub fn disassemble(data: &[u8], opts: DisasmOptions) -> String {
    let recs = records(data);
    // Collect branch targets.
    let mut targets: Vec<usize> = Vec::new();
    for r in &recs {
        if (r.code == op::JUMP || r.code == op::IF) && r.body.len() >= 2 {
            let off = i16::from_le_bytes([r.body[0], r.body[1]]) as isize;
            targets.push((r.next as isize + off) as usize);
        }
    }
    targets.sort_unstable();
    targets.dedup();
    let label = |t: usize| -> String {
        match targets.binary_search(&t) {
            Ok(i) => format!("L{}", i + 1),
            Err(_) => format!("@{t}"),
        }
    };
    let mut pools: Vec<Vec<Vec<u8>>> = vec![Vec::new()];
    let mut out = String::new();
    // Ends of enclosing blocks (functions, with, try), for indentation.
    let mut ends: Vec<usize> = Vec::new();
    let mut pool_at_end: Vec<(usize, Vec<Vec<u8>>)> = Vec::new();
    for r in &recs {
        while ends.last().is_some_and(|&e| r.offset >= e) {
            ends.pop();
        }
        while pool_at_end.last().is_some_and(|(e, _)| r.offset >= *e) {
            let (_, p) = pool_at_end.pop().unwrap();
            pools.push(p);
        }
        if targets.binary_search(&r.offset).is_ok() {
            let _ = writeln!(out, "{}:", label(r.offset));
        }
        let ind = "  ".repeat(ends.len() + 1);
        let b = r.body;
        let mut line = name(r.code).to_string();
        if name(r.code) == "Unknown" {
            let _ = write!(line, " 0x{:02x}", r.code);
        }
        match r.code {
            op::PUSH => {
                let pool = pools.last().unwrap();
                let vals: Vec<String> = decode_push(b)
                    .iter()
                    .map(|v| match v {
                        PushValue::Str(s) => quote(s),
                        PushValue::Float(f) => format!("float:{f:?}"),
                        PushValue::Null => "null".into(),
                        PushValue::Undefined => "undefined".into(),
                        PushValue::Reg(r) => format!("r:{r}"),
                        PushValue::Bool(b) => format!("{b}"),
                        PushValue::Double(d) => format!("double:{}", fmt_double(*d)),
                        PushValue::Int(i) => format!("{i}"),
                        PushValue::Const(c) => {
                            if opts.resolve_pool {
                                match pool.get(*c as usize) {
                                    Some(s) => quote(s),
                                    None => format!("c:{c}?"),
                                }
                            } else {
                                format!("c:{c}")
                            }
                        }
                    })
                    .collect();
                let _ = write!(line, " {}", vals.join(", "));
            }
            op::CONSTANT_POOL => {
                let mut i = 2;
                let mut p = Vec::new();
                while i < b.len() {
                    p.push(cstr(b, &mut i));
                }
                let strs: Vec<String> = p.iter().map(|s| quote(s)).collect();
                let _ = write!(line, " [{}]", strs.join(", "));
                *pools.last_mut().unwrap() = p;
            }
            op::JUMP | op::IF if b.len() >= 2 => {
                let off = i16::from_le_bytes([b[0], b[1]]) as isize;
                let _ = write!(line, " {}", label((r.next as isize + off) as usize));
            }
            op::GOTO_FRAME if b.len() >= 2 => {
                let _ = write!(line, " {}", u16::from_le_bytes([b[0], b[1]]));
            }
            op::GET_URL => {
                let mut i = 0;
                let u = cstr(b, &mut i);
                let t = cstr(b, &mut i);
                let _ = write!(line, " {} {}", quote(&u), quote(&t));
            }
            op::STORE_REGISTER | op::GET_URL2 | op::WAIT_FOR_FRAME2 if !b.is_empty() => {
                let _ = write!(line, " {}", b[0]);
            }
            op::WAIT_FOR_FRAME if b.len() >= 3 => {
                let _ = write!(line, " {} {}", u16::from_le_bytes([b[0], b[1]]), b[2]);
            }
            op::SET_TARGET | op::GOTO_LABEL => {
                let mut i = 0;
                let _ = write!(line, " {}", quote(&cstr(b, &mut i)));
            }
            op::GOTO_FRAME2 if !b.is_empty() => {
                let _ = write!(line, " flags:{}", b[0]);
                if b[0] & 2 != 0 && b.len() >= 3 {
                    let _ = write!(line, " bias:{}", u16::from_le_bytes([b[1], b[2]]));
                }
            }
            op::WITH if b.len() >= 2 => {
                let size = u16::from_le_bytes([b[0], b[1]]) as usize;
                let _ = write!(line, " size:{size}");
                ends.push(r.next + size);
            }
            op::DEFINE_FUNCTION => {
                let mut i = 0;
                let n = cstr(b, &mut i);
                let np = if i + 2 <= b.len() {
                    u16::from_le_bytes([b[i], b[i + 1]])
                } else {
                    0
                };
                i += 2;
                let mut ps = Vec::new();
                for _ in 0..np {
                    ps.push(String::from_utf8_lossy(&cstr(b, &mut i)).into_owned());
                }
                let size = if i + 2 <= b.len() {
                    u16::from_le_bytes([b[i], b[i + 1]])
                } else {
                    0
                };
                let _ = write!(
                    line,
                    " {}({}) size:{}",
                    String::from_utf8_lossy(&n),
                    ps.join(", "),
                    size
                );
                ends.push(r.next + size as usize);
                pool_at_end.push((r.next + size as usize, pools.last().unwrap().clone()));
            }
            op::DEFINE_FUNCTION2 => {
                let mut i = 0;
                let n = cstr(b, &mut i);
                let g = |i: usize| -> u16 {
                    if i + 2 <= b.len() {
                        u16::from_le_bytes([b[i], b[i + 1]])
                    } else {
                        0
                    }
                };
                let np = g(i);
                let nregs = b.get(i + 2).copied().unwrap_or(0);
                let flags = g(i + 3);
                i += 5;
                let mut ps = Vec::new();
                for _ in 0..np {
                    let reg = b.get(i).copied().unwrap_or(0);
                    i += 1;
                    let pn = String::from_utf8_lossy(&cstr(b, &mut i)).into_owned();
                    ps.push(format!("{reg}:{pn}"));
                }
                let size = g(i);
                let _ = write!(
                    line,
                    " {}({}) nregs:{} flags:{} size:{}",
                    String::from_utf8_lossy(&n),
                    ps.join(", "),
                    nregs,
                    flags,
                    size
                );
                ends.push(r.next + size as usize);
                pool_at_end.push((r.next + size as usize, pools.last().unwrap().clone()));
            }
            op::TRY if b.len() >= 7 => {
                let flags = b[0];
                let ts = u16::from_le_bytes([b[1], b[2]]);
                let cs = u16::from_le_bytes([b[3], b[4]]);
                let fs = u16::from_le_bytes([b[5], b[6]]);
                let catch = if flags & 4 != 0 {
                    format!("r:{}", b.get(7).copied().unwrap_or(0))
                } else {
                    let mut i = 7;
                    quote(&cstr(b, &mut i))
                };
                let _ = write!(
                    line,
                    " flags:{flags} try:{ts} catch:{cs} finally:{fs} var:{catch}"
                );
            }
            _ => {
                if r.code >= 0x80 && !matches!(r.code, op::CALL) && !b.is_empty() {
                    let _ = write!(line, " {:02x?}", b);
                }
            }
        }
        let _ = writeln!(out, "{ind}{line}");
    }
    if targets.binary_search(&data.len()).is_ok() {
        let _ = writeln!(out, "{}:", label(data.len()));
    }
    out
}
