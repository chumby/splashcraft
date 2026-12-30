//! A SWC that knows the module it was made from, so that publishing can convert the module
//! again when it has changed; and what goes with one: a class's name, an example.

use crate::{Converted, Error, convert};
use std::collections::BTreeMap;

/// The file in the SWC, not named in its catalog: compilers pass it over.
const FILE: &str = "splashcraft-wasm.txt";

/// What a SWC was made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The class, with its package.
    pub class: String,
    /// The module's file, relative to the SWC's folder where it can be; with `/`.
    pub path: String,
    hash: u64,
}

/// FNV-1a: only to see that a file has changed.
fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| {
        (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3)
    })
}

impl Converted {
    /// The SWC, with a note of the module it is from: `wasm`, the file `path` (from the SWC's
    /// folder).
    pub fn swc_from(&self, wasm: &[u8], class: &str, path: &str) -> Vec<u8> {
        let Ok(a) = ide_xfl::zip::read(&self.swc) else {
            return self.swc.clone();
        };
        let mut order = Vec::new();
        let mut files = BTreeMap::new();
        for e in a.entries {
            order.push(e.name.clone());
            files.insert(e.name, e.data);
        }
        order.push(FILE.to_owned());
        let note = format!("{class}\n{path}\n{:016x}\n", hash(wasm));
        files.insert(FILE.to_owned(), note.into_bytes());
        ide_xfl::zip::write(
            &order,
            &files,
            ide_xfl::zip::DosTime::new(2026, 1, 1, 0, 0, 0),
        )
    }
}

/// The module a SWC was made from, if it is one of [`Converted::swc_from`]'s.
pub fn source_of(swc: &[u8]) -> Option<Source> {
    // Most SWCs aren't: seen without unpacking them, names being stored as they are.
    let name = FILE.as_bytes();
    if !swc.windows(name.len()).any(|w| w == name) {
        return None;
    }
    let a = ide_xfl::zip::read(swc).ok()?;
    let e = a.entries.into_iter().find(|e| e.name == FILE)?;
    let text = String::from_utf8(e.data).ok()?;
    let mut lines = text.lines();
    Some(Source {
        class: lines.next()?.to_owned(),
        path: lines.next()?.to_owned(),
        hash: u64::from_str_radix(lines.next()?, 16).ok()?,
    })
}

impl Source {
    /// The SWC of `wasm`, the module's file as it is now; `None` when that hasn't changed.
    pub fn again(&self, wasm: &[u8]) -> Option<Result<Vec<u8>, Error>> {
        (hash(wasm) != self.hash)
            .then(|| convert(wasm, &self.class).map(|c| c.swc_from(wasm, &self.class, &self.path)))
    }
}

/// A class name for a module's file name (without its extension): `my-lib` is `My_lib`.
pub fn class_name(stem: &str) -> String {
    let name = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let mut s: String = stem.chars().map(name).collect();
    if !s.starts_with(|c: char| c.is_ascii_alphabetic()) {
        s.insert(0, 'W');
    }
    s[..1].make_ascii_uppercase();
    s
}

/// ActionScript that uses the class, to start from: its functions are named in comments.
pub fn example(class: &str, c: &Converted) -> String {
    let (package, name) = class.rsplit_once('.').unwrap_or(("", class));
    let mut var = name.to_owned();
    var[..1].make_ascii_lowercase();
    if var == name {
        var.push('1');
    }
    let mut s = String::new();
    if !package.is_empty() {
        s += &format!("import {class};\n\n");
    }
    // The functions it needs, by module.
    let mut needs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for i in &c.imports {
        let (module, name) = i.split_once('.').unwrap_or(("", i));
        needs.entry(module).or_default().push(name);
    }
    if needs.is_empty() {
        s += &format!("var {var}:{name} = new {name}();\n");
    } else {
        s += &format!("var {var}:{name} = new {name}({{\n");
        let n = needs.len();
        for (k, (module, names)) in needs.iter().enumerate() {
            s += &format!("  {}: {{\n", key(module));
            let f: Vec<_> = (names.iter())
                .map(|n| {
                    format!(
                        "    {}: function(...args):* {{ trace(\"{n}\", args); return 0; }}",
                        key(n)
                    )
                })
                .collect();
            s += &f.join(",\n");
            s += if k + 1 < n { "\n  },\n" } else { "\n  }\n" };
        }
        s += "});\n";
    }
    let has = |f: &str| {
        (c.api.iter()).any(|a| {
            a.strip_prefix("function ")
                .and_then(|a| a.split('(').next())
                == Some(f)
        })
    };
    if c.wasi && has("_start") {
        s += &format!("trace(\"exit code\", {var}.wasi.run());\n");
        return s;
    }
    if has("_initialize") {
        s += &format!("{var}._initialize();\n");
    }
    for a in &c.api {
        if let Some(f) = a.strip_prefix("function ")
            && !f.starts_with("_initialize(")
        {
            s += &format!("// {var}.{f}\n");
        }
    }
    s
}

/// A name as an object literal's key.
fn key(name: &str) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    if !name.is_empty() && name.chars().all(word) && !name.starts_with(|c: char| c.is_ascii_digit())
    {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    }
}
