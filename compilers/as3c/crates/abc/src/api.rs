//! The public API of ABC files as sorted text lines: what a compiler sees when it imports them
//! (definitions, members, types, default values), without code or slot numbers. Used to compare a
//! generated `playerglobal` with legacy 5.5's.
//!
//! One line per item, prefixed by the definition it belongs to:
//!
//! ```text
//! flash.display:Sprite class extends flash.display:DisplayObjectContainer
//! flash.display:Sprite new()
//! flash.display:Sprite get graphics:flash.display:Graphics
//! flash.display:Sprite method startDrag(Boolean=false,flash.geom:Rectangle=null):void
//! flash.utils:getTimer function():int
//! ```
//!
//! Private and internal names are left out; protected names get `protected::`, names in a
//! namespace (such as `AS3` or `flash_proxy`) get `uri::`. `static` marks class traits.

use crate::model::{AbcFile, Multiname, Trait, TraitData, kind, trait_kind};

/// The API lines of all `files`, sorted, without duplicates.
pub fn api_lines(files: &[AbcFile]) -> Vec<String> {
    api_lines_with(files, false)
}

/// [`api_lines`], with `hidden` also internal (`internal::`) and private (`private::`) names.
pub fn api_lines_with(files: &[AbcFile], hidden: bool) -> Vec<String> {
    let mut out = Vec::new();
    HIDDEN.with(|h| h.set(hidden));
    for f in files {
        file_lines(f, &mut out);
    }
    HIDDEN.with(|h| h.set(false));
    out.sort();
    out.dedup();
    out
}

thread_local! {
    static HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn s(f: &AbcFile, i: u32) -> String {
    f.cpool.string(i).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default()
}

/// A namespace as a prefix: `None` to skip the name (private, internal), `Some("")` for public.
fn ns_prefix(f: &AbcFile, ns: u32) -> Option<String> {
    let n = f.cpool.namespace(ns)?;
    match n.kind {
        kind::NAMESPACE | kind::PACKAGE_NS => {
            let uri = s(f, n.name);
            // A package namespace is public in its package; a namespace constant with a URI is
            // a user namespace (AS3, flash_proxy, interface namespaces).
            if n.kind == kind::PACKAGE_NS { Some(String::new()) } else { Some(format!("{uri}::")) }
        }
        kind::PROTECTED_NS | kind::STATIC_PROTECTED_NS => Some("protected::".into()),
        kind::EXPLICIT_NS => Some(format!("{}::", s(f, n.name))),
        kind::PACKAGE_INTERNAL_NS if HIDDEN.with(|h| h.get()) => Some("internal::".into()),
        kind::PRIVATE_NS if HIDDEN.with(|h| h.get()) => Some("private::".into()),
        _ => None,
    }
}

/// The QName of a trait or class as `pkg:Name` (plus its namespace prefix for members).
fn qname(f: &AbcFile, mn: u32) -> Option<(String, String)> {
    match f.cpool.multiname(mn)? {
        Multiname::QName { ns, name, .. } => {
            let n = f.cpool.namespace(*ns)?;
            Some((s(f, n.name), s(f, *name)))
        }
        _ => None,
    }
}

fn member_name(f: &AbcFile, mn: u32) -> Option<String> {
    match f.cpool.multiname(mn)? {
        Multiname::QName { ns, name, .. } => Some(format!("{}{}", ns_prefix(f, *ns)?, s(f, *name))),
        _ => None,
    }
}

fn dotted(pkg: &str, name: &str) -> String {
    if pkg.is_empty() { name.to_string() } else { format!("{pkg}:{name}") }
}

/// A type multiname: `*` for 0.
fn type_name(f: &AbcFile, mn: u32) -> String {
    if mn == 0 {
        return "*".into();
    }
    match f.cpool.multiname(mn) {
        Some(Multiname::QName { ns, name, .. }) => {
            let pkg = f.cpool.namespace(*ns).map(|n| s(f, n.name)).unwrap_or_default();
            dotted(&pkg, &s(f, *name))
        }
        // An interface or base class named through a namespace set: its package when the set
        // has exactly one package namespace.
        Some(Multiname::Multiname { name, ns_set, .. }) => {
            let pkgs: Vec<String> = f
                .cpool
                .ns_set(*ns_set)
                .unwrap_or(&[])
                .iter()
                .filter_map(|&n| f.cpool.namespace(n))
                .filter(|n| n.kind == kind::PACKAGE_NS)
                .map(|n| s(f, n.name))
                .collect();
            match pkgs.as_slice() {
                [p] => dotted(p, &s(f, *name)),
                _ => s(f, *name),
            }
        }
        Some(Multiname::TypeName { base, params }) => {
            let ps: Vec<String> = params.iter().map(|&p| type_name(f, p)).collect();
            format!("{}.<{}>", type_name(f, *base), ps.join(","))
        }
        _ => "?".into(),
    }
}

/// A default value (`value_index`, `value_kind`).
fn value(f: &AbcFile, index: u32, vk: u8) -> String {
    match vk {
        kind::INT => f.cpool.ints.get(index as usize - 1).map(|v| v.to_string()).unwrap_or_default(),
        kind::UINT => f.cpool.uints.get(index as usize - 1).map(|v| v.to_string()).unwrap_or_default(),
        kind::DOUBLE => f.cpool.doubles.get(index as usize - 1).map(|v| number(*v)).unwrap_or_default(),
        kind::UTF8 => format!("{:?}", s(f, index)),
        kind::TRUE => "true".into(),
        kind::FALSE => "false".into(),
        kind::NULL => "null".into(),
        0 => "undefined".into(),
        k if kind::is_namespace(k) => format!("ns:{}", f.cpool.namespace(index).map(|n| s(f, n.name)).unwrap_or_default()),
        k => format!("kind{k}"),
    }
}

/// A number as ECMAScript prints it, close enough to compare (`1`, `0.5`, `NaN`).
fn number(v: f64) -> String {
    if v.is_nan() {
        "NaN".into()
    } else if v.is_infinite() {
        if v > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if v == v.trunc() && v.abs() < 1e21 {
        format!("{}", v as i128)
    } else {
        format!("{v}")
    }
}

fn signature(f: &AbcFile, m: u32) -> String {
    let Some(mi) = f.methods.get(m as usize) else { return "(?)".into() };
    let first_opt = mi.params.len() - mi.optional.len().min(mi.params.len());
    let mut ps = Vec::new();
    for (i, &p) in mi.params.iter().enumerate() {
        let mut t = type_name(f, p);
        if i >= first_opt {
            let (vi, vk) = mi.optional[i - first_opt];
            t = format!("{t}={}", value(f, vi, vk));
        }
        ps.push(t);
    }
    if mi.flags & crate::model::method_flag::NEED_REST != 0 {
        ps.push("...".into());
    }
    format!("({}):{}", ps.join(","), type_name(f, mi.return_type))
}

/// The API line of one member trait (`None` for a hidden name or a class trait).
pub fn trait_api_line(f: &AbcFile, owner: &str, t: &Trait, is_static: bool) -> Option<String> {
    let mut v = Vec::new();
    trait_line(f, owner, t, is_static, &mut v);
    v.pop()
}

/// The header line and, for a class, the `new(...)` line of class `c`.
pub fn class_header(f: &AbcFile, c: usize, owner: &str) -> (String, Option<String>) {
    let mut v = Vec::new();
    class_lines(f, c, owner, &mut v);
    let mut it = v.into_iter();
    let head = it.next().unwrap_or_default();
    let new = it.next().filter(|l| l.starts_with(&format!("{owner} new(")));
    (head, new)
}

/// A script trait's definition name (`pkg:Name`) and, unless it is a class, its API line.
pub fn script_trait_api(f: &AbcFile, t: &Trait) -> Option<(String, Option<String>)> {
    let (pkg, local) = qname(f, t.name)?;
    member_name(f, t.name)?;
    let owner = dotted(&pkg, &local);
    let mut v = Vec::new();
    let one = AbcFile { scripts: vec![crate::model::Script { init: 0, traits: vec![t.clone()] }], ..f.clone() };
    if matches!(t.data, TraitData::Class { .. }) {
        return Some((owner, None));
    }
    file_lines(&one, &mut v);
    Some((owner, v.pop()))
}

fn trait_line(f: &AbcFile, owner: &str, t: &Trait, is_static: bool, out: &mut Vec<String>) {
    let Some(name) = member_name(f, t.name) else { return };
    let st = if is_static { "static " } else { "" };
    let fin = if t.attrs() & trait_kind::FLAG_FINAL != 0 { "final " } else { "" };
    let ovr = if t.attrs() & trait_kind::FLAG_OVERRIDE != 0 { "override " } else { "" };
    let line = match (&t.data, t.tag()) {
        (TraitData::Slot { type_name: ty, value_index, value_kind, .. }, k) => {
            let what = if k == trait_kind::CONST { "const" } else { "var" };
            let v = if *value_index != 0 || *value_kind != 0 { format!("={}", value(f, *value_index, *value_kind)) } else { String::new() };
            format!("{owner} {st}{what} {name}:{}{v}", type_name(f, *ty))
        }
        (TraitData::Method { method, .. }, k) => {
            let what = match k {
                trait_kind::GETTER => "get",
                trait_kind::SETTER => "set",
                _ => "method",
            };
            format!("{owner} {st}{fin}{ovr}{what} {name}{}", signature(f, *method))
        }
        (TraitData::Function { method, .. }, _) => format!("{owner} {st}function {name}{}", signature(f, *method)),
        (TraitData::Class { .. }, _) => return,
    };
    out.push(line);
}

fn file_lines(f: &AbcFile, out: &mut Vec<String>) {
    for sc in &f.scripts {
        for t in &sc.traits {
            let Some((pkg, local)) = qname(f, t.name) else { continue };
            if member_name(f, t.name).is_none() {
                continue;
            }
            let owner = dotted(&pkg, &local);
            match t.data {
                TraitData::Class { class, .. } => class_lines(f, class as usize, &owner, out),
                TraitData::Method { method, .. } | TraitData::Function { method, .. } => {
                    out.push(format!("{owner} function{}", signature(f, method)));
                }
                TraitData::Slot { type_name: ty, value_index, value_kind, .. } => {
                    let what = if t.tag() == trait_kind::CONST { "const" } else { "var" };
                    let ty = type_name(f, ty);
                    // A namespace definition is a const of type Namespace.
                    let v = if value_index != 0 || value_kind != 0 { format!("={}", value(f, value_index, value_kind)) } else { String::new() };
                    out.push(format!("{owner} {what}:{ty}{v}"));
                }
            }
        }
    }
}

fn class_lines(f: &AbcFile, c: usize, owner: &str, out: &mut Vec<String>) {
    let (Some(inst), Some(cls)) = (f.instances.get(c), f.classes.get(c)) else { return };
    use crate::model::class_flag as fl;
    let mut head = format!("{owner} ");
    if inst.flags & fl::INTERFACE != 0 {
        head.push_str("interface");
    } else {
        if inst.flags & fl::FINAL != 0 {
            head.push_str("final ");
        }
        if inst.flags & fl::SEALED == 0 {
            head.push_str("dynamic ");
        }
        head.push_str("class");
        if inst.super_name != 0 {
            head.push_str(&format!(" extends {}", type_name(f, inst.super_name)));
        }
    }
    if !inst.interfaces.is_empty() {
        let mut is: Vec<String> = inst.interfaces.iter().map(|&i| type_name(f, i)).collect();
        is.sort();
        head.push_str(&format!(" implements {}", is.join(",")));
    }
    out.push(head);
    if inst.flags & fl::INTERFACE == 0 {
        out.push(format!("{owner} new{}", signature(f, inst.iinit)));
    }
    for t in &inst.traits {
        trait_line(f, owner, t, false, out);
    }
    for t in &cls.traits {
        trait_line(f, owner, t, true, out);
    }
}
