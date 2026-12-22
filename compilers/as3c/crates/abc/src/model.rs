//! The ABC data model. It mirrors the file layout one to one: every index is the raw index
//! stored in the file (constant pool indices are 1-based, 0 meaning "none" or "any"), and
//! nothing is resolved. [`crate::read`] and [`crate::write`] convert it losslessly: a file read
//! and written again is byte for byte the same, provided its variable-length integers are
//! encoded the way ASC encodes them (minimal length, nothing above bit 31 in a fifth byte).
//! ASC, Flex and legacy 5.5 output all is; Shumway's ESC sign-extends negative values into the
//! fifth byte (`ff ff ff ff 7f`), which ASC's reader and ours both drop.

/// Constant kinds (`CONSTANT_*` in ASC's `ActionBlockConstants`).
pub mod kind {
    pub const UTF8: u8 = 0x01;
    pub const DECIMAL: u8 = 0x02;
    pub const INT: u8 = 0x03;
    pub const UINT: u8 = 0x04;
    pub const PRIVATE_NS: u8 = 0x05;
    pub const DOUBLE: u8 = 0x06;
    pub const QNAME: u8 = 0x07;
    pub const NAMESPACE: u8 = 0x08;
    pub const MULTINAME: u8 = 0x09;
    pub const FALSE: u8 = 0x0A;
    pub const TRUE: u8 = 0x0B;
    pub const NULL: u8 = 0x0C;
    pub const QNAME_A: u8 = 0x0D;
    pub const MULTINAME_A: u8 = 0x0E;
    pub const RTQNAME: u8 = 0x0F;
    pub const RTQNAME_A: u8 = 0x10;
    pub const RTQNAME_L: u8 = 0x11;
    pub const RTQNAME_LA: u8 = 0x12;
    pub const NAMESPACE_SET: u8 = 0x15;
    pub const PACKAGE_NS: u8 = 0x16;
    pub const PACKAGE_INTERNAL_NS: u8 = 0x17;
    pub const PROTECTED_NS: u8 = 0x18;
    pub const EXPLICIT_NS: u8 = 0x19;
    pub const STATIC_PROTECTED_NS: u8 = 0x1A;
    pub const MULTINAME_L: u8 = 0x1B;
    pub const MULTINAME_LA: u8 = 0x1C;
    pub const TYPE_NAME: u8 = 0x1D;

    /// True for the namespace kinds ASC accepts in the namespace pool.
    pub fn is_namespace(k: u8) -> bool {
        matches!(k, PRIVATE_NS | NAMESPACE | PACKAGE_NS | PACKAGE_INTERNAL_NS | PROTECTED_NS | EXPLICIT_NS | STATIC_PROTECTED_NS)
    }
}

/// Trait kinds (low four bits of the kind byte) and flags (high four bits).
pub mod trait_kind {
    pub const SLOT: u8 = 0;
    pub const METHOD: u8 = 1;
    pub const GETTER: u8 = 2;
    pub const SETTER: u8 = 3;
    pub const CLASS: u8 = 4;
    pub const FUNCTION: u8 = 5;
    pub const CONST: u8 = 6;
    pub const FLAG_FINAL: u8 = 0x10;
    pub const FLAG_OVERRIDE: u8 = 0x20;
    pub const FLAG_METADATA: u8 = 0x40;
}

/// `MethodInfo` flags.
pub mod method_flag {
    pub const NEED_ARGUMENTS: u8 = 0x01;
    pub const NEED_ACTIVATION: u8 = 0x02;
    pub const NEED_REST: u8 = 0x04;
    pub const HAS_OPTIONAL: u8 = 0x08;
    pub const IGNORE_REST: u8 = 0x10;
    pub const NATIVE: u8 = 0x20;
    pub const SET_DXNS: u8 = 0x40;
    pub const HAS_PARAM_NAMES: u8 = 0x80;
}

/// `InstanceInfo` flags.
pub mod class_flag {
    pub const SEALED: u8 = 0x01;
    pub const FINAL: u8 = 0x02;
    pub const INTERFACE: u8 = 0x04;
    pub const PROTECTED_NS: u8 = 0x08;
    pub const NON_NULLABLE: u8 = 0x10;
}

/// ABC minor version from which the constant pool has a decimal section (ASC's
/// `MINORwithDECIMAL`).
pub const MINOR_WITH_DECIMAL: u16 = 17;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Namespace {
    /// One of the namespace kinds in [`kind`].
    pub kind: u8,
    /// String index, 0 for none.
    pub name: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Multiname {
    /// `CONSTANT_Qname` / `CONSTANT_QnameA`.
    QName { attr: bool, ns: u32, name: u32 },
    /// `CONSTANT_RTQname` / `CONSTANT_RTQnameA`.
    RTQName { attr: bool, name: u32 },
    /// `CONSTANT_RTQnameL` / `CONSTANT_RTQnameLA`.
    RTQNameL { attr: bool },
    /// `CONSTANT_Multiname` / `CONSTANT_MultinameA`.
    Multiname { attr: bool, name: u32, ns_set: u32 },
    /// `CONSTANT_MultinameL` / `CONSTANT_MultinameLA`.
    MultinameL { attr: bool, ns_set: u32 },
    /// `CONSTANT_TypeName`: `base.<params>`, both multiname indices.
    TypeName { base: u32, params: Vec<u32> },
}

impl Multiname {
    /// The constant kind byte this entry is written with.
    pub fn kind(&self) -> u8 {
        let (attr, plain, a) = match *self {
            Multiname::QName { attr, .. } => (attr, kind::QNAME, kind::QNAME_A),
            Multiname::RTQName { attr, .. } => (attr, kind::RTQNAME, kind::RTQNAME_A),
            Multiname::RTQNameL { attr } => (attr, kind::RTQNAME_L, kind::RTQNAME_LA),
            Multiname::Multiname { attr, .. } => (attr, kind::MULTINAME, kind::MULTINAME_A),
            Multiname::MultinameL { attr, .. } => (attr, kind::MULTINAME_L, kind::MULTINAME_LA),
            Multiname::TypeName { .. } => return kind::TYPE_NAME,
        };
        if attr { a } else { plain }
    }
}

/// The constant pool. Each vector holds entries 1..n; entry 0 is implicit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConstantPool {
    pub ints: Vec<i32>,
    pub uints: Vec<u32>,
    /// Kept as `f64`; `to_bits`/`from_bits` preserve NaN payloads.
    pub doubles: Vec<f64>,
    /// Present in the file only when the minor version is at least [`MINOR_WITH_DECIMAL`].
    pub decimals: Vec<[u8; 16]>,
    /// Raw UTF-8 bytes as stored (not validated; see `crate::java::decode_utf8`).
    pub strings: Vec<Vec<u8>>,
    pub namespaces: Vec<Namespace>,
    /// Namespace indices.
    pub ns_sets: Vec<Vec<u32>>,
    pub multinames: Vec<Multiname>,
    /// Pools whose count was written as 1 rather than 0 while empty (both mean "no entries").
    /// Bit i is pool i in file order: int, uint, double, decimal, string, ns, ns set, multiname.
    pub count_one_when_empty: u8,
}

impl ConstantPool {
    pub fn string(&self, index: u32) -> Option<&[u8]> {
        if index == 0 { None } else { self.strings.get(index as usize - 1).map(|v| v.as_slice()) }
    }
    pub fn namespace(&self, index: u32) -> Option<&Namespace> {
        if index == 0 { None } else { self.namespaces.get(index as usize - 1) }
    }
    pub fn ns_set(&self, index: u32) -> Option<&[u32]> {
        if index == 0 { None } else { self.ns_sets.get(index as usize - 1).map(|v| v.as_slice()) }
    }
    pub fn multiname(&self, index: u32) -> Option<&Multiname> {
        if index == 0 { None } else { self.multinames.get(index as usize - 1) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MethodInfo {
    /// Multiname indices, 0 meaning `*`.
    pub params: Vec<u32>,
    pub return_type: u32,
    /// String index.
    pub name: u32,
    pub flags: u8,
    /// (value index, value kind). Written only when `flags` has `HAS_OPTIONAL`.
    pub optional: Vec<(u32, u8)>,
    /// String indices, one per parameter. Written only when `flags` has `HAS_PARAM_NAMES`.
    pub param_names: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub name: u32,
    /// (key, value) string indices; key 0 means keyless.
    pub items: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraitData {
    /// Var or const (the kind byte says which).
    Slot {
        slot_id: u32,
        type_name: u32,
        value_index: u32,
        value_kind: u8,
    },
    /// Method, getter or setter.
    Method {
        disp_id: u32,
        method: u32,
    },
    Class {
        slot_id: u32,
        class: u32,
    },
    Function {
        slot_id: u32,
        method: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trait {
    /// Multiname index (a QName).
    pub name: u32,
    /// The full kind byte: kind in the low four bits, flags in the high four.
    pub kind: u8,
    pub data: TraitData,
    /// Metadata indices. Written only when `kind` has `FLAG_METADATA`.
    pub metadata: Vec<u32>,
}

impl Trait {
    pub fn tag(&self) -> u8 {
        self.kind & 0x0f
    }
    pub fn attrs(&self) -> u8 {
        self.kind >> 4
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Instance {
    pub name: u32,
    pub super_name: u32,
    pub flags: u8,
    /// Written only when `flags` has `PROTECTED_NS`.
    pub protected_ns: u32,
    pub interfaces: Vec<u32>,
    pub iinit: u32,
    pub traits: Vec<Trait>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Class {
    pub cinit: u32,
    pub traits: Vec<Trait>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    pub init: u32,
    pub traits: Vec<Trait>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exception {
    pub from: u32,
    pub to: u32,
    pub target: u32,
    pub exc_type: u32,
    /// Not present in minor version 15 files.
    pub var_name: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MethodBody {
    pub method: u32,
    pub max_stack: u32,
    pub local_count: u32,
    pub init_scope_depth: u32,
    pub max_scope_depth: u32,
    /// Raw bytecode; see [`crate::op`] to decode it.
    pub code: Vec<u8>,
    pub exceptions: Vec<Exception>,
    pub traits: Vec<Trait>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AbcFile {
    pub minor: u16,
    pub major: u16,
    pub cpool: ConstantPool,
    pub methods: Vec<MethodInfo>,
    pub metadata: Vec<Metadata>,
    /// `instances[i]` and `classes[i]` describe the same class.
    pub instances: Vec<Instance>,
    pub classes: Vec<Class>,
    pub scripts: Vec<Script>,
    pub bodies: Vec<MethodBody>,
}

impl Default for AbcFile {
    fn default() -> AbcFile {
        AbcFile {
            minor: crate::ABC_MINOR,
            major: crate::ABC_MAJOR,
            cpool: ConstantPool::default(),
            methods: Vec::new(),
            metadata: Vec::new(),
            instances: Vec::new(),
            classes: Vec::new(),
            scripts: Vec::new(),
            bodies: Vec::new(),
        }
    }
}

impl AbcFile {
    pub fn has_decimal_pool(&self) -> bool {
        self.minor >= MINOR_WITH_DECIMAL
    }
}
