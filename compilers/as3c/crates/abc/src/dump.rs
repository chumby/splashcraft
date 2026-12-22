//! The decode dump compared against ASC's (through a Java harness, not in this repository): the
//! constant
//! pool as ASC's `ConstantPool` getters return it, then every callback ASC's `Decoder` makes
//! for the methods, metadata, classes, scripts and method bodies, in the Decoder's order.

use std::collections::HashSet;
use std::fmt::Write;

use crate::java::esc;
use crate::jpool::{JGeneral, JPool, JStr};
use crate::model::*;
use crate::op::{self, Fmt};
use crate::read::Cursor;

fn e(s: &JStr) -> String {
    match s {
        Some(u) => esc(u),
        None => "null".into(),
    }
}

fn strs(a: &Option<Vec<JStr>>) -> String {
    match a {
        None => "null".into(),
        Some(v) => format!("[{}]", v.iter().map(e).collect::<Vec<_>>().join(",")),
    }
}

/// Java `int[]` as legacy 5.5 prints it; `None` is Java null.
fn ints(a: Option<&[u32]>) -> String {
    match a {
        None => "null".into(),
        Some(v) => format!("[{}]", v.iter().map(|x| (*x as i32).to_string()).collect::<Vec<_>>().join(",")),
    }
}

fn nonempty(v: &[u32]) -> Option<&[u32]> {
    if v.is_empty() { None } else { Some(v) }
}

fn fmt_general(g: &Option<JGeneral>) -> String {
    match g {
        None => "null".into(),
        Some(JGeneral::Str(None)) => "null".into(),
        Some(JGeneral::Str(s)) => format!("S({})", e(s)),
        Some(JGeneral::QName(q)) => format!("Q({},{})", e(&q.ns), e(&q.local)),
        Some(JGeneral::MultiName(m)) => format!("M({},{})", e(&m.local), strs(&m.namespaces)),
        Some(JGeneral::List(l)) => format!("L{}", strs(&Some(l.clone()))),
    }
}

/// Dump one ABC file in legacy 5.5 format (without the `B`/`D` framing lines).
pub fn dump(abc: &AbcFile) -> String {
    let mut o = String::new();
    let _ = dump_into(&mut o, abc);
    o
}

fn dump_into(o: &mut String, abc: &AbcFile) -> std::fmt::Result {
    let jp = JPool::new(&abc.cpool);
    let p = &abc.cpool;
    writeln!(o, "version {} {}", abc.minor, abc.major)?;
    for i in 1..=p.ints.len() as u32 {
        writeln!(o, "int {i} {}", jp.get_int(i).unwrap_or(0))?;
    }
    for i in 1..=p.uints.len() as u32 {
        writeln!(o, "uint {i} {}", jp.get_long(i).unwrap_or(0))?;
    }
    for i in 1..=p.doubles.len() as u32 {
        writeln!(o, "double {i} {}", crate::java::double_to_string(jp.get_double(i).unwrap_or(0.0)))?;
    }
    writeln!(o, "decimals {}", p.decimals.len())?;
    for i in 1..=p.strings.len() as u32 {
        let s = jp.get_string(i).map(|s| e(&s)).unwrap_or_else(|_| "X".into());
        writeln!(o, "string {i} {s}")?;
    }
    for i in 1..=p.namespaces.len() as u32 {
        let s = jp.get_namespace_name(i).map(|s| e(&s)).unwrap_or_else(|_| "X".into());
        writeln!(o, "ns {i} {} {s}", jp.get_namespace_kind(i).unwrap_or(-1))?;
    }
    for i in 1..=p.ns_sets.len() as u32 {
        let s = jp.get_namespace_set(i).map(|s| strs(&s)).unwrap_or_else(|_| "X".into());
        writeln!(o, "nsset {i} {s}")?;
    }
    for i in 1..=p.multinames.len() as u32 {
        let m = &p.multinames[i as usize - 1];
        let s = if let Multiname::TypeName { .. } = m {
            jp.get_qname(i).map(|q| fmt_general(&q.map(JGeneral::QName)))
        } else {
            jp.get_general_multiname(i).map(|g| fmt_general(&g))
        };
        writeln!(o, "mn {i} {} {}", m.kind(), s.unwrap_or_else(|_| "X".into()))?;
    }

    for (i, m) in abc.methods.iter().enumerate() {
        writeln!(o, "method {i}")?;
        let opt = m.flags & method_flag::HAS_OPTIONAL != 0 && !m.optional.is_empty();
        let values: Vec<u32> = m.optional.iter().map(|x| x.0).collect();
        let kinds: Vec<u32> = m.optional.iter().map(|x| x.1 as u32).collect();
        let names = m.flags & method_flag::HAS_PARAM_NAMES != 0 && !m.params.is_empty();
        writeln!(
            o,
            "methodInfo({},{},{},{},{},{},{})",
            m.return_type as i32,
            ints(nonempty(&m.params)),
            m.name as i32,
            m.flags,
            ints(opt.then_some(&values[..])),
            ints(opt.then_some(&kinds[..])),
            ints(names.then_some(&m.param_names[..])),
        )?;
    }
    for (i, m) in abc.metadata.iter().enumerate() {
        writeln!(o, "metadata {i}")?;
        let keys: Vec<u32> = m.items.iter().map(|x| x.0).collect();
        let vals: Vec<u32> = m.items.iter().map(|x| x.1).collect();
        writeln!(o, "metadataInfo({i},{},{},{})", m.name as i32, ints(nonempty(&keys)), ints(nonempty(&vals)))?;
    }
    for (i, (inst, cls)) in abc.instances.iter().zip(&abc.classes).enumerate() {
        writeln!(o, "class {i}")?;
        let f = inst.flags;
        writeln!(
            o,
            "startInstance({},{},{},{},{},{},{},{})",
            inst.name as i32,
            inst.super_name as i32,
            f & class_flag::SEALED == 0,
            f & class_flag::FINAL != 0,
            f & class_flag::INTERFACE != 0,
            ints(Some(&inst.interfaces)),
            inst.iinit as i32,
            if f & class_flag::PROTECTED_NS != 0 { inst.protected_ns as i32 } else { 0 },
        )?;
        traits(o, &inst.traits)?;
        writeln!(o, "endInstance()")?;
        writeln!(o, "startClass({},{})", inst.name as i32, cls.cinit as i32)?;
        traits(o, &cls.traits)?;
        writeln!(o, "endClass()")?;
    }
    for (i, s) in abc.scripts.iter().enumerate() {
        writeln!(o, "script {i}")?;
        writeln!(o, "startScript({})", s.init as i32)?;
        traits(o, &s.traits)?;
        writeln!(o, "endScript()")?;
    }
    for (i, b) in abc.bodies.iter().enumerate() {
        writeln!(o, "body {i}")?;
        if let Err(msg) = body(o, abc, b)? {
            writeln!(o, "X {msg}")?;
            return Ok(());
        }
    }
    Ok(())
}

fn traits(o: &mut String, ts: &[Trait]) -> std::fmt::Result {
    writeln!(o, "traitCount({})", ts.len())?;
    for t in ts {
        let md = if t.kind & trait_kind::FLAG_METADATA != 0 { nonempty(&t.metadata) } else { None };
        let md = ints(md);
        let (k, n) = (t.kind, t.name as i32);
        match t.data {
            TraitData::Slot { slot_id, type_name, value_index, value_kind } => writeln!(
                o,
                "slotTrait({k},{n},{},{},{},{},{md})",
                slot_id as i32,
                type_name as i32,
                value_index as i32,
                if value_index != 0 { value_kind } else { 0 }
            )?,
            TraitData::Method { disp_id, method } => writeln!(o, "methodTrait({k},{n},{},{},{md})", disp_id as i32, method as i32)?,
            TraitData::Class { slot_id, class } => writeln!(o, "classTrait({k},{n},{},{},{md})", slot_id as i32, class as i32)?,
            TraitData::Function { slot_id, method } => writeln!(o, "functionTrait({k},{n},{},{},{md})", slot_id as i32, method as i32)?,
        }
    }
    Ok(())
}

/// One method body. The inner `Err` is a Decoder exception, which ends the dump.
fn body(o: &mut String, abc: &AbcFile, b: &MethodBody) -> Result<Result<(), String>, std::fmt::Error> {
    let m = b.method as i32;
    writeln!(
        o,
        "startMethodBody({m},{},{},{},{},0,{})",
        b.max_stack as i32,
        b.local_count as i32,
        b.init_scope_depth as i32,
        b.max_scope_depth as i32,
        b.code.len() as u32 as i32
    )?;
    writeln!(o, "startOpcodes({m})")?;
    writeln!(o, "startExceptions({})", b.exceptions.len())?;
    let mut targets: HashSet<i64> = HashSet::new();
    for x in &b.exceptions {
        let (s, en, t) = (x.from as i32 as i64, x.to as i32 as i64, x.target as i32 as i64);
        targets.insert(s);
        targets.insert(en);
        targets.insert(t);
        let name = if abc.minor != 15 { x.var_name as i32 } else { 0 };
        writeln!(o, "exception({s},{en},{t},{},{name})", x.exc_type as i32)?;
    }
    let mut c = Cursor::new(&b.code);
    while !c.at_end() {
        let pos = c.pos as i64;
        let Ok(code) = c.u8() else { break };
        if code == 0x09 {
            targets.insert(pos);
        }
        if targets.contains(&pos) {
            writeln!(o, "target({pos})")?;
        }
        let Some(info) = op::info(code) else {
            return Ok(Err(format!("macromedia.abc.DecoderException: unknown opcode?? {code}")));
        };
        let line = match operands(&mut c, info.fmt, pos, &mut targets) {
            Ok(args) => args,
            Err(_) => return Ok(Err("java.lang.ArrayIndexOutOfBoundsException".into())),
        };
        writeln!(o, "{}({line})", info.visitor)?;
    }
    writeln!(o, "endOpcodes()")?;
    writeln!(o, "endExceptions()")?;
    traits(o, &b.traits)?;
    writeln!(o, "endMethodBody()")?;
    Ok(Ok(()))
}

fn operands(c: &mut Cursor, fmt: Fmt, op_pos: i64, targets: &mut HashSet<i64>) -> crate::read::Result<String> {
    Ok(match fmt {
        Fmt::None => String::new(),
        Fmt::BkptLine => {
            c.u30()?;
            String::new()
        }
        Fmt::U30 => (c.u30()? as i32).to_string(),
        Fmt::U30U30 => {
            let a = c.u30()? as i32;
            format!("{a},{}", c.u30()? as i32)
        }
        Fmt::U8 => c.u8()?.to_string(),
        Fmt::Branch => {
            let off = c.s24()?;
            let after = c.pos as i64;
            targets.insert(off as i64 + after);
            format!("{off},{after}")
        }
        Fmt::LookupSwitch => {
            let def = c.s24()?;
            targets.insert(def as i64 + op_pos);
            let n = c.u30()? as i32;
            let table = c.pos as i64;
            let mut cases = Vec::new();
            for _ in 0..(n as i64 + 1).max(0) {
                let x = c.s24()?;
                targets.insert(x as i64 + op_pos);
                cases.push(x.to_string());
            }
            format!("{def},[{}],{op_pos},{table}", cases.join(","))
        }
        Fmt::Debug => {
            let k = c.u8()?;
            let n = c.u30()? as i32;
            let r = c.u8()?;
            format!("{k},{n},{r},{}", c.u30()? as i32)
        }
    })
}
