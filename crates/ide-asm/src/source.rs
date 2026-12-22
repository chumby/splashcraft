//! `.avm1` text as ActionScript 1.0 source: each block decompiled (`as2c::decompile`), a
//! frame's code as it is, `#initclip` blocks between `#initclip` and `#endinitclip`, button
//! and clip handlers as `on (…)` and `onClipEvent (…)`, each under a comment that says where
//! it came from.
//!
//! `.avm2` text as ActionScript 3.0 source: each ABC block decompiled (`as3c::decompile`)
//! into a file for each script, its classes in their packages ([`decompile_avm2`]).

use crate::avm1;
use crate::swf::{BUTTON_EVENTS, CLIP_EVENTS};
use crate::text::Error;
use std::fmt::Write as _;

/// The source of every AVM1 block in `src`. A block that can't be decompiled is a comment
/// saying why (its assembly is in the listing).
pub fn decompile(src: &str) -> Result<String, Error> {
    let x = crate::macros::expand(src)?;
    let src: &str = &x.text;
    let blocks = avm1::assemble_plain(src).map_err(|e| x.error(e))?;
    let version = swf_version(src).unwrap_or(8);
    let scenes = scene_lines(src);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// ActionScript 1.0 decompiled from the bytecode of SWF version {version}."
    );
    for b in &blocks {
        out.push('\n');
        let place: Vec<String> = b.attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let _ = writeln!(out, "// .{} {}", b.kind, place.join(" "));
        let opts = as2c::decompile::Options {
            version,
            scenes: scenes.clone(),
            ..Default::default()
        };
        let body = match as2c::decompile::decompile_source(&b.bytes, opts) {
            // An ActionScript 2.0 class: its own file, `NAME.as` on the class path.
            Ok(as2c::decompile::Source::Class { name, text }) => {
                let _ = writeln!(out, "// The class file {}.as:", name.replace('.', "/"));
                out.push_str(&text);
                continue;
            }
            Ok(as2c::decompile::Source::Script(t)) => t,
            Err(e) => {
                let _ = writeln!(out, "// Not decompiled (line {}): {e}", b.line);
                continue;
            }
        };
        match b.kind.as_str() {
            "initaction" => {
                out.push_str("#initclip\n");
                out.push_str(&body);
                out.push_str("#endinitclip\n");
            }
            "button" => {
                let c = b.attr("condition").and_then(parse_num);
                let events = match c {
                    Some(c) => button_events(c as u16),
                    None => "release".into(),
                };
                handler(&mut out, &format!("on ({events})"), &body);
            }
            "clipevent" => {
                let e = b.attr("events").and_then(parse_num).unwrap_or(0) as u32;
                let key = b.attr("key").and_then(parse_num).map(|k| k as u8);
                for h in clip_handlers(e, key) {
                    handler(&mut out, &h, &body);
                }
            }
            _ => out.push_str(&body),
        }
    }
    Ok(out)
}

fn handler(out: &mut String, head: &str, body: &str) {
    let _ = writeln!(out, "{head} {{");
    for l in body.lines() {
        if l.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, "    {l}");
        }
    }
    out.push_str("}\n");
}

/// The listing's `.scene name="Scene 2" frame=14` lines: (name, 0-based first frame).
/// Whether a listing is `.avm2` text (it has `.abc` blocks).
pub fn is_avm2(src: &str) -> bool {
    src.lines().any(|l| l.trim_start().starts_with(".abc"))
}

/// `.avm1` or `.avm2` text as source: ActionScript 1.0 for AVM1, ActionScript 3.0 for AVM2
/// (every file, each under a `// ---- PATH` line).
pub fn decompile_any(src: &str) -> Result<String, Error> {
    if !is_avm2(src) {
        return decompile(src);
    }
    let files = decompile_avm2(src)?;
    let mut out = String::from("// ActionScript 3.0 decompiled from ABC bytecode.\n");
    for f in &files {
        let _ = writeln!(out, "\n// ---- {}", f.path);
        for why in &f.failures {
            let _ = writeln!(out, "// Not decompiled: {why}");
        }
        out.push_str(&f.text);
    }
    Ok(out)
}

/// The ActionScript 3.0 files of every ABC block in `.avm2` text: one for each script (a
/// file's path is where it goes on a source path, `a/b/Name.as`). A block's files come
/// after the files of the blocks before it; a path that comes again gets `_2`, `_3`….
pub fn decompile_avm2(src: &str) -> Result<Vec<as3c::decompile::File>, Error> {
    let blocks = crate::avm2::assemble(src)?;
    let mut out: Vec<as3c::decompile::File> = Vec::new();
    for b in &blocks {
        for mut f in as3c::decompile::decompile_abc(&b.abc) {
            if out.iter().any(|o| o.path == f.path) {
                let stem = f.path.trim_end_matches(".as").to_string();
                let n = (2..)
                    .find(|n| !out.iter().any(|o| o.path == format!("{stem}_{n}.as")))
                    .unwrap_or(2);
                f.path = format!("{stem}_{n}.as");
            }
            out.push(f);
        }
    }
    Ok(out)
}

fn scene_lines(src: &str) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for (i, line) in src.lines().enumerate() {
        let t = line.trim_start();
        if !t.starts_with(".scene ") {
            continue;
        }
        let Ok(toks) = crate::text::tokens(t, i + 1) else {
            continue;
        };
        let Ok(attrs) = crate::avm1::attrs(&toks[1..], i + 1) else {
            continue;
        };
        let get = |k: &str| attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
        if let (Some(name), Some(f)) = (get("name"), get("frame").and_then(|f| parse_num(&f)))
            && f >= 1
        {
            out.push((name, f as u32 - 1));
        }
    }
    out
}

/// `version=` of the listing's `.swf` line.
fn swf_version(src: &str) -> Option<u8> {
    let line = src.lines().find(|l| l.trim_start().starts_with(".swf"))?;
    let v = line
        .split_whitespace()
        .find_map(|w| w.strip_prefix("version="))?;
    v.parse().ok()
}

fn parse_num(s: &str) -> Option<u64> {
    match s.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

/// `keyPress "<Left>"`, `keyPress "a"`.
fn key_press(k: u8) -> String {
    let name = match k {
        1 => "<Left>",
        2 => "<Right>",
        3 => "<Home>",
        4 => "<End>",
        5 => "<Insert>",
        6 => "<Delete>",
        8 => "<Backspace>",
        13 => "<Enter>",
        14 => "<Up>",
        15 => "<Down>",
        16 => "<PageUp>",
        17 => "<PageDown>",
        18 => "<Tab>",
        19 => "<Escape>",
        32 => "<Space>",
        k => {
            let c = k as char;
            return if c == '"' || c == '\\' {
                format!("keyPress \"\\{c}\"")
            } else {
                format!("keyPress \"{c}\"")
            };
        }
    };
    format!("keyPress \"{name}\"")
}

/// A button condition's events, as `on (…)` lists them.
fn button_events(c: u16) -> String {
    let mut v: Vec<String> = (0..BUTTON_EVENTS.len())
        .filter(|k| c & (1 << k) != 0)
        .map(|k| BUTTON_EVENTS[k].to_string())
        .collect();
    let k = (c >> 9) as u8;
    if k != 0 {
        v.push(key_press(k));
    }
    v.join(", ")
}

/// The handlers a clip event record was written as: mouse events of a clip are `on (…)`,
/// the others one `onClipEvent (…)` each.
fn clip_handlers(e: u32, key: Option<u8>) -> Vec<String> {
    let mut on = Vec::new();
    let mut clip = Vec::new();
    for (k, name) in CLIP_EVENTS.iter().enumerate() {
        if e & (1 << k) == 0 {
            continue;
        }
        match *name {
            "press" | "release" | "releaseOutside" | "rollOver" | "rollOut" | "dragOver"
            | "dragOut" => on.push(name.to_string()),
            "keyPress" => on.push(key_press(key.unwrap_or(0))),
            n => clip.push(format!("onClipEvent ({n})")),
        }
    }
    if !on.is_empty() {
        clip.push(format!("on ({})", on.join(", ")));
    }
    clip
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A class compiled by as3c, as `.avm2` text.
    const HELLO: &str = include_str!("../tests/data/hello.avm2");

    #[test]
    fn avm2_source() {
        assert!(is_avm2(HELLO));
        let files = decompile_avm2(HELLO).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            (files[0].path.as_str(), files[0].name.as_str()),
            ("Hello.as", "Hello")
        );
        assert!(files[0].failures.is_empty());
        let text = &files[0].text;
        assert!(text.contains("public class Hello"), "{text}");
        assert!(
            text.contains("public function greet(param1:int):String"),
            "{text}"
        );
        assert!(text.contains("while (local3 < param1) {"), "{text}");
        assert!(text.contains("local2 += \"hi\";"), "{text}");
        let all = decompile_any(HELLO).unwrap();
        assert!(
            all.starts_with(
                "// ActionScript 3.0 decompiled from ABC bytecode.\n\n// ---- Hello.as\npackage\n{"
            ),
            "{all}"
        );
        // Two blocks with the same class: the second file gets a number.
        let twice = decompile_avm2(&format!("{HELLO}\n{HELLO}")).unwrap();
        let paths: Vec<&str> = twice.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["Hello.as", "Hello_2.as"]);
    }

    #[test]
    fn handlers() {
        assert_eq!(button_events(0x0008), "release");
        assert_eq!(
            button_events(0x0008 | (1 << 9)),
            "release, keyPress \"<Left>\""
        );
        assert_eq!(clip_handlers(1, None), vec!["onClipEvent (load)"]);
        assert_eq!(
            clip_handlers(1 << 10 | 1 << 11, None),
            vec!["on (press, release)"]
        );
    }

    #[test]
    fn listing() {
        let src = ".swf version=8 frames=1 rate=12 width=550 height=400\n\
                   .doaction frame=1\n  Push \"a\", 1\n  SetVariable\n  End\n.end\n\
                   .clipevent frame=1 depth=1 events=0x00000001\n  Stop\n  End\n.end\n";
        let out = decompile(src).unwrap();
        assert!(out.contains("a = 1;\n"), "{out}");
        assert!(
            out.contains("onClipEvent (load) {\n    stop();\n}\n"),
            "{out}"
        );
        // A class block (here an interface's): its class file.
        let class = ".swf version=8 frames=1 rate=12 width=550 height=400\n\
                     .initaction sprite=1\n  Push \"_global\"\n  GetVariable\n  Push \"C\"\n  GetMember\n  Not\n  Not\n  If L1\n  Push \"_global\"\n  GetVariable\n  Push \"C\"\n  DefineFunction \"\" () {\n  }\n  SetMember\nL1:\n  Pop\n  End\n.end\n";
        let out = decompile(class).unwrap();
        assert!(
            out.contains("// The class file C.as:\ninterface C {\n}\n"),
            "{out}"
        );
        // A jump into another scene, named by the listing's .scene lines.
        let jump = ".swf version=8 frames=20 rate=12 width=550 height=400\n\
                    .scene name=\"Scene 1\" frame=1\n.scene name=\"Scene 2\" frame=14\n\
                    .doaction frame=1\n  Push \"n\"\n  GetVariable\n  GotoFrame2 play bias=13\n  End\n.end\n";
        let out = decompile(jump).unwrap();
        assert!(out.contains("gotoAndPlay(\"Scene 2\", n);\n"), "{out}");
        let unnamed = jump.replace(".scene name=\"Scene 2\" frame=14\n", "");
        let out = decompile(&unnamed).unwrap();
        assert!(
            out.contains("gotoAndPlay(\"Scene at frame 14\", n);\n"),
            "{out}"
        );
    }
}
