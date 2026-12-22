//! ABC writer. Variable-length integers are written the way ASC's `ByteCodeFactory.Int` and
//! `BytecodeBuffer.writeU32` write them: minimal length, and the fifth byte keeps only four
//! bits.

use crate::model::*;

/// Append a variable-length integer (ASC's `Int`).
pub fn u30(out: &mut Vec<u8>, v: u32) {
    if v < 0x80 {
        out.push(v as u8);
    } else if v < 0x4000 {
        out.extend_from_slice(&[(v & 0x7f) as u8 | 0x80, (v >> 7) as u8 & 0x7f]);
    } else if v < 0x20_0000 {
        out.extend_from_slice(&[(v & 0x7f) as u8 | 0x80, (v >> 7) as u8 | 0x80, (v >> 14) as u8 & 0x7f]);
    } else if v < 0x1000_0000 {
        out.extend_from_slice(&[(v & 0x7f) as u8 | 0x80, (v >> 7) as u8 | 0x80, (v >> 14) as u8 | 0x80, (v >> 21) as u8 & 0x7f]);
    } else {
        out.extend_from_slice(&[
            (v & 0x7f) as u8 | 0x80,
            (v >> 7) as u8 | 0x80,
            (v >> 14) as u8 | 0x80,
            (v >> 21) as u8 | 0x80,
            (v >> 28) as u8 & 0x0f,
        ]);
    }
}

pub fn s24(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&[v as u8, (v >> 8) as u8, (v >> 16) as u8]);
}

fn len(out: &mut Vec<u8>, n: usize) {
    u30(out, n as u32);
}

fn pool_len(out: &mut Vec<u8>, n: usize, bit: u8, ones: u8) {
    if n == 0 {
        u30(out, if ones & (1 << bit) != 0 { 1 } else { 0 });
    } else {
        u30(out, n as u32 + 1);
    }
}

/// Serialize an ABC file.
pub fn write(abc: &AbcFile) -> Vec<u8> {
    let mut o = Vec::new();
    o.extend_from_slice(&abc.minor.to_le_bytes());
    o.extend_from_slice(&abc.major.to_le_bytes());
    write_cpool(&mut o, &abc.cpool, abc.has_decimal_pool());

    len(&mut o, abc.methods.len());
    for m in &abc.methods {
        len(&mut o, m.params.len());
        u30(&mut o, m.return_type);
        for &p in &m.params {
            u30(&mut o, p);
        }
        u30(&mut o, m.name);
        o.push(m.flags);
        if m.flags & method_flag::HAS_OPTIONAL != 0 {
            len(&mut o, m.optional.len());
            for &(v, k) in &m.optional {
                u30(&mut o, v);
                o.push(k);
            }
        }
        if m.flags & method_flag::HAS_PARAM_NAMES != 0 {
            for i in 0..m.params.len() {
                u30(&mut o, m.param_names.get(i).copied().unwrap_or(0));
            }
        }
    }

    len(&mut o, abc.metadata.len());
    for m in &abc.metadata {
        u30(&mut o, m.name);
        len(&mut o, m.items.len());
        for &(k, _) in &m.items {
            u30(&mut o, k);
        }
        for &(_, v) in &m.items {
            u30(&mut o, v);
        }
    }

    len(&mut o, abc.instances.len());
    for i in &abc.instances {
        u30(&mut o, i.name);
        u30(&mut o, i.super_name);
        o.push(i.flags);
        if i.flags & class_flag::PROTECTED_NS != 0 {
            u30(&mut o, i.protected_ns);
        }
        len(&mut o, i.interfaces.len());
        for &x in &i.interfaces {
            u30(&mut o, x);
        }
        u30(&mut o, i.iinit);
        write_traits(&mut o, &i.traits);
    }
    for c in &abc.classes {
        u30(&mut o, c.cinit);
        write_traits(&mut o, &c.traits);
    }

    len(&mut o, abc.scripts.len());
    for s in &abc.scripts {
        u30(&mut o, s.init);
        write_traits(&mut o, &s.traits);
    }

    len(&mut o, abc.bodies.len());
    for b in &abc.bodies {
        u30(&mut o, b.method);
        u30(&mut o, b.max_stack);
        u30(&mut o, b.local_count);
        u30(&mut o, b.init_scope_depth);
        u30(&mut o, b.max_scope_depth);
        len(&mut o, b.code.len());
        o.extend_from_slice(&b.code);
        len(&mut o, b.exceptions.len());
        for e in &b.exceptions {
            u30(&mut o, e.from);
            u30(&mut o, e.to);
            u30(&mut o, e.target);
            u30(&mut o, e.exc_type);
            if abc.minor != 15 {
                u30(&mut o, e.var_name);
            }
        }
        write_traits(&mut o, &b.traits);
    }
    o
}

fn write_cpool(o: &mut Vec<u8>, p: &ConstantPool, has_decimal: bool) {
    let ones = p.count_one_when_empty;
    pool_len(o, p.ints.len(), 0, ones);
    for &v in &p.ints {
        u30(o, v as u32);
    }
    pool_len(o, p.uints.len(), 1, ones);
    for &v in &p.uints {
        u30(o, v);
    }
    pool_len(o, p.doubles.len(), 2, ones);
    for &v in &p.doubles {
        o.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    if has_decimal {
        pool_len(o, p.decimals.len(), 3, ones);
        for d in &p.decimals {
            o.extend_from_slice(d);
        }
    }
    pool_len(o, p.strings.len(), 4, ones);
    for s in &p.strings {
        len(o, s.len());
        o.extend_from_slice(s);
    }
    pool_len(o, p.namespaces.len(), 5, ones);
    for n in &p.namespaces {
        o.push(n.kind);
        u30(o, n.name);
    }
    pool_len(o, p.ns_sets.len(), 6, ones);
    for s in &p.ns_sets {
        len(o, s.len());
        for &n in s {
            u30(o, n);
        }
    }
    pool_len(o, p.multinames.len(), 7, ones);
    for m in &p.multinames {
        o.push(m.kind());
        match m {
            Multiname::QName { ns, name, .. } => {
                u30(o, *ns);
                u30(o, *name);
            }
            Multiname::RTQName { name, .. } => u30(o, *name),
            Multiname::RTQNameL { .. } => {}
            Multiname::Multiname { name, ns_set, .. } => {
                u30(o, *name);
                u30(o, *ns_set);
            }
            Multiname::MultinameL { ns_set, .. } => u30(o, *ns_set),
            Multiname::TypeName { base, params } => {
                u30(o, *base);
                len(o, params.len());
                for &p in params {
                    u30(o, p);
                }
            }
        }
    }
}

fn write_traits(o: &mut Vec<u8>, traits: &[Trait]) {
    len(o, traits.len());
    for t in traits {
        u30(o, t.name);
        o.push(t.kind);
        match t.data {
            TraitData::Slot { slot_id, type_name, value_index, value_kind } => {
                u30(o, slot_id);
                u30(o, type_name);
                u30(o, value_index);
                if value_index != 0 {
                    o.push(value_kind);
                }
            }
            TraitData::Method { disp_id, method } => {
                u30(o, disp_id);
                u30(o, method);
            }
            TraitData::Class { slot_id, class } => {
                u30(o, slot_id);
                u30(o, class);
            }
            TraitData::Function { slot_id, method } => {
                u30(o, slot_id);
                u30(o, method);
            }
        }
        if t.kind & trait_kind::FLAG_METADATA != 0 {
            len(o, t.metadata.len());
            for &m in &t.metadata {
                u30(o, m);
            }
        }
    }
}
