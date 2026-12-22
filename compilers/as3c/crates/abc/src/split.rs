//! Copy some scripts of an ABC file into a file of their own, as declarations: the scripts,
//! the classes their traits define, every method's signature and the metadata, but no method
//! bodies (an import library's code is never read by the compiler). The constant pools hold
//! only what the copy uses, in first-use order.

use crate::model::*;
use std::collections::HashMap;

/// Index remapping for one pool: old index → new index (0 stays 0).
#[derive(Default)]
struct Map {
    map: HashMap<u32, u32>,
    order: Vec<u32>,
}

impl Map {
    fn get(&mut self, old: u32) -> u32 {
        if old == 0 {
            return 0;
        }
        if let Some(&n) = self.map.get(&old) {
            return n;
        }
        self.order.push(old);
        let n = self.order.len() as u32;
        self.map.insert(old, n);
        n
    }
}

struct Split {
    ints: Map,
    uints: Map,
    doubles: Map,
    strings: Map,
    nss: Map,
    ns_sets: Map,
    mns: Map,
    methods: Map,
    metadata: Map,
}

/// The scripts `scripts` (indices into `f.scripts`) as a file of their own, without bodies.
pub fn split(f: &AbcFile, scripts: &[usize]) -> AbcFile {
    let mut s = Split {
        ints: Map::default(),
        uints: Map::default(),
        doubles: Map::default(),
        strings: Map::default(),
        nss: Map::default(),
        ns_sets: Map::default(),
        mns: Map::default(),
        methods: Map::default(),
        metadata: Map::default(),
    };
    // Classes reached from the scripts' traits, in their original order.
    let mut class_ids: Vec<u32> = Vec::new();
    for &si in scripts {
        collect_classes(&f.scripts[si].traits, &mut class_ids);
    }
    class_ids.sort();
    class_ids.dedup();
    let class_map: HashMap<u32, u32> = class_ids.iter().enumerate().map(|(n, &c)| (c, n as u32)).collect();

    let mut out = AbcFile { minor: f.minor, major: f.major, ..AbcFile::default() };
    for &c in &class_ids {
        let inst = &f.instances[c as usize];
        let cls = &f.classes[c as usize];
        let ni = Instance {
            name: s.mn(inst.name),
            super_name: s.mn(inst.super_name),
            flags: inst.flags,
            protected_ns: s.ns(inst.protected_ns),
            interfaces: inst.interfaces.iter().map(|&i| s.mn(i)).collect(),
            iinit: s.methods.get(inst.iinit + 1) - 1,
            traits: s.traits(&inst.traits, &class_map),
        };
        let nc = Class { cinit: s.methods.get(cls.cinit + 1) - 1, traits: s.traits(&cls.traits, &class_map) };
        out.instances.push(ni);
        out.classes.push(nc);
    }
    for &si in scripts {
        let sc = &f.scripts[si];
        let init = s.methods.get(sc.init + 1) - 1;
        let traits = s.traits(&sc.traits, &class_map);
        out.scripts.push(Script { init, traits });
    }
    // Methods, then metadata (both can add pool entries), then the multinames.
    let mut done = 0;
    while done < s.methods.order.len() {
        let old = s.methods.order[done] - 1;
        let m = &f.methods[old as usize];
        let nm = MethodInfo {
            params: m.params.iter().map(|&p| s.mn(p)).collect(),
            return_type: s.mn(m.return_type),
            name: s.string(m.name),
            flags: m.flags,
            optional: m.optional.iter().map(|&(i, k)| (s.value(i, k), k)).collect(),
            param_names: m.param_names.iter().map(|&p| s.string(p)).collect(),
        };
        out.methods.push(nm);
        done += 1;
    }
    let mut done = 0;
    while done < s.metadata.order.len() {
        let old = s.metadata.order[done] - 1;
        let md = &f.metadata[old as usize];
        let nmd = Metadata { name: s.string(md.name), items: md.items.iter().map(|&(k, v)| (s.string(k), s.string(v))).collect() };
        out.metadata.push(nmd);
        done += 1;
    }
    // Multinames: translating one can reach more.
    let mut mns: Vec<Multiname> = Vec::new();
    let mut done = 0;
    while done < s.mns.order.len() {
        let old = s.mns.order[done];
        let m = f.cpool.multiname(old).cloned().unwrap_or(Multiname::RTQNameL { attr: false });
        let nm = match m {
            Multiname::QName { attr, ns, name } => Multiname::QName { attr, ns: s.ns(ns), name: s.string(name) },
            Multiname::RTQName { attr, name } => Multiname::RTQName { attr, name: s.string(name) },
            Multiname::RTQNameL { attr } => Multiname::RTQNameL { attr },
            Multiname::Multiname { attr, name, ns_set } => Multiname::Multiname { attr, name: s.string(name), ns_set: s.ns_set(ns_set) },
            Multiname::MultinameL { attr, ns_set } => Multiname::MultinameL { attr, ns_set: s.ns_set(ns_set) },
            Multiname::TypeName { base, params } => Multiname::TypeName { base: s.mn(base), params: params.iter().map(|&p| s.mn(p)).collect() },
        };
        mns.push(nm);
        done += 1;
    }
    // Namespace sets, then namespaces (sets add namespaces), then the value pools.
    let mut ns_sets = Vec::new();
    for &old in &s.ns_sets.order.clone() {
        let set = f.cpool.ns_set(old).unwrap_or(&[]).to_vec();
        ns_sets.push(set.iter().map(|&n| s.ns(n)).collect::<Vec<u32>>());
    }
    let mut nss = Vec::new();
    for &old in &s.nss.order.clone() {
        let n = f.cpool.namespace(old).cloned().unwrap_or(Namespace { kind: kind::NAMESPACE, name: 0 });
        nss.push(Namespace { kind: n.kind, name: s.string(n.name) });
    }
    out.cpool = ConstantPool {
        ints: s.ints.order.iter().map(|&i| f.cpool.ints[i as usize - 1]).collect(),
        uints: s.uints.order.iter().map(|&i| f.cpool.uints[i as usize - 1]).collect(),
        doubles: s.doubles.order.iter().map(|&i| f.cpool.doubles[i as usize - 1]).collect(),
        decimals: Vec::new(),
        strings: s.strings.order.iter().map(|&i| f.cpool.strings[i as usize - 1].clone()).collect(),
        namespaces: nss,
        ns_sets,
        multinames: mns,
        count_one_when_empty: 0,
    };
    out
}

fn collect_classes(traits: &[Trait], out: &mut Vec<u32>) {
    for t in traits {
        if let TraitData::Class { class, .. } = t.data {
            out.push(class);
        }
    }
}

impl Split {
    fn string(&mut self, i: u32) -> u32 {
        self.strings.get(i)
    }

    fn ns(&mut self, i: u32) -> u32 {
        self.nss.get(i)
    }

    fn ns_set(&mut self, i: u32) -> u32 {
        self.ns_sets.get(i)
    }

    fn mn(&mut self, i: u32) -> u32 {
        self.mns.get(i)
    }

    /// A default or slot value of constant kind `k`.
    fn value(&mut self, i: u32, k: u8) -> u32 {
        match k {
            kind::INT => self.ints.get(i),
            kind::UINT => self.uints.get(i),
            kind::DOUBLE => self.doubles.get(i),
            kind::UTF8 => self.strings.get(i),
            k if kind::is_namespace(k) => self.nss.get(i),
            _ => i,
        }
    }

    fn traits(&mut self, traits: &[Trait], class_map: &HashMap<u32, u32>) -> Vec<Trait> {
        let mut out = Vec::with_capacity(traits.len());
        for t in traits {
            let data = match t.data {
                TraitData::Slot { slot_id, type_name, value_index, value_kind } => {
                    TraitData::Slot { slot_id, type_name: self.mn(type_name), value_index: self.value(value_index, value_kind), value_kind }
                }
                // Methods are numbered from 0: shift by one so 0 means "none" in the map.
                TraitData::Method { disp_id, method } => TraitData::Method { disp_id, method: self.methods.get(method + 1) - 1 },
                TraitData::Function { slot_id, method } => TraitData::Function { slot_id, method: self.methods.get(method + 1) - 1 },
                TraitData::Class { slot_id, class } => TraitData::Class { slot_id, class: class_map.get(&class).copied().unwrap_or(0) },
            };
            let metadata = t.metadata.iter().map(|&m| self.metadata.get(m + 1) - 1).collect();
            out.push(Trait { name: self.mn(t.name), kind: t.kind, data, metadata });
        }
        out
    }
}
