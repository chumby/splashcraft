//! The Actions panel's code colouring, as legacy 5.5 colours it (default preferences): keywords
//! purple (`#800080`), identifiers and properties (built-in classes, functions, `this`, `_x`, event
//! names) blue (`#0000FF`), strings green (`#009900`), comments grey (`#808080`), the rest black.
//!
//! Which words are keywords and identifiers comes from legacy 5.5's own lists when the user has put
//! them in SplashCraft's settings folder as legacy 5.5 keeps them
//! (`ActionsPanel/AsColorSyntax.xml`, `ActionsPanel/ActionScript_3/ASColorSyntax_3.xml`: legacy
//! 5.5's files, not shipped); otherwise from the lists below and SplashCraft's API data
//! ([`crate::as_api`]: class names, global functions and properties, and ActionScript 2.0's
//! members).

use egui::Color32;
use std::collections::HashSet;
use std::sync::Mutex;

// The theme's colours, or those chosen in Preferences ▸ ActionScript (all the foreground's
// without Code coloring).
fn chosen(i: usize, theme: Color32) -> Color32 {
    let s = crate::prefs::behavior().script;
    if s.coloring {
        s.color(i, theme)
    } else {
        plain()
    }
}
pub fn keyword() -> Color32 {
    chosen(2, crate::theme::Palette::current().code_keyword)
}
pub fn identifier() -> Color32 {
    chosen(4, crate::theme::Palette::current().code_identifier)
}
pub fn string() -> Color32 {
    chosen(5, crate::theme::Palette::current().code_string)
}
pub fn comment() -> Color32 {
    chosen(3, crate::theme::Palette::current().code_comment)
}
pub fn plain() -> Color32 {
    let s = crate::prefs::behavior().script;
    s.color(0, crate::theme::Palette::current().code_plain)
}

/// The words coloured for one ActionScript version.
#[derive(Debug, Default)]
pub struct Words {
    pub keywords: HashSet<String>,
    pub identifiers: HashSet<String>,
}

/// The language's own keywords and a few common built-ins, used without legacy 5.5's lists.
const AS2_KEYWORDS: &[&str] = &[
    "if",
    "else",
    "while",
    "do",
    "for",
    "in",
    "with",
    "var",
    "void",
    "typeof",
    "new",
    "delete",
    "continue",
    "break",
    "return",
    "function",
    "instanceof",
    "on",
    "onClipEvent",
    "try",
    "catch",
    "finally",
    "throw",
    "switch",
    "case",
    "default",
    "class",
    "extends",
    "implements",
    "interface",
    "import",
    "dynamic",
    "intrinsic",
    "public",
    "private",
    "static",
    "get",
    "set",
    "#include",
    "#initclip",
    "#endinitclip",
];

/// ActionScript 1's word operators: in legacy 5.5's keyword list, but legacy 5.5 leaves them black
/// (the probe's `function add(…)`), so they aren't coloured.
const NOT_COLOURED: &[&str] = &[
    "add", "and", "or", "not", "eq", "ne", "lt", "le", "gt", "ge",
];
const AS3_KEYWORDS: &[&str] = &[
    "if",
    "else",
    "while",
    "do",
    "for",
    "each",
    "in",
    "with",
    "var",
    "const",
    "void",
    "typeof",
    "new",
    "delete",
    "continue",
    "break",
    "return",
    "function",
    "instanceof",
    "is",
    "as",
    "try",
    "catch",
    "finally",
    "throw",
    "switch",
    "case",
    "default",
    "class",
    "extends",
    "implements",
    "interface",
    "import",
    "package",
    "dynamic",
    "final",
    "native",
    "override",
    "public",
    "private",
    "protected",
    "internal",
    "static",
    "get",
    "set",
    "namespace",
    "use",
    "include",
];
const COMMON_IDENTIFIERS: &[&str] = &[
    "this",
    "super",
    "true",
    "false",
    "null",
    "undefined",
    "NaN",
    "Infinity",
    "trace",
    "stop",
    "play",
    "gotoAndPlay",
    "gotoAndStop",
    "nextFrame",
    "prevFrame",
    "Math",
    "Number",
    "String",
    "Boolean",
    "Array",
    "Object",
    "Date",
    "Function",
    "Error",
    "XML",
    "MovieClip",
    "int",
    "uint",
    "Sprite",
    "Event",
    "MouseEvent",
    "TextField",
    "Sound",
    "setInterval",
    "clearInterval",
    "getTimer",
    "_root",
    "_parent",
    "_x",
    "_y",
    "_alpha",
    "_visible",
    "_rotation",
    "_xscale",
    "_yscale",
    "_width",
    "_height",
    "press",
    "release",
    "releaseOutside",
    "rollOver",
    "rollOut",
    "dragOver",
    "dragOut",
    "keyPress",
    "load",
    "unload",
    "enterFrame",
    "mouseDown",
    "mouseUp",
    "mouseMove",
    "keyDown",
    "keyUp",
    "data",
];

/// Reads legacy 5.5's `<keyword text="…"/>`, `<identifier …/>` and `<property …/>` entries.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn read_list(xml: &str, words: &mut Words) {
    for (tag, keyword) in [
        ("<keyword", true),
        ("<identifier", false),
        ("<property", false),
    ] {
        for part in xml.split(tag).skip(1) {
            let Some(rest) = part.split("text=\"").nth(1) else {
                continue;
            };
            let Some(w) = rest.split('"').next() else {
                continue;
            };
            if keyword {
                words.keywords.insert(w.to_owned());
            } else {
                words.identifiers.insert(w.to_owned());
            }
        }
    }
}

fn load(as3: bool) -> Words {
    let mut w = Words::default();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = crate::spelling::config_dir().map(|d| d.join("ActionsPanel")) {
        let f = if as3 {
            dir.join("ActionScript_3/ASColorSyntax_3.xml")
        } else {
            dir.join("AsColorSyntax.xml")
        };
        if let Ok(x) = std::fs::read_to_string(f) {
            read_list(&x, &mut w);
        }
    }
    for n in NOT_COLOURED {
        w.keywords.remove(*n);
    }
    if w.keywords.is_empty() {
        let kw = if as3 { AS3_KEYWORDS } else { AS2_KEYWORDS };
        w.keywords = kw.iter().map(|s| (*s).to_owned()).collect();
        w.identifiers = COMMON_IDENTIFIERS.iter().map(|s| (*s).to_owned()).collect();
        let api = crate::as_api::api(as3);
        for c in &api.classes {
            w.identifiers.insert(c.name.clone());
            // ActionScript 2.0's members too (`gotoAndPlay`, `_x`); 3.0's are plain words.
            for m in c.members.iter().filter(|_| !as3) {
                if m.kind != crate::as_api::Kind::Event {
                    w.identifiers.insert(m.name.clone());
                }
            }
        }
        for (_, m) in &api.globals {
            w.identifiers.insert(m.name.clone());
        }
        for k in &w.keywords {
            w.identifiers.remove(k);
        }
    }
    w
}

static WORDS: Mutex<[Option<&'static Words>; 2]> = Mutex::new([None, None]);

/// The words for ActionScript 3.0 (`as3`) or 1.0/2.0, read once (again after [`reload`]).
pub fn words(as3: bool) -> &'static Words {
    let mut w = WORDS.lock().unwrap_or_else(|e| e.into_inner());
    w[usize::from(as3)].get_or_insert_with(|| Box::leak(Box::new(load(as3))))
}

/// Reload Code Hints: the colour lists read again when next needed (the old ones are kept, as
/// code may still hold them; a reload is rare).
pub fn reload() {
    *WORDS.lock().unwrap_or_else(|e| e.into_inner()) = [None, None];
}

/// The colour of each piece of `text`: (byte range end, colour), in order.
pub fn spans(text: &str, words: &Words) -> Vec<(usize, Color32)> {
    let b = text.as_bytes();
    let mut out: Vec<(usize, Color32)> = Vec::new();
    let mut push = |end: usize, c: Color32| match out.last_mut() {
        Some(last) if last.1 == c => last.0 = end,
        _ => out.push((end, c)),
    };
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            let end = text[i..].find('\n').map_or(b.len(), |n| i + n);
            push(end, comment());
            i = end;
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let end = text[i + 2..].find("*/").map_or(b.len(), |n| i + 2 + n + 2);
            push(end, comment());
            i = end;
        } else if c == b'"' || c == b'\'' {
            let mut j = i + 1;
            while j < b.len() && b[j] != c && b[j] != b'\n' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            let end = (j + 1).min(b.len());
            push(end, string());
            i = end;
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c == b'#' {
            let mut j = i + 1;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'$') {
                j += 1;
            }
            let w = &text[i..j];
            // A word after a dot is a member: coloured only as an identifier (`this._x`).
            let after_dot = i > 0 && b[i - 1] == b'.';
            let colour = if !after_dot && words.keywords.contains(w) {
                keyword()
            } else if words.identifiers.contains(w) {
                identifier()
            } else {
                plain()
            };
            push(j, colour);
            i = j;
        } else {
            // Anything else up to the next character that can start a token.
            let mut j = i + text[i..].chars().next().map_or(1, char::len_utf8);
            while j < b.len()
                && !(b[j].is_ascii_alphabetic()
                    || matches!(b[j], b'_' | b'$' | b'#' | b'"' | b'\'' | b'/'))
            {
                j += 1;
            }
            push(j, plain());
            i = j;
        }
    }
    out
}

/// A layout job for `text` coloured as code, in `font`.
pub fn job(text: &str, words: &Words, font: egui::FontId) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut at = 0;
    for (end, c) in spans(text, words) {
        job.append(
            &text[at..end],
            0.0,
            egui::TextFormat::simple(font.clone(), c),
        );
        at = end;
    }
    job
}

/// A layout job for bytecode assembly (`.avm1`, `.avm2`): comments, strings, directives
/// and labels, and each line's instruction.
pub fn asm_job(text: &str, font: egui::FontId) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut add =
        |s: &str, c: Color32| job.append(s, 0.0, egui::TextFormat::simple(font.clone(), c));
    for line in text.split_inclusive('\n') {
        let b = line.as_bytes();
        let mut i = 0;
        let mut first = true;
        while i < b.len() {
            let c = b[i];
            if c == b';' {
                add(&line[i..], comment());
                break;
            }
            if c == b'"' {
                let s = i;
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i = (i + 1).min(b.len());
                add(&line[s..i], string());
                continue;
            }
            // A macro reference: `%name`, `%%label`, `%(`.
            if c == b'%'
                && b.get(i + 1).is_some_and(|&n| {
                    n == b'%' || n == b'(' || n == b'_' || n.is_ascii_alphabetic()
                })
            {
                let s = i;
                i += 1;
                if matches!(b.get(i), Some(b'%' | b'(')) {
                    i += 1;
                }
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                add(&line[s..i], identifier());
                first = false;
                continue;
            }
            if c.is_ascii_alphabetic() || c == b'.' || c == b'_' {
                let s = i;
                while i < b.len()
                    && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'.' | b'_' | b'$'))
                {
                    i += 1;
                }
                let w = &line[s..i];
                let label = first && b.get(i) == Some(&b':');
                let color = if w.starts_with('.') || (first && !label) {
                    keyword()
                } else if label {
                    identifier()
                } else {
                    plain()
                };
                add(w, color);
                first = false;
                continue;
            }
            let s = i;
            while i < b.len()
                && !(b[i].is_ascii_alphabetic() || matches!(b[i], b'.' | b'_' | b'"' | b';'))
            {
                i += 1;
            }
            if i == s {
                i += 1;
            }
            add(&line[s..i], plain());
        }
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words {
        Words {
            keywords: ["var", "function", "return", "on"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            identifiers: ["Number", "trace", "this", "_x", "release"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }

    /// The probe's colours: `var` purple, `Number` blue, the string green, the comment grey.
    #[test]
    fn colours_as_legacy() {
        let w = words();
        let t = "// c\nvar n:Number = \"hi\"; this._x = 1; on (release) {}";
        let sp = spans(t, &w);
        let colour_at = |needle: &str| {
            let i = t.find(needle).unwrap();
            sp.iter().find(|(end, _)| *end > i).unwrap().1
        };
        assert_eq!(colour_at("// c"), comment());
        assert_eq!(colour_at("var"), keyword());
        assert_eq!(colour_at("Number"), identifier());
        assert_eq!(colour_at("\"hi\""), string());
        assert_eq!(colour_at("this"), identifier());
        assert_eq!(colour_at("_x"), identifier());
        assert_eq!(colour_at("on ("), keyword());
        assert_eq!(colour_at("release"), identifier());
        assert_eq!(colour_at("n:"), plain());
        assert_eq!(sp.last().unwrap().0, t.len());
    }
}
