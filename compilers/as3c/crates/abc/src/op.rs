//! AVM2 opcodes: names, operand formats, and an instruction decoder/encoder.
//!
//! The operand formats and the set of known opcodes follow ASC's `macromedia.abc.Decoder`
//! (which is what ASC uses to read ABC back); names follow `ActionBlockConstants`.

use crate::read::{Cursor, ReadError};

/// How an opcode's operands are encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    None,
    /// One variable-length integer.
    U30,
    /// Two variable-length integers.
    U30U30,
    /// One byte (`pushbyte`, `getscopeobject`).
    U8,
    /// A signed 24-bit branch offset, relative to the end of the instruction.
    Branch,
    /// `lookupswitch`: s24 default, u30 case count - 1, then that many + 1 s24 offsets, all
    /// relative to the start of the instruction.
    LookupSwitch,
    /// `debug`: u8 kind, u30 name, u8 register, u30 extra.
    Debug,
    /// `bkptline`: one u30 that ASC's Decoder reads and drops.
    BkptLine,
}

#[derive(Clone, Copy, Debug)]
pub struct OpInfo {
    pub code: u8,
    pub name: &'static str,
    /// The `Visitor` method ASC's Decoder calls.
    pub visitor: &'static str,
    pub fmt: Fmt,
}

macro_rules! ops {
    ($($code:literal $name:ident $fmt:ident $(=> $vis:literal)?;)*) => {
        const OPS: &[OpInfo] = &[$(OpInfo {
            code: $code,
            name: stringify!($name),
            visitor: ops!(@vis $name $($vis)?),
            fmt: Fmt::$fmt,
        }),*];
    };
    (@vis $name:ident $vis:literal) => { $vis };
    (@vis $name:ident) => { concat!("OP_", stringify!($name)) };
}

ops! {
    0x01 bkpt None; 0x02 nop None; 0x03 throw None; 0x04 getsuper U30; 0x05 setsuper U30;
    0x06 dxns U30; 0x07 dxnslate None; 0x08 kill U30; 0x09 label None;
    0x0c ifnlt Branch; 0x0d ifnle Branch; 0x0e ifngt Branch; 0x0f ifnge Branch; 0x10 jump Branch;
    0x11 iftrue Branch; 0x12 iffalse Branch; 0x13 ifeq Branch; 0x14 ifne Branch; 0x15 iflt Branch;
    0x16 ifle Branch; 0x17 ifgt Branch; 0x18 ifge Branch; 0x19 ifstricteq Branch;
    0x1a ifstrictne Branch; 0x1b lookupswitch LookupSwitch; 0x1c pushwith None; 0x1d popscope None;
    0x1e nextname None; 0x1f hasnext None; 0x20 pushnull None; 0x21 pushundefined None;
    0x22 pushuninitialized U30 => "OP_pushconstant"; 0x23 nextvalue None; 0x24 pushbyte U8;
    0x25 pushshort U30; 0x26 pushtrue None; 0x27 pushfalse None; 0x28 pushnan None; 0x29 pop None;
    0x2a dup None; 0x2b swap None; 0x2c pushstring U30; 0x2d pushint U30; 0x2e pushuint U30;
    0x2f pushdouble U30; 0x30 pushscope None; 0x31 pushnamespace U30; 0x32 hasnext2 U30U30;
    0x33 pushdecimal U30; 0x34 pushdnan None;
    0x35 li8 None; 0x36 li16 None; 0x37 li32 None; 0x38 lf32 None; 0x39 lf64 None; 0x3a si8 None;
    0x3b si16 None; 0x3c si32 None; 0x3d sf32 None; 0x3e sf64 None;
    0x40 newfunction U30; 0x41 call U30; 0x42 construct U30; 0x43 callmethod U30U30;
    0x44 callstatic U30U30; 0x45 callsuper U30U30; 0x46 callproperty U30U30; 0x47 returnvoid None;
    0x48 returnvalue None; 0x49 constructsuper U30; 0x4a constructprop U30U30;
    0x4c callproplex U30U30; 0x4e callsupervoid U30U30; 0x4f callpropvoid U30U30;
    0x50 sxi1 None; 0x51 sxi8 None; 0x52 sxi16 None; 0x53 applytype U30;
    0x55 newobject U30; 0x56 newarray U30; 0x57 newactivation None; 0x58 newclass U30;
    0x59 getdescendants U30; 0x5a newcatch U30; 0x5b deldescendants None;
    0x5d findpropstrict U30; 0x5e findproperty U30; 0x5f finddef U30; 0x60 getlex U30;
    0x61 setproperty U30; 0x62 getlocal U30; 0x63 setlocal U30; 0x64 getglobalscope None;
    0x65 getscopeobject U8; 0x66 getproperty U30; 0x68 initproperty U30; 0x6a deleteproperty U30;
    0x6c getslot U30; 0x6d setslot U30; 0x6e getglobalslot U30; 0x6f setglobalslot U30;
    0x70 convert_s None; 0x71 esc_xelem None; 0x72 esc_xattr None; 0x73 convert_i None;
    0x74 convert_u None; 0x75 convert_d None; 0x76 convert_b None; 0x77 convert_o None;
    0x78 checkfilter None; 0x79 convert_m None; 0x7a convert_m_p U30;
    0x80 coerce U30; 0x81 coerce_b None; 0x82 coerce_a None; 0x83 coerce_i None; 0x84 coerce_d None;
    0x85 coerce_s None; 0x86 astype U30; 0x87 astypelate None; 0x88 coerce_u None; 0x89 coerce_o None;
    0x8f negate_p U30; 0x90 negate None; 0x91 increment None; 0x92 inclocal U30; 0x93 decrement None;
    0x94 declocal U30; 0x95 typeof None; 0x96 not None; 0x97 bitnot None;
    0x9c increment_p U30; 0x9d inclocal_p U30U30; 0x9e decrement_p U30; 0x9f declocal_p U30U30;
    0xa0 add None; 0xa1 subtract None; 0xa2 multiply None; 0xa3 divide None; 0xa4 modulo None;
    0xa5 lshift None; 0xa6 rshift None; 0xa7 urshift None; 0xa8 bitand None; 0xa9 bitor None;
    0xaa bitxor None; 0xab equals None; 0xac strictequals None; 0xad lessthan None;
    0xae lessequals None; 0xaf greaterthan None; 0xb0 greaterequals None; 0xb1 instanceof None;
    0xb2 istype U30; 0xb3 istypelate None; 0xb4 in None;
    0xb5 add_p U30; 0xb6 subtract_p U30; 0xb7 multiply_p U30; 0xb8 divide_p U30; 0xb9 modulo_p U30;
    0xc0 increment_i None; 0xc1 decrement_i None; 0xc2 inclocal_i U30; 0xc3 declocal_i U30;
    0xc4 negate_i None; 0xc5 add_i None; 0xc6 subtract_i None; 0xc7 multiply_i None;
    0xd0 getlocal0 None; 0xd1 getlocal1 None; 0xd2 getlocal2 None; 0xd3 getlocal3 None;
    0xd4 setlocal0 None; 0xd5 setlocal1 None; 0xd6 setlocal2 None; 0xd7 setlocal3 None;
    0xef debug Debug; 0xf0 debugline U30; 0xf1 debugfile U30; 0xf2 bkptline BkptLine;
    0xf3 timestamp None;
}

static TABLE: [Option<OpInfo>; 256] = {
    let mut t: [Option<OpInfo>; 256] = [None; 256];
    let mut i = 0;
    while i < OPS.len() {
        t[OPS[i].code as usize] = Some(OPS[i]);
        i += 1;
    }
    t
};

/// The opcode's description, or `None` if ASC's Decoder does not know it.
pub fn info(code: u8) -> Option<&'static OpInfo> {
    TABLE[code as usize].as_ref()
}

/// Decoded operands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Args {
    None,
    U30(u32),
    U30U30(u32, u32),
    U8(u8),
    Branch(i32),
    LookupSwitch { default: i32, cases: Vec<i32> },
    Debug { kind: u8, name: u32, reg: u8, extra: u32 },
    BkptLine(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instr {
    /// Offset of the opcode byte in the method's code.
    pub offset: u32,
    pub op: u8,
    pub args: Args,
}

/// Read one instruction's operands for `fmt`.
pub fn read_args(c: &mut Cursor, fmt: Fmt) -> Result<Args, ReadError> {
    Ok(match fmt {
        Fmt::None => Args::None,
        Fmt::U30 => Args::U30(c.u30()?),
        Fmt::U30U30 => {
            let a = c.u30()?;
            Args::U30U30(a, c.u30()?)
        }
        Fmt::U8 => Args::U8(c.u8()?),
        Fmt::Branch => Args::Branch(c.s24()?),
        Fmt::LookupSwitch => {
            let default = c.s24()?;
            let n = c.u30()? as usize;
            if n >= c.data.len() {
                return c.err("lookupswitch case count exceeds the code");
            }
            let mut cases = Vec::with_capacity(n + 1);
            for _ in 0..=n {
                cases.push(c.s24()?);
            }
            Args::LookupSwitch { default, cases }
        }
        Fmt::Debug => {
            let kind = c.u8()?;
            let name = c.u30()?;
            let reg = c.u8()?;
            Args::Debug { kind, name, reg, extra: c.u30()? }
        }
        Fmt::BkptLine => Args::BkptLine(c.u30()?),
    })
}

/// Decode a method's code. Fails on an unknown opcode or an operand that runs past the end.
pub fn decode(code: &[u8]) -> Result<Vec<Instr>, ReadError> {
    let mut c = Cursor::new(code);
    let mut out = Vec::new();
    while !c.at_end() {
        let offset = c.pos as u32;
        let op = c.u8()?;
        let Some(i) = info(op) else {
            c.pos -= 1;
            return c.err(format!("unknown opcode?? {op}"));
        };
        let args = read_args(&mut c, i.fmt)?;
        out.push(Instr { offset, op, args });
    }
    Ok(out)
}

/// Encode instructions (offsets are ignored; branch operands are written as given).
pub fn encode(instrs: &[Instr]) -> Vec<u8> {
    use crate::write::{s24, u30};
    let mut o = Vec::new();
    for i in instrs {
        o.push(i.op);
        match &i.args {
            Args::None => {}
            Args::U30(a) | Args::BkptLine(a) => u30(&mut o, *a),
            Args::U30U30(a, b) => {
                u30(&mut o, *a);
                u30(&mut o, *b);
            }
            Args::U8(a) => o.push(*a),
            Args::Branch(a) => s24(&mut o, *a),
            Args::LookupSwitch { default, cases } => {
                s24(&mut o, *default);
                u30(&mut o, cases.len().saturating_sub(1) as u32);
                for &c in cases {
                    s24(&mut o, c);
                }
            }
            Args::Debug { kind, name, reg, extra } => {
                o.push(*kind);
                u30(&mut o, *name);
                o.push(*reg);
                u30(&mut o, *extra);
            }
        }
    }
    o
}
