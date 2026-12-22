//! Using reference `playerglobal.swc` files (legacy 5.5 ones, kept outside the repository): which
//! names exist in which player version decides the version tags ([`tag_table`]), and [`compare`]
//! lists how our API differs from theirs. Only names and signatures are read; nothing of the
//! reference SWCs goes into ours.

use crate::source::{self, Edit, Key, TagTable};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The 11.x ByteArray implements two internal interfaces that only extend the public ones: code
/// can name just those, and our SWCs have no internal ones.
fn public_interfaces(lines: Vec<String>) -> Vec<String> {
    (lines.into_iter())
        .map(|l| {
            l.replace(
                " implements IDataInput2,IDataOutput2",
                " implements flash.utils:IDataInput,flash.utils:IDataOutput",
            )
        })
        .collect()
}

/// The API lines of a SWC (`as3c_abc::api`).
pub fn api_lines(swc: &[u8]) -> Result<Vec<String>, String> {
    let swc = as3c::swc::read_swc(swc).map_err(|e| e.0)?;
    let mut files = Vec::new();
    for lib in &swc.libraries {
        for b in &lib.abc {
            files.push(as3c_abc::read(&b.abc).map_err(|e| e.to_string())?);
        }
    }
    Ok(public_interfaces(as3c_abc::api::api_lines(&files)))
}

/// The internal classes behind `Vector.<int>`, `Vector.<uint>`, `Vector.<Number>` and other
/// vectors: their signatures matter to the compiler, so the signature table has them too.
pub const VECTOR_CLASSES: [&str; 4] = [
    "__AS3__.vec:Vector$double",
    "__AS3__.vec:Vector$int",
    "__AS3__.vec:Vector$object",
    "__AS3__.vec:Vector$uint",
];

/// [`api_lines`] plus the [`VECTOR_CLASSES`]' header, constructor and non-private members.
pub fn api_lines_with_vectors(swc: &[u8]) -> Result<Vec<String>, String> {
    let swc = as3c::swc::read_swc(swc).map_err(|e| e.0)?;
    let mut files = Vec::new();
    for lib in &swc.libraries {
        for b in &lib.abc {
            files.push(as3c_abc::read(&b.abc).map_err(|e| e.to_string())?);
        }
    }
    let mut lines = public_interfaces(as3c_abc::api::api_lines(&files));
    for l in as3c_abc::api::api_lines_with(&files, true) {
        let Some((owner, rest)) = l.split_once(' ') else {
            continue;
        };
        if VECTOR_CLASSES.contains(&owner)
            && !rest.contains("private::")
            && !rest.contains("internal::")
        {
            lines.push(l);
        }
    }
    lines.sort();
    lines.dedup();
    Ok(lines)
}

/// Legacy 5.5's internal names, left out of comparisons. (Object's protected statics are not: a
/// class's protected namespace goes into the namespace sets of code that extends it.)
pub fn ignored(line: &str) -> bool {
    line.starts_with("avmplus:")
        // A build tool's leftover in the 11.x ones.
        || line.split(' ').next().is_some_and(|o| o.ends_with("_flash_display_Sprite"))
        || line.starts_with("bugzilla ")
        || line.starts_with("watson ")
        || (line.starts_with("__AS3__.vec:Vector$")
            && !VECTOR_CLASSES
                .iter()
                .any(|v| line.starts_with(&format!("{v} "))))
}

/// The definitions and member keys of one version's API lines.
#[derive(Default, Debug)]
pub struct Names {
    pub owners: HashSet<String>,
    pub members: HashSet<Key>,
}

const URI_NS: [(&str, &str); 2] = [
    ("http://adobe.com/AS3/2006/builtin::", "AS3::"),
    (
        "http://www.adobe.com/2006/actionscript/flash/proxy::",
        "flash_proxy::",
    ),
];

pub fn names(lines: &[String]) -> Names {
    let mut n = Names::default();
    for l in lines {
        let Some((owner, rest)) = l.split_once(' ') else {
            continue;
        };
        n.owners.insert(owner.to_string());
        let (st, rest) = match rest.strip_prefix("static ") {
            Some(r) => ("static ", r),
            None => ("", rest),
        };
        let rest = rest
            .trim_start_matches("final ")
            .trim_start_matches("override ");
        let Some((kind, name)) = rest.split_once(' ') else {
            continue;
        };
        if !matches!(
            kind,
            "get" | "set" | "method" | "var" | "const" | "function"
        ) {
            continue;
        }
        let (prefix, local) = match name.rsplit_once("::") {
            Some((p, l)) => (format!("{p}::"), l),
            None => (String::new(), name),
        };
        let local = local.split(['(', ':']).next().unwrap_or(local);
        let prefix = URI_NS
            .iter()
            .find(|(u, _)| *u == prefix)
            .map(|(_, s)| s.to_string())
            .unwrap_or(prefix);
        n.members.insert(Key {
            owner: owner.to_string(),
            member: format!("{st}{prefix}{local}"),
        });
    }
    n
}

/// Every target a tag puts a definition in (AIR included).
fn targets_of(api: Option<u32>) -> Vec<&'static str> {
    crate::Target::REFERENCED
        .into_iter()
        .filter(|t| t.has_api(api.unwrap_or(660)))
        .map(crate::Target::folder)
        .collect()
}

/// Legacy 5.5 SWF Player versions, oldest first (SWF Lite 4 is not used for tags).
pub const VERSIONS: [&str; 3] = ["FP9", "FP10", "FP10.2"];

/// The version tag for something first in `first`: none for FP9, 662 (10.0; legacy 5.5's FP10 is 10
/// and 10.1) for FP10, 670 for FP10.2, `absent` when no version has it.
fn tag_for(first: Option<&str>, absent: u32) -> Option<u32> {
    match first {
        Some("FP9") => None,
        Some("FP10") => Some(662),
        Some("FP10.2") => Some(670),
        _ => Some(absent),
    }
}

/// The players after legacy 5.5's a reference may be there for, oldest first, with their API
/// version.
pub const LATER: [(&str, u32); 4] = [
    ("FP10.3", 672),
    ("FP11.5", 684),
    ("FP11.6", 686),
    ("FP11.7", 688),
];
/// The tag of what no player has (Ruffle's own, or not found in any reference).
const NEVER: u32 = 760;
/// The tags of definitions AIR 2.5 or AIR 2.6 has and players got later, from 11.0 on.
const AIR2_5_AND_11: u32 = 750;
const AIR2_6_AND_11: u32 = 751;

/// The tag of a declaration no legacy 5.5 player has, corrected by the later players' references:
/// `tag` as it stands (`own`: Ruffle's), or the nearest version the references allow.
fn later_tag(tag: u32, own: bool, key: &Key, refs: &HashMap<&str, Names>) -> u32 {
    let air = crate::Target::Air2_6.has_api(tag) && !crate::Target::Fp10_2.has_api(tag);
    if air && key.member.is_empty() {
        let later = (LATER.iter().filter(|(_, api)| *api > 672))
            .any(|(v, _)| refs.get(v).is_some_and(|n| n.owners.contains(&key.owner)));
        return match (later, crate::Target::Air2_5.has_api(tag)) {
            (false, _) => tag,
            (true, true) => AIR2_5_AND_11,
            (true, false) => AIR2_6_AND_11,
        };
    }
    let mut before = 670;
    let mut any = false;
    for (v, api) in LATER {
        let Some(n) = refs.get(v) else { continue };
        any = true;
        let has = if key.member.is_empty() {
            n.owners.contains(&key.owner)
        } else {
            n.members.contains(key)
        };
        if has {
            return if tag > before && tag <= api && tag.is_multiple_of(2) {
                tag
            } else if tag <= before && before != 670 {
                before + 2
            } else {
                api
            };
        }
        before = api;
    }
    if !any || tag > before || !tag.is_multiple_of(2) || tag < 672 {
        tag
    } else if own {
        before + 2
    } else {
        NEVER
    }
}

/// Statistics of [`tag_table`].
#[derive(Debug, Default)]
pub struct TagStats {
    pub definitions: usize,
    pub members: usize,
    /// Changed from Ruffle's own tag.
    pub retagged: usize,
}

/// The tag table that puts each declaration of the (edited) sources in the versions the references
/// have it in. `refs` maps FP9 / FP10 / FP10.2 to their SWCs' API names. Ruffle's own tags are kept
/// where they agree. Definitions no version has get 661 (AIR) when Ruffle tags them for an legacy
/// 5.5 player or not at all; members of a definition the references have but not the member get 674
/// (SWF Player 11).
pub fn tag_table(
    files: &[(String, String)],
    edits: &[Edit],
    refs: &HashMap<&str, Names>,
) -> Result<(TagTable, TagStats), String> {
    let mut table = TagTable::default();
    let mut stats = TagStats::default();
    let all_owners: HashSet<&String> = VERSIONS
        .iter()
        .flat_map(|v| refs[v].owners.iter())
        .collect();
    for (rel, text) in files {
        if rel.starts_with("__ruffle__") {
            continue;
        }
        let text = source::apply_edits(rel, text, edits)?;
        for d in source::declarations(&text) {
            let current = d.tag.map(|t| t.2);
            let owner_in: Vec<&str> = VERSIONS
                .iter()
                .copied()
                .filter(|v| refs[v].owners.contains(&d.key.owner))
                .collect();
            // `trace`, which edits.txt puts in a flash.utils file: every version has it.
            if d.key == Key::def("flash.utils:trace") {
                continue;
            }
            let want = if d.key.member.is_empty() {
                if !all_owners.contains(&d.key.owner) {
                    // Not in an SWF Player SWC: AIR's (661 from AIR 2.5, 671 from 2.6), or out of
                    // every legacy 5.5 target (674, SWF Player 11).
                    let air =
                        |v: &str| refs.get(v).is_some_and(|n| n.owners.contains(&d.key.owner));
                    if air("AIR2.5") {
                        Some(661)
                    } else if air("AIR2.6") {
                        Some(671)
                    } else {
                        Some(674)
                    }
                } else {
                    tag_for(owner_in.first().copied(), 661)
                }
            } else {
                let Some(&first) = owner_in.first() else {
                    // A later player's definition: its members that came after it.
                    let Some(n) = current else { continue };
                    let n = later_tag(n, true, &d.key, refs);
                    if Some(n) != current {
                        stats.members += 1;
                        stats.retagged += 1;
                        table.tags.insert(d.key, Some(n));
                    }
                    continue;
                };
                let has: Vec<&str> = VERSIONS
                    .iter()
                    .copied()
                    .filter(|v| refs[v].members.contains(&d.key))
                    .collect();
                // What the tag must give within the definition's versions.
                let in_cls: Vec<&str> = source::tag_targets(current)
                    .iter()
                    .copied()
                    .filter(|v| owner_in.contains(v))
                    .collect();
                if in_cls == has {
                    if !has.is_empty() {
                        continue;
                    }
                    current
                } else if has.first() == Some(&first) {
                    None
                } else {
                    tag_for(has.first().copied(), 674)
                }
            };
            let want = if d.key.member.is_empty() && targets_of(want) == targets_of(current) {
                current
            } else {
                want
            };
            let want = match want {
                Some(n) if n > 670 || owner_in.is_empty() => {
                    Some(later_tag(n, current == want, &d.key, refs))
                }
                w => w,
            };
            if want == current {
                continue;
            }
            if current.is_some() {
                stats.retagged += 1;
            }
            if d.key.member.is_empty() {
                stats.definitions += 1;
            } else {
                stats.members += 1;
            }
            table.tags.insert(d.key, want);
        }
    }
    Ok((table, stats))
}

/// How two API listings differ: per definition, the lines only `theirs` has (`-`) and only
/// `ours` has (`+`).
pub fn compare(theirs: &[String], ours: &[String]) -> BTreeMap<String, Vec<String>> {
    let a: HashSet<&String> = theirs.iter().filter(|l| !ignored(l)).collect();
    let o: HashSet<&String> = ours.iter().filter(|l| !ignored(l)).collect();
    let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut minus: Vec<&&String> = a.difference(&o).collect();
    minus.sort();
    for l in minus {
        by.entry(l.split(' ').next().unwrap_or("").to_string())
            .or_default()
            .push(format!("- {l}"));
    }
    let mut plus: Vec<&&String> = o.difference(&a).collect();
    plus.sort();
    for l in plus {
        by.entry(l.split(' ').next().unwrap_or("").to_string())
            .or_default()
            .push(format!("+ {l}"));
    }
    by
}

/// The catalog dependencies of a reference SWC's scripts: (script, definition, type), in
/// catalog order. Our scripts of the same name take them (`deps.tsv`), so the compiler loads
/// the same library scripts as with the reference.
pub fn catalog_deps(swc: &[u8]) -> Result<Vec<(String, String, String)>, String> {
    let swc = as3c::swc::read_swc(swc).map_err(|e| e.0)?;
    let mut out = Vec::new();
    for c in &swc.catalog.components {
        out.push((
            crate::build::COMPONENTS_SCRIPT.to_string(),
            c.clone(),
            "c".to_string(),
        ));
    }
    for lib in &swc.catalog.libraries {
        for sc in &lib.scripts {
            for d in &sc.defs {
                out.push((sc.name.clone(), d.clone(), "d".to_string()));
            }
            for (d, t) in &sc.deps {
                out.push((sc.name.clone(), d.clone(), t.clone()));
            }
        }
    }
    Ok(out)
}
