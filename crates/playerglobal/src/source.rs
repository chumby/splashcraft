//! The source pipeline: Ruffle's file as copied into `as3/`, then SplashCraft's edits
//! (`edits.txt`), then the version tags of `api-tags.tsv`, then the target's line directives,
//! then `CONFIG::API_n` for every `[API("n")]`.

use crate::Target;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

// ------------------------------------------------------------------------------------ edits

/// One edit of `edits.txt`.
#[derive(Clone, Debug)]
pub struct Edit {
    pub file: String,
    pub old: String,
    pub new: String,
    /// Line of the `@` in edits.txt.
    pub line: usize,
}

/// Parse `edits.txt`.
pub fn parse_edits(text: &str) -> Result<Vec<Edit>, String> {
    let mut out = Vec::new();
    let mut lines = text.split_inclusive('\n').enumerate().peekable();
    while let Some((n, l)) = lines.next() {
        let t = l.trim_end_matches(['\n', '\r']);
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let Some(file) = t.strip_prefix("@ ") else {
            return Err(format!("edits.txt:{}: expected `@ FILE`", n + 1));
        };
        let at = n + 1;
        match lines.next() {
            Some((_, l)) if l.trim_end() == "<<<" => {}
            _ => return Err(format!("edits.txt:{at}: expected `<<<` after `@`")),
        }
        let (mut old, mut new) = (String::new(), String::new());
        let mut in_new = false;
        let mut closed = false;
        for (_, l) in lines.by_ref() {
            match l.trim_end_matches(['\n', '\r']) {
                "---" if !in_new => in_new = true,
                ">>>" if in_new => {
                    closed = true;
                    break;
                }
                _ => {
                    let line = if l.ends_with('\n') {
                        l.to_string()
                    } else {
                        format!("{l}\n")
                    };
                    if in_new {
                        new.push_str(&line)
                    } else {
                        old.push_str(&line)
                    }
                }
            }
        }
        if !closed {
            return Err(format!(
                "edits.txt:{at}: edit not closed with `---` and `>>>`"
            ));
        }
        out.push(Edit {
            file: file.trim().to_string(),
            old,
            new,
            line: at,
        });
    }
    Ok(out)
}

/// Apply the edits of `file`. Each old text must occur exactly once.
pub fn apply_edits(file: &str, text: &str, edits: &[Edit]) -> Result<String, String> {
    let mut t = text.replace("\r\n", "\n");
    for e in edits.iter().filter(|e| e.file == file) {
        let n = t.matches(&e.old).count();
        if n != 1 {
            return Err(format!(
                "edits.txt:{}: the old text occurs {n} times in {file} (expected once)",
                e.line
            ));
        }
        t = t.replacen(&e.old, &e.new, 1);
    }
    Ok(t)
}

// ------------------------------------------------------------------------- line directives

/// Apply the `//#if` / `//#else` / `//#endif` line directives for `target`; lines left out
/// become blank, so line numbers stay.
pub fn preprocess(text: &str, target: Target) -> Result<String, String> {
    if !text.contains("//#") {
        return Ok(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut stack: Vec<bool> = Vec::new();
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let d = line.trim();
        let off = stack.iter().any(|&on| !on);
        if let Some(cond) = d.strip_prefix("//#if ") {
            let mut on = false;
            for name in cond.split('|').map(str::trim) {
                if !Target::ALL.iter().any(|t| t.folder() == name) {
                    return Err(format!("line {}: unknown target {name:?}", n + 1));
                }
                on |= name == target.folder();
            }
            stack.push(on);
        } else if d == "//#else" {
            let Some(top) = stack.last_mut() else {
                return Err(format!("line {}: #else without #if", n + 1));
            };
            *top = !*top;
        } else if d == "//#endif" {
            if stack.pop().is_none() {
                return Err(format!("line {}: #endif without #if", n + 1));
            }
        } else if !off {
            out.push_str(line);
            continue;
        }
        if line.ends_with('\n') {
            out.push('\n');
        }
    }
    if !stack.is_empty() {
        return Err("#if without #endif".into());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------- CONFIG tags

/// Give each definition marked `[API("n")]` the attribute `CONFIG::API_n` (after its metadata,
/// before its other attributes). Tags in line comments are skipped.
pub fn config_attributes(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len() + 256);
    let mut last = 0;
    let mut i = 0;
    while let Some(k) = text[i..].find("[API(\"") {
        let start = i + k;
        let line_start = text[..start].rfind('\n').map(|n| n + 1).unwrap_or(0);
        if text[line_start..start].contains("//") {
            i = start + 6;
            continue;
        }
        let num_start = start + 6;
        let Some(q) = text[num_start..].find('"') else {
            break;
        };
        let num = &text[num_start..num_start + q];
        let Some(close) = text[num_start + q..].find(']') else {
            break;
        };
        let mut j = num_start + q + close + 1;
        loop {
            while j < b.len() && (b[j] as char).is_whitespace() {
                j += 1;
            }
            if text[j..].starts_with("//") {
                j += text[j..].find('\n').unwrap_or(b.len() - j);
            } else if text[j..].starts_with("/*") {
                j += text[j..].find("*/").map(|e| e + 2).unwrap_or(b.len() - j);
            } else if j < b.len() && b[j] == b'[' {
                j = skip_metadata(b, j);
            } else {
                break;
            }
        }
        out.push_str(&text[last..j]);
        out.push_str(&format!("CONFIG::API_{num} "));
        last = j;
        i = j;
    }
    out.push_str(&text[last..]);
    out
}

fn skip_metadata(b: &[u8], mut j: usize) -> usize {
    let mut depth = 0;
    let mut quote = None;
    while j < b.len() {
        let c = b[j];
        match quote {
            Some(q) => {
                if c == b'\\' {
                    j += 1;
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                b'"' | b'\'' => quote = Some(c),
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return j + 1;
                    }
                }
                _ => {}
            },
        }
        j += 1;
    }
    j
}

// -------------------------------------------------------------------- declaration scanner

/// A public definition or member declaration found in a source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decl {
    pub key: Key,
    /// Byte offset of the declaration's first line.
    pub line_start: usize,
    pub indent: String,
    /// Its `[API("n")]` line right above (metadata and comments in between allowed):
    /// (start, end) of that line and n.
    pub tag: Option<(usize, usize, u32)>,
}

/// What a version tag is about: a definition (`member` empty) or one of its members.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    /// `pkg:Name` (`Name` at the top level).
    pub owner: String,
    /// `[static ]name`, with `protected::`, `AS3::` or `flash_proxy::` before the name when it
    /// is in that namespace; empty for the definition itself.
    pub member: String,
}

impl Key {
    pub fn def(owner: &str) -> Key {
        Key {
            owner: owner.into(),
            member: String::new(),
        }
    }
}

static PACKAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"package\s*([\w.]*)\s*\{").unwrap());
static CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^([ \t]*)public\s+(?:final\s+|dynamic\s+)*(?:class|interface)\s+([\w$]+)")
        .unwrap()
});
/// Any class or interface, whatever its attributes.
static ANY_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*(?:(?:public|internal|final|dynamic)\s+)*(?:class|interface)\s+[\w$]+")
        .unwrap()
});
static MEMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^([ \t]*)((?:(?:override|final|static|native|public|protected|AS3|flash_proxy)\s+)+)(?:function\s+(?:(?:get|set)\s+)?([\w$]+)|var\s+([\w$]+)|const\s+([\w$]+)|namespace\s+([\w$]+))",
    )
    .unwrap()
});
static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*\[API\("(\d+)"\)\]\s*(?://.*)?$"#).unwrap());

/// The `[API]` line above `line_start`, skipping other metadata and comment lines.
fn tag_above(text: &str, line_start: usize) -> Option<(usize, usize, u32)> {
    let mut end = line_start;
    while end > 0 {
        let start = text[..end - 1].rfind('\n').map(|n| n + 1).unwrap_or(0);
        let line = &text[start..end];
        let s = line.trim();
        if let Some(c) = TAG.captures(line) {
            return Some((start, end, c[1].parse().ok()?));
        }
        if !(s.starts_with('[') && s.ends_with(']')) && !s.starts_with("//") {
            return None;
        }
        end = start;
    }
    None
}

/// The public definitions and members declared in a file: its class or interface and the
/// members after it, or, in a file without one, its package-level definitions.
pub fn declarations(text: &str) -> Vec<Decl> {
    let mut out = Vec::new();
    let Some(pk) = PACKAGE.captures(text) else {
        return out;
    };
    let pkg = pk[1].to_string();
    let qualify = |name: &str| {
        if pkg.is_empty() {
            name.to_string()
        } else {
            format!("{pkg}:{name}")
        }
    };
    if let Some(c) = CLASS.captures(text) {
        let m = c.get(0).unwrap();
        let cls = c[2].to_string();
        let owner = qualify(&cls);
        out.push(Decl {
            key: Key::def(&owner),
            line_start: m.start(),
            indent: c[1].to_string(),
            tag: tag_above(text, m.start()),
        });
        for mc in MEMBER.captures_iter(&text[m.end()..]) {
            let mm = mc.get(0).unwrap();
            let start = m.end() + mm.start();
            let attrs: Vec<&str> = mc[2].split_whitespace().collect();
            if !attrs
                .iter()
                .any(|a| matches!(*a, "public" | "protected" | "AS3" | "flash_proxy"))
            {
                continue;
            }
            let Some(name) = mc
                .get(3)
                .or(mc.get(4))
                .or(mc.get(5))
                .or(mc.get(6))
                .map(|g| g.as_str())
            else {
                continue;
            };
            if name == cls {
                continue;
            }
            let ns = if attrs.contains(&"protected") {
                "protected::"
            } else if attrs.contains(&"AS3") {
                "AS3::"
            } else if attrs.contains(&"flash_proxy") {
                "flash_proxy::"
            } else {
                ""
            };
            let st = if attrs.contains(&"static") {
                "static "
            } else {
                ""
            };
            out.push(Decl {
                key: Key {
                    owner: owner.clone(),
                    member: format!("{st}{ns}{name}"),
                },
                line_start: start,
                indent: mc[1].to_string(),
                tag: tag_above(text, start),
            });
        }
    } else if !ANY_CLASS.is_match(text) {
        // A file of package-level definitions (a file with an internal class has none).
        for mc in MEMBER.captures_iter(text) {
            let mm = mc.get(0).unwrap();
            let attrs: Vec<&str> = mc[2].split_whitespace().collect();
            if !attrs.contains(&"public") {
                continue;
            }
            let Some(name) = mc
                .get(3)
                .or(mc.get(4))
                .or(mc.get(5))
                .or(mc.get(6))
                .map(|g| g.as_str())
            else {
                continue;
            };
            out.push(Decl {
                key: Key::def(&qualify(name)),
                line_start: mm.start(),
                indent: mc[1].to_string(),
                tag: tag_above(text, mm.start()),
            });
        }
    }
    out
}

// ------------------------------------------------------------------------------ tag table

/// `api-tags.tsv`: the version tag each listed declaration gets (`None`: no tag, every version).
#[derive(Clone, Debug, Default)]
pub struct TagTable {
    pub tags: BTreeMap<Key, Option<u32>>,
}

impl TagTable {
    /// Parse lines `OWNER<TAB>MEMBER<TAB>API` (API `-` for none; `#` comments).
    pub fn parse(text: &str) -> Result<TagTable, String> {
        let mut tags = BTreeMap::new();
        for (n, l) in text.lines().enumerate() {
            if l.trim().is_empty() || l.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() != 3 {
                return Err(format!(
                    "api-tags.tsv:{}: expected 3 tab-separated fields",
                    n + 1
                ));
            }
            let api = if f[2] == "-" {
                None
            } else {
                Some(
                    f[2].parse()
                        .map_err(|_| format!("api-tags.tsv:{}: bad version {:?}", n + 1, f[2]))?,
                )
            };
            tags.insert(
                Key {
                    owner: f[0].into(),
                    member: f[1].into(),
                },
                api,
            );
        }
        Ok(TagTable { tags })
    }

    /// The table as `api-tags.tsv` text, after `header` (comment lines).
    pub fn to_tsv(&self, header: &str) -> String {
        let mut s = String::from(header);
        for (k, v) in &self.tags {
            let v = v.map(|n| n.to_string()).unwrap_or_else(|| "-".into());
            s.push_str(&format!("{}\t{}\t{}\n", k.owner, k.member, v));
        }
        s
    }

    /// Give the file's declarations their tags from the table. Returns the text and the keys
    /// used.
    pub fn apply(&self, text: &str) -> (String, HashSet<Key>) {
        let mut used = HashSet::new();
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        let mut seen: HashMap<Key, ()> = HashMap::new();
        for d in declarations(text) {
            let Some(want) = self.tags.get(&d.key) else {
                continue;
            };
            used.insert(d.key.clone());
            seen.insert(d.key.clone(), ());
            // Line numbers stay: a tag goes on the declaration's line, a removed tag line
            // stays as a blank line.
            if let Some((s, e, _)) = d.tag {
                edits.push((s, e, "\n".into()));
            }
            if let Some(n) = want {
                let at = d.line_start + d.indent.len();
                edits.push((at, at, format!("[API(\"{n}\")] ")));
            }
        }
        edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        let mut t = text.to_string();
        for (s, e, r) in edits {
            t.replace_range(s..e, &r);
        }
        (t, used)
    }
}

/// Ruffle's API version numbers that legacy 5.5 SWF Player targets have: which of FP9, FP10 (10 and
/// 10.1) and FP10.2 a tag puts a definition in.
pub fn tag_targets(api: Option<u32>) -> &'static [&'static str] {
    match api {
        None | Some(..=660) => &["FP9", "FP10", "FP10.2"],
        Some(662 | 665 | 667) => &["FP10", "FP10.2"],
        Some(670) => &["FP10.2"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_parse_and_apply() {
        let e = parse_edits("# c\n@ a.as\n<<<\nfoo\n---\nbar\nbaz\n>>>\n").unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(
            apply_edits("a.as", "x\nfoo\ny\n", &e).unwrap(),
            "x\nbar\nbaz\ny\n"
        );
        assert!(apply_edits("a.as", "x\n", &e).is_err());
    }

    #[test]
    fn line_directives() {
        let src = "a\n//#if FP9|Fl40\nb\n//#else\nc\n//#endif\nd\n";
        assert_eq!(preprocess(src, Target::Fp9).unwrap(), "a\n\nb\n\n\n\nd\n");
        assert_eq!(
            preprocess(src, Target::Fp10_2).unwrap(),
            "a\n\n\n\nc\n\nd\n"
        );
        assert!(preprocess("//#if FP11\n//#endif\n", Target::Fp9).is_err());
    }

    #[test]
    fn config_after_metadata() {
        let src = "[API(\"667\")]\n        [Ruffle(X)]\n        public function f():void {}";
        assert_eq!(
            config_attributes(src),
            "[API(\"667\")]\n        [Ruffle(X)]\n        CONFIG::API_667 public function f():void {}"
        );
        let src = "// it should be [API(\"661\")]\nvar x;";
        assert_eq!(config_attributes(src), src);
    }

    #[test]
    fn tags_applied() {
        let src = "package flash.a {\n    public class B {\n        [API(\"667\")]\n        public static const X:String = \"x\";\n        AS3 function f():void {}\n    }\n}\n";
        let mut t = TagTable::default();
        t.tags.insert(Key::def("flash.a:B"), Some(662));
        t.tags.insert(
            Key {
                owner: "flash.a:B".into(),
                member: "static X".into(),
            },
            None,
        );
        t.tags.insert(
            Key {
                owner: "flash.a:B".into(),
                member: "AS3::f".into(),
            },
            Some(674),
        );
        let (out, used) = t.apply(src);
        assert_eq!(used.len(), 3);
        assert_eq!(
            out,
            "package flash.a {\n    [API(\"662\")] public class B {\n\n        public static const X:String = \"x\";\n        [API(\"674\")] AS3 function f():void {}\n    }\n}\n"
        );
    }
}
