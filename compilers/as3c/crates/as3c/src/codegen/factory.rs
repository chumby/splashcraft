//! Port of ASC's `ByteCodeFactory`: the byte encodings of constant pool entries, traits, method
//! infos and bodies, class/instance/script infos, and the whole ABC file.
//!
//! ASC caches some encodings (strings, namespaces, ints) and hands out the same `ByteList`; the
//! bytes are the same either way, so these are plain functions.

use super::consts::*;

pub type Bytes = Vec<u8>;

/// `Byte(bytes, v)`.
pub fn byte(b: &mut Bytes, v: i32) {
    b.push(v as u8);
}

/// `RealShort(bytes, v)`.
pub fn real_short(b: &mut Bytes, v: i32) {
    b.push(v as u8);
    b.push((v >> 8) as u8);
}

/// `Int24(bytes, v)`.
pub fn int24(b: &mut Bytes, v: i32) {
    b.push(v as u8);
    b.push((v >> 8) as u8);
    b.push((v >> 16) as u8);
}

/// `Int(bytes, long v)`: a variable-length u30/u32 (a negative value takes five bytes, with
/// only four bits in the last one).
pub fn int(b: &mut Bytes, v: i64) {
    if (0..128).contains(&v) {
        b.push(v as u8);
    } else if (0..16384).contains(&v) {
        b.push(((v & 0x7F) | 0x80) as u8);
        b.push(((v >> 7) & 0x7F) as u8);
    } else if (0..2097152).contains(&v) {
        b.push(((v & 0x7F) | 0x80) as u8);
        b.push(((v >> 7) | 0x80) as u8);
        b.push(((v >> 14) & 0x7F) as u8);
    } else if (0..268435456).contains(&v) {
        b.push(((v & 0x7F) | 0x80) as u8);
        b.push(((v >> 7) | 0x80) as u8);
        b.push(((v >> 14) | 0x80) as u8);
        b.push(((v >> 21) & 0x7F) as u8);
    } else {
        b.push(((v & 0x7F) | 0x80) as u8);
        b.push(((v >> 7) | 0x80) as u8);
        b.push(((v >> 14) | 0x80) as u8);
        b.push(((v >> 21) | 0x80) as u8);
        b.push(((v >> 28) & 0x0F) as u8);
    }
}

fn i(b: &mut Bytes, v: i32) {
    int(b, v as i64);
}

/// `Double(bytes, v)` (`Double.doubleToLongBits`: every NaN becomes the canonical one).
pub fn double(b: &mut Bytes, v: f64) {
    let bits = if v.is_nan() { 0x7ff8_0000_0000_0000u64 } else { v.to_bits() };
    b.extend_from_slice(&bits.to_le_bytes());
}

// ---------------------------------------------------------------- constants

pub fn constant_utf8(units: &[u16]) -> Bytes {
    let utf8 = as3c_abc::java::encode_utf8(units);
    let mut b = Vec::with_capacity(utf8.len() + 3);
    int(&mut b, utf8.len() as i64);
    b.extend_from_slice(&utf8);
    b
}

pub fn constant_utf8_str(s: &str) -> Bytes {
    let units: Vec<u16> = s.encode_utf16().collect();
    constant_utf8(&units)
}

pub fn constant_integer(v: i32) -> Bytes {
    let mut b = Vec::new();
    int(&mut b, v as i64);
    b
}

pub fn constant_uint(v: i64) -> Bytes {
    let mut b = Vec::new();
    int(&mut b, v);
    b
}

pub fn constant_double(v: f64) -> Bytes {
    let mut b = Vec::with_capacity(8);
    double(&mut b, v);
    b
}

fn ns(kind: i32, uri_index: i32) -> Bytes {
    let mut b = Vec::with_capacity(3);
    byte(&mut b, kind);
    i(&mut b, uri_index);
    b
}

pub fn constant_namespace(uri_index: i32) -> Bytes {
    ns(CONSTANT_Namespace, uri_index)
}
pub fn constant_private_namespace(uri_index: i32) -> Bytes {
    ns(CONSTANT_PrivateNamespace, uri_index)
}
pub fn constant_package_namespace(uri_index: i32) -> Bytes {
    ns(CONSTANT_PackageNamespace, uri_index)
}
pub fn constant_internal_namespace(uri_index: i32) -> Bytes {
    ns(CONSTANT_PackageInternalNs, uri_index)
}
pub fn constant_protected_namespace(uri_index: i32) -> Bytes {
    ns(CONSTANT_ProtectedNamespace, uri_index)
}
pub fn constant_static_protected_namespace(uri_index: i32) -> Bytes {
    ns(CONSTANT_StaticProtectedNs, uri_index)
}

/// `ConstantNamespaceSet`: the indices in ascending order (ASC passes a TreeSet).
pub fn constant_namespace_set(sorted_indices: &[i32]) -> Bytes {
    let mut b = Vec::new();
    i(&mut b, sorted_indices.len() as i32);
    for &x in sorted_indices {
        i(&mut b, x);
    }
    b
}

pub fn constant_type_name(name_index: i32, types: &[i32]) -> Bytes {
    let mut b = Vec::new();
    byte(&mut b, CONSTANT_TypeName);
    i(&mut b, name_index);
    i(&mut b, types.len() as i32);
    for &t in types {
        i(&mut b, t);
    }
    b
}

pub fn constant_multiname(name_index: i32, nss_index: i32, is_attr: bool) -> Bytes {
    let mut b = Vec::with_capacity(5);
    byte(&mut b, if is_attr { CONSTANT_MultinameA } else { CONSTANT_Multiname });
    i(&mut b, name_index);
    i(&mut b, nss_index);
    b
}

pub fn constant_multiname_late(nss_index: i32, is_attr: bool) -> Bytes {
    let mut b = Vec::with_capacity(5);
    byte(&mut b, if is_attr { CONSTANT_MultinameLA } else { CONSTANT_MultinameL });
    i(&mut b, nss_index);
    b
}

pub fn constant_qualified_name(name_index: i32, ns_index: i32, is_attr: bool) -> Bytes {
    let mut b = Vec::with_capacity(5);
    byte(&mut b, if is_attr { CONSTANT_QnameA } else { CONSTANT_Qname });
    i(&mut b, ns_index);
    i(&mut b, name_index);
    b
}

pub fn constant_runtime_qualified_name(name_index: i32, is_attr: bool) -> Bytes {
    let mut b = Vec::with_capacity(3);
    byte(&mut b, if is_attr { CONSTANT_RTQnameA } else { CONSTANT_RTQname });
    i(&mut b, name_index);
    b
}

pub fn constant_runtime_qualified_late(is_attr: bool) -> Bytes {
    vec![(if is_attr { CONSTANT_RTQnameLA } else { CONSTANT_RTQnameL }) as u8]
}

// ---------------------------------------------------------------- traits and infos

/// `TraitInfo(bytes, name_index, tag, id, info, other, other2, metadata)`.
#[allow(clippy::too_many_arguments)]
pub fn trait_info(b: &mut Bytes, name_index: i32, tag: i32, id: i32, info: i32, other: i32, other2: i32, metadata: Option<&[i32]>) {
    let mut tag_flags = tag;
    if metadata.is_some() {
        tag_flags |= TRAIT_FLAG_metadata << 4;
    }
    if tag == TRAIT_Method || tag == TRAIT_Getter || tag == TRAIT_Setter {
        tag_flags |= other << 4;
    }
    i(b, name_index);
    byte(b, tag_flags);
    match tag {
        TRAIT_Var | TRAIT_Const => {
            i(b, id);
            i(b, info);
            i(b, other);
            if other != 0 {
                byte(b, other2);
            }
        }
        TRAIT_Class | TRAIT_Function | TRAIT_Method | TRAIT_Getter | TRAIT_Setter => {
            i(b, id);
            i(b, info);
        }
        _ => {}
    }
    if let Some(md) = metadata {
        i(b, md.len() as i32);
        for &m in md {
            i(b, m);
        }
    }
}

fn traits(b: &mut Bytes, t: &[Bytes]) {
    for x in t {
        b.extend_from_slice(x);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn instance_info(
    b: &mut Bytes,
    name_index: i32,
    base_index: i32,
    flags: i32,
    protected_index: i32,
    interfaces: &[i32],
    iinit_index: i32,
    itraits: &[Bytes],
) {
    i(b, name_index);
    i(b, base_index);
    byte(b, flags);
    if protected_index != 0 {
        i(b, protected_index);
    }
    i(b, interfaces.len() as i32);
    for &x in interfaces {
        i(b, x);
    }
    i(b, iinit_index);
    i(b, itraits.len() as i32);
    traits(b, itraits);
}

pub fn class_info(b: &mut Bytes, cinit_index: i32, ctraits: &[Bytes]) {
    i(b, cinit_index);
    i(b, ctraits.len() as i32);
    traits(b, ctraits);
}

pub fn script_info(b: &mut Bytes, init_index: i32, t: &[Bytes]) {
    i(b, init_index);
    i(b, t.len() as i32);
    traits(b, t);
}

/// `MethodInfo(...)`.
#[allow(clippy::too_many_arguments)]
pub fn method_info(
    b: &mut Bytes,
    param_count: i32,
    return_type: i32,
    param_types: &[i32],
    param_values: &[i32],
    param_kinds: &[u8],
    param_names: &[i32],
    debug_name_index: i32,
    flags: i32,
) {
    i(b, param_count);
    i(b, return_type);
    for &t in param_types.iter().take(param_count as usize) {
        i(b, t);
    }
    i(b, debug_name_index);
    byte(b, flags);
    if flags & METHOD_HasOptional != 0 {
        i(b, param_values.len() as i32);
        for (k, &v) in param_values.iter().enumerate() {
            i(b, v);
            b.push(param_kinds[k]);
        }
    }
    if flags & METHOD_HasParamNames != 0 {
        for &n in param_names.iter().take(param_count as usize) {
            i(b, n);
        }
    }
}

/// `MethodBody(...)`.
#[allow(clippy::too_many_arguments)]
pub fn method_body(
    max_stack: i32,
    max_locals: i32,
    scope_depth: i32,
    max_scope: i32,
    code: &[u8],
    exception_count: i32,
    exception_table: &[u8],
    t: &[Bytes],
    method_info_index: i32,
) -> Bytes {
    let mut b = Vec::with_capacity(code.len() + 16);
    i(&mut b, method_info_index);
    i(&mut b, max_stack);
    i(&mut b, max_locals);
    i(&mut b, scope_depth);
    i(&mut b, max_scope);
    i(&mut b, code.len() as i32);
    b.extend_from_slice(code);
    i(&mut b, exception_count);
    if exception_count != 0 {
        b.extend_from_slice(exception_table);
    }
    i(&mut b, t.len() as i32);
    traits(&mut b, t);
    b
}

pub fn metadata_info(b: &mut Bytes, name_index: i32, keys: &[i32], values: &[i32]) {
    i(b, name_index);
    i(b, keys.len() as i32);
    for &k in keys {
        i(b, k);
    }
    for &v in values {
        i(b, v);
    }
}

/// Pool count as `emit` passes it: 0 for an empty pool, else entries + 1.
fn pool_count(p: &[Bytes]) -> i32 {
    if p.is_empty() { 0 } else { p.len() as i32 + 1 }
}

fn pool(b: &mut Bytes, p: &[Bytes]) {
    i(b, pool_count(p));
    for x in p {
        b.extend_from_slice(x);
    }
}

fn table(b: &mut Bytes, t: &[Bytes]) {
    i(b, t.len() as i32);
    for x in t {
        b.extend_from_slice(x);
    }
}

/// The pools and tables `ActionBlock(...)` writes.
#[derive(Debug, Default, Clone)]
pub struct AbcParts<'a> {
    pub minor: i32,
    pub major: i32,
    pub ints: &'a [Bytes],
    pub uints: &'a [Bytes],
    pub doubles: &'a [Bytes],
    pub decimals: &'a [Bytes],
    pub utf8: &'a [Bytes],
    pub mns: &'a [Bytes],
    pub nss: &'a [Bytes],
    pub ns: &'a [Bytes],
    pub methods: &'a [Bytes],
    pub metadata: &'a [Bytes],
    pub instances: &'a [Bytes],
    pub classes: &'a [Bytes],
    pub scripts: &'a [Bytes],
    pub bodies: &'a [Bytes],
}

/// `ActionBlock(...)`: the whole file.
pub fn action_block(p: &AbcParts) -> Bytes {
    let mut b = Vec::new();
    real_short(&mut b, p.minor);
    real_short(&mut b, p.major);
    pool(&mut b, p.ints);
    pool(&mut b, p.uints);
    pool(&mut b, p.doubles);
    if p.minor >= MINORwithDECIMAL {
        pool(&mut b, p.decimals);
    }
    pool(&mut b, p.utf8);
    pool(&mut b, p.ns);
    pool(&mut b, p.nss);
    pool(&mut b, p.mns);
    table(&mut b, p.methods);
    table(&mut b, p.metadata);
    i(&mut b, p.classes.len() as i32);
    if !p.classes.is_empty() {
        for x in p.instances {
            b.extend_from_slice(x);
        }
        for x in p.classes {
            b.extend_from_slice(x);
        }
    }
    table(&mut b, p.scripts);
    table(&mut b, p.bodies);
    b
}
