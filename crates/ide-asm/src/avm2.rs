//! AVM2 (ActionScript 3.0) assembly: `.avm2` text, one ABC block between `.abc` and `.endabc`.
//!
//! ```text
//! .abc minor=16 major=46
//! .method m0 returns=* flags=0
//! .method m1 name="Main" returns=* flags=0
//! .class c0 name=QName(PackageNamespace(""), "Main") super=QName(PackageNamespace("flash.display"), "Sprite") flags=sealed|protectedNs protectedns=ProtectedNamespace("Main") iinit=m1 cinit=m2
//!   trait method QName(PackageNamespace(""), "frame1") disp=0 m3
//! .end
//! .script s0 init=m0
//!   trait class QName(PackageNamespace(""), "Main") id=1 c0
//! .end
//! ; Main constructor
//! .body m1 maxstack=1 locals=1 initscope=9 maxscope=10
//!   getlocal0
//!   pushscope
//!   ...
//! .end
//! .endabc
//! ```
//!
//! Names and other constants are written out where they are used (strings, numbers,
//! namespaces, namespace sets, multinames); the assembler builds the constant pool from them,
//! in the order they come. Two entries alike in the pool are told apart by `#2`, `#3`… after
//! the second and later ones, so that, say, two private namespaces of one name stay two. With
//! [`Options::pool`] the pool is listed first (`.pool` … `.endpool`) and the assembler keeps
//! its order, so the block comes back byte for byte. Methods, classes and metadata are
//! numbered (`m3`, `c0`, `md1`) in the order of the file. A method body's branches go to
//! labels; its sizes (`maxstack`, `locals`, scope depths) are as written.

use crate::text::{self, Error, Line, Tok};
use as3c_abc::op::{self, Args, Fmt};
use as3c_abc::{self as abc, AbcFile, ConstantPool, Multiname, Namespace, kind};
use std::collections::HashMap;
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// List the constant pool first, so the block assembles back byte for byte.
    pub pool: bool,
    /// Leave out `debugfile`, `debugline` and `debug` (their source lines stay, as comments).
    pub strip_debug: bool,
}

/// Source text for a `debugfile` name, for line comments.
pub type Sources<'a> = &'a dyn Fn(&str) -> Option<String>;

const NS_KINDS: [(u8, &str); 7] = [
    (kind::NAMESPACE, "Namespace"),
    (kind::PACKAGE_NS, "PackageNamespace"),
    (kind::PACKAGE_INTERNAL_NS, "PackageInternalNs"),
    (kind::PROTECTED_NS, "ProtectedNamespace"),
    (kind::EXPLICIT_NS, "ExplicitNamespace"),
    (kind::STATIC_PROTECTED_NS, "StaticProtectedNs"),
    (kind::PRIVATE_NS, "PrivateNamespace"),
];

const METHOD_FLAGS: [&str; 8] = [
    "needArguments",
    "needActivation",
    "needRest",
    "hasOptional",
    "ignoreRest",
    "native",
    "setDxns",
    "hasParamNames",
];

const CLASS_FLAGS: [&str; 5] = ["sealed", "final", "interface", "protectedNs", "nonNullable"];

const TRAIT_KINDS: [&str; 7] = [
    "slot", "method", "getter", "setter", "class", "function", "const",
];

/// What a u30 operand of an instruction refers to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arg {
    Num,
    Multiname,
    Str,
    Int,
    Uint,
    Double,
    Decimal,
    Namespace,
    Method,
    Class,
}

fn arg_kinds(name: &str) -> (Arg, Arg) {
    use Arg::*;
    match name {
        "getsuper" | "setsuper" | "getdescendants" | "findpropstrict" | "findproperty"
        | "finddef" | "getlex" | "setproperty" | "getproperty" | "initproperty"
        | "deleteproperty" | "coerce" | "astype" | "istype" => (Multiname, Num),
        "callsuper" | "callproperty" | "constructprop" | "callproplex" | "callsupervoid"
        | "callpropvoid" => (Multiname, Num),
        "pushstring" | "dxns" | "debugfile" => (Str, Num),
        "pushint" => (Int, Num),
        "pushuint" => (Uint, Num),
        "pushdouble" => (Double, Num),
        "pushdecimal" => (Decimal, Num),
        "pushnamespace" => (Namespace, Num),
        "newfunction" | "callstatic" => (Method, Num),
        "newclass" => (Class, Num),
        _ => (Num, Num),
    }
}

/// An instruction by its name, in any case (`pushstring`, `PushString`).
fn op_by_name(name: &str) -> Option<&'static op::OpInfo> {
    (0..=255u8)
        .filter_map(op::info)
        .find(|i| i.name.eq_ignore_ascii_case(name))
}

/// For each entry of a pool, how many entries alike come before it, plus one.
fn occurrences<T: PartialEq>(v: &[T]) -> Vec<u32> {
    let mut out = Vec::with_capacity(v.len());
    let mut seen: Vec<(usize, u32)> = Vec::new();
    for (i, x) in v.iter().enumerate() {
        let mut k = 1;
        for (j, n) in seen.iter_mut() {
            if &v[*j] == x {
                *n += 1;
                k = *n;
                break;
            }
        }
        if k == 1 {
            seen.push((i, 1));
        }
        out.push(k);
    }
    out
}

fn bits_occurrences(v: &[f64]) -> Vec<u32> {
    occurrences(&v.iter().map(|d| d.to_bits()).collect::<Vec<_>>())
}

/// Writes constants as text.
struct Names<'a> {
    p: &'a ConstantPool,
    occ_str: Vec<u32>,
    occ_int: Vec<u32>,
    occ_uint: Vec<u32>,
    occ_double: Vec<u32>,
    occ_decimal: Vec<u32>,
    occ_ns: Vec<u32>,
    occ_set: Vec<u32>,
    occ_mn: Vec<u32>,
}

fn suffix(occ: &[u32], i: u32) -> String {
    match occ.get(i as usize - 1) {
        Some(&k) if k > 1 => format!("#{k}"),
        _ => String::new(),
    }
}

impl<'a> Names<'a> {
    fn new(p: &'a ConstantPool) -> Self {
        Names {
            p,
            occ_str: occurrences(&p.strings),
            occ_int: occurrences(&p.ints),
            occ_uint: occurrences(&p.uints),
            occ_double: bits_occurrences(&p.doubles),
            occ_decimal: occurrences(&p.decimals),
            occ_ns: occurrences(&p.namespaces),
            occ_set: occurrences(&p.ns_sets),
            occ_mn: occurrences(&p.multinames),
        }
    }

    fn string(&self, i: u32) -> String {
        if i == 0 {
            return "null".into();
        }
        match self.p.string(i) {
            Some(s) => format!("{}{}", text::quote(s), suffix(&self.occ_str, i)),
            None => format!("string({i})"),
        }
    }

    fn int(&self, i: u32) -> String {
        match self.p.ints.get((i as usize).wrapping_sub(1)) {
            Some(v) => format!("{v}{}", suffix(&self.occ_int, i)),
            None => format!("int({i})"),
        }
    }

    fn uint(&self, i: u32) -> String {
        match self.p.uints.get((i as usize).wrapping_sub(1)) {
            Some(v) => format!("{v}{}", suffix(&self.occ_uint, i)),
            None => format!("uint({i})"),
        }
    }

    fn double(&self, i: u32) -> String {
        match self.p.doubles.get((i as usize).wrapping_sub(1)) {
            Some(v) => format!("{}{}", text::fmt_f64(*v), suffix(&self.occ_double, i)),
            None => format!("double({i})"),
        }
    }

    fn decimal(&self, i: u32) -> String {
        match self.p.decimals.get((i as usize).wrapping_sub(1)) {
            Some(v) => format!("hex({}){}", text::hex(v), suffix(&self.occ_decimal, i)),
            None => format!("decimal({i})"),
        }
    }

    fn ns(&self, i: u32) -> String {
        if i == 0 {
            return "*".into();
        }
        let Some(n) = self.p.namespace(i) else {
            return format!("namespace({i})");
        };
        let k = NS_KINDS.iter().find(|(k, _)| *k == n.kind);
        let kn = k.map_or_else(|| format!("Ns0x{:02x}", n.kind), |(_, s)| (*s).into());
        format!("{kn}({}){}", self.string(n.name), suffix(&self.occ_ns, i))
    }

    fn ns_set(&self, i: u32) -> String {
        if i == 0 {
            return "nsset(0)".into();
        }
        let Some(s) = self.p.ns_set(i) else {
            return format!("nsset({i})");
        };
        let v: Vec<String> = s.iter().map(|&n| self.ns(n)).collect();
        format!("[{}]{}", v.join(", "), suffix(&self.occ_set, i))
    }

    fn mn(&self, i: u32) -> String {
        if i == 0 {
            return "*".into();
        }
        let Some(m) = self.p.multiname(i) else {
            return format!("multiname({i})");
        };
        let a = |attr: bool| if attr { "A" } else { "" };
        let t = match m {
            Multiname::QName { attr, ns, name } => {
                format!(
                    "QName{}({}, {})",
                    a(*attr),
                    self.ns(*ns),
                    self.string(*name)
                )
            }
            Multiname::RTQName { attr, name } => {
                format!("RTQName{}({})", a(*attr), self.string(*name))
            }
            Multiname::RTQNameL { attr } => format!("RTQName{}L()", a(*attr)),
            Multiname::Multiname { attr, name, ns_set } => format!(
                "Multiname{}({}, {})",
                a(*attr),
                self.string(*name),
                self.ns_set(*ns_set)
            ),
            Multiname::MultinameL { attr, ns_set } => {
                format!("Multiname{}L({})", a(*attr), self.ns_set(*ns_set))
            }
            Multiname::TypeName { base, params } => {
                let ps: Vec<String> = params.iter().map(|&p| self.mn(p)).collect();
                format!("TypeName({}<{}>)", self.mn(*base), ps.join(", "))
            }
        };
        format!("{t}{}", suffix(&self.occ_mn, i))
    }

    /// A short readable name: `pkg.Name`, `Name`.
    fn short(&self, i: u32) -> String {
        match self.p.multiname(i) {
            Some(Multiname::QName { ns, name, .. }) => {
                let n = self
                    .p
                    .string(*name)
                    .map(|s| String::from_utf8_lossy(s).into_owned());
                let pkg = (self.p.namespace(*ns))
                    .filter(|n| matches!(n.kind, kind::PACKAGE_NS | kind::NAMESPACE))
                    .and_then(|n| self.p.string(n.name))
                    .map(|s| String::from_utf8_lossy(s).into_owned())
                    .unwrap_or_default();
                let n = n.unwrap_or_default();
                if pkg.is_empty() {
                    n
                } else {
                    format!("{pkg}.{n}")
                }
            }
            _ => self.mn(i),
        }
    }

    /// A slot's or parameter's default value.
    fn value(&self, k: u8, i: u32) -> String {
        let simple = |w: &str| {
            if i == u32::from(k) {
                w.to_owned()
            } else {
                format!("{w}({i})")
            }
        };
        match k {
            kind::INT => format!("Integer({})", self.int(i)),
            kind::UINT => format!("UInteger({})", self.uint(i)),
            kind::DOUBLE => format!("Double({})", self.double(i)),
            kind::DECIMAL => format!("Decimal({})", self.decimal(i)),
            kind::UTF8 => format!("Utf8({})", self.string(i)),
            kind::TRUE => simple("True"),
            kind::FALSE => simple("False"),
            kind::NULL => simple("Null"),
            0 => format!("Undefined({i})"),
            k if kind::is_namespace(k) && self.p.namespace(i).is_some_and(|n| n.kind == k) => {
                self.ns(i)
            }
            k => format!("value(0x{k:02x}, {i})"),
        }
    }
}

fn flag_text(flags: u32, names: &[&str]) -> String {
    let mut v: Vec<String> = Vec::new();
    for (k, n) in names.iter().enumerate() {
        if flags & (1 << k) != 0 {
            v.push((*n).into());
        }
    }
    let rest = flags & !((1u32 << names.len()) - 1);
    if rest != 0 {
        v.push(format!("0x{rest:x}"));
    }
    if v.is_empty() {
        "0".into()
    } else {
        v.join("|")
    }
}

/// What each method is, for comments: `Main/frame1`, `Main constructor`.
fn method_names(f: &AbcFile, n: &Names) -> HashMap<u32, String> {
    let mut out = HashMap::new();
    let traits = |owner: &str, ts: &[abc::Trait], out: &mut HashMap<u32, String>| {
        for t in ts {
            let name = n.short(t.name);
            let name = name.rsplit('.').next().unwrap_or(&name).to_owned();
            let full = if owner.is_empty() {
                name
            } else {
                format!("{owner}/{name}")
            };
            match (&t.data, t.tag()) {
                (abc::TraitData::Method { method, .. }, k) => {
                    let pre = match k {
                        abc::trait_kind::GETTER => "get ",
                        abc::trait_kind::SETTER => "set ",
                        _ => "",
                    };
                    out.entry(*method).or_insert(format!("{pre}{full}"));
                }
                (abc::TraitData::Function { method, .. }, _) => {
                    out.entry(*method).or_insert(full);
                }
                _ => {}
            }
        }
    };
    for (i, (ins, cls)) in f.instances.iter().zip(&f.classes).enumerate() {
        let c = n.short(ins.name);
        let c = if c.is_empty() { format!("c{i}") } else { c };
        out.insert(ins.iinit, format!("{c} constructor"));
        out.insert(cls.cinit, format!("{c} static initializer"));
        traits(&c, &ins.traits, &mut out);
        traits(&c, &cls.traits, &mut out);
    }
    for (i, s) in f.scripts.iter().enumerate() {
        out.entry(s.init)
            .or_insert(format!("script s{i} initializer"));
        traits("", &s.traits, &mut out);
    }
    out
}

fn trait_text(n: &Names, t: &abc::Trait) -> String {
    let kind = TRAIT_KINDS.get(t.tag() as usize).copied().unwrap_or("slot");
    let mut s = if TRAIT_KINDS.get(t.tag() as usize).is_some() {
        format!("trait {kind} {}", n.mn(t.name))
    } else {
        format!("trait kind=0x{:02x} {}", t.tag(), n.mn(t.name))
    };
    match &t.data {
        abc::TraitData::Slot {
            slot_id,
            type_name,
            value_index,
            value_kind,
        } => {
            let _ = write!(s, " id={slot_id}");
            if *type_name != 0 {
                let _ = write!(s, " type={}", n.mn(*type_name));
            }
            if *value_index != 0 {
                let _ = write!(s, " value={}", n.value(*value_kind, *value_index));
            }
        }
        abc::TraitData::Method { disp_id, method } => {
            let _ = write!(s, " disp={disp_id} m{method}");
        }
        abc::TraitData::Class { slot_id, class } => {
            let _ = write!(s, " id={slot_id} c{class}");
        }
        abc::TraitData::Function { slot_id, method } => {
            let _ = write!(s, " id={slot_id} m{method}");
        }
    }
    let attrs = t.attrs();
    if attrs & 1 != 0 {
        s.push_str(" final");
    }
    if attrs & 2 != 0 {
        s.push_str(" override");
    }
    if attrs & 4 != 0 {
        let v: Vec<String> = t.metadata.iter().map(|m| format!("md{m}")).collect();
        let _ = write!(s, " metadata=({})", v.join(", "));
    }
    if attrs & 8 != 0 {
        s.push_str(" attr8");
    }
    s
}

/// The `.avm2` text of one ABC block. `header` is added to the `.abc` line (a DoABC2's name
/// and flags). `sources` gives the text of a `debugfile`, for source line comments.
pub fn disassemble(f: &AbcFile, header: &str, opts: Options, sources: Option<Sources>) -> String {
    write_abc(f, header, opts, sources, None)
}

/// Part of an ABC block: the scripts `scripts` and what they reach (their classes, methods
/// and the functions and classes their code makes). Methods and classes keep their numbers
/// in the block; the assembler fills the numbers left out with empty ones. No pool is listed.
pub fn disassemble_scripts(
    f: &AbcFile,
    header: &str,
    opts: Options,
    sources: Option<Sources>,
    scripts: &[usize],
) -> String {
    let opts = Options {
        pool: false,
        ..opts
    };
    write_abc(f, header, opts, sources, Some(reach(f, scripts)))
}

/// What some scripts reach: (methods, classes, scripts).
struct Reach {
    methods: Vec<bool>,
    classes: Vec<bool>,
    scripts: Vec<bool>,
}

fn reach(f: &AbcFile, scripts: &[usize]) -> Reach {
    let mut r = Reach {
        methods: vec![false; f.methods.len()],
        classes: vec![false; f.instances.len()],
        scripts: vec![false; f.scripts.len()],
    };
    let mut todo_m: Vec<u32> = Vec::new();
    let mut todo_c: Vec<u32> = Vec::new();
    let traits = |ts: &[abc::Trait], m: &mut Vec<u32>, c: &mut Vec<u32>| {
        for t in ts {
            match t.data {
                abc::TraitData::Method { method, .. } | abc::TraitData::Function { method, .. } => {
                    m.push(method)
                }
                abc::TraitData::Class { class, .. } => c.push(class),
                abc::TraitData::Slot { .. } => {}
            }
        }
    };
    for &k in scripts {
        if let Some(s) = f.scripts.get(k) {
            r.scripts[k] = true;
            todo_m.push(s.init);
            traits(&s.traits, &mut todo_m, &mut todo_c);
        }
    }
    let bodies: HashMap<u32, &abc::MethodBody> = f.bodies.iter().map(|b| (b.method, b)).collect();
    loop {
        if let Some(c) = todo_c.pop() {
            let c = c as usize;
            if c < r.classes.len() && !r.classes[c] {
                r.classes[c] = true;
                todo_m.push(f.instances[c].iinit);
                todo_m.push(f.classes[c].cinit);
                traits(&f.instances[c].traits, &mut todo_m, &mut todo_c);
                traits(&f.classes[c].traits, &mut todo_m, &mut todo_c);
            }
        } else if let Some(m) = todo_m.pop() {
            let m = m as usize;
            if m < r.methods.len() && !r.methods[m] {
                r.methods[m] = true;
                if let Some(b) = bodies.get(&(m as u32)) {
                    traits(&b.traits, &mut todo_m, &mut todo_c);
                    for i in op::decode(&b.code).unwrap_or_default() {
                        match (op::info(i.op).map(|x| x.name), &i.args) {
                            (Some("newfunction"), Args::U30(v))
                            | (Some("callstatic"), Args::U30U30(v, _)) => todo_m.push(*v),
                            (Some("newclass"), Args::U30(v)) => todo_c.push(*v),
                            _ => {}
                        }
                    }
                }
            }
        } else {
            break;
        }
    }
    r
}

fn write_abc(
    f: &AbcFile,
    header: &str,
    opts: Options,
    sources: Option<Sources>,
    part: Option<Reach>,
) -> String {
    let n = Names::new(&f.cpool);
    let mut o = String::new();
    // Part of a block: assembled onto the block it came from (its pool, and what isn't
    // listed), see [`assemble_onto`].
    let part_flag = if part.is_some() { " part=true" } else { "" };
    let _ = writeln!(
        o,
        ".abc minor={} major={}{header}{part_flag}",
        f.minor, f.major
    );
    if opts.pool {
        pool_text(&mut o, &n);
    }
    let has_m = |i: usize| part.as_ref().is_none_or(|p| p.methods[i]);
    let has_c = |i: usize| part.as_ref().is_none_or(|p| p.classes[i]);
    let has_s = |i: usize| part.as_ref().is_none_or(|p| p.scripts[i]);
    for (i, m) in f.methods.iter().enumerate() {
        if !has_m(i) {
            continue;
        }
        let _ = write!(o, ".method m{i}");
        if m.name != 0 {
            let _ = write!(o, " name={}", n.string(m.name));
        }
        if !m.params.is_empty() {
            let ps: Vec<String> = m.params.iter().map(|&p| n.mn(p)).collect();
            let _ = write!(o, " params=({})", ps.join(", "));
        }
        let _ = write!(
            o,
            " returns={} flags={}",
            n.mn(m.return_type),
            flag_text(m.flags.into(), &METHOD_FLAGS)
        );
        if m.flags & abc::method_flag::HAS_OPTIONAL != 0 {
            let vs: Vec<String> = m.optional.iter().map(|&(i, k)| n.value(k, i)).collect();
            let _ = write!(o, " optional=({})", vs.join(", "));
        }
        if m.flags & abc::method_flag::HAS_PARAM_NAMES != 0 {
            let vs: Vec<String> = m.param_names.iter().map(|&s| n.string(s)).collect();
            let _ = write!(o, " names=({})", vs.join(", "));
        }
        o.push('\n');
    }
    for (i, md) in f.metadata.iter().enumerate() {
        let items: Vec<String> = (md.items.iter())
            .map(|&(k, v)| {
                if k == 0 {
                    n.string(v)
                } else {
                    format!("{}={}", n.string(k), n.string(v))
                }
            })
            .collect();
        let _ = writeln!(
            o,
            ".metadata md{i} {} ({})",
            n.string(md.name),
            items.join(", ")
        );
    }
    for (i, (ins, cls)) in f.instances.iter().zip(&f.classes).enumerate() {
        if !has_c(i) {
            continue;
        }
        let _ = write!(
            o,
            ".class c{i} name={} super={} flags={}",
            n.mn(ins.name),
            n.mn(ins.super_name),
            flag_text(ins.flags.into(), &CLASS_FLAGS)
        );
        if ins.flags & abc::class_flag::PROTECTED_NS != 0 {
            let _ = write!(o, " protectedns={}", n.ns(ins.protected_ns));
        }
        if !ins.interfaces.is_empty() {
            let v: Vec<String> = ins.interfaces.iter().map(|&x| n.mn(x)).collect();
            let _ = write!(o, " interfaces=({})", v.join(", "));
        }
        let _ = writeln!(o, " iinit=m{} cinit=m{}", ins.iinit, cls.cinit);
        for t in &ins.traits {
            let _ = writeln!(o, "  {}", trait_text(&n, t));
        }
        for t in &cls.traits {
            let _ = writeln!(o, "  static {}", trait_text(&n, t));
        }
        o.push_str(".end\n");
    }
    for (i, s) in f.scripts.iter().enumerate().filter(|(i, _)| has_s(*i)) {
        let _ = writeln!(o, ".script s{i} init=m{}", s.init);
        for t in &s.traits {
            let _ = writeln!(o, "  {}", trait_text(&n, t));
        }
        o.push_str(".end\n");
    }
    let names = method_names(f, &n);
    for b in f.bodies.iter().filter(|b| has_m(b.method as usize)) {
        if let Some(w) = names.get(&b.method) {
            let _ = writeln!(o, "; {w}");
        }
        let _ = writeln!(
            o,
            ".body m{} maxstack={} locals={} initscope={} maxscope={}",
            b.method, b.max_stack, b.local_count, b.init_scope_depth, b.max_scope_depth
        );
        // Until the body names its file: a frame function's own (`pkg.Class::frame2`).
        let own = names
            .get(&b.method)
            .and_then(|w| w.rsplit_once('/'))
            .map(|(c, m)| format!("{c}::{m}"));
        body_text(&mut o, &n, b, opts, sources, own);
        o.push_str(".end\n");
    }
    o.push_str(".endabc\n");
    o
}

fn pool_text(o: &mut String, n: &Names) {
    let p = n.p;
    o.push_str(".pool\n");
    for i in 1..=p.ints.len() as u32 {
        let _ = writeln!(o, "  int {}", n.int(i));
    }
    for i in 1..=p.uints.len() as u32 {
        let _ = writeln!(o, "  uint {}", n.uint(i));
    }
    for i in 1..=p.doubles.len() as u32 {
        let _ = writeln!(o, "  double {}", n.double(i));
    }
    for i in 1..=p.decimals.len() as u32 {
        let _ = writeln!(o, "  decimal {}", n.decimal(i));
    }
    for i in 1..=p.strings.len() as u32 {
        let _ = writeln!(o, "  string {}", n.string(i));
    }
    for i in 1..=p.namespaces.len() as u32 {
        let _ = writeln!(o, "  namespace {}", n.ns(i));
    }
    for i in 1..=p.ns_sets.len() as u32 {
        let _ = writeln!(o, "  nsset {}", n.ns_set(i));
    }
    for i in 1..=p.multinames.len() as u32 {
        let _ = writeln!(o, "  multiname {}", n.mn(i));
    }
    if p.count_one_when_empty != 0 {
        let _ = writeln!(o, "  emptycount 0x{:02x}", p.count_one_when_empty);
    }
    o.push_str(".endpool\n");
}

fn body_text(
    o: &mut String,
    n: &Names,
    b: &abc::MethodBody,
    opts: Options,
    sources: Option<Sources>,
    own: Option<String>,
) {
    let Ok(code) = op::decode(&b.code) else {
        let _ = writeln!(o, "  code hex({})", text::hex(&b.code));
        for e in &b.exceptions {
            let _ = writeln!(
                o,
                "  exception from=@{} to=@{} target=@{} type={} name={}",
                e.from,
                e.to,
                e.target,
                n.mn(e.exc_type),
                n.mn(e.var_name)
            );
        }
        for t in &b.traits {
            let _ = writeln!(o, "  {}", trait_text(n, t));
        }
        return;
    };
    let len = b.code.len() as u32;
    let starts: Vec<u32> = code.iter().map(|i| i.offset).chain([len]).collect();
    let is_start = |t: i64| t >= 0 && starts.binary_search(&(t as u32)).is_ok();
    let mut targets: Vec<u32> = Vec::new();
    let next_of = |k: usize| starts[k + 1] as i64;
    for (k, ins) in code.iter().enumerate() {
        match &ins.args {
            Args::Branch(off) => {
                let t = next_of(k) + i64::from(*off);
                if is_start(t) {
                    targets.push(t as u32);
                }
            }
            Args::LookupSwitch { default, cases } => {
                for off in std::iter::once(default).chain(cases) {
                    let t = i64::from(ins.offset) + i64::from(*off);
                    if is_start(t) {
                        targets.push(t as u32);
                    }
                }
            }
            _ => {}
        }
    }
    for e in &b.exceptions {
        for t in [e.from, e.to, e.target] {
            if is_start(t.into()) {
                targets.push(t);
            }
        }
    }
    targets.sort_unstable();
    targets.dedup();
    let label = |t: i64| -> Option<String> {
        (t >= 0)
            .then(|| targets.binary_search(&(t as u32)).ok())
            .flatten()
            .map(|i| format!("L{}", i + 1))
    };
    let mut file: Option<String> = own;
    let mut text_of: HashMap<String, Option<String>> = HashMap::new();
    for (k, ins) in code.iter().enumerate() {
        if let Some(l) = label(ins.offset.into()) {
            let _ = writeln!(o, "{l}:");
        }
        let info = op::info(ins.op).expect("decoded");
        let (a0, a1) = arg_kinds(info.name);
        let one = |a: Arg, v: u32| -> String {
            match a {
                Arg::Num => v.to_string(),
                Arg::Multiname => n.mn(v),
                Arg::Str => n.string(v),
                Arg::Int => n.int(v),
                Arg::Uint => n.uint(v),
                Arg::Double => n.double(v),
                Arg::Decimal => n.decimal(v),
                Arg::Namespace => n.ns(v),
                Arg::Method => format!("m{v}"),
                Arg::Class => format!("c{v}"),
            }
        };
        // Source lines.
        if info.name == "debugfile"
            && let Args::U30(s) = ins.args
        {
            file = f_str(n, s);
        }
        if info.name == "debugline"
            && let Args::U30(line) = ins.args
            && (sources.is_some() || opts.strip_debug)
        {
            let t = match (&file, sources) {
                (Some(f), Some(src)) => text_of.entry(f.clone()).or_insert_with(|| src(f)).clone(),
                _ => None,
            };
            let lt = t.as_deref().and_then(|t| crate::swd::nth_line(t, line));
            // Without the text, `debugline` says as much, unless it is left out.
            if lt.is_some() || opts.strip_debug {
                text::source_comment(o, "  ", line, lt);
            }
        }
        let debug = matches!(info.name, "debugfile" | "debugline" | "debug");
        if opts.strip_debug && debug {
            continue;
        }
        let args = match &ins.args {
            Args::None => String::new(),
            Args::U30(v) => one(a0, *v),
            Args::U30U30(a, b) => format!("{}, {}", one(a0, *a), one(a1, *b)),
            Args::U8(v) => {
                if info.name == "pushbyte" {
                    (*v as i8).to_string()
                } else {
                    v.to_string()
                }
            }
            Args::Branch(off) => {
                let t = next_of(k) + i64::from(*off);
                label(t).unwrap_or_else(|| format!("@{off}"))
            }
            Args::LookupSwitch { default, cases } => {
                let at = |off: &i32| {
                    let t = i64::from(ins.offset) + i64::from(*off);
                    label(t).unwrap_or_else(|| format!("@{off}"))
                };
                let cs: Vec<String> = cases.iter().map(at).collect();
                format!("{}, [{}]", at(default), cs.join(", "))
            }
            Args::Debug {
                kind,
                name,
                reg,
                extra,
            } => {
                format!(
                    "kind={kind} name={} reg={reg} extra={extra}",
                    n.string(*name)
                )
            }
            Args::BkptLine(v) => v.to_string(),
        };
        if args.is_empty() {
            let _ = writeln!(o, "  {}", info.name);
        } else {
            let _ = writeln!(o, "  {} {args}", info.name);
        }
    }
    if let Some(l) = label(len.into()) {
        let _ = writeln!(o, "{l}:");
    }
    let at = |t: u32| label(t.into()).unwrap_or_else(|| format!("@{t}"));
    for e in &b.exceptions {
        let _ = writeln!(
            o,
            "  exception from={} to={} target={} type={} name={}",
            at(e.from),
            at(e.to),
            at(e.target),
            n.mn(e.exc_type),
            n.mn(e.var_name)
        );
    }
    for t in &b.traits {
        let _ = writeln!(o, "  {}", trait_text(n, t));
    }
}

fn f_str(n: &Names, s: u32) -> Option<String> {
    n.p.string(s)
        .map(|b| String::from_utf8_lossy(b).into_owned())
}

// ---- The assembler ----

/// One `.abc` block read from `.avm2` text: its `key=value` settings after `minor` and
/// `major` (a DoABC2's `name` and `flags`) and the block.
#[derive(Clone, Debug)]
pub struct Block {
    pub attrs: Vec<(String, String)>,
    pub abc: AbcFile,
    /// The line of its `.abc`.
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

/// Gives a `part=true` block the block it goes onto: by its number among the `.abc` blocks
/// and its settings.
pub type BaseBlock<'a> = &'a mut dyn FnMut(usize, &[(String, String)]) -> Option<AbcFile>;

/// Reads `.avm2` text: every ABC block in it. A part of a block (`part=true`) is read as a
/// block of its own, the methods, classes and scripts it leaves out empty.
pub fn assemble(src: &str) -> Result<Vec<Block>, Error> {
    assemble_onto(src, &mut |_, _| None)
}

/// As [`assemble`], with each `part=true` block put onto the block `base` gives for it (its
/// number among the `.abc` blocks, its settings): the methods, classes, scripts, metadata and
/// bodies listed replace that block's of the same numbers, the others stay, and constants
/// are found in its pool (new ones added at the end).
pub fn assemble_onto(src: &str, base: BaseBlock<'_>) -> Result<Vec<Block>, Error> {
    let x = crate::macros::expand(src)?;
    let mut blocks = assemble_onto_plain(&x.text, base).map_err(|e| x.error(e))?;
    for b in &mut blocks {
        b.line = x.line(b.line);
    }
    Ok(blocks)
}

/// As [`assemble_onto`], for text whose macros are expanded.
pub(crate) fn assemble_onto_plain(src: &str, base: BaseBlock<'_>) -> Result<Vec<Block>, Error> {
    let lines: Vec<(usize, Vec<Tok>)> = (src.lines().enumerate())
        .map(|(i, l)| text::tokens(l, i + 1).map(|t| (i + 1, t)))
        .filter(|r| r.as_ref().map_or(true, |(_, t)| !t.is_empty()))
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let (n, toks) = &lines[i];
        i += 1;
        let mut l = Line::new(toks, *n);
        let d = l.ident()?;
        if d != ".abc" {
            if d.starts_with('.') {
                // .avm2, .swf: what the file came from.
                continue;
            }
            return l.err(format!("'{d}' outside a block (.abc … .endabc)"));
        }
        let line = *n;
        let mut version = (None, None);
        let mut attrs = Vec::new();
        for (k, v) in crate::avm1::attrs(&toks[1..], *n)? {
            match k.as_str() {
                "minor" => version.0 = Some(v.parse().or_else(|_| l.err("minor= needs a number"))?),
                "major" => version.1 = Some(v.parse().or_else(|_| l.err("major= needs a number"))?),
                _ => attrs.push((k, v)),
            }
        }
        let part = attrs.iter().any(|(k, v)| k == "part" && v == "true");
        let onto = if part { base(out.len(), &attrs) } else { None };
        let patch = onto.is_some();
        let mut f = onto.unwrap_or_default();
        if let Some(v) = version.0 {
            f.minor = v;
        }
        if let Some(v) = version.1 {
            f.major = v;
        }
        let mut a = Asm {
            f,
            labels: HashMap::new(),
            fixes: Vec::new(),
            forward: None,
            patch,
        };
        loop {
            let Some((n, toks)) = lines.get(i) else {
                return text::err(*n, ".abc without its .endabc");
            };
            let mut l = Line::new(toks, *n);
            let d = l.ident()?;
            i += 1;
            match d {
                ".endabc" => break,
                ".pool" => a.pool(&lines, &mut i)?,
                ".method" => a.method(&mut l)?,
                ".metadata" => a.metadata(&mut l)?,
                ".class" => a.class(&mut l, &lines, &mut i)?,
                ".script" => a.script(&mut l, &lines, &mut i)?,
                ".body" => a.body(&mut l, &lines, &mut i)?,
                d => {
                    return l.err(format!(
                        "'{d}' isn't a section (.method, .class, .script, .body…)"
                    ));
                }
            }
        }
        out.push(Block {
            attrs,
            abc: a.f,
            line,
        });
    }
    Ok(out)
}

struct Asm {
    f: AbcFile,
    labels: HashMap<String, u32>,
    /// (position of the operand, base it counts from, label, line).
    fixes: Vec<Fix>,
    /// While the pool's multinames are read: each one's tokens and index, so that one naming a
    /// later one (a TypeName before its parameters) gets that one's place.
    forward: Option<HashMap<Vec<Tok>, u32>>,
    /// Onto an existing block: numbers it has replace its entries.
    patch: bool,
}

/// Puts `x` at `i` in `v`: numbers left out before it are empty entries. An existing number
/// is replaced onto a block (`patch`), else it is out of order.
fn put<T: Default + Clone>(v: &mut Vec<T>, i: u32, x: T, patch: bool) -> Result<(), String> {
    let i = i as usize;
    if i < v.len() {
        if !patch {
            return Err(format!("comes after number {}", v.len() - 1));
        }
        v[i] = x;
    } else {
        v.resize(i, T::default());
        v.push(x);
    }
    Ok(())
}

#[derive(Debug)]
struct Fix {
    at: usize,
    base: i64,
    label: String,
    line: usize,
}

/// The index of the `k`th entry equal to `v`, adding entries until there is one.
fn intern<T: PartialEq + Clone>(pool: &mut Vec<T>, v: T, k: u32) -> u32 {
    let mut seen = 0;
    for (i, x) in pool.iter().enumerate() {
        if *x == v {
            seen += 1;
            if seen == k {
                return i as u32 + 1;
            }
        }
    }
    while seen < k {
        pool.push(v.clone());
        seen += 1;
    }
    pool.len() as u32
}

fn occ(l: &mut Line) -> Result<u32, Error> {
    if l.eat('#') {
        let k = l.uint(u32::MAX.into())? as u32;
        if k == 0 {
            return l.err("#0: the first is written without a number");
        }
        Ok(k)
    } else {
        Ok(1)
    }
}

/// `m3`, `c0`, `md1`.
fn numbered(l: &mut Line, prefix: &str) -> Result<u32, Error> {
    let w = l.ident()?;
    match w.strip_prefix(prefix).and_then(|d| d.parse::<u32>().ok()) {
        Some(v) if w[prefix.len()..].chars().all(|c| c.is_ascii_digit()) => Ok(v),
        _ => l.err(format!("{prefix}<number> expected, not '{w}'")),
    }
}

impl Asm {
    fn p(&mut self) -> &mut ConstantPool {
        &mut self.f.cpool
    }

    fn string(&mut self, l: &mut Line) -> Result<u32, Error> {
        if l.eat_word("null") {
            return Ok(0);
        }
        let s = l.string()?.to_vec();
        let k = occ(l)?;
        Ok(intern(&mut self.p().strings, s, k))
    }

    fn int_c(&mut self, l: &mut Line) -> Result<u32, Error> {
        let v = l.int(i32::MIN.into(), i32::MAX.into())? as i32;
        let k = occ(l)?;
        Ok(intern(&mut self.p().ints, v, k))
    }

    fn uint_c(&mut self, l: &mut Line) -> Result<u32, Error> {
        let v = l.uint(u32::MAX.into())? as u32;
        let k = occ(l)?;
        Ok(intern(&mut self.p().uints, v, k))
    }

    fn double_c(&mut self, l: &mut Line) -> Result<u32, Error> {
        let v = text::read_f64(l)?;
        let k = occ(l)?;
        let mut bits: Vec<u64> = self.p().doubles.iter().map(|d| d.to_bits()).collect();
        let i = intern(&mut bits, v.to_bits(), k);
        self.p().doubles = bits.into_iter().map(f64::from_bits).collect();
        Ok(i)
    }

    fn decimal_c(&mut self, l: &mut Line) -> Result<u32, Error> {
        let b = text::read_hex(l)?;
        let Ok(v) = <[u8; 16]>::try_from(b.as_slice()) else {
            return l.err("a decimal is 16 bytes");
        };
        let k = occ(l)?;
        Ok(intern(&mut self.p().decimals, v, k))
    }

    fn ns(&mut self, l: &mut Line) -> Result<u32, Error> {
        if l.eat('*') {
            return Ok(0);
        }
        let w = l.ident()?;
        let kind = match NS_KINDS.iter().find(|(_, n)| *n == w) {
            Some((k, _)) => *k,
            None => match w
                .strip_prefix("Ns0x")
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                Some(k) => k,
                None => return l.err(format!("'{w}' isn't a namespace kind")),
            },
        };
        l.expect('(')?;
        let name = self.string(l)?;
        l.expect(')')?;
        let k = occ(l)?;
        Ok(intern(
            &mut self.p().namespaces,
            Namespace { kind, name },
            k,
        ))
    }

    fn ns_set(&mut self, l: &mut Line) -> Result<u32, Error> {
        l.expect('[')?;
        let mut v = Vec::new();
        while !l.eat(']') {
            if !v.is_empty() {
                l.expect(',')?;
            }
            v.push(self.ns(l)?);
        }
        let k = occ(l)?;
        Ok(intern(&mut self.p().ns_sets, v, k))
    }

    fn mn(&mut self, l: &mut Line) -> Result<u32, Error> {
        if l.eat('*') {
            return Ok(0);
        }
        if let Some(fw) = &self.forward
            && let Some(end) = extent(l.toks, l.pos)
            && let Some(&i) = fw.get(&l.toks[l.pos..end])
        {
            l.pos = end;
            return Ok(i);
        }
        let m = self.mn_struct(l)?;
        let k = occ(l)?;
        Ok(intern(&mut self.p().multinames, m, k))
    }

    /// A multiname's structure, its parts in the pool (not itself).
    fn mn_struct(&mut self, l: &mut Line) -> Result<Multiname, Error> {
        let w = l.ident()?.to_owned();
        l.expect('(')?;
        let attr = w.ends_with('A') || w.ends_with("AL");
        let m = match w.as_str() {
            "QName" | "QNameA" => {
                let ns = self.ns(l)?;
                l.expect(',')?;
                Multiname::QName {
                    attr,
                    ns,
                    name: self.string(l)?,
                }
            }
            "RTQName" | "RTQNameA" => Multiname::RTQName {
                attr,
                name: self.string(l)?,
            },
            "RTQNameL" | "RTQNameAL" => Multiname::RTQNameL { attr },
            "Multiname" | "MultinameA" => {
                let name = self.string(l)?;
                l.expect(',')?;
                Multiname::Multiname {
                    attr,
                    name,
                    ns_set: self.ns_set(l)?,
                }
            }
            "MultinameL" | "MultinameAL" => Multiname::MultinameL {
                attr,
                ns_set: self.ns_set(l)?,
            },
            "TypeName" => {
                let base = self.mn(l)?;
                l.expect('<')?;
                let mut params = Vec::new();
                while !l.eat('>') {
                    if !params.is_empty() {
                        l.expect(',')?;
                    }
                    params.push(self.mn(l)?);
                }
                Multiname::TypeName { base, params }
            }
            _ => return l.err(format!("'{w}' isn't a kind of name")),
        };
        l.expect(')')?;
        Ok(m)
    }

    /// A default value: (index, kind).
    fn value(&mut self, l: &mut Line) -> Result<(u32, u8), Error> {
        let Some(Tok::Ident(w)) = l.peek() else {
            return l.err("a value expected");
        };
        if NS_KINDS.iter().any(|(_, n)| n == w) || w.starts_with("Ns0x") {
            let i = self.ns(l)?;
            let k = self.f.cpool.namespace(i).map_or(0, |n| n.kind);
            return Ok((i, k));
        }
        let w = w.clone();
        l.pos += 1;
        let simple = |l: &mut Line, k: u8| -> Result<(u32, u8), Error> {
            if l.eat('(') {
                let i = l.uint(u32::MAX.into())? as u32;
                l.expect(')')?;
                Ok((i, k))
            } else {
                Ok((k.into(), k))
            }
        };
        let r = match w.as_str() {
            "True" => return simple(l, kind::TRUE),
            "False" => return simple(l, kind::FALSE),
            "Null" => return simple(l, kind::NULL),
            "Undefined" => {
                l.expect('(')?;
                let i = l.uint(u32::MAX.into())? as u32;
                l.expect(')')?;
                return Ok((i, 0));
            }
            "value" => {
                l.expect('(')?;
                let k = l.uint(255)? as u8;
                l.expect(',')?;
                let i = l.uint(u32::MAX.into())? as u32;
                l.expect(')')?;
                return Ok((i, k));
            }
            "Integer" => {
                l.expect('(')?;
                (self.int_c(l)?, kind::INT)
            }
            "UInteger" => {
                l.expect('(')?;
                (self.uint_c(l)?, kind::UINT)
            }
            "Double" => {
                l.expect('(')?;
                (self.double_c(l)?, kind::DOUBLE)
            }
            "Decimal" => {
                l.expect('(')?;
                (self.decimal_c(l)?, kind::DECIMAL)
            }
            "Utf8" => {
                l.expect('(')?;
                (self.string(l)?, kind::UTF8)
            }
            _ => return l.err(format!("'{w}' isn't a value")),
        };
        l.expect(')')?;
        Ok(r)
    }

    fn pool(&mut self, lines: &[(usize, Vec<Tok>)], i: &mut usize) -> Result<(), Error> {
        loop {
            let Some((n, toks)) = lines.get(*i) else {
                return text::err(0, ".pool without its .endpool");
            };
            *i += 1;
            let mut l = Line::new(toks, *n);
            let w = l.ident()?;
            match w {
                ".endpool" => return Ok(()),
                "int" => {
                    self.int_c(&mut l)?;
                }
                "uint" => {
                    self.uint_c(&mut l)?;
                }
                "double" => {
                    self.double_c(&mut l)?;
                }
                "decimal" => {
                    self.decimal_c(&mut l)?;
                }
                "string" => {
                    self.string(&mut l)?;
                }
                "namespace" => {
                    self.ns(&mut l)?;
                }
                "nsset" => {
                    self.ns_set(&mut l)?;
                }
                "multiname" => {
                    // All of them at once, each in its place.
                    let first = *i - 1;
                    let mut end = first;
                    while lines
                        .get(end)
                        .is_some_and(|(_, t)| t.first() == Some(&Tok::Ident("multiname".into())))
                    {
                        end += 1;
                    }
                    let base = self.f.cpool.multinames.len() as u32;
                    let mut fw = HashMap::new();
                    for (k, (_, t)) in lines[first..end].iter().enumerate() {
                        fw.entry(t[1..].to_vec()).or_insert(base + k as u32 + 1);
                    }
                    let hole = Multiname::TypeName {
                        base: u32::MAX,
                        params: Vec::new(),
                    };
                    self.f
                        .cpool
                        .multinames
                        .resize(base as usize + (end - first), hole);
                    self.forward = Some(fw);
                    for (k, (n, t)) in lines[first..end].iter().enumerate() {
                        let mut l = Line::new(t, *n);
                        l.pos = 1;
                        let m = self.mn_struct(&mut l);
                        let m = m
                            .and_then(|m| occ(&mut l).map(|_| m))
                            .and_then(|m| l.end().map(|_| m));
                        match m {
                            Ok(m) => self.f.cpool.multinames[base as usize + k] = m,
                            Err(e) => {
                                self.forward = None;
                                return Err(e);
                            }
                        }
                    }
                    self.forward = None;
                    *i = end;
                    continue;
                }
                "emptycount" => self.f.cpool.count_one_when_empty = l.uint(255)? as u8,
                w => return l.err(format!("'{w}' isn't a constant pool entry")),
            }
            l.end()?;
        }
    }

    fn method(&mut self, l: &mut Line) -> Result<(), Error> {
        let i = numbered(l, "m")?;
        // Numbers left out (part of a block) are empty methods.
        if (i as usize) < self.f.methods.len() && !self.patch {
            return l.err(format!("m{i} comes after m{}", self.f.methods.len() - 1));
        }
        let mut m = abc::MethodInfo::default();
        while !l.at_end() {
            let k = l.ident()?;
            l.expect('=')?;
            match k {
                "name" => m.name = self.string(l)?,
                "params" => {
                    l.expect('(')?;
                    while !l.eat(')') {
                        if !m.params.is_empty() {
                            l.expect(',')?;
                        }
                        let p = self.mn(l)?;
                        m.params.push(p);
                    }
                }
                "returns" => m.return_type = self.mn(l)?,
                "flags" => m.flags = flags(l, &METHOD_FLAGS)? as u8,
                "optional" => {
                    l.expect('(')?;
                    while !l.eat(')') {
                        if !m.optional.is_empty() {
                            l.expect(',')?;
                        }
                        let v = self.value(l)?;
                        m.optional.push(v);
                    }
                }
                "names" => {
                    l.expect('(')?;
                    while !l.eat(')') {
                        if !m.param_names.is_empty() {
                            l.expect(',')?;
                        }
                        let s = self.string(l)?;
                        m.param_names.push(s);
                    }
                }
                k => return l.err(format!("'{k}' isn't a method setting")),
            }
        }
        put(&mut self.f.methods, i, m, self.patch).or_else(|e| l.err(format!("m{i} {e}")))?;
        Ok(())
    }

    fn metadata(&mut self, l: &mut Line) -> Result<(), Error> {
        let i = numbered(l, "md")?;
        if i as usize != self.f.metadata.len()
            && !(self.patch && (i as usize) < self.f.metadata.len())
        {
            return l.err(format!(
                "md{} expected next, not md{i}",
                self.f.metadata.len()
            ));
        }
        let name = self.string(l)?;
        let mut items = Vec::new();
        l.expect('(')?;
        while !l.eat(')') {
            if !items.is_empty() {
                l.expect(',')?;
            }
            let a = self.string(l)?;
            if l.eat('=') {
                let v = self.string(l)?;
                items.push((a, v));
            } else {
                items.push((0, a));
            }
        }
        l.end()?;
        put(
            &mut self.f.metadata,
            i,
            abc::Metadata { name, items },
            self.patch,
        )
        .or_else(|e| l.err(format!("md{i} {e}")))?;
        Ok(())
    }

    fn traits_until_end(
        &mut self,
        lines: &[(usize, Vec<Tok>)],
        i: &mut usize,
        statics: bool,
    ) -> Result<(Vec<abc::Trait>, Vec<abc::Trait>), Error> {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        loop {
            let Some((n, toks)) = lines.get(*i) else {
                return text::err(0, "section without its .end");
            };
            *i += 1;
            let mut l = Line::new(toks, *n);
            if l.eat_word(".end") {
                return Ok((a, b));
            }
            let st = statics && l.eat_word("static");
            let t = self.trait_(&mut l)?;
            if st { b.push(t) } else { a.push(t) }
        }
    }

    fn trait_(&mut self, l: &mut Line) -> Result<abc::Trait, Error> {
        if !l.eat_word("trait") {
            return l.err("trait expected");
        }
        let tag = if l.eat_key("kind") {
            l.uint(15)? as u8
        } else {
            let w = l.ident()?;
            match TRAIT_KINDS.iter().position(|k| *k == w) {
                Some(k) => k as u8,
                None => return l.err(format!("'{w}' isn't a kind of trait")),
            }
        };
        let name = self.mn(l)?;
        let data = match tag {
            abc::trait_kind::SLOT | abc::trait_kind::CONST => {
                if !l.eat_key("id") {
                    return l.err("id= expected");
                }
                let slot_id = l.uint(u32::MAX.into())? as u32;
                let type_name = if l.eat_key("type") { self.mn(l)? } else { 0 };
                let (value_index, value_kind) = if l.eat_key("value") {
                    self.value(l)?
                } else {
                    (0, 0)
                };
                abc::TraitData::Slot {
                    slot_id,
                    type_name,
                    value_index,
                    value_kind,
                }
            }
            abc::trait_kind::METHOD | abc::trait_kind::GETTER | abc::trait_kind::SETTER => {
                if !l.eat_key("disp") {
                    return l.err("disp= expected");
                }
                let disp_id = l.uint(u32::MAX.into())? as u32;
                abc::TraitData::Method {
                    disp_id,
                    method: numbered(l, "m")?,
                }
            }
            abc::trait_kind::CLASS => {
                if !l.eat_key("id") {
                    return l.err("id= expected");
                }
                let slot_id = l.uint(u32::MAX.into())? as u32;
                abc::TraitData::Class {
                    slot_id,
                    class: numbered(l, "c")?,
                }
            }
            abc::trait_kind::FUNCTION => {
                if !l.eat_key("id") {
                    return l.err("id= expected");
                }
                let slot_id = l.uint(u32::MAX.into())? as u32;
                abc::TraitData::Function {
                    slot_id,
                    method: numbered(l, "m")?,
                }
            }
            _ => return l.err("unknown trait kind"),
        };
        let mut attrs = 0u8;
        let mut metadata = Vec::new();
        while !l.at_end() {
            if l.eat_word("final") {
                attrs |= 1;
            } else if l.eat_word("override") {
                attrs |= 2;
            } else if l.eat_word("attr8") {
                attrs |= 8;
            } else if l.eat_key("metadata") {
                attrs |= 4;
                l.expect('(')?;
                while !l.eat(')') {
                    if !metadata.is_empty() {
                        l.expect(',')?;
                    }
                    metadata.push(numbered(l, "md")?);
                }
            } else {
                let t = l.next().map_or("the end".into(), text::show);
                return l.err(format!("unexpected {t}"));
            }
        }
        Ok(abc::Trait {
            name,
            kind: tag | attrs << 4,
            data,
            metadata,
        })
    }

    fn class(
        &mut self,
        l: &mut Line,
        lines: &[(usize, Vec<Tok>)],
        i: &mut usize,
    ) -> Result<(), Error> {
        let c = numbered(l, "c")?;
        if (c as usize) < self.f.instances.len() && !self.patch {
            return l.err(format!("c{c} comes after c{}", self.f.instances.len() - 1));
        }
        let mut ins = abc::Instance::default();
        let mut cls = abc::Class::default();
        while !l.at_end() {
            let k = l.ident()?;
            l.expect('=')?;
            match k {
                "name" => ins.name = self.mn(l)?,
                "super" => ins.super_name = self.mn(l)?,
                "flags" => ins.flags = flags(l, &CLASS_FLAGS)? as u8,
                "protectedns" => ins.protected_ns = self.ns(l)?,
                "interfaces" => {
                    l.expect('(')?;
                    while !l.eat(')') {
                        if !ins.interfaces.is_empty() {
                            l.expect(',')?;
                        }
                        let x = self.mn(l)?;
                        ins.interfaces.push(x);
                    }
                }
                "iinit" => ins.iinit = numbered(l, "m")?,
                "cinit" => cls.cinit = numbered(l, "m")?,
                k => return l.err(format!("'{k}' isn't a class setting")),
            }
        }
        let (a, b) = self.traits_until_end(lines, i, true)?;
        ins.traits = a;
        cls.traits = b;
        put(&mut self.f.instances, c, ins, self.patch).or_else(|e| l.err(format!("c{c} {e}")))?;
        put(&mut self.f.classes, c, cls, self.patch).or_else(|e| l.err(format!("c{c} {e}")))?;
        Ok(())
    }

    fn script(
        &mut self,
        l: &mut Line,
        lines: &[(usize, Vec<Tok>)],
        i: &mut usize,
    ) -> Result<(), Error> {
        let s = numbered(l, "s")?;
        if (s as usize) < self.f.scripts.len() && !self.patch {
            return l.err(format!("s{s} comes after s{}", self.f.scripts.len() - 1));
        }
        if !l.eat_key("init") {
            return l.err("init= expected");
        }
        let init = numbered(l, "m")?;
        l.end()?;
        let (traits, _) = self.traits_until_end(lines, i, false)?;
        put(
            &mut self.f.scripts,
            s,
            abc::Script { init, traits },
            self.patch,
        )
        .or_else(|e| l.err(format!("s{s} {e}")))?;
        Ok(())
    }

    fn body(
        &mut self,
        l: &mut Line,
        lines: &[(usize, Vec<Tok>)],
        i: &mut usize,
    ) -> Result<(), Error> {
        let mut b = abc::MethodBody {
            method: numbered(l, "m")?,
            ..Default::default()
        };
        for (key, v) in [
            ("maxstack", &mut b.max_stack),
            ("locals", &mut b.local_count),
            ("initscope", &mut b.init_scope_depth),
            ("maxscope", &mut b.max_scope_depth),
        ] {
            if !l.eat_key(key) {
                return l.err(format!("{key}= expected"));
            }
            *v = l.uint(u32::MAX.into())? as u32;
        }
        l.end()?;
        self.labels.clear();
        self.fixes.clear();
        let mut code: Vec<u8> = Vec::new();
        let mut raw = false;
        // Exceptions with their label names until the code is laid out.
        // ([from, to, target] as a label or an offset, type, name, line)
        #[allow(clippy::type_complexity)]
        let mut excs: Vec<([Result<String, u32>; 3], u32, u32, usize)> = Vec::new();
        loop {
            let Some((n, toks)) = lines.get(*i) else {
                return text::err(0, ".body without its .end");
            };
            *i += 1;
            let n = *n;
            let mut l = Line::new(toks, n);
            if l.eat_word(".end") {
                break;
            }
            if let (Some(Tok::Ident(w)), Some(Tok::Punct(':')), None) =
                (l.peek(), l.peek_at(1), l.peek_at(2))
            {
                if self.labels.insert(w.clone(), code.len() as u32).is_some() {
                    return l.err(format!("label {w} defined twice"));
                }
                continue;
            }
            let w = l.ident()?;
            match w {
                "trait" => {
                    l.pos -= 1;
                    let t = self.trait_(&mut l)?;
                    b.traits.push(t);
                    continue;
                }
                "exception" => {
                    let mut pos: Vec<Result<String, u32>> = Vec::new();
                    for key in ["from", "to", "target"] {
                        if !l.eat_key(key) {
                            return l.err(format!("{key}= expected"));
                        }
                        pos.push(if l.eat('@') {
                            Err(l.uint(u32::MAX.into())? as u32)
                        } else {
                            Ok(l.ident()?.to_owned())
                        });
                    }
                    if !l.eat_key("type") {
                        return l.err("type= expected");
                    }
                    let t = self.mn(&mut l)?;
                    if !l.eat_key("name") {
                        return l.err("name= expected");
                    }
                    let nm = self.mn(&mut l)?;
                    l.end()?;
                    let [a, b2, c] = <[_; 3]>::try_from(pos).expect("three");
                    excs.push(([a, b2, c], t, nm, n));
                    continue;
                }
                "code" => {
                    code.extend(text::read_hex(&mut l)?);
                    raw = true;
                    l.end()?;
                    continue;
                }
                _ => {}
            }
            let Some(info) = op_by_name(w) else {
                return l.err(format!("unknown instruction '{w}'"));
            };
            let start = code.len();
            code.push(info.code);
            let (a0, a1) = arg_kinds(info.name);
            match info.fmt {
                Fmt::None => {}
                Fmt::U30 | Fmt::BkptLine => {
                    let v = self.arg(&mut l, a0)?;
                    abc::write::u30(&mut code, v);
                }
                Fmt::U30U30 => {
                    let v = self.arg(&mut l, a0)?;
                    abc::write::u30(&mut code, v);
                    l.expect(',')?;
                    let v = self.arg(&mut l, a1)?;
                    abc::write::u30(&mut code, v);
                }
                Fmt::U8 => {
                    let v = if info.name == "pushbyte" {
                        l.int(-128, 255)? as u8
                    } else {
                        l.uint(255)? as u8
                    };
                    code.push(v);
                }
                Fmt::Branch => {
                    let at = code.len();
                    abc::write::s24(&mut code, 0);
                    let base = code.len() as i64;
                    self.target(&mut l, &mut code, at, base)?;
                }
                Fmt::LookupSwitch => {
                    let base = start as i64;
                    let at = code.len();
                    abc::write::s24(&mut code, 0);
                    self.target(&mut l, &mut code, at, base)?;
                    l.expect(',')?;
                    l.expect('[')?;
                    let mut cases = Vec::new();
                    while !l.eat(']') {
                        if !cases.is_empty() {
                            l.expect(',')?;
                        }
                        cases.push(l.pos);
                        // Skip for now; written after the count.
                        if !l.eat('@') {
                            l.ident()?;
                        } else {
                            l.int(i32::MIN.into(), i32::MAX.into())?;
                        }
                    }
                    if cases.is_empty() {
                        return l.err("lookupswitch needs at least one case");
                    }
                    abc::write::u30(&mut code, cases.len() as u32 - 1);
                    let end = l.pos;
                    for p in cases {
                        l.pos = p;
                        let at = code.len();
                        abc::write::s24(&mut code, 0);
                        self.target(&mut l, &mut code, at, base)?;
                    }
                    l.pos = end;
                }
                Fmt::Debug => {
                    let get = |l: &mut Line, k: &str| -> Result<(), Error> {
                        if l.eat_key(k) {
                            Ok(())
                        } else {
                            l.err(format!("{k}= expected"))
                        }
                    };
                    get(&mut l, "kind")?;
                    code.push(l.uint(255)? as u8);
                    get(&mut l, "name")?;
                    let s = self.string(&mut l)?;
                    abc::write::u30(&mut code, s);
                    get(&mut l, "reg")?;
                    code.push(l.uint(255)? as u8);
                    get(&mut l, "extra")?;
                    abc::write::u30(&mut code, l.uint(u32::MAX.into())? as u32);
                }
            }
            l.end()?;
        }
        let _ = raw;
        for fx in std::mem::take(&mut self.fixes) {
            let Some(&t) = self.labels.get(&fx.label) else {
                return text::err(fx.line, format!("no label {}", fx.label));
            };
            let off = i64::from(t) - fx.base;
            if !(-(1 << 23)..(1 << 23)).contains(&off) {
                return text::err(fx.line, format!("{} is too far", fx.label));
            }
            let mut s = Vec::new();
            abc::write::s24(&mut s, off as i32);
            code[fx.at..fx.at + 3].copy_from_slice(&s);
        }
        for (pos, exc_type, var_name, n) in excs {
            let mut v = [0u32; 3];
            for (k, p) in pos.into_iter().enumerate() {
                v[k] = match p {
                    Err(x) => x,
                    Ok(name) => match self.labels.get(&name) {
                        Some(&t) => t,
                        None => return text::err(n, format!("no label {name}")),
                    },
                };
            }
            b.exceptions.push(abc::Exception {
                from: v[0],
                to: v[1],
                target: v[2],
                exc_type,
                var_name,
            });
        }
        b.code = code;
        match self.f.bodies.iter_mut().find(|x| x.method == b.method) {
            Some(x) if self.patch => *x = b,
            _ => self.f.bodies.push(b),
        }
        Ok(())
    }

    /// A branch target: a label (patched later) or `@offset`.
    fn target(&mut self, l: &mut Line, code: &mut [u8], at: usize, base: i64) -> Result<(), Error> {
        if l.eat('@') {
            let v = l.int(-(1 << 23), (1 << 23) - 1)? as i32;
            let mut s = Vec::new();
            abc::write::s24(&mut s, v);
            code[at..at + 3].copy_from_slice(&s);
        } else {
            let label = l.ident()?.to_owned();
            self.fixes.push(Fix {
                at,
                base,
                label,
                line: l.n,
            });
        }
        Ok(())
    }

    fn arg(&mut self, l: &mut Line, a: Arg) -> Result<u32, Error> {
        match a {
            Arg::Num => Ok(l.uint(u32::MAX.into())? as u32),
            Arg::Multiname => self.mn(l),
            Arg::Str => self.string(l),
            Arg::Int => self.int_c(l),
            Arg::Uint => self.uint_c(l),
            Arg::Double => self.double_c(l),
            Arg::Decimal => self.decimal_c(l),
            Arg::Namespace => self.ns(l),
            Arg::Method => numbered(l, "m"),
            Arg::Class => numbered(l, "c"),
        }
    }
}

/// Where the multiname starting at `pos` ends: a name, its parenthesised parts, and `#k`.
fn extent(toks: &[Tok], pos: usize) -> Option<usize> {
    let mut i = pos;
    matches!(toks.get(i)?, Tok::Ident(_)).then_some(())?;
    i += 1;
    (toks.get(i)? == &Tok::Punct('(')).then_some(())?;
    let mut depth = 0;
    loop {
        match toks.get(i)? {
            Tok::Punct('(') => depth += 1,
            Tok::Punct(')') => {
                depth -= 1;
                if depth == 0 {
                    i += 1;
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if toks.get(i) == Some(&Tok::Punct('#')) && matches!(toks.get(i + 1), Some(Tok::Num(_))) {
        i += 2;
    }
    Some(i)
}

fn flags(l: &mut Line, names: &[&str]) -> Result<u32, Error> {
    let mut v = 0u32;
    loop {
        match l.next() {
            Some(Tok::Ident(f)) => match names.iter().position(|x| x == f) {
                Some(k) => v |= 1 << k,
                None => return l.err(format!("unknown flag '{f}'")),
            },
            Some(Tok::Num(x)) => match text::parse_uint(x) {
                Some(x) if x <= u32::MAX.into() => v |= x as u32,
                _ => return l.err(format!("'{x}' isn't a flag")),
            },
            _ => return l.err("a flag expected"),
        }
        if !l.eat('|') {
            return Ok(v);
        }
    }
}
