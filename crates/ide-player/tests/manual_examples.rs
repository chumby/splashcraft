//! The manuals' examples (`manuals/`) compile, and say what the page says they do.
//!
//! A page's code blocks are marked after the fence, as `manuals/README.md` tells:
//!
//! - ```` ```as ````: a frame's script, ActionScript 2.0 for SWF 8, that has to compile;
//!   `as?v=6` for another version, `as?as1` for ActionScript 1.0, `as?button` and `as?clip`
//!   for an instance's script. More than one: `as?as1&v=5`.
//! - ```` ```as?file=shapes/Circle.as ````: a class file, there for the rest of the page.
//! - ```` ```as?include&file=tools.as ````: a file for `#include`.
//! - ```` ```as?error ````: must not compile; an output block after it has the first message.
//! - ```` ```as?part ````: only shown.
//! - ```` ```text?output ````: what the block before it traces in the player.
//!
//! ActionScript 3.0 is `as3`, with the same marks where they make sense, and:
//!
//! - ```` ```as3?file=Main.as ```` with an output block: played as the document class.
//! - ```` ```as3?loose ````: strict mode off; `as3?warning`: compiles, the output block has the
//!   first warning. Messages have their numbers in front (`1067: Implicit…`).
//!
//! `avm1` is a listing of bytecode, assembled and played: whole (`.doaction … .end`), or only the
//! actions of frame 1. `avm1?v=6`, `avm1?error` and `avm1?part` are as above.
//!
//! `avm2` is the same for the other machine: whole (`.abc … .endabc`), or only the instructions
//! of a script's start, whose global object is on the scope stack.
//!
//! `MANUAL_PAGES=folder` checks other pages (to try something out).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn pages(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            pages(&p, out);
        } else if p.extension().is_some_and(|x| x == "md") && !p.ends_with("README.md") {
            out.push(p);
        }
    }
    out.sort();
}

/// The names declared in an intrinsic class file: its last name part and its members.
fn declared(source: &str) -> (String, Vec<String>) {
    let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let after = |line: &str, word: &str| -> Option<String> {
        let at = line.find(word)?;
        if line[..at].ends_with(is_name) {
            return None;
        }
        let rest = line[at + word.len()..].trim_start();
        // `function get x()` declares `x`.
        let rest = ["get ", "set "]
            .iter()
            .find_map(|p| rest.strip_prefix(p))
            .unwrap_or(rest);
        let name: String = rest.chars().take_while(|c| is_name(*c)).collect();
        (!name.is_empty()).then_some(name)
    };
    let (mut class, mut members) = (String::new(), Vec::new());
    for line in source.lines() {
        let line = line.split("//").next().unwrap();
        if let Some(at) = line.find("class ").filter(|_| class.is_empty()) {
            let name = line[at + 6..].split([' ', '{']).next().unwrap();
            class = name.rsplit('.').next().unwrap().to_string();
            continue;
        }
        members.extend(after(line, "var ").or_else(|| after(line, "function ")));
    }
    (class, members)
}

/// A page's name, its headings' words, and the words in its code (not in its examples).
type Words = (String, HashSet<String>, HashSet<String>);

fn words(folder: &str) -> Vec<Words> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../manuals")
        .join(folder);
    let mut list = Vec::new();
    pages(&dir, &mut list);
    let mut text = Vec::new();
    for p in &list {
        let page = std::fs::read_to_string(p).unwrap();
        let headings: HashSet<String> = page
            .lines()
            .filter(|l| l.starts_with('#'))
            .flat_map(|l| l.split(|c: char| !c.is_alphanumeric()).map(str::to_string))
            .collect();
        let prose: String = page.split("```").step_by(2).collect();
        let code: HashSet<String> = prose
            .split('`')
            .skip(1)
            .step_by(2)
            .flat_map(|s| {
                s.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
                    .map(str::to_string)
            })
            .collect();
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        text.push((name, headings, code));
    }
    text
}

/// Not in the manual: the legacy program's own classes. `Vector` is there under its own name.
const NOT_IN_MANUAL: &[&str] = &["authoring", "__AS3__.vec"];

/// Every definition and member of player 10.2 is in the manual.
#[test]
fn as3_classes_are_complete() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../playerglobal/signatures.tsv");
    let api = std::fs::read_to_string(file).unwrap();
    let text = words("as3-classes");
    let (mut n, mut missing) = (0, Vec::new());
    for l in api.lines().filter(|l| !l.starts_with('#')) {
        let (targets, line) = l.split_once('\t').unwrap();
        // `flash.utils:Timer get delay():Number`
        let (owner, rest) = line.split_once(' ').unwrap();
        let (package, class) = owner.rsplit_once(':').unwrap_or(("", owner));
        if !targets.split(',').any(|t| t == "FP10.2") || NOT_IN_MANUAL.contains(&package) {
            continue;
        }
        let rest = rest.strip_prefix("static ").unwrap_or(rest);
        let member = ["get ", "set ", "method ", "var ", "const "]
            .iter()
            .find_map(|k| rest.strip_prefix(k))
            .map(|m| {
                // A name in a namespace: `http://...::name(` or `flash.utils:IDataInput::name(`.
                let m = &m[..m.find(['(', '=', ' ']).unwrap_or(m.len())];
                let m = m.rsplit_once("::").map_or(m, |(_, name)| name);
                m.split(':').next().unwrap()
            });
        // How many arguments a class's constructor takes: every class has it.
        if line.contains(" static const length:") {
            continue;
        }
        // The compiler's own names, and the namespaces.
        if class == "AS3" || class.contains('$') || member.is_some_and(|m| m.starts_with('_')) {
            continue;
        }
        n += 1;
        // `Keyboard`: the pages give the first and last of a row, and the names of keys once.
        let row = |m: &str, start: &str| {
            m.strip_prefix(start)
                .is_some_and(|end| !end.is_empty() && end.bytes().all(|b| b.is_ascii_digit()))
        };
        let member = member.map(|m| match m {
            _ if class != "Keyboard" => m,
            _ if m.len() == 1 => "Z",
            _ if row(m, "F") => "F15",
            _ if row(m, "NUMBER_") => "NUMBER_9",
            _ if row(m, "NUMPAD_") => "NUMPAD_9",
            _ => match m.strip_prefix("KEYNAME_").or(m.strip_prefix("STRING_")) {
                Some(key) if row(key, "F") => "F35",
                Some(key) => key,
                None => m,
            },
        });
        // Declared again for no reason a script can see.
        if class == "URLLoader" && member == Some("addEventListener") {
            continue;
        }
        let found = match member {
            Some(m) => text.iter().any(|(_, h, code)| {
                (h.contains(class) || code.contains(class)) && code.contains(m)
            }),
            None => text.iter().any(|(.., code)| code.contains(class)),
        };
        if !found {
            missing.push(line);
        }
    }
    println!("{n} definitions and members of player 10.2");
    assert!(n > 500, "only {n} found");
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

/// Every class, function and property the ActionScript 2.0 compiler knows is in the manual.
#[test]
fn as2_classes_are_complete() {
    use as2c::intrinsics::{STD, STD8, STD9, STD10, STDEXT};
    let text = words("as2-classes");
    let page = |name: &str| &text.iter().find(|(n, ..)| n == name).unwrap().2;
    let (mut n, mut missing) = (0, Vec::new());
    for (file, source) in [STD, STD8, STD9, STD10, STDEXT].concat() {
        let (class, members) = declared(source);
        // Where a member of this class may be described.
        let mut places = vec![page("rare")];
        if class.is_empty() {
            places.push(page("functions"));
        } else {
            let own = text.iter().filter(|(_, h, _)| h.contains(&class));
            let before = places.len();
            places.extend(own.map(|(.., code)| code));
            if places.len() == before && !page("rare").contains(&class) && class != "Void" {
                missing.push(format!("{file}: no heading {class}"));
            }
            places.push(page("listeners"));
            if ["MovieClip", "Button", "TextField", "Video"].contains(&class.as_str()) {
                places.push(page("display"));
            }
        }
        for m in members {
            n += 1;
            if !places.iter().any(|p| p.contains(&m)) {
                missing.push(format!("{file}: {class}.{m}"));
            }
        }
    }
    println!("{n} declared members");
    assert!(n > 1000, "only {n} members found");
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

/// Every code `known` has a name for is in the table of `manuals/<folder>/instructions.md`, and
/// explained in another chapter.
fn instructions_are_complete(folder: &str, known: impl Fn(u8) -> Option<&'static str>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../manuals")
        .join(folder);
    let table = std::fs::read_to_string(dir.join("instructions.md")).unwrap();
    let mut files = Vec::new();
    pages(&dir, &mut files);
    let rest: String = (files.iter())
        .filter(|f| !f.ends_with("instructions.md"))
        .map(|f| std::fs::read_to_string(f).unwrap())
        .collect();
    let mut bad = Vec::new();
    for code in 0..=255u8 {
        let Some(name) = known(code) else {
            if table.contains(&format!("| 0x{code:02X} |")) {
                bad.push(format!("0x{code:02X} is no instruction"));
            }
            continue;
        };
        let row = format!("| 0x{code:02X} | `{name}`");
        if !table.contains(&row) {
            bad.push(format!("no row {row}"));
        }
        if !rest.contains(&format!("`{name}`")) && !rest.contains(&format!("`{name} ")) {
            bad.push(format!("{name} isn't explained"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn avm1_actions_are_complete() {
    let name = |code| Some(as2c::avm1::name(code)).filter(|n| *n != "Unknown");
    instructions_are_complete("avm1", name);
}

#[test]
fn avm2_instructions_are_complete() {
    instructions_are_complete("avm2", |code| as3c_abc::op::info(code).map(|i| i.name));
}
