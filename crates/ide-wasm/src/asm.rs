//! Bytecode for one method body, and the constant pool it draws on.

use as3c_abc::model::{AbcFile, Exception, MethodBody, MethodInfo, Multiname, Namespace, kind};
use as3c_abc::write::{s24, u30};
use std::collections::HashMap;

/// The opcodes used, by the names of `as3c_abc::op`.
pub(crate) mod op {
    pub const THROW: u8 = 0x03;
    pub const LABEL: u8 = 0x09;
    pub const IFNLT: u8 = 0x0c;
    pub const IFNLE: u8 = 0x0d;
    pub const IFNGT: u8 = 0x0e;
    pub const IFNGE: u8 = 0x0f;
    pub const JUMP: u8 = 0x10;
    pub const IFTRUE: u8 = 0x11;
    pub const IFFALSE: u8 = 0x12;
    pub const IFEQ: u8 = 0x13;
    pub const IFNE: u8 = 0x14;
    pub const IFLT: u8 = 0x15;
    pub const IFLE: u8 = 0x16;
    pub const IFGT: u8 = 0x17;
    pub const IFGE: u8 = 0x18;
    pub const LOOKUPSWITCH: u8 = 0x1b;
    pub const PUSHBYTE: u8 = 0x24;
    pub const PUSHSHORT: u8 = 0x25;
    pub const PUSHTRUE: u8 = 0x26;
    pub const PUSHFALSE: u8 = 0x27;
    pub const POP: u8 = 0x29;
    pub const DUP: u8 = 0x2a;
    pub const SWAP: u8 = 0x2b;
    pub const PUSHSTRING: u8 = 0x2c;
    pub const PUSHINT: u8 = 0x2d;
    pub const PUSHDOUBLE: u8 = 0x2f;
    pub const PUSHSCOPE: u8 = 0x30;
    pub const LI8: u8 = 0x35;
    pub const LI16: u8 = 0x36;
    pub const LI32: u8 = 0x37;
    pub const LF32: u8 = 0x38;
    pub const LF64: u8 = 0x39;
    pub const SI8: u8 = 0x3a;
    pub const SI16: u8 = 0x3b;
    pub const SI32: u8 = 0x3c;
    pub const SF32: u8 = 0x3d;
    pub const SF64: u8 = 0x3e;
    pub const CALL: u8 = 0x41;
    pub const CALLPROPERTY: u8 = 0x46;
    pub const RETURNVOID: u8 = 0x47;
    pub const RETURNVALUE: u8 = 0x48;
    pub const CONSTRUCTSUPER: u8 = 0x49;
    pub const CALLPROPVOID: u8 = 0x4f;
    pub const SXI8: u8 = 0x51;
    pub const SXI16: u8 = 0x52;
    pub const NEWCLASS: u8 = 0x58;
    pub const GETLEX: u8 = 0x60;
    pub const SETPROPERTY: u8 = 0x61;
    pub const GETLOCAL: u8 = 0x62;
    pub const SETLOCAL: u8 = 0x63;
    pub const GETSCOPEOBJECT: u8 = 0x65;
    pub const GETPROPERTY: u8 = 0x66;
    pub const INITPROPERTY: u8 = 0x68;
    pub const CONVERT_I: u8 = 0x73;
    pub const CONVERT_U: u8 = 0x74;
    pub const CONVERT_D: u8 = 0x75;
    pub const CONVERT_B: u8 = 0x76;
    pub const NEGATE: u8 = 0x90;
    pub const NOT: u8 = 0x96;
    pub const ADD: u8 = 0xa0;
    pub const SUBTRACT: u8 = 0xa1;
    pub const MULTIPLY: u8 = 0xa2;
    pub const DIVIDE: u8 = 0xa3;
    pub const MODULO: u8 = 0xa4;
    pub const LSHIFT: u8 = 0xa5;
    pub const RSHIFT: u8 = 0xa6;
    pub const URSHIFT: u8 = 0xa7;
    pub const BITAND: u8 = 0xa8;
    pub const BITOR: u8 = 0xa9;
    pub const BITXOR: u8 = 0xaa;
    pub const EQUALS: u8 = 0xab;
    pub const LESSTHAN: u8 = 0xad;
    pub const LESSEQUALS: u8 = 0xae;
    pub const GREATERTHAN: u8 = 0xaf;
    pub const GREATEREQUALS: u8 = 0xb0;
    pub const INCREMENT_I: u8 = 0xc0;
    pub const DECREMENT_I: u8 = 0xc1;
    pub const NEGATE_I: u8 = 0xc4;
    pub const ADD_I: u8 = 0xc5;
    pub const SUBTRACT_I: u8 = 0xc6;
    pub const MULTIPLY_I: u8 = 0xc7;
}

/// The constant pool, each value once.
#[derive(Default)]
pub(crate) struct Pool {
    pub abc: AbcFile,
    ints: HashMap<i32, u32>,
    doubles: HashMap<u64, u32>,
    strings: HashMap<Vec<u8>, u32>,
    namespaces: HashMap<Namespace, u32>,
    names: HashMap<Multiname, u32>,
}

fn intern<K: Clone + Eq + std::hash::Hash, V>(
    map: &mut HashMap<K, u32>,
    list: &mut Vec<V>,
    k: &K,
    v: impl FnOnce() -> V,
) -> u32 {
    if let Some(&i) = map.get(k) {
        return i;
    }
    list.push(v());
    let i = list.len() as u32;
    map.insert(k.clone(), i);
    i
}

impl Pool {
    pub fn int(&mut self, v: i32) -> u32 {
        intern(&mut self.ints, &mut self.abc.cpool.ints, &v, || v)
    }
    pub fn double(&mut self, bits: u64) -> u32 {
        let list = &mut self.abc.cpool.doubles;
        intern(&mut self.doubles, list, &bits, || f64::from_bits(bits))
    }
    pub fn string(&mut self, s: &str) -> u32 {
        let k = s.as_bytes().to_vec();
        let list = &mut self.abc.cpool.strings;
        intern(&mut self.strings, list, &k, || k.clone())
    }
    pub fn namespace(&mut self, kind: u8, name: &str) -> u32 {
        let name = self.string(name);
        let k = Namespace { kind, name };
        let list = &mut self.abc.cpool.namespaces;
        intern(&mut self.namespaces, list, &k, || k)
    }
    fn qname(&mut self, ns: u32, name: &str) -> u32 {
        let name = self.string(name);
        let k = Multiname::QName {
            attr: false,
            ns,
            name,
        };
        let list = &mut self.abc.cpool.multinames;
        intern(&mut self.names, list, &k, || k.clone())
    }
    /// A public name in a package (`""` for a public member).
    pub fn public(&mut self, package: &str, name: &str) -> u32 {
        let ns = self.namespace(kind::PACKAGE_NS, package);
        self.qname(ns, name)
    }
    /// A private member of the module's class.
    pub fn private(&mut self, name: &str) -> u32 {
        let ns = self.namespace(kind::PRIVATE_NS, "");
        self.qname(ns, name)
    }
    pub fn method(&mut self, info: MethodInfo) -> u32 {
        self.abc.methods.push(info);
        self.abc.methods.len() as u32 - 1
    }
    /// A method and its body.
    pub fn body(&mut self, info: MethodInfo, asm: Asm, locals: u32) -> u32 {
        let method = self.method(info);
        debug_assert!(asm.fixups.iter().all(|f| asm.labels[f.label].is_some()));
        let mut code = asm.code;
        for f in asm.fixups {
            let to = asm.labels[f.label].unwrap_or(0) as i32;
            let mut b = Vec::new();
            s24(&mut b, to - f.base as i32);
            code[f.at..f.at + 3].copy_from_slice(&b);
        }
        self.abc.bodies.push(MethodBody {
            method,
            max_stack: asm.max as u32 + 1,
            local_count: locals,
            init_scope_depth: 5,
            max_scope_depth: 5 + asm.scopes,
            code,
            exceptions: asm.exceptions,
            traits: Vec::new(),
        });
        method
    }
}

pub(crate) type Label = usize;

struct Fixup {
    at: usize,
    base: usize,
    label: Label,
}

/// A body's code as it is written, with the operand stack's depth.
#[derive(Default)]
pub(crate) struct Asm {
    pub code: Vec<u8>,
    pub depth: i32,
    max: i32,
    pub scopes: u32,
    labels: Vec<Option<usize>>,
    /// Whether each label is branched to.
    used: Vec<bool>,
    fixups: Vec<Fixup>,
    pub exceptions: Vec<Exception>,
}

impl Asm {
    pub fn stack(&mut self, change: i32) {
        self.depth += change;
        debug_assert!(self.depth >= 0, "operand stack below empty");
        self.max = self.max.max(self.depth);
    }
    /// An instruction without operands that changes the stack's depth by `change`.
    pub fn op(&mut self, op: u8, change: i32) {
        self.code.push(op);
        self.stack(change);
    }
    pub fn op1(&mut self, op: u8, a: u32, change: i32) {
        self.code.push(op);
        u30(&mut self.code, a);
        self.stack(change);
    }
    pub fn get(&mut self, reg: u32) {
        match reg {
            0..=3 => self.op(0xd0 + reg as u8, 1),
            _ => self.op1(op::GETLOCAL, reg, 1),
        }
    }
    pub fn set(&mut self, reg: u32) {
        match reg {
            0..=3 => self.op(0xd4 + reg as u8, -1),
            _ => self.op1(op::SETLOCAL, reg, -1),
        }
    }
    pub fn int(&mut self, pool: &mut Pool, v: i32) {
        if let Ok(b) = i8::try_from(v) {
            self.code.extend([op::PUSHBYTE, b as u8]);
            self.stack(1);
        } else if let Ok(s) = i16::try_from(v) {
            self.op1(op::PUSHSHORT, u32::from(s as u16), 1);
        } else {
            self.op1(op::PUSHINT, pool.int(v), 1);
        }
    }
    pub fn double(&mut self, pool: &mut Pool, bits: u64) {
        self.op1(op::PUSHDOUBLE, pool.double(bits), 1);
    }
    /// A call of `this`'s method (`this` below the arguments).
    pub fn call(&mut self, name: u32, args: u32, result: bool) {
        let op = if result {
            op::CALLPROPERTY
        } else {
            op::CALLPROPVOID
        };
        self.code.push(op);
        u30(&mut self.code, name);
        u30(&mut self.code, args);
        self.stack(i32::from(result) - args as i32 - 1);
    }
    /// `this`'s property.
    pub fn this_get(&mut self, name: u32) {
        self.get(0);
        self.op1(op::GETPROPERTY, name, 0);
    }
    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        self.used.push(false);
        self.labels.len() - 1
    }
    pub fn used(&self, l: Label) -> bool {
        self.used[l]
    }
    /// The label stands here; `backward`: it is branched to from below.
    pub fn place(&mut self, l: Label, depth: i32, backward: bool) {
        self.labels[l] = Some(self.code.len());
        self.depth = depth;
        if backward {
            self.op(op::LABEL, 0);
        }
    }
    pub fn branch(&mut self, op: u8, l: Label, change: i32) {
        self.code.push(op);
        let at = self.code.len();
        self.code.extend([0; 3]);
        self.used[l] = true;
        self.fixups.push(Fixup {
            at,
            base: at + 3,
            label: l,
        });
        self.stack(change);
    }
    /// `lookupswitch` on the int on top; `cases` isn't empty.
    pub fn switch(&mut self, cases: &[Label], default: Label) {
        let base = self.code.len();
        self.code.push(op::LOOKUPSWITCH);
        let mut to = |code: &mut Vec<u8>, label| {
            let at = code.len();
            code.extend([0; 3]);
            self.used[label] = true;
            self.fixups.push(Fixup { at, base, label });
        };
        to(&mut self.code, default);
        u30(&mut self.code, cases.len() as u32 - 1);
        for &c in cases {
            to(&mut self.code, c);
        }
        self.stack(-1);
    }
}
