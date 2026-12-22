//! Making a script's declarations match the signature table (`signatures.tsv`): the API lines
//! (`as3c_abc::api` format) the reference SWCs have for each definition, per target. Members
//! that differ are rewritten, missing ones added, extra ones removed; class headers and
//! constructors are set; definitions the reference lacks are removed and definitions only it
//! has are created. Declarations only: no method gets a body.

use as3c_abc::model::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The table, by target folder name, then definition: its lines.
#[derive(Debug, Default)]
pub struct Signatures {
    pub by_target: HashMap<String, BTreeMap<String, Vec<String>>>,
}

impl Signatures {
    /// Parse `signatures.tsv`: `TARGET[,TARGET...]<TAB>LINE`.
    pub fn parse(text: &str) -> Result<Signatures, String> {
        let mut s = Signatures::default();
        for (n, l) in text.lines().enumerate() {
            if l.trim().is_empty() || l.starts_with('#') {
                continue;
            }
            let (targets, line) = l
                .split_once('\t')
                .ok_or_else(|| format!("signatures.tsv:{}: expected TARGETS<TAB>LINE", n + 1))?;
            let owner = line.split(' ').next().unwrap_or("").to_string();
            for t in targets.split(',') {
                s.by_target
                    .entry(t.to_string())
                    .or_default()
                    .entry(owner.clone())
                    .or_default()
                    .push(line.to_string());
            }
        }
        Ok(s)
    }

    /// The table as `signatures.tsv` text: each line with the targets that have it.
    pub fn to_tsv(lines_by_target: &[(&str, Vec<String>)], header: &str) -> String {
        let mut by_line: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (t, lines) in lines_by_target {
            for l in lines {
                by_line.entry(l.as_str()).or_default().push(t);
            }
        }
        let mut out = String::from(header);
        for (l, ts) in by_line {
            out.push_str(&format!("{}\t{l}\n", ts.join(",")));
        }
        out
    }
}

/// A definition's API lines by what they describe (header, constructor, member or value).
type Keyed<'a> = BTreeMap<String, &'a String>;

fn keyed(lines: &[String]) -> Keyed<'_> {
    (lines.iter())
        .map(|l| {
            let rest = l.split_once(' ').map_or("", |(_, r)| r);
            let key = if is_head(rest) {
                "class".to_string()
            } else if rest.starts_with("new(") {
                "new".to_string()
            } else {
                member_key(rest).unwrap_or_else(|| "value".to_string())
            };
            (key, l)
        })
        .collect()
}

/// The lines by definition, Ruffle's own left out.
pub fn by_owner(lines: Vec<String>) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in lines {
        let owner = l.split(' ').next().unwrap_or("").to_string();
        if !owner.starts_with("__ruffle__") {
            out.entry(owner).or_default().push(l);
        }
    }
    out
}

static TYPE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"\bflash\.[\w.]+:\w+").unwrap());

/// The API of a player the references lack, between two they have: what `next` has of the
/// definitions and members `before` has or our sources (`raw`) have in this player. A line
/// naming a type that came later is `before`'s, or left out.
pub fn between(
    before: &BTreeMap<String, Vec<String>>,
    raw: &BTreeMap<String, Vec<String>>,
    next: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, Vec<String>> {
    let owners: HashSet<&String> = (next.keys())
        .filter(|o| before.contains_key(*o) || raw.contains_key(*o))
        .collect();
    let known = |l: &str| {
        TYPE.find_iter(l)
            .all(|m| owners.iter().any(|o| o.as_str() == m.as_str()))
    };
    let mut out = BTreeMap::new();
    for owner in &owners {
        let old = before.get(*owner).map(|l| keyed(l)).unwrap_or_default();
        let ours = raw.get(*owner).map(|l| keyed(l)).unwrap_or_default();
        let lines: Vec<String> = (keyed(&next[*owner]).into_iter())
            .filter(|(k, _)| {
                matches!(k.as_str(), "class" | "new" | "value")
                    || old.contains_key(k)
                    || ours.contains_key(k)
            })
            .filter_map(|(k, l)| {
                if known(l) {
                    Some(l)
                } else {
                    old.get(&k).copied()
                }
            })
            .cloned()
            .collect();
        out.insert((*owner).clone(), lines);
    }
    out
}

/// `a`'s API with the definitions and members only `b` has, and `b`'s own forms of those it
/// has otherwise than `old`, the player it came from (AIR's `contextMenu` is a NativeMenu).
pub fn join(
    a: BTreeMap<String, Vec<String>>,
    b: &BTreeMap<String, Vec<String>>,
    old: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, Vec<String>> {
    let mut out = a;
    for (owner, lines) in b {
        let own = out.entry(owner.clone()).or_default();
        let before = old.get(owner).map(|l| keyed(l)).unwrap_or_default();
        let mut all: BTreeMap<String, String> = (keyed(own).into_iter())
            .map(|(k, l)| (k, l.clone()))
            .collect();
        for (k, l) in keyed(lines) {
            let differs = before.get(&k).is_some_and(|o| *o != l);
            if differs || !all.contains_key(&k) {
                all.insert(k, l.clone());
            }
        }
        *own = all.into_values().collect();
    }
    out
}

/// The API of a player after the references' last: `last`'s, and what our sources have in this
/// player (`raw`) but not in that one (`raw_last`).
pub fn after(
    last: &BTreeMap<String, Vec<String>>,
    raw_last: &BTreeMap<String, Vec<String>>,
    raw: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, Vec<String>> {
    let mut out = last.clone();
    for (owner, lines) in raw {
        let had = raw_last.get(owner).map(|l| keyed(l)).unwrap_or_default();
        let listed: HashSet<String> = (last.get(owner).map(|l| keyed(l)).unwrap_or_default())
            .into_keys()
            .collect();
        for (k, l) in keyed(lines) {
            if !had.contains_key(&k) && !listed.contains(&k) {
                out.entry(owner.clone()).or_default().push(l.clone());
            }
        }
    }
    out
}

// ------------------------------------------------------------------------------ pool helpers

fn string(f: &mut AbcFile, s: &str) -> u32 {
    if let Some(i) = f
        .cpool
        .strings
        .iter()
        .position(|x| x.as_slice() == s.as_bytes())
    {
        return i as u32 + 1;
    }
    f.cpool.strings.push(s.as_bytes().to_vec());
    f.cpool.strings.len() as u32
}

fn namespace(f: &mut AbcFile, k: u8, uri: &str) -> u32 {
    let name = string(f, uri);
    if let Some(i) = f
        .cpool
        .namespaces
        .iter()
        .position(|n| n.kind == k && n.name == name)
    {
        return i as u32 + 1;
    }
    f.cpool.namespaces.push(Namespace { kind: k, name });
    f.cpool.namespaces.len() as u32
}

fn multiname(f: &mut AbcFile, m: Multiname) -> u32 {
    if let Some(i) = f.cpool.multinames.iter().position(|x| *x == m) {
        return i as u32 + 1;
    }
    f.cpool.multinames.push(m);
    f.cpool.multinames.len() as u32
}

fn qname(f: &mut AbcFile, ns: u32, name: &str) -> u32 {
    let name = string(f, name);
    multiname(
        f,
        Multiname::QName {
            attr: false,
            ns,
            name,
        },
    )
}

/// A type as the API lines write it: `*`, `void`, `pkg:Name`, `Base.<T>`.
fn type_mn(f: &mut AbcFile, t: &str) -> u32 {
    let t = t.trim();
    if t == "*" || t.is_empty() {
        return 0;
    }
    if let Some(i) = t.find(".<")
        && t.ends_with('>')
    {
        let base = type_mn(f, &t[..i]);
        let params: Vec<u32> = split_top(&t[i + 2..t.len() - 1], ',')
            .iter()
            .map(|p| type_mn(f, p))
            .collect();
        return multiname(f, Multiname::TypeName { base, params });
    }
    let (pkg, local) = t.rsplit_once(':').unwrap_or(("", t));
    let ns = namespace(f, kind::PACKAGE_NS, pkg);
    qname(f, ns, local)
}

/// Split at `sep` outside quotes, parentheses and angle brackets.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote = false;
    let mut esc = false;
    for c in s.chars() {
        if quote {
            cur.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                quote = false;
            }
            continue;
        }
        match c {
            '"' => {
                quote = true;
                cur.push(c);
            }
            '(' | '<' => {
                depth += 1;
                cur.push(c);
            }
            ')' | '>' => {
                depth -= 1;
                cur.push(c);
            }
            c if c == sep && depth == 0 => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    if !cur.is_empty() || !out.is_empty() {
        out.push(cur);
    }
    out
}

/// Undo `{:?}` string quoting.
fn unquote(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            '\'' => out.push('\''),
            'u' => {
                let rest: String = it.by_ref().take_while(|&c| c != '}').collect();
                let hex = rest.trim_start_matches('{');
                out.push(char::from_u32(u32::from_str_radix(hex, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// A default or slot value for a value of type `ty`: (index, kind).
fn value(f: &mut AbcFile, v: &str, ty: &str) -> (u32, u8) {
    match v {
        "undefined" => (0, 0),
        "null" => (kind::NULL as u32, kind::NULL),
        "true" => (kind::TRUE as u32, kind::TRUE),
        "false" => (kind::FALSE as u32, kind::FALSE),
        _ => {
            if let Some(s) = unquote(v) {
                return (string(f, &s), kind::UTF8);
            }
            if let Some(uri) = v.strip_prefix("ns:") {
                return (namespace(f, kind::NAMESPACE, uri), kind::NAMESPACE);
            }
            let num: f64 = match v {
                "NaN" => f64::NAN,
                "Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                _ => v.parse().unwrap_or(f64::NAN),
            };
            let integral = num.fract() == 0.0 && num.is_finite();
            if ty == "uint" && integral && num >= 0.0 && num <= u32::MAX as f64 {
                let n = num as u32;
                let i = f
                    .cpool
                    .uints
                    .iter()
                    .position(|&x| x == n)
                    .unwrap_or_else(|| {
                        f.cpool.uints.push(n);
                        f.cpool.uints.len() - 1
                    });
                (i as u32 + 1, kind::UINT)
            } else if (ty == "int" || ty == "*" || ty == "Object")
                && integral
                && num >= i32::MIN as f64
                && num <= i32::MAX as f64
            {
                let n = num as i32;
                let i = f
                    .cpool
                    .ints
                    .iter()
                    .position(|&x| x == n)
                    .unwrap_or_else(|| {
                        f.cpool.ints.push(n);
                        f.cpool.ints.len() - 1
                    });
                (i as u32 + 1, kind::INT)
            } else {
                let i = f
                    .cpool
                    .doubles
                    .iter()
                    .position(|x| x.to_bits() == num.to_bits())
                    .unwrap_or_else(|| {
                        f.cpool.doubles.push(num);
                        f.cpool.doubles.len() - 1
                    });
                (i as u32 + 1, kind::DOUBLE)
            }
        }
    }
}

/// A method from `(T,T=V,...):R`: a declaration (native, no body).
fn method(f: &mut AbcFile, sig: &str) -> Result<u32, String> {
    let close = sig
        .rfind("):")
        .ok_or_else(|| format!("bad signature {sig:?}"))?;
    let params_text = sig
        .strip_prefix('(')
        .ok_or_else(|| format!("bad signature {sig:?}"))?;
    let params_text = &params_text[..close - 1];
    let ret = &sig[close + 2..];
    let mut params = Vec::new();
    let mut optional = Vec::new();
    let mut flags = method_flag::NATIVE;
    for p in split_top(params_text, ',') {
        if p == "..." {
            flags |= method_flag::NEED_REST;
            continue;
        }
        match p.split_once('=') {
            Some((t, v)) => {
                params.push(type_mn(f, t));
                let v = value(f, v, t);
                optional.push(v);
            }
            None => params.push(type_mn(f, &p)),
        }
    }
    if !optional.is_empty() {
        flags |= method_flag::HAS_OPTIONAL;
    }
    let return_type = type_mn(f, ret);
    f.methods.push(MethodInfo {
        params,
        return_type,
        name: 0,
        flags,
        optional,
        param_names: Vec::new(),
    });
    Ok(f.methods.len() as u32 - 1)
}

// --------------------------------------------------------------------------- member lines

/// A member line, parsed: `[static ][final ][override ]KIND NAME...`.
struct Member<'a> {
    is_static: bool,
    attrs: u8,
    kind: &'a str,
    /// `uri::name`, `protected::name` or `name`.
    name: &'a str,
    /// `(...):R` for methods, `:T[=V]` for slots.
    rest: &'a str,
}

fn parse_member(rest: &str) -> Option<Member<'_>> {
    let mut r = rest;
    let mut is_static = false;
    let mut attrs = 0;
    if let Some(x) = r.strip_prefix("static ") {
        is_static = true;
        r = x;
    }
    if let Some(x) = r.strip_prefix("final ") {
        attrs |= trait_kind::FLAG_FINAL;
        r = x;
    }
    if let Some(x) = r.strip_prefix("override ") {
        attrs |= trait_kind::FLAG_OVERRIDE;
        r = x;
    }
    let (kind, r) = r.split_once(' ')?;
    match kind {
        "get" | "set" | "method" => {
            let p = r.find('(')?;
            Some(Member {
                is_static,
                attrs,
                kind,
                name: &r[..p],
                rest: &r[p..],
            })
        }
        "var" | "const" => {
            let head = r.split('=').next().unwrap_or(r);
            let start = head.rfind("::").map(|i| i + 2).unwrap_or(0);
            let colon = start + head[start..].find(':')?;
            Some(Member {
                is_static,
                attrs,
                kind,
                name: &r[..colon],
                rest: &r[colon..],
            })
        }
        _ => None,
    }
}

/// What identifies a member across versions of its line.
fn member_key(rest: &str) -> Option<String> {
    let m = parse_member(rest)?;
    let k = match m.kind {
        "var" | "const" => "slot",
        k => k,
    };
    Some(format!(
        "{}{k} {}",
        if m.is_static { "static " } else { "" },
        m.name
    ))
}

/// A member's name as a QName multiname. `protected` is the class's protected namespace.
fn member_qname(f: &mut AbcFile, name: &str, is_static: bool, protected_uri: &str) -> u32 {
    match name.rsplit_once("::") {
        Some(("protected", local)) => {
            let k = if is_static {
                kind::STATIC_PROTECTED_NS
            } else {
                kind::PROTECTED_NS
            };
            let ns = namespace(f, k, protected_uri);
            qname(f, ns, local)
        }
        Some((uri, local)) => {
            let ns = namespace(f, kind::NAMESPACE, uri);
            qname(f, ns, local)
        }
        None => {
            let ns = namespace(f, kind::PACKAGE_NS, "");
            qname(f, ns, name)
        }
    }
}

fn member_trait(f: &mut AbcFile, m: &Member, protected_uri: &str) -> Result<Trait, String> {
    let name = member_qname(f, m.name, m.is_static, protected_uri);
    let (tag, data) = match m.kind {
        "var" | "const" => {
            let body = m.rest.strip_prefix(':').unwrap_or(m.rest);
            let (ty, v) = match body.split_once('=') {
                Some((t, v)) => (t, Some(v)),
                None => (body, None),
            };
            let type_name = type_mn(f, ty);
            let (value_index, value_kind) = v.map(|v| value(f, v, ty)).unwrap_or((0, 0));
            let tag = if m.kind == "const" {
                trait_kind::CONST
            } else {
                trait_kind::SLOT
            };
            (
                tag,
                TraitData::Slot {
                    slot_id: 0,
                    type_name,
                    value_index,
                    value_kind,
                },
            )
        }
        k => {
            let tag = match k {
                "get" => trait_kind::GETTER,
                "set" => trait_kind::SETTER,
                _ => trait_kind::METHOD,
            };
            (
                tag,
                TraitData::Method {
                    disp_id: 0,
                    method: method(f, m.rest)?,
                },
            )
        }
    };
    Ok(Trait {
        name,
        kind: tag | m.attrs,
        data,
        metadata: Vec::new(),
    })
}

// ------------------------------------------------------------------------------- classes

fn is_head(rest: &str) -> bool {
    rest == "class"
        || rest == "interface"
        || rest.starts_with("class ")
        || rest.starts_with("interface ")
        || rest.starts_with("final ") && rest.contains("class")
        || rest.starts_with("dynamic ") && rest.contains("class")
}

fn set_header(f: &mut AbcFile, c: usize, rest: &str) {
    let interface = rest.starts_with("interface");
    let fin = rest.starts_with("final ");
    let dynamic = rest.contains("dynamic class");
    let after = |key: &str| {
        rest.split(key)
            .nth(1)
            .map(|s| s.split(' ').next().unwrap_or("").to_string())
    };
    let extends = after(" extends ");
    let implements = after(" implements ");
    let super_name = match extends {
        Some(t) => type_mn(f, &t),
        None => 0,
    };
    let interfaces: Vec<u32> = implements
        .map(|l| l.split(',').map(|t| type_mn(f, t)).collect())
        .unwrap_or_default();
    let inst = &mut f.instances[c];
    let mut flags = inst.flags & class_flag::PROTECTED_NS;
    if interface {
        flags |= class_flag::INTERFACE | class_flag::SEALED;
    } else {
        if fin {
            flags |= class_flag::FINAL;
        }
        if !dynamic {
            flags |= class_flag::SEALED;
        }
    }
    inst.flags = flags;
    inst.super_name = super_name;
    inst.interfaces = interfaces;
}

fn protected_uri(f: &AbcFile, c: usize, owner: &str) -> String {
    let inst = &f.instances[c];
    f.cpool
        .namespace(inst.protected_ns)
        .and_then(|n| f.cpool.string(n.name))
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .unwrap_or_else(|| owner.to_string())
}

/// Make class `c` (definition `owner`) match `want`.
fn reconcile_class(f: &mut AbcFile, c: usize, owner: &str, want: &[String]) -> Result<(), String> {
    let prefix = format!("{owner} ");
    let (head, new) = as3c_abc::api::class_header(f, c, owner);
    let mut want_members: Vec<&str> = Vec::new();
    for l in want {
        let rest = l.strip_prefix(&prefix).unwrap_or(l);
        if is_head(rest) {
            if *l != head {
                set_header(f, c, rest);
            }
        } else if let Some(sig) = rest.strip_prefix("new") {
            if Some(l) != new.as_ref() {
                f.instances[c].iinit = method(f, sig)?;
            }
        } else {
            want_members.push(rest);
        }
    }
    let puri = protected_uri(f, c, owner);
    for is_static in [false, true] {
        let traits = if is_static {
            f.classes[c].traits.clone()
        } else {
            f.instances[c].traits.clone()
        };
        let mut have: HashMap<String, (usize, String)> = HashMap::new();
        for (i, t) in traits.iter().enumerate() {
            if let Some(line) = as3c_abc::api::trait_api_line(f, owner, t, is_static)
                && let Some(k) = member_key(line.strip_prefix(&prefix).unwrap_or(&line))
            {
                have.insert(k, (i, line));
            }
        }
        let mut out: Vec<Option<Trait>> = traits.into_iter().map(Some).collect();
        let mut keep: HashSet<usize> = HashSet::new();
        let mut added = Vec::new();
        for rest in &want_members {
            let Some(m) = parse_member(rest) else {
                continue;
            };
            if m.is_static != is_static {
                continue;
            }
            let k = member_key(rest).unwrap_or_default();
            match have.get(&k) {
                Some((i, line)) => {
                    keep.insert(*i);
                    if line.strip_prefix(&prefix) != Some(*rest) {
                        out[*i] = Some(member_trait(f, &m, &puri)?);
                    }
                }
                None => added.push(member_trait(f, &m, &puri)?),
            }
        }
        // Members the reference does not have go (hidden names stay).
        for (i, _) in have.values() {
            if !keep.contains(i) {
                out[*i] = None;
            }
        }
        let mut traits: Vec<Trait> = out.into_iter().flatten().collect();
        traits.extend(added);
        if is_static {
            f.classes[c].traits = traits;
        } else {
            f.instances[c].traits = traits;
        }
    }
    Ok(())
}

/// A script-level function, variable or constant from its line (`owner function(...)`,
/// `owner const:T=V`).
fn definition_trait(f: &mut AbcFile, owner: &str, rest: &str) -> Result<Trait, String> {
    let (pkg, local) = owner.rsplit_once(':').unwrap_or(("", owner));
    let ns = namespace(f, kind::PACKAGE_NS, pkg);
    let name = qname(f, ns, local);
    if let Some(sig) = rest.strip_prefix("function") {
        return Ok(Trait {
            name,
            kind: trait_kind::METHOD,
            data: TraitData::Method {
                disp_id: 0,
                method: method(f, sig)?,
            },
            metadata: Vec::new(),
        });
    }
    let (what, body) = rest
        .split_once(':')
        .ok_or_else(|| format!("bad definition line {owner} {rest}"))?;
    let (ty, v) = match body.split_once('=') {
        Some((t, v)) => (t, Some(v)),
        None => (body, None),
    };
    let type_name = type_mn(f, ty);
    let (value_index, value_kind) = v.map(|v| value(f, v, ty)).unwrap_or((0, 0));
    let tag = if what == "const" {
        trait_kind::CONST
    } else {
        trait_kind::SLOT
    };
    Ok(Trait {
        name,
        kind: tag,
        data: TraitData::Slot {
            slot_id: 0,
            type_name,
            value_index,
            value_kind,
        },
        metadata: Vec::new(),
    })
}

/// `pkg:Name` of a package-internal QName.
fn internal_name(f: &AbcFile, mn: u32) -> Option<String> {
    let Some(Multiname::QName { ns, name, .. }) = f.cpool.multiname(mn) else {
        return None;
    };
    let n = f.cpool.namespace(*ns)?;
    if n.kind != kind::PACKAGE_INTERNAL_NS {
        return None;
    }
    let s = |i: u32| {
        f.cpool
            .string(i)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    };
    let (pkg, local) = (s(n.name), s(*name));
    Some(if pkg.is_empty() {
        local
    } else {
        format!("{pkg}:{local}")
    })
}

/// Make the file's definitions match the table (`want`: definition → lines for this target).
/// `ignored` definitions are left as they are. Returns the definitions it removed.
pub fn reconcile(
    f: &mut AbcFile,
    want: &BTreeMap<String, Vec<String>>,
    ignored: &dyn Fn(&str) -> bool,
) -> Result<Vec<String>, String> {
    let mut removed = Vec::new();
    for si in 0..f.scripts.len() {
        let traits = f.scripts[si].traits.clone();
        let mut out = Vec::new();
        for t in traits {
            let Some((owner, line)) = as3c_abc::api::script_trait_api(f, &t) else {
                // An internal class the table lists (the vector classes).
                if let TraitData::Class { class, .. } = t.data
                    && let Some(owner) = internal_name(f, t.name)
                    && let Some(lines) = want.get(&owner)
                {
                    reconcile_class(f, class as usize, &owner, lines)?;
                }
                out.push(t);
                continue;
            };
            if ignored(&owner) {
                out.push(t);
                continue;
            }
            let Some(lines) = want.get(&owner) else {
                removed.push(owner);
                continue;
            };
            match (t.data.clone(), line) {
                (TraitData::Class { class, .. }, _) => {
                    reconcile_class(f, class as usize, &owner, lines)?;
                    out.push(t);
                }
                (_, Some(line)) => {
                    if lines.first() != Some(&line) {
                        let rest = lines[0]
                            .strip_prefix(&format!("{owner} "))
                            .unwrap_or(&lines[0])
                            .to_string();
                        out.push(definition_trait(f, &owner, &rest)?);
                    } else {
                        out.push(t);
                    }
                }
                (_, None) => out.push(t),
            }
        }
        f.scripts[si].traits = out;
    }
    Ok(removed)
}

/// A file with one script defining `owner` as the table describes it.
pub fn create(owner: &str, lines: &[String]) -> Result<AbcFile, String> {
    let mut f = AbcFile::default();
    f.methods.push(MethodInfo {
        flags: method_flag::NATIVE,
        ..Default::default()
    });
    let init = 0;
    let prefix = format!("{owner} ");
    let head = lines
        .iter()
        .map(|l| l.strip_prefix(&prefix).unwrap_or(l))
        .find(|r| is_head(r));
    let trait_ = match head {
        Some(_) => {
            let (pkg, local) = owner.rsplit_once(':').unwrap_or(("", owner));
            let ns = namespace(&mut f, kind::PACKAGE_NS, pkg);
            let name = qname(&mut f, ns, local);
            let pns = namespace(&mut f, kind::PROTECTED_NS, owner);
            let iinit = method(&mut f, "():*")?;
            let cinit = method(&mut f, "():*")?;
            f.instances.push(Instance {
                name,
                super_name: 0,
                flags: class_flag::PROTECTED_NS,
                protected_ns: pns,
                interfaces: Vec::new(),
                iinit,
                traits: Vec::new(),
            });
            f.classes.push(Class {
                cinit,
                traits: Vec::new(),
            });
            reconcile_class(&mut f, 0, owner, lines)?;
            Trait {
                name,
                kind: trait_kind::CLASS,
                data: TraitData::Class {
                    slot_id: 0,
                    class: 0,
                },
                metadata: Vec::new(),
            }
        }
        None => {
            let rest = lines
                .first()
                .and_then(|l| l.strip_prefix(&prefix))
                .ok_or_else(|| format!("{owner}: no line"))?
                .to_string();
            definition_trait(&mut f, owner, &rest)?
        }
    };
    f.scripts.push(Script {
        init,
        traits: vec![trait_],
    });
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(f: &AbcFile) -> Vec<String> {
        as3c_abc::api::api_lines(std::slice::from_ref(f))
    }

    #[test]
    fn created_definitions_read_back() {
        let want = vec![
            "flash.a:B class extends flash.events:EventDispatcher implements flash.a:I".to_string(),
            "flash.a:B new(String=\"x\\\"y\",int=3):*".to_string(),
            "flash.a:B get n():Number".to_string(),
            "flash.a:B static const K:String=\"k\"".to_string(),
            "flash.a:B method http://adobe.com/AS3/2006/builtin::f(*=null,...):void".to_string(),
            "flash.a:B method protected::g(Number=0.5,uint=4294967295):__AS3__.vec:Vector.<int>"
                .to_string(),
        ];
        let f = create("flash.a:B", &want).unwrap();
        let bytes = as3c_abc::write(&f);
        let back = as3c_abc::read(&bytes).unwrap();
        let mut w = want.clone();
        w.sort();
        assert_eq!(lines(&back), w);
        let g = create(
            "flash.a:h",
            &["flash.a:h function(Boolean=true):Object".to_string()],
        )
        .unwrap();
        assert_eq!(lines(&g), ["flash.a:h function(Boolean=true):Object"]);
    }

    /// Player 2's API from players 1 and 3 and the sources, then player 4's from 3's.
    #[test]
    fn players_without_a_reference() {
        let api = |l: &[&str]| by_owner(l.iter().map(|s| s.to_string()).collect());
        let p1 = api(&[
            "flash.a:A class extends Object",
            "flash.a:A method f(Object):void",
            "flash.a:A method g():void",
        ]);
        let p3 = api(&[
            "flash.a:A class extends Object",
            "flash.a:A method f(flash.a:C):void",
            "flash.a:A method g(int=0):void",
            "flash.a:A method h():void",
            "flash.a:A method i():void",
            "flash.a:B final class extends Object",
            "flash.a:C class extends Object",
        ]);
        let raw = api(&[
            "flash.a:A class extends Object",
            "flash.a:A method h():*",
            "flash.a:B class extends Object",
            "__ruffle__:x function():*",
        ]);
        let mut got: Vec<String> = between(&p1, &raw, &p3).into_values().flatten().collect();
        got.sort();
        assert_eq!(
            got,
            [
                "flash.a:A class extends Object",
                "flash.a:A method f(Object):void",
                "flash.a:A method g(int=0):void",
                "flash.a:A method h():void",
                "flash.a:B final class extends Object",
            ]
        );
        let later = api(&[
            "flash.a:A class extends Object",
            "flash.a:A method h():*",
            "flash.a:A method j():void",
            "flash.a:B class extends Object",
            "flash.a:D class extends Object",
        ]);
        let got = after(&p3, &raw, &later);
        assert_eq!(got["flash.a:A"].len(), p3["flash.a:A"].len() + 1);
        assert_eq!(got["flash.a:B"], p3["flash.a:B"]);
        assert!(got.contains_key("flash.a:C") && got.contains_key("flash.a:D"));
        // AIR from its player (p1) on: its own forms and members, with the later player's.
        let air = api(&[
            "flash.a:A class extends Object",
            "flash.a:A method f(flash.a:Air):void",
            "flash.a:A method g():void",
            "flash.a:Air class extends Object",
        ]);
        let got = join(p3.clone(), &air, &p1);
        assert!(got["flash.a:A"].contains(&"flash.a:A method f(flash.a:Air):void".to_string()));
        assert!(got["flash.a:A"].contains(&"flash.a:A method g(int=0):void".to_string()));
        assert_eq!(got["flash.a:A"].len(), p3["flash.a:A"].len());
        assert!(got.contains_key("flash.a:Air") && got.contains_key("flash.a:B"));
    }

    #[test]
    fn reconcile_rewrites_members() {
        let mut f = create(
            "p:C",
            &[
                "p:C class extends Object".into(),
                "p:C new():*".into(),
                "p:C var x:Number".into(),
                "p:C method m():void".into(),
            ],
        )
        .unwrap();
        let mut want = BTreeMap::new();
        want.insert(
            "p:C".to_string(),
            vec![
                "p:C final class extends Object".into(),
                "p:C new(int):*".into(),
                "p:C get x():Number".into(),
                "p:C set x(Number):void".into(),
            ],
        );
        let removed = reconcile(&mut f, &want, &|_| false).unwrap();
        assert!(removed.is_empty());
        let mut w = want["p:C"].clone();
        w.sort();
        assert_eq!(lines(&f), w);
    }
}
